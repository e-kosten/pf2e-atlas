import { useRelatedFamily, type RelatedProfile } from "./useRelatedFamily";
import { useContextualBack } from "../../app/contextualBack";
import { isJournalPassage } from "./journalPassage";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { useReferenceQueryRetirement } from "../queries/useReferenceQueryRetirement";
import { recordDetailQueryOptions } from "./recordDetailQuery";
import { recordReadingIdentity, useRetainedRecord } from "./useRetainedRecord";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  useCallback,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from "react";
import type { RecordDetailView, RecordNavigationView } from "../../generated/atlas";
import { activityAnchor } from "./embeddedNavigation";

export function rootNavigation(recordKey: string): RecordNavigationView {
  return {
    record_key: recordKey,
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
}

export function parentShowsActivity(
  parent: RecordDetailView,
  target: RecordNavigationView,
): boolean {
  if (target.field || target.passage || target.record_key !== parent.record.record_key)
    return false;
  const body = parent.presentation.body;
  const actor =
    body.kind === "creature"
      ? body.value
      : body.kind === "hazard"
        ? body.value.actor
        : null;
  return (
    actor?.activities.value?.some(
      (activity) =>
        (activity.kind === "ability" ||
          activity.kind === "strike" ||
          activity.kind === "casting_entry") &&
        activityAnchor(activity.navigation) === activityAnchor(target),
    ) ?? false
  );
}

export type ReadingRequest = {
  navigation: RecordNavigationView;
  fields?: string[];
  match?: RecordNavigationView;
  landing?: RecordNavigationView;
};

export function referenceReadingFallback(
  request: ReadingRequest | null,
  parent: RecordDetailView | undefined,
): RecordNavigationView | undefined {
  return parent && request?.match && !parentShowsActivity(parent, request.match)
    ? request.match
    : undefined;
}

// A match first checks the typed parent's visible activities. Other embedded nodes
// and precise field/passage addresses retain their complete addressed reader.
export function useReferenceReading(
  initial: ReadingRequest | null = null,
  enabled = true,
  epoch = 0,
  ownerGeneration?: string | null,
  sectionRenderingRecord?: string,
  {
    includeCharacterSheet = false,
    relatedProfile,
  }: { includeCharacterSheet?: boolean; relatedProfile?: RelatedProfile } = {},
) {
  const [session, dispatch] = useReducer(
    (
      state: {
        request: ReadingRequest | null;
        history: ReadingRequest[];
        basis?: { generation: string; epoch: number };
        restoringHistory: boolean;
      },
      action:
        | {
            kind: "select" | "inspect" | "rank" | "restore";
            request: ReadingRequest | null;
            basis?: { generation: string; epoch: number };
          }
        | { kind: "back" }
        | { kind: "reload" },
    ) => {
      if (action.kind === "reload") return { ...state, basis: undefined };
      if (action.kind === "back")
        return state.history.length
          ? {
              request: state.history[state.history.length - 1]!,
              basis: state.basis,
              history: state.history.slice(0, -1),
              restoringHistory: true,
            }
          : state;
      if (action.kind === "restore")
        return {
          ...state,
          request: action.request,
          basis: action.basis,
          restoringHistory: true,
        };
      const same = JSON.stringify(state.request) === JSON.stringify(action.request);
      return {
        request: action.request,
        basis: action.kind === "select" ? action.basis : (action.basis ?? state.basis),
        restoringHistory: false,
        history:
          action.kind === "select" || !action.request
            ? []
            : same || action.kind === "rank"
              ? state.history
              : [...state.history, ...(state.request ? [state.request] : [])].slice(
                  -24,
                ),
      };
    },
    { request: initial, history: [], restoringHistory: false },
  );
  const request = session.request;
  const generation =
    ownerGeneration ??
    (session.basis?.epoch === epoch ? session.basis.generation : undefined);
  type Visit = Pick<typeof session, "request" | "basis"> & { epoch: number };
  const contextual = useContextualBack<Visit>(
    (visit) => {
      if (enabled && visit.epoch === epoch) dispatch({ ...visit, kind: "restore" });
    },
    () => ({ request, basis: session.basis, epoch }),
  );
  const { enter, available } = contextual;
  const inspect = useCallback(
    (next: ReadingRequest | null, generation?: string | null) => {
      const basis = generation ? { generation, epoch } : session.basis;
      if (request && next && JSON.stringify(next) !== JSON.stringify(request))
        enter(
          { request, basis: session.basis, epoch },
          { request: next, basis, epoch },
        );
      dispatch({
        kind: available ? "select" : "inspect",
        request: next,
        basis,
      });
    },
    [available, enter, epoch, request, session.basis],
  );
  const select = useCallback(
    (request: ReadingRequest | null, generation?: string | null) =>
      dispatch({
        kind: "select",
        request,
        basis: generation ? { generation, epoch } : undefined,
      }),
    [epoch],
  );
  const includeSimilarityFamily = useRelatedFamily(relatedProfile);
  // Preparing a selection must populate exactly the query that will own
  // the new parent after commit, including opt-in root metadata.
  const parentQueryOptions = useCallback(
    (selection: ReadingRequest | null, basis?: string | null) =>
      recordDetailQueryOptions(
        selection?.navigation.record_key ?? null,
        selection?.navigation,
        basis,
        selection?.fields,
        (sectionRenderingRecord !== undefined &&
          sectionRenderingRecord === selection?.navigation.record_key) ||
          isJournalPassage(selection?.landing),
        includeCharacterSheet,
        includeSimilarityFamily,
      ),
    [sectionRenderingRecord, includeCharacterSheet, includeSimilarityFamily],
  );
  const parentOptions = parentQueryOptions(request, generation);
  const client = useQueryClient();
  // A cold link may already have opened this exact document. Preserve its
  // original freshness when a result from the same collection selects it.
  const currentOptions =
    generation && request ? parentQueryOptions(request) : undefined;
  const latest = currentOptions
    ? client.getQueryState<RecordDetailView>(currentOptions.queryKey)
    : undefined;
  const matching =
    latest?.status === "success" &&
    !latest.isInvalidated &&
    latest.data?.artifact_generation === generation
      ? latest
      : undefined;
  const parentQuery = useQuery({
    ...parentOptions,
    initialData: matching?.data,
    initialDataUpdatedAt: matching?.dataUpdatedAt,
    enabled: enabled && request !== null,
  });
  const fallback = referenceReadingFallback(request, parentQuery.data);
  const exactOptions = recordDetailQueryOptions(
    fallback?.record_key ?? null,
    fallback,
    generation ?? parentQuery.data?.artifact_generation,
    undefined,
    sectionRenderingRecord !== undefined &&
      sectionRenderingRecord === fallback?.record_key,
  );
  const exactQuery = useQuery({
    ...exactOptions,
    enabled: enabled && fallback !== undefined && !parentQuery.error,
  });
  const parentRetirement = useReferenceQueryRetirement(parentOptions.queryKey);
  const exactRetirement = useReferenceQueryRetirement(exactOptions.queryKey);
  const error = parentQuery.error ?? (fallback ? exactQuery.error : null);
  const detail = fallback ? exactQuery.data : parentQuery.data;
  const data = useMemo(
    () =>
      detail && parentQuery.data ? { detail, parent: parentQuery.data } : undefined,
    [detail, parentQuery.data],
  );
  const identity = recordReadingIdentity(
    (request?.match ?? request?.navigation)?.record_key ?? null,
    request?.match ?? request?.navigation,
  );
  const [basis, setBasis] = useState({ identity, generation });
  const readingGeneration =
    generation ??
    parentQuery.data?.artifact_generation ??
    (basis.identity === identity ? basis.generation : undefined);
  if (basis.identity !== identity || basis.generation !== readingGeneration)
    setBasis({ identity, generation: readingGeneration });
  const retained = useRetainedRecord(
    JSON.stringify([
      identity,
      request?.landing,
      request?.fields,
      epoch,
      readingGeneration,
      parentRetirement,
      exactRetirement,
    ]),
    data,
    error,
  );
  const journalVisit = useRef(0);
  const [pendingJournal, setPendingJournal] = useState<{
    visit: number;
    request: ReadingRequest;
    generation: string;
  }>();
  useLayoutEffect(
    () => () => {
      journalVisit.current++;
      setPendingJournal(undefined);
    },
    [enabled, epoch, request, readingGeneration],
  );

  const inspectJournalPage = async (navigation: RecordNavigationView) => {
    if (!enabled || !request || !readingGeneration) return;
    const visit = ++journalVisit.current;
    setPendingJournal({ visit, request, generation: readingGeneration });
    try {
      await client.fetchQuery(
        recordDetailQueryOptions(
          navigation.record_key,
          navigation,
          readingGeneration,
          undefined,
          sectionRenderingRecord === navigation.record_key,
        ),
      );
      if (visit === journalVisit.current) inspect({ navigation }, readingGeneration);
    } catch (error) {
      if (visit === journalVisit.current) throw error;
    } finally {
      setPendingJournal((pending) => (pending?.visit === visit ? undefined : pending));
    }
  };
  return {
    parentQueryOptions,
    inspectJournalPage,
    changeRank: (navigation: RecordNavigationView) =>
      dispatch({
        kind: "rank",
        basis: detail ? { generation: detail.artifact_generation, epoch } : undefined,
        request: {
          navigation,
          landing: request?.landing,
          fields: detail?.selected_fields ?? request?.fields,
        },
      }),
    request,
    restoringHistory: session.restoringHistory,
    inspect,
    select,
    canGoBack: contextual.canGoBack || session.history.length > 0,
    back: () => {
      if (!contextual.back()) dispatch({ kind: "back" });
    },
    detail: retained?.detail,
    parentDetail: retained?.parent,
    landing: fallback ? undefined : (request?.match ?? request?.landing),
    loading:
      parentQuery.isFetching ||
      (fallback !== undefined && exactQuery.isFetching) ||
      (pendingJournal?.request === request &&
        pendingJournal.generation === readingGeneration),
    error,
    retry: () => {
      if (!ownerGeneration && request && isArtifactGenerationChanged(error)) {
        // The document itself supplied the generation. Reopen its current
        // parent before resolving any exact field, passage, or rank again.
        client.removeQueries({ queryKey: parentOptions.queryKey, exact: true });
        if (currentOptions)
          client.removeQueries({ queryKey: currentOptions.queryKey, exact: true });
        if (fallback)
          client.removeQueries({ queryKey: exactOptions.queryKey, exact: true });
        dispatch({ kind: "reload" });
      } else if (fallback && !parentQuery.error) void exactQuery.refetch();
      else void parentQuery.refetch();
    },
  };
}
export type ReferenceReading = ReturnType<typeof useReferenceReading>;

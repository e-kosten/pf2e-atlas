import type { RecordReferenceOrigin } from "./PreparedContent";
import { isJournalPassage } from "./journalPassage";
import { hashKey, useQueries, type UseQueryOptions } from "@tanstack/react-query";
import { getEncounterReference } from "../../api/atlasApi";
import type {
  DefinitionDetailView,
  RecordDetailView,
  RecordNavigationView,
  RecordPresentationView,
  ReferenceDestinationView,
  ReferenceHelpView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";
import { useReferenceQueryRetirement } from "../queries/useReferenceQueryRetirement";
import { recordDetailQueryOptions, recordSelection } from "./recordDetailQuery";
import { RecordContextError } from "./recordContextError";
import { definitionDetailQueryOptions } from "./useDefinitionDetail";
import { recordReadingIdentity, useRetainedRecord } from "./useRetainedRecord";

export type EncounterPreviewContext = {
  encounterRef: string;
  identity: string;
  generation: string | null;
  parentRecordKey: string | undefined;
  encounterRevision?: number;
  conditions?: { condition_id: number; condition_key?: string | null }[];
  presentation: RecordPresentationView | undefined;
  reloadEncounter?: () => Promise<unknown>;
};

export type ReadingFrame = {
  destination: ReferenceDestinationView;
  help?: ReferenceHelpView;
  generation?: string;
  selection?: RecordNavigationView;
  fields?: string[];
  landing?: RecordNavigationView;
  origin?: RecordReferenceOrigin;
  context?: { identity: string; generation: string | null; conditionId?: number };
};

type PreviewDetail = RecordDetailView | DefinitionDetailView;
type PreviewOptions = Pick<
  UseQueryOptions<PreviewDetail>,
  "queryKey" | "queryFn" | "enabled" | "meta" | "staleTime" | "gcTime" | "retry"
>;

function previewQuery(
  frame: ReadingFrame | null,
  encounterContext: EncounterPreviewContext | undefined,
  suspended: boolean,
): {
  options: PreviewOptions;
  retentionKey: unknown[];
  contextualError?: Error;
} | null {
  if (!frame) return null;
  const {
    destination,
    selection,
    generation,
    fields,
    landing,
    context: requestedContext,
  } = frame;
  if (destination.kind === "definition") {
    const options = definitionDetailQueryOptions(destination.key, generation);
    return {
      options: {
        queryKey: options.queryKey,
        queryFn: options.queryFn,
        meta: options.meta,
        enabled: !suspended,
      },
      retentionKey: [destination.key, generation],
    };
  }

  const recordKey = destination.navigation.record_key;
  if (!requestedContext) {
    const options = recordDetailQueryOptions(
      recordKey,
      selection,
      generation,
      fields,
      isJournalPassage(landing),
    );
    return {
      options: {
        queryKey: options.queryKey,
        queryFn: options.queryFn,
        meta: options.meta,
        enabled: !suspended,
      },
      retentionKey: [
        recordReadingIdentity(recordKey, selection),
        generation,
        fields,
        isJournalPassage(landing),
      ],
    };
  }

  const contextualError =
    requestedContext.identity !== encounterContext?.identity
      ? new RecordContextError("participantChanged")
      : requestedContext.conditionId !== undefined &&
          encounterContext?.conditions &&
          !encounterContext.conditions.some(
            (c) => c.condition_id === requestedContext.conditionId,
          )
        ? new RecordContextError("conditionRemoved")
        : !requestedContext.generation
          ? new RecordContextError("referenceUnavailable")
          : requestedContext.generation !== encounterContext?.generation
            ? new RecordContextError("generationChanged")
            : !encounterContext?.presentation &&
                requestedContext.conditionId === undefined
              ? new RecordContextError("participantReferenceRemoved")
              : undefined;
  // Contextual content remains bound to the encounter participant and its live revision.
  return {
    contextualError,
    retentionKey: [
      encounterContext?.encounterRef,
      requestedContext,
      recordReadingIdentity(recordKey, selection),
    ],
    options: {
      meta: referenceQueryMeta,
      queryKey: [
        "encounter-record-detail",
        encounterContext?.encounterRef,
        requestedContext.identity,
        requestedContext.generation,
        recordKey,
        requestedContext.conditionId?.toString(),
        encounterContext?.encounterRevision?.toString(),
        JSON.stringify(encounterContext?.presentation),
        selection,
      ],
      enabled: !suspended && !contextualError && Boolean(selection),
      queryFn: ({ signal }) =>
        getEncounterReference(
          encounterContext!.encounterRef,
          requestedContext.identity,
          {
            artifact_generation: requestedContext.generation!,
            condition_id: requestedContext.conditionId,
            expected_encounter_revision: encounterContext?.encounterRevision,
            selection: recordSelection({ ...selection!, record_key: recordKey }),
          },
          signal,
        ),
      staleTime: 0,
      gcTime: 0,
      retry: false,
    },
  };
}

export function useRecordPreviewQueries(
  frame: ReadingFrame | null,
  pendingFrame: ReadingFrame | null,
  encounterContext: EncounterPreviewContext | undefined,
  suspended: boolean,
) {
  const visible = previewQuery(frame, encounterContext, suspended);
  const pending = previewQuery(pendingFrame, encounterContext, false);
  const visibleKey = visible?.options.queryKey ?? ["closed-record-preview"];
  const sameQuery =
    pending && hashKey(pending.options.queryKey) === hashKey(visibleKey);
  // Observe the old document until handoff. Query hashes keep the target observer
  // subscribed through promotion, including encounter reads with no cache retention.
  const [visibleQuery, otherQuery] = useQueries({
    queries: [
      ...(visible ? [visible.options] : []),
      ...(pending && !sameQuery ? [pending.options] : []),
    ],
  });
  const pendingQuery = sameQuery ? visibleQuery : otherQuery;
  const retirement = useReferenceQueryRetirement(visibleKey);
  const retained = useRetainedRecord(
    JSON.stringify([visible?.retentionKey, retirement]),
    visibleQuery?.data,
    visibleQuery?.error,
  );
  const data = suspended || visible?.contextualError ? undefined : retained;
  return {
    encounterContentCurrent: data === visibleQuery?.data && !visibleQuery?.isError,
    detail: data && "record" in data ? data : undefined,
    definition: data && "definition_key" in data ? data : undefined,
    error: visible?.contextualError ?? visibleQuery?.error ?? null,
    contextualError: visible?.contextualError,
    fetching: !suspended && !visible?.contextualError && !!visibleQuery?.isFetching,
    refetch: visibleQuery?.refetch,
    pendingGenerationChanged: isArtifactGenerationChanged(pendingQuery?.error),
    pendingSettled: Boolean(
      pending?.contextualError || pendingQuery?.data || pendingQuery?.isError,
    ),
    retirement,
  };
}

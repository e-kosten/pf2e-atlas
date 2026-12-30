import { isEncounterReadingStale } from "./encounterReading";
import type { RecordReferenceOrigin } from "./PreparedContent";
import { referenceOpening } from "../../app/referenceOpening";
import { useRouter } from "@tanstack/react-router";
import { useContextualBack } from "../../app/contextualBack";
import { useDismissOnReadingNavigation } from "../ui/overlays/useDismissOnReadingNavigation";
import { RecordContextError } from "./recordContextError";
import { recordReadingIdentity } from "./useRetainedRecord";
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { RecordPreviewAnchor } from "./recordPreviewTypes";
import type { RecordNavigationView } from "../../generated/atlas";
import { useQueryClient } from "@tanstack/react-query";
import { definitionDetailQueryOptions } from "./useDefinitionDetail";
import type {
  ReferenceHelpHandler,
  ReferenceHelpReturn,
  ReferenceHelpCloseReason,
} from "./ReferenceHelp";
import {
  isArtifactGenerationChanged,
  retireReferenceQueries,
} from "../queries/referenceQueries";
import { recordDetailQueryOptions } from "./recordDetailQuery";
import { useDelayedLoading } from "../ui/LoadingStatus";
import {
  useRecordPreviewQueries,
  type EncounterPreviewContext,
  type ReadingFrame,
} from "./useRecordPreviewQueries";

function previewBookmark(anchor?: HTMLElement) {
  const drawer = anchor?.closest<HTMLElement>(
    ".record-preview-drawer, [data-reference-host]",
  );
  const pane = drawer?.querySelector<HTMLElement>(
    ".record-preview-drawer__body, [data-reference-body]",
  );
  const focusRegion = anchor?.closest(
    ".record-preview-drawer__header, [data-reference-header]",
  )
    ? ("header" as const)
    : pane?.contains(anchor ?? null)
      ? ("body" as const)
      : undefined;
  return {
    scroll: pane?.scrollTop,
    focusHref: anchor?.closest("a")?.getAttribute("href") ?? undefined,
    focusRegion,
  };
}

type ReadingBookmark = ReturnType<typeof previewBookmark> & { scroll: number };
type GraphReferenceSession = {
  origin: RecordReferenceOrigin;
  opener: HTMLElement | null;
  step?: string;
  settled: boolean;
};

type PreviewVisit = {
  frame: ReadingFrame;
  bookmark: ReadingBookmark;
  owner: string;
  graph?: GraphReferenceSession;
};

type PendingReference = {
  frame: ReadingFrame;
  anchor?: HTMLElement;
  bookmark: ReturnType<typeof previewBookmark>;
  activeAtStart?: Element | null;
  owner: string;
  retirement: number;
  generation?: string;
};

const startOfDocument: ReadingBookmark = {
  scroll: 0,
  focusHref: undefined,
  focusRegion: undefined,
};

function sameDocument(current: ReadingFrame, next: ReadingFrame) {
  if (
    current.destination.kind === "definition" &&
    next.destination.kind === "definition"
  ) {
    return (
      current.destination.key === next.destination.key &&
      current.help?.definition_key === next.help?.definition_key
    );
  }
  return (
    current.destination.kind === "record" &&
    next.destination.kind === "record" &&
    current.destination.navigation.record_key ===
      next.destination.navigation.record_key &&
    JSON.stringify(current.help) === JSON.stringify(next.help) &&
    JSON.stringify(current.selection) === JSON.stringify(next.selection) &&
    JSON.stringify(current.fields) === JSON.stringify(next.fields) &&
    JSON.stringify(current.landing) === JSON.stringify(next.landing) &&
    current.origin?.linkKey === next.origin?.linkKey &&
    current.context?.conditionId === next.context?.conditionId &&
    current.context?.identity === next.context?.identity
  );
}

export function useRecordPreview(
  encounterContext?: EncounterPreviewContext,
  originGeneration?: string | null,
  surface: "drawer" | "inline" = "drawer",
) {
  const queryClient = useQueryClient();
  const router = useRouter();
  const [frame, setFrame] = useState<ReadingFrame | null>(null);
  const [pending, setPending] = useState<PendingReference | null>(null);
  const [openingOwner, setOpeningOwner] = useState<string | null>(null);
  const opening = openingOwner !== null;
  const [presented, setPresented] = useState(false);
  const [closing, setClosing] = useState(false);
  const {
    help,
    generation,
    selection,
    landing,
    context: requestedContext,
  } = frame ?? {};
  const destination = frame?.destination ?? null;
  const recordKey =
    destination?.kind === "record" ? destination.navigation.record_key : null;
  const [anchor, setAnchor] = useState<RecordPreviewAnchor | null>(null);
  const [history, setHistory] = useState<
    { frame: ReadingFrame; bookmark: ReadingBookmark }[]
  >([]);
  const [restore, setRestore] = useState(startOfDocument);
  const [restoringHistory, setRestoringHistory] = useState(false);
  const opener = useRef<HTMLElement | null>(null);
  const graphReturnFocus = useRef<HTMLElement | null>(null);
  const returnToOwner = useRef<ReferenceHelpReturn | undefined>(undefined);
  const returnAfterClose = useRef<ReferenceHelpReturn | undefined>(undefined);
  const session = useRef(0);
  const graphSession = useRef<GraphReferenceSession | undefined>(undefined);
  const handoff = useRef<symbol | undefined>(undefined);
  const [handoffFailed, setHandoffFailed] = useState(false);
  useLayoutEffect(
    () => () => {
      handoff.current = undefined;
    },
    [],
  );
  const [reloadState, setReloadState] = useState<
    { kind: "loading" } | { kind: "finished" } | { kind: "failed"; error: Error } | null
  >(null);
  const owner = JSON.stringify([
    originGeneration,
    encounterContext?.encounterRef,
    encounterContext?.identity,
    encounterContext?.generation,
  ]);
  const abandonedOpening =
    surface === "drawer" && !!frame && !presented && openingOwner !== owner;
  const query = useRecordPreviewQueries(
    abandonedOpening || (opening && closing) ? null : frame,
    pending?.owner === owner && !closing ? pending.frame : null,
    encounterContext,
    reloadState?.kind === "loading" || (!!requestedContext && !!reloadState),
  );
  const contextualError =
    reloadState?.kind === "finished"
      ? new RecordContextError("refreshed")
      : query.contextualError;
  const detail = reloadState ? undefined : query.detail;
  const definition = query.definition;
  const error =
    reloadState?.kind === "failed"
      ? reloadState.error
      : (contextualError ?? query.error);
  const loading = reloadState?.kind === "loading" || query.fetching;
  const generationChanged = isArtifactGenerationChanged(error);
  if (surface === "drawer" && generationChanged && history.length) setHistory([]);
  const displayedGeneration =
    detail?.artifact_generation ?? definition?.artifact_generation ?? generation;
  const activePending =
    pending &&
    pending.owner === owner &&
    pending.retirement === query.retirement &&
    pending.generation === displayedGeneration &&
    !contextualError &&
    !generationChanged &&
    !closing
      ? pending
      : null;
  if (pending && !activePending) setPending(null);

  const initialLoading =
    surface === "drawer" && !!frame && opening && !detail && !definition && !error;
  const showProgress = useDelayedLoading(
    initialLoading || Boolean(activePending),
    activePending ?? (initialLoading ? frame : null),
  );
  const showDrawer =
    surface === "drawer" &&
    !!frame &&
    !abandonedOpening &&
    (presented || !initialLoading || showProgress);
  if (showDrawer && !presented) setPresented(true);
  if (opening && showDrawer && !initialLoading) setOpeningOwner(null);
  const expanded = surface === "inline" ? !!destination : showDrawer;

  // Prepared links can live outside React's ownership. Mark expansion when the
  // reading surface opens rather than when a hidden first read begins.
  useLayoutEffect(() => {
    const element = opener.current;
    // Menu triggers report their own popup state even while the reader is open.
    if (!expanded || !element || element.getAttribute("aria-haspopup") === "menu")
      return;
    const previous = element.getAttribute("aria-expanded");
    element.setAttribute("aria-expanded", "true");
    return () => {
      if (previous === null) element.removeAttribute("aria-expanded");
      else element.setAttribute("aria-expanded", previous);
    };
  }, [expanded, anchor]);

  useLayoutEffect(() => {
    if (frame) return;
    // Return to the owner after React has removed the closing drawer.
    const returnOwner = returnAfterClose.current;
    returnAfterClose.current = undefined;
    returnOwner?.("return");
    const target = graphReturnFocus.current;
    if (!target) return;
    graphReturnFocus.current = null;
    const { activeElement, body } = target.ownerDocument;
    // The modal's focus trap is gone after the null reading frame commits.
    if (target.isConnected && (activeElement === body || activeElement === target))
      target.focus({ preventScroll: true });
  }, [frame]);

  const clearSession = useCallback(
    (reason: ReferenceHelpCloseReason, preserveHistory = false) => {
      const quick = graphSession.current?.origin.quickRead;
      const returnOwner = returnToOwner.current ?? returnAfterClose.current;
      returnToOwner.current = undefined;
      returnAfterClose.current =
        reason === "return"
          ? quick
            ? () => {
                quick.update("return");
                returnOwner?.("return");
              }
            : returnOwner
          : undefined;
      if (reason === "navigate") quick?.update(reason);
      graphReturnFocus.current = null;
      if (
        !quick &&
        !returnOwner &&
        reason === "return" &&
        opener.current?.isConnected
      ) {
        if (graphSession.current) graphReturnFocus.current = opener.current;
        else opener.current.focus({ preventScroll: true });
      }
      if (!preserveHistory) opener.current = null;
      graphSession.current = undefined;
      handoff.current = undefined;
      setHandoffFailed(false);
      session.current += 1;
      setReloadState(null);
      setPending(null);
      setOpeningOwner(null);
      setPresented(false);
      setClosing(false);
      setFrame(null);
      setAnchor(null);
      setHistory([]);
      setRestoringHistory(false);
      if (reason === "navigate") returnOwner?.(reason);
    },
    [],
  );
  const contextual = useContextualBack<PreviewVisit | null>(
    (visit) => {
      if (!visit) {
        clearSession("return", true);
        return;
      }
      if (visit.owner !== owner || generationChanged || closing) return;
      graphReturnFocus.current = null;
      graphSession.current = visit.graph;
      if (visit.graph) opener.current = visit.graph.opener;
      setHandoffFailed(false);
      session.current += 1;
      setPending(null);
      setReloadState(null);
      if (surface === "drawer") setOpeningOwner(owner);
      setFrame(visit.frame);
      setAnchor(opener.current);
      setRestore(visit.bookmark);
      setRestoringHistory(true);
    },
    () => {
      if (!frame || initialLoading || activePending || generationChanged || closing)
        return;
      const element = document.activeElement;
      const bookmark = previewBookmark(
        element instanceof HTMLElement ? element : undefined,
      );
      return {
        frame,
        owner,
        graph: graphSession.current,
        bookmark: { ...bookmark, scroll: bookmark.scroll ?? restore.scroll },
      };
    },
    () => clearSession("navigate", true),
  );
  const {
    enter: enterContext,
    updateOrigin,
    replaceFrame,
    retire: retireContext,
  } = contextual;
  const routerBack = contextual.available;
  useLayoutEffect(() => {
    if (generationChanged) {
      handoff.current = undefined;
      retireContext(false);
    }
  }, [generationChanged, retireContext]);

  // Keep the opening picker covered throughout nested reference visits.
  // Its normal return runs only after the closing frame is gone.
  useLayoutEffect(() => {
    const read = graphSession.current?.origin.quickRead;
    if (generationChanged) read?.update("navigate");
    else if (showDrawer) read?.update("presented");
  }, [frame, generationChanged, showDrawer]);

  // The delayed drawer can be visible before the first document owns it.
  useLayoutEffect(() => {
    if (frame && (detail || definition || error) && graphSession.current)
      graphSession.current.settled = true;
  }, [definition, detail, error, frame]);

  const commitFrame = useCallback(
    (
      next: ReadingFrame,
      previous?: { frame: ReadingFrame; bookmark: ReturnType<typeof previewBookmark> },
    ) => {
      if (previous && !routerBack)
        setHistory((prior) =>
          [
            ...prior,
            {
              frame: previous.frame,
              bookmark: { ...previous.bookmark, scroll: previous.bookmark.scroll ?? 0 },
            },
          ].slice(-24),
        );
      session.current += 1;
      setPending(null);
      setReloadState(null);
      setHandoffFailed(false);
      setFrame(next);
      setRestore(startOfDocument);
      setRestoringHistory(false);
    },
    [routerBack],
  );

  useLayoutEffect(() => {
    if (!frame || !activePending || !query.pendingSettled) return;
    const trigger = activePending.anchor;
    const focused = trigger?.ownerDocument.activeElement;
    const current = previewBookmark(trigger);
    const deliberateFocus =
      focused &&
      focused !== activePending.activeAtStart &&
      focused !== focused.ownerDocument.body;
    const focus =
      deliberateFocus && focused instanceof HTMLElement
        ? previewBookmark(focused)
        : activePending.bookmark;
    const previous = {
      frame,
      bookmark: { ...focus, scroll: current.scroll ?? activePending.bookmark.scroll },
    };
    if (query.pendingGenerationChanged) retireContext(false);
    else if (routerBack) {
      updateOrigin({
        frame,
        owner,
        graph: graphSession.current,
        bookmark: { ...previous.bookmark, scroll: previous.bookmark.scroll ?? 0 },
      });
    }
    // Read the live DOM bookmark before the document and its links are replaced.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    commitFrame(
      activePending.frame,
      query.pendingGenerationChanged ? undefined : previous,
    );
  }, [
    activePending,
    commitFrame,
    frame,
    owner,
    retireContext,
    routerBack,
    updateOrigin,
    query.pendingGenerationChanged,
    query.pendingSettled,
  ]);

  const refreshReference = async () => {
    if (!destination || reloadState?.kind === "loading") return;
    setPending(null);
    const currentSession = session.current;
    const focused = document.activeElement;
    const bookmark = previewBookmark(
      focused instanceof HTMLElement ? focused : undefined,
    );
    setRestore({
      ...bookmark,
      scroll: bookmark.scroll ?? restore.scroll,
    });
    setRestoringHistory(true);
    setReloadState({ kind: "loading" });
    try {
      await retireReferenceQueries(queryClient);
      if (session.current !== currentSession) return;
      const key =
        destination.kind === "definition" ? destination.key : help?.definition_key;
      if (key) {
        const current = await queryClient.fetchQuery(definitionDetailQueryOptions(key));
        if (session.current !== currentSession) return;
        const updated = current.help?.destination ?? {
          kind: "definition" as const,
          key,
        };
        setFrame(
          (prior) =>
            prior && {
              ...prior,
              destination: updated,
              help: current.help ?? undefined,
              generation: current.artifact_generation,
              landing: undefined,
              selection: updated.kind === "record" ? updated.navigation : undefined,
            },
        );
        if (!current.help) {
          setReloadState({
            kind: "failed",
            error: new RecordContextError("definitionUnavailable"),
          });
          return;
        }
      } else if (recordKey) {
        const current = await queryClient.fetchQuery(
          recordDetailQueryOptions(
            recordKey,
            selection ?? detail?.selected,
            undefined,
            detail?.selected_fields ?? frame?.fields,
          ),
        );
        if (session.current !== currentSession) return;
        setFrame(
          (prior) =>
            prior && {
              ...prior,
              generation: current.artifact_generation,
              fields: current.selected_fields,
            },
        );
      }
      setReloadState(null);
    } catch (error) {
      if (session.current === currentSession)
        setReloadState({
          kind: "failed",
          error:
            error instanceof Error
              ? error
              : new Error("Unable to refresh this reference."),
        });
    }
  };

  const reloadOwner = async () => {
    if (!requestedContext) {
      await refreshReference();
      return;
    }
    if (!encounterContext?.reloadEncounter || reloadState?.kind === "loading") return;
    setPending(null);
    const currentSession = session.current;
    setReloadState({ kind: "loading" });
    try {
      await encounterContext.reloadEncounter();
      if (session.current === currentSession) setReloadState({ kind: "finished" });
    } catch (error) {
      if (session.current === currentSession)
        setReloadState({
          kind: "failed",
          error: error instanceof Error ? error : new Error("Encounter refresh failed"),
        });
    }
  };

  const finishSession = useCallback(
    (reason: ReferenceHelpCloseReason) => {
      retireContext(reason === "return");
      clearSession(reason);
    },
    [clearSession, retireContext],
  );
  const openFullPage = useCallback(
    (navigate: () => void) => {
      const graph = graphSession.current;
      if (!graph?.step) return false;
      if (handoff.current) return true;
      const action = Symbol();
      handoff.current = action;
      setHandoffFailed(false);
      const traveling = retireContext(
        true,
        () => {
          if (handoff.current !== action) return;
          clearSession("navigate");
          navigate();
        },
        () => {
          if (handoff.current !== action) return;
          clearSession("navigate");
        },
        { handle: graph.step, remember: graph.origin.rememberHandoff },
      );
      if (!traveling) {
        handoff.current = undefined;
        setHandoffFailed(true);
      }
      return true;
    },
    [clearSession, retireContext],
  );
  const close = useCallback(() => finishSession("return"), [finishSession]);
  const closeForNavigation = useCallback(
    () => finishSession("navigate"),
    [finishSession],
  );

  useDismissOnReadingNavigation(destination !== null, closeForNavigation);

  useLayoutEffect(() => {
    if (!abandonedOpening) return;
    // Release the opener's session along with the abandoned request.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    closeForNavigation();
  }, [abandonedOpening, closeForNavigation]);

  useLayoutEffect(() => {
    const element = opener.current;
    if (!initialLoading || showDrawer || !element) return;
    const dismissPending = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      close();
    };
    element.addEventListener("keydown", dismissPending);
    return () => element.removeEventListener("keydown", dismissPending);
  }, [anchor, close, frame, initialLoading, showDrawer]);

  const startClosing = useCallback(() => {
    setPending(null);
    setClosing(true);
  }, []);

  const openFrame = useCallback(
    (next: ReadingFrame, trigger?: HTMLElement) => {
      if (closing || handoff.current) return;
      referenceOpening(router);
      const graph = graphSession.current;
      const origin = next.origin;
      if (
        surface === "drawer" &&
        origin?.kind === "progression-graph" &&
        (graph ? !graph.settled : !frame && routerBack)
      ) {
        const graphOpener =
          trigger ??
          (document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null);
        origin.quickRead?.update("pending", () => {
          if (graphSession.current?.origin === origin) close();
        });
        if (graph) {
          if (!origin.quickRead) graph.origin.quickRead?.update("return");
          graph.origin = origin;
          graph.opener = graphOpener;
          replaceFrame(
            { frame: next, bookmark: startOfDocument, owner, graph },
            graph.step,
          );
        } else {
          const root: GraphReferenceSession = {
            origin,
            opener: graphOpener,
            settled: false,
          };
          root.step = enterContext(
            null,
            { frame: next, bookmark: startOfDocument, owner, graph: root },
            undefined,
            true,
          );
          graphSession.current = root;
        }
        graphReturnFocus.current = null;
        opener.current = graphOpener;
        setAnchor(trigger ?? null);
        setOpeningOwner(owner);
        commitFrame(next);
        return;
      }

      const distinct = frame && !sameDocument(frame, next);
      const visit = { frame: next, bookmark: startOfDocument, owner, graph };
      if (activePending) {
        replaceFrame(visit);
      } else if (distinct && frame && (surface === "inline" || presented)) {
        const bookmark = previewBookmark(trigger);
        enterContext(
          {
            frame,
            bookmark: { ...bookmark, scroll: bookmark.scroll ?? 0 },
            owner,
            graph,
          },
          visit,
        );
      } else if (!frame && surface === "inline") {
        enterContext(null, visit);
      }
      if (surface === "drawer" && presented && distinct && frame) {
        setPending({
          frame: next,
          anchor: trigger,
          bookmark: previewBookmark(trigger),
          activeAtStart: trigger?.ownerDocument.activeElement,
          owner,
          retirement: query.retirement,
          generation: displayedGeneration,
        });
        return;
      }
      // A second initial activation may replace a hidden request and its opener.
      if (!frame || (surface === "drawer" && !presented)) {
        opener.current =
          trigger ??
          (document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null);
        setAnchor(trigger ?? null);
        if (surface === "drawer") setOpeningOwner(owner);
      }
      commitFrame(
        next,
        distinct && surface === "inline" && frame
          ? { frame, bookmark: previewBookmark(trigger) }
          : undefined,
      );
    },
    [
      activePending,
      close,
      router,
      closing,
      commitFrame,
      enterContext,
      displayedGeneration,
      frame,
      owner,
      presented,
      query.retirement,
      replaceFrame,
      routerBack,
      surface,
    ],
  );

  const sourceGeneration =
    displayedGeneration ??
    originGeneration ??
    encounterContext?.generation ??
    undefined;

  const open = useCallback(
    (
      nextRecordKey: string,
      anchor?: HTMLElement,
      navigation?: RecordNavigationView,
      landing?: RecordNavigationView,
      origin?: RecordReferenceOrigin,
    ) => {
      const condition = encounterContext?.conditions?.find(
        (condition) =>
          condition.condition_key === nextRecordKey &&
          condition.condition_id.toString() === anchor?.dataset.atlasConditionId,
      );
      const destinationNavigation = navigation ?? {
        record_key: nextRecordKey,
        embedded_path: [],
        field: null,
        passage: null,
        source_fingerprint: null,
      };
      const contextual =
        (encounterContext?.parentRecordKey === nextRecordKey && navigation) ||
        condition;
      openFrame(
        {
          destination: { kind: "record", navigation: destinationNavigation },
          selection: condition ? destinationNavigation : navigation,
          landing,
          origin,
          generation: sourceGeneration,
          context:
            contextual && encounterContext
              ? {
                  identity: encounterContext.identity,
                  generation: encounterContext.generation,
                  conditionId: condition?.condition_id,
                }
              : undefined,
        },
        anchor,
      );
    },
    [encounterContext, openFrame, sourceGeneration],
  );

  const openHelp: ReferenceHelpHandler = useCallback(
    (help, anchor, generation, finishOwner) => {
      const destination = help.destination;
      returnToOwner.current ??= finishOwner;
      openFrame(
        {
          destination,
          help,
          generation,
          selection: destination.kind === "record" ? destination.navigation : undefined,
        },
        anchor,
      );
    },
    [openFrame],
  );

  const standalone = destination?.kind === "definition";
  const refreshRequired = generationChanged || reloadState?.kind === "failed";

  return {
    ownsTraversal: contextual.ownsTraversal,
    anchor,
    close,
    backToOwner: () => {
      if (!contextual.back()) close();
    },
    closeForNavigation,
    openFullPage,
    handoffFailed,
    startClosing,
    showDrawer,
    openingStatus: initialLoading && showDrawer,
    navigationPending: Boolean(activePending),
    navigationStatus: Boolean(activePending && showProgress),
    origin: frame?.origin,
    destination,
    help: standalone && definition ? (definition.help ?? undefined) : help,
    definition,
    openHelp,
    detail,
    encounterContentCurrent: query.encounterContentCurrent,
    participantReading:
      detail &&
      requestedContext &&
      requestedContext.conditionId === undefined &&
      encounterContext?.encounterRevision !== undefined &&
      detail.record.record_key === encounterContext.parentRecordKey
        ? {
            encounterRef: encounterContext.encounterRef,
            participantKey: encounterContext.identity,
            revision: encounterContext.encounterRevision,
          }
        : undefined,
    error,
    retry:
      !requestedContext && refreshRequired
        ? () => void refreshReference()
        : reloadState?.kind === "failed" && encounterContext?.reloadEncounter
          ? () => void reloadOwner()
          : contextualError || reloadState
            ? undefined
            : requestedContext && generationChanged
              ? encounterContext?.reloadEncounter
                ? () => void reloadOwner()
                : undefined
              : requestedContext &&
                  isEncounterReadingStale(error) &&
                  encounterContext?.reloadEncounter
                ? () => void reloadOwner()
                : () => void query.refetch?.(),
    loading,
    reload:
      requestedContext && !encounterContext?.reloadEncounter
        ? undefined
        : () => {
            void reloadOwner();
          },
    reloadLabel: requestedContext
      ? "Reload encounter"
      : help?.definition_key || standalone
        ? "Refresh definition"
        : "Refresh record",
    retryLabel:
      requestedContext &&
      (reloadState?.kind === "failed" ||
        generationChanged ||
        isEncounterReadingStale(error))
        ? "Reload encounter"
        : refreshRequired
          ? help?.definition_key || standalone
            ? "Refresh definition"
            : "Refresh record"
          : "Retry",
    open,
    changeRank: (spell_rank: number | undefined) => {
      const current = selection ?? detail?.selected;
      if (!current || !frame) return;
      const next = {
        ...frame,
        selection: { ...current, spell_rank },
        generation: sourceGeneration,
        fields: detail?.selected_fields ?? frame.fields,
      };
      if (activePending) {
        const element = document.activeElement;
        const bookmark = previewBookmark(
          element instanceof HTMLElement ? element : undefined,
        );
        updateOrigin({
          frame: next,
          owner,
          graph: graphSession.current,
          bookmark: { ...bookmark, scroll: bookmark.scroll ?? restore.scroll },
        });
        contextual.cancelLatest();
      } else {
        contextual.replaceFrame({
          frame: next,
          owner,
          bookmark: restore,
          graph: graphSession.current,
        });
      }
      setPending(null);
      setFrame(next);
    },
    selection,
    landing,
    readingHistory: {
      address: JSON.stringify([
        destination?.kind,
        destination?.kind === "definition"
          ? destination.key
          : recordReadingIdentity(recordKey, selection),
        help?.definition_key,
        generation,
        landing,
      ]),
      restoringHistory,
      restore,
      canGoBack:
        contextual.depth > (surface === "inline" ? 1 : 0) || history.length > 0,
      onBack: () => {
        if (contextual.back()) return;
        if (activePending) {
          setPending(null);
          return;
        }
        const prior = history[history.length - 1];
        if (!prior) return;
        session.current += 1;
        setReloadState(null);
        setHistory(history.slice(0, -1));
        setFrame(prior.frame);
        setRestore(prior.bookmark);
        setRestoringHistory(true);
      },
    },
  };
}

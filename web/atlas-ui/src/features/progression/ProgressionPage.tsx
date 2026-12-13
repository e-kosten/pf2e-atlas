import { ProgressionListControls } from "../../shared/records/ProgressionListLayout";
import { useLocation } from "@tanstack/react-router";
import {
  queryOptions,
  useQuery,
  useQueryClient,
  type InfiniteData,
  type QueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import { App } from "antd";
import { ArrowLeft, BookOpen, FileText, Link } from "lucide-react";
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type MouseEvent,
  type ReactNode,
} from "react";
import { AtlasApiError, getReadiness } from "../../api/atlasApi";
import { AtlasLink } from "../../app/AtlasLink";
import { canFocusTabElement, useDesktopTab } from "../../app/DesktopTabContext";
import {
  progressionDestination,
  progressionResultsDestination,
  recordDestination,
} from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import {
  progressionLocation,
  type ProgressionMode,
  type ProgressionResults,
  type ProgressionResultsOrigin,
} from "../../app/progressionLocation";
import { onReferenceOpening } from "../../app/referenceOpening";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphSubject,
  RecordNavigationView,
} from "../../generated/atlas";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import {
  boundReferenceMeta,
  retireReferenceQueries,
  rejectedReferenceGeneration,
  retireReferenceGeneration,
  useRejectedReferenceGeneration,
} from "../../shared/queries/referenceQueries";
import {
  isProgressionBackEntry,
  progressionOpener,
  progressionPreferredMode,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  setProgressionPreferredMode,
  type ProgressionOpener,
  type ProgressionViewState,
} from "../../shared/records/progressionVisit";
import {
  focusProgressionMode,
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "../../shared/records/ProgressionModeControl";
import { ProgressionError } from "../../shared/records/ProgressionError";
import { RecordProgression } from "../../shared/records/RecordProgression";
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { useRecordPreview } from "../../shared/records/useRecordPreview";
import {
  progressionNeedsReload,
  prepareProgressionList,
  prepareRecordProgressionGraph,
  progressionGraphIncomingQuery,
  progressionGraphRootQuery,
  type ProgressionGraphRootRead,
  type ProgressionOverview,
  progressionOverviewQuery,
  type ProgressionRecordRoot,
  requirementOverviewQuery,
  type RequirementOverview,
} from "../../shared/records/recordExploreQueries";
import { PaneIconButton, PaneIconLink } from "../../shared/ui/actions/PaneAction";
import {
  ProgressionActivation,
  ProgressionPreparationStatus,
  type SubjectActivation,
} from "../../shared/records/ProgressionSubjectLink";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import { DirectoryHeader } from "../../shared/ui/pages/EntityIndexPage";
import { ProgressionFinder, type FinderBookmark } from "./ProgressionFinder";
import { RequirementProgression } from "./RequirementProgression";
import "./progressionPage.css";

function matchingOpenerLinks(
  pane: HTMLElement | null,
  href: string,
  featSelection?: ProgressionOpener["featSelection"],
) {
  return [...(pane?.querySelectorAll<HTMLAnchorElement>("a[href]") ?? [])].filter(
    (link) => {
      if (link.href !== href || !canFocusTabElement(link)) return false;
      if (!featSelection) return true;
      const list = link.closest<HTMLElement>("[data-progression-feat-level]");
      return (
        list?.dataset.progressionFeatLevel ===
          String(featSelection.level ?? "unlisted") &&
        list.dataset.progressionPages === featSelection.pageKey
      );
    },
  );
}

function identity(subject: ProgressionGraphSubject) {
  return subject.kind === "record"
    ? `record:${subject.record_key}`
    : `requirement:${subject.key}`;
}

type WorkspaceRoot = {
  subject: ProgressionGraphSubject;
  generation: string;
} & (
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      rules?: { title: string; navigation: RecordNavigationView };
    }
  | { kind: "requirement"; overview: RequirementOverview }
);

function recordWorkspaceRoot(
  view: ProgressionOverview | ProgressionGraphRootRead,
  subject: ProgressionGraphSubject,
): WorkspaceRoot | undefined {
  const header = view.result.workspace_header;
  if (!header?.has_progression) return;
  const { navigation, level, title } = view.record;
  const generation = view.artifact_generation;
  const detail: ProgressionRecordRoot = {
    artifact_generation: generation,
    selected: navigation,
    record: { record_key: navigation.record_key, level: level ?? null, title },
    progression: header.has_progression,
  };
  const rules = header.rules && {
    title: header.rules.kind === "class" ? "Class rules" : "Archetype rules",
    navigation: header.rules.navigation,
  };
  return { kind: "record", detail, subject, generation, rules };
}

function workspaceRoot(
  client: QueryClient,
  generation?: string,
  subject?: ProgressionGraphSubject,
  mode: ProgressionMode = "list",
) {
  return queryOptions({
    queryKey: [
      "progression-workspace",
      generation,
      subject,
      subject?.kind === "record" ? mode : undefined,
    ],
    meta: boundReferenceMeta(generation),
    enabled: Boolean(generation && subject),
    staleTime: Infinity,
    retry: false,
    initialData: () => {
      if (!generation || subject?.kind !== "record") return;
      const view =
        mode === "graph"
          ? client.getQueryData(
              progressionGraphRootQuery(subject.record_key, generation).queryKey,
            )
          : client.getQueryData(
              progressionOverviewQuery(subject.record_key, generation, true).queryKey,
            );
      // Staged mode switches already prepared this read. Adopt its header before paint.
      return view && recordWorkspaceRoot(view, subject);
    },
    queryFn: async ({ signal }): Promise<WorkspaceRoot> => {
      if (!subject || !generation) throw new Error("Missing progression subject");
      if (subject.kind === "requirement") {
        const overview = await client.fetchQuery(
          requirementOverviewQuery(subject.key, generation),
        );
        signal.throwIfAborted();
        return { kind: "requirement", overview, subject, generation };
      }
      const view =
        mode === "graph"
          ? await client.fetchQuery(
              progressionGraphRootQuery(subject.record_key, generation),
            )
          : await client.fetchQuery(
              progressionOverviewQuery(subject.record_key, generation, true),
            );
      signal.throwIfAborted();
      const record = recordWorkspaceRoot(view, subject);
      if (!record)
        throw new AtlasApiError(404, "This record has no progression to explore.");
      return record;
    },
  });
}

const defaultResults: ProgressionResults = { text: "", category: "skills" };
const defaultBookmark: FinderBookmark = { scroll: 0 };
type ModeRequest = {
  mode: ProgressionMode;
  intent: number;
  current: () => boolean;
  rememberScroll: () => void;
  prepareList?: () => Promise<unknown>;
  recoveryTrigger?: HTMLElement;
};

type ModeCommit = {
  intent: number;
  entry: string;
  mode: ProgressionMode;
  subject: string;
  visit: string;
  generation: string;
  tabId: string;
  focusOrigin: Element | null;
};

type ModeSwitch = {
  request: ModeRequest;
  error?: unknown;
  retry?: () => void;
};

type ResultsBookmark = { criteria: ProgressionResults; bookmark: FinderBookmark };

function sameResults(left: ProgressionResults, right: ProgressionResults) {
  return left.text === right.text && left.category === right.category;
}

export function ProgressionPage() {
  usePageTitle("Progression");
  const client = useQueryClient();
  const router = useAtlasRouter();
  const tab = useDesktopTab();
  const tabId = tab?.id ?? "browser";
  const route = useLocation();
  const location = progressionLocation(route.search);
  const entry = route.state.__TSR_key ?? route.href;
  const visit = route.state.atlasProgressionVisit ?? entry;
  const resultsOrigin = route.state.atlasProgressionResultsOrigin;
  const resultsVisit = route.state.atlasProgressionResultsVisit ?? entry;
  const results = (!location.invalid && location.results) || defaultResults;
  const readiness = useQuery({
    queryKey: ["readiness"],
    queryFn: getReadiness,
    enabled: false,
  });
  const generation = readiness.data?.artifact_generation ?? undefined;
  const rejected = useRejectedReferenceGeneration(generation);
  const subject = location.invalid ? undefined : location.subject;
  const currentMode = location.invalid ? undefined : location.mode;
  const root = useQuery(
    workspaceRoot(client, rejected ? undefined : generation, subject, currentMode),
  );
  const active =
    subject && root.data && identity(root.data.subject) === identity(subject)
      ? root.data
      : undefined;
  const finderOpen = !subject || root.isError;
  const surfaceEntry = finderOpen ? resultsVisit : entry;
  const selectedResults = useRef<ProgressionResults>(undefined);
  const bookmarkKey = (visit: string) =>
    progressionVisitKey(
      scopeProgressionVisit(router, visit),
      generation ?? "",
      { kind: "results", tab: tabId },
      "finder",
    );
  const resultsBookmarkKey = bookmarkKey(resultsVisit);
  useLayoutEffect(() => {
    if (!generation || !finderOpen) return;
    return retainProgressionVisit(
      router,
      client,
      scopeProgressionVisit(router, resultsVisit),
      generation,
      { kind: "results", tab: tabId },
    );
  }, [client, finderOpen, generation, resultsVisit, router, tabId]);
  const getBookmark = (criteria: ProgressionResults) => {
    const local = client.getQueryData<ResultsBookmark>(resultsBookmarkKey);
    if (local && sameResults(criteria, local.criteria)) return local.bookmark;
    if (resultsOrigin && sameResults(criteria, resultsOrigin.results)) {
      const origin = client.getQueryData<ResultsBookmark>(
        bookmarkKey(resultsOrigin.visit),
      );
      if (origin && sameResults(criteria, origin.criteria)) return origin.bookmark;
    }
    return defaultBookmark;
  };
  const storeBookmark = (bookmark: FinderBookmark, criteria: ProgressionResults) => {
    if (!generation) return;
    client
      .getQueryCache()
      .build<ResultsBookmark>(client, {
        ...progressionVisitQueryOptions,
        queryKey: resultsBookmarkKey,
      })
      .setData({ criteria, bookmark });
  };
  const replaceResults = useCallback(
    (criteria: ProgressionResults) =>
      router.navigate({
        ...progressionResultsDestination(criteria),
        replace: true,
        resetScroll: false,
        state: (state) => ({ ...state, atlasProgressionResultsVisit: resultsVisit }),
      }),
    [resultsVisit, router],
  );

  const heading = useRef<HTMLHeadingElement>(null);
  const breadcrumb = useRef<HTMLAnchorElement>(null);
  const breadcrumbOpener = useRef<string>(undefined);
  const content = useRef<HTMLDivElement>(null);
  const viewSwitch = useRef<HTMLDivElement>(null);
  const finderRegion = useRef<HTMLElement>(null);
  const serial = useRef({ request: 0 });
  const rememberingMode = useRef<number>(undefined);
  const [intentRevision, setIntentRevision] = useState(0);
  const beginIntent = useCallback(() => {
    rememberingMode.current = undefined;
    const next = ++serial.current.request;
    setIntentRevision(next);
    return next;
  }, []);
  const isCurrentIntent = useCallback(
    (revision: number) => serial.current.request === revision,
    [],
  );
  const requestedFocus = useRef<string>(undefined);
  const initialEntry = useRef(entry);
  const focusedEntry = useRef<string>(undefined);
  const lastGraphEntry = useRef<{ href: string; followed: boolean }>(undefined);
  const [pending, setPending] = useState<
    SubjectActivation & { entry: string; failed?: true; refresh?: boolean }
  >();
  const [modeSwitch, setModeSwitch] = useState<ModeSwitch>();
  const committingMode = useRef<ModeCommit>(undefined);
  const surfaceKey = JSON.stringify([
    surfaceEntry,
    generation,
    Boolean(rejected),
    tab?.activation,
    tab?.active,
  ]);
  const liveSurface = useRef(surfaceKey);
  useLayoutEffect(() => {
    liveSurface.current = surfaceKey;
  }, [surfaceKey]);
  const [trackedSurface, setTrackedSurface] = useState(surfaceKey);
  if (trackedSurface !== surfaceKey) {
    setTrackedSurface(surfaceKey);
    if (pending) setPending(undefined);
    if (modeSwitch) setModeSwitch(undefined);
  }
  const livePending =
    pending?.entry === surfaceEntry && tab?.active !== false ? pending : undefined;
  const openingSubject = Boolean(livePending && !livePending.failed);
  const commitResults = useCallback(
    (criteria: ProgressionResults) => {
      if (!openingSubject) void replaceResults(criteria);
    },
    [openingSubject, replaceResults],
  );
  useLayoutEffect(() => {
    const guard = serial.current;
    return () => {
      guard.request++;
    };
  }, [surfaceEntry, generation, rejected, tab?.activation, tab?.active]);

  useLayoutEffect(() => {
    if (!active) return;
    client.setQueryData(["progression-return", tabId], {
      subject: active.subject,
      mode: currentMode,
      visit,
      resultsOrigin,
    });
  }, [active, client, currentMode, resultsOrigin, tabId, visit]);

  useLayoutEffect(() => {
    if (finderOpen) {
      focusedEntry.current = undefined;
      lastGraphEntry.current = undefined;
      committingMode.current = undefined;
      return;
    }
    if (tab?.active === false || !active) return;
    const target = requestedFocus.current;
    const followed = Boolean(route.state.atlasProgressionFollow);
    const lastGraph = lastGraphEntry.current;
    lastGraphEntry.current =
      currentMode === "graph" ? { href: route.href, followed } : undefined;
    const modeCommit = committingMode.current;
    if (modeCommit && modeCommit.entry !== entry) {
      committingMode.current = undefined;
      if (
        modeCommit.visit === visit &&
        modeCommit.tabId === tabId &&
        modeCommit.generation === active.generation &&
        modeCommit.subject === identity(active.subject) &&
        modeCommit.mode === (currentMode ?? "list")
      ) {
        focusedEntry.current = entry;
        const focused = document.activeElement;
        if (
          modeCommit.focusOrigin &&
          (focused === modeCommit.focusOrigin || focused === document.body)
        ) {
          focusProgressionMode(viewSwitch.current);
        }
        return;
      }
    }
    if (focusedEntry.current === entry && target !== identity(active.subject)) return;
    focusedEntry.current = entry;
    const origin = isProgressionBackEntry(router, entry)
      ? progressionOpener(
          router,
          client,
          visit,
          active.generation,
          active.kind === "record"
            ? active.detail.selected
            : active.overview.node.subject,
        )
      : undefined;
    if (target === identity(active.subject)) {
      requestedFocus.current = undefined;
      heading.current?.focus({ preventScroll: true });
    } else if (breadcrumbOpener.current === visit) {
      breadcrumbOpener.current = undefined;
      breadcrumb.current?.focus({ preventScroll: true });
    } else if (
      currentMode === "graph" &&
      (followed || (lastGraph?.href === route.href && lastGraph.followed))
    ) {
      // The graph restores its inspector focus on a same-address history step.
      return;
    } else if (origin?.entry === entry && content.current) {
      const pane = content.current;
      const section = origin.section;
      if (section) {
        const current = client.getQueryData<InfiniteData<unknown>>(section.key);
        if (!current || current.pages.length < section.data.pages.length)
          client.setQueryData(section.key, section.data);
      }
      const featSelection = origin.featSelection;
      if (active.kind === "record" && featSelection) {
        const { level, heritageTrait } = featSelection;
        client.setQueryData<ProgressionViewState>(
          progressionVisitKey(
            scopeProgressionVisit(router, visit),
            active.generation,
            active.detail.selected,
            "view",
          ),
          (view) =>
            view &&
            (heritageTrait
              ? {
                  ...view,
                  heritageLevels: { ...view.heritageLevels, [heritageTrait]: level },
                }
              : { ...view, featLevel: level }),
        );
      }
      const restore = () => {
        const links = matchingOpenerLinks(pane, origin.href, origin.featSelection);
        const link = links[origin.occurrence] ?? links[0];
        if (!link) return false;
        if (origin.scroll != null) pane.scrollTop = origin.scroll;
        link.focus({ preventScroll: true });
        return true;
      };
      if (restore()) return;
      const fallback = heading.current;
      fallback?.focus({ preventScroll: true });
      const observer = new MutationObserver(() => {
        const focused = pane.ownerDocument.activeElement;
        if (focused !== fallback && focused !== pane.ownerDocument.body)
          observer.disconnect();
        else if (restore()) observer.disconnect();
      });
      observer.observe(pane, { childList: true, subtree: true });
      return () => observer.disconnect();
    } else if (entry !== initialEntry.current) {
      (breadcrumb.current ?? heading.current)?.focus({ preventScroll: true });
    }
  }, [
    active,
    client,
    currentMode,
    entry,
    finderOpen,
    route.href,
    route.state.atlasProgressionFollow,
    router,
    tab?.active,
    tabId,
    visit,
  ]);

  const [refreshError, setRefreshError] = useState<{
    generation: string;
    error: unknown;
  }>();
  const refreshPending = useRef(false);
  const reload = useCallback(async () => {
    if (refreshPending.current) return;
    refreshPending.current = true;
    setRefreshError(undefined);
    try {
      const fresh = await readiness.refetch({
        cancelRefetch: false,
        throwOnError: true,
      });
      if (rejected && generation) {
        if (
          !fresh.data?.artifact_generation ||
          fresh.data.artifact_generation === generation
        )
          throw new Error("Updated reference data is not available yet.");
        await retireReferenceGeneration(client, generation);
      } else {
        await retireReferenceQueries(client);
        if (fresh.data?.artifact_generation === generation && subject)
          await root.refetch();
      }
    } catch (error) {
      if (generation) setRefreshError({ generation, error });
    } finally {
      refreshPending.current = false;
    }
  }, [client, generation, readiness, rejected, root, subject]);
  const cancelActivation = useCallback(() => {
    selectedResults.current = undefined;
    committingMode.current = undefined;
    setPending(undefined);
    setModeSwitch(undefined);
    return beginIntent();
  }, [beginIntent]);

  useLayoutEffect(() => {
    if (tab?.active === false) return;
    return onReferenceOpening(router, cancelActivation);
  }, [router, tab?.active, cancelActivation]);
  const onReload = () => {
    cancelActivation();
    void reload();
  };
  useLayoutEffect(
    () => () => {
      rememberingMode.current = undefined;
      committingMode.current = undefined;
    },
    [generation, rejected, tab?.activation, tab?.active],
  );

  const commitMode = useCallback(
    async (request: ModeRequest) => {
      if (!active) return;
      const destination = progressionDestination(active.subject, request.mode);
      const expectedHref = destinationHref(destination);
      // Focus restoration can consume the view transition before navigation resolves.
      rememberingMode.current = request.intent;
      await router.navigate({
        ...destination,
        replace: true,
        resetScroll: false,
        state: (state) => ({ ...state, atlasProgressionVisit: visit }),
      });
      const committed = router.state.location;
      if (
        rememberingMode.current === request.intent &&
        committed.href === expectedHref &&
        committed.state.atlasProgressionVisit === visit &&
        router.latestLocation.state.__TSR_key === committed.state.__TSR_key &&
        canFocusTabElement(content.current)
      ) {
        setProgressionPreferredMode(router, request.mode);
      }
      if (rememberingMode.current === request.intent)
        rememberingMode.current = undefined;
    },
    [active, router, visit],
  );
  const finishMode = useCallback(
    (request: ModeRequest, error?: unknown, retry?: () => void) => {
      if (!active || !request.current()) return;
      if (error != null) {
        setModeSwitch((previous) =>
          previous?.request === request && previous.error !== error
            ? { request, error, retry }
            : previous,
        );
        return;
      }
      const focused = document.activeElement;
      committingMode.current = {
        intent: request.intent,
        entry,
        mode: request.mode,
        subject: identity(active.subject),
        visit,
        generation: active.generation,
        tabId,
        focusOrigin:
          viewSwitch.current?.contains(focused) || focused === request.recoveryTrigger
            ? focused
            : null,
      };
      request.rememberScroll();
      void commitMode(request);
    },
    [active, commitMode, entry, tabId, visit],
  );
  const openMode =
    modeSwitch?.request.intent === intentRevision && tab?.active !== false
      ? modeSwitch
      : undefined;
  const openingGraph =
    openMode?.request.mode === "graph" ? openMode.request : undefined;
  const onGraphPrepared = useCallback(
    (error?: unknown, retry?: () => void) => {
      if (openingGraph) finishMode(openingGraph, error, retry);
    },
    [finishMode, openingGraph],
  );
  function requestMode(
    mode: ProgressionMode,
    rememberScroll: () => void,
    prepareList?: () => Promise<unknown>,
    recoveryTrigger?: HTMLElement,
  ) {
    if (!active || !generation || rejected || tab?.active === false) return;
    if (mode === (currentMode ?? "list")) {
      cancelActivation();
      return;
    }
    if (openMode?.request.mode === mode && openMode.error == null) return;
    const intent = cancelActivation();
    const request: ModeRequest = {
      mode,
      intent,
      rememberScroll,
      prepareList,
      recoveryTrigger,
      current: () =>
        isCurrentIntent(intent) &&
        committingMode.current?.intent !== intent &&
        liveSurface.current === surfaceKey &&
        (router.state.location.state.__TSR_key ?? router.state.location.href) ===
          entry &&
        canFocusTabElement(content.current) &&
        !rejectedReferenceGeneration(client, generation) &&
        client.getQueryData<Awaited<ReturnType<typeof getReadiness>>>(["readiness"])
          ?.artifact_generation === generation,
    };
    if (mode === "list" && !prepareList) {
      finishMode(request);
      return;
    }
    setModeSwitch({ request });
    if (mode === "list" && prepareList) {
      void prepareList().then(
        () => finishMode(request),
        (error: unknown) => finishMode(request, error),
      );
    }
  }
  const workspaceMode: WorkspaceProgressionMode = {
    mode: currentMode ?? "list",
    pending: openMode?.error == null ? openMode?.request.mode : undefined,
    error: openMode?.error,
    request: requestMode,
    cancel: cancelActivation,
    retry: (event) => {
      if (!openMode) return;
      if (event.currentTarget === document.activeElement) {
        focusProgressionMode(viewSwitch.current);
      }
      if (openMode.retry) {
        setModeSwitch({ request: openMode.request });
        openMode.retry();
      } else {
        const { mode, rememberScroll, prepareList } = openMode.request;
        requestMode(mode, rememberScroll, prepareList);
      }
    },
    onGraphPrepared: openingGraph ? onGraphPrepared : undefined,
  };
  async function prepare(intent: SubjectActivation) {
    if (!generation || rejected || tab?.active === false) return;
    const request = beginIntent();
    const activatedResults = selectedResults.current ?? results;
    setPending({ ...intent, entry: surfaceEntry });
    const currentReference = () =>
      request === serial.current.request &&
      !rejectedReferenceGeneration(client, generation) &&
      client.getQueryData<Awaited<ReturnType<typeof getReadiness>>>(["readiness"])
        ?.artifact_generation === generation;
    const current = () =>
      currentReference() &&
      canFocusTabElement(intent.fromResults ? finderRegion.current : intent.trigger) &&
      (router.state.location.state.__TSR_key ?? router.state.location.href) === entry;
    const sectionKey = intent.trigger.closest<HTMLElement>("[data-progression-pages]")
      ?.dataset.progressionPages;
    const key = sectionKey ? (JSON.parse(sectionKey) as QueryKey) : undefined;
    const section = key ? client.getQueryData<InfiniteData<unknown>>(key) : undefined;
    const sectionDataset = intent.trigger.closest<HTMLElement>(
      "[data-progression-feat-level]",
    )?.dataset;
    const level = sectionDataset?.progressionFeatLevel;
    const featSelection: ProgressionOpener["featSelection"] =
      level === undefined
        ? undefined
        : {
            level:
              level === "unlisted" ? null : level === "any" ? "any" : Number(level),
            heritageTrait: sectionDataset?.progressionHeritageTrait,
            pageKey: sectionDataset?.progressionPages,
          };
    const opener: ProgressionOpener | undefined =
      !intent.fromResults && intent.trigger instanceof HTMLAnchorElement && active
        ? {
            entry,
            href: intent.trigger.href,
            occurrence: matchingOpenerLinks(
              content.current,
              intent.trigger.href,
              featSelection,
            ).indexOf(intent.trigger),
            scroll: content.current?.scrollTop,
            featSelection,
            section:
              key && section && (section.pages.length > 1 || level !== undefined)
                ? { key, data: section }
                : undefined,
          }
        : undefined;
    try {
      const { mode, destination } = intent;
      const [next] = await Promise.all([
        client.fetchQuery(workspaceRoot(client, generation, destination, mode)),
        mode === "graph" && intent.fromResults && destination.kind === "record"
          ? client.fetchQuery(
              progressionGraphIncomingQuery(destination.record_key, generation),
            )
          : undefined,
      ]);
      let seedGraph: ((client: QueryClient, visit: string) => void) | undefined;
      if (mode === "graph") {
        const host = canFocusTabElement(content.current)
          ? content.current
          : finderRegion.current;
        if (!host || !current()) return;
        const session = import("../../shared/records/ProgressionGraph");
        if (next.kind === "record") {
          const [{ prepareProgressionGraph }, root] = await Promise.all([
            session,
            prepareRecordProgressionGraph(client, next.detail),
          ]);
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(root, host);
        } else {
          const { prepareProgressionGraph } = await session;
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(next, host);
        }
      } else if (next.kind === "record") {
        await prepareProgressionList(
          client,
          next.detail.selected.record_key,
          generation,
        );
      }
      if (!current()) return;
      if (intent.fromResults && (subject || !sameResults(activatedResults, results))) {
        await replaceResults(activatedResults);
        const currentLocation = router.state.location;
        if (
          !currentReference() ||
          currentLocation.state.atlasProgressionResultsVisit !== resultsVisit ||
          currentLocation.href !==
            destinationHref(progressionResultsDestination(activatedResults)) ||
          !canFocusTabElement(finderRegion.current)
        )
          return;
      }
      selectedResults.current = undefined;
      const nextVisit = crypto.randomUUID();
      seedGraph?.(client, scopeProgressionVisit(router, nextVisit));
      requestedFocus.current = identity(next.subject);
      setPending(undefined);
      const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
        if (!opener || !active || toLocation.state.atlasProgressionVisit !== nextVisit)
          return;
        progressionOpener(
          router,
          client,
          visit,
          generation,
          active.kind === "record"
            ? active.detail.selected
            : active.overview.node.subject,
          opener,
        );
      });
      try {
        await router.navigate({
          ...intent.link,
          resetScroll: false,
          state: {
            atlasProgressionVisit: nextVisit,
            atlasProgressionResultsOrigin: intent.fromResults
              ? { visit: resultsVisit, results: activatedResults }
              : resultsOrigin,
          },
        });
      } finally {
        stop();
      }
    } catch (error) {
      if (current())
        setPending({
          ...intent,
          entry: surfaceEntry,
          failed: true,
          refresh: progressionNeedsReload(error),
        });
    }
  }

  const subjectHeader = subject && {
    heading,
    breadcrumb,
    onBreadcrumb: () => {
      cancelActivation();
      breadcrumbOpener.current = visit;
    },
    resultsOrigin,
    name:
      active?.kind === "record"
        ? active.detail.record.title
        : (active?.overview.node.label ?? "Progression"),
    context:
      active?.kind === "requirement"
        ? (active.overview.context ?? undefined)
        : undefined,
    navigation:
      active?.kind === "record"
        ? active.detail.selected
        : (active?.overview.node.navigation ?? undefined),
    subject,
    mode: currentMode,
    preparing: !active,
    rules: active?.kind === "record" ? active.rules : undefined,
  };
  const renderSubject: WorkspaceProgressionLayout = (viewControl, body) =>
    subjectHeader && (
      <ProgressionSubjectFrame
        header={subjectHeader}
        viewControl={viewControl}
        body={body}
        content={content}
        viewSwitch={viewSwitch}
      />
    );

  return (
    <ProgressionActivation
      value={{
        mode: finderOpen ? progressionPreferredMode(router) : currentMode,
        pending: livePending,
        activate: (intent) => void prepare(intent),
        cancel: cancelActivation,
        revision: intentRevision,
        isCurrent: isCurrentIntent,
        retry: () => {
          if (livePending?.refresh) {
            setPending(undefined);
            void reload();
          } else if (livePending) void prepare(livePending);
        },
      }}
    >
      <main className="directory-page progression-page">
        {finderOpen && <DirectoryHeader title="Progression" />}
        {location.invalid && (
          <p role="status">This progression link is invalid. Choose a subject below.</p>
        )}
        {rejected && (
          <ProgressionError
            error={
              refreshError?.generation === generation ? refreshError?.error : rejected
            }
            retry={onReload}
            onReload={onReload}
            reloadLabel="Refresh reference data"
          />
        )}
        {!rejected && root.isError && (
          <ProgressionError
            error={root.error}
            retry={() => void root.refetch()}
            onReload={onReload}
            reloadLabel="Refresh reference data"
          />
        )}
        <div className="progression-page__panes">
          {!rejected && finderOpen && (
            <section
              className="progression-page__finder"
              aria-label="Find a progression subject"
              ref={finderRegion}
            >
              <ProgressionFinderReader
                key={JSON.stringify([resultsVisit, generation])}
                fallbackFocus={() =>
                  finderRegion.current?.querySelector<HTMLInputElement>("input")
                }
                generation={generation}
                criteria={results}
                getBookmark={getBookmark}
                setBookmark={storeBookmark}
                onCriteria={commitResults}
                onActivateResult={(bookmark, criteria) => {
                  selectedResults.current = criteria;
                  storeBookmark(bookmark, criteria);
                }}
                onEdit={cancelActivation}
                onReload={onReload}
                focusSearch={Boolean(route.state.atlasProgressionResultsVisit)}
                active={tab?.active !== false}
              />
            </section>
          )}
          {!rejected && subjectHeader && !active && !root.isError && (
            <ProgressionSubjectFrame
              header={subjectHeader}
              viewControl={
                <ProgressionModeControl mode={currentMode ?? "list"} disabled />
              }
              content={content}
              viewSwitch={viewSwitch}
            />
          )}
          {!rejected && active && (
            <ReferenceHelpHost generation={active.generation}>
              {active.kind === "record" ? (
                <RecordProgressionWorkspace
                  key={visit}
                  detail={active.detail}
                  visit={visit}
                  transition={workspaceMode}
                  onReload={onReload}
                  renderLayout={renderSubject}
                />
              ) : (
                <RequirementProgression
                  key={visit}
                  generation={active.generation}
                  overview={active.overview}
                  visit={visit}
                  transition={workspaceMode}
                  onReload={onReload}
                  renderLayout={renderSubject}
                />
              )}
            </ReferenceHelpHost>
          )}
        </div>
      </main>
    </ProgressionActivation>
  );
}

function ProgressionFinderReader({
  fallbackFocus,
  ...props
}: ComponentProps<typeof ProgressionFinder> & {
  fallbackFocus: () => HTMLElement | null | undefined;
}) {
  const preview = useRecordPreview(undefined, props.generation);
  return (
    <ReferenceHelpHost
      generation={props.generation}
      recordPreview={{ preview, fallbackFocus }}
      recordActions={(record) => (
        <AddToRecordButton recordKey={record.record_key} record={record} />
      )}
    >
      <ProgressionFinder {...props} />
    </ReferenceHelpHost>
  );
}

function RecordProgressionWorkspace({
  detail,
  visit,
  transition,
  onReload,
  renderLayout,
}: {
  detail: ProgressionRecordRoot;
  visit: string;
  transition: WorkspaceProgressionMode;
  onReload: () => void;
  renderLayout: WorkspaceProgressionLayout;
}) {
  const onReference = useReferenceRecordNavigation();
  if (!onReference) return null;
  return (
    <RecordProgression
      detail={detail}
      onReference={onReference}
      onReload={onReload}
      reloadLabel="Refresh reference data"
      workspace={{ visit, transition, renderLayout }}
    />
  );
}

function ProgressionSubjectFrame({
  header,
  viewControl,
  body,
  content,
  viewSwitch,
}: {
  header: Omit<ComponentProps<typeof ProgressionSubjectHeader>, "viewControl">;
  viewControl: ReactNode;
  body?: ReactNode;
  content: React.RefObject<HTMLDivElement | null>;
  viewSwitch: React.RefObject<HTMLDivElement | null>;
}) {
  const [listControls, setListControls] = useState<HTMLDivElement | null>(null);
  return (
    <div className="progression-page__detail" data-mode={header.mode ?? "list"}>
      <ProgressionSubjectHeader
        {...header}
        viewControl={<div ref={viewSwitch}>{viewControl}</div>}
      />
      <div className="progression-page__list-controls" ref={setListControls} />
      <div className="progression-page__main" ref={content}>
        <ProgressionListControls value={listControls}>{body}</ProgressionListControls>
      </div>
    </div>
  );
}

function ProgressionSubjectHeader({
  heading,
  breadcrumb,
  onBreadcrumb,
  resultsOrigin,
  name,
  context,
  navigation,
  subject,
  mode,
  viewControl,
  preparing,
  rules,
}: {
  heading: React.RefObject<HTMLHeadingElement | null>;
  breadcrumb: React.RefObject<HTMLAnchorElement | null>;
  onBreadcrumb: () => void;
  resultsOrigin?: ProgressionResultsOrigin;
  name: string;
  context?: string;
  navigation?: RecordNavigationView;
  subject: ProgressionGraphSubject;
  mode?: ProgressionMode;
  viewControl: ReactNode;
  preparing?: boolean;
  rules?: { title: string; navigation: RecordNavigationView };
}) {
  const onReference = useReferenceRecordNavigation();
  const { message } = App.useApp();
  const record =
    navigation &&
    recordDestination({ recordKey: navigation.record_key, selection: navigation });

  function read(
    event: MouseEvent<HTMLElement>,
    destination?: RecordNavigationView | null,
  ) {
    if (!destination || !onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    onReference(destination.record_key, event.currentTarget, destination);
  }
  async function copyLink() {
    const href = destinationHref(progressionDestination(subject, mode));
    try {
      await navigator.clipboard.writeText(new URL(href, window.location.origin).href);
      void message.success("Link copied");
    } catch {
      void message.error("Could not copy the progression link.");
    }
  }
  return (
    <header className="progression-page__subject">
      <div className="progression-page__identity">
        <nav aria-label="Breadcrumb" className="progression-page__breadcrumb">
          <AtlasLink
            {...progressionResultsDestination(resultsOrigin?.results)}
            state={{
              atlasProgressionResultsVisit: crypto.randomUUID(),
              atlasProgressionResultsOrigin: resultsOrigin,
            }}
            resetScroll={false}
            ref={breadcrumb}
            activeOptions={{ exact: true }}
            onClick={(event) => {
              if (isPrimaryActivation(event)) onBreadcrumb();
            }}
          >
            <ArrowLeft size={16} aria-hidden="true" />
            {resultsOrigin ? "Back to results" : "Find subject"}
          </AtlasLink>
        </nav>
        <h1 ref={heading} tabIndex={-1}>
          {name}
        </h1>
        {context && <p>{context}</p>}
      </div>
      <div className="action-group progression-page__subject-actions">
        {viewControl}
        <div className="action-group" role="group" aria-label="Subject actions">
          <PaneIconButton
            outlined
            label={
              "__TAURI__" in window
                ? "Copy local progression URL"
                : "Copy progression link"
            }
            icon={<Link size={16} aria-hidden="true" />}
            disabled={preparing}
            onClick={() => void copyLink()}
          />
          {rules && (
            <PaneIconLink
              outlined
              href={destinationHref(
                recordDestination({
                  recordKey: rules.navigation.record_key,
                  selection: rules.navigation,
                }),
              )}
              onClick={(event) => read(event, rules.navigation)}
              label={rules.title}
              icon={<BookOpen size={16} aria-hidden="true" />}
            />
          )}
          {record && (
            <PaneIconLink
              outlined
              href={destinationHref(record)}
              onClick={(event) => read(event, navigation)}
              label="Read record"
              icon={<FileText size={16} aria-hidden="true" />}
            />
          )}
        </div>
      </div>
      <ProgressionPreparationStatus
        message={preparing ? "Loading progression…" : undefined}
      />
    </header>
  );
}

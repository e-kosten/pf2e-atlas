import {
  isCollection,
  progressionContextQuery,
  sameTarget,
} from "./progressionContextQueries";
import { progressionInputElement, readListState } from "./progressionPathVisit";
import {
  arrivalTarget,
  graphInspectionTarget,
  unresolvedVisits,
} from "./progressionGraphVisit";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import { SpellListBrowse } from "./ProgressionOutcomes";
import { createPortal } from "react-dom";
import type { ProviderDisclosures } from "./progressionAccessGroups";
import { sameSelection } from "../filters/linkPredicates";
import type { EmbeddedHost } from "./EmbeddedProgression";
import { progressionScroller, progressionScrollBounds } from "./progressionScroller";
import "./progressionSubject.css";
import { ProgressionListControls, revealListSection } from "./ProgressionListLayout";
import { useRouterState } from "@tanstack/react-router";
import { readerLocation } from "./recordExploreLocation";
import {
  queryOptions,
  useQuery,
  useQueryClient,
  type InfiniteData,
  type QueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import { GraphPathChooser } from "./GraphPathChooser";
import { App, Button, Select } from "antd";
import { ExternalLink, ArrowLeft, BookOpen, FileText, Link } from "lucide-react";
import {
  useCallback,
  useContext,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type MouseEvent,
  type ReactNode,
} from "react";
import { AtlasApiError, getReadiness } from "../../api/atlasApi";
import { isSharedFailure } from "../feedback/errorMessages";
import { AtlasLink } from "../../app/AtlasLink";
import { contextualGraphVisit } from "../../app/contextualBack";
import { canFocusTabElement, useDesktopTab } from "../../app/DesktopTabContext";
import {
  progressionDestination,
  progressionResultsDestination,
  recordDestination,
} from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import {
  type ProgressionTarget,
  type ProgressionFocus,
  type ProgressionMode,
  type ProgressionResultsOrigin,
} from "../../app/progressionLocation";
import { onReferenceOpening } from "../../app/referenceOpening";
import { useAtlasRouter } from "../../app/router";
import type { RecordNavigationView } from "../../generated/atlas";
import {
  boundReferenceMeta,
  rejectedReferenceGeneration,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import {
  isProgressionBackEntry,
  progressionOpener,
  progressionPreferredMode,
  progressionVisitKey,
  rememberInspection,
  progressionVisitQueryOptions,
  recordVisitSubject,
  scopeProgressionVisit,
  setProgressionPreferredMode,
  type ProgressionOpener,
} from "./progressionVisit";
import {
  focusProgressionMode,
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import { RecordProgression } from "./RecordProgression";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { ReferenceHelpHost } from "./ReferenceHelpHost";
import {
  progressionNeedsReload,
  prepareProgressionList,
  prepareRecordProgressionGraph,
  progressionGraphIncomingQuery,
  progressionGraphRootQuery,
  progressionQuery,
  type ProgressionGraphRootRead,
  type ProgressionOverview,
  progressionOverviewQuery,
  type ProgressionRecordRoot,
  choiceOverviewQuery,
  type ChoiceOverview,
  requirementOverviewQuery,
  type RequirementOverview,
} from "./recordExploreQueries";
import { PaneIconButton, PaneIconLink } from "../ui/actions/PaneAction";
import {
  ProgressionSubjectLink,
  ProgressionActivation,
  ProgressionPreparationStatus,
  type SubjectActivation,
  type PendingActivation,
} from "./ProgressionSubjectLink";
import { RequirementProgression } from "./RequirementProgression";

function matchingOpenerLinks(pane: HTMLElement | null, href: string) {
  return [...(pane?.querySelectorAll<HTMLAnchorElement>("a[href]") ?? [])].filter(
    (link) => link.href === href && canFocusTabElement(link),
  );
}

function identity(subject: ProgressionTarget) {
  return JSON.stringify([
    subject.kind,
    subject.kind === "record" ? subject.record_key : subject.key,
    subject.visit_scope,
  ]);
}

type FocusedGroup = Pick<
  ComponentProps<typeof RecordProgression>,
  "initialContribution" | "initialFocus"
>;

type WorkspaceRoot = {
  focus?: ProgressionFocus;
  group?: FocusedGroup;
  subject: ProgressionTarget;
  generation: string;
} & (
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      rules?: { title: string; navigation: RecordNavigationView };
    }
  | { kind: "requirement"; overview: RequirementOverview }
  | {
      kind: "choice";
      subject: Extract<ProgressionTarget, { kind: "choice" | "pool" }>;
      overview: ChoiceOverview;
    }
);

function recordWorkspaceRoot(
  view: ProgressionOverview | ProgressionGraphRootRead,
  subject: ProgressionTarget,
): WorkspaceRoot | undefined {
  const header = view.result.workspace_header;
  if (!header?.has_progression) return;
  const { navigation, level, title } = view.record;
  const generation = view.artifact_generation;
  const detail: ProgressionRecordRoot = {
    artifact_generation: generation,
    selected: navigation,
    record: {
      record_key: navigation.record_key,
      level: level ?? null,
      title,
      identity: view.record.identity,
    },
    progression: header.has_progression,
    visitScope: subject.visit_scope,
  };
  const rules = header.rules && {
    title: header.rules.kind === "class" ? "Class rules" : "Archetype rules",
    navigation: header.rules.navigation,
  };
  return { kind: "record", detail, subject, generation, rules };
}

export async function preparePath(
  client: QueryClient,
  destination: ProgressionTarget,
  generation: string,
) {
  const context = await client.fetchQuery(
    progressionContextQuery(destination, generation),
  );
  if (destination.kind === "requirement" && isCollection(destination, context))
    await client.fetchQuery(
      choiceOverviewQuery(
        destination.key,
        generation,
        destination.visit_scope,
        destination.kind,
      ),
    );
  return context;
}

export function workspaceRoot(
  client: QueryClient,
  generation?: string,
  subject?: ProgressionTarget,
  mode: ProgressionMode = "list",
  focus?: ProgressionFocus,
) {
  return queryOptions({
    queryKey: [
      "progression-workspace",
      generation,
      subject,
      // A focused root owns only the common header and verified group.
      // Staging prepares each view independently. Keep that root mounted
      // across a switch even if the original contribution query has expired.
      focus ?? (subject?.kind === "record" ? mode : undefined),
    ],
    meta: boundReferenceMeta(generation),
    enabled: Boolean(generation && subject),
    staleTime: Infinity,
    retry: false,
    initialData: (): WorkspaceRoot | undefined => {
      if (!generation || !subject || focus) return;
      if (subject.kind === "choice" || subject.kind === "pool") {
        const overview = client.getQueryData(
          choiceOverviewQuery(
            subject.key,
            generation,
            subject.visit_scope,
            subject.kind,
          ).queryKey,
        );
        return overview && ({ kind: "choice", overview, subject, generation } as const);
      }
      if (subject.kind === "requirement") {
        const overview = client.getQueryData(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }).queryKey,
        );
        return (
          overview && ({ kind: "requirement", overview, subject, generation } as const)
        );
      }
      const view =
        mode === "graph"
          ? client.getQueryData(
              progressionGraphRootQuery(
                subject.record_key,
                generation,
                subject.visit_scope,
              ).queryKey,
            )
          : client.getQueryData(
              progressionOverviewQuery(
                subject.record_key,
                generation,
                subject.visit_scope,
              ).queryKey,
            );
      // Staged mode switches already prepared this read. Adopt its header before paint.
      return view && recordWorkspaceRoot(view, subject);
    },
    queryFn: async ({ signal }): Promise<WorkspaceRoot> => {
      if (!subject || !generation) throw new Error("Missing progression subject");
      if (subject.kind === "choice" || subject.kind === "pool") {
        const overview = await client.fetchQuery(
          choiceOverviewQuery(
            subject.key,
            generation,
            subject.visit_scope,
            subject.kind,
          ),
        );
        signal.throwIfAborted();
        return { kind: "choice", overview, subject, generation };
      }
      if (subject.kind === "requirement") {
        const overview = await client.fetchQuery(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }),
        );
        signal.throwIfAborted();
        return { kind: "requirement", overview, subject, generation };
      }
      let record: WorkspaceRoot | undefined;
      if (mode === "graph") {
        const graph = await client.fetchQuery(
          progressionGraphRootQuery(
            subject.record_key,
            generation,
            subject.visit_scope,
          ),
        );
        signal.throwIfAborted();
        record = recordWorkspaceRoot(graph, subject);
      }
      if (mode === "list") {
        const list = await client.fetchQuery(
          progressionOverviewQuery(subject.record_key, generation, subject.visit_scope),
        );
        signal.throwIfAborted();
        record = recordWorkspaceRoot(list, subject);
      }
      if (!record)
        throw new AtlasApiError(404, "This record has no progression to explore.");
      if (focus) {
        const { provider, contributor, decision, target, role } = focus;
        if (provider !== subject.record_key)
          throw new AtlasApiError(400, "Invalid choice provider");
        const focused = await client.fetchQuery(
          progressionQuery(
            provider,
            generation,
            {
              kind: "contribution",
              contributor,
              decision,
              target,
              role,
            },
            false,
            subject.visit_scope,
          ),
        );
        signal.throwIfAborted();
        const link = focused.result.page.links.find(
          (l) =>
            l.neighbor.subject.kind === "record" &&
            l.neighbor.subject.record_key === target,
        );
        if (!link?.contribution)
          throw new AtlasApiError(404, "This progression route is unavailable.");
        record.focus = focus;
        record.group = {
          initialContribution: focused,
          initialFocus: {
            decision: link.contribution.decision_id,
            group: link.contribution.group_id,
            member: link.route.id,
          },
        };
      }
      return record;
    },
  });
}

function workspaceVisitSubject(root: WorkspaceRoot) {
  return root.kind === "record"
    ? recordVisitSubject(root.detail)
    : { ...root.overview.node.subject, visit_scope: root.subject.visit_scope };
}

type ModeRequest = {
  destination?: ProgressionTarget;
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

export function useProgressionRoot(
  generation?: string,
  subject?: ProgressionTarget,
  mode?: ProgressionMode,
  focus?: ProgressionFocus,
) {
  const client = useQueryClient();
  const rejected = useRejectedReferenceGeneration(generation);
  const root = useQuery(
    workspaceRoot(client, rejected ? undefined : generation, subject, mode, focus),
  );
  const active =
    subject && root.data && identity(root.data.subject) === identity(subject)
      ? root.data
      : undefined;
  return { root, active };
}

type Finder = {
  region: React.RefObject<HTMLElement | null>;
  open: boolean;
  cancel: () => void;
  prepare: (current: () => boolean) => Promise<ProgressionResultsOrigin | undefined>;
};

type WorkspaceProps = {
  active?: WorkspaceRoot;
  subject?: ProgressionTarget;
  mode?: ProgressionMode;
  generation?: string;
  visit: string;
  surfaceEntry: string;
  resultsOrigin?: ProgressionResultsOrigin;
  reload: () => void;
  reloadLabel?: string;
  finder?: Finder;
  embedded?: EmbeddedHost;
  children?: (view: {
    detail: ReactNode;
    openingSubject: boolean;
    cancelActivation: () => void;
    onReload: () => void;
  }) => ReactNode;
};

export function ProgressionWorkspace({
  active,
  subject,
  mode: currentMode,
  generation,
  visit,
  surfaceEntry,
  resultsOrigin,
  reload,
  reloadLabel = "Refresh reference data",
  finder,
  embedded,
  children,
}: WorkspaceProps) {
  const client = useQueryClient();
  const router = useAtlasRouter();
  const tab = useDesktopTab();
  const tabId = tab?.id ?? "browser";
  const route = useRouterState({
    select: (state) => (embedded ? readerLocation(state) : state.location),
  });
  // A reader can refresh a changed generation independently of directory readiness.
  // Its mounted detail and rejected-generation signal own the active generation.
  const entry = route.state.__TSR_key ?? route.href;
  const inGraphPreview =
    currentMode === "graph" && !!contextualGraphVisit(router, route);
  const rejected = useRejectedReferenceGeneration(generation);
  const finderOpen = Boolean(finder?.open);
  const scoped = scopeProgressionVisit(router, visit);
  const owner = active && workspaceVisitSubject(active);
  const graphKey =
    owner && generation
      ? progressionVisitKey(scoped, generation, owner, "graph")
      : undefined;
  const { data: graphVisit } = useQuery({
    ...(graphKey ? progressionVisitQueryOptions : {}),
    queryKey: graphKey ?? ["progression-no-graph"],
    enabled: false,
    queryFn: (): GraphVisitSnapshot => ({}),
  });
  const [modeSwitch, setModeSwitch] = useState<ModeSwitch>();
  const inspected = graphInspectionTarget(graphVisit);
  useLayoutEffect(() => {
    if (
      currentMode !== "graph" ||
      // Resolving a path to enter List already owns the next history write.
      modeSwitch ||
      !graphVisit?.frame ||
      graphVisit.staleError ||
      !owner ||
      !subject ||
      !generation ||
      inGraphPreview ||
      rejected ||
      tab?.active === false
    )
      return;
    if (embedded) return embedded.remember(inspected ?? subject);
    rememberInspection(
      router,
      route,
      visit,
      generation,
      owner,
      inspected && !sameTarget(subject, inspected) ? inspected : undefined,
    );
  }, [
    graphVisit,
    modeSwitch,
    subject,
    owner,
    currentMode,
    inGraphPreview,
    rejected,
    tab?.active,
    inspected,
    embedded,
    route,
    visit,
    generation,
    router,
  ]);
  const [choosing, setChoosing] = useState<{
    graph: GraphVisitSnapshot;
    transfer: boolean;
    run: (target: ProgressionTarget) => void;
    trigger: HTMLElement | null;
  }>();
  const paths = currentMode === "graph" ? unresolvedVisits(graphVisit) : undefined;
  function withPath(run: (target: ProgressionTarget) => void, transfer = false) {
    if (!paths || !graphKey || !graphVisit) return false;
    setChoosing({
      graph: graphVisit,
      transfer,
      run,
      trigger:
        document.activeElement instanceof HTMLElement ? document.activeElement : null,
    });
    return true;
  }
  const chooser = choosing && paths && graphVisit === choosing.graph;
  function dismissChooser() {
    choosing?.trigger?.focus({ preventScroll: true });
    setChoosing(undefined);
  }
  const headerTarget = currentMode === "graph" ? (inspected ?? subject) : subject;
  const [cleared, setCleared] = useState<{ visit: string; labels: string[] }>();
  const requestedInput = useRef<{ key: string; offset?: number }>(undefined);
  const heading = useRef<HTMLHeadingElement>(null);
  const breadcrumb = useRef<HTMLAnchorElement>(null);
  const breadcrumbOpener = useRef<string>(undefined);
  const content = useRef<HTMLDivElement>(null);
  const viewSwitch = useRef<HTMLDivElement>(null);
  const finderRegion = finder?.region;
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
  // A forward activation only. A scoped address can also be opened directly,
  // through a member, or from history, each with its own reading position.
  const graphOptionsVisit = useRef<string>(undefined);
  const takeGraphOptions = useCallback(() => {
    if (!graphOptionsVisit.current || graphOptionsVisit.current !== visit) return false;
    graphOptionsVisit.current = undefined;
    return true;
  }, [visit]);
  const requestedFocus = useRef<{ subject: string; options: boolean }>(undefined);
  const initialEntry = useRef(entry);
  const focusedEntry = useRef<string>(undefined);
  const lastGraphEntry = useRef<{ href: string; visit: string; followed: boolean }>(
    undefined,
  );
  const [pending, setPending] = useState<PendingActivation & { entry: string }>();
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
  const openingSubject = Boolean(
    livePending && !livePending.failure && !(livePending.edit && livePending.recovery),
  );
  useLayoutEffect(() => {
    const guard = serial.current;
    return () => {
      guard.request++;
    };
  }, [surfaceEntry, generation, rejected, tab?.activation, tab?.active]);

  useLayoutEffect(() => {
    if (finderOpen) {
      focusedEntry.current = undefined;
      lastGraphEntry.current = undefined;
      committingMode.current = undefined;
      return;
    }
    // On a reader remount, wait for the real toolbar host before consuming
    // this entry's focus restoration. The tab bar registers it during commit.
    if (tab?.active === false || !active || embedded?.toolbar === null) return;
    // A reference preview adds a same-address history step. Its drawer owns
    // focus until it returns to the original inspector link on this visit.
    if (inGraphPreview) return;
    const request = requestedFocus.current;
    const target = request?.subject;
    const followed = Boolean(route.state.atlasProgressionFollow);
    const lastGraph = lastGraphEntry.current;
    lastGraphEntry.current =
      currentMode === "graph" ? { href: route.href, visit, followed } : undefined;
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
          active.kind === "record" ? recordVisitSubject(active.detail) : active.subject,
        )
      : undefined;
    if (target === identity(active.subject)) {
      requestedFocus.current = undefined;
      const input = requestedInput.current;
      requestedInput.current = undefined;
      const field = input && progressionInputElement(content.current, input.key);
      if (field) {
        // A new path can replace entire sections or add a breadcrumb above
        // the picker. Keep the edited field at its position in its own pane.
        const pane = progressionScroller(field);
        if (pane && input.offset != null)
          pane.scrollTop +=
            field.getBoundingClientRect().top -
            progressionScrollBounds(pane).top -
            input.offset;
        // The reading tracker records the field's position on focus. Focus
        // after scrolling so later rows cannot restore its pre-edit position.
        field.focus({ preventScroll: true });
        return;
      }
      if (request?.options) {
        if (currentMode === "graph") return;
        const options = content.current?.querySelector<HTMLElement>(
          '[data-list-section="direct_options"]',
        );
        if (options) {
          revealListSection(options);
          return;
        }
      }
      heading.current?.focus({ preventScroll: true });
      if (embedded) heading.current?.scrollIntoView?.({ block: "nearest" });
    } else if (origin?.full && origin.entry === entry) {
      const link = viewSwitch.current
        ?.closest("header")
        ?.querySelector<HTMLElement>("[data-progression-transfer]");
      if (document.activeElement === document.body)
        link?.focus({ preventScroll: true });
    } else if (breadcrumbOpener.current === visit) {
      breadcrumbOpener.current = undefined;
      breadcrumb.current?.focus({ preventScroll: true });
    } else if (
      currentMode === "graph" &&
      origin?.entry !== entry &&
      (followed ||
        (lastGraph?.href === route.href &&
          (lastGraph.followed || lastGraph.visit === visit)))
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
      const findOpener = () => {
        if ("pathTrigger" in origin)
          return [
            ...pane.querySelectorAll<HTMLElement>("[data-progression-path-trigger]"),
          ].find(
            (button) => button.dataset.progressionPathTrigger === origin.pathTrigger,
          );
        if (origin.input) return progressionInputElement(pane, origin.input);
        const toolbar = embedded?.toolbar ?? pane.parentElement;
        if (origin.modifier)
          return toolbar?.querySelector<HTMLInputElement>(
            ".progression-modifier input",
          );
        return matchingOpenerLinks(origin.header ? toolbar : pane, origin.href)[
          origin.occurrence
        ];
      };
      const restore = () => {
        const link = findOpener();
        if (!link) return false;
        const scroller = progressionScroller(pane.firstElementChild ?? pane);
        if (scroller && origin.offset != null) {
          const position =
            link.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
          scroller.scrollTop += position - origin.offset;
        } else if (scroller && origin.scroll != null)
          scroller.scrollTop = origin.scroll;
        link.focus({ preventScroll: true });
        link.scrollIntoView?.({ block: "nearest" });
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
    embedded,
    route.href,
    route.state.atlasProgressionFollow,
    inGraphPreview,
    router,
    tab?.active,
    tabId,
    visit,
  ]);

  const cancelActivation = useCallback(() => {
    finder?.cancel();
    committingMode.current = undefined;
    setPending(undefined);
    setModeSwitch(undefined);
    return beginIntent();
  }, [beginIntent, finder]);

  useLayoutEffect(() => {
    if (tab?.active === false) return;
    return onReferenceOpening(router, cancelActivation);
  }, [router, tab?.active, cancelActivation]);
  // Let the reader move on while a decision is being prepared. An old
  // response must not take the reader back to a choice they left.
  useLayoutEffect(() => {
    if (!openingSubject || !(livePending?.openOptions || livePending?.edit)) return;
    const { trigger } = livePending;
    const surface = trigger.closest(".progression-graph__body") ?? content.current;
    if (!surface) return;
    const listeners = new AbortController();
    const stop = (event: Event) => {
      if (
        livePending.edit &&
        !(
          event.target instanceof HTMLElement &&
          event.target.matches("[data-list-section]")
        )
      )
        return;
      if (event.type === "focusin" && event.target === trigger) return;
      cancelActivation();
    };
    const events = livePending.edit
      ? ["focusin"]
      : ["focusin", "pointerdown", "keydown", "wheel", "touchmove"];
    for (const type of events)
      surface.addEventListener(type, stop, { capture: true, signal: listeners.signal });
    return () => listeners.abort();
  }, [cancelActivation, livePending, openingSubject]);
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

  // Keep the staged graph mounted until the reader observes the new mode.
  // A bookmark replacement can also give the same visit a fresh entry key.
  if (embedded && currentMode && modeSwitch?.request.mode === currentMode)
    setModeSwitch(undefined);

  const commitMode = useCallback(
    async (request: ModeRequest) => {
      if (!active) return;
      if (embedded) {
        embedded.changeMode(request.mode, request.destination);
        return;
      }
      const destination = progressionDestination(
        request.destination ?? active.subject,
        request.mode,
        request.destination ? undefined : active.focus,
      );
      const expectedHref = destinationHref(destination);
      // Focus restoration can consume the view transition before navigation resolves.
      rememberingMode.current = request.intent;
      await router.navigate({
        ...destination,
        replace: true,
        resetScroll: false,
        state: (state) => ({
          ...state,
          atlasProgressionVisit: visit,
          atlasProgressionBookmark: undefined,
        }),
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
    [active, embedded, router, visit],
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
        subject: identity(request.destination ?? active.subject),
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
    modeSwitch?.request.intent === intentRevision &&
    modeSwitch.request.mode !== currentMode &&
    tab?.active !== false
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
    resolved?: ProgressionTarget,
  ) {
    if (!active || !generation || rejected || tab?.active === false) return;
    if (mode === (currentMode ?? "list")) {
      cancelActivation();
      return;
    }
    if (openMode?.request.mode === mode && openMode.error == null) return;
    if (
      mode === "list" &&
      !resolved &&
      withPath((target) =>
        requestMode(mode, rememberScroll, prepareList, recoveryTrigger, target),
      )
    )
      return;
    const inspected = resolved ?? graphInspectionTarget(graphVisit);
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
        (!!embedded ||
          client.getQueryData<Awaited<ReturnType<typeof getReadiness>>>(["readiness"])
            ?.artifact_generation === generation),
    };
    if (
      mode === "list" &&
      inspected &&
      !sameTarget(active.subject, inspected) &&
      graphKey
    ) {
      // A Graph selection can be different from the URL's canvas root. Stage
      // that exact target and transfer the canvas without editing its contents.
      request.destination = inspected;
      setModeSwitch({ request });
      const stage = async () => {
        const [next] = await Promise.all([
          client.fetchQuery(workspaceRoot(client, generation, inspected, "list")),
          preparePath(client, inspected, generation),
        ]);
        if (!request.current()) return;
        const selection = workspaceVisitSubject(next);
        if (next.kind === "record") {
          await prepareProgressionList(
            client,
            next.detail.selected.record_key,
            generation,
            next.detail.visitScope,
            true,
          );
        }
        if (!request.current()) return;
        const snapshot = client.getQueryData<GraphVisitSnapshot>(graphKey);
        const current = graphInspectionTarget(snapshot);
        if (!snapshot || !current || !sameTarget(inspected, current)) {
          cancelActivation();
          return;
        }
        client.setQueryData(
          progressionVisitKey(scoped, generation, selection, "graph"),
          snapshot,
        );
        finishMode(request);
      };
      void stage().catch((error: unknown) => finishMode(request, error));
      return;
    }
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
    follow: embedded?.follow,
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
  function captureOpener(trigger: HTMLElement): ProgressionOpener | undefined {
    const sectionKey = trigger.closest<HTMLElement>("[data-progression-pages]")?.dataset
      .progressionPages;
    const key = sectionKey ? (JSON.parse(sectionKey) as QueryKey) : undefined;
    const section = key ? client.getQueryData<InfiniteData<unknown>>(key) : undefined;
    const scroller = progressionScroller(
      content.current?.firstElementChild ?? content.current,
    );
    // The popover link is destroyed on navigation. Restore its persistent button.
    const pathTrigger = trigger.closest<HTMLElement>("[data-progression-path-choice]")
      ?.dataset.progressionPathChoice;
    if (pathTrigger) return { pathTrigger, entry, scroll: scroller?.scrollTop };
    const input = trigger.closest<HTMLElement>("[data-progression-input]")?.dataset
      .progressionInput;
    if (input) return { modifier: true, input, entry, scroll: scroller?.scrollTop };
    return trigger instanceof HTMLAnchorElement ||
      trigger.closest(".progression-modifier")
      ? {
          entry,
          ...(trigger instanceof HTMLAnchorElement
            ? {
                href: trigger.href,
                header: !content.current?.contains(trigger),
                occurrence: matchingOpenerLinks(
                  content.current?.contains(trigger)
                    ? content.current
                    : (embedded?.toolbar ?? content.current?.parentElement ?? null),
                  trigger.href,
                ).indexOf(trigger),
              }
            : { modifier: true as const }),
          scroll: scroller?.scrollTop,
          offset:
            scroller &&
            trigger instanceof HTMLAnchorElement &&
            content.current?.contains(trigger)
              ? trigger.getBoundingClientRect().top -
                scroller.getBoundingClientRect().top
              : undefined,
          section:
            key && section && section.pages.length > 1
              ? { key, data: section }
              : undefined,
        }
      : undefined;
  }

  async function prepare(intent: SubjectActivation) {
    if (!generation || rejected || tab?.active === false) return;
    const request = beginIntent();
    // The recovery link is the opener. Keep it mounted for focus checks
    // and local retry while its destination is being prepared.
    const offered = livePending?.recovery;
    const recovery =
      !intent.edit &&
      offered &&
      sameTarget(intent.destination, {
        ...offered.link.subject,
        visit_scope: offered.link.visit_scope,
      })
        ? offered
        : undefined;
    setPending({
      ...intent,
      entry: surfaceEntry,
      failure: undefined,
      recovery,
    });
    const currentReference = () =>
      request === serial.current.request &&
      !rejectedReferenceGeneration(client, generation) &&
      (!!embedded ||
        client.getQueryData<Awaited<ReturnType<typeof getReadiness>>>(["readiness"])
          ?.artifact_generation === generation);
    const snapshot = () =>
      graphKey && client.getQueryData<GraphVisitSnapshot>(graphKey);
    const sameInspection = () => {
      if (!intent.edit || intent.mode !== "graph") return true;
      const target = graphInspectionTarget(snapshot());
      return !!target && sameTarget(target, intent.destination);
    };
    const current = () =>
      currentReference() &&
      sameInspection() &&
      canFocusTabElement(
        intent.fromResults ? (finderRegion?.current ?? null) : intent.trigger,
      ) &&
      (router.state.location.state.__TSR_key ?? router.state.location.href) === entry;
    const opener =
      !intent.fromResults && active ? captureOpener(intent.trigger) : undefined;
    try {
      const { mode, edit } = intent;
      let destination = intent.destination;
      let cleared: string[] | undefined;
      if (edit) {
        const result = await client.fetchQuery(
          progressionContextQuery(destination, generation, edit.change),
        );
        if (!current()) return;
        if (result.recovery) {
          setPending({
            ...intent,
            entry: surfaceEntry,
            failure: undefined,
            recovery: { sourceId: intent.sourceId, link: result.recovery },
          });
          return;
        }
        destination = { ...result.target, visit_scope: result.visit_scope };
        if (sameTarget(destination, intent.destination)) {
          setPending(undefined);
          return;
        }
        cleared = result.cleared;
        client.setQueryData(
          progressionContextQuery(destination, generation).queryKey,
          result,
        );
      }
      const link = edit ? progressionDestination(destination, mode) : intent.link;
      const [next, context] = await Promise.all([
        client.fetchQuery(
          workspaceRoot(client, generation, destination, mode, intent.focus),
        ),
        preparePath(client, destination, generation),
        mode === "graph" && intent.fromResults && destination.kind === "record"
          ? client.fetchQuery(
              progressionGraphIncomingQuery(
                destination.record_key,
                generation,
                destination.visit_scope,
              ),
            )
          : undefined,
      ]);
      const remembered =
        edit &&
        owner &&
        active &&
        readListState(
          client,
          scoped,
          generation,
          owner,
          active.subject,
          destination,
          mode ?? "list",
        );
      let seedGraph: ((client: QueryClient, visit: string) => void) | undefined;
      if (mode === "graph") {
        const host = canFocusTabElement(content.current)
          ? content.current
          : (finderRegion?.current ?? null);
        if (!host || !current()) return;
        const session = import("./ProgressionGraph");
        if (next.kind === "record") {
          const [{ prepareProgressionGraph }, root] = await Promise.all([
            session,
            prepareRecordProgressionGraph(client, next.detail),
          ]);
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(
            root,
            host,
            edit ? snapshot : undefined,
            client,
          );
        } else {
          const { prepareProgressionGraph } = await session;
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(
            next,
            host,
            edit ? snapshot : undefined,
            client,
          );
        }
      } else if (next.kind === "record") {
        await prepareProgressionList(
          client,
          next.detail.selected.record_key,
          generation,
          next.detail.visitScope,
          !!edit,
        );
      }
      const prior = snapshot();
      const carried =
        mode !== "graph" && !intent.fromResults && prior?.frame
          ? (await import("./progressionGraphSession")).transferGraph(
              prior,
              destination,
              context.anchor,
              generation,
            )
          : undefined;
      if (!current()) return;
      const origin = intent.fromResults
        ? await finder?.prepare(currentReference)
        : resultsOrigin;
      if (intent.fromResults && !origin) return;
      const nextVisit = crypto.randomUUID();
      const scopedVisit = scopeProgressionVisit(router, nextVisit);
      seedGraph?.(client, scopedVisit);
      const selection = workspaceVisitSubject(next);
      if (carried)
        client.setQueryData(
          progressionVisitKey(scopedVisit, generation, selection, "graph"),
          carried,
        );
      if (remembered?.view)
        client.setQueryData(
          progressionVisitKey(scopedVisit, generation, selection, "view"),
          remembered.view,
        );
      if (remembered?.expanded)
        client.setQueryData(
          progressionVisitKey(scopedVisit, generation, selection, "expanded"),
          remembered.expanded,
        );
      if (
        next.kind === "requirement" &&
        active?.kind === "record" &&
        !intent.fromResults
      ) {
        client.setQueryData<ProviderDisclosures>(
          progressionVisitKey(scopedVisit, generation, next.subject, "expanded"),
          { origin: active.detail.selected.record_key, overrides: {} },
        );
      }
      const options = Boolean(
        intent.openOptions &&
        ((next.kind === "choice" && next.overview.options) ||
          (next.kind === "requirement" && isCollection(next.subject, context))),
      );
      if (options && mode === "graph") graphOptionsVisit.current = nextVisit;
      requestedFocus.current = { subject: identity(next.subject), options };
      const focused = document.activeElement?.closest<HTMLElement>(
        "[data-progression-input]",
      );
      const focusedKey =
        focused?.parentElement === intent.trigger.parentElement
          ? focused?.dataset.progressionInput
          : undefined;
      const inputKey = edit && (focusedKey ?? opener?.input ?? edit.change.input);
      const field =
        inputKey && progressionInputElement(intent.trigger.parentElement, inputKey);
      const pane = field && progressionScroller(field);
      requestedInput.current = inputKey
        ? {
            key: inputKey,
            offset:
              field && pane
                ? field.getBoundingClientRect().top - progressionScrollBounds(pane).top
                : undefined,
          }
        : undefined;
      setCleared(cleared?.length ? { visit: nextVisit, labels: cleared } : undefined);
      setPending(undefined);
      if (embedded) {
        if (active && opener)
          progressionOpener(
            router,
            client,
            visit,
            generation,
            active.kind === "record"
              ? recordVisitSubject(active.detail)
              : active.subject,
            opener,
          );
        embedded.open(nextVisit, destination, mode ?? "list");
        return;
      }
      const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
        if (!opener || !active || toLocation.state.atlasProgressionVisit !== nextVisit)
          return;
        progressionOpener(
          router,
          client,
          visit,
          generation,
          active.kind === "record" ? recordVisitSubject(active.detail) : active.subject,
          opener,
        );
      });
      try {
        await router.navigate({
          ...link,
          resetScroll: false,
          state: {
            atlasProgressionVisit: nextVisit,
            atlasProgressionResultsOrigin: origin,
          },
        });
      } finally {
        stop();
      }
    } catch (error) {
      if (current())
        setPending(
          isSharedFailure(error)
            ? undefined
            : {
                ...intent,
                recovery,
                entry: surfaceEntry,
                failure: { error, refresh: progressionNeedsReload(error) },
              },
        );
    } finally {
      if (request === serial.current.request && !current()) setPending(undefined);
    }
  }

  const subjectHeader = subject && {
    withPath,
    ambiguous: !!paths,
    heading,
    embedded: embedded && {
      ...embedded,
      full: (trigger: HTMLElement) => {
        cancelActivation();
        if (!withPath((target) => embedded.full(trigger, target), true))
          embedded.full(trigger, headerTarget);
      },
    },
    breadcrumb,
    onBreadcrumb: () => {
      cancelActivation();
      breadcrumbOpener.current = visit;
    },
    resultsOrigin,
    general:
      active?.kind === "requirement" && active.overview.general_companion
        ? {
            node: active.overview.general_companion,
            missing:
              active.overview.incoming.next_offset == null &&
              !active.overview.incoming.facts?.length &&
              active.overview.incoming.links.every(
                (link) => link.route.kind === "reference",
              ),
          }
        : undefined,
    name:
      active?.kind === "record"
        ? active.detail.record.title
        : ((active?.kind === "requirement"
            ? active.overview.attribute?.title
            : undefined) ??
          active?.overview.node.label ??
          "Progression"),
    spellSearch:
      active?.kind === "requirement" ? active.overview.node.spell_search : undefined,
    attribute: active?.kind === "requirement" ? active.overview.attribute : undefined,
    context:
      active?.kind === "requirement"
        ? (active.overview.context ?? undefined)
        : active?.kind === "record" && active.detail.record.identity && !embedded?.outer
          ? [
              active.detail.record.identity.kind,
              active.detail.record.identity.spell_rank != null
                ? "Rank " + active.detail.record.identity.spell_rank
                : active.detail.record.level != null
                  ? "Level " + active.detail.record.level
                  : undefined,
              active.detail.record.identity.source,
            ]
              .filter(Boolean)
              .join(" · ")
          : undefined,
    navigation:
      active?.kind === "record"
        ? active.detail.selected
        : active?.kind === "requirement"
          ? (active.overview.node.navigation ?? undefined)
          : undefined,
    subject: headerTarget ?? subject,
    mode: currentMode,
    focus:
      active && headerTarget && sameTarget(headerTarget, active.subject)
        ? active.focus
        : undefined,
    preparing: !active,
    rules: active?.kind === "record" ? active.rules : undefined,
  };
  const renderSubject: WorkspaceProgressionLayout = (viewControl, body) =>
    subjectHeader && (
      <ProgressionSubjectFrame
        header={subjectHeader}
        viewControl={
          <GraphPathChooser
            open={!!chooser}
            onDismiss={dismissChooser}
            content={
              <>
                {chooser &&
                  paths.map((arrival) => {
                    const target = arrivalTarget(graphVisit, arrival);
                    const transfer = choosing.transfer && embedded;
                    return (
                      <Button
                        key={arrival.step.offer}
                        type="text"
                        href={
                          transfer
                            ? destinationHref(
                                progressionDestination(target, currentMode),
                              )
                            : undefined
                        }
                        target={transfer && transfer.newTab ? "_blank" : undefined}
                        rel={transfer && transfer.newTab ? "noopener" : undefined}
                        onClick={(event) => {
                          if (
                            !graphKey ||
                            !graphVisit.frame ||
                            (transfer && !isPrimaryActivation(event))
                          )
                            return;
                          event.preventDefault();
                          const anchor =
                            graphVisit.selected ?? graphVisit.frame.graph.anchor;
                          client.setQueryData<GraphVisitSnapshot>(
                            graphKey,
                            (old) =>
                              old && {
                                ...old,
                                active: { anchor, offer: arrival.step.offer, target },
                              },
                          );
                          dismissChooser();
                          choosing.run(target);
                        }}
                      >
                        {arrival.label}
                      </Button>
                    );
                  })}
                <Button size="small" onClick={dismissChooser}>
                  Cancel
                </Button>
              </>
            }
          >
            <div>{viewControl}</div>
          </GraphPathChooser>
        }
        body={body}
        content={content}
        viewSwitch={viewSwitch}
      />
    );

  const detail = (
    <>
      {cleared?.visit === visit && (
        <div role="status">
          No longer available on this path — {cleared.labels.join(", ")}.
        </div>
      )}
      {!rejected && subjectHeader && !active && (
        <ProgressionSubjectFrame
          header={subjectHeader}
          viewControl={<ProgressionModeControl mode={currentMode ?? "list"} disabled />}
          content={content}
          viewSwitch={viewSwitch}
        />
      )}
      {!rejected && active && (
        <SubjectReferences embedded={!!embedded} generation={active.generation}>
          {active.kind === "record" ? (
            <RecordProgressionWorkspace
              key={visit}
              group={active.group}
              detail={active.detail}
              visit={visit}
              fillPane={!embedded}
              reloadLabel={reloadLabel}
              transition={workspaceMode}
              onReload={onReload}
              renderLayout={renderSubject}
            />
          ) : (
            <RequirementProgression
              visitScope={active.subject.visit_scope}
              key={visit}
              generation={active.generation}
              overview={active.overview}
              visit={visit}
              fillPane={!embedded}
              reloadLabel={reloadLabel}
              transition={workspaceMode}
              onReload={onReload}
              renderLayout={renderSubject}
            />
          )}
        </SubjectReferences>
      )}
    </>
  );
  return (
    <ProgressionActivation
      value={{
        mode: finderOpen ? progressionPreferredMode(router) : currentMode,
        readerSelection: embedded?.readerSelection,
        takeGraphOptions,
        requestGraphOptions: (nextVisit) => {
          graphOptionsVisit.current = nextVisit;
        },
        pending: livePending,
        reload: onReload,
        activate: (intent) => void prepare(intent),
        browse: (trigger) => {
          cancelActivation();
          if (!active) return;
          progressionOpener(
            router,
            client,
            visit,
            active.generation,
            active.kind === "record"
              ? recordVisitSubject(active.detail)
              : active.subject,
            captureOpener(trigger),
          );
        },
        cancel: cancelActivation,
        revision: intentRevision,
        isCurrent: isCurrentIntent,
        retry: () => {
          if (livePending?.failure?.refresh) {
            setPending(undefined);
            void reload();
          } else if (livePending) void prepare(livePending);
        },
      }}
    >
      {children ? (
        <WorkspaceShell
          render={children}
          detail={detail}
          openingSubject={openingSubject}
          cancelActivation={cancelActivation}
          onReload={onReload}
        />
      ) : (
        detail
      )}
    </ProgressionActivation>
  );
}

type ShellRenderer = NonNullable<WorkspaceProps["children"]>;
function WorkspaceShell({
  render,
  ...view
}: Parameters<ShellRenderer>[0] & { render: ShellRenderer }) {
  return render(view);
}

function SubjectReferences({
  embedded,
  generation,
  children,
}: {
  embedded: boolean;
  generation: string;
  children: ReactNode;
}) {
  return embedded ? (
    children
  ) : (
    <ReferenceHelpHost generation={generation}>{children}</ReferenceHelpHost>
  );
}

function RecordProgressionWorkspace({
  group,
  detail,
  fillPane,
  reloadLabel,
  visit,
  transition,
  onReload,
  renderLayout,
}: {
  detail: ProgressionRecordRoot;
  group?: FocusedGroup;
  fillPane: boolean;
  reloadLabel: string;
  visit: string;
  transition: WorkspaceProgressionMode;
  onReload: () => void;
  renderLayout: WorkspaceProgressionLayout;
}) {
  const onReference = useReferenceRecordNavigation();
  if (!onReference) return null;
  return (
    <RecordProgression
      {...group}
      detail={detail}
      onReference={onReference}
      onReload={onReload}
      reloadLabel={reloadLabel}
      workspace={{ visit, transition, renderLayout, fillPane }}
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
  const slot = header.embedded?.toolbar;
  const controls = (
    <ProgressionSubjectHeader
      {...header}
      viewControl={
        <>
          <div ref={viewSwitch}>{viewControl}</div>
          {slot && (
            <div className="progression-page__list-controls" ref={setListControls} />
          )}
        </>
      }
    />
  );
  return (
    <div
      className="progression-page__detail"
      data-embedded={!!header.embedded}
      data-mode={header.mode ?? "list"}
    >
      {slot === null ? null : slot ? (
        createPortal(controls, slot)
      ) : (
        <>
          {controls}
          <div className="progression-page__list-controls" ref={setListControls} />
        </>
      )}
      <div className="progression-page__main" ref={content}>
        <ProgressionListControls value={listControls}>{body}</ProgressionListControls>
      </div>
    </div>
  );
}

function ModifierSelector({
  attribute,
}: {
  attribute: NonNullable<RequirementOverview["attribute"]>;
}) {
  const activation = useContext(ProgressionActivation);
  const sourceId = useId();
  const host = useRef<HTMLDivElement>(null);
  const failure =
    activation?.pending?.sourceId === sourceId && activation.pending.failure;
  return (
    <div ref={host} className="progression-modifier">
      <span id={sourceId}>Required modifier</span>
      <Select
        aria-labelledby={sourceId}
        value={attribute.minimum}
        virtual={false}
        options={attribute.modifiers.map(({ minimum }) => ({
          value: minimum,
          label: "+" + minimum,
        }))}
        onSelect={(value) => {
          const trigger = host.current?.querySelector("input");
          const option = attribute.modifiers.find((m) => m.minimum === value);
          if (!trigger || !option || !activation) return;
          if (value === attribute.minimum) {
            activation.cancel();
            return;
          }
          const destination = { kind: "requirement" as const, key: option.key };
          activation.activate({
            destination,
            label: attribute.title + " (+" + value + ")",
            mode: activation.mode,
            sourceId,
            trigger,
            link: progressionDestination(destination, activation.mode),
          });
        }}
      />
      {failure && (
        <span role="alert">
          Could not open {activation.pending?.label}.{" "}
          <Button size="small" onClick={activation.retry}>
            {failure.refresh ? "Refresh reference data" : "Retry"}
          </Button>
        </span>
      )}
    </div>
  );
}

function ProgressionSubjectHeader({
  withPath,
  ambiguous,
  heading,
  embedded,
  breadcrumb,
  onBreadcrumb,
  resultsOrigin,
  name,
  spellSearch,
  attribute,
  context,
  general,
  navigation,
  subject,
  mode,
  focus,
  viewControl,
  preparing,
  rules,
}: {
  embedded?: EmbeddedHost;
  withPath: (run: (target: ProgressionTarget) => void) => boolean;
  ambiguous: boolean;
  heading: React.RefObject<HTMLHeadingElement | null>;
  breadcrumb: React.RefObject<HTMLAnchorElement | null>;
  onBreadcrumb: () => void;
  resultsOrigin?: ProgressionResultsOrigin;
  name: string;
  spellSearch?: RequirementOverview["node"]["spell_search"];
  attribute?: RequirementOverview["attribute"];
  context?: string;
  general?: {
    node: NonNullable<RequirementOverview["general_companion"]>;
    missing: boolean;
  };
  navigation?: RecordNavigationView;
  subject: ProgressionTarget;
  mode?: ProgressionMode;
  focus?: ProgressionFocus;
  viewControl: ReactNode;
  preparing?: boolean;
  rules?: { title: string; navigation: RecordNavigationView };
}) {
  const onReference = useReferenceRecordNavigation();
  const { message } = App.useApp();
  const Heading = embedded ? "h2" : "h1";
  const rulesInHeader =
    embedded?.headerRules &&
    rules &&
    sameSelection(rules.navigation, embedded.headerRules);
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
  async function copyLink(target = subject) {
    const href = destinationHref(progressionDestination(target, mode, focus));
    try {
      await navigator.clipboard.writeText(new URL(href, window.location.origin).href);
      void message.success("Link copied");
    } catch {
      void message.error("Could not copy the progression link.");
    }
  }
  return (
    <header
      className={
        embedded
          ? "progression-page__subject"
          : "progression-page__subject atlas-title-row"
      }
      aria-busy={preparing || undefined}
      data-pivot={(!!embedded && (!embedded.outer || !!embedded.back)) || undefined}
    >
      <div
        className={
          embedded?.outer && !embedded.back && !attribute
            ? "sr-only"
            : "progression-page__identity"
        }
      >
        {embedded ? (
          embedded.back && (
            <PaneIconButton
              label="Back to previous progression"
              icon={<ArrowLeft size={16} />}
              onClick={embedded.back}
            />
          )
        ) : (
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
        )}
        <Heading
          className={
            embedded?.outer && embedded.back && !attribute
              ? "sr-only"
              : embedded
                ? undefined
                : "atlas-title"
          }
          ref={heading}
          tabIndex={-1}
        >
          {preparing ? <span className="sr-only">{name}</span> : name}
        </Heading>
        {attribute && <ModifierSelector attribute={attribute} />}
        {context && <p>{context}</p>}
        {mode !== "graph" && spellSearch && (
          <p>
            <SpellListBrowse action={spellSearch} />
          </p>
        )}
        {general && (
          <p>
            {general.missing && (
              <>No verified way to meet this specific requirement. </>
            )}
            <ProgressionSubjectLink
              subject={general.node.subject}
              label={general.node.label}
            >
              {general.node.fact?.kind === "companion" &&
              general.node.fact.capability === "animal_companion"
                ? "General animal companion options"
                : "General construct companion options"}
            </ProgressionSubjectLink>
          </p>
        )}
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
            onClick={() => {
              if (!withPath(copyLink)) void copyLink();
            }}
          />
          {embedded && ambiguous && (
            <PaneIconButton
              outlined
              data-progression-transfer=""
              label={
                embedded.newTab
                  ? "Open this path in Characters in a new tab"
                  : "Open this path in Characters"
              }
              icon={<ExternalLink size={16} />}
              disabled={preparing}
              onClick={(event) => embedded.full(event.currentTarget)}
            />
          )}
          {embedded && !ambiguous && (
            <PaneIconLink
              outlined
              href={destinationHref(progressionDestination(subject, mode, focus))}
              data-progression-transfer=""
              label={
                embedded.newTab
                  ? "Open this path in Characters in a new tab"
                  : "Open this path in Characters"
              }
              target={embedded.newTab ? "_blank" : undefined}
              rel={embedded.newTab ? "noopener" : undefined}
              icon={<ExternalLink size={16} />}
              disabled={preparing}
              onClick={(event) => {
                if (isPrimaryActivation(event)) {
                  event.preventDefault();
                  embedded.full(event.currentTarget);
                }
              }}
            />
          )}
          {rules && !rulesInHeader && (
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
          {record && !embedded?.outer && (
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

import { progressionContextQuery } from "./progressionContextQueries";
import { ProgressionPathSections } from "./progressionContext";
import { ProgressionWays } from "./ProgressionListLinks";
import { comparesOptions } from "./progressionRoute";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import {
  ListLink,
  ListLinks,
  Qualifications,
  RequirementLink,
} from "./ProgressionListLinks";
import type { ProgressionLinkView } from "../../generated/atlas";
import { useCompleteList, useFirstListPage } from "./progressionListReads";
import { ProgressionAccessRows } from "./ProgressionAccessRows";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import type { AccessGroup } from "./progressionAccessGroups";
import { ProgressionEntryEvidence } from "./ProgressionEntryEvidence";
import { progressionScrollBounds, progressionScroller } from "./progressionScroller";
import {
  ProgressionReadStatus,
  listTarget,
  markListTarget,
  rememberModeScroll,
  type ListTarget,
  ProgressionListHeading,
  ProgressionListCount,
  type ListPart,
  ProgressionListLayout,
  ProgressionListSection,
} from "./ProgressionListLayout";
import {
  presentation,
  accessSection,
  withOutcomes,
  groupedSections,
  featLevelLabel,
  sectionTitles,
  section as describeSection,
  featDestination,
} from "./progressionSections";
import { ProgressionOutcomes, SpellPoolLink } from "./ProgressionOutcomes";
import { ProgressionCasting } from "./ProgressionCasting";
import { Select } from "antd";
import {
  lazy,
  Suspense,
  useCallback,
  useContext,
  useLayoutEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import {
  keepPreviousData,
  useInfiniteQuery,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionPrerequisiteBranchView,
  ProgressionAccessEntryView,
  ProgressionEntryView,
  ProgressionAccessPageView,
  ProgressionFeatGroupPool,
  ProgressionFeatGroupSelection,
  ProgressionAccessOccurrenceView,
  ProgressionPoolId,
  ProgressionPageView,
  ProgressionGraphLinkView,
  ProgressionGraphPageView,
  ProgressionSubjectView,
  ProgressionFamilyDetails,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import { LoadingStatus, useDelayedLoading } from "../ui/LoadingStatus";
import { PaneIconButton } from "../ui/actions/PaneAction";
import type { RecordReferenceHandler } from "./PreparedContent";
import { connectionRuleLink } from "./progressionRuleLinks";
import { ProgressionError } from "./ProgressionError";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import {
  ProgressionDisclosure,
  ProgressionReadLink,
  ProgressionProviderColumns,
  ProgressionRelationshipIdentity,
} from "./ProgressionRelationship";
import {
  accessSelector,
  poolMemberLevel,
  providerComparison,
  levelGroupFacts,
  distinctPrintedLevel,
  routeLevelFact,
  progressionLevelFacts,
  routeLevel,
  accessRouteNotes,
  declarationRows,
  relationshipNotes,
  qualificationDetails,
  selectorSummary,
  sharedSelectionLevel,
  selectionDetails,
} from "./progressionAccessPresentation";
import { ClassAdvancement } from "./ReferenceProfiles";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import {
  conditionRows,
  establishedFacts,
  nestedRequirements,
  flatPrerequisites,
  sharedPrerequisite,
  qualifiedRecord,
  requirementChildren,
  walkProgressionRequirements,
} from "./progressionRequirements";
import {
  followProgressionVisit,
  progressionVisitKey,
  recordVisitSubject,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  type ProgressionFeatLevel,
  type ContributionFocus,
  type ProgressionViewState,
} from "./progressionVisit";
import { recordReadingVisit, useRecordReadingVisit } from "./recordExploreLocation";
import {
  optionPagesQuery,
  progressionFeatGroupsQuery,
  selectionLevel,
  type ProgressionRecordRoot,
  type ProgressionContributionRead,
  progressionResultsQuery,
  progressionAccessQuery,
  prepareProgressionList,
  progressionListQueries,
  progressionConnectionsQuery,
  progressionListSelection,
  type ConnectionRead,
  type RecordListSection,
  archetypeAdditionalDependentsQuery,
  progressionQuery,
} from "./recordExploreQueries";

import {
  attributeAndSkills,
  requirementPhrase,
} from "./progressionRequirementPresentation";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
interface ProgressionContext {
  initialPage?: ProgressionGraphPageView;
  visitScope?: string;
  parent?: Parameters<typeof recordCaptions>[1] & { level?: number | null };
  generation: string;
  ancestors: readonly string[];
  path: readonly string[];
  shownPrerequisiteKeys: ReadonlySet<string>;
  prerequisiteBranches?: readonly ProgressionPrerequisiteBranchView[];
  expandedBranches: readonly string[];
  setBranchExpanded: (key: string, open: boolean) => void;
  rememberHandoff: (key: string) => void;
  restoreHandoff: (key: string, link: HTMLElement) => void;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}

type ProgressionEntry = ProgressionPageView["entries"][number];
type ProgressionWitness = ProgressionEntry["witnesses"][number];
const NO_EXPANDED_BRANCHES: readonly string[] = [];
const NO_SHOWN_PREREQUISITES: ReadonlySet<string> = new Set();

export function RecordProgression(
  props: Parameters<typeof RecordProgressionContent>[0],
) {
  const rejected = useRejectedReferenceGeneration(props.detail.artifact_generation);
  return rejected ? (
    <ProgressionError
      error={rejected}
      onReload={props.onReload}
      reloadLabel={props.reloadLabel}
    />
  ) : (
    <RecordProgressionContent {...props} />
  );
}

function useListBranches(
  visit: string,
  generation: string,
  visitSubject: ProgressionTarget | RecordNavigationView,
  cancel?: () => void,
) {
  const client = useQueryClient();
  // A spell collection shares a requirement with provider disclosures.
  // Its expandable member rows use their own independent list of paths.
  const historyKey = progressionVisitKey(
    visit,
    generation,
    visitSubject,
    "kind" in visitSubject && visitSubject.kind === "requirement"
      ? "member-expansion"
      : "expanded",
  );
  const { data: expandedBranches } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: historyKey,
    queryFn: () => NO_EXPANDED_BRANCHES,
    initialData: NO_EXPANDED_BRANCHES,
    enabled: false,
  });
  const viewKey = useMemo(
    () => progressionVisitKey(visit, generation, visitSubject, "view"),
    [generation, visitSubject, visit],
  );
  const entry: ProgressionViewState = {
    scroll: {},
  };
  const { data: view } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: viewKey,
    queryFn: () => entry,
    initialData: entry,
    enabled: false,
  });
  const restoredHandoff = useRef<{ visitKey: typeof viewKey; linkKey: string }>(
    undefined,
  );
  const rememberHandoff = useCallback(
    (key: string) => {
      client.setQueryData<ProgressionViewState>(
        viewKey,
        (current) => current && { ...current, handoffFocus: key },
      );
    },
    [client, viewKey],
  );
  const restoreHandoff = useCallback(
    (key: string, link: HTMLElement) => {
      const current = client.getQueryData<ProgressionViewState>(viewKey);
      if (current?.handoffFocus !== key) return;
      const restored = restoredHandoff.current;
      if (restored?.visitKey === viewKey && restored.linkKey === key) return;
      // Keep the bookmark for later history traversal, but restore it once per mount.
      restoredHandoff.current = { visitKey: viewKey, linkKey: key };
      // A deeply expanded row may mount after the reader has already accepted input.
      if (link.ownerDocument.activeElement === link.ownerDocument.body)
        link.focus({ preventScroll: true });
    },
    [client, viewKey],
  );
  function setBranchExpanded(key: string, open: boolean) {
    if (expandedBranches.includes(key) !== open) cancel?.();
    client.setQueryData<readonly string[]>(historyKey, (current) => {
      if (!current || current.includes(key) === open) return current;
      return open ? [...current, key] : current.filter((item) => item !== key);
    });
  }

  return {
    view,
    viewKey,
    branches: { expandedBranches, setBranchExpanded, rememberHandoff, restoreHandoff },
  };
}

function RecordProgressionContent({
  detail,
  initialFocus,
  initialContribution,
  onReference,
  onReload,
  reloadLabel,
  workspace,
}: {
  detail: ProgressionRecordRoot;
  initialFocus?: ContributionFocus;
  initialContribution?: ProgressionContributionRead;
  workspace: {
    visit: string;
    transition: WorkspaceProgressionMode;
    fillPane: boolean;
    renderLayout: WorkspaceProgressionLayout;
  };
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const generation = detail.artifact_generation;
  const router = useAtlasRouter();
  const readingVisit = useRecordReadingVisit();
  const visit = scopeProgressionVisit(router, workspace.visit);
  const transition = workspace.transition;
  const client = useQueryClient();
  const selection = detail.selected;
  const visitSubject = useMemo(
    () => recordVisitSubject({ selected: selection, visitScope: detail.visitScope }),
    [selection, detail.visitScope],
  );
  const { view, viewKey, branches } = useListBranches(
    visit,
    generation,
    visitSubject,
    transition.cancel,
  );
  useLayoutEffect(
    () => retainProgressionVisit(router, client, visit, generation, visitSubject),
    [router, client, visit, generation, visitSubject],
  );
  const [target, setTarget] = useState<ListTarget>();
  // A focused group can render before either outgoing stream. Only seed it
  // from the same provider and binding as the active List or Graph visit.
  const initialPage =
    initialContribution?.artifact_generation === generation &&
    initialContribution.record.navigation.record_key === selection.record_key &&
    initialContribution.visit_scope === detail.visitScope
      ? initialContribution.result.page
      : undefined;
  const initialRoute = initialPage?.links.find(
    (link) =>
      link.contribution?.group_id === initialFocus?.group &&
      link.contribution?.decision_id === initialFocus?.decision &&
      (!initialFocus?.member || link.route.id === initialFocus.member),
  );
  const focused =
    initialFocus && initialRoute
      ? {
          focus: initialFocus,
          section: accessSection(initialRoute.route, false).key,
          explicit: true,
        }
      : undefined;
  const mode = transition.mode;
  const switchingFrom = useRef<ProgressionMode>(undefined);
  const preparingGraph = mode === "list" && transition.pending === "graph";
  const stagingGraph = mode === "list" && Boolean(transition.onGraphPrepared);
  const surface = useRef<HTMLDivElement>(null);
  const pendingReaderRestore = useRef<{
    key: typeof viewKey;
    mode: ProgressionMode;
    offset: number;
  }>(undefined);
  useLayoutEffect(() => {
    const panel = surface.current;
    const scroller = progressionScroller(panel);
    if (!panel || !scroller) return;
    const offset = client.getQueryData<ProgressionViewState>(viewKey)?.scroll[mode];
    const cachedVisit = client.getQueryCache().find({ queryKey: viewKey, exact: true });
    const stillCurrent = () =>
      cachedVisit && client.getQueryCache().get(cachedVisit.queryHash) === cachedVisit;
    let active = true;
    const pending = offset == null ? undefined : { key: viewKey, mode, offset };
    pendingReaderRestore.current = pending;
    const stillPending = () =>
      active && pending && pendingReaderRestore.current === pending;
    const finish = () => {
      pendingReaderRestore.current = undefined;
      observer?.disconnect();
    };
    const restoreScroll = () => {
      if (waitingForRoute || !stillPending() || !pending || !stillCurrent()) return;
      if (scroller.scrollHeight - scroller.clientHeight + 1 < pending.offset) return;
      scroller.scrollTop = pending.offset;
      finish();
    };
    const cancelForScroll = (event: Event) => {
      if (event.defaultPrevented || !stillPending()) return;
      const target = event.target;
      if (
        target instanceof Element &&
        target !== scroller &&
        progressionScroller(target) !== scroller
      )
        return;
      finish();
    };
    const cancelForScrollKey = (event: Event) => {
      if (!(event instanceof KeyboardEvent)) return;
      if (
        !["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", " "].includes(
          event.key,
        )
      )
        return;
      const target = event.target;
      if (
        target instanceof HTMLElement &&
        (target.closest("input, textarea, select, [contenteditable]") ||
          (event.key === " " && target.closest("button, [role=button]")))
      )
        return;
      cancelForScroll(event);
    };
    const cancelForScrollbar = (event: Event) => {
      if (event.target === scroller) cancelForScroll(event);
    };
    const observer =
      pending && typeof ResizeObserver !== "undefined"
        ? new ResizeObserver(restoreScroll)
        : undefined;
    const scrollEvents = scroller === document.scrollingElement ? document : scroller;
    const location = router.state.location;
    // Restore after the router has applied its own page scroll for this entry.
    let waitingForRoute = router.state.status === "pending";
    const stopWaitingForRoute = router.subscribe("onRendered", ({ toLocation }) => {
      if (toLocation.state.__TSR_key !== location.state.__TSR_key) return;
      waitingForRoute = false;
      restoreScroll();
    });
    let departureOffset: number | undefined;
    // The destination can change the shell's scroll range before the reader unmounts.
    const stopWatchingRoute = router.subscribe("onBeforeLoad", (event) => {
      if (
        !event.fromLocation ||
        recordReadingVisit(router, event.fromLocation) !== readingVisit ||
        stillPending()
      )
        return;
      departureOffset =
        recordReadingVisit(router, event.toLocation) === readingVisit
          ? undefined
          : scroller.scrollTop;
    });
    restoreScroll();
    if (stillPending()) {
      observer?.observe(panel);
      observer?.observe(scroller);
      scrollEvents.addEventListener("wheel", cancelForScroll, { passive: true });
      scrollEvents.addEventListener("touchmove", cancelForScroll, { passive: true });
      scrollEvents.addEventListener("keydown", cancelForScrollKey);
      scrollEvents.addEventListener("pointerdown", cancelForScrollbar);
    }
    return () => {
      stopWatchingRoute();
      stopWaitingForRoute();
      const restored = !stillPending();
      if (!restored) finish();
      active = false;
      scrollEvents.removeEventListener("wheel", cancelForScroll);
      scrollEvents.removeEventListener("touchmove", cancelForScroll);
      scrollEvents.removeEventListener("keydown", cancelForScrollKey);
      scrollEvents.removeEventListener("pointerdown", cancelForScrollbar);
      // A toggle already captured the outgoing offset before changing mode.
      const stored = stillCurrent()
        ? client.getQueryData<ProgressionViewState>(viewKey)
        : undefined;
      const scrollTop = departureOffset ?? scroller.scrollTop;
      const rememberedSwitch = switchingFrom.current === mode;
      if (rememberedSwitch) switchingFrom.current = undefined;
      if (
        restored &&
        stored &&
        !rememberedSwitch &&
        stored.scroll[mode] !== scrollTop
      ) {
        client.setQueryData(viewKey, {
          ...stored,
          scroll: { ...stored.scroll, [mode]: scrollTop },
        });
      }
    };
  }, [client, readingVisit, router, mode, viewKey]);
  useLayoutEffect(() => {
    const panel = surface.current;
    if (
      !initialFocus ||
      !initialRoute ||
      !panel ||
      mode !== "list" ||
      client.getQueryData<ProgressionViewState>(viewKey)?.scroll.list != null
    )
      return;
    const controller = new AbortController();
    const locate = () => {
      const group = panel.querySelector<HTMLElement>(
        `[data-decision="${CSS.escape(initialFocus.decision)}"][data-input-group="${CSS.escape(initialFocus.group)}"]`,
      );
      // The List measures its outline while rows have boxes but are hidden.
      // Wait for the opening batch to release before handing focus to a link.
      if (
        !group ||
        group.closest('.progression-list-layout[aria-busy="true"]') ||
        !group.getClientRects().length
      )
        return;
      const member =
        initialFocus.member &&
        group.querySelector<HTMLElement>(
          `[data-contribution-route="${CSS.escape(initialFocus.member)}"]`,
        );
      if (initialFocus.member && !member) return;
      const destination = member || group;
      const link = destination.querySelector<HTMLElement>("a,button");
      if (!link) return;
      link.focus({ preventScroll: true });
      if (document.activeElement !== link) return;
      destination.scrollIntoView?.({ block: "center" });
      controller.abort();
    };
    const observer = new MutationObserver(locate);
    observer.observe(panel, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["aria-busy", "hidden", "style"],
    });
    controller.signal.addEventListener("abort", () => observer.disconnect());
    for (const event of ["pointerdown", "keydown", "wheel"])
      panel.addEventListener(event, () => controller.abort(), {
        signal: controller.signal,
        passive: true,
      });
    locate();
    return () => controller.abort();
  }, [initialFocus, initialRoute, client, viewKey, mode]);
  function rememberMode(destination?: ListTarget) {
    const pending = pendingReaderRestore.current;
    const pendingOffset =
      pending?.key === viewKey && pending.mode === mode ? pending.offset : undefined;
    const scrollTop =
      pendingOffset ?? progressionScroller(surface.current)?.scrollTop ?? 0;
    switchingFrom.current = mode;
    client.setQueryData<ProgressionViewState>(
      viewKey,
      (previous) =>
        previous && {
          ...previous,
          scroll: rememberModeScroll(previous.scroll, mode, scrollTop, destination),
        },
    );
  }

  // Only the graph staged for this switch should consume the List jump.
  if (mode === "graph" && target) setTarget(undefined);

  if (!detail.progression) {
    return <p>No linked progression is available for this record.</p>;
  }
  function followGraph(graph: GraphVisitSnapshot) {
    const offset = progressionScroller(surface.current)?.scrollTop;
    const snapshot = {
      view: {
        scroll: { ...view.scroll, graph: offset },
        featLevel: view.featLevel,
        heritageLevels: view.heritageLevels,
      } satisfies ProgressionViewState,
      expanded: branches.expandedBranches,
      graph,
    };
    if (transition.follow) return transition.follow(snapshot);
    followProgressionVisit(
      router,
      client,
      {
        readingVisit,
        workspaceVisit: workspace.visit,
        generation,
        subject: visitSubject,
      },
      snapshot,
    );
  }

  function changeMode(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    let destination: ListTarget | undefined;
    if (next === "graph" && mode === "list") {
      const saved = client.getQueryData<GraphVisitSnapshot>(
        progressionVisitKey(visit, generation, visitSubject, "graph"),
      );
      destination = listTarget(
        surface.current,
        progressionScroller(surface.current),
        !!saved?.frame || !!focused,
      );
    }
    setTarget(destination);
    transition.request(
      next,
      () => rememberMode(destination),
      () =>
        prepareProgressionList(
          client,
          selection.record_key,
          generation,
          view.featLevel,
          view.heritageLevels,
          detail.visitScope,
        ),
      recoveryTrigger,
    );
  }
  const viewControl = (
    <ProgressionModeControl
      mode={mode}
      pending={transition.pending}
      onChange={changeMode}
      onCancel={transition.cancel}
    />
  );
  const body = (
    <div className="record-progression__view" data-mode={mode} ref={surface}>
      {transition.error != null && (
        <ProgressionError
          error={transition.error}
          retry={transition.retry}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {mode === "list" && (
        <ProgressionListLayout
          queryKey={["progression", generation, detail.selected.record_key]}
          initialQuery={
            progressionListQueries(
              detail.selected.record_key,
              generation,
              detail.visitScope,
            ).family.queryKey
          }
        >
          <ProgressionList
            initialPage={initialPage}
            selection={detail.selected}
            featLevel={view.featLevel}
            onFeatLevel={(level) =>
              client.setQueryData<ProgressionViewState>(
                viewKey,
                (current) => current && { ...current, featLevel: level },
              )
            }
            heritageLevels={view.heritageLevels}
            onHeritageLevel={(trait, level) =>
              client.setQueryData<ProgressionViewState>(
                viewKey,
                (current) =>
                  current && {
                    ...current,
                    heritageLevels: { ...current.heritageLevels, [trait]: level },
                  },
              )
            }
            generation={generation}
            ancestors={[]}
            path={[]}
            visitScope={detail.visitScope}
            shownPrerequisiteKeys={NO_SHOWN_PREREQUISITES}
            {...branches}
            onReference={onReference}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
        </ProgressionListLayout>
      )}
      {(mode === "graph" || stagingGraph) && (
        <Suspense
          fallback={
            preparingGraph ? null : <LoadingStatus label="Loading progression graph…" />
          }
        >
          <ProgressionGraph
            listTarget={target ?? (view.scroll.graph == null ? focused : undefined)}
            initialPage={initialPage}
            key={JSON.stringify(viewKey)}
            detail={detail}
            workspace={workspace.fillPane}
            visit={visit}
            surface={surface}
            getScroller={() => progressionScroller(surface.current)}
            onReference={onReference}
            onReload={onReload}
            reloadLabel={reloadLabel}
            onList={(event) => changeMode("list", event.currentTarget)}
            onFollow={followGraph}
            onPrepared={transition.onGraphPrepared}
          />
        </Suspense>
      )}
    </div>
  );
  return workspace.renderLayout(viewControl, body);
}

function withPrerequisites(
  context: ProgressionContext,
  selection: RecordNavigationView,
  requirements: ProgressionRequirementView[],
): ProgressionContext {
  const shownPrerequisiteKeys = new Set(context.shownPrerequisiteKeys);
  shownPrerequisiteKeys.add(`record:${selection.record_key}`);
  for (const requirement of flatPrerequisites(requirements) ?? []) {
    const key = prerequisiteKey(requirement);
    if (key !== undefined) shownPrerequisiteKeys.add(key);
  }
  return { ...context, shownPrerequisiteKeys };
}

function ProgressionList({
  selection,
  featLevel,
  onFeatLevel,
  heritageLevels,
  onHeritageLevel,
  ...context
}: ProgressionContext & {
  selection: RecordNavigationView;
  featLevel?: ProgressionFeatLevel;
  heritageLevels?: Record<string, ProgressionFeatLevel>;
  onFeatLevel: (level: ProgressionFeatLevel) => void;
  onHeritageLevel: (trait: string, level: ProgressionFeatLevel) => void;
}) {
  const reads = progressionListQueries(
    selection.record_key,
    context.generation,
    context.visitScope,
  );
  const target = {
    kind: "record",
    record_key: selection.record_key,
    visit_scope: context.visitScope,
  } as const;
  const path = useQuery(progressionContextQuery(target, context.generation));
  const overview = useQuery(reads.overview);
  const family = useQuery(reads.family);
  const familyValue = family.data?.result;
  const layout = progressionListSelection(
    familyValue,
    overview.data?.result,
    featLevel,
    heritageLevels,
  );
  const { additionalDependents } = layout;
  const extra = useInfiniteQuery({
    ...archetypeAdditionalDependentsQuery(
      selection.record_key,
      context.generation,
      context.visitScope,
    ),
    enabled: additionalDependents,
  });
  const root = {
    ...context,
    ancestors: [selection.record_key],
    parent: overview.data && {
      ...overview.data.record,
      label: overview.data.record.title,
    },
  };
  const connections = useRecordConnections(layout.connections, selection, root);
  const queries = [overview, family];
  const unavailable = queries.find(
    (query) => !query.data || isArtifactGenerationChanged(query.error),
  );
  useFirstListPage(
    (!!unavailable && !unavailable.error) || (additionalDependents && extra.isPending),
  );
  const data = overview.data;
  if (unavailable || !data) {
    return unavailable?.error ? (
      <ProgressionError
        error={unavailable.error}
        retry={() => void unavailable.refetch()}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
      />
    ) : (
      <LoadingStatus label="Loading progression…" />
    );
  }

  const {
    prerequisites,
    required_by: dependents,
    ancestry_feat_pools: ancestryPools,
    available_through: {
      access_providers: routes,
      ancestry_routes: access,
      choices: incomingChoices,
    },
    choices,
    facts,
    direct_options,
    direct_choice,
    qualifications,
  } = data.result;
  const shownDependents = additionalDependents
    ? extra.data?.pages[0]?.page
    : dependents;
  const showAccessProviders = routes.entries.length > 0 || routes.next_offset != null;
  const showAncestryRoutes = access.entries.length > 0 || access.next_offset != null;
  const bothAccessRoutes =
    Boolean(incomingChoices?.length) || (showAccessProviders && showAncestryRoutes);
  const showDependents =
    Boolean(shownDependents?.entries.length || shownDependents?.next_offset != null) ||
    (additionalDependents && !!extra.error);
  const branches = data.prerequisite_branches;
  function fixedSection(section: RecordListSection): ListPart | undefined {
    const standalone = (
      kind: "parent" | "class_features" | "heritage_choice",
      body: ReactNode,
    ): ListPart => ({ ...describeSection(kind), standalone: true, body });
    switch (section.kind) {
      case "class":
        return standalone(
          "class_features",
          <ClassProgression value={section.family} context={root} />,
        );
      case "ancestry":
        return standalone(
          "heritage_choice",
          <HeritageChoices choices={section.family.choices} context={root} />,
        );
      case "heritage":
        return standalone(
          "parent",
          <HeritageProgression value={section.family} context={root} />,
        );
      case "feats": {
        const { pool } = section;
        return {
          ...featDestination(pool),
          title: section.title,
          standalone: true,
          body: (
            <FeatLevelSection
              key={JSON.stringify([root.generation, selection.record_key, pool])}
              title={section.title}
              pickerLabel={section.pickerLabel}
              pool={pool}
              selections={section.selections}
              selected={section.selection}
              selection={selection}
              context={root}
              onLevelChange={(level) =>
                pool.kind === "heritage"
                  ? onHeritageLevel(pool.trait_key, level)
                  : onFeatLevel(level)
              }
            />
          ),
        };
      }
      case "prerequisites":
        return {
          ...describeSection("prerequisites"),
          body: (
            <RequirementList
              entries={prerequisites}
              context={{
                ...root,
                prerequisiteBranches: branches,
              }}
            />
          ),
        };
      case "required-by":
        if (!showDependents) return;
        return {
          ...describeSection("required_by"),
          body: (
            <ProgressionResults
              selection={selection}
              context={withPrerequisites(root, selection, prerequisites)}
              excludeArchetypeOffers={additionalDependents}
              initialPage={shownDependents}
            />
          ),
        };
      case "available-through":
        return {
          ...describeSection("providers"),
          body: (
            <>
              <ListLinks
                links={incomingChoices}
                section="providers"
                visibleNotes={qualifications}
              />
              {showAccessProviders && (
                <>
                  {bothAccessRoutes && <h3>Access routes</h3>}
                  <AccessResults
                    selection={selection}
                    context={root}
                    initialPage={routes}
                  />
                </>
              )}
              {showAncestryRoutes && (
                <>
                  {bothAccessRoutes && <h3>Ancestry routes</h3>}
                  <AccessResults
                    selection={selection}
                    context={root}
                    ancestryRoutes
                    initialPage={access}
                  />
                </>
              )}
            </>
          ),
        };
      case "ancestry-access":
        return {
          ...describeSection("selectable", "Ancestry feat access"),
          body: (
            <ul className="record-progression__pools">
              {ancestryPools.map((pool) => (
                <li key={pool.trait_key}>
                  <AncestryFeatPool
                    label={pool.label}
                    traitKey={pool.trait_key}
                    selection={selection}
                    context={root}
                  />
                </li>
              ))}
            </ul>
          ),
        };
      case "access-pool": {
        const notes = section.pool.selector
          ? selectorSummary(section.pool.selector)
          : section.pool.notes;
        return {
          ...describeSection(section.pool.kind, section.title),
          notes,
          body: (
            <>
              {notes.map((note) => (
                <p key={note}>{note}</p>
              ))}
              <AccessResults
                selection={selection}
                context={root}
                pool={{ kind: "access", access_pool: section.pool.kind }}
                selectionNotes={
                  section.pool.kind === "selectable" ? section.pool.notes : undefined
                }
              />
            </>
          ),
        };
      }
    }
  }
  const fixed = layout.sections.map(fixedSection).filter((part) => part !== undefined);
  if (facts?.length)
    fixed.push({
      ...describeSection("facts"),
      body: <ListLinks links={facts} section="facts" />,
    });
  const sole =
    direct_options && direct_choice
      ? choices?.find(
          ({ subject }) => subject.kind === "choice" && subject.key === direct_choice,
        )
      : undefined;
  const otherChoices = choices?.filter((choice) => choice !== sole);
  if (otherChoices?.length)
    fixed.push({
      ...describeSection("choices"),
      body: <ListLinks links={otherChoices} section="choices" />,
    });
  if (direct_options)
    fixed.push({
      ...describeSection("direct_options", sole?.title),
      titleLink: sole && <ListLink link={sole} />,
      notes: sole?.qualifications,
      body: (
        <>
          <Qualifications notes={sole?.qualifications} />
          <DirectOptions
            first={direct_options}
            owner={{
              kind: "record",
              record_key: selection.record_key,
              visit_scope: context.visitScope,
            }}
            context={root}
          />
        </>
      ),
    });
  return (
    <div className="record-progression">
      <ProgressionPathSections
        generation={context.generation}
        parts={[...fixed, ...connections.parts]}
        target={target}
        visibleNotes={qualifications}
        context={path.data}
      >
        <Qualifications notes={qualifications} />
        {context.visitScope &&
          !path.isPending &&
          !(
            path.data?.controls?.length &&
            path.data.anchor &&
            !path.data.anchor.visit_scope
          ) && (
            <p>
              <ProgressionSubjectLink
                subject={{ kind: "record", record_key: selection.record_key }}
                label={data.record.title}
              >
                View general progression
              </ProgressionSubjectLink>
            </p>
          )}
        {connections.providersPending && (
          <ProgressionListCount section="providers" count={0} partial />
        )}
      </ProgressionPathSections>
      {(connections.pending || (additionalDependents && extra.isPending)) && (
        <LoadingStatus
          label="Loading relationships…"
          className="progression-list-status"
        />
      )}
    </div>
  );
}

function ClassProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyDetails, { kind: "class" }>;
  context: ProgressionContext;
}) {
  const explorable = new Set(value.explorable_features);
  return (
    <ClassAdvancement
      renderHeading={(title) => (
        <ProgressionListHeading sectionKey="class_features" title={title} />
      )}
      value={{ advancement: value.advancement, journal: null, feat_search: null }}
      casting={
        value.advancement.casting && (
          <ProgressionCasting
            schedule={value.advancement.casting}
            schedules={{
              isOpen: (id) => context.expandedBranches.includes(id),
              setOpen: context.setBranchExpanded,
            }}
            onReference={context.onReference}
          />
        )
      }
      onReference={context.onReference}
      featureLink={(destination, name, occurrence) =>
        explorable.has(destination.record_key) ? (
          <span className="record-progression__feature-link">
            <ProgressionSubjectLink
              subject={{ kind: "record", record_key: destination.record_key }}
              label={name}
            >
              {name}
            </ProgressionSubjectLink>
            <ProgressionRecordLink
              navigation={destination}
              context={context}
              occurrence={`advancement:${occurrence}`}
              iconLabel={`Read ${name}`}
            />
          </span>
        ) : undefined
      }
    />
  );
}

function useFeatLevelReveal() {
  const heading = useRef<HTMLHeadingElement>(null);
  const request = useRef<string | undefined>(undefined);
  const reveal = useCallback((level: string) => {
    if (request.current !== level) return;
    request.current = undefined;
    markListTarget(heading.current);
    requestAnimationFrame(() => {
      if (request.current !== undefined) return;
      const target = heading.current;
      const section = target?.closest("section");
      const first = section?.querySelector(".record-progression__relations > li");
      if (!target?.isConnected || !section || !first) return;
      const pane = progressionScroller(section);
      const bounds = pane && progressionScrollBounds(pane);
      if (
        bounds &&
        target.getBoundingClientRect().top >= bounds.top &&
        first.getBoundingClientRect().bottom <= bounds.bottom
      )
        return;
      target.scrollIntoView({ block: "start" });
    });
  }, []);
  const rememberSelection = useCallback((level: string) => {
    request.current = level;
  }, []);
  return [heading, rememberSelection, reveal] as const;
}

function ProgressionFeatLevelPicker({
  label,
  value,
  options,
  loading,
  requestedValue,
  loadingLabel = "Loading feats…",
  onChange,
}: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  loading: boolean;
  requestedValue: string;
  loadingLabel?: string;
  onChange: (value: string) => void;
}) {
  const request = useMemo(() => ({ requestedValue }), [requestedValue]);
  const showLoading = useDelayedLoading(loading, request);
  return (
    <>
      <Select<string>
        aria-label={label}
        className="record-progression__feat-level"
        loading={showLoading}
        listHeight={396}
        virtual={false}
        value={value}
        options={options}
        onSelect={onChange}
      />
      {showLoading && (
        <span className="sr-only" role="status">
          {loadingLabel}
        </span>
      )}
    </>
  );
}

function FeatLevelSection({
  title,
  pickerLabel,
  selections,
  pool,
  selected,
  selection,
  context,
  onLevelChange,
}: {
  title: string;
  pickerLabel: string;
  selections: readonly ProgressionFeatGroupSelection[];
  pool: ProgressionFeatGroupPool;
  selected: ProgressionFeatGroupSelection;
  selection: RecordNavigationView;
  context: ProgressionContext;
  onLevelChange: (level: ProgressionFeatLevel) => void;
}) {
  const activation = useContext(ProgressionActivation);
  const [heading, rememberSelection, reveal] = useFeatLevelReveal();
  // The visit owns the displayed level. A pending request belongs to this picker.
  const [requested, setRequested] = useState<ProgressionFeatGroupSelection>();
  if (requested && selectionLevel(selected) === selectionLevel(requested))
    setRequested(undefined);
  const choice = requested ?? selected;
  const level = selectionLevel(choice);
  const value = String(level ?? "unlisted");
  const options = progressionFeatGroupsQuery(
    selection.record_key,
    context.generation,
    pool,
    choice,
    false,
    context.visitScope,
  );
  const query = useInfiniteQuery({ ...options, placeholderData: keepPreviousData });
  useCompleteList(options.queryKey, query);
  const settled = query.isPlaceholderData ? undefined : query.data?.pages;
  const [lastPages, setLastPages] = useState(settled);
  if (settled && settled !== lastPages) setLastPages(settled);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : (query.data?.pages ?? lastPages);
  const committed = pages?.[0];
  const groups = new Map<number | null, ProgressionAccessEntryView[]>();
  pages?.forEach(({ page }) => {
    for (const group of page.groups) {
      const entries = groups.get(group.level ?? null) ?? [];
      entries.push(...group.entries);
      groups.set(group.level ?? null, entries);
    }
  });
  useLayoutEffect(() => {
    if (!settled || query.error || query.isFetching) return;
    if (requested && selectionLevel(selected) !== level) onLevelChange(level);
    reveal(value);
  }, [
    query.error,
    query.isFetching,
    reveal,
    settled,
    value,
    requested,
    selected,
    level,
    onLevelChange,
  ]);

  return (
    <ProgressionListSection
      title={title}
      headingRef={heading}
      sectionKey={featDestination(pool).key}
      className="record-progression__compact-rows"
      controls={
        <ProgressionFeatLevelPicker
          label={pickerLabel}
          loading={query.isFetching && !query.isFetchingNextPage}
          loadingLabel={
            level === "any"
              ? "Loading feats…"
              : `Loading ${featLevelLabel(level).toLowerCase()}…`
          }
          value={committed ? String(committed.level ?? "unlisted") : value}
          requestedValue={value}
          options={selections.map((option) => {
            const item = selectionLevel(option);
            return {
              value: String(item ?? "unlisted"),
              label: item === "any" ? "Any level" : featLevelLabel(item),
            };
          })}
          onChange={(next) => {
            activation?.cancel();
            rememberSelection(next);
            setRequested(
              selections.find(
                (item) => String(selectionLevel(item) ?? "unlisted") === next,
              ),
            );
          }}
        />
      }
    >
      <ProgressionListCount
        section={featDestination(pool).key}
        filtered
        count={[...groups.values()].reduce((n, entries) => n + entries.length, 0)}
        partial={!settled || !!query.error || query.isFetching || query.hasNextPage}
      />
      {committed &&
        [...groups].map(([groupLevel, entries]) => (
          <div
            className="record-progression__feat-level-group"
            key={groupLevel ?? "unlisted"}
          >
            {committed.level === "any" && <h3>{featLevelLabel(groupLevel)}</h3>}
            <ul
              className="record-progression__relations"
              aria-label={featLevelLabel(groupLevel)}
              data-progression-pages={JSON.stringify(committed.queryKey)}
              data-progression-feat-level={committed.level ?? "unlisted"}
              data-progression-heritage-trait={
                pool.kind === "heritage" ? pool.trait_key : undefined
              }
            >
              {entries.map((entry) => (
                <AccessEntry
                  key={entry.id}
                  entry={entry}
                  context={{
                    ...context,
                    path: [...context.path, JSON.stringify(pool), String(groupLevel)],
                  }}
                  kind="feat"
                />
              ))}
            </ul>
          </div>
        ))}
      {pages && !query.hasNextPage && !query.error && !groups.size && (
        <p>No linked feats at this level.</p>
      )}
      {query.isPending && <LoadingStatus label="Loading feats…" />}
      <ProgressionReadStatus
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        pending={query.hasNextPage && !query.isPlaceholderData}
      />
    </ProgressionListSection>
  );
}

function HeritageRelationship({
  node,
  context,
}: {
  node: ProgressionSubjectView;
  context: ProgressionContext;
}) {
  return (
    <li>
      {node.navigation ? (
        <ProgressionReference
          navigation={node.navigation}
          result={node}
          label={node.label}
          context={context}
        />
      ) : (
        <div className="record-progression__relation">
          <ProgressionRelationshipIdentity
            optionCount={node.option_count}
            title={
              <ProgressionSubjectLink
                subject={node.subject}
                label={node.label}
                visitScope={node.visit_scope}
              >
                {node.label}
              </ProgressionSubjectLink>
            }
          />
        </div>
      )}
    </li>
  );
}

function HeritageChoices({
  choices,
  context,
}: {
  choices: ProgressionSubjectView[];
  context: ProgressionContext;
}) {
  if (!choices.length) return null;
  return (
    <ProgressionListSection
      title={sectionTitles.heritage_choice}
      sectionKey="heritage_choice"
      className="record-progression__compact-rows"
    >
      <ProgressionListCount
        section="heritage_choice"
        count={choices.length}
        partial={false}
      />
      <ul className="record-progression__relations">
        {choices.map((node) => (
          <HeritageRelationship
            key={JSON.stringify(node.subject)}
            node={node}
            context={context}
          />
        ))}
      </ul>
    </ProgressionListSection>
  );
}

function HeritageProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyDetails, { kind: "heritage" }>;
  context: ProgressionContext;
}) {
  if (!value.parent) return value.versatile ? <p>Versatile heritage</p> : null;
  return (
    <ProgressionListSection
      title={sectionTitles.parent}
      sectionKey="parent"
      className="record-progression__compact-rows"
    >
      <ul className="record-progression__relations">
        <HeritageRelationship node={value.parent} context={context} />
      </ul>
    </ProgressionListSection>
  );
}

function useRecordConnections(
  reads: ReturnType<typeof progressionListSelection>["connections"],
  selection: RecordNavigationView,
  context: ProgressionContext,
) {
  const streams = [
    useConnectionRead(reads.native, selection, context),
    useConnectionRead(reads.sources, selection, context),
    useConnectionRead(reads.companions, selection, context),
    useConnectionRead(reads.received, selection, context),
    useConnectionRead(reads.grants, selection, context),
    useConnectionRead(reads.influences, selection, context),
    useConnectionRead(reads.effects, selection, context),
  ].filter(({ read }) => read.enabled);
  return {
    pending: streams.some(({ query }) => query.isPending),
    providersPending: streams.some(
      ({ read, query }) =>
        read.direction === "incoming" &&
        read.scope !== "native_ancestry" &&
        (query.isPending || query.isFetching || query.hasNextPage || query.isError),
    ),
    parts: streams.flatMap((stream) => connectionParts(stream, context)),
  };
}

function useConnectionRead(
  read: ConnectionRead,
  selection: RecordNavigationView,
  context: ProgressionContext,
) {
  const options = progressionConnectionsQuery(
    useQueryClient(),
    selection.record_key,
    context.generation,
    read.direction,
    read.scope,
    context.visitScope,
  );
  const query = useInfiniteQuery({ ...options, enabled: read.enabled });
  useCompleteList(options.queryKey, query, read.enabled);
  return { read, options, query };
}

function connectionParts(
  {
    read: { direction, scope, sectionKey },
    query,
    options,
  }: ReturnType<typeof useConnectionRead>,
  context: ProgressionContext,
): ListPart[] {
  const initial =
    direction === "outgoing" &&
    (scope === "outcomes" || scope === "declared_grants") &&
    !isArtifactGenerationChanged(query.error)
      ? context.initialPage?.links.filter(({ route }) => {
          // Keep a focused member until its own stream catches up, even
          // when the other outgoing stream has already completed.
          const declared = accessSection(route, false).kind === "declared_grants";
          return declared === (scope === "declared_grants");
        })
      : undefined;
  if (query.isPending && !initial?.length) return [];
  const heading = sectionTitles[sectionKey];
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const links =
    pages?.flatMap((page) => {
      const supplemental: ProgressionGraphLinkView[] = [];
      for (const record of page.record_routes ?? []) {
        for (const route of record.routes ?? []) {
          if (route.kind !== "grant") continue;
          supplemental.push({
            neighbor: {
              subject: { kind: "record", record_key: record.navigation.record_key },
              label: record.title,
              identity: record.identity,
              level: record.level,
              navigation: record.navigation,
            },
            route,
          });
        }
      }
      return [...page.links, ...supplemental];
    }) ?? [];

  if (initial && (query.isPending || query.hasNextPage || query.error)) {
    const ids = new Set(links.map(({ route }) => route.id));
    links.push(...initial.filter(({ route }) => !ids.has(route.id)));
  }
  const contributions = pages?.flatMap((page) => page.contributions ?? []) ?? [];
  const groups = withOutcomes(
    [
      ...(contributions.length
        ? [{ ...describeSection("contributes_to"), rows: contributions }]
        : []),
      ...groupedSections(links, ({ route }) =>
        accessSection(
          route,
          direction === "incoming",
          undefined,
          scope === "native_ancestry",
        ),
      ),
    ],
    pages ?? [],
  );
  if (!groups.length && !query.hasNextPage && !query.error) return [];
  if (!groups.length)
    groups.push({ key: sectionKey, title: heading, kind: sectionKey, rows: [] });
  return groups.map((group, index) => {
    const { key, title, rows, notes, grants } = group;
    const captionFor = recordCaptions(
      rows.map((row) => row.neighbor),
      context.parent,
    );
    // Counts describe neighbors. Keep every source route for the row details.
    const declarations = new Map<string, ProgressionAccessOccurrenceView[]>();
    const entries = rows.filter(({ neighbor, route, contribution }) => {
      if (contribution) return true;
      if (
        scope !== "declared_grants" ||
        neighbor.subject.kind !== "record" ||
        !("mechanism" in route) ||
        route.mechanism.kind !== "declared_grant"
      )
        return true;
      const key = neighbor.subject.record_key;
      const siblings = declarations.get(key) ?? [];
      siblings.push(route);
      declarations.set(key, siblings);
      return siblings.length === 1;
    });
    const incomingDeclarations =
      group.kind === "granted_by" &&
      entries.length > 0 &&
      rows.every(({ route }) => route.kind === "declared_grant");
    const partial = query.hasNextPage || query.isFetching || Boolean(query.error);
    const populated = !!(
      entries.length ||
      notes?.length ||
      grants?.length ||
      group.casting
    );
    const origin =
      group.kind === "contributes_to"
        ? "input"
        : direction === "incoming"
          ? "target"
          : "provider";
    const count =
      origin === "target"
        ? new Set(entries.map(({ neighbor }) => JSON.stringify(neighbor.subject))).size
        : new Set(
            entries.map(
              ({ contribution, route }) => contribution?.decision_id ?? route.id,
            ),
          ).size;
    return {
      ...group,
      title: incomingDeclarations && !partial ? "Declared grants" : title,
      stream: JSON.stringify(options.queryKey),
      compact: true,
      navigable: populated,
      body: (
        <>
          {(entries.some(({ contribution }) => !!contribution) ||
            incomingDeclarations ||
            sectionKey === "native_ancestry" ||
            group.kind === "providers" ||
            group.kind === "companion_sources" ||
            group.kind === "skill_choices") && (
            <ProgressionListCount section={key} count={count} partial={partial} />
          )}
          {notes?.map((text) => (
            <p key={text}>{text}</p>
          ))}
          <ProgressionOutcomes
            partial={partial}
            origin={origin}
            qualification={({ neighbor, route }) =>
              "mechanism" in route && (
                <AccessQualifications
                  key={route.id}
                  occurrences={[route]}
                  ordinaryRead={neighbor.navigation}
                  incoming={direction === "incoming"}
                  context={{ ...context, path: [...context.path, direction, route.id] }}
                />
              )
            }
            schedules={{
              isOpen: (id) => context.expandedBranches.includes(id),
              setOpen: context.setBranchExpanded,
            }}
            grants={grants ?? []}
            links={entries}
            renderRow={({ neighbor, route }) => {
              const caption = captionFor(neighbor);
              const siblings =
                neighbor.subject.kind === "record" &&
                "mechanism" in route &&
                route.mechanism.kind === "declared_grant"
                  ? declarations.get(neighbor.subject.record_key)
                  : undefined;
              const multiple = siblings && siblings.length > 1;
              const comparison =
                group.kind === "native_ancestry"
                  ? providerComparison([route], context.parent?.level, neighbor.label)
                  : group.kind === "providers" && siblings
                    ? providerComparison(siblings, context.parent?.level)
                    : "mechanism" in route && route.award?.receipt.spell
                      ? providerComparison(siblings ?? [route])
                      : undefined;
              const rowKey = `${JSON.stringify(neighbor.subject)}:${route.id}`;
              const routeFact =
                "mechanism" in route ? routeLevelFact(route) : undefined;
              const targetIsNeighbor = direction === "outgoing" && "mechanism" in route;
              const neighborLevel =
                targetIsNeighbor && routeFact ? undefined : neighbor.level;
              const facts = progressionLevelFacts(route, {
                printed:
                  targetIsNeighbor && neighborLevel === route.printed_level
                    ? null
                    : undefined,
              });
              const layout = presentation(route)?.layout;
              if (layout?.kind === "schedule") facts.unshift(layout.stage);
              else if (routeFact) facts.unshift(routeFact);
              else if (
                "level" in route &&
                route.level != null &&
                route.level !== neighborLevel
              )
                facts.unshift(`Level ${route.level}`);
              facts.push(
                ...relationshipNotes(route).filter((note) => !notes?.includes(note)),
              );
              const rowContext = {
                ...context,
                path: [...context.path, direction, rowKey],
              };
              const read = neighbor.navigation;
              const metadata =
                scope !== "outcomes" &&
                route.label !== title &&
                route.kind !== "declared_grant" &&
                route.kind !== "companion_choice" &&
                !(
                  route.kind === "effect" && route.outcome.effect.kind === "proficiency"
                )
                  ? route.label
                  : undefined;
              return (
                <li key={rowKey} className="record-progression__relation">
                  <ProgressionRelationshipIdentity
                    title={
                      <ProgressionSubjectLink
                        subject={neighbor.subject}
                        visitScope={neighbor.visit_scope}
                        label={neighbor.label}
                        accessibleLabel={
                          caption?.disambiguates
                            ? neighbor.label + " · " + caption.text
                            : undefined
                        }
                      >
                        {neighbor.label}
                      </ProgressionSubjectLink>
                    }
                    comparison={comparison}
                    level={neighborLevel}
                    optionCount={
                      direction === "outgoing" && comparesOptions(route)
                        ? neighbor.option_count
                        : undefined
                    }
                    facts={[
                      ...(caption ? [caption.text] : []),
                      ...(multiple || comparison ? [] : facts),
                    ]}
                    metadata={multiple ? undefined : metadata}
                    actions={
                      read && (
                        <ProgressionRecordLink
                          navigation={read}
                          context={rowContext}
                          iconLabel={`Read ${neighbor.label}${caption?.disambiguates ? " · " + caption.text : ""}`}
                        />
                      )
                    }
                  >
                    <SpellPoolLink route={route} />
                    <Qualifications notes={neighbor.qualifications} />
                    <ListLinks links={neighbor.facts} />
                    <AccessQualifications
                      occurrences={siblings ?? ("mechanism" in route ? [route] : [])}
                      ordinaryRead={read}
                      incoming={direction === "incoming"}
                      context={rowContext}
                    />
                  </ProgressionRelationshipIdentity>
                </li>
              );
            }}
          />
          {group.casting && (
            <ProgressionCasting
              schedule={group.casting}
              schedules={{
                isOpen: (id) => context.expandedBranches.includes(id),
                setOpen: context.setBranchExpanded,
              }}
              onReference={context.onReference}
            />
          )}
          {index === groups.length - 1 && (
            <ProgressionReadStatus
              error={query.error}
              retry={() =>
                void (query.isFetchNextPageError
                  ? query.fetchNextPage()
                  : query.refetch())
              }
              onReload={context.onReload}
              reloadLabel={context.reloadLabel}
              pending={query.hasNextPage && !query.isPlaceholderData}
            />
          )}
        </>
      ),
    };
  });
}

function PrerequisiteBranch({
  context,
  recordKey,
  additional,
}: {
  context: ProgressionContext;
  recordKey: string;
  additional: boolean;
}) {
  const query = useQuery(
    progressionQuery(
      recordKey,
      context.generation,
      { kind: "prerequisites" },
      true,
      context.visitScope,
    ),
  );
  if (query.error)
    return (
      <ProgressionError
        error={query.error}
        retry={() => void query.refetch()}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
      />
    );
  if (!query.data) return <LoadingStatus label="Loading prerequisites…" />;
  const original = query.data.result.prerequisites;
  const visible = additional
    ? nestedRequirements(original, context.shownPrerequisiteKeys)
    : undefined;
  return (
    <>
      <h4>{visible?.additional ? "Also requires" : "Requires"}</h4>
      <RequirementList
        entries={visible?.entries ?? original}
        original={original}
        context={{
          ...context,
          prerequisiteBranches: query.data.prerequisite_branches,
          ancestors: [...context.ancestors, recordKey],
        }}
      />
    </>
  );
}

function PrerequisiteReference({
  item,
  context,
  ...props
}: ReferenceProps & { item: ProgressionRequirementView }) {
  const key = props.navigation.record_key;
  const branches = context.prerequisiteBranches;
  const eligible = item.has_prerequisites && !context.ancestors.includes(key);
  const branch =
    eligible && item.shareable
      ? branches?.find((b) => b.record_key === key)
      : undefined;
  // An ancestor or the record itself cannot be its own proof.
  const inherited = new Set(context.shownPrerequisiteKeys);
  const self = sharedPrerequisite(item);
  if (self) inherited.delete(self);
  const visible = branch && nestedRequirements(branch.prerequisites, inherited);
  const expand = eligible && !(visible?.additional && !visible.entries.length);
  return (
    <ProgressionReference
      {...props}
      context={context}
      direction={expand ? "up" : undefined}
      upstream={
        expand && (
          <PrerequisiteBranch
            recordKey={key}
            context={{
              ...context,
              shownPrerequisiteKeys: inherited,
              visitScope:
                item.destination?.subject.kind === "record" &&
                item.destination.subject.record_key === key
                  ? item.destination.visit_scope
                  : undefined,
            }}
            additional={!!visible?.additional}
          />
        )
      }
    />
  );
}

function AncestryFeatPool({
  label,
  traitKey,
  selection,
  context,
}: {
  label: string;
  traitKey: string;
  selection: RecordNavigationView;
  context: ProgressionContext;
}) {
  const poolContext = { ...context, path: [...context.path, "pool", traitKey] };
  const key = JSON.stringify(poolContext.path);
  const expanded = context.expandedBranches.includes(key);
  return (
    <ProgressionDisclosure
      label={label}
      open={expanded}
      onOpenChange={(open) => context.setBranchExpanded(key, open)}
    >
      {expanded && (
        <AccessResults
          selection={selection}
          context={poolContext}
          pool={{ kind: "ancestry", trait_key: traitKey }}
        />
      )}
    </ProgressionDisclosure>
  );
}

function AccessQualifications({
  occurrences,
  ordinaryRead,
  context,
  incoming,
  selectionNotes,
  paired,
}: {
  paired?: boolean;
  selectionNotes?: readonly string[];
  occurrences: readonly ProgressionAccessOccurrenceView[];
  ordinaryRead?: RecordNavigationView | null;
  context: ProgressionContext;
  incoming: boolean;
}) {
  const grouped = occurrences.length > 1;
  function qualificationFor(occurrence: ProgressionAccessOccurrenceView) {
    const details = qualificationDetails(
      occurrence,
      incoming ? "incoming" : "outgoing",
      ordinaryRead,
    );
    if (!details) return null;
    const { qualification, notes, source, additional, independent, covered } = details;
    const independentKey = JSON.stringify([
      ...context.path,
      "independent",
      occurrence.id,
    ]);
    return (
      <>
        {grouped && !incoming && covered && !notes.length && (
          <div className="record-progression__meta">No additional requirements</div>
        )}
        {!incoming && (
          <ProgressionEntryEvidence
            qualification={qualification}
            renderLink={(support, label, path) => (
              <ProgressionRecordLink
                navigation={support}
                occurrence={JSON.stringify([occurrence.id, path])}
                context={context}
                secondary
              >
                {label}
              </ProgressionRecordLink>
            )}
          />
        )}
        {independent.length > 0 && (
          <ProgressionDisclosure
            label="Without assuming normal entry"
            open={context.expandedBranches.includes(independentKey)}
            onOpenChange={(open) => context.setBranchExpanded(independentKey, open)}
          >
            <RequirementProse entries={independent} label="Prerequisites" />
          </ProgressionDisclosure>
        )}
        {additional.length > 0 && (
          <RequirementProse entries={additional} label="Also requires" />
        )}
        {notes.map((note, index) => (
          <div key={index} className="record-progression__meta">
            {note}
          </div>
        ))}
        {source && (
          <div className="record-progression__meta">
            <ProgressionRecordLink
              navigation={source}
              context={context}
              occurrence={occurrence.id}
              secondary
            >
              Read rule
            </ProgressionRecordLink>
          </div>
        )}
      </>
    );
  }
  if (!grouped) return occurrences.length ? qualificationFor(occurrences[0]) : null;
  return (
    <ul className="record-progression__access-offerings">
      {declarationRows(occurrences).map(({ route, count }) => {
        const level = routeLevelFact(route);
        const listing = connectionRuleLink(route)?.navigation;
        const details = selectionDetails(route, selectionNotes);
        const notes = details?.notes ?? accessRouteNotes(route);
        return (
          <li key={route.id}>
            {!paired && (
              <>
                {details?.slot ?? route.label}
                {count > 1 && ` (${count} declarations)`}
                {level && ` · ${level}`}
              </>
            )}
            {!!notes.length && (paired ? notes.join(" · ") : ` · ${notes.join(" · ")}`)}
            {listing && (
              <>
                {" · "}
                <ProgressionRecordLink
                  navigation={listing}
                  context={context}
                  occurrence={route.id}
                  secondary
                >
                  Read offer
                </ProgressionRecordLink>
              </>
            )}
            {qualificationFor(route)}
          </li>
        );
      })}
    </ul>
  );
}

export function ChoiceOptions({
  generation,
  owner,
  provider,
  visit,
  first,
  onReload,
  reloadLabel,
}: {
  generation: string;
  owner: Exclude<ProgressionTarget, { kind: "record" }>;
  provider?: string;
  visit: string;
  first: ProgressionAccessPageView;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const router = useAtlasRouter();
  const client = useQueryClient();
  const path = useQuery(progressionContextQuery(owner, generation));
  const { branches, view, viewKey } = useListBranches(
    scopeProgressionVisit(router, visit),
    generation,
    owner,
  );
  const onReference = useReferenceRecordNavigation();
  if (!onReference || (!provider && owner.kind === "choice")) return null;
  return (
    <DirectOptions
      owner={owner}
      provider={provider}
      first={first}
      tracedMember={path.data?.traced_member}
      level={view.featLevel}
      onLevel={(featLevel) =>
        client.setQueryData<ProgressionViewState>(viewKey, (prior) => ({
          ...prior,
          scroll: prior?.scroll ?? {},
          featLevel,
        }))
      }
      context={{
        ...branches,
        ancestors: provider ? [provider] : [],
        path: [owner.key],
        generation,
        onReference,
        onReload,
        reloadLabel,
        shownPrerequisiteKeys: NO_SHOWN_PREREQUISITES,
      }}
    />
  );
}

// Both a provider and the shared decision use the normal record branch.
// Only a real prerequisite dependent can open the nested Required by list.
function DirectOptions({
  owner,
  provider,
  context,
  first,
  tracedMember,
  level,
  onLevel,
}: {
  owner: ProgressionTarget;
  tracedMember?: string;
  level?: ProgressionFeatLevel;
  onLevel?: (level: ProgressionFeatLevel) => void;
  provider?: string;
  context: ProgressionContext;
  first: ProgressionAccessPageView;
}) {
  const { generation, onReload, reloadLabel } = context;
  const read = optionPagesQuery(owner, generation, owner.visit_scope, first, provider);
  const query = useInfiniteQuery(read);
  useCompleteList(read.queryKey, query);
  const rows = isArtifactGenerationChanged(query.error)
    ? []
    : query.data.pages.flatMap((page) => page.entries);
  const captionFor = recordCaptions(rows.map((row) => ({ ...row, label: row.title })));
  const partial = !!(query.isFetching || query.error || query.hasNextPage);
  const groups = new Map<number | null, ProgressionAccessEntryView[]>();
  const collection = owner.kind === "pool" || owner.kind === "requirement";
  for (const row of rows) {
    const key = collection ? poolMemberLevel(row) : null;
    const values = groups.get(key) ?? [];
    values.push(row);
    groups.set(key, values);
  }
  const levels = [...groups.keys()].sort((a, b) => (a ?? Infinity) - (b ?? Infinity));
  const selected =
    level !== undefined && level !== "any" && groups.has(level) ? level : "any";
  const value = String(selected ?? "unlisted");
  const shown = selected === "any" ? levels : [selected];
  const body = (
    <>
      <ProgressionListCount
        section="direct_options"
        count={selected === "any" ? rows.length : (groups.get(selected)?.length ?? 0)}
        filtered={selected !== "any"}
        partial={partial}
      />
      {shown.map((groupLevel) => {
        const entries = groups.get(groupLevel) ?? [];
        return (
          <div
            key={groupLevel ?? "unlisted"}
            className="record-progression__feat-level-group"
          >
            {selected === "any" && levels.length > 1 && (
              <h3>{featLevelLabel(groupLevel)}</h3>
            )}
            <ul
              className="record-progression__relations"
              aria-label={levels.length > 1 ? featLevelLabel(groupLevel) : undefined}
              data-progression-feat-level={levels.length > 1 ? value : undefined}
              data-progression-pages={JSON.stringify(read.queryKey)}
            >
              {entries.map((entry) => {
                const { navigation, title, level, requirements } = entry;
                const offered =
                  collection && groupLevel != null && groupLevel !== level;
                return (
                  <li
                    key={entry.id}
                    aria-current={
                      navigation.record_key === tracedMember ? "true" : undefined
                    }
                  >
                    <ProgressionReference
                      context={{
                        ...context,
                        path: [...context.path, "direct_options", entry.id],
                      }}
                      navigation={navigation}
                      label={title}
                      metadata={
                        navigation.record_key === tracedMember
                          ? "Selected member"
                          : undefined
                      }
                      level={offered ? undefined : level}
                      facts={
                        offered
                          ? [
                              "Offered level " + groupLevel,
                              ...progressionLevelFacts(undefined, { printed: level }),
                            ]
                          : undefined
                      }
                      result={entry}
                      caption={captionFor({ ...entry, label: title })}
                      direction={entry.has_prerequisite_dependents ? "down" : undefined}
                      requirements={
                        requirements.kind === "included" ? requirements.tree : undefined
                      }
                      details={
                        <>
                          {!entry.actions?.length &&
                            entry.routes.map((route) => (
                              <Qualifications key={route.id} notes={route.notes} />
                            ))}
                        </>
                      }
                    />
                  </li>
                );
              })}
            </ul>
          </div>
        );
      })}
      {!partial && !rows.length && <p>No options are available through this path.</p>}
      <ProgressionReadStatus
        error={query.error}
        retry={() => void query.fetchNextPage()}
        onReload={onReload}
        reloadLabel={reloadLabel}
        pending={query.hasNextPage}
      />
    </>
  );
  if (!onLevel) return body;
  return (
    <ProgressionListSection
      title={describeSection("direct_options").title}
      sectionKey="direct_options"
      controls={
        levels.length > 1 && (
          <ProgressionFeatLevelPicker
            label="Option level"
            value={value}
            requestedValue={value}
            loading={false}
            options={[
              { value: "any", label: "Any level" },
              ...levels.map((n) => ({
                value: String(n ?? "unlisted"),
                label: featLevelLabel(n),
              })),
            ]}
            onChange={(value) =>
              onLevel(
                value === "unlisted" ? null : value === "any" ? "any" : Number(value),
              )
            }
          />
        )
      }
    >
      {body}
    </ProgressionListSection>
  );
}

function AccessEntry({
  entry,
  context,
  kind,
  multiclass,
  group,
  onFocus,
  caption,
  selectionNotes,
  selectionLevelInHeading,
}: {
  selectionLevelInHeading?: number;
  selectionNotes?: readonly string[];
  group?: AccessGroup<ProgressionAccessEntryView>;
  caption?: RecordCaption;
  onFocus?: () => void;
  entry: ProgressionAccessEntryView;
  context: ProgressionContext;
  kind: "feat" | "fixed_grant" | "access_pool" | "access_providers";
  multiclass?: boolean;
}) {
  // The individual actions already name each selection. Present identical
  // timing and qualifications once, keeping different conditions per path.
  const first = entry.routes[0];
  const sharedOffer =
    selectionNotes &&
    entry.routes.length > 1 &&
    entry.routes.every(
      (offer) =>
        entry.actions?.some((action) => action.witness === offer.id) &&
        selectionDetails(offer, selectionNotes)?.notes.length === 0 &&
        !connectionRuleLink(offer) &&
        routeLevelFact(offer) === routeLevelFact(first) &&
        JSON.stringify(offer.qualification) === JSON.stringify(first.qualification),
    );
  const route = entry.routes.length === 1 || sharedOffer ? first : undefined;
  const selector = multiclass ? undefined : (entry.selector ?? accessSelector(route));
  const levelFact =
    route && kind !== "feat" && distinctPrintedLevel(route) != null
      ? routeLevelFact(route)
      : undefined;
  const ancestryPools =
    kind === "access_providers"
      ? [
          ...new Set(
            entry.routes.flatMap(({ mechanism }) =>
              mechanism.kind === "ancestry_feat" && mechanism.pool
                ? [`${mechanism.pool} feat pool`]
                : [],
            ),
          ),
        ]
      : [];
  const decision = route && selectionDetails(route, selectionNotes);
  const provider =
    (kind === "access_providers" && !group?.dedications && !ancestryPools.length) ||
    (kind === "fixed_grant" && route?.award?.receipt.spell)
      ? providerComparison(entry.routes, context.parent?.level)
      : undefined;
  const sharedLevel = group?.level != null;
  const comparison = sharedLevel ? undefined : provider;
  const detailsNotes = comparison
    ? []
    : (decision?.notes ??
      (sharedLevel ? levelGroupFacts(route, provider) : undefined) ??
      route?.notes ??
      []);
  const rowContext = { ...context, path: [...context.path, kind, entry.id] };
  const dedication = selector && group?.dedications?.get(selector.dedication);
  const owner =
    dedication &&
    entry.context.find(
      (record) => record.navigation.record_key === selector?.dedication,
    );
  const via =
    comparison &&
    selector &&
    entry.context.find(
      (record) => record.navigation.record_key === selector.dedication,
    );
  const contexts = entry.context.filter((record) => record !== owner && record !== via);
  const incoming =
    sharedLevel && route
      ? qualificationDetails(route, "incoming", entry.navigation)
      : undefined;
  const compact =
    sharedLevel &&
    !entry.context.length &&
    !detailsNotes.length &&
    route &&
    !incoming?.notes.length &&
    !incoming?.source;
  return (
    <li
      onFocusCapture={onFocus}
      data-dedication={dedication ? true : undefined}
      data-compact={compact || undefined}
      className="record-progression__access"
    >
      {owner && dedication?.[0] === entry && (
        <h4>
          <ProgressionRecordLink context={rowContext} navigation={owner.navigation}>
            {owner.title}
          </ProgressionRecordLink>
        </h4>
      )}
      <ProgressionReference
        caption={caption}
        result={entry}
        visibleNotes={selectionNotes}
        context={rowContext}
        label={entry.title}
        navigation={entry.navigation}
        comparison={
          comparison && {
            ...comparison,
            notes: comparison.paired ? [] : comparison.notes,
            role: via ? (
              <>
                {comparison.role} through{" "}
                <ProgressionRecordLink
                  navigation={via.navigation}
                  context={rowContext}
                  secondary
                >
                  {via.title}
                </ProgressionRecordLink>
              </>
            ) : (
              comparison.role
            ),
          }
        }
        level={
          dedication && selector
            ? selector.selector_level
            : sharedLevel ||
                selectionLevelInHeading != null ||
                kind === "feat" ||
                levelFact
              ? undefined
              : multiclass ||
                  ancestryPools.length ||
                  route?.mechanism.kind === "ancestry_feat"
                ? entry.level
                : route && routeLevel(route)
        }
        facts={
          comparison
            ? []
            : [
                ...ancestryPools,
                ...(!sharedLevel && levelFact ? [levelFact] : []),
                ...progressionLevelFacts(multiclass || dedication ? undefined : route, {
                  printed:
                    sharedLevel || dedication
                      ? null
                      : !route && entry.routes.length > 1
                        ? entry.routes[0].printed_level
                        : undefined,
                  selector: dedication ? undefined : selector,
                }),
                ...(selector?.facts ?? []),
                ...(selector?.authored_notes ?? []),
              ]
        }
        metadata={
          !sharedLevel &&
          !group?.dedications &&
          (kind === "access_pool" || kind === "access_providers") &&
          !ancestryPools.length &&
          route?.mechanism.kind !== "ancestry_feat" &&
          !decision
            ? route?.label
            : undefined
        }
        details={
          <>
            <AccessQualifications
              paired={comparison?.paired}
              occurrences={sharedOffer ? [first] : entry.routes}
              ordinaryRead={entry.navigation}
              incoming={kind === "access_providers"}
              selectionNotes={selectionNotes}
              context={rowContext}
            />
            {(contexts.length > 0 || detailsNotes.length > 0) && (
              <ul className="record-progression__access-details">
                {contexts.map((record) => (
                  <li key={record.navigation.record_key}>
                    {record.role && <span>{record.role} </span>}
                    <ProgressionRecordLink
                      navigation={record.navigation}
                      context={rowContext}
                      secondary
                    >
                      {record.title}
                    </ProgressionRecordLink>
                  </li>
                ))}
                {detailsNotes.map((note, index) => (
                  <li key={index}>{note}</li>
                ))}
              </ul>
            )}
          </>
        }
      />
    </li>
  );
}

function AccessResults({
  selection,
  context,
  pool,
  ancestryRoutes,
  selectionNotes,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionPoolId;
  selectionNotes?: readonly string[];
  ancestryRoutes?: boolean;
  initialPage?: ProgressionAccessPageView;
}) {
  let kind: "fixed_grant" | "access_pool" | "access_providers";
  if (pool?.kind === "access" && pool.access_pool === "fixed_grants")
    kind = "fixed_grant";
  else kind = pool ? "access_pool" : "access_providers";
  const options = progressionAccessQuery(
    selection.record_key,
    context.generation,
    ancestryRoutes ? "ancestry_routes" : pool,
    false,
    context.visitScope,
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
              queryKey: options.queryKey,
            },
          ],
          pageParams: [0],
        }
      : undefined,
  });
  useCompleteList(options.queryKey, query);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries = pages?.flatMap(({ page }) => page.entries) ?? [];
  const hasEntries = entries.length > 0;
  const captionFor = recordCaptions(
    entries.map((e) => ({ ...e, label: e.title })),
    context.parent,
  );
  const pagesKey = JSON.stringify(options.queryKey);
  const partial = !!(query.hasNextPage || query.error || query.isFetching);
  const commonLevel =
    !partial && selectionNotes
      ? sharedSelectionLevel(
          entries.map((entry) =>
            entry.routes.length === 1 && entry.level === entry.routes[0].printed_level
              ? entry.routes[0]
              : undefined,
          ),
        )
      : undefined;
  return (
    <>
      {commonLevel != null && <h4>Level {commonLevel}</h4>}
      {(kind === "access_providers" || pool?.kind === "access") && (
        <ProgressionListCount
          section={pool?.kind === "access" ? pool.access_pool : "providers"}
          count={entries.length}
          partial={partial}
        />
      )}
      {kind === "access_providers" && !partial && (
        <ProgressionProviderColumns
          count={entries.length}
          hasTiming={() => entries.every((e) => providerComparison(e.routes)?.timing)}
        />
      )}
      {hasEntries && (
        <ProgressionAccessRows
          className="record-progression__relations"
          pages={pagesKey}
          items={entries}
          state={
            kind === "access_providers"
              ? {
                  scope: pagesKey,
                  expanded: context.expandedBranches,
                  setExpanded: context.setBranchExpanded,
                  partial,
                }
              : undefined
          }
          rowKey={(entry) => entry.id}
          describe={(entry) => ({
            label: entry.title,
            identity: entry.identity,
            route: entry.routes.length === 1 ? entry.routes[0] : undefined,
          })}
          renderRow={(entry, onFocus, group) => (
            <AccessEntry
              key={entry.id}
              entry={entry}
              context={context}
              kind={kind}
              caption={captionFor({ ...entry, label: entry.title }, group?.mixedKinds)}
              onFocus={onFocus}
              group={group}
              selectionNotes={selectionNotes}
              selectionLevelInHeading={commonLevel}
              multiclass={
                pool?.kind === "access" && pool.access_pool === "multiclass_feats"
              }
            />
          )}
        />
      )}
      {pool && pages && !partial && !hasEntries && (
        <p>No linked options in this pool.</p>
      )}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      <ProgressionReadStatus
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        pending={query.hasNextPage && !query.isPlaceholderData}
      />
    </>
  );
}

// A reverse edge can mention a record without requiring the record itself.
// Only promote one unambiguous typed witness. Multiple mentions stay together
// in the complete authored expression.
function referencedCondition(entry: ProgressionEntryView, recordKey: string) {
  if (entry.witnesses.length !== 1) return;
  const [witness] = entry.witnesses;
  for (const node of walkProgressionRequirements(entry.requirements)) {
    if (
      node.path === witness.path &&
      node.subject_key &&
      node.navigation?.record_key === recordKey
    ) {
      return {
        key: node.subject_key,
        destination: node.destination,
        label: node.label + (node.link_suffix ?? ""),
        path:
          !witness.alternative && flatPrerequisites(entry.requirements)
            ? node.path
            : undefined,
      };
    }
  }
}

function ProgressionResults({
  selection,
  context,
  excludeArchetypeOffers,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  initialPage?: ProgressionPageView;
  excludeArchetypeOffers?: boolean;
}) {
  const { generation } = context;
  const read = {
    kind: "required_by",
    ...(excludeArchetypeOffers ? { exclude_archetype_offers: true } : {}),
  } as const;
  const options = progressionResultsQuery(
    selection.record_key,
    generation,
    read,
    context.visitScope,
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
            },
          ],
          pageParams: [0],
        }
      : undefined,
    staleTime: Infinity,
    retry: false,
  });
  useCompleteList(options.queryKey, query);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries = pages?.flatMap(({ page }) => page.entries) ?? [];
  const captionFor = recordCaptions(
    entries.map((e) => ({ ...e, label: e.title })),
    context.parent,
  );
  return (
    <>
      {context.ancestors.length === 1 && (
        <ProgressionListCount
          section="required_by"
          count={entries.length}
          partial={!!(query.hasNextPage || query.error || query.isFetching)}
        />
      )}
      {entries.length > 0 && (
        <ul
          className="record-progression__relations"
          data-progression-pages={JSON.stringify(options.queryKey)}
        >
          {conditionRows(
            entries.map((entry) => ({
              entry,
              condition: referencedCondition(entry, selection.record_key),
            })),
            ({ condition }) =>
              condition &&
              JSON.stringify([condition.key, condition.destination?.visit_scope]),
          ).map(({ row: { entry, condition }, first }) => (
            <li key={entry.navigation.record_key}>
              {first && condition && (
                <h4>
                  {condition.path ? (
                    <ProgressionSubjectLink
                      subject={
                        condition.destination?.subject ?? {
                          kind: "requirement",
                          key: condition.key,
                        }
                      }
                      visitScope={condition.destination?.visit_scope}
                      label={condition.label}
                    >
                      {condition.label}
                    </ProgressionSubjectLink>
                  ) : (
                    condition.label
                  )}
                </h4>
              )}
              <ProgressionReference
                context={{
                  ...context,
                  path: [...context.path, "required_by", entry.navigation.record_key],
                }}
                label={entry.title}
                result={entry}
                navigation={entry.navigation}
                caption={captionFor({ ...entry, label: entry.title })}
                requirements={entry.requirements}
                witnesses={entry.witnesses}
                condensableMatch={entry.condensable_match ?? condition?.path}
                level={entry.level}
                direction={entry.has_prerequisite_dependents ? "down" : undefined}
              />
            </li>
          ))}
        </ul>
      )}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      <ProgressionReadStatus
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        pending={query.hasNextPage && !query.isPlaceholderData}
      />
    </>
  );
}

function prerequisiteKey(item: ProgressionRequirementView) {
  if (item.destination) return;
  if (item.subject_key) return item.subject_key;
  if (item.body.kind === "record" && !qualifiedRecord(item))
    return `record:${item.body.record_key}`;
}

function alsoRequires(
  requirements: ProgressionRequirementView[],
  condensableMatch: string | undefined,
  shownPrerequisiteKeys: ReadonlySet<string>,
) {
  if (condensableMatch === undefined) return;
  return flatPrerequisites(requirements)?.filter((leaf) => {
    const key = prerequisiteKey(leaf);
    return (
      leaf.path !== condensableMatch &&
      (key === undefined || !shownPrerequisiteKeys.has(key))
    );
  });
}

function RequirementList({
  entries,
  original = entries,
  context,
}: {
  entries: ProgressionRequirementView[];
  original?: ProgressionRequirementView[];
  context: ProgressionContext;
}) {
  // A filtered list may have several remaining siblings. Only the original
  // expression proves that those siblings are all mandatory.
  const shownPrerequisiteKeys = establishedFacts(
    context.shownPrerequisiteKeys,
    original,
  );
  const captionFor = recordCaptions(entries, context.parent);
  const compact = attributeAndSkills(entries);
  if (compact && compact.attribute.subject_key)
    return (
      <ul className="record-progression__requirements">
        <li className="record-progression__fact">
          <ProgressionSubjectLink
            subject={
              compact.attribute.destination?.subject ?? {
                kind: "requirement",
                key: compact.attribute.subject_key,
              }
            }
            visitScope={compact.attribute.destination?.visit_scope}
            label={compact.attribute.label}
          >
            {compact.attribute.label}
          </ProgressionSubjectLink>
        </li>
        <li className="record-progression__fact">
          {compact.rank} in {compact.links}
        </li>
      </ul>
    );
  return (
    <ul className="record-progression__requirements">
      {entries.map((item) => {
        const { body } = item;
        const children = requirementChildren(item);
        return (
          <li
            key={item.path}
            className={
              !item.navigation && !children.length
                ? "record-progression__fact"
                : undefined
            }
          >
            {item.navigation ? (
              <PrerequisiteReference
                item={item}
                label={item.label}
                caption={captionFor(item)}
                linkSuffix={item.link_suffix}
                navigation={item.navigation}
                subjectKey={item.subject_key}
                destination={item.destination}
                context={{
                  ...context,
                  shownPrerequisiteKeys,
                  path: [...context.path, "requirement", item.path],
                }}
              />
            ) : body.kind === "all_of" || body.kind === "any_of" ? (
              <strong>{item.label}</strong>
            ) : item.destination ? (
              <>
                <RequirementLink item={item} />
                <Qualifications notes={item.destination.qualifications} />
              </>
            ) : item.subject_key ? (
              <ProgressionSubjectLink
                subject={{ kind: "requirement", key: item.subject_key }}
                label={item.label}
              >
                {item.label}
              </ProgressionSubjectLink>
            ) : (
              <span>{item.label}</span>
            )}
            {children.length > 0 && (
              <RequirementList
                entries={children}
                context={{ ...context, shownPrerequisiteKeys }}
              />
            )}
          </li>
        );
      })}
    </ul>
  );
}

function RequirementProse({
  entries,
  label,
}: {
  entries: ProgressionRequirementView[];
  label: string;
}) {
  return (
    <div className="record-progression__meta">
      <strong>{label}</strong>{" "}
      {requirementPhrase(entries, (item) => (
        <RequirementLink item={item} />
      ))}
    </div>
  );
}

function useProgressionHandoffFocus(
  key: string,
  restore: ProgressionContext["restoreHandoff"],
) {
  return useCallback(
    (link: HTMLElement | null) => {
      if (link) restore(key, link);
    },
    [key, restore],
  );
}

function ProgressionRecordLink({
  navigation,
  context,
  occurrence = navigation.record_key,
  children,
  secondary = false,
  iconLabel,
}: {
  navigation: RecordNavigationView;
  context: ProgressionContext;
  occurrence?: string;
  children?: ReactNode;
  secondary?: boolean;
  iconLabel?: string;
}) {
  const linkKey = JSON.stringify([...context.path, "reference", occurrence]);
  const focusOnReturn = useProgressionHandoffFocus(linkKey, context.restoreHandoff);
  const destination = recordDestination({
    recordKey: navigation.record_key,
    selection: navigation,
  });
  function openReference(event: React.MouseEvent<HTMLElement>) {
    if (!isPrimaryActivation(event)) return;
    event.preventDefault();
    context.onReference(
      navigation.record_key,
      event.currentTarget,
      navigation,
      undefined,
      {
        kind: "progression-list",
        linkKey,
        rememberHandoff: () => context.rememberHandoff(linkKey),
      },
    );
  }
  if (iconLabel) {
    return (
      <ProgressionReadLink
        ref={focusOnReturn}
        navigation={navigation}
        label={iconLabel}
        onClick={openReference}
      />
    );
  }
  return (
    <AtlasLink
      ref={focusOnReturn}
      {...destination}
      className={
        secondary
          ? "record-progression__title record-progression__context-link"
          : "record-progression__title"
      }
      onClick={openReference}
    >
      {children}
    </AtlasLink>
  );
}

type ReferenceProps = {
  context: ProgressionContext;
  visibleNotes?: readonly string[];
  label: string;
  caption?: RecordCaption;
  linkSuffix?: string;
  navigation: RecordNavigationView;
  subjectKey?: string;
  destination?: ProgressionLinkView;
  result?: Pick<
    ProgressionSubjectView,
    "visit_scope" | "option_count" | "qualifications" | "facts"
  > & { actions?: ProgressionLinkView[] };
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
  condensableMatch?: string;
  level?: number | null;
  facts?: readonly string[];
  metadata?: ReactNode;
  comparison?: Parameters<typeof ProgressionRelationshipIdentity>[0]["comparison"];
  details?: ReactNode;
  direction?: "up" | "down";
  upstream?: ReactNode;
};

function ProgressionReference({
  caption,
  visibleNotes,
  context,
  label,
  linkSuffix,
  navigation,
  subjectKey,
  destination,
  result,
  requirements,
  witnesses,
  condensableMatch,
  level,
  facts,
  metadata,
  comparison,
  details,
  direction,
  upstream,
}: ReferenceProps) {
  const branchId = useId();
  const key = JSON.stringify([...context.path, direction]);
  const canExpand = Boolean(
    direction && !context.ancestors.includes(navigation.record_key),
  );
  const expanded = canExpand && context.expandedBranches.includes(key);
  const additional = alsoRequires(
    requirements ?? [],
    condensableMatch,
    context.shownPrerequisiteKeys,
  );
  const visibleRequirements = additional ?? requirements ?? [];
  const ways = result?.actions;
  const grouped = !!ways && ways.length > 1;
  const action = ways?.length === 1 ? ways[0] : destination;
  const branch = {
    ...context,
    ancestors: [...context.ancestors, navigation.record_key],
    visitScope:
      action?.subject.kind === "record" &&
      action.subject.record_key === navigation.record_key
        ? action.visit_scope
        : result?.visit_scope,
  };
  const alternatives =
    witnesses?.length && witnesses.every((witness) => witness.alternative);
  return (
    <div className="record-progression__branch">
      <div className="record-progression__relation">
        {canExpand && (
          <PaneIconButton
            label={expanded ? "Collapse " + label : "Expand " + label}
            aria-expanded={expanded}
            aria-controls={expanded ? branchId : undefined}
            onClick={() => context.setBranchExpanded(key, !expanded)}
            icon={expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
          />
        )}
        <ProgressionRelationshipIdentity
          title={
            grouped ? (
              label
            ) : (
              <ProgressionSubjectLink
                subject={
                  action?.subject ??
                  (subjectKey
                    ? { kind: "requirement", key: subjectKey }
                    : { kind: "record", record_key: navigation.record_key })
                }
                visitScope={action ? action.visit_scope : result?.visit_scope}
                label={label + (linkSuffix ?? "")}
                accessibleLabel={
                  caption?.disambiguates ? label + " · " + caption.text : undefined
                }
              >
                {label}
                {linkSuffix}
              </ProgressionSubjectLink>
            )
          }
          actions={
            <ProgressionRecordLink
              navigation={navigation}
              context={context}
              iconLabel={`Read ${label}${caption?.disambiguates ? " · " + caption.text : ""}`}
            />
          }
          level={level}
          optionCount={
            grouped
              ? undefined
              : ways?.length
                ? action?.option_count
                : result?.option_count
          }
          comparison={comparison}
          facts={caption ? [caption.text, ...(facts ?? [])] : facts}
          metadata={metadata}
        >
          {comparison && details}
          <Qualifications
            notes={(action?.qualifications ?? result?.qualifications)?.filter(
              (note) => !visibleNotes?.includes(note),
            )}
          />
          <ProgressionWays actions={ways} title={label} visibleNotes={visibleNotes} />
          <ListLinks links={result?.facts} />
          {visibleRequirements.length > 0 && (
            <RequirementProse
              entries={visibleRequirements}
              label={additional ? "Also requires" : "Prerequisites"}
            />
          )}
          {Boolean(alternatives) && (
            <div className="record-progression__meta">Alternative prerequisite</div>
          )}
        </ProgressionRelationshipIdentity>
      </div>
      {!comparison && details}
      {expanded && (
        <div className="record-progression__branches" id={branchId}>
          {direction === "up" ? (
            upstream
          ) : (
            <section>
              <h4>{sectionTitles.required_by}</h4>
              <ProgressionResults
                selection={navigation}
                context={withPrerequisites(branch, navigation, requirements ?? [])}
              />
            </section>
          )}
        </div>
      )}
    </div>
  );
}

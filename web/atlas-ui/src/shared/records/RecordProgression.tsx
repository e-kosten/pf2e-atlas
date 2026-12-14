import {
  ProgressionListContinuation,
  ProgressionListHeading,
  ProgressionListLayout,
  ProgressionListSection,
} from "./ProgressionListLayout";
import { Select } from "antd";
import {
  Fragment,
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
import { ChevronDown, ChevronRight, GitFork } from "lucide-react";
import {
  keepPreviousData,
  useInfiniteQuery,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { AtlasLink } from "../../app/AtlasLink";
import {
  recordDestination,
  recordProgressionDestination,
} from "../../app/destinations";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
import { useDesktopTab } from "../../app/DesktopTabContext";
import type {
  CompanionAcquisitionView,
  CompanionOptionView,
  CompanionRouteView,
  ProgressionAccessEntryView,
  ProgressionAccessPageView,
  ProgressionAccessOccurrenceView,
  ProgressionAccessEvidenceView,
  ProgressionConnectionScope,
  ProgressionPoolId,
  ProgressionAccessPoolView,
  ProgressionPageView,
  ProgressionGraphPageView,
  ProgressionGraphLinkView,
  ProgressionGraphNodeView,
  ProgressionPathDirection,
  ProgressionFamilyView,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import { LoadingStatus, useDelayedLoading } from "../ui/LoadingStatus";
import { InlineIconLink } from "../ui/actions/InlineAction";
import { PaneIconButton } from "../ui/actions/PaneAction";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ProgressionError } from "./ProgressionError";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import {
  ProgressionReadLink,
  ProgressionRelationshipIdentity,
  progressionLevelFacts,
} from "./ProgressionRelationship";
import {
  accessSelector,
  accessRouteNotes,
  qualificationNotes,
  routeRequirements,
  qualificationSource,
  selectorFacts,
  selectorSummary,
} from "./progressionAccessPresentation";
import { ClassAdvancement } from "./ReferenceProfiles";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import { walkProgressionRequirements } from "./progressionRequirements";
import {
  followProgressionVisit,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  type ProgressionFeatLevel,
  type ProgressionViewState,
} from "./progressionVisit";
import {
  recordReadingVisit,
  useRecordExploreLocation,
  useRecordReadingVisit,
} from "./recordExploreLocation";
import {
  archetypeFeatGroupsQuery,
  featPoolLevels,
  progressionLevel,
  type ProgressionRecordRoot,
  progressionResultsQuery,
  progressionAccessQuery,
  prepareProgressionList,
  progressionListQueries,
  progressionConnectionsQuery,
  progressionListSelection,
  archetypeAdditionalDependentsQuery,
  progressionQuery,
} from "./recordExploreQueries";

import {
  flatPrerequisites,
  requirementPhrase,
} from "./progressionRequirementPresentation";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
interface ProgressionContext {
  workspace?: boolean;
  generation: string;
  ancestors: readonly string[];
  path: readonly string[];
  shownPrerequisiteKeys: ReadonlySet<string>;
  companionAcquisition: readonly CompanionAcquisitionView[];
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

function RecordProgressionContent({
  detail,
  onReference,
  onReload,
  reloadLabel,
  workspace,
}: {
  detail: ProgressionRecordRoot;
  workspace?: {
    visit: string;
    transition: WorkspaceProgressionMode;
    renderLayout: WorkspaceProgressionLayout;
  };
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const generation = detail.artifact_generation;
  const router = useAtlasRouter();
  const readingVisit = useRecordReadingVisit();
  const visit = scopeProgressionVisit(router, workspace?.visit ?? readingVisit);
  const transition = workspace?.transition;
  const { progressionGraph } = useRecordExploreLocation();
  const client = useQueryClient();
  const selection = detail.selected;
  const historyKey = progressionVisitKey(visit, generation, selection, "expanded");
  const { data: expandedBranches } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: historyKey,
    queryFn: () => NO_EXPANDED_BRANCHES,
    initialData: NO_EXPANDED_BRANCHES,
    enabled: false,
  });
  const viewKey = useMemo(
    () => progressionVisitKey(visit, generation, selection, "view"),
    [generation, selection, visit],
  );
  useLayoutEffect(
    () => retainProgressionVisit(router, client, visit, generation, selection),
    [router, client, visit, generation, selection],
  );
  const entry: ProgressionViewState = {
    ...(workspace ? {} : { mode: progressionGraph ? "graph" : "list" }),
    scroll: {},
  };
  const { data: view } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: viewKey,
    queryFn: () => entry,
    initialData: entry,
    enabled: false,
  });
  const mode = transition?.mode ?? view.mode ?? "list";
  const standalone = Boolean(workspace);
  const switchingFrom = useRef<ProgressionMode>(undefined);
  const tab = useDesktopTab();
  const activeStage = tab?.active === false ? undefined : (tab?.activation ?? 0);
  const activation = useContext(ProgressionActivation);
  const isCurrentIntent = activation?.isCurrent;
  const [graphSwitch, setGraphSwitch] = useState<{
    key: typeof viewKey;
    activation?: number;
    intent?: number;
    listOffset: number;
    status: "preparing" | "canceled";
  }>();
  const currentSwitch =
    activeStage !== undefined &&
    graphSwitch?.key === viewKey &&
    graphSwitch.activation === activeStage &&
    graphSwitch.intent === activation?.revision
      ? graphSwitch
      : undefined;
  const preparingGraph =
    mode === "list" &&
    (standalone
      ? transition?.pending === "graph"
      : currentSwitch?.status === "preparing");
  const stagingGraph =
    mode === "list" &&
    (standalone ? Boolean(transition?.onGraphPrepared) : preparingGraph);
  const requestedMode = !standalone && preparingGraph ? "graph" : mode;
  const canceledOffset =
    !standalone && mode === "list" && currentSwitch?.status === "canceled"
      ? currentSwitch.listOffset
      : undefined;
  const surface = useRef<HTMLDivElement>(null);
  const pendingReaderRestore = useRef<{
    key: typeof viewKey;
    mode: ProgressionMode;
    offset: number;
  }>(undefined);
  const restoredHandoff = useRef<{ visitKey: typeof viewKey; linkKey: string }>(
    undefined,
  );
  useLayoutEffect(() => {
    const panel = surface.current;
    const scroller = progressionScroller(panel);
    if (!panel || !scroller) return;
    const offset =
      canceledOffset ??
      client.getQueryData<ProgressionViewState>(viewKey)?.scroll[mode];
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
      if (
        !standalone &&
        client.getQueryData<ProgressionViewState>(viewKey)?.mode !== mode
      )
        return;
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
        (standalone || stored.mode === mode) &&
        stored.scroll[mode] !== scrollTop
      ) {
        client.setQueryData(viewKey, {
          ...stored,
          scroll: { ...stored.scroll, [mode]: scrollTop },
        });
      }
    };
  }, [canceledOffset, client, readingVisit, router, standalone, mode, viewKey]);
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
  const rememberMode = useCallback(
    (next: ProgressionMode, previousOffset?: number) => {
      const pending = pendingReaderRestore.current;
      const pendingOffset =
        pending?.key === viewKey && pending.mode === mode ? pending.offset : undefined;
      const scrollTop =
        previousOffset ??
        pendingOffset ??
        progressionScroller(surface.current)?.scrollTop ??
        0;
      if (standalone) switchingFrom.current = mode;
      client.setQueryData<ProgressionViewState>(
        viewKey,
        (previous) =>
          previous && {
            ...previous,
            ...(standalone ? {} : { mode: next }),
            scroll: { ...previous.scroll, [mode]: scrollTop },
          },
      );
    },
    [client, mode, standalone, viewKey],
  );
  const stagedIntent = currentSwitch?.intent;
  const stagedOffset = currentSwitch?.listOffset;
  const showPreparedGraph = useCallback(() => {
    if (
      stagedOffset !== undefined &&
      (stagedIntent === undefined || isCurrentIntent?.(stagedIntent))
    )
      rememberMode("graph", stagedOffset);
  }, [isCurrentIntent, rememberMode, stagedIntent, stagedOffset]);
  if (!detail.progression) {
    return <p>No linked progression is available for this record.</p>;
  }
  function setBranchExpanded(key: string, open: boolean) {
    client.setQueryData<readonly string[]>(historyKey, (current) => {
      if (!current || current.includes(key) === open) return current;
      return open ? [...current, key] : current.filter((item) => item !== key);
    });
  }

  function followGraph(graph: GraphVisitSnapshot) {
    const offset = progressionScroller(surface.current)?.scrollTop;
    followProgressionVisit(
      router,
      client,
      {
        readingVisit,
        workspaceVisit: workspace?.visit,
        generation,
        subject: selection,
      },
      {
        view: {
          ...(standalone ? {} : { mode: "graph" }),
          scroll: { ...view.scroll, graph: offset },
          featLevel: view.featLevel,
          heritageLevels: view.heritageLevels,
        } satisfies ProgressionViewState,
        expanded: expandedBranches,
        graph,
      },
    );
  }

  function cancelMode() {
    if (transition) {
      transition.cancel();
      return;
    }
    const intent = activation?.cancel();
    if (currentSwitch && stagingGraph)
      setGraphSwitch({ ...currentSwitch, status: "canceled", intent });
  }

  function changeMode(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    if (transition) {
      transition.request(
        next,
        () => rememberMode(next),
        () =>
          prepareProgressionList(
            client,
            selection.record_key,
            generation,
            view.featLevel,
            view.heritageLevels,
          ),
        recoveryTrigger,
      );
    } else if (next === mode) {
      cancelMode();
    } else if (next === "graph") {
      if (preparingGraph) return;
      const pending = pendingReaderRestore.current;
      const pendingOffset =
        pending?.key === viewKey && pending.mode === "list"
          ? pending.offset
          : undefined;
      setGraphSwitch({
        key: viewKey,
        activation: activeStage,
        status: "preparing",
        intent: activation?.cancel(),
        listOffset:
          pendingOffset ?? progressionScroller(surface.current)?.scrollTop ?? 0,
      });
    } else {
      setGraphSwitch(undefined);
      rememberMode("list");
    }
  }

  const viewControl = (
    <ProgressionModeControl
      mode={requestedMode}
      pending={transition ? transition.pending : preparingGraph ? "graph" : undefined}
      onChange={changeMode}
      onCancel={cancelMode}
    />
  );
  const body = (
    <div className="record-progression__view" data-mode={requestedMode} ref={surface}>
      {!workspace && viewControl}
      {transition?.error != null && (
        <ProgressionError
          error={transition.error}
          retry={transition.retry}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {mode === "list" && (
        <ProgressionList
          selection={detail.selected}
          workspace={Boolean(workspace)}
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
          shownPrerequisiteKeys={NO_SHOWN_PREREQUISITES}
          companionAcquisition={[]}
          expandedBranches={expandedBranches}
          setBranchExpanded={setBranchExpanded}
          rememberHandoff={rememberHandoff}
          restoreHandoff={restoreHandoff}
          onReference={onReference}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {(mode === "graph" || stagingGraph) && (
        <Suspense
          fallback={
            preparingGraph ? null : <LoadingStatus label="Loading progression graph…" />
          }
        >
          <ProgressionGraph
            key={JSON.stringify(viewKey)}
            detail={detail}
            workspace={Boolean(workspace)}
            visit={visit}
            surface={surface}
            getScroller={() => progressionScroller(surface.current)}
            onReference={onReference}
            onReload={onReload}
            reloadLabel={reloadLabel}
            onList={(event) => changeMode("list", event.currentTarget)}
            onFollow={followGraph}
            onPrepared={
              transition
                ? transition.onGraphPrepared
                : stagingGraph
                  ? showPreparedGraph
                  : undefined
            }
          />
        </Suspense>
      )}
    </div>
  );
  return workspace ? workspace.renderLayout(viewControl, body) : body;
}

function progressionScroller(node: Element | null) {
  for (let parent = node?.parentElement; parent; parent = parent.parentElement) {
    if (/^(auto|scroll)$/.test(getComputedStyle(parent).overflowY)) return parent;
  }
  return document.scrollingElement;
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
  const SectionHeading = context.workspace ? "h2" : "h3";
  const reads = progressionListQueries(
    selection.record_key,
    context.generation,
    Boolean(context.workspace),
  );
  const overview = useQuery(reads.overview);
  const family = useQuery({ ...reads.family, enabled: Boolean(context.workspace) });
  const familyValue = context.workspace ? family.data?.result.contents : undefined;
  const layout = progressionListSelection(
    familyValue,
    overview.data?.result,
    featLevel,
    heritageLevels,
  );
  const additionalDependents = layout.offeredLevels.length > 0;
  const extra = useInfiniteQuery({
    ...archetypeAdditionalDependentsQuery(selection.record_key, context.generation),
    enabled: additionalDependents,
  });
  const queries = [overview, ...(context.workspace ? [family] : [])];
  const unavailable = queries.find(
    (query) => !query.data || isArtifactGenerationChanged(query.error),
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

  const root = {
    ...context,
    ancestors: [selection.record_key],
    companionAcquisition: data.companion_acquisition ?? [],
  };
  const {
    prerequisites,
    required_by: dependents,
    ancestry_feat_pools: ancestryPools,
    access_pools: accessPools,
    available_through: { access_providers: routes, ancestry_routes: access },
    incoming,
    outgoing,
  } = data.result;
  const shownDependents = additionalDependents
    ? extra.data?.pages[0]?.page
    : dependents;
  const showAccessProviders = routes.entries.length > 0 || routes.next_offset != null;
  const showAncestryRoutes = access.entries.length > 0 || access.next_offset != null;
  const bothAccessRoutes = showAccessProviders && showAncestryRoutes;
  const showDependents =
    Boolean(shownDependents?.entries.length || shownDependents?.next_offset != null) ||
    (additionalDependents && !shownDependents);
  const hasGrantPool = accessPools.some(
    ({ kind }) => kind === "fixed_grants" || kind === "class_features",
  );

  const list = (
    <div className="record-progression">
      {layout.sections.map((section) => {
        switch (section.kind) {
          case "class":
            return (
              <ClassProgression key="class" value={section.family} context={root} />
            );
          case "ancestry":
            return (
              <HeritageChoices
                key="ancestry"
                choices={section.family.choices}
                context={root}
              />
            );
          case "heritage":
            return (
              <HeritageProgression
                key="heritage"
                value={section.family}
                context={root}
              />
            );
          case "feats": {
            const { pool } = section;
            return (
              <FeatLevelSection
                key={JSON.stringify([root.generation, selection.record_key, pool])}
                title={section.title}
                pickerLabel={section.pickerLabel}
                pool={pool}
                levels={section.levels}
                level={section.level}
                selection={selection}
                context={root}
                onLevelChange={(level) => onHeritageLevel(section.trait, level)}
              />
            );
          case "archetype-feats":
            return (
              <ArchetypeFeatSection
                key={`archetype-feats:${root.generation}:${selection.record_key}`}
                offeredPools={section.pools}
                selection={selection}
                context={root}
                level={featLevel}
                onLevelChange={onFeatLevel}
              />
            );
          }
          case "prerequisites":
            return (
              <ProgressionListSection
                key={section.kind}
                title="Prerequisites"
                heading={SectionHeading}
              >
                <RequirementList entries={prerequisites} context={root} />
              </ProgressionListSection>
            );
          case "required-by":
            return (
              showDependents && (
                <ProgressionListSection
                  key={section.kind}
                  title="Required by"
                  heading={SectionHeading}
                >
                  <ProgressionResults
                    selection={selection}
                    context={withPrerequisites(root, selection, prerequisites)}
                    direction="required_by"
                    excludeArchetypeOffers={additionalDependents}
                    initialPage={shownDependents}
                  />
                </ProgressionListSection>
              )
            );
          case "available-through":
            return (
              <ProgressionListSection
                key={section.kind}
                title="Available through"
                heading={SectionHeading}
              >
                {showAccessProviders && (
                  <>
                    {bothAccessRoutes && <h3>Access routes</h3>}
                    <AccessResults
                      selection={selection}
                      context={root}
                      initialPage={routes}
                      moreLabel={bothAccessRoutes ? "More access routes" : undefined}
                    />
                  </>
                )}
                {showAncestryRoutes && (
                  <>
                    {bothAccessRoutes && <h3>Ancestry routes</h3>}
                    <ProgressionResults
                      selection={selection}
                      context={root}
                      direction="ancestry_routes"
                      initialPage={access}
                      moreLabel={bothAccessRoutes ? "More ancestry routes" : undefined}
                    />
                  </>
                )}
              </ProgressionListSection>
            );
          case "ancestry-access":
            return (
              <ProgressionListSection
                key={section.kind}
                title="Ancestry feat access"
                heading={SectionHeading}
              >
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
              </ProgressionListSection>
            );
          case "access-pool":
            return (
              <ProgressionListSection
                key={`access-pool:${section.pool.kind}`}
                title={section.title}
                heading={SectionHeading}
              >
                {(section.pool.selector
                  ? selectorSummary(section.pool.selector)
                  : section.pool.notes
                ).map((note) => (
                  <p key={note}>{note}</p>
                ))}
                <AccessResults
                  selection={selection}
                  context={root}
                  pool={{ kind: "access", access_pool: section.pool.kind }}
                />
              </ProgressionListSection>
            );
          case "embedded-pools":
            return (
              <ul key={section.kind} className="record-progression__pools">
                {accessPools.map((pool) => (
                  <li key={pool.kind}>
                    <AccessPool pool={pool} selection={selection} context={root} />
                  </li>
                ))}
              </ul>
            );
          case "connection":
            return (
              <RecordConnections
                key={`connection:${section.direction}:${section.scope ?? ""}`}
                direction={section.direction}
                scope={section.scope}
                heading={section.heading}
                first={
                  section.scope === undefined
                    ? section.direction === "incoming"
                      ? incoming
                      : outgoing
                    : undefined
                }
                selection={selection}
                context={root}
                hasGrantPool={section.scope === undefined && hasGrantPool}
              />
            );
        }
      })}
    </div>
  );
  return context.workspace ? (
    <ProgressionListLayout
      queryKey={["progression", context.generation, selection.record_key]}
    >
      {list}
    </ProgressionListLayout>
  ) : (
    list
  );
}

function featLevelLabel(level: number | null) {
  return level === null ? "Level not listed" : `Level ${level}`;
}

function ClassProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyView, { kind: "class" }>;
  context: ProgressionContext;
}) {
  const explorable = new Set(value.explorable_features);
  return (
    <>
      <ClassAdvancement
        renderHeading={(title) => <ProgressionListHeading title={title} />}
        value={{ advancement: value.advancement, journal: null, feat_search: null }}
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
      <FeatLevelSection
        title="Class feats"
        pickerLabel="Class feat level"
        levels={featPoolLevels(value.feat_pool)}
        pool={pool}
        selection={selection}
        context={context}
        onLevelChange={onLevelChange}
      />
    </>
  );
}

function useFeatLevelReveal() {
  const heading = useRef<HTMLHeadingElement>(null);
  const request = useRef<string | undefined>(undefined);
  const reveal = useCallback((level: string) => {
    if (request.current !== level) return;
    request.current = undefined;
    requestAnimationFrame(() => {
      if (request.current !== undefined) return;
      const target = heading.current;
      const section = target?.closest("section");
      const first = section?.querySelector(".record-progression__relations > li");
      if (!target?.isConnected || !section || !first) return;
      const bounds = progressionScroller(section)?.getBoundingClientRect();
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

function ArchetypeFeatSection({
  offeredPools,
  selection,
  context,
  level,
  onLevelChange,
}: {
  offeredPools: Extract<ProgressionPoolId, { kind: "archetype_feat_level" }>[];
  selection: RecordNavigationView;
  context: ProgressionContext;
  level?: number | null;
  onLevelChange: (level: number | null) => void;
}) {
  const [heading, rememberSelection, reveal] = useFeatLevelReveal();
  const client = useQueryClient();
  const offeredLevels = offeredPools.map((pool) => pool.level);
  const current = level != null && offeredLevels.includes(level) ? level : null;
  const value = current == null ? "any" : String(current);
  const query = useInfiniteQuery({
    ...archetypeFeatGroupsQuery(
      client,
      selection.record_key,
      context.generation,
      offeredPools,
      current,
    ),
    enabled: offeredLevels.length > 0,
    placeholderData: keepPreviousData,
  });
  const settled = query.isSuccess && !query.isPlaceholderData ? query.data : undefined;
  const [lastView, setLastView] = useState(settled);
  if (settled && lastView !== settled) setLastView(settled);
  const visible = isArtifactGenerationChanged(query.error)
    ? undefined
    : (query.data ?? lastView);
  useLayoutEffect(() => {
    if (settled && !query.isFetching) reveal(value);
  }, [query.isFetching, reveal, settled, value]);
  if (!offeredLevels.length) return null;

  return (
    <ProgressionListSection
      title="Archetype feats"
      headingRef={heading}
      className="record-progression__compact-rows"
      controls={
        <ProgressionFeatLevelPicker
          label="Offered feat level"
          loading={query.isFetching}
          value={value}
          options={[
            { value: "any", label: "Any level" },
            ...offeredLevels.map((item) => ({
              value: String(item),
              label: featLevelLabel(item),
            })),
          ]}
          onChange={(next) => {
            rememberSelection(next);
            onLevelChange(next === "any" ? null : Number(next));
          }}
        />
      }
    >
      {query.error && (
        <ProgressionError
          error={query.error}
          retry={() =>
            void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
          }
          onReload={context.onReload}
          reloadLabel={context.reloadLabel}
        />
      )}
      {visible?.pages.flatMap(({ groups, allLevels }) =>
        groups.map(({ pool, first }) => (
          <div className="record-progression__archetype-level" key={pool.level}>
            {(allLevels || pool.level !== current) && (
              <h3>{featLevelLabel(pool.level)}</h3>
            )}
            <AccessResults
              selection={selection}
              context={{ ...context, companionAcquisition: first.companionAcquisition }}
              pool={pool}
              initialPage={first.page}
              offeredSelection={allLevels ? null : pool.level}
            />
          </div>
        )),
      )}
      {query.hasNextPage && !query.isPlaceholderData && !query.error && (
        <ProgressionListContinuation
          error={undefined}
          retry={() => void query.fetchNextPage()}
          more={{
            label: "Show more feat levels",
            loading: query.isFetchingNextPage,
            activate: () => void query.fetchNextPage(),
          }}
        />
      )}
    </ProgressionListSection>
  );
}

function FeatLevelSection({
  title,
  pickerLabel,
  levels,
  pool,
  level,
  selection,
  context,
  onLevelChange,
}: {
  title: string;
  pickerLabel: string;
  levels: readonly (number | null)[];
  pool: ProgressionFeatGroupPool;
  level: ProgressionFeatLevel;
  selection: RecordNavigationView;
  context: ProgressionContext;
  onLevelChange: (level: ProgressionFeatLevel) => void;
}) {
  const [heading, rememberSelection, reveal] = useFeatLevelReveal();
  const value = String(level ?? "unlisted");
  const query = useInfiniteQuery({
    ...progressionFeatGroupsQuery(
      selection.record_key,
      context.generation,
      pool,
      level,
    ),
    placeholderData: keepPreviousData,
  });
  const settled = query.isPlaceholderData ? undefined : query.data?.pages;
  const [lastPages, setLastPages] = useState(settled);
  if (settled && settled !== lastPages) setLastPages(settled);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : (query.data?.pages ?? lastPages);
  const committed = pages?.[0];
  const groups = new Map<
    number | null,
    {
      entry: ProgressionAccessEntryView;
      companionAcquisition: readonly CompanionAcquisitionView[];
    }[]
  >();
  pages?.forEach(({ page, companionAcquisition }) => {
    for (const group of page.groups) {
      const entries = groups.get(group.level ?? null) ?? [];
      entries.push(...group.entries.map((entry) => ({ entry, companionAcquisition })));
      groups.set(group.level ?? null, entries);
    }
  });
  useLayoutEffect(() => {
    if (settled && !query.error && !query.isFetching) reveal(value);
  }, [query.error, query.isFetching, reveal, settled, value]);

  return (
    <ProgressionListSection
      title={title}
      headingRef={heading}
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
          options={[
            { value: "any", label: "Any level" },
            ...levels.map((item) => ({
              value: String(item ?? "unlisted"),
              label: featLevelLabel(item),
            })),
          ]}
          onChange={(next) => {
            rememberSelection(next);
            onLevelChange(
              next === "any" ? "any" : next === "unlisted" ? null : Number(next),
            );
          }}
        />
      }
    >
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
              {entries.map(({ entry, companionAcquisition }) => (
                <AccessEntry
                  key={entry.id}
                  entry={entry}
                  context={{
                    ...context,
                    companionAcquisition,
                    path: [...context.path, JSON.stringify(pool), String(groupLevel)],
                  }}
                  kind="feat"
                  dedication={
                    pool.kind === "archetype" ? selection.record_key : undefined
                  }
                />
              ))}
            </ul>
          </div>
        ))}
      {pages && !groups.size && <p>No linked feats at this level.</p>}
      {query.isPending && <LoadingStatus label="Loading feats…" />}
      <ProgressionListContinuation
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        more={
          query.hasNextPage && !query.isPlaceholderData
            ? {
                label: level === "any" ? "More feats" : "More feats at this level",
                loading: query.isFetchingNextPage,
                activate: () => void query.fetchNextPage(),
              }
            : undefined
        }
      />
    </ProgressionListSection>
  );
}

function HeritageRelationship({
  node,
  context,
}: {
  node: ProgressionGraphNodeView;
  context: ProgressionContext;
}) {
  return (
    <li>
      {node.navigation ? (
        <ProgressionReference
          navigation={node.navigation}
          label={node.label}
          context={context}
        />
      ) : (
        <div className="record-progression__relation">
          <ProgressionRelationshipIdentity
            title={
              <ProgressionSubjectLink subject={node.subject} label={node.label}>
                {node.label}
              </ProgressionSubjectLink>
            }
          />
        </div>
      )}
      <FeatLevelSection
        title="Ancestry feats"
        pickerLabel="Ancestry feat level"
        levels={featPoolLevels(value.feat_pool)}
        pool={pool}
        selection={selection}
        context={context}
        onLevelChange={onLevelChange}
      />
    </>
  );
}

function HeritageProgression({
  value,
  context,
}: {
  value: Extract<ProgressionFamilyView, { kind: "heritage" }>;
  context: ProgressionContext;
}) {
  if (!value.parent) return value.versatile ? <p>Versatile heritage</p> : null;
  return (
    <ProgressionListSection
      title="Heritage of"
      className="record-progression__compact-rows"
    >
      <ul className="record-progression__relations">
        <HeritageRelationship node={value.parent} context={context} />
      </ul>
    </ProgressionListSection>
  );
}

function RecordConnections({
  first,
  direction,
  selection,
  context,
  hasGrantPool = false,
  scope,
  heading,
}: {
  first?: ProgressionGraphPageView | null;
  direction: ProgressionPathDirection;
  selection: RecordNavigationView;
  context: ProgressionContext;
  hasGrantPool?: boolean;
  scope?: ProgressionConnectionScope;
  heading?: string;
}) {
  const key = selection.record_key;
  const client = useQueryClient();
  const options = progressionConnectionsQuery(
    client,
    key,
    context.generation,
    direction,
    scope,
    Boolean(context.workspace),
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: first
      ? {
          pages: [
            { ...first, companionAcquisition: [...context.companionAcquisition] },
          ],
          pageParams: [0],
        }
      : undefined,
  });
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const links =
    pages?.flatMap((page) => {
      const supplemental: ProgressionGraphLinkView[] = [];
      if (direction === "incoming" || !hasGrantPool) {
        for (const { record, access } of page.record_routes ?? []) {
          for (const route of access) {
            if (route.kind !== "grant") continue;
            supplemental.push({
              neighbor: {
                subject: { kind: "record", record_key: record.navigation.record_key },
                kind: "record",
                label: record.title,
                level: record.level,
                navigation: record.navigation,
              },
              route,
            });
          }
        }
      }
      return [...page.links, ...supplemental].map((link) => ({
        ...link,
        companionAcquisition: page.companionAcquisition,
      }));
    }) ?? [];
  const compactConnections = Boolean(context.workspace);
  const SectionHeading = compactConnections ? "h2" : "h3";
  if (query.isPending)
    return context.workspace ? null : <LoadingStatus label="Loading connections…" />;
  if (!links.length && !query.hasNextPage && !query.error) return null;
  return (
    <ProgressionListSection
      title={
        heading ??
        (direction === "incoming" ? "Incoming connections" : "Outgoing connections")
      }
      heading={SectionHeading}
      pages={JSON.stringify(options.queryKey)}
      className={compactConnections ? "record-progression__compact-rows" : undefined}
    >
      {links.length > 0 && (
        <ul className="record-progression__relations">
          {links.map(({ neighbor, route, companionAcquisition }) => {
            const rowKey = `${JSON.stringify(neighbor.subject)}:${route.id}`;
            const selector = accessSelector(route.occurrence);
            const qualifiers = [
              route.level != null && `Level ${route.level}`,
              route.feat_level != null && `Printed level ${route.feat_level}`,
              (selector?.selector_level ?? route.selector_level) != null &&
                `Selector level ${selector?.selector_level ?? route.selector_level}`,
              ...accessRouteNotes(route),
            ].filter(Boolean);
            const rowContext = {
              ...context,
              companionAcquisition,
              path: [...context.path, direction, rowKey],
            };
            const read = neighbor.navigation;
            const metadata =
              route.label !== heading &&
              (!compactConnections ||
                (route.kind !== "declared_grant" && scope !== "skill_grants"))
                ? route.label
                : undefined;
            return (
              <li
                key={rowKey}
                className={
                  compactConnections ? "record-progression__relation" : undefined
                }
              >
                {compactConnections || !read ? (
                  <ProgressionRelationshipIdentity
                    title={
                      compactConnections ? (
                        <ProgressionSubjectLink
                          subject={neighbor.subject}
                          label={neighbor.label}
                        >
                          {neighbor.label}
                        </ProgressionSubjectLink>
                      ) : (
                        neighbor.label
                      )
                    }
                    level={neighbor.level}
                    facts={facts}
                    metadata={metadata}
                    actions={
                      read && (
                        <ProgressionRecordLink
                          navigation={read}
                          context={rowContext}
                          iconLabel={`Read ${neighbor.label}`}
                        />
                      )
                    }
                  />
                ) : (
                  <ProgressionReference
                    context={rowContext}
                    navigation={read}
                    label={neighbor.label}
                    level={neighbor.level}
                    facts={facts}
                    metadata={metadata}
                  />
                )}
                <AccessQualifications
                  occurrences={route.occurrence ? [route.occurrence] : []}
                  ordinaryRead={read}
                  incoming={direction === "incoming"}
                  context={rowContext}
                />
              </li>
            );
          })}
        </ul>
      )}
      <ProgressionListContinuation
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        more={
          query.hasNextPage
            ? {
                label: scope
                  ? `More ${heading?.toLowerCase() ?? "connections"}`
                  : "More connections",
                loading: query.isFetchingNextPage,
                activate: () => void query.fetchNextPage(),
              }
            : undefined
        }
      />
    </ProgressionListSection>
  );
}

function PrerequisiteBranch({
  selection,
  context,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
}) {
  const query = useQuery(
    progressionQuery(selection.record_key, context.generation, {
      kind: "prerequisites",
    }),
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
  return (
    <RequirementList
      entries={query.data.result.prerequisites}
      context={{
        ...context,
        companionAcquisition: query.data.companion_acquisition ?? [],
      }}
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
    <details
      open={expanded}
      onToggle={(event) => context.setBranchExpanded(key, event.currentTarget.open)}
    >
      <summary>{label}</summary>
      {expanded && (
        <ProgressionResults
          selection={selection}
          context={poolContext}
          direction="pool"
          traitKey={traitKey}
        />
      )}
    </details>
  );
}

function AccessPool({
  pool,
  selection,
  context,
}: {
  pool: ProgressionAccessPoolView;
  selection: RecordNavigationView;
  context: ProgressionContext;
}) {
  const poolContext = { ...context, path: [...context.path, "access-pool", pool.kind] };
  const key = JSON.stringify(poolContext.path);
  const expanded = context.expandedBranches.includes(key);
  return (
    <details
      open={expanded}
      onToggle={(event) => context.setBranchExpanded(key, event.currentTarget.open)}
    >
      <summary>{pool.label}</summary>
      {expanded && (
        <>
          {(pool.selector ? selectorSummary(pool.selector) : pool.notes).map((note) => (
            <p key={note}>{note}</p>
          ))}
          <AccessResults
            selection={selection}
            context={poolContext}
            pool={{ kind: "access", access_pool: pool.kind }}
          />
        </>
      )}
    </details>
  );
}

function AccessQualifications({
  occurrences,
  evidence = [],
  ordinaryRead,
  context,
  incoming,
}: {
  occurrences: readonly ProgressionAccessOccurrenceView[];
  evidence?: readonly ProgressionAccessEvidenceView[];
  ordinaryRead?: RecordNavigationView | null;
  context: ProgressionContext;
  incoming: boolean;
}) {
  const routes = occurrences.flatMap((occurrence) => {
    const { qualification } = occurrence;
    if (!qualification) return [];
    const notes = qualificationNotes(qualification, incoming ? "incoming" : "outgoing");
    const source =
      incoming ||
      qualification.evidence?.some((item) => item.navigation?.passage) ||
      (qualification.trigger && !qualification.trigger.description)
        ? qualificationSource(occurrence, ordinaryRead)
        : undefined;
    // The selected destination already displays its normal prerequisite tree.
    // Incoming routes add their trigger, waiver or unresolved route policy here.
    const entries = incoming ? [] : routeRequirements(qualification);
    return [
      {
        occurrence,
        entries,
        notes,
        source,
        key: JSON.stringify([notes, entries, source]),
      },
    ];
  });
  const distinct = routes.some((route) => route.key !== routes[0]?.key);
  return (distinct ? routes : routes.slice(0, 1)).flatMap(
    ({ occurrence, entries, notes, source }, index) => {
      if (!distinct && !notes.length && !entries.length && !source) return [];
      const offeredLevel =
        "offered_level" in occurrence.mechanism
          ? occurrence.mechanism.offered_level
          : undefined;
      const listing = occurrence.evidence?.find(
        ({ kind }) => kind === "archetype_listing",
      );
      const routeSource =
        distinct && listing
          ? evidence.find(
              (item) =>
                item.occurrence === listing.occurrence &&
                item.location.record === listing.location.record &&
                item.location.field === listing.location.field,
            )?.navigation
          : undefined;
      return [
        <Fragment key={occurrence.id}>
          {distinct && (
            <div className="record-progression__meta">
              {offeredLevel == null
                ? `Route ${index + 1}`
                : `Offer ${index + 1} · Level ${offeredLevel}`}
              {routeSource && (
                <>
                  {" · "}
                  <ProgressionRecordLink
                    navigation={routeSource}
                    context={context}
                    occurrence={occurrence.id}
                    secondary
                  >
                    Read offer
                  </ProgressionRecordLink>
                </>
              )}
            </div>
          )}
          {distinct &&
            !incoming &&
            occurrence.qualification?.complete &&
            !notes.length &&
            !entries.length && (
              <div className="record-progression__meta">No additional requirements</div>
            )}
          {entries.length > 0 && (
            <RequirementProse
              entries={entries}
              label="Also requires"
              context={context}
            />
          )}
          {notes.map((note) => (
            <div key={note} className="record-progression__meta">
              {note}
            </div>
          ))}
          {source && (
            <ProgressionRecordLink
              navigation={source}
              context={context}
              occurrence={occurrence.id}
              secondary
            >
              Read rule
            </ProgressionRecordLink>
          )}
        </Fragment>,
      ];
    },
  );
}

function AccessEntry({
  entry,
  context,
  kind,
  dedication,
}: {
  entry: ProgressionAccessEntryView;
  context: ProgressionContext;
  kind: "feat" | "fixed_grant" | "access_pool" | "access_providers";
  dedication?: string;
}) {
  const requirements =
    entry.requirements.kind === "included" ? entry.requirements : undefined;
  const visibleRequirements =
    dedication && requirements
      ? withoutOwnDedication(requirements.tree, requirements.witnesses, dedication)
      : requirements?.tree;
  const rowContext = { ...context, path: [...context.path, kind, entry.id] };
  return (
    <li className="record-progression__access">
      <ProgressionReference
        context={rowContext}
        label={entry.title}
        navigation={entry.navigation}
        level={kind === "feat" ? undefined : entry.level}
        requirements={visibleRequirements}
        witnesses={requirements?.witnesses}
        condensableMatch={dedication ? undefined : requirements?.condensable_match}
        facts={progressionLevelFacts(entry)}
        metadata={
          kind === "access_pool" || kind === "access_providers" ? entry.slot : undefined
        }
        details={
          <>
            {!!entry.offerings?.length && (
              <ul className="record-progression__access-offerings">
                {entry.offerings.map((offering) => (
                  <li key={JSON.stringify(offering)}>
                    {offering.slot} · Level {offering.level}
                    {offering.notes.length > 0 && ` · ${offering.notes.join(" · ")}`}
                  </li>
                ))}
              </ul>
            )}
            {(entry.context.length > 0 || entry.notes.length > 0) && (
              <ul className="record-progression__access-details">
                {entry.context.map((record) => (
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
                {entry.notes.map((note) => (
                  <li key={note}>{note}</li>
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
  initialPage,
  moreLabel = "Show more",
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionPoolId;
  initialPage?: ProgressionAccessPageView;
  moreLabel?: string;
}) {
  const { generation } = context;
  const direction = pool ? "access_pool" : "access_providers";
  const level = progressionLevel(pool);
  const isLevelPool = level !== undefined;
  const options = progressionAccessQuery(selection.record_key, generation, pool);
  const client = useQueryClient();
  const initial = client.getQueryState(options.queryKey);
  const canInitialize =
    !initial || (!initial.data && initial.fetchStatus === "idle")
      ? initialPage
      : undefined;
  const query = useInfiniteQuery({
    ...options,
    placeholderData: isLevelPool ? keepPreviousData : undefined,
    initialData: canInitialize
      ? {
          pages: [
            {
              page: canInitialize,
              companionAcquisition: [...context.companionAcquisition],
              queryKey: options.queryKey,
            },
          ],
          pageParams: [0],
        }
      : undefined,
  });
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const hasEntries = pages?.some(({ page }) => page.entries.length > 0) ?? false;
  return (
    <>
      {hasEntries && (
        <ul
          className="record-progression__relations"
          data-progression-pages={JSON.stringify(options.queryKey)}
        >
          {pages?.flatMap(({ page, companionAcquisition }) =>
            page.entries.map((entry) => {
              const selector =
                pool?.kind === "access" && pool.access_pool === "multiclass_feats"
                  ? undefined
                  : (entry.selector ??
                    entry.access_occurrences
                      ?.map(accessSelector)
                      .find((value) => value !== undefined));
              const selectorLevel = selector?.selector_level ?? entry.selector_level;
              const notes = selector ? (entry.non_selector_notes ?? []) : entry.notes;
              const authoredNotes =
                entry.legacy_prerequisite_note !== undefined &&
                notes[notes.length - 1] === entry.legacy_prerequisite_note
                  ? notes.slice(0, -1)
                  : notes;
              const detailsNotes = selector
                ? [...authoredNotes, ...selector.authored_notes]
                : authoredNotes;
              return (
                <li key={entry.id} className="record-progression__access">
                  <ProgressionReference
                    context={{
                      ...context,
                      companionAcquisition,
                      path: [...context.path, direction, entry.id],
                    }}
                    label={entry.title}
                    navigation={entry.navigation}
                    level={isLevelPool ? undefined : entry.level}
                    metadata={[
                      !isLevelPool && !fixedGrant ? entry.slot : undefined,
                      entry.feat_level != null
                        ? `Feat level ${entry.feat_level}`
                        : undefined,
                      selectorLevel != null
                        ? `Selector level ${selectorLevel}`
                        : undefined,
                      ...(selector ? selectorFacts(selector) : []),
                    ]
                      .filter(Boolean)
                      .join(" · ")}

                    details={
                      <>
                        <AccessQualifications
                          occurrences={entry.access_occurrences ?? []}
                          evidence={entry.evidence}
                          ordinaryRead={entry.navigation}
                          incoming={!pool}
                          context={{
                            ...context,
                            companionAcquisition,
                            path: [
                              ...context.path,
                              direction,
                              entry.id,
                              "qualification",
                            ],
                          }}
                        />
                        {!!entry.offerings?.length && (
                          <ul className="record-progression__access-offerings">
                            {entry.offerings.map((offering) => (
                              <li key={JSON.stringify(offering)}>
                                {offering.slot} · Level {offering.level}
                                {offering.notes.length > 0 &&
                                  ` · ${offering.notes.join(" · ")}`}
                              </li>
                            ))}
                          </ul>
                        )}
                        {(entry.context.length > 0 || detailsNotes.length > 0) && (
                          <ul className="record-progression__access-details">
                            {entry.context.map((record) => (
                              <li key={record.navigation.record_key}>
                                {record.role && <span>{record.role} </span>}
                                <ProgressionRecordLink
                                  navigation={record.navigation}
                                  context={context}
                                  occurrence={JSON.stringify([
                                    direction,
                                    entry.id,
                                    record.navigation.record_key,
                                  ])}
                                  secondary
                                >
                                  {record.title}
                                </ProgressionRecordLink>
                              </li>
                            ))}
                            {detailsNotes.map((note) => (
                              <li key={note}>{note}</li>
                            ))}
                          </ul>
                        )}
                      </>
                    }
                  />
                </li>
              );
            }),
          )}
        </ul>
      )}
      {pool && pages && !hasEntries && <p>No linked options in this pool.</p>}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      <ProgressionListContinuation
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        more={
          query.hasNextPage
            ? {
                label: moreLabel,
                loading: query.isFetchingNextPage,
                activate: () => void query.fetchNextPage(),
              }
            : undefined
        }
      />
    </>
  );
}

function ProgressionResults({
  selection,
  context,
  direction,
  traitKey,
  moreLabel = "Show more",
  excludeArchetypeOffers,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  initialPage?: ProgressionPageView;
  excludeArchetypeOffers?: boolean;
  moreLabel?: string;
} & (
  | { direction: "required_by" | "ancestry_routes"; traitKey?: never }
  | { direction: "pool"; traitKey: string }
)) {
  const { generation } = context;
  const accessRows = direction !== "required_by";
  const read =
    direction === "pool"
      ? ({ kind: "pool", pool: { kind: "ancestry", trait_key: traitKey } } as const)
      : direction === "required_by" && excludeArchetypeOffers
        ? ({ kind: "required_by", exclude_archetype_offers: true } as const)
        : { kind: direction };
  const options = progressionResultsQuery(
    selection.record_key,
    generation,
    read,
    Boolean(context.workspace),
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
              companionAcquisition: [...context.companionAcquisition],
            },
          ],
          pageParams: [0],
        }
      : undefined,
    staleTime: Infinity,
    retry: false,
  });
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries = pages?.flatMap(({ page }) => page.entries) ?? [];

  return (
    <>
      {entries.length > 0 && (
        <ul
          className="record-progression__relations"
          data-progression-pages={JSON.stringify(options.queryKey)}
        >
          {pages?.flatMap(({ page, companionAcquisition }) =>
            page.entries.map((entry) => (
              <li key={entry.navigation.record_key}>
                <ProgressionReference
                  context={{
                    ...context,
                    companionAcquisition,
                    path: [...context.path, direction, entry.navigation.record_key],
                  }}
                  label={entry.title}
                  navigation={entry.navigation}
                  requirements={accessRows ? undefined : entry.requirements}
                  witnesses={accessRows ? undefined : entry.witnesses}
                  condensableMatch={accessRows ? undefined : entry.condensable_match}
                  details={
                    accessRows && (
                      <AccessQualifications
                        occurrences={entry.access_occurrences ?? []}
                        ordinaryRead={entry.navigation}
                        incoming={direction === "ancestry_routes"}
                        context={{
                          ...context,
                          companionAcquisition,
                          path: [
                            ...context.path,
                            direction,
                            entry.navigation.record_key,
                          ],
                        }}
                      />
                    )
                  }
                  level={entry.level}
                  direction={
                    direction === "required_by" && entry.has_prerequisite_dependents
                      ? "down"
                      : undefined
                  }
                />
                {direction === "ancestry_routes" &&
                  Array.from(
                    new Set(
                      (page.ancestry_evidence ?? [])
                        .filter(
                          ({ provider }) => provider === entry.navigation.record_key,
                        )
                        .map(({ pool }) => `${pool} feat pool`),
                    )
                  : undefined;
              return (
                <li key={entry.navigation.record_key}>
                  <ProgressionReference
                    context={{
                      ...context,
                      companionAcquisition,
                      path: [...context.path, direction, entry.navigation.record_key],
                    }}
                    label={entry.title}
                    navigation={entry.navigation}
                    requirements={entry.requirements}
                    witnesses={entry.witnesses}
                    condensableMatch={entry.condensable_match}
                    level={entry.level}
                    facts={pools && [...pools]}
                    direction={
                      direction === "required_by" && entry.has_prerequisite_dependents
                        ? "down"
                        : undefined
                    }
                  />
                </li>
              );
            }),
          )}
        </ul>
      )}
      {direction === "pool" && pages && entries.length === 0 && (
        <p>No linked feats in this pool.</p>
      )}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      <ProgressionListContinuation
        error={query.error}
        retry={() =>
          void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch())
        }
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
        more={
          !!pages && query.hasNextPage && !query.error
            ? {
                label: moreLabel,
                loading: query.isFetchingNextPage,
                activate: () => void query.fetchNextPage(),
              }
            : undefined
        }
      />
    </>
  );
}

function prerequisiteKey({
  kind,
  navigation,
  subject_key,
}: ProgressionRequirementView) {
  if (kind === "record" && navigation) return `record:${navigation.record_key}`;
  return subject_key;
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
  context,
}: {
  entries: ProgressionRequirementView[];
  context: ProgressionContext;
}) {
  return (
    <ul className="record-progression__requirements">
      {entries.map((item) => {
        const { children } = item;
        const acquisition =
          item.companion &&
          context.companionAcquisition.find(
            ({ capability }) => capability === item.companion,
          );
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
              <ProgressionReference
                label={item.label}
                linkSuffix={item.link_suffix}
                navigation={item.navigation}
                subjectKey={item.subject_key}
                direction={item.has_prerequisites ? "up" : undefined}
                context={{
                  ...context,
                  path: [...context.path, "requirement", item.path],
                }}
              />
            ) : item.kind === "all_of" || item.kind === "any_of" ? (
              <strong>{item.label}</strong>
            ) : context.workspace && item.subject_key ? (
              <ProgressionSubjectLink
                subject={{ kind: "requirement", key: item.subject_key }}
                label={item.label}
              >
                {item.label}
              </ProgressionSubjectLink>
            ) : (
              <span>{item.label}</span>
            )}
            {acquisition && (
              <CompanionAcquisition
                acquisition={acquisition}
                context={context}
                path={item.path}
              />
            )}
            {children.length > 0 && (
              <RequirementList entries={children} context={context} />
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
  context,
}: {
  entries: ProgressionRequirementView[];
  label: string;
  context: ProgressionContext;
}) {
  const acquisitionPaths = new Map<string, string>();
  for (const { companion, path } of walkProgressionRequirements(entries)) {
    if (companion && !acquisitionPaths.has(companion))
      acquisitionPaths.set(companion, path);
  }
  const acquisitions = context.companionAcquisition.flatMap((acquisition) => {
    const path = acquisitionPaths.get(acquisition.capability);
    return path ? [{ acquisition, path }] : [];
  });
  return (
    <>
      <div className="record-progression__meta">
        <strong>{label}</strong>{" "}
        {requirementPhrase(entries, (item) => {
          const text = item.label + (item.link_suffix ?? "");
          if (context.workspace && (item.subject_key || item.navigation)) {
            return (
              <ProgressionSubjectLink
                subject={
                  item.subject_key
                    ? { kind: "requirement", key: item.subject_key }
                    : { kind: "record", record_key: item.navigation!.record_key }
                }
                label={text}
              >
                {text}
              </ProgressionSubjectLink>
            );
          }
          return item.navigation ? (
            <span>
              <ProgressionRecordLink
                navigation={item.navigation}
                context={context}
                occurrence={item.path}
                secondary
              >
                {item.label}
              </ProgressionRecordLink>
              {item.link_suffix}
            </span>
          ) : (
            text
          );
        })}
      </div>
      {acquisitions.map(({ acquisition, path }) => (
        <CompanionAcquisition
          key={path}
          acquisition={acquisition}
          context={context}
          path={path}
        />
      ))}
    </>
  );
}

function CompanionAcquisition({
  acquisition,
  context,
  path,
}: {
  acquisition: CompanionAcquisitionView;
  context: ProgressionContext;
  path: string;
}) {
  const acquisitionContext = {
    ...context,
    path: [...context.path, "companion", path, acquisition.capability],
  };
  const key = JSON.stringify(acquisitionContext.path);
  const expanded = context.expandedBranches.includes(key);
  const special = acquisition.providers.filter((provider) => provider.special);
  const specialRoutes = acquisition.providers.flatMap((provider) =>
    provider.routes.filter((route) => route.special),
  );
  return (
    <details
      className="record-progression__acquisition"
      open={expanded}
      onToggle={(event) => context.setBranchExpanded(key, event.currentTarget.open)}
    >
      <summary>{acquisition.label}</summary>
      {expanded && (
        <div className="record-progression__acquisition-body">
          <ul>
            {acquisition.providers
              .filter((provider) => !provider.special)
              .map((provider) => (
                <li
                  key={provider.record.navigation.record_key}
                  className="record-progression__provider"
                >
                  <CompanionOption
                    option={provider.record}
                    context={acquisitionContext}
                  />
                  <CompanionRoutes
                    routes={provider.routes.filter((route) => !route.special)}
                    context={{
                      ...acquisitionContext,
                      path: [
                        ...acquisitionContext.path,
                        provider.record.navigation.record_key,
                      ],
                    }}
                  />
                </li>
              ))}
          </ul>
          {(special.length > 0 || specialRoutes.length > 0) && (
            <div
              className="record-progression__special-access"
              role="group"
              aria-label="Special access"
            >
              <div className="record-progression__witness">Special access</div>
              <ul>
                {special.map((provider) => (
                  <li key={provider.record.navigation.record_key}>
                    <CompanionOption
                      option={provider.record}
                      context={acquisitionContext}
                    />
                  </li>
                ))}
              </ul>
              <CompanionRoutes routes={specialRoutes} context={acquisitionContext} />
            </div>
          )}
        </div>
      )}
    </details>
  );
}

function CompanionRoutes({
  routes,
  context,
}: {
  routes: CompanionRouteView[];
  context: ProgressionContext;
}) {
  if (!routes.length) return null;
  return (
    <ul className="record-progression__acquisition-routes">
      {routes.map(({ steps }) => {
        const route = JSON.stringify(steps.map((step) => step.navigation.record_key));
        const routeContext = { ...context, path: [...context.path, "route", route] };
        return (
          <li key={route}>
            {steps.map((step, index) => (
              <span
                key={step.navigation.record_key}
                className="record-progression__route-step"
              >
                {index > 0 && <ChevronRight size={13} aria-hidden="true" />}
                <CompanionOption option={step} context={routeContext} />
              </span>
            ))}
          </li>
        );
      })}
    </ul>
  );
}

function CompanionOption({
  option,
  context,
}: {
  option: CompanionOptionView;
  context: ProgressionContext;
}) {
  return (
    <span className="record-progression__companion-option">
      {!!option.contexts?.length && (
        <span className="record-progression__companion-meta">
          {option.contexts.map(({ label, navigation }, index) => (
            <Fragment key={navigation?.record_key ?? label}>
              {index > 0 && ", "}
              {navigation ? (
                <ProgressionRecordLink
                  navigation={navigation}
                  context={context}
                  occurrence={JSON.stringify([option.navigation.record_key, label])}
                  secondary
                >
                  {label}
                </ProgressionRecordLink>
              ) : (
                label
              )}
            </Fragment>
          ))}
          {option.label && " · "}
          {option.label}
        </span>
      )}
      {!option.contexts?.length && option.label && (
        <span className="record-progression__companion-meta">{option.label}</span>
      )}
      <ProgressionRecordLink navigation={option.navigation} context={context}>
        {option.title}
      </ProgressionRecordLink>
      {option.level != null && option.level > 0 && (
        <span className="record-progression__companion-meta record-progression__companion-level">
          Level {option.level}
        </span>
      )}
    </span>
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

function ProgressionReference({
  context,
  label,
  linkSuffix,
  navigation,
  subjectKey,
  requirements,
  witnesses,
  condensableMatch,
  level,
  facts,
  metadata,
  details,
  direction,
}: {
  context: ProgressionContext;
  label: string;
  linkSuffix?: string;
  navigation: RecordNavigationView;
  subjectKey?: string;
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
  condensableMatch?: string;
  level?: number | null;
  facts?: readonly string[];
  metadata?: ReactNode;
  details?: ReactNode;
  direction?: "up" | "down";
}) {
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
  const branch = {
    ...context,
    ancestors: [...context.ancestors, navigation.record_key],
  };
  const alternatives =
    witnesses?.length && witnesses.every((witness) => witness.alternative);
  return (
    <div className="record-progression__branch">
      <div className="record-progression__relation">
        <ProgressionRelationshipIdentity
          title={
            context.workspace ? (
              <ProgressionSubjectLink
                subject={
                  subjectKey
                    ? { kind: "requirement", key: subjectKey }
                    : { kind: "record", record_key: navigation.record_key }
                }
                label={label + (linkSuffix ?? "")}
              >
                {label}
                {linkSuffix}
              </ProgressionSubjectLink>
            ) : (
              <>
                <ProgressionRecordLink navigation={navigation} context={context}>
                  {label}
                </ProgressionRecordLink>
                {linkSuffix}
              </>
            )
          }
          actions={
            context.workspace ? (
              <ProgressionRecordLink
                navigation={navigation}
                context={context}
                iconLabel={`Read ${label}`}
              />
            ) : (
              expanded && (
                <OpenProgressionGraph
                  branchKey={key}
                  label={label + (linkSuffix ?? "")}
                  destination={recordProgressionDestination(navigation, true)}
                  remember={context.rememberHandoff}
                  restore={context.restoreHandoff}
                />
              )
            )
          }
          level={level}
          facts={facts}
          metadata={metadata}
        >
          {visibleRequirements.length > 0 && (
            <RequirementProse
              entries={visibleRequirements}
              label={additional ? "Also requires" : "Prerequisites"}
              context={{ ...context, path: [...context.path, "details"] }}
            />
          )}
          {Boolean(alternatives) && (
            <div className="record-progression__meta">Alternative prerequisite</div>
          )}
        </ProgressionRelationshipIdentity>
        {canExpand && (
          <PaneIconButton
            label={expanded ? "Collapse " + label : "Expand " + label}
            aria-expanded={expanded}
            aria-controls={expanded ? branchId : undefined}
            onClick={() => context.setBranchExpanded(key, !expanded)}
            icon={expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
          />
        )}
      </div>
      {details}
      {expanded && (
        <div className="record-progression__branches" id={branchId}>
          {direction === "up" ? (
            <PrerequisiteBranch context={branch} selection={navigation} />
          ) : (
            <section>
              <h4>Leads to</h4>
              <ProgressionResults
                selection={navigation}
                context={withPrerequisites(branch, navigation, requirements ?? [])}
                direction="required_by"
              />
            </section>
          )}
        </div>
      )}
    </div>
  );
}

function OpenProgressionGraph({
  branchKey,
  label,
  destination,
  remember,
  restore,
}: {
  branchKey: string;
  label: string;
  destination: ReturnType<typeof recordProgressionDestination>;
  remember: ProgressionContext["rememberHandoff"];
  restore: ProgressionContext["restoreHandoff"];
}) {
  const router = useAtlasRouter();
  const focusOnReturn = useProgressionHandoffFocus(branchKey, restore);
  return (
    <InlineIconLink
      ref={focusOnReturn}
      href={destinationHref(destination)}
      label={`View ${label} in graph`}
      title="View in graph"
      icon={<GitFork aria-hidden="true" />}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        remember(branchKey);
        void navigateDestination(destination, undefined, router);
      }}
    />
  );
}

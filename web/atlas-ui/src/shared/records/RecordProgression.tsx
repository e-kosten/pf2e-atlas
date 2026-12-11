import { Button, Select } from "antd";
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
  useIsFetching,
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
  ProgressionAccessEvidenceView,
  ProgressionAccessPageView,
  ProgressionConnectionScope,
  ProgressionPoolId,
  ProgressionAccessPoolView,
  ProgressionPageView,
  ProgressionGraphPageView,
  ProgressionGraphLinkView,
  ProgressionGraphSubject,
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
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import {
  ProgressionReadLink,
  ProgressionRelationshipTitle,
} from "./ProgressionRelationship";
import { ClassAdvancement } from "./ReferenceProfiles";
import {
  ProgressionSectionJumps,
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { recordNavigationIdentity } from "./recordNavigationIdentity";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import { walkProgressionRequirements } from "./progressionRequirements";
import {
  followProgressionVisit,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
} from "./progressionVisit";
import {
  recordReadingVisit,
  useRecordExploreLocation,
  useRecordReadingVisit,
} from "./recordExploreLocation";
import {
  archetypeFeatGroupsQuery,
  familyFeatLevels,
  familyFeatPool,
  progressionLevel,
  type ProgressionRecordRoot,
  progressionResultsQuery,
  progressionAccessQuery,
  prepareProgressionList,
  progressionListQueries,
  progressionConnectionsQuery,
  progressionConnectionSections,
  versatileHeritageFeatPools,
  archetypeAdditionalDependentsQuery,
  progressionQuery,
  type HeritageFeatPool,
} from "./recordExploreQueries";

import {
  flatPrerequisites,
  requirementPhrase,
} from "./progressionRequirementPresentation";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
type ProgressionViewState = {
  mode?: ProgressionMode;
  scroll: Partial<Record<ProgressionMode, number>>;
  handoffFocus?: string;
  featLevel?: number | null;
  heritageLevels?: Record<string, number | null>;
};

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
    frame?: (viewControl: ReactNode, body: ReactNode) => ReactNode;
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

  function changeMode(next: ProgressionMode) {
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
      {!workspace?.frame && viewControl}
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
            onList={() => changeMode("list")}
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
  return workspace?.frame ? workspace.frame(viewControl, body) : body;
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
  featLevel?: number | null;
  heritageLevels?: Record<string, number | null>;
  onFeatLevel: (level: number | null) => void;
  onHeritageLevel: (trait: string, level: number | null) => void;
}) {
  const SectionHeading = context.workspace ? "h2" : "h3";
  const prerequisitesId = useId();
  const dependentsId = useId();
  const accessId = useId();
  const heritageAccessId = useId();
  const reads = progressionListQueries(
    selection.record_key,
    context.generation,
    Boolean(context.workspace),
  );
  const overview = useQuery(reads.overview);
  const family = useQuery({ ...reads.family, enabled: Boolean(context.workspace) });
  const familyValue = context.workspace ? family.data?.result.contents : undefined;
  const archetype = familyValue?.kind === "archetype" ? familyValue : undefined;
  const additionalDependents = Boolean(archetype?.offered_levels.length);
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
  const versatile =
    familyValue?.kind === "heritage" && familyValue.versatile ? familyValue : undefined;
  const heritagePools = versatileHeritageFeatPools(familyValue, ancestryPools);
  const shownDependents = additionalDependents
    ? extra.data?.pages[0]?.page
    : dependents;
  const showDependents =
    Boolean(shownDependents?.entries.length) ||
    (additionalDependents && !shownDependents);
  const hasRoutes = routes.entries.length > 0 || routes.next_offset != null;
  const hasAccess = access.entries.length > 0;

  const available = (hasRoutes || hasAccess) && (
    <section>
      <SectionHeading id={accessId} tabIndex={context.workspace ? -1 : undefined}>
        Available through
      </SectionHeading>
      {hasRoutes && (
        <AccessResults selection={selection} context={root} initialPage={routes} />
      )}
      {hasAccess && (
        <ProgressionResults
          selection={selection}
          context={root}
          direction="ancestry_routes"
          initialPage={access}
        />
      )}
    </section>
  );
  const standalonePools = context.workspace
    ? accessPools.filter(
        ({ kind }) =>
          !(
            familyValue?.kind === "class" &&
            (kind === "class_feats" || kind === "class_features")
          ) && !(archetype && kind === "archetype_feats"),
      )
    : [];
  const entryPools = standalonePools.filter(
    ({ kind }) =>
      kind === "class_archetype_entries" || kind === "class_archetype_dedication",
  );
  const showAccessPool = (pool: ProgressionAccessPoolView) => (
    <section key={pool.kind}>
      <SectionHeading>
        {archetype && pool.kind === "fixed_grants"
          ? "Granted by the dedication"
          : pool.label}
      </SectionHeading>
      {pool.notes.map((note) => (
        <p key={note}>{note}</p>
      ))}
      <AccessResults
        selection={selection}
        context={root}
        pool={{ kind: "access", access_pool: pool.kind }}
      />
    </section>
  );

  const supportingSections = (
    <>
      {context.workspace && (
        <ProgressionSectionJumps
          label="Jump to progression section"
          sections={[
            ...heritagePools.map(({ trait_key, label }) => ({
              id: `${heritageAccessId}-${trait_key}`,
              label: `${label} feats`,
            })),
            ...(prerequisites.length
              ? [{ id: prerequisitesId, label: "Prerequisites" }]
              : []),
            ...(showDependents ? [{ id: dependentsId, label: "Required by" }] : []),
            ...(hasRoutes || hasAccess
              ? [{ id: accessId, label: "Available through" }]
              : []),
          ]}
        />
      )}
      {prerequisites.length > 0 && (
        <section>
          <SectionHeading
            id={prerequisitesId}
            tabIndex={context.workspace ? -1 : undefined}
          >
            Prerequisites
          </SectionHeading>
          <RequirementList entries={prerequisites} context={root} />
        </section>
      )}
      {archetype && (
        <>
          {available}
          {entryPools.map(showAccessPool)}
          <ArchetypeFeatSection
            key={`${root.generation}:${selection.record_key}`}
            offeredLevels={archetype.offered_levels}
            selection={selection}
            context={root}
            level={featLevel}
            onLevelChange={onFeatLevel}
          />
        </>
      )}
      {showDependents && (
        <section>
          <SectionHeading
            id={dependentsId}
            tabIndex={context.workspace ? -1 : undefined}
          >
            Required by
          </SectionHeading>
          <ProgressionResults
            selection={selection}
            context={withPrerequisites(root, selection, prerequisites)}
            direction="required_by"
            excludeArchetypeOffers={additionalDependents}
            initialPage={shownDependents}
          />
        </section>
      )}
      {ancestryPools.length > 0 &&
        (versatile ? (
          heritagePools.map(({ label, trait_key, source, feat_levels }) => (
            <FeatLevelSection
              key={trait_key}
              title={`${label} feats`}
              pickerLabel={`${label} feat level`}
              headingId={`${heritageAccessId}-${trait_key}`}
              family={{ kind: "heritage_pool", trait_key, feat_levels }}
              selection={selection}
              context={root}
              level={heritageLevels?.[trait_key]}
              onLevelChange={(level) => onHeritageLevel(trait_key, level)}
              source={
                <ProgressionRecordLink
                  navigation={source.navigation}
                  context={root}
                  occurrence={JSON.stringify(["heritage access", source.location])}
                  secondary
                >
                  {source.role}
                </ProgressionRecordLink>
              }
            />
          ))
        ) : (
          <section>
            <SectionHeading>Ancestry feat access</SectionHeading>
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
          </section>
        ))}
      {context.workspace
        ? standalonePools
            .filter((pool) => !archetype || !entryPools.includes(pool))
            .map(showAccessPool)
        : accessPools.length > 0 && (
            <ul className="record-progression__pools">
              {accessPools.map((pool) => (
                <li key={pool.kind}>
                  <AccessPool pool={pool} selection={selection} context={root} />
                </li>
              ))}
            </ul>
          )}
      {!archetype && available}
      {context.workspace
        ? progressionConnectionSections(familyValue).map(
            ({ direction, scope, heading }) => (
              <RecordConnections
                key={heading}
                direction={direction}
                scope={scope}
                heading={heading}
                selection={selection}
                context={root}
              />
            ),
          )
        : (["incoming", "outgoing"] as const).map((direction) => (
            <RecordConnections
              key={direction}
              first={direction === "incoming" ? incoming : outgoing}
              direction={direction}
              selection={selection}
              context={root}
              hasGrantPool={accessPools.some(
                ({ kind }) => kind === "fixed_grants" || kind === "class_features",
              )}
            />
          ))}
    </>
  );

  return (
    <div className="record-progression">
      {familyValue?.kind === "class" && (
        <ClassProgression
          value={familyValue}
          selection={selection}
          context={root}
          level={featLevel}
          onLevelChange={onFeatLevel}
        />
      )}
      {familyValue?.kind === "heritage" && (
        <HeritageProgression value={familyValue} selection={selection} context={root} />
      )}
      {familyValue?.kind === "ancestry" ? (
        <AncestryProgression
          value={familyValue}
          selection={selection}
          context={root}
          level={featLevel}
          onLevelChange={onFeatLevel}
        >
          {supportingSections}
        </AncestryProgression>
      ) : (
        supportingSections
      )}
    </div>
  );
}

function featLevelLabel(level: number | null) {
  return level === null ? "Level not listed" : `Level ${level}`;
}

function ClassProgression({
  value,
  selection,
  context,
  level,
  onLevelChange,
}: {
  value: Extract<ProgressionFamilyView, { kind: "class" }>;
  selection: RecordNavigationView;
  context: ProgressionContext;
  level?: number | null;
  onLevelChange: (level: number | null) => void;
}) {
  const featsId = useId();
  const featsHeading = useRef<HTMLHeadingElement>(null);
  const explorable = new Set(value.explorable_features);
  return (
    <div
      className="record-progression__family-layout"
      data-paired={value.feat_levels.length > 0}
    >
      <div className="record-progression__class-advancement">
        {value.feat_levels.length > 0 && (
          <Button
            className="record-progression__jump-to-feats"
            type="link"
            onClick={() => {
              featsHeading.current?.scrollIntoView({ block: "start" });
              featsHeading.current?.focus({ preventScroll: true });
            }}
          >
            Class feats
          </Button>
        )}
        <ClassAdvancement
          headingLevel="h2"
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
      </div>
      <FeatLevelSection
        title="Class feats"
        pickerLabel="Class feat level"
        family={value}
        selection={selection}
        context={context}
        level={level}
        onLevelChange={onLevelChange}
        headingId={featsId}
        headingRef={featsHeading}
      />
    </div>
  );
}

function ArchetypeFeatSection({
  offeredLevels,
  selection,
  context,
  level,
  onLevelChange,
}: {
  offeredLevels: number[];
  selection: RecordNavigationView;
  context: ProgressionContext;
  level?: number | null;
  onLevelChange: (level: number | null) => void;
}) {
  const heading = useId();
  const client = useQueryClient();
  const current = level != null && offeredLevels.includes(level) ? level : null;
  const query = useQuery({
    ...archetypeFeatGroupsQuery(
      client,
      selection.record_key,
      context.generation,
      offeredLevels,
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
  const loading = useDelayedLoading(query.isFetching);
  if (!offeredLevels.length) return null;

  return (
    <section className="record-progression__compact-rows" aria-labelledby={heading}>
      <div className="record-progression__feat-heading">
        <h2 id={heading}>Archetype feats</h2>
        <Select<number | "any">
          aria-label="Offered feat level"
          className="record-progression__feat-level"
          loading={loading}
          listHeight={396}
          virtual={false}
          value={current ?? "any"}
          options={[
            { value: "any" as const, label: "Any level" },
            ...offeredLevels.map((item) => ({
              value: item,
              label: featLevelLabel(item),
            })),
          ]}
          onChange={(next) => onLevelChange(next === "any" ? null : next)}
        />
        {loading && (
          <span className="sr-only" role="status">
            Loading archetype feats…
          </span>
        )}
      </div>
      {query.error && (
        <ProgressionError
          error={query.error}
          retry={() => void query.refetch()}
          onReload={context.onReload}
          reloadLabel={context.reloadLabel}
        />
      )}
      {visible?.groups.map(({ pool, first }) => (
        <div className="record-progression__archetype-level" key={pool.level}>
          {visible.allLevels && <h3>{featLevelLabel(pool.level)}</h3>}
          <AccessResults
            selection={selection}
            context={{ ...context, companionAcquisition: first.companionAcquisition }}
            pool={pool}
            initialPage={first.page}
            showOfferSource={!visible.allLevels}
          />
        </div>
      ))}
    </section>
  );
}

function FeatLevelSection({
  title,
  pickerLabel,
  family,
  selection,
  context,
  level,
  onLevelChange,
  headingId,
  headingRef,
  className,
  source,
}: {
  title: string;
  pickerLabel: string;
  family: ProgressionFamilyView | HeritageFeatPool;
  selection: RecordNavigationView;
  context: ProgressionContext;
  level?: number | null;
  onLevelChange: (level: number | null) => void;
  headingId?: string;
  headingRef?: React.RefObject<HTMLHeadingElement | null>;
  className?: string;
  source?: ReactNode;
}) {
  const localHeading = useRef<HTMLHeadingElement>(null);
  const featsHeading = headingRef ?? localHeading;
  const revealChangedLevel = useRef(false);
  const revealLevel = useCallback(() => {
    if (!revealChangedLevel.current) return;
    revealChangedLevel.current = false;
    requestAnimationFrame(() => {
      const heading = featsHeading.current;
      const section = heading?.closest("section");
      const first = section?.querySelector(".record-progression__relations > li");
      if (!heading?.isConnected || !section || !first) return;
      const scroller = progressionScroller(section);
      const bounds = scroller?.getBoundingClientRect();
      if (
        bounds &&
        heading.getBoundingClientRect().top >= bounds.top &&
        first.getBoundingClientRect().bottom <= bounds.bottom
      )
        return;
      heading.scrollIntoView({ block: "start" });
    });
  }, [featsHeading]);
  const fallbackId = useId();
  const featsId = headingId ?? fallbackId;
  const levelPool = useMemo(() => familyFeatPool(family, level), [family, level]);
  const activeLevel = progressionLevel(levelPool);
  const isLoadingLevel =
    useIsFetching({
      queryKey: progressionAccessQuery(
        selection.record_key,
        context.generation,
        levelPool,
      ).queryKey,
      exact: true,
    }) > 0;
  const showLevelLoading = useDelayedLoading(isLoadingLevel, levelPool);
  if (!levelPool || activeLevel === undefined) return null;
  return (
    <section
      className={["record-progression__compact-rows", className]
        .filter(Boolean)
        .join(" ")}
      aria-labelledby={featsId}
    >
      <div className="record-progression__feat-heading">
        <h2 id={featsId} tabIndex={-1} ref={featsHeading}>
          {title}
        </h2>
        <Select
          aria-label={pickerLabel}
          className="record-progression__feat-level"
          loading={showLevelLoading}
          listHeight={396}
          virtual={false}
          value={activeLevel === null ? "unlisted" : String(activeLevel)}
          options={familyFeatLevels(family).map((item) => ({
            value: item === null ? "unlisted" : String(item),
            label: featLevelLabel(item),
          }))}
          onChange={(next: string) => {
            revealChangedLevel.current = true;
            onLevelChange(next === "unlisted" ? null : Number(next));
          }}
        />
        {showLevelLoading && (
          <span className="sr-only" role="status">
            Loading {featLevelLabel(activeLevel).toLowerCase()}…
          </span>
        )}
      </div>
      {source && (
        <div className="record-progression__sources record-progression__ancestry-source">
          {source}
        </div>
      )}
      <AccessResults
        key={`${context.generation}:${selection.record_key}`}
        selection={selection}
        context={context}
        pool={levelPool}
        onLevelReady={revealLevel}
      />
    </section>
  );
}

function AncestryProgression({
  value,
  selection,
  context,
  level,
  onLevelChange,
  children,
}: {
  value: Extract<ProgressionFamilyView, { kind: "ancestry" }>;
  selection: RecordNavigationView;
  context: ProgressionContext;
  level?: number | null;
  onLevelChange: (level: number | null) => void;
  children: ReactNode;
}) {
  const choicesId = useId();
  const featsId = useId();
  const paired = value.choices.length > 0 && value.feat_levels.length > 0;
  return (
    <div
      className="record-progression__family-layout record-progression__ancestry-layout"
      data-paired={paired}
    >
      {value.choices.length > 0 && (
        <section
          className="record-progression__compact-rows"
          aria-labelledby={choicesId}
        >
          <div className="record-progression__feat-heading">
            <h2 id={choicesId} tabIndex={-1}>
              Heritage choices
            </h2>
            {paired && (
              <Button
                className="record-progression__jump-to-feats"
                type="link"
                onClick={() => {
                  const heading = document.getElementById(featsId);
                  heading?.scrollIntoView({ block: "start" });
                  heading?.focus({ preventScroll: true });
                }}
              >
                Jump to feats
              </Button>
            )}
          </div>
          <ul className="record-progression__relations">
            {value.choices.map((node) => (
              <li key={JSON.stringify(node.subject)}>
                {node.navigation ? (
                  <ProgressionReference
                    navigation={node.navigation}
                    label={node.label}
                    context={context}
                  />
                ) : (
                  <div className="record-progression__relation">
                    <ProgressionSubjectLink subject={node.subject} label={node.label}>
                      {node.label}
                    </ProgressionSubjectLink>
                  </div>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
      <FeatLevelSection
        title="Ancestry feats"
        pickerLabel="Ancestry feat level"
        family={value}
        selection={selection}
        context={context}
        level={level}
        onLevelChange={onLevelChange}
        headingId={featsId}
        className="record-progression__ancestry-feats"
      />
      <div className="record-progression__ancestry-support">{children}</div>
    </div>
  );
}

function HeritageProgression({
  value,
  selection,
  context,
}: {
  value: Extract<ProgressionFamilyView, { kind: "heritage" }>;
  selection: RecordNavigationView;
  context: ProgressionContext;
}) {
  if (!value.parent) return value.versatile ? <p>Versatile heritage</p> : null;
  return (
    <section>
      <h2>Heritage of</h2>
      <span className="record-progression__feature-link">
        <ProgressionSubjectLink
          subject={value.parent.subject}
          label={value.parent.label}
        >
          {value.parent.label}
        </ProgressionSubjectLink>
        <ProgressionRecordLink
          navigation={selection}
          context={context}
          iconLabel="Read heritage source"
        />
      </span>
    </section>
  );
}

function groupSkillTraining(
  links: ProgressionGraphLinkView[],
  selection: RecordNavigationView,
) {
  const owner = recordNavigationIdentity(selection.record_key, selection);
  const groups = new Map<
    string,
    {
      rank: string;
      source?: RecordNavigationView;
      skills: Map<
        string,
        { subject: ProgressionGraphSubject; name: string; label: string }
      >;
    }
  >();
  const remaining = links.filter(({ neighbor, route, skill_training: training }) => {
    if (
      !training ||
      route.level != null ||
      route.feat_level != null ||
      route.selector_level != null ||
      route.notes?.length ||
      route.additional_evidence?.length
    )
      return true;
    const evidence = route.evidence;
    const evidenceKey =
      evidence && recordNavigationIdentity(evidence.record_key, evidence);
    const source = evidence && evidenceKey !== owner ? evidence : undefined;
    const key = JSON.stringify([training.rank_label, source ? evidenceKey : null]);
    const group = groups.get(key) ?? {
      rank: training.rank_label,
      source,
      skills: new Map(),
    };
    group.skills.set(JSON.stringify(neighbor.subject), {
      subject: neighbor.subject,
      name: training.skill_name,
      label: neighbor.label,
    });
    groups.set(key, group);
    return false;
  });
  return { groups, remaining };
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
  const headingId = useId();
  const key = selection.record_key;
  const client = useQueryClient();
  const options = progressionConnectionsQuery(
    client,
    key,
    context.generation,
    direction,
    scope,
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: first ? { pages: [first], pageParams: [0] } : undefined,
  });
  const links =
    query.data?.pages.flatMap((page) => {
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
      return [...page.links, ...supplemental];
    }) ?? [];
  const compactConnections = Boolean(context.workspace);
  const skillTraining =
    compactConnections && scope === "skill_grants"
      ? groupSkillTraining(links, selection)
      : undefined;
  const rows = skillTraining?.remaining ?? links;
  const SectionHeading = compactConnections ? "h2" : "h3";
  if (query.isPending)
    return context.workspace ? null : <LoadingStatus label="Loading connections…" />;
  if (!links.length && !query.hasNextPage && !query.error) return null;
  return (
    <section
      aria-labelledby={heading ? headingId : undefined}
      data-progression-pages={JSON.stringify(options.queryKey)}
      className={compactConnections ? "record-progression__compact-rows" : undefined}
    >
      <SectionHeading id={heading ? headingId : undefined}>
        {heading ??
          (direction === "incoming" ? "Incoming connections" : "Outgoing connections")}
      </SectionHeading>
      {Array.from(skillTraining?.groups ?? [], ([key, group]) => (
        <div className="record-progression__skill-training" key={key}>
          <h3>{group.rank}</h3>
          <ul aria-label={`${group.rank} skills`}>
            {Array.from(group.skills, ([skillKey, skill]) => (
              <li key={skillKey}>
                <ProgressionSubjectLink
                  subject={skill.subject}
                  label={skill.label}
                  accessibleLabel={skill.label}
                >
                  {skill.name}
                </ProgressionSubjectLink>
              </li>
            ))}
          </ul>
          {group.source && (
            <ProgressionRecordLink
              navigation={group.source}
              context={context}
              occurrence={key}
              secondary
            >
              Training source
            </ProgressionRecordLink>
          )}
        </div>
      ))}
      {rows.length > 0 && (
        <ul className="record-progression__relations">
          {rows.map(({ neighbor, route }) => {
            const rowKey = `${JSON.stringify(neighbor.subject)}:${route.id}`;
            const qualifiers = [
              route.level != null && `Level ${route.level}`,
              route.feat_level != null && `Printed level ${route.feat_level}`,
              route.selector_level != null && `Selector level ${route.selector_level}`,
              ...(route.notes ?? []),
            ].filter(Boolean);
            if (compactConnections) {
              const rowContext = {
                ...context,
                path: [...context.path, direction, rowKey],
              };
              const read = neighbor.navigation;
              const source = route.evidence;
              const readKey = read && recordNavigationIdentity(read.record_key, read);
              const sourceKey =
                source && recordNavigationIdentity(source.record_key, source);
              const hasSource = Boolean(
                source && (sourceKey !== readKey || route.evidence_location),
              );
              const otherSources = route.additional_evidence ?? [];
              const discloseSources =
                scope === "native_ancestry" &&
                Number(hasSource) + otherSources.length > 1;
              const metadata = [
                route.label !== heading &&
                route.kind !== "declared_grant" &&
                scope !== "skill_grants"
                  ? route.label
                  : undefined,
                ...qualifiers,
              ].filter(Boolean);
              return (
                <li key={rowKey} className="record-progression__relation">
                  <div className="record-progression__identity">
                    <ProgressionRelationshipTitle
                      actions={
                        <>
                          {read && (
                            <ProgressionRecordLink
                              navigation={read}
                              context={rowContext}
                              iconLabel={`Read ${neighbor.label}`}
                            />
                          )}
                          {source && hasSource && !discloseSources && (
                            <ProgressionRecordLink
                              navigation={source}
                              context={rowContext}
                              occurrence={JSON.stringify([
                                "source",
                                route.evidence_location,
                              ])}
                              evidence
                              iconLabel={`Read source for ${neighbor.label}`}
                            />
                          )}
                          {!discloseSources &&
                            otherSources.map((witness) => (
                              <ProgressionRecordLink
                                key={JSON.stringify(witness)}
                                navigation={{ ...witness, field: null }}
                                context={rowContext}
                                occurrence={JSON.stringify(["feat-trait", witness])}
                                evidence
                                iconLabel={`Read feat trait source for ${neighbor.label}`}
                              />
                            ))}
                        </>
                      }
                    >
                      <ProgressionSubjectLink
                        subject={neighbor.subject}
                        label={neighbor.label}
                      >
                        {neighbor.label}
                      </ProgressionSubjectLink>
                    </ProgressionRelationshipTitle>
                    {metadata.length > 0 && (
                      <div className="record-progression__meta">
                        {metadata.join(" · ")}
                      </div>
                    )}
                    {discloseSources && (
                      <details className="record-progression__row-sources">
                        <summary>Sources</summary>
                        <ul>
                          {source && hasSource && (
                            <li>
                              <ProgressionRecordLink
                                navigation={source}
                                context={rowContext}
                                occurrence={JSON.stringify([
                                  "source",
                                  route.evidence_location,
                                ])}
                                secondary
                              >
                                Ancestry access source
                              </ProgressionRecordLink>
                            </li>
                          )}
                          {otherSources.map((witness) => (
                            <li key={JSON.stringify(witness)}>
                              <ProgressionRecordLink
                                navigation={{ ...witness, field: null }}
                                context={rowContext}
                                occurrence={JSON.stringify(["feat-trait", witness])}
                                secondary
                              >
                                Feat trait source
                              </ProgressionRecordLink>
                            </li>
                          ))}
                        </ul>
                      </details>
                    )}
                  </div>
                </li>
              );
            }
            return (
              <li key={rowKey}>
                {neighbor.navigation ? (
                  <ProgressionReference
                    context={context}
                    navigation={neighbor.navigation}
                    label={neighbor.label}
                  />
                ) : (
                  neighbor.label
                )}
                <div className="record-progression__meta">
                  {[route.label !== heading ? route.label : undefined, ...qualifiers]
                    .filter(Boolean)
                    .join(" · ")}
                </div>
                {(route.evidence || route.additional_evidence?.length) && (
                  <div className="record-progression__sources">
                    {route.evidence && (
                      <ConnectionEvidence
                        navigation={route.evidence}
                        context={context}
                        occurrence={JSON.stringify([
                          "evidence",
                          direction,
                          neighbor.subject,
                          route.id,
                        ])}
                      >
                        Source
                      </ConnectionEvidence>
                    )}
                    {route.additional_evidence?.map((evidence) => (
                      <ConnectionEvidence
                        key={JSON.stringify(evidence)}
                        navigation={{ ...evidence, field: null }}
                        context={context}
                        occurrence={JSON.stringify([
                          "witness",
                          direction,
                          neighbor.subject,
                          route.id,
                          evidence,
                        ])}
                      >
                        Feat trait
                      </ConnectionEvidence>
                    ))}
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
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
      {query.hasNextPage && (
        <Button
          onClick={() => void query.fetchNextPage()}
          size="small"
          loading={query.isFetchingNextPage}
        >
          {scope
            ? `More ${heading?.toLowerCase() ?? "connections"}`
            : "More connections"}
        </Button>
      )}
    </section>
  );
}

function ConnectionEvidence({
  navigation,
  context,
  occurrence,
  children,
}: {
  navigation: RecordNavigationView;
  context: ProgressionContext;
  occurrence: string;
  children: ReactNode;
}) {
  return context.workspace ? (
    <ProgressionRecordLink
      navigation={navigation}
      context={context}
      occurrence={occurrence}
      secondary
    >
      {children}
    </ProgressionRecordLink>
  ) : (
    <AtlasLink
      {...recordDestination({
        recordKey: navigation.record_key,
        selection: navigation,
      })}
    >
      {children}
    </AtlasLink>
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
          {pool.notes.map((note) => (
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

const ancestryBindingRole = "Ancestry trait binding";

function withoutOwnDedication(
  tree: ProgressionRequirementView[],
  witnesses: ProgressionWitness[],
  recordKey: string,
): ProgressionRequirementView[] {
  const satisfied = new Set(
    witnesses
      .filter((witness) => !witness.alternative && !witness.retain_requirement)
      .map((witness) => witness.path),
  );
  if (!satisfied.size) return tree;

  // The archetype context satisfies its own plain prerequisite. Keep
  // alternatives and qualified requirements intact.
  function omit(nodes: ProgressionRequirementView[]): ProgressionRequirementView[] {
    const result = nodes.flatMap((node): ProgressionRequirementView[] => {
      if (node.kind === "all_of") {
        const children = omit(node.children);
        if (children === node.children) return [node];
        return children.length > 1 ? [{ ...node, children }] : children;
      }
      if (
        node.kind === "record" &&
        node.navigation?.record_key === recordKey &&
        satisfied.has(node.path)
      ) {
        return [];
      }
      return [node];
    });
    return result.length === nodes.length &&
      result.every((node, index) => node === nodes[index])
      ? nodes
      : result;
  }
  return omit(tree);
}

function AccessResults({
  selection,
  context,
  pool,
  initialPage,
  onLevelReady,
  showOfferSource = true,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionPoolId;
  initialPage?: ProgressionAccessPageView;
  onLevelReady?: () => void;
  showOfferSource?: boolean;
}) {
  const { generation } = context;
  const direction = pool ? "access_pool" : "access_providers";
  const level = progressionLevel(pool);
  const isLevelPool = level !== undefined;
  const isAncestryFeatPool =
    pool?.kind === "native_ancestry_feat_level" || pool?.kind === "heritage_feat_level";
  const options = progressionAccessQuery(selection.record_key, generation, pool);
  const query = useInfiniteQuery({
    ...options,
    placeholderData: isLevelPool ? keepPreviousData : undefined,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
              companionAcquisition: [...context.companionAcquisition],
              featLevel: level,
            },
          ],
          pageParams: [0],
        }
      : undefined,
    staleTime: Infinity,
    retry: false,
  });
  const settledLevel =
    isLevelPool && query.isSuccess && !query.isPlaceholderData
      ? query.data.pages
      : undefined;
  const [lastLevel, setLastLevel] = useState(settledLevel);
  if (settledLevel && settledLevel !== lastLevel) setLastLevel(settledLevel);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : (query.data?.pages ?? (isLevelPool && query.error ? lastLevel : undefined));
  const hasEntries = pages?.some(({ page }) => page.entries.length > 0) ?? false;
  useLayoutEffect(() => {
    if (hasEntries && !query.error && !query.isPlaceholderData && !query.isFetching)
      onLevelReady?.();
  }, [
    hasEntries,
    level,
    onLevelReady,
    query.error,
    query.isFetching,
    query.isPlaceholderData,
  ]);
  const archetypeLevel = pool?.kind === "archetype_feat_level";
  const fixedGrant =
    context.workspace && pool?.kind === "access" && pool.access_pool === "fixed_grants";
  const alignArchetypeActions =
    archetypeLevel &&
    (pages ?? []).reduce((count, { page }) => count + page.entries.length, 0) > 1;
  const offerSources = new Map<string, ProgressionAccessEvidenceView>();
  if (archetypeLevel) {
    for (const { page } of pages ?? []) {
      for (const entry of page.entries) {
        for (const source of entry.evidence ?? []) {
          if (source.role === "Archetype feat" || source.role === "Skill feat") {
            const navigation = { ...source.navigation, passage: null };
            const destination = recordNavigationIdentity(
              navigation.record_key,
              navigation,
            );
            offerSources.set(destination, { ...source, navigation });
          }
        }
      }
    }
  }
  const sharedOfferSource =
    offerSources.size === 1 ? offerSources.values().next().value : undefined;
  const ancestrySources = new Map<string, ProgressionAccessEvidenceView>();
  if (isAncestryFeatPool) {
    for (const { page } of pages ?? []) {
      for (const entry of page.entries) {
        for (const source of entry.evidence ?? []) {
          if (source.role === ancestryBindingRole) {
            ancestrySources.set(
              JSON.stringify([source.location, source.occurrence]),
              source,
            );
          }
        }
      }
    }
  }
  return (
    <>
      {showOfferSource && sharedOfferSource && (
        <div className="record-progression__sources record-progression__ancestry-source">
          <ProgressionRecordLink
            navigation={sharedOfferSource.navigation}
            context={context}
            occurrence="archetype-offer-source"
            secondary
          >
            Feat sources
          </ProgressionRecordLink>
        </div>
      )}
      {ancestrySources.size > 0 && (
        <div className="record-progression__sources record-progression__ancestry-source">
          {[...ancestrySources].map(([key, source]) => (
            <ProgressionRecordLink
              key={key}
              navigation={source.navigation}
              context={context}
              occurrence={`ancestry-feat-source:${key}`}
              secondary
            >
              Ancestry feat source
            </ProgressionRecordLink>
          ))}
        </div>
      )}
      {hasEntries && (
        <ul
          className="record-progression__relations"
          data-progression-pages={
            query.isPlaceholderData ? undefined : JSON.stringify(options.queryKey)
          }
          aria-label={
            isLevelPool ? featLevelLabel(pages?.[0]?.featLevel ?? null) : undefined
          }
        >
          {pages?.flatMap(({ page, companionAcquisition }) =>
            page.entries.map((entry) => {
              const requirements =
                entry.requirements.kind === "included" ? entry.requirements : undefined;
              const visibleRequirements =
                archetypeLevel && requirements
                  ? withoutOwnDedication(
                      requirements.tree,
                      requirements.witnesses,
                      selection.record_key,
                    )
                  : requirements?.tree;
              const evidence = isAncestryFeatPool
                ? entry.evidence?.filter(
                    (source) =>
                      source.role !== ancestryBindingRole &&
                      (source.role !== "Feat trait" ||
                        recordNavigationIdentity(
                          source.navigation.record_key,
                          source.navigation,
                        ) !==
                          recordNavigationIdentity(
                            entry.navigation.record_key,
                            entry.navigation,
                          )),
                  )
                : entry.evidence;
              const rowSources = archetypeLevel
                ? evidence?.filter(
                    (source) =>
                      source.role === "Archetype feat" || source.role === "Skill feat",
                  )
                : undefined;
              const inlineEvidence = evidence?.filter(
                (source) => !rowSources?.includes(source),
              );
              return (
                <li key={entry.id} className="record-progression__access">
                  <ProgressionReference
                    alignActions={alignArchetypeActions}
                    context={{
                      ...context,
                      companionAcquisition,
                      path: [...context.path, direction, entry.id],
                    }}
                    label={entry.title}
                    navigation={entry.navigation}
                    level={isLevelPool || fixedGrant ? undefined : entry.level}
                    requirements={visibleRequirements}
                    witnesses={requirements?.witnesses}
                    condensableMatch={
                      archetypeLevel ? undefined : requirements?.condensable_match
                    }
                    metadata={
                      archetypeLevel && entry.feat_level != null
                        ? `Level ${entry.feat_level} feat`
                        : isLevelPool
                          ? undefined
                          : fixedGrant
                            ? entry.level == null
                              ? undefined
                              : `Level ${entry.level}`
                            : entry.slot
                    }

                    actions={rowSources?.map((source) => (
                      <ProgressionRecordLink
                        key={JSON.stringify([
                          source.location,
                          source.occurrence,
                          source.role,
                        ])}
                        navigation={source.navigation}
                        context={{
                          ...context,
                          path: [...context.path, direction, entry.id],
                        }}
                        occurrence={JSON.stringify([
                          source.location,
                          source.occurrence,
                          source.role,
                        ])}
                        evidence
                        iconLabel={`Read ${source.role.toLowerCase()} source for ${entry.title}`}
                      />
                    ))}
                    details={
                      <>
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
                        {!!inlineEvidence?.length && (
                          <ul className="record-progression__access-evidence">
                            {inlineEvidence.map((evidence, index) => (
                              <li
                                key={JSON.stringify([
                                  evidence.location,
                                  evidence.occurrence,
                                  index,
                                ])}
                              >
                                <ProgressionRecordLink
                                  navigation={evidence.navigation}
                                  context={context}
                                  occurrence={JSON.stringify([
                                    entry.id,
                                    evidence.location,
                                    evidence.occurrence,
                                    index,
                                  ])}
                                  secondary
                                >
                                  {evidence.role === "Archetype feat"
                                    ? "Offer source"
                                    : evidence.role === "Skill feat"
                                      ? "Skill feat source"
                                      : evidence.role}
                                </ProgressionRecordLink>
                              </li>
                            ))}
                          </ul>
                        )}
                        {((!archetypeLevel && entry.feat_level != null) ||
                          entry.selector_level != null ||
                          entry.context.length > 0 ||
                          entry.notes.length > 0) && (
                          <ul className="record-progression__access-details">
                            {!archetypeLevel && entry.feat_level != null && (
                              <li className="record-progression__access-level">
                                Feat level {entry.feat_level}
                              </li>
                            )}
                            {entry.selector_level != null && (
                              <li className="record-progression__access-level">
                                Selector level {entry.selector_level}
                              </li>
                            )}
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
            }),
          )}
        </ul>
      )}
      {pool && pages && !hasEntries && <p>No linked options in this pool.</p>}
      {query.isPending && !isLevelPool && (
        <LoadingStatus label="Loading progression…" />
      )}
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
      {!!pages && query.hasNextPage && !query.isPlaceholderData && !query.error && (
        <Button
          className="record-progression__more"
          size="small"
          onClick={() => void query.fetchNextPage()}
          loading={query.isFetchingNextPage}
        >
          {isLevelPool ? "More feats at this level" : "Show more"}
        </Button>
      )}
    </>
  );
}

function ProgressionResults({
  selection,
  context,
  direction,
  traitKey,
  excludeArchetypeOffers,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  initialPage?: ProgressionPageView;
  excludeArchetypeOffers?: boolean;
} & (
  | { direction: "required_by" | "ancestry_routes"; traitKey?: never }
  | { direction: "pool"; traitKey: string }
)) {
  const { generation } = context;
  const read =
    direction === "pool"
      ? ({ kind: "pool", pool: { kind: "ancestry", trait_key: traitKey } } as const)
      : direction === "required_by" && excludeArchetypeOffers
        ? ({ kind: "required_by", exclude_archetype_offers: true } as const)
        : { kind: direction };
  const options = progressionResultsQuery(selection.record_key, generation, read);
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
                  requirements={entry.requirements}
                  witnesses={entry.witnesses}
                  condensableMatch={entry.condensable_match}
                  level={entry.level}
                  direction={
                    direction === "required_by" && entry.has_prerequisite_dependents
                      ? "down"
                      : undefined
                  }
                />
                {page.ancestry_evidence
                  ?.filter(({ provider }) => provider === entry.navigation.record_key)
                  .map(({ source, pool, trait_key, location }) => (
                    <ConnectionEvidence
                      key={JSON.stringify([trait_key, location])}
                      navigation={source}
                      occurrence={JSON.stringify([
                        entry.navigation.record_key,
                        trait_key,
                        location,
                      ])}
                      context={context}
                    >
                      {pool} feat pool
                    </ConnectionEvidence>
                  ))}
              </li>
            )),
          )}
        </ul>
      )}
      {direction === "pool" && pages && entries.length === 0 && (
        <p>No linked feats in this pool.</p>
      )}
      {query.isPending && <LoadingStatus label="Loading progression…" />}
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
      {!!pages && query.hasNextPage && !query.error && (
        <Button
          className="record-progression__more"
          size="small"
          onClick={() => void query.fetchNextPage()}
          loading={query.isFetchingNextPage}
        >
          Show more
        </Button>
      )}
    </>
  );
}

function prerequisiteKey({
  kind,
  label,
  navigation,
  companion,
}: ProgressionRequirementView) {
  if (companion) return `companion:${companion}`;
  if (kind === "casting" || kind === "condition")
    return JSON.stringify([kind, navigation?.record_key, label]);
  if (navigation) return `record:${navigation.record_key}`;
  if (kind === "proficiency" || kind === "attribute_minimum") return `${kind}:${label}`;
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
  evidence,
}: {
  navigation: RecordNavigationView;
  context: ProgressionContext;
  occurrence?: string;
  children?: ReactNode;
  secondary?: boolean;
  iconLabel?: string;
  evidence?: boolean;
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
        evidence={evidence}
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
  alignActions = false,
  label,
  linkSuffix,
  navigation,
  subjectKey,
  requirements,
  witnesses,
  condensableMatch,
  level,
  metadata,
  details,
  direction,
  actions,
}: {
  context: ProgressionContext;
  alignActions?: boolean;
  label: string;
  linkSuffix?: string;
  navigation: RecordNavigationView;
  subjectKey?: string;
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
  condensableMatch?: string;
  level?: number | null;
  metadata?: ReactNode;
  details?: ReactNode;
  direction?: "up" | "down";
  actions?: ReactNode;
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
        <div className="record-progression__identity">
          {context.workspace ? (
            <ProgressionRelationshipTitle
              alignActions={alignActions}
              actions={
                <>
                  <ProgressionRecordLink
                    navigation={navigation}
                    context={context}
                    secondary
                    iconLabel={`Read ${label}`}
                  >
                    Read record
                  </ProgressionRecordLink>
                  {actions}
                </>
              }
            >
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
              {alignActions && metadata && (
                <span className="record-progression__meta">{metadata}</span>
              )}
            </ProgressionRelationshipTitle>
          ) : (
            <ProgressionRelationshipTitle
              actions={
                expanded && (
                  <OpenProgressionGraph
                    branchKey={key}
                    label={label + (linkSuffix ?? "")}
                    destination={recordProgressionDestination(navigation, true)}
                    remember={context.rememberHandoff}
                    restore={context.restoreHandoff}
                  />
                )
              }
            >
              <ProgressionRecordLink navigation={navigation} context={context}>
                {label}
              </ProgressionRecordLink>
              {linkSuffix}
            </ProgressionRelationshipTitle>
          )}
          {!alignActions && metadata && (
            <div className="record-progression__meta">{metadata}</div>
          )}
          {visibleRequirements.length > 0 && (
            <RequirementProse
              entries={visibleRequirements}
              label={
                alignActions
                  ? "Requires"
                  : additional
                    ? "Also requires"
                    : "Prerequisites"
              }
              context={{ ...context, path: [...context.path, "details"] }}
            />
          )}
          {Boolean(alternatives) && (
            <div className="record-progression__meta">Alternative prerequisite</div>
          )}
        </div>
        {level != null && (
          <span className="record-progression__level">Level {level}</span>
        )}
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

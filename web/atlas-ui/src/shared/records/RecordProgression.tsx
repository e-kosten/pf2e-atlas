import { Button } from "antd";
import { ProgressionAccessRows } from "./ProgressionAccessRows";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import type { AccessGroup } from "./progressionAccessGroups";
import { ProgressionEntryEvidence } from "./ProgressionEntryEvidence";
import { progressionScroller } from "./progressionScroller";
import {
  ProgressionListContinuation,
  listTarget,
  markListTarget,
  type ListTarget,
  ProgressionListHeading,
  ProgressionListCount,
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
  type SectionKind,
} from "./progressionSections";
import { ProgressionOutcomes } from "./ProgressionOutcomes";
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
  ProgressionAccessEntryView,
  ProgressionAccessPageView,
  ProgressionFeatGroupPool,
  ProgressionFeatGroupSelection,
  ProgressionAccessOccurrenceView,
  ProgressionConnectionScope,
  ProgressionPoolId,
  ProgressionPageView,
  ProgressionGraphLinkView,
  ProgressionSubjectView,
  ProgressionPathDirection,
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
  ProgressionReadLink,
  ProgressionRelationshipIdentity,
} from "./ProgressionRelationship";
import {
  accessSelector,
  distinctPrintedLevel,
  routeLevelFact,
  progressionLevelFacts,
  routeLevel,
  accessRouteNotes,
  grantOf,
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
import { qualifiedRecord, requirementChildren } from "./progressionRequirements";
import {
  followProgressionVisit,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  type ProgressionFeatLevel,
  type ProgressionViewState,
} from "./progressionVisit";
import { recordReadingVisit, useRecordReadingVisit } from "./recordExploreLocation";
import {
  progressionFeatGroupsQuery,
  selectionLevel,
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
  attributeAndSkills,
  requirementPhrase,
} from "./progressionRequirementPresentation";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
interface ProgressionContext {
  parent?: Parameters<typeof recordCaptions>[1];
  generation: string;
  ancestors: readonly string[];
  path: readonly string[];
  shownPrerequisiteKeys: ReadonlySet<string>;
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
    scroll: {},
  };
  const { data: view } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: viewKey,
    queryFn: () => entry,
    initialData: entry,
    enabled: false,
  });
  const [target, setTarget] = useState<ListTarget>();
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
  const restoredHandoff = useRef<{ visitKey: typeof viewKey; linkKey: string }>(
    undefined,
  );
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
  const rememberMode = useCallback(() => {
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
          scroll: { ...previous.scroll, [mode]: scrollTop },
        },
    );
  }, [client, mode, viewKey]);

  // Only the graph staged for this switch should consume the List jump.
  if (mode === "graph" && target) setTarget(undefined);

  if (!detail.progression) {
    return <p>No linked progression is available for this record.</p>;
  }
  function setBranchExpanded(key: string, open: boolean) {
    if (expandedBranches.includes(key) !== open) transition.cancel();
    client.setQueryData<readonly string[]>(historyKey, (current) => {
      if (!current || current.includes(key) === open) return current;
      return open ? [...current, key] : current.filter((item) => item !== key);
    });
  }

  function followGraph(graph: GraphVisitSnapshot) {
    const offset = progressionScroller(surface.current)?.scrollTop;
    const snapshot = {
      view: {
        scroll: { ...view.scroll, graph: offset },
        featLevel: view.featLevel,
        heritageLevels: view.heritageLevels,
      } satisfies ProgressionViewState,
      expanded: expandedBranches,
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
        subject: selection,
      },
      snapshot,
    );
  }

  function changeMode(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    if (next === "graph" && mode === "list") {
      const saved = client.getQueryData<GraphVisitSnapshot>(
        progressionVisitKey(visit, generation, selection, "graph"),
      );
      setTarget(
        listTarget(
          surface.current,
          progressionScroller(surface.current),
          !!saved?.frame,
        ),
      );
    } else setTarget(undefined);
    transition.request(
      next,
      rememberMode,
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
        <ProgressionList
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
          shownPrerequisiteKeys={NO_SHOWN_PREREQUISITES}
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
            listTarget={target}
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
  const reads = progressionListQueries(selection.record_key, context.generation);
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
    ...archetypeAdditionalDependentsQuery(selection.record_key, context.generation),
    enabled: additionalDependents,
  });
  const queries = [overview, family];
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
    parent: { ...data.record, label: data.record.title },
  };
  const {
    prerequisites,
    required_by: dependents,
    ancestry_feat_pools: ancestryPools,
    available_through: { access_providers: routes, ancestry_routes: access },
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
            );
          }
          case "prerequisites":
            return (
              <ProgressionListSection
                key={section.kind}
                title={sectionTitles.prerequisites}
                sectionKey="prerequisites"
              >
                <RequirementList entries={prerequisites} context={root} />
              </ProgressionListSection>
            );
          case "required-by":
            return (
              showDependents && (
                <ProgressionListSection
                  key={section.kind}
                  title={sectionTitles.required_by}
                  sectionKey="required_by"
                >
                  <ProgressionResults
                    selection={selection}
                    context={withPrerequisites(root, selection, prerequisites)}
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
                title={sectionTitles.providers}
                sectionKey="providers"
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
                    <AccessResults
                      selection={selection}
                      context={root}
                      ancestryRoutes
                      initialPage={access}
                      moreLabel={bothAccessRoutes ? "More ancestry routes" : undefined}
                    />
                  </>
                )}
              </ProgressionListSection>
            );
          case "ancestry-access":
            return (
              <ProgressionListSection key={section.kind} title="Ancestry feat access">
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
                sectionKey={section.pool.kind}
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
          case "connection":
            return (
              <RecordConnections
                key={`connection:${section.direction}:${section.scope}`}
                direction={section.direction}
                scope={section.scope}
                sectionKey={section.sectionKey}
                selection={selection}
                context={root}
              />
            );
        }
      })}
    </div>
  );
  return (
    <ProgressionListLayout
      queryKey={["progression", context.generation, selection.record_key]}
    >
      {list}
    </ProgressionListLayout>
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
  const query = useInfiniteQuery({
    ...progressionFeatGroupsQuery(
      selection.record_key,
      context.generation,
      pool,
      choice,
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
      sectionKey={
        pool.kind === "heritage"
          ? JSON.stringify(["heritage_feats", pool.trait_key])
          : `${pool.kind}_feats`
      }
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
  node: ProgressionSubjectView;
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

function RecordConnections({
  direction,
  selection,
  context,
  scope,
  sectionKey,
}: {
  direction: ProgressionPathDirection;
  selection: RecordNavigationView;
  context: ProgressionContext;
  scope: ProgressionConnectionScope;
  sectionKey: SectionKind;
}) {
  const heading = sectionTitles[sectionKey];
  const client = useQueryClient();
  const options = progressionConnectionsQuery(
    client,
    selection.record_key,
    context.generation,
    direction,
    scope,
  );
  const query = useInfiniteQuery(options);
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
  if (query.isPending) return null;
  const groups = withOutcomes(
    scope === "outcomes"
      ? groupedSections(links, ({ route }) =>
          accessSection(route, direction === "incoming"),
        )
      : links.length
        ? [{ key: sectionKey, title: heading, kind: sectionKey, rows: links }]
        : [],
    pages ?? [],
  );
  if (!groups.length && !query.hasNextPage && !query.error) return null;
  if (!groups.length)
    groups.push({ key: sectionKey, title: heading, kind: sectionKey, rows: [] });
  return (
    <>
      {groups.map(({ key, title, rows, notes, grants }, index) => {
        const captionFor = recordCaptions(
          rows.map((row) => row.neighbor),
          context.parent,
        );
        // Keep each declaration as an occurrence, including unresolved choices.
        // Only its neighbor heading and ordinary reading action are shared.
        const declarations = new Map<string, ProgressionAccessOccurrenceView[]>();
        const entries = rows.filter(({ neighbor, route }) => {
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
        return (
          <ProgressionListSection
            key={key}
            title={title}
            sectionKey={key}
            pages={JSON.stringify(options.queryKey)}
            className="record-progression__compact-rows"
          >
            {notes?.map((text) => (
              <p key={text}>{text}</p>
            ))}
            <ProgressionOutcomes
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
                const rowKey = `${JSON.stringify(neighbor.subject)}:${route.id}`;
                const routeFact =
                  "mechanism" in route ? routeLevelFact(route) : undefined;
                const targetIsNeighbor =
                  direction === "outgoing" && "mechanism" in route;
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
                facts.push(...accessRouteNotes(route));
                const rowContext = {
                  ...context,
                  path: [...context.path, direction, rowKey],
                };
                const read = neighbor.navigation;
                const metadata =
                  scope !== "outcomes" &&
                  route.label !== title &&
                  route.kind !== "declared_grant" &&
                  !(
                    route.kind === "effect" &&
                    route.outcome.effect.kind === "proficiency"
                  )
                    ? route.label
                    : undefined;
                return (
                  <li key={rowKey} className="record-progression__relation">
                    <ProgressionRelationshipIdentity
                      title={
                        <ProgressionSubjectLink
                          subject={neighbor.subject}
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
                      level={neighborLevel}
                      facts={[
                        ...(caption ? [caption.text] : []),
                        ...(multiple ? [] : facts),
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
                    />
                    <AccessQualifications
                      occurrences={siblings ?? ("mechanism" in route ? [route] : [])}
                      ordinaryRead={read}
                      incoming={direction === "incoming"}
                      context={rowContext}
                    />
                  </li>
                );
              }}
            />
            {index === groups.length - 1 && (
              <ProgressionListContinuation
                error={query.error}
                retry={() =>
                  void (query.isFetchNextPageError
                    ? query.fetchNextPage()
                    : query.refetch())
                }
                onReload={context.onReload}
                reloadLabel={context.reloadLabel}
                more={
                  query.hasNextPage
                    ? {
                        label:
                          scope === "outcomes"
                            ? "Show more connections"
                            : "More " + title.toLowerCase(),
                        loading: query.isFetchingNextPage,
                        activate: () => void query.fetchNextPage(),
                      }
                    : undefined
                }
              />
            )}
          </ProgressionListSection>
        );
      })}
    </>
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
        <AccessResults
          selection={selection}
          context={poolContext}
          pool={{ kind: "ancestry", trait_key: traitKey }}
        />
      )}
    </details>
  );
}

function AccessQualifications({
  occurrences,
  ordinaryRead,
  context,
  incoming,
}: {
  occurrences: readonly ProgressionAccessOccurrenceView[];
  ordinaryRead?: RecordNavigationView | null;
  context: ProgressionContext;
  incoming: boolean;
}) {
  const grouped = occurrences.length > 1;
  function qualificationFor(occurrence: ProgressionAccessOccurrenceView) {
    const { qualification } = occurrence;
    if (!qualification) return null;
    const notes = qualificationNotes(occurrence, incoming ? "incoming" : "outgoing");
    const grant = grantOf(occurrence);
    const source =
      incoming ||
      qualification.evidence?.some((item) => item.navigation?.passage) ||
      grant === null ||
      (grant?.expression && !grant.description)
        ? qualificationSource(occurrence, ordinaryRead)
        : undefined;
    // The selected destination already displays its normal prerequisite tree.
    // Incoming routes add their trigger, waiver or unresolved route policy here.
    const independentKey = JSON.stringify([
      ...context.path,
      "independent",
      occurrence.id,
    ]);
    const residual = qualification.normal_entry ?? qualification.route_requirements;
    const entries = incoming ? [] : routeRequirements(residual);
    const covered =
      (residual.kind === "covered" || residual.kind === "waived") &&
      grant !== null &&
      !grant?.expression &&
      grant?.timing !== "unresolved";
    return (
      <>
        {grouped && !incoming && covered && !notes.length && !entries.length && (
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
        {!incoming &&
          qualification.normal_entry &&
          routeRequirements(qualification.route_requirements).length > 0 && (
            <details
              open={context.expandedBranches.includes(independentKey)}
              onToggle={(event) =>
                context.setBranchExpanded(independentKey, event.currentTarget.open)
              }
            >
              <summary>Without assuming normal entry</summary>
              <RequirementProse
                entries={routeRequirements(qualification.route_requirements)}
                label="Prerequisites"
              />
            </details>
          )}
        {entries.length > 0 && (
          <RequirementProse entries={entries} label="Also requires" />
        )}
        {notes.map((note, index) => (
          <div key={index} className="record-progression__meta">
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
      </>
    );
  }
  if (!grouped) return occurrences.length ? qualificationFor(occurrences[0]) : null;
  return (
    <ul className="record-progression__access-offerings">
      {occurrences.map((route) => {
        const level = routeLevelFact(route);
        const listing = connectionRuleLink(route)?.navigation;
        const notes = accessRouteNotes(route);
        return (
          <li key={route.id}>
            {route.label}
            {level && ` · ${level}`}
            {!!notes.length && ` · ${notes.join(" · ")}`}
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

function AccessEntry({
  entry,
  context,
  kind,
  multiclass,
  group,
  onFocus,
  caption,
}: {
  group?: AccessGroup<ProgressionAccessEntryView>;
  caption?: RecordCaption;
  onFocus?: () => void;
  entry: ProgressionAccessEntryView;
  context: ProgressionContext;
  kind: "feat" | "fixed_grant" | "access_pool" | "access_providers";
  multiclass?: boolean;
}) {
  const route = entry.routes.length === 1 ? entry.routes[0] : undefined;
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
  const detailsNotes = [...(route?.notes ?? []), ...(selector?.authored_notes ?? [])];
  const rowContext = { ...context, path: [...context.path, kind, entry.id] };
  const dedication = selector && group?.dedications?.get(selector.dedication);
  const owner =
    dedication &&
    entry.context.find(
      (record) => record.navigation.record_key === selector?.dedication,
    );
  const contexts = entry.context.filter((record) => record !== owner);
  const sharedLevel = group?.level != null;
  const compact =
    sharedLevel &&
    !entry.context.length &&
    !detailsNotes.length &&
    route &&
    !qualificationNotes(route, "incoming").length &&
    !qualificationSource(route, entry.navigation);
  return (
    <li
      onFocusCapture={onFocus}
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
        context={rowContext}
        label={entry.title}
        navigation={entry.navigation}
        level={
          sharedLevel || kind === "feat" || levelFact
            ? undefined
            : multiclass ||
                ancestryPools.length ||
                route?.mechanism.kind === "ancestry_feat"
              ? entry.level
              : route && routeLevel(route)
        }
        facts={[
          ...ancestryPools,
          ...(!sharedLevel && levelFact ? [levelFact] : []),
          ...progressionLevelFacts(multiclass ? undefined : route, {
            printed:
              sharedLevel || dedication
                ? null
                : !route && entry.routes.length > 1
                  ? entry.routes[0].printed_level
                  : undefined,
            selector,
          }),
          ...(selector ? selectorFacts(selector) : []),
        ]}
        metadata={
          (!sharedLevel ||
            (route?.mechanism.kind === "archetype_feat" &&
              route.mechanism.skill_feat)) &&
          !group?.dedications &&
          (kind === "access_pool" || kind === "access_providers") &&
          !ancestryPools.length &&
          route?.mechanism.kind !== "ancestry_feat"
            ? route?.label
            : undefined
        }
        details={
          <>
            <AccessQualifications
              occurrences={entry.routes}
              ordinaryRead={entry.navigation}
              incoming={kind === "access_providers"}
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

// A comparison only shares rules that match across the entire loaded column.
// Retain the ordinary occurrence presentation for asymmetric choices.
function dedicationPairs(group: AccessGroup<ProgressionAccessEntryView>) {
  if (!group.dedications) return;
  const pairs = [];
  for (const [key, options] of group.dedications) {
    if (options.length !== 2) return;
    const choices = options
      .map((entry) => {
        const route = entry.routes[0];
        const selector = accessSelector(route)!;
        const owner = entry.context.find(
          (record) => record.navigation.record_key === key,
        );
        return { entry, route, selector, owner };
      })
      .sort((a, b) => a.selector.selector_level - b.selector.selector_level);
    const owner = choices[0].owner;
    if (
      !owner ||
      choices.some(({ owner, entry }) => !owner || entry.context.length !== 1)
    )
      return;
    pairs.push({ owner, choices });
  }
  const mechanics = ({
    choices,
  }: {
    choices: { selector: NonNullable<ReturnType<typeof accessSelector>> }[];
  }) =>
    choices.map(({ selector: s }) => [
      s.selector_level,
      s.maximum_feat_level,
      s.prerequisite_level?.kind,
      s.repeatable,
    ]);
  const columns = mechanics(pairs[0]);
  if (
    columns[0][0] === columns[1][0] ||
    !pairs.every((pair) => JSON.stringify(mechanics(pair)) === JSON.stringify(columns))
  )
    return;
  return pairs.sort((a, b) => a.owner.title.localeCompare(b.owner.title));
}

function MulticlassOffers({
  pairs,
  context,
  scope,
  captionFor,
}: {
  pairs: NonNullable<ReturnType<typeof dedicationPairs>>;
  context: ProgressionContext;
  scope: string;
  captionFor: ReturnType<typeof recordCaptions>;
}) {
  const detailsKey = JSON.stringify([scope, "rules"]);
  const expanded = context.expandedBranches.includes(detailsKey);
  const columns = pairs[0].choices;
  return (
    <>
      <div className="multiclass-rules">
        {columns.map(({ selector: s }) => (
          <div key={s.selector_level}>
            <strong>Level {s.selector_level}</strong>
            {s.maximum_feat_level != null && (
              <span>
                Take the listed archetype feat to choose a class feat of level{" "}
                {s.maximum_feat_level} or lower.
              </span>
            )}
            {s.prerequisite_level && (
              <span>
                For the chosen class feat’s prerequisites, your level in that class is
                half your character level.
              </span>
            )}
            {s.repeatable && (
              <span>
                You can take the archetype feat again to choose another class feat.
              </span>
            )}
          </div>
        ))}
      </div>
      <table
        className="progression-comparison multiclass-offers"
        aria-label="Multiclass options by dedication"
      >
        <thead>
          <tr>
            <th scope="col">Dedication</th>
            {columns.map(({ selector }) => (
              <th scope="col" key={selector.selector_level}>
                Level {selector.selector_level}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {pairs.map(({ owner, choices }) => (
            <tr key={owner.navigation.record_key}>
              <th scope="row">
                <ProgressionRecordLink
                  context={context}
                  navigation={owner.navigation}
                  occurrence={JSON.stringify([scope, owner.navigation.record_key])}
                >
                  {owner.title}
                </ProgressionRecordLink>
              </th>
              {choices.map(({ entry, selector, route }) => {
                const rowContext = {
                  ...context,
                  path: [...context.path, "access_providers", entry.id],
                };
                return (
                  <td key={entry.id}>
                    <span className="multiclass-level">
                      Level {selector.selector_level}
                    </span>
                    <ProgressionReference
                      context={rowContext}
                      label={entry.title}
                      caption={captionFor({ ...entry, label: entry.title }, false)}
                      navigation={entry.navigation}
                      details={
                        <>
                          {selector.excluded_traits.map((trait) => (
                            <div key={trait}>Excludes {trait} feats</div>
                          ))}
                          {selector.requires_bard_muse && (
                            <div>Requires a muse through Bard Dedication</div>
                          )}
                          {route.notes?.map((note, index) => (
                            <div key={index}>{note}</div>
                          ))}
                          <AccessQualifications
                            occurrences={entry.routes}
                            ordinaryRead={entry.navigation}
                            context={rowContext}
                            incoming
                          />
                          {expanded && (
                            <div className="record-progression__meta">
                              {[
                                selector.prerequisite_level?.authored_text,
                                ...selector.authored_notes,
                              ]
                                .filter(Boolean)
                                .join(" ")}
                            </div>
                          )}
                        </>
                      }
                    />
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
      {pairs.some((pair) =>
        pair.choices.some(
          ({ selector }) =>
            selector.prerequisite_level || selector.authored_notes.length > 0,
        ),
      ) && (
        <Button
          type="link"
          size="small"
          aria-expanded={expanded}
          onClick={() => context.setBranchExpanded(detailsKey, !expanded)}
        >
          {expanded ? "Hide" : "Show"} rule text
        </Button>
      )}
    </>
  );
}

function AccessResults({
  selection,
  context,
  pool,
  ancestryRoutes,
  initialPage,
  moreLabel = "Show more",
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionPoolId;
  ancestryRoutes?: boolean;
  initialPage?: ProgressionAccessPageView;
  moreLabel?: string;
}) {
  let kind: "fixed_grant" | "access_pool" | "access_providers";
  if (pool?.kind === "access" && pool.access_pool === "fixed_grants")
    kind = "fixed_grant";
  else kind = pool ? "access_pool" : "access_providers";
  const options = progressionAccessQuery(
    selection.record_key,
    context.generation,
    ancestryRoutes ? "ancestry_routes" : pool,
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
  return (
    <>
      {kind === "access_providers" && (
        <ProgressionListCount
          section="providers"
          count={entries.length}
          partial={partial}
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
          renderComparison={(group, id) => {
            const pairs = dedicationPairs(group);
            return (
              pairs && (
                <li key={id + "-pairs"} className="progression-comparison-list">
                  <MulticlassOffers
                    pairs={pairs}
                    context={context}
                    scope={id}
                    captionFor={captionFor}
                  />
                </li>
              )
            );
          }}
          renderRow={(entry, onFocus, group) => (
            <AccessEntry
              key={entry.id}
              entry={entry}
              context={context}
              kind={kind}
              caption={captionFor({ ...entry, label: entry.title }, group?.mixedKinds)}
              onFocus={onFocus}
              group={group}
              multiclass={
                pool?.kind === "access" && pool.access_pool === "multiclass_feats"
              }
            />
          )}
        />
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
  moreLabel = "Show more",
  excludeArchetypeOffers,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  initialPage?: ProgressionPageView;
  excludeArchetypeOffers?: boolean;
  moreLabel?: string;
}) {
  const { generation } = context;
  const read = {
    kind: "required_by",
    ...(excludeArchetypeOffers ? { exclude_archetype_offers: true } : {}),
  } as const;
  const options = progressionResultsQuery(selection.record_key, generation, read);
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
          {pages?.flatMap(({ page }) =>
            page.entries.map((entry) => {
              return (
                <li key={entry.navigation.record_key}>
                  <ProgressionReference
                    context={{
                      ...context,
                      path: [
                        ...context.path,
                        "required_by",
                        entry.navigation.record_key,
                      ],
                    }}
                    label={entry.title}
                    navigation={entry.navigation}
                    caption={captionFor({ ...entry, label: entry.title })}
                    requirements={entry.requirements}
                    witnesses={entry.witnesses}
                    condensableMatch={entry.condensable_match}
                    level={entry.level}
                    direction={entry.has_prerequisite_dependents ? "down" : undefined}
                  />
                </li>
              );
            }),
          )}
        </ul>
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

function prerequisiteKey(item: ProgressionRequirementView) {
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
  context,
}: {
  entries: ProgressionRequirementView[];
  context: ProgressionContext;
}) {
  const captionFor = recordCaptions(entries, context.parent);
  const compact = attributeAndSkills(entries);
  if (compact && compact.attribute.subject_key)
    return (
      <ul className="record-progression__requirements">
        <li className="record-progression__fact">
          <ProgressionSubjectLink
            subject={{ kind: "requirement", key: compact.attribute.subject_key }}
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
              <ProgressionReference
                label={item.label}
                caption={captionFor(item)}
                linkSuffix={item.link_suffix}
                navigation={item.navigation}
                subjectKey={item.subject_key}
                direction={item.has_prerequisites ? "up" : undefined}
                context={{
                  ...context,
                  path: [...context.path, "requirement", item.path],
                }}
              />
            ) : body.kind === "all_of" || body.kind === "any_of" ? (
              <strong>{item.label}</strong>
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
}: {
  entries: ProgressionRequirementView[];
  label: string;
}) {
  return (
    <>
      <div className="record-progression__meta">
        <strong>{label}</strong>{" "}
        {requirementPhrase(entries, (item) => {
          const text = item.label + (item.link_suffix ?? "");
          if (item.subject_key || item.navigation) {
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
          return text;
        })}
      </div>
    </>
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
  caption,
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
  caption?: RecordCaption;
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
            <ProgressionSubjectLink
              subject={
                subjectKey
                  ? { kind: "requirement", key: subjectKey }
                  : { kind: "record", record_key: navigation.record_key }
              }
              label={label + (linkSuffix ?? "")}
              accessibleLabel={
                caption?.disambiguates ? label + " · " + caption.text : undefined
              }
            >
              {label}
              {linkSuffix}
            </ProgressionSubjectLink>
          }
          actions={
            <ProgressionRecordLink
              navigation={navigation}
              context={context}
              iconLabel={`Read ${label}${caption?.disambiguates ? " · " + caption.text : ""}`}
            />
          }
          level={level}
          facts={caption ? [caption.text, ...(facts ?? [])] : facts}
          metadata={metadata}
        >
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
              />
            </section>
          )}
        </div>
      )}
    </div>
  );
}

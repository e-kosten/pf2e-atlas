import { Button, Segmented } from "antd";
import {
  Fragment,
  lazy,
  Suspense,
  useLayoutEffect,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import { ChevronDown, ChevronRight, Compass } from "lucide-react";
import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
import type {
  CompanionAcquisitionView,
  CompanionOptionView,
  CompanionRouteView,
  ProgressionAccessPageView,
  ProgressionAccessPoolKind,
  ProgressionAccessPoolView,
  ProgressionPageView,
  ProgressionRequirementView,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { InlineContext, InlineIconLink } from "../ui/actions/InlineAction";
import { PaneIconButton } from "../ui/actions/PaneAction";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ProgressionError } from "./ProgressionError";
import { useRecordReadingVisit } from "./recordExploreLocation";
import {
  loadProgression,
  progressionQuery,
  progressionSelection,
} from "./recordExploreQueries";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
const LIST_VIEW: {
  mode: ProgressionMode;
  scroll: Partial<Record<ProgressionMode, number>>;
} = { mode: "list", scroll: {} };

interface ProgressionContext {
  generation: string;
  ancestors: readonly string[];
  path: readonly string[];
  shownPrerequisiteKeys: ReadonlySet<string>;
  companionAcquisition: readonly CompanionAcquisitionView[];
  expandedBranches: readonly string[];
  setBranchExpanded: (key: string, open: boolean) => void;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}

type ProgressionEntry = ProgressionPageView["entries"][number];
type ProgressionWitness = ProgressionEntry["witnesses"][number];
const NO_EXPANDED_BRANCHES: readonly string[] = [];
const NO_SHOWN_PREREQUISITES: ReadonlySet<string> = new Set();

export function RecordProgression({
  detail,
  onReference,
  onReload,
  reloadLabel,
}: {
  detail: RecordDetailView;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const generation = detail.artifact_generation;
  const visit = useRecordReadingVisit();
  const client = useQueryClient();
  const historyKey = ["progression-expanded", generation, detail.selected, visit];
  const { data: expandedBranches } = useQuery({
    queryKey: historyKey,
    // Keep disclosure state with this visit while the reference reads are cached.
    meta: referenceQueryMeta,
    queryFn: () => NO_EXPANDED_BRANCHES,
    initialData: NO_EXPANDED_BRANCHES,
    enabled: false,
  });
  const viewKey = useMemo(
    () => ["progression-view", generation, detail.selected, visit],
    [detail.selected, generation, visit],
  );
  const { data: view } = useQuery({
    queryKey: viewKey,
    meta: referenceQueryMeta,
    queryFn: () => LIST_VIEW,
    initialData: LIST_VIEW,
    enabled: false,
  });
  const surface = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const panel = surface.current;
    const scroller = progressionScroller(panel);
    if (!panel || !scroller) return;
    const offset = client.getQueryData<typeof LIST_VIEW>(viewKey)?.scroll[view.mode];
    let restored = offset == null;
    const restoreScroll = () => {
      if (offset == null || scroller.scrollHeight - scroller.clientHeight + 1 < offset)
        return;
      scroller.scrollTop = offset;
      restored = true;
      observer?.disconnect();
    };
    const observer =
      typeof ResizeObserver === "undefined"
        ? undefined
        : new ResizeObserver(restoreScroll);
    if (!restored) {
      restoreScroll();
      if (!restored) observer?.observe(panel);
    }
    return () => {
      observer?.disconnect();
      // A toggle already captured the outgoing offset before changing mode.
      const stored = client.getQueryData<typeof LIST_VIEW>(viewKey);
      if (
        restored &&
        stored?.mode === view.mode &&
        stored.scroll[view.mode] !== scroller.scrollTop
      ) {
        client.setQueryData(viewKey, {
          ...stored,
          scroll: { ...stored.scroll, [view.mode]: scroller.scrollTop },
        });
      }
    };
  }, [client, view.mode, viewKey]);
  if (!detail.progression) {
    return <p>No linked progression is available for this record.</p>;
  }
  function setBranchExpanded(key: string, open: boolean) {
    client.setQueryData<readonly string[]>(
      historyKey,
      (current = NO_EXPANDED_BRANCHES) => {
        if (current.includes(key) === open) return current;
        return open ? [...current, key] : current.filter((item) => item !== key);
      },
    );
  }

  function changeMode(mode: ProgressionMode) {
    if (view.mode === mode) return;
    const scrollTop = progressionScroller(surface.current)?.scrollTop ?? 0;
    client.setQueryData(viewKey, {
      mode,
      scroll: { ...view.scroll, [view.mode]: scrollTop },
    });
  }

  return (
    <div className="record-progression__view" data-mode={view.mode} ref={surface}>
      <Segmented<ProgressionMode>
        aria-label="Progression view"
        value={view.mode}
        options={[
          { label: "List", value: "list" },
          { label: "Graph", value: "graph" },
        ]}
        onChange={changeMode}
      />
      {view.mode === "list" ? (
        <ProgressionOverview
          selection={progressionSelection(detail.selected)}
          generation={generation}
          ancestors={[]}
          path={[]}
          shownPrerequisiteKeys={NO_SHOWN_PREREQUISITES}
          companionAcquisition={[]}
          expandedBranches={expandedBranches}
          setBranchExpanded={setBranchExpanded}
          onReference={onReference}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      ) : (
        <Suspense fallback={<LoadingStatus label="Loading progression graph…" />}>
          <ProgressionGraph
            key={JSON.stringify(viewKey)}
            detail={detail}
            visit={visit}
            surface={surface}
            getScroller={() => progressionScroller(surface.current)}
            onReference={onReference}
            onReload={onReload}
            reloadLabel={reloadLabel}
            onList={() => changeMode("list")}
          />
        </Suspense>
      )}
    </div>
  );
}

function progressionScroller(node: HTMLElement | null) {
  for (let parent = node?.parentElement; parent; parent = parent.parentElement) {
    if (/^(auto|scroll)$/.test(getComputedStyle(parent).overflowY)) return parent;
  }
  return document.scrollingElement;
}

function progressionBranch(
  context: ProgressionContext,
  recordKey: string,
  companionAcquisition = context.companionAcquisition,
): ProgressionContext {
  return {
    ...context,
    ancestors: [...context.ancestors, recordKey],
    shownPrerequisiteKeys: NO_SHOWN_PREREQUISITES,
    companionAcquisition,
  };
}

function ProgressionOverview({
  selection,
  requirements,
  witnesses,
  ...context
}: ProgressionContext & {
  selection: RecordNavigationView;
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
}) {
  const { generation, ancestors } = context;
  const nested = ancestors.length > 0;
  const Heading = nested ? "h4" : "h3";
  const query = useQuery(progressionQuery(selection, generation, { branch: nested }));
  const generationChanged = isArtifactGenerationChanged(query.error);
  const data = generationChanged ? undefined : query.data;
  const branch = progressionBranch(
    context,
    selection.record_key,
    generationChanged ? [] : data?.companion_acquisition,
  );
  const shownRequirements = generationChanged
    ? undefined
    : (requirements ?? data?.prerequisites);
  const flatRequirements = flatPrerequisites(shownRequirements);
  const additionalRequirements = alsoRequires(
    flatRequirements,
    witnesses,
    context.shownPrerequisiteKeys,
  );
  const visibleRequirements = additionalRequirements ?? shownRequirements;
  const requiredBy = data?.required_by;
  const access = data?.available_through;
  const pools = data?.ancestry_feat_pools ?? [];
  // Branches already display their prerequisite path. Keep the full route
  // and its qualifiers on the record's own Progression tab.
  const visiblePath = nested
    ? new Set([
        ...ancestors,
        ...(shownRequirements?.flatMap(({ navigation }) =>
          navigation ? [navigation.record_key] : [],
        ) ?? []),
      ])
    : NO_SHOWN_PREREQUISITES;
  const routePage = data?.access_routes;
  const hasRoutes = Boolean(
    routePage?.next_offset != null ||
    routePage?.entries.some((entry) => !visiblePath.has(entry.navigation.record_key)),
  );
  const hasConnections = Boolean(
    visibleRequirements?.length ||
    requiredBy?.entries.length ||
    access?.entries.length ||
    hasRoutes ||
    data?.access_pools.length ||
    pools.length,
  );
  // Carry only exact, unconditional facts along forward progression branches.
  const shownPrerequisiteKeys = new Set(context.shownPrerequisiteKeys);
  shownPrerequisiteKeys.add(`record:${selection.record_key}`);
  for (const requirement of flatRequirements ?? []) {
    const key = prerequisiteKey(requirement);
    if (key !== undefined) shownPrerequisiteKeys.add(key);
  }

  return (
    <div className="record-progression">
      <ProgressionRequirements
        entries={visibleRequirements}
        additional={additionalRequirements !== undefined}
        context={branch}
        witnesses={witnesses}
      />
      {query.isPending && <LoadingStatus label="Loading progression…" />}
      {query.error && (
        <ProgressionError
          error={query.error}
          retry={() => void query.refetch()}
          onReload={context.onReload}
          reloadLabel={context.reloadLabel}
        />
      )}
      {requiredBy && requiredBy.entries.length > 0 && (
        <section>
          <Heading>{ancestors.length ? "Leads to" : "Required by"}</Heading>
          <ProgressionResults
            selection={selection}
            context={{ ...branch, shownPrerequisiteKeys }}
            direction={nested ? "required_by" : "overview_dependents"}
            initialPage={requiredBy}
          />
        </section>
      )}
      {pools.length > 0 && (
        <section>
          <Heading>Ancestry feat access</Heading>
          <ul className="record-progression__pools">
            {pools.map((pool) => (
              <li key={pool.trait_key}>
                <AncestryFeatPool
                  label={pool.label}
                  traitKey={pool.trait_key}
                  selection={selection}
                  context={branch}
                />
              </li>
            ))}
          </ul>
        </section>
      )}
      {!!data?.access_pools.length && (
        <ul className="record-progression__pools">
          {data.access_pools.map((pool) => (
            <li key={pool.kind}>
              <AccessPool pool={pool} selection={selection} context={branch} />
            </li>
          ))}
        </ul>
      )}
      {(Boolean(access?.entries.length) || hasRoutes) && (
        <section>
          <Heading>Available through</Heading>
          {hasRoutes && (
            <AccessResults
              selection={selection}
              context={branch}
              initialPage={routePage}
              omittedKeys={visiblePath}
            />
          )}
          {!!access?.entries.length && (
            <ProgressionResults
              selection={selection}
              context={branch}
              direction="available_through"
              initialPage={access}
            />
          )}
        </section>
      )}
      {data && !hasConnections && !ancestors.length && (
        <p className="record-progression__empty">
          No linked progression is available for this record.
        </p>
      )}
    </div>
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
  const key = JSON.stringify([...context.path, "access-pool", pool.kind]);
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
          <AccessResults selection={selection} context={context} pool={pool.kind} />
        </>
      )}
    </details>
  );
}

function AccessResults({
  selection,
  context,
  pool,
  initialPage,
  omittedKeys = NO_SHOWN_PREREQUISITES,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionAccessPoolKind;
  initialPage?: ProgressionAccessPageView;
  omittedKeys?: ReadonlySet<string>;
}) {
  const { generation, onReference } = context;
  const direction = pool ? "access_pool" : "access_routes";
  const query = useInfiniteQuery({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, selection, direction, pool],
    queryFn: async ({ signal, pageParam }) => {
      const result = await loadProgression(
        {
          selection,
          artifact_generation: generation,
          direction,
          access_pool: pool,
          offset: pageParam,
        },
        signal,
      );
      return result[direction];
    },
    initialPageParam: 0,
    getNextPageParam: (page) => page.next_offset ?? undefined,
    initialData: initialPage ? { pages: [initialPage], pageParams: [0] } : undefined,
    staleTime: Infinity,
    retry: false,
  });
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries =
    pages?.flatMap((page) =>
      page.entries.filter((entry) => !omittedKeys.has(entry.navigation.record_key)),
    ) ?? [];
  return (
    <>
      {entries.length > 0 && (
        <ul className="record-progression__relations">
          {entries.map((entry) => (
            <li key={entry.id} className="record-progression__access">
              <ProgressionReference
                context={{ ...context, path: [...context.path, direction, entry.id] }}
                label={entry.title}
                navigation={entry.navigation}
                level={entry.level}
                requirements={entry.requirements}
                witnesses={entry.witnesses}
                hasRelatedProgression={entry.has_related_progression}
                metadata={
                  entry.slot && (
                    <span className="record-progression__witness">{entry.slot}</span>
                  )
                }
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
                    {(entry.feat_level != null ||
                      entry.selector_level != null ||
                      entry.context.length > 0 ||
                      entry.notes.length > 0) && (
                      <ul className="record-progression__access-details">
                        {entry.feat_level != null && (
                          <li>Feat level {entry.feat_level}</li>
                        )}
                        {entry.selector_level != null && (
                          <li>Selector level {entry.selector_level}</li>
                        )}
                        {entry.context.map((record) => (
                          <li key={record.navigation.record_key}>
                            {record.role && <span>{record.role} </span>}
                            <ProgressionRecordLink
                              navigation={record.navigation}
                              onReference={onReference}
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
          ))}
        </ul>
      )}
      {pool && pages && entries.length === 0 && <p>No linked options in this pool.</p>}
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

function ProgressionResults({
  selection,
  context,
  direction,
  traitKey,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  direction: "required_by" | "overview_dependents" | "pool" | "available_through";
  traitKey?: string;
  initialPage?: ProgressionPageView;
}) {
  const { generation } = context;
  const query = useInfiniteQuery({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, selection, direction, traitKey],
    queryFn: async ({ signal, pageParam }) => {
      const result = await loadProgression(
        {
          selection,
          artifact_generation: generation,
          direction,
          trait_key: traitKey,
          offset: pageParam,
        },
        signal,
      );
      return {
        page: result[direction === "overview_dependents" ? "required_by" : direction],
        companionAcquisition: result.companion_acquisition ?? [],
      };
    },
    initialPageParam: 0,
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
    initialData: initialPage
      ? {
          pages: [
            { page: initialPage, companionAcquisition: context.companionAcquisition },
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
        <ul className="record-progression__relations">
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
                  level={entry.level}
                  hasRelatedProgression={entry.has_related_progression}
                />
              </li>
            )),
          )}
        </ul>
      )}
      {pages && entries.length === 0 && <p>No linked feats in this pool.</p>}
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

interface RequirementNode {
  item: ProgressionRequirementView;
  children: RequirementNode[];
}

function flatPrerequisites(entries: ProgressionRequirementView[] | undefined) {
  if (!entries?.length || entries[0].depth !== 0) return;
  const [first, ...rest] = entries;
  if (first.kind === "all_of") {
    if (
      rest.every(
        ({ depth, kind }) => depth === 1 && kind !== "all_of" && kind !== "any_of",
      )
    ) {
      return rest;
    }
  } else if (first.kind !== "any_of" && entries.length === 1) {
    return entries;
  }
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
  leaves: ProgressionRequirementView[] | undefined,
  witnesses: ProgressionWitness[] | undefined,
  shownPrerequisiteKeys: ReadonlySet<string>,
) {
  const match = witnesses?.[0];
  if (
    !leaves ||
    witnesses?.length !== 1 ||
    !match ||
    match.alternative ||
    match.retain_requirement ||
    !leaves.some(({ path, navigation }) => path === match.path && navigation)
  )
    return;
  return leaves
    .filter((leaf) => {
      const key = prerequisiteKey(leaf);
      return (
        leaf.path !== match.path &&
        (key === undefined || !shownPrerequisiteKeys.has(key))
      );
    })
    .map((leaf) => ({ ...leaf, depth: 0 }));
}

function ProgressionRequirements({
  entries,
  additional,
  context,
  witnesses,
}: {
  entries?: ProgressionRequirementView[];
  additional: boolean;
  context: ProgressionContext;
  witnesses?: ProgressionWitness[];
}) {
  if (!entries?.length) return null;
  const Heading = context.ancestors.length > 1 ? "h4" : "h3";
  return (
    <section className={additional ? "record-progression__additional" : undefined}>
      <Heading>{additional ? "Also requires" : "Prerequisites"}</Heading>
      <RequirementList
        entries={entries}
        context={context}
        witnesses={additional ? undefined : witnesses}
      />
    </section>
  );
}

function RequirementList({
  entries,
  context,
  witnesses,
}: {
  entries: ProgressionRequirementView[];
  context: ProgressionContext;
  witnesses?: ProgressionWitness[];
}) {
  const roots: RequirementNode[] = [];
  const stack: RequirementNode[] = [];
  for (const item of entries) {
    const node = { item, children: [] };
    stack.length = Math.min(stack.length, item.depth);
    const parent = stack[stack.length - 1];
    (parent ? parent.children : roots).push(node);
    stack.push(node);
  }
  const witnessByPath = new Map(witnesses?.map((match) => [match.path, match]));
  return <RequirementNodes nodes={roots} context={context} witnesses={witnessByPath} />;
}

function RequirementNodes({
  nodes,
  context,
  witnesses,
}: {
  nodes: RequirementNode[];
  context: ProgressionContext;
  witnesses: Map<string, ProgressionWitness>;
}) {
  return (
    <ul className="record-progression__requirements">
      {nodes.map(({ item, children }) => {
        const witness = witnesses.get(item.path);
        const acquisition =
          item.companion &&
          context.companionAcquisition.find(
            ({ capability }) => capability === item.companion,
          );
        return (
          <li key={item.path}>
            {item.navigation ? (
              <ProgressionReference
                label={item.label}
                linkSuffix={item.link_suffix}
                navigation={item.navigation}
                context={{
                  ...context,
                  path: [...context.path, "requirement", item.path],
                }}
              />
            ) : item.kind === "all_of" || item.kind === "any_of" ? (
              <strong>{item.label}</strong>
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
            {witness && (witness.alternative || !witness.retain_requirement) && (
              <span className="record-progression__witness">
                {witness.alternative
                  ? "Alternative prerequisite"
                  : "Matching prerequisite"}
              </span>
            )}
            {children.length > 0 && (
              <RequirementNodes
                nodes={children}
                context={context}
                witnesses={witnesses}
              />
            )}
          </li>
        );
      })}
    </ul>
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
  const key = JSON.stringify([
    ...context.path,
    "companion",
    path,
    acquisition.capability,
  ]);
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
                  <CompanionOption option={provider.record} context={context} />
                  <CompanionRoutes
                    routes={provider.routes.filter((route) => !route.special)}
                    context={context}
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
                    <CompanionOption option={provider.record} context={context} />
                  </li>
                ))}
              </ul>
              <CompanionRoutes routes={specialRoutes} context={context} />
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
      {routes.map(({ steps }) => (
        <li key={JSON.stringify(steps.map((step) => step.navigation.record_key))}>
          {steps.map((step, index) => (
            <span
              key={step.navigation.record_key}
              className="record-progression__route-step"
            >
              {index > 0 && <ChevronRight size={13} aria-hidden="true" />}
              <CompanionOption option={step} context={context} />
            </span>
          ))}
        </li>
      ))}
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
                  onReference={context.onReference}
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
      <ProgressionRecordLink
        navigation={option.navigation}
        onReference={context.onReference}
      >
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

function ProgressionRecordLink({
  navigation,
  onReference,
  children,
  secondary = false,
}: {
  navigation: RecordNavigationView;
  onReference: RecordReferenceHandler;
  children: ReactNode;
  secondary?: boolean;
}) {
  return (
    <AtlasLink
      {...recordDestination({
        recordKey: navigation.record_key,
        selection: navigation,
      })}
      className={
        secondary
          ? "record-progression__title record-progression__context-link"
          : "record-progression__title"
      }
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(navigation.record_key, event.currentTarget, navigation);
      }}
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
  requirements,
  witnesses,
  level,
  metadata,
  details,
  hasRelatedProgression = true,
}: {
  context: ProgressionContext;
  label: string;
  linkSuffix?: string;
  navigation: RecordNavigationView;
  requirements?: ProgressionRequirementView[];
  witnesses?: ProgressionWitness[];
  level?: number | null;
  metadata?: ReactNode;
  details?: ReactNode;
  hasRelatedProgression?: boolean;
}) {
  const router = useAtlasRouter();
  const key = JSON.stringify(context.path);
  const additionalRequirements = hasRelatedProgression
    ? undefined
    : alsoRequires(
        flatPrerequisites(requirements),
        witnesses,
        context.shownPrerequisiteKeys,
      );
  const visibleRequirements = additionalRequirements ?? requirements;
  const canExpand =
    !context.ancestors.includes(navigation.record_key) &&
    (hasRelatedProgression || Boolean(visibleRequirements?.length));
  const expanded = canExpand && context.expandedBranches.includes(key);
  const alternatives =
    witnesses?.length && witnesses.every((entry) => entry.alternative);
  const address = { recordKey: navigation.record_key, selection: navigation };
  const destination = recordDestination({
    ...address,
    view: "explore",
    tab: "progression",
  });
  const explore = context.ancestors[0] !== navigation.record_key && (
    <InlineIconLink
      label={"Explore progression for " + label}
      title="Explore progression"
      icon={<Compass aria-hidden="true" />}
      href={destinationHref(destination)}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        void navigateDestination(destination, undefined, router);
      }}
    />
  );

  const recordLink = (
    <ProgressionRecordLink navigation={navigation} onReference={context.onReference}>
      {label}
    </ProgressionRecordLink>
  );

  return (
    <div className="record-progression__branch">
      <div className="record-progression__relation">
        <div className="record-progression__identity">
          <InlineContext actions={explore}>
            {linkSuffix ? (
              <span>
                {recordLink}
                {linkSuffix}
              </span>
            ) : (
              recordLink
            )}
          </InlineContext>
          {metadata}
          {Boolean(alternatives) && !expanded && (
            <span className="record-progression__witness">
              Alternative prerequisite
            </span>
          )}
        </div>
        {level != null && (
          <span className="record-progression__level">Level {level}</span>
        )}
        {canExpand && (
          <PaneIconButton
            label={expanded ? "Collapse " + label : "Expand " + label}
            aria-expanded={expanded}
            onClick={() => context.setBranchExpanded(key, !expanded)}
            icon={expanded ? <ChevronDown size={16} /> : <ChevronRight size={16} />}
          />
        )}
      </div>
      {details}
      {expanded && (
        <div className="record-progression__branches">
          {hasRelatedProgression ? (
            <ProgressionOverview
              {...context}
              selection={navigation}
              requirements={requirements}
              witnesses={witnesses}
            />
          ) : (
            <div className="record-progression">
              <ProgressionRequirements
                entries={visibleRequirements}
                additional={additionalRequirements !== undefined}
                context={progressionBranch(context, navigation.record_key)}
                witnesses={witnesses}
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
}

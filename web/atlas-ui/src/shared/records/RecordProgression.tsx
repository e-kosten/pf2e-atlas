import { Button, Segmented } from "antd";
import {
  Fragment,
  lazy,
  Suspense,
  useCallback,
  useLayoutEffect,
  useId,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import { ChevronDown, ChevronRight, GitFork } from "lucide-react";
import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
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
import {
  useRecordExploreLocation,
  useRecordReadingVisit,
} from "./recordExploreLocation";
import {
  loadProgression,
  progressionQuery,
  progressionSelection,
} from "./recordExploreQueries";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));
type ProgressionMode = "list" | "graph";
type ProgressionViewState = {
  mode: ProgressionMode;
  scroll: Partial<Record<ProgressionMode, number>>;
  handoffFocus?: string;
};

interface ProgressionContext {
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
  const { progressionGraph } = useRecordExploreLocation();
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
  const entry: ProgressionViewState = {
    mode: progressionGraph ? "graph" : "list",
    scroll: {},
  };
  const { data: view } = useQuery({
    queryKey: viewKey,
    meta: referenceQueryMeta,
    queryFn: () => entry,
    initialData: entry,
    enabled: false,
  });
  const surface = useRef<HTMLDivElement>(null);
  const restoredHandoff = useRef<{ visitKey: typeof viewKey; linkKey: string }>(
    undefined,
  );
  useLayoutEffect(() => {
    const panel = surface.current;
    const scroller = progressionScroller(panel);
    if (!panel || !scroller) return;
    const offset =
      client.getQueryData<ProgressionViewState>(viewKey)?.scroll[view.mode];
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
      const stored = client.getQueryData<ProgressionViewState>(viewKey);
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
      ...view,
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
        <ProgressionList
          selection={progressionSelection(detail.selected)}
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
  ...context
}: ProgressionContext & { selection: RecordNavigationView }) {
  const query = useQuery(
    progressionQuery(selection, context.generation, { branch: true }),
  );
  if (isArtifactGenerationChanged(query.error))
    return (
      <ProgressionError
        error={query.error}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
      />
    );
  const data = query.data;
  if (!data) {
    return query.error ? (
      <ProgressionError
        error={query.error}
        retry={() => void query.refetch()}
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
    access_routes: routes,
    available_through: access,
  } = data;
  const hasRoutes = routes.entries.length > 0 || routes.next_offset != null;
  const hasAccess = access.entries.length > 0;
  const hasConnections =
    prerequisites.length ||
    dependents.entries.length ||
    ancestryPools.length ||
    accessPools.length ||
    hasRoutes ||
    hasAccess;

  return (
    <div className="record-progression">
      {prerequisites.length > 0 && (
        <section>
          <h3>Prerequisites</h3>
          <RequirementList entries={prerequisites} context={root} />
        </section>
      )}
      {dependents.entries.length > 0 && (
        <section>
          <h3>Required by</h3>
          <ProgressionResults
            selection={selection}
            context={withPrerequisites(root, selection, prerequisites)}
            direction="required_by"
            initialPage={dependents}
          />
        </section>
      )}
      {ancestryPools.length > 0 && (
        <section>
          <h3>Ancestry feat access</h3>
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
      )}
      {accessPools.length > 0 && (
        <ul className="record-progression__pools">
          {accessPools.map((pool) => (
            <li key={pool.kind}>
              <AccessPool pool={pool} selection={selection} context={root} />
            </li>
          ))}
        </ul>
      )}
      {(hasRoutes || hasAccess) && (
        <section>
          <h3>Available through</h3>
          {hasRoutes && (
            <AccessResults selection={selection} context={root} initialPage={routes} />
          )}
          {hasAccess && (
            <ProgressionResults
              selection={selection}
              context={root}
              direction="available_through"
              initialPage={access}
            />
          )}
        </section>
      )}
      {!hasConnections && (
        <p className="record-progression__empty">
          No linked progression is available for this record.
        </p>
      )}
    </div>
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
    progressionQuery(selection, context.generation, { branch: true }),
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
      entries={query.data.prerequisites}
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
          <AccessResults selection={selection} context={poolContext} pool={pool.kind} />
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
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  pool?: ProgressionAccessPoolKind;
  initialPage?: ProgressionAccessPageView;
}) {
  const { generation } = context;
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
  const entries = pages?.flatMap((page) => page.entries) ?? [];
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
                metadata={entry.slot}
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

function ProgressionResults({
  selection,
  context,
  direction,
  traitKey,
  initialPage,
}: {
  selection: RecordNavigationView;
  context: ProgressionContext;
  direction: "required_by" | "pool" | "available_through";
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
        page: result[direction],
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
                  direction={
                    direction === "required_by" && entry.has_prerequisite_dependents
                      ? "down"
                      : undefined
                  }
                />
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

function requirementTree(entries: ProgressionRequirementView[]) {
  const roots: RequirementNode[] = [];
  const stack: RequirementNode[] = [];
  for (const item of entries) {
    const node = { item, children: [] };
    stack.length = Math.min(stack.length, item.depth);
    const parent = stack[stack.length - 1];
    (parent ? parent.children : roots).push(node);
    stack.push(node);
  }
  return roots;
}

function RequirementList({
  entries,
  context,
}: {
  entries: ProgressionRequirementView[];
  context: ProgressionContext;
}) {
  return <RequirementNodes nodes={requirementTree(entries)} context={context} />;
}

function RequirementNodes({
  nodes,
  context,
}: {
  nodes: RequirementNode[];
  context: ProgressionContext;
}) {
  return (
    <ul className="record-progression__requirements">
      {nodes.map(({ item, children }) => {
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
                direction={item.has_prerequisites ? "up" : undefined}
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
            {children.length > 0 && (
              <RequirementNodes nodes={children} context={context} />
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
  const acquisitions = context.companionAcquisition.flatMap((acquisition) => {
    const leaf = entries.find(({ companion }) => companion === acquisition.capability);
    return leaf ? [{ acquisition, path: leaf.path }] : [];
  });
  return (
    <>
      <div className="record-progression__meta">
        <strong>{label}</strong>{" "}
        {requirementPhrase(requirementTree(entries), context, "and")}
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

function requirementPhrase(
  nodes: RequirementNode[],
  context: ProgressionContext,
  conjunction: "and" | "or",
): ReactNode {
  return nodes.map(({ item, children }, index) => {
    // Keep nested alternatives and conjunctions readable as units inside another group.
    const grouped = nodes.length > 1 && children.length > 1;
    const last = index === nodes.length - 1;
    const comma = nodes.length > 2 || (grouped && conjunction === "and");
    const separator = last ? `${comma ? "," : ""} ${conjunction} ` : ", ";
    return (
      <Fragment key={item.path}>
        {index > 0 && separator}
        {children.length > 0 ? (
          <>
            {grouped && "("}
            {requirementPhrase(
              children,
              context,
              item.kind === "any_of" ? "or" : "and",
            )}
            {grouped && ")"}
          </>
        ) : (
          <span>
            {item.navigation ? (
              <ProgressionRecordLink
                navigation={item.navigation}
                context={context}
                occurrence={item.path}
                secondary
              >
                {item.label}
              </ProgressionRecordLink>
            ) : (
              item.label
            )}
            {item.link_suffix}
          </span>
        )}
      </Fragment>
    );
  });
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
}: {
  navigation: RecordNavigationView;
  context: ProgressionContext;
  occurrence?: string;
  children: ReactNode;
  secondary?: boolean;
}) {
  const linkKey = JSON.stringify([...context.path, "reference", occurrence]);
  const focusOnReturn = useProgressionHandoffFocus(linkKey, context.restoreHandoff);
  return (
    <AtlasLink
      ref={focusOnReturn}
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
  direction,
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
  direction?: "up" | "down";
}) {
  const branchId = useId();
  const key = JSON.stringify([...context.path, direction]);
  const canExpand = Boolean(
    direction && !context.ancestors.includes(navigation.record_key),
  );
  const expanded = canExpand && context.expandedBranches.includes(key);
  const additional = alsoRequires(
    flatPrerequisites(requirements),
    witnesses,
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
          <div className="record-progression__name">
            <InlineContext
              actions={
                expanded && (
                  <OpenProgressionGraph
                    branchKey={key}
                    label={label}
                    navigation={navigation}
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
            </InlineContext>
          </div>
          {metadata && <div className="record-progression__meta">{metadata}</div>}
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
  navigation,
  remember,
  restore,
}: {
  branchKey: string;
  label: string;
  navigation: RecordNavigationView;
  remember: ProgressionContext["rememberHandoff"];
  restore: ProgressionContext["restoreHandoff"];
}) {
  const router = useAtlasRouter();
  const destination = recordProgressionDestination(navigation, true);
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

import {
  CancelledError,
  isCancelledError,
  infiniteQueryOptions,
  queryOptions,
  type QueryClient,
} from "@tanstack/react-query";
import {
  AtlasApiError,
  getProgression,
  getProgressionSubject,
  getRelatedRecords,
} from "../../api/atlasApi";
import type {
  ProgressionAccessPoolView,
  ProgressionConnectionScope,
  ProgressionFamilyView,
  ProgressionFeatPoolView,
  ProgressionGraphPageView,
  ProgressionPoolId,
  ProgressionPathDirection,
  ProgressionSubjectResult,
  ProgressionRead,
  ProgressionView,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  boundReferenceMeta,
} from "../queries/referenceQueries";
import type { ProgressionFeatLevel } from "./progressionVisit";

type ProgressionReadKind = ProgressionRead["kind"];

type ProgressionResponse<Kind extends ProgressionReadKind> = ProgressionView & {
  result: Extract<ProgressionView["result"], { kind: Kind }>;
};

export type ProgressionOverview = ProgressionResponse<"overview">;
export type ProgressionGraphRootRead = ProgressionResponse<"graph_root">;

function changedGeneration() {
  return new AtlasApiError(409, "Reference data changed", {
    code: "artifact_generation_changed",
    message: "Reference data changed.",
  });
}

export function progressionNeedsReload(error: unknown) {
  return (
    isArtifactGenerationChanged(error) ||
    (error instanceof AtlasApiError &&
      error.appError?.recoverable_action === "reload_record")
  );
}

function matchesProgressionRead<Read extends ProgressionRead>(
  view: ProgressionView,
  read: Read,
): view is ProgressionResponse<Read["kind"]> {
  if (view.result.kind !== read.kind) return false;
  if (read.kind === "pool" && view.result.kind === "pool")
    return samePool(read.pool, view.result.pool);
  if (read.kind === "graph" && view.result.kind === "graph") {
    const received = view.result.subject;
    return (
      read.direction === view.result.direction &&
      read.offset === view.result.offset &&
      (read.scope ?? null) === (view.result.scope ?? null) &&
      received.kind === "record" &&
      received.record_key === view.record.navigation.record_key
    );
  }
  return true;
}

export function invalidProgressionResponse() {
  return new AtlasApiError(200, "Invalid progression response");
}

function samePool(request: ProgressionPoolId, response: ProgressionPoolId) {
  switch (request.kind) {
    case "ancestry":
      return response.kind === "ancestry" && response.trait_key === request.trait_key;
    case "access":
      return response.kind === "access" && response.access_pool === request.access_pool;
    case "heritage_feat_level":
      return (
        response.kind === request.kind &&
        response.trait_key === request.trait_key &&
        (response.level ?? null) === (request.level ?? null)
      );
    case "class_feat_level":
    case "native_ancestry_feat_level":
    case "archetype_feat_level":
      return (
        response.kind === request.kind &&
        (response.level ?? null) === (request.level ?? null)
      );
  }
}

export async function loadProgression<Read extends ProgressionRead>(
  recordKey: string,
  generation: string,
  read: Read,
  signal: AbortSignal,
  listPage = false,
) {
  const view = await getProgression(
    {
      record_key: recordKey,
      artifact_generation: generation,
      read,
      ...(listPage ? { list_page: true } : {}),
    },
    signal,
  );
  if (view.artifact_generation !== generation) throw changedGeneration();
  if (
    view.record.navigation.record_key !== recordKey ||
    !matchesProgressionRead(view, read)
  ) {
    throw invalidProgressionResponse();
  }
  return view;
}

export function progressionQuery<Read extends ProgressionRead>(
  recordKey: string,
  generation: string,
  read: Read,
  listPage = false,
) {
  return queryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: [
      "progression",
      generation,
      recordKey,
      read,
      ...(listPage ? ["list"] : []),
    ],
    queryFn: ({ signal }) =>
      loadProgression(recordKey, generation, read, signal, listPage),
    staleTime: Infinity,
    retry: false,
  });
}

export type ProgressionRecordRoot = Pick<
  RecordDetailView,
  "artifact_generation" | "selected"
> & {
  record: Pick<RecordDetailView["record"], "record_key" | "title" | "level">;
  progression: boolean;
};

export function recordProgressionRoot(detail: RecordDetailView): ProgressionRecordRoot {
  const { artifact_generation, selected, record, progression } = detail;
  const { record_key, title, level } = record;
  return {
    artifact_generation,
    selected,
    record: { record_key, title, level },
    progression: Boolean(progression),
  };
}

export function progressionOverviewQuery(
  recordKey: string,
  generation: string,
  workspace = false,
) {
  return progressionQuery(
    recordKey,
    generation,
    {
      kind: "overview",
      include_ancestry_evidence: true,
      ...(workspace ? { include_workspace_header: true } : {}),
    } as const,
    workspace,
  );
}

export function progressionGraphRootQuery(recordKey: string, generation: string) {
  return progressionQuery(recordKey, generation, { kind: "graph_root" });
}

export function progressionGraphIncomingQuery(recordKey: string, generation: string) {
  return progressionQuery(recordKey, generation, {
    kind: "graph",
    direction: "incoming",
    scope: "records",
    offset: 0,
  });
}

export function recordProgressionGraphRoot(
  detail: ProgressionRecordRoot,
  recordRoot: ProgressionGraphRootRead | undefined,
  incoming: ProgressionGraphPageView | undefined,
  incomingSettled: boolean,
) {
  return { kind: "record", detail, recordRoot, incoming, incomingSettled } as const;
}

export async function prepareRecordProgressionGraph(
  client: QueryClient,
  detail: ProgressionRecordRoot,
) {
  const { selected, artifact_generation: generation } = detail;
  const [recordRoot, incoming] = await Promise.all([
    client.fetchQuery(progressionGraphRootQuery(selected.record_key, generation)),
    detail.progression
      ? client.fetchQuery(
          progressionGraphIncomingQuery(selected.record_key, generation),
        )
      : undefined,
  ]);
  return recordProgressionGraphRoot(
    detail,
    recordRoot,
    incoming?.result.page,
    !!incoming,
  );
}

export function progressionConnectionsQuery(
  client: QueryClient,
  recordKey: string,
  generation: string,
  direction: ProgressionPathDirection,
  scope?: ProgressionConnectionScope,
  listPage = false,
) {
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: [
      "progression",
      generation,
      recordKey,
      "connections",
      direction,
      scope,
      ...(listPage ? ["list"] : []),
    ],
    initialPageParam: 0,
    getNextPageParam: (page: ProgressionGraphPageView) => page.next_offset ?? undefined,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam }) => {
      const { result, companion_acquisition } = await client.fetchQuery(
        progressionQuery(recordKey, generation, {
          kind: "graph",
          direction,
          scope,
          offset: pageParam,
        }),
      );
      return { ...result.page, companionAcquisition: companion_acquisition ?? [] };
    },
  });
}

const recordConnectionSections = [
  { direction: "incoming", scope: "declared_grants", heading: "Granted by" },
  { direction: "outgoing", scope: "declared_grants", heading: "Grants" },
  { direction: "outgoing", scope: "skill_grants", heading: "Skill training" },
  { direction: "outgoing", scope: "companion_access", heading: "Companion access" },
] as const;

export function progressionConnectionSections(
  family: ProgressionFamilyView | undefined,
) {
  return family?.kind === "other" || family?.kind === "archetype"
    ? ([
        { direction: "incoming", scope: "native_ancestry", heading: "Ancestry access" },
        ...recordConnectionSections,
      ] as const)
    : recordConnectionSections;
}

export function progressionListQueries(
  recordKey: string,
  generation: string,
  workspace: boolean,
): {
  overview: ReturnType<typeof progressionOverviewQuery>;
  family: ReturnType<typeof progressionQuery<{ kind: "family" }>>;
} {
  return {
    overview: progressionOverviewQuery(recordKey, generation, workspace),
    family: progressionQuery(recordKey, generation, { kind: "family" }),
  };
}

export function progressionAccessQuery(
  recordKey: string,
  generation: string,
  pool?: ProgressionPoolId,
  listPage = false,
) {
  const read = pool
    ? ({ kind: "pool", pool } as const)
    : ({ kind: "access_providers" } as const);
  const queryKey = [
    "progression",
    generation,
    recordKey,
    "pages",
    read,
    ...(listPage ? ["list"] : []),
  ];
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey,
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result, companion_acquisition } = await loadProgression(
        recordKey,
        generation,
        { ...read, offset: pageParam },
        signal,
        listPage,
      );
      const page =
        result.kind === "pool"
          ? result.contents.kind === "access"
            ? result.contents.page
            : undefined
          : result.page;
      if (!page) throw invalidProgressionResponse();
      return {
        page,
        companionAcquisition: companion_acquisition ?? [],
        queryKey,
      };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

export function progressionLevel(pool?: ProgressionPoolId) {
  switch (pool?.kind) {
    case "heritage_feat_level":
    case "class_feat_level":
    case "native_ancestry_feat_level":
    case "archetype_feat_level":
      return pool.level ?? null;
  }
}

export function featPoolLevels(pool: ProgressionFeatPoolView): (number | null)[] {
  return pool.groups.map(progressionLevel).filter((level) => level !== undefined);
}

function selectedFeatPool(
  pool: ProgressionFeatPoolView,
  rememberedLevel?: number | null,
) {
  return (
    pool.groups.find((group) => progressionLevel(group) === rememberedLevel) ??
    pool.groups[0]
  );
}

type ArchetypeLevelPool = Extract<ProgressionPoolId, { kind: "archetype_feat_level" }>;

type RecordListSection =
  | { kind: "class"; family: Extract<ProgressionFamilyView, { kind: "class" }> }
  | { kind: "ancestry"; family: Extract<ProgressionFamilyView, { kind: "ancestry" }> }
  | { kind: "heritage"; family: Extract<ProgressionFamilyView, { kind: "heritage" }> }
  | {
      kind: "heritage-feats";
      trait: string;
      title: string;
      levels: (number | null)[];
      pool?: ProgressionPoolId;
    }
  | { kind: "archetype-feats"; pools: ArchetypeLevelPool[] }
  | { kind: "access-pool"; pool: ProgressionAccessPoolView; title: string }
  | {
      kind: "connection";
      direction: ProgressionPathDirection;
      scope?: ProgressionConnectionScope;
      heading?: string;
    }
  | {
      kind:
        | "prerequisites"
        | "available-through"
        | "required-by"
        | "ancestry-access"
        | "embedded-pools";
    };

export function progressionListSelection(
  family: ProgressionFamilyView | undefined,
  overview: ProgressionOverview["result"] | undefined,
  level: ProgressionFeatLevel | undefined,
  heritageLevels?: Readonly<Record<string, ProgressionFeatLevel>>,
) {
  const sections: RecordListSection[] = [];
  const offeredPools =
    family?.kind === "archetype"
      ? family.feat_pool.groups.filter((pool) => pool.kind === "archetype_feat_level")
      : [];
  const offeredLevels = offeredPools.map((pool) => pool.level);
  if (!overview) return { sections, offeredLevels };

  const {
    access_pools,
    ancestry_feat_pools,
    available_through,
    prerequisites,
    required_by,
  } = overview;
  if (family?.kind === "class" || family?.kind === "ancestry") {
    const pool = selectedFeatPool(family.feat_pool, level);
    if (family.kind === "class") sections.push({ kind: "class", family, pool });
    else sections.push({ kind: "ancestry", family, pool });
  } else if (family?.kind === "heritage") {
    sections.push({ kind: "heritage", family });
  }
  if (prerequisites.length) sections.push({ kind: "prerequisites" });
  const available = [
    available_through.access_providers,
    available_through.ancestry_routes,
  ].some((page) => page.entries.length > 0 || page.next_offset != null);
  if (family && available) sections.push({ kind: "available-through" });

  const isEntryPool = ({ kind }: ProgressionAccessPoolView) =>
    kind === "class_archetype_entries" || kind === "class_archetype_dedication";
  const addAccessPool = (pool: ProgressionAccessPoolView) =>
    sections.push({
      kind: "access-pool",
      pool,
      title:
        family?.kind === "archetype" && pool.kind === "fixed_grants"
          ? "Granted by the dedication"
          : pool.label,
    });
  if (family?.kind === "archetype") {
    access_pools.filter(isEntryPool).forEach(addAccessPool);
    if (offeredPools.length)
      sections.push({ kind: "archetype-feats", pools: offeredPools });
  }
  if (
    offeredLevels.length ||
    required_by.entries.length ||
    required_by.next_offset != null
  ) {
    sections.push({ kind: "required-by" });
  }
  if (family?.kind === "heritage" && family.versatile) {
    for (const pool of family.feat_pools) {
      sections.push({
        kind: "heritage-feats",
        trait: pool.key,
        title: pool.label,
        levels: featPoolLevels(pool),
        pool: selectedFeatPool(pool, heritageLevels?.[pool.key]),
      });
    }
  } else if (ancestry_feat_pools.length) {
    sections.push({ kind: "ancestry-access" });
  }
  if (family) {
    for (const pool of access_pools) {
      if (
        family.kind === "class" &&
        (pool.kind === "class_feats" || pool.kind === "class_features")
      )
        continue;
      if (
        family.kind === "archetype" &&
        (pool.kind === "archetype_feats" || isEntryPool(pool))
      )
        continue;
      addAccessPool(pool);
    }
    sections.push(
      ...progressionConnectionSections(family).map((connection): RecordListSection => ({
        kind: "connection",
        ...connection,
      })),
    );
  } else {
    if (access_pools.length) sections.push({ kind: "embedded-pools" });
    if (available) sections.push({ kind: "available-through" });
    for (const direction of ["incoming", "outgoing"] as const) {
      sections.push({ kind: "connection", direction });
    }
  }
  return { sections: [...sections, ...feats], offeredLevels };
}

export function progressionFeatGroupsQuery(
  recordKey: string,
  generation: string,
  offeredPools: readonly ArchetypeLevelPool[],
  selectedLevel?: number | null,
) {
  const selected = offeredPools.find(({ level }) => level === selectedLevel);
  return infiniteQueryOptions({
    queryKey: [
      "progression",
      generation,
      recordKey,
      "archetype-feat-groups",
      selected ?? null,
    ],
    meta: boundReferenceMeta(generation),
    initialPageParam: null as number | null,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      if (selected) {
        const result = await client.fetchInfiniteQuery(
          progressionAccessQuery(recordKey, generation, selected),
        );
        signal.throwIfAborted();
        return {
          groups: [{ pool: selected, first: result.pages[0] }],
          allLevels: false,
          nextAfterLevel: undefined as number | undefined,
        };
      }
      const view = await loadProgression(
        recordKey,
        generation,
        { kind: "archetype_feat_groups", after_level: pageParam },
        signal,
      );
      const { result } = view;
      const remaining = offeredPools.filter(
        ({ level }) => pageParam == null || level > pageParam,
      );
      if (
        (result.after_level ?? null) !== pageParam ||
        result.groups.length > remaining.length ||
        result.groups.some(({ pool }, index) => !samePool(remaining[index], pool)) ||
        (result.next_after_level ?? null) !==
          (result.groups.length < remaining.length
            ? (progressionLevel(result.groups[result.groups.length - 1]?.pool) ?? null)
            : null) ||
        (remaining.length > 0 && result.groups.length === 0)
      )
        throw invalidProgressionResponse();
      return {
        groups: result.groups.map(({ page, companion_capabilities }, index) => ({
          pool: remaining[index],
          first: {
            page,
            companionAcquisition: (view.companion_acquisition ?? []).filter(
              ({ capability }) => companion_capabilities.includes(capability),
            ),
          },
        })),
        allLevels: true,
        nextAfterLevel: result.next_after_level ?? undefined,
      };
    },
    getNextPageParam: ({ nextAfterLevel }) => nextAfterLevel,
  });
}

type ProgressionResultsRead =
  | { kind: "required_by"; exclude_archetype_offers?: true }
  | { kind: "ancestry_routes" }
  | { kind: "pool"; pool: { kind: "ancestry"; trait_key: string } };

export function progressionResultsQuery(
  recordKey: string,
  generation: string,
  read: ProgressionResultsRead,
  listPage = false,
) {
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: [
      "progression",
      generation,
      recordKey,
      "pages",
      read,
      ...(listPage ? ["list"] : []),
    ],
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result, companion_acquisition } = await loadProgression(
        recordKey,
        generation,
        {
          ...read,
          offset: pageParam,
          ...(read.kind === "ancestry_routes"
            ? { include_ancestry_evidence: true }
            : {}),
        },
        signal,
        listPage,
      );
      const page =
        result.kind === "pool"
          ? result.contents.kind === "ancestry"
            ? result.contents.page
            : undefined
          : result.page;
      if (!page) throw invalidProgressionResponse();
      return { page, companionAcquisition: companion_acquisition ?? [] };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

export function archetypeAdditionalDependentsQuery(
  recordKey: string,
  generation: string,
) {
  return progressionResultsQuery(
    recordKey,
    generation,
    {
      kind: "required_by",
      exclude_archetype_offers: true,
    },
    true,
  );
}

export async function prepareProgressionList(
  client: QueryClient,
  recordKey: string,
  generation: string,
  rememberedLevel?: ProgressionFeatLevel,
  heritageLevels?: Readonly<Record<string, ProgressionFeatLevel>>,
) {
  const queries = progressionListQueries(recordKey, generation, true);
  const [familyView, overview] = await Promise.all([
    client.fetchQuery(queries.family),
    client.fetchQuery(queries.overview),
  ]);
  const selection = progressionListSelection(
    familyView.result.contents,
    overview.result,
    rememberedLevel,
    heritageLevels,
  );
  const required: Promise<unknown>[] = [];
  for (const section of selection.sections) {
    switch (section.kind) {
      case "archetype-feats":
        required.push(
          client.fetchInfiniteQuery(
            archetypeAdditionalDependentsQuery(recordKey, generation),
          ),
          client.fetchInfiniteQuery(
            archetypeFeatGroupsQuery(
              client,
              recordKey,
              generation,
              section.pools,
              rememberedLevel ?? null,
            ),
          ),
        );
        break;
      case "class":
      case "ancestry":
      case "heritage-feats":
        if (section.pool) {
          required.push(
            client.fetchInfiniteQuery(
              progressionAccessQuery(recordKey, generation, section.pool),
            ),
          );
        }
        break;
      case "connection":
        void client.prefetchInfiniteQuery(
          progressionConnectionsQuery(
            client,
            recordKey,
            generation,
            section.direction,
            section.scope,
          ),
        );
        break;
    }
  }
  for (const section of selection.sections) {
    if (section.kind !== "connection") continue;
    void client.prefetchInfiniteQuery(
      progressionConnectionsQuery(
        client,
        recordKey,
        generation,
        section.direction,
        section.scope,
        true,
      ),
    );
  }
  await Promise.all(required);
}

export type RequirementOverview = Extract<
  ProgressionSubjectResult,
  { kind: "overview" }
>;

export function requirementOverviewQuery(key: string, generation: string) {
  return queryOptions({
    queryKey: ["progression-subject", generation, key],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const view = await getProgressionSubject(
        { key, artifact_generation: generation, read: { kind: "overview" } },
        signal,
      );
      if (view.artifact_generation !== generation) throw changedGeneration();
      if (
        view.key !== key ||
        view.result.kind !== "overview" ||
        view.result.node.subject.kind !== "requirement" ||
        view.result.node.subject.key !== key
      )
        throw invalidProgressionResponse();
      return view.result;
    },
  });
}

export function requirementConnectionsQuery(
  key: string,
  generation: string,
  direction: ProgressionPathDirection,
  offset: number,
) {
  return queryOptions({
    queryKey: ["progression-subject", generation, key, direction, offset],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const view = await getProgressionSubject(
        {
          key,
          artifact_generation: generation,
          read: { kind: "connections", direction, offset },
        },
        signal,
      );
      if (view.artifact_generation !== generation) throw changedGeneration();
      if (
        view.key !== key ||
        view.result.kind !== "connections" ||
        view.result.direction !== direction ||
        view.result.offset !== offset ||
        (view.result.page.next_offset != null && view.result.page.next_offset <= offset)
      )
        throw invalidProgressionResponse();
      return {
        result: {
          kind: "graph",
          subject: { kind: "requirement", key },
          direction,
          offset,
          page: view.result.page,
        } satisfies Extract<ProgressionView["result"], { kind: "graph" }>,
      };
    },
  });
}

export function relatedRecordQueryOptions(
  selection: RecordNavigationView,
  generation: string,
) {
  return queryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: ["related", selection, generation],
    staleTime: Infinity,
    retryOnMount: false,
    queryFn: ({ signal }) =>
      getRelatedRecords({ selection, artifact_generation: generation }, signal),
  });
}

export async function prepareProgression(
  client: QueryClient,
  selection: RecordNavigationView,
  generation: string,
) {
  const overview = progressionOverviewQuery(selection.record_key, generation);
  const related = relatedRecordQueryOptions(selection, generation);
  const overviewRequest = client.fetchQuery(overview);
  const relatedRequest = client.fetchQuery(related);
  const cache = client.getQueryCache();
  const queries = [overview.queryKey, related.queryKey].map((queryKey) =>
    cache.find({ queryKey, exact: true }),
  );
  const [result, tabs] = await Promise.allSettled([overviewRequest, relatedRequest]);
  const rejections = [result, tabs].flatMap((entry) =>
    entry.status === "rejected" ? [entry.reason as unknown] : [],
  );
  const reload = rejections.find(progressionNeedsReload);
  if (reload) throw reload;
  if (
    rejections.some(isCancelledError) ||
    queries.some((query) => !query || cache.get(query.queryHash) !== query)
  ) {
    throw new CancelledError();
  }
  if (tabs.status === "fulfilled" && tabs.value.artifact_generation !== generation) {
    throw changedGeneration();
  }
  // Explore already renders ordinary Related errors alongside independent tabs.
  if (result.status === "rejected") throw result.reason;
}

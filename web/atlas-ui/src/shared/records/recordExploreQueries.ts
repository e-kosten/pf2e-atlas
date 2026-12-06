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
  ProgressionFamilyView,
  ProgressionPoolId,
  ProgressionPathDirection,
  ProgressionSubjectResult,
  ProgressionRead,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";

type ProgressionReadKind = ProgressionRead["kind"];

type ProgressionResponse<Kind extends ProgressionReadKind> = ProgressionView & {
  result: Extract<ProgressionView["result"], { kind: Kind }>;
};

export type ProgressionOverview = ProgressionResponse<"overview">;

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
      (read.subject.kind === "record"
        ? received.kind === "record" && read.subject.record_key === received.record_key
        : received.kind === "requirement" && read.subject.key === received.key)
    );
  }
  if (read.kind === "paths" && view.result.kind === "paths")
    return read.direction === view.result.direction;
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
) {
  const view = await getProgression(
    { record_key: recordKey, artifact_generation: generation, read },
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
) {
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, recordKey, read],
    queryFn: ({ signal }) => loadProgression(recordKey, generation, read, signal),
    staleTime: Infinity,
    retry: false,
  });
}

export function progressionAccessQuery(
  recordKey: string,
  generation: string,
  pool?: ProgressionPoolId,
) {
  const read = pool
    ? ({ kind: "pool", pool } as const)
    : ({ kind: "access_providers" } as const);
  return infiniteQueryOptions({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, recordKey, "pages", read],
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result, companion_acquisition } = await loadProgression(
        recordKey,
        generation,
        { ...read, offset: pageParam },
        signal,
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
        featLevel: progressionLevel(pool),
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

export type HeritageFeatPool = {
  kind: "heritage_pool";
  trait_key: string;
  feat_levels: (number | null)[];
};
type FeatLevelFamily = ProgressionFamilyView | HeritageFeatPool;

export function familyFeatLevels(family: FeatLevelFamily): (number | null)[] {
  switch (family.kind) {
    case "class":
    case "ancestry":
    case "heritage_pool":
      return family.feat_levels;
    default:
      return [];
  }
}

export function familyFeatPool(
  family: FeatLevelFamily,
  rememberedLevel?: number | null,
): ProgressionPoolId | undefined {
  const levels = familyFeatLevels(family);
  const level =
    rememberedLevel !== undefined && levels.includes(rememberedLevel)
      ? rememberedLevel
      : levels[0];
  if (level === undefined) return;
  switch (family.kind) {
    case "class":
      return { kind: "class_feat_level", level };
    case "ancestry":
      return { kind: "native_ancestry_feat_level", level };
    case "heritage_pool":
      return { kind: "heritage_feat_level", trait_key: family.trait_key, level };
  }
}

export function archetypeFeatGroupsQuery(
  client: QueryClient,
  recordKey: string,
  generation: string,
  offeredLevels: readonly number[],
  selectedLevel?: number | null,
) {
  const allLevels = selectedLevel == null || !offeredLevels.includes(selectedLevel);
  const levels = allLevels ? offeredLevels : [selectedLevel];
  return queryOptions({
    queryKey: [
      "progression",
      generation,
      recordKey,
      "archetype-feat-groups",
      allLevels,
      levels,
    ],
    meta: referenceQueryMeta,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const groups = await Promise.all(
        levels.map(async (level) => {
          const pool = { kind: "archetype_feat_level", level } as const;
          const result = await client.fetchInfiniteQuery(
            progressionAccessQuery(recordKey, generation, pool),
          );
          return { pool, first: result.pages[0] };
        }),
      );
      signal.throwIfAborted();
      return { groups, allLevels };
    },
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
) {
  return infiniteQueryOptions({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, recordKey, "pages", read],
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result, companion_acquisition } = await loadProgression(
        recordKey,
        generation,
        { ...read, offset: pageParam },
        signal,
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

export function progressionListQuery(
  client: QueryClient,
  recordKey: string,
  generation: string,
  rememberedLevel?: number | null,
  heritageLevels?: Readonly<Record<string, number | null>>,
) {
  return queryOptions({
    queryKey: [
      "progression",
      generation,
      recordKey,
      "list-ready",
      rememberedLevel === undefined ? "default" : rememberedLevel,
      heritageLevels,
    ],
    meta: referenceQueryMeta,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const [overview, familyView] = await Promise.all([
        client.fetchQuery(
          progressionQuery(recordKey, generation, { kind: "overview" }),
        ),
        client.fetchQuery(progressionQuery(recordKey, generation, { kind: "family" })),
      ]);
      signal.throwIfAborted();
      const family = familyView.result.contents;
      const levelPool = familyFeatPool(family, rememberedLevel);
      const additionalDependents =
        family.kind === "archetype" && family.offered_levels.length > 0;
      const [dependents] = await Promise.all([
        additionalDependents
          ? client.fetchInfiniteQuery(
              progressionResultsQuery(recordKey, generation, {
                kind: "required_by",
                exclude_archetype_offers: true,
              }),
            )
          : undefined,
        additionalDependents
          ? client.fetchQuery(
              archetypeFeatGroupsQuery(
                client,
                recordKey,
                generation,
                family.offered_levels,
                rememberedLevel,
              ),
            )
          : levelPool
            ? client.fetchInfiniteQuery(
                progressionAccessQuery(recordKey, generation, levelPool),
              )
            : undefined,
        ...(family.kind === "heritage" && family.versatile
          ? family.access_evidence.flatMap(({ trait_key, feat_levels }) => {
              const pool = familyFeatPool(
                { kind: "heritage_pool", trait_key, feat_levels },
                heritageLevels?.[trait_key],
              );
              return pool
                ? [
                    client.fetchInfiniteQuery(
                      progressionAccessQuery(recordKey, generation, pool),
                    ),
                  ]
                : [];
            })
          : []),
      ]);
      signal.throwIfAborted();
      return { overview, family, additionalDependents: dependents?.pages[0]?.page };
    },
  });
}

export type RequirementOverview = Extract<
  ProgressionSubjectResult,
  { kind: "overview" }
>;

export function requirementOverviewQuery(key: string, generation: string) {
  return queryOptions({
    queryKey: ["progression-subject", generation, key],
    meta: referenceQueryMeta,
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
    meta: referenceQueryMeta,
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
    meta: referenceQueryMeta,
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
  const overview = progressionQuery(selection.record_key, generation, {
    kind: "overview",
  });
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
  if (
    rejections.some(isCancelledError) ||
    queries.some((query) => !query || cache.get(query.queryHash) !== query)
  ) {
    throw new CancelledError();
  }
  const reload = rejections.find(progressionNeedsReload);
  if (reload) throw reload;
  if (tabs.status === "fulfilled" && tabs.value.artifact_generation !== generation) {
    throw changedGeneration();
  }
  // Explore already renders ordinary Related errors alongside independent tabs.
  if (result.status === "rejected") throw result.reason;
}

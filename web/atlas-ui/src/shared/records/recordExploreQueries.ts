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
  ProgressionAccessEntryView,
  ProgressionConnectionScope,
  ProgressionFamilyDetails,
  ProgressionFamilyView,
  ProgressionFeatGroupPool,
  ProgressionFeatGroupSelection,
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
  rejectedReferenceGeneration,
  isArtifactGenerationChanged,
  boundReferenceMeta,
} from "../queries/referenceQueries";
import { type SectionKind, featSection } from "./progressionSections";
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

function validContinuation(page: { next_offset?: number | null }, offset = 0) {
  const next = page.next_offset;
  return next == null || (Number.isSafeInteger(next) && next > offset);
}

function matchesProgressionRead<Read extends ProgressionRead>(
  view: ProgressionView,
  read: Read,
): view is ProgressionResponse<Read["kind"]> {
  if (view.result.kind !== read.kind) return false;
  const expected =
    "include_entry_requirements" in read && read.include_entry_requirements
      ? "included"
      : "omitted";
  const matches = (page: { entries: ProgressionAccessEntryView[] }) =>
    page.entries.every(({ requirements }) => requirements?.kind === expected);
  const result = view.result;
  if (
    "page" in result &&
    !validContinuation(result.page, "offset" in read ? read.offset : 0)
  )
    return false;
  switch (result.kind) {
    case "overview":
    case "available_through": {
      const available = result.kind === "overview" ? result.available_through : result;
      if (
        !validContinuation(available.access_providers) ||
        !validContinuation(available.ancestry_routes) ||
        (result.kind === "overview" && !validContinuation(result.required_by))
      )
        return false;
      if (!matches(available.access_providers) || !matches(available.ancestry_routes))
        return false;
      return (
        result.kind !== "overview" ||
        !result.pool_preview ||
        (validContinuation(result.pool_preview.page) &&
          matches(result.pool_preview.page))
      );
    }
    case "access_providers":
    case "ancestry_routes":
      return matches(result.page);
    case "pool":
      return (
        read.kind === "pool" && samePool(read.pool, result.pool) && matches(result.page)
      );
    case "feat_groups":
      if (!result.page.groups.every(matches)) return false;
  }
  if (read.kind === "family" && view.result.kind === "family")
    return view.result.feat_pools.every(
      ({ selections }) => selections[0]?.kind === "any",
    );
  if (read.kind === "feat_groups" && view.result.kind === "feat_groups") {
    const { pool, selection, offset, page } = view.result;
    if (
      offset !== read.offset ||
      pool.kind !== read.pool.kind ||
      (pool.kind === "heritage" &&
        (read.pool.kind !== "heritage" || pool.trait_key !== read.pool.trait_key)) ||
      selection.kind !== read.selection.kind ||
      (selection.kind === "level" &&
        (read.selection.kind !== "level" || selection.level !== read.selection.level))
    )
      return false;
    const { groups, next_offset } = page;
    let count = 0;
    let previous = -1;
    for (const { level, entries } of groups) {
      // Unlisted is the last partition. A level may resume on the next page.
      const order = level ?? Infinity;
      if (order <= previous || !entries.length) return false;
      if (selection.kind === "level" && level !== selection.level) return false;
      if (selection.kind === "unlisted" && level !== null) return false;
      count += entries.length;
      previous = order;
    }
    return next_offset == null || (count > 0 && next_offset === read.offset + count);
  }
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
  }
}

function includePrerequisiteBranches(read: ProgressionRead, listPage: boolean) {
  return (
    read.kind === "graph_root" ||
    (listPage && (read.kind === "overview" || read.kind === "prerequisites"))
  );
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
      ...(includePrerequisiteBranches(read, listPage)
        ? { include_prerequisite_branches: true }
        : {}),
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
      ...(includePrerequisiteBranches(read, listPage) ? ["branches"] : []),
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
  record: Pick<RecordDetailView["record"], "record_key" | "title" | "level"> &
    Pick<import("../../generated/atlas").ProgressionRecordView, "identity">;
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

export function progressionOverviewQuery(recordKey: string, generation: string) {
  return progressionQuery(
    recordKey,
    generation,
    {
      kind: "overview",
      include_ancestry_evidence: true,
      include_workspace_header: true,
    } as const,
    true,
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
  scope: ProgressionConnectionScope,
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
      "list",
    ],
    initialPageParam: 0,
    getNextPageParam: (page: ProgressionGraphPageView) => page.next_offset ?? undefined,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam }) => {
      const { result } = await client.fetchQuery(
        progressionQuery(
          recordKey,
          generation,
          {
            kind: "graph",
            direction,
            scope,
            offset: pageParam,
          },
          true,
        ),
      );
      return result.page;
    },
  });
}

const recordConnectionSections = [
  {
    direction: "incoming",
    scope: "companion_access",
    sectionKey: "companion_sources",
  },
  {
    direction: "incoming",
    scope: "declared_grants",
    sectionKey: "granted_by",
  },
  {
    direction: "outgoing",
    scope: "companion_access",
    sectionKey: "companion_access",
  },
  {
    direction: "outgoing",
    scope: "declared_grants",
    sectionKey: "declared_grants",
  },
  { direction: "incoming", scope: "outcomes", sectionKey: "conditional_grants" },
  { direction: "outgoing", scope: "outcomes", sectionKey: "outcomes" },
] as const;

function progressionConnectionSections(family: ProgressionFamilyDetails) {
  return family.kind === "other" || family.kind === "archetype"
    ? ([
        {
          direction: "incoming",
          scope: "native_ancestry",
          sectionKey: "native_ancestry",
        },
        ...recordConnectionSections,
      ] as const)
    : recordConnectionSections;
}

export function progressionListQueries(
  recordKey: string,
  generation: string,
): {
  overview: ReturnType<typeof progressionOverviewQuery>;
  family: ReturnType<typeof progressionQuery<{ kind: "family" }>>;
} {
  return {
    overview: progressionOverviewQuery(recordKey, generation),
    family: progressionQuery(recordKey, generation, { kind: "family" }),
  };
}

export function selectionLevel(
  selection: ProgressionFeatGroupSelection,
): ProgressionFeatLevel {
  switch (selection.kind) {
    case "any":
      return "any";
    case "level":
      return selection.level;
    case "unlisted":
      return null;
  }
}

export function progressionAccessQuery(
  recordKey: string,
  generation: string,
  source:
    ProgressionPoolId | "ancestry_routes" | "access_providers" = "access_providers",
  includeEntryRequirements = false,
) {
  const read = {
    ...(source === "ancestry_routes"
      ? ({ kind: source, include_ancestry_evidence: true } as const)
      : source === "access_providers"
        ? ({ kind: source } as const)
        : ({ kind: "pool", pool: source } as const)),
    ...(includeEntryRequirements ? { include_entry_requirements: true } : {}),
  };
  const queryKey = ["progression", generation, recordKey, "pages", read, "list"];
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey,
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await loadProgression(
        recordKey,
        generation,
        { ...read, offset: pageParam },
        signal,
        true,
      );
      return {
        page: result.page,
        queryKey,
      };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

type FeatSection = {
  kind: "feats";
  title: string;
  pickerLabel: string;
  pool: ProgressionFeatGroupPool;
  selections: readonly ProgressionFeatGroupSelection[];
  selection: ProgressionFeatGroupSelection;
};

type RecordListSection =
  | { kind: "class"; family: Extract<ProgressionFamilyDetails, { kind: "class" }> }
  | {
      kind: "ancestry";
      family: Extract<ProgressionFamilyDetails, { kind: "ancestry" }>;
    }
  | {
      kind: "heritage";
      family: Extract<ProgressionFamilyDetails, { kind: "heritage" }>;
    }
  | FeatSection
  | { kind: "access-pool"; pool: ProgressionAccessPoolView; title: string }
  | {
      kind: "connection";
      direction: ProgressionPathDirection;
      scope: ProgressionConnectionScope;
      sectionKey: SectionKind;
    }
  | {
      kind: "prerequisites" | "available-through" | "required-by" | "ancestry-access";
    };

export function progressionListSelection(
  view: ProgressionFamilyView | undefined,
  overview: ProgressionOverview["result"] | undefined,
  level: ProgressionFeatLevel | undefined,
  heritageLevels?: Readonly<Record<string, ProgressionFeatLevel>>,
) {
  const sections: RecordListSection[] = [];
  const family = view?.details;
  const feats: FeatSection[] = [];
  for (const { pool, selections, level_kind, label } of view?.feat_pools ?? []) {
    const remembered =
      pool.kind === "heritage" ? heritageLevels?.[pool.trait_key] : level;
    const selection =
      selections.find((item) => selectionLevel(item) === remembered) ?? selections[0];
    feats.push({
      kind: "feats",
      title: featSection(pool, label).title,
      pickerLabel:
        level_kind === "offered" ? "Offered feat level" : `${label} feat level`,
      pool,
      selections,
      selection,
    });
  }
  const additionalDependents = feats.some(({ pool }) => pool.kind === "archetype");
  if (!overview || !family) return { sections, additionalDependents };

  const {
    access_pools,
    ancestry_feat_pools,
    available_through,
    prerequisites,
    required_by,
  } = overview;
  if (family.kind === "class") {
    sections.push({ kind: "class", family });
  } else if (family.kind === "ancestry") {
    sections.push({ kind: "ancestry", family });
  } else if (family.kind === "heritage") {
    sections.push({ kind: "heritage", family });
  }
  if (prerequisites.length) sections.push({ kind: "prerequisites" });
  const available = [
    available_through.access_providers,
    available_through.ancestry_routes,
  ].some((page) => page.entries.length > 0 || page.next_offset != null);
  if (available) sections.push({ kind: "available-through" });

  const isEntryPool = ({ kind }: ProgressionAccessPoolView) =>
    kind === "class_archetype_entries" || kind === "class_archetype_dedication";
  const addAccessPool = (pool: ProgressionAccessPoolView) =>
    sections.push({
      kind: "access-pool",
      pool,
      title:
        family.kind === "archetype" && pool.kind === "fixed_grants"
          ? "Granted by the dedication"
          : pool.label,
    });
  if (family.kind === "archetype") {
    access_pools.filter(isEntryPool).forEach(addAccessPool);
  }
  if (
    additionalDependents ||
    required_by.entries.length ||
    required_by.next_offset != null
  ) {
    sections.push({ kind: "required-by" });
  }
  if (ancestry_feat_pools.length && !(family.kind === "heritage" && family.versatile)) {
    sections.push({ kind: "ancestry-access" });
  }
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
  return { sections: [...sections, ...feats], additionalDependents };
}

export function progressionFeatGroupsQuery(
  recordKey: string,
  generation: string,
  pool: ProgressionFeatGroupPool,
  selection: ProgressionFeatGroupSelection,
  includeEntryRequirements = false,
) {
  const detail = includeEntryRequirements ? { include_entry_requirements: true } : {};
  const queryKey = [
    "progression",
    generation,
    recordKey,
    "feat-groups",
    pool,
    selection,
    ...(includeEntryRequirements ? [detail] : []),
  ];
  return infiniteQueryOptions({
    queryKey,
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    initialPageParam: 0,
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await loadProgression(
        recordKey,
        generation,
        { kind: "feat_groups", pool, selection, offset: pageParam, ...detail },
        signal,
        true,
      );
      return {
        page: result.page,
        level: selectionLevel(selection),
        queryKey,
      };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

type ProgressionResultsRead = {
  kind: "required_by";
  exclude_archetype_offers?: boolean;
};

export function progressionResultsQuery(
  recordKey: string,
  generation: string,
  read: ProgressionResultsRead,
) {
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: ["progression", generation, recordKey, "pages", read, "list"],
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await loadProgression(
        recordKey,
        generation,
        {
          ...read,
          offset: pageParam,
        },
        signal,
        true,
      );
      return { page: result.page };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

export function archetypeAdditionalDependentsQuery(
  recordKey: string,
  generation: string,
) {
  return progressionResultsQuery(recordKey, generation, {
    kind: "required_by",
    exclude_archetype_offers: true,
  });
}

export async function prepareProgressionList(
  client: QueryClient,
  recordKey: string,
  generation: string,
  rememberedLevel?: ProgressionFeatLevel,
  heritageLevels?: Readonly<Record<string, ProgressionFeatLevel>>,
) {
  const queries = progressionListQueries(recordKey, generation);
  const cache = client.getQueryCache();
  const critical = new Set<ReturnType<typeof cache.find>>();
  function track(key: readonly unknown[]) {
    critical.add(cache.find({ queryKey: key, exact: true }));
  }
  function validate() {
    const rejected = rejectedReferenceGeneration(client, generation);
    if (rejected) throw rejected;
    for (const query of critical)
      if (!query || cache.get(query.queryHash) !== query) throw new CancelledError();
  }
  const core = Promise.all([
    client.fetchQuery(queries.family),
    client.fetchQuery(queries.overview),
  ]);
  track(queries.family.queryKey);
  track(queries.overview.queryKey);
  const [familyView, overview] = await core;
  validate();
  const selection = progressionListSelection(
    familyView.result,
    overview.result,
    rememberedLevel,
    heritageLevels,
  );
  const required: Promise<unknown>[] = [];
  for (const section of selection.sections) {
    if (section.kind !== "feats") continue;
    const options = progressionFeatGroupsQuery(
      recordKey,
      generation,
      section.pool,
      section.selection,
    );
    required.push(client.fetchInfiniteQuery(options));
    track(options.queryKey);
  }
  if (selection.additionalDependents) {
    const options = archetypeAdditionalDependentsQuery(recordKey, generation);
    required.push(client.fetchInfiniteQuery(options));
    track(options.queryKey);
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
      ),
    );
  }
  await Promise.all(required);
  validate();
  return validate;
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
        view.result.node.subject.key !== key ||
        !validContinuation(view.result.incoming) ||
        !validContinuation(view.result.outgoing)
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
        !validContinuation(view.result.page, offset)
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
  const overviewRequest = prepareProgressionList(
    client,
    selection.record_key,
    generation,
  );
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
  result.value();
}

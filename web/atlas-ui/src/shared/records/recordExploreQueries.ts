import type { ProgressionTarget } from "../../app/progressionLocation";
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
  ProgressionAccessOccurrenceView,
  ProgressionAccessPoolView,
  ProgressionAccessPageView,
  ProgressionChoiceSourcesView,
  ProgressionChoiceSourceView,
  ProgressionLinkView,
  ProgressionSubjectRead,
  ProgressionSubjectResponse,
  ProgressionAccessEntryView,
  ProgressionConnectionScope,
  ProgressionFamilyDetails,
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
import type { SectionKind } from "./progressionSections";

type ProgressionReadKind = ProgressionRead["kind"];

type ProgressionResponse<Kind extends ProgressionReadKind> = ProgressionView & {
  result: Extract<
    ProgressionView["result"],
    { kind: Kind extends "contribution" ? "graph" : Kind }
  >;
};

export type ProgressionOverview = ProgressionResponse<"overview">;
export type ProgressionContributionRead = ProgressionResponse<"contribution">;
export type ProgressionGraphRootRead = ProgressionResponse<"graph_root">;

export function changedGeneration() {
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

export function validContinuation(page: { next_offset?: number | null }, offset = 0) {
  const next = page.next_offset;
  return next == null || (Number.isSafeInteger(next) && next > offset);
}

type Step = NonNullable<ProgressionAccessPageView["step"]>;

function sameOffer(expected: Step | undefined, actual: Step | undefined) {
  if (!expected || !actual) return expected === actual;
  return (
    expected.offer === actual.offer &&
    expected.pool === actual.pool &&
    expected.provider === actual.provider &&
    expected.purpose === actual.purpose &&
    !!expected.scheduled === !!actual.scheduled &&
    expected.scheduled?.archetype === actual.scheduled?.archetype &&
    !!expected.independent === !!actual.independent
  );
}

function validDestination(
  link: ProgressionLinkView,
  provider?: string,
  selectedProvider?: string,
) {
  const { step, subject, role, visit_scope } = link;
  if (!link.witness || subject.kind === "record" || !subject.key) return false;
  if (subject.kind === "choice" ? role !== "decision" : role !== "pool") return false;
  if (
    provider &&
    (!step || (step.provider !== provider && step.provider !== selectedProvider))
  )
    return false;
  if (
    step &&
    (!step.pool || !step.purpose || Boolean(step.offer) !== Boolean(step.provider))
  )
    return false;
  return (
    !!visit_scope ||
    (subject.kind === "requirement" && !!step && link.option_count == null) ||
    (subject.kind === "choice" && !!step?.offer && link.witness === step.offer)
  );
}

function matchesProgressionRead<Read extends ProgressionRead>(
  view: ProgressionView,
  read: Read,
  initialProvider?: string,
): view is ProgressionResponse<Read["kind"]> {
  if (read.kind === "contribution") {
    const result = view.result;
    const provider = view.record.navigation.record_key;
    if (
      result.kind !== "graph" ||
      result.direction !== "outgoing" ||
      result.scope !== "outcomes" ||
      result.offset !== 0 ||
      result.subject.kind !== "record" ||
      result.subject.record_key !== provider ||
      result.page.next_offset != null
    )
      return false;
    const { links } = result.page;
    const group = links[0]?.contribution?.group_id;
    const decision = links[0]?.contribution?.decision_id;
    return (
      !!group?.trim() &&
      !!decision?.trim() &&
      links.some(
        (l) =>
          l.neighbor.subject.kind === "record" &&
          l.neighbor.subject.record_key === read.target,
      ) &&
      links.every(
        ({ contribution: c, route, neighbor }) =>
          c?.group_id === group &&
          c.role === read.role &&
          c.decision_id === decision &&
          c.decision_field === read.decision &&
          !!route.id &&
          c.provider.subject.kind === "record" &&
          c.provider.subject.record_key === provider &&
          c.input.subject.kind === "record" &&
          c.input.subject.record_key === read.contributor &&
          route.kind === "effect" &&
          route.outcome.effect.kind === "receive" &&
          neighbor.subject.kind === "record" &&
          route.outcome.effect.value.target === neighbor.subject.record_key &&
          route.outcome.selection === (read.role === "offers" ? "named" : "automatic"),
      )
    );
  }
  if (view.result.kind !== read.kind) return false;
  if (view.result.kind === "search_matches") {
    const { actions, page } = view.result;
    const key = view.record.navigation.record_key;
    return (
      read.kind === "search_matches" &&
      page.number === read.number &&
      page.count === actions.length &&
      actions.length > 0 &&
      actions.length <= page.size &&
      actions.every(
        (action) =>
          (action.direction === "incoming" ? action.provider : action.target) === key,
      )
    );
  }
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
        !validRecordSources(view.record.navigation.record_key, available.choices) ||
        (result.kind === "overview" && !validContinuation(result.required_by))
      )
        return false;
      if (result.kind === "overview") {
        // A scoped member has one bound incoming decision. A general directory
        // of possible sources cannot authorize another record's initial pick.
        const selection = result.workspace_header?.selection;
        const provider = selection?.provider.navigation?.record_key;
        if (
          selection &&
          (!view.visit_scope ||
            !provider ||
            selection.choice.step?.provider !== provider ||
            !available.choices?.some((link) =>
              sameOffer(selection.choice.step, link.step),
            ))
        )
          return false;
        if (
          !validDecisions(
            view.record.navigation.record_key,
            view.visit_scope,
            result,
            provider,
          )
        )
          return false;
      }
      if (!matches(available.access_providers) || !matches(available.ancestry_routes))
        return false;
      return (
        result.kind !== "overview" ||
        !result.pool_preview ||
        (validContinuation(result.pool_preview.page) &&
          matches(result.pool_preview.page))
      );
    }
    case "direct_options":
      return (
        read.kind === "direct_options" &&
        result.offset === read.offset &&
        validRecordOptions(
          view.record.navigation.record_key,
          view.visit_scope,
          result.page,
          read.offset,
          initialProvider,
        )
      );
    case "access_providers":
    case "ancestry_routes":
      return matches(result.page);
    case "pool":
      return (
        read.kind === "pool" && samePool(read.pool, result.pool) && matches(result.page)
      );
  }
  if (read.kind === "graph" && view.result.kind === "graph") {
    const { decisions } = view.result.page;
    if (
      decisions &&
      (read.offset !== 0 ||
        read.scope != null ||
        (read.direction === "outgoing"
          ? !validDecisions(
              view.record.navigation.record_key,
              view.visit_scope,
              decisions,
              initialProvider,
            )
          : decisions.direct_options ||
            !validRecordSources(view.record.navigation.record_key, decisions.choices)))
    )
      return false;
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

export async function loadProgression<Read extends ProgressionRead>(
  recordKey: string,
  generation: string,
  read: Read,
  signal: AbortSignal,
  listPage = false,
  visitScope?: string,
  initialProvider?: string,
) {
  const view = await getProgression(
    {
      record_key: recordKey,
      artifact_generation: generation,
      read,
      ...(listPage ? { list_page: true } : {}),
      ...(visitScope ? { visit_scope: visitScope } : {}),
    },
    signal,
  );
  if (view.artifact_generation !== generation) throw changedGeneration();
  if (
    view.record.navigation.record_key !== recordKey ||
    view.visit_scope !== visitScope ||
    (view.result.kind === "overview" && listPage !== !!view.result.family) ||
    !matchesProgressionRead(view, read, initialProvider)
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
  visitScope?: string,
  initialProvider?: string,
) {
  return queryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: [
      "progression",
      generation,
      recordKey,
      read,
      ...(listPage ? ["list", visitScope] : visitScope ? ["scope", visitScope] : []),
      ...(initialProvider ? ["initial", initialProvider] : []),
    ],
    queryFn: ({ signal }) =>
      loadProgression(
        recordKey,
        generation,
        read,
        signal,
        listPage,
        visitScope,
        initialProvider,
      ),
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
  visitScope?: string;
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
  visitScope?: string,
) {
  return progressionQuery(
    recordKey,
    generation,
    {
      kind: "overview",
      include_ancestry_evidence: true,
      include_workspace_header: true,
    } as const,
    true,
    visitScope,
  );
}

export function progressionGraphRootQuery(
  recordKey: string,
  generation: string,
  scope?: string,
) {
  return progressionQuery(recordKey, generation, { kind: "graph_root" }, false, scope);
}

export function progressionGraphIncomingQuery(
  recordKey: string,
  generation: string,
  scope?: string,
) {
  return progressionQuery(
    recordKey,
    generation,
    {
      kind: "graph",
      direction: "incoming",
      scope: "records",
      offset: 0,
    },
    false,
    scope,
  );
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
    client.fetchQuery(
      progressionGraphRootQuery(selected.record_key, generation, detail.visitScope),
    ),
    detail.progression
      ? client.fetchQuery(
          progressionGraphIncomingQuery(
            selected.record_key,
            generation,
            detail.visitScope,
          ),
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
  visitScope?: string,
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
      visitScope,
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
          visitScope,
        ),
      );
      return result.page;
    },
  });
}

// Fixed slots let the mounted List observe exactly the same reads as preparation.
export type ConnectionRead = {
  direction: ProgressionPathDirection;
  scope: ProgressionConnectionScope;
  sectionKey: SectionKind;
  enabled: boolean;
};

function progressionConnectionSections(family?: ProgressionFamilyDetails) {
  const read = (
    direction: ProgressionPathDirection,
    scope: ProgressionConnectionScope,
    sectionKey: SectionKind,
  ): ConnectionRead => ({
    direction,
    scope,
    sectionKey,
    enabled: !!family,
  });
  return {
    sources: read("incoming", "companion_access", "companion_sources"),
    companions: read("outgoing", "companion_access", "companion_access"),
    received: read("incoming", "declared_grants", "granted_by"),
    grants: read("outgoing", "declared_grants", "declared_grants"),
    influences: read("incoming", "outcomes", "conditional_grants"),
    effects: read("outgoing", "outcomes", "outcomes"),
  };
}

export function progressionAccessQuery(
  recordKey: string,
  generation: string,
  source:
    ProgressionPoolId | "ancestry_routes" | "access_providers" = "access_providers",
  includeEntryRequirements = false,
  visitScope?: string,
) {
  const read = {
    ...(source === "ancestry_routes"
      ? ({ kind: source, include_ancestry_evidence: true } as const)
      : source === "access_providers"
        ? ({ kind: source } as const)
        : ({ kind: "pool", pool: source } as const)),
    ...(includeEntryRequirements ? { include_entry_requirements: true } : {}),
  };
  const queryKey = [
    "progression",
    generation,
    recordKey,
    "pages",
    read,
    "list",
    visitScope,
  ];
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
        visitScope,
      );
      return {
        page: result.page,
        queryKey,
      };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

export type RecordListSection =
  | { kind: "class"; family: Extract<ProgressionFamilyDetails, { kind: "class" }> }
  | {
      kind: "heritage";
      family: Extract<ProgressionFamilyDetails, { kind: "heritage" }>;
    }
  | { kind: "access-pool"; pool: ProgressionAccessPoolView; title: string }
  | {
      kind: "prerequisites" | "available-through" | "required-by";
    };

export function progressionListSelection(
  overview: ProgressionOverview["result"] | undefined,
) {
  const sections: RecordListSection[] = [];
  const family = overview?.family;
  const connections = progressionConnectionSections(overview && family);
  if (!overview || !family) return { sections, connections };

  const { access_pools, available_through, prerequisites, required_by } = overview;
  if (family.kind === "class") {
    sections.push({ kind: "class", family });
  } else if (family.kind === "heritage") {
    sections.push({ kind: "heritage", family });
  }
  if (prerequisites.length) sections.push({ kind: "prerequisites" });
  const available =
    available_through.choices?.length ||
    [available_through.access_providers, available_through.ancestry_routes].some(
      (page) => page.entries.length > 0 || page.next_offset != null,
    );
  if (available) sections.push({ kind: "available-through" });

  const addAccessPool = (pool: ProgressionAccessPoolView) =>
    sections.push({
      kind: "access-pool",
      pool,
      title:
        family.kind === "archetype" && pool.kind === "fixed_grants"
          ? "Granted by the dedication"
          : pool.label,
    });
  if (required_by.entries.length || required_by.next_offset != null) {
    sections.push({ kind: "required-by" });
  }
  for (const pool of access_pools) {
    if (family.kind === "class" && pool.kind === "class_features") continue;
    addAccessPool(pool);
  }
  return { sections, connections };
}

type ProgressionResultsRead = {
  kind: "required_by";
};

export function progressionResultsQuery(
  recordKey: string,
  generation: string,
  read: ProgressionResultsRead,
  visitScope?: string,
) {
  return infiniteQueryOptions({
    meta: boundReferenceMeta(generation),
    queryKey: ["progression", generation, recordKey, "pages", read, "list", visitScope],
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
        visitScope,
      );
      return { page: result.page };
    },
    getNextPageParam: ({ page }) => page.next_offset ?? undefined,
  });
}

export async function prepareProgressionList(
  client: QueryClient,
  recordKey: string,
  generation: string,
  visitScope?: string,
  stageOptions = false,
) {
  const query = progressionOverviewQuery(recordKey, generation, visitScope);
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
  const core = client.fetchQuery(query);
  track(query.queryKey);
  const overview = await core;
  validate();
  const selection = progressionListSelection(overview.result);
  const required: Promise<unknown>[] = [];
  for (const section of selection.sections) {
    if (stageOptions && section.kind === "access-pool") {
      const options = progressionAccessQuery(
        recordKey,
        generation,
        { kind: "access", access_pool: section.pool.kind },
        false,
        visitScope,
      );
      required.push(client.fetchInfiniteQuery(options));
      track(options.queryKey);
    }
  }
  for (const section of Object.values(selection.connections)) {
    if (!section.enabled) continue;
    const options = progressionConnectionsQuery(
      client,
      recordKey,
      generation,
      section.direction,
      section.scope,
      visitScope,
    );
    if (
      stageOptions &&
      section.direction === "outgoing" &&
      (section.scope === "outcomes" || section.scope === "declared_grants")
    ) {
      required.push(client.fetchInfiniteQuery(options));
      track(options.queryKey);
    } else void client.prefetchInfiniteQuery(options);
  }
  await Promise.all(required);
  validate();
  return validate;
}

export type RequirementOverview = Extract<
  ProgressionSubjectResult,
  { kind: "overview" }
>;

type SubjectContext = { scope?: string };

export async function readSubject(
  key: string,
  generation: string,
  read: ProgressionSubjectRead,
  signal: AbortSignal,
  context?: SubjectContext,
): Promise<ProgressionSubjectResponse> {
  const view = await getProgressionSubject(
    {
      key,
      artifact_generation: generation,
      read,
      ...(context?.scope ? { visit_scope: context.scope } : {}),
    },
    signal,
  );
  if (view.artifact_generation !== generation) throw changedGeneration();
  if (
    view.key !== key ||
    view.visit_scope !== context?.scope ||
    view.result.kind !==
      (read.kind === "tradition_spell_paths" ? "spell_paths" : read.kind)
  )
    throw invalidProgressionResponse();
  return view;
}

export function requirementOverviewQuery(
  key: string,
  generation: string,
  context?: SubjectContext,
) {
  return queryOptions({
    queryKey: ["progression-subject", generation, key, context?.scope],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const view = await readSubject(
        key,
        generation,
        { kind: "overview" },
        signal,
        context,
      );
      if (
        view.key !== key ||
        view.result.kind !== "overview" ||
        view.result.node.subject.kind !== "requirement" ||
        view.result.node.subject.key !== (view.canonical_key ?? key) ||
        view.result.node.visit_scope !== context?.scope ||
        !validContinuation(view.result.incoming) ||
        !validContinuation(view.result.outgoing)
      )
        throw invalidProgressionResponse();
      return view.result;
    },
  });
}

async function requirementPage(
  key: string,
  generation: string,
  direction: ProgressionPathDirection,
  offset: number,
  signal: AbortSignal,
  context?: SubjectContext,
) {
  const { result, canonical_key } = await readSubject(
    key,
    generation,
    { kind: "connections", direction, offset },
    signal,
    context,
  );
  if (
    result.kind !== "connections" ||
    result.direction !== direction ||
    result.scope != null ||
    result.offset !== offset ||
    !validContinuation(result.page, offset)
  )
    throw invalidProgressionResponse();
  return { page: result.page, key: canonical_key ?? key };
}

export function requirementListConnectionsQuery(
  key: string,
  generation: string,
  direction: ProgressionPathDirection,
  offset: number,
  scope?: string,
) {
  return queryOptions({
    queryKey: [
      "progression-subject",
      generation,
      key,
      "list",
      scope,
      direction,
      offset,
    ],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) =>
      (await requirementPage(key, generation, direction, offset, signal, { scope }))
        .page,
  });
}

export function requirementConnectionsQuery(
  key: string,
  generation: string,
  direction: ProgressionPathDirection,
  offset: number,
  scope?: string,
) {
  return queryOptions({
    queryKey: ["progression-subject", generation, key, direction, offset, scope],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const current = await requirementPage(
        key,
        generation,
        direction,
        offset,
        signal,
        { scope },
      );
      return {
        result: {
          kind: "graph",
          subject: { kind: "requirement", key: current.key },
          direction,
          offset,
          page: current.page,
        } satisfies Extract<ProgressionView["result"], { kind: "graph" }>,
      };
    },
  });
}

export type ChoiceOverview = Extract<
  ProgressionSubjectResult,
  { kind: "choice_overview" }
>;

function stringArray(values: unknown) {
  return Array.isArray(values) && values.every((value) => typeof value === "string");
}

export function validOptionalStrings(values: unknown) {
  return values === undefined || stringArray(values);
}

function validMechanism(mechanism: ProgressionAccessOccurrenceView["mechanism"]) {
  switch (mechanism?.kind) {
    case "selectable":
      return (
        typeof mechanism.selection?.kind === "string" && !!mechanism.selection.kind
      );
    case "multiclass_feat":
      return (
        stringArray(mechanism.selector?.facts) &&
        stringArray(mechanism.selector.excluded_traits) &&
        stringArray(mechanism.selector.authored_notes)
      );
    case "build_choice":
    case "class_feat":
    case "archetype_feat":
    case "class_choice":
    case "class_archetype_choice":
    case "required_dedication":
    case "ancestry_feat":
    case "scheduled_grant":
    case "fixed_grant":
    case "declared_grant":
      return true;
    default:
      return false;
  }
}

// Shared by full reads and passive direction batches before either can be
// consumed by a branch scan. Provider and choice binding are visit-specific.
export function validAccessRoute(route: ProgressionAccessOccurrenceView) {
  return (
    !!route &&
    typeof route.id === "string" &&
    !!route.id &&
    typeof route.provider === "string" &&
    !!route.provider &&
    typeof route.target === "string" &&
    !!route.target &&
    validMechanism(route.mechanism) &&
    (route.evidence === undefined || Array.isArray(route.evidence)) &&
    (route.award === undefined || !!route.award?.receipt) &&
    validOptionalStrings(route.notes)
  );
}

export function validPage(
  page: { entries: unknown[]; next_offset?: number | null },
  offset: number,
) {
  return (
    validContinuation(page, offset) &&
    (page.next_offset == null || page.next_offset === offset + page.entries.length)
  );
}

export function validDecisions(
  record: string,
  scope: string | undefined,
  decisions: NonNullable<
    Extract<ProgressionView["result"], { kind: "graph" }>["page"]["decisions"]
  >,
  selectedProvider?: string,
) {
  const { choices, direct_options } = decisions;
  return (
    !choices?.some((link) => !validDestination(link, record, selectedProvider)) &&
    (!direct_options ||
      validRecordOptions(record, scope, direct_options, 0, selectedProvider))
  );
}
export function validRecordSources(record: string, links?: ProgressionLinkView[]) {
  return !links?.some((link) => {
    if (link.subject.kind === "record")
      return link.role !== "provider" || !link.subject.record_key;
    return (
      !validDestination(link) ||
      link.step?.member_routes?.some(
        (route) =>
          !route.id ||
          route.kind !== "offer" ||
          route.provider !== link.step?.provider ||
          route.target !== record,
      )
    );
  });
}

function validRecordOptions(
  record: string,
  scope: string | undefined,
  page: ProgressionAccessPageView,
  offset: number,
  initialProvider?: string,
) {
  // Order Explorer, for example, supplies a first-level pick on Leaf
  // Order. Only the verified path can authorize a nonlocal provider.
  const provider = page.entries[0]?.routes?.[0]?.provider ?? record;
  return (
    (provider === record || (!!scope && provider === initialProvider)) &&
    validOptions(page, offset, provider)
  );
}

function validOptions(
  page: ProgressionAccessPageView,
  offset: number,
  provider: string | undefined,
  choice?: string,
) {
  return (
    !!provider &&
    validPage(page, offset) &&
    page.entries.every(
      (entry) =>
        entry?.navigation?.record_key &&
        validOptionalStrings(entry.qualifications) &&
        entry.requirements?.kind === "included" &&
        Array.isArray(entry.routes) &&
        entry.routes.length > 0 &&
        entry.routes.every(
          (route) =>
            validAccessRoute(route) &&
            route.kind === "offer" &&
            route.provider === provider &&
            route.target === entry.navigation.record_key &&
            route.mechanism.kind === "build_choice" &&
            route.mechanism.choice === choice,
        ),
    )
  );
}

type ChoiceTarget = Exclude<ProgressionTarget, { kind: "record" }>;

function validMemberPage(
  owner: ChoiceTarget,
  page: ProgressionAccessPageView,
  offset: number,
  expected: Step | undefined,
) {
  if (
    !validPage(page, offset) ||
    !sameOffer(expected, page.step) ||
    !page.member_counts_complete
  )
    return false;
  const provider = expected?.provider;
  const named = owner.kind === "choice";
  if (named && !provider) return false;
  const seen = new Set<string>();
  return page.entries.every(
    ({ navigation, requirements, routes, actions = [], id, member_offer }) => {
      if (member_offer !== (expected?.offer || undefined)) return false;
      const key = navigation.record_key;
      if (!key || !id || seen.has(key) || requirements?.kind !== "included")
        return false;
      seen.add(key);
      // Ordinary scheduled picks are navigation, with no synthetic offer
      // for each member. Later archetype feats retain the real provider.
      const scheduled = expected?.scheduled;
      if (scheduled && (!named || !expected?.independent)) return false;
      if (scheduled && !scheduled.archetype && routes.length) return false;
      if ((scheduled ? scheduled.archetype : provider) && !routes.length) return false;
      if (
        !routes.every(
          (route) =>
            validAccessRoute(route) &&
            route.kind === "offer" &&
            route.target === key &&
            (!provider || route.provider === (scheduled?.archetype ?? provider)) &&
            (!named ||
              (scheduled?.archetype && route.mechanism.kind === "archetype_feat") ||
              (route.mechanism.kind === "build_choice" &&
                route.mechanism.choice === owner.key) ||
              (route.mechanism.kind === "selectable" && route.id === id)),
        )
      )
        return false;
      if (provider && !actions.length) return false;
      return actions.every((action) => {
        if (
          !action.visit_scope ||
          (action.witness !== id && !routes.some((r) => r.id === action.witness))
        )
          return false;
        if (action.subject.kind === "pool")
          return (
            named &&
            !!action.subject.key &&
            action.role === "pool" &&
            !!action.step &&
            action.step.provider === provider
          );
        return (
          action.subject.kind === "record" &&
          action.subject.record_key === key &&
          (action.role === "decision" || (!named && action.role === "pool"))
        );
      });
    },
  );
}

function validSource(
  owner: ChoiceTarget,
  { choice, provider, via, through, member }: ProgressionChoiceSourceView,
) {
  const record = provider.navigation?.record_key;
  if (
    !record ||
    provider.subject.kind !== "record" ||
    provider.subject.record_key !== record ||
    !choice.witness ||
    !choice.step ||
    choice.step.provider !== record ||
    !choice.step.offer ||
    !choice.step.pool ||
    !choice.step.purpose
  )
    return false;
  if (
    via &&
    (via.subject.kind !== "record" ||
      via.subject.record_key !== via.navigation?.record_key ||
      via.subject.record_key === record)
  )
    return false;
  if (choice.step.via?.navigation.record_key !== via?.navigation?.record_key)
    return false;
  if (choice.role === "comparison") {
    return (
      !through &&
      !member &&
      owner.kind === "pool" &&
      choice.subject.kind === "choice" &&
      !!choice.subject.key &&
      !!choice.visit_scope
    );
  }
  if (
    choice.subject.kind === "record" ||
    choice.subject.kind !== owner.kind ||
    choice.subject.key !== owner.key ||
    !validDestination(choice, record)
  )
    return false;
  if (!through) return !member;
  return (
    !!member &&
    !via &&
    owner.kind === "pool" &&
    through.subject.kind === "choice" &&
    validDestination(through, record) &&
    through.step?.offer !== choice.step.offer
  );
}

function validSources(
  owner: ChoiceTarget,
  page: ProgressionChoiceSourcesView,
  offset = 0,
) {
  return (
    validPage(page, offset) && page.entries.every((item) => validSource(owner, item))
  );
}

export function choiceOverviewQuery(
  key: string,
  generation: string,
  scope?: string,
  kind: ChoiceTarget["kind"] = "choice",
) {
  const owner = { kind, key, visit_scope: scope };
  return queryOptions({
    queryKey: ["progression-choice", generation, owner, "overview"],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }): Promise<ChoiceOverview> => {
      const { result } = await readSubject(
        key,
        generation,
        kind === "requirement"
          ? { kind: "choice_overview", paths_only: true }
          : { kind: "choice_overview" },
        signal,
        { scope },
      );
      if (
        result.kind !== "choice_overview" ||
        result.node.subject.kind !== kind ||
        result.node.subject.key !== key ||
        (kind !== "requirement" && result.node.navigation != null) ||
        result.node.visit_scope !== scope ||
        (result.active && result.active.choice.visit_scope !== scope) ||
        !validSources(owner, result.sources) ||
        (result.active &&
          (result.active.choice.role === "comparison" ||
            !validSource(owner, result.active))) ||
        (kind === "choice"
          ? Boolean(result.active) !== Boolean(result.options)
          : !result.options) ||
        (result.options &&
          !validMemberPage(
            owner,
            result.options,
            0,
            result.active?.choice.step ??
              (!result.options.step?.provider ? result.options.step : undefined),
          ))
      )
        throw invalidProgressionResponse();
      return result;
    },
  });
}

export function choiceSourcePageQuery(
  owner: ChoiceTarget,
  generation: string,
  offset: number,
) {
  return queryOptions({
    queryKey: ["progression-choice", generation, owner, "source-page", offset],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const { result } = await readSubject(
        owner.key,
        generation,
        { kind: "choice_sources", offset },
        signal,
        { scope: owner.visit_scope },
      );
      if (
        result.kind !== "choice_sources" ||
        result.offset !== offset ||
        !validSources(owner, result.page, offset)
      )
        throw invalidProgressionResponse();
      return result.page;
    },
  });
}

export function choiceSourcesQuery(
  key: string,
  generation: string,
  scope: string | undefined,
  first: ProgressionChoiceSourcesView,
  kind: ChoiceTarget["kind"] = "choice",
) {
  const owner = { kind, key, visit_scope: scope };
  return infiniteQueryOptions({
    queryKey: ["progression-choice", generation, owner, "sources"],
    meta: boundReferenceMeta(generation),
    initialData: { pages: [first], pageParams: [0] },
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: ({ client, pageParam: offset }) =>
      offset
        ? client.fetchQuery(choiceSourcePageQuery(owner, generation, offset))
        : first,
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
}

export function optionPagesQuery(
  owner: ProgressionTarget,
  generation: string,
  scope: string | undefined,
  first: ProgressionAccessPageView,
  provider?: string,
) {
  const request = decisionRequest(owner, scope, first, provider);
  return infiniteQueryOptions({
    queryKey: ["progression-option-pages", generation, request],
    meta: boundReferenceMeta(generation),
    initialData: { pages: [first], pageParams: [0] },
    initialPageParam: 0,
    staleTime: Infinity,
    retry: false,
    queryFn: ({ client, pageParam: offset }) =>
      offset ? client.fetchQuery(optionPageQuery(request, generation, offset)) : first,
    getNextPageParam: (page) => page.next_offset ?? undefined,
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

// Only the effective request and the evidence required to validate its
// response belong in the key. List and Graph own different page histories.
function decisionRequest(
  owner: ProgressionTarget,
  scope: string | undefined,
  first: ProgressionAccessPageView,
  provider?: string,
) {
  if (owner.kind === "record") {
    const initial = first.entries[0]?.routes[0];
    return {
      kind: "direct_options" as const,
      list_page: true,
      record_key: owner.record_key,
      scope,
      provider: provider ?? initial?.provider,
      initialProvider: initial?.provider,
      local:
        initial?.mechanism.kind === "build_choice" &&
        initial.mechanism.choice === undefined,
    };
  }
  return {
    kind: "choice_options" as const,
    owner: { kind: owner.kind, key: owner.key },
    scope,
    provider: provider ?? first.step?.provider,
    step: first.step,
  };
}

export function decisionPageQuery(
  owner: ProgressionTarget,
  generation: string,
  first: ProgressionAccessPageView,
  offset: number,
) {
  return optionPageQuery(
    decisionRequest(owner, owner.visit_scope, first),
    generation,
    offset,
  );
}

function optionPageQuery(
  request: ReturnType<typeof decisionRequest>,
  generation: string,
  offset: number,
) {
  return queryOptions({
    queryKey: ["progression-decision-page", generation, request, offset],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const { kind, scope, provider } = request;
      if (kind === "direct_options") {
        if (!request.local || !provider || request.initialProvider !== provider)
          throw invalidProgressionResponse();
        const view = await loadProgression(
          request.record_key,
          generation,
          { kind, offset },
          signal,
          request.list_page,
          scope,
          provider,
        );
        if (!validOptions(view.result.page, offset, provider))
          throw invalidProgressionResponse();
        return view.result.page;
      }
      const { owner, step } = request;
      if (provider !== step?.provider) throw invalidProgressionResponse();
      if (owner.kind === "requirement" && step?.spell) {
        const { result } = await readSubject(
          owner.key,
          generation,
          { kind: "spell_paths", offset },
          signal,
          { scope },
        );
        if (
          result.kind !== "spell_paths" ||
          !validMemberPage(owner, result.options, offset, step)
        )
          throw invalidProgressionResponse();
        return result.options;
      }
      const { result } = await readSubject(
        owner.key,
        generation,
        { kind, offset },
        signal,
        { scope },
      );
      if (
        result.kind !== kind ||
        result.offset !== offset ||
        !validMemberPage(owner, result.page, offset, step)
      )
        throw invalidProgressionResponse();
      return result.page;
    },
  });
}

/** Resolve only already drawn members of an equivalent offer. This read is
 * independent of the active visit's page and editable browsing filters. */
export function choiceMembersQuery(
  owner: ChoiceTarget,
  generation: string,
  members: string[],
  expected: NonNullable<ProgressionAccessPageView["step"]>,
) {
  return queryOptions({
    queryKey: [
      "progression-choice-members",
      generation,
      owner,
      members,
      expected.offer,
    ],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const { result } = await readSubject(
        owner.key,
        generation,
        { kind: "choice_members", members },
        signal,
        { scope: owner.visit_scope },
      );
      if (
        result.kind !== "choice_members" ||
        !validMemberPage(owner, result.page, 0, expected) ||
        result.page.entries.length !== members.length ||
        new Set(result.page.entries.map((e) => e.navigation.record_key)).size !==
          members.length ||
        JSON.stringify(result.members) !== JSON.stringify(members) ||
        result.page.next_offset != null ||
        result.page.entries.some((e) => !members.includes(e.navigation.record_key))
      )
        throw invalidProgressionResponse();
      return result.page;
    },
  });
}

import { referenceQueryMeta, boundReferenceMeta } from "../queries/referenceQueries";
import { userErrorMessage } from "../feedback/errorMessages";
import { isSharedFailure } from "../feedback/errorMessages";
import {
  hashKey,
  queryOptions,
  useQueries,
  useQuery,
  useQueryClient,
  type UseQueryResult,
} from "@tanstack/react-query";
import { assertSearchIdentity } from "../search/searchIdentity";
import { encodeFilterUrl } from "./filterUrl";
import {
  type FilterPanelState,
  commonCondition,
  replaceCommonCondition,
} from "./filterControls";
import {
  discoverFilterCounts,
  discoverFilterEditor,
  discoverFilterValues,
} from "../../api/atlasApi";
import type {
  FilterDiscoveryContext,
  FilterCountsView,
  FilterEditorView,
  FilterVocabularyScope,
  QueryLiteral,
  QueryFieldDefinition,
  QueryPredicate,
} from "../../generated/atlas";

/** Clause location is editor addressing, not a contextual-facet eligibility check. */
export function findClauseIds(
  predicate: QueryPredicate | null,
  field: string,
  scope: string | null = null,
  currentScope: string | null = null,
): (string | null)[] {
  if (!predicate || typeof predicate !== "object") return [];
  if ("field" in predicate && predicate.field === field && currentScope === scope)
    return [predicate.clause_id || null];
  if (predicate.kind === "all_of" || predicate.kind === "any_of")
    return Array.isArray(predicate.children)
      ? predicate.children.flatMap((child) =>
          findClauseIds(child, field, scope, currentScope),
        )
      : [];
  if (predicate.kind === "exists")
    return findClauseIds(predicate.predicate, field, scope, predicate.collection);
  if (predicate.kind === "not")
    return findClauseIds(predicate.predicate, field, scope, currentScope);
  return [];
}
// The service owns Kind membership. The browser only compares raw committed
// Kind clauses for focus continuity. Exact editor identity still gates commits.
function toolbarKindKey(filter: QueryPredicate | null): string {
  function containsKind(node: QueryPredicate): boolean {
    if ("field" in node) return node.field === "kind";
    if (node.kind === "all_of" || node.kind === "any_of")
      return node.children.some(containsKind);
    return node.kind === "not" && containsKind(node.predicate);
  }
  function terms(node: QueryPredicate): string[] {
    if (node.kind === "all_of") return node.children.flatMap(terms);
    return containsKind(node) ? [encodeFilterUrl(node)] : [];
  }
  return JSON.stringify(filter ? terms(filter) : []);
}

async function readEditor(
  filter: QueryPredicate | null | undefined,
  generation: string | null | undefined,
  signal: AbortSignal,
  includeSearchToolbar = false,
) {
  const response = await discoverFilterEditor(
    {
      selected_field_ids: [],
      include_search_toolbar: includeSearchToolbar || undefined,
      filter: filter ?? undefined,
      expected_artifact_generation: generation ?? undefined,
    },
    signal,
  );
  assertSearchIdentity(response, undefined, generation);
  return response;
}

function excludedFields(editor: FilterEditorView) {
  return new Set(
    editor.groups.flatMap((group) =>
      group.fields
        .filter((field) => field.definition.scope === null && !field.applicable)
        .map((field) => field.definition.id),
    ),
  );
}

/** An optional lookup for the open field menu, separate from the live editor. */
export function useReplacementFields(
  context: { filter: QueryPredicate; fallback: QueryPredicate | null } | null,
  editor: FilterEditorView,
  workspace: FilterPanelState,
) {
  const generation = editor.artifact_generation;
  const parent = workspace.filterDiscoveryContext;
  const active =
    context &&
    parent &&
    !workspace.filterDiscoveryError &&
    (!parent.expected_artifact_generation ||
      parent.expected_artifact_generation === generation)
      ? context
      : null;
  const known =
    active &&
    workspace.filterApplicabilityCurrent &&
    !workspace.search.filterError &&
    hashKey([active.filter]) === hashKey([parent?.filter])
      ? excludedFields(editor)
      : undefined;
  const lookup = known ? (known.size ? null : active?.fallback) : active?.filter;
  const fallback = known ? null : active?.fallback;
  const query = useQuery({
    queryKey: [
      ...(workspace.filterCountQueryKey ?? ["filter-discovery"]),
      "replacement-fields",
      generation,
      lookup,
      fallback,
    ],
    enabled: !!lookup,
    meta: boundReferenceMeta(generation),
    retry: false,
    staleTime: Infinity,
    queryFn: async ({ signal }) => {
      const excluded = excludedFields(await readEditor(lookup, generation, signal));
      // Discovery permits every family when there are no matches. Retain an
      // independent Kind restriction if it can still narrow the choices.
      if (!excluded.size && fallback)
        return excludedFields(await readEditor(fallback, generation, signal));
      return excluded;
    },
  });
  return {
    pending: !!lookup && query.isPending,
    excluded: lookup ? query.data : known,
  };
}

export function useFilterDiscovery({
  context,
  enabled = true,
  queryKeyPrefix,
  catalogIdentity = [],
  includeSearchToolbar = false,
  vocabularyScope = { kind: "artifact" },
}: {
  context: FilterDiscoveryContext;
  enabled?: boolean;
  queryKeyPrefix: readonly unknown[];
  catalogIdentity?: readonly unknown[];
  includeSearchToolbar?: boolean;
  vocabularyScope?: FilterVocabularyScope;
}) {
  const toolbarKey = includeSearchToolbar
    ? toolbarKindKey(context.filter ?? null)
    : null;
  const editor = useQuery<{ view: FilterEditorView; toolbarKey: string | null }>({
    queryKey: [
      "filter-discovery",
      "editor",
      includeSearchToolbar,
      ...catalogIdentity,
      context.expected_artifact_generation,
      context.filter,
    ],
    enabled,
    staleTime: Infinity,
    meta: { ...referenceQueryMeta, catalogIdentity, includeSearchToolbar },
    placeholderData: (previous, previousQuery) =>
      previousQuery?.meta?.includeSearchToolbar === includeSearchToolbar &&
      JSON.stringify(previousQuery?.meta?.catalogIdentity) ===
        JSON.stringify(catalogIdentity)
        ? context.expected_artifact_generation &&
          previous?.view.artifact_generation !== context.expected_artifact_generation
          ? undefined
          : previous
            ? { ...previous, view: { ...previous.view, relationship_clauses: [] } }
            : previous
        : undefined,
    queryFn: async ({ signal }) => {
      const response = await readEditor(
        context.filter,
        context.expected_artifact_generation,
        signal,
        includeSearchToolbar,
      );
      return { view: response, toolbarKey };
    },
  });
  return {
    filterEditor: editor.data?.view,
    filterToolbarKindMatches:
      enabled &&
      !!editor.data?.view.search_toolbar &&
      editor.data.toolbarKey === toolbarKey,
    refreshFilterInformation: async () => {
      await editor.refetch({ throwOnError: true });
    },
    filterApplicabilityCurrent:
      enabled && editor.isSuccess && !editor.isPlaceholderData,
    filterCountsEnabled: enabled,
    filterCountQueryKey: queryKeyPrefix,
    filterDiscoveryContext: context,
    vocabularyScope,
    loading: editor.isLoading,
    errorMessage:
      editor.error && !isSharedFailure(editor.error)
        ? userErrorMessage(editor.error, "Retry loading the available filters.")
        : null,
  };
}

/** Optional counts never own vocabulary or control whether a value is selectable. */
export function existingClauseId(
  context: FilterDiscoveryContext | undefined,
  clauseId: string | null,
): string | null {
  if (!clauseId) return null;
  const visit = (predicate: QueryPredicate | null): boolean => {
    if (!predicate) return false;
    if (predicate.clause_id === clauseId) return true;
    if (predicate.kind === "all_of" || predicate.kind === "any_of")
      return predicate.children.some(visit);
    if (predicate.kind === "exists" || predicate.kind === "not")
      return visit(predicate.predicate);
    return false;
  };
  return visit(context?.filter ?? null) ? clauseId : null;
}
function quickCountContinuityKey(
  context: FilterDiscoveryContext | undefined,
  field: QueryFieldDefinition | undefined,
  queryKeyPrefix: readonly unknown[],
) {
  if (!context?.expected_artifact_generation || !field) return undefined;
  const { filter, ...scope } = context;
  if (commonCondition(filter ?? null, field).status === "advanced") return undefined;
  // Use the quick editor's clause boundaries only to compare requests. The
  // server still receives and evaluates the complete predicate.
  const remaining = replaceCommonCondition(filter ?? null, field, null);
  function terms(node: QueryPredicate): string[] {
    return node.kind === "all_of"
      ? node.children.flatMap(terms)
      : [
          JSON.stringify(node, (key, value: unknown) =>
            key === "clause_id" || key === "scope_id" ? undefined : value,
          ),
        ];
  }
  return JSON.stringify([
    queryKeyPrefix,
    scope,
    field.id,
    remaining ? terms(remaining) : [],
  ]);
}

function optionCountQuery(
  context: FilterDiscoveryContext | undefined,
  fieldId: string,
  clauseId: string | null,
  literals: QueryLiteral[],
  enabled: boolean,
  queryKeyPrefix: readonly unknown[],
  allowUnaddressedMember = false,
  continuityKey?: string,
) {
  const addressedClause = existingClauseId(context, clauseId);
  return queryOptions<FilterCountsView>({
    queryKey: [
      ...(queryKeyPrefix.length ? queryKeyPrefix : ["filter-discovery"]),
      "option-counts",
      context,
      fieldId,
      clauseId,
      literals,
      enabled,
      allowUnaddressedMember,
      continuityKey,
    ],
    enabled:
      enabled &&
      !!context &&
      !context.text?.trim() &&
      literals.length > 0 &&
      (!fieldId.includes("[]") || !!addressedClause || allowUnaddressedMember),
    meta: { ...referenceQueryMeta, countContinuityKey: continuityKey },
    placeholderData: (previous, previousQuery) =>
      enabled &&
      continuityKey !== undefined &&
      previousQuery?.meta?.countContinuityKey === continuityKey &&
      !previousQuery.state.isInvalidated
        ? previous
        : undefined,
    retry: false,
    queryFn: async ({ signal }) => {
      if (!context) throw new Error("Missing filter count context");
      const response = await discoverFilterCounts(
        { context, field_id: fieldId, clause_id: addressedClause, values: literals },
        signal,
      );
      assertSearchIdentity(
        response,
        context.search_profile,
        context.expected_artifact_generation,
      );
      return response;
    },
  });
}

function isCurrentDiscoveryResult(
  query: Pick<UseQueryResult, "isSuccess" | "isPlaceholderData" | "isStale">,
  invalidated: boolean | undefined,
) {
  // A same-key background read may preserve a usable answer. An explicit
  // invalidation (such as a saved-list edit) invalidates its membership too.
  return query.isSuccess && !query.isPlaceholderData && !(query.isStale && invalidated);
}

function optionCountResult(
  query: UseQueryResult<FilterCountsView>,
  literals: QueryLiteral[],
  enabled: boolean,
  invalidated: boolean | undefined,
) {
  const current = isCurrentDiscoveryResult(query, invalidated);
  const retained = query.isPlaceholderData && query.isFetching && !invalidated;
  const result = current || retained ? query.data?.counts : undefined;
  const counts =
    result?.status === "available" && enabled
      ? new Map(
          result.value.options
            .filter((option) => !retained || literals.includes(option.value))
            .map((option) => [String(option.value), option.distinct_roots]),
        )
      : new Map<string, number>();
  const pendingValues =
    enabled && query.isFetching && !current ? new Set(literals.map(String)) : undefined;
  return { counts, pendingValues };
}

export function useFilterOptionCounts(
  context: FilterDiscoveryContext | undefined,
  fieldId: string,
  clauseId: string | null,
  values: QueryLiteral[],
  enabled: boolean,
  literalLimit: number,
  queryKeyPrefix: readonly unknown[] = [],
  allowUnaddressedMember = false,
  quickField?: QueryFieldDefinition,
) {
  const literals = [...new Set(values)].slice(0, literalLimit);
  const client = useQueryClient();
  const options = optionCountQuery(
    context,
    fieldId,
    clauseId,
    literals,
    enabled,
    queryKeyPrefix,
    allowUnaddressedMember,
    enabled ? quickCountContinuityKey(context, quickField, queryKeyPrefix) : undefined,
  );
  const query = useQuery(options);
  return optionCountResult(
    query,
    literals,
    enabled,
    client.getQueryState(options.queryKey)?.isInvalidated,
  );
}

/** Fixed catalog batches preserve known zeros when more groups are opened. */
export function useKindOverflowCounts(
  context: FilterDiscoveryContext | undefined,
  clauseId: string | null,
  catalogValues: string[],
  displayedValues: string[],
  literalLimit: number,
  queryKeyPrefix: readonly unknown[] = [],
) {
  const batches: string[][] = [];
  if (literalLimit > 0 && displayedValues.length) {
    const catalog = [...new Set(catalogValues)];
    const displayed = new Set(displayedValues);
    for (let offset = 0; offset < catalog.length; offset += literalLimit) {
      const batch = catalog.slice(offset, offset + literalLimit);
      if (batch.some((value) => displayed.has(value))) batches.push(batch);
    }
  }
  const client = useQueryClient();
  const queries = batches.map((batch) =>
    optionCountQuery(context, "kind", clauseId, batch, true, queryKeyPrefix),
  );
  const replies = useQueries({ queries });
  const counts = new Map<string, number>();
  const pendingValues = new Set<string>();
  for (const [index, reply] of replies.entries()) {
    const result = optionCountResult(
      reply,
      batches[index],
      true,
      client.getQueryState(queries[index].queryKey)?.isInvalidated,
    );
    for (const [value, count] of result.counts) counts.set(value, count);
    for (const value of result.pendingValues ?? []) pendingValues.add(value);
  }
  return { counts, pendingValues };
}

function discoveryIdentity(value?: {
  context: FilterDiscoveryContext;
  clauseId: string | null;
}) {
  if (!value) return null;
  const { filter: _filter, ...identity } = value.context;
  void _filter;
  function containsPathFilter(node: QueryPredicate | null): boolean {
    if (!node) return false;
    if (
      node.kind === "relationship" ||
      node.kind === "progression_with" ||
      node.kind === "progression_contributor_anchor" ||
      node.kind === "progression_from" ||
      node.kind === "progression_from_anchor"
    )
      return true;
    if (node.kind === "all_of" || node.kind === "any_of")
      return node.children.some(containsPathFilter);
    if (node.kind === "not" || node.kind === "exists")
      return containsPathFilter(node.predicate);
    return false;
  }
  // Ordinary selection edits can retain provisional labels. Do not carry them
  // across changes in relationship or progression eligibility, including its Boolean placement.
  return containsPathFilter(_filter ?? null)
    ? { ...identity, filter: _filter }
    : identity;
}

export const VOCABULARY_PAGE_SIZE = 40;
type OptionPage = {
  values: Pick<
    import("../../generated/atlas").FilterVocabularyView,
    "field" | "options" | "selected_values" | "total_values"
  >;
  generation: string;
  contextual: boolean;
  pageKey: string;
  offset: number;
  counts?: ReadonlyMap<string, number>;
  retainedFromInvalidatedPage?: boolean;
};
function searchPageKey(text: string, offset: number) {
  return JSON.stringify([text, offset]);
}
export function useFilterVocabulary(
  scope: FilterVocabularyScope,
  fieldId: string,
  text: string,
  offset: number,
  selectedValues: QueryLiteral[],
  enabled = true,
  applicable?: {
    context: FilterDiscoveryContext;
    clauseId: string | null;
    allowUnaddressedMember?: boolean;
  },
  pageGeneration?: string | null,
  restart = 0,
) {
  const expected =
    pageGeneration === undefined
      ? applicable?.context.expected_artifact_generation
      : pageGeneration;
  const client = useQueryClient();
  const addressedClause = existingClauseId(
    applicable?.context,
    applicable?.clauseId ?? null,
  );
  const canNarrow =
    applicable &&
    !applicable.context.text?.trim() &&
    (!fieldId.includes("[]") || addressedClause || applicable.allowUnaddressedMember);
  const options = queryOptions<OptionPage>({
    meta: referenceQueryMeta,
    queryKey: [
      "filter-vocabulary",
      scope,
      fieldId,
      text,
      offset,
      selectedValues,
      applicable,
      expected,
      restart,
    ],
    enabled,
    retry: false,
    // A selection edit must not temporarily remove or reorder the menu's rows.
    // Keep the list stable while a replacement page loads.
    // Never carry suggestions across a different scope, field or search.
    placeholderData: (previous, previousQuery) =>
      previousQuery?.queryKey[8] === restart &&
      (!expected || previous?.generation === expected) &&
      JSON.stringify(previousQuery?.queryKey.slice(0, 4)) ===
        JSON.stringify(["filter-vocabulary", scope, fieldId, text]) &&
      ((!previous?.contextual && applicable) ||
        JSON.stringify(
          discoveryIdentity(previousQuery?.queryKey[6] as typeof applicable),
        ) === JSON.stringify(discoveryIdentity(applicable)))
        ? previous && previousQuery?.state.isInvalidated
          ? { ...previous, retainedFromInvalidatedPage: true }
          : previous
        : undefined,
    queryFn: async ({ signal }) => {
      let generation = expected;
      if (applicable && canNarrow) {
        const result = await discoverFilterValues(
          {
            kind: "contextual",
            context: { ...applicable.context, expected_artifact_generation: expected },
            field_id: fieldId,
            clause_id: addressedClause,
            text: text.trim() || null,
            offset,
            limit: VOCABULARY_PAGE_SIZE,
            only_matching: true,
          },
          signal,
        );
        if (result.kind !== "contextual")
          throw new Error("Unexpected vocabulary response");
        assertSearchIdentity(result, applicable.context.search_profile, expected);
        generation = result.artifact_generation;
        if (result.outcome.status === "available")
          return {
            generation: result.artifact_generation,
            contextual: true,
            pageKey: searchPageKey(text, offset),
            offset,
            counts: new Map(
              result.outcome.value.options.map((option) => [
                String(option.value),
                option.distinct_roots,
              ]),
            ),
            values: { ...result.outcome.value, selected_values: selectedValues },
          };
      }
      const result = await discoverFilterValues(
        {
          kind: "vocabulary",
          expected_artifact_generation: generation ?? undefined,
          scope,
          field_id: fieldId,
          text: text.trim() || null,
          offset,
          limit: VOCABULARY_PAGE_SIZE,
          selected_values: selectedValues,
        },
        signal,
      );
      if (result.kind !== "vocabulary")
        throw new Error("Unexpected contextual response to vocabulary request");
      assertSearchIdentity(result, undefined, generation);
      return {
        generation: result.artifact_generation,
        values: result.values,
        contextual: false,
        pageKey: searchPageKey(text, offset),
        offset,
      };
    },
  });
  const query = useQuery(options);
  const isPageInvalidated =
    query.data?.retainedFromInvalidatedPage ||
    client.getQueryState(options.queryKey)?.isInvalidated;
  return {
    ...query,
    isContextualPending: !!canNarrow && query.isFetching,
    isPageCurrent: isCurrentDiscoveryResult(query, isPageInvalidated),
    isPageInvalidated,
  };
}

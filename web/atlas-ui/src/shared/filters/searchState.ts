import type {
  FilterDiscoveryContext,
  SearchRanking,
  SearchResultsRequest,
  QueryPredicate,
  ResultSort,
  OwnedContentLocator,
  SortField,
  SortDirection,
  SimilarityOptions,
  SearchContentScope,
  SimilaritySourceSections,
} from "../../generated/atlas";
import {
  decodeSimilarityLocation,
  encodeSimilarityLocation,
  searchSeed,
  seedCriteria,
} from "../search/similaritySource";
import { decodeFilterUrl, encodeFilterUrl } from "./filterUrl";
import {
  DEFAULT_SEARCH_PREFERENCES,
  type SearchPreferences,
} from "../search/searchPreferences";
export const INVALID_SIMILARITY_SOURCE =
  "This comparison source link couldn’t be restored. Reopen the source document.";
export const SIMILAR_QUERY_CONFLICT = "Choose either text or a similar-record seed";
export const UNKNOWN_SEARCH_RANKING = "Unknown search ranking";
export const UNKNOWN_RESULT_SORT = "Unknown result order";
export const INVALID_RESULT_SORT = "Choose an order available for this search";
export const INVALID_SIMILARITY_SETTINGS =
  "Invalid similarity settings in this search link";
export type BrowseResultSort = Extract<ResultSort, { kind: "attributes" | "random" }>;
type SpellOffer = import("../../generated/atlas").SpellSearchScope;
export function encodeOffer({ key, visit_scope, artifact_generation }: SpellOffer) {
  return JSON.stringify([key, visit_scope, artifact_generation]);
}
export function decodeOffer(value: string): SpellOffer {
  if (value.length > 16384) throw new Error("Spell offer is too long");
  const parts: unknown = JSON.parse(value);
  if (
    !Array.isArray(parts) ||
    parts.length !== 3 ||
    !parts.every((part) => typeof part === "string" && part.trim()) ||
    JSON.stringify(parts) !== value
  )
    throw new Error("Invalid spell offer");
  return { key: parts[0], visit_scope: parts[1], artifact_generation: parts[2] };
}
export type SearchFormState = {
  spellOffer?: SpellOffer;
  sort?: ResultSort;
  ranking?: SearchRanking;
  similarity?: SimilarityOptions;
  searchContent?: SearchContentScope;
  sourceSections?: SimilaritySourceSections;
  similarityGeneration?: string;
  query: string;
  mode: "browse" | "text_search" | "similar_records";
  similarSeed: string | null;
  similarLocation?: {
    embedded_path: OwnedContentLocator[];
    source_fingerprint?: string;
  };
  filter: QueryPredicate | null;
  filterError: string | null;
  /** Transient URL recovery state, excluded from requests and execution identity. */
  filterWasReset?: boolean;
  pageSize: number;
};
export const DEFAULT_SEARCH_STATE: SearchFormState = {
  query: "",
  similarSeed: null,
  mode: "browse",
  filter: null,
  filterError: null,
  pageSize: 25,
};
export function buildFilter(state: SearchFormState): QueryPredicate | null {
  return state.filter;
}
export function buildSearchRequest(
  state: SearchFormState,
  number: number,
  expected_artifact_generation: string | null = null,
  search_profile?: string,
  textMode: "hybrid" | "lexical" = "hybrid",
): SearchResultsRequest {
  if (state.filterWasReset)
    throw new Error("This search link must be reset before requesting results");
  if (state.filterError) throw new Error(state.filterError);
  if (state.similarSeed && state.query.trim()) throw new Error(SIMILAR_QUERY_CONFLICT);
  const page = { number, size: state.pageSize };
  const sortRequest = {
    spell_offer: state.spellOffer,
    ...(state.sort ? { sort: state.sort } : {}),
  };
  const seed = searchSeed(state);
  if (seed)
    return {
      search_profile,
      ...sortRequest,
      page,
      expected_artifact_generation:
        state.similarityGeneration ?? expected_artifact_generation,
      criteria: {
        kind: "similar_records",
        ...seedCriteria(seed),
        filter: state.filter,
        similarity: state.similarity,
        search_content: state.searchContent ?? "all",
        source_sections:
          state.similarity?.method === "baseline" ? undefined : state.sourceSections,
      },
    };
  return {
    search_profile,
    ...sortRequest,
    page,
    expected_artifact_generation,
    ranking: state.ranking ?? "score",
    criteria: state.query.trim()
      ? {
          kind: "text_search",
          query: state.query.trim(),
          filter: state.filter,
          mode: textMode,
          search_content: state.searchContent ?? "all",
        }
      : { kind: "list_records", filter: state.filter },
  };
}
export function hasExecutableSearch(state: SearchFormState): boolean {
  return (
    !state.filterWasReset &&
    !state.filterError &&
    (!!state.spellOffer ||
      !!state.similarSeed ||
      state.query.trim().length > 0 ||
      state.filter !== null)
  );
}
export function buildFilterDiscoveryContext(
  state: SearchFormState,
  search_profile?: string,
  expected_artifact_generation?: string,
): FilterDiscoveryContext {
  return {
    search_profile,
    expected_artifact_generation,
    kind: "filtered",
    spell_offer: state.spellOffer,
    filter: state.filter,
    text: state.query.trim() || null,
    ...(state.query.trim() ? { search_content: state.searchContent ?? "all" } : {}),
  };
}
export function buildSavedListFilterDiscoveryContext(
  list_ref: string,
  state: SearchFormState,
): FilterDiscoveryContext {
  return {
    kind: "saved_list",
    filter: state.filter,
    text: state.query.trim() || null,
    list_ref,
  };
}
export function encodeSearchState(state: SearchFormState): string {
  return encodeURIComponent(JSON.stringify(state));
}
export function searchStateQueryString(
  state: SearchFormState,
  search_profile?: string | null,
): string {
  const params = new URLSearchParams();
  if (search_profile != null) params.set("search_profile", search_profile);
  if (state.spellOffer) params.set("offer", encodeOffer(state.spellOffer));
  if (state.ranking) params.set("ranking", state.ranking);
  encodeResultSort(params, state.sort);
  if (state.query) params.set("q", state.query);
  const seed = searchSeed(state);
  if (seed) {
    params.set("similar", seed.record_key);
    const location = encodeSimilarityLocation(seed);
    if (location) params.set("similar_at", location);
  }
  if (state.similarSeed || state.query.trim())
    params.set("search_content", state.searchContent ?? "all");
  if (state.similarSeed && state.similarity) {
    const settings = state.similarity;
    params.set("similarity_method", settings.method);
    if (settings.method !== "baseline") {
      params.set("candidate_parts", settings.candidate_parts);
      params.set(
        "similarity_sections",
        state.sourceSections ?? (settings.parts ? "custom" : "all"),
      );
      if (settings.method === "passages")
        params.set("similarity_decay", String(settings.decay));
      if (settings.parts)
        for (const part of settings.parts) params.append("similarity_part", part);
      if (state.similarityGeneration)
        params.set("similarity_generation", state.similarityGeneration);
    }
  }
  if (state.filter) params.set("filter", encodeFilterUrl(state.filter));
  if (state.pageSize !== 25) params.set("limit", String(state.pageSize));
  return params.size ? "?" + params.toString() : "";
}
export function decodeSearchStateFromParams(
  params: URLSearchParams,
  surface: "search" | "saved_list" = "search",
  preferences: SearchPreferences = DEFAULT_SEARCH_PREFERENCES,
): SearchFormState {
  let filter: QueryPredicate | null = null;
  let filterError: string | null = null;
  let filterWasReset = false;
  try {
    const filters = params.getAll("filter");
    if (filters.some((value) => value !== filters[0]))
      throw new Error("Conflicting filters");
    const encoded = filters[0] ?? null;
    if (encoded !== null) filter = decodeFilterUrl(encoded);
  } catch {
    filterWasReset = true;
  }
  if (params.has("relationships")) {
    filter = null;
    filterWasReset = true;
  }
  let spellOffer: SpellOffer | undefined;
  if (surface === "search" && params.has("offer")) {
    try {
      if (params.getAll("offer").length !== 1) throw new Error();
      spellOffer = decodeOffer(params.get("offer")!);
    } catch {
      return {
        ...DEFAULT_SEARCH_STATE,
        filterError:
          "Unavailable spell offer. Return to Progression and reopen the choice.",
      };
    }
  }
  if (filterWasReset)
    return { ...DEFAULT_SEARCH_STATE, spellOffer, filterWasReset: true };
  const ranking = params.get("ranking") ?? preferences.ranking;
  if (!filterError && ranking !== "rrf" && ranking !== "score")
    filterError = UNKNOWN_SEARCH_RANKING;
  const pageSize = Number(params.get("limit") || 25);
  const similarSeed = params.get("similar")?.trim() || null;
  let similarLocation: SearchFormState["similarLocation"];
  if (params.has("similar_at")) {
    try {
      if (!similarSeed || params.getAll("similar_at").length !== 1) throw new Error();
      similarLocation = decodeSimilarityLocation(
        params.get("similar_at")!,
        similarSeed,
      );
    } catch {
      filterError = INVALID_SIMILARITY_SOURCE;
    }
  }
  if (
    (params.has("similarity_sections") && !similarSeed) ||
    params.getAll("similarity_sections").length > 1 ||
    params.getAll("search_content").length > 1
  )
    filterError = INVALID_SIMILARITY_SETTINGS;
  const populated = [...params.keys()].some((key) => key !== "search_profile");
  const rawContent =
    params.get("search_content") ?? (populated ? "all" : preferences.searchContent);
  if (rawContent !== "all" && rawContent !== "core")
    filterError = "Invalid search content in this search link";
  let sourceSections: SimilaritySourceSections | undefined;
  let similarity: SimilarityOptions | undefined;
  if (similarSeed) {
    try {
      similarity = decodeSimilarityOptions(params, preferences);
      const rawSections = params.get("similarity_sections");
      if (similarity.method === "baseline") {
        if (rawSections !== null) throw new Error(INVALID_SIMILARITY_SETTINGS);
      } else {
        sourceSections =
          rawSections === null
            ? similarity.parts
              ? "custom"
              : "all"
            : (rawSections as SimilaritySourceSections);
        if (
          !["all", "core", "custom"].includes(sourceSections) ||
          (sourceSections === "custom" ? !similarity.parts : similarity.parts !== null)
        )
          throw new Error(INVALID_SIMILARITY_SETTINGS);
      }
    } catch {
      filterError = INVALID_SIMILARITY_SETTINGS;
    }
  }
  if (similarSeed && params.get("q")?.trim()) filterError = SIMILAR_QUERY_CONFLICT;
  const { sort, sortError } = decodeResultSort(
    params,
    surface,
    Boolean(similarSeed || params.get("q")?.trim()),
  );
  filterError ??= sortError;
  return {
    ...DEFAULT_SEARCH_STATE,
    ...(spellOffer ? { spellOffer } : {}),
    ranking: ranking === "rrf" ? "rrf" : "score",
    searchContent: rawContent === "core" ? "core" : "all",
    ...(sourceSections ? { sourceSections } : {}),
    ...(sort ? { sort } : {}),
    query: params.get("q") || "",
    similarSeed,
    ...(similarLocation ? { similarLocation } : {}),
    ...(similarity ? { similarity } : {}),
    ...(params.get("similarity_generation")
      ? { similarityGeneration: params.get("similarity_generation")! }
      : {}),
    mode: similarSeed
      ? "similar_records"
      : params.get("q")?.trim()
        ? "text_search"
        : "browse",
    filter,
    filterError,
    pageSize:
      Number.isInteger(pageSize) && pageSize >= 1 && pageSize <= 100 ? pageSize : 25,
  };
}

function decodeSimilarityOptions(
  params: URLSearchParams,
  preferences: SearchPreferences,
): SimilarityOptions {
  const preferred = preferences.recordSimilarity;
  const method = params.get("similarity_method") ?? preferred.method;
  const hasContentOptions =
    params.has("candidate_parts") ||
    params.has("similarity_decay") ||
    params.has("similarity_part") ||
    params.has("similarity_generation");
  if (method === "baseline") {
    if (hasContentOptions) throw new Error(INVALID_SIMILARITY_SETTINGS);
    return { method };
  }
  if (method !== "passages" && method !== "content-average")
    throw new Error(INVALID_SIMILARITY_SETTINGS);
  const candidate_parts = params.get("candidate_parts") ?? preferred.candidateParts;
  if (candidate_parts !== "any" && candidate_parts !== "corresponding")
    throw new Error(INVALID_SIMILARITY_SETTINGS);
  const parts = params.has("similarity_part") ? params.getAll("similarity_part") : null;
  if (parts?.some((part) => !part) || (parts && !params.get("similarity_generation")))
    throw new Error(INVALID_SIMILARITY_SETTINGS);
  if (method === "content-average") {
    if (params.has("similarity_decay")) throw new Error(INVALID_SIMILARITY_SETTINGS);
    return { method, parts, candidate_parts };
  }
  const rawDecay = params.get("similarity_decay");
  const decay = rawDecay === null ? preferred.decay : Number(rawDecay);
  if (rawDecay?.trim() === "" || !Number.isFinite(decay) || decay < 0 || decay > 1)
    throw new Error(INVALID_SIMILARITY_SETTINGS);
  return { method, parts, candidate_parts, decay };
}

export const INVALID_SORT_SEED =
  "Random seed must be a whole number from 0 to 4294967295";
export const UNEXPECTED_SORT_SEED = "Seed is only available with Random order";

export function parseRandomSeed(value: string): number | null {
  if (!/^\d+$/.test(value)) return null;
  const seed = Number(value);
  return Number.isInteger(seed) && seed >= 0 && seed <= 4294967295 ? seed : null;
}

export function encodeResultSort(params: URLSearchParams, sort?: ResultSort): void {
  params.delete("sort");
  params.delete("seed");
  if (!sort) return;
  if (sort.kind === "attributes") {
    for (const rule of sort.rules)
      params.append("sort", `${rule.field}_${rule.direction}`);
  } else {
    params.set("sort", sort.kind);
    if (sort.kind === "random") params.set("seed", String(sort.seed));
  }
}

export function decodeResultSort(
  params: URLSearchParams,
  surface: "search" | "saved_list",
  semantic: boolean,
): { sort?: ResultSort; sortError: string | null } {
  const tokens = params.getAll("sort");
  const seeds = params.getAll("seed");
  if (tokens.length === 1 && tokens[0] === "random") {
    const seed = seeds.length === 1 ? parseRandomSeed(seeds[0]) : null;
    return seed === null
      ? { sortError: INVALID_SORT_SEED }
      : { sort: { kind: "random", seed }, sortError: null };
  }
  if (seeds.length) return { sortError: UNEXPECTED_SORT_SEED };
  if (!tokens.length) return { sortError: null };
  if (
    tokens.length === 1 &&
    (tokens[0] === "relevance" || tokens[0] === "saved_order")
  ) {
    const kind = tokens[0];
    return {
      sort: { kind },
      sortError:
        surface === "saved_list"
          ? kind === "relevance"
            ? INVALID_RESULT_SORT
            : null
          : kind === "saved_order" || !semantic
            ? INVALID_RESULT_SORT
            : null,
    };
  }
  const rules = tokens.map((token) => {
    const match = /^(name|level|unit_price)_(asc|desc)$/.exec(token);
    return match
      ? { field: match[1] as SortField, direction: match[2] as SortDirection }
      : null;
  });
  if (rules.some((rule) => !rule)) return { sortError: UNKNOWN_RESULT_SORT };
  const validRules = rules.filter((rule) => rule !== null);
  if (
    validRules.length > 3 ||
    new Set(validRules.map((rule) => rule.field)).size !== validRules.length
  )
    return { sortError: INVALID_RESULT_SORT };
  return { sort: { kind: "attributes", rules: validRules }, sortError: null };
}

export function isResultSortError(error: string | null): boolean {
  return [
    UNKNOWN_RESULT_SORT,
    INVALID_RESULT_SORT,
    INVALID_SORT_SEED,
    UNEXPECTED_SORT_SEED,
  ].some((value) => value === error);
}

/** Resolve display/response identity without changing optional URL intent. */
export function effectiveResultSort(
  state: Pick<SearchFormState, "sort" | "query" | "similarSeed">,
  surface: "search" | "saved_list" = "search",
): ResultSort {
  return (
    state.sort ??
    (surface === "saved_list"
      ? { kind: "saved_order" }
      : state.query.trim() || state.similarSeed
        ? { kind: "relevance" }
        : { kind: "attributes", rules: [{ field: "name", direction: "asc" }] })
  );
}

/** Keep the browse order while text or Similar has its own active order. */
export function browseSortForRankedSearch(
  search: SearchFormState,
  remembered: BrowseResultSort | undefined,
): BrowseResultSort | undefined {
  if (search.query.trim() || search.similarSeed) return remembered;
  const { sort } = search;
  return sort?.kind === "attributes" || sort?.kind === "random" ? sort : undefined;
}

/** Removing a semantic criterion retires Relevance; explicit attributes stay sticky. */
export function normalizeSortTransition(
  previous: SearchFormState,
  next: SearchFormState,
): SearchFormState {
  return next.sort?.kind === "relevance" &&
    !next.query.trim() &&
    !next.similarSeed &&
    Boolean(previous.query.trim() || previous.similarSeed)
    ? { ...next, sort: undefined }
    : next;
}

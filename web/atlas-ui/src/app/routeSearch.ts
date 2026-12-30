import { decodeOffer } from "../shared/filters/searchState";
import {
  progressionLocation,
  progressionResultsSearch,
  progressionSearch,
} from "./progressionLocation";
import { redirect, type ParsedLocation } from "@tanstack/react-router";
import { normalizeTagFilters } from "../shared/savedTags";
import {
  decodeSearchStateFromParams,
  parseRandomSeed,
} from "../shared/filters/searchState";
import { decodeSimilarityLocation } from "../shared/search/similaritySource";
import { encodeReadingAddress } from "./readingUrl";
import {
  readingView,
  definitionReading,
  selectedNavigation,
  stringifySearchParams,
  validateReadingSearch,
  type AtlasSearchParams,
} from "./urlState";

export type RouteSearchKind =
  | "search"
  | "search_record"
  | "list"
  | "list_record"
  | "record"
  | "trait"
  | "definition"
  | "lists"
  | "character"
  | "progression"
  | "encounters"
  | "empty";
export type DirectoryInput = {
  query?: string;
  include?: string[];
  exclude?: string[];
  view?: "active" | "archived" | "all";
};
export type DirectoryKind = "lists" | "encounters";

export class RouteSearchError extends Error {
  constructor(parameter: string) {
    super(`This link contains an invalid or conflicting ${parameter} parameter.`);
    this.name = "RouteSearchError";
  }
}

function singleton(search: AtlasSearchParams, key: string): string | undefined {
  const value = search[key];
  if (!Array.isArray(value)) return value;
  if (value.some((entry) => entry !== value[0])) throw new RouteSearchError(key);
  return value[0];
}

function integer(
  value: string | undefined,
  min: number,
  max: number,
  fallback: number,
) {
  if (!value || !/^\d+$/.test(value)) return fallback;
  const parsed = Number(value);
  return Number.isSafeInteger(parsed) && parsed >= min && parsed <= max
    ? parsed
    : fallback;
}

export function searchPage(search: AtlasSearchParams): number {
  const value = search.page;
  if (Array.isArray(value) && value.some((entry) => entry !== value[0])) return 1;
  return integer(Array.isArray(value) ? value[0] : value, 1, 4_294_967_295, 1);
}

function tags(search: AtlasSearchParams, key: string): string[] {
  const value = search[key];
  return normalizeTagFilters(
    Array.isArray(value) ? value : value === undefined ? [] : [value],
  );
}

export function directorySearch(
  kind: DirectoryKind,
  search: AtlasSearchParams,
): Required<DirectoryInput> {
  const view = singleton(search, "view");
  if (view !== undefined && view !== "active" && view !== "archived" && view !== "all")
    throw new RouteSearchError("view");
  const legacyAll =
    kind === "lists" && singleton(search, "include_archived") === "true";
  return {
    query: singleton(search, "q")?.trim() ?? "",
    include: tags(search, "tag"),
    exclude: tags(search, "exclude_tag"),
    view: view ?? (legacyAll ? "all" : "active"),
  };
}

export type CharacterAbilityView =
  { kind: "links" } | { kind: "read" | "find"; abilityKey: string; query?: string };

export function characterAbilityView(
  search: AtlasSearchParams,
): CharacterAbilityView | null {
  const abilityKey = singleton(search, "ability")?.trim();
  const kind = singleton(search, "view");
  if (kind === "links") return { kind };
  if (kind !== undefined && kind !== "read" && kind !== "find")
    throw new RouteSearchError("view");
  if (!abilityKey || !kind) return null;
  const query = kind === "find" ? singleton(search, "q")?.trim() : undefined;
  return { kind, abilityKey, query };
}

export function characterAbilitySearch(
  view?: CharacterAbilityView | null,
): AtlasSearchParams {
  if (!view) return {};
  if (view.kind === "links") return { view: view.kind };
  const search: AtlasSearchParams = { ability: view.abilityKey, view: view.kind };
  if (view.kind === "find" && view.query !== undefined) search.q = view.query.trim();
  return search;
}

function readingSearch(search: AtlasSearchParams): AtlasSearchParams {
  validateReadingSearch(search);
  const selected = selectedNavigation(search, "");
  const landing = selectedNavigation(search, "", "focus");
  const result: AtlasSearchParams = {};
  if (selected) {
    if (selected.spell_rank !== undefined) result.rank = String(selected.spell_rank);
    const at = encodeReadingAddress("", selected, false);
    if (at !== undefined) result.at = at;
  }
  if (landing) {
    const focus = encodeReadingAddress("", landing, true);
    if (focus !== undefined) result.focus = focus;
  }
  const scenario = singleton(search, "scenario_use");
  if (scenario && /^[^~]+~[a-z0-9-]{1,128}$/.test(scenario))
    result.scenario_use = scenario;
  const view = readingView(search);
  const definition = definitionReading(search);
  if (definition.definitionKey) result.definition_key = definition.definitionKey;
  if (view.view === "explore") result.record_view = "explore";
  if (view.tab) result.record_tab = view.tab;
  if (view.progressionGraph) result.record_progression_view = "graph";
  return result;
}

function filterTransport(search: AtlasSearchParams, key: "filter" | "relationships") {
  const value = search[key];
  return Array.isArray(value) && value.every((entry) => entry === value[0])
    ? value[0]
    : value;
}

export function canonicalRouteSearch(
  kind: RouteSearchKind,
  search: AtlasSearchParams,
): AtlasSearchParams {
  if (retiredSimilaritySearch(kind, search)) return {};
  if (failedFilterTransport(kind, search)) return search;
  const result: AtlasSearchParams = {};
  if (kind === "empty") return result;
  if (kind === "progression") {
    const state = progressionLocation(search);
    if (state.invalid) return search;
    return state.subject
      ? progressionSearch(state.subject, state.mode, state.focus)
      : progressionResultsSearch(state.results);
  }
  if (kind === "character") return characterAbilitySearch(characterAbilityView(search));
  if (kind === "lists" || kind === "encounters") {
    const state = directorySearch(kind, search);
    if (state.query) result.q = state.query;
    if (state.include.length) result.tag = state.include;
    if (state.exclude.length) result.exclude_tag = state.exclude;
    if (state.view !== "active") result.view = state.view;
    return result;
  }
  const isSearch = kind === "search" || kind === "search_record";
  const isList = kind === "list" || kind === "list_record";
  const reading =
    kind === "record" || kind === "search_record" || kind === "list_record";
  const exact = reading ? readingSearch(search) : {};
  if (isSearch || kind === "trait") {
    const profile = singleton(search, "search_profile")?.trim();
    if (profile) result.search_profile = profile;
  }
  if (isSearch) {
    if (search.offer !== undefined) {
      const offer = singleton(search, "offer");
      try {
        decodeOffer(offer ?? "");
      } catch {
        throw new RouteSearchError("spell offer");
      }
      result.offer = offer!;
    }
    // Explicit settings remain authoritative over remembered browser preferences.
    for (const key of [
      "ranking",
      "search_content",
      "similarity_method",
      "candidate_parts",
      "similarity_sections",
      "similarity_decay",
      "similarity_generation",
      "similar_at",
    ] as const) {
      const value = singleton(search, key);
      if (value !== undefined) result[key] = value;
    }
    if (result.similar_at !== undefined) {
      const key = singleton(search, "similar")?.trim();
      try {
        if (!key) throw new Error();
        decodeSimilarityLocation(result.similar_at as string, key);
      } catch {
        throw new RouteSearchError("comparison source");
      }
    }
    const parts = search.similarity_part;
    if (parts !== undefined) result.similarity_part = parts;
  }
  if (isSearch || isList) {
    const q = singleton(search, "q")?.trim();
    if (q) result.q = q;
    if (isSearch) {
      const similar = singleton(search, "similar")?.trim();
      if (similar) result.similar = similar;
    }
    for (const key of ["filter", "relationships"] as const) {
      const value = filterTransport(search, key);
      if (value !== undefined) result[key] = value;
    }
  }
  if (isSearch || isList || kind === "trait") {
    const sort = search.sort;
    if (sort !== undefined) result.sort = sort;
    const seed = singleton(search, "seed");
    if (seed !== undefined) result.seed = String(parseRandomSeed(seed) ?? seed);
  }
  if (isSearch) {
    const size = integer(singleton(search, "limit"), 1, 100, 25);
    if (size !== 25) result.limit = String(size);
    singleton(search, "page");
    const page = searchPage(search);
    if (page !== 1) result.page = String(page);
  }
  return { ...result, ...exact };
}

function retiredSimilaritySearch(kind: RouteSearchKind, search: AtlasSearchParams) {
  if (kind !== "search" && kind !== "search_record") return false;
  const value = search.similar;
  if (Array.isArray(value) && value.some((entry) => entry !== value[0])) return false;
  return singleton(search, "similar")?.trim().startsWith("trait:") ?? false;
}

export function failedFilterTransport(
  kind: RouteSearchKind,
  search: AtlasSearchParams,
): boolean {
  if (!["search", "search_record", "list", "list_record"].includes(kind)) return false;
  if (retiredSimilaritySearch(kind, search)) return false;
  if (search.filter === undefined && search.relationships === undefined) return false;
  return (
    decodeSearchStateFromParams(new URLSearchParams(stringifySearchParams(search)))
      .filterWasReset === true
  );
}

export function routeSearch(kind: RouteSearchKind) {
  return {
    validateSearch: (search: AtlasSearchParams) => canonicalRouteSearch(kind, search),
    beforeLoad: ({ location }: { location: ParsedLocation }) => {
      if (failedFilterTransport(kind, location.search)) return;
      const search = canonicalRouteSearch(kind, location.search);
      const query = stringifySearchParams(search);
      if (query !== location.searchStr) {
        const hash = location.href.includes("#")
          ? location.href.slice(location.href.indexOf("#"))
          : "";
        throw redirect({
          href: location.pathname + query + hash,
          replace: true,
          resetScroll: false,
          state: true,
        });
      }
    },
  };
}

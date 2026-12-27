import type { ProgressionTarget } from "./progressionLocation";
import {
  progressionSearch,
  progressionResultsSearch,
  type ProgressionResults,
  type ProgressionMode,
  type ProgressionFocus,
} from "./progressionLocation";
import { linkOptions } from "@tanstack/react-router";
import type { RecordNavigationView } from "../generated/atlas";
import {
  parseSearchParams,
  type AtlasSearchParams,
  type ReadingViewInput,
  type DefinitionReadingInput,
} from "./urlState";
import { encodeReadingAddress } from "./readingUrl";
import {
  canonicalRouteSearch,
  characterAbilitySearch,
  type CharacterAbilityView,
  type DirectoryInput,
} from "./routeSearch";

export type RecordPageInput = ReadingViewInput &
  DefinitionReadingInput & {
    recordKey: string;
    selection?: RecordNavigationView;
    landing?: RecordNavigationView;
    section?: string;
  };
export type ListPageInput = ReadingViewInput & {
  slug: string;
  query?: string;
  selectedRecordKey: string | null;
  selection?: RecordNavigationView;
  landing?: RecordNavigationView;
};
export type TraitPageInput = { traitKey: string; query?: string };
export type SearchPageInput = ReadingViewInput & {
  selectedRecordKey?: string | null;
  query?: string;
  selection?: RecordNavigationView;
  landing?: RecordNavigationView;
  page?: number;
};

function readingSearch(
  input: ReadingViewInput &
    DefinitionReadingInput & {
      recordKey?: string | null;
      query?: string;
      selection?: RecordNavigationView;
      landing?: RecordNavigationView;
    },
): AtlasSearchParams {
  const search = parseSearchParams(input.query ?? "");
  for (const key of [
    "selection",
    "landing",
    "rank",
    "at",
    "focus",
    "record_view",
    "record_tab",
    "record_progression_view",
    "definition_key",
  ])
    delete search[key];
  if (!input.recordKey) return search;
  if (input.selection) {
    const at = encodeReadingAddress(input.recordKey, input.selection, false);
    if (input.selection.spell_rank !== undefined)
      search.rank = String(input.selection.spell_rank);
    if (at !== undefined) search.at = at;
  }
  if (input.landing) {
    const focus = encodeReadingAddress(input.recordKey, input.landing, true);
    if (focus !== undefined) search.focus = focus;
  }
  if (input.view === "explore") search.record_view = "explore";
  if (input.tab) search.record_tab = input.tab;
  if (input.progressionGraph) search.record_progression_view = "graph";
  if (input.definitionKey) search.definition_key = input.definitionKey;
  return search;
}
export function equipmentFamilyDestination(familyId: string) {
  return linkOptions({
    to: "/families/equipment/$familyId",
    params: { familyId },
  });
}

export function creatureFamilyDestination(familyId: string) {
  return linkOptions({
    to: "/families/creatures/$familyId",
    params: { familyId },
  });
}

export function recordDestination(input: RecordPageInput) {
  return linkOptions({
    to: "/records/$recordKey",
    params: { recordKey: input.recordKey },
    search: canonicalRouteSearch("record", readingSearch(input)),
    hash: input.section ? encodeURIComponent(input.section) : "",
  });
}
export function recordProgressionDestination(
  selection: RecordNavigationView,
  graph = false,
) {
  return recordDestination({
    recordKey: selection.record_key,
    selection,
    view: "explore",
    tab: "progression",
    progressionGraph: graph ? true : undefined,
  });
}

export function searchDestination(input: SearchPageInput = {}) {
  const params = readingSearch({ ...input, recordKey: input.selectedRecordKey });
  if (input.page !== undefined) params.page = String(input.page);
  const search = canonicalRouteSearch(
    input.selectedRecordKey ? "search_record" : "search",
    params,
  );
  return input.selectedRecordKey
    ? linkOptions({
        to: "/search/records/$recordKey",
        params: { recordKey: input.selectedRecordKey },
        search,
      })
    : linkOptions({ to: "/search", search });
}
export function listDestination(input: ListPageInput) {
  const search = canonicalRouteSearch(
    input.selectedRecordKey ? "list_record" : "list",
    readingSearch({ ...input, recordKey: input.selectedRecordKey }),
  );
  return input.selectedRecordKey
    ? linkOptions({
        to: "/lists/$slug/records/$recordKey",
        params: { slug: input.slug, recordKey: input.selectedRecordKey },
        search,
      })
    : linkOptions({ to: "/lists/$slug", params: { slug: input.slug }, search });
}
export function traitDestination(input: TraitPageInput) {
  return linkOptions({
    to: "/traits/$traitKey",
    params: { traitKey: input.traitKey },
    search: canonicalRouteSearch("trait", parseSearchParams(input.query ?? "")),
  });
}
export function definitionDestination(input: { definitionKey: string }) {
  return input.definitionKey.startsWith("trait:")
    ? traitDestination({ traitKey: input.definitionKey })
    : linkOptions({
        to: "/definitions/$definitionKey",
        params: { definitionKey: input.definitionKey },
        search: canonicalRouteSearch("definition", {}),
      });
}
function directoryParams(input: DirectoryInput) {
  return {
    q: input.query,
    tag: input.include,
    exclude_tag: input.exclude,
    view: input.view,
  };
}
export function listsDestination(input: DirectoryInput = {}) {
  return linkOptions({
    to: "/lists",
    search: canonicalRouteSearch("lists", directoryParams(input)),
  });
}
export function encountersDestination(input: DirectoryInput = {}) {
  return linkOptions({
    to: "/encounters",
    search: canonicalRouteSearch("encounters", directoryParams(input)),
  });
}
export function listEditDestination(input: { slug: string }) {
  return linkOptions({ to: "/lists/$slug/edit", params: { slug: input.slug } });
}
export function encounterDestination(input: { slug: string }) {
  return linkOptions({ to: "/encounters/$slug", params: { slug: input.slug } });
}
export function encounterEditDestination(input: { slug: string }) {
  return linkOptions({ to: "/encounters/$slug/edit", params: { slug: input.slug } });
}

export function partiesDestination() {
  return linkOptions({ to: "/parties" });
}
export function partyDestination(partyKey: string) {
  return linkOptions({ to: "/parties/$partyKey", params: { partyKey } });
}
export function charactersDestination() {
  return linkOptions({ to: "/characters" });
}
export function characterDestination(
  characterKey: string,
  view?: CharacterAbilityView,
) {
  return linkOptions({
    to: "/characters/$characterKey",
    params: { characterKey },
    search: characterAbilitySearch(view),
  });
}

export function progressionDestination(
  subject: ProgressionTarget,
  mode?: ProgressionMode,
  focus?: ProgressionFocus,
) {
  return linkOptions({
    to: "/characters/progression",
    search: progressionSearch(subject, mode, focus),
  });
}

export function progressionResultsDestination(results?: ProgressionResults) {
  return linkOptions({
    to: "/characters/progression",
    search: progressionResultsSearch(results),
  });
}

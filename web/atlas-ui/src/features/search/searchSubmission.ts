import type { HistoryState } from "@tanstack/react-router";
import type { SearchUpdateIntent } from "../../shared/filters/filterControls";
import {
  browseSortForRankedSearch,
  decodeSearchStateFromParams,
  SIMILAR_QUERY_CONFLICT,
  searchStateQueryString,
  type BrowseResultSort,
  type SearchFormState,
} from "../../shared/filters/searchState";
import { sameSimilaritySeed, searchSeed } from "../../shared/search/similaritySource";

/** Ignore reader, paging and profile changes without merging distinct invalid URLs. */
export function urlCriteria(query: string) {
  const decoded = decodeSearchStateFromParams(new URLSearchParams(query));
  return JSON.stringify([
    searchStateQueryString(decoded),
    decoded.filterError,
    decoded.filterWasReset,
  ]);
}

/** A canonical record address navigates without changing the submitted criteria. */
export function prepareSearchSubmission(
  previous: SearchFormState,
  input: SearchFormState,
  intent: SearchUpdateIntent,
  remembered: BrowseResultSort | undefined,
) {
  const query = input.query.trim();
  if (
    !previous.spellOffer &&
    input.query !== previous.query &&
    /^[^:\s]+:[^:\s]+$/u.test(query)
  )
    return { kind: "record" as const, recordKey: query };

  const next: SearchFormState = {
    ...input,
    spellOffer: previous.spellOffer,
    query,
    similarSeed: query ? null : input.similarSeed,
    mode: query ? "text_search" : input.similarSeed ? "similar_records" : "browse",
  };
  if (previous.similarSeed && !next.similarSeed) {
    next.similarity = undefined;
    next.similarLocation = undefined;
    next.similarityGeneration = undefined;
    next.sourceSections = undefined;
  }
  if (
    next.filterError === SIMILAR_QUERY_CONFLICT &&
    (next.query !== previous.query || next.similarSeed !== previous.similarSeed)
  )
    next.filterError = null;

  // Only entering text or returning to browse changes the remembered browse order.
  let state: true | ((history: HistoryState) => HistoryState) = true;
  if (query && !previous.query.trim()) {
    next.sort = undefined;
    const sort = browseSortForRankedSearch(previous, remembered);
    state = (history) => ({ ...history, atlasSearchBrowseSort: sort });
  } else if (
    next.mode === "browse" &&
    (previous.query.trim() || previous.similarSeed)
  ) {
    next.sort = remembered;
    state = (history) => ({ ...history, atlasSearchBrowseSort: undefined });
  }
  return {
    kind: "search" as const,
    search: next,
    replace:
      intent !== "recover" &&
      sameSimilaritySeed(searchSeed(previous), searchSeed(next)),
    state,
  } as const;
}

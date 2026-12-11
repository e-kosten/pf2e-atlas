import { describe, expect, it } from "vitest";
import { DEFAULT_SEARCH_STATE } from "../../shared/filters/searchState";
import { savedListFilterRequest } from "./useSavedListFilters";

describe("Saved List request", () => {
  it("uses endpoint inputs and preserves explicit random order", () => {
    const state = {
      ...DEFAULT_SEARCH_STATE,
      mode: "text_search" as const,
      query: "  heal ",
      sort: { kind: "random" as const, seed: 7 },
    };
    const request = savedListFilterRequest(state);
    expect(request).toEqual({ query: "heal", sort: { kind: "random", seed: 7 } });
    expect(
      savedListFilterRequest({
        ...state,
        query: "heal",
        pageSize: 50,
        ranking: "rrf",
        searchContent: "core",
      }),
    ).toEqual(request);
  });
});

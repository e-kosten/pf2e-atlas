import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderHook } from "@testing-library/react";
import { createElement, type PropsWithChildren } from "react";
import { describe, expect, it } from "vitest";
import { DEFAULT_SEARCH_STATE } from "../../shared/filters/searchState";
import {
  savedListFilterRequest,
  useSavedListFilterDiscovery,
} from "./useSavedListFilters";

describe("Saved List request", () => {
  it("uses endpoint inputs and preserves explicit random order", () => {
    const state = {
      ...DEFAULT_SEARCH_STATE,
      mode: "text_search" as const,
      query: "  heal ",
      sort: { kind: "random" as const, seed: 7 },
    };
    const expected = {
      query: "heal",
      sort: { kind: "random", seed: 7 },
    };
    expect(savedListFilterRequest(state)).toStrictEqual(expected);
    expect(
      savedListFilterRequest({
        ...state,
        query: "heal",
        pageSize: 50,
        ranking: "rrf",
        searchContent: "core",
      }),
    ).toStrictEqual(expected);
  });
});

it("enables saved-list discovery without a Search model", () => {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  client.setQueryData(
    ["filter-discovery", "editor", false, undefined, DEFAULT_SEARCH_STATE.filter],
    { view: { artifact_generation: "test-generation" }, toolbarKey: null },
  );
  const wrapper = ({ children }: PropsWithChildren) =>
    createElement(QueryClientProvider, { client }, children);
  const { result, rerender } = renderHook(
    ({ ready }) => useSavedListFilterDiscovery("list-1", DEFAULT_SEARCH_STATE, ready),
    { initialProps: { ready: false }, wrapper },
  );

  expect(result.current.filterCountsEnabled).toBe(false);
  rerender({ ready: true });
  expect(result.current.filterCountsEnabled).toBe(true);
  expect(result.current.filterApplicabilityCurrent).toBe(true);
  expect(result.current.vocabularyScope).toEqual({
    kind: "saved_list",
    list_ref: "list-1",
  });
  expect(result.current.filterCountQueryKey).toEqual([
    "saved-list-filter-discovery",
    "list-1",
  ]);
  expect(result.current.filterDiscoveryContext).toEqual({
    kind: "saved_list",
    list_ref: "list-1",
    filter: DEFAULT_SEARCH_STATE.filter,
    text: null,
  });
});

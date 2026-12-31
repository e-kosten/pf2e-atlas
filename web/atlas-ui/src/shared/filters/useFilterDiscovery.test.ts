import { DEFAULT_SEARCH_STATE } from "./searchState";
import {
  findClauseIds,
  useFilterDiscovery,
  useReplacementFields,
  useFilterOptionCounts,
  useFilterVocabulary,
  useKindOverflowCounts,
} from "./useFilterDiscovery";
import type {
  FilterDiscoveryContext,
  QueryPredicate,
  QueryRelationship,
} from "../../generated/atlas";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import { createElement, type ReactNode } from "react";
import { editorFixture, fieldFixture } from "../../test/fixtures";
import { invalidateSavedListQueries } from "../../features/lists/savedListQueries";

const api = vi.hoisted(() => ({
  discoverFilterEditor: vi.fn(),
  discoverFilterApplicability: vi.fn(),
  discoverFilterCounts: vi.fn(),
  discoverFilterValues: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));
function wrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return function QueryWrapper({ children }: { children: ReactNode }) {
    return createElement(QueryClientProvider, { client }, children);
  };
}
const context: FilterDiscoveryContext = {
  kind: "filtered",
  search_profile: "bge-base",
  expected_artifact_generation: "generation-a",
  filter: null,
  text: null,
};
const relationship: QueryRelationship = {
  direction: "incoming",
  include_contents: true,
  selection: {
    record_key: "items:armor",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: "checked-source",
  },
};
const relationshipContext: FilterDiscoveryContext = {
  ...context,
  filter: {
    kind: "relationship" as const,
    clause_id: "link-0",
    relationship: relationship,
  },
};
function response(profile = "bge-base", generation = "generation-a", count = 3) {
  return {
    search_profile: profile,
    artifact_generation: generation,
    counts: {
      status: "available",
      value: {
        field: "traits",
        options: [
          { value: "fire", distinct_roots: count, selected: false },
          { value: "zero", distinct_roots: 0, selected: false },
        ],
        total_values: 2,
        exhaustive: true,
        count_basis: "exact counterfactual displayed roots",
      },
    },
  };
}
beforeEach(() => {
  vi.clearAllMocks();
  api.discoverFilterEditor.mockResolvedValue(
    editorFixture([fieldFixture("traits", "set")]),
  );
  api.discoverFilterCounts.mockResolvedValue(response());
  api.discoverFilterValues.mockImplementation((request) =>
    Promise.resolve({
      kind: "vocabulary",
      artifact_generation: "generation-a",
      scope: request.scope,
      values: {
        field: request.field_id,
        options: [{ value: "fire" }],
        selected_values: request.selected_values,
        total_values: 90,
        basis: "product_artifact",
      },
    }),
  );
});
it("addresses root and child clauses separately without semantic eligibility guesses", () => {
  const predicate: QueryPredicate = {
    kind: "all_of",
    children: [
      { kind: "compare", clause_id: "root", field: "level", op: "eq", value: 4 },
      {
        kind: "exists",
        collection: "embedded.equipment",
        scope_id: "items",
        predicate: {
          kind: "compare",
          clause_id: "child",
          field: "level",
          op: "eq",
          value: 2,
        },
      },
    ],
  };
  expect(findClauseIds(predicate, "level")).toEqual(["root"]);
  expect(findClauseIds(predicate, "level", "embedded.equipment")).toEqual(["child"]);
});
it("loads catalog without page-load count fanout", async () => {
  const { result } = renderHook(
    () => useFilterDiscovery({ context, queryKeyPrefix: ["catalog"] }),
    { wrapper: wrapper() },
  );
  await waitFor(() => expect(result.current.filterEditor).toBeDefined());
  expect(api.discoverFilterCounts).not.toHaveBeenCalled();
  expect(result.current.errorMessage).toBeNull();
});
it("retains field definitions without trusting applicability from a previous filter", async () => {
  const previous = editorFixture([fieldFixture("physical.base_type", "string")]);
  previous.groups[0].fields[0].applicable = false;
  api.discoverFilterEditor.mockResolvedValue(previous);
  const { result, rerender } = renderHook(
    (filter: QueryPredicate | null) =>
      useFilterDiscovery({
        context: { ...context, filter },
        queryKeyPrefix: ["catalog"],
      }),
    { wrapper: wrapper(), initialProps: null as QueryPredicate | null },
  );
  await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
  let finish!: (editor: typeof previous) => void;
  api.discoverFilterEditor.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  rerender({ kind: "in", field: "kind", values: ["all_equipment"] });
  expect(result.current.filterEditor?.groups).toEqual(previous.groups);
  expect(result.current.filterApplicabilityCurrent).toBe(false);
  await waitFor(() => expect(finish).toBeDefined());
  finish(editorFixture([fieldFixture("physical.base_type", "string")]));
  await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
  expect(result.current.filterEditor?.groups[0].fields[0].applicable).toBe(true);
});

it("keeps Search toolbar discovery separate from other editor surfaces", async () => {
  const base = editorFixture([
    fieldFixture("kind"),
    fieldFixture("spell.rank", "number"),
  ]);
  api.discoverFilterEditor.mockImplementation((request) =>
    Promise.resolve(
      request.include_search_toolbar
        ? {
            ...base,
            search_toolbar: {
              fields: [{ field_id: "spell.rank", label: "Rank" }],
              retained_fields: [],
              has_refinements: false,
            },
          }
        : base,
    ),
  );
  const { result, rerender } = renderHook(
    (includeSearchToolbar: boolean) =>
      useFilterDiscovery({
        context,
        queryKeyPrefix: ["catalog"],
        includeSearchToolbar,
      }),
    { wrapper: wrapper(), initialProps: true },
  );
  await waitFor(() =>
    expect(result.current.filterEditor?.search_toolbar).toBeDefined(),
  );
  rerender(false);
  expect(result.current.filterEditor?.search_toolbar).toBeUndefined();
  await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
  expect(api.discoverFilterEditor).toHaveBeenCalledTimes(2);
});

it("distinguishes Kind continuity from exact discovery readiness", async () => {
  const base = editorFixture([
    fieldFixture("kind"),
    fieldFixture("spell.rank", "number"),
  ]);
  const current = {
    ...base,
    search_toolbar: {
      fields: [{ field_id: "spell.rank", label: "Rank" }],
      retained_fields: [],
      has_refinements: false,
    },
  };
  api.discoverFilterEditor.mockResolvedValueOnce(current);
  api.discoverFilterEditor.mockImplementation(() => new Promise(() => {}));
  const kind: QueryPredicate = { kind: "in", field: "kind", values: ["spell"] };
  const { result, rerender } = renderHook(
    (filter: QueryPredicate) =>
      useFilterDiscovery({
        context: { ...context, filter },
        queryKeyPrefix: ["catalog"],
        includeSearchToolbar: true,
      }),
    { wrapper: wrapper(), initialProps: kind as QueryPredicate },
  );
  await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
  rerender({
    kind: "all_of",
    children: [kind, { kind: "compare", field: "spell.rank", op: "eq", value: 2 }],
  });
  expect(result.current.filterApplicabilityCurrent).toBe(false);
  expect(result.current.filterToolbarKindMatches).toBe(true);
  rerender({ kind: "in", field: "kind", values: ["background"] });
  expect(result.current.filterToolbarKindMatches).toBe(false);
});

it("requests only active bounded page literals and preserves known zero versus missing", async () => {
  const { result, rerender } = renderHook(
    ({ open, values }) =>
      useFilterOptionCounts(context, "traits", null, values, open, 3),
    {
      wrapper: wrapper(),
      initialProps: {
        open: false,
        values: ["fire", "zero", "fire", "retained", "overflow"],
      },
    },
  );
  expect(api.discoverFilterCounts).not.toHaveBeenCalled();
  rerender({ open: true, values: ["fire", "zero", "fire", "retained", "overflow"] });
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(3));
  expect(result.current.counts.get("zero")).toBe(0);
  expect(result.current.counts.has("retained")).toBe(false);
  expect(api.discoverFilterCounts).toHaveBeenCalledWith(
    {
      context,
      field_id: "traits",
      clause_id: null,
      values: ["fire", "zero", "retained"],
    },
    expect.any(AbortSignal),
  );
});
it("does not request text-aware or unavailable execution contexts", () => {
  renderHook(
    () =>
      useFilterOptionCounts(
        { ...context, text: "dragon" },
        "traits",
        null,
        ["fire"],
        true,
        128,
      ),
    { wrapper: wrapper() },
  );
  renderHook(
    () => useFilterOptionCounts(undefined, "traits", null, ["fire"], true, 128),
    { wrapper: wrapper() },
  );
  expect(api.discoverFilterCounts).not.toHaveBeenCalled();
});
it("abandons a count read when its popup closes without issuing a disabled request", async () => {
  let signal!: AbortSignal;
  api.discoverFilterCounts.mockImplementationOnce((_request, activeSignal) => {
    signal = activeSignal;
    return new Promise(() => {});
  });
  const { result, rerender } = renderHook(
    ({ open }) => useFilterOptionCounts(context, "traits", null, ["fire"], open, 128),
    { wrapper: wrapper(), initialProps: { open: true } },
  );
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1));
  rerender({ open: false });
  expect(signal.aborted).toBe(true);
  expect(result.current.counts.size).toBe(0);
  expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1);
});
it.each(["unavailable", "error"])(
  "keeps %s optional counts absent while vocabulary is usable",
  async (kind) => {
    if (kind === "unavailable")
      api.discoverFilterCounts.mockResolvedValue({
        ...response(),
        counts: { status: "unavailable", reason: "negative_condition" },
      });
    else api.discoverFilterCounts.mockRejectedValue(new Error("SQL failure"));
    const { result } = renderHook(
      () => ({
        optionCounts: useFilterOptionCounts(
          context,
          "traits",
          "negative",
          ["fire"],
          true,
          128,
        ),
        values: useFilterVocabulary({ kind: "artifact" }, "traits", "", 0, [
          "retained",
        ]),
      }),
      { wrapper: wrapper() },
    );
    await waitFor(() => expect(result.current.values.data).toBeDefined());
    expect(api.discoverFilterCounts).toHaveBeenCalledOnce();
    await waitFor(() =>
      expect(result.current.optionCounts.pendingValues).toBeUndefined(),
    );
    expect(result.current.optionCounts.counts.size).toBe(0);
    expect(result.current.values.data?.values.selected_values).toEqual(["retained"]);
  },
);
it("isolates late context/profile/generation/page completions and aborts abandoned requests", async () => {
  let finish!: (value: unknown) => void;
  let oldSignal!: AbortSignal;
  api.discoverFilterCounts
    .mockImplementationOnce((_request, signal) => {
      oldSignal = signal;
      return new Promise((resolve) => {
        finish = resolve;
      });
    })
    .mockResolvedValue(response("embeddinggemma", "generation-b", 9));
  const { result, rerender } = renderHook(
    ({ activeContext, values }) =>
      useFilterOptionCounts(activeContext, "traits", null, values, true, 128),
    { wrapper: wrapper(), initialProps: { activeContext: context, values: ["fire"] } },
  );
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1));
  rerender({
    activeContext: {
      ...context,
      search_profile: "embeddinggemma",
      expected_artifact_generation: "generation-b",
      filter: { kind: "in", field: "kind", values: ["spell"] },
    },
    values: ["fire", "zero"],
  });
  expect(result.current.counts.size).toBe(0);
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(9));
  expect(oldSignal.aborted).toBe(true);
  await act(async () => finish(response()));
  expect(result.current.counts.get("fire")).toBe(9);
});
it.each([
  ["embeddinggemma", "generation-a"],
  ["bge-base", "old-generation"],
])("never shows mismatched response identity %s/%s", async (profile, generation) => {
  api.discoverFilterCounts.mockResolvedValue(response(profile, generation));
  const { result } = renderHook(
    () => useFilterOptionCounts(context, "traits", null, ["fire"], true, 128),
    { wrapper: wrapper() },
  );
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(result.current.pendingValues).toBeUndefined());
  expect(result.current.counts.size).toBe(0);
});
it("keeps count-free scoped search/paging and separately retained selections", async () => {
  const scope = { kind: "saved_list" as const, list_ref: "research" };
  const { result, rerender } = renderHook(
    ({ offset, text }) =>
      useFilterVocabulary(scope, "traits", text, offset, ["absent"]),
    { wrapper: wrapper(), initialProps: { offset: 0, text: "f" } },
  );
  await waitFor(() =>
    expect(result.current.data?.values.selected_values).toEqual(["absent"]),
  );
  rerender({ offset: 40, text: "fire" });
  await waitFor(() =>
    expect(api.discoverFilterValues).toHaveBeenLastCalledWith(
      {
        kind: "vocabulary",
        scope,
        field_id: "traits",
        text: "fire",
        offset: 40,
        limit: 40,
        selected_values: ["absent"],
      },
      expect.any(AbortSignal),
    ),
  );
  expect(api.discoverFilterCounts).not.toHaveBeenCalled();
});
it("refreshes active saved-list option counts through the existing membership invalidation family", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const listContext: FilterDiscoveryContext = {
    ...context,
    kind: "saved_list",
    list_ref: "research",
    filter: {
      kind: "relationship" as const,
      clause_id: "link-0",
      relationship: relationship,
    },
  };
  function ListWrapper({ children }: { children: ReactNode }) {
    return createElement(QueryClientProvider, { client }, children);
  }
  const { result } = renderHook(
    () =>
      useFilterOptionCounts(listContext, "traits", null, ["fire"], true, 128, [
        "saved-list-filter-discovery",
        "research",
      ]),
    { wrapper: ListWrapper },
  );
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(3));
  expect(api.discoverFilterCounts).toHaveBeenCalledWith(
    expect.objectContaining({ context: listContext }),
    expect.any(AbortSignal),
  );
  let finish!: (value: unknown) => void;
  api.discoverFilterCounts.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  await act(async () => {
    await invalidateSavedListQueries(client, ["unrelated"]);
  });
  expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1);
  expect(result.current.counts.get("fire")).toBe(3);
  act(() => {
    void invalidateSavedListQueries(client, ["research"]);
  });
  await waitFor(() => expect(result.current.counts.size).toBe(0));
  await act(async () => finish(response("bge-base", "generation-a", 7)));
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(7));
  expect(api.discoverFilterCounts).toHaveBeenCalledTimes(2);
});

it("abandons initial saved-list counts and values when list membership changes", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const scope = { kind: "saved_list", list_ref: "research" } as const;
  const listContext: FilterDiscoveryContext = { ...context, ...scope };
  function pendingResponse() {
    let resolve!: (data: unknown) => void;
    const promise = new Promise<unknown>((resolvePromise) => {
      resolve = resolvePromise;
    });
    return { promise, resolve };
  }
  const oldCounts = pendingResponse();
  const newCounts = pendingResponse();
  const oldValues = pendingResponse();
  const newValues = pendingResponse();
  api.discoverFilterCounts
    .mockReturnValueOnce(oldCounts.promise)
    .mockReturnValueOnce(newCounts.promise);
  api.discoverFilterValues
    .mockReturnValueOnce(oldValues.promise)
    .mockReturnValueOnce(newValues.promise);
  const contextualResponse = (count: number) => {
    const value = response("bge-base", "generation-a", count).counts.value;
    return {
      kind: "contextual",
      search_profile: "bge-base",
      artifact_generation: "generation-a",
      outcome: {
        status: "available",
        value: {
          ...value,
          options: value.options.map((option) => ({ ...option, label: option.value })),
        },
      },
    };
  };
  function ListWrapper({ children }: { children: ReactNode }) {
    return createElement(QueryClientProvider, { client }, children);
  }
  const { result } = renderHook(
    () => ({
      counts: useFilterOptionCounts(listContext, "traits", null, ["fire"], true, 128, [
        "saved-list-filter-discovery",
        "research",
      ]),
      page: useFilterVocabulary(scope, "traits", "", 0, [], true, {
        context: listContext,
        clauseId: null,
      }),
    }),
    { wrapper: ListWrapper },
  );
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(api.discoverFilterValues).toHaveBeenCalledTimes(1));
  act(() => {
    void invalidateSavedListQueries(client, ["research"]);
  });
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(2));
  await waitFor(() => expect(api.discoverFilterValues).toHaveBeenCalledTimes(2));
  expect(api.discoverFilterCounts.mock.calls[0][1].aborted).toBe(true);
  expect(api.discoverFilterValues.mock.calls[0][1].aborted).toBe(true);
  await act(async () => {
    oldCounts.resolve(response());
    oldValues.resolve(contextualResponse(3));
  });
  expect(result.current.counts.counts.size).toBe(0);
  expect(result.current.page.isPageCurrent).toBe(false);
  await act(async () => {
    newCounts.resolve(response("bge-base", "generation-a", 7));
    newValues.resolve(contextualResponse(7));
  });
  await waitFor(() => {
    expect(result.current.counts.counts.get("fire")).toBe(7);
    expect(result.current.page.isPageCurrent).toBe(true);
    expect(result.current.page.data?.counts?.get("fire")).toBe(7);
  });
});

it("carries invalidated list membership with a retained vocabulary page during pagination", async () => {
  const scope = { kind: "saved_list", list_ref: "research" } as const;
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const respond = api.discoverFilterValues.getMockImplementation()!;
  api.discoverFilterValues
    .mockImplementationOnce(respond)
    .mockImplementation(() => new Promise(() => {}));
  function ListWrapper({ children }: { children: ReactNode }) {
    return createElement(QueryClientProvider, { client }, children);
  }
  const { result, rerender } = renderHook(
    ({ offset }) => useFilterVocabulary(scope, "traits", "", offset, []),
    { wrapper: ListWrapper, initialProps: { offset: 0 } },
  );
  await waitFor(() => expect(result.current.isPageCurrent).toBe(true));
  act(() => {
    void invalidateSavedListQueries(client, ["research"]);
    rerender({ offset: 40 });
  });
  expect(result.current.data?.offset).toBe(0);
  expect(result.current.isPlaceholderData).toBe(true);
  expect(result.current.isPageInvalidated).toBe(true);
  expect(result.current.isPageCurrent).toBe(false);
});

it.each([
  ["a spell search", { kind: "in", field: "kind", values: ["spell"] }],
  [
    "the progression picker",
    { kind: "progression_from_anchor", link_types: ["offers", "grants"] },
  ],
] satisfies [string, QueryPredicate][])(
  "keeps a quick picker's counts through an edit to its own condition in %s",
  async (_scope, fixedCondition) => {
    const quickField = fieldFixture("traits", "set");
    const initialProps: { activeContext: FilterDiscoveryContext } = {
      activeContext: { ...context, filter: fixedCondition },
    };
    const { result, rerender } = renderHook(
      ({ activeContext }) =>
        useFilterOptionCounts(
          activeContext,
          "traits",
          "own",
          ["fire", "zero"],
          true,
          128,
          [],
          false,
          quickField,
        ),
      { wrapper: wrapper(), initialProps },
    );
    await waitFor(() => expect(result.current.counts.get("fire")).toBe(3));

    let finish!: (value: unknown) => void;
    api.discoverFilterCounts.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const filter: QueryPredicate = {
      kind: "all_of",
      children: [
        fixedCondition,
        {
          kind: "set_match",
          field: "traits",
          clause_id: "own",
          op: "includes_any",
          values: ["fire"],
        },
      ],
    };
    rerender({ activeContext: { ...context, filter } });
    await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(2));
    expect(result.current.counts).toEqual(
      new Map([
        ["fire", 3],
        ["zero", 0],
      ]),
    );
    expect(api.discoverFilterCounts).toHaveBeenLastCalledWith(
      expect.objectContaining({ context: { ...context, filter }, clause_id: "own" }),
      expect.any(AbortSignal),
    );

    await act(async () => finish({ ...response(), counts: { status: "unavailable" } }));
    await waitFor(() => expect(result.current.counts.size).toBe(0));
  },
);

it("hides prior counts while a different filter refreshes", async () => {
  const quickField = fieldFixture("traits", "set");
  const { result, rerender } = renderHook(
    ({ activeContext }) =>
      useFilterOptionCounts(
        activeContext,
        "traits",
        null,
        ["fire"],
        true,
        128,
        [],
        false,
        quickField,
      ),
    { wrapper: wrapper(), initialProps: { activeContext: context } },
  );
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(3));
  let finish!: (value: unknown) => void;
  api.discoverFilterCounts.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  rerender({
    activeContext: {
      ...context,
      filter: { kind: "in", field: "kind", values: ["spell"] },
    },
  });
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(2));
  expect(result.current.counts.size).toBe(0);
  expect(result.current.pendingValues).toEqual(new Set(["fire"]));
  await act(async () => finish(response("bge-base", "generation-a", 7)));
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(7));
});

it.each(["artifact_generation_changed", "internal_error"])(
  "preserves contextual %s errors instead of silently using unfiltered vocabulary",
  async (message) => {
    api.discoverFilterValues.mockRejectedValue(new Error(message));
    const { result } = renderHook(
      () =>
        useFilterVocabulary({ kind: "artifact" }, "traits", "", 0, [], true, {
          context,
          clauseId: null,
        }),
      { wrapper: wrapper() },
    );
    await waitFor(() => expect(result.current.error?.message).toBe(message));
    expect(api.discoverFilterValues).toHaveBeenCalledTimes(1);
    expect(api.discoverFilterValues).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "picker" }),
      expect.any(AbortSignal),
    );
  },
);

it.each([
  ["adding a relationship", context, relationshipContext],
  [
    "target",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: {
          ...relationship,
          selection: { ...relationship.selection, record_key: "conditions:stunned" },
        },
      },
    },
  ],
  [
    "direction",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: { ...relationship, direction: "outgoing" },
      },
    },
  ],
  [
    "contents scope",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: { ...relationship, include_contents: false },
      },
    },
  ],
  [
    "exact owner",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: {
          ...relationship,
          selection: {
            ...relationship.selection,
            embedded_path: [
              { collection: "items", identity: { SnapshotLocal: { index: 3 } } },
            ],
          },
        },
      },
    },
  ],
  [
    "field",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: {
          ...relationship,
          selection: { ...relationship.selection, field: "description" },
        },
      },
    },
  ],
  [
    "passage",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: {
          ...relationship,
          selection: { ...relationship.selection, passage: { kind: "identity" } },
        },
      },
    },
  ],
  [
    "source fingerprint",
    relationshipContext,
    {
      ...relationshipContext,
      filter: {
        kind: "relationship" as const,
        clause_id: "link-0",
        relationship: {
          ...relationship,
          selection: { ...relationship.selection, source_fingerprint: "new-source" },
        },
      },
    },
  ],
  [
    "generation",
    relationshipContext,
    { ...relationshipContext, expected_artifact_generation: "generation-b" },
  ],
] satisfies [string, FilterDiscoveryContext, FilterDiscoveryContext][])(
  "drops previous option counts immediately when %s changes",
  async (_label, initial, next) => {
    api.discoverFilterCounts
      .mockResolvedValueOnce(response())
      .mockImplementation(() => new Promise(() => {}));
    const { result, rerender } = renderHook(
      ({ activeContext }) =>
        useFilterOptionCounts(activeContext, "traits", null, ["fire"], true, 128),
      { wrapper: wrapper(), initialProps: { activeContext: initial } },
    );
    await waitFor(() => expect(result.current.counts.get("fire")).toBe(3));
    rerender({ activeContext: next });
    expect(result.current.counts.size).toBe(0);
    await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(2));
    expect(api.discoverFilterCounts).toHaveBeenLastCalledWith(
      expect.objectContaining({ context: next }),
      expect.any(AbortSignal),
    );
  },
);

it("does not accept an abandoned unscoped count response after a relationship is applied", async () => {
  let finish!: (value: unknown) => void;
  let oldSignal!: AbortSignal;
  api.discoverFilterCounts
    .mockImplementationOnce((_request, signal) => {
      oldSignal = signal;
      return new Promise((resolve) => {
        finish = resolve;
      });
    })
    .mockResolvedValue(response("bge-base", "generation-a", 7));
  const { result, rerender } = renderHook(
    ({ activeContext }) =>
      useFilterOptionCounts(activeContext, "traits", null, ["fire"], true, 128),
    {
      wrapper: wrapper(),
      initialProps: { activeContext: context as FilterDiscoveryContext },
    },
  );
  await waitFor(() => expect(api.discoverFilterCounts).toHaveBeenCalledTimes(1));
  rerender({ activeContext: relationshipContext });
  await waitFor(() => expect(result.current.counts.get("fire")).toBe(7));
  expect(oldSignal.aborted).toBe(true);
  await act(async () => finish(response("bge-base", "generation-a", 99)));
  expect(result.current.counts.get("fire")).toBe(7);
});

it("keeps provisional contextual labels without treating their counts or totals as current", async () => {
  const reply = (count: number) => {
    const counts = response("bge-base", "generation-a", count).counts.value;
    return {
      kind: "contextual",
      search_profile: "bge-base",
      artifact_generation: "generation-a",
      outcome: {
        status: "available",
        value: {
          ...counts,
          options: counts.options.map((option) => ({ ...option, label: option.value })),
        },
      },
    };
  };
  api.discoverFilterValues.mockResolvedValueOnce(reply(3));
  let finish!: (value: unknown) => void;
  api.discoverFilterValues.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  const { result, rerender } = renderHook(
    ({ filter }: { filter: QueryPredicate | null }) =>
      useFilterVocabulary({ kind: "artifact" }, "traits", "", 0, [], true, {
        context: { ...context, filter },
        clauseId: null,
      }),
    { wrapper: wrapper(), initialProps: { filter: null as QueryPredicate | null } },
  );
  await waitFor(() => expect(result.current.isPageCurrent).toBe(true));
  rerender({ filter: { kind: "compare", field: "level", op: "lte", value: 4 } });
  await waitFor(() => expect(api.discoverFilterValues).toHaveBeenCalledTimes(2));
  expect(result.current.data?.values.options[0].label).toBe("fire");
  expect(result.current.isPageCurrent).toBe(false);
  await act(async () => finish(reply(4)));
  await waitFor(() => expect(result.current.isPageCurrent).toBe(true));
  expect(result.current.data?.counts?.get("fire")).toBe(4);
});

it("only uses settled Kind overflow counts and zero visibility from the current filter", async () => {
  const kindResponse = (value: string, count: number) => ({
    ...response(),
    counts: {
      status: "available",
      value: { field: "kind", options: [{ value, distinct_roots: count }] },
    },
  });
  api.discoverFilterCounts
    .mockResolvedValueOnce(kindResponse("feat", 0))
    .mockResolvedValueOnce(kindResponse("spell", 2));
  const { result, rerender } = renderHook(
    ({ filter }: { filter: QueryPredicate | null }) =>
      useKindOverflowCounts(
        { ...context, filter },
        null,
        ["feat", "spell"],
        ["feat", "spell"],
        1,
      ),
    { wrapper: wrapper(), initialProps: { filter: null as QueryPredicate | null } },
  );
  await waitFor(() =>
    expect([...result.current.counts]).toEqual([
      ["feat", 0],
      ["spell", 2],
    ]),
  );
  const replies: Array<(value: unknown) => void> = [];
  api.discoverFilterCounts.mockImplementation(
    () =>
      new Promise((resolve) => {
        replies.push(resolve);
      }),
  );
  rerender({ filter: { kind: "compare", field: "level", op: "lte", value: 4 } });
  await waitFor(() => expect(replies).toHaveLength(2));
  expect(result.current.counts.size).toBe(0);
  expect(result.current.pendingValues).toEqual(new Set(["feat", "spell"]));
  const finishFeat = replies[0];
  await act(async () => finishFeat(kindResponse("feat", 3)));
  await waitFor(() => expect([...result.current.counts]).toEqual([["feat", 3]]));
  expect(result.current.pendingValues).toEqual(new Set(["spell"]));
});

it.each<{
  kind: string;
  before: QueryPredicate;
  after: QueryPredicate;
}>([
  {
    kind: "relationship",
    before: { kind: "relationship", clause_id: "link-0", relationship },
    after: {
      kind: "relationship",
      clause_id: "link-0",
      relationship: { ...relationship, include_contents: false },
    },
  },
  {
    kind: "progression picker",
    before: { kind: "progression_from_anchor", link_types: ["grants"] },
    after: { kind: "progression_from_anchor", link_types: ["conditional_grants"] },
  },
  {
    kind: "progression",
    before: {
      kind: "progression_from",
      record_key: "feats-srd:5npovgLMUlvtot2J",
      link_types: ["offers", "grants"],
      mode: "direct",
    },
    after: {
      kind: "progression_from",
      record_key: "feats-srd:5npovgLMUlvtot2J",
      link_types: ["grants"],
      mode: "direct",
    },
  },
])(
  "drops contextual vocabulary and counts across $kind scope changes",
  async ({ before, after }) => {
    const counts = response().counts.value;
    const activeContext = { ...context, filter: before };
    api.discoverFilterValues
      .mockResolvedValueOnce({
        kind: "contextual",
        search_profile: "bge-base",
        artifact_generation: "generation-a",
        outcome: {
          status: "available",
          value: {
            ...counts,
            options: counts.options.map((option) => ({
              ...option,
              label: option.value,
            })),
          },
        },
      })
      .mockImplementation(() => new Promise(() => {}));
    const { result, rerender } = renderHook(
      ({ activeContext }) =>
        useFilterVocabulary({ kind: "artifact" }, "traits", "", 0, ["retained"], true, {
          context: activeContext,
          clauseId: null,
        }),
      { wrapper: wrapper(), initialProps: { activeContext } },
    );
    await waitFor(() => expect(result.current.data?.contextual).toBe(true));
    const next = { ...context, filter: after };
    rerender({ activeContext: next });
    expect(result.current.data).toBeUndefined();
    await waitFor(() => expect(api.discoverFilterValues).toHaveBeenCalledTimes(2));
    expect(api.discoverFilterValues).toHaveBeenLastCalledWith(
      expect.objectContaining({ kind: "picker", context: next }),
      expect.any(AbortSignal),
    );
  },
);

it("uses a single picker request for count-free fallback with retained selections", async () => {
  api.discoverFilterValues.mockResolvedValue({
    kind: "vocabulary",
    search_profile: "bge-base",
    artifact_generation: "generation-a",
    scope: { kind: "artifact" },
    values: {
      field: "traits",
      options: [{ value: "fire" }],
      selected_values: ["retained"],
      total_values: 1,
      basis: "product_artifact",
    },
  });
  const { result } = renderHook(
    () =>
      useFilterVocabulary({ kind: "artifact" }, "traits", "", 0, ["retained"], true, {
        context: relationshipContext,
        clauseId: null,
      }),
    { wrapper: wrapper() },
  );
  await waitFor(() => expect(result.current.data?.contextual).toBe(false));
  expect(api.discoverFilterValues).toHaveBeenCalledTimes(1);
  expect(api.discoverFilterValues.mock.calls[0][0]).toEqual({
    kind: "picker",
    context: relationshipContext,
    clause_id: null,
    field_id: "traits",
    text: null,
    offset: 0,
    limit: 40,
    selected_values: ["retained"],
  });
  expect(result.current.data?.values.selected_values).toEqual(["retained"]);
});

describe("replacement field discovery", () => {
  const kind: QueryPredicate = {
    kind: "in",
    field: "kind",
    values: ["character_advancement"],
  };
  const projection = {
    filter: {
      kind: "all_of" as const,
      children: [kind, { kind: "boolean_constant" as const, value: false }],
    },
    fallback: kind,
  };
  function catalog(generation = "generation-a") {
    const editor = editorFixture([fieldFixture("hazard.hardness", "number")]);
    editor.artifact_generation = generation;
    editor.groups[0].fields[0].applicable = false;
    return editor;
  }
  const applicability = (generation = "generation-a") => ({
    artifact_generation: generation,
    excluded_field_ids: ["hazard.hardness"],
  });
  const workspace = {
    search: DEFAULT_SEARCH_STATE,
    setSearch: vi.fn(),
    filterEditor: undefined,
    filterDiscoveryContext: context,
    filterApplicabilityCurrent: true,
  };
  it("reuses exact eligibility and only retries broad eligibility with mandatory Kind", async () => {
    const editor = catalog();
    const { result, rerender } = renderHook(
      (current: boolean) =>
        useReplacementFields(projection, editor, {
          ...workspace,
          filterDiscoveryContext: { ...context, filter: projection.filter },
          filterApplicabilityCurrent: current,
        }),
      { initialProps: true, wrapper: wrapper() },
    );
    expect(result.current.excluded?.has("hazard.hardness")).toBe(true);
    expect(api.discoverFilterApplicability).not.toHaveBeenCalled();
    api.discoverFilterApplicability.mockResolvedValueOnce(applicability());
    rerender(false);
    await waitFor(() =>
      expect(result.current.excluded?.has("hazard.hardness")).toBe(true),
    );
    expect(api.discoverFilterEditor).not.toHaveBeenCalled();
    expect(api.discoverFilterApplicability).toHaveBeenCalledExactlyOnceWith(
      {
        expression: projection.filter,
        fallback_kind: kind,
        expected_artifact_generation: editor.artifact_generation,
      },
      expect.any(AbortSignal),
    );
  });
  it("requests only the independent Kind when the local editor already allows every field", async () => {
    const editor = editorFixture();
    api.discoverFilterApplicability.mockResolvedValueOnce(applicability());
    const { result } = renderHook(
      () =>
        useReplacementFields(projection, editor, {
          ...workspace,
          filterDiscoveryContext: { ...context, filter: projection.filter },
        }),
      { wrapper: wrapper() },
    );
    await waitFor(() =>
      expect(result.current.excluded?.has("hazard.hardness")).toBe(true),
    );
    expect(api.discoverFilterApplicability).toHaveBeenCalledExactlyOnceWith(
      {
        expression: kind,
        expected_artifact_generation: editor.artifact_generation,
      },
      expect.any(AbortSignal),
    );
  });
  it("keeps late responses out of a new generation and reuses the settled menu on reopen", async () => {
    let settle!: (editor: ReturnType<typeof applicability>) => void;
    const late = new Promise<ReturnType<typeof applicability>>((resolve) => {
      settle = resolve;
    });
    api.discoverFilterApplicability
      .mockReturnValueOnce(late)
      .mockResolvedValueOnce(applicability("new"));
    const { result, rerender } = renderHook(
      ({ generation, open }) =>
        useReplacementFields(open ? projection : null, catalog(generation), {
          ...workspace,
          filterCountQueryKey: ["saved-list-filter-discovery", "list-a"],
          filterDiscoveryContext: {
            kind: "saved_list",
            list_ref: "list-a",
            filter: null,
          },
        }),
      { wrapper: wrapper(), initialProps: { generation: "old", open: true } },
    );
    expect(result.current.pending).toBe(true);
    rerender({ generation: "new", open: true });
    await waitFor(() =>
      expect(result.current.excluded?.has("hazard.hardness")).toBe(true),
    );
    expect(api.discoverFilterApplicability.mock.calls[0][1].aborted).toBe(true);
    settle({ excluded_field_ids: [], artifact_generation: "old" });
    await late;
    rerender({ generation: "new", open: false });
    expect(result.current.excluded).toBeUndefined();
    rerender({ generation: "new", open: true });
    expect(result.current.excluded?.has("hazard.hardness")).toBe(true);
    expect(api.discoverFilterApplicability).toHaveBeenCalledTimes(2);
  });
  it("leaves broad choices on discovery failure without a fallback request", async () => {
    api.discoverFilterApplicability.mockRejectedValueOnce(new Error("failed"));
    const { result } = renderHook(
      () => useReplacementFields(projection, catalog(), workspace),
      { wrapper: wrapper() },
    );
    await waitFor(() => expect(result.current.pending).toBe(false));
    expect(result.current.excluded).toBeUndefined();
    expect(api.discoverFilterApplicability).toHaveBeenCalledTimes(1);
  });
});

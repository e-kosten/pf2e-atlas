import { deferred } from "../../test/deferred";
import { onTestFinished } from "vitest";
import { atlasRouter } from "../../test/router";
import { recordDestination, searchDestination } from "../../app/destinations";
import { RouterTestContext } from "../../test/router";
import { App, ConfigProvider } from "antd";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import { SearchSettings } from "../../shared/search/SearchSettings";
import {
  similarityConfigurationFixture,
  similarityPartsFixture,
} from "../../test/similarityFixtures";
import type { ResultSort, SimilarityOptions } from "../../generated/atlas";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import {
  summaryFixture,
  editorFixture,
  fieldFixture,
  valuesFixture,
  detailFixture,
} from "../../test/fixtures";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  render,
  renderHook,
  screen,
  fireEvent,
  waitFor,
} from "@testing-library/react";
import { useLayoutEffect, type ReactNode } from "react";
import type {
  FilterEditorView,
  SearchResultsRequest,
  SearchRecoveryView,
  SearchResultsPage,
  SearchTablePage,
  SearchTableRequest,
  RecordDetailRequest,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  DEFAULT_SEARCH_STATE,
  decodeSearchStateFromParams,
  searchStateQueryString,
  effectiveResultSort,
} from "../../shared/filters/searchState";
import { SearchView } from "./SearchView";
import { KIND_PREFERENCE_KEY } from "./workspaceState";
import { AtlasApiError } from "../../api/atlasApi";
import { AtlasConnectionError } from "../../api/availability";
import { useSearchWorkspace, type SearchWorkspaceState } from "./useSearchWorkspace";
import { FilterControls } from "../../shared/filters/FilterPanel";
import { DEFAULT_SEARCH_PREFERENCES } from "../../shared/search/searchPreferences";
import { RelationshipEvidence } from "../../shared/records/RelationshipEvidence";
import { linkLeaf } from "../../shared/filters/linkPredicates";
import { rootNavigation } from "../../shared/records/useReferenceReading";
import type { QueryPredicate } from "../../generated/atlas";

const apiMocks = vi.hoisted(() => ({
  discoverFilterEditor: vi.fn(),
  discoverFilterValues: vi.fn(),
  discoverFilterCounts: vi.fn(),
  getRecordDetail: vi.fn(),
  getReadiness: vi.fn(),
  searchExact: vi.fn(),
  searchPage: vi.fn(),
  searchRecovery: vi.fn(),
  searchTable: vi.fn(),
  getRelationshipOccurrences: vi.fn(),
  getSimilarityParts: vi.fn(),
  getSimilaritySource: vi.fn(),
}));
const recordSimilarity: SimilarityOptions = {
  method: "passages",
  decay: 0.5,
  parts: null,
  candidate_parts: "any",
};

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  discoverFilterEditor: apiMocks.discoverFilterEditor,
  discoverFilterValues: apiMocks.discoverFilterValues,
  discoverFilterCounts: apiMocks.discoverFilterCounts,
  getReadiness: apiMocks.getReadiness,
  getRecordDetail: apiMocks.getRecordDetail,
  searchExact: apiMocks.searchExact,
  searchPage: apiMocks.searchPage,
  searchRecovery: apiMocks.searchRecovery,
  searchTable: apiMocks.searchTable,
  getRelationshipOccurrences: apiMocks.getRelationshipOccurrences,
  getSimilarityParts: apiMocks.getSimilarityParts,
  getSimilaritySource: apiMocks.getSimilaritySource,
}));

function controlSearchTimers() {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  onTestFinished(() => {
    vi.useRealTimers();
  });
}

describe("useSearchWorkspace", () => {
  beforeEach(() => {
    for (const mock of Object.values(apiMocks)) mock.mockReset();
    localStorage.clear();
    apiMocks.getSimilaritySource.mockImplementation(
      async ({ seed, expected_artifact_generation }) => ({
        source: { seed, title: seed.record_key },
        artifact_generation: expected_artifact_generation ?? "generation-a",
      }),
    );
    apiMocks.getReadiness.mockResolvedValue({
      status: "ready",
      message: "Ready",
    });
    apiMocks.discoverFilterEditor.mockResolvedValue({ ...editorFixture(), groups: [] });
    apiMocks.discoverFilterValues.mockResolvedValue(valuesFixture("kind"));
    apiMocks.discoverFilterCounts.mockResolvedValue({
      counts: { status: "unavailable", reason: "non_conjunctive_context" },
    });
    apiMocks.searchExact.mockImplementation(
      async ({ expected_artifact_generation }) => ({
        total: 0,
        matches: [],
        artifact_generation: expected_artifact_generation ?? "generation-a",
      }),
    );
    apiMocks.searchPage.mockResolvedValue(searchResultsPage());
    apiMocks.searchRecovery.mockResolvedValue({
      artifact_generation: "generation-a",
      action: null,
    });
    history.replaceState(null, "", "/");
  });

  it("requests the Related family from the owning Search profile when Core is selected", async () => {
    seedSearchUrl("fireball");
    apiMocks.getRecordDetail.mockResolvedValue({
      ...detailFixture("spell:fireball"),
      artifact_generation: "generation-a",
    });
    apiMocks.searchPage.mockResolvedValue(searchResultsPage(["spell:fireball"]));
    const { result } = renderHook(
      () =>
        useSearchWorkspace({
          searchProfile: "bge-base",
          searchPreferences: {
            ...DEFAULT_SEARCH_PREFERENCES,
            sourceSectionsByFamily: { spell: "core" },
          },
        }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe(
        "spell:fireball",
      ),
    );
    act(() => result.current.selectRecord("spell:fireball"));
    await waitFor(() =>
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        expect.objectContaining({ include_similarity_family: true }),
        expect.any(AbortSignal),
      ),
    );
    expect(apiMocks.getSimilarityParts).not.toHaveBeenCalled();
  });

  it("offers a correction beside populated results and restores the original query on Back", async () => {
    seedSearchUrl("spellls that let me tleeport");
    const ranked = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockReturnValueOnce(ranked.promise);
    apiMocks.searchRecovery.mockImplementation(async ({ query }) => ({
      artifact_generation: "generation-a",
      action: query.includes("tleeport")
        ? { kind: "spelling", queries: ["spells that let me teleport"] }
        : null,
    }));
    render(<SearchRecoveryWorkspace />, { wrapper: queryClientWrapper() });
    await waitFor(() => expect(apiMocks.searchRecovery).toHaveBeenCalled());
    expect(screen.queryByText("Did you mean?")).toBeNull();
    await act(async () => ranked.resolve(searchResultsPage(["spell:related"])));
    const correction = await screen.findByRole("button", {
      name: "spells that let me teleport",
    });
    const input = screen.getByRole("combobox", { name: "Search records" });
    fireEvent.change(input, { target: { value: "a different draft" } });
    expect(screen.queryByText("Did you mean?")).toBeNull();
    fireEvent.change(input, { target: { value: "spellls that let me tleeport" } });
    expect(
      await screen.findByRole("button", { name: "spells that let me teleport" }),
    ).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "spells that let me teleport" }),
    );
    await waitFor(() =>
      expect(new URLSearchParams(location.search).get("q")).toBe(
        correction.textContent,
      ),
    );
    expect(input).toHaveFocus();
    act(() => atlasRouter.history.back());
    await waitFor(() =>
      expect(new URLSearchParams(location.search).get("q")).toBe(
        "spellls that let me tleeport",
      ),
    );
  });

  it.each([
    { kind: "spelling", queries: ["Fireball"] },
    { kind: "clear_filters" },
  ] as const)(
    "dismisses $kind until the next search, even when it uses the same text",
    async (action) => {
      seedSearchUrl("firball");
      apiMocks.searchRecovery.mockImplementation(async ({ query }) => ({
        artifact_generation: "generation-a",
        action: query === "firball" ? action : null,
      }));
      render(<SearchRecoveryWorkspace />, { wrapper: queryClientWrapper() });
      fireEvent.click(
        await screen.findByRole("button", { name: "Dismiss search suggestion" }),
      );
      expect(screen.queryByRole("group", { name: "Search suggestions" })).toBeNull();
      const input = screen.getByRole("combobox", { name: "Search records" });
      expect(input).toHaveValue("firball");
      expect(input).toHaveFocus();
      fireEvent.change(input, { target: { value: "an unsubmitted draft" } });
      fireEvent.change(input, { target: { value: "firball" } });
      expect(screen.queryByRole("group", { name: "Search suggestions" })).toBeNull();
      await act(async () => {
        fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
        fireEvent.keyUp(input, { key: "Enter", code: "Enter" });
      });
      fireEvent.click(
        await screen.findByRole("button", { name: "Dismiss search suggestion" }),
      );
      expect(screen.queryByRole("group", { name: "Search suggestions" })).toBeNull();
      fireEvent.change(input, { target: { value: "Detect Magic" } });
      await act(async () => {
        fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
        fireEvent.keyUp(input, { key: "Enter", code: "Enter" });
      });
      await waitFor(() =>
        expect(new URLSearchParams(location.search).get("q")).toBe("Detect Magic"),
      );
      expect(screen.queryByRole("group", { name: "Search suggestions" })).toBeNull();
      fireEvent.change(input, { target: { value: "firball" } });
      await act(async () => {
        fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
        fireEvent.keyUp(input, { key: "Enter", code: "Enter" });
      });
      await waitFor(() => {
        expect(new URLSearchParams(location.search).get("q")).toBe("firball");
        expect(screen.getByRole("group", { name: "Search suggestions" })).toBeVisible();
      });
    },
  );

  it("ignores a late spelling response after another query is submitted", async () => {
    seedSearchUrl("firbeall");
    const old = deferred<SearchRecoveryView>();
    apiMocks.searchRecovery.mockReturnValueOnce(old.promise);
    apiMocks.searchPage.mockImplementation(async ({ criteria }) =>
      searchResultsPage(criteria.query === "magic shelter" ? ["spells:shelter"] : []),
    );
    render(<SearchRecoveryWorkspace />, { wrapper: queryClientWrapper() });
    await waitFor(() => expect(apiMocks.searchRecovery).toHaveBeenCalled());
    const input = screen.getByRole("combobox", { name: "Search records" });
    fireEvent.change(input, { target: { value: "magic shelter" } });
    fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
    await waitFor(() =>
      expect(new URLSearchParams(location.search).get("q")).toBe("magic shelter"),
    );
    await act(async () =>
      old.resolve({
        artifact_generation: "generation-a",
        action: { kind: "spelling", queries: ["Fireball"] },
      }),
    );
    await waitFor(() =>
      expect(
        document.querySelector('[data-record-key="spells:shelter"]'),
      ).toBeInTheDocument(),
    );
    expect(screen.queryByRole("group", { name: "Search suggestions" })).toBeNull();
  });

  it("clears the entire filter while retaining the query and explicit sort", async () => {
    const filter: QueryPredicate = {
      kind: "all_of",
      children: [
        { kind: "in", field: "kind", values: ["general_feat"] },
        { kind: "in", field: "rarity", values: ["rare"] },
      ],
    };
    const sort: ResultSort = { kind: "random", seed: 42 };
    history.replaceState(
      null,
      "",
      "/search" +
        searchStateQueryString({
          ...DEFAULT_SEARCH_STATE,
          query: "fireball",
          filter,
          sort,
        }),
    );
    apiMocks.searchPage.mockResolvedValue({
      ...searchResultsPage(["feats:related"]),
      sort,
    });
    apiMocks.searchRecovery.mockImplementation(async ({ filter }) => ({
      artifact_generation: "generation-a",
      action: filter ? { kind: "clear_filters" } : null,
    }));
    render(<SearchRecoveryWorkspace />, { wrapper: queryClientWrapper() });
    const notice = await screen.findByRole("group", { name: "Search suggestions" });
    const clear = notice.querySelector("button");
    expect(clear).toHaveTextContent("Clear filters");
    fireEvent.click(clear!);
    await waitFor(() =>
      expect(
        decodeSearchStateFromParams(new URLSearchParams(location.search)),
      ).toMatchObject({
        query: "fireball",
        filter: null,
        sort,
      }),
    );
    act(() => atlasRouter.history.back());
    await waitFor(() =>
      expect(
        decodeSearchStateFromParams(new URLSearchParams(location.search)).filter,
      ).not.toBeNull(),
    );
  });

  it("loads table facts only for the accepted page and keeps ranking and selection", async () => {
    const kind: QueryPredicate = { kind: "in", field: "kind", values: ["all_spells"] };
    const query = searchStateQueryString({
      ...DEFAULT_SEARCH_STATE,
      query: "fire",
      filter: kind,
    });
    history.replaceState(null, "", `/search${query}`);
    apiMocks.discoverFilterEditor.mockResolvedValue(spellTableEditor());
    apiMocks.getRecordDetail.mockResolvedValue({
      ...detailFixture("spell:fireball"),
      artifact_generation: "generation-a",
    });
    apiMocks.searchPage.mockResolvedValueOnce(searchResultsPage(["spell:fireball"]));
    const nextPage = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockReturnValueOnce(nextPage.promise);
    apiMocks.searchTable.mockImplementation((request: SearchTableRequest) =>
      Promise.resolve(spellTablePage(request.record_keys)),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.resultTable?.showTable).toBe(false));
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe(
        "spell:fireball",
      ),
    );
    act(() => result.current.selectRecord("spell:fireball"));
    const before = apiMocks.searchPage.mock.calls.length;
    expect(apiMocks.searchTable).not.toHaveBeenCalled();
    act(() => result.current.resultTable?.setShowTable(true));
    await waitFor(() =>
      expect(result.current.resultTable?.rows?.has("spell:fireball")).toBe(true),
    );
    expect(apiMocks.searchTable).toHaveBeenCalledWith(
      {
        table_kind: "spells",
        record_keys: ["spell:fireball"],
        expected_artifact_generation: "generation-a",
      },
      expect.any(AbortSignal),
    );
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(before);
    expect(result.current.selectedRecordKey).toBe("spell:fireball");

    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(result.current.resultsPending).toBe("page"));
    expect(result.current.resultTable?.rows?.has("spell:fireball")).toBe(true);
    await act(async () =>
      nextPage.resolve(searchResultsPage(["spell:shatter"], { pageNumber: 2 })),
    );
    await waitFor(() =>
      expect(result.current.resultTable?.rows?.has("spell:shatter")).toBe(true),
    );
    expect(result.current.resultTable?.rows?.has("spell:fireball")).toBe(false);
    expect(apiMocks.searchTable).toHaveBeenCalledTimes(2);
  });

  it("never uses placeholder Kind metadata to read a newly accepted page", async () => {
    const kind: QueryPredicate = { kind: "in", field: "kind", values: ["all_spells"] };
    const rank: QueryPredicate = {
      kind: "compare",
      field: "spell.rank",
      op: "eq",
      value: 2,
    };
    const refined: QueryPredicate = { kind: "all_of", children: [kind, rank] };
    const delayedEditor = deferred<FilterEditorView>();
    const query = searchStateQueryString({
      ...DEFAULT_SEARCH_STATE,
      query: "heal",
      filter: kind,
    });
    history.replaceState(null, "", `/search${query}`);
    apiMocks.discoverFilterEditor.mockImplementation(({ filter }) =>
      JSON.stringify(filter)?.includes("spell.rank")
        ? delayedEditor.promise
        : Promise.resolve(spellTableEditor()),
    );
    apiMocks.searchPage.mockImplementation(async ({ criteria }: SearchResultsRequest) =>
      searchResultsPage([
        JSON.stringify(criteria.filter).includes("spell.rank")
          ? "spell:new"
          : "spell:old",
      ]),
    );
    apiMocks.searchTable.mockImplementation((request: SearchTableRequest) =>
      Promise.resolve(spellTablePage(request.record_keys)),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.resultTable?.showTable).toBe(false));
    act(() => result.current.resultTable?.setShowTable(true));
    await waitFor(() =>
      expect(result.current.resultTable?.rows?.has("spell:old")).toBe(true),
    );
    act(() => result.current.setSearch({ ...result.current.search, filter: refined }));
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe("spell:new"),
    );
    expect(result.current.filterApplicabilityCurrent).toBe(false);
    expect(result.current.resultTable?.showTable).toBe(true);
    expect(result.current.resultTable?.rows).toBeUndefined();
    expect(apiMocks.searchTable).toHaveBeenCalledTimes(1);
    await act(async () => delayedEditor.resolve(spellTableEditor()));
    await waitFor(() =>
      expect(result.current.resultTable?.rows?.has("spell:new")).toBe(true),
    );
    expect(apiMocks.searchTable).toHaveBeenCalledTimes(2);
  });

  it("keeps the table toggle with zero results and resets to List on an ineligible scope", async () => {
    const kind: QueryPredicate = { kind: "in", field: "kind", values: ["all_spells"] };
    const mixed: QueryPredicate = {
      kind: "in",
      field: "kind",
      values: ["all_spells", "weapon"],
    };
    const query = searchStateQueryString({
      ...DEFAULT_SEARCH_STATE,
      query: "fire",
      filter: kind,
    });
    history.replaceState(null, "", `/search${query}`);
    apiMocks.discoverFilterEditor.mockImplementation(async ({ filter }) =>
      filter?.values.length === 1 ? spellTableEditor() : editorFixture(),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.resultPage?.page.total).toBe(0));
    await waitFor(() => expect(result.current.resultTable?.showTable).toBe(false));
    act(() => result.current.resultTable?.setShowTable(true));
    expect(result.current.resultTable?.showTable).toBe(true);
    expect(apiMocks.searchTable).not.toHaveBeenCalled();
    act(() => result.current.setSearch({ ...result.current.search, filter: mixed }));
    await waitFor(() =>
      expect(result.current.resultFilter).toMatchObject({
        values: ["all_spells", "weapon"],
      }),
    );
    await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
    expect(result.current.resultTable).toBeUndefined();
    act(() => result.current.setSearch({ ...result.current.search, filter: kind }));
    await waitFor(() => expect(result.current.resultTable?.showTable).toBe(false));
  });

  it("restores copied pages from the URL and pushes page history for Back and Forward", async () => {
    history.replaceState({ atlasSearchPage: 19 }, "", "/search?q=fire&page=4");
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
      searchResultsPage(["spell:fireball"], { pageNumber: request.page.number }),
    );
    apiMocks.getRecordDetail.mockImplementation(
      async ({ record_key: key }: { record_key: string }) => ({
        ...detailFixture(key),
        artifact_generation: "generation-a",
      }),
    );
    const first = renderHook(() => useSearchWorkspace({ searchProfile: "bge-base" }), {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() => expect(first.result.current.resultPage?.page.number).toBe(4));
    expect(apiMocks.searchPage.mock.calls[0][0].page.number).toBe(4);
    act(() => first.result.current.setPageNumber(5));
    await waitFor(() => expect(first.result.current.resultPage?.page.number).toBe(5));
    expect(new URLSearchParams(location.search).get("page")).toBe("5");
    act(() => history.back());
    await waitFor(() => expect(first.result.current.pageNumber).toBe(4));
    act(() => history.forward());
    await waitFor(() => expect(first.result.current.pageNumber).toBe(5));
    act(() => first.result.current.selectRecord("spell:fireball"));
    await waitFor(() => expect(first.result.current.reading.detail).toBeDefined());
    expect(new URLSearchParams(location.search).get("page")).toBe("5");
    const copied = atlasRouter.latestLocation.href;
    first.unmount();
    history.replaceState(null, "", copied);
    const reloaded = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(reloaded.result.current.resultPage?.page.number).toBe(5),
    );
    expect(apiMocks.searchPage.mock.lastCall?.[0].page.number).toBe(5);
  });

  it("keeps the parent result selected for a direct embedded ability link", async () => {
    const key = "actors:scout";
    const navigation: RecordNavigationView = {
      ...rootNavigation(key),
      embedded_path: [{ collection: "/items", identity: { Stable: "scout-ability" } }],
    };
    const url = atlasRouter.buildLocation(
      searchDestination({
        selectedRecordKey: key,
        query: "?q=scout",
        selection: navigation,
      }),
    ).href;
    history.replaceState(null, "", url);
    apiMocks.searchPage.mockResolvedValue(searchResultsPage([key]));
    apiMocks.getRecordDetail.mockResolvedValue({
      ...detailFixture(key),
      selected: navigation,
      artifact_generation: "generation-a",
    });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.rows).toHaveLength(1));
    expect(result.current.selectedResultKey).toBe(key);
  });

  it("retains both independently returned legacy and remaster matches with the server's total", async () => {
    history.replaceState(null, "", "/search?q=opportunity");
    const keys = ["glossary:attack-of-opportunity", "glossary:reactive-strike"];
    const page = searchResultsPage(keys);
    page.rows[0].record = {
      ...page.rows[0].record,
      title: "Attack of Opportunity",
      edition: "legacy",
    };
    page.rows[1].record = {
      ...page.rows[1].record,
      title: "Reactive Strike",
      edition: "remaster",
    };
    apiMocks.searchPage.mockResolvedValue(page);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(
        result.current.resultPage?.rows.map((row) => row.record.record_key),
      ).toEqual(keys),
    );
    expect(result.current.resultPage?.page.total).toBe(2);
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toEqual({
      include_journal_pages: true,
      search_profile: "bge-base",
      ranking: "score",
      page: { number: 1, size: 25 },
      expected_artifact_generation: null,
      criteria: {
        kind: "text_search",
        query: "opportunity",
        filter: null,
        mode: "hybrid",
        search_content: "all",
      },
    });
  });

  it.each(["submit", "profile", "Back"] as const)(
    "discards a delayed workspace default after %s takes ownership of the search",
    async (change) => {
      history.replaceState(null, "", "/search?q=fire&search_profile=bge-base");
      const first = deferred<{ id: string }>();
      const adopt = vi.fn();
      const resolve = vi
        .fn()
        .mockReturnValueOnce(first.promise)
        .mockResolvedValue(undefined);
      const { result, rerender } = renderHook(
        ({ explicit }) =>
          useSearchWorkspace({
            searchProfile: "bge-base",
            resolveWorkspaceDefault: explicit ? undefined : resolve,
            adoptWorkspaceDefault: adopt,
          }),
        { wrapper: queryClientWrapper(), initialProps: { explicit: false } },
      );
      if (change === "Back") {
        apiMocks.getRecordDetail.mockResolvedValue(detailFixture("items:seed"));
        await act(async () => {
          await atlasRouter.navigate(
            searchDestination({
              query: "q=fire&search_profile=bge-base",
              selectedRecordKey: "items:seed",
            }),
          );
        });
      }
      const submit = () =>
        act(() => result.current.setSearch(result.current.search, "submit"));
      submit();
      await waitFor(() => expect(resolve).toHaveBeenCalledOnce());
      if (change === "submit") submit();
      if (change === "profile") rerender({ explicit: true });
      if (change === "Back") {
        act(() => atlasRouter.history.back());
        await waitFor(() => expect(location.pathname).toBe("/search"));
      }
      await act(async () => first.resolve({ id: "another-model" }));
      expect(adopt).not.toHaveBeenCalled();
      expect(new URLSearchParams(location.search).get("search_profile")).not.toBe(
        "another-model",
      );
      expect(result.current.search.query).toBe("fire");
    },
  );

  it("requests fresh evidence for the applied page and keeps it readable through retry and rapid toggles", async () => {
    history.replaceState(null, "", "/search?q=fire&page=2");
    const page = searchResultsPage(["spell:fireball"], { pageNumber: 2 });
    page.mode = { kind: "text_search", query: "fire", mode: "lexical" };
    apiMocks.searchPage.mockResolvedValue(page);
    const { result, rerender } = renderHook(
      ({ matchDisplay }: Pick<typeof DEFAULT_SEARCH_PREFERENCES, "matchDisplay">) =>
        useSearchWorkspace({
          searchProfile: "bge-base",
          keywordSearch: true,
          promoteKeyword: vi.fn(),
          semanticDefault: "bge-base",
          searchPreferences: { ...DEFAULT_SEARCH_PREFERENCES, matchDisplay },
        }),
      { initialProps: { matchDisplay: "hidden" }, wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage).toEqual(page));
    const url = location.href;
    const discoveries = apiMocks.discoverFilterEditor.mock.calls.length;
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
    const pending = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockReturnValueOnce(pending.promise);
    rerender({ matchDisplay: "sections" });
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      result_detail: "evidence",
      criteria: { query: "fire" },
      expected_artifact_generation: page.artifact_generation,
      page: { number: 2 },
    });
    expect(result.current.evidencePending).toBe(true);
    expect(result.current.resultPage).toEqual(page);
    expect(result.current.rerunSemantic).toBeDefined();
    rerender({ matchDisplay: "detailed" });
    const evidencePage: SearchResultsPage = { ...page, result_detail: "evidence" };
    await act(async () => pending.resolve(evidencePage));
    await waitFor(() => expect(result.current.evidencePending).toBe(false));
    expect(result.current.resultPage).toEqual(evidencePage);
    rerender({ matchDisplay: "hidden" });
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(2);
    apiMocks.searchPage.mockRejectedValueOnce(new Error("temporarily unavailable"));
    rerender({ matchDisplay: "detailed" });
    await waitFor(() => expect(result.current.resultsFailed).toBe(true));
    expect(result.current.evidencePending).toBe(true);
    expect(result.current.resultPage).toEqual(page);
    expect(result.current.rerunSemantic).toBeDefined();
    const late = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockReturnValueOnce(late.promise);
    act(() => result.current.refresh());
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(4));
    rerender({ matchDisplay: "hidden" });
    await act(async () => late.resolve(searchResultsPage(["spell:stale"])));
    expect(result.current.resultPage).toEqual(page);
    expect(result.current.resultsFailed).toBe(false);
    expect(location.href).toBe(url);
    expect(apiMocks.discoverFilterEditor).toHaveBeenCalledTimes(discoveries);
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(4);
    act(() => result.current.setPageNumber(1));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(5));
    expect(apiMocks.searchPage.mock.lastCall?.[0].result_detail).toBeUndefined();
  });

  it("keeps a changed generation paused across evidence toggles until refresh", async () => {
    history.replaceState(null, "", "/search?q=fire&page=2");
    const oldPage = searchResultsPage(["spell:fire"], { pageNumber: 2 });
    const freshPage = searchResultsPage(["spell:fresh"], {
      generation: "generation-b",
    });
    apiMocks.searchPage
      .mockResolvedValueOnce(oldPage)
      .mockRejectedValueOnce(
        new AtlasApiError(409, "The reference collection has changed", {
          code: "artifact_generation_changed",
          message: "The reference collection has changed",
          recoverable_action: "refresh_results",
        }),
      )
      .mockResolvedValue(freshPage);
    const { result, rerender } = renderHook(
      ({ matchDisplay }: Pick<typeof DEFAULT_SEARCH_PREFERENCES, "matchDisplay">) =>
        useSearchWorkspace({
          searchProfile: "bge-base",
          searchPreferences: { ...DEFAULT_SEARCH_PREFERENCES, matchDisplay },
        }),
      { initialProps: { matchDisplay: "hidden" }, wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage).toEqual(oldPage));
    rerender({ matchDisplay: "sections" });
    await waitFor(() => expect(result.current.resultsPaused).toBe(true));
    const notice = result.current.errorMessage;
    expect(notice).toBeTruthy();
    rerender({ matchDisplay: "hidden" });
    expect(result.current.errorMessage).toBe(notice);
    expect(result.current.resultPage).toEqual(oldPage);
    act(() => result.current.setPageNumber(3));
    expect(result.current.pageNumber).toBe(2);
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(2);
    await act(async () => result.current.refreshResults());
    await waitFor(() => expect(result.current.resultPage).toEqual(freshPage));
    expect(result.current.pageNumber).toBe(1);
    expect(result.current.resultsPaused).toBe(false);
    expect(result.current.errorMessage).toBeNull();
  });

  it("keeps a shared outage distinct from successful empty results", async () => {
    history.replaceState(null, "", "/search?q=fire");
    apiMocks.searchPage.mockRejectedValue(
      new AtlasConnectionError(false, new TypeError("private proxy diagnostic")),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultsFailed).toBe(true));
    expect(result.current.errorMessage).toBeNull();
    expect(result.current.resultPage).toBeUndefined();
  });

  it("restores an explicit profile and page together from browser history", async () => {
    history.replaceState(null, "", "/search?q=fire&search_profile=bge-base&page=5");
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
      searchResultsPage([], {
        pageNumber: request.page.number,
        profile: request.search_profile ?? undefined,
      }),
    );
    const { result, rerender } = renderHook(
      ({ profile }) => useSearchWorkspace({ searchProfile: profile }),
      { initialProps: { profile: "bge-base" }, wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(5));
    act(() => {
      history.pushState(
        null,
        "",
        "/search?q=fire&search_profile=embeddinggemma&page=4",
      );
      window.dispatchEvent(new PopStateEvent("popstate"));
      rerender({ profile: "embeddinggemma" });
    });
    await waitFor(() =>
      expect(result.current.resultPage?.search_profile).toBe("embeddinggemma"),
    );
    expect(result.current.pageNumber).toBe(4);
    expect(apiMocks.searchPage.mock.lastCall?.[0].page.number).toBe(4);
    expect(new URLSearchParams(location.search).get("page")).toBe("4");
  });

  it("replaces an out-of-range page once using current response bounds and preserves exact reading", async () => {
    history.replaceState(
      { retained: "history" },
      "",
      "/search/records/spell:heal?q=heal&limit=5&page=5&rank=4&record_view=explore#description",
    );
    apiMocks.getRecordDetail.mockImplementation(
      async (request: RecordDetailRequest) => {
        const key = request.record_key;
        return {
          ...detailFixture(key),
          selected: { ...rootNavigation(key), spell_rank: request?.spell_rank },
        };
      },
    );
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
      ...searchResultsPage(request.page.number === 3 ? ["spell:heal"] : [], {
        pageNumber: request.page.number,
      }),
      page: {
        number: request.page.number,
        size: 5,
        count: request.page.number === 3 ? 2 : 0,
        total: 12,
        has_more: false,
        next_page: null,
      },
    }));
    const initialLength = history.length;
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(3));
    expect(
      apiMocks.searchPage.mock.calls.map(([request]) => request.page.number),
    ).toEqual([5, 3]);
    expect(history.length).toBe(initialLength);
    expect(history.state.retained).toBe("history");
    expect(location.hash).toBe("#description");
    const params = new URLSearchParams(location.search);
    expect(params.get("page")).toBe("3");
    expect(params.get("rank")).toBe("4");
    expect(params.get("record_view")).toBe("explore");
    expect(result.current.selectedRecordKey).toBe("spell:heal");
  });

  it("normalizes an empty current result set to page one without a redirect loop", async () => {
    history.replaceState(null, "", "/search?q=ice&limit=5&page=6");
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
      ...searchResultsPage(),
      page: {
        number: request.page.number,
        size: 5,
        count: 0,
        total: 0,
        has_more: false,
        next_page: null,
      },
    }));
    const initialLength = history.length;
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(1));
    expect(
      apiMocks.searchPage.mock.calls.map(([request]) => request.page.number),
    ).toEqual([6, 1]);
    expect(new URLSearchParams(location.search).has("page")).toBe(false);
    expect(history.length).toBe(initialLength);
    await waitFor(() =>
      expect(result.current.referenceGeneration).toBe("generation-a"),
    );
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(2);
  });

  it("does not clamp a requested page with placeholder or late prior-criteria totals", async () => {
    seedSearchUrl("fire");
    const nextPage = deferred<SearchResultsPage>();
    apiMocks.searchPage
      .mockResolvedValueOnce({
        ...searchResultsPage(["spell:fire"]),
        page: { ...searchResultsPage().page, total: 1, count: 1 },
      })
      .mockReturnValueOnce(nextPage.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage).toBeDefined());
    act(() => result.current.setPageNumber(5));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    expect(result.current.pageNumber).toBe(5);
    expect(new URLSearchParams(location.search).get("page")).toBe("5");
    act(() => result.current.setSearch({ ...result.current.search, query: "ice" }));
    await act(async () =>
      nextPage.resolve({
        ...searchResultsPage([], { pageNumber: 5 }),
        page: { ...searchResultsPage().page, number: 5, total: 1 },
      }),
    );
    expect(new URLSearchParams(location.search).get("page")).toBeNull();
    expect(new URLSearchParams(location.search).get("q")).toBe("ice");
  });

  it("opens a submitted canonical key immediately without running text inference", async () => {
    history.replaceState(null, "", "/search?sort=random&seed=42");
    const key = "pathfinder-bestiary:j1mm6bb3hZ56jSrK";
    apiMocks.getRecordDetail.mockResolvedValue(detailFixture(key));
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: null, searchProfileUsable: false }),
      { wrapper: queryClientWrapper() },
    );
    act(() =>
      result.current.setSearch({ ...result.current.search, query: ` ${key} ` }),
    );
    expect(result.current.selectedRecordKey).toBe(key);
    await waitFor(() => expect(decodeURIComponent(location.pathname)).toContain(key));
    await waitFor(() =>
      expect(result.current.reading.detail?.record.record_key).toBe(key),
    );
    expect(apiMocks.searchPage).not.toHaveBeenCalled();
    expect(result.current.search.query).toBe("");
    expect(result.current.search.sort).toEqual({ kind: "random", seed: 42 });
  });

  it.each([
    "",
    "sort=name_asc",
    "sort=level_desc&sort=unit_price_asc",
    "sort=random&seed=42",
  ])(
    "uses Relevance for the first text query and restores the browse order (%s)",
    async (sort) => {
      history.replaceState(null, "", `/search?${sort}`);
      const { result } = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        { wrapper: queryClientWrapper() },
      );
      const browseOrder = result.current.search.sort;
      const submit = (query: string) =>
        act(() =>
          result.current.setSearch({ ...result.current.search, query }, "submit"),
        );

      submit("  fire  ");
      expect(effectiveResultSort(result.current.search)).toEqual({ kind: "relevance" });
      await waitFor(() =>
        expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
          criteria: { kind: "text_search", query: "fire" },
          page: { number: 1 },
        }),
      );
      expect(apiMocks.searchPage.mock.lastCall?.[0]).not.toHaveProperty("sort");
      expect(new URLSearchParams(location.search).has("seed")).toBe(false);

      const textOrder = {
        kind: "attributes",
        rules: [{ field: "level", direction: "asc" }],
      } satisfies ResultSort;
      act(() =>
        result.current.setSearch({ ...result.current.search, sort: textOrder }),
      );
      submit("ice");
      await waitFor(() =>
        expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
          criteria: { kind: "text_search", query: "ice" },
          sort: textOrder,
        }),
      );
      submit("   ");
      expect(result.current.search.sort).toEqual(browseOrder);
      await waitFor(() =>
        expect(new URLSearchParams(location.search).getAll("sort")).toEqual(
          new URLSearchParams(sort).getAll("sort"),
        ),
      );
      expect(new URLSearchParams(location.search).get("seed")).toBe(
        new URLSearchParams(sort).get("seed"),
      );
    },
  );

  it("uses Relevance when text replaces a sorted Similar search, then restores browse order", async () => {
    const browseOrder = { kind: "random", seed: 42 } as const;
    history.replaceState(
      { atlasSearchBrowseSort: browseOrder },
      "",
      "/search?similar=items:seed&sort=level_desc",
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    act(() =>
      result.current.setSearch({ ...result.current.search, query: "dragon" }, "submit"),
    );
    expect(result.current.search.similarSeed).toBeNull();
    expect(effectiveResultSort(result.current.search)).toEqual({ kind: "relevance" });
    await waitFor(() =>
      expect(new URLSearchParams(location.search).get("q")).toBe("dragon"),
    );

    act(() =>
      result.current.setSearch({ ...result.current.search, query: "" }, "submit"),
    );
    expect(result.current.search.sort).toEqual(browseOrder);
  });

  it("resets paging for explicit order and keeps linked order through recovery", async () => {
    history.replaceState(null, "", "/search?q=fire");
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
      ...searchResultsPage(["items:witness"], { pageNumber: request.page.number }),
      ...(request.criteria.kind === "similar_records" && request.criteria.similarity
        ? {
            mode: {
              kind: "similar_records",
              seed: summaryFixture(request.criteria.seed_record_key),
            },
            similarity: similarityConfigurationFixture(request.criteria.similarity),
          }
        : {}),
      sort:
        request.sort ??
        (request.criteria.kind === "list_records"
          ? { kind: "attributes", rules: [{ field: "name", direction: "asc" }] }
          : { kind: "relevance" }),
    }));
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(result.current.resultPage?.sort).toEqual({ kind: "relevance" }),
    );
    expect(result.current.search.sort).toBeUndefined();
    act(() => result.current.setPageNumber(3));
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(3));
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        sort: {
          kind: "attributes",
          rules: [{ field: "level", direction: "desc" }],
        } satisfies ResultSort,
      }),
    );
    await waitFor(() =>
      expect(result.current.resultPage?.sort).toEqual({
        kind: "attributes",
        rules: [{ field: "level", direction: "desc" }],
      }),
    );
    expect(result.current.pageNumber).toBe(1);
    expect(location.search).toContain("sort=level_desc");
    await act(async () => {
      await atlasRouter.navigate(
        searchDestination({
          query: searchStateQueryString({
            ...result.current.search,
            query: "",
            similarSeed: "items:seed",
            similarity: recordSimilarity,
          }),
        }),
      );
    });
    await waitFor(() =>
      expect(apiMocks.searchPage.mock.lastCall?.[0].criteria.kind).toBe(
        "similar_records",
      ),
    );
    expect(result.current.search.sort).toEqual({
      kind: "attributes",
      rules: [{ field: "level", direction: "desc" }],
    });
    await act(async () => result.current.refreshResults());
    await waitFor(() =>
      expect(result.current.resultPage?.sort).toEqual({
        kind: "attributes",
        rules: [{ field: "level", direction: "desc" }],
      }),
    );
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      sort: {
        kind: "attributes",
        rules: [{ field: "level", direction: "desc" }],
      } satisfies ResultSort,
      expected_artifact_generation: null,
      page: { number: 1 },
    });
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        sort: { kind: "relevance" } as const,
      }),
    );
    await waitFor(() =>
      expect(result.current.resultPage?.sort).toEqual({ kind: "relevance" }),
    );
    act(() =>
      result.current.setSearch({ ...result.current.search, similarSeed: null }),
    );
    expect(result.current.search.sort).toBeUndefined();
    expect(effectiveResultSort(result.current.search)).toEqual({
      kind: "attributes",
      rules: [{ field: "name", direction: "asc" }],
    });
  });

  it("rejects wrong-order responses instead of adopting their generation", async () => {
    history.replaceState(null, "", "/search?q=fire&sort=level_desc");
    apiMocks.searchPage.mockResolvedValue({
      ...searchResultsPage(),
      sort: {
        kind: "attributes",
        rules: [{ field: "name", direction: "asc" }],
      } satisfies ResultSort,
    });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(result.current.errorMessage).toBe("Try searching again."),
    );
    expect(result.current.resultPage).toBeUndefined();
    expect(result.current.referenceGeneration).toBeNull();
  });

  it("resolves a cold document before ranking and removes sibling rows while the next document is pending", async () => {
    const record_key = "journals:classes";
    const address = (id: string) => ({
      embedded_path: [{ collection: "/pages", identity: { Stable: id } }],
    });
    const url = (id: string) =>
      searchStateQueryString({
        ...DEFAULT_SEARCH_STATE,
        similarSeed: record_key,
        similarLocation: address(id),
      });
    history.replaceState(null, "", "/search" + url("psychic"));
    const firstLookup =
      deferred<import("../../generated/atlas").SimilaritySourceView>();
    apiMocks.getSimilaritySource.mockReturnValueOnce(firstLookup.promise);
    const secondRank = deferred<SearchResultsPage>();
    const seed = { kind: "record" as const, record_key, ...address("psychic") };
    const page: SearchResultsPage = {
      ...searchResultsPage(["spells:first"], { similarity: recordSimilarity }),
      mode: {
        kind: "similar_records",
        seed: summaryFixture(record_key, "Classes"),
        source: { seed, title: "Psychic" },
      },
    };
    apiMocks.searchPage.mockResolvedValueOnce(page).mockReturnValue(secondRank.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(apiMocks.getSimilaritySource).toHaveBeenCalled());
    expect(apiMocks.searchPage).not.toHaveBeenCalled();
    await act(async () =>
      firstLookup.resolve({
        source: { seed, title: "Psychic" },
        artifact_generation: "generation-a",
      }),
    );
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe("spells:first"),
    );
    await act(async () =>
      atlasRouter.navigate(searchDestination({ query: url("wizard") })),
    );
    await waitFor(() =>
      expect(apiMocks.searchPage.mock.lastCall?.[0].criteria.embedded_path).toEqual(
        address("wizard").embedded_path,
      ),
    );
    expect(result.current.resultPage).toBeUndefined();
    expect(result.current.resultsError).toBeNull();
  });

  it("retains the acknowledged document title after a failed lookup and a later failed ranking", async () => {
    const seed = {
      kind: "record" as const,
      record_key: "journals:classes",
      embedded_path: [{ collection: "/pages", identity: { Stable: "psychic" } }],
    };
    history.replaceState(
      null,
      "",
      "/search" +
        searchStateQueryString({
          ...DEFAULT_SEARCH_STATE,
          similarSeed: seed.record_key,
          similarLocation: { embedded_path: seed.embedded_path },
        }),
    );
    apiMocks.getSimilaritySource.mockRejectedValue(new Error("Lookup timed out"));
    const first = deferred<SearchResultsPage>();
    apiMocks.searchPage
      .mockReturnValueOnce(first.promise)
      .mockRejectedValue(new Error("Ranking timed out"));
    let workspace!: ReturnType<typeof useSearchWorkspace>;
    function Workspace() {
      const current = useSearchWorkspace({ searchProfile: "bge-base" });
      useLayoutEffect(() => {
        workspace = current;
      }, [current]);
      return <SearchView workspace={current} />;
    }
    render(
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>
          <SearchProfileProvider>
            <Workspace />
          </SearchProfileProvider>
        </App>
      </ConfigProvider>,
      { wrapper: queryClientWrapper() },
    );
    await screen.findByText("Couldn’t load source name");
    await act(async () =>
      first.resolve({
        ...searchResultsPage([], { similarity: recordSimilarity }),
        mode: {
          kind: "similar_records",
          seed: summaryFixture(seed.record_key, "Classes"),
          source: { seed, title: "Psychic", parent_title: "Classes" },
        },
      }),
    );
    await screen.findByRole("link", { name: "Psychic" });
    act(() =>
      workspace.setSearch({
        ...workspace.search,
        sort: { kind: "attributes", rules: [{ field: "level", direction: "desc" }] },
      }),
    );
    await screen.findByText("Unable to update results");
    expect(workspace.resultPage).toBeUndefined();
    expect(apiMocks.getSimilaritySource).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("link", { name: "Psychic" })).toBeVisible();
    expect(screen.queryByText("Couldn’t load source name")).toBeNull();
  });

  it.each([
    "record_not_found",
    "similarity_source_stale",
    "artifact_generation_changed",
  ] as const)(
    "preserves a confirmed source lookup failure (%s) across ranking acknowledgement",
    async (code) => {
      history.replaceState(null, "", "/search?similar=items:armor");
      apiMocks.getSimilaritySource.mockRejectedValue(
        new AtlasApiError(409, "Source changed", { code, message: "Source changed" }),
      );
      apiMocks.searchPage.mockResolvedValue({
        ...searchResultsPage([], { similarity: recordSimilarity }),
        mode: {
          kind: "similar_records",
          seed: summaryFixture("items:armor", "Old Armor"),
        },
      });
      const { result } = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        { wrapper: queryClientWrapper() },
      );
      await waitFor(() =>
        expect(result.current.referenceGeneration).toBe("generation-a"),
      );
      await waitFor(() => expect(result.current.similaritySource?.isError).toBe(true));
      expect(result.current.similaritySource?.data).toBeUndefined();
    },
  );

  it("retains loaded Similar rows and the seed title as updating while a new order is pending", async () => {
    history.replaceState(null, "", "/search?similar=items:armor");
    const original: SearchResultsPage = {
      ...searchResultsPage(["items:old"], { similarity: recordSimilarity }),
      mode: {
        kind: "similar_records",
        seed: summaryFixture("items:armor", "Leather Armor"),
      },
    };
    let finish!: (page: SearchResultsPage) => void;
    apiMocks.searchPage.mockResolvedValueOnce(original).mockReturnValueOnce(
      new Promise<SearchResultsPage>((resolve) => {
        finish = resolve;
      }),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.rows).toHaveLength(1));
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        sort: {
          kind: "attributes",
          rules: [{ field: "level", direction: "desc" }],
        } satisfies ResultSort,
      }),
    );
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    expect(result.current.resultPage).toEqual(original);
    expect(result.current.resultsPending).toBe("sort");
    await act(async () =>
      finish({
        ...original,
        sort: {
          kind: "attributes",
          rules: [{ field: "level", direction: "desc" }],
        } satisfies ResultSort,
        rows: [
          {
            record: summaryFixture("items:new"),
            relationship_evidence: [],
            matches: [],
          },
        ],
      }),
    );
    await waitFor(() =>
      expect(result.current.resultPage?.sort).toEqual({
        kind: "attributes",
        rules: [{ field: "level", direction: "desc" }],
      }),
    );
    expect(result.current.resultsPending).toBeUndefined();
    expect(result.current.resultPage?.rows[0].record.record_key).toBe("items:new");
  });

  it("keeps exact relationship scope through paging, recovery and contextual counts", async () => {
    const constraint = {
      direction: "incoming" as const,
      selection: {
        record_key: "items:armor",
        embedded_path: [{ collection: "items", identity: { Stable: "exact-entry" } }],
        field: null,
        passage: null,
        source_fingerprint: "checked-source",
      },
      include_contents: true,
    };
    history.replaceState(
      null,
      "",
      "/search" +
        searchStateQueryString({
          ...DEFAULT_SEARCH_STATE,
          filter: { kind: "relationship", relationship: constraint },
        }),
    );
    apiMocks.searchPage.mockImplementation((request: SearchResultsRequest) =>
      Promise.resolve({
        ...searchResultsPage([], { pageNumber: request.page.number }),
        sort: {
          kind: "attributes",
          rules: [{ field: "name", direction: "asc" }],
        } satisfies ResultSort,
        relationship_clauses: [
          {
            clause_id: request.criteria.filter!.clause_id!,
            relationship:
              request.criteria.filter!.kind === "relationship"
                ? request.criteria.filter!.relationship
                : constraint,

            record: summaryFixture("items:armor", "Leather Armor"),
            title: "Exact entry",
          },
        ],
      }),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => {
      expect(result.current.errorMessage).toBeNull();
      expect(result.current.resultPage).toBeDefined();
    });
    expect(result.current.filterCountsEnabled).toBe(true);
    expect(result.current.filterDiscoveryContext).toMatchObject({
      filter: { kind: "relationship", relationship: constraint },
    });
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(2));
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      criteria: { filter: { kind: "relationship", relationship: constraint } },
      expected_artifact_generation: "generation-a",
    });
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        filter: {
          kind: "relationship",
          clause_id: "link",
          relationship: { ...constraint, include_contents: false },
        },
      }),
    );
    await waitFor(() =>
      expect(
        result.current.resultPage?.relationship_clauses[0].relationship,
      ).toMatchObject({ include_contents: false }),
    );

    expect(result.current.pageNumber).toBe(1);
    expect(result.current.filterDiscoveryContext).toMatchObject({
      filter: {
        kind: "relationship",
        clause_id: "link",
        relationship: { ...constraint, include_contents: false },
      },
    });
    await act(async () => result.current.refreshResults());
    await waitFor(() => expect(result.current.resultPage).toBeDefined());
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      criteria: {
        filter: {
          kind: "relationship",
          clause_id: "link",
          relationship: { ...constraint, include_contents: false },
        },
      },
      expected_artifact_generation: null,
      page: { number: 1 },
    });
    expect(
      result.current.search.filter?.kind === "relationship"
        ? result.current.search.filter.relationship.selection
        : null,
    ).toEqual(constraint.selection);
  });

  it("switches ranking independently of the model and resets pagination", async () => {
    history.replaceState(null, "", "/search?q=harrowkin");
    apiMocks.searchPage.mockImplementation((request: SearchResultsRequest) =>
      Promise.resolve({
        ...searchResultsPage([], {
          profile: request.search_profile ?? undefined,
          pageNumber: request.page.number,
        }),
        ranking: request.ranking ?? "score",
      }),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "embeddinggemma" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.ranking).toBe("score"));
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(2));
    act(() => result.current.setSearch({ ...result.current.search, ranking: "rrf" }));
    await waitFor(() => expect(result.current.resultPage?.ranking).toBe("rrf"));
    expect(result.current.resultPage?.page.number).toBe(1);
    expect(result.current.resultPage?.search_profile).toBe("embeddinggemma");
    expect(new URLSearchParams(location.search).get("ranking")).toBe("rrf");
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      ranking: "rrf",
      search_profile: "embeddinggemma",
      criteria: { search_content: "all", kind: "text_search", query: "harrowkin" },
    });
  });

  it.each([
    { rank: undefined, pending: false },
    { rank: 5, pending: false },
    { rank: 5, pending: true },
  ])(
    "applies version and ranking settings while retaining exact match, focus and requested rank $rank (pending=$pending)",
    async ({ rank, pending }) => {
      const recordKey = "spell:heal";
      history.replaceState(
        null,
        "",
        "/search/records/" +
          recordKey +
          "?q=heal&page=2&record_view=explore&record_tab=similar",
      );
      const match: RecordNavigationView = {
        ...rootNavigation(recordKey),
        field: "/system/description/value",
        passage: {
          kind: "html_section",
          prepared_html_sha256: "prepared-a",
          canonical_text_sha256: "text-a",
          selection_version: "selection-v1",
          section_ordinal: 1,
          label: "Healing",
          chunk_bytes: { start: 10, end: 50 },
        },
        source_fingerprint: "source-a",
        ...(rank === undefined ? {} : { spell_rank: rank }),
      };
      const landing: RecordNavigationView = {
        ...rootNavigation(recordKey),
        embedded_path: [{ collection: "/items", identity: { Stable: "source-entry" } }],
        source_fingerprint: "source-a",
      };
      const section = deferred<RecordDetailView>();
      const selected = {
        ...detailFixture(recordKey),
        selected: { ...match, spell_rank: rank ?? 3 },
      };
      apiMocks.getRecordDetail.mockImplementation((request: RecordDetailRequest) => {
        const key = request.record_key;
        return request?.fields?.length
          ? pending
            ? section.promise
            : Promise.resolve(selected)
          : Promise.resolve({
              ...detailFixture(key),
              selected: { ...rootNavigation(key), spell_rank: 3 },
            });
      });
      apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
        ...searchResultsPage([], {
          profile: request.search_profile ?? undefined,
          pageNumber: request.page.number,
        }),
        ranking: request.ranking ?? "score",
      }));
      const { result, rerender } = renderHook(
        ({ profile }) => useSearchWorkspace({ searchProfile: profile }),
        {
          initialProps: { profile: "bge-base" },
          wrapper: queryClientWrapper(),
        },
      );
      await waitFor(() =>
        expect(result.current.resultPage?.search_profile).toBe("bge-base"),
      );
      await waitFor(() =>
        expect(result.current.reading.detail?.selected.spell_rank).toBe(3),
      );
      const exactRequest = { navigation: rootNavigation(recordKey), match, landing };
      act(() => result.current.reading.inspect(exactRequest));
      await waitFor(() =>
        expect(apiMocks.getRecordDetail).toHaveBeenLastCalledWith(
          expect.objectContaining({
            record_key: recordKey,
            fields: [match.field],
            passage: match.passage,
          }),
          expect.any(AbortSignal),
        ),
      );
      if (!pending) {
        await waitFor(() =>
          expect(result.current.reading.detail?.selected).toEqual(selected.selected),
        );
        await waitFor(() =>
          expect(
            selectedNavigation(parseSearchParams(location.search), recordKey),
          ).toEqual(match),
        );
        expect(
          selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
        ).toEqual(landing);
      }
      expect(result.current.reading.request).toBe(exactRequest);
      expect(result.current.reading.canGoBack).toBe(true);
      expect(result.current.pageNumber).toBe(2);
      apiMocks.searchPage.mockClear();
      act(() => {
        result.current.applySettings!(
          { ...result.current.search, ranking: "rrf" },
          "embeddinggemma",
        );
        rerender({ profile: "embeddinggemma" });
      });
      await waitFor(() => expect(result.current.resultPage?.ranking).toBe("rrf"));
      await act(async () => {
        await delay(350);
      });
      expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
      expect(new URLSearchParams(location.search).has("page")).toBe(false);
      expect(new URLSearchParams(location.search).get("record_view")).toBe("explore");
      expect(new URLSearchParams(location.search).get("record_tab")).toBe("similar");
      expect(location.pathname).toBe("/search/records/" + recordKey);
      expect(selectedNavigation(parseSearchParams(location.search), recordKey)).toEqual(
        match,
      );
      expect(
        selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
      ).toEqual(landing);
      expect(result.current.reading.request).toBe(exactRequest);
      expect(result.current.reading.canGoBack).toBe(true);
      if (pending) {
        await act(async () => section.resolve(selected));
        await waitFor(() =>
          expect(result.current.reading.detail?.selected).toEqual(selected.selected),
        );
        expect(
          selectedNavigation(parseSearchParams(location.search), recordKey),
        ).toEqual(match);
        expect(
          selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
        ).toEqual(landing);
      }
      expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
        search_profile: "embeddinggemma",
        ranking: "rrf",
        page: { number: 1 },
      });
    },
  );

  it("reselects sections from a stale copied link and keeps the original request until Apply", async () => {
    const embedded_path = [{ collection: "/pages", identity: { Stable: "psychic" } }];
    const seed = {
      kind: "record" as const,
      record_key: "journals:classes",
      embedded_path,
    };
    const source = { seed, title: "Psychic", parent_title: "Classes" };
    const filter = { kind: "in" as const, field: "kind", values: ["spell"] };
    const sort: ResultSort = {
      kind: "attributes",
      rules: [{ field: "name", direction: "asc" }],
    };
    const oldState = {
      ...DEFAULT_SEARCH_STATE,
      similarSeed: seed.record_key,
      similarLocation: { embedded_path },
      filter,
      sort,
      sourceSections: "custom" as const,
      similarity: {
        method: "passages" as const,
        decay: 0.5,
        candidate_parts: "any" as const,
        parts: ["retired-section"],
      },
      similarityGeneration: "generation-a",
    };
    history.replaceState(null, "", "/search" + searchStateQueryString(oldState));
    apiMocks.getSimilaritySource.mockResolvedValue({
      source,
      artifact_generation: "generation-b",
    });
    const inventory = similarityPartsFixture();
    apiMocks.getSimilarityParts.mockResolvedValue({
      ...inventory,
      core: null,
      seed,
      source,
      parts: inventory.parts
        .filter((part) => part.kind === "section")
        .map((part) => ({ ...part, owners: embedded_path, owner_label: "Psychic" })),
    });
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => {
      if (request.expected_artifact_generation === "generation-a")
        throw new AtlasApiError(409, "Collection changed", {
          code: "artifact_generation_changed",
          message: "Collection changed",
          recoverable_action: "refresh_results",
        });
      if (request.criteria.kind !== "similar_records" || !request.criteria.similarity)
        throw new Error("Expected Similar");
      return {
        ...searchResultsPage([], {
          generation: "generation-b",
          similarity: request.criteria.similarity,
        }),
        sort,
        mode: {
          kind: "similar_records",
          source,
          seed: summaryFixture(seed.record_key),
        },
      };
    });
    function Workspace() {
      const workspace = useSearchWorkspace({ searchProfile: "bge-base" });
      return <SearchView workspace={workspace} />;
    }
    render(
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>
          <SearchProfileProvider>
            <Workspace />
          </SearchProfileProvider>
        </App>
      </ConfigProvider>,
      { wrapper: queryClientWrapper() },
    );
    fireEvent.click(await screen.findByRole("button", { name: "Choose sections" }));
    const first = await screen.findByRole("checkbox", { name: "Description" });
    expect(first).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
    expect(apiMocks.getSimilarityParts.mock.calls[0][0]).toMatchObject({
      seed,
      expected_artifact_generation: null,
    });
    fireEvent.click(first);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(new URLSearchParams(location.search).get("similarity_generation")).toBe(
      "generation-a",
    );
    expect(apiMocks.searchPage).toHaveBeenCalled();
    expect(
      apiMocks.searchPage.mock.calls.every(
        ([r]) => r.expected_artifact_generation === "generation-a",
      ),
    ).toBe(true);
    fireEvent.click(await screen.findByRole("button", { name: "Choose sections" }));
    const next = await screen.findByRole("checkbox", { name: "Description" });
    expect(next).not.toBeChecked();
    fireEvent.click(next);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
        expected_artifact_generation: "generation-b",
        sort,
        criteria: {
          embedded_path,
          seed_record_key: seed.record_key,
          filter,
          similarity: { parts: ["description-b"] },
        },
      }),
    );
    await screen.findByText("No matching records.");
    expect(
      decodeSearchStateFromParams(new URLSearchParams(location.search)),
    ).toMatchObject({
      similarityGeneration: "generation-b",
      similarity: { parts: ["description-b"] },
    });
  });

  it("applies reloaded B parts without a separate refresh and retires late A reads", async () => {
    history.replaceState(null, "", "/search?similar=hazards%3Abrown-mold");
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const oldPage = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockImplementation((request: SearchResultsRequest) => {
      const similarity =
        request.criteria.kind === "similar_records"
          ? request.criteria.similarity
          : undefined;
      const page = {
        ...searchResultsPage([], {
          generation: request.expected_artifact_generation ?? "generation-a",
        }),
        ...(similarity
          ? {
              mode: {
                kind: "similar_records",
                seed: summaryFixture("hazards:brown-mold"),
              },
              similarity: similarityConfigurationFixture(similarity),
            }
          : {}),
      };
      return apiMocks.searchPage.mock.calls.length === 2
        ? oldPage.promise
        : Promise.resolve(page);
    });
    apiMocks.getSimilarityParts
      .mockRejectedValueOnce(
        new AtlasApiError(409, "Collection changed", {
          code: "artifact_generation_changed",
          message: "Collection changed",
          recoverable_action: "refresh_results",
        }),
      )
      .mockResolvedValue(similarityPartsFixture());
    apiMocks.getRecordDetail
      .mockImplementationOnce(({ record_key: key }: { record_key: string }) =>
        Promise.resolve({ ...detailFixture(key), artifact_generation: "generation-a" }),
      )
      .mockImplementation(({ record_key: key }: { record_key: string }) =>
        Promise.resolve({ ...detailFixture(key), artifact_generation: "generation-b" }),
      );
    let workspace!: ReturnType<typeof useSearchWorkspace>;
    function SettingsWorkspace() {
      const current = useSearchWorkspace({ searchProfile: "bge-base" });
      useLayoutEffect(() => {
        workspace = current;
      }, [current]);
      return (
        <>
          <SearchSettings
            search={current.search}
            seed={{ kind: "record", record_key: "hazards:brown-mold" }}
            generation={current.resultPage?.artifact_generation}
            onApply={current.applySettings!}
          />
          <output aria-label="Result collection">
            {current.resultPage?.artifact_generation}
          </output>
        </>
      );
    }
    render(
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>
          <SearchProfileProvider>
            <SettingsWorkspace />
          </SearchProfileProvider>
        </App>
      </ConfigProvider>,
      { wrapper: queryClientWrapper(client) },
    );
    await waitFor(() =>
      expect(screen.getByLabelText("Result collection")).toHaveTextContent(
        "generation-a",
      ),
    );
    act(() => {
      workspace.selectRecord("spell:heal");
      workspace.positions.saveList(187);
      workspace.positions.saveReader("spell:heal", 93);
      void client.invalidateQueries({ queryKey: ["results"] });
    });
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(workspace.reading.detail?.artifact_generation).toBe("generation-a"),
    );
    client.setQueryData(["encounter", "draft"], { name: "Unsaved encounter" });
    fireEvent.click(screen.getByRole("button", { name: "Search settings" }));
    fireEvent.click(screen.getByRole("button", { name: "Choose sections" }));
    fireEvent.click(await screen.findByRole("button", { name: "Reload sections" }));
    await screen.findByRole("checkbox", { name: "Description" });
    const selectAll = screen.getByRole("checkbox", { name: "Select all" });
    expect(selectAll).toBeChecked();
    fireEvent.click(selectAll);
    expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
    fireEvent.click(screen.getByRole("checkbox", { name: "Description" }));
    expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(screen.getByLabelText("Result collection")).toHaveTextContent(
        "generation-b",
      ),
    );
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(3);
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      expected_artifact_generation: "generation-b",
      criteria: { similarity: { parts: ["description-b"] } },
      page: { number: 1 },
    });
    expect(apiMocks.searchPage.mock.calls[1][1].aborted).toBe(true);
    await act(async () => {
      oldPage.resolve(searchResultsPage(["spell:late-a"]));
      await delay(350);
    });
    expect(workspace.resultPage?.artifact_generation).toBe("generation-b");
    expect(workspace.errorMessage).toBeNull();
    expect(workspace.selectedRecordKey).toBe("spell:heal");
    expect(workspace.reading.request?.navigation.record_key).toBe("spell:heal");
    await waitFor(() =>
      expect(workspace.reading.detail?.artifact_generation).toBe("generation-b"),
    );
    expect(workspace.positions.readList()).toBe(187);
    expect(workspace.positions.readReader("spell:heal")).toBe(93);
    expect(client.getQueryData(["encounter", "draft"])).toEqual({
      name: "Unsaved encounter",
    });
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(3);
    expect(
      client
        .getQueryCache()
        .findAll({ queryKey: ["results"] })
        .some((query) => query.queryKey.includes("generation-a")),
    ).toBe(false);
  });

  it.each([0, 3, 5])(
    "omits a resolved default rank and restores explicitly selected rank %s on reload",
    async (rank) => {
      history.replaceState(null, "", "/search/records/spells:fireball");
      apiMocks.getRecordDetail.mockImplementation((selection) => {
        const key = selection.record_key;
        const detail = detailFixture(key);
        detail.selected = {
          ...detail.selected,
          spell_rank: selection?.spell_rank ?? 3,
        };
        return Promise.resolve(detail);
      });
      const first = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        {
          wrapper: queryClientWrapper(),
        },
      );
      await waitFor(() =>
        expect(first.result.current.reading.detail?.selected.spell_rank).toBe(3),
      );
      expect(new URLSearchParams(location.search).has("rank")).toBe(false);
      act(() =>
        first.result.current.reading.changeRank({
          ...first.result.current.reading.detail!.selected,
          spell_rank: rank,
        }),
      );
      await waitFor(() =>
        expect(new URLSearchParams(location.search).get("rank")).toBe(String(rank)),
      );
      first.unmount();
      const reloaded = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        {
          wrapper: queryClientWrapper(),
        },
      );
      await waitFor(() =>
        expect(reloaded.result.current.reading.detail?.selected.spell_rank).toBe(rank),
      );
      expect(apiMocks.getRecordDetail).toHaveBeenLastCalledWith(
        expect.objectContaining({ record_key: "spells:fireball", spell_rank: rank }),
        expect.any(AbortSignal),
      );
    },
  );

  it("preserves externally restored criteria and page while the same record remains selected", async () => {
    const recordKey = "spells:fireball";
    history.replaceState(null, "", "/search/records/" + recordKey + "?q=fire&page=2");
    apiMocks.getRecordDetail.mockResolvedValue(detailFixture(recordKey));
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
      ...searchResultsPage([recordKey], { pageNumber: request.page.number }),
      page: { ...searchResultsPage().page, number: request.page.number, total: 100 },
    }));
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.reading.detail).toBeDefined());
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(2));
    const readingRequest = result.current.reading.request;
    const visits: string[] = [];
    const unsubscribe = atlasRouter.subscribe("onBeforeNavigate", ({ toLocation }) =>
      visits.push(toLocation.href),
    );
    onTestFinished(unsubscribe);
    await act(async () => {
      await atlasRouter.navigate(
        searchDestination({
          selectedRecordKey: recordKey,
          query: "?q=ice&search_profile=bge-base",
          page: 3,
        }),
      );
    });
    await waitFor(() => expect(result.current.search.query).toBe("ice"));
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(3));
    expect(result.current.reading.request).toBe(readingRequest);
    expect(new URLSearchParams(location.search).get("q")).toBe("ice");
    expect(new URLSearchParams(location.search).get("page")).toBe("3");
    expect(visits.length).toBeGreaterThan(0);
    for (const href of visits) {
      const params = new URL(href, location.origin).searchParams;
      expect(params.get("q")).toBe("ice");
      expect(params.get("page")).toBe("3");
    }
  });

  it("restores incoming focus into a retained root reader before serializing its URL", async () => {
    const recordKey = "actors:retained";
    history.replaceState(null, "", "/search/records/" + recordKey);
    apiMocks.getRecordDetail.mockResolvedValue(detailFixture(recordKey));
    const { result, rerender } = renderHook(
      ({ enabled }) => useSearchWorkspace({ enabled, searchProfile: "bge-base" }),
      { initialProps: { enabled: true }, wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.reading.detail).toBeDefined());
    const landing: RecordNavigationView = {
      ...rootNavigation(recordKey),
      embedded_path: [{ collection: "/items", identity: { Stable: "seize" } }],
    };
    const visitedFocus: Array<RecordNavigationView | undefined> = [];
    const unsubscribe = atlasRouter.subscribe("onBeforeNavigate", ({ toLocation }) => {
      if (toLocation.pathname === "/search/records/" + recordKey)
        visitedFocus.push(selectedNavigation(toLocation.search, recordKey, "focus"));
    });
    onTestFinished(unsubscribe);
    rerender({ enabled: false });
    await act(async () => {
      await atlasRouter.navigate(recordDestination({ recordKey }));
      await atlasRouter.navigate(
        searchDestination({ selectedRecordKey: recordKey, landing }),
      );
    });
    rerender({ enabled: true });
    await waitFor(() => expect(result.current.reading.landing).toEqual(landing));
    expect(
      selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
    ).toEqual(landing);
    expect(result.current.reading.request).toEqual({
      navigation: rootNavigation(recordKey),
      landing,
    });
    expect(visitedFocus.length).toBeGreaterThan(0);
    for (const focus of visitedFocus) expect(focus).toEqual(landing);
    for (const [selection] of apiMocks.getRecordDetail.mock.calls) {
      const key = selection.record_key;
      expect(key).toBe(recordKey);
      expect(selection).toEqual({
        record_key: recordKey,
        embedded_path: [],
        fields: [],
        passage: null,
        source_fingerprint: null,
        include_build_choices: true,
        include_character_sheet: true,
      });
    }
    const otherLanding = {
      ...landing,
      embedded_path: [{ collection: "/items", identity: { Stable: "other" } }],
    };
    await act(async () => {
      await atlasRouter.navigate(
        searchDestination({ selectedRecordKey: recordKey, landing: otherLanding }),
      );
    });
    await waitFor(() => expect(result.current.reading.landing).toEqual(otherLanding));
    expect(
      selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
    ).toEqual(otherLanding);
    await act(async () => atlasRouter.history.back());
    await waitFor(() => expect(result.current.reading.landing).toEqual(landing));
    expect(
      selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
    ).toEqual(landing);
    act(() =>
      result.current.reading.changeRank({
        ...rootNavigation(recordKey),
        spell_rank: 0,
      }),
    );
    await waitFor(() =>
      expect(new URLSearchParams(location.search).get("rank")).toBe("0"),
    );
    expect(
      selectedNavigation(parseSearchParams(location.search), recordKey, "focus"),
    ).toEqual(landing);
  });

  it("retains the exact local match request when its URL round trip reorders passage fields", async () => {
    const recordKey = "actors:passage";
    history.replaceState(null, "", "/search/records/" + recordKey + "?q=variance");
    const match: RecordNavigationView = {
      record_key: recordKey,
      embedded_path: [],
      field: "/system/description/value",
      passage: {
        kind: "html_section",
        prepared_html_sha256: "prepared-a",
        canonical_text_sha256: "text-a",
        selection_version: "selection-v1",
        section_ordinal: 1,
        label: "Brood Variance",
        chunk_bytes: { start: 10, end: 50 },
      },
      source_fingerprint: "source-a",
    };
    apiMocks.getRecordDetail.mockImplementation((request: RecordDetailRequest) => {
      const key = request.record_key;
      const detail = detailFixture(key);
      return Promise.resolve(request ? { ...detail, selected: match } : detail);
    });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.reading.detail).toBeDefined());
    const request = { navigation: rootNavigation(recordKey), match };
    act(() => result.current.reading.inspect(request));
    await waitFor(() => expect(result.current.reading.detail?.selected).toEqual(match));
    await waitFor(() =>
      expect(selectedNavigation(parseSearchParams(location.search), recordKey)).toEqual(
        match,
      ),
    );
    expect(result.current.reading.request).toBe(request);
    expect(result.current.reading.request?.match).toBe(match);
    expect(apiMocks.getRecordDetail).toHaveBeenLastCalledWith(
      {
        record_key: recordKey,
        embedded_path: [],
        fields: [match.field],
        passage: match.passage,
        source_fingerprint: "source-a",
        expected_artifact_generation: "test-generation",
      },
      expect.any(AbortSignal),
    );
    expect(apiMocks.getRecordDetail).toHaveBeenCalledTimes(2);
  });

  it("restores similarity URLs, disables contextual counts, sends stateless pages, and replaces or clears the criterion", async () => {
    localStorage.setItem(
      KIND_PREFERENCE_KEY,
      JSON.stringify({ include: ["creature"], exclude: [] }),
    );
    const filter = { kind: "in" as const, field: "kind", values: ["spell"] };
    const state = {
      ...DEFAULT_SEARCH_STATE,
      similarSeed: "items:seed",
      mode: "similar_records" as const,
      filter,
    };
    const similarUrl = "/search" + searchStateQueryString(state);
    history.replaceState(null, "", similarUrl);
    apiMocks.discoverFilterEditor.mockResolvedValue(filterEditor());
    apiMocks.searchPage.mockImplementation((request: SearchResultsRequest) =>
      Promise.resolve({
        ...searchResultsPage(),
        similarity: similarityConfigurationFixture(recordSimilarity),
        page: { ...searchResultsPage().page, number: request.page.number, total: 100 },
        mode: { kind: "similar_records", seed: summaryFixture("items:seed", "Seed") },
      }),
    );
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.resultPage).toBeDefined());
    expect(result.current.search.filter).toMatchObject(filter);
    expect(apiMocks.searchPage.mock.calls[0][0].criteria).toEqual({
      kind: "similar_records",
      search_content: "all",
      source_sections: "all",
      seed_record_key: "items:seed",
      similarity: recordSimilarity,
      filter: result.current.search.filter,
    });
    expect(apiMocks.discoverFilterCounts).not.toHaveBeenCalled();
    expect(result.current.filterEditor).toBeDefined();
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(result.current.resultPage?.page.number).toBe(2));
    expect(apiMocks.searchPage.mock.calls[1][0]).toEqual({
      result_detail: "evidence",
      search_profile: "bge-base",
      criteria: {
        kind: "similar_records",
        search_content: "all",
        source_sections: "all",
        seed_record_key: "items:seed",
        similarity: recordSimilarity,
        filter: result.current.search.filter,
      },
      page: { number: 2, size: 25 },
      expected_artifact_generation: "generation-a",
    });
    act(() => result.current.setSearch({ ...result.current.search, query: "dragon" }));
    expect(result.current.search.similarSeed).toBeNull();
    await waitFor(() => expect(window.location.search).not.toContain("similar="));
    // Back/Forward use the same popstate restoration owner as real browser history.
    act(() => {
      history.replaceState(null, "", similarUrl);
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(result.current.search.similarSeed).toBe("items:seed");
    expect(result.current.pageNumber).toBe(1);
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        similarSeed: null,
        mode: "browse",
      }),
    );
    expect(result.current.search.filter).toMatchObject(filter);
    expect(result.current.search.query).toBe("");
  });

  it("switches a later page atomically, rejects late old rows, and retains exact reading and shared caches", async () => {
    history.replaceState(
      null,
      "",
      "/search" +
        searchStateQueryString({
          ...DEFAULT_SEARCH_STATE,
          query: "dirge",
          mode: "text_search",
          filter: { kind: "in", field: "kind", values: ["spell"] },
        }),
    );
    const oldPage = deferred<SearchResultsPage>();
    const newPage = deferred<SearchResultsPage>();
    apiMocks.getRecordDetail.mockImplementation((selection: RecordDetailRequest) => {
      const detail = {
        ...detailFixture("spell:heal", "Heal"),
        artifact_generation: "generation-a",
      };
      if (!selection) return Promise.resolve(detail);
      const { fields, ...address } = selection;
      return Promise.resolve({
        ...detail,
        selected: { ...address, field: fields?.[0] ?? null },
      });
    });
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["items:base"]))
      .mockReturnValueOnce(oldPage.promise)
      .mockReturnValueOnce(newPage.promise);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { result, rerender } = renderHook(
      ({ profile }) => useSearchWorkspace({ searchProfile: profile }),
      { initialProps: { profile: "bge-base" }, wrapper: queryClientWrapper(client) },
    );
    await waitFor(() => expect(result.current.resultPage?.rows).toHaveLength(1));
    act(() => result.current.selectRecord("spell:heal"));
    await waitFor(() => expect(result.current.reading.detail).toBeDefined());
    const exact = {
      ...result.current.reading.request!,
      navigation: {
        ...result.current.reading.request!.navigation,
        embedded_path: [
          { collection: "items", identity: { Stable: "embedded-spell" } },
        ],
        field: "/system/description/value",
        source_fingerprint: "snapshot-a",
      },
    };
    act(() => result.current.reading.inspect(exact));
    const positions = result.current.positions;
    const criteria = result.current.search;
    const graphKey = ["related-records", "shared-graph"];
    client.setQueryData(graphKey, { retained: true });
    act(() => result.current.setPageNumber(4));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    expect(result.current.resultPage?.rows[0].record.record_key).toBe("items:base");
    rerender({ profile: "embeddinggemma" });
    expect(result.current.pageNumber).toBe(1);
    expect(result.current.resultPage).toBeUndefined();
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(3));
    expect(apiMocks.searchPage.mock.calls[2][0]).toMatchObject({
      search_profile: "embeddinggemma",
      page: { number: 1 },
      expected_artifact_generation: "generation-a",
    });
    await act(async () =>
      newPage.resolve(
        searchResultsPage(["items:gemma"], { profile: "embeddinggemma" }),
      ),
    );
    await act(async () =>
      oldPage.resolve(searchResultsPage(["items:old-late"], { pageNumber: 4 })),
    );
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe("items:gemma"),
    );
    expect(result.current.search).toBe(criteria);
    expect(result.current.selectedRecordKey).toBe("spell:heal");
    expect(result.current.reading.request).toEqual(exact);
    expect(
      selectedNavigation(
        parseSearchParams(window.location.search),
        exact.navigation.record_key,
      ),
    ).toMatchObject(exact.navigation);
    expect(result.current.positions).toBe(positions);
    expect(client.getQueryData(graphKey)).toEqual({ retained: true });
    expect(apiMocks.discoverFilterEditor).toHaveBeenCalledTimes(2);
    expect(apiMocks.discoverFilterCounts).not.toHaveBeenCalled();
    expect(
      apiMocks.searchPage.mock.calls.filter(
        ([request]) => request.search_profile === "embeddinggemma",
      ),
    ).toHaveLength(1);
  });

  it("adopts only the current profile's first generation without repeating its inference", async () => {
    seedSearchUrl();
    const abandoned = deferred<SearchResultsPage>();
    apiMocks.searchPage.mockReturnValueOnce(abandoned.promise).mockResolvedValue(
      searchResultsPage(["items:current"], {
        profile: "embeddinggemma",
        generation: "generation-b",
      }),
    );
    const { result, rerender } = renderHook(
      ({ profile }) => useSearchWorkspace({ searchProfile: profile }),
      {
        initialProps: { profile: "bge-base" },
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    rerender({ profile: "embeddinggemma" });
    await waitFor(() =>
      expect(result.current.resultPage?.artifact_generation).toBe("generation-b"),
    );
    await act(async () => abandoned.resolve(searchResultsPage()));
    expect(result.current.resultPage?.artifact_generation).toBe("generation-b");
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(2);
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(3));
    expect(apiMocks.searchPage.mock.calls[2][0]).toMatchObject({
      search_profile: "embeddinggemma",
      expected_artifact_generation: "generation-b",
    });
  });

  it("retains pending explicit URL intent through criterion and record-selection writes without starting retrieval", async () => {
    history.replaceState(null, "", "/search?q=heal&search_profile=embeddinggemma");
    apiMocks.getRecordDetail.mockImplementation(
      ({ record_key: key }: { record_key: string }) =>
        Promise.resolve(detailFixture(key)),
    );
    const { result } = renderHook(
      () =>
        useSearchWorkspace({
          searchProfile: null,
          pendingUrlProfile: "embeddinggemma",
        }),
      { wrapper: queryClientWrapper() },
    );
    act(() => result.current.setSearch({ ...result.current.search, query: "frost" }));
    expect(new URLSearchParams(window.location.search).get("search_profile")).toBe(
      "embeddinggemma",
    );
    act(() => result.current.selectRecord("spell:heal"));
    await waitFor(() => expect(result.current.reading.detail).toBeDefined());
    expect(new URLSearchParams(window.location.search).get("search_profile")).toBe(
      "embeddinggemma",
    );
    act(() => result.current.selectRecord(null));
    await waitFor(() => expect(window.location.pathname).toBe("/search"));
    expect(new URLSearchParams(window.location.search).get("search_profile")).toBe(
      "embeddinggemma",
    );
    expect(new URLSearchParams(window.location.search).get("q")).toBe("frost");
    expect(apiMocks.searchPage).not.toHaveBeenCalled();
  });

  it("rejects a successful response for another profile and keeps model-free Similar usable", async () => {
    seedSearchUrl();
    apiMocks.searchPage.mockResolvedValue(
      searchResultsPage([], { profile: "embeddinggemma" }),
    );
    const { result, rerender } = renderHook(
      ({ usable }) =>
        useSearchWorkspace({ searchProfile: "bge-base", searchProfileUsable: usable }),
      { initialProps: { usable: true }, wrapper: queryClientWrapper() },
    );
    await waitFor(() =>
      expect(result.current.errorMessage).toBe("Try searching again."),
    );
    expect(result.current.resultPage).toBeUndefined();
    rerender({ usable: false });
    apiMocks.searchPage.mockResolvedValue({
      ...searchResultsPage(["items:similar"], { similarity: recordSimilarity }),
      mode: { kind: "similar_records", seed: summaryFixture("items:seed") },
    });
    await act(async () => {
      await atlasRouter.navigate(
        searchDestination({
          query: searchStateQueryString({
            ...result.current.search,
            query: "",
            similarSeed: "items:seed",
            similarity: recordSimilarity,
          }),
        }),
      );
    });
    await waitFor(() => expect(result.current.resultPage?.rows).toHaveLength(1));
    expect(
      apiMocks.searchPage.mock.calls[apiMocks.searchPage.mock.calls.length - 1]?.[0],
    ).toMatchObject({
      search_profile: "bge-base",
      criteria: { kind: "similar_records" },
    });
  });

  it("does not adopt a generation when an abandoned criterion finishes late", async () => {
    history.replaceState(null, "", "/search?similar=items:first");
    const first = deferred<SearchResultsPage>();
    const similarity = similarityConfigurationFixture({
      method: "passages",
      decay: 0.5,
      parts: null,
      candidate_parts: "any",
    });
    apiMocks.searchPage.mockReturnValueOnce(first.promise).mockResolvedValue({
      ...searchResultsPage([], { generation: "generation-b" }),
      mode: { kind: "similar_records", seed: summaryFixture("items:second") },
      similarity,
    });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    await act(async () => {
      await atlasRouter.navigate(
        searchDestination({
          query: searchStateQueryString({
            ...result.current.search,
            query: "",
            similarSeed: "items:second",
            similarity: recordSimilarity,
          }),
        }),
      );
    });
    await waitFor(() =>
      expect(result.current.resultPage?.artifact_generation).toBe("generation-b"),
    );
    await act(async () =>
      first.resolve({
        ...searchResultsPage([], { generation: "generation-a" }),
        mode: { kind: "similar_records", seed: summaryFixture("items:first") },
        similarity,
      }),
    );
    expect(result.current.resultPage?.artifact_generation).toBe("generation-b");
    act(() => result.current.setPageNumber(2));
    await waitFor(() =>
      expect(apiMocks.searchPage).toHaveBeenLastCalledWith(
        expect.objectContaining({
          expected_artifact_generation: "generation-b",
          page: { number: 2, size: 25 },
        }),
        expect.any(AbortSignal),
      ),
    );
  });

  it("adopts a successful cached first response on reactivation without repeating retrieval", async () => {
    seedSearchUrl();
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false, staleTime: 20_000 } },
    });
    const first = deferred<SearchResultsPage>();
    apiMocks.searchPage
      .mockReturnValueOnce(first.promise)
      .mockImplementation(async (request: SearchResultsRequest) =>
        searchResultsPage([], { pageNumber: request.page.number }),
      );
    const { result, rerender } = renderHook(
      ({ enabled }) => useSearchWorkspace({ searchProfile: "bge-base", enabled }),
      { initialProps: { enabled: true }, wrapper: queryClientWrapper(client) },
    );
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    rerender({ enabled: false });
    await act(async () => {
      first.resolve(searchResultsPage());
      await first.promise;
    });
    await waitFor(() =>
      expect(
        client
          .getQueryCache()
          .findAll({ queryKey: ["results"] })
          .some((query) => query.state.status === "success"),
      ).toBe(true),
    );
    rerender({ enabled: true });
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
      expected_artifact_generation: "generation-a",
      page: { number: 2 },
    });
  });

  it("adopts the first generation without repeating retrieval", async () => {
    seedSearchUrl();
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() =>
      expect(result.current.resultPage?.artifact_generation).toBe("generation-a"),
    );
    await waitFor(() =>
      expect(result.current.referenceGeneration).toBe("generation-a"),
    );
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
    expect(apiMocks.searchPage).toHaveBeenCalledWith(
      expect.objectContaining({ expected_artifact_generation: null }),
      expect.any(AbortSignal),
    );
  });

  it("pauses a changed generation and refreshes page one without retaining late A reads", async () => {
    seedSearchUrl();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const oldDetail = deferred<ReturnType<typeof detailFixture>>();
    const oldPage = deferred<SearchResultsPage>();
    const oldCatalog = deferred<FilterEditorView>();
    const freshPage = deferred<SearchResultsPage>();
    const freshCatalog = deferred<FilterEditorView>();
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["spell:old"]))
      .mockReturnValueOnce(oldPage.promise)
      .mockRejectedValueOnce(
        new AtlasApiError(409, "The reference collection has changed", {
          code: "artifact_generation_changed",
          message: "The reference collection has changed",
          recoverable_action: "refresh_results",
        }),
      )
      .mockReturnValue(freshPage.promise);
    apiMocks.getRecordDetail.mockReturnValueOnce(oldDetail.promise).mockResolvedValue({
      ...detailFixture("spell:heal"),
      artifact_generation: "generation-b",
    });
    apiMocks.discoverFilterEditor
      .mockResolvedValueOnce(filterEditor())
      .mockReturnValueOnce(oldCatalog.promise)
      .mockReturnValue(freshCatalog.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(client),
      },
    );
    await waitFor(() =>
      expect(result.current.resultPage?.artifact_generation).toBe("generation-a"),
    );
    act(() => result.current.selectRecord("spell:heal"));
    await waitFor(() => expect(apiMocks.getRecordDetail).toHaveBeenCalledTimes(1));
    // A background catalog read can remain queued when another page reports B.
    act(() => {
      void client.invalidateQueries({ queryKey: ["filter-discovery"] });
    });
    await waitFor(() => expect(apiMocks.discoverFilterEditor).toHaveBeenCalledTimes(2));
    act(() => {
      void client.invalidateQueries({ queryKey: ["results"] });
    });
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(result.current.resultsPaused).toBe(true));
    expect(result.current.pageNumber).toBe(2);
    act(() => result.current.setPageNumber(3));
    expect(result.current.pageNumber).toBe(2);
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(3);
    client.setQueryData(["encounter", "draft"], { name: "Preserved encounter" });
    client.setQueryData(["saved-list", "draft"], { name: "Preserved list" });
    const criteria = result.current.search;
    await act(async () => result.current.refreshResults());
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(4));
    expect(apiMocks.searchPage).toHaveBeenLastCalledWith(
      {
        include_journal_pages: true,
        ranking: "score",
        search_profile: "bge-base",
        criteria: {
          search_content: "all",
          kind: "text_search",
          query: "dirge",
          filter: null,
          mode: "hybrid",
        },
        page: { number: 1, size: 25 },
        expected_artifact_generation: null,
      },
      expect.any(AbortSignal),
    );
    expect(result.current.resultPage).toBeUndefined();
    expect(result.current.filterEditor).toBeUndefined();
    expect(result.current.search).toEqual(criteria);
    expect(result.current.selectedRecordKey).toBe("spell:heal");
    expect(client.getQueryData(["encounter", "draft"])).toEqual({
      name: "Preserved encounter",
    });
    expect(client.getQueryData(["saved-list", "draft"])).toEqual({
      name: "Preserved list",
    });
    expect(apiMocks.getRecordDetail.mock.calls[0][1].aborted).toBe(true);
    expect(apiMocks.discoverFilterEditor.mock.calls[1][1].aborted).toBe(true);
    await act(async () => {
      oldDetail.resolve(detailFixture("spell:heal", "Old A detail"));
      oldCatalog.resolve(filterEditor());
      oldPage.resolve(searchResultsPage(["spell:late-old"]));
    });
    expect(result.current.reading.detail?.record.title).not.toBe("Old A detail");
    expect(result.current.filterEditor).toBeUndefined();
    expect(
      client
        .getQueryCache()
        .findAll({ queryKey: ["results"] })
        .some((query) => query.queryKey.includes("generation-a")),
    ).toBe(false);
    const editorB = {
      ...filterEditor(),
      artifact_generation: "generation-b",
      groups: [],
    };
    await act(async () => {
      freshPage.resolve(
        searchResultsPage(["spell:new"], { generation: "generation-b" }),
      );
      freshCatalog.resolve(editorB);
    });
    await waitFor(() =>
      expect(result.current.resultPage?.artifact_generation).toBe("generation-b"),
    );
    expect(result.current.resultPage?.page.number).toBe(1);
    expect(result.current.resultPage?.rows[0].record.record_key).toBe("spell:new");
    expect(result.current.filterEditor).toEqual(editorB);
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(4);
    expect(window.location.search).toBe(
      "?search_profile=bge-base&ranking=score&search_content=all&q=dirge",
    );
  });

  it("keeps remembered Kind while editing an authoritative text URL, then clears it on a Kind edit", async () => {
    const preference = { include: ["creature"], exclude: [] };
    localStorage.setItem(KIND_PREFERENCE_KEY, JSON.stringify(preference));
    seedSearchUrl("heal");
    apiMocks.discoverFilterEditor.mockResolvedValue(filterEditor());
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.filterEditor).toBeDefined());
    expect(result.current.search.filter).toBeNull();
    act(() =>
      result.current.setSearch({ ...result.current.search, query: "Fireball" }),
    );
    expect(JSON.parse(localStorage.getItem(KIND_PREFERENCE_KEY)!)).toEqual(preference);
    act(() =>
      result.current.setSearch({
        ...result.current.search,
        filter: { kind: "in", field: "kind", values: ["spell"] },
      }),
    );
    expect(JSON.parse(localStorage.getItem(KIND_PREFERENCE_KEY)!)).toEqual({
      include: ["spell"],
      exclude: [],
    });
    act(() => result.current.setSearch({ ...result.current.search, filter: null }));
    expect(localStorage.getItem(KIND_PREFERENCE_KEY)).toBeNull();
  });

  it.each(["Enter", "button"])(
    "executes %s submission immediately and supersedes pending automatic edits",
    async (activation) => {
      let workspace!: SearchWorkspaceState;
      function Harness() {
        const current = useSearchWorkspace({ searchProfile: "bge-base" });
        useLayoutEffect(() => {
          workspace = current;
        }, [current]);
        return <FilterControls filterState={current} />;
      }
      render(<Harness />, { wrapper: queryClientWrapper() });
      await waitFor(() => expect(apiMocks.discoverFilterEditor).toHaveBeenCalled());
      vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
      try {
        const filter: QueryPredicate = {
          kind: "compare",
          field: "level",
          op: "gte",
          value: 2,
        };
        await act(async () => workspace.setSearch({ ...workspace.search, filter }));
        await act(async () => vi.advanceTimersByTimeAsync(100));
        const input = screen.getByRole("searchbox", { name: "Search records" });
        fireEvent.change(input, { target: { value: "  fire  " } });
        expect(apiMocks.searchPage).not.toHaveBeenCalled();
        await act(async () => {
          if (activation === "Enter")
            fireEvent.keyDown(input, { key: "Enter", keyCode: 13 });
          else
            fireEvent.click(
              input
                .closest(".ant-input-search")!
                .querySelector(".ant-input-search-btn")!,
            );
        });
        expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
        expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
          criteria: { kind: "text_search", query: "fire", filter },
          page: { number: 1 },
        });
        expect(new URLSearchParams(location.search).get("q")).toBe("fire");
        await act(async () => vi.advanceTimersByTimeAsync(1000));
        expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
        // Re-submitting cached unchanged criteria keeps the normal Query policy.
        await act(async () => fireEvent.keyDown(input, { key: "Enter", keyCode: 13 }));
        await act(async () => vi.advanceTimersByTimeAsync(1000));
        expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
      } finally {
        vi.useRealTimers();
      }
    },
  );

  it("submits from a later page immediately while draft typing retains the current results", async () => {
    history.replaceState(null, "", "/search?q=ice&page=2");
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
      searchResultsPage(
        [
          request.criteria.kind === "text_search"
            ? `spell:${request.criteria.query}`
            : "spell:browse",
        ],
        { pageNumber: request.page.number },
      ),
    );
    let workspace!: SearchWorkspaceState;
    function Harness() {
      const current = useSearchWorkspace({ searchProfile: "bge-base" });
      useLayoutEffect(() => {
        workspace = current;
      }, [current]);
      return (
        <>
          <FilterControls filterState={current} />
          <output aria-label="Displayed result">
            {current.resultPage?.rows[0]?.record.record_key}
          </output>
        </>
      );
    }
    render(<Harness />, { wrapper: queryClientWrapper() });
    await waitFor(() =>
      expect(screen.getByLabelText("Displayed result")).toHaveTextContent("spell:ice"),
    );
    expect(workspace.pageNumber).toBe(2);
    apiMocks.searchPage.mockClear();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      const input = screen.getByRole("searchbox", { name: "Search records" });
      fireEvent.change(input, { target: { value: "fire" } });
      await act(async () => vi.advanceTimersByTimeAsync(1000));
      expect(screen.getByLabelText("Displayed result")).toHaveTextContent("spell:ice");
      expect(apiMocks.searchPage).not.toHaveBeenCalled();
      await act(async () => fireEvent.keyDown(input, { key: "Enter", keyCode: 13 }));
      expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
      expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
        criteria: { query: "fire" },
        page: { number: 1 },
      });
      expect(new URLSearchParams(location.search).get("page")).toBeNull();
      await act(async () => vi.advanceTimersByTimeAsync(0));
      expect(screen.getByLabelText("Displayed result")).toHaveTextContent("spell:fire");
      await act(async () => vi.advanceTimersByTimeAsync(1000));
      expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("debounces search-page requests while preserving immediate search state", async () => {
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(apiMocks.discoverFilterEditor).toHaveBeenCalled());
    expect(apiMocks.searchPage).not.toHaveBeenCalled();
    controlSearchTimers();

    act(() => {
      result.current.setSearch({
        ...DEFAULT_SEARCH_STATE,
        query: "f",
        mode: "text_search",
      });
      result.current.setSearch({
        ...DEFAULT_SEARCH_STATE,
        query: "fi",
        mode: "text_search",
      });
    });

    expect(result.current.search.query).toBe("fi");
    expect(result.current.resultsPending).toBe("search");
    expect(result.current.resultPage).toBeUndefined();
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(window.location.pathname).toBe("/search");
    expect(window.location.search).toBe(
      "?search_profile=bge-base&search_content=all&q=fi",
    );
    await act(() => vi.advanceTimersByTimeAsync(150));
    expect(apiMocks.searchPage).not.toHaveBeenCalled();
    expect(result.current.resultsPending).toBe("search");

    await act(() => vi.advanceTimersByTimeAsync(150));
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
    const request = apiMocks.searchPage.mock.calls[0][0] as SearchResultsRequest;
    expect(request.criteria).toMatchObject({
      kind: "text_search",
      query: "fi",
    });
  });

  it("keeps one ranked request for equivalent trimmed text", async () => {
    seedSearchUrl("fire");
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage).toBeDefined());
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);

    controlSearchTimers();
    act(() => result.current.setSearch({ ...result.current.search, query: " fire " }));
    expect(result.current.resultPage).toBeDefined();
    await act(() => vi.advanceTimersByTimeAsync(320));
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
  });

  it("coalesces automatic filter edits with the current persisted rank-based preference and sends them once", async () => {
    apiMocks.searchPage.mockResolvedValue({
      ...searchResultsPage(),
      ranking: "rrf",
    });
    const { result } = renderHook(
      () =>
        useSearchWorkspace({
          searchProfile: "bge-base",
          searchPreferences: { ...DEFAULT_SEARCH_PREFERENCES, ranking: "rrf" },
        }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(apiMocks.discoverFilterEditor).toHaveBeenCalled());
    expect(result.current.search.ranking).toBe("rrf");
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      act(() => {
        result.current.setSearch({
          ...result.current.search,
          filter: { kind: "compare", field: "level", op: "gte", value: 1 },
        });
        result.current.setSearch({
          ...result.current.search,
          filter: { kind: "compare", field: "level", op: "gte", value: 2 },
          query: "fire",
        });
      });
      expect(result.current.search.query).toBe("fire");
      expect(result.current.resultsPending).toBe("search");
      await act(async () => vi.advanceTimersByTimeAsync(299));
      expect(new URLSearchParams(location.search).get("q")).toBe("fire");
      expect(new URLSearchParams(location.search).get("ranking")).toBe("rrf");
      expect(apiMocks.searchPage).not.toHaveBeenCalled();
      await act(async () => vi.advanceTimersByTimeAsync(1));
      expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
      expect(apiMocks.searchPage.mock.lastCall?.[0]).toMatchObject({
        ranking: "rrf",
        criteria: {
          search_content: "all",
          kind: "text_search",
          query: "fire",
          filter: { kind: "compare", field: "level", op: "gte", value: 2 },
        },
      });
      expect(result.current.resultPage?.ranking).toBe("rrf");
    } finally {
      vi.useRealTimers();
    }
  });

  it("can disable search workspace queries for non-search routes", async () => {
    history.replaceState(null, "", "/search/records/spell:heal?q=heal");
    controlSearchTimers();
    const { result } = renderHook(
      () => useSearchWorkspace({ enabled: false, searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    expect(apiMocks.getReadiness).not.toHaveBeenCalled();
    act(() => result.current.refresh());
    await act(() => vi.advanceTimersByTimeAsync(1000));

    expect(apiMocks.searchPage).not.toHaveBeenCalled();
    expect(apiMocks.discoverFilterEditor).not.toHaveBeenCalled();
    expect(apiMocks.discoverFilterValues).not.toHaveBeenCalled();
    expect(apiMocks.getRecordDetail).not.toHaveBeenCalled();
    expect(result.current.resultsPending).toBeUndefined();
  });

  it("keeps preview selection explicit and restores the search URL when cleared", async () => {
    seedSearchUrl();
    apiMocks.searchPage.mockResolvedValue(
      searchResultsPage(["spell:dirge-of-doom", "spell:heal"]),
    );
    apiMocks.getRecordDetail.mockResolvedValue({
      ...detailFixture("spell:heal"),
      artifact_generation: "generation-a",
    });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() =>
      expect(result.current.resultPage?.rows[0]?.record.record_key).toBe(
        "spell:dirge-of-doom",
      ),
    );

    expect(result.current.selectedRecordKey).toBeNull();
    act(() => result.current.selectRecord("spell:heal"));
    expect(result.current.selectedRecordKey).toBe("spell:heal");
    await waitFor(() =>
      expect(window.location.pathname).toBe("/search/records/spell:heal"),
    );
    expect(window.location.search).toBe(
      "?search_profile=bge-base&ranking=score&search_content=all&q=dirge",
    );

    act(() => result.current.selectRecord(null));
    expect(result.current.selectedRecordKey).toBeNull();
    await waitFor(() => expect(window.location.pathname).toBe("/search"));
    expect(window.location.search).toBe(
      "?search_profile=bge-base&ranking=score&search_content=all&q=dirge",
    );
  });

  it("writes shared structured predicates in URL state", async () => {
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(apiMocks.discoverFilterEditor).toHaveBeenCalled());

    act(() =>
      result.current.setSearch({
        ...DEFAULT_SEARCH_STATE,
        filter: {
          kind: "all_of",
          children: [
            {
              kind: "in",
              clause_id: "kind-include_any",
              field: "kind",
              values: ["affliction", "character"],
            },
            {
              kind: "not",
              predicate: {
                kind: "in",
                clause_id: "kind-exclude_any",
                field: "kind",
                values: ["character_creation"],
              },
            },
          ],
        },
      }),
    );

    await waitFor(() => expect(window.location.pathname).toBe("/search"));
    expect(
      decodeSearchStateFromParams(new URLSearchParams(location.search)).filter,
    ).toMatchObject({
      kind: "all_of",
      children: [
        { kind: "in", field: "kind", values: ["affliction", "character"] },
        {
          kind: "not",
          predicate: { kind: "in", field: "kind", values: ["character_creation"] },
        },
      ],
    });
  });

  it("does not query collection states as scalar values", async () => {
    apiMocks.discoverFilterEditor.mockResolvedValue(
      editorFixture([fieldFixture("embedded.equipment", "collection")]),
    );

    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(result.current.filterEditor).toBeDefined());

    expect(apiMocks.discoverFilterValues).not.toHaveBeenCalledWith(
      expect.objectContaining({ field_id: "embedded.equipment" }),
      expect.any(AbortSignal),
    );
  });

  it("refreshes applicability while retaining the editor when filter criteria change", async () => {
    const pending = deferred<FilterEditorView>();
    apiMocks.discoverFilterEditor
      .mockResolvedValueOnce(filterEditor())
      .mockReturnValueOnce(pending.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(result.current.filterEditor).toEqual(filterEditor()));

    act(() =>
      result.current.setSearch({
        ...result.current.search,
        filter: {
          kind: "all_of",
          children: [
            {
              kind: "in",
              clause_id: "kind-include_any",
              field: "kind",
              values: ["creature"],
            },
          ],
        },
      }),
    );

    await waitFor(() => expect(result.current.search.filter).not.toBeNull());
    expect(result.current.filterEditor).toEqual(filterEditor());
    expect(result.current.filterApplicabilityCurrent).toBe(false);
    expect(apiMocks.discoverFilterEditor).toHaveBeenCalledTimes(2);
    expect(apiMocks.discoverFilterEditor).toHaveBeenLastCalledWith(
      {
        include_search_toolbar: true,
        filter: result.current.search.filter,
      },
      expect.any(AbortSignal),
    );
    await act(async () => pending.resolve(filterEditor()));
    await waitFor(() => expect(result.current.filterApplicabilityCurrent).toBe(true));
  });

  it("does not request value discovery for closed catalog choices or hidden controls", async () => {
    apiMocks.discoverFilterEditor.mockResolvedValue(filterEditor());
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(result.current.filterEditor).toBeDefined());
    expect(apiMocks.discoverFilterValues).not.toHaveBeenCalled();
  });

  it("sends complete criteria and the adopted generation on later pages", async () => {
    seedSearchUrl();
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["spell:dirge-of-doom"]))
      .mockResolvedValue(searchResultsPage(["spell:heal"], { pageNumber: 2 }));
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));

    act(() => result.current.setPageNumber(2));

    await waitFor(() =>
      expect(apiMocks.searchPage).toHaveBeenCalledWith(
        {
          include_journal_pages: true,
          ranking: "score",
          search_profile: "bge-base",
          expected_artifact_generation: "generation-a",
          criteria: {
            search_content: "all",
            kind: "text_search",
            query: "dirge",
            filter: null,
            mode: "hybrid",
          },
          page: { number: 2, size: DEFAULT_SEARCH_STATE.pageSize },
        },
        expect.any(AbortSignal),
      ),
    );
    expect(result.current.pageNumber).toBe(2);
  });
  it.each([null, "/system/description/value"])(
    "recovers the cached results and selected document when only the %s reading reports a publication",
    async (field) => {
      const key = "spell:heal";
      const selection = { ...rootNavigation(key), field };
      seedSearchUrl();
      apiMocks.searchPage
        .mockResolvedValueOnce(searchResultsPage([key]))
        .mockResolvedValue(searchResultsPage([key], { generation: "generation-b" }));
      apiMocks.getRecordDetail
        .mockRejectedValueOnce(
          new AtlasApiError(409, "Collection changed", {
            code: "artifact_generation_changed",
            message: "Collection changed",
            recoverable_action: "reload_record",
          }),
        )
        .mockResolvedValue({
          ...detailFixture(key),
          selected: selection,
          artifact_generation: "generation-b",
        });
      const { result } = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        {
          wrapper: queryClientWrapper(),
        },
      );
      await waitFor(() =>
        expect(result.current.resultPage?.artifact_generation).toBe("generation-a"),
      );
      act(() => result.current.selectRecord(key, { navigation: selection }));
      await waitFor(() => expect(result.current.resultsPaused).toBe(true));
      expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        expect.objectContaining({
          record_key: key,
          expected_artifact_generation: "generation-a",
          fields: field ? [field] : [],
        }),
        expect.any(AbortSignal),
      );
      expect(result.current.reading.detail).toBeUndefined();
      await act(async () => result.current.refreshResults());
      await waitFor(() => {
        expect(result.current.resultsPaused).toBe(false);
        expect(result.current.resultPage?.artifact_generation).toBe("generation-b");
        expect(result.current.reading.detail?.artifact_generation).toBe("generation-b");
        expect(result.current.reading.detail?.selected).toEqual(selection);
      });
    },
  );
  it("keeps selected-detail failures pane-local and retries without changing search/results", async () => {
    seedSearchUrl();
    apiMocks.getRecordDetail
      .mockRejectedValueOnce(new Error("Selected record unavailable"))
      .mockResolvedValueOnce({
        ...detailFixture("spell:heal"),
        artifact_generation: "generation-a",
      });
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    act(() => result.current.selectRecord("spell:heal"));
    await waitFor(() =>
      expect(result.current.reading.error?.message).toBe("Selected record unavailable"),
    );
    const search = result.current.search;
    const rows = result.current.resultPage;
    expect(result.current.errorMessage).toBeNull();
    act(() => result.current.reading.retry());
    await waitFor(() =>
      expect(result.current.reading.detail?.record.record_key).toBe("spell:heal"),
    );
    expect(result.current.reading.error).toBeNull();
    expect(apiMocks.getRecordDetail).toHaveBeenCalledTimes(2);
    expect(result.current.search).toEqual(search);
    expect(result.current.resultPage).toEqual(rows);
    expect(apiMocks.searchPage).toHaveBeenCalledTimes(1);
  });

  it("keeps previous rows while marking page transitions as refreshing", async () => {
    seedSearchUrl();
    const nextPage = deferred<SearchResultsPage>();
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["spell:dirge-of-doom"]))
      .mockReturnValue(nextPage.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() =>
      expect(result.current.resultPage?.rows[0]?.record.record_key).toBe(
        "spell:dirge-of-doom",
      ),
    );

    act(() => result.current.setPageNumber(2));

    await waitFor(() => expect(result.current.resultsPending).toBe("page"));
    expect(result.current.resultPage?.rows[0]?.record.record_key).toBe(
      "spell:dirge-of-doom",
    );

    await act(async () => {
      nextPage.resolve(searchResultsPage(["spell:heal"], { pageNumber: 2 }));
      await nextPage.promise;
    });

    await waitFor(() => expect(result.current.resultsPending).toBeUndefined());
    expect(result.current.resultPage?.page.number).toBe(2);
    expect(result.current.resultPage?.rows[0]?.record.record_key).toBe("spell:heal");
  });

  it("keeps a failed superseded request out of the new filter's loading state", async () => {
    seedSearchUrl();
    let rejectPrevious!: (error: Error) => void;
    const previous = new Promise<SearchResultsPage>((_resolve, reject) => {
      rejectPrevious = reject;
    });
    const next = deferred<SearchResultsPage>();
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["spell:old"]))
      .mockReturnValueOnce(previous)
      .mockReturnValueOnce(next.promise);
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(result.current.resultPage?.rows).toHaveLength(1));
    act(() => result.current.refresh());
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));

    act(() =>
      result.current.setSearch({
        ...result.current.search,
        filter: { kind: "compare", field: "level", op: "gte", value: 2 },
      }),
    );
    expect(result.current.resultPage).toBeUndefined();
    expect(result.current.resultsPending).toBe("search");
    await act(async () => {
      rejectPrevious(new Error("Earlier search failed"));
      await previous.catch(() => undefined);
    });
    expect(result.current.errorMessage).toBeNull();
    expect(result.current.resultsPending).toBe("search");

    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(3));
    await act(async () => {
      next.resolve(searchResultsPage(["spell:current"]));
      await next.promise;
    });
    await waitFor(() =>
      expect(result.current.resultPage?.rows[0].record.record_key).toBe(
        "spell:current",
      ),
    );
    expect(result.current.resultsError).toBeNull();
  });

  it.each(["sort", "page-size"] as const)(
    "keeps the displayed later page through a %s change even with old page one cached",
    async (change) => {
      seedSearchUrl();
      const obsolete = deferred<SearchResultsPage>();
      const replacement = deferred<SearchResultsPage>();
      apiMocks.searchPage
        .mockResolvedValueOnce(searchResultsPage(["spell:old-page-one"]))
        .mockResolvedValueOnce(searchResultsPage(["spell:viewed"], { pageNumber: 3 }))
        .mockReturnValueOnce(obsolete.promise)
        .mockReturnValueOnce(replacement.promise);
      const { result } = renderHook(
        () => useSearchWorkspace({ searchProfile: "bge-base" }),
        { wrapper: queryClientWrapper() },
      );
      await waitFor(() => expect(result.current.resultPage?.page.number).toBe(1));
      act(() => result.current.setPageNumber(3));
      await waitFor(() => expect(result.current.resultPage?.page.number).toBe(3));
      act(() => result.current.setPageNumber(4));
      await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(3));

      const next =
        change === "sort"
          ? {
              ...result.current.search,
              sort: {
                kind: "attributes",
                rules: [{ field: "name", direction: "desc" }],
              } satisfies ResultSort,
            }
          : { ...result.current.search, pageSize: 50 };
      act(() => result.current.setSearch(next));
      await act(async () => {
        obsolete.resolve(searchResultsPage(["spell:late"], { pageNumber: 4 }));
        await obsolete.promise;
      });
      expect(result.current.pageNumber).toBe(1);
      expect(result.current.resultPage?.page.number).toBe(3);
      expect(result.current.resultsPending).toBe(change);
      await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(4));
      expect(result.current.resultPage?.rows[0].record.record_key).toBe("spell:viewed");
      const fresh = searchResultsPage(["spell:fresh"]);
      await act(async () => {
        replacement.resolve({
          ...fresh,
          sort: effectiveResultSort(next),
          page: { ...fresh.page, size: next.pageSize },
        });
        await replacement.promise;
      });
      await waitFor(() => expect(result.current.resultPage?.page.number).toBe(1));
      expect(result.current.resultPage?.rows[0].record.record_key).toBe("spell:fresh");
      expect(result.current.resultsPending).toBeUndefined();
    },
  );

  it("resets page execution when search changes from a later page", async () => {
    seedSearchUrl();
    apiMocks.searchPage
      .mockResolvedValueOnce(searchResultsPage(["spell:dirge-of-doom"]))
      .mockResolvedValue(searchResultsPage(["spell:heal"], { pageNumber: 2 }));
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));
    act(() => result.current.setPageNumber(2));
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));

    act(() =>
      result.current.setSearch({
        ...DEFAULT_SEARCH_STATE,
        query: "heal",
        mode: "text_search",
      }),
    );

    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(3));
    expect(result.current.pageNumber).toBe(1);
    const request = apiMocks.searchPage.mock.calls[2][0] as SearchResultsRequest;
    expect(request.page).toEqual({
      number: 1,
      size: DEFAULT_SEARCH_STATE.pageSize,
    });
    expect(request.criteria).toMatchObject({
      kind: "text_search",
      query: "heal",
    });
  });

  it("restores URL search and selected record without waiting for typing debounce", async () => {
    seedSearchUrl();
    apiMocks.getRecordDetail.mockResolvedValue({
      ...detailFixture("spell:acid-arrow"),
      artifact_generation: "generation-a",
    });
    const restoredSearch = {
      ...DEFAULT_SEARCH_STATE,
      query: "acid",
      mode: "text_search" as const,
    };
    const { result } = renderHook(
      () => useSearchWorkspace({ searchProfile: "bge-base" }),
      {
        wrapper: queryClientWrapper(),
      },
    );

    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(1));

    history.pushState(
      null,
      "",
      `/search/records/spell%3Aacid-arrow${searchStateQueryString(restoredSearch)}`,
    );
    act(() => window.dispatchEvent(new PopStateEvent("popstate")));

    expect(result.current.search.query).toBe("acid");
    expect(result.current.selectedRecordKey).toBe("spell:acid-arrow");
    await waitFor(() => expect(apiMocks.searchPage).toHaveBeenCalledTimes(2));
    const request = apiMocks.searchPage.mock.calls[1][0] as SearchResultsRequest;
    expect(request.page).toEqual({
      number: 1,
      size: DEFAULT_SEARCH_STATE.pageSize,
    });
    expect(request.criteria).toMatchObject({
      kind: "text_search",
      query: "acid",
    });
  });
  it("retains the producing filter during paging and clears its evidence on changed criteria", async () => {
    apiMocks.discoverFilterEditor.mockResolvedValue(editorFixture());
    const leaf = linkLeaf(
      {
        direction: "incoming",
        include_contents: true,
        selection: rootNavigation("items:armor"),
      },
      "link",
    );
    const original: QueryPredicate = {
      kind: "any_of",
      children: [leaf, { kind: "boolean_constant", value: false }],
    };
    history.replaceState(
      null,
      "",
      "/search" + searchStateQueryString({ ...DEFAULT_SEARCH_STATE, filter: original }),
    );
    const page = searchResultsPage(["actors:goblin"]);
    page.sort = { kind: "attributes", rules: [{ field: "name", direction: "asc" }] };
    page.mode = { kind: "list_records" };
    apiMocks.searchPage
      .mockImplementationOnce(async (request: SearchResultsRequest) => {
        const filter = request.criteria.filter!;
        const clause = filter.kind === "any_of" ? filter.children[0] : null;
        if (clause?.kind !== "relationship") throw new Error("Missing expected link");
        page.relationship_clauses = [
          {
            clause_id: clause.clause_id!,
            relationship: clause.relationship,

            title: "Leather Armor",
            record: summaryFixture("items:armor", "Leather Armor"),
          },
        ];
        page.rows[0].relationship_evidence = [
          {
            clause_id: clause.clause_id!,
            occurrences: [],
            page: {
              number: 1,
              size: 1,
              count: 0,
              total: 2,
              has_more: true,
              next_page: 2,
            },
          },
        ];
        return page;
      })
      .mockImplementation(() => new Promise(() => {}));
    apiMocks.getRelationshipOccurrences.mockImplementation(() => new Promise(() => {}));
    let live!: ReturnType<typeof useSearchWorkspace>;
    function Harness() {
      const current = useSearchWorkspace({ searchProfile: "bge-base" });
      useLayoutEffect(() => {
        live = current;
      }, [current]);
      const p = current.resultPage;
      return p && current.resultFilter ? (
        <RelationshipEvidence
          evidence={p.rows[0].relationship_evidence[0]}
          summary={p.relationship_clauses[0]}
          filter={current.resultFilter}
          generation={p.artifact_generation}
          resultKey="actors:goblin"
        />
      ) : null;
    }
    render(<Harness />, { wrapper: queryClientWrapper() });
    await screen.findByRole("button", { name: "Next links page" });
    const producing = live.resultFilter;
    act(() => live.setPageNumber(2));
    expect(live.resultsPending).toBe("page");
    expect(live.resultFilter).toEqual(producing);
    fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
    await waitFor(() =>
      expect(apiMocks.getRelationshipOccurrences).toHaveBeenCalledWith(
        expect.objectContaining({
          filter: producing,
          clause_id: page.relationship_clauses[0].clause_id,
          expected_artifact_generation: "generation-a",
          page: { number: 2, size: 1 },
        }),
        expect.any(AbortSignal),
      ),
    );
    act(() =>
      live.setSearch({ ...live.search, filter: { kind: "not", predicate: leaf } }),
    );
    expect(live.resultPage).toBeUndefined();
    expect(live.resultFilter).toBeNull();
    expect(screen.queryByRole("button", { name: "Next links page" })).toBeNull();
    await waitFor(() =>
      expect(apiMocks.searchPage.mock.lastCall?.[0].criteria.filter.kind).toBe("not"),
    );
    expect(live.resultPage).toBeUndefined();
  });
});

function SearchRecoveryWorkspace() {
  const workspace = useSearchWorkspace({
    searchProfile: "bge-base",
    referenceReady: true,
    initialReferenceGeneration: "generation-a",
  });
  return (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <App>
        <SearchProfileProvider>
          <SearchView workspace={workspace} />
        </SearchProfileProvider>
      </App>
    </ConfigProvider>
  );
}

function queryClientWrapper(
  queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
      },
    },
  }),
) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <RouterTestContext>{children}</RouterTestContext>
      </QueryClientProvider>
    );
  };
}

function seedSearchUrl(query = "dirge") {
  history.replaceState(null, "", `/search?q=${encodeURIComponent(query)}`);
}

function searchResultsPage(
  recordKeys: string[] = [],
  options: {
    pageNumber?: number;
    generation?: string;
    profile?: string;
    similarity?: SimilarityOptions;
  } = {},
): SearchResultsPage {
  return {
    search_content: "all",
    ...(options.similarity
      ? { similarity: similarityConfigurationFixture(options.similarity) }
      : {}),
    result_detail: "records" as const,
    relationship_clauses: [],
    sort: { kind: "relevance" } as const,
    ranking: "score" as const,
    search_profile: options.profile ?? "bge-base",
    artifact_generation: options.generation ?? "generation-a",
    mode: { kind: "text_search", query: "", mode: "hybrid" },
    page: {
      number: options.pageNumber || 1,
      size: 25,
      count: recordKeys.length,
      total:
        (options.pageNumber ?? 1) > 1
          ? ((options.pageNumber ?? 1) - 1) * 25 + Math.max(1, recordKeys.length)
          : recordKeys.length,
      has_more: false,
      next_page: null,
    },
    rows: recordKeys.map((key) => ({
      record: summaryFixture(key),
      relationship_evidence: [],
      matches: [],
    })),
    coverage: null,
  };
}

function spellTableEditor(): FilterEditorView {
  return {
    ...editorFixture(),
    search_toolbar: {
      fields: [],
      retained_fields: [],
      has_refinements: false,
      table_kind: "spells",
    },
  };
}

function spellTablePage(keys: string[]): SearchTablePage {
  return {
    artifact_generation: "generation-a",
    table_kind: "spells",
    rows: keys.map((record_key) => ({
      record_key,
      facts: { kind: "spells", traditions: [] },
    })),
  };
}

function filterEditor(): FilterEditorView {
  const editor = editorFixture([
    fieldFixture("kind", "string", "Kind"),
    fieldFixture("common.traits", "set", "Traits"),
    fieldFixture("source.pack"),
    fieldFixture("level", "number"),
    fieldFixture("spell.basic_save"),
  ]);
  return editor;
}

function delay(milliseconds: number) {
  return new Promise((resolve) => window.setTimeout(resolve, milliseconds));
}

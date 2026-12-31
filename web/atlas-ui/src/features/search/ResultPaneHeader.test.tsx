import { RouterTestContext } from "../../test/router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState, type ReactElement, type ReactNode } from "react";
import {
  act,
  fireEvent,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ReferenceHelpProvider } from "../../shared/records/ReferenceHelp";
import { detailFixture, summaryFixture } from "../../test/fixtures";
import type { SearchResultsPage, SearchTableRow } from "../../generated/atlas";
import { DEFAULT_SEARCH_STATE } from "../../shared/filters/searchState";
import { ResultPaneHeader } from "./ResultPaneHeader";
import type { SearchWorkspaceState } from "./useSearchWorkspace";
import { SearchView } from "./SearchView";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import { getRecordDetail } from "../../api/atlasApi";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getRecordDetail: vi.fn(),
}));

function render(ui: ReactElement) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return rtlRender(ui, {
    wrapper: ({ children }: { children: ReactNode }) => (
      <RouterTestContext>
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      </RouterTestContext>
    ),
  });
}

describe("search pane composition", () => {
  it("previews a Table title in the shared drawer without selecting a List record", async () => {
    const record = summaryFixture("spell:heal", "Heal");
    const projection: SearchTableRow = {
      record_key: record.record_key,
      facts: { kind: "spells", traditions: [] },
    };
    const state = workspace({
      resultPage: {
        ...searchResultsPage(),
        rows: [{ record, matches: [], relationship_evidence: [] }],
      },
      resultTable: {
        showTable: true,
        tableLayout: true,
        active: true,
        setShowTable: vi.fn(),
        rows: new Map([[record.record_key, projection]]),
        retry: vi.fn(),
        loading: false,
        error: null,
      },
    });
    vi.mocked(getRecordDetail).mockResolvedValue({
      ...detailFixture("spell:heal", "Heal"),
      artifact_generation: "generation-a",
    });
    render(
      <SearchProfileProvider>
        <SearchView workspace={state} />
      </SearchProfileProvider>,
    );
    const table = screen.getByRole("table", { name: "Search results" });
    const opener = within(table).getByRole("link", { name: "Heal" });
    opener.focus();
    fireEvent.keyDown(opener, { key: "Enter" });
    const drawer = await screen.findByRole("dialog");
    expect(within(drawer).getByRole("heading", { name: "Heal" })).toBeVisible();
    expect(
      screen.queryByRole("region", { name: "Record preview" }),
    ).not.toBeInTheDocument();
    expect(state.selectRecord).not.toHaveBeenCalled();
    expect(opener).toHaveAttribute("href", "/records/spell:heal");
    fireEvent.click(
      within(drawer).getByRole("button", {
        name: "Close reference preview",
      }),
    );
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("keeps keyboard focus on the view toggle when the results shell changes", () => {
    const state = workspace();
    function PresentationSwitch() {
      const [table, setTable] = useState(false);
      return (
        <SearchProfileProvider>
          <SearchView
            workspace={{
              ...state,
              resultTable: {
                showTable: table,
                tableLayout: table,
                active: true,
                setShowTable: setTable,
                retry: vi.fn(),
                loading: false,
                error: null,
              },
            }}
          />
        </SearchProfileProvider>
      );
    }
    render(<PresentationSwitch />);
    const tableOption = screen.getByRole("radio", { name: "Table" });
    tableOption.focus();
    fireEvent.click(tableOption);
    const mountedTableOption = screen.getByRole("radio", { name: "Table" });
    expect(mountedTableOption).toBeChecked();
    expect(mountedTableOption).toHaveFocus();

    fireEvent.click(screen.getByRole("radio", { name: "List" }));
    expect(screen.getByRole("radio", { name: "List" })).toHaveFocus();
  });

  it("does not request or render an automatic remaster panel for ordinary completed text search", ({
    onTestFinished,
  }) => {
    const requests = vi.spyOn(globalThis, "fetch");
    onTestFinished(() => requests.mockRestore());
    const resultPage = {
      ...searchResultsPage(),
      mode: {
        kind: "text_search" as const,
        query: "Attack of Opportunity",
        mode: "hybrid" as const,
      },
    };
    render(
      <SearchProfileProvider>
        <ReferenceHelpProvider onReference={vi.fn()} onHelp={vi.fn()}>
          <SearchView
            workspace={workspace({
              search: { ...DEFAULT_SEARCH_STATE, query: "Attack of Opportunity" },
              resultPage,
            })}
          />
        </ReferenceHelpProvider>
      </SearchProfileProvider>,
    );
    expect(requests).not.toHaveBeenCalled();
    expect(
      screen.queryByRole("region", {
        name: "Source statements about this term or entry",
      }),
    ).toBeNull();
    expect(screen.getByRole("searchbox", { name: "Search records" })).toHaveValue(
      "Attack of Opportunity",
    );
  });

  it("keeps Search settings beside the search input and the model choice in its dialog", () => {
    render(
      <SearchProfileProvider>
        <SearchView workspace={workspace()} />
      </SearchProfileProvider>,
    );
    const input = screen.getByRole("searchbox", { name: "Search records" });
    const row = input.closest(".filter-controls__search-row");
    const settings = screen.getByRole("button", { name: "Search settings" });
    expect(row).toContainElement(settings);
    expect(screen.queryByRole("combobox", { name: "Search model" })).toBeNull();
    fireEvent.click(settings);
    const dialog = within(screen.getByRole("dialog", { name: "Search settings" }));
    expect(dialog.queryByRole("combobox", { name: "Search model" })).toBeNull();
    fireEvent.click(dialog.getByRole("button", { name: /Advanced settings/ }));
    expect(dialog.getByRole("combobox", { name: "Search model" })).toBeEnabled();
    expect(dialog.getByText("BGE Base")).toBeInTheDocument();
    fireEvent.click(dialog.getByRole("button", { name: "Cancel" }));
  });

  it("distinguishes idle drafts, pending search, completed empty and local error without a zero pager", async () => {
    const state = workspace({ resultPage: undefined });
    const content = (next: SearchWorkspaceState) => (
      <SearchProfileProvider>
        <SearchView workspace={next} />
      </SearchProfileProvider>
    );
    const { rerender } = render(content(state));
    expect(screen.getByText("Search or choose filters.")).toBeVisible();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search records" }), {
      target: { value: "unsubmitted" },
    });
    expect(screen.getByText("Search or choose filters.")).toBeVisible();
    expect(state.setSearch).not.toHaveBeenCalled();
    expect(screen.queryByRole("textbox", { name: "Current page" })).toBeNull();

    const searching = {
      ...state,
      search: { ...state.search, query: "heal" },
      resultsPending: "search" as const,
    };
    rerender(content(searching));
    expect(await screen.findByRole("status", { name: "Searching…" })).toBeVisible();
    expect(screen.queryByText("No matching records.")).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Current page" })).toBeNull();

    const empty = {
      ...searchResultsPage(),
      page: {
        ...searchResultsPage().page,
        number: 1,
        total: 0,
        count: 0,
        has_more: false,
        next_page: null,
      },
    };
    rerender(content({ ...searching, resultsPending: undefined, resultPage: empty }));
    expect(
      within(screen.getByRole("region", { name: "Search results" })).getByText(
        "No matching records.",
      ),
    ).toBeVisible();
    rerender(content({ ...searching, resultsPending: "refresh", resultPage: empty }));
    expect(
      within(screen.getByRole("region", { name: "Search results" })).getByText(
        "No matching records.",
      ),
    ).toBeVisible();
    expect(screen.queryByRole("status", { name: "Searching…" })).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Records per page" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Next page" })).toBeNull();

    rerender(
      content({
        ...searching,
        resultsPending: "search" as const,
        errorMessage: "Search connection lost",
      }),
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Search connection lost");
    expect(screen.queryByText("No matching records.")).toBeNull();
    expect(screen.queryByRole("status", { name: "Searching…" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(state.refresh).toHaveBeenCalledOnce();
  });

  it.each([
    ["Similar", { ...DEFAULT_SEARCH_STATE, similarSeed: "items:seed" }],
    [
      "filter-only",
      {
        ...DEFAULT_SEARCH_STATE,
        filter: { kind: "boolean_constant" as const, value: false },
      },
    ],
  ])("treats committed %s criteria as a search", async (_, search) => {
    render(
      <SearchProfileProvider>
        <SearchView
          workspace={workspace({
            search,
            resultPage: undefined,
            resultsPending: "search" as const,
          })}
        />
      </SearchProfileProvider>,
    );
    expect(await screen.findByRole("status", { name: "Searching…" })).toBeVisible();
    expect(screen.queryByText("Search or choose filters.")).toBeNull();
  });

  it("keeps an invalid committed criterion distinct from idle guidance", () => {
    render(
      <SearchProfileProvider>
        <SearchView
          workspace={workspace({
            resultFilter: null,
            resultPage: undefined,
            search: { ...DEFAULT_SEARCH_STATE, filterError: "Invalid filter link" },
          })}
        />
      </SearchProfileProvider>,
    );
    expect(screen.queryByText("Search or choose filters.")).toBeNull();
    expect(screen.queryByText("No matching records.")).toBeNull();
    expect(screen.getByText("Invalid filter link")).toBeVisible();
  });
  it("keeps the Similar criterion and filters in one body, and clears only the criterion", () => {
    const setSearch = vi.fn();
    const state = workspace({
      setSearch,
      search: {
        ...DEFAULT_SEARCH_STATE,
        similarSeed: "items:seed",
        filter: { kind: "all_of", clause_id: "root", children: [] },
      },
      resultPage: {
        ...searchResultsPage(),
        mode: { kind: "similar_records", seed: summaryFixture("items:seed", "Seed") },
      },
    });
    const { container, rerender } = render(<SearchView workspace={state} />);
    const criterion = screen.getByText("Similar to");
    const body = criterion.closest(".filter-toolbar");
    expect(body).toBeVisible();
    expect(body).toContainElement(screen.getByRole("link", { name: "Seed" }));
    expect(screen.getByRole("link", { name: "Seed" })).toHaveAttribute(
      "href",
      "/records/items:seed",
    );
    expect(screen.getByRole("button", { name: "Search settings" })).toBeVisible();
    expect(screen.getByText("Top matches")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear similar criterion" }));
    expect(setSearch).toHaveBeenCalledWith({
      ...state.search,
      similarSeed: null,
      mode: "browse",
    });

    rerender(<SearchView workspace={workspace()} />);
    expect(screen.queryByText("Similar to")).toBeNull();
    expect(screen.getByText("14,736 records")).toBeVisible();
    expect(container.querySelector(".filter-toolbar")).toBeVisible();
  });
});

describe("ResultPaneHeader", () => {
  it("distinguishes bounded search matches from exhaustive record totals", () => {
    const page = searchResultsPage();
    const { rerender } = render(
      <ResultPaneHeader
        workspace={workspace({
          resultPage: {
            ...page,
            coverage: {
              exhaustive: false,
              semantic_unit_window: 1024,
              candidate_roots: 664,
              count_basis: "bounded candidates",
            },
            page: { ...page.page, total: 664 },
          },
        })}
      />,
    );
    expect(screen.getByText("Top 664 matches")).toBeVisible();
    expect(screen.queryByText(/candidate records|1024 units/)).toBeNull();
    rerender(<ResultPaneHeader workspace={workspace()} />);
    expect(screen.getByText("14,736 records")).toBeVisible();
  });
  it.each([
    ["absent", undefined],
    [
      "empty",
      {
        ...searchResultsPage(),
        page: {
          ...searchResultsPage().page,
          number: 1,
          total: 0,
          count: 0,
          has_more: false,
          next_page: null,
        },
      },
    ],
  ])("hides pagination for an %s result page", (_, resultPage) => {
    render(<ResultPaneHeader workspace={workspace({ resultPage })} />);
    expect(screen.queryByRole("textbox", { name: "Current page" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Next page" })).toBeNull();
  });
  it("labels bounded similarity as Top matches without an exhaustive record total", () => {
    render(
      <ResultPaneHeader
        workspace={workspace({
          resultPage: {
            ...searchResultsPage(),
            mode: { kind: "similar_records", seed: summaryFixture("items:seed") },
            coverage: {
              exhaustive: false,
              semantic_unit_window: 4096,
              candidate_roots: 10,
              count_basis: "bounded candidates",
            },
          },
        })}
      />,
    );
    expect(screen.getByText("Top matches")).toBeVisible();
    expect(screen.queryByText(/candidate records|Bounded semantic/)).toBeNull();
    expect(screen.getByRole("button", { name: "Next page" })).toBeEnabled();
  });

  it("keeps page navigation together while sort and page-size controls can wrap separately", () => {
    render(<ResultPaneHeader workspace={workspace()} />);
    const navigation = screen.getByRole("group", { name: "Result pages" });
    expect(
      within(navigation).getByRole("button", { name: "Previous page" }),
    ).toBeInTheDocument();
    expect(
      within(navigation).getByRole("textbox", { name: "Current page" }),
    ).toBeInTheDocument();
    expect(
      within(navigation).getByRole("button", { name: "Next page" }),
    ).toBeInTheDocument();
    expect(within(navigation).queryByRole("combobox")).toBeNull();
  });

  it("lets users jump directly to a page", () => {
    const setPageNumber = vi.fn();
    render(<ResultPaneHeader workspace={workspace({ setPageNumber })} />);

    const input = screen.getByRole("textbox", { name: "Current page" });
    fireEvent.change(input, { target: { value: "42" } });
    fireEvent.blur(input);

    expect(setPageNumber).toHaveBeenCalledWith(42);
  });

  it("cancels a page edit on Escape before blur can commit it", () => {
    const setPageNumber = vi.fn();
    render(<ResultPaneHeader workspace={workspace({ setPageNumber })} />);
    const input = screen.getByRole("textbox", { name: "Current page" });
    const original = (input as HTMLInputElement).value;

    act(() => input.focus());
    fireEvent.change(input, { target: { value: "42" } });
    fireEvent.keyDown(input, { key: "Escape" });
    expect(input).toHaveValue(original);
    expect(input).not.toHaveFocus();
    expect(setPageNumber).not.toHaveBeenCalled();

    act(() => input.focus());
    fireEvent.change(input, { target: { value: "42" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(setPageNumber).toHaveBeenCalledExactlyOnceWith(42);
  });

  it("keeps the displayed page and pager focus until the requested page arrives", () => {
    const original = searchResultsPage();
    const setPageNumber = vi.fn();
    const { rerender } = render(
      <ResultPaneHeader
        workspace={workspace({ resultPage: original, setPageNumber })}
      />,
    );
    const input = screen.getByRole("textbox", { name: "Current page" });
    act(() => input.focus());
    fireEvent.change(input, { target: { value: "42" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(setPageNumber).toHaveBeenCalledExactlyOnceWith(42);
    rerender(
      <ResultPaneHeader
        pendingLabel="Loading page 42…"
        workspace={workspace({
          resultPage: original,
          pageNumber: 42,
          resultsPending: "page",
          setPageNumber,
        })}
      />,
    );
    expect(input).toHaveFocus();
    expect(input).toHaveValue(String(original.page.number));
    expect(input).toHaveAttribute("readonly");
    expect(screen.getByText("Loading page 42…")).toBeVisible();
    const next = screen.getByRole("button", { name: "Next page" });
    expect(next).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(next);
    expect(setPageNumber).toHaveBeenCalledTimes(1);

    rerender(
      <ResultPaneHeader
        workspace={workspace({
          resultPage: { ...original, page: { ...original.page, number: 42 } },
          pageNumber: 42,
          setPageNumber,
        })}
      />,
    );
    expect(input).toHaveFocus();
    expect(input).toHaveValue("42");
  });

  it.each(["resultsPaused", "resultsRecovering"] as const)(
    "disables pagination while %s without changing the criterion",
    (state) => {
      const setPageNumber = vi.fn();
      render(
        <ResultPaneHeader workspace={workspace({ [state]: true, setPageNumber })} />,
      );
      expect(screen.getByRole("button", { name: "Previous page" })).toBeDisabled();
      expect(screen.getByRole("button", { name: "Next page" })).toBeDisabled();
      expect(screen.getByRole("textbox", { name: "Current page" })).toBeDisabled();
      expect(screen.getByRole("combobox", { name: "Records per page" })).toBeDisabled();
      fireEvent.click(screen.getByRole("button", { name: "Next page" }));
      expect(setPageNumber).not.toHaveBeenCalled();
    },
  );

  it("clamps page jumps to the known page count", () => {
    const setPageNumber = vi.fn();
    render(<ResultPaneHeader workspace={workspace({ setPageNumber })} />);

    const input = screen.getByRole("textbox", { name: "Current page" });
    fireEvent.change(input, { target: { value: "999" } });
    fireEvent.blur(input);

    expect(setPageNumber).toHaveBeenCalledWith(590);
    expect(input).toHaveValue(String(searchResultsPage().page.number));
  });
});

function workspace(
  overrides: Partial<SearchWorkspaceState> = {},
): SearchWorkspaceState {
  return {
    resultFilter: null,
    search: DEFAULT_SEARCH_STATE,
    setSearch: vi.fn(),
    recoverFilterUrl: vi.fn(),
    selectedRecordKey: null,
    selectRecord: vi.fn(),
    pageNumber: 13,
    setPageNumber: vi.fn(),
    resultPage: searchResultsPage(),
    reading: {
      changeRank: vi.fn(),
      parentQueryOptions: vi.fn(),
      request: null,
      inspectJournalPage: vi.fn(async () => {}),
      inspect: vi.fn(),
      select: vi.fn(),
      canGoBack: false,
      restoringHistory: false,
      back: vi.fn(),
      detail: undefined,
      parentDetail: undefined,
      landing: undefined,
      error: null,
      loading: false,
      retry: vi.fn(),
    },
    positions: {
      readList: () => 0,
      saveList: vi.fn(),
      readReader: () => 0,
      saveReader: vi.fn(),
      readReaderFocus: vi.fn(),
      saveReaderFocus: vi.fn(),
    },
    filterEditor: undefined,
    filterApplicabilityCurrent: false,
    filterDiscoveryContext: {
      kind: "filtered",
      filter: null,
      text: null,
    },
    vocabularyScope: { kind: "artifact" },
    filterDiscoveryError: null,
    resultsPending: undefined,
    filterDiscoveryLoading: false,
    errorMessage: null,
    refresh: vi.fn(),
    refreshResults: vi.fn(),
    ...overrides,
  };
}

function searchResultsPage(): SearchResultsPage {
  return {
    search_content: "all",
    result_detail: "records" as const,
    relationship_clauses: [],
    sort: { kind: "relevance" } as const,
    ranking: "score" as const,
    search_profile: "bge-base",
    artifact_generation: "generation-a",
    mode: { kind: "text_search", query: "", mode: "hybrid" },
    page: {
      number: 13,
      size: 25,
      count: 25,
      total: 14_736,
      has_more: true,
      next_page: 14,
    },
    rows: [],
    coverage: null,
  };
}

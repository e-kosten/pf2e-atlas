import { deferred } from "../../test/deferred";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { searchTable } from "../../api/atlasApi";
import type {
  SearchResultsPage,
  SearchTableKind,
  SearchTablePage,
} from "../../generated/atlas";
import { summaryFixture } from "../../test/fixtures";
import { useSearchResultTable } from "./useSearchResultTable";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  searchTable: vi.fn(),
}));

const getTable = vi.mocked(searchTable);

function acceptedPage(
  recordKey: string,
  generation = "generation-a",
): SearchResultsPage {
  return {
    result_detail: "records",
    relationship_clauses: [],
    search_content: "all",
    search_profile: "bge-base",
    artifact_generation: generation,
    mode: { kind: "list_records" },
    ranking: "score",
    sort: { kind: "relevance" },
    page: { number: 1, size: 25, total: 1, count: 1, has_more: false, next_page: null },
    rows: [
      { record: summaryFixture(recordKey), matches: [], relationship_evidence: [] },
    ],
    coverage: null,
  };
}

function tablePage(recordKey: string, generation = "generation-a"): SearchTablePage {
  return {
    artifact_generation: generation,
    table_kind: "spells",
    rows: [{ record_key: recordKey, facts: { kind: "spells", traditions: [] } }],
  };
}

function wrapper() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return function TableTestProvider({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
}

beforeEach(() => getTable.mockReset());

it("cancels a hidden page's request and rejects its eventual result", async () => {
  const pendingPage = deferred<SearchTablePage>();
  getTable
    .mockReturnValueOnce(pendingPage.promise)
    .mockResolvedValueOnce(tablePage("spell:new", "generation-b"));
  const { result, rerender } = renderHook(
    ({
      offeredKind,
      page,
      epoch,
    }: {
      offeredKind: SearchTableKind | null;
      page: SearchResultsPage;
      epoch: number;
    }) =>
      useSearchResultTable({
        offeredKind,
        confirmedKind: offeredKind ?? undefined,
        page,
        epoch,
      }),
    {
      wrapper: wrapper(),
      initialProps: {
        offeredKind: "spells",
        page: acceptedPage("spell:old"),
        epoch: 0,
      },
    },
  );
  expect(result.current?.showTable).toBe(false);
  act(() => result.current?.setShowTable(true));
  await waitFor(() => expect(getTable).toHaveBeenCalledTimes(1));
  const pending = getTable.mock.calls[0][1]!;
  rerender({ offeredKind: null, page: acceptedPage("spell:old"), epoch: 0 });
  await waitFor(() => expect(pending.aborted).toBe(true));
  expect(result.current).toBeUndefined();
  rerender({
    offeredKind: "spells",
    page: acceptedPage("spell:new", "generation-b"),
    epoch: 1,
  });
  await waitFor(() => expect(result.current?.rows?.has("spell:new")).toBe(true));
  await act(async () => pendingPage.resolve(tablePage("spell:old")));
  expect(result.current?.rows?.has("spell:old")).toBe(false);
  expect(getTable).toHaveBeenCalledTimes(2);
});

it("retains List fallback on an unexpected record key and allows a projection-only retry", async () => {
  getTable
    .mockResolvedValueOnce(tablePage("spell:wrong"))
    .mockResolvedValueOnce(tablePage("spell:heal"));
  const { result } = renderHook(
    () =>
      useSearchResultTable({
        offeredKind: "spells",
        confirmedKind: "spells",
        page: acceptedPage("spell:heal"),
        epoch: 0,
      }),
    { wrapper: wrapper() },
  );
  act(() => result.current?.setShowTable(true));
  await waitFor(() => expect(result.current?.error).toBeInstanceOf(Error));
  expect(result.current?.rows).toBeUndefined();
  expect(result.current?.tableLayout).toBe(false);
  act(() => result.current?.retry());
  await waitFor(() => expect(result.current?.rows?.has("spell:heal")).toBe(true));
  expect(result.current?.tableLayout).toBe(true);
  expect(result.current?.error).toBeNull();
  expect(getTable).toHaveBeenCalledTimes(2);
});

it("waits for initial table facts but keeps a committed table through compatible recovery", async () => {
  const pendingPage = deferred<SearchTablePage>();
  getTable
    .mockReturnValueOnce(pendingPage.promise)
    .mockResolvedValueOnce(tablePage("spell:second", "generation-b"));
  const initialProps: Parameters<typeof useSearchResultTable>[0] = {
    offeredKind: "spells",
    confirmedKind: "spells",
    page: acceptedPage("spell:first"),
    epoch: 0,
  };
  const { result, rerender } = renderHook((props) => useSearchResultTable(props), {
    wrapper: wrapper(),
    initialProps,
  });
  act(() => result.current?.setShowTable(true));
  await waitFor(() => expect(getTable).toHaveBeenCalledTimes(1));
  expect(result.current?.showTable).toBe(true);
  expect(result.current?.tableLayout).toBe(false);
  await act(async () => pendingPage.resolve(tablePage("spell:first")));
  await waitFor(() => expect(result.current?.tableLayout).toBe(true));

  rerender({ offeredKind: null, confirmedKind: undefined, page: undefined, epoch: 1 });
  expect(result.current?.tableLayout).toBe(true);
  expect(result.current?.rows).toBeUndefined();
  rerender({
    offeredKind: "spells",
    confirmedKind: "spells",
    page: acceptedPage("spell:second", "generation-b"),
    epoch: 1,
  });
  await waitFor(() => expect(result.current?.rows?.has("spell:second")).toBe(true));
  expect(result.current?.tableLayout).toBe(true);

  rerender({ offeredKind: null, confirmedKind: null, page: undefined, epoch: 1 });
  expect(result.current).toBeUndefined();
});

it("shows a full-width table host for a settled eligible empty page", () => {
  const page = acceptedPage("spell:fireball");
  const empty = { ...page, rows: [], page: { ...page.page, total: 0, count: 0 } };
  const { result } = renderHook(
    () =>
      useSearchResultTable({
        offeredKind: "spells",
        confirmedKind: "spells",
        page: empty,
        epoch: 0,
      }),
    { wrapper: wrapper() },
  );
  act(() => result.current?.setShowTable(true));
  expect(result.current?.tableLayout).toBe(true);
  expect(getTable).not.toHaveBeenCalled();
});

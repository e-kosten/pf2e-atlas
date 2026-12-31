import { deferred } from "../../test/deferred";
import { createMemoryHistory } from "@tanstack/react-router";
import { createAtlasRouter } from "../../app/router";
import { RecordEditionNotice } from "./RecordEditionNotice";
import { remasterInformationFixture } from "../../test/remasterFixtures";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { RouterTestContext } from "../../test/router";
import { RecordReadingWorkspace } from "./RecordReadingWorkspace";
import type { SearchResultsRequest, SearchResultRow } from "../../generated/atlas";
import type { ResultSort } from "../../generated/atlas";
import { linkLeaf } from "../filters/linkPredicates";
import { decodeFilterUrl } from "../filters/filterUrl";
import { SimilarityFailure } from "../search/SimilarityFailure";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import type { RecordNavigationView, SearchResultsPage } from "../../generated/atlas";
import { detailFixture, summaryFixture } from "../../test/fixtures";
import { AtlasConnectionError } from "../../api/availability";
import { similarityPartsFixture } from "../../test/similarityFixtures";
import { DEFAULT_SEARCH_PREFERENCES } from "../search/searchPreferences";
import type {
  SimilarityPartsRequest,
  SimilarityPartsView,
} from "../../generated/atlas";
import { AtlasApiError } from "../../api/atlasApi";
import { useRecordDetail } from "./useRecordDetail";
import { RelatedRecords } from "./RelatedRecords";
import {
  DEFAULT_SEARCH_STATE,
  decodeSearchStateFromParams,
  effectiveResultSort,
  searchStateQueryString,
} from "../filters/searchState";

const api = vi.hoisted(() => ({
  getSimilarityParts: vi.fn(),
  getRelatedRecords: vi.fn(),
  searchPage: vi.fn(),
  getRecordDetail: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));

function navigation(key: string): RecordNavigationView {
  return {
    record_key: key,
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
}
function referringNavigation(): RecordNavigationView {
  return {
    ...navigation("actors:referrer"),
    embedded_path: [{ collection: "items", identity: { SnapshotLocal: { index: 0 } } }],
    field: "/system/description/value",
    source_fingerprint: "snapshot-current",
  };
}
function renderRelated(
  detail = detailFixture("actors:seed", "Viewed creature"),
  providedClient?: QueryClient,
  providedRouter?: ReturnType<typeof createAtlasRouter>,
  onReload?: () => void,
) {
  const onReference = vi.fn();
  const queryClient =
    providedClient ??
    new QueryClient({
      defaultOptions: { queries: { retry: false, gcTime: 0 } },
    });
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider client={queryClient}>
        <SearchProfileProvider>
          <RouterTestContext router={providedRouter}>
            <RecordReadingWorkspace
              identity={(action) => <header>{action}</header>}
              readingNotice={
                <RecordEditionNotice detail={detail} onReference={onReference} />
              }
              explore={
                <RelatedRecords
                  detail={detail}
                  onReference={onReference}
                  onReload={onReload}
                />
              }
            >
              <input
                aria-label="Retained reading draft"
                defaultValue="Preserved draft"
              />
              Reading the document
            </RecordReadingWorkspace>
          </RouterTestContext>
        </SearchProfileProvider>
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return onReference;
}
function openRelated() {
  fireEvent.click(screen.getByRole("button", { name: "Explore related records" }));
}

function pendingAssociations() {
  const check = deferred<ReturnType<typeof relatedFixture>>();
  api.getRelatedRecords.mockReturnValue(check.promise);
  return check;
}
function relatedFixture() {
  const detail = detailFixture("actors:seed", "Viewed creature");
  return {
    show_versions: false,
    selection: detail.selected,
    artifact_generation: detail.artifact_generation,
    references: {
      kind: "content" as const,
      content: { incoming: true, outgoing: true, additional_outgoing: [] },
    },
    variants: { kind: "empty" as const },
  };
}

function page(
  request: SearchResultsRequest,
  rows: SearchResultRow[] = [],
  total = rows.length,
): SearchResultsPage {
  return {
    search_content:
      request.criteria.kind === "similar_records"
        ? (request.criteria.search_content ?? "all")
        : "all",
    ...(request.criteria.kind === "similar_records" && request.criteria.similarity
      ? {
          similarity: {
            options: request.criteria.similarity,
            source_sections:
              request.criteria.similarity.method === "baseline"
                ? null
                : (request.criteria.source_sections ?? "all"),
            search_content: request.criteria.search_content ?? "all",
            candidate_identity: request.criteria.similarity.method === "baseline",
            core_recipe: null,
            resolved_selectors: [],
            core: null,
            recipe: "test-recipe",
            role_recipe: "typed-content-correspondence/v1",
            diagnostics: {
              seed_units: 1,
              knn_queries: 1,
              candidate_vectors: 1,
              pairwise_comparisons: 1,
              undefined_candidate_centroids: 0,
            },
          },
        }
      : {}),
    sort:
      request.sort ??
      (request.criteria.kind === "list_records"
        ? { kind: "attributes", rules: [{ field: "name", direction: "asc" }] }
        : { kind: "relevance" }),
    ranking: "score",
    search_profile: request.search_profile ?? "bge-base",
    artifact_generation: request.expected_artifact_generation ?? "test-generation",
    mode:
      request.criteria.kind === "similar_records"
        ? {
            kind: "similar_records",
            seed: summaryFixture(request.criteria.seed_record_key),
            ...(request.criteria.embedded_path?.length
              ? {
                  source: {
                    seed: {
                      kind: "record" as const,
                      record_key: request.criteria.seed_record_key,
                      embedded_path: request.criteria.embedded_path,
                    },
                    title: "Checked ability",
                  },
                }
              : {}),
          }
        : { kind: "list_records" },
    rows,
    result_detail: request.result_detail ?? "records",
    relationship_clauses: [],
    coverage: null,
    page: {
      number: 1,
      size: 5,
      count: rows.length,
      total: total,
      has_more: total > rows.length,
      next_page: total > rows.length ? 2 : null,
    },
  };
}
const row = (key: string, title: string): SearchResultRow => ({
  record: summaryFixture(key, title),
  matches: [],
  relationship_evidence: [],
});
function preview(request: SearchResultsRequest) {
  if (request.criteria.kind === "similar_records") return page(request);
  return page(request, [row("actors:referrer", "Referring creature")], 64);
}
async function selectTab(name: string) {
  fireEvent.click(await screen.findByRole("tab", { name }));
}
beforeEach(() => {
  const { href } = location;
  const { state } = history;
  history.replaceState(null, "", "/records/actors:seed");
  for (const method of Object.values(api)) method.mockReset();
  api.getRelatedRecords.mockResolvedValue(relatedFixture());
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
    preview(request),
  );
  return () => {
    history.replaceState(state, "", href);
  };
});

it("defers exploration until requested, previews five distinct roots, and leaves the full set to Search", async () => {
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
    page(
      request,
      Array.from({ length: 5 }, (_, i) => row("actors:record" + i, "Creature " + i)),
      164,
    ),
  );
  renderRelated();
  expect(api.getRelatedRecords).not.toHaveBeenCalled();
  expect(api.searchPage).not.toHaveBeenCalled();
  openRelated();
  expect(await screen.findByText("5 of 164 records")).toBeVisible();
  expect(screen.getAllByRole("listitem")).toHaveLength(5);
  expect(
    screen
      .getAllByRole("link")
      .filter((link) => link.hasAttribute("data-record-key"))
      .map((link) => link.getAttribute("data-record-key")),
  ).toEqual([
    "actors:record0",
    "actors:record1",
    "actors:record2",
    "actors:record3",
    "actors:record4",
  ]);
  expect(api.getRelatedRecords).toHaveBeenCalledTimes(1);
  expect(api.searchPage).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
  expect(screen.queryByText(/Showing a limited|See more|View all/i)).toBeNull();
  expect(screen.queryByRole("button", { name: /Next page/i })).toBeNull();
  const link = screen.getByRole("link", { name: "Search referring records" });
  expect(link).not.toHaveClass("ant-btn-primary");
  expect(new URL(link.getAttribute("href")!, location.origin).pathname).toBe("/search");
  expect(api.searchPage).toHaveBeenCalledWith(
    expect.objectContaining({ page: { number: 1, size: 5 } }),
    expect.any(AbortSignal),
  );
});

it("hides verified-empty reference and version tabs", async () => {
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
    page(request),
  );
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    references: { kind: "empty" },
  });
  renderRelated();
  openRelated();
  expect(
    await screen.findByRole("tab", { name: "Similar", selected: true }),
  ).toBeVisible();
  expect(screen.queryByRole("tab", { name: "References" })).toBeNull();
  expect(screen.queryByRole("tab", { name: "Referenced by" })).toBeNull();
  expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
});

it("uses the shared Matches interaction and preserves precise native destinations", async () => {
  const expected = referringNavigation();
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) =>
    page(request, [
      {
        ...row("actors:referrer", "Referring creature"),
        matching_sections: [
          { navigation: expected, label: "Checked ability", preview: null },
        ],
        matches: [
          {
            navigation: expected,
            label: "Raw witness label",
            preview: null,
            lane: "lexical",
            lexical_rank: null,
            semantic_similarity: null,
          },
        ],
      },
    ]),
  );
  const onReference = renderRelated();
  openRelated();
  const result = await screen.findByRole("link", { name: /^Referring creature/ });
  fireEvent.click(result);
  expect(onReference).toHaveBeenCalledWith("actors:referrer", result);
  onReference.mockClear();
  expect(fireEvent.click(result, { metaKey: true })).toBe(true);
  expect(onReference).not.toHaveBeenCalled();
  const matches = screen.getByRole("button", {
    name: "1 matches in Referring creature",
  });
  fireEvent.click(matches);
  const match = await screen.findByRole("link", { name: "Checked ability" });
  expect(screen.queryByText("Raw witness label")).toBeNull();
  expect(
    selectedNavigation(
      parseSearchParams(new URL(match.getAttribute("href")!, location.origin).search),
      expected.record_key,
    ),
  ).toEqual(expected);
  fireEvent.keyDown(document, { key: "Escape" });
  expect(matches).toHaveFocus();
  fireEvent.click(matches);
  fireEvent.click(await screen.findByRole("link", { name: "Checked ability" }));
  expect(onReference).toHaveBeenCalledWith(expected.record_key, matches, expected);
});

it("reloads the exact record generation after an unavailable association check", async () => {
  const oldDetail = detailFixture("actors:seed", "Viewed creature");
  const newDetail = { ...oldDetail, artifact_generation: "new-preparation" };
  api.getRecordDetail.mockResolvedValueOnce(oldDetail).mockResolvedValue(newDetail);
  api.getRelatedRecords.mockRejectedValueOnce(
    new AtlasApiError(409, "Generation changed", {
      code: "artifact_generation_changed",
      message: "Generation changed",
      recoverable_action: "reload_record",
    }),
  );
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    artifact_generation: newDetail.artifact_generation,
  });
  function Reader() {
    const detail = useRecordDetail("actors:seed");
    return detail.data ? (
      <RelatedRecords
        detail={detail.data}
        onReference={vi.fn()}
        onReload={() => void detail.refetch()}
      />
    ) : null;
  }
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <RouterTestContext>
      <QueryClientProvider client={client}>
        <SearchProfileProvider>
          <Reader />
        </SearchProfileProvider>
      </QueryClientProvider>
    </RouterTestContext>,
  );
  await selectTab("References");
  fireEvent.click(await screen.findByRole("button", { name: "Reload record" }));
  await waitFor(() =>
    expect(api.getRelatedRecords).toHaveBeenLastCalledWith(
      { selection: newDetail.selected, artifact_generation: "new-preparation" },
      expect.any(AbortSignal),
    ),
  );
  expect(
    await screen.findByRole("link", { name: /^Referring creature/ }),
  ).toBeVisible();
  expect(api.getRecordDetail).toHaveBeenCalledTimes(2);
  client.clear();
});

it("retries failed checks and keeps unavailable versions distinguishable from verified empty", async () => {
  api.getRelatedRecords.mockRejectedValue(new Error("Service unavailable"));
  renderRelated();
  openRelated();
  await selectTab("References");
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Unable to load connections",
  );
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
    variants: { kind: "unavailable", reason: "Compatibility facts are unavailable" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await selectTab("Versions");
  expect(await screen.findByText("Compatibility facts are unavailable")).toBeVisible();
  expect(screen.queryByRole("alert")).toBeNull();
});

it.each([false, true])(
  "keeps complete selection and effective contents scope in each Search handoff (embedded: %s)",
  async (embedded) => {
    const detail = detailFixture("actors:seed", "Viewed creature");
    if (embedded)
      detail.selected = {
        ...detail.selected,
        embedded_path: [
          { collection: "/items", identity: { Stable: "checked-ability" } },
        ],
        field: "/system/description/value",
        source_fingerprint: "exact-snapshot",
      };
    renderRelated(detail);
    openRelated();
    for (const [tab, direction, label] of [
      ["Referenced by", "incoming", "Search referring records"],
      ["References", "outgoing", "Search referenced records"],
    ] as const) {
      await selectTab(tab);
      const link = await screen.findByRole("link", { name: label });
      const filter = decodeFilterUrl(
        new URL(link.getAttribute("href")!, location.origin).searchParams.get(
          "filter",
        )!,
      );
      expect(filter).toEqual({
        kind: "relationship",
        clause_id: expect.any(String),
        relationship: {
          direction,
          selection: detail.selected,
          include_contents: !embedded,
        },
      });
      expect(fireEvent.click(link, { metaKey: true })).toBe(true);
    }
    expect(api.getRelatedRecords).toHaveBeenCalledWith(
      { selection: detail.selected, artifact_generation: detail.artifact_generation },
      expect.any(AbortSignal),
    );
    if (embedded) {
      expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
      await selectTab("Similar");
      const link = await screen.findByRole("link", { name: "Search similar records" });
      const state = decodeSearchStateFromParams(
        new URL(link.getAttribute("href")!, location.origin).searchParams,
      );
      expect(state.similarLocation).toEqual({
        embedded_path: detail.selected.embedded_path,
      });
      expect(await screen.findByText("No similar records found.")).toBeVisible();
      expect(api.searchPage).toHaveBeenCalledWith(
        expect.objectContaining({
          criteria: expect.objectContaining({
            seed_record_key: detail.record.record_key,
            embedded_path: detail.selected.embedded_path,
            source_sections: "all",
          }),
        }),
        expect.any(AbortSignal),
      );
    }
  },
);

it("retains active Search filters and starts the Similar handoff at Relevance", async () => {
  const state = {
    ...DEFAULT_SEARCH_STATE,
    query: "fire",
    sort: {
      kind: "attributes",
      rules: [{ field: "unit_price", direction: "desc" }],
    } satisfies ResultSort,
    filter: linkLeaf(
      {
        direction: "incoming",
        include_contents: false,
        selection: { ...navigation("items:armor"), source_fingerprint: "source" },
      },
      "link-0",
    ),
  };
  const browseOrder = { kind: "random", seed: 42 };
  history.replaceState(
    { atlasSearchBrowseSort: browseOrder },
    "",
    "/search/records/actors:seed" + searchStateQueryString(state),
  );
  renderRelated();
  openRelated();
  await selectTab("Similar");
  const link = await screen.findByRole("link", { name: "Search similar records" });
  const restored = decodeSearchStateFromParams(
    new URL(link.getAttribute("href")!, location.origin).searchParams,
  );
  expect(restored).toMatchObject({
    query: "",
    similarSeed: "actors:seed",
    filter: {
      kind: "relationship",
      clause_id: expect.any(String),
      relationship: state.filter.relationship,
    },
  });
  const request = api.searchPage.mock.calls.find(
    ([r]) => r.criteria.kind === "similar_records",
  )?.[0];
  expect(request).toMatchObject({ criteria: { seed_record_key: "actors:seed" } });
  expect(request).not.toHaveProperty("sort");
  expect(effectiveResultSort(restored)).toEqual({ kind: "relevance" });
  expect(fireEvent.click(link, { metaKey: true })).toBe(true);
  expect(location.pathname).toBe("/search/records/actors:seed");
  fireEvent.click(link);
  await waitFor(() => expect(location.pathname).toBe("/search"));
  expect(history.state.atlasSearchBrowseSort).toEqual(browseOrder);
});

it("uses the current tab's Search URL for Similar previews and their Search handoff", async () => {
  history.replaceState(null, "", "/search?search_content=all");
  const router = createAtlasRouter(
    createMemoryHistory({
      initialEntries: ["/search/records/actors:seed?search_content=core"],
    }),
  );
  renderRelated(undefined, undefined, router);
  openRelated();
  await selectTab("Similar");
  const link = await screen.findByRole("link", { name: "Search similar records" });
  expect(
    api.searchPage.mock.calls.find(([r]) => r.criteria.kind === "similar_records")?.[0],
  ).toMatchObject({ criteria: { search_content: "core" } });
  expect(await screen.findByText("No similar records found.")).toBeVisible();
  expect(
    new URL(link.getAttribute("href")!, location.origin).searchParams.get(
      "search_content",
    ),
  ).toBe("core");
});

function renderCorePreview(verified = false) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const reload = vi.fn();
  const content = (key: string) => (
    <RouterTestContext>
      <QueryClientProvider client={client}>
        <SearchProfileProvider
          preferences={{
            ...DEFAULT_SEARCH_PREFERENCES,
            sourceSectionsByFamily: { hazard: "core" },
          }}
        >
          <RelatedRecords
            detail={
              verified
                ? { ...detailFixture(key, key), similarity_family: "hazard" }
                : detailFixture(key, key)
            }
            onReference={vi.fn()}
            onReload={reload}
          />
        </SearchProfileProvider>
      </QueryClientProvider>
    </RouterTestContext>
  );
  const view = render(content("hazards:b"));
  return { client, reload, selectRecord: (key: string) => view.rerender(content(key)) };
}

it("uses a verified record family for Core and its Search link without loading parts", async () => {
  renderCorePreview(true);
  await selectTab("Similar");
  await screen.findByText("No similar records found.");
  expect(api.getSimilarityParts).not.toHaveBeenCalled();
  expect(
    api.searchPage.mock.calls.find(([r]) => r.criteria.kind === "similar_records")?.[0],
  ).toMatchObject({
    criteria: { source_sections: "core" },
  });
  const href = screen
    .getByRole("link", { name: "Search similar records" })
    .getAttribute("href")!;
  expect(
    decodeSearchStateFromParams(new URL(href, location.origin).searchParams),
  ).toMatchObject({
    similarSeed: "hazards:b",
    sourceSections: "core",
  });
});

function requestedInventory(request: SimilarityPartsRequest): SimilarityPartsView {
  return {
    ...similarityPartsFixture(request.expected_artifact_generation ?? undefined),
    seed: request.seed,
  };
}

it("retries the selected record’s comparison sections and opens Search with its Core options", async () => {
  api.getSimilarityParts.mockRejectedValue(new Error("Internal fixture detail"));
  renderCorePreview();
  await selectTab("Similar");
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Couldn’t load comparison sections",
  );
  expect(screen.queryByText(/Internal fixture detail/)).toBeNull();
  expect(
    api.searchPage.mock.calls.some(([r]) => r.criteria.kind === "similar_records"),
  ).toBe(false);
  const callsBeforeRetry = api.getSimilarityParts.mock.calls.length;
  api.getSimilarityParts.mockImplementation(requestedInventory);
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await screen.findByText("No similar records found.");
  const request = {
    seed: { kind: "record", record_key: "hazards:b" },
    search_profile: "bge-base",
    expected_artifact_generation: detailFixture("hazards:b").artifact_generation,
  };
  expect(api.getSimilarityParts).toHaveBeenCalledTimes(callsBeforeRetry + 1);
  for (const [attempt] of api.getSimilarityParts.mock.calls)
    expect(attempt).toEqual(request);
  const href = screen
    .getByRole("link", { name: "Search similar records" })
    .getAttribute("href")!;
  expect(
    decodeSearchStateFromParams(new URL(href, location.origin).searchParams),
  ).toMatchObject({
    similarSeed: "hazards:b",
    sourceSections: "core",
    similarity: { method: "passages" },
  });
});

it("keeps the newly selected record when an older comparison-sections retry finishes late", async () => {
  let finish!: () => void;
  api.getSimilarityParts.mockRejectedValue(new Error("Failed"));
  const view = renderCorePreview();
  await selectTab("Similar");
  const retry = await screen.findByRole("button", { name: "Retry" });
  api.getSimilarityParts
    .mockImplementationOnce(
      (request: SimilarityPartsRequest) =>
        new Promise<SimilarityPartsView>((resolve) => {
          finish = () => resolve(requestedInventory(request));
        }),
    )
    .mockImplementation(requestedInventory);
  fireEvent.click(retry);
  await waitFor(() => expect(finish).toBeTypeOf("function"));
  view.selectRecord("hazards:c");
  await screen.findByText("No similar records found.");
  await act(async () => finish());
  expect(
    api.searchPage.mock.calls.flatMap(([r]) =>
      r.criteria.kind === "similar_records" ? [r.criteria.seed_record_key] : [],
    ),
  ).toEqual(["hazards:c"]);
  const href = screen
    .getByRole("link", { name: "Search similar records" })
    .getAttribute("href")!;
  expect(new URL(href, location.origin).searchParams.get("similar")).toBe("hazards:c");
});

it("retires stale preview results and reloads the owning detail on an inventory generation change", async () => {
  api.getSimilarityParts.mockImplementation(requestedInventory);
  const view = renderCorePreview();
  await selectTab("Similar");
  expect(await screen.findByText("No similar records found.")).toBeVisible();
  api.getSimilarityParts.mockImplementation((r: SimilarityPartsRequest) => ({
    ...requestedInventory(r),
    artifact_generation: "new-generation",
  }));
  await act(async () => {
    await view.client.invalidateQueries({ queryKey: ["similarity-parts"] });
  });
  fireEvent.click(await screen.findByRole("button", { name: "Reload record" }));
  expect(view.reload).toHaveBeenCalledOnce();
  expect(screen.queryByText("No similar records found.")).toBeNull();
  expect(screen.queryByRole("link", { name: "Search similar records" })).toBeNull();
});

it.each([
  new AtlasConnectionError(false, new Error("Offline")),
  new AtlasApiError(409, "Reference unavailable", {
    code: "artifact_incompatible",
    message: "Internal diagnostic",
  }),
])("leaves shared comparison-sections failures to the shell (%s)", async (error) => {
  api.getSimilarityParts.mockRejectedValue(error);
  const view = renderCorePreview();
  await selectTab("Similar");
  await waitFor(() =>
    expect(
      view.client.getQueryCache().find({ queryKey: ["similarity-parts"], exact: false })
        ?.state.error,
    ).toBe(error),
  );
  expect(screen.queryByText("Couldn’t load comparison sections")).toBeNull();
  expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
});

it("rejects late Similar responses from the previous model and updates the Search handoff", async () => {
  const detail = detailFixture("actors:seed", "Viewed creature");
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  let finishOld!: (value: SearchResultsPage) => void;
  let finishNew!: (value: SearchResultsPage) => void;
  api.searchPage.mockImplementation((request: SearchResultsRequest) =>
    request.criteria.kind !== "similar_records"
      ? Promise.resolve(preview(request))
      : new Promise((resolve) => {
          if (request.search_profile === "bge-base") finishOld = resolve;
          else finishNew = resolve;
        }),
  );
  const content = (id: string) => (
    <RouterTestContext>
      <QueryClientProvider client={client}>
        <SearchProfileProvider id={id} usable={false}>
          <RelatedRecords detail={detail} onReference={vi.fn()} />
        </SearchProfileProvider>
      </QueryClientProvider>
    </RouterTestContext>
  );
  const view = render(content("bge-base"));
  await selectTab("Similar");
  await waitFor(() => expect(finishOld).toBeTypeOf("function"));
  view.rerender(content("embeddinggemma"));
  await waitFor(() => expect(finishNew).toBeTypeOf("function"));
  const request = (profile: string): SearchResultsRequest =>
    api.searchPage.mock.calls.find(
      ([request]) =>
        request.criteria.kind === "similar_records" &&
        request.search_profile === profile,
    )![0];
  await act(async () =>
    finishNew(
      page(request("embeddinggemma"), [row("actors:current", "Current suggestion")]),
    ),
  );
  await act(async () =>
    finishOld(page(request("bge-base"), [row("actors:old", "Old suggestion")])),
  );
  expect(
    await screen.findByRole("link", { name: /^Current suggestion/ }),
  ).toBeVisible();
  expect(screen.queryByText("Old suggestion")).toBeNull();
  expect(api.getRelatedRecords).toHaveBeenCalledTimes(1);
  expect(
    new URL(
      screen
        .getByRole("link", { name: "Search similar records" })
        .getAttribute("href")!,
      location.origin,
    ).searchParams.get("search_profile"),
  ).toBe("embeddinggemma");
  client.clear();
});

it("renders Versions with shared result cards and compares complete records without recursive exploration", async () => {
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
    variants: {
      kind: "content",
      content: {
        seed: summaryFixture("actors:seed"),
        base_name: "Viewed creature",
        variants: [
          summaryFixture("actors:seed", "Viewed creature"),
          summaryFixture("actors:variant", "Greater creature"),
        ],
        evidence: [],
        ambiguous: false,
        truncated: false,
      },
    },
  });
  api.getRecordDetail.mockImplementation(
    ({ record_key: key }: { record_key: string }) =>
      Promise.resolve(
        detailFixture(
          key,
          key === "actors:seed" ? "Viewed creature" : "Greater creature",
        ),
      ),
  );
  const onReference = renderRelated();
  openRelated();
  await selectTab("Versions");
  const result = await screen.findByRole("link", { name: /^Greater creature/ });
  expect(result).toHaveAttribute("data-record-key", "actors:variant");
  expect(screen.getByRole("heading", { name: "Possible variants" })).toBeVisible();
  fireEvent.click(result);
  expect(onReference).toHaveBeenCalledWith("actors:variant", result);
  const compare = screen.getByRole("button", { name: "Compare" });
  compare.focus();
  fireEvent.click(compare);
  const dialog = await screen.findByRole("dialog");
  await waitFor(() =>
    expect(
      within(dialog).getByRole("heading", { name: "Greater creature" }),
    ).toBeVisible(),
  );
  expect(
    within(dialog).getByRole("heading", { name: "Viewed creature" }),
  ).toBeVisible();
  expect(
    within(dialog).queryByRole("button", { name: "Explore related records" }),
  ).toBeNull();
  expect(
    api.getRelatedRecords.mock.calls.every(
      ([request]) => request.selection.record_key === "actors:seed",
    ),
  ).toBe(true);
  fireEvent.keyDown(dialog, { key: "Escape", code: "Escape", keyCode: 27 });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(compare).toHaveFocus();
});

it("shows verified equipment variants with their attributes and omits the current item", async () => {
  const seed = summaryFixture("actors:seed", "Energy Breath Potion (Fire, Lesser)");
  const sibling = summaryFixture(
    "items:sibling",
    "Energy Breath Potion (Sonic, Moderate)",
  );
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
    variants: {
      kind: "content",
      content: {
        seed,
        base_name: "Energy Breath Potion",
        variants: [seed, sibling],
        verified: true,
        evidence: [
          {
            record_key: sibling.record_key,
            naming_convention: "reviewed_membership",
            qualifier: "Sonic, Moderate",
            compatibility: "reviewed equipment family",
          },
        ],
        ambiguous: false,
        truncated: false,
      },
    },
  });

  renderRelated();
  openRelated();
  await selectTab("Versions");

  expect(await screen.findByRole("heading", { name: "Variants" })).toBeVisible();
  expect(screen.getByText("Sonic, Moderate", { exact: true })).toBeVisible();
  expect(screen.queryByRole("link", { name: /Fire, Lesser/ })).toBeNull();
  expect(screen.getByRole("button", { name: "Compare" })).toBeVisible();
});

it("renders a scoped general description as the Versions view with exact specific links", async () => {
  const specific = summaryFixture(
    "equipment-srd:evdDpgFpiFZt9UyA",
    "Potion of Cold Resistance (Moderate)",
  );
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
    family_context: {
      kind: "general",
      heading: "Damage types",
      members: [{ record: specific, qualifier: "Cold, Moderate" }],
    },
  });

  const onReference = renderRelated();
  openRelated();
  await selectTab("Versions");

  expect(await screen.findByRole("heading", { name: "Damage types" })).toBeVisible();
  expect(screen.queryByText("No other editions or variants found.")).toBeNull();
  expect(screen.queryByRole("heading", { name: "Possible variants" })).toBeNull();
  const link = screen.getByRole("link", { name: /^Potion of Cold Resistance/ });
  expect(link.getAttribute("href")).toContain("evdDpgFpiFZt9UyA");
  fireEvent.click(link);
  expect(onReference).toHaveBeenCalledWith(specific.record_key, link);
});

it("retires preview rows after a generation conflict and retains a local recovery action", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const reload = vi.fn();
  renderRelated(
    detailFixture("actors:seed", "Viewed creature"),
    client,
    undefined,
    reload,
  );
  openRelated();
  expect(
    await screen.findByRole("link", { name: /^Referring creature/ }),
  ).toBeVisible();
  api.searchPage.mockRejectedValue(
    new AtlasApiError(409, "Reference generation changed", {
      code: "artifact_generation_changed",
      message: "Reference generation changed",
      recoverable_action: "reload_record",
    }),
  );
  await act(async () => {
    await client.invalidateQueries({ queryKey: ["record-reference-preview"] });
  });
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "The reference collection changed. Refresh before continuing.",
  );
  await waitFor(() =>
    expect(screen.queryByRole("link", { name: /^Referring creature/ })).toBeNull(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Reload record" }));
  expect(reload).toHaveBeenCalledOnce();
});

it("keeps Read Info actions exact and leaves explanation context out of Versions", async () => {
  const target = {
    ...navigation("journals:source"),
    embedded_path: [{ collection: "/pages", identity: { Stable: "page1" } }],
    field: "/text/content",
  };
  const content = remasterInformationFixture();
  content.relationships[0].explanation_links = [
    { label: "Remaster Changes — Class Features", navigation: target },
  ];
  const detail = detailFixture("actors:seed", "Viewed creature");
  detail.remaster_relationships = { kind: "content", content };
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
  });
  const onReference = renderRelated(
    detail,
    undefined,
    createAtlasRouter(
      createMemoryHistory({ initialEntries: ["/records/actors:seed"] }),
    ),
  );
  const info = screen.getByRole("link", { name: "Remaster Changes — Class Features" });
  expect(info).toHaveTextContent(/^$/);
  expect(
    selectedNavigation(
      parseSearchParams(new URL(info.getAttribute("href")!, "http://localhost").search),
      "journals:source",
    ),
  ).toEqual(target);
  fireEvent.click(info, { metaKey: true });
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(info);
  expect(onReference).toHaveBeenCalledWith("journals:source", info, target);
  openRelated();
  await selectTab("Versions");
  expect(
    screen.queryByRole("link", { name: "Remaster Changes — Class Features" }),
  ).toBeNull();
  expect(screen.getByText("Renamed to:")).toBeVisible();
});

it("compares a logical relationship's available root without duplicating its name or adding recursive exploration", async () => {
  const content = remasterInformationFixture();
  content.relationships[0].parts = [
    {
      kind: "reference",
      label: "Modern creature",
      navigation: navigation("actors:modern"),
    },
  ];
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
  });
  api.getRecordDetail.mockImplementation(
    async ({ record_key: key }: { record_key: string }) => {
      const isLegacy = key === "actors:seed";
      const detail = detailFixture(
        key,
        isLegacy ? "Viewed creature" : "Modern creature",
        "rules:nested",
      );
      const body = detail.presentation.content[0].body;
      if (body.kind === "html")
        body.html = `<p>${isLegacy ? "Legacy comparison rules." : "Modern comparison rules."}</p>${body.html}`;
      const reciprocal = remasterInformationFixture();
      reciprocal.relationships[0].label = "Reciprocal edition banner";
      reciprocal.relationships[0].parts = [
        {
          kind: "reference",
          label: isLegacy ? "Modern creature" : "Viewed creature",
          navigation: navigation(isLegacy ? "actors:modern" : "actors:seed"),
        },
      ];
      detail.remaster_relationships = { kind: "content", content: reciprocal };
      return detail;
    },
  );
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
  const original = detailFixture("actors:seed", "Viewed creature");
  original.remaster_relationships = { kind: "content", content };
  const reload = vi.fn();
  const onReference = renderRelated(original, client, undefined, reload);
  openRelated();
  await selectTab("Versions");
  const line = screen.getByText("Renamed to:").closest("p")!;
  const current = within(line).getByRole("link", { name: "Modern creature" });
  expect(current).toHaveAttribute("href", "/records/actors:modern");
  expect(within(line).getAllByText("Modern creature")).toHaveLength(1);
  fireEvent.click(current, { metaKey: true });
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(current);
  expect(onReference).toHaveBeenCalledWith(
    "actors:modern",
    current,
    navigation("actors:modern"),
  );
  const actions = line.parentElement!.querySelector(".remaster-relationship__actions")!;
  const compare = within(actions as HTMLElement).getByRole("button", {
    name: "Compare",
  });
  expect(line).not.toContainElement(compare);
  expect(
    line.compareDocumentPosition(actions) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy();
  compare.focus();
  fireEvent.click(compare);
  const dialog = await screen.findByRole("dialog", { name: "Variant comparison" });
  expect(
    await within(dialog).findByRole("heading", { name: "Modern creature" }),
  ).toBeVisible();
  expect(
    within(dialog).getByRole("heading", { name: "Viewed creature" }),
  ).toBeVisible();
  expect(
    within(dialog).queryByRole("button", { name: "Explore related records" }),
  ).toBeNull();
  expect(within(dialog).getByText("Legacy comparison rules.")).toBeVisible();
  expect(within(dialog).getByText("Modern comparison rules.")).toBeVisible();
  for (const key of ["actors:seed", "actors:modern"]) {
    expect(api.getRecordDetail).toHaveBeenCalledWith(
      expect.objectContaining({
        record_key: key,
        expected_artifact_generation: original.artifact_generation,
      }),
      expect.any(AbortSignal),
    );
  }
  expect(within(dialog).queryByText("Reciprocal edition banner:")).toBeNull();
  expect(dialog.querySelector(".record-edition-notice")).toBeNull();
  expect(within(dialog).getAllByRole("link", { name: "Nested Rule" })).toHaveLength(2);
  api.getRecordDetail.mockRejectedValueOnce(new Error("Refresh unavailable"));
  await act(async () => {
    await client.refetchQueries({ queryKey: ["record-detail", "actors:modern"] });
  });
  expect(await within(dialog).findByRole("alert")).toHaveTextContent(
    "Unable to refresh this record",
  );
  expect(within(dialog).getByText("Legacy comparison rules.")).toBeVisible();
  expect(within(dialog).getByText("Modern comparison rules.")).toBeVisible();
  expect(within(dialog).getByRole("button", { name: "Retry" })).toBeVisible();
  expect(dialog.querySelector(".record-edition-notice")).toBeNull();
  expect(
    api.getRelatedRecords.mock.calls.every(
      ([request]) => request.selection.record_key === "actors:seed",
    ),
  ).toBe(true);
  api.getRecordDetail.mockRejectedValueOnce(
    new AtlasApiError(409, "Reference generation changed", {
      code: "artifact_generation_changed",
      message: "Reference generation changed",
      recoverable_action: "reload_record",
    }),
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Retry" }));
  fireEvent.click(await within(dialog).findByRole("button", { name: "Reload record" }));
  expect(reload).toHaveBeenCalledOnce();
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it.each([
  "owned host",
  "host field",
  "owned target",
  "target field",
  "same root",
  "unavailable name",
  "host fields",
])("does not offer a root-key comparison for %s", async (scenario) => {
  const detail = detailFixture("actors:seed", "Viewed creature");
  const target = navigation("actors:modern");
  const owned = [{ collection: "items", identity: { Stable: "ability" } }];
  if (scenario === "owned host") detail.selected.embedded_path = owned;
  if (scenario === "host field") detail.selected.field = "/system/description/value";
  if (scenario === "host fields")
    detail.selected_fields = ["/system/description/value", "/system/rules"];
  if (scenario === "owned target") target.embedded_path = owned;
  if (scenario === "target field") target.field = "/system/description/value";
  if (scenario === "same root") target.record_key = detail.selected.record_key;
  const content = remasterInformationFixture();
  content.relationships[0].parts =
    scenario === "unavailable name"
      ? [{ kind: "text", text: "Unavailable earlier name" }]
      : [{ kind: "reference", label: "Modern creature", navigation: target }];
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
  });
  detail.remaster_relationships = { kind: "content", content };
  renderRelated(detail);
  openRelated();
  await selectTab("Versions");
  expect(screen.getByText("Renamed to:")).toBeVisible();
  expect(screen.queryByRole("button", { name: /^Compare/ })).toBeNull();
});

it("keeps named peers out of Versions when each member has a single block", async () => {
  const detail = detailFixture("actors:life", "Life");
  detail.creature_family = {
    id: "kasesh-triarchs",
    name: "Kasesh Triarchs",
    explicit_peers: true,
    show_reader_link: true,
    selected_member_id: "life",
    members: [
      { id: "life", name: "Life", named: false, records: [detail.record] },
      {
        id: "death",
        name: "Death",
        named: false,
        records: [summaryFixture("actors:death", "Death")],
      },
    ],
  };
  renderRelated(detail);
  openRelated();
  expect(await screen.findByRole("tab", { name: "Referenced by" })).toBeVisible();
  expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
});

it("shows the selected role's exact alternate once even when related lookup also returns it", async () => {
  const detail = detailFixture("actors:hunter", "Smokesight Hunter Wight");
  const elite = summaryFixture("actors:elite-hunter", "Elite Smokesight Hunter Wight");
  const captain = summaryFixture("actors:captain", "Smokesight Wight Captain");
  detail.creature_family = {
    id: "smokesight-wights",
    name: "Smokesight Wights",
    explicit_peers: true,
    show_reader_link: true,
    selected_member_id: "hunter",
    members: [
      { id: "hunter", name: "Hunter", named: false, records: [detail.record, elite] },
      { id: "captain", name: "Captain", named: false, records: [captain] },
    ],
    version_context: {
      kind: "concrete",
      slices: [{ heading: "Other stat blocks", members: [elite.record_key] }],
      other_combinations: [],
    },
  };
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
    variants: {
      kind: "content",
      content: {
        seed: detail.record,
        base_name: "Hunter",
        variants: [detail.record, elite],
        verified: true,
        evidence: [],
        ambiguous: false,
        truncated: false,
      },
    },
  });
  renderRelated(detail);
  openRelated();
  await selectTab("Versions");
  expect(
    await screen.findByRole("heading", { name: "Other stat blocks" }),
  ).toBeVisible();
  expect(
    screen.getByRole("link", { name: /^Elite Smokesight Hunter Wight/ }),
  ).toBeVisible();
  expect(screen.getByRole("button", { name: "Compare" })).toBeVisible();
  expect(screen.queryByRole("link", { name: /^Smokesight Wight Captain/ })).toBeNull();
});

it("lands on the first Explore tab when Versions is available and preserves an explicit tab", async () => {
  const check = pendingAssociations();
  const router = createAtlasRouter(
    createMemoryHistory({ initialEntries: ["/records/actors:seed"] }),
  );
  renderRelated(detailFixture("actors:seed", "Viewed creature"), undefined, router);
  openRelated();
  await waitFor(() => expect(api.getRelatedRecords).toHaveBeenCalled());
  expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
  await act(async () => check.resolve({ ...relatedFixture(), show_versions: true }));
  const versions = await screen.findByRole("tab", { name: "Versions", selected: true });
  expect(within(screen.getByRole("tablist")).getAllByRole("tab")[0]).toBe(versions);
  expect(router.latestLocation.search.record_tab).toBeUndefined();
  expect(api.searchPage).not.toHaveBeenCalled();
  await selectTab("Referenced by");
  await waitFor(() => expect(api.searchPage).toHaveBeenCalledTimes(1));
  await waitFor(() => expect(router.latestLocation.search.record_tab).toBe("incoming"));
  expect(
    screen.getByRole("tab", { name: "Referenced by", selected: true }),
  ).toBeVisible();
});

it.each([
  ["Former name", "Magic Missile"],
  ["Replaces", "Remove Curse, Remove Disease, and Neutralize Poison"],
  ["Merged from", "Aasimar, Aphorite, Ganzi, and Tiefling"],
])(
  "keeps the %s note and journal link without a Versions tab when Rust says no alternatives",
  async (label, text) => {
    const detail = detailFixture("actors:seed", "Viewed creature");
    const content = remasterInformationFixture();
    content.relationships[0] = {
      ...content.relationships[0],
      label,
      parts: [{ kind: "text", text }],
      explanation_links: [
        {
          label: "Remaster Changes — Spells",
          navigation: navigation("journals:changes"),
        },
      ],
    };
    detail.remaster_relationships = { kind: "content", content };
    api.getRelatedRecords.mockResolvedValue({
      ...relatedFixture(),
      show_versions: false,
    });
    renderRelated(
      detail,
      undefined,
      createAtlasRouter(
        createMemoryHistory({ initialEntries: ["/records/actors:seed"] }),
      ),
    );
    expect(screen.getByText(`${label}:`)).toBeVisible();
    const line = screen.getByText(`${label}:`).closest("p")!;
    expect(line.textContent).toBe(`${label}: ${text}`);
    expect(screen.getAllByRole("link")).toHaveLength(1);
    expect(screen.queryByText("Sources")).toBeNull();
    expect(screen.queryByRole("heading", { name: "Before" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "After" })).toBeNull();
    expect(
      screen.getByRole("link", { name: "Remaster Changes — Spells" }),
    ).toHaveAttribute("href", "/records/journals:changes");
    openRelated();
    expect(
      await screen.findByRole("tab", { name: "Referenced by", selected: true }),
    ).toBeVisible();
    expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull();
    expect(document.body).not.toHaveTextContent(text);
    expect(
      screen.queryByRole("link", { name: "Remaster Changes — Spells" }),
    ).toBeNull();
    expect(screen.queryByText("Sources")).toBeNull();
  },
);

it("replaces a successfully unavailable explicit Versions location once and preserves selection, state, hash and drafts", async ({
  onTestFinished,
}) => {
  const href =
    "/records/actors:seed?rank=5&record_view=explore&record_tab=versions#retained-field";
  const router = createAtlasRouter(
    createMemoryHistory({
      initialEntries: ["/search?q=retained", href],
      initialIndex: 1,
    }),
  );
  router.history.replace(href, {
    ...router.history.location.state,
    atlasSearchReset: "retained-draft-state",
  });
  const navigate = vi.spyOn(router, "navigate");
  onTestFinished(() => {
    navigate.mockRestore();
  });
  const detail = detailFixture("actors:seed", "Viewed creature");
  const content = remasterInformationFixture();
  content.relationships[0].parts = [{ kind: "text", text: "Unavailable former name" }];
  detail.remaster_relationships = { kind: "content", content };
  const check = pendingAssociations();
  renderRelated(detail, undefined, router);
  expect(
    await screen.findByRole("tab", { name: "Versions", selected: true }),
  ).toBeVisible();
  expect(screen.queryByText("Unavailable former name")).toBeNull();
  expect(router.latestLocation.search.record_view).toBe("explore");
  await act(async () => check.resolve(relatedFixture()));
  await waitFor(() => expect(router.latestLocation.search.record_view).toBeUndefined());
  expect(router.latestLocation.search.record_tab).toBeUndefined();
  expect(router.latestLocation.pathname).toBe("/records/actors:seed");
  expect(router.latestLocation.search.rank).toBe("5");
  expect(router.latestLocation.href).toContain("#retained-field");
  expect(router.latestLocation.state.atlasSearchReset).toBe("retained-draft-state");
  expect(router.history.length).toBe(2);
  expect(
    navigate.mock.calls.filter(
      ([options]) => options.to === "." && options.replace === true,
    ),
  ).toHaveLength(1);
  expect(screen.getByText("Unavailable former name")).toBeVisible();
  const draft = screen.getByRole("textbox", { name: "Retained reading draft" });
  fireEvent.change(draft, { target: { value: "Still editing" } });
  await act(async () => router.history.back());
  await waitFor(() => expect(router.latestLocation.pathname).toBe("/search"));
  await act(async () => router.history.forward());
  await waitFor(() =>
    expect(router.latestLocation.pathname).toBe("/records/actors:seed"),
  );
  expect(router.latestLocation.search.record_view).toBeUndefined();
  fireEvent.click(screen.getByRole("button", { name: "Explore related records" }));
  await waitFor(() =>
    expect(
      screen.getByRole("tab", { name: "Referenced by", selected: true }),
    ).toBeVisible(),
  );
  await waitFor(() =>
    expect(screen.queryByRole("tab", { name: "Versions" })).toBeNull(),
  );
  expect(screen.queryByText("Unavailable former name")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Read document" }));
  expect(await screen.findByRole("textbox", { name: "Retained reading draft" })).toBe(
    draft,
  );
  expect(draft).toHaveValue("Still editing");
});

it("keeps an explicit Versions failure recoverable without a floating reader notice", async () => {
  history.replaceState(
    null,
    "",
    "/records/actors:seed?record_view=explore&record_tab=versions",
  );
  const detail = detailFixture("actors:seed", "Viewed creature");
  detail.remaster_relationships = {
    kind: "content",
    content: remasterInformationFixture(),
  };
  api.getRelatedRecords.mockRejectedValue(new Error("Temporary connection failure"));
  renderRelated(detail);
  expect(
    await screen.findByRole("tab", { name: "Versions", selected: true }),
  ).toBeVisible();
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Unable to load connections",
  );
  expect(screen.queryByText("Renamed to:")).toBeNull();
  expect(location.search).toContain("record_view=explore");
  api.getRelatedRecords.mockResolvedValue(relatedFixture());
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await waitFor(() =>
    expect(new URLSearchParams(location.search).has("record_view")).toBe(false),
  );
  expect(screen.getByText("Renamed to:")).toBeVisible();
});

it("retains one Versions relationship without its Read explanation on background refresh failure", async () => {
  const detail = detailFixture("actors:seed", "Viewed creature");
  const content = remasterInformationFixture();
  content.relationships[0].explanation_links = [
    {
      label: "Remaster Changes — Class Features",
      navigation: navigation("journals:changes"),
    },
  ];
  detail.remaster_relationships = { kind: "content", content };
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
  });
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
  renderRelated(
    detail,
    client,
    createAtlasRouter(
      createMemoryHistory({ initialEntries: ["/records/actors:seed"] }),
    ),
  );
  openRelated();
  await selectTab("Versions");
  expect(await screen.findByRole("link", { name: "New name" })).toBeVisible();
  api.getRelatedRecords.mockRejectedValueOnce(new Error("Background refresh failed"));
  await act(async () => {
    await client.refetchQueries({ queryKey: ["related"] });
  });
  const explore = screen.getByRole("region", { name: "Explore record" });
  expect(await within(explore).findByRole("alert")).toHaveTextContent(
    "Unable to load connections",
  );
  expect(within(explore).getByRole("button", { name: "Retry" })).toBeVisible();
  expect(within(explore).getAllByText("Renamed to:")).toHaveLength(1);
  expect(within(explore).getAllByRole("link", { name: "New name" })).toHaveLength(1);
  expect(
    within(explore).queryByRole("link", { name: "Remaster Changes — Class Features" }),
  ).toBeNull();
  expect(explore.querySelector(".record-edition-notice")).toBeNull();
});

it("names multiple root comparison actions and keeps them below the relationship", async () => {
  const content = remasterInformationFixture();
  content.relationships[0].parts = [
    {
      kind: "reference",
      label: "First alternative",
      navigation: navigation("actors:first"),
    },
    { kind: "text", text: " and " },
    {
      kind: "reference",
      label: "Second alternative",
      navigation: navigation("actors:second"),
    },
  ];
  api.getRelatedRecords.mockResolvedValue({
    ...relatedFixture(),
    show_versions: true,
  });
  api.getRecordDetail.mockImplementation(
    async ({ record_key: key }: { record_key: string }) =>
      detailFixture(
        key,
        key === "actors:seed"
          ? "Viewed creature"
          : key === "actors:first"
            ? "First alternative"
            : "Second alternative",
      ),
  );
  const original = detailFixture("actors:seed", "Viewed creature");
  original.remaster_relationships = { kind: "content", content };
  renderRelated(original);
  openRelated();
  await selectTab("Versions");
  const line = screen.getByText("Renamed to:").closest("p")!;
  expect(within(line).queryByRole("button")).toBeNull();
  const actions = line.parentElement!.querySelector(".remaster-relationship__actions")!;
  expect(
    within(actions as HTMLElement).getByRole("button", {
      name: "Compare First alternative",
    }),
  ).toBeVisible();
  fireEvent.click(
    within(actions as HTMLElement).getByRole("button", {
      name: "Compare Second alternative",
    }),
  );
  const dialog = await screen.findByRole("dialog", { name: "Variant comparison" });
  expect(
    await within(dialog).findByRole("heading", { name: "Second alternative" }),
  ).toBeVisible();
  expect(
    within(dialog).getByRole("heading", { name: "Viewed creature" }),
  ).toBeVisible();
});

it("discards matches returned for a sibling document in the same record and generation", async () => {
  const detail = detailFixture("actors:seed", "Viewed creature");
  detail.selected.embedded_path = [
    { collection: "/items", identity: { Stable: "first" } },
  ];
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) => {
    if (request.criteria.kind !== "similar_records") return preview(request);
    const result = page(request, [row("actors:other", "Wrong sibling match")]);
    if (result.mode.kind === "similar_records" && result.mode.source)
      result.mode.source.seed.embedded_path = [
        { collection: "/items", identity: { Stable: "second" } },
      ];
    return result;
  });
  renderRelated(detail);
  openRelated();
  await selectTab("Similar");
  expect(await screen.findByText("Couldn’t load similar records")).toBeVisible();
  expect(screen.queryByText("Wrong sibling match")).toBeNull();
});

it.each([
  ["similarity_source_limit", "Choose sections", "sections"],
  ["similarity_candidate_limit", "Narrow results", "filters"],
] as const)("opens the relevant Search control after %s", async (code, label, open) => {
  const detail = detailFixture("actors:seed", "Viewed creature");
  const embedded_path = [
    { collection: "/items", identity: { Stable: "checked-ability" } },
  ];
  detail.selected.embedded_path = embedded_path;
  api.searchPage.mockImplementation(async (request: SearchResultsRequest) => {
    if (request.criteria.kind === "similar_records")
      throw new AtlasApiError(400, "fixture", { code, message: "fixture" });
    return preview(request);
  });
  const router = createAtlasRouter(
    createMemoryHistory({ initialEntries: ["/records/actors:seed"] }),
  );
  renderRelated(detail, undefined, router);
  openRelated();
  await selectTab("Similar");
  fireEvent.click(await screen.findByRole("button", { name: label }));
  await waitFor(() => expect(router.latestLocation.pathname).toBe("/search"));
  expect(router.latestLocation.state.atlasComparisonControl).toEqual({
    open,
    seed: { kind: "record", record_key: "actors:seed", embedded_path },
  });
  expect(
    decodeSearchStateFromParams(new URLSearchParams(router.latestLocation.searchStr))
      .similarLocation,
  ).toEqual({ embedded_path });
});

it("keeps the parent comparison disabled while retrying its failed Core lookup", async () => {
  const parent = { kind: "record" as const, record_key: "hazards:b" };
  const seed = {
    ...parent,
    embedded_path: [{ collection: "/items", identity: { Stable: "action" } }],
  };
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const generation = "current";
  const key = ["similarity-parts", parent, "bge-base", generation, 0];
  client.setQueryData(
    key,
    requestedInventory({ seed: parent, expected_artifact_generation: generation }),
  );
  await client.invalidateQueries({ queryKey: key });
  const retry = deferred<SimilarityPartsView>();
  api.getSimilarityParts
    .mockResolvedValueOnce({
      ...requestedInventory({ seed: parent, expected_artifact_generation: generation }),
      seed,
    })
    .mockReturnValueOnce(retry.promise);
  const recover = vi.fn();
  render(
    <QueryClientProvider client={client}>
      <SearchProfileProvider
        preferences={{
          ...DEFAULT_SEARCH_PREFERENCES,
          sourceSectionsByFamily: { hazard: "core" },
        }}
      >
        <SimilarityFailure
          seed={seed}
          search={{
            ...DEFAULT_SEARCH_STATE,
            similarSeed: seed.record_key,
            similarLocation: { embedded_path: seed.embedded_path },
          }}
          error={
            new AtlasApiError(409, "readiness", {
              code: "vector_readiness_required",
              message: "readiness",
            })
          }
          generation={generation}
          parentTitle="Brown Mold"
          fallback={null}
          onRecover={recover}
        />
      </SearchProfileProvider>
    </QueryClientProvider>,
  );
  const error = await screen.findByText("Unable to load parent comparison settings");
  expect(screen.getByRole("button", { name: "Compare Brown Mold" })).toBeDisabled();
  fireEvent.click(
    within(error.closest<HTMLElement>('[role="alert"]')!).getByRole("button", {
      name: "Retry",
    }),
  );
  const compare = screen.getByRole("button", { name: "Compare Brown Mold" });
  await waitFor(() => expect(api.getSimilarityParts).toHaveBeenCalledTimes(2));
  expect(compare).toBeDisabled();
  await act(async () =>
    retry.resolve(
      requestedInventory({ seed: parent, expected_artifact_generation: generation }),
    ),
  );
  await waitFor(() => expect(compare).toBeEnabled());
  fireEvent.click(compare);
  expect(recover).toHaveBeenCalledWith(
    expect.objectContaining({
      similarSeed: parent.record_key,
      similarLocation: undefined,
      sourceSections: "core",
    }),
  );
});

import { deferred } from "../../test/deferred";
import { encodeReadingAddress } from "../../app/readingUrl";
import { renderWithAtlas as render } from "../../test/render";
import { ReferencePreviews } from "../../app/ReferencePreviews";
import { markdownSource, replaceMarkdown } from "../../test/markdownEditor";
import { AtlasConnectionError } from "../../api/availability";
import { AtlasApiError } from "../../api/apiError";
import { recordDetailQueryOptions } from "../../shared/records/recordDetailQuery";
import { RouterTestContext } from "../../test/router";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import type { ResultSort } from "../../generated/atlas";
import {
  detailFixture,
  summaryFixture,
  editorFixture,
  fieldFixture,
  valuesFixture,
} from "../../test/fixtures";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { retireReferenceQueries } from "../../shared/queries/referenceQueries";
import { App, ConfigProvider, Grid } from "antd";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Profiler, type ReactNode } from "react";
import type {
  RecordDetailView,
  RecordDetailRequest,
  RecordNavigationView,
  SavedListDetailView,
  SavedListIndexView,
  DiscoverFilterValuesRequest,
  FilterVocabularyScope,
} from "../../generated/atlas";
import { useFilterVocabulary } from "../../shared/filters/useFilterDiscovery";
import { DEFAULT_SEARCH_STATE } from "../../shared/filters/searchState";
import { useSavedListFilterDiscovery } from "./useSavedListFilters";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import { ListDetailView } from "./ListDetailView";
import { EditListModal } from "./EditListModal";
import { useListSettingsOpening } from "./useListSettingsOpening";
import { SettingsOpeningError } from "../../shared/ui/overlays/SettingsOpeningError";
import { ListIndexView } from "./ListIndexView";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";

function ListSettingsFixture({ route }: { route: { slug: string } }) {
  const editing = useListSettingsOpening(route.slug);
  return (
    <>
      <SettingsOpeningError
        error={editing.error}
        title="List settings could not load"
        onRetry={editing.retry}
      />
      {editing.data && (
        <EditListModal
          listRef={route.slug}
          initialList={editing.data}
          open={editing.open}
          onClose={editing.close}
          onDeleted={editing.close}
          afterClose={editing.clear}
        />
      )}
    </>
  );
}

const apiMocks = vi.hoisted(() => ({
  searchPage: vi.fn(),
  addSavedListItem: vi.fn(),
  createSavedList: vi.fn(),
  deleteSavedList: vi.fn(),
  discoverFilterEditor: vi.fn(),
  discoverFilterCounts: vi.fn(),
  discoverFilterValues: vi.fn(),
  filterSavedList: vi.fn(),
  getRecordDetail: vi.fn(),
  getSavedListHeader: vi.fn(),
  getSavedListItemNote: vi.fn(),
  updateSavedListItemNote: vi.fn(),
  getEncounters: vi.fn(),
  getSavedLists: vi.fn(),
  removeSavedListItem: vi.fn(),
  reorderSavedListItem: vi.fn(),
  updateSavedList: vi.fn(),
}));

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...apiMocks,
}));

describe("list views", () => {
  beforeEach(({ onTestFinished }) => {
    const { href } = location;
    const { state } = history;
    onTestFinished(() => {
      history.replaceState(state, "", href);
      vi.restoreAllMocks();
    });
    for (const mock of Object.values(apiMocks)) mock.mockReset();
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true, xl: true });
    history.replaceState(null, "", "/lists");
    apiMocks.getEncounters.mockResolvedValue({ encounters: [] });
    apiMocks.getSavedLists.mockResolvedValue(savedListIndexFixture());
    apiMocks.getSavedListHeader.mockResolvedValue(savedListDetailFixture().list);
    apiMocks.getSavedListItemNote.mockImplementation((_list, key) =>
      Promise.resolve({
        list_key: "list_research",
        slug: "research",
        record_key: key,
        title: "Test Action",
        note: null,
      }),
    );
    apiMocks.filterSavedList.mockResolvedValue(savedListDetailFixture());
    apiMocks.discoverFilterEditor.mockResolvedValue(filterEditorFixture());
    apiMocks.discoverFilterCounts.mockResolvedValue({
      counts: { status: "unavailable", reason: "non_conjunctive_context" },
    });
    apiMocks.discoverFilterValues.mockImplementation((request: { field_id: string }) =>
      Promise.resolve(valuesFixture(request.field_id)),
    );
    apiMocks.searchPage.mockResolvedValue({
      sort: {
        kind: "attributes",
        rules: [{ field: "name", direction: "asc" }],
      } satisfies ResultSort,
      search_profile: "bge-base",
      artifact_generation: "generation-a",
      mode: { kind: "list_records" },
      coverage: null,
      page: {
        number: 1,
        size: 25,
        count: 2,
        total: 2,
        has_more: false,
        next_page: null,
      },
      rows: [
        { record: summaryFixture("actions:testAction1", "Test Action 1"), matches: [] },
        { record: summaryFixture("rules:nested", "Nested Rule"), matches: [] },
      ],
    });
    apiMocks.getRecordDetail.mockImplementation(
      ({ record_key: recordKey }: { record_key: string }) =>
        Promise.resolve(recordDetailFixture(recordKey)),
    );
    apiMocks.addSavedListItem.mockResolvedValue({
      list_key: "list_research",
      slug: "research",
      record_key: "actions:testAction1",
      outcome: "added",
    });
    apiMocks.removeSavedListItem.mockResolvedValue({
      list_key: "list_research",
      slug: "research",
      record_key: "actions:testAction1",
      outcome: "removed",
    });
    apiMocks.deleteSavedList.mockResolvedValue({
      list_key: "list_research",
      slug: "research",
      deleted: true,
    });
    apiMocks.updateSavedList.mockResolvedValue({
      list: {
        list_key: "list_research",
        slug: "research",
        name: "Renamed Research",
        description: "Updated prep",
        tags: ["arc-one"],
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-04T00:00:00Z",
      },
    });
    apiMocks.createSavedList.mockResolvedValue({
      list: {
        list_key: "list_boss_fight_prep",
        slug: "boss-fight-prep",
        name: "Boss Fight Prep!",
        description: "Session prep",
        tags: ["boss"],
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-01T00:00:00Z",
      },
    });
  });

  it("renders saved-list index rows and routes into a list", async () => {
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    const listLink = (await screen.findByText("research")).closest("a");
    expect(listLink).toHaveAttribute("href", "/lists/research");
    expect(screen.getByText("2 active lists")).toBeInTheDocument();
    const controls = screen
      .getByRole("textbox", { name: "Search saved lists" })
      .closest<HTMLElement>(".primary-toolbar")!;
    expect(controls.parentElement).toHaveClass("entity-index-page__controls");
    expect(controls).toContainElement(
      screen.getByRole("button", { name: "Edit Tags filter" }),
    );
    const header = screen
      .getByRole("heading", { name: "Saved Lists" })
      .closest("header");
    expect(header).toContainElement(screen.getByRole("button", { name: "New list" }));
    expect(header).not.toContainElement(controls);

    fireEvent.click(listLink!);

    await waitFor(() => expect(window.location.pathname).toBe("/lists/research"));
  });

  it("counts name matches within the current archive scope", async () => {
    const [active, archived] = savedListIndexFixture().lists;
    apiMocks.getSavedLists.mockImplementation(async (includeArchived: boolean) => ({
      lists: includeArchived ? [active, { ...archived, archived: true }] : [active],
    }));
    render(<ListIndexView route={{}} />, { wrapper: queryClientWrapper() });
    await screen.findByText("1 active list");
    const search = screen.getByRole("textbox", { name: "Search saved lists" });
    fireEvent.change(search, { target: { value: archived.name } });
    expect(await screen.findByText("Matches 0 of 1")).toBeVisible();
    fireEvent.click(screen.getByRole("tab", { name: "All" }));
    expect(await screen.findByText("Matches 1 of 2")).toBeVisible();
    fireEvent.change(search, { target: { value: "" } });
    expect(await screen.findByText("2 lists")).toBeVisible();
  });

  it("routes from the saved-list index when clicking the row", async () => {
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    const row = (await screen.findByText("Campaign prep")).closest("tr");
    expect(row).not.toBeNull();
    fireEvent.click(row!);

    await waitFor(() => expect(window.location.pathname).toBe("/lists/research"));
  });

  it("edits a saved list in place from its index", async () => {
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    const opener = await screen.findByRole("button", { name: "Edit Research" });
    const locationBeforeEdit = window.location.href;
    fireEvent.click(opener);
    const dialog = within(await screen.findByRole("dialog", { name: "Edit list" }));
    expect(await dialog.findByLabelText("Name")).toHaveValue("Research");
    fireEvent.change(dialog.getByLabelText("Name"), {
      target: { value: "Renamed Research" },
    });
    fireEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull(),
    );
    expect(apiMocks.updateSavedList).toHaveBeenCalledExactlyOnceWith("list_research", {
      name: { expected: "Research", value: "Renamed Research" },
    });
    expect(window.location.href).toBe(locationBeforeEdit);
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it.each([true, false])(
    "keeps confirmed archive status %s across cached list views after a failed refresh",
    async (archived) => {
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      const wrapper = queryClientWrapper(client);
      const detail = savedListDetailFixture();
      detail.list.archived = !archived;
      const other = savedListIndexFixture().lists[1];
      const all = { lists: [other, detail.list] };
      const active = { lists: archived ? [other, detail.list] : [other] };
      client.setQueryData(["saved-lists"], active);
      client.setQueryData(["saved-lists", "all"], all);
      client.setQueryData(["saved-list", detail.list.slug], detail);
      apiMocks.getSavedLists.mockRejectedValue(new Error("Index unavailable"));
      const confirmed = {
        ...detail.list,
        archived,
        updated_at: "2026-01-04T00:00:00Z",
      };
      apiMocks.updateSavedList.mockResolvedValue({ list: confirmed });
      const onClose = vi.fn();
      const editor = render(
        <EditListModal
          listRef={detail.list.list_key}
          initialList={detail.list}
          open
          onClose={onClose}
          onDeleted={vi.fn()}
        />,
        { wrapper },
      );

      const stale = deferred<SavedListIndexView>();
      const pending = client
        .fetchQuery({ queryKey: ["saved-lists"], queryFn: () => stale.promise })
        .catch(() => undefined);

      fireEvent.click(screen.getByRole("checkbox", { name: "Archived" }));
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
      await waitFor(() => expect(onClose).toHaveBeenCalledWith("research"));
      stale.resolve(active);
      await pending;
      expect(apiMocks.updateSavedList).toHaveBeenCalledWith("list_research", {
        archived: { expected: !archived, value: archived },
      });
      expect(client.getQueryData(["saved-lists", "all"])).toEqual({
        lists: [confirmed, other],
      });
      expect(client.getQueryData(["saved-lists"])).toEqual({
        lists: archived ? [other] : [confirmed, other],
      });
      expect(client.getQueryData(["saved-list", detail.list.slug])).toEqual({
        ...detail,
        list: confirmed,
      });

      editor.unmount();
      render(<AddToRecordButton recordKey="actions:testAction1" />, { wrapper });
      fireEvent.click(screen.getByRole("button", { name: "Add to list" }));
      const picker = await screen.findByRole("combobox", { name: "Saved list" });
      fireEvent.mouseDown(picker);
      await waitFor(() => expect(picker).toHaveAttribute("aria-expanded", "true"));
      expect(apiMocks.getSavedLists).toHaveBeenCalledWith(false);
      expect(await screen.findByText("Encounters")).toBeInTheDocument();
      if (archived) expect(screen.queryByText("Research")).not.toBeInTheDocument();
      else expect(screen.getByText("Research")).toBeInTheDocument();
    },
  );

  it("filters saved-list index rows by the literal tag constructor", async () => {
    const tag = "constructor";
    const fixture = savedListIndexFixture();
    fixture.lists[0].tags = [tag, "boss"];
    apiMocks.getSavedLists.mockResolvedValue(fixture);
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    expect(await screen.findByText("Research")).toBeInTheDocument();
    expect(screen.getByText("Encounters")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Edit Tags filter" }));
    fireEvent.click(
      await screen.findByRole("button", {
        name: `Tags: ${tag}, neutral; activate to include`,
      }),
    );

    await waitFor(() =>
      expect(screen.queryByText("Encounters")).not.toBeInTheDocument(),
    );
    expect(screen.getByText("Research")).toBeInTheDocument();
    expect(screen.getByText("Matches 1 of 2")).toBeInTheDocument();
  });

  it("combines any included tag with no excluded tags, retaining searchable stable rows", async () => {
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });
    await screen.findByText("Research");
    expect(screen.getByText("Encounters")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Edit Tags filter" }));
    const one = await screen.findByRole("button", {
      name: "Tags: arc-one, neutral; activate to include",
    });
    expect(
      screen
        .getAllByRole("button", { name: /^Tags: / })
        .map((choice) => choice.getAttribute("aria-label")),
    ).toEqual(
      ["arc-one", "arc-two", "boss"].map(
        (tag) => "Tags: " + tag + ", neutral; activate to include",
      ),
    );
    fireEvent.click(one);
    expect(screen.getByText("Matches 1 of 2")).toBeVisible();
    expect(screen.getByText("Research")).toBeVisible();
    expect(screen.queryByText("Encounters")).toBeNull();
    fireEvent.click(
      screen.getByRole("button", {
        name: "Tags: arc-two, neutral; activate to include",
      }),
    );
    expect(screen.getByText("Matches 2 of 2")).toBeVisible();
    fireEvent.click(one);
    expect(screen.getByText("Matches 1 of 2")).toBeVisible();
    expect(screen.queryByText("Campaign prep")).toBeNull();
    expect(screen.getByText("Fight prep")).toBeVisible();
    fireEvent.change(screen.getByRole("textbox", { name: "Search tags choices" }), {
      target: { value: "boss" },
    });
    await waitFor(() =>
      expect(
        screen.getByRole("button", {
          name: "Tags: boss, neutral; activate to include",
        }),
      ).toBeVisible(),
    );
    expect(screen.queryByRole("button", { name: /Tags: arc-two/ })).toBeNull();
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Search tags choices" }), {
      key: "Escape",
    });
    expect(screen.getByRole("button", { name: "Edit Tags filter" })).toHaveFocus();
    fireEvent.click(
      screen.getByRole("button", { name: "Remove excluded arc-one from Tags" }),
    );
    expect(screen.getByText("Fight prep")).toBeVisible();
  });

  it("restores list-name, tag and actual index scroll state after unmount and resets scroll on a filter change", async () => {
    const wrapper = queryClientWrapper();
    const view = render(<ListIndexView route={{}} />, { wrapper });
    await screen.findByText("Research");
    fireEvent.change(screen.getByRole("textbox", { name: "Search saved lists" }), {
      target: { value: "Research" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Edit Tags filter" }));
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Tags: boss, neutral; activate to include",
      }),
    );
    const table = view.container.querySelector<HTMLElement>(
      ".entity-index-page__table",
    )!;
    table.scrollTop = 345;
    fireEvent.scroll(table);
    view.unmount();
    const returned = render(<ListIndexView route={{}} />, { wrapper });
    expect(
      await screen.findByRole("textbox", { name: "Search saved lists" }),
    ).toHaveValue("Research");
    expect(
      screen.getByRole("button", { name: "Remove included boss from Tags" }),
    ).toBeVisible();
    const restored = returned.container.querySelector<HTMLElement>(
      ".entity-index-page__table",
    )!;
    expect(restored.scrollTop).toBe(345);
    fireEvent.change(screen.getByRole("textbox", { name: "Search saved lists" }), {
      target: { value: "" },
    });
    expect(restored.scrollTop).toBe(0);
    expect(screen.getByText("Campaign prep")).toBeVisible();
  });

  it("snapshots responsive document scroll before route rendering clamps it, then restores it on return", async () => {
    const scrollTo = vi.spyOn(window, "scrollTo").mockImplementation(() => {});
    const descriptor = Object.getOwnPropertyDescriptor(window, "scrollY")!;
    Object.defineProperty(window, "scrollY", {
      configurable: true,
      writable: true,
      value: 613,
    });
    try {
      const wrapper = queryClientWrapper();
      const view = render(<ListIndexView route={{}} />, { wrapper });
      const link = await screen.findByText("research");
      // Initial restore belongs to the fresh index; emulate subsequent user scrolling.
      Object.defineProperty(window, "scrollY", {
        configurable: true,
        writable: true,
        value: 613,
      });
      fireEvent.click(link.closest("a")!);
      Object.defineProperty(window, "scrollY", {
        configurable: true,
        writable: true,
        value: 0,
      });
      view.unmount();
      render(<ListIndexView route={{}} />, { wrapper });
      await screen.findByText("Campaign prep");
      expect(scrollTo).toHaveBeenLastCalledWith(0, 613);
    } finally {
      scrollTo.mockRestore();
      Object.defineProperty(window, "scrollY", descriptor);
    }
  });

  it("distinguishes initial list failure from empty data and retries", async () => {
    apiMocks.getSavedLists.mockRejectedValueOnce(new Error("Index unavailable"));
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Saved lists could not load",
    );
    expect(
      screen.queryByText("No active lists. Create a list or view archived lists."),
    ).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry lists" }));
    expect(await screen.findByText("Campaign prep")).toBeVisible();
  });

  it("retains loaded rows on index refresh failure and distinguishes filtered emptiness", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <App>
          <ListIndexView route={{}} />
        </App>
      </QueryClientProvider>,
    );
    await screen.findByText("Campaign prep");
    fireEvent.click(screen.getByRole("button", { name: "Edit Tags filter" }));
    fireEvent.click(
      await screen.findByRole("button", {
        name: "Tags: arc-one, neutral; activate to include",
      }),
    );
    apiMocks.getSavedLists.mockRejectedValueOnce(new Error("Refresh unavailable"));
    await act(async () => {
      await client.invalidateQueries({ queryKey: ["saved-lists"] });
    });
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Saved lists could not refresh",
    );
    expect(screen.getByText("Campaign prep")).toBeVisible();
    apiMocks.getSavedLists.mockResolvedValue({
      lists: [savedListIndexFixture().lists[1]],
    });
    fireEvent.click(screen.getByRole("button", { name: "Retry lists" }));
    expect(await screen.findByText("No lists match these filters")).toBeVisible();
    expect(screen.getByText("Matches 0 of 1")).toBeVisible();
    expect(
      screen.queryByText("No active lists. Create a list or view archived lists."),
    ).toBeNull();
  });

  it("cancels whole-list deletion, retains metadata through a pending rejection and retries once", async () => {
    const write = deferred<never>();
    apiMocks.deleteSavedList.mockReturnValueOnce(write.promise);
    render(<ListSettingsFixture route={{ slug: "research" }} />, {
      wrapper: queryClientWrapper(),
    });
    const name = await screen.findByRole("textbox", { name: "Name" });
    fireEvent.change(name, { target: { value: "Unsaved metadata" } });
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    const confirmation = await screen.findByRole("dialog", {
      name: "Delete Research?",
    });
    fireEvent.click(within(confirmation).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(confirmation).not.toBeVisible());
    expect(apiMocks.deleteSavedList).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    fireEvent.click(await screen.findByRole("button", { name: "Delete list" }));
    await waitFor(() =>
      expect(apiMocks.deleteSavedList).toHaveBeenCalledExactlyOnceWith("list_research"),
    );
    expect(
      within(await screen.findByRole("dialog", { name: "Delete Research?" })).getByRole(
        "button",
        { name: "Cancel" },
      ),
    ).toBeDisabled();
    expect(name).toHaveValue("Unsaved metadata");
    await act(async () => write.reject(new Error("Delete rejected")));
    expect(
      await screen.findAllByText("Delete list could not be confirmed"),
    ).not.toHaveLength(0);
    expect(name).toHaveValue("Unsaved metadata");
    fireEvent.click(screen.getByRole("button", { name: "Delete list" }));
    await waitFor(() =>
      expect(apiMocks.deleteSavedList).toHaveBeenNthCalledWith(2, "list_research"),
    );
    expect(apiMocks.deleteSavedList).toHaveBeenCalledTimes(2);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull(),
    );
  });

  it("sets the minimum title width and removes nested links from a long list excerpt", async () => {
    const fixture = savedListIndexFixture();
    fixture.lists[0].name =
      "Preparation for the planar expedition and the next several sessions";
    fixture.lists[0].description = "**Campaign prep** with [Harm](record:spells:harm)";
    fixture.lists[0].tags = Array.from(
      { length: 20 },
      (_, index) => `Preparation tag ${index}`,
    );
    apiMocks.getSavedLists.mockResolvedValue(fixture);
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });
    const title = await screen.findByRole("link", {
      name: /^Preparation for the planar expedition/,
    });
    const table = title.closest("table")!;
    expect(table).toHaveStyle({ tableLayout: "auto" });
    expect(table.querySelector("colgroup col")).toHaveStyle({ minWidth: "240px" });
    expect(title).toHaveAttribute("href", "/lists/research");
    const description = title
      .closest("tr")!
      .querySelector(".list-index-view__description");
    expect(description).toHaveTextContent("Campaign prep with Harm");
    expect(description).not.toHaveTextContent("record:");
    expect(description?.querySelector("a")).toBeNull();
  });

  it("renders list contents, loads selected detail, and removes items", async () => {
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: "actions:testAction1",
        }}
      />,
      { wrapper: queryClientWrapper() },
    );

    expect(
      await screen.findByRole("heading", { name: "Test Action 1" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Test Action 1/ })).toHaveAttribute(
      "href",
      "/lists/research/records/actions:testAction1",
    );
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Saved records" })).toBeInTheDocument();
    const filters = screen.getByRole("button", { name: /^Filters$/ });
    expect(filters).toHaveAttribute("aria-expanded", "false");
    expect(
      screen.queryByRole("button", { name: "Advanced filters" }),
    ).not.toBeInTheDocument();
    fireEvent.click(filters);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Advanced filters" })).toBeVisible(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(apiMocks.filterSavedList).toHaveBeenCalledWith(
        "research",
        {
          filter: undefined,
        },
        expect.any(AbortSignal),
      ),
    );
    expect(
      screen.queryByRole("columnheader", { name: "Status" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Active")).not.toBeInTheDocument();
    expect(screen.queryByText("research")).not.toBeInTheDocument();
    const beforeEdit = window.location.href;
    fireEvent.click(screen.getByRole("button", { name: "List actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit list" }));
    const editor = await screen.findByRole("dialog", { name: "Edit list" });
    await within(editor).findByLabelText("Name");
    fireEvent.click(within(editor).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(editor).not.toBeVisible());
    expect(window.location.href).toBe(beforeEdit);

    fireEvent.click(screen.getByRole("button", { name: "Remove Test Action 1" }));
    expect(apiMocks.removeSavedListItem).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));

    await waitFor(() =>
      expect(apiMocks.removeSavedListItem).toHaveBeenCalledWith("list_research", {
        record_ref: "actions:testAction1",
      }),
    );
  });

  it("refreshes mounted list discovery after removing its last item without refreshing other scopes", async () => {
    let removed = false;
    const aliases = ["research", "list_research"];
    apiMocks.discoverFilterEditor.mockResolvedValue(
      editorFixture([fieldFixture("traits", "set", "Traits")]),
    );
    apiMocks.filterSavedList.mockImplementation(async () => ({
      ...savedListDetailFixture(),
      items: removed ? [] : savedListDetailFixture().items,
    }));
    apiMocks.removeSavedListItem.mockImplementation(async () => {
      removed = true;
      return {
        list_key: "list_research",
        slug: "research",
        record_key: "actions:testAction1",
        outcome: "removed",
      };
    });
    apiMocks.discoverFilterValues.mockImplementation(
      async (request: DiscoverFilterValuesRequest) => {
        if (request.kind !== "vocabulary") throw new Error("Expected vocabulary");
        const affected =
          request.scope.kind === "saved_list" &&
          aliases.includes(request.scope.list_ref);
        const empty = affected && removed;
        return {
          kind: "vocabulary",
          artifact_generation: "generation-a",
          scope: request.scope,
          values: {
            field: request.field_id,
            options: empty ? [] : [{ value: "fire" }],
            selected_values: request.selected_values,
            total_values: empty ? 0 : 1,
            basis: "product_key_scope",
          },
        };
      },
    );
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false, staleTime: Infinity } },
    });
    render(
      <QueryClientProvider client={client}>
        <App>
          <ListDetailView route={{ slug: "research", selectedRecordKey: null }} />
          <ListDiscoveryProbe listRef="research" />
          <ListDiscoveryProbe listRef="list_research" />
          <ListDiscoveryProbe listRef="other-list" />
          <VocabularyProbe scope={{ kind: "artifact" }} label="artifact values" />
        </App>
      </QueryClientProvider>,
      { wrapper: ReferencePreviews },
    );
    for (const alias of [...aliases, "other-list"])
      await waitFor(() =>
        expect(
          JSON.parse(screen.getByLabelText(`values ${alias}`).textContent || "{}")
            .options,
        ).toEqual(["fire"]),
      );
    await waitFor(() =>
      expect(screen.getByLabelText("artifact values")).toHaveTextContent("fire"),
    );
    expect(apiMocks.discoverFilterCounts).not.toHaveBeenCalled();
    const otherRequests = apiMocks.discoverFilterValues.mock.calls.filter(
      ([request]) =>
        request.scope.kind === "artifact" || request.scope.list_ref === "other-list",
    ).length;

    fireEvent.click(
      await screen.findByRole("button", { name: "Remove Test Action 1" }),
    );
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));

    await waitFor(() =>
      expect(apiMocks.removeSavedListItem).toHaveBeenCalledExactlyOnceWith(
        "list_research",
        { record_ref: "actions:testAction1" },
      ),
    );
    for (const alias of aliases) {
      await waitFor(() =>
        expect(
          JSON.parse(screen.getByLabelText(`values ${alias}`).textContent || "{}"),
        ).toEqual({ options: [], selected: ["retained"], total: "0" }),
      );
    }
    expect(screen.getByLabelText("values other-list")).toHaveTextContent("fire");
    expect(screen.getByLabelText("artifact values")).toHaveTextContent("fire");
    expect(
      apiMocks.discoverFilterValues.mock.calls.filter(
        ([request]) =>
          request.scope.kind === "artifact" || request.scope.list_ref === "other-list",
      ),
    ).toHaveLength(otherRequests);
    expect(apiMocks.discoverFilterCounts).not.toHaveBeenCalled();
  });

  it("restores an exact list address and rank changes for the same selected member", async () => {
    const key = "actions:testAction1";
    const selection: RecordNavigationView = {
      record_key: key,
      embedded_path: [{ collection: "/items", identity: { Stable: "ability-one" } }],
      field: "/system/description/value",
      passage: { kind: "identity" },
      source_fingerprint: null,
      spell_rank: 0,
    };
    apiMocks.getRecordDetail.mockImplementation(
      async (request: RecordDetailRequest) => {
        const recordKey = request.record_key;
        return {
          ...recordDetailFixture(recordKey),
          selected: {
            record_key: recordKey,
            embedded_path: request.embedded_path,
            field: request.fields?.[0] ?? null,
            passage: request.passage,
            source_fingerprint: request.source_fingerprint,
            spell_rank: request.spell_rank,
          },
        };
      },
    );
    const route = { slug: "research", selectedRecordKey: key, selection };
    const view = render(<ListDetailView route={route} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        {
          record_key: key,
          embedded_path: selection.embedded_path,
          fields: [selection.field],
          passage: selection.passage,
          source_fingerprint: null,
          spell_rank: 0,
        },
        expect.any(AbortSignal),
      ),
    );
    await waitFor(() =>
      expect(screen.getByRole("link", { name: "Open full page" })).toHaveAttribute(
        "href",
        expect.stringMatching(/[?&]rank=0(?:&|$)/),
      ),
    );
    view.rerender(
      <ListDetailView
        route={{ ...route, selection: { ...selection, spell_rank: 8 } }}
      />,
    );
    await waitFor(() =>
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        expect.objectContaining({
          record_key: key,
          embedded_path: selection.embedded_path,
          spell_rank: 8,
          fields: [selection.field],
          passage: selection.passage,
          source_fingerprint: null,
        }),
        expect.any(AbortSignal),
      ),
    );
    await waitFor(() =>
      expect(screen.getByRole("link", { name: "Open full page" })).toHaveAttribute(
        "href",
        expect.stringMatching(/[?&]rank=8(?:&|$)/),
      ),
    );
    expect(apiMocks.removeSavedListItem).not.toHaveBeenCalled();
  });

  it("restores landing-only changes for the same list member in native full-page links", async () => {
    const key = "actions:testAction1";
    const first: RecordNavigationView = {
      record_key: key,
      embedded_path: [{ collection: "/items", identity: { Stable: "ability-one" } }],
      field: null,
      passage: null,
      source_fingerprint: null,
    };
    const second: RecordNavigationView = {
      ...first,
      embedded_path: [{ collection: "/items", identity: { Stable: "ability-two" } }],
    };
    history.replaceState(
      null,
      "",
      "/lists/research/records/actions:testAction1?focus=" +
        encodeReadingAddress(key, first, true),
    );
    const route = { slug: "research", selectedRecordKey: key, landing: first };
    const view = render(<ListDetailView route={route} />, {
      wrapper: queryClientWrapper(),
    });
    function currentLanding() {
      const link = screen.getByRole("link", { name: "Open full page" });
      const url = new URL(link.getAttribute("href")!, location.origin);
      return selectedNavigation(parseSearchParams(url.search), key, "focus");
    }
    await waitFor(() => expect(currentLanding()).toEqual(first));
    view.rerender(<ListDetailView route={{ ...route, landing: second }} />);
    await waitFor(() => expect(currentLanding()).toEqual(second));
    expect(screen.getByRole("link", { name: /Test Action 1/ })).toHaveAttribute(
      "aria-current",
      "true",
    );
    fireEvent.click(screen.getByRole("button", { name: "Return to selection" }));
    await waitFor(() =>
      expect(window.location.pathname).toBe(
        "/lists/research/records/actions:testAction1",
      ),
    );
    expect(new URL(window.location.href).searchParams.has("focus")).toBe(false);
    expect(apiMocks.removeSavedListItem).not.toHaveBeenCalled();
  });

  it("previews references beside the list reader while retaining selection and exact full-page links", async () => {
    history.replaceState(null, "", "/lists/research/actions%3AtestAction1");
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: "actions:testAction1",
        }}
      />,
      { wrapper: queryClientWrapper() },
    );

    fireEvent.click(await screen.findByRole("link", { name: "Nested Rule" }));

    await waitFor(() =>
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        expect.objectContaining({
          record_key: "rules:nested",
          expected_artifact_generation: "generation-a",
        }),
        expect.any(AbortSignal),
      ),
    );
    expect(
      await screen.findByRole("heading", { name: "Nested Rule" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Nested Rule" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Test Action 1/ })).toHaveAttribute(
      "aria-current",
      "true",
    );
    const fullPage = new URL(
      screen
        .getByRole("link", { name: "Open reference full page" })
        .getAttribute("href")!,
      location.origin,
    );
    expect(fullPage.pathname).toBe("/records/rules:nested");
    expect(fullPage.search).toBe("");
    fireEvent.click(screen.getByRole("button", { name: "Close reference preview" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Nested Rule" })).toBeNull(),
    );
    expect(
      await screen.findByRole("heading", { name: "Test Action 1" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("link", { name: "Nested Rule" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Close reference preview" }),
    );
    expect(
      await screen.findByRole("heading", { name: "Test Action 1" }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Nested Rule" })).toBeNull(),
    );
    expect(window.location.pathname).toBe("/lists/research/actions%3AtestAction1");
  });

  it("clears the selected URL of an unresolved member while preserving the list filter", async () => {
    history.replaceState(
      null,
      "",
      "/lists/research/records/actions:testAction1?q=action",
    );
    const unresolved = savedListDetailFixture();
    unresolved.items[0] = {
      ...unresolved.items[0],
      status: "unresolved",
      record: undefined,
    };
    apiMocks.filterSavedList.mockResolvedValue(unresolved);
    render(
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <App>
          <ListDetailView
            route={{
              slug: "research",
              selectedRecordKey: "actions:testAction1",
              query: "q=action",
            }}
          />
        </App>
      </QueryClientProvider>,
      { wrapper: ReferencePreviews },
    );
    await screen.findByText("Record unavailable in this reference collection");
    fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
    await waitFor(() => expect(window.location.pathname).toBe("/lists/research"));
    expect(new URLSearchParams(window.location.search).get("q")).toBe("action");
  });

  it.each([false, true])(
    "recovers the same selected reader when an unresolved member becomes active (filtered omission=%s)",
    async (omitWhileBlocked) => {
      const selection: RecordNavigationView = {
        ...detailFixture("actions:testAction1").selected,
        embedded_path: [{ collection: "/items", identity: { Stable: "ability-one" } }],
        spell_rank: 0,
      };
      const unresolved = savedListDetailFixture();
      unresolved.items[0] = {
        ...unresolved.items[0],
        status: "unresolved",
        record: undefined,
      };
      apiMocks.filterSavedList.mockResolvedValue(unresolved);
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      render(
        <QueryClientProvider client={client}>
          <App>
            <ListDetailView
              route={{
                slug: "research",
                selectedRecordKey: "actions:testAction1",
                selection,
              }}
            />
          </App>
        </QueryClientProvider>,
        { wrapper: ReferencePreviews },
      );
      await screen.findByText("Record unavailable in this reference collection");
      await waitFor(() =>
        expect(
          screen.queryByRole("heading", { name: "Test Action 1" }),
        ).not.toBeInTheDocument(),
      );
      if (omitWhileBlocked) {
        apiMocks.filterSavedList.mockResolvedValue({ ...unresolved, items: [] });
        await act(() => client.invalidateQueries({ queryKey: ["saved-list"] }));
        expect(
          screen.queryByRole("heading", { name: "Test Action 1" }),
        ).not.toBeInTheDocument();
      }
      apiMocks.filterSavedList.mockResolvedValue(savedListDetailFixture());
      await act(() => client.invalidateQueries({ queryKey: ["saved-list"] }));
      expect(
        await screen.findByRole("heading", { name: "Test Action 1" }),
      ).toBeVisible();
      expect(screen.getByRole("link", { name: /Test Action 1/ })).toHaveAttribute(
        "aria-current",
        "true",
      );
      expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
        expect.objectContaining({
          record_key: "actions:testAction1",
          embedded_path: selection.embedded_path,
          spell_rank: 0,
        }),
        expect.any(AbortSignal),
      );
    },
  );

  it("replaces an unreadable list link with empty Search without requesting broader list data", async () => {
    const query = "?filter=2.obsolete&q=Action&sort=name_asc";
    history.replaceState(
      null,
      "",
      "/lists/research/records/actions:testAction1" + query,
    );
    const length = history.length;
    apiMocks.filterSavedList.mockImplementation(
      async (_listRef: string, request: { sort?: ResultSort }) => ({
        ...savedListDetailFixture(),
        sort: request.sort ?? { kind: "saved_order" },
      }),
    );
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: "actions:testAction1",
          query,
        }}
      />,
      { wrapper: queryClientWrapper() },
    );
    await waitFor(() => expect(window.location.pathname).toBe("/search"));
    expect(window.location.search).toBe("");
    expect(history.state).toMatchObject({
      atlasFilterResetNotice: true,
      atlasSearchReset: expect.any(String),
    });
    expect(history.length).toBe(length);
    expect(apiMocks.filterSavedList).not.toHaveBeenCalled();
    expect(apiMocks.getRecordDetail).not.toHaveBeenCalled();
    expect(apiMocks.reorderSavedListItem).not.toHaveBeenCalled();
  });

  it.each(["click", "Space"])(
    "keeps the current preview mounted until a %s selection is ready",
    async (input) => {
      history.replaceState(null, "", "/lists/research/records/actions:testAction1");
      apiMocks.filterSavedList.mockResolvedValue(twoItemList());
      const read = deferred<RecordDetailView>();
      apiMocks.getRecordDetail.mockImplementation(
        ({ record_key: key }: { record_key: string }) =>
          key === "actions:testAction2"
            ? read.promise
            : Promise.resolve(recordDetailFixture(key)),
      );
      const frames: boolean[] = [];
      render(
        <Profiler
          id="list"
          onRender={() =>
            frames.push(
              Boolean(screen.queryByRole("heading", { name: /Test Action [12]/ })),
            )
          }
        >
          <ListDetailView
            route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
          />
        </Profiler>,
        { wrapper: queryClientWrapper() },
      );
      const original = await screen.findByRole("heading", { name: "Test Action 1" });
      frames.length = 0;
      const link = screen.getByRole("link", { name: /Test Action 2/ });
      if (input === "click") fireEvent.click(link);
      else fireEvent.keyDown(link, { key: " " });
      await waitFor(() =>
        expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
          {
            record_key: "actions:testAction2",
            embedded_path: [],
            fields: [],
            passage: null,
            source_fingerprint: null,
            include_build_choices: true,
          },
          expect.any(AbortSignal),
        ),
      );
      expect(original).toBeVisible();
      expect(window.location.pathname).toBe(
        "/lists/research/records/actions:testAction1",
      );
      await act(async () =>
        read.resolve(detailFixture("actions:testAction2", "Test Action 2")),
      );
      expect(
        await screen.findByRole("heading", { name: "Test Action 2" }),
      ).toBeVisible();
      await waitFor(() =>
        expect(window.location.pathname).toBe(
          "/lists/research/records/actions:testAction2",
        ),
      );
      expect(frames.length).toBeGreaterThan(0);
      expect(frames.every(Boolean)).toBe(true);
    },
  );

  it("keeps selection failure and cancellation reachable in narrow results", async () => {
    vi.mocked(Grid.useBreakpoint).mockReturnValue({ lg: false });
    apiMocks.getRecordDetail.mockRejectedValue(new Error("Read failed"));
    render(<ListDetailView route={{ slug: "research", selectedRecordKey: null }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("link", { name: /Test Action 1/ }));
    expect(await screen.findByText("Could not load Test Action 1")).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Retry loading Test Action 1" }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Cancel selection" }));
    expect(screen.queryByText("Could not load Test Action 1")).not.toBeInTheDocument();
    expect(screen.getByText("1 record")).toBeVisible();
  });

  it("retains the current preview and note draft when selection fails, then retries in place", async () => {
    history.replaceState(null, "", "/lists/research/records/actions:testAction1");
    apiMocks.filterSavedList.mockResolvedValue(twoItemList());
    apiMocks.getRecordDetail.mockImplementation(
      ({ record_key: key }: { record_key: string }) =>
        key === "actions:testAction2"
          ? Promise.reject(new Error("Read failed"))
          : Promise.resolve(recordDetailFixture(key)),
    );
    render(
      <ListDetailView
        route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
      />,
      { wrapper: queryClientWrapper() },
    );
    const original = await screen.findByRole("heading", { name: "Test Action 1" });
    fireEvent.click(await screen.findByRole("button", { name: "Add note" }));
    replaceMarkdown(
      screen.getByRole("textbox", { name: "Note" }),
      "Unfinished first note",
    );
    fireEvent.click(screen.getByRole("link", { name: /Test Action 2/ }));
    expect(await screen.findByText("Could not load Test Action 2")).toBeVisible();
    expect(original).toBeVisible();
    expect(markdownSource(screen.getByRole("textbox", { name: "Note" }))).toBe(
      "Unfinished first note",
    );
    expect(window.location.pathname).toBe(
      "/lists/research/records/actions:testAction1",
    );
    apiMocks.getRecordDetail.mockResolvedValue(
      detailFixture("actions:testAction2", "Test Action 2"),
    );
    fireEvent.click(
      screen.getByRole("button", { name: "Retry loading Test Action 2" }),
    );
    expect(await screen.findByRole("heading", { name: "Test Action 2" })).toBeVisible();
    expect(screen.queryByText("Could not load Test Action 2")).not.toBeInTheDocument();
  });

  it("keeps the footer populated on every commit when selecting entries before their note refresh completes", async () => {
    const list = savedListDetailFixture();
    list.items = [
      "actions:testAction1",
      "actions:testAction2",
      "actions:testAction3",
    ].map((record_key, index) => ({
      ...list.items[0],
      record_key,
      record: summaryFixture(record_key, `Test Action ${index + 1}`),
      note: index === 2 ? undefined : "Shared preparation note",
      snapshot: { title: `Test Action ${index + 1}` },
    }));
    list.list.item_count = list.items.length;
    apiMocks.filterSavedList.mockResolvedValue(list);
    apiMocks.getSavedListItemNote.mockImplementation(() => new Promise(() => {}));
    const frames: string[] = [];
    const pane = (recordKey: string) => (
      <Profiler
        id="list"
        onRender={() => {
          frames.push(
            screen.queryByRole("region", { name: "List entry note" })?.textContent ??
              "missing",
          );
        }}
      >
        <ListDetailView route={{ slug: "research", selectedRecordKey: recordKey }} />
      </Profiler>
    );
    const view = render(pane("actions:testAction1"), { wrapper: queryClientWrapper() });
    expect(await screen.findByText("Shared preparation note")).toBeVisible();
    frames.length = 0;
    view.rerender(pane("actions:testAction2"));
    await waitFor(() =>
      expect(apiMocks.getSavedListItemNote).toHaveBeenCalledWith(
        "list_research",
        "actions:testAction2",
      ),
    );
    expect(frames.length).toBeGreaterThan(0);
    expect(frames.every((text) => text.includes("Shared preparation note"))).toBe(true);
    expect(screen.getByRole("button", { name: "Edit" })).toBeVisible();
    view.rerender(pane("actions:testAction3"));
    expect(screen.queryByText("Shared preparation note")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add note" }));
    expect(markdownSource(screen.getByRole("textbox", { name: "Note" }))).toBe("");
  });

  it("keeps temporary order in list URLs and native links without enabling reorder writes", async () => {
    const sortableList = twoItemList();
    apiMocks.filterSavedList.mockImplementation(
      async (_listRef: string, request: { sort?: ResultSort }) => ({
        ...sortableList,
        sort: request.sort ?? { kind: "saved_order" },
      }),
    );
    const route = {
      kind: "list" as const,
      slug: "research",
      selectedRecordKey: "actions:testAction1",
      query: "?sort=level_desc",
    };
    const view = render(<ListDetailView route={route} />, {
      wrapper: queryClientWrapper(),
    });
    await screen.findByRole("heading", { name: "Test Action 1" });
    fireEvent.click(await screen.findByRole("button", { name: "Add note" }));
    const note = screen.getByRole("textbox", { name: "Note" });
    replaceMarkdown(note, "Keep this unsaved note");
    expect(apiMocks.filterSavedList).toHaveBeenCalledWith(
      expect.any(String),
      expect.objectContaining({
        sort: {
          kind: "attributes",
          rules: [{ field: "level", direction: "desc" }],
        } satisfies ResultSort,
      }),
      expect.any(AbortSignal),
    );
    expect(screen.getByRole("link", { name: /Test Action 1/ })).toHaveAttribute(
      "href",
      "/lists/research/records/actions:testAction1?sort=level_desc",
    );
    expect(screen.queryByRole("button", { name: "Reorder Test Action 1" })).toBeNull();
    expect(apiMocks.reorderSavedListItem).not.toHaveBeenCalled();
    view.rerender(<ListDetailView route={{ ...route, query: "?sort=saved_order" }} />);
    await screen.findByRole("button", { name: "Reorder Test Action 1" });
    expect(screen.getByRole("textbox", { name: "Note" })).toBe(note);
    expect(markdownSource(note)).toBe("Keep this unsaved note");
    expect(apiMocks.reorderSavedListItem).not.toHaveBeenCalled();
    expect(apiMocks.updateSavedListItemNote).not.toHaveBeenCalled();
  });

  it("preserves selected membership and nested reading while filters hide the selected member", async () => {
    history.replaceState(null, "", "/lists/research/records/actions:testAction1");
    apiMocks.filterSavedList.mockImplementation(
      async (_listRef: string, request: { query?: string }) => ({
        ...savedListDetailFixture(),
        items: request.query ? [] : savedListDetailFixture().items,
      }),
    );
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: "actions:testAction1",
        }}
      />,
      { wrapper: queryClientWrapper() },
    );
    const listTitle = `${savedListDetailFixture().list.name} · Atlas`;
    await waitFor(() => expect(document.title).toBe(listTitle));
    fireEvent.click(await screen.findByRole("link", { name: "Nested Rule" }));
    await screen.findByRole("heading", { name: "Nested Rule" });
    expect(document.title).toBe(listTitle);
    const input = screen.getByRole("searchbox", { name: "Search this list" });
    fireEvent.change(input, { target: { value: "no matching records" } });
    fireEvent.keyDown(input, { key: "Enter", code: "Enter" });
    expect(
      await screen.findByText("No saved records match these filters"),
    ).toBeVisible();
    expect(screen.getByRole("heading", { name: "Nested Rule" })).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Close reference preview" }));
    expect(await screen.findByRole("heading", { name: "Test Action 1" })).toBeVisible();
    expect(apiMocks.removeSavedListItem).not.toHaveBeenCalled();
    expect(apiMocks.filterSavedList).toHaveBeenLastCalledWith(
      "list_research",
      { query: "no matching records" },
      expect.any(AbortSignal),
    );
    fireEvent.change(input, { target: { value: "" } });
    await waitFor(() =>
      expect(apiMocks.filterSavedList).toHaveBeenLastCalledWith(
        "list_research",
        {},
        expect.any(AbortSignal),
      ),
    );
    expect(await screen.findByRole("link", { name: /Test Action 1/ })).toBeVisible();
  });

  it("searches within a saved list through the filter route", async () => {
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: null,
        }}
      />,
      { wrapper: queryClientWrapper() },
    );

    await waitFor(() =>
      expect(apiMocks.filterSavedList).toHaveBeenCalledWith(
        "research",
        {
          filter: undefined,
        },
        expect.any(AbortSignal),
      ),
    );
    const search = await screen.findByRole("searchbox", { name: "Search this list" });
    fireEvent.change(search, {
      target: { value: "Test Action 2" },
    });
    fireEvent.keyDown(search, { key: "Enter", keyCode: 13 });

    await waitFor(() =>
      expect(apiMocks.filterSavedList).toHaveBeenCalledWith(
        "list_research",
        {
          query: "Test Action 2",
          filter: undefined,
        },
        expect.any(AbortSignal),
      ),
    );
  });

  it.each(["Renamed Research!", "🌙"])(
    "edits list metadata to %s while preserving its URL",
    async (name) => {
      history.replaceState(null, "", "/lists/research");
      apiMocks.updateSavedList.mockResolvedValueOnce({
        list: { ...savedListDetailFixture().list, name, description: "Updated prep" },
      });
      const beforeEdit = window.location.href;
      render(
        <ListSettingsFixture
          route={{
            slug: "research",
          }}
        />,
        { wrapper: queryClientWrapper() },
      );

      expect(await screen.findByDisplayValue("Research")).toBeInTheDocument();
      expect(screen.queryByLabelText("Slug")).not.toBeInTheDocument();

      fireEvent.change(screen.getByLabelText("Name"), {
        target: { value: name },
      });
      replaceMarkdown(screen.getByLabelText("Description"), "Updated prep");
      fireEvent.click(screen.getByRole("button", { name: "Save" }));

      await waitFor(() =>
        expect(apiMocks.updateSavedList).toHaveBeenCalledWith("list_research", {
          name: { expected: "Research", value: name },
          description: {
            expected: savedListDetailFixture().list.description ?? null,
            value: "Updated prep",
          },
        }),
      );
      await waitFor(() =>
        expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull(),
      );
      expect(window.location.href).toBe(beforeEdit);
    },
  );

  it("retains the confirmed list heading and refresh outcome across read retries", async () => {
    const detail = savedListDetailFixture();
    const list = { ...detail.list, archived: true };
    apiMocks.updateSavedList.mockImplementationOnce(async () => {
      apiMocks.filterSavedList
        .mockRejectedValueOnce(new Error("Refresh failed"))
        .mockRejectedValueOnce(new AtlasConnectionError(false, new Error("Offline")))
        .mockResolvedValue({ ...detail, list });
      return { list };
    });
    render(
      <ListDetailView
        route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
      />,
      { wrapper: queryClientWrapper() },
    );
    fireEvent.click(await screen.findByRole("button", { name: "List actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Archive list" }));
    const message = "Saved, but this list could not refresh";
    await screen.findByText(message);
    expect(screen.getByText("Archived")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Retry list" }));
    await waitFor(() =>
      expect(screen.getByText(message)).toHaveAttribute("role", "status"),
    );
    fireEvent.click(screen.getByRole("button", { name: "Retry list" }));
    await waitFor(() => expect(screen.queryByText(message)).toBeNull());
    expect(apiMocks.updateSavedList).toHaveBeenCalledExactlyOnceWith("list_research", {
      archived: { expected: false, value: true },
    });
    expect(screen.getByText("Archived")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Test Action 1" })).toBeVisible();
  });

  it("archives and restores the open list with the same selected record and note draft", async () => {
    const detail = savedListDetailFixture();
    apiMocks.updateSavedList.mockImplementation(async (_key, { archived }) => {
      const list = { ...detail.list, archived: archived.value };
      apiMocks.filterSavedList.mockResolvedValue({ ...detail, list });
      return { list };
    });
    render(
      <ListDetailView
        route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
      />,
      { wrapper: queryClientWrapper() },
    );
    fireEvent.click(await screen.findByRole("button", { name: "Add note" }));
    replaceMarkdown(screen.getByRole("textbox", { name: "Note" }), "My draft");

    for (const archived of [true, false]) {
      const menu = screen.getByRole("button", { name: "List actions" });
      fireEvent.click(menu);
      fireEvent.click(
        await screen.findByRole("menuitem", {
          name: archived ? "Archive list" : "Restore list",
        }),
      );
      await waitFor(() =>
        expect(apiMocks.updateSavedList).toHaveBeenLastCalledWith("list_research", {
          archived: { expected: !archived, value: archived },
        }),
      );
      await waitFor(() => expect(!!screen.queryByText("Archived")).toBe(archived));
      await waitFor(() => expect(menu).toHaveFocus());
      expect(screen.getByRole("heading", { name: "Test Action 1" })).toBeVisible();
      expect(markdownSource(screen.getByRole("textbox", { name: "Note" }))).toBe(
        "My draft",
      );
    }
    expect(apiMocks.updateSavedList).toHaveBeenCalledTimes(2);
    expect(apiMocks.updateSavedListItemNote).not.toHaveBeenCalled();
  });

  it("keeps the mounted list and note when another list claims the old slug", async () => {
    const wrapper = queryClientWrapper();
    const mounted = render(
      <ListDetailView
        route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
      />,
      { wrapper },
    );
    fireEvent.click(await screen.findByRole("button", { name: "Add note" }));
    replaceMarkdown(
      screen.getByRole("textbox", { name: "Note" }),
      "My original list note",
    );

    const original = savedListDetailFixture();
    apiMocks.filterSavedList.mockImplementation(async (listRef: string) =>
      listRef === original.list.list_key
        ? {
            ...original,
            list: { ...original.list, slug: "renamed", name: "Renamed Research" },
          }
        : {
            ...original,
            list: {
              ...original.list,
              list_key: "list_other",
              name: "Replacement list",
            },
            items: original.items.map((item) => ({
              ...item,
              note: "Replacement note",
            })),
          },
    );
    const search = screen.getByRole("searchbox", { name: "Search this list" });
    fireEvent.change(search, { target: { value: "New search" } });
    fireEvent.keyDown(search, { key: "Enter", code: "Enter" });
    expect(
      await screen.findByRole("heading", { name: "Renamed Research" }),
    ).toBeVisible();
    expect(apiMocks.filterSavedList).toHaveBeenLastCalledWith(
      "list_research",
      expect.objectContaining({ query: "New search" }),
      expect.any(AbortSignal),
    );
    expect(screen.queryByText("Replacement list")).not.toBeInTheDocument();
    expect(markdownSource(screen.getByRole("textbox", { name: "Note" }))).toBe(
      "My original list note",
    );
    apiMocks.updateSavedListItemNote.mockResolvedValueOnce({
      list_key: "list_research",
      slug: "renamed",
      record_key: "actions:testAction1",
      title: "Test Action 1",
      note: "My original list note",
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.updateSavedListItemNote).toHaveBeenCalledExactlyOnceWith(
        "list_research",
        "actions:testAction1",
        {
          note: { expected: null, value: "My original list note" },
        },
      ),
    );
    await waitFor(() =>
      expect(screen.queryByRole("textbox", { name: "Note" })).toBeNull(),
    );
    mounted.unmount();
    render(<ListDetailView route={{ slug: "research", selectedRecordKey: null }} />, {
      wrapper,
    });
    expect(screen.queryByRole("heading", { name: "Research" })).toBeNull();
    expect(
      await screen.findByRole("heading", { name: "Replacement list" }),
    ).toBeVisible();
  });

  it("resolves the settings slug fresh before binding the form to a list", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const old = savedListDetailFixture();
    client.setQueryData(["saved-list-header", "research"], old.list);
    const replacement = {
      ...old,
      list: { ...old.list, list_key: "list_other", name: "Replacement list" },
    };
    apiMocks.getSavedListHeader.mockResolvedValue(replacement.list);
    render(<ListSettingsFixture route={{ slug: "research" }} />, {
      wrapper: queryClientWrapper(client),
    });
    expect(screen.queryByDisplayValue("Research")).not.toBeInTheDocument();
    expect(await screen.findByDisplayValue("Replacement list")).toBeVisible();
    apiMocks.getSavedListHeader.mockClear();
    await act(async () =>
      client.invalidateQueries({ queryKey: ["saved-list-header", "list_other"] }),
    );
    expect(apiMocks.getSavedListHeader).toHaveBeenCalledWith("list_other");
  });

  it("keeps a dirty setting's original value through refresh and reviews a conflict by key", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<ListSettingsFixture route={{ slug: "research" }} />, {
      wrapper: queryClientWrapper(client),
    });
    expect(await screen.findByDisplayValue("Research")).toBeVisible();
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "My name" } });

    const fixture = savedListDetailFixture();
    const fresh = {
      ...fixture,
      list: {
        ...fixture.list,
        name: "Saved name",
        description: "Saved description",
        slug: "renamed",
      },
    };
    apiMocks.getSavedListHeader.mockResolvedValue(fresh.list);
    await act(async () => {
      client.setQueryData(["saved-list-header", "list_research"], fresh.list);
    });
    await waitFor(() =>
      expect(markdownSource(screen.getByLabelText("Description"))).toBe(
        "Saved description",
      ),
    );
    expect(screen.getByLabelText("Name")).toHaveValue("My name");
    replaceMarkdown(screen.getByLabelText("Description"), "");

    apiMocks.updateSavedList.mockRejectedValueOnce(
      new AtlasApiError(409, "Conflict", {
        code: "saved_edit_conflict",
        message: "Conflict",
        details: { fields: ["name"] },
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const keep = await screen.findByRole("button", { name: "Keep mine for Name" });
    const request = {
      name: { expected: "Research", value: "My name" },
      description: { expected: "Saved description", value: null },
    };
    expect(apiMocks.updateSavedList).toHaveBeenCalledExactlyOnceWith(
      "list_research",
      request,
    );
    expect(apiMocks.getSavedListHeader).toHaveBeenLastCalledWith("list_research");
    const review = screen.getByRole("group", { name: "Name" });
    expect(review).toHaveTextContent("Saved name");
    expect(review).toHaveTextContent("My name");
    expect(
      screen.queryByRole("button", { name: "Keep mine for Description" }),
    ).toBeNull();
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();

    fireEvent.click(keep);
    expect(apiMocks.updateSavedList).toHaveBeenCalledTimes(1);
    expect(screen.getByLabelText("Name")).toHaveFocus();
    expect(markdownSource(screen.getByLabelText("Description"))).toBe("");
    apiMocks.updateSavedList.mockResolvedValueOnce({
      list: { ...fresh.list, name: "My name" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => {
      expect(apiMocks.updateSavedList).toHaveBeenLastCalledWith("list_research", {
        ...request,
        name: { expected: "Saved name", value: "My name" },
      });
      expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull();
    });
  });

  it.each([{ lg: true }, { lg: false }])(
    "keeps the removed entry's note draft visible at breakpoint %o",
    async ({ lg }) => {
      vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg });
      history.replaceState(null, "", "/lists/research/records/actions:testAction1");
      const view = render(
        <ListDetailView
          route={{ slug: "research", selectedRecordKey: "actions:testAction1" }}
        />,
        { wrapper: queryClientWrapper() },
      );
      fireEvent.click(await screen.findByRole("button", { name: "Add note" }));
      replaceMarkdown(screen.getByRole("textbox", { name: "Note" }), "A draft to keep");
      apiMocks.removeSavedListItem.mockImplementationOnce(async () => {
        apiMocks.getSavedListItemNote.mockRejectedValue(
          new AtlasApiError(404, "Missing item", {
            code: "saved_list_item_not_found",
            message: "Missing item",
          }),
        );
        apiMocks.filterSavedList.mockResolvedValue({
          ...savedListDetailFixture(),
          items: [],
        });
        return {
          list_key: "list_research",
          slug: "research",
          record_key: "actions:testAction1",
          outcome: "removed",
        };
      });
      if (!lg) fireEvent.click(screen.getByRole("button", { name: "Results" }));
      fireEvent.click(screen.getByRole("button", { name: "Remove Test Action 1" }));
      fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
      await waitFor(() => expect(window.location.pathname).toBe("/lists/research"));
      view.rerender(
        <ListDetailView route={{ slug: "research", selectedRecordKey: null }} />,
      );

      expect(await screen.findByText("Item removed from this list")).toBeVisible();
      expect(markdownSource(screen.getByRole("textbox", { name: "Note" }))).toBe(
        "A draft to keep",
      );
      expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
      expect(screen.queryByRole("heading", { name: "Test Action 1" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Discard draft" }));
      expect(screen.queryByRole("textbox", { name: "Note" })).toBeNull();
      expect(apiMocks.updateSavedListItemNote).not.toHaveBeenCalled();
    },
  );

  it("deletes a list only after confirming in the editor", async () => {
    render(
      <ListSettingsFixture
        route={{
          slug: "research",
        }}
      />,
      { wrapper: queryClientWrapper() },
    );

    await screen.findByDisplayValue("Research");
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(apiMocks.deleteSavedList).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Delete list" }));

    await waitFor(() =>
      expect(apiMocks.deleteSavedList).toHaveBeenCalledWith("list_research"),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull(),
    );
  });

  it("returns to the saved-lists index using a native parent link without a duplicate switcher", async () => {
    history.replaceState(null, "", "/lists/research");
    render(<ListDetailView route={{ slug: "research", selectedRecordKey: null }} />, {
      wrapper: queryClientWrapper(),
    });
    const parent = await screen.findByRole("link", { name: "Saved lists" });
    expect(parent).toHaveAttribute("href", "/lists");
    expect(screen.queryByRole("combobox", { name: "Selected list" })).toBeNull();
    fireEvent.click(parent);
    await waitFor(() => expect(window.location.pathname).toBe("/lists"));
  });

  it("adds records in the shared preview picker, retaining reader, search and candidate through pending failure and retry", async () => {
    history.replaceState(null, "", "/lists/research/records/actions:testAction1");
    const write = deferred<never>();
    apiMocks.addSavedListItem.mockReturnValueOnce(write.promise);
    render(
      <ListDetailView
        route={{
          slug: "research",
          selectedRecordKey: "actions:testAction1",
        }}
      />,
      { wrapper: queryClientWrapper() },
    );
    await screen.findByRole("heading", { name: "Test Action 1" });
    fireEvent.click(screen.getByRole("button", { name: "Add records" }));
    const dialog = await screen.findByRole("dialog");
    const nested = await within(dialog).findByRole("link", { name: /Nested Rule/ });
    fireEvent.click(await within(dialog).findByRole("link", { name: /Test Action 1/ }));
    await within(dialog).findByRole("heading", { name: "Test Action 1" });
    const input = within(dialog).getByRole("searchbox", { name: "Search records" });
    fireEvent.change(input, { target: { value: "Unsubmitted search" } });
    const add = within(dialog).getByRole("button", { name: "Add" });
    fireEvent.click(add);
    fireEvent.click(add);
    await waitFor(() =>
      expect(apiMocks.addSavedListItem).toHaveBeenCalledExactlyOnceWith(
        "list_research",
        { record_ref: "actions:testAction1" },
      ),
    );
    expect(add).toBeDisabled();
    expect(input).toHaveValue("Unsubmitted search");
    await act(async () => write.reject(new Error("Add rejected")));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Record could not be added",
    );
    expect(add).toBeEnabled();
    fireEvent.click(add);
    expect(await within(dialog).findByText("Added to list.")).toBeVisible();
    expect(apiMocks.addSavedListItem).toHaveBeenCalledTimes(2);
    expect(apiMocks.addSavedListItem).toHaveBeenNthCalledWith(2, "list_research", {
      record_ref: "actions:testAction1",
    });
    expect(screen.getByRole("dialog")).toBeVisible();
    expect(input).toHaveValue("Unsubmitted search");
    expect(add).toBeDisabled();
    fireEvent.click(nested);
    await waitFor(() => expect(add).toBeEnabled());
    apiMocks.addSavedListItem.mockResolvedValueOnce({
      list_key: "list_research",
      slug: "research",
      record_key: "rules:nested",
      outcome: "already_present",
    });
    fireEvent.click(add);
    expect(await within(dialog).findByText("Already in this list.")).toBeVisible();
    expect(apiMocks.addSavedListItem).toHaveBeenLastCalledWith("list_research", {
      record_ref: "rules:nested",
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("heading", { name: "Test Action 1" })).toBeVisible();
    expect(window.location.pathname).toBe(
      "/lists/research/records/actions:testAction1",
    );
  });

  it("explains the saved-list action on keyboard focus without loading lists", async () => {
    render(
      <ConfigProvider theme={{ token: { motion: false } }}>
        <AddToRecordButton recordKey="actions:testAction1" />
      </ConfigProvider>,
      { wrapper: queryClientWrapper() },
    );
    const action = screen.getByRole("button", { name: "Add to list" });
    act(() => action.focus());
    expect(action).toHaveFocus();
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Add to list");
    expect(apiMocks.getSavedLists).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    act(() => action.blur());
    await waitFor(() => expect(screen.queryByRole("tooltip")).not.toBeInTheDocument());
  });

  it("adds the current record to a selected list", async () => {
    render(<AddToRecordButton recordKey="actions:testAction1" />, {
      wrapper: queryClientWrapper(),
    });

    fireEvent.click(screen.getByRole("button", { name: "Add to list" }));

    const selector = await screen.findByRole("combobox");
    await waitFor(() => expect(selector).toBeEnabled());
    fireEvent.mouseDown(selector);
    fireEvent.click(await screen.findByText("Research"));
    fireEvent.click(screen.getByRole("button", { name: "Add" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(apiMocks.addSavedListItem).toHaveBeenCalledExactlyOnceWith("list_research", {
      record_ref: "actions:testAction1",
    });
  });

  it("creates lists from a name without asking for a slug", async () => {
    render(<ListIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    fireEvent.click(screen.getByRole("button", { name: "New list" }));
    expect(screen.queryByLabelText("Slug")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Name"), {
      target: { value: "Boss Fight Prep!" },
    });
    expect(screen.queryByLabelText("Description")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Create list" }));

    await waitFor(() =>
      expect(apiMocks.createSavedList).toHaveBeenCalledWith({
        name: "Boss Fight Prep!",
        tags: [],
      }),
    );
    await waitFor(() =>
      expect(window.location.pathname).toBe("/lists/boss-fight-prep"),
    );
  });

  it("keeps the rename draft and other edits after an archived name conflict", async () => {
    apiMocks.updateSavedList.mockRejectedValueOnce(
      new AtlasApiError(409, "Conflict", {
        code: "saved_list_name_conflict",
        message: "Conflict",
        details: {
          list_key: "list_old",
          name: "Treasure",
          slug: "old-treasure",
          archived: true,
        },
      }),
    );
    render(<ListSettingsFixture route={{ slug: "research" }} />, {
      wrapper: queryClientWrapper(),
    });
    const name = await screen.findByRole("textbox", { name: "Name" });
    fireEvent.change(name, { target: { value: "treasure" } });
    const description = screen.getByRole("textbox", { name: "Description" });
    replaceMarkdown(description, "Next session’s finds");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("link", { name: "Treasure" })).toHaveAttribute(
      "href",
      "/lists/old-treasure",
    );
    expect(name).toHaveAccessibleDescription(
      "An archived list named “Treasure” already exists.",
    );
    expect(name).toHaveValue("treasure");
    expect(markdownSource(description)).toBe("Next session’s finds");
    apiMocks.updateSavedList.mockResolvedValueOnce({
      list: {
        ...savedListDetailFixture().list,
        name: "Treasure notes",
        description: "Next session’s finds",
      },
    });
    fireEvent.change(name, { target: { value: "Treasure notes" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.updateSavedList).toHaveBeenLastCalledWith("list_research", {
        name: { expected: "Research", value: "Treasure notes" },
        description: { expected: "Campaign prep", value: "Next session’s finds" },
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull(),
    );
  });

  it("preserves touched list fields during same-identity refresh and resets entity switches", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>
        <ConfigProvider theme={{ token: { motion: false } }}>{children}</ConfigProvider>
      </QueryClientProvider>
    );
    const { rerender } = render(<ListSettingsFixture route={{ slug: "research" }} />, {
      wrapper,
    });
    const name = await screen.findByLabelText("Name");
    fireEvent.change(name, { target: { value: "My list draft" } });
    const oldDetail = recordDetailQueryOptions("old");
    client
      .getQueryCache()
      .build(client, { queryKey: oldDetail.queryKey, meta: oldDetail.meta });
    client.setQueryData(oldDetail.queryKey, detailFixture("old"));
    await act(async () => retireReferenceQueries(client));
    expect(client.getQueryData(oldDetail.queryKey)).toBeUndefined();
    expect(client.getQueryData(["saved-list-header", "list_research"])).toBeDefined();
    expect(name).toHaveValue("My list draft");
    act(() =>
      client.setQueryData(["saved-list-header", "list_research"], {
        ...savedListDetailFixture().list,
        name: "Server name",
        description: "Server description",
      }),
    );
    expect(name).toHaveValue("My list draft");
    await waitFor(() =>
      expect(markdownSource(screen.getByLabelText("Description"))).toBe(
        "Server description",
      ),
    );
    apiMocks.getSavedListHeader.mockResolvedValue({
      ...savedListDetailFixture().list,
      list_key: "other-list",
      slug: "other",
      name: "Other list",
    });
    rerender(<ListSettingsFixture route={{ slug: "other" }} />);
    expect(await screen.findByLabelText("Name")).toHaveValue("Other list");
  });

  it("retries a list settings read outside the dialog and opens with fresh values", async () => {
    const initial = savedListDetailFixture();
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    client.setQueryData(["saved-list-header", "list_research"], initial.list);
    apiMocks.getSavedListHeader.mockRejectedValueOnce(new Error("List unavailable"));
    render(<ListSettingsFixture route={{ slug: "list_research" }} />, {
      wrapper: queryClientWrapper(client),
    });
    const retry = await screen.findByRole("button", { name: "Retry" });
    expect(screen.queryByRole("dialog", { name: "Edit list" })).toBeNull();
    apiMocks.getSavedListHeader.mockResolvedValue({
      ...initial.list,
      name: "Fresh list name",
    });
    fireEvent.click(retry);
    const editor = within(await screen.findByRole("dialog", { name: "Edit list" }));
    expect(editor.getByLabelText("Name")).toHaveValue("Fresh list name");
  });
});

function VocabularyProbe({
  scope,
  label,
}: {
  scope: FilterVocabularyScope;
  label: string;
}) {
  const query = useFilterVocabulary(scope, "traits", "", 0, ["retained"]);
  const values = query.data?.values;
  return (
    <output aria-label={label}>
      {JSON.stringify({
        options: values?.options.map((option) => option.value),
        selected: values?.selected_values,
        total: values?.total_values.toString(),
      })}
    </output>
  );
}

function ListDiscoveryProbe({ listRef }: { listRef: string }) {
  useSavedListFilterDiscovery(listRef, {
    ...DEFAULT_SEARCH_STATE,
    filter: {
      kind: "set_match",
      clause_id: "trait",
      field: "traits",
      op: "includes_any",
      values: ["retained"],
    },
  });
  return (
    <VocabularyProbe
      scope={{ kind: "saved_list", list_ref: listRef }}
      label={`values ${listRef}`}
    />
  );
}

function queryClientWrapper(
  queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } }),
) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <ConfigProvider theme={{ token: { motion: false } }}>
          <SearchProfileProvider>
            <RouterTestContext>
              <App>{children}</App>
            </RouterTestContext>
          </SearchProfileProvider>
        </ConfigProvider>
      </QueryClientProvider>
    );
  };
}

function savedListIndexFixture(): SavedListIndexView {
  return {
    lists: [
      {
        list_key: "list_research",
        slug: "research",
        name: "Research",
        description: "Campaign prep",
        tags: ["arc-one", "boss"],
        archived: false,
        item_count: 1,
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-02T00:00:00Z",
      },
      {
        list_key: "list_encounters",
        slug: "encounters",
        name: "Encounters",
        description: "Fight prep",
        tags: ["arc-two"],
        archived: false,
        item_count: 0,
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-03T00:00:00Z",
      },
    ],
  };
}

function savedListDetailFixture(): SavedListDetailView {
  return {
    sort: { kind: "saved_order" } as const,
    list: savedListIndexFixture().lists[0]!,
    items: [
      {
        record_key: "actions:testAction1",
        status: "active",
        snapshot: {
          title: "Test Action 1",
          kind: "rule",
        },
        record: summaryFixture("actions:testAction1", "Test Action 1"),
      },
    ],
  };
}
function twoItemList() {
  const list = savedListDetailFixture();
  list.items.push({
    ...list.items[0]!,
    record_key: "actions:testAction2",
    snapshot: { title: "Test Action 2", kind: "rule" },
    record: summaryFixture("actions:testAction2", "Test Action 2"),
  });
  list.list.item_count = list.items.length;
  return list;
}

function filterEditorFixture() {
  return editorFixture([
    fieldFixture("level", "number", "Level"),
    fieldFixture("common.rarity", "string", "Rarity"),
    fieldFixture("kind", "string", "Kind"),
    fieldFixture("common.traits", "set", "Traits"),
    fieldFixture("source.pack", "string", "Pack"),
  ]);
}

function recordDetailFixture(recordKey: string): RecordDetailView {
  return {
    ...detailFixture(
      recordKey,
      recordKey === "rules:nested" ? "Nested Rule" : "Test Action 1",
      recordKey === "rules:nested" ? undefined : "rules:nested",
    ),
    artifact_generation: "generation-a",
  };
}

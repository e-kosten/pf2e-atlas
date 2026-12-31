import { deferred } from "../../test/deferred";
import { createMemoryHistory } from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { App, ConfigProvider } from "antd";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { AtlasConnectionError } from "../../api/availability";
import { AtlasApiError } from "../../api/apiError";
import { DesktopTabContext } from "../../app/DesktopTabContext";
import { createAtlasRouter } from "../../app/router";
import { atlasRouter } from "../../test/router";
import { listsDestination } from "../../app/destinations";
import { RouterTestContext } from "../../test/router";
import type {
  SavedListIndexView,
  EncounterIndexView as EncounterIndex,
} from "../../generated/atlas";
import { ListIndexView } from "./ListIndexView";
import { EncounterIndexView } from "../encounters/EncounterIndexView";

const api = vi.hoisted(() => ({
  getSavedLists: vi.fn(),
  getEncounters: vi.fn(),
  updateEncounter: vi.fn(),
  updateSavedList: vi.fn(),
  deleteSavedList: vi.fn(),
  deleteEncounter: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));

const listIndex: SavedListIndexView = {
  lists: [
    {
      list_key: "list_castle",
      slug: "castle",
      name: "Castle Prep",
      tags: ["prep", "boss"],
      archived: false,
      item_count: 1,
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    },
    {
      list_key: "list_retired",
      slug: "retired",
      name: "Castle Retired",
      tags: ["prep", "retired"],
      archived: false,
      item_count: 1,
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    },
    {
      list_key: "list_riverside",
      slug: "riverside",
      name: "Riverside",
      tags: ["travel"],
      archived: false,
      item_count: 1,
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    },
  ],
};
const encounters: EncounterIndex = {
  encounters: [
    {
      encounter_key: "enc_current",
      tags: [],
      slug: "current",
      name: "Current Ambush",
      archived: false,
      round_duration_seconds: 6,
      round_number: 0,
      participant_count: 0,
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    },
    {
      encounter_key: "enc_old",
      tags: [],
      slug: "old",
      name: "Old Battle",
      archived: true,
      round_duration_seconds: 6,
      round_number: 0,
      participant_count: 0,
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    },
  ],
};

beforeEach(() => {
  api.getSavedLists.mockReset().mockResolvedValue(listIndex);
  api.getEncounters.mockReset().mockResolvedValue(encounters);
});

async function startAt(href: string) {
  atlasRouter.update({ history: createMemoryHistory({ initialEntries: [href] }) });
  await atlasRouter.load();
}

function mount(kind: "lists" | "encounters") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <ConfigProvider theme={{ token: { motion: false } }}>
        <RouterTestContext>
          <App>
            {kind === "lists" ? (
              <ListIndexView route={{}} />
            ) : (
              <EncounterIndexView route={{}} />
            )}
          </App>
        </RouterTestContext>
      </ConfigProvider>
    </QueryClientProvider>,
  );
}

it("isolates identical search and scroll positions between routers and directories and waits for activation", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const createTab = () =>
    createAtlasRouter(createMemoryHistory({ initialEntries: ["/lists?q=a"] }), false);
  const left = createTab();
  const right = createTab();
  await Promise.all([left.load(), right.load()]);
  function page(router: typeof left, active: boolean, kind: "lists" | "encounters") {
    const tab = {
      id: router === left ? "left" : "right",
      active,
      activation: 1,
      panel: () => document.body,
      title: vi.fn(),
      theme: vi.fn(),
      guard: () => () => {},
    };
    return (
      <QueryClientProvider client={client}>
        <DesktopTabContext.Provider value={tab}>
          <RouterTestContext router={router}>
            <App>
              {kind === "lists" ? (
                <ListIndexView route={{}} />
              ) : (
                <EncounterIndexView route={{}} />
              )}
            </App>
          </RouterTestContext>
        </DesktopTabContext.Provider>
      </QueryClientProvider>
    );
  }
  const table = () => document.querySelector<HTMLElement>(".entity-index-page__table")!;
  const first = render(page(left, true, "lists"));
  await screen.findByText("Castle Prep");
  table().scrollTop = 220;
  fireEvent.scroll(table());
  first.unmount();
  const second = render(page(right, true, "lists"));
  await screen.findByText("Castle Prep");
  expect(table().scrollTop).toBe(0);
  table().scrollTop = 110;
  fireEvent.scroll(table());
  second.unmount();
  const returning = render(page(left, false, "lists"));
  await screen.findByText("Castle Prep");
  expect(table().scrollTop).toBe(0);
  returning.rerender(page(left, true, "lists"));
  expect(table().scrollTop).toBe(220);
  returning.unmount();
  await left.navigate({ to: "/encounters", search: { q: "a" } });
  render(page(left, true, "encounters"));
  await screen.findByText("Current Ambush");
  expect(table().scrollTop).toBe(0);
});

it("restores list name and included/excluded tag filters from the URL on a fresh mount", async () => {
  await startAt("/lists?q=Castle&tag=prep&tag=travel&exclude_tag=retired");
  const first = mount("lists");
  expect(await screen.findByRole("link", { name: /^Castle Prep/ })).toBeVisible();
  expect(screen.queryByRole("link", { name: /^Castle Retired/ })).toBeNull();
  expect(screen.queryByRole("link", { name: /^Riverside/ })).toBeNull();
  expect(screen.getByRole("textbox", { name: "Search saved lists" })).toHaveValue(
    "Castle",
  );
  expect(
    screen.getByRole("button", { name: "Remove excluded retired from Tags" }),
  ).toBeVisible();
  first.unmount();
  mount("lists");
  expect(await screen.findByRole("link", { name: /^Castle Prep/ })).toBeVisible();
  expect(screen.getByRole("textbox", { name: "Search saved lists" })).toHaveValue(
    "Castle",
  );
  expect(
    screen.getByRole("button", { name: "Remove included travel from Tags" }),
  ).toBeVisible();
});

it("replaces live list filter edits and omits cleared defaults without losing the input draft", async () => {
  await startAt("/lists");
  mount("lists");
  await screen.findByText("Castle Prep");
  const length = atlasRouter.history.length;
  const input = screen.getByRole("textbox", { name: "Search saved lists" });
  fireEvent.change(input, { target: { value: " Castle " } });
  await waitFor(() => expect(atlasRouter.state.location.searchStr).toBe("?q=Castle"));
  expect(input).toHaveValue(" Castle ");
  expect(atlasRouter.history.length).toBe(length);
  expect(screen.queryByText("Riverside")).toBeNull();
  fireEvent.change(input, { target: { value: "" } });
  await waitFor(() => expect(atlasRouter.state.location.searchStr).toBe(""));
  expect(await screen.findByText("Riverside")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Edit Tags filter" }));
  fireEvent.click(
    await screen.findByRole("button", {
      name: "Tags: boss, neutral; activate to include",
    }),
  );
  await waitFor(() =>
    expect(
      new URLSearchParams(atlasRouter.state.location.searchStr).getAll("tag"),
    ).toEqual(["boss"]),
  );
  expect(atlasRouter.history.length).toBe(length);
  fireEvent.click(
    screen.getByRole("button", { name: "Remove included boss from Tags" }),
  );
  await waitFor(() => expect(atlasRouter.state.location.searchStr).toBe(""));
});

it("restores list filter state through browser Back and Forward", async () => {
  await startAt("/lists?tag=prep");
  mount("lists");
  await screen.findByText("Castle Prep");
  await act(async () => {
    await atlasRouter.navigate(listsDestination({ include: ["travel"] }));
  });
  expect(await screen.findByText("Riverside")).toBeVisible();
  expect(screen.queryByText("Castle Prep")).toBeNull();
  await act(async () => atlasRouter.history.back());
  expect(await screen.findByText("Castle Prep")).toBeVisible();
  expect(screen.queryByText("Riverside")).toBeNull();
  await act(async () => atlasRouter.history.forward());
  expect(await screen.findByText("Riverside")).toBeVisible();
});

it("restores archived encounters and pushes tab changes while omitting the Active default", async () => {
  await startAt("/encounters?view=archived");
  const first = mount("encounters");
  expect(await screen.findByText("Old Battle")).toBeVisible();
  expect(screen.getByRole("tab", { name: "Archived", selected: true })).toBeVisible();
  expect(screen.queryByText("Current Ambush")).toBeNull();
  const length = atlasRouter.history.length;
  fireEvent.click(screen.getByRole("tab", { name: "Active" }));
  expect(await screen.findByText("Current Ambush")).toBeVisible();
  expect(atlasRouter.state.location.searchStr).toBe("");
  expect(atlasRouter.history.length).toBe(length + 1);
  await act(async () => atlasRouter.history.back());
  expect(await screen.findByText("Old Battle")).toBeVisible();
  expect(atlasRouter.state.location.searchStr).toBe("?view=archived");
  first.unmount();
  mount("encounters");
  expect(await screen.findByText("Old Battle")).toBeVisible();
  await act(async () => atlasRouter.history.forward());
  expect(await screen.findByText("Current Ambush")).toBeVisible();
});

describe.each(["lists", "encounters"] as const)("%s directory", (kind) => {
  const isList = kind === "lists";
  const singular = isList ? "list" : "encounter";
  const key = isList ? "list_castle" : "enc_current";
  const read = isList ? api.getSavedLists : api.getEncounters;
  const update = isList ? api.updateSavedList : api.updateEncounter;
  const remove = isList ? api.deleteSavedList : api.deleteEncounter;
  const initial = isList ? listIndex.lists[0] : encounters.encounters[0];
  const first = { ...initial, name: "Castle", tags: ["Prep"] };
  const second = {
    ...(isList ? listIndex.lists[1] : encounters.encounters[1]),
    name: "Castle Hall",
    tags: ["prep"],
    archived: false,
  };
  const rows = (archived = false) => ({ [kind]: [{ ...first, archived }, second] });
  const menu = () => screen.findByRole("button", { name: "More actions for Castle" });
  async function choose(command: string) {
    fireEvent.click(await menu());
    fireEvent.click(
      await screen.findByRole("menuitem", { name: command + " " + singular }),
    );
  }
  beforeEach(() => {
    read.mockResolvedValue(rows());
    update.mockReset();
    remove.mockReset();
  });
  it.each(["tag", "exclude_tag"])(
    "preserves case-distinct %s values through tabs, history and reload",
    async (param) => {
      await startAt("/" + kind + "?q=Cast&" + param + "=Prep&" + param + "=prep");
      const view = mount(kind);
      const expected = param === "tag" ? "Matches 2 of 2" : "Matches 0 of 2";
      await screen.findByText(expected);
      fireEvent.click(screen.getByRole("tab", { name: "All" }));
      await waitFor(() => expect(atlasRouter.state.location.search.view).toBe("all"));
      const address = atlasRouter.state.location.href;
      const filters = new URLSearchParams(atlasRouter.state.location.searchStr);
      expect(filters.getAll(param).sort()).toEqual(["Prep", "prep"]);
      expect(filters.get("q")).toBe("Cast");
      await act(async () => atlasRouter.history.back());
      await screen.findByRole("tab", { name: "Active", selected: true });
      expect(read).toHaveBeenCalledTimes(1);
      view.unmount();
      await startAt(address);
      mount(kind);
      await screen.findByText(expected);
      fireEvent.click(
        screen.getByRole("button", {
          name:
            "Remove " + (param === "tag" ? "included" : "excluded") + " Prep from Tags",
        }),
      );
      await screen.findByText("Matches 1 of 2");
      expect(
        new URLSearchParams(atlasRouter.state.location.searchStr).getAll(param),
      ).toEqual(["prep"]);
    },
  );
  it("archives and restores by key with no editor or lost filter, and restores nearby focus", async () => {
    await startAt("/" + kind + "?q=Castle");
    mount(kind);
    update.mockImplementation(async (_key, { archived }) => {
      read.mockResolvedValue(rows(archived.value));
      return isList
        ? { list: { ...first, archived: archived.value } }
        : { encounter_key: key };
    });
    await choose("Archive");
    await screen.findByText("Matches 1 of 1");
    expect(update).toHaveBeenCalledExactlyOnceWith(key, {
      archived: { expected: false, value: true },
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "More actions for Castle Hall" }),
      ).toHaveFocus(),
    );
    fireEvent.click(screen.getByRole("tab", { name: "Archived" }));
    await choose("Restore");
    await screen.findByText("Matches 0 of 0");
    expect(update).toHaveBeenLastCalledWith(key, {
      archived: { expected: true, value: false },
    });
    await waitFor(() =>
      expect(screen.getByRole("tab", { name: /Archived$/ })).toHaveFocus(),
    );
    expect(atlasRouter.state.location.search.q).toBe("Castle");
  });
  it("leaves focus near the previous position when All reorders a saved row", async () => {
    await startAt("/" + kind + "?view=all");
    read.mockResolvedValue({ [kind]: [second, first] });
    mount(kind);
    update.mockImplementation(async () => {
      read.mockResolvedValue(rows(true));
      return isList ? { list: { ...first, archived: true } } : { encounter_key: key };
    });
    await choose("Archive");
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "More actions for Castle Hall" }),
      ).toHaveFocus(),
    );
    expect(screen.getByText("2 " + kind)).toBeVisible();
    expect(update).toHaveBeenCalledExactlyOnceWith(key, {
      archived: { expected: false, value: true },
    });
  });

  it("keeps focus in search if the user moves on during a write", async () => {
    await startAt("/" + kind);
    mount(kind);
    const delay = deferred<void>();
    update.mockImplementation(async () => {
      await delay.promise;
      read.mockResolvedValue(rows(true));
      return isList ? { list: { ...first, archived: true } } : { encounter_key: key };
    });
    await choose("Archive");
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "More actions for Castle" }),
      ).toBeDisabled(),
    );
    const search = screen.getByRole("textbox", {
      name: isList ? "Search saved lists" : "Search encounters",
    });
    search.focus();
    await act(async () => delay.resolve());
    await screen.findByText("1 active " + singular);
    await act(async () => {
      await new Promise(requestAnimationFrame);
    });
    expect(search).toHaveFocus();
  });

  it.each(["saved", "changed", "uncertain", "delete"])(
    "keeps the %s outcome through repeated refresh failures, including a shared outage",
    async (outcome) => {
      await startAt("/" + kind);
      mount(kind);
      const deleting = outcome === "delete";
      const write = deleting ? remove : update;
      write.mockImplementation(async () => {
        read
          .mockRejectedValueOnce(new Error("Refresh failed"))
          .mockRejectedValueOnce(
            new AtlasConnectionError(false, new Error("Still offline")),
          )
          .mockResolvedValue(deleting ? { [kind]: [second] } : rows(true));
        if (outcome === "changed")
          throw new AtlasApiError(409, "Changed", {
            code: "saved_edit_conflict",
            message: "Changed",
            details: { fields: ["archived"] },
          });
        if (deleting || outcome === "uncertain") throw new Error("Response lost");
        return isList ? { list: { ...first, archived: true } } : { encounter_key: key };
      });
      const message =
        outcome === "saved"
          ? "Saved, but " + kind + " could not refresh"
          : outcome === "changed"
            ? "Archive status changed and could not refresh"
            : deleting
              ? "Deletion could not be confirmed"
              : "Archive change could not be confirmed";
      await choose(deleting ? "Delete" : "Archive");
      if (deleting)
        fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
      await screen.findByText(message);
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      fireEvent.click(screen.getByRole("button", { name: "Retry " + kind }));
      await waitFor(() =>
        expect(screen.getByText(message)).toHaveAttribute("role", "status"),
      );
      fireEvent.click(screen.getByRole("button", { name: "Retry " + kind }));
      await waitFor(() => expect(screen.queryByText(message)).toBeNull());
      expect(screen.getByText("1 active " + singular)).toBeVisible();
      expect(
        screen.getByRole("button", { name: "More actions for Castle Hall" }),
      ).toBeVisible();
      if (deleting) expect(remove).toHaveBeenCalledExactlyOnceWith(key);
      else
        expect(update).toHaveBeenCalledExactlyOnceWith(key, {
          archived: { expected: false, value: true },
        });
    },
  );

  it("confirms deletion and reconciles a lost response by stable identity", async () => {
    await startAt("/" + kind);
    mount(kind);
    remove.mockImplementation(async () => {
      read.mockResolvedValue({ [kind]: [second] });
      throw new Error("Response lost");
    });
    await choose("Delete");
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(remove).not.toHaveBeenCalled();
    await choose("Delete");
    fireEvent.click(await screen.findByRole("button", { name: "Delete" }));
    await screen.findByText("1 active " + singular);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(remove).toHaveBeenCalledExactlyOnceWith(key);
    expect(
      screen.getByRole("button", { name: "More actions for Castle Hall" }),
    ).toBeVisible();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

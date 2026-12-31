import { deferred } from "../../test/deferred";
import { renderWithAtlas as render } from "../../test/render";
import {
  DesktopTabContext,
  type DesktopTabRuntime,
  type TabCloseGuard,
} from "../../app/DesktopTabContext";
import {
  markdownSource,
  replaceMarkdown,
  selectMarkdown,
} from "../../test/markdownEditor";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { App, ConfigProvider } from "antd";
import type { RecordSummaryView } from "../../generated/atlas";
import { AddToRecordButton } from "./AddToRecordButton";

const api = vi.hoisted(() => ({
  getSavedLists: vi.fn(),
  getSavedListItemNote: vi.fn(),
  getEncounters: vi.fn(),
  compareEncounterAddition: vi.fn(),
  getCreatureAdditionContext: vi.fn(),
  createSavedList: vi.fn(),
  createEncounterWithAddition: vi.fn(),
  previewDraftEncounterAddition: vi.fn(),
  addSavedListItem: vi.fn(),
  addEncounterRecordParticipant: vi.fn(),
}));
vi.mock("../../api/atlasApi", async () => ({
  ...api,
  ...(await import("../../api/apiError")),
}));
const creature: RecordSummaryView = {
  record_key: "creatures:goblin",
  title: "Goblin",
  kind: "creature",
  kind_label: "Creature",
  source_type: null,
  level_label: "1",
  level: null,
  level_basis: null,
  rarity: null,
  traits: [],
  publication: null,
  pack: null,
};
const list = { list_key: "list_ambush", slug: "ambush", name: "Ambush", tags: [] };
const encounter = {
  encounter_key: "enc_ambush",
  slug: "ambush",
  name: "Ambush",
  archived: false,
  tags: [],
};
function setup(
  record = creature,
  tab: DesktopTabRuntime | null = null,
  client = new QueryClient({ defaultOptions: { queries: { retry: false } } }),
) {
  render(
    <QueryClientProvider client={client}>
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>
          <DesktopTabContext.Provider value={tab}>
            <AddToRecordButton recordKey={record.record_key} record={record} />
          </DesktopTabContext.Provider>
        </App>
      </ConfigProvider>
    </QueryClientProvider>,
  );
  const trigger = screen.getByRole("button", {
    name:
      record.kind === "creature" || record.kind === "hazard"
        ? "Add to list or encounter"
        : "Add to list",
  });
  fireEvent.click(trigger);
  return trigger;
}
beforeEach(() => {
  for (const mock of Object.values(api)) mock.mockReset();
  api.getSavedLists.mockResolvedValue({ lists: [] });
  api.getEncounters.mockResolvedValue({ encounters: [] });
  api.compareEncounterAddition.mockRejectedValue(new Error("Preview unavailable"));
  api.previewDraftEncounterAddition.mockResolvedValue({
    artifact_generation: "generation",
    projected: {
      opposition: [{ name: "Goblin" }],
      party_size: null,
      party_level: null,
    },
  });
  api.getCreatureAdditionContext.mockResolvedValue({
    record_key: creature.record_key,
    artifact_generation: "generation",
    adjustment: "normal",
    has_scenario_uses: false,
  });
});
it("clears a stale list selection without losing the note or reselecting on restore", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const other = { ...list, list_key: "other", name: "Cavern", slug: "cavern" };
  api.getSavedLists.mockResolvedValue({ lists: [list, other] });
  api.addSavedListItem.mockResolvedValue({ ...other, outcome: "added" });
  setup(creature, null, client);
  const picker = screen.getByRole("combobox", { name: "Saved list" });
  await waitFor(() => expect(picker).toBeEnabled());
  fireEvent.mouseDown(picker);
  fireEvent.click(await screen.findByText(list.name));
  fireEvent.click(screen.getByRole("button", { name: "Add a note" }));
  const note = screen.getByRole("textbox", { name: "Note" });
  replaceMarkdown(note, "Keep the goblin");
  const add = screen.getByRole("button", { name: "Add" });
  expect(add).toBeEnabled();

  const refresh = async () =>
    act(async () => {
      await client.invalidateQueries({ queryKey: ["saved-lists"] });
    });
  api.getSavedLists.mockRejectedValueOnce(new Error("Read failed"));
  await refresh();
  expect(await screen.findByText("Saved lists could not refresh")).toBeVisible();
  expect(add).toBeEnabled();

  api.getSavedLists.mockResolvedValueOnce({ lists: [other] });
  await refresh();
  await waitFor(() => expect(add).toBeDisabled());
  expect(picker).toBeEnabled();
  fireEvent.submit(picker.closest("form")!);
  await refresh();
  await waitFor(() =>
    expect(client.getQueryData(["saved-lists"])).toEqual({ lists: [list, other] }),
  );
  expect(add).toBeDisabled();
  expect(markdownSource(note)).toBe("Keep the goblin");
  expect(api.addSavedListItem).not.toHaveBeenCalled();
  fireEvent.mouseDown(picker);
  fireEvent.click(await screen.findByText("Cavern"));
  fireEvent.click(add);
  await waitFor(() =>
    expect(api.addSavedListItem).toHaveBeenCalledExactlyOnceWith(other.list_key, {
      record_ref: creature.record_key,
      note: "Keep the goblin",
    }),
  );
});

it("offers archived encounter labels for list creation", async () => {
  api.getEncounters.mockResolvedValue({
    encounters: [{ ...encounter, archived: true, tags: ["Expedition"] }],
  });
  api.createSavedList.mockResolvedValue({ list, attachment: { outcome: "added" } });
  setup();
  expect(screen.queryByRole("combobox", { name: "Tags" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  const tags = screen.getByRole("combobox", { name: "Tags" });
  await waitFor(() =>
    expect(screen.getByRole("textbox", { name: "New list name" })).toHaveFocus(),
  );
  fireEvent.mouseDown(tags);
  fireEvent.change(tags, { target: { value: "Exp" } });
  fireEvent.click(
    await screen.findByText("Expedition", { selector: ":not([role=option])" }),
  );
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: list.name },
  });
  fireEvent.click(screen.getByRole("button", { name: "Create & add" }));
  await waitFor(() =>
    expect(api.createSavedList).toHaveBeenCalledExactlyOnceWith({
      name: list.name,
      first_item: { record_ref: creature.record_key },
      tags: ["Expedition"],
    }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});

it("asks before leaving a tagged draft and never carries it between kinds", async () => {
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  const tags = screen.getByRole("combobox", { name: "Tags" });
  fireEvent.change(tags, { target: { value: "City," } });
  expect(await screen.findByText("City")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  fireEvent.click(await screen.findByRole("button", { name: "Keep editing" }));
  const switchKind = screen.getByRole("tab", { name: "Encounters" });
  fireEvent.click(switchKind);
  const dialog = await screen.findByRole("dialog", {
    name: "Discard new list details?",
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(dialog).not.toBeInTheDocument());
  expect(screen.getByText("City")).toBeVisible();
  fireEvent.click(switchKind);
  fireEvent.click(await screen.findByRole("button", { name: "Discard" }));
  fireEvent.click(await screen.findByRole("button", { name: "New encounter" }));
  expect(screen.getByRole("combobox", { name: "Tags" })).toBeEnabled();
  expect(screen.queryByText("City")).toBeNull();
});

it("removes an archived encounter from an open destination picker", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  api.getEncounters.mockResolvedValue({ encounters: [encounter] });
  setup(creature, null, client);
  fireEvent.click(screen.getByRole("tab", { name: "Encounters" }));
  const picker = screen.getByRole("combobox", { name: "Encounter" });
  await waitFor(() => expect(picker).toBeEnabled());
  fireEvent.mouseDown(picker);
  fireEvent.change(picker, { target: { value: "Ambush" } });
  fireEvent.click(await screen.findByText("Ambush"));
  await waitFor(() =>
    expect(api.compareEncounterAddition).toHaveBeenCalledWith(
      encounter.encounter_key,
      expect.objectContaining({
        addition: expect.objectContaining({ record_ref: creature.record_key }),
      }),
      expect.any(AbortSignal),
    ),
  );
  await act(async () => {
    client.setQueryData(["encounters"], {
      encounters: [{ ...encounter, archived: true }],
    });
  });
  expect(
    await screen.findByText(
      "No active encounters. Create an encounter to add this record.",
    ),
  ).toBeVisible();
  expect(picker).toBeDisabled();
  expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();
});

it("creates and adds to a list in one submission, preserving the browsing location and returning focus", async () => {
  api.createSavedList.mockResolvedValue({ list, attachment: { outcome: "added" } });
  api.addSavedListItem.mockResolvedValue({
    list_key: list.list_key,
    slug: list.slug,
    outcome: "added",
  });
  const location = window.location.href;
  const trigger = setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  const name = screen.getByRole("textbox", { name: "New list name" });
  await waitFor(() => expect(name).toHaveFocus());
  fireEvent.change(name, { target: { value: "森林" } });
  fireEvent.click(screen.getByRole("button", { name: "Create & add" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.createSavedList).toHaveBeenCalledExactlyOnceWith({
    name: "森林",
    tags: [],
    first_item: { record_ref: creature.record_key },
  });
  expect(api.addSavedListItem).not.toHaveBeenCalled();
  expect(window.location.href).toBe(location);
  expect(trigger).toHaveFocus();
  const feedback = await screen.findByRole("alert");
  expect(feedback).toHaveTextContent("Added to Ambush");
  expect(feedback).toHaveStyle({ pointerEvents: "none" });
  const destination = within(feedback).getByRole("link", { name: "Ambush" });
  expect(destination).toHaveStyle({ pointerEvents: "auto" });
  expect(destination).toHaveAttribute("href", "/lists/ambush");
  expect(fireEvent.click(destination, { ctrlKey: true })).toBe(true);
  expect(window.location.href).toBe(location);
});
it("retains the reviewed creation request across a lost response and retries it unchanged", async () => {
  api.createEncounterWithAddition
    .mockRejectedValueOnce(new Error("Disconnected"))
    .mockResolvedValueOnce({ encounter_key: encounter.encounter_key, available: true });
  const trigger = setup();
  fireEvent.click(screen.getByRole("tab", { name: "Encounters" }));
  fireEvent.click(screen.getByRole("button", { name: "New encounter" }));
  const name = screen.getByRole("textbox", { name: "New encounter name" });
  fireEvent.change(name, { target: { value: "Ambush" } });
  const submit = screen.getByRole("button", { name: "Create & add" });
  await waitFor(() => expect(submit).toBeEnabled());
  expect(screen.getByText("1 × Goblin")).toBeVisible();
  const tags = screen.getByRole("combobox", { name: "Tags" });
  fireEvent.change(tags, { target: { value: "Prep,prep," } });
  expect(await screen.findByText("Prep")).toBeVisible();
  expect(api.previewDraftEncounterAddition).toHaveBeenCalledOnce();
  fireEvent.click(submit);
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Encounter creation could not be confirmed",
  );
  const first = structuredClone(api.createEncounterWithAddition.mock.calls[0]);
  expect(name).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(trigger);
  fireEvent.click(screen.getByRole("button", { name: "Retry to confirm" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.createEncounterWithAddition).toHaveBeenCalledTimes(2);
  expect(api.createEncounterWithAddition.mock.calls[1]).toEqual(first);
  expect(api.createEncounterWithAddition).toHaveBeenCalledWith({
    name: "Ambush",
    tags: ["Prep"],
    expected_artifact_generation: "generation",
    addition: {
      request_id: expect.any(String),
      record_ref: creature.record_key,
      quantity: 1,
    },
  });
  expect(api.addEncounterRecordParticipant).not.toHaveBeenCalled();
  fireEvent.click(trigger);
  expect(screen.queryByRole("button", { name: "Retry to confirm" })).toBeNull();
  expect(screen.getByRole("tab", { name: "Lists" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
});

it("refreshes existing choices after an uncertain create so the same list can be selected", async () => {
  const later = { ...list, list_key: "list_second", name: "Cavern", slug: "cavern" };
  let committed = false;
  const held = deferred<void>();
  api.getSavedLists.mockImplementation(async (archived) => {
    if (committed) return { lists: [list, later] };
    if (archived) await held.promise;
    return { lists: [list] };
  });
  api.createSavedList.mockImplementation(async () => {
    committed = true;
    throw new Error("Lost response");
  });
  const { AtlasApiError } = await import("../../api/apiError");
  api.getSavedListItemNote
    .mockRejectedValueOnce(new Error("Disconnected"))
    .mockRejectedValueOnce(
      new AtlasApiError(404, "Missing", {
        code: "saved_list_item_not_found",
        message: "Missing",
      }),
    );
  api.addSavedListItem.mockResolvedValue({ ...later, outcome: "added" });
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: later.name },
  });
  fireEvent.click(screen.getByRole("button", { name: "Create & add" }));
  expect(await screen.findByText("List creation could not be confirmed")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Check list directory" }));
  await screen.findByText(/Couldn’t check whether/);
  expect(api.getSavedLists).toHaveBeenCalledWith(true);
  await act(async () => {
    held.resolve();
    await held.promise;
  });
  expect(
    screen.getByRole("button", { name: "Create another list & add" }),
  ).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Check list directory" }));
  await screen.findByText(/Record not in this list/);
  expect(api.getSavedListItemNote).toHaveBeenCalledWith(
    later.list_key,
    creature.record_key,
  );
  expect(api.addSavedListItem).not.toHaveBeenCalled();
  expect(await screen.findByRole("link", { name: "Cavern (cavern)" })).toHaveAttribute(
    "href",
    "/lists/cavern",
  );
  fireEvent.click(screen.getByRole("button", { name: "Choose existing list" }));
  const picker = screen.getByRole("combobox", { name: "Saved list" });
  fireEvent.mouseDown(picker);
  fireEvent.change(picker, { target: { value: later.name } });
  fireEvent.click(await screen.findByText(later.name, { exact: true }));
  fireEvent.click(screen.getByRole("button", { name: /^Add$/ }));
  await waitFor(() =>
    expect(api.addSavedListItem).toHaveBeenCalledWith(later.list_key, {
      record_ref: creature.record_key,
    }),
  );
  expect(api.createSavedList).toHaveBeenCalledOnce();
});
it("checks the exact destination after losing the response to an existing list addition", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  api.getSavedLists.mockResolvedValue({ lists: [list] });
  const detailKey = ["saved-list", list.slug, "page-1"];
  client.setQueryData(detailKey, { list, items: [] });
  api.addSavedListItem.mockRejectedValueOnce(new Error("Response lost"));
  api.getSavedListItemNote.mockResolvedValue({
    list_key: list.list_key,
    record_key: creature.record_key,
  });
  setup(creature, null, client);
  const picker = screen.getByRole("combobox", { name: "Saved list" });
  await waitFor(() => expect(picker).toBeEnabled());
  fireEvent.mouseDown(picker);
  fireEvent.click(await screen.findByText(list.name));
  const add = screen.getByRole("button", { name: "Add" });
  fireEvent.click(add);
  await screen.findByText("List addition could not be confirmed");
  expect(add).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Check list directory" }));
  await screen.findByText(/Record already in this list/);
  expect(client.getQueryState(detailKey)?.isInvalidated).toBe(true);
  expect(api.getSavedListItemNote).toHaveBeenCalledWith(
    list.list_key,
    creature.record_key,
  );
  expect(api.addSavedListItem).toHaveBeenCalledOnce();
});

function failFirstAttachment() {
  api.createSavedList.mockResolvedValue({
    list,
    attachment: {
      outcome: "failed",
      error: { code: "setup_required", message: "Disconnected" },
    },
  });
}

it("reuses the new list after its record attachment fails", async () => {
  failFirstAttachment();
  api.addSavedListItem.mockResolvedValueOnce({ ...list, outcome: "added" });
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: list.name },
  });
  fireEvent.click(screen.getByRole("button", { name: "Create & add" }));
  expect(await screen.findByText(/Ambush was created/)).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: /^Add$/ }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  const item = { record_ref: creature.record_key };
  expect(api.createSavedList).toHaveBeenCalledExactlyOnceWith({
    name: list.name,
    tags: [],
    first_item: item,
  });
  expect(api.addSavedListItem).toHaveBeenCalledExactlyOnceWith(list.list_key, item);
});

it("starts the next new list without the saved tags after an attachment failure", async () => {
  failFirstAttachment();
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: list.name },
  });
  fireEvent.change(screen.getByRole("combobox", { name: "Tags" }), {
    target: { value: "Prep," },
  });
  fireEvent.click(screen.getByRole("button", { name: "Create & add" }));
  expect(await screen.findByText(/Ambush was created/)).toBeVisible();
  expect(api.createSavedList).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ tags: ["Prep"] }),
  );
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  expect(screen.getByRole("textbox", { name: "New list name" })).toHaveValue("");
  expect(screen.getByRole("combobox", { name: "Tags" })).toBeEnabled();
  expect(screen.queryByText("Prep")).toBeNull();
});

it("cannot submit a stale hazard quantity while its replacement preview is pending", async () => {
  const pending = deferred<unknown>();
  const preview = {
    artifact_generation: "g",
    projected: { opposition: [{ name: "Rune" }], party_level: null, party_size: null },
  };
  api.previewDraftEncounterAddition
    .mockResolvedValueOnce(preview)
    .mockReturnValueOnce(pending.promise);
  setup({ ...creature, kind: "hazard" });
  expectBothDestinations();
  fireEvent.click(screen.getByRole("tab", { name: "Encounters" }));
  fireEvent.click(screen.getByRole("button", { name: "New encounter" }));
  expect(await screen.findByText("1 × Rune")).toBeVisible();
  const name = screen.getByRole("textbox", { name: "New encounter name" });
  fireEvent.change(name, { target: { value: "Runes" } });
  fireEvent.change(screen.getByRole("spinbutton", { name: "Quantity" }), {
    target: { value: "2" },
  });
  const submit = screen.getByRole("button", { name: "Create & add" });
  await waitFor(() => expect(submit).toBeDisabled());
  expect(screen.queryByText("1 × Rune")).toBeNull();
  await waitFor(() =>
    expect(api.previewDraftEncounterAddition).toHaveBeenCalledTimes(2),
  );
  expect(api.previewDraftEncounterAddition).toHaveBeenLastCalledWith(
    expect.objectContaining({ quantity: 2 }),
    expect.any(AbortSignal),
  );
  await act(async () => {
    fireEvent.submit(name.closest("form")!);
  });
  expect(api.createEncounterWithAddition).not.toHaveBeenCalled();
  await act(async () =>
    pending.resolve({
      ...preview,
      projected: { ...preview.projected, opposition: [{ name: "2 × Rune" }] },
    }),
  );
  expect(await screen.findByText("2 × Rune")).toBeVisible();
  expect(submit).toBeEnabled();
  fireEvent.change(name, { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(api.createEncounterWithAddition).not.toHaveBeenCalled();
});
it("guards a pending create-and-add against repeat submissions and dismissal", async () => {
  const pending = deferred<unknown>();
  api.createSavedList.mockReturnValue(pending.promise);
  api.addSavedListItem.mockResolvedValue({
    list_key: list.list_key,
    slug: list.slug,
    outcome: "added",
  });
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  const name = screen.getByRole("textbox", { name: "New list name" });
  fireEvent.change(name, { target: { value: "Ambush" } });
  fireEvent.submit(name.closest("form")!);
  fireEvent.submit(name.closest("form")!);
  await waitFor(() => expect(api.createSavedList).toHaveBeenCalledOnce());
  expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Close" })).toBeDisabled();
  expect(screen.getByRole("tab", { name: "Encounters" })).toHaveAttribute(
    "aria-disabled",
    "true",
  );
  fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  expect(screen.getByRole("dialog")).toBeVisible();
  await act(async () => pending.resolve({ list, attachment: { outcome: "added" } }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(api.addSavedListItem).not.toHaveBeenCalled();
});
it.each(["spell", "equipment", "action"])(
  "offers only lists for a %s, including the action tooltip",
  async (kind) => {
    const trigger = setup({ ...creature, kind, record_key: `${kind}:example` });
    expect(trigger).toHaveAccessibleName("Add to list");
    expect(screen.getByRole("dialog", { name: "Add to list" })).toBeVisible();
    expect(screen.queryByRole("tab", { name: "Encounters" })).toBeNull();
    expect(
      screen.queryByText("Only creatures and hazards can be added to encounters."),
    ).toBeNull();
    expect(screen.getByRole("button", { name: "New list" })).toBeEnabled();
    expect(api.getEncounters).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(trigger).toHaveFocus());
    fireEvent.pointerOver(trigger, { pointerType: "mouse", clientX: 12 });
    expect(await screen.findByRole("tooltip")).toHaveTextContent(/^Add to list$/);
  },
);
function expectBothDestinations() {
  expect(screen.getByRole("tab", { name: "Lists" })).toBeVisible();
  expect(screen.getByRole("tab", { name: "Encounters" })).toBeVisible();
}

it("blocks adding a creature while its adjustment lookup is unavailable and lets the user retry", async () => {
  api.getCreatureAdditionContext.mockRejectedValueOnce(new Error("Disconnected"));
  setup();
  expectBothDestinations();
  fireEvent.click(screen.getByRole("tab", { name: "Encounters" }));
  fireEvent.click(screen.getByRole("button", { name: "New encounter" }));
  expect(await screen.findByText("Creature adjustment could not load")).toBeVisible();
  expect(screen.getByText("Unavailable")).toBeVisible();
  expect(api.previewDraftEncounterAddition).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Create & add" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: /^Retry$/ }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Create & add" })).toBeEnabled(),
  );
  expect(screen.getByText("Normal", { exact: true })).toBeVisible();
});

it("protects an unsaved new list name when its empty note is expanded", async () => {
  const guards = new Set<TabCloseGuard>();
  setup(creature, {
    id: "tab",
    active: true,
    activation: 0,
    panel: () => document.body,
    title: vi.fn(),
    theme: vi.fn(),
    guard: (guard) => {
      guards.add(guard);
      return () => guards.delete(guard);
    },
  });
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: "Expedition" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Add a note" }));
  fireEvent.click(screen.getByRole("button", { name: "Expand editor" }));
  expect([...guards].map((guard) => guard())).toContain("dirty");
  fireEvent.click(screen.getByRole("button", { name: "Collapse editor" }));
  expect([...guards].map((guard) => guard())).toContain("dirty");
});
it("resizes the same note editor and returns to the destination without submitting", async () => {
  setup();
  fireEvent.click(screen.getByRole("button", { name: "New list" }));
  fireEvent.change(screen.getByRole("textbox", { name: "New list name" }), {
    target: { value: "Expedition" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Add a note" }));
  const note = screen.getByRole("textbox", { name: "Note" });
  replaceMarkdown(note, "Keep a map");
  selectMarkdown(note, 7, 10);
  const expand = screen.getByRole("button", { name: "Expand editor" });
  fireEvent.click(expand);
  const document = screen.getByRole("dialog", { name: "List entry note" });
  expect(within(document).getByRole("textbox", { name: "Note" })).toBe(note);
  expect(within(document).queryByRole("button", { name: "Create & add" })).toBeNull();
  fireEvent.submit(note.closest("form")!);
  fireEvent.click(within(document).getByRole("button", { name: "Bold" }));
  expect(markdownSource(note)).toBe("Keep a **map**");
  fireEvent.click(within(document).getByRole("button", { name: "Undo" }));
  expect(markdownSource(note)).toBe("Keep a map");
  fireEvent.click(within(document).getByRole("radio", { name: "Preview" }));
  fireEvent.keyDown(document, { key: "Escape" });
  expect(expand).toHaveFocus();
  expect(screen.getByRole("region", { name: "Markdown preview" })).toHaveTextContent(
    "Keep a map",
  );
  expect(screen.getByRole("textbox", { name: "New list name" })).toHaveValue(
    "Expedition",
  );
  fireEvent.click(expand);
  fireEvent.click(screen.getByRole("button", { name: "Collapse editor" }));
  expect(expand).toHaveFocus();
  expect(api.createSavedList).not.toHaveBeenCalled();
  expect(api.addSavedListItem).not.toHaveBeenCalled();
});
type Dismissal = "Escape" | "backdrop" | "Cancel" | "Close";

function dismiss(dialog: HTMLElement, via: Dismissal) {
  if (via === "Escape") {
    fireEvent.keyDown(dialog, { key: "Escape" });
  } else if (via === "backdrop") {
    const backdrop = dialog.closest(".ant-modal-wrap")!;
    fireEvent.mouseDown(backdrop);
    fireEvent.click(backdrop);
  } else {
    fireEvent.click(within(dialog).getByRole("button", { name: via }));
  }
}

const dismissals = ["Escape", "backdrop", "Cancel", "Close"] as const;

it.each(dismissals)("closes an empty add form via %s", async (via) => {
  setup();
  dismiss(screen.getByRole("dialog", { name: "Add to…" }), via);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.queryByText("Discard this draft?")).not.toBeInTheDocument();
});

it.each(dismissals)("asks before discarding a list note via %s", async (via) => {
  const opener = setup();
  const dialog = screen.getByRole("dialog", { name: "Add to…" });
  const note = "A note with enough detail to keep.\nSecond line.";
  expect(within(dialog).queryByRole("textbox", { name: "Note" })).toBeNull();
  fireEvent.click(within(dialog).getByRole("button", { name: "Add a note" }));
  const field = within(dialog).getByRole("textbox", { name: "Note" });
  expect(field).toHaveFocus();
  replaceMarkdown(field, note);
  fireEvent.click(within(dialog).getByRole("button", { name: "Hide note" }));
  expect(
    within(dialog).getByRole("button", { name: "Edit note (included)" }),
  ).toBeVisible();
  fireEvent.click(within(dialog).getByRole("tab", { name: "Encounters" }));
  fireEvent.click(within(dialog).getByRole("tab", { name: "Lists" }));
  fireEvent.click(within(dialog).getByRole("button", { name: "Edit note (included)" }));
  expect(markdownSource(within(dialog).getByRole("textbox", { name: "Note" }))).toBe(
    note,
  );

  dismiss(dialog, via);
  expect(screen.getAllByRole("dialog")).toEqual([dialog]);
  const keep = within(dialog).getByRole("button", { name: "Keep editing" });
  expect(keep).toHaveFocus();
  if (via === "Escape") dismiss(dialog, "Escape");
  else fireEvent.click(keep);
  expect(markdownSource(within(dialog).getByRole("textbox", { name: "Note" }))).toBe(
    note,
  );

  dismiss(dialog, via);
  fireEvent.click(within(dialog).getByRole("button", { name: "Discard" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(opener);
  expect(screen.getByRole("button", { name: "Add a note" })).toBeVisible();
});

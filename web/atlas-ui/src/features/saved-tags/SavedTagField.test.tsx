import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { App, ConfigProvider } from "antd";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { AtlasApiError } from "../../api/apiError";
import { normalizeTags, savedTagOptions, sameTags } from "../../shared/savedTags";
import { CreateEncounterModal, EditEncounterForm } from "../encounters/EncounterModals";
import { CreateListModal } from "../lists/CreateListModal";

const api = vi.hoisted(() => ({
  getSavedLists: vi.fn(),
  getEncounters: vi.fn(),
  createEncounter: vi.fn(),
  createSavedList: vi.fn(),
}));
vi.mock("../../api/atlasApi", () => api);
const encounter = {
  encounter_key: "enc_1",
  name: "Ambush",
  slug: "ambush",
  round_duration_seconds: 6,
  created_at: "now",
  updated_at: "now",
  archived: true,
  tags: ["Prep", "Cavern"],
};
const list = {
  list_key: "list_1",
  name: "Places",
  slug: "places",
  archived: true,
  tags: ["City", "Prep"],
};

beforeEach(() => {
  for (const mock of Object.values(api)) mock.mockReset();
  api.getSavedLists.mockResolvedValue({ lists: [list] });
  api.getEncounters.mockResolvedValue({ encounters: [encounter] });
  api.createEncounter.mockResolvedValue({ encounter });
  api.createSavedList.mockResolvedValue({ list });
});
function setup(ui: ReactNode) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  render(
    <QueryClientProvider client={client}>
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>{ui}</App>
      </ConfigProvider>
    </QueryClientProvider>,
  );
  return client;
}
function field() {
  return screen.getByRole("combobox", { name: "Tags" });
}
function enterTag(value: string) {
  fireEvent.change(field(), { target: { value: value + "," } });
}

it("keeps individual saved spellings while sorting drafts independently", () => {
  const original = ["Prep", "Cavern"];
  expect(sameTags(["Cavern", "Prep"], original)).toBe(true);
  expect(sameTags(["Cavern", "prep"], original)).toBe(false);
  expect(sameTags(["Prep"], original)).toBe(false);
  expect(original).toEqual(["Prep", "Cavern"]);
  expect(normalizeTags([" Prep ", "prep", " ", "Cavern"])).toEqual(["Cavern", "Prep"]);
  expect(savedTagOptions([{ tags: ["Prep", "prep"] }, encounter, list])).toEqual([
    "Cavern",
    "City",
    "Prep",
    "prep",
  ]);
});

it.each(["encounter", "list"])(
  "saves the %s with an archived label from the other directory",
  async (kind) => {
    const onCreated = vi.fn();
    const isList = kind === "list";
    const Create = isList ? CreateListModal : CreateEncounterModal;
    const label = isList ? "Cavern" : "City";
    setup(<Create open onCancel={vi.fn()} onCreated={onCreated} />);
    fireEvent.change(screen.getByRole("textbox", { name: "Name" }), {
      target: { value: "Places" },
    });
    const input = field();
    expect(input).toHaveAttribute("autocomplete", "off");
    expect(input).toHaveAttribute("autocorrect", "off");
    fireEvent.mouseDown(input);
    fireEvent.change(input, { target: { value: label.slice(0, 2).toLowerCase() } });
    fireEvent.click(
      await screen.findByText(label, { selector: ":not([role=option])" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Create " + kind }));
    await waitFor(() => expect(onCreated).toHaveBeenCalledOnce());
    expect(api.getSavedLists).toHaveBeenCalledWith(true);
    const create = isList ? api.createSavedList : api.createEncounter;
    expect(create).toHaveBeenCalledExactlyOnceWith({ name: "Places", tags: [label] });
  },
);

it("preserves free entry and available suggestions while retrying only the failed source", async () => {
  api.getSavedLists.mockRejectedValueOnce(new Error("failed"));
  const client = setup(
    <CreateEncounterModal open onCancel={vi.fn()} onCreated={vi.fn()} />,
  );
  expect(await screen.findByText(/Tag suggestions could not load/)).toBeVisible();
  enterTag("Harbor");
  fireEvent.mouseDown(field());
  expect(
    await screen.findByText("Cavern", { selector: ":not([role=option])" }),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await waitFor(() =>
    expect(screen.queryByText(/Tag suggestions could not load/)).toBeNull(),
  );
  expect(api.getSavedLists).toHaveBeenCalledTimes(2);
  expect(api.getEncounters).toHaveBeenCalledOnce();
  fireEvent.change(field(), { target: { value: "Ci" } });
  expect(
    await screen.findByText("City", { selector: ":not([role=option])" }),
  ).toBeInTheDocument();
  api.getSavedLists.mockResolvedValue({ lists: [] });
  await act(async () => {
    await client.invalidateQueries({ queryKey: ["saved-lists"] });
  });
  await waitFor(() =>
    expect(screen.queryByText("City", { selector: ":not([role=option])" })).toBeNull(),
  );
  expect(field()).toHaveValue("Ci");
  expect(screen.getByText("Harbor")).toBeVisible();
});

it("captures the exact expected tags, reviews a conflict, and keeps unrelated edits", async () => {
  const save = vi
    .fn()
    .mockRejectedValueOnce(
      new AtlasApiError(409, "Conflict", {
        code: "saved_edit_conflict",
        message: "Conflict",
        details: { fields: ["tags"] },
      }),
    )
    .mockResolvedValue(undefined);
  const refresh = vi
    .fn()
    .mockResolvedValue({ encounter: { ...encounter, tags: ["Session"] } });
  setup(
    <EditEncounterForm
      encounter={encounter}
      encounterNote={undefined}
      onSave={save}
      onRefreshConflict={refresh}
    />,
  );
  const name = screen.getByRole("textbox", { name: "Name" });
  fireEvent.change(name, { target: { value: "Other" } });
  enterTag("Night");
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  const keep = await screen.findByRole("button", { name: "Keep mine for Tags" });
  const values = ["Cavern", "Night", "Prep"];
  expect(save).toHaveBeenCalledWith({
    name: { expected: "Ambush", value: "Other" },
    tags: { expected: ["Prep", "Cavern"], value: values },
  });
  expect(screen.getByRole("group", { name: "Tags" })).toHaveTextContent(
    "Saved: Session",
  );
  expect(screen.getByRole("group", { name: "Tags" })).toHaveTextContent(
    "Your draft: Cavern, Night, Prep",
  );
  fireEvent.click(keep);
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(save).toHaveBeenLastCalledWith({
      name: { expected: "Ambush", value: "Other" },
      tags: { expected: ["Session"], value: values },
    }),
  );
});

it("clears all encounter tags without submitting unrelated changes", async () => {
  const save = vi.fn().mockResolvedValue(undefined);
  setup(
    <EditEncounterForm
      encounter={encounter}
      encounterNote={undefined}
      onSave={save}
      onRefreshConflict={vi.fn()}
    />,
  );
  for (const _tag of encounter.tags) {
    fireEvent.keyDown(field(), { key: "Backspace", keyCode: 8 });
    fireEvent.keyUp(field(), { key: "Backspace", keyCode: 8 });
  }
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(save).toHaveBeenCalledExactlyOnceWith({
      tags: { expected: ["Prep", "Cavern"], value: [] },
    }),
  );
});

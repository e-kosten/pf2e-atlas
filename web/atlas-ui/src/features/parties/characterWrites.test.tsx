import { deferred } from "../../test/deferred";
import { AtlasConnectionError } from "../../api/availability";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { App, ConfigProvider } from "antd";
import type { ReactNode } from "react";
import { AtlasApiError } from "../../api/apiError";
import type { CharacterSheetView } from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { cacheParty } from "./useParties";
import { CharacterEditor } from "./CharacterEditor";
import { refreshCharacters } from "./characterQueries";
import { CharacterPicker } from "./CharacterPicker";
import { EncounterPcAdd } from "./EncounterPcAdd";
import { PathbuilderImport } from "./PathbuilderImport";
const api = vi.hoisted(() => ({
  createCharacter: vi.fn(),
  getParties: vi.fn(),
  getParty: vi.fn(),
  getCharacters: vi.fn(),
  getEncounterRevision: vi.fn(),
  addEncounterCharacter: vi.fn(),
  previewPathbuilderPc: vi.fn(),
  savePathbuilderPc: vi.fn(),
  updateParty: vi.fn(),
}));

const emptyPreviewSheet = {
  name: "Aster",
  level: 7,
  has_additional_details: false,
  status: {},
  sections: [],
} satisfies CharacterSheetView;

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));
function setup() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>
        <ConfigProvider theme={{ token: { motion: false } }}>
          <RouterTestContext>
            <App>{children}</App>
          </RouterTestContext>
        </ConfigProvider>
      </QueryClientProvider>
    );
  }
  return { client, wrapper: Wrapper };
}
beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  api.getParties.mockResolvedValue({ parties: [] });
});
afterEach(cleanup);

it("keeps a newer character when a late party edit returns the same roster revision", async () => {
  const { client } = setup();
  const key = ["parties", "roster", "party"];
  const member = {
    character_key: "pc",
    name: "Aster",
    character_revision: 4,
    imported: false,
  };
  const roster = {
    party_key: "party",
    name: "New group",
    revision: 2,
    members: [member],
  };
  client.setQueryData(key, roster);
  await cacheParty(client, {
    ...roster,
    members: [{ ...member, name: "Old name", character_revision: 3 }],
  });
  expect(client.getQueryData(key)).toEqual(roster);
  expect(client.getQueryState(key)?.isInvalidated).toBe(true);
});

it.each([
  { name: "character", headerKey: ["character", "pc"] },
  {
    name: "encounter PC",
    headerKey: ["pc-reference", "encounter", "e", "participant", 4],
  },
])(
  "waits for the $name revision before refetching saved character children",
  async ({ headerKey }) => {
    const { client, wrapper } = setup();
    const updated = deferred<number>();
    const readHeader = vi
      .fn<() => Promise<number>>()
      .mockResolvedValueOnce(1)
      .mockReturnValueOnce(updated.promise);
    const readSheet = vi.fn(async (revision: number) => revision);
    const readDetails = vi.fn(async (revision: number) => revision);

    function Reader() {
      const revision = useQuery({ queryKey: headerKey, queryFn: readHeader }).data;
      const sheet = useQuery({
        queryKey: ["character-sheet", "pc", revision],
        queryFn: () => readSheet(revision!),
        enabled: revision !== undefined,
      });
      const details = useQuery({
        queryKey: ["character-import-details", "pc", revision],
        queryFn: () => readDetails(revision!),
        enabled: revision !== undefined,
      });
      return (
        <div>
          Sheet {sheet.data}, details {details.data}
        </div>
      );
    }

    render(<Reader />, { wrapper });
    await screen.findByText("Sheet 1, details 1");
    const refresh = refreshCharacters(client);
    try {
      await waitFor(() => expect(readHeader).toHaveBeenCalledTimes(2));
      expect(screen.getByText("Sheet 1, details 1")).toBeVisible();
      expect(readSheet.mock.calls).toEqual([[1]]);
      expect(readDetails.mock.calls).toEqual([[1]]);
    } finally {
      updated.resolve(2);
      await refresh;
    }
    await screen.findByText("Sheet 2, details 2");
    expect(readSheet.mock.calls).toEqual([[1], [2]]);
    expect(readDetails.mock.calls).toEqual([[1], [2]]);
  },
);

it("reviews the latest party revision without discarding an inline character draft", async () => {
  api.createCharacter
    .mockRejectedValueOnce(new AtlasApiError(409, "Party changed"))
    .mockResolvedValue({ character_key: "pc-new", available: true });
  api.getParty.mockResolvedValue({
    party_key: "party",
    name: "Current group",
    revision: 5,
    members: [],
  });
  const saved = vi.fn();
  render(
    <CharacterEditor
      inline
      party={{ party_key: "party", name: "Old group", revision: 4, members: [] }}
      onClose={vi.fn()}
      onSaved={saved}
    />,
    setup(),
  );
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "New PC" } });
  fireEvent.click(screen.getByRole("button", { name: "Add to party" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review latest changes" }));
  await screen.findByText(/Latest party Current group/);
  expect(screen.getByLabelText("Name")).toHaveValue("New PC");
  fireEvent.click(screen.getByRole("button", { name: "Add to party" }));
  await waitFor(() => expect(saved).toHaveBeenCalledWith("pc-new"));
  expect(api.createCharacter.mock.calls[0][0]).toMatchObject({
    name: "New PC",
    party: { party_key: "party", expected_revision: 4 },
  });
  expect(api.createCharacter.mock.calls[1][0]).toEqual(
    expect.objectContaining({
      name: "New PC",
      party: { party_key: "party", expected_revision: 5 },
    }),
  );
});

it("replays a manual PC addition unchanged after a lost response and refreshed encounter", async () => {
  api.addEncounterCharacter
    .mockRejectedValueOnce(new Error("Response lost"))
    .mockResolvedValue({
      encounter_key: "e",
      character_key: "c",
      participant_key: "p",
      available: true,
    });
  const context = setup();
  const view = render(
    <EncounterPcAdd encounter={{ encounterKey: "e", revision: 4 }} onClose={vi.fn()} />,
    context,
  );
  fireEvent.change(screen.getByLabelText("Name"), { target: { value: "New PC" } });
  fireEvent.click(screen.getByRole("button", { name: "Add to encounter" }));
  await screen.findByRole("button", { name: "Retry to confirm" });
  const first = structuredClone(api.addEncounterCharacter.mock.calls[0]);
  expect(first).toEqual([
    "e",
    {
      request_id: expect.any(String),
      expected_encounter_revision: 4,
      source: { kind: "manual", name: "New PC" },
    },
  ]);
  view.rerender(
    <EncounterPcAdd encounter={{ encounterKey: "e", revision: 5 }} onClose={vi.fn()} />,
  );
  expect(screen.getByLabelText("Name")).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Retry to confirm" }));
  await waitFor(() => expect(api.addEncounterCharacter).toHaveBeenCalledTimes(2));
  expect(api.addEncounterCharacter.mock.calls[1]).toEqual(first);
});

it("replays an existing character addition using its originally reviewed revisions", async () => {
  const character = {
    character_key: "c",
    name: "Aster",
    revision: 2,
    imported: false,
    parties: [],
  };
  api.getCharacters.mockResolvedValue({ characters: [character] });
  api.addEncounterCharacter
    .mockRejectedValueOnce(new Error("Response lost"))
    .mockResolvedValue({
      encounter_key: "e",
      character_key: "c",
      participant_key: "p",
      available: true,
    });
  const context = setup();
  const view = render(
    <CharacterPicker
      encounter={{ encounterKey: "e", revision: 4 }}
      onClose={vi.fn()}
    />,
    context,
  );
  const add = await screen.findByRole("button", { name: /^Add Aster/ });
  expect(
    screen.queryByRole("combobox", { name: "Filter by party" }),
  ).not.toBeInTheDocument();
  fireEvent.click(add);
  await screen.findByRole("button", { name: "Retry to confirm" });
  const first = structuredClone(api.addEncounterCharacter.mock.calls[0]);
  expect(first).toEqual([
    "e",
    {
      request_id: expect.any(String),
      expected_encounter_revision: 4,
      source: { kind: "existing", character_key: "c", expected_character_revision: 2 },
    },
  ]);
  api.getEncounterRevision.mockResolvedValue({ revision: 6 });
  context.client.setQueryData(["characters"], {
    characters: [{ ...character, revision: 3 }],
  });
  view.rerender(
    <CharacterPicker
      encounter={{ encounterKey: "e", revision: 5 }}
      onClose={vi.fn()}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Retry to confirm" }));
  await waitFor(() => expect(api.addEncounterCharacter).toHaveBeenCalledTimes(2));
  expect(api.addEncounterCharacter.mock.calls[1]).toEqual(first);
  await screen.findByText("Aster added to the encounter.");
  await waitFor(() => expect(add).toBeEnabled());
});

it("retries only the roster read after a confirmed add, then starts a new request", async () => {
  const character = {
    character_key: "c",
    name: "Aster",
    revision: 2,
    imported: false,
    parties: [],
  };
  api.getCharacters.mockResolvedValue({ characters: [character] });
  api.addEncounterCharacter.mockResolvedValue({
    encounter_key: "e",
    character_key: "c",
    participant_key: "p",
    available: true,
  });
  api.getEncounterRevision
    .mockRejectedValueOnce(
      new AtlasConnectionError(false, new Error("Roster read interrupted")),
    )
    .mockResolvedValue({ revision: 6 });
  const closed = vi.fn();
  render(
    <CharacterPicker encounter={{ encounterKey: "e", revision: 4 }} onClose={closed} />,
    setup(),
  );
  const add = await screen.findByRole("button", { name: /^Add Aster/ });
  fireEvent.click(add);
  await screen.findByText("Updated encounter could not load");
  expect(add).toBeDisabled();
  expect(api.addEncounterCharacter).toHaveBeenCalledTimes(1);
  expect(screen.getByText("Aster added to the encounter.")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await waitFor(() => expect(add).toBeEnabled());
  expect(api.addEncounterCharacter).toHaveBeenCalledTimes(1);
  fireEvent.click(add);
  await screen.findByText("Added 2 times");
  const [first, second] = api.addEncounterCharacter.mock.calls.map((call) => call[1]);
  expect(first.request_id).toEqual(expect.any(String));
  expect(second.request_id).toEqual(expect.any(String));
  expect(second.expected_encounter_revision).toBe(6);
  expect(second.request_id).not.toBe(first.request_id);
  expect(closed).not.toHaveBeenCalled();
});

it("keeps the party picker open and reviews a lost membership response without replay", async () => {
  const aster = {
    character_key: "c",
    name: "Aster",
    revision: 3,
    level: 7,
    imported: true,
    parties: [],
  };
  const bram = {
    character_key: "d",
    name: "Bram",
    revision: 8,
    level: 5,
    imported: false,
    parties: [],
  };
  const party = { party_key: "p", revision: 4, name: "Campaign", members: [] };
  const revised = {
    ...party,
    revision: 5,
    members: [{ ...aster, character_revision: aster.revision }],
  };
  api.getCharacters.mockResolvedValue({ characters: [aster, bram] });
  api.getParty.mockResolvedValue(revised);
  api.updateParty.mockRejectedValueOnce(new Error("Response lost")).mockResolvedValue({
    ...revised,
    revision: 6,
    members: [...revised.members, { ...bram, character_revision: bram.revision }],
  });
  const closed = vi.fn();
  render(<CharacterPicker party={party} onClose={closed} />, setup());
  fireEvent.click(await screen.findByRole("button", { name: /^Add Aster/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Review latest changes" }));
  await screen.findByText("Aster is in the party.");
  expect(api.updateParty).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("button", { name: /^Add Aster/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: /^Add Bram/ }));
  await screen.findByText("Bram added to Campaign.");
  expect(api.updateParty).toHaveBeenLastCalledWith("p", {
    expected_revision: 5,
    reviewed: [{ character_key: "c", expected_character_revision: 3 }],
    edit: {
      kind: "append",
      members: [{ character_key: "d", expected_character_revision: 8 }],
    },
  });
  expect(closed).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Done" })).toBeEnabled();
});

it("reviews retained rule corrections and refreshes a stale revision without losing the import", async () => {
  const ability = {
    ability_key: "counterspell",
    label: "Counterspell",
    kind: "feat",
    manual: true,
    automatic_match_available: false,
    ambiguous: false,
    record_key: "feats:prepared",
    record_title: "Counterspell (Prepared)",
  };
  const sections = [{ kind: "feat", label: "Feats", abilities: [ability] }];
  const preview = {
    name: "Aster",
    level: 7,
    artifact_generation: "generation",
    sheet: emptyPreviewSheet,
    character_revision: 2,
    previous_name: "Aster",
    previous_level: 7,
    sections,
  };
  api.previewPathbuilderPc
    .mockResolvedValueOnce(preview)
    .mockResolvedValue({ ...preview, character_revision: 3 });
  api.savePathbuilderPc
    .mockRejectedValueOnce(new AtlasApiError(409, "Character changed"))
    .mockResolvedValue({ character_key: "c", available: true });
  const saved = vi.fn();
  render(
    <PathbuilderImport
      character={{
        character_key: "c",
        character_revision: 1,
        name: "Aster",
        level: 7,
        parties: [],
        imported: true,
        sections,
      }}
      onClose={vi.fn()}
      onSaved={saved}
    />,
    setup(),
  );
  fireEvent.change(screen.getByLabelText("Pathbuilder JSON"), {
    target: { value: "{}" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await screen.findByText("1 saved link retained");
  expect(api.previewPathbuilderPc).toHaveBeenCalledWith("{}", "c");
  fireEvent.click(screen.getByRole("button", { name: "Review imported rule links" }));
  const links = await screen.findByRole("dialog", { name: "Rule links" });
  expect(screen.getByText("Counterspell (Prepared)")).toBeInTheDocument();
  fireEvent.click(within(links).getByRole("button", { name: "Close" }));
  fireEvent.click(screen.getByRole("button", { name: "Update character" }));
  fireEvent.click(await screen.findByRole("button", { name: "Review latest changes" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Update character" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Update character" }));
  await waitFor(() => expect(saved).toHaveBeenCalledWith("c"));
  expect(api.savePathbuilderPc.mock.calls[0][0].expected_character_revision).toBe(2);
  expect(api.savePathbuilderPc.mock.calls[1][0].request_id).not.toBe(
    api.savePathbuilderPc.mock.calls[0][0].request_id,
  );
  expect(api.savePathbuilderPc.mock.calls[1][0]).toEqual(
    expect.objectContaining({
      json: "{}",
      character_key: "c",
      expected_character_revision: 3,
    }),
  );
});

it("keeps importer cancellation disabled until the submitted save finishes", async () => {
  api.previewPathbuilderPc.mockResolvedValue({
    name: "Aster",
    level: 7,
    artifact_generation: "g",
    sheet: emptyPreviewSheet,
    sections: [],
  });
  const write = deferred<{ character_key: string; available: boolean }>();
  api.savePathbuilderPc.mockReturnValue(write.promise);
  const closed = vi.fn();
  render(<PathbuilderImport onClose={closed} />, setup());
  fireEvent.change(screen.getByLabelText("Pathbuilder JSON"), {
    target: { value: "{}" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  fireEvent.click(await screen.findByRole("button", { name: "Add character" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled(),
  );
  expect(screen.queryByRole("button", { name: "Close" })).not.toBeInTheDocument();
  expect(closed).not.toHaveBeenCalled();
  write.resolve({ character_key: "c", available: true });
  await waitFor(() => expect(closed).toHaveBeenCalledOnce());
});

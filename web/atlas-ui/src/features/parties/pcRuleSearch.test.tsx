import { deferred } from "../../test/deferred";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { App, ConfigProvider, Grid } from "antd";
import { AtlasApiError } from "../../api/apiError";
import { createRef, useContext, useState, type ReactNode } from "react";
import type {
  CharacterSheetResponse,
  PathbuilderPreviewView,
  PcAbilityView,
  PcReferenceView,
  RecordDetailView,
  SearchResultsPage,
} from "../../generated/atlas";
import { CharacterSheet } from "../../shared/characters/CharacterSheet";
import type { EncounterSheetHp } from "../../shared/characters/CharacterStatus";
import { SavedWritesPaused } from "../../shared/feedback/SavedWritesPaused";
import { SearchProfileContext } from "../../shared/search/SearchProfileContext";
import { detailFixture, summaryFixture } from "../../test/fixtures";
import { RouterTestContext } from "../../test/router";
import { CharacterPage } from "./CharacterPage";
import { characterKeys } from "../../shared/queries/savedQueries";
import type { CharacterAbilityView } from "../../app/routeSearch";
import { PcCharacterDrawer } from "./PcCharacterDrawer";
import { PathbuilderImport } from "./PathbuilderImport";

const api = vi.hoisted(() => ({
  getCharacter: vi.fn(),
  getCharacterSheet: vi.fn(),
  getCharacterImportDetails: vi.fn(),
  getEncounterPcReference: vi.fn(),
  setEncounterPcReference: vi.fn(),
  searchPage: vi.fn(),
  getRecordDetail: vi.fn(),
  savePcAbilityLink: vi.fn(),
  previewPathbuilderPc: vi.fn(),
  savePathbuilderPc: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));
const ability: PcAbilityView = {
  ability_key: "companion",
  label: "Mature Animal Companion",
  kind: "feat",
  ambiguous: false,
  manual: false,
  automatic_match_available: false,
};
const character: PcReferenceView = {
  character_key: "pc",
  character_revision: 4,
  name: "Simon",
  level: 7,
  imported: true,
  sections: [{ kind: "feat", label: "Feats", abilities: [ability] }],
  parties: [],
};
const recordKey = "feats:companion0000001";
const recordTitle = "Mature Animal Companion (Ranger)";
const resultName = /^Mature Animal Companion \(Ranger\)/;
function page(count = 1, query = ability.label): SearchResultsPage {
  return {
    search_content: "all",
    ranking: "score",
    search_profile: "bge-base",
    artifact_generation: "test-generation",
    sort: { kind: "relevance" },
    mode: { kind: "text_search", query, mode: "lexical" },
    coverage: null,
    result_detail: "records" as const,
    relationship_clauses: [],
    rows: count
      ? [
          {
            record: {
              ...summaryFixture(recordKey, recordTitle),
              kind: "feat",
              kind_label: "Feat",
              level: 6,
              level_label: "Level 6",
              publication: "Player Core",
              edition: "remaster",
            },
            matches: [],
            relationship_evidence: [],
          },
        ]
      : [],
    page: {
      number: 1,
      size: 10,
      count,
      total: count,
      has_more: false,
      next_page: null,
    },
  };
}
function Harness({
  client: suppliedClient,
  ready = true,
  children,
}: {
  client?: QueryClient;
  ready?: boolean;
  children?: ReactNode;
}) {
  const context = useContext(SearchProfileContext);
  const [view, setView] = useState<CharacterAbilityView | null>(null);
  const [client] = useState(
    () =>
      suppliedClient ??
      new QueryClient({
        defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
      }),
  );
  return (
    <QueryClientProvider client={client}>
      <ConfigProvider theme={{ token: { motion: false } }}>
        <RouterTestContext>
          <SearchProfileContext.Provider
            value={{ ...context, keywordSearch: ready, loading: !ready }}
          >
            <App>
              {children ?? (
                <CharacterPage
                  characterKey="pc"
                  navigation={{
                    view,
                    canReturnToReview: true,
                    open: setView,
                    back: () => setView({ kind: "links" }),
                    close: () => setView(null),
                  }}
                />
              )}
            </App>
          </SearchProfileContext.Provider>
        </RouterTestContext>
      </ConfigProvider>
    </QueryClientProvider>
  );
}
beforeEach(() => {
  for (const mock of Object.values(api)) mock.mockReset();
  api.getCharacter.mockResolvedValue(character);
  api.getCharacterSheet.mockResolvedValue({
    character_key: character.character_key,
    character_revision: character.character_revision,
    sheet: {
      name: character.name,
      level: character.level,
      has_additional_details: false,
      sections: [],
      status: {},
    },
  });
  api.getEncounterPcReference.mockResolvedValue({ reference: character });
  api.getRecordDetail.mockResolvedValue(detailFixture(recordKey, recordTitle));
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("offers first import for an abilities-only character after the sheet has loaded", async () => {
  const sheet = deferred<CharacterSheetResponse>();
  api.getCharacterSheet.mockReturnValueOnce(sheet.promise).mockResolvedValueOnce({
    character_key: character.character_key,
    character_revision: character.character_revision,
  });
  const view = render(
    <SavedWritesPaused.Provider value={false}>
      <Harness />
    </SavedWritesPaused.Provider>,
  );
  await waitFor(() => expect(api.getCharacterSheet).toHaveBeenCalledOnce());
  const button = () =>
    screen.queryByRole("button", { name: "Import from Pathbuilder" });
  expect(button()).not.toBeInTheDocument();
  await act(async () => sheet.reject(new Error("Sheet unavailable")));
  const retry = await screen.findByRole("button", { name: "Retry" });
  expect(button()).not.toBeInTheDocument();
  fireEvent.click(retry);
  await waitFor(() => expect(button()).toBeEnabled());
  view.rerender(
    <SavedWritesPaused.Provider value>
      <Harness />
    </SavedWritesPaused.Provider>,
  );
  expect(button()).toBeDisabled();
});

it.each([
  { savedName: "Simon", savedLevel: 7, provenance: null },
  { savedName: "Alias", savedLevel: 7, provenance: "Imported as Simon" },
  { savedName: "Alias", savedLevel: 8, provenance: "Imported as Simon · Level 7" },
  { savedName: "Simon", savedLevel: undefined, provenance: "Imported level 7" },
])(
  "shows imported identity differences for $savedName at level $savedLevel",
  async ({ savedName, savedLevel, provenance }) => {
    api.getCharacter.mockResolvedValueOnce({
      ...character,
      name: savedName,
      level: savedLevel,
    });
    render(<Harness />);
    await screen.findByRole("heading", { level: 1, name: savedName });
    if (savedLevel === undefined) {
      expect(screen.queryByText(/^Level [0-9]+$/)).not.toBeInTheDocument();
    } else {
      expect(screen.getByText(`Level ${savedLevel}`, { exact: true })).toBeVisible();
    }
    await screen.findByText("No sheet details are available for this character.");
    expect(screen.queryByRole("tab", { name: "Checks" })).not.toBeInTheDocument();
    const attribution = screen.queryByText(/^Imported\b/);
    if (provenance === null) expect(attribution).not.toBeInTheDocument();
    else expect(attribution).toHaveTextContent(new RegExp(`^${provenance}$`));
  },
);

it.each([
  { replacement: ["Signal Bow", "Gatekeeper"], focus: "found row", removed: false },
  { replacement: ["Signal Bow"], focus: "found row", removed: true },
  {
    replacement: ["Signal Bow", "Gatekeeper"],
    focus: "outside control",
    removed: false,
  },
  { replacement: ["Signal Bow"], focus: "document body", removed: true },
])(
  "clears a stale Find landing after a replacement (removed $removed, prior focus $focus)",
  async ({ replacement, focus, removed }) => {
    const client = new QueryClient();
    const sheetResponse = (
      revision: number,
      weapons: string[],
    ): CharacterSheetResponse => ({
      character_key: character.character_key,
      character_revision: revision,
      sheet: {
        name: character.name,
        has_additional_details: false,
        status: {},
        sections: [
          {
            kind: "inventory",
            groups: [
              {
                kind: "weapons",
                label: "Weapons",
                rows: weapons.map((label, i) => ({
                  label,
                  occurrence_id: `weapon-${i + (removed && revision > character.character_revision ? 1 : 0)}`,
                  facts: [],
                })),
              },
            ],
          },
        ],
      },
    });
    api.getCharacterSheet.mockResolvedValueOnce(
      sheetResponse(character.character_revision, ["Gatekeeper", "Signal Bow"]),
    );
    const show = (revision: number) => (
      <Harness client={client}>
        <button type="button">Outside sheet</button>
        <div className="atlas-app">
          <div className="atlas-app__content">
            <CharacterSheet
              saved={{ ...character, character_revision: revision }}
              refreshCharacter={vi.fn()}
            />
          </div>
        </div>
      </Harness>
    );
    const view = render(show(character.character_revision));
    const find = await screen.findByRole("textbox", { name: "Find in character" });
    fireEvent.change(find, { target: { value: "Gatekeeper" } });
    fireEvent.click(screen.getByRole("button", { name: /Gatekeeper Inventory/ }));
    const target = screen.getByText("Gatekeeper");
    const marked = () => view.container.querySelector("[data-character-find-hit]");
    await waitFor(() => expect(marked()).toContainElement(target));
    await waitFor(() => expect(target).toHaveFocus());

    const update = deferred<CharacterSheetResponse>();
    api.getCharacterSheet.mockReturnValueOnce(update.promise);
    const revision = character.character_revision + 1;
    view.rerender(show(revision));
    await waitFor(() => expect(api.getCharacterSheet).toHaveBeenCalledTimes(2));
    fireEvent.change(find, { target: { value: "Signal" } });
    expect(screen.getByRole("textbox", { name: "Find in character" })).toBe(find);
    expect(marked()).toContainElement(target);
    expect(target).toHaveFocus();
    const elsewhere = screen.getByRole("button", { name: "Outside sheet" });
    if (focus === "outside control") elsewhere.focus();
    if (focus === "document body") {
      await act(async () => target.blur());
      expect(document.body).toHaveFocus();
      expect(marked()).toContainElement(target);
    }

    await act(async () => update.resolve(sheetResponse(revision, replacement)));
    await waitFor(() => expect(marked()).toBeNull());
    expect(find).toHaveValue("Signal");
    const expectedFocus =
      focus === "document body"
        ? document.body
        : focus === "outside control"
          ? elsewhere
          : find;
    expect(expectedFocus).toHaveFocus();
    expect(screen.getByRole("tab", { name: "Inventory" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  },
);

it.each([
  { before: ["Alarm", "Fear"], after: ["Alarm", "Fear"], kept: true },
  { before: ["Alarm", "Fear"], after: ["Fear", "Alarm"], kept: false },
  { before: ["Alarm", "Alarm"], after: ["Alarm", "Alarm"], kept: false },
])(
  "keeps the known view only for an identifiable caster when $before refreshes to $after",
  async ({ before, after, kept }) => {
    const client = new QueryClient();
    const next = { ...character, character_key: "next", name: "New character" };
    const magicSheet = (
      pc: PcReferenceView,
      spells: string[],
      currentHp?: number,
    ): CharacterSheetResponse => ({
      character_key: pc.character_key,
      character_revision: pc.character_revision,
      sheet: {
        name: pc.name,
        level: 7,
        has_additional_details: false,
        status: currentHp === undefined ? {} : { current_hp: currentHp },
        sections: [
          {
            kind: "magic",
            groups: spells.map((label) => ({
              label: "Wizard",
              casting_mode: "prepared",
              casting_statistics: {
                attack: {
                  occurrence_id: "spell-attack",
                  total: {
                    basis: "base",
                    value: pc.character_revision === 5 ? 12 : 11,
                  },
                  facts: [],
                },
              },
              rows: [],
              spell_ranks: [
                {
                  label: "Rank 1",
                  known: [{ label, count: 1 }],
                  prepared: [{ label, count: 2 }],
                },
              ],
            })),
          },
        ],
      },
    });
    api.getCharacterSheet.mockResolvedValueOnce(magicSheet(character, before));
    const pageFor = (key: string) => (
      <Harness client={client}>
        <CharacterPage
          characterKey={key}
          navigation={{
            view: null,
            canReturnToReview: false,
            open: vi.fn(),
            back: vi.fn(),
            close: vi.fn(),
          }}
        />
      </Harness>
    );
    const view = render(pageFor(character.character_key));
    const prepared = () => screen.getAllByRole("radio", { name: "Prepared spells" });
    fireEvent.click(await screen.findByRole("tab", { name: "Magic" }));
    expect(prepared()[0]).toBeChecked();
    expect(prepared()[1]).toBeChecked();
    fireEvent.click(screen.getAllByRole("radio", { name: "Known spells" })[1]);
    expect(prepared()[1]).not.toBeChecked();

    const revised = { ...character, character_revision: 5 };
    const update = deferred<CharacterSheetResponse>();
    api.getCharacter.mockResolvedValueOnce(revised);
    api.getCharacterSheet.mockReturnValueOnce(update.promise);
    await act(async () => {
      await client.invalidateQueries({
        queryKey: characterKeys.detail(character.character_key),
      });
    });
    expect(screen.getByRole("tab", { name: "Magic" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(prepared()[1]).not.toBeChecked();
    await act(async () => update.resolve(magicSheet(revised, after, 23)));
    expect(await screen.findByRole("region", { name: "Status" })).toHaveTextContent(
      "23",
    );
    await waitFor(() => {
      expect(
        client.getQueryData([
          "character-sheet",
          revised.character_key,
          revised.character_revision,
        ]),
      ).toMatchObject({ character_revision: revised.character_revision });
      expect(prepared()[0]).toBeChecked();
      if (kept) expect(prepared()[1]).not.toBeChecked();
      else expect(prepared()[1]).toBeChecked();
    });

    api.getCharacter.mockResolvedValueOnce(next);
    api.getCharacterSheet.mockResolvedValueOnce(magicSheet(next, after));
    view.rerender(pageFor(next.character_key));
    fireEvent.click(await screen.findByRole("tab", { name: "Magic" }));
    for (const radio of prepared()) expect(radio).toBeChecked();
  },
);

it.each(["legacy Checks", "name only"] as const)(
  "clears a focused encounter HP match when HP becomes unknown on a %s sheet",
  async (caseName) => {
    const sheet: CharacterSheetResponse["sheet"] = {
      has_additional_details: false,
      name: "Simon",
      status: { max_hp: { value: 64, basis: "imported" } },
      sections:
        caseName === "legacy Checks"
          ? [
              {
                kind: "stats",
                groups: [
                  {
                    label: "Defenses",
                    kind: "defenses",
                    rows: [
                      {
                        label: "Max HP",
                        kind: "maximum_hit_points",
                        summary_value: "64",
                        occurrence_id: "legacy-hp",
                        facts: [],
                      },
                    ],
                  },
                ],
              },
            ]
          : [],
    };
    const active: EncounterSheetHp = {
      current_hp: 12,
      effective_max_hp: { state: "missing", value: null, adjustment: null },
      temporary_hp: 0,
    };
    const fallback = createRef<HTMLButtonElement>();
    const view = (hp: EncounterSheetHp) => (
      <Harness>
        <button ref={fallback}>Change character</button>
        <div className="reference-reader__scroll">
          <CharacterSheet sheet={sheet} encounterHp={hp} fallbackFocus={fallback} />
        </div>
      </Harness>
    );
    const { rerender } = render(view(active));
    const input = screen.getByRole("textbox", { name: "Find in character" });
    fireEvent.change(input, { target: { value: "HP" } });
    fireEvent.click(screen.getByRole("button", { name: "HP Status" }));
    await waitFor(() =>
      expect(document.querySelector("[data-character-find-hit]")).toHaveFocus(),
    );

    rerender(view({ ...active, current_hp: undefined }));
    await waitFor(() =>
      expect(caseName === "name only" ? fallback.current : input).toHaveFocus(),
    );
    expect(screen.queryByText("64", { exact: true })).toBeNull();

    rerender(view({ ...active, current_hp: 0 }));
    expect(
      within(screen.getByRole("region", { name: "Status" })).getByText("0"),
    ).toBeVisible();
    expect(document.querySelector("[data-character-find-hit]")).toBeNull();
  },
);

it("preserves deliberate focus when live HP changes after finding another status value", async () => {
  const sheet: CharacterSheetResponse["sheet"] = {
    has_additional_details: false,
    name: "Simon",
    status: { armor_class: { value: 28, basis: "imported" } },
    sections: [],
  };
  const view = (current_hp?: number) => (
    <Harness>
      <button>Change character</button>
      <div className="reference-reader__scroll">
        <CharacterSheet
          sheet={sheet}
          encounterHp={{
            current_hp,
            effective_max_hp: { state: "missing", value: null, adjustment: null },
            temporary_hp: 0,
          }}
        />
      </div>
    </Harness>
  );
  const { rerender } = render(view(12));
  fireEvent.change(screen.getByRole("textbox", { name: "Find in character" }), {
    target: { value: "AC" },
  });
  fireEvent.click(screen.getByRole("button", { name: "AC Status" }));
  await waitFor(() =>
    expect(document.querySelector("[data-character-find-hit]")).toHaveFocus(),
  );
  const outside = screen.getByRole("button", { name: "Change character" });
  outside.focus();
  rerender(view());
  await act(
    async () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve())),
  );
  expect(outside).toHaveFocus();
  expect(document.querySelector("[data-character-find-hit]")).toHaveTextContent("28");
});

it("reads saved import details only after the matching character sheet is displayed", async () => {
  const client = new QueryClient();
  const response = (pc: PcReferenceView): CharacterSheetResponse => ({
    character_key: pc.character_key,
    character_revision: pc.character_revision,
    sheet: { name: pc.name, status: {}, sections: [], has_additional_details: true },
  });
  const update = deferred<CharacterSheetResponse>();
  api.getCharacterSheet
    .mockResolvedValueOnce(response(character))
    .mockReturnValueOnce(update.promise);
  api.getCharacterImportDetails.mockImplementation(async (_key, revision) => ({
    fields: [{ label: "Notes", value: `Import revision ${revision}`, children: [] }],
  }));

  render(<Harness client={client} />);
  const trigger = await screen.findByRole("button", { name: "Character actions" });
  await waitFor(() =>
    expect(client.getQueryData(["character-sheet", "pc", 4])).toBeDefined(),
  );
  fireEvent.click(trigger);
  fireEvent.click(
    await screen.findByRole("menuitem", { name: "Additional import details" }),
  );
  const details = await screen.findByRole("dialog", {
    name: "Additional import details",
  });
  await within(details).findByText("Import revision 4");

  const revised = { ...character, character_revision: 5 };
  await act(async () => client.setQueryData(characterKeys.detail("pc"), revised));
  await waitFor(() => expect(api.getCharacterSheet).toHaveBeenCalledTimes(2));
  expect(within(details).getByText("Import revision 4")).toBeVisible();
  expect(api.getCharacterImportDetails).toHaveBeenCalledTimes(1);

  await act(async () => update.resolve(response(revised)));
  await within(details).findByText("Import revision 5");
  expect(within(details).queryByText("Import revision 4")).toBeNull();
  expect(
    api.getCharacterImportDetails.mock.calls.map(([key, revision]) => [key, revision]),
  ).toEqual([
    ["pc", 4],
    ["pc", 5],
  ]);
});

it("returns focus to the encounter association when the open details character changes", async () => {
  const client = new QueryClient();
  api.getCharacterSheet.mockResolvedValueOnce({
    character_key: character.character_key,
    character_revision: character.character_revision,
    sheet: {
      name: character.name,
      status: {},
      sections: [],
      has_additional_details: true,
    },
  });
  api.getCharacterImportDetails.mockResolvedValue({
    fields: [{ label: "Notes", value: "Old character details", children: [] }],
  });
  const replacement = { ...character, name: "Other character", character_key: "next" };
  api.getCharacterSheet.mockResolvedValueOnce({
    character_key: replacement.character_key,
    character_revision: replacement.character_revision,
    sheet: {
      name: replacement.name,
      status: {},
      sections: [],
      has_additional_details: false,
    },
  });
  render(
    <Harness client={client}>
      <PcCharacterDrawer
        location={{
          encounterKey: "encounter",
          participantKey: "participant",
          revision: 2,
        }}
        name={character.name}
        encounterHp={{
          effective_max_hp: { state: "missing", value: null, adjustment: null },
          temporary_hp: 0,
        }}
      />
    </Harness>,
  );
  await waitFor(() =>
    expect(client.getQueryData(["character-sheet", "pc", 4])).toBeDefined(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Character actions" }));
  fireEvent.click(
    await screen.findByRole("menuitem", { name: "Additional import details" }),
  );
  const details = await screen.findByRole("dialog", {
    name: "Additional import details",
  });
  await within(details).findByText("Old character details");
  within(details).getByRole("button", { name: "Close" }).focus();

  await act(async () =>
    client.setQueryData(
      ["pc-reference", "encounter", "encounter", "participant", 2],
      replacement,
    ),
  );
  expect(await screen.findByRole("dialog", { name: replacement.name })).toBeVisible();
  await waitFor(() => {
    expect(
      screen.queryByRole("dialog", { name: "Additional import details" }),
    ).toBeNull();
    expect(screen.getByRole("button", { name: "Change character" })).toHaveFocus();
  });
  expect(api.getCharacterImportDetails).toHaveBeenCalledTimes(1);
});

it("checks the actual PC link after losing the response to a detach", async () => {
  api.setEncounterPcReference.mockRejectedValueOnce(new Error("Response lost"));
  api.getEncounterPcReference
    .mockResolvedValueOnce({ reference: character })
    .mockResolvedValue({ reference: null });
  render(
    <Harness>
      <PcCharacterDrawer
        location={{
          encounterKey: "encounter",
          participantKey: "participant",
          revision: 2,
        }}
        name={character.name}
        encounterHp={{
          effective_max_hp: { state: "missing", value: null, adjustment: null },
          temporary_hp: 0,
        }}
      />
    </Harness>,
  );
  fireEvent.click(await screen.findByRole("button", { name: "Detach" }));
  await screen.findByText("Could not update character link");
  expect(
    await screen.findByRole("button", { name: "Attach to character" }),
  ).toBeEnabled();
  expect(screen.queryByRole("button", { name: "Detach" })).toBeNull();
  expect(api.setEncounterPcReference).toHaveBeenCalledExactlyOnceWith(
    "encounter",
    "participant",
    { expected_encounter_revision: 2, association: { kind: "detach" } },
  );
  expect(api.getEncounterPcReference).toHaveBeenCalledTimes(2);
});

async function openAbilities() {
  fireEvent.click(await screen.findByRole("button", { name: "Character actions" }));
  fireEvent.click(
    await screen.findByRole("menuitem", { name: "Review imported rule links" }),
  );
  await screen.findByRole("dialog", { name: "Rule links" });
}

it("keeps the linking task visible through preparing, loading, populated and empty searches", async () => {
  const results = deferred<SearchResultsPage>();
  api.searchPage.mockReturnValueOnce(results.promise);
  const view = render(<Harness ready={false} />);
  await openAbilities();
  fireEvent.click(
    await screen.findByRole("button", { name: "Search for Mature Animal Companion" }),
  );
  const task = within(screen.getByRole("region", { name: "Ability search" }));
  expect(
    screen.getByRole("dialog", { name: "Find a rule for Mature Animal Companion" }),
  ).toBeVisible();
  await waitFor(() => expect(task.getByText("Preparing rule search…")).toBeVisible());
  expect(task.queryByText(/No rules found/)).toBeNull();
  expect(api.searchPage).not.toHaveBeenCalled();
  view.rerender(<Harness />);
  await waitFor(() => expect(api.searchPage).toHaveBeenCalledOnce());
  expect(task.queryByText(/No rules found/)).toBeNull();
  expect(screen.queryByRole("link", { name: "Open full search" })).toBeNull();
  await act(async () => {
    results.resolve(page());
  });
  expect(await task.findByRole("link", { name: resultName })).toBeVisible();
  expect(task.getByText("Player Core")).toBeVisible();
  expect(task.getByText("Feat 6")).toBeVisible();
  api.searchPage.mockResolvedValueOnce(page(0, "Another name"));
  const input = task.getByRole("searchbox", { name: "Search Atlas rules" });
  fireEvent.change(input, { target: { value: "Another name" } });
  fireEvent.keyDown(input, { key: "Enter", keyCode: 13 });
  expect(await task.findByText("No rules found. Try a different name.")).toBeVisible();
  expect(input).toHaveValue("Another name");
  expect(screen.getByText("No rules found. Try a different name.")).toBeVisible();
  expect(api.searchPage).toHaveBeenLastCalledWith(
    expect.objectContaining({
      criteria: expect.objectContaining({ query: "Another name", mode: "lexical" }),
      page: { number: 1, size: 10 },
    }),
    expect.any(AbortSignal),
  );
});

it("restarts paged rule search after the library changes and links a current rule", async () => {
  const first = page();
  const current = {
    ...first,
    artifact_generation: "new-generation",
    page: { ...first.page, total: 9 },
  };
  api.searchPage
    .mockResolvedValueOnce({
      ...first,
      page: { ...first.page, total: 11, has_more: true, next_page: 2 },
    })
    .mockRejectedValueOnce(
      new AtlasApiError(409, "Library changed", {
        code: "artifact_generation_changed",
        message: "Library changed",
      }),
    )
    .mockResolvedValue(current);
  api.getRecordDetail.mockResolvedValue({
    ...detailFixture(recordKey, recordTitle),
    artifact_generation: "new-generation",
  });
  api.savePcAbilityLink.mockResolvedValue(character);
  render(<Harness />);
  await openAbilities();
  fireEvent.click(
    await screen.findByRole("button", { name: "Search for Mature Animal Companion" }),
  );
  fireEvent.click(await screen.findByRole("button", { name: "Next Page" }));
  await waitFor(() => expect(api.searchPage).toHaveBeenCalledTimes(3));
  const requests = api.searchPage.mock.calls.map(([request]) => [
    request.page.number,
    request.expected_artifact_generation ?? null,
  ]);
  expect(requests).toEqual([
    [1, null],
    [2, "test-generation"],
    [1, null],
  ]);
  expect(await screen.findByText("9 results")).toBeVisible();
  expect(screen.queryByRole("group", { name: "Result pages" })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: resultName }));
  const link = await screen.findByRole("button", { name: "Link this rule" });
  await waitFor(() => expect(link).toBeEnabled());
  fireEvent.click(link);
  await waitFor(() =>
    expect(api.savePcAbilityLink).toHaveBeenCalledWith(
      "pc",
      ability.ability_key,
      expect.objectContaining({
        expected_character_revision: 4,
        selection: expect.objectContaining({
          kind: "manual",
          record_key: recordKey,
          expected_artifact_generation: "new-generation",
        }),
      }),
    ),
  );
});

it("binds forward and back paging to the same library and ignores a superseded continuation", async () => {
  const first = page();
  let nextPageReads = 0;
  const previous = deferred<SearchResultsPage>();
  api.searchPage.mockImplementation(async (request) => {
    if (request.criteria.query === "Another name") return page(0, "Another name");
    if (request.page.number === 2 && ++nextPageReads === 2) return previous.promise;
    return {
      ...first,
      page: {
        ...first.page,
        number: request.page.number,
        total: 11,
        has_more: request.page.number === 1,
        next_page: request.page.number === 1 ? 2 : null,
      },
    };
  });
  render(<Harness />);
  await openAbilities();
  fireEvent.click(
    await screen.findByRole("button", { name: "Search for Mature Animal Companion" }),
  );
  fireEvent.click(await screen.findByRole("button", { name: "Next Page" }));
  const back = await screen.findByRole("button", { name: "Previous Page" });
  await waitFor(() => expect(back).toBeEnabled());
  fireEvent.click(back);
  const next = await screen.findByRole("button", { name: "Next Page" });
  await waitFor(() => expect(next).toBeEnabled());
  fireEvent.click(next);
  await waitFor(() => expect(nextPageReads).toBe(2));
  const input = screen.getByRole("searchbox", { name: "Search Atlas rules" });
  fireEvent.change(input, { target: { value: "Another name" } });
  fireEvent.keyDown(input, { key: "Enter", keyCode: 13 });
  expect(
    await screen.findByText("No rules found. Try a different name."),
  ).toBeVisible();
  await act(async () =>
    previous.reject(
      new AtlasApiError(409, "Library changed", {
        code: "artifact_generation_changed",
        message: "Library changed",
      }),
    ),
  );
  expect(input).toHaveValue("Another name");
  expect(
    api.searchPage.mock.calls.map(([request]) => [
      request.page.number,
      request.expected_artifact_generation ?? null,
    ]),
  ).toEqual([
    [1, null],
    [2, "test-generation"],
    [1, "test-generation"],
    [2, "test-generation"],
    [1, null],
  ]);
});

it("retries a failed rule search in place and restores the ability filter and opener", async () => {
  api.searchPage
    .mockRejectedValueOnce(new Error("Offline"))
    .mockResolvedValueOnce(page());
  render(<Harness />);
  await openAbilities();
  const filter = await screen.findByRole("textbox", { name: "Find an ability" });
  fireEvent.change(filter, { target: { value: "Companion" } });
  const opener = screen.getByRole("button", {
    name: "Search for Mature Animal Companion",
  });
  fireEvent.click(opener);
  expect(await screen.findByText("Could not search Atlas")).toBeVisible();
  const search = screen.getByRole("searchbox", { name: "Search Atlas rules" });
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByRole("link", { name: resultName })).toBeVisible();
  expect(search).toHaveValue(ability.label);
  fireEvent.click(screen.getByRole("button", { name: "Back to rule links" }));
  expect(filter).toHaveValue("Companion");
  await waitFor(() => expect(opener).toHaveFocus());
});

it("keeps the current rule and footer mounted until the next result is prepared", async () => {
  vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  const first = page();
  const other = summaryFixture("feats:companion0000002", "Another companion rule");
  api.searchPage.mockResolvedValue({
    ...first,
    page: { ...first.page, count: 2, total: 2 },
    rows: [...first.rows, { record: other, matches: [], relationship_evidence: [] }],
  });
  const detail = deferred<RecordDetailView>();
  let pending = true;
  api.getRecordDetail.mockImplementation(
    ({ record_key: key }: { record_key: string }) => {
      if (key !== other.record_key)
        return Promise.resolve(detailFixture(recordKey, recordTitle));
      if (!pending)
        return Promise.resolve(detailFixture(other.record_key, other.title));
      pending = false;
      return detail.promise;
    },
  );
  render(<Harness />);
  await openAbilities();
  fireEvent.click(
    await screen.findByRole("button", { name: "Search for Mature Animal Companion" }),
  );
  fireEvent.click(await screen.findByRole("link", { name: resultName }));
  const heading = await screen.findByRole("heading", { name: recordTitle });
  const link = screen.getByRole("button", { name: "Link this rule" });
  await waitFor(() => expect(link).toBeEnabled());
  fireEvent.click(screen.getByRole("link", { name: /^Another companion rule/ }));
  expect(heading).toBeVisible();
  expect(link).toBeDisabled();
  expect(screen.queryByText("Loading Another companion rule…")).toBeNull();
  expect(await screen.findByText("Loading Another companion rule…")).toBeVisible();
  expect(heading).toBeVisible();
  expect(link).toBeDisabled();
  await act(async () => detail.resolve(detailFixture(other.record_key, other.title)));
  expect(await screen.findByRole("heading", { name: other.title })).toBeVisible();
  expect(screen.getByRole("button", { name: "Link this rule" })).toBe(link);
  await waitFor(() => expect(link).toBeEnabled());
});

it.each(["character page", "encounter drawer"])(
  "returns to the same result, then saves a guarded rule link in the %s",
  async (host) => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: false });
    api.searchPage.mockResolvedValue(page());
    const linkedAbility = {
      ...ability,
      manual: true,
      record_key: recordKey,
      record_title: recordTitle,
    };
    const linkedCharacter = {
      ...character,
      character_revision: 5,
      sections: [{ kind: "feat", label: "Feats", abilities: [linkedAbility] }],
    };
    api.savePcAbilityLink.mockResolvedValue(linkedCharacter);
    render(
      <Harness>
        {host === "encounter drawer" ? (
          <PcCharacterDrawer
            location={{
              encounterKey: "encounter",
              participantKey: "participant",
              revision: 2,
            }}
            name="Simon"
            encounterHp={{
              effective_max_hp: { state: "missing", value: null, adjustment: null },
              temporary_hp: 0,
            }}
          />
        ) : undefined}
      </Harness>,
    );
    await openAbilities();
    fireEvent.click(
      await screen.findByRole("button", { name: "Search for Mature Animal Companion" }),
    );
    const result = await screen.findByRole("link", { name: resultName });
    fireEvent.keyDown(result, { key: "Enter" });
    expect(await screen.findByRole("button", { name: "Link this rule" })).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Results" }));
    expect(screen.getByRole("searchbox", { name: "Search Atlas rules" })).toHaveValue(
      ability.label,
    );
    await waitFor(() => expect(result).toHaveFocus());
    fireEvent.click(result);
    const link = await screen.findByRole("button", { name: "Link this rule" });
    await waitFor(() => expect(link).toBeEnabled());
    api.getCharacter.mockResolvedValue(linkedCharacter);
    api.getCharacterSheet.mockResolvedValue({
      character_key: "pc",
      character_revision: 5,
      sheet: {
        name: "Simon",
        level: 7,
        status: {},
        sections: [],
        has_additional_details: false,
      },
    });
    api.getEncounterPcReference.mockResolvedValue({ reference: linkedCharacter });
    fireEvent.click(link);
    await waitFor(() =>
      expect(api.savePcAbilityLink).toHaveBeenCalledWith("pc", "companion", {
        expected_character_revision: 4,
        selection: {
          kind: "manual",
          record_key: recordKey,
          expected_artifact_generation: "test-generation",
        },
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("region", { name: "Ability search" })).toBeNull(),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: ability.label })).toHaveFocus(),
    );
    if (host === "encounter drawer") expect(api.getCharacter).not.toHaveBeenCalled();
  },
);

it("does not announce a cached empty result as final while its refresh is pending", async () => {
  api.searchPage.mockResolvedValueOnce(page(0));
  render(<Harness />);
  await openAbilities();
  const opener = await screen.findByRole("button", {
    name: "Search for Mature Animal Companion",
  });
  fireEvent.click(opener);
  expect(
    await screen.findByText("No rules found. Try a different name."),
  ).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Back to rule links" }));
  const results = deferred<SearchResultsPage>();
  api.searchPage.mockReturnValueOnce(results.promise);
  fireEvent.click(opener);
  await waitFor(() => expect(api.searchPage).toHaveBeenCalledTimes(2));
  expect(screen.queryByText("No rules found. Try a different name.")).toBeNull();
  await act(async () => {
    results.resolve(page());
  });
  expect(await screen.findByRole("link", { name: resultName })).toBeVisible();
});

it.each(["cancel", "retry", "new generation"] as const)(
  "stages an ambiguous rule link until import submission (%s)",
  async (outcome) => {
    const ambiguous = { ...ability, ambiguous: true };
    const draft: PathbuilderPreviewView = {
      ...character,
      level: 7,
      sheet: {
        name: character.name,
        level: 7,
        has_additional_details: false,
        status: {},
        sections: [],
      },
      sections: [{ kind: "feat", label: "Feats", abilities: [ambiguous] }],
      artifact_generation: "test-generation",
    };
    const linkedDraft: PathbuilderPreviewView = {
      ...draft,
      sections: [
        {
          kind: "feat",
          label: "Feats",
          abilities: [
            {
              ...ability,
              manual: true,
              record_key: recordKey,
              record_title: recordTitle,
            },
          ],
        },
      ],
    };
    const correction = deferred<PathbuilderPreviewView>();
    api.previewPathbuilderPc
      .mockResolvedValueOnce(draft)
      .mockReturnValueOnce(correction.promise)
      .mockResolvedValue({ ...draft, artifact_generation: "new-generation" });
    api.searchPage.mockResolvedValue(page());
    api.savePathbuilderPc
      .mockRejectedValueOnce(
        outcome === "new generation"
          ? new AtlasApiError(409, "Generation changed")
          : new Error("Response lost"),
      )
      .mockResolvedValueOnce({ character_key: "pc", available: true });
    const closed = vi.fn();
    render(
      <Harness>
        <PathbuilderImport onClose={closed} />
      </Harness>,
    );
    fireEvent.change(screen.getByLabelText("Pathbuilder JSON"), {
      target: { value: "{}" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));

    fireEvent.click(
      await screen.findByRole("button", { name: "Review imported rule links" }),
    );
    const modal = await screen.findByRole("dialog", { name: "Rule links" });
    expect(await screen.findByText("Multiple matches")).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: "Link rule for Mature Animal Companion" }),
    );
    fireEvent.click(await screen.findByRole("link", { name: resultName }));
    const link = await screen.findByRole("button", { name: "Link this rule" });
    await waitFor(() => expect(link).toBeEnabled());
    fireEvent.click(link);
    await waitFor(() =>
      expect(api.previewPathbuilderPc).toHaveBeenLastCalledWith("{}", undefined, {
        rule_links: { companion: recordKey },
        expected_artifact_generation: "test-generation",
        expected_character_revision: draft.character_revision,
      }),
    );
    expect(screen.getByText("0 linked · 1 unlinked")).toBeVisible();
    expect(screen.getByRole("button", { name: "Add character" })).toBeDisabled();
    await act(async () => correction.resolve(linkedDraft));
    expect(await screen.findByText("1 linked · 0 unlinked")).toBeVisible();
    expect(api.savePcAbilityLink).not.toHaveBeenCalled();
    expect(api.savePathbuilderPc).not.toHaveBeenCalled();
    await within(modal).findByRole("button", {
      name: "Change link for Mature Animal Companion",
    });
    fireEvent.click(within(modal).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(modal).not.toBeVisible());

    if (outcome === "cancel") {
      fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
      fireEvent.click(await screen.findByRole("button", { name: "Discard" }));
      await waitFor(() => expect(closed).toHaveBeenCalledOnce());
      expect(api.savePathbuilderPc).not.toHaveBeenCalled();
    } else if (outcome === "new generation") {
      const reread = deferred<PathbuilderPreviewView>();
      api.previewPathbuilderPc.mockReturnValueOnce(reread.promise);
      fireEvent.click(screen.getByRole("button", { name: "Add character" }));
      const review = screen.getByRole("region", { name: "Import review" });
      fireEvent.click(
        await screen.findByRole("button", { name: "Review latest changes" }),
      );
      await waitFor(() => expect(api.previewPathbuilderPc).toHaveBeenCalledTimes(3));
      expect(review).toBeVisible();
      expect(within(review).getByText("1 linked · 0 unlinked")).toBeVisible();
      expect(screen.getByRole("button", { name: "Add character" })).toBeDisabled();
      await act(async () => reread.reject(new Error("Review failed")));
      const retry = await screen.findByRole("button", { name: "Retry review" });
      expect(within(review).getByText("1 linked · 0 unlinked")).toBeVisible();
      expect(screen.getByRole("button", { name: "Add character" })).toBeDisabled();
      fireEvent.click(retry);
      expect(
        await screen.findByText(
          "The character or Atlas rules changed. Choose your draft links again.",
        ),
      ).toBeVisible();
      expect(screen.getByText("0 linked · 1 unlinked")).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Add character" }));
      await waitFor(() => expect(api.savePathbuilderPc).toHaveBeenCalledTimes(2));
      expect(api.savePathbuilderPc.mock.calls[1][0]).toMatchObject({
        expected_artifact_generation: "new-generation",
      });
      expect(api.savePathbuilderPc.mock.calls[1][0].rule_links).toBeUndefined();
    } else {
      fireEvent.click(screen.getByRole("button", { name: "Add character" }));
      const retry = await screen.findByRole("button", { name: "Retry to confirm" });
      const firstRequest = structuredClone(api.savePathbuilderPc.mock.calls[0][0]);
      expect(screen.getByRole("button", { name: "Edit import" })).toBeDisabled();
      fireEvent.click(
        screen.getByRole("button", { name: "Review imported rule links" }),
      );
      expect(
        await within(modal).findByRole("button", { name: /Change link for Mature/ }),
      ).toBeDisabled();
      fireEvent.click(within(modal).getByRole("button", { name: "Close" }));
      fireEvent.click(retry);
      await waitFor(() => expect(api.savePathbuilderPc).toHaveBeenCalledTimes(2));
      expect(firstRequest).toMatchObject({
        json: "{}",
        rule_links: { companion: recordKey },
        expected_artifact_generation: "test-generation",
      });
      expect(api.savePathbuilderPc.mock.calls[1][0]).toEqual(firstRequest);
    }
  },
);

it("keeps rule review from replacing an unconfirmed import request", async () => {
  api.previewPathbuilderPc.mockResolvedValue({
    name: character.name,
    level: 7,
    sheet: {
      name: character.name,
      level: 7,
      has_additional_details: false,
      sections: [],
      status: {},
    },
    sections: character.sections,
    artifact_generation: "older-generation",
  });
  api.searchPage.mockResolvedValue(page());
  api.savePathbuilderPc
    .mockRejectedValueOnce(new Error("Response lost"))
    .mockResolvedValueOnce({ character_key: "pc", available: true });
  render(
    <Harness>
      <PathbuilderImport onClose={vi.fn()} />
    </Harness>,
  );
  fireEvent.change(screen.getByLabelText("Pathbuilder JSON"), {
    target: { value: "{}" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  fireEvent.click(
    await screen.findByRole("button", { name: "Review imported rule links" }),
  );
  const modal = await screen.findByRole("dialog", { name: "Rule links" });
  fireEvent.click(
    await screen.findByRole("button", {
      name: "Link rule for Mature Animal Companion",
    }),
  );
  fireEvent.click(await screen.findByRole("link", { name: resultName }));
  const link = await screen.findByRole("button", { name: "Link this rule" });
  await waitFor(() => expect(link).toBeEnabled());
  fireEvent.click(link);
  const review = await screen.findByRole("button", { name: "Review latest changes" });
  expect(review).toBeEnabled();
  fireEvent.click(within(modal).getByRole("button", { name: "Close" }));
  await waitFor(() => expect(modal).not.toBeVisible());
  fireEvent.click(screen.getByRole("button", { name: "Add character" }));
  const retry = await screen.findByRole("button", { name: "Retry to confirm" });
  const firstRequest = structuredClone(api.savePathbuilderPc.mock.calls[0][0]);
  expect(firstRequest).toMatchObject({
    expected_artifact_generation: "older-generation",
    json: "{}",
    request_id: expect.any(String),
  });
  expect(firstRequest.rule_links).toBeUndefined();
  fireEvent.click(screen.getByRole("button", { name: "Review imported rule links" }));
  expect(
    await within(modal).findByRole("button", { name: /Link rule for Mature/ }),
  ).toBeDisabled();
  fireEvent.click(within(modal).getByRole("button", { name: "Close" }));
  fireEvent.click(retry);
  await waitFor(() => expect(api.savePathbuilderPc).toHaveBeenCalledTimes(2));
  expect(api.savePathbuilderPc.mock.calls[1][0]).toEqual(firstRequest);
  expect(api.previewPathbuilderPc).toHaveBeenCalledOnce();
});

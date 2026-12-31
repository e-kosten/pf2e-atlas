import { deferred } from "../../test/deferred";
import { encounterParticipant } from "./encounterTestFixtures";
import { markdownSource, replaceMarkdown } from "../../test/markdownEditor";
import { recordDetailQueryOptions } from "../../shared/records/recordDetailQuery";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import {
  spellFixture,
  detailFixture,
  summaryFixture,
  actorFixture,
  numberFact,
  knownFact,
  unavailableFact,
  activityFixture,
} from "../../test/fixtures";
import { App, ConfigProvider, Grid } from "antd";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { retireReferenceQueries } from "../../shared/queries/referenceQueries";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { AtlasApiError } from "../../api/atlasApi";
import type { ReactNode } from "react";
import type {
  EncounterDetailView as EncounterDetailViewDto,
  EncounterIndexView as EncounterIndexViewDto,
  EncounterParticipantView,
  RecordDetailView,
  RecordPresentationView,
  RecordSummaryView,
  SearchResultsPage,
  SearchResultsRequest,
  RuntimeCountView,
  TurnResourcesView,
} from "../../generated/atlas";
import { EncounterDetailView } from "./EncounterDetailView";
import { encounterDestination } from "../../app/destinations";
import { navigateDestination } from "../../app/navigation";

import { EncounterIndexView } from "./EncounterIndexView";
import { useEncounterQuery } from "./useEncounterQuery";
import { EditEncounterForm } from "./EncounterModals";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { atlasRouter } from "../../test/router";
import { RouterTestContext } from "../../test/router";

function DirectEncounterEditor({ route }: { route: { slug: string } }) {
  return (
    <EncounterDetailView
      route={route}
      onCloseDirectEditor={(slug) =>
        navigateDestination(encounterDestination({ slug }), undefined, atlasRouter)
      }
    />
  );
}

const apiMocks = vi.hoisted(() => ({
  previewEncounterRecovery: vi.fn(),
  applyEncounterSpellAction: vi.fn(),
  applyEncounterHpAction: vi.fn(),
  getEncounterPersistentReview: vi.fn(),
  prepareEncounterPersistentDamage: vi.fn(),
  applyEncounterPersistentDamage: vi.fn(),
  recoverEncounterPersistentDamage: vi.fn(),
  getEncounterConditionLifecycleActions: vi.fn(),
  getEncounterHpLifecycle: vi.fn(),
  getEncounterTurnReview: vi.fn(),
  advanceEncounterTurn: vi.fn(),
  handleEncounterOutgoingTurn: vi.fn(),
  addEncounterCharacter: vi.fn(),
  addEncounterParticipantCondition: vi.fn(),
  addEncounterRecordParticipant: vi.fn(),
  compareEncounterAddition: vi.fn(),
  createEncounter: vi.fn(),
  deleteEncounter: vi.fn(),
  getEncounter: vi.fn(),
  getEncounterSettings: vi.fn(),
  getEncounterConditionDefinitions: vi.fn(),
  previewEncounterCondition: vi.fn(),
  getEncounterConditionConsequences: vi.fn(),
  encounterCastingReminders: vi.fn(),
  getSavedLists: vi.fn(),
  getEncounters: vi.fn(),
  getPartyRosters: vi.fn(),
  getRecordDetail: vi.fn(),
  getEncounterReference: vi.fn(),
  getEmbeddedReading: vi.fn(),
  getEncounterEmbeddedReading: vi.fn(),
  searchPage: vi.fn(),
  removeEncounterParticipant: vi.fn(),
  removeEncounterParticipantCondition: vi.fn(),
  reorderEncounterParticipant: vi.fn(),
  setEncounterTurn: vi.fn(),
  updateEncounter: vi.fn(),
  updateEncounterParticipant: vi.fn(),
  updateEncounterParticipantCondition: vi.fn(),
}));

vi.mock("../../api/atlasApi", async (importOriginal) => {
  const { previewEncounterCondition, ...api } = apiMocks;
  return {
    ...(await importOriginal<typeof import("../../api/atlasApi")>()),
    ...api,
    previewEncounterConditionAdd: previewEncounterCondition,
    previewEncounterConditionUpdate: previewEncounterCondition,
  };
});

let serverEncounter: EncounterDetailViewDto;
const testQueryClients = new Set<QueryClient>();
function setEncounterDetail(view: EncounterDetailViewDto) {
  serverEncounter = view;
  apiMocks.getEncounter.mockImplementation(() => Promise.resolve(serverEncounter));
  apiMocks.getEncounterSettings.mockImplementation(async () => {
    const { encounter, revision, note } = serverEncounter;
    return { encounter, revision, note };
  });
}

function setupPersistentReview(damageApplied = false) {
  const initialTurnRevision = serverEncounter.revision;
  const participant = serverEncounter.participants[0];
  participant.conditions[0] = {
    ...participant.conditions[0],
    name: "Persistent Damage",
    parameters: {
      kind: "persistent_damage",
      formula: "1d6",
      damage_type: "fire",
      multiplier: "normal",
      recovery: { kind: "standard" },
      episode_id: "fire",
    },
  };
  participant.persistent_damage_groups = [
    {
      episode_id: "fire",
      damage_type: "fire",
      selected_source_id: 7,
      sources: [
        { condition_id: 7, formula: "1d6", multiplier: "normal", recovery_dc: 15 },
      ],
    },
  ];
  const damageResult = {
    encounter_key: "encounter_ambush",
    request_id: "saved-damage",
    total: 4,
    hardness_absorbed: 0,
    groups: [
      {
        episode_id: "fire",
        damage_type: "fire",
        source_condition_id: 7,
        roll: null,
        amount: 4,
        table_resolved: true,
      },
    ],
  };
  apiMocks.prepareEncounterPersistentDamage.mockImplementation(
    async (_ref, request) => ({
      complete: request.groups.length === 1,
      recovery: null,
      damage: {
        ...damageResult,
        total: request.groups[0]?.damage.amount ?? 0,
        groups: request.groups.length
          ? [
              {
                ...damageResult.groups[0],
                amount: request.groups[0].damage.amount ?? 0,
              },
            ]
          : [],
      },
    }),
  );
  const state: {
    damageApplied: boolean;
    recoveryResults: import("../../generated/atlas").PersistentRecoveryResultView[];
    afterSave?: () => void;
  } = { damageApplied, recoveryResults: [] };
  apiMocks.advanceEncounterTurn.mockResolvedValue({
    encounter_key: "encounter_ambush",
    boundary_key: "original-turn",
  });
  apiMocks.getEncounterTurnReview.mockImplementation(async () => ({
    encounter_key: "encounter_ambush",
    expected_revision: serverEncounter.revision,
    current_participant_key: "participant_a",
    next_participant_key: "participant_b",
    reminders: [],
    incoming: null,
    outgoing: apiMocks.advanceEncounterTurn.mock.calls.length
      ? {
          event: "end" as const,
          source_revision: initialTurnRevision,
          boundary_key: "original-turn",
          participant_key: "participant_a",
          participant_name: "Goblin",
          round_duration_seconds: 6,
          round_number: 1,
          persistent_damage_groups: participant.persistent_damage_groups,
          reminders: state.recoveryResults.length
            ? []
            : [
                {
                  kind: "persistent_damage",
                  participant_key: "participant_a",
                  participant_name: "Goblin",
                  condition_id: 7,
                  condition_name: "Persistent Damage",
                  note: null,
                },
              ],
        }
      : null,
    next_turn_unavailable_reason: null,
  }));
  apiMocks.getEncounterPersistentReview.mockImplementation(async () => ({
    encounter_revision: serverEncounter.revision,
    damage_groups: state.recoveryResults.some((result) => result.success)
      ? []
      : participant.persistent_damage_groups,
    round_duration_seconds: 6,
    round_number: 1,
    damage_applied: state.damageApplied,
    episodes: state.recoveryResults.length
      ? []
      : [
          {
            episode_id: "fire",
            end_turn_recovery_available: true,
            end_turn_roll_available: state.damageApplied,
            end_turn_roll_unavailable_reason: state.damageApplied
              ? null
              : "Record this turn’s damage before rolling recovery.",
            end_turn_recovery_unavailable_reason: null,
          },
        ],
    damage_result: state.damageApplied ? damageResult : null,
    recovery_results: state.recoveryResults,
  }));
  apiMocks.applyEncounterPersistentDamage.mockImplementation(async (_ref, request) => {
    const amount = request.groups[0].damage.amount;
    damageResult.total = amount;
    damageResult.groups[0].amount = amount;
    state.damageApplied = true;
    serverEncounter = { ...serverEncounter, revision: serverEncounter.revision + 1 };
    state.afterSave?.();
    return damageResult;
  });
  apiMocks.recoverEncounterPersistentDamage.mockImplementation(async () => {
    const result: import("../../generated/atlas").PersistentRecoveryResultView = {
      encounter_key: "encounter_ambush",
      request_id: "saved-recovery",
      episode_id: "fire",
      damage_type: "fire",
      dc: 15,
      roll: {
        formula: "1d20",
        total: 17,
        expression: {
          kind: "dice",
          total: 17,
          dice: [{ sides: 20, value: 17, kept: true }],
        },
      },
      success: true,
    };
    state.recoveryResults.push(result);
    serverEncounter = {
      ...serverEncounter,
      revision: serverEncounter.revision + 1,
      participants: serverEncounter.participants.map((p) =>
        p.participant_key === "participant_a"
          ? { ...p, conditions: [], persistent_damage_groups: [] }
          : p,
      ),
    };
    state.afterSave?.();
    return result;
  });
  return state;
}
async function submitPersistentDamage(review: HTMLElement, amount: string) {
  fireEvent.click(await within(review).findByText("Table results"));
  fireEvent.change(await within(review).findByLabelText("fire damage amount"), {
    target: { value: amount },
  });
  fireEvent.click(
    await within(review).findByRole("button", { name: `Apply ${amount} damage` }),
  );
  await within(review).findByText(`Total: ${amount} damage applied`);
  expect(apiMocks.applyEncounterPersistentDamage).toHaveBeenCalledExactlyOnceWith(
    "encounter_ambush",
    expect.objectContaining({
      participant_key: "participant_a",
      boundary_key: "original-turn",
      groups: [
        {
          episode_id: "fire",
          damage: { kind: "table_result", amount: Number(amount) },
        },
      ],
    }),
  );
}
async function submitPersistentRecovery(review: HTMLElement) {
  const recover = await within(review).findByRole("button", {
    name: "Roll fire recovery",
  });
  await waitFor(() => expect(recover).toBeEnabled());
  fireEvent.click(recover);
  fireEvent.click(await screen.findByRole("button", { name: "Roll" }));
  await waitFor(() =>
    expect(apiMocks.recoverEncounterPersistentDamage).toHaveBeenCalledOnce(),
  );
}

describe("encounter views", () => {
  beforeEach(({ onTestFinished }) => {
    const { href } = location;
    const { state } = history;
    onTestFinished(() => {
      history.replaceState(state, "", href);
    });
    vi.useFakeTimers({ shouldAdvanceTime: true });
    vi.clearAllMocks();
    Object.values(apiMocks).forEach((mock) => mock.mockReset());
    apiMocks.getPartyRosters.mockResolvedValue({ parties: [] });
    apiMocks.addEncounterCharacter.mockResolvedValue({
      encounter_key: "encounter_ambush",
      character_key: "character_new",
      participant_key: "participant_new",
      available: true,
    });
    apiMocks.getEncounterEmbeddedReading.mockImplementation(
      async (
        _encounter,
        _participant,
        { reading: { parent, artifact_generation } },
      ) => ({
        parent,
        artifact_generation,
        availability: "value",
        total: 0,
        start: 0,
        end: 0,
        entries: [],
        previous: null,
        next: null,
      }),
    );
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ md: true, xl: true });
    history.replaceState(null, "", "/encounters");
    apiMocks.getSavedLists.mockResolvedValue({ lists: [] });
    apiMocks.getEncounters.mockResolvedValue(encounterIndexFixture());
    setEncounterDetail(encounterDetailFixture());
    apiMocks.getEncounterConditionConsequences.mockResolvedValue([]);
    apiMocks.getEncounterHpLifecycle.mockResolvedValue([]);
    apiMocks.getEncounterConditionLifecycleActions.mockResolvedValue({ actions: [] });
    apiMocks.getEncounterPersistentReview.mockResolvedValue({
      encounter_revision: serverEncounter.revision,
      damage_groups: [],
      round_duration_seconds: 6,
      round_number: 1,
      damage_applied: false,
      episodes: [],
      damage_result: null,
      recovery_results: [],
    });
    apiMocks.previewEncounterCondition.mockResolvedValue({ consequences: [] });
    apiMocks.getEncounterConditionDefinitions.mockResolvedValue(
      conditionDefinitionsFixture(),
    );
    apiMocks.getRecordDetail.mockImplementation(
      ({ record_key: recordKey }: { record_key: string }) =>
        Promise.resolve({
          ...recordDetailFixture(recordKey),
          artifact_generation: "generation-a",
        }),
    );
    apiMocks.searchPage.mockImplementation(async (request: SearchResultsRequest) => ({
      ...searchResultsFixture(),
      sort:
        request.sort ??
        (request.criteria.kind === "list_records"
          ? { kind: "attributes", rules: [{ field: "name", direction: "asc" }] }
          : { kind: "relevance" }),
    }));
    apiMocks.getEncounterTurnReview.mockImplementation(() =>
      Promise.resolve({
        encounter_key: "encounter_ambush",
        expected_revision: serverEncounter.revision,
        current_participant_key: serverEncounter.current_turn_participant_key ?? null,
        next_participant_key: "participant_b",
        reminders: [],
        incoming: null,
        outgoing: null,
        next_turn_unavailable_reason: null,
      }),
    );
    const receipt = {
      encounter_key: encounterIndexFixture().encounters[0].encounter_key,
    };
    apiMocks.compareEncounterAddition.mockImplementation(
      async (encounter_key, { addition }) => ({
        encounter_key,
        record_key: addition.record_ref,
        revision: serverEncounter.revision,
        artifact_generation: serverEncounter.artifact_generation,
        current: serverEncounter.difficulty,
        projected: serverEncounter.difficulty,
      }),
    );
    apiMocks.advanceEncounterTurn.mockResolvedValue({
      ...receipt,
      boundary_key: "outgoing",
    });
    for (const mutation of [
      apiMocks.applyEncounterSpellAction,
      apiMocks.applyEncounterHpAction,
      apiMocks.setEncounterTurn,
      apiMocks.updateEncounter,
      apiMocks.updateEncounterParticipant,
      apiMocks.addEncounterRecordParticipant,
      apiMocks.reorderEncounterParticipant,
      apiMocks.removeEncounterParticipant,
      apiMocks.addEncounterParticipantCondition,
      apiMocks.updateEncounterParticipantCondition,
      apiMocks.removeEncounterParticipantCondition,
    ])
      mutation.mockResolvedValue(receipt);
    apiMocks.updateEncounterParticipant.mockImplementation(
      (_ref, participantKey, request) => {
        serverEncounter = {
          ...serverEncounter,
          participants: serverEncounter.participants.map((p) =>
            p.participant_key === participantKey
              ? { ...p, ...request, revision: p.revision + 1 }
              : p,
          ),
        };
        return Promise.resolve(receipt);
      },
    );
    apiMocks.deleteEncounter.mockResolvedValue({
      ...receipt,
      slug: "ambush",
      deleted: true,
    });
  });

  afterEach(async () => {
    try {
      await disposeEncounterTest();
    } finally {
      // Timer spies capture the fake clock; restore them before restoring time.
      vi.restoreAllMocks();
      vi.useRealTimers();
    }
  });

  it("keeps the approved inspector sections stable through repeated rerenders", async () => {
    const view = render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await screen.findByLabelText("HP summary");
    for (let count = 0; count <= 4; count += 1) {
      if (count > 0) view.rerender(<EncounterDetailView route={{ slug: "ambush" }} />);
      expect(screen.getByRole("heading", { name: "Goblin" })).toBeVisible();
      expect(screen.getByRole("heading", { name: "Strikes" })).toBeVisible();
      expect(screen.queryByRole("button", { name: "Relationships" })).toBeNull();
      expect(screen.queryByRole("button", { name: "Action context" })).toBeNull();
      expect(screen.queryByRole("button", { name: "Strike history" })).toBeNull();
    }
  });

  it("renames the selected creature inline and refreshes the roster without changing its other settings", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(
      await screen.findByRole("button", { name: "Edit Participant name" }),
    );
    const input = screen.getByRole("textbox", { name: "Participant name" });
    expect(input).toHaveFocus();
    fireEvent.change(input, { target: { value: "Goblin captain" } });
    fireEvent.keyDown(input, { key: "Enter" });
    await screen.findByRole("heading", { name: "Goblin captain" });
    expect(
      screen.getByRole("button", { name: "Goblin captain, Current turn" }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      "participant_a",
      { expected_revision: 0, display_name: "Goblin captain" },
    );
  });

  it("casts in the existing spell reference without opening another modal", async () => {
    const initial = encounterDetailFixture();
    const actor = initial.participants[0].presentation!.body;
    if (actor.kind !== "creature") throw new Error("expected creature");
    const spell = {
      ...actor.value.activities.value![0],
      kind: "spell" as const,
      title: "Command",
      casting_ranks: [1],
      base_rank: numberFact(1),
      authored_cast_rank: numberFact(1),
      casting_entry: null,
    };
    spell.navigation = {
      ...spell.navigation,
      source_fingerprint: "current-spell",
      spell_rank: 1,
    };
    actor.value.activities = knownFact([spell]);
    initial.participants[0].spellcasting = {
      resources: [],
      spells: [
        {
          navigation: spell.navigation,
          entry_id: "entry",
          title: "Command",
          expended: null,
          ranks: [{ rank: 1, resource_key: null, unavailable_reason: null }],
        },
      ],
    };
    setEncounterDetail(initial);
    const detail = detailFixture("actors:goblin");
    detail.selected = { ...spell.navigation, source_fingerprint: null };
    detail.presentation.body = {
      kind: "spell",
      value: { ...spellFixture(), rank: numberFact(1) },
    };
    apiMocks.getEncounterReference.mockResolvedValue({
      ...detail,
      artifact_generation: initial.artifact_generation,
    });
    apiMocks.encounterCastingReminders.mockResolvedValue({
      advisories: [],
      spell_title: "Command",
      rank: 1,
      cost: null,
      issues: [],
      confusion: null,
      targeting: null,
      disruption: null,
      expected_encounter_revision: 0,
      expected_participant_revision: 0,
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("link", { name: "Command" }));
    const reference = (
      await screen.findByLabelText("Reference content")
    ).closest<HTMLElement>('[role="dialog"]')!;
    fireEvent.click(await within(reference).findByRole("button", { name: "Cast" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterSpellAction).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          expected_revision: 0,
          action: { kind: "cast", selection: spell.navigation },
        }),
      ),
    );
    expect(screen.getByLabelText("Reference content")).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Goblin: Command" })).toBeNull();
  });

  it("renders active encounter rows, hides archived rows, and edits in place", async () => {
    render(<EncounterIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });

    expect(await screen.findByText("Ambush")).toBeInTheDocument();
    expect(screen.getByText("1 active encounter")).toBeVisible();
    const indexTable = screen.getByRole("table");
    expect(indexTable).toHaveStyle({ tableLayout: "auto" });
    expect(indexTable.querySelector("colgroup col")).toHaveStyle({ minWidth: "240px" });
    expect(screen.queryByText("Old Fight")).not.toBeInTheDocument();

    const encounterRow = screen.getByText("Ambush").closest("tr");
    if (!encounterRow) {
      throw new Error("encounter row was not rendered");
    }
    expect(within(encounterRow).queryByText(/Round/)).not.toBeInTheDocument();
    fireEvent.click(encounterRow);
    await waitFor(() => expect(window.location.pathname).toBe("/encounters/ambush"));

    history.replaceState(null, "", "/encounters");
    fireEvent.click(screen.getByRole("tab", { name: "Archived" }));
    const archivedRow = (await screen.findByText("Old Fight")).closest("tr")!;
    expect(within(archivedRow).getByText("Round 2")).toBeVisible();
    expect(screen.getByText("1 archived encounter")).toBeVisible();
    expect(screen.queryByText("Ambush")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: "Active" }));
    expect(await screen.findByText("Ambush")).toBeInTheDocument();

    const opener = screen.getByRole("button", { name: "Edit Ambush" });
    const locationBeforeEdit = window.location.href;
    fireEvent.click(opener);
    const editor = within(await screen.findByRole("dialog", { name: "Settings" }));
    const name = await editor.findByLabelText("Name");
    expect(name).toHaveValue("Ambush");
    fireEvent.change(name, { target: { value: "Discard this" } });
    fireEvent.click(editor.getByRole("button", { name: "Cancel" }));
    fireEvent.click(editor.getByRole("button", { name: "Discard" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull(),
    );
    expect(window.location.href).toBe(locationBeforeEdit);
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("keeps a directory edit draft through a conflict using only settings reads", async () => {
    render(<EncounterIndexView route={{}} />, { wrapper: queryClientWrapper() });
    fireEvent.click(await screen.findByRole("button", { name: "Edit Ambush" }));
    const editor = within(await screen.findByRole("dialog", { name: "Settings" }));
    expect(apiMocks.getEncounterSettings).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      expect.any(AbortSignal),
    );
    const name = editor.getByLabelText("Name");
    fireEvent.change(name, { target: { value: "My name" } });
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        revision: serverEncounter.revision + 1,
        encounter: { ...serverEncounter.encounter, name: "Changed elsewhere" },
      };
      throw new AtlasApiError(409, "Conflicting settings", {
        code: "saved_edit_conflict",
        message: "Conflicting settings",
        details: { fields: ["name"] },
      });
    });
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        revision: 2,
        encounter: { ...serverEncounter.encounter, name: "My name" },
      };
      return { encounter_key: "encounter_ambush" };
    });
    fireEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(apiMocks.getEncounterSettings).toHaveBeenCalledTimes(2));
    expect(name).toHaveValue("My name");
    fireEvent.click(await editor.findByRole("button", { name: "Keep mine for Name" }));
    fireEvent.click(editor.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull(),
    );
    expect(apiMocks.getEncounterSettings).toHaveBeenCalledTimes(3);
    expect(apiMocks.updateEncounter).toHaveBeenNthCalledWith(2, "encounter_ambush", {
      name: { expected: "Changed elsewhere", value: "My name" },
    });
    expect(apiMocks.getEncounter).not.toHaveBeenCalled();
  });

  it.each(["ambush", "encounter_ambush"])(
    "supersedes a pending route read for %s when archiving from another page",
    async (slug) => {
      const stale = deferred<EncounterDetailViewDto>();
      const before = encounterDetailFixture();
      const saved = {
        ...before,
        revision: before.revision + 1,
        encounter: { ...before.encounter, archived: true },
      };
      const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
      apiMocks.getEncounter.mockReturnValueOnce(stale.promise);
      apiMocks.updateEncounter.mockImplementationOnce(async () => {
        setEncounterDetail(saved);
        return { encounter_key: saved.encounter.encounter_key };
      });
      function Opening() {
        const detail = useEncounterQuery(slug);
        return (
          <output>
            {detail.data?.encounter.archived ? "Archived snapshot" : "Opening"}
          </output>
        );
      }
      render(
        <>
          <Opening />
          <EncounterIndexView route={{}} />
        </>,
        { wrapper: queryClientWrapper(client) },
      );
      fireEvent.click(
        await screen.findByRole("button", { name: "More actions for Ambush" }),
      );
      fireEvent.click(
        await screen.findByRole("menuitem", { name: "Archive encounter" }),
      );
      expect(await screen.findByText("Archived snapshot")).toBeVisible();
      await act(async () => stale.resolve(before));
      expect(client.getQueryData(["encounter", saved.encounter.encounter_key])).toEqual(
        saved,
      );
      expect(apiMocks.getEncounter).toHaveBeenCalledTimes(2);
    },
  );

  it("recovers an index archive with a lost write response using only a fresh read", async () => {
    const index = encounterIndexFixture();
    const initial = {
      ...index.encounters[0],
      current_turn_participant_name: "Meris",
      round_number: 3,
    };
    const archived = { ...initial, archived: true };
    apiMocks.getEncounters.mockResolvedValue({ encounters: [initial] });
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      apiMocks.getEncounters
        .mockRejectedValueOnce(new Error("read unavailable"))
        .mockResolvedValue({ encounters: [archived] });
      throw new Error("write response lost");
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<EncounterIndexView route={{}} />, { wrapper: queryClientWrapper(client) });
    const menu = await screen.findByRole("button", { name: "More actions for Ambush" });
    expect(screen.getByText("Round 3 · Meris’s turn")).toBeVisible();
    fireEvent.click(menu);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Archive encounter" }));
    const retry = await screen.findByRole("button", { name: "Retry encounters" });
    expect(menu).toBeDisabled();
    fireEvent.click(retry);
    await waitFor(() =>
      expect(screen.queryByRole("link", { name: "Ambush" })).toBeNull(),
    );
    expect(screen.queryByText("Archive change could not be confirmed")).toBeNull();
    fireEvent.click(screen.getByRole("tab", { name: "Archived" }));
    expect(await screen.findByText("Round 3 · Meris’s turn")).toBeVisible();
    apiMocks.getEncounters.mockResolvedValue({ encounters: [initial] });
    await act(() => client.invalidateQueries({ queryKey: ["encounters"] }));
    await waitFor(() =>
      expect(screen.queryByRole("link", { name: "Ambush" })).toBeNull(),
    );
    expect(screen.queryByText("Archive change could not be confirmed")).toBeNull();
    expect(apiMocks.updateEncounter).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      { archived: { expected: false, value: true } },
    );
  });

  it("uses the router for encounter titles and leaves modified activation native", async () => {
    render(<EncounterIndexView route={{}} />, { wrapper: queryClientWrapper() });
    const title = await screen.findByRole("link", { name: "Ambush" });
    expect(title).toHaveAttribute("href", "/encounters/ambush");
    for (const modifier of [
      { metaKey: true },
      { ctrlKey: true },
      { shiftKey: true },
      { altKey: true },
      { button: 1 },
    ]) {
      expectNativeClick(title, modifier);
      expect(location.pathname).toBe("/encounters");
    }
    const before = history.length;
    const event = new MouseEvent("click", {
      bubbles: true,
      cancelable: true,
      button: 0,
    });
    await act(async () => {
      title.dispatchEvent(event);
    });
    expect(event.defaultPrevented).toBe(true);
    await waitFor(() => expect(location.pathname).toBe("/encounters/ambush"));
    expect(history.length).toBe(before + 1);
  });

  it("sends only the edited metadata and navigates to the refreshed slug", async () => {
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: {
          ...serverEncounter.encounter,
          name: "Renamed Ambush",
          slug: "new-ambush",
        },
      };
      return { encounter_key: "encounter_ambush" };
    });
    render(<DirectEncounterEditor route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    expect(await screen.findByDisplayValue("Ambush")).toBeInTheDocument();
    expect(screen.queryByLabelText("Slug")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Name"), {
      target: { value: "Renamed Ambush" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(location.pathname).toBe("/encounters/new-ambush"));
    expect(apiMocks.updateEncounter).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      {
        name: { expected: "Ambush", value: "Renamed Ambush" },
      },
    );
  });

  it.each(["direct link", "detail"] as const)(
    "keeps the mounted %s bound to its encounter through a rename and reused slug",
    async (surface) => {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false, staleTime: Infinity } },
      });
      const wrapper = queryClientWrapper(queryClient);
      const view = render(
        surface === "direct link" ? (
          <DirectEncounterEditor route={{ slug: "ambush" }} />
        ) : (
          <EncounterDetailView route={{ slug: "ambush" }} />
        ),
        { wrapper },
      );
      let editor: ReturnType<typeof within> | typeof screen = screen;
      if (surface === "detail") {
        const settings = await screen.findByRole("button", {
          name: "Encounter actions",
        });
        await waitFor(() => expect(settings).toBeEnabled());
        fireEvent.click(settings);
        fireEvent.click(
          await screen.findByRole("menuitem", { name: "Edit encounter" }),
        );
        editor = within(await screen.findByRole("dialog", { name: "Settings" }));
      }
      const name = await editor.findByLabelText("Name");
      fireEvent.change(name, { target: { value: "My name" } });

      const renamed = {
        ...serverEncounter,
        note: "Fresh note",
        encounter: { ...serverEncounter.encounter, slug: "renamed-ambush" },
      };
      const replacement = {
        ...serverEncounter,
        encounter: {
          ...serverEncounter.encounter,
          encounter_key: "encounter_other",
          name: "Replacement",
        },
      };
      if (surface === "direct link") {
        apiMocks.getEncounter.mockRejectedValueOnce(new Error("Read unavailable"));
      }
      apiMocks.getEncounter.mockImplementation(async (ref) =>
        ref === "encounter_ambush" ? renamed : replacement,
      );
      await act(async () =>
        queryClient.invalidateQueries({
          queryKey: ["encounter", "encounter_ambush"],
          exact: true,
        }),
      );
      expect(apiMocks.getEncounter).toHaveBeenLastCalledWith(
        "encounter_ambush",
        expect.any(AbortSignal),
      );
      expect(name).toHaveValue("My name");
      if (surface === "direct link") {
        fireEvent.click(
          await within(
            await screen.findByRole("dialog", { name: "Settings" }),
          ).findByRole("button", { name: "Retry encounter" }),
        );
      }
      await waitFor(() =>
        expect(markdownSource(editor.getByLabelText("Note"))).toBe("Fresh note"),
      );
      expect(apiMocks.getEncounter).toHaveBeenLastCalledWith(
        "encounter_ambush",
        expect.any(AbortSignal),
      );
      expect(editor.getByLabelText("Name")).toBe(name);
      fireEvent.click(editor.getByRole("button", { name: "Save" }));
      await waitFor(() =>
        expect(apiMocks.updateEncounter).toHaveBeenCalledExactlyOnceWith(
          "encounter_ambush",
          {
            name: { expected: "Ambush", value: "My name" },
          },
        ),
      );
      if (surface === "direct link") {
        await waitFor(() =>
          expect(location.pathname).toBe("/encounters/renamed-ambush"),
        );
        view.unmount();
        render(<DirectEncounterEditor route={{ slug: "ambush" }} />, { wrapper });
        await waitFor(() =>
          expect(screen.getByLabelText("Name")).toHaveValue("Replacement"),
        );
        expect(apiMocks.getEncounter).toHaveBeenLastCalledWith(
          "ambush",
          expect.any(AbortSignal),
        );
      }
    },
  );

  it("does not bind a new route to the late refresh of the previous encounter", async () => {
    const saving = deferred<{ encounter_key: string }>();
    apiMocks.updateEncounter.mockReturnValueOnce(saving.promise);
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, staleTime: Infinity } },
    });
    const wrapper = queryClientWrapper(queryClient);
    const previous = render(<DirectEncounterEditor route={{ slug: "ambush" }} />, {
      wrapper,
    });
    fireEvent.change(await screen.findByLabelText("Name"), {
      target: { value: "Saved name" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(apiMocks.updateEncounter).toHaveBeenCalledOnce());
    previous.unmount();

    const lookup = deferred<EncounterDetailViewDto>();
    const saved = {
      ...serverEncounter,
      encounter: { ...serverEncounter.encounter, name: "Saved name", slug: "renamed" },
    };
    const replacement = {
      ...serverEncounter,
      encounter: {
        ...serverEncounter.encounter,
        encounter_key: "encounter_other",
        name: "Replacement",
      },
    };
    apiMocks.getEncounter.mockImplementation(async (ref) =>
      ref === "ambush"
        ? lookup.promise
        : ref === "encounter_ambush"
          ? saved
          : replacement,
    );
    render(<DirectEncounterEditor route={{ slug: "ambush" }} />, { wrapper });
    await waitFor(() =>
      expect(
        apiMocks.getEncounter.mock.calls.filter(([ref]) => ref === "ambush"),
      ).toHaveLength(2),
    );

    await act(async () => saving.resolve({ encounter_key: "encounter_ambush" }));
    await waitFor(() =>
      expect(queryClient.getQueryData(["encounter", "encounter_ambush"])).toEqual(
        saved,
      ),
    );
    expect(screen.queryByLabelText("Name")).not.toBeInTheDocument();

    await act(async () => lookup.resolve(replacement));
    expect(await screen.findByLabelText("Name")).toHaveValue("Replacement");
    expect(queryClient.getQueryData(["encounter", "encounter_other"])).toEqual(
      replacement,
    );
  });

  it("preserves the dirty original and uses refreshed untouched values for explicit clears", async () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onRefreshConflict = vi.fn();
    const summary = encounterIndexFixture().encounters[0];
    const view = render(
      <EditEncounterForm
        encounter={summary}
        encounterNote="Initial note"
        onSave={onSave}
        onRefreshConflict={onRefreshConflict}
      />,
      { wrapper: queryClientWrapper() },
    );
    const name = screen.getByLabelText("Name");
    fireEvent.change(name, { target: { value: "My name" } });
    view.rerender(
      <EditEncounterForm
        encounter={{ ...summary, name: "New server name", archived: true }}
        encounterNote=" New server note "
        onSave={onSave}
        onRefreshConflict={onRefreshConflict}
      />,
    );
    expect(name).toHaveValue("My name");
    const note = screen.getByLabelText("Note");
    expect(markdownSource(note)).toBe(" New server note ");
    replaceMarkdown(note, "");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(onSave).toHaveBeenCalledExactlyOnceWith({
        name: { expected: "Ambush", value: "My name" },
        note: { expected: " New server note ", value: null },
      }),
    );
  });

  it("reviews conflicting encounter fields without rebasing the other drafts", async () => {
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: { ...serverEncounter.encounter, name: "Other name" },
        note: "Other note",
      };
      throw new AtlasApiError(409, "Conflicting settings", {
        code: "saved_edit_conflict",
        message: "Conflicting settings",
        details: { fields: ["name", "note"] },
      });
    });
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: { ...serverEncounter.encounter, name: "Newer name" },
      };
      throw new AtlasApiError(409, "Conflicting settings", {
        code: "saved_edit_conflict",
        message: "Conflicting settings",
        details: { fields: ["name"] },
      });
    });
    render(<DirectEncounterEditor route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const name = await screen.findByLabelText("Name");
    fireEvent.change(name, { target: { value: "My name" } });
    replaceMarkdown(screen.getByLabelText("Note"), "My note");
    fireEvent.change(screen.getByLabelText("Description"), {
      target: { value: "My description" },
    });
    const save = screen.getByRole("button", { name: "Save" });
    fireEvent.click(save);
    const keepName = await screen.findByRole("button", { name: "Keep mine for Name" });
    expect(apiMocks.getEncounter).toHaveBeenCalledWith(
      "encounter_ambush",
      expect.any(AbortSignal),
    );
    expect(
      within(screen.getByRole("group", { name: "Name" })).getByText("Other name", {
        exact: false,
      }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("group", { name: "Description" }),
    ).not.toBeInTheDocument();
    expect(name).toHaveValue("My name");
    expect(save).toBeDisabled();

    fireEvent.click(keepName);
    expect(name).toHaveFocus();
    expect(save).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Use saved Note" }));
    expect(markdownSource(screen.getByLabelText("Note"))).toBe("Other note");
    expect(screen.getByLabelText("Description")).toHaveValue("My description");
    expect(apiMocks.updateEncounter).toHaveBeenCalledOnce();

    fireEvent.click(save);
    await waitFor(() =>
      expect(apiMocks.updateEncounter).toHaveBeenNthCalledWith(2, "encounter_ambush", {
        name: { expected: "Other name", value: "My name" },
        description: { expected: "Road fight", value: "My description" },
      }),
    );
    const keepNewer = await screen.findByRole("button", { name: "Keep mine for Name" });
    expect(
      within(screen.getByRole("group", { name: "Name" })).getByText("Newer name", {
        exact: false,
      }),
    ).toBeInTheDocument();
    fireEvent.click(keepNewer);
    expect(apiMocks.updateEncounter).toHaveBeenCalledTimes(2);
    fireEvent.click(save);
    await waitFor(() =>
      expect(apiMocks.updateEncounter).toHaveBeenNthCalledWith(3, "encounter_ambush", {
        name: { expected: "Newer name", value: "My name" },
        description: { expected: "Road fight", value: "My description" },
      }),
    );
  });

  it("keeps the settings dialog draft after a failed conflict refresh and retries only the read", async () => {
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: { ...serverEncounter.encounter, name: "Other name" },
      };
      apiMocks.getEncounter.mockRejectedValueOnce(new Error("Read unavailable"));
      throw new AtlasApiError(409, "Conflicting settings", {
        code: "saved_edit_conflict",
        message: "Conflicting settings",
        details: { fields: ["name"] },
      });
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const settings = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(settings).toBeEnabled());
    fireEvent.click(settings);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Settings" }));
    const name = dialog.getByLabelText("Name");
    fireEvent.change(name, { target: { value: "My name" } });
    const save = dialog.getByRole("button", { name: "Save" });
    fireEvent.click(save);
    const retry = await dialog.findByRole("button", {
      name: "Retry loading saved values",
    });
    expect(name).toHaveValue("My name");
    expect(save).toBeDisabled();
    expect(
      dialog.queryByRole("button", { name: "Keep mine for Name" }),
    ).not.toBeInTheDocument();

    fireEvent.click(retry);
    fireEvent.click(await dialog.findByRole("button", { name: "Keep mine for Name" }));
    expect(name).toHaveValue("My name");
    expect(apiMocks.updateEncounter).toHaveBeenCalledOnce();
    expect(apiMocks.getEncounter.mock.calls.slice(-2)).toEqual([
      ["encounter_ambush", expect.any(AbortSignal)],
      ["encounter_ambush", expect.any(AbortSignal)],
    ]);

    fireEvent.click(save);
    await waitFor(() =>
      expect(apiMocks.updateEncounter).toHaveBeenNthCalledWith(2, "encounter_ambush", {
        name: { expected: "Other name", value: "My name" },
      }),
    );
  });

  it("loads the participant condition catalog with the largest safe encounter revision", async () => {
    setEncounterDetail({
      ...encounterDetailFixture(),
      revision: Number.MAX_SAFE_INTEGER,
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    expect(await screen.findByLabelText("HP summary")).toHaveTextContent("10/12");
    await waitFor(() =>
      expect(apiMocks.getEncounterConditionDefinitions).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.any(AbortSignal),
        {
          expected_revision: Number.MAX_SAFE_INTEGER,
          expected_artifact_generation: "generation-a",
        },
      ),
    );
  });

  it("selects roster participants without setting the turn, then supports explicit turn", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await screen.findByLabelText("Goblin HP");
    const goblinRow = rosterRow("Goblin");
    expect(goblinRow).toHaveClass("encounter-roster__row--current");
    expect(within(goblinRow).queryByText("Current turn")).not.toBeInTheDocument();
    expect(
      within(goblinRow).getByRole("button", { name: "Goblin, Current turn" }),
    ).toHaveAttribute("aria-current", "true");
    expect(within(goblinRow).getByLabelText("Goblin HP")).toHaveTextContent(/^15$/);
    const kyraRow = (await screen.findByText("Kyra")).closest("button");
    if (!kyraRow) {
      throw new Error("Kyra roster row was not rendered");
    }
    fireEvent.click(kyraRow);
    await screen.findByText("PC");
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();

    fireEvent.click(rosterRow("Goblin").querySelector(".encounter-roster__select")!);
    await waitFor(() =>
      expect(screen.getByLabelText("HP summary")).toHaveTextContent("10/12"),
    );
    apiMocks.setEncounterTurn.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        current_turn_participant_key: "participant_b",
      };
      return { encounter_key: "encounter_ambush" };
    });
    fireEvent.click(screen.getByRole("button", { name: "Actions for Kyra" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Set turn to Kyra" }));
    await waitFor(() =>
      expect(apiMocks.setEncounterTurn).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        {
          participant_key: "participant_b",
        },
      ),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("HP summary")).toHaveTextContent("24/24"),
    );
    expect(rosterRow("Kyra")).toHaveClass("encounter-roster__row--selected");
    expect(rosterRow("Kyra")).toHaveClass("encounter-roster__row--current");
  });

  it.each([
    { name: "Goblin", key: "participant_a", neighbor: "Kyra", only: false },
    { name: "Kyra", key: "participant_b", neighbor: "Goblin", only: false },
    { name: "Goblin", key: "participant_a", neighbor: null, only: true },
  ])(
    "removes $name directly and restores adjacent focus (only=$only)",
    async ({ name, key, neighbor, only }) => {
      if (only)
        setEncounterDetail({
          ...serverEncounter,
          participants: [serverEncounter.participants[0]],
        });
      let complete!: () => void;
      apiMocks.removeEncounterParticipant.mockImplementation(
        () =>
          new Promise((resolve) => {
            complete = () => {
              const participants = serverEncounter.participants.filter(
                (p) => p.participant_key !== key,
              );
              serverEncounter = {
                ...serverEncounter,
                participants,
                current_turn_participant_key: participants[0]?.participant_key,
              };
              resolve({ encounter_key: "encounter_ambush" });
            };
          }),
      );
      render(<EncounterDetailView route={{ slug: "ambush" }} />, {
        wrapper: queryClientWrapper(),
      });
      const remove = await screen.findByRole("button", {
        name: `Remove ${name}`,
      });
      remove.focus();
      fireEvent.click(remove);
      fireEvent.click(remove);
      await waitFor(() =>
        expect(apiMocks.removeEncounterParticipant).toHaveBeenCalledExactlyOnceWith(
          "encounter_ambush",
          key,
        ),
      );
      expect(screen.queryByRole("dialog", { name: `Remove ${name}?` })).toBeNull();
      expect(remove).toHaveAttribute("aria-disabled", "true");
      expect(remove).toHaveFocus();
      fireEvent.click(remove);
      expect(remove).toBeInTheDocument();
      await act(async () => complete());
      await waitFor(() => expect(remove).not.toBeInTheDocument());
      if (neighbor)
        expect(
          rosterRow(neighbor).querySelector("[data-participant-key]"),
        ).toHaveFocus();
      else
        expect(screen.getByRole("button", { name: "Add participants" })).toHaveFocus();
      expect(apiMocks.removeEncounterParticipant).toHaveBeenCalledOnce();
    },
  );

  it("retains a failed direct removal and permits retry on the same button", async () => {
    apiMocks.removeEncounterParticipant.mockRejectedValueOnce(
      new Error("Removal did not save"),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const remove = await screen.findByRole("button", {
      name: "Remove Goblin",
    });
    remove.focus();
    fireEvent.click(remove);
    await screen.findByText(
      "Couldn’t confirm this change. Check the current values before trying again.",
    );
    expect(within(rosterRow("Goblin")).getByRole("alert")).toHaveTextContent(
      "Try removing again.",
    );
    expect(remove).toBeInTheDocument();
    expect(remove).toHaveFocus();
    await waitFor(() => expect(remove).toBeEnabled());
    expect(screen.queryByRole("dialog", { name: "Remove Goblin?" })).toBeNull();
    apiMocks.removeEncounterParticipant.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        participants: [serverEncounter.participants[1]],
        current_turn_participant_key: "participant_b",
      };
      return { encounter_key: "encounter_ambush" };
    });
    fireEvent.click(remove);
    await waitFor(() =>
      expect(apiMocks.removeEncounterParticipant).toHaveBeenCalledTimes(2),
    );
    await waitFor(() => expect(remove).not.toBeInTheDocument());
    expect(apiMocks.removeEncounterParticipant.mock.calls).toEqual([
      ["encounter_ambush", "participant_a"],
      ["encounter_ambush", "participant_a"],
    ]);
  });

  it("retries a committed removal's refresh without repeating the removal", async () => {
    apiMocks.removeEncounterParticipant.mockImplementation(async () => {
      serverEncounter = {
        ...serverEncounter,
        participants: [serverEncounter.participants[1]],
        current_turn_participant_key: "participant_b",
      };
      apiMocks.getEncounter.mockRejectedValueOnce(new Error("Refresh disconnected"));
      return { encounter_key: "encounter_ambush" };
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const remove = await screen.findByRole("button", {
      name: "Remove Goblin",
    });
    remove.focus();
    fireEvent.click(remove);
    const retry = await screen.findByRole("button", {
      name: "Retry encounter refresh",
    });
    expect(remove).toBeDisabled();
    expect(remove).toBeInTheDocument();
    retry.focus();
    fireEvent.click(retry);
    await waitFor(() => expect(remove).not.toBeInTheDocument());
    expect(apiMocks.removeEncounterParticipant).toHaveBeenCalledOnce();
    // Retry now owns focus; a completed removal must not steal it back to a row.
    expect(rosterRow("Kyra").querySelector("[data-participant-key]")).not.toHaveFocus();
  });

  it("advances turns from the roster play control", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Next turn" })).not.toBeDisabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Next turn" }));
    await waitFor(() =>
      expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledWith("encounter_ambush", {
        request_id: expect.any(String),
        expected_revision: 0,
      }),
    );
  });
  it("starts the first turn without announcing a round before the receipt", async () => {
    setEncounterDetail({
      ...encounterDetailFixture(),
      current_turn_participant_key: undefined,
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Start turn" })).not.toBeDisabled(),
    );
    expect(screen.queryByText(/^Round 1/)).not.toBeInTheDocument();
    apiMocks.advanceEncounterTurn.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: {
          ...serverEncounter.encounter,
          current_turn_participant_name: "Goblin",
        },
        current_turn_participant_key: "participant_a",
      };
      return { encounter_key: "encounter_ambush", boundary_key: "original-turn" };
    });
    fireEvent.click(screen.getByRole("button", { name: "Start turn" }));
    await waitFor(() =>
      expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledWith("encounter_ambush", {
        request_id: expect.any(String),
        expected_revision: 0,
      }),
    );
    expect(await screen.findByText("Round 1 · Goblin’s turn")).toBeVisible();
  });

  it("reveals the canonical next participant at the top of the reader after refresh", async () => {
    vi.mocked(Grid.useBreakpoint).mockReturnValue({ xs: true, md: false, xl: false });
    apiMocks.advanceEncounterTurn.mockImplementation(async () => {
      serverEncounter = {
        ...serverEncounter,
        current_turn_participant_key: "participant_b",
      };
      return { encounter_key: "encounter_ambush", boundary_key: "original-turn" };
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Next turn" })).toBeEnabled(),
    );
    fireEvent.click(document.querySelector('[data-participant-key="participant_a"]')!);
    const back = await screen.findByRole("button", { name: "Back to roster" });
    const reader = document.querySelector<HTMLElement>(".encounter-record-pane")!;
    reader.scrollTop = 883;
    fireEvent.click(
      within(back.parentElement!).getByRole("button", { name: "Next turn" }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("HP summary")).toHaveTextContent("24/24"),
    );
    expect(reader.scrollTop).toBe(0);
    expect(within(reader).getByRole("heading", { name: "Kyra" })).toBeVisible();
    expect(rosterRow("Kyra")).toHaveClass("encounter-roster__row--selected");
  });

  it("returns to the original roster position after scrolling the participant and advancing turn", async () => {
    vi.mocked(Grid.useBreakpoint).mockReturnValue({ xs: true, md: false, xl: false });
    const scrollTo = vi.spyOn(window, "scrollTo").mockImplementation(() => {});
    const scrollY = vi.spyOn(window, "scrollY", "get").mockReturnValue(160);
    try {
      apiMocks.advanceEncounterTurn.mockImplementation(async () => {
        serverEncounter = {
          ...serverEncounter,
          current_turn_participant_key: "participant_b",
        };
        return { encounter_key: "encounter_ambush", boundary_key: "original-turn" };
      });
      const { container } = render(<EncounterDetailView route={{ slug: "ambush" }} />, {
        wrapper: queryClientWrapper(),
      });
      await screen.findByLabelText("HP summary");
      const roster = container.querySelector<HTMLElement>(
        ".encounter-roster__participants",
      )!;
      roster.scrollTop = 85;
      fireEvent.click(roster.querySelector('[data-participant-key="participant_a"]')!);
      const back = await screen.findByRole("button", { name: "Back to roster" });
      scrollY.mockReturnValue(940);
      roster.scrollTop = 0;
      container.querySelector<HTMLElement>(".encounter-record-pane")!.scrollTop = 600;
      fireEvent.click(
        within(back.parentElement!).getByRole("button", { name: "Next turn" }),
      );
      await waitFor(() =>
        expect(screen.getByLabelText("HP summary")).toHaveTextContent("24/24"),
      );
      fireEvent.click(back);
      await waitFor(() => expect(scrollTo).toHaveBeenLastCalledWith({ top: 160 }));
      expect(roster.scrollTop).toBe(85);
      expect(
        roster.querySelector('[data-participant-key="participant_b"]'),
      ).toHaveFocus();
    } finally {
      scrollY.mockRestore();
      scrollTo.mockRestore();
    }
  });

  it.each([false, true])(
    "recovers the exact committed Next turn after a failed canonical read (reminders=%s)",
    async (reminders) => {
      vi.mocked(Grid.useBreakpoint).mockReturnValue({ xs: true, md: false, xl: false });
      if (reminders) setupPersistentReview();
      const initial = encounterDetailFixture();
      apiMocks.getEncounter
        .mockResolvedValueOnce(initial)
        .mockRejectedValueOnce(new Error("Artifact unavailable"))
        .mockResolvedValue({
          ...initial,
          current_turn_participant_key: "participant_b",
        });
      render(<EncounterDetailView route={{ slug: "ambush" }} />, {
        wrapper: queryClientWrapper(),
      });
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Next turn" })).toBeEnabled(),
      );
      fireEvent.click(
        document.querySelector('[data-participant-key="participant_a"]')!,
      );
      const back = await screen.findByRole("button", { name: "Back to roster" });
      fireEvent.click(
        within(back.parentElement!).getByRole("button", { name: "Next turn" }),
      );
      await screen.findByText("Saved, but the encounter could not refresh");
      expect(screen.getByLabelText("HP summary")).toHaveTextContent("10/12");
      fireEvent.click(screen.getByRole("button", { name: "Retry encounter refresh" }));
      if (reminders) {
        const dialog = await screen.findByRole("dialog", { name: "Turn reminders" });
        expect(rosterRow("Goblin")).toHaveClass("encounter-roster__row--selected");
        fireEvent.click(within(dialog).getAllByRole("button", { name: "Close" })[0]);
      }
      await waitFor(() =>
        expect(screen.getByLabelText("HP summary")).toHaveTextContent("24/24"),
      );
      expect(rosterRow("Kyra")).toHaveClass("encounter-roster__row--selected");
      expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
      expect(apiMocks.getEncounter).toHaveBeenCalledTimes(3);
    },
  );

  it("dims and restores a roster row without changing initiative or the current turn", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const actions = await screen.findByRole("button", { name: "Actions for Goblin" });
    await waitFor(() => expect(actions).toBeEnabled());
    fireEvent.click(actions);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Dim in roster" }));
    await waitFor(() =>
      expect(rosterRow("Goblin")).toHaveClass("encounter-roster__row--dimmed"),
    );
    expect(apiMocks.updateEncounterParticipant).toHaveBeenLastCalledWith(
      "encounter_ambush",
      "participant_a",
      { expected_revision: 0, hidden: true },
    );
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Goblin, Current turn, Dimmed" }),
    ).toHaveAttribute("aria-current", "true");
    await waitFor(() => expect(actions).toBeEnabled());
    fireEvent.click(actions);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Show normally" }));
    await waitFor(() =>
      expect(rosterRow("Goblin")).not.toHaveClass("encounter-roster__row--dimmed"),
    );
    expect(apiMocks.updateEncounterParticipant).toHaveBeenLastCalledWith(
      "encounter_ambush",
      "participant_a",
      { expected_revision: 1, hidden: false },
    );
    expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledTimes(2);
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
  });

  it("reorders from the keyboard drag handle using the existing participant reorder contract", async () => {
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(
      function (this: HTMLElement) {
        const top = this.dataset.participantKey === "participant_b" ? 100 : 0;
        return {
          x: 0,
          y: top,
          top,
          bottom: top + 80,
          left: 0,
          right: 300,
          width: 300,
          height: 80,
          toJSON() {},
        };
      },
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const handle = await screen.findByRole("button", { name: "Reorder Kyra" });
    handle.focus();
    fireEvent.keyDown(handle, { code: "Space", key: " " });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1);
    });
    fireEvent.keyDown(document, { code: "ArrowUp", key: "ArrowUp" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1);
    });
    fireEvent.keyDown(document, { code: "Space", key: " " });
    await waitFor(() =>
      expect(apiMocks.reorderEncounterParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        {
          participant_key: "participant_b",
          target_participant_key: "participant_a",
          placement: "before",
        },
      ),
    );
  });

  it("uses distinct form identities after Add PC cancellation and encounter settings", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add participants" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add participants" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Enter manually" }));
    const add = await screen.findByRole("dialog", { name: "Add PC" });
    const previousId = within(add).getByLabelText("Name").id;
    fireEvent.click(within(add).getByRole("button", { name: "Cancel" }));
    fireEvent.click(await screen.findByRole("button", { name: "Encounter actions" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    const edit = await screen.findByRole("dialog", { name: "Settings" });
    const input = within(edit).getByLabelText("Name");
    expect(input.id).not.toBe(previousId);
    const label = within(edit).getByText("Name", {
      selector: "label",
    }) as HTMLLabelElement;
    expect(label.control).toBe(input);
    expect(document.querySelectorAll(`[id="${input.id}"]`)).toHaveLength(1);
  });

  it("selects a focused roster row and commits initiative on Enter without setting turn", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await screen.findByText("Kyra");
    const kyra = rosterRow("Kyra");
    const select = within(kyra).getByRole("button", { name: "Kyra" });
    select.focus();
    expect(select).toHaveFocus();
    fireEvent.click(select);
    expect(await screen.findByLabelText("HP summary")).toHaveTextContent("24/24");
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
    const initiative = within(kyra).getByLabelText("Kyra initiative total");
    fireEvent.change(initiative, { target: { value: "18" } });
    fireEvent.keyDown(initiative, { key: "Enter" });
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_b",
        { expected_revision: 0, initiative: 18 },
      ),
    );
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
  });

  it("renders runtime action budget and speed projections", async () => {
    const initial = encounterDetailFixture();
    const body = initial.participants[0].presentation!.body;
    if (body.kind !== "creature") throw new Error("Expected creature fixture");
    initial.participants[0].turn_resources = turnResourcesFixture(
      2,
      body.value.runtime!.action_budget!.actions,
    );
    setEncounterDetail(initial);
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    const runtimeSection = await screen.findByRole("region", { name: "Turn" });
    expect(
      within(runtimeSection).getByRole("button", { name: "Spend action 1" }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(
      within(runtimeSection).getByRole("button", { name: "Spend action 2" }),
    ).toHaveAttribute("aria-pressed", "true");
    expect(
      within(runtimeSection).queryByRole("button", { name: "Spend action 3" }),
    ).toBeNull();
    expect(
      within(runtimeSection).getByRole("button", {
        name: /Actions: calculation details:/,
      }),
    ).toBeVisible();
    expect(
      within(runtimeSection).getByRole("button", { name: "Spend reaction" }),
    ).toBeVisible();
    const movementSection = screen.getByText("Speed").closest(".record-fact-list");
    if (!(movementSection instanceof HTMLElement)) {
      throw new Error("Movement section was not rendered");
    }

    expect(within(movementSection).getByText("15 feet")).toBeInTheDocument();
    expect(
      within(movementSection).getByLabelText(/Show explanation for Speed:/),
    ).toBeInTheDocument();
    const activitiesSection = screen
      .getByRole("heading", { name: "Strikes" })
      .closest(".actor-reference__activities");
    if (!(activitiesSection instanceof HTMLElement)) {
      throw new Error("Activities section was not rendered");
    }
    expect(within(activitiesSection).getByText("Claw")).toBeInTheDocument();
    expect(
      within(activitiesSection).getByRole("button", { name: "Roll Claw damage" }),
    ).toHaveTextContent("1d6+2 Supplied cutting label");
    expect(within(activitiesSection).queryByText(/\[object Object\]/)).toBeNull();
  });

  it("renders manual PC runtime state without inferred speed rows", async () => {
    const initial = encounterDetailFixture();
    const body = initial.participants[1].presentation!.body;
    if (body.kind !== "creature") throw new Error("Expected creature fixture");
    body.value.perception = { state: "not_applicable", value: null, adjustment: null };
    body.value.abilities = knownFact([]);
    body.value.languages = knownFact([]);
    initial.participants[1].turn_resources = turnResourcesFixture(
      3,
      body.value.runtime!.action_budget!.actions,
      false,
    );
    setEncounterDetail(initial);
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    fireEvent.click((await screen.findByText("Kyra")).closest("button")!);

    const runtimeSection = await screen.findByRole("region", { name: "Turn" });
    expect(
      within(runtimeSection).getByRole("button", { name: "Spend action 3" }),
    ).toBeDisabled();
    expect(
      within(runtimeSection).getByRole("button", { name: "Spend reaction" }),
    ).toBeEnabled();
    expect(screen.queryByText("Speed")).not.toBeInTheDocument();
    expect(screen.queryByText("No speed listed")).not.toBeInTheDocument();
    expect(screen.getByLabelText("HP summary")).toBeVisible();
    expect(screen.queryByRole("navigation", { name: "Creature sections" })).toBeNull();
  });

  it("edits the selected participant in the participant sheet", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    const kyraRow = (await screen.findByText("Kyra")).closest("button");
    if (!kyraRow) {
      throw new Error("Kyra roster row was not rendered");
    }
    fireEvent.click(kyraRow);

    const hpInput = await openHpEditor();
    expect(hpInput).toHaveValue("24");
    fireEvent.change(hpInput, { target: { value: "20" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_b",
        expect.objectContaining({
          action: { kind: "set_values", current: { input: "20" } },
        }),
      ),
    );
  });

  it("keeps combat controls visible and saves participant settings once", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const participantHeading = await screen.findByRole("heading", { name: "Goblin" });
    expect(
      participantHeading
        .closest(".encounter-reference__header")
        ?.querySelector(".record-reference__kind"),
    ).toHaveTextContent("Creature");
    const summary = await screen.findByLabelText("HP summary");
    expect(screen.getByRole("button", { name: "Damage" })).toBeVisible();
    expect(screen.queryByLabelText("HP")).toBeNull();
    expect(screen.queryByLabelText("Participant name")).toBeNull();
    expect(
      summary.compareDocumentPosition(
        screen.getByRole("heading", { name: "Strikes" }),
      ) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    fireEvent.click(
      await screen.findByRole("button", { name: "Participant settings" }),
    );
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit participant" }));
    const dialog = await screen.findByRole("dialog", { name: "Participant settings" });
    fireEvent.change(within(dialog).getByLabelText("Participant name"), {
      target: { value: "Goblin Scout" },
    });
    expect(apiMocks.updateEncounterParticipant).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          display_name: "Goblin Scout",
          expected_revision: 0,
        }),
      ),
    );
    await waitFor(() => expect(dialog).not.toBeVisible());
  });

  it("preserves maximum override and reset intent through HP controls", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    const maximum = await openHpEditor("Maximum HP");
    fireEvent.change(maximum, { target: { value: "30" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          action: { kind: "set_values", maximum: { input: "30" } },
        }),
      ),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit HP" })).not.toBeInTheDocument(),
    );
    await openHpEditor("Maximum HP");
    fireEvent.click(screen.getByRole("button", { name: "Use creature default" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          action: { kind: "use_derived_maximum" },
        }),
      ),
    );

    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit HP" })).not.toBeInTheDocument(),
    );
  });

  it("preserves adjustment intent through participant settings", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(
      await screen.findByRole("button", { name: "Participant settings" }),
    );
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit participant" }));
    await selectOption(conditionCombobox("Adjustment"), "Elite");
    fireEvent.click(
      within(screen.getByRole("dialog", { name: "Participant settings" })).getByRole(
        "button",
        { name: "Save" },
      ),
    );
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        { expected_revision: 0, participant_variant: "elite" },
      ),
    );
  });

  it("lets the GM explicitly choose Normal when the source adjustment is unknown", async () => {
    serverEncounter.participants[0].variant_origin = "inherited_unknown";
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(
      await screen.findByRole("button", { name: "Choose an adjustment" }),
    );
    let dialog = await screen.findByRole("dialog", { name: "Participant settings" });
    fireEvent.change(within(dialog).getByLabelText("Participant name"), {
      target: { value: "Goblin Scout" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        { expected_revision: 0, display_name: "Goblin Scout" },
      ),
    );
    await waitFor(() => expect(dialog).not.toBeVisible());

    fireEvent.click(screen.getByRole("button", { name: "Choose an adjustment" }));
    dialog = await screen.findByRole("dialog", { name: "Participant settings" });
    await selectOption(conditionCombobox("Adjustment"), "Normal");
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        { expected_revision: 1, participant_variant: "normal" },
      ),
    );
  });

  it("reloads saved current HP without reapplying edit intent", async () => {
    const { unmount } = render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "8" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          action: { kind: "set_values", current: { input: "8" } },
        }),
      ),
    );
    unmount();
    setEncounterDetail(
      encounterDetailFixture("participant_a", {
        current_hp: 8,
        hp_origin: "derived_edited",
      }),
    );
    apiMocks.applyEncounterHpAction.mockClear();
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    expect(await screen.findByLabelText("HP summary")).toHaveTextContent("8/12");
    expect(apiMocks.applyEncounterHpAction).not.toHaveBeenCalled();
    expect(within(rosterRow("Goblin")).getByLabelText("Goblin HP")).toHaveTextContent(
      /^13$/,
    );
  });

  it("resets participant editor drafts when selecting another participant", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.change(await openHpEditor("Maximum HP"), { target: { value: "999" } });
    fireEvent.click(rosterRow("Kyra").querySelector(".encounter-roster__select")!);
    expect(await screen.findByLabelText("HP summary")).toHaveTextContent("24/24");
    expect(screen.queryByLabelText("Maximum HP")).toBeNull();
    expect(await openHpEditor("Maximum HP")).toHaveValue("24");
    expect(apiMocks.applyEncounterHpAction).not.toHaveBeenCalled();
  });

  it("returns focus to the encounter cog when a recovery review is canceled", async () => {
    apiMocks.previewEncounterRecovery.mockResolvedValue({
      encounter_key: "encounter_ambush",
      encounter_revision: 0,
      participants: [],
      changes: [],
      can_apply: false,
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const cog = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(cog).toBeEnabled());
    fireEvent.click(cog);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rest overnight" }));
    const dialog = await screen.findByRole("dialog", { name: "Rest overnight" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(cog).toHaveFocus());
  });

  it("refreshes a conflicting recovery preview while retaining the draft for explicit reopening", async () => {
    apiMocks.previewEncounterRecovery.mockImplementation(async (_key, request) => ({
      encounter_key: serverEncounter.encounter.encounter_key,
      encounter_revision: request.expected_encounter_revision,
      participants: serverEncounter.participants.map((p) => ({
        participant_key: p.participant_key,
        display_name: p.display_name,
        current_hp: p.current_hp,
        resulting_hp: p.current_hp,
        resulting_max_hp: p.max_hp,
        healing: 5,
        changes: [],
        unavailable_reason: null,
      })),
      changes: [],
      can_apply: true,
    }));
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const cog = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(cog).toBeEnabled());
    fireEvent.click(cog);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rest overnight" }));
    const dialog = await screen.findByRole("dialog", { name: "Rest overnight" });
    const amount = (
      await within(dialog).findAllByRole("spinbutton", {
        name: /^HP recovery for /,
      })
    )[0];
    await waitFor(() => expect(amount).toHaveValue("5"));
    apiMocks.previewEncounterRecovery.mockImplementationOnce(async () => {
      serverEncounter = { ...serverEncounter, revision: 9 };
      throw new AtlasApiError(409, "Stale", {
        code: "encounter_turn_conflict",
        message: "Stale",
        retryable: false,
      });
    });
    fireEvent.change(amount, { target: { value: "7" } });
    await within(dialog).findByText(/Close this review and reopen it/);
    expect(amount).toHaveValue("7");
    expect(
      within(dialog).getByRole("button", { name: "Rest overnight" }),
    ).toBeDisabled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(cog).toHaveFocus());
    fireEvent.click(cog);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Rest overnight" }));
    const reopened = await screen.findByRole("dialog", { name: "Rest overnight" });
    await waitFor(() =>
      expect(
        within(reopened).getByRole("button", { name: "Rest overnight" }),
      ).toBeEnabled(),
    );
    expect(apiMocks.previewEncounterRecovery).toHaveBeenLastCalledWith(
      "encounter_ambush",
      expect.objectContaining({ expected_encounter_revision: 9 }),
      expect.any(AbortSignal),
    );
  });

  it("archives and restores the open encounter without disturbing the turn", async () => {
    apiMocks.updateEncounter.mockImplementation(async (key, request) => {
      serverEncounter = {
        ...serverEncounter,
        encounter: { ...serverEncounter.encounter, archived: request.archived!.value },
      };
      return { encounter_key: key };
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const actions = await screen.findByRole("button", { name: "Encounter actions" });
    for (const [label, archived] of [
      ["Archive encounter", true],
      ["Restore encounter", false],
    ] as const) {
      await waitFor(() => expect(actions).toBeEnabled());
      fireEvent.click(actions);
      fireEvent.click(await screen.findByRole("menuitem", { name: label }));
      await waitFor(() =>
        expect(apiMocks.updateEncounter).toHaveBeenLastCalledWith("encounter_ambush", {
          archived: { expected: !archived, value: archived },
        }),
      );
      expect(
        screen.getByRole("button", { name: "Goblin, Current turn" }),
      ).toHaveAttribute("aria-current", "true");
      expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
      expect(apiMocks.advanceEncounterTurn).not.toHaveBeenCalled();
      expect(screen.getByRole("button", { name: "Next turn" })).toBeVisible();
    }
  });

  it("clears a recovered detail archive error before another window restores the encounter", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    apiMocks.updateEncounter.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        encounter: { ...serverEncounter.encounter, archived: true },
      };
      apiMocks.getEncounter.mockRejectedValueOnce(new Error("refresh unavailable"));
      throw new Error("write response lost");
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(client),
    });
    const menu = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(menu).toBeEnabled());
    fireEvent.click(menu);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Archive encounter" }));
    fireEvent.click(
      await screen.findByRole("button", { name: "Retry encounter refresh" }),
    );
    await waitFor(() => expect(menu).toBeEnabled());
    fireEvent.click(menu);
    expect(
      await screen.findByRole("menuitem", { name: "Restore encounter" }),
    ).toBeVisible();
    serverEncounter = {
      ...serverEncounter,
      encounter: { ...serverEncounter.encounter, archived: false },
    };
    await act(() =>
      client.invalidateQueries({ queryKey: ["encounter", "encounter_ambush"] }),
    );
    expect(
      await screen.findByRole("menuitem", { name: "Archive encounter" }),
    ).toBeVisible();
    expect(screen.queryByText("Archive change could not be confirmed")).toBeNull();
    expect(apiMocks.updateEncounter).toHaveBeenCalledOnce();
  });

  it("dismisses linked previews on participant changes and allows reopening", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await openLinkedRule();

    const kyraRow = (await screen.findByText("Kyra")).closest("button");
    if (!kyraRow) {
      throw new Error("Kyra roster row was not rendered");
    }
    fireEvent.click(kyraRow);
    await waitFor(() =>
      expect(screen.queryByLabelText("Reference content")).not.toBeInTheDocument(),
    );

    fireEvent.click(
      within(rosterRow("Goblin")).getByRole("button", {
        name: /^Goblin(?:, Current turn)?$/,
      }),
    );

    await openLinkedRule();
  });

  it("dismisses a linked record preview with Escape", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await openLinkedRule();

    const dialog = screen
      .getByLabelText("Reference content")
      .closest<HTMLElement>('[role="dialog"]')!;
    const heading = within(dialog).getByRole("heading", { level: 2 });
    heading.focus();
    fireEvent.keyDown(heading, { key: "Escape", keyCode: 27 });

    await waitFor(() =>
      expect(screen.queryByLabelText("Reference content")).not.toBeInTheDocument(),
    );
  });

  it("quick lookup renders complete participant detail and refetches after runtime updates", async () => {
    const initial = encounterDetailFixture();
    const activity = initial.participants[0].presentation!.body;
    if (activity.kind !== "creature") throw new Error("expected creature fixture");
    const claw = activity.value.activities.value![0];
    const selected = recordDetailFixture("actors:goblin");
    selected.selected = claw.navigation;
    selected.presentation.identity = { ...selected.record, title: claw.title };
    selected.presentation.body = { kind: "activity", value: claw };
    selected.presentation.content = [
      {
        locator: {
          record: "actors:goblin",
          embedded_path: claw.navigation.embedded_path,
          field: "/system/description/value",
        },
        role: "description",
        source_fingerprint: null,
        body: { kind: "plain", text: "Customized participant Claw prose" },
      },
    ];
    apiMocks.getEncounterReference.mockResolvedValue({
      ...selected,
      artifact_generation: initial.artifact_generation,
    });
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false, staleTime: Infinity } },
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(client),
    });
    fireEvent.click(await screen.findByRole("link", { name: "Claw" }));
    const preview = await screen.findByLabelText("Reference content");
    await waitFor(() =>
      expect(
        within(preview).getByText("Customized participant Claw prose"),
      ).toBeVisible(),
    );
    expect(within(preview).getByText("+12")).toBeVisible();
    expect(apiMocks.getEncounterReference).toHaveBeenCalledWith(
      "encounter_ambush",
      "participant_a",
      expect.objectContaining({
        artifact_generation: initial.artifact_generation,
        expected_encounter_revision: initial.revision,
        selection: {
          address: {
            record_key: claw.navigation.record_key,
            embedded_path: claw.navigation.embedded_path,
            source_fingerprint: claw.navigation.source_fingerprint,
          },
          fields: [],
          passage: claw.navigation.passage,
        },
      }),
      expect.any(AbortSignal),
    );
    expect(apiMocks.getRecordDetail).not.toHaveBeenCalled();
    const updated = { ...encounterDetailFixture(), revision: initial.revision + 1 };
    if (updated.participants[0].presentation!.body.kind !== "creature")
      throw new Error("expected creature fixture");
    updated.participants[0].presentation!.body.value.activities.value![0].attack =
      numberFact(19);
    updated.participants[0].presentation!.body.value.activities.value![0].notes = [
      {
        source: "Elite",
        label: "Elite",
        reason: "Current source adjustment retained.",
      },
    ];
    apiMocks.getEncounterReference.mockResolvedValue({
      ...selected,
      artifact_generation: updated.artifact_generation,
      presentation: {
        ...selected.presentation,
        body: {
          kind: "activity",
          value: updated.participants[0].presentation!.body.value.activities.value![0],
        },
      },
    });
    act(() => client.setQueryData(["encounter", "encounter_ambush"], updated));
    await waitFor(() => expect(within(preview).getByText("+19")).toBeVisible());
    expect(within(preview).queryByText("+12")).toBeNull();
    expect(
      within(preview).getByText("Elite: Current source adjustment retained."),
    ).toBeVisible();
    expect(apiMocks.getEncounterReference).toHaveBeenCalledTimes(2);
    expect(apiMocks.getEncounterReference).toHaveBeenLastCalledWith(
      "encounter_ambush",
      "participant_a",
      expect.objectContaining({
        expected_encounter_revision: 1,
        artifact_generation: "generation-a",
      }),
      expect.any(AbortSignal),
    );
    expect(apiMocks.getEncounterEmbeddedReading).toHaveBeenCalledTimes(2);
    expect(apiMocks.getEncounterEmbeddedReading).toHaveBeenLastCalledWith(
      "encounter_ambush",
      "participant_a",
      expect.objectContaining({
        expected_encounter_revision: updated.revision,
        reading: expect.objectContaining({ selection: { kind: "actor_content" } }),
      }),
      expect.any(AbortSignal),
    );
    expect(apiMocks.getEmbeddedReading).not.toHaveBeenCalled();
    expect(apiMocks.getRecordDetail).not.toHaveBeenCalled();
  });

  it("omits redundant owner breadcrumbs in narrow previews while preserving native selected-record links", async () => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ xs: true, md: false, xl: false });
    const initial = encounterDetailFixture();
    const actor = initial.participants[0].presentation!.body;
    if (actor.kind !== "creature") throw new Error("expected creature fixture");
    const claw = actor.value.activities.value![0];
    const selected = recordDetailFixture("actors:goblin");
    selected.selected = claw.navigation;
    selected.presentation.identity = { ...selected.record, title: claw.title };
    selected.presentation.body = { kind: "activity", value: claw };
    const parent = recordDetailFixture("actors:goblin");
    parent.presentation = initial.participants[0].presentation!;
    if (!initial.artifact_generation)
      throw new Error("Expected the encounter reference generation");
    selected.artifact_generation = initial.artifact_generation;
    parent.artifact_generation = initial.artifact_generation;
    apiMocks.getEncounterReference.mockImplementation(
      (_encounter, _participant, request) =>
        Promise.resolve(
          request.selection.address.embedded_path.length ? selected : parent,
        ),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("link", { name: "Claw" }));
    const preview = await screen.findByLabelText("Reference content");
    expect(
      within(preview).queryByRole("link", {
        name: `Return to ${selected.record.title}`,
      }),
    ).not.toBeInTheDocument();
    const full = screen.getByRole("link", { name: "Open reference full page" });
    const target = new URL(full.getAttribute("href")!, location.origin);
    expect(target.pathname).toBe("/records/actors:goblin");
    expect(
      selectedNavigation(parseSearchParams(target.search), "actors:goblin"),
    ).toEqual(selected.selected);
    const before = window.location.href;
    for (const modifiers of [{ metaKey: true }, { ctrlKey: true }, { button: 1 }])
      expectNativeClick(full, modifiers);
    expect(window.location.href).toBe(before);
    fireEvent.click(full);
    await waitFor(() =>
      expect(window.location.pathname).toBe("/records/" + selected.selected.record_key),
    );
    expect(
      selectedNavigation(
        atlasRouter.latestLocation.search,
        selected.selected.record_key,
      ),
    ).toEqual(selected.selected);
  });

  it("opens condition references with their current participant and condition identity", async () => {
    setEncounterDetail({
      ...encounterDetailFixture("participant_a", { revision: 4 }),
      revision: 17,
    });
    apiMocks.getEncounterReference.mockResolvedValue({
      ...detailFixture("conditionitems:TBSHQspnbcqxsmjL", "Frightened Condition"),
      artifact_generation: "generation-a",
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("link", { name: "Frightened" }));
    await waitFor(() =>
      expect(apiMocks.getEncounterReference).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          condition_id: 7,
          expected_encounter_revision: 17,
          selection: expect.objectContaining({
            address: expect.objectContaining({
              record_key: "conditionitems:TBSHQspnbcqxsmjL",
            }),
          }),
        }),
        expect.any(AbortSignal),
      ),
    );
    expect(apiMocks.getRecordDetail).not.toHaveBeenCalled();
    expect(await screen.findByText("Frightened Condition")).toBeInTheDocument();
  });

  it("renders HP meter segments and threshold states", async () => {
    setEncounterDetail(
      encounterDetailFixture("participant_a", {
        current_hp: 6,
        temporary_hp: 5,
      }),
    );
    const { unmount } = render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    const meter = await screen.findByLabelText("HP remaining: 6/12 +5");
    const currentSegment = meter.querySelector<HTMLElement>(
      ".encounter-hp-meter__current",
    );
    const missingSegment = meter.querySelector<HTMLElement>(
      ".encounter-hp-meter__missing",
    );
    const temporarySegment = meter.querySelector<HTMLElement>(
      ".encounter-hp-meter__temporary",
    );
    expect(currentSegment).not.toBeNull();
    expect(missingSegment).not.toBeNull();
    expect(temporarySegment).not.toBeNull();
    expect(currentSegment).toHaveClass("encounter-hp-meter__current--bloodied");
    expect(currentSegment).not.toHaveClass("encounter-hp-meter__current--critical");
    expect([...meter.children].map((segment) => segment.className)).toEqual([
      "encounter-hp-meter__current encounter-hp-meter__current--bloodied",
      "encounter-hp-meter__temporary",
      "encounter-hp-meter__missing",
    ]);
    function expectPercent(value: string, expected: number) {
      expect(value).toMatch(/%$/);
      // CSSOM serializes percentage values to a limited number of significant digits.
      expect(parseFloat(value)).toBeCloseTo(expected, 4);
    }
    expectPercent(currentSegment!.style.width, 35.29411765);
    expectPercent(temporarySegment!.style.left, 35.29411765);
    expectPercent(temporarySegment!.style.width, 29.41176471);
    expectPercent(missingSegment!.style.left, 64.70588235);
    expectPercent(missingSegment!.style.width, 35.29411765);

    unmount();
    setEncounterDetail(
      encounterDetailFixture("participant_a", {
        current_hp: 3,
        temporary_hp: 0,
      }),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    const criticalMeter = await screen.findByLabelText("HP remaining: 3/12");
    expect(criticalMeter.querySelector(".encounter-hp-meter__current")).toHaveClass(
      "encounter-hp-meter__current--critical",
    );
  });

  it("passes raw HP settings formulas to Rust", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "50 - 7" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        {
          request_id: expect.any(String),
          expected_revision: 0,
          action: { kind: "set_values", current: { input: "50 - 7" } },
        },
      ),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit HP" })).not.toBeInTheDocument(),
    );
    const temp = await openHpEditor("Temporary HP");
    fireEvent.change(temp, { target: { value: "4 + 2" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({ action: { kind: "set_values", temporary: "4 + 2" } }),
      ),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit HP" })).not.toBeInTheDocument(),
    );
    expect(apiMocks.updateEncounterParticipant).not.toHaveBeenCalled();
  });

  it("passes raw HP changes and Enter healing to Rust", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const amount = await screen.findByLabelText("HP change");
    fireEvent.change(amount, { target: { value: "8 + 2" } });
    fireEvent.keyDown(amount, { key: "Enter" });
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({ action: { kind: "heal", amount: "8 + 2" } }),
      ),
    );
    await waitFor(() => expect(amount).toHaveValue(""));
    fireEvent.change(amount, { target: { value: "8 + 2" } });
    fireEvent.click(screen.getByRole("button", { name: "Damage" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({ action: { kind: "damage", amount: "8 + 2" } }),
      ),
    );
    await waitFor(() => expect(amount).not.toBeDisabled());
    fireEvent.change(amount, { target: { value: "3" } });
    fireEvent.click(screen.getByRole("button", { name: "Heal" }));
    await waitFor(() =>
      expect(apiMocks.applyEncounterHpAction).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({ action: { kind: "heal", amount: "3" } }),
      ),
    );
    expect(apiMocks.updateEncounterParticipant).not.toHaveBeenCalled();
  });

  async function retryGoblinComparison() {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const open = await screen.findByRole("button", { name: "Add participants" });
    await waitFor(() => expect(open).toBeEnabled());
    fireEvent.click(open);
    fireEvent.click(
      await screen.findByRole("menuitem", { name: "Add creature or hazard…" }),
    );
    const dialog = within(
      await screen.findByRole("dialog", { name: "Add creature or hazard" }),
    );
    const search = dialog.getByRole("searchbox", { name: "Search records" });
    fireEvent.change(search, { target: { value: "goblin" } });
    fireEvent.keyDown(search, { key: "Enter", keyCode: 13 });
    fireEvent.click((await dialog.findByText("Goblin Warrior")).closest("a")!);
    const retry = await dialog.findByRole("button", { name: "Retry" });
    const add = () => dialog.getByRole("button", { name: "Add" });
    expect(add()).toBeDisabled();
    fireEvent.click(retry);
    return { dialog, search, add };
  }

  it("retires scenario choices when Retry finds a new collection at the same encounter revision", async () => {
    let generation = "generation-a";
    apiMocks.getRecordDetail.mockImplementation(({ record_key }) => {
      const detail = recordDetailFixture(record_key);
      return Promise.resolve({
        ...detail,
        artifact_generation: generation,
        record: {
          ...detail.record,
          creature_display: {
            qualifiers: [],
            uses: [
              { id: "low", label: "Low" },
              { id: "high", label: "High" },
            ],
          },
        },
      });
    });
    apiMocks.searchPage.mockImplementation(async () => ({
      ...searchResultsFixture(),
      artifact_generation: generation,
    }));
    const choice = { record_key: "actors:goblin", initial_adjustment: "normal" };
    apiMocks.compareEncounterAddition.mockImplementation(
      async (encounter_key, { addition, expected_artifact_generation }) => {
        if (generation === "generation-a") {
          generation = "generation-b";
          serverEncounter = { ...serverEncounter, artifact_generation: generation };
        }
        if (
          expected_artifact_generation !== generation ||
          addition.creature_scenario?.artifact_generation !== generation
        )
          throw new AtlasApiError(409, "Source changed", {
            code: "artifact_generation_changed",
            message: "Source changed",
            retryable: false,
          });
        return {
          encounter_key,
          record_key: addition.record_ref,
          revision: serverEncounter.revision,
          artifact_generation: generation,
          current: serverEncounter.difficulty,
          projected: {
            ...serverEncounter.difficulty,
            prepared_creature_choice: choice,
          },
        };
      },
    );
    const { dialog, search, add } = await retryGoblinComparison();
    await dialog.findByText(/Select the creature or hazard again/);
    expect(search).toHaveValue("goblin");
    expect(add()).toBeDisabled();
    fireEvent.click((await dialog.findByText("Goblin Warrior")).closest("a")!);
    await waitFor(() => expect(add()).toBeEnabled());
    fireEvent.click(add());
    await waitFor(() =>
      expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        expect.objectContaining({
          expected_revision: 0,
          expected_artifact_generation: generation,
          creature_scenario: { artifact_generation: generation, expected: choice },
        }),
      ),
    );
    expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledOnce();
  });

  it("rechecks the open encounter after conflicts during comparison and submission", async () => {
    const stale = (revision: number) => {
      serverEncounter = { ...serverEncounter, revision };
      throw new AtlasApiError(409, "Stale", {
        code: "encounter_participant_conflict",
        message: "Stale",
        retryable: false,
      });
    };
    apiMocks.compareEncounterAddition.mockImplementationOnce(async () => stale(7));
    apiMocks.addEncounterRecordParticipant.mockImplementationOnce(async () => stale(8));
    const { search, add } = await retryGoblinComparison();
    for (const revision of [7, 8]) {
      await waitFor(() =>
        expect(apiMocks.compareEncounterAddition).toHaveBeenCalledWith(
          "encounter_ambush",
          expect.objectContaining({ expected_revision: revision }),
          expect.any(AbortSignal),
        ),
      );
      await waitFor(() => expect(add()).toBeEnabled());
      expect(search).toHaveValue("goblin");
      fireEvent.click(add());
      await waitFor(() =>
        expect(apiMocks.addEncounterRecordParticipant).toHaveBeenLastCalledWith(
          "encounter_ambush",
          expect.objectContaining({ expected_revision: revision }),
        ),
      );
    }
    expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledTimes(2);
  });

  async function addGoblinQuantity(dialog: HTMLElement, quantity: number) {
    // The button can still reflect the previous quantity while the form updates.
    fireEvent.change(within(dialog).getByLabelText("Quantity"), {
      target: { value: String(quantity) },
    });
    await waitFor(() =>
      expect(apiMocks.compareEncounterAddition).toHaveBeenLastCalledWith(
        "encounter_ambush",
        expect.objectContaining({
          addition: expect.objectContaining({ record_ref: "actors:goblin", quantity }),
        }),
        expect.any(AbortSignal),
      ),
    );
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Add" })).toBeEnabled(),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
  }

  it("searches before adding a record-backed participant", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Add participants" }),
      ).not.toBeDisabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add participants" }));
    fireEvent.click(
      await screen.findByRole("menuitem", {
        name: "Add creature or hazard…",
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Add creature or hazard",
    });
    const search = within(dialog).getByRole("searchbox", { name: "Search records" });
    fireEvent.change(search, {
      target: { value: "goblin" },
    });
    fireEvent.keyDown(search, { key: "Enter", keyCode: 13 });
    await waitFor(() =>
      expect(apiMocks.searchPage).toHaveBeenCalledWith(
        expect.objectContaining({
          criteria: expect.objectContaining({ query: "goblin" }),
        }),
        expect.any(AbortSignal),
      ),
    );

    const goblinOption = await within(dialog).findByText("Goblin Warrior");
    fireEvent.click(goblinOption.closest("a")!);
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Add" })).toBeEnabled(),
    );
    await waitFor(() =>
      expect(within(dialog).getByText("Normal", { exact: true })).toBeVisible(),
    );
    await selectOption(
      within(dialog).getByRole("combobox", { name: "Adjustment" }),
      "Elite",
    );
    fireEvent.change(within(dialog).getByLabelText("Quantity"), {
      target: { value: "1.5" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add" }));
    await within(dialog).findByText(/whole number/);
    expect(apiMocks.addEncounterRecordParticipant).not.toHaveBeenCalled();
    await addGoblinQuantity(dialog, 2);

    await waitFor(() =>
      expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        {
          request_id: expect.any(String),
          record_ref: "actors:goblin",
          expected_revision: 0,
          expected_artifact_generation: "generation-a",
          quantity: 2,
          participant_variant: "elite",
        },
      ),
    );
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Quantity")).toHaveValue("1"),
    );
    expect(search).toHaveValue("goblin");
    expect(within(dialog).getByText("Added 2 × Goblin Warrior.")).toBeVisible();
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Add" })).toBeEnabled(),
    );
    apiMocks.addEncounterRecordParticipant.mockRejectedValueOnce(
      new Error("Lost response"),
    );
    await addGoblinQuantity(dialog, 3);
    await waitFor(() =>
      expect(apiMocks.addEncounterRecordParticipant).toHaveBeenLastCalledWith(
        "encounter_ambush",
        {
          request_id: expect.any(String),
          record_ref: "actors:goblin",
          expected_revision: 0,
          expected_artifact_generation: "generation-a",
          quantity: 3,
        },
      ),
    );
    const lost = structuredClone(apiMocks.addEncounterRecordParticipant.mock.calls[1]);
    const retry = await within(dialog).findByRole("button", {
      name: "Retry to confirm",
    });
    expect(within(dialog).getByRole("button", { name: "Add" })).toBeDisabled();
    fireEvent.change(within(dialog).getByLabelText("Quantity"), {
      target: { value: "4" },
    });

    fireEvent.click(retry);
    await within(dialog).findByText("Added 3 × Goblin Warrior.");
    const attempts = apiMocks.addEncounterRecordParticipant.mock.calls;
    expect(attempts[0][1].request_id).not.toEqual(attempts[1][1].request_id);
    expect(attempts).toHaveLength(3);
    expect(attempts[2]).toEqual(lost);
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Done" })).toBeEnabled(),
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
    await waitFor(() => expect(dialog).not.toBeVisible());
  }, 10_000);

  it("resets Add once after committed refresh recovery and preserves the next draft across unrelated mutations", async () => {
    apiMocks.getEncounter
      .mockResolvedValueOnce(encounterDetailFixture())
      .mockRejectedValueOnce(new Error("Artifact unavailable"))
      .mockImplementation(() => Promise.resolve(serverEncounter));
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add participants" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add participants" }));
    fireEvent.click(
      await screen.findByRole("menuitem", {
        name: "Add creature or hazard…",
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: "Add creature or hazard",
    });
    const search = within(dialog).getByRole("searchbox", { name: "Search records" });
    fireEvent.change(search, { target: { value: "goblin" } });
    fireEvent.keyDown(search, { key: "Enter", keyCode: 13 });
    fireEvent.click((await within(dialog).findByText("Goblin Warrior")).closest("a")!);
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: "Add" })).toBeEnabled(),
    );
    await addGoblinQuantity(dialog, 2);
    await waitFor(() =>
      expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledWith(
        "encounter_ambush",
        expect.objectContaining({ record_ref: "actors:goblin", quantity: 2 }),
      ),
    );
    await within(dialog).findByText("Saved, but the encounter could not refresh");
    expect(within(dialog).getByLabelText("Quantity")).toHaveValue("2");
    expect(within(dialog).getByRole("button", { name: /Add$/ })).toBeDisabled();
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Retry encounter refresh" }),
    );
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Quantity")).toHaveValue("1"),
    );
    expect(within(dialog).getByText("Added 2 × Goblin Warrior.")).toBeVisible();
    expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledOnce();
    fireEvent.change(within(dialog).getByLabelText("Quantity"), {
      target: { value: "4" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
    await waitFor(() => expect(dialog).not.toBeVisible());
    const initiative = screen.getByLabelText("Kyra initiative total");
    fireEvent.change(initiative, { target: { value: "17" } });
    fireEvent.keyDown(initiative, { key: "Enter" });
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipant).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        "participant_b",
        { expected_revision: 0, initiative: 17 },
      ),
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add participants" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add participants" }));
    fireEvent.click(
      await screen.findByRole("menuitem", {
        name: "Add creature or hazard…",
      }),
    );
    await waitFor(() => expect(dialog).toBeVisible());
    expect(within(dialog).getByLabelText("Quantity")).not.toBeVisible();
    expect(within(dialog).getByLabelText("Adjustment")).not.toBeVisible();
    const reopenedGoblin = await within(dialog).findByText("Goblin Warrior");
    fireEvent.click(reopenedGoblin.closest("a")!);
    await waitFor(() =>
      expect(within(dialog).getByLabelText("Quantity")).toHaveValue("4"),
    );
    expect(apiMocks.getEncounter).toHaveBeenCalledTimes(4);
    expect(apiMocks.addEncounterRecordParticipant).toHaveBeenCalledOnce();
  }, 10_000);

  it("advances first and applies outgoing damage and recovery to their original boundary", async () => {
    const state = setupPersistentReview();
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
    const review = await screen.findByRole("dialog", { name: "Turn reminders" });
    await submitPersistentDamage(review, "4");
    expect(apiMocks.applyEncounterPersistentDamage).toHaveBeenCalledWith(
      "encounter_ambush",
      expect.objectContaining({
        request_id: expect.any(String),
        expected_encounter_revision: 0,
        groups: [
          {
            episode_id: "fire",
            damage: { kind: "table_result", amount: 4 },
          },
        ],
      }),
    );
    await submitPersistentRecovery(review);
    await screen.findByText("Recovered · DC 15");
    expect(screen.getByRole("status", { name: "1d20: 17" })).toBeVisible();
    expect(review).toBeVisible();
    fireEvent.click(within(review).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Turn reminders" }),
      ).not.toBeInTheDocument(),
    );
    expect(apiMocks.recoverEncounterPersistentDamage).toHaveBeenCalledWith(
      "encounter_ambush",
      expect.objectContaining({
        participant_key: "participant_a",
        mode: "end_turn",
        episode_id: "fire",
        expected_encounter_revision: 1,
        boundary_key: "original-turn",
      }),
    );
    expect(state.recoveryResults).toHaveLength(1);
    expect(apiMocks.applyEncounterHpAction).not.toHaveBeenCalled();
    expect(apiMocks.removeEncounterParticipantCondition).not.toHaveBeenCalled();
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
  });

  it("keeps the outgoing creature visible through reminder updates and follows the current turn on dismissal", async () => {
    setupPersistentReview();
    apiMocks.advanceEncounterTurn.mockImplementation(async () => {
      serverEncounter = {
        ...serverEncounter,
        current_turn_participant_key: "participant_b",
      };
      return { encounter_key: "encounter_ambush", boundary_key: "original-turn" };
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await screen.findByRole("button", { name: "Next turn" });
    // A different manually inspected participant must not become the reminder context.
    fireEvent.click(document.querySelector('[data-participant-key="participant_b"]')!);
    fireEvent.click(screen.getAllByRole("button", { name: "Next turn" })[0]);
    const review = await screen.findByRole("dialog", { name: "Turn reminders" });
    const selected = () =>
      document
        .querySelector('[data-participant-key="participant_a"]')
        ?.closest(".encounter-roster__row");
    expect(screen.getByRole("button", { name: "Kyra, Current turn" })).toHaveAttribute(
      "aria-current",
      "true",
    );
    expect(selected()).toHaveClass("encounter-roster__row--selected");
    await submitPersistentDamage(review, "4");
    expect(selected()).toHaveClass("encounter-roster__row--selected");
    fireEvent.click(within(review).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(
        document
          .querySelector('[data-participant-key="participant_b"]')
          ?.closest(".encounter-roster__row"),
      ).toHaveClass("encounter-roster__row--selected"),
    );
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
  });

  it("closing persistent reminders keeps saved damage and never advances twice", async () => {
    setupPersistentReview();
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
    const review = await screen.findByRole("dialog", { name: "Turn reminders" });
    await submitPersistentDamage(review, "2");
    fireEvent.click(within(review).getAllByRole("button", { name: "Close" })[0]);
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Turn reminders" }),
      ).not.toBeInTheDocument(),
    );
    expect(
      screen.queryByRole("button", { name: "Outgoing turn reminders" }),
    ).not.toBeInTheDocument();
    expect(apiMocks.applyEncounterPersistentDamage).toHaveBeenCalledOnce();
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
  });

  it("retains a stale condition draft and requires explicit reload before saving the latest remaining rounds", async () => {
    apiMocks.updateEncounterParticipantCondition.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        revision: 9,
        participants: serverEncounter.participants.map((p) => ({
          ...p,
          conditions: p.conditions.map((c) => ({
            ...c,
            duration: c.duration ? { ...c.duration, amount: 1 } : undefined,
          })),
        })),
      };
      throw new AtlasApiError(409, "Stale", {
        code: "encounter_turn_conflict",
        message: "Stale",
        retryable: false,
      });
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Edit Frightened" }));
    const dialog = await screen.findByRole("dialog", { name: "Edit Frightened" });
    fireEvent.change(within(dialog).getByLabelText("Condition note"), {
      target: { value: "My stale note" },
    });
    await clickConditionApply(dialog);
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        7,
        expect.objectContaining({
          expected_encounter_revision: 0,
          note: "My stale note",
        }),
      ),
    );
    const reload = await within(dialog).findByRole("button", {
      name: "Reload condition",
    });
    expect(within(dialog).getByLabelText("Condition note")).toHaveValue(
      "My stale note",
    );
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    fireEvent.click(reload);
    expect(within(dialog).getByLabelText("Duration amount")).toHaveValue("1");
    fireEvent.change(within(dialog).getByLabelText("Condition note"), {
      target: { value: "Reviewed note" },
    });
    await clickConditionApply(dialog);
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenLastCalledWith(
        "encounter_ambush",
        "participant_a",
        7,
        expect.objectContaining({
          expected_encounter_revision: 9,
          note: "Reviewed note",
          event_intent: "correction",
        }),
      ),
    );
    expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledTimes(2);
    expect(
      apiMocks.updateEncounterParticipantCondition.mock.calls[1][3],
    ).not.toHaveProperty("duration");
  });

  it("validates consecutive Add drafts and allows optional duration to be cleared", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Add Condition" }));
    await selectOption(conditionCombobox("Add condition"), "Sickened");
    await clickConditionApply();
    await waitFor(() =>
      expect(apiMocks.addEncounterParticipantCondition).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          condition_ref: "conditionitems:fesd1n5eVhpCSS18",
          value: 1,
        }),
      ),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Add condition" }),
      ).not.toBeInTheDocument(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add Condition" }));
    await selectOption(conditionCombobox("Add condition"), "Frightened");
    const dialog = screen.getByRole("dialog", { name: "Add condition" });
    const value = await within(dialog).findByLabelText("Condition value");
    for (const invalid of ["", "1.5"]) {
      if (invalid === "1.5") {
        fireEvent.change(value, { target: { value: "1" } });
        await waitFor(() =>
          expect(
            within(dialog).queryByText("Enter a whole number, one or greater."),
          ).toBeNull(),
        );
      }
      fireEvent.change(value, { target: { value: invalid } });
      await within(dialog).findByText("Enter a whole number, one or greater.");
      expect(apiMocks.addEncounterParticipantCondition).toHaveBeenCalledOnce();
    }
    fireEvent.change(value, { target: { value: "2" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add duration" }));
    await selectOption(conditionCombobox("Duration unit"), "minutes");
    const duration = within(dialog).getByLabelText("Duration amount");
    fireEvent.change(duration, { target: { value: "3" } });
    fireEvent.change(duration, { target: { value: "" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove duration" }));
    await waitFor(() => expect(duration).not.toBeVisible());
    await clickConditionApply(dialog);
    await waitFor(() =>
      expect(apiMocks.addEncounterParticipantCondition).toHaveBeenCalledTimes(2),
    );
    expect(apiMocks.addEncounterParticipantCondition.mock.calls[1][2]).toMatchObject({
      condition_ref: "conditionitems:TBSHQspnbcqxsmjL",
      value: 2,
      duration: undefined,
    });
  }, 10_000);

  it("retains a committed condition editor through failed owner read and retries only the read", async () => {
    apiMocks.addEncounterParticipantCondition.mockImplementationOnce(async () => {
      apiMocks.getEncounter.mockRejectedValueOnce(new Error("Owner read unavailable"));
      return { encounter_key: "encounter_ambush" };
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Add Condition" }));
    await selectOption(conditionCombobox("Add condition"), "Sickened");
    const dialog = screen.getByRole("dialog", { name: "Add condition" });
    await clickConditionApply(dialog);
    const retry = await within(dialog).findByRole("button", {
      name: "Retry encounter refresh",
    });
    expect(within(dialog).getByLabelText("Condition value")).toHaveValue("1");
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    fireEvent.click(retry);
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Add condition" }),
      ).not.toBeInTheDocument(),
    );
    expect(apiMocks.addEncounterParticipantCondition).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      "participant_a",
      expect.objectContaining({
        condition_ref: "conditionitems:fesd1n5eVhpCSS18",
        value: 1,
        expected_encounter_revision: 0,
      }),
    );
    expect(apiMocks.getEncounter).toHaveBeenCalledTimes(3);
  });

  it("keeps a saved outgoing damage write through failed canonical refresh without advancing twice", async () => {
    const state = setupPersistentReview();
    state.afterSave = () =>
      apiMocks.getEncounter.mockRejectedValueOnce(new Error("Owner read unavailable"));
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
    const dialog = await screen.findByRole("dialog", { name: "Turn reminders" });
    await submitPersistentDamage(dialog, "3");
    fireEvent.click(
      await within(dialog).findByRole("button", { name: "Retry encounter refresh" }),
    );
    await waitFor(() =>
      expect(
        within(dialog).queryByRole("button", { name: "Retry encounter refresh" }),
      ).not.toBeInTheDocument(),
    );
    expect(await within(dialog).findByText("Total: 3 damage applied")).toBeVisible();
    expect(apiMocks.applyEncounterPersistentDamage).toHaveBeenCalledOnce();
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
  });

  it.each(["damage", "recovery"] as const)(
    "retries failed reminder reads after saved %s without replaying writes or advancement",
    async (action) => {
      const state = setupPersistentReview(action === "recovery");
      const originalReview = apiMocks.getEncounterTurnReview.getMockImplementation()!;
      state.afterSave = () =>
        apiMocks.getEncounterTurnReview.mockRejectedValue(
          new Error("Review unavailable"),
        );
      render(<EncounterDetailView route={{ slug: "ambush" }} />, {
        wrapper: queryClientWrapper(),
      });
      fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
      const dialog = await screen.findByRole("dialog", { name: "Turn reminders" });
      if (action === "damage") await submitPersistentDamage(dialog, "4");
      else await submitPersistentRecovery(dialog);
      const retry = await within(dialog).findByRole("button", {
        name: "Retry turn review",
      });
      expect(within(dialog).getByText("Turn review could not load")).toBeVisible();
      const reads = apiMocks.getEncounterTurnReview.mock.calls.length;
      apiMocks.getEncounterTurnReview.mockImplementation(originalReview);
      fireEvent.click(retry);
      await waitFor(() =>
        expect(
          within(dialog).queryByRole("button", { name: "Retry turn review" }),
        ).not.toBeInTheDocument(),
      );
      expect(apiMocks.getEncounterTurnReview.mock.calls.length).toBeGreaterThan(reads);
      expect(within(dialog).queryByText("Turn review could not load")).toBeNull();
      expect(apiMocks.applyEncounterPersistentDamage).toHaveBeenCalledTimes(
        action === "damage" ? 1 : 0,
      );
      expect(apiMocks.recoverEncounterPersistentDamage).toHaveBeenCalledTimes(
        action === "recovery" ? 1 : 0,
      );
      expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
    },
  );

  it("reconciles a stale turn without silently replaying advancement", async () => {
    apiMocks.advanceEncounterTurn.mockImplementationOnce(async () => {
      serverEncounter = {
        ...serverEncounter,
        revision: 8,
        current_turn_participant_key: "participant_b",
      };
      throw new AtlasApiError(409, "Stale turn", {
        code: "encounter_turn_conflict",
        message: "Stale turn",
        retryable: false,
      });
    });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
    await screen.findAllByText(
      "Encounter changed. Review the refreshed values before retrying your edit.",
    );
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
    expect(
      screen.queryByRole("dialog", { name: "Turn reminders" }),
    ).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Next turn" }));
    await waitFor(() =>
      expect(apiMocks.advanceEncounterTurn).toHaveBeenNthCalledWith(
        2,
        "encounter_ambush",
        { expected_revision: 8, request_id: expect.any(String) },
      ),
    );
    expect(apiMocks.setEncounterTurn).not.toHaveBeenCalled();
  });

  it("keeps ended, manual and unavailable timing facts with direct guarded removal after advancing", async () => {
    const reminders = [
      {
        kind: "duration_ended",
        participant_key: "participant_a",
        participant_name: "Goblin",
        condition_id: 7,
        condition_name: "Frightened",
      },
      {
        kind: "duration_reminder",
        participant_key: "participant_a",
        participant_name: "Goblin",
        condition_id: 8,
        condition_name: "Sickened",
        duration: { amount: 5, unit: "minutes", timing: null },
      },
      {
        kind: "timing_unavailable",
        participant_key: "participant_a",
        participant_name: "Goblin",
        condition_id: 9,
        condition_name: "Prone",
        duration: { amount: 2, unit: "rounds", timing: null },
      },
    ];
    const initialTurnRevision = serverEncounter.revision;
    apiMocks.getEncounterTurnReview.mockImplementation(async () => ({
      encounter_key: "encounter_ambush",
      expected_revision: serverEncounter.revision,
      current_participant_key: "participant_b",
      next_participant_key: "participant_a",
      reminders: [],
      next_turn_unavailable_reason: null,
      incoming: null,
      outgoing: apiMocks.advanceEncounterTurn.mock.calls.length
        ? {
            event: "end" as const,
            source_revision: initialTurnRevision,
            boundary_key: "outgoing",
            participant_key: "participant_a",
            participant_name: "Goblin",
            round_duration_seconds: 6,
            round_number: 1,
            persistent_damage_groups: [],
            reminders,
          }
        : null,
    }));
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Next turn" }));
    const dialog = await screen.findByRole("dialog", { name: "Turn reminders" });
    expect(within(dialog).getByText("Duration ended")).toBeInTheDocument();
    expect(
      within(dialog).getByText("5 minutes: check this duration at the table."),
    ).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Round timing is not configured. Edit the condition to choose whose turn and when its rounds count down.",
      ),
    ).toBeInTheDocument();
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Remove Frightened from Goblin" }),
    );
    await waitFor(() =>
      expect(
        apiMocks.removeEncounterParticipantCondition,
      ).toHaveBeenCalledExactlyOnceWith("encounter_ambush", "participant_a", 7, {
        request_id: expect.any(String),
        intent: "remove_effect",
        expected_encounter_revision: 0,
      }),
    );
    expect(apiMocks.advanceEncounterTurn).toHaveBeenCalledOnce();
    expect(
      screen.queryByRole("dialog", { name: "Remove Frightened from Goblin?" }),
    ).not.toBeInTheDocument();
  });

  it("adds conditions with compact fields and details", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await screen.findByText("Frightened");

    fireEvent.click(screen.getByRole("button", { name: "Add Condition" }));
    await selectOption(conditionCombobox("Add condition"), "Sickened");
    expect(await screen.findByLabelText("Condition value")).toHaveValue("1");
    const plus = within(
      screen.getByRole("dialog", { name: "Add condition" }),
    ).getByRole("button", { name: "Increase Condition value" });
    fireEvent.click(plus);
    expect(screen.getByLabelText("Condition value")).toHaveValue("2");
    fireEvent.click(screen.getByRole("button", { name: "Add duration" }));
    fireEvent.change(await screen.findByLabelText("Duration amount"), {
      target: { value: "3" },
    });
    await selectOption(conditionCombobox("Whose turn"), "Goblin’s turn");
    fireEvent.click(screen.getByRole("button", { name: /^(Add|Hide) details$/ }));
    fireEvent.change(screen.getByLabelText("Condition note"), {
      target: { value: "poison" },
    });
    await clickConditionApply();

    await waitFor(() =>
      expect(apiMocks.addEncounterParticipantCondition).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        expect.objectContaining({
          condition_ref: "conditionitems:fesd1n5eVhpCSS18",
          value: 2,
          duration: {
            amount: 3,
            unit: "rounds",
            timing: { participant_key: "participant_a", event: "end" },
          },
          note: "poison",
        }),
      ),
    );
    expect(
      apiMocks.addEncounterParticipantCondition.mock.calls[0][2],
    ).not.toHaveProperty("name");
  }, 10_000);

  it("edits and removes conditions for the current participant", async () => {
    apiMocks.updateEncounterParticipantCondition.mockImplementation(
      async (_ref, participantKey, conditionId, request) => {
        serverEncounter = {
          ...serverEncounter,
          participants: serverEncounter.participants.map((participant) =>
            participant.participant_key === participantKey
              ? {
                  ...participant,
                  conditions: participant.conditions.map((condition) =>
                    condition.condition_id === conditionId
                      ? { ...condition, ...request }
                      : condition,
                  ),
                }
              : participant,
          ),
        };
        return { encounter_key: serverEncounter.encounter.encounter_key };
      },
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });

    await screen.findByText("Frightened");

    const frightenedValue = screen.getByLabelText("Frightened value");
    fireEvent.change(frightenedValue, {
      target: { value: "2" },
    });
    fireEvent.blur(frightenedValue);

    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        7,
        expect.objectContaining({
          event_intent: "apply",
          value: 2,
        }),
      ),
    );
    expect(
      apiMocks.updateEncounterParticipantCondition.mock.calls[0][3],
    ).not.toHaveProperty("condition_key");

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Edit Frightened" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Edit Frightened" }));
    const editor = within(screen.getByRole("dialog", { name: "Edit Frightened" }));
    fireEvent.change(editor.getByLabelText("Duration amount"), {
      target: { value: "4" },
    });
    const details = editor.queryByRole("button", { name: "Add details" });
    if (details) fireEvent.click(details);
    fireEvent.change(editor.getByLabelText("Condition note"), {
      target: { value: "aura" },
    });
    await clickConditionApply();

    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        7,
        expect.objectContaining({
          event_intent: "apply",
          duration: {
            amount: 4,
            unit: "rounds",
            timing: { participant_key: "participant_a", event: "end" },
          },
          note: "aura",
        }),
      ),
    );

    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Edit Frightened" }),
      ).not.toBeInTheDocument(),
    );
    expect(screen.getByText("aura")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Remove Frightened" }));
    expect(screen.queryByRole("dialog", { name: "Remove Frightened?" })).toBeNull();

    await waitFor(() =>
      expect(apiMocks.removeEncounterParticipantCondition).toHaveBeenCalledWith(
        "encounter_ambush",
        "participant_a",
        7,
        expect.objectContaining({
          request_id: expect.any(String),
          expected_encounter_revision: 0,
          intent: "remove_effect",
        }),
      ),
    );
  }, 10_000);
  it("keeps server HP truthful, disables duplicate edits, and retains failed HP input", async () => {
    const pending = deferred<{ encounter_key: string }>();
    apiMocks.applyEncounterHpAction.mockReturnValue(pending.promise);
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "3" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(hp).toBeDisabled());
    expect(screen.getByLabelText("HP summary")).toHaveTextContent(
      /10\s*\/\s*12\s*\+\s*5\s*temp/,
    );
    expect(
      screen.getByRole("button", { name: "Goblin initiative: 18" }),
    ).toBeDisabled();
    expect(screen.getByRole("button", { name: "Next turn" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Actions for Goblin" })).toBeDisabled();
    fireEvent.click(
      within(screen.getByRole("dialog", { name: "Edit HP" })).getByRole("button", {
        name: /Save/,
      }),
    );
    expect(screen.getByRole("button", { name: "Reorder Kyra" })).toBeDisabled();
    fireEvent.drop(rosterRow("Kyra"));
    await act(async () => pending.reject(new Error("Write unavailable")));
    expect(
      await within(screen.getByRole("dialog", { name: "Edit HP" })).findByText(
        "Couldn’t confirm this change. Check the current values before trying again.",
      ),
    ).toBeInTheDocument();
    expect(hp).toHaveValue("3");
    expect(screen.getByLabelText("HP summary")).toHaveTextContent(
      /10\s*\/\s*12\s*\+\s*5\s*temp/,
    );
    expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledOnce();
    expect(apiMocks.reorderEncounterParticipant).not.toHaveBeenCalled();
  });

  it("retains failed conflict drafts and requires an explicit new edit", async () => {
    serverEncounter = encounterDetailFixture("participant_a", {
      current_hp: 9,
      revision: 1,
    });
    apiMocks.getEncounter
      .mockResolvedValueOnce(encounterDetailFixture())
      .mockImplementation(() => Promise.resolve(serverEncounter));
    apiMocks.applyEncounterHpAction.mockRejectedValue(
      new AtlasApiError(409, "Stale", {
        code: "encounter_participant_conflict",
        message: "Stale",
        retryable: false,
      }),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "3" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(
      await within(screen.getByRole("dialog", { name: "Edit HP" })).findByText(
        /Encounter changed. Review/,
      ),
    ).toBeInTheDocument();
    expect(hp).toHaveValue("3");
    expect(screen.getByLabelText("HP summary")).toHaveTextContent(
      /9\s*\/\s*12\s*\+\s*5\s*temp/,
    );
    expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledOnce();
    expect(apiMocks.getEncounter).toHaveBeenCalledTimes(2);
  });

  it("shows committed refresh failure and retries the read without another write", async () => {
    apiMocks.getEncounter
      .mockResolvedValueOnce(encounterDetailFixture())
      .mockRejectedValueOnce(new Error("Artifact unavailable"))
      .mockResolvedValue(
        encounterDetailFixture("participant_a", { current_hp: 3, revision: 1 }),
      );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "3" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(
      await within(screen.getByRole("dialog", { name: "Edit HP" })).findByText(
        "Saved, but the encounter could not refresh",
      ),
    ).toBeInTheDocument();
    expect(hp).toBeDisabled();
    expect(screen.getByLabelText("HP summary")).toBeInTheDocument();
    fireEvent.click(
      within(screen.getByRole("dialog", { name: "Edit HP" })).getByRole("button", {
        name: "Retry encounter refresh",
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Edit HP" })).not.toBeInTheDocument(),
    );
    expect(screen.getByLabelText("HP summary")).toHaveTextContent("3/12");
    expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledOnce();
  });

  it("waits for fresh encounter settings and retries before opening", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const opener = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(opener).toBeEnabled());
    const reading = deferred<EncounterDetailViewDto>();
    apiMocks.getEncounterSettings.mockReturnValueOnce(reading.promise);
    fireEvent.click(opener);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    await waitFor(() =>
      expect(apiMocks.getEncounterSettings).toHaveBeenLastCalledWith(
        "encounter_ambush",
        expect.any(AbortSignal),
      ),
    );
    expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull();
    await act(async () => reading.reject(new Error("Read unavailable")));
    const retry = await screen.findByRole("button", { name: "Retry" });
    expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull();
    setEncounterDetail({
      ...serverEncounter,
      revision: serverEncounter.revision + 1,
      encounter: { ...serverEncounter.encounter, name: "Fresh encounter name" },
    });
    fireEvent.click(retry);
    const editor = within(await screen.findByRole("dialog", { name: "Settings" }));
    expect(editor.getByLabelText("Name")).toHaveValue("Fresh encounter name");
    fireEvent.click(editor.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("keeps a newer encounter snapshot when an older settings response arrives late", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(client),
    });
    const opener = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(opener).toBeEnabled());
    const original = serverEncounter;
    const reading = deferred<EncounterDetailViewDto>();
    apiMocks.getEncounterSettings.mockReturnValueOnce(reading.promise);
    fireEvent.click(opener);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    await waitFor(() =>
      expect(apiMocks.getEncounterSettings).toHaveBeenLastCalledWith(
        "encounter_ambush",
        expect.any(AbortSignal),
      ),
    );
    const newer = {
      ...original,
      revision: original.revision + 1,
      encounter: { ...original.encounter, name: "Newer encounter name" },
    };
    act(() =>
      client.setQueryData(["encounter", original.encounter.encounter_key], newer),
    );
    await act(async () => reading.resolve(original));
    const editor = within(await screen.findByRole("dialog", { name: "Settings" }));
    expect(editor.getByLabelText("Name")).toHaveValue("Newer encounter name");
    expect(
      client.getQueryData(["encounter", original.encounter.encounter_key]),
    ).toEqual(newer);
  });

  it("keeps delayed and rejected Save open with its draft", async () => {
    const saving = deferred<{ encounter_key: string }>();
    apiMocks.updateEncounter.mockReturnValue(saving.promise);
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(screen.getByLabelText("Encounter actions")).not.toBeDisabled(),
    );
    fireEvent.click(screen.getByLabelText("Encounter actions"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    const name = within(dialog).getByLabelText("Name");
    fireEvent.change(name, { target: { value: "Unsaved ambush" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(name).toBeDisabled());
    expect(dialog).toBeInTheDocument();
    await act(async () => saving.reject(new Error("Save unavailable")));
    await waitFor(() => expect(name).not.toBeDisabled());
    expect(name).toHaveValue("Unsaved ambush");
    expect(
      within(dialog).getByText(
        "Couldn’t confirm this change. Check the current values before trying again.",
      ),
    ).toBeInTheDocument();
    apiMocks.updateEncounter.mockResolvedValue({ encounter_key: "encounter_ambush" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Settings" }),
      ).not.toBeInTheDocument(),
    );
    expect(apiMocks.updateEncounter).toHaveBeenCalledTimes(2);
    for (const call of apiMocks.updateEncounter.mock.calls)
      expect(call).toEqual([
        "encounter_ambush",
        { name: { expected: "Ambush", value: "Unsaved ambush" } },
      ]);
  });

  it("discards canceled encounter metadata when opening a new editing session", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const edit = await screen.findByRole("button", { name: "Encounter actions" });
    await waitFor(() => expect(edit).not.toBeDisabled());
    fireEvent.click(edit);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    const dialog = await screen.findByRole("dialog", { name: "Settings" });
    const name = within(dialog).getByLabelText("Name");
    const savedName = encounterIndexFixture().encounters[0].name;
    await waitFor(() => expect(name).toHaveValue(savedName));
    fireEvent.change(name, { target: { value: "Canceled draft" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Discard" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Settings" }),
      ).not.toBeInTheDocument(),
    );
    await waitFor(() => expect(edit).toHaveFocus());
    fireEvent.click(edit);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit encounter" }));
    const reopened = await screen.findByRole("dialog", { name: "Settings" });
    await waitFor(() =>
      expect(within(reopened).getByLabelText("Name")).toHaveValue(savedName),
    );
    expect(apiMocks.updateEncounter).not.toHaveBeenCalled();
  });

  it("preserves touched encounter fields across changed server data and resets identity", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = queryClientWrapper(client);
    const { rerender } = render(<DirectEncounterEditor route={{ slug: "ambush" }} />, {
      wrapper,
    });
    const name = await screen.findByLabelText("Name");
    fireEvent.change(name, { target: { value: "My draft" } });
    const oldDetail = recordDetailQueryOptions("old");
    client
      .getQueryCache()
      .build(client, { queryKey: oldDetail.queryKey, meta: oldDetail.meta });
    client.setQueryData(oldDetail.queryKey, detailFixture("old"));
    await act(async () => retireReferenceQueries(client));
    expect(client.getQueryData(oldDetail.queryKey)).toBeUndefined();
    expect(client.getQueryData(["encounter", "encounter_ambush"])).toBeDefined();
    expect(name).toHaveValue("My draft");
    act(() =>
      client.setQueryData(["encounter", "encounter_ambush"], {
        ...encounterDetailFixture(),
        note: "Server note",
        encounter: { ...encounterIndexFixture().encounters[0], name: "Server name" },
      }),
    );
    expect(name).toHaveValue("My draft");
    await waitFor(() =>
      expect(markdownSource(screen.getByLabelText("Note"))).toBe("Server note"),
    );
    const other = {
      ...encounterDetailFixture(),
      encounter: { ...encounterIndexFixture().encounters[1], name: "Other encounter" },
    };
    setEncounterDetail(other);
    rerender(<DirectEncounterEditor route={{ slug: "other" }} />);
    expect(await screen.findByLabelText("Name")).toHaveValue("Other encounter");
  });

  it("reports and retries initial encounter and condition catalog failures", async () => {
    apiMocks.getEncounter.mockRejectedValueOnce(new Error("Encounter unavailable"));
    apiMocks.getEncounterConditionDefinitions.mockRejectedValueOnce(
      new Error("Catalog unavailable"),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    expect(await screen.findByText("Encounter could not load")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Encounter actions" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry encounter" }));
    expect(
      await screen.findByText("Condition choices unavailable"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add Condition" })).toBeDisabled();
    const choicesAlert = screen
      .getByText("Condition choices unavailable")
      .closest<HTMLElement>(".local-feedback")!;
    fireEvent.click(within(choicesAlert).getByRole("button", { name: "Retry" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Add Condition" })).not.toBeDisabled(),
    );
  });

  it("does not carry an old route's pending failure into a different encounter", async () => {
    const pending = deferred<{ encounter_key: string }>();
    apiMocks.applyEncounterHpAction.mockReturnValue(pending.promise);
    const { rerender } = render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const hp = await openHpEditor();
    fireEvent.change(hp, { target: { value: "3" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(hp).toBeDisabled());
    setEncounterDetail({
      ...encounterDetailFixture("participant_a", { current_hp: 7 }),
      encounter: { ...encounterIndexFixture().encounters[1], name: "Other" },
    });
    rerender(<EncounterDetailView route={{ slug: "other" }} />);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Edit HP" })).not.toBeDisabled(),
    );
    await act(async () => pending.reject(new Error("Old failure")));
    expect(
      screen.queryByText(
        "Couldn’t confirm this change. Check the current values before trying again.",
      ),
    ).toBeNull();
    expect(screen.queryByText("Old failure")).not.toBeInTheDocument();
    expect(screen.getByLabelText("HP summary")).toHaveTextContent("7/12");
  });

  it("keeps rejected index deletions open and waits for success", async () => {
    const deleting = deferred<{
      encounter_key: string;
      slug: string;
      deleted: boolean;
    }>();
    apiMocks.deleteEncounter.mockReturnValueOnce(deleting.promise);
    render(<EncounterIndexView route={{}} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByLabelText("More actions for Ambush"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete encounter" }));
    const dialog = await screen.findByRole("dialog", { name: "Delete Ambush?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(apiMocks.deleteEncounter).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
      ),
    );
    expect(dialog).toBeInTheDocument();
    expect(screen.getByLabelText("More actions for Ambush")).toBeDisabled();
    await act(async () => deleting.reject(new Error("Delete unavailable")));
    await waitFor(() =>
      expect(screen.getByLabelText("More actions for Ambush")).not.toBeDisabled(),
    );
    expect(dialog).toBeInTheDocument();
    expect(screen.getAllByText("Delete could not be confirmed").length).toBeGreaterThan(
      0,
    );
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(apiMocks.deleteEncounter).toHaveBeenNthCalledWith(2, "encounter_ambush");
  });

  it("validates optional PC integers visibly and permits clearing both fields before retry", async () => {
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Add participants" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Enter manually" }));
    const dialog = await screen.findByRole("dialog", { name: "Add PC" });
    fireEvent.change(within(dialog).getByLabelText("Name"), {
      target: { value: "Mira" },
    });
    const hp = within(dialog).getByLabelText("Max HP");
    const initiative = within(dialog).getByLabelText("Initiative");
    for (const field of [hp, initiative]) {
      fireEvent.change(field, { target: { value: "1.5" } });
      fireEvent.click(within(dialog).getByRole("button", { name: "Add to encounter" }));
      await within(dialog).findByText(/whole number/);
      expect(apiMocks.addEncounterCharacter).not.toHaveBeenCalled();
      fireEvent.change(field, { target: { value: "12" } });
      fireEvent.change(field, { target: { value: "" } });
      await waitFor(() =>
        expect(within(dialog).queryByText(/whole number/)).toBeNull(),
      );
    }
    fireEvent.click(within(dialog).getByRole("button", { name: "Add to encounter" }));
    await waitFor(() =>
      expect(apiMocks.addEncounterCharacter).toHaveBeenCalledExactlyOnceWith(
        "encounter_ambush",
        expect.objectContaining({
          request_id: expect.any(String),
          expected_encounter_revision: 0,
          source: {
            kind: "manual",
            name: "Mira",
            level: undefined,
            max_hp: undefined,
            initiative: undefined,
          },
        }),
      ),
    );
  });

  it("clears a committed HP amount after failed refresh and retries only the read", async () => {
    apiMocks.getEncounter
      .mockResolvedValueOnce(encounterDetailFixture())
      .mockRejectedValueOnce(new Error("Artifact unavailable"))
      .mockResolvedValue(
        encounterDetailFixture("participant_a", { current_hp: 5, revision: 1 }),
      );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    const amount = await screen.findByLabelText("HP change");
    amount.focus();
    fireEvent.change(amount, { target: { value: "-5" } });
    fireEvent.keyDown(amount, { key: "Enter" });
    await screen.findByText("Saved, but the encounter could not refresh");
    expect(amount).toHaveValue("");
    expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledExactlyOnceWith(
      "encounter_ambush",
      "participant_a",
      expect.objectContaining({ action: { kind: "heal", amount: "-5" } }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Retry encounter refresh" }));
    await waitFor(() => expect(amount).toBeEnabled());
    fireEvent.keyDown(amount, { key: "Enter" });
    expect(apiMocks.applyEncounterHpAction).toHaveBeenCalledOnce();
    expect(screen.getByLabelText("HP summary")).toHaveTextContent("5/12");
    expect(apiMocks.getEncounter).toHaveBeenCalledTimes(3);
  });

  it("preserves a failed add-PC draft until a successful receipt", async () => {
    const adding = deferred<{ encounter_key: string }>();
    apiMocks.addEncounterCharacter.mockReturnValueOnce(adding.promise);
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Add participants" }),
      ).not.toBeDisabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Add participants" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Enter manually" }));
    const dialog = await screen.findByRole("dialog", { name: "Add PC" });
    const name = within(dialog).getByLabelText("Name");
    fireEvent.change(name, { target: { value: "My PC" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add to encounter" }));
    await waitFor(() => expect(name).toBeDisabled());
    await act(async () => adding.reject(new Error("Add unavailable")));
    await waitFor(() =>
      expect(
        within(dialog).getByRole("button", { name: "Retry to confirm" }),
      ).toBeEnabled(),
    );
    expect(name).toBeDisabled();
    expect(name).toHaveValue("My PC");
    expect(within(dialog).getByRole("alert")).toBeInTheDocument();
    const first = structuredClone(apiMocks.addEncounterCharacter.mock.calls[0]);
    expect(first).toEqual([
      "encounter_ambush",
      expect.objectContaining({
        request_id: expect.any(String),
        source: expect.objectContaining({ kind: "manual", name: "My PC" }),
      }),
    ]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Retry to confirm" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Add PC" })).not.toBeInTheDocument(),
    );
    expect(apiMocks.addEncounterCharacter.mock.calls).toEqual([first, first]);
  });

  it("keeps failed condition details open and preserves the note", async () => {
    apiMocks.updateEncounterParticipantCondition.mockRejectedValue(
      new Error("Condition unavailable"),
    );
    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Edit Frightened" }));
    const note = await screen.findByLabelText("Condition note");
    fireEvent.change(note, { target: { value: "My note" } });
    await clickConditionApply();
    await waitFor(() =>
      expect(
        screen.getAllByText("Condition change could not be confirmed").length,
      ).toBeGreaterThan(0),
    );
    expect(note).toHaveValue("My note");
    expect(screen.getByRole("button", { name: "Apply" })).toBeInTheDocument();
    const previewCalls = apiMocks.previewEncounterCondition.mock.calls.length;
    const firstRequest = structuredClone(
      apiMocks.updateEncounterParticipantCondition.mock.calls[0][3],
    );
    expect(firstRequest).toMatchObject({
      request_id: expect.any(String),
      note: "My note",
    });
    await clickConditionApply();
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledTimes(2),
    );
    expect(apiMocks.previewEncounterCondition).toHaveBeenCalledTimes(previewCalls);
    expect(
      apiMocks.updateEncounterParticipantCondition.mock.calls[1][3].request_id,
    ).toBe(firstRequest.request_id);
    expect(apiMocks.updateEncounterParticipantCondition.mock.calls[1][3]).toEqual(
      firstRequest,
    );
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
    );
    fireEvent.change(note, { target: { value: "Changed intent" } });
    await clickConditionApply();
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledTimes(3),
    );
    expect(apiMocks.previewEncounterCondition).toHaveBeenCalledTimes(previewCalls);
    expect(
      apiMocks.updateEncounterParticipantCondition.mock.calls[2][3].request_id,
    ).not.toBe(firstRequest.request_id);
    expect(apiMocks.updateEncounterParticipantCondition.mock.calls[2][3].note).toBe(
      "Changed intent",
    );
  });
  it("refreshes a stale condition preview and saves the retained draft only on the next apply", async () => {
    let referenceRevision = 4;
    apiMocks.previewEncounterCondition.mockImplementation(async () => ({
      consequences: [],
      reference_revision: referenceRevision,
    }));
    apiMocks.updateEncounterParticipantCondition
      .mockImplementationOnce(async () => {
        referenceRevision = 5;
        throw new AtlasApiError(409, "Reference changed", {
          code: "artifact_generation_changed",
          message: "Reference changed",
        });
      })
      .mockResolvedValueOnce({ encounter_key: "encounter_ambush" });

    render(<EncounterDetailView route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.click(await screen.findByRole("button", { name: "Edit Frightened" }));
    const note = await screen.findByLabelText("Condition note");
    fireEvent.change(note, { target: { value: "Keep this draft" } });
    await clickConditionApply();
    await waitFor(() =>
      expect(apiMocks.previewEncounterCondition).toHaveBeenCalledTimes(2),
    );
    expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledTimes(1);
    expect(apiMocks.updateEncounterParticipantCondition.mock.calls[0][3]).toMatchObject(
      {
        expected_reference_revision: 4,
        note: "Keep this draft",
      },
    );
    expect(note).toHaveValue("Keep this draft");

    await clickConditionApply();
    await waitFor(() =>
      expect(apiMocks.updateEncounterParticipantCondition).toHaveBeenCalledTimes(2),
    );
    expect(apiMocks.updateEncounterParticipantCondition.mock.calls[1][3]).toMatchObject(
      {
        expected_reference_revision: 5,
        note: "Keep this draft",
      },
    );
  });

  it("does not navigate an old successful Save over a newly selected editor", async () => {
    const saving = deferred<{ encounter_key: string }>();
    apiMocks.updateEncounter.mockReturnValueOnce(saving.promise);
    const original = encounterDetailFixture();
    const other = {
      ...encounterDetailFixture(),
      encounter: { ...encounterIndexFixture().encounters[1], name: "Other" },
    };
    apiMocks.getEncounter.mockImplementation((ref) =>
      Promise.resolve(ref === "other" ? other : original),
    );
    const { rerender } = render(<DirectEncounterEditor route={{ slug: "ambush" }} />, {
      wrapper: queryClientWrapper(),
    });
    fireEvent.change(await screen.findByLabelText("Name"), {
      target: { value: "Saved name" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(apiMocks.updateEncounter).toHaveBeenCalledOnce());
    history.replaceState(null, "", "/encounters/other/edit");
    rerender(<DirectEncounterEditor route={{ slug: "other" }} />);
    await waitFor(() => expect(screen.getByLabelText("Name")).toHaveValue("Other"));
    await act(async () => saving.resolve({ encounter_key: "encounter_ambush" }));
    await waitFor(() =>
      expect(apiMocks.getEncounter).toHaveBeenCalledWith(
        "encounter_ambush",
        expect.any(AbortSignal),
      ),
    );
    expect(window.location.pathname).toBe("/encounters/other/edit");
    expect(screen.getByLabelText("Name")).toHaveValue("Other");
  });

  it("disposes the encounter test environment without running cancelled form feedback", async () => {
    const clockSetTimeout = globalThis.setTimeout;
    const feedbackCallbacks: ReturnType<typeof vi.fn>[] = [];
    const timerSpy = vi
      .spyOn(globalThis, "setTimeout")
      .mockImplementation((callback, delay, ...args) => {
        if (delay === 10 && typeof callback === "function") {
          const feedback = vi.fn(() => callback(...args));
          feedbackCallbacks.push(feedback);
          return clockSetTimeout(feedback, delay);
        }
        return clockSetTimeout(callback, delay, ...args);
      });
    try {
      render(
        <EditEncounterForm
          encounter={encounterIndexFixture().encounters[0]}
          encounterNote="Encounter note"
          onSave={vi.fn()}
          onRefreshConflict={vi.fn()}
        />,
        { wrapper: queryClientWrapper() },
      );
      expect(screen.getByLabelText("Name")).toHaveValue("Ambush");
      const clients = [...testQueryClients];
      expect(clients).toHaveLength(1);
      const client = clients[0];
      client.setQueryDefaults(["disposal-probe"], { gcTime: Infinity });
      client.setQueryData(["disposal-probe"], "retained");
      const pending = vi.fn();
      setTimeout(pending, 100);
      // Ant Form schedules feedback on mount and cancels it on unmount. Other
      // pending work must still finish before the test environment is disposed.
      expect(vi.getTimerCount()).toBeGreaterThan(0);
      expect(feedbackCallbacks.length).toBeGreaterThan(0);
      expect(
        feedbackCallbacks.every((callback) => callback.mock.calls.length === 0),
      ).toBe(true);
      await disposeEncounterTest();
      expect(pending).toHaveBeenCalledOnce();
      expect(screen.queryByLabelText("Name")).toBeNull();
      expect(vi.getTimerCount()).toBe(0);
      expect(
        feedbackCallbacks.every((callback) => callback.mock.calls.length === 0),
      ).toBe(true);
      expect(client.getQueryCache().getAll()).toEqual([]);
    } finally {
      timerSpy.mockRestore();
    }
  });
});

async function disposeEncounterTest() {
  cleanup();
  for (const client of testQueryClients) client.clear();
  testQueryClients.clear();
  // Drain remaining test-owned timers while jsdom/React still exist. Ant Form
  // cancels its feedback on unmount; QueryClient disposal removes GC work first.
  await act(async () => vi.runOnlyPendingTimersAsync());
  expect(vi.getTimerCount()).toBe(0);
}

async function selectOption(input: HTMLElement, option: string) {
  fireEvent.mouseDown(input);
  const options = await screen.findAllByText(option);
  const visibleOption = options.find((element) =>
    element.closest(".atlas-select-option"),
  );
  fireEvent.click(visibleOption?.closest(".atlas-select-option") ?? options[0]);
}

function conditionCombobox(label: string): HTMLElement {
  return screen
    .getAllByLabelText(label)
    .find((element) => element.getAttribute("role") === "combobox")!;
}

function rosterRow(displayName: string): HTMLElement {
  const row = screen
    .getAllByText(displayName)
    .map((element) => element.closest(".encounter-roster__row"))
    .find((element): element is HTMLElement => element instanceof HTMLElement);
  if (!row) {
    throw new Error(`${displayName} roster row was not rendered`);
  }
  return row;
}

function queryClientWrapper(
  queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
    },
  }),
) {
  testQueryClients.add(queryClient);
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>
        <SearchProfileProvider>
          <ConfigProvider
            theme={{ token: { motion: false } }}
            select={{ classNames: { popup: { listItem: "atlas-select-option" } } }}
          >
            <App component={false}>
              <RouterTestContext>{children}</RouterTestContext>
            </App>
          </ConfigProvider>
        </SearchProfileProvider>
      </QueryClientProvider>
    );
  };
}

function encounterIndexFixture(): EncounterIndexViewDto {
  return {
    encounters: [
      {
        encounter_key: "encounter_ambush",
        tags: [],
        slug: "ambush",
        name: "Ambush",
        description: "Road fight",
        archived: false,
        round_duration_seconds: 6,
        round_number: 1,
        participant_count: 2,
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-02T00:00:00Z",
      },
      {
        encounter_key: "encounter_old",
        tags: [],
        slug: "old-fight",
        name: "Old Fight",
        archived: true,
        round_duration_seconds: 6,
        round_number: 2,
        participant_count: 1,
        created_at: "2026-01-01T00:00:00Z",
        updated_at: "2026-01-02T00:00:00Z",
      },
    ],
  };
}

function conditionDefinitionsFixture() {
  return {
    standard_persistent_recovery_dc: 15,
    conditions: [
      conditionDefinitionFixture(
        "conditionitems:TBSHQspnbcqxsmjL",
        "Frightened",
        true,
        "automated",
      ),
      conditionDefinitionFixture(
        "conditionitems:fesd1n5eVhpCSS18",
        "Sickened",
        true,
        "automated",
      ),
      conditionDefinitionFixture(
        "conditionitems:AJh5ex99aV6VTggg",
        "Off-Guard",
        false,
        "automated",
      ),
      conditionDefinitionFixture(
        "conditionitems:j91X7x0XSomq8d60",
        "Prone",
        false,
        "tracked",
      ),
    ],
  };
}

function conditionDefinitionFixture(
  conditionRef: string,
  name: string,
  hasValue: boolean,
  automationLevel: "automated" | "tracked",
) {
  return {
    condition_ref: conditionRef,
    editor_kind: "ordinary",
    name,
    automation_level: automationLevel,
    applies_to: ["creature"],
    categories: [automationLevel === "automated" ? "stat_modifier" : "runtime_state"],
    supports_duration_instead_of_value: false,
    has_value: hasValue,
    ...(hasValue ? { default_value: 1 } : {}),
  };
}

async function clickConditionApply(dialog?: HTMLElement) {
  await act(async () => {});
  const scope = dialog ? within(dialog) : screen;
  const apply = scope.getByRole("button", { name: "Apply" });
  await waitFor(() => expect(apply).toBeEnabled());
  fireEvent.click(apply);
}

function turnResourcesFixture(
  actions: number,
  forecast: RuntimeCountView,
  current = true,
): TurnResourcesView {
  return {
    action_calculation: current
      ? { kind: "this_turn", count: forecast, changes: [] }
      : { kind: "next_turn", count: forecast },
    turn_key: "turn:test",
    round_number: 1,
    regular_total: actions,
    regular_remaining: actions,
    extra_total: 0,
    extra_remaining: 0,
    extra_uses: [],
    reactions_total: 1,
    can_grant_reaction: false,
    reactions_remaining: 1,
    start_results: [],
    pending_reason: null,
    forecast,
    can_edit_actions: current,
    can_spend_actions: {
      available: current,
      reason: current ? undefined : "This creature's turn has not started.",
    },
    can_spend_reactions: { available: true },
  };
}

function encounterDetailFixture(
  currentTurnParticipantKey: string | undefined = "participant_a",
  firstParticipantOverrides: Partial<EncounterParticipantView> = {},
): EncounterDetailViewDto {
  return {
    difficulty: {
      rules: [],
      reference: { party_level: null, party_size: null },
      party_level: null,
      party_size: null,
      pc_count: 0,
      basis: "Choose party reference.",
      reference_note: null,
      total_xp: null,
      known_xp: 0,
      xp_per_pc: null,
      award_note: null,
      rating: null,
      budgets: [],
      opposition: [],
    },
    revision: 0,
    artifact_generation: "generation-a",
    encounter: encounterIndexFixture().encounters[0],
    note: "Encounter note",
    current_turn_participant_key: currentTurnParticipantKey,
    participants: [
      participantFixture({
        participant_key: "participant_a",
        display_name: "Goblin",
        record_key: "actors:goblin",
        hp_origin: "explicit",
        variant_origin: "explicit",
        participant_kind: "creature",
        side: "enemy",
        initiative: 18,
        max_hp: 12,
        current_hp: 10,
        temporary_hp: 5,
        record: recordSummaryFixture("actors:goblin", "Goblin Warrior"),
        presentation: participantPresentationFixture({
          actions: 2,
          actionBase: 3,
          actionAdjustment: -1,
          speed: 15,
          speedBase: 25,
          speedAdjustment: -10,
        }),

        conditions: [
          {
            condition_id: 7,
            immunity_override: false,
            parameters: { kind: "none" },
            scope: { kind: "everyone" },
            extra_action: { kind: "unspecified" },
            condition_key: "conditionitems:TBSHQspnbcqxsmjL",
            name: "Frightened",
            value: 1,
            duration: {
              amount: 2,
              unit: "rounds",
              timing: { participant_key: "participant_a", event: "end" },
            },
            created_at: "2026-01-01T00:00:00Z",
            updated_at: "2026-01-01T00:00:00Z",
          },
        ],
        ...firstParticipantOverrides,
      }),
      participantFixture({
        participant_key: "participant_b",
        display_name: "Kyra",
        hp_origin: "explicit",
        variant_origin: "explicit",
        participant_kind: "pc",
        status: "manual",
        side: "pc",
        initiative: 15,
        max_hp: 24,
        current_hp: 24,

        presentation: participantPresentationFixture({
          kind: "pc",
          kindLabel: "PC",
          levelLabel: undefined,
          recordKey: "participant_b",
          title: "Kyra",
          traits: [],
          actions: 3,
          reactions: 1,
        }),
      }),
    ],
  };
}

function participantFixture(
  overrides: Partial<EncounterParticipantView>,
): EncounterParticipantView {
  return encounterParticipant({
    revision: 0,
    track_dying: false,
    participant_key: "participant",
    participant_kind: "creature",
    display_name: "Participant",
    side: "enemy",
    ...overrides,
  });
}
function searchResultsFixture(): SearchResultsPage {
  return {
    search_content: "all",
    result_detail: "records" as const,
    relationship_clauses: [],
    sort: { kind: "relevance" } as const,
    ranking: "score" as const,
    search_profile: "bge-base",
    artifact_generation: "generation-a",
    mode: { kind: "text_search", query: "goblin", mode: "hybrid" },
    page: {
      number: 1,
      size: 25,
      count: 1,
      total: 1,
      has_more: false,
      next_page: null,
    },
    coverage: null,
    rows: [
      {
        record: recordSummaryFixture("actors:goblin", "Goblin Warrior"),
        relationship_evidence: [],
        matches: [],
      },
    ],
  };
}

function recordSummaryFixture(recordKey: string, title: string): RecordSummaryView {
  return {
    ...summaryFixture(recordKey, title),
    kind: "creature",
    kind_label: "Creature",
    level_label: "1",
    pack: "Bestiary",
  };
}

function participantPresentationFixture({
  actionAdjustment,
  actionBase,
  actions,
  kind = "creature",
  kindLabel = "Creature",
  includeActivities = kind === "creature",
  levelLabel = "1",
  reactions = 1,
  recordKey = "actors:goblin",
  speed,
  speedAdjustment,
  speedBase,
  title = "Goblin Warrior",
  traits = [
    { kind: "trait", label: "Goblin", value: "goblin" },
    { kind: "trait", label: "Humanoid", value: "humanoid" },
  ],
}: {
  actionAdjustment?: number;
  actionBase?: number;
  actions?: number;
  kind?: string;
  kindLabel?: string;
  includeActivities?: boolean;
  levelLabel?: string;
  reactions?: number;
  recordKey?: string;
  speed?: number;
  speedAdjustment?: number;
  speedBase?: number;
  title?: string;
  traits?: Array<{ kind: string; label: string; value: string }>;
} = {}) {
  const actor = actorFixture();
  actor.land_speed =
    speed === undefined
      ? { state: "not_applicable", value: null, adjustment: null }
      : numberFact(speed);
  if (kind === "pc") actor.movement = unavailableFact("not_applicable");
  if (speedBase !== undefined)
    actor.land_speed.adjustment = {
      authored: speedBase,
      applied:
        speedAdjustment === undefined
          ? []
          : [
              {
                source: "Encumbered",
                label: "Speed penalty",
                modifier_type: "status",
                value: speedAdjustment,
              },
            ],
      suppressed: [],
      notes: [],
    };
  const count = (label: string, value: number, base = value) => ({
    label,
    base_value: base,
    adjusted_value: value,
    segments: [],
    adjustments: [],
    suppressed_adjustments: [],
  });
  if (actions !== undefined)
    actor.runtime = {
      senses: [],
      contextual_armor_class: [],
      action_budget: {
        quickened_sources: [],
        actions: {
          ...count("Actions", actions, actionBase),
          adjustments:
            actionAdjustment === undefined
              ? []
              : [
                  {
                    source: "Slowed 1",
                    label: "Reduced actions regained",
                    value: actionAdjustment,
                    reason: "Applied to the next action-regain step.",
                  },
                ],
        },
        reactions: count("Reactions", reactions),
        can_act: { available: true },
        can_react: { available: true },
        notes: [],
      },
    };
  actor.activities = knownFact(
    includeActivities
      ? [
          {
            ...activityFixture("Claw", recordKey),
            attack: numberFact(12),
            damage: knownFact([
              {
                id: "main",
                formula: knownFact("1d6+2"),
                damage_type: knownFact({
                  value: "slashing",
                  label: "Supplied cutting label",
                }),
                kinds: knownFact(["damage"]),
                category: unavailableFact("not_applicable"),
                materials: knownFact([]),
                apply_modifier: knownFact(false),
              },
            ]),
          },
        ]
      : [],
  );
  const presentation: RecordPresentationView = {
    classification: kindLabel,
    identity: {
      ...summaryFixture(recordKey, title),
      kind,
      kind_label: kindLabel,
      level_label: kind === "pc" ? null : (levelLabel ?? null),
      traits,
    },
    content: [],
    embedded: [],
    body: { kind: "creature", value: actor },
  };
  return presentation;
}

function recordDetailFixture(recordKey: string): RecordDetailView {
  if (recordKey === "rules:linked") {
    const rule = detailFixture(recordKey, "Linked rule details");
    rule.presentation.content = [
      {
        locator: {
          record: recordKey,
          embedded_path: [],
          field: "system.description.value",
        },
        role: "description",
        source_fingerprint: null,
        body: { kind: "plain", text: "Linked rule text." },
      },
    ];
    return rule;
  }
  const result = detailFixture(
    recordKey,
    recordKey.startsWith("conditionitems:") ? "Frightened Condition" : "Goblin Warrior",
    "rules:linked",
  );
  result.encounter_adjustment = "normal";
  const body = result.presentation.content[0]?.body;
  if (body?.kind === "html")
    body.html = body.html.replace("Nested Rule", "Linked Rule");
  return result;
}

function expectNativeClick(link: HTMLElement, modifier: MouseEventInit) {
  let prevented: boolean | undefined;
  document.addEventListener(
    "click",
    (event) => {
      prevented = event.defaultPrevented;
      event.preventDefault();
    },
    { once: true },
  );
  fireEvent.click(link, modifier);
  expect(prevented).toBe(false);
}
async function openLinkedRule() {
  fireEvent.click(await screen.findByRole("link", { name: "View creature reference" }));
  const link = await screen.findByRole("link", { name: "Linked Rule" });
  expect(link).toHaveAttribute("href");
  fireEvent.click(link);
  expect(await screen.findByText("Linked rule text.")).toBeVisible();
  expect(apiMocks.getRecordDetail).toHaveBeenCalledWith(
    expect.objectContaining({
      record_key: "rules:linked",
      expected_artifact_generation: "generation-a",
    }),
    expect.any(AbortSignal),
  );
  expect(screen.getByLabelText("Reference content")).toContainElement(
    screen.getByText("Linked rule text."),
  );
}

async function openHpEditor(target = "Current HP") {
  fireEvent.click(await screen.findByRole("button", { name: "Edit HP" }));
  await screen.findByRole("dialog", { name: "Edit HP" });
  return screen.findByLabelText(target);
}

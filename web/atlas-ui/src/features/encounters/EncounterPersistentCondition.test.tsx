import {
  encounterParticipant,
  renderEncounter as render,
} from "./encounterTestFixtures";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import type {
  EncounterConditionDefinitionView,
  EncounterParticipantConditionView,
  PersistentDamageGroupView,
} from "../../generated/atlas";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { EncounterConditionControls } from "./EncounterConditionControls";
import { EncounterConditionValue } from "./EncounterConditionValue";

it("edits typed persistent damage while preserving its episode, origin and independent duration", async () => {
  const onUpdate = vi.fn().mockRejectedValue(new Error("Try again"));
  const onPreview = vi.fn().mockResolvedValue({ consequences: [] });
  const current = encounterParticipant({
    participant_kind: "creature",
    side: "enemy",
    track_dying: false,
    revision: 0,
    conditions: [
      {
        condition_id: 9,
        condition_key: "conditionitems:example",
        name: "Burning source",
        scope: { kind: "everyone" },
        extra_action: { kind: "unspecified" },
        immunity_override: false,
        parameters: {
          kind: "persistent_damage",
          formula: "2d6",
          damage_type: "fire",
          multiplier: "double",
          recovery: { kind: "specified", dc: 12 },
          episode_id: "episode-fire",
        },
        origin: {
          application_id: "origin",
          grant_slot: "primary",
          participant_key: null,
          record_key: null,
          activity_id: null,
          artifact_generation: null,
        },
        duration: {
          amount: 2,
          unit: "rounds",
          timing: { event: "end", participant_key: "actor" },
        },
        created_at: "now",
        updated_at: "now",
      },
    ],
  });
  const definitions: EncounterConditionDefinitionView[] = [
    {
      condition_ref: "conditionitems:example",
      name: "Burning source",
      editor_kind: "persistent_damage",
      scope_label: null,
      supports_extra_action: false,
      supports_duration_instead_of_value: false,
      eligibility: { kind: "available" },
      has_value: false,
      automation_level: "automated",
      applies_to: [],
      categories: [],
    },
  ];
  render(
    <EncounterConditionControls
      encounterRef="encounter"
      onPreviewCondition={onPreview}
      current={current}
      encounterRevision={14}
      disabled={false}
      pending={false}
      addDisabled={false}
      conditionDefinitions={definitions}
      damageTypes={[
        { value: "fire", label: "Fire" },
        { value: "cold", label: "Cold" },
      ]}
      participants={[current]}
      onAddCondition={vi.fn()}
      onUpdateCondition={onUpdate}
      onRemoveCondition={vi.fn()}
      onReference={vi.fn()}
    />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Edit Burning source" }));
  expect(await screen.findByRole("textbox", { name: "Damage formula" })).toHaveValue(
    "2d6",
  );
  expect(screen.queryByRole("spinbutton", { name: "Condition value" })).toBeNull();
  expect(screen.getByRole("spinbutton", { name: "Flat check DC" })).toHaveValue("12");
  fireEvent.change(screen.getByRole("textbox", { name: "Damage formula" }), {
    target: { value: "3d6" },
  });
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(onUpdate).toHaveBeenCalledWith(
      "actor",
      expect.objectContaining({
        expected_encounter_revision: 14,
        event_intent: "apply",
        parameters: {
          kind: "persistent_damage",
          formula: "3d6",
          damage_type: "fire",
          multiplier: "double",
          recovery: { kind: "specified", dc: 12 },
        },
      }),
    ),
  );
  expect(screen.getByRole("textbox", { name: "Damage formula" })).toHaveValue("3d6");
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Damage type" }));
  fireEvent.click(
    await screen.findByText("Cold", { selector: ".ant-select-item-option-content" }),
  );
  await waitFor(() =>
    expect(onPreview).toHaveBeenLastCalledWith(
      "actor",
      expect.objectContaining({
        parameters: expect.objectContaining({ damage_type: "cold" }),
      }),
    ),
  );
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() =>
    expect(onUpdate).toHaveBeenLastCalledWith(
      "actor",
      expect.objectContaining({
        parameters: {
          kind: "persistent_damage",
          formula: "3d6",
          damage_type: "cold",
          multiplier: "double",
          recovery: { kind: "specified", dc: 12 },
        },
      }),
    ),
  );
  expect(onUpdate).toHaveBeenCalledTimes(2);
  for (const [, edit] of onUpdate.mock.calls) {
    expect(edit).toMatchObject({ condition_id: 9, expected_encounter_revision: 14 });
    expect(edit).not.toHaveProperty("origin");
    expect(edit).not.toHaveProperty("duration");
    expect(edit.parameters).not.toHaveProperty("episode_id");
  }
});

function renderSources() {
  const condition = (
    id: number,
    formula: string,
  ): EncounterParticipantConditionView => ({
    condition_id: id,
    name: `Source ${id}`,
    condition_key: "conditionitems:persistent",
    scope: { kind: "everyone" },
    extra_action: { kind: "unspecified" },
    immunity_override: false,
    parameters: {
      kind: "persistent_damage",
      formula,
      damage_type: "fire",
      multiplier: "normal",
      recovery: { kind: "standard" },
      episode_id: "episode",
    },
    created_at: "now",
    updated_at: "now",
  });
  const group: PersistentDamageGroupView = {
    episode_id: "episode",
    immunity_note: "Immune to fire",
    damage_type: "fire",
    selected_source_id: 1,
    sources: [
      { condition_id: 1, formula: "1d6", multiplier: "normal", recovery_dc: 15 },
      { condition_id: 2, formula: "2d6", multiplier: "normal", recovery_dc: 15 },
    ],
  };
  const current = encounterParticipant({
    conditions: [condition(1, "1d6"), condition(2, "2d6")],
    persistent_damage_groups: [group],
  });
  const onRemove = vi.fn().mockResolvedValue(true);
  const props = {
    encounterRef: "encounter",
    onPreviewCondition: vi.fn().mockResolvedValue({ consequences: [] }),
    current,
    encounterRevision: 8,
    disabled: false,
    pending: false,
    addDisabled: false,
    conditionDefinitions: [],
    damageTypes: [{ value: "fire", label: "Fire" }],
    participants: [current],
    onAddCondition: vi.fn(),
    onUpdateCondition: vi.fn(),
    onRemoveCondition: onRemove,
    onReference: vi.fn(),
    onRecoverPersistent: vi.fn(),
  };
  const { rerender } = render(<EncounterConditionControls {...props} />);
  return { props, group, current, onRemove, rerender };
}
it("shows persistent sources and distinguishes the selected source from superseded ones", async () => {
  const { props, group, current, onRemove, rerender } = renderSources();
  const recoveryButton = screen.getByRole("button", { name: "Roll Fire recovery" });
  expect(recoveryButton).toBeVisible();
  expect(recoveryButton).toHaveTextContent(/^$/);
  expect(recoveryButton.closest(".encounter-condition-actions")).not.toBeNull();
  expect(recoveryButton.closest(".encounter-condition-row")).toContainElement(
    screen.getByRole("link", { name: "Source 1 · 1d6 Fire" }),
  );
  expect(screen.queryByText(/null|undefined|Result/)).not.toBeInTheDocument();
  expect(screen.getByRole("link", { name: "Source 1 · 1d6 Fire" })).toBeVisible();
  const superseded = screen
    .getByRole("link", { name: "Source 2 · 2d6 Fire" })
    .closest(".encounter-condition-row")!;
  expect(superseded).toHaveClass("encounter-condition-row--superseded");
  expect(within(superseded as HTMLElement).getByText("Superseded")).toBeVisible();
  for (const row of document.querySelectorAll(".encounter-condition-row")) {
    expect(within(row as HTMLElement).getByText("Immune to fire")).toBeVisible();
  }
  expect(screen.getByRole("button", { name: "Edit Source 1" })).toBeVisible();
  expect(screen.queryByRole("button", { name: /Persistent Damage/ })).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: "Remove Source 2" }));
  expect(onRemove).toHaveBeenCalledWith("actor", 2, 8);
  rerender(
    <EncounterConditionControls
      {...props}
      current={{
        ...current,
        persistent_damage_groups: [
          { ...current.persistent_damage_groups[0], selected_source_id: 2 },
        ],
      }}
    />,
  );
  expect(
    screen
      .getByRole("link", { name: "Source 2 · 2d6 Fire" })
      .closest(".encounter-condition-row"),
  ).not.toHaveClass("encounter-condition-row--superseded");
  rerender(
    <EncounterConditionControls
      {...props}
      current={{
        ...current,
        conditions: [
          {
            ...current.conditions[0],
            source_participant_key: "actor",
            note: "Burning note",
            duration: { amount: 2, unit: "rounds", timing: null },
          },
        ],
        persistent_damage_groups: [
          { ...group, sources: [{ ...group.sources[0], multiplier: "double" }] },
        ],
      }}
    />,
  );
  expect(screen.getByRole("link", { name: "Source 1 · 1d6 ×2 Fire" })).toHaveAttribute(
    "href",
    "/records/conditionitems:persistent",
  );
  expect(screen.getByText("Source: Actor")).toBeVisible();
  expect(screen.getByText("Burning note")).toBeVisible();
  expect(screen.getByText("2 rounds · timing not configured")).toBeVisible();
  expect(screen.getByRole("button", { name: "Edit Source 1" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Remove Source 1" }));
  expect(onRemove).toHaveBeenLastCalledWith("actor", 1, 8);
  expect(
    screen.queryByRole("dialog", { name: /Remove|Confirm/ }),
  ).not.toBeInTheDocument();
});
it("retains the recovery result until dismissal after the last fire sources disappear", async () => {
  const { props, current, rerender } = renderSources();
  props.onRecoverPersistent.mockImplementation(async () => {
    rerender(
      <EncounterConditionControls
        {...props}
        encounterRevision={9}
        current={{ ...current, conditions: [], persistent_damage_groups: [] }}
      />,
    );
    return {
      encounter_key: "encounter",
      request_id: "recovery",
      episode_id: "episode",
      damage_type: "fire",
      dc: 15,
      roll: null,
      table_result: 18,
      success: true,
    };
  });

  fireEvent.click(screen.getByRole("button", { name: "Roll Fire recovery" }));
  fireEvent.click(await screen.findByRole("button", { name: "Roll" }));
  await screen.findByText("Recovered · DC 15");
  expect(props.onRecoverPersistent).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({
      episode_id: "episode",
      participant_key: "actor",
      resolution: "roll",
      expected_encounter_revision: 8,
    }),
  );
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Roll Fire recovery" }));
  await waitFor(() =>
    expect(
      screen.queryByRole("button", { name: "Roll Fire recovery" }),
    ).not.toBeInTheDocument(),
  );
});

it("shows a detail-free persistent condition without an internal Reminder label or empty metadata", () => {
  const current = encounterParticipant({
    conditions: [
      {
        condition_id: 9,
        condition_key: "conditionitems:example",
        name: "Persistent Damage",
        created_at: "",
        updated_at: "",
        scope: { kind: "everyone" },
        extra_action: { kind: "unspecified" },
        immunity_override: false,
        parameters: {
          kind: "persistent_damage_reminder",
          formula: null,
          damage_type: null,
          multiplier: "normal",
          recovery: { kind: "standard" },
        },
      },
    ],
  });
  render(
    <EncounterConditionControls
      current={current}
      encounterRef="encounter"
      encounterRevision={1}
      pending={false}
      disabled={false}
      addDisabled={false}
      conditionDefinitions={[]}
      damageTypes={[]}
      participants={[current]}
      onPreviewCondition={vi.fn()}
      onAddCondition={vi.fn()}
      onUpdateCondition={vi.fn()}
      onRemoveCondition={vi.fn()}
      onReference={vi.fn()}
    />,
  );
  const row = screen
    .getByRole("link", { name: "Persistent Damage" })
    .closest(".encounter-condition-row");
  expect(screen.queryByText(/Reminder/)).toBeNull();
  expect(row?.querySelector(".encounter-condition-meta")).toBeNull();
});

it("keeps inherited conditions read-only and preserves distinct rules and exact source links", () => {
  const source = {
    record_key: "actors:aaaaaaaaaaaaaaaa",
    embedded_path: [{ collection: "/items", identity: { Stable: "bbbbbbbbbbbbbbbb" } }],
    field: null,
    passage: null,
    source_fingerprint: "source-fingerprint",
  };
  const current = encounterParticipant({
    participant_kind: "hazard",
    inherent_conditions: {
      entries: [
        {
          name: "Slowed",
          has_value: true,
          value: 1,
          condition_ref: "conditionitems:xYTAsEpcJE1Ccni3",
          source_name: "Slow",
          source,
          guidance: ["Test condition guidance."],
        },
      ],
      unavailable_reason: null,
    },
  });
  const onReference = vi.fn(),
    onRemove = vi.fn(),
    onUpdate = vi.fn();
  render(
    <EncounterConditionControls
      current={current}
      encounterRef="encounter"
      encounterRevision={1}
      disabled={false}
      pending={false}
      addDisabled={false}
      conditionDefinitions={[]}
      participants={[current]}
      onAddCondition={vi.fn()}
      onPreviewCondition={vi.fn()}
      onUpdateCondition={onUpdate}
      onRemoveCondition={onRemove}
      onReference={onReference}
    />,
  );
  expect(screen.getByText(/^Inherent/)).toBeVisible();
  expect(screen.getByText("Test condition guidance.")).toBeVisible();
  expect(
    screen.queryByRole("button", { name: /Edit Slowed|Remove Slowed/ }),
  ).toBeNull();
  expect(screen.queryByRole("spinbutton")).toBeNull();
  const rule = screen.getByRole("link", { name: "Slowed 1" });
  fireEvent.click(rule);
  expect(onReference).toHaveBeenCalledWith("conditionitems:xYTAsEpcJE1Ccni3", rule);
  onReference.mockClear();
  const provenance = screen.getByRole("link", { name: "Slow" });
  expect(provenance).toHaveAttribute(
    "href",
    expect.stringContaining("records/actors:aaaaaaaaaaaaaaaa"),
  );
  const href = new URL(provenance.getAttribute("href")!, location.origin);
  expect(selectedNavigation(parseSearchParams(href.search), source.record_key)).toEqual(
    source,
  );
  let prevented: boolean | undefined;
  document.addEventListener(
    "click",
    (event) => {
      prevented = event.defaultPrevented;
      event.preventDefault();
    },
    { once: true },
  );
  fireEvent.click(provenance, { ctrlKey: true });
  expect(prevented).toBe(false);
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(provenance);
  expect(onReference).toHaveBeenCalledWith(source.record_key, provenance, source);
  expect(onRemove).not.toHaveBeenCalled();
  expect(onUpdate).not.toHaveBeenCalled();
});

it("rejects negative source values without clamping them to inactive", async () => {
  const onCommit = vi.fn().mockResolvedValue(true);
  const onClear = vi.fn().mockResolvedValue(true);
  render(
    <EncounterConditionValue
      name="Stupefied from Brain Blisters"
      minimum={0}
      value={2}
      disabled={false}
      onCommit={onCommit}
      onClear={onClear}
    />,
  );
  const input = screen.getByRole("spinbutton", {
    name: "Stupefied from Brain Blisters value",
  });
  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "-1" } });
  fireEvent.blur(input);
  expect(
    screen.getByText("Enter a whole number, zero or greater."),
  ).toBeInTheDocument();
  expect(input).toHaveDisplayValue("-1");
  expect(onCommit).not.toHaveBeenCalled();
  expect(onClear).not.toHaveBeenCalled();

  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "0" } });
  fireEvent.blur(input);
  await waitFor(() => expect(onCommit).toHaveBeenCalledWith(0));

  fireEvent.focus(input);
  fireEvent.change(input, { target: { value: "" } });
  fireEvent.blur(input);
  await waitFor(() => expect(onClear).toHaveBeenCalledTimes(1));
});

import { deferred } from "../../test/deferred";
import { encounterParticipant, renderEncounter } from "./encounterTestFixtures";
import { useState } from "react";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider } from "antd";
import {
  EncounterConditionRecovery,
  EncounterTurnRecoveryActions,
  useConditionRecoveryControls,
} from "./EncounterConditionLifecycle";
import type {
  ConditionLifecycleOptionView,
  ConditionLifecycleResultView,
  ConditionRecoveryOfferView,
  EncounterParticipantView,
} from "../../generated/atlas";
const api = vi.hoisted(() => ({ getEncounterConditionLifecycleActions: vi.fn() }));
vi.mock("../../api/atlasApi", () => api);
beforeEach(() => {
  api.getEncounterConditionLifecycleActions.mockReset();
});
const condition = {
  condition_id: 1,
  name: "Condition",
  value: 2,
  scope: { kind: "everyone" as const },
  extra_action: { kind: "unspecified" as const },
  immunity_override: false,
  parameters: { kind: "none" as const },
  created_at: "now",
  updated_at: "now",
};
function option(action: ConditionRecoveryOfferView): ConditionLifecycleOptionView {
  return {
    ...action,
    condition_ids: [1],
    label: "Recovery",
    available: true,
    unavailable_reason: null,
  };
}
function Rows({ actor }: { actor: EncounterParticipantView }) {
  const controls = useConditionRecoveryControls();
  return (
    <>
      {[
        ...actor.conditions,
        ...(controls.retainedCondition ? [controls.retainedCondition] : []),
      ].map((source) => (
        <div key={source.condition_id.toString()} data-testid="condition-row">
          {source.name}
          {controls.conditionActions(source.condition_id)}
        </div>
      ))}
      {controls.notice}
    </>
  );
}
function setup(action: ConditionLifecycleOptionView, removes = false) {
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 4,
    actions: [action],
  });
  const onApply = vi.fn().mockResolvedValue({
    encounter_key: "encounter",
    request_id: "result",
    check: null,
  });
  function Harness() {
    const [actor, setActor] = useState(
      encounterParticipant({ conditions: [condition] }),
    );
    const [revision, setRevision] = useState(4);
    const [generation, setGeneration] = useState<string | null>(null);
    return (
      <EncounterConditionRecovery
        encounterRef="encounter"
        revision={revision}
        generation={generation}
        participant={actor}
        disabled={false}
        onApply={async (request) => {
          const result = await onApply(request);
          if (removes) {
            api.getEncounterConditionLifecycleActions.mockResolvedValue({
              encounter_revision: 5,
              actions: [],
            });
            setActor({ ...actor, conditions: [] });
            setRevision(5);
          }
          return result;
        }}
      >
        <button onClick={() => setGeneration("changed")}>Change source</button>
        <Rows actor={actor} />
      </EncounterConditionRecovery>
    );
  }
  renderEncounter(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <Harness />
    </ConfigProvider>,
  );
  return onApply;
}
async function open() {
  fireEvent.click(await screen.findByRole("button", { name: "Recover Condition" }));
  await waitFor(() =>
    expect(screen.getByRole("dialog", { name: "Recovery" })).toBeVisible(),
  );
}
it("shows recovery guidance without forms, another clear button, or writes", async () => {
  const onApply = setup(
    option({
      kind: "reminder",
      condition_id: 1,
      text: "Treat Wounds or rest at full HP for 10 minutes.",
    }),
  );
  await open();
  const popup = screen.getByRole("dialog", { name: "Recovery" });
  expect(within(popup).getByText(/Treat Wounds/)).toBeVisible();
  expect(within(popup).queryByRole("button")).toBeNull();
  expect(within(popup).queryByRole("spinbutton")).toBeNull();
  expect(onApply).not.toHaveBeenCalled();
});
it("requires new recovery choices after the reference generation changes at the same revision", async () => {
  const onApply = setup(
    option({ kind: "dying_recovery", check: { dc: 12, modifier: 0 } }),
  );
  await open();
  expect(screen.getByRole("button", { name: "Roll · DC 12" })).toBeEnabled();
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 4,
    actions: [option({ kind: "dying_recovery", check: { dc: 14, modifier: 0 } })],
  });
  fireEvent.click(screen.getByRole("button", { name: "Change source" }));
  const reload = await screen.findByRole("button", { name: "Reload recovery" });
  await waitFor(() => expect(reload).toBeEnabled());
  expect(screen.getByRole("button", { name: "Roll · DC 12" })).toBeDisabled();
  fireEvent.click(reload);
  expect(await screen.findByRole("button", { name: "Roll · DC 14" })).toBeEnabled();
  expect(onApply).not.toHaveBeenCalled();
});
it("uses a direct table outcome for Dying without a result-entry form", async () => {
  const onApply = setup(
    option({ kind: "dying_recovery", check: { dc: 12, modifier: 0 } }),
  );
  await open();
  expect(screen.getByRole("button", { name: "Roll · DC 12" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Success" }));
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        participant_key: "actor",
        expected_encounter_revision: 4,
        action: {
          kind: "dying_recovery",
          check: { kind: "table_degree", degree: "success" },
        },
      }),
    ),
  );
  expect(screen.queryByRole("combobox")).toBeNull();
});
it.each([
  { dc: null, modifier: 5 },
  { dc: 20, modifier: null },
])(
  "does not ask for missing Retch facts with DC $dc and modifier $modifier",
  async (check) => {
    const onApply = setup(
      option({ kind: "retch", condition_id: 1, check, issues: [] }),
    );
    await open();
    expect(screen.queryByRole("button", { name: /^Roll ·/ })).toBeNull();
    expect(screen.queryByRole("spinbutton")).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Critical success" }));
    await waitFor(() =>
      expect(onApply).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          participant_key: "actor",
          expected_encounter_revision: 4,
          action: {
            kind: "retch",
            condition_id: 1,
            check: { kind: "table_degree", degree: "critical_success" },
          },
        }),
      ),
    );
  },
);
it("keeps known Retch as an optional integrated check", async () => {
  const onApply = setup(
    option({
      kind: "retch",
      condition_id: 1,
      check: { dc: 20, modifier: 5 },
      issues: [],
    }),
  );
  await open();
  fireEvent.click(screen.getByRole("button", { name: "Roll · DC 20" }));
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        participant_key: "actor",
        expected_encounter_revision: 4,
        action: {
          kind: "retch",
          condition_id: 1,
          check: { kind: "roll" },
        },
      }),
    ),
  );
});
it("shows unresolved restrictions as hints rather than action questions", async () => {
  setup(
    option({
      kind: "retch",
      condition_id: 1,
      check: { dc: 20, modifier: 5 },
      issues: [
        {
          kind: "needs_fact",
          source_condition_id: 2,
          source_key: "condition:2",
          fact: "relates_to_fascination",
          reason: "Check whether this relates to the fascination.",
          subject: null,
          condition_name: "Fascinated",
          controller_key: null,
          instructions: null,
        },
      ],
    }),
  );
  await open();
  expect(
    screen.getByText("Check whether this relates to the fascination."),
  ).toBeVisible();
  expect(screen.queryByRole("combobox")).toBeNull();
  expect(screen.queryByRole("button", { name: /^Roll ·/ })).toBeNull();
  expect(screen.getByRole("button", { name: "Success" })).toBeEnabled();
});
it("reduces eligible Frightened directly without a minimum questionnaire", async () => {
  const onApply = setup(option({ kind: "frightened_end_turn" }));
  await open();
  fireEvent.click(screen.getByRole("button", { name: "Reduce by 1" }));
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        participant_key: "actor",
        expected_encounter_revision: 4,
        action: { kind: "frightened_end_turn" },
      }),
    ),
  );
  expect(screen.queryByRole("spinbutton")).toBeNull();
});
it("uses the server's Stunned loss and retains the row until the result closes", async () => {
  const onApply = setup(
    option({ kind: "stunned_actions_lost", condition_id: 1, actions_lost: 2 }),
    true,
  );
  await open();
  fireEvent.click(screen.getByRole("button", { name: "Apply reduction" }));
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        participant_key: "actor",
        expected_encounter_revision: 4,
        action: { kind: "stunned_actions_lost", condition_id: 1, actions_lost: 2 },
      }),
    ),
  );
  await screen.findByText("Saved");
  expect(screen.getByTestId("condition-row")).toBeVisible();
  fireEvent.keyDown(screen.getByRole("dialog", { name: "Recovery" }), {
    key: "Escape",
  });
  await waitFor(() => expect(screen.queryByTestId("condition-row")).toBeNull());
});
it.each([
  ["Roll · DC 11", { kind: "roll" }],
  ["Success", { kind: "table_degree", degree: "success" }],
  ["Failure", { kind: "table_degree", degree: "failure" }],
] as const)("uses the damage event's Confused scope for %s", async (button, check) => {
  const onApply = setup(
    option({
      kind: "confused_damage_recovery",
      consequence_key: "damage",
      source_condition_ids: [1, 2],
      qualifying_damage: null,
      check: { dc: 11, modifier: 0 },
    }),
  );
  await open();
  expect(screen.getByText(/After damage from an attack or spell/)).toBeVisible();
  expect(screen.queryByRole("combobox")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: button }));
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        participant_key: "actor",
        expected_encounter_revision: 4,
        action: {
          kind: "confused_damage_recovery",
          consequence_key: "damage",
          check,
        },
      }),
    ),
  );
});

it("offers Frightened reduction directly in turn reminders without opening a dice popover", async () => {
  const action = {
    ...option({ kind: "frightened_end_turn" }),
    label: "Reduce Frightened by 1",
  };
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 4,
    actions: [action],
  });
  const onApply = vi.fn().mockImplementation(async () => {
    api.getEncounterConditionLifecycleActions.mockResolvedValue({
      encounter_revision: 5,
      actions: [],
    });
    return { encounter_key: "encounter", request_id: "reduce", check: null };
  });
  renderEncounter(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterConditionRecovery
        encounterRef="encounter"
        boundaryKey="outgoing"
        contextualTurnActions
        revision={4}
        participant={encounterParticipant({ conditions: [condition] })}
        disabled={false}
        onApply={onApply}
      >
        <EncounterTurnRecoveryActions />
      </EncounterConditionRecovery>
    </ConfigProvider>,
  );
  const button = await screen.findByRole("button", {
    name: "Reduce by 1",
  });
  expect(screen.queryByRole("dialog")).toBeNull();
  fireEvent.click(button);
  await waitFor(() =>
    expect(onApply).toHaveBeenCalledExactlyOnceWith({
      boundary_key: "outgoing",
      expected_encounter_revision: 4,
      participant_key: "actor",
      action: { kind: "frightened_end_turn" },
    }),
  );
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "Reduce by 1" })).toBeNull(),
  );
});

it("keeps a failed turn-recovery read visible with Retry", async () => {
  api.getEncounterConditionLifecycleActions.mockRejectedValue(new Error("Unavailable"));
  renderEncounter(
    <EncounterConditionRecovery
      encounterRef="encounter"
      boundaryKey="outgoing"
      revision={4}
      participant={encounterParticipant()}
      disabled={false}
      contextualTurnActions
      onApply={vi.fn()}
    >
      <EncounterTurnRecoveryActions />
    </EncounterConditionRecovery>,
  );
  expect(await screen.findByText("Recovery choices unavailable")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Reduce by 1" })).toBeNull();
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 4,
    actions: [
      {
        ...option({ kind: "frightened_end_turn" }),
        label: "Reduce Frightened by 1",
      },
    ],
  });
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByRole("button", { name: "Reduce by 1" })).toBeEnabled();
  expect(screen.queryByText("Recovery choices unavailable")).toBeNull();
});

it("retains the pending reduction control until the owner's canonical refresh finishes", async () => {
  const action = {
    ...option({ kind: "frightened_end_turn" }),
    label: "Reduce Frightened by 1",
  };
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 4,
    actions: [action],
  });
  const pending = deferred<ConditionLifecycleResultView>();
  const onApply = vi.fn(() => pending.promise);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const show = (revision: number) => (
    <QueryClientProvider client={client}>
      <EncounterConditionRecovery
        encounterRef="encounter"
        boundaryKey="outgoing"
        revision={revision}
        participant={encounterParticipant()}
        disabled={false}
        contextualTurnActions
        onApply={onApply}
      >
        <EncounterTurnRecoveryActions />
      </EncounterConditionRecovery>
    </QueryClientProvider>
  );
  const view = render(show(4));
  const button = await screen.findByRole("button", { name: /Reduce by 1$/ });
  button.focus();
  fireEvent.click(button);
  api.getEncounterConditionLifecycleActions.mockResolvedValue({
    encounter_revision: 5,
    actions: [],
  });
  view.rerender(show(5));
  await waitFor(() =>
    expect(
      client.getQueryData([
        "condition-lifecycle-actions",
        "encounter",
        "actor",
        "5",
        "outgoing",
        null,
      ]),
    ).toEqual({ encounter_revision: 5, actions: [] }),
  );
  expect(screen.getByRole("button", { name: /Reduce by 1$/ })).toBe(button);
  expect(button).toBeDisabled();
  pending.resolve({ encounter_key: "encounter", request_id: "reduce", check: null });
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: /Reduce by 1$/ })).toBeNull(),
  );
});

import { ConfigProvider } from "antd";
import { fireEvent, render, screen } from "@testing-library/react";
import { EncounterTurnReview } from "./EncounterTurnReview";
import type { EncounterTurnReviewView } from "../../generated/atlas";
import { encounterParticipant } from "./encounterTestFixtures";
function outgoing(boundary_key: string, participant_name: string) {
  return {
    event: "end" as const,
    source_revision: 8,
    participant_removed: false,
    damage_applied: false,
    recovered_episode_ids: [],
    boundary_key,
    participant_name,
    participant_key: boundary_key,
    round_number: 2,
    reminders: [
      {
        kind: "duration_reminder" as const,
        participant_key: boundary_key,
        participant_name,
        condition_id: 1,
        condition_name: "Condition",
        duration: { amount: 1, unit: "minutes" as const, timing: null },
      },
    ],
    persistent_damage_groups: [],
  };
}
function setup() {
  const onCancel = vi.fn();
  const data: EncounterTurnReviewView = {
    encounter_key: "encounter",
    expected_revision: 9,
    current_participant_key: "incoming",
    next_participant_key: "next",
    reminders: [],
    outgoing: outgoing("latest", "Latest"),
    incoming: null,
    next_turn_unavailable_reason: null,
  };
  const props = {
    open: true,
    event: "end" as const,
    hasNext: false,
    boundaryKey: "latest",
    data,
    participants: [],
    pending: false,
    disabled: false,
    loading: false,
    error: null,
    receipt: "",
    onRetry: vi.fn(),
    onCancel,
    encounterRef: "encounter",
    generation: null,
    onLifecycle: vi.fn(),
    onApplyPersistent: vi.fn(),
    onRecoverPersistent: vi.fn(),
    onRemove: vi.fn(),
  };
  const view = render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview {...props} />
    </ConfigProvider>,
  );
  return { props, onCancel, view };
}
it("shows only the current notification and the ordinary close affordance", () => {
  const { onCancel } = setup();
  expect(screen.getByText("Condition")).toBeVisible();
  expect(screen.getByRole("heading", { name: "Latest" })).toBeVisible();
  expect(
    screen.queryByRole("combobox", { name: "Outgoing turn" }),
  ).not.toBeInTheDocument();
  expect(
    screen.queryByRole("button", { name: "Handled at table" }),
  ).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(onCancel).toHaveBeenCalledOnce();
});
it("keeps removed participants' original identity and sources accessible without actionable HP or recovery controls", () => {
  const { props, view, onCancel } = setup();
  view.rerender(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview
        {...props}
        data={{
          ...props.data,
          outgoing: {
            ...props.data.outgoing!,
            participant_removed: true,
            persistent_damage_groups: [
              {
                episode_id: "fire",
                damage_type: "fire",
                selected_source_id: 7,
                sources: [
                  {
                    condition_id: 7,
                    formula: "1d6",
                    multiplier: "normal",
                    recovery_dc: 15,
                  },
                ],
              },
            ],
          },
        }}
      />
    </ConfigProvider>,
  );
  expect(screen.getByRole("heading", { name: "Latest" })).toBeVisible();
  expect(screen.queryByRole("heading", { name: "Persistent damage" })).toBeNull();
  expect(screen.getByText("Participant removed")).toBeInTheDocument();
  expect(screen.getByText("Persistent Damage · 1d6 fire")).toBeInTheDocument();
  expect(
    screen.queryByRole("button", {
      name: /recovery|^Apply .*damage|clear fire effect|roll fire damage/i,
    }),
  ).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Close" }));
  expect(onCancel).toHaveBeenCalledOnce();
  expect(props.onApplyPersistent).not.toHaveBeenCalled();
  expect(props.onRecoverPersistent).not.toHaveBeenCalled();
  expect(props.onLifecycle).not.toHaveBeenCalled();
});

it("offers direct removal beside an expired condition and retains its notice after removal", () => {
  const { props, view } = setup();
  const reminder = {
    kind: "duration_ended" as const,
    participant_key: "latest",
    participant_name: "Latest",
    condition_id: 5,
    condition_name: "Blinded",
  };
  const onRemove = vi.fn().mockResolvedValue(undefined);
  const participant = encounterParticipant({
    participant_key: "latest",
    conditions: [
      {
        condition_id: 5,
        name: "Blinded",
        scope: { kind: "everyone" },
        extra_action: { kind: "unspecified" },
        immunity_override: false,
        parameters: { kind: "none" },
        created_at: "",
        updated_at: "",
      },
    ],
  });
  const renderNotice = (present: boolean, pending = false) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview
        {...props}
        onRemove={onRemove}
        pending={pending}
        participants={[
          { ...participant, conditions: present ? participant.conditions : [] },
        ]}
        data={{
          ...props.data,
          outgoing: {
            ...props.data.outgoing!,
            reminders: present
              ? [reminder]
              : [{ ...reminder, kind: "resolved", result: "Removed" }],
          },
        }}
      />
    </ConfigProvider>
  );
  view.rerender(renderNotice(true));
  const remove = screen.getByRole("button", { name: "Remove Blinded from Latest" });
  expect(remove).toHaveTextContent("Remove condition");
  expect(screen.getByText("Duration ended")).toBeVisible();
  remove.focus();
  fireEvent.click(remove);
  expect(onRemove).toHaveBeenCalledExactlyOnceWith(reminder, "latest");
  view.rerender(renderNotice(true, true));
  expect(remove).toBeDisabled();
  view.rerender(renderNotice(false));
  expect(screen.queryByText("Duration ended")).toBeNull();
  expect(screen.getByRole("status")).toHaveTextContent("Removed");
  expect(screen.getByRole("status")).toHaveFocus();
  expect(screen.getByText("Blinded")).toBeVisible();
  expect(
    screen.queryByRole("button", { name: "Remove Blinded from Latest" }),
  ).toBeNull();
});

it("shows the supplied current Frightened value without guessing an unavailable value", () => {
  const { props, view } = setup();
  const renderValue = (condition_value: number | null) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview
        {...props}
        data={{
          ...props.data,
          outgoing: {
            ...props.data.outgoing!,
            reminders: [
              {
                kind: "condition_recovery",
                participant_key: "latest",
                participant_name: "Latest",
                condition_ids: [1],
                condition_name: "Frightened",
                condition_value,
              },
            ],
          },
        }}
      />
    </ConfigProvider>
  );
  view.rerender(renderValue(2));
  expect(screen.getByRole("heading", { name: "Frightened 2" })).toBeVisible();
  view.rerender(renderValue(null));
  expect(screen.getByRole("heading", { name: "Frightened" })).toBeVisible();
  expect(screen.queryByRole("heading", { name: "Frightened 2" })).toBeNull();
  expect(screen.queryByRole("heading", { name: "Frightened 0" })).toBeNull();
});

it("offers optional tracker removal and keeps its confirmed result with focus", () => {
  const { props, view } = setup();
  const reminder = {
    kind: "tracker_elapsed" as const,
    participant_key: "latest",
    participant_name: "Latest",
    tracker_key: "countdown",
    tracker_name: "Countdown",
  };
  const onRemoveTracker = vi.fn().mockResolvedValue(undefined);
  const notice = (result?: string, pending = false) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview
        {...props}
        onRemoveTracker={onRemoveTracker}
        pending={pending}
        data={{
          ...props.data,
          outgoing: {
            ...props.data.outgoing!,
            reminders: [{ ...reminder, ...(result ? { result } : {}) }],
          },
        }}
      />
    </ConfigProvider>
  );
  view.rerender(notice());
  expect(screen.getByRole("status")).toHaveTextContent("Elapsed");
  const remove = screen.getByRole("button", {
    name: "Remove tracker Countdown from Latest",
  });
  remove.focus();
  fireEvent.click(remove);
  expect(onRemoveTracker).toHaveBeenCalledExactlyOnceWith(reminder, "latest");
  view.rerender(notice(undefined, true));
  expect(remove).toBeDisabled();
  view.rerender(notice("Removed"));
  expect(screen.getByRole("status")).toHaveTextContent("Removed");
  expect(screen.getByRole("status")).toHaveFocus();
  expect(screen.queryByRole("button", { name: /Remove tracker/ })).toBeNull();
  expect(screen.getByText("Countdown")).toBeVisible();
});

it("shows the incoming actor and only start reminders during the start phase", () => {
  const { props, view } = setup();
  const onRemoveTracker = vi.fn().mockResolvedValue(undefined);
  const incoming = (boundaryKey: string) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterTurnReview
        {...props}
        event="start"
        boundaryKey={boundaryKey}
        data={{
          ...props.data,
          incoming: {
            ...props.data.outgoing!,
            event: "start",
            boundary_key: boundaryKey,
            participant_key: "dragon",
            participant_name: "Green Dragon",
            round_number: 3,
            reminders: [
              {
                kind: "tracker_elapsed",
                participant_key: "dragon",
                participant_name: "Green Dragon",
                tracker_key: "breath",
                tracker_name: "Breath",
              },
            ],
          },
        }}
        onRemoveTracker={onRemoveTracker}
      />
    </ConfigProvider>
  );
  view.rerender(incoming("latest"));
  expect(screen.getByRole("heading", { name: "Green Dragon" })).toBeVisible();
  expect(screen.queryByRole("heading", { name: "Latest" })).toBeNull();
  expect(screen.queryByText("Condition")).toBeNull();
  expect(screen.getByText("Round 3")).toBeVisible();
  expect(
    screen.getByRole("button", { name: "Remove tracker Breath from Green Dragon" }),
  ).toHaveTextContent("Remove");
  view.rerender(incoming("dragon-start"));
  fireEvent.click(
    screen.getByRole("button", { name: "Remove tracker Breath from Green Dragon" }),
  );
  expect(onRemoveTracker).toHaveBeenCalledExactlyOnceWith(
    expect.objectContaining({ participant_key: "dragon", tracker_key: "breath" }),
    "dragon-start",
  );
});

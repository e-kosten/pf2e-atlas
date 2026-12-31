import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { ConfigProvider } from "antd";
import { EncounterHpEditor } from "./EncounterHpEditor";
import { encounterParticipant } from "./encounterTestFixtures";
function setup(onAction = vi.fn().mockResolvedValue(true)) {
  const current = encounterParticipant({
    track_dying: false,
    participant_key: "a",
    display_name: "Mage",
    participant_kind: "creature",
    side: "enemy",
    current_hp: 20,
    max_hp: 25,
    temporary_hp: 2,
  });
  const onCommitted = vi.fn(),
    onCancel = vi.fn();
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterHpEditor
        current={current}
        disabled={false}
        pending={false}
        onAction={onAction}
        onCommitted={onCommitted}
        onCancel={onCancel}
      />
    </ConfigProvider>,
  );
  return { onAction, onCommitted, onCancel };
}
it("sends one atomic raw correction for all edited fields and Cancel does not write", async () => {
  const { onAction, onCommitted, onCancel } = setup();
  fireEvent.change(screen.getByLabelText("Current HP"), {
    target: { value: " 20 - 3 " },
  });
  fireEvent.change(screen.getByLabelText("Maximum HP"), {
    target: { value: "30 + 2" },
  });
  fireEvent.change(screen.getByLabelText("Temporary HP"), { target: { value: "0" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onAction).toHaveBeenCalledOnce());
  expect(onAction).toHaveBeenCalledWith({
    kind: "set_values",
    current: { input: " 20 - 3 " },
    maximum: { input: "30 + 2" },
    temporary: "0",
  });
  expect(onCommitted).toHaveBeenCalledWith(true);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(onCancel).toHaveBeenCalledOnce();
  expect(onAction).toHaveBeenCalledOnce();
});

it("allows clearing temporary HP while leaving untouched fields out of the correction", async () => {
  const { onAction } = setup();
  fireEvent.change(screen.getByLabelText("Temporary HP"), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onAction).toHaveBeenCalledExactlyOnceWith({
      kind: "set_values",
      temporary: "",
    }),
  );
});

it("closes an untouched form without writing and preserves explicit same-value intent", async () => {
  const { onAction, onCancel } = setup();
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onCancel).toHaveBeenCalledOnce());
  expect(onAction).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Maximum HP"), { target: { value: "26" } });
  fireEvent.change(screen.getByLabelText("Maximum HP"), { target: { value: "25" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onAction).toHaveBeenCalledExactlyOnceWith({
      kind: "set_values",
      maximum: { input: "25" },
    }),
  );
});
it("keeps the raw correction after failure and empty current is explicit unknown", async () => {
  const { onAction, onCommitted } = setup(
    vi.fn().mockRejectedValue(new Error("Invalid formula")),
  );
  fireEvent.change(screen.getByLabelText("Current HP"), {
    target: { value: "2 + bad" },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onAction).toHaveBeenCalledExactlyOnceWith({
      kind: "set_values",
      current: { input: "2 + bad" },
    }),
  );
  expect(screen.getByLabelText("Current HP")).toHaveValue("2 + bad");
  expect(onCommitted).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("Current HP"), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onAction).toHaveBeenLastCalledWith({
      kind: "set_values",
      current: { input: null },
    }),
  );
});

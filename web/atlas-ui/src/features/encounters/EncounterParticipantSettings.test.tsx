import { deferred } from "../../test/deferred";
import { replaceMarkdown } from "../../test/markdownEditor";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ConfigProvider } from "antd";
import type { ReactNode } from "react";
import { EncounterParticipantSettings } from "./EncounterParticipantSettings";
import { encounterParticipant } from "./encounterTestFixtures";

const wrapper = ({ children }: { children: ReactNode }) => (
  <ConfigProvider theme={{ token: { motion: false } }}>{children}</ConfigProvider>
);

const participant = encounterParticipant({
  track_dying: false,
  revision: 7,
  participant_key: "pc",
  display_name: "Mira",
  max_hp: 20,
  current_hp: 12,
  temporary_hp: 3,
  initiative: 14,
  note: "Lantern",
});
async function openSettings() {
  fireEvent.click(screen.getByRole("button", { name: "Participant settings" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Edit participant" }));
  return screen.findByRole("dialog", { name: "Participant settings" });
}
it("saves participant metadata as one complete revision-checked write and cancels without writing", async () => {
  const onUpdate = vi.fn().mockResolvedValue(true);
  render(
    <EncounterParticipantSettings
      participant={participant}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
    />,
    { wrapper },
  );
  const dialog = await openSettings();
  fireEvent.change(within(dialog).getByLabelText("Participant name"), {
    target: { value: "Mira Dawn" },
  });
  replaceMarkdown(within(dialog).getByLabelText("Participant notes"), "North door");
  expect(onUpdate).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onUpdate).toHaveBeenCalledOnce());
  expect(onUpdate).toHaveBeenCalledWith("pc", {
    expected_revision: 7,
    display_name: "Mira Dawn",
    note: "North door",
  });
  await waitFor(() => expect(dialog).not.toBeVisible());
  const reopened = await openSettings();
  fireEvent.change(within(reopened).getByLabelText("Participant name"), {
    target: { value: "Discard" },
  });
  fireEvent.click(within(reopened).getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(reopened).not.toBeVisible());
  expect(onUpdate).toHaveBeenCalledOnce();
});

it("retains failed metadata drafts while refreshing untouched fields and expected revision", async () => {
  const onUpdate = vi.fn().mockRejectedValue(new Error("Conflict"));
  const { rerender } = render(
    <EncounterParticipantSettings
      participant={participant}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
    />,
    { wrapper },
  );
  const dialog = await openSettings();
  fireEvent.change(within(dialog).getByLabelText("Participant name"), {
    target: { value: "Retained name" },
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onUpdate).toHaveBeenCalledExactlyOnceWith("pc", {
      expected_revision: 7,
      display_name: "Retained name",
    }),
  );
  rerender(
    <EncounterParticipantSettings
      participant={{ ...participant, revision: 8, initiative: 19, current_hp: 5 }}
      disabled={false}
      pending={false}
      error="Participant changed"
      onUpdate={onUpdate}
    />,
  );
  await waitFor(() =>
    expect(within(dialog).getByText("Participant changed")).toBeVisible(),
  );
  expect(within(dialog).getByLabelText("Participant name")).toHaveValue(
    "Retained name",
  );
  expect(within(dialog).getByLabelText("Participant initiative")).toHaveValue("19");
  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(onUpdate).toHaveBeenLastCalledWith("pc", {
      expected_revision: 8,
      display_name: "Retained name",
    }),
  );
});

it("retains the editor after a committed write until canonical read recovery completes", async () => {
  const write = deferred<boolean>();
  const onUpdate = vi.fn(() => write.promise);
  const { rerender } = render(
    <EncounterParticipantSettings
      participant={participant}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
    />,
    { wrapper },
  );
  const dialog = await openSettings();
  fireEvent.change(within(dialog).getByLabelText("Participant name"), {
    target: { value: "Saved name" },
  });
  // The feature mutation owner disables editing before returning a saved/read-failed outcome.

  fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onUpdate).toHaveBeenCalledOnce());
  rerender(
    <EncounterParticipantSettings
      participant={participant}
      disabled
      pending={false}
      onUpdate={onUpdate}
      recovery={<div>Saved; retry the read</div>}
    />,
  );
  await act(async () => write.resolve(false));
  expect(within(dialog).getByText("Saved; retry the read")).toBeVisible();
  expect(dialog).toBeVisible();
  expect(within(dialog).getByLabelText("Participant name")).toHaveValue("Saved name");
  expect(within(dialog).getByRole("button", { name: "Save" })).toBeDisabled();
  rerender(
    <EncounterParticipantSettings
      participant={{ ...participant, display_name: "Saved name", revision: 8 }}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
    />,
  );
  await waitFor(() => expect(dialog).not.toBeVisible());
  expect(onUpdate).toHaveBeenCalledOnce();
});

it("updates Track dying separately while retaining an unfinished metadata draft", async () => {
  const onUpdate = vi.fn();
  const onLifeSettings = vi.fn().mockResolvedValue(true);
  const props = {
    participant,
    disabled: false,
    pending: false,
    onUpdate,
    onLifeSettings,
  };
  const { rerender } = render(<EncounterParticipantSettings {...props} />, { wrapper });
  fireEvent.click(screen.getByRole("button", { name: "Participant settings" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Edit participant" }));
  const name = await screen.findByLabelText("Participant name");
  fireEvent.change(name, { target: { value: "Unfinished name" } });
  fireEvent.click(screen.getByRole("checkbox", { name: "Track dying" }));
  expect(onLifeSettings).toHaveBeenCalledWith({ track_dying: true });
  expect(onUpdate).not.toHaveBeenCalled();
  rerender(
    <EncounterParticipantSettings
      {...props}
      participant={{ ...participant, track_dying: true, revision: 8 }}
    />,
  );
  expect(name).toHaveValue("Unfinished name");
  expect(screen.getByRole("checkbox", { name: "Track dying" })).toBeChecked();
});

it("saves life facts separately and preserves an unfinished participant name", async () => {
  const onLifeSettings = vi.fn().mockResolvedValue(true);
  const onUpdate = vi.fn().mockResolvedValue(true);
  render(
    <EncounterParticipantSettings
      participant={{ ...participant, track_dying: true }}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
      onLifeSettings={onLifeSettings}
    />,
    { wrapper },
  );
  const dialog = await openSettings();
  fireEvent.change(within(dialog).getByLabelText("Participant name"), {
    target: { value: "Unfinished name" },
  });
  expect(
    within(dialog).queryByRole("spinbutton", { name: "Level override" }),
  ).not.toBeInTheDocument();
  fireEvent.change(
    within(dialog).getByRole("spinbutton", { name: "Death threshold" }),
    { target: { value: "5" } },
  );
  fireEvent.blur(within(dialog).getByRole("spinbutton", { name: "Death threshold" }));
  await waitFor(() =>
    expect(onLifeSettings).toHaveBeenCalledWith({
      track_dying: true,
      base_death_threshold: 5,
    }),
  );
  expect(onUpdate).not.toHaveBeenCalled();
  expect(within(dialog).getByLabelText("Participant name")).toHaveValue(
    "Unfinished name",
  );
});

it("keeps drafts editable and the selected mortality stable through a pending life write", async () => {
  const write = deferred<boolean>();
  const onLifeSettings = vi.fn(() => write.promise);
  const props = {
    participant: { ...participant, track_dying: true },
    disabled: false,
    pending: false,
    onUpdate: vi.fn(),
    onLifeSettings,
  };
  const { rerender } = render(<EncounterParticipantSettings {...props} />, { wrapper });
  const dialog = await openSettings();
  const name = within(dialog).getByLabelText("Participant name");
  fireEvent.change(name, { target: { value: "Draft" } });
  fireEvent.click(within(dialog).getByRole("radio", { name: "Dead" }));
  rerender(<EncounterParticipantSettings {...props} disabled pending />);
  expect(within(dialog).getByRole("radio", { name: "Dead" })).toBeChecked();
  expect(name).toBeEnabled();
  expect(within(dialog).getByRole("button", { name: "Save" })).toBeDisabled();
  rerender(
    <EncounterParticipantSettings
      {...props}
      participant={{ ...props.participant, mortality: "dead", revision: 8 }}
    />,
  );
  await act(async () => write.resolve(true));
  expect(within(dialog).getByRole("radio", { name: "Dead" })).toBeChecked();
  expect(within(dialog).getByLabelText("Participant name")).toBe(name);
  expect(name).toHaveValue("Draft");
  expect(onLifeSettings).toHaveBeenCalledExactlyOnceWith({
    track_dying: true,
    mortality: "dead",
  });
  expect(props.onUpdate).not.toHaveBeenCalled();
  expect(dialog).toBeVisible();
});
it("restores the confirmed mortality after a failed write", async () => {
  const write = deferred<boolean>();
  const onLifeSettings = vi.fn(() => write.promise);
  const onUpdate = vi.fn();
  render(
    <EncounterParticipantSettings
      participant={{ ...participant, track_dying: true }}
      disabled={false}
      pending={false}
      onUpdate={onUpdate}
      onLifeSettings={onLifeSettings}
    />,
    { wrapper },
  );
  fireEvent.click(screen.getByRole("button", { name: "Participant settings" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Edit participant" }));
  fireEvent.click(screen.getByRole("radio", { name: "Dead" }));
  expect(screen.getByRole("radio", { name: "Dead" })).toBeChecked();
  expect(onLifeSettings).toHaveBeenCalledExactlyOnceWith({
    track_dying: true,
    mortality: "dead",
  });
  expect(onUpdate).not.toHaveBeenCalled();
  await act(async () => write.reject(new Error("Conflict")));
  expect(screen.getByRole("radio", { name: "Alive" })).toBeChecked();
  expect(await screen.findByText("Could not save settings.")).toBeVisible();
});

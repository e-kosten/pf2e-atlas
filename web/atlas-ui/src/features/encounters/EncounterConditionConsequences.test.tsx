import { deferred } from "../../test/deferred";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { renderWithAtlas as render } from "../../test/render";
import { ConfigProvider } from "antd";
import { previewEncounterDrainedConsequence } from "../../api/atlasApi";
import { EncounterConditionConsequences } from "./EncounterConditionConsequences";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  previewEncounterDrainedConsequence: vi.fn(),
}));

it("retains the Drained HP preview through edits and failed refreshes without authorizing Apply", async () => {
  const initial = {
    current_before: 10,
    current_after: 5,
    maximum_before: 20,
    maximum_after: 15,
  };
  vi.mocked(previewEncounterDrainedConsequence).mockResolvedValue(initial);
  const onResolve = vi.fn();
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterConditionConsequences
        encounterRef="encounter"
        encounterRevision={1}
        row={{
          display_condition_id: 1,
          consequence_key: "consequence",
          participant_key: "actor",
          magnitude_increase: 1,
        }}
        level={5}
        disabled={false}
        pending={false}
        onResolve={onResolve}
      />
    </ConfigProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "HP loss" }));
  const previous = await screen.findByText("10 → 5");
  const input = screen.getByRole("spinbutton", { name: "Level for Drained" });
  const refresh = deferred<typeof initial>();
  vi.mocked(previewEncounterDrainedConsequence).mockReturnValueOnce(refresh.promise);
  act(() => input.focus());
  fireEvent.change(input, { target: { value: "6" } });
  expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
  await waitFor(() =>
    expect(previewEncounterDrainedConsequence).toHaveBeenCalledTimes(2),
  );
  const request = {
    consequence_key: "consequence",
    expected_encounter_revision: 1,
    level: 6,
    apply_hp_loss: true,
  };
  expect(previewEncounterDrainedConsequence).toHaveBeenLastCalledWith("encounter", {
    ...request,
    request_id: "preview",
  });
  expect(previous).toBeInTheDocument();
  expect(input).toHaveFocus();
  expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
  await act(async () => refresh.reject(new Error("Unavailable")));
  await screen.findByText(/Previous preview shown/);
  expect(previous).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
  vi.mocked(previewEncounterDrainedConsequence).mockResolvedValue({
    ...initial,
    current_after: 4,
    maximum_after: 14,
  });
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await screen.findByText("10 → 4");
  expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled();
  expect(onResolve).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  await waitFor(() => expect(onResolve).toHaveBeenCalledExactlyOnceWith(request));
});

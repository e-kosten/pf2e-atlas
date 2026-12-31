import { deferred } from "../../test/deferred";
import { renderWithAtlas as render } from "../../test/render";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { ConfigProvider } from "antd";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { EncounterDifficulty } from "./EncounterDifficulty";
import type { EncounterDifficultyView } from "../../generated/atlas";
import { previewEncounterDifficulty } from "../../api/atlasApi";
vi.mock("../../api/atlasApi", () => ({ previewEncounterDifficulty: vi.fn() }));
beforeEach(() => {
  vi.mocked(previewEncounterDifficulty).mockReset();
});
const initial: EncounterDifficultyView = {
  rules: [],
  reference: { party_level: null, party_size: null },
  party_level: 5,
  party_size: 4,
  pc_count: 4,
  basis: "From encounter PC levels.",
  reference_note: null,
  total_xp: 80,
  known_xp: 80,
  xp_per_pc: 80,
  award_note: "Encounter XP × 4 ÷ 4, rounded down.",
  rating: "Moderate",
  budgets: [
    { label: "Trivial", xp: 40 },
    { label: "Low", xp: 60 },
    { label: "Moderate", xp: 80 },
    { label: "Severe", xp: 120 },
    { label: "Extreme", xp: 160 },
  ],
  opposition: [
    {
      participant_key: "a",
      name: "Enemy",
      kind: "Creature",
      level: 7,
      xp: 80,
      unavailable_reason: null,
    },
  ],
};
function setup(
  onSave = vi.fn().mockResolvedValue(undefined),
  value = initial,
  onReference = vi.fn(),
) {
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EncounterDifficulty
        encounterKey="encounter"
        revision={9}
        value={value}
        onPreview={(request) => previewEncounterDifficulty("encounter", request)}
        disabled={false}
        onSave={onSave}
        onReference={onReference}
      />
    </ConfigProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: /Encounter difficulty:/ }));
  return { onSave, onReference };
}
it("previews edits without saving, and submits one explicit reference", async () => {
  const read = deferred<EncounterDifficultyView>();
  vi.mocked(previewEncounterDifficulty).mockReturnValue(read.promise);
  const { onSave } = setup();
  const input = screen.getByRole("spinbutton", { name: "Party level" });
  fireEvent.change(input, { target: { value: "6" } });
  await waitFor(() =>
    expect(previewEncounterDifficulty).toHaveBeenCalledWith("encounter", {
      expected_revision: 9,
      reference: { party_level: 6, party_size: null },
    }),
  );
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  expect(onSave).not.toHaveBeenCalled();
  read.resolve({ ...initial, party_level: 6, total_xp: 60, rating: "Low" });
  expect(await screen.findByText("Low · 60 XP")).toBeVisible();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
  expect(onSave).toHaveBeenCalledWith({ party_level: 6, party_size: null });
});
it("keeps a failed preview local and offers retry without enabling save", async () => {
  vi.mocked(previewEncounterDifficulty).mockRejectedValue(new Error("Disconnected"));
  const { onSave } = setup();
  fireEvent.change(screen.getByRole("spinbutton", { name: "PC count" }), {
    target: { value: "5" },
  });
  await waitFor(() =>
    expect(screen.getByText("Difficulty preview could not update")).toBeVisible(),
  );
  expect(screen.getByText("Previous calculation · update failed")).toBeVisible();
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  vi.mocked(previewEncounterDifficulty).mockResolvedValue({
    ...initial,
    party_size: 5,
  });
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Save" })).toBeEnabled(),
  );
  expect(previewEncounterDifficulty).toHaveBeenNthCalledWith(2, "encounter", {
    expected_revision: 9,
    reference: { party_level: null, party_size: 5 },
  });
  expect(onSave).not.toHaveBeenCalled();
});
it("does not present missing opponent XP as a complete total", async () => {
  setup(undefined, {
    ...initial,
    total_xp: null,
    rating: null,
    opposition: [
      {
        ...initial.opposition[0],
        xp: null,
        unavailable_reason: "Participant level is unavailable.",
      },
    ],
  });
  await waitFor(() =>
    expect(screen.getByText(/Participant level is unavailable/)).toBeVisible(),
  );
  expect(screen.queryByRole("progressbar")).toBeNull();
  expect(
    within(screen.getByRole("dialog", { name: "Encounter difficulty" })).getByRole(
      "img",
      { name: "Difficulty incomplete" },
    ),
  ).toBeVisible();
  expect(
    screen.getByRole("button", { name: "Encounter difficulty: Difficulty incomplete" }),
  ).toBeVisible();
});

it.each([
  ["Party level", "ArrowUp", 38, { party_level: 6, party_size: null }],
  ["Party level", "ArrowDown", 40, { party_level: 4, party_size: null }],
  ["PC count", "ArrowUp", 38, { party_level: null, party_size: 5 }],
])(
  "steps from the automatic value for %s %s",
  async (label, key, keyCode, reference) => {
    vi.mocked(previewEncounterDifficulty).mockResolvedValue(initial);
    setup();
    const input = screen.getByRole("spinbutton", { name: label });
    expect(input).toHaveValue(label === "Party level" ? "Auto: 5" : "Auto: 4");
    fireEvent.keyDown(input, { key, code: key, keyCode });
    await waitFor(() =>
      expect(previewEncounterDifficulty).toHaveBeenCalledWith("encounter", {
        expected_revision: 9,
        reference,
      }),
    );
  },
);
it("uses an exact native rules destination and retains the draft after reading rules", async () => {
  vi.mocked(previewEncounterDifficulty).mockResolvedValue(initial);
  const navigation = {
    record_key: "journals:S55aqwWIzpQRFhcq",
    embedded_path: [{ collection: "/pages", identity: { Stable: "WZgFEMDSP9TvYc4u" } }],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
  const { onReference } = setup(undefined, {
    ...initial,
    rules: [{ title: "Encounter Budget", navigation }],
  });
  fireEvent.change(screen.getByRole("spinbutton", { name: "Party level" }), {
    target: { value: "6" },
  });
  const link = screen.getByRole("link", { name: "Encounter Budget" });
  expect(new URL(link.getAttribute("href")!, location.origin).pathname).toBe(
    "/records/journals:S55aqwWIzpQRFhcq",
  );
  expect(
    selectedNavigation(
      parseSearchParams(new URL(link.getAttribute("href")!, "http://localhost").search),
      navigation.record_key,
    ),
  ).toEqual(navigation);
  let prevented: boolean | undefined;
  document.addEventListener(
    "click",
    (event) => {
      prevented = event.defaultPrevented;
      event.preventDefault();
    },
    { once: true },
  );
  fireEvent.click(link, { ctrlKey: true });
  expect(prevented).toBe(false);
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(onReference).toHaveBeenCalledWith(
    navigation.record_key,
    expect.any(HTMLElement),
    navigation,
  );
  fireEvent.click(screen.getByRole("button", { name: /Encounter difficulty:/ }));
  await waitFor(() =>
    expect(screen.getByRole("spinbutton", { name: "Party level" })).toHaveValue("6"),
  );
});

it("offers plain party inputs without requiring PCs or showing average narration", async () => {
  setup(undefined, {
    ...initial,
    party_level: null,
    party_size: null,
    pc_count: 0,
    basis: "Suggested level 5 · rounded party average.",
    total_xp: null,
    rating: null,
    budgets: [],
  });
  expect(
    screen.getByRole("button", { name: "Encounter difficulty: Difficulty" }),
  ).toBeVisible();
  expect(screen.getByRole("spinbutton", { name: "Party level" })).toHaveValue("");
  expect(screen.getByRole("spinbutton", { name: "PC count" })).toHaveValue("");
  await waitFor(() =>
    expect(screen.getByText("Enter party level and size, or add PCs.")).toBeVisible(),
  );
  expect(screen.queryByText(/rounded party average/)).toBeNull();
  expect(screen.queryByText("Set party reference")).toBeNull();
});

it("keeps colliding budget ticks keyboard-accessible", async () => {
  setup();
  const meter = within(
    screen.getByRole("dialog", { name: "Encounter difficulty" }),
  ).getByRole("progressbar", { name: "Encounter XP" });
  await waitFor(() => expect(meter).toBeVisible());
  expect(meter).toHaveAttribute(
    "aria-valuetext",
    "Moderate, 80 XP; Extreme budget 160 XP",
  );
  expect(screen.queryByText(/Includes defeated/)).not.toBeInTheDocument();
  const low = screen.getByRole("button", { name: "Low 60 XP" });
  expect(low.closest("[data-colliding]")).not.toBeNull();
  act(() => low.focus());
  expect(low).toHaveFocus();
  expect(await screen.findByRole("tooltip", { name: "Low 60 XP" })).toBeVisible();
});

it("opens the XP award caption with a direct click without relying on hover or native focus", async () => {
  setup();
  const award = screen.getByRole("button", { name: "XP award calculation" });
  fireEvent.click(award);
  expect(
    await screen.findByRole("tooltip", { name: initial.award_note! }),
  ).toBeVisible();
  expect(award).toHaveFocus();
  fireEvent.keyDown(award, { key: "Escape" });
  await waitFor(() =>
    expect(screen.queryByRole("tooltip", { name: initial.award_note! })).toBeNull(),
  );
  expect(award).toHaveFocus();
});

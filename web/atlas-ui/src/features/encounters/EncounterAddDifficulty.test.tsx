import { deferred } from "../../test/deferred";
import { refreshOpenEncounter } from "./encounterQueries";
import { createAtlasQueryClient } from "../../app/queryClient";
import * as api from "../../api/atlasApi";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ConfigProvider, Form, InputNumber, Select } from "antd";
import {
  act,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { useState } from "react";
import type {
  EncounterDifficultyView,
  CompareEncounterAdditionRequest,
} from "../../generated/atlas";
import {
  EncounterAddDifficulty,
  useEncounterAddition,
  encounterRecordAddition,
  type EncounterRecordAddForm,
} from "./EncounterAddDifficulty";
afterEach(() => {
  vi.restoreAllMocks();
});
const current: EncounterDifficultyView = {
  rules: [],
  reference: { party_level: null, party_size: null },
  party_level: 5,
  party_size: 4,
  pc_count: 4,
  basis: "From encounter PC levels.",
  reference_note: null,
  total_xp: 80,
  known_xp: 80,
  rating: "Moderate",
  xp_per_pc: 80,
  award_note: null,
  budgets: [
    { label: "Trivial", xp: 40 },
    { label: "Low", xp: 60 },
    { label: "Moderate", xp: 80 },
    { label: "Severe", xp: 120 },
    { label: "Extreme", xp: 160 },
  ],
  opposition: [],
};
function setup(
  onPreview: (
    request: CompareEncounterAdditionRequest,
  ) => Promise<EncounterDifficultyView>,
) {
  vi.spyOn(api, "compareEncounterAddition").mockImplementation(
    async (encounter_key, request) => ({
      encounter_key,
      record_key: request.addition.record_ref,
      revision: request.expected_revision!,
      artifact_generation: "catalog",
      current,
      projected: await onPreview(request),
    }),
  );
  function Harness() {
    const [form] = Form.useForm<EncounterRecordAddForm>();
    const [selection, setSelection] = useState<string | null>(null);
    const [revision, setRevision] = useState(1);
    Form.useWatch("quantity", form);
    Form.useWatch("adjustment", form);
    const review = useEncounterAddition({
      encounterKey: "encounter",
      revision,
      recordName: selection === "actors:trap" ? "Trap" : "Ogre",
      addition: selection
        ? encounterRecordAddition(selection, selection === "actors:ogre", form)
        : null,
      disabled: false,
    });
    return (
      <Form form={form}>
        <button type="button" onClick={() => setSelection("actors:ogre")}>
          Choose ogre
        </button>
        <button type="button" onClick={() => setSelection("actors:trap")}>
          Choose trap
        </button>
        <button type="button" onClick={() => setRevision(2)}>
          Refresh encounter
        </button>
        <Form.Item name="quantity" initialValue={1}>
          <InputNumber aria-label="Quantity" />
        </Form.Item>
        <Form.Item name="adjustment">
          <Select
            aria-label="Adjustment"
            options={[{ value: "elite", label: "Elite" }]}
          />
        </Form.Item>
        <EncounterAddDifficulty review={review} value={current} />
        <button disabled={!review.ready}>Add</button>
      </Form>
    );
  }
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Harness />
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return screen.getByRole("region", { name: "Encounter difficulty preview" });
}
it("shows current difficulty, then previews quantity and adjustment without an editor", async () => {
  const onPreview = vi
    .fn()
    .mockResolvedValue({ ...current, total_xp: 120, rating: "Severe" });
  const bar = setup(onPreview);
  expect(within(bar).getByText("Current encounter")).toBeVisible();
  expect(within(bar).getByText("Moderate · 80 XP")).toBeVisible();
  expect(onPreview).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Choose ogre" }));
  await waitFor(() =>
    expect(within(bar).getByText("After adding 1 × Ogre")).toBeVisible(),
  );
  fireEvent.change(screen.getByRole("spinbutton", { name: "Quantity" }), {
    target: { value: "2" },
  });
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Adjustment" }));
  fireEvent.click(screen.getByText("Elite", { exact: true }));
  await waitFor(() =>
    expect(onPreview).toHaveBeenLastCalledWith({
      expected_revision: 1,
      addition: {
        record_ref: "actors:ogre",
        quantity: 2,
        participant_variant: "elite",
      },
    }),
  );
  await waitFor(() =>
    expect(within(bar).getByText("After adding 2 × Ogre")).toBeVisible(),
  );
  expect(within(bar).queryByRole("spinbutton")).toBeNull();
  expect(within(bar).queryByRole("button", { name: "Retry" })).toBeNull();
});
it("retains a named previous scenario across selections and failures, but not revisions", async () => {
  const onPreview = vi
    .fn()
    .mockResolvedValue({ ...current, total_xp: 120, rating: "Severe" });
  const bar = setup(onPreview);
  fireEvent.click(screen.getByRole("button", { name: "Choose ogre" }));
  await waitFor(() => expect(within(bar).getByText("Severe · 120 XP")).toBeVisible());
  onPreview.mockRejectedValue(new Error("Disconnected"));
  fireEvent.change(screen.getByRole("spinbutton", { name: "Quantity" }), {
    target: { value: "2" },
  });
  await waitFor(() =>
    expect(within(bar).getByText("Update failed · previous: 1 × Ogre")).toBeVisible(),
  );
  expect(within(bar).getByText("Severe · 120 XP")).toBeVisible();
  onPreview.mockResolvedValue({ ...current, total_xp: 160, rating: "Extreme" });
  fireEvent.click(within(bar).getByRole("button", { name: "Retry" }));
  await waitFor(() =>
    expect(within(bar).getByText("After adding 2 × Ogre")).toBeVisible(),
  );
  expect(within(bar).getByText("Extreme · 160 XP")).toBeVisible();
  const track = within(bar).getByRole("progressbar");
  expect(track.querySelector(".encounter-difficulty-meter__solid")).toHaveStyle({
    width: "50%",
  });
  expect(track.querySelector(".encounter-difficulty-meter__additional")).toHaveStyle({
    width: "50%",
  });
  onPreview.mockImplementation(() => new Promise(() => {}));
  fireEvent.click(screen.getByRole("button", { name: "Choose trap" }));
  expect(within(bar).getByText("After adding 2 × Ogre")).toBeVisible();
  await within(bar).findByText("Updating…");
  expect(within(bar).getByText("Extreme · 160 XP")).toBeVisible();
  expect(within(bar).getByText("Moderate · 80 XP")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Refresh encounter" }));
  expect(within(bar).queryByText("Extreme · 160 XP")).toBeNull();
  expect(screen.getByRole("button", { name: "Add" })).toBeDisabled();
  expect(within(bar).getByText("Moderate · 80 XP")).toBeVisible();
});

it("replaces fast quantity and selection results without intermediate captions or mismatched totals", async () => {
  const first = deferred<EncounterDifficultyView>();
  const second = deferred<EncounterDifficultyView>();
  const trap = deferred<EncounterDifficultyView>();
  const onPreview = vi
    .fn()
    .mockReturnValueOnce(first.promise)
    .mockReturnValueOnce(second.promise)
    .mockReturnValueOnce(trap.promise);
  const bar = setup(onPreview);
  fireEvent.click(screen.getByRole("button", { name: "Choose ogre" }));
  await act(async () => first.resolve({ ...current, total_xp: 120, rating: "Severe" }));
  await within(bar).findByText("After adding 1 × Ogre");
  const heading = within(bar).getByText("After adding 1 × Ogre").parentElement!;
  const frames: string[] = [heading.textContent!];
  const observer = new MutationObserver(() => frames.push(heading.textContent!));
  observer.observe(heading, { childList: true, characterData: true, subtree: true });
  try {
    fireEvent.change(screen.getByRole("spinbutton", { name: "Quantity" }), {
      target: { value: "2" },
    });
    expect(heading).toHaveTextContent("After adding 1 × Ogre · Severe · 120 XP");
    await waitFor(() => expect(onPreview).toHaveBeenCalledTimes(2));
    expect(heading).toHaveTextContent("After adding 1 × Ogre · Severe · 120 XP");
    await act(async () =>
      second.resolve({ ...current, total_xp: 160, rating: "Extreme" }),
    );
    await within(bar).findByText("After adding 2 × Ogre");
    fireEvent.click(screen.getByRole("button", { name: "Choose trap" }));
    expect(heading).toHaveTextContent("After adding 2 × Ogre · Extreme · 160 XP");
    await act(async () =>
      trap.resolve({ ...current, total_xp: 200, rating: "Above Extreme" }),
    );
    await within(bar).findByText("After adding 2 × Trap");
    expect(frames.length).toBeGreaterThan(1);
    expect(frames[frames.length - 1]).toBe(
      "After adding 2 × Trap · Above Extreme · 200 XP",
    );
    for (const frame of frames) {
      expect([
        "After adding 1 × Ogre · Severe · 120 XP",
        "After adding 2 × Ogre · Extreme · 160 XP",
        "After adding 2 × Trap · Above Extreme · 200 XP",
      ]).toContain(frame);
    }
  } finally {
    observer.disconnect();
  }
});

it("starts a new selection immediately and ignores its late superseded response", async () => {
  const ogre = deferred<EncounterDifficultyView>();
  const trap = deferred<EncounterDifficultyView>();
  const onPreview = vi.fn((request: CompareEncounterAdditionRequest) =>
    request.addition.record_ref === "actors:ogre" ? ogre.promise : trap.promise,
  );
  const bar = setup(onPreview);
  await act(async () =>
    fireEvent.click(screen.getByRole("button", { name: "Choose ogre" })),
  );
  expect(onPreview).toHaveBeenCalledOnce();
  await act(async () =>
    fireEvent.click(screen.getByRole("button", { name: "Choose trap" })),
  );
  expect(onPreview.mock.calls.map(([request]) => request.addition.record_ref)).toEqual([
    "actors:ogre",
    "actors:trap",
  ]);
  await act(async () => trap.resolve({ ...current, total_xp: 160, rating: "Extreme" }));
  await waitFor(() =>
    expect(within(bar).getByText("After adding 1 × Trap")).toBeVisible(),
  );
  expect(within(bar).getByText("Extreme · 160 XP")).toBeVisible();
  await act(async () => ogre.resolve({ ...current, total_xp: 120, rating: "Severe" }));
  await waitFor(() =>
    expect(within(bar).getByText("After adding 1 × Trap")).toBeVisible(),
  );
  expect(within(bar).getByText("Extreme · 160 XP")).toBeVisible();
  expect(within(bar).queryByText("Severe · 120 XP")).toBeNull();
});

it("shows a completed unavailable result instead of masking it with a retained total", async () => {
  const onPreview = vi
    .fn()
    .mockResolvedValue({ ...current, total_xp: 120, rating: "Severe" });
  const bar = setup(onPreview);
  fireEvent.click(screen.getByRole("button", { name: "Choose ogre" }));
  await within(bar).findByText("Severe · 120 XP");
  onPreview.mockResolvedValue({
    ...current,
    total_xp: null,
    rating: null,
    opposition: [
      {
        participant_key: null,
        name: "Trap",
        kind: "Hazard",
        level: 5,
        xp: null,
        unavailable_reason: "Hazard complexity is unavailable.",
      },
    ],
  });
  fireEvent.click(screen.getByRole("button", { name: "Choose trap" }));
  await within(bar).findByText("After adding 1 × Trap");
  expect(within(bar).getByText("Difficulty incomplete")).toBeVisible();
  expect(within(bar).queryByText("Severe · 120 XP")).toBeNull();
  expect(within(bar).getByRole("progressbar")).toHaveAttribute(
    "aria-valuetext",
    expect.stringContaining("80 XP"),
  );
});

it("checks the scenario, form and owner again before creating the guarded command", async () => {
  const scenario = { artifact_generation: "catalog", use_id: "party-3-4" };
  const choice = {
    record_key: "actors:published-ogre",
    initial_adjustment: "normal" as const,
  };
  const addition = {
    record_ref: "actors:ogre",
    quantity: 1,
    participant_variant: null,
    creature_scenario: scenario,
  };
  const compare = vi.spyOn(api, "compareEncounterAddition").mockResolvedValue({
    encounter_key: "encounter-1",
    record_key: addition.record_ref,
    revision: 3,
    artifact_generation: "catalog",
    current,
    projected: { ...current, prepared_creature_choice: choice },
  });
  const client = new QueryClient();
  const { result, rerender } = renderHook(
    (encounterKey) =>
      useEncounterAddition({
        encounterKey,
        revision: 3,
        artifactGeneration: "catalog",
        recordName: "Ogre",
        addition,
        disabled: false,
      }),
    {
      initialProps: "encounter-1",
      wrapper: ({ children }) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    },
  );
  expect(result.current.commandFor(addition)).toBeNull();
  await waitFor(() => expect(result.current.ready).toBe(true));
  expect(result.current.commandFor(addition)).toEqual({
    record_ref: "actors:ogre",
    quantity: 1,
    request_id: expect.stringMatching(/\S/),
    expected_revision: 3,
    expected_artifact_generation: "catalog",
    creature_scenario: { ...scenario, expected: choice },
  });
  expect(result.current.commandFor({ ...addition, quantity: 2 })).toBeNull();
  expect(
    result.current.commandFor({
      ...addition,
      creature_scenario: { ...scenario, use_id: "party-5-6" },
    }),
  ).toBeNull();
  rerender("encounter-2");
  await waitFor(() => expect(result.current.preview.isError).toBe(true));
  expect(result.current.commandFor(addition)).toBeNull();
  expect(compare).toHaveBeenCalledTimes(2);
});

it.each(["pending", "warm"])(
  "replaces a %s destination comparison after another tab saves",
  async (phase) => {
    const client = createAtlasQueryClient();
    const addition = { record_ref: "hazards:trap", quantity: 1 };
    let revision = 1;
    const compare = vi
      .spyOn(api, "compareEncounterAddition")
      .mockImplementation(async () => ({
        encounter_key: "owned",
        record_key: addition.record_ref,
        revision,
        artifact_generation: "g",
        current,
        projected: current,
      }));
    const held = deferred<void>();
    if (phase === "pending")
      compare.mockImplementationOnce(async () => {
        await held.promise;
        return {
          encounter_key: "owned",
          record_key: addition.record_ref,
          revision: 1,
          artifact_generation: "g",
          current,
          projected: current,
        };
      });
    const { result } = renderHook(
      () =>
        useEncounterAddition({
          encounterKey: "owned",
          addition,
          recordName: "Trap",
          disabled: false,
        }),
      {
        wrapper: ({ children }) => (
          <QueryClientProvider client={client}>{children}</QueryClientProvider>
        ),
      },
    );
    await waitFor(() => expect(compare).toHaveBeenCalledOnce());
    if (phase === "warm")
      await waitFor(() =>
        expect(result.current.commandFor(addition)?.expected_revision).toBe(1),
      );
    const old = result.current;
    revision = 2;
    await act(async () => {
      const refreshing = refreshOpenEncounter(client, "owned");
      expect(old.commandFor(addition)).toBeNull();
      await refreshing;
    });
    await waitFor(() =>
      expect(result.current.commandFor(addition)?.expected_revision).toBe(2),
    );
    await act(async () => {
      held.resolve();
      await held.promise;
    });
    expect(result.current.commandFor(addition)?.expected_revision).toBe(2);
    expect(compare).toHaveBeenCalledTimes(2);
  },
);

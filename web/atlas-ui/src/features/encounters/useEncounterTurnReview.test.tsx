import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { flushSync } from "react-dom";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { PropsWithChildren } from "react";
import {
  getEncounterTurnReview,
  getEncounterPersistentReview,
  getEncounterConditionLifecycleActions,
} from "../../api/atlasApi";
import { useEncounterTurnReview } from "./useEncounterTurnReview";
import type { useEncounterMutations } from "./useEncounterMutations";
vi.mock("../../api/atlasApi", () => ({
  getEncounterTurnReview: vi.fn(),
  getEncounterPersistentReview: vi.fn(),
  getEncounterConditionLifecycleActions: vi.fn(),
}));
const review: import("../../generated/atlas").EncounterTurnReviewView = {
  encounter_key: "encounter",
  expected_revision: 8,
  current_participant_key: "incoming",
  next_participant_key: "next",
  reminders: [],
  incoming: null,
  outgoing: {
    source_revision: 7,
    event: "end",
    participant_removed: false,
    damage_applied: false,
    recovered_episode_ids: [],
    boundary_key: "outgoing",
    participant_key: "actor",
    participant_name: "Actor",
    round_number: 1,
    persistent_damage_groups: [],
    reminders: [
      {
        kind: "persistent_damage" as const,
        participant_key: "actor",
        participant_name: "Actor",
        condition_id: 1,
        condition_name: "Persistent Damage",
        note: null,
      },
    ],
  },

  next_turn_unavailable_reason: null,
};
function committed(boundary_key = "outgoing") {
  return { receipt: { encounter_key: "encounter", boundary_key }, refreshed: true };
}

function setup(
  onAdvance: (revision: number) => Promise<ReturnType<typeof committed> | undefined>,
  onFinish = vi.fn(),
  onPresent = vi.fn(),
) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const run = vi.fn().mockResolvedValue({
    active: true,
    refreshed: true,
    receipt: { encounter_key: "encounter" },
  });
  const mutations = {
    pending: false,
    run,
    retryRefresh: vi.fn(),
  } as unknown as ReturnType<typeof useEncounterMutations>;
  return {
    run,
    client,
    onFinish,
    onPresent,
    ...renderHook(
      () =>
        useEncounterTurnReview({
          encounterRef: "encounter",
          expectedRevision: 7,
          mutations,
          onAdvance,
          onFinish,
          onPresent,
        }),
      {
        wrapper: ({ children }: PropsWithChildren) => (
          <QueryClientProvider client={client}>{children}</QueryClientProvider>
        ),
      },
    ),
  };
}
beforeEach(() => {
  vi.mocked(getEncounterTurnReview).mockResolvedValue(review);
});
it("advances once before opening context; dismissing never advances again", async () => {
  let complete!: (saved: ReturnType<typeof committed>) => void;
  const advance = vi.fn(
    () =>
      new Promise<ReturnType<typeof committed>>((resolve) => {
        complete = resolve;
      }),
  );
  const { result, onFinish } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  let pending!: Promise<void>;
  act(() => {
    pending = result.current.begin();
    void result.current.begin();
  });
  expect(advance).toHaveBeenCalledExactlyOnceWith(7);
  expect(result.current.open).toBe(false);
  await act(async () => {
    vi.mocked(getEncounterTurnReview).mockResolvedValue({
      ...review,
      outgoing: { ...review.outgoing!, boundary_key: "new" },
    });
    complete(committed("new"));
    await pending;
  });
  expect(result.current.open).toBe(true);
  expect(onFinish).not.toHaveBeenCalled();
  act(() => result.current.close());
  expect(onFinish).toHaveBeenCalledOnce();
  expect(result.current.open).toBe(false);
  expect(advance).toHaveBeenCalledTimes(1);
});
it("keeps a failed advance separate from reminder loading", async () => {
  const { result, onFinish } = setup(vi.fn().mockResolvedValue(undefined));
  await act(async () => {
    await result.current.begin();
  });
  expect(result.current.open).toBe(false);
  expect(onFinish).not.toHaveBeenCalled();
});
it("a reminder read failure after a saved advance does not undo progression", async () => {
  const advance = vi.fn().mockResolvedValue(committed());
  const { result, onFinish } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockRejectedValue(
    new Error("Reminder read failed"),
  );
  await act(async () => {
    await result.current.begin();
  });
  expect(result.current.open).toBe(false);
  expect(onFinish).toHaveBeenCalledOnce();
  expect(result.current.error?.message).toBe("Reminder read failed");
  expect(advance).toHaveBeenCalledTimes(1);
});

it("advances without opening an empty reminder surface", async () => {
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: null,
  });
  const advance = vi.fn().mockResolvedValue(committed());
  const { result, onFinish } = setup(advance);
  await act(async () => {
    await result.current.begin();
  });
  expect(advance).toHaveBeenCalledTimes(1);
  expect(result.current.open).toBe(false);
  expect(onFinish).toHaveBeenCalledOnce();
});

it("closing finishes the interaction without a mutation or reopening on refresh", async () => {
  const advance = vi.fn().mockResolvedValue(committed("new"));
  const { result, run } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: { ...review.outgoing!, boundary_key: "new" },
  });
  await act(async () => {
    await result.current.begin();
  });
  expect(result.current.open).toBe(true);
  act(() => result.current.close());
  await act(async () => {
    await result.current.refresh();
  });
  expect(result.current.open).toBe(false);
  expect(result.current.boundaryKey).toBeUndefined();
  expect(run).not.toHaveBeenCalled();
  expect(advance).toHaveBeenCalledOnce();
});

it("retains reminders through a revision refresh only for the same encounter", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const mutations = { pending: false } as ReturnType<typeof useEncounterMutations>;
  const { result, rerender } = renderHook(
    ({ encounterRef, expectedRevision }) =>
      useEncounterTurnReview({
        encounterRef,
        expectedRevision,
        mutations,
        onAdvance: vi.fn(),
      }),
    {
      initialProps: { encounterRef: "encounter", expectedRevision: 7 },
      wrapper: ({ children }: PropsWithChildren) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    },
  );
  await waitFor(() => expect(result.current.data).toEqual(review));
  vi.mocked(getEncounterTurnReview).mockImplementation(() => new Promise(() => {}));
  rerender({ encounterRef: "encounter", expectedRevision: 8 });
  expect(result.current.data).toEqual(review);
  rerender({ encounterRef: "different", expectedRevision: 8 });
  expect(result.current.data).toBeUndefined();
});

it("advances while the initial availability read is pending and uses a committed read", async () => {
  let finishInitial!: (value: typeof review) => void;
  vi.mocked(getEncounterTurnReview).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finishInitial = resolve;
      }),
  );
  const advance = vi.fn().mockResolvedValue(committed());
  const { result } = setup(advance);
  await waitFor(() => expect(finishInitial).toBeTypeOf("function"));
  await act(() => result.current.begin());
  expect(advance).toHaveBeenCalledOnce();
  expect(result.current.open).toBe(true);
  expect(result.current.boundaryKey).toBe("outgoing");
  await act(async () => finishInitial({ ...review, outgoing: null }));
  expect(result.current.boundaryKey).toBe("outgoing");
});

it("still advances once if the initial reminder snapshot fails without opening old reminders", async () => {
  vi.mocked(getEncounterTurnReview)
    .mockRejectedValueOnce(new Error("Unavailable"))
    .mockResolvedValue({
      ...review,
      outgoing: { ...review.outgoing!, source_revision: 6 },
    });
  const advance = vi.fn().mockResolvedValue(committed("new"));
  const { result } = setup(advance);
  await act(async () => {
    await result.current.begin();
  });
  expect(advance).toHaveBeenCalledOnce();
  expect(result.current.open).toBe(false);
  expect(result.current.boundaryKey).toBeUndefined();
});

it.each([false, true])(
  "keeps an immutable captured snapshot across an observer revision change (failure=%s)",
  async (fails) => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const mutations = { pending: false } as ReturnType<typeof useEncounterMutations>;
    vi.mocked(getEncounterTurnReview).mockResolvedValue({
      ...review,
      outgoing: null,
    });
    let observer!: (value: typeof review) => void;
    let captured!: (value: typeof review) => void;
    let rejectCaptured!: (error: Error) => void;
    const advance = vi.fn(async () => {
      vi.mocked(getEncounterTurnReview)
        .mockImplementationOnce(
          () =>
            new Promise((resolve) => {
              observer = resolve;
            }),
        )
        .mockImplementationOnce(
          () =>
            new Promise((resolve, reject) => {
              captured = resolve;
              rejectCaptured = reject;
            }),
        );
      flushSync(() => rerender({ revision: 8 }));
      return committed();
    });
    const { result, rerender } = renderHook(
      ({ revision }) =>
        useEncounterTurnReview({
          encounterRef: "encounter",
          expectedRevision: revision,
          mutations,
          onAdvance: advance,
        }),
      {
        initialProps: { revision: 7 },
        wrapper: ({ children }: PropsWithChildren) => (
          <QueryClientProvider client={client}>{children}</QueryClientProvider>
        ),
      },
    );
    await waitFor(() => expect(result.current.data?.outgoing).toBeNull());
    let pending!: Promise<void>;
    act(() => {
      pending = result.current.begin();
    });
    await waitFor(() => expect(captured).toBeTypeOf("function"));
    await act(async () => {
      if (fails) rejectCaptured(new Error("Snapshot unavailable"));
      else captured(review);
      await pending;
    });
    expect(advance).toHaveBeenCalledOnce();
    if (fails) {
      expect(result.current.error?.message).toBe("Snapshot unavailable");
      expect(result.current.open).toBe(false);
    } else {
      expect(result.current.open).toBe(true);
      expect(result.current.boundaryKey).toBe("outgoing");
    }
    await act(async () => {
      observer(review);
    });
    await waitFor(() => expect(result.current.data).toEqual(review));
    expect(advance).toHaveBeenCalledOnce();
    if (fails) expect(result.current.error?.message).toBe("Snapshot unavailable");
    else expect(result.current.open).toBe(true);
  },
);

it("clears an expired reminder without inserting a success banner before the refreshed read", async () => {
  const { result, run } = setup(vi.fn().mockResolvedValue(committed()));
  await waitFor(() => expect(result.current.loading).toBe(false));
  let finish!: (value: typeof review) => void;
  vi.mocked(getEncounterTurnReview).mockImplementation(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  let removal!: ReturnType<typeof result.current.execute>;
  act(() => {
    removal = result.current.execute({
      kind: "remove-condition",
      participantKey: "actor",
      conditionId: 1,
      expectedRevision: 8,
    });
  });
  await waitFor(() => expect(finish).toBeTypeOf("function"));
  expect(run).toHaveBeenCalledOnce();
  expect(result.current.receipt).toBe("");
  await act(async () => {
    finish({ ...review, outgoing: { ...review.outgoing!, reminders: [] } });
    await removal;
  });
  expect(result.current.receipt).toBe("");
  await waitFor(() => expect(result.current.data?.outgoing?.reminders).toEqual([]));
});

it("keeps persistent dice results out of the generic modal footer", async () => {
  const { result, run } = setup(vi.fn().mockResolvedValue(committed()));
  await waitFor(() => expect(result.current.loading).toBe(false));
  const first = {
    formula: "3",
    total: 3,
    expression: { kind: "number" as const, value: 3 },
  };
  const second = {
    formula: "8",
    total: 8,
    expression: { kind: "number" as const, value: 8 },
  };
  run.mockResolvedValueOnce({
    active: true,
    refreshed: true,
    receipt: { encounter_key: "encounter", roll: first },
  });
  run.mockResolvedValueOnce({
    active: true,
    refreshed: true,
    receipt: { encounter_key: "encounter", groups: [{ roll: null }, { roll: second }] },
  });
  // Persistent results are rendered by their sections, never duplicated in the modal footer.
  await act(async () => {
    await result.current.execute({
      kind: "persistent-recovery",
      request: {
        resolution: "roll",
        participant_key: "actor",
        expected_encounter_revision: 7,
        boundary_key: "outgoing",
        mode: "end_turn",
        episode_id: "fire",
        dc_override: null,
      },
    });
    await result.current.execute({
      kind: "persistent-damage",
      request: {
        recoveries: [],
        participant_key: "actor",
        expected_encounter_revision: 8,
        boundary_key: "outgoing",
        artifact_generation: null,
        groups: [{ episode_id: "cold", damage: { kind: "roll" } }],
        context: {
          keep_current_initiative: null,
          keep_upright: null,
          natural_rest_healing: null,
          attack_or_spell_damage: null,
          lethality: null,
          critical: null,
          enemy_source: null,
          responsible_participant_key: null,
          base_death_threshold: null,
        },
      },
    });
  });
  expect(result.current.outcomes).toEqual([]);
  await act(async () => {
    await result.current.begin();
  });
  expect(result.current.outcomes).toEqual([]);
});

it("loads the new boundary's dependent models before revealing reminders and never repeats the advance", async () => {
  let resolvePersistent!: () => void;
  vi.mocked(getEncounterPersistentReview).mockImplementation(
    () =>
      new Promise((resolve) => {
        resolvePersistent = () =>
          resolve({
            encounter_revision: 8,
            round_number: 1,
            damage_types: [],
            damage_groups: [],
            episodes: [],
            damage_applied: false,
            damage_result: null,
            recovery_results: [],
          });
      }),
  );
  vi.mocked(getEncounterConditionLifecycleActions).mockResolvedValue({
    encounter_key: "encounter",
    participant_key: "actor",
    encounter_revision: 8,
    actions: [],
  });
  const advance = vi.fn().mockResolvedValue(committed("new"));
  const { result } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: {
      ...review.outgoing!,
      boundary_key: "new",
      persistent_damage_groups: [
        {
          episode_id: "fire",
          damage_type: "fire",
          selected_source_id: 1,
          sources: [],
        },
      ],
      reminders: [
        {
          kind: "condition_recovery",
          participant_key: "actor",
          participant_name: "Actor",
          condition_ids: [2],
          condition_name: "Frightened",
          condition_value: 2,
        },
      ],
    },
  });
  let pending!: Promise<void>;
  act(() => {
    pending = result.current.begin();
  });
  await waitFor(() =>
    expect(getEncounterPersistentReview).toHaveBeenCalledWith(
      "encounter",
      "actor",
      "new",
      expect.any(AbortSignal),
      { expected_revision: 8, expected_artifact_generation: undefined },
    ),
  );
  expect(getEncounterConditionLifecycleActions).toHaveBeenCalledWith(
    "encounter",
    "actor",
    "new",
    expect.any(AbortSignal),
    { expected_revision: 8, expected_artifact_generation: undefined },
  );
  expect(result.current.preparing).toBe(true);
  expect(result.current.open).toBe(false);
  act(() => {
    void result.current.begin();
  });
  await act(async () => {
    resolvePersistent();
    await pending;
  });
  expect(result.current.open).toBe(true);
  expect(result.current.preparing).toBe(false);
  expect(advance).toHaveBeenCalledOnce();
});

it("opens a retryable dependent-read failure without turning it into a turn-advance failure", async () => {
  vi.mocked(getEncounterPersistentReview).mockRejectedValue(
    new Error("Read unavailable"),
  );
  const advance = vi.fn().mockResolvedValue(committed("failed-read"));
  const { result, client } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: {
      ...review.outgoing!,
      boundary_key: "failed-read",
      persistent_damage_groups: [
        {
          episode_id: "fire",
          damage_type: "fire",
          selected_source_id: 1,
          sources: [],
        },
      ],
    },
  });
  await act(async () => {
    await result.current.begin();
  });
  expect(result.current.open).toBe(true);
  expect(result.current.preparing).toBe(false);
  expect(
    client.getQueryState([
      "persistent-review",
      "encounter",
      "actor",
      "8",
      "failed-read",
      null,
    ])?.error?.message,
  ).toBe("Read unavailable");
  expect(advance).toHaveBeenCalledOnce();
});

it("retry presents the unseen saved boundary without advancing again", async () => {
  const advance = vi.fn().mockResolvedValue(committed("new"));
  const { result } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockRejectedValue(new Error("read failed"));
  await act(async () => {
    await result.current.begin();
  });
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: { ...review.outgoing!, boundary_key: "new" },
  });
  await act(async () => {
    await result.current.refresh();
  });
  expect(result.current.open).toBe(true);
  expect(result.current.boundaryKey).toBe("new");
  expect(advance).toHaveBeenCalledOnce();
});

it("retry does not present a boundary that superseded the unseen turn", async () => {
  const advance = vi.fn().mockResolvedValue(committed());
  const { result } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockRejectedValue(new Error("read failed"));
  await act(async () => {
    await result.current.begin();
  });
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: {
      ...review.outgoing!,
      source_revision: review.outgoing!.source_revision,
      boundary_key: "later",
      round_number: 2,
    },
  });
  await act(async () => {
    await result.current.refresh();
  });
  expect(result.current.open).toBe(false);
  expect(result.current.boundaryKey).toBeUndefined();
  expect(advance).toHaveBeenCalledOnce();
});

it("opens a tracker completion on the first start boundary without an outgoing actor", async () => {
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    current_participant_key: null,
    next_participant_key: "incoming",
    outgoing: null,
  });
  const advance = vi.fn().mockImplementation(async () => {
    vi.mocked(getEncounterTurnReview).mockResolvedValue({
      ...review,
      outgoing: null,
      incoming: {
        ...review.outgoing!,
        event: "start",
        participant_key: "incoming",
        participant_name: "Incoming",
        persistent_damage_groups: [],
        reminders: [
          {
            kind: "tracker_elapsed",
            participant_key: "incoming",
            participant_name: "Incoming",
            tracker_key: "timer",
            tracker_name: "Countdown",
          },
        ],
      },
    });
    return committed();
  });
  const { result, onFinish, onPresent } = setup(advance, vi.fn());
  await waitFor(() => expect(result.current.loading).toBe(false));
  await act(() => result.current.begin());
  expect(result.current.open).toBe(true);
  expect(result.current.event).toBe("start");
  expect(result.current.boundaryKey).toBe("outgoing");
  expect(onPresent).toHaveBeenCalledExactlyOnceWith("incoming", "start");
  act(() => result.current.close());
  expect(onFinish).toHaveBeenCalledOnce();
  expect(advance).toHaveBeenCalledOnce();
});

it("presents end then start with each boundary actor and no extra turn advance", async () => {
  const before = { ...review, outgoing: null, next_participant_key: "incoming" };
  vi.mocked(getEncounterTurnReview).mockResolvedValue(before);
  const advance = vi.fn().mockImplementation(async () => {
    vi.mocked(getEncounterTurnReview).mockResolvedValue({
      ...review,
      outgoing: { ...review.outgoing!, boundary_key: "transition" },
      incoming: {
        ...review.outgoing!,
        event: "start",
        boundary_key: "transition",
        participant_key: "incoming",
        participant_name: "Incoming",
        round_number: 2,
        persistent_damage_groups: [],
        reminders: [
          {
            kind: "tracker_elapsed",
            participant_key: "incoming",
            participant_name: "Incoming",
            tracker_key: "timer",
            tracker_name: "Countdown",
          },
        ],
      },
    });
    return committed("transition");
  });
  const { result, onFinish, onPresent } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  await act(() => result.current.begin());
  expect(result.current.event).toBe("end");
  expect(result.current.hasNext).toBe(true);
  expect(onPresent).toHaveBeenLastCalledWith("actor", "end");
  act(() => result.current.close());
  expect(result.current.open).toBe(true);
  expect(result.current.event).toBe("start");
  expect(result.current.hasNext).toBe(false);
  expect(onPresent).toHaveBeenLastCalledWith("incoming", "start");
  expect(onFinish).not.toHaveBeenCalled();
  act(() => result.current.close());
  expect(result.current.open).toBe(false);
  expect(onFinish).toHaveBeenCalledOnce();
  expect(advance).toHaveBeenCalledOnce();
});

it("does not present a later incoming lap after an unseen advance read failed", async () => {
  const advance = vi.fn().mockResolvedValue(committed());
  const { result, onPresent } = setup(advance);
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockRejectedValue(new Error("read failed"));
  await act(() => result.current.begin());
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    outgoing: null,
    incoming: {
      ...review.outgoing!,
      event: "start",
      source_revision: 12,
      boundary_key: "later-lap",
      participant_key: "incoming",
      participant_name: "Incoming",
      round_number: 3,
      persistent_damage_groups: [],
    },
  });
  await act(() => result.current.refresh());
  expect(result.current.open).toBe(false);
  expect(onPresent).not.toHaveBeenCalled();
  expect(advance).toHaveBeenCalledOnce();
});

it("uses the receipt even when the observer still shows an older next actor", async () => {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const mutations = { pending: false } as ReturnType<typeof useEncounterMutations>;
  const onPresent = vi.fn();
  let finishObserver!: (value: typeof review) => void;
  const advance = vi.fn().mockImplementation(async () => {
    vi.mocked(getEncounterTurnReview).mockResolvedValue({
      ...review,
      expected_revision: 9,
      outgoing: null,
      incoming: {
        ...review.outgoing!,
        event: "start",
        source_revision: 8,
        boundary_key: "fresh-transition",
        participant_key: "dragon",
        participant_name: "Green Dragon",
        persistent_damage_groups: [],
      },
    });
    return committed("fresh-transition");
  });
  vi.mocked(getEncounterTurnReview).mockResolvedValue({
    ...review,
    expected_revision: 7,
    next_participant_key: "old-next",
    outgoing: null,
  });
  const { result, rerender } = renderHook(
    ({ revision }) =>
      useEncounterTurnReview({
        encounterRef: "encounter",
        expectedRevision: revision,
        mutations,
        onAdvance: advance,
        onPresent,
      }),
    {
      initialProps: { revision: 7 },
      wrapper: ({ children }: PropsWithChildren) => (
        <QueryClientProvider client={client}>{children}</QueryClientProvider>
      ),
    },
  );
  await waitFor(() => expect(result.current.loading).toBe(false));
  vi.mocked(getEncounterTurnReview).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finishObserver = resolve;
      }),
  );
  rerender({ revision: 8 });
  await waitFor(() => expect(finishObserver).toBeTypeOf("function"));
  expect(result.current.data?.next_participant_key).toBe("old-next");
  await act(() => result.current.begin());
  expect(advance).toHaveBeenCalledExactlyOnceWith(8);
  expect(onPresent).toHaveBeenCalledExactlyOnceWith("dragon", "start");
  expect(result.current.open).toBe(true);
  await act(async () => finishObserver({ ...review, outgoing: null, incoming: null }));
  expect(result.current.boundaryKey).toBe("fresh-transition");
});

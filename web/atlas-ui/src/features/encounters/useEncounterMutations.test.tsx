import { deferred } from "../../test/deferred";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { AtlasApiError } from "../../api/atlasApi";
import type { UpdateEncounterParticipantEdit } from "../../generated/atlas";
import { useEncounterMutations } from "./useEncounterMutations";

const api = vi.hoisted(() => ({
  applyEncounterSpellAction: vi.fn(),
  applyEncounterHpAction: vi.fn(),
  addEncounterParty: vi.fn(),
  addEncounterParticipantCondition: vi.fn(),
  previewEncounterConditionAdd: vi.fn(),
  getEncounter: vi.fn(),
  updateEncounterParticipant: vi.fn(),
  updateEncounter: vi.fn(),
  deleteEncounter: vi.fn(),
  resolveEncounterHpLifecycle: vi.fn(),
}));
const feedback = vi.hoisted(() => ({ info: vi.fn(), error: vi.fn() }));
vi.mock("antd", () => ({ App: { useApp: () => ({ message: feedback }) } }));
vi.mock("../../api/atlasApi", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../api/atlasApi")>()),
  ...api,
}));
const request: UpdateEncounterParticipantEdit = {
  expected_revision: 3,
  display_name: "PC",
};
function mount() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  return {
    client,
    ...renderHook(() => useEncounterMutations("old-slug", "encounter-key"), {
      wrapper,
    }),
  };
}
beforeEach(() => {
  vi.resetAllMocks();
  api.updateEncounterParticipant.mockResolvedValue({ encounter_key: "encounter-key" });
  api.getEncounter.mockResolvedValue({
    encounter: { encounter_key: "encounter-key", slug: "renamed-slug" },
  });
});
it("guards same-tick duplicates and remains pending until canonical receipt refresh completes", async () => {
  const write = deferred<{ encounter_key: string }>();
  const read = deferred<unknown>();
  api.updateEncounterParticipant.mockReturnValue(write.promise);
  api.getEncounter.mockReturnValue(read.promise);
  const { result, client } = mount();
  let saving!: ReturnType<typeof result.current.run>;
  await act(async () => {
    saving = result.current.run({ kind: "participant", participantKey: "pc", request });
    await expect(
      result.current.run({ kind: "participant", participantKey: "pc", request }),
    ).rejects.toThrow("Wait");
  });
  expect(api.updateEncounterParticipant).toHaveBeenCalledExactlyOnceWith(
    "encounter-key",
    "pc",
    request,
  );
  await waitFor(() => expect(result.current.pending).toBe(true));
  await act(async () => write.resolve({ encounter_key: "encounter-key" }));
  await waitFor(() =>
    expect(api.getEncounter).toHaveBeenCalledExactlyOnceWith(
      "encounter-key",
      expect.any(AbortSignal),
    ),
  );
  await waitFor(() => expect(result.current.pending).toBe(true));
  const view = { encounter: { encounter_key: "encounter-key", slug: "renamed-slug" } };
  await act(async () => {
    read.resolve(view);
    await saving;
  });
  await waitFor(() => expect(result.current.pending).toBe(false));
  expect(client.getQueryData(["encounter", "old-slug"])).toBeUndefined();
  expect(client.getQueryData(["encounter", "encounter-key"])).toEqual(view);
});
it("reports committed refresh failure and retries only its read", async () => {
  api.getEncounter.mockRejectedValueOnce(new Error("Artifact unavailable"));
  const { result } = mount();
  await act(async () => {
    await expect(
      result.current.run({ kind: "participant", participantKey: "pc", request }),
    ).resolves.toMatchObject({ refreshed: false });
  });
  expect(result.current.error).toBeNull();
  expect(result.current.refreshMessage).toMatch(/^Saved/);
  expect(result.current.refreshError?.message).toBe("Artifact unavailable");
  await expect(
    result.current.run({ kind: "participant", participantKey: "pc", request }),
  ).rejects.toThrow("Wait");
  await act(async () => {
    await result.current.retryRefresh();
  });
  expect(result.current.refreshError).toBeNull();
  expect(api.updateEncounterParticipant).toHaveBeenCalledOnce();
  expect(api.getEncounter).toHaveBeenCalledTimes(2);
});
it.each([false, true])(
  "refreshes a typed participant conflict once without resubmitting (read failure %s)",
  async (readFailure) => {
    const conflict = new AtlasApiError(409, "Stale participant", {
      code: "encounter_participant_conflict",
      message: "Stale participant",
      retryable: false,
    });
    api.updateEncounterParticipant.mockRejectedValue(conflict);
    if (readFailure) api.getEncounter.mockRejectedValue(new Error("Read unavailable"));
    const { result } = mount();
    await act(async () => {
      await expect(
        result.current.run({ kind: "participant", participantKey: "pc", request }),
      ).rejects.toBe(conflict);
    });
    expect(result.current.errorMessage).toMatch(/Encounter changed/);
    expect(api.getEncounter).toHaveBeenCalledExactlyOnceWith(
      "encounter-key",
      expect.any(AbortSignal),
    );
    expect(api.updateEncounterParticipant).toHaveBeenCalledOnce();
    if (!readFailure) expect(result.current.refreshError).toBeNull();
    if (readFailure) {
      expect(result.current.refreshMessage).toMatch(/^Participant changed/);
      expect(result.current.refreshMessage).not.toMatch(/Saved/);
      expect(result.current.refreshError?.message).toBe("Read unavailable");
    }
  },
);
it("does not treat an unrelated metadata 409 as a participant conflict", async () => {
  const error = new AtlasApiError(409, "Slug already exists", {
    code: "encounter_already_exists",
    message: "Slug already exists",
  });
  api.updateEncounter.mockRejectedValue(error);
  const { result } = mount();
  await act(async () => {
    await expect(
      result.current.run({
        kind: "metadata",
        request: {
          slug: { expected: "old-slug", value: "new-slug" },
        },
      }),
    ).rejects.toBe(error);
  });
  await waitFor(() =>
    expect(result.current.errorMessage).toBe(
      "An encounter with this name already exists. Choose another name.",
    ),
  );
  expect(api.getEncounter).not.toHaveBeenCalled();
});

it.each([false, true])(
  "refreshes a spell conflict without replay or toast (already restored %s)",
  async (alreadyRestored) => {
    const selection = {
      record_key: "actors:caster",
      embedded_path: [],
      field: null,
      passage: null,
      source_fingerprint: null,
    };
    const conflict = new AtlasApiError(409, "Long technical conflict", {
      code: "encounter_participant_conflict",
      message: "Long technical conflict",
      retryable: false,
    });
    api.applyEncounterSpellAction.mockRejectedValue(conflict);
    api.getEncounter.mockResolvedValue({
      encounter: { encounter_key: "encounter-key" },
      participants: [
        {
          participant_key: "pc",
          spellcasting: {
            spells: [{ navigation: selection, expended: !alreadyRestored }],
          },
        },
      ],
    });
    const { result, client } = mount();
    await act(async () => {
      await expect(
        result.current.run({
          kind: "spell",
          participantKey: "pc",
          request: {
            expected_revision: 3,
            action: { kind: "set_expended", selection, expended: false },
          },
        }),
      ).rejects.toBe(conflict);
    });
    expect(api.applyEncounterSpellAction).toHaveBeenCalledOnce();
    expect(api.getEncounter).toHaveBeenCalledOnce();
    expect(feedback.error).not.toHaveBeenCalled();
    expect(feedback.info).not.toHaveBeenCalled();
    expect(result.current.refreshError).toBeNull();
    expect(client.getQueryData(["encounter", "encounter-key"])).toMatchObject({
      participants: [
        {
          participant_key: "pc",
          spellcasting: {
            spells: [{ navigation: selection, expended: !alreadyRestored }],
          },
        },
      ],
    });
    expect(result.current.errorMessage).toContain("Encounter changed.");
  },
);

it("shows concise feedback for failed cast without exposing server details", async () => {
  api.applyEncounterSpellAction.mockRejectedValue(
    new Error("Internal database details"),
  );
  const { result } = mount();
  await act(async () => {
    await expect(
      result.current.run({
        kind: "spell",
        participantKey: "pc",
        request: {
          expected_revision: 3,
          action: {
            kind: "cast",
            selection: {
              record_key: "actors:caster",
              embedded_path: [],
              field: null,
              passage: null,
              source_fingerprint: null,
            },
          },
        },
      }),
    ).rejects.toThrow("Internal database details");
  });
  expect(feedback.error).not.toHaveBeenCalled();
  await waitFor(() =>
    expect(result.current.errorMessage).toBe(
      "Couldn’t confirm this change. Check the current values before trying again.",
    ),
  );
  expect(api.applyEncounterSpellAction).toHaveBeenCalledExactlyOnceWith(
    "encounter-key",
    "pc",
    {
      expected_revision: 3,
      action: {
        kind: "cast",
        selection: expect.objectContaining({ record_key: "actors:caster" }),
      },
    },
  );
  expect(api.getEncounter).not.toHaveBeenCalled();
});

it("retains a guarded HP resolution identity after an uncertain response and replaces it for an edited decision", async () => {
  api.resolveEncounterHpLifecycle.mockRejectedValue(new Error("Connection lost"));
  const { result } = mount();
  const request = {
    expected_encounter_revision: 4,
    consequence_key: "hp-event",
    resolution: "apply" as const,
    context: {
      lethality: "lethal" as const,
      critical: false,
      enemy_source: null,
      responsible_participant_key: null,
      base_death_threshold: null,
      keep_current_initiative: false,
      attack_or_spell_damage: null,
      natural_rest_healing: false,
      keep_upright: false,
    },
  };
  for (let index = 0; index < 2; index++)
    await act(async () => {
      await expect(
        result.current.run({ kind: "resolve-hp-lifecycle", request }),
      ).rejects.toThrow("Connection lost");
    });
  expect(api.resolveEncounterHpLifecycle).toHaveBeenCalledTimes(2);
  expect(api.resolveEncounterHpLifecycle.mock.calls[0]).toEqual([
    "encounter-key",
    { ...request, request_id: expect.stringMatching(/\S/) },
  ]);
  expect(api.resolveEncounterHpLifecycle.mock.calls[0][1].request_id).toEqual(
    api.resolveEncounterHpLifecycle.mock.calls[1][1].request_id,
  );
  await act(async () => {
    await expect(
      result.current.run({
        kind: "resolve-hp-lifecycle",
        request: { ...request, context: { ...request.context, critical: true } },
      }),
    ).rejects.toThrow("Connection lost");
  });
  expect(api.resolveEncounterHpLifecycle.mock.calls[1]).toEqual(
    api.resolveEncounterHpLifecycle.mock.calls[0],
  );
  expect(api.resolveEncounterHpLifecycle).toHaveBeenNthCalledWith(3, "encounter-key", {
    ...request,
    context: { ...request.context, critical: true },
    request_id: expect.stringMatching(/\S/),
  });
  expect(api.resolveEncounterHpLifecycle.mock.calls[2][1].request_id).not.toEqual(
    api.resolveEncounterHpLifecycle.mock.calls[1][1].request_id,
  );
});

it("keeps an uncertain raw HP intent id and gives a later deliberate click a fresh id", async () => {
  api.applyEncounterHpAction
    .mockRejectedValueOnce(new Error("Connection lost"))
    .mockResolvedValue({ encounter_key: "encounter-key" });
  const { result } = mount();
  const request = {
    expected_revision: 3,
    action: { kind: "damage" as const, amount: "2d6" },
  };
  await act(async () => {
    await expect(
      result.current.run({ kind: "hp", participantKey: "actor", request }),
    ).rejects.toThrow("Connection lost");
  });
  await act(async () => {
    await result.current.run({ kind: "hp", participantKey: "actor", request });
  });
  await act(async () => {
    await result.current.run({
      kind: "hp",
      participantKey: "actor",
      request: { ...request, expected_revision: 4 },
    });
  });
  const calls = api.applyEncounterHpAction.mock.calls;
  expect(calls.map(([, , sent]) => sent.expected_revision)).toEqual([3, 3, 4]);
  for (const [encounter, participant, sent] of calls) {
    expect(encounter).toBe("encounter-key");
    expect(participant).toBe("actor");
    expect(sent.request_id).toEqual(expect.stringMatching(/\S+/));
    expect(sent).toMatchObject({
      action: { kind: "damage", amount: "2d6" },
    });
  }
  expect(calls[0][2].request_id).toBe(calls[1][2].request_id);
  expect(calls[2][2].request_id).not.toBe(calls[1][2].request_id);
});

it("keeps the original condition save ID when another draft is previewed", async () => {
  api.addEncounterParticipantCondition
    .mockRejectedValueOnce(new Error("Connection lost"))
    .mockResolvedValueOnce({ encounter_key: "encounter-key" });
  api.previewEncounterConditionAdd.mockResolvedValue({ consequences: [] });
  const { result } = mount();
  const request = { expected_encounter_revision: 4, name: "Drained", value: 2 };
  const command = { kind: "add-condition" as const, participantKey: "actor", request };

  await act(async () => {
    await expect(result.current.run(command)).rejects.toThrow("Connection lost");
    await result.current.previewCondition("actor", {
      ...request,
      participant_key: "actor",
      value: 3,
    });
    await result.current.run(command);
  });

  const [first, retry] = api.addEncounterParticipantCondition.mock.calls;
  expect(first).toEqual([
    "encounter-key",
    "actor",
    { ...request, request_id: expect.stringMatching(/\S/) },
  ]);
  expect(retry).toEqual(first);
  expect(api.previewEncounterConditionAdd).toHaveBeenCalledExactlyOnceWith(
    "encounter-key",
    "actor",
    { ...request, value: 3, request_id: expect.stringMatching(/\S/) },
  );
  expect(api.previewEncounterConditionAdd.mock.calls[0][2].request_id).not.toBe(
    first[2].request_id,
  );
});

it("never resubmits a committed party addition when its refresh fails", async () => {
  api.addEncounterParty.mockResolvedValue({ encounter_key: "encounter-key" });
  api.getEncounter.mockRejectedValueOnce(new Error("Refresh unavailable"));
  const { result } = mount();
  const command = {
    kind: "add-party" as const,
    request: {
      party_key: "party",
      expected_revision: 2,
      request_id: "add-party",
      expected_encounter_revision: 1,
      characters: [],
    },
  };
  await act(async () => {
    const saved = await result.current.run(command);
    expect(saved.refreshed).toBe(false);
  });
  await expect(result.current.run(command)).rejects.toThrow(
    "Wait for the encounter to refresh",
  );
  await act(async () => {
    await result.current.retryRefresh();
  });
  expect(api.addEncounterParty).toHaveBeenCalledExactlyOnceWith(
    "encounter-key",
    command.request,
  );
  expect(api.getEncounter).toHaveBeenCalledTimes(2);
});

it("starts canonical refresh ahead of ancillary reads and never fetches HP for the previous revision", async () => {
  const { result, client } = mount();
  const { QueryObserver } = await import("@tanstack/react-query");
  const held = deferred<unknown>();
  const sibling = deferred<unknown>();
  const pending = deferred<unknown>();
  const before = {
    revision: 1,
    artifact_generation: "A",
    encounter: { encounter_key: "encounter-key" },
  };
  client.setQueryData(["encounter", "encounter-key"], before);
  api.getEncounter.mockReturnValueOnce(held.promise);
  const hp = vi.fn(() => pending.promise);
  const directory = vi.fn(() => sibling.promise);
  const settings = vi.fn(() => sibling.promise);
  const watch = (queryKey: string[], queryFn: () => Promise<unknown>) => {
    client.setQueryData(queryKey, before);
    return new QueryObserver(client, {
      queryKey,
      queryFn,
      staleTime: Infinity,
    }).subscribe(() => {});
  };
  const watchers = [
    watch(["hp-lifecycle", "encounter-key", "1", "A"], hp),
    watch(["encounters"], directory),
    watch(["encounter-settings", "encounter-key"], settings),
  ];
  let saving!: ReturnType<typeof result.current.run>;
  await act(async () => {
    saving = result.current.run({ kind: "participant", participantKey: "pc", request });
  });
  await waitFor(() => expect(api.getEncounter).toHaveBeenCalledOnce());
  expect(directory).toHaveBeenCalledOnce();
  expect(settings).toHaveBeenCalledOnce();
  expect(hp).not.toHaveBeenCalled();
  expect(api.getEncounter).toHaveBeenCalledBefore(settings);
  expect(api.getEncounter).toHaveBeenCalledBefore(directory);
  await act(async () => {
    held.resolve({ ...before, revision: 2 });
    await expect(saving).resolves.toMatchObject({
      refreshed: true,
      view: { revision: 2 },
    });
  });
  expect(hp).not.toHaveBeenCalled();
  expect(
    client.getQueryState(["hp-lifecycle", "encounter-key", "1", "A"])?.isInvalidated,
  ).toBe(true);
  await act(async () => {
    sibling.reject(new Error("Directory failed"));
    pending.resolve([]);
  });
  expect(result.current.refreshError).toBeNull();
  for (const stop of watchers) stop();
});

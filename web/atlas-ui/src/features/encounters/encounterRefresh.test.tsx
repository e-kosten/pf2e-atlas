import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { deferred } from "../../test/deferred";
import { EncounterLifeStatus } from "./EncounterLifeStatus";
import { encounterParticipant } from "./encounterTestFixtures";
import { useEncounterMutations } from "./useEncounterMutations";
import { useCanonicalEncounter } from "./useEncounterQuery";
import { useEncounterTurnReview } from "./useEncounterTurnReview";
import { usePersistentReview } from "./usePersistentReview";

const api = vi.hoisted(() => ({
  getEncounter: vi.fn(),
  getEncounterHpLifecycle: vi.fn(),
  getEncounterPersistentReview: vi.fn(),
  getEncounterTurnReview: vi.fn(),
  updateEncounterParticipant: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));

const actor = encounterParticipant({ participant_key: "pc" });
const key = "encounter";
function Runner() {
  const { revision, artifact_generation: generation } =
    useCanonicalEncounter(key).data!;
  const mutations = useEncounterMutations("ambush", key);
  usePersistentReview(key, "pc", revision, "boundary", generation);
  useEncounterTurnReview({
    encounterRef: key,
    expectedRevision: revision,
    generation,
    mutations,
    onAdvance: async () => undefined,
  });
  return (
    <>
      <button
        onClick={() =>
          void mutations.run({
            kind: "participant",
            participantKey: "pc",
            request: { expected_revision: 1, display_name: "PC" },
          })
        }
      >
        Save
      </button>
      <output>
        {revision}/{generation}
      </output>
      <EncounterLifeStatus
        encounterRef={key}
        revision={revision}
        generation={generation}
        participant={actor}
        participants={[actor]}
        disabled={false}
        onSave={vi.fn()}
        onResolve={vi.fn()}
        onDefeated={vi.fn()}
      />
    </>
  );
}

it.each([
  [1, "A"],
  [1, "B"],
  [2, "A"],
] as const)(
  "refreshes only currently applicable reviews once after receipt at %s/%s",
  async (revision, generation) => {
    vi.resetAllMocks();
    const client = new QueryClient({
      defaultOptions: { queries: { staleTime: Infinity, retry: false } },
    });
    const held = deferred<unknown>();
    const before = {
      encounter: { encounter_key: key },
      revision: 1,
      artifact_generation: "A",
    };
    client.setQueryData(["encounter", key], before);
    api.getEncounter.mockReturnValue(held.promise);
    api.updateEncounterParticipant.mockResolvedValue({ encounter_key: key });
    api.getEncounterPersistentReview.mockResolvedValue({});
    api.getEncounterHpLifecycle.mockResolvedValue([]);
    api.getEncounterTurnReview.mockResolvedValue({ encounter_key: key });
    const { unmount } = render(
      <QueryClientProvider client={client}>
        <Runner />
      </QueryClientProvider>,
    );
    await waitFor(() => expect(client.isFetching()).toBe(0));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.getEncounter).toHaveBeenCalledOnce());
    for (const read of [
      api.getEncounterHpLifecycle,
      api.getEncounterTurnReview,
      api.getEncounterPersistentReview,
    ])
      expect(read).toHaveBeenCalledOnce();
    await act(async () =>
      held.resolve({ ...before, revision, artifact_generation: generation }),
    );
    await screen.findByText(`${revision}/${generation}`);
    await waitFor(() => expect(client.isFetching()).toBe(0));
    const guards = [
      { expected_revision: 1, expected_artifact_generation: "A" },
      { expected_revision: revision, expected_artifact_generation: generation },
    ];
    const signal = expect.any(AbortSignal);
    expect(api.getEncounterHpLifecycle.mock.calls).toEqual(
      guards.map((guard) => [key, signal, guard]),
    );
    expect(api.getEncounterPersistentReview.mock.calls).toEqual(
      guards.map((guard) => [key, "pc", "boundary", signal, guard]),
    );
    expect(api.getEncounterTurnReview.mock.calls).toEqual([
      [key, signal, 1],
      [key, signal, revision],
    ]);
    unmount();
    client.clear();
  },
);

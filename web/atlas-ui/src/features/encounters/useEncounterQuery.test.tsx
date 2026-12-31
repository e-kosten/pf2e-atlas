import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { PropsWithChildren } from "react";
import {
  refreshPublishedReference,
  retireReferenceQueries,
} from "../../shared/queries/referenceQueries";
import {
  forgetEncounter,
  refreshOpenEncounter,
  refreshEncounterForAddition,
  encounterSettingsQuery,
} from "./encounterQueries";
import { deferred } from "../../test/deferred";
import { useEncounterQuery, useCanonicalEncounter } from "./useEncounterQuery";
import type { EncounterDetailView } from "../../generated/atlas";

const api = vi.hoisted(() => ({
  getEncounter: vi.fn(),
  getEncounterSettings: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));

function view(hp: number, revision: number, key = "owned", generation = "A") {
  return {
    encounter: { encounter_key: key, slug: "ambush" },
    participants: [{ current_hp: hp }],
    artifact_generation: generation,
    revision,
  } as EncounterDetailView;
}
const mount = (client: QueryClient) =>
  function Wrapper({ children }: PropsWithChildren) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  };
const createClient = () =>
  new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 20000 } } });
beforeEach(() => vi.resetAllMocks());

it("does not let late route resolution undo a confirmed save in either tab", async () => {
  const client = createClient();
  const wrapper = mount(client);
  const old = deferred<EncounterDetailView>();
  client.setQueryData(["encounter", "owned"], view(20, 1));
  api.getEncounter.mockReturnValueOnce(old.promise);
  const first = renderHook(() => useCanonicalEncounter("owned"), { wrapper });
  const second = renderHook(() => useEncounterQuery("ambush"), { wrapper });
  await act(async () => {
    client.setQueryData(["encounter", "owned"], view(15, 2));
  });
  await waitFor(() => expect(first.result.current.data).toEqual(view(15, 2)));
  await act(async () => old.resolve(view(20, 1)));
  await waitFor(() => expect(second.result.current.data).toEqual(view(15, 2)));
  expect(first.result.current.data).toEqual(view(15, 2));
  expect(client.getQueryData(["encounter", "owned"])).toEqual(view(15, 2));
  expect(api.getEncounter).toHaveBeenCalledOnce();
});

it("reads the canonical key when a remounted route reveals a newer saved revision", async () => {
  const client = createClient();
  client.setQueryData(["encounter", "owned"], view(20, 1));
  api.getEncounter.mockResolvedValue(view(15, 2));
  const tab = renderHook(() => useEncounterQuery("ambush"), { wrapper: mount(client) });
  await waitFor(() => expect(tab.result.current.data).toEqual(view(15, 2)));
  expect(api.getEncounter.mock.calls.map((call) => call[0])).toEqual([
    "ambush",
    "owned",
  ]);
});

it("leaves a deleted tab bound to its key while a fresh visit can resolve a reused slug", async () => {
  const client = createClient();
  const wrapper = mount(client);
  api.getEncounter
    .mockResolvedValueOnce(view(20, 1))
    .mockResolvedValue(view(30, 1, "other"));
  const old = renderHook(() => useEncounterQuery("ambush"), { wrapper });
  await waitFor(() => expect(old.result.current.data).toEqual(view(20, 1)));
  await act(async () => {
    await forgetEncounter(client, "owned");
  });
  await waitFor(() =>
    expect(old.result.current.error?.message).toContain("no longer available"),
  );
  expect(old.result.current.data).toBeUndefined();
  const fresh = renderHook(() => useEncounterQuery("ambush"), { wrapper });
  await waitFor(() => expect(fresh.result.current.data).toEqual(view(30, 1, "other")));
  expect(client.getQueryData(["encounter", "owned"])).toBeUndefined();
  expect(old.result.current.data).toBeUndefined();
  expect(api.getEncounter.mock.calls.map((call) => call[0])).toEqual([
    "ambush",
    "owned",
    "ambush",
  ]);
});

it("discards a completed alias lookup before adoption after rename", async () => {
  const client = createClient();
  api.getEncounter
    .mockResolvedValueOnce(view(20, 1))
    .mockResolvedValue(view(30, 1, "other"));
  const unsubscribe = client.getQueryCache().subscribe((event) => {
    if (
      event.type === "updated" &&
      event.action.type === "success" &&
      event.query.queryKey[0] === "encounter-route"
    ) {
      unsubscribe();
      void refreshOpenEncounter(client, "owned");
    }
  });
  const tab = renderHook(() => useEncounterQuery("ambush"), { wrapper: mount(client) });
  await waitFor(() => expect(tab.result.current.data).toEqual(view(30, 1, "other")));
  expect(client.getQueryData(["encounter", "owned"])).toBeUndefined();
});

it.each(["full", "retired"])(
  "restarts pending aliases and refreshes bound readers on %s reference replacement",
  async (mode) => {
    const client = createClient();
    const isolated = createClient();
    const wrapper = mount(client);
    const held = deferred<EncounterDetailView>();
    const changed = view(20, 1, "owned", "B");
    api.getEncounter
      .mockResolvedValueOnce(view(20, 1))
      .mockReturnValueOnce(held.promise)
      .mockResolvedValue(changed);
    const tab = renderHook(() => useEncounterQuery("ambush"), { wrapper });
    await waitFor(() => expect(tab.result.current.data).toEqual(view(20, 1)));
    const pending = renderHook(() => useEncounterQuery("old"), { wrapper });
    const signal = api.getEncounter.mock.calls[1][1];
    isolated.setQueryData(["encounter", "owned"], view(20, 1));
    await act(async () => {
      await refreshPublishedReference(client, true);
    });
    expect(signal.aborted).toBe(false);
    await act(async () => {
      if (mode === "full") await refreshPublishedReference(client, false);
      else await retireReferenceQueries(client, "A");
    });
    expect(signal.aborted).toBe(true);
    await waitFor(() => expect(pending.result.current.data).toEqual(changed));
    await act(async () => held.resolve(view(20, 1)));
    expect(tab.result.current.data).toEqual(changed);
    expect(client.getQueryData(["encounter", "owned"])).toEqual(changed);
    expect(isolated.getQueryData(["encounter", "owned"])).toEqual(view(20, 1));
  },
);

it("cancels an inactive settings request before an addition and keeps the full roster", async () => {
  const client = createClient();
  const held = deferred<EncounterDetailView>();
  api.getEncounterSettings.mockReturnValueOnce(held.promise);
  const previous = client
    .fetchQuery(encounterSettingsQuery("owned"))
    .catch(() => undefined);
  const signal = api.getEncounterSettings.mock.calls[0][1];
  client.setQueryData(["encounter", "owned"], view(20, 1));
  const tab = renderHook(() => useCanonicalEncounter("owned"), {
    wrapper: mount(client),
  });
  api.getEncounter.mockResolvedValue(view(15, 2));
  await act(async () => {
    await expect(refreshEncounterForAddition(client, "owned")).resolves.toEqual(
      view(15, 2),
    );
    held.resolve(view(20, 1));
    await previous;
  });
  expect(signal.aborted).toBe(true);
  await waitFor(() => expect(tab.result.current.data).toEqual(view(15, 2)));
  expect(client.getQueryData(["encounter-settings", "owned"])).toBeUndefined();
  expect(api.getEncounter).toHaveBeenCalledOnce();
});

it("never confirms a canceled canonical refresh with its prior warm value", async () => {
  const client = createClient();
  const key = ["encounter", "owned"];
  client.setQueryData(key, view(20, 1));

  const tab = renderHook(() => useCanonicalEncounter("owned"), {
    wrapper: mount(client),
  });
  await waitFor(() => expect(tab.result.current.isFetching).toBe(false));
  const held = deferred<EncounterDetailView>();
  api.getEncounter.mockReturnValueOnce(held.promise);
  const pending = refreshEncounterForAddition(client, "owned");
  expect(api.getEncounter).toHaveBeenCalledExactlyOnceWith(
    "owned",
    expect.any(AbortSignal),
  );
  const signal = api.getEncounter.mock.calls[0][1];
  await client.cancelQueries({ queryKey: key });
  expect(signal.aborted).toBe(true);
  await expect(pending).rejects.toThrow("Another refresh interrupted this read");
  await act(async () => held.resolve(view(15, 2)));
  expect(client.getQueryData(key)).toEqual(view(20, 1));
});

import { QueryClient } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { createAtlasRouter, type AtlasRouter } from "../../app/router";
import { retireReferenceQueries } from "../queries/referenceQueries";
import {
  discardProgressionVisits,
  followProgressionVisit,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
  scheduleInspectionKey,
} from "./progressionVisit";
import { readListState } from "./progressionPathVisit";
import { rootNavigation } from "./useReferenceReading";

const families = ["view", "expanded", "graph"] as const;
const selection = rootNavigation("feats:SpeakerDefense01");

it("only carries the schedule level when rebinding the same subject", () => {
  const client = new QueryClient();
  const target = { kind: "record" as const, record_key: selection.record_key };
  const inspected = { level: 5, branch: "Arcane", offer: "prior-offer" };
  client.setQueryData(scheduleInspectionKey("current", "gen", selection), inspected);
  const rebound = { ...target, visit_scope: "primal" };
  const read = (visit: string, generation: string, record_key = target.record_key) =>
    readListState(
      client,
      visit,
      generation,
      selection,
      target,
      { ...rebound, record_key },
      "list",
    );
  expect(read("current", "gen")).toEqual({ scheduleLevel: 5 });
  expect(read("other", "gen")?.scheduleLevel).toBeUndefined();
  expect(read("current", "other")?.scheduleLevel).toBeUndefined();
  expect(read("current", "gen", "classfeatures:other")).toBeUndefined();
  client.clear();
});

function tab() {
  return createAtlasRouter(createMemoryHistory());
}

async function mountedVisit(client: QueryClient, router: AtlasRouter, entry: string) {
  const visit = scopeProgressionVisit(router, entry);
  const release = retainProgressionVisit(
    router,
    client,
    visit,
    "generation",
    selection,
  );
  const keys = families.map((family) =>
    progressionVisitKey(visit, "generation", selection, family),
  );
  for (const queryKey of keys) {
    await client.fetchQuery({
      ...progressionVisitQueryOptions,
      queryKey,
      queryFn: () => entry,
    });
  }
  return { keys, release, values: () => keys.map((key) => client.getQueryData(key)) };
}

it("evicts all three entries of the oldest inactive visit and keeps mounted visits", async () => {
  const client = new QueryClient();
  const router = tab();
  const mounted = await mountedVisit(client, router, "mounted");
  const visits = [];
  for (let index = 0; index < 16; index++) {
    const visit = await mountedVisit(client, router, `entry-${index}`);
    visits.push(visit);
    visit.release();
  }
  expect(visits[0].values()).toEqual(families.map(() => "entry-0"));
  const returnToFirst = retainProgressionVisit(
    router,
    client,
    scopeProgressionVisit(router, "entry-0"),
    "generation",
    selection,
  );
  returnToFirst();
  const newest = await mountedVisit(client, router, "newest");
  newest.release();
  expect(visits[1].values()).toEqual(families.map(() => undefined));
  expect(visits[0].values()).toEqual(families.map(() => "entry-0"));
  expect(mounted.values()).toEqual(families.map(() => "mounted"));
  expect(newest.values()).toEqual(families.map(() => "newest"));
  mounted.release();
  expect(visits[2].values()).toEqual(families.map(() => undefined));
  expect(mounted.values()).toEqual(families.map(() => "mounted"));
  client.clear();
});

it("keeps bookmarks past response expiry and removes only the closed tab's groups", async () => {
  vi.useFakeTimers();
  const client = new QueryClient({ defaultOptions: { queries: { gcTime: 100 } } });
  try {
    const first = tab();
    const second = tab();
    const prior = await mountedVisit(client, first, "same-address");
    const current = await mountedVisit(client, second, "same-address");
    const ordinary = ["progression", "generation", selection] as const;
    await client.fetchQuery({ queryKey: ordinary, queryFn: () => "response" });
    prior.release();
    vi.advanceTimersByTime(101);
    expect(client.getQueryData(ordinary)).toBeUndefined();
    expect(prior.values()).toEqual(families.map(() => "same-address"));
    discardProgressionVisits(second, client);
    current.release();
    expect(current.values()).toEqual(families.map(() => undefined));
    expect(prior.values()).toEqual(families.map(() => "same-address"));
    await retireReferenceQueries(client);
    expect(prior.values()).toEqual(families.map(() => undefined));
  } finally {
    client.clear();
    vi.useRealTimers();
  }
});

async function followFixture(workspaceVisit?: string) {
  const history = createMemoryHistory({ initialEntries: ["/search"] });
  const router = createAtlasRouter(history);
  const stop = history.subscribe(({ action }) => void router.load({ action }));
  await router.load();
  const client = new QueryClient();
  const readingVisit = router.latestLocation.state.__TSR_key!;
  const source = await mountedVisit(client, router, workspaceVisit ?? readingVisit);
  const snapshot = {
    view: { mode: "graph" },
    expanded: ["branch"],
    graph: { selected: "neighbor" },
  };
  const read = (entry: string) => {
    const visit = scopeProgressionVisit(router, entry);
    return families.map((family) =>
      client.getQueryData(progressionVisitKey(visit, "generation", selection, family)),
    );
  };
  const follow = () =>
    followProgressionVisit(
      router,
      client,
      { readingVisit, workspaceVisit, generation: "generation", subject: selection },
      snapshot,
    );
  function close() {
    stop();
    discardProgressionVisits(router, client);
    source.release();
    client.clear();
  }
  return { client, history, router, source, snapshot, read, follow, close };
}

it.each([undefined, "workspace-visit"])(
  "seeds a same-address Follow before route consumers read it (workspace %s)",
  async (workspace) => {
    const { router, source, snapshot, read, follow, close } =
      await followFixture(workspace);
    const from = router.latestLocation;
    const readDestination = vi.fn(({ toLocation }: { toLocation: typeof from }) => {
      const { state } = toLocation;
      const entry = workspace ? state.atlasProgressionVisit! : state.__TSR_key!;
      return read(entry);
    });
    const stop = router.subscribe("onBeforeRouteMount", readDestination);
    try {
      follow();
      await vi.waitFor(() => {
        const { href, state } = router.latestLocation;
        expect(href).toBe(from.href);
        expect(state.__TSR_index).toBe(from.state.__TSR_index + 1);
        const entry = workspace ? state.atlasProgressionVisit! : state.__TSR_key!;
        expect(entry).not.toBe(workspace ?? from.state.__TSR_key);
        expect(read(entry)).toEqual([snapshot.view, snapshot.expanded, snapshot.graph]);
        expect(readDestination).toHaveReturnedWith([
          snapshot.view,
          snapshot.expanded,
          snapshot.graph,
        ]);
      });
      expect(source.values()).toEqual(
        families.map(() => workspace ?? from.state.__TSR_key),
      );
    } finally {
      stop();
      close();
    }
  },
);

it("ignores a blocked push and seeds only the next valid Follow", async () => {
  const { client, history, router, source, snapshot, read, follow, close } =
    await followFixture();
  const blocker = vi.fn().mockResolvedValue(true);
  const unblock = history.block({ blockerFn: blocker });
  try {
    follow();
    await vi.waitFor(() => expect(blocker).toHaveBeenCalledTimes(1));
    expect(history.length).toBe(1);
    expect(
      client.getQueryCache().findAll({ queryKey: ["progression-visit"] }),
    ).toHaveLength(source.keys.length);
    unblock();
    follow();
    await vi.waitFor(() => {
      expect(history.length).toBe(2);
      expect(read(router.latestLocation.state.__TSR_key!)[2]).toEqual(snapshot.graph);
    });
  } finally {
    unblock();
    close();
  }
});

it.each(["source closes", "generation is retired", "native tab closes"])(
  "drops the pending snapshot when the %s",
  async (interruption) => {
    const { client, history, router, source, read, follow, close } =
      await followFixture();
    let allow!: (blocked: boolean) => void;
    const delayed = new Promise<boolean>((resolve) => {
      allow = resolve;
    });
    const blocker = vi.fn(() => delayed);
    const unblock = history.block({ blockerFn: blocker });
    try {
      follow();
      await vi.waitFor(() => expect(blocker).toHaveBeenCalledTimes(1));
      if (interruption === "source closes") source.release();
      else if (interruption === "generation is retired")
        await retireReferenceQueries(client);
      else discardProgressionVisits(router, client);
      allow(false);
      await vi.waitFor(() => expect(history.length).toBe(2));
      expect(read(history.location.state.__TSR_key!)).toEqual(
        families.map(() => undefined),
      );
    } finally {
      allow(true);
      unblock();
      close();
    }
  },
);

it("evicts one inactive visit when a Follow source unmounts before its destination", async () => {
  const { client, router, source, snapshot, read, follow, close } =
    await followFixture();
  try {
    for (let index = 0; index < 16; index++) {
      (await mountedVisit(client, router, `before-${index}`)).release();
    }
    follow();
    const entry = router.latestLocation.state.__TSR_key!;
    await vi.waitFor(() => expect(read(entry)[2]).toEqual(snapshot.graph));
    expect(read("before-0")).toEqual(families.map(() => "before-0"));

    source.release();
    const releaseDestination = retainProgressionVisit(
      router,
      client,
      scopeProgressionVisit(router, entry),
      "generation",
      selection,
    );
    expect(read("before-0")).toEqual(families.map(() => undefined));
    expect(read("before-1")).toEqual(families.map(() => "before-1"));
    expect(read(entry)[2]).toEqual(snapshot.graph);
    releaseDestination();
  } finally {
    close();
  }
});

it("drops an abandoned forward drawing on a new push after Back", async () => {
  const client = new QueryClient();
  const router = tab();
  const original = await mountedVisit(client, router, "initial");
  original.release();
  router.history.push("/characters/progression?record=feats:branchA");
  const abandoned = await mountedVisit(client, router, "branchA");
  abandoned.release();
  router.history.back();
  expect(abandoned.values()).toEqual(families.map(() => "branchA"));
  router.history.push("/characters/progression?record=feats:branchB");
  expect(abandoned.values()).toEqual(families.map(() => undefined));
  expect(original.values()).toEqual(families.map(() => "initial"));
  discardProgressionVisits(router, client);
});

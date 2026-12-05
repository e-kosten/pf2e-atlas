import { QueryClient } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { createAtlasRouter, type AtlasRouter } from "../../app/router";
import { retireReferenceQueries } from "../queries/referenceQueries";
import {
  discardProgressionVisits,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
} from "./progressionVisit";
import { rootNavigation } from "./useReferenceReading";

const families = ["view", "expanded", "graph"] as const;
const selection = rootNavigation("feats:SpeakerDefense01");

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

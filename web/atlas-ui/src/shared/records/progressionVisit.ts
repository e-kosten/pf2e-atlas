import { hashKey, type QueryClient } from "@tanstack/react-query";
import type { AtlasRouter } from "../../app/router";
import type { RecordNavigationView } from "../../generated/atlas";
import { referenceQueryMeta } from "../queries/referenceQueries";

type VisitFamily = "view" | "expanded" | "graph";
type VisitGroup = ReturnType<typeof visitGroup>;
type VisitOwner = { group: VisitGroup; mounted: number };
const inactiveVisitLimit = 16;
const routerVisits = new WeakMap<
  AtlasRouter,
  { id: number; clients: WeakMap<QueryClient, Map<string, VisitOwner>> }
>();
let nextRouterId = 0;

// These are live history bookmarks. The router's bounded visit list owns expiry.
export const progressionVisitQueryOptions = {
  gcTime: Infinity,
  meta: referenceQueryMeta,
};

function forRouter(router: AtlasRouter) {
  let retention = routerVisits.get(router);
  if (!retention) {
    retention = { id: ++nextRouterId, clients: new WeakMap() };
    routerVisits.set(router, retention);
  }
  return retention;
}

export function scopeProgressionVisit(router: AtlasRouter, visit: string) {
  return JSON.stringify([forRouter(router).id, visit]);
}

function visitGroup(
  visit: string,
  generation: string,
  selection: RecordNavigationView,
) {
  return ["progression-visit", visit, generation, selection] as const;
}

export function progressionVisitKey(
  visit: string,
  generation: string,
  selection: RecordNavigationView,
  family: VisitFamily,
) {
  return [...visitGroup(visit, generation, selection), family] as const;
}

export function retainProgressionVisit(
  router: AtlasRouter,
  client: QueryClient,
  visit: string,
  generation: string,
  selection: RecordNavigationView,
) {
  const { clients } = forRouter(router);
  let visits = clients.get(client);
  if (!visits) {
    visits = new Map();
    clients.set(client, visits);
  }
  const group = visitGroup(visit, generation, selection);
  const key = hashKey(group);
  const owner = visits.get(key) ?? { group, mounted: 0 };
  owner.mounted++;
  visits.delete(key);
  visits.set(key, owner);
  const retained = visits;
  return () => {
    if (retained.get(key) !== owner || --owner.mounted > 0) return;
    // A long-mounted visit just departed. Its bookmark is now the newest inactive one.
    retained.delete(key);
    retained.set(key, owner);
    const inactive = [...retained].filter(([, visit]) => visit.mounted === 0);
    const excess = Math.max(0, inactive.length - inactiveVisitLimit);
    for (const [oldKey, old] of inactive.slice(0, excess)) {
      retained.delete(oldKey);
      client.removeQueries({ queryKey: old.group });
    }
  };
}

export function discardProgressionVisits(router: AtlasRouter, client: QueryClient) {
  const clients = routerVisits.get(router)?.clients;
  const visits = clients?.get(client);
  if (!visits) return;
  clients?.delete(client);
  const owners = [...visits.values()];
  visits.clear();
  for (const { group } of owners) client.removeQueries({ queryKey: group });
}

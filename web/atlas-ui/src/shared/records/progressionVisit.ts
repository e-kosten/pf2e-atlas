import {
  hashKey,
  type InfiniteData,
  type QueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import type { AtlasRouter } from "../../app/router";
import type {
  ProgressionGraphSubject,
  RecordNavigationView,
} from "../../generated/atlas";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { recordReadingVisit } from "./recordExploreLocation";

type VisitSubject =
  RecordNavigationView | ProgressionGraphSubject | { kind: "results"; tab: string };
type VisitFamily = "view" | "expanded" | "graph" | "finder";
type VisitGroup = ReturnType<typeof visitGroup>;
export type ProgressionOpener = {
  entry: string;
  href: string;
  occurrence: number;
  scroll?: number;
  section?: { key: QueryKey; data: InfiniteData<unknown> };
};
type VisitOwner = { group: VisitGroup; mounted: number; opener?: ProgressionOpener };
const inactiveVisitLimit = 16;
const routerVisits = new WeakMap<
  AtlasRouter,
  {
    id: number;
    clients: WeakMap<QueryClient, Map<string, VisitOwner>>;
    backEntry?: string;
  }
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
    const session = retention;
    let index = router.history.location.state.__TSR_index;
    router.history.subscribe(({ action, location }) => {
      const nextIndex = location.state.__TSR_index;
      session.backEntry =
        action.type !== "REPLACE" && nextIndex < index
          ? (location.state.__TSR_key ?? location.href)
          : undefined;
      index = nextIndex;
    });
  }
  return retention;
}

export function scopeProgressionVisit(router: AtlasRouter, visit: string) {
  return JSON.stringify([forRouter(router).id, visit]);
}

export function isProgressionBackEntry(router: AtlasRouter, entry: string) {
  return forRouter(router).backEntry === entry;
}

export function progressionOpener(
  router: AtlasRouter,
  client: QueryClient,
  visit: string,
  generation: string,
  subject: RecordNavigationView | ProgressionGraphSubject,
  opener?: ProgressionOpener,
) {
  const group = visitGroup(scopeProgressionVisit(router, visit), generation, subject);
  const owner = forRouter(router).clients.get(client)?.get(hashKey(group));
  if (owner && opener) owner.opener = opener;
  return owner?.opener;
}

function visitGroup(visit: string, generation: string, selection: VisitSubject) {
  return ["progression-visit", visit, generation, selection] as const;
}

export function progressionVisitKey(
  visit: string,
  generation: string,
  selection: VisitSubject,
  family: VisitFamily,
) {
  return [...visitGroup(visit, generation, selection), family] as const;
}

export function retainProgressionVisit(
  router: AtlasRouter,
  client: QueryClient,
  visit: string,
  generation: string,
  selection: VisitSubject,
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

export function followProgressionVisit(
  router: AtlasRouter,
  readingVisit: string,
  workspaceVisit: string | undefined,
  seed: (destinationVisit: string) => void,
) {
  router.history.flush();
  const from = router.latestLocation;
  if (recordReadingVisit(router, from) !== readingVisit) return;
  const token = crypto.randomUUID();
  const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
    stop();
    const { state, href } = toLocation;
    if (
      state.atlasProgressionFollow !== token ||
      href !== from.href ||
      state.__TSR_index !== from.state.__TSR_index + 1 ||
      !state.__TSR_key
    )
      return;
    seed(scopeProgressionVisit(router, workspaceVisit ? token : state.__TSR_key));
  });
  void router
    .navigate({
      href: from.href,
      state: {
        ...from.state,
        atlasProgressionFollow: token,
        ...(workspaceVisit && { atlasProgressionVisit: token }),
      },
      resetScroll: false,
      hashScrollIntoView: false,
    })
    .finally(stop);
}

import {
  hashKey,
  notifyManager,
  type InfiniteData,
  type QueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import type { ProgressionMode, ProgressionTarget } from "../../app/progressionLocation";
import type { AtlasRouter } from "../../app/router";
import type { RecordNavigationView } from "../../generated/atlas";
import {
  referenceQueryMeta,
  rejectedReferenceGeneration,
} from "../queries/referenceQueries";
import { recordReadingVisit } from "./recordExploreLocation";

type VisitSubject =
  RecordNavigationView | ProgressionTarget | { kind: "results"; tab: string };
type VisitFamily =
  "view" | "expanded" | "graph" | "finder" | "position" | "member-expansion";
type VisitGroup = ReturnType<typeof visitGroup>;
export type ProgressionFeatLevel = "any" | number | null;

export type ContributionFocus = {
  decision: string;
  group: string;
  member?: string;
};

export type ProgressionViewState = {
  scroll: Partial<Record<ProgressionMode, number>>;
  handoffFocus?: string;
  featLevel?: ProgressionFeatLevel;
  heritageLevels?: Record<string, ProgressionFeatLevel>;
};

export type ProgressionOpener = (
  | { modifier: true }
  | { modifier?: false; href: string; occurrence: number; header?: boolean }
) & {
  full?: boolean;
  input?: string;
  entry: string;
  scroll?: number;
  offset?: number;
  featSelection?: {
    level: ProgressionFeatLevel;
    heritageTrait?: string;
    pageKey?: string;
  };
  section?: { key: QueryKey; data: InfiniteData<unknown> };
};
type VisitOwner = {
  group: VisitGroup;
  mounted: number;
  opener?: ProgressionOpener;
  stopWatching?: () => void;
};
type PendingFollow = { client: QueryClient; source: VisitOwner; cancel: () => void };
type FollowDestination = {
  client: QueryClient;
  entry: string;
  key: string;
  release: () => void;
};
type FollowSnapshot<View, Graph> = {
  view?: View;
  expanded?: readonly string[];
  graph: Graph;
};
const inactiveVisitLimit = 16;
const routerVisits = new WeakMap<
  AtlasRouter,
  {
    id: number;
    clients: WeakMap<QueryClient, Map<string, VisitOwner>>;
    backEntry?: string;
    preferredMode?: ProgressionMode;
    follow?: PendingFollow;
    destination?: FollowDestination;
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
      const entry = location.state.__TSR_key;
      if (session.destination && session.destination.entry !== entry)
        session.destination.release();
      session.backEntry =
        action.type !== "REPLACE" && nextIndex < index
          ? (entry ?? location.href)
          : undefined;
      index = nextIndex;
    });
  }
  return retention;
}

export function progressionPreferredMode(router: AtlasRouter) {
  return forRouter(router).preferredMode;
}

export function setProgressionPreferredMode(
  router: AtlasRouter,
  mode: ProgressionMode,
) {
  forRouter(router).preferredMode = mode;
}

export function scopeProgressionVisit(router: AtlasRouter, visit: string) {
  return JSON.stringify([forRouter(router).id, visit]);
}

export function isProgressionBackEntry(router: AtlasRouter, entry: string) {
  return forRouter(router).backEntry === entry;
}

// Keep List bindings in the visit identity even when displaying the
// unfiltered Graph. The record reader continues to use the real selection.
export function recordVisitSubject({
  selected,
  visitScope,
}: {
  selected: RecordNavigationView;
  visitScope?: string;
}) {
  return visitScope
    ? {
        kind: "record" as const,
        record_key: selected.record_key,
        visit_scope: visitScope,
      }
    : selected;
}

export function progressionOpener(
  router: AtlasRouter,
  client: QueryClient,
  visit: string,
  generation: string,
  subject: RecordNavigationView | ProgressionTarget,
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
  const session = forRouter(router);
  const { clients } = session;
  let visits = clients.get(client);
  if (!visits) {
    visits = new Map();
    clients.set(client, visits);
  }
  const group = visitGroup(visit, generation, selection);
  const key = hashKey(group);
  const index = router.history.location.state.__TSR_index;
  const owner: VisitOwner = visits.get(key) ?? { group, mounted: 0 };
  owner.stopWatching?.();
  owner.stopWatching = undefined;
  owner.mounted++;
  visits.delete(key);
  visits.set(key, owner);
  const destination = session.destination;
  if (destination?.client === client && destination.key === key) destination.release();
  const retained = visits;
  return () => {
    if (retained.get(key) !== owner || --owner.mounted > 0) return;
    if (session.follow?.source === owner) session.follow.cancel();
    // A long-mounted visit just departed. Its bookmark is now the newest inactive one.
    retained.delete(key);
    retained.set(key, owner);
    // A push after Back discards the old forward entries. Their canvases
    // and openers must not take up space in the bounded visit history.
    owner.stopWatching = router.history.subscribe(({ action, location }) => {
      if (action.type !== "PUSH" || location.state.__TSR_index > index) return;
      owner.stopWatching?.();
      retained.delete(key);
      client.removeQueries({ queryKey: owner.group });
    });
    const inactive = [...retained].filter(([, visit]) => visit.mounted === 0);
    const excess = Math.max(0, inactive.length - inactiveVisitLimit);
    for (const [oldKey, old] of inactive.slice(0, excess)) {
      old.stopWatching?.();
      retained.delete(oldKey);
      client.removeQueries({ queryKey: old.group });
    }
  };
}

export function discardProgressionVisits(router: AtlasRouter, client: QueryClient) {
  const session = routerVisits.get(router);
  if (session?.follow?.client === client) session.follow.cancel();
  if (session?.destination?.client === client) session.destination.release();
  const clients = session?.clients;
  const visits = clients?.get(client);
  if (!visits) return;
  clients?.delete(client);
  const owners = [...visits.values()];
  visits.clear();
  for (const { group, stopWatching } of owners) {
    stopWatching?.();
    client.removeQueries({ queryKey: group });
  }
}

export function followProgressionVisit<View, Graph>(
  router: AtlasRouter,
  client: QueryClient,
  context: {
    readingVisit: string;
    workspaceVisit?: string;
    generation: string;
    subject: VisitSubject;
  },
  snapshot: FollowSnapshot<View, Graph>,
) {
  const { readingVisit, workspaceVisit, generation, subject } = context;
  router.history.flush();
  const from = router.latestLocation;
  if (recordReadingVisit(router, from) !== readingVisit) return;
  const session = forRouter(router);
  const sourceVisit = scopeProgressionVisit(router, workspaceVisit ?? readingVisit);
  const sourceGroup = visitGroup(sourceVisit, generation, subject);
  const sourceKey = hashKey(sourceGroup);
  const owners = session.clients.get(client);
  const source = owners?.get(sourceKey);
  if (!source?.mounted) return;

  session.follow?.cancel();
  const token = crypto.randomUUID();
  const stop = router.subscribe("onBeforeLoad", ({ toLocation }) => {
    if (session.follow !== pending) return;
    pending.cancel();
    const { state, href } = toLocation;
    if (
      state.atlasProgressionFollow !== token ||
      href !== from.href ||
      state.__TSR_index !== from.state.__TSR_index + 1 ||
      !state.__TSR_key ||
      state.__TSR_key === from.state.__TSR_key ||
      owners?.get(sourceKey) !== source ||
      !source.mounted ||
      rejectedReferenceGeneration(client, generation) ||
      !client.getQueryState([...sourceGroup, "graph"])
    )
      return;
    const entry = state.__TSR_key;
    const visit = scopeProgressionVisit(router, workspaceVisit ? token : entry);
    notifyManager.batch(() => {
      session.destination?.release();
      const release = retainProgressionVisit(
        router,
        client,
        visit,
        generation,
        subject,
      );
      // The outgoing layout may unmount before the incoming layout mounts.
      // Hold the destination out of the inactive quota until then.
      const destination: FollowDestination = {
        client,
        entry,
        key: hashKey(visitGroup(visit, generation, subject)),
        release() {
          if (session.destination !== destination) return;
          session.destination = undefined;
          release();
        },
      };
      session.destination = destination;
      for (const family of ["view", "expanded", "graph"] as const) {
        const value = snapshot[family];
        if (value === undefined) continue;
        const queryKey = progressionVisitKey(visit, generation, subject, family);
        client
          .getQueryCache()
          .build(client, { ...progressionVisitQueryOptions, queryKey });
        client.setQueryData<unknown>(queryKey, value);
      }
    });
  });
  const pending: PendingFollow = {
    client,
    source,
    cancel() {
      stop();
      if (session.follow === pending) session.follow = undefined;
    },
  };
  session.follow = pending;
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
    .then(pending.cancel, pending.cancel);
}

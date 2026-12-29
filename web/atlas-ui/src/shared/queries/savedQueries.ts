import { notifyManager, type Query, type QueryClient } from "@tanstack/react-query";

/** Cancellation reverts even first reads synchronously. Batch publication with
 * invalidation so an observer can't start another read in between. */
export function invalidateSavedReads(
  client: QueryClient,
  predicate: (query: Query) => boolean,
  publish?: () => void,
  refetchType: "active" | "none" = "active",
) {
  return notifyManager.batch(() => {
    void client.cancelQueries({ predicate });
    publish?.();
    return client.invalidateQueries({ predicate, refetchType });
  });
}

// With a warm cache, cancelQueries can resolve an in-flight fetch with
// the reverted value. A write confirmation must observe an actual update.
export async function requireFreshRead<T>(
  client: QueryClient,
  queryKey: readonly unknown[],
  read: () => Promise<T>,
): Promise<T> {
  const previous = client.getQueryState(queryKey)?.dataUpdateCount ?? 0;
  await read();
  const current = client.getQueryState<T>(queryKey);
  if (
    !current ||
    current.data === undefined ||
    current.status !== "success" ||
    current.isInvalidated ||
    current.fetchStatus !== "idle" ||
    current.dataUpdateCount <= previous
  )
    throw new Error("Another refresh interrupted this read. Try again.");
  return current.data;
}

export const encounterKeys = {
  directory: ["encounters"] as const,
  comparisons: (key?: string) => ["encounter-add-difficulty", key] as const,
  detail: (key?: string) => ["encounter", key] as const,
  settings: (key: string) => ["encounter-settings", key] as const,
  route: (slug: string, navigation: string) =>
    ["encounter-route", slug, navigation] as const,
  revision: (key: string) => ["encounter", key, "revision"] as const,
};
export const characterKeys = {
  directory: ["characters"] as const,
  detail: (key?: string) => ["character", key] as const,
  pc: ["pc-reference"] as const,
  sheet: (key?: string, revision?: number) =>
    ["character-sheet", key, revision] as const,
};

// A slug cannot be matched to a key until resolution finishes. Reset also
// discards a completed result waiting to be adopted on the next React render.
// Bound observers are disabled and always keep their original stable key.
export function restartEncounterRoutes(client: QueryClient) {
  const queryKey = ["encounter-route"];
  client.removeQueries({
    queryKey,
    predicate: (query) => query.getObserversCount() === 0,
  });
  void client.resetQueries({ queryKey, type: "active" });
}

export function isSavedProjection({ queryKey: [kind] }: Query) {
  return (
    kind === "pc-ability-search" ||
    kind === characterKeys.detail()[0] ||
    kind === characterKeys.pc[0] ||
    kind === characterKeys.sheet()[0] ||
    kind === encounterKeys.detail()[0]
  );
}

export function refreshSavedProjections(client: QueryClient) {
  void invalidateSavedReads(client, isSavedProjection);
  restartEncounterRoutes(client);
}

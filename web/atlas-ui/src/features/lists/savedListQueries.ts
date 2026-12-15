import {
  notifyManager,
  useQuery,
  type QueryClient,
  type QueryKey,
} from "@tanstack/react-query";
import type {
  SavedListDetailView,
  SavedListIndexView,
  SavedListSummaryView,
} from "../../generated/atlas";
import { getSavedLists, updateSavedList, deleteSavedList } from "../../api/atlasApi";

export function invalidateSavedListQueries(
  client: QueryClient,
  listRefs: readonly string[],
) {
  const refs = new Set(listRefs);
  function affectedDiscovery({ queryKey: [kind, scope] }: { queryKey: QueryKey }) {
    if (kind === "saved-list-filter-discovery")
      return typeof scope === "string" && refs.has(scope);
    return (
      kind === "filter-vocabulary" &&
      typeof scope === "object" &&
      scope !== null &&
      "kind" in scope &&
      scope.kind === "saved_list" &&
      "list_ref" in scope &&
      typeof scope.list_ref === "string" &&
      refs.has(scope.list_ref)
    );
  }
  return notifyManager.batch(() => {
    // A refetch reuses an in-flight first read when the key has no cached data.
    // Cancel those discovery reads so pre-edit membership cannot become current.
    void client.cancelQueries({
      predicate: (query) => query.state.data === undefined && affectedDiscovery(query),
    });
    return client.invalidateQueries({
      predicate: (query) => {
        const [kind, scope, target] = query.queryKey;
        if (
          kind === "settings-opening" &&
          query.state.status === "pending" &&
          typeof target === "string" &&
          refs.has(target)
        )
          return true;
        if (kind === "saved-lists" || affectedDiscovery(query)) return true;
        return (
          (kind === "saved-list" ||
            kind === "saved-list-header" ||
            kind === "saved-list-item-note") &&
          typeof scope === "string" &&
          refs.has(scope)
        );
      },
    });
  });
}

function savedListsKey(includeArchived: boolean) {
  return includeArchived ? ["saved-lists", "all"] : ["saved-lists"];
}

export function useSavedLists({
  enabled = true,
  includeArchived = false,
}: { enabled?: boolean; includeArchived?: boolean } = {}) {
  return useQuery({
    queryKey: savedListsKey(includeArchived),
    queryFn: () => getSavedLists(includeArchived),
    enabled,
  });
}

function updateSavedListIndexes(client: QueryClient, saved: SavedListSummaryView) {
  for (const includeArchived of [false, true]) {
    client.setQueryData<SavedListIndexView>(
      savedListsKey(includeArchived),
      (current) => {
        if (!current) return current;

        const lists = current.lists.filter((list) => list.list_key !== saved.list_key);
        if (includeArchived || !saved.archived) {
          const before = lists.findIndex(
            (list) =>
              list.updated_at < saved.updated_at ||
              (list.updated_at === saved.updated_at && list.slug > saved.slug),
          );
          lists.splice(before === -1 ? lists.length : before, 0, saved);
        }
        return { ...current, lists };
      },
    );
  }
}

function ownsList(data: unknown, key: string) {
  return (data as SavedListDetailView | undefined)?.list?.list_key === key;
}

async function cancelSavedReads(
  client: QueryClient,
  key: string,
  ...aliases: string[]
) {
  const refs = new Set([key, ...aliases]);
  await client.cancelQueries({
    predicate: ({ queryKey: [kind, ref, target], state }) =>
      kind === "saved-lists" ||
      (kind === "settings-opening" &&
        state.status === "pending" &&
        typeof target === "string" &&
        refs.has(target)) ||
      ((kind === "saved-list-header" || kind === "saved-list") &&
        typeof ref === "string" &&
        refs.has(ref)) ||
      (kind === "saved-list" && ownsList(state.data, key)),
  });
}

export async function publishSavedList(
  client: QueryClient,
  saved: SavedListSummaryView,
  ref: string,
) {
  // Publish the receipt before refreshing. A failed read cannot undo a confirmed change.
  await cancelSavedReads(client, saved.list_key, ref, saved.slug);
  client.setQueryData(["saved-list-header", saved.list_key], saved);
  updateSavedListIndexes(client, saved);
  client.setQueriesData<SavedListDetailView>(
    {
      queryKey: ["saved-list"],
      predicate: ({ state }) => ownsList(state.data, saved.list_key),
    },
    (current) => current && { ...current, list: saved },
  );
  await invalidateSavedListQueries(client, [ref, saved.list_key, saved.slug]);
}

export async function toggleListArchive(
  client: QueryClient,
  list: SavedListSummaryView,
) {
  const view = await updateSavedList(list.list_key, {
    archived: { expected: list.archived, value: !list.archived },
  });
  await publishSavedList(client, view.list, list.slug);
}

export async function refreshList(client: QueryClient, list: SavedListSummaryView) {
  await cancelSavedReads(client, list.list_key, list.slug);
  await invalidateSavedListQueries(client, [list.list_key, list.slug]);
}

export async function removeSavedList(client: QueryClient, key: string, slug: string) {
  await deleteSavedList(key);
  await cancelSavedReads(client, key, slug);
  client.setQueriesData<SavedListIndexView>(
    { queryKey: ["saved-lists"] },
    (current) =>
      current && {
        ...current,
        lists: current.lists.filter((row) => row.list_key !== key),
      },
  );
  // Leave open editors mounted for draft recovery. Retire only idle snapshots.
  client.removeQueries({
    predicate: (query) => {
      const [kind, ref] = query.queryKey;
      return (
        query.getObserversCount() === 0 &&
        ((kind === "saved-list-header" && ref === key) ||
          (kind === "saved-list" && (ref === key || ownsList(query.state.data, key))))
      );
    },
  });
  await invalidateSavedListQueries(client, [key, slug]);
}

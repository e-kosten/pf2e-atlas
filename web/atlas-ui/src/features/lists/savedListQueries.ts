import {
  notifyManager,
  useQuery,
  type QueryClient,
  type Query,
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
  publish?: () => void,
) {
  const refs = new Set(listRefs);
  const affected = ({ queryKey: [kind, scope, target], state }: Query) => {
    if (kind === "saved-lists") return true;
    // A pending Settings read must reopen with current data. Never replace the
    // opening snapshot of a mounted editor that may already contain a draft.
    if (kind === "settings-opening")
      return (
        state.status === "pending" && typeof target === "string" && refs.has(target)
      );
    if (kind === "filter-vocabulary")
      return (
        typeof scope === "object" &&
        scope !== null &&
        "kind" in scope &&
        scope.kind === "saved_list" &&
        "list_ref" in scope &&
        typeof scope.list_ref === "string" &&
        refs.has(scope.list_ref)
      );
    if (kind === "saved-list" && state.data) {
      const key = (state.data as SavedListDetailView).list?.list_key;
      if (key && refs.has(key)) return true;
    }
    return (
      (kind === "saved-list" ||
        kind === "saved-list-header" ||
        kind === "saved-list-item-note" ||
        kind === "saved-list-filter-discovery") &&
      typeof scope === "string" &&
      refs.has(scope)
    );
  };
  return notifyManager.batch(() => {
    // Invalidation alone reuses first reads and lets inactive refetches
    // become fresh. Cancel both before publishing the confirmed mutation.
    void client.cancelQueries({ predicate: affected });
    publish?.();
    return client.invalidateQueries({ predicate: affected });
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

export function publishSavedList(
  client: QueryClient,
  saved: SavedListSummaryView,
  ...aliases: string[]
) {
  // Publish the receipt before refreshing. A failed read cannot undo a confirmed change.
  return invalidateSavedListQueries(
    client,
    [saved.list_key, saved.slug, ...aliases],
    () => {
      client.setQueryData(["saved-list-header", saved.list_key], saved);
      updateSavedListIndexes(client, saved);
      client.setQueriesData<SavedListDetailView>(
        {
          queryKey: ["saved-list"],
          predicate: ({ state }) => ownsList(state.data, saved.list_key),
        },
        (current) => current && { ...current, list: saved },
      );
    },
  );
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

export function refreshList(client: QueryClient, list: SavedListSummaryView) {
  return invalidateSavedListQueries(client, [list.list_key, list.slug]);
}

export async function removeSavedList(client: QueryClient, key: string, slug: string) {
  await deleteSavedList(key);
  return invalidateSavedListQueries(client, [key, slug], () => {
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
  });
}

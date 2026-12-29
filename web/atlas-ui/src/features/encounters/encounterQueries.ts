import { queryOptions, type Query, type QueryClient } from "@tanstack/react-query";
import {
  getEncounter,
  getEncounterSettings,
  getEncounters,
  getEncounterRevision,
} from "../../api/atlasApi";
import type { EncounterDetailView, EncounterSettingsView } from "../../generated/atlas";
import {
  encounterKeys,
  requireFreshRead,
  invalidateSavedReads,
  restartEncounterRoutes,
} from "../../shared/queries/savedQueries";

export function encounterDirectoryQuery() {
  return queryOptions({
    queryKey: encounterKeys.directory,
    queryFn: ({ signal }) => getEncounters(signal),
  });
}

function exactEncounter<View extends EncounterSettingsView>(
  key: string,
  queryKey: readonly unknown[],
  read: (key: string, signal: AbortSignal) => Promise<View>,
) {
  return queryOptions({
    queryKey,
    queryFn: async ({ client, signal }) => {
      const view = await read(key, signal);
      signal.throwIfAborted();
      // The server accepts both keys and slugs. Never let a reused slug
      // redirect a tab that is already editing a specific saved encounter.
      if (view.encounter.encounter_key !== key)
        throw new Error("Encounter no longer available.");
      const current = client.getQueryData<View>(queryKey);
      return current && current.revision > view.revision ? current : view;
    },
  });
}

export function encounterDetailQuery(key: string) {
  return exactEncounter(key, encounterKeys.detail(key), getEncounter);
}
export function encounterSettingsQuery(key: string) {
  return exactEncounter(key, encounterKeys.settings(key), getEncounterSettings);
}
export function readEncounterRevision(client: QueryClient, key: string) {
  const queryKey = encounterKeys.revision(key);
  void client.cancelQueries({ queryKey, exact: true });
  return requireFreshRead(client, queryKey, () =>
    client.fetchQuery({
      queryKey,
      queryFn: ({ signal }) => getEncounterRevision(key, signal),
      staleTime: 0,
      retry: false,
    }),
  );
}

function encounterRead({ queryKey: [kind, ref, target], state }: Query, key: string) {
  if (kind === "settings-opening") return target === key && state.status === "pending";
  return ref === key && (kind === "encounter" || kind === "encounter-settings");
}

function dependentRevision(
  { queryKey: [kind, ref, revision, participantRevision] }: Query,
  key: string,
) {
  if (ref !== key) return;
  if (kind === "hp-lifecycle" || kind === "encounter-turn-review") return revision;
  if (kind === "persistent-review" || kind === "condition-lifecycle-actions")
    return participantRevision;
}

function prepareEncounterRefresh(client: QueryClient, key: string) {
  // Destination-only comparisons have no revision in their key. Stop
  // even an initial in-flight read and refetch any mounted comparison.
  void invalidateSavedReads(
    client,
    ({ queryKey: [kind, ref] }) =>
      kind === encounterKeys.comparisons()[0] && ref === key,
  );
  const affected = (query: Query) =>
    encounterRead(query, key) ||
    query.queryKey[0] === "encounters" ||
    dependentRevision(query, key) !== undefined;
  void invalidateSavedReads(client, affected, undefined, "none");
}

function refreshDependents(
  client: QueryClient,
  key: string,
  previous?: EncounterDetailView,
) {
  const state = client.getQueryState<EncounterDetailView>(encounterKeys.detail(key));
  if (
    !previous ||
    state?.status !== "success" ||
    state.isInvalidated ||
    state.data?.revision !== previous.revision
  )
    return;
  // HP and participant reviews also change keys on a reference publication.
  // Their mounted readers will fetch the new generation on the next render.
  const generation = state.data.artifact_generation ?? null;
  void client.refetchQueries(
    {
      type: "active",
      predicate: (query) =>
        query.state.isInvalidated &&
        dependentRevision(query, key) === String(previous.revision) &&
        (query.queryKey[0] === "encounter-turn-review" ||
          (query.queryKey[query.queryKey.length - 1] ?? null) === generation),
    },
    { cancelRefetch: false },
  );
}

/** Runner/settings saves wait only for their own confirmed projection. */
export async function refreshEncounter<View extends EncounterSettingsView>(
  client: QueryClient,
  key: string,
  options: ReturnType<typeof exactEncounter<View>>,
) {
  const previous = client.getQueryData<EncounterDetailView>(encounterKeys.detail(key));
  prepareEncounterRefresh(client, key);
  const canonical = requireFreshRead<View>(client, options.queryKey, () =>
    client.fetchQuery({ ...options, staleTime: 0, retry: false }),
  );
  restartEncounterRoutes(client);
  const ancillary = client.refetchQueries(
    {
      type: "active",
      predicate: (query) =>
        query.queryKey[0] === "encounters" ||
        (encounterRead(query, key) &&
          !(query.queryKey[0] === options.queryKey[0] && query.queryKey.length === 2)),
    },
    { cancelRefetch: false },
  );
  if (options.queryKey[0] !== encounterKeys.detail(key)[0]) {
    void ancillary.then(() => refreshDependents(client, key, previous));
    return canonical;
  }
  const view = await canonical;
  refreshDependents(client, key, previous);
  return view;
}

/** Directory actions and additions in other workspaces only reload open readers. */
export function refreshOpenEncounter(client: QueryClient, key: string) {
  prepareEncounterRefresh(client, key);
  restartEncounterRoutes(client);
  const previous = client.getQueryData<EncounterDetailView>(encounterKeys.detail(key));
  void client
    .refetchQueries(
      { type: "active", predicate: (query) => encounterRead(query, key) },
      { cancelRefetch: false },
    )
    .then(() => refreshDependents(client, key, previous));
  return client.refetchQueries(
    { type: "active", queryKey: encounterKeys.directory },
    { cancelRefetch: false },
  );
}

export function refreshEncounterForAddition(client: QueryClient, key: string) {
  if (
    client
      .getQueryCache()
      .find({ queryKey: encounterKeys.detail(key), exact: true })
      ?.isActive()
  )
    return refreshEncounter(client, key, encounterDetailQuery(key));
  void refreshOpenEncounter(client, key);
  return readEncounterRevision(client, key);
}

export function forgetEncounter(client: QueryClient, key: string) {
  prepareEncounterRefresh(client, key);
  client.removeQueries({
    predicate: (query) =>
      (query.queryKey[0] !== "settings-opening" && encounterRead(query, key)) ||
      dependentRevision(query, key) !== undefined,
  });
  void client.resetQueries({
    predicate: ({ queryKey: [kind, , ref] }) =>
      kind === "settings-opening" && ref === key,
  });
  restartEncounterRoutes(client);
  return client.refetchQueries({ type: "active", queryKey: encounterKeys.directory });
}

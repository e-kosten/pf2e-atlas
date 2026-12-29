import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useId, useState } from "react";
import { getEncounter } from "../../api/atlasApi";
import { encounterKeys } from "../../shared/queries/savedQueries";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import { encounterDetailQuery } from "./encounterQueries";
import type { EncounterDetailView } from "../../generated/atlas";

type RouteBinding = {
  slug: string;
  key: string;
  revision: number;
  generation: string | null;
};

/** Resolve a mounted route once and observe only its canonical encounter thereafter. */
export function useEncounterQuery(slug: string) {
  const client = useQueryClient();
  const navigation = useId();
  const [bound, setBound] = useState<RouteBinding>();
  const encounterKey = bound?.slug === slug ? bound.key : undefined;
  const queryKey = encounterKeys.route(slug, navigation);
  const resolution = useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const view = await getEncounter(slug, signal);
      signal.throwIfAborted();
      return view;
    },
    enabled: encounterKey === undefined,
    staleTime: Infinity,
    gcTime: 0,
  });
  const live = client.getQueryState<EncounterDetailView>(queryKey);
  const resolved =
    !encounterKey &&
    live?.status === "success" &&
    !live.isInvalidated &&
    live.fetchStatus === "idle" &&
    live.data === resolution.data
      ? live.data
      : undefined;
  const key = encounterKey ?? resolved?.encounter.encounter_key;
  const binding =
    key && resolved
      ? {
          slug,
          key,
          revision: resolved.revision,
          generation: resolved.artifact_generation,
        }
      : bound;
  if (binding !== bound) setBound(binding);

  const query = useCanonicalEncounter(key, resolved, binding);
  const active = key === undefined ? resolution : query;
  return {
    data: key === undefined ? undefined : query.data,
    error: active.error,
    isFetching: active.isFetching,
    isLoading: active.isLoading,
    isPending: active.isPending,
    refetch: active.refetch,
  };
}

export function useCanonicalEncounter(
  key: string | undefined,
  seed?: EncounterDetailView,
  binding?: RouteBinding,
) {
  const options = encounterDetailQuery(key!);
  const query = useQuery({
    ...options,
    enabled: key !== undefined,
    // Query owns first publication. An existing or in-flight canonical read wins.
    initialData: seed,
    staleTime: ({ state }) =>
      binding &&
      state.data &&
      (state.data.revision < binding.revision ||
        (state.data.revision === binding.revision &&
          state.data.artifact_generation !== binding.generation))
        ? 0
        : 20_000,
  });
  useReferenceQueryRetirement(options.queryKey);
  return query;
}

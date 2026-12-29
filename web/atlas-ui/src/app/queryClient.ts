import {
  MutationCache,
  QueryCache,
  QueryClient,
  type Query,
} from "@tanstack/react-query";
import { availabilityFor, type RetryEligibility } from "../api/availability";
import { AtlasApiError } from "../api/atlasApi";
import { AtlasCompatibilityError } from "../api/compatibility";
import { rejectReferenceGeneration } from "../shared/queries/referenceQueries";

export function createAtlasQueryClient() {
  const recovering = new WeakMap<Pick<Query, "queryHash">, RetryEligibility>();
  const client = new QueryClient({
    queryCache: new QueryCache({
      onError: (error, query) => {
        availabilityFor(client).report(error);
        rejectReferenceGeneration(client, error, query);
      },
      onSuccess: (data, query) => {
        // Retried readiness can release other causes, but cannot retry a
        // sibling that already failed in this recovery.
        const readiness = query.queryKey[0] === "readiness";
        const prior = recovering.get(query);
        if (prior && !readiness) return;
        const eligible = availabilityFor(client).recover(
          readiness ? data : undefined,
          prior,
        );
        if (!eligible) return;
        for (const entry of client.getQueryCache().getAll()) {
          if (entry.state.fetchStatus !== "idle" || !eligible(entry.state.error))
            continue;
          entry.invalidate();
          if (!entry.isActive()) continue;
          recovering.set(entry, eligible);
          void client
            .refetchQueries(
              { queryKey: entry.queryKey, exact: true, type: "active" },
              { cancelRefetch: false },
            )
            .finally(() => recovering.delete(entry));
        }
      },
    }),
    mutationCache: new MutationCache({
      onError: (error) => {
        availabilityFor(client).report(error);
        if (
          error instanceof AtlasApiError &&
          error.appError?.code === "setup_in_progress"
        )
          void client.invalidateQueries({ queryKey: ["readiness"] });
      },
    }),
    defaultOptions: {
      queries: {
        retry: (failureCount, error) => {
          if (error instanceof AtlasCompatibilityError) return false;
          if (error instanceof AtlasApiError && error.status < 500) return false;
          return failureCount < 1;
        },
        staleTime: 20_000,
      },
    },
  });
  // Other Atlas windows and the CLI can change saved data between visits.
  for (const key of [
    "saved-lists",
    "saved-list",
    "saved-list-item-note",
    "parties",
    "characters",
    "character",
    "pc-reference",
    "encounters",
    "encounter",
    "encounter-settings",
  ]) {
    client.setQueryDefaults([key], { refetchOnWindowFocus: "always" });
  }
  return client;
}

import {
  refreshSavedProjections,
  isSavedProjection,
  invalidateSavedReads,
} from "./savedQueries";
import { useQuery, type Query, type QueryClient } from "@tanstack/react-query";
import { AtlasApiError } from "../../api/atlasApi";

export const referenceQueryMeta = { reference: true } as const;

export function isReferenceQuery(query: Query): boolean {
  return query.meta?.reference === true;
}

// A full publication and an explicit reader retirement both supersede
// projections of saved identities, including pending reads without a generation.
// Preserve the identity and editor owner while replacing their projections.
export function refreshPublishedReference(client: QueryClient, semanticOnly: boolean) {
  if (!semanticOnly) refreshSavedProjections(client);
  return invalidateSavedReads(
    client,
    (query) =>
      query.queryKey[0] === "readiness" ||
      (!semanticOnly && isReferenceQuery(query) && !isSavedProjection(query)),
  );
}

export async function retireReferenceQueries(client: QueryClient, generation?: string) {
  const retiring = new Map(
    client
      .getQueryCache()
      .findAll({
        predicate: (query) =>
          isReferenceQuery(query) &&
          !isSavedProjection(query) &&
          (generation === undefined || query.meta?.referenceGeneration === generation),
      })
      .map((query) => [query, query.state.dataUpdateCount]),
  );
  const filters = {
    predicate: (query: Query) => retiring.get(query) === query.state.dataUpdateCount,
  };
  const cancellation = client.cancelQueries(filters);
  refreshSavedProjections(client);
  await cancellation;
  client.removeQueries({
    predicate: (query) =>
      filters.predicate(query) && query.state.fetchStatus === "idle",
  });
}

export function isArtifactGenerationChanged(error: unknown): boolean {
  return (
    error instanceof AtlasApiError &&
    error.appError?.code === "artifact_generation_changed"
  );
}

export function boundReferenceMeta(generation: string | undefined | null) {
  return { ...referenceQueryMeta, referenceGeneration: generation };
}

const rejectedGenerationsKey = ["rejected-reference-generations"];
type RejectedGeneration = { generation: string; error: Error };

export function rejectedReferenceGeneration(client: QueryClient, generation: string) {
  return client
    .getQueryData<RejectedGeneration[]>(rejectedGenerationsKey)
    ?.find((entry) => entry.generation === generation)?.error;
}

export function useRejectedReferenceGeneration(generation: string | undefined) {
  return useQuery({
    queryKey: rejectedGenerationsKey,
    gcTime: Infinity,
    enabled: false,
    select: (entries: RejectedGeneration[]) =>
      entries.find((entry) => entry.generation === generation)?.error,
  }).data;
}

export function rejectReferenceGeneration(
  client: QueryClient,
  error: unknown,
  query: Query<unknown, unknown>,
) {
  if (!(error instanceof AtlasApiError) || !isArtifactGenerationChanged(error)) return;
  const details = error.appError?.details;
  const expected =
    details && typeof details === "object" && "expected_artifact_generation" in details
      ? details.expected_artifact_generation
      : undefined;
  const generation =
    typeof expected === "string" ? expected : query.meta?.referenceGeneration;
  if (typeof generation !== "string" || rejectedReferenceGeneration(client, generation))
    return;
  const prior = client.getQueryData<RejectedGeneration[]>(rejectedGenerationsKey) ?? [];
  const current = client.getQueryData<{ artifact_generation?: string }>([
    "readiness",
  ])?.artifact_generation;
  const currentRejection = prior.find((entry) => entry.generation === current);
  const history = prior.filter((entry) => entry !== currentRejection);
  client
    .getQueryCache()
    .build<RejectedGeneration[]>(client, {
      queryKey: rejectedGenerationsKey,
      gcTime: Infinity,
    })
    .setData([
      { generation, error },
      ...(currentRejection ? [currentRejection] : []),
      ...history.slice(0, currentRejection ? 14 : 15),
    ]);
  // Let the failed query publish its error before canceling siblings.
  queueMicrotask(() => {
    void client.cancelQueries({
      predicate: (entry) =>
        entry !== query && entry.meta?.referenceGeneration === generation,
    });
  });
}

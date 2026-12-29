import { readEncounterReview, reviewGuards } from "./reviewSnapshot";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { queryOptions, useQuery } from "@tanstack/react-query";
import { getEncounterPersistentReview } from "../../api/atlasApi";
export function persistentReviewQuery(
  encounterRef: string,
  participantKey: string,
  revision: number,
  boundaryKey: string | null = null,
  generation: string | null = null,
) {
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey: [
      "persistent-review",
      encounterRef,
      participantKey,
      revision.toString(),
      boundaryKey,
      generation,
    ],
    // The advance preloads this revision before opening; avoid a duplicate mount read.
    staleTime: 1_000,
    retry: false,
    retryOnMount: false,
    queryFn: ({ signal, client }) =>
      readEncounterReview(client, encounterRef, revision, generation, () =>
        getEncounterPersistentReview(
          encounterRef,
          participantKey,
          boundaryKey,
          signal,
          reviewGuards(revision, generation),
        ),
      ),
    placeholderData: (previous, query) =>
      query?.queryKey[1] === encounterRef &&
      query.queryKey[2] === participantKey &&
      query.queryKey[4] === boundaryKey &&
      query.queryKey[5] === generation
        ? previous
        : undefined,
  });
}

export function usePersistentReview(
  encounterRef: string,
  participantKey: string,
  revision: number,
  boundaryKey: string | null = null,
  generation: string | null = null,
) {
  return useQuery(
    persistentReviewQuery(
      encounterRef,
      participantKey,
      revision,
      boundaryKey,
      generation,
    ),
  );
}

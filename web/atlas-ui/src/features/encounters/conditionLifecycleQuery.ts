import { readEncounterReview, reviewGuards } from "./reviewSnapshot";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { queryOptions } from "@tanstack/react-query";
import { getEncounterConditionLifecycleActions } from "../../api/atlasApi";

export function conditionLifecycleQuery(
  encounterRef: string,
  participantKey: string,
  revision: number,
  boundaryKey: string | null,
  generation: string | null = null,
) {
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey: [
      "condition-lifecycle-actions",
      encounterRef,
      participantKey,
      revision.toString(),
      boundaryKey,
      generation,
    ],
    queryFn: ({ signal, client }) =>
      readEncounterReview(client, encounterRef, revision, generation, () =>
        getEncounterConditionLifecycleActions(
          encounterRef,
          participantKey,
          boundaryKey,
          signal,
          reviewGuards(revision, generation),
        ),
      ),
    staleTime: 1_000,
    retry: false,
    retryOnMount: false,
    placeholderData: (previous, query) =>
      query?.queryKey[1] === encounterRef &&
      query.queryKey[2] === participantKey &&
      query.queryKey[4] === boundaryKey &&
      query.queryKey[5] === generation
        ? previous
        : undefined,
  });
}

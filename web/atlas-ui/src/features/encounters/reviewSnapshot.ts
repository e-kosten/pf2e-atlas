import type { QueryClient } from "@tanstack/react-query";
import { AtlasApiError } from "../../api/apiError";
import type { EncounterDetailView } from "../../generated/atlas";
import { encounterKeys } from "../../shared/queries/savedQueries";

export function reviewGuards(revision: number, generation: string | null) {
  return {
    expected_revision: revision,
    expected_artifact_generation: generation ?? undefined,
  };
}

/** A late failure belongs to its original roster. Never refresh a new owner. */
export async function readEncounterReview<T>(
  client: QueryClient,
  key: string,
  revision: number,
  generation: string | null | undefined,
  read: () => Promise<T>,
) {
  try {
    return await read();
  } catch (error) {
    const code = error instanceof AtlasApiError && error.appError?.code;
    if (
      code === "encounter_turn_conflict" ||
      code === "artifact_generation_changed" ||
      code === "encounter_participant_not_found" ||
      code === "encounter_not_found"
    ) {
      const queryKey = encounterKeys.detail(key);
      const owner = client.getQueryData<EncounterDetailView>(queryKey);
      if (
        owner?.revision === revision &&
        (generation === undefined || (owner.artifact_generation ?? null) === generation)
      ) {
        void client.invalidateQueries(
          { queryKey, exact: true },
          { cancelRefetch: false },
        );
      }
    }
    throw error;
  }
}

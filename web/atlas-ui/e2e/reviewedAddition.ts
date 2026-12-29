import type { APIRequestContext } from "@playwright/test";
import type {
  AddEncounterRecordParticipantRequest,
  EncounterDifficultyComparison,
} from "../src/generated/atlas";

/** Seed a real roster through the same reviewed operation used by the runner. */
export async function addReviewedRecord(
  client: APIRequestContext,
  path: string,
  { data }: { data: AddEncounterRecordParticipantRequest },
) {
  const { record_ref, quantity, participant_variant, creature_scenario } = data;
  const read = await client.post(path + "/addition-context", {
    data: {
      addition: { record_ref, quantity, participant_variant, creature_scenario },
    },
  });
  if (!read.ok()) throw new Error(await read.text());
  const comparison: EncounterDifficultyComparison = await read.json();
  return client.post(path + "/participants/record", {
    data,
    params: {
      expected_revision: comparison.revision,
      expected_artifact_generation: comparison.artifact_generation,
    },
  });
}

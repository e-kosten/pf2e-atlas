import { createContext } from "react";
import { AtlasApiError } from "../../api/apiError";
import { getEmbeddedReading, getEncounterEmbeddedReading } from "../../api/atlasApi";
import type { EmbeddedReadingRequest } from "../../generated/atlas";

export type EncounterReadingBinding = {
  encounterRef: string;
  participantKey: string;
  revision: number;
};

export const EncounterContentCurrent = createContext(true);
export const ParticipantReading = createContext<EncounterReadingBinding | undefined>(
  undefined,
);

export function isEncounterReadingStale(error: unknown) {
  return (
    error instanceof AtlasApiError && error.appError?.code === "encounter_turn_conflict"
  );
}

export function readEmbeddedContent(
  request: EmbeddedReadingRequest,
  signal: AbortSignal,
  encounter?: EncounterReadingBinding,
) {
  return encounter
    ? getEncounterEmbeddedReading(
        encounter.encounterRef,
        encounter.participantKey,
        { expected_encounter_revision: encounter.revision, reading: request },
        signal,
      )
    : getEmbeddedReading(request, signal);
}

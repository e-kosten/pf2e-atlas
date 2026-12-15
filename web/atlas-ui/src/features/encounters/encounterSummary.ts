import { updateEncounter } from "../../api/atlasApi";
import type { EncounterSummaryView } from "../../generated/atlas";

export function setEncounterArchived(encounterKey: string, archived: boolean) {
  return updateEncounter(encounterKey, {
    archived: { expected: !archived, value: archived },
  });
}

export function encounterTurnText(encounter: EncounterSummaryView): string | undefined {
  const round = `Round ${encounter.round_number.toLocaleString()}`;
  if (encounter.current_turn_participant_name)
    return `${round} · ${encounter.current_turn_participant_name}’s turn`;
  return encounter.round_number > 1 ? round : undefined;
}

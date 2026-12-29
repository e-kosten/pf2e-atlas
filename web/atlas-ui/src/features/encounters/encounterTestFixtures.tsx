import { renderWithAtlas as render } from "../../test/render";
import type { ReactNode } from "react";
import type { EncounterParticipantView } from "../../generated/atlas";

export function encounterParticipant(
  overrides: Partial<EncounterParticipantView> = {},
): EncounterParticipantView {
  return {
    effective_max_hp: {
      state: overrides.max_hp === undefined ? "missing" : "value",
      value: overrides.max_hp === undefined ? null : overrides.max_hp,
      adjustment: null,
    },
    manual_trackers: [],
    knockout_options: [],
    participant_key: "actor",
    display_name: "Actor",
    participant_kind: "pc",
    revision: 1,
    hp_origin: "explicit",
    variant_origin: "explicit",
    participant_variant: "normal",
    status: "active",
    side: "pc",
    temporary_hp: 0,
    defeated: false,
    hazard_disabled: false,
    cast_unavailable_reason: null,
    hidden: false,
    track_dying: true,
    mortality: "alive",
    base_death_threshold: 4,
    persistent_damage_groups: [],
    conditions: [],
    ...overrides,
  };
}

export function renderEncounter(ui: ReactNode) {
  return render(ui);
}

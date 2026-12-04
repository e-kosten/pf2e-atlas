import type { SheetRowView, SheetStatusView } from "../../generated/atlas";
import { HitPointMeter } from "../ui/HitPointMeter";

import { ValueExplanation } from "../ui/ValueExplanation";
import { SheetFacts } from "./CharacterSheetParts";

export function CharacterStatus({
  status,
  includeHp,
  hpRow,
  acRow,
  anchorPrefix,
}: {
  status: SheetStatusView;
  includeHp: boolean;
  hpRow?: SheetRowView;
  acRow?: SheetRowView;
  anchorPrefix: string;
}) {
  const { current_hp, max_hp, temporary_hp, armor_class, shield } = status;
  const effectiveMax = max_hp?.basis === "prepared" ? max_hp.value : undefined;
  const hasHp =
    includeHp &&
    (current_hp !== undefined || max_hp !== undefined || temporary_hp !== undefined);
  if (!hasHp && !armor_class && !shield) return null;
  const acFacts = acRow && acRow.facts.length > 1 ? acRow.facts : undefined;
  const acSource =
    armor_class?.basis === "base"
      ? "Calculated from armor, Dexterity, and proficiency before situational modifiers."
      : armor_class?.basis === "imported"
        ? "AC reported by Pathbuilder."
        : undefined;

  return (
    <section className="character-status" aria-label="Status">
      {hasHp && (
        <div
          className="character-status__hp"
          id={
            hpRow?.occurrence_id ? `${anchorPrefix}-${hpRow.occurrence_id}` : undefined
          }
          tabIndex={-1}
        >
          <div className="character-status__line">
            <span>{current_hp === undefined ? "Maximum HP" : "Hit Points"}</span>
            <span className="character-status__readout">
              <strong>
                {hpRow && hpRow.facts.length > 1 ? (
                  <ValueExplanation
                    label="Show maximum HP calculation"
                    title="Maximum HP"
                    content={<SheetFacts facts={hpRow.facts} />}
                  >
                    {current_hp ?? max_hp?.value ?? "—"}
                  </ValueExplanation>
                ) : (
                  (current_hp ?? max_hp?.value ?? "—")
                )}
              </strong>
              {current_hp !== undefined && effectiveMax !== undefined && (
                <span> / {effectiveMax}</span>
              )}
              {temporary_hp !== undefined && temporary_hp > 0 && (
                <span className="character-status__temp">+{temporary_hp} temp</span>
              )}
            </span>
          </div>
          {max_hp?.basis === "base" && current_hp !== undefined && (
            <span>Base maximum {max_hp.value}</span>
          )}
          <HitPointMeter
            current={current_hp}
            maximum={effectiveMax}
            temporary={temporary_hp}
          />
        </div>
      )}
      {armor_class && (
        <div
          className="character-status__ac"
          id={
            acRow?.occurrence_id ? `${anchorPrefix}-${acRow.occurrence_id}` : undefined
          }
          tabIndex={-1}
        >
          <div className="character-status__line">
            <span>Armor Class</span>
            <strong className="character-status__readout">
              {acSource || acFacts ? (
                <ValueExplanation
                  label="Show armor class details"
                  title="Armor Class"
                  content={
                    <>
                      {acSource && <p>{acSource}</p>}
                      {acFacts && <SheetFacts facts={acFacts} />}
                    </>
                  }
                >
                  {armor_class.value}
                </ValueExplanation>
              ) : (
                armor_class.value
              )}
            </strong>
          </div>
        </div>
      )}
      {shield && (
        <div className="character-status__shield">
          <span>Shield</span>
          <strong>{shield.name}</strong>
          {(shield.current_hp !== undefined || shield.max_hp !== undefined) && (
            <>
              <span>
                {shield.current_hp ?? "—"} / {shield.max_hp ?? "—"} HP
                {shield.current_hp !== undefined &&
                  shield.broken_threshold !== undefined &&
                  shield.current_hp <= shield.broken_threshold &&
                  " · Broken"}
              </span>
              <HitPointMeter current={shield.current_hp} maximum={shield.max_hp} />
            </>
          )}
          <div className="character-status__shield-details">
            {shield.current_hp === undefined &&
              shield.max_hp === undefined &&
              shield.hardness === undefined &&
              shield.broken_threshold === undefined && (
                <span>Durability unavailable</span>
              )}

            {shield.raised !== undefined && (
              <span>{shield.raised ? "Raised" : "Lowered"}</span>
            )}
            {shield.hardness !== undefined && <span>Hardness {shield.hardness}</span>}
            {shield.broken_threshold !== undefined && (
              <span>Broken threshold {shield.broken_threshold}</span>
            )}
          </div>
        </div>
      )}
    </section>
  );
}

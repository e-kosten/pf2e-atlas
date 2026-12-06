import type { Ref } from "react";
import type { SheetRowView, SheetStatusView } from "../../generated/atlas";
import { HitPointMeter } from "../ui/HitPointMeter";
import { ValueExplanation, type ValueExplanationHandle } from "../ui/ValueExplanation";
import { SheetFacts } from "./CharacterSheetParts";

export function CharacterStatus({
  status,
  includeHp,
  hpRow,
  acRow,
  anchorPrefix,
  movementDetails,
  highlightedNote,
}: {
  status: SheetStatusView;
  includeHp: boolean;
  hpRow?: SheetRowView;
  acRow?: SheetRowView;
  anchorPrefix: string;
  movementDetails: Ref<ValueExplanationHandle>;
  highlightedNote?: string;
}) {
  const { current_hp, max_hp, temporary_hp, armor_class, shield } = status;
  const movement = status.movement ?? [];
  const speed = movement.find((row) => row.label === "Speed");
  const movementNotes = movement.filter((row) => row !== speed);
  const effectiveMax = max_hp?.basis === "prepared" ? max_hp.value : undefined;
  const hasHp =
    includeHp &&
    (current_hp !== undefined || max_hp !== undefined || temporary_hp !== undefined);
  const hasMetrics = hasHp || armor_class || movement.length > 0;
  if (!hasMetrics && !shield) return null;

  const acFacts = acRow && acRow.facts.length > 1 ? acRow.facts : undefined;
  const acSource =
    armor_class?.basis === "base"
      ? "Calculated from armor, Dexterity, and proficiency before situational modifiers."
      : armor_class?.basis === "imported"
        ? "AC reported by Pathbuilder."
        : undefined;
  const hasShieldDurability =
    shield &&
    (shield.current_hp !== undefined ||
      shield.max_hp !== undefined ||
      shield.hardness !== undefined ||
      shield.broken_threshold !== undefined);

  return (
    <section className="character-status" aria-label="Status">
      {hasMetrics && (
        <div className="character-status__metrics">
          {hasHp && (
            <div
              className="character-status__metric character-status__hp"
              data-character-row
              id={
                hpRow?.occurrence_id
                  ? `${anchorPrefix}-${hpRow.occurrence_id}`
                  : undefined
              }
              tabIndex={-1}
            >
              <div className="character-status__line">
                <span>{current_hp === undefined ? "Max HP" : "HP"}</span>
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
                <span className="character-secondary">Base maximum {max_hp.value}</span>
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
              className="character-status__metric character-status__line"
              data-character-row
              id={
                acRow?.occurrence_id
                  ? `${anchorPrefix}-${acRow.occurrence_id}`
                  : undefined
              }
              tabIndex={-1}
            >
              <span>AC</span>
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
          )}
          {movement.length > 0 && (
            <div
              className="character-status__metric character-status__line"
              data-character-row
              id={`${anchorPrefix}-movement`}
              tabIndex={-1}
            >
              {speed?.summary_value && <span>Speed</span>}
              <strong
                className="character-status__readout"
                id={
                  speed?.occurrence_id
                    ? `${anchorPrefix}-${speed.occurrence_id}`
                    : undefined
                }
                tabIndex={-1}
              >
                <ValueExplanation
                  ref={movementDetails}
                  label="Show movement details"
                  title="Movement"
                  content={
                    <div className="character-status__movement-detail">
                      {speed && <SheetFacts facts={speed.facts} />}
                      {movementNotes.map((note) => (
                        <div
                          key={note.occurrence_id}
                          id={`${anchorPrefix}-${note.occurrence_id}`}
                          tabIndex={-1}
                          data-character-find-hit={
                            highlightedNote === note.occurrence_id ? "" : undefined
                          }
                        >
                          <strong>{note.label}</strong>
                          {note.summary_value && <p>{note.summary_value}</p>}
                          <SheetFacts facts={note.facts} />
                        </div>
                      ))}
                    </div>
                  }
                >
                  {speed?.summary_value ?? "Movement"}
                </ValueExplanation>
              </strong>
            </div>
          )}
        </div>
      )}
      {shield && (
        <div className="character-status__shield">
          <div className="character-status__line">
            <span>Shield</span>
            <strong>{shield.name}</strong>
          </div>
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
            {!hasShieldDurability && <span>Durability unavailable</span>}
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

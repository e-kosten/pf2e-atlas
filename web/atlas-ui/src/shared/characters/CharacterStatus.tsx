import type {
  CharacterSheetView,
  SheetRowView,
  SheetStatusView,
} from "../../generated/atlas";
import { HitPointMeter } from "../ui/HitPointMeter";
import { ValueExplanation } from "../ui/ValueExplanation";
import { findHit, SheetFacts } from "./CharacterSheetParts";

type StatusEntry = {
  id: "status-hp" | "status-ac" | "status-speed";
  label: string;
  searchable: string;
  row?: SheetRowView;
};

const hpTerms = "HP Hit Points";
const maximumHpTerms = "Max Maximum";
const acTerms = "AC Armor Class";

export function visibleCharacterStatus(
  sheet: CharacterSheetView | undefined,
  includeHp: boolean,
) {
  const entries: StatusEntry[] = [];
  const displacedRows = new Set<SheetRowView>();
  const checksAliases = new Map<SheetRowView, string>();
  if (!sheet) return { entries, displacedRows, checksAliases };

  const { current_hp, max_hp, temporary_hp, armor_class, movement } = sheet.status;
  const defenses = sheet.sections
    .find((section) => section.kind === "stats")
    ?.groups.find((group) => group.kind === "defenses")?.rows;
  const hpRow = defenses?.find((row) => row.kind === "maximum_hit_points");
  const acRow = defenses?.find((row) => row.kind === "armor_class");
  if (hpRow) {
    if (max_hp !== undefined) displacedRows.add(hpRow);
    else checksAliases.set(hpRow, `${hpTerms} ${maximumHpTerms}`);
  }
  if (acRow) {
    if (armor_class) displacedRows.add(acRow);
    else checksAliases.set(acRow, acTerms);
  }

  if (
    includeHp &&
    (current_hp !== undefined || max_hp !== undefined || temporary_hp !== undefined)
  ) {
    const label = current_hp === undefined && max_hp !== undefined ? "Max HP" : "HP";
    entries.push({
      id: "status-hp",
      label,
      searchable: [
        hpTerms,
        current_hp,
        max_hp && `${maximumHpTerms} ${max_hp.value}`,
        temporary_hp && `Temporary ${temporary_hp}`,
      ].join(" "),
      row: max_hp ? hpRow : undefined,
    });
  }
  if (armor_class) {
    entries.push({
      id: "status-ac",
      label: "AC",
      searchable: `${acTerms} ${armor_class.value}`,
      row: acRow,
    });
  }
  const speed = movement?.[0];
  if (speed) {
    entries.push({
      id: "status-speed",
      label: speed.summary_value ? "Speed" : "Movement",
      searchable: [
        "Speed Movement",
        speed.summary_value,
        ...speed.facts.map(
          (fact) => `${fact.label} ${fact.display_value ?? fact.value}`,
        ),
      ].join(" "),
      row: speed,
    });
  }
  return { entries, displacedRows, checksAliases };
}

export function CharacterStatus({
  status,
  entries,
  anchorPrefix,
  highlightedRowId,
}: {
  status: SheetStatusView;
  entries: StatusEntry[];
  anchorPrefix: string;
  highlightedRowId?: string;
}) {
  const { current_hp, max_hp, temporary_hp, armor_class, shield } = status;
  const hp = entries.find((entry) => entry.id === "status-hp");
  const ac = entries.find((entry) => entry.id === "status-ac");
  const speed = entries.find((entry) => entry.id === "status-speed");
  const hpRow = hp?.row;
  const acRow = ac?.row;
  const effectiveMax = max_hp?.basis === "prepared" ? max_hp.value : undefined;
  if (!entries.length && !shield) return null;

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
      {entries.length > 0 && (
        <div className="character-status__metrics">
          {hp && (
            <div
              className="character-status__metric character-status__hp"
              id={`${anchorPrefix}-${hp.id}`}
              data-character-find-hit={findHit(highlightedRowId, hp.id)}
              tabIndex={-1}
            >
              <div className="character-status__line">
                <span>{hp.label}</span>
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
          {ac && armor_class && (
            <div
              className="character-status__metric character-status__line"
              id={`${anchorPrefix}-${ac.id}`}
              data-character-find-hit={findHit(highlightedRowId, ac.id)}
              tabIndex={-1}
            >
              <span>{ac.label}</span>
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
          {speed?.row && (
            <div
              className="character-status__metric character-status__line"
              id={`${anchorPrefix}-${speed.id}`}
              data-character-find-hit={findHit(highlightedRowId, speed.id)}
              tabIndex={-1}
            >
              <span>{speed.label}</span>
              {speed.row.summary_value ? (
                <strong className="character-status__readout">
                  <ValueExplanation
                    label="Show movement details"
                    title="Movement"
                    content={<SheetFacts facts={speed.row.facts} />}
                  >
                    {speed.row.summary_value}
                  </ValueExplanation>
                </strong>
              ) : (
                <SheetFacts facts={speed.row.facts} />
              )}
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

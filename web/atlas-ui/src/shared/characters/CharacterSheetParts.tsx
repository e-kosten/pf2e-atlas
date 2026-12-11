import { Button } from "antd";
import { Link2 } from "lucide-react";
import type {
  SheetFactView,
  SheetGroupView,
  SheetRowView,
  SheetSectionKind,
} from "../../generated/atlas";
import { ActionCost } from "../records/ActionCost";
import { ReferenceHelpLink } from "../records/ReferenceHelp";
import { rootNavigation } from "../records/useReferenceReading";
import { CalculationTable } from "../ui/tables/CalculationTable";

export const characterSectionLabels: Record<SheetSectionKind, string> = {
  actions: "Actions",
  stats: "Checks",
  profile: "Profile",
  progression: "Progression",
  magic: "Magic",
  inventory: "Inventory",
  companions: "Companions",
  proficiencies: "Proficiencies",
};

export type SheetPresentation = {
  links: Map<string, string | undefined>;
  generation?: string;
  anchorPrefix: string;
  highlightedRowId?: string;
  onRuleTarget?: (target: RuleLinkTarget) => void;
};

export type RuleLinkTarget = {
  abilityKey: string;
  opener: HTMLElement;
  anchorId?: string;
};

export function findHit(selected: string | undefined, rowId: string | undefined) {
  return rowId && selected === rowId ? "" : undefined;
}

export function castingDetailRow(row: SheetRowView) {
  return ["Key ability", "Casting attribute", "Ability bonus", "Item bonus"].includes(
    row.label,
  );
}

export function castingStatEntries(group: SheetGroupView) {
  return (
    [
      { label: "Spell attack", kind: "attack", stat: group.casting_statistics?.attack },
      { label: "Spell DC", kind: "dc", stat: group.casting_statistics?.dc },
    ] as const
  ).flatMap((entry) => (entry.stat ? [{ ...entry, stat: entry.stat }] : []));
}

export function castingDetailsId(group: SheetGroupView, index: number) {
  return (
    group.casting_statistics?.attack?.occurrence_id ??
    group.casting_statistics?.dc?.occurrence_id ??
    `casting-details-${index}`
  );
}

export function castingStatValue(kind: "attack" | "dc", value: number) {
  return kind === "attack" && value >= 0 ? `+${value}` : String(value);
}

export function focusCastingSource(groups: SheetGroupView[], index: number) {
  function source(group: SheetGroupView) {
    return (
      group.rows.find((row) => row.navigation)?.label ??
      group.rows.find((row) => row.label === "Tradition")?.summary_value ??
      "Casting source"
    );
  }
  const label = source(groups[index]);
  const matches = groups.flatMap((group, at) =>
    group.casting_mode === "focus" && source(group) === label ? [at] : [],
  );
  return matches.length > 1 ? `${label} (${matches.indexOf(index) + 1})` : label;
}

export function SheetLabel({
  row,
  links,
  generation,
  anchorPrefix,
  onRuleTarget,
}: SheetPresentation & { row: SheetRowView }) {
  const recordKey = row.summary_help
    ? undefined
    : row.ability_key
      ? links.get(row.ability_key)
      : row.record_key;
  const anchorId = row.occurrence_id
    ? `${anchorPrefix}-${row.occurrence_id}`
    : undefined;
  const label = (
    <ReferenceHelpLink
      help={
        row.navigation
          ? {
              definition_key: null,
              destination: { kind: "record", navigation: row.navigation },
            }
          : recordKey
            ? {
                definition_key: null,
                destination: { kind: "record", navigation: rootNavigation(recordKey) },
              }
            : null
      }
      generation={generation}
    >
      {row.label}
    </ReferenceHelpLink>
  );
  return (
    <>
      {anchorId ? (
        <span id={anchorId} tabIndex={-1}>
          {label}
        </span>
      ) : (
        label
      )}
      {row.action_cost && (
        <ActionCost fact={{ state: "value", value: row.action_cost }} omitPassive />
      )}
      {onRuleTarget &&
        row.ability_key &&
        !recordKey &&
        !row.navigation &&
        !row.summary_help && (
          <Button
            className="character-sheet__rule-target"
            aria-label={`Find rule for ${row.label}`}
            size="small"
            type="text"
            icon={<Link2 size={14} />}
            onClick={(event) =>
              onRuleTarget({
                abilityKey: row.ability_key!,
                opener: event.currentTarget,
                anchorId,
              })
            }
          />
        )}
    </>
  );
}

export function SheetFacts({
  facts,
  className = "",
  onReferenceOpen,
  onReferenceReturn,
}: {
  facts: SheetFactView[];
  className?: string;
  onReferenceOpen?: () => void;
  onReferenceReturn?: (origin: HTMLElement) => void;
}) {
  if (!facts.length) return null;
  return (
    <dl className={`character-sheet__values ${className}`}>
      {facts.map((fact, index) => (
        <div key={`${fact.label}-${index}`} data-fact-role={fact.role}>
          <dt>{fact.label}</dt>{" "}
          <dd>
            {fact.navigation ? (
              <ReferenceHelpLink
                help={{
                  definition_key: null,
                  destination: { kind: "record", navigation: fact.navigation.target },
                }}
                generation={fact.navigation.artifact_generation}
                handoff={
                  onReferenceReturn &&
                  ((origin, start) => {
                    onReferenceOpen?.();
                    start((reason) => {
                      if (reason === "return") onReferenceReturn(origin);
                    });
                  })
                }
              >
                {fact.display_value ?? fact.value}
              </ReferenceHelpLink>
            ) : (
              (fact.display_value ?? fact.value)
            )}
            {fact.role === "sentence" && "."}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export function SkillBreakdown({
  row,
  onReferenceOpen,
  onReferenceReturn,
}: {
  row: SheetRowView;
  onReferenceOpen: () => void;
  onReferenceReturn: (origin: HTMLElement) => void;
}) {
  const ranks = row.facts.filter(
    (fact) => fact.role === "rank" || fact.role === "recorded_rank",
  );
  const notes = row.facts.filter(
    (fact) => fact.role === "state" || fact.role === "sentence",
  );
  const rows = row.facts.flatMap((fact, index) => {
    if (
      fact.role === "rank" ||
      fact.role === "recorded_rank" ||
      fact.role === "state" ||
      fact.role === "sentence" ||
      fact.role === "base_modifier"
    ) {
      return [];
    }
    return [
      {
        key: `${fact.label}-${index}`,
        label: fact.label,
        value: fact.display_value ?? fact.value,
        note: fact.note,
        total: fact.role === "primary",
      },
    ];
  });

  return (
    <div className="character-sheet__skill-breakdown">
      <SheetFacts facts={ranks} />
      {rows.length > 0 && (
        <CalculationTable
          label={`${row.label} calculation`}
          rowLabel="Source"
          valueLabel="Modifier"
          rows={rows}
        />
      )}
      <SheetFacts
        facts={notes}
        className="character-sheet__skill-notes"
        onReferenceOpen={onReferenceOpen}
        onReferenceReturn={onReferenceReturn}
      />
    </div>
  );
}

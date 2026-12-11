import { Button, Input } from "antd";
import { Search } from "lucide-react";
import { useState } from "react";
import type {
  CharacterSheetView,
  SheetGroupView,
  SheetRowView,
  SheetSectionKind,
} from "../../generated/atlas";

import type { visibleCharacterStatus } from "./CharacterStatus";

import {
  castingDetailRow,
  castingDetailsId,
  castingStatEntries,
  castingStatValue,
  focusCastingSource,
} from "./CharacterSheetParts";

export type CharacterFindMatch = {
  section: SheetSectionKind | "status";
  label: string;
  context?: string;
  rowId: string;
  resultId: string;
  searchable?: string;
  spellView?: { groupKey: string; list: "known" | "prepared" };
};

export const sheetGroupKey = (label: string, index: number) => `${label}-${index}`;

export function spellRowId(
  group: string,
  rank: number,
  list: "known" | "prepared",
  index: number,
) {
  return `spell-${group}-${rank}-${list}-${index}`;
}

function rowMatch(
  row: SheetRowView,
  section: CharacterFindMatch["section"],
  group: SheetGroupView,
  context: string,
  aliases?: string,
): CharacterFindMatch | undefined {
  if (!row.occurrence_id) return undefined;
  const choices = row.facts
    .filter((fact) => fact.role === "choice")
    .map((fact) => fact.value);
  const proficiencyCategory =
    section === "proficiencies"
      ? row.facts.find((fact) => fact.role === "category")?.value
      : undefined;
  const contextValues = proficiencyCategory ? [proficiencyCategory] : choices;
  const focusPool = group.kind === "focus_pool";
  const recordedRank =
    group.casting_mode && row.label === "Proficiency" && !group.casting_statistics;
  const label = focusPool
    ? "Focus pool"
    : row.kind === "container_metadata"
      ? group.label
      : contextValues.length
        ? `${row.label} (${contextValues.join(", ")})`
        : recordedRank
          ? "Reported proficiency"
          : row.label;
  return {
    section,
    label,
    context: focusPool ? undefined : context,
    rowId: row.occurrence_id,
    resultId: row.occurrence_id,
    searchable: [
      aliases,
      recordedRank && "Recorded rank",
      focusPool && row.label,
      focusPool && group.label,
      row.summary_value,
      row.granted_by?.label,
      row.equipment_summary?.identity,
      row.equipment_summary?.properties,
    ]
      .filter(Boolean)
      .join(" "),
  };
}

function entries(
  sheet: CharacterSheetView,
  status: ReturnType<typeof visibleCharacterStatus>,
): CharacterFindMatch[] {
  const matches: CharacterFindMatch[] = status.entries.map((entry) => ({
    section: "status",
    rowId: entry.id,
    resultId: entry.id,
    label: entry.label,
    searchable: entry.searchable,
  }));
  for (const section of sheet.sections) {
    for (const [groupIndex, group] of section.groups.entries()) {
      const groupKey = sheetGroupKey(group.label, groupIndex);
      const castingContext =
        group.casting_mode === "focus"
          ? `Focus spells · ${focusCastingSource(section.groups, groupIndex)}`
          : group.label;
      for (const row of group.rows) {
        if (status.displacedRows.has(row)) continue;
        const match = rowMatch(
          row,
          section.kind,
          group,
          castingContext,
          status.checksAliases.get(row),
        );
        if (!match) continue;
        if (
          group.casting_mode &&
          row.summary_value !== undefined &&
          castingDetailRow(row)
        ) {
          if (row.label === "Item bonus" && row.summary_value === "+0") continue;
          match.rowId = castingDetailsId(group, groupIndex);
        }
        matches.push(match);
      }
      for (const { kind, label, stat } of castingStatEntries(group)) {
        matches.push({
          section: section.kind,
          label,
          context: castingContext,
          rowId: stat.occurrence_id,
          resultId: stat.occurrence_id,
          searchable: castingStatValue(kind, stat.total.value),
        });
      }
      for (const [rankIndex, rank] of (group.spell_ranks ?? []).entries()) {
        for (const list of ["known", "prepared"] as const) {
          for (const [index, spell] of rank[list].entries()) {
            const rowId = spellRowId(groupKey, rankIndex, list, index);
            const context = [
              castingContext,
              (group.casting_mode !== "focus" || rank.label !== "Focus spells") &&
                rank.label,
              list === "prepared" && "Prepared",
              spell.expended && "Expended",
            ].filter(Boolean);
            for (let occurrence = 1; occurrence <= spell.count; occurrence++) {
              const details =
                spell.count > 1
                  ? [...context, `${occurrence} of ${spell.count}`]
                  : context;
              matches.push({
                section: section.kind,
                label: spell.label,
                context: details.join(" · "),
                rowId,
                resultId: `${rowId}-${occurrence}`,
                spellView: { groupKey, list },
              });
            }
          }
        }
      }
    }
  }
  return matches;
}

export function CharacterFind({
  sheet,
  sectionLabels,
  status,
  inputId,
  resetOnSheetChange,
  onMatch,
  compact = false,
}: {
  sheet: CharacterSheetView;
  sectionLabels: Record<SheetSectionKind, string>;
  status: ReturnType<typeof visibleCharacterStatus>;
  inputId: string;
  resetOnSheetChange: boolean;
  onMatch: (match: CharacterFindMatch) => void;
  compact?: boolean;
}) {
  const draft = resetOnSheetChange ? sheet : undefined;
  const [search, setSearch] = useState({ draft, query: "" });
  if (search.draft !== draft) setSearch({ draft, query: "" });
  const query = search.draft === draft ? search.query : "";
  const setQuery = (next: string) => setSearch({ draft, query: next });
  const words = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  const sectionName = (section: CharacterFindMatch["section"]) =>
    section === "status" ? "Status" : sectionLabels[section];
  const matches = words.length
    ? entries(sheet, status).filter((entry) => {
        const searchable = [
          entry.label,
          sectionName(entry.section),
          entry.context,
          entry.searchable,
        ]
          .join(" ")
          .toLocaleLowerCase();
        return words.every((word) => searchable.includes(word));
      })
    : [];
  const choose = (match: CharacterFindMatch) => {
    onMatch(match);
    setQuery("");
  };
  return (
    <div className="character-find">
      <label htmlFor={inputId} className="sr-only">
        Find in character
      </label>
      <Input
        id={inputId}
        prefix={<Search size={16} aria-hidden />}
        placeholder={compact ? "Find in sheet" : "Find in character"}
        value={query}
        allowClear
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        onChange={(event) => setQuery(event.currentTarget.value)}
        onPressEnter={(event) => {
          if (!matches[0]) return;
          event.preventDefault();
          choose(matches[0]);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape" && query) {
            event.stopPropagation();
            setQuery("");
          }
        }}
      />
      {words.length > 0 && (
        <div className="character-find__results">
          <div role="status" className={matches.length ? "sr-only" : undefined}>
            {matches.length === 0 ? "No matches" : `${matches.length} matches`}
          </div>
          {matches.length > 0 && (
            <ul aria-label="Character search results">
              {matches.map((match) => (
                <li key={match.resultId}>
                  <Button type="text" onClick={() => choose(match)}>
                    <strong>{match.label}</strong>
                    <small>
                      {sectionName(match.section)}
                      {match.context && ` · ${match.context}`}
                    </small>
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </div>
  );
}

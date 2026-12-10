import { Fragment } from "react";
import { Segmented } from "antd";
import type { SheetSpellRankView } from "../../generated/atlas";
import { ReferenceHelpLink } from "../records/ReferenceHelp";
import { SpellListRow } from "../records/SpellListRow";
import { rootNavigation } from "../records/useReferenceReading";
import { spellRowId } from "./CharacterFind";
import { findHit, type SheetPresentation } from "./CharacterSheetParts";

export type SpellList = "known" | "prepared";

export function CharacterSpellRanks({
  ranks,
  links,
  generation,
  anchorPrefix,
  highlightedRowId,
  groupKey,
  list,
  onListChange,
}: SheetPresentation & {
  ranks: SheetSpellRankView[];
  groupKey: string;
  list?: SpellList;
  onListChange: (list: SpellList) => void;
}) {
  const hasPreparations = ranks.some((rank) => rank.prepared.length > 0);
  const hasKnown = ranks.some((rank) => rank.known.length);
  const preparedOnly = hasPreparations && !hasKnown;
  const selected =
    hasPreparations && (preparedOnly || list !== "known") ? "prepared" : "known";

  function renderRanks() {
    return (
      <div className="character-magic__ranks">
        {ranks.map((rank, index) => {
          const spells = rank[selected];
          const { slots, remaining_slots: remaining } = rank;
          const slotCount = slots ?? remaining;
          if (!spells.length && slotCount === undefined) return null;
          return (
            <SpellListRow
              key={`${rank.label}-${index}`}
              label={
                <>
                  {rank.label}
                  {slotCount !== undefined && (
                    <span className="character-magic__slots">
                      {" "}
                      {slotCount} {slotCount === 1 ? "slot" : "slots"}
                      {remaining !== undefined &&
                        (slots === undefined
                          ? " available"
                          : ` · ${remaining} available`)}
                    </span>
                  )}
                </>
              }
            >
              {spells.map((spell, i) => {
                const key = spell.ability_key && links.get(spell.ability_key);
                const navigation =
                  spell.navigation ?? (key ? rootNavigation(key) : null);
                const rowId = spellRowId(groupKey, index, selected, i);
                return (
                  <Fragment key={rowId}>
                    {i > 0 && ", "}
                    <span
                      id={`${anchorPrefix}-${rowId}`}
                      data-character-find-hit={findHit(highlightedRowId, rowId)}
                      tabIndex={-1}
                    >
                      <ReferenceHelpLink
                        help={
                          navigation
                            ? {
                                definition_key: null,
                                destination: {
                                  kind: "record",
                                  navigation,
                                },
                              }
                            : null
                        }
                        generation={generation}
                      >
                        {spell.label}
                      </ReferenceHelpLink>
                      {spell.count > 1 && ` ×${spell.count}`}
                      {spell.expended && (
                        <span className="character-secondary"> (expended)</span>
                      )}
                    </span>
                  </Fragment>
                );
              })}
            </SpellListRow>
          );
        })}
      </div>
    );
  }

  return (
    <>
      {preparedOnly && (
        <h4 className="character-magic__prepared-label">Prepared spells</h4>
      )}
      {hasPreparations && hasKnown && (
        <Segmented
          aria-label="Spell list"
          className="character-magic__views"
          options={[
            { label: "Prepared spells", value: "prepared" },
            { label: "Known spells", value: "known" },
          ]}
          value={selected}
          onChange={onListChange}
        />
      )}
      {renderRanks()}
    </>
  );
}

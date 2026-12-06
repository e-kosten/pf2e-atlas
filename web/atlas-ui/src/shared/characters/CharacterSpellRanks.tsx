import { Fragment } from "react";
import { Collapse } from "antd";
import type { SheetSpellRankView } from "../../generated/atlas";
import { ReferenceHelpLink } from "../records/ReferenceHelp";
import { SpellListRow } from "../records/SpellListRow";
import { rootNavigation } from "../records/useReferenceReading";
import { spellRowId } from "./CharacterFind";
import { findHit, type SheetPresentation } from "./CharacterSheetParts";

export function CharacterSpellRanks({
  ranks,
  links,
  generation,
  anchorPrefix,
  highlightedRowId,
  groupKey,
  open,
  onOpenChange,
}: SheetPresentation & {
  ranks: SheetSpellRankView[];
  groupKey: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const hasPreparations = ranks.some((rank) => rank.prepared.length > 0);
  const preparedOnly = hasPreparations && !ranks.some((rank) => rank.known.length);

  function renderRanks(list: "known" | "prepared", showSlots: boolean) {
    return (
      <div className="character-magic__ranks">
        {ranks.map((rank, index) => {
          const spells = rank[list];
          const slots = showSlots ? rank.slots : undefined;
          const remaining = showSlots ? rank.remaining_slots : undefined;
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
                const rowId = spellRowId(groupKey, index, list, i);
                return (
                  <Fragment key={rowId}>
                    {i > 0 && ", "}
                    <span
                      id={anchorPrefix ? `${anchorPrefix}-${rowId}` : undefined}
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
      {renderRanks(preparedOnly ? "prepared" : "known", true)}
      {!preparedOnly && hasPreparations && (
        <Collapse
          className="character-magic__prepared"
          size="small"
          activeKey={open ? ["prepared"] : []}
          onChange={(keys) => onOpenChange(keys.includes("prepared"))}
          items={[
            {
              key: "prepared",
              label: "Prepared spells",
              children: renderRanks("prepared", false),
            },
          ]}
        />
      )}
    </>
  );
}

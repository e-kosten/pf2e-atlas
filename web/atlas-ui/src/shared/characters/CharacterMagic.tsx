import type { SheetFactView, SheetGroupView } from "../../generated/atlas";
import { ValueExplanation } from "../ui/ValueExplanation";
import { sheetGroupKey } from "./CharacterFind";
import { CharacterSectionLink } from "./CharacterSectionLink";
import {
  castingDetailRow,
  castingDetailsId,
  castingStatEntries,
  castingStatValue,
  findHit,
  focusCastingSource,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";
import { CharacterSpellRanks, type SpellList } from "./CharacterSpellRanks";

const castingContextOrder = new Map([
  ["Tradition", 0],
  ["Casting type", 1],
  ["Proficiency", 2],
]);

type CasterGroup = { group: SheetGroupView; key: string; index: number };
export function CharacterMagic({
  groups,
  views,
  selectView,
  ...presentation
}: SheetPresentation & {
  groups: SheetGroupView[];
  views: Map<string, SpellList>;
  selectView: (key: string, list: SpellList) => void;
}) {
  const casters = groups
    .map((group, index) => ({ group, key: sheetGroupKey(group.label, index), index }))
    .filter(
      ({ group }) =>
        group.kind !== "focus_pool" &&
        (group.rows.length > 0 || group.spell_ranks?.length),
    );
  const focus = casters.filter(({ group }) => group.casting_mode === "focus");
  const innate = casters.filter(({ group }) => group.casting_mode === "innate");
  const pooled = casters.filter(
    (entry) => !focus.includes(entry) && !innate.includes(entry),
  );
  const focusPool = groups.find((group) => group.kind === "focus_pool");
  const focusId = `${presentation.anchorPrefix}-focus-spells`;
  const innateId = `${presentation.anchorPrefix}-innate-spells`;

  function renderCaster(
    { group, key, index }: CasterGroup,
    title: string,
    secondary = false,
  ) {
    const Heading = secondary ? "h4" : "h3";
    const linkedEntry = group.rows.find(
      (row) => row.navigation && row.summary_value === undefined,
    );
    return (
      <div key={key} className="character-magic__caster">
        {(title || linkedEntry) && (
          <Heading
            data-character-find-hit={findHit(
              presentation.highlightedRowId,
              linkedEntry?.occurrence_id,
            )}
          >
            {linkedEntry ? (
              <SheetLabel
                row={{ ...linkedEntry, label: title || "Casting entry" }}
                {...presentation}
              />
            ) : (
              title
            )}
          </Heading>
        )}
        <CastingReadouts group={group} index={index} {...presentation} />
        {group.spell_ranks?.length ? (
          <CharacterSpellRanks
            {...presentation}
            ranks={group.spell_ranks}
            groupKey={key}
            list={views.get(key)}
            onListChange={(list) => selectView(key, list)}
            focusGroup={group.casting_mode === "focus"}
          />
        ) : null}
      </div>
    );
  }

  const jumpFocus = focus.length > 0 && pooled.length > 0;
  const jumpInnate = innate.length > 0 && (pooled.length > 0 || focus.length > 0);
  return (
    <div className="character-sheet__groups character-sheet__groups--magic">
      {(jumpFocus || jumpInnate) && (
        <nav aria-label="Magic sections" className="character-magic__jumps">
          {jumpFocus && (
            <CharacterSectionLink targetId={focusId}>Focus spells</CharacterSectionLink>
          )}
          {jumpInnate && (
            <CharacterSectionLink targetId={innateId}>
              Innate spells
            </CharacterSectionLink>
          )}
        </nav>
      )}
      {!focus.length && focusPool && <FocusPool group={focusPool} {...presentation} />}
      {pooled.map((entry) => renderCaster(entry, entry.group.label))}
      {focus.length > 0 && (
        <section aria-labelledby={focusId} className="character-magic__section">
          <h3 id={focusId} tabIndex={-1}>
            Focus spells
          </h3>
          {focusPool && <FocusPool group={focusPool} {...presentation} />}
          {focus.map((entry) =>
            renderCaster(
              entry,
              focus.length > 1 ? focusCastingSource(groups, entry.index) : "",
              true,
            ),
          )}
        </section>
      )}
      {innate.length > 0 && (
        <section aria-labelledby={innateId} className="character-magic__section">
          <h3 id={innateId} tabIndex={-1}>
            Innate spells
          </h3>
          {innate.map((entry) =>
            renderCaster(
              entry,
              entry.group.label === "Innate spells" ? "" : entry.group.label,
              true,
            ),
          )}
        </section>
      )}
    </div>
  );
}

function CastingReadouts({
  group,
  index,
  anchorPrefix,
  highlightedRowId,
}: Pick<SheetPresentation, "anchorPrefix" | "highlightedRowId"> & {
  group: SheetGroupView;
  index: number;
}) {
  const entries = castingStatEntries(group);
  const summaries = group.rows.filter((row) => row.summary_value !== undefined);
  const context = summaries
    .filter((row) => !castingDetailRow(row))
    .sort(
      (a, b) =>
        (castingContextOrder.get(a.label) ?? castingContextOrder.size) -
        (castingContextOrder.get(b.label) ?? castingContextOrder.size),
    );
  const detailsId = castingDetailsId(group, index);
  const itemBonus = summaries.find((row) => row.label === "Item bonus")?.summary_value;
  const unappliedBonus = itemBonus && itemBonus !== "+0" ? itemBonus : undefined;
  const reportedDetails: SheetFactView[] = summaries.flatMap((row) =>
    castingDetailRow(row) &&
    row.label !== "Item bonus" &&
    row.summary_value !== undefined
      ? [{ label: row.label, value: row.summary_value }]
      : [],
  );
  const sourceFacts = group.rows.flatMap((row) => row.facts);
  const partialDetails =
    !entries.length &&
    (reportedDetails.length > 0 ||
      unappliedBonus !== undefined ||
      (group.casting_mode !== undefined && group.casting_mode !== "other"));
  return (
    <>
      {entries.length > 0 && (
        <dl className="character-magic__stats">
          {entries.map(({ kind, label, stat }) => {
            return (
              <div
                key={kind}
                data-character-find-hit={findHit(highlightedRowId, stat.occurrence_id)}
              >
                <dt>{label}</dt>
                <dd>
                  <ValueExplanation
                    label={`${label} breakdown`}
                    title={label}
                    triggerId={`${anchorPrefix}-${stat.occurrence_id}`}
                    content={
                      <CastingBreakdown
                        facts={stat.facts}
                        unappliedBonus={unappliedBonus}
                      />
                    }
                  >
                    {castingStatValue(kind, stat.total.value)}
                  </ValueExplanation>
                </dd>
              </div>
            );
          })}
        </dl>
      )}
      {(context.length > 0 || partialDetails) && (
        <div className="character-magic__context">
          {context.map((row) => {
            const reportedRank = row.label === "Proficiency" && !entries.length;
            const visibleLabel = !["Tradition", "Casting type", "Proficiency"].includes(
              row.label,
            );
            return (
              <span
                key={row.occurrence_id ?? row.label}
                id={
                  row.occurrence_id ? `${anchorPrefix}-${row.occurrence_id}` : undefined
                }
                data-character-find-hit={findHit(highlightedRowId, row.occurrence_id)}
                tabIndex={-1}
              >
                <span className={visibleLabel ? undefined : "sr-only"}>
                  {reportedRank ? "Reported proficiency" : row.label}{" "}
                </span>
                {row.summary_value}
                {reportedRank && <span aria-hidden="true"> (reported)</span>}
              </span>
            );
          })}
          {partialDetails && (
            <span data-character-find-hit={findHit(highlightedRowId, detailsId)}>
              <ValueExplanation
                label="Show casting details"
                title="Casting details"
                triggerId={`${anchorPrefix}-${detailsId}`}
                content={
                  <CastingBreakdown
                    facts={reportedDetails}
                    unappliedBonus={unappliedBonus}
                    note={
                      group.casting_mode === "innate"
                        ? "Innate spells can use a higher spellcasting proficiency. Atlas needs the effective rank and casting attribute to calculate spell attack and DC."
                        : "There isn’t enough information to calculate spell attack or DC for these spells."
                    }
                  />
                }
              >
                Details
              </ValueExplanation>
            </span>
          )}
        </div>
      )}
      <SheetFacts facts={sourceFacts} />
    </>
  );
}

function CastingBreakdown({
  facts,
  unappliedBonus,
  note,
}: {
  facts: SheetFactView[];
  unappliedBonus?: string;
  note?: string;
}) {
  return (
    <div className="character-magic__breakdown">
      <SheetFacts facts={facts} />
      {unappliedBonus && (
        <p>
          Reported item bonus {unappliedBonus} (unapplied). The export does not specify
          which statistic it affects.
        </p>
      )}
      {note && <p>{note}</p>}
    </div>
  );
}

function FocusPool({
  group,
  anchorPrefix,
  highlightedRowId,
}: SheetPresentation & { group: SheetGroupView }) {
  const row = group.rows[0];
  const points = row?.summary_value;
  if (points === undefined) return null;
  return (
    <div
      className="character-magic__focus-pool"
      id={row.occurrence_id ? `${anchorPrefix}-${row.occurrence_id}` : undefined}
      data-character-find-hit={findHit(highlightedRowId, row.occurrence_id)}
      tabIndex={-1}
    >
      <p>
        <strong>{group.label}</strong> {points} {points === "1" ? "point" : "points"}
      </p>
      <SheetFacts facts={row.facts} />
    </div>
  );
}

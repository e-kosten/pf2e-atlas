import type { SheetGroupView } from "../../generated/atlas";
import { sheetGroupKey } from "./CharacterFind";
import { CharacterSectionLink } from "./CharacterSectionLink";
import {
  findHit,
  focusCastingSource,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";
import { CharacterSpellRanks, type SpellList } from "./CharacterSpellRanks";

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

  function renderCaster({ group, key }: CasterGroup, title: string, secondary = false) {
    const Heading = secondary ? "h4" : "h3";
    const linkedEntry = group.rows.find(
      (row) => row.navigation && row.summary_value === undefined,
    );
    const summaries = group.rows.filter((row) => row.summary_value !== undefined);
    const facts = group.rows.flatMap((row) => row.facts);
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
        {summaries.length > 0 && (
          <dl className="character-sheet__values character-magic__caster-facts">
            {summaries.map((row) => (
              <div
                key={row.occurrence_id ?? row.label}
                id={
                  row.occurrence_id
                    ? `${presentation.anchorPrefix}-${row.occurrence_id}`
                    : undefined
                }
                data-character-find-hit={findHit(
                  presentation.highlightedRowId,
                  row.occurrence_id,
                )}
                tabIndex={-1}
              >
                <dt>{row.label}</dt>
                <dd>{row.summary_value}</dd>
              </div>
            ))}
          </dl>
        )}
        <SheetFacts facts={facts} />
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

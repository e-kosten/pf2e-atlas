import { Fragment, type ReactNode } from "react";
import type {
  AttributeChoiceView,
  NumberFactView,
  SearchResultRow,
  SearchTableFacts,
  SearchTableKind,
  SearchTableRow,
  SearchTableRulesText,
} from "../../generated/atlas";
import { ActionCost } from "../../shared/records/ActionCost";
import { RecordIdentityBadges } from "../../shared/records/RecordIdentityBadges";
import { bulkText } from "../../shared/records/presentationFacts";
import { useRecordResultLink } from "../../shared/records/useRecordResultLink";

const columns = {
  spells: ["Name", "Kind", "Rank", "Cast", "Traditions", "Range", "Traits", "Excerpt"],
  equipment: [
    "Name",
    "Kind",
    "Category",
    "Level",
    "Unit Price",
    "Bulk",
    "Traits",
    "Excerpt",
  ],
  backgrounds: ["Name", "Attribute Boosts", "Trained Skills", "Lore", "Excerpt"],
  creatures: ["Name", "Level", "Size", "AC", "HP", "Saves", "Speed", "Traits"],
  feats: ["Name", "Level", "Kind", "Actions", "Prerequisites", "Traits", "Excerpt"],
  hazards: ["Name", "Level", "Complexity", "Detection", "Traits", "Disable", "Excerpt"],
  ancestries: ["Name", "HP", "Size", "Speed", "Vision", "Boosts and Flaws", "Traits"],
} satisfies Record<SearchTableKind, string[]>;

export function SearchResultsTable({
  rows,
  factsByKey,
  selectedRecordKey,
  onPreview,
  rowAction,
}: {
  rows: SearchResultRow[];
  factsByKey: ReadonlyMap<string, SearchTableRow>;
  selectedRecordKey: string | null;
  onPreview: (row: SearchResultRow, anchor: HTMLElement) => void;
  rowAction: ReactNode;
}) {
  const kind = factsByKey.values().next().value?.facts.kind;
  if (!kind) return null;
  const columnNames = columns[kind];
  const hasExcerpt = columnNames.includes("Excerpt");
  return (
    <table className="search-results-table" aria-label="Search results">
      <thead>
        <tr>
          {columnNames.map((name) => (
            <th
              key={name}
              scope="col"
              data-results-sticky-header={name === "Name" || undefined}
              className={
                name === "Name"
                  ? "search-results-table__name"
                  : name === "Excerpt"
                    ? "search-results-table__excerpt"
                    : undefined
              }
            >
              {name}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => {
          const key = row.record.record_key;
          const projection = factsByKey.get(key);
          if (!projection) return null;
          const selected = selectedRecordKey === key;
          return (
            <tr
              key={key}
              className={selected ? "search-results-table__selected" : undefined}
            >
              <SearchTableName
                row={row}
                selected={selected}
                onPreview={(anchor) => onPreview(row, anchor)}
                action={selected ? rowAction : undefined}
              />
              <SearchTableFactsCells row={row} facts={projection.facts} />
              {hasExcerpt && (
                <td className="search-results-table__excerpt">
                  {projection.excerpt
                    ? projection.excerpt.text +
                      (projection.excerpt.truncated ? "…" : "")
                    : null}
                </td>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function SearchTableName({
  row,
  selected,
  onPreview,
  action,
}: {
  row: SearchResultRow;
  selected: boolean;
  onPreview: (anchor: HTMLElement) => void;
  action?: ReactNode;
}) {
  const { record } = row;
  const link = useRecordResultLink({
    recordKey: record.record_key,
    selected,
    onPreview,
    previewOnEnter: true,
  });
  const source = record.publication ?? record.pack;
  const display = record.creature_display;
  const qualifiers = [
    ...new Set([display?.scenario_context, ...(display?.qualifiers ?? [])]),
  ].filter((value) => value && value !== source);
  return (
    <th scope="row" className="search-results-table__name">
      <a {...link}>{record.title}</a>
      {source && <span className="search-results-table__secondary">{source}</span>}
      {qualifiers.length > 0 && (
        <span className="search-results-table__secondary">
          {qualifiers.join(" · ")}
        </span>
      )}
      {action}
    </th>
  );
}

function TableCell({
  children,
  className,
}: {
  children?: ReactNode;
  className?: string;
}) {
  return (
    <td className={className}>
      {children == null || children === "" ? (
        <>
          <span aria-hidden="true">—</span>
          <span className="sr-only">Not listed</span>
        </>
      ) : (
        children
      )}
    </td>
  );
}

function SearchTableFactsCells({
  row,
  facts,
}: {
  row: SearchResultRow;
  facts: SearchTableFacts;
}) {
  switch (facts.kind) {
    case "spells":
      return (
        <>
          <TableCell>{row.record.kind_label}</TableCell>
          <TableCell>{facts.rank}</TableCell>
          <TableCell>
            {facts.cast ? (
              <ActionCost fact={{ state: "value", value: facts.cast }} />
            ) : null}
          </TableCell>
          <TableCell>
            {facts.traditions.map((value) => value.label).join(", ")}
          </TableCell>
          <TableCell>{facts.range}</TableCell>
          <TraitsCell row={row} />
        </>
      );
    case "equipment":
      return (
        <>
          <TableCell>{row.record.kind_label}</TableCell>
          <TableCell>
            {facts.group ? (
              <>
                {facts.category?.label}
                <span className="search-results-table__secondary">
                  Group: {facts.group.label}
                </span>
              </>
            ) : (
              facts.category?.label
            )}
          </TableCell>
          <TableCell>{row.record.level}</TableCell>
          <TableCell>{facts.unit_price}</TableCell>
          <TableCell>{facts.bulk == null ? null : bulkText(facts.bulk)}</TableCell>
          <TraitsCell row={row} />
        </>
      );
    case "backgrounds":
      return (
        <>
          <TableCell>
            {facts.boosts
              .map((slot) =>
                slot.free
                  ? "Free"
                  : slot.attributes.map((value) => value.label).join(" or "),
              )
              .join(", ")}
          </TableCell>
          <TableCell>
            {facts.skill_choices.length ? (
              <>
                {facts.trained_skills.map((value) => value.label).join(", ")}
                {facts.skill_choices.map((choice) => (
                  <span
                    key={JSON.stringify(choice)}
                    className="search-results-table__secondary"
                  >
                    {choice.conditional ? "Conditional choice" : "Choose"}:{" "}
                    {choice.skills.map((value) => value.label).join(" or ")}
                  </span>
                ))}
              </>
            ) : (
              facts.trained_skills.map((value) => value.label).join(", ")
            )}
          </TableCell>
          <TableCell>{facts.lore.join(", ")}</TableCell>
        </>
      );
    case "creatures": {
      const saves = [
        ["Fort", facts.saves.fortitude],
        ["Ref", facts.saves.reflex],
        ["Will", facts.saves.will],
      ] as const;
      const land = feet(facts.land_speed);
      const speeds = (facts.movement.value ?? []).flatMap(
        ({ movement_type, feet: speed }) => {
          const distance = feet(speed);
          return movement_type.value && distance
            ? [movement_type.value + " " + distance]
            : [];
        },
      );
      return (
        <>
          <TableCell>{row.record.level}</TableCell>
          <TableCell>{facts.size.value?.label}</TableCell>
          <TableCell>{facts.armor_class.value}</TableCell>
          <TableCell>{facts.hit_points.value}</TableCell>
          <TableCell>
            {saves.some(([, fact]) => fact.value !== null) ? (
              <span className="search-results-table__saves">
                {saves.map(([label, fact]) => (
                  <Fragment key={label}>
                    <span>
                      {label} {signed(fact) ?? "—"}
                    </span>{" "}
                  </Fragment>
                ))}
              </span>
            ) : null}
          </TableCell>
          <TableCell>{[land, ...speeds].filter(Boolean).join(", ")}</TableCell>
          <TraitsCell row={row} />
        </>
      );
    }
    case "feats":
      return (
        <>
          <TableCell>{row.record.level}</TableCell>
          <TableCell>{row.record.kind_label}</TableCell>
          <TableCell>
            {facts.action_cost.value ? <ActionCost fact={facts.action_cost} /> : null}
          </TableCell>
          <RulesCell value={facts.prerequisites} />
          <TraitsCell row={row} />
        </>
      );
    case "hazards": {
      const complex = facts.complex.value;
      const dc = facts.detection_dc.value;
      const stealth = signed(facts.stealth);
      return (
        <>
          <TableCell>{row.record.level}</TableCell>
          <TableCell>
            {complex == null ? null : complex ? "Complex" : "Simple"}
          </TableCell>
          <TableCell>
            {dc == null && stealth == null ? null : (
              <>
                {dc == null ? null : "DC " + dc}
                {stealth != null && (
                  <span
                    className={
                      dc == null ? undefined : "search-results-table__secondary"
                    }
                  >
                    Stealth {stealth}
                  </span>
                )}
              </>
            )}
          </TableCell>
          <TraitsCell row={row} />
          <RulesCell value={facts.disable} />
        </>
      );
    }
    case "ancestries": {
      const boosts = attributeSlots(facts.boosts.value);
      const flaws = attributeSlots(facts.flaws.value);
      return (
        <>
          <TableCell>{facts.hit_points.value}</TableCell>
          <TableCell>{facts.size.value?.label}</TableCell>
          <TableCell>{feet(facts.speed)}</TableCell>
          <TableCell>{facts.vision.value?.label}</TableCell>
          <TableCell>
            {boosts || flaws ? (
              <>
                {boosts}
                {flaws && (
                  <span
                    className={boosts ? "search-results-table__secondary" : undefined}
                  >
                    Flaws: {flaws}
                  </span>
                )}
              </>
            ) : null}
          </TableCell>
          <TraitsCell row={row} />
        </>
      );
    }
  }
}

function signed(fact: NumberFactView) {
  return fact.value == null ? null : (fact.value >= 0 ? "+" : "") + fact.value;
}

function feet(fact: NumberFactView) {
  return fact.value == null ? null : fact.value + " ft.";
}

function attributeSlots(slots: AttributeChoiceView[] | null) {
  return slots
    ?.map((slot) => {
      if (!slot.choices.value) return "Unavailable";
      if (slot.free_choice) return "Free";
      return slot.choices.value.map((value) => value.label).join(" or ");
    })
    .filter(Boolean)
    .join(", ");
}

function RulesCell({ value }: { value: SearchTableRulesText | undefined }) {
  return (
    <TableCell className="search-results-table__rules">
      {value?.kind === "see_record"
        ? "See record"
        : value?.text && value.text + (value.truncated ? "…" : "")}
    </TableCell>
  );
}

function TraitsCell({ row }: { row: SearchResultRow }) {
  const { traits } = row.record;
  return (
    <TableCell className="search-results-table__traits">
      {traits.some((trait) => trait.kind !== "rarity") ? (
        <RecordIdentityBadges identity={{ traits }} linked={false} />
      ) : null}
    </TableCell>
  );
}

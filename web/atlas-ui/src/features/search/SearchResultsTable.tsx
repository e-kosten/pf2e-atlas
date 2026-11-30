import type { ReactNode } from "react";
import type {
  SearchResultRow,
  SearchTableFacts,
  SearchTableRow,
} from "../../generated/atlas";
import { ActionCost } from "../../shared/records/ActionCost";
import { RecordEditionBadge } from "../../shared/records/RecordEditionBadge";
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
} as const;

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
  return (
    <table className="search-results-table" aria-label="Search results">
      <thead>
        <tr>
          {columns[kind].map((name) => (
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
              <td className="search-results-table__excerpt">
                {projection.excerpt
                  ? projection.excerpt.text + (projection.excerpt.truncated ? "…" : "")
                  : null}
              </td>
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
  return (
    <th scope="row" className="search-results-table__name">
      <a {...link}>{record.title}</a>
      {(record.publication ?? record.pack) && (
        <span className="search-results-table__secondary">
          {record.publication ?? record.pack}
        </span>
      )}
      <RecordEditionBadge edition={record.edition} />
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
  }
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

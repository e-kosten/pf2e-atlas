import { Fragment } from "react";
import type {
  SheetFactView,
  SheetGroupView,
  SheetRowView,
} from "../../generated/atlas";
import {
  findHit,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";
import { CharacterSectionLink } from "./CharacterSectionLink";

export function CharacterInventory({
  groups,
  ...presentation
}: SheetPresentation & { groups: SheetGroupView[] }) {
  const coins = groups.filter((group) => group.kind === "coins");
  const items = groups
    .filter((group) => group.kind !== "coins" && group.kind !== "formulas")
    .map((group, index) => {
      const metadata = group.rows.filter((row) => row.kind === "container_metadata");
      const occurrence = metadata[0]?.occurrence_id;
      const suffix =
        occurrence ??
        (group.container_id != null
          ? `inventory-container-${group.container_id}`
          : `inventory-group-${index}`);
      return {
        label: group.label,
        id: `${presentation.anchorPrefix}-${suffix}`,
        occurrence,
        metadata,
        rows: group.rows.filter((row) => row.kind !== "container_metadata"),
      };
    });
  const formulas = groups.filter((group) => group.kind === "formulas");
  const titleId = `${presentation.anchorPrefix}-inventory`;
  const formulasId = `${presentation.anchorPrefix}-formulas`;
  const destinations = items.map(({ id, label }) => ({ id, label }));
  if (formulas.length) destinations.push({ id: formulasId, label: "Known formulas" });
  const showOutline = destinations.length >= 4;
  return (
    <div className="character-inventory">
      <header className="character-inventory__heading">
        <h3 id={titleId} tabIndex={-1}>
          Inventory
        </h3>
        {coins.map((group) => (
          <p className="character-inventory__coins" key={group.label}>
            <strong>{group.label}</strong>{" "}
            {group.rows.map((row, index) => (
              <Fragment key={row.occurrence_id ?? row.label}>
                {index > 0 && ", "}
                <span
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
                  {row.summary_value} {row.label}
                </span>
              </Fragment>
            ))}
          </p>
        ))}
      </header>
      {showOutline ? (
        <InventoryOutline destinations={destinations} />
      ) : (
        formulas.length > 0 && (
          <nav className="character-inventory__jump" aria-label="Inventory sections">
            <CharacterSectionLink targetId={formulasId}>
              Known formulas
            </CharacterSectionLink>
          </nav>
        )
      )}
      <div className="character-inventory__body">
        {items.length > 0 && (
          <table className="character-inventory__items" aria-labelledby={titleId}>
            <colgroup>
              <col />
              <col className="character-inventory__number-column" />
              <col className="character-inventory__number-column" />
            </colgroup>
            <thead>
              <tr>
                <th scope="col">Item</th>
                <th scope="col" aria-label="Quantity">
                  Qty
                </th>
                <th scope="col">Bulk</th>
              </tr>
            </thead>
            {items.map(({ id, label, occurrence, metadata, rows }) => (
              <tbody key={id}>
                <tr className="character-inventory__group">
                  <th scope="rowgroup" colSpan={3}>
                    <div className="character-inventory__group-content">
                      <h4
                        id={id}
                        tabIndex={-1}
                        data-character-find-hit={findHit(
                          presentation.highlightedRowId,
                          occurrence,
                        )}
                      >
                        {label}
                      </h4>
                      {metadata
                        .filter((row) => row.facts.length > 0)
                        .map((row, index) => {
                          const occurrenceId = row.occurrence_id;
                          return (
                            <div
                              key={occurrenceId ?? index}
                              id={
                                occurrenceId && occurrenceId !== occurrence
                                  ? `${presentation.anchorPrefix}-${occurrenceId}`
                                  : undefined
                              }
                              data-character-find-hit={
                                occurrenceId !== occurrence
                                  ? findHit(presentation.highlightedRowId, occurrenceId)
                                  : undefined
                              }
                              tabIndex={
                                occurrenceId !== occurrence && occurrenceId
                                  ? -1
                                  : undefined
                              }
                            >
                              <SheetFacts facts={row.facts} />
                            </div>
                          );
                        })}
                    </div>
                  </th>
                </tr>
                {rows.map((row, index) => (
                  <tr
                    key={row.occurrence_id ?? index}
                    className="character-inventory__item"
                    data-character-find-hit={findHit(
                      presentation.highlightedRowId,
                      row.occurrence_id,
                    )}
                  >
                    <th scope="row">
                      <InventoryItemDetails row={row} {...presentation} />
                    </th>
                    <td>
                      <Measurement facts={row.facts.filter(isQuantity)} />
                    </td>
                    <td>
                      <Measurement facts={row.facts.filter(isBulk)} />
                    </td>
                  </tr>
                ))}
              </tbody>
            ))}
          </table>
        )}
        {formulas.length > 0 && (
          <section
            className="character-inventory__formula-section"
            aria-labelledby={formulasId}
          >
            <h4 id={formulasId} tabIndex={-1}>
              Known formulas
            </h4>
            <div className="character-inventory__formulas">
              {formulas.map((group) => (
                <section key={group.rows[0]?.occurrence_id ?? group.label}>
                  {group.label !== "Known formulas" && (
                    <h5>{group.label.replace(/^Known formulas · /, "")}</h5>
                  )}
                  <ul>
                    {group.rows.map((row, index) => (
                      <li
                        key={row.occurrence_id ?? index}
                        data-character-find-hit={findHit(
                          presentation.highlightedRowId,
                          row.occurrence_id,
                        )}
                      >
                        <InventoryItemDetails
                          row={row}
                          includeMeasurements
                          {...presentation}
                        />
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}

function InventoryOutline({
  destinations,
}: {
  destinations: { id: string; label: string }[];
}) {
  const links = (
    <ul>
      {destinations.map(({ id, label }) => (
        <li key={id}>
          <CharacterSectionLink targetId={id}>{label}</CharacterSectionLink>
        </li>
      ))}
    </ul>
  );
  return (
    <nav className="character-inventory__outline" aria-label="Inventory sections">
      {destinations.length > 8 ? (
        <details>
          <summary>On this page</summary>
          {links}
        </details>
      ) : (
        <>
          <strong>On this page</strong>
          {links}
        </>
      )}
    </nav>
  );
}

function isQuantity(fact: SheetFactView) {
  return fact.role === "quantity";
}

function isBulk(fact: SheetFactView) {
  return fact.label === "Bulk";
}

function Measurement({ facts }: { facts: SheetFactView[] }) {
  if (!facts.length) return <span aria-label="No value">—</span>;
  return facts.map((fact, index) => (
    <div key={index}>{fact.display_value ?? fact.value}</div>
  ));
}

function InventoryItemDetails({
  row,
  includeMeasurements = false,
  ...presentation
}: SheetPresentation & { row: SheetRowView; includeMeasurements?: boolean }) {
  const state = row.facts.filter((fact) => fact.role === "state");
  const details = row.facts.filter(
    (fact) =>
      fact.role !== "state" &&
      (includeMeasurements || (!isQuantity(fact) && !isBulk(fact))),
  );
  const summary = row.equipment_summary;
  return (
    <>
      <div className="character-inventory__item-heading">
        <strong>
          <SheetLabel row={row} {...presentation} />
        </strong>
        <SheetFacts facts={state} className="character-inventory__item-state" />
      </div>
      <div className="character-inventory__item-details">
        {summary?.identity && <span>{summary.identity}</span>}
        {summary?.properties && <span>{summary.properties}</span>}
        <SheetFacts facts={details} />
      </div>
    </>
  );
}

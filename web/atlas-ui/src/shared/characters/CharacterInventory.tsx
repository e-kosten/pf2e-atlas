import { Button } from "antd";
import { Fragment, useRef } from "react";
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

import { landCharacterTarget } from "./landCharacterTarget";

export function CharacterInventory({
  groups,
  ...presentation
}: SheetPresentation & { groups: SheetGroupView[] }) {
  const coins = groups.filter((group) => group.kind === "coins");
  const loadout = groups.filter(
    (group) => group.kind === "weapons" || group.kind === "armor",
  );
  const storage = groups.filter(
    (group) =>
      !coins.includes(group) && !loadout.includes(group) && group.kind !== "formulas",
  );
  const formulas = groups.filter((group) => group.kind === "formulas");
  const formulaHeading = useRef<HTMLHeadingElement>(null);
  return (
    <div className="character-inventory">
      {formulas.length > 0 && (
        <div>
          <Button
            onClick={() => {
              const heading = formulaHeading.current;
              if (!heading) return;
              heading.focus({ preventScroll: true });
              landCharacterTarget(heading);
            }}
          >
            Jump to known formulas
          </Button>
        </div>
      )}
      {loadout.length > 0 && (
        <div className="character-inventory__loadout">
          {loadout.map((group) => (
            <section key={group.kind} className="character-inventory__section">
              <h3>{group.label}</h3>
              <ul className="character-inventory__equipment">
                {group.rows.map((row, index) => (
                  <EquipmentRow
                    key={row.occurrence_id ?? index}
                    row={row}
                    {...presentation}
                  />
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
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
      {storage.length > 0 && (
        <div className="character-inventory__storage">
          {storage.map((group) => (
            <GearGroup
              key={
                group.container_id === undefined
                  ? `group-${group.kind}-${group.label}`
                  : `container-${group.container_id}`
              }
              group={group}
              {...presentation}
            />
          ))}
        </div>
      )}
      {formulas.length > 0 && (
        <section aria-labelledby={`${presentation.anchorPrefix}-formulas`}>
          <h3
            id={`${presentation.anchorPrefix}-formulas`}
            ref={formulaHeading}
            tabIndex={-1}
          >
            Known formulas
          </h3>
          <div className="character-inventory__formulas">
            {formulas.map((group) => (
              <GearGroup
                key={group.rows[0]?.occurrence_id ?? group.label}
                group={group}
                formula
                {...presentation}
              />
            ))}
          </div>
        </section>
      )}
    </div>
  );
}

function EquipmentRow({
  row,
  ...presentation
}: SheetPresentation & { row: SheetRowView }) {
  const primary = row.facts.filter((fact) => fact.role === "primary");
  const state = row.facts.filter((fact) => fact.role === "state");
  const supporting = row.facts.filter(
    (fact) => !isMeasurement(fact) && fact.role !== "primary" && fact.role !== "state",
  );
  return (
    <li
      data-character-find-hit={findHit(
        presentation.highlightedRowId,
        row.occurrence_id,
      )}
    >
      <div className="character-inventory__item-details">
        <div className="character-inventory__item-heading">
          <h4>
            <SheetLabel row={row} {...presentation} />
          </h4>
          <SheetFacts facts={state} className="character-inventory__item-state" />
        </div>
        <EquipmentSummary summary={row.equipment_summary} />
        <SheetFacts facts={primary} className="character-inventory__readouts" />
        <SheetFacts facts={supporting} className="character-inventory__supporting" />
      </div>
      <InventoryMeasurements facts={row.facts} />
    </li>
  );
}

function EquipmentSummary({
  summary,
}: {
  summary?: SheetRowView["equipment_summary"];
}) {
  return (
    <>
      {summary?.identity && (
        <p className="character-inventory__identity">{summary.identity}</p>
      )}
      {summary?.properties && (
        <p className="character-inventory__properties">{summary.properties}</p>
      )}
    </>
  );
}

function isMeasurement(fact: SheetFactView) {
  return fact.role === "quantity" || fact.label === "Bulk";
}

function InventoryMeasurements({ facts }: { facts: SheetFactView[] }) {
  return (
    <SheetFacts
      facts={[
        ...facts.filter((fact) => fact.role === "quantity"),
        ...facts.filter((fact) => fact.label === "Bulk"),
      ]}
      className="character-inventory__measurements"
    />
  );
}

function GearGroup({
  group,
  formula,
  ...presentation
}: SheetPresentation & { group: SheetGroupView; formula?: boolean }) {
  const metadata = group.rows.filter((row) => row.kind === "container_metadata");
  const items = group.rows.filter((row) => row.kind !== "container_metadata");
  const Heading = formula ? "h4" : "h3";
  return (
    <section className="character-inventory__section">
      {(!formula || group.label !== "Known formulas") && (
        <Heading
          id={
            metadata[0]?.occurrence_id
              ? `${presentation.anchorPrefix}-${metadata[0].occurrence_id}`
              : undefined
          }
          data-character-find-hit={findHit(
            presentation.highlightedRowId,
            metadata[0]?.occurrence_id,
          )}
          tabIndex={-1}
        >
          {formula ? group.label.replace(/^Known formulas · /, "") : group.label}
        </Heading>
      )}
      {metadata
        .filter((row) => row.facts.length > 0)
        .map((row, index) => {
          const types = row.facts.filter((fact) => fact.role === "category");
          return (
            <div
              className="character-inventory__container-summary"
              key={row.occurrence_id ?? index}
            >
              <div className="character-inventory__item-details">
                {types.length > 0 && (
                  <p className="character-inventory__container-types">
                    {types.map((fact) => fact.value).join(" · ")}
                  </p>
                )}
                <SheetFacts
                  facts={row.facts.filter(
                    (fact) => fact.role !== "category" && !isMeasurement(fact),
                  )}
                />
              </div>
              <InventoryMeasurements facts={row.facts} />
            </div>
          );
        })}
      {items.length > 0 && (
        <ul className="character-inventory__gear">
          {items.map((row, index) => (
            <li
              key={row.occurrence_id ?? index}
              data-character-find-hit={findHit(
                presentation.highlightedRowId,
                row.occurrence_id,
              )}
            >
              <div className="character-inventory__item-details">
                <strong>
                  <SheetLabel row={row} {...presentation} />
                </strong>
                <EquipmentSummary summary={row.equipment_summary} />
                <SheetFacts facts={row.facts.filter((fact) => !isMeasurement(fact))} />
              </div>
              <InventoryMeasurements facts={row.facts} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

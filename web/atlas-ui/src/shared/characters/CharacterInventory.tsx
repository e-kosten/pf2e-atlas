import { Fragment } from "react";
import type {
  SheetFactView,
  SheetGroupView,
  SheetRowView,
} from "../../generated/atlas";
import { SheetFacts, SheetLabel, type SheetPresentation } from "./CharacterSheetParts";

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
  return (
    <div className="character-inventory">
      {loadout.length > 0 && (
        <div className="character-inventory__loadout">
          {loadout.map((group) => (
            <section key={group.kind} className="character-inventory__section">
              <h3>{group.label}</h3>
              <ul className="character-inventory__equipment">
                {group.rows.map((row, index) => (
                  <EquipmentRow key={index} row={row} {...presentation} />
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
      {coins.map((group, index) => (
        <p className="character-inventory__coins" key={index}>
          <strong>{group.label}</strong>{" "}
          {group.rows.map((row, index) => (
            <Fragment key={row.label}>
              {index > 0 && ", "}
              <span
                id={
                  presentation.anchorPrefix && row.occurrence_id
                    ? `${presentation.anchorPrefix}-${row.occurrence_id}`
                    : undefined
                }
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
          {storage.map((group, index) => (
            <GearGroup
              key={
                group.container_id === undefined
                  ? `group-${index}`
                  : `container-${group.container_id}`
              }
              group={group}
              {...presentation}
            />
          ))}
        </div>
      )}
      {formulas.length > 0 && (
        <div className="character-inventory__formulas">
          {formulas.map((group, index) => (
            <GearGroup key={index} group={group} {...presentation} />
          ))}
        </div>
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
    <li>
      <div className="character-inventory__item-details">
        <div className="character-inventory__item-heading">
          <h4>
            <SheetLabel row={row} {...presentation} />
          </h4>
          <SheetFacts facts={state} className="character-inventory__item-state" />
        </div>
        {row.equipment_summary?.identity && (
          <p className="character-inventory__identity">
            {row.equipment_summary.identity}
          </p>
        )}
        {row.equipment_summary?.properties && (
          <p className="character-inventory__properties">
            {row.equipment_summary.properties}
          </p>
        )}
        <SheetFacts facts={primary} className="character-inventory__readouts" />
        <SheetFacts facts={supporting} className="character-inventory__supporting" />
      </div>
      <InventoryMeasurements facts={row.facts} />
    </li>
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
  ...presentation
}: SheetPresentation & { group: SheetGroupView }) {
  const metadata = group.rows.filter((row) => row.kind === "container_metadata");
  const items = group.rows.filter((row) => row.kind !== "container_metadata");
  const formulas = group.kind === "formulas";
  return (
    <section className="character-inventory__section">
      <h3
        id={
          presentation.anchorPrefix && metadata[0]?.occurrence_id
            ? `${presentation.anchorPrefix}-${metadata[0].occurrence_id}`
            : undefined
        }
        tabIndex={-1}
      >
        {group.label}
      </h3>
      {metadata
        .filter((row) => row.facts.length > 0)
        .map((row, index) => {
          const types = row.facts.filter((fact) => fact.role === "category");
          return (
            <div className="character-inventory__container-summary" key={index}>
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
            <li key={index}>
              <div className="character-inventory__item-details">
                <strong>
                  <SheetLabel row={row} {...presentation} />
                </strong>
                <SheetFacts facts={row.facts.filter((fact) => !isMeasurement(fact))} />
              </div>
              {!formulas && <InventoryMeasurements facts={row.facts} />}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

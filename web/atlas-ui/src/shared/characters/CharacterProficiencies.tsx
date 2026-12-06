import type { SheetGroupView } from "../../generated/atlas";
import { findHit, SheetLabel, type SheetPresentation } from "./CharacterSheetParts";

export function CharacterProficiencies({
  groups,
  ...presentation
}: SheetPresentation & { groups: SheetGroupView[] }) {
  return (
    <div className="character-proficiencies">
      {groups.map((group) => (
        <section key={group.label}>
          <h3>{group.label}</h3>
          <ul className="character-proficiencies__rows">
            {group.rows.map((row, index) => {
              const category = row.facts.find((fact) => fact.role === "category");
              return (
                <li
                  key={row.occurrence_id ?? index}
                  data-character-find-hit={findHit(
                    presentation.highlightedRowId,
                    row.occurrence_id,
                  )}
                  className={
                    category
                      ? "character-proficiencies__specific"
                      : "character-proficiencies__rank"
                  }
                >
                  <SheetLabel row={row} {...presentation} />
                  {category ? (
                    <span
                      className={
                        category.display_value === ""
                          ? "sr-only"
                          : "character-proficiencies__category"
                      }
                    >
                      {category.display_value || `${category.label} ${category.value}`}
                    </span>
                  ) : (
                    <strong>{row.summary_value}</strong>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

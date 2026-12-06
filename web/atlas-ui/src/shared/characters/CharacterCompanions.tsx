import type { SheetGroupView } from "../../generated/atlas";
import {
  findHit,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";

export function CharacterCompanions({
  groups,
  ...presentation
}: SheetPresentation & { groups: SheetGroupView[] }) {
  return (
    <div className="character-companions">
      {groups
        .flatMap((group) => group.rows)
        .map((row, index) => {
          const advancement = row.facts.find((fact) => fact.role === "primary");
          return (
            <section
              className="character-companions__entry"
              key={row.occurrence_id ?? index}
            >
              <h3
                data-character-find-hit={findHit(
                  presentation.highlightedRowId,
                  row.occurrence_id,
                )}
              >
                <SheetLabel row={row} {...presentation} />
              </h3>
              {row.summary_value && (
                <p className="character-companions__identity">{row.summary_value}</p>
              )}
              {advancement && (
                <p className="character-companions__advancement">{advancement.value}</p>
              )}
              <SheetFacts facts={row.facts.filter((fact) => fact.role !== "primary")} />
            </section>
          );
        })}
    </div>
  );
}

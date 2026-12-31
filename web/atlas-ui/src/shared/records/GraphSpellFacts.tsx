import type { ProgressionGraphPageView } from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { spellChanges } from "./SpellChanges";
import { isSpellAdvancement } from "./progressionGraphModel";

// Keep material effects without a path here. The picker owns acquisition
// paths and Search. Ordinary learning rules and schedules live in List.
export function GraphSpellFacts({
  pages = [],
  label,
  complete,
  onReference,
}: {
  pages?: ProgressionGraphPageView[];
  label: string;
  complete: boolean;
  onReference: RecordReferenceHandler;
}) {
  const offers = pages.flatMap(
    (p) => p.decisions?.choices?.filter((link) => link.step?.spell) ?? [],
  );
  const scheduled = pages.some((page) => page.casting);
  const effects = pages.flatMap((page) =>
    page.links.filter(
      ({ route }) =>
        isSpellAdvancement(route) &&
        route.kind === "effect" &&
        route.outcome.presentation.spell_placement?.kind !== "independent_learning" &&
        !(
          scheduled &&
          route.outcome.presentation.spell_placement?.kind === "selection_term"
        ),
    ),
  );
  const { changes } = spellChanges(effects, offers, label, onReference, complete);
  return (
    changes && (
      <section
        className="progression-graph__requirements"
        aria-label="Spellcasting changes"
      >
        {changes}
      </section>
    )
  );
}

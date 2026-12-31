import type {
  ProgressionGraphLinkView as Connection,
  ProgressionLinkView as Offer,
  SpellPlacement,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { SpellListBrowse } from "./ProgressionOutcomes";
import { ReadRecord } from "./ProgressionRelationship";
import { ClassRecordLink } from "./ReferenceProfiles";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

type Route = Extract<Connection["route"], { kind: "effect" }>;
type Change = {
  route: Route;
  placement: SpellPlacement;
  context: string;
  note: string;
  branch?: string;
};

// A triggered offer is addressed to the new slot. Its acquisition is a
// separate occurrence, sometimes supplied by a different feat. Fold only an
// unambiguous local source with its own trigger present. Keep every slot.
function triggeredSources(entries: Connection[], offers: readonly Offer[]) {
  const represented = new Set<string>();
  for (const { step } of offers) {
    const spell = step?.spell;
    if (!step || !spell?.trigger || spell.via) continue;
    const local = entries.filter(
      ({ route }) =>
        route.kind === "effect" && route.evidence?.record_key === step.provider,
    );
    if (
      !local.some(
        ({ route }) =>
          route.kind === "effect" && route.outcome.spell_address === spell.address,
      )
    )
      continue;
    const matches = local.filter(({ route }) => {
      if (route.kind !== "effect") return false;
      const { effect, condition, spell_search } = route.outcome;
      return (
        effect.kind === "advancement" &&
        effect.value.kind === "spell" &&
        !spell_search &&
        (route.notes?.length ?? 0) <= (spell.source.journal ? 2 : 1) &&
        JSON.stringify(condition) === JSON.stringify(spell.condition) &&
        (JSON.stringify(effect.value.value) === JSON.stringify(spell.source) ||
          (spell.source.effect.kind === "rule" &&
            (effect.value.value.effect.kind === "spellbook_additions" ||
              effect.value.value.effect.kind === "repertoire_additions") &&
            effect.value.value.archetype === spell.source.archetype &&
            effect.value.value.mode === spell.source.mode &&
            effect.value.value.tradition === spell.source.tradition &&
            effect.value.value.field === spell.source.field &&
            JSON.stringify(effect.value.value.journal) ===
              JSON.stringify(spell.source.journal)))
      );
    });
    if (matches.length === 1) represented.add(matches[0].route.id);
  }
  return represented;
}

export function spellChanges(
  entries: Connection[],
  offers: readonly Offer[],
  source: string | undefined,
  onReference: RecordReferenceHandler,
  complete: boolean,
) {
  const others: Connection[] = [];
  const changes: Change[] = [];
  const represented = complete ? triggeredSources(entries, offers) : undefined;
  for (const entry of entries) {
    const { route } = entry;
    if (
      route.kind !== "effect" ||
      route.outcome.effect.kind !== "advancement" ||
      route.outcome.effect.value.kind !== "spell"
    ) {
      others.push(entry);
      continue;
    }
    const { presentation, spell_address } = route.outcome;
    const placement = presentation.spell_placement ?? { kind: "change" };
    if (placement.kind === "reference_only" || represented?.has(route.id)) continue;
    if (
      spell_address &&
      offers.some(
        ({ step }) =>
          step?.provider === route.evidence?.record_key &&
          step?.spell?.address === spell_address &&
          !step.spell.trigger,
      )
    )
      continue;
    const stage = route.outcome.effect.value.value;
    const branch = offers.find(
      ({ step }) =>
        step?.provider === route.evidence?.record_key &&
        step?.spell?.tradition_branch &&
        step.spell.source.tradition === stage.tradition,
    )?.step?.spell?.tradition_branch;
    const context = JSON.stringify([
      entry.neighbor.subject,
      entry.neighbor.visit_scope,
      route.outcome.condition,
      route.evidence &&
        recordNavigationIdentity(route.evidence.record_key, route.evidence),
    ]);
    const note = route.notes?.join(" ") || route.label;
    const prior = changes[changes.length - 1];
    // Keep both timings verbatim, including any qualifications.
    if (
      placement.kind === "replacement" &&
      prior?.placement.kind === "replacement" &&
      route.evidence &&
      prior.context === context &&
      prior.route.level === route.level &&
      !route.outcome.spell_search &&
      !prior.route.outcome.spell_search
    ) {
      prior.note += " " + note;
    } else {
      changes.push({ route, placement, context, note, branch });
    }
  }
  // A source with alternative traditions can give each branch the same
  // schedule. Render matching lines once while retaining each distinct
  // occurrence within the branch, each search and each source reading.
  const counts = new Map<string, Map<string, number>>();
  const lines = changes.filter(({ route, branch, note, placement }) => {
    if (!branch || !route.evidence || route.outcome.spell_search) return true;
    const key = JSON.stringify([route.evidence, route.level, placement, note]);
    const seen = counts.get(key) ?? new Map<string, number>();
    const n = seen.get(branch) ?? 0;
    const keep = !Array.from(seen.values()).some((count) => count > n);
    seen.set(branch, n + 1);
    counts.set(key, seen);
    return keep;
  });
  return {
    others,
    changes: changes.length ? (
      <SpellChanges changes={lines} source={source} onReference={onReference} />
    ) : null,
  };
}

function SpellChanges({
  changes,
  source,
  onReference,
}: {
  changes: Change[];
  source?: string;
  onReference: RecordReferenceHandler;
}) {
  const readings = new Map<string, string>();
  const searches = new Map<string, NonNullable<Route["outcome"]["spell_search"]>>();
  const shared = new Set<string>();
  // The selection limit immediately follows the repertoire choices, even
  // when the current level adds no ordinary spell.
  const ordered = [
    ...changes.filter(({ placement }) => placement.kind === "selection_term"),
    ...changes.filter(({ placement }) => placement.kind !== "selection_term"),
  ];
  for (const { route, context } of ordered) {
    if (route.evidence && !readings.has(context)) readings.set(context, route.id);
    const action = route.outcome.spell_search;
    if (action) {
      const key = JSON.stringify(action);
      if (searches.has(key)) shared.add(key);
      searches.set(key, action);
    }
  }
  const sharedLabels = new Set(Array.from(shared, (key) => searches.get(key)?.label));
  const read = new Set(readings.values());
  return (
    <div className="spell-changes">
      {Array.from(shared, (key) => (
        <p key={key}>
          <SpellListBrowse action={searches.get(key)} />
        </p>
      ))}
      {ordered.map(({ route, placement, note }) => {
        const search = route.outcome.spell_search;
        const activity =
          placement.kind === "independent_learning" && placement.activity;
        return (
          <p key={route.id}>
            {route.level != null && "Level " + route.level + " · "}
            {placement.kind === "independent_learning" && activity ? (
              <>
                <ClassRecordLink
                  navigation={activity.navigation}
                  onReference={onReference}
                >
                  {activity.title}
                </ClassRecordLink>
                {" · "}
                {placement.text}
              </>
            ) : placement.kind === "initial_pool" ? (
              placement.text
            ) : (
              note
            )}
            {search && !shared.has(JSON.stringify(search)) && (
              <>
                {" "}
                <SpellListBrowse action={search}>
                  {sharedLabels.has(search.label) ? (
                    <>
                      Search<span className="sr-only"> · {note}</span>
                    </>
                  ) : (
                    search.label
                  )}
                </SpellListBrowse>
              </>
            )}
            {route.evidence && read.has(route.id) && (
              <>
                {" "}
                <ReadRecord
                  navigation={route.evidence}
                  label={"Read " + (source ?? "source")}
                />
              </>
            )}
          </p>
        );
      })}
    </div>
  );
}

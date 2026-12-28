import type { ProgressionRoute } from "./progressionRoute";
import type {
  ProgressionFamilyView,
  ProgressionLinkView,
  ProgressionPathContextView,
  ProgressionOutcomeSectionKind,
  ProgressionGrantView,
  ProgressionOutcomeSection,
  ProgressionGraphPageView,
  ProgressionFeatGroupPool,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";

// Once the destination is open, its title and current level already identify
// those terms. Keep the original limit visible under a narrower selection.
export function optionRulesFor(
  choice?: ProgressionLinkView,
  context?: ProgressionPathContextView,
  additional?: readonly string[],
) {
  if (!choice?.qualifications && !additional) return undefined;
  const level = context?.levels?.find(({ key }) => key === context.level)?.title;
  const terms = new Set([...(choice?.qualifications ?? []), ...(additional ?? [])]);
  return [...terms].filter(
    (term) => term !== choice?.step?.pool_title && term !== level,
  );
}

// Spell access may also describe a choice. Suppress identical rules only on
// the access route, preserving them on the offer or local options they govern.
export function optionInstructions(
  choices?: readonly ProgressionLinkView[],
  direct?: readonly string[],
) {
  return [
    ...(direct ?? []),
    ...(choices ?? []).flatMap((choice) => choice.qualifications ?? []),
  ];
}

export function presentation(route: ProgressionRoute) {
  return "outcome" in route ? route.outcome?.presentation : undefined;
}

// The inspector owns concrete destinations and their individual conditions.
export function grantHasOverview(grant: ProgressionGrantView) {
  return Boolean(
    grant.table ||
    grant.inheritance ||
    grant.browse_skills ||
    grant.summary ||
    !grant.destinations.length,
  );
}

function outcomeSection({ kind, label }: ProgressionOutcomeSection): Section {
  switch (kind) {
    case "providers":
    case "skill_choices":
    case "conditional_grants":
      return section(kind, label);
    default:
      return { kind: "outcomes", outcome: kind, key: "outcomes/" + kind, title: label };
  }
}

type OutcomePage = Pick<
  ProgressionGraphPageView,
  "grants" | "source_notes" | "casting"
>;
export type OutcomeSection = Pick<OutcomePage, "grants" | "casting"> & {
  optionInstructions?: readonly string[];
  notes?: string[];
};

// A grant can have zero concrete destinations. Start with those grants in
// page order, then keep all remaining sections and any source-only notes.
export function withOutcomes<T>(
  groups: (Section & { rows: T[] })[],
  pages: readonly OutcomePage[],
  optionInstructions?: readonly string[],
): (Section & OutcomeSection & { rows: T[] })[] {
  const grants = pages.flatMap((page) => page.grants ?? []);
  const notes = pages.flatMap((page) => page.source_notes ?? []);
  type Result = Section & OutcomeSection & { rows: T[] };
  const map = new Map<string, Result>();
  const casting = pages.find((page) => page.casting)?.casting;
  if (casting) {
    const descriptor = outcomeSection({ kind: "spellcasting", label: "Spellcasting" });
    map.set(descriptor.key, { ...descriptor, casting, rows: [] });
  }
  for (const grant of grants) {
    const descriptor = outcomeSection(grant.heading);
    const group: Result = map.get(descriptor.key) ?? { ...descriptor, rows: [] };
    (group.grants ??= []).push(grant);
    map.set(group.key, group);
  }
  for (const group of groups) map.set(group.key, { ...map.get(group.key), ...group });
  for (const note of notes) {
    const descriptor = outcomeSection(note.heading);
    const group: Result = map.get(descriptor.key) ?? { ...descriptor, rows: [] };
    if (!group.notes?.includes(note.text)) (group.notes ??= []).push(note.text);
    map.set(group.key, group);
  }
  // Immediate spell selections can also have a Search link in Spellcasting.
  // Leave their shared instruction with the options and retain other terms.
  const castingSection = map.get("outcomes/spellcasting");
  if (castingSection && optionInstructions?.length)
    castingSection.optionInstructions = optionInstructions;
  return orderSections([...map.values()]);
}

export function featLevelLabel(level: number | null) {
  return level === null ? "Level not listed" : `Level ${level}`;
}

export const sectionTitles = {
  choices: "Choices",
  direct_options: "Options",
  facts: "Character facts",
  heritage_choice: "Heritage choices",
  parent: "Heritage of",
  prerequisites: "Prerequisites",
  previous_rank: "Previous rank",
  rank_increase: "Next rank",
  providers: "Available through",
  skill_choices: "Available through a skill choice",
  native_ancestry: "Ancestry access",
  granted_by: "Granted by",
  class_features: "Class features",
  class_choices: "Class choices",
  class_archetype_entries: "Class archetypes",
  class_archetype_dedication: "Required dedication",
  required_by: "Required by",
  contributes_to: "Contributes to",
  fixed_grants: "Fixed grants",
  multiclass_feats: "Multiclass feat options",
  selectable: "Possible choices",
  declared_grants: "Grants",
  conditional_grants: "Conditional grants from",
  outcomes: "Proficiencies",
  companion_choice: "Companion choices",
  companion_sources: "Selected through",
  companion_access: "Companion access",
  referenced_record: "Referenced record",
  referenced_by: "Referenced by",
  class_feats: "Class feats",
  ancestry_feats: "Ancestry feats",
  archetype_feats: "Archetype feats",
  heritage_feats: "Heritage feats",
} as const;

export type SectionKind = keyof typeof sectionTitles;
export type Section = {
  kind: SectionKind;
  outcome?: ProgressionOutcomeSectionKind;
  key: string;
  title: string;
};
export function section(
  kind: SectionKind,
  title: string = sectionTitles[kind],
): Section {
  return { kind, key: kind, title };
}
function featDestination(pool: ProgressionFeatGroupPool) {
  const kind = `${pool.kind}_feats` as const;
  return {
    kind,
    key: pool.kind === "heritage" ? JSON.stringify([kind, pool.trait_key]) : kind,
  };
}
export function featSection(pool: ProgressionFeatGroupPool, label: string): Section {
  return { ...featDestination(pool), title: `${label} feats` };
}
export function needsSectionFamily(route: ProgressionRoute) {
  return (
    "mechanism" in route &&
    (route.mechanism.kind === "ancestry_feat" || route.mechanism.kind === "fixed_grant")
  );
}

export function accessSection(
  route: ProgressionRoute,
  incoming: boolean,
  family?: ProgressionFamilyView,
  fromLink = false,
): Section {
  switch (route.kind) {
    case "build_link":
      if (route.role === "membership")
        return section(incoming ? "providers" : "direct_options");
      if (incoming) return section("providers");
      return section(
        route.role === "decision" || route.role === "pool" || route.role === "provider"
          ? "choices"
          : "facts",
      );
    case "heritage_choice":
      return section(incoming ? "parent" : "heritage_choice");
    case "reference":
      return section(incoming ? "referenced_record" : "referenced_by");
    case "rank_increase":
      return section(incoming ? "previous_rank" : "rank_increase");
    case "effect": {
      // A focused read carries the receipt as an effect. Keep its section
      // stable when the ordinary declared occurrence arrives or is cached.
      const { effect } = route.outcome;
      if (effect.kind === "receive" && effect.value.lane === "declared")
        return section(incoming ? "granted_by" : "declared_grants");
      const { heading, reverse_heading } = route.outcome.presentation;
      return outcomeSection(incoming ? reverse_heading : heading);
    }
    case "companion_choice":
      return section(incoming ? "companion_sources" : "companion_choice");
    case "companion_access":
      return section(incoming ? "providers" : "companion_access");
    case "declared_grant":
      return section(incoming ? "granted_by" : "declared_grants");
  }
  // The graph service projects native ancestry access into links. Other
  // ancestry offers arrive through record_routes with the same mechanism.
  if (incoming)
    return section(
      fromLink && route.mechanism.kind === "ancestry_feat"
        ? "native_ancestry"
        : "providers",
    );
  const mechanism = route.mechanism;
  switch (mechanism.kind) {
    case "ancestry_feat": {
      const match = family?.feat_pools.find(
        ({ pool }) =>
          pool.kind === "heritage" && pool.trait_key === mechanism.trait_key,
      );
      return match ? featSection(match.pool, match.label) : section("ancestry_feats");
    }
    case "class_feat":
      return section("class_feats");
    case "archetype_feat":
      return section("archetype_feats");
    case "scheduled_grant":
      return section("class_features");
    case "class_choice":
      return section("class_choices");
    case "build_choice":
      return section("direct_options");
    case "class_archetype_choice":
      return section("class_archetype_entries");
    case "required_dedication":
      return section("class_archetype_dedication");
    case "selectable":
      return section(
        "selectable",
        mechanism.selection.kind === "adopted_ancestry_feat"
          ? "Ancestry feat access"
          : undefined,
      );
    case "multiclass_feat":
      return section("multiclass_feats");
    case "fixed_grant":
      return section(
        "fixed_grants",
        route.award?.spell_class
          ? route.award.spell_class + " class spells"
          : family?.details.kind === "archetype"
            ? "Granted by the dedication"
            : undefined,
      );
    case "declared_grant":
      switch (route.award?.receipt.spell?.kind) {
        case "cleric_list":
          return section("declared_grants", "Cleric spell list");
        case "devotion":
          return section("declared_grants", "Choose one devotion spell");
        default:
          return section("declared_grants");
      }
  }
}

export function featLevel(route: ProgressionRoute): number | null | undefined {
  if (!("mechanism" in route)) return;
  switch (route.mechanism.kind) {
    case "ancestry_feat":
    case "class_feat":
      return route.printed_level ?? null;
    case "archetype_feat":
      return routeLevel(route) ?? null;
  }
}

export function groupedSections<T>(
  items: readonly T[],
  describe: (item: T) => Section,
) {
  const groups = new Map<string, Section & { rows: T[] }>();
  for (const item of items) {
    const descriptor = describe(item);
    const group = groups.get(descriptor.key) ?? { ...descriptor, rows: [] };
    group.rows.push(item);
    groups.set(group.key, group);
  }
  return orderSections([...groups.values()]);
}

// The inspector orders relationships within a direction. List combines both
// directions, keeping ways to acquire the subject after what it enables.
const listOrder = {
  context: 0,
  effect: 1,
  change: 2,
  rank: 3,
  dependent: 4,
  option: 5,
  source: 6,
};

export type ListRole = keyof typeof listOrder;
const placement = {
  parent: { role: "context", rank: 10 },
  referenced_record: { role: "context", rank: 11 },
  previous_rank: { role: "context", rank: 12 },
  rank_increase: { role: "rank", rank: 13 },
  prerequisites: { role: "context", rank: 20 },
  native_ancestry: { role: "source", rank: 30 },
  providers: { role: "source", rank: 31 },
  skill_choices: { role: "source", rank: 32 },
  companion_sources: { role: "source", rank: 33 },
  granted_by: { role: "source", rank: 34 },
  conditional_choices: { role: "source", rank: 35 },
  conditional_grants: { role: "source", rank: 36 },
  removed_by: { role: "change", rank: 40 },
  replaced_by: { role: "change", rank: 41 },
  proficiency_changes: { role: "change", rank: 42 },
  spellcasting_changes: { role: "change", rank: 43 },
  speed_changes: { role: "change", rank: 44 },
  familiar_ability_limits: { role: "change", rank: 45 },
  investment_limits: { role: "change", rank: 46 },
  class_archetype_dedication: { role: "context", rank: 50 },
  class_features: { role: "effect", rank: 51 },
  fixed_grants: { role: "effect", rank: 52 },
  declared_grants: { role: "effect", rank: 53 },
  granted_features: { role: "effect", rank: 54 },
  outcomes: { role: "effect", rank: 55 },
  proficiencies: { role: "effect", rank: 55 },
  spellcasting: { role: "effect", rank: 56 },
  senses: { role: "effect", rank: 57 },
  languages: { role: "effect", rank: 58 },
  speeds: { role: "effect", rank: 59 },
  familiar_abilities: { role: "effect", rank: 60 },
  invested_item_limit: { role: "effect", rank: 61 },
  removed_features: { role: "effect", rank: 62 },
  replaced_features: { role: "effect", rank: 63 },
  facts: { role: "effect", rank: 64 },
  choices: { role: "option", rank: 78 },
  direct_options: { role: "option", rank: 79 },
  required_by: { role: "dependent", rank: 70 },
  referenced_by: { role: "dependent", rank: 71 },
  contributes_to: { role: "dependent", rank: 72 },
  heritage_choice: { role: "option", rank: 80 },
  class_choices: { role: "option", rank: 81 },
  class_archetype_entries: { role: "option", rank: 82 },
  feature_choices: { role: "option", rank: 83 },
  spell_choices: { role: "option", rank: 83.5 },
  companion_access: { role: "option", rank: 84 },
  companion_choice: { role: "option", rank: 85 },
  selectable: { role: "option", rank: 86 },
  multiclass_feats: { role: "option", rank: 87 },
  class_feats: { role: "option", rank: 90 },
  ancestry_feats: { role: "option", rank: 91 },
  heritage_feats: { role: "option", rank: 92 },
  archetype_feats: { role: "option", rank: 93 },
} satisfies Record<
  SectionKind | ProgressionOutcomeSectionKind,
  { role: ListRole; rank: number }
>;

type Placement = Pick<Section, "kind" | "outcome">;
function position(value: Placement) {
  return placement[value.outcome ?? value.kind];
}

export function listRole(value: Placement) {
  return position(value).role;
}

export function isOptionSection(value: Placement) {
  return listRole(value) === "option";
}

function compareSections(a: Placement, b: Placement) {
  return position(a).rank - position(b).rank;
}

export function orderSections<T extends Placement>(items: readonly T[]) {
  return [...items].sort(compareSections);
}

export function orderListSections<T extends Placement>(
  items: readonly T[],
  selectSource: boolean,
) {
  function group(item: Placement) {
    if (selectSource && item.kind === "providers") return -1;
    return listOrder[listRole(item)];
  }
  return [...items].sort((a, b) => group(a) - group(b) || compareSections(a, b));
}

import type {
  ProgressionFamilyView,
  ProgressionGrantView,
  ProgressionOutcomeSection,
  ProgressionGraphPageView,
  ProgressionFeatGroupPool,
  ProgressionPathAccessView,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";

export function presentation(route: ProgressionPathAccessView) {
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
      return { kind: "outcomes", key: "outcomes/" + kind, title: label };
  }
}

type OutcomePage = Pick<ProgressionGraphPageView, "grants" | "source_notes">;
export type OutcomeSection = Pick<OutcomePage, "grants"> & { notes?: string[] };

// A grant can have zero concrete destinations. Start with those grants in
// page order, then keep all remaining sections and any source-only notes.
export function withOutcomes<T>(
  groups: (Section & { rows: T[] })[],
  pages: readonly OutcomePage[],
): (Section & OutcomeSection & { rows: T[] })[] {
  const grants = pages.flatMap((page) => page.grants ?? []);
  const notes = pages.flatMap((page) => page.source_notes ?? []);
  type Result = Section & OutcomeSection & { rows: T[] };
  const map = new Map<string, Result>();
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
  return orderSections([...map.values()]);
}

export function featLevelLabel(level: number | null) {
  return level === null ? "Level not listed" : `Level ${level}`;
}

export const sectionTitles = {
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
  fixed_grants: "Granted feats and features",
  multiclass_feats: "Multiclass feat options",
  selectable: "Possible choices",
  declared_grants: "Grants",
  conditional_grants: "Conditional grants from",
  outcomes: "Proficiencies",
  companion_choice: "Companion choices",
  companion_sources: "Companion choices through",
  companion_access: "Companion access",
  referenced_record: "Referenced record",
  referenced_by: "Referenced by",
  class_feats: "Class feats",
  ancestry_feats: "Ancestry feats",
  archetype_feats: "Archetype feats",
  heritage_feats: "Heritage feats",
} as const;

export type SectionKind = keyof typeof sectionTitles;
export type Section = { kind: SectionKind; key: string; title: string };
export function section(
  kind: SectionKind,
  title: string = sectionTitles[kind],
): Section {
  return { kind, key: kind, title };
}
export function featSection(pool: ProgressionFeatGroupPool, label: string): Section {
  const kind = `${pool.kind}_feats` as const;
  return {
    kind,
    key: pool.kind === "heritage" ? JSON.stringify([kind, pool.trait_key]) : kind,
    title: `${label} feats`,
  };
}
export function needsSectionFamily(route: ProgressionPathAccessView) {
  return (
    "mechanism" in route &&
    (route.mechanism.kind === "ancestry_feat" || route.mechanism.kind === "fixed_grant")
  );
}

export function accessSection(
  route: ProgressionPathAccessView,
  incoming: boolean,
  family?: ProgressionFamilyView,
  fromLink = false,
): Section {
  switch (route.kind) {
    case "heritage_choice":
      return section(incoming ? "parent" : "heritage_choice");
    case "reference":
      return section(incoming ? "referenced_record" : "referenced_by");
    case "rank_increase":
      return section(incoming ? "previous_rank" : "rank_increase");
    case "effect": {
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
        family?.details.kind === "archetype" ? "Granted by the dedication" : undefined,
      );
    case "declared_grant":
      return section("declared_grants");
  }
}

export function featLevel(route: ProgressionPathAccessView): number | null | undefined {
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
const order = Object.keys(sectionTitles);
export function orderSections<T extends Section>(items: T[]) {
  return items.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind));
}

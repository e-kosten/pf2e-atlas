import type {
  ProgressionFamilyView,
  ProgressionGraphLinkView,
  ProgressionFeatGroupPool,
  ProgressionPathAccessView,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";

// List shows a single destination for named alternatives of one prompt.
// Preserve distinct producers, stages, restrictions and the graph's individual edges.
export function listConnections<T extends ProgressionGraphLinkView>(links: T[]): T[] {
  const groups = new Map<string, { index: number; labels: Set<string> }>();
  const rows: T[] = [];
  for (const link of links) {
    const { neighbor, route } = link;
    if (
      route.kind !== "proficiency_grant" ||
      !("outcome" in route) ||
      route.outcome?.kind !== "proficiency" ||
      !route.notes?.length
    ) {
      rows.push(link);
      continue;
    }
    const { option, ...grant } = route.outcome.value;
    if (grant.selection !== "named" || grant.producer == null || option == null) {
      rows.push(link);
      continue;
    }
    const [label, ...restrictions] = route.notes;
    const key = JSON.stringify([neighbor.subject, grant, restrictions]);
    const group = groups.get(key);
    if (group) {
      group.labels.add(label);
    } else {
      groups.set(key, { index: rows.length, labels: new Set([label]) });
      rows.push(link);
    }
  }
  for (const { index, labels } of groups.values()) {
    const row = rows[index];
    if (labels.size < 2 || !("notes" in row.route)) continue;
    const choices = [...labels];
    const last = choices.pop();
    const notes = [
      choices.join(", ") + " or " + last,
      ...(row.route.notes ?? []).slice(1),
    ];
    rows[index] = { ...row, route: { ...row.route, notes } };
  }
  return rows;
}

export function featLevelLabel(level: number | null) {
  return level === null ? "Level not listed" : `Level ${level}`;
}

export const sectionTitles = {
  heritage_choice: "Heritage choices",
  parent: "Heritage of",
  prerequisites: "Prerequisites",
  providers: "Available through",
  native_ancestry: "Ancestry access",
  granted_by: "Granted by",
  class_features: "Class features",
  class_choices: "Class choices",
  class_archetype_entries: "Class archetypes",
  class_archetype_dedication: "Required dedication",
  previous_rank: "Previous rank",
  rank_increase: "Rank increases",
  required_by: "Required by",
  fixed_grants: "Granted feats and features",
  multiclass_feats: "Multiclass feat options",
  selectable: "Possible choices",
  declared_grants: "Grants",
  conditional_grants: "Conditional grants from",
  outcomes: "Benefits and changes",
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
    case "proficiency_grant":
    case "effect":
      if (!incoming) return section("outcomes");
      return section(
        route.outcome?.kind === "deferred" ? "conditional_grants" : "providers",
      );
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
      return section("selectable");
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

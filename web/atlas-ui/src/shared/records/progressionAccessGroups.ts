import type { ProgressionRoute as Route } from "./progressionRoute";
import type {
  ProgressionGraphLinkView,
  ProgressionRecordIdentityView as Identity,
} from "../../generated/atlas";
import { accessSection } from "./progressionSections";
import { accessSelector, routeLevel } from "./progressionAccessPresentation";

export type AccessItem = {
  route?: Route;
  routes?: readonly Route[];
  identity?: Identity;
  label?: string;
};
export type AccessGroup<T> = {
  key: string;
  title: string;
  items: T[];
  fold: boolean;
  level?: number;
  restrictions?: Set<string>;
  ruleNotes?: { label: string; notes: string[] }[];
  mixedKinds: boolean;
  dedications?: Map<string, T[]>;
};

function category({ route, identity }: AccessItem) {
  if (!route) return;
  if (
    route.kind === "effect" &&
    route.outcome.effect.kind === "proficiency" &&
    identity
  ) {
    const title = {
      character_background: "Backgrounds",
      class: "Classes",
      class_feature: "Class features",
      feat: "Feats",
      ancestry: "Ancestries",
      heritage: "Heritages",
      other: undefined,
    }[identity.category];
    if (title) return { key: "skill:" + identity.category, title };
  }
  if (!("mechanism" in route)) return;
  const level = routeLevel(route);
  const { mechanism } = route;
  switch (mechanism.kind) {
    case "class_feat":
      if (route.route_level?.kind === "printed" && level != null)
        return { key: "class:" + level, title: "Classes", level };
      break;
    case "archetype_feat":
      if (route.route_level?.kind === "offered" && level != null)
        return {
          key: "archetype:" + level,
          title: "Archetypes",
          level,
        };
      break;
    case "multiclass_feat":
      return {
        key: "multiclass",
        title: "Multiclass",
        dedication: mechanism.selector.dedication,
      };
    case "fixed_grant":
      if (route.award?.spell_group && route.award.spell_budget)
        return {
          key: "spell:" + (route.award.spell_budget ?? route.id),
          title: [route.award.spell_group, route.award.spell_group_note]
            .filter(Boolean)
            .join(" · "),
        };
      if (route.award?.receipt.spell) return { key: "spells", title: "Spells" };
      return { key: "fixed", title: "Fixed grants" };
    case "build_choice":
      return { key: "choices", title: "Choices" };
    case "declared_grant":
      return route.kind === "offer"
        ? { key: "choices", title: "Choices" }
        : { key: "declared", title: "Declared grants" };
  }
}

// Operates on one loaded section after the caller resolves its occurrences.
// Items stay intact, including repeated grants and routes to the same record.
export function accessGroups<T>(
  rows: readonly T[],
  describe: (row: T) => AccessItem,
): AccessGroup<T>[] {
  if (rows.length <= 8) return [];
  const groups = new Map<string, AccessGroup<T>>();
  const kinds = new Map<string, string>();
  for (const row of rows) {
    const item = describe(row);
    const bucket = category(item) ?? {
      key: "other",
      title: "Other connections",
    };
    let group = groups.get(bucket.key);
    if (!group) {
      group = {
        key: bucket.key,
        title: bucket.title,
        level: bucket.level,
        items: [],
        fold: false,
        mixedKinds: false,
      };
      groups.set(bucket.key, group);
    }
    if (item.identity) {
      const kind = kinds.get(bucket.key);
      if (!kind) kinds.set(bucket.key, item.identity.kind);
      else if (kind !== item.identity.kind) group.mixedKinds = true;
    }
    group.items.push(row);
    const route = item.route;
    if (route && "mechanism" in route && route.mechanism.kind === "multiclass_feat") {
      const selector = route.mechanism.selector;
      for (const note of selector.restrictions ?? []) {
        const restrictions = (group.restrictions ??= new Set());
        restrictions.add(item.label ? item.label + " · " + note : note);
      }
    }
    if (bucket.key.startsWith("skill:") && route) {
      // The service has already interpreted each grant. Preserve the notes on
      // all of a provider's picks, including later stages of the same choice.
      const notes = [
        ...new Set((item.routes ?? [route]).flatMap((path) => path.notes ?? [])),
      ];
      if (notes.length)
        (group.ruleNotes ??= []).push({ label: item.label ?? "", notes });
    }
    if (bucket.dedication) {
      const dedications = (group.dedications ??= new Map<string, T[]>());
      const options = dedications.get(bucket.dedication) ?? [];
      options.push(row);
      dedications.set(bucket.dedication, options);
    }
    group.fold =
      group.items.length > 5 &&
      (bucket.key === "multiclass" || bucket.key.startsWith("skill:"));
  }
  const level = (row: T) =>
    accessSelector(describe(row).route)?.selector_level ?? Infinity;
  for (const options of groups.get("multiclass")?.dedications?.values() ?? []) {
    options.sort((a, b) => level(a) - level(b));
  }
  if (groups.size === 1 && groups.has("other")) return [];
  return [...groups.values()];
}

export function groupLabel<T>(
  { key, title, items, dedications, level }: AccessGroup<T>,
  partial: boolean,
) {
  if (key.startsWith("spell:")) return title;
  if (partial) return level != null ? `${title} · Offered at level ${level}` : title;
  const count = items.length;
  if (level != null) return `${title} (${count}) · Offered at level ${level}`;
  const suffix = dedications
    ? ` ${count === 1 ? "option" : "options"} from ${dedications.size} ${dedications.size === 1 ? "dedication" : "dedications"}`
    : "";
  return `${title} · ${count}${suffix}`;
}

export function accessGroupKey(scope: string | undefined, group: string) {
  return JSON.stringify([scope, group]);
}

// The expanded bookmark is already scoped to the generation, visit and subject.
// Open the group containing the record the reader just followed from.
// The provider may appear on any page. A deliberate fold wins on later
// appends and when the originating visit is restored.
export type ProviderDisclosures = {
  origin?: string;
  overrides: Record<string, boolean>;
};

export function expandedProviderGroups(
  links: readonly ProgressionGraphLinkView[],
  { origin, overrides }: ProviderDisclosures,
) {
  const keys = new Set<string>();
  for (const { neighbor, route } of links) {
    if (neighbor.subject.kind !== "record" || neighbor.subject.record_key !== origin)
      continue;
    const group = category({ route, identity: neighbor.identity });
    if (group) keys.add(accessGroupKey(accessSection(route, true).key, group.key));
  }
  for (const [key, open] of Object.entries(overrides)) {
    if (open) keys.add(key);
    else keys.delete(key);
  }
  return [...keys];
}

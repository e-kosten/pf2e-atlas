import type {
  ProgressionPathAccessView as Route,
  ProgressionRecordIdentityView as Identity,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";

export type AccessItem = { route?: Route; identity?: Identity };
export type AccessGroup<T> = {
  key: string;
  title: string;
  items: T[];
  fold: boolean;
  level?: number;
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
      return { key: "fixed", title: "Fixed grants" };
    case "declared_grant":
      return { key: "declared", title: "Declared grants" };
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
  if (groups.size === 1 && groups.has("other")) return [];
  return [...groups.values()];
}

export function groupLabel<T>(
  { title, items, dedications, level }: AccessGroup<T>,
  partial: boolean,
) {
  const count = items.length;
  if (level != null)
    return `${title} (${count}${partial ? " loaded" : ""}) · Offered at level ${level}`;
  const suffix = dedications
    ? ` ${count === 1 ? "option" : "options"} from ${dedications.size} ${dedications.size === 1 ? "dedication" : "dedications"}`
    : "";
  return `${title} · ${count}${suffix}${partial ? " loaded" : ""}`;
}

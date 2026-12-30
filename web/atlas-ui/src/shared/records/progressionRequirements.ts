import { recordNavigationIdentity } from "./recordNavigationIdentity";
import type { ProgressionRequirementView } from "../../generated/atlas";

export function requirementChildren({ body }: ProgressionRequirementView) {
  return body.kind === "all_of" || body.kind === "any_of" ? body.children : [];
}

export function flatPrerequisites(entries: ProgressionRequirementView[]) {
  const [first] = entries;
  if (entries.length !== 1) return;
  if (first.body.kind === "all_of") {
    if (first.body.children.every((entry) => requirementChildren(entry).length === 0))
      return first.body.children;
  } else if (requirementChildren(first).length === 0) {
    return entries;
  }
}

// Rust admits the leaves. Their canonical subject and exact read destination
// identify the same fact across independent authored occurrences.
export function sharedPrerequisite(item: ProgressionRequirementView) {
  if (!item.shareable || item.destination) return;
  if (item.navigation)
    return recordNavigationIdentity(item.navigation.record_key, item.navigation);
  if (item.subject_key) return "requirement:" + item.subject_key;
}

export function qualifiedRecord({ body }: ProgressionRequirementView) {
  return body.kind === "record" && body.qualification === "other";
}

export function* walkProgressionRequirements(
  roots: readonly ProgressionRequirementView[],
): Generator<ProgressionRequirementView> {
  for (const requirement of roots) {
    yield requirement;
    yield* walkProgressionRequirements(requirementChildren(requirement));
  }
}

// Keep the first occurrence’s position while gathering later dependents of
// the same typed condition, including continuations. Do not parse captions.
export function conditionRows<T>(
  rows: readonly T[],
  condition: (row: T) => string | undefined,
) {
  type Item = { row: T; first: boolean; key?: string };
  const groups: Item[][] = [];
  const indexed = new Map<string, Item[]>();
  for (const row of rows) {
    const key = condition(row);
    const group = key && indexed.get(key);
    if (group) group.push({ row, first: false, key });
    else {
      const newGroup = [{ row, first: true, key }];
      groups.push(newGroup);
      if (key) indexed.set(key, newGroup);
    }
  }
  return groups.flat();
}

export function prerequisiteKey(item: ProgressionRequirementView) {
  if (item.destination) return;
  if (item.subject_key) return item.subject_key;
  if (item.body.kind === "record" && !qualifiedRecord(item))
    return `record:${item.body.record_key}`;
}

export function alsoRequires(
  requirements: ProgressionRequirementView[],
  condensableMatch: string | undefined,
  shownPrerequisiteKeys?: ReadonlySet<string>,
) {
  if (condensableMatch === undefined) return;
  return flatPrerequisites(requirements)?.filter((leaf) => {
    const key = prerequisiteKey(leaf);
    return (
      leaf.path !== condensableMatch &&
      (key === undefined || !shownPrerequisiteKeys?.has(key))
    );
  });
}

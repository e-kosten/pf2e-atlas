import type { ProgressionRequirementView } from "../../generated/atlas";

export function requirementChildren({ body }: ProgressionRequirementView) {
  return body.kind === "all_of" || body.kind === "any_of" ? body.children : [];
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

import type { ProgressionRequirementView } from "../../generated/atlas";

export function* walkProgressionRequirements(
  roots: readonly ProgressionRequirementView[],
): Generator<ProgressionRequirementView> {
  for (const requirement of roots) {
    yield requirement;
    yield* walkProgressionRequirements(requirement.children);
  }
}

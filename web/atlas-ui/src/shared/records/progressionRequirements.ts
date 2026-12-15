import type { ProgressionRequirementView } from "../../generated/atlas";

export function requirementChildren({ body }: ProgressionRequirementView) {
  return body.kind === "all_of" || body.kind === "any_of" ? body.children : [];
}

export function qualifiedRecord({ body }: ProgressionRequirementView) {
  return (
    body.kind === "record" &&
    (body.qualification === "muse" || body.qualification === "other")
  );
}

export function* walkProgressionRequirements(
  roots: readonly ProgressionRequirementView[],
): Generator<ProgressionRequirementView> {
  for (const requirement of roots) {
    yield requirement;
    yield* walkProgressionRequirements(requirementChildren(requirement));
  }
}

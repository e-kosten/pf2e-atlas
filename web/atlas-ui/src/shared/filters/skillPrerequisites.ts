import type { QueryPredicate } from "../../generated/atlas";
import { sentenceCase } from "../ui/labels";

export const SKILL_PREREQUISITES = "feat.skill_prerequisites";

export type SkillPrerequisiteSelection = { skill: string; rank?: string };

export function skillPrerequisiteSelection(
  clause: QueryPredicate | null,
): SkillPrerequisiteSelection | null {
  if (clause?.kind !== "exists" || clause.collection !== SKILL_PREREQUISITES)
    return null;
  const members =
    clause.predicate.kind === "all_of" ? clause.predicate.children : [clause.predicate];
  let skill: string | undefined;
  let rank: string | undefined;
  for (const member of members) {
    if (
      member.kind !== "compare" ||
      member.op !== "eq" ||
      typeof member.value !== "string"
    )
      return null;
    if (member.field === "skill" && !skill) skill = member.value;
    else if (member.field === "rank" && !rank) rank = member.value;
    else return null;
  }
  return skill ? { skill, rank } : null;
}

export function skillPrerequisitePredicate({
  skill,
  rank,
}: SkillPrerequisiteSelection): QueryPredicate {
  const skillCondition: QueryPredicate = {
    kind: "compare",
    field: "skill",
    op: "eq",
    value: skill,
  };
  return {
    kind: "exists",
    collection: SKILL_PREREQUISITES,
    scope_id: crypto.randomUUID(),
    predicate: rank
      ? {
          kind: "all_of",
          children: [
            skillCondition,
            { kind: "compare", field: "rank", op: "eq", value: rank },
          ],
        }
      : skillCondition,
  };
}

export function skillPrerequisiteLabel(
  clause: QueryPredicate | null,
): string | undefined {
  const match = skillPrerequisiteSelection(clause);
  if (!match) return undefined;
  return [match.rank, match.skill]
    .filter((value): value is string => !!value)
    .map(sentenceCase)
    .join(" ");
}

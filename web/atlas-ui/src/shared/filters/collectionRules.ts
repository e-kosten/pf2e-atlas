import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import {
  BOOLEAN_CONDITION,
  PROFICIENCY_GRANTS,
  PROGRESSION_EFFECTS,
} from "./queryBuilder";

/** A single input cannot express a nested alternative, negation, or excluded member. */
export function positiveMembers(query: RuleGroupType): RuleType[] | undefined {
  if (query.combinator !== "and" || query.not) return;
  const rules: RuleType[] = [];
  for (const rule of query.rules) {
    if ("rules" in rule || rule.meta?.atlasExcluded) return;
    rules.push(rule);
  }
  return rules;
}
export const orderedMembers = new Map([
  [
    PROFICIENCY_GRANTS,
    ["subject", "rank", "selection", "duration", "timing", "earliest_level", "level"],
  ],
  [
    PROGRESSION_EFFECTS,
    [
      "target",
      "operation",
      "contributor",
      "selection",
      "duration",
      "timing",
      "earliest_level",
      "level",
    ],
  ],
]);

// Complex imported predicates keep the full nested editor. Never flatten an
// alternative or omit a second restriction on the same member.
export function compactOutcome(scope: string, query: RuleGroupType): boolean {
  const members = orderedMembers.get(scope);
  const rules = positiveMembers(query);
  if (!members || !rules) return false;
  const seen = new Set<string>();
  return rules.every((rule) => {
    if (seen.has(rule.field)) return false;
    seen.add(rule.field);
    if (rule.field === BOOLEAN_CONDITION)
      return rules.length === 1 && rule.operator === "constant" && rule.value === true;
    const path = members.find((member) => scope + "[]." + member === rule.field);
    if (!path) return false;
    if (path === "timing" || path === "earliest_level") {
      if (seen.has("timing")) return false;
      seen.add("timing");
      return path === "timing"
        ? rule.operator === "eq" && rule.value === "acquisition"
        : ["eq", "lte", "gt"].includes(rule.operator);
    }
    return (
      rule.operator === "eq" ||
      ((path === "rank" || path === "level") && ["gte", "lte"].includes(rule.operator))
    );
  });
}

export function isCompactCollection(
  field: FilterEditorFieldView,
  query: RuleGroupType,
): boolean {
  const control = field.collection_control;
  const rules = positiveMembers(query);
  if (!control || !rules) return false;
  if (rules.length === 1) {
    const rule = rules[0];
    if (
      rule.field === BOOLEAN_CONDITION &&
      rule.operator === "constant" &&
      rule.value === true
    )
      return true;
  }
  const seen = new Set<string>();
  return rules.every((rule) => {
    if (seen.has(rule.field)) return false;
    seen.add(rule.field);
    return (
      (rule.field === control.category_field_id &&
        (rule.operator === "eq" ||
          (!control.qualifier_field_id && rule.operator === "in"))) ||
      (rule.field === control.qualifier_field_id && rule.operator === "eq") ||
      (rule.field === control.amount_field_id &&
        ["eq", "neq", "gt", "gte", "lt", "lte", "in"].includes(rule.operator))
    );
  });
}

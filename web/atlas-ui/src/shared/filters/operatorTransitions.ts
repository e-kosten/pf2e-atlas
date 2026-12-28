import type { FilterEditorFieldView, FilterOperandView } from "../../generated/atlas";
import {
  emptyGroup,
  isBuilderGroup,
  PROFICIENCY_GRANTS,
  PROGRESSION_EFFECTS,
  type PredicateRule,
} from "./queryBuilder";

const scalar = (value: unknown): value is string | number | boolean =>
  typeof value === "string" || typeof value === "boolean" || typeof value === "number";

function emptyOperand(operand: FilterOperandView): unknown {
  switch (operand) {
    case "scalar":
    case "state":
      return "";
    case "list":
      return [];
    case "range":
      return ["", ""];
    case "predicate":
      return emptyGroup();
  }
}

/** Adapt only the operand shapes supplied by the authoritative editor catalog. */
export function transitionOperand(
  previous: FilterOperandView | null,
  next: FilterOperandView,
  value: unknown,
): unknown {
  if (previous === next) {
    switch (next) {
      case "scalar":
      case "state":
        return scalar(value) ? value : emptyOperand(next);
      case "list":
        return Array.isArray(value) && value.every(scalar) ? value : emptyOperand(next);
      case "range":
        return Array.isArray(value) && value.length === 2 && value.every(scalar)
          ? value
          : emptyOperand(next);
      case "predicate":
        return isBuilderGroup(value) ? value : emptyOperand(next);
    }
  }
  if (previous === "scalar" && next === "list" && scalar(value))
    return value === "" ? [] : [value];
  if (
    previous === "list" &&
    next === "scalar" &&
    Array.isArray(value) &&
    value.length === 1 &&
    scalar(value[0])
  )
    return value[0];
  return emptyOperand(next);
}

function excludedLabel(operator: string, label: string, outcome: boolean) {
  switch (operator) {
    case "exists":
      return outcome ? "doesn’t match" : "has no";
    case "in":
      return "is none of";
    case "eq":
      return "is not";
    case "neq":
      return "is";
    case "includes":
      return "excludes";
    case "includes_all":
      return "doesn’t include all";
    default:
      return "not " + label;
  }
}

export function operatorChoices(
  field: FilterEditorFieldView | undefined,
  current: string | undefined,
  excluded: boolean,
) {
  if (!field) return [];
  const operators = field.operators.filter(
    ({ operator }) => operator !== "state" || current === "state",
  );
  const outcome =
    field.definition.id === PROFICIENCY_GRANTS ||
    field.definition.id === PROGRESSION_EFFECTS;
  const options = operators.map(({ operator, label }) => ({
    value: operator,
    label:
      operator === "exists"
        ? outcome
          ? "matches"
          : "has"
        : operator === "excludes_any"
          ? "includes none"
          : label,
  }));
  for (const { operator, label } of operators) {
    if (
      operator === "in" ||
      operator === "exists" ||
      (excluded && operator === current)
    )
      options.push({
        value: "not:" + operator,
        label: excludedLabel(operator, label, outcome),
      });
  }
  return options;
}

export function selectOperator(rule: PredicateRule, next: string): PredicateRule {
  const negate = next.startsWith("not:");
  return {
    ...rule,
    operator: negate ? next.slice(4) : next,
    meta: { ...rule.meta, atlasExcluded: negate },
  };
}

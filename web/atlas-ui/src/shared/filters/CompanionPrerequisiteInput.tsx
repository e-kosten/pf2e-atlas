import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import {
  BOOLEAN_CONDITION,
  COMPANION_PREREQUISITES,
  type PredicateRule,
} from "./queryBuilder";

export const companionCategoryField = COMPANION_PREREQUISITES + "[].category";
const anyCompanion = "any";

export function compactCompanionSelection(
  query: RuleGroupType,
  field: FilterEditorFieldView,
): { value?: string } | undefined {
  if (query.combinator !== "and" || query.not) return;
  const rules: PredicateRule[] = [];
  for (const rule of query.rules) {
    if ("rules" in rule || rule.meta?.atlasExcluded) return;
    rules.push(rule);
  }
  const [first] = rules;
  if (!first) return {};
  if (
    rules.length === 1 &&
    first.field === BOOLEAN_CONDITION &&
    first.operator === "constant" &&
    first.value === true
  )
    return { value: anyCompanion };
  if (rules.length !== 2 || rules.some((rule) => rule.field !== companionCategoryField))
    return;
  const category = rules.find((rule) => rule.operator === "eq");
  if (
    category &&
    typeof category.value === "string" &&
    field.choices.some((choice) => choice.value === category.value) &&
    rules.some((rule) => rule.operator === "state" && rule.value === "value")
  )
    return { value: category.value };
}

export function CompanionPrerequisiteInput({
  field,
  query,
  selection,
  disabled,
  onChange,
}: {
  field: FilterEditorFieldView;
  query: RuleGroupType;
  selection: { value?: string };
  disabled?: boolean;
  onChange: (query: RuleGroupType) => void;
}) {
  const options = [
    { value: anyCompanion, label: "Any companion requirement" },
    ...field.choices.flatMap(({ value, label }) =>
      typeof value === "string" ? [{ value, label }] : [],
    ),
  ];

  function rule(field: string, operator: string, value: string | boolean): RuleType {
    const previous = (query.rules as RuleType[]).find(
      (candidate) => candidate.field === field && candidate.operator === operator,
    );
    return { id: previous?.id ?? crypto.randomUUID(), field, operator, value };
  }

  function select(value: string | undefined) {
    if (value === selection.value) return;
    let rules: RuleType[] = [];
    if (value === anyCompanion) {
      rules = [rule(BOOLEAN_CONDITION, "constant", true)];
    } else if (value) {
      // An unclassified companion still matches Any, but is a false match here.
      rules = [
        rule(companionCategoryField, "state", "value"),
        rule(companionCategoryField, "eq", value),
      ];
    }
    onChange({ ...query, rules });
  }

  return (
    <CompactSelect
      aria-label={field.label}
      placeholder="Choose companion type…"
      virtual={false}
      allowClear
      options={options}
      value={selection.value}
      disabled={disabled}
      onChange={select}
    />
  );
}

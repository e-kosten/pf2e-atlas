import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import {
  BOOLEAN_CONDITION,
  CASTING_PREREQUISITES,
  COMPANION_PREREQUISITES,
} from "./queryBuilder";
import { positiveMembers } from "./collectionRules";

export function isPrerequisite(field: string) {
  return (
    field === "feat.skill_prerequisites" ||
    field === "feat.attribute_prerequisites" ||
    field === CASTING_PREREQUISITES ||
    field === COMPANION_PREREQUISITES
  );
}

const requirementField = CASTING_PREREQUISITES + "[].requirement";
const slotsField = CASTING_PREREQUISITES + "[].spell_slots";
export const spellField = CASTING_PREREQUISITES + "[].spell";
const accessField = CASTING_PREREQUISITES + "[].access";

export const modes = [
  { value: "any", label: "Any casting requirement" },
  { value: "slots", label: "Spell slots" },
  { value: "focus", label: "Focus pool" },
  { value: "named", label: "Any named spell" },
  { value: "spell", label: "Specific spell" },
] as const;
export const accessOptions = [
  { value: "in_repertoire", label: "In repertoire" },
  { value: "from_spell_slot", label: "From a spell slot" },
  { value: "granted", label: "Granted spell" },
];

type CastingMode = (typeof modes)[number]["value"];
export type CastingSelection = {
  mode?: CastingMode;
  spell?: RuleType;
  access?: string;
};

export function compactCastingSelection(
  query: RuleGroupType,
): CastingSelection | undefined {
  const rules = positiveMembers(query);
  if (!rules) return;
  const [only] = rules;
  if (!only) return {};
  if (rules.length === 1) {
    if (
      only.field === BOOLEAN_CONDITION &&
      only.operator === "constant" &&
      only.value === true
    )
      return { mode: "any" };
    if (only.field === slotsField && only.operator === "eq" && only.value === true)
      return { mode: "slots" };
    if (only.field === requirementField && only.operator === "eq") {
      if (only.value === "focus_pool") return { mode: "focus" };
      if (only.value === "named_spell") return { mode: "named" };
    }
    if (only.field === spellField && only.operator === "eq" && only.value === "")
      return { mode: "spell", spell: only };
  }
  const spell = rules.find(
    (rule) => rule.field === spellField && rule.operator === "eq",
  );
  const access = rules.find(
    (rule) => rule.field === accessField && rule.operator === "eq",
  );
  const hasValueGuard = (field: string) =>
    rules.some(
      (rule) =>
        rule.field === field && rule.operator === "state" && rule.value === "value",
    );
  if (
    spell &&
    typeof spell.value === "string" &&
    spell.value &&
    hasValueGuard(spellField) &&
    (access
      ? rules.length === 4 &&
        !!access.value &&
        accessOptions.some((option) => option.value === access.value) &&
        hasValueGuard(accessField)
      : rules.length === 2)
  )
    return { mode: "spell", spell, access: access?.value };
}

export const companionCategoryField = COMPANION_PREREQUISITES + "[].category";
export const anyCompanion = "any";

export function compactCompanionSelection(
  query: RuleGroupType,
  field: FilterEditorFieldView,
): { value?: string } | undefined {
  const rules = positiveMembers(query);
  if (!rules) return;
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

function memberRule(
  query: RuleGroupType,
  field: string,
  operator: string,
  value: string | boolean,
): RuleType {
  const previous = query.rules.find(
    (candidate) =>
      "field" in candidate &&
      candidate.field === field &&
      candidate.operator === operator,
  );
  return { id: previous?.id ?? crypto.randomUUID(), field, operator, value };
}

export function castingModeQuery(
  query: RuleGroupType,
  next: CastingMode,
): RuleGroupType {
  const ruleByMode: Record<CastingMode, [string, string, string | boolean]> = {
    any: [BOOLEAN_CONDITION, "constant", true],
    slots: [slotsField, "eq", true],
    focus: [requirementField, "eq", "focus_pool"],
    named: [requirementField, "eq", "named_spell"],
    spell: [spellField, "eq", ""],
  };
  return { ...query, rules: [memberRule(query, ...ruleByMode[next])] };
}

export function castingSpellQuery(
  query: RuleGroupType,
  key: string,
  route?: string,
): RuleGroupType {
  // A guard makes an absent authored operand a false match even in a negated group.
  const rules = [memberRule(query, spellField, "eq", key)];
  if (key) {
    rules.push(memberRule(query, spellField, "state", "value"));
    if (route)
      rules.push(
        memberRule(query, accessField, "eq", route),
        memberRule(query, accessField, "state", "value"),
      );
  }
  return { ...query, rules };
}

export function companionQuery(
  query: RuleGroupType,
  value: string | undefined,
): RuleGroupType {
  let rules: RuleType[] = [];
  if (value === anyCompanion) {
    rules = [memberRule(query, BOOLEAN_CONDITION, "constant", true)];
  } else if (value) {
    // An unclassified companion still matches Any, but is a false match here.
    rules = [
      memberRule(query, companionCategoryField, "state", "value"),
      memberRule(query, companionCategoryField, "eq", value),
    ];
  }
  return { ...query, rules };
}

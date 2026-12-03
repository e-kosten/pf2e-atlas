import { Tag } from "antd";
import { useRef } from "react";
import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import { FilterValueInput } from "./FilterValueInput";
import type { FilterPanelState } from "./filterControls";
import { BOOLEAN_CONDITION, CASTING_PREREQUISITES } from "./queryBuilder";
import { existingClauseId } from "./useFilterDiscovery";

const requirementField = CASTING_PREREQUISITES + "[].requirement";
const slotsField = CASTING_PREREQUISITES + "[].spell_slots";
const spellField = CASTING_PREREQUISITES + "[].spell";
const accessField = CASTING_PREREQUISITES + "[].access";

const modes = [
  { value: "any", label: "Any casting requirement" },
  { value: "slots", label: "Spell slots" },
  { value: "focus", label: "Focus pool" },
  { value: "named", label: "Any named spell" },
  { value: "spell", label: "Specific spell" },
] as const;
const accessOptions = [
  { value: "in_repertoire", label: "In repertoire" },
  { value: "from_spell_slot", label: "From a spell slot" },
  { value: "granted", label: "Granted spell" },
];

type CastingMode = (typeof modes)[number]["value"];
type Selection = {
  mode?: CastingMode;
  spell?: RuleType;
  access?: string;
};

export function compactCastingSelection(query: RuleGroupType): Selection | undefined {
  if (query.combinator !== "and" || query.not) return;
  const rules: RuleType[] = [];
  for (const rule of query.rules) {
    if ("rules" in rule || rule.meta?.atlasExcluded) return;
    rules.push(rule);
  }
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

export function CastingPrerequisiteInput({
  selection,
  field,
  query,
  workspace,
  canAddFacet,
  excluded,
  disabled,
  onChange,
}: {
  selection: Selection;
  field: FilterEditorFieldView;
  query: RuleGroupType;
  workspace: FilterPanelState;
  canAddFacet: boolean;
  excluded: boolean;
  disabled?: boolean;
  onChange: (query: RuleGroupType) => void;
}) {
  const { mode, spell, access } = selection;
  const spellControl = useRef<HTMLDivElement>(null);
  const accessLabel = accessOptions.find((option) => option.value === access)?.label;
  function rule(field: string, operator: string, value: string | boolean): RuleType {
    const previous = (query.rules as RuleType[]).find(
      (candidate) => candidate.field === field && candidate.operator === operator,
    );
    return { id: previous?.id ?? crypto.randomUUID(), field, operator, value };
  }

  function selectMode(next: CastingMode) {
    if (mode === next) return;
    const ruleByMode: Record<CastingMode, [string, string, string | boolean]> = {
      any: [BOOLEAN_CONDITION, "constant", true],
      slots: [slotsField, "eq", true],
      focus: [requirementField, "eq", "focus_pool"],
      named: [requirementField, "eq", "named_spell"],
      spell: [spellField, "eq", ""],
    };
    onChange({ ...query, rules: [rule(...ruleByMode[next])] });
  }

  function selectSpell(key: string, route: string | undefined) {
    // A guard makes an absent authored operand a false match even in a negated group.
    const rules = [rule(spellField, "eq", key)];
    if (key) {
      rules.push(rule(spellField, "state", "value"));
      if (route)
        rules.push(rule(accessField, "eq", route), rule(accessField, "state", "value"));
    }
    onChange({ ...query, rules });
  }

  const clauseId = spell?.id ?? null;
  const context = workspace.filterDiscoveryContext;
  const countContext = context && {
    ...context,
    expected_artifact_generation:
      context.expected_artifact_generation ??
      workspace.filterEditor?.artifact_generation,
  };
  const countsEnabled =
    !excluded &&
    workspace.filterCountsEnabled !== false &&
    (canAddFacet || !!existingClauseId(workspace.filterDiscoveryContext, clauseId));
  return (
    <div className="filter-collection-compact">
      <div className="filter-casting-operands">
        <CompactSelect
          aria-label="Casting requirement"
          placeholder="Choose requirement…"
          virtual={false}
          options={[...modes]}
          value={mode}
          disabled={disabled}
          onChange={(next) => {
            const choice = modes.find((entry) => entry.value === next);
            if (choice) selectMode(choice.value);
          }}
        />
        {mode === "spell" && (
          <div className="filter-casting-spell" ref={spellControl}>
            <FilterValueInput
              field={field}
              operator="eq"
              value={spell?.value}
              onChange={(value) =>
                selectSpell(typeof value === "string" ? value : "", access)
              }
              scope={workspace.vocabularyScope ?? { kind: "artifact" }}
              countContext={countContext}
              allowUnaddressedMember={canAddFacet && !spell?.value}
              countQueryKey={workspace.filterCountQueryKey}
              countLimit={workspace.filterEditor?.limits.literal_list ?? 0}
              clauseId={clauseId}
              countsEnabled={countsEnabled}
            />
          </div>
        )}
      </div>
      {spell?.value && accessLabel && (
        <Tag
          className="filter-casting-access"
          closable={!disabled && { "aria-label": "Remove spell access requirement" }}
          onClose={(event) => {
            event.preventDefault();
            restoreOverlayFocus(
              () => spellControl.current?.querySelector("button") ?? null,
              event.currentTarget,
            );
            selectSpell(String(spell.value), undefined);
          }}
        >
          {accessLabel}
        </Tag>
      )}
    </div>
  );
}

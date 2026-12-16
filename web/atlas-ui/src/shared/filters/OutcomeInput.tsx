import { Select, Typography } from "antd";
import { useState } from "react";
import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView, FilterEditorView } from "../../generated/atlas";
import type { FilterPanelState } from "./filterControls";
import { FilterValueInput } from "./FilterValueInput";
import { existingClauseId } from "./useFilterDiscovery";
import {
  BOOLEAN_CONDITION,
  PROFICIENCY_GRANTS,
  PROGRESSION_EFFECTS,
  numericLiteral,
} from "./queryBuilder";

const orderedMembers = new Map([
  [PROFICIENCY_GRANTS, ["subject", "rank", "selection", "duration", "level"]],
  [PROGRESSION_EFFECTS, ["target", "operation", "selection", "duration", "level"]],
]);

// Complex imported predicates keep the full nested editor. Never flatten an
// alternative or omit a second restriction on the same member.
export function compactOutcome(scope: string, query: RuleGroupType): boolean {
  const members = orderedMembers.get(scope);
  if (!members || query.combinator !== "and" || query.not) return false;
  const seen = new Set<string>();
  return query.rules.every((rule) => {
    if ("rules" in rule || rule.meta?.atlasExcluded || seen.has(rule.field))
      return false;
    seen.add(rule.field);
    if (rule.field === BOOLEAN_CONDITION)
      return (
        query.rules.length === 1 && rule.operator === "constant" && rule.value === true
      );
    const path = members.find((member) => scope + "[]." + member === rule.field);
    if (!path) return false;
    return (
      rule.operator === "eq" ||
      ((path === "rank" || path === "level") && ["gte", "lte"].includes(rule.operator))
    );
  });
}

export function OutcomeInput({
  field,
  editor,
  workspace,
  query,
  excluded,
  canAddFacet,
  onChange,
}: {
  field: FilterEditorFieldView;
  editor: FilterEditorView;
  workspace: FilterPanelState;
  query: RuleGroupType;
  excluded: boolean;
  canAddFacet: boolean;
  onChange: (query: RuleGroupType) => void;
}) {
  const [comparisons, setComparisons] = useState<Record<string, string>>({});
  const paths = orderedMembers.get(field.definition.id) ?? [];
  const members = editor.groups
    .flatMap((group) => group.fields)
    .filter((member) => member.definition.scope === field.definition.id)
    .sort(
      (a, b) => paths.indexOf(a.definition.path) - paths.indexOf(b.definition.path),
    );
  const context = workspace.filterDiscoveryContext;
  const countContext = context && {
    ...context,
    expected_artifact_generation:
      context.expected_artifact_generation ?? editor.artifact_generation,
  };
  const rules = (query.rules as RuleType[]).filter(
    (rule) => rule.field !== BOOLEAN_CONDITION,
  );
  return (
    <div className="filter-collection-compact">
      {field.help && <Typography.Text type="secondary">{field.help}</Typography.Text>}
      {query.rules.length > 0 && rules.length === 0 && (
        <Typography.Text>
          {field.definition.id === PROFICIENCY_GRANTS
            ? "Any proficiency"
            : "Any indexed effect"}
        </Typography.Text>
      )}
      {members.map((member) => {
        const id = member.definition.id;
        const rule = rules.find((entry) => entry.field === id);
        // An unaddressed member would add an independent exists condition,
        // so it is only meaningful before choosing the first operand.
        const canStart = canAddFacet && rules.length === 0;
        const clauseId = rule?.id ?? null;
        const operator = rule?.operator ?? comparisons[id] ?? "eq";
        const options = member.operators.filter((item) =>
          ["eq", "gte", "lte"].includes(item.operator),
        );
        function update(op: string, value: unknown) {
          const next = {
            id: rule?.id ?? crypto.randomUUID(),
            field: id,
            operator: op,
            value,
          };
          onChange({
            ...query,
            rules:
              value === "" || value == null
                ? rules.filter((entry) => entry !== rule)
                : rule
                  ? rules.map((entry) => (entry === rule ? next : entry))
                  : [...rules, next],
          });
        }
        let error: string | undefined;
        if (member.definition.field_type === "number" && rule) {
          try {
            numericLiteral(rule.value);
          } catch (e) {
            error = e instanceof Error ? e.message : "Enter a numeric value";
          }
        }
        return (
          <div className="filter-range__bound" key={id}>
            <Typography.Text>{member.label}</Typography.Text>
            <div
              className={options.length > 1 ? "filter-collection-amount" : undefined}
            >
              {options.length > 1 && (
                <Select
                  aria-label={member.label + " comparison"}
                  value={operator}
                  virtual={false}
                  options={options.map(({ operator, label }) => ({
                    value: operator,
                    label,
                  }))}
                  onChange={(op) => {
                    setComparisons({ ...comparisons, [id]: op });
                    if (rule) update(op, rule.value);
                  }}
                />
              )}
              <FilterValueInput
                field={member}
                operator={operator}
                value={rule?.value ?? ""}
                onChange={(value) => update(operator, value)}
                scope={workspace.vocabularyScope ?? { kind: "artifact" }}
                countContext={countContext}
                allowUnaddressedMember={canStart}
                countsEnabled={
                  !excluded &&
                  workspace.filterCountsEnabled !== false &&
                  (canStart || !!existingClauseId(context, clauseId))
                }
                countQueryKey={workspace.filterCountQueryKey}
                countLimit={editor.limits.literal_list}
                clauseId={clauseId}
              />
            </div>
            {error && (
              <Typography.Text type="danger" role="status">
                {error}
              </Typography.Text>
            )}
          </div>
        );
      })}
    </div>
  );
}

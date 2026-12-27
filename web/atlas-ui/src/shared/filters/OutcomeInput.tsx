import { Button, Flex, Select, Typography } from "antd";
import { useRef, useState } from "react";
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
  const [added, setAdded] = useState<string[]>(() =>
    query.rules.flatMap((rule) => ("rules" in rule ? [] : [rule.field])),
  );
  const focusMember = useRef<string | null>(null);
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
  const trigger = members.find((m) => m.definition.path === "timing");
  const earliest = members.find((m) => m.definition.path === "earliest_level");
  const timingRule = rules.find(
    (r) => r.field === trigger?.definition.id || r.field === earliest?.definition.id,
  );
  const [draftMode, setDraftMode] = useState<string>();
  const [draftValue, setDraftValue] = useState("");
  const timingMode = timingRule
    ? timingRule.field === trigger?.definition.id
      ? "acquisition"
      : timingRule.operator
    : draftMode;
  function timingControl() {
    if (!trigger || !earliest) return null;
    function updateTiming(mode?: string, value = "") {
      if (!trigger || !earliest) return;
      const acquired = mode === "acquisition";
      const complete =
        acquired ||
        (!!mode && /^\d+$/.test(value) && Number.isSafeInteger(Number(value)));
      setDraftMode(mode);
      setDraftValue(complete ? "" : value);
      if (!complete && !timingRule) return;
      const next = {
        id: timingRule?.id ?? crypto.randomUUID(),
        field: acquired ? trigger.definition.id : earliest.definition.id,
        operator: acquired ? "eq" : mode!,
        value: acquired ? "acquisition" : value,
      };
      onChange({
        ...query,
        rules: !complete
          ? rules.filter((r) => r !== timingRule)
          : timingRule
            ? rules.map((r) => (r === timingRule ? next : r))
            : [...rules, next],
      });
    }
    const numeric = timingMode && timingMode !== "acquisition";
    return (
      <div
        className="filter-range__bound"
        key={trigger.definition.id}
        ref={(node) => {
          if (node && focusMember.current === trigger.definition.id) {
            focusMember.current = null;
            node.querySelector("input")?.focus();
          }
        }}
      >
        <Typography.Text>{trigger.label}</Typography.Text>
        <div className={numeric ? "filter-timing" : undefined}>
          <Select
            aria-label={trigger.label}
            style={{ width: "100%" }}
            popupMatchSelectWidth={false}
            virtual={false}
            allowClear
            placeholder="Any timing"
            value={timingMode}
            options={[
              { value: "acquisition", label: "When acquired" },
              { value: "eq", label: "At level" },
              { value: "lte", label: "By level" },
              { value: "gt", label: "After level" },
            ]}
            onChange={(mode) =>
              updateTiming(
                mode,
                mode && mode !== "acquisition" && numeric
                  ? String(timingRule?.value ?? draftValue)
                  : "",
              )
            }
          />
          {numeric && (
            <FilterValueInput
              field={earliest}
              operator={timingMode}
              value={timingRule?.value ?? draftValue}
              onChange={(value) => updateTiming(timingMode, String(value))}
              scope={workspace.vocabularyScope ?? { kind: "artifact" }}
              excluded={excluded}
            />
          )}
        </div>
        {numeric && draftValue && (
          <Typography.Text type="danger" role="status">
            Enter a whole level.
          </Typography.Text>
        )}
      </div>
    );
  }
  const optional = members.filter(
    ({ definition: { path, id } }) =>
      ["selection", "duration", "timing", "contributor"].includes(path) &&
      !(
        path === "timing" &&
        (timingRule || (earliest && added.includes(earliest.definition.id)))
      ) &&
      !added.includes(id) &&
      !rules.some((rule) => rule.field === id),
  );
  function control(member: FilterEditorFieldView) {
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
      <div
        className="filter-range__bound"
        key={id}
        ref={(node) => {
          if (node && focusMember.current === id) {
            focusMember.current = null;
            node.querySelector("input")?.focus();
          }
        }}
      >
        {member !== members[0] && <Typography.Text>{member.label}</Typography.Text>}
        <div className={options.length > 1 ? "filter-collection-amount" : undefined}>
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
            wrapSelection
            excluded={excluded}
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
  }
  return (
    <div className="filter-collection-compact">
      {members[0] && control(members[0])}
      {query.rules.length > 0 && rules.length === 0 && (
        <Typography.Text type="secondary">
          {field.definition.id === PROFICIENCY_GRANTS
            ? "Any proficiency"
            : "Any effect"}
        </Typography.Text>
      )}
      <div className="filter-collection-details">
        {members
          .slice(1)
          .filter((member) => !optional.includes(member))
          .filter(
            ({ definition: { path, id } }) =>
              path !== "earliest_level" &&
              (path !== "level" ||
                rules.some((r) => r.field === id) ||
                added.includes(id)),
          )
          .map((member) => (member === trigger ? timingControl() : control(member)))}
        {optional.length > 0 && (
          <Flex wrap="wrap">
            {optional.map(({ definition: { id, path }, label }) => (
              <Button
                type="text"
                key={id}
                onClick={() => {
                  focusMember.current = id;
                  setAdded([...added, id]);
                }}
              >
                Add {path === "contributor" ? "contributor" : label.toLowerCase()}
              </Button>
            ))}
          </Flex>
        )}
      </div>
    </div>
  );
}

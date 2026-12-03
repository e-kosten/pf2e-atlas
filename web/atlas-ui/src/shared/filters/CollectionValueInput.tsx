import { literalInputProps } from "../ui/forms/literalInputProps";
import { Button, Form, Input, Select, Typography } from "antd";
import { useRef, useState } from "react";
import type { RuleGroupType, RuleType } from "react-querybuilder";
import type { FilterEditorFieldView, FilterEditorView } from "../../generated/atlas";
import type { FilterPanelState } from "./filterControls";
import { FilterValueInput } from "./FilterValueInput";
import { transitionOperand } from "./operatorTransitions";
import { BOOLEAN_CONDITION, numericLiteral } from "./queryBuilder";

/** A compact presentation of one same-entry conjunction, using catalog member IDs. */
export function CollectionValueInput({
  field,
  editor,
  query,
  onChange,
  workspace,
}: {
  field: FilterEditorFieldView;
  editor: FilterEditorView;
  query: RuleGroupType;
  onChange: (query: RuleGroupType) => void;
  workspace: FilterPanelState;
}) {
  const control = field.collection_control!;
  const [showAmount, setShowAmount] = useState(false);
  const focusAmount = useRef(false);
  const [amountOperator, setAmountOperator] = useState<string>();
  const fields = editor.groups.flatMap((group) => group.fields);
  const category = fields.find(
    (candidate) => candidate.definition.id === control.category_field_id,
  )!;
  const amount = fields.find(
    (candidate) => candidate.definition.id === control.amount_field_id,
  );
  const qualifier = fields.find(
    (candidate) => candidate.definition.id === control.qualifier_field_id,
  );
  // A presence-only link can carry an explicit true operand. Use an empty
  // draft when adding its first comparison.
  const rules = (query.rules as RuleType[]).filter(
    (rule) => rule.field !== BOOLEAN_CONDITION,
  );
  const categoryRule = rules.find((rule) => rule.field === control.category_field_id);
  const qualifierRule = rules.find((rule) => rule.field === control.qualifier_field_id);
  const amountRule = rules.find((rule) => rule.field === control.amount_field_id);
  const multipleSkills = field.definition.id === "feat.skill_prerequisites";
  const categoryOperator = categoryRule?.operator ?? "eq";
  const selection = categoryRule?.value ?? "";
  const categoryValue =
    multipleSkills && !Array.isArray(selection)
      ? selection
        ? [selection]
        : []
      : selection;
  const sense = categoryRule?.value;
  const observed =
    editor.sense_qualifiers?.filter((entry) => entry.sense === sense) ?? [];
  const anySense =
    qualifier &&
    query.rules.some((rule) => "field" in rule && rule.field === BOOLEAN_CONDITION);
  const acuityChoices = qualifier?.choices.filter(
    (choice) =>
      choice.value === qualifierRule?.value ||
      (!sense && !!qualifierRule) ||
      observed.some(
        (entry) => entry.acuity === choice.value && (!amountRule || entry.has_range),
      ),
  );
  const hasRange = observed.some(
    (entry) =>
      entry.has_range &&
      (!qualifierRule || entry.acuity === null || entry.acuity === qualifierRule.value),
  );
  const numericAmount = amount?.definition.field_type === "number";
  const selectedOperator =
    amountRule?.operator ?? amountOperator ?? (numericAmount ? "gte" : "eq");
  const amountOptions =
    amount?.operators.filter(
      (operator) => operator.operand === "scalar" || operator.operand === "list",
    ) ?? [];
  let amountError: string | null = null;
  if (numericAmount && amountRule?.value != null && String(amountRule.value).trim()) {
    try {
      numericLiteral(String(amountRule.value));
    } catch (error) {
      amountError = error instanceof Error ? error.message : String(error);
    }
  }
  function replace(id: string, operator: string, value: unknown) {
    const previous = rules.find((rule) => rule.field === id);
    const next = {
      id: previous?.id ?? crypto.randomUUID(),
      field: id,
      operator,
      value,
    };
    onChange({
      ...query,
      rules: previous
        ? rules.map((rule) => (rule === previous ? next : rule))
        : [...rules, next],
    });
  }
  function changeAmount(value: unknown) {
    if (!amount) return;
    if (value === "" || value == null || (Array.isArray(value) && !value.length)) {
      onChange({ ...query, rules: rules.filter((rule) => rule !== amountRule) });
      return;
    }
    replace(amount.definition.id, selectedOperator, value);
  }
  function changeCategory(value: unknown) {
    const cleared =
      value === "" || value == null || (Array.isArray(value) && !value.length);
    if (qualifier) {
      setShowAmount(false);
      setAmountOperator(undefined);
      onChange({
        ...query,
        rules: cleared
          ? []
          : [
              {
                id: categoryRule?.id ?? crypto.randomUUID(),
                field: category.definition.id,
                operator: "eq",
                value,
              },
            ],
      });
    } else if (cleared) {
      onChange({ ...query, rules: rules.filter((rule) => rule !== categoryRule) });
    } else if (multipleSkills && Array.isArray(value)) {
      if (value.length === 1) replace(category.definition.id, "eq", value[0]);
      else replace(category.definition.id, "in", value);
    } else {
      replace(category.definition.id, categoryOperator, value);
    }
  }
  return (
    <div className="filter-collection-compact">
      <FilterValueInput
        field={category}
        operator={multipleSkills ? "in" : categoryOperator}
        value={categoryValue}
        onChange={changeCategory}
        scope={workspace.vocabularyScope ?? { kind: "artifact" }}
        countContext={workspace.filterDiscoveryContext}
        countsEnabled={workspace.filterCountsEnabled !== false}
        countQueryKey={workspace.filterCountQueryKey}
        countLimit={editor.limits.literal_list}
        clauseId={categoryRule?.id ?? null}
      />
      {anySense && <Typography.Text type="secondary">Any sense</Typography.Text>}
      <div className="filter-collection-details">
        {qualifier && (qualifierRule || acuityChoices?.length) ? (
          <FilterValueInput
            field={{ ...qualifier, choices: acuityChoices ?? [] }}
            operator="eq"
            value={qualifierRule?.value ?? ""}
            onChange={(value) =>
              value === "" || value == null
                ? onChange({
                    ...query,
                    rules: rules.filter((rule) => rule !== qualifierRule),
                  })
                : replace(qualifier.definition.id, "eq", value)
            }
            scope={workspace.vocabularyScope ?? { kind: "artifact" }}
            countContext={workspace.filterDiscoveryContext}
            countsEnabled={workspace.filterCountsEnabled !== false}
            countQueryKey={workspace.filterCountQueryKey}
            countLimit={editor.limits.literal_list}
            clauseId={qualifierRule?.id ?? null}
          />
        ) : null}
        {amount && (!qualifier || hasRange || amountRule) && (
          <div className="filter-collection-amount">
            {!showAmount && !amountRule ? (
              <Button
                className="filter-collection-add-amount"
                type="text"
                onClick={() => {
                  focusAmount.current = true;
                  setShowAmount(true);
                }}
              >
                Add {amount.label.toLowerCase()}
              </Button>
            ) : (
              <>
                <Select
                  aria-label={amount.label + " comparison"}
                  virtual={false}
                  ref={(select) => {
                    if (select && focusAmount.current) {
                      focusAmount.current = false;
                      select.focus();
                    }
                  }}
                  value={selectedOperator}
                  options={amountOptions.map(({ operator, label }) => ({
                    value: operator,
                    label,
                  }))}
                  onChange={(operator) => {
                    setAmountOperator(operator);
                    if (!amountRule) return;
                    const previous = amountOptions.find(
                      (option) => option.operator === selectedOperator,
                    );
                    const next = amountOptions.find(
                      (option) => option.operator === operator,
                    );
                    if (next)
                      replace(
                        amount.definition.id,
                        operator,
                        transitionOperand(
                          previous?.operand ?? null,
                          next.operand,
                          amountRule.value,
                        ),
                      );
                  }}
                />
                {numericAmount ? (
                  <Form.Item
                    style={{ marginBottom: 0 }}
                    validateStatus={amountError ? "error" : undefined}
                    help={
                      amountError ? <span role="status">{amountError}</span> : undefined
                    }
                  >
                    <Input
                      {...literalInputProps}
                      aria-label={amount.label}
                      inputMode="decimal"
                      suffix={amount.definition.units}
                      placeholder="Any"
                      value={amountRule?.value ?? ""}
                      onChange={(event) => changeAmount(event.target.value)}
                    />
                  </Form.Item>
                ) : (
                  <FilterValueInput
                    field={amount}
                    operator={selectedOperator}
                    value={amountRule?.value ?? ""}
                    onChange={changeAmount}
                    scope={workspace.vocabularyScope ?? { kind: "artifact" }}
                    countContext={workspace.filterDiscoveryContext}
                    countsEnabled={workspace.filterCountsEnabled !== false}
                    countQueryKey={workspace.filterCountQueryKey}
                    countLimit={editor.limits.literal_list}
                    clauseId={amountRule?.id ?? null}
                  />
                )}
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

export function isCompactCollection(
  field: FilterEditorFieldView,
  query: RuleGroupType,
): boolean {
  const control = field.collection_control;
  if (!control || query.combinator !== "and" || query.not) return false;
  if (query.rules.length === 1) {
    const rule = query.rules[0];
    if (
      !("rules" in rule) &&
      rule.field === BOOLEAN_CONDITION &&
      rule.operator === "constant" &&
      rule.value === true &&
      !rule.meta?.atlasExcluded
    )
      return true;
  }
  const seen = new Set<string>();
  return query.rules.every((rule) => {
    if ("rules" in rule || rule.meta?.atlasExcluded || seen.has(rule.field))
      return false;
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

import { literalInputProps } from "../ui/forms/literalInputProps";
import { searchableSelectProps } from "../ui/pickers/searchableSelectProps";
import { Input, Select, theme } from "antd";
import { useState } from "react";
import { AdvancedVocabularyPicker } from "./FilterChoicePicker";
import { kindChoicesWithSelection, kindChoiceTree } from "./kindChoiceTree";
import { withoutCoveredChoices } from "./filterControls";
import { actorMetric } from "./actorMetricFields";
import { ProficiencyRankInput } from "./ProficiencyRankInput";
import type {
  FilterEditorFieldView,
  FilterVocabularyScope,
  FilterDiscoveryContext,
} from "../../generated/atlas";
import { useFilterOptionCounts } from "./useFilterDiscovery";

export function FilterValueInput({
  field,
  operator,
  wrapSelection = false,
  excluded = false,
  value,
  onChange,
  scope,
  label = field.label,
  countContext,
  countsEnabled = true,
  allowUnaddressedMember,
  countQueryKey,
  clauseId = null,
  countLimit = 0,
}: {
  field: FilterEditorFieldView;
  operator: string;
  wrapSelection?: boolean;
  excluded?: boolean;
  value: unknown;
  onChange: (value: unknown) => void;
  scope: FilterVocabularyScope;
  label?: string;
  countContext?: FilterDiscoveryContext;
  countsEnabled?: boolean;
  allowUnaddressedMember?: boolean;
  countQueryKey?: readonly unknown[];
  clauseId?: string | null;
  countLimit?: number;
}) {
  const definition = field.definition;
  const { token } = theme.useToken();
  const [open, setOpen] = useState(false);
  const [choiceSearch, setChoiceSearch] = useState("");
  const selectedChoices = (
    Array.isArray(value) ? value : value == null || value === "" ? [] : [value]
  ).map(String);
  const hierarchy =
    definition.id === "kind"
      ? kindChoiceTree(
          kindChoicesWithSelection(field, selectedChoices).map((choice) => ({
            ...choice,
            value: String(choice.value),
            parent: choice.parent_kind,
            searchAliases: choice.search_aliases,
          })),
          choiceSearch,
        )
      : undefined;
  const visibleChoices =
    hierarchy?.rows ??
    field.choices.filter(
      (choice) =>
        selectedChoices.includes(String(choice.value)) ||
        choice.label.toLowerCase().includes(choiceSearch.trim().toLowerCase()),
    );
  const { counts } = useFilterOptionCounts(
    countContext,
    definition.id,
    clauseId,
    visibleChoices.map((choice) => choice.value),
    // Choice counts measure equality. They do not count matches up to a bound.
    open && countsEnabled && operator !== "gte" && operator !== "lte",
    countLimit,
    countQueryKey,
  );
  const operand = field.operators.find((entry) => entry.operator === operator)?.operand;
  if (operand === "state")
    return (
      <Select
        className="filter-value-control"
        aria-label={label + " availability"}
        value={value || undefined}
        options={[
          { value: "value", label: "Has a known value" },
          { value: "missing", label: "Missing from source" },
          { value: "null", label: "Explicitly empty" },
          { value: "invalid", label: "Could not be parsed" },
          { value: "not_applicable", label: "Does not apply" },
        ]}
        onChange={onChange}
      />
    );
  if (actorMetric(definition.id)?.measure === "rank")
    return (
      <ProficiencyRankInput
        label={label}
        value={value}
        range={operand === "range"}
        onChange={onChange}
      />
    );
  if (operand === "range") {
    const range = Array.isArray(value) ? value : ["", ""];
    return (
      <div className="filter-range">
        <Input
          {...literalInputProps}
          aria-label={label + " minimum"}
          name={definition.id + "-minimum"}
          inputMode="decimal"
          value={range[0] ?? ""}
          placeholder="Minimum…"
          onChange={(event) => onChange([event.target.value, range[1]])}
        />
        <Input
          {...literalInputProps}
          aria-label={label + " maximum"}
          name={definition.id + "-maximum"}
          inputMode="decimal"
          value={range[1] ?? ""}
          placeholder="Maximum…"
          onChange={(event) => onChange([range[0], event.target.value])}
        />
      </div>
    );
  }
  const multiple = operand === "list";
  if (field.short_choices)
    return (
      <Select
        {...searchableSelectProps}
        className="filter-value-control"
        aria-label={label}
        placeholder="Choose value…"
        labelRender={
          wrapSelection
            ? ({ label }) => <span className="filter-select-label">{label}</span>
            : undefined
        }
        styles={{
          root: {
            transitionProperty: "background-color, border-color, box-shadow, color",
            minHeight: token.controlHeight,
          },
          content: wrapSelection
            ? { whiteSpace: "normal", overflowWrap: "anywhere" }
            : undefined,
          popup: { listItem: { whiteSpace: "normal", overflowWrap: "anywhere" } },
        }}
        popupMatchSelectWidth={false}
        mode={multiple ? "multiple" : undefined}
        allowClear
        showSearch={{
          optionFilterProp: "label",
          filterOption: hierarchy ? false : undefined,
          onSearch: setChoiceSearch,
        }}
        value={
          value === "" || value == null
            ? undefined
            : definition.field_type === "boolean"
              ? String(value)
              : value
        }
        options={(hierarchy?.rows ?? field.choices).map((choice) => ({
          value: String(choice.value),
          label: choice.label,
          disabled:
            !excluded &&
            counts.get(String(choice.value)) === 0 &&
            !selectedChoices.includes(String(choice.value)) &&
            !["neq", "excludes_any"].includes(operator),
        }))}
        optionRender={(option) => {
          return (
            <span
              className={
                hierarchy?.parents.has(String(option.value))
                  ? "kind-operand-child"
                  : undefined
              }
            >
              {option.label}
              {counts.has(String(option.value))
                ? ` (${new Intl.NumberFormat().format(counts.get(String(option.value))!)})`
                : ""}
            </span>
          );
        }}
        onOpenChange={(next) => {
          setOpen(next);
          if (!next) setChoiceSearch("");
        }}
        onChange={(next) => {
          if (hierarchy && multiple && Array.isArray(next))
            onChange(withoutCoveredChoices(next, hierarchy.parents));
          else onChange(next ?? (multiple ? [] : ""));
        }}
      />
    );
  if (definition.field_type === "string" || definition.field_type === "set")
    return (
      <AdvancedVocabularyPicker
        field={field}
        shape={multiple ? "list" : "scalar"}
        value={value}
        onChange={onChange}
        scope={scope}
        label={label}
        countContext={countContext}
        countsEnabled={countsEnabled}
        allowUnaddressedMember={allowUnaddressedMember}
        countQueryKey={countQueryKey}
        clauseId={clauseId}
        countLimit={countLimit}
        allowNarrowing={!excluded && !["neq", "excludes_any"].includes(operator)}
      />
    );
  return (
    <Input
      {...literalInputProps}
      aria-label={label}
      name={definition.id}
      inputMode={definition.field_type === "number" ? "decimal" : undefined}
      placeholder={definition.units ? definition.units + "…" : "Value…"}
      value={String(value ?? "")}
      onChange={(event) => onChange(event.target.value)}
    />
  );
}

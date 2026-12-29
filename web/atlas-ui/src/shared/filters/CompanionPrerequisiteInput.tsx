import type { RuleGroupType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import { anyCompanion, companionQuery } from "./prerequisiteRules";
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

  return (
    <CompactSelect
      aria-label={field.label}
      placeholder="Choose companion type…"
      virtual={false}
      allowClear
      options={options}
      value={selection.value}
      disabled={disabled}
      onChange={(next) => {
        if (next !== selection.value) onChange(companionQuery(query, next));
      }}
    />
  );
}

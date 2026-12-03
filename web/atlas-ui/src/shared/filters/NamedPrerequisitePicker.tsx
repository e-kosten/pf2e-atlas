import { Form } from "antd";
import { useState, type ReactNode } from "react";
import {
  SearchPickerModal,
  type PickerSelection,
} from "../ui/pickers/SearchPickerModal";
import {
  NamedPrerequisitePickerContext,
  type NamedPrerequisitePickerProps,
} from "./NamedPrerequisitePickerContext";
import { LinkPickerContext } from "./LinkPickerContext";
import { LinkConditionPicker } from "./LinkConditionPicker";

function NamedPrerequisitePicker({
  open,
  onCancel,
  afterClose,
  onSelect,
}: NamedPrerequisitePickerProps) {
  const [form] = Form.useForm();
  const [selection, setSelection] = useState<PickerSelection | null>(null);
  const [error, setError] = useState<string | null>(null);
  return (
    <SearchPickerModal
      title="Choose a prerequisite record"
      fixedFilter={{ kind: "named_prerequisite_anchor" }}
      open={open}
      form={form}
      onCancel={onCancel}
      afterClose={afterClose}
      onFinish={() => {
        if (selection) setError(onSelect(selection));
      }}
      onSelectionChange={(next) => {
        setSelection(next);
        setError(null);
      }}
      selectedRecordKey={selection?.record.record_key ?? null}
      confirmLabel="Choose record"
      emptyPrompt="Search for a record."
      emptyResults="No matching records with named dependents."
      focusSearchOnOpen
      footerLayout="actions"
      status={error && <span role="alert">{error}</span>}
      okButtonProps={{ disabled: !selection }}
    />
  );
}

export function ReferenceFilterPickers({ children }: { children: ReactNode }) {
  return (
    <LinkPickerContext value={LinkConditionPicker}>
      <NamedPrerequisitePickerContext value={NamedPrerequisitePicker}>
        {children}
      </NamedPrerequisitePickerContext>
    </LinkPickerContext>
  );
}

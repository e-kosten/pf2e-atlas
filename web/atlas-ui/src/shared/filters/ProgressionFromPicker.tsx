import { Form } from "antd";
import { useState, type ReactNode } from "react";
import {
  SearchPickerModal,
  type PickerSelection,
} from "../ui/pickers/SearchPickerModal";
import {
  ProgressionFromPickerContext,
  type ProgressionFromPickerProps,
} from "./ProgressionFromPickerContext";
import { LinkPickerContext } from "./LinkPickerContext";
import { LinkConditionPicker } from "./LinkConditionPicker";

function ProgressionFromPicker({
  open,
  linkTypes,
  contributionRole,
  onCancel,
  afterClose,
  onSelect,
}: ProgressionFromPickerProps) {
  const [form] = Form.useForm();
  const [selection, setSelection] = useState<PickerSelection | null>(null);
  const [error, setError] = useState<string | null>(null);
  return (
    <SearchPickerModal
      title={contributionRole ? "Choose a contributor" : "Choose a starting record"}
      fixedFilter={
        contributionRole
          ? { kind: "progression_contributor_anchor", role: contributionRole }
          : { kind: "progression_from_anchor", link_types: linkTypes }
      }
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
      emptyResults="No matching records for the selected connection types."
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
      <ProgressionFromPickerContext value={ProgressionFromPicker}>
        {children}
      </ProgressionFromPickerContext>
    </LinkPickerContext>
  );
}

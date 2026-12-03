import { Button, Typography } from "antd";
import { useContext, useState } from "react";
import type {
  NamedPrerequisiteMode,
  NamedPrerequisiteRecordView,
} from "../../generated/atlas";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import {
  isNamedPrerequisiteMode,
  namedPrerequisiteModes,
} from "./namedPrerequisiteMode";
import {
  NamedPrerequisitePickerContext,
  NamedPrerequisitePickerHost,
} from "./NamedPrerequisitePickerContext";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";

type OpenPicker = { open: boolean; draft: string; opener: HTMLElement };

export function NamedPrerequisiteInput({
  recordKey,
  mode,
  presentation,
  generation,
  draftIdentity,
  canPick,
  disabled,
  excluded,
  onRecordChange,
  onModeChange,
}: {
  recordKey: string;
  mode: NamedPrerequisiteMode;
  presentation: NamedPrerequisiteRecordView | undefined;
  generation: string | undefined;
  draftIdentity: () => string;
  canPick: boolean;
  disabled?: boolean;
  excluded: boolean;
  onRecordChange: (key: string) => void;
  onModeChange: (mode: NamedPrerequisiteMode) => void;
}) {
  const hasPicker = !!useContext(NamedPrerequisitePickerContext);
  const [picker, setPicker] = useState<OpenPicker | null>(null);
  const [picked, setPicked] = useState<{
    record: NamedPrerequisiteRecordView;
    generation: string;
  } | null>(null);
  const record =
    presentation ??
    (picked?.generation === generation && picked?.record.record_key === recordKey
      ? picked.record
      : undefined);
  const label = !recordKey
    ? "Choose record"
    : (record?.title ?? (record ? "Record unavailable" : recordKey));
  function close() {
    setPicker((current) => current && { ...current, open: false });
  }
  return (
    <div className="filter-rule-value filter-named-prerequisite">
      <Button
        className="filter-named-prerequisite__record"
        disabled={!hasPicker || !canPick || disabled}
        aria-label={
          recordKey
            ? "Change prerequisite record " + label
            : "Choose prerequisite record"
        }
        title={record?.source ?? (recordKey || undefined)}
        onClick={(event) =>
          setPicker({ open: true, draft: draftIdentity(), opener: event.currentTarget })
        }
      >
        {label}
      </Button>
      <CompactSelect
        aria-label="Prerequisite depth"
        popupMatchSelectWidth={false}
        value={mode}
        options={namedPrerequisiteModes}
        onChange={(value) => {
          if (isNamedPrerequisiteMode(value)) onModeChange(value);
        }}
        disabled={disabled || !canPick}
      />
      {excluded && <Typography.Text type="secondary">Excluded</Typography.Text>}
      {hasPicker && picker && (
        <NamedPrerequisitePickerHost
          open={picker.open}
          onCancel={close}
          afterClose={() => {
            restoreOverlayFocus(picker.opener, null);
            setPicker(null);
          }}
          onSelect={(selection) => {
            if (generation && selection.artifact_generation !== generation)
              return "The reference collection changed. Reopen the picker to choose a record.";
            if (picker.draft !== draftIdentity())
              return "Filters changed. Reopen the picker to choose a record.";
            const { record } = selection;
            setPicked({
              record: {
                record_key: record.record_key,
                title: record.title,
                source: record.publication ?? record.pack,
              },
              generation: selection.artifact_generation,
            });
            onRecordChange(record.record_key);
            close();
            return null;
          }}
        />
      )}
    </div>
  );
}

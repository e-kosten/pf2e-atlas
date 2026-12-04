import { Button, Typography } from "antd";
import { useContext, useState } from "react";
import type {
  ProgressionDepth,
  ProgressionFromRecordView,
  ProgressionLinkType,
} from "../../generated/atlas";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import {
  isProgressionDepth,
  isProgressionLinkType,
  progressionDepthOptions,
  progressionLinkTypeOptions,
} from "./progressionFromOptions";
import {
  ProgressionFromPickerContext,
  ProgressionFromPickerHost,
} from "./ProgressionFromPickerContext";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";

type OpenPicker = {
  open: boolean;
  draft: string;
  opener: HTMLElement;
  linkType: ProgressionLinkType;
};

export function ProgressionFromInput({
  recordKey,
  linkType,
  mode,
  presentation,
  generation,
  draftIdentity,
  canPick,
  disabled,
  excluded,
  onRecordChange,
  onLinkTypeChange,
  onModeChange,
}: {
  recordKey: string;
  linkType: ProgressionLinkType;
  mode: ProgressionDepth;
  presentation: ProgressionFromRecordView | undefined;
  generation: string | undefined;
  draftIdentity: () => string;
  canPick: boolean;
  disabled?: boolean;
  excluded: boolean;
  onRecordChange: (key: string) => void;
  onLinkTypeChange: (type: ProgressionLinkType) => void;
  onModeChange: (mode: ProgressionDepth) => void;
}) {
  const hasPicker = !!useContext(ProgressionFromPickerContext);
  const [picker, setPicker] = useState<OpenPicker | null>(null);
  const [picked, setPicked] = useState<{
    record: ProgressionFromRecordView;
    generation: string;
  } | null>(null);
  const record =
    presentation ??
    (picked?.generation === generation && picked?.record.record_key === recordKey
      ? picked.record
      : undefined);
  const label = !recordKey
    ? "Choose starting record"
    : (record?.title ?? (record ? "Record unavailable" : recordKey));
  function close() {
    setPicker((current) => current && { ...current, open: false });
  }
  return (
    <div className="filter-rule-value filter-progression-from">
      <Button
        className="filter-progression-from__record"
        disabled={!hasPicker || !canPick || disabled}
        aria-label={
          recordKey ? "Change starting record " + label : "Choose starting record"
        }
        title={record?.source ?? (recordKey || undefined)}
        onClick={(event) =>
          setPicker({
            open: true,
            draft: draftIdentity(),
            opener: event.currentTarget,
            linkType,
          })
        }
      >
        {label}
      </Button>
      <CompactSelect
        aria-label="Progression link type"
        popupMatchSelectWidth={false}
        value={linkType}
        options={progressionLinkTypeOptions}
        onChange={(value) => {
          if (isProgressionLinkType(value)) onLinkTypeChange(value);
        }}
        disabled={disabled || !canPick}
      />
      <CompactSelect
        aria-label="Progression depth"
        popupMatchSelectWidth={false}
        value={mode}
        options={progressionDepthOptions}
        onChange={(value) => {
          if (isProgressionDepth(value)) onModeChange(value);
        }}
        disabled={disabled || !canPick}
      />
      {excluded && <Typography.Text type="secondary">Excluded</Typography.Text>}
      {hasPicker && picker && (
        <ProgressionFromPickerHost
          open={picker.open}
          linkType={picker.linkType}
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

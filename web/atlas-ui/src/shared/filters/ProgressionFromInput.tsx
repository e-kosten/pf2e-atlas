import { CloseOutlined } from "@ant-design/icons";
import { Button, Select, Space, Typography } from "antd";
import { useContext, useRef, useState } from "react";
import type {
  ContributionRole,
  ProgressionDepth,
  ProgressionFromRecordView,
  ProgressionLinkType,
} from "../../generated/atlas";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import {
  isContributionRole,
  isProgressionDepth,
  normalizeProgressionLinkTypes,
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
  linkTypes: ProgressionLinkType[];
  contributionRole?: ContributionRole;
};

export function ProgressionFromInput({
  recordKey,
  contributor,
  linkTypes,
  mode,
  records,
  generation,
  draftIdentity,
  canPick,
  disabled,
  excluded,
  onRecordChange,
  onLinkTypesChange,
  onModeChange,
}: {
  recordKey: string;
  contributor: string;
  linkTypes: ProgressionLinkType[];
  mode: ProgressionDepth;
  records: ProgressionFromRecordView[] | undefined;
  generation: string | undefined;
  draftIdentity: () => string;
  canPick: boolean;
  disabled?: boolean;
  excluded: boolean;
  onRecordChange: (key: string, contributor: string) => void;
  onLinkTypesChange: (types: ProgressionLinkType[]) => void;
  onModeChange: (mode: ProgressionDepth) => void;
}) {
  const providerTrigger = useRef<HTMLButtonElement>(null);
  const contributorTrigger = useRef<HTMLButtonElement>(null);
  const hasPicker = !!useContext(ProgressionFromPickerContext);
  const [picker, setPicker] = useState<OpenPicker | null>(null);
  const [picked, setPicked] = useState<{
    records: ProgressionFromRecordView[];
    generation: string;
  } | null>(null);
  const role =
    mode === "direct" && linkTypes.length === 1 && isContributionRole(linkTypes[0])
      ? linkTypes[0]
      : undefined;
  const allLinkTypes = linkTypes.length === progressionLinkTypeOptions.length;
  function close() {
    setPicker((current) => current && { ...current, open: false });
  }
  function anchor(key: string, contributionRole?: ContributionRole) {
    const record =
      records?.find((entry) => entry.record_key === key) ??
      (picked && picked.generation === generation
        ? picked.records.find((entry) => entry.record_key === key)
        : undefined);
    const label = !key
      ? contributionRole
        ? "Choose contributor"
        : contributor
          ? "Any provider"
          : "Choose starting record"
      : (record?.title ?? (record ? "Record unavailable" : key));
    const name = contributionRole ? "contributor" : "starting record";
    const trigger = contributionRole ? contributorTrigger : providerTrigger;
    const button = (
      <Button
        ref={trigger}
        className="filter-progression-from__record"
        disabled={!hasPicker || !canPick || disabled}
        aria-label={key ? "Change " + name + " " + label : undefined}
        title={record?.source ?? (key || undefined)}
        onClick={() =>
          setPicker({
            open: true,
            draft: draftIdentity(),
            linkTypes,
            contributionRole,
          })
        }
      >
        {label}
      </Button>
    );
    if (!key || (!contributionRole && !contributor)) return button;
    return (
      <Space.Compact className="filter-progression-from__anchor">
        {button}
        <Button
          aria-label={"Clear " + name}
          title={"Clear " + name}
          icon={<CloseOutlined />}
          disabled={!canPick || disabled}
          onClick={(event) => {
            restoreOverlayFocus(() => trigger.current, event.currentTarget);
            if (contributionRole) onRecordChange(recordKey, "");
            else onRecordChange("", contributor);
          }}
        />
      </Space.Compact>
    );
  }
  return (
    <div className="filter-rule-value filter-progression-from">
      {anchor(recordKey)}
      {contributor ? (
        <CompactSelect
          aria-label="Progression connection types"
          popupMatchSelectWidth={false}
          value={role}
          options={progressionLinkTypeOptions.filter((option) =>
            isContributionRole(option.value),
          )}
          onChange={(value) => {
            if (isContributionRole(value)) onLinkTypesChange([value]);
          }}
          disabled={disabled || !canPick}
        />
      ) : (
        <Select
          className="filter-progression-from__types"
          aria-label="Progression connection types"
          mode="multiple"
          showSearch={false}
          virtual={false}
          maxTagCount={allLinkTypes ? 0 : "responsive"}
          maxTagPlaceholder={
            allLinkTypes
              ? "All connection types"
              : (omittedValues) => "+" + omittedValues.length
          }
          value={linkTypes}
          options={progressionLinkTypeOptions.map((option) => ({
            ...option,
            disabled: linkTypes.length === 1 && linkTypes[0] === option.value,
          }))}
          onChange={(value) => {
            const selected = normalizeProgressionLinkTypes(value);
            if (selected) onLinkTypesChange(selected);
          }}
          disabled={disabled || !canPick}
        />
      )}
      {contributor ? (
        <Typography.Text type="secondary">Direct only</Typography.Text>
      ) : (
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
      )}
      {role && (
        <div className="filter-progression-from__contributor">
          Contributed by {anchor(contributor, role)}
        </div>
      )}
      {excluded && <Typography.Text type="secondary">Excluded</Typography.Text>}
      {hasPicker && picker && (
        <ProgressionFromPickerHost
          open={picker.open}
          linkTypes={picker.linkTypes}
          contributionRole={picker.contributionRole}
          onCancel={close}
          afterClose={() => {
            restoreOverlayFocus(
              () =>
                picker.contributionRole
                  ? contributorTrigger.current
                  : providerTrigger.current,
              null,
            );
            setPicker(null);
          }}
          onSelect={(selection) => {
            if (generation && selection.artifact_generation !== generation)
              return "The reference collection changed. Reopen the picker to choose a record.";
            if (picker.draft !== draftIdentity())
              return "Filters changed. Reopen the picker to choose a record.";
            const { record } = selection;
            setPicked((current) => ({
              records: [
                {
                  record_key: record.record_key,
                  title: record.title,
                  source: record.publication ?? record.pack,
                },
                ...(current?.generation === selection.artifact_generation
                  ? current.records.slice(0, 1)
                  : []),
              ],
              generation: selection.artifact_generation,
            }));
            if (picker.contributionRole) onRecordChange(recordKey, record.record_key);
            else onRecordChange(record.record_key, contributor);
            close();
            return null;
          }}
        />
      )}
    </div>
  );
}

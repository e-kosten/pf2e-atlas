import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { Button, Flex, Form, InputNumber, Segmented, Select, Space } from "antd";
import type { FormItemProps } from "antd";
import { X } from "lucide-react";
import type { ReactNode } from "react";
import type { EncounterParticipantView } from "../../generated/atlas";

/** The encounter duration controls shared by conditions, trackers and GM adjustments. */
export function EncounterDurationFields({
  participants,
  visible = true,
  timed = true,
  amountRules,
  timingRules,
  participantRules = timingRules,
  maximumAmount,
  onUnitChange,
  onRemove,
  remaining,
}: {
  participants: EncounterParticipantView[];
  visible?: boolean;
  timed?: boolean;
  amountRules: FormItemProps["rules"];
  timingRules: FormItemProps["rules"];
  participantRules?: FormItemProps["rules"];
  maximumAmount?: number;
  onUnitChange?: () => void;
  onRemove?: () => void;
  remaining?: ReactNode;
}) {
  return (
    <>
      <Flex
        align="start"
        gap="middle"
        wrap
        style={{ display: visible ? undefined : "none", rowGap: 0 }}
      >
        <Form.Item label="Duration">
          <Space.Compact>
            <Form.Item name="durationAmount" noStyle rules={amountRules}>
              <InputNumber
                {...literalInputProps}
                aria-label="Duration amount"
                min={0}
                max={maximumAmount}
                step={1}
                onKeyDown={(event) => {
                  if (event.key === "-") event.preventDefault();
                }}
                onPaste={(event) => {
                  if (/^\s*[-−]/.test(event.clipboardData.getData("text")))
                    event.preventDefault();
                }}
                style={{ width: 88 }}
              />
            </Form.Item>
            <Form.Item name="durationUnit" noStyle>
              <Select
                aria-label="Duration unit"
                onChange={onUnitChange}
                style={{ width: 128 }}
                options={["rounds", "minutes", "hours", "days"].map((value) => ({
                  value,
                  label: value,
                }))}
              />
            </Form.Item>
            {onRemove && (
              <AtlasTooltip title="Remove duration">
                <Button
                  aria-label="Remove duration"
                  icon={<X size={14} aria-hidden="true" />}
                  onClick={onRemove}
                />
              </AtlasTooltip>
            )}
          </Space.Compact>
        </Form.Item>
        {remaining}
      </Flex>
      {timed && (
        <Space align="start" wrap>
          <Form.Item name="durationEvent" rules={timingRules}>
            <Segmented
              aria-label="Duration boundary"
              options={[
                { label: "Starts on", value: "start" },
                { label: "Ends on", value: "end" },
              ]}
            />
          </Form.Item>
          <Form.Item name="durationParticipant" rules={participantRules}>
            <Select
              aria-label="Whose turn"
              placeholder="Whose turn"
              style={{ minWidth: 180 }}
              options={participants.map((p) => ({
                value: p.participant_key,
                label: `${p.display_name}’s turn`,
              }))}
            />
          </Form.Item>
        </Space>
      )}
    </>
  );
}

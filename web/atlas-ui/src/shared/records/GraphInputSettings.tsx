import { Flex, Radio, Typography } from "antd";
import { useState, useId } from "react";
import { setGraphInputMode, useGraphInputMode } from "./graphInputPreference";

const choices = [
  [
    "automatic",
    "Automatic",
    "Atlas chooses pan or zoom as you scroll. If your wheel pans, try Mouse.",
  ],
  ["mouse", "Mouse", "Scroll to zoom. Drag to pan."],
  ["trackpad", "Trackpad", "Scroll to pan. Pinch to zoom."],
] as const;

export function GraphInputSettings() {
  const mode = useGraphInputMode();
  const heading = useId();
  const [saved, setSaved] = useState(true);
  return (
    <Flex vertical gap="small">
      <Typography.Text strong id={heading}>
        Scrolling in the graph
      </Typography.Text>
      <Radio.Group value={mode} aria-labelledby={heading}>
        <Flex vertical gap="small">
          {choices.map(([value, label, hint]) => (
            <Radio
              key={value}
              aria-label={label}
              aria-describedby={heading + value}
              value={value}
              onChange={() => setSaved(setGraphInputMode(value))}
            >
              <strong>{label}</strong>
              <div id={heading + value}>
                <Typography.Text type="secondary">{hint}</Typography.Text>
              </div>
            </Radio>
          ))}
        </Flex>
      </Radio.Group>
      {!saved && (
        <div role="status">Couldn’t save your choice. It’ll last until you reload.</div>
      )}
    </Flex>
  );
}

import { Button, Dropdown } from "antd";
import { useState } from "react";
import { AtlasTooltip } from "../ui/AtlasTooltip";
import { ArrowDown, ArrowUp, SlidersHorizontal } from "lucide-react";
import type { RollMode } from "../../generated/atlas";

export function RollModeControl({
  label,
  value,
  onChange,
  disabled,
}: {
  label: string;
  value: RollMode;
  onChange: (value: RollMode) => void;
  disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Dropdown
      trigger={["click"]}
      open={open}
      onOpenChange={setOpen}
      disabled={disabled}
      menu={{
        selectable: true,
        selectedKeys: [value],
        items: [
          { key: "normal", label: "Normal" },
          { key: "fortune", label: "Fortune" },
          { key: "misfortune", label: "Misfortune" },
        ],
        onClick: ({ key }) => {
          setOpen(false);
          onChange(key as RollMode);
        },
      }}
    >
      <AtlasTooltip
        title={
          value === "normal"
            ? "Roll options"
            : value === "fortune"
              ? "Fortune"
              : "Misfortune"
        }
        suspended={open}
      >
        <Button
          size="small"
          disabled={disabled}
          variant={value === "normal" ? "text" : "outlined"}
          color={value === "normal" ? "default" : "primary"}
          aria-label={`${label} roll options: ${value}`}
          aria-haspopup="menu"
          aria-expanded={open}
          icon={
            value === "normal" ? (
              <SlidersHorizontal size={14} />
            ) : value === "fortune" ? (
              <ArrowUp size={14} />
            ) : (
              <ArrowDown size={14} />
            )
          }
        />
      </AtlasTooltip>
    </Dropdown>
  );
}

import { Button, type ButtonProps, type TooltipProps } from "antd";
import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";

export function EncounterRowAction({
  tooltip,
  hideTooltip,
  tooltipPlacement,
  ...buttonProps
}: Omit<ButtonProps, "type" | "size"> & {
  tooltip: string;
  hideTooltip?: boolean;
  tooltipPlacement?: TooltipProps["placement"];
}) {
  return (
    <AtlasTooltip title={tooltip} placement={tooltipPlacement} suspended={hideTooltip}>
      <Button {...buttonProps} type="text" size="small" />
    </AtlasTooltip>
  );
}

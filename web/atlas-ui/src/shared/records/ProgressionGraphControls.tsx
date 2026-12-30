import { GraphRemovalButton } from "./ProgressionGraphRemoval";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { Button, type TooltipProps } from "antd";
import {
  ArrowDown,
  ArrowRight,
  Check,
  Maximize2,
  PanelRightClose,
  PanelRightOpen,
  RotateCw,
  Undo2,
} from "lucide-react";
import { type ReactNode, type RefObject } from "react";
import { edgeStyle } from "./progressionGraphLayout";
import {
  connectionStyles,
  type ConnectionTreatment,
} from "./progressionGraphPresentation";

const layoutTooltipTrigger: TooltipProps["trigger"] = ["hover", "focus"];

export const layoutOptions = (
  [
    { value: "left-to-right", name: "Left to right", Icon: ArrowRight },
    { value: "top-down", name: "Top down", Icon: ArrowDown },
  ] as const
).map(({ value, name, Icon }) => ({
  value,
  label: <span className="sr-only">{name}</span>,
  icon: <Icon size={16} aria-hidden="true" />,
  tooltip: { title: name, trigger: layoutTooltipTrigger },
}));

// Only request a member proof when its title is opened. A shared pool can
// use one representative read for display, never for a scoped destination.
export function GraphPathButton({
  selected,
  onClick,
  children,
}: {
  selected: boolean;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <Button
      size="small"
      aria-pressed={selected}
      icon={selected ? <Check size={15} aria-hidden /> : undefined}
      color={selected ? "primary" : "default"}
      variant="outlined"
      onClick={onClick}
    >
      {children}
    </Button>
  );
}

export function LegendItem({ kind }: { kind: ConnectionTreatment }) {
  const { label, dash } = connectionStyles[kind];
  return (
    <span>
      <svg width="23" height="8" aria-hidden="true">
        <line
          x1="0"
          y1="4"
          x2="23"
          y2="4"
          stroke="currentColor"
          strokeWidth={edgeStyle.strokeWidth}
          strokeDasharray={dash}
        />
      </svg>
      {label}
    </span>
  );
}

export function GraphToolbar({
  layoutFeedback,
  inspectorButton,
  hidden,
  setHidden,
  showInspector,
  undo,
  relayoutButton,
  layoutPending,
  requestLayout,
  fullscreen,
  fullscreenButton,
  openFullscreen,
}: {
  layoutFeedback: ReactNode;
  hidden: boolean;
  setHidden: (hidden: boolean) => void;
  inspectorButton: RefObject<HTMLButtonElement | null>;
  showInspector: () => void;
  undo?: () => void;
  relayoutButton: RefObject<HTMLButtonElement | null>;
  layoutPending: boolean;
  requestLayout: () => void;
  fullscreen: boolean;
  fullscreenButton: RefObject<HTMLButtonElement | null>;
  openFullscreen: () => void;
}) {
  return (
    <>
      <div className="progression-graph__feedback">
        {/* Keep the drawable viewport stable as feedback appears. */}
        <span aria-hidden="true" className="progression-graph__feedback-measure">
          Switching layout…
        </span>
        <span aria-hidden="true" className="progression-graph__feedback-measure">
          Arranging graph…
        </span>
        <span aria-hidden="true" className="progression-graph__feedback-measure">
          Layout failed. Retry
        </span>
        <span aria-hidden="true" className="progression-graph__feedback-measure">
          More entries off screen
        </span>
        <span role="status">{layoutFeedback}</span>
      </div>
      <div className="progression-graph__toolbar-actions">
        <Button
          ref={inspectorButton}
          type="link"
          className="progression-graph__inspector-jump"
          onClick={() => showInspector()}
        >
          Jump to details
        </Button>
        <PaneIconButton
          label={hidden ? "Show inspector" : "Hide inspector"}
          icon={hidden ? <PanelRightOpen size={16} /> : <PanelRightClose size={16} />}
          aria-expanded={!hidden}
          onClick={() => setHidden(!hidden)}
        />
        <GraphRemovalButton />
        <PaneIconButton
          label="Undo graph change"
          icon={<Undo2 size={16} />}
          disabled={!undo}
          onClick={() => undo?.()}
        />
        <PaneIconButton
          ref={relayoutButton}
          label="Re-layout"
          icon={<RotateCw size={16} aria-hidden="true" />}
          aria-disabled={layoutPending}
          onClick={() => {
            if (!layoutPending) requestLayout();
          }}
        />
        {!fullscreen && (
          <PaneIconButton
            data-graph-fullscreen=""
            ref={fullscreenButton}
            label="Open fullscreen graph"
            icon={<Maximize2 size={16} />}
            onClick={openFullscreen}
          />
        )}
      </div>
    </>
  );
}

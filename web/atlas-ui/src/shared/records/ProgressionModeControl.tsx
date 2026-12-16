import { useRef, type MouseEventHandler, type ReactNode } from "react";
import { Segmented, Spin } from "antd";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { X } from "lucide-react";
import type { ProgressionMode } from "../../app/progressionLocation";

export type WorkspaceProgressionLayout = (
  viewControl: ReactNode,
  body: ReactNode,
) => ReactNode;

export type WorkspaceProgressionMode = {
  mode: ProgressionMode;
  pending?: ProgressionMode;
  error?: unknown;
  request: (
    mode: ProgressionMode,
    rememberScroll: () => void,
    prepareList?: () => Promise<unknown>,
    recoveryTrigger?: HTMLElement,
  ) => void;
  cancel: () => void;
  retry: MouseEventHandler<HTMLElement>;
  follow?: import("./EmbeddedProgression").EmbeddedHost["follow"];
  onGraphPrepared?: (error?: unknown, retry?: () => void) => void;
};

export function focusProgressionMode(control: HTMLElement | null) {
  control
    ?.querySelector<HTMLInputElement>("input:checked")
    ?.focus({ preventScroll: true });
}

export function ProgressionModeControl({
  mode,
  pending,
  disabled,
  onChange,
  onCancel,
}: {
  mode: ProgressionMode;
  pending?: ProgressionMode;
  disabled?: boolean;
  onChange?: (mode: ProgressionMode) => void;
  onCancel?: () => void;
}) {
  const loading = useDelayedLoading(Boolean(pending));
  const control = useRef<HTMLDivElement>(null);
  function cancel() {
    focusProgressionMode(control.current);
    onCancel?.();
  }
  return (
    <div className="record-progression__mode" ref={control}>
      <Segmented<ProgressionMode>
        disabled={disabled}
        tabIndex={-1}
        onKeyDown={(event) => {
          if (pending && event.key === "Escape") {
            event.preventDefault();
            cancel();
          }
        }}
        aria-label="Progression view"
        value={mode}
        options={[
          { label: "List", value: "list" },
          { label: "Graph", value: "graph" },
        ]}
        onChange={onChange}
      />
      <span className="record-progression__mode-status">
        {pending && loading && (
          <>
            <span
              className="sr-only"
              role="status"
              aria-label={`Loading progression ${pending}…`}
            >
              Loading progression {pending}…
            </span>
            <PaneIconButton
              label={`Cancel opening ${pending}`}
              icon={
                <span className="record-progression__cancel-icon">
                  <Spin size="small" />
                  <X size={14} aria-hidden="true" />
                </span>
              }
              onClick={cancel}
            />
          </>
        )}
      </span>
    </div>
  );
}

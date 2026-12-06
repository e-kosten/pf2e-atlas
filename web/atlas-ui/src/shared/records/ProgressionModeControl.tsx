import { Segmented, Spin } from "antd";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { X } from "lucide-react";
import type { ProgressionMode } from "../../app/progressionLocation";

export function ProgressionModeControl({
  mode,
  pending,
  onChange,
  onCancel,
}: {
  mode: ProgressionMode;
  pending?: ProgressionMode;
  onChange: (mode: ProgressionMode) => void;
  onCancel: () => void;
}) {
  const loading = useDelayedLoading(Boolean(pending));
  return (
    <div className="record-progression__mode">
      <Segmented<ProgressionMode>
        onKeyDown={(event) => {
          if (pending && event.key === "Escape") {
            event.preventDefault();
            onCancel();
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
            <span className="sr-only" role="status">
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
              onClick={onCancel}
            />
          </>
        )}
      </span>
    </div>
  );
}

import { Button, Select } from "antd";
import { useMemo, useId, useRef, useContext } from "react";
import { progressionDestination } from "../../app/destinations";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type { ProgressionPathContextView } from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { ProgressionActivation } from "./ProgressionSubjectLink";

export function ProgressionFeatLevelPicker({
  label,
  value,
  options,
  loading,
  requestedValue,
  loadingLabel = "Loading feats…",
  onChange,
}: {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  loading: boolean;
  requestedValue: string;
  loadingLabel?: string;
  onChange: (value: string) => void;
}) {
  const request = useMemo(() => ({ requestedValue }), [requestedValue]);
  const showLoading = useDelayedLoading(loading, request);
  return (
    <>
      <Select<string>
        aria-label={label}
        className="record-progression__feat-level"
        loading={showLoading}
        listHeight={396}
        virtual={false}
        value={value}
        options={options}
        onSelect={onChange}
      />
      {showLoading && (
        <span className="sr-only" role="status">
          {loadingLabel}
        </span>
      )}
    </>
  );
}

export function PoolMaximum({
  target,
  context,
}: {
  target: ProgressionTarget;
  context: ProgressionPathContextView;
}) {
  const activation = useContext(ProgressionActivation);
  const trigger = useRef<HTMLDivElement>(null);
  const id = useId();
  const levels = context.maximum_levels;
  if (!levels?.length) return null;
  const value = String(context.maximum_level ?? "any");
  const pending = activation?.pending?.sourceId === id ? activation.pending : undefined;
  return (
    <div
      className="progression-pool-maximum"
      ref={trigger}
      data-progression-input="maximum-level"
    >
      <ProgressionFeatLevelPicker
        label="Maximum level"
        value={value}
        requestedValue={pending?.edit?.change.value ?? value}
        loading={!!pending && !pending.failed}
        options={[
          { value: "any", label: "Any level" },
          ...levels.map((level) => ({
            value: String(level),
            label: "Up to level " + level,
          })),
        ]}
        onChange={(next) => {
          if (!activation || !trigger.current) return;
          if (next === value) {
            if (pending) activation.cancel();
            return;
          }
          activation.activate({
            destination: target,
            sourceId: id,
            trigger: trigger.current,
            mode: activation.mode,
            label: "maximum level",
            edit: {
              change:
                next === "any"
                  ? { input: "maximum-level", operation: "clear" }
                  : { input: "maximum-level", operation: "set", value: next },
              multiple: false,
            },
            link: progressionDestination(target, activation.mode),
          });
        }}
      />
      {pending?.failed && (
        <div role="alert">
          Could not update the maximum level.{" "}
          <Button type="link" size="small" onClick={activation?.retry}>
            {pending.refresh ? "Refresh reference data" : "Retry"}
          </Button>
          <Button type="link" size="small" onClick={activation?.cancel}>
            Cancel
          </Button>
        </div>
      )}
    </div>
  );
}

import { Button, Select } from "antd";
import { useMemo, useId, useRef, useContext } from "react";
import { progressionDestination } from "../../app/destinations";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type { ProgressionPathContextView } from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { ProgressionActivation } from "./ProgressionSubjectLink";

export function ProgressionPoolLevel({
  target,
  context,
}: {
  target: ProgressionTarget;
  context: ProgressionPathContextView;
}) {
  const activation = useContext(ProgressionActivation);
  const trigger = useRef<HTMLDivElement>(null);
  const id = useId();
  const value = context.level ?? "any";
  const pending = activation?.pending?.sourceId === id ? activation.pending : undefined;
  const requested = pending?.edit?.change.value;
  const request = useMemo(() => ({ requested }), [requested]);
  const showLoading = useDelayedLoading(!!pending && !pending.failed, request);
  if (!context.levels?.length) return null;
  const levels = context.levels.map(({ key, title }) => ({ value: key, label: title }));
  const exact = levels.filter(
    ({ value }) => value.startsWith("exact:") || value === "unlisted",
  );
  const maxima = levels.filter(
    ({ value }) => !value.startsWith("exact:") && value !== "unlisted",
  );
  const options =
    exact.length && maxima.length
      ? [
          { label: "Exact level", options: exact },
          { label: "Maximum level", options: maxima },
        ]
      : levels;
  return (
    <div ref={trigger} data-progression-input="level">
      <Select<string>
        aria-label="Feat level"
        className="record-progression__feat-level"
        loading={showLoading}
        listHeight={396}
        virtual={false}
        value={value}
        options={[{ value: "any", label: "Any level" }, ...options]}
        onSelect={(next) => {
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
            label: "feat level",
            edit: {
              change:
                next === "any"
                  ? { input: "level", operation: "clear" }
                  : { input: "level", operation: "set", value: next },
              multiple: false,
            },
            link: progressionDestination(target, activation.mode),
          });
        }}
      />
      {showLoading && (
        <span className="sr-only" role="status">
          Loading feats…
        </span>
      )}
      {pending?.failed && (
        <div role="alert">
          Could not update the feat level.{" "}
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

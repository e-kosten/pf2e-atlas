import { Button, Segmented, Select } from "antd";
import { useMemo, useId, useRef, useContext, useState } from "react";
import { progressionDestination } from "../../app/destinations";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type { ProgressionPathContextView } from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { ProgressionActivation } from "./ProgressionSubjectLink";

type LevelMode = "exact" | "maximum";

function levelMode(key: string): LevelMode {
  return key.startsWith("exact:") || key === "unlisted" ? "exact" : "maximum";
}

function levelNumber(key: string) {
  return key.replace(/^exact:/, "");
}

export function ProgressionPoolLevel({
  target,
  context,
}: {
  target: ProgressionTarget;
  context: ProgressionPathContextView;
}) {
  const activation = useContext(ProgressionActivation);
  const modeInput = useRef<HTMLDivElement>(null);
  const levelInput = useRef<HTMLDivElement>(null);
  // With no number yet, the mode only changes what the next selection means.
  const [maximumFor, setMaximumFor] = useState<ProgressionPathContextView>();
  const id = useId();
  const value = context.level ?? "any";
  const pending = activation?.pending?.sourceId === id ? activation.pending : undefined;
  const requested = pending?.edit?.change.value;
  const request = useMemo(() => ({ requested }), [requested]);
  const showLoading = useDelayedLoading(!!pending && !pending.failed, request);
  if (!context.levels?.length) return null;
  const both =
    context.levels.some(({ key }) => levelMode(key) === "exact") &&
    context.levels.some(({ key }) => levelMode(key) === "maximum");
  const unlisted = context.levels.some(({ key }) => key === "unlisted");
  const draft = maximumFor === context ? "maximum" : "exact";
  const mode = context.level ? levelMode(context.level) : draft;
  const alternate = context.levels.find(
    ({ key }) => levelMode(key) !== mode && levelNumber(key) === levelNumber(value),
  );
  const levels = context.levels
    .filter(({ key }) => !both || levelMode(key) === mode)
    .map(({ key, title }) => ({
      value: key,
      label: both && key !== "unlisted" ? levelNumber(key) : title,
      "aria-label": title,
    }));

  function select(next: string, trigger: HTMLElement | null) {
    if (!activation || !trigger) return;
    if (next === value) {
      if (pending) activation.cancel();
      return;
    }
    activation.activate({
      destination: target,
      sourceId: id,
      trigger,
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
  }

  return (
    <div className="record-progression__level-controls">
      {both && (
        <div ref={modeInput} data-progression-input="level-mode">
          <Segmented<LevelMode>
            aria-label="Feat level mode"
            options={[
              { label: "At level", value: "exact" },
              {
                label: "Up to",
                value: "maximum",
                disabled: value !== "any" && mode === "exact" && !alternate,
              },
            ]}
            value={mode}
            onChange={(nextMode) => {
              if (value === "any") {
                if (pending) activation?.cancel();
                setMaximumFor(nextMode === "maximum" ? context : undefined);
                return;
              }
              if (alternate) select(alternate.key, modeInput.current);
            }}
          />
        </div>
      )}
      <div ref={levelInput} data-progression-input="level">
        <Select<string>
          aria-label="Feat level"
          className={
            "record-progression__feat-level" +
            (both ? (unlisted ? " is-extended" : " is-number") : "")
          }
          loading={showLoading}
          listHeight={396}
          virtual={false}
          value={value}
          options={[
            {
              value: "any",
              label: both ? "Any" : "Any level",
              "aria-label": "Any level",
            },
            ...levels,
          ]}
          onSelect={(next) => select(next, levelInput.current)}
        />
      </div>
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

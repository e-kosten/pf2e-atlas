import type { QueryClient } from "@tanstack/react-query";
import type { ProgressionMode, ProgressionTarget } from "../../app/progressionLocation";
import type { RecordNavigationView } from "../../generated/atlas";
import { targetKey } from "./progressionContextQueries";
import {
  progressionVisitKey,
  scheduleInspectionKey,
  type ProgressionViewState,
} from "./progressionVisit";

export function progressionInputElement(pane: HTMLElement | null, input: string) {
  const field = [
    ...(pane?.querySelectorAll<HTMLElement>("[data-progression-input]") ?? []),
  ].find((element) => element.dataset.progressionInput === input);
  if (field?.matches("button[aria-pressed]")) return field;
  return field?.querySelector<HTMLElement>(
    "input:checked, input:not([type=radio]), button[aria-haspopup]",
  );
}

// A new binding invalidates read cursors and query results. Only preserve the
// presentation of a still-present subject, never the old destination data.
export function readListState(
  client: QueryClient,
  visit: string,
  generation: string,
  selection: RecordNavigationView | ProgressionTarget,
  before: ProgressionTarget,
  target: ProgressionTarget,
  mode: ProgressionMode,
) {
  if (before.kind !== target.kind || targetKey(before) !== targetKey(target)) return;
  const prior = client.getQueryData<ProgressionViewState>(
    progressionVisitKey(visit, generation, selection, "view"),
  );
  const view = prior && {
    // A live List edit restores the picker itself. Replaying the stored
    // entry offset here would scroll away from it after the route renders.
    scroll: mode === "graph" ? { list: prior.scroll.list } : {},
  };
  const disclosures = client.getQueryData(
    progressionVisitKey(visit, generation, selection, "expanded"),
  );
  const schedule = client.getQueryData<{ level: number | null }>(
    scheduleInspectionKey(visit, generation, selection),
  );
  return { view, expanded: disclosures, scheduleLevel: schedule?.level };
}

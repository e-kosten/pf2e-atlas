import type { ProgressionTarget } from "../../app/progressionLocation";
import type { GraphItem } from "./progressionGraphModel";
import type { GraphVisitSnapshot } from "./progressionGraphSession";

export function graphSubject(item: GraphItem): ProgressionTarget | undefined {
  if (item.target) return item.target;
  if (item.subjectKey) return { kind: "requirement", key: item.subjectKey };
  if (item.kind === "record" && item.navigation)
    return { kind: "record", record_key: item.navigation.record_key };
}

export function graphInspectionTarget(saved?: GraphVisitSnapshot) {
  if (!saved?.frame || saved.staleError) return;
  const id = saved.selected ?? saved.frame.graph.anchor;
  const item =
    saved.frame.canvas.items.get(id) ??
    (saved.active?.anchor === id ? saved.active.preview : undefined);
  if (!item) return;
  return saved.active?.anchor === id ? saved.active.target : graphSubject(item);
}

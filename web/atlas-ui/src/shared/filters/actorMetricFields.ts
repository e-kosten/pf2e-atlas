import type { FilterEditorFieldView, FilterMetricKind } from "../../generated/atlas";

/** Only uncommitted choices use UI identifiers. Queries use actual catalog entries. */
export const ACTOR_METRIC_CHOOSERS = {
  ability: "atlas:ability",
  skill: "atlas:skill",
} as const satisfies Record<FilterMetricKind, string>;

export function actorMetricKind(
  id: string,
  field?: FilterEditorFieldView,
): FilterMetricKind | undefined {
  if (id === ACTOR_METRIC_CHOOSERS.ability) return "ability";
  if (id === ACTOR_METRIC_CHOOSERS.skill) return "skill";
  return field?.actor_metric?.kind;
}

export function isActorMetricChooser(id: string): boolean {
  return !!actorMetricKind(id);
}

export function sameActorMetricMeasure(
  left?: FilterEditorFieldView,
  right?: FilterEditorFieldView,
): boolean {
  const a = left?.actor_metric,
    b = right?.actor_metric;
  return !!a && !!b && a.kind === b.kind && a.measure === b.measure;
}

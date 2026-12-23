import type {
  ProgressionContributionView as Contribution,
  ProgressionPathAccessView,
} from "../../generated/atlas";
import { routeLevel } from "./progressionAccessPresentation";

// Keep service order across groups and roles. No member is inferred from a
// target or from the other inputs in the current visit.
export function byContribution<T>(items: T[], key: (item: T) => string) {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const id = key(item);
    const group = groups.get(id) ?? [];
    group.push(item);
    groups.set(id, group);
  }
  return [...groups.values()];
}

export function contributionGroupKey({
  decision_id,
  group_id,
}: Pick<Contribution, "decision_id" | "group_id">) {
  return JSON.stringify(["contribution", decision_id, group_id]);
}

export function memberRoleKey(context: Contribution, route: ProgressionPathAccessView) {
  return JSON.stringify([
    context.member_label,
    context.restriction,
    context.rank,
    routeLevel(route),
  ]);
}

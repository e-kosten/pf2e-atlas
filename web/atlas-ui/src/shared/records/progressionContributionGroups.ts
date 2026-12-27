import type { ProgressionRoute } from "./progressionRoute";
import type { ProgressionContributionView as Contribution } from "../../generated/atlas";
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

export function memberRoleKey(context: Contribution, route: ProgressionRoute) {
  return JSON.stringify([
    context.member_label,
    context.restriction,
    context.rank,
    routeLevel(route),
  ]);
}

// Separate automatic grants can share a caption, but choices always retain
// their own pick budget. Individual input groups keep their exact route IDs.
export function contributionHeadingKey(context: Contribution, route: ProgressionRoute) {
  if (context.role === "offers") return context.decision_id;
  return JSON.stringify([
    context.provider.subject,
    context.instruction,
    context.guidance,
    context.rank,
    routeLevel(route),
  ]);
}

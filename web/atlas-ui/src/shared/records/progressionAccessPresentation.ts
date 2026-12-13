import type {
  ProgressionAccessOccurrenceView,
  ProgressionPathAccessView,
  ProgressionSelectorView,
} from "../../generated/atlas";

export function accessSelector(
  occurrence: ProgressionAccessOccurrenceView | undefined,
) {
  return occurrence?.mechanism.kind === "multiclass_feat"
    ? occurrence.mechanism.selector
    : undefined;
}

export function selectorFacts(selector: ProgressionSelectorView): string[] {
  const facts = [];
  if (selector.maximum_feat_level != null)
    facts.push(`Choose a feat of level ${selector.maximum_feat_level} or lower`);
  if (selector.prerequisite_level)
    facts.push(selector.prerequisite_level.authored_text);
  if (selector.repeatable) facts.push("Can be selected more than once");
  if (selector.requires_bard_muse)
    facts.push("Choose a muse through Bard Dedication to access its feats.");
  return facts;
}

export function selectorSummary(selector: ProgressionSelectorView): string[] {
  return [...selectorFacts(selector), ...selector.authored_notes];
}

export function accessRouteNotes(route: ProgressionPathAccessView): readonly string[] {
  const selector = accessSelector(route.occurrence);
  if (selector) return selectorSummary(selector);
  const mechanism = route.occurrence?.mechanism;
  if (mechanism?.kind !== "declared_grant") return route.notes ?? [];
  const { condition } = mechanism;
  if (!condition) return [];
  return condition.kind === "skill_rank"
    ? [`Requires ${condition.minimum} in ${condition.skill}`]
    : ["Additional conditions apply"];
}

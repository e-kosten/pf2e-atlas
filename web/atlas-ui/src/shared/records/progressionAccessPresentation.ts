import type {
  ProgressionAccessOccurrenceView,
  ProgressionPathAccessView,
  ProgressionResidualView,
  ProgressionSelectorView,
  RecordNavigationView,
} from "../../generated/atlas";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

export function accessSelector(route: ProgressionPathAccessView | undefined) {
  return route && "mechanism" in route && route.mechanism.kind === "multiclass_feat"
    ? route.mechanism.selector
    : undefined;
}

export function routeLevel(route: ProgressionPathAccessView) {
  if (!("mechanism" in route)) return route.level;
  return route.route_level?.kind === "printed"
    ? route.printed_level
    : route.route_level?.level;
}

export function routeLevelFact(route: ProgressionAccessOccurrenceView) {
  const role = route.route_level;
  if (!role) return;
  switch (role.kind) {
    case "printed":
      return route.printed_level != null
        ? `Offered level ${route.printed_level}`
        : undefined;
    case "offered":
      return `Offered level ${role.level}`;
    case "granted":
      return `Granted at level ${role.level}`;
    case "required":
      return `Required at level ${role.level}`;
  }
}

export function distinctPrintedLevel(route: ProgressionPathAccessView) {
  if ("mechanism" in route && route.printed_level !== routeLevel(route))
    return route.printed_level;
}

export function progressionLevelFacts(
  route: ProgressionPathAccessView | undefined,
  {
    printed = route && distinctPrintedLevel(route),
    selector = accessSelector(route),
  }: {
    printed?: number | null;
    selector?: ProgressionSelectorView;
  } = {},
): string[] {
  const facts: string[] = [];
  if (printed != null) facts.push(`Printed level ${printed}`);
  if (selector) facts.push(`Selector level ${selector.selector_level}`);
  return facts;
}

export function selectorRestrictions(selector: ProgressionSelectorView): string[] {
  const restrictions = selector.excluded_traits.map(
    (trait) => `Excludes feats with the ${trait} trait`,
  );
  if (selector.requires_bard_muse)
    restrictions.push("Choose a muse through Bard Dedication to access its feats.");
  return restrictions;
}

export function selectorFacts(selector: ProgressionSelectorView): string[] {
  const facts = [];
  if (selector.maximum_feat_level != null)
    facts.push(`Choose a feat of level ${selector.maximum_feat_level} or lower`);
  facts.push(...selectorRestrictions(selector));
  if (selector.prerequisite_level)
    facts.push(selector.prerequisite_level.authored_text);
  if (selector.repeatable) facts.push("Can be selected more than once");
  return facts;
}

export function selectorSummary(selector: ProgressionSelectorView): string[] {
  return [
    `Selector level ${selector.selector_level}`,
    ...selectorFacts(selector),
    ...selector.authored_notes,
  ];
}

export function accessRouteNotes(route: ProgressionPathAccessView): readonly string[] {
  const selector = accessSelector(route);
  if (selector)
    return [
      ...selectorFacts(selector),
      ...selector.authored_notes,
      ...(route.notes ?? []),
    ];
  return route.notes ?? [];
}

export function grantOf(occurrence: ProgressionAccessOccurrenceView) {
  return occurrence.mechanism.kind === "declared_grant"
    ? occurrence.mechanism.declaration
    : undefined;
}

export function qualificationNotes(
  occurrence: ProgressionAccessOccurrenceView,
  context: "outgoing" | "incoming" | "edge",
): string[] {
  const notes = [];
  const { qualification } = occurrence;
  if (!qualification) return [];
  const policy = qualification.prerequisite_policy;
  const grant = grantOf(occurrence);
  if (grant?.description) notes.push(grant.description);
  if (
    context === "edge" &&
    qualification.normal_entry?.kind === "covered" &&
    !qualification.entry_evidence?.length &&
    qualification.prerequisite_policy === "applies"
  )
    notes.push("Taking the provider normally satisfies the prerequisites");
  const showWaiver = context !== "outgoing";
  if (showWaiver && policy === "waived") notes.push("Normal prerequisites waived");
  if (showWaiver) {
    for (const requirement of qualification.waived_requirements ?? [])
      notes.push(`Waives ${requirement.label}${requirement.link_suffix ?? ""}`);
  }
  return notes;
}

export function qualificationSource(
  occurrence: ProgressionAccessOccurrenceView,
  ordinaryRead?: RecordNavigationView | null,
): RecordNavigationView | undefined {
  const qualification = occurrence.qualification;
  if (!qualification) return;
  const evidence = qualification.evidence?.find(
    (item) => item.kind === "route_prerequisite_rule",
  );
  const explanation = evidence?.location;
  const grant = grantOf(occurrence);
  if (!explanation && !(grant === null || (grant?.expression && !grant.description)))
    return;
  const source: RecordNavigationView = evidence?.navigation ?? {
    record_key: explanation?.record ?? occurrence.provider,
    embedded_path: explanation?.embedded_path ?? [],
    field: explanation?.field ?? null,
    passage: null,
    source_fingerprint: null,
  };
  if (
    ordinaryRead &&
    qualificationReadingKey(source) === qualificationReadingKey(ordinaryRead)
  )
    return;
  return source;
}

function qualificationReadingKey(navigation: RecordNavigationView) {
  // A record's main description is already visible in the ordinary reading view.
  const selection =
    !navigation.embedded_path.length &&
    !navigation.passage &&
    navigation.field === "/system/description/value"
      ? { ...navigation, field: null }
      : navigation;
  return recordNavigationIdentity(selection.record_key, selection);
}

export function routeRequirements(residual: ProgressionResidualView) {
  return residual.kind === "required" ||
    (residual.kind === "incomplete" && residual.disposition === "applicable")
    ? residual.requirements
    : [];
}

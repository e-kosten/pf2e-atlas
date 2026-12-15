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
  const { mechanism } = route;
  switch (mechanism.kind) {
    case "class_feat":
    case "ancestry_feat":
      return route.printed_level;
    case "archetype_feat":
    case "class_choice":
    case "class_archetype_choice":
      return mechanism.offered_level;
    case "fixed_grant":
    case "scheduled_grant":
      return mechanism.granted_level;
    case "required_dedication":
      return mechanism.level;
    case "multiclass_feat":
    case "declared_grant":
      return;
  }
}

export function printedFeatLevel(route: ProgressionPathAccessView) {
  if (
    "mechanism" in route &&
    (route.mechanism.kind === "multiclass_feat" ||
      (route.mechanism.kind === "archetype_feat" &&
        route.mechanism.offered_level !== route.printed_level))
  )
    return route.printed_level;
}

export function progressionLevelFacts(
  route: ProgressionPathAccessView | undefined,
  {
    printed = route && printedFeatLevel(route),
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
  const selector = accessSelector(route);
  if (selector) return selectorSummary(selector);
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
  const evidence = qualification.evidence?.[0];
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

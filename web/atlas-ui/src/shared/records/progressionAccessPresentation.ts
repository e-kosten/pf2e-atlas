import type {
  ProgressionAccessOccurrenceView,
  ProgressionPathAccessView,
  ProgressionRouteQualificationView,
  ProgressionSelectorView,
  RecordNavigationView,
} from "../../generated/atlas";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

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
  if (route.occurrence?.qualification && route.kind === "declared_grant") return [];
  return route.notes ?? [];
}

export function qualificationNotes(
  qualification: ProgressionRouteQualificationView,
  context: "outgoing" | "incoming" | "edge",
): string[] {
  const notes = [];
  const { trigger, prerequisite_policy: policy } = qualification;
  if (trigger?.description) notes.push(trigger.description);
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
  if (!explanation && !(qualification.trigger && !qualification.trigger.description))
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

export function routeRequirements(
  qualification: ProgressionRouteQualificationView,
  incoming = false,
) {
  const residual = incoming
    ? qualification.route_requirements
    : (qualification.normal_entry ?? qualification.route_requirements);
  if (!residual) return qualification.additional_requirements;
  if (
    residual.kind === "required" ||
    (residual.kind === "incomplete" &&
      qualification.prerequisite_policy !== "unresolved")
  )
    return residual.requirements;
  return [];
}

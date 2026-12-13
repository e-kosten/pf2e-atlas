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
  const { trigger, prerequisite_policy: policy, complete } = qualification;
  if (trigger?.condition.kind === "skill_rank") {
    const { minimum, skill } = trigger.condition;
    const qualification = `${minimum} in ${skill}`;
    if (trigger.timing === "unresolved")
      notes.push(`Grant condition · ${qualification}`);
    else
      notes.push(
        `Granted ${trigger.timing === "rechecked" ? "once" : "if"} you’re ${qualification}`,
      );
  }
  const showWaiver = context !== "outgoing";
  if (showWaiver && policy === "waived") notes.push("Normal prerequisites waived");
  if (showWaiver) {
    for (const requirement of qualification.waived_requirements ?? [])
      notes.push(`Waives ${requirement.label}${requirement.link_suffix ?? ""}`);
  }
  if (!complete && (context !== "incoming" || unresolvedDeclaration(qualification))) {
    if (policy === "unresolved")
      notes.push("Prerequisites for this route are unverified");
    else if (unresolvedDeclaration(qualification))
      notes.push("Grant conditions are unverified");
    else notes.push("Some prerequisites are unverified");
  }
  return notes;
}

export function qualificationSource(
  occurrence: ProgressionAccessOccurrenceView,
  ordinaryRead?: RecordNavigationView | null,
): RecordNavigationView | undefined {
  const qualification = occurrence.qualification;
  if (!qualification) return;
  const explanation = qualification.evidence?.[0]?.location;
  if (!explanation && !unresolvedDeclaration(qualification)) return;
  const source: RecordNavigationView = {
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

function unresolvedDeclaration(qualification: ProgressionRouteQualificationView) {
  return (
    qualification.prerequisite_policy === "unresolved" ||
    qualification.trigger?.timing === "unresolved" ||
    qualification.trigger?.condition.kind === "unmodeled"
  );
}

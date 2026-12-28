import type { ProgressionRoute } from "./progressionRoute";
import type {
  ProgressionAccessEntryView,
  ProgressionAccessOccurrenceView,
  ProgressionResidualView,
  ProgressionSelectorView,
  RecordNavigationView,
} from "../../generated/atlas";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

// The same fallback can describe several opaque conditions. Count identical
// presentations without interpreting the predicates or combining source data.
// Distinct wording, timing, qualifications and reading targets stay separate.
function declarationKey(route: ProgressionAccessOccurrenceView) {
  return JSON.stringify([
    route.provider,
    route.target,
    route.label,
    route.mechanism,
    route.route_level,
    route.printed_level,
    route.notes,
    route.award?.timing,
    route.award?.description,
    route.award?.receipt.occurrence,
    route.award?.receipt.contributor,
    route.award?.receipt.spell,
    // A contributor's condition distinguishes choice paths. Other declarations
    // already expose their readable conditions in the description and details.
    route.award?.receipt.contributor ? route.award.condition : undefined,
    route.evidence?.map(({ kind, navigation, occurrence }) => [
      kind,
      navigation,
      occurrence,
    ]),
    qualificationDetails(route, "outgoing"),
  ]);
}

export function declarationRows<T extends ProgressionRoute>(routes: readonly T[]) {
  const rows: { route: T; count: number }[] = [];
  const seen = new Map<string, (typeof rows)[number]>();
  for (const route of routes) {
    const row = { route, count: 1 };
    if (routes.length > 1 && route.kind === "declared_grant" && route.award) {
      const key = declarationKey(route);
      const same = seen.get(key);
      if (same) {
        same.count++;
        continue;
      }
      seen.set(key, row);
    }
    rows.push(row);
  }
  return rows;
}

// Use the provider's attainable timing, not the inherited feat's threshold.
export function inheritedTiming(route: ProgressionRoute) {
  if (route.kind !== "effect" || !route.outcome.inherited_from) return;
  const { timing, inherited_from, effect } = route.outcome;
  const source = "Through " + inherited_from.label;
  if (effect.kind !== "proficiency") return source;
  const { rank } = effect.value;
  const label = rank.charAt(0).toUpperCase() + rank.slice(1);
  if (timing.trigger === "acquisition") return label + " when acquired · " + source;
  if (timing.trigger === "level" && timing.earliest_level != null)
    return label + " at level " + timing.earliest_level + " · " + source;
  return source;
}

export function accessSelector(route: ProgressionRoute | undefined) {
  return route && "mechanism" in route && route.mechanism.kind === "multiclass_feat"
    ? route.mechanism.selector
    : undefined;
}

export function routeLevel(route: ProgressionRoute) {
  if (!("mechanism" in route)) return route.level;
  return route.route_level?.kind === "printed"
    ? route.printed_level
    : route.route_level?.level;
}

// An offered level belongs to this collection, not the member's record.
// Only group the whole member under it when all of its offers agree.
export function poolMemberLevel(entry: ProgressionAccessEntryView): number | null {
  const offered = entry.routes[0]?.route_level;
  if (
    offered?.kind === "offered" &&
    entry.routes.every(
      ({ route_level }) =>
        route_level?.kind === "offered" && route_level.level === offered.level,
    )
  )
    return offered.level;
  return entry.level ?? null;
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

export function distinctPrintedLevel(route: ProgressionRoute) {
  if ("mechanism" in route && route.printed_level !== routeLevel(route))
    return route.printed_level;
}

export function progressionLevelFacts(
  route: ProgressionRoute | undefined,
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

// A provider level is not necessarily a level at which it offers the target.
// Keep route timing and the printed subject context independent.
export function providerComparison(
  routes: readonly ProgressionRoute[],
  targetLevel?: number | null,
  nativeLabel?: string,
) {
  const first = routes[0];
  if (!first || !("mechanism" in first)) return;
  // Spell ranks describe the benefit. Character levels belong in the same
  // timing column as other routes, including when reading from the spell.
  const spell = first.award?.receipt.spell;
  if (spell && !first.award?.receipt.contributor && routes.length === 1) {
    const level = routeLevel(first);
    const spellClass = first.award?.spell_class;
    const timing =
      spellClass && level != null
        ? spellClass + " level " + level
        : first.kind === "offer" && level != null
          ? "Offered at level " + level
          : routeLevelFact(first);
    return {
      role: first.label,
      timing,
      notes: [...accessRouteNotes(first)],
      paired: false,
    };
  }
  if (first.kind !== "offer") return;
  const mechanism = first.mechanism;
  const daily =
    mechanism.kind === "selectable" &&
    mechanism.selection.kind === "daily_fighter_feat";
  const paired =
    daily &&
    routes.length === 2 &&
    routes.every(
      (r, i) =>
        r.kind === "offer" &&
        r.provider === first.provider &&
        r.target === first.target &&
        r.mechanism.kind === "selectable" &&
        r.mechanism.selection.kind === "daily_fighter_feat" &&
        r.mechanism.selection.pick === i + 1 &&
        r.route_level?.kind === "offered" &&
        routeLevel(r) === routeLevel(first) &&
        r.printed_level === first.printed_level,
    );
  if (routes.length > 1 && !paired) return;
  const role = paired ? "Two daily choices" : daily ? "Daily choice" : first.label;
  const selector = accessSelector(first);
  const level = routeLevel(first);
  const timing = selector
    ? "Selector level " + selector.selector_level
    : level == null
      ? undefined
      : mechanism.kind === "ancestry_feat" && first.route_level?.kind === "printed"
        ? "at level " + level
        : "Offered at level " + level;
  const printed = distinctPrintedLevel(first);
  const notes = routes.flatMap((r) => accessRouteNotes(r));
  if (nativeLabel) notes.push(...ancestryPoolNotes(first, nativeLabel));
  if (printed != null && printed !== targetLevel)
    notes.unshift("Printed level " + printed);
  if (mechanism.kind === "ancestry_feat" && timing)
    return { role: role + " " + timing, timing: undefined, notes, paired };
  return { role, timing, notes, paired };
}

// Native access already names the ancestry. Connection details have no such heading.
export function ancestryPoolNotes(route: ProgressionRoute, named?: string) {
  if (!("mechanism" in route) || route.mechanism.kind !== "ancestry_feat") return [];
  const pool = route.mechanism.pool;
  return pool && pool !== named ? [pool + " ancestry feat pool"] : [];
}

// Level groups already supply the pool role and timing. Keep the individual
// skill designation, printed-level exception and every provider-specific note.
export function levelGroupFacts(
  route: ProgressionRoute | undefined,
  comparison: ReturnType<typeof providerComparison>,
) {
  if (!comparison || route?.kind !== "offer") return;
  const skill = route.mechanism.kind === "archetype_feat" && route.mechanism.skill_feat;
  return skill ? [comparison.role, ...comparison.notes] : comparison.notes;
}

// The reverse collection link names the pool. Keep each way the selected
// member enters it together, including exceptions to the printed level.
export function memberRouteFacts(route: ProgressionAccessOccurrenceView) {
  const comparison = providerComparison([route]);
  return [
    ...(comparison?.timing ? [comparison.timing] : []),
    ...(levelGroupFacts(route, comparison) ?? accessRouteNotes(route)),
  ];
}

export function selectorSummary(selector: ProgressionSelectorView): string[] {
  return [
    `Selector level ${selector.selector_level}`,
    ...selector.facts,
    ...selector.authored_notes,
  ];
}

// Companion details already render the label with its class context.
// Summaries need the same restriction beside the link in either direction.
export function relationshipNotes(
  route: ProgressionRoute,
  optionInstructions?: readonly string[],
): readonly string[] {
  if (route.kind === "effect" && route.outcome.spell_search && optionInstructions)
    return (route.notes ?? []).filter((note) => !optionInstructions.includes(note));
  const label = route.kind === "companion_access" && route.companion_provider.label;
  const notes = accessRouteNotes(route);
  return label ? [label, ...notes] : notes;
}

export function accessRouteNotes(route: ProgressionRoute): readonly string[] {
  const selector = accessSelector(route);
  if (selector)
    return [...selector.facts, ...selector.authored_notes, ...(route.notes ?? [])];
  return route.notes ?? [];
}

// A single printed level can head a complete pool only if it also
// describes the timing of every offer.
export function sharedSelectionLevel(
  routes: readonly (ProgressionRoute | undefined)[],
) {
  if (routes.length < 2) return;
  const first = routes[0];
  if (!first || !("mechanism" in first) || first.printed_level == null) return;
  const level = first.printed_level;
  if (
    routes.every(
      (route) =>
        route?.kind === "offer" &&
        route.mechanism.kind === "selectable" &&
        route.provider === first.provider &&
        route.route_level?.kind === "offered" &&
        route.route_level.level === level &&
        route.printed_level === level,
    )
  )
    return level;
}

// Only a selectable offer in the current pool can refer to the pool's
// instructions. Reverse lookups and other mechanisms own their notes.
export function selectionDetails(route: ProgressionRoute, shared?: readonly string[]) {
  if (!shared || !("mechanism" in route) || route.mechanism.kind !== "selectable")
    return;
  const { selection } = route.mechanism;
  return {
    // Only label separate qualification rows when two offers need telling apart.
    slot:
      selection.kind === "daily_fighter_feat"
        ? selection.pick === 1
          ? "First daily feat"
          : "Second daily feat"
        : undefined,
    notes: route.notes?.filter((note) => !shared.includes(note)) ?? [],
  };
}

// Graph pages arrive as individual occurrences. Share only facts common
// to the same prepared decision. Keep pick-specific exceptions on the row.
export function selectionInstructions(routes: readonly ProgressionRoute[]) {
  const decisions = new Map<string, readonly string[]>();
  for (const route of routes) {
    if (!("mechanism" in route) || route.mechanism.kind !== "selectable") continue;
    const key = JSON.stringify([route.provider, route.mechanism.selection]);
    const notes = route.notes ?? [];
    decisions.set(key, decisions.get(key)?.filter((n) => notes.includes(n)) ?? notes);
  }
  return [...decisions.values()].flat();
}

export function qualificationDetails(
  occurrence: ProgressionAccessOccurrenceView,
  context: "outgoing" | "incoming" | "edge",
  ordinaryRead?: RecordNavigationView | null,
) {
  const { qualification } = occurrence;
  if (!qualification) return;
  const declared = occurrence.mechanism.kind === "declared_grant";
  const receipt = occurrence.award?.receipt;
  const grant =
    declared &&
    (receipt?.declaration ||
      receipt?.substitution ||
      receipt?.contributor ||
      receipt?.spell)
      ? occurrence.award
      : undefined;
  const unresolved = declared && !grant;
  const residual = qualification.normal_entry ?? qualification.route_requirements;
  const covered =
    (residual.kind === "covered" || residual.kind === "waived") &&
    !unresolved &&
    !grant?.condition &&
    grant?.receipt.declaration?.evaluation !== "unresolved";
  const notes: string[] = [];
  const policy = qualification.prerequisite_policy;
  if (grant?.description) notes.push(grant.description);
  if (
    context === "edge" &&
    qualification.normal_entry?.kind === "covered" &&
    !qualification.entry_evidence?.length &&
    policy === "applies"
  )
    notes.push("Taking the provider normally satisfies the prerequisites");
  const showWaiver = context !== "outgoing";
  if (showWaiver && policy === "waived") notes.push("Normal prerequisites waived");
  if (showWaiver) {
    for (const requirement of qualification.waived_requirements ?? [])
      notes.push(`Waives ${requirement.label}${requirement.link_suffix ?? ""}`);
  }
  const incoming = context === "incoming";
  const needsRule = unresolved || !!(grant?.condition && !grant.description);
  const source =
    context !== "outgoing" ||
    needsRule ||
    qualification.evidence?.some((item) => item.navigation?.passage)
      ? qualificationSource(occurrence, needsRule, ordinaryRead)
      : undefined;
  return {
    qualification,
    notes,
    source,
    covered,
    additional: incoming ? [] : routeRequirements(residual),
    independent:
      !incoming && qualification.normal_entry
        ? routeRequirements(qualification.route_requirements)
        : [],
  };
}

function qualificationSource(
  occurrence: ProgressionAccessOccurrenceView,
  needsRule: boolean,
  ordinaryRead?: RecordNavigationView | null,
): RecordNavigationView | undefined {
  const evidence = occurrence.qualification?.evidence?.find(
    (item) => item.kind === "route_prerequisite_rule",
  );
  const explanation = evidence?.location;
  if (!explanation && !needsRule) return;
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

function routeRequirements(residual: ProgressionResidualView) {
  return residual.kind === "required" ||
    (residual.kind === "incomplete" && residual.disposition === "applicable")
    ? residual.requirements
    : [];
}

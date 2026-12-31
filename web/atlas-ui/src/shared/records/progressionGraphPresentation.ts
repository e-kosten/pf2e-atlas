import { optionSummary } from "./ProgressionRelationship";
import type { ProgressionRoute } from "./progressionRoute";
import { routeLevel } from "./progressionAccessPresentation";
import type { SpellGraphRankView } from "../../generated/atlas";
import type { GraphRelation, GraphItem } from "./progressionGraphModel";

export function spellOnwardSummary(rank: SpellGraphRankView) {
  if (!rank.onward) return;
  return (
    rank.onward + (rank.onward === 1 ? " spell" : " spells") + " used in prerequisites"
  );
}

export function graphOptionSummary(item: GraphItem) {
  const rank = item.step?.spell?.graph;
  return rank ? spellOnwardSummary(rank) : optionSummary(item.optionCount);
}

export function cardContext(item: GraphItem) {
  return [
    cardType(item),
    item.hiddenInputs &&
      (item.hiddenInputs === 1
        ? "1 hidden input"
        : item.hiddenInputs + " hidden inputs"),
    item.offerMaximum != null ? "Up to level " + item.offerMaximum : undefined,
    item.distinction ?? (!item.omitSourceOnCard && item.visitLabel),
  ]
    .filter(Boolean)
    .join(" · ");
}

export function cardMetadata(item: GraphItem) {
  return (
    [cardContext(item), graphOptionSummary(item)].filter(Boolean).join(" · ") ||
    undefined
  );
}

function cardType(item: GraphItem) {
  if (item.step?.spell?.graph) return item.step.spell.graph.timing;
  if (item.decision) return "With " + item.decision.input.label;
  if (item.rank != null) return `Rank ${item.rank}`;
  if (item.level != null) return `Level ${item.level}`;
  if (item.kind === "authored_text") return "Source text";
}

type ConnectionRole =
  | ProgressionRoute["kind"]
  | "decision"
  | "membership"
  | "pool"
  | "conditional_grant"
  | "conditional_access"
  | "prerequisite"
  | "fact"
  | "factContribution"
  | "contribution"
  | "alternative";

export type ConnectionTreatment = ConnectionRole | "multiple";

export const connectionStyles = {
  build_link: { label: "Character choice", dash: "6 3" },
  pool: { label: "Collection", dash: "7 2 1 2" },
  membership: { label: "Membership", dash: "5 2 1 2" },
  fact: { label: "Character fact", dash: "4 3" },
  factContribution: { label: "Contributes toward", dash: "2 3" },
  prerequisite: { label: "Prerequisite", dash: undefined },
  decision: { label: "Choice", dash: "6 2 2 2" },
  contribution: { label: "Contributes to", dash: "2 4" },
  conditional_grant: { label: "Conditional grant", dash: "8 2 2 2 2 2" },
  conditional_access: { label: "Conditional access", dash: "7 3 2 3" },
  offer: { label: "Offer", dash: "10 4" },
  effect: { label: "Effect", dash: "5 2 3 2" },
  grant: { label: "Grant", dash: "3 3" },
  declared_grant: { label: "Declared grant", dash: "2 3 5 3" },
  rank_increase: { label: "Standard skill increase", dash: "8 3 2 3" },
  heritage_choice: { label: "Heritage choice", dash: "5 3 2 3" },
  companion_choice: { label: "Companion choice", dash: "10 4" },
  companion_access: { label: "Companion access", dash: "4 3 1 3" },
  required_dedication: { label: "Required dedication", dash: "1 2 5 2" },
  alternative: { label: "Alternative", dash: "6 3" },
  reference: { label: "Referenced record", dash: "1 4" },
  multiple: { label: "Multiple types", dash: "4 2 1 2 1 3" },
} satisfies Record<ConnectionTreatment, { label: string; dash: string | undefined }>;

export function namedSpellAward(route: ProgressionRoute) {
  if (
    "mechanism" in route &&
    route.award?.receipt.spell &&
    !route.award.receipt.contributor
  )
    return route.award;
}

export function connectionRole(route: ProgressionRoute) {
  if (
    route.kind === "build_link" &&
    (route.role === "membership" || route.role === "pool")
  )
    return route.role;
  if (
    route.kind === "build_link" &&
    (route.role === "fact" || route.role === "contribution")
  )
    return route.role === "contribution" ? "factContribution" : route.role;
  if (
    "mechanism" in route &&
    route.mechanism.kind === "selectable" &&
    route.mechanism.selection.kind === "adopted_ancestry_feat"
  )
    return "conditional_access";
  const award = namedSpellAward(route);
  if (award?.receipt.spell) {
    const { role, spell } = award.receipt;
    if (role === "offer") return "offer";
    if (
      role === "conditional" ||
      (spell.kind === "rule" && spell.rule.limit.kind === "advanced_school")
    )
      return "conditional_grant";
  }
  const receipt =
    route.kind === "declared_grant"
      ? route.award?.receipt
      : route.kind === "effect" && route.outcome.effect.kind === "receive"
        ? route.outcome.effect.value
        : undefined;
  if (receipt?.contributor) {
    if (receipt.role === "offer") return "offer";
    if (receipt.role === "conditional") return "conditional_grant";
  }
  if (route.kind !== "effect") return route.kind;
  const { effect, selection } = route.outcome;
  if (effect.kind === "proficiency") return "grant";
  if (
    effect.kind === "advancement" &&
    effect.value.kind === "capability" &&
    effect.value.value.operation.kind === "grant"
  ) {
    return selection === "automatic" ? "conditional_grant" : "grant";
  }
  return "effect";
}

export function connectionRoles(edge: GraphRelation): ConnectionRole[] {
  if (edge.reference) return ["reference"];
  if (edge.leg === "decision") return ["decision"];
  if (edge.leg === "input") return ["contribution"];
  const roles = new Set<ConnectionRole>();
  if (!edge.accessOnly) roles.add(edge.alternative ? "alternative" : "prerequisite");
  for (const route of edge.access ?? []) roles.add(connectionRole(route));
  return [...roles];
}

export function connectionTreatment(edge: GraphRelation): ConnectionTreatment {
  const roles = connectionRoles(edge);
  if (roles.length === 2 && roles.includes("prerequisite") && roles.includes("offer"))
    return "prerequisite";
  return roles.length > 1 ? "multiple" : roles[0];
}

export function accessLabel(route: ProgressionRoute) {
  const { label } = route;
  const kind = connectionRole(route);
  const level = routeLevel(route);
  const award = namedSpellAward(route);
  if (award) {
    return level == null
      ? label
      : label +
          " · " +
          (award.spell_class ? award.spell_class + " level " : "Level ") +
          level;
  }
  const phrase = {
    conditional_access: label,
    conditional_grant: route.kind === "declared_grant" ? "Conditionally grants" : label,
    build_link: label,
    membership: "Includes",
    pool: label,
    fact: label,
    factContribution: label,
    effect: label,
    grant:
      route.kind === "effect" && route.outcome.effect.kind === "advancement"
        ? label
        : "Grants",
    declared_grant: "Declares a grant",
    rank_increase: "Standard skill increase",
    companion_choice: label,
    companion_access: label,
    heritage_choice: label,
    reference: "References",
    required_dedication: "Requires dedication",
    offer: "Offers",
  }[kind];
  if (level == null) return phrase;
  return kind === "rank_increase"
    ? `${phrase} from level ${level}`
    : `${phrase} at level ${level}`;
}

// The same choice can arrive as an offer on the forward page and a
// decision on the reverse page. Keep its accessible name bidirectional.
export function describeAccess(
  source: string,
  route: ProgressionRoute,
  target: string,
) {
  if (namedSpellAward(route)) {
    return [source, accessLabel(route), target].join(" · ");
  }
  if (
    (route.kind === "offer" && routeLevel(route) == null) ||
    (route.kind === "build_link" &&
      (route.role === "decision" || route.role === "provider" || route.role === "pool"))
  )
    return source + " offers " + target;
  return source + " " + accessLabel(route).toLowerCase() + " · " + target;
}

export const downstreamConnections = "downstream connections";

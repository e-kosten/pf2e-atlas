import type { ProgressionPathAccessView } from "../../generated/atlas";
import type { GraphItem, GraphRelation } from "./progressionGraphModel";

export function graphLevelLabel(item: GraphItem): string | undefined {
  const rank = item.navigation?.spell_rank;
  if (rank != null) return `Rank ${rank}`;
  if (item.level != null) return `Level ${item.level}`;
}

type ConnectionRole =
  ProgressionPathAccessView["kind"] | "prerequisite" | "alternative" | "reference";

export type ConnectionTreatment = ConnectionRole | "multiple";

export const connectionStyles = {
  prerequisite: { label: "Prerequisite", dash: undefined },
  offer: { label: "Offer", dash: "10 4" },
  grant: { label: "Grant", dash: "3 3" },
  declared_grant: { label: "Declared grant", dash: "2 3 5 3" },
  rank_increase: { label: "Standard skill increase", dash: "8 3 2 3" },
  companion_access: { label: "Companion access", dash: "4 3 1 3" },
  required_dedication: { label: "Required dedication", dash: "1 2 5 2" },
  alternative: { label: "Alternative", dash: "6 3" },
  reference: { label: "Referenced record", dash: "1 4" },
  multiple: { label: "Multiple types", dash: "4 2 1 2 1 3" },
} satisfies Record<ConnectionTreatment, { label: string; dash: string | undefined }>;

export function connectionRoles(edge: GraphRelation): ConnectionRole[] {
  if (edge.reference) return ["reference"];
  const roles = new Set<ConnectionRole>();
  if (!edge.accessOnly) roles.add(edge.alternative ? "alternative" : "prerequisite");
  for (const route of edge.access ?? []) roles.add(route.kind);
  return [...roles];
}

export function connectionTreatment(edge: GraphRelation): ConnectionTreatment {
  const roles = connectionRoles(edge);
  return roles.length > 1 ? "multiple" : roles[0];
}

export function accessLabel({ kind, label, level }: ProgressionPathAccessView) {
  const phrase = {
    grant: "Grants",
    declared_grant: "Declares a grant",
    rank_increase: "Standard skill increase",
    companion_access: label,
    reference: "References",
    required_dedication: "Requires dedication",
    offer: "Offers",
  }[kind];
  if (level == null) return phrase;
  return kind === "rank_increase"
    ? `${phrase} from level ${level}`
    : `${phrase} at level ${level}`;
}

export const downstreamConnections = "downstream connections";

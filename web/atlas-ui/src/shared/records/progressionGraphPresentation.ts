import type { ProgressionPathAccessView } from "../../generated/atlas";
import type { GraphRelation } from "./progressionGraphModel";

type ConnectionRole =
  ProgressionPathAccessView["kind"] | "prerequisite" | "alternative" | "reference";

export type ConnectionTreatment = ConnectionRole | "multiple";

export const connectionStyles = {
  prerequisite: { label: "Prerequisite", dash: undefined },
  offer: { label: "Offer", dash: "10 4" },
  grant: { label: "Grant", dash: "3 3" },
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

export function accessLabel({ kind, level }: ProgressionPathAccessView) {
  const phrase =
    kind === "grant"
      ? "Grants"
      : kind === "required_dedication"
        ? "Requires dedication"
        : "Offers";
  return level != null ? `${phrase} at level ${level}` : phrase;
}

export const downstreamConnections = "downstream connections";

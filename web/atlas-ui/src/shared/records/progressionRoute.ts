import type {
  ProgressionPathAccessView,
  ProgressionLinkView,
} from "../../generated/atlas";

// The graph also draws verified decision and fact links. They have no receipt,
// access mechanism or level of their own.
export type ProgressionRoute =
  | ProgressionPathAccessView
  | {
      kind: "build_link";
      role: ProgressionLinkView["role"] | "membership";
      id: string;
      label: string;
      notes?: string[];
      level: null;
      evidence: null;
    };

/** Relationship summaries describe elective destinations. The card itself
 * can still show what that subject opens when drawn from another direction. */
export function comparesOptions(route: ProgressionRoute) {
  if ("mechanism" in route)
    return route.award
      ? route.award.receipt.role === "offer" &&
          route.award.receipt.spell?.kind !== "cleric_list"
      : route.kind === "offer";
  switch (route.kind) {
    case "build_link":
      return (
        route.role === "decision" ||
        route.role === "pool" ||
        route.role === "membership"
      );
    case "heritage_choice":
    case "companion_choice":
      return true;
    case "effect":
      return (
        route.outcome.effect.kind === "receive" &&
        route.outcome.effect.value.role === "offer" &&
        route.outcome.effect.value.spell?.kind !== "cleric_list"
      );
    default:
      return false;
  }
}

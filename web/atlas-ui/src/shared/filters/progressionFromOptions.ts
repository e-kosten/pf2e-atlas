import type { ProgressionDepth, ProgressionLinkType } from "../../generated/atlas";

export const DEFAULT_PROGRESSION_LINK_TYPE = "any" satisfies ProgressionLinkType;

export const progressionLinkTypeOptions = [
  { value: "any", label: "Any progression path" },
  { value: "prerequisites", label: "Prerequisites" },
  { value: "offers_and_grants", label: "Offers and grants" },
] satisfies { value: ProgressionLinkType; label: string }[];

export const progressionDepthOptions = [
  { value: "direct", label: "Direct only" },
  { value: "any_depth", label: "Direct and indirect" },
  { value: "indirect", label: "Indirect only" },
] satisfies { value: ProgressionDepth; label: string }[];

export function isProgressionDepth(value: unknown): value is ProgressionDepth {
  return progressionDepthOptions.some((mode) => mode.value === value);
}

export function isProgressionLinkType(value: unknown): value is ProgressionLinkType {
  return progressionLinkTypeOptions.some((type) => type.value === value);
}

import type {
  ContributionRole,
  ProgressionDepth,
  ProgressionLinkType,
} from "../../generated/atlas";

export function isContributionRole(value: unknown): value is ContributionRole {
  return value === "offers" || value === "conditional_grants";
}

export const progressionLinkTypeOptions = [
  { value: "prerequisites", label: "Prerequisites" },
  { value: "offers", label: "Offers" },
  { value: "grants", label: "Automatic grants" },
  { value: "conditional_grants", label: "Conditional grants" },
  { value: "required_dedications", label: "Required dedications" },
] satisfies { value: ProgressionLinkType; label: string }[];

export const DEFAULT_PROGRESSION_LINK_TYPES: ProgressionLinkType[] = ["grants"];

export const progressionDepthOptions = [
  { value: "direct", label: "Direct only" },
  { value: "any_depth", label: "Direct and indirect" },
  { value: "indirect", label: "Indirect only" },
] satisfies { value: ProgressionDepth; label: string }[];

export function isProgressionDepth(value: unknown): value is ProgressionDepth {
  return progressionDepthOptions.some((mode) => mode.value === value);
}

export function normalizeProgressionLinkTypes(
  value: unknown,
): ProgressionLinkType[] | null {
  if (!Array.isArray(value) || !value.length) return null;
  const selected = new Set(value);
  const ordered = progressionLinkTypeOptions
    .map(({ value }) => value)
    .filter((type) => selected.has(type));
  return ordered.length === selected.size ? ordered : null;
}

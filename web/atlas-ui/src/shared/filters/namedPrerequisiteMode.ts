import type { NamedPrerequisiteMode } from "../../generated/atlas";

export const namedPrerequisiteModes = [
  { value: "direct", label: "Direct only" },
  { value: "any_depth", label: "Direct and indirect" },
  { value: "indirect", label: "Indirect only" },
] satisfies { value: NamedPrerequisiteMode; label: string }[];

export function isNamedPrerequisiteMode(
  value: unknown,
): value is NamedPrerequisiteMode {
  return namedPrerequisiteModes.some((mode) => mode.value === value);
}

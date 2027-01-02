import type { SpellOfferView } from "../../generated/atlas";

export function classBranch(spell: SpellOfferView | undefined) {
  if (!spell?.class_branch) return;
  return spell.tradition_branch
    ? spell.class_branch + " · " + spell.tradition_branch
    : spell.class_branch;
}

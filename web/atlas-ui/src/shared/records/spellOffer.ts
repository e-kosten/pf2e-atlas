import type { SpellOfferView } from "../../generated/atlas";

export function onAcquisition(spell: SpellOfferView | undefined) {
  return (
    spell?.trigger?.level === null ||
    (spell?.source.effect.kind === "rule" &&
      spell.source.effect.rule.trigger.kind === "acquisition")
  );
}

export function classBranch(spell: SpellOfferView | undefined) {
  if (!spell?.class_branch) return;
  return spell.tradition_branch
    ? spell.class_branch + " · " + spell.tradition_branch
    : spell.class_branch;
}

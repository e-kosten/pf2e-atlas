import type { ProgressionAwardView, ProgressionLinkView } from "../../generated/atlas";
import {
  spellcastingSection,
  type InspectorRow,
  type InspectorSection,
} from "./progressionGraphInspection";
import type { GraphChoice, GraphDirection, GraphItem } from "./progressionGraphModel";
import { namedSpellAward } from "./progressionGraphPresentation";
import { routeLevel } from "./progressionAccessPresentation";

export function spellRankOffer(choice: GraphChoice) {
  if (choice.kind !== "access" || choice.memberLevel !== undefined) return;
  return choice.action?.step?.spell?.graph;
}

function namedAward(choice: GraphChoice) {
  if (choice.kind !== "access" || choice.contribution) return;
  return namedSpellAward(choice.route);
}

function namedHeading(award: ProgressionAwardView, incoming: boolean) {
  const spell = award.receipt.spell;
  switch (spell?.kind) {
    case "cleric_list":
      return "Cleric spell list";
    case "repertoire":
      return "Repertoire grants";
    case "rule":
      if (spell.rule.change.kind === "repertoire" && award.receipt.role === "automatic")
        return "Repertoire grants";
      switch (spell.rule.limit.kind) {
        case "initial_school":
        case "advanced_school":
          return "School spells";
      }
      switch (award.spell_selection?.pool.kind) {
        case "curriculum":
        case "curriculum_and_branch":
        case "curriculum_and_sin":
          return incoming ? "Curriculum choices" : "Curriculum";
      }
  }
}

// Partition the existing, scoped relationship stream. Keep its original key
// for page completeness and handoff. The picker alone subdivides that stream.
type PickerPart = {
  section: InspectorSection;
  title?: string;
  budgets?: InspectorSection[];
  searches?: Map<string, ProgressionLinkView>;
};

export function spellPickerSections(
  sections: readonly InspectorSection[],
  subject: GraphItem,
  direction: GraphDirection,
  offers: readonly ProgressionLinkView[] = [],
) {
  const incoming = direction === "up";
  const parts: PickerPart[] = [];
  for (const section of sections) {
    if (!incoming && section.kind === "direct_options" && subject.step?.spell?.graph) {
      parts.push({ section, title: "Spells used in prerequisites" });
      continue;
    }
    const byTitle = new Map<string | undefined, InspectorRow[]>();
    for (const row of section.rows) {
      let title: string | undefined;
      if ("choice" in row && row.choice.kind === "access" && !row.choice.contribution) {
        const choice = row.choice;
        const offer = spellRankOffer(choice);
        const award = namedAward(choice);
        const route = choice.route;
        if (offer) {
          if (!incoming && !offer.onward) continue;
          title = incoming ? offer.group + " choices" : offer.group;
        } else if (award) {
          title = namedHeading(award, incoming);
        } else if (
          route.kind === "effect" &&
          route.outcome.effect.kind === "advancement" &&
          route.outcome.effect.value.kind === "capability" &&
          route.outcome.effect.value.value.target.kind === "spell_list"
        ) {
          title = "List access";
        }
      }
      const rows = byTitle.get(title) ?? [];
      rows.push(row);
      byTitle.set(title, rows);
    }
    for (const [title, rows] of byTitle) {
      const group = { ...section, rows };
      if (title) rows.sort(byRank);
      parts.push({
        section: group,
        title,
        budgets: incoming ? undefined : namedGroups(group),
      });
    }
  }
  // Include the exact scopes even after a card has been drawn, or when
  // its only opportunities have no paths and no inspector section exists.
  if (!incoming && offers.length) {
    const section = spellcastingSection(false);
    for (const offer of offers) {
      const title = offer.step!.spell!.graph!.group;
      let part = parts.find((p) => p.section.key === section.key && p.title === title);
      if (!part) {
        part = { section: { ...section, rows: [] }, title };
        parts.push(part);
      }
      (part.searches ??= new Map()).set(rankKey(offer), offer);
    }
  }
  return parts;
}

export function rankKey(link: ProgressionLinkView) {
  return JSON.stringify([
    link.step?.provider,
    link.step?.offer,
    link.visit_scope,
    link.witness,
  ]);
}

function byRank(a: InspectorRow, b: InspectorRow) {
  return order(a) - order(b);
}

function order(row: InspectorRow) {
  if (!("choice" in row) || row.choice.kind !== "access") return Infinity;
  const choice = row.choice;
  const rank = namedAward(choice)?.spell_selection?.rank;
  if (rank?.kind === "cantrip") return 0;
  if (rank?.kind === "exact") return rank.rank;
  return spellRankOffer(choice)?.rank ?? routeLevel(choice.route) ?? Infinity;
}

// Two decisions may have identical instructions. Conversely, an extension
// and a base school can share a budget without sharing a provider.
function namedGroups(group: InspectorSection) {
  const budgets = new Map<string, InspectorSection>();
  for (const row of group.rows) {
    if (!("choice" in row)) continue;
    const award = namedAward(row.choice);
    if (!award?.spell_budget || !award.spell_group || !award.spell_selection) continue;
    const part = budgets.get(award.spell_budget) ?? {
      ...group,
      key: award.spell_budget,
      title: award.spell_group,
      rows: [] as InspectorRow[],
    };
    part.rows.push(row);
    budgets.set(award.spell_budget, part);
  }
  if (budgets.size)
    return [...budgets.values()].sort((a, b) => byRank(a.rows[0], b.rows[0]));
}

export function namedSpellDetails(choice: GraphChoice, nested: boolean) {
  const award = namedAward(choice);
  if (!award || choice.kind !== "access") return;
  if (nested && award.spell_selection)
    return [
      award.spell_group_note,
      ...(choice.item.qualifications ?? []),
      ...(award.spell_selection.pool.kind === "named" && "mechanism" in choice.route
        ? (choice.route.notes ?? [])
        : []),
    ];
}

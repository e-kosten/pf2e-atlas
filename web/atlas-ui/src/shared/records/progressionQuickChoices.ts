import type { ProgressionLinkView } from "../../generated/atlas";
import type { GraphAddition } from "./progressionGraphProposal";
import type { QuickSource } from "./progressionGraphSession";
import type { GraphChoice, GraphItem } from "./progressionGraphModel";
import type { ListTarget } from "./ProgressionListLayout";
import { isComparison, subjectId } from "./progressionGraphModel";
import {
  contributionSections,
  inspectorRowPresentation,
  levelSections,
  quickConnection,
  sectionOptions,
  type InspectedChoice,
  type InspectorSection,
} from "./progressionGraphInspection";
import { recordCaptions } from "./progressionRecordIdentity";
import { optionSummary } from "./ProgressionRelationship";
import {
  namedSpellDetails,
  rankKey,
  spellPickerSections,
  spellRankOffer,
} from "./progressionQuickSpells";
import { spellOnwardSummary } from "./progressionGraphPresentation";

export const quickLevelLimit = 10;

type RowPresentation = ReturnType<typeof inspectorRowPresentation>;

export type QuickEntry = {
  key: string;
  title: string;
  details: string;
  leadsTo?: string;
  navigation?: RowPresentation["navigation"];
  target?: RowPresentation["target"];
  addition: GraphAddition;
  browse?: ProgressionLinkView;
};

export function canPreviewChoice(entry: QuickEntry) {
  return !!(entry.navigation || entry.target || quickConnection(entry.addition.row));
}

type SearchRank = Pick<QuickEntry, "key" | "title" | "details"> & {
  browse: ProgressionLinkView;
  leadsTo?: never;
};

export type QuickSection = {
  sharedDetails?: string[];
  key: string;
  heading: string;
  label: string;
  section: InspectorSection;
  complete: boolean;
  drawn: number;
  // Only entries with additions may participate in checking or bulk edits.
  direct: (QuickEntry | SearchRank)[];
  entries: QuickEntry[];
  children: QuickSection[];
};

function heading(section: InspectorSection) {
  switch (section.kind) {
    case "prerequisites":
      return "Requires";
    case "providers":
      return "Offered by";
    case "direct_options":
      return "Offers";
    default:
      return section.title;
  }
}

function occurrenceIdentity(choice: GraphChoice) {
  if (choice.kind !== "access")
    return [choice.id, choice.clause, choice.group, choice.reference];
  const { route, contribution, action } = choice;
  return [
    choice.id,
    route.id,
    route.path?.id,
    route.path?.witness,
    route.path?.inputOffer,
    action?.role,
    action?.witness,
    contribution?.decision_id,
    contribution?.group_id,
    contribution?.binding,
  ];
}

// The same named destination may be missing through more than one source.
// Keep the action scoped to the exact visit and all of its verified uses.
function choiceKey(row: InspectedChoice) {
  return (row.occurrences ?? [row.choice])
    .flatMap((c) => c.variants ?? [c])
    .map(occurrenceIdentity);
}

function entryDetails(display: RowPresentation, choice: GraphChoice, caption?: string) {
  const { facts, description, level, comparison } = display;
  const access = choice.kind === "access" ? choice : undefined;
  return [
    ...new Set(
      [
        level != null ? "Level " + level : undefined,
        caption,
        ...facts,
        comparison?.role,
        comparison?.timing,
        ...(comparison?.notes ?? []),
        description,
        access?.alternate ? access.action?.title : undefined,
        choice.distinction,
      ].filter(Boolean),
    ),
  ].join(" · ");
}

export function quickSections(
  id: string,
  source: QuickSource,
  items: ReadonlyMap<string, GraphItem>,
  preview?: { id: string; item: GraphItem },
) {
  const result: QuickSection[] = [];
  const subject = items.get(id) ?? (preview?.id === id ? preview.item : undefined);
  if (!subject || source.ambiguous) return result;
  for (const [direction, sections] of source.sections) {
    for (const { section, title, budgets, searches } of spellPickerSections(
      sections,
      subject,
      direction,
      source.rankOffers,
    )) {
      const label = title ?? heading(section);
      const scope = [id, subjectId(source.owner), direction, section.key];
      if (title) scope.push(title);
      const children = budgets ?? contributionSections(section);
      // A full first page can contain only one level. Keep its section key
      // and every row stable while later levels are still being read.
      const parts = children.length
        ? children
        : title
          ? []
          : levelSections(section, section.rows.length > quickLevelLimit);
      const complete = source.complete.has(section.key);
      const nested = parts.map((part) =>
        buildSection(
          part,
          [...scope, part.key],
          part.title,
          part.contribution
            ? part.contribution.provider.label +
                " with " +
                part.contribution.input.label
            : label + " · " + part.title,
        ),
      );
      const nestedRows = new Set(parts.flatMap((part) => part.rows));
      const parent = buildSection(section, scope, label, label, nestedRows);
      for (const child of nested) {
        parent.drawn += child.drawn;
        if (!child.entries.length) continue;
        parent.entries.push(...child.entries);
        parent.children.push(child);
      }
      if (searches) {
        for (const entry of parent.entries) {
          const choice = entry.addition.row.choice;
          if (choice.kind !== "access" || !choice.action) continue;
          const key = rankKey(choice.action);
          entry.browse = searches.get(key);
          searches.delete(key);
        }
        const drawn = new Set(
          section.rows.flatMap((row) =>
            "choice" in row &&
            (row.connector || row.via) &&
            row.choice.kind === "access" &&
            row.choice.action
              ? [rankKey(row.choice.action)]
              : [],
          ),
        );
        for (const [key, browse] of searches) {
          const rank = browse.step!.spell!.graph!;
          parent.direct.push({
            key,
            title: rank.label,
            details: [rank.timing, drawn.has(key) ? "On graph" : undefined]
              .filter(Boolean)
              .join(" · "),
            browse,
          });
        }
        parent.direct.sort(
          (a, b) =>
            (a.browse?.step?.spell?.graph?.rank ?? Infinity) -
            (b.browse?.step?.spell?.graph?.rank ?? Infinity),
        );
      }
      if (parent.direct.length || parent.entries.length) result.push(parent);

      function buildSection(
        group: InspectorSection,
        path: string[],
        name: string,
        caption: string,
        nestedRows?: ReadonlySet<InspectorSection["rows"][number]>,
      ): QuickSection {
        const seen = new Set<string>();
        const rows = group.rows.filter((row) => {
          if (
            !("choice" in row) ||
            nestedRows?.has(row) ||
            row.represented ||
            isComparison(row.choice)
          )
            return false;
          const key = JSON.stringify(choiceKey(row));
          if (seen.has(key)) return false;
          seen.add(key);
          return true;
        });
        const display = sectionOptions(rows, direction);
        const available: {
          row: InspectedChoice;
          presentation: RowPresentation;
        }[] = [];
        let drawn = 0;
        for (const row of display) {
          if (!("choice" in row)) continue;
          if (row.connector || row.via) {
            drawn++;
            continue;
          }
          available.push({
            row,
            presentation: inspectorRowPresentation(row, subject!, direction),
          });
        }
        const recordCaption = recordCaptions(
          available.map((r) => r.presentation),
          subject,
        );
        const namedRows = available.map(({ row }) =>
          namedSpellDetails(row.choice, !!budgets && group !== section),
        );
        const sharedDetails =
          complete && available.length > 1
            ? namedRows[0]?.filter(
                (term): term is string =>
                  !!term && namedRows.every((details) => !!details?.includes(term)),
              )
            : undefined;
        const direct = available.map(({ row, presentation }, index) => {
          const rank = spellRankOffer(row.choice);
          const caption = recordCaption(presentation)?.text;
          const named = namedRows[index]?.filter(
            (term) => !term || !sharedDetails?.includes(term),
          );
          return {
            key: JSON.stringify([path, choiceKey(row)]),
            title: rank
              ? direction === "up"
                ? rank.provider
                : rank.label
              : presentation.label,
            navigation: presentation.navigation,
            target: presentation.target,
            leadsTo: rank
              ? spellOnwardSummary(rank)
              : optionSummary(presentation.optionCount),
            details: rank
              ? [direction === "up" && rank.label, rank.timing, row.choice.distinction]
                  .filter(Boolean)
                  .join(" · ")
              : named
                ? [caption, ...named, row.choice.distinction]
                    .filter(Boolean)
                    .join(" · ")
                : entryDetails(presentation, row.choice, caption),
            addition: { direction, row },
          };
        });
        return {
          key: JSON.stringify(path),
          heading: name,
          sharedDetails,
          label: caption,
          section: group,
          complete,
          drawn,
          direct,
          entries: [...direct],
          children: [],
        };
      }
    }
  }
  return result;
}

export function filterQuickSections(
  sections: readonly QuickSection[],
  criteria: {
    additionsOnly?: boolean;
    filter?: string;
    leadsOnly?: boolean;
    checked?: ReadonlySet<string>;
  },
): QuickSection[] {
  const { filter, leadsOnly, checked } = criteria;
  const query = filter?.trim().toLocaleLowerCase();
  if (!query && !checked && !leadsOnly && !criteria.additionsOnly) return [...sections];
  return sections.flatMap((section) => {
    const children = filterQuickSections(section.children, criteria);
    const direct = section.direct.filter((entry) => {
      if (criteria.additionsOnly && !("addition" in entry)) return false;
      if (checked) return checked.has(entry.key);
      if (leadsOnly && !entry.leadsTo) return false;
      return (
        !query ||
        [section.label, entry.title, entry.details, entry.leadsTo]
          .join(" ")
          .toLocaleLowerCase()
          .includes(query)
      );
    });
    const entries = direct
      .filter((row) => "addition" in row)
      .concat(children.flatMap((child) => child.entries));
    return direct.length || entries.length
      ? [{ ...section, direct, entries, children }]
      : [];
  });
}

export function quickDestination(
  sections: readonly QuickSection[],
  target: ListTarget,
) {
  const parent = sections.find((section) => section.section.key === target.section);
  if (!parent) return;
  const focus = target.focus;
  const child =
    focus &&
    parent.children.find(
      ({ section }) =>
        section.contribution?.decision_id === focus.decision &&
        section.contribution.group_id === focus.group,
    );
  const entry =
    child &&
    focus?.member &&
    child.entries.find(({ addition: { row } }) =>
      (row.occurrences ?? [row.choice]).some(
        (c) => c.kind === "access" && c.route.id === focus.member,
      ),
    );
  return { parent, child, entry };
}

import {
  graphSubject,
  isJoin,
  type GraphContents,
  type GraphDirection,
  type GraphItem,
  type GraphRelation,
} from "./progressionGraphModel";
import type { InspectedChoice } from "./progressionGraphSession";

type KnownRelationship = {
  id: string;
  item: GraphItem;
  node: string;
  connector?: string;
  selectCard: boolean;
  alternative: boolean;
  inputs: KnownRelationship[];
};

export type InspectorRow = InspectedChoice | KnownRelationship;

export function inspectorRowKey(row: InspectorRow) {
  if (!("choice" in row)) return row.id;
  const { choice } = row;
  return choice.kind === "access" && choice.route.kind === "reference"
    ? JSON.stringify([choice.source, choice.target, "reference"])
    : choice.id;
}

export function inspectorGroups(
  selected: string,
  direction: GraphDirection,
  contents: GraphContents,
  painted: readonly GraphRelation[],
  inspected: readonly InspectedChoice[],
) {
  const relationships: InspectorRow[] = [];
  const access: InspectorRow[] = [];
  const references: InspectorRow[] = [];
  const relationIds = new Set<string>();
  const referenceIds = new Set<string>();
  for (const row of inspected) {
    if (row.choice.kind !== "access") {
      relationships.push(row);
      if (row.connector) relationIds.add(row.connector);
    } else if (row.choice.route.kind === "reference") {
      references.push(row);
      if (row.connector) referenceIds.add(row.connector);
    } else access.push(row);
  }

  const selectedItem = contents.items.get(selected);
  const paintedIds = new Set(painted.map(({ id }) => id));
  const known =
    selectedItem && !graphSubject(selectedItem) ? contents.relations.values() : painted;
  for (const edge of known) {
    if (
      edge.accessOnly ||
      (direction === "up" ? edge.target : edge.source) !== selected
    )
      continue;
    if ((edge.reference ? referenceIds : relationIds).has(edge.id)) continue;
    const row = knownRow(edge, direction);
    if (row) (edge.reference ? references : relationships).push(row);
  }

  function knownRow(
    edge: GraphRelation,
    direction: GraphDirection,
  ): KnownRelationship | undefined {
    const node = direction === "up" ? edge.source : edge.target;
    const item = contents.items.get(node);
    if (!item) return;
    const inputs =
      isJoin(item) && direction === "up"
        ? [...contents.relations.values()].flatMap((input) => {
            if (
              input.target !== node ||
              input.reference ||
              input.accessOnly ||
              relationIds.has(input.id)
            )
              return [];
            const row = knownRow(input, "up");
            return row ? [row] : [];
          })
        : [];
    return {
      id: edge.reference
        ? JSON.stringify([edge.source, edge.target, "reference"])
        : (edge.witness ?? edge.id),
      item,
      node,
      connector: paintedIds.has(edge.id) ? edge.id : undefined,
      selectCard: direction === "up" && isJoin(contents.items.get(edge.target)!),
      alternative: edge.alternative,
      inputs,
    };
  }

  return [
    {
      title:
        direction === "down"
          ? "Required by"
          : selectedItem?.kind === "any_of"
            ? "Any one"
            : selectedItem?.kind === "all_of"
              ? "All of"
              : "Prerequisites",
      rows: relationships,
    },
    { title: direction === "up" ? "Available through" : "Access routes", rows: access },
    {
      title: direction === "up" ? "Referenced record" : "Referenced by",
      rows: references,
    },
  ].filter(({ rows }) => rows.length);
}

import {
  directPrerequisitePeers,
  graphItemId,
  graphSubject,
  independentPrerequisitePath,
  isJoin,
  isSupersededOffer,
  requirementItemId,
  witnessId,
  type GraphChoice,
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
  alternative: boolean;
  inputs: KnownRelationship[];
};

type Offer = Extract<GraphChoice, { kind: "access" }>;

export type InspectorRow = (InspectedChoice | KnownRelationship) & {
  relatedOffers?: Offer[];
};

export function choiceHasDetails(choice: GraphChoice, targetLevel?: number) {
  if (choice.kind !== "access")
    return Boolean(choice.clause.link_suffix || choice.clause.children.length);
  const { route } = choice;
  const printed = route.feat_level ?? targetLevel;
  return Boolean(
    route.kind !== "reference" ||
    route.evidence ||
    route.notes?.length ||
    route.selector_level != null ||
    (route.level != null && printed != null && route.level !== printed) ||
    choice.optionRequirements.length,
  );
}

export function inspectorRowNode(row: InspectorRow, direction: GraphDirection) {
  if (!("choice" in row)) return row.node;
  const { choice } = row;
  if (choice.kind === "access")
    return direction === "up" ? choice.source : choice.target;
  const owner = graphItemId(choice.item);
  if (choice.kind === "dependent" || !owner) return owner;
  return requirementItemId(owner, choice.clause);
}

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
      relationships.push({ ...row });
      if (row.connector) relationIds.add(row.connector);
    } else if (row.choice.route.kind === "reference") {
      references.push(row);
      if (row.connector) referenceIds.add(row.connector);
    } else access.push(row);
  }

  const selectedItem = contents.items.get(selected);
  const independentWitness = witnessId(selected, independentPrerequisitePath);
  const conjunction =
    direction === "up"
      ? [...contents.relations.values()].find(
          ({ witness, source }) =>
            witness === independentWitness &&
            contents.items.get(source)?.kind === "all_of",
        )
      : undefined;
  const conjunctionEdge = conjunction
    ? painted.find(({ witness }) => witness === independentWitness)
    : undefined;
  const simplifiedInputs =
    conjunctionEdge && conjunction && conjunctionEdge.source !== conjunction.source
      ? [...contents.relations.values()].filter(
          ({ source, target }) =>
            source === conjunctionEdge.source && target === conjunction.source,
        )
      : [];
  const simplifiedInput =
    simplifiedInputs.length === 1 ? simplifiedInputs[0] : undefined;
  if (simplifiedInput) {
    const row = relationships.find(
      (row) => inspectorRowKey(row) === simplifiedInput.witness,
    );
    if (row) row.connector = conjunctionEdge?.id;
  }
  const represented = new Set(relationships.map(inspectorRowKey));
  const paintedIds = new Set(painted.map(({ id }) => id));
  const known =
    selectedItem && !graphSubject(selectedItem) ? contents.relations.values() : painted;
  const candidates = conjunction
    ? [
        ...known,
        ...[...contents.relations.values()].filter(
          ({ target }) => target === conjunction.source,
        ),
      ]
    : known;
  for (const edge of candidates) {
    if (
      edge.accessOnly ||
      (conjunction && edge.witness === independentWitness) ||
      ((direction === "up" ? edge.target : edge.source) !== selected &&
        edge.target !== conjunction?.source)
    )
      continue;
    if ((edge.reference ? referenceIds : relationIds).has(edge.id)) continue;
    const row = knownRow(edge, direction);
    if (!row || represented.has(row.id)) continue;
    represented.add(row.id);
    (edge.reference ? references : relationships).push(row);
  }

  const direct = directPrerequisitePeers(
    selected,
    direction,
    contents,
    painted,
    inspected,
  );
  const distinctAccess = access.filter((row) => {
    if (
      !("choice" in row) ||
      row.choice.kind !== "access" ||
      !isSupersededOffer(row.choice, direction, direct)
    )
      return true;
    const offer = row.choice;
    const peer = direction === "up" ? offer.source : offer.target;
    const prerequisite = relationships.find((requirement) =>
      directPrerequisitePeers(
        selected,
        direction,
        contents,
        requirement.connector
          ? painted.filter(({ id }) => id === requirement.connector)
          : [],
        "choice" in requirement ? [requirement] : [],
      ).has(peer),
    );
    if (!prerequisite) return true;
    (prerequisite.relatedOffers ??= []).push(offer);
    return false;
  });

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
      connector:
        edge.id === simplifiedInput?.id
          ? conjunctionEdge?.id
          : paintedIds.has(edge.id)
            ? edge.id
            : undefined,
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
      conjunctionConnector: conjunctionEdge?.id,
    },
    {
      title: direction === "up" ? "Available through" : "Access routes",
      rows: distinctAccess,
    },
    {
      title: direction === "up" ? "Referenced record" : "Referenced by",
      rows: references,
    },
  ].filter(({ rows }) => rows.length);
}

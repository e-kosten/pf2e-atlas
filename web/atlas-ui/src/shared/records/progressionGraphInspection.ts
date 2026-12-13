import type {
  ProgressionPathAccessView,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  directPrerequisitePeers,
  graphItemId,
  graphRequirementWitness,
  graphSubject,
  independentPrerequisitePath,
  isDirectPrerequisite,
  isJoin,
  requirementItemId,
  shownDependents,
  witnessId,
  type GraphChoice,
  type GraphContents,
  type GraphDirection,
  type GraphItem,
  type GraphModel,
  type GraphRelation,
} from "./progressionGraphModel";
import {
  accessLabel,
  connectionStyles,
  connectionTreatment,
} from "./progressionGraphPresentation";
import { progressionLevelFacts } from "./ProgressionRelationship";

export type InspectedChoice = { choice: GraphChoice; connector?: string };
export type GraphRelationship =
  | { kind: "connector"; id: string }
  | {
      kind: "choice";
      subject: string;
      direction: GraphDirection;
      id: string;
      choice: GraphChoice;
    };

type Endpoint = { label: string; id?: string; navigation?: RecordNavigationView };
type Endpoints = Pick<GraphRelation, "source" | "target">;
type Requirements = readonly ProgressionRequirementView[];
type Offer = Extract<GraphChoice, { kind: "access" }>;

export type ConnectionExplanation = {
  from: Endpoint;
  to: Endpoint;
  label: string;
  accessibleLabel?: string;
  routes: readonly ProgressionPathAccessView[];
  requirements?: Requirements;
  targetLevel?: number;
  prerequisite?: boolean;
  qualifier?: string;
};

export type RelationshipFacts = {
  offers: readonly Offer[];
  requirements?: Requirements;
};

type ConnectionProjection = {
  explanation: ConnectionExplanation;
  direct?: Endpoints;
  target?: GraphItem;
  witness?: ProgressionRequirementView;
};

type KnownRelationship = {
  id: string;
  item: GraphItem;
  node: string;
  connector?: string;
  alternative: boolean;
  inputs: KnownRelationship[];
};

export type InspectorRow = (InspectedChoice | KnownRelationship) & {
  relatedOffers?: Offer[];
};

function choiceHasDetails(choice: GraphChoice, targetLevel?: number) {
  if (choice.kind !== "access")
    return Boolean(choice.clause.link_suffix || choice.clause.children.length);
  const { route } = choice;
  const printed = route.feat_level ?? targetLevel;
  return Boolean(
    route.kind !== "reference" ||
    route.notes?.length ||
    route.selector_level != null ||
    (route.level != null && printed != null && route.level !== printed) ||
    choice.optionRequirements.length,
  );
}

function describeChoice(
  subject: GraphItem,
  direction: GraphDirection,
  choice: GraphChoice,
) {
  const incoming = direction === "up";
  return {
    targetLevel: incoming ? subject.level : choice.item.level,
    qualifier:
      choice.kind === "dependent" && choice.qualified
        ? choice.requirementLabel
        : undefined,
  };
}

export function inspectorRowPresentation(
  row: InspectorRow,
  subject: GraphItem,
  direction: GraphDirection,
) {
  const choice = "choice" in row ? row.choice : undefined;
  const item = "choice" in row ? row.choice.item : row.item;
  const context = choice && describeChoice(subject, direction, choice);
  const targetLevel =
    context?.targetLevel ?? (direction === "up" ? subject.level : item.level);
  const accessRoute = choice?.kind === "access" ? choice.route : undefined;
  const routes = accessRoute
    ? [accessRoute]
    : (row.relatedOffers ?? []).map((offer) => offer.route);
  const summaries = routes.map((route) => {
    if (route.kind === "reference") return [];
    const repeatedOfferLevel =
      !accessRoute && route.kind === "offer" && route.level === targetLevel;
    const repeatedPrintedLevel =
      !accessRoute && direction === "down" && route.feat_level === item.level;
    return [
      ...(repeatedOfferLevel ? [] : [accessLabel(route)]),
      ...progressionLevelFacts({
        feat_level: repeatedPrintedLevel ? undefined : route.feat_level,
        selector_level: route.selector_level,
      }),
    ];
  });
  const facts = (summaries[0] ?? []).filter((fact) =>
    summaries.every((summary) => summary.includes(fact)),
  );
  return {
    id: inspectorRowKey(row),
    label: choice?.label ?? item.label,
    navigation:
      choice?.kind === "prerequisite" ? choice.clause.navigation : item.navigation,
    level: accessRoute?.kind === "offer" ? undefined : item.level,
    facts,
    description:
      context?.qualifier ??
      (!("choice" in row) && row.alternative ? "Alternative" : undefined),
    hasDetails: Boolean(
      (choice && choiceHasDetails(choice, targetLevel)) ||
      row.relatedOffers?.some((offer) => choiceHasDetails(offer, targetLevel)),
    ),
  };
}

function prerequisiteEndpoints(
  contents: GraphContents,
  subject: string,
  direction: GraphDirection,
  choice?: InspectedChoice,
  connector?: GraphRelation,
): Endpoints | undefined {
  const [peer] = directPrerequisitePeers(
    subject,
    direction,
    contents,
    connector ? [connector] : [],
    choice ? [choice] : [],
  );
  if (peer)
    return direction === "up"
      ? { source: peer, target: subject }
      : { source: subject, target: peer };
}

function endpointLabel(contents: GraphContents, id: string, other: string) {
  const item = contents.items.get(id)!;
  const owner = isJoin(item)
    ? contents.items.get(shownDependents(contents, id)[0])?.label
    : undefined;
  return owner && owner !== contents.items.get(other)?.label
    ? `${item.label} (${owner})`
    : item.label;
}

export function projectConnection(
  contents: GraphContents,
  model: GraphModel,
  relationship: GraphRelationship,
  connector?: GraphRelation & { ariaLabel: string },
): ConnectionProjection | undefined {
  if (relationship.kind === "connector") {
    if (!connector) return;
    const target = contents.items.get(connector.target);
    const treatment = connectionTreatment(connector);
    return {
      direct: isDirectPrerequisite(connector, contents) ? connector : undefined,
      target,
      witness: connector.witness
        ? graphRequirementWitness(model, connector.witness)
        : undefined,
      explanation: {
        from: {
          label: endpointLabel(contents, connector.source, connector.target),
          id: connector.source,
          navigation: contents.items.get(connector.source)?.navigation,
        },
        to: {
          label: endpointLabel(contents, connector.target, connector.source),
          id: connector.target,
          navigation: target?.navigation,
        },
        accessibleLabel: connector.ariaLabel,
        label:
          treatment === "multiple"
            ? "Multiple relationships"
            : connectionStyles[treatment].label,
        routes: connector.access ?? [],
        requirements: connector.optionRequirements,
        targetLevel: target?.level,
        prerequisite:
          !connector.accessOnly && !connector.alternative && !connector.reference,
      },
    };
  }
  const { subject, direction, choice } = relationship;
  const item = contents.items.get(subject);
  if (!item) return;
  const direct = prerequisiteEndpoints(contents, subject, direction, { choice });
  const targetId = choice.kind === "access" ? choice.target : direct?.target;
  const target = targetId
    ? (contents.items.get(targetId) ??
      (graphItemId(choice.item) === targetId ? choice.item : undefined))
    : undefined;
  const neighbor = choice.kind === "dependent" ? choice.item.label : choice.label;
  const anchor = { label: item.label, navigation: item.navigation };
  const peer = { label: neighbor, navigation: choice.item.navigation };
  const [from, to] = direction === "up" ? [peer, anchor] : [anchor, peer];
  return {
    direct,
    target,
    witness: choice.kind === "access" ? undefined : choice.clause,
    explanation: {
      ...describeChoice(item, direction, choice),
      from,
      to,
      label:
        choice.kind === "access"
          ? connectionStyles[choice.route.kind].label
          : "Prerequisite",
      routes: choice.kind === "access" ? [choice.route] : [],
      requirements: choice.kind === "access" ? choice.optionRequirements : undefined,
      prerequisite: choice.kind !== "access",
    },
  };
}

function matchingOffer(choice: GraphChoice, endpoints: Endpoints): choice is Offer {
  return (
    choice.kind === "access" &&
    choice.route.kind === "offer" &&
    choice.source === endpoints.source &&
    choice.target === endpoints.target
  );
}

export function matchingRelationshipOffers(
  endpoints: Endpoints,
  choices: Iterable<GraphChoice>,
) {
  const offers = new Map<string, Offer>();
  for (const choice of choices) {
    if (
      matchingOffer(choice, endpoints) &&
      !offers.get(choice.route.id)?.optionRequirements.length
    )
      offers.set(choice.route.id, choice);
  }
  return [...offers.values()];
}

function optionRequirements(
  { explanation }: ConnectionProjection,
  offers: readonly Offer[],
) {
  return [
    explanation.requirements,
    ...offers.map((offer) => offer.optionRequirements),
  ].find((value) => value?.length);
}

export function needsOfferRequirements(
  projection: ConnectionProjection,
  offers: readonly Offer[],
) {
  return (
    !!projection.explanation.prerequisite &&
    !optionRequirements(projection, offers) &&
    (offers.length > 0 ||
      projection.explanation.routes.some(({ kind }) => kind === "offer"))
  );
}

export function explainConnection(
  projection: ConnectionProjection,
  evidence: RelationshipFacts,
): ConnectionExplanation {
  const { explanation, witness } = projection;
  const routes = new Map(explanation.routes.map((route) => [route.id, route]));
  for (const { route } of evidence.offers) routes.set(route.id, route);
  const printed =
    optionRequirements(projection, evidence.offers) ?? evidence.requirements;
  const requirements =
    witness &&
    (witness.children.length || witness.link_suffix) &&
    !printed?.some(({ path }) => path === witness.path)
      ? [witness, ...(printed ?? [])]
      : printed;
  return { ...explanation, routes: [...routes.values()], requirements };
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

  const paintedById = new Map(painted.map((edge) => [edge.id, edge]));
  const direct = relationships.flatMap((row) => {
    const endpoints = prerequisiteEndpoints(
      contents,
      selected,
      direction,
      "choice" in row ? row : undefined,
      row.connector ? paintedById.get(row.connector) : undefined,
    );
    return endpoints ? [{ row, endpoints }] : [];
  });
  const distinctAccess = access.filter((row) => {
    if (!("choice" in row) || row.choice.kind !== "access") return true;
    const offer = row.choice;
    const prerequisite = direct.find(({ endpoints }) =>
      matchingOffer(offer, endpoints),
    );
    if (!prerequisite) return true;
    (prerequisite.row.relatedOffers ??= []).push(offer);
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

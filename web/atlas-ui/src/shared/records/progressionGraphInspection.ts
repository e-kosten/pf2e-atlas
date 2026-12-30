import { comparesOptions } from "./progressionRoute";
import type { ProgressionRoute } from "./progressionRoute";
import {
  accessSection,
  grantHasOverview,
  presentation,
  groupedSections,
  withOutcomes,
  optionInstructions,
  type OutcomeSection,
  section,
  featLevel,
  featLevelLabel,
  type Section,
} from "./progressionSections";
import type {
  ProgressionAccessPageView,
  ProgressionContributionView,
  ProgressionGraphPageView,
} from "../../generated/atlas";
import { qualifiedRecord, requirementChildren } from "./progressionRequirements";
import {
  contributionGroupKey,
  contributionHeadingKey,
} from "./progressionContributionGroups";
import type {
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  connectorKey,
  directRecord,
  graphItemId,
  graphSubject,
  independentPrerequisitePath,
  isJoin,
  requirementItemId,
  shownDependents,
  witnessId,
  isComparison,
  type GraphChoice,
  type GraphContents,
  type GraphDirection,
  type GraphItem,
  type GraphRelation,
} from "./progressionGraphModel";
import {
  accessLabel,
  connectionRole,
  connectionStyles,
  connectionTreatment,
} from "./progressionGraphPresentation";
import {
  progressionLevelFacts,
  providerComparison,
  qualificationDetails,
  relationshipNotes,
  inheritedTiming,
  selectorSummary,
  sharedSelectionLevel,
  selectionDetails,
  selectionInstructions,
  accessSelector,
  routeLevel,
  distinctPrintedLevel,
  routeLevelFact,
} from "./progressionAccessPresentation";

export type InspectedChoice = {
  choice: GraphChoice;
  via?: string;
  connector?: string;
  direct?: Endpoints;
  relatedOffers?: Offer[];
  occurrences?: Offer[];
  represented?: boolean;
};
export type GraphRelationship =
  | { kind: "connector"; id: string }
  | {
      kind: "choice";
      subject: string;
      direction: GraphDirection;
      id: string;
      row: InspectedChoice;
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
  routes: readonly Offer["route"][];
  contributions?: readonly {
    route: ProgressionRoute;
    context: ProgressionContributionView;
    result?: GraphItem;
  }[];
  requirements?: Requirements;
  prerequisiteSource?: RecordNavigationView;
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
  witnesses?: Requirements;
};

type KnownRelationship = {
  id: string;
  item: GraphItem;
  node: string;
  connector?: string;
  alternative: boolean;
  inputs: KnownRelationship[];
};

export type InspectorRow = InspectedChoice | KnownRelationship;

function choiceHasDetails(choice: GraphChoice, targetLevel?: number) {
  if (choice.kind !== "access")
    return Boolean(
      (choice.kind === "dependent" && choice.item.qualifications?.length) ||
      qualifiedRecord(choice.clause) ||
      requirementChildren(choice.clause).length,
    );
  const { route } = choice;
  return Boolean(
    route.kind !== "reference" ||
    route.notes?.length ||
    (route.level != null && targetLevel != null && route.level !== targetLevel) ||
    choice.optionRequirements?.length,
  );
}

// Decide what to display after looking up the exact relationship. Plain
// membership and unqualified prerequisites need no extra route heading.
export function quickConnection(row: InspectedChoice) {
  const { choice, relatedOffers, occurrences } = row;
  if (
    relatedOffers?.length ||
    (occurrences?.length ?? 0) > 1 ||
    (choice.variants?.length ?? 0) > 1 ||
    choice.distinction
  )
    return true;
  if (choice.kind !== "access")
    return Boolean(
      choice.group ||
      choice.qualified ||
      choice.alternative ||
      !directRecord(choice.clause) ||
      (choice.kind === "dependent" && choice.item.qualifications?.length),
    );

  const { route, action } = choice;
  if (
    choice.contribution ||
    choice.supplier ||
    choice.comparison ||
    choice.alternate ||
    choice.item.qualifications?.length ||
    choice.item.rank != null ||
    route.notes?.length ||
    route.path?.via ||
    action?.qualifications?.length ||
    action?.step?.member_routes?.length ||
    (choice.memberLevel != null && choice.memberLevel !== choice.item.level)
  )
    return true;
  // A member's printed prerequisites are already in its book. An
  // independent slot still uses the decision role for each ordinary answer.
  if (
    route.kind === "build_link" &&
    (!choice.item.target || choice.item.target.kind === "record") &&
    (route.role === "membership" || route.path?.evidence?.kind === "member")
  )
    return false;
  return route.kind !== "reference" || !!choice.optionRequirements?.length;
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
      choice.kind === "dependent"
        ? [
            choice.qualified ? choice.requirementLabel : undefined,
            ...(choice.item.qualifications ?? []),
          ]
            .filter(Boolean)
            .join(" · ") || undefined
        : undefined,
  };
}

export function inspectorRowPresentation(
  row: InspectorRow,
  subject: GraphItem,
  direction: GraphDirection,
  group?: InspectorSection,
) {
  const groupKind = group?.kind;
  const choice = "choice" in row ? row.choice : undefined;
  const item = "choice" in row ? row.choice.item : row.item;
  const context = choice && describeChoice(subject, direction, choice);
  const targetLevel =
    context?.targetLevel ?? (direction === "up" ? subject.level : item.level);
  const accessRoute = choice?.kind === "access" ? choice.route : undefined;
  const relatedOffers = "choice" in row ? row.relatedOffers : undefined;
  const occurrences = "choice" in row ? row.occurrences : undefined;
  const routes = accessRoute
    ? (occurrences?.map(({ route }) => route) ?? [accessRoute])
    : (relatedOffers ?? []).map((offer) => offer.route);
  const reverseMember =
    direction === "up" &&
    choice?.kind === "access" &&
    choice.action?.step?.member_routes?.length;
  const comparison =
    accessRoute &&
    ((direction === "up" &&
      (groupKind === "providers" || groupKind === "native_ancestry")) ||
      ("mechanism" in accessRoute &&
        accessRoute.award?.receipt.spell &&
        !accessRoute.award.receipt.contributor))
      ? providerComparison(
          routes,
          subject.level,
          groupKind === "native_ancestry" ? item.label : undefined,
        )
      : undefined;
  if (
    comparison &&
    accessRoute?.kind === "offer" &&
    accessRoute.mechanism.kind === "declared_grant"
  ) {
    const condition = qualificationDetails(accessRoute, "incoming");
    if (condition) comparison.notes.push(...condition.notes);
  }
  const summaries = routes.map((route) => {
    if (choice?.kind === "access" && choice.contribution) {
      // The decision already states when this route becomes available.
      return item.level != null && item.level !== routeLevel(route)
        ? [`Printed level ${item.level}`]
        : [];
    }
    if (route.kind === "reference") return [];
    if (route.kind === "build_link")
      return route.notes?.filter((note) => !group?.notes?.includes(note)) ?? [];
    if ("mechanism" in route && route.mechanism.kind === "build_choice")
      return route.notes ?? [];
    if (route.kind === "companion_access" || route.kind === "companion_choice")
      return [accessLabel(route), ...relationshipNotes(route)];
    const outcome = "outcome" in route ? route.outcome : undefined;
    if (outcome) {
      const grant = group?.grants?.find(({ id }) => id === outcome.grant_id);
      // A focused reverse path is absent from the outgoing destinations for
      // an open choice. Its rank is already shown in the grant's table.
      // The connection inspector still renders the complete route evidence.
      const openTable =
        grant?.browse_skills &&
        grant.table &&
        outcome.effect.kind === "proficiency" &&
        outcome.selection === "open";
      const renderedInOverview =
        grant &&
        grantHasOverview(grant) &&
        (openTable ||
          grant.destinations.includes(route.id) ||
          grant.table?.rows.some(({ cells }) =>
            cells.some(({ route_id }) => route_id === route.id),
          ));
      // The schedule already describes the effective level. The edge inspector
      // still owns the underlying threshold and individual timing facts.
      // A reverse route arrives without a provider block ID. The schedule
      // names its folded routes explicitly on the outgoing page.
      if (
        (grant?.inheritance && renderedInOverview) ||
        group?.grants?.some((g) => g.inheritance?.folded_routes.includes(route.id))
      )
        return [];
      // A reverse witness has no block reference. When following it back to
      // its provider, omit only notes already visible for this exact choice.
      const focusedKey =
        direction === "down" &&
        !outcome.grant_id &&
        outcome.effect.kind === "proficiency"
          ? outcome.rank_context?.grant_key
          : undefined;
      const shared = focusedKey
        ? group?.grants?.find((g) => g.grant.key === focusedKey && grantHasOverview(g))
        : undefined;
      const notes = renderedInOverview
        ? []
        : relationshipNotes(route, group?.optionInstructions).filter(
            (note) => !shared?.notes.includes(note) && !group?.notes?.includes(note),
          );
      const inherited = inheritedTiming(route);
      if (inherited) return [inherited, ...(notes ?? [])];
      return [
        ...(outcome.timing.trigger === "acquisition" &&
        routeLevel(route) == null &&
        notes?.length
          ? ["When acquired"]
          : []),
        ...("level" in route && route.level != null && route.level !== item.level
          ? ["Level " + route.level]
          : []),
        ...(notes ?? []),
      ];
    }
    const selector = accessSelector(route);
    if (selector && direction === "up") {
      return [...selectorSummary(selector), ...(route.notes ?? [])];
    }
    const decision = selectionDetails(
      route,
      groupKind === "selectable" ? group?.notes : undefined,
    );
    if (decision) {
      return [
        ...(item.level == null || item.level === group?.selectionLevel
          ? []
          : ["Level " + item.level]),
        ...decision.notes,
      ];
    }
    if (group?.declaredGrants && route.kind === "declared_grant") {
      const level = routeLevel(route);
      return [
        ...(level != null ? ["At level " + level] : []),
        ...progressionLevelFacts(route),
        ...relationshipNotes(route),
      ];
    }
    const labelInHeading =
      groupKind === "heritage_choice" ||
      groupKind === "parent" ||
      (direction === "down" &&
        groupKind !== undefined &&
        featLevel(route) !== undefined);
    const repeatedOfferLevel =
      !accessRoute && route.kind === "offer" && routeLevel(route) === targetLevel;
    const printed = distinctPrintedLevel(route);
    const repeatedPrintedLevel =
      (!accessRoute && direction === "down" && printed === item.level) ||
      (reverseMember && printed === subject.level);
    return [
      ...(labelInHeading || repeatedOfferLevel ? [] : [accessLabel(route)]),
      ...progressionLevelFacts(route, {
        printed: repeatedPrintedLevel ? null : printed,
      }),
      ...(route.kind === "declared_grant" || groupKind === "direct_options"
        ? relationshipNotes(route)
        : []),
    ];
  });
  const facts = (summaries[0] ?? []).filter((fact) =>
    summaries.every((summary) => summary.includes(fact)),
  );
  if (
    occurrences &&
    (groupKind === "direct_options" || (reverseMember && !comparison))
  ) {
    for (const route of routes) {
      if (route.kind !== "offer") continue;
      const detail = [routeLevelFact(route), ...relationshipNotes(route)]
        .filter((term): term is string => !!term && !facts.includes(term))
        .join(" · ");
      if (detail && !facts.includes(detail)) facts.push(detail);
    }
  }
  if (occurrences?.length && accessRoute && presentation(accessRoute)) {
    facts.push(occurrences.length + " paths");
  }
  return {
    comparison,
    target:
      choice?.kind === "prerequisite"
        ? undefined
        : (item.linkTarget ?? graphSubject(item)),
    optionCount:
      direction === "down" &&
      (!accessRoute ||
        (choice?.kind === "access" && !!choice.action) ||
        routes.some(comparesOptions))
        ? item.optionCount
        : undefined,
    id: inspectorRowKey(row),
    identity: choice?.kind === "prerequisite" ? choice.clause.identity : item.identity,
    label: choice?.label ?? item.label,
    navigation:
      choice?.kind === "prerequisite"
        ? choice.clause.navigation
        : choice?.kind === "access"
          ? (choice.read ?? item.navigation)
          : item.navigation,
    // Incoming prerequisite choices carry the dependent record’s level.
    level:
      choice?.kind === "prerequisite" ||
      (choice?.kind === "access" && choice.contribution) ||
      (accessRoute &&
        "mechanism" in accessRoute &&
        accessRoute.mechanism.kind !== "build_choice")
        ? undefined
        : item.level,
    facts,
    description:
      context?.qualifier ??
      (!("choice" in row) && row.alternative ? "Alternative" : undefined),
    hasDetails: Boolean(
      (choice && choiceHasDetails(choice, targetLevel)) ||
      relatedOffers?.some((offer) => choiceHasDetails(offer, targetLevel)),
    ),
  };
}

// A partially drawn conjunction can look like a direct prerequisite. Only
// associate offers with a unique, independent record clause in the full read.
export function resolveChoices(
  subject: string,
  direction: GraphDirection,
  inspected: readonly InspectedChoice[],
): InspectedChoice[] {
  const byPeer = new Map<string, InspectedChoice | null>();
  const rows = inspected.map(({ choice, connector, via }): InspectedChoice => {
    const row: InspectedChoice = { choice, connector, via };
    if (choice.kind === "access" || choice.group) return row;
    const source = directRecord(choice.clause);
    if (!source) return row;
    const target = graphItemId(choice.item)!;
    if ((direction === "up" ? target : source) !== subject) return row;
    const peer = direction === "up" ? source : target;
    if (byPeer.has(peer)) {
      const prior = byPeer.get(peer);
      if (prior) prior.direct = undefined;
      byPeer.set(peer, null);
    } else {
      row.direct = { source, target };
      byPeer.set(peer, row);
    }
    return row;
  });
  for (const row of rows) {
    const { choice } = row;
    if (choice.kind !== "access" || choice.route.kind !== "offer") continue;
    const match = byPeer.get(direction === "up" ? choice.source : choice.target);
    if (match?.direct && matchingOffer(choice, match.direct)) {
      (match.relatedOffers ??= []).push(choice);
      row.represented = true;
    }
  }
  return rows;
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
  relationship: GraphRelationship,
  connector?: GraphRelation & { ariaLabel: string },
): ConnectionProjection | undefined {
  if (relationship.kind === "connector") {
    if (!connector) return;
    const target = contents.items.get(connector.target);
    const treatment = connectionTreatment(connector);
    return {
      direct: connector.direct ? connector : undefined,
      target,
      witnesses: connector.witnesses?.map(({ clause }) => clause),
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
        contributions: connector.contributions?.map(
          ({ route, contribution, target }) => ({
            route,
            context: contribution,
            result: contents.items.get(target),
          }),
        ),
        requirements: connector.optionRequirements,
        targetLevel: target?.level,
        prerequisite:
          !connector.accessOnly && !connector.alternative && !connector.reference,
      },
    };
  }
  const {
    subject,
    direction,
    row: { choice, direct, relatedOffers, occurrences },
  } = relationship;
  const item = contents.items.get(subject);
  if (!item) return;
  const targetId = choice.kind === "access" ? choice.target : direct?.target;
  const target = targetId
    ? (contents.items.get(targetId) ??
      (graphItemId(choice.item) === targetId ? choice.item : undefined))
    : undefined;
  const neighbor = choice.kind === "dependent" ? choice.item.label : choice.label;
  const anchor = { label: item.label, navigation: item.navigation };
  const peer = {
    label: neighbor,
    navigation:
      choice.kind === "prerequisite"
        ? choice.clause.navigation
        : choice.item.navigation,
  };
  const [from, to] = direction === "up" ? [peer, anchor] : [anchor, peer];
  return {
    direct,
    target,
    witnesses: choice.kind === "access" ? undefined : [choice.clause],
    explanation: {
      ...describeChoice(item, direction, choice),
      contributions:
        choice.kind === "access" && choice.contribution
          ? (occurrences ?? [choice]).map(({ route, contribution }) => ({
              route,
              context: contribution!,
              result: target,
            }))
          : undefined,
      from:
        choice.kind === "access" && choice.contribution
          ? {
              label: choice.contribution.provider.label,
              navigation: choice.contribution.provider.navigation ?? undefined,
            }
          : from,
      to,
      label:
        choice.kind === "access"
          ? connectionStyles[connectionRole(choice.route)].label
          : "Prerequisite",
      routes:
        choice.kind === "access"
          ? (occurrences ?? [choice]).map(({ route }) => route)
          : (relatedOffers ?? []).map(({ route }) => route),
      requirements:
        choice.kind === "access"
          ? choice.optionRequirements
          : relatedOffers?.find((offer) => offer.optionRequirements !== undefined)
              ?.optionRequirements,
      prerequisite: choice.kind !== "access",
    },
  };
}

// Provider rows can stand for two consecutive links. Keep their order
// and both sets of rule links without printing the second leg twice.
export function projectQuickConnection(
  contents: GraphContents,
  subject: string,
  direction: GraphDirection,
  row: InspectedChoice,
) {
  const projection = projectConnection(contents, {
    kind: "choice",
    subject,
    direction,
    id: inspectorRowKey(row),
    row,
  });
  if (!projection || row.choice.kind !== "access") return projection;
  const offers = row.occurrences ?? [row.choice];
  if (!offers.some((o) => o.variants?.length)) return projection;
  const routes = offers.flatMap((offer) =>
    (offer.variants ?? [offer]).flatMap((leg) =>
      leg.kind === "access" ? [leg.route] : [],
    ),
  );
  return { ...projection, explanation: { ...projection.explanation, routes } };
}

function matchingOffer(choice: GraphChoice, endpoints: Endpoints): choice is Offer {
  return (
    choice.kind === "access" &&
    !choice.contribution &&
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
      offers.get(choice.route.id)?.optionRequirements === undefined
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
  ].find((value) => value !== undefined);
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
  const { explanation, witnesses } = projection;
  const routes = new Map<string, Offer["route"]>();
  for (const route of [...explanation.routes, ...evidence.offers.map((o) => o.route)])
    routes.set(route.path?.evidence ? route.path.id : route.id, route);
  const printed =
    optionRequirements(projection, evidence.offers) ?? evidence.requirements;
  const additional = witnesses?.filter(
    (witness) =>
      (witnesses.length > 1 ||
        requirementChildren(witness).length ||
        qualifiedRecord(witness)) &&
      !printed?.some(({ path }) => path === witness.path),
  );
  const requirements = additional?.length
    ? [...additional, ...(printed ?? [])]
    : printed;
  // The field identifies the authored witness. The supported reading
  // destination is its verified owner, never a fabricated field anchor.
  const destination = explanation.to.navigation;
  const location = witnesses?.length === 1 ? witnesses[0].source_location : undefined;
  const prerequisiteSource =
    explanation.prerequisite &&
    destination &&
    location &&
    location.record === destination.record_key &&
    JSON.stringify(location.embedded_path) === JSON.stringify(destination.embedded_path)
      ? destination
      : undefined;
  return {
    ...explanation,
    routes: [...routes.values()],
    requirements,
    prerequisiteSource,
  };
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
  // References have one row per directed pair. Its focus must survive both
  // drawing the connector and resolving the detail behind a painted reference.
  if (row.choice.kind === "access" && row.choice.route.kind === "reference")
    return connectorKey(row.choice.source, row.choice.target, true);
  return row.choice.id;
}

// Reconstruct the reverse record list's display order from typed fields only.
// Leave requirement pages, ancestry witnesses and canvas operations untouched.
export function orderProviderRows(rows: readonly InspectorRow[]) {
  const standard: { row: InspectorRow; level: number; provider: string; id: string }[] =
    [];
  const other: InspectorRow[] = [];
  for (const row of rows) {
    if (
      !("choice" in row) ||
      row.choice.kind !== "access" ||
      !("mechanism" in row.choice.route) ||
      row.choice.route.mechanism.kind === "ancestry_feat" ||
      row.choice.route.mechanism.kind === "declared_grant"
    ) {
      other.push(row);
      continue;
    }
    const { route, item } = row.choice;
    const mechanism = route.mechanism;
    const level =
      mechanism.kind === "multiclass_feat"
        ? Infinity
        : mechanism.kind === "selectable" &&
            mechanism.selection.kind === "adopted_ancestry_feat"
          ? item.level
          : (routeLevel(route) ?? route.award?.timing.earliest_level);
    if (level == null && route.kind === "offer") return rows;
    standard.push({
      row,
      level: level ?? Infinity,
      provider: route.provider,
      id: route.id,
    });
  }
  const compare = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  standard.sort(
    (a, b) =>
      a.level - b.level || compare(a.provider, b.provider) || compare(a.id, b.id),
  );
  return [...standard.map((v) => v.row), ...other];
}

export function inspectorGroups(
  selected: string,
  direction: GraphDirection,
  contents: GraphContents,
  painted: readonly GraphRelation[],
  inspected: readonly InspectedChoice[],
  {
    options,
    optionInstructions: instructions,
    outcomePages = [],
  }: {
    options?: ProgressionAccessPageView;
    optionInstructions?: string[];
    outcomePages?: readonly ProgressionGraphPageView[];
  } = {},
) {
  const relationships: InspectorRow[] = [];
  const access: InspectedChoice[] = [];
  const references: InspectorRow[] = [];
  const relationIds = new Set<string>();
  const referenceIds = new Set<string>();
  const folded = new Set(
    outcomePages.flatMap(
      (page) =>
        page.grants?.flatMap((grant) => grant.inheritance?.folded_routes ?? []) ?? [],
    ),
  );
  for (const row of inspected) {
    // Keep controls for an existing connection, including a reverse path
    // followed from an earlier rank. Do not list unshown intermediate steps.
    if (
      direction === "down" &&
      !row.connector &&
      row.choice.kind === "access" &&
      folded.has(row.choice.route.id)
    )
      continue;
    if (row.choice.kind !== "access") {
      relationships.push({ ...row });
      if (row.connector) relationIds.add(row.connector);
    } else if (row.choice.route.kind === "reference") {
      references.push(row);
      if (row.connector) referenceIds.add(row.connector);
    } else if (direction === "down" || !row.represented) access.push(row);
  }

  const selectedItem = contents.items.get(selected);
  const independentWitness = witnessId(selected, independentPrerequisitePath);
  const conjunction =
    direction === "up"
      ? [...contents.relations.values()].find(
          ({ witnesses, source }) =>
            witnesses?.some(({ id }) => id === independentWitness) &&
            contents.items.get(source)?.kind === "all_of",
        )
      : undefined;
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
      (conjunction && edge.witnesses?.some(({ id }) => id === independentWitness)) ||
      ((direction === "up" ? edge.target : edge.source) !== selected &&
        edge.target !== conjunction?.source)
    )
      continue;
    if ((edge.reference ? referenceIds : relationIds).has(edge.id)) continue;
    for (const witness of edge.witnesses ?? [undefined]) {
      const row = knownRow(edge, direction, witness?.id);
      if (!row || represented.has(row.id)) continue;
      represented.add(row.id);
      (edge.reference ? references : relationships).push(row);
    }
  }

  function knownRow(
    edge: GraphRelation,
    direction: GraphDirection,
    witness = edge.witnesses?.[0].id,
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
      id: witness ?? edge.id,
      item,
      node,
      connector: paintedIds.has(edge.id) ? edge.id : undefined,
      alternative: edge.alternative,
      inputs,
    };
  }

  const incoming = direction === "up";
  const groups: InspectorSection[] = [
    {
      ...section(
        incoming ? "prerequisites" : "required_by",
        !incoming
          ? undefined
          : selectedItem?.kind === "any_of"
            ? "Any one"
            : selectedItem?.kind === "all_of"
              ? "All of"
              : undefined,
      ),
      rows: relationships,
    },
    ...groupedSections(access, ({ choice }) => {
      if (choice.kind !== "access") throw new Error("Expected an access route");
      if (
        !incoming &&
        choice.contribution &&
        selected !== choice.source &&
        !selectedItem?.decision
      )
        return section("contributes_to");
      if (!incoming && choice.scheduleGroup)
        return {
          ...section("choices", choice.scheduleGroup),
          key: "schedule-" + choice.scheduleGroup,
        };
      if (!incoming && choice.memberLevel !== undefined)
        return section("direct_options");
      return accessSection(choice.route, incoming, choice.fromLink);
    }),
    { ...section(incoming ? "referenced_record" : "referenced_by"), rows: references },
  ];
  const providers = groups.find((group) => group.kind === "providers");
  if (
    incoming &&
    providers &&
    selectedItem &&
    graphSubject(selectedItem)?.kind === "record"
  )
    providers.rows = [...orderProviderRows(providers.rows)];
  const visible = groups.filter(({ rows }) => rows.length);
  let direct = visible.find((group) => group.kind === "direct_options");
  // An empty page still owns the filter and the reason nothing matched.
  // Pending reads have no page yet.
  if (!direct && options?.entries.length === 0 && options.next_offset == null) {
    direct = { ...section("direct_options"), rows: [] };
    visible.push(direct);
  }
  if (direct && instructions?.length) direct.notes = instructions;
  const selectable = groups.find((group) => group.kind === "selectable");
  if (selectable) {
    selectable.notes = selectionInstructions(
      selectable.rows.flatMap((row) =>
        "choice" in row && row.choice.kind === "access" ? [row.choice.route] : [],
      ),
    );
  }
  return withOutcomes(
    visible,
    outcomePages,
    optionInstructions(
      direction === "down"
        ? access.flatMap(({ choice }) =>
            choice.kind === "access" &&
            choice.action &&
            (choice.action.role === "decision" || choice.action.role === "pool")
              ? [choice.action]
              : [],
          )
        : [],
      direct?.notes,
    ),
  );
}

export type InspectorSection = Section &
  OutcomeSection & {
    rows: InspectorRow[];
    declaredGrants?: boolean;
    contribution?: ProgressionContributionView;
    selectionLevel?: number;
  };

export function completedInspectorSection(group: InspectorSection): InspectorSection {
  if (group.kind === "selectable") {
    const level = sharedSelectionLevel(
      group.rows.map((row) =>
        "choice" in row &&
        row.choice.kind === "access" &&
        (row.occurrences?.length ?? 1) === 1 &&
        "mechanism" in row.choice.route &&
        row.choice.item.level === row.choice.route.printed_level
          ? row.choice.route
          : undefined,
      ),
    );
    return level != null ? { ...group, selectionLevel: level } : group;
  }
  if (group.kind !== "granted_by" || !group.rows.length) return group;
  const declared = group.rows.every(
    (row) =>
      "choice" in row &&
      row.choice.kind === "access" &&
      row.choice.route.kind === "declared_grant" &&
      (!row.occurrences ||
        row.occurrences.every(({ route }) => route.kind === "declared_grant")),
  );
  return declared
    ? { ...group, title: "Declared grants", declaredGrants: true }
    : group;
}

export function contributionSections(group: InspectorSection) {
  type Input = InspectorSection & {
    contribution: ProgressionContributionView;
    route: ProgressionRoute;
    headingKey: string;
  };
  const inputs = new Map<string, Input>();
  for (const row of group.rows) {
    if (!("choice" in row) || row.choice.kind !== "access") continue;
    const { contribution: context, route } = row.choice;
    if (!context) continue;
    const inputScope = context.input.visit_scope;
    const key =
      inputScope || context.binding
        ? JSON.stringify([contributionGroupKey(context), inputScope, context.binding])
        : contributionGroupKey(context);
    const child: Input = inputs.get(key) ?? {
      ...group,
      route,
      headingKey: contributionHeadingKey(context, route),
      key,
      contribution: context,
      title:
        group.kind === "contributes_to" ? context.provider.label : context.input.label,
      grants: undefined,
      notes: undefined,
      rows: [],
    };
    child.rows.push(row);
    inputs.set(key, child);
  }
  return [...inputs.values()];
}

// A parent can have a wider draw scope and the same remove scope, or vice versa.
// Keep the action next to the input whenever it would affect precisely those rows.
export function duplicateContributionCommands(
  rows: readonly InspectorRow[],
  inputs: readonly InspectorSection[],
) {
  function covered(drawn: boolean) {
    if (!inputs.length) return false;
    const affected = rows.filter((row) => "choice" in row && !!row.connector === drawn);
    return (
      affected.length > 0 &&
      inputs.some((input) => affected.every((row) => input.rows.includes(row)))
    );
  }
  return { draw: covered(false), remove: covered(true) };
}

export function levelSections(
  group: InspectorSection,
  retainSingle = false,
): InspectorSection[] {
  const members = group.rows.every(
    (row) =>
      "choice" in row &&
      row.choice.kind === "access" &&
      row.choice.memberLevel !== undefined,
  );
  if (
    !members &&
    !["class_feats", "ancestry_feats", "heritage_feats", "archetype_feats"].includes(
      group.kind,
    )
  )
    return [];
  const levels = new Map<number | null, InspectorRow[]>();
  let needsOfferedLevel = false;
  for (const row of group.rows) {
    if (!("choice" in row) || row.choice.kind !== "access") return [];
    const level = members ? row.choice.memberLevel : featLevel(row.choice.route);
    if (level === undefined) return [];
    if (level != null && distinctPrintedLevel(row.choice.route) != null)
      needsOfferedLevel = true;
    const rows = levels.get(level) ?? [];
    rows.push(row);
    levels.set(level, rows);
  }
  if (!retainSingle && members && levels.size < 2 && !needsOfferedLevel) return [];
  return [...levels]
    .sort(([a], [b]) => (a ?? Infinity) - (b ?? Infinity))
    .map(([level, rows]) => ({
      ...group,
      key: JSON.stringify([group.key, level]),
      title: featLevelLabel(level),
      rows,
    }));
}

export function sectionOptions(
  rows: readonly InspectorRow[],
  direction: GraphDirection,
) {
  const options = new Map<string, InspectedChoice>();
  const answers = new Set<string>();
  const drawn = new Set<string>();
  const display: InspectorRow[] = [];
  const choices = new Map<string, GraphChoice>();
  for (const row of rows) {
    if (!("choice" in row)) {
      display.push(row);
      continue;
    }
    const { choice } = row;
    const key = choice.kind === "access" ? optionKey(choice, direction) : choice.id;
    const prior = options.get(key);
    if (!prior) {
      const option = { ...row };
      display.push(option);
      options.set(key, option);
    } else if (choice.kind === "access" && prior.choice.kind === "access") {
      (prior.occurrences ??= [prior.choice]).push(choice);
      if (direction === "down" && choice.memberLevel !== undefined)
        prior.connector ??= row.connector;
      else if (!row.connector) prior.connector = undefined;
    }
    if (!isComparison(choice)) choices.set(choice.id, choice);
  }
  // Non-choice relationships still report complete coverage of a provider,
  // including each declared occurrence. Qualified answers count once.
  for (const [key, { choice, connector }] of options) {
    if (isComparison(choice)) continue;
    const answer =
      choice.kind === "access" && direction === "down"
        ? (choice.route.path?.answer ?? key)
        : key;
    answers.add(answer);
    if (connector) drawn.add(answer);
  }
  return {
    total: answers.size,
    rowCount: display.length,
    shown: drawn.size,
    choices: [...choices.values()],
    display,
  };
}

function optionKey(choice: Offer, direction: GraphDirection) {
  const { route } = choice;
  if (
    direction === "up" &&
    !choice.supplier &&
    choice.action?.step &&
    (choice.action.role === "pool" || choice.action.role === "decision")
  )
    return JSON.stringify(["member", choice.source]);
  if (direction === "down" && choice.memberLevel !== undefined)
    return JSON.stringify([
      "member",
      choice.target,
      route.path?.answer,
      choice.alternate ? choice.id : undefined,
    ]);
  const mechanism = "mechanism" in route ? route.mechanism : undefined;
  return JSON.stringify([
    direction === "up" ? choice.source : choice.target,
    choice.alternate || choice.supplier ? choice.id : undefined,
    route.kind,
    accessSection(route, direction === "up", choice.fromLink).key,
    mechanism?.kind,
    mechanism?.kind === "ancestry_feat" ? mechanism.trait_key : undefined,
    featLevel(route) ?? routeLevel(route),
    choice.contribution && [
      choice.contribution,
      route.kind === "effect"
        ? [
            route.outcome.condition,
            route.outcome.timing,
            route.evidence,
            route.evidence_location,
          ]
        : undefined,
      "mechanism" in route ? [route.award, route.evidence] : undefined,
    ],
  ]);
}

export function inspectedOption(
  rows: InspectedChoice[],
  direction: GraphDirection,
  id: string,
) {
  return sectionOptions(rows, direction).display.find(
    (row): row is InspectedChoice => "choice" in row && inspectorRowKey(row) === id,
  );
}

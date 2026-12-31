import type { DirectionDemand } from "./progressionDirections";
import type { ProgressionTarget } from "../../app/progressionLocation";
import {
  type QueryClient,
  type QueryKey,
  type FetchQueryOptions,
} from "@tanstack/react-query";
import type {
  ProgressionGraphPageView,
  ProgressionPathContextView,
  ProgressionChoiceSourcesView,
  ProgressionLinkView,
  ProgressionAccessPageView,
  ProgressionRequirementView,
} from "../../generated/atlas";
import { retainCommonNotes, mergeConsequences } from "./progressionGraphPaths";
import { isCollection, sameTarget } from "./progressionContextQueries";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  branchChoices,
  graphItemId,
  intermediate,
  type Arrival,
  graphNodeItem,
  isSpellAdvancement,
  graphSubject,
  linkedTarget,
  linkItem,
  subjectId,
  type GraphBranchPage,
  type GraphChoice,
  type GraphDirection,
  type GraphItem,
} from "./progressionGraphModel";
import {
  progressionQuery,
  choiceOverviewQuery,
  choiceSourcePageQuery,
  decisionPageQuery,
  type ChoiceOverview,
  type ProgressionRecordRoot,
  requirementConnectionsQuery,
  requirementOverviewQuery,
  type ProgressionGraphRootRead,
  type RequirementOverview,
} from "./recordExploreQueries";

type BranchResponse = { result: GraphBranchPage };

type CachedBranch =
  | BranchResponse
  | RequirementOverview
  | ChoiceOverview
  | ProgressionAccessPageView
  | ProgressionPathContextView
  | ProgressionChoiceSourcesView;

export type BranchRead = {
  queryKey: QueryKey;
  fetch: (client: QueryClient, refresh: boolean) => Promise<CachedBranch>;
};

export type ProgressionGraphRoot =
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      recordRoot?: ProgressionGraphRootRead;
      incoming?: Extract<GraphBranchPage, { kind: "graph" }>["page"];
      incomingSettled: boolean;
    }
  | {
      kind: "choice";
      generation: string;
      overview: ChoiceOverview;
      subject?: ProgressionTarget;
    }
  | {
      kind: "requirement";
      generation: string;
      overview: RequirementOverview;
      subject?: ProgressionTarget;
    };

function readBranch<T extends CachedBranch, Key extends QueryKey>(
  options: FetchQueryOptions<T, Error, T, Key>,
): BranchRead {
  return {
    queryKey: options.queryKey,
    fetch: (client, refresh) =>
      client.fetchQuery(refresh ? { ...options, staleTime: 0 } : options),
  };
}

const recordBranchFamilies = ["requirements", "graph"] as const;

const subjectBranchFamilies = ["graph"] as const;

type BranchFamily = (typeof recordBranchFamilies)[number];

function branchFamilies(item: GraphItem) {
  return item.kind === "record" ? recordBranchFamilies : subjectBranchFamilies;
}

function continuation(result: GraphBranchPage, offset: number) {
  const next = result.kind === "prerequisites" ? undefined : result.page.next_offset;
  if (next != null && next <= offset)
    throw new Error("Invalid dependent page continuation.");
  return next;
}

function rootSubjectScope(root: ProgressionGraphRoot, key: string) {
  return root.kind === "record" && root.detail.selected.record_key === key
    ? root.detail.visitScope
    : undefined;
}

function knownPrerequisites(root: ProgressionGraphRoot, owner: string) {
  if (root.kind !== "record" || !root.recordRoot) return;
  const { recordRoot } = root;
  if (owner === recordRoot.record.navigation.record_key)
    return recordRoot.result.prerequisites;
  // Child summaries do not carry an independent binding.
  if (!root.detail.visitScope)
    return recordRoot.prerequisite_branches?.find((child) => child.record_key === owner)
      ?.prerequisites;
}

function branchPageSource(
  root: ProgressionGraphRoot,
  direction: GraphDirection,
  offset: number,
  family: BranchFamily,
  subject: ProgressionTarget,
  initialProvider?: string,
) {
  const pathDirection = direction === "up" ? "incoming" : "outgoing";
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  if (subject.kind === "choice" || subject.kind === "pool") {
    if (root.kind === "choice" && subjectId(rootTarget(root)) === subjectId(subject)) {
      return { kind: "decision", overview: root.overview } as const;
    }
    return {
      kind: "query",
      read: readBranch(
        choiceOverviewQuery(subject.key, generation, subject.visit_scope, subject.kind),
      ),
    } as const;
  }
  if (subject.kind === "requirement") {
    if (
      root.kind === "requirement" &&
      offset === 0 &&
      root.overview.node.subject.kind === "requirement" &&
      root.overview.node.subject.key === subject.key &&
      root.overview.node.visit_scope === subject.visit_scope
    ) {
      return { kind: "decision", overview: root.overview } as const;
    }
    if (offset === 0)
      return {
        kind: "query",
        read: readBranch(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }),
        ),
      } as const;
    return {
      kind: "query",
      read: readBranch(
        requirementConnectionsQuery(
          subject.key,
          generation,
          pathDirection,
          offset,
          subject.visit_scope,
        ),
      ),
    } as const;
  }
  const recordKey = subject.record_key;
  if (family === "requirements" && direction === "up" && offset === 0) {
    const prerequisites =
      subject.visit_scope === rootSubjectScope(root, recordKey)
        ? knownPrerequisites(root, recordKey)
        : undefined;
    if (prerequisites) {
      const page: GraphBranchPage = { kind: "prerequisites", prerequisites };
      return { kind: "overview", page } as const;
    }
  }
  const read = progressionQuery(
    recordKey,
    generation,
    family === "graph"
      ? { kind: "graph", direction: pathDirection, offset }
      : direction === "up"
        ? { kind: "prerequisites" }
        : { kind: "required_by", offset },
    false,
    subject.visit_scope,
    direction === "down" && family === "graph" && subject.visit_scope
      ? initialProvider
      : undefined,
  );
  return { kind: "query", read: readBranch(read) } as const;
}

function providerLink(
  active: ProgressionChoiceSourcesView["entries"][number],
): ProgressionLinkView {
  return {
    ...active.choice,
    step: undefined,
    offer_maximum: undefined,
    role: "provider",
    subject: active.provider.subject,
    visit_scope: active.provider.visit_scope,
    title: active.provider.label,
    option_count: active.provider.option_count,
    qualifications: [...(active.choice.qualifications ?? [])],
  };
}

function decisionBranch(
  overview: ChoiceOverview,
  direction: GraphDirection,
): GraphBranchPage {
  const { node, options } = overview;
  const decisions =
    direction === "down"
      ? {
          direct_options: options ?? undefined,
          facts: node.facts,
          qualifications: node.qualifications,
        }
      : {
          choices: [],
        };
  return {
    kind: "graph",
    subject: node.subject,
    direction: direction === "down" ? "outgoing" : "incoming",
    offset: 0,
    page: { links: [], dependents: [], decisions },
  };
}

// A reverse source is the same occurrence as its forward action. Draw
// both real legs when the permission runs through an earlier decision.
export function providerChoice(
  item: GraphItem,
  row: ProgressionChoiceSourcesView["entries"][number],
  owner: ProgressionTarget,
): GraphChoice {
  const action = providerLink(row);
  const provider = graphNodeItem(row.provider);
  const source = graphItemId(provider)!;
  const step = row.choice.step;
  const same =
    row.choice.role !== "comparison" &&
    (step && item.step
      ? step.pool === item.step.pool
      : row.choice.visit_scope === owner.visit_scope);
  const comparison = same
    ? undefined
    : { ...linkItem(row.choice), sourceLabel: provider.label };
  const destination = comparison ?? item;

  function leg(
    from: GraphItem,
    to: GraphItem,
    offer: ProgressionLinkView,
    predecessor?: ProgressionLinkView,
  ): Extract<GraphChoice, { kind: "access" }> {
    const source = graphItemId(from)!;
    const target = graphItemId(to)!;
    const step = offer.step;
    const prior = predecessor?.step?.offer;
    const drawn =
      step &&
      to.origins?.find(
        ({ path, scheduleGroup }) =>
          path.anchor === source &&
          ((path.evidence?.kind === "offer" &&
            path.evidence.step.offer === step.offer &&
            path.evidence.predecessor === prior &&
            path.witness === offer.witness) ||
            // A class schedule names the pick with its opaque choice key.
            // Its reverse provider carries the evaluated offer as witness.
            // Match only the same pick and exact provider on that card.
            (!!scheduleGroup &&
              !!step.scheduled &&
              !prior &&
              !row.via &&
              !comparison &&
              !path.evidence &&
              offer.subject.kind === "choice" &&
              path.witness === offer.subject.key &&
              offer.witness === step.offer &&
              path.owner.kind === "record" &&
              path.owner.record_key === step.provider)),
      );
    const id =
      drawn?.path.id ??
      (step
        ? JSON.stringify([
            source,
            target,
            step.offer,
            "offer",
            offer.witness,
            ...(prior ? [prior] : []),
          ])
        : JSON.stringify([source, target, offer.witness]));
    return {
      kind: "access",
      source,
      target,
      item: from,
      label: from.label,
      id,
      action,
      supplier: row,
      comparison: to === destination ? comparison : undefined,
      route: {
        kind: "build_link",
        role: "provider",
        id: offer.witness,
        label: "Available through",
        level: null,
        evidence: null,
        notes: offer.qualifications,
        path:
          drawn?.path ??
          (step
            ? {
                id,
                anchor: source,
                via: predecessor
                  ? undefined
                  : row.via
                    ? graphNodeItem(row.via)
                    : intermediate(step),
                owner: linkedTarget(predecessor ?? action),
                witness: offer.witness,
                answer: predecessor ? row.member : undefined,
                evidence: {
                  kind: "offer",
                  step,
                  predecessor: prior,
                  title: step.spell?.graph?.label ?? offer.title,
                  qualifications: offer.qualifications,
                  maximum: offer.offer_maximum,
                  label: provider.label,
                  target: linkedTarget(offer),
                  count: step.spell?.graph?.onward ?? offer.option_count,
                },
              }
            : undefined),
      },
    };
  }
  if (!row.through) return leg(provider, destination, row.choice);
  const through = linkItem(row.through);
  const first = leg(provider, through, row.through);
  const second = leg(through, destination, row.choice, row.through);
  return {
    ...second,
    source,
    item: provider,
    label: provider.label,
    variants: [first, second],
  };
}

export function scanBranch(
  client: Pick<QueryClient, "getQueryState">,
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
  families: readonly BranchFamily[] = branchFamilies(item),
  subject = graphSubject(item)!,
  context?: ProgressionPathContextView,
  arrival?: Arrival,
  traversal?: "drawn_consequences",
  followPages = true,
  passive?: DirectionDemand,
) {
  let prerequisites: readonly ProgressionRequirementView[] | undefined;
  const choices = new Map<string, GraphChoice>();
  const outcomePages: ProgressionGraphPageView[] = [];
  // Search is independent of which connections remain to draw.
  const rankOffers: ProgressionLinkView[] = [];
  const reads: BranchRead[] = [];
  const retries: BranchRead[] = [];
  let error: Error | undefined;
  let pending = false;
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  let choiceOverview: ChoiceOverview | undefined;
  let options: ProgressionAccessPageView | undefined;
  let related: ProgressionLinkView[] | undefined;
  let qualifications: string[] | undefined;
  const complete = new Set<BranchFamily>();
  let waiting = false;
  function cached(read: BranchRead, offset: number, family?: BranchFamily) {
    const query = client.getQueryState<CachedBranch, Error>(read.queryKey);
    if (isArtifactGenerationChanged(query?.error)) {
      waiting = pending = true;
      reads.push(read);
      return;
    }
    if (query?.data) return query.data;
    if (passive && family && subject.kind === "record" && offset === 0) {
      const result = passive.page(
        subject,
        family,
        direction,
        read,
        (arrival ?? item.initial)?.step.provider,
        query?.fetchStatus !== "fetching" && query?.status !== "error",
      );
      if (result) return { result };
      waiting = pending = true;
      return;
    }
    // A closed picker can reuse a verified later page for a direction hint.
    // Only an active reader or picker requests the next missing page.
    if (offset > 0 && !followPages) {
      pending = true;
      return;
    }
    if (query?.status === "error" && query.fetchStatus !== "fetching") {
      error ??= query.error ?? undefined;
      retries.push(read);
    } else {
      waiting = pending = true;
      if (inspect || traversal || offset === 0) reads.push(read);
    }
  }
  function collect(page: GraphBranchPage) {
    for (const choice of branchChoices(
      item,
      page,
      (owner) =>
        rootSubjectScope(root, owner) ? undefined : knownPrerequisites(root, owner),
      {
        // Keep the exact visit for navigation. The edge witness identifies
        // the occurrence independently of the current level filter.
        owner: subject,
        arrival,
        providerLabel: choiceOverview?.active?.choice.step?.scheduled
          ? choiceOverview.active.choice.title
          : choiceOverview?.active?.provider.label,
        label: context?.label,
      },
    )) {
      const existing = choices.get(choice.id);
      if (existing?.kind === "access" && existing.optionRequirements !== undefined)
        continue;
      choices.set(choice.id, choice);
    }
  }
  for (const family of families) {
    let offset = 0;
    for (;;) {
      const source = branchPageSource(
        root,
        direction,
        offset,
        family,
        subject,
        (arrival ?? item.initial)?.step.provider,
      );
      let page: GraphBranchPage;
      if (source.kind === "overview") page = source.page;
      else {
        const value =
          source.kind === "decision"
            ? source.overview
            : cached(source.read, offset, family);
        if (!value) break;
        if ("result" in value) page = value.result;
        else if ("kind" in value && value.kind === "overview") {
          related = value.node.related;
          const pathDirection = direction === "up" ? "incoming" : "outgoing";
          page = {
            kind: "graph",
            subject,
            direction: pathDirection,
            offset,
            page: {
              ...value[pathDirection],
              ...(direction === "down"
                ? {
                    decisions: {
                      facts: value.node.facts,
                      qualifications: value.node.qualifications,
                    },
                  }
                : {}),
            },
          };
        } else if ("kind" in value) {
          choiceOverview = value;
          page = decisionBranch(value, direction);
        } else throw new Error("Invalid progression branch.");
      }
      if (page.kind === "prerequisites") prerequisites = page.prerequisites;
      if (page.kind === "graph") {
        const decisions = page.page.decisions;
        if (direction === "down") {
          for (const link of decisions?.choices ?? [])
            if (link.step?.spell?.graph) rankOffers.push(link);
        }
        options ??= decisions?.direct_options;
        qualifications ??= page.page.decisions?.qualifications;
        if (
          inspect &&
          (page.page.grants ||
            page.page.source_notes ||
            page.page.contributions ||
            page.page.casting ||
            page.page.decisions?.choices?.some((link) => link.step?.spell) ||
            page.page.links.some(({ route }) => isSpellAdvancement(route)))
        )
          outcomePages.push(page.page);
      }
      collect(page);
      try {
        const next = continuation(page, offset);
        if (next == null) {
          complete.add(family);
          break;
        }
        offset = next;
      } catch (continuationError) {
        error ??= asError(continuationError);
        break;
      }
    }
  }
  // A scoped spell collection owns the provider and its alternatives.
  // An unbound capability retains the original incoming grant witnesses.
  const collection = isCollection(subject, context);
  if (collection && subject.kind === "requirement") {
    const members = cached(
      readBranch(
        choiceOverviewQuery(subject.key, generation, subject.visit_scope, subject.kind),
      ),
      0,
    );
    if (members && "kind" in members && members.kind === "choice_overview") {
      choiceOverview = members;
      if (direction === "down") {
        options = members.options ?? undefined;
        qualifications = [
          ...(qualifications ?? []),
          ...(members.node.qualifications ?? []),
        ];
      }
      collect(decisionBranch(members, direction));
    }
  }
  // A general spell capability already has incoming grant witnesses.
  // Its provider directory describes the same routes, with different keys.
  if (
    direction === "up" &&
    choiceOverview &&
    (subject.kind === "choice" ||
      subject.kind === "pool" ||
      (subject.kind === "requirement" && subject.visit_scope))
  ) {
    const seen = new Set<string>();
    const add = (row: ProgressionChoiceSourcesView["entries"][number]) => {
      const key =
        row.choice.step?.offer ??
        JSON.stringify([
          row.provider.subject,
          row.choice.witness,
          row.choice.visit_scope,
        ]);
      if (seen.has(key)) return;
      seen.add(key);
      const anchor = context?.anchor;
      const active = choiceOverview?.active?.choice;
      // A selector edit changes the members of the current visit. The
      // incoming leg still belongs to the original, unrestricted offer.
      const structural =
        anchor?.step &&
        anchor.step.pool === item.step?.pool &&
        row.choice.step?.offer === active?.step?.offer &&
        row.choice.step?.pool !== item.step?.pool;
      const choice = providerChoice(
        item,
        structural ? { ...row, choice: anchor } : row,
        context?.anchor ? linkedTarget(context.anchor) : subject,
      );
      choices.set(choice.id, choice);
    };
    if (choiceOverview.active) add(choiceOverview.active);
    let page: ProgressionChoiceSourcesView | undefined = choiceOverview.sources;
    while (page) {
      for (const row of page.entries) add(row);
      const offset: number | null | undefined = page.next_offset;
      if (offset == null) break;
      const response = cached(
        readBranch(choiceSourcePageQuery(subject, generation, offset)),
        offset,
      );
      if (!response || !("entries" in response)) break;
      if (response.next_offset != null && response.next_offset <= offset) {
        error = new Error("Invalid collection source continuation.");
        break;
      }
      page = response as ProgressionChoiceSourcesView;
    }
  }
  // A first decision page travels with the parent. Its cursor belongs to
  // that collection, independently of the enclosing connection stream.
  if (options && !traversal) {
    let offset = options.next_offset;
    while (offset != null) {
      const value = cached(
        readBranch(decisionPageQuery(subject, generation, options, offset)),
        offset,
      );
      if (!value || !("entries" in value)) break;
      const page = value as ProgressionAccessPageView;
      collect({
        kind: "graph",
        subject,
        direction: "outgoing",
        offset,
        page: {
          links: [],
          dependents: [],
          decisions: { direct_options: page },
        },
      });
      if (value.next_offset != null && value.next_offset <= offset) {
        error = new Error("Invalid option page continuation.");
        break;
      }
      offset = value.next_offset;
    }
  }
  return {
    choices,
    rankOffers,
    outcomePages,
    choiceOverview,
    related,
    qualifications,
    optionInstructions: options?.instructions,
    waiting,
    graphComplete: complete.has("graph"),
    requirementsComplete: complete.has("requirements"),
    pending,
    error,
    reads,
    retries,
    prerequisites,
  };
}

// Scan visits separately before combining display rows. One failed read must
// not be interpreted as an absent benefit or an ineligible choice.
export function scanVisits(
  client: Pick<QueryClient, "getQueryState">,
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
  owner: ProgressionTarget,
  context?: ProgressionPathContextView,
  ambiguous = false,
  activeOffer?: string,
  followPages = true,
  passive?: DirectionDemand,
) {
  const arrivals = item.arrivals ?? [];
  const current =
    arrivals.find((a) => sameTarget(a.target, owner)) ??
    arrivals.find((a) => a.step.offer === activeOffer);
  const scan = scanBranch(
    client,
    root,
    item,
    direction,
    inspect,
    branchFamilies(item),
    owner,
    context,
    current,
    undefined,
    followPages,
    passive,
  );
  const compareMembers =
    ambiguous &&
    direction === "down" &&
    !!item.step &&
    [...scan.choices.values()].some(
      (c) => c.kind === "access" && c.route.path?.answer && c.route.notes?.length,
    );
  if (
    arrivals.length < 2 ||
    (!compareMembers && (item.step || owner.kind !== "record"))
  )
    return scan;
  const visited = new Set([subjectId(owner)]);
  for (const arrival of arrivals) {
    const address = subjectId(arrival.target);
    if (arrival === current || (visited.has(address) && owner.visit_scope)) continue;
    visited.add(address);
    const peer = scanBranch(
      client,
      root,
      item,
      direction,
      inspect,
      ["graph"],
      arrival.target,
      undefined,
      arrival,
      undefined,
      followPages,
      passive,
    );
    scan.waiting ||= peer.waiting;
    scan.graphComplete &&= peer.graphComplete;
    scan.reads.push(...peer.reads);
    scan.retries.push(...peer.retries);
    scan.pending ||= peer.pending;
    scan.error ??= peer.error;
    if (compareMembers) {
      retainCommonNotes(scan.choices, peer.choices);
    } else {
      scan.rankOffers.push(...peer.rankOffers);
      for (const [id, c] of peer.choices)
        if (!scan.choices.has(id)) scan.choices.set(id, c);
    }
  }
  if (!compareMembers && direction === "down")
    scan.choices = mergeConsequences(
      scan.choices.values(),
      scan.pending || scan.error ? [] : arrivals,
    );
  return scan;
}

export function rootTarget(root: ProgressionGraphRoot): ProgressionTarget {
  if (root.kind === "record")
    return {
      kind: "record",
      record_key: root.detail.selected.record_key,
      visit_scope: root.detail.visitScope,
    };
  return (
    root.subject ?? {
      ...root.overview.node.subject,
      visit_scope: root.overview.node.visit_scope,
    }
  );
}

export function asError(error: unknown) {
  return error instanceof Error ? error : new Error("Unable to update progression.");
}

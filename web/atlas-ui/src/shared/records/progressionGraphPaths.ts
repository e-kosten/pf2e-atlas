import { cardContext } from "./progressionGraphPresentation";
import type {
  Arrival,
  GraphChoice,
  GraphContents,
  GraphRelation,
  GraphModel,
} from "./progressionGraphModel";

export function distinction(all: readonly Arrival[], visible: readonly Arrival[]) {
  const ids = new Set(visible.map((v) => v.predecessor ?? v.step.offer));
  const subset = all.filter((a) => ids.has(a.step.offer));
  if (!subset.length || subset.length === all.length) return;
  return "Through " + [...new Set(subset.map((a) => a.label))].join(", ");
}

function proofs(edge: GraphRelation) {
  return edge.access?.flatMap((r) => r.path?.evidence ?? []) ?? [];
}

// A card is a view of the surviving visits. Removing a supplier must also
// retire its address, qualifiers and count from every shared destination.
export function projectVisits({ items, relations }: GraphContents) {
  const visits = new Map<string, Map<string, Arrival>>();
  for (const [id, item] of items) {
    if (item.initial)
      visits.set(id, new Map([[item.initial.step.offer, item.initial]]));
  }
  for (const edge of relations.values()) {
    for (const arrival of proofs(edge)) {
      const into = visits.get(edge.target) ?? new Map<string, Arrival>();
      if (!into.has(arrival.step.offer)) into.set(arrival.step.offer, arrival);
      visits.set(edge.target, into);
    }
  }
  for (const [id, entries] of visits) {
    const card = items.get(id)!;
    const arrivals = [...entries.values()];
    const first = arrivals[0]!;
    const counts = new Set(arrivals.map((a) => a.count));
    // Source-specific text can change when the first arrival vanishes.
    // Keep only common qualifications until an actual path is selected.
    const common =
      arrivals.length > 1 && card.step
        ? arrivals.find((a) => a.step.pool_title)?.step.pool_title
        : undefined;
    const filters = [...new Set(card.origins?.flatMap(({ path }) => path.label ?? []))];
    const maximum = first.maximum;
    const qualifications = first.qualifications?.filter((note) =>
      arrivals.every((a) => a.qualifications?.includes(note)),
    );
    items.set(id, {
      ...card,
      label: common ?? first.title ?? card.label,
      offerMaximum: arrivals.every((a) => a.maximum === maximum) ? maximum : undefined,
      qualifications,
      arrivals,
      target: first.target,
      step: card.step && first.step,
      sourceLabel: first.label,
      // A user-supplied filter distinguishes parallel branches even with
      // an identical source. Recompute it from the surviving paths.
      visitLabel: filters.length ? filters.join(" · ") : card.visitLabel,
      omitSourceOnCard: filters.length
        ? false
        : card.initial && !card.origins?.length
          ? card.omitSourceOnCard
          : true,
      optionCount: counts.size === 1 ? first.count || undefined : undefined,
    });
  }
  const sources = new Map<string, Set<string>>();
  for (const edge of relations.values()) {
    if (edge.reference) continue;
    const parents = sources.get(edge.target) ?? new Set<string>();
    parents.add(edge.source);
    sources.set(edge.target, parents);
  }
  for (const edge of relations.values()) {
    const incoming = items.get(edge.source)?.arrivals;
    if (!incoming || incoming.length < 2) continue;
    const proof = proofs(edge).filter((p) => p.kind === "consequence" || p.predecessor);
    const label = distinction(incoming, proof);
    if (label) relations.set(edge.id, { ...edge, distinction: label });
    if (label && sources.get(edge.target)?.size === 1)
      items.set(edge.target, { ...items.get(edge.target)!, distinction: label });
  }

  // A drawn connector normally explains the source. When two cards still
  // read alike, name their surviving providers, including shared paths.
  const captions = new Map<string, string[]>();
  for (const [id, item] of items) {
    const key = JSON.stringify([item.label, cardContext(item)]);
    const group = captions.get(key);
    if (group) group.push(id);
    else captions.set(key, [id]);
  }
  for (const group of captions.values()) {
    if (group.length < 2) continue;
    for (const id of group) {
      const item = items.get(id)!;
      if (
        !item.arrivals?.length ||
        item.distinction ||
        (item.visitLabel && !item.omitSourceOnCard)
      )
        continue;
      const providers = new Set(item.arrivals.map((a) => a.label));
      items.set(id, {
        ...item,
        visitLabel: "Through " + [...providers].join(", "),
        omitSourceOnCard: false,
      });
    }
  }
}

// Follow the actual edge occurrences back through joins. A common consequence
// can have several witnesses. A restricted one must not pick up its siblings.
export function supportingPaths(graph: GraphContents, selected: string) {
  const incoming = new Map<string, GraphRelation[]>();
  for (const edge of graph.relations.values()) {
    if (edge.reference) continue;
    const group = incoming.get(edge.target) ?? [];
    group.push(edge);
    incoming.set(edge.target, group);
  }
  const nodes = new Set([selected]),
    edges = new Set<string>();
  const seen = new Set<string>();
  const queue: [string, string?][] = [[selected]];
  let proved = false;
  for (const [id, offer] of queue) {
    const key = JSON.stringify([id, offer]);
    if (seen.has(key)) continue;
    seen.add(key);
    for (const edge of incoming.get(id) ?? []) {
      const evidence = proofs(edge);
      if (
        offer &&
        !evidence.length &&
        edge.access?.some((r) => r.path?.viaOffer) &&
        !edge.access.some((r) => r.path?.viaOffer === offer)
      )
        continue;
      const matching = evidence.filter((p) => !offer || p.step.offer === offer);
      if (evidence.length && !matching.length) continue;
      if (matching.length) proved = true;
      nodes.add(edge.source);
      edges.add(edge.id);
      if (!evidence.length) {
        // Only the contributor leg is constrained to the input's arrival.
        // The other leg can come from an independent provider.
        const inputs = edge.access?.flatMap(({ path }) =>
          path?.anchor === edge.source && path.inputOffer ? [path.inputOffer] : [],
        );
        if (inputs?.length)
          for (const input of inputs) queue.push([edge.source, input]);
        else queue.push([edge.source, offer]);
      }
      for (const proof of matching)
        queue.push([
          edge.source,
          proof.kind === "offer"
            ? edge.access?.some((r) => r.path?.via)
              ? proof.step.offer
              : proof.predecessor
            : proof.step.offer,
        ]);
    }
  }
  // Walk forward from the selection only. A sibling in an ANY expression
  // must not become selected just because its result is downstream.
  const outgoing = new Map<string, GraphRelation[]>();
  for (const edge of graph.relations.values()) {
    if (edge.reference) continue;
    const uses = outgoing.get(edge.source) ?? [];
    uses.push(edge);
    outgoing.set(edge.source, uses);
  }
  const forward = new Set([selected]);
  for (const id of forward)
    for (const edge of outgoing.get(id) ?? []) {
      if (id === selected && edge.access?.length && !proved) continue;
      edges.add(edge.id);
      nodes.add(edge.target);
      forward.add(edge.target);
    }
  return edges.size ? { nodes, edges } : undefined;
}

export function retainCommonNotes(
  rows: Map<string, GraphChoice>,
  peer: Map<string, GraphChoice>,
) {
  const notes = new Map<string, readonly string[]>();
  for (const other of peer.values()) {
    if (other.kind === "access" && other.route.path?.answer)
      notes.set(other.route.path.answer, other.route.notes ?? []);
  }
  for (const [id, row] of rows) {
    if (row.kind !== "access" || !row.route.path?.answer || !row.route.notes?.length)
      continue;
    const common = notes.get(row.route.path.answer);
    const shared = row.route.notes.filter((note) => common?.includes(note));
    if (shared.length !== row.route.notes.length)
      rows.set(id, {
        ...row,
        route: { ...row.route, notes: shared },
        variants: row.variants ?? [row],
      });
  }
}

// A visible consequence has separate witnesses, so that deleting the first
// one never deletes (or invents) support from the other suppliers.
export function mergeConsequences(
  rows: Iterable<GraphChoice>,
  arrivals: readonly Arrival[],
) {
  const result = new Map<string, GraphChoice>();
  const grouped = new Map<string, GraphChoice[]>();
  for (const choice of rows) {
    if (
      choice.kind !== "access" ||
      (choice.route.path?.evidence?.kind !== "consequence" &&
        !choice.route.path?.evidence?.predecessor)
    ) {
      result.set(choice.id, choice);
      continue;
    }
    const key = JSON.stringify([choice.source, choice.target, choice.action?.role]);
    const group = grouped.get(key) ?? [];
    group.push(choice);
    grouped.set(key, group);
  }
  for (const variants of grouped.values()) {
    const first = variants[0]!;
    const visible = variants.flatMap((c) =>
      c.kind === "access" ? (c.route.path?.evidence ?? []) : [],
    );
    result.set(first.id, {
      ...first,
      variants,
      distinction: distinction(arrivals, visible),
    });
  }
  return result;
}

// Reachability alone cannot keep a supplier's effects alive on a joined
// path. Remove occurrences whose last proof at their input just disappeared.
export function retractPaths(previous: GraphModel, access: GraphModel["access"]) {
  // Only a genuine entry or an independently drawn proof can start a chain.
  // Iteratively deleting dangling edges alone would preserve unsupported cycles.
  const key = (id: string, offer: string) => JSON.stringify([id, offer]);
  const priorInputs = new Set<string>();
  for (const edge of previous.access.values()) {
    for (const route of edge.routes) {
      const proof = route.path?.evidence;
      if (proof) priorInputs.add(key(edge.target, proof.step.offer));
    }
  }
  const reached = new Set<string>();
  for (const [id, item] of previous.nodes)
    if (item.initial) reached.add(key(id, item.initial.step.offer));
  const via = new Map<string, Set<string>>();
  const requires = new Map<string, string>();
  for (const edge of access.values())
    for (const route of edge.routes) {
      const path = route.path;
      if (path?.inputOffer) {
        const input = key(path.anchor, path.inputOffer);
        if (priorInputs.has(input)) requires.set(path.id, input);
      }
      const p = path?.evidence;
      if (!path || !p) continue;
      const output = key(edge.target, p.step.offer);
      const predecessor =
        p.predecessor ?? (p.kind === "offer" ? undefined : p.step.offer);
      const input = predecessor && key(edge.source, predecessor);
      if (!input || !priorInputs.has(input)) reached.add(output);
      else {
        requires.set(path.id, input);
        const next = via.get(input) ?? new Set<string>();
        next.add(output);
        via.set(input, next);
      }
    }
  for (const state of reached)
    for (const next of via.get(state) ?? []) reached.add(next);
  for (const [id, edge] of access) {
    const routes = edge.routes.filter((r) => {
      const input = r.path && requires.get(r.path.id);
      return !input || reached.has(input);
    });
    if (routes.length === edge.routes.length) continue;
    if (routes.length) access.set(id, { ...edge, routes });
    else access.delete(id);
  }
}

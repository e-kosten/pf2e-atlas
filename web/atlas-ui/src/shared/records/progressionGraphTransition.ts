import type { ProgressionTarget } from "../../app/progressionLocation";
import type { GraphCamera, GraphViewport } from "./progressionGraphCamera";
import type {
  GraphRelationship,
  RelationshipFacts,
} from "./progressionGraphInspection";
import type { GraphLayout } from "./progressionGraphLayout";
import {
  subjectId,
  type GraphContents,
  type GraphItem,
  type GraphModel,
  type GraphPath,
} from "./progressionGraphModel";
import { relationUses } from "./progressionGraphModel";
import type { GraphOrientation } from "./progressionGraphOrientation";
import { followVisit } from "./progressionGraphVisit";
import type { InspectorPosition } from "./progressionInspectorBookmark";

export type GraphGeometry = { layout: GraphLayout; logicalLayout: GraphLayout };
export type BranchView = {
  anchor: string;
  shown: GraphContents;
  full: GraphGeometry;
  center: GraphViewport;
};
export type GraphFrame = GraphGeometry & {
  branch?: BranchView;
  origin?: string;
  /** Identity of the editable graph. */
  version: symbol;
  /** Geometry-only changes leave pending edits on the same graph valid. */
  layoutRevision?: symbol;
  /** Explicit reflow invalidates navigation coordinates, a branch jump preserves them. */
  reflowRevision?: symbol;
  orientation: GraphOrientation;
  graph: GraphModel;
  contents: GraphContents;
  canvas: GraphContents;
};
export function fullFrame(frame: GraphFrame): GraphFrame {
  return frame.branch ? { ...frame, ...frame.branch.full, branch: undefined } : frame;
}

export type GraphJump = {
  from?: { id: string; direction?: "up" | "down"; projected: boolean };
  anchor?: string;
  id: string;
  path?: GraphPath;
  locate?: boolean;
  toggle?: boolean;
  previous?: JumpBookmark;
};
export type JumpBookmark = {
  anchorPoint?: { x: number; y: number };
  center: GraphViewport;
  fullCenter?: GraphViewport;
  anchor?: string;
  selected: string;
  active?: GraphVisitSnapshot["active"];
  relationship?: GraphRelationship;
};

export type GraphBookmark = {
  quick?: {
    id: string;
    filter: string;
    leadsOnly: boolean;
    top: number;
    expanded: readonly string[];
  };
  fullscreen?: boolean;
  fullscreenTop?: number;
  returnConnector?: string;
  detailJump?: { fullscreen: boolean; top: number };
  entry?: InspectorPosition;
  details?: InspectorPosition;
};

export type GraphVisitSnapshot = {
  undo?: GraphVisitSnapshot;
  generation?: string;
  active?: {
    offer?: string;
    anchor: string;
    target: ProgressionTarget;
    path?: string;
    preview?: GraphItem;
  };
  poolVisits?: ReadonlyMap<string, ProgressionTarget>;
  disclosures?: ReadonlyMap<string, boolean>;
  frame?: GraphFrame;
  selected?: string;
  relationship?: GraphRelationship;
  relationshipFacts?: RelationshipFacts;
  camera?: GraphCamera;
  bookmark?: GraphBookmark;
  staleError?: Error;
};

export function rememberPool(saved: GraphVisitSnapshot, reopen?: string) {
  const visits = new Map(saved.poolVisits);
  const binding = saved.active;
  if (
    binding &&
    (binding.target.kind === "pool" || binding.target.kind === "choice") &&
    !binding.preview
  ) {
    if (subjectId(binding.target) === binding.anchor) visits.delete(binding.anchor);
    else visits.set(binding.offer ?? binding.anchor, binding.target);
  }
  if (reopen) visits.delete(reopen);
  return visits.size ? visits : undefined;
}

export function sameRelationship(
  first?: GraphRelationship,
  second?: GraphRelationship,
) {
  if (first === second) return true;
  if (!first || !second || first.id !== second.id || first.kind !== second.kind)
    return false;
  return (
    (first.kind === "connector" &&
      second.kind === "connector" &&
      first.uses === second.uses) ||
    (first.kind === "choice" &&
      second.kind === "choice" &&
      first.subject === second.subject &&
      first.direction === second.direction)
  );
}

export function storeRelationship(
  saved: GraphVisitSnapshot,
  relationship?: GraphRelationship,
): GraphVisitSnapshot {
  if (sameRelationship(saved.relationship, relationship)) return saved;
  return {
    ...saved,
    relationship,
    relationshipFacts: undefined,
    bookmark: saved.bookmark && {
      ...saved.bookmark,
      details: undefined,
      detailJump: undefined,
    },
  };
}

export function selectEntry(
  saved: GraphVisitSnapshot,
  id: string,
  rootId: string,
  path?: GraphPath,
  explicit?: GraphVisitSnapshot["active"],
): GraphVisitSnapshot {
  const next = storeRelationship(saved);
  if (!explicit && (saved.selected ?? rootId) === id) return next;
  const poolVisits = rememberPool(saved);
  // The old inspector's focus and scroll position belong to its own entry.
  return {
    ...next,
    selected: id,
    poolVisits,
    active: explicit ?? followVisit(saved, id, path),
    bookmark: {
      ...next.bookmark,
      entry: { inspectorTop: 0 },
      returnConnector: undefined,
    },
  };
}

type GraphOperation = {
  before: GraphFrame;
  next: GraphFrame;
  target: string;
  rootId: string;
  camera?: GraphCamera;
};

// Selection, inspection and camera may have changed during asynchronous layout.
// Reconcile the latest visit against what was actually arranged by the queue.
export function applyGraphOperation(
  saved: GraphVisitSnapshot,
  { before, next, target, rootId, camera }: GraphOperation,
): GraphVisitSnapshot {
  const selected = saved.selected ?? rootId;
  const remainsPreview =
    saved.active?.preview && !saved.frame?.canvas.items.has(selected);
  const nextSelected =
    next.canvas.items.has(selected) || remainsPreview
      ? selected
      : next.canvas.items.has(target)
        ? target
        : next.graph.anchor;
  const relationship = saved.relationship;
  const connectorLost =
    relationship?.kind === "connector" &&
    (() => {
      const prior = before.canvas.relations.get(relationship.id);
      const current = next.canvas.relations.get(relationship.id);
      if (!current || !prior) return true;
      const uses = new Set(relationUses(current));
      return relationUses(prior).some((id) => !uses.has(id));
    })();
  const updated =
    nextSelected === selected && !connectorLost
      ? saved
      : selectEntry(saved, nextSelected, rootId);
  const { active, poolVisits } = updated;
  return {
    ...updated,
    frame: next,
    undo: { ...saved, undo: undefined, camera },
    active: retainedVisit(next.canvas, nextSelected, active),
    poolVisits: poolVisits && retainedPools(next.canvas, poolVisits),
  };
}

function retainedVisit(
  canvas: GraphContents,
  selected: string,
  active: GraphVisitSnapshot["active"],
) {
  if (!active) return;
  if (
    active.offer &&
    !canvas.items.get(selected)?.arrivals?.some((a) => a.step.offer === active.offer)
  )
    return;
  if (
    active.path &&
    ![...canvas.relations.values()].some((edge) =>
      edge.access?.some((route) => route.path?.id === active.path),
    )
  )
    return;
  return active.preview && canvas.items.has(active.anchor)
    ? { ...active, preview: undefined }
    : active;
}

function retainedPools(
  canvas: GraphContents,
  visits: ReadonlyMap<string, ProgressionTarget>,
) {
  const offered = new Set<string>();
  for (const card of canvas.items.values()) {
    for (const arrival of card.arrivals ?? []) offered.add(arrival.step.offer);
  }
  return new Map([...visits].filter(([id]) => canvas.items.has(id) || offered.has(id)));
}

import { describe, expect, it } from "vitest";
import type { Arrival, GraphItem, GraphRelation } from "./progressionGraphModel";
import {
  applyGraphOperation,
  selectEntry,
  type GraphFrame,
  type GraphVisitSnapshot,
} from "./progressionGraphTransition";

const root = "root";
const pool = "pool";
const member = "member";
const target = { kind: "pool", key: pool } as const;
const card: GraphItem = { kind: "record", label: member };
const routes: NonNullable<GraphRelation["access"]> = ["first", "second"].map((id) => ({
  kind: "build_link",
  id,
  role: "membership",
  label: id,
  level: null,
  evidence: null,
  path: { id, owner: target, anchor: pool, witness: id },
}));

function frame(access = routes, showPool = true): GraphFrame {
  const items = new Map<string, GraphItem>([[root, { kind: "record", label: root }]]);
  const relations = new Map<string, GraphRelation>();
  if (showPool) items.set(pool, { kind: "decision", label: pool, target });
  if (access.length) {
    const arrivals = access.map(({ id }): Arrival => ({
      label: id,
      target,
      step: { offer: id, provider: id, purpose: "primary", pool },
    }));
    items.set(member, { ...card, arrivals });
    relations.set("edge", {
      id: "edge",
      source: pool,
      target: member,
      alternative: false,
      access,
    });
  }
  const layout = {
    nodes: [],
    edges: [...relations.values()].map((edge) => ({
      ...edge,
      arrow: true,
      ariaLabel: "member",
    })),
  };
  const canvas = { items, relations };
  return {
    version: Symbol(),
    orientation: "left-to-right",
    graph: { anchor: root, nodes: items, requirements: new Map(), access: new Map() },
    contents: canvas,
    canvas,
    layout,
    logicalLayout: layout,
  };
}

const before = frame();
const camera = { viewport: { x: 30, y: 20, zoom: 1 }, painted: before };
const operation = { before, target: pool, rootId: root, camera };
const saved: GraphVisitSnapshot = {
  frame: before,
  selected: member,
  relationship: { kind: "connector", id: "edge" },
  bookmark: { entry: { inspectorTop: 42 }, details: { inspectorTop: 13 } },
  poolVisits: new Map([
    ["first", target],
    ["second", target],
  ]),
  undo: { selected: root },
};

describe("reconciling a graph operation with the latest visit", () => {
  it("rebinds a selected card to the exact chosen path and clears details for the old path", () => {
    const first = { anchor: member, target, offer: "first", path: "first" };
    const second = { ...first, offer: "second", path: "second" };
    const current = { ...saved, active: first };
    expect(selectEntry(current, member, root).active).toBe(first);
    const next = selectEntry(current, member, root, routes[1].path, second);
    expect(next.active).toEqual(second);
    expect(next.relationship).toBeUndefined();
    expect(next.bookmark?.entry).toEqual({ inspectorTop: 0 });
    expect(next.undo).toBe(saved.undo);
  });

  it.each([
    { name: "one provider remains", next: frame(routes.slice(1)), selected: member },
    { name: "last route removed", next: frame([]), selected: pool },
    { name: "target removed too", next: frame([], false), selected: root },
  ])(
    "restores the right selection when $name and keeps one undo",
    ({ next, selected }) => {
      const result = applyGraphOperation(saved, { ...operation, next });
      expect(result.selected).toBe(selected);
      expect(result.relationship).toBeUndefined();
      expect(result.bookmark?.details).toBeUndefined();
      expect(result.bookmark?.entry?.inspectorTop).toBe(selected === member ? 42 : 0);
      expect([...result.poolVisits!.keys()]).toEqual(
        selected === member ? ["second"] : [],
      );
      expect(result.undo).toEqual({ ...saved, undo: undefined, camera });
      expect(saved.undo?.selected).toBe(root);
    },
  );

  it.each([
    { offer: "first", path: "first", retained: false },
    { offer: "second", path: "first", retained: false },
    { offer: "second", path: "second", retained: true },
    { offer: "first", path: "second", retained: false },
  ])(
    "checks offer $offer and path $path independently on a surviving card",
    ({ offer, path, retained }) => {
      const active = { offer, path, anchor: member, target };
      const result = applyGraphOperation(
        { ...saved, active },
        { ...operation, next: frame(routes.slice(1)) },
      );
      expect(result.active).toEqual(retained ? active : undefined);
    },
  );

  it("retains an unchanged connector and promotes a newly drawn preview", () => {
    const same = applyGraphOperation(saved, { ...operation, next: frame() });
    expect(same.relationship).toBe(saved.relationship);
    expect(same.bookmark).toBe(saved.bookmark);
    const previous = frame([]);
    const preview = { anchor: member, target, preview: card };
    const promoted = applyGraphOperation(
      { frame: previous, selected: member, active: preview },
      { ...operation, before: previous, next: before },
    );
    expect(promoted.selected).toBe(member);
    expect(promoted.active).toEqual({ ...preview, preview: undefined });
    expect(promoted.undo?.active?.preview).toBe(card);
  });
});

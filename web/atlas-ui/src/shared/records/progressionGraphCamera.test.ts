import { describe, expect, it } from "vitest";
import {
  focusGraphCard,
  focusGraphConnector,
  frameGraphExpansion,
  initialGraphView,
  reorientGraphCamera,
} from "./progressionGraphCamera";
import type {
  GraphLayout,
  ProgressionEdge,
  ProgressionNode,
} from "./progressionGraphLayout";

function card(id: string, x: number, y: number, width = 80): ProgressionNode {
  return {
    id,
    data: { kind: "record", label: id },
    position: { x, y },
    size: { width, height: 48 },
    ariaLabel: id,
  };
}

const viewport = { width: 324, height: 380 };
const camera = { x: 0, y: 0, zoom: 1 };
const anchor = card("anchor", 120, 136);
const before: GraphLayout = { nodes: [anchor], edges: [] };
const expansion = { anchor: anchor.id, before };

describe("fresh graph camera", () => {
  it("keeps an ordinary fit and reveals the complete selected card on a wide graph", () => {
    expect(initialGraphView(anchor, viewport, camera)).toBe(camera);
    const right = card("selected", 900, 120, 204);
    const fitted = { x: 12, y: 136, zoom: 0.26 };
    const view = initialGraphView(right, viewport, fitted);
    expect(view.zoom).toBe(0.9);
    expect(view.x + right.position.x * view.zoom).toBeGreaterThan(0);
    expect(view.x + (right.position.x + right.size.width) * view.zoom).toBeCloseTo(
      viewport.width - 12,
    );
    expect(fitted.zoom).toBe(0.26);
  });
});

describe("expansion framing", () => {
  it("keeps a contained branch steady", () => {
    const after = { nodes: [anchor, card("new", 40, 230)], edges: [] };
    expect(frameGraphExpansion(expansion, after, viewport, camera)).toEqual({
      view: camera,
      offscreen: false,
    });
  });

  it("keeps a fully visible branch in the gutter steady", () => {
    const after = { nodes: [anchor, card("new", 4, 230)], edges: [] };
    expect(frameGraphExpansion(expansion, after, viewport, camera)).toEqual({
      view: camera,
      offscreen: false,
    });
  });

  it("leaves older cards offscreen when the edited branch is visible", () => {
    const old = card("old", 100, 440);
    const result = frameGraphExpansion(
      { anchor: anchor.id, before: { nodes: [anchor, old], edges: [] } },
      { nodes: [anchor, old, card("new", 100, 240)], edges: [] },
      viewport,
      camera,
    );
    expect(result).toEqual({ view: camera, offscreen: false });
  });

  it("reveals part of a tall slot rail on a narrow canvas without clipping the anchor", () => {
    const rail = card("rail", 330, -85, 128);
    rail.size.height = 540;
    rail.size.memberBoxes = new Map([
      ["slot", { x: 4, y: 50, width: 120, height: 36 }],
    ]);
    const result = frameGraphExpansion(
      expansion,
      { nodes: [anchor, rail], edges: [] },
      viewport,
      camera,
    )!;
    expect(result.view.x + anchor.position.x).toBeGreaterThanOrEqual(0);
    expect(result.view.x + rail.position.x).toBeLessThan(viewport.width);
    expect(result.view.x + anchor.position.x + anchor.size.width).toBeLessThanOrEqual(
      viewport.width,
    );
    expect(result.view.zoom).toBe(1);
    expect(result.offscreen).toBe(true);
  });

  it("moves the smallest distance on each clipped axis at the input zoom", () => {
    const after = { nodes: [anchor, card("new", -32, 404)], edges: [] };
    const result = frameGraphExpansion(expansion, after, viewport, {
      x: 0,
      y: 20,
      zoom: 0.8,
    });
    expect(result?.view.x).toBeCloseTo(37.6);
    expect(result?.view.y).toBeCloseTo(6.4);
    expect(result?.view.zoom).toBe(0.8);
    expect(result?.offscreen).toBe(false);
  });

  it("uses the gutter when that is enough to show the whole branch", () => {
    const after = { nodes: [anchor, card("end", 120, 464)], edges: [] };
    expect(frameGraphExpansion(expansion, after, viewport, camera)).toEqual({
      view: { ...camera, y: -134 },
      offscreen: false,
    });
  });

  it("keeps the anchor steady when the branch is too wide", () => {
    const after = {
      nodes: [anchor, card("left", -300, 230), card("right", 500, 230)],
      edges: [],
    };
    expect(frameGraphExpansion(expansion, after, viewport, camera)).toEqual({
      view: camera,
      offscreen: true,
    });
  });

  it("keeps a visible anchor in the gutter steady for an oversized branch", () => {
    const after = { nodes: [anchor, card("new", 500, 230)], edges: [] };
    const view = { ...camera, x: 119 }; // Five pixels from the right edge.
    expect(frameGraphExpansion(expansion, after, viewport, view)).toEqual({
      view,
      offscreen: true,
    });
  });

  it("reveals only the clipped anchor when the branch is too tall", () => {
    const after = { nodes: [anchor, card("new", 120, 700)], edges: [] };
    expect(
      frameGraphExpansion(expansion, after, viewport, { ...camera, x: -130 }),
    ).toEqual({
      view: { ...camera, x: -108 },
      offscreen: true,
    });
  });

  it("frames the new prerequisite when a feat leaves a stack far from its slot", () => {
    const slot = card("slot", -580, 120);
    const stack = card("level 1", 20, 220);
    const offer: ProgressionEdge = {
      id: "offer",
      source: slot.id,
      target: anchor.id,
      alternative: false,
      arrow: true,
      ariaLabel: "slot offers feat",
    };
    const stem: ProgressionEdge = {
      ...offer,
      id: "stem",
      target: stack.id,
      group: {
        kind: "group",
        role: "answers",
        endpoint: slot.id,
        label: "Level 1",
        members: [
          { id: anchor.id, item: { kind: "record", label: "feat" }, relation: offer },
        ],
      },
    };
    const skill = card("skill", -88, 80);
    const requirement = { ...offer, id: "requires", source: skill.id };
    const result = frameGraphExpansion(
      { anchor: anchor.id, before: { nodes: [slot, stack], edges: [stem] } },
      { nodes: [slot, stack, anchor, skill], edges: [offer, requirement] },
      viewport,
      camera,
    );
    expect(result).toEqual({ view: { ...camera, x: 100 }, offscreen: false });
  });

  it("includes existing endpoints of a new edge and ignores unrelated cards", () => {
    const existing = card("existing", -24, 230);
    const nodes = [anchor, existing, card("unrelated", 1000, 1000)];
    const edge: ProgressionEdge = {
      id: "new edge",
      ariaLabel: "anchor is required by existing",
      source: anchor.id,
      target: existing.id,
      alternative: false,
      arrow: true,
    };
    expect(
      frameGraphExpansion(
        { anchor: anchor.id, before: { nodes, edges: [] } },
        { nodes, edges: [edge] },
        viewport,
        camera,
      ),
    ).toEqual({ view: { ...camera, x: 36 }, offscreen: false });
  });
});

it("preserves the selected card’s screen center at the live zoom", () => {
  const view = { x: 18, y: 40, zoom: 0.6 };
  expect(reorientGraphCamera(anchor, card("anchor", 240, 56), viewport, view)).toEqual({
    x: -54,
    y: 88,
    zoom: 0.6,
  });
});

it("reveals an offscreen selection after rotation without changing zoom", () => {
  const moved = card("anchor", 50, 230);
  const view = { x: -300, y: -120, zoom: 0.8 };
  expect(reorientGraphCamera(anchor, moved, viewport, view)).toEqual({
    x: -28,
    y: -172,
    zoom: 0.8,
  });
});

it("focuses a card at natural scale or fits it to a narrower viewport", () => {
  expect(focusGraphCard(anchor, viewport)).toEqual({ x: 2, y: 30, zoom: 1 });
  expect(focusGraphCard(card("long", 0, 0, 200), { width: 124, height: 380 })).toEqual({
    x: 12,
    y: 178,
    zoom: 0.5,
  });
});

describe("connector framing on selection", () => {
  const path = { x: 160, y: 100, width: 80, height: 51 };
  const endpoints = [card("source", 120, 52), card("target", 200, 151)];

  it("preserves a view that already contains the path and cards", () => {
    const view = { x: 5, y: 10, zoom: 0.5 };
    expect(focusGraphConnector(path, endpoints, viewport, view)).toEqual(view);
  });

  it("pans just far enough at the current zoom when possible", () => {
    const view = { x: 60, y: 0, zoom: 1 };
    expect(focusGraphConnector(path, endpoints, viewport, view)).toEqual({
      ...view,
      x: 32,
    });
  });

  it("zooms out to fit the entire route including a detour past both endpoint cards", () => {
    const view = { x: 0, y: 0, zoom: 1.5 };
    const detour = { ...path, width: 560 };
    const framed = focusGraphConnector(detour, endpoints, viewport, view);
    expect(framed.zoom).toBe(0.5);
    expect(framed.x + endpoints[0].position.x * framed.zoom).toBe(12);
    expect(framed.x + (detour.x + detour.width) * framed.zoom).toBe(312);
  });
});

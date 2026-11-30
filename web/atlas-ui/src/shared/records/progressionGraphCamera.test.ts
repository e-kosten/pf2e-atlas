import { describe, expect, it } from "vitest";
import { focusGraphCard, frameGraphExpansion } from "./progressionGraphCamera";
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

describe("expansion framing", () => {
  it("keeps a contained branch steady", () => {
    const after = { nodes: [anchor, card("new", 40, 230)], edges: [] };
    expect(frameGraphExpansion(expansion, after, viewport, camera)).toEqual({
      view: camera,
      offscreen: false,
    });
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

  it("reveals only the clipped anchor when the branch is too tall", () => {
    const after = { nodes: [anchor, card("new", 120, 700)], edges: [] };
    expect(
      frameGraphExpansion(expansion, after, viewport, { ...camera, x: -130 }),
    ).toEqual({
      view: { ...camera, x: -108 },
      offscreen: true,
    });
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

it("focuses a card at natural scale or fits it to a narrower viewport", () => {
  expect(focusGraphCard(anchor, viewport)).toEqual({ x: 2, y: 30, zoom: 1 });
  expect(focusGraphCard(card("long", 0, 0, 200), { width: 124, height: 380 })).toEqual({
    x: 12,
    y: 178,
    zoom: 0.5,
  });
});

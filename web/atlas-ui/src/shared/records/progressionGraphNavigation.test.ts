import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { GraphLayout, ProgressionNode } from "./progressionGraphLayout";
import {
  centerOf,
  clipped,
  mapProjection,
  navigationCards,
  neighbor,
  overviewBounds,
  viewAt,
} from "./progressionGraphNavigation";
import { useGraphViews } from "./useGraphViews";

function card(id: string, x: number, y: number): ProgressionNode {
  return {
    id,
    data: { kind: "record", label: id },
    ariaLabel: id,
    position: { x, y },
    size: { width: 80, height: 40 },
  };
}
const layout: GraphLayout = {
  nodes: [card("a", -60, 10), card("b", 110, 10), card("c", -60, 90)],
  edges: [],
};
const size = { width: 640, height: 360 };

describe("graph navigation", () => {
  it("uses physical direction and offers a complete reading order through gaps", () => {
    const cards = navigationCards(layout);
    expect(neighbor(cards, "a", "ArrowRight")).toBe("b");
    expect(neighbor(cards, "b", "ArrowLeft")).toBe("a");
    expect(neighbor(cards, "a", "ArrowDown")).toBe("c");
    expect(neighbor(cards, "c", "ArrowUp")).toBe("a");
    expect(neighbor(cards, "b", "ArrowRight")).toBeUndefined();
    expect(neighbor(cards, "b", "]")).toBe("c");
    expect(neighbor(cards, "c", "[")).toBe("b");
    expect(neighbor(cards, "a", "[")).toBeUndefined();
    expect(neighbor(cards, "c", "]")).toBeUndefined();
  });
  it("projects negative world bounds without stretching and keeps an offscreen viewport visible", () => {
    const bounds = overviewBounds(layout);
    expect(bounds).toEqual({ x: -60, y: 10, width: 250, height: 120 });
    const map = mapProjection(bounds, { width: 180, height: 118 });
    expect(map.scale).toBeCloseTo(164 / 250);
    const world = map.world({ x: 90, y: 59 });
    expect(world.x).toBeCloseTo(65);
    expect(world.y).toBeCloseTo(70);
    const fit = { x: 220, y: 120, zoom: 0.25 };
    expect(clipped(bounds, fit, size, 0)).toBe(false);
    expect(clipped(bounds, { ...fit, x: 0 }, size, 14)).toBe(true);
    expect(map.window(fit, size)).toEqual({ x: 3, y: 3, width: 174, height: 112 });
    expect(map.window({ ...fit, x: 4000, y: 4000 }, size)).toEqual({
      x: 3,
      y: 3,
      width: 2,
      height: 2,
    });
    expect(centerOf(viewAt(fit, size), size)).toEqual(fit);
    const larger = { width: 1200, height: 600 };
    expect(centerOf(viewAt(fit, larger), larger)).toEqual(fit);
  });
  it("retains ten distinct jumps and rejects callbacks from a previous drawing", () => {
    const { result, rerender } = renderHook(
      ({ visit, drawing }) => useGraphViews(visit, drawing),
      { initialProps: { visit: "a", drawing: layout } },
    );
    const view = (x: number) => ({ x, y: 0, zoom: 1 });
    act(() => {
      result.current.remember(view(2), view(2));
    });
    expect(result.current.previous).toBeUndefined();
    act(() => {
      for (let n = 0; n < 12; n++) result.current.remember(view(n), view(n + 1));
      result.current.remember(view(11), view(20));
    });
    for (let n = 11; n >= 2; n--) {
      expect(result.current.previous).toEqual(view(n));
      act(() => {
        result.current.pop();
      });
    }
    expect(result.current.previous).toBeUndefined();
    const old = result.current;
    act(() => {
      old.remember(view(2), view(3));
      old.setShowMap(true);
    });
    rerender({ visit: "a", drawing: layout });
    expect(result.current.previous).toEqual(view(2));
    const drawing = { ...layout };
    rerender({ visit: "a", drawing });
    act(() => {
      old.remember(view(1), view(9));
    });
    expect(result.current.previous).toBeUndefined();
    expect(result.current.showMap).toBe(true);
    act(() => {
      result.current.remember(view(1), view(9));
    });
    rerender({ visit: "b", drawing });
    expect(result.current.previous).toBeUndefined();
    expect(result.current.showMap).toBeUndefined();
  });
});

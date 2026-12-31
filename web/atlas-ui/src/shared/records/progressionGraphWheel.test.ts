import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { graphWheel, wheelAction, wheelMovement } from "./progressionGraphWheel";
import {
  setGraphInputMode,
  useGraphInputMode,
  type GraphInputMode,
} from "./graphInputPreference";

const pixel = {
  deltaMode: 0,
  deltaX: 0,
  deltaY: 100,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
  altKey: false,
};
const key = "atlas.progression.graphInput";

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  localStorage.removeItem(key);
});

describe("graph input", () => {
  it("reacts to mode changes here and in other windows, including cleared, corrupt and blocked storage", () => {
    localStorage.setItem(key, "unknown");
    const first = renderHook(useGraphInputMode);
    const other = renderHook(useGraphInputMode);
    expect(first.result.current).toBe("automatic");
    act(() => {
      expect(setGraphInputMode("mouse")).toBe(true);
    });
    expect(other.result.current).toBe("mouse");
    localStorage.setItem(key, "trackpad");
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key }));
    });
    expect(first.result.current).toBe("trackpad");
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    act(() => {
      expect(setGraphInputMode("mouse")).toBe(false);
    });
    expect(other.result.current).toBe("mouse");
    localStorage.removeItem(key);
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: null }));
    });
    expect(other.result.current).toBe("automatic");
  });

  it("reserves embedded scroll, recognizes explicit zoom and pans ambiguous pixel input", () => {
    expect(wheelAction(pixel, false, "mouse")).toBeUndefined();
    expect(wheelAction({ ...pixel, ctrlKey: true }, false, "trackpad")).toBe("zoom");
    expect(wheelAction({ ...pixel, metaKey: true }, true, "automatic")).toBe("zoom");
    expect(wheelAction({ ...pixel, altKey: true }, true, "mouse")).toBeUndefined();
    expect(wheelAction(pixel, true, "automatic")).toBe("pan");
    expect(wheelAction({ ...pixel, deltaMode: 1 }, true, "automatic")).toBe("zoom");
    expect(wheelAction({ ...pixel, deltaMode: 2 }, true, "trackpad")).toBe("pan");
    expect(wheelAction({ ...pixel, deltaX: 1 }, true, "mouse")).toBe("pan");
    expect(wheelAction({ ...pixel, shiftKey: true }, true, "mouse")).toBe("horizontal");
    const size = { width: 600, height: 480 };
    expect(wheelMovement({ ...pixel, deltaX: 7.5 }, "pan", size)).toEqual({
      dx: -7.5,
      dy: -100,
    });
    expect(
      wheelMovement({ ...pixel, deltaMode: 1, deltaY: -2 }, "horizontal", size),
    ).toEqual({ dx: 32, dy: 0 });
    expect(
      wheelMovement(
        { ...pixel, deltaMode: 2, deltaX: 1, deltaY: 2 },
        "horizontal",
        size,
      ),
    ).toEqual({ dx: -600, dy: 0 });
    expect(
      wheelMovement({ ...pixel, deltaMode: 2, deltaX: 1, deltaY: 2 }, "pan", size),
    ).toEqual({ dx: -600, dy: -960 });
  });

  it("keeps one mode over cards and moving controls, settles once and releases the next gesture", () => {
    vi.useFakeTimers();
    const host = document.createElement("div");
    const card = document.createElement("button"),
      plus = document.createElement("button");
    card.dataset.graphNode = "root";
    host.append(card, plus);
    const settle = vi.fn(),
      move = vi.fn();
    const controller = new AbortController();
    let mode: GraphInputMode = "trackpad";
    graphWheel(
      host,
      () => ({ dedicated: true, mode }),
      move,
      settle,
      controller.signal,
    );
    const scroll = (target: HTMLElement, cancelable = true) =>
      target.dispatchEvent(
        new WheelEvent("wheel", { ...pixel, bubbles: true, cancelable }),
      );
    expect(scroll(plus)).toBe(true);
    expect(scroll(card)).toBe(false);
    mode = "mouse";
    vi.advanceTimersByTime(125);
    expect(scroll(plus)).toBe(false);
    expect(move).toHaveBeenLastCalledWith({ dx: -0, dy: -100 }, [0, 0]);
    expect(settle).not.toHaveBeenCalled();
    vi.advanceTimersByTime(151);
    expect(settle).toHaveBeenCalledTimes(1);
    expect(scroll(plus)).toBe(true);
    expect(scroll(card)).toBe(false);
    expect(move.mock.lastCall?.[0].factor).toBeLessThan(1);
    expect(scroll(card, false)).toBe(true);
    expect(settle).toHaveBeenCalledTimes(2);
    expect(scroll(card)).toBe(false);
    controller.abort();
    vi.runOnlyPendingTimers();
    expect(settle).toHaveBeenCalledTimes(2);
    expect(scroll(host)).toBe(true);
    expect(move).toHaveBeenCalledTimes(4);
  });
});

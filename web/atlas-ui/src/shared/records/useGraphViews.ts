import type { JumpBookmark } from "./progressionGraphTransition";
import { useRef, useState } from "react";
import type { GraphViewport } from "./progressionGraphCamera";
import { samePosition } from "./progressionGraphNavigation";

// Keep the camera trail when the canvas moves into a fullscreen portal.
// Visits and geometry changes invalidate coordinates. Selection does not.
export function useGraphViews(visit: string, boundary?: symbol) {
  const motion = useRef<{
    revision: symbol;
    center?: GraphViewport;
    id?: string;
    focus?: boolean;
    fit?: boolean;
    relative?: { id: string; x: number; y: number };
  }>(undefined);
  const [trail, setTrail] = useState<{
    visit: string;
    boundary?: symbol;
    views: (GraphViewport | JumpBookmark)[];
  }>({ visit, boundary, views: [] });
  const [activeCard, setActiveCard] = useState<string>();
  const [showMap, setShowMap] = useState<boolean>();
  if (trail.visit !== visit || trail.boundary !== boundary) {
    setTrail({ visit, boundary, views: [] });
    if (trail.visit !== visit) {
      setActiveCard(undefined);
      setShowMap(undefined);
    }
  }
  return {
    motion,
    rememberJump(view: JumpBookmark, committedBoundary: symbol) {
      setTrail((old) => {
        if (old.visit !== visit) return old;
        const prior = old.boundary === committedBoundary ? old.views.slice(-9) : [];
        return { visit, boundary: committedBoundary, views: [...prior, view] };
      });
    },
    showMap,
    setShowMap,
    activeCard,
    setActiveCard,
    previous: trail.views[trail.views.length - 1],
    pop() {
      setTrail({ ...trail, views: trail.views.slice(0, -1) });
    },
    remember(from: GraphViewport, to: GraphViewport) {
      if (samePosition(from, to)) return;
      setTrail((old) => {
        const last = old.views[old.views.length - 1];
        if (
          old.visit !== visit ||
          old.boundary !== boundary ||
          (last && !("selected" in last) && samePosition(from, last))
        )
          return old;
        return { ...old, views: [...old.views.slice(-9), from] };
      });
    },
  };
}
export type GraphViews = ReturnType<typeof useGraphViews>;

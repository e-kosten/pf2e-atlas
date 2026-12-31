import { useState } from "react";
import type { GraphViewport } from "./progressionGraphCamera";
import type { GraphLayout } from "./progressionGraphLayout";
import { samePosition } from "./progressionGraphNavigation";

// Keep the camera trail when the canvas moves into a fullscreen portal.
// Visits and geometry changes invalidate coordinates. Selection does not.
export function useGraphViews(visit: string, layout?: GraphLayout) {
  const [trail, setTrail] = useState<{
    visit: string;
    layout?: GraphLayout;
    views: GraphViewport[];
  }>({ visit, layout, views: [] });
  const [activeCard, setActiveCard] = useState<string>();
  const [showMap, setShowMap] = useState<boolean>();
  if (trail.visit !== visit || trail.layout !== layout) {
    setTrail({ visit, layout, views: [] });
    if (trail.visit !== visit) {
      setActiveCard(undefined);
      setShowMap(undefined);
    }
  }
  return {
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
          old.layout !== layout ||
          (last && samePosition(from, last))
        )
          return old;
        return { ...old, views: [...old.views.slice(-9), from] };
      });
    },
  };
}
export type GraphViews = ReturnType<typeof useGraphViews>;

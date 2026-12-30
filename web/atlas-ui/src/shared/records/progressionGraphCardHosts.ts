import { Shape, type Cell } from "@antv/x6";

// The X6 shape registry outlives individual React canvases. Keep its HTML
// factory and the portal targets together across component refreshes.
export const cardShape = "atlas-progression-card";
const hosts = new WeakMap<Cell, HTMLElement>();

export function cardHost(cell: Cell) {
  let host = hosts.get(cell);
  if (!host) {
    host = document.createElement("div");
    hosts.set(cell, host);
  }
  return host;
}

Shape.HTML.register({ shape: cardShape, effect: [], html: cardHost });

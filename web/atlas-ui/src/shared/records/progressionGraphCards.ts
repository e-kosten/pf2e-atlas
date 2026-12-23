import { Dom, Markup } from "@antv/x6";
import type { CardSize } from "./progressionGraphLayout";
import {
  graphSubject,
  isJoin,
  type GraphItem,
  type GraphContents,
} from "./progressionGraphModel";

export function cardLabel(item: GraphItem) {
  if (item.kind === "all_of") return "ALL";
  if (item.kind === "any_of") return "ANY";
  return item.label;
}

export function cardMetadata(item: GraphItem) {
  if (item.decision) return "With " + item.decision.input.label;
  if (item.rank != null) return `Rank ${item.rank}`;
  if (item.level != null) return `Level ${item.level}`;
  if (item.kind === "authored_text") return "Source text";
}

export async function measureProgressionCards(
  graph: GraphContents,
  surface: HTMLElement,
) {
  await document.fonts?.ready;
  // WebKit applies page zoom differently to text inside an SVG foreignObject.
  // Match X6's wrapper without inheriting the live canvas's camera transform.
  const svg = Dom.createSvgElement<SVGSVGElement>("svg");
  svg.classList.add("progression-graph__measure-surface");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("width", "1");
  svg.setAttribute("height", "1");
  const foreignObject = Markup.getForeignObjectMarkup();
  foreignObject.attrs = { ...foreignObject.attrs, width: 1, height: 1 };
  const { fragment, selectors } = Markup.parseJSONMarkup(foreignObject);
  svg.append(fragment);

  const batch = document.createElement("div");
  batch.className = "progression-graph__measure";
  (selectors.foContent as HTMLDivElement).append(batch);
  const cards = [...graph.items].flatMap(([id, item]) => {
    if (isJoin(item)) return [];
    const node = document.createElement("div");
    node.className = "progression-graph__node";
    node.dataset.kind = item.kind;
    if (graphSubject(item)) node.dataset.directions = "";
    const card = document.createElement("button");
    card.className = "progression-graph__card";
    const label = document.createElement("span");
    label.className = "progression-graph__label";
    label.textContent = cardLabel(item);
    card.append(label);
    const text = cardMetadata(item);
    if (text) {
      const metadata = document.createElement("span");
      metadata.className = "progression-graph__meta";
      metadata.textContent = text;
      card.append(metadata);
    }
    node.append(card);
    batch.append(node);
    return [{ id, node }];
  });
  const host = surface.getClientRects().length ? surface : document.body;
  host.append(svg);
  try {
    const sizes = new Map<string, CardSize>(
      cards.map(({ id, node }) => {
        const { width, height } = node.getBoundingClientRect();
        return [id, { width: Math.ceil(width), height: Math.ceil(height) }];
      }),
    );
    for (const [id, item] of graph.items) {
      if (isJoin(item)) sizes.set(id, { width: 54, height: 24 });
    }
    return sizes;
  } finally {
    svg.remove();
  }
}

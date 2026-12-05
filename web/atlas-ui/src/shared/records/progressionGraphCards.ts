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
  if (item.navigation?.spell_rank != null) return `Rank ${item.navigation.spell_rank}`;
  if (item.level != null) return `Level ${item.level}`;
  if (item.kind === "unresolved") return "Source text";
}

export async function measureProgressionCards(
  graph: GraphContents,
  surface: HTMLElement,
) {
  // Measure the actual card styles in the reader so the font, padding and wrapping
  // seen by ELK match the DOM used inside X6.
  await document.fonts?.ready;
  const batch = document.createElement("div");
  batch.className = "progression-graph__measure";
  batch.setAttribute("aria-hidden", "true");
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
  surface.append(batch);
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
    batch.remove();
  }
}

import type { DisplayGraph, DisplayItem } from "./progressionGraphDisplay";
import { cardMetadata } from "./progressionGraphPresentation";
import { Dom, Markup } from "@antv/x6";
import type { CardSize } from "./progressionGraphLayout";
import { graphSubject, isJoin } from "./progressionGraphModel";

export function cardLabel(item: DisplayItem) {
  if (item.kind === "all_of") return "ALL";
  if (item.kind === "any_of") return "ANY";
  return item.label;
}

export async function measureProgressionCards(
  graph: DisplayGraph,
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
    if (item.kind !== "group" && graphSubject(item)) node.dataset.directions = "";
    if (item.kind === "group") {
      node.classList.add("progression-graph__compound");
      const heading = document.createElement("div");
      heading.className = "progression-graph__group-row";
      const header = document.createElement("div");
      header.className = "progression-graph__stack";
      for (const [role, text] of [
        ["title", item.label],
        ["example", "…"],
        ["count", item.members.length + " grouped"],
      ]) {
        const label = document.createElement("span");
        label.className = "progression-graph__stack-" + role;
        label.textContent = text;
        header.append(label);
      }
      heading.append(header);
      node.append(heading);
      for (const member of item.members.filter((m) => m.connected)) {
        const row = document.createElement("div");
        row.className = "progression-graph__connected";
        row.dataset.member = member.relation.target;
        const label = document.createElement("span");
        label.className = "progression-graph__label";
        label.textContent = member.item.label;
        const card = document.createElement("div");
        card.className = "progression-graph__card";
        card.append(label);
        row.append(card);
        node.append(row);
      }
      batch.append(node);
      return [{ id, node }];
    }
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
        const { width, height, top } = node.getBoundingClientRect();
        const rows = new Map<string, number>();
        for (const row of node.querySelectorAll<HTMLElement>(
          ".progression-graph__group-row,.progression-graph__connected",
        )) {
          const bounds = row.getBoundingClientRect();
          rows.set(row.dataset.member ?? "", bounds.top - top + bounds.height / 2);
        }
        return [
          id,
          {
            width: Math.ceil(width),
            height: Math.ceil(height),
            rows: rows.size > 1 ? rows : undefined,
          },
        ];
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

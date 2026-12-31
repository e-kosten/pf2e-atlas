import type { DisplayGraph, DisplayItem, DrawnGroup } from "./progressionGraphDisplay";
import { cardMetadata } from "./progressionGraphPresentation";
import { Dom, Markup } from "@antv/x6";
import type { GraphOrientation } from "./progressionGraphOrientation";
import type { Box, CardSize, GraphLayout } from "./progressionGraphLayout";
import { graphSubject, isJoin } from "./progressionGraphModel";

// The removal checkbox and quick-add button are siblings of the card button.
export function cardIdForControl(control: HTMLElement) {
  if (control.closest(".progression-graph__remove-group")) return;
  return control
    .closest("[data-slot], .progression-graph__node")
    ?.querySelector<HTMLElement>("[data-graph-node]")?.dataset.graphNode;
}

export function cardLabel(item: DisplayItem) {
  if (item.kind === "all_of") return "ALL";
  if (item.kind === "any_of") return "ANY";
  return item.label;
}

// A second row is safe only for a schedule without outgoing lines. Each
// connected pick must have an unobstructed port facing the next layer.
export function scheduleFlow(group: DrawnGroup, orientation: GraphOrientation) {
  if (orientation === "left-to-right") return "vertical";
  return group.members.length > 6 && !group.members.some((m) => m.connected)
    ? "wrapped"
    : "horizontal";
}

function measureRemove(group: DrawnGroup) {
  const button = document.createElement("button");
  button.className = "progression-graph__remove-group";
  const icon = document.createElement("span");
  icon.style.width = "14px";
  button.append(icon, "Remove " + group.members.length);
  return button;
}

function measureSchedule(
  node: HTMLElement,
  group: DrawnGroup,
  orientation: GraphOrientation,
) {
  node.classList.add("progression-graph__schedule");
  node.dataset.flow = scheduleFlow(group, orientation);
  const heading = document.createElement("div");
  heading.className = "progression-graph__schedule-heading";
  heading.textContent = group.label;
  const byLevel = document.createElement("span");
  byLevel.textContent = "By level";
  byLevel.className = "progression-graph__by-level";
  heading.append(byLevel, measureRemove(group));
  node.append(heading);
  const picks = document.createElement("div");
  picks.className = "progression-graph__slots";
  for (const { item, id } of group.members) {
    const slot = document.createElement("div");
    slot.className = "progression-graph__slot";
    slot.dataset.slot = id;
    const button = document.createElement("button");
    button.className = "progression-graph__slot-level";
    button.textContent = String(item.offerMaximum);
    slot.append(button);
    picks.append(slot);
  }
  node.append(picks);
}

export async function measureProgressionCards(
  graph: DisplayGraph,
  surface: HTMLElement,
  orientation: GraphOrientation = "left-to-right",
  previous?: GraphLayout,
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
  // One font-ready pass also measures the ordinary cards as a routing fallback.
  const items = new Map(graph.items);
  for (const entry of graph.items.values())
    if (entry.kind === "group")
      for (const { item, id } of entry.members) items.set(id, item);
  const prior = new Map(previous?.nodes.map((n) => [n.id, n.size.columns]));
  const viewport = surface.querySelector(".progression-graph__viewport") ?? surface;
  const aspect = (viewport.clientWidth || 900) / (viewport.clientHeight || 600);
  const cards = [...items].flatMap(([id, item]) => {
    if (isJoin(item)) return [];
    const node = document.createElement("div");
    node.className = "progression-graph__node";
    node.dataset.kind = item.kind;
    if (item.kind !== "group" && graphSubject(item)) node.dataset.directions = "";
    if (item.kind === "group" && item.role === "schedule") {
      measureSchedule(node, item, orientation);
      batch.append(node);
      return [{ id, node }];
    }
    if (item.kind === "group") {
      node.className = "progression-graph__choices";
      const heading = document.createElement("div");
      heading.className = "progression-graph__choice-heading";
      const title = document.createElement("strong");
      title.textContent = item.label;
      heading.append(title, measureRemove(item));
      node.append(heading);
      for (const member of item.members) {
        const row = document.createElement("div");
        row.className = "progression-graph__node";
        row.dataset.member = member.id;
        if (graphSubject(member.item)) row.dataset.directions = "";
        const card = document.createElement("button");
        card.className = "progression-graph__card";
        const label = document.createElement("span");
        label.className = "progression-graph__label";
        label.textContent = member.item.label;
        card.append(label);
        row.append(card);
        node.append(row);
      }
      // One font-ready batch. Bound the alternatives even for hundreds of answers.
      const count = item.members.length;
      const balanced = Math.round(Math.sqrt((count * aspect) / 4));
      const columns = new Set([
        1,
        2,
        Math.max(1, Math.min(balanced, Math.ceil(count / 3))),
      ]);
      const retained = prior.get(id);
      if (retained && retained <= count) columns.add(retained);
      if (columns.size < 4 && balanced > 2) columns.add(Math.min(count, balanced + 1));
      return [...columns].map((value) => {
        const variant = node.cloneNode(true) as HTMLElement;
        variant.style.setProperty("--choice-columns", String(value));
        batch.append(variant);
        return { id, node: variant };
      });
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
    const sizes = new Map<string, CardSize>();
    for (const { id, node } of cards) {
      const { width, height, top, left } = node.getBoundingClientRect();
      const memberBoxes = new Map<string, Box>();
      for (const slot of node.querySelectorAll<HTMLElement>(
        "[data-slot], [data-member]",
      )) {
        const key = slot.dataset.slot ?? slot.dataset.member!;
        const bounds = slot.getBoundingClientRect();
        const x = bounds.left - left,
          y = bounds.top - top;
        memberBoxes.set(key, { x, y, width: bounds.width, height: bounds.height });
      }
      const size: CardSize = { width: Math.ceil(width), height: Math.ceil(height) };
      if (memberBoxes.size) size.memberBoxes = memberBoxes;
      const columns = node.style.getPropertyValue("--choice-columns");
      if (columns) size.columns = Number(columns);
      const first = sizes.get(id);
      if (first) first.shapes = [...(first.shapes ?? []), size];
      else sizes.set(id, size);
    }
    for (const [id, item] of graph.items) {
      if (isJoin(item)) sizes.set(id, { width: 54, height: 24 });
    }
    return sizes;
  } finally {
    svg.remove();
  }
}

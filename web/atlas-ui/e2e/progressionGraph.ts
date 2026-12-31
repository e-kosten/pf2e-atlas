import { expect, type Locator, type Page } from "@playwright/test";

export function graphCamera(canvas: Locator) {
  return canvas.locator(".x6-graph-svg-viewport").evaluate((drawing) => {
    const { a, e, f } = new DOMMatrix(drawing.getAttribute("transform") ?? undefined);
    return { zoom: a, x: e, y: f };
  });
}

export function graphCard(page: Page, name: string) {
  return page
    .locator("[data-graph-node]")
    .filter({ has: page.getByText(name, { exact: true }) })
    .or(
      page
        .locator("[data-slot] [data-graph-node]")
        .and(page.getByRole("button", { name, exact: true })),
    );
}

export async function openQuick(page: Page, owner?: string) {
  const panel = page.locator(".progression-graph__quick-panel:visible").last();
  const trigger = owner
    ? page.getByRole("button", { name: "Add connections for " + owner, exact: true })
    : page
        .locator(
          ".progression-graph__node[data-directions][data-selected], .progression-graph__slot[data-selected], .progression-graph__identity",
        )
        .locator(".progression-graph__quick:visible");
  if (
    !(await panel.isVisible()) ||
    (owner && (await trigger.getAttribute("aria-expanded")) !== "true")
  )
    await trigger.click();
  await expect(panel).toBeVisible();
  return panel;
}

export async function closeQuick(panel: Locator) {
  await panel.getByRole("button", { name: "Close connections" }).click();
  await expect(panel).toBeHidden();
}

export async function drawGraph(page: Page, name: string, owner?: string) {
  const panel = await openQuick(page, owner);
  await panel.getByRole("textbox").fill(name);
  const add = panel
    .locator(".progression-graph__next")
    .filter({ has: page.getByText(name, { exact: true }) });
  await add.click();
  await expect(add).toHaveCount(0);
  // Setup steps that return to the canvas explicitly finish quick-add.
  if (await panel.isVisible()) await closeQuick(panel);
}

export const detailsPanel = (page: Page) =>
  page.getByRole("complementary", { name: "Selected graph connection" });
export const confirmation = (page: Page) =>
  page.getByRole("alertdialog", { name: "Remove from graph" });

export async function quickEntry(page: Page, name: string) {
  const panel = await openQuick(page);
  await panel.getByRole("textbox").fill(name);
  return panel
    .locator(".progression-graph__quick-row")
    .filter({ has: page.getByText(name, { exact: true }) });
}

export async function expectNoQuickEntry(page: Page, name: string) {
  const row = await quickEntry(page, name);
  const panel = page.locator(".progression-graph__quick-panel:visible");
  await expect(
    panel.getByText("No matching connections", { exact: true }),
  ).toBeVisible();
  await expect(row).toHaveCount(0);
}

export async function closePicker(page: Page) {
  const close = page.getByRole("button", { name: "Close connections", exact: true });
  if (await close.isVisible()) {
    await close.click();
    await expect(close).toBeHidden();
  }
}

export async function connections(page: Page) {
  await closePicker(page);
  if (await detailsPanel(page).isVisible())
    await page
      .getByRole("button", { name: "Back to graph entry", exact: true })
      .click();
  const list = page.getByRole("dialog", { name: "Connections", exact: true });
  if (!(await list.isVisible()))
    await page
      .getByRole("button", { name: "Inspect connections", exact: true })
      .click();
  await expect(list).toBeVisible();
  return list;
}

export async function followPeer(page: Page, name: string) {
  const list = await connections(page);
  await list
    .getByRole("button", { name: "Follow " + name + " in graph", exact: true })
    .click();
  await expect(list).toBeHidden();
}

export async function expectPeer(page: Page, name: string) {
  const list = await connections(page);
  await expect(
    list.getByRole("button", { name: "Follow " + name + " in graph", exact: true }),
  ).toBeVisible();
  await list.press("Escape");
  await expect(list).toBeHidden();
}

export async function removePeer(page: Page, name: string) {
  const list = await connections(page);
  await list.getByRole("button", { name: "Details for " + name, exact: true }).click();
  const details = detailsPanel(page);
  await expect(list).toBeHidden();
  await details.getByRole("button", { name: /^Remove connection / }).click();
  // Ant can briefly hide the panel during positioning. Once observed,
  // wait for the button to become actionable even if the panel moves.
  const panel = confirmation(page);
  let needsConfirmation = false;
  await expect
    .poll(async () => {
      if (await details.isHidden()) return true;
      needsConfirmation = await panel.isVisible();
      return needsConfirmation;
    })
    .toBe(true);
  if (needsConfirmation) await panel.getByRole("button", { name: /^Remove/ }).click();
  await expect(details).toBeHidden();
}

export function exploreOpener(page: Page) {
  return page.locator('button[data-progression-path-trigger="pivot"]:visible');
}
export async function exploreMenu(page: Page) {
  await exploreOpener(page).click();
  return page.getByRole("menuitem", { name: "Explore from here", exact: true });
}
export async function exploreLink(page: Page) {
  return (await exploreMenu(page)).getByRole("link", { name: "Explore from here" });
}
export async function expectExplore(page: Page, href: string | RegExp) {
  const link = await exploreLink(page);
  await expect(link).toHaveAttribute("href", href);
  await link.press("Escape");
  await expect(link).toBeHidden();
}

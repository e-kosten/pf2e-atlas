import { expect, type Locator, type Page } from "@playwright/test";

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

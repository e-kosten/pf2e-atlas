import { test, expect } from "@playwright/test";
import {
  graphCard as card,
  drawGraph as draw,
  graphCamera,
  exploreLink,
  exploreOpener,
} from "./progressionGraph";
test("Fighter branch moves between real neighbors, searches across branches, and returns with edits", async ({
  page,
}, testInfo) => {
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const errors: Error[] = [];
  page.on("pageerror", (e) => errors.push(e));
  await page.goto(
    "/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4&view=graph",
  );
  const slot = "Class feat · Level 2",
    parry = "Dueling Parry",
    riposte = "Dueling Riposte";
  await draw(page, slot);
  await draw(page, parry, slot);
  await draw(page, "Lunge", slot);
  await draw(page, riposte, parry);
  await card(page, parry).click();
  await expect(button("Isolate branch")).toBeVisible();
  const canvas = page.locator(".progression-graph__canvas");
  await expect(button("Downstream 1")).toBeVisible();
  const before = await graphCamera(canvas);
  await button("Isolate branch").click();
  await expect(card(page, "Lunge")).toHaveCount(0);
  await expect(button("Show full graph")).toBeVisible();
  await expect(card(page, riposte)).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath("isolated.png") });
  await button("Downstream 1").click();
  await expect(card(page, riposte)).toHaveAttribute("aria-pressed", "true");
  await button("Previous view").click();
  await expect(card(page, parry)).toHaveAttribute("aria-pressed", "true");
  await button("Find in graph").click();
  const find = page.getByRole("textbox", { name: "Find drawn cards" });
  await find.fill("Lunge");
  await expect(page.getByText(/Outside this branch/)).toBeVisible();
  await find.press("Enter");
  await expect(card(page, "Lunge")).toHaveAttribute("aria-pressed", "true");
  await expect(card(page, parry)).toHaveCount(0);
  await button("Show full graph").click();
  await expect(card(page, parry)).toBeVisible();
  await expect.poll(() => graphCamera(canvas)).toEqual(before);
  await button("Previous view").click();
  await expect(card(page, parry)).toHaveCount(0);
  await expect(button("Show full graph")).toBeVisible();
  await button("Select cards to remove").click();
  await expect(button("Show full graph")).toBeDisabled();
  await expect(
    page.getByRole("checkbox", { name: "Select Dueling Parry for removal" }),
  ).toHaveCount(0);
  await page.getByRole("checkbox", { name: "Select " + slot + " for removal" }).check();
  const panel = page.getByRole("region", { name: "Remove cards" });
  await expect(panel).toContainText(/outside this branch.*2 cards and 2 connections/i);
  await panel.getByRole("button", { name: "Remove 4" }).click();
  await expect(card(page, slot)).toHaveCount(0);
  await expect(button("Show full graph")).toHaveCount(0);
  await button("Undo graph change").click();
  await expect(button("Show full graph")).toBeVisible();
  await expect(card(page, "Lunge")).toHaveAttribute("aria-pressed", "true");
  await expect(card(page, parry)).toHaveCount(0);
  await button("Show full graph").click();
  await card(page, slot).click();
  await button("Downstream 2").click();
  const chooser = page.getByRole("dialog", { name: "Downstream 2" });
  await chooser.getByRole("button", { name: /Dueling Parry/ }).click();
  await expect(card(page, parry)).toHaveAttribute("aria-pressed", "true");
  expect(errors).toEqual([]);
});

test("a clipped relationship jumps to the live card and a fullscreen pivot returns to its menu", async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1250, height: 885 });
  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await page.goto(
    "/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4&view=graph",
  );
  const slot = "Class feat · Level 2",
    parry = "Dueling Parry",
    riposte = "Dueling Riposte";
  await draw(page, slot);
  await draw(page, parry, slot);
  await draw(page, "Lunge", slot);
  await draw(page, riposte, parry);
  await card(page, parry).click();
  await button("Isolate branch").click();
  await expect(button("Show full graph")).toBeVisible();
  await button("Focus selected").click();
  for (let n = 0; n < 6; n++) await button("Zoom In").click();
  const bounds = (await page.locator(".progression-graph__viewport").boundingBox())!;
  const x = bounds.x + bounds.width * 0.25,
    y = bounds.y + 60;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + bounds.width * 0.35, y, { steps: 10 });
  await page.mouse.up();
  const cue = button("Dueling Riposte offscreen right");
  await expect(cue).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath("edge.png") });
  await cue.press("Enter");
  await expect(card(page, riposte)).toHaveAttribute("aria-pressed", "true");
  await expect(card(page, riposte)).toBeInViewport();
  await button("Open fullscreen graph").click();
  const fullscreen = page.getByRole("dialog", { name: "Progression graph" });
  await expect(fullscreen).toBeVisible();
  await expect(
    fullscreen.getByRole("button", { name: "Show full graph" }),
  ).toBeVisible();
  const original = page.url();
  await (await exploreLink(page)).press("Enter");
  await expect(page).not.toHaveURL(original);
  await page.goBack();
  await expect(fullscreen).toBeVisible();
  await expect(button("Show full graph")).toBeVisible();
  await expect(exploreOpener(page)).toBeFocused();
});

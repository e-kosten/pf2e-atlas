import { recordUrl, readUrl } from "./readingUrl";
import { expect, test } from "@playwright/test";
import { encodeFilterUrl, decodeFilterUrl } from "../src/shared/filters/filterUrl";

const creatureKey = "stolen-fate-bestiary:5jXQKIwhlOfs9F6e";
const hazardKey = "pfs-season-3-bestiary:wun5VzDIMSZCVLuI";

test("Wraith ability prose shares the creature Notes width in a wide reader", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1800, height: 960 });
  await page.goto("/search/records/pathfinder-monster-core:Gu0cJHGwPd547OtC?q=Wraith");
  const notes = page.locator(".creature-reference__prose .prepared-content").first();
  const ability = page
    .locator(".embedded-ability-reading__entry .prepared-content")
    .filter({ hasText: "Lifesense allows a monster" });
  await expect(ability).toBeVisible();
  const width = await notes.evaluate((node) => node.getBoundingClientRect().width);
  expect(
    await ability.evaluate((node) => node.getBoundingClientRect().width),
  ).toBeCloseTo(width, 0);
  expect(
    await page.locator(".reference-reader").evaluate((node) => node.clientWidth),
  ).toBeGreaterThan(width);
});

test("journal page widens only when its outline fits beside the text", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await page.goto(
    recordUrl({
      record_key: "journals:S55aqwWIzpQRFhcq",
      embedded_path: [
        { collection: "/pages", identity: { Stable: "09Jpj4cCKYClyAE7" } },
      ],
      field: null,
      passage: null,
      source_fingerprint: null,
    }),
  );
  const contents = page.locator(".document-reading--outlined > .prepared-content");
  const outline = page.getByRole("navigation", { name: "On this page" });
  await expect(outline).toBeVisible();
  expect((await outline.boundingBox())!.x).toBeGreaterThan(
    (await contents.boundingBox())!.x,
  );
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "20px";
  });
  const resized = await contents.evaluate((node) => {
    const frame = node.closest<HTMLElement>(".record-view__pane--document")!;
    const outline = node.parentElement!.querySelector(".document-outline")!;
    const ruler = document.createElement("span");
    ruler.style.cssText = "position:absolute; inline-size:var(--document-measure)";
    node.append(ruler);
    const measure = ruler.getBoundingClientRect().width;
    ruler.remove();
    const style = getComputedStyle(frame);
    const innerWidth =
      frame.clientWidth -
      parseFloat(style.paddingLeft) -
      parseFloat(style.paddingRight);
    const { top, width } = node.getBoundingClientRect();
    return {
      outlineBottom: outline.getBoundingClientRect().bottom,
      top,
      width,
      measure,
      innerWidth,
    };
  });
  expect(resized.top).toBeGreaterThanOrEqual(resized.outlineBottom - 1);
  expect(resized.width).toBeLessThanOrEqual(resized.measure + 1);
  // clientWidth rounds to a whole CSS pixel.
  expect(Math.abs(resized.innerWidth - resized.width)).toBeLessThanOrEqual(1);
});

test("an outlined archetype journal starts at its final document width", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1000 });
  await page.goto("/characters/progression?browse=archetypes");
  const href = await page
    .getByRole("link", { name: "Read Medic archetype rules", exact: true })
    .getAttribute("href");
  expect(href).toBeTruthy();

  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/detail", async (route) => {
    await release.promise;
    await route.continue();
  });

  await page.addInitScript(() => {
    const widths: number[] = [];
    Object.assign(window, { journalDocumentWidths: widths });
    const started = performance.now();
    function frame() {
      const pane = document.querySelector(".record-view__pane--document");
      if (pane) widths.push(Math.round(pane.getBoundingClientRect().width));
      if (performance.now() - started < 10_000) requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  });
  try {
    await page.goto(href!, { waitUntil: "domcontentloaded" });
    await expect(page.getByRole("status", { name: "Loading record…" })).toBeVisible();
    await expect(page.locator(".record-view__pane--document")).toHaveCount(0);
  } finally {
    release.resolve();
  }

  const outline = page.getByRole("navigation", { name: "On this page" });
  await expect(outline).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() => {
        const widths = (window as Window & { journalDocumentWidths: number[] })
          .journalDocumentWidths;
        return (
          widths.length >= 2 &&
          widths[0] > 900 &&
          Math.max(...widths) - Math.min(...widths) <= 1
        );
      }),
    )
    .toBe(true);
});

test("Claim Corpse names effect choices across separate paragraphs", async ({
  page,
}) => {
  await page.goto("/records/abomination-vaults-bestiary:HBRz8BVLVN9u9Odp");
  const ability = page
    .locator(".embedded-ability-reading__entry")
    .filter({ has: page.getByRole("heading", { name: /^Claim Corpse\b/ }) });
  for (const variant of ["Fleshy", "Skeletal"]) {
    const name = `Claim Corpse - ${variant}`;
    const link = ability.getByRole("link", {
      name: `Effect: ${name}`,
      exact: true,
    });
    await expect(link).toHaveText(`Effect: ${name}`);
    await expect(link).toHaveAttribute("href", /\/records\//);
    await link.click();
    const preview = page.getByRole("dialog", { name: `Effect: ${name}`, exact: true });
    await expect(preview).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(link).toBeFocused();
  }
});

test("creature lore precedes mechanics and selected casting retains local membership", async ({
  page,
}) => {
  await page.goto("/records/" + encodeURIComponent(creatureKey));
  const lore = page.locator(".record-reference__flavor");
  await expect(lore).toContainText("harrowkin");
  const strikes = page.getByRole("heading", { name: "Strikes", exact: true });
  await expect(strikes).toBeVisible();
  const flavorBox = await lore.boundingBox();
  const strikesBox = await strikes.boundingBox();
  expect(flavorBox!.y).toBeLessThan(strikesBox!.y);

  const selection = {
    record_key: creatureKey,
    embedded_path: [{ collection: "/items", identity: { Stable: "aLhWdKoUI0wcntZE" } }],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
  await page.goto(recordUrl(selection));
  await expect(
    page.getByRole("heading", { name: "Occult Innate Spells", exact: true }),
  ).toBeVisible();
  await expect(page.getByText("Ghost Sound", { exact: true })).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Return to Fabled Harrowkin" }),
  ).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Description", exact: true }),
  ).toHaveCount(0);
});

test("hazard ability reads inline and returns to its exact parent reading position", async ({
  page,
}) => {
  const path = "/records/" + hazardKey;
  await page.goto(path);
  await expect(page.getByRole("heading", { name: "Waking Nightmare" })).toBeVisible();
  const ability = page
    .locator(".embedded-ability-reading__entry")
    .filter({ has: page.getByRole("heading", { name: /^Seize\b/ }) });
  const content = ability.locator(".prepared-content");
  await expect(content).toContainText("Trigger");
  await expect(content).toContainText("Effect");
  expect(new URL(page.url()).pathname).toBe("/records/" + hazardKey);
  await expect(
    ability
      .getByRole("heading", { name: /^Seize\b/ })
      .locator("[data-atlas-action-glyph]"),
  ).toHaveCount(1);
  const fullPage = ability.getByRole("link", {
    name: "Seize",
    exact: true,
  });
  const target = new URL((await fullPage.getAttribute("href"))!, page.url());
  expect(target.pathname).toBe("/records/" + hazardKey);
  const selection = readUrl(target)!;
  expect(selection.record_key).toBe(hazardKey);
  expect(selection.embedded_path).toEqual([
    { collection: "/items", identity: { Stable: "9awhcUUChblK5dxi" } },
  ]);
  await fullPage.click();
  const preview = page.getByRole("dialog", { name: "Seize reaction", exact: true });
  await expect(preview).toBeVisible();
  expect(new URL(page.url()).pathname).toBe(path);
  const openPage = preview.getByRole("link", {
    name: "Open reference full page",
    exact: true,
  });
  expect(readUrl(new URL((await openPage.getAttribute("href"))!, page.url()))).toEqual(
    selection,
  );
  await openPage.click();
  await expect(page.getByRole("heading", { name: /^Seize\b/ })).toBeVisible();
  await expect(page).toHaveURL(target.href);
  const owner = page.getByRole("link", { name: "Return to Waking Nightmare" });
  const parentUrl = new URL((await owner.getAttribute("href"))!, page.url());
  expect(readUrl(parentUrl, "focus")!.embedded_path).toEqual(selection.embedded_path);
  expect(parentUrl.searchParams.has("at")).toBe(false);
  await owner.click();
  await expect(page.getByRole("heading", { name: "Waking Nightmare" })).toBeVisible();
  await expect(page.getByRole("heading", { name: /^Seize\b/ })).toBeFocused();
  await page.goBack();
  await expect(page.getByRole("heading", { name: /^Seize\b/ })).toBeVisible();
  await page.goForward();
  await expect(page.getByRole("heading", { name: /^Seize\b/ })).toBeFocused();
});

test("GM Core Hidden Pit is available in the preview through normal search", async ({
  page,
}) => {
  await page.goto("/search?q=hidden%20pit");
  const result = page.locator('[data-record-key="hazards:BHq5wpQU8hQEke8D"]');
  await expect(result).toBeVisible();
  await expect(result).toContainText("Hidden Pit");
  await result.click();
  await expect(
    page.getByRole("heading", { name: "Hidden Pit", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: /^Pitfall\b/ })).toBeVisible();
});

test("owned reference return retains Similar, canonical filters, selected result and native landing", async ({
  page,
  context,
}) => {
  const filter = {
    kind: "in" as const,
    clause_id: "hazard-kind",
    field: "kind",
    values: ["hazard"],
  };
  const params = new URLSearchParams({
    similar: "pathfinder-bestiary:LHHgGSs0ELCR4CYK",
    filter: encodeFilterUrl(filter),
  });
  await page.goto("/search/records/" + hazardKey + "?" + params.toString());
  const permalink = page.getByRole("link", {
    name: "Seize",
    exact: true,
  });
  await expect(permalink).toBeVisible();
  const selectedHref = await permalink.getAttribute("href");
  await permalink.click();
  const preview = page.getByRole("dialog", { name: "Seize reaction", exact: true });
  await expect(preview).toBeVisible();
  await preview
    .getByRole("link", { name: "Open reference full page", exact: true })
    .click();
  await expect(page.getByRole("heading", { name: /^Seize\b/ })).toBeVisible();
  const owner = page.getByRole("link", { name: "Return to Waking Nightmare" });
  const href = (await owner.getAttribute("href"))!;
  const target = new URL(href, page.url());
  expect(target.pathname).toBe("/search/records/" + hazardKey);
  expect(target.searchParams.get("similar")).toBe(params.get("similar"));
  expect(decodeFilterUrl(target.searchParams.get("filter")!)).toMatchObject({
    kind: "in",
    field: filter.field,
    values: filter.values,
  });
  expect(target.searchParams.has("at")).toBe(false);
  expect(readUrl(target, "focus")!.embedded_path).toEqual(
    readUrl(new URL(selectedHref!, page.url()))!.embedded_path,
  );
  // The href is complete for browser-native new-tab navigation, independent of history state.
  const other = await context.newPage();
  await other.goto(target.href);
  await expect(other.getByRole("heading", { name: /^Seize\b/ })).toBeFocused();
  await expect(other.getByRole("heading", { name: /^Seize\b/ })).toHaveClass(
    /reference-landing-highlight/,
  );
  await other.close();
  await owner.click();
  const restoredTarget = page.getByRole("heading", { name: /^Seize\b/ });
  await expect(restoredTarget).toBeInViewport();
  await expect(restoredTarget).toHaveClass(/reference-landing-highlight/);
  await expect
    .poll(() =>
      restoredTarget.evaluate((heading) => heading.contains(document.activeElement)),
    )
    .toBe(true);
  await expect(
    page
      .locator(".reference-search-entry--similar")
      .getByRole("link", { name: "Ghoul", exact: true }),
  ).toHaveAttribute("href", "/records/pathfinder-bestiary:LHHgGSs0ELCR4CYK");
});

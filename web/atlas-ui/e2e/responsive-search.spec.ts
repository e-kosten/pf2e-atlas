import { readUrl } from "./readingUrl";
import { expect, test } from "@playwright/test";
import { decodeFilterUrl, encodeFilterUrl } from "../src/shared/filters/filterUrl";

test("Sort rules and seeded Random remain usable at 390px", async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 390, height: 1000 });
  await page.goto(
    "/search?filter=" +
      encodeURIComponent(
        encodeFilterUrl({ kind: "in", field: "kind", values: ["creature"] }),
      ),
  );
  await expect(page.locator("[data-record-key]").first()).toBeVisible();
  await page.getByRole("button", { name: /^Sort:/ }).click();
  const dialog = page.getByRole("dialog", { name: "Sort results" });
  const choose = async (name: string, option: string) => {
    await dialog.getByRole("combobox", { name, exact: true }).click();
    await page
      .getByText(option, { exact: true })
      .filter({ visible: true })
      .last()
      .click();
  };
  await choose("Sort field 1", "Level / Rank");
  await choose("Sort direction 1", "High to low");
  await dialog.getByRole("button", { name: "Add another sort", exact: true }).click();
  await choose("Sort field 2", "Unit price");
  await dialog.getByRole("button", { name: "Move sort rule 2 up" }).click();
  await expect(page).toHaveURL(
    (url) => url.searchParams.getAll("sort").join(",") === "unit_price_asc,level_desc",
  );
  const bounds = await dialog.boundingBox();
  expect(bounds).not.toBeNull();
  expect(bounds!.x).toBeGreaterThanOrEqual(0);
  expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(390);
  expect(bounds!.y).toBeGreaterThanOrEqual(0);
  expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(1000);
  await choose("Sort mode", "Random");
  const seed = dialog.getByRole("textbox", { name: "Random seed" });
  await expect(seed).toHaveValue(/^\d+$/);
  const original = new URL(page.url()).searchParams.get("seed");
  await seed.fill(original === "0" ? "1" : "0");
  await seed.press("Escape");
  await expect(dialog).not.toBeVisible();
  await expect(
    page.getByRole("button", { name: "Sort: Random", exact: true }),
  ).toBeFocused();
  expect(new URL(page.url()).searchParams.get("seed")).toBe(original);
  await page.getByRole("button", { name: "Sort: Random", exact: true }).click();
  await expect(seed).toHaveValue(original!);
  await seed.fill("0");
  expect(new URL(page.url()).searchParams.get("seed")).toBe(original);
  await seed.press("Enter");
  await expect(page).toHaveURL((url) => url.searchParams.get("seed") === "0");
  await context.grantPermissions(["clipboard-read", "clipboard-write"], {
    origin: new URL(page.url()).origin,
  });
  const copy = dialog.getByRole("button", { name: "Copy seed", exact: true });
  await copy.click();
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe("0");
  await expect(
    page.getByText("Copied", { exact: true }).filter({ visible: true }),
  ).toBeVisible();
  await seed.fill("43");
  await copy.click();
  await expect(page).toHaveURL((url) => url.searchParams.get("seed") === "43");
  await expect
    .poll(() => page.evaluate(() => navigator.clipboard.readText()))
    .toBe("43");
  await seed.fill("0");
  await seed.press("Enter");
  const shuffle = dialog.getByRole("button", { name: "Shuffle", exact: true });
  const seedBounds = await dialog.locator(".result-sort__seed-input").boundingBox();
  const shuffleBounds = await shuffle.boundingBox();
  expect(seedBounds).not.toBeNull();
  expect(shuffleBounds).not.toBeNull();
  expect(Math.abs(seedBounds!.y - shuffleBounds!.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(seedBounds!.height - shuffleBounds!.height)).toBeLessThanOrEqual(1);
  const copyBounds = await dialog
    .getByRole("button", { name: "Copy seed", exact: true })
    .boundingBox();
  expect(copyBounds).not.toBeNull();
  expect(copyBounds!.x).toBeGreaterThanOrEqual(seedBounds!.x + seedBounds!.width / 2);
  expect(copyBounds!.x + copyBounds!.width).toBeLessThanOrEqual(
    seedBounds!.x + seedBounds!.width,
  );
  expect(copyBounds!.y).toBeGreaterThanOrEqual(seedBounds!.y);
  expect(copyBounds!.y + copyBounds!.height).toBeLessThanOrEqual(
    seedBounds!.y + seedBounds!.height,
  );
  expect(seedBounds!.x + seedBounds!.width).toBeLessThanOrEqual(shuffleBounds!.x);
  expect(shuffleBounds!.x + shuffleBounds!.width).toBeLessThanOrEqual(390);
  await shuffle.click();
  await expect(page).toHaveURL(
    (url) =>
      url.searchParams.get("sort") === "random" &&
      /^[1-9]\d*$/.test(url.searchParams.get("seed") ?? ""),
  );
  const shuffled = new URL(page.url()).searchParams.get("seed");
  await page.reload();
  await expect(
    page.getByRole("button", { name: "Sort: Random", exact: true }),
  ).toBeVisible();
  expect(new URL(page.url()).searchParams.get("seed")).toBe(shuffled);
});

for (const width of [390, 320]) {
  test(`sorting and complete page navigation fit within the result pane at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 1000 });
    await page.goto(
      "/search?sort=unit_price_asc&filter=" +
        encodeURIComponent(
          encodeFilterUrl({
            kind: "in",
            clause_id: "kind",
            field: "kind",
            values: ["creature"],
          }),
        ),
    );
    const results = page.getByRole("region", { name: "Search results", exact: true });
    await expect(results.locator("[data-record-key]").first()).toBeVisible();
    const pane = await results.boundingBox();
    expect(pane).not.toBeNull();
    // Check actual control shells against the pane, not just document overflow.
    const shells = results.locator(".pager > *");
    await expect(shells.first()).toBeVisible();
    for (const control of await shells.all()) {
      const box = await control.boundingBox();
      expect(box).not.toBeNull();
      expect(box!.x).toBeGreaterThanOrEqual(pane!.x);
      expect(box!.x + box!.width).toBeLessThanOrEqual(pane!.x + pane!.width);
    }
    const navigation = results.getByRole("group", { name: "Result pages" });
    if (width === 390) {
      const count = await results.locator(".result-pane-header > span").boundingBox();
      const pages = await navigation.boundingBox();
      const sort = await results.getByRole("button", { name: /^Sort:/ }).boundingBox();
      const size = await results
        .getByRole("combobox", { name: "Records per page" })
        .boundingBox();
      expect(count!.y + count!.height / 2).toBeCloseTo(pages!.y + pages!.height / 2, 0);
      expect(sort!.y).toBeGreaterThan(pages!.y + pages!.height);
      expect(size!.y + size!.height / 2).toBeCloseTo(sort!.y + sort!.height / 2, 0);
    }
    const previous = await navigation
      .getByRole("button", { name: "Previous page" })
      .boundingBox();
    const next = await navigation
      .getByRole("button", { name: "Next page" })
      .boundingBox();
    expect(previous).not.toBeNull();
    expect(next).not.toBeNull();
    expect(Math.abs(previous!.y - next!.y)).toBeLessThanOrEqual(1);
    if (width === 390) {
      const current = navigation.getByRole("textbox", { name: "Current page" });
      await current.fill("2");
      await page.setViewportSize({ width: 768, height: 1000 });
      await expect(current).toBeFocused();
      await expect(current).toHaveValue("2");
      await page.setViewportSize({ width, height: 1000 });
      await expect(current).toBeFocused();
      await current.press("Escape");
    }
    await navigation.getByRole("button", { name: "Next page" }).click();
    await expect(navigation.getByRole("textbox", { name: "Current page" })).toHaveValue(
      "2",
    );
    await expect(results.locator("[data-record-key]").first()).toBeVisible();
  });
}

// These checks use the caller's real source artifact and application service.
for (const width of [1440, 1100, 390]) {
  for (const similar of [false, true]) {
    test(`${similar ? "Similar" : "browse"} uses a usable result browser at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 1000 });
      await page.goto(
        similar
          ? "/search?similar=equipment-srd%3A7jolv0cuttvjI1JD"
          : "/search?filter=" +
              encodeURIComponent(
                encodeFilterUrl({
                  kind: "in",
                  clause_id: "kind",
                  field: "kind",
                  values: ["creature"],
                }),
              ),
      );
      const results = page.getByRole("region", { name: "Search results", exact: true });
      const row = page.locator("[data-record-key]").first();
      await expect(row).toBeVisible();
      const search = similar
        ? page.locator(".reference-search-entry--similar")
        : page.getByRole("combobox", { name: "Search records", exact: true });
      await expect(search).toBeVisible();
      const entry = page.locator(
        ".filter-controls__search-row > :is(.reference-search-entry, .reference-search-entry--similar)",
      );
      const inputBox = await entry.boundingBox();
      expect(inputBox).not.toBeNull();
      const settingsBox = await page
        .getByRole("button", { name: "Search settings", exact: true })
        .boundingBox();
      expect(settingsBox).not.toBeNull();
      expect(inputBox!.height).toBeGreaterThanOrEqual(settingsBox!.height);
      const filters = page.getByRole("button", {
        name: /^Filters(?: \(\d+\))?$/,
        expanded: false,
      });
      if (await filters.isVisible()) await filters.click();
      const primaryControls = page.locator(
        ".search-model-select, .filter-toolbar .common-choice-trigger, .filter-panel-actions button",
      );
      await expect(primaryControls.first()).toBeVisible();
      for (const control of await primaryControls.all()) {
        const controlBox = await control.boundingBox();
        expect(controlBox).not.toBeNull();
        expect(Math.abs(controlBox!.height - settingsBox!.height)).toBeLessThanOrEqual(
          1,
        );
      }
      const coverage = page.locator(".result-pane-header > span").first();
      await expect(coverage).toHaveText(similar ? /Top matches/ : /\d[\d,]* records/);
      if (similar) {
        const seed = search.getByRole("link", {
          name: "Wovenwood Shield (Minor)",
          exact: true,
        });
        await expect(seed).toHaveAttribute(
          "href",
          "/records/equipment-srd:7jolv0cuttvjI1JD",
        );
        await seed.focus();
        await expect(seed).toBeFocused();
      }
      for (const control of [
        page.getByRole("combobox", { name: "Records per page" }),
        page.getByRole("textbox", { name: "Current page" }),
        page.getByRole("button", { name: "Next page" }),
      ]) {
        const box = await control.boundingBox();
        expect(box).not.toBeNull();
        expect(box!.x).toBeGreaterThanOrEqual(0);
        expect(box!.x + box!.width).toBeLessThanOrEqual(width);
      }
      await row.click();
      const reader = page.getByRole("region", { name: "Record preview", exact: true });
      await expect(reader.locator(".record-reference__title")).toBeVisible();
      const box = await reader.boundingBox();
      expect(box!.width).toBeGreaterThan(width === 390 ? 340 : 600);
      if (width === 390) {
        await expect(search).toBeHidden();
        await reader.getByRole("button", { name: "Results", exact: true }).click();
        await expect(row).toBeFocused();
        await expect(row).toHaveAttribute("aria-current", "true");
        const selectedUrl = new URL(page.url());
        await row.press("Enter");
        await expect(
          reader.getByRole("button", { name: "Clear selection" }),
        ).toHaveCount(0);
        await reader.getByRole("button", { name: "Results", exact: true }).click();
        const selected = results.locator(".reference-result--selected");
        await selected.getByRole("button", { name: "Clear selection" }).press("Enter");
        await expect(page).toHaveURL(
          (url) => url.pathname === "/search" && url.search === selectedUrl.search,
        );
        await expect(row).toBeFocused();
        await expect(row).not.toHaveAttribute("aria-current", "true");
      } else {
        const resultBox = await results.boundingBox();
        expect(box!.x).toBeGreaterThanOrEqual(resultBox!.x + resultBox!.width);
      }
      expect(
        await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
      ).toBe(true);
      if (similar) {
        const geometry = async () =>
          Promise.all([
            entry.boundingBox(),
            page
              .getByRole("button", { name: "Search settings", exact: true })
              .boundingBox(),
          ]);
        const before = await geometry();
        await page.getByRole("button", { name: "Clear similar criterion" }).click();
        const normalSearch = page.getByRole("combobox", { name: "Search records" });
        await expect(normalSearch).toBeFocused();
        await expect(normalSearch).toHaveValue("");
        await expect(page.locator(".reference-search-entry--similar")).toHaveCount(0);
        expect(new URL(page.url()).searchParams.has("similar")).toBe(false);
        const after = await geometry();
        if (width === 390) {
          // The collapsible toolbar wraps settings and Filters under both entries.
          for (const [entry, settings] of [before, after]) {
            expect(settings!.y).toBeGreaterThanOrEqual(entry!.y + entry!.height);
            expect(settings!.x).toBe(entry!.x);
            expect(entry!.x + entry!.width).toBeLessThanOrEqual(width);
          }
          expect(after[0]!.x).toBe(before[0]!.x);
          expect(after[1]!.width).toBe(before[1]!.width);
        } else {
          for (let index = 0; index < before.length; index++) {
            for (const dimension of ["x", "width"] as const) {
              expect(
                Math.abs(before[index]![dimension] - after[index]![dimension]),
              ).toBeLessThanOrEqual(1);
            }
          }
        }
        expect(after[0]!.y).toBe(before[0]!.y);
        expect(after[0]!.height).toBe(settingsBox!.height);
        expect(after[1]!.height).toBe(before[1]!.height);
      }
    });
  }
}

test("Back keeps page, selected result and nonzero list/reader positions", async ({
  page,
}) => {
  await page.goto("/search?q=fire&mode=text_search");
  await page.locator("[data-record-key]").first().waitFor();
  await page.getByRole("button", { name: "Next page", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Current page" })).toHaveValue("2");
  await expect(page.locator(".reference-results__scroll")).toHaveAttribute(
    "aria-busy",
    "false",
  );
  const row = page.locator("[data-record-key]").nth(4);
  await row.click();
  await expect(
    page.locator(".reference-reader__scroll .record-reference__title"),
  ).toBeVisible();
  const listPosition = await page
    .locator(".reference-results__scroll")
    .evaluate(async (node) => {
      await new Promise<void>((resolve) => {
        node.addEventListener("scrollend", () => resolve(), { once: true });
        node.scrollBy({ top: 200, behavior: "smooth" });
      });
      return node.scrollTop;
    });
  expect(listPosition).toBeGreaterThan(0);
  const selected = await row.getAttribute("data-record-key");
  await page.getByRole("link", { name: "Open full page", exact: true }).click();
  await expect(page).toHaveURL((url) => url.pathname.startsWith("/records/"));
  await page.goBack();
  await expect(page.getByRole("textbox", { name: "Current page" })).toHaveValue("2");
  await expect(page.locator("[data-record-key][aria-current=true]")).toHaveAttribute(
    "data-record-key",
    selected!,
  );
  await expect
    .poll(() => page.locator(".reference-results__scroll").evaluate((e) => e.scrollTop))
    .toBe(listPosition);
  // Use a long creature reader to establish actual nonzero reader continuity.
  const search = page.getByRole("combobox", { name: "Search records", exact: true });
  await search.fill("Imeckus Stroon");
  await search.press("Enter");
  await expect(page.getByRole("textbox", { name: "Current page" })).toHaveValue("1");
  await expect(page.locator(".reference-results__scroll")).toHaveAttribute(
    "aria-busy",
    "false",
  );
  await page.locator("[data-record-key]").filter({ hasText: "Imeckus Stroon" }).click();
  await expect(
    page.getByRole("heading", { name: "Imeckus Stroon", exact: true }),
  ).toBeVisible();
  const scroll = page.locator(".reference-reader__scroll");
  // The full-page link scrolls with the title. A pointer click would have
  // to scroll back to the top first, replacing the bookmark we want to test.
  const fullPage = page.getByRole("link", { name: "Open full page", exact: true });
  await fullPage.focus();
  const readerPosition = await scroll.evaluate(async (node) => {
    await new Promise<void>((resolve) => {
      node.addEventListener("scrollend", () => resolve(), { once: true });
      node.scrollTo({ top: 400, behavior: "smooth" });
    });
    return node.scrollTop;
  });
  expect(readerPosition).toBeGreaterThan(0);
  await expect(fullPage).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname.startsWith("/records/"));
  await page.goBack();
  await expect.poll(() => scroll.evaluate((e) => e.scrollTop)).toBe(readerPosition);
  // Back remounts the browser without its original preview-trigger ref.
  await page.setViewportSize({ width: 390, height: 1000 });
  await page.getByRole("button", { name: "Results", exact: true }).click();
  await expect(page.locator('[data-record-key][aria-current="true"]')).toBeFocused();
});

test("reader matches keep result rows stable and navigate without scrolling app chrome", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      "atlas.search.preferences.v1",
      JSON.stringify({ version: 1, matchDisplay: "sections" }),
    ),
  );
  await page.goto("/search?q=%22Firewyrm%22%20fire&search_profile=bge-base");
  const row = page.locator(".reference-result").filter({
    has: page.locator('[data-record-key="pathfinder-monster-core:MX2cLbODuo4gECPJ"]'),
  });
  await expect(row).toBeVisible();
  // Offscreen rows use an estimated intrinsic height until actionability renders them.
  await row.locator("[data-record-key]").click({ trial: true });
  const before = await row.boundingBox();
  await row.locator("[data-record-key]").click();
  const preview = page.getByRole("region", { name: "Record preview", exact: true });
  const matches = preview.getByRole("region", { name: "Search matches", exact: true });
  await expect(
    matches.getByRole("link", { name: "Breath Fire", exact: true }),
  ).toHaveCount(1);
  await expect(page.getByRole("button", { name: /matches in/ })).toHaveCount(0);
  expect((await row.boundingBox())!.height).toBe(before!.height);
  await expect
    .poll(() => page.locator(".reference-reader__scroll").evaluate((e) => e.scrollTop))
    .toBe(0);
  await matches.getByRole("link", { name: "Breath Fire", exact: true }).click();
  await expect(preview.getByRole("heading", { name: /^Breath Fire/ })).toBeVisible();
  await expect(page.locator(".reference-landing-highlight")).toContainText(
    "The firewyrm breathes",
  );
  await expect(page.locator("[data-atlas-passage-target]")).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await page.getByRole("button", { name: "Return to selection", exact: true }).click();
  await expect(matches).toBeVisible();
});

test("structured match previews stay bounded and readable at desktop and phone widths", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      "atlas.search.preferences.v1",
      JSON.stringify({ version: 1, matchDisplay: "sections" }),
    ),
  );
  await page.goto(
    "/search/records/sky-kings-tomb-bestiary:RVdRHveFJmeCscI6?search_profile=bge-base&q=wriggly+bug",
  );
  const matches = page.getByRole("region", { name: "Search matches", exact: true });
  const excerpts = matches.locator(".reader-match-context__sections .match-preview");
  await expect(matches.getByRole("link")).toHaveText([
    "Clumsy Leap",
    "Brood Variance",
    "Improved Grab",
  ]);
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 1000 });
    await expect(excerpts).toHaveCount(3);
    for (const excerpt of await excerpts.all()) {
      await expect(excerpt).toBeVisible();
      // The service bounds structured previews by Unicode characters.
      const text = (await excerpt.textContent())!;
      expect(text).toMatch(/…$/);
      expect([...text].length).toBeGreaterThan(100);
      expect([...text].length).toBeLessThanOrEqual(241);
      expect(
        await excerpt.evaluate(
          (e) => e.scrollHeight <= e.clientHeight && e.scrollWidth <= e.clientWidth,
        ),
      ).toBe(true);
    }
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - innerWidth),
    ).toBe(0);
  }
  await matches.getByRole("link", { name: "Brood Variance", exact: true }).click();
  const section = page.locator("[data-atlas-passage-target]");
  await expect(section).toHaveText("Brood Variance");
  await expect(section).toBeInViewport();
  await expect(section).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(0);
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    const controls = page
      .locator(".reference-reader__header")
      .locator("button:visible, a:visible");
    const boxes = await controls.evaluateAll((elements) =>
      elements.map((element) => {
        const { x, y, width, height } = element.getBoundingClientRect();
        return { x, y, width, height };
      }),
    );
    expect(boxes.length).toBeGreaterThan(1);
    for (const [index, box] of boxes.entries()) {
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      for (const other of boxes.slice(index + 1)) {
        const overlapX =
          Math.min(box.x + box.width, other.x + other.width) - Math.max(box.x, other.x);
        const overlapY =
          Math.min(box.y + box.height, other.y + other.height) -
          Math.max(box.y, other.y);
        expect(overlapX > 0.5 && overlapY > 0.5).toBe(false);
      }
    }
  }
  await page.getByRole("button", { name: "Return to selection", exact: true }).click();
  await matches.getByRole("link", { name: "Clumsy Leap", exact: true }).click();
  await expect(page.getByRole("heading", { name: /^Clumsy Leap/ })).toBeVisible();
  await expect(page.locator(".record-reference__content")).toContainText(
    "The cave worm flings its body",
  );
});

test("relationship scope stays tappable within a phone viewport and preserves exact selection", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
    colorScheme: "dark",
  });
  const page = await context.newPage();
  try {
    const constraint = {
      direction: "incoming" as const,
      selection: {
        record_key: "conditionitems:dfCMdR4wnpbYNTix",
        embedded_path: [],
        field: null,
        passage: null,
        source_fingerprint: null,
      },
      include_contents: true,
    };
    await page.goto(
      "/search?filter=" +
        encodeURIComponent(
          encodeFilterUrl({ kind: "relationship", relationship: constraint }),
        ),
    );
    const criterion = page.getByRole("group", { name: "Relationship filter" });
    await expect(criterion).toContainText("Stunned");
    const trigger = criterion.getByRole("button", { name: /Links to Stunned/ });
    await expect(trigger).toHaveText("Links to Stunned");
    await trigger.tap();
    const picker = page.getByRole("dialog", { name: "Edit link condition" });
    const results = picker.getByRole("button", { name: "Results", exact: true });
    await results.tap();
    const scope = picker
      .locator(".ant-select")
      .filter({ has: page.getByRole("combobox", { name: "Link filter scope" }) });
    await expect(scope).toContainText("Whole entry");
    await scope.tap();
    const menu = page.locator(".ant-select-dropdown:visible");
    const main = menu.getByText("Main entry only", { exact: true });
    const whole = menu.getByText("Whole entry", { exact: true });
    for (const control of [picker, scope, menu, main, whole]) {
      await expect(control).toBeVisible();
      const box = await control.boundingBox();
      expect(box).not.toBeNull();
      expect(box!.x).toBeGreaterThanOrEqual(0);
      expect(box!.y).toBeGreaterThanOrEqual(0);
      expect(box!.x + box!.width).toBeLessThanOrEqual(390);
      expect(box!.y + box!.height).toBeLessThanOrEqual(844);
    }
    await main.tap();
    const search = picker.getByRole("searchbox", { name: "Search records" });
    await search.fill("Stunned");
    await search.press("Enter");
    await picker
      .locator(`[data-record-key="${constraint.selection.record_key}"]`)
      .tap();
    await picker.getByRole("button", { name: "Apply", exact: true }).tap();
    await expect(picker).toBeHidden();
    await expect(trigger).toHaveAccessibleName("Links to Stunned; Main entry only");
    await expect(trigger).toBeFocused();
    const restored = decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!);
    expect(restored.kind).toBe("relationship");
    if (restored.kind !== "relationship")
      throw new Error("Expected a relationship filter");
    expect(restored.relationship).toEqual({ ...constraint, include_contents: false });
    await trigger.tap();
    await results.tap();
    await expect(scope).toContainText("Main entry only");
    await page.keyboard.press("Escape");
    await expect(picker).toBeHidden();
    await expect(trigger).toBeFocused();
    await trigger.tap();
    await picker.getByRole("link", { name: "Open full page", exact: true }).tap();
    await expect(page).toHaveURL(
      (url) =>
        decodeURIComponent(url.pathname) === "/records/conditionitems:dfCMdR4wnpbYNTix",
    );
    expect(readUrl(new URL(page.url()))).toEqual(constraint.selection);
    await expect(
      page.getByRole("heading", { name: "Stunned", exact: true }),
    ).toBeVisible();
  } finally {
    await context.close();
  }
});

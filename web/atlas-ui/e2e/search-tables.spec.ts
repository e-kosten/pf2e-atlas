import { expect, test, type Locator, type Page, type Request } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

function tableSearch(kind: string[], extra = "") {
  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: kind });
  return `/search?filter=${encodeURIComponent(filter)}${extra}`;
}

test("transfers the selected spell to the drawer and preserves the ranked page", async ({
  page,
}) => {
  const rankings: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/api/search/page")
      rankings.push(request.url());
  });
  await page.goto(tableSearch(["all_spells"], "&sort=random&seed=43&page=2"));
  const results = page.getByRole("region", { name: "Search results" });
  const links = results.locator("[data-record-key]");
  await expect(links.first()).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Current page" })).toHaveValue("2");
  const acceptedKeys = await links.evaluateAll((nodes) =>
    nodes.map((node) => node.getAttribute("data-record-key")),
  );
  await links.first().click();
  const title = page.locator(".reference-reader .record-reference__title h2");
  await expect(title).toBeVisible();
  const selectedTitle = await title.innerText();
  await expect(links.first()).toHaveAttribute("aria-current", "true");

  const ranked = rankings.length;
  const projection = await holdRead(page, "**/api/search/table");
  const table = results.getByRole("table", { name: "Search results" });
  try {
    await page.getByText("Table", { exact: true }).click();
    expect((await projection.requested).postDataJSON()).toMatchObject({
      table_kind: "spells",
      record_keys: acceptedKeys,
    });
    await expect(title).toHaveText(selectedTitle);
    await expect(table).toHaveCount(0);
  } finally {
    projection.release();
  }
  await expect(table.getByRole("columnheader", { name: "Cast" })).toBeVisible();
  await expectFirstRowBelowHeader(results);
  const names = table.locator('th[scope="row"]');
  await expect(names.first()).toHaveCSS("box-shadow", /inset/);
  await expect(names.nth(1)).toHaveCSS("box-shadow", "none");
  await expect
    .poll(() =>
      links.evaluateAll((nodes) =>
        nodes.map((node) => node.getAttribute("data-record-key")),
      ),
    )
    .toEqual(acceptedKeys);
  const drawer = page.locator(".record-preview-drawer");
  await expect(
    drawer.getByRole("heading", { name: selectedTitle, exact: true }),
  ).toBeVisible();
  await expect(page.locator(".reference-reader")).toHaveCount(0);
  await expect(page).toHaveURL((url) => url.searchParams.get("seed") === "43");
  expect(rankings).toHaveLength(ranked);

  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(links.first()).toBeFocused();
  await page.getByText("List", { exact: true }).click();
  await expect(table).toHaveCount(0);
  await expect(links.first()).toHaveAttribute("aria-current", "true");
  await expect(title).toHaveText(selectedTitle);
  expect(rankings).toHaveLength(ranked);
});

test("keeps the visible row when switching between scrolled List and Table", async ({
  page,
}) => {
  await page.goto(tableSearch(["all_spells"]));
  const results = page.getByRole("region", { name: "Search results" });
  const links = results.locator("[data-record-key]");
  const table = results.getByRole("table", { name: "Search results" });
  const firstKey = await links.first().getAttribute("data-record-key");
  const scroller = results.locator(".reference-results__scroll");
  await scroller.evaluate((element) => (element.scrollTop = 600));
  await expect.poll(() => firstReadableResult(scroller)).not.toBe(firstKey);
  const anchoredKey = await firstReadableResult(scroller);
  expect(anchoredKey).toBeDefined();
  const listOption = page.getByRole("radio", { name: "List", exact: true });
  const tableOption = page.getByRole("radio", { name: "Table", exact: true });
  await listOption.press("ArrowRight");
  await expect(table).toBeVisible();
  await expect(tableOption).toBeFocused();
  await expect.poll(() => firstReadableResult(scroller)).toBe(anchoredKey);
  await tableOption.press("ArrowLeft");
  await expect(table).toHaveCount(0);
  await expect(listOption).toBeFocused();
  await expect.poll(() => firstReadableResult(scroller)).toBe(anchoredKey);
});

test("keeps both axes and restores opener focus when the narrow table drawer closes", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(tableSearch(["all_equipment"]));
  await page.getByText("Table", { exact: true }).click();
  const pane = page.getByRole("region", { name: "Search results" });
  const table = pane.getByRole("table", { name: "Search results" });
  await expect(table.getByRole("columnheader", { name: "Category" })).toBeVisible();
  const first = table.locator("[data-record-key]").first();
  await expect(first).toBeVisible();
  await expectFirstRowBelowHeader(pane);
  const scroller = pane.locator(".reference-results__scroll");
  expect(
    await scroller.evaluate((element) => element.scrollWidth > element.clientWidth),
  ).toBe(true);
  const before = await first.boundingBox();
  await scroller.evaluate((element) => (element.scrollLeft = element.scrollWidth));
  await expect
    .poll(() => scroller.evaluate((element) => element.scrollLeft))
    .toBeGreaterThan(0);
  const after = await first.boundingBox();
  expect(after?.x).toBeCloseTo(before!.x, 0);
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);

  await scroller.evaluate((element) => (element.scrollTop = 475));
  const readableKey = await firstReadableResult(scroller);
  const opener = table.locator(`[data-record-key="${readableKey}"]`);
  // The first readable row can be partially covered by the sticky header.
  const next = opener
    .locator("xpath=ancestor::tr/following-sibling::tr[1]")
    .locator("a");
  await next.focus();
  const position = () =>
    scroller.evaluate(({ scrollTop, scrollLeft }) => ({ scrollTop, scrollLeft }));
  const originalPosition = await position();
  expect(originalPosition.scrollTop).toBeGreaterThan(0);
  expect(originalPosition.scrollLeft).toBeGreaterThan(0);
  const originalUrl = page.url();
  await next.press("Space");
  const drawer = page.locator(".record-preview-drawer");
  await expect(
    drawer.getByRole("heading", { name: await next.innerText(), exact: true }),
  ).toBeVisible();
  await drawer.getByRole("button", { name: "Close reference preview" }).click();
  await expect(drawer).toBeHidden();
  await expect(next).toBeFocused();
  expect(await position()).toEqual(originalPosition);
  await expect(page).toHaveURL(originalUrl);
  await page.getByText("List", { exact: true }).click();
  await expect(pane.locator('[aria-current="true"]')).toHaveCount(0);
});

test("keeps the same full-width Table and themed styles across the Splitter breakpoint", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1200, height: 900 });
  await page.goto(tableSearch(["all_equipment"]));
  await expect(page.locator(".ant-splitter")).toBeVisible();
  await page.getByText("Table", { exact: true }).click();
  const pane = page.getByRole("region", { name: "Search results" });
  const table = pane.getByRole("table", { name: "Search results" });
  await expect(table).toBeVisible();
  const measure = () =>
    table.evaluate((element) => {
      const link = element.querySelector("tbody a")!;
      const { color, textDecorationLine } = getComputedStyle(link);
      const { fontSize, lineHeight } = getComputedStyle(
        element.querySelector("tbody td")!,
      );
      return { color, textDecorationLine, fontSize, lineHeight };
    });
  const mounted = await table.elementHandle();
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await expect(page.locator("html")).toHaveAttribute("data-theme", colorScheme);
    await page.setViewportSize({ width: 992, height: 900 });
    const wide = await measure();
    await page.setViewportSize({ width: 991, height: 900 });
    expect(await measure()).toEqual(wide);
    expect(await mounted!.evaluate((node) => node.isConnected)).toBe(true);
    await expect(page.locator(".ant-splitter, .reference-reader")).toHaveCount(0);
    const metrics = await pane.evaluate((element) => {
      const { width } = element.getBoundingClientRect();
      return { width, parentWidth: element.parentElement!.clientWidth };
    });
    expect(metrics.width).toBeCloseTo(metrics.parentWidth, 0);
  }
});

test("keeps the committed Table host through paging and projection retry", async ({
  page,
}) => {
  await page.goto(tableSearch(["all_equipment"]));
  await page.getByText("Table", { exact: true }).click();
  const pane = page.getByRole("region", { name: "Search results" });
  const table = pane.getByRole("table", { name: "Search results" });
  const row = table.locator("[data-record-key]").first();
  const firstKey = await row.getAttribute("data-record-key");
  const ranked = await holdRead(page, "**/api/search/page");
  await page.route(
    "**/api/search/table",
    async (route) => {
      const response = await route.fetch();
      await route.fulfill({ response, json: { ...(await response.json()), rows: [] } });
    },
    { times: 1 },
  );
  try {
    await page.getByRole("button", { name: "Next page", exact: true }).click();
    await ranked.requested;
    await expect(row).toHaveAttribute("data-record-key", firstKey!);
    await expect(page.locator(".ant-splitter, .reference-reader")).toHaveCount(0);
  } finally {
    ranked.release();
  }
  await expect(pane.getByText("Unable to load table", { exact: true })).toBeVisible();
  await expect(pane.locator("[data-record-key]")).toHaveCount(0);
  await expect(page.locator(".ant-splitter, .reference-reader")).toHaveCount(0);
  await pane.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(row).toBeVisible();
  await expect(row).not.toHaveAttribute("data-record-key", firstKey!);
  await expect(page.getByRole("textbox", { name: "Current page" })).toHaveValue("2");
});

test("keeps Table readable during drawer loading and uses local Back for nested references", async ({
  page,
}) => {
  await page.goto(tableSearch(["all_equipment"], "&q=Longsword"));
  await page.getByText("Table", { exact: true }).click();
  const table = page.getByRole("table", { name: "Search results" });
  const link = table.getByRole("link", { name: "Longsword", exact: true }).first();
  const drawer = page.locator(".record-preview-drawer");
  const root = drawer.getByRole("heading", { name: "Longsword", exact: true });
  await expect(link).toBeVisible();
  const nativeDestination = new URL((await link.getAttribute("href"))!, page.url());
  const record = await holdRead(page, "**/api/records/detail");
  try {
    await link.press("Enter");
    expect((await record.requested).postDataJSON()).toMatchObject({
      record_key: await link.getAttribute("data-record-key"),
      expected_artifact_generation: expect.any(String),
    });
    await expect(link).toBeVisible();
    await expect(drawer.getByText("Loading record…", { exact: true })).toBeVisible();
  } finally {
    record.release();
  }
  await expect(root).toBeVisible();
  await expect(
    drawer.getByRole("link", { name: "Open reference full page" }),
  ).toHaveAttribute("href", `${nativeDestination.pathname}${nativeDestination.search}`);
  const definition = await holdRead(page, "**/api/definitions/detail");
  try {
    await drawer.getByRole("link", { name: "Versatile P", exact: true }).click();
    await definition.requested;
    await expect(
      drawer.getByRole("status", { name: "Loading linked reference…" }),
    ).toBeVisible();
    await expect(root).toBeVisible();
    await expect(drawer).toHaveCount(1);
  } finally {
    definition.release();
  }
  await expect(
    drawer.getByRole("heading", { name: /Versatile/ }).first(),
  ).toBeVisible();
  await drawer.getByRole("button", { name: "Back", exact: true }).click();
  await expect(root).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(link).toBeFocused();

  const opened = page.context().waitForEvent("page");
  await link.click({ button: "middle" });
  const other = await opened;
  try {
    await expect(other).toHaveURL(nativeDestination.href);
    await expect(drawer).toBeHidden();
  } finally {
    await other.close();
  }
});

test("opens the exact Search match from the shared drawer with local Back", async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      "atlas.search.preferences.v1",
      JSON.stringify({ version: 1, matchDisplay: "sections" }),
    ),
  );
  await page.goto(tableSearch(["all_spells"], "&q=%22magnetic+fields%22"));
  await page.getByText("Table", { exact: true }).click();
  const table = page.getByRole("table", { name: "Search results" });
  await table.getByRole("link", { name: "Detect Metal", exact: true }).first().click();
  const drawer = page.locator(".record-preview-drawer");
  const matches = drawer.getByRole("region", { name: "Search matches", exact: true });
  const match = matches.getByRole("link", { name: "Detect Metal", exact: true });
  const exactAddress = await match.getAttribute("href");
  expect(exactAddress).toContain("?at=");
  const searchUrl = page.url();
  await match.click();
  await expect(
    drawer.getByRole("link", { name: "Open reference full page" }),
  ).toHaveAttribute("href", exactAddress!);
  await expect(page).toHaveURL(searchUrl);
  await drawer.getByRole("button", { name: "Back", exact: true }).click();
  await expect(match).toBeVisible();
});

test("keeps each background choice, Lore pairing and open restriction together", async ({
  page,
}) => {
  const table = page.getByRole("table", { name: "Search results" });
  for (const [name, key, skills] of [
    ["Streetfood Vendor", "rUMHUzZhOMOVbxRO", "Choose Crafting or Society"],
    [
      "Child of Notoriety",
      "KLWxwhCOdqrbepbu",
      "Choose Diplomacy and Genealogy Lore or Intimidation and Underworld Lore",
    ],
    [
      "Chosen One",
      "w2GSRC5uMcSUfPGJ",
      "related to the prophecy you and the GM decide on",
    ],
    [
      "Mechanical Symbiosis",
      "wGB222d5UIBGYWsK",
      "The GM chooses a skill the clockwork entity knows well.",
    ],
  ] as const) {
    await page.goto(tableSearch(["background"], `&q=${encodeURIComponent(name)}`));
    await page.getByText("Table", { exact: true }).click();
    const row = table
      .getByRole("row")
      .filter({ has: page.locator(`[data-record-key="backgrounds:${key}"]`) });
    const training = row.getByRole("cell").nth(1);
    await expect(training).toContainText(skills);
    await expect(training).not.toContainText("Acrobatics");
    if (name === "Mechanical Symbiosis")
      await expect(training.getByText("Arcana", { exact: true })).toBeVisible();
    if (name === "Chosen One") await expect(training).toContainText("untrained");
    await expect(row.locator(".search-results-table__excerpt")).not.toContainText(
      "Choose Crafting or Society",
    );
  }
});

test("shows Background facts without Traits and hides Table for incompatible kinds", async ({
  page,
}) => {
  await page.goto(tableSearch(["background"]));
  await page.getByText("Table", { exact: true }).click();
  const table = page.getByRole("table", { name: "Search results" });
  await expect(
    table.getByRole("columnheader", { name: "Attribute Boosts" }),
  ).toBeVisible();
  await expect(table.getByRole("columnheader", { name: "Excerpt" })).toBeVisible();
  await expect(table.getByRole("columnheader", { name: "Traits" })).toHaveCount(0);
  await page.goto(tableSearch(["all_spells", "weapon"]));
  await expect(
    page.locator(".reference-results [data-record-key]").first(),
  ).toBeVisible();
  await expect(page.getByRole("radiogroup", { name: "Result view" })).toHaveCount(0);
});

async function expectFirstRowBelowHeader(pane: Locator) {
  const geometry = await pane
    .locator(".reference-results__scroll")
    .evaluate((scroller) => {
      const table = scroller.querySelector("table")!;
      const header = table.querySelector("thead th")!.getBoundingClientRect();
      const firstRow = table.querySelector("tbody tr")!.getBoundingClientRect();
      const firstLink = table.querySelector("tbody a")!.getBoundingClientRect();
      return {
        scrollTop: scroller.scrollTop,
        headerBottom: header.bottom,
        firstRowTop: firstRow.top,
        firstLinkTop: firstLink.top,
      };
    });
  expect(geometry.scrollTop).toBe(0);
  expect(geometry.firstRowTop).toBeGreaterThanOrEqual(geometry.headerBottom - 1);
  expect(geometry.firstLinkTop).toBeGreaterThanOrEqual(geometry.headerBottom);
}

function firstReadableResult(scroller: Locator) {
  return scroller.evaluate((element) => {
    const header = element.querySelector("thead th");
    const top = Math.max(
      element.getBoundingClientRect().top,
      header?.getBoundingClientRect().bottom ?? 0,
    );
    return Array.from(element.querySelectorAll("[data-record-key]"))
      .find((link) => {
        const row = link.closest("tr, .reference-result")!;
        return row.getBoundingClientRect().bottom > top + 1;
      })
      ?.getAttribute("data-record-key");
  });
}

async function holdRead(page: Page, url: string) {
  const gate = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<Request>();
  await page.route(
    url,
    async (route) => {
      requested.resolve(route.request());
      const response = await route.fetch();
      await gate.promise;
      await route.fulfill({ response });
    },
    { times: 1 },
  );
  return { requested: requested.promise, release: gate.resolve };
}

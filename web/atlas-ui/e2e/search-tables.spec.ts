import { expect, test, type Locator } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

function tableSearch(kind: string[], extra = "") {
  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: kind });
  return `/search?filter=${encodeURIComponent(filter)}${extra}`;
}

test("switches the ranked Spell page without reordering or reopening the reader", async ({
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
  const title = page.locator(".reference-reader .record-reference__title");
  await expect(title).toBeVisible();
  const selectedTitle = await title.innerText();
  await expect(links.first()).toHaveAttribute("aria-current", "true");

  const ranked = rankings.length;
  const projection = page.waitForRequest(
    (request) => new URL(request.url()).pathname === "/api/search/table",
  );
  await page.getByText("Table", { exact: true }).click();
  const table = results.getByRole("table", { name: "Search results" });
  await expect(table.getByRole("columnheader", { name: "Cast" })).toBeVisible();
  await expectFirstRowBelowHeader(results);
  expect((await projection).postDataJSON()).toMatchObject({
    table_kind: "spells",
    record_keys: acceptedKeys,
  });
  await expect
    .poll(() =>
      links.evaluateAll((nodes) =>
        nodes.map((node) => node.getAttribute("data-record-key")),
      ),
    )
    .toEqual(acceptedKeys);
  await expect(links.first()).toHaveAttribute("aria-current", "true");
  await expect(title).toHaveText(selectedTitle);
  await expect(page).toHaveURL((url) => url.searchParams.get("seed") === "43");
  expect(rankings).toHaveLength(ranked);

  await page.getByText("List", { exact: true }).click();
  await expect(table).toHaveCount(0);
  await expect(links.first()).toHaveAttribute("aria-current", "true");
  await expect(title).toHaveText(selectedTitle);
  expect(rankings).toHaveLength(ranked);

  const scroller = results.locator(".reference-results__scroll");
  await scroller.evaluate((element) => (element.scrollTop = 600));
  await expect.poll(() => firstReadableResult(scroller)).not.toBe(acceptedKeys[0]);
  const anchoredKey = await firstReadableResult(scroller);
  expect(anchoredKey).toBeDefined();
  await page.getByText("Table", { exact: true }).click();
  await expect(table).toBeVisible();
  await expect.poll(() => firstReadableResult(scroller)).toBe(anchoredKey);
  await page.getByText("List", { exact: true }).click();
  await expect(table).toHaveCount(0);
  await expect.poll(() => firstReadableResult(scroller)).toBe(anchoredKey);
});

test("contains narrow table scrolling and keeps the selected Equipment row reachable", async ({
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

  await first.click();
  await expect(
    page.locator(".reference-reader .record-reference__title"),
  ).toBeVisible();
  await page.getByRole("button", { name: "Results", exact: true }).click();
  await expect(first).toBeFocused();
  await expect(pane.getByRole("button", { name: "Clear selection" })).toBeVisible();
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

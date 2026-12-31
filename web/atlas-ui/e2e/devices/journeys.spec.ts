import { addReviewedRecord } from "../reviewedAddition";
import { addEncounterPc } from "../encounterPc";
import { expectControlGaps } from "./controlGeometry";
import {
  markdownSource,
  pressMarkdownShortcut,
  replaceMarkdown,
} from "./markdownEditor";
import { readUrl } from "../readingUrl";
import type {
  FilterEditorIntent,
  SavedListCreationView,
  SavedListDetailView,
  TableRollView,
} from "../../src/generated/http";
import { decodeFilterUrl, encodeFilterUrl } from "../../src/shared/filters/filterUrl";
import { encodeReadingAddress } from "../../src/app/readingUrl";
import { expect, test } from "./fixtures";
import type { Locator, Page } from "@playwright/test";
import {
  activate,
  landedSearch,
  landing,
  noPageOverflow,
  readThenBack,
  sentinel,
  showSearchFilters,
  waitForReferenceDrawer,
} from "./reading";

test("browse controls align over both desktop panes and retain focus on narrow return", async ({
  page,
}, info) => {
  test.skip(info.project.name !== "desktop-chromium", "Desktop split layout");
  await page.goto("/search?similar=browser-rules:rule000000000001");
  const row = page.locator(".reference-results [data-record-key]").first();
  await expect(row).toBeVisible();
  await row.click();
  await expect(
    page.locator(".reference-reader .record-reference__title"),
  ).toBeVisible();
  const toolbar = page.locator(".reference-browser__toolbar");
  for (const width of [1440, 1100, 1000]) {
    await page.setViewportSize({ width, height: 900 });
    const sort = toolbar.getByRole("button", { name: /^Sort:/ });
    await expect(sort).toBeVisible();
    await expect(
      toolbar.getByRole("combobox", { name: "Records per page" }),
    ).toBeVisible();
    await expect(toolbar.getByRole("textbox", { name: "Current page" })).toBeVisible();
    const geometry = await page.locator(".reference-browser").evaluate((host) => {
      const bar = host
        .querySelector(".reference-browser__toolbar")!
        .getBoundingClientRect();
      const results = host.querySelector(".reference-results")!.getBoundingClientRect();
      const reader = host.querySelector(".reference-reader")!.getBoundingClientRect();
      return {
        bar: { x: bar.x, right: bar.right, bottom: bar.bottom, height: bar.height },
        results: { x: results.x, y: results.y },
        reader: { right: reader.right, y: reader.y },
      };
    });
    expect(geometry.bar.x).toBeCloseTo(geometry.results.x, 0);
    expect(geometry.bar.right).toBeCloseTo(geometry.reader.right, 0);
    expect(geometry.results.y).toBeCloseTo(geometry.bar.bottom, 0);
    expect(geometry.reader.y).toBeCloseTo(geometry.bar.bottom, 0);
    expect(geometry.bar.height).toBeLessThan(80);
    await expect(page.locator(".reference-reader__header")).toHaveCount(0);
    await noPageOverflow(page);
  }
  const current = toolbar.getByRole("textbox", { name: "Current page" });
  await current.focus();
  await current.fill("1");
  await current.press("Enter");
  await expect(current).toHaveValue("1");
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole("button", { name: "Results", exact: true }).click();
  await expect(row).toBeFocused();
  await expect(page.getByRole("textbox", { name: "Current page" })).toBeVisible();
  await noPageOverflow(page);
});

test("narrow Results and browser Back return through the same reader entry", async ({
  page,
}, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/search?similar=browser-rules:rule000000000001");
  const row = page.locator(".reference-results [data-record-key]").first();
  const back = page.getByRole("button", { name: "Results", exact: true });
  const key = await row.getAttribute("data-record-key");
  expect(key).toBeTruthy();
  await activate(row, info);
  await expect(back).toBeVisible();

  await page.goBack();
  await expect(row).toBeVisible();
  await expect(row).toHaveAttribute("aria-current", "true");
  await expect(row).toHaveAttribute("data-record-key", key!);
  await expect(row).toBeFocused();
  await page.goForward();
  await expect(back).toBeVisible();

  await activate(back, info);
  await expect(row).toHaveAttribute("data-record-key", key!);
  await expect(row).toBeFocused();
  await page.goForward();
  await expect(back).toBeVisible();
});

test(
  "fresh Similar uses Relevance and restores the originating browse sort",
  {
    tag: "@engine",
  },
  async ({ page }, info) => {
    const key = "browser-rules:rule000000000001";
    await page.goto(`/search/records/${key}?sort=random&seed=99`);
    await activate(
      page.getByRole("button", { name: "Explore related records", exact: true }),
      info,
    );
    await activate(page.getByRole("tab", { name: "Similar", exact: true }), info);
    const action = page.getByRole("link", {
      name: "Search similar records",
      exact: true,
    });
    await expect(action).toBeEnabled();
    await activate(action, info);
    await expect(
      page.getByRole("button", { name: "Sort: Relevance", exact: true }),
    ).toBeVisible();
    expect(new URL(page.url()).searchParams.get("seed")).toBeNull();
    await activate(
      page.getByRole("button", { name: "Clear similar criterion", exact: true }),
      info,
    );
    await expect(
      page.getByRole("button", { name: "Sort: Random", exact: true }),
    ).toBeVisible();
    await expect(page).toHaveURL((url) => url.searchParams.get("seed") === "99");
  },
);

test("Explore keeps header geometry stable and restores mode and tab through browser history", async ({
  page,
}, info) => {
  const key = "browser-rules:rule000000000001";
  await page.goto(`/records/${key}`);
  const exploreButton = page.getByRole("button", {
    name: "Explore related records",
    exact: true,
  });
  await expect(exploreButton).toBeVisible();
  const tools = page.locator(".record-reference__tools");
  const geometry = () =>
    tools.evaluate((node) => {
      const badge = node
        .querySelector(".record-reference__kind")!
        .getBoundingClientRect();
      const buttons = [...node.querySelectorAll("button")].map((button) =>
        button.getBoundingClientRect(),
      );
      return {
        badge: { x: badge.x, y: badge.y, center: badge.y + badge.height / 2 },
        buttons: buttons.map((rect) => ({
          x: rect.x,
          center: rect.y + rect.height / 2,
          width: rect.width,
          height: rect.height,
        })),
      };
    });
  const before = await geometry();
  await expectControlGaps(
    tools.locator(".record-reference__kind, button, a[href]"),
    8,
    4,
  );
  await activate(exploreButton, info);
  const region = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(region).toBeVisible();
  const after = await geometry();
  expect(after).toEqual(before);
  expect(after.buttons).toHaveLength(3);
  for (const button of after.buttons) {
    expect(button.width).toBe(34);
    expect(button.height).toBe(34);
    expect(Math.abs(button.center - after.badge.center)).toBeLessThanOrEqual(1);
  }
  await activate(region.getByRole("tab", { name: "Similar", exact: true }), info);
  await expect(region.locator(".reference-result").first()).toBeVisible();
  expect(await region.locator(".reference-result").count()).toBeLessThanOrEqual(5);
  await expect(region.getByRole("button", { name: /Next page|See more/i })).toHaveCount(
    0,
  );
  const search = region.getByRole("link", {
    name: "Search similar records",
    exact: true,
  });
  await expect(search).not.toHaveClass(/ant-btn-primary/);
  const target = new URL((await search.getAttribute("href"))!, page.url());
  expect(target.pathname).toBe("/search");
  expect(target.searchParams.get("similar")).toBe(key);
  await activate(search, info);
  const seed = page
    .locator(".reference-search-entry--similar")
    .getByRole("link", { name: "Signal Protocol", exact: true });
  await expect(seed).toHaveAttribute("href", `/records/${key}`);
  const viewport = page.viewportSize()!;
  if (info.project.use.hasTouch && viewport.width < 500)
    await page.setViewportSize({ ...viewport, width: 320 });
  const searchUrl = page.url();
  await activate(seed, info);
  const drawer = page.getByRole("dialog", { name: /^Signal Protocol\b/ });
  await expect(drawer).toBeVisible();
  await expect(
    page.locator(".record-preview-drawer-root .ant-drawer-content-wrapper"),
  ).toHaveCSS("transform", "none");
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(drawer).toBeHidden();
  expect(page.url()).toBe(searchUrl);
  await page.goBack();
  await expect(
    region.getByRole("tab", { name: "Similar", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await expect(
    page.getByRole("button", { name: "Read document", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(
    page.getByRole("button", { name: "Explore related records", exact: true }),
  ).toBeVisible();
  await expect(region).not.toBeVisible();
  await page.goForward();
  await expect(
    region.getByRole("tab", { name: "Similar", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await noPageOverflow(page);
});

test("variant comparison bounds complete documents on wide screens and stays reachable on touch layouts", async ({
  page,
}, info) => {
  const sourceKey = "browser-spells:spell00000000001";
  const targetKey = "browser-rules:rule000000000001";
  const [sourceResponse, targetResponse] = await Promise.all([
    page.request.post("/api/records/detail", { data: { record_key: sourceKey } }),
    page.request.post("/api/records/detail", { data: { record_key: targetKey } }),
  ]);
  expect(sourceResponse.ok()).toBeTruthy();
  expect(targetResponse.ok()).toBeTruthy();
  const source = await sourceResponse.json();
  const target = await targetResponse.json();
  // Supply comparison eligibility; both displayed documents still come from
  // the real fixture APIs and use the production shared renderer.
  await page.route("**/api/related", async (route) => {
    const response = await route.fetch();
    const related = await response.json();
    await route.fulfill({
      response,
      json: {
        ...related,
        show_versions: true,
        variants: {
          kind: "content",
          content: {
            seed: source.record,
            base_name: source.record.title,
            variants: [source.record, target.record],
            evidence: [],
            ambiguous: false,
            truncated: false,
          },
        },
      },
    });
  });
  if (info.project.name === "desktop-chromium")
    await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto(`/records/${sourceKey}`);
  await activate(
    page.getByRole("button", { name: "Explore related records", exact: true }),
    info,
  );
  await activate(page.getByRole("tab", { name: "Versions", exact: true }), info);
  const compare = page
    .locator(".reference-result")
    .filter({ has: page.locator(`[data-record-key="${targetKey}"]`) })
    .getByRole("button", { name: "Compare", exact: true });
  await compare.scrollIntoViewIfNeeded();
  await activate(compare, info);
  const dialog = page.getByRole("dialog", { name: "Variant comparison", exact: true });
  await expect(dialog.getByRole("heading", { name: /^Signal Protocol/ })).toBeVisible();
  // Ant's prepare phase has no running animations yet, but the dialog is still
  // transparent. Measure and dismiss the fully presented, unscaled document.
  await expect(dialog).toHaveCSS("opacity", "1");
  await expect(dialog).toHaveCSS("transform", "none");
  const assertLayout = async () => {
    await noPageOverflow(page);
    const panes = dialog.locator(".record-comparison > .detail-panel");
    await expect(panes).toHaveCount(2);
    await expect(panes).toContainText([
      "A warm light traces the warded creature",
      "The lantern flashes twice",
    ]);
    if (page.viewportSize()!.width <= 720) {
      const flow = await panes.evaluateAll((nodes) =>
        nodes.map((node) => ({
          top: node.getBoundingClientRect().top,
          height: node.scrollHeight,
        })),
      );
      expect(flow[1].top).toBeGreaterThanOrEqual(flow[0].top + flow[0].height - 1);
    }
    for (const pane of await panes.all()) {
      const geometry = await pane.evaluate((node) => {
        const ruler = document.createElement("div");
        ruler.style.width = "var(--document-measure)";
        ruler.style.position = "absolute";
        node.append(ruler);
        const measure = ruler.getBoundingClientRect().width;
        ruler.remove();
        const style = getComputedStyle(node);
        return {
          width: node.getBoundingClientRect().width,
          measure,
          inset: parseFloat(style.paddingLeft) + parseFloat(style.paddingRight),
          overflow: node.scrollWidth - node.clientWidth,
        };
      });
      expect(geometry.width).toBeLessThanOrEqual(geometry.measure + geometry.inset + 1);
      expect(geometry.overflow).toBeLessThanOrEqual(1);
    }
  };
  await assertLayout();
  if (info.project.name === "desktop-chromium") {
    await page.setViewportSize({ width: 2560, height: 1080 });
    await assertLayout();
  }
  await expect
    .poll(() => dialog.evaluate((node) => node.contains(document.activeElement)))
    .toBe(true);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
});

test("theme dismissal returns focus without stealing the next modal's focus", async ({
  page,
}, info) => {
  await page.goto("/lists");
  const theme = page.getByRole("button", { name: "Theme", exact: true });
  await activate(theme, info);
  await activate(page.getByText("Dark", { exact: true }), info);
  await page.keyboard.press("Escape");
  await expect(page.getByText("Dark", { exact: true })).toBeHidden();
  await expect(theme).toBeFocused();
  await activate(theme, info);
  // The theme popover can overlap the header action on tablets.
  await activate(page.getByRole("heading", { name: "Saved Lists" }), info);
  const create = page.getByRole("button", { name: "New list", exact: true });
  await activate(create, info);
  const dialog = page.getByRole("dialog", { name: "New list", exact: true });
  await expect(dialog).toBeVisible();
  const name = dialog.getByRole("textbox", { name: /Name$/ });
  await name.fill("Retained draft");
  await expect(name).toBeFocused();
  await expect(page.getByText("Dark", { exact: true })).toBeHidden();
  await page.keyboard.press("Escape");
  const keep = dialog.getByRole("button", { name: "Keep editing" });
  await expect(keep).toBeFocused();
  await activate(keep, info);
  await expect(name).toHaveValue("Retained draft");
  await page.keyboard.press("Escape");
  await activate(dialog.getByRole("button", { name: "Discard", exact: true }), info);
  await expect(dialog).toBeHidden();
  await expect(create).toBeFocused();
  await activate(create, info);
  await expect(name).toHaveValue("");
});

test("both list creation forms accept Unicode display names and use their returned destinations", async ({
  page,
}, info) => {
  const created: string[] = [];
  const createResponse = () =>
    page.waitForResponse(
      (response) =>
        new URL(response.url()).pathname === "/api/lists" &&
        response.request().method() === "POST",
    );
  try {
    await page.goto("/lists");
    await activate(page.getByRole("button", { name: "New list", exact: true }), info);
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox", { name: /Name$/ }).fill("森林");
    const first = createResponse();
    await activate(dialog.getByRole("button", { name: "Create list" }), info);
    const directoryResponse = await first;
    expect(directoryResponse.ok()).toBe(true);
    const { list: directoryList } =
      (await directoryResponse.json()) as SavedListCreationView;
    created.push(directoryList.list_key);
    expect(directoryList.name).toBe("森林");
    await expect(page).toHaveURL(
      (url) => url.pathname === `/lists/${directoryList.slug}`,
    );
    await page.goto(`/records/${sentinel}`);
    await activate(
      page.getByRole("button", { name: "Add to list or encounter" }),
      info,
    );
    await activate(dialog.getByRole("button", { name: "New list", exact: true }), info);
    await dialog.getByRole("textbox", { name: "New list name" }).fill("海");
    const tags = dialog.getByRole("combobox", { name: "Tags" });
    await tags.fill("航海");
    await tags.press("Enter");
    await tags.press("Escape");
    const second = createResponse();
    await activate(dialog.getByRole("button", { name: "Create & add" }), info);
    const recordResponse = await second;
    expect(recordResponse.ok()).toBe(true);
    const { list: recordList, attachment } =
      (await recordResponse.json()) as SavedListCreationView;
    created.push(recordList.list_key);
    expect(recordList.name).toBe("海");
    expect(attachment?.outcome).toBe("added");
    expect(directoryList.slug).not.toBe(recordList.slug);
    await expect(dialog).toBeHidden();
    const saved = (await (
      await page.request.post(`/api/lists/${recordList.list_key}/filter`, { data: {} })
    ).json()) as SavedListDetailView;
    expect(saved.list.tags).toEqual(["航海"]);
    expect(saved.items.map((item) => item.record_key)).toEqual([sentinel]);
  } finally {
    for (const key of created) await page.request.delete(`/api/lists/${key}`);
  }
});

test("a long saved-list choice stays bounded through a pending and failed Add", async ({
  page,
}, info) => {
  const slug = `overlay-${info.project.name}-${Date.now()}`;
  const name =
    "Expedition medicine and emergency supplies for the northern mountain watch";
  const response = await page.request.post("/api/lists", {
    data: { slug, name, tags: [] },
  });
  expect(response.ok()).toBeTruthy();
  const { list } = await response.json();
  let release = () => {};
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  let writes = 0;
  try {
    await page.route(`**/api/lists/${list.list_key}/items`, async (route) => {
      writes += 1;
      await gate;
      await route.fulfill({
        status: 503,
        json: { code: "unavailable", message: "Service unavailable. Try again." },
      });
    });
    await page.goto(`/records/${sentinel}`);
    const trigger = page.getByRole("button", {
      name: "Add to list or encounter",
      exact: true,
    });
    await activate(trigger, info);
    const dialog = page.getByRole("dialog", { name: "Add to…", exact: true });
    await expect(dialog).toHaveCSS("opacity", "1");
    await expect(dialog).toHaveCSS("transform", "none");
    const selector = dialog.getByRole("combobox", { name: "Saved list", exact: true });
    await expect(selector).toBeEnabled();
    await activate(selector, info);
    const dropdown = page.locator(".ant-select-dropdown:visible");
    await expect(selector).toHaveAttribute("aria-expanded", "true");
    await expect(dropdown).toBeVisible();
    await expect(dropdown).not.toHaveClass(/ant-slide-up-(?:appear|enter)(?:[-\s]|$)/);
    const option = dropdown.getByText(name, { exact: true });
    await expect
      .poll(async () => {
        const choice = await option.boundingBox();
        const field = await dialog
          .locator(".record-destination-picker__select")
          .boundingBox();
        return choice && field ? Math.abs(field.width - choice.width) : Infinity;
      })
      .toBeLessThan(48);
    if (info.project.use.hasTouch) {
      // Locator.tap can scroll the body portal and move it away from the tap point.
      const visibleCenter = () =>
        option.evaluate((node) => {
          const rect = node.getBoundingClientRect();
          const x = rect.left + rect.width / 2;
          const y = rect.top + rect.height / 2;
          return node.contains(document.elementFromPoint(x, y)) ? { x, y } : null;
        });
      await expect.poll(visibleCenter).not.toBeNull();
      const point = await visibleCenter();
      expect(point).not.toBeNull();
      await page.touchscreen.tap(point!.x, point!.y);
    } else {
      await activate(option, info);
    }
    await expect(dropdown).toBeHidden();
    await expect(selector.locator("..")).toHaveText(name);
    const assertBounds = async () => {
      const bounds = (await dialog.boundingBox())!;
      const control = (await selector.boundingBox())!;
      const viewport = page.viewportSize()!;
      expect(bounds.x).toBeGreaterThanOrEqual(0);
      expect(bounds.x + bounds.width).toBeLessThanOrEqual(viewport.width);
      expect(control.x + control.width).toBeLessThanOrEqual(bounds.x + bounds.width);
      await noPageOverflow(page);
    };
    await assertBounds();
    await activate(dialog.getByRole("button", { name: "Add", exact: true }), info);
    await expect.poll(() => writes).toBe(1);
    await expect(
      dialog.getByRole("button", { name: "Cancel", exact: true }),
    ).toBeDisabled();
    await expect(
      dialog.getByRole("button", { name: "Close", exact: true }),
    ).toBeDisabled();
    await expect(selector).toBeDisabled();
    await page.keyboard.press("Escape");
    if (info.project.use.hasTouch) await page.touchscreen.tap(2, 2);
    else await page.mouse.click(2, 2);
    await expect(dialog).toBeVisible();
    release();
    await expect(dialog.getByRole("alert")).toContainText(
      "List addition could not be confirmed",
    );
    await expect(
      dialog.getByRole("button", { name: "Add", exact: true }),
    ).toBeDisabled();
    await activate(dialog.getByRole("button", { name: "Check list directory" }), info);
    await expect(dialog.getByText(/Record not in this list/)).toBeVisible();
    await expect(
      dialog.getByRole("button", { name: /^(?:loading\s+)?Add$/ }),
    ).toBeEnabled();
    await expect(selector).toBeEnabled();
    await expect(
      dialog.getByRole("button", { name: "Cancel", exact: true }),
    ).toBeEnabled();
    await expect(selector.locator("..")).toHaveText(name);
    await expect(page.getByRole("listbox")).toBeHidden();
    await assertBounds();
    await page.screenshot({
      path: info.outputPath("list-add-failure.png"),
      animations: "disabled",
    });
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
    expect(writes).toBe(1);
    expect(
      (
        await (
          await page.request.post(`/api/lists/${list.list_key}/filter`, { data: {} })
        ).json()
      ).items,
    ).toHaveLength(0);
  } finally {
    release();
    expect((await page.request.delete(`/api/lists/${list.list_key}`)).ok()).toBe(true);
  }
});

test("compact filter links reload and unreadable links reset to empty idle Search", async ({
  page,
}) => {
  await page.goto(landedSearch);
  const title = page.getByRole("heading", { name: "Atlas Sentinel", exact: true });
  await expect(title).toBeVisible();
  expect(new URL(page.url()).searchParams.get("filter")).toMatch(/^4\./);
  await page.reload();
  await expect(title).toBeVisible();

  const broken = new URL(page.url());
  broken.searchParams.set("filter", "2.obsolete");
  broken.searchParams.set("sort", "name_asc");
  broken.searchParams.set("limit", "50");
  await page.goto(broken.href);
  const notice = page.getByText(
    "This link couldn’t be restored. Search has been reset.",
    { exact: true },
  );
  await expect(notice).toBeVisible();
  await expect(title).toHaveCount(0);
  const recovered = new URL(page.url());
  expect(recovered.pathname).toBe("/search");
  expect(recovered.search).toBe("");
  await noPageOverflow(page);
  await page
    .getByRole("alert")
    .filter({ hasText: "This link couldn’t be restored. Search has been reset." })
    .getByRole("button")
    .click();
  await expect(notice).toHaveCount(0);

  await page.reload();
  await expect(
    page.getByRole("combobox", { name: "Search records", exact: true }),
  ).toHaveValue("");
  await expect(title).toHaveCount(0);
  await expect(notice).toHaveCount(0);
  expect(new URL(page.url()).searchParams.has("filter")).toBe(false);
});

test("focused titles and list text filters follow their primary page", async ({
  page,
}) => {
  const slug = `focused-titles-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Mountain Watch", tags: [] },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    for (const record_ref of [sentinel, "browser-conditions:offguard00000001"]) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto("/search");
    await expect(page).toHaveTitle("Search · Atlas");
    const search = page.getByRole("combobox", { name: "Search records" });
    await search.fill(sentinel);
    await search.press("Enter");
    await expect(
      page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
    ).toBeVisible();
    await expect(page).toHaveTitle("Search · Atlas");

    await page.goto(`/records/${sentinel}`);
    await expect(page).toHaveTitle("Atlas Sentinel · Atlas");
    await page.goto(`/lists/${slug}/records/${sentinel}`);
    await expect(page).toHaveTitle("Mountain Watch · Atlas");
    await expect(
      page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
    ).toBeVisible();
    await page.goto(`/lists/${slug}`);
    const input = page.getByRole("searchbox", { name: "Search this list" });
    await expect(page.locator(".list-member__drag-handle")).toHaveCount(2);
    await expect(page.getByRole("combobox", { name: "Search model" })).toHaveCount(0);
    await input.fill("zzzz-no-saved-entry");
    await input.press("Enter");
    await expect(page.getByText("No saved records match these filters")).toBeVisible();
    await expect(page).toHaveTitle("Mountain Watch · Atlas");
    await input.fill("");
    await expect(page.locator(".list-member__drag-handle")).toHaveCount(2);
    await expect(page.locator("[data-sortable-key]").first()).toHaveAttribute(
      "data-sortable-key",
      sentinel,
    );
    await page.goto("/lists");
    await expect(page).toHaveTitle("Lists · Atlas");
    await page.goto("/encounters");
    await expect(page).toHaveTitle("Encounters · Atlas");
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("list drops retain order and geometry through delayed writes and refreshes", async ({
  page,
}, info) => {
  const slug = `reorder-${info.project.name}-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Reorder check", tags: [] },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  const keys = [sentinel, "browser-conditions:offguard00000001"];
  let releaseWrite = () => {};
  let releaseRead = () => {};
  const writeGate = new Promise<void>((resolve) => {
    releaseWrite = resolve;
  });
  const readGate = new Promise<void>((resolve) => {
    releaseRead = resolve;
  });
  let writes = 0;
  let refreshStarted = false;
  try {
    for (const key of keys) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref: key },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/lists/${slug}`);
    const rows = page.locator("[data-sortable-key]");
    const handles = page.locator(".list-member__drag-handle");
    await expect(handles).toHaveCount(2);
    const source = handles.first();
    const sourceName = (await source.getAttribute("aria-label"))!;
    const persistedKeys = async () =>
      (
        (
          await (
            await page.request.post(`/api/lists/${slug}/filter`, { data: {} })
          ).json()
        ).items as {
          record_key: string;
        }[]
      ).map((item) => item.record_key);
    await page.route(`**/api/lists/${list.list_key}/items/reorder`, async (route) => {
      writes += 1;
      await writeGate;
      await route.continue();
    });
    await page.route(`**/api/lists/${list.list_key}/filter`, async (route) => {
      refreshStarted = true;
      await readGate;
      await route.continue();
    });
    const keyboardFirst = Boolean(info.project.use.hasTouch);
    if (keyboardFirst) {
      await source.focus();
      // A normal key hold lets the sortable sensor attach its deferred document
      // listener before the next keyboard command.
      await page.keyboard.press("Space", { delay: 20 });
      await expect(source).toHaveAttribute("aria-pressed", "true");
      await page.keyboard.press("ArrowDown");
      await expect(
        page.getByRole("status").filter({ hasText: "was moved over droppable area" }),
      ).toContainText(`was moved over droppable area ${keys[1]}`);
      await page.keyboard.press("Space");
    } else {
      const from = (await source.boundingBox())!;
      const to = (await handles.nth(1).boundingBox())!;
      await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
      await page.mouse.down();
      await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 12 });
      await page.mouse.up();
    }
    await expect.poll(() => writes).toBe(1);
    await expect(rows.first()).toHaveAttribute("data-sortable-key", keys[1]);
    await expect(handles.first()).toBeDisabled();
    await expect(page.getByRole("button", { name: /^Remove / }).first()).toBeDisabled();
    const top = (await page.getByLabel("List items", { exact: true }).boundingBox())!.y;
    releaseWrite();
    await expect.poll(() => refreshStarted).toBe(true);
    await expect(
      page.getByLabel("Updating saved records").locator(".ant-spin-spinning"),
    ).toBeVisible();
    expect(Math.abs((await rows.first().boundingBox())!.y - top)).toBeLessThan(1);
    expect(writes).toBe(1);
    releaseRead();
    const movedHandle = page.getByRole("button", { name: sourceName, exact: true });
    await expect(movedHandle).toBeEnabled();
    if (keyboardFirst) await expect(movedHandle).toBeFocused();
    expect(await persistedKeys()).toEqual([keys[1], keys[0]]);
    // A second keyboard move starts from the newly saved order, then survives reload.
    await movedHandle.focus();
    await page.keyboard.press("Space", { delay: 20 });
    await expect(movedHandle).toHaveAttribute("aria-pressed", "true");
    await page.keyboard.press("ArrowUp");
    await expect(
      page.getByRole("status").filter({ hasText: "was moved over droppable area" }),
    ).toContainText(`was moved over droppable area ${keys[1]}`);
    await page.keyboard.press("Space");
    await expect.poll(() => writes).toBe(2);
    await expect(movedHandle).toBeEnabled();
    await expect(movedHandle).toBeFocused();
    expect(await persistedKeys()).toEqual(keys);
    await page.reload();
    await expect(rows.first()).toHaveAttribute("data-sortable-key", keys[0]);
    await noPageOverflow(page);
    // Cancelling pickup never submits another durable mutation.
    await handles.first().focus();
    await page.keyboard.press("Space", { delay: 20 });
    await expect(handles.first()).toHaveAttribute("aria-pressed", "true");
    await page.keyboard.press("Escape");
    await expect(handles.first()).not.toHaveAttribute("aria-pressed", "true");
    expect(writes).toBe(2);
    expect(await persistedKeys()).toEqual(keys);
  } finally {
    releaseWrite();
    releaseRead();
    await page.unrouteAll({ behavior: "wait" });
    expect(
      (await page.request.delete(`/api/lists/${list.list_key}`)).ok(),
    ).toBeTruthy();
  }
});

test("range filter focus follows the opening input and Escape closes only the range", async ({
  page,
}, info) => {
  await page.goto("/search");
  await showSearchFilters(page, info);
  const rangeButton = { name: /^Edit Level \/ rank range/i };
  const trigger = page.getByRole("button", rangeButton);
  const range = page.getByRole("dialog", { name: /^Level \/ rank$/i });
  const minimum = range.getByRole("textbox", { name: /minimum$/i });
  const maximum = range.getByRole("textbox", { name: /maximum$/i });
  await activate(trigger, info);
  if (info.project.use.hasTouch) {
    await expect(range).toBeFocused();
    await minimum.tap();
  }
  await expect(minimum).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(maximum).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(range.getByRole("button", { name: "Clear", exact: true })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
  await expect(trigger).toHaveAttribute("aria-expanded", "false");

  await trigger.press("Space");
  await expect(minimum).toBeFocused();
  const search = page.getByRole("combobox", { name: "Search records" });
  await activate(search, info);
  await expect(range).toBeHidden();
  await expect(search).toBeFocused();

  await activate(page.getByRole("button", { name: "Links", exact: true }), info);
  const picker = page.getByRole("dialog", { name: "Add link condition" });
  const nested = picker.getByRole("button", rangeButton);
  await nested.press("Enter");
  await expect(minimum).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(range).toBeHidden();
  await expect(nested).toBeFocused();
  await expect(picker).toBeVisible();
});

test("adding and removing Kind keeps the range editable in the toolbar", async ({
  page,
}, info) => {
  await page.goto("/search");
  await showSearchFilters(page, info);
  const generalRange = page.getByRole("button", { name: /^Edit Level \/ Rank range:/ });
  const generalEditor = page.getByRole("dialog", { name: "Level / Rank", exact: true });
  const generalMinimum = generalEditor.getByRole("textbox", {
    name: "Level / Rank minimum",
  });
  await activate(generalRange, info);
  await activate(generalMinimum, info);
  await expect(generalMinimum).toBeFocused();
  await generalMinimum.fill("0");
  await expect(generalRange).toHaveAccessibleName(
    "Edit Level / Rank range: 0 or higher",
  );
  await generalMinimum.press("Escape");
  await expect(generalEditor).toBeHidden();

  await activate(
    page.getByRole("button", { name: "Edit Kind filter", exact: true }),
    info,
  );
  await activate(page.getByRole("button", { name: /^Kind: Creature, neutral;/ }), info);
  const close = page.getByRole("button", { name: "Close", exact: true });
  if (await close.isVisible()) await activate(close, info);
  else await page.keyboard.press("Escape");

  const level = page.getByRole("button", { name: "Edit Level range: 0 or higher" });
  const levelEditor = page.getByRole("dialog", { name: "Level", exact: true });
  const levelMaximum = levelEditor.getByRole("textbox", { name: "Level maximum" });
  await activate(level, info);
  await expect(levelEditor.getByRole("textbox", { name: "Level minimum" })).toHaveValue(
    "0",
  );
  await activate(levelMaximum, info);
  await expect(levelMaximum).toBeFocused();
  await levelMaximum.fill("4");
  await expect(
    page.getByRole("button", { name: "Edit Level range: 0 to 4" }),
  ).toBeEnabled();
  await levelMaximum.press("Escape");
  await expect(levelEditor).toBeHidden();

  await activate(
    page.getByRole("button", { name: "Remove included Creature from Kind" }),
    info,
  );
  await expect(generalRange).toHaveAccessibleName("Edit Level / Rank range: 0 to 4");
  await activate(generalRange, info);
  await expect(generalMinimum).toHaveValue("0");
  await expect(
    generalEditor.getByRole("textbox", { name: "Level / Rank maximum" }),
  ).toHaveValue("4");
});

test("a saved exact Level range stays editable until cleared", async ({
  page,
}, info) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["creature"] },
      { kind: "compare", field: "level", op: "gte", value: 3 },
    ],
  });
  await page.goto(`/search?filter=${filter}`);
  await showSearchFilters(page, info);
  await activate(
    page.getByRole("button", { name: "Edit Level range: 3 or higher" }),
    info,
  );
  const levelEditor = page.getByRole("dialog", { name: "Level", exact: true });
  const minimum = levelEditor.getByRole("textbox", { name: "Level minimum" });
  await expect(minimum).toHaveValue("3");
  await minimum.fill("");
  await expect(
    page.getByRole("button", { name: "Edit Level range: Any" }),
  ).toBeEnabled();
  await expect(minimum).toBeFocused();
  await minimum.fill("2");
  await expect(
    page.getByRole("button", { name: "Edit Level range: 2 or higher" }),
  ).toBeEnabled();
  await minimum.press("Escape");
  await expect(levelEditor).toBeHidden();
  await activate(
    page.getByRole("button", { name: "Remove included Creature from Kind" }),
    info,
  );
  await expect(
    page.getByRole("button", { name: "Edit Level / Rank range: 2 or higher" }),
  ).toBeEnabled();
});

test("a quick range keeps typing local until the current toolbar is ready", async ({
  page,
}, info) => {
  const kind = { kind: "in", field: "kind", values: ["creature"] } as const;
  const firstBound = {
    kind: "compare",
    field: "level_or_rank",
    op: "gte",
    value: 1,
  } as const;
  const { promise: hold, resolve: release } = Promise.withResolvers<void>();
  let held = false;
  await page.route("**/api/filters/editor", async (route) => {
    const filter = route.request().postDataJSON()?.filter;
    if (
      !held &&
      filter?.children?.some(
        (child: { field?: string; value?: number }) =>
          child.field === firstBound.field && child.value === firstBound.value,
      )
    ) {
      held = true;
      await hold;
    }
    await route.continue();
  });

  try {
    await page.goto(
      `/search?filter=${encodeFilterUrl({ ...kind, values: [...kind.values] })}`,
    );
    await showSearchFilters(page, info);
    await activate(page.getByRole("button", { name: /^Edit Level range:/ }), info);
    const minimum = page.getByRole("textbox", { name: "Level minimum" });
    await minimum.fill("1");
    await expect.poll(() => held).toBe(true);
    const pendingUrl = page.url();
    await expect(
      page.getByRole("button", { name: "Edit Traits filter" }),
    ).toBeDisabled();
    await minimum.fill("12");
    await expect(minimum).toBeFocused();
    await expect(minimum).toHaveValue("12");
    expect(page.url()).toBe(pendingUrl);
    release();
    await expect
      .poll(() => {
        const filter = new URL(page.url()).searchParams.get("filter");
        return filter && decodeFilterUrl(filter);
      })
      .toMatchObject({
        kind: "all_of",
        children: [kind, { ...firstBound, value: 12 }],
      });
    await expect(minimum).toBeFocused();
  } finally {
    release();
    await page.unrouteAll({ behavior: "wait" });
  }
});

test("filters, exact late activity, preview dismissal and Results remain usable", async ({
  page,
}, info) => {
  const ready = await page.request.get("/api/readiness");
  expect(ready.ok()).toBeTruthy();
  expect((await ready.json()).search_profiles).toEqual([
    expect.objectContaining({
      stored_vectors: true,
      assets_ready: false,
      usable: false,
    }),
  ]);
  await page.goto("/search");
  await showSearchFilters(page, info);
  const kind = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  await activate(kind, info);
  const choice = page.getByRole("button", { name: /^Kind: Creature, neutral;/ });
  await activate(choice, info);
  const close = page.getByRole("button", { name: "Close", exact: true });
  if (await close.isVisible()) await activate(close, info);
  else await page.keyboard.press("Escape");
  await expect(page.locator("[data-record-key]").first()).toBeVisible();
  await noPageOverflow(page);
  await page.goto(landedSearch);
  const host = page.locator(".reference-reader__scroll");
  await expect(host.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  expect(await host.evaluate((node) => node.scrollTop)).toBeGreaterThan(0);
  const outer = await page.evaluate(() => scrollY);
  await readThenBack(page, host, info, "Off-Guard", "close");
  expect(await page.evaluate(() => scrollY)).toBe(outer);
  const full = page.getByRole("link", { name: "Open full page", exact: true });
  expect(
    readUrl(new URL((await full.getAttribute("href"))!, page.url()), "focus"),
  ).toEqual(landing);
  await noPageOverflow(page);
  const results = page.getByRole("button", { name: "Results", exact: true });
  if (await results.isVisible()) {
    await activate(results, info);
    await expect(page.locator('[data-record-key][aria-current="true"]')).toBeFocused();
    await expect(page.getByRole("combobox", { name: "Search records" })).toBeVisible();
  }
});

test("standalone records scroll as pages from the gutter and keyboard", async ({
  page,
  browserName,
}, info) => {
  await page.goto(`/records/${sentinel}`);
  await expect(
    page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
  ).toBeVisible();
  // Playwright does not provide mouse-wheel input in mobile WebKit.
  if (browserName !== "webkit" || !info.project.use.isMobile) {
    await page.mouse.move(8, 320);
    await page.mouse.wheel(0, 600);
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(100);
    // The first zero-position sample can precede Home's native scroll completion.
    const homeScroll = await page.evaluateHandle(() => {
      const state = { finished: false };
      const finish = () => {
        if (scrollY !== 0) return;
        state.finished = true;
        document.removeEventListener("scrollend", finish);
      };
      document.addEventListener("scrollend", finish);
      return { state, cancel: () => document.removeEventListener("scrollend", finish) };
    });
    try {
      await page.keyboard.press("Home");
      await expect
        .poll(() => homeScroll.evaluate(({ state }) => state.finished))
        .toBe(true);
    } finally {
      await homeScroll.evaluate(({ cancel }) => cancel());
      await homeScroll.dispose();
    }
  } else {
    await page.keyboard.press("Home");
  }
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  await page.keyboard.press("PageDown");
  try {
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(100);
  } catch (error) {
    await info.attach("page-scroll-state", {
      contentType: "application/json",
      body: JSON.stringify(
        await page.evaluate(() => ({
          focused: document.hasFocus(),
          activeElement: document.activeElement?.outerHTML.slice(0, 500),
          scrollY,
          documentHeight: document.documentElement.scrollHeight,
          viewportHeight: innerHeight,
        })),
      ),
    });
    throw error;
  }
  expect(
    await page.locator(".record-view__pane").evaluate((node) => node.scrollTop),
  ).toBe(0);
  await noPageOverflow(page);
});

test("closing a reference with a feature-action tooltip preserves the owner viewport and position", async ({
  page,
}, info) => {
  await page.goto(
    `/records/${sentinel}?focus=${encodeReadingAddress(sentinel, landing, true)}`,
  );
  const host = page.locator(".record-view__pane");
  await expect(host.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  const activity = host.locator(".embedded-ability-reading__entry").filter({
    has: page.getByRole("heading", { name: /^Signal Pulse\b/ }),
  });
  const link = activity.getByRole("link", { name: "Off-Guard", exact: true });
  await link.scrollIntoViewIfNeeded();
  await link.focus();
  const readPosition = () =>
    host.evaluate((node) => ({ pane: node.scrollTop, page: scrollY }));
  const position = await readPosition();
  expect(Math.max(position.pane, position.page)).toBeGreaterThan(0);
  await link.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Off-Guard", exact: true });
  await waitForReferenceDrawer(drawer);
  const save = drawer.getByRole("button", { name: "Add to list", exact: true });
  await expectControlGaps(
    drawer.locator(
      ".record-reference__tools :is(.record-reference__kind, button, a[href])",
    ),
    8,
    4,
  );
  await save.focus();
  await save.hover();
  await expect(page.getByRole("tooltip", { name: "Add to list" })).toBeVisible();
  await page.evaluate(() => {
    const probe = { running: true, widths: [] as number[] };
    (
      window as typeof window & { referenceTransition: typeof probe }
    ).referenceTransition = probe;
    const sample = () => {
      if (!probe.running) return;
      probe.widths.push(Math.max(innerWidth, document.documentElement.scrollWidth));
      requestAnimationFrame(sample);
    };
    sample();
  });
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(drawer).toBeHidden();
  await expect(link).toBeFocused();
  const widths = await page.evaluate(async () => {
    await new Promise(requestAnimationFrame);
    const probe = (
      window as typeof window & {
        referenceTransition: { running: boolean; widths: number[] };
      }
    ).referenceTransition;
    probe.running = false;
    return probe.widths;
  });
  await info.attach("reference-transition-widths", {
    body: JSON.stringify(widths),
    contentType: "application/json",
  });
  expect(widths.length).toBeGreaterThan(1);
  expect(Math.max(...widths)).toBe(widths[0]);
  expect(Math.min(...widths)).toBe(widths[0]);
  await expect.poll(readPosition).toEqual(position);
  await noPageOverflow(page);
});

test("reference rank menus accept pointer selection and retain their trigger", async ({
  page,
}, info) => {
  await page.goto("/records/browser-rules:rule000000000001");
  const link = page.getByRole("link", { name: "Lantern Ward", exact: true });
  await activate(link, info);
  const drawer = page.getByRole("dialog", { name: "Lantern Ward", exact: true });
  await expect(drawer).toBeVisible();
  const changeRank = drawer.getByRole("button", { name: /: Change rank$/ });
  // This populated spell exercises the traits row; Battle Form has no traits.
  const traitsGap = () =>
    drawer.locator(".record-reference__header").evaluate((header) => {
      const title = header
        .querySelector(".record-reference__title")!
        .getBoundingClientRect();
      const traits = header
        .querySelector(".record-reference__metadata")!
        .getBoundingClientRect();
      return traits.top - title.bottom;
    });
  expect(await traitsGap()).toBeCloseTo(8, 1);
  const trigger = await changeRank.elementHandle();
  await activate(changeRank, info);
  await activate(page.getByRole("menuitem", { name: "Rank 4", exact: true }), info);
  await expect(drawer.getByText("Spell 4", { exact: true })).toBeVisible();
  expect(await traitsGap()).toBeCloseTo(8, 1);
  expect(await trigger!.evaluate((node) => node.isConnected)).toBe(true);
  await expect(changeRank).toBeFocused();
  const href = await drawer
    .getByRole("link", { name: "Open reference full page", exact: true })
    .getAttribute("href");
  expect(Number(new URL(href!, page.url()).searchParams.get("rank"))).toBe(4);
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(drawer).toBeHidden();
  await expect(link).toBeFocused();
  await noPageOverflow(page);
});

test("reference rank keyboard selection and Tab exit retain the reading context", async ({
  page,
}, info) => {
  await page.goto("/records/browser-rules:rule000000000001");
  await activate(page.getByRole("link", { name: "Lantern Ward", exact: true }), info);
  const drawer = page.getByRole("dialog", { name: "Lantern Ward", exact: true });
  const trigger = drawer.getByRole("button", { name: /: Change rank$/ });
  const menu = page.getByRole("menu", { name: "Spell rank", exact: true });
  await trigger.press("ArrowDown");
  await expect(page.getByRole("menuitem", { name: "Rank 2 (base)" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(
    page.getByRole("menuitem", { name: "Rank 3", exact: true }),
  ).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(drawer.getByText("Spell 3", { exact: true })).toBeVisible();
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  for (const key of ["Tab", "Shift+Tab"]) {
    await trigger.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Rank 2 (base)" })).toBeFocused();
    await page.keyboard.press(key);
    await expect(menu).toBeHidden();
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    await expect(trigger).not.toBeFocused();
    expect(await drawer.evaluate((node) => node.contains(document.activeElement))).toBe(
      true,
    );
  }
  await noPageOverflow(page);
});

test("list tags, editing and explicit Add survive constrained space", async ({
  page,
}, info) => {
  const name = `Device list ${info.project.name} ${Date.now()}`;
  const slug = name.toLowerCase().replace(/\s+/g, "-");
  const created = await page.request.post("/api/lists", {
    data: {
      slug,
      name,
      description: "Readable collection context. ".repeat(18),
      tags: Array.from({ length: 20 }, (_, index) => `Long review tag ${index + 1}`),
    },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  let releaseAdd: (() => void) | undefined;
  try {
    await page.goto(`/lists/${list.slug}`);
    await activate(
      page.getByRole("button", { name: "List actions", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Edit list", exact: true }),
      info,
    );
    const editor = page.getByRole("dialog", { name: "Edit list", exact: true });
    const description = "A retained description draft with a useful purpose.";
    const descriptionEditor = editor.getByRole("textbox", {
      name: "Description",
      exact: true,
    });
    await replaceMarkdown(descriptionEditor, description);
    await expect.poll(() => markdownSource(descriptionEditor)).toBe(description);
    await activate(editor.getByRole("button", { name: "Save", exact: true }), info);
    await expect(editor).toBeHidden();
    await expect(page).toHaveURL(new RegExp(`/lists/${list.slug}$`));
    const about = page.getByRole("button", { name: "About" });
    await activate(about, info);
    const aboutPanel = page.getByRole("dialog", { name: "About", exact: true });
    await expect(aboutPanel.getByText(description, { exact: true })).toBeVisible();
    const closeAbout = aboutPanel.getByRole("button", { name: "Close", exact: true });
    // WebKit can report a stable sliver before the drawer's entry motion starts.
    await expect(closeAbout).toBeInViewport({ ratio: 1 });
    await activate(closeAbout, info);
    await expect(aboutPanel).toBeHidden();
    await activate(
      page.getByRole("button", { name: "Add records", exact: true }),
      info,
    );
    const dialog = page.getByRole("dialog", { name: "Add records", exact: true });
    await expect(dialog).toBeVisible();
    if (info.project.name === "tablet-webkit") {
      await page.setViewportSize({ width: 844, height: 390 });
      // Select a fresh candidate after rotation. Reachable footer buttons alone
      // do not prove that the result rows have a usable scroll area.
      await expect
        .poll(() =>
          dialog
            .locator(".reference-results__scroll")
            .evaluate((node) => node.clientHeight),
        )
        .toBeGreaterThan(100);
    }
    const row = dialog.locator(`[data-record-key="${sentinel}"]`);
    await activate(row, info);
    await expect(
      dialog.getByRole("button", { name: "Add", exact: true }),
    ).toBeEnabled();
    const results = dialog.getByRole("button", { name: "Results", exact: true });
    if (await results.isVisible()) await activate(results, info);
    await dialog
      .getByRole("searchbox", { name: "Search records" })
      .fill("unfinished candidate note");
    if (info.project.name === "tablet-webkit") {
      await page.setViewportSize({ width: 768, height: 1024 });
      await page.setViewportSize({ width: 844, height: 390 });
      await expect(
        dialog.getByRole("searchbox", { name: "Search records" }),
      ).toHaveValue("unfinished candidate note");
    }
    // Reading alone must leave the list unchanged. Add is the durable action.
    expect(
      (
        await (
          await page.request.post(`/api/lists/${list.slug}/filter`, { data: {} })
        ).json()
      ).items,
    ).toHaveLength(0);
    let addArrived = false;
    const pendingAdd = new Promise<void>((resolve) => {
      releaseAdd = resolve;
    });
    await page.route(
      (url) => url.pathname === `/api/lists/${list.list_key}/items`,
      async (route) => {
        if (route.request().method() === "POST") {
          addArrived = true;
          await pendingAdd;
        }
        await route.continue();
      },
    );
    await activate(dialog.getByRole("button", { name: "Add", exact: true }), info);
    await expect.poll(() => addArrived).toBe(true);
    await expect(
      dialog.getByRole("button", { name: /^(loading )?Add$/ }),
    ).toBeDisabled();
    await expect(
      dialog.getByRole("button", { name: "Cancel", exact: true }),
    ).toBeDisabled();
    await expect(dialog.getByRole("searchbox", { name: "Search records" })).toHaveValue(
      "unfinished candidate note",
    );
    releaseAdd!();
    await expect(
      dialog.getByRole("status").filter({ hasText: "Added to list" }),
    ).toBeVisible();
    await expect(dialog.getByRole("searchbox", { name: "Search records" })).toHaveValue(
      "unfinished candidate note",
    );
    await expect(
      dialog.getByRole("button", { name: "Add", exact: true }),
    ).toBeDisabled();
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(dialog).toBeHidden();
    await noPageOverflow(page);
    await expect
      .poll(async () =>
        (
          await (
            await page.request.post(`/api/lists/${list.slug}/filter`, { data: {} })
          ).json()
        ).items.map((item: { record_key: string }) => item.record_key),
      )
      .toEqual([sentinel]);
  } finally {
    releaseAdd?.();
    expect(
      (await page.request.delete(`/api/lists/${list.list_key}`)).ok(),
    ).toBeTruthy();
  }
});

test("roster actions follow short content and stay visible while a long roster scrolls", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Roster layout ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  const add = page.getByRole("button", { name: "Add participants", exact: true });
  const participants = page.getByRole("region", { name: "Encounter participants" });
  const rows = participants.locator("[data-participant-key]");
  const open = () => page.goto(`/encounters/${encounter.slug}`);
  async function append(quantity: number) {
    const response = await addReviewedRecord(page.request, path, {
      data: { request_id: crypto.randomUUID(), record_ref: sentinel, quantity },
    });
    expect(response.ok()).toBeTruthy();
  }
  async function expectActionsNear(content: Locator) {
    await expect(content).toBeVisible();
    await expect(add).toBeInViewport();
    const row = (await content.boundingBox())!;
    const action = (await add.boundingBox())!;
    expect(action.y - (row.y + row.height)).toBeGreaterThanOrEqual(0);
    expect(action.y - (row.y + row.height)).toBeLessThanOrEqual(24);
  }
  try {
    await open();
    await expectActionsNear(
      participants.getByText("Add a participant or custom turn."),
    );
    await append(1);
    await open();
    await expectActionsNear(rows.first());

    await append(15);
    await open();
    await expect(rows).toHaveCount(16);
    const before = (await add.boundingBox())!;
    await participants.evaluate((element) => {
      element.scrollTop = element.scrollHeight;
    });
    await expect(rows.last()).toBeInViewport();
    await expect(add).toBeInViewport();
    expect((await add.boundingBox())!.y).toBeCloseTo(before.y, 0);
    expect(await participants.evaluate((element) => element.scrollTop)).toBeGreaterThan(
      0,
    );
  } finally {
    await page.request.delete(path);
  }
});

test("encounter strike controls send and display attack and damage variants", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Strike contract ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const added = await addReviewedRecord(page.request, path, {
      data: { request_id: crypto.randomUUID(), record_ref: sentinel, quantity: 1 },
    });
    expect(added.ok()).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    if ((page.viewportSize()?.width ?? 1440) < 768) {
      await activate(page.locator("[data-participant-key]").first(), info);
      await expect(page.getByRole("button", { name: "Back to roster" })).toBeVisible();
    }

    const roll = () =>
      page.waitForResponse((response) =>
        new URL(response.url()).pathname.endsWith("/strike-rolls"),
      );
    const attackResponse = roll();
    await activate(
      page.getByRole("button", { name: /^Strike Claw attack / }).first(),
      info,
    );
    const attack = await attackResponse;
    expect(attack.ok()).toBeTruthy();
    expect(attack.request().postDataJSON().action).toMatchObject({
      kind: "attack",
      attack_number: 1,
      mode: "normal",
    });
    expect((await attack.json()).result).toMatchObject({
      kind: "attack",
      attack: { total: expect.any(Number) },
      attack_modifier: expect.any(Number),
    });
    const attackDialog = page.getByRole("dialog", { name: "Claw · Attack" });
    await expect(
      attackDialog.getByRole("button", { name: "Target & checks" }),
    ).toBeEnabled();
    await activate(
      attackDialog.getByRole("button", { name: "Close", exact: true }),
      info,
    );

    const damageResponse = roll();
    await activate(
      page.getByRole("button", { name: "Roll Claw damage", exact: true }),
      info,
    );
    const damage = await damageResponse;
    expect(damage.ok()).toBeTruthy();
    expect(damage.request().postDataJSON().action).toEqual({ kind: "damage" });
    const { result } = await damage.json();
    expect(result).toMatchObject({ kind: "damage", damage_total: expect.any(Number) });
    await expect(
      page
        .getByRole("dialog", { name: "Claw · Damage" })
        .getByText(`Damage: ${result.damage_total}`, { exact: true }),
    ).toBeVisible();
  } finally {
    await page.request.delete(path);
  }
});

test("encounter references retain their owner, scroll and native destination", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Device encounter ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addReviewedRecord(page.request, path, {
          data: {
            request_id: crypto.randomUUID(),
            record_ref: sentinel,
            quantity: 1,
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    if ((page.viewportSize()?.width ?? 1440) < 768) {
      await activate(page.locator("[data-participant-key]").first(), info);
      await expect(page.getByRole("button", { name: "Back to roster" })).toBeVisible();
    }
    const originalSize = page.viewportSize()!;
    if (originalSize.width < 768)
      await page.setViewportSize({ width: originalSize.width, height: 560 });
    const construct = page
      .locator(".encounter-reference__identity")
      .getByRole("link", { name: "Construct", exact: true });
    await expect(construct).toBeVisible();
    // Set keyboard modality before focusing a link on touch-oriented WebKit.
    await page.keyboard.press("Tab");
    await construct.focus();
    await expect(construct).toBeFocused();
    await expect(construct).toHaveCSS("outline-style", "solid");
    const pulse = page.getByRole("link", { name: "Signal Pulse", exact: true });
    // Encounter abilities now read inline with bounded continuation. Exercise
    // that continuation before opening this deliberately late owned ability.
    await expect(
      page.getByRole("link", { name: "Lantern Technique 00", exact: true }),
    ).toBeVisible();
    for (const name of ["Lantern Technique 32", "Signal Pulse"]) {
      await page.evaluate(() => {
        document
          .querySelector('[aria-label="Continue reading abilities"]')
          ?.scrollIntoView({ block: "end" });
      });
      await expect(page.getByRole("link", { name, exact: true })).toBeAttached();
    }
    await activate(pulse, info);
    const content = page.getByLabel("Reference content", { exact: true });
    const drawer = page.getByRole("dialog", { name: /^Signal Pulse\b/ });
    await expect(drawer).toBeVisible();
    const ownerReturn = drawer.getByRole("link", {
      name: "Return to Atlas Sentinel",
      exact: true,
    });
    await expect(ownerReturn).toHaveCount(0);
    const host = page.locator(".record-preview-drawer__body");
    await expect(host).toBeVisible();
    const heading = drawer.getByRole("heading", { name: /^Signal Pulse\b/ });
    await expect(heading).toBeFocused();
    if (originalSize.width >= 768) {
      const mountedDrawer = await drawer.elementHandle();
      await page.setViewportSize({ width: 844, height: 390 });
      await expect
        .poll(async () => {
          const box = await drawer.boundingBox();
          return (
            !!box &&
            box.x >= -1 &&
            box.y >= -1 &&
            box.x + box.width <= 845 &&
            box.y + box.height <= 391
          );
        })
        .toBe(true);
      expect(await mountedDrawer!.evaluate((node) => node.isConnected)).toBe(true);
      await noPageOverflow(page);
    }
    await expect(heading).toBeFocused();
    const outer = await page.evaluate(() => scrollY);
    // Capture a real scroll position even when the nested reference is already visible.
    await host.evaluate((node) => {
      node.scrollTop = node.scrollHeight;
    });
    await readThenBack(page, host, info, "Signal Protocol");
    expect(await page.evaluate(() => scrollY)).toBe(outer);
    // A real captured scroll must not restart the same ability's initial landing.
    const position = await host.evaluate((node) => node.scrollTop);
    const scrollDelta = Math.min(200, position);
    expect(scrollDelta).toBeGreaterThan(0);
    await host.evaluate((node, delta) => {
      node.scrollTop -= delta;
    }, scrollDelta);
    await expect
      .poll(() => host.evaluate((node) => node.scrollTop))
      .toBeCloseTo(position - scrollDelta, 0);
    const full = page.getByRole("link", {
      name: "Open reference full page",
      exact: true,
    });
    expect(readUrl(new URL((await full.getAttribute("href"))!, page.url()))).toEqual(
      landing,
    );
    await expect(full).toBeInViewport();
    await page.screenshot({ path: info.outputPath("preview-toolbar.png") });
    if (!info.project.use.hasTouch) {
      // Scrolled record content must not intercept the toolbar above its viewport.
      await expect
        .poll(() =>
          full.evaluate((node) => {
            const box = node.getBoundingClientRect();
            return node.contains(
              document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2),
            );
          }),
        )
        .toBe(true);
      // Middle activation exercises the native link destination independently
      // of the host OS's Cmd/Ctrl convention. Component tests guard both modifiers.
      const opened = page.context().waitForEvent("page", { timeout: 5000 });
      await full.click({ button: "middle" });
      const other = await opened;
      // A native background tab can render while Chromium still reports a
      // pending navigation. Check the destination and usable content directly.
      await expect.poll(() => other.url()).toMatch(/\/records\/browser-actors:/);
      await expect(
        other.getByRole("heading", { name: /^Signal Pulse\b/ }),
      ).toBeVisible();
      expect(readUrl(new URL(other.url()))).toEqual(landing);
      await expect(page).toHaveURL(new RegExp(`/encounters/${encounter.slug}$`));
      await other.close();
    }
    await activate(
      page.getByRole("button", {
        name: "Close reference preview",
        exact: true,
      }),
      info,
    );
    await expect(content).toBeHidden();
    await expect(
      page.getByRole("link", { name: "Signal Pulse", exact: true }),
    ).toBeFocused();
    await page.setViewportSize(originalSize);
    await activate(page.getByRole("button", { name: "Edit HP", exact: true }), info);
    const hpDialog = page.getByRole("dialog", { name: "Edit HP", exact: true });
    const hp = hpDialog.getByRole("textbox", { name: "Current HP", exact: true });
    await expect(hp).toHaveValue("60");
    let writes = 0;
    page.on("request", (request) => {
      if (
        request.method() === "POST" &&
        new URL(request.url()).pathname.startsWith(`${path}/participants/`) &&
        new URL(request.url()).pathname.endsWith("/hp")
      )
        writes++;
    });
    const detailRead = (url: URL) =>
      url.pathname === path || url.pathname === `/api/encounters/${encounter.slug}`;
    // Transport failure only: keep real requests, mutations and DTOs. Never
    // replace readiness, source data or a successful backend response.
    await page.route(detailRead, (route) => route.abort("failed"));
    await hp.fill("55");
    await activate(hpDialog.getByRole("button", { name: "Save", exact: true }), info);
    const feedback = hpDialog
      .getByRole("status")
      .filter({ hasText: "Saved, but the encounter could not refresh" });
    await expect(feedback).toBeVisible();
    const settingsAction = page.getByRole("button", {
      name: "Encounter actions",
      exact: true,
    });
    await expect(settingsAction).toBeVisible();
    await expect(settingsAction).toBeDisabled();
    expect(writes).toBe(1);
    await page.unroute(detailRead);
    await activate(
      hpDialog.getByRole("button", { name: "Retry encounter refresh" }),
      info,
    );
    await expect(feedback).toBeHidden();
    await expect(hpDialog).toBeHidden();
    await expect(page.getByLabel("HP summary", { exact: true })).toHaveText("55/60");
    expect(writes).toBe(1);
    await noPageOverflow(page);
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("the narrow inspector returns from initiative to the available turn action", async ({
  page,
}, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const created = await page.request.post("/api/encounters", {
    data: { name: `Inspector initiative ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const added = await addReviewedRecord(page.request, path, {
      data: { request_id: crypto.randomUUID(), record_ref: sentinel, quantity: 1 },
    });
    expect(added.ok()).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(page.locator("[data-participant-key]").first(), info);
    const toolbar = page.locator(".encounter-mobile-navigation");
    const roll = toolbar.getByRole("button", { name: "Roll initiative" });
    await activate(roll, info);
    const dialog = page.getByRole("dialog", { name: "Initiative", exact: true });
    const close = dialog.getByRole("button", { name: "Close", exact: true }).last();
    await activate(close, info);
    await expect(roll).toBeFocused();
    await activate(roll, info);
    const total = dialog.getByRole("textbox", { name: /initiative total$/ });
    await total.fill("17");
    await total.press("Enter");
    const start = toolbar.getByRole("button", { name: "Start turn" });
    await expect(start).toBeEnabled();
    await activate(close, info);
    await expect(start).toBeFocused();
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("encounter roster, repeated Add, settings focus and HP intents survive narrow layouts", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Workflow ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addReviewedRecord(page.request, path, {
          data: {
            request_id: crypto.randomUUID(),
            record_ref: sentinel,
            quantity: 8,
            initiative: 12,
          },
        })
      ).ok(),
    ).toBeTruthy();
    for (const [index, name] of [
      "Mira",
      "Tamsin the Lantern Keeper",
      "Corin",
      "Vel",
    ].entries()) {
      expect(
        (
          await addEncounterPc(page, path, {
            data: {
              display_name: name,
              max_hp: 40,
              initiative: 20 - index,
            },
          })
        ).ok(),
      ).toBeTruthy();
    }
    await page.goto(`/encounters/${encounter.slug}`);
    const row = page
      .locator("[data-participant-key]")
      .filter({ hasText: "Tamsin the Lantern Keeper" });
    await row.scrollIntoViewIfNeeded();
    if (info.project.use.hasTouch) await row.tap();
    else {
      await row.focus();
      await page.keyboard.press("Enter");
    }
    await expect(page.getByLabel("HP summary", { exact: true })).toBeVisible();
    const back = page.getByRole("button", { name: "Back to roster", exact: true });
    if (page.viewportSize()!.width < 768) {
      await expect(back).toBeVisible();
      await expect(
        page.getByRole("button", { name: "Start turn", exact: true }),
      ).toBeEnabled();
      await expectParticipantWidth(page);
      await activate(back, info);
      await expect(row).toBeFocused();
      await expect(row).toBeInViewport();
    }
    const handle = page.getByRole("button", {
      name: "Reorder Tamsin the Lantern Keeper",
      exact: true,
    });
    await handle.focus();
    await page.keyboard.press("Space");
    await expect(handle).toHaveAttribute("aria-pressed", "true");
    const beforeMove = await (await page.request.get(path)).json();
    const targetKey = beforeMove.participants[0].participant_key;
    await page.keyboard.press("ArrowUp");
    await expect(
      page.getByRole("status").filter({ hasText: `droppable area ${targetKey}.` }),
    ).toBeVisible();
    await page.keyboard.press("Space");
    await expect
      .poll(async () => {
        const response = await page.request.get(path);
        const view = await response.json();
        return view.participants
          .map((participant: { display_name: string }) => participant.display_name)
          .indexOf("Tamsin the Lantern Keeper");
      })
      .toBe(0);
    await expect(
      page.getByRole("button", { name: "Add participants", exact: true }),
    ).toBeEnabled();
    await activate(
      page.getByRole("button", { name: "Add participants", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Enter manually", exact: true }),
      info,
    );
    await activate(
      page
        .getByRole("dialog", { name: "Add PC", exact: true })
        .getByRole("button", { name: "Cancel", exact: true }),
      info,
    );
    await activate(
      page.getByRole("button", { name: "Encounter actions", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Edit encounter", exact: true }),
      info,
    );
    const settings = page.getByRole("dialog", {
      name: "Settings",
      exact: true,
    });
    await activate(settings.locator("label").filter({ hasText: /^Name$/ }), info);
    await expect(
      settings.getByRole("textbox", { name: /^(?:\*\s*)?Name$/ }),
    ).toBeFocused();
    await activate(settings.getByRole("button", { name: "Cancel", exact: true }), info);
    await activate(
      page.getByRole("button", { name: "Add participants", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Add creature or hazard…", exact: true }),
      info,
    );
    const picker = page.getByRole("dialog", {
      name: "Add creature or hazard",
      exact: true,
    });
    // WebKit can complete a tap while the modal's opening transform still moves its target.
    await expect(picker).toBeVisible();
    await expect(picker).not.toHaveClass(/ant-zoom/);
    await activate(picker.locator(`[data-record-key="${sentinel}"]`).first(), info);
    await expect(
      picker.getByRole("button", { name: "Add", exact: true }),
    ).toBeEnabled();
    const originalViewport = page.viewportSize()!;
    await page.setViewportSize({ width: 390, height: 480 });
    await expect(
      picker.getByRole("button", { name: "Done", exact: true }),
    ).toBeInViewport();
    await expect(
      picker.getByRole("button", { name: "Add", exact: true }),
    ).toBeInViewport();
    await noPageOverflow(page);
    await page.setViewportSize(originalViewport);
    await picker.getByLabel("Quantity", { exact: true }).fill("2");
    await activate(picker.getByRole("button", { name: "Add", exact: true }), info);
    await expect(
      picker.getByRole("status").filter({ hasText: "Added 2 × Atlas Sentinel" }),
    ).toBeVisible();
    await expect(picker.getByLabel("Quantity", { exact: true })).toHaveValue("1");
    await expect(
      picker.getByRole("button", { name: "Add", exact: true }),
    ).toBeEnabled();
    await activate(picker.getByRole("button", { name: "Add", exact: true }), info);
    await expect(
      picker.getByRole("status").filter({ hasText: "Added 1 × Atlas Sentinel" }),
    ).toBeVisible();
    await activate(
      picker.getByRole("button", { name: "Clear selection", exact: true }),
      info,
    );
    await expect(
      picker.locator(`[data-record-key="${sentinel}"]`).first(),
    ).toBeFocused();
    await expect(
      picker.getByRole("button", { name: "Add", exact: true }),
    ).toBeDisabled();
    await activate(picker.getByRole("button", { name: "Done", exact: true }), info);
    if (originalViewport.width < 768) await activate(row, info);
    await activate(page.getByRole("button", { name: "Start turn", exact: true }), info);
    await expect(
      page.getByRole("button", { name: "Next turn", exact: true }),
    ).toBeEnabled();
    await expect
      .poll(
        async () =>
          (await (await page.request.get(path)).json()).current_turn_participant_key,
      )
      .toBeTruthy();
    const view = await (await page.request.get(path)).json();
    await expect(
      page.locator(".encounter-record-pane").getByRole("heading", {
        name: view.participants.find(
          (p: { participant_key: string }) =>
            p.participant_key === view.current_turn_participant_key,
        ).display_name,
        exact: true,
      }),
    ).toBeVisible();
    const amount = page.getByRole("textbox", { name: "HP change", exact: true });
    await amount.fill("-4 - 2");
    await amount.press("Enter");
    await expect(page.getByLabel("HP summary", { exact: true })).toHaveText("34/40");
    await expect(amount).toHaveValue("");
    await expect(amount).toBeFocused();
    await amount.fill("4 + 2");
    await amount.press("Enter");
    await expect(page.getByLabel("HP summary", { exact: true })).toHaveText("40/40");
    await expect(amount).toHaveValue("");
    await expect(amount).toBeFocused();
    await amount.fill("4 + 2");
    await activate(page.getByRole("button", { name: "Damage", exact: true }), info);
    await expect(page.getByLabel("HP summary", { exact: true })).toHaveText("34/40");
    if ((page.viewportSize()?.width ?? 1440) >= 768)
      await page.setViewportSize({ width: 320, height: 700 });
    await expect(back).toBeVisible();
    await expectParticipantWidth(page);
    await noPageOverflow(page);
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

async function expectParticipantWidth(page: Page) {
  // Visibility and document overflow do not catch a contained flex item
  // collapsing to its padding while its parent remains full width.
  await expect
    .poll(async () => {
      const reader = await page.locator(".encounter-record-pane").boundingBox();
      const parent = await page.locator(".workspace-pane--results").boundingBox();
      if (!reader || !parent || parent.width === 0) return 0;
      return reader.width / parent.width;
    })
    .toBeGreaterThan(0.95);
  const reader = (await page.locator(".encounter-record-pane").boundingBox())!;
  const viewport = page.viewportSize()!;
  expect(reader.width).toBeGreaterThan(viewport.width * 0.8);
  expect(reader.x).toBeGreaterThanOrEqual(0);
  expect(reader.x + reader.width).toBeLessThanOrEqual(viewport.width + 1);
}

test("named parties add everyone directly and archive views stay separate", async ({
  page,
}, info) => {
  const name = `Device party ${info.project.name} ${Date.now()}`;
  const created = await page.request.post("/api/encounters", { data: { name } });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  let partyKey: string | undefined;
  try {
    await page.goto("/characters");
    await activate(page.getByRole("button", { name: "Characters", exact: true }), info);
    await activate(
      page
        .getByRole("menu", { name: "Characters" })
        .getByRole("link", { name: "Parties", exact: true }),
      info,
    );
    await activate(page.getByRole("button", { name: "New party", exact: true }), info);
    let editor = page.getByRole("dialog", { name: "New party", exact: true });
    await activate(editor.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(
      page.getByRole("button", { name: "New party", exact: true }),
    ).toBeFocused();
    await activate(page.getByRole("button", { name: "New party", exact: true }), info);
    editor = page.getByRole("dialog", { name: "New party", exact: true });
    await editor.getByLabel("Party name", { exact: true }).fill(name);
    await activate(
      editor.getByRole("button", { name: "Create party", exact: true }),
      info,
    );
    await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
    partyKey = new URL(page.url()).pathname.split("/").filter(Boolean).at(-1)!;
    for (const pc of ["Aster", "Bram", "Cora", "Dain"]) {
      await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
      await activate(
        page.getByRole("menuitem", { name: "Enter manually", exact: true }),
        info,
      );
      const entry = page.locator(".character-inline-editor");
      await entry.getByLabel("Name", { exact: true }).fill(pc);
      await entry.getByLabel("Level", { exact: true }).fill("5");
      await activate(
        entry.getByRole("button", { name: "Add to party", exact: true }),
        info,
      );
      await expect(
        page.getByRole("table").getByRole("link", { name: pc, exact: true }),
      ).toBeVisible();
    }
    await noPageOverflow(page);
    await activate(
      page.getByRole("button", { name: "Party actions", exact: true }),
      info,
    );
    const deletion = page.getByRole("menuitem", { name: "Delete party", exact: true });
    await expect(deletion).toBeInViewport();
    const deletionBounds = (await deletion.boundingBox())!;
    expect(deletionBounds.x).toBeGreaterThanOrEqual(0);
    expect(deletionBounds.x + deletionBounds.width).toBeLessThanOrEqual(
      page.viewportSize()!.width + 1,
    );
    await page.keyboard.press("Escape");
    await page.goto(`/encounters/${encounter.slug}`);
    const add = page.getByRole("button", { name: "Add participants", exact: true });
    if (!info.project.use.hasTouch) {
      await expect(add).toBeEnabled();
      await add.focus();
      await expect(add).toBeFocused();
      await page.keyboard.press("Enter");
      await expect(
        page.getByRole("menu", { name: "Add participants", exact: true }),
      ).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(
        page.getByRole("menu", { name: "Add participants", exact: true }),
      ).toBeHidden();
      await expect(add).toBeFocused();
    }
    await activate(add, info);
    const item = page.getByRole("menuitem", { name: new RegExp(`${name}.*Aster`) });
    await expect(item).toBeEnabled();
    await activate(item, info);
    await expect(
      page.getByRole("dialog", { name: "Add Party", exact: true }),
    ).toHaveCount(0);
    await expect(page.locator("[data-participant-key]")).toHaveCount(4);
    const detail = await (await page.request.get(path)).json();
    expect(
      detail.participants.map((p: { display_name: string }) => p.display_name),
    ).toEqual(["Aster", "Bram", "Cora", "Dain"]);
    expect(
      detail.participants.every(
        (p: { level_override?: number }) => p.level_override === 5,
      ),
    ).toBe(true);
    expect(
      detail.participants.every(
        (p: { max_hp?: number; current_hp?: number; initiative?: number }) =>
          p.max_hp == null && p.current_hp == null && p.initiative == null,
      ),
    ).toBe(true);
    await noPageOverflow(page);
    await activate(
      page.getByRole("button", { name: "Remove Dain", exact: true }),
      info,
    );
    await expect(
      page.getByRole("dialog", { name: "Remove Dain?", exact: true }),
    ).toHaveCount(0);
    await expect(page.locator("[data-participant-key]")).toHaveCount(3);
    await page.reload();
    await expect(page.locator("[data-participant-key]")).toHaveCount(3);
    await expect(
      page.locator("[data-participant-key]").filter({ hasText: "Dain" }),
    ).toHaveCount(0);
    await activate(page.getByRole("button", { name: "Encounter actions" }), info);
    await activate(page.getByRole("menuitem", { name: "Archive encounter" }), info);
    await activate(page.getByRole("button", { name: "Encounter actions" }), info);
    await expect(
      page.getByRole("menuitem", { name: "Restore encounter" }),
    ).toBeVisible();
    await page.goto("/encounters");
    await expect(
      page.getByRole("tab", { name: "Active", exact: true }),
    ).toHaveAttribute("aria-selected", "true");
    await expect(page.getByRole("link", { name, exact: true })).toHaveCount(0);
    await activate(page.getByRole("tab", { name: "Archived", exact: true }), info);
    await expect(page.getByRole("link", { name, exact: true })).toBeVisible();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(path);
    if (partyKey) {
      const response = await page.request.get(`/api/parties/${partyKey}`);
      if (response.ok()) {
        const party = await response.json();
        for (const member of party.members) {
          await page.request.delete(`/api/characters/${member.character_key}`, {
            data: { expected_revision: member.character_revision },
          });
        }
        const latest = await (await page.request.get("/api/parties")).json();
        await page.request.delete(`/api/parties/${partyKey}`, {
          data: {
            expected_revision: latest.parties.find(
              (p: { party_key: string }) => p.party_key === partyKey,
            ).revision,
          },
        });
      }
    }
  }
});

test("list entry notes stay beneath the reader and removal confirms in place", async ({
  page,
}, info) => {
  const slug = `note-review-${info.project.name}-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Note review" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
      data: {
        record_ref: sentinel,
        note: "A useful guardian for the garden",
      },
    });
    expect(added.ok()).toBeTruthy();
    await page.goto(`/lists/${slug}/records/${sentinel}`);
    const footer = page.getByRole("region", { name: "List entry note" });
    await expect(footer.getByText("A useful guardian for the garden")).toBeVisible();
    const before = await footer.boundingBox();
    const reader = page.locator(".list-workspace .reference-reader__scroll");
    await reader.evaluate((node) => {
      node.scrollTop = node.scrollHeight;
    });
    expect(await reader.evaluate((node) => node.scrollTop)).toBeGreaterThan(0);
    const after = await footer.boundingBox();
    expect(Math.abs(after!.y - before!.y)).toBeLessThan(2);
    await activate(footer.getByRole("button", { name: "Edit", exact: true }), info);
    await footer
      .getByRole("textbox", { name: "Note", exact: true })
      .fill("An ally who remembers the party");
    await activate(footer.getByRole("button", { name: "Save", exact: true }), info);
    await expect(footer.getByText("An ally who remembers the party")).toBeVisible();
    await page.screenshot({ path: info.outputPath("note-footer.png") });
    await expect(
      footer.getByRole("button", { name: "Edit", exact: true }),
    ).toBeFocused();
    await noPageOverflow(page);
    const results = page.getByRole("button", { name: "Results", exact: true });
    if (await results.isVisible()) await activate(results, info);
    const remove = page.getByRole("button", {
      name: "Remove Atlas Sentinel",
      exact: true,
    });
    const box = await remove.boundingBox();
    expect(box!.width).toBeGreaterThanOrEqual(44);
    expect(box!.height).toBeGreaterThanOrEqual(44);
    await activate(remove, info);
    await expect(page.getByText("Remove from list?", { exact: true })).toBeVisible();
    await activate(page.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(page.getByText("Remove from list?", { exact: true })).toBeHidden();
    await expect(remove).toBeFocused();
    await activate(remove, info);
    await activate(page.getByRole("button", { name: "Remove", exact: true }), info);
    await expect(remove).toBeHidden();
    expect(
      (
        await (
          await page.request.post(`/api/lists/${list.list_key}/filter`, { data: {} })
        ).json()
      ).items,
    ).toHaveLength(0);
  } finally {
    expect(
      (await page.request.delete(`/api/lists/${list.list_key}`)).ok(),
    ).toBeTruthy();
  }
});

test(
  "Search page URLs reload, copy and traverse explicit pagination history",
  { tag: "@engine" },
  async ({ page, context }, info) => {
    const filter = new URL(landedSearch, "http://localhost").searchParams.get(
      "filter",
    )!;
    await page.goto(`/search?filter=${encodeURIComponent(filter)}&limit=5&page=4`);
    const current = page.getByRole("textbox", { name: "Current page", exact: true });
    await expect(current).toHaveValue("4");
    const next = page.getByRole("button", { name: "Next page", exact: true });
    await expect(next).toBeEnabled();
    await activate(next, info);
    await expect(page).toHaveURL((url) => url.searchParams.get("page") === "5");
    await expect(current).toHaveValue("5");
    await expect(next).toBeEnabled();
    const copied = page.url();
    await page.goBack();
    await expect(current).toHaveValue("4");
    await expect(page).toHaveURL((url) => url.searchParams.get("page") === "4");
    await page.goForward();
    await expect(current).toHaveValue("5");
    await page.reload();
    await expect(current).toHaveValue("5");
    const other = await context.newPage();
    await other.goto(copied);
    await expect(
      other.getByRole("textbox", { name: "Current page", exact: true }),
    ).toHaveValue("5");
    await other.close();
    await noPageOverflow(page);
  },
);

test(
  "list-index query and included/excluded tags survive reload and copied links",
  { tag: "@engine" },
  async ({ page, context }) => {
    const suffixId = Date.now();
    const prefix = `url-index-${suffixId}`;
    const created: string[] = [];
    try {
      for (const [suffix, tags] of [
        ["keep", ["review"]],
        ["hide", ["review", "retired"]],
        ["untagged", []],
        ["unrelated", ["review"]],
      ] as const) {
        const response = await page.request.post("/api/lists", {
          data: {
            slug: `${prefix}-${suffix}`,
            name:
              suffix === "unrelated"
                ? `Other directory entry ${suffixId}`
                : `${prefix} ${suffix}`,
            tags,
          },
        });
        expect(response.ok()).toBeTruthy();
        const { list } = await response.json();
        created.push(list.list_key);
      }
      await page.goto(`/lists?q=${prefix}&tag=review&exclude_tag=retired`);
      const expectFilteredLists = async (view: Page) => {
        await expect(
          view.getByRole("textbox", { name: "Search saved lists" }),
        ).toHaveValue(prefix);
        await expect(view.locator(`a[href="/lists/${prefix}-keep"]`)).toBeVisible();
        for (const suffix of ["hide", "untagged", "unrelated"])
          await expect(
            view.locator(`a[href="/lists/${prefix}-${suffix}"]`),
          ).toHaveCount(0);
      };
      await expectFilteredLists(page);
      const copied = page.url();
      await page.reload();
      await expectFilteredLists(page);
      const other = await context.newPage();
      await other.goto(copied);
      await expectFilteredLists(other);
      await other.close();
    } finally {
      for (const key of created) await page.request.delete(`/api/lists/${key}`);
    }
  },
);

test(
  "encounter archive actions retain the current turn across tabs and reload",
  { tag: "@engine" },
  async ({ page }, info) => {
    const name = `Turn review ${info.project.name} ${Date.now()}`;
    const created = await page.request.post("/api/encounters", { data: { name } });
    expect(created.ok()).toBeTruthy();
    const { encounter } = await created.json();
    const path = `/api/encounters/${encounter.encounter_key}`;
    const active = page.getByRole("tab", { name: /\bActive$/ });
    const archived = page.getByRole("tab", { name: /\bArchived$/ });
    const title = page.getByRole("link", { name, exact: true });
    try {
      await page.goto("/encounters");
      const row = page.getByRole("row").filter({ has: title });
      await expect(row).toBeVisible();
      await expect(row).not.toContainText(/Round 1|Draft|Preparing/);
      expect(
        (
          await addEncounterPc(page, path, {
            data: { display_name: "Meris", initiative: 20, max_hp: 24, current_hp: 17 },
          })
        ).ok(),
      ).toBeTruthy();
      const detail = await (await page.request.get(path)).json();
      const actor = detail.participants[0].participant_key;
      expect(
        (
          await page.request.post(`${path}/turn`, { data: { participant_key: actor } })
        ).ok(),
      ).toBeTruthy();
      await page.reload();
      await page.getByRole("textbox", { name: "Search encounters" }).fill(name);
      const turn = "Round 1 · Meris’s turn";
      await expect(row).toContainText(turn);
      const menu = row.getByRole("button", { name: `More actions for ${name}` });
      if (info.project.use.hasTouch) await menu.tap();
      else {
        await menu.focus();
        await menu.press("Enter");
      }
      const archiveItem = page.getByRole("menuitem", { name: "Archive encounter" });
      if (info.project.use.hasTouch) await archiveItem.tap();
      else {
        await expect(archiveItem).toBeFocused();
        await archiveItem.press("Enter");
      }
      await expect(title).toHaveCount(0);
      await expect(active).toHaveAttribute("aria-selected", "true");
      if (!info.project.use.hasTouch) await expect(active).toBeFocused();
      await activate(archived, info);
      await expect(page).toHaveURL(
        (url) => url.searchParams.get("view") === "archived",
      );
      await expect(row).toContainText(turn);
      await page.goBack();
      await expect(active).toHaveAttribute("aria-selected", "true");
      await expect(page).toHaveURL((url) => !url.searchParams.has("view"));
      await page.goForward();
      await page.reload();
      await expect(archived).toHaveAttribute("aria-selected", "true");
      await expect(row).toContainText(turn);
      await page.screenshot({ path: info.outputPath("archived-encounter-index.png") });
      await activate(title, info);
      await expect(page.locator(".encounter-roster__turn-summary")).toHaveText(turn);
      await expect(
        page.getByRole("button", { name: "Next turn", exact: true }),
      ).toBeEnabled();
      const actions = page.getByRole("button", { name: "Encounter actions" });
      await activate(actions, info);
      await activate(page.getByRole("menuitem", { name: "Restore encounter" }), info);
      await activate(actions, info);
      await expect(
        page.getByRole("menuitem", { name: "Archive encounter" }),
      ).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.locator(".encounter-roster__turn-summary")).toHaveText(turn);
      await page.screenshot({ path: info.outputPath("restored-encounter-turn.png") });
      const restored = await (await page.request.get(path)).json();
      expect(restored.encounter.archived).toBe(false);
      expect(restored.current_turn_participant_key).toBe(actor);
      expect(restored.participants[0].current_hp).toBe(17);
      await page.goto("/encounters");
      await expect(row).toContainText(turn);
      await noPageOverflow(page);
      await page.goto(`/records/${sentinel}`);
      await activate(
        page.getByRole("button", { name: "Add to list or encounter" }),
        info,
      );
      const picker = page.getByRole("dialog", { name: "Add to…" });
      await activate(picker.getByRole("tab", { name: "Encounters" }), info);
      const choices = picker.getByRole("combobox", { name: "Encounter" });
      await expect(choices).toBeEnabled();
      await activate(choices, info);
      await choices.fill(name);
      await activate(page.getByText(name, { exact: true }).last(), info);
      await expect(picker.getByTitle(name, { exact: true })).toBeVisible();
      await noPageOverflow(page);
    } finally {
      await page.request.delete(path);
    }
  },
);

test(
  "unreadable saved-list filters recover to idle Search without changing saved data",
  { tag: "@engine" },
  async ({ page }) => {
    const slug = `url-recovery-${Date.now()}`;
    const created = await page.request.post("/api/lists", {
      data: { slug, name: slug, tags: ["review"] },
    });
    expect(created.ok()).toBeTruthy();
    const { list } = await created.json();
    try {
      expect(
        (
          await page.request.post(`/api/lists/${list.list_key}/items`, {
            data: { record_ref: sentinel },
          })
        ).ok(),
      ).toBeTruthy();
      const before = await (
        await page.request.post(`/api/lists/${slug}/filter`, { data: {} })
      ).json();
      const executed: string[] = [];
      page.on("request", (request) => {
        if (
          request.method() === "POST" &&
          (request.url().endsWith("/api/search/page") ||
            request.url().endsWith(`/api/lists/${slug}/filter`) ||
            request.url().endsWith(`/api/lists/${list.list_key}/filter`))
        )
          executed.push(request.url());
      });
      await page.goto(
        `/lists/${slug}/records/${sentinel}?q=patrol&filter=2.obsolete&record_view=explore`,
      );
      await expect(
        page.getByText("This link couldn’t be restored. Search has been reset.", {
          exact: true,
        }),
      ).toBeVisible();
      await expect(page).toHaveURL(
        (url) => url.pathname === "/search" && url.search === "",
      );
      await expect(
        page.getByRole("combobox", { name: "Search records", exact: true }),
      ).toHaveValue("");
      await expect(page.locator("[data-record-key]")).toHaveCount(0);
      expect(executed).toEqual([]);
      const after = await (
        await page.request.post(`/api/lists/${slug}/filter`, { data: {} })
      ).json();
      expect(after).toEqual(before);
    } finally {
      await page.request.delete(`/api/lists/${list.list_key}`);
    }
  },
);

test("invalid reading recovery stays readable and actionable on narrow screens", async ({
  page,
}, info) => {
  const filter = new URL(landedSearch, "http://localhost").searchParams.get("filter")!;
  await page.goto(
    `/search/records/${sentinel}?filter=${encodeURIComponent(filter)}&at=99.bad`,
  );
  const alert = page.getByRole("alert");
  await expect(alert).toContainText("This link couldn’t be restored");
  const message = page.getByText(
    "This record link uses an unsupported address version.",
    { exact: true },
  );
  await expect(message).toBeVisible();
  const width = page.viewportSize()!.width;
  const messageBox = await message.boundingBox();
  expect(messageBox!.width).toBeGreaterThan(Math.min(160, width / 2));
  const openRecord = page.getByRole("link", { name: "Open record", exact: true });
  const results = page.getByRole("link", { name: "Return to results", exact: true });
  const search = page.getByRole("link", { name: "Open Search", exact: true });
  for (const link of [openRecord, results, search]) await expect(link).toBeInViewport();
  expect(new URL((await openRecord.getAttribute("href"))!, page.url()).pathname).toBe(
    `/records/${sentinel}`,
  );
  await noPageOverflow(page);
  await activate(results, info);
  await expect(page).toHaveURL(
    (url) =>
      url.pathname === "/search" &&
      url.searchParams.get("filter") === filter &&
      !url.searchParams.has("at"),
  );
  await expect(message).toHaveCount(0);
  await expect(page.locator("#atlas-main")).toBeFocused();
});

test("create-and-add keeps the footer aligned and keyboard actions reachable", async ({
  page,
}, info) => {
  const suffix = `${info.project.name}-${Date.now()}`;
  const listResponse = await page.request.post("/api/lists", {
    data: { slug: `picker-${suffix}`, name: `Picker ${suffix}`, tags: [] },
  });
  expect(listResponse.ok()).toBeTruthy();
  const { list } = await listResponse.json();
  const encounterResponse = await page.request.post("/api/encounters", {
    data: { name: `Picker ${suffix}` },
  });
  expect(encounterResponse.ok()).toBeTruthy();
  const { encounter } = await encounterResponse.json();
  try {
    await page.goto(`/records/${sentinel}`);
    const trigger = page.getByRole("button", {
      name: "Add to list or encounter",
      exact: true,
    });
    for (const kind of ["list", "encounter"]) {
      await activate(trigger, info);
      const dialog = page.getByRole("dialog", { name: "Add to…", exact: true });
      if (kind === "encounter")
        await activate(
          dialog.getByRole("tab", { name: "Encounters", exact: true }),
          info,
        );
      await activate(
        dialog.getByRole("button", { name: `New ${kind}`, exact: true }),
        info,
      );
      const name = dialog.getByRole("textbox", {
        name: new RegExp(`New ${kind} name$`),
      });
      await expect(name).toBeFocused();
      await name.fill("Retained destination idea");
      const existing = dialog.getByRole("button", {
        name: `Choose existing ${kind}`,
        exact: true,
      });
      const cancel = dialog.getByRole("button", { name: "Cancel", exact: true });
      const create = dialog.getByRole("button", { name: "Create & add", exact: true });
      // Native keyboard order is sampled by the desktop project. Touch
      // contexts exercise these same controls with actual taps below.
      if (!info.project.use.hasTouch) {
        await name.press("Tab");
        const tags = dialog.getByRole("combobox", { name: "Tags" });
        await expect(tags).toBeFocused();
        await tags.press("Tab");
        if (kind === "list") {
          const disclosure = dialog.getByRole("button", { name: "Add a note" });
          await expect(disclosure).toBeFocused();
          await disclosure.press("Tab");
        } else {
          const adjustment = dialog.getByRole("combobox", { name: "Adjustment" });
          const quantity = dialog.getByRole("spinbutton", { name: "Quantity" });
          await expect(adjustment).toBeFocused();
          await adjustment.press("Tab");
          await expect(quantity).toBeFocused();
          await quantity.press("Tab");
        }
        await expect(existing).toBeFocused();
        await existing.press("Tab");
        await expect(cancel).toBeFocused();
        await cancel.press("Tab");
        await expect(create).toBeFocused();
      }
      const boxes = await Promise.all(
        [existing, cancel, create].map((control) => control.boundingBox()),
      );
      const [backBox, cancelBox, createBox] = boxes.map((box) => box!);
      expect(backBox.height).toBe(cancelBox.height);
      expect(cancelBox.height).toBe(createBox.height);
      expect(cancelBox.y).toBe(createBox.y);
      if (page.viewportSize()!.width >= 700) expect(backBox.y).toBe(cancelBox.y);
      await noPageOverflow(page);
      await activate(existing, info);
      await expect(
        dialog.getByRole("combobox", {
          name: kind === "list" ? "Saved list" : "Encounter",
          exact: true,
        }),
      ).toBeFocused();
      await activate(
        dialog.getByRole("button", { name: `New ${kind}`, exact: true }),
        info,
      );
      await expect(name).toHaveValue("Retained destination idea");
      await activate(cancel, info);
      await expect(dialog.getByRole("button", { name: "Keep editing" })).toBeFocused();
      await activate(dialog.getByRole("button", { name: "Discard" }), info);
      await expect(dialog).toBeHidden();
      await expect(trigger).toBeFocused();
    }
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
  }
});

test("Search linked previews add the linked record and retain the reading context", async ({
  page,
}, info) => {
  const name = `Linked preview ${info.project.name}-${Date.now()}`;
  const response = await page.request.post("/api/lists", {
    data: { slug: `linked-preview-${Date.now()}`, name, tags: [] },
  });
  expect(response.ok()).toBeTruthy();
  const { list } = await response.json();
  let completed = false;
  try {
    await page.goto(landedSearch);
    const host = page.locator(".reference-reader__scroll");
    const link = host.getByRole("link", { name: "Off-Guard", exact: true }).last();
    await link.scrollIntoViewIfNeeded();
    const position = await host.evaluate((node) => node.scrollTop);
    const url = page.url();
    await activate(link, info);
    const preview = page.getByRole("dialog", { name: "Off-Guard", exact: true });
    await waitForReferenceDrawer(preview);
    const trigger = preview.getByRole("button", { name: "Add to list", exact: true });
    await activate(trigger, info);
    const picker = page.getByRole("dialog", { name: "Add to list", exact: true });
    await expect(picker).toHaveCSS("opacity", "1");
    await expect(picker).toHaveCSS("transform", "none");
    await expect(picker.getByRole("tab", { name: "Encounters" })).toHaveCount(0);
    const selector = picker.getByRole("combobox");
    await expect(selector).toBeEnabled();
    await activate(selector, info);
    await expect(selector).toHaveAttribute("aria-expanded", "true");
    const dropdown = page.locator(".ant-select-dropdown:visible");
    await expect(dropdown).toBeVisible();
    await expect(dropdown).not.toHaveClass(/ant-slide-up-(?:appear|enter)(?:[-\s]|$)/);
    await activate(dropdown.getByText(name, { exact: true }), info);
    await expect(selector).toHaveAttribute("aria-expanded", "false");
    await expect(selector.locator("..")).toHaveText(name);
    const add = picker.getByRole("button", { name: "Add", exact: true });
    await expect(add).toBeEnabled();
    await activate(add, info);
    await expect(picker).toBeHidden();
    await expect(preview).toBeVisible();
    await expect(trigger).toBeFocused();
    expect(page.url()).toBe(url);
    expect(
      (
        await (
          await page.request.post(`/api/lists/${list.list_key}/filter`, { data: {} })
        ).json()
      ).items,
    ).toEqual([
      expect.objectContaining({ record_key: "browser-conditions:offguard00000001" }),
    ]);
    const feedbackLink = page.getByRole("link", { name, exact: true });
    const feedback = page.getByRole("alert").filter({ has: feedbackLink });
    await expect(feedback).toBeVisible();
    await expect(feedbackLink).toHaveAttribute("href", `/lists/${list.slug}`);
    const close = preview.getByRole("button", {
      name: "Close reference preview",
      exact: true,
    });
    if (info.project.name === "phone-chromium") {
      const notice = await feedback.elementHandle();
      const destinationLink = await feedbackLink.elementHandle();
      await expect
        .poll(() =>
          close.evaluate(
            (button, { notice, destinationLink }) => {
              if (!notice || !destinationLink) return false;
              const bounds = button.getBoundingClientRect();
              const point = {
                x: bounds.x + bounds.width / 2,
                y: bounds.y + bounds.height / 2,
              };
              const contains = (rect: DOMRect) =>
                point.x >= rect.left &&
                point.x <= rect.right &&
                point.y >= rect.top &&
                point.y <= rect.bottom;
              const overlapsPassiveFeedback =
                contains(notice.getBoundingClientRect()) &&
                ![...destinationLink.getClientRects()].some(contains);
              const receiver = button.ownerDocument.elementFromPoint(point.x, point.y);
              return (
                overlapsPassiveFeedback &&
                receiver !== null &&
                button.contains(receiver)
              );
            },
            { notice, destinationLink },
          ),
        )
        .toBe(true);
    }
    await activate(close, info);
    await expect(preview).toBeHidden();
    // Closing must succeed while feedback remains, not after it times out.
    await expect(feedback).toBeVisible();
    await expect(link).toBeFocused();
    await expect.poll(() => host.evaluate((node) => node.scrollTop)).toBe(position);
    await noPageOverflow(page);
    await activate(feedbackLink, info);
    await expect(page).toHaveURL(new URL(`/lists/${list.slug}`, url).toString());
    await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
    completed = true;
  } finally {
    const cleanup = page.request.delete(`/api/lists/${list.list_key}`);
    if (completed) await cleanup;
    else await cleanup.catch(() => {});
  }
});

test("record picker keeps its top edge stable across tabs and growing forms", async ({
  page,
}, info) => {
  await page.goto(`/records/${sentinel}`);
  await activate(
    page.getByRole("button", { name: "Add to list or encounter", exact: true }),
    info,
  );
  const dialog = page.getByRole("dialog", { name: "Add to…", exact: true });
  await expect(dialog).toBeVisible();
  const top = (await dialog.boundingBox())!.y;
  const expectStableTop = async () => {
    await expect.poll(async () => (await dialog.boundingBox())!.y).toBeCloseTo(top, 1);
    const box = (await dialog.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(page.viewportSize()!.height - 15);
  };
  await activate(dialog.getByRole("tab", { name: "Encounters", exact: true }), info);
  await expectStableTop();
  await activate(
    dialog.getByRole("button", { name: "New encounter", exact: true }),
    info,
  );
  await expectStableTop();
  await activate(dialog.getByRole("tab", { name: "Lists", exact: true }), info);
  await expectStableTop();
  await activate(dialog.getByRole("button", { name: "New list", exact: true }), info);
  await expectStableTop();
  await activate(dialog.getByRole("button", { name: "Add a note" }), info);
  await dialog
    .getByRole("textbox", { name: "Note", exact: true })
    .fill("One\nTwo\nThree\nFour\nFive\nSix");
  await expectStableTop();
  await dialog.getByRole("textbox", { name: /New list name$/ }).fill("Placement check");
  await page.route("**/api/lists", async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    await route.fulfill({
      status: 400,
      contentType: "application/json",
      body: JSON.stringify({
        code: "invalid_request",
        message: "Choose another name.",
      }),
    });
  });
  await activate(
    dialog.getByRole("button", { name: "Create & add", exact: true }),
    info,
  );
  await expect(dialog.getByRole("alert")).toContainText("List could not be created");
  await expectStableTop();
  // Ant may retain its hidden loading icon during exit; match the action label.
  const retry = dialog.getByRole("button", { name: /Create & add$/ });
  await expect(retry).toBeVisible();
  await expect(retry).toBeEnabled();
  await noPageOverflow(page);
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
  await expectStableTop();
  await activate(dialog.getByRole("button", { name: "Discard", exact: true }), info);
  await expect(dialog).toBeHidden();
  await page.setViewportSize({ ...page.viewportSize()!, height: 360 });
  await activate(
    page.getByRole("button", { name: "Add to list or encounter", exact: true }),
    info,
  );
  await expect(dialog).toBeVisible();
  const shortBox = (await dialog.boundingBox())!;
  expect(shortBox.y).toBeGreaterThanOrEqual(16);
  expect(shortBox.y + shortBox.height).toBeLessThanOrEqual(345);
  await expect(
    dialog.getByRole("button", { name: "Cancel", exact: true }),
  ).toBeVisible();
  await noPageOverflow(page);
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
});

test("record picker saves an optional entry note and brings the changed list first", async ({
  page,
}, info) => {
  const suffix = `${info.project.name}-${Date.now()}`;
  const created: string[] = [];
  const record = "browser-rules:rule000000000001";
  try {
    // Create the alphabetically first list last, then change the older list.
    for (const prefix of ["Zulu", "Alpha"]) {
      const response = await page.request.post("/api/lists", {
        data: {
          slug: `${prefix.toLowerCase()}-${suffix}`,
          name: `${prefix} ${suffix}`,
          tags: [],
        },
      });
      expect(response.ok()).toBeTruthy();
      created.push((await response.json()).list.list_key);
    }
    await page.goto(`/records/${record}`);
    const trigger = page.getByRole("button", { name: "Add to list", exact: true });
    await activate(trigger, info);
    const dialog = page.getByRole("dialog", { name: "Add to list", exact: true });
    await activate(dialog.getByRole("combobox", { name: "Saved list" }), info);
    const dropdown = page.locator(".ant-select-dropdown:visible");
    await expect(dropdown).toBeVisible();
    await expect(dropdown).not.toHaveClass(/ant-slide-up-(?:appear|enter)(?:[-\s]|$)/);
    const choices = page.locator(".ant-select-item-option-content");
    await expect(choices.first()).toHaveText(`Alpha ${suffix}`);
    await activate(choices.filter({ hasText: `Zulu ${suffix}` }), info);
    await expect(dialog.locator(".record-destination-picker__select")).toContainText(
      `Zulu ${suffix}`,
    );
    await expect(
      dialog.getByRole("button", { name: "Add", exact: true }),
    ).toBeEnabled();
    await activate(dialog.getByRole("button", { name: "Add a note" }), info);
    const note = dialog.getByRole("textbox", { name: "Note" });
    await expect(note).toBeFocused();
    const firstLine = "  Discuss before the next session.";
    const noteText = firstLine + "\n\nBring the map.\n";
    await replaceMarkdown(note, firstLine);
    const compactBox = (await note.boundingBox())!;
    const expand = dialog.getByRole("button", { name: "Expand editor" });
    await activate(expand, info);
    const expanded = page.getByRole("dialog", { name: "List entry note" });
    await expect(
      expanded.getByRole("button", { name: "Add", exact: true }),
    ).toHaveCount(0);
    await expect(expanded.getByRole("combobox", { name: "Saved list" })).toHaveCount(0);
    await expect(page.locator(".ant-select-dropdown:visible")).toHaveCount(0);
    const largeNote = expanded.getByRole("textbox", { name: "Note", exact: true });
    await expect
      .poll(async () => (await largeNote.boundingBox())!.height)
      .toBeGreaterThan(compactBox.height + 100);
    await expect.poll(() => markdownSource(largeNote)).toBe(firstLine);
    await noPageOverflow(page);
    await info.attach("Expanded list note", {
      body: await expanded.screenshot(),
      contentType: "image/png",
    });
    await activate(expanded.getByText("Preview", { exact: true }), info);
    await expect(expanded.getByRole("region", { name: "Note preview" })).toContainText(
      firstLine.trim(),
    );
    await activate(expanded.getByRole("button", { name: "Collapse editor" }), info);
    await expect(expand).toBeFocused();
    await expect(
      dialog.getByRole("region", { name: "Markdown preview" }),
    ).toContainText(firstLine.trim());
    await activate(dialog.getByText("Write", { exact: true }), info);
    await activate(expand, info);
    await largeNote.press("Escape");
    await expect(expand).toBeFocused();
    await expect(dialog.locator(".record-destination-picker__select")).toContainText(
      `Zulu ${suffix}`,
    );

    for (const suffix of ["\n", "\n\n"]) {
      await note.press("Enter");
      // Android CodeMirror processes Enter after observing the native input frame.
      await expect.poll(() => markdownSource(note)).toBe(firstLine + suffix);
    }
    await note.pressSequentially("Bring the map.");
    const growthFrames = page.evaluate(async () => {
      const field = document.getElementById("note")!;
      const scroller = field.closest<HTMLElement>(".cm-scroller")!;
      const dialog = field.closest<HTMLElement>('[role="dialog"]')!;
      const frames: Array<{ height: number; scroll: number; top: number }> = [];
      await new Promise<void>((resolve) => {
        const onEnter = (event: KeyboardEvent) => {
          if (event.key !== "Enter") return;
          field.removeEventListener("keydown", onEnter, true);
          const start = performance.now();
          const sample = () => {
            frames.push({
              height: field.getBoundingClientRect().height,
              scroll: scroller.scrollTop,
              top: dialog.getBoundingClientRect().top,
            });
            if (performance.now() - start < 400) requestAnimationFrame(sample);
            else resolve();
          };
          sample();
        };
        field.addEventListener("keydown", onEnter, true);
      });
      return frames;
    });
    await note.press("Enter");
    const frames = await growthFrames;
    expect(
      Math.max(...frames.map((frame) => frame.height)) -
        Math.min(...frames.map((frame) => frame.height)),
    ).toBeGreaterThan(10);
    expect(Math.max(...frames.map((frame) => frame.scroll))).toBeLessThanOrEqual(1);
    expect(
      Math.max(...frames.map((frame) => frame.top)) -
        Math.min(...frames.map((frame) => frame.top)),
    ).toBeLessThanOrEqual(1);
    await expect.poll(() => markdownSource(note)).toBe(noteText);
    await expect(dialog).toBeVisible();
    const beforeAdd = await page.request.post(`/api/lists/${created[0]}/filter`, {
      data: {},
    });
    expect((await beforeAdd.json()).items).toEqual([]);
    await expect(note).toBeVisible();
    await noPageOverflow(page);
    await activate(dialog.getByRole("button", { name: "Add", exact: true }), info);
    await expect(dialog).toBeHidden();
    const saved = await page.request.get(
      `/api/lists/${created[0]}/items/${record}/note`,
    );
    expect(saved.ok()).toBeTruthy();
    expect((await saved.json()).note).toBe(noteText);
    await activate(trigger, info);
    await expect(dialog.getByRole("button", { name: "Add a note" })).toBeVisible();
    await activate(dialog.getByRole("combobox", { name: "Saved list" }), info);
    await expect(choices.first()).toHaveText(`Zulu ${suffix}`);
    await page.keyboard.press("Escape");
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await page.goto("/lists");
    await expect(page.getByRole("table").getByRole("row").nth(1)).toContainText(
      `Zulu ${suffix}`,
    );
    await page.goto(`/lists/zulu-${suffix}/records/${record}`);
    const noteRegion = page.getByRole("region", {
      name: "List entry note",
      exact: true,
    });
    const readout = noteRegion.locator(".list-entry-note__text");
    const paragraphs = readout.locator(".markdown-document p");
    await expect(paragraphs).toHaveText([
      "Discuss before the next session.",
      "Bring the map.",
    ]);
    await activate(noteRegion.getByRole("button", { name: "Edit", exact: true }), info);
    const editor = noteRegion.getByRole("textbox", { name: "Note", exact: true });
    await expect.poll(() => markdownSource(editor)).toBe(noteText);
    await pressMarkdownShortcut(editor, "ArrowDown", "End");
    await editor.pressSequentially("Keep the route secret.");
    const edited = noteText + "Keep the route secret.";
    await expect.poll(() => markdownSource(editor)).toBe(edited);
    await activate(noteRegion.getByRole("button", { name: "Save", exact: true }), info);
    await expect(paragraphs).toHaveText([
      "Discuss before the next session.",
      "Bring the map. Keep the route secret.",
    ]);
    const updated = await page.request.get(
      `/api/lists/${created[0]}/items/${record}/note`,
    );
    expect((await updated.json()).note).toBe(edited);
  } finally {
    for (const key of created) await page.request.delete(`/api/lists/${key}`);
  }
});

test("noncombat records offer a list without encounter tabs or guidance", async ({
  page,
}, info) => {
  await page.goto("/records/browser-rules:rule000000000001");
  const trigger = page.getByRole("button", { name: "Add to list", exact: true });
  await trigger.focus();
  await expect(
    page.getByRole("tooltip", { name: "Add to list", exact: true }),
  ).toBeVisible();
  await activate(trigger, info);
  const dialog = page.getByRole("dialog", { name: "Add to list", exact: true });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole("tab", { name: "Encounters" })).toHaveCount(0);
  await expect(
    dialog.getByText("Only creatures and hazards can be added to encounters."),
  ).toHaveCount(0);
  await expect(
    dialog.getByRole("button", { name: "New list", exact: true }),
  ).toBeEnabled();
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
  await expect(trigger).toBeFocused();
});

test("landing-only reader navigation reuses its raw parent document", async ({
  page,
}, info) => {
  let parentReads = 0;
  page.on("request", (request) => {
    const path = decodeURIComponent(new URL(request.url()).pathname);
    if (
      path === "/api/records/detail" &&
      request.postDataJSON()?.record_key === sentinel
    )
      parentReads++;
  });
  await page.goto(landedSearch);
  await expect(page.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  expect(parentReads).toBe(1);
  const results = page.getByRole("button", { name: "Results", exact: true });
  if (await results.isVisible()) await activate(results, info);
  await activate(page.locator(`[data-record-key="${sentinel}"]`).first(), info);
  await expect(page).toHaveURL((url) => !url.searchParams.has("focus"));
  await expect(
    page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
  ).toBeVisible();
  expect(parentReads).toBe(1);
  await noPageOverflow(page);
});

test("generation replacement recovers deliberately and adopts each successful page once", async ({
  page,
}, info) => {
  const requests: Array<{
    page: { number: number };
    expected_artifact_generation?: string | null;
  }> = [];
  let changed = false;
  let firstGeneration: string;
  const replacement = "b".repeat(64);
  await page.route("**/api/search/page", async (route) => {
    const request = route.request().postDataJSON();
    requests.push(request);
    if (
      changed &&
      request.expected_artifact_generation &&
      request.expected_artifact_generation !== replacement
    ) {
      const response = await route.fetch({
        postData: JSON.stringify({ ...request, expected_artifact_generation: null }),
      });
      await route.fulfill({
        response,
        status: 409,
        json: {
          code: "artifact_generation_changed",
          message: "The reference collection changed.",
          recoverable_action: "refresh_results",
        },
      });
      return;
    }
    const response = await route.fetch({
      postData: JSON.stringify({ ...request, expected_artifact_generation: null }),
    });
    const data = await response.json();
    firstGeneration ??= data.artifact_generation;
    await route.fulfill({
      response,
      json: {
        ...data,
        artifact_generation: changed ? replacement : data.artifact_generation,
      },
    });
  });
  const filter = new URL(landedSearch, "http://localhost").searchParams.get("filter")!;
  await page.goto(`/search?filter=${encodeURIComponent(filter)}&limit=5`);
  const next = page.getByRole("button", { name: "Next page", exact: true });
  await expect(next).toBeEnabled();
  changed = true;
  await activate(next, info);
  const refresh = page.getByRole("button", { name: "Refresh results", exact: true });
  await expect(refresh).toBeVisible();
  await expect(next).toHaveCount(0);
  await activate(refresh, info);
  await expect(next).toBeEnabled();
  await expect(page).toHaveURL(
    (url) => !url.searchParams.has("page") && url.searchParams.get("filter") === filter,
  );
  await expect(
    page.getByRole("textbox", { name: "Current page", exact: true }),
  ).toHaveValue("1");
  await activate(next, info);
  await expect(
    page.getByRole("textbox", { name: "Current page", exact: true }),
  ).toHaveValue("2");
  await expect(next).toBeEnabled();
  expect(
    requests.map((request) => [
      request.page.number,
      request.expected_artifact_generation ?? null,
    ]),
  ).toEqual([
    [1, firstGeneration!],
    [2, firstGeneration!],
    [1, null],
    [2, replacement],
  ]);
  await noPageOverflow(page);
});

test("a real trait member total renders a singular entry @engine", async ({ page }) => {
  const members = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/traits/records" &&
      response.request().method() === "POST" &&
      response.request().postDataJSON()?.trait_key === "trait:light",
  );
  await page.goto("/traits/trait%3Alight?search_profile=bge-base");
  const response = await members;
  expect(response.ok()).toBe(true);
  const wire = await response.json();
  expect(wire.page.total).toBe(1);
  await expect(page.getByRole("heading", { name: "Light", exact: true })).toBeVisible();
  await expect(
    page
      .getByRole("region", { name: "Records with this trait" })
      .getByText("1 of 1 entry", { exact: true }),
  ).toBeVisible();
});

test("table rolls retain overlapping prepared results and allow stateless rerolls", async ({
  page,
}, info) => {
  const key = "browser-tables:table00000000001";
  await page.goto(`/records/${key}`);
  await expect(
    page.getByRole("heading", { name: "Night Patrol Signals", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("table").locator("tbody tr")).toHaveCount(2);
  for (const label of ["Roll", "Reroll"]) {
    const response = page.waitForResponse(
      (response) =>
        new URL(response.url()).pathname === "/api/rolls/table" &&
        response.request().method() === "POST",
    );
    await activate(page.getByRole("button", { name: label, exact: true }), info);
    const rolledResponse = await response;
    expect(rolledResponse.ok()).toBe(true);
    const rolled: TableRollView = await rolledResponse.json();
    expect(rolled.outcome.total).toBeGreaterThanOrEqual(1);
    expect(rolled.outcome.total).toBeLessThanOrEqual(4);
    expect(rolled.invalid_ranges).toEqual([]);
    expect(rolled.matches.map((match) => match.navigation)).toMatchObject([
      {
        record_key: key,
        embedded_path: [
          { collection: "/results", identity: { Stable: "result0000000001" } },
        ],
      },
      {
        record_key: key,
        embedded_path: [
          { collection: "/results", identity: { Stable: "result0000000002" } },
        ],
      },
    ]);
    const matches = page.locator(".roll-table-result-summary");
    await expect(matches).toHaveCount(2);
    const link = matches
      .first()
      .getByRole("link", { name: "Signal Protocol", exact: true });
    await expect(link).toBeVisible();
    expect(
      decodeURIComponent(
        new URL((await link.getAttribute("href"))!, page.url()).pathname,
      ),
    ).toBe("/records/browser-rules:rule000000000001");
    await expect(matches.last()).toContainText(
      "The lantern remains dark while the patrol changes watch.",
    );
    await activate(link, info);
    const preview = page.getByRole("dialog", { name: /^Signal Protocol/ });
    await expect(preview).toBeVisible();
    await expect(
      page.locator(".record-preview-drawer-root .ant-drawer-content-wrapper"),
    ).toHaveCSS("transform", "none");
    await activate(
      preview.getByRole("button", { name: "Close reference preview", exact: true }),
      info,
    );
    await expect(preview).toBeHidden();
  }
});

test("table rolls show the authored document name before its reading page loads", async ({
  page,
}, info) => {
  await page.goto("/records/browser-tables:table00000000002");
  const more = page.getByRole("button", { name: "Load more results", exact: true });
  await expect(more).toBeVisible();
  const name = "Quartermaster's Longsword";
  const rowLink = page.getByRole("table").getByRole("link", { name, exact: true });
  await expect(rowLink).toHaveCount(0);

  const summary = page.locator(".roll-table-result-summary");
  const matchLink = summary.getByRole("link", { name, exact: true });
  for (const label of ["Roll", "Reroll"]) {
    const response = page.waitForResponse(
      (response) =>
        new URL(response.url()).pathname === "/api/rolls/table" &&
        response.request().method() === "POST",
    );
    await activate(page.getByRole("button", { name: label, exact: true }), info);
    expect((await response).ok()).toBe(true);
    await expect(summary.getByText("Result 33", { exact: true })).toBeVisible();
    await expect(matchLink).toBeVisible();
    await expect(rowLink).toHaveCount(0);
  }
  const href = await matchLink.getAttribute("href");
  expect(new URL(href!, page.url()).pathname).toBe(
    "/records/browser-equipment:sword00000000001",
  );
  if (info.project.use.hasTouch) await matchLink.tap();
  else {
    await matchLink.focus();
    await matchLink.press("Enter");
  }
  const preview = page.getByRole("dialog", { name: /^Glossary Sword/ });
  await expect(preview).toBeVisible();
  await expect(
    page.locator(".record-preview-drawer-root .ant-drawer-content-wrapper"),
  ).toHaveCSS("transform", "none");
  await activate(
    preview.getByRole("button", { name: "Close reference preview" }),
    info,
  );
  await expect(preview).toBeHidden();
  if (!info.project.use.hasTouch) await expect(matchLink).toBeFocused();

  await activate(more, info);
  await expect(rowLink).toBeVisible();
  await expect(rowLink).toHaveAttribute("href", href!);
});

test("Other editions keeps exact source citation navigation and comparison", async ({
  page,
  context,
}, info) => {
  await page.goto("/records/browser-editions:remaster00000001");
  const source = page.getByRole("link", {
    name: "Remaster Changes — Class Features",
    exact: true,
  });
  await expect(source).toBeVisible();
  await expect(source).toHaveText("");
  const href = await source.getAttribute("href");
  const address = readUrl(new URL(href!, page.url()));
  expect(address).toMatchObject({
    record_key: "browser-journals:editionjournal01",
    embedded_path: [{ collection: "/pages", identity: { Stable: "editionpage00001" } }],
    field: "/text/content",
  });
  if (!info.project.use.hasTouch) {
    const opened = context.waitForEvent("page");
    await source.click({ modifiers: ["ControlOrMeta"] });
    const native = await opened;
    await expect(
      native.getByRole("heading", { name: "Class Features", exact: true }).first(),
    ).toBeVisible();
    expect(readUrl(new URL(native.url()))).toMatchObject(address);
    await native.close();
    await source.focus();
    await source.press("Enter");
  } else await activate(source, info);
  const drawer = page.locator(".record-preview-drawer");
  await expect(drawer).toBeVisible();
  await expect(
    page.locator(".record-preview-drawer-root .ant-drawer-content-wrapper"),
  ).toHaveCSS("transform", "none");
  await expect(
    drawer.getByRole("heading", { name: "Class Features", exact: true }).first(),
  ).toBeVisible();
  const table = drawer.getByRole("table");
  await expect(
    table.getByRole("columnheader", { name: "Old", exact: true }),
  ).toBeVisible();
  await expect(
    table.getByRole("columnheader", { name: "Status", exact: true }),
  ).toBeVisible();
  await expect(
    table.getByRole("columnheader", { name: "New", exact: true }),
  ).toBeVisible();
  await expect(table.getByRole("cell", { name: "Renamed", exact: true })).toBeVisible();
  const legacy = table.getByRole("link", { name: "Legacy signal", exact: true });
  expect(
    readUrl(new URL((await legacy.getAttribute("href"))!, page.url())),
  ).toMatchObject({
    record_key: "browser-editions:legacy0000000001",
    embedded_path: [],
    field: null,
  });
  const modern = table.getByRole("link", { name: "Modern signal", exact: true });
  expect(
    readUrl(new URL((await modern.getAttribute("href"))!, page.url())),
  ).toMatchObject({
    record_key: "browser-editions:remaster00000001",
    embedded_path: [],
    field: null,
  });
  await activate(legacy, info);
  await expect(
    drawer.getByRole("heading", { name: "Legacy signal", exact: true }).first(),
  ).toBeVisible();
  await activate(drawer.getByRole("button", { name: "Back", exact: true }), info);
  await expect(
    drawer.getByRole("heading", { name: "Class Features", exact: true }).first(),
  ).toBeVisible();
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(drawer).toBeHidden();
  await expect(source).toBeFocused();
  await activate(
    page.getByRole("button", { name: "Explore related records", exact: true }),
    info,
  );
  await activate(page.getByRole("tab", { name: "Versions", exact: true }), info);
  await expect(page.locator(".record-edition-notice")).toHaveCount(0);
  const relationship = page.locator(".remaster-relationship__line");
  await expect(relationship).toContainText("Legacy signal");
  await expect(
    relationship.getByRole("link", { name: "Legacy signal", exact: true }),
  ).toHaveCount(1);
  await expect(page.getByText("Sources", { exact: true })).toHaveCount(0);
  const compare = page
    .locator(".remaster-relationship__actions")
    .getByRole("button", { name: "Compare", exact: true });
  await expect(
    relationship.getByRole("button", { name: "Compare", exact: true }),
  ).toHaveCount(0);
  await activate(compare, info);
  const comparison = page.getByRole("dialog", {
    name: "Variant comparison",
    exact: true,
  });
  await expect(
    comparison.getByRole("heading", { name: "Legacy signal", exact: true }).first(),
  ).toBeVisible();
  await expect(
    comparison.getByRole("heading", { name: "Modern signal", exact: true }).first(),
  ).toBeVisible();
  await noPageOverflow(page);
});

test("routine budgets and check trait disclosures retain keyboard and touch reading", async ({
  page,
}, info) => {
  const key = "browser-hazards:routine000000001";
  await page.goto(`/records/${key}`);
  await expect(
    page.getByRole("heading", { name: "Routine · 7 actions", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText("Reduce the number of actions for each destroyed blade.", {
      exact: false,
    }),
  ).toBeVisible();
  await expect(
    page.getByText("(7 actions; illusion, mental)", { exact: false }),
  ).toHaveCount(0);
  const response = await page.request.post("/api/records/detail", {
    data: { record_key: key },
  });
  const wire = await response.json();
  const routine = wire.presentation.content.find(
    (field: { role: string }) => field.role === "routine",
  );
  expect(routine.routine_header.actions).toBe("7 actions");
  expect(
    routine.body.controls[0].control.details.traits.map(
      (trait: { value: string }) => trait.value,
    ),
  ).toEqual(["illusion", "mental"]);
  const trigger = page.getByRole("button", {
    name: "Check details: DC 26 Will save",
    exact: true,
  });
  await trigger.scrollIntoViewIfNeeded();
  await expect(trigger.getByText("DC 26 Will save", { exact: true })).toHaveCSS(
    "text-decoration-line",
    "underline",
  );
  await activate(trigger, info);
  const popup = page.getByRole("dialog", {
    name: "Check details",
    exact: true,
  });
  await expect(popup).toBeVisible();
  await expect(popup.getByText("Illusion", { exact: true })).toBeVisible();
  await expect(popup.getByText("Mental", { exact: true })).toBeVisible();
  await noPageOverflow(page);
  const box = await popup.boundingBox();
  expect(box).not.toBeNull();
  expect(box!.x).toBeGreaterThanOrEqual(0);
  expect(box!.x + box!.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  await popup.press("Escape");
  await expect(popup).toBeHidden();
  await expect(trigger).toBeFocused();
  await trigger.press("Enter");
  await expect(popup).toBeVisible();
  await expect(page.locator(".ant-popover:visible")).not.toHaveClass(
    /ant-zoom-big-(appear|enter)/,
  );
  await activate(popup.getByRole("button", { name: "Close explanation" }), info);
  await expect(popup).toBeHidden();
  await expect(trigger).toBeFocused();
  await expect(page.getByRole("button", { name: /DC 31 Thievery check/ })).toHaveCount(
    0,
  );
  const inherited = page.getByRole("button", {
    name: "Check details: DC 25 basic Reflex save",
    exact: true,
  });
  await activate(inherited, info);
  const inheritedPopup = page.getByRole("dialog", {
    name: "Check details",
    exact: true,
  });
  await expect(inheritedPopup.getByText("Visual", { exact: true })).toBeVisible();
  await noPageOverflow(page);
});

test("glossary vocabulary labels and communication notes use supplied context @engine", async ({
  page,
}) => {
  await page.goto(`/records/${sentinel}`);
  await expect(
    page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText("Languages", { exact: true }).locator(".."),
  ).toContainText("Common, Chthonian");
  await expect(
    page
      .getByText("Understands the watchtower's lantern signals.", { exact: true })
      .first(),
  ).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Chthonian", exact: true }).first(),
  ).toBeVisible();
  await expect(page.getByText(/Darkvision/).first()).toBeVisible();
  await page.goto("/records/browser-equipment:sword00000000001");
  await expect(
    page.getByRole("heading", { name: "Glossary Sword", exact: true }),
  ).toBeVisible();
  await expect(page.getByText("Sword", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("Large", { exact: true }).first()).toBeVisible();
});

async function expectUsefulGlossaryDrawer(drawer: Locator) {
  await expect(drawer.getByRole("button", { name: /Explore|With this/ })).toHaveCount(
    0,
  );
  await expect(drawer.getByRole("link", { name: /^With this/ })).toHaveCount(0);
  await expect(drawer.getByRole("tab")).toHaveCount(0);
  await expect(drawer.getByRole("alert")).toHaveCount(0);
  await expect(
    drawer.getByRole("heading", { name: /^(Sources|Notices|Source and notices)$/ }),
  ).toHaveCount(0);
  await expect(
    drawer.getByText(
      /Source and notices|No description available|No readable description|fixtures\/reference-catalog|Synthetic test content created for/,
    ),
  ).toHaveCount(0);
  await expect(
    drawer.getByRole("link", { name: "Open reference full page", exact: true }),
  ).toBeVisible();
}

test("glossary reading keeps useful drawers, native full pages and exact property associations @engine", async ({
  page,
}, info) => {
  await page.goto(`/records/${sentinel}`);
  await expect(
    page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
  ).toBeVisible();
  await expect(page.getByText("Medium", { exact: true }).first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Medium", exact: true })).toHaveCount(0);
  const darkvision = page
    .getByRole("link", { name: "Darkvision", exact: true })
    .first();
  const senseHref = await darkvision.getAttribute("href");
  expect(senseHref).not.toBeNull();
  const senseUrl = new URL(senseHref!, page.url());
  expect(decodeURIComponent(senseUrl.pathname)).toBe(
    "/records/bestiary-ability-glossary-srd:qCCLZhnp2HhP3Ex6",
  );
  expect(senseUrl.searchParams.has("reading_context")).toBe(false);
  expect(senseUrl.searchParams.get("definition_key")).toBe("sense:darkvision");
  const actorUrl = page.url();
  await activate(darkvision, info);
  const senseDrawer = page.getByRole("dialog", { name: "Darkvision", exact: true });
  await expect(
    senseDrawer.getByText("Fixture darkvision reference content.", { exact: true }),
  ).toBeVisible();
  expect(page.url()).toBe(actorUrl);
  await expectUsefulGlossaryDrawer(senseDrawer);
  const senseFullPage = senseDrawer.getByRole("link", {
    name: "Open reference full page",
    exact: true,
  });
  const senseFullUrl = new URL((await senseFullPage.getAttribute("href"))!, page.url());
  expect(decodeURIComponent(senseFullUrl.pathname)).toBe(
    decodeURIComponent(senseUrl.pathname),
  );
  expect(senseFullUrl.searchParams.has("reading_context")).toBe(false);
  expect(senseFullUrl.searchParams.get("definition_key")).toBe("sense:darkvision");
  const sensePreview = page.waitForResponse(
    (response) =>
      response.url().endsWith("/api/search/page") &&
      response.request().postDataJSON()?.page?.size === 5 &&
      response.request().postDataJSON()?.criteria?.filter?.collection === "senses",
  );
  await activate(senseFullPage, info);
  await expect(page).toHaveURL(senseFullUrl.href);
  const sensePage = await (await sensePreview).json();
  expect(sensePage.rows).toHaveLength(5);
  expect(sensePage.page.total).toBeGreaterThan(5);
  const senseRelations = page.getByRole("region", {
    name: "With this sense",
    exact: true,
  });
  await expect(
    page.getByRole("tab", { name: "With this sense", exact: true }),
  ).toBeVisible();
  await expect(senseRelations.getByRole("listitem")).toHaveCount(5);
  await expect(page.getByRole("tab", { name: "Similar", exact: true })).toHaveCount(0);
  await expect(
    senseRelations.getByText(`5 of ${sensePage.page.total} entries`, { exact: true }),
  ).toBeVisible();
  const senseSearch = senseRelations.getByRole("link", {
    name: "Search records",
    exact: true,
  });
  const senseFilter = decodeFilterUrl(
    new URL((await senseSearch.getAttribute("href"))!, page.url()).searchParams.get(
      "filter",
    )!,
  );
  expect(senseFilter).toMatchObject({
    kind: "exists",
    collection: "senses",
    predicate: { kind: "compare", field: "type", op: "eq", value: "darkvision" },
  });
  await activate(senseSearch, info);
  await expect(page.locator(`[data-record-key="${sentinel}"]`).first()).toBeVisible();

  await page.goto(`/records/${sentinel}`);
  await activate(
    page.getByRole("link", { name: "Chthonian", exact: true }).first(),
    info,
  );
  const languageDrawer = page.getByRole("dialog", { name: "Chthonian", exact: true });
  await expect(languageDrawer.getByText(/Typically spoken by demons/)).toBeVisible();
  await expectUsefulGlossaryDrawer(languageDrawer);
  const languageFullPage = languageDrawer.getByRole("link", {
    name: "Open reference full page",
    exact: true,
  });
  expect(
    decodeURIComponent(
      new URL((await languageFullPage.getAttribute("href"))!, page.url()).pathname,
    ),
  ).toBe("/definitions/language:chthonian");
  await activate(languageFullPage, info);
  await expect(page).toHaveURL(/\/definitions\/language:chthonian$/);
  await expect(
    page.getByRole("heading", { name: "Chthonian", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("tab", { name: "With this language" })).toBeVisible();
  await expect(page.getByRole("tab", { name: "Similar", exact: true })).toHaveCount(0);

  await page.goto(`/records/${sentinel}`);
  const agile = page.getByRole("link", { name: "Agile", exact: true }).first();
  await expect(agile).toHaveAttribute("href", "/traits/trait:agile");
  await activate(agile, info);
  const traitDrawer = page.getByRole("dialog", { name: "Agile", exact: true });
  await expect(
    traitDrawer.locator("header").getByText("Trait", { exact: true }),
  ).toBeVisible();
  await expect(
    traitDrawer.getByText("Fixture agile trait explains nimble follow-up attacks.", {
      exact: true,
    }),
  ).toBeVisible();
  await expectUsefulGlossaryDrawer(traitDrawer);
  const traitFullPage = traitDrawer.getByRole("link", {
    name: "Open reference full page",
    exact: true,
  });
  await expect(traitFullPage).toHaveAttribute("href", "/traits/trait:agile");
  await activate(traitFullPage, info);
  await expect(page).toHaveURL(/\/traits\/trait:agile$/);
  await expect(page.getByRole("heading", { name: "Agile", exact: true })).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "With this trait", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("tab", { name: "Similar", exact: true })).toHaveCount(0);

  await page.goto("/records/browser-equipment:sword00000000001");
  for (const label of ["Large", "Uncommon"]) {
    await expect(page.getByText(label, { exact: true }).first()).toBeVisible();
    await expect(page.getByRole("link", { name: label, exact: true })).toHaveCount(0);
  }
  await noPageOverflow(page);
  for (const key of ["size:lg", "size:med", "rarity:uncommon"]) {
    await page.goto(`/definitions/${encodeURIComponent(key)}`);
    await expect(page.getByText("Link not found", { exact: true })).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Open Search", exact: true }),
    ).toBeVisible();
    await expect(
      page.getByText(
        /No description available|No readable description|Source and notices/,
      ),
    ).toHaveCount(0);
  }
});

test("type and select a trait with the keyboard @engine", async ({ page }, info) => {
  await page.goto("/search");
  await showSearchFilters(page, info);
  const trigger = page.getByRole("button", { name: "Edit Traits filter", exact: true });
  await activate(trigger, info);

  const search = page.getByRole("textbox", { name: "Search traits choices" });
  const magical = page.getByRole("button", { name: /^Traits: Magical, neutral/ });
  await expect(
    page.getByRole("button", { name: /^Traits: Fire, neutral/ }),
  ).toBeVisible();
  await search.fill("magi");
  await page.keyboard.press("ArrowDown");
  await expect(magical).toBeFocused();
  await expect(magical.and(page.locator(":focus-visible"))).toBeVisible();
  await test.info().attach("Keyboard-highlighted trait", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  await page.keyboard.press("ArrowUp");
  await expect(search).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("button", { name: /^Traits: Magical, included/ }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: /Remove included Magical/ }),
  ).toBeVisible();
});

test("replacement fields follow the remaining Kind even when refinements match nothing", async ({
  page,
}, info) => {
  const kind = { kind: "in" as const, field: "kind", values: ["creature"] };
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      kind,
      { kind: "compare", field: "level", op: "eq", value: 99 },
      { kind: "compare", field: "rarity", op: "eq", value: "common" },
    ],
  });
  await page.goto("/search?filter=" + filter);
  await showSearchFilters(page, info);
  await activate(
    page.getByRole("button", { name: "Advanced filters", exact: true }),
    info,
  );
  const drawer = page.getByRole("dialog", { name: "Advanced filters", exact: true });
  const fields = drawer.getByRole("combobox", { name: "Filter field", exact: true });
  await expect(fields).toHaveCount(3);
  const original = page.url();
  const requests: FilterEditorIntent[] = [];
  const gate = Promise.withResolvers<void>();
  await page.route("**/api/filters/editor", async (route) => {
    const request = route.request().postDataJSON() as FilterEditorIntent;
    if ("expression" in request || !request.include_search_toolbar) {
      requests.push(request);
      await gate.promise;
    }
    await route.continue();
  });
  const menu = page.locator(".ant-select-dropdown:visible");
  const field = fields.nth(2);
  await activate(field, info);
  try {
    await field.fill("Land Speed");
    await expect(menu.getByRole("status")).toHaveText("Loading filters…");
    await expect(menu.getByText("Land Speed", { exact: true })).toHaveCount(0);
  } finally {
    gate.resolve();
  }
  await expect(menu.getByText("Land Speed", { exact: true })).toBeVisible();
  await expect(field).toHaveValue("Land Speed");
  expect(requests).toMatchObject([
    {
      expression: { kind: "all_of", children: [kind, { field: "level", value: 99 }] },
      fallback_kind: kind,
    },
  ]);
  for (const label of ["Hazard Stealth", "Base Type"]) {
    await field.fill(label);
    await expect(menu.locator(".ant-select-item-option")).toHaveCount(0);
  }
  await field.press("Escape");
  await expect(menu).toHaveCount(0);
  expect(page.url()).toBe(original);
  await activate(field, info);
  await field.fill("Land Speed");
  await activate(menu.getByText("Land Speed", { exact: true }), info);
  await expect(
    drawer.getByRole("textbox", { name: /^Land Speed( minimum)?$/ }),
  ).toBeVisible();
  expect(requests).toHaveLength(1);
  await noPageOverflow(page);
});

test("long Boolean filter labels leave both controls reachable", async ({
  page,
}, info) => {
  const label = "Has a free attribute boost";
  const descriptions = {
    kind: "compare",
    field: "has_description",
    op: "eq",
    value: true,
  } as const;
  const freeBoost = {
    kind: "compare",
    field: "background.has_free_attribute_boost",
    op: "eq",
    value: true,
  } as const;
  await page.goto(
    `/search?filter=${encodeFilterUrl({
      kind: "all_of",
      children: [descriptions, freeBoost],
    })}`,
  );
  await showSearchFilters(page, info);
  await activate(
    page.getByRole("button", { name: "Advanced filters", exact: true }),
    info,
  );
  const advanced = page.getByRole("dialog", { name: "Advanced filters", exact: true });
  const row = advanced.locator(".rule").filter({
    has: page.getByRole("combobox", { name: label, exact: true }),
  });
  const value = row.getByRole("combobox", { name: label, exact: true });
  const field = row.getByRole("combobox", { name: "Filter field", exact: true });
  const alignment = () =>
    row.evaluate((element) => {
      const fieldBox = element.querySelector(".rule-fields")!.getBoundingClientRect();
      const valueBox = element
        .querySelector(".filter-rule-value")!
        .getBoundingClientRect();
      return {
        inline: fieldBox.right <= valueBox.left && valueBox.top < fieldBox.bottom,
        verticalGap: Math.round(valueBox.top - fieldBox.bottom),
      };
    });

  if (info.project.name === "desktop-chromium") {
    await expect.poll(alignment).toMatchObject({ inline: true });
  }
  await activate(field, info);
  await expect(field).toHaveAttribute("aria-expanded", "true");
  await field.press("Escape");
  await expect(field).toHaveAttribute("aria-expanded", "false");
  await activate(value, info);
  const choices = page.locator(".ant-select-dropdown:visible");
  await expect(choices.locator(".ant-select-item-option-content")).toHaveText([
    "Yes",
    "No",
  ]);
  await activate(choices.getByText("No", { exact: true }), info);
  await expect
    .poll(() => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!))
    .toMatchObject({
      kind: "all_of",
      children: [descriptions, { ...freeBoost, value: false }],
    });

  if (info.project.name === "desktop-chromium") {
    await page.setViewportSize({ width: 320, height: 720 });
    await expect(value).toBeVisible();
    await expect.poll(alignment).toEqual({ inline: false, verticalGap: 8 });
    await noPageOverflow(page);
  }

  const remove = row.getByRole("button", { name: "Remove condition", exact: true });
  await expect(row.getByRole("button")).toHaveCount(1);
  if (!info.project.use.hasTouch) {
    await value.focus();
    await page.keyboard.press("Tab");
    await expect(remove).toBeFocused();
  }
  await activate(remove, info);
  await expect(row).toHaveCount(0);
  await expect
    .poll(() => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!))
    .toMatchObject({ kind: "all_of", children: [descriptions] });
  await expect(
    advanced.getByRole("combobox", { name: "Has a description" }),
  ).toBeVisible();
});

test("advanced rows reflow when a comparison starts accepting several values", async ({
  page,
}, info) => {
  const rankLabel = "Starting advanced weapon proficiency";
  await page.goto(
    `/search?filter=${encodeFilterUrl({
      kind: "any_of",
      children: [
        {
          kind: "compare",
          field: "class.starting_proficiency.advanced_weapons",
          op: "eq",
          value: "trained",
        },
        { kind: "compare", field: "level", op: "gte", value: 2 },
        { kind: "compare", field: "armor.strength", op: "gte", value: 2 },
        {
          kind: "exists",
          collection: "embedded.equipment",
          predicate: {
            kind: "compare",
            field: "embedded.equipment[].armor.strength",
            op: "gte",
            value: 2,
          },
        },
      ],
    })}`,
  );
  await showSearchFilters(page, info);
  const advancedButton = page.getByRole("button", {
    name: "Advanced filters",
    exact: true,
  });
  if (info.project.use.hasTouch) {
    const hit = await advancedButton.evaluate((button) => {
      const { left, top, width, height } = button.getBoundingClientRect();
      return button.contains(
        document.elementFromPoint(left + width / 2, top + height / 2),
      );
    });
    expect(hit, "Opening Filters makes Advanced immediately tappable").toBe(true);
  }
  await activate(advancedButton, info);
  const advanced = page.getByRole("dialog", { name: "Advanced filters", exact: true });
  const rank = page.getByRole("combobox", { name: rankLabel, exact: true });
  const row = advanced.locator(".rule").filter({ has: rank });
  const rowIsInline = () =>
    row.evaluate((element) => {
      const field = element.querySelector(".rule-fields")!.getBoundingClientRect();
      const editor = element
        .querySelector(".filter-rule-value")!
        .getBoundingClientRect();
      return editor.top < field.bottom && editor.left >= field.right;
    });
  if (info.project.name === "desktop-chromium") {
    await expect.poll(rowIsInline).toBe(true);
  }
  await expect(
    advanced.getByRole("textbox", { name: "Level minimum", exact: true }),
  ).toHaveValue("2");
  const armor = advanced.getByRole("textbox", {
    name: "Armor Strength Requirement",
    exact: true,
  });
  await expect(armor).toHaveValue("2");
  await expect(advanced.getByText(/Contains · Equipment/)).toBeVisible();

  const operator = row.getByRole("combobox", { name: `Condition for ${rankLabel}` });
  await activate(operator, info);
  await activate(
    page
      .locator(".ant-select-dropdown:visible")
      .getByText("is any of", { exact: true }),
    info,
  );
  await expect.poll(rowIsInline).toBe(false);
  await expect(row.getByText("Trained", { exact: true })).toBeVisible();

  await armor.fill("");
  await expect
    .poll(() => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!))
    .toMatchObject({
      kind: "any_of",
      children: [
        {
          kind: "in",
          field: "class.starting_proficiency.advanced_weapons",
          values: ["trained"],
        },
        { kind: "compare", field: "level", op: "gte", value: 2 },
        {
          kind: "exists",
          collection: "embedded.equipment",
          predicate: { kind: "compare", field: "armor.strength", op: "gte", value: 2 },
        },
      ],
    });
  await expect(armor).toBeEmpty();
  await noPageOverflow(page);
});

test("field vocabulary Read preserves selected values and unfinished filter drafts @engine", async ({
  page,
}, info) => {
  const initial = {
    kind: "all_of" as const,
    children: [
      {
        kind: "compare" as const,
        field: "level_or_rank",
        op: "gte" as const,
        value: 0,
      },
      {
        kind: "set_match" as const,
        field: "languages",
        op: "includes_any" as const,
        values: ["chthonian"],
      },
    ],
  };
  await page.goto(`/search?filter=${encodeFilterUrl(initial)}`);
  await showSearchFilters(page, info);
  await activate(
    page.getByRole("button", { name: "Advanced filters", exact: true }),
    info,
  );
  const advanced = page.getByRole("dialog", { name: "Advanced filters", exact: true });
  const level = advanced.getByRole("textbox", {
    name: "Level / Rank minimum",
    exact: true,
  });
  await level.fill("unfinished");
  const draftUrl = page.url();
  await activate(
    advanced.getByRole("button", { name: "Edit Languages values", exact: true }),
    info,
  );
  const search = page.getByRole("textbox", {
    name: "Search languages choices",
    exact: true,
  });
  const vocabulary = page.waitForResponse((response) => {
    if (!response.ok() || !response.url().endsWith("/api/filters/values")) return false;
    const request = response.request().postDataJSON();
    return request?.field_id === "languages" && request.text === "Chthonian";
  });
  await search.fill("Chthonian");
  await vocabulary;
  const selected = page.getByRole("button", {
    name: "Languages: Chthonian, selected; activate to remove",
    exact: true,
  });
  await expect(
    page.locator(".common-choice-options").filter({ has: selected }),
  ).toHaveAttribute("aria-busy", "false");
  await expect(selected).toBeVisible();
  const read = page.getByRole("link", { name: "Read Chthonian", exact: true });
  await activate(read, info);
  const help = page.locator(".picker-reference");
  await expect(help.getByText(/Typically spoken by demons/)).toBeVisible();
  expect(page.url()).toBe(draftUrl);
  await activate(
    help.getByRole("button", { name: "Back to languages choices", exact: true }),
    info,
  );
  await expect(help).toBeHidden();
  await expect(level).toHaveValue("unfinished");
  await expect(search).toHaveValue("Chthonian");
  await expect(selected).toBeVisible();
  await expect(read).toBeFocused();
  await activate(read, info);
  await activate(
    help.getByRole("link", { name: "Open full reference", exact: true }),
    info,
  );
  await expect(page).toHaveURL(/\/definitions\/language:chthonian$/);
  await expect(
    page.getByRole("heading", { name: "Chthonian", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await noPageOverflow(page);
});

test("reference feedback: traits reuse one drawer and retain mixed record history", async ({
  page,
}, info) => {
  await page.goto("/records/browser-rules:rule000000000001");
  const ward = page.getByRole("link", { name: "Lantern Ward", exact: true });
  const hostUrl = page.url();
  await activate(ward, info);
  const drawer = page.locator(".record-preview-drawer-root").getByRole("dialog");
  await expect(
    drawer.getByRole("heading", { name: "Lantern Ward", exact: true }),
  ).toBeVisible();
  const light = drawer.getByRole("link", { name: "Light", exact: true });
  await expect(light).toHaveAttribute("href", "/traits/trait:light");
  await waitForReferenceDrawer(drawer);
  await activate(light, info);
  await expect(
    drawer.getByRole("heading", { name: "Light", exact: true }),
  ).toBeVisible();
  await expect(
    page.locator(".record-preview-drawer-root").getByRole("dialog"),
  ).toHaveCount(1);
  await page.goBack();
  await expect(
    drawer.getByRole("heading", { name: "Lantern Ward", exact: true }),
  ).toBeVisible();
  await expect(light).toBeFocused();
  await page.goForward();
  await expect(
    drawer.getByRole("heading", { name: "Light", exact: true }),
  ).toBeVisible();
  await activate(drawer.getByRole("button", { name: "Back", exact: true }), info);
  await expect(
    drawer.getByRole("heading", { name: "Lantern Ward", exact: true }),
  ).toBeVisible();
  await expect(drawer.getByRole("link", { name: "Light", exact: true })).toBeFocused();
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(ward).toBeFocused();
  await expect(page).toHaveURL(hostUrl);
  await noPageOverflow(page);
});

test("reference feedback: edition context is visible above rules and counterpart links stay contextual", async ({
  page,
}, info) => {
  await page.goto("/records/browser-editions:legacy0000000001");
  await expect(page.getByText("Legacy", { exact: true })).toBeVisible();
  const notice = page.locator("main.record-view .record-edition-notice");
  const modern = notice.getByRole("link", { name: "Modern signal", exact: true });
  await expect(modern).toHaveAttribute(
    "href",
    "/records/browser-editions:remaster00000001",
  );
  await expect(modern).toBeVisible();
  const noticeBox = (await notice.boundingBox())!;
  const prose = (await page
    .getByText("Legacy signal instructions.", { exact: true })
    .boundingBox())!;
  expect(noticeBox.y + noticeBox.height).toBeLessThanOrEqual(prose.y);
  const hostUrl = page.url();
  await activate(modern, info);
  const drawer = page.locator(".record-preview-drawer-root").getByRole("dialog");
  await expect(
    drawer.getByRole("heading", { name: "Modern signal", exact: true }),
  ).toBeVisible();
  await expect(drawer.getByText("Remaster", { exact: true })).toBeVisible();
  await waitForReferenceDrawer(drawer);
  await activate(
    drawer
      .locator(".record-edition-notice")
      .getByRole("link", { name: "Legacy signal", exact: true }),
    info,
  );
  await expect(
    drawer.getByRole("heading", { name: "Legacy signal", exact: true }),
  ).toBeVisible();
  await expect(
    page.locator(".record-preview-drawer-root").getByRole("dialog"),
  ).toHaveCount(1);
  await activate(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
    info,
  );
  await expect(modern).toBeFocused();
  await expect(page).toHaveURL(hostUrl);
  await noPageOverflow(page);
});

test("reference feedback: link picker retains direction, scope and preview when editing", async ({
  page,
}, info) => {
  const narrow = page.viewportSize()!.width < 992;
  await page.goto("/search");
  await showSearchFilters(page, info);
  await activate(page.getByRole("button", { name: "Links", exact: true }), info);
  const picker = page.getByRole("dialog", { name: "Add link condition", exact: true });
  const candidate = picker.locator(".reference-result__summary").first();
  await activate(candidate, info);
  await expect(picker.getByRole("button", { name: "Add", exact: true })).toBeEnabled();
  const results = picker.getByRole("button", { name: "Results", exact: true });
  if (narrow) await activate(results, info);
  await activate(picker.getByText("Linked from", { exact: true }), info);
  await expect(picker.getByRole("button", { name: "Add", exact: true })).toBeDisabled();
  const help = picker.getByRole("button", { name: "About link scope", exact: true });
  await activate(help, info);
  const scopeHelp = page.locator(".ant-popover:visible");
  await expect(
    scopeHelp.getByText("Where Atlas checks for links", { exact: true }),
  ).toBeVisible();
  await expect
    .poll(async () => {
      const bounds = await scopeHelp.boundingBox();
      const width = page.viewportSize()!.width;
      return !!bounds && bounds.x >= 0 && bounds.x + bounds.width <= width + 1;
    })
    .toBe(true);
  await noPageOverflow(page);
  await activate(help, info);
  await expect(scopeHelp).toBeHidden();
  const scope = picker
    .locator(".ant-select")
    .filter({ has: page.getByRole("combobox", { name: "Link filter scope" }) });
  await activate(scope, info);
  await activate(
    page
      .locator(".ant-select-dropdown:visible")
      .getByText("Main entry only", { exact: true }),
    info,
  );
  const refreshedCandidate = picker.locator(".reference-result__summary").first();
  const title = (await refreshedCandidate
    .locator(".reference-result__title strong")
    .textContent())!;
  await activate(refreshedCandidate, info);
  await expect(
    picker
      .locator(".reference-reader")
      .getByRole("heading", { name: title, exact: true })
      .first(),
  ).toBeVisible();
  await expect(picker.locator(".reference-picker__footer a")).toHaveCount(0);
  await expect(picker.getByRole("button", { name: "Add", exact: true })).toBeEnabled();
  if (narrow) await activate(results, info);
  await expect(
    picker.getByRole("radio", { name: "Linked from", exact: true }),
  ).toBeChecked();
  await expect(picker.getByText("Main entry only", { exact: true })).toBeVisible();
  await activate(picker.getByRole("button", { name: "Add", exact: true }), info);
  await expect(picker).toBeHidden();
  const chip = page.getByRole("button", {
    name: `Linked from ${title}; Main entry only`,
    exact: true,
  });
  await activate(chip, info);
  const edit = page.getByRole("dialog", { name: "Edit link condition", exact: true });
  await expect(
    edit
      .locator(".reference-reader")
      .getByRole("heading", { name: title, exact: true })
      .first(),
  ).toBeVisible();
  const editResults = edit.getByRole("button", { name: "Results", exact: true });
  if (narrow) await activate(editResults, info);
  await expect(
    edit.getByRole("radio", { name: "Linked from", exact: true }),
  ).toBeChecked();
  await expect(edit.getByText("Main entry only", { exact: true })).toBeVisible();
  await activate(edit.getByRole("button", { name: "Cancel", exact: true }), info);
  await expect(edit).toBeHidden();
  await expect(chip).toBeVisible();
  await expect(chip).toBeFocused();
  await noPageOverflow(page);
});

test("Kind groups and child exceptions survive search, dismissal and reload", async ({
  page,
}, info) => {
  await page.goto("/search");
  await showSearchFilters(page, info);
  const opener = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  await activate(opener, info);
  const group = page.getByRole("button", { name: /^Kind: All spells,/ });
  const leaf = page.getByRole("button", { name: /^Kind: Spell,/ });
  await expect(leaf).toHaveCount(0);
  const expand = page.getByRole("button", { name: "Expand All spells" });
  if (info.project.use.hasTouch) await activate(expand, info);
  else await expand.press("Enter");
  await expect(leaf).toBeVisible();
  await expect(group).toHaveAccessibleName(
    "Kind: All spells, neutral; activate to include",
  );
  await activate(group, info);
  const collapse = page.getByRole("button", { name: "Collapse All spells" });
  await activate(collapse, info);
  await expect(leaf).toHaveCount(0);
  const search = page.getByRole("textbox", { name: "Search kind choices" });
  await search.fill("Ritual");
  await expect(group).toBeVisible();
  const ritual = page.getByRole("button", { name: /^Kind: Ritual,/ });
  await expect(ritual).toHaveAccessibleName(
    "Kind: Ritual, included by All spells; activate to exclude",
  );
  await activate(ritual, info);
  await search.fill("");
  await expect(page.getByRole("button", { name: "Expand All spells" })).toBeVisible();
  await search.press("Escape");
  await expect(opener).toBeFocused();
  await page.reload();
  await showSearchFilters(page, info);
  const included = page.getByRole("button", {
    name: "Remove included All spells from Kind",
  });
  const excluded = page.getByRole("button", {
    name: "Remove excluded Ritual from Kind",
  });
  await expect(included).toBeVisible();
  await activate(excluded, info);
  await expect(included).toBeVisible();
  await expect(excluded).toHaveCount(0);
});

test("Kind rows keep selection and expansion adjoining and leave the scrollbar operable", async ({
  page,
}, info) => {
  await page.goto("/search");
  await showSearchFilters(page, info);
  await activate(page.getByRole("button", { name: "Edit Kind filter" }), info);
  const group = page.getByRole("button", { name: /^Kind: All spells,/ });
  const expand = page.getByRole("button", { name: "Expand All spells" });
  const list = page.locator(".common-choice-options").filter({ has: group });
  const checkTargets = async () => {
    await expand.scrollIntoViewIfNeeded();
    await expect
      .poll(() =>
        expand.evaluate((disclosure) => {
          const option = disclosure.parentElement!;
          const list = option.parentElement!.getBoundingClientRect();
          const choose = option.querySelector("button")!;
          const label = choose.getBoundingClientRect();
          const arrow = disclosure.getBoundingClientRect();
          const hit = (x: number, y: number) =>
            document.elementFromPoint(x, y)?.closest("button");
          return (
            Math.abs(label.right - arrow.left) < 1 &&
            [arrow.top + 3, arrow.bottom - 3].every(
              (y) =>
                hit(label.right - 2, y) === choose &&
                hit(arrow.left + 2, y) === disclosure &&
                hit(arrow.right - 3, y) === disclosure &&
                !hit(list.right - 8, y),
            )
          );
        }),
      )
      .toBe(true);
  };
  await checkTargets();
  if (info.project.name === "desktop-chromium") {
    // Exercise a persistent native scrollbar even on hosts that default to overlays.
    await page.addStyleTag({
      content: `
      .common-choice-options { overflow-y: scroll; max-block-size: 124px; }
      .common-choice-options::-webkit-scrollbar { width: 20px; background: Canvas; }
      .common-choice-options::-webkit-scrollbar-thumb { background: currentColor; }
    `,
    });
    await checkTargets();
    await list.evaluate((node) => {
      node.scrollTop = 0;
    });
    const rail = await list.evaluate((node) => {
      const box = node.getBoundingClientRect();
      return {
        width: node.offsetWidth - node.clientWidth,
        overflow: node.scrollHeight - node.clientHeight,
        x: box.right - 8,
        y: box.top + box.height / 2,
      };
    });
    expect(rail.width).toBe(20);
    expect(rail.overflow).toBeGreaterThan(0);
    await page.mouse.move(rail.x, rail.y);
    await page.mouse.wheel(0, 64);
    await expect.poll(() => list.evaluate((node) => node.scrollTop)).toBeGreaterThan(0);
    await checkTargets();
  }
  const label = (await group.boundingBox())!;
  await activate(group, info, { x: label.width - 3, y: label.height / 2 });
  await expect(group).toHaveAccessibleName(/included; activate to exclude/);
  // The row can move between taps. Resolve the chevron's current position.
  await activate(expand, info, { x: 2, y: label.height / 2 });
  await expect(page.getByRole("button", { name: "Collapse All spells" })).toBeVisible();
  await expect(group).toHaveAccessibleName(/included; activate to exclude/);
  const leaf = page.getByRole("button", { name: /^Kind: Spell,/ });
  await expect(leaf).toHaveAccessibleName(/included by All spells/);
  await expect(list).toHaveAttribute("aria-busy", "false");
  const centerChoice = async (button: Locator) => {
    await button
      .locator("..")
      .evaluate(
        (row) => row.scrollIntoView({ block: "center", behavior: "instant" }),
        undefined,
        { timeout: 1000 },
      );
    await expect(button).toBeInViewport({ timeout: 1000 });
  };
  await expect(async () => {
    // Measure each row in view because WebKit can defer offscreen layout.
    await centerChoice(leaf);
    const radius = await leaf.evaluate(
      (button) => getComputedStyle(button).borderStartEndRadius,
      undefined,
      { timeout: 1000 },
    );
    expect(parseFloat(radius)).toBeGreaterThan(0);
    const leafMarker = await leaf.locator(".common-choice-marker").boundingBox({
      timeout: 1000,
    });
    await centerChoice(group);
    await expect(group).toHaveCSS("border-start-end-radius", radius, { timeout: 1000 });
    await expect(group).toHaveCSS("border-end-end-radius", radius, { timeout: 1000 });
    const groupMarker = await group.locator(".common-choice-marker").boundingBox({
      timeout: 1000,
    });
    expect(
      groupMarker && leafMarker
        ? Math.abs(groupMarker.x - leafMarker.x)
        : Number.POSITIVE_INFINITY,
    ).toBeLessThan(1);
  }).toPass({ timeout: 10000 });
});

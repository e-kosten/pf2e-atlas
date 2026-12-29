import { addReviewedRecord } from "../reviewedAddition";
import { devices, type Locator } from "@playwright/test";
import { expect, test } from "./fixtures";
import { activate, noPageOverflow, sentinel, waitForReferenceDrawer } from "./reading";
import { readUrl } from "../readingUrl";

const fontSize = (element: Locator) =>
  element.evaluate((node) => parseFloat(getComputedStyle(node).fontSize));

async function expectChipTypography(chip: Locator) {
  await expect(chip).toHaveCSS("font-size", "12px");
  await expect(chip).toHaveCSS("font-weight", "400");
  await expect(chip).toHaveCSS("line-height", "20px");
}

test("encounter ability prose stops at the document measure in a wide inspector", async ({
  page,
}, info) => {
  test.skip(info.project.name !== "desktop-chromium", "Wide encounter inspector");
  await page.setViewportSize({ width: 1800, height: 1000 });
  const created = await page.request.post("/api/encounters", {
    data: { name: `Reading width ${Date.now()}` },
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
    const ability = page
      .locator(".embedded-ability-reading__entry .prepared-content")
      .first();
    await expect(ability).toBeVisible();
    const widths = await ability.evaluate((node) => {
      const ruler = document.createElement("span");
      ruler.style.cssText = "position:absolute; inline-size:var(--document-measure)";
      node.append(ruler);
      const measure = ruler.getBoundingClientRect().width;
      ruler.remove();
      return {
        prose: node.getBoundingClientRect().width,
        inspector: node.closest(".encounter-record-pane")!.clientWidth,
        measure,
      };
    });
    expect(widths.inspector).toBeGreaterThan(widths.measure);
    expect(widths.prose).toBeCloseTo(widths.measure, 0);
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test.describe("narrow desktop tabs with touch input", () => {
  // Desktop-UA touch devices use the overflow menu; phone UA uses scrollable tabs.
  test.use({
    hasTouch: true,
    isMobile: false,
    userAgent: devices["Desktop Chrome"].userAgent,
  });

  test("Explore keeps Versions visible and dismisses overflow after selecting Similar", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 320, height: 844 });
    await page.goto("/records/browser-editions:remaster00000001");
    await page
      .getByRole("button", { name: "Explore related records", exact: true })
      .tap();
    const versions = page.getByRole("tab", { name: "Versions", exact: true });
    await expect(versions).toBeInViewport({ ratio: 1 });
    await expect(versions).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".remaster-relationship__line")).toContainText(
      "Legacy signal",
    );
    await expect(
      page.getByRole("button", { name: "Compare", exact: true }),
    ).toBeVisible();
    const more = page.locator(".record-explore .ant-tabs-nav-more");
    await expect(more).toBeVisible();
    await more.tap();
    const menu = page.getByRole("listbox", { name: "expanded dropdown", exact: true });
    await menu.getByRole("option", { name: "Similar", exact: true }).tap();
    await expect(menu).toBeHidden();
    await expect(
      page.getByRole("tab", { name: "Similar", selected: true }),
    ).toBeVisible();
  });
});

test("reading and Versions share inline text size without enlarging controls", async ({
  page,
}, info) => {
  await page.goto("/records/browser-editions:remaster00000001");
  const prose = page.getByText("Modern signal instructions.", { exact: true });
  await expect(prose).toBeVisible();
  const bodySize = await fontSize(prose);
  const notice = page.locator(".record-edition-notice .remaster-relationship__line");
  await expect(notice).toBeVisible();
  expect(await fontSize(notice)).toBe(bodySize);
  expect(
    await fontSize(notice.getByRole("link", { name: "Legacy signal", exact: true })),
  ).toBe(bodySize);
  expect(
    await fontSize(page.getByRole("heading", { name: "Modern signal", exact: true })),
  ).toBeGreaterThan(bodySize);

  const controlSize = await fontSize(
    page.getByRole("button", { name: "Theme", exact: true }),
  );
  await activate(
    page.getByRole("button", { name: "Explore related records", exact: true }),
    info,
  );
  await activate(page.getByRole("tab", { name: "Versions", exact: true }), info);
  const relationship = page.locator(".remaster-relationship__line");
  await expect(relationship).toBeVisible();
  expect(await fontSize(relationship)).toBe(bodySize);
  expect(
    await fontSize(
      relationship.getByRole("link", { name: "Legacy signal", exact: true }),
    ),
  ).toBe(bodySize);
  const compare = page
    .locator(".remaster-relationship__actions")
    .getByRole("button", { name: "Compare", exact: true });
  await expect(compare).toBeVisible();
  await expect(
    relationship.getByRole("button", { name: "Compare", exact: true }),
  ).toHaveCount(0);
  expect(await fontSize(compare)).toBe(controlSize);
  const lineBounds = await relationship.boundingBox();
  const actionBounds = await compare.boundingBox();
  expect(lineBounds).not.toBeNull();
  expect(actionBounds).not.toBeNull();
  expect(actionBounds!.y).toBeGreaterThanOrEqual(lineBounds!.y + lineBounds!.height);
  expect(controlSize).toBeLessThan(bodySize);
});

test("reader links follow prose and badge links retain the badge scale", async ({
  page,
}) => {
  await page.goto("/records/browser-spells:spell00000000001");
  const prose = page
    .locator(".prepared-content")
    .filter({ hasText: "A warm light" })
    .first();
  await expect(prose).toBeVisible();
  const bodySize = await fontSize(prose);
  expect(
    await fontSize(prose.getByRole("link", { name: "Signal Protocol", exact: true })),
  ).toBe(bodySize);
  const trait = page
    .locator(".record-trait-badge")
    .filter({ has: page.getByRole("link", { name: "Light", exact: true }) })
    .first();
  const traitLink = trait.getByRole("link", { name: "Light", exact: true });
  await expectChipTypography(traitLink);
  const staticChip = trait.locator("..").locator(".display-chip:not(:has(a))").first();
  await expectChipTypography(staticChip);
  expect(await fontSize(traitLink)).toBeLessThan(bodySize);
});

test("reference drawer fits the document measure and reflows on phones @engine", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/records/browser-rules:rule000000000001");
  await page.getByRole("link", { name: "Lantern Ward", exact: true }).press("Enter");

  const drawer = page.getByRole("dialog");
  await expect(
    drawer.getByRole("heading", { name: "Lantern Ward", exact: true }),
  ).toBeVisible();
  const prose = drawer.locator(".prepared-content").first();
  for (const fontSize of [16, 24]) {
    await page.evaluate((size) => {
      document.documentElement.style.fontSize = `${size}px`;
    }, fontSize);
    await expect
      .poll(() =>
        prose.evaluate((node) => {
          const ruler = document.createElement("span");
          ruler.style.cssText =
            "position:absolute; inline-size:var(--document-measure)";
          node.append(ruler);
          const measure = ruler.getBoundingClientRect().width;
          ruler.remove();
          const content = node.closest('[aria-label="Reference content"]')!;
          return Math.abs(content.getBoundingClientRect().width - measure);
        }),
      )
      .toBeLessThan(1);
  }

  await page.setViewportSize({ width: 320, height: 640 });
  await expect
    .poll(async () => {
      const bounds = await drawer.boundingBox();
      return !!bounds && Math.abs(bounds.x) < 1 && Math.abs(bounds.width - 320) < 1;
    })
    .toBe(true);
  await expect(
    drawer.getByRole("button", { name: "Close reference preview", exact: true }),
  ).toBeVisible();
});

test("drawer chip links match static chips and restore keyboard focus", async ({
  page,
}) => {
  await page.goto("/records/browser-rules:rule000000000001");
  await page.getByRole("link", { name: "Lantern Ward", exact: true }).press("Enter");

  const drawer = page.locator(".record-preview-drawer-root").getByRole("dialog");
  const heading = drawer.getByRole("heading", { name: "Lantern Ward", exact: true });
  await expect(heading).toBeVisible();
  const header = heading.locator("xpath=ancestor::header");
  const trait = header.getByRole("link", { name: "Light", exact: true });
  const staticChip = header.locator(".display-chip:not(:has(a))").first();

  await expectChipTypography(trait);
  await expectChipTypography(staticChip);
  // Set keyboard modality before focusing a link on touch-oriented WebKit.
  await page.keyboard.press("Tab");
  await trait.focus();
  await expect(trait).toBeFocused();
  await expect(trait).toHaveCSS("outline-style", "solid");
  await trait.press("Enter");
  await expect(
    drawer.getByRole("heading", { name: "Light", exact: true }),
  ).toBeVisible();
  await drawer.getByRole("button", { name: "Back", exact: true }).press("Enter");
  await expect(heading).toBeVisible();
  await expect(trait).toBeFocused();
});

test("a link at the edge of authored prose has room for its focus outline", async ({
  page,
}) => {
  await page.goto("/records/browser-rules:rule000000000001");
  const prose = page
    .locator(".prepared-content")
    .filter({ hasText: "The lantern flashes" });
  await prose.getByRole("link", { name: "Off-Guard", exact: true }).press("Tab");
  const link = prose.getByRole("link", { name: "Lantern Ward", exact: true });
  await expect(link).toBeFocused();
  await expect(link).toHaveCSS("outline-style", "solid");
  expect(
    await link.evaluate((element) => {
      const content = element.closest(".prepared-content")!;
      const { outlineWidth, outlineOffset } = getComputedStyle(element);
      const leftClearance =
        element.getBoundingClientRect().left - content.getBoundingClientRect().left;
      const width = parseFloat(outlineWidth);
      return (
        width > 0 &&
        (getComputedStyle(content).overflowX === "visible" ||
          leftClearance >= width + parseFloat(outlineOffset))
      );
    }),
  ).toBe(true);
});

test("a remaster annotation keeps its target beside the linked label at narrow widths", async ({
  page,
}, info) => {
  await page.goto("/records/browser-editions:remaster00000001");
  const notice = page.locator(".record-edition-notice");
  const label = notice.getByRole("link", { name: "Legacy signal", exact: true });
  const annotation = notice.getByRole("link", {
    name: "Remaster Changes — Class Features",
    exact: true,
  });
  await expect(annotation).toBeVisible();
  for (const width of [320, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await expect(async () => {
      // A responsive reflow can move the entire pair between browser calls.
      const { viewportWidth, boxes } = await label
        .or(annotation)
        .evaluateAll((links) => ({
          viewportWidth: window.innerWidth,
          boxes: links.map((link) => {
            const { x, y, width, height } = link.getBoundingClientRect();
            return { x, y, width, height };
          }),
        }));
      expect(viewportWidth).toBe(width);
      expect(boxes).toHaveLength(2);
      const [text, target] = boxes;
      expect(text.width).toBeGreaterThan(0);
      expect(text.height).toBeGreaterThan(0);
      expect(target.width).toBeGreaterThanOrEqual(24);
      expect(target.height).toBeGreaterThanOrEqual(24);
      expect(target.x).toBeGreaterThanOrEqual(text.x + text.width - 0.5);
      expect(target.y).toBeLessThan(text.y + text.height);
      expect(target.y + target.height).toBeGreaterThan(text.y);
    }).toPass({ timeout: 5_000 });
    await noPageOverflow(page);
  }
  await activate(annotation, info);
  await expect(
    page.getByRole("heading", { name: "Class Features", exact: true }).first(),
  ).toBeVisible();
});

test("an ancestry overview opens the exact journal page from its header", async ({
  page,
}, info) => {
  await page.goto("/records/browser-ancestries:ancestryitem0001");
  const link = page.getByRole("link", { name: "Full ancestry rules", exact: true });
  await expect(link).toBeVisible();
  await expect(page.getByText("Riverfolk travel by boat.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Riverfolk", exact: true })).toHaveCount(
    0,
  );
  const url = new URL((await link.getAttribute("href"))!, page.url());
  expect(url.pathname).toBe("/records/journals:45SK8rdbbxvEHfMn");
  expect(readUrl(url).embedded_path).toEqual([
    { collection: "/pages", identity: { Stable: "ancestrypage0001" } },
  ]);
  if (info.project.use.hasTouch) await activate(link, info);
  else await link.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Riverfolk", exact: true });
  await waitForReferenceDrawer(drawer);
  await expect(drawer.getByText("Riverfolk traditions and heritages.")).toBeVisible();
  await noPageOverflow(page);
  if (info.project.use.hasTouch) {
    await activate(
      drawer.getByRole("button", { name: "Close reference preview" }),
      info,
    );
  } else {
    await page.keyboard.press("Escape");
  }
  await expect(drawer).toBeHidden();
  await expect(link).toBeVisible();
  if (!info.project.use.hasTouch) await expect(link).toBeFocused();
});

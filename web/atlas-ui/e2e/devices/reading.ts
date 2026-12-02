import { encodeReadingAddress } from "../../src/app/readingUrl";
import { expect, type Locator, type Page, type TestInfo } from "@playwright/test";
import { encodeFilterUrl } from "../../src/shared/filters/filterUrl";

export const sentinel = "browser-actors:sentinel00000001";
export const offGuard = "browser-conditions:offguard00000001";
export const landing = {
  record_key: sentinel,
  embedded_path: [{ collection: "/items", identity: { Stable: "signalpulse00001" } }],
  field: null,
  passage: null,
  source_fingerprint: null,
};
export const creatureFilter = encodeURIComponent(
  encodeFilterUrl({
    kind: "in",
    clause_id: "kind",
    field: "kind",
    values: ["creature"],
  }),
);
export const landedSearch = `/search/records/${sentinel}?filter=${creatureFilter}&focus=${encodeReadingAddress(sentinel, landing, true)}`;

export async function activate(
  control: Locator,
  info: TestInfo,
  position?: { x: number; y: number },
) {
  if (info.project.use.hasTouch) await control.tap({ position });
  else await control.click({ position });
}

export async function showSearchFilters(page: Page, info: TestInfo) {
  await expect(
    page.getByRole("combobox", { name: "Search records", exact: true }),
  ).toBeVisible();
  const disclosure = page.getByRole("button", {
    name: /^(?:Show filters|Filters(?: \(\d+\))?)$/,
  });
  if (
    (await disclosure.isVisible()) &&
    (await disclosure.getAttribute("aria-expanded")) !== "true"
  )
    await activate(disclosure, info);
}

export async function noPageOverflow(page: Page) {
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1),
  ).toBe(true);
}

export async function waitForReferenceDrawer(drawer: Locator) {
  await expect(drawer).toBeVisible();
  // Focusing or tapping during entry can scroll the drawer root horizontally
  // in WebKit. Wait for its final position before targeting a control.
  await expect(drawer.locator("..")).toHaveCSS("transform", "none");
  await expect
    .poll(() =>
      drawer.evaluate((node) =>
        Math.abs(
          node.getBoundingClientRect().right - document.documentElement.clientWidth,
        ),
      ),
    )
    .toBeLessThan(1);
}

export async function readThenBack(
  page: Page,
  host: Locator,
  info: TestInfo,
  targetName = "Off-Guard",
  returnMode: "back" | "close" = "back",
) {
  const link = host.getByRole("link", { name: targetName, exact: true }).last();
  await expect(link).toBeVisible();
  // Put the departing link in the actual scroll host, then capture the position
  // at activation time. An unchanged document/viewport must retain that position.
  await link.scrollIntoViewIfNeeded();
  await link.focus();
  const position = await host.evaluate((node) => node.scrollTop);
  expect(position).toBeGreaterThan(0);
  const href = await link.getAttribute("href");
  // Keyboard activation avoids a pointer's pre-click scroll changing the bookmark.
  await link.press("Enter");
  const drawer = page.locator(".record-preview-drawer");
  await expect(page.getByRole("dialog", { name: targetName })).toBeVisible();
  await expect(drawer).toHaveCount(1);
  await waitForReferenceDrawer(drawer);
  if (returnMode === "close") {
    await activate(
      drawer.getByRole("button", { name: "Close reference preview", exact: true }),
      info,
    );
    await expect(drawer).toBeHidden();
    await expect(host.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  } else {
    await activate(page.getByRole("button", { name: "Back", exact: true }), info);
    await expect(page.getByRole("dialog", { name: /^Signal Pulse\b/ })).toBeVisible();
  }
  await expect
    .poll(() => host.evaluate((node) => node.scrollTop))
    .toBeCloseTo(position, 0);
  await expect(page.locator(":focus")).toHaveAttribute("href", href!);
  return position;
}

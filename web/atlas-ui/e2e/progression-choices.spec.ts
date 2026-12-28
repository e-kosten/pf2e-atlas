import { expect, test, type Page } from "@playwright/test";
import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
  ProgressionSubjectResponse,
} from "../src/generated/atlas";

const cleric = "feats-srd:smCDaPlpRDA47xjK";
const paragon = "feats-srd:m7KjpkAAh9PptJsY";
const bard = "feats-srd:dIH771mt4PcVTyAs";
const link = (page: Page, name: string) =>
  page.getByRole("link", { name, exact: true });
const options = (page: Page) =>
  page.getByRole("region", { name: "Options", exact: true });

test("Ancestral Paragon keeps the picker in place when it is also visible at the top of a tall List", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1450, height: 1200 });
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(paragon) + "&view=list",
  );
  await link(page, "Choose an ancestry feat").click();
  const path = page.getByRole("group", { name: "Current path", exact: true });
  const field = path.getByRole("button", { name: "Ancestry feat access", exact: true });
  await expect(path).toContainText("Leads to 531 options");
  await expect(field).toBeInViewport();
  const pane = page.locator(".progression-page__main");
  await pane.evaluate((el) => {
    el.scrollTop = 100;
  });
  expect(await pane.evaluate((el) => el.scrollTop)).toBe(100);
  // The picker can be the first row. Establish its visible position before
  // measuring the edit, since a click scrolls an offscreen button into view.
  await field.scrollIntoViewIfNeeded();
  await expect(field).toBeInViewport({ ratio: 1 });
  const before = await field.boundingBox();
  await field.click();
  await page
    .getByRole("button", {
      name: "Ancestry feat access: Human, activate to select",
      exact: true,
    })
    .click();
  await expect(path).toContainText("Leads to 19 options");
  await expect(field).toBeFocused();
  await expect(link(page, "Natural Ambition")).toBeVisible();
  await page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
      ),
  );
  expect(Math.abs((await field.boundingBox())!.y - before!.y)).toBeLessThan(4);
  await path
    .getByRole("button", { name: "Remove selected Human from Ancestry feat access" })
    .click();
  await expect(path).toContainText("Leads to 531 options");
  await expect(field).toBeFocused();
  expect(Math.abs((await field.boundingBox())!.y - before!.y)).toBeLessThan(4);
});
test("a paged ancestry picker keeps its position and keyboard focus through search, Retry and removal", async ({
  page,
}) => {
  test.setTimeout(60_000);
  let reject = true;
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind !== "input_options" || read.query !== "Human" || !reject)
      return route.continue();
    reject = false;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Options could not load." },
    });
  });
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(paragon) + "&view=list",
  );
  await link(page, "Choose an ancestry feat").click();
  const path = page.getByRole("group", { name: "Current path", exact: true });
  const trigger = path.getByRole("button", {
    name: "Ancestry feat access",
    exact: true,
  });
  await trigger.click();
  const menu = page.getByRole("dialog", { name: "Ancestry feat access choices" });
  const search = menu.getByRole("textbox");
  await expect(search).toBeFocused();
  const initial = await menu.boundingBox();
  const stable = async () =>
    expect
      .poll(async () => {
        const box = await menu.boundingBox();
        return box
          ? Math.abs(box.y - initial!.y) + Math.abs(box.height - initial!.height)
          : Infinity;
      })
      .toBeLessThan(3);
  const next = menu.getByRole("button", { name: "Next", exact: true });
  const previous = menu.getByRole("button", { name: "Previous", exact: true });
  for (const [button, num] of [
    [next, 2],
    [previous, 1],
  ] as const) {
    await expect(button).toBeEnabled();
    await button.press("Enter");
    await expect(menu).toContainText("Page " + num + " of");
    await expect(button).toBeFocused();
    await stable();
  }
  await search.fill("nothing-matches-here");
  await expect(menu).toContainText("No matching options");
  await stable();
  await search.fill("Human");
  const retry = menu.getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  await stable();
  await retry.press("Enter");
  const human = menu.getByRole("button", {
    name: "Ancestry feat access: Human, activate to select",
    exact: true,
  });
  await expect(human).toBeEnabled();
  await expect(search).toBeFocused();
  await stable();
  await human.click();
  await expect(path).toContainText("Leads to 19 options");
  await trigger.click();
  await menu
    .getByRole("button", { name: /Human, selected.*activate to remove/ })
    .press("Enter");
  await expect(path).toContainText("Any ancestry");
  await expect(path).toContainText("Leads to 531 options");
});

for (const mode of ["list", "graph", "explore"] as const) {
  test(
    "a slow ancestry edit keeps the picker and the current offer together in " + mode,
    async ({ page }) => {
      test.setTimeout(60000);
      const search = Promise.withResolvers<void>();
      const update = Promise.withResolvers<void>();
      // Hold a later options page while the scoped picker is open.
      const later = Promise.withResolvers<void>();
      const searches: string[] = [];
      await page.route("**/api/progression/subject", async (route) => {
        const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
        if (read.kind === "input_options") {
          searches.push(read.query);
          await search.promise;
        }
        if (read.kind === "path_context" && read.edit) await update.promise;
        if (read.kind === "choice_options" && read.offset > 0) await later.promise;
        await route.continue();
      });
      await page.goto(
        mode === "explore"
          ? "/records/" + paragon + "?record_view=explore&record_tab=progression"
          : "/characters/progression?record=" +
              encodeURIComponent(paragon) +
              "&view=" +
              mode,
      );
      await link(page, "Choose an ancestry feat").click();
      const path = page.getByRole("group", { name: "Current path", exact: true });
      const field = path.getByRole("button", {
        name: "Ancestry feat access",
        exact: true,
      });
      const popup = page.getByRole("dialog", { name: "Ancestry feat access choices" });
      const searchField = popup.getByRole("textbox", {
        name: "Search ancestry feat access choices",
      });
      await expect(path).toContainText("Any ancestry");
      await field.click();
      await expect(popup.getByText("Aiuvarin", { exact: true })).toBeVisible();
      const start = await field.boundingBox();
      later.resolve();
      await expect
        .poll(async () => Math.abs((await field.boundingBox())!.y - start!.y))
        .toBeLessThan(8);
      await searchField.fill("Human");
      await expect.poll(() => searches).toEqual(["Human"]);
      await expect(field).toHaveAttribute("aria-expanded", "true");
      await expect(popup).toBeVisible();
      await expect(popup).not.toContainText("No matching options");
      await searchField.press("Enter");
      await expect(searchField).toBeFocused();
      await expect(searchField).toHaveValue("Human");
      search.resolve();
      // Human is also on the first, unfiltered page. Wait for the search
      // result before trying to scroll to or activate that row.
      await expect(popup).toContainText("1 option");
      await popup
        .getByRole("button", {
          name: "Ancestry feat access: Human, activate to select",
          exact: true,
        })
        .click();
      await expect(path.locator('[aria-busy="true"]')).toBeVisible();
      await expect(path).toContainText("Leads to 531 options");
      await expect(path).toContainText("Any ancestry");
      update.resolve();
      await expect(path).toContainText("Leads to 19 options");
      await expect(path).toContainText("Human");
      await expect(field).toBeFocused();
      await expect(field).toBeInViewport();
      await expect
        .poll(async () => Math.abs((await field.boundingBox())!.y - start!.y))
        .toBeLessThan(8);
      await field.press("Tab");
      await expect(
        path.getByRole("button", {
          name: "Remove selected Human from Ancestry feat access",
        }),
      ).toBeFocused();
      await page.goBack();
      await expect(path).toContainText("Any ancestry");
      await expect(field).toBeInViewport();
    },
  );
}

test("a member’s trained skill returns to the same grant in List and Graph", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=classes%3A15Yc1r6s9CEhSTMe&view=list",
  );
  const bloodline = "Bloodline: Aberrant";
  const skill = "Trained in Occultism";
  await link(page, "Choose a bloodline").click();
  await link(page, bloodline).click();
  await expect(
    page.getByRole("heading", { name: bloodline, exact: true }),
  ).toBeVisible();
  await expect(link(page, skill)).toBeVisible();
  const member = page.url();
  expect(new URL(member).searchParams.has("scope")).toBe(true);
  await link(page, skill).click();
  await expect(page.getByRole("heading", { name: skill, exact: true })).toBeVisible();
  await link(page, bloodline).click();
  await expect(page).toHaveURL(member);

  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.locator(".progression-graph__inspector");
  const action = (name: string) => inspector.getByRole("button", { name, exact: true });
  await action("Draw " + skill + " in graph").click();
  await action("Follow " + skill + " in graph").click();
  await expect(
    inspector.getByRole("heading", { name: skill, exact: true }),
  ).toBeVisible();
  await inspector.getByRole("button", { name: /^Class features/ }).click();
  await action("Follow " + bloodline + " in graph").click();
  await expect(
    inspector.getByRole("heading", { name: bloodline, exact: true }),
  ).toBeVisible();
  await expect(page.locator(".progression-graph__card")).toHaveCount(2);
  await expect(page.locator("[data-graph-connection]")).toHaveCount(1);
});

test("a failed choice continuation keeps the first page, then retries its exact scope and restores a later member", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const release = Promise.withResolvers<void>();
  const reads: ProgressionSubjectRequest[] = [];
  // Strict Mode can cancel the first request and immediately issue another.
  // Fail until Retry and count the responses that reached the browser.
  let failPage = true;
  page.on("response", (response) => {
    if (!response.url().endsWith("/api/progression/subject")) return;
    const request: ProgressionSubjectRequest = response.request().postDataJSON();
    if (request.read.kind === "choice_options") reads.push(request);
  });
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (!failPage || request.read.kind !== "choice_options") return route.continue();
    await release.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "The next page could not load." },
    });
  });
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(cleric) + "&view=list",
  );
  const choose = link(page, "Choose a deity");
  await expect(choose).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Current deity", exact: true }),
  ).toHaveCount(0);
  await expect(
    page.getByText("Choose only if you don’t already follow a deity.", { exact: true }),
  ).toBeVisible();
  await expect(choose.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 476 options",
  );
  await expect(page.getByText("Leads to 476 options", { exact: true })).toHaveCount(1);
  await expect(link(page, "Deities")).toHaveCount(0);
  await choose.click();
  const first = link(page, "Aakriti");
  const jump = page
    .getByRole("navigation", { name: "On this page" })
    .getByRole("button", { name: "Options", exact: true });
  const current = page
    .getByText("Current path", { exact: true })
    .locator("xpath=ancestor::li[1]");
  try {
    await expect(first).toBeVisible();
    await expect(current).toContainText("Cleric Dedication");
    await expect(
      options(page).getByRole("status", { name: "Loading relationships…" }),
    ).toBeVisible();
    await expect(jump).not.toHaveAttribute("aria-description");
  } finally {
    release.resolve();
  }
  const retry = options(page).getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  await expect(first).toBeVisible();
  await expect(jump).not.toHaveAttribute("aria-description");
  failPage = false;
  await retry.click();
  await expect(jump).toHaveAttribute("aria-description", "476", { timeout: 25_000 });
  expect(reads.map(({ read }) => ("offset" in read ? read.offset : undefined))).toEqual(
    [72, 72, 144, 216, 288, 360, 432],
  );
  expect(reads[0].visit_scope).toBeTruthy();
  for (const request of reads)
    expect(request).toMatchObject({
      artifact_generation: reads[0].artifact_generation,
      visit_scope: reads[0].visit_scope,
      include_option_counts: true,
      include_build_choices: true,
    });
  const path = page.url();
  const torag = link(page, "Torag");
  await torag.click();
  await expect(
    page.getByText("Through Cleric Dedication", { exact: true }),
  ).toBeVisible();
  await expect(link(page, "Worship Torag")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(path);
  await expect(torag).toBeFocused();
  await expect(current).toContainText("Cleric Dedication");
});

test("Explore preserves a scoped choice, flat option rows and its restricted Graph while switching paths", async ({
  page,
}) => {
  await page.goto("/records/" + bard + "?record_view=explore&record_tab=progression");
  await link(page, "Choose a muse").press("Enter");
  const enigma = link(page, "Enigma");
  const row = enigma.locator("xpath=ancestor::li[1]");
  await expect(row).toContainText("Leads to 8 options");
  await expect(link(page, "Open this path in Characters")).toHaveAttribute(
    "href",
    /[?&]choice=.+&scope=.+&view=list/,
  );
  await expect(link(page, "Read Enigma")).toHaveAttribute(
    "href",
    /^\/records\/classfeatures:/,
  );
  const switchPath = page.getByRole("link", {
    name: /^Choose a muse through Bard via /,
  });
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (request.read.kind === "choice_overview") await release.promise;
    await route.continue();
  });
  try {
    await switchPath.click();
    await expect(
      page.getByText("Opening Choose a muse…", { exact: true }),
    ).toBeVisible();
    await expect(row).toContainText("Leads to 8 options");
    await expect(
      page.getByText("Current path", { exact: true }).locator("xpath=ancestor::li[1]"),
    ).toContainText("Bard Dedication");
  } finally {
    release.resolve();
  }
  await expect(row).toContainText("Leads to 7 options");
  await expect(
    options(page).getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
  await expect(enigma).toBeInViewport();
  await page.goBack();
  await expect(switchPath).toBeFocused();
  await expect(row).toContainText("Leads to 8 options");
  await expect(
    options(page).getByRole("button", { name: "Expand Enigma" }),
  ).toHaveCount(0);
  await expect(row.getByRole("link", { name: "Bardic Lore", exact: true })).toHaveCount(
    0,
  );
  const href = await enigma.getAttribute("href");
  expect(href).toMatch(/[?&]record=.+&scope=.+&view=list/);
  const [newTab] = await Promise.all([
    page.context().waitForEvent("page"),
    enigma.click({ modifiers: ["ControlOrMeta"] }),
  ]);
  try {
    await expect(newTab).toHaveURL(new URL(href!, page.url()).href);
    await expect(
      newTab.getByText("Through Bard Dedication", { exact: true }),
    ).toBeVisible();
    await newTab.reload();
    await expect(
      newTab.getByText("Through Bard Dedication", { exact: true }),
    ).toBeVisible();
  } finally {
    await newTab.close();
  }
  await enigma.click();
  await expect(
    page.getByText("Through Bard Dedication", { exact: true }),
  ).toBeVisible();
  await expect(link(page, "Open this path in Characters")).toHaveAttribute(
    "href",
    href!,
  );
  await page.getByText("Graph", { exact: true }).click();
  await expect(link(page, "Open this path in Characters")).toHaveAttribute(
    "href",
    href!.replace("view=list", "view=graph"),
  );
  await expect(page.locator(".progression-graph__inspector")).toContainText(
    "Through Bard Dedication",
  );
  await expect(
    page.locator(".progression-graph__card").filter({ hasText: "Enigma" }),
  ).toContainText("Leads to 8 options");
  await expect(
    page
      .locator(".progression-graph__inspector")
      .getByRole("link", { name: "Bardic Lore", exact: true }),
  ).toBeVisible();
  await page.getByText("List", { exact: true }).click();
  await expect(
    page.getByText("Through Bard Dedication", { exact: true }),
  ).toBeVisible();
  await expect(link(page, "Open this path in Characters")).toHaveAttribute(
    "href",
    href!,
  );
  await page.goBack();
  await expect(enigma).toBeFocused();
  await expect(row.getByRole("link", { name: "Bardic Lore", exact: true })).toHaveCount(
    0,
  );
});

test.describe("narrow touch navigation", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("a heritage counts the two available feats while keeping the title as the way in", async ({
    page,
  }) => {
    await page.goto(
      "/characters/progression?record=ancestries%3Au1VJEXsVlmh3Fyx0&view=list",
    );
    await link(page, "Vishkanya heritages").tap();
    const oldBlood = link(page, "Old-Blood Vishkanya");
    const row = oldBlood.locator("xpath=ancestor::li[1]");
    await expect(row.getByText("Leads to 2 options", { exact: true })).toBeVisible();
    await expect(row.getByRole("button", { name: /Expand/ })).toHaveCount(0);
    await expect(
      link(page, "Elusive Vishkanya").locator("xpath=ancestor::li[1]"),
    ).not.toContainText("Leads to");
    await oldBlood.tap();
    for (const name of ["Courtly Graces", "Streetwise"])
      await expect(link(page, name)).toBeVisible();
    await page.goBack();
    await expect(oldBlood).toBeFocused();
    await expect(oldBlood).toBeInViewport();
  });

  test("two deities with the same count lead to differently qualified champion causes", async ({
    page,
  }) => {
    test.setTimeout(60_000);
    await page.goto(
      "/characters/progression?record=feats-srd%3A0YjetnLVIUz9zQt5&view=list",
    );
    await expect(link(page, "Choose a cause")).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Current deity", exact: true }),
    ).toHaveCount(0);
    await link(page, "Choose a deity").tap();
    await expect(page.getByText("Current path", { exact: true })).toBeVisible();
    const causes = [];
    for (const [deity, admitted, excluded, requires] of [
      ["Sarenrae", "Grandeur", "Desecration", "Requires holy sanctification."],
      ["Asmodeus", "Desecration", "Grandeur", "Requires unholy sanctification."],
    ]) {
      const member = link(page, deity);
      await member.tap({ timeout: 20_000 });
      await expect(
        page.getByRole("heading", { name: deity, exact: true }),
      ).toBeVisible();
      const choice = link(page, "Choose a cause");
      await expect(choice.locator("xpath=ancestor::li[1]")).toContainText(
        "Leads to 5 options",
      );
      causes.push(await choice.getAttribute("href"));
      await choice.tap();
      await expect(
        page.getByText("Causes available with " + deity + ".", { exact: true }),
      ).toBeVisible();
      await expect(
        page
          .getByText("Current path", { exact: true })
          .locator("xpath=ancestor::li[1]"),
      ).not.toContainText("If you already follow a deity");
      await expect(link(page, admitted).locator("xpath=ancestor::li[1]")).toContainText(
        requires,
      );
      await expect(link(page, excluded)).toHaveCount(0);
      expect(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= window.innerWidth,
        ),
      ).toBe(true);
      await expect(
        page.getByRole("button", { name: "Deity", exact: true }),
      ).toHaveCount(0);
      const widen = link(page, "View all causes");
      await expect(link(page, "View general choice")).toHaveCount(0);
      const narrowed = page.url();
      await widen.tap();
      await expect(link(page, excluded)).toBeVisible();
      await expect(options(page).getByRole("listitem")).toHaveCount(7);
      await expect(
        page
          .getByText("Current path", { exact: true })
          .locator("xpath=ancestor::li[1]"),
      ).toContainText("Champion Dedication");
      await expect(widen).toHaveCount(0);
      await page.goBack();
      await expect(page).toHaveURL(narrowed);
      await expect(widen).toBeFocused();
      await expect(link(page, excluded)).toHaveCount(0);
      await page.goBack();
      await expect(choice).toBeFocused();
      await page.goBack();
      await expect(member).toBeFocused();
    }
    expect(causes[0]).not.toBe(causes[1]);
  });
});

test("Champion causes keep their source when widening a deity path in Graph", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(
    "/characters/progression?record=feats-srd%3A0YjetnLVIUz9zQt5&view=list",
  );
  const direct = link(page, "Choose a cause");
  const all = await direct.getAttribute("href");
  await direct.click();
  await expect(options(page).getByRole("listitem")).toHaveCount(7);
  await expect(page.getByRole("button", { name: "Deity", exact: true })).toHaveCount(0);
  await expect(link(page, "View all causes")).toHaveCount(0);
  await page.goBack();
  await link(page, "Choose a deity").click();
  await link(page, "Sarenrae").click({ timeout: 20000 });
  await link(page, "Choose a cause").click();
  await expect(link(page, "View all causes")).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const panel = page.getByRole("complementary", { name: "Selected graph entry" });
  const widen = panel.getByRole("link", { name: "View all causes", exact: true });
  await expect(panel).toContainText("Causes available with Sarenrae.");
  await expect(panel).toContainText("Requires holy sanctification.");
  await expect(panel).not.toContainText("Desecration");
  await expect(panel.getByRole("button", { name: "Deity", exact: true })).toHaveCount(
    0,
  );
  const restricted = page.url();
  await widen.click();
  await expect(page).toHaveURL(
    new URL(all!.replace("view=list", "view=graph"), restricted).href,
  );
  await expect(panel).toContainText("Through Champion Dedication");
  await expect(panel).toContainText("Desecration");
  await expect(panel).toContainText("Requires unholy sanctification.");
  await expect(widen).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(restricted);
  await expect(widen).toBeVisible();
  await expect(panel).toContainText("Causes available with Sarenrae.");
  await expect(panel).not.toContainText("Desecration");

  const cards = page.locator("[data-graph-node]");
  const drawnChoice = cards.filter({ hasText: "Choose a cause" });
  const provider = "Through Champion Dedication";
  await expect(drawnChoice).toContainText(provider);
  await panel
    .getByRole("button", { name: "Draw on graph for Options", exact: true })
    .click();
  await expect(cards).toHaveCount(6);
  await expect(cards.filter({ hasText: provider })).toHaveCount(1);
  await expect(drawnChoice).toContainText(provider);
  await panel
    .getByRole("button", { name: "Draw Champion Dedication in graph", exact: true })
    .click();
  await expect(cards).toHaveCount(7);
  await expect(cards.filter({ hasText: provider })).toHaveCount(0);
  await expect(panel).toContainText(provider);
  await expect(cards.filter({ hasText: "Grandeur" })).toHaveAccessibleName(
    "Grandeur, Level 1",
  );
});

test("a scoped requirement keeps its fact and filtered choices across List and Graph", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(
    "/characters/progression?record=feats-srd%3AXmvIQ4iJ2euOgLYb&view=list",
  );
  await link(page, "Worship an individual deity").click();
  const title = page.getByRole("heading", {
    name: "Worship an individual deity",
    exact: true,
  });
  await expect(title).toBeVisible();
  const url = page.url();
  expect(url).toMatch(/[?&]requirement=.+&scope=.+&view=list/);
  const provider = link(page, "Choose a deity");
  await expect(provider).toBeVisible();
  const rule = "You can worship a deity without gaining class benefits.";
  await expect(page.getByText(rule, { exact: true })).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(url.replace("view=list", "view=graph"));
  await expect(provider).toHaveAttribute("href", /choice=.+&scope=.+&view=graph/);
  await expect(page.locator(".progression-graph__inspector")).toContainText(rule);
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(url);
  await expect(title).toBeVisible();
  await provider.click();
  await expect(
    page.getByText(/Showing choices for .*Worship an individual deity/),
  ).toBeVisible();
  await expect(options(page)).toHaveCount(0);
  const avenger = link(page, "Choose a deity through Avenger");
  await avenger.click();
  const count = page
    .getByRole("navigation", { name: "On this page" })
    .getByRole("button", { name: "Options", exact: true });
  await expect(count).toHaveAttribute("aria-description", "419", { timeout: 20_000 });
  await link(page, "View all sources").click();
  await expect(options(page)).toHaveCount(0);
  await avenger.click();
  await expect(count).toHaveAttribute("aria-description", "458", { timeout: 20_000 });
});

test("Order Explorer exposes the first-level feat alongside all Leaf Order dependents only on the selected path", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd%3A9onf3uGvZRnNLPR6&view=list",
  );
  await link(page, "Choose a druidic order").click();
  await expect(page.getByText("Current path", { exact: true })).toBeVisible();
  const leaf = link(page, "Leaf Order");
  await expect(leaf.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 10 options",
  );
  await leaf.click();
  await expect(page).toHaveURL(/[?&]scope=/);
  const feat = options(page).getByRole("link", { name: "Leshy Familiar", exact: true });
  await expect(feat).toBeVisible();
  await expect(options(page).getByRole("listitem")).toHaveCount(1);
  await expect(options(page)).toContainText("Level 1");
  await expect(
    options(page).getByRole("link", { name: "Leaf Order", exact: true }),
  ).toBeVisible();
  const required = page.getByRole("region", { name: "Required by", exact: true });
  await expect(
    required.getByRole("link", { name: "Leshy Familiar", exact: true }),
  ).toBeVisible();
  await expect(
    required.getByRole("link", { name: "Forest Passage", exact: true }),
  ).toBeVisible();
  await link(page, "View general progression").click();
  await expect(page).not.toHaveURL(/[?&]scope=/);
  await expect(options(page)).toHaveCount(0);
  await expect(
    required.getByRole("link", { name: "Leshy Familiar", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(feat).toBeVisible();
});

test("a lasting cantrip choice links back to its heritage and keeps later feats separate", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=heritages%3Ae6ykfotynKPzR2PT&view=list",
  );
  const spells = options(page);
  const lance = spells.getByRole("link", { name: "Divine Lance", exact: true });
  await expect(lance).toBeVisible();
  await expect(
    spells.getByRole("link", { name: "Forbidding Ward", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("region", { name: "Required by", exact: true }),
  ).toContainText("River Adaptation");
  await lance.click();
  const sources = page.getByRole("region", { name: "Available through", exact: true });
  await expect(
    sources.getByRole("link", { name: "Makari Lizardfolk", exact: true }),
  ).toBeVisible();
  await expect(sources).toContainText(
    "Choose one innate divine cantrip to cast at will.",
  );
  await page.goBack();
  await expect(lance).toBeFocused();
});

test("a failed Graph switch keeps the scoped record and retries its exact path", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=" + bard + "&view=list");
  await link(page, "Choose a muse").click();
  await link(page, "Enigma").click();
  await expect(
    page.getByRole("heading", { name: "Enigma", exact: true, level: 1 }),
  ).toBeVisible();
  const provider = page.getByText("Through Bard Dedication", { exact: true });
  const title = page.getByRole("heading", { name: "Enigma", exact: true });
  await expect(provider).toBeVisible();
  const url = page.url();
  const release = Promise.withResolvers<void>();
  const graphReads: ProgressionRequest[] = [];
  await page.route("**/api/records/progression", async (route) => {
    const request: ProgressionRequest = route.request().postDataJSON();
    if (request.read.kind !== "graph_root") return route.continue();
    graphReads.push(request);
    if (graphReads.length > 1) return route.continue();
    await release.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Graph could not load." },
    });
  });
  try {
    await page.getByText("Graph", { exact: true }).click();
    await expect.poll(() => graphReads.length).toBe(1);
    await expect(title).toBeVisible();
    await expect(provider).toBeVisible();
    await expect(page).toHaveURL(url);
  } finally {
    release.resolve();
  }
  const retry = page.getByRole("button", { name: "Retry", exact: true });
  await expect(retry).toBeVisible();
  await expect(title).toBeVisible();
  await expect(provider).toBeVisible();
  await retry.click();
  await expect(page.locator(".progression-graph__viewport")).toBeVisible();
  await expect(page).toHaveURL(url.replace("view=list", "view=graph"));
  await expect(
    page.locator(".progression-graph__card").filter({ hasText: "Enigma" }),
  ).toContainText("Leads to 8 options");
  expect(graphReads).toHaveLength(2);
  for (const read of graphReads) {
    expect(read).toMatchObject({
      visit_scope: Buffer.from(
        new URL(url).searchParams.get("scope")!,
        "base64url",
      ).toString(),
      include_build_choices: true,
      include_option_counts: true,
    });
  }
});

test("Graph compares destinations before drawing, follows a decision and switches sources without merging them", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(cleric) + "&view=graph",
  );
  const cards = page.locator(".progression-graph__card");
  const panel = page.locator(".progression-graph__inspector");
  const root = cards.filter({ hasText: "Cleric Dedication" });
  await expect(root).toContainText("Leads to 7 options");
  await expect(root).toHaveAccessibleName("Cleric Dedication, Level 2");
  await expect(root).toHaveAccessibleDescription("Leads to 7 options");
  const decision = panel.getByRole("link", { name: "Choose a deity", exact: true });
  await expect(decision.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 476 options",
  );
  await expect(
    panel.getByRole("button", { name: "Current deity", exact: true }),
  ).toHaveCount(0);
  await expect(panel.locator("[data-inspector-direction]").first()).toHaveAttribute(
    "data-inspector-direction",
    "up",
  );
  await expect(panel.getByText("Leads to 476 options", { exact: true })).toHaveCount(1);
  await expect(panel.getByRole("link", { name: "Deities", exact: true })).toHaveCount(
    0,
  );
  const original = page.url();
  await page
    .getByRole("button", { name: "Draw Choose a deity in graph", exact: true })
    .click();
  await expect(cards.filter({ hasText: "Choose a deity" })).toContainText(
    "Leads to 476 options",
  );
  await expect(cards.filter({ hasText: "Choose a deity" })).not.toContainText(
    "Through Cleric Dedication",
  );
  await expect(cards.filter({ hasText: "Aakriti" })).toHaveCount(0);
  await page
    .getByRole("button", { name: "Follow Choose a deity in graph", exact: true })
    .click();
  await expect(page).toHaveURL(original);
  await expect(
    panel.getByRole("link", { name: "Aakriti", exact: true }),
  ).toBeInViewport();
  await expect(
    panel.getByRole("button", { name: /^Show Cleric Dedication via Deity/ }),
  ).toBeInViewport();
  await expect(
    panel.getByRole("button", {
      name: "Follow Cleric Dedication in graph",
      exact: true,
    }),
  ).toBeVisible();
  await expect(
    panel.getByRole("button", { name: "Draw Cleric Dedication in graph" }),
  ).toHaveCount(0);
  await expect(panel.getByRole("link", { name: "Torag", exact: true })).toBeAttached({
    timeout: 25000,
  });
  await expect(panel.getByText("Other paths")).toHaveCount(0);
  await panel
    .getByRole("button", { name: "Draw Avenger and Choose a deity (458 options)" })
    .click();
  await expect(cards.filter({ hasText: "Choose a deity" })).toHaveCount(2);
  await expect(
    cards.filter({ hasText: "458 options" }).filter({ hasText: "Choose a deity" }),
  ).toHaveCount(1);
  await expect(
    cards.filter({ hasText: "476 options" }).filter({ hasText: "Choose a deity" }),
  ).toHaveCount(1);
  await expect(cards.filter({ hasText: "Aminara" })).toHaveCount(0);
  await expect(page).toHaveURL(original);
  await panel.getByRole("button", { name: "Remove Avenger from graph" }).click();
  await expect(cards.filter({ hasText: "Choose a deity" })).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(cards.filter({ hasText: "Choose a deity" })).toHaveCount(2);
  await link(page, "Explore from here").click();
  await expect(page).toHaveURL(/choice=.+&scope=.+&view=graph/);
  const route = page.url();
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(route.replace("view=graph", "view=list"));
  await expect(
    page.getByText("Current path", { exact: true }).locator("xpath=ancestor::li[1]"),
  ).toContainText("Cleric Dedication");
});

test("the Elf title opens the feat pool and the book reads the ancestry", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd:ihN8gkHSdPG9Trte&view=list",
  );
  const feats = link(page, "Elf");
  await expect(link(page, "Choose an ancestry")).toBeVisible();
  await expect(feats).toHaveCount(0);
  await link(page, "Choose an ancestry").click();
  await expect(feats).toHaveAttribute("href", /pool=.+&scope=.+&view=list/);
  await expect(link(page, "Read Elf")).toHaveAttribute(
    "href",
    /^\/records\/ancestries:/,
  );
  await expect(link(page, "Elf ancestry feats only")).toHaveCount(0);
  await expect(feats.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 50 options",
  );
  await page.getByText("Graph", { exact: true }).click();
  const panel = page.locator(".progression-graph__inspector");
  const draw = panel.getByRole("button", { name: "Draw Elf in graph", exact: true });
  await expect(draw.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 50 options",
  );
  await draw.click();
  await panel.getByRole("button", { name: "Follow Elf in graph", exact: true }).click();
  await expect(
    panel.getByRole("heading", { name: "Elf feats", exact: true }),
  ).toBeVisible();
  await expect(panel).toContainText("Through Adopted Ancestry");
  await expect(panel).not.toContainText("Heritage choices");
  await link(page, "Explore from here").click();
  await expect(page).toHaveURL(/pool=.+&scope=.+&view=graph/);
  await expect(
    page.locator(".progression-graph__card").filter({ hasText: "Elf" }),
  ).toContainText("Leads to 50 options");
  await expect(panel).not.toContainText("Browse all Elf feats");
  await expect(panel).not.toContainText("View full Elf progression");
  await panel.getByRole("link", { name: "Elf", exact: true }).click();
  await expect(page).toHaveURL(/record=ancestries[^&]+&view=graph/);
  await expect(panel).toContainText("Elf heritages");
  await expect(panel).toContainText("Elf feats");
  await expect(panel).not.toContainText("Ancient Elf");
  await expect(panel).not.toContainText("Unable to load");
});

test("a deity keeps the exact reverse sources and residual requirements on the graph", async ({
  page,
}) => {
  test.setTimeout(65000);
  await page.goto("/characters/progression?record=" + cleric + "&view=list");
  await link(page, "Choose a deity").click();
  await expect(link(page, "Good Neighbors")).toBeVisible();
  const optionsUrl = page.url();
  await link(page, "Good Neighbors").click();
  await link(page, "Choose a deity").click();
  await expect(
    page.getByText("Showing paths to Good Neighbors.", { exact: true }),
  ).toBeVisible();
  await expect(link(page, "Choose a deity through Avenger")).toHaveCount(0);
  await page.goto(optionsUrl);
  await link(page, "Torag").click();
  await link(page, "Worship Torag").click();
  await expect(link(page, "Worship an individual deity")).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const panel = page.locator(".progression-graph__inspector");
  await expect(
    panel.getByRole("link", { name: "Forge-Blessed Shot", exact: true }),
  ).toBeVisible();
  await panel
    .getByRole("link", { name: "Worship an individual deity", exact: true })
    .click();
  await expect(
    panel
      .getByRole("link", { name: "Mortal Herald Dedication", exact: true })
      .locator("xpath=ancestor::li[1]"),
  ).toContainText("Master in Religion or Crafting for this deity.");
  const action = (name: string) => panel.getByRole("button", { name, exact: true });
  await action("Draw Mortal Herald Dedication in graph").click();
  await action("Follow Mortal Herald Dedication in graph").click();
  await expect(action("Draw Worship an individual deity in graph")).toHaveCount(0);
  await action("Follow Worship an individual deity in graph").click();
  await expect(
    panel.getByRole("heading", { name: "Worship an individual deity", exact: true }),
  ).toBeVisible();
});

test("removing a general Enigma branch preserves the drawn Bard Dedication reference", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=" + bard + "&view=list");
  await link(page, "Choose a muse").click();
  await link(page, "Enigma").click();
  await expect(
    page.getByRole("heading", { name: "Enigma", exact: true, level: 1 }),
  ).toBeVisible();
  await expect(
    page.getByText("Through Bard Dedication", { exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const panel = page.locator(".progression-graph__inspector");
  const act = (name: string) => panel.getByRole("button", { name, exact: true });
  const enigma = page
    .locator(".progression-graph__card")
    .filter({ hasText: "Enigma" })
    .filter({ hasText: /Leads to [78] options/ });
  await act("Draw Ritual Researcher in graph").click();
  await act("Draw Bardic Lore in graph").click();
  await act("Follow Bardic Lore in graph").click();
  await act("Draw Enigma in graph").click();
  await act("Follow Enigma in graph").click();
  await expect(enigma).toHaveCount(2);
  await act("Draw Ritual Researcher in graph").click();
  await expect(act("Follow Ritual Researcher in graph")).toBeVisible();
  await act("Remove from graph for Required by").click();
  await expect(act("Draw Ritual Researcher in graph")).toBeVisible();
  await expect(enigma).toHaveCount(2);
  await expect(
    page.locator(".progression-graph__card").filter({ hasText: "Ritual Researcher" }),
  ).toHaveCount(1);
});

test("one deity selection has one chain and ordinary references stay navigable", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1580, height: 980 });
  await page.goto(
    "/characters/progression?record=classfeatures%3AehL7mnkqxN5wIkgu&view=graph",
  );
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  const action = (name: string) => inspector.getByRole("button", { name, exact: true });
  async function follow(name: string) {
    await action("Draw " + name + " in graph").click();
    await action("Follow " + name + " in graph").click();
    await expect(
      inspector.getByRole("heading", { name, exact: true }).first(),
    ).toBeVisible();
  }
  await expect(action("Draw Choose a deity in graph")).toBeVisible();
  await expect(action("Draw Aminara in graph")).toHaveCount(0);
  await follow("Choose a deity");
  await follow("Aminara");
  await expect(
    page.locator("[data-graph-node]").filter({ hasText: "Choose a deity" }),
  ).toHaveCount(1);
  const edges = page
    .getByRole("list", { name: "Graph connections" })
    .getByRole("button");
  await expect(
    edges.filter({ hasText: /^Deity \(Champion\) offers Choose a deity$/ }),
  ).toHaveCount(1);
  await expect(
    edges.filter({ hasText: /^Choose a deity offers Aminara$/ }),
  ).toHaveCount(1);
  await expect(edges.filter({ hasText: /^Deity \(Champion\) .*Aminara$/ })).toHaveCount(
    0,
  );
  await follow("Aminara as your deity");
  await expect(action("Draw Aminara in graph")).toHaveCount(0);
  await expect(
    inspector.getByRole("link", { name: "View Aminara progression", exact: true }),
  ).toBeVisible();
});

test("a shared member keeps verified effects, one List path and independently removable sources", async ({
  page,
}) => {
  test.setTimeout(100000);
  await page.setViewportSize({ width: 1580, height: 980 });
  await page.goto("/characters/progression?record=" + cleric + "&view=graph");
  const panel = page.getByRole("complementary", { name: "Selected graph entry" });
  const action = (name: string) => panel.getByRole("button", { name, exact: true });
  const cards = page.locator("[data-graph-node]");
  const card = (name: string) =>
    cards.filter({ has: page.getByText(name, { exact: true }) });
  const question = card("Choose a deity");
  const smaller = question.filter({ hasText: "458 options" });
  const larger = question.filter({ hasText: "476 options" });
  const draw = async (name: string) => {
    await action("Draw " + name + " in graph").click();
    await action("Follow " + name + " in graph").click();
    await expect(
      panel.getByRole("heading", { name, exact: true }).first(),
    ).toBeVisible();
  };
  await draw("Choose a deity");
  await expect(card("Deity (Cleric)")).toHaveCount(1);
  await action("Draw Avenger and Choose a deity (458 options)").click();
  await expect(smaller).toHaveCount(1);
  await action("Draw Vindicator and Choose a deity (458 options)").click();
  await expect(card("Vindicator")).toHaveCount(1);
  await expect(question).toHaveCount(2);
  await smaller.click();
  await draw("Aminara");
  const nature = action("Draw Trained in Nature in graph");
  await expect(nature.locator("xpath=ancestor::li[1]")).toContainText(
    "Through Avenger",
  );
  await panel.getByRole("button", { name: "Explore from here", exact: true }).click();
  const picker = page.getByRole("dialog", { name: "Choose a path" });
  const paths = picker.getByRole("link");
  await expect(paths).toHaveText(["Avenger", "Vindicator"]);
  expect(await paths.first().getAttribute("href")).not.toBe(
    await paths.last().getAttribute("href"),
  );
  await page.keyboard.press("Escape");
  await expect(picker).toBeHidden();
  const pivot = action("Explore from here");
  await pivot.click();
  await paths.first().press("Enter");
  await expect(page).toHaveURL(/record=deities/);
  await page.goBack();
  await expect(pivot).toBeFocused();
  await page.getByText("List", { exact: true }).click();
  await picker.getByRole("button", { name: "Vindicator" }).click();
  await expect(page).toHaveURL(/view=list/);
  await expect(page.getByText("Through Vindicator", { exact: true })).toBeVisible();
  await expect(link(page, "Trained in Nature")).toHaveCount(0);
  await page.getByText("Graph", { exact: true }).click();
  await expect(smaller).toHaveCount(1);
  await expect(larger).toHaveCount(1);
  await expect(panel).toContainText("Through Vindicator");
  await draw("Trained in Nature");
  await expect(card("Trained in Nature")).toContainText("Through Avenger");
  await smaller.click();
  await action("Remove Avenger from graph").click();
  await expect(card("Trained in Nature")).toHaveCount(0);
  await expect(card("Aminara")).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(card("Trained in Nature")).toContainText("Through Avenger");
  await larger.click();
  await draw("Aminara");
  await expect(card("Aminara")).toHaveCount(1);
  await expect(
    page
      .locator("[data-graph-connection]")
      .filter({ hasText: /^Choose a deity offers Aminara$/ }),
  ).toHaveCount(2);
  await expect(card("Trained in Nature")).toContainText("Cleric Dedication");
  await expect(card("Trained in Nature")).not.toContainText("Vindicator");
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(/view=list/);
  await expect(link(page, "Trained in Nature")).toBeVisible();
});

test("a second source supports already drawn choices through the next shared pool", async ({
  page,
}) => {
  test.setTimeout(90000);
  await page.setViewportSize({ width: 1580, height: 980 });
  await page.goto(
    "/characters/progression?record=classfeatures%3AehL7mnkqxN5wIkgu&view=graph",
  );
  const panel = page.getByRole("complementary", { name: "Selected graph entry" });
  const action = (name: string) => panel.getByRole("button", { name, exact: true });
  const card = (name: string) =>
    page
      .locator("[data-graph-node]")
      .filter({ has: page.getByText(name, { exact: true }) });
  const draw = async (name: string) => {
    await action("Draw " + name + " in graph").click();
    await action("Follow " + name + " in graph").click();
    await expect(
      panel.getByRole("heading", { name, exact: true }).first(),
    ).toBeVisible();
  };
  await draw("Choose a deity");
  await action("Draw Champion in graph").click();
  await expect(action("Remove Champion from graph")).toBeVisible();
  await draw("Aminara");
  await draw("Choose a cause");
  await action("Draw Grandeur in graph").click();
  await expect(card("Grandeur")).toHaveCount(1);
  await card("Choose a deity").click();
  let reject = true;
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind !== "choice_members" || !reject) return route.continue();
    const response = await route.fetch();
    const json: ProgressionSubjectResponse = await response.json();
    if (json.result.kind !== "choice_members")
      throw new Error("Expected a membership response");
    reject = false;
    await route.fulfill({
      response,
      json: {
        ...json,
        result: { ...json.result, page: { ...json.result.page, entries: [] } },
      },
    });
  });
  await action("Draw Champion Dedication in graph").click();
  const retry = action("Retry drawing Champion Dedication in graph");
  await expect(retry).toBeVisible();
  await expect(card("Choose a cause")).not.toContainText("Champion Dedication");
  await expect(card("Grandeur")).toHaveCount(1);
  await retry.click();
  await expect(action("Remove Champion Dedication from graph")).toBeVisible();
  await expect(card("Choose a cause")).toHaveCount(1);
  await card("Choose a cause").click();
  await page.getByText("List", { exact: true }).click();
  const chooser = page.getByRole("dialog", { name: "Choose a path" });
  await expect(
    chooser.getByRole("button", { name: "Champion", exact: true }),
  ).toBeFocused();
  await expect(
    chooser.getByRole("button", { name: "Champion Dedication", exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(chooser).toBeHidden();
  await card("Choose a deity").click();
  await action("Remove Champion from graph").click();
  await expect(card("Choose a cause")).toContainText("Through Champion Dedication");
  await expect(card("Grandeur")).toHaveCount(1);
  await expect(card("Justice")).toHaveCount(0);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(card("Choose a cause")).toContainText("Champion, Champion Dedication");
  await expect(card("Grandeur")).toHaveCount(1);
});

test("later choice pages and a scoped reverse visit keep a single selection", async ({
  page,
}) => {
  test.setTimeout(60000);
  await page.setViewportSize({ width: 1580, height: 980 });
  const root = "/characters/progression?record=classfeatures%3AehL7mnkqxN5wIkgu&view=";
  const panel = page.getByRole("complementary", { name: "Selected graph entry" });
  const action = (name: string) => panel.getByRole("button", { name, exact: true });
  const card = (name: string) =>
    page
      .locator("[data-graph-node]")
      .filter({ has: page.getByText(name, { exact: true }) });
  await page.goto(root + "graph");
  await action("Draw Choose a deity in graph").click();
  await expect(card("Choose a deity")).toHaveCount(1);
  await expect(action("Draw Torag in graph")).toHaveCount(0);
  await action("Follow Choose a deity in graph").click();
  await action("Draw Torag in graph").click({ timeout: 25000 });
  await expect(action("Follow Torag in graph")).toBeVisible();
  await expect(card("Torag")).toHaveCount(1);
  const edges = page
    .getByRole("list", { name: "Graph connections" })
    .getByRole("button");
  await expect(edges.filter({ hasText: /^Choose a deity offers Torag$/ })).toHaveCount(
    1,
  );
  await expect(edges.filter({ hasText: /^Deity \(Champion\) .*Torag$/ })).toHaveCount(
    0,
  );
  await page.goto(root + "list");
  await link(page, "Choose a deity").click();
  const href = await link(page, "Aminara").getAttribute("href");
  expect(href).toContain("scope=");
  await page.goto(href!.replace("view=list", "view=graph"));
  await expect(card("Aminara")).toHaveCount(1);
  await action("Draw Choose a deity in graph").click();
  await expect(card("Choose a deity")).toHaveCount(1);
  await expect(card("Aminara")).toHaveCount(1);
  await expect(
    edges.filter({ hasText: /^Choose a deity offers Aminara$/ }),
  ).toHaveCount(1);
});

test("a shared decision loads its own members and remembers manual reading on return", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  const requests: string[] = [];
  page.on("request", (request) => {
    if (/\/api\/(records\/progression|progression\/subject)$/.test(request.url())) {
      const { read } = request.postDataJSON() as
        ProgressionRequest | ProgressionSubjectRequest;
      requests.push(read.kind);
    }
  });
  await page.goto(
    "/characters/progression?record=classfeatures%3AehL7mnkqxN5wIkgu&view=list",
  );
  const choice = link(page, "Choose a deity");
  await expect(choice).toBeVisible();
  await expect(link(page, "Deific Weapon")).toBeVisible();
  await expect(link(page, "Champion's Aura")).toBeVisible();
  await expect(choice.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 476 options",
  );
  await expect(options(page)).toHaveCount(0);
  expect(
    requests.filter((k) =>
      ["direct_options", "choice_options", "choice_overview"].includes(k),
    ),
  ).toEqual([]);
  await choice.press("Enter");
  const title = options(page).getByRole("heading", { name: "Options", exact: true });
  const source = options(page).getByRole("button", {
    name: "Show Deity (Champion) in Available through",
  });
  await expect(title).toBeFocused();
  await expect(source).toBeInViewport();
  await expect(link(page, "Aakriti")).toBeInViewport();
  await source.click();
  const upstream = page.getByRole("heading", {
    name: "Available through",
    exact: true,
  });
  await expect(upstream).toBeFocused();
  await expect(upstream).toBeInViewport();
  const later = link(page, "Torag");
  await later.scrollIntoViewIfNeeded({ timeout: 25000 });
  await expect(later).toBeInViewport();
  await page.goBack();
  await expect(choice).toBeFocused();
  await page.goForward();
  await expect(later).toBeInViewport();
  await expect(title).not.toBeInViewport();
  await page.reload();
  await expect(title).not.toBeFocused();
});

test("a delayed choice yields to another action and an explicit retry lands on Options", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const release = Promise.withResolvers<void>();
  const failed = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (request.read.kind !== "choice_overview") return route.continue();
    await release.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Choice unavailable." },
    });
    failed.resolve();
  });
  await page.goto(
    "/characters/progression?record=feats-srd%3AihN8gkHSdPG9Trte&view=list",
  );
  const choice = link(page, "Choose an ancestry");
  try {
    await choice.press("Enter");
    await expect(
      page.getByText("Opening Choose an ancestry…", { exact: true }),
    ).toBeVisible();
    await choice.press("Tab");
    await expect(
      page.getByText("Opening Choose an ancestry…", { exact: true }),
    ).toHaveCount(0);
  } finally {
    release.resolve();
  }
  await failed.promise;
  await expect(choice).toBeVisible();
  await expect(
    page.getByRole("alert").filter({ hasText: "Could not open" }),
  ).toHaveCount(0);
  await choice.click();
  const retry = page.getByRole("button", { name: "Retry", exact: true });
  await expect(retry).toBeVisible();
  await page.unroute("**/api/progression/subject");
  await retry.click();
  await expect(
    options(page).getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
  await expect(link(page, "Anadi")).toBeInViewport();
});

test("the Graph title and drawn choice card reveal the same offer without moving focus off the card", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const root = "/characters/progression?record=feats-srd%3AihN8gkHSdPG9Trte&view=graph";
  const panel = page.getByRole("complementary", { name: "Selected graph entry" });
  const jump = panel.getByRole("button", {
    name: "Show Adopted Ancestry in Available through",
  });
  const first = panel.getByRole("link", { name: "Anadi", exact: true });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(root);
  await panel
    .getByRole("link", { name: "Choose an ancestry", exact: true })
    .press("Enter");
  await expect(jump).toBeInViewport();
  await expect(first).toBeInViewport();
  await expect(panel.getByText(/The GM decides/)).toHaveCount(1);
  await jump.press("Enter");
  await expect(
    panel.getByText("Available through", { exact: true }).first(),
  ).toBeInViewport();
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(root);
  await panel.getByRole("button", { name: "Draw Choose an ancestry in graph" }).click();
  const card = page
    .locator("[data-graph-node]")
    .filter({ hasText: "Choose an ancestry" });
  await expect(card).toHaveCount(1);
  await expect(first).toHaveCount(0);
  await card.press("Enter");
  await expect(first).toBeInViewport();
  await expect(jump).toBeInViewport();
  await expect(card).toBeFocused();
});

for (const move of [false, true])
  test(
    move
      ? "mobile Follow respects scrolling while the deity list loads"
      : "mobile Follow keeps the deity source and first option visible as later pages arrive",
    async ({ page }) => {
      test.setTimeout(60_000);
      await page.setViewportSize({ width: 390, height: 844 });
      const panel = page.getByRole("complementary", { name: "Selected graph entry" });
      const release = Promise.withResolvers<void>();
      await page.route("**/api/progression/subject", async (route) => {
        const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
        if (read.kind === "choice_options" && read.offset === 144)
          await release.promise;
        await route.continue();
      });
      await page.goto(
        "/characters/progression?record=classfeatures%3AehL7mnkqxN5wIkgu&view=graph",
      );
      const source = panel.getByRole("button", {
        name: "Show Deity (Champion) in Available through",
      });
      const first = panel.getByRole("link", { name: "Aakriti", exact: true });
      try {
        await panel
          .getByRole("button", { name: "Draw Choose a deity in graph", exact: true })
          .click();
        await panel
          .getByRole("button", { name: "Follow Choose a deity in graph", exact: true })
          .click();
        await expect(source).toBeInViewport();
        await expect(first).toBeInViewport();
        if (move) {
          await first.hover();
          await page.mouse.wheel(0, 880);
          await expect(first).not.toBeInViewport();
        }
      } finally {
        release.resolve();
      }
      await expect(panel.getByRole("link", { name: "Torag", exact: true })).toBeVisible(
        {
          timeout: 25000,
        },
      );
      if (move) {
        await expect(first).not.toBeInViewport();
      } else {
        await expect(source).toBeInViewport();
        await expect(first).toBeInViewport();
      }
    },
  );

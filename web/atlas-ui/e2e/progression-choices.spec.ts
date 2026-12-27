import { expect, test, type Page } from "@playwright/test";
import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
} from "../src/generated/atlas";

const cleric = "feats-srd:smCDaPlpRDA47xjK";
const bard = "feats-srd:dIH771mt4PcVTyAs";
const link = (page: Page, name: string) =>
  page.getByRole("link", { name, exact: true });
const options = (page: Page) =>
  page.getByRole("region", { name: "Options", exact: true });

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
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (request.read.kind !== "choice_options") return route.continue();
    reads.push(request);
    if (reads.length > 1) return route.continue();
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
  await expect(choose.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 476 options",
  );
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

test("Explore preserves a scoped choice, nested prerequisites and its restricted Graph while switching paths", async ({
  page,
}) => {
  await page.goto("/records/" + bard + "?record_view=explore&record_tab=progression");
  await link(page, "Choose a muse").press("Enter");
  const enigma = link(page, "Enigma");
  const row = enigma.locator("xpath=ancestor::li[1]");
  await expect(row).toContainText("Leads to 8 options");
  await expect(link(page, "Open full progression")).toHaveAttribute(
    "href",
    /[?&]choice=.+&scope=.+&view=list/,
  );
  await expect(link(page, "Read Enigma")).toHaveAttribute(
    "href",
    /^\/records\/classfeatures:/,
  );
  const switchPath = page.getByRole("link", {
    name: /^View options through Bard via /,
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
  await page.goBack();
  await expect(switchPath).toBeFocused();
  await expect(row).toContainText("Leads to 8 options");
  await options(page).getByRole("button", { name: "Expand Enigma" }).click();
  await expect(
    row.getByRole("heading", { name: "Required by", level: 4 }),
  ).toBeVisible();
  await expect(
    row.getByRole("link", { name: "Bardic Lore", exact: true }),
  ).toBeVisible();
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
  await expect(link(page, "Open full progression")).toHaveAttribute("href", href!);
  await page.getByText("Graph", { exact: true }).click();
  await expect(link(page, "Open full progression")).toHaveAttribute(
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
  await expect(link(page, "Open full progression")).toHaveAttribute("href", href!);
  await page.goBack();
  await expect(enigma).toBeFocused();
  await expect(
    row.getByRole("link", { name: "Bardic Lore", exact: true }),
  ).toBeVisible();
});

test.describe("narrow touch navigation", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test("a heritage counts the two available feats while keeping the title as the way in", async ({
    page,
  }) => {
    await page.goto(
      "/characters/progression?record=ancestries%3Au1VJEXsVlmh3Fyx0&view=list",
    );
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
      await page.goBack();
      await expect(choice).toBeFocused();
      await page.goBack();
      await expect(member).toBeFocused();
    }
    expect(causes[0]).not.toBe(causes[1]);
  });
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
  await expect(page.getByText(/can also worship voluntarily/)).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(url.replace("view=list", "view=graph"));
  await expect(provider).toHaveAttribute("href", /choice=.+&scope=.+&view=graph/);
  await expect(page.locator(".progression-graph__inspector")).toContainText(
    /can also worship voluntarily/,
  );
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(url);
  await expect(title).toBeVisible();
  await provider.click();
  await expect(
    page.getByText(/Showing choices for .*Worship an individual deity/),
  ).toBeVisible();
  await expect(options(page)).toHaveCount(0);
  const avenger = link(page, "View options through Avenger");
  await avenger.click();
  const count = page
    .getByRole("navigation", { name: "On this page" })
    .getByRole("button", { name: "Options", exact: true });
  await expect(count).toHaveAttribute("aria-description", "419", { timeout: 20_000 });
  await link(page, "View general choice").click();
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
  const root = cards.filter({ hasText: /^Cleric Dedication/ });
  await expect(root).toContainText("Leads to 7 options");
  await expect(root).toHaveAccessibleName("Cleric Dedication, Level 2");
  await expect(root).toHaveAccessibleDescription("Leads to 7 options");
  const decision = panel.getByRole("link", { name: "Choose a deity", exact: true });
  await expect(decision.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 476 options",
  );
  const original = page.url();
  await page
    .getByRole("button", { name: "Draw Choose a deity in graph", exact: true })
    .click();
  await expect(cards.filter({ hasText: "Choose a deity" })).toContainText(
    "Leads to 476 options",
  );
  await expect(cards.filter({ hasText: "Aakriti" })).toHaveCount(0);
  await page
    .getByRole("button", { name: "Follow Choose a deity in graph", exact: true })
    .click();
  await expect(page).toHaveURL(original);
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
  await panel.getByText("Other paths", { exact: true }).click();
  const alternate = panel.getByRole("link", { name: "View options through Avenger" });
  await alternate.press("Enter");
  await expect(page).toHaveURL(/choice=.+&scope=.+&view=graph/);
  await expect(cards.filter({ hasText: "Choose a deity" })).toContainText(
    "Leads to 458 options",
  );
  await expect(
    panel.getByRole("button", { name: "Draw Avenger in graph" }),
  ).toBeVisible();
  await expect(
    panel.getByRole("button", { name: "Draw Cleric Dedication in graph" }),
  ).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(original);
  await expect(cards.filter({ hasText: "Choose a deity" })).toContainText(
    "Leads to 476 options",
  );
  await expect(alternate).toBeFocused();
  await link(page, "Explore from here").click();
  await expect(page).toHaveURL(/choice=.+&scope=.+&view=graph/);
  const route = page.url();
  await panel
    .getByRole("button", { name: "Draw Cleric Dedication in graph", exact: true })
    .click();
  await expect(root).toHaveAccessibleName("Cleric Dedication, Level 2");
  await expect(page.locator("[data-graph-connection]")).toHaveAccessibleName(
    "Cleric Dedication offers Choose a deity",
  );
  await panel
    .getByRole("button", { name: "Follow Cleric Dedication in graph", exact: true })
    .click();
  const header = panel.locator(".progression-graph__identity");
  await expect(header).toContainText("Level 2");
  await expect(header).not.toContainText("Choose only if");
  await page.goBack();
  await expect(panel.locator("h4")).toHaveText("Choose a deity");
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(route.replace("view=graph", "view=list"));
  await expect(
    page.getByText("Current path", { exact: true }).locator("xpath=ancestor::li[1]"),
  ).toContainText("Cleric Dedication");
});

test("the Elf title and its feat-only path have independent destinations", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd:ihN8gkHSdPG9Trte&view=list",
  );
  await expect(link(page, "Elf")).not.toHaveAttribute("href", /scope=/);
  const feats = link(page, "Elf ancestry feats only");
  await expect(feats).toHaveAttribute("href", /scope=/);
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
  await expect(panel).toContainText("Through Adopted Ancestry");
  await expect(panel.getByText(/The GM decides whether/)).toHaveCount(1);
  await expect(panel).toContainText("Ancestry feats");
  await expect(panel).not.toContainText("Heritage choices");
  await link(page, "Explore from here").click();
  await expect(page).toHaveURL(/record=.+&scope=.+&view=graph/);
  await expect(
    page.locator(".progression-graph__card").filter({ hasText: "Elf" }),
  ).toContainText("Leads to 50 options");
  await link(page, "View general progression").click();
  await expect(page).not.toHaveURL(/scope=/);
  await expect(panel).toContainText("Heritage choices");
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
  await expect(link(page, "View options through Avenger")).toHaveCount(0);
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

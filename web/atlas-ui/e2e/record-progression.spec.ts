import {
  graphCamera,
  closeQuick,
  openQuick,
  drawGraph,
  graphCard,
  exploreOpener,
  expectExplore,
  exploreLink,
} from "./progressionGraph";
import {
  catalogOffer,
  catalogOptions,
  openCatalog,
  selectFeatLevel,
  requestFeatLevel,
  holdLevelEdit,
  levelPicker,
} from "./progressionCatalog";
import { expect, test, type Locator, type Page, type Request } from "@playwright/test";
import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
  ProgressionSubjectResponse,
  ProgressionView,
} from "../src/generated/atlas";

// Exact RecordKeys from the managed PF2e source pin.
const FRIGHTENED = "conditionitems:TBSHQspnbcqxsmjL";
const RISKY_SURGERY = "feats-srd:bkZgWFSFV4cAf5Ot";
const SENSE_THE_UNSEEN = "feats-srd:DM9rjXZrmx2MFX7k";
const BATTLE_MEDICINE = "feats-srd:wYerMk6F1RZb0Fwt";
const MEDIC = "feats-srd:MJg24e9fJd7OASvF";
const DOCTORS_VISITATION = "feats-srd:1fBHZpM3Z3MQtzvi";
const COMBAT_GRAB = "feats-srd:dF1HR6TqyMz03o6F";
const WRESTLER = "feats-srd:5npovgLMUlvtot2J";
const WAR_MAGE = "feats-srd:OlGO7dCLaghUXlQb";
const PATHFINDER_AGENT = "feats-srd:QnB5ArlO4wlRXQ2E";
const WERECREATURE = "feats-srd:AfreuohzCrdqJdRt";
const SPEAKERS_DEFENSE = "feats-srd:J7j6sSIdkwMwoZTx";
const BUDDING_SPEAKER = "heritages:1FmcZqnmDm8H0DRB";
const SPEAKER_TRAINING = "feats-srd:gVCP5lZEWviHMGdV";
const AIUVARIN = "heritages:N36ZR4lh9eCazDaN";
const ELVEN_LORE = "feats-srd:zki5qdM5IQcAiscM";
const HARMONIZE = "feats-srd:21YWBdoXGmj60vdI";
const MAESTRO = "classfeatures:YMBsi4bndRAk5CX4";
const FULL_AUTOMATION = "feats-srd:6yJxUx0W2hwHckNi";
const ARMOR_INNOVATION = "classfeatures:fpwtpm8pdwO1I6MO";
const WATERS_OF_CREATION = "feats-srd:KGxGE0yv69ND2hct";
const ARMORED_EXERCISE = "feats-srd:9zfcIXDG2mDpiypp";
const WEAPON_IMPROVISER = "feats-srd:MndcBMz6I7e6SRqx";
const STUDENT_OF_PERFECTION = "feats-srd:eHjqNXgylSuvA887";
const POWERFUL_FIST = "classfeatures:SB8UJ8rZmvbcBweJ";
const MAGUSS_ANALYSIS = "feats-srd:0yPbPVEESwB6Bdfw";
const SPELLSTRIKE = "actionspf2e:QDW9H8XLIjuW2fE4";
const QUICK_VENGEANCE = "feats-srd:VeejX9bGhI9di1eL";
const INTERCEPT_ATTACK = "actionspf2e:vhO1f7oTD2s3Ncg9";
const SHIELD_BLOCK = "feats-srd:jM72TjJ965jocBV8";
const ARCANE_SIGHT = "feats-srd:EIyazsXwM7Zc2XGO";
const DETECT_MAGIC = "spells-srd:gpzpAAAJ1Lza2JVl";
const SHORY_AERIALIST = "feats-srd:plhQDES7yb6xDAXL";
const FLY = "spells-srd:A2JfEKe6BZcTG1S8";
const FIREBALL = "spells-srd:sxQZ6yqTn0czJxVd";
const HALCYON_ADEPT = "feats-srd:LDv6RVuDXJ9nOfhj";
const MAGICAL_KNOWLEDGE = "feats-srd:yOybxBkebeeuHWuy";
const FORGE_BLESSED_SHOT = "feats-srd:9cq4j15EbVyrHKFX";
const TORAG = "deities:sZrdzh0ANQnZGXJb";
const BRIGHT_LION_DEDICATION = "feats-srd:rJ1XxUEACaQA9Lyo";
const CASCADE_BEARERS_FLEXIBILITY = "feats-srd:YOU5eCD5S4cS6Qeu";
const DISPEL_MAGIC = "spells-srd:9HpwDN4MYQJnW0LG";
const INTERWEAVE_DISPEL = "feats-srd:bjNeSAldeTzRcEaQ";
const KIJIMUNA_GNOME = "heritages:8Uw1E3L2Mgo6PxwB";
const KIJIMUNA_WHISTLE = "feats-srd:Bekco7lCUkqyLi6S";
const DEPENDENT_FEATS_LINK = "Dependent feats";

function dependentPage(body: ProgressionRequest, recordKey: string, offset: number) {
  return (
    body.record_key === recordKey &&
    body.read.kind === "required_by" &&
    body.read.offset === offset
  );
}

async function expectReadCompleted(request: Request) {
  const response = await request.response();
  if (!response) throw new Error(`Missing response for ${request.url()}`);
  expect(response.ok()).toBe(true);
  await response.finished();
}

function recordHref(key: string) {
  return new RegExp(key.replace(":", "(?::|%3A)"));
}

async function openProgressionFor(page: Page, record: Locator, touch = false) {
  const read = record
    .locator("xpath=ancestor::div[@class='record-progression__name'][1]")
    .getByRole("link", { name: /^Read / });
  await (touch ? read.tap() : read.click());
  const destination = page.getByRole("dialog").getByRole("link", {
    name: "Open progression",
    exact: true,
  });
  await (touch ? destination.tap() : destination.click());
}

function useTopDown(page: Page) {
  return page.addInitScript(() => {
    localStorage.setItem("atlas.progression.graphOrientation", "top-down");
  });
}

function graphEntry(page: Page) {
  return page.getByRole("complementary", { name: "Selected graph entry" });
}

async function openPickerSection(panel: Locator, name: string) {
  const section = panel.getByRole("region", { name, exact: true });
  await expect(section).toBeVisible();
  const trigger = section.locator(
    ":scope > .progression-graph__scope .progression-graph__quick-section[aria-expanded=false]",
  );
  if (await trigger.count()) await trigger.press("Enter");
  return section;
}

// Interweave Dispel requires an existing repertoire spell and also grants a
// way to cast it. These tests follow only the prerequisite direction.
async function interweavePrerequisite(panel: Locator) {
  const dependents = await openPickerSection(panel, "Required by");
  return dependents
    .locator(".progression-graph__next")
    .filter({ hasText: "Interweave Dispel" });
}

async function drawInterweavePrerequisite(page: Page) {
  const picker = await openQuick(page);
  const route = await interweavePrerequisite(picker);
  await expect(route).toContainText("Dispel Magic in your spell repertoire");
  await route.click();
  await expect(route).toHaveCount(0);
  if (await picker.isVisible()) await closeQuick(picker);
}

async function showGraphRoute(
  page: Page,
  name: string,
  {
    section,
    input = "keyboard",
  }: { section?: string; input?: "keyboard" | "touch" | "mouse" } = {},
) {
  const [title, detail] = name.split(" · ");
  const panel = await openQuick(page);
  await panel.getByRole("textbox").fill(title);
  const scope = section
    ? panel.getByRole("region", { name: section, exact: true })
    : panel;
  const rows = scope
    .locator(".progression-graph__next")
    .filter({ has: page.getByText(title, { exact: true }) });
  const row = detail ? rows.filter({ hasText: detail }) : rows;
  if (input === "touch") await row.tap();
  else if (input === "mouse") await row.click();
  else await row.press("Enter");
  await expect(row).toHaveCount(0);
  if (await panel.isVisible()) await closeQuick(panel);
}

async function connections(page: Page, scope = graphEntry(page)) {
  const trigger = scope.getByRole("button", { name: "Inspect connections" });
  const panel = page.getByRole("dialog", { name: "Connections", exact: true });
  if (!(await panel.isVisible())) await trigger.click();
  await expect(panel).toBeVisible();
  return panel;
}

async function followGraphRoute(scope: Locator, name: string) {
  await (
    await connections(scope.page(), scope)
  )
    .getByRole("button", { name: "Follow " + name + " in graph", exact: true })
    .press("Enter");
}

async function inspectGraphRoute(page: Page, name: string) {
  await (
    await connections(page)
  )
    .getByRole("button", { name: "Details for " + name, exact: true })
    .press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details).toBeVisible();
  return details;
}

function graphConnection(scope: Page | Locator, name: RegExp) {
  return scope
    .getByRole("list", { name: "Graph connections" })
    .getByRole("button", { name });
}

function drawingFits(canvas: Locator) {
  return canvas.evaluate((viewport) => {
    const bounds = viewport.getBoundingClientRect();
    const drawing = viewport
      .querySelector(".x6-graph-svg-viewport")!
      .getBoundingClientRect();
    return (
      drawing.left >= bounds.left &&
      drawing.right <= bounds.right &&
      drawing.top >= bounds.top &&
      drawing.bottom <= bounds.bottom
    );
  });
}

async function routesThroughCards(canvas: Locator) {
  return canvas.evaluate((root) => {
    const cards = [
      ...root.querySelectorAll<SVGForeignObjectElement>(".x6-node foreignObject"),
    ].map((card) => ({
      id: card.closest(".x6-node")!.getAttribute("data-cell-id"),
      bounds: card.getBoundingClientRect(),
    }));
    const strokes = root.querySelectorAll<SVGPathElement>(
      ".x6-edge path[stroke-width='1.5']",
    );
    if (!cards.length || !strokes.length)
      throw new Error("Expected graph cards and painted connectors");
    return [...strokes].flatMap((stroke) => {
      const { source, target } = stroke.dataset;
      if (!source || !target) throw new Error("Missing painted connector endpoints");
      const transform = stroke.getScreenCTM()!;
      const length = stroke.getTotalLength();
      if (!length) throw new Error("Empty painted connector");
      const crossed = new Set<string | null>();
      for (let distance = 0; distance < length; distance += 1) {
        const { x, y } = stroke.getPointAtLength(distance).matrixTransform(transform);
        for (const { id, bounds } of cards) {
          if (
            id !== source &&
            id !== target &&
            x > bounds.left + 0.4 &&
            x < bounds.right - 0.4 &&
            y > bounds.top + 0.4 &&
            y < bounds.bottom - 0.4
          )
            crossed.add(id);
        }
      }
      return [...crossed].map((card) => ({ source, target, card }));
    });
  });
}

test("draws two Combat Grab offers and selects the Wrestler route on a phone", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 320, height: 550 },
    hasTouch: true,
    isMobile: true,
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    const read = page.waitForResponse((response) => {
      if (!response.url().endsWith("/api/records/progression")) return false;
      const request: ProgressionRequest = response.request().postDataJSON();
      return (
        request.record_key === COMBAT_GRAB &&
        request.read.kind === "graph" &&
        request.read.direction === "incoming" &&
        request.read.scope !== "records"
      );
    });
    await page.goto(
      `/records/${COMBAT_GRAB}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const { result }: ProgressionView = await (await read).json();
    if (result.kind !== "graph")
      throw new Error("Expected incoming progression paths.");
    const wrestler = result.page.decisions?.choices?.find(
      ({ step }) => step?.provider === WRESTLER,
    );
    const offering = wrestler?.step?.member_routes?.[0];
    expect(offering).toMatchObject({
      route_level: { kind: "offered", level: 4 },
      mechanism: { kind: "archetype_feat" },
      printed_level: 2,
      evidence: expect.arrayContaining([
        expect.objectContaining({
          kind: "archetype_listing",
          navigation: expect.objectContaining({ field: "/text/content" }),
          location: expect.objectContaining({ field: "/text/content" }),
        }),
      ]),
    });
    await showGraphRoute(page, "Fighter class feats · Offers at level 2", {
      input: "touch",
    });
    await expect(
      graphConnection(page, /^Fighter class feats offers at level 2/),
    ).toBeVisible();
    await showGraphRoute(page, "Wrestler archetype feats", { input: "touch" });
    await expect(
      graphConnection(page, /Wrestler archetype feats offers at level 4/),
    ).toBeVisible();
    await page.getByRole("button", { name: "Open fullscreen graph" }).tap();
    const dialog = page.getByRole("dialog", { name: "Progression graph" });
    await expect(dialog.getByRole("group", { name: "Connection legend" })).toHaveText(
      "Offer",
    );
    await dialog.getByRole("button", { name: "Fit View" }).tap();
    const source = await dialog
      .locator("[data-graph-node]")
      .filter({ hasText: "Wrestler archetype feats" })
      .getAttribute("data-graph-node");
    const path = dialog.locator(
      `.x6-edge path[data-source='${source}'][stroke-width='1.5']`,
    );
    const { x, y } = await path.evaluate((element) => {
      const svg = element as SVGPathElement;
      const point = svg.getPointAtLength(svg.getTotalLength() / 2);
      const screen = point.matrixTransform(svg.getScreenCTM()!);
      return { x: screen.x, y: screen.y };
    });
    await page.touchscreen.tap(x, y);
    await expect(path).toHaveClass(/progression-graph__selected-connector/);
    const details = dialog.getByRole("complementary", {
      name: "Selected graph connection",
    });
    await expect(details.getByRole("heading")).toHaveAccessibleName(
      /Wrestler archetype feats offers at level 4/,
    );
    await expect(details.getByText("Printed level 2", { exact: true })).toBeVisible();
    const rule = details.getByRole("link", { name: "Read rule" });
    await rule.tap();
    const reader = page.getByRole("dialog").filter({
      has: page.getByRole("button", { name: "Close reference preview" }),
    });
    const offerRule = reader.getByText(/Additional Feats: 4th Combat Grab/);
    await expect(offerRule).toBeInViewport({ ratio: 0.9 });
    await expect(offerRule.getByRole("link", { name: "Combat Grab" })).toBeInViewport({
      ratio: 1,
    });
  } finally {
    await context.close();
  }
});

test("keeps stacked choices directly accessible with one add button and shared connections without the inspector", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    "/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4&view=graph",
  );
  await drawGraph(page, "Class feat · Level 2", "Fighter");
  const options = await openQuick(page, "Class feat · Level 2");
  await options
    .getByRole("button", { name: "Add 14 for Offers · Level 2", exact: true })
    .click();
  const stack = page.getByRole("group", { name: "Level 2 choices", exact: true });
  await expect(stack.locator("[data-graph-node]")).toHaveCount(14);
  await closeQuick(options);
  const member = graphCard(page, "Dueling Parry");
  await member.press("Enter");
  await expect(
    graphEntry(page).getByRole("heading", { name: "Dueling Parry" }),
  ).toBeVisible();
  const add = page.getByRole("button", {
    name: "Add connections for Dueling Parry",
    exact: true,
  });
  await expect(add).toHaveCount(1);
  await expect(
    stack.getByRole("button", { name: "Add connections for Dueling Parry" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Hide inspector" }).click();
  const line = page
    .locator("[data-graph-connection]")
    .filter({ hasText: "Level 2 choices" });
  await line.press("Enter");
  const dialog = page.getByRole("dialog", { name: /Connections from Class feat/ });
  await expect(
    dialog.getByRole("button", { name: "Details for Dueling Parry" }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(line).toBeFocused();
  await expect(member).toHaveAttribute("aria-pressed", "true");
  await expect(add).toHaveCount(1);
  await add.press("Enter");
  await closeQuick(
    page.getByRole("dialog", { name: "Add connections for Dueling Parry" }),
  );
  await expect(add).toBeFocused();
});

test("distinguishes all connection treatments present in the War Mage graph", async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: "dark", reducedMotion: "reduce" });
  await page.goto(
    `/records/${WAR_MAGE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const legend = page.getByRole("group", { name: "Connection legend" });
  await expect(legend.getByText("Required dedication", { exact: true })).toBeVisible();
  await expect(legend.getByText("Grant", { exact: true })).toHaveCount(0);
  await expect(legend.getByText("Offer", { exact: true })).toHaveCount(0);
  const entry = page.getByRole("complementary", { name: "Selected graph entry" });
  await showGraphRoute(page, "Arcana of Iron", { section: "Required by" });
  await showGraphRoute(page, "Mage's Field Dressing", { section: "Required by" });
  await showGraphRoute(page, "Additional Lore", {
    section: "Granted by the dedication",
  });

  await showGraphRoute(page, "War Mage archetype feats");
  await followGraphRoute(entry, "War Mage archetype feats");
  await expect(
    page.getByRole("dialog", { name: "Connections", exact: true }),
  ).toBeHidden();
  await expect(graphCard(page, "War Mage archetype feats")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await showGraphRoute(page, "Shield Spell Reinforcement", { section: "Offers" });

  const strokes = new Set<string | null>();
  const canvas = page.locator(".progression-graph__viewport");
  for (const label of ["Prerequisite", "Offer", "Grant", "Required dedication"]) {
    const item = legend.getByText(label, { exact: true });
    await expect(item).toBeVisible();
    const stroke = await item.locator("line").getAttribute("stroke-dasharray");
    strokes.add(stroke);
    const pattern = stroke
      ? `[stroke-dasharray="${stroke}"]`
      : ":not([stroke-dasharray])";
    await expect(
      canvas.locator(`.x6-edge path[stroke-width='1.5']${pattern}`).first(),
    ).toBeAttached();
  }
  expect(strokes.size).toBe(4);
  await expect(legend.getByText("Multiple types", { exact: true })).toHaveCount(0);
  await expect(legend.getByText("Referenced record", { exact: true })).toHaveCount(0);
  await expect(
    graphConnection(page, /grants at level 2.*Additional Lore/),
  ).toBeVisible();
});

test("shows a qualified reference to a visible required-dedication provider", async ({
  page,
}) => {
  await page.goto(
    "/records/feats-srd:HIu1miRRGvGvHevN?record_view=explore&record_tab=progression&record_progression_view=graph",
  );
  await expect(
    graphConnection(page, /Seneschal requires dedication at level 2/),
  ).toBeVisible();
  const legend = page.getByRole("group", { name: "Connection legend" });
  await expect(legend.getByText("Required dedication", { exact: true })).toBeVisible();
  await expect(legend.getByText("Referenced record", { exact: true })).toBeVisible();
});

test("keeps initial prerequisites visible when incoming access fails", async ({
  page,
}) => {
  let failAccess = true;
  let incomingReads = 0;
  const retryRequested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    // Keep the canvas's initial record read independent of the inspector retry.
    if (
      record_key === DOCTORS_VISITATION &&
      read.kind === "graph" &&
      read.direction === "incoming" &&
      read.scope !== "records"
    ) {
      incomingReads += 1;
      if (failAccess) {
        // A transport abort triggers app-wide reconnection and can retry before the click.
        await route.fulfill({
          status: 400,
          json: { code: "invalid_request", message: "Could not load incoming access." },
        });
        return;
      }
      retryRequested.resolve();
      await release.promise;
    }
    await route.continue();
  });
  await page.goto(
    `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = page.getByRole("complementary", { name: "Selected graph entry" });
  const retry = entry.getByRole("button", { name: "Retry", exact: true });
  const prerequisite = entry
    .locator(".progression-graph__facts")
    .getByText("Medic Dedication", { exact: true });
  await expect(retry).toBeVisible();
  await expect(prerequisite).toBeVisible();
  const provider = graphCard(page, "Medic archetype feats");
  await expect(provider).toHaveCount(0);
  try {
    const readsBeforeRetry = incomingReads;
    failAccess = false;
    await retry.click();
    await retryRequested.promise;
    await expect(prerequisite).toBeVisible();
    await expect(provider).toHaveCount(0);
    release.resolve();
    await expect(retry).toBeHidden();
    await expect(prerequisite).toBeVisible();
    await showGraphRoute(page, "Medic archetype feats");
    await expect(
      graphConnection(
        page,
        /Medic archetype feats offers at level 4.*Doctor.s Visitation/,
      ),
    ).toBeVisible();
    expect(incomingReads).toBe(readsBeforeRetry + 1);
  } finally {
    release.resolve();
  }
});

test("draws an inspected dependent when the access request fails and then retries it", async ({
  page,
}) => {
  let failAccess = true;
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (
      failAccess &&
      record_key === MEDIC &&
      read.kind === "graph" &&
      read.direction === "outgoing"
    ) {
      await route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Could not load offers." },
      });
      return;
    }
    await route.continue();
  });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = page.getByRole("complementary", { name: "Selected graph entry" });
  await showGraphRoute(page, "Doctor's Visitation", { section: "Required by" });
  const retry = entry.getByRole("button", { name: "Retry", exact: true });
  await expect(retry).toBeVisible();
  const dependent = graphCard(page, "Doctor's Visitation");
  await expect(dependent).toBeVisible();
  await expect(dependent).not.toContainText("Medic Dedication");
  failAccess = false;
  await retry.click();
  await expect(retry).toBeHidden();
  await expect(
    (await connections(page)).getByRole("button", {
      name: "Follow Doctor's Visitation in graph",
    }),
  ).toBeVisible();
  await expect(dependent).toBeVisible();
  await expect(entry.getByText("Source details", { exact: true })).toHaveCount(0);
});

test("shows a source-text card's known dependent without empty inspector sections", async ({
  page,
}) => {
  await page.goto(
    "/records/feats-srd:dMzUm4TJ7KeX2DLR?record_view=explore&record_tab=progression&record_progression_view=graph",
  );
  const canvas = page.locator(".progression-graph__viewport");
  const node = canvas.locator('[data-kind="authored_text"]');
  const card = node.getByRole("button", {
    name: "member of the Pure Legion, Source text",
    exact: true,
  });
  await expect(card).toContainText("Source text");
  await expect(node).toHaveCSS("border-style", "solid");
  await card.press("Enter");

  const inspector = graphEntry(page);
  const chooser = await connections(page);
  await expect(
    chooser.getByRole("button", {
      name: "Follow Pure Legion Enforcer Dedication in graph",
    }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(
    inspector.getByRole("region", { name: "Prerequisites", exact: true }),
  ).toHaveCount(0);
  await expect(
    inspector.getByRole("region", { name: "Downstream connections", exact: true }),
  ).toHaveCount(0);
  await graphConnection(
    canvas,
    /member of the Pure Legion.*Pure Legion Enforcer Dedication/i,
  ).press("Enter");
  await expect(
    page.getByRole("complementary", { name: "Selected graph connection" }),
  ).toBeVisible();
});

test("restores an expanded Graph through preview history, a full record and Search", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
  const origin = page.url();
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  await graphCard(page, "Trained in Medicine").press("Enter");
  await drawGraph(page, "Field Medic");
  const inspector = await inspectGraphRoute(page, "Field Medic");
  const edges = canvas.locator(".x6-edge");
  const count = await edges.count();
  expect(count).toBeGreaterThan(0);
  const link = inspector.getByRole("link", { name: "Read Field Medic", exact: true });
  const scroll = inspector.locator(".progression-graph__sections");
  await link.scrollIntoViewIfNeeded();
  const savedScroll = await scroll.evaluate((element) => element.scrollTop);
  await expect(link).toBeInViewport();
  const camera = await graphCamera(canvas);
  const preview = page.getByRole("dialog", { name: "Field Medic", exact: true });

  async function restoredGraph() {
    await expect(page).toHaveURL(origin);
    await expect(
      inspector.getByRole("heading", { name: /Field Medic.*Trained in Medicine/ }),
    ).toBeVisible();
    await expect(edges).toHaveCount(count);
    await expect.poll(() => graphCamera(canvas)).toEqual(camera);
    await expect
      .poll(() => scroll.evaluate((element) => element.scrollTop))
      .toBe(savedScroll);
  }

  await link.press("Enter");
  await expect(preview).toBeVisible();
  await expect(page).toHaveURL(origin);
  await expect(edges).toHaveCount(count);
  await page.goBack();
  await expect(preview).toBeHidden();
  await expect(link).toBeFocused();
  await restoredGraph();
  await page.goForward();
  await expect(preview).toBeVisible();
  await preview.getByRole("link", { name: "Open reference full page" }).press("Enter");
  await expect(page).toHaveURL(/backgrounds:FKHut73XDUGTnKkP/);
  await page.goBack();
  await restoredGraph();
  await expect(preview).toBeHidden();
  await page.goForward();
  await expect(page).toHaveURL(/backgrounds:FKHut73XDUGTnKkP/);
  await page.goBack();
  await restoredGraph();

  await page.getByRole("link", { name: "Search", exact: true }).click();
  await expect(page).toHaveURL(/\/search(?:[?#]|$)/);
  await expect(page.getByRole("combobox", { name: "Search records" })).toBeVisible();
  await page.goBack();
  await restoredGraph();
  await expect(link).toBeFocused();
  await page.goForward();
  await expect(page).toHaveURL(/\/search(?:[?#]|$)/);
  await expect(page.getByRole("combobox", { name: "Search records" })).toBeVisible();
  await page.goBack();
  await restoredGraph();
});

test("keeps separate graph visits to the same record URL independent", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${MEDIC}`);
  const openProgression = () =>
    page.getByRole("button", { name: "Progression", exact: true }).press("Enter");
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const graphToggle = () =>
    explore.getByRole("radio", { name: "Graph", exact: true }).locator("..").click();
  await openProgression();
  await graphToggle();
  const firstVisit = page.url();
  const canvas = explore.locator(".progression-graph__viewport");
  const drawn = canvas.getByRole("button", { name: "Field Medic", exact: true });
  await graphCard(page, "Trained in Medicine").press("Enter");
  await drawGraph(page, "Field Medic");
  await expect(drawn).toBeVisible();

  await page.getByRole("link", { name: "Search", exact: true }).click();
  const search = page.getByRole("combobox", { name: "Search records", exact: true });
  await search.fill("Medic Dedication");
  await search.press("Enter");
  await page.locator(`[data-record-key="${MEDIC}"]`).click();
  await page.getByRole("link", { name: "Open full page", exact: true }).click();
  await expect(
    page.getByRole("region", { name: "Record preview", exact: true }),
  ).toBeHidden();
  await openProgression();
  await expect(page).toHaveURL(firstVisit);
  await graphToggle();
  await expect(
    canvas.getByRole("button", { name: /Medic Dedication/ }).first(),
  ).toBeVisible();
  await expect(drawn).toHaveCount(0);

  for (let step = 0; step < 6; step++) {
    await page.goBack();
    if (page.url() === firstVisit) break;
  }
  await expect(page).toHaveURL(firstVisit);
  await expect(drawn).toBeVisible();
  await expect(
    graphEntry(page).getByRole("heading", { name: "Trained in Medicine", exact: true }),
  ).toBeVisible();
});

test("keeps grant and offer levels distinct from the target's printed level", async ({
  page,
}) => {
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  const back = details.getByRole("button", { name: "Back to graph entry" });
  const view =
    "?record_view=explore&record_tab=progression&record_progression_view=graph";
  await page.goto(`/records/classfeatures:JCqACxgrm5ixX0Jy${view}`);
  await inspectGraphRoute(page, "Champion");
  await expect(details.getByText("Grants at level 11", { exact: true })).toBeVisible();
  await expect(details.getByText("Printed level 3", { exact: true })).toBeVisible();
  await back.press("Enter");

  await page.goto(`/records/feats-srd:ZOr1FUlpJj1q6q3H${view}`);
  const name = "Chelaxian Scion archetype feats";
  await expect(page.getByText("Class Feat 6", { exact: true })).toBeVisible();
  const picker = await openQuick(page);
  const scion = picker.locator(".progression-graph__next").filter({ hasText: name });
  await expect(scion).toHaveCount(1);
  const houses = [
    [4, "Leroung"],
    [8, "Charthagnion"],
  ] as const;
  await scion.click();
  await inspectGraphRoute(page, name);
  for (const [level, house] of houses) {
    const offer = details.getByRole("listitem").filter({
      has: page.getByText(`Offers at level ${level}`, { exact: true }),
    });
    await expect(offer.getByText("Printed level 6", { exact: true })).toBeVisible();
    await expect(offer.getByText(house, { exact: true })).toBeVisible();
  }
  await back.press("Enter");
  await expect(graphCard(page, name)).toBeVisible();
});

test("keeps Champion Resiliency's offer and extra requirement when drawing a single prerequisite", async ({
  page,
}) => {
  const champion = "feats-srd:0YjetnLVIUz9zQt5";
  await page.goto(
    `/records/${champion}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = graphEntry(page);
  const name = "Champion Resiliency";
  const hp = /class granting no more Hit Points per level than 8/i;
  async function checkOffer(peer: string) {
    const details = await inspectGraphRoute(page, peer);
    await expect(details.getByText(/Offers at level 4/i)).toBeVisible();
    await expect(details.getByText(hp)).toBeVisible();
    await expect(
      details.getByRole("link", { name: "Read rule", exact: true }),
    ).toHaveAttribute("href", /journals/);
    await details.getByRole("button", { name: "Back to graph entry" }).press("Enter");
    await expect(
      entry.getByRole("button", { name: "Inspect connections" }),
    ).toBeFocused();
  }
  const pool = "Champion archetype feats";
  // The direct prerequisite and the option's offer are distinct relationships.
  await showGraphRoute(page, name, { section: "Required by" });
  await showGraphRoute(page, pool);
  await followGraphRoute(entry, pool);
  await expect(page.locator(".progression-graph__quick-panel:visible")).toBeVisible();
  await showGraphRoute(page, name);
  await checkOffer(name);
  await followGraphRoute(entry, name);
  await checkOffer(pool);
  const picker = await openQuick(page);
  await picker.locator(".progression-graph__next").filter({ hasText: hp }).click();
  await expect(graphConnection(page, hp)).toBeVisible();
  await closeQuick(picker);
  await checkOffer(pool);
  await graphConnection(page, hp).press("Enter");
  await page.getByRole("button", { name: /Remove connection/ }).click();
  await page.getByRole("button", { name: "Remove 1", exact: true }).click();
  await expect(graphConnection(page, hp)).toHaveCount(0);
  await checkOffer(pool);
});

test("keeps the Medic prerequisite distinct from its archetype offer and journal details", async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: "light", reducedMotion: "reduce" });
  await page.goto(
    `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = graphEntry(page);
  await expect(
    entry
      .locator(".progression-graph__facts")
      .getByText("Medic Dedication", { exact: true }),
  ).toHaveCount(1);
  await showGraphRoute(page, "Medic archetype feats");
  await graphConnection(
    page,
    /Medic Dedication is required by Doctor.s Visitation/,
  ).press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details.getByText("Prerequisite", { exact: true })).toBeVisible();
  await expect(details.getByText("Archetype feat", { exact: true })).toHaveCount(0);
  const connection = page.locator(
    `.x6-edge:has(path[data-source='record:${MEDIC}'][data-target='record:${DOCTORS_VISITATION}'])`,
  );
  await expect(connection).toHaveCount(1);
  const selectedPath = connection.locator("path.progression-graph__selected-connector");
  await expect(selectedPath).toBeAttached();
  expect(await selectedPath.getAttribute("stroke-dasharray")).toBeNull();
  await graphConnection(
    page,
    /Medic archetype feats offers at level 4.*Doctor.s Visitation/,
  ).press("Enter");
  await expect(selectedPath).toHaveCount(0);
  await expect(details.getByText("Offers at level 4", { exact: true })).toBeVisible();
  const source = details.getByRole("link", {
    name: "Read rule",
    exact: true,
  });
  const routeLabel = details.getByText("Archetype feat", { exact: true });
  await expect(source).toBeVisible();
  await expect(routeLabel).toBeVisible();
  const labelBox = (await routeLabel.boundingBox())!;
  const sourceBox = (await source.boundingBox())!;
  expect(sourceBox.y).toBeGreaterThanOrEqual(labelBox.y + labelBox.height);
  await source.press("Enter");
  const reader = page.getByRole("dialog").filter({
    has: page.getByRole("button", { name: "Close reference preview" }),
  });
  await expect(
    reader
      .locator("[data-atlas-source-section]")
      .filter({ hasText: "Doctor's Visitation Feat 4" }),
  ).toBeInViewport({ ratio: 1 });
  await expect(
    reader.getByText(/^Prerequisites Medic Dedication$/).first(),
  ).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Escape");
  await expect(source).toBeFocused();
});

test("shows the two Medic prerequisites without an extra conjunction row", async ({
  page,
}) => {
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const prerequisites = graphEntry(page).locator(".record-reference__prerequisites");
  await expect(prerequisites.getByText("Prerequisites", { exact: true })).toBeVisible();
  await expect(prerequisites.getByRole("listitem")).toHaveCount(2);
  await expect(
    prerequisites.getByText("trained in Medicine", { exact: true }),
  ).toBeVisible();
  await expect(
    prerequisites.getByText("Battle Medicine", { exact: true }),
  ).toBeVisible();
  const battle = graphConnection(
    page,
    /Battle Medicine is required by Medic Dedication/,
  );
  const trained = graphConnection(
    page,
    /Trained in Medicine is required by Battle Medicine/,
  );
  const all = graphConnection(page, /All of is required by Medic Dedication/);
  await expect(battle).toHaveCount(1);
  await expect(trained).toHaveCount(1);
  await expect(all).toHaveCount(0);
  const chooser = await connections(page);
  await chooser
    .getByRole("button", { name: "Draw direct line for Trained in Medicine" })
    .press("Enter");
  await expect(all).toHaveCount(1);
  await expect(trained).toHaveCount(1);
  await chooser
    .getByRole("button", { name: "Remove direct line for Trained in Medicine" })
    .press("Enter");
  await expect(battle).toHaveCount(1);
  await expect(all).toHaveCount(0);
  await followGraphRoute(graphEntry(page), "Battle Medicine");
  const remove = async () => {
    const details = await inspectGraphRoute(page, "Trained in Medicine");
    await details.getByRole("button", { name: /Remove connection/ }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: "Remove", exact: true })
      .click();
    await expect(trained).toHaveCount(0);
  };
  await remove();
  await expect(all).toHaveCount(1);
  await page.getByRole("radio", { name: "List", exact: true }).press("Space");
  await expect(page.locator(".progression-list-reading")).toBeVisible();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  await expect(all).toHaveCount(1);
  await expect(trained).toHaveCount(0);
  await graphCard(page, "Battle Medicine").press("Enter");
  await graphEntry(page)
    .getByRole("button", { name: /Restore Trained in Medicine/ })
    .click();
  await expect(trained).toHaveCount(1);
  await expect(battle).toHaveCount(1);
  await expect(all).toHaveCount(0);
  await remove();
  await drawGraph(page, "Battle Medicine", "Trained in Medicine");
  await expect(trained).toHaveCount(1);
  await expect(all).toHaveCount(0);
  await graphCard(page, "Medic Dedication").press("Enter");
  await expect(
    (await connections(page)).getByRole("button", {
      name: "Draw direct line for Trained in Medicine",
    }),
  ).toBeVisible();
});

test("restores the selected graph entries on Back and Forward after following nodes", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  const entry = graphEntry(page);
  const battle = entry
    .locator(".record-reference__prerequisites")
    .getByText("Battle Medicine", { exact: true });
  const inspectBattle = entry.getByRole("button", { name: "Inspect connections" });
  await expect(inspectBattle).toBeVisible();
  await expect(battle).toBeVisible();
  await battle.click();
  const preview = page.getByRole("dialog", { name: /^Battle Medicine/ });
  await expect(preview).toBeVisible();
  await preview.getByRole("button", { name: "Close reference preview" }).click();
  await expect(preview).toBeHidden();
  const canvas = page.locator(".progression-graph__viewport");
  const edges = canvas.locator(".x6-edge");
  await expect(edges).toHaveCount(2);
  const origin = page.url();
  const originCamera = await graphCamera(canvas);
  await followGraphRoute(entry, "Battle Medicine");
  await expect(
    entry.getByRole("heading", { name: "Battle Medicine", exact: true }),
  ).toBeFocused();
  await expect(
    canvas.getByRole("button", { name: "Battle Medicine", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(edges).toHaveCount(2);
  const battleCamera = await graphCamera(canvas);
  await followGraphRoute(entry, "Trained in Medicine");
  await expect(
    entry.getByRole("heading", { name: "Trained in Medicine", exact: true }),
  ).toBeFocused();
  await expect(edges).toHaveCount(2);
  await expect(page).toHaveURL(origin);
  const rankCamera = await graphCamera(canvas);
  await page.goBack();
  await expect(
    entry.getByRole("heading", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await expect(inspectBattle).toBeFocused();
  await expect.poll(() => graphCamera(canvas)).toEqual(battleCamera);
  await expect(edges).toHaveCount(2);
  await page.goBack();
  await expect(
    entry.getByRole("heading", { name: "Medic Dedication", exact: true }),
  ).toBeVisible();
  await expect(inspectBattle).toBeFocused();
  await expect(edges).toHaveCount(2);
  await expect.poll(() => graphCamera(canvas)).toEqual(originCamera);
  await page.goForward();
  await expect(
    entry.getByRole("heading", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await page.goForward();
  await expect(
    entry.getByRole("heading", { name: "Trained in Medicine", exact: true }),
  ).toBeVisible();
  await expect.poll(() => graphCamera(canvas)).toEqual(rankCamera);
});

test("keeps a fullscreen Follow destination through a record drawer and full page", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 520 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const graph = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const origin = graph.getByRole("button", {
    name: "Inspect connections",
    exact: true,
  });
  await expect(origin).toBeVisible();
  await expect(graph.locator("[data-inspecting]")).toHaveCount(0);
  const modalBody = graph.locator(".ant-modal-body");
  await expect
    .poll(() => modalBody.evaluate((el) => el.scrollHeight - el.clientHeight))
    .toBeGreaterThan(0);
  await origin.evaluate((button) => button.scrollIntoView({ block: "center" }));
  await origin.focus();
  const scroll = () => modalBody.evaluate((element) => element.scrollTop);
  const startingTop = await scroll();
  expect(startingTop).toBeGreaterThan(0);
  await followGraphRoute(graph, "Battle Medicine");
  const heading = graph.getByRole("heading", { name: "Battle Medicine", exact: true });
  await expect(heading).toBeVisible();
  const record = graph.getByRole("link", { name: "Read record", exact: true });
  await record.press("Enter");
  const reader = page.getByRole("dialog", { name: /^Battle Medicine/ });
  await expect(reader).toBeVisible();
  await reader.getByRole("link", { name: "Open reference full page" }).press("Enter");
  await expect(page).toHaveURL(new RegExp(BATTLE_MEDICINE));
  await page.goBack();
  await expect(reader).toBeHidden();
  await expect(record).toBeFocused();
  await page.goBack();
  await expect(origin).toBeFocused();
  await expect.poll(scroll).toBe(startingTop);
  await page.goForward();
  await expect(heading).toBeVisible();
});

test("keeps full prerequisites visible and connection actions steady across inspection", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = graphEntry(page);
  const trigger = entry.getByRole("button", { name: "Inspect connections" });
  await expect(entry.locator(".record-reference__prerequisites li")).toHaveCount(2);
  const position = await trigger.boundingBox();
  expect(position).not.toBeNull();
  const inspect = graphConnection(
    page,
    /Battle Medicine is required by Medic Dedication/,
  );
  await inspect.press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details.getByText("Prerequisites for Medic Dedication")).toBeVisible();
  await expect(details.locator("[aria-current=true]")).toHaveText("Battle Medicine");
  await details.getByRole("button", { name: "Back to graph entry" }).press("Enter");
  await expect(inspect).toBeFocused();
  await expect(entry.locator(".record-reference__prerequisites li")).toHaveCount(2);
  expect(await trigger.boundingBox()).toEqual(position);
  await drawGraph(page, "Dedication feats");
  await expect(graphCard(page, "Dedication feats")).toBeVisible();
  expect(await trigger.boundingBox()).toEqual(position);
});

test("closes an unrelated line without losing the card's reading position", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const canvas = page.locator(".progression-graph__viewport");
  await (
    await connections(page)
  )
    .getByRole("button", { name: "Draw direct line for Trained in Medicine" })
    .click();
  const line = graphConnection(canvas, /All of is required by Medic Dedication/);
  await expect(line).toHaveCount(1);
  await page.keyboard.press("Escape");
  await graphCard(page, "Battle Medicine").press("Enter");
  const entry = graphEntry(page);
  const grants = entry.locator(".record-reference__content").first();
  await expect(grants).toBeVisible();
  await expect(
    entry.getByRole("heading", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await expect(grants).toContainText("You can patch up wounds");
  await page.addStyleTag({
    content: ".progression-graph__sections {max-height: 10rem}",
  });
  const scroller = entry.locator(
    ".progression-graph__entry-layer .progression-graph__sections",
  );
  const offset = await scroller.evaluate((element) => {
    element.scrollTop = 500;
    return element.scrollTop;
  });
  expect(offset).toBeGreaterThan(0);
  const list = await scroller.elementHandle();
  await line.focus();
  const camera = await graphCamera(canvas);
  await page.keyboard.press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
    exact: true,
  });
  await expect(details.getByRole("heading", { level: 4 })).toHaveText(
    /All of.*Medic Dedication/,
  );
  const conditions = details
    .getByRole("heading", { name: "Prerequisites for Medic Dedication" })
    .locator("..");
  await expect(
    conditions.getByText("Trained in Medicine", { exact: true }),
  ).toBeVisible();
  await expect(
    conditions.getByRole("link", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  const entryHeading = entry.getByRole("heading", {
    name: "Battle Medicine",
    exact: true,
  });
  await expect(entryHeading).toBeHidden();
  await expect(grants.locator("xpath=ancestor::*[@data-covered]")).toHaveAttribute(
    "inert",
    "",
  );
  await details
    .getByRole("button", { name: "Back to graph entry", exact: true })
    .press("Enter");
  await expect(line).toBeFocused();
  await expect(entryHeading).toBeVisible();
  await expect(grants).toBeVisible();
  expect(
    await scroller.evaluate((element, original) => element === original, list),
  ).toBe(true);
  expect(await scroller.evaluate((element) => element.scrollTop)).toBe(offset);
  expect(await graphCamera(canvas)).toEqual(camera);
  await list?.dispose();
});

test("restores the exact prerequisite link after reading its full record", async ({
  page,
}) => {
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  await (
    await connections(page)
  )
    .getByRole("button", { name: "Draw direct line for Trained in Medicine" })
    .click();
  const line = graphConnection(page, /All of is required by Medic Dedication/);
  await line.press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  const reference = details.getByRole("link", {
    name: "Battle Medicine",
    exact: true,
  });
  await reference.press("Enter");
  await page
    .getByRole("dialog")
    .getByRole("link", { name: "Open reference full page" })
    .press("Enter");
  await expect(page).toHaveURL(new RegExp(BATTLE_MEDICINE));
  await page.goBack();
  await expect(page).toHaveURL(new RegExp(MEDIC));
  await expect(reference).toBeFocused();
  await reference.press("Escape");
  await expect(details).toBeHidden();
  await expect(line).toBeFocused();
});

test("closing a connection on a narrow screen returns above the inspector after Back", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 720 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  await showGraphRoute(page, "Medic archetype feats");
  const line = graphConnection(
    page,
    /Medic archetype feats offers at level 4.*Doctor.s Visitation/,
  );
  await line.focus();
  const outerScroll = () => page.evaluate(() => document.scrollingElement!.scrollTop);
  const origin = await outerScroll();
  await page.keyboard.press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  const source = details.getByRole("link", {
    name: "Read rule",
    exact: true,
  });
  await expect(source).toBeVisible();
  await expect.poll(outerScroll).toBeGreaterThan(origin);
  await source.press("Enter");
  await page
    .getByRole("dialog")
    .getByRole("link", { name: "Open reference full page" })
    .press("Enter");
  await expect(page).toHaveURL(/journals:/);
  await page.goBack();
  await expect(source).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(details).toBeHidden();
  await expect.poll(outerScroll).toBe(origin);
});

test("Escape dismisses a source, its connection, and then the fullscreen graph", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const fullscreen = page.getByRole("button", { name: "Open fullscreen graph" });
  await fullscreen.press("Enter");
  const graph = page.getByRole("dialog", { name: "Progression graph", exact: true });
  await showGraphRoute(page, "Medic archetype feats");
  const line = graphConnection(
    graph,
    /Medic archetype feats offers at level 4.*Doctor.s Visitation/,
  );
  await line.press("Enter");
  const details = graph.getByRole("complementary", {
    name: "Selected graph connection",
  });
  const source = details.getByRole("link", {
    name: "Read rule",
    exact: true,
  });
  await source.press("Enter");
  const reader = page
    .getByRole("dialog")
    .filter({ has: page.getByRole("button", { name: "Close reference preview" }) });
  await expect(reader).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(reader).toBeHidden();
  await expect(source).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(details).toBeHidden();
  await expect(line).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(graph).toBeHidden();
  await expect(fullscreen).toBeFocused();
});

test("one provider row draws and explains both occurrences at the same level", async ({
  page,
}) => {
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (
      record_key !== COMBAT_GRAB ||
      read.kind !== "graph" ||
      read.direction !== "incoming"
    )
      return route.continue();
    const response = await route.fetch();
    const view: ProgressionView = await response.json();
    if (view.result.kind !== "graph") throw new Error("Expected incoming offers.");
    const routes = view.result.page.decisions?.choices?.find(
      ({ step }) => step?.provider === WRESTLER,
    )?.step?.member_routes;
    if (routes?.length)
      routes.push({
        ...routes[0],
        id: "repeat-offer",
        notes: ["Second offer evidence"],
      });
    await route.fulfill({ response, json: view });
  });
  await page.goto(
    `/records/${COMBAT_GRAB}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const providers = await openQuick(page);
  await expect(providers.locator(".progression-graph__next")).toHaveCount(6);
  await expect(providers).toContainText("Up to level 8");
  await expect(providers).toContainText("Up to level 14");
  await drawGraph(page, "Wrestler archetype feats");
  const next = await openQuick(page);
  await next.getByRole("textbox").clear();
  await expect(next.getByText("1 of 6 on graph")).toBeVisible();
  await page.keyboard.press("Escape");
  const details = await inspectGraphRoute(page, "Wrestler archetype feats");
  await expect(details.getByText("Offers at level 4", { exact: true })).toHaveCount(2);
  await expect(details.getByText("Second offer evidence")).toBeVisible();
});

test("can read a specific offer before drawing it and returns focus to that offer", async ({
  page,
}) => {
  await page.goto(
    `/records/${COMBAT_GRAB}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const opener = page.getByRole("button", { name: "Add connections for Combat Grab" });
  const providers = await openQuick(page);
  const canvas = page.locator(".progression-graph__viewport");
  await expect(canvas.locator(".x6-edge")).toHaveCount(0);
  const offer = providers.getByRole("button", {
    name: "Preview Wrestler archetype feats",
    exact: true,
  });
  const wrestler = providers
    .locator(".progression-graph__next")
    .filter({ hasText: "Wrestler archetype feats" });
  await expect(wrestler).toContainText("Offers at level 4");
  await expect(wrestler).not.toContainText("Printed level");
  await expect(page.locator(".record-reference__header").first()).toContainText(
    "Class Feat 2",
  );
  await offer.press("Enter");
  const details = providers.getByRole("region", {
    name: "Preview Wrestler archetype feats",
  });
  const back = providers.getByRole("button", { name: "Back", exact: true });
  await expect(back).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(
    details.getByRole("link", { name: "Explore from Wrestler archetype feats" }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(back).toBeFocused();
  await expect(details.getByText("Offers at level 4", { exact: true })).toBeVisible();
  await expect(details.getByText("Printed level 2", { exact: true })).toBeVisible();
  await expect(canvas.locator(".x6-edge")).toHaveCount(0);
  const source = details.getByRole("link", { name: "Read rule", exact: true });
  await source.click();
  await expect(providers).toHaveJSProperty("inert", true);
  await expect(page.locator(".record-preview-drawer-root:visible")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(source).toBeFocused();
  await providers.getByRole("button", { name: "Back", exact: true }).press("Enter");
  await expect(offer).toBeFocused();
  await offer.press("Space");
  await page.keyboard.press("Escape");
  await expect(offer).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(opener).toBeFocused();
});

test("keeps a selected Medic prerequisite when its separate pool arrives later", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  const release = Promise.withResolvers<void>();
  const arrived = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (record_key !== MEDIC || read.kind !== "graph" || read.direction !== "outgoing")
      return route.continue();
    await release.promise;
    const response = await route.fetch();
    const view: ProgressionView = await response.json();
    if (
      view.result.kind !== "graph" ||
      !view.result.page.decisions?.choices?.some(({ step }) => step?.provider === MEDIC)
    )
      throw new Error("Expected the Medic archetype pool.");
    await route.fulfill({ response });
    arrived.resolve();
  });

  try {
    await page.goto(
      `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const canvas = page.locator(".progression-graph__viewport");
    const connector = canvas.locator(
      `.x6-edge:has(path[data-source='record:${MEDIC}'][data-target='record:${DOCTORS_VISITATION}'])`,
    );
    const path = connector.locator("path[stroke-width='1.5']");
    await canvas
      .getByRole("button", { name: /^Medic Dedication(?:, Level 2)?$/ })
      .press("Enter");
    const cell = await connector.elementHandle();
    const point = await path.evaluate((element) => {
      const svg = element as SVGPathElement;
      const midpoint = svg.getPointAtLength(svg.getTotalLength() / 2);
      const { x, y } = midpoint.matrixTransform(svg.getScreenCTM()!);
      return { x, y };
    });
    await page.mouse.click(point.x, point.y);
    await expect(path).toHaveClass(/progression-graph__selected-connector/);
    const details = page.getByRole("complementary", {
      name: "Selected graph connection",
    });
    await expect(details.getByText("Prerequisite", { exact: true })).toBeVisible();
    const before = await path.getAttribute("stroke-dasharray");

    release.resolve();
    await arrived.promise;
    await expect(
      details.getByRole("link", { name: "Read rule", exact: true }),
    ).toHaveCount(0);
    await expect(details.getByText("Archetype feat", { exact: true })).toHaveCount(0);
    await expect(details.getByText("Prerequisite", { exact: true })).toBeVisible();
    await expect(path).toHaveClass(/progression-graph__selected-connector/);
    expect(await path.getAttribute("stroke-dasharray")).toBe(before);
    expect(await connector.evaluate((edge, original) => edge === original, cell)).toBe(
      true,
    );
    await cell?.dispose();
    await details.getByRole("button", { name: "Back to graph entry" }).press("Enter");
    await expect(
      (await openQuick(page))
        .locator(".progression-graph__next")
        .filter({ hasText: "Medic archetype feats" }),
    ).toBeVisible();
  } finally {
    release.resolve();
  }
});

test("keeps a late target offer on its pool while a different card is selected", async ({
  page,
}) => {
  const release = Promise.withResolvers<void>();
  const continuation = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (read.kind !== "graph" || read.scope === "records") return route.continue();
    if (record_key === DOCTORS_VISITATION && read.direction === "incoming") {
      const request: ProgressionRequest = route.request().postDataJSON();
      const continuing = (read.offset ?? 0) > 0;
      if (continuing) {
        continuation.resolve();
        await release.promise;
      }
      const response = await route.fetch({
        postData: { ...request, read: { ...read, offset: 0 } },
      });
      const view: ProgressionView = await response.json();
      if (view.result.kind !== "graph") throw new Error("Expected incoming Graph.");
      // Named member receipts belong on the initial page. Hold the
      // continuation open while the prerequisite is selected.
      if (continuing) {
        delete view.result.page.decisions;
        view.result.offset = read.offset;
        return route.fulfill({ response, json: view });
      }
      const listing = view.result.page.decisions?.choices?.find(
        ({ step }) => step?.provider === MEDIC,
      )?.step?.member_routes?.[0];
      if (!listing) throw new Error("Expected the Medic offer.");
      view.result.page.next_offset = 1;
      if (listing.mechanism.kind !== "archetype_feat")
        throw new Error("Expected an archetype listing.");
      listing.route_level = { kind: "offered", level: 6 };
      listing.printed_level = 4;
      return route.fulfill({ response, json: view });
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    await showGraphRoute(page, "Doctor's Visitation", { section: "Required by" });
    const canvas = page.locator(".progression-graph__viewport");
    await canvas
      .getByRole("button", { name: "Battle Medicine", exact: true })
      .press("Enter");
    await expect(
      graphEntry(page).getByRole("heading", { name: "Battle Medicine" }),
    ).toBeVisible();
    const connector = canvas.locator(
      `.x6-edge:has(path[data-source='record:${MEDIC}'][data-target='record:${DOCTORS_VISITATION}']) path[stroke-width='1.5']`,
    );
    const point = await connector.evaluate((element) => {
      const path = element as SVGPathElement;
      const { x, y } = path
        .getPointAtLength(path.getTotalLength() / 2)
        .matrixTransform(path.getScreenCTM()!);
      return { x, y };
    });
    await page.mouse.click(point.x, point.y);
    const details = page.getByRole("complementary", {
      name: "Selected graph connection",
    });
    await expect(details.getByText("Prerequisite", { exact: true })).toBeVisible();
    await continuation.promise;
    await expect(details.getByText("Loading connection details…")).toBeVisible();
    release.resolve();
    await expect(details.getByText("Loading connection details…")).toHaveCount(0);
    await expect(details.getByText("Offers at level 6", { exact: true })).toHaveCount(
      0,
    );
    await expect(connector).toHaveClass(/progression-graph__selected-connector/);
    await details
      .getByRole("button", { name: "Back to graph entry", exact: true })
      .press("Enter");
    await expect(
      graphEntry(page).getByRole("heading", { name: "Battle Medicine" }),
    ).toBeVisible();
    await canvas.getByRole("button", { name: /^Doctor.s Visitation/ }).press("Enter");
    await expect(
      graphEntry(page).getByRole("heading", { name: "Doctor's Visitation" }),
    ).toBeVisible();
    const picker = await openQuick(page, "Doctor's Visitation");
    await picker.getByRole("textbox").fill("Medic archetype feats");
    await picker
      .getByRole("button", { name: "Preview Medic archetype feats" })
      .press("Enter");
    const preview = picker.getByRole("region", {
      name: "Preview Medic archetype feats",
    });
    await expect(preview.getByText("Offers at level 6", { exact: true })).toBeVisible();
    await expect(preview.getByText("Printed level 4", { exact: true })).toBeVisible();
    await expect(
      preview.getByRole("link", { name: "Read rule", exact: true }),
    ).toBeVisible();
  } finally {
    release.resolve();
  }
});

test("keeps focus on a painted prerequisite row while its inspected relationships load", async ({
  page,
}) => {
  const requested = Promise.withResolvers<Request>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (record_key === MEDIC && read.kind === "required_by") {
      requested.resolve(route.request());
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${DOCTORS_VISITATION}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const canvas = page.locator(".progression-graph__viewport");
    await canvas
      .getByRole("button", { name: /^Medic Dedication(?:, Level 2)?$/ })
      .press("Enter");
    const request = await requested.promise;
    await expect(
      graphEntry(page).getByRole("heading", { name: "Medic Dedication" }),
    ).toBeVisible();
    const link = (await connections(page)).getByRole("button", {
      name: "Follow Doctor's Visitation in graph",
      exact: true,
    });
    await link.focus();
    await expect(link).toBeFocused();
    release.resolve();
    await expectReadCompleted(request);
    await expect(graphEntry(page).locator("[data-inspecting]")).toHaveCount(0);
    await expect(link).toBeFocused();
  } finally {
    release.resolve();
  }
});

test("keeps keyboard focus when drawing a referenced spell", async ({ page }) => {
  await page.goto(
    `/records/${INTERWEAVE_DISPEL}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  await page
    .locator(".progression-graph__viewport")
    .getByRole("button", { name: "Dispel Magic in your spell repertoire", exact: true })
    .press("Enter");
  await expect(
    graphEntry(page).getByRole("heading", {
      name: "Dispel Magic in your spell repertoire",
    }),
  ).toBeVisible();
  await showGraphRoute(page, "Dispel Magic");
  await expect(graphCard(page, "Dispel Magic")).toBeVisible();
  await expect(
    page.locator("[data-graph-node]:focus, .progression-graph__quick:focus"),
  ).toBeFocused();
});

test("keeps focus on a referenced record’s Follow button while its details load", async ({
  page,
}) => {
  const release = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<Request>();
  await page.route("**/api/progression/subject", async (route) => {
    const { key, read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (
      read.kind === "overview" &&
      key.includes(DISPEL_MAGIC) &&
      key.includes('"kind":"in_repertoire"')
    ) {
      requested.resolve(route.request());
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${DISPEL_MAGIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const canvas = page.locator(".progression-graph__viewport");
    await drawInterweavePrerequisite(page);
    await canvas
      .getByRole("button", {
        name: "Dispel Magic in your spell repertoire",
        exact: true,
      })
      .press("Enter");
    const references = await connections(page);
    const inspect = references.getByRole("button", {
      name: "Follow Dispel Magic in graph",
      exact: true,
    });
    const request = await requested.promise;
    await inspect.focus();
    await expect(inspect).toBeFocused();
    release.resolve();
    await expectReadCompleted(request);
    await expect(graphEntry(page).locator("[data-inspecting]")).toHaveCount(0);
    await expect(inspect).toBeFocused();
    await inspect.press("Enter");
    await expect(
      graphEntry(page).getByRole("heading", { name: "Dispel Magic", exact: true }),
    ).toBeFocused();
  } finally {
    release.resolve();
  }
});

test("draws the qualified prerequisite beside its spell in the reverse graph", async ({
  page,
}) => {
  await page.goto(
    `/records/${DISPEL_MAGIC}?record_view=explore&record_tab=progression`,
  );
  await page.getByText("Graph", { exact: true }).click();
  await drawInterweavePrerequisite(page);
  const canvas = page.locator(".progression-graph__viewport");
  const qualification = canvas.getByRole("button", {
    name: "Dispel Magic in your spell repertoire",
    exact: true,
  });
  await expect(
    canvas.getByRole("button", { name: "Dispel Magic, Rank 2", exact: true }),
  ).toBeVisible();
  await qualification.press("Enter");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("heading", {
      name: "Dispel Magic in your spell repertoire",
      exact: true,
    }),
  ).toBeVisible();
  const chooser = await connections(page);
  await expect(
    chooser.getByRole("button", { name: "Follow Interweave Dispel in graph" }),
  ).toBeVisible();
  const details = await inspectGraphRoute(page, "Dispel Magic");
  await expect(
    details.getByRole("link", { name: "Read Dispel Magic", exact: true }),
  ).toHaveAttribute("href", recordHref(DISPEL_MAGIC));
});

test("traces one painted connector and preserves the graph view on selection", async ({
  page,
}) => {
  await useTopDown(page);
  await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const paths = canvas.locator(".x6-edge path[stroke-width='1.5']");
  await expect(paths).toHaveCount(2);
  const readConnectors = () =>
    paths.evaluateAll((elements) =>
      elements.map((element) => {
        const path = element as SVGPathElement;
        const edge = path.closest(".x6-edge")!;
        const { x, y } = path
          .getPointAtLength(path.getTotalLength() / 2)
          .matrixTransform(path.getScreenCTM()!);
        return {
          x,
          y,
          id: edge.getAttribute("data-cell-id"),
          target: path.dataset.target,
          path: path.getAttribute("d")!,
        };
      }),
    );
  const start = (await readConnectors()).find(
    ({ target }) => target === `record:${MEDIC}`,
  )!;
  const beforeDrag = await graphCamera(canvas);
  const highlight = canvas.locator(".progression-graph__selected-connector");
  const card = (await canvas
    .getByRole("button", { name: "Medic Dedication, Level 2", exact: true })
    .boundingBox())!;
  await page.mouse.move(card.x + card.width / 2, card.y + card.height / 2);
  await page.mouse.down();
  await page.mouse.move(start.x, start.y, { steps: 5 });
  await page.mouse.up();
  await expect(highlight).toHaveCount(0);

  // Dragging a card pans the drawing. Hit-test its new screen position.
  const camera = await graphCamera(canvas);
  expect(camera).not.toEqual(beforeDrag);
  const connectors = await readConnectors();
  const battleToMedic = connectors.find(({ id }) => id === start.id)!;

  // Select just beside the thin visible stroke.
  const pointer = { x: battleToMedic.x + 3, y: battleToMedic.y };
  await page.mouse.move(pointer.x, pointer.y);
  expect(
    await page.evaluate(({ x, y }) => {
      const target = document.elementFromPoint(x, y);
      return target && getComputedStyle(target).cursor;
    }, pointer),
  ).toBe("pointer");
  await page.mouse.down();
  await page.mouse.move(pointer.x + 2, pointer.y);
  await page.mouse.up();
  await expect(highlight).toHaveAttribute("d", battleToMedic.path);
  expect(await graphCamera(canvas)).toEqual(camera);
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(
    details.getByRole("button", {
      name: "Locate Battle Medicine in graph",
      exact: true,
    }),
  ).toBeVisible();
  await expect(
    details.getByRole("button", {
      name: "Locate Medic Dedication in graph",
      exact: true,
    }),
  ).toBeVisible();
  await expect(canvas.locator("[data-connector-endpoint]")).toHaveCount(2);
  await expect(
    details.getByRole("link", { name: "Read Medic Dedication", exact: true }),
  ).toHaveAttribute("href", recordHref(MEDIC));

  const another = connectors.find(({ id }) => id !== battleToMedic.id)!;
  await page.mouse.click(another.x, another.y);
  await expect(highlight).toHaveCount(1);
  await expect(highlight).toHaveAttribute("d", another.path);
  await expect(
    details.getByRole("link", { name: "Read Battle Medicine", exact: true }),
  ).toHaveAttribute("href", recordHref(BATTLE_MEDICINE));

  // A drag beginning on the selected line pans without clearing the highlight.
  await page.mouse.move(another.x, another.y);
  await page.mouse.down();
  await page.mouse.move(another.x + 30, another.y + 20, { steps: 5 });
  await page.mouse.up();
  expect(await graphCamera(canvas)).not.toEqual(camera);
  await expect(highlight).toHaveCount(1);

  await page.getByRole("button", { name: "Open fullscreen graph" }).click();
  const fullscreen = page.getByRole("dialog", { name: "Progression graph" });
  await expect(
    fullscreen.locator(".progression-graph__selected-connector"),
  ).toHaveAttribute("d", another.path);
  await page.keyboard.press("Escape");
  await expect(highlight).toHaveCount(1);
  const bounds = (await canvas.boundingBox())!;
  await page.mouse.click(bounds.x + 20, bounds.y + 20);
  await expect(highlight).toHaveCount(0);
});

test("selects a short connector next to a card on a phone", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 320, height: 550 },
    hasTouch: true,
    isMobile: true,
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
    await page.getByText("Graph", { exact: true }).tap();
    await page.getByRole("button", { name: "Open fullscreen graph" }).tap();
    const dialog = page.getByRole("dialog", { name: "Progression graph" });
    await dialog.getByRole("button", { name: "Fit View" }).tap();
    const path = dialog.locator(
      `.x6-edge path[data-target='record:${MEDIC}'][stroke-width='1.5']`,
    );
    const { x, y } = await path.evaluate((element) => {
      const svg = element as SVGPathElement;
      const { x, y } = svg
        .getPointAtLength(svg.getTotalLength() / 2)
        .matrixTransform(svg.getScreenCTM()!);
      return { x, y };
    });
    await page.touchscreen.tap(x, y);
    await expect(path).toHaveClass(/progression-graph__selected-connector/);
    await expect(
      dialog.getByRole("complementary", { name: "Selected graph connection" }),
    ).toBeVisible();
  } finally {
    await context.close();
  }
});

test("selects a qualified reference by keyboard and keeps its two drawn endpoints", async ({
  page,
}) => {
  await page.goto(
    `/records/${DISPEL_MAGIC}?record_view=explore&record_tab=progression`,
  );
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  await drawInterweavePrerequisite(page);
  await expect(
    canvas.getByRole("button", {
      name: "Dispel Magic in your spell repertoire",
      exact: true,
    }),
  ).toBeVisible();
  const line = graphConnection(
    canvas,
    /Dispel Magic in your spell repertoire references Dispel Magic/,
  );
  await line.press("Enter");
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details.getByRole("heading")).toBeFocused();
  await expect(
    details.getByRole("button", { name: "Locate Dispel Magic in graph", exact: true }),
  ).toBeVisible();
  const qualified = details.getByRole("button", {
    name: "Locate Dispel Magic in your spell repertoire in graph",
    exact: true,
  });
  await qualified.press("Enter");
  await expect(
    canvas.getByRole("button", {
      name: "Dispel Magic in your spell repertoire",
      exact: true,
    }),
  ).toBeFocused();
  const qualifiedView = await graphCamera(canvas);
  const highlight = canvas.locator(".progression-graph__selected-connector");
  await expect(highlight).toHaveAttribute("stroke-dasharray", /\S/);
  expect(await highlight.getAttribute("marker-end")).toBeNull();
  await details
    .getByRole("button", { name: "Locate Dispel Magic in graph", exact: true })
    .click();
  const spell = canvas.getByRole("button", {
    name: "Dispel Magic, Rank 2",
    exact: true,
  });
  await expect(spell).toBeFocused();
  await expect(spell.locator("..")).toHaveCSS("outline-style", "solid");
  expect(await graphCamera(canvas)).not.toEqual(qualifiedView);
  await expect(highlight).toHaveCount(1);
  const selectedConnectorId = () =>
    highlight.evaluate((path) =>
      path.closest(".x6-edge")?.getAttribute("data-cell-id"),
    );
  const id = await selectedConnectorId();
  expect(id).toMatch(/\S/);
  const zoom = (await graphCamera(canvas)).zoom;
  await page.getByRole("radio", { name: "Top down" }).locator("..").click();
  await expect(canvas).toHaveAttribute("data-orientation", "top-down");
  await expect(details).toBeVisible();
  await expect(canvas.locator("[data-connector-endpoint]")).toHaveCount(2);
  expect(await selectedConnectorId()).toBe(id);
  expect((await graphCamera(canvas)).zoom).toBe(zoom);
  expect(
    await highlight.evaluate((element) => {
      const path = element as SVGPathElement;
      const { x, y } = path
        .getPointAtLength(path.getTotalLength() / 2)
        .matrixTransform(path.getScreenCTM()!);
      const bounds = path
        .closest(".progression-graph__viewport")!
        .getBoundingClientRect();
      return x > bounds.left && x < bounds.right && y > bounds.top && y < bounds.bottom;
    }),
  ).toBe(true);
  await details
    .getByRole("button", { name: "Back to graph entry", exact: true })
    .press("Enter");
  await expect(highlight).toHaveCount(0);
  await expect(line).toBeFocused();
});

test("preserves a connector selected while a downstream branch is loading", async ({
  page,
}) => {
  const pendingPage = Promise.withResolvers<Request>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    const body: ProgressionRequest = route.request().postDataJSON();
    if (dependentPage(body, PATHFINDER_AGENT, 12)) {
      pendingPage.resolve(route.request());
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${PATHFINDER_AGENT}?record_view=explore&record_tab=progression`,
    );
    await page.getByText("Graph", { exact: true }).click();
    const canvas = page.locator(".progression-graph__viewport");
    const original = canvas.locator(".x6-edge path[stroke-width='1.5']");
    await expect(original).toHaveCount(1);
    await openQuick(page);
    const request = await pendingPage.promise;
    const point = await original.evaluate((element) => {
      const path = element as SVGPathElement;
      const { x, y } = path
        .getPointAtLength(path.getTotalLength() / 2)
        .matrixTransform(path.getScreenCTM()!);
      return { x, y, edge: path.closest(".x6-edge")!.getAttribute("data-cell-id")! };
    });
    await page.mouse.click(point.x, point.y);
    const highlight = canvas.locator(".progression-graph__selected-connector");
    await expect(highlight.locator("..")).toHaveAttribute("data-cell-id", point.edge);
    await page
      .getByRole("complementary", { name: "Selected graph connection" })
      .getByRole("button", {
        name: "Locate Pathfinder Agent Dedication in graph",
        exact: true,
      })
      .click();
    const endpointView = await graphCamera(canvas);

    release.resolve();
    await expectReadCompleted(request);
    await expect(
      page.locator(".progression-graph__sections[data-inspecting]"),
    ).toHaveCount(0);
    await expect(original).toHaveCount(1);
    await expect(canvas).not.toHaveAttribute("data-layout-motion", "");
    await expect(highlight.locator("..")).toHaveAttribute("data-cell-id", point.edge);
    expect(await graphCamera(canvas)).toEqual(endpointView);
  } finally {
    release.resolve();
  }
});

for (const order of [
  ["War Mage Dedication", "Medic Dedication"],
  ["Medic Dedication", "War Mage Dedication"],
]) {
  test(`clears painted connectors after Battle Medicine through ${order.join(" then ")}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 960, height: 1000 });
    await page.goto(
      `/records/${BATTLE_MEDICINE}?record_view=explore&record_tab=progression`,
    );
    await page.getByText("Graph", { exact: true }).click();
    const canvas = page.locator(".progression-graph__viewport");
    const routes: Record<string, [string, string]> = {
      "War Mage Dedication": ["Arcana of Iron", "Arcana of Iron, Level 6"],
      "Medic Dedication": ["Resuscitate", "Resuscitate, Level 16"],
    };
    await showGraphRoute(page, "Medic Dedication", { section: "Required by" });
    await showGraphRoute(page, "Mage's Field Dressing", { section: "Required by" });
    await canvas
      .getByRole("button", { name: "Mage's Field Dressing, Level 4", exact: true })
      .press("Enter");
    await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");
    for (const name of order) {
      await canvas
        .getByRole("button", { name: new RegExp(`^${name}(?:, Level \\d+)?$`) })
        .press("Enter");
      await drawGraph(page, routes[name][0], name);
      await expect(
        canvas.getByRole("button", { name: routes[name][1], exact: true }),
      ).toBeVisible();
      await expect(canvas).not.toHaveAttribute("data-layout-motion", "");
      expect(await routesThroughCards(canvas)).toEqual([]);
    }
  });
}

test("inspects all Medicine grants and draws a chosen route without growing the rank card", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const canvas = page.locator(".progression-graph__viewport");
  const trained = canvas.getByRole("button", {
    name: "Trained in Medicine",
    exact: true,
  });
  const edges = canvas.locator(".x6-edge");
  const height = () =>
    trained.locator("..").evaluate((element) => {
      if (!(element instanceof HTMLElement)) throw new Error("Expected a card");
      return element.offsetHeight;
    });
  await expect(trained).toBeInViewport();
  const before = await height();
  const edgeCount = await edges.count();
  await trained.press("Enter");
  const picker = await openQuick(page, "Trained in Medicine");
  const entry = graphEntry(page);
  for (const [name, total] of [
    ["Offered by", 42],
    ["Available through a skill choice", 192],
  ] as const) {
    const section = await openPickerSection(picker, name);
    await expect(
      section.getByRole("button", { name: `Add ${total} for ${name}`, exact: true }),
    ).toBeVisible();
    const folded = section.locator(
      ".progression-graph__subsection [aria-expanded=false]",
    );
    while (await folded.count()) await folded.first().press("Enter");
    const rows = section.locator(".progression-graph__next");
    await expect(rows).toHaveCount(total);
    const ids = await rows.evaluateAll((buttons) =>
      buttons.map((b) => b.getAttribute("data-quick-key")),
    );
    expect(ids.filter((id) => !id?.trim())).toEqual([]);
    expect(new Set(ids).size).toBe(total);
    if (total === 192) await expect(section).toContainText("Natural Skill");
  }
  await expect(edges).toHaveCount(edgeCount);
  expect(await height()).toBe(before);
  const fieldMedic = picker.getByRole("link", {
    name: "Preview Field Medic",
    exact: true,
  });
  await expect(fieldMedic).toHaveAttribute(
    "href",
    recordHref("backgrounds:FKHut73XDUGTnKkP"),
  );
  await fieldMedic.press("Enter");
  const preview = page.getByRole("dialog", { name: "Field Medic", exact: true });
  await expect(preview).toBeVisible();
  await expect(edges).toHaveCount(edgeCount);
  await page.keyboard.press("Escape");
  await expect(preview).toBeHidden();
  await expect(fieldMedic).toBeFocused();
  await page.keyboard.press("Escape");
  await drawGraph(page, "Field Medic");
  await expect(edges).toHaveCount(edgeCount + 1);
  await expect(
    canvas.getByRole("button", { name: "Field Medic", exact: true }),
  ).toHaveCount(1);
  expect(await height()).toBe(before);
  const originCamera = await graphCamera(canvas);
  await followGraphRoute(entry, "Field Medic");
  await expect(
    canvas.getByRole("button", { name: "Field Medic", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    entry.getByRole("heading", { name: "Field Medic", exact: true }),
  ).toBeFocused();
  await expect(edges).toHaveCount(edgeCount + 1);
  await page.goBack();
  await expect(trained).toHaveAttribute("aria-pressed", "true");
  await expect(
    entry.getByRole("button", { name: "Inspect connections" }),
  ).toBeFocused();
  await expect.poll(() => graphCamera(canvas)).toEqual(originCamera);
});

test("keeps the first grant page visible and retries a failed continuation", async ({
  page,
}) => {
  // Five validated decision sources precede the first twelve record sources.
  const firstPageSize = 17;
  let fail = true;
  let continuation: ProgressionSubjectResponse | undefined;
  await page.route("**/api/progression/subject", async (route) => {
    const { key, read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (
      (read.kind !== "overview" &&
        (read.kind !== "connections" || read.direction !== "incoming")) ||
      !key.includes('"minimum":"trained"') ||
      !key.includes('"name":"Medicine"')
    ) {
      return route.continue();
    }
    if (read.kind === "overview") {
      const response = await route.fetch();
      const view: ProgressionSubjectResponse = await response.json();
      if (view.result.kind !== "overview")
        throw new Error("Expected a page of Medicine providers");
      const { links, facts = [] } = view.result.incoming;
      expect(facts).toHaveLength(5);
      // A provider can have multiple grants. Keep all its witnesses together
      // just as the production cursor does when it pages distinct neighbors.
      const keys = links.map((link) => link.neighbor.navigation?.record_key);
      const next = [...new Set(keys)][firstPageSize - facts.length];
      if (!next) throw new Error("Expected another page of Medicine providers");
      const split = keys.indexOf(next);
      continuation = {
        ...view,
        result: {
          kind: "connections",
          direction: "incoming",
          offset: firstPageSize,
          // Preserve the real cursor. Open skill choices can extend past this page.
          page: { ...view.result.incoming, facts: [], links: links.slice(split) },
        },
      };
      return route.fulfill({
        response,
        json: {
          ...view,
          result: {
            ...view.result,
            incoming: {
              ...view.result.incoming,
              links: links.slice(0, split),
              next_offset: firstPageSize,
            },
          },
        },
      });
    }
    if (read.offset !== firstPageSize || !continuation) return route.continue();
    return route.fulfill({
      status: fail ? 400 : 200,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: fail
        ? { code: "invalid_request", message: "Could not load more grant providers." }
        : continuation,
    });
  });
  await page.goto(
    `/records/${MEDIC}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const canvas = page.locator(".progression-graph__viewport");
  const edges = canvas.locator(".x6-edge");
  await expect(edges).toHaveCount(2);
  await canvas
    .getByRole("button", { name: "Trained in Medicine", exact: true })
    .press("Enter");
  const picker = await openQuick(page, "Trained in Medicine");
  const retry = picker.getByRole("button", { name: "Retry Trained in Medicine" });
  await expect(retry).toBeVisible();
  const providers = await openPickerSection(picker, "Offered by");
  const folded = providers.locator(
    ".progression-graph__subsection [aria-expanded=false]",
  );
  while (await folded.count()) await folded.first().press("Enter");
  await expect(providers.locator(".progression-graph__next")).toHaveCount(
    firstPageSize,
  );
  await expect(
    providers.getByRole("button", { name: /Add .* for Offered by/ }),
  ).toHaveCount(0);
  fail = false;
  await retry.press("Enter");
  await expect(retry).toBeHidden();
  await expect(
    providers.getByRole("button", { name: "Add 42 for Offered by" }),
  ).toBeVisible();
  await expect(
    picker.getByRole("button", {
      name: "Add 192 for Available through a skill choice",
    }),
  ).toBeVisible();
  await expect(edges).toHaveCount(2);
});

test("shares a skill-rank card and follows its rank and grant paths", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    "/records/" +
      MEDIC +
      "?record_view=explore&record_tab=progression&record_progression_view=graph",
  );
  const canvas = page.locator(".progression-graph__viewport");
  const trained = canvas.getByRole("button", {
    name: "Trained in Medicine",
    exact: true,
  });
  await expect(trained).toHaveCount(1);
  const trainedDownstream = canvas.getByRole("button", {
    name: "Add connections for Trained in Medicine",
    exact: true,
  });
  await expect(trained).toBeInViewport();
  await expect(trained).toHaveAttribute("aria-pressed", "false");
  await expect(trainedDownstream).toBeVisible();
  await canvas
    .getByRole("button", { name: "Battle Medicine", exact: true })
    .press("Enter");
  const prerequisites = await connections(page);
  await expect(canvas.locator(".x6-edge")).toHaveCount(2);
  await expect(
    prerequisites.getByRole("button", { name: "Follow Trained in Medicine in graph" }),
  ).toBeVisible();
  await expect(trained).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(prerequisites).toBeHidden();
  await trained.press("Enter");
  await expect(trained).toHaveAttribute("aria-pressed", "true");
  await showGraphRoute(page, "Expert in Medicine", { section: "Next rank" });
  const expert = canvas.getByRole("button", {
    name: "Expert in Medicine",
    exact: true,
  });
  await expect(expert).toBeVisible();
  await expert.press("Enter");
  await showGraphRoute(page, "Medic Dedication", { section: "Offered by" });
  await expect(
    graphConnection(canvas, /Medic Dedication grants.*Expert in Medicine/),
  ).toBeVisible();
  await expect(trained).toHaveCount(1);
});

test("reveals Fireball’s new branch at the current zoom", async ({ page }) => {
  await useTopDown(page);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${FIREBALL}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const expand = canvas.getByRole("button", {
    name: "Add connections for Fireball",
  });
  await expect(expand).toBeVisible();
  const before = await graphCamera(canvas);
  await expand.click();
  await page.getByRole("button", { name: "Add 3 for Required by" }).click();
  await expect(
    canvas.getByRole("button", { name: "Smoldering Explosion, Level 8" }),
  ).toBeVisible();
  const after = await graphCamera(canvas);
  expect(after.zoom).toBe(before.zoom);
  await expect(
    canvas.getByRole("button", { name: "Smoldering Explosion, Level 8" }),
  ).toBeInViewport();
  expect(await drawingFits(canvas)).toBe(true);
});

for (const orientation of ["left-to-right", "top-down"] as const) {
  test(`pans a compact phone branch into view and keeps the legend in fullscreen (${orientation})`, async ({
    browser,
    baseURL,
  }) => {
    const context = await browser.newContext({
      baseURL,
      viewport: { width: 390, height: 844 },
      hasTouch: true,
      isMobile: true,
      reducedMotion: "reduce",
    });
    try {
      const page = await context.newPage();
      if (orientation === "top-down") await useTopDown(page);
      await page.goto(
        `/records/${DISPEL_MAGIC}?record_view=explore&record_tab=progression`,
      );
      await page.getByText("Graph", { exact: true }).tap();
      const canvas = page.locator(".progression-graph__viewport");
      const expand = canvas.getByRole("button", {
        name: "Add connections for Dispel Magic",
      });
      await expect(expand).toBeVisible();
      await expect(canvas).toHaveAttribute("data-orientation", orientation);
      {
        const zoomOut = page.getByRole("button", { name: "Zoom Out" });
        // Leave room for the spell card’s forward count. This test covers
        // panning a branch that fits at the user's existing zoom.
        for (let press = 0; press < (orientation === "left-to-right" ? 5 : 2); press++)
          await zoomOut.tap();
      }
      const before = await graphCamera(canvas);
      await expand.tap();
      const picker = page.locator(".progression-graph__quick-panel:visible");
      const route = await interweavePrerequisite(picker);
      await route.tap();
      await expect(
        canvas.getByRole("button", { name: "Interweave Dispel, Level 14" }),
      ).toBeVisible();
      await closeQuick(page.locator(".progression-graph__quick-panel:visible"));
      const after = await graphCamera(canvas);
      expect(after.zoom).toBe(before.zoom);
      const axis = orientation === "left-to-right" ? "x" : "y";
      // A taller pan surface can already fit the branch without a camera move.
      expect(after[axis]).toBeLessThanOrEqual(before[axis]);
      expect(await drawingFits(canvas)).toBe(true);
      const reference = page.getByText("Referenced record", { exact: true });
      await expect(reference).toBeVisible();
      await page.getByRole("button", { name: "Open fullscreen graph" }).tap();
      const dialog = page.getByRole("dialog", {
        name: "Progression graph",
        exact: true,
      });
      const legendItem = dialog.getByText("Referenced record", { exact: true });
      await page.setViewportSize({ width: 390, height: 550 });
      await expect(legendItem).toBeInViewport();
      const legend = (await legendItem.boundingBox())!;
      const drawing = (await dialog
        .locator(".progression-graph__canvas")
        .boundingBox())!;
      expect(legend.y + legend.height).toBeLessThanOrEqual(drawing.y);
      const style = await legendItem.locator("line").getAttribute("stroke-dasharray");
      expect(style).toBeTruthy();
      await expect(
        dialog.locator(`path[stroke-dasharray="${style}"]`).first(),
      ).toBeAttached();
    } finally {
      await context.close();
    }
  });
}

test("scrolls the stacked inspector and drawing together in the reader", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 570 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const canvas = page.locator(".progression-graph__viewport");
  const inspector = graphEntry(page);
  const entries = inspector.locator(
    ".progression-graph__facts .record-reference__content",
  );
  await expect(entries.first()).toBeVisible();
  await expect(inspector.locator("[data-inspecting]")).toHaveCount(0);
  await page.getByRole("button", { name: "Jump to details", exact: true }).click();

  const sections = inspector.locator(".progression-graph__sections");
  const back = inspector.getByRole("button", { name: "Back to graph" });
  await expect(back).toBeInViewport();
  const before = (await canvas.boundingBox())!;
  await entries.first().locator("p").first().hover();
  await page.mouse.wheel(0, 100);
  await expect.poll(async () => (await canvas.boundingBox())!.y).toBeLessThan(before.y);
  expect(await sections.evaluate((el) => el.scrollTop)).toBe(0);
  const last = entries.last().locator("p").last();
  await last.scrollIntoViewIfNeeded();
  await expect(last).toBeInViewport();
  await back.press("Enter");
  await expect(
    page.getByRole("button", { name: "Jump to details", exact: true }),
  ).toBeFocused();
});

for (const { key, label, inspect, draw, focusSection, title } of [
  {
    key: MEDIC,
    label: "Battle Medicine",
    title: "a Follow button for an existing connection",
  },
  {
    key: MEDIC,
    label: "Doctor's Visitation",
    draw: true,
    focusSection: true,
    title: "a drawn phone row when the browser focuses its section",
  },
  {
    key: WERECREATURE,
    label: "Animal Fleetness",
    inspect: "Werecreature Dedication",
    draw: true,
    title: "the drawn phone row when earlier grants arrive",
  },
]) {
  test(`keeps ${title} at the same touch point`, async ({ browser, baseURL }) => {
    const context = await browser.newContext({
      baseURL,
      viewport: focusSection
        ? { width: 360, height: 750 }
        : { width: 320, height: 740 },
      hasTouch: true,
      isMobile: true,
      reducedMotion: "reduce",
    });
    const gate = Promise.withResolvers<void>();
    try {
      const page = await context.newPage();
      await page.route("**/api/records/progression", async (route) => {
        const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
        if (
          record_key === key &&
          read.kind === "graph" &&
          read.direction === "outgoing" &&
          !read.offset
        )
          await gate.promise;
        await route.continue();
      });
      await page.goto(
        `/records/${key}?record_view=explore&record_tab=progression&record_progression_view=graph`,
      );
      const inspector = graphEntry(page);
      await expect(inspector.locator("[data-inspecting]")).toBeVisible();
      if (focusSection)
        await page.addStyleTag({ content: "html {overflow-anchor:none}" });
      if (draw) {
        await openQuick(page, inspect);
        await showGraphRoute(page, label, { input: "touch" });
      }
      await page.getByRole("button", { name: "Jump to details" }).tap();
      await inspector.getByRole("button", { name: "Inspect connections" }).tap();
      const dialog = page.getByRole("dialog", { name: "Connections", exact: true });
      const follow = dialog.getByRole("button", {
        name: `Follow ${label} in graph`,
        exact: true,
      });
      await expect(follow).toBeInViewport();
      if (focusSection) {
        // Simulate a touch browser focusing the scroll container itself.
        await dialog.evaluate((panel) => {
          panel.tabIndex = -1;
          panel.focus({ preventScroll: true });
        });
        await expect(dialog).toBeFocused();
      }
      await follow.tap({ trial: true });
      const point = await follow.evaluate((button) => {
        const { x, y, width, height } = button.getBoundingClientRect();
        return { x: x + width / 2, y: y + height / 2 };
      });
      gate.resolve();
      await expect(inspector.locator("[data-inspecting]")).toHaveCount(0);
      await expect(follow).toBeInViewport();
      expect(
        await follow.evaluate(
          (button, point) =>
            button.contains(document.elementFromPoint(point.x, point.y)),
          point,
        ),
      ).toBe(true);
      await page.touchscreen.tap(point.x, point.y);
      await expect(
        inspector.getByRole("heading", { name: label, exact: true }),
      ).toBeFocused();
    } finally {
      gate.resolve();
      await context.close();
    }
  });
}

test("Back keeps the followed phone row in place when earlier groups arrive during the visit", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 320, height: 844 },
    isMobile: true,
    hasTouch: true,
    reducedMotion: "reduce",
  });
  const gate = Promise.withResolvers<void>();
  try {
    const page = await context.newPage();
    await page.route("**/api/records/progression", async (route) => {
      const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
      if (
        record_key === WERECREATURE &&
        read.kind === "graph" &&
        read.direction === "outgoing"
      ) {
        await gate.promise;
      }
      await route.continue();
    });
    await page.goto(
      `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const inspector = graphEntry(page);
    await showGraphRoute(page, "Animal Fleetness", { input: "touch" });
    const follow = inspector.getByRole("button", { name: "Inspect connections" });
    await page.getByRole("button", { name: "Jump to details" }).tap();
    await expect(follow).toBeInViewport();
    await expect(inspector.locator("[data-inspecting]")).toBeVisible();
    const position = () =>
      follow.evaluate((button) => button.getBoundingClientRect().top);
    await follow.tap();
    const before = await position();
    await page.getByRole("button", { name: "Follow Animal Fleetness in graph" }).tap();
    await expect(
      inspector.getByRole("heading", { name: "Animal Fleetness" }),
    ).toBeFocused();
    gate.resolve();
    await page.goBack();
    await expect(follow).toBeFocused();
    await expect(inspector.locator("[data-inspecting]")).toHaveCount(0);
    await expect
      .poll(async () => Math.abs((await position()) - before))
      .toBeLessThanOrEqual(1);
  } finally {
    gate.resolve();
    await context.close();
  }
});

test("inspects an oversized phone branch and returns to the graph after drawing one route", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 320, height: 844 },
    hasTouch: true,
    isMobile: true,
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    await page.goto(
      `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const canvas = page.locator(".progression-graph__viewport");
    const expand = canvas.getByRole("button", {
      name: "Add connections for Werecreature Dedication",
    });
    await expect(expand).toBeVisible();
    const original = await graphCamera(canvas);
    const selectedEntry = page.getByRole("button", {
      name: "Jump to details",
      exact: true,
    });
    await expand.tap();
    const picker = page.getByRole("dialog", {
      name: "Add connections for Werecreature Dedication",
    });
    await expect(
      picker.getByRole("button", { name: "Add 28 for Required by" }),
    ).toBeVisible();
    expect(await graphCamera(canvas)).toEqual(original);
    const inspector = graphEntry(page);
    await showGraphRoute(page, "Animal Fleetness", {
      section: "Required by",
      input: "touch",
    });
    expect((await graphCamera(canvas)).zoom).toBe(original.zoom);
    await selectedEntry.tap();
    const follow = inspector.getByRole("button", { name: "Inspect connections" });
    await expect(
      inspector.getByRole("heading", { name: "Werecreature Dedication", exact: true }),
    ).toBeInViewport();
    // The delayed case above checks the row position as content changes.
    // With a settled pane the exact page offset should round-trip too.
    await expect(inspector.locator("[data-inspecting]")).toHaveCount(0);
    await follow.scrollIntoViewIfNeeded();
    const outerScroll = () => page.evaluate(() => document.scrollingElement!.scrollTop);
    await follow.tap();
    const followedFrom = await outerScroll();
    await page.getByRole("button", { name: "Follow Animal Fleetness in graph" }).tap();
    await expect(
      inspector.getByRole("heading", { name: "Animal Fleetness" }),
    ).toBeFocused();
    const relatedCamera = await graphCamera(canvas);
    expect(relatedCamera).not.toEqual(original);
    await inspector.getByRole("button", { name: "Back to graph" }).tap();
    await expect(selectedEntry).toBeFocused();
    await expect(selectedEntry).toBeInViewport();
    expect(await graphCamera(canvas)).toEqual(relatedCamera);

    await page.getByRole("button", { name: "Fit View", exact: true }).tap();
    expect((await graphCamera(canvas)).zoom).toBeLessThan(original.zoom);
    expect(await drawingFits(canvas)).toBe(true);
    await page.getByRole("button", { name: "Focus selected", exact: true }).tap();
    expect((await graphCamera(canvas)).zoom).toBe(1);
    const selectedCard = canvas.getByRole("button", {
      name: "Animal Fleetness, Level 4",
    });
    await expect(selectedCard).toHaveAttribute("aria-pressed", "true");
    await expect(selectedCard).toBeInViewport({ ratio: 1 });
    await expect(inspector.locator("[data-inspecting]")).toHaveCount(0);
    const destinationCamera = await graphCamera(canvas);
    const destinationScroll = await outerScroll();
    await page.goBack();
    await expect(follow).toBeFocused();
    await expect.poll(outerScroll).toBe(followedFrom);
    await page.goForward();
    await expect(selectedCard).toHaveAttribute("aria-pressed", "true");
    await expect.poll(outerScroll).toBe(destinationScroll);
    await expect.poll(() => graphCamera(canvas)).toEqual(destinationCamera);
  } finally {
    await context.close();
  }
});

test("switches the expanded graph in place and remembers the choice across records", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${BATTLE_MEDICINE}?record_view=explore&record_tab=progression`,
  );
  await expect(page.getByRole("radio", { name: "List", exact: true })).toBeChecked();
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  await expect(canvas).toHaveAttribute("data-orientation", "left-to-right");
  const layout = page.getByRole("radiogroup", { name: "Graph layout" });
  const leftToRight = layout.getByRole("radio", { name: "Left to right" });
  const topDown = layout.getByRole("radio", { name: "Top down" });
  await expect(leftToRight).toBeChecked();
  const layoutTooltip = page.getByRole("tooltip", { name: "Left to right" });
  await leftToRight.locator("..").hover();
  await expect(layoutTooltip).toBeVisible();
  await page.mouse.move(0, 0);
  await expect(layoutTooltip).toBeHidden();
  const focusSelected = page.getByRole("button", { name: "Focus selected" });
  await focusSelected.hover();
  await expect(page.getByRole("tooltip", { name: "Focus selected" })).toBeVisible();
  await page.mouse.move(0, 0);
  const fullscreen = page.getByRole("button", { name: "Open fullscreen graph" });
  await fullscreen.focus();
  await fullscreen.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await expect(fullscreen).toBeFocused();
  await expect(
    page.getByRole("tooltip", { name: "Open fullscreen graph" }),
  ).toBeVisible();

  await showGraphRoute(page, "Medic Dedication", {
    section: "Required by",
    input: "mouse",
  });
  const medic = canvas.getByRole("button", {
    name: "Medic Dedication, Level 2",
    exact: true,
  });
  await medic.click();
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  const title = inspector.getByRole("heading", { name: "Medic Dedication" });
  await expect(title).toBeVisible();
  const root = canvas.getByRole("button", {
    name: "Battle Medicine, Level 1",
    exact: true,
  });
  expect((await medic.boundingBox())!.x).toBeGreaterThan((await root.boundingBox())!.x);
  const connections = page
    .getByRole("list", { name: "Graph connections" })
    .getByRole("listitem");
  const relations = await connections.allTextContents();
  expect(relations.length).toBeGreaterThan(0);
  await page.getByRole("button", { name: "Focus selected", exact: true }).click();
  await page.getByRole("button", { name: "Zoom In", exact: true }).click();
  const zoom = (await graphCamera(canvas)).zoom;
  const selectedBefore = (await medic.boundingBox())!;
  const surface = await canvas.elementHandle();
  await leftToRight.focus();
  await expect(layoutTooltip).toBeVisible();
  await leftToRight.press("ArrowRight");
  await expect(topDown).toBeChecked();
  await expect(topDown).toBeFocused();
  await expect(canvas).toHaveAttribute("data-orientation", "top-down");
  expect(await canvas.evaluate((node, old) => node === old, surface)).toBe(true);
  await expect(title).toBeVisible();
  await expect(medic).toHaveAttribute("aria-pressed", "true");
  expect((await medic.boundingBox())!.y).toBeGreaterThan((await root.boundingBox())!.y);
  expect((await graphCamera(canvas)).zoom).toBe(zoom);
  const selectedAfter = (await medic.boundingBox())!;
  expect(selectedAfter.x).toBeCloseTo(selectedBefore.x, 0);
  expect(selectedAfter.y).toBeCloseTo(selectedBefore.y, 0);
  expect(await connections.allTextContents()).toEqual(relations);
  expect(await routesThroughCards(canvas)).toEqual([]);

  await page.goto(`/records/${FIREBALL}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  await expect(canvas).toHaveAttribute("data-orientation", "top-down");
  await page.reload();
  await page.getByText("Graph", { exact: true }).click();
  await expect(canvas).toHaveAttribute("data-orientation", "top-down");

  await page.setViewportSize({ width: 320, height: 844 });
  const selectedEntry = page.getByRole("button", {
    name: "Jump to details",
    exact: true,
  });
  await selectedEntry.click();
  await page.getByRole("button", { name: "Back to graph" }).click();
  await expect(selectedEntry).toBeFocused();
  await leftToRight.locator("..").click();
  await expect(canvas).toHaveAttribute("data-orientation", "left-to-right");
});

test("re-lays out the expanded graph in its current orientation", async ({ page }) => {
  await useTopDown(page);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    `/records/${BATTLE_MEDICINE}?record_view=explore&record_tab=progression`,
  );
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const card = (name: string) => canvas.getByRole("button", { name, exact: true });
  await showGraphRoute(page, "Medic Dedication", { section: "Required by" });
  await showGraphRoute(page, "Mage's Field Dressing", { section: "Required by" });
  await showGraphRoute(page, "Godless Healing", { section: "Required by" });
  await showGraphRoute(page, "Paragon Battle Medicine", { section: "Required by" });
  await graphCard(page, "Medic Dedication").press("Enter");
  await expect(
    canvas.getByRole("button", { name: "Add connections for Medic Dedication" }),
  ).toBeVisible();
  await drawGraph(page, "Resuscitate", "Medic Dedication");
  await expect(card("Medic Dedication, Level 2")).toHaveAttribute(
    "aria-pressed",
    "true",
  );

  await showGraphRoute(page, "Treat Condition", { section: "Required by" });
  await showGraphRoute(page, "Doctor's Visitation", { section: "Required by" });
  for (const label of ["Resuscitate", "Treat Condition", "Doctor's Visitation"])
    await expect(graphCard(page, label)).toHaveCount(1);
  const selected = card("Medic Dedication, Level 2");
  await expect(selected).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Focus selected", exact: true }).click();
  await page.getByRole("button", { name: "Zoom In", exact: true }).click();
  const { zoom } = await graphCamera(canvas);
  const before = (await selected.boundingBox())!;
  const selectedId = await selected.getAttribute("data-graph-node");
  const positions = () =>
    canvas.locator(".x6-node").evaluateAll((nodes, anchorId) => {
      const points = nodes.map((node) => {
        const transforms = (node as SVGGraphicsElement).transform.baseVal;
        const matrix = transforms.numberOfItems ? transforms.getItem(0).matrix : null;
        return {
          id: node.getAttribute("data-cell-id"),
          x: matrix?.e ?? 0,
          y: matrix?.f ?? 0,
        };
      });
      const anchor = points.find(({ id }) => id === anchorId)!;
      return Object.fromEntries(
        points.map(({ id, x, y }) => [id, [x - anchor.x, y - anchor.y]]),
      );
    }, selectedId);
  const edges = () =>
    canvas
      .locator(".x6-edge")
      .evaluateAll((paths) =>
        paths.map((path) => path.getAttribute("data-cell-id")).sort(),
      );
  const initial = await positions();
  const initialEdges = await edges();
  expect(initialEdges.length).toBeGreaterThan(0);

  const relayout = page.getByRole("button", { name: "Re-layout", exact: true });
  await relayout.hover();
  await expect(
    page.getByRole("tooltip", { name: "Re-layout", exact: true }),
  ).toBeVisible();
  await page.mouse.move(0, 0);
  await relayout.press("Enter");
  await expect(relayout).toHaveAttribute("aria-disabled", "false");
  expect(Object.keys(await positions()).sort()).toEqual(Object.keys(initial).sort());
  expect(await edges()).toEqual(initialEdges);
  await expect(canvas).toHaveAttribute("data-orientation", "top-down");
  await expect(selected).toHaveAttribute("aria-pressed", "true");
  await expect(relayout).toBeFocused();
  expect((await graphCamera(canvas)).zoom).toBe(zoom);
  const after = (await selected.boundingBox())!;
  expect(after.x).toBeCloseTo(before.x, 0);
  expect(after.y).toBeCloseTo(before.y, 0);
  expect(await routesThroughCards(canvas)).toEqual([]);
});

test("keeps the live camera when an expansion queues during a layout switch", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${FIREBALL}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const expand = canvas.getByRole("button", {
    name: "Add connections for Fireball",
  });
  const selected = canvas.getByRole("button", {
    name: "Fireball, Rank 3",
    exact: true,
  });
  await expect(expand).toBeVisible();
  const originalFrame = await canvas.boundingBox();
  const releaseFonts = await page.evaluateHandle(() => {
    const { promise, resolve } = Promise.withResolvers<void>();
    const fonts = document.fonts;
    Object.defineProperty(fonts, "ready", {
      configurable: true,
      value: promise,
    });
    return () => {
      Reflect.deleteProperty(fonts, "ready");
      resolve();
    };
  });
  try {
    await page
      .getByRole("radiogroup", { name: "Graph layout" })
      .getByRole("radio", { name: "Top down" })
      .locator("..")
      .click();
    await expect(
      page.getByRole("status").filter({ hasText: "Switching layout…" }),
    ).toBeVisible();
    await expect(canvas).toHaveAttribute("data-orientation", "left-to-right");
    expect(await canvas.boundingBox()).toEqual(originalFrame);
    await expand.press("Enter");
    await page.getByRole("button", { name: "Add 3 for Required by" }).click();
    await page.getByRole("button", { name: "Zoom In", exact: true }).click();
    const before = (await selected.boundingBox())!;
    const { zoom } = await graphCamera(canvas);

    await releaseFonts.evaluate((release) => release());
    await expect(canvas).toHaveAttribute("data-orientation", "top-down");
    await expect(
      canvas.getByRole("button", { name: "Smoldering Explosion, Level 8" }),
    ).toBeAttached();
    await expect(expand).toHaveAttribute("aria-expanded", "false");
    expect((await graphCamera(canvas)).zoom).toBe(zoom);
    const after = (await selected.boundingBox())!;
    expect(after.x).toBeCloseTo(before.x, 0);
    expect(after.y).toBeCloseTo(before.y, 0);
  } finally {
    await releaseFonts.evaluate((release) => release());
    await releaseFonts.dispose();
  }
});

test("switches at 320 px in short fullscreen and returns with the same selection and zoom", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 320, height: 550 },
    hasTouch: true,
    isMobile: true,
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    await page.goto(
      `/records/${WERECREATURE}?record_view=explore&record_tab=progression`,
    );
    await page.getByText("Graph", { exact: true }).tap();
    await expect(page.locator(".progression-graph__viewport")).toHaveAttribute(
      "data-orientation",
      "left-to-right",
    );
    const toolbar = page.locator(".progression-graph__toolbar");
    const controls = (await toolbar
      .getByRole("group", { name: "Graph controls" })
      .boundingBox())!;
    const layoutGroup = (await toolbar
      .getByRole("radiogroup", { name: "Graph layout" })
      .boundingBox())!;
    expect(layoutGroup.y).toBeLessThan(controls.y + controls.height);
    expect((await toolbar.boundingBox())!.height).toBeLessThanOrEqual(100);
    const selectedEntry = toolbar.getByRole("button", { name: "Jump to details" });
    await expect(selectedEntry).toHaveText("Jump to details");
    await selectedEntry.tap();
    const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
    await inspector.getByRole("button", { name: "Back to graph" }).tap();
    await expect(selectedEntry).toBeFocused();
    await toolbar.getByRole("radio", { name: "Top down" }).locator("..").tap();
    await expect(page.locator(".progression-graph__viewport")).toHaveAttribute(
      "data-orientation",
      "top-down",
    );
    await toolbar.getByRole("radio", { name: "Left to right" }).locator("..").tap();
    await expect(page.locator(".progression-graph__viewport")).toHaveAttribute(
      "data-orientation",
      "left-to-right",
    );
    await page.getByRole("button", { name: "Open fullscreen graph" }).tap();
    const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
    const fullscreenToolbar = dialog.locator(".progression-graph__toolbar");
    expect((await fullscreenToolbar.boundingBox())!.height).toBeLessThanOrEqual(90);
    const canvas = dialog.locator(".progression-graph__viewport");
    await dialog.getByRole("button", { name: "Focus selected" }).tap();
    await showGraphRoute(page, "Animal Fleetness", {
      section: "Required by",
      input: "touch",
    });
    const zoom = (await graphCamera(canvas)).zoom;
    // SVG zoom can round a fully visible card to 0.9999997 in Chromium.
    const selected = canvas.getByRole("button", {
      name: "Werecreature Dedication, Level 2",
    });
    const layout = dialog.getByRole("radiogroup", { name: "Graph layout" });
    // Return from the scrolled inspector before tapping the toolbar. A single
    // scroll-and-tap can hit the old inspector position on a touch screen.
    await layout.scrollIntoViewIfNeeded();
    await expect(layout).toBeInViewport();
    await layout.getByRole("radio", { name: "Top down" }).locator("..").tap();
    await expect(canvas).toHaveAttribute("data-orientation", "top-down");
    await expect(selected).toBeInViewport({ ratio: 0.999999 });
    expect((await graphCamera(canvas)).zoom).toBe(zoom);
    await layout.getByRole("radio", { name: "Left to right" }).locator("..").tap();
    await expect(canvas).toHaveAttribute("data-orientation", "left-to-right");
    await expect(selected).toBeInViewport({ ratio: 0.999999 });
    await dialog.getByRole("button", { name: "Close" }).tap();
    const inline = page.locator(".progression-graph__viewport");
    await expect(inline).toHaveAttribute("data-orientation", "left-to-right");
    await expect(
      inline.getByRole("button", { name: "Animal Fleetness, Level 4" }),
    ).toBeAttached();
    await expect(
      page
        .getByRole("heading", { name: "Werecreature Dedication", exact: true })
        .last(),
    ).toBeVisible();
    expect((await graphCamera(inline)).zoom).toBe(zoom);
  } finally {
    await context.close();
  }
});

test("keeps fullscreen framing steady when expansion adds a connector style", async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 844 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${FIREBALL}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).click();
  const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const canvas = dialog.locator(".progression-graph__viewport");
  const expand = canvas.getByRole("button", {
    name: "Add connections for Fireball",
  });
  await expect(expand).toBeInViewport({ ratio: 1 });
  const anchor = canvas.getByRole("button", { name: "Fireball, Rank 3", exact: true });
  const undo = dialog.getByRole("button", { name: "Undo graph change" });
  await expect(undo).toBeDisabled();
  const before = (await anchor.boundingBox())!;
  const camera = await graphCamera(canvas);
  await expand.click();
  await page.getByRole("button", { name: "Add 3 for Required by" }).click();
  await expect(
    dialog.getByRole("status").filter({ hasText: "More entries off screen" }),
  ).toBeVisible();
  await expect(undo).toBeEnabled();
  expect(await graphCamera(canvas)).toEqual(camera);
  const after = (await anchor.boundingBox())!;
  expect(after.x).toBeCloseTo(before.x);
  expect(after.y).toBeCloseTo(before.y);
});

test("fits chosen Werecreature routes and zooms from the fitted scale", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    `/records/${WERECREATURE}?record_view=explore&record_tab=progression`,
  );
  await page.getByText("Graph", { exact: true }).click();
  for (const feat of [
    "Animal Fleetness",
    "Feral Senses",
    "Echolocation",
    "Fearful Symmetry",
    "Feeding Frenzy",
    "Plague Rat",
  ]) {
    await showGraphRoute(page, feat, { section: "Required by" });
  }
  await page.getByRole("button", { name: "Fit View", exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const fitted = (await graphCamera(canvas)).zoom;
  expect(fitted).toBeLessThan(1);
  expect(await drawingFits(canvas)).toBe(true);
  await page.getByRole("button", { name: "Zoom In", exact: true }).click();
  expect((await graphCamera(canvas)).zoom).toBeCloseTo(fitted * 1.2, 5);
});

test("retires the graph visit on a late generation mismatch from another card", async ({
  page,
}) => {
  let release!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  let announce!: () => void;
  const requested = new Promise<void>((resolve) => {
    announce = resolve;
  });
  let pending = true;
  let originalGeneration: string | undefined;
  const replacementGeneration = "b".repeat(64);
  let refreshed = false;
  await page.route("**/api/records/detail", async (route) => {
    const { record_key, embedded_path } = route.request().postDataJSON();
    if (!refreshed || record_key !== PATHFINDER_AGENT || embedded_path.length)
      return route.continue();
    const response = await route.fetch();
    await route.fulfill({
      response,
      json: {
        ...(await response.json()),
        artifact_generation: replacementGeneration,
      },
    });
  });
  await page.route(/\/api\/(?:related|progression\/subject)$/, async (route) => {
    const body = route.request().postDataJSON();
    if (body.artifact_generation !== replacementGeneration) return route.continue();
    const response = await route.fetch({
      postData: { ...body, artifact_generation: originalGeneration },
    });
    await route.fulfill({
      response,
      json: { ...(await response.json()), artifact_generation: replacementGeneration },
    });
  });
  await page.route("**/api/records/progression", async (route) => {
    const body: ProgressionRequest = route.request().postDataJSON();
    if (body.artifact_generation === replacementGeneration) {
      const response = await route.fetch({
        postData: { ...body, artifact_generation: originalGeneration },
      });
      await route.fulfill({
        response,
        json: {
          ...(await response.json()),
          artifact_generation: replacementGeneration,
        },
      });
      return;
    }
    if (pending && dependentPage(body, PATHFINDER_AGENT, 12)) {
      pending = false;
      originalGeneration = body.artifact_generation;
      announce();
      await gate;
      await route.fulfill({
        status: 409,
        headers: {
          "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
        },
        json: {
          code: "artifact_generation_changed",
          message: "Reference data changed.",
          details: {
            expected_artifact_generation: originalGeneration,
            actual_artifact_generation: replacementGeneration,
          },
        },
      });
      return;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${PATHFINDER_AGENT}?record_view=explore&record_tab=progression`,
    );
    await page.getByText("Graph", { exact: true }).click();
    const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
    await openQuick(page);
    await requested;
    await page
      .locator("[data-graph-node]")
      .filter({ hasNotText: "Pathfinder Agent Dedication" })
      .first()
      .press("Enter");
    await expect(inspector.locator("h4")).not.toHaveText("Pathfinder Agent Dedication");
    const reload = page.getByRole("button", { name: "Reload record", exact: true });
    release();
    await expect(reload).toBeVisible();
    await expect(page.locator(".progression-graph__viewport")).toHaveCount(0);
    await page.getByRole("button", { name: "Read document", exact: true }).click();
    await page.goBack();
    await expect(reload).toBeVisible();
    refreshed = true;
    await reload.click();
    await expect(reload).toHaveCount(0);
    await expect(page.getByRole("alert")).toContainText(
      "This progression path is no longer available for this record.",
    );
    await expect(page.locator(".progression-graph__viewport")).toHaveCount(0);
    await page
      .getByRole("button", { name: "Start from Pathfinder Agent Dedication" })
      .click();
    const graph = page.getByText("Graph", { exact: true });
    await graph.click();
    await expect(
      page.getByRole("button", {
        name: "Add connections for Pathfinder Agent Dedication",
        exact: true,
      }),
    ).toBeVisible();
  } finally {
    release();
    await page.unrouteAll({ behavior: "wait" });
  }
});

test("keeps the spell repertoire qualifier visible when browsing the spell's dependents", async ({
  page,
}) => {
  await page.goto("/records/" + INTERWEAVE_DISPEL);
  const prerequisite = page
    .locator(".record-reference__prerequisites")
    .getByRole("link", { name: "Dispel Magic", exact: true });
  await expect(prerequisite).toHaveAttribute("href", recordHref(DISPEL_MAGIC));
  await expect(
    page.locator(".record-reference__prerequisites").getByRole("listitem"),
  ).toHaveText("Dispel Magic in your spell repertoire");
  await prerequisite.click();
  const drawer = page.getByRole("dialog", { name: "Dispel Magic", exact: true });
  await expect(drawer).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(prerequisite).toBeFocused();

  await page.goto("/records/" + DISPEL_MAGIC);
  await page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const interweave = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Interweave Dispel", exact: true }),
  });

  await expect(
    interweave.getByRole("link", {
      name: "Dispel Magic in your spell repertoire",
      exact: true,
    }),
  ).toBeVisible();
  await expect(explore.getByText("Matching prerequisite", { exact: true })).toHaveCount(
    0,
  );
});

test("preserves the heritage and innate casting alternatives in both directions", async ({
  page,
}) => {
  await page.goto(
    "/records/" + KIJIMUNA_WHISTLE + "?record_view=explore&record_tab=progression",
  );
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
  const heritage = explore.getByRole("link", {
    name: "Kijimuna Gnome heritage",
    exact: true,
  });
  await expect(heritage).toHaveAttribute("href", recordHref(KIJIMUNA_GNOME));
  await expect(
    explore.getByText(
      "at least one primal innate spell from a gnome heritage or feat",
      {
        exact: true,
      },
    ),
  ).toBeVisible();
  await openProgressionFor(
    page,
    explore.getByRole("link", { name: "Kijimuna Gnome heritage", exact: true }),
  );
  const dependent = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Kijimuna Whistle", exact: true }),
  });
  await expect(
    dependent.getByText("Alternative prerequisite", { exact: true }),
  ).toBeVisible();
});

test("opens exact deity alternatives in the drawer and exposes their reverse branch", async ({
  page,
}) => {
  await page.goto("/records/" + FORGE_BLESSED_SHOT);
  const torag = page.getByRole("link", { name: "Torag", exact: true });
  await expect(torag).toHaveAttribute("href", recordHref(TORAG));
  const origin = page.url();
  await torag.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Torag", exact: true });
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.keyboard.press("Escape");
  await expect(torag).toBeFocused();

  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
  await expect(
    explore.getByRole("link", { name: "Worshipper of Angradd", exact: true }),
  ).toBeVisible();
  await openProgressionFor(
    page,
    explore.getByRole("link", { name: "Worshipper of Torag", exact: true }),
  );
  const dependent = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Forge-Blessed Shot", exact: true }),
  });
  await expect(
    dependent.getByText("Alternative prerequisite", { exact: true }),
  ).toBeVisible();
});

test("shows an exclusion and affiliation without presenting them as record prerequisites", async ({
  page,
}) => {
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  for (const [key, label] of [
    [BRIGHT_LION_DEDICATION, "not a worshipper of Walkena"],
    [CASCADE_BEARERS_FLEXIBILITY, "Cascade Bearers affiliation"],
  ]) {
    await page.goto("/records/" + key + "?record_view=explore&record_tab=progression");
    await expect(explore.getByText(label, { exact: true })).toBeVisible();
    await expect(
      explore.getByRole("link", { name: label, exact: true }),
    ).toHaveAttribute("href", /progression\?requirement=/);
    await expect(
      explore.getByRole("link", { name: "Read " + label, exact: true }),
    ).toHaveCount(0);
  }
});

test("preserves both minimums in the authored Magical Knowledge wording", async ({
  page,
}) => {
  await page.goto("/records/" + MAGICAL_KNOWLEDGE);
  await expect(
    page.getByText(
      "trained in at least one of Arcana, Nature, Occultism, or Religion and expert in at least one other",
      { exact: true },
    ),
  ).toBeVisible();
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  await expect(
    page
      .getByRole("region", { name: "Explore record", exact: true })
      .getByText(
        "Trained in at least one of Arcana, Nature, Occultism, or Religion and expert in at least one other",
        { exact: true },
      ),
  ).toBeVisible();
});

test("keeps the two-skill requirement together on a direct dependent", async ({
  page,
}) => {
  await page.goto("/records/" + HALCYON_ADEPT);
  await expect(
    page.getByText("master in either Arcana or Nature and expert in the other", {
      exact: true,
    }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(
    explore.getByText("Master in either Arcana or Nature and expert in the other", {
      exact: true,
    }),
  ).toBeVisible();
  const sage = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Halcyon Spellcasting Sage", exact: true }),
  });
  await expect(sage.getByText("Also requires", { exact: true })).toBeVisible();
  await expect(sage).toContainText(
    "Legendary in either Arcana or Nature and master in the other",
  );
});

test("keeps Read visible until the progression results and tabs are ready", async ({
  page,
}) => {
  const related = Promise.withResolvers<void>();
  const overview = Promise.withResolvers<void>();
  const relatedStarted = Promise.withResolvers<void>();
  const overviewStarted = Promise.withResolvers<void>();
  let relatedRequests = 0;
  let overviewRequests = 0;
  await page.route("**/api/related", async (route) => {
    relatedRequests++;
    relatedStarted.resolve();
    await related.promise;
    await route.continue();
  });
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (record_key !== FIREBALL || read.kind !== "overview") return route.continue();
    overviewRequests++;
    overviewStarted.resolve();
    await overview.promise;
    await route.continue();
  });
  await page.goto("/records/" + FIREBALL + "?rank=4");
  const link = page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true });
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(link).toHaveAttribute("href", /record_tab=progression/);
  await expect(link).toHaveAttribute("href", /rank=4/);
  await expect(
    page.getByRole("button", { name: "Progression", exact: true }),
  ).toHaveCount(0);
  const origin = page.url();
  const rules = page.getByText(/A roaring blast of fire/);
  const readingPosition = await rules.boundingBox();
  try {
    await link.press("Enter");
    await Promise.all([relatedStarted.promise, overviewStarted.promise]);
    const relatedResponse = page.waitForResponse("**/api/related");
    related.resolve();
    await relatedResponse;
    await expect(
      page.getByRole("status", { name: "Loading progression…" }),
    ).toBeVisible();
    await expect(rules).toBeVisible();
    expect(await rules.boundingBox()).toEqual(readingPosition);
    await expect(link).toBeFocused();
    await expect(explore).toBeHidden();
    await expect(page).toHaveURL(origin);
  } finally {
    related.resolve();
    overview.resolve();
  }
  const progressionTab = explore.getByRole("tab", { name: /\bProgression$/ });
  await expect(progressionTab).toHaveAttribute("aria-selected", "true");
  await expect(progressionTab).toBeFocused();
  await expect(
    explore.getByRole("tab", { name: "References", exact: true }),
  ).toHaveCount(0);
  await expect(
    explore.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
  await expect(link).toHaveCount(0);
  await page.goBack();
  await expect(link).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Spell 4: Change rank", exact: true }),
  ).toBeVisible();
  await link.press("Enter");
  await expect(
    explore.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
  expect(relatedRequests).toBe(1);
  expect(overviewRequests).toBe(1);
});

test("retries progression from Read and still opens with an ordinary Related failure", async ({
  page,
}) => {
  await page.route("**/api/related", (route) =>
    route.fulfill({
      status: 400,
      json: { code: "invalid_request", message: "Could not check references." },
    }),
  );
  await page.route(
    "**/api/records/progression",
    (route) =>
      route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Could not load progression." },
      }),
    { times: 1 },
  );
  await page.goto("/records/" + FIREBALL);
  const origin = page.url();
  await page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true }).click();
  const retry = page.getByRole("button", { name: "Retry", exact: true });
  await expect(retry).toBeVisible();
  await expect(page.getByText(/A roaring blast of fire/)).toBeVisible();
  await expect(page).toHaveURL(origin);
  await retry.click();
  await expect(
    page.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
});

test("requires reload when preparing Progression encounters a changed generation", async ({
  page,
}) => {
  await page.route("**/api/related", (route) =>
    route.fulfill({
      status: 409,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "artifact_generation_changed", message: "Reference data changed." },
    }),
  );
  await page.goto("/records/" + FIREBALL);
  const origin = page.url();
  await page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true }).click();
  await expect(
    page.getByRole("button", { name: "Reload record", exact: true }),
  ).toBeVisible();
  await expect(page.getByText(/A roaring blast of fire/)).toBeVisible();
  await expect(page).toHaveURL(origin);
});

test("abandons the pending shortcut when the displayed spell rank changes", async ({
  page,
}) => {
  const started = Promise.withResolvers<void>();
  const held = Promise.withResolvers<void>();
  await page.route(
    "**/api/related",
    async (route) => {
      started.resolve();
      await held.promise;
      await route.continue();
    },
    { times: 1 },
  );
  await page.goto("/records/" + FIREBALL + "?rank=4");
  const link = page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true });
  try {
    await link.click();
    await started.promise;
    await page
      .getByRole("button", { name: "Spell 4: Change rank", exact: true })
      .click();
    await page.getByRole("menuitem", { name: "Rank 5" }).click();
    await expect(
      page.getByRole("button", { name: "Spell 5: Change rank", exact: true }),
    ).toBeVisible();
    const response = page.waitForResponse("**/api/related");
    held.resolve();
    await response;
  } finally {
    held.resolve();
  }
  await expect(link).toHaveAttribute("href", /rank=5/);
  await expect(
    page.getByRole("region", { name: "Explore record", exact: true }),
  ).toBeHidden();
  await link.click();
  await expect(
    page.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
  await expect(page).toHaveURL(/rank=5/);
});

for (const { key, target, targetRecord, surface } of [
  {
    key: "feats-srd:wteuGNhOXLvBudRQ",
    target: "Bonded Animal",
    targetRecord: "feats-srd:pLjvgeqwHrYdg411",
    surface: "prerequisite",
  },
  {
    key: "classfeatures:OmgtSDV1FubDUqWR",
    target: "Gunslinger",
    targetRecord: "classes:Z9li154CPNmun29Q",
    surface: "class",
  },
]) {
  test(`opening a Read ${surface} drawer retires the pending Progression shortcut`, async ({
    page,
  }) => {
    const started = Promise.withResolvers<void>();
    const held = Promise.withResolvers<void>();
    await page.route(
      "**/api/records/progression",
      async (route) => {
        started.resolve();
        await held.promise;
        await route.continue();
      },
      { times: 1 },
    );
    await page.goto("/records/" + key);
    const origin = page.url();
    const action = page.getByRole("button", { name: "Progression", exact: true });
    const owner =
      surface === "class"
        ? page.getByRole("paragraph").filter({ hasText: /^Class ·/ })
        : page.locator(".record-reference__prerequisites");
    const reference = owner
      .getByRole("link", { name: target, exact: true })
      .and(page.locator(`a[href="/records/${targetRecord}"]`));
    const drawer = page.getByRole("dialog", { name: target, exact: true });
    try {
      const related = page.waitForResponse("**/api/related");
      await action.click();
      await started.promise;
      await reference.click();
      await expect(drawer).toBeVisible();
      const response = page.waitForResponse("**/api/records/progression");
      held.resolve();
      await Promise.all([related, response]);
    } finally {
      held.resolve();
    }
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();
    await expect(page).toHaveURL(origin);
    await expect(reference).toBeFocused();
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    await expect(explore).toBeHidden();
    await action.click();
    await expect(explore.getByRole("tab", { name: /\bProgression$/ })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });
}

test("opens the casting prerequisite in a spell drawer and follows its reverse edge", async ({
  page,
}) => {
  await page.goto("/records/" + ARCANE_SIGHT);
  const read = page
    .locator(".record-reference__prerequisites")
    .getByRole("link", { name: "Detect Magic", exact: true });
  await expect(read).toHaveAttribute("href", recordHref(DETECT_MAGIC));
  const origin = page.url();
  await read.press("Enter");
  const drawer = page.getByRole("dialog", { name: /^Detect Magic\b/ });
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.keyboard.press("Escape");
  await expect(read).toBeFocused();
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(
    explore.getByRole("link", {
      name: "Read Can cast Detect Magic",
      exact: true,
    }),
  ).toHaveAttribute("href", recordHref(DETECT_MAGIC));
  await openProgressionFor(
    page,
    explore.getByRole("link", {
      name: "Can cast Detect Magic",
      exact: true,
    }),
  );
  await expect(
    explore.getByRole("link", { name: "Arcane Sight", exact: true }),
  ).toHaveAttribute("href", recordHref(ARCANE_SIGHT));
  await expect(
    explore.getByRole("button", { name: "Expand Arcane Sight", exact: true }),
  ).toHaveCount(0);
});

test("retains both branches of a feat or casting alternative in reverse", async ({
  page,
}) => {
  await page.goto("/records/" + FLY + "?record_view=explore&record_tab=progression");
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const row = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Shory Aerialist", exact: true }),
  });
  await expect(
    row.getByRole("link", { name: "Shory Aerialist", exact: true }),
  ).toHaveAttribute("href", recordHref(SHORY_AERIALIST));
  await expect(
    row.getByText("Alternative prerequisite", { exact: true }),
  ).toBeVisible();

  await expect(row).toContainText(
    "Garundi, Mauxi, or Tian-Yae ethnicity, and (Shory Aeromancer or Can cast Fly)",
  );
  await expect(
    row.getByRole("link", { name: "Shory Aeromancer", exact: true }),
  ).toBeVisible();
  await expect(
    row.getByRole("link", { name: "Can cast Fly", exact: true }),
  ).toBeVisible();
});

test("opens the reviewed Spellstrike action and explores its dependent feats", async ({
  page,
}) => {
  await page.goto("/records/" + MAGUSS_ANALYSIS);
  const spellstrike = page.getByRole("link", { name: "Spellstrike", exact: true });
  await expect(spellstrike).toHaveAttribute("href", recordHref(SPELLSTRIKE));
  const origin = page.url();
  await spellstrike.press("Enter");
  const drawer = page.getByRole("dialog", { name: /^Spellstrike\b/ });
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(spellstrike).toBeFocused();

  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await openProgressionFor(
    page,
    explore.getByRole("link", { name: "Spellstrike", exact: true }),
  );
  await expect(
    explore.getByRole("heading", { name: "Required by", exact: true }),
  ).toBeVisible();
  await expect(
    explore.getByRole("link", { name: "Magus's Analysis", exact: true }),
  ).toHaveAttribute("href", recordHref(MAGUSS_ANALYSIS));
});

test("shows both Quick Vengeance alternatives through drawers and reverse progression on touch", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 390, height: 740 },
    hasTouch: true,
  });
  try {
    const page = await context.newPage();
    await page.goto("/records/" + QUICK_VENGEANCE);
    await page.getByRole("button", { name: "Progression", exact: true }).tap();
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    await expect(explore.getByText("Any of", { exact: true })).toBeVisible();

    for (const [name, key] of [
      ["Intercept Attack", INTERCEPT_ATTACK],
      ["Shield Block", SHIELD_BLOCK],
    ]) {
      const alternative = explore.getByRole("link", {
        name: "Read " + name,
        exact: true,
      });
      await expect(alternative).toHaveAttribute("href", recordHref(key));
      const origin = page.url();
      await alternative.tap();
      const drawer = page.getByRole("dialog", { name: new RegExp(`^${name}\\b`) });
      await expect(drawer).toBeVisible();
      await expect(page).toHaveURL(origin);
      await drawer.getByRole("button", { name: "Close reference preview" }).tap();
      await expect(drawer).toBeHidden();
      await expect(alternative).toBeFocused();

      await openProgressionFor(
        page,
        explore.getByRole("link", { name, exact: true }),
        true,
      );
      const row = explore.getByRole("listitem").filter({
        has: page.getByRole("link", { name: "Quick Vengeance", exact: true }),
      });
      await expect(
        row.getByText("Alternative prerequisite", { exact: true }),
      ).toBeVisible();
      await page.goBack();
      await expect(alternative).toBeVisible();
    }
  } finally {
    await context.close();
  }
});

test("preserves authored martial proficiency and shows each typed armor alternative", async ({
  page,
}) => {
  await page.goto("/records/" + WEAPON_IMPROVISER);
  await expect(
    page.getByText("trained in all martial weapons", { exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await expect(
    explore.getByText("Trained in all martial weapons", { exact: true }),
  ).toBeVisible();
  await expect(
    explore.getByRole("link", { name: "Trained in all martial weapons", exact: true }),
  ).toHaveAttribute("href", /progression\?requirement=/);
  await expect(
    explore.getByRole("link", { name: "Read Trained in all martial weapons" }),
  ).toHaveCount(0);

  await page.goto("/records/" + ARMORED_EXERCISE);
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
  await expect(explore.getByText(/^Trained in (light|medium|heavy) armor$/)).toHaveText(
    ["Trained in light armor", "Trained in medium armor", "Trained in heavy armor"],
  );
});

test("opens Powerful Fist in the drawer and shows the reverse alternative on touch", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 390, height: 740 },
    hasTouch: true,
  });
  try {
    const page = await context.newPage();
    await page.goto("/records/" + STUDENT_OF_PERFECTION);
    const link = page.getByRole("link", { name: "Powerful Fist", exact: true });
    await expect(link).toHaveAttribute("href", recordHref(POWERFUL_FIST));
    const origin = page.url();
    await link.tap();
    const drawer = page.getByRole("dialog", { name: "Powerful Fist", exact: true });
    await expect(drawer).toBeVisible();
    await expect(page).toHaveURL(origin);
    await drawer.getByRole("button", { name: "Close reference preview" }).tap();
    await expect(drawer).toBeHidden();
    await expect(link).toBeFocused();

    await page.getByRole("button", { name: "Progression", exact: true }).tap();
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
    await expect(
      explore.getByText("Expert in unarmed attacks", { exact: true }),
    ).toBeVisible();
    await expect(
      explore.getByText("member of a House of Perfection", { exact: true }),
    ).toBeVisible();
    await openProgressionFor(
      page,
      explore.getByRole("link", { name: "Powerful Fist", exact: true }),
      true,
    );
    await expect(
      explore.getByRole("heading", { name: "Required by", exact: true }),
    ).toBeVisible();

    const reverse = explore.getByRole("listitem").filter({
      has: page.getByRole("link", {
        name: "Student of Perfection Dedication",
        exact: true,
      }),
    });
    await expect(
      reverse.getByText("Alternative prerequisite", { exact: true }),
    ).toBeVisible();

    await expect(reverse.getByText("Prerequisites", { exact: true })).toBeVisible();
    await expect(reverse).toContainText(
      "Powerful Fist or Expert in unarmed attacks) and member of a House of Perfection",
    );
  } finally {
    await context.close();
  }
});

test("reads a class choice in a drawer and explores its level-ordered dependents", async ({
  page,
}) => {
  await page.goto("/records/" + HARMONIZE);
  const choice = page
    .locator(".record-reference__prerequisites")
    .getByRole("link", { name: "Maestro", exact: true });
  await expect(choice).toHaveAttribute("href", recordHref(MAESTRO));
  await expect(choice.locator("..")).toHaveText("Maestro muse");
  const origin = page.url();
  await choice.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Maestro", exact: true });
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(choice).toBeFocused();

  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const requirements = explore
    .getByRole("heading", { name: "Prerequisites" })
    .locator("..");
  const progressionChoice = requirements.getByRole("link", {
    name: "Maestro muse",
    exact: true,
  });
  await expect(progressionChoice).toHaveAttribute("href", /progression\?requirement=/);
  const embedded = page.url();
  await progressionChoice.click();
  const dependents = explore.getByRole("region", { name: "Required by", exact: true });
  await expect(
    dependents.getByRole("link", { name: "Harmonize", exact: true }),
  ).toBeVisible();
  await expect(page).toHaveURL(embedded);
  await page.goBack();

  await expect(
    requirements.getByRole("link", { name: "Read Maestro", exact: true }),
  ).toHaveAttribute("href", recordHref(MAESTRO));
  await openProgressionFor(page, progressionChoice);
  await expect(
    explore.getByRole("heading", { name: "Required by", exact: true }),
  ).toBeVisible();
  await expect(
    explore.getByRole("link", {
      name: /^(Harmonize|Fortissimo Composition|Eternal Composition)$/,
    }),
  ).toHaveText(["Harmonize", "Fortissimo Composition", "Eternal Composition"]);
});

test("preserves a shared class qualifier and exposes every reverse alternative on touch", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 390, height: 740 },
    hasTouch: true,
  });
  try {
    const page = await context.newPage();
    await page.goto("/records/" + FULL_AUTOMATION);
    const armor = page.getByRole("link", { name: "armor", exact: true });
    await expect(armor).toHaveAttribute("href", recordHref(ARMOR_INNOVATION));
    await expect(
      page.getByRole("link", { name: "construct", exact: true }),
    ).toBeVisible();
    await expect(
      page.getByRole("link", { name: "Weapon Innovation", exact: true }),
    ).toBeVisible();
    const origin = page.url();
    await armor.tap();
    const drawer = page.getByRole("dialog", { name: "Armor Innovation", exact: true });
    await expect(drawer).toBeVisible();
    await expect(page).toHaveURL(origin);
    await drawer.getByRole("button", { name: "Close reference preview" }).tap();
    await expect(drawer).toBeHidden();
    await expect(armor).toBeFocused();

    await page.getByRole("button", { name: "Progression", exact: true }).tap();
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
    const names = ["Armor Innovation", "Construct Innovation", "Weapon Innovation"];
    for (const name of names) {
      await expect(explore.getByRole("link", { name, exact: true })).toBeVisible();
      await openProgressionFor(
        page,
        explore.getByRole("link", { name, exact: true }),
        true,
      );
      const reverse = explore.getByRole("listitem").filter({
        has: page.getByRole("link", { name: "Full Automation", exact: true }),
      });
      await expect(
        reverse.getByText("Alternative prerequisite", { exact: true }),
      ).toBeVisible();
      if (name === "Armor Innovation") {
        await expect(reverse.getByText("Prerequisites", { exact: true })).toBeVisible();
        for (const option of names) {
          await expect(
            reverse.getByRole("link", { name: option, exact: true }),
          ).toBeVisible();
        }
      }
      await page.goBack();
    }
    await page.goto("/records/" + WATERS_OF_CREATION);
    await page.getByRole("button", { name: "Progression", exact: true }).tap();
    await expect(explore.getByText("Any of", { exact: true })).toBeVisible();
    await expect(explore.getByRole("link", { name: /^(Life|Tempest)$/ })).toHaveText([
      "Life",
      "Tempest",
    ]);
  } finally {
    await context.close();
  }
});

test("follows direct dependents and restores the List through a drawer and Graph handoff", async ({
  page,
}) => {
  await page.goto("/records/" + BATTLE_MEDICINE);
  await page.getByRole("button", { name: "Progression", exact: true }).press("Enter");
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const godlessHealing = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Godless Healing", exact: true }),
  });
  await expect(godlessHealing).toContainText("can't have a patron deity");
  const required = explore.getByRole("region", { name: "Required by", exact: true });
  await expect(
    required.getByRole("button", { name: /^(Expand|Collapse) / }),
  ).toHaveCount(0);
  await expect(
    required.getByRole("link", { name: "Mortal Healing", exact: true }),
  ).toHaveCount(0);
  await expect(required.getByText("Trained in Medicine", { exact: true })).toHaveCount(
    0,
  );
  const medic = required.getByRole("link", { name: "Medic Dedication", exact: true });
  await medic.press("Enter");
  const visitation = explore.getByRole("link", {
    name: "Read Doctor's Visitation",
    exact: true,
  });
  await visitation.click();
  const preview = page.getByRole("dialog", { name: "Doctor's Visitation" });
  await expect(preview.getByRole("link", { name: "Open progression" })).toBeVisible();
  await expect(preview.getByRole("link", { name: "View graph" })).toHaveAttribute(
    "href",
    expect.stringContaining("record_progression_view=graph"),
  );
  await page.keyboard.press("Escape");
  await expect(visitation).toBeFocused();
  const treat = required
    .locator(".record-progression__name")
    .getByRole("link", { name: "Treat Condition", exact: true });
  await treat.press("Enter");
  await expect(
    explore
      .getByRole("region", { name: "Prerequisites", exact: true })
      .getByRole("link", { name: "Medic Dedication", exact: true }),
  ).toBeVisible();
  await expect(
    required.getByRole("link", { name: "Preventative Treatment", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(treat).toBeFocused();
  await page.goBack();
  await expect(medic).toBeFocused();

  const origin = page.url();
  const handoff = explore.getByRole("link", {
    name: "Read Medic Dedication",
    exact: true,
  });
  await handoff.press("Enter");
  await page
    .getByRole("dialog", { name: /^Medic Dedication/ })
    .getByRole("link", { name: "View graph" })
    .press("Enter");
  await expect(page).toHaveURL(
    (url) =>
      decodeURIComponent(url.pathname).endsWith(MEDIC) &&
      url.searchParams.get("record_progression_view") === "graph",
  );
  await expect(explore.locator(".progression-graph__viewport")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(origin);
  await expect(handoff).toBeFocused();
  await expect(medic).toBeVisible();
  await expect(godlessHealing).toContainText("can't have a patron deity");

  await page.goForward();
  await expect(explore.locator(".progression-graph__viewport")).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(origin);
  await expect(handoff).toBeFocused();
  await medic.press("Enter");
  await expect(visitation).toBeVisible();
  await page.goBack();
  await expect(medic).toBeFocused();
});

test("shows Medic offers once while keeping prerequisites and their evidence", async ({
  page,
}) => {
  const groups = page.waitForResponse(
    (response) =>
      response.url().endsWith("/api/progression/subject") &&
      response.request().postDataJSON().read.kind === "choice_overview",
  );
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  const explore = page.getByRole("region", { name: "Explore record" });
  const requirements = explore
    .getByRole("heading", { name: "Prerequisites", exact: true })
    .locator("..");
  await expect(
    requirements.getByRole("link", { name: "Read Battle Medicine" }),
  ).toHaveAttribute("href", recordHref(BATTLE_MEDICINE));
  await expect(
    requirements.getByRole("button", { name: "Expand Battle Medicine" }),
  ).toHaveCount(0);
  await expect(
    requirements.getByRole("link", { name: "Read Battle Medicine" }),
  ).toBeVisible();
  await expect(
    requirements.getByText("Trained in Medicine", { exact: true }),
  ).toHaveCount(1);
  await expect(
    requirements.getByRole("link", { name: "Godless Healing", exact: true }),
  ).toHaveCount(0);

  const dependents = explore.getByRole("region", { name: "Required by", exact: true });
  await expect(
    dependents
      .locator(".record-progression__name")
      .getByRole("link", { name: "Treat Condition", exact: true }),
  ).toBeVisible();
  await expect(catalogOffer(page, "Medic archetype feats")).toBeVisible();
  const pool = await openCatalog(page, "Medic archetype feats");
  await expect(
    pool.locator(".record-progression__name [data-progression-subject]"),
  ).toHaveCount(5);
  const { result }: ProgressionSubjectResponse = await (await groups).json();
  if (result.kind !== "choice_overview" || !result.options)
    throw Error("Expected Medic archetype feats.");
  const treatment = result.options.entries.find(
    ({ navigation }) => navigation.record_key === "feats-srd:rfnEcjxIFqwlJwJT",
  );
  expect(treatment?.requirements).toMatchObject({
    kind: "included",
    tree: [
      expect.objectContaining({
        navigation: expect.objectContaining({ record_key: MEDIC }),
        has_prerequisites: true,
      }),
    ],
  });
  expect(treatment?.routes.some((route) => route.provider === MEDIC)).toBe(true);
  const holistic = pool.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Holistic Care", exact: true }),
  });
  await expect(holistic).toContainText(
    "Also requires Trained in Diplomacy and Treat Condition",
  );
  await expect(
    pool
      .locator(".record-progression__name")
      .getByRole("link", { name: "Treat Condition", exact: true }),
  ).toBeVisible();
});

for (const host of ["standalone", "Explore"] as const) {
  test(`a plain phone switch keeps the drawing and Graph control in view in ${host}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 700 });
    await page.goto(
      host === "Explore"
        ? `/records/${MEDIC}?record_view=explore&record_tab=progression`
        : `/characters/progression?record=${encodeURIComponent(MEDIC)}&view=list`,
    );
    await expect(
      page.getByRole("link", { name: "Battle Medicine", exact: true }),
    ).toBeVisible();
    const mode = page.getByRole("radio", { name: "Graph", exact: true });
    await page.getByRole("radio", { name: "List", exact: true }).press("ArrowRight");
    await expect(
      page.getByRole("button", {
        name: "Add connections for Medic Dedication",
        exact: true,
      }),
    ).toBeVisible();
    await expect(mode).toBeChecked();
    await expect(mode).toBeFocused();
    await expect(mode).toBeInViewport();
    await expect(page.locator(".progression-graph__canvas")).toBeInViewport({
      ratio: 0.6,
    });
    const links = await connections(page);
    await expect(
      links.getByRole("button", { name: "Draw direct line for Trained in Medicine" }),
    ).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(links).toBeHidden();
    const picker = await openQuick(page);
    await picker.getByRole("textbox").fill("Medic archetype feats");
    await expect(
      picker.getByText("Medic archetype feats", { exact: true }),
    ).toBeVisible();
  });
}

test("a phone List level follows the chosen catalog to Graph and preserves the separate heritage choice on return", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await page.goto(
    "/characters/progression?record=ancestries%3ACYlfsYLJcBOgqKtD&view=list",
  );
  const feats = await openCatalog(page, "Gnome feats");
  await selectFeatLevel(page, 5);
  await expect(
    feats.getByRole("list", { name: "Level 5", exact: true }).locator(":scope > li"),
  ).toHaveCount(6);
  const url = page.url();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  await expect(
    graphEntry(page).getByRole("heading", { name: "Gnome feats", exact: true }).first(),
  ).toBeVisible();
  await expect(
    graphEntry(page).locator("[data-progression-input=level]"),
  ).toContainText("At level 5");
  await page.getByRole("radio", { name: "List", exact: true }).press("Space");
  await expect(page).toHaveURL(url);
  await expect(levelPicker(page)).toBeVisible();
  await page.goBack();
  await expect(feats.locator("[data-progression-input=level]")).toContainText(
    "Any level",
  );
  await page.goBack();
  await expect(catalogOffer(page, "Gnome feats")).toBeFocused();
  await openCatalog(page, "Gnome heritages");
  await expect(levelPicker(page)).toHaveCount(0);
});

test("keeps the List readable during a cold Graph switch and restores its scroll after leaving", async ({
  page,
}) => {
  const requested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route(
    /\/ProgressionGraph(?:-[^/]+\.js|\.tsx)(?:\?.*)?$/,
    async (route) => {
      requested.resolve();
      await release.promise;
      await route.continue();
    },
  );

  try {
    await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    const list = explore.locator(".record-progression");
    await expect(list).toBeVisible();
    await expect(
      explore.getByRole("link", { name: "Resuscitate", exact: true }),
    ).toBeVisible();
    await expect(
      explore.getByRole("link", { name: "Expert in Medicine", exact: true }),
    ).toBeVisible();
    // Reproduce the scroll clamp that can occur when the wider frame needs fewer lines.
    await page.addStyleTag({
      content:
        '.record-progression__view[data-mode="list"] .record-progression { padding-block-end: 1000px; }',
    });
    const scroll = (end = false) =>
      explore.locator(".record-progression__view").evaluate((element, toEnd) => {
        let scroller = document.scrollingElement!;
        for (
          let parent = element.parentElement;
          parent;
          parent = parent.parentElement
        ) {
          if (/^(auto|scroll)$/.test(getComputedStyle(parent).overflowY)) {
            scroller = parent;
            break;
          }
        }
        if (toEnd) scroller.scrollTop = scroller.scrollHeight;
        return scroller.scrollTop;
      }, end);
    const originalOffset = await scroll(true);
    expect(originalOffset).toBeGreaterThan(0);

    const graphOption = explore.getByRole("radio", { name: "Graph", exact: true });
    const listOption = explore.getByRole("radio", { name: "List", exact: true });
    // Script the radio input directly so label activation does not focus it above the fold.
    const activate = (option: Locator) =>
      option.evaluate((element) => (element as HTMLInputElement).click());
    await activate(graphOption);
    await requested.promise;
    await expect(listOption).toBeChecked();
    await expect(list).toBeVisible();
    await expect.poll(() => scroll()).toBe(originalOffset);
    await expect(
      explore.getByRole("status", { name: "Loading progression graph…" }),
    ).toBeVisible();
    await expect(explore.locator(".progression-graph__viewport")).toHaveCount(0);

    await explore
      .getByRole("button", { name: "Cancel opening graph" })
      .evaluate((element) => (element as HTMLElement).click());
    await expect(list).toBeVisible();
    await expect(listOption).toBeChecked();
    await activate(graphOption);
    release.resolve();
    await expect(explore.locator(".progression-graph__viewport")).toBeVisible();
    await expect(list).toHaveCount(0);
    await expect(graphOption).toBeChecked();

    await activate(listOption);
    await expect(list).toBeVisible();
    await expect.poll(() => scroll()).toBe(originalOffset);

    const listUrl = page.url();
    // Activate the offscreen link without scrolling the reader to the top first.
    await page.getByRole("link", { name: "Search", exact: true }).evaluate((link) => {
      (link as HTMLAnchorElement).click();
    });
    await expect(page).toHaveURL(/\/search(?:[?#]|$)/);
    await page.goBack();
    await expect(page).toHaveURL(listUrl);
    await expect(listOption).toBeChecked();
    await expect(list).toBeVisible();
    await expect.poll(() => scroll()).toBe(originalOffset);
  } finally {
    release.resolve();
  }
});

test("keeps Werecreature's 28 unique offers in a single grouped section", async ({
  page,
}) => {
  await page.goto(
    "/records/" + WERECREATURE + "?record_view=explore&record_tab=progression",
  );
  const explore = page.getByRole("region", { name: "Explore record" });
  const offerings = await openCatalog(page, "Werecreature archetype feats");
  const links = offerings.locator(
    ".record-progression__name [data-progression-subject]",
  );
  await expect(links).toHaveCount(28);
  const hrefs = await links.evaluateAll((entries) =>
    entries.map((entry) => entry.getAttribute("href")),
  );
  expect(hrefs.filter((href) => !href?.trim())).toEqual([]);
  expect(new Set(hrefs).size).toBe(28);
  await expect(
    explore.getByRole("heading", { name: "Required by", exact: true }),
  ).toHaveCount(0);
});

test("keeps direct links aligned and navigates the List on a narrow screen", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const reads: ProgressionRequest[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/records/progression"))
      reads.push(request.postDataJSON());
  });
  await page.goto("/characters/progression?record=" + BATTLE_MEDICINE + "&view=list");
  const required = page.getByRole("region", { name: "Required by", exact: true });
  const medic = required.getByRole("link", { name: "Medic Dedication", exact: true });
  await expect(medic).toBeInViewport();
  await expect(
    required.getByRole("link", { name: "Paragon Battle Medicine", exact: true }),
  ).toBeInViewport();
  const heading = required.getByRole("heading", { name: "Required by", exact: true });
  const typography = (element: HTMLElement | SVGElement) => {
    const style = getComputedStyle(element);
    return { size: parseFloat(style.fontSize), weight: Number(style.fontWeight) };
  };
  const title = await heading.evaluate(typography);
  const result = await medic.evaluate(typography);
  expect(title.size).toBeGreaterThan(result.size);
  expect(title.weight).toBeGreaterThan(result.weight);
  expect((await medic.boundingBox())!.x).toBeCloseTo(
    (await heading.boundingBox())!.x,
    0,
  );
  const jumps = page.getByRole("navigation", { name: "On this page" });
  const menu = jumps.getByRole("button", { name: "On this page", exact: true });
  await expect(menu).toBeVisible();
  await expect(jumps.getByRole("button")).toHaveCount(1);
  await menu.click();
  await jumps.getByRole("button", { name: "Available through", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Available through", exact: true }),
  ).toBeFocused();
  await menu.press("Enter");
  await jumps.getByRole("button", { name: "Required by", exact: true }).press("Enter");
  await expect(heading).toBeFocused();
  expect(reads.some((r) => r.read.kind === "overview")).toBe(true);
  expect(
    reads.filter(
      (r) =>
        r.read.kind === "graph_root" ||
        r.read.kind === "prerequisites" ||
        r.record_key !== BATTLE_MEDICINE,
    ),
  ).toEqual([]);
  await medic.press("Enter");
  await expect(
    required
      .locator(".record-progression__name")
      .getByRole("link", { name: "Treat Condition", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(medic).toBeFocused();
});

test("keeps the graph drawing as wide as its frame when reopening and resizing", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  const graph = page.getByText("Graph", { exact: true });
  const canvas = page.locator(".progression-graph__canvas");
  const drawing = canvas.locator(".x6-graph-svg");
  const viewport = drawing.locator(".x6-graph-svg-viewport");
  const width = (element: Element) => element.getBoundingClientRect().width;
  const gap = async () =>
    Math.abs((await canvas.evaluate(width)) - (await drawing.evaluate(width)));

  await graph.click();
  await expect(
    canvas.getByRole("button", { name: "Medic Dedication, Level 2" }),
  ).toBeVisible();
  const currentCamera = (await viewport.getAttribute("transform")) ?? "";
  expect(currentCamera).toBeTruthy();
  const reader = page.locator(".record-view__pane--document").filter({ has: graph });
  const header = reader.locator(".progression-page__subject");
  const mode = header.locator(".record-progression__mode");
  await expect(
    graphEntry(page).getByRole("heading", { name: "Medic Dedication" }),
  ).toBeVisible();
  await expect(graphEntry(page).getByRole("link", { name: "Read record" })).toHaveCount(
    0,
  );
  await expect(
    header.getByRole("link", { name: /Read record|Archetype rules/ }),
  ).toHaveCount(0);
  await expect(
    reader
      .locator(".record-reference__header")
      .getByRole("link", { name: "Medic", exact: true }),
  ).toBeVisible();
  const wide = await reader.evaluate(width);
  const control = await mode.boundingBox();
  await mode.getByText("List", { exact: true }).click();
  const list = reader.locator(".progression-list-reading");
  await expect(list).toBeVisible();
  await reader.evaluate(async (el) => {
    await Promise.all(el.getAnimations().map((animation) => animation.finished));
  });
  expect(await reader.evaluate(width)).toBe(wide);
  expect(await mode.boundingBox()).toEqual(control);
  const reading = (await list.boundingBox())!;
  expect(reading.width).toBeLessThan(wide);
  expect(reading.x + reading.width / 2).toBeCloseTo(page.viewportSize()!.width / 2, 0);

  await graph.click();
  await expect.poll(() => reader.evaluate(width)).toBeGreaterThan(wide - 2);
  await expect.poll(gap).toBeLessThan(3);
  await expect(viewport).toHaveAttribute("transform", currentCamera);

  await page.setViewportSize({ width: 980, height: 800 });
  await expect.poll(() => reader.evaluate(width)).toBeLessThan(wide - 100);
  await expect.poll(gap).toBeLessThan(3);
  await page.setViewportSize({ width: 1440, height: 1000 });
  await expect.poll(() => reader.evaluate(width)).toBeGreaterThan(wide - 2);
  await expect.poll(gap).toBeLessThan(3);
});

test("ends graph panning when the mouse release is missed or the window loses focus", async ({
  page,
}) => {
  await page.addInitScript(() => {
    // A mouse release may never reach the gesture handler after leaving the window.
    window.addEventListener(
      "mouseup",
      (event) => event.stopImmediatePropagation(),
      true,
    );
  });
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  const surface = page.locator(".progression-graph__viewport");
  const drawing = surface.locator(".x6-graph-svg-viewport");
  await expect(
    surface.getByRole("button", { name: "Medic Dedication, Level 2" }),
  ).toBeVisible();
  const box = (await surface.boundingBox())!;
  const point = { x: box.x + 35, y: box.y + 40 };
  const camera = async () => (await drawing.getAttribute("transform")) ?? "";

  const initial = await camera();
  await page.mouse.move(point.x, point.y);
  await expect(surface).toHaveCSS("cursor", "grab");
  await expect(surface.locator(".x6-edge [cursor]").first()).toHaveCSS(
    "cursor",
    "pointer",
  );
  await page.mouse.down();
  await page.mouse.move(point.x + 60, point.y + 16);
  await expect(surface).toHaveCSS("cursor", "grabbing");
  const released = await camera();
  expect(released).not.toBe(initial);
  await page.mouse.up();
  await page.mouse.move(point.x + 90, point.y + 32);
  await expect(surface).toHaveCSS("cursor", "grab");
  await expect(drawing).toHaveAttribute("transform", released);

  await page.mouse.down();
  await page.mouse.move(point.x + 110, point.y + 42);
  const blurred = await camera();
  expect(blurred).not.toBe(released);
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await page.mouse.move(point.x + 140, point.y + 55);
  await page.mouse.up();
  await expect(drawing).toHaveAttribute("transform", blurred);
  await expect(surface).toHaveCSS("cursor", "grab");
});

test("keeps the graph camera steady after two quick drags", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  const surface = page.locator(".progression-graph__viewport");
  const drawing = surface.locator(".x6-graph-svg-viewport");
  await expect(
    surface.getByRole("button", { name: "Medic Dedication, Level 2" }),
  ).toBeVisible();
  const box = (await surface.boundingBox())!;
  const point = { x: box.x + 35, y: box.y + 40 };
  await page.clock.install();

  const initial = (await drawing.getAttribute("transform"))!;
  let dragged = initial;
  for (const clickCount of [1, 2]) {
    await page.mouse.move(point.x, point.y);
    await page.mouse.down({ clickCount });
    await page.mouse.move(point.x + 45, point.y + 15);
    const next = (await drawing.getAttribute("transform"))!;
    expect(next).not.toBe(dragged);
    dragged = next;
    await page.mouse.up({ clickCount });
  }
  await page.clock.runFor(350);
  expect(dragged).not.toBe(initial);
  await expect(drawing).toHaveAttribute("transform", dragged);

  await page.mouse.dblclick(point.x, point.y);
  await page.clock.runFor(350);
  await expect(drawing).not.toHaveAttribute("transform", dragged);
});

test("keeps the expanded fullscreen graph open beneath the record drawer", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 1000 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();

  const fullscreen = page.getByRole("button", { name: "Open fullscreen graph" });
  await fullscreen.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
  await expect(dialog).toBeVisible();
  await expect(page.locator(".x6-graph-svg:visible")).toHaveCount(1);
  await drawGraph(page, "Treat Condition");
  const treat = graphCard(page, "Treat Condition");
  await treat.press("Enter");
  const expand = dialog.getByRole("button", {
    name: "Add connections for Treat Condition",
  });
  await expand.press("Enter");
  const picker = page.getByRole("dialog", {
    name: "Add connections for Treat Condition",
  });
  await expect(picker.getByRole("textbox")).toBeFocused();
  await picker.getByRole("button", { name: /^Holistic Care/ }).press("Enter");
  await expect(graphCard(page, "Holistic Care")).toBeVisible();
  await expect(picker).toBeVisible();
  await picker.press("Escape");
  await expect(picker).toBeHidden();
  await expect(expand).toBeFocused();
  const inspector = dialog.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("heading", { name: "Treat Condition" }),
  ).toBeVisible();
  const title = inspector.getByRole("link", { name: "Read record", exact: true });
  const viewport = dialog.locator(".x6-graph-svg-viewport");
  const camera = (await viewport.getAttribute("transform"))!;
  await title.click();
  const record = page.getByRole("dialog", { name: /^Treat Condition/ });
  await expect(record).toBeVisible();
  await expect(dialog).toBeVisible();
  await record
    .getByRole("button", { name: "Close reference preview" })
    .click({ trial: true });
  await page.keyboard.press("Escape");
  await expect(record).toBeHidden();
  await expect(dialog).toBeVisible();
  await expect(viewport).toHaveAttribute("transform", camera);
  await expect(
    dialog.getByRole("button", { name: "Holistic Care, Level 6" }),
  ).toBeVisible();
  await expect(title).toBeFocused();
  // Focus returns to the icon link. Its tooltip takes the first Escape.
  const tip = page.getByRole("tooltip").filter({ hasText: "Read record" });
  await expect(tip).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(tip).toBeHidden();
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(fullscreen).toBeFocused();
});

test("keeps cards and their add buttons clickable after fitting an expanded graph", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1337, height: 1100 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");

  const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const surface = dialog.locator(".progression-graph__viewport");
  await drawGraph(page, "Doctor's Visitation");
  await drawGraph(page, "Treat Condition");
  await drawGraph(page, "Mage's Field Dressing", "Battle Medicine");
  await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");
  await graphCard(page, "War Mage Dedication").press("Enter");
  await dialog.getByRole("button", { name: "Fit View", exact: true }).click();

  const inspector = dialog.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("heading", { name: "War Mage Dedication" }),
  ).toBeVisible();
  await surface.getByRole("button", { name: "Doctor's Visitation, Level 4" }).click();
  await expect(
    inspector.getByRole("heading", { name: "Doctor's Visitation" }),
  ).toBeVisible();

  await drawGraph(page, "Holistic Care", "Treat Condition");
  await expect(graphCard(page, "Holistic Care")).toBeVisible();
  await expect(
    inspector.getByRole("heading", { name: "Doctor's Visitation" }),
  ).toBeVisible();
});

const warMageLeaves = [
  "Intimidating Spell",
  "Siege Ritualist",
  "Shielding Formation",
  "Spellshield",
];

// Each visible answer belongs either to its own X6 node or to a shared
// stack. Check the incoming arrow once per actual destination box.
async function dependentTargets(graph: Locator, labels: string[]) {
  const targets = new Map<string, string>();
  for (const label of labels) {
    const card = graph
      .locator("[data-graph-node]")
      .filter({ has: graph.page().getByText(label, { exact: true }) });
    await expect(card).toBeVisible();
    const address = await card.evaluate((el) => ({
      id: el.closest(".x6-node")!.getAttribute("data-cell-id")!,
      name: el.getAttribute("aria-label")!,
    }));
    expect(address.id).toMatch(/\S/);
    expect(address.name).toMatch(/\S/);
    targets.set(address.id, address.name);
  }
  return [...targets.values()];
}

test("leaves room for arrowheads on War Mage's grouped downstream row", async ({
  page,
}) => {
  await page.goto(
    "/records/" + WAR_MAGE + "?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const graph = page.getByRole("dialog", { name: "Progression graph", exact: true });
  for (const feat of warMageLeaves) await drawGraph(page, feat);

  const targets = await dependentTargets(graph, warMageLeaves);
  const approaches = await graph.evaluate((root, labels) => {
    const targetIds = new Map(
      [...root.querySelectorAll<HTMLElement>("[data-graph-node]")]
        .filter((node) => labels.includes(node.getAttribute("aria-label") ?? ""))
        .map((node) => [
          node.closest(".x6-node")?.getAttribute("data-cell-id") ?? undefined,
          node.getAttribute("aria-label"),
        ]),
    );
    return [...root.querySelectorAll(".x6-edge")].flatMap((edge) => {
      const label = targetIds.get(
        edge.querySelector<SVGPathElement>("path[data-target]")?.dataset.target,
      );
      if (!label) return [];
      const path = edge.querySelector("path[marker-end]")?.getAttribute("d");
      const commands = path?.match(/[MLC][^MLC]+/g);
      const start = commands
        ?.at(-2)
        ?.match(/[-.\d]+/g)
        ?.slice(-2)
        .map(Number);
      const end = commands
        ?.at(-1)
        ?.match(/[-.\d]+/g)
        ?.map(Number);
      if (!start || !end) return [];
      return [{ label, length: Math.hypot(end[0] - start[0], end[1] - start[1]) }];
    });
  }, targets);
  expect(approaches.map(({ label }) => label).sort()).toEqual(targets.sort());
  for (const { length } of approaches) expect(length).toBeGreaterThanOrEqual(7);
});

test("keeps the join feeders away from the arrowheads in the expanded Medic and War Mage graph", async ({
  page,
}) => {
  await useTopDown(page);
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const graph = page.getByRole("dialog", { name: "Progression graph", exact: true });
  await drawGraph(page, "Mage's Field Dressing", "Battle Medicine");
  await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");
  const members = [...warMageLeaves, "Arcana of Iron"];
  for (const feat of members) await drawGraph(page, feat, "War Mage Dedication");
  const arcana = "Arcana of Iron, Level 6";
  await dependentTargets(graph, members);
  await graphCard(page, "Arcana of Iron").press("Enter");
  await drawGraph(page, "Bespell Strikes", "Arcana of Iron");
  const remaining = await dependentTargets(graph, warMageLeaves);
  await expect(
    graph
      .locator(".progression-graph__viewport")
      .getByRole("button", { name: arcana, exact: true }),
  ).toBeVisible();
  await expect(
    graph.locator(".progression-graph__viewport").getByText("ALL", { exact: true }),
  ).toHaveCount(2);
  const labels = [...remaining, arcana, "Mage's Field Dressing, Level 4"];
  const markers = await graph.evaluate((root, names) => {
    const targetIds = new Map(
      [...root.querySelectorAll<HTMLElement>("[data-graph-node]")]
        .filter((node) => names.includes(node.getAttribute("aria-label") ?? ""))
        .map((node) => [
          node.closest(".x6-node")?.getAttribute("data-cell-id") ?? undefined,
          node.getAttribute("aria-label"),
        ]),
    );
    const paths = [
      ...root.querySelectorAll<SVGPathElement>(".x6-edge path[stroke-width='1.5']"),
    ];
    const samples = new Map(
      paths.map((path) => {
        const length = path.getTotalLength();
        const points = Array.from({ length: Math.ceil(length) }, (_, index) =>
          path.getPointAtLength(index),
        );
        return [path, points];
      }),
    );
    return paths.flatMap((path) => {
      const label = targetIds.get(path.dataset.target);
      if (!label || !path.hasAttribute("marker-end")) return [];
      const length = path.getTotalLength();
      const tip = path.getPointAtLength(length);
      const tail = path.getPointAtLength(length - 8);
      return [
        {
          label,
          downward: tip.y - tail.y > 7,
          clear: [...samples].every(
            ([other, points]) =>
              other === path ||
              points.every(
                ({ x, y }) => Math.abs(x - tip.x) > 5 || y < tip.y - 8 || y > tip.y + 1,
              ),
          ),
        },
      ];
    });
  }, labels);
  expect(markers.map(({ label }) => label).sort()).toEqual(labels.sort());
  for (const marker of markers)
    expect(marker).toMatchObject({ downward: true, clear: true });
});

async function branchAction(inspector: Locator, action: string) {
  await inspector.getByRole("button", { name: /^Actions for / }).click();
  const item = inspector.page().getByRole("menuitem", { name: action, exact: true });
  await item.click();
  // Ant keeps the menu on its Escape stack throughout its exit animation.
  await expect(item).toBeHidden();
}

async function confirmBranchRemoval(page: Page) {
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: /^Remove/ })
    .click();
}

test("anchors War Mage and keeps the reframed camera through Hide and both collapse directions", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const viewport = dialog.locator(".progression-graph__viewport");
  const sidebar = dialog.getByRole("complementary", { name: "Selected graph entry" });
  const card = (name: string) => viewport.getByRole("button", { name, exact: true });
  await drawGraph(page, "Mage's Field Dressing", "Battle Medicine");
  await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");
  await card("War Mage Dedication").press("Enter");
  await drawGraph(page, "Has a spellcasting class feature", "War Mage Dedication");
  const spellcasting = card("Has a spellcasting class feature");
  await expect(spellcasting).toBeVisible();

  const selectedCard = viewport.locator(`[data-graph-node="record:${WAR_MAGE}"]`);
  const selectedPosition = () =>
    selectedCard.evaluate((node) =>
      node.closest(".x6-node")?.getAttribute("transform"),
    );
  const anchor = await selectedPosition();
  expect(anchor).toMatch(/\S/);
  const cameraTransform = viewport.locator(".x6-graph-svg-viewport");
  const { zoom } = await graphCamera(viewport);
  await drawGraph(page, "Arcana of Iron", "War Mage Dedication");
  await expect(card("Arcana of Iron, Level 6")).toBeVisible();
  expect((await graphCamera(viewport)).zoom).toBe(zoom);
  expect(await selectedPosition()).toBe(anchor);
  const camera = (await cameraTransform.getAttribute("transform"))!;

  await branchAction(sidebar, "Hide other branches");
  await expect(card("Arcana of Iron, Level 6")).toBeVisible();
  await expect(card("Mage's Field Dressing, Level 4")).toBeAttached();
  await expect(cameraTransform).toHaveAttribute("transform", camera);
  expect(await selectedPosition()).toBe(anchor);

  await branchAction(sidebar, "Collapse incoming branches");
  await expect(spellcasting).toHaveCount(0);
  await expect(card("War Magic, Level 1")).toHaveCount(0);
  await expect(card("Mage's Field Dressing, Level 4")).toBeAttached();
  await expect(cameraTransform).toHaveAttribute("transform", camera);
  expect(await selectedPosition()).toBe(anchor);

  await branchAction(sidebar, "Collapse outgoing branches");
  await confirmBranchRemoval(page);
  await expect(viewport.locator("[data-graph-node]")).toHaveCount(1);
  await expect(cameraTransform).toHaveAttribute("transform", camera);
  expect(await selectedPosition()).toBe(anchor);
});

test("fits the War Mage branch at the current zoom and keeps Medic connectors clear", async ({
  page,
}) => {
  await useTopDown(page);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(
    "/records/" + BATTLE_MEDICINE + "?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const dialog = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const viewport = dialog.locator(".progression-graph__viewport");
  const card = (name: string) => viewport.getByRole("button", { name, exact: true });
  const connections = dialog.getByRole("list", { name: "Graph connections" });
  const positions = () =>
    viewport
      .locator(".x6-node")
      .evaluateAll((nodes) =>
        Object.fromEntries(
          nodes.map((node) => [
            node.getAttribute("data-cell-id"),
            node.getAttribute("transform"),
          ]),
        ),
      );

  const members = ["Godless Healing", "Medic Dedication", "Mage's Field Dressing"];
  for (const feat of members) await drawGraph(page, feat);
  await dependentTargets(dialog, members);
  await graphCard(page, "Mage's Field Dressing").press("Enter");
  await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");

  await drawGraph(page, "Resuscitate", "Medic Dedication");
  await drawGraph(page, "Legendary in Medicine", "Resuscitate");
  const beforeSelection = await positions();
  await card("Godless Healing, Level 2").press("Enter");
  expect(await positions()).toEqual(beforeSelection);
  await dialog.getByRole("button", { name: "Fit View", exact: true }).click();

  const before = await graphCamera(viewport);
  await card("War Mage Dedication").press("Enter");
  await drawGraph(page, "Arcana of Iron", "War Mage Dedication");
  await expect(card("Arcana of Iron, Level 6")).toBeInViewport({ ratio: 1 });
  expect((await graphCamera(viewport)).zoom).toBe(before.zoom);
  expect(await routesThroughCards(viewport)).toEqual([]);
  await expect(
    connections.getByText("Legendary in Medicine is required by All of"),
  ).toBeAttached();
  await expect(
    connections.getByText("All of is required by Resuscitate"),
  ).toBeAttached();
});

test("hides other branches, then collapses and reopens a retained direction", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).press("Enter");
  const graph = page.getByRole("dialog", { name: "Progression graph", exact: true });
  const canvas = graph.locator(".progression-graph__viewport");
  const inspector = graph.getByRole("complementary", { name: "Selected graph entry" });
  const card = (name: string) => canvas.getByRole("button", { name, exact: true });
  const unrelated = card("War Mage Dedication");
  await drawGraph(page, "Treat Condition");
  await drawGraph(page, "Preventative Treatment");
  await drawGraph(page, "Mage's Field Dressing", "Battle Medicine");
  await drawGraph(page, "War Mage Dedication", "Mage's Field Dressing");
  await expect(unrelated).toBeVisible();
  await card("Treat Condition, Level 4").press("Enter");
  await expect(
    inspector.getByRole("heading", { name: "Treat Condition", exact: true }),
  ).toBeVisible();
  await drawGraph(page, "Preventative Treatment", "Treat Condition");
  await drawGraph(page, "Holistic Care", "Treat Condition");
  await expect(card("Holistic Care, Level 6")).toBeVisible();
  await graph.getByRole("button", { name: "Fit View", exact: true }).click();
  await expect(card("Holistic Care, Level 6")).toBeInViewport({ ratio: 1 });
  const viewport = canvas.locator(".x6-graph-svg-viewport");
  const camera = (await viewport.getAttribute("transform"))!;

  await branchAction(inspector, "Hide other branches");
  await expect(unrelated).toHaveCount(0);
  await expect(card("Medic Dedication, Level 2")).toBeVisible();
  await expect(card("Preventative Treatment, Level 8")).toBeVisible();
  await expect(viewport).toHaveAttribute("transform", camera);

  await branchAction(inspector, "Collapse outgoing branches");
  await expect(card("Holistic Care, Level 6")).toHaveCount(0);
  await expect(card("Preventative Treatment, Level 8")).toBeVisible();
  // The independently drawn treatment still requires both inputs.
  for (const source of ["Treat Condition", "Medic Dedication"])
    await expect(
      graph.getByRole("button", { name: source + " is required by All of" }),
    ).toHaveCount(1);
  await drawGraph(page, "Holistic Care", "Treat Condition");
  await expect(card("Preventative Treatment, Level 8")).toBeVisible();
  await expect(card("Holistic Care, Level 6")).toBeVisible();
  await expect(unrelated).toHaveCount(0);
  await expect(viewport).toHaveAttribute("transform", camera);

  await expect(card("Add connections for Treat Condition")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(graph).toBeHidden();
  await page.getByText("List", { exact: true }).click();
  await page.getByText("Graph", { exact: true }).click();
  const reopened = page.locator(".progression-graph__viewport");
  await expect(
    reopened.getByRole("button", { name: "Holistic Care, Level 6" }),
  ).toBeVisible();
  await expect(
    reopened.getByRole("button", { name: "War Mage Dedication" }),
  ).toHaveCount(0);
});

test("releases a previous Hide focus when Medic's downstream side collapses", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    canvas.getByRole("button", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await expect(
    canvas.getByRole("button", { name: "Treat Condition, Level 4" }),
  ).toHaveCount(0);
  await drawGraph(page, "Doctor's Visitation");
  await canvas
    .getByRole("button", { name: "Doctor's Visitation, Level 4", exact: true })
    .press("Enter");
  await branchAction(inspector, "Hide other branches");
  await expect(canvas.locator("[data-graph-node]")).toHaveCount(2);
  await canvas
    .getByRole("button", { name: "Medic Dedication, Level 2", exact: true })
    .press("Enter");
  await drawGraph(page, "Resuscitate", "Medic Dedication");
  await expect(
    canvas.getByRole("button", { name: /^Resuscitate(?:, Level \d+)?$/ }),
  ).toBeVisible();
  await branchAction(inspector, "Collapse outgoing branches");
  await confirmBranchRemoval(page);
  await expect(canvas.locator("[data-graph-node]")).toHaveCount(1);
  await expect(
    canvas.getByRole("button", { name: "Medic Dedication, Level 2" }),
  ).toBeVisible();
  await expect(
    canvas.getByRole("button", { name: "Add connections for Medic Dedication" }),
  ).toBeVisible();
  await expect(
    inspector.getByRole("heading", { name: "Medic Dedication" }),
  ).toBeFocused();
});

test("embedded Gnome progression keeps scoped graph actions separate from browsing", async ({
  page,
}) => {
  await page.goto(
    "/records/ancestries:CYlfsYLJcBOgqKtD?record_view=explore&record_tab=progression",
  );
  await expect(catalogOffer(page, "Gnome heritages")).toBeVisible();
  await expect(catalogOffer(page, "Gnome feats")).toBeVisible();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const entry = graphEntry(page);
  await drawGraph(page, "Gnome heritages", "Gnome");
  await expect(page.locator("[data-graph-node]")).toHaveCount(2);
  await expect(
    entry.getByRole("heading", { name: "Gnome", exact: true }),
  ).toBeVisible();
  await followGraphRoute(entry, "Gnome heritages");
  const panel = page.getByRole("dialog", {
    name: "Add connections for Gnome heritages",
  });
  const offers = panel.getByRole("region", { name: "Offers", exact: true });
  await expect(offers.locator(".progression-graph__next")).toHaveCount(7);
  await offers.getByRole("button", { name: "Add 7 for Offers" }).click();
  await expect(page.locator("[data-graph-node]")).toHaveCount(9);
  await expect(offers).toHaveCount(0);
  await expect(panel.getByText("All connections shown")).toBeVisible();
});

test("embedded Graph keeps the selected Gnome level through List and full-page handoff", async ({
  page,
}) => {
  await page.goto(
    "/records/ancestries:CYlfsYLJcBOgqKtD?record_view=explore&record_tab=progression",
  );
  const feats = await openCatalog(page, "Gnome feats");
  await selectFeatLevel(page, 5);
  await expect(feats.locator("ul.record-progression__relations > li")).toHaveCount(6);
  await expect(
    feats.getByRole("list", { name: "Level 5", exact: true }).locator(":scope > li"),
  ).toHaveCount(6);
  const mode = (name: string) =>
    page.getByRole("radio", { name, exact: true }).press("Space");
  await mode("Graph");
  const cards = page.locator("[data-graph-node]");
  async function expectSelectedLevel() {
    await expect(
      graphEntry(page).getByRole("heading", { name: "Gnome feats", exact: true }),
    ).toBeVisible();
    await expect(
      graphEntry(page).getByText("At level 5", { exact: true }),
    ).toBeVisible();
  }
  await expectSelectedLevel();
  await expect(cards).toHaveCount(1);
  const panel = await openQuick(page);
  await expect(
    panel
      .getByRole("region", { name: "Offers", exact: true })
      .locator(".progression-graph__next"),
  ).toHaveCount(6);
  await panel.getByRole("button", { name: /^Add 6 for Offers/ }).press("Enter");
  await expect(cards).toHaveCount(7);
  await closeQuick(panel);
  await mode("List");
  await expect(feats.getByRole("list", { name: "Level 5" })).toBeVisible();
  await mode("Graph");
  await expectSelectedLevel();
  await expect(cards).toHaveCount(7);

  await page
    .getByRole("link", { name: "Open this path in Characters", exact: true })
    .click();
  await expect(page).toHaveURL(/\/characters\/progression\?/);
  await expect(
    page.locator('.progression-page__detail[data-embedded="false"]'),
  ).toBeVisible();
  await expectSelectedLevel();
  await expect(cards).toHaveCount(7);
});

test("groups shared Werecreature relationships while keeping the canvas compact", async ({
  page,
}) => {
  await page.goto(
    `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = graphEntry(page);
  const panel = await openQuick(page);
  const bulk = panel.getByRole("button", { name: "Add 28 for Required by" });
  await expect(bulk).toBeEnabled();
  const dependents = await openPickerSection(panel, "Required by");
  await expect(dependents.locator(".progression-graph__next")).toHaveCount(28);
  const grants = await openPickerSection(panel, "Granted by the dedication");
  await expect(grants.getByRole("button", { name: /^Change Shape/ })).toBeVisible();
  const choices = await openPickerSection(panel, "Choices");
  await expect(
    choices.getByText("Werecreature archetype feats", { exact: true }),
  ).toBeVisible();
  await expect(page.locator("[data-graph-node]")).toHaveCount(1);
  await dependents.getByRole("button", { name: /^Animal Fleetness/ }).click();
  await expect(page.locator("[data-graph-node]")).toHaveCount(2);
  await closeQuick(panel);
  await branchAction(entry, "Collapse outgoing branches");
  await expect(page.locator("[data-graph-node]")).toHaveCount(1);
  await openQuick(page);
  await expect(bulk).toBeEnabled();
  await openPickerSection(panel, "Required by");
  await expect(dependents.locator(".progression-graph__next")).toHaveCount(28);
  await expect(
    dependents.getByRole("button", { name: /^Animal Fleetness/ }),
  ).toBeVisible();
  await drawGraph(page, "Werecreature archetype feats");
  await followGraphRoute(entry, "Werecreature archetype feats");
  await expect(
    panel.getByRole("button", { name: "Add 28 for Offers", exact: true }),
  ).toBeVisible();
  const offered = await openPickerSection(panel, "Offers · Level 4");
  await expect(offered.getByRole("button", { name: /^Animal Fleetness/ })).toHaveCount(
    1,
  );
});

test("keeps a newer camera when the inspector receives another page", async ({
  page,
}) => {
  let release!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  let announce!: () => void;
  const requested = new Promise<void>((resolve) => {
    announce = resolve;
  });
  await page.route("**/api/records/progression", async (route) => {
    const body: ProgressionRequest = route.request().postDataJSON();
    if (dependentPage(body, WERECREATURE, 12)) {
      announce();
      await gate;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${WERECREATURE}?record_view=explore&record_tab=progression`,
    );
    await page.getByText("Graph", { exact: true }).click();
    const canvas = page.locator(".progression-graph__viewport");
    const panel = await openQuick(page);
    await requested;
    const required = await openPickerSection(panel, "Required by");
    const bulk = required.getByRole("button", { name: /^Add .* for Required by/ });
    await expect(
      required.getByRole("button", { name: /^Animal Fleetness/ }),
    ).toBeVisible();
    await expect(bulk).toHaveCount(0);
    await closeQuick(panel);
    const beforeZoom = await graphCamera(canvas);
    await page.getByRole("button", { name: "Zoom In", exact: true }).click();
    const zoomed = await graphCamera(canvas);
    expect(zoomed.zoom).toBeGreaterThan(beforeZoom.zoom);
    const bounds = (await canvas.boundingBox())!;
    await page.mouse.move(bounds.x + 40, bounds.y + 30);
    await page.mouse.down();
    await page.mouse.move(bounds.x + 700, bounds.y + 30, { steps: 5 });
    await page.mouse.up();
    const manualCamera = await graphCamera(canvas);
    expect(manualCamera.x).toBeGreaterThan(zoomed.x);
    await expect(canvas.locator("[data-graph-node]")).toHaveCount(1);
    release();
    const opener = page.getByRole("button", {
      name: "Add connections for Werecreature Dedication",
    });
    await opener.press("Enter");
    await expect(bulk).toBeVisible();
    await openPickerSection(panel, "Required by");
    await expect(required.locator(".progression-graph__next")).toHaveCount(28);
    expect(await graphCamera(canvas)).toEqual(manualCamera);
    await expect(canvas.locator("[data-graph-node]")).toHaveCount(1);
    await expect(
      page.getByRole("status").filter({ hasText: "More entries off screen" }),
    ).toHaveCount(0);
  } finally {
    release();
  }
});

test("adds both directions of overlapping expansions on the same card", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto(`/records/${MEDIC}?record_view=explore&record_tab=progression`);
  await page.getByText("Graph", { exact: true }).click();
  const canvas = page.locator(".progression-graph__viewport");
  const anchor = canvas.getByRole("button", { name: "Battle Medicine", exact: true });
  await anchor.click();
  await branchAction(graphEntry(page), "Collapse incoming branches");
  await expect(
    graphConnection(page, /All of is required by Medic Dedication/),
  ).toHaveCount(1);
  const trained = graphConnection(
    page,
    /Trained in Medicine is required by Battle Medicine/,
  );
  await expect(trained).toHaveCount(0);
  const bounds = (await canvas.boundingBox())!;
  const origin = (await anchor.boundingBox())!;
  // Leave room below the anchor and place the new prerequisite off the top.
  await page.mouse.move(bounds.x + 30, bounds.y + 200);
  await page.mouse.down();
  await page.mouse.move(bounds.x + 30, bounds.y + 200 + bounds.y + 44 - origin.y);
  await page.mouse.up();
  const before = await graphCamera(canvas);
  const panel = await openQuick(page, "Battle Medicine");
  await panel.getByRole("button", { name: "Select multiple" }).click();
  await openPickerSection(panel, "Requires");
  await openPickerSection(panel, "Required by");
  await panel.getByRole("checkbox", { name: /^Trained in Medicine/ }).check();
  await panel.getByRole("checkbox", { name: /^Paragon Battle Medicine/ }).check();
  const add = panel.getByRole("button", { name: "Add 2", exact: true });
  await expect(add).toBeEnabled();
  await add.evaluate((button: HTMLButtonElement) => {
    button.click();
    button.click();
  });
  // The skill card already served Medic. Check its restored line as well as the new feat.
  await expect(trained).toHaveCount(1);
  await expect(
    graphConnection(page, /Battle Medicine is required by Paragon Battle Medicine/),
  ).toHaveCount(1);
  await closeQuick(panel);
  const after = await graphCamera(canvas);
  expect(after.zoom).toBe(before.zoom);
  await expect(anchor).toBeInViewport();
  const paragon = canvas.getByRole("button", {
    name: "Paragon Battle Medicine, Level 7",
    exact: true,
  });
  await expect(paragon).toHaveCount(1);
  await expect(
    canvas.getByRole("button", { name: "Trained in Medicine", exact: true }),
  ).toHaveCount(1);
  await page.getByRole("button", { name: "Fit View", exact: true }).click();
  expect(await drawingFits(canvas)).toBe(true);
  const { titleLines, bottomOverflow } = await paragon.evaluate((button) => {
    const [title, level] = button.children;
    const cardBottom = button.parentElement!.getBoundingClientRect().bottom;
    return {
      titleLines: title.clientHeight / parseFloat(getComputedStyle(title).lineHeight),
      bottomOverflow:
        Math.max(
          title.getBoundingClientRect().bottom,
          level.getBoundingClientRect().bottom,
        ) - cardBottom,
    };
  });
  expect(titleLines).toBeGreaterThan(1.5);
  expect(bottomOverflow).toBeLessThanOrEqual(0.5);
});

test("returns to the saved camera and settles inspection interrupted by Read", async ({
  page,
}) => {
  let unblock!: () => void;
  const gate = new Promise<void>((resolve) => {
    unblock = resolve;
  });
  let announce!: () => void;
  const requested = new Promise<void>((resolve) => {
    announce = resolve;
  });
  const continuation = (body: ProgressionRequest) =>
    dependentPage(body, WERECREATURE, 12);
  const overviewRequests: ProgressionRequest[] = [];
  await page.route("**/api/records/progression", async (route) => {
    const body: ProgressionRequest = route.request().postDataJSON();
    if (body.record_key === WERECREATURE) overviewRequests.push(body);
    if (continuation(body)) {
      announce();
      await gate;
    }
    await route.continue();
  });

  try {
    await page.goto(
      "/records/" + WERECREATURE + "?record_view=explore&record_tab=progression",
    );
    await page.getByText("Graph", { exact: true }).click();
    const viewport = page.locator(".x6-graph-svg-viewport:visible");
    const loading = graphEntry(page).getByRole("status", {
      name: "Checking connections…",
    });
    const initial = await viewport.getAttribute("transform");
    await page.getByRole("button", { name: "Zoom In", exact: true }).click();
    const enlarged = (await viewport.getAttribute("transform"))!;
    expect(enlarged).not.toBe(initial);
    const panel = await openQuick(page);
    await requested;
    await expect(loading).toBeVisible();
    expect(overviewRequests).toContainEqual(
      expect.objectContaining({
        read: expect.objectContaining({
          kind: "graph",
          direction: "incoming",
          offset: 0,
        }),
      }),
    );
    await page.getByRole("button", { name: "Read document", exact: true }).click();
    await expect(loading).toBeHidden();
    const response = page.waitForResponse(
      (response) =>
        response.url().endsWith("/api/records/progression") &&
        continuation(response.request().postDataJSON()),
    );
    unblock();
    await response;
    await page.goBack();
    await expect(viewport).toHaveAttribute("transform", enlarged);
    await expect(page.locator("[data-graph-node]:visible")).toHaveCount(1);
    await openQuick(page);
    await expect(
      panel.getByRole("button", { name: "Add 28 for Required by" }),
    ).toBeVisible();
    const required = await openPickerSection(panel, "Required by");
    await expect(required.locator(".progression-graph__next")).toHaveCount(28);
    await expect(loading).toBeHidden();
  } finally {
    unblock();
  }
});

test("retains individual drawing while checking bulk additions, then collapses and reopens the branch", async ({
  page,
}) => {
  const gate = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    if (dependentPage(route.request().postDataJSON(), PATHFINDER_AGENT, 12)) {
      requested.resolve();
      await gate.promise;
    }
    await route.continue();
  });
  try {
    await page.goto(
      `/records/${PATHFINDER_AGENT}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const entry = graphEntry(page);
    const canvas = page.locator(".progression-graph__viewport");
    const panel = await openQuick(page);
    await requested.promise;
    const required = await openPickerSection(panel, "Required by");
    const bulk = required.getByRole("button", { name: /^Add .* for Required by/ });
    await expect(bulk).toHaveCount(0);
    await required.getByRole("button", { name: /^Careful Explorer/ }).click();
    const care = canvas.getByRole("button", { name: /^Careful Explorer/ });
    await expect(care).toBeAttached();
    await expect(bulk).toHaveCount(0);
    gate.resolve();
    await expect(bulk).toBeEnabled();
    await expect(
      required.getByRole("button", { name: /^Diverse Recognition/ }),
    ).toBeVisible();
    await expect(care).toBeAttached();
    await closeQuick(panel);
    await branchAction(entry, "Collapse outgoing branches");
    await expect(care).toHaveCount(0);
    await drawGraph(page, "Careful Explorer");
    await expect(care).toBeAttached();
  } finally {
    gate.resolve();
  }
});

test("shows both alternatives and identifies the matching reverse branch", async ({
  page,
}) => {
  await page.goto("/records/" + SPEAKERS_DEFENSE);
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const heritage = explore.getByRole("link", { name: /^budding speaker centaur/i });
  const training = explore.getByRole("link", {
    name: "Speaker in Training",
    exact: true,
  });
  await expect(heritage).toHaveAttribute("href", recordHref(BUDDING_SPEAKER));
  await expect(training).toHaveAttribute("href", recordHref(SPEAKER_TRAINING));

  await openProgressionFor(page, heritage);
  await expect(
    explore.getByRole("heading", { name: "Required by", exact: true }),
  ).toBeVisible();
  const defense = explore.getByRole("link", { name: "Speaker's Defense", exact: true });
  await expect(defense).toBeVisible();
  const defenseBranch = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Speaker's Defense", exact: true }),
  });
  await expect(
    defenseBranch.getByText("Alternative prerequisite", { exact: true }),
  ).toBeVisible();

  await expect(defenseBranch).toContainText(/or Speaker in Training/);
  await expect(
    defenseBranch.getByRole("link", { name: "Speaker in Training", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(training).toBeVisible();
  await openProgressionFor(page, training);
  await expect(defense).toBeVisible();
  await expect(
    defenseBranch.getByText("Alternative prerequisite", { exact: true }),
  ).toBeVisible();
});

test("explores Aiuvarin’s elf feat access on a narrow touch viewport", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    viewport: { width: 390, height: 500 },
    hasTouch: true,
  });
  try {
    const page = await context.newPage();
    await page.goto("/records/" + AIUVARIN);
    const exploreButton = page.getByRole("button", {
      name: "Explore related records",
      exact: true,
    });
    await expect(exploreButton).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Progression", exact: true }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: DEPENDENT_FEATS_LINK, exact: true }),
    ).toHaveCount(0);
    await exploreButton.tap();
    const explore = page.getByRole("region", { name: "Explore record", exact: true });
    await explore.getByRole("tab", { name: "Progression", exact: true }).tap();
    await expect(catalogOffer(page, "Aiuvarin feats")).toBeVisible();
    await catalogOffer(page, "Elf feats").tap();
    await expect(
      catalogOptions(page).getByRole("heading", { name: "Options", exact: true }),
    ).toBeFocused();
    const feat = explore.getByRole("link", { name: "Read Elven Lore", exact: true });
    await expect(feat).toHaveAttribute("href", recordHref(ELVEN_LORE));
    await feat.scrollIntoViewIfNeeded();
    const originUrl = page.url();
    const drawerScroll = await page.evaluate(() => Math.round(window.scrollY));
    expect(drawerScroll).toBeGreaterThan(0);
    await feat.tap();
    const drawer = page.getByRole("dialog", { name: "Elven Lore" });
    await expect(drawer).toBeVisible();
    await expect(page).toHaveURL(originUrl);
    await drawer.getByRole("button", { name: "Close reference preview" }).tap();
    await expect(drawer).toBeHidden();
    await expect(feat).toBeFocused();
    await expect
      .poll(() =>
        page.evaluate((scroll) => Math.abs(window.scrollY - scroll), drawerScroll),
      )
      .toBeLessThanOrEqual(2);

    const before = await page.evaluate(() => Math.round(window.scrollY));
    await openProgressionFor(
      page,
      explore.getByRole("link", { name: "Elven Lore", exact: true }),
      true,
    );
    await expect(
      explore.getByRole("heading", { name: "Available through", exact: true }),
    ).toBeVisible();
    const source = explore
      .getByRole("region", { name: "Available through" })
      .getByRole("link", { name: /^Elf feats( · |$)/ })
      .first();
    await expect(source).toHaveAttribute("href", /[?&]pool=.+&scope=/);
    await page.goBack();
    await expect(feat).toBeFocused();
    await expect
      .poll(async () =>
        Math.abs((await page.evaluate(() => Math.round(window.scrollY))) - before),
      )
      .toBeLessThanOrEqual(2);

    await page.goForward();
    await expect(
      explore.getByRole("heading", { name: "Available through", exact: true }),
    ).toBeVisible();
    await page.goBack();
    await expect(feat).toBeFocused();
  } finally {
    await context.close();
  }
});

test("follows companion prerequisites in the current reader and restores the originating branch", async ({
  page,
}) => {
  const reads: boolean[] = [];
  page.on("request", (request) => {
    if (
      request.url().endsWith("/api/records/progression") &&
      request.method() === "POST"
    )
      reads.push(!("omit_companion_acquisition" in request.postDataJSON()));
  });
  await page.goto(
    "/records/feats-srd:espST21gwaZQFxpw?record_view=explore&record_tab=progression",
  );
  const explore = page.getByRole("region", { name: "Explore record" });
  const list = explore.locator(".progression-list-reading");
  await expect(list.getByText("Any of", { exact: true })).toBeVisible();
  const origin = page.url();
  for (const [label, option] of [
    ["familiar", "Animal Accomplice"],
    ["an animal companion", "Unicorn Rider Dedication"],
  ]) {
    const link = list.getByRole("link", { name: label, exact: true }).first();
    await expect(link).toHaveAttribute("href", /progression[?]requirement=/);
    await link.press("Enter");
    await expect(
      list.getByRole("link", { name: new RegExp("^" + option + "( ·|$)") }).first(),
    ).toBeVisible();
    await expect(page).toHaveURL(origin);
    await explore.getByRole("button", { name: "Back to previous progression" }).click();
    await expect(link).toBeFocused();
  }
  await page.goto(
    "/records/feats-srd:cTR67ZKDD1EKntXw?record_view=explore&record_tab=progression",
  );
  await list
    .getByRole("link", { name: "construct companion", exact: true })
    .first()
    .click();
  await expect(
    list.getByRole("link", { name: /^Prototype Companion( ·|$)/ }).first(),
  ).toBeVisible();
  const dedication = list.getByRole("link", { name: /^Inventor Dedication( ·|$)/ });
  await expect(dedication).toHaveCount(0);
  await list
    .getByRole("link", { name: /^Construct Innovation( ·|$)/ })
    .first()
    .click();
  await list.getByRole("link", { name: "Choose an innovation", exact: true }).click();
  await expect(dedication.first()).toBeVisible();
  await dedication.first().click();
  await expect(
    explore.getByRole("heading", { name: "Inventor Dedication", exact: true }),
  ).toBeVisible();
  await list
    .getByRole("region", { name: "Choices", exact: true })
    .getByRole("link", { name: "Choose an innovation", exact: true })
    .click();
  await expect(
    list.getByText("Current path", { exact: true }).locator("xpath=ancestor::li[1]"),
  ).toContainText("Inventor Dedication");
  await expect(
    list
      .getByRole("region", { name: "Options", exact: true })
      .getByRole("link", { name: "Construct Innovation", exact: true }),
  ).toBeVisible();
  expect(reads.length).toBeGreaterThan(0);
  expect(reads.every(Boolean)).toBe(true);
});

test("keeps a special familiar restriction on both ends of the connection", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=boons-and-curses:Ks1HaYEuSRybaq8U&view=list",
  );
  const list = page.locator(".progression-list-reading");
  const restriction = "While in Calistria’s grace";
  await expect(list.getByText(restriction, { exact: true })).toBeVisible();
  await list.getByRole("link", { name: /^a familiar$/i }).click();
  await expect(page.getByRole("heading", { name: /^A familiar$/i })).toBeVisible();
  await expect(list.getByText(restriction, { exact: true })).toBeVisible();
  await page.goBack();
  await page.getByText("Graph", { exact: true }).click();
  const picker = await openQuick(page);
  await expect(picker.getByRole("region", { name: "Companion access" })).toContainText(
    restriction,
  );
  await picker.getByRole("button", { name: "Preview A familiar" }).click();
  await expect(picker.getByRole("region", { name: "Connection rule" })).toContainText(
    restriction,
  );
});

test("compares Enhanced Familiar offers through the class pool and jumps to downstream feats", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1728, height: 1450 });
  await page.goto(
    "/characters/progression?record=feats-srd:N7dTFxpjXGn4ddq8&view=list",
  );
  const list = page.locator(".progression-list-reading");
  const jump = page
    .getByRole("navigation", { name: "On this page" })
    .getByRole("button", { name: "Required by", exact: true });
  await expect(jump).toHaveAttribute("aria-description", "3");
  await expect(jump).toBeInViewport();
  const providers = page.getByRole("region", { name: "Available through" });
  await expect(
    providers.getByRole("link", { name: / class feats · Through / }),
  ).toHaveCount(21);
  await expect(providers.getByText("Offered at level 2", { exact: true })).toHaveCount(
    7,
  );
  await expect(
    providers.getByText(/Excludes feats with the wandering trait/),
  ).toBeVisible();
  const basic = providers.getByRole("link", {
    name: "Wizard class feats · Through Basic Arcana",
  });
  const advanced = providers.getByRole("link", {
    name: "Wizard class feats · Through Advanced Arcana",
  });
  await expect(basic).toHaveAttribute("href", /[?&]pool=/);
  await expect(advanced).toHaveAttribute("href", /[?&]pool=/);
  expect(await advanced.getAttribute("href")).not.toBe(
    await basic.getAttribute("href"),
  );
  const heading = page.locator(".progression-page__subject");
  const rect = () =>
    heading.evaluate((node) => [node.getBoundingClientRect().x, node.clientWidth]);
  const before = await rect();
  await jump.press("Enter");
  await expect(
    list.getByRole("heading", { name: "Required by", exact: true }),
  ).toBeFocused();
  expect(await rect()).toEqual(before);
  await basic.click();
  await expect(page.getByRole("heading", { name: "Wizard class feats" })).toBeVisible();
  await expect(catalogOptions(page)).toContainText("Choose a feat of level 2 or lower");
  const row = (name: string) =>
    providers.getByRole("listitem").filter({
      has: page.getByRole("link", { name, exact: true }),
    });
  await expect(row("Basic Arcana")).toContainText("Level 4");
  await expect(row("Advanced Arcana")).toContainText("Level 6");
  await expect(row("Advanced Arcana")).toContainText(/half your character level/i);
  await expect(row("Advanced Arcana")).toContainText("Can be selected more than once");
  await providers.getByRole("link", { name: "Basic Arcana", exact: true }).click();
  await expect(
    list.getByRole("link", { name: "Wizard Dedication", exact: true }),
  ).toBeVisible();
});

test("traces both Enhanced Familiar selector paths through their Wizard pools in Graph", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd:N7dTFxpjXGn4ddq8&view=graph",
  );
  const entry = graphEntry(page);
  const picker = await openQuick(page);
  await picker.getByRole("textbox").fill("class feats");
  const providers = picker.getByRole("region", { name: "Offered by" });
  await expect(
    providers.getByRole("button", { name: / class feats Offers at level 2$/ }),
  ).toHaveCount(7);
  await expect(
    providers.getByRole("button", { name: / class feats Through / }),
  ).toHaveCount(14);
  await showGraphRoute(page, "Wizard class feats · Through Basic Arcana");
  await followGraphRoute(entry, "Wizard class feats");
  await expect(
    entry.getByRole("link", { name: "Basic Arcana", exact: true }),
  ).toBeVisible();
  await expect(entry.getByRole("radio", { name: "Up to" })).toBeChecked();
  await entry
    .getByRole("button", {
      name: "Compare Advanced Arcana and Wizard class feats · 62 options",
    })
    .click();
  const pools = page
    .locator("[data-graph-node]")
    .filter({ hasText: "Wizard class feats" });
  await expect(pools).toHaveCount(2);
  await expect(pools.filter({ hasText: "Up to level 2" })).toHaveCount(1);
  await expect(pools.filter({ hasText: /\d+ options/ })).toHaveCount(0);
  await showGraphRoute(page, "Basic Arcana · Up to level 2");
  await followGraphRoute(entry, "Basic Arcana");
  await expect(
    entry.getByRole("link", { name: "Wizard Dedication", exact: true }),
  ).toBeVisible();
});

test("counts the same declared options it draws and opens, retaining both conditions", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=" + FRIGHTENED + "&view=graph");
  const picker = await openQuick(page);
  const grants = picker.getByRole("region", { name: "Declared grants" });
  await expect(grants.getByRole("heading")).toHaveText(/Declared grants\s*7 available/);
  await expect(grants.locator(".progression-graph__next")).toHaveCount(7);
  await drawGraph(page, "Effect: Blood Wake");
  await expect(
    graphConnection(page, /^Effect: Blood Wake declares a grant · Frightened$/),
  ).toHaveCount(1);
  const details = await inspectGraphRoute(page, "Effect: Blood Wake");
  for (const condition of ["Failure", "Critical Failure"]) {
    await expect(
      details.getByText("Granted if you choose " + condition, { exact: true }),
    ).toBeVisible();
  }
});

test("counts identical declarations once per source without duplicating the rule link", async ({
  page,
}) => {
  const path = "/characters/progression?record=conditionitems:lDVqvLKA6eF3Df60&view=";
  await page.goto(path + "list");
  const list = page.locator(".progression-list-reading");
  await expect(
    list.getByText("Grant rule (4 declarations)", { exact: true }),
  ).toHaveCount(3);
  await page.goto(
    "/characters/progression?record=classfeatures:RI2UHuUZd3TC1OE8&view=list",
  );
  const outgoing = list
    .locator(".record-progression__access-offerings > li")
    .filter({ hasText: "4 declarations" });
  await expect(outgoing.getByRole("link", { name: "Read rule" })).toBeVisible();
  await expect(outgoing).toHaveText("Grant rule (4 declarations) Read rule", {
    useInnerText: true,
  });
  await page.goto(path + "graph");
  const picker = await openQuick(page);
  const grants = await openPickerSection(picker, "Declared grants");
  await expect(grants.getByRole("heading")).toHaveAccessibleName(
    "Declared grants 10 available",
  );
  await grants.getByRole("link", { name: "Preview Curse of Engulfing Flames" }).click();
  const details = page.getByRole("region", { name: "Connection rule" });
  await expect(details.getByText("4 declarations", { exact: true })).toBeVisible();
  await expect(
    details.getByRole("link", { name: "Read requirements rule" }),
  ).toHaveCount(1);
});

test("shows one fallback reading for different unresolved declarations with the same source", async ({
  page,
}) => {
  const path = "/characters/progression?record=feat-effects:VTJ8D23sOIfApEt3&view=";
  await page.goto(path + "list");
  const list = page.locator(".progression-list-reading");
  for (const label of ["Enfeebled", "Stupefied"]) {
    const row = list.locator(".record-progression__relation").filter({
      has: page.getByRole("link", { name: label, exact: true }),
    });
    await expect(row.getByRole("link", { name: "Read rule", exact: true })).toHaveCount(
      1,
    );
    await expect(row).toContainText("2 declarations");
  }
  await page.goto(path + "graph");
  const picker = await openQuick(page);
  await picker.getByRole("link", { name: "Preview Enfeebled" }).click();
  const details = page.getByRole("region", { name: "Connection rule" });
  await expect(details.getByText("2 declarations", { exact: true })).toBeVisible();
  await expect(
    details.getByRole("link", { name: "Read requirements rule" }),
  ).toHaveCount(1);
});

test("waits for later declared choices before counting providers and keeps true grants separate", async ({
  page,
}) => {
  const gate = Promise.withResolvers<void>();
  // Keep the compact provider rows long enough to need the section outline.
  await page.setViewportSize({ width: 1440, height: 720 });
  let rest: ProgressionView | undefined;
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (
      record_key !== RISKY_SURGERY ||
      read.kind !== "graph" ||
      read.direction !== "incoming" ||
      read.scope !== "declared_grants"
    )
      return route.continue();
    if (read.offset === 0) {
      const response = await route.fetch();
      const view: ProgressionView = await response.json();
      if (view.result.kind !== "graph") throw new Error("Expected a scoped graph read");
      const { page: first } = view.result;
      const offers = first.links.filter((link) => link.route.kind === "offer");
      rest = {
        ...view,
        result: { ...view.result, offset: 72, page: { ...first, links: offers } },
      };
      first.links = first.links.filter((link) => link.route.kind !== "offer");
      first.next_offset = 72;
      return route.fulfill({ response, json: view });
    }
    await gate.promise;
    return route.fulfill({
      json: rest,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
    });
  });
  await page.goto("/characters/progression?record=" + RISKY_SURGERY + "&view=list");
  const list = page.locator(".progression-list-reading");
  const providers = list.getByRole("region", { name: /^Available through/ });
  const outline = page.getByRole("navigation", { name: "On this page" });
  const jump = outline.getByRole("button", { name: "Available through", exact: true });
  try {
    await expect(
      providers.getByRole("link", { name: "Skill feats", exact: true }),
    ).toBeVisible();
    await expect(list.getByText("Barber", { exact: true })).toBeVisible();
    await expect(jump).toBeVisible();
    await expect(jump).not.toHaveAttribute("aria-description");
  } finally {
    gate.resolve();
  }
  await expect(jump).toHaveAccessibleDescription("5");
  await expect(
    providers.getByRole("link", { name: "Corpse Stitcher", exact: true }),
  ).toBeVisible();
  await expect(providers).toContainText("Granted if you choose Risky Surgery");
  await expect(
    outline.getByRole("button", { name: "Granted by", exact: true }),
  ).toHaveAccessibleDescription("3");
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const graph = await openQuick(page);
  const access = await openPickerSection(graph, "Offered by");
  await expect(access).toContainText("Corpse Stitcher");
  const grants = await openPickerSection(graph, "Declared grants");
  await expect(grants).toContainText("Barber");
  await expect(grants).not.toContainText("Corpse Stitcher");
  await access.getByRole("link", { name: "Preview Corpse Stitcher" }).click();
  await expect(page.getByRole("region", { name: "Connection rule" })).toContainText(
    "Granted if you choose Risky Surgery",
  );
});

test("keeps the member exception with its archetype offer in both views", async ({
  page,
}) => {
  const path = "/characters/progression?record=" + SENSE_THE_UNSEEN + "&view=";
  const pool = "Chelaxian Scion archetype feats";
  await page.goto(path + "list");
  const row = page
    .locator(".progression-list-reading")
    .getByRole("region", { name: "Available through", exact: true })
    .getByText(pool, { exact: true })
    .locator("xpath=ancestor::li[1]");
  await expect(row).toContainText("Offered at level 14");
  await expect(row).toContainText("Charthagnion");
  await page.goto(path + "graph");
  const access = await openPickerSection(await openQuick(page), "Offered by");
  await expect(
    access.getByRole("button", { name: pool + " Offers at level 14" }),
  ).toBeVisible();
  await access.getByRole("button", { name: "Preview " + pool }).click();
  const rule = page.getByRole("region", { name: "Connection rule" });
  await expect(rule).toContainText("Offers at level 14");
  await expect(rule).toContainText("Charthagnion");
});

test("keeps separate source declarations under the same neighbor in both directions", async ({
  page,
}) => {
  for (const [key, title] of [
    ["backgrounds:FlXu29r5C4CborZv", "Assurance"],
    ["feats-srd:W6Gl9ePmItfDHji0", "Friend of Greensteeples"],
  ]) {
    await page.goto("/characters/progression?record=" + key + "&view=list");
    const row = page
      .locator(".progression-list-reading li.record-progression__relation")
      .filter({
        has: page.getByRole("link", { name: new RegExp("^" + title + "( ·|$)") }),
      });
    await expect(row).toHaveCount(1);
    const declarations = row.locator(".record-progression__access-offerings > li");
    await expect(declarations).toHaveCount(2);
    await expect(declarations.filter({ hasText: "Grant rule" })).toContainText(
      "Deception or Society",
    );
    await expect(declarations.filter({ hasText: "Listed item" })).not.toContainText(
      "Deception",
    );
  }
});

test("links the general companion directory separately from a specific horse requirement", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd:KGskOgyMJVlpNtua&view=list",
  );
  await page
    .getByRole("link", { name: "horse animal companion", exact: true })
    .first()
    .click();
  await expect(
    page.getByText(/No verified way to meet this specific requirement/),
  ).toBeVisible();
  await expect(
    page
      .getByRole("region", { name: "Required by" })
      .locator("li.record-progression__relation"),
  ).toHaveCount(3);
  await page.getByRole("link", { name: "General animal companion options" }).click();
  await expect(
    page.getByRole("heading", { name: /^An animal companion$/i }),
  ).toBeVisible();
});

test("opens ancestry and class context in the existing drawer at the same row text size", async ({
  page,
}) => {
  await page.goto("/records/feats-srd:N7dTFxpjXGn4ddq8");
  await page.getByRole("button", { name: "Progression", exact: true }).click();
  await page.getByRole("link", { name: "a familiar", exact: true }).first().click();
  const origin = page.url();

  for (const [name, key, feat] of [
    ["Sprite", "ancestries:TRqoeYfGAFjQbviF", "Corgi Mount"],
    ["Lizardfolk", "ancestries:HWEgF7Gmoq55VhTL", "Crocodile's Twin"],
    ["Alchemist", "classes:XwfcJuskrhI9GIjX", "Alchemical Familiar"],
  ]) {
    const row = page
      .locator(".progression-list-reading li.record-progression__relation")
      .filter({
        has: page.getByRole("link", { name: new RegExp("^" + feat + "( ·|$)") }),
      });
    const owner = row.getByRole("link", { name: "Read " + name, exact: true });
    const title = row.getByRole("link", { name: new RegExp("^" + feat + "( ·|$)") });
    const fontSize = await title.evaluate(
      (element) => getComputedStyle(element).fontSize,
    );
    await expect(owner).toHaveAttribute("href", recordHref(key));
    await expect(row.getByRole("link", { name, exact: true })).toHaveCSS(
      "font-size",
      fontSize,
    );
    await expect(row.getByText("Level 1", { exact: true })).toHaveCSS(
      "font-size",
      fontSize,
    );
    await owner.click();
    const drawer = page.getByRole("dialog", { name, exact: true });
    await expect(drawer.getByRole("heading", { name, exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();
    await expect(owner).toBeFocused();
    await expect(page).toHaveURL(origin);
  }
});

test("keeps the Iruxi fangs choice visible when following the requirement in reverse", async ({
  page,
}) => {
  const envenomFangs = "feats-srd:IY86Kvopp4ACuQsw";
  const iruxiArmaments = "feats-srd:VatkAzfBYjA6z6OP";
  await page.goto(`/records/${envenomFangs}`);
  const read = page.locator(".record-reference__prerequisites");
  const source = read.getByRole("link", { name: "Iruxi Armaments", exact: true });
  await expect(source).toHaveAttribute("href", recordHref(iruxiArmaments));
  await expect(read).toContainText("Iruxi Armaments (Fangs)");
  await source.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Iruxi Armaments", exact: true });
  await expect(drawer).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();

  await page.goto(
    `/records/${iruxiArmaments}?record_view=explore&record_tab=progression`,
  );
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  const reverse = explore.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Envenom Fangs", exact: true }),
  });
  await expect(reverse).toContainText("Iruxi Armaments (Fangs)");

  await explore.getByText("Graph", { exact: true }).click();
  const picker = await openQuick(page, "Iruxi Armaments");
  const add = picker.getByRole("button", { name: /^Envenom Fangs/ });
  await expect(add).toContainText("Also adds Iruxi Armaments (Fangs)");
  await add.press("Enter");
  await expect(add).toBeHidden();
  await closeQuick(picker);
  const canvas = page.locator(".progression-graph__viewport");
  await canvas
    .getByRole("button", { name: "Iruxi Armaments (Fangs)", exact: true })
    .press("Enter");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("heading", { name: "Iruxi Armaments (Fangs)", exact: true }),
  ).toBeVisible();
  await expectExplore(page, /[?&]requirement=/);
  const panel = await connections(page);
  await expect(
    panel.getByRole("button", { name: "Details for Iruxi Armaments" }),
  ).toContainText("Referenced record");
  await followGraphRoute(inspector, "Iruxi Armaments");
  await expect(
    page.getByRole("link", { name: "Open this path in Characters" }),
  ).toHaveAttribute("href", recordHref(iruxiArmaments));
});

test("displays an explicit stance threshold and heritage exclusion as authored conditions", async ({
  page,
}) => {
  for (const [owner, text, withoutLink] of [
    [
      "feats-srd:8aYizNbZP8wyyj9y",
      "Two of the five elemental stances (Ironblood Stance, Mountain Stance, Reflective Ripple Stance, Stoked Flame Stance, and Tangled Forest Stance)",
      "Ironblood Stance",
    ],
    ["feats-srd:u7FPgOjbSOmCTSD9", "any heritage except strong oak", "Strong Oak"],
  ]) {
    await page.goto(`/records/${owner}?record_view=explore&record_tab=progression`);
    const requirements = page
      .getByRole("heading", { name: "Prerequisites", exact: true })
      .locator("..");
    await expect(requirements.getByText(text!, { exact: true })).toBeVisible();
    await expect(
      requirements.getByRole("link", { name: withoutLink, exact: true }),
    ).toHaveCount(0);
  }
});

test("embedded pivot stays visible while the full progression route loads", async ({
  page,
}) => {
  const release = Promise.withResolvers<void>();
  const started = Promise.withResolvers<void>();
  await page.route(
    /\/(?:ProgressionPage\.tsx|characters\.progression-[\w-]+\.js)(?:\?.*)?$/,
    async (route) => {
      started.resolve();
      await release.promise;
      await route.continue().catch(() => {});
    },
  );
  await page.goto(
    "/records/" + BATTLE_MEDICINE + "?record_view=explore&record_tab=progression",
  );
  await page
    .getByRole("link", { name: "Medic Dedication", exact: true })
    .first()
    .click();
  const header = page.locator(".record-workspace .progression-page__subject");
  const subject = header.getByRole("heading", { name: "Medic Dedication" });
  const full = header.getByRole("link", { name: "Open this path in Characters" });
  await expect(subject).toBeFocused();
  await expect(header.getByRole("link", { name: "Read record" })).toHaveAttribute(
    "href",
    recordHref(MEDIC),
  );
  await expect(header.getByRole("link", { name: "Archetype rules" })).toBeVisible();
  // Sample through the route commit. A settled assertion misses a one-frame
  // switch to Read or to the original Battle Medicine progression.
  const frames = await subject.evaluateHandle((heading) => {
    const reader = heading.closest(".record-workspace")!;
    const title = heading.textContent;
    const samples = { visible: 0, missed: 0 };
    function sample() {
      if (!reader.isConnected) return;
      if (heading.getClientRects().length && heading.textContent === title)
        samples.visible++;
      else samples.missed++;
      requestAnimationFrame(sample);
    }
    requestAnimationFrame(sample);
    return samples;
  });
  try {
    await full.click();
    await started.promise;
    await expect
      .poll(() => frames.evaluate((samples) => samples.visible))
      .toBeGreaterThan(1);
    await expect(subject).toBeVisible();
    await expect(full).toHaveAttribute("href", recordHref(MEDIC));
  } finally {
    release.resolve();
  }
  await expect(
    page.getByRole("heading", { name: "Medic Dedication", level: 1 }),
  ).toBeVisible();
  expect(await frames.evaluate((samples) => samples.missed)).toBe(0);
  await page.goBack();
  await expect(subject).toBeVisible();
  await expect(full).toBeFocused();
});

test("embedded subjects preserve the record, tabs, exact links and independent level choices", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  const explore = page.getByRole("region", { name: "Explore record" });
  const full = explore.getByRole("link", { name: "Open this path in Characters" });
  const header = explore.locator(".progression-page__subject");
  const origin = page.url();
  const members = await openCatalog(page, "Medic archetype feats");
  await selectFeatLevel(page, 4);
  const fourth = members.getByRole("list", { name: "Level 4", exact: true });
  const doctor = fourth.getByRole("link", { name: "Doctor's Visitation", exact: true });
  await expect(doctor).toHaveAttribute(
    "href",
    /characters\/progression\?record=feats-srd%3A1fBHZpM3Z3MQtzvi/,
  );
  await doctor.press("Enter");
  await expect(
    header.getByRole("heading", { name: "Doctor's Visitation" }),
  ).toBeFocused();
  await expect(page).toHaveURL(origin);
  await expect(full).toHaveAttribute("href", recordHref(DOCTORS_VISITATION));
  await explore.getByRole("tab", { name: "References", exact: true }).click();
  await explore.getByRole("tab", { name: "Progression", exact: true }).click();
  await expect(full).toHaveAttribute("href", recordHref(DOCTORS_VISITATION));
  await explore.getByRole("button", { name: "Back to previous progression" }).click();
  await expect(doctor).toBeFocused();
  await page.goForward();
  await expect(full).toHaveAttribute("href", recordHref(DOCTORS_VISITATION));
  await page.goBack();
  await expect(doctor).toBeFocused();
  await full.click();
  await expect(page).toHaveURL(/characters\/progression\?pool=.+&scope=/);
  await expect(doctor).toBeVisible();
  await selectFeatLevel(page, 6);
  await expect(
    members.getByRole("list", { name: "Level 6", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(doctor).toBeVisible();
  await page.goBack();
  await expect(full).toBeFocused();
  await expect(doctor).toBeVisible();
  await page.goBack();
  await expect(levelPicker(page)).toBeFocused();
  await page.goBack();
  await expect(catalogOffer(page, "Medic archetype feats")).toBeFocused();
  const training = explore.getByRole("link", {
    name: "Trained in Medicine",
    exact: true,
  });
  const href = await training.getAttribute("href");
  await training.click();
  await expect(full).toHaveAttribute("href", href!);
  await expect(header.getByRole("link", { name: "Read record" })).toHaveCount(0);
  await expect(page).toHaveURL(origin);
  await page.reload();
  await expect(full).toHaveAttribute("href", href!);
  await expect(explore.getByText(/Reopened this path/)).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.goBack();
  await expect(full).toHaveAttribute("href", recordHref(MEDIC));
  await expect(catalogOffer(page, "Medic archetype feats")).toBeVisible();
});

test("embedded Graph separates Follow, a new root and a full-page inspection", async ({
  page,
}) => {
  await page.goto(
    "/records/" +
      MEDIC +
      "?record_view=explore&record_tab=progression&record_progression_view=graph",
  );
  const origin = page.url();
  const inspector = graphEntry(page);
  const full = page.getByRole("link", { name: "Open this path in Characters" });
  const selected = inspector.getByRole("heading", {
    name: "Battle Medicine",
    exact: true,
  });
  await followGraphRoute(inspector, "Battle Medicine");
  await expect(selected).toBeFocused();
  await expect(full).toHaveAttribute("href", recordHref(BATTLE_MEDICINE));
  await expect(inspector.getByRole("link", { name: "Read record" })).toHaveAttribute(
    "href",
    recordHref(BATTLE_MEDICINE),
  );
  const explore = await exploreLink(page);
  await expect(explore).toHaveAttribute("href", /view=graph/);
  await explore.click();
  // The menu closes immediately. Its persistent opener goes away when the new subject commits.
  await expect(exploreOpener(page)).toHaveCount(0);
  await expect(selected).toBeVisible();
  await expect(full).toHaveAttribute("href", recordHref(BATTLE_MEDICINE));
  await expect(page).toHaveURL(origin);
  await page.goBack();
  await expect(exploreOpener(page)).toBeFocused();
  await expect(full).toHaveAttribute("href", recordHref(BATTLE_MEDICINE));
  await expect(selected).toBeVisible();
  await full.click();
  await expect(page).toHaveURL(/characters\/progression.*view=graph/);
  await expect(page).toHaveURL(recordHref(BATTLE_MEDICINE));
  await expect(selected).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(origin);
  await expect(selected).toBeVisible();
  await page.goBack();
  await expect(
    inspector.getByRole("heading", { name: "Medic Dedication", exact: true }),
  ).toBeVisible();
});

test("embedded tab keeps the current panel through slow, cancelled and failed overview reads", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=outgoing");
  const explore = page.getByRole("region", { name: "Explore record" });
  const active = explore.getByRole("tab", { name: "References", exact: true });
  const target = explore.getByRole("tab", { name: "Progression", exact: true });
  const gate = Promise.withResolvers<void>();
  const started = Promise.withResolvers<void>();
  let count = 0;
  await page.route("**/api/records/progression", async (route) => {
    const body = route.request().postDataJSON();
    if (body.read.kind !== "overview" || ++count > 2) return route.continue();
    started.resolve();
    await gate.promise;
    await route.fulfill({
      status: 500,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { message: "Unavailable" },
    });
  });
  try {
    await expect(active).toHaveAttribute("aria-selected", "true");
    await target.click();
    await started.promise;
    await expect(active).toHaveAttribute("aria-selected", "true");
    await expect(explore.getByText("Loading progression…")).toBeHidden();
    await expect(explore.getByText("Loading progression…")).toBeVisible();
    await active.click();
    await expect(explore.getByText("Loading progression…")).toBeHidden();
    gate.resolve();
    await expect.poll(() => count).toBe(1);
    await target.click();
    await expect(explore.getByRole("alert")).toContainText(
      "Unable to load progression",
    );
    await expect(active).toHaveAttribute("aria-selected", "true");
    await explore.getByRole("button", { name: "Retry", exact: true }).click();
    await expect(catalogOffer(page, "Medic archetype feats")).toBeVisible();
  } finally {
    gate.resolve();
  }
});

test("returns to the independent prerequisite inside an expanded class offer", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classes:8zn3cD6GSmoo1LW4&view=list");
  const feats = await openCatalog(page, "Fighter class feats");
  await selectFeatLevel(page, 8);
  const offer = feats
    .getByRole("list", { name: "Level 8", exact: true })
    .locator(":scope > li")
    .filter({
      has: page.getByRole("link", { name: "Resounding Bravery", exact: true }),
    });
  await expect(offer.getByRole("link", { name: "Bravery at level 3" })).toBeVisible();
  await expect(offer.getByText("Also requires", { exact: true })).toHaveCount(0);
  const prerequisite = offer.getByRole("link", { name: "Bravery", exact: true });
  const bravery = page
    .locator(".progression-page__subject")
    .getByRole("heading", { name: "Bravery", exact: true });
  await offer.locator("details").evaluate((details) => {
    const summary = details.querySelector("summary");
    const link = details.querySelector("a");
    if (!summary || !link) throw new Error("Missing prerequisite disclosure");
    summary.click();
    link.click();
  });
  await expect(bravery).toBeVisible();
  await page.goBack();
  await expect(prerequisite).toBeVisible();

  const summary = offer.locator("summary");
  await summary.press("Enter");
  await expect(prerequisite).toBeHidden();
  await summary.press("Enter");
  await prerequisite.press("Enter");
  await expect(bravery).toBeVisible();
  await page.goBack();
  await expect(prerequisite).toBeVisible();
  await expect(prerequisite).toBeFocused();
});

test("embedded Fighter hands off displayed pages while another level is pending", async ({
  page,
}) => {
  await page.goto(
    "/records/classes:8zn3cD6GSmoo1LW4?record_view=explore&record_tab=progression",
  );
  await expect(page.getByRole("link", { name: "Full class rules" })).toBeVisible();
  await expect(
    page
      .locator(".progression-page__subject")
      .getByRole("link", { name: "Class rules" }),
  ).toHaveCount(0);
  const feats = await openCatalog(page, "Fighter class feats");
  const rows = feats.locator("ul.record-progression__relations > li");
  await expect(feats.getByRole("button", { name: /^More feats/ })).toHaveCount(0);
  await expect(rows).toHaveCount(117);
  const { pending, release } = await holdLevelEdit(page, 20);
  try {
    await requestFeatLevel(page, 20);
    await pending;
    await page.getByRole("link", { name: "Open this path in Characters" }).click();
    await expect(page).toHaveURL(/characters\/progression/);
    await expect(rows).toHaveCount(117);
    await page.goBack();
    await expect(
      page.getByRole("link", { name: "Open this path in Characters" }),
    ).toBeVisible();
    await expect(rows).toHaveCount(117);
  } finally {
    release();
  }
});

test("embedded level selection cancels an unfinished subject change", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  const explore = page.getByRole("region", { name: "Explore record" });
  const members = await openCatalog(page, "Medic archetype feats");
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    if (route.request().postDataJSON().record_key === DOCTORS_VISITATION)
      await release.promise;
    await route.continue().catch(() => {});
  });
  try {
    await explore
      .getByRole("link", { name: "Doctor's Visitation", exact: true })
      .click();
    const pending = explore.getByText("Opening Doctor's Visitation…");
    await expect(pending).toBeVisible();
    await selectFeatLevel(page, 6);
    await expect(pending).toBeHidden();
    const late = page.waitForResponse(
      (response) =>
        response.url().endsWith("/api/records/progression") &&
        response.request().postDataJSON().record_key === DOCTORS_VISITATION,
    );
    release.resolve();
    await late;
    await expect(
      members.getByRole("list", { name: "Level 6", exact: true }),
    ).toBeVisible();
    await expect(
      explore.getByRole("link", { name: "Open this path in Characters" }),
    ).toHaveAttribute("href", /[?&]pool=.+&scope=/);
  } finally {
    release.resolve();
  }
});

for (const host of ["standalone", "embedded"]) {
  test(`compact Progression actions stay aligned while Graph loads in ${host}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const embedded = host === "embedded";
    await page.goto(
      embedded
        ? `/records/${BATTLE_MEDICINE}?record_view=explore&record_tab=progression`
        : `/characters/progression?record=${BATTLE_MEDICINE}&view=list`,
    );
    const view = page.getByRole("radiogroup", { name: "Progression view" });
    const actions = page.getByRole("group", { name: "Subject actions" });
    const jump = actions.getByRole("button", { name: "On this page" });
    const copy = actions.getByRole("button", { name: "Copy progression link" });
    const first = page.getByRole("heading", { name: "Prerequisites", exact: true });
    await expect(jump).toBeInViewport({ ratio: 1 });
    await jump.hover();
    const hint = page.getByRole("tooltip", { name: "On this page" });
    await expect(hint).toBeVisible();
    await jump.click();
    await expect(hint).toBeHidden();
    await expect(jump).toHaveAttribute("aria-expanded", "true");
    await page.keyboard.press("Escape");
    await expect(jump).toHaveAttribute("aria-expanded", "false");
    await expect(jump).toBeFocused();
    if (embedded) {
      for (const name of ["Referenced by", "Similar"]) {
        await expect(page.getByRole("tab", { name, exact: true })).toBeInViewport({
          ratio: 1,
        });
      }
    }
    const top = async (control: Locator) => (await control.boundingBox())!.y;
    expect(await top(jump)).toBe(await top(copy));
    expect(Math.abs((await top(view)) - (await top(jump)))).toBeLessThan(4);
    const before = await top(first);
    const release = Promise.withResolvers<void>();
    await page.route("**/api/records/progression", async (route) => {
      if (route.request().postDataJSON().read.kind === "graph_root")
        await release.promise;
      await route.continue().catch(() => {});
    });
    try {
      await view.getByRole("radio", { name: "List" }).press("ArrowRight");
      const cancel = page.getByRole("button", { name: "Cancel opening graph" });
      await expect(cancel).toBeVisible();
      expect(await top(first)).toBe(before);
      await cancel.click();
      await expect(cancel).toBeHidden();
      expect(await top(first)).toBe(before);
    } finally {
      release.resolve();
    }

    await page.setViewportSize({ width: 320, height: 844 });
    if (embedded) {
      const tabs = page.getByRole("tab");
      await expect(tabs.first()).toBeVisible();
      for (const tab of await tabs.all()) {
        await expect(tab).toBeInViewport({ ratio: 1 });
      }
    }
    await jump.click();
    await page.getByRole("button", { name: "Granted by", exact: true }).click();
    await expect(
      page.getByRole("heading", { name: "Granted by", exact: true }),
    ).toBeFocused();
  });
}

test("a focused Explore outline stays reachable when it becomes a compact menu", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(
    "/records/" + BATTLE_MEDICINE + "?record_view=explore&record_tab=progression",
  );
  const outline = page.getByRole("navigation", { name: "On this page" });
  const section = (name: string) => outline.getByRole("button", { name, exact: true });
  await section("Required by").press("Enter");
  await expect(
    page.getByRole("heading", { name: "Required by", exact: true }),
  ).toBeFocused();
  await section("Granted by").focus();
  await page.setViewportSize({ width: 390, height: 844 });
  const trigger = section("On this page");
  await expect(trigger).toBeFocused();
  await expect(trigger).toBeInViewport({ ratio: 1 });
  await page.keyboard.press("Enter");
  await expect(section("Prerequisites")).toBeInViewport({ ratio: 1 });
  await section("Granted by").press("Enter");
  await expect(
    page.getByRole("heading", { name: "Granted by", exact: true }),
  ).toBeFocused();
});

test("embedded compact outline stays stable across the reader height threshold", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 720 });
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=progression");
  const explore = page.getByRole("region", { name: "Explore record" });
  await openCatalog(page, "Medic archetype feats");
  await expect(
    explore.getByRole("link", { name: "Resuscitate", exact: true }),
  ).toBeVisible();
  const list = explore.locator(".progression-list-reading");
  const height = await list.evaluate((node) => node.offsetHeight);
  await page.setViewportSize({ width: 390, height: height - 32 });
  await explore.getByRole("button", { name: "On this page" }).click();
  await page.getByRole("button", { name: "Options", exact: true }).click();
  await expect(
    explore.getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
});

test("Read cancels an embedded pending tab even when returning to the same visit", async ({
  page,
}) => {
  await page.goto("/records/" + MEDIC + "?record_view=explore&record_tab=outgoing");
  const explore = page.getByRole("region", { name: "Explore record" });
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    await release.promise;
    await route.continue().catch(() => {});
  });
  try {
    await explore.getByRole("tab", { name: "Progression", exact: true }).click();
    const pending = explore.getByText("Loading progression…");
    await expect(pending).toBeVisible();
    await page.getByRole("button", { name: "Read document", exact: true }).click();
    await expect(explore).toBeHidden();
    release.resolve();
    await page.goBack();
    await expect(
      explore.getByRole("tab", { name: "References", exact: true }),
    ).toHaveAttribute("aria-selected", "true");
    await expect(pending).toBeHidden();
    await explore.getByRole("tab", { name: "Progression", exact: true }).click();
    await expect(
      explore.getByRole("link", { name: "Resuscitate", exact: true }),
    ).toBeVisible();
  } finally {
    release.resolve();
  }
});

test("routes wheel input to the reader or the fullscreen camera and honors the next scroll preference", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1100, height: 580 });
  await page.goto(
    `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const canvas = page.locator(".progression-graph__viewport:visible");
  const root = graphCard(page, "Werecreature Dedication");
  await root.hover();
  const before = await graphCamera(canvas);
  const y = async () => (await canvas.boundingBox())!.y;
  const start = await y();
  await page.mouse.wheel(0, 80);
  await expect.poll(y).toBeLessThan(start);
  expect(await graphCamera(canvas)).toEqual(before);
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await page.setViewportSize({ width: 1440, height: 860 });
  await button("Open fullscreen graph").click();
  await root.hover();
  const full = await graphCamera(canvas);
  const top = await y();
  await page.mouse.wheel(32, -60);
  await expect
    .poll(() => graphCamera(canvas))
    .toEqual({ ...full, x: full.x - 32, y: full.y + 60 });
  expect(await y()).toBe(top);
  await button("Graph controls and shortcuts").click();
  const help = page.getByRole("dialog", { name: "Graph controls and shortcuts" });
  await help.getByRole("radio", { name: /Mouse/ }).check();
  await page.keyboard.press("Escape");
  await expect(help).toBeHidden();
  await expect(button("Graph controls and shortcuts")).toBeFocused();
  const bounds = (await canvas.boundingBox())!;
  const from = await graphCamera(canvas);
  await page.mouse.move(bounds.x + 70, bounds.y + 86);
  await page.mouse.wheel(0, -60);
  await expect
    .poll(async () => (await graphCamera(canvas)).zoom)
    .toBeGreaterThan(from.zoom);
  const zoomed = await graphCamera(canvas);
  expect((70 - zoomed.x) / zoomed.zoom).toBeCloseTo((70 - from.x) / from.zoom, 0);
  expect((86 - zoomed.y) / zoomed.zoom).toBeCloseTo((86 - from.y) / from.zoom, 0);
  await button("Find in graph").click();
  const input = page.getByRole("textbox", { name: "Find drawn cards" });
  await input.fill("werecreature");
  await input.press("Shift+Tab");
  await expect(button("Graph controls and shortcuts")).toBeFocused();
  const hint = page.getByRole("tooltip", { name: "Graph controls and shortcuts" });
  await expect(hint).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(hint).toBeHidden();
  await expect(input).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(input).toBeHidden();
  await expect.poll(() => graphCamera(canvas)).toEqual(zoomed);
  await expect(button("Previous view")).toBeDisabled();
});

test("one finger scrolls the reader and two fingers pinch the embedded graph", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    hasTouch: true,
    isMobile: true,
    viewport: { width: 390, height: 650 },
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    await page.goto(
      `/records/${WERECREATURE}?record_view=explore&record_tab=progression&record_progression_view=graph`,
    );
    const canvas = page.locator(".progression-graph__viewport");
    await expect(graphCard(page, "Werecreature Dedication")).toBeVisible();
    await canvas.evaluate((el) => el.scrollIntoView({ block: "center" }));
    const bounds = (await canvas.boundingBox())!;
    const x = bounds.x + bounds.width / 2,
      y = bounds.y + bounds.height / 2;
    const session = await context.newCDPSession(page);
    const send = (
      type: "touchStart" | "touchMove" | "touchEnd",
      ...touchPoints: { x: number; y: number }[]
    ) => session.send("Input.dispatchTouchEvent", { type, touchPoints });
    const start = await graphCamera(canvas);
    await send("touchStart", { x: x - 32, y }, { x: x + 32, y });
    await send("touchMove", { x: x - 39, y }, { x: x + 39, y });
    await send("touchMove", { x: x - 50, y }, { x: x + 50, y });
    await send("touchEnd");
    await expect
      .poll(async () => (await graphCamera(canvas)).zoom)
      .toBeGreaterThan(start.zoom);
    const zoomed = await graphCamera(canvas);
    expect((await canvas.boundingBox())!.y).toBe(bounds.y);
    await send("touchStart", { x, y });
    for (let i = 1; i <= 6; i++) await send("touchMove", { x, y: y - 14 * i });
    await send("touchEnd");
    await expect
      .poll(async () => (await canvas.boundingBox())!.y)
      .toBeLessThan(bounds.y - 20);
    expect(await graphCamera(canvas)).toEqual(zoomed);
  } finally {
    await context.close();
  }
});

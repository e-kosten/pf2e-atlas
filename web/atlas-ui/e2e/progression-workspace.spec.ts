import {
  closePicker,
  closeQuick,
  connections,
  detailsPanel,
  drawGraph,
  followPeer,
  graphCard,
  graphCamera,
  openQuick,
  quickEntry,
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
import { expect, test, type Page } from "@playwright/test";
import type {
  ProgressionGraphPageView,
  ProgressionView,
  ProgressionSubjectResponse,
  RecordDetailRequest,
} from "../src/generated/atlas";
import { atlasPalettes } from "../src/shared/theme/themeDefinitions";
import { cssRgb } from "./renderedContrast";

async function simulateLaterMedicinePage(page: Page) {
  const continuations = new Map<string, ProgressionGraphPageView>();
  await page.route("**/api/progression/subject", async (route) => {
    const { key, read, artifact_generation, visit_scope } = route
      .request()
      .postDataJSON();
    const visit = JSON.stringify([key, artifact_generation, visit_scope]);
    if (!key.includes('"name":"Medicine"') || !key.includes('"minimum":"trained"'))
      return route.fallback();
    if (read.kind === "overview") {
      const response = await route.fetch();
      const view: ProgressionSubjectResponse = await response.json();
      if (view.result.kind !== "overview")
        throw new Error("Expected a subject overview");
      const outgoing = view.result.outgoing;
      if (
        !outgoing.dependents
          .slice(12)
          .some(
            ({ navigation }) => navigation.record_key === "feats-srd:qOGD3K8VlQAAjsWy",
          )
      )
        throw new Error(
          "Expected Intensified Element Stance on the later Medicine page",
        );
      continuations.set(visit, {
        links: [],
        dependents: outgoing.dependents.slice(12),
      });
      outgoing.dependents = outgoing.dependents.slice(0, 12);
      outgoing.next_offset = 100;
      return route.fulfill({ response, json: view });
    }
    if (
      read.kind === "connections" &&
      read.direction === "outgoing" &&
      read.offset === 100
    ) {
      const continuation = continuations.get(visit);
      if (!continuation)
        throw new Error("Expected an overview before its continuation");
      return route.fulfill({
        json: {
          artifact_generation,
          visit_scope,
          key,
          result: { ...read, page: continuation },
        },
        headers: {
          "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
        },
      });
    }
    return route.fallback();
  });
}

test("stacks skill directions with outline jumps and one link per read destination", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Expert in Deception", exact: true }).click();
  const available = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const leads = page.getByRole("region", { name: "Required by", exact: true });
  const [previous, next, incoming, outgoing] = await Promise.all([
    page.getByRole("region", { name: "Previous rank", exact: true }).boundingBox(),
    page.getByRole("region", { name: "Next rank", exact: true }).boundingBox(),
    available.getByRole("listitem").first().boundingBox(),
    leads.getByRole("listitem").first().boundingBox(),
  ]);
  expect(previous?.y).toBeLessThan(next!.y);
  expect(next?.y).toBeLessThan(outgoing!.y);
  expect(outgoing?.y).toBeLessThan(incoming!.y);
  expect(incoming?.x).toBeCloseTo(outgoing!.x, 1);
  const outline = page.getByRole("navigation", { name: "On this page" });
  const requiredJump = outline.getByRole("button", {
    name: "Required by",
    exact: true,
  });
  await expect(outline.getByRole("button")).toHaveText([
    "Previous rank",
    "Next rank",
    /^Required by/,
    /^Available through(?! a skill choice)/,
    /^Available through a skill choice/,
  ]);
  await requiredJump.press("Enter");
  await expect(requiredJump).toHaveAttribute("aria-current", "location");
  await expect(leads.getByRole("heading", { name: "Required by" })).toBeFocused();
  await outline.getByRole("button", { name: "Available through", exact: true }).click();
  await expect(
    available.getByRole("heading", { name: "Available through" }),
  ).toBeFocused();
  await available.getByRole("button", { name: /^Feats ·/ }).click();
  const read = available.getByRole("link", {
    name: "Read Alter Ego Dedication",
    exact: true,
  });
  await expect(
    available.getByRole("link", { name: "Read source for Alter Ego Dedication" }),
  ).toHaveCount(0);
  await read.click();
  const drawer = page.getByRole("dialog");
  await expect(
    drawer.getByText("Alter Ego Dedication", { exact: true }).first(),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(read).toBeFocused();

  await page.getByRole("link", { name: "Back to results" }).click();
  const release = [Promise.withResolvers<void>(), Promise.withResolvers<void>()];
  const offsets: number[] = [];
  await page.route("**/api/progression/subject", async (route) => {
    const { read } = route.request().postDataJSON();
    if (
      read.kind === "connections" &&
      read.direction === "incoming" &&
      read.offset > 0
    ) {
      offsets.push(read.offset);
      await release[offsets.length - 1]?.promise;
    }
    await route.continue().catch(() => {});
  });
  try {
    await page.getByRole("link", { name: "Trained in Nature", exact: true }).click();
    const broad = page.getByRole("region", {
      name: "Available through a skill choice",
      exact: true,
    });
    const natureRows = available
      .or(broad)
      .getByRole("listitem")
      .filter({ has: page.getByRole("link") });
    for (const name of [/^Feats$/, /^Class features$/, /^Backgrounds$/])
      await available.getByRole("button", { name, expanded: false }).click();
    await expect(natureRows).toHaveCount(100);
    const draconic = available
      .getByRole("listitem")
      .filter({ hasText: "Bloodline: Draconic" });
    await expect(draconic).toHaveCount(1);
    await expect(draconic).toContainText("Primal Dragon");
    await expect(draconic).toContainText("Adamantine Dragon");
    await expect.poll(() => offsets).toEqual([100]);
    await expect(
      outline.getByRole("button", { name: "Available through", exact: true }),
    ).not.toHaveAttribute("aria-description");
    release[0].resolve();
    await broad.getByRole("button", { name: /^Feats$/, expanded: false }).click();
    await expect(natureRows).toHaveCount(200);
    await expect.poll(() => offsets).toEqual([100, 200]);
    release[1].resolve();
    await broad.getByRole("button", { name: /^Heritages ·/, expanded: false }).click();
    for (const name of [
      "Choose a deity",
      "Choose a bloodline",
      "Choose an eidolon",
      "Choose a patron",
      "Choose a mystery",
      "Choose a racket",
      "Choose a spellcasting archetype",
    ])
      await expect(available.getByRole("link", { name, exact: true })).toHaveAttribute(
        "href",
        /[?&]choice=[^&]+&scope=[^&]+$/,
      );
    await expect(natureRows).toHaveCount(276);
    await expect(
      outline.getByRole("button", { name: "Available through", exact: true }),
    ).toHaveAttribute("aria-description", "101");
    await expect(
      outline.getByRole("button", {
        name: "Available through a skill choice",
        exact: true,
      }),
    ).toHaveAttribute("aria-description", "175");
    expect(offsets).toEqual([100, 200]);
    await expect(draconic).toHaveCount(1);
    const providerLinks = await natureRows.evaluateAll((rows) =>
      rows.map((row) => row.querySelector("a")?.href),
    );
    expect(new Set(providerLinks).size).toBe(providerLinks.length);
    for (const name of [
      "Officer's Education",
      "Gruhastha - Moderate Boon",
      "Initiate Benefit (Tome)",
    ]) {
      const provider = broad.getByRole("listitem").filter({ hasText: name });
      await expect(provider).toHaveCount(1);
      await expect(provider).toContainText(/first skill/i);
      await expect(provider).toContainText(/second skill/i);
    }
    await expect(leads.getByRole("listitem")).toHaveCount(39);
    await expect(
      page.getByRole("region", { name: "Next rank" }).getByRole("listitem"),
    ).toHaveCount(1);
    await expect(
      page.getByRole("button", { name: /Show more (connections|ways to get it)/ }),
    ).toHaveCount(0);
  } finally {
    for (const gate of release) gate.resolve();
  }
});

test("regrouping a completed skill keeps the focused occurrence in view", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 700 });
  const requested = Promise.withResolvers<void>();
  const held = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read } = route.request().postDataJSON();
    if (
      read.kind === "connections" &&
      read.direction === "incoming" &&
      read.offset === 200
    ) {
      requested.resolve();
      await held.promise;
    }
    await route.continue().catch(() => {});
  });
  try {
    await page.goto("/characters/progression");
    await page.getByRole("link", { name: "Trained in Nature", exact: true }).click();
    // Skill choices start on page two. Keep the feat group open so
    // the final page inserts more rows above the focused class feature.
    const choices = page.getByRole("region", {
      name: "Available through a skill choice",
      exact: true,
    });
    await choices.getByRole("button", { name: /^Feats$/, expanded: false }).click();
    const link = choices.getByRole("link", {
      name: "Initiate Benefit (Tome)",
      exact: true,
    });
    const top = () => link.evaluate((element) => element.getBoundingClientRect().top);
    await link.evaluate((element) => {
      element.scrollIntoView({ block: "end" });
      element.focus({ preventScroll: true });
    });
    await expect(link).toBeFocused();
    await requested.promise;
    const before = await top();
    held.resolve();
    const heading = page.getByRole("heading", {
      name: "Available through a skill choice",
      exact: true,
    });
    await expect(heading).toHaveAttribute("aria-description", "175");
    await expect(link).toBeFocused();
    await expect(link).toBeInViewport({ ratio: 0.95 });
    await expect
      .poll(async () => Math.abs((await top()) - before))
      .toBeLessThanOrEqual(1);
  } finally {
    held.resolve();
  }
});

test("List jumps distinguish the previous and next skill ranks in Graph", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Expert in Deception", exact: true }).click();
  const outline = page.getByRole("navigation", { name: "On this page" });
  const mode = (name: string) =>
    page.getByRole("radio", { name, exact: true }).press("Space");
  const picker = page.getByRole("dialog", {
    name: "Add connections for Expert in Deception",
  });
  const toggle = (name: string) =>
    picker.getByRole("button", { name: new RegExp("^" + name + " ") });
  await mode("Graph");
  await openQuick(page);
  await expect(toggle("Previous rank")).toHaveAttribute("aria-expanded", "false");
  await expect(toggle("Next rank")).toHaveAttribute("aria-expanded", "false");
  await closeQuick(picker);
  for (const [section, rank] of [
    ["Next rank", "Master"],
    ["Previous rank", "Trained"],
  ] as const) {
    await mode("List");
    await outline.getByRole("button", { name: section, exact: true }).click();
    await mode("Graph");
    await expect(toggle(section)).toHaveAttribute("aria-expanded", "true");
    await expect(toggle(section)).toBeFocused();
    await expect(
      picker.getByRole("region", { name: section, exact: true }),
    ).toContainText(rank + " in Deception");
    await toggle(section).click();
    await closeQuick(picker);
  }
});

test("keeps earlier relationship facts when a skill continuation adds another route kind", async ({
  page,
}) => {
  const resume = Promise.withResolvers<void>();
  let laterProvider: ProgressionGraphPageView["links"][number] | undefined;
  await page.route("**/api/progression/subject", async (route) => {
    const { artifact_generation, key, read, visit_scope } = route
      .request()
      .postDataJSON();
    if (!key.includes('"name":"Medicine"') || !key.includes('"minimum":"trained"'))
      return route.fallback();
    if (read.kind === "overview") {
      const response = await route.fetch();
      const view: ProgressionSubjectResponse = await response.json();
      if (view.result.kind !== "overview")
        throw new Error("Expected a subject overview");
      const incoming = view.result.incoming;
      const [first, second, third] = incoming.links.filter(
        ({ route }) =>
          route.kind === "effect" && route.outcome.effect.kind === "proficiency",
      );
      if (!first || !second || !third)
        throw new Error("Expected at least three Medicine grant routes");
      incoming.links = [first, second];
      incoming.next_offset = 100;
      laterProvider = {
        ...third,
        route: {
          id: third.route.id,
          kind: "declared_grant",
          label: "Declared grant",
          provider: third.neighbor.navigation!.record_key,
          target: key,
          mechanism: { kind: "declared_grant", declaration: null },
        },
      };
      return route.fulfill({ response, json: view });
    }
    if (
      read.kind === "connections" &&
      read.direction === "incoming" &&
      read.offset === 100
    ) {
      if (!laterProvider)
        throw new Error("Expected an overview before its continuation");
      await resume.promise;
      return route.fulfill({
        json: {
          artifact_generation,
          key,
          visit_scope,
          result: { ...read, page: { links: [laterProvider], dependents: [] } },
        },
        headers: {
          "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
        },
      });
    }
    return route.fallback();
  });
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Trained in Medicine", exact: true }).click();
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const expectProviders = async () => {
    for (const [label, record] of [
      ["Bones", "classfeatures:IaxmCkdsPlA52spu"],
      ["Centaur Lore", "feats-srd:tymFMTQHBXwdUoUg"],
    ] as const) {
      const link = providers.getByRole("link", { name: label, exact: true });
      await expect(link).toBeVisible();
      await expect(link).toHaveAttribute(
        "href",
        "/characters/progression?record=" + encodeURIComponent(record),
      );
    }
  };
  try {
    await expectProviders();
  } finally {
    resume.resolve();
  }
  await expect(
    page
      .getByRole("region", { name: "Granted by" })
      .getByText("Declares a grant", { exact: true }),
  ).toBeVisible();
  await expectProviders();
});

test("opens short browse directories in one step", async ({ page }) => {
  await page.goto("/characters/progression");
  const results = page.getByRole("list", { name: "Progression subjects" });
  const more = page.getByRole("button", { name: "More results" });

  await expect(
    page.getByRole("button", { name: "Skills", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    results.getByRole("link", { name: "Legendary in Thievery" }),
  ).toBeVisible();
  await expect(more).toHaveCount(0);

  const finder = page.getByRole("textbox", { name: "Find a progression subject" });
  const browse = page.getByRole("group", { name: "Browse by category" });
  await finder.fill("Medic Dedication");
  await expect(page.getByText("Choosing a category clears the search.")).toBeVisible();
  await expect(
    results.getByRole("link", { name: "Medic Dedication", exact: true }),
  ).toBeVisible();
  await browse.getByRole("button", { name: "Classes", exact: true }).click();
  await expect(finder).toHaveValue("");
  await expect(page).toHaveURL(/browse=classes/);
  await expect(page.getByText("Choosing a category clears the search.")).toBeHidden();
  await expect(
    results.getByRole("link", { name: "Fighter", exact: true }),
  ).toBeVisible();
  await expect(more).toHaveCount(0);
  await expect(results.getByText(/^Class ·/)).toHaveCount(0);

  await page.getByRole("button", { name: "Companions", exact: true }).click();
  const companions = page.getByRole("list", { name: "Companion types" });
  await expect(companions.getByRole("link")).toHaveText([
    "Familiar",
    "Animal companion",
    "Construct companion",
  ]);
  await expect(more).toHaveCount(0);
});

test("choice timing aligns with the existing List columns in both hosts", async ({
  page,
}) => {
  const psi = encodeURIComponent("feats-srd:HkbP5zbN2meRiP7w");
  for (const path of [
    "/characters/progression?record=" + psi + "&view=list",
    "/records/" + psi + "?record_view=explore&record_tab=progression",
  ]) {
    await page.setViewportSize({ width: 1008, height: 900 });
    await page.goto(path);
    const regular = page.getByText("Offered at level 6", { exact: true });
    const timing = page.getByText("Level 6 · Rank 1", { exact: true });
    await expect(regular).toBeVisible();
    await expect(timing).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await expect
      .poll(async () => {
        const [left, right] = await Promise.all([
          regular.boundingBox(),
          timing.boundingBox(),
        ]);
        return Math.abs(left!.x - right!.x);
      })
      .toBeLessThan(1);
    await page.setViewportSize({ width: 390, height: 844 });
    const choices = page.getByRole("region", { name: "Spell choices", exact: true });
    await expect(
      choices.getByRole("link", { name: "Read Imaginary Weapon", exact: true }),
    ).toBeVisible();
    expect(
      await choices.evaluate((el) => el.scrollWidth - el.clientWidth),
    ).toBeLessThanOrEqual(1);
  }

  await page.setViewportSize({ width: 1440, height: 960 });
  await page.goto(
    "/characters/progression?record=classfeatures%3AEkNT2EhbClDQJUAG&view=list",
  );
  const granted = page.getByRole("region", {
    name: "Conditional grants from",
    exact: true,
  });
  const contributed = page.getByText("Offered at level 17", { exact: true });
  await expect(contributed).toBeVisible();
  for (const level of [11, 18]) {
    const grant = granted.getByText("Level " + level, { exact: true });
    await expect(grant).toBeVisible();
    expect((await grant.boundingBox())!.x).toBeCloseTo(
      (await contributed.boundingBox())!.x,
      1,
    );
  }
});

test("Shield has one casting condition from both wordings and its old link", async ({
  page,
}) => {
  const spell = "spells-srd:TVKNbcgTee19PXZR";
  const feats = ["Barrier Shield", "Cautious Word", "Shield Spell Reinforcement"];
  const title = "Can cast Shield";
  const root = "/characters/progression";
  const condition = (qualification: "cantrip" | null) =>
    Buffer.from(
      JSON.stringify({
        kind: "casting",
        requirement: { kind: "named_spell", qualification, record_key: spell },
      }),
    ).toString("base64url");
  await page.goto(root + "?record=" + encodeURIComponent(spell));
  const required = page.getByRole("region", { name: "Required by", exact: true });
  const headings = required.getByRole("heading", { name: /^Can cast/ });
  await expect(headings).toHaveText([title]);
  const href = await headings.getByRole("link").getAttribute("href");
  expect(new URL(href!, page.url()).searchParams.get("requirement")).toBe(
    condition(null),
  );
  for (const name of feats) {
    await expect(required.getByRole("link", { name, exact: true })).toBeVisible();
  }

  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const picker = await openQuick(page, "Shield");
  await picker
    .getByRole("button", { name: "Add 3 for Required by", exact: true })
    .click();
  const nodes = page.locator("[data-graph-node]");
  for (const feat of feats)
    await expect(nodes.filter({ hasText: feat })).toHaveCount(1);
  await expect(nodes.filter({ hasText: /^Can cast/ })).toHaveText([title]);

  await page.goto(root + "?requirement=" + condition("cantrip") + "&view=list");
  await expect(page.getByRole("heading", { name: title, level: 1 })).toBeVisible();
  for (const name of feats) {
    await expect(required.getByRole("link", { name, exact: true })).toBeVisible();
  }
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  await expect(nodes.filter({ hasText: title })).toHaveCount(1);
  await page.reload();
  await expect(nodes.filter({ hasText: title })).toHaveCount(1);

  await page.goto(root);
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Can cast the Shield cantrip");
  await expect(
    page.getByRole("list", { name: "Progression subjects" }).getByRole("link", {
      name: title,
      exact: true,
    }),
  ).toBeVisible();
});

test("finds a skill rank directly and preserves the finder and the subject link", async ({
  page,
}) => {
  await page.goto("/characters");
  const characters = page.getByRole("button", { name: "Characters", exact: true });
  await characters.click();
  await page
    .getByRole("menu", { name: "Characters" })
    .getByRole("link", { name: "Progression" })
    .click();
  const input = page.getByRole("textbox", { name: "Find a progression subject" });
  await input.fill("Medicine");
  await expect(page).toHaveURL(/\?q=Medicine$/);
  const medicine = page
    .getByRole("listitem")
    .filter({ has: page.getByText("Medicine", { exact: true }) });
  await medicine.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
  const subject = page.getByRole("heading", {
    name: "Expert in Medicine",
    exact: true,
  });
  await expect(subject).toBeFocused();
  await expect(page).toHaveURL(/\/characters\/progression\?requirement=/);
  const direct = page.url();
  await page.getByRole("link", { name: "Back to results" }).click();
  const finder = page.getByRole("region", { name: "Find a progression subject" });
  await expect(finder.getByRole("textbox")).toHaveValue("Medicine");
  await page.goBack();
  await expect(subject).toBeVisible();
  await page.reload();
  await expect(subject).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(
    page.locator(".progression-graph__viewport").getByRole("button", {
      name: "Expert in Medicine",
      exact: true,
    }),
  ).toBeVisible();
  await expect(page).toHaveURL(/view=graph/);
  await page.goto(direct);
  await expect(
    page.getByRole("region", { name: "Available through", exact: true }),
  ).toBeVisible();
  const find = page.getByRole("link", { name: "Find subject", exact: true });
  await find.click();
  await expect(input).toBeFocused();
  await page.goBack();
  await expect(find).toBeFocused();
});

test("a retained browse row returns to the results it came from", async ({ page }) => {
  await page.goto("/characters/progression?browse=companions");
  const familiar = page.getByRole("link", { name: "Familiar", exact: true });
  await expect(familiar).toBeVisible();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/find", async (route) => {
    if (route.request().postDataJSON().input.kind === "search") await release.promise;
    await route.continue();
  });
  try {
    await page
      .getByRole("textbox", { name: "Find a progression subject" })
      .fill("Commander");
    await expect(page.getByText("Updating results for Commander…")).toBeVisible();
    await expect(page).toHaveURL(/\?browse=companions$/);
    await familiar.click();
    await expect(
      page.getByRole("heading", { name: "A familiar", level: 1 }),
    ).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL(/\?browse=companions$/);
    await expect(familiar).toBeFocused();
  } finally {
    release.resolve();
  }
});

test("distinguishes a spell and its qualified requirement in search", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Dispel Magic");
  const results = page.getByRole("list", { name: "Progression subjects" });
  await expect(
    results.getByRole("link", { name: "Dispel Magic", exact: true }),
  ).toHaveAttribute("href", /[?&]record=/);
  const requirement = results.getByRole("link", {
    name: "Dispel Magic in your spell repertoire",
    exact: true,
  });
  await expect(requirement).toHaveAttribute("href", /[?&]requirement=/);
  await requirement.click();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeVisible();
  await expect(
    page
      .getByRole("region", { name: "Referenced record", exact: true })
      .getByRole("link", { name: "Dispel Magic", exact: true }),
  ).toBeVisible();
  await page
    .locator(".progression-page__subject")
    .getByRole("link", { name: "Read record", exact: true })
    .click();
  await expect(page.getByRole("dialog", { name: "Dispel Magic" })).toBeVisible();
});

test("Back restores the finder visit and the exact result that opened a subject", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  const finder = page.getByRole("textbox", { name: "Find a progression subject" });
  const results = page.getByRole("list", { name: "Progression subjects" });
  await finder.fill("Dispel Magic");
  const requirement = results.getByRole("link", {
    name: "Dispel Magic in your spell repertoire",
  });
  await requirement.click();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeFocused();
  await page.getByRole("link", { name: "Back to results" }).click();
  await finder.fill("Expert Medicine");
  await results.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Expert in Medicine" })).toBeFocused();
  await page.goBack();
  await expect(page).toHaveURL(/\/characters\/progression\?q=Expert\+Medicine$/);
  await expect(finder).toHaveValue("Expert Medicine");
  await expect(
    results.getByRole("link", { name: "Expert in Medicine", exact: true }),
  ).toBeFocused();
  await page.goForward();
  await expect(page.getByRole("heading", { name: "Expert in Medicine" })).toBeVisible();
  await page.goBack();
  await page.goBack();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeVisible();
  await page.goBack();
  await expect(finder).toHaveValue("Dispel Magic");
  await expect(requirement).toBeFocused();
});

test("Back from a companion restores the finder instead of Commander", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await page.getByRole("link", { name: "Commander", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Commander", level: 1 }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  const finder = page.getByRole("region", { name: "Find a progression subject" });
  const companions = finder.getByRole("button", { name: "Companions", exact: true });
  await companions.click();
  const familiar = finder.getByRole("link", { name: "Familiar", exact: true });
  await familiar.click();
  await expect(
    page.getByRole("heading", { name: "A familiar", level: 1 }),
  ).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(/\/characters\/progression\?browse=companions$/);
  await expect(companions).toHaveAttribute("aria-pressed", "true");
  await expect(familiar).toBeFocused();
  await expect(page.getByRole("heading", { name: "Commander" })).toHaveCount(0);
  await page.goForward();
  await expect(
    page.getByRole("heading", { name: "A familiar", level: 1 }),
  ).toBeVisible();
});

test("reads complete ancestry and archetype groups and jumps by heading", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Ancestries", exact: true }).click();
  const groups = page.getByRole("navigation", { name: "Jump to directory section" });
  await groups
    .getByRole("button", { name: "Versatile heritages", exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: "Versatile heritages", exact: true }),
  ).toBeFocused();
  const versatile = page.getByRole("list", {
    name: "Versatile heritages",
    exact: true,
  });
  expect(await versatile.getByRole("listitem").count()).toBeGreaterThan(12);
  await expect(page.getByRole("button", { name: /^More / })).toHaveCount(0);

  await page.getByRole("button", { name: "Archetypes", exact: true }).click();
  await groups.getByRole("button", { name: "Other archetypes", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Other archetypes", exact: true }),
  ).toBeFocused();
  const alphabet = page.getByRole("navigation", {
    name: "Jump to other archetypes by name",
  });
  await alphabet.getByRole("button", { name: "S–Z", exact: true }).click();
  await expect(page.getByRole("heading", { name: "S–Z", exact: true })).toBeFocused();
  const other = page.getByRole("list", { name: "Other archetypes S–Z", exact: true });
  expect(await other.getByRole("listitem").count()).toBeGreaterThan(12);
  await alphabet.getByRole("button", { name: "M–R", exact: true }).click();
  const first = page
    .getByRole("list", { name: "Other archetypes M–R", exact: true })
    .getByRole("listitem")
    .first();
  await expect(first).toBeInViewport({ ratio: 1 });
  await alphabet.getByRole("button", { name: "S–Z", exact: true }).click();
  const scout = other.getByRole("link", { name: "Scout", exact: true });
  await scout.focus();
  for (const [width, height] of [
    [390, 740],
    [568, 320],
    [1440, 900],
  ]) {
    await page.setViewportSize({ width, height });
    await expect(scout).toBeFocused();
    await expect
      .poll(() =>
        scout.evaluate((node) => {
          const { x, y, width, height } = node.getBoundingClientRect();
          return node.contains(
            document.elementFromPoint(x + width / 2, y + height / 2),
          );
        }),
      )
      .toBe(true);
  }
  await expect(
    page.getByRole("link", {
      name: "Read Avenger (Class Archetype) archetype rules",
      exact: true,
    }),
  ).toHaveCount(1);
  await expect(page.getByRole("button", { name: /^More / })).toHaveCount(0);
});

test("returning from archetype rules restores the opener on the Results page", async ({
  page,
  context,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await page.getByRole("link", { name: "Commander", exact: true }).click();
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  const finder = page.getByRole("region", { name: "Find a progression subject" });
  await finder.getByRole("button", { name: "Archetypes", exact: true }).click();
  const rules = finder.getByRole("link", {
    name: "Read Avenger (Class Archetype) archetype rules",
    exact: true,
  });
  await expect(page).toHaveURL(/browse=archetypes$/);
  const directory = page.url();
  await rules.focus();
  await page.keyboard.press("Enter");
  const drawer = page.getByRole("dialog");
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(directory);
  await expect
    .poll(() =>
      drawer.evaluate((node) => node.contains(node.ownerDocument.activeElement)),
    )
    .toBe(true);
  await page.keyboard.press("Escape");
  await expect(drawer).toBeHidden();
  await expect(
    page.getByRole("heading", { name: "Progression", level: 1 }),
  ).toBeVisible();
  await expect(rules).toBeFocused();
  const target = new URL((await rules.getAttribute("href"))!, directory);
  const [native] = await Promise.all([
    context.waitForEvent("page"),
    rules.click({ modifiers: ["ControlOrMeta"] }),
  ]);
  try {
    await expect(native).toHaveURL(target.href);
    await expect(page).toHaveURL(directory);
    await expect(drawer).toHaveCount(0);
  } finally {
    await native.close();
  }
});

test("keeps Results visible until a typed graph is ready", async ({ page }) => {
  await page.goto("/characters/progression");
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Medic Dedication");
  await page
    .getByRole("list", { name: "Progression subjects" })
    .getByRole("link", { name: "Medic Dedication", exact: true })
    .click();
  await page
    .getByRole("link", { name: "Trained in Medicine", exact: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { name: "Trained in Medicine" }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const graph = page.locator(".progression-graph__viewport");
  await expect(
    graph.getByRole("button", { name: "Trained in Medicine", exact: true }),
  ).toBeVisible();

  await page.evaluate(() => {
    const fontReady = document.fonts.ready;
    const held = Promise.withResolvers<FontFaceSet>();
    Object.defineProperty(document.fonts, "ready", {
      configurable: true,
      get: () => {
        document.documentElement.dataset.awaitingGraphFonts = "true";
        return held.promise;
      },
    });
    document.addEventListener(
      "release-graph-fonts",
      () => {
        Object.defineProperty(document.fonts, "ready", {
          configurable: true,
          value: fontReady,
        });
        void fontReady.then(held.resolve);
      },
      { once: true },
    );
  });
  const request = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const body = route.request().postDataJSON();
    if (body.read.kind === "overview" && body.key.includes('"minimum":"expert"')) {
      request.resolve();
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.getByRole("link", { name: "Back to results", exact: true }).click();
    const dialog = page.getByRole("region", { name: "Find a progression subject" });
    await dialog.getByRole("textbox").fill("expert medicine");
    await dialog.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
    await request.promise;
    await expect(dialog).toBeVisible();
    await expect(graph).toHaveCount(0);
    release.resolve();
    await page.waitForFunction(
      () => document.documentElement.dataset.awaitingGraphFonts === "true",
    );
    await expect(dialog).toBeVisible();
    await expect(graph).toHaveCount(0);
    await expect(
      page.getByRole("heading", { name: "Expert in Medicine", exact: true, level: 1 }),
    ).toHaveCount(0);
  } finally {
    release.resolve();
    await page.evaluate(() => document.dispatchEvent(new Event("release-graph-fonts")));
  }
  await expect(
    page.getByRole("heading", { name: "Expert in Medicine", exact: true, level: 1 }),
  ).toBeVisible();
  await expect(
    graph.getByRole("button", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
  await page.route("**/api/progression/subject", async (route) => {
    const body = route.request().postDataJSON();
    if (body.read.kind !== "overview" || !body.key.includes('"minimum":"master"'))
      return route.fallback();
    await route.fulfill({
      status: 400,
      json: { code: "invalid_request", message: "Subject could not load." },
    });
  });
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  const dialog = page.getByRole("region", { name: "Find a progression subject" });
  await dialog.getByRole("textbox").fill("master medicine");
  await dialog.getByRole("link", { name: "Master in Medicine", exact: true }).click();
  await expect(
    page
      .getByRole("alert")
      .getByText("Could not open Master in Medicine.", { exact: false }),
  ).toBeVisible();
  await expect(dialog).toBeVisible();
  await page.goBack();
  await expect(
    graph.getByRole("button", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
});

test("keeps finder text and focus while the first reference generation loads", async ({
  page,
}) => {
  const requested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/readiness", async (route) => {
    requested.resolve();
    const response = await route.fetch();
    await release.promise;
    await route.fulfill({ response });
  });
  const finder = page.getByRole("textbox", { name: "Find a progression subject" });
  try {
    await page.goto("/characters/progression", { waitUntil: "domcontentloaded" });
    await requested.promise;
    await finder.fill("Trained Medicine");
    await expect(finder).toBeFocused();
  } finally {
    release.resolve();
  }
  await expect(page).toHaveURL(/q=Trained\+Medicine$/);
  await expect(finder).toHaveValue("Trained Medicine");
  await expect(finder).toBeFocused();
  await expect(
    page.getByRole("link", { name: "Trained in Medicine", exact: true }),
  ).toBeVisible();
});

for (const { query, root, target } of [
  { query: "Medic Dedication", root: "Medic Dedication", target: "Battle Medicine" },
  { query: "Trained Medicine", root: "Trained in Medicine", target: "Battle Medicine" },
]) {
  test(`restores the standalone graph and finder after following from ${root}`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/characters/progression");
    const finder = page.getByRole("textbox", { name: "Find a progression subject" });
    await finder.fill(query);
    await expect(page).toHaveURL(
      new RegExp(
        `q=${new URLSearchParams({ q: query }).toString().slice(2).replaceAll("+", "\\+")}$`,
      ),
    );
    await page
      .getByRole("list", { name: "Progression subjects" })
      .getByRole("link", { name: root, exact: true })
      .click();
    await page.getByText("Graph", { exact: true }).click();
    const entry = page.getByRole("complementary", { name: "Selected graph entry" });
    await expect(entry.getByRole("heading", { name: root, exact: true })).toBeVisible();
    if (root === "Trained in Medicine") {
      const row = await quickEntry(page, target);
      await row.getByRole("button", { name: /^Battle Medicine\b/ }).press("Enter");
      await expect(graphCard(page, target)).toBeVisible();
    }
    const menu = await connections(page);
    const follow = menu.getByRole("button", {
      name: `Follow ${target} in graph`,
      exact: true,
    });

    const address = page.url();
    await follow.press("Enter");
    const destination = entry.getByRole("heading", { name: target, exact: true });
    await expect(destination).toBeFocused();
    await expect(page).toHaveURL(address);
    await page.goBack();
    await expect(entry.getByRole("heading", { name: root, exact: true })).toBeVisible();
    await expect(
      entry.getByRole("button", { name: "Inspect connections" }),
    ).toBeFocused();
    await page.goForward();
    await expect(destination).toBeVisible();
    await page.getByRole("link", { name: "Back to results", exact: true }).click();
    await expect(finder).toHaveValue(query);
    await page.goBack();
    await expect(destination).toBeVisible();
  });
}

test("browses exact heritage choices and opens the same relationship in both directions", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Ancestries", exact: true }).click();
  const common = page.getByRole("list", { name: "Common", exact: true });
  const dwarf = common.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Dwarf", exact: true }),
  });
  await expect(dwarf.getByText(/9 heritages/)).toBeVisible();
  await expect(dwarf.locator("details")).toHaveCount(0);
  await dwarf.getByRole("link", { name: "Dwarf", exact: true }).click();
  const heritage = page.getByRole("link", {
    name: "Ancient-Blooded Dwarf",
    exact: true,
  });
  await expect(heritage).toHaveCount(0);
  await openCatalog(page, "Dwarf heritages");
  await heritage.click();
  await expect(page.getByRole("heading", { name: "Heritage of" })).toBeVisible();
  const parent = page.getByRole("region", { name: "Heritage of", exact: true });
  await expect(parent.getByRole("link", { name: "Dwarf", exact: true })).toBeVisible();
  await expect(
    page
      .getByRole("region", { name: "Available through" })
      .getByRole("link", { name: "Dwarf heritages", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Call on Ancient Blood", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(inspector.getByRole("group", { name: "Current path" })).toContainText(
    "Through Dwarf",
  );
  const row = await quickEntry(page, "Dwarf heritages");
  await row.getByRole("button", { name: "Preview Dwarf heritages" }).click();
  await expect(
    page.getByRole("link", { name: "Explore from Dwarf heritages", exact: true }),
  ).toHaveAttribute("href", /[?&]pool=.+&scope=.+&view=graph/);
});

test("opens verified versatile heritage pools directly from the directory", async ({
  page,
}) => {
  await page.goto("/characters/progression?browse=ancestries");
  const versatile = page.getByRole("list", {
    name: "Versatile heritages",
    exact: true,
  });
  await versatile.getByRole("link", { name: "Ardande", exact: true }).click();
  await expect(page).toHaveURL(/record=heritages%3AjAX7yavR4lNKwDK8/);
  const empty = await openCatalog(page, "Geniekin feats");
  await expect(
    empty.getByText("This collection has no options in this reference.", {
      exact: true,
    }),
  ).toBeVisible();
  await expect(empty.getByRole("listitem")).toHaveCount(0);
  await page.goBack();
  await expect(catalogOffer(page, "Geniekin feats")).toBeFocused();
  const ardande = await openCatalog(page, "Ardande feats");
  const picker = levelPicker(page);
  await expect(picker).toBeVisible();
  await expect(ardande.getByRole("link", { name: /source|access rule/i })).toHaveCount(
    0,
  );
  await selectFeatLevel(page, 5);
  await expect(
    ardande.getByRole("list", { name: "Level 5", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page.locator(".progression-graph__viewport")).toBeVisible();
  await page.getByText("List", { exact: true }).click();
  await expect(
    ardande.getByRole("list", { name: "Level 5", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Back to results" }).click();
  await expect(page).toHaveURL(/\?browse=ancestries$/);
  await expect(
    versatile.getByRole("link", { name: "Ardande", exact: true }),
  ).toBeFocused();
  await versatile.getByRole("link", { name: "Hungerseed", exact: true }).click();
  await expect(catalogOffer(page, "Hungerseed feats")).toBeVisible();
  await expect(catalogOffer(page, "Oni feats")).toHaveCount(0);
});

test("opens a scheduled class feat in Progression and returns to the class", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await page.getByRole("link", { name: "Fighter", exact: true }).click();
  const table = page.getByRole("table", { name: "Advancement by level" });
  const secondLevel = table.getByRole("row").filter({
    has: page.getByRole("rowheader", { name: "2", exact: true }),
  });
  await secondLevel
    .getByRole("link", { name: "Class feat · Level 2", exact: true })
    .click();
  await expect(page).toHaveURL(/characters\/progression\?.*choice=/);
  await expect(page.getByRole("radio", { name: /Class feats/ })).toBeChecked();
  await expect(page.getByRole("radio", { name: /Dedications/ })).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Leads to options", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await expect(
    secondLevel.getByRole("link", { name: "Class feat · Level 2" }),
  ).toBeFocused();
});

test("browses Adopted Ancestry by ancestry and preserves conditional feat access", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd%3AihN8gkHSdPG9Trte&view=list",
  );
  const choice = page.getByRole("link", { name: "Choose an ancestry", exact: true });
  await expect(choice).toHaveAttribute("href", /[?&]choice=.+&scope=.+&view=list/);
  await expect(choice.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 54 options",
  );
  await expect(page.getByRole("link", { name: "Elf", exact: true })).toHaveCount(0);
  await choice.press("Enter");
  await expect(page).toHaveURL(/[?&]choice=.+&scope=.+&view=list/);
  const choices = page.getByRole("region", { name: "Options", exact: true });
  const elf = choices.getByRole("link", { name: "Elf", exact: true });
  await expect(
    choices.getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
  await expect(elf).toBeVisible();
  await expect(elf.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 50 options",
  );
  await expect(choices.getByText(/The GM decides/)).toHaveCount(1);
  await expect(choices).toContainText("common ancestry or one you have access to");
  await expect(choices.getByRole("link", { name: "Anadi", exact: true })).toBeVisible();
  await expect(
    choices.getByRole("link", { name: "Adapted Cantrip", exact: true }),
  ).toHaveCount(0);
  await expect(elf).toHaveAttribute("href", /[?&]pool=.+&scope=.+&view=list/);

  const source = page.getByRole("region", { name: "Available through", exact: true });
  await expect(source.getByText("Current path")).toBeVisible();
  await expect(
    source
      .getByRole("listitem")
      .filter({ hasText: "Current path" })
      .getByRole("link", { name: "Adopted Ancestry", exact: true }),
  ).toHaveCount(1);
  await expect(page.getByRole("radio", { name: "Graph" })).toBeEnabled();
  await page.reload();
  await expect(elf).toBeVisible();
  await expect(page.getByRole("link", { name: "View general choice" })).toHaveCount(0);
  await elf.click();
  await expect(page).toHaveURL(/[?&]pool=.+&scope=.+&view=list/);
  await expect(
    page.getByRole("heading", { name: "Elf feats", exact: true }),
  ).toBeVisible();
  const feats = catalogOptions(page);
  await expect(
    feats.getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
  await selectFeatLevel(page, 1);
  const level = feats.getByRole("list", { name: "Level 1", exact: true });
  await expect(feats.getByRole("list", { name: /^Level / })).toHaveCount(1);
  const member = level.getByRole("link", { name: "Elven Lore", exact: true });
  await member.click();
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  await expect(
    providers.getByRole("link", { name: /^Elf feats( · |$)/ }).first(),
  ).toBeVisible();
  await expect(
    providers.getByRole("link", { name: "Adopted Ancestry", exact: true }),
  ).toHaveCount(0);
  await page.goBack();
  await expect(member).toBeFocused();
  await expect(feats.locator("[data-progression-input=level]")).toContainText(
    "At level 1",
  );
  await page.goBack();
  await expect(levelPicker(page)).toBeFocused();
  await page.goBack();
  await expect(elf).toBeFocused();
  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(
    inspector.getByRole("heading", { name: "Choose an ancestry", exact: true }).first(),
  ).toBeVisible();
  await expect(inspector.getByText(/The GM decides/)).toHaveCount(1);
  const options = await openQuick(page, "Choose an ancestry");
  await options.getByRole("textbox").fill("Adapted Cantrip");
  await expect(options.getByText("No matching connections")).toBeVisible();
  await options.getByRole("textbox").fill("Elf");
  const book = options.getByRole("link", { name: "Preview Elf", exact: true });
  await expect(book).toHaveAttribute("href", /^\/records\/ancestries/);
  await book.click();
  await expect(
    page.getByRole("link", { name: "Explore from Elf", exact: true }),
  ).toHaveAttribute("href", /[?&]pool=.+&scope=.+&view=graph/);
});

test("keeps the selected feat counts with their level pickers at every width", async ({
  page,
}) => {
  for (const [record, title, total] of [
    ["feats-srd:Tt6WVxyR4YjmvZLO", / archetype feats$/, 8],
    ["classes:3gweRQ5gn7szIWAv", / class feats$/, 96],
    ["ancestries:CYlfsYLJcBOgqKtD", "Gnome feats", 34],
    ["heritages:N36ZR4lh9eCazDaN", "Elf feats", 50],
    ["heritages:N36ZR4lh9eCazDaN", "Aiuvarin feats", 7],
  ] as const) {
    await page.goto("/characters/progression?record=" + encodeURIComponent(record));
    await expect(
      catalogOffer(page, title).locator("xpath=ancestor::li[1]"),
    ).toContainText("Leads to " + total + " options");
    const section = await openCatalog(page, title);
    for (const width of [1440, 320]) {
      await page.setViewportSize({ width, height: 800 });
      const heading = section.getByRole("heading", { name: "Options", exact: true });
      await expect(heading.locator(".progression-section-count")).toHaveText(
        "(" + total + ")",
      );
      await expect(
        section.locator("ul.record-progression__relations > li"),
      ).toHaveCount(total);
      await expect(levelPicker(page)).toBeVisible();
      await expect(
        page
          .locator(".progression-list-outline")
          .getByRole("button", { name: "Options", exact: true })
          .locator(".progression-section-count"),
      ).toHaveCount(0);
    }
  }
});

test("keeps Aiuvarin and Elf feat selections independent across Graph and List", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=heritages%3AN36ZR4lh9eCazDaN&view=list",
  );
  for (const [offer, level] of [
    ["Elf feats", 17],
    ["Aiuvarin feats", 5],
  ] as const) {
    const catalog = await openCatalog(page, offer);
    await expect(catalog.locator("[data-progression-input=level]")).toContainText(
      "Any level",
    );
    await selectFeatLevel(page, level);
    await expect(catalog.locator("[data-progression-input=level]")).toContainText(
      "At level " + level,
    );
    const visit = page.url();
    await page.getByText("Graph", { exact: true }).click();
    await expect(page.locator(".progression-graph__viewport")).toBeVisible();
    await page.getByText("List", { exact: true }).click();
    await expect(page).toHaveURL(visit);
    await expect(
      catalog.getByRole("list", { name: "Level " + level, exact: true }),
    ).toBeVisible();
    await page.goBack();
    await expect(catalog.locator("[data-progression-input=level]")).toContainText(
      "Any level",
    );
    await page.goBack();
    await expect(catalogOffer(page, offer)).toBeFocused();
  }
});

test("browses a complete printed class feat level and preserves it after reading", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  const results = page.getByRole("list", { name: "Progression subjects" });
  const rulesLink = results.getByRole("link", { name: "Read Summoner class rules" });
  await rulesLink.click();
  const drawer = page.getByRole("dialog");
  await expect(drawer).toBeVisible();
  await drawer.getByRole("link", { name: "Open reference full page" }).click();
  await expect(page).toHaveURL(/\/records\//);
  await page.goBack();
  await expect(
    page.getByRole("button", { name: "Classes", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await results.getByRole("link", { name: "Summoner", exact: true }).click();

  const title = page.getByRole("heading", { name: "Summoner", level: 1 });
  await expect(title).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Class rules", exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("heading", { name: "Outgoing connections" })).toHaveCount(
    0,
  );
  await expect(page.getByText("Scheduled grant", { exact: true })).toHaveCount(0);
  await expect(page.getByText("Class features", { exact: true })).toHaveCount(0);

  const feats = await openCatalog(page, "Summoner class feats");
  await expect(
    feats.getByRole("list", { name: "Level 1", exact: true }).locator(":scope > li"),
  ).toHaveCount(8);
  await selectFeatLevel(page, 1);
  const initialLevel = feats.getByRole("list", { name: "Level 1", exact: true });
  const listPosition = (list: Element) => {
    const { left, top } = list.getBoundingClientRect();
    const section = list.closest("section")!.getBoundingClientRect();
    return { left: left - section.left, top: top - section.top };
  };
  const total = feats.getByRole("heading", { name: "Options", exact: true });
  await expect(total).toHaveAttribute("aria-description", "8");
  const initialPosition = await initialLevel.evaluate(listPosition);
  const pageKey = await initialLevel.getAttribute("data-progression-pages");
  const { pending, release } = await holdLevelEdit(page, 20);
  try {
    await requestFeatLevel(page, 20);
    await pending;
    await expect(initialLevel).toBeVisible();
    await expect(feats.getByRole("status")).toHaveText("Loading feats…");
    await expect(total).toHaveAttribute("aria-description", "8");
    await expect(initialLevel).toHaveAttribute("data-progression-pages", pageKey!);
    const pendingPosition = await initialLevel.evaluate(listPosition);
    expect(pendingPosition.left).toBeCloseTo(initialPosition.left, 0);
    expect(pendingPosition.top).toBeCloseTo(initialPosition.top, 0);
  } finally {
    release();
  }
  const level20 = feats.getByRole("list", { name: "Level 20", exact: true });
  await expect(level20.locator(":scope > li")).toHaveCount(3);
  await expect(total).toHaveAttribute("aria-description", "3");
  const readFeat = level20.getByRole("link", { name: /^Read / }).first();
  await readFeat.click();
  const reader = page.getByRole("dialog");
  await expect(reader).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(reader).toHaveCount(0);
  await expect(readFeat).toBeFocused();
  await expect(level20.locator(":scope > li")).toHaveCount(3);

  await page.getByText("Graph", { exact: true }).click();
  await expect(page.locator(".progression-graph__viewport")).toBeVisible();
  await page.getByText("List", { exact: true }).click();
  await expect(level20.locator(":scope > li")).toHaveCount(3);
});

test("Back restores the feat level and opener visible during a level change", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4");
  const feats = await openCatalog(page, "Fighter class feats");
  const levelOne = feats.getByRole("list", { name: "Level 1", exact: true });
  const opener = levelOne.getByRole("link", { name: "Sudden Charge", exact: true });
  await expect(opener).toBeVisible();
  const { pending, release } = await holdLevelEdit(page, 20);
  try {
    await requestFeatLevel(page, 20);
    await pending;
    await opener.click();
    await expect(
      page.getByRole("heading", { name: "Sudden Charge", level: 1 }),
    ).toBeVisible();
    await page.goBack();
    await expect(opener).toBeFocused();
    await expect(levelOne).toBeVisible();
    await expect(feats.locator("[data-progression-input=level]")).toHaveText("Any");
  } finally {
    release();
  }
});

test("shows real class grants and keeps a long exact level together", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await page.getByRole("link", { name: "Fighter", exact: true }).click();
  const classFeats = await openCatalog(page, "Fighter class feats");
  const anyRows = classFeats.locator("ul.record-progression__relations > li");
  const moreFeats = classFeats.getByRole("button", { name: "More feats", exact: true });
  await expect(anyRows).toHaveCount(117);
  await expect(moreFeats).toHaveCount(0);
  await selectFeatLevel(page, 4);
  const fourth = page.getByRole("list", { name: "Level 4", exact: true });
  await expect(fourth.locator(":scope > li")).toHaveCount(16);
  await expect(
    page.getByRole("button", { name: "More feats at this level" }),
  ).toHaveCount(0);

  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  await page.getByRole("link", { name: "Wizard", exact: true }).click();
  const training = page.getByRole("region", {
    name: "Starting proficiencies",
    exact: true,
  });
  await expect(
    training.getByRole("link", { name: "Trained in Arcana", exact: true }),
  ).toBeVisible();
  await expect(
    training.getByRole("link", { name: "Trained in spellcasting", exact: true }),
  ).toHaveText("Spellcasting");
  await expect(page.getByRole("heading", { name: "Class archetypes" })).toBeVisible();
});

test("holds a cold ancestry List until its heritage sections are ready", async ({
  page,
}) => {
  const requested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    if (
      route.request().postDataJSON().read.kind === "overview" &&
      route.request().postDataJSON().list_page
    ) {
      requested.resolve();
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.goto("/characters/progression?record=ancestries%3ABYj5ZvlXZdpaEgA6");
    await requested.promise;
    await expect(page.getByRole("heading", { name: "Dwarf", level: 1 })).toHaveCount(0);
    await expect(
      page.getByRole("heading", { name: "Outgoing connections" }),
    ).toHaveCount(0);
    await expect(
      page.getByRole("link", { name: "Ancient-Blooded Dwarf", exact: true }),
    ).toHaveCount(0);
  } finally {
    release.resolve();
  }
  await expect(catalogOffer(page, "Dwarf heritages")).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Ancient-Blooded Dwarf", exact: true }),
  ).toHaveCount(0);
});

test("keeps a delayed directory switch from shifting its old rows", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  const wizard = page.getByRole("link", { name: "Wizard", exact: true });
  await wizard.waitFor();
  const before = await wizard.evaluate((link) => link.getBoundingClientRect().top);
  const requested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/find", async (route) => {
    if (route.request().postDataJSON().input.category === "ancestries") {
      requested.resolve();
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.getByRole("button", { name: "Ancestries", exact: true }).click();
    await requested.promise;
    await expect(page.getByText("Updating results for Ancestries…")).toBeVisible();
    expect(
      await wizard.evaluate((link) => link.getBoundingClientRect().top),
    ).toBeCloseTo(before, 0);
  } finally {
    release.resolve();
  }
  await expect(page.getByRole("link", { name: "Dwarf", exact: true })).toBeVisible();
});

test("holds a Graph when preparing its List fails and retries in place", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3ABYj5ZvlXZdpaEgA6&view=graph",
  );
  const graph = page.locator(".progression-graph__viewport");
  await expect(graph).toBeVisible();
  let allowRetry = false;
  await page.route("**/api/records/progression", async (route) => {
    if (route.request().postDataJSON().read.kind === "overview" && !allowRetry) {
      await route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Ancestry sections could not load." },
      });
    } else {
      await route.continue();
    }
  });
  await page.getByText("List", { exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Unable to load progression");
  await expect(graph).toBeVisible();
  // Both views have the same offer. The graph must remain usable
  // while List is unavailable, even after its connections finish loading.
  await expect(
    (await quickEntry(page, "Dwarf heritages")).getByRole("button", {
      name: /^Dwarf heritages\b/,
    }),
  ).toBeVisible();
  await closePicker(page);
  const list = page.locator(".progression-list-reading");
  await expect(list).toHaveCount(0);
  allowRetry = true;
  await page.getByRole("button", { name: "Retry", exact: true }).press("Enter");
  const option = page.getByRole("radio", { name: "List", exact: true });
  await expect(option).toBeChecked();
  await expect(option).toBeFocused();
  await expect(graph).toBeHidden();
  await expect(
    list.getByRole("link", { name: "Dwarf heritages", exact: true }),
  ).toBeVisible();
});

test("shares first connection reads with the List while keeping their failure local", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=classes%3AYtOm245r8GFSFYeD&view=graph",
  );
  const graph = page.locator(".progression-graph__viewport");
  await expect(graph).toBeVisible();
  const reads: string[] = [];
  const connectionRequested = Promise.withResolvers<void>();
  const releaseConnection = Promise.withResolvers<void>();
  let connectionRequests = 0;
  await page.route("**/api/records/progression", async (route) => {
    const { read } = route.request().postDataJSON();
    reads.push(read.kind);
    if (
      read.kind === "graph" &&
      read.direction === "incoming" &&
      read.scope === "declared_grants" &&
      ++connectionRequests === 1
    ) {
      connectionRequested.resolve();
      await releaseConnection.promise;
      await route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Grant connections could not load." },
      });
      return;
    }
    await route.continue();
  });

  try {
    await page.getByText("List", { exact: true }).click();
    await connectionRequested.promise;
    await expect(
      page.getByRole("heading", { name: "Advancement by level" }),
    ).toBeVisible();
    expect(connectionRequests).toBe(1);
    releaseConnection.resolve();

    const section = page.getByRole("region", { name: "Granted by" });
    await expect(section.getByRole("alert")).toContainText(
      "Unable to load progression",
    );
    await expect(graph).toHaveCount(0);
    await section.getByRole("button", { name: "Retry", exact: true }).click();
    await expect.poll(() => connectionRequests).toBe(2);
    await expect(section.getByRole("alert")).toHaveCount(0);
    await expect(
      page.getByRole("heading", { name: "Advancement by level" }),
    ).toBeVisible();
    expect(reads).not.toContain("feat_groups");
  } finally {
    releaseConnection.resolve();
  }
});

test("keeps the List and its URL through a failed Graph switch", async ({ page }) => {
  await page.goto("/characters/progression?record=ancestries%3ABYj5ZvlXZdpaEgA6");
  const list = catalogOffer(page, "Dwarf heritages");
  await expect(list).toBeVisible();
  const listUrl = page.url();
  let allowRetry = false;
  await page.route("**/api/records/progression", async (route) => {
    if (route.request().postDataJSON().read.kind === "graph_root" && !allowRetry) {
      await route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Graph connections could not load." },
      });
      return;
    }
    await route.continue();
  });
  await page.getByText("Graph", { exact: true }).click();
  await expect(page.getByRole("alert")).toContainText("Unable to load progression");
  await expect(list).toBeVisible();
  await expect(page).toHaveURL(listUrl);
  allowRetry = true;
  await page.getByRole("button", { name: "Retry", exact: true }).press("Enter");
  const option = page.getByRole("radio", { name: "Graph", exact: true });
  await expect(option).toBeChecked();
  await expect(option).toBeFocused();
  await expect(page.locator(".progression-graph__viewport")).toBeVisible();
  await expect(page).toHaveURL(/[?&]view=graph/);
});

test("opens the complete ancestry feat browser after heritage and grant rules", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=ancestries%3ABYj5ZvlXZdpaEgA6");
  const choices = page.getByRole("region", { name: "Choices", exact: true });
  const grants = page.getByRole("region", { name: "Grants", exact: true });
  await expect(grants).toBeVisible();
  await expect(choices).toBeVisible();
  const [grant, choice] = await Promise.all([
    grants.boundingBox(),
    choices.boundingBox(),
  ]);
  expect(grant!.x).toBeCloseTo(choice!.x, 0);
  expect(grant!.width).toBeCloseTo(choice!.width, 0);
  expect(choice!.y).toBeGreaterThanOrEqual(grant!.y + grant!.height);
  await expect(
    grants.getByRole("link", { name: "Read source for Clan Dagger" }),
  ).toHaveCount(0);
  await expect(
    grants.getByRole("link", { name: "Clan Dagger", exact: true }),
  ).toBeVisible();
  const grantRead = grants.getByRole("link", { name: "Read Clan Dagger", exact: true });
  const grantRow = grantRead.locator("xpath=ancestor::li[1]");
  const fact = grantRow.getByText("Level 0", { exact: true });
  await expect(fact).toBeVisible();
  const grantAction = (await grantRead.boundingBox())!;
  expect((await fact.boundingBox())!.y).toBeGreaterThanOrEqual(
    grantAction.y + grantAction.height,
  );
  await grantRead.press("Enter");
  const drawer = page.getByRole("dialog");
  await expect(
    drawer.getByText(/You get one Clan Dagger of your clan for free/),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(grantRead).toBeFocused();
  const heritages = await openCatalog(page, "Dwarf heritages");
  const readHeritage = heritages.getByRole("link", {
    name: "Read Ancient-Blooded Dwarf",
    exact: true,
  });
  await expect(readHeritage).toBeVisible();
  const heritageAction = (await readHeritage.boundingBox())!;
  expect(heritageAction.height).toBeCloseTo(grantAction.height, 0);
  expect(heritageAction.width).toBeCloseTo(grantAction.width, 0);
  await expect(readHeritage.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 1 option",
  );
  await readHeritage.press("Enter");
  await expect(
    drawer.getByText("Ancient-Blooded Dwarf", { exact: true }).first(),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(readHeritage).toBeFocused();
  await page.goBack();
  await expect(catalogOffer(page, "Dwarf heritages")).toBeFocused();
  const feats = await openCatalog(page, "Dwarf feats");
  await expect(feats.locator("ul.record-progression__relations > li")).toHaveCount(48);
  const first = feats.getByRole("list", { name: "Level 1", exact: true });
  await expect(first.locator(":scope > li")).toHaveCount(19);
  const readFeat = first.getByRole("link", {
    name: "Read Adaptive Vision",
    exact: true,
  });
  await expect(readFeat).toBeVisible();
  const featAction = (await readFeat.boundingBox())!;
  expect(featAction.height).toBeCloseTo(heritageAction.height, 0);
  expect(featAction.width).toBeCloseTo(heritageAction.width, 0);
  await expect(feats.getByRole("button", { name: /^More feats/ })).toHaveCount(0);
  await expect(
    feats.getByRole("link", { name: "Ancestry feat source", exact: true }),
  ).toHaveCount(0);
  await selectFeatLevel(page, 5);
  await expect(
    feats.getByRole("list", { name: "Level 5", exact: true }).locator(":scope > li"),
  ).toHaveCount(9);
  await expect(first).toHaveCount(0);
});

test("browses Gnome levels independently and draws only the requested groups", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=ancestries%3ACYlfsYLJcBOgqKtD");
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
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const level = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(level).toContainText("At level 5");
  await expect(cards).toHaveCount(1);
  const picker = await openQuick(page, "Gnome feats");
  const offers = picker.getByRole("region", { name: "Offers", exact: true });
  await expect(
    offers.getByRole("button", { name: "Add 6 for Offers", exact: true }),
  ).toBeVisible();
  await offers.getByRole("button", { name: /^Energized Font\b/ }).click();
  await expect(cards).toHaveCount(2);
  await offers
    .getByRole("button", { name: "Add 5 for Offers", exact: true })
    .press("Enter");
  await expect(cards).toHaveCount(7);
  await expect(offers).toHaveCount(0);
  await closeQuick(picker);
  await mode("List");
  await expect(feats.getByRole("list", { name: "Level 5" })).toBeVisible();
  await mode("Graph");
  await expect(level).toContainText("At level 5");
  await expect(cards).toHaveCount(7);
  await button("Select cards to remove").click();
  const checks = page.getByRole("checkbox", { name: /^Select .* for removal$/ });
  await expect(checks).toHaveCount(6);
  for (const check of await checks.all()) await check.check();
  await expect(page.locator(".progression-graph__highlight-connector")).toHaveCount(6);
  await button("Remove 6").click();
  await expect(cards).toHaveCount(1);
  await openQuick(page, "Gnome feats");
  await offers.getByRole("button", { name: "Add 6 for Offers", exact: true }).click();
  await expect(cards).toHaveCount(7);
});

test("collapsing Gnome heritages keeps a concurrent feat expansion", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3ACYlfsYLJcBOgqKtD&view=graph",
  );
  await drawGraph(page, "Gnome heritages");
  const menu = await connections(page);
  await menu.getByRole("button", { name: "Details for Gnome heritages" }).click();
  const collapse = detailsPanel(page).getByRole("button", {
    name: "Remove connection Gnome → Gnome heritages",
    exact: true,
  });
  await expect(collapse).toBeVisible();
  const picker = await openQuick(page, "Gnome");
  await picker.getByRole("textbox").fill("Gnome feats");
  const add = picker.getByRole("button", { name: /^Gnome feats\b/ });
  // Start both commands in one turn so the first layout is still in flight.
  await add.evaluate(
    (expand: HTMLButtonElement, cut: HTMLButtonElement) => {
      expand.click();
      cut.click();
    },
    await collapse.elementHandle(),
  );
  await expect(graphCard(page, "Gnome feats")).toHaveCount(1);
  await expect(graphCard(page, "Gnome heritages")).toHaveCount(0);
  await expect(page.locator("[data-graph-node]")).toHaveCount(2);
  await expect(await quickEntry(page, "Gnome heritages")).toBeVisible();
  await expect(graphCard(page, "Energized Font")).toHaveCount(0);
});

test("the wide standalone graph fills the page and scrolls long routes inside its inspector", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(
    "/characters/progression?record=ancestries%3ACYlfsYLJcBOgqKtD&view=graph",
  );
  const pane = page.locator(".progression-page__main");
  const canvas = pane.locator(".progression-graph__canvas");
  const inspector = pane.getByRole("complementary", { name: "Selected graph entry" });
  const offers = (await openQuick(page, "Gnome")).getByRole("region", {
    name: "Choices",
    exact: true,
  });
  await expect(
    offers.getByRole("button", { name: "Preview Gnome heritages", exact: true }),
  ).toBeVisible();
  await drawGraph(page, "Gnome feats");
  await followPeer(page, "Gnome feats");
  const picker = page.getByRole("dialog", { name: "Add connections for Gnome feats" });
  const feats = picker.getByRole("region", { name: "Offers", exact: true });
  await expect(
    feats.getByRole("button", { name: "Offers 34 available" }),
  ).toHaveAttribute("aria-expanded", "true");
  await feats.getByRole("button", { name: /^Level 1 18 available/ }).click();
  await expect(
    feats.getByRole("link", { name: "Preview Animal Accomplice", exact: true }),
  ).toBeVisible();
  const choices = picker.locator(".progression-graph__next-list");
  await choices.evaluate((list) => list.scrollTo(0, 120));
  await expect
    .poll(() => choices.evaluate((list) => list.scrollTop))
    .toBeGreaterThan(0);
  await closeQuick(picker);
  const legend = pane.getByRole("group", { name: "Connection legend" });
  await expect(legend).toBeInViewport({ ratio: 1 });

  const canvasBox = (await canvas.boundingBox())!;
  const inspectorBox = (await inspector.boundingBox())!;
  const legendBox = (await legend.boundingBox())!;
  const paneBox = (await pane.boundingBox())!;
  expect(canvasBox.y).toBeCloseTo(inspectorBox.y, 0);
  expect(canvasBox.height).toBeCloseTo(inspectorBox.height, 0);
  expect(legendBox.y + legendBox.height).toBeCloseTo(paneBox.y + paneBox.height, 0);
  // The long catalog now scrolls in quick-add. A long feat still scrolls in the inspector.
  await drawGraph(page, "Inventive Offensive", "Gnome feats");
  await followPeer(page, "Inventive Offensive");
  await expect(inspector).toContainText("You can jury-rig your weapons");
  await page.setViewportSize({ width: 1440, height: 620 });
  const routes = inspector.locator(".progression-graph__sections");
  await routes.evaluate((element) => element.scrollBy(0, 120));
  await expect
    .poll(() => routes.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(0);
  expect(await pane.evaluate((element) => element.scrollTop)).toBe(0);

  // Release inspector focus so resize recovery doesn't compete with scrolling to the legend.
  await inspector.getByRole("heading", { name: "Inventive Offensive" }).blur();
  await page.setViewportSize({ width: 1024, height: 380 });
  const shortCanvas = (await canvas.boundingBox())!;
  expect(shortCanvas.height).toBeGreaterThanOrEqual(230);
  expect((await legend.boundingBox())!.y).toBeGreaterThanOrEqual(
    shortCanvas.y + shortCanvas.height - 1,
  );
  await legend.scrollIntoViewIfNeeded();
  // At the end of a scroller fractional line heights round to a CSS pixel.
  await expect(legend).toBeInViewport();
  const footer = (await legend.boundingBox())!;
  expect(footer.y).toBeGreaterThanOrEqual(0);
  expect(footer.y + footer.height).toBeLessThanOrEqual(page.viewportSize()!.height + 1);
});

test("a short requirement graph stacks and leaves room to read routes at enlarged text", async ({
  page,
}) => {
  await page.setViewportSize({ width: 788, height: 380 });
  await page.goto("/characters/progression");
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Dispel Magic");
  await page
    .getByRole("link", {
      name: "Dispel Magic in your spell repertoire",
      exact: true,
    })
    .click();
  await page.getByText("Graph", { exact: true }).click();

  const graph = page.getByRole("region", { name: "Progression graph", exact: true });
  await drawGraph(page, "Interweave Dispel");
  const menu = await connections(page);
  await menu.getByRole("button", { name: "Details for Interweave Dispel" }).click();
  const routes = detailsPanel(page).locator(".progression-graph__sections");
  await expect(routes.getByRole("listitem").first()).toBeVisible();
  await page.addStyleTag({ content: "html { font-size: 200% !important; }" });

  // Let the buttons finish resizing before measuring or scrolling to the legend.
  await graph.evaluate(async (root) => {
    await Promise.allSettled(
      root
        .getAnimations({ subtree: true })
        .filter((animation) => animation instanceof CSSTransition)
        .map((animation) => animation.finished),
    );
  });
  const [canvas, inspector, routesBox] = await graph.evaluate((root) =>
    [
      ".progression-graph__canvas",
      ".progression-graph__inspector",
      ".progression-graph__connection-layer .progression-graph__sections",
    ].map((selector) => {
      const { x, y, height } = root.querySelector(selector)!.getBoundingClientRect();
      return { x, y, height };
    }),
  );
  const legend = graph.getByRole("group", { name: "Connection legend" });
  expect(inspector.x).toBeCloseTo(canvas.x, 0);
  expect(inspector.y).toBeGreaterThanOrEqual(canvas.y + canvas.height);
  expect(routesBox.height).toBeGreaterThanOrEqual(100);
  expect(routesBox.y + routesBox.height).toBeLessThanOrEqual(
    inspector.y + inspector.height,
  );
  await routes.getByRole("listitem").first().scrollIntoViewIfNeeded();
  await expect(routes.getByRole("listitem").first()).toBeInViewport();
  await legend.scrollIntoViewIfNeeded();
  const pane = (await page.locator(".progression-page__detail").boundingBox())!;
  const legendBox = (await legend.boundingBox())!;
  // Scroll offsets round to whole pixels even when enlarged text makes rows fractional.
  expect(legendBox.y + legendBox.height).toBeLessThanOrEqual(pane.y + pane.height + 1);
});

test("stacked inline graph leaves room to see and reach its inspector", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 664 });
  await page.goto(
    "/characters/progression?record=feats-srd%3A5npovgLMUlvtot2J&view=graph",
  );
  const canvas = page.locator(".progression-graph__canvas");
  const pane = page.locator(".progression-page__main");
  const inspector = page.locator(".progression-graph__inspector");
  const selection = inspector.getByRole("heading", { name: "Wrestler Dedication" });
  const jump = page.getByRole("button", { name: "Jump to details", exact: true });
  await expect(selection).toBeInViewport();
  await expect(jump).toHaveText("Jump to details");
  const paneBox = (await pane.boundingBox())!;
  expect(
    paneBox.y + paneBox.height - (await inspector.boundingBox())!.y,
  ).toBeGreaterThan(56);
  const height = (await canvas.boundingBox())!.height;
  await jump.press("Enter");
  await expect(selection).toBeFocused();
  await inspector.getByRole("button", { name: "Back to graph" }).press("Enter");
  await expect(jump).toBeFocused();
  expect((await canvas.boundingBox())!.height).toBeCloseTo(height, 0);
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(jump).toBeHidden();
  const relayout = page.getByRole("button", { name: "Re-layout", exact: true });
  await expect(relayout).toBeFocused();
  expect((await canvas.boundingBox())!.height).toBeGreaterThan(height);

  const viewport = canvas.locator(".progression-graph__viewport");
  const drawing = viewport.locator(".x6-graph-svg-viewport");
  const center = () =>
    drawing.evaluate((element) => {
      const bounds = element.closest(".progression-graph__viewport")!;
      const matrix = new DOMMatrix(element.getAttribute("transform") ?? undefined);
      return {
        x: (bounds.clientWidth / 2 - matrix.e) / matrix.a,
        y: (bounds.clientHeight / 2 - matrix.f) / matrix.a,
        scale: matrix.a,
      };
    });
  await canvas.getByRole("button", { name: "Zoom In", exact: true }).click();
  const panBox = (await viewport.boundingBox())!;
  await page.mouse.move(panBox.x + 30, panBox.y + 45);
  await page.mouse.down();
  await page.mouse.move(panBox.x + 90, panBox.y + 70, { steps: 4 });
  await page.mouse.up();
  const headerRead = page
    .getByRole("group", { name: "Subject actions" })
    .getByRole("link", { name: "Read record" });
  const read = inspector.getByRole("link", { name: "Read record" });
  await expect(headerRead).toBeVisible();
  await expect(read).toBeVisible();
  await expect(read).toHaveAttribute("href", (await headerRead.getAttribute("href"))!);
  const inspectorLink = inspector
    .locator(".progression-graph__sections")
    .getByRole("link")
    .first();
  await inspectorLink.focus();
  const before = await center();
  await page.setViewportSize({ width: 390, height: 664 });
  await expect(inspectorLink).toBeFocused();
  await expect(inspectorLink).toBeInViewport({ ratio: 1 });
  await expect.poll(async () => (await center()).x).toBeCloseTo(before.x, 4);
  expect((await center()).y).toBeCloseTo(before.y, 4);
  expect((await center()).scale).toBe(before.scale);
  await inspector.getByRole("button", { name: "Back to graph" }).focus();
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(relayout).toBeFocused();
});

test("keeps the original subject link beside a guarded alternative", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd%3A4MUbwilvb9dI0X59&view=list",
  );
  const row = (await openCatalog(page, / archetype feats$/))
    .getByRole("listitem")
    .filter({ has: page.getByRole("link", { name: "Lightning Snares", exact: true }) })
    .last();
  await expect(row).toContainText(
    "Master in Crafting or Master in Survival if you’re a ranger",
  );
  const link = row.getByRole("link", { name: "Master in Crafting", exact: true });
  await expect(link).toHaveAttribute("href", /[?&]requirement=/);
  await link.click();
  await expect(page).toHaveURL(/[?&]requirement=/);
  await expect(
    page.getByRole("heading", { name: "Master in Crafting", exact: true }).first(),
  ).toBeVisible();
});

test("standalone Graph marks linked requirements within option conditions", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=feats-srd%3AMJg24e9fJd7OASvF&view=graph",
  );
  const offer = await quickEntry(page, "Medic archetype feats");
  await offer.getByRole("button", { name: "Preview Medic archetype feats" }).click();
  await page.getByRole("link", { name: "Explore from Medic archetype feats" }).click();
  await expect(graphCard(page, "Medic archetype feats")).toBeVisible();
  const member = await quickEntry(page, "Holistic Care");
  await member.getByRole("link", { name: "Preview Holistic Care" }).click();
  const condition = page
    .getByRole("dialog", { name: "Holistic Care", exact: true })
    .getByRole("region", { name: "Connection rule" })
    .getByRole("listitem")
    .filter({ hasText: "Also requires" });
  await expect(condition).toContainText("All of");
  await expect(condition).toContainText("Trained in Diplomacy");
  const link = condition.getByRole("link", { name: "Treat Condition", exact: true });
  await expect(condition).toHaveCSS("text-decoration-line", "none");
  await expect(link).toHaveCSS("text-decoration-line", "underline");
  await link.hover();
  await expect(link).toHaveCSS("text-decoration-line", "underline");
  await expect(link).toHaveCSS("text-decoration-thickness", "2px");
  await page.mouse.move(0, 0);
  await page.keyboard.press("Tab");
  await link.focus();
  await expect(link).toHaveCSS("outline-style", "solid");
  await expect(link).toHaveCSS("text-decoration-line", "underline");
});

test("groups archetype offers by offered level and opens the feat record", async ({
  page,
}) => {
  const initialReads: { kind?: string; pool?: { kind?: string } }[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/records/progression"))
      initialReads.push(request.postDataJSON().read);
  });
  const root = "/characters/progression?record=";
  await page.goto(`${root}feats-srd%3A5npovgLMUlvtot2J`);
  const feats = await openCatalog(page, "Wrestler archetype feats");
  await expect(feats.locator("[data-progression-input=level]")).toContainText(
    "Any level",
  );
  await expect(
    feats.getByRole("heading", { name: "Level 4", exact: true }),
  ).toBeVisible();
  expect(initialReads.some(({ kind }) => kind === "feat_groups")).toBe(false);
  const combatGrab = feats
    .getByRole("list", { name: "Level 4", exact: true })
    .locator(":scope > li")
    .filter({ hasText: "Combat Grab" });
  await expect(combatGrab).toHaveCount(1);
  await expect(combatGrab.getByText("Printed level 2", { exact: true })).toBeVisible();
  const readCombatGrab = combatGrab.getByRole("link", {
    name: "Read Combat Grab",
    exact: true,
  });
  await expect(
    feats.getByRole("link", {
      name: /source for|^(?:Feat sources|Offer source|Skill feat source)$/i,
    }),
  ).toHaveCount(0);
  await readCombatGrab.click();
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByRole("heading", { name: /^Combat Grab/ })).toBeVisible();
  await drawer.getByRole("button", { name: "Close reference preview" }).click();
  await expect(readCombatGrab).toBeFocused();
  await expect(page.getByRole("heading", { name: "Outgoing connections" })).toHaveCount(
    0,
  );

  await page.goto(`${root}feats-srd%3AMJg24e9fJd7OASvF`);
  await openCatalog(page, "Medic archetype feats");
  await expect(
    feats
      .getByRole("list", { name: "Level 4", exact: true })
      .getByRole("link", { name: "Treat Condition", exact: true }),
  ).toHaveCount(1);
  await expect(
    feats
      .getByRole("list", { name: "Level 6", exact: true })
      .getByRole("link", { name: "Holistic Care", exact: true }),
  ).toBeVisible();
  const picker = levelPicker(page);
  await picker.click();
  await page.getByRole("option", { name: "At level 4", exact: true }).click();
  await expect(feats.getByRole("list", { name: "Level 6", exact: true })).toHaveCount(
    0,
  );
  await expect(
    feats.getByRole("link", { name: "Medic Dedication", exact: true }),
  ).toHaveCount(0);
  await expect(
    feats.getByRole("link", { name: "Read Doctor's Visitation", exact: true }),
  ).toBeVisible();
  await expect(
    feats.getByRole("link", {
      name: /source for|^(?:Feat sources|Offer source|Skill feat source)$/i,
    }),
  ).toHaveCount(0);
  const readTreatCondition = feats.getByRole("link", {
    name: "Read Treat Condition",
    exact: true,
  });
  await readTreatCondition.click();
  await expect(drawer.getByRole("heading", { name: /^Treat Condition/ })).toBeVisible();
  await drawer.getByRole("button", { name: "Close reference preview" }).click();
  await expect(readTreatCondition).toBeFocused();
  await expect(
    page.getByRole("heading", { name: "Required by", exact: true }),
  ).toHaveCount(0);
  await picker.click();
  await page.getByRole("option", { name: "At level 6", exact: true }).click();
  await expect(
    feats.getByRole("link", { name: "Holistic Care", exact: true }),
  ).toHaveCount(1);
  await picker.click();
  await page.getByRole("option", { name: "At level 16", exact: true }).click();
  const resuscitate = feats
    .locator("ul[aria-label] > li")
    .filter({ hasText: "Resuscitate" });
  await expect(resuscitate).toHaveCount(1);
  await expect(
    resuscitate.getByRole("link", { name: "Medic Dedication", exact: true }),
  ).toHaveCount(0);
  await expect(
    page.getByRole("heading", { name: "Required by", exact: true }),
  ).toHaveCount(0);
  await picker.click();
  await page.getByRole("option", { name: "Any level", exact: true }).click();
  await expect(
    feats.getByRole("heading", { name: "Level 4", exact: true }),
  ).toBeVisible();
  await expect(
    feats.getByRole("heading", { name: "Level 16", exact: true }),
  ).toBeVisible();
});

test("keeps archetype feat actions beside their titles and omits only its own dedication", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/characters/progression?record=feats-srd%3AJuEUNrvsxOYdXeYL");
  const feats = await openCatalog(page, "Viking archetype feats");
  const levelFour = feats.getByRole("list", { name: "Level 4", exact: true });
  const levelTen = feats.getByRole("list", { name: "Level 10", exact: true });
  await expect(levelFour.getByText("Printed level 1", { exact: true })).toBeVisible();
  const quickShield = levelTen
    .getByRole("listitem")
    .filter({ hasText: "Quick Shield Block" });
  await expect(quickShield.getByText("Printed level 8", { exact: true })).toBeVisible();
  await expect(
    quickShield.getByRole("link", { name: "Shield Block", exact: true }),
  ).toBeVisible();
  await expect(
    feats.getByRole("link", { name: "Viking Dedication", exact: true }),
  ).toHaveCount(0);

  for (const feat of ["Hurling Charge", "Reactive Shield"]) {
    const title = levelFour.getByRole("link", { name: feat, exact: true });
    const read = levelFour.getByRole("link", { name: `Read ${feat}`, exact: true });
    const [titleBox, readBox] = await Promise.all([
      title.boundingBox(),
      read.boundingBox(),
    ]);
    expect(readBox!.x - (titleBox!.x + titleBox!.width)).toBeGreaterThanOrEqual(0);
    expect(readBox!.x - (titleBox!.x + titleBox!.width)).toBeLessThanOrEqual(16);
  }
  const hurlingCharge = levelFour.getByRole("link", {
    name: "Read Hurling Charge",
    exact: true,
  });
  await hurlingCharge.click();
  await expect(
    page.getByRole("dialog").getByText("Viking Dedication", { exact: true }).first(),
  ).toBeVisible();
});

for (const opener of ["local", "toolbar"] as const) {
  test(`the ${opener} reader supersedes an opening progression subject`, async ({
    page,
  }) => {
    await page.goto("/characters/progression?browse=companions");
    await page.getByRole("link", { name: "Familiar", exact: true }).click();
    await expect(
      page.getByRole("heading", { name: /Familiar/i, level: 1 }),
    ).toBeVisible();
    const familiarUrl = page.url();
    const alternate = page.getByRole("link", {
      name: "Alchemical Familiar",
      exact: true,
    });
    const read = page.getByRole("link", {
      name: "Read Animal Accomplice",
      exact: true,
    });
    const release = Promise.withResolvers<void>();
    const incoming = Promise.withResolvers<void>();
    const finished = Promise.withResolvers<void>();
    await page.route("**/api/records/progression", async (route) => {
      incoming.resolve();
      await release.promise;
      await route.continue();
    });
    try {
      await alternate.click();
      await incoming.promise;
      if (opener === "toolbar") {
        await page.getByRole("button", { name: "Reference", exact: true }).click();
        await page.getByRole("menuitem", { name: "GM Screen", exact: true }).click();
      } else {
        await read.click();
      }
      const dialog = page.getByRole("dialog");
      await expect(dialog).toBeVisible();
      void page
        .waitForResponse((response) =>
          response.url().endsWith("/api/records/progression"),
        )
        .then(() => finished.resolve(), finished.reject);
      release.resolve();
      await finished.promise;
      await expect(dialog).toBeVisible();
      await page.keyboard.press("Escape");
      if (opener === "local") await expect(read).toBeFocused();
      await expect(page).toHaveURL(familiarUrl);
    } finally {
      release.resolve();
    }
  });
}

test("Back restores a subject opener after leaving Progression", async ({ page }) => {
  await page.goto("/characters/progression?browse=companions");
  await page.getByRole("link", { name: "Familiar", exact: true }).click();
  const opener = page.getByRole("link", { name: "Alchemical Familiar", exact: true });
  await opener.click();
  await expect(
    page.getByRole("heading", { name: "Alchemical Familiar", level: 1 }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Search", exact: true }).first().click();
  await expect(page).not.toHaveURL(/characters\/progression/);
  await page.goBack();
  await expect(
    page.getByRole("heading", { name: "Alchemical Familiar", level: 1 }),
  ).toBeVisible();
  await page.goBack();
  await expect(opener).toBeFocused();
});

test("a missing record recovers into a real Results visit", async ({ page }) => {
  await page.goto("/characters/progression?record=feats-srd%3Anosuchrecord");
  const rank = page.getByRole("link", { name: "Trained in Acrobatics", exact: true });
  await rank.click();
  await expect(page.getByRole("link", { name: "Back to results" })).toBeVisible();
  await page.goBack();
  await expect(page).toHaveURL(/\/characters\/progression$/);
  await expect(rank).toBeFocused();
});

test("a native Results link retains the same mode as primary activation", async ({
  page,
  context,
}) => {
  await page.goto("/characters/progression?browse=companions");
  await page.getByRole("link", { name: "Familiar", exact: true }).click();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  await page.getByRole("link", { name: "Back to results" }).click();
  const animal = page.getByRole("link", { name: "Animal companion", exact: true });
  const href = await animal.getAttribute("href");
  const native = await context.newPage();
  try {
    await native.goto(href!);
    await expect(native.locator(".progression-graph__viewport")).toBeVisible();
    await animal.click();
    await expect(page.locator(".progression-graph__viewport")).toBeVisible();
    await expect(page).toHaveURL(native.url());
  } finally {
    await native.close();
  }
});

test("remembers an explicit List switch across browser Back to older Graph results", async ({
  page,
  context,
}) => {
  await page.goto("/characters/progression?browse=archetypes");
  await page.getByRole("link", { name: "Starlit Sentinel", exact: true }).click();
  const mode = page.getByRole("radiogroup", { name: "Progression view" });
  await expect(mode.getByRole("radio", { name: "List" })).toBeChecked();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  const medic = page.getByRole("link", { name: "Medic", exact: true });
  await expect(medic).toHaveAttribute("href", /view=graph/);
  await medic.click();
  await expect(mode.getByRole("radio", { name: "Graph" })).toBeChecked();
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(/view=list/);

  await page.goBack();
  const ritualist = page.getByRole("link", { name: "Ritualist", exact: true });
  await expect(ritualist).toHaveAttribute("href", /view=list/);
  await page.goForward();
  await expect(mode.getByRole("radio", { name: "List" })).toBeChecked();
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  await expect(ritualist).toHaveAttribute("href", /view=list/);
  const other = await context.newPage();
  try {
    await other.goto("/characters/progression?browse=archetypes");
    await expect(
      other.getByRole("link", { name: "Ritualist", exact: true }),
    ).toHaveAttribute("href", /record=[^&]+$/);
  } finally {
    await other.close();
  }
});

test("does not carry a pending rules drawer into another Progression visit", async ({
  page,
}) => {
  await page.goto("/characters/progression?browse=archetypes");
  await page.getByRole("link", { name: "Starlit Sentinel", exact: true }).click();
  const subject = page.getByRole("heading", {
    name: "Starlit Sentinel Dedication",
    level: 1,
  });
  await expect(subject).toBeVisible();
  await page.getByRole("link", { name: "Back to results", exact: true }).click();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/detail", async (route) => {
    await release.promise;
    await route.continue();
  });
  const pendingRequest = page.waitForRequest((request) =>
    request.url().endsWith("/api/records/detail"),
  );
  let settled: Promise<unknown> | undefined;
  try {
    await page
      .getByRole("link", { name: "Read Starlit Sentinel archetype rules" })
      .click();
    const request = await pendingRequest;
    settled = Promise.race([
      page.waitForEvent("requestfinished", {
        predicate: (finished) => finished === request,
      }),
      page.waitForEvent("requestfailed", { predicate: (failed) => failed === request }),
    ]);
    await page.goBack();
    await expect(subject).toBeVisible();
  } finally {
    release.resolve();
    await settled;
  }
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.goForward();
  await expect(
    page.getByRole("link", { name: "Read Starlit Sentinel archetype rules" }),
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("groups fixed proficiencies by family and rank and skips ancestry witness links", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classes%3AY5GsHqzCzJlKka6x");
  const training = page.getByRole("region", {
    name: "Starting proficiencies",
    exact: true,
  });
  await expect(training.getByRole("link")).toHaveText([
    "Perception",
    "Fortitude",
    "Reflex",
    "Will",
    "Simple weapons",
    "All martial weapons",
    "Unarmed attacks",
    "Unarmored defense",
    "Light armor",
    "Medium armor",
    "Arcana",
    "Nature",
    "Occultism",
    "Religion",
  ]);
  await expect(training.getByText("Grants proficiency")).toHaveCount(0);
  const perception = page.getByRole("link", {
    name: "Expert in Perception",
    exact: true,
  });
  const startingChecks = training.getByRole("listitem").first();
  await expect(startingChecks.getByRole("link")).toHaveText([
    "Perception",
    "Fortitude",
    "Reflex",
    "Will",
  ]);
  await expect(startingChecks.locator(".progression-grant__pair")).toHaveText([
    "PerceptionExpert",
    "FortitudeExpert",
    "ReflexTrained",
    "WillExpert",
  ]);
  await perception.press("Enter");
  await expect(
    page.getByRole("heading", { name: "Expert in Perception", level: 1 }),
  ).toBeVisible();
  await page.goBack();
  await expect(perception).toBeFocused();

  const family = (heading: string) =>
    training.getByRole("listitem").filter({
      has: page.getByText(heading, { exact: true }),
    });
  await expect(family("Weapons").getByRole("link")).toHaveText([
    "Simple weapons",
    "All martial weapons",
    "Unarmed attacks",
  ]);
  await expect(family("Defenses").getByRole("link")).toHaveText([
    "Unarmored defense",
    "Light armor",
    "Medium armor",
  ]);
  const occultism = page.getByRole("link", {
    name: "Trained in Occultism",
    exact: true,
  });
  const trained = training.getByRole("listitem").filter({ has: occultism });
  await expect(trained.getByText("Trained", { exact: true })).toBeVisible();
  await expect(trained.getByRole("link")).toHaveText([
    "Arcana",
    "Nature",
    "Occultism",
    "Religion",
  ]);
  await occultism.press("Enter");
  await expect(
    page.getByRole("heading", { name: "Trained in Occultism", level: 1 }),
  ).toBeVisible();

  await page.goBack();
  await expect(occultism).toBeFocused();

  await page.goto("/characters/progression?record=backgrounds%3A0FgYkkKv9u8zxWiO");
  const lore = page.getByRole("link", {
    name: "Trained in Dreamlands Lore",
    exact: true,
  });
  const backgroundGrants = page
    .getByRole("region", { name: "Proficiencies", exact: true })
    .getByRole("listitem")
    .filter({ has: lore });
  await expect(backgroundGrants.getByRole("link")).toHaveText([
    "Dreamlands Lore",
    "Diplomacy",
  ]);

  await page.goto("/characters/progression?q=Irriseni%20Ice-Witch");
  await page.getByRole("link", { name: "Irriseni Ice-Witch", exact: true }).click();
  const access = page.getByRole("region", { name: "Available through", exact: true });
  await expect(
    access.getByRole("link", { name: /^Human feats( · |$)/ }).first(),
  ).toBeVisible();
  await expect(access.getByRole("link", { name: "Human", exact: true })).toHaveCount(0);
  await expect(access.getByText("Human ancestry feat pool")).toHaveCount(0);
  await expect(access.getByRole("link", { name: /source|rule/i })).toHaveCount(0);
  await expect(access.getByText("Rule details", { exact: true })).toHaveCount(0);
});

test("keeps leveled and conditional proficiency grants on their own rows", async ({
  page,
}) => {
  await page.route("**/api/records/progression", async (request) => {
    const response = await request.fetch();
    const view: ProgressionView = await response.json();
    if (view.result.kind !== "graph") return request.fulfill({ response });

    const { links, grants } = view.result.page;
    for (const { neighbor, route } of links) {
      if (route.kind !== "effect" || route.outcome.effect.kind !== "proficiency")
        continue;
      if (neighbor.label === "Trained in Nature") {
        route.level = 3;
        route.outcome.effect.value.level = 3;
        route.outcome.timing = { trigger: "level", earliest_level: 3 };
        const grant = grants?.find(({ id }) => id === route.outcome.grant_id);
        for (const step of grant?.grant.steps ?? []) {
          step.timing = route.outcome.timing;
          for (const effect of step.effects) {
            if (effect.kind === "proficiency") effect.value.level = 3;
          }
        }
      }
      if (
        neighbor.label === "Trained in Occultism" ||
        neighbor.label === "Trained in light armor" ||
        neighbor.label === "Trained in Reflex saves"
      ) {
        route.outcome.condition = {
          kind: "test",
          value: { kind: "option", family: "feature", value: "example-feature" },
        };
      }
    }
    return request.fulfill({ response, json: view });
  });
  await page.goto("/characters/progression?record=classes%3AY5GsHqzCzJlKka6x");
  const training = page.getByRole("region", {
    name: "Starting proficiencies",
    exact: true,
  });
  const rowFor = (name: string) =>
    training.getByRole("listitem").filter({
      has: page.getByRole("link", { name: "Trained in " + name, exact: true }),
    });
  await expect(rowFor("Arcana").getByRole("link")).toHaveText(["Arcana", "Religion"]);
  const later = page.getByRole("region", { name: "Proficiencies", exact: true });
  await expect(later.getByRole("link")).toHaveText(["Trained in Nature"]);
  await expect(training.getByRole("link", { name: "Trained in Nature" })).toHaveCount(
    0,
  );
  await expect(rowFor("Occultism").getByRole("link")).toHaveText([
    "Trained in Occultism",
  ]);
  await expect(rowFor("light armor").getByRole("link")).toHaveText([
    "Trained in light armor",
  ]);
  await expect(rowFor("Reflex saves").getByRole("link")).toHaveText([
    "Trained in Reflex saves",
  ]);
  await expect(training.getByRole("listitem").first().getByRole("link")).toHaveText([
    "Perception",
    "Fortitude",
    "Will",
  ]);
  await expect(rowFor("unarmored defense").getByRole("link")).toHaveText([
    "Unarmored defense",
    "Medium armor",
  ]);
});

test("prepares the expired catalog before leaving its class, without preloading members from Results", async ({
  page,
}) => {
  await page.clock.install();
  await page.goto("/characters/progression?browse=classes");
  const summoner = page.getByRole("link", { name: "Summoner", exact: true });
  await summoner.click();
  const members = await openCatalog(page, "Summoner class feats");
  await selectFeatLevel(page, 20);
  const first = members.getByRole("link", { name: "Advanced Weaponry", exact: true });
  await expect(first).toHaveCount(0);
  await expect(
    members.getByRole("link", { name: "Eternal Boost", exact: true }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Back to results" }).click();
  await expect(summoner).toBeFocused();
  await page.clock.fastForward(301_000);
  const requested = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  let membersRequested = 0;
  await page.route("**/api/progression/subject", async (route) => {
    const { read } = route.request().postDataJSON();
    if (read.kind === "choice_overview") {
      membersRequested++;
      requested.resolve();
      await release.promise;
    }
    await route.continue();
  });
  try {
    await summoner.click();
    const offer = catalogOffer(page, "Summoner class feats");
    await expect(offer).toBeVisible();
    expect(membersRequested).toBe(0);
    await offer.click();
    await requested.promise;
    await expect(offer).toBeVisible();
    await expect(first).toHaveCount(0);
    release.resolve();
    await expect(first).toBeVisible();
  } finally {
    release.resolve();
  }
});

test("typed continuations retain rows on retryable errors and clear a stale generation", async ({
  page,
}) => {
  await simulateLaterMedicinePage(page);
  let replaced = false;
  await page.route("**/api/progression/subject", async (route) => {
    const { read } = route.request().postDataJSON();
    if (
      read.kind !== "connections" ||
      read.direction !== "outgoing" ||
      read.offset !== 100
    ) {
      await route.fallback();
      return;
    }
    const status = replaced ? 409 : 503;
    replaced = true;
    await route.fulfill({
      status,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: {
        code: status === 409 ? "artifact_generation_changed" : "invalid_request",
        message: "Could not load progression connections.",
      },
    });
  });
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Trained in Medicine", exact: true }).click();
  const leads = page.getByRole("region", { name: "Required by" });
  const record = leads
    .getByRole("link", { name: "Battle Medicine", exact: true })
    .first();
  const retry = page.getByRole("button", { name: "Retry", exact: true });
  await expect(retry).toBeVisible();
  await expect(record).toBeVisible();
  await retry.click();
  await expect(
    page.getByRole("button", { name: "Refresh reference data" }),
  ).toBeVisible();
  await expect(record).toHaveCount(0);
  await expect(
    page.getByRole("region", { name: "Available through", exact: true }),
  ).toHaveCount(0);
});

test("reading a record cancels a staged Graph switch", async ({ page }) => {
  await page.goto("/characters/progression?browse=companions");
  await page.getByRole("link", { name: "Familiar", exact: true }).click();
  const read = page.getByRole("link", { name: "Read Animal Accomplice", exact: true });
  await expect(read).toBeVisible();
  const list = page.url();
  await page.evaluate(() => {
    const fontReady = document.fonts.ready;
    const held = Promise.withResolvers<FontFaceSet>();
    Object.defineProperty(document.fonts, "ready", {
      configurable: true,
      get: () => {
        document.documentElement.dataset.awaitingGraphFonts = "true";
        return held.promise;
      },
    });
    document.addEventListener(
      "atlas-test-release-fonts",
      () => {
        Object.defineProperty(document.fonts, "ready", {
          configurable: true,
          value: fontReady,
        });
        void fontReady.then(held.resolve);
      },
      { once: true },
    );
  });
  try {
    await page.getByText("Graph", { exact: true }).click();
    await page.waitForFunction(
      () => document.documentElement.dataset.awaitingGraphFonts === "true",
    );
    await read.click();
    await expect(page.getByRole("dialog")).toBeVisible();
  } finally {
    await page.evaluate(() =>
      document.dispatchEvent(new Event("atlas-test-release-fonts")),
    );
  }
  await page.keyboard.press("Escape");
  await expect(read).toBeFocused();
  await expect(page).toHaveURL(list);
});

for (const failedOffset of [0, 12]) {
  test(`a transient error on the ${failedOffset === 0 ? "first" : "next"} page can resume restoring a later Results opener`, async ({
    page,
  }) => {
    await page.clock.install();
    await page.goto("/characters/progression?q=a");
    const results = page.getByRole("list", { name: "Progression subjects" });
    await page.getByRole("button", { name: "More results" }).click();
    const opener = results.locator(":scope > li").nth(12).getByRole("link").first();
    await expect(opener).toBeFocused();
    const href = (await opener.getAttribute("href"))!;
    await opener.click();
    await expect(page.getByRole("link", { name: "Back to results" })).toBeVisible();
    await page.clock.fastForward(301_000);
    let allowRetry = false;
    await page.route("**/api/progression/find", async (route) => {
      if (!allowRetry && route.request().postDataJSON().offset === failedOffset) {
        await route.fulfill({
          status: 503,
          headers: {
            "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
          },
          json: {
            code: "invalid_request",
            message: "Could not restore this page of results.",
          },
        });
      } else {
        await route.continue();
      }
    });
    await page.getByRole("link", { name: "Back to results" }).click();
    const retry = page.getByRole("button", { name: "Retry", exact: true });
    await expect(retry).toBeVisible();
    allowRetry = true;
    await retry.click();
    await expect(opener).toHaveAttribute("href", href);
    await expect(opener).toBeFocused();
  });
}

test("Graph distinguishes persistent selection from keyboard focus in both themes", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Trained in Medicine", exact: true }).click();
  await page.getByText("Graph", { exact: true }).click();
  const node = page.locator(".progression-graph__node[data-selected]");
  const card = node.locator("[data-graph-node]");
  const fullscreen = page.getByRole("button", { name: "Open fullscreen graph" });
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await expect(page.locator("html")).toHaveAttribute("data-theme", scheme);
    const { selection, focus } = atlasPalettes[scheme];
    await card.click();
    await expect(node).toHaveCSS("background-color", cssRgb(selection.background));
    await expect(node).toHaveCSS("border-top-color", cssRgb(selection.border));
    await expect(node).toHaveCSS("outline-color", cssRgb(selection.border));
    await fullscreen.press("Tab");
    await expect(card).toBeFocused();
    await expect(node).toHaveCSS("background-color", cssRgb(selection.background));
    await expect(node).toHaveCSS("outline", "2px solid " + cssRgb(focus));
    await expect(node).toHaveCSS("outline-offset", "-3px");
    await expect(node).toHaveCSS("background-clip", "padding-box");
    await expect(node).toHaveCSS("border-top-color", "rgba(0, 0, 0, 0)");
    await expect(node).toHaveCSS("box-shadow", "none");
    await page.keyboard.press("Shift+Tab");
    await expect(node).toHaveCSS("outline-color", cssRgb(selection.border));
    await expect(node).toHaveCSS("outline-offset", "-2px");
  }
});

test("standalone Graph uses a focused read and returning to List reuses its Overview", async ({
  page,
}) => {
  const reads: string[] = [];
  const details: RecordDetailRequest[] = [];
  page.on("request", (request) => {
    const path = new URL(request.url()).pathname;
    if (path === "/api/records/detail") details.push(request.postDataJSON());
    if (
      path === "/api/records/detail" ||
      decodeURIComponent(path) === "/api/records/classes:YtOm245r8GFSFYeD"
    )
      reads.push("detail");
    if (path === "/api/records/progression") {
      const { read } = request.postDataJSON();
      if (read.kind === "overview" || read.kind === "graph_root") reads.push(read.kind);
      if (
        read.kind === "graph" &&
        read.direction === "incoming" &&
        read.scope === "records"
      )
        reads.push("incoming records");
    }
  });
  await page.goto("/characters/progression?record=classes%3AYtOm245r8GFSFYeD");
  await expect(page.getByRole("heading", { name: "Summoner", level: 1 })).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Class rules", exact: true }),
  ).toBeVisible();
  const mode = page.getByRole("radiogroup", { name: "Progression view" });
  const listOption = mode.getByRole("radio", { name: "List" });
  const graphOption = mode.getByRole("radio", { name: "Graph" });
  await listOption.press("ArrowRight");
  await expect(page).toHaveURL(/view=graph/);
  await expect(graphOption).toBeFocused();
  await expect.poll(() => details.length).toBe(1);
  expect(details[0]).toMatchObject({
    record_key: "classes:YtOm245r8GFSFYeD",
    expected_artifact_generation: expect.any(String),
  });
  await page.keyboard.press("ArrowLeft");
  await expect(listOption).toBeChecked();
  await expect(listOption).toBeFocused();
  await expect(
    page.getByRole("heading", { name: "Advancement by level" }),
  ).toBeVisible();
  expect(reads[0]).toBe("overview");
  expect(reads.slice(1).sort()).toEqual(["detail", "graph_root", "incoming records"]);
  await page.getByRole("link", { name: "Read record", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Summoner" })).toBeVisible();
  expect(details).toHaveLength(2);
  expect(details[1].record_key).toBe(details[0].record_key);
  expect(details[1].expected_artifact_generation).toBeUndefined();
});

test("a prepared Graph leaves focus on the action the user moved to", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classes%3AYtOm245r8GFSFYeD");
  await expect(page.getByRole("heading", { name: "Summoner", level: 1 })).toBeVisible();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/records/progression", async (route) => {
    if (route.request().postDataJSON().read.kind === "graph_root")
      await release.promise;
    await route.continue();
  });
  const mode = page.getByRole("radiogroup", { name: "Progression view" });
  const copy = page.getByRole("button", { name: "Copy progression link" });
  try {
    await mode.getByRole("radio", { name: "List" }).press("ArrowRight");
    await expect(
      page.getByRole("button", { name: "Cancel opening graph" }),
    ).toBeVisible();
    await expect(mode.getByRole("radio", { name: "List" })).toBeChecked();
    await copy.focus();
    release.resolve();
    await expect(page).toHaveURL(/view=graph/);
    await expect(copy).toBeFocused();
  } finally {
    release.resolve();
  }
});

test("recovering from an undrawn Graph moves focus from Show list to List", async ({
  page,
}) => {
  await page.addInitScript(() => {
    let failedLayout: Promise<FontFaceSet> | undefined;
    Object.defineProperty(document.fonts, "ready", {
      configurable: true,
      get: () =>
        (failedLayout ??= Promise.reject(new Error("Graph fonts could not load."))),
    });
  });
  await page.goto(
    "/characters/progression?record=classes%3AYtOm245r8GFSFYeD&view=graph",
  );
  await page.getByRole("button", { name: "Show list", exact: true }).press("Enter");
  await expect(
    page.getByRole("heading", { name: "Advancement by level" }),
  ).toBeVisible();
  const list = page.getByRole("radio", { name: "List", exact: true });
  await expect(list).toBeChecked();
  await expect(list).toBeFocused();
});

test("a class feat jump keeps the subject controls in view on a narrow pane", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 664 });
  await page.goto("/characters/progression?browse=classes");
  await page.getByRole("link", { name: "Fighter", exact: true }).click();
  const back = page.getByRole("link", { name: "Back to results" });
  const mode = page.getByRole("radiogroup", { name: "Progression view" });
  const body = page.locator(".progression-page__main");
  await page.getByRole("button", { name: "On this page", exact: true }).click();
  await page.getByRole("button", { name: "Choices", exact: true }).click();
  const heading = page.getByRole("heading", { name: "Choices", exact: true });
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport();
  await expect
    .poll(() => body.evaluate((element) => element.scrollTop))
    .toBeGreaterThan(0);
  await expect(back).toBeInViewport({ ratio: 1 });
  await expect(mode).toBeInViewport({ ratio: 1 });
});

test("compact section navigation closes when keyboard focus leaves it", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 664 });
  await page.goto("/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4");
  const outline = page.getByRole("navigation", { name: "On this page", exact: true });
  const trigger = outline.getByRole("button", { name: "On this page", exact: true });
  await trigger.press("Enter");
  // Starting proficiencies arrives with the outcome page, after the class outline.
  await expect(
    outline.getByRole("button", { name: "Starting proficiencies", exact: true }),
  ).toBeVisible();
  for (const name of [
    "Advancement by level",
    "Starting proficiencies",
    "Choices",
    "Class archetypes",
  ]) {
    await page.keyboard.press("Tab");
    await expect(outline.getByRole("button", { name, exact: true })).toBeFocused();
  }
  await page.keyboard.press("Tab");
  await expect(
    page.getByRole("button", { name: "Copy progression link" }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(
    page.getByRole("link", { name: "Class rules", exact: true }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(
    page.getByRole("link", { name: "Read record", exact: true }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  const feature = page
    .getByRole("table", { name: "Advancement by level" })
    .getByRole("link", { name: "Reactive Strike", exact: true });
  await expect(feature).toBeFocused();
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  await expect(outline.getByRole("button", { name: "Choices" })).toBeHidden();

  await trigger.press("Enter");
  await expect(trigger).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("radio", { name: "List", exact: true })).toBeFocused();
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
});

test("section navigation transfers focus and closes its popup across pane sizes", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 664 });
  await page.goto("/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4");
  const trigger = page.getByRole("button", { name: "On this page", exact: true });
  const outline = page.getByRole("navigation", { name: "On this page" });
  const destination = outline.getByRole("button", { name: "Choices", exact: true });
  await trigger.click();
  await destination.focus();
  await page.setViewportSize({ width: 1440, height: 1000 });
  await expect(trigger).toHaveCount(0);
  await expect(destination).toBeFocused();
  await page.setViewportSize({ width: 1440, height: 430 });
  await expect(trigger).toBeFocused();
  await expect(trigger).toHaveAttribute("aria-expanded", "false");
  await expect(outline).toHaveCount(1);
  await expect(destination).toBeHidden();
  await page.setViewportSize({ width: 1440, height: 1000 });
  await expect(trigger).toHaveCount(0);
  await expect(
    outline.getByRole("button", { name: "Advancement by level" }),
  ).toBeFocused();
});

test("a cold Graph opens independently of List and retries incoming records locally", async ({
  page,
}) => {
  let listReads = 0;
  let incomingReads = 0;
  await page.route("**/api/records/progression", async (route) => {
    const { read } = route.request().postDataJSON();
    if (read.kind === "overview") listReads++;
    if (
      read.kind === "overview" ||
      (read.kind === "graph" &&
        read.direction === "incoming" &&
        read.scope === "records" &&
        ++incomingReads === 1)
    ) {
      await route.fulfill({
        status: 400,
        json: { code: "invalid_request", message: "Progression data unavailable." },
      });
      return;
    }
    await route.continue();
  });
  await page.goto(
    "/characters/progression?record=feats-srd%3AuVXEZblPRuCyPRua&view=graph",
  );
  await expect(
    page.getByRole("heading", { name: "Bardic Lore", level: 1 }),
  ).toBeVisible();
  const graph = page.locator(".progression-graph__viewport");
  await expect(graph).toBeVisible();
  const incoming = page.getByRole("region", { name: "Initial incoming connections" });
  await expect(incoming).toBeVisible();
  const provider = graph.getByRole("button", {
    name: "Basic Muse's Whispers, Level 4",
  });
  await expect(provider).toHaveCount(0);
  await incoming.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(incoming).toHaveCount(0);
  await expect(graph).toBeVisible();
  // A scoped offer is an explicit branch. Retrying the ordinary incoming
  // records must not insert a provider-to-member shortcut.
  await expect(provider).toHaveCount(0);
  const choices = await openQuick(page, "Bardic Lore");
  await choices.getByRole("textbox").fill("Bard class feats");
  const pool = choices.getByRole("button", {
    name: /^Bard class feats Through Basic Muse's Whispers ·/,
  });
  await pool.click();
  await expect(
    graph.getByRole("button", { name: /^Bard class feats(?:,|$)/ }),
  ).toBeVisible();
  await expect(provider).toHaveCount(0);
  expect(incomingReads).toBe(2);
  expect(listReads).toBe(0);
});

test("a verified equipment subject can open directly in Progression", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=equipment-srd%3A2uHcTZ40oZ62R9gy");
  await expect(
    page.getByRole("heading", { name: "Holy Chain", level: 1 }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  await openQuick(page, "Holy Chain");
  await expect(
    (await quickEntry(page, "Drained")).locator(".progression-graph__next"),
  ).toBeVisible();
});

test("Back restores a later connection page after the query cache expires", async ({
  page,
}) => {
  await simulateLaterMedicinePage(page);
  await page.clock.install();
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Trained in Medicine", exact: true }).click();
  const leads = page.getByRole("region", { name: "Required by" });
  const opener = leads.getByRole("link", {
    name: "Intensified Element Stance",
    exact: true,
  });
  await opener.click();
  await expect(
    page.getByRole("heading", { name: "Intensified Element Stance", level: 1 }),
  ).toBeVisible();
  await page.getByRole("link", { name: "Search", exact: true }).first().click();
  await expect(page).not.toHaveURL(/characters\/progression/);
  await page.clock.fastForward(305_000);
  // The opener saves its outgoing pages with the visit. Only the overview
  // needs to be requested again to restore that saved page after expiry.
  const restored = page.waitForRequest((request) => {
    if (!request.url().endsWith("/api/progression/subject")) return false;
    const { read, key } = request.postDataJSON();
    return read.kind === "overview" && key.includes('"name":"Medicine"');
  });
  await page.goBack();
  await expect(
    page.getByRole("heading", { name: "Intensified Element Stance", level: 1 }),
  ).toBeVisible();
  await page.goBack();
  await restored;
  await expect(opener).toBeFocused();
});

test("shows the declared specialization in List and Graph when the receiving flag differs", async ({
  page,
}) => {
  const clown = "/characters/progression?record=backgrounds%3ADHrzVqB8f1ed3zTk";
  await page.goto(clown + "&view=list");
  await expect(page.getByText("Comedy (preselected)", { exact: true })).toBeVisible();
  await page.goto(clown + "&view=graph");
  const performer = await openQuick(page);
  await performer.getByRole("textbox").fill("Virtuosic Performer");
  await performer
    .getByRole("link", { name: "Preview Virtuosic Performer", exact: true })
    .press("Enter");
  const details = page.getByRole("region", { name: "Connection rule" });
  await expect(
    details.getByText("Comedy (preselected)", { exact: true }),
  ).toBeVisible();
  await expect(details).not.toContainText("Trained in Performance");
});

test("keeps two evolution conditions distinct within one source section", async ({
  page,
}) => {
  for (const title of ["Lantern Beam", "Lantern Strobe"]) {
    await page.goto(
      "/characters/progression?record=heritages%3AWyw1tkO0e199Wm8o&view=graph",
    );
    const picker = await openQuick(page);
    await picker.getByRole("textbox").fill(title);
    const preview = picker.getByRole("link", { name: "Preview " + title, exact: true });
    await expect(
      picker.getByRole("button", { name: /Inspect connection for/ }),
    ).toHaveCount(0);
    await preview.click();
    const details = page.getByRole("region", { name: "Connection rule" });
    await expect(details).toContainText(
      `Granted while you have the ${title} evolution`,
    );
    const link = details.getByRole("link", { name: "Read requirements rule" });
    await expect(link).toHaveAttribute("href", /heritages:Wyw1tkO0e199Wm8o\?at=/);
    await link.click();
    const section = page
      .locator(".prepared-content")
      .filter({ has: page.locator("[data-atlas-passage-target]") });
    await expect(section.getByRole("link", { name: title, exact: true })).toBeVisible();
  }
});

test("keeps compact group jumps on the selected heading and the first entry reachable", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/characters/progression?browse=archetypes");
  const menus = page.locator(".progression-finder__menus");
  await menus
    .getByRole("combobox", { name: "Jump to directory section" })
    .press("Enter");
  await page
    .locator(".ant-select-item-option-content")
    .filter({ hasText: "S–Z" })
    .click();
  const heading = page.getByRole("heading", { name: "S–Z", exact: true });
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport();
  await page.keyboard.press("Tab");
  await expect(
    page
      .getByRole("list", { name: "Other archetypes S–Z", exact: true })
      .getByRole("link")
      .first(),
  ).toBeFocused();
});

test("Natural Ambition aligns access rows and keeps the same order in the outline and compact menu", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3APodajLVxqYSAqVox");
  const source = page.getByRole("region", { name: "Available through", exact: true });
  await expect(
    source.getByRole("link", { name: /^Human feats( · |$)/ }).first(),
  ).toBeVisible();
  await expect(
    source.getByRole("link", { name: "Choose an ancestry feat", exact: true }).first(),
  ).toBeVisible();
  const original = catalogOffer(page, "Choose a class feat");
  await expect(original.locator("xpath=ancestor::li[1]")).toContainText(
    "Leads to 212 options",
  );
  await original.click();
  const outline = page.getByRole("navigation", { name: "On this page" });
  const list = page.locator(".progression-list-reading");
  const headings = list.locator("[data-list-section]");
  await expect(headings).toHaveCount(2);
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 900 });
    if (width === 390)
      await outline.getByRole("button", { name: "On this page" }).click();
    const labels = ["Options", "Available through"];
    for (let i = 0; i < labels.length; i++) {
      await expect(headings.nth(i)).toHaveAccessibleName(labels[i]);
      await expect(
        outline.getByRole("listitem").nth(i).getByRole("button"),
      ).toHaveAccessibleName(labels[i]);
    }
    await outline.getByRole("button", { name: "Options", exact: true }).click();
    await expect(
      list.getByRole("heading", { name: "Options", exact: true }),
    ).toBeFocused();
  }
});

for (const delayed of ["declared_grants", "outcomes"]) {
  test(`a focused declared grant stays visible with delayed ${delayed} and keeps its Graph focus`, async ({
    page,
  }) => {
    const release = Promise.withResolvers<void>();
    const waiting = Promise.withResolvers<void>();
    const settled = Promise.withResolvers<void>();
    await page.route("**/api/records/progression", async (route) => {
      const { read } = route.request().postDataJSON();
      if (read.kind === "graph" && read.direction === "outgoing") {
        if (read.scope === delayed) {
          waiting.resolve();
          await release.promise;
        } else if (read.scope === "outcomes" || read.scope === "declared_grants") {
          const response = await route.fetch();
          await route.fulfill({ response });
          settled.resolve();
          return;
        }
      }
      await route.continue();
    });
    try {
      const params = new URLSearchParams({
        record: "classfeatures:3JLW5vPshsJf3nCY",
        view: "list",
        contributor: "classfeatures:QWXvksGJhOjXbBqi",
        decision: "/system/rules/2/uuid",
        role: "conditional_grants",
        target: "actionspf2e:vO0Y1dVjNfbDyT4S",
      });
      await page.goto("/characters/progression?" + params);
      await Promise.all([waiting.promise, settled.promise]);
      if (delayed === "outcomes")
        await expect(
          page.getByRole("link", { name: "Finish The Job", exact: true }),
        ).toBeVisible();
      const grant = page.getByRole("link", { name: "Vital Shot", exact: true });
      await expect(grant).toBeFocused();
      release.resolve();
      await expect(
        page.getByRole("link", { name: "Finish The Job", exact: true }),
      ).toBeVisible();
      await expect(grant).toHaveCount(1);
      await expect(grant).toBeFocused();
      const caption = page.getByText("Gain the benefit for your way", { exact: true });
      await expect(caption).toHaveCount(1);
      await page.getByText("Graph", { exact: true }).click();
      const grants = page.getByRole("dialog", {
        name: "Add connections for Advanced Deed",
      });
      const sniper = grants.getByRole("region", {
        name: "Advanced Deed with Way of the Sniper",
      });
      const shot = sniper.getByRole("button", { name: /^Vital Shot\b/ });
      await expect(shot).toBeFocused();
      await expect(shot).toBeInViewport();
      await expect(grants.getByRole("button", { name: /^Vital Shot\b/ })).toHaveCount(
        1,
      );
      await expect(sniper.locator(caption)).toHaveCount(1);
    } finally {
      release.resolve();
    }
  });
}

test("navigation keeps focus across toolbar widths and restores the camera after fullscreen", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4&view=graph",
  );
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const canvas = page.locator(".progression-graph__viewport:visible");
  const help = "Graph controls and shortcuts";
  const more = button("Graph navigation");
  await button(help).focus();
  await page.setViewportSize({ width: 390, height: 720 });
  await expect(more).toBeFocused();
  await more.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Find in graph" })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("menuitem", { name: "Show minimap" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(more).toBeFocused();
  await more.press("Enter");
  await page.getByRole("menuitem", { name: help }).click();
  const dialog = page.getByRole("dialog", { name: help });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(more).toBeFocused();
  await page.setViewportSize({ width: 1440, height: 1000 });
  await expect(button("Find in graph")).toBeFocused();
  const root = graphCard(page, "Fighter");
  await root.hover();
  const initial = await graphCamera(canvas);
  await page.mouse.wheel(42, 63);
  await expect
    .poll(() => graphCamera(canvas))
    .toEqual({ ...initial, x: initial.x - 42, y: initial.y - 63 });
  await button("Focus selected").click();
  const previous = button("Previous view");
  await expect(previous).toBeEnabled();
  await button("Open fullscreen graph").click();
  await expect(previous).toBeEnabled();
  await previous.click();
  await expect(previous).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(button("Open fullscreen graph")).toBeVisible();
  await expect
    .poll(() => graphCamera(canvas))
    .toEqual({ ...initial, x: initial.x - 42, y: initial.y - 63 });
});

test("a short touch workspace keeps navigation and graph actions in two rows", async ({
  browser,
  baseURL,
}) => {
  const context = await browser.newContext({
    baseURL,
    hasTouch: true,
    isMobile: true,
    viewport: { width: 320, height: 550 },
    reducedMotion: "reduce",
  });
  try {
    const page = await context.newPage();
    await page.goto(
      "/characters/progression?record=classes%3A8zn3cD6GSmoo1LW4&view=graph",
    );
    const button = (name: string) => page.getByRole("button", { name, exact: true });
    const top = async (name: string) => (await button(name).boundingBox())!.y;
    await expect(button("Graph navigation")).toBeVisible();
    expect(
      Math.abs((await top("Graph navigation")) - (await top("Zoom In"))),
    ).toBeLessThan(4);
    expect(
      Math.abs((await top("Open fullscreen graph")) - (await top("Jump to details"))),
    ).toBeLessThan(4);
    await button("Graph navigation").tap();
    await page.getByRole("menuitem", { name: "Show minimap" }).tap();
    const map = page.getByRole("group", { name: "Graph minimap" });
    await expect(map).toBeInViewport({ ratio: 0.98 });
    await map.tap({ position: { x: 15, y: 15 } });
    await button("Graph navigation").tap();
    await page.getByRole("menuitem", { name: "Hide minimap" }).tap();
    await expect(map).toBeHidden();
  } finally {
    await context.close();
  }
});

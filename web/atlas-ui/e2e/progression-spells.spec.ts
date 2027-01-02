import { expect, test, type Locator, type Page } from "@playwright/test";
import { progressionSearch } from "../src/app/progressionLocation";
import { stringifySearchParams } from "../src/app/urlState";
import { decodeFilterUrl, encodeFilterUrl } from "../src/shared/filters/filterUrl";
import { decodeSearchStateFromParams } from "../src/shared/filters/searchState";

import {
  closeQuick,
  confirmation,
  drawGraph,
  expectPeer,
  followPeer,
  graphCard,
  openQuick,
  quickEntry,
} from "./progressionGraph";

async function movePicker(picker: Locator, direction: "ArrowDown" | "ArrowUp") {
  await picker.press("Enter");
  await expect(picker).toHaveAttribute("aria-expanded", "true");
  await picker.press(direction);
  await picker.press("Enter");
  await expect(picker).toHaveAttribute("aria-expanded", "false");
}

const dream = "classfeatures:8dAm3ULUqaK4N5a7";
const parallel = "feats-srd:KgD26HpSrKyciB8f";
const imaginaryWeapon = "spells-srd:sUr5KCpeE6AXfvPp";
const progression = (key: string, view = "list") =>
  "/characters/progression?record=" + encodeURIComponent(key) + "&view=" + view;

async function expectSpellSearch(page: Page, total: number) {
  await expect(page).toHaveURL(/\/search\?.*filter=/);
  await expect(page).not.toHaveURL(/offer=/);
  await expect(page.getByText(total + " records", { exact: true })).toBeVisible();
}

test("a retired spell link never runs its leftover filter", async ({ page }) => {
  const requests: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/search/page")) requests.push(request.url());
  });
  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: ["spell"] });
  await page.goto("/search?offer=retired&filter=" + filter);
  const recovery = page.getByRole("group", { name: "Link recovery" });
  await expect(recovery).toBeVisible();
  await expect(page.locator("[data-record-key]")).toHaveCount(0);
  expect(requests).toEqual([]);
  await recovery.getByRole("link", { name: "Open Search" }).click();
  await expect(page).not.toHaveURL(/filter=|offer=/);
  await expect(page.getByRole("combobox", { name: "Search records" })).toHaveValue("");
});

test("an ordinary Record group can be restored, edited by key and cleared", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "any_of",
    children: [
      { kind: "compare", field: "record.key", op: "eq", value: dream },
      { kind: "in", field: "record.key", values: [imaginaryWeapon, "actors:Missing"] },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const results = page.locator('[aria-label="Search results"]');
  const keys = () =>
    results
      .locator("[data-record-key]")
      .evaluateAll((nodes) =>
        nodes.map((node) => node.getAttribute("data-record-key")).sort(),
      );
  await expect.poll(keys).toEqual([dream, imaginaryWeapon].sort());
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const drawer = page.getByRole("dialog", { name: "Advanced filters", exact: true });
  await drawer
    .getByRole("button", {
      name: /Remove selected Record unavailable \(actors:Missing\)/,
    })
    .click();
  await drawer
    .getByRole("button", { name: /Remove selected Imaginary Weapon/ })
    .click();
  await expect.poll(keys).toEqual([dream]);
  await drawer.getByRole("button", { name: "Edit Record values" }).last().click();
  const input = page.getByRole("textbox", { name: "Search record choices" });
  await input.fill(parallel);
  await page
    .getByRole("button", {
      name: /^Record: Parallel Breakthrough .*activate to select/,
    })
    .click();
  await expect.poll(keys).toEqual([dream, parallel].sort());
  await page.reload();
  await expect.poll(keys).toEqual([dream, parallel].sort());
  await page.getByRole("button", { name: "Clear filters", exact: true }).click();
  await expect(page).not.toHaveURL(/filter=/);
});

test("equal cantrip counts distinguish prior casting and show the matching benefit", async ({
  page,
}) => {
  const cathartic = "feats-srd:dkuY22d3yLUBcqhq";
  const branches = [
    ["Prepared caster", "Prepare it in addition to your usual cantrips each day."],
    ["Spontaneous caster", "Add it to your repertoire."],
    ["No existing spell slots", "Choose 1 arcane cantrip for your repertoire."],
  ] as const;
  await page.goto(progression(cathartic));
  for (const [label, detail] of branches) {
    const button = page.getByRole("button", { name: label, exact: true });
    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByText(detail, { exact: false })).toBeVisible();
  }
  await page.goto(progression(cathartic, "graph"));
  const picker = await openQuick(page);
  await picker.getByRole("textbox").fill("arcane");
  const scopes = new Set();
  for (const [label] of branches) {
    const title = "Choose 1 arcane cantrip · " + label;
    const row = picker.locator(".progression-graph__quick-row").filter({
      has: page.getByRole("link", { name: "Search spells · " + title, exact: true }),
    });
    await expect(row.locator(".progression-graph__next")).toContainText(label);
    await expect(
      row.getByRole("button", { name: "Preview " + title, exact: true }),
    ).toBeVisible();
    const href = await row.getByRole("link").getAttribute("href");
    const params = new URL(href!, page.url()).searchParams;
    expect(params.has("offer")).toBe(false);
    expect(params.get("filter")).toBeTruthy();
    scopes.add(params.get("filter"));
  }
  expect(scopes.size).toBe(1);
});

test("Parallel Breakthrough uses a different mind and excludes the deeper cantrip", async ({
  page,
}) => {
  await page.goto(progression(parallel));
  const choices = page.getByRole("region", { name: "Spell choices" });
  await expect(choices).toContainText("other than your own");
  await expect(
    choices.getByRole("link", { name: "Read Imaginary Weapon" }),
  ).toBeVisible();
  await expect(choices).not.toContainText("Astral Rain");
  await expect(
    page.getByRole("link", { name: "Read Imaginary Weapon", exact: true }),
  ).toHaveCount(1);

  for (const [provider, spells] of [
    [parallel, ["Figment", "Shield", "Imaginary Weapon"]],
    ["feats-srd:OW3W2vMARiojda7e", ["Figment", "Shield"]],
  ] as const) {
    await page.goto(
      "/search?filter=" +
        encodeFilterUrl({
          kind: "progression_with",
          contributor: dream,
          provider,
          role: "offers",
        }),
    );
    const results = page.getByRole("region", { name: "Search results" });
    await expect(
      page.getByText(spells.length + " records", { exact: true }),
    ).toBeVisible();
    for (const name of spells) {
      await expect(
        results.getByRole("link", { name: new RegExp("^" + name + "\\b") }),
      ).toBeVisible();
    }
    await expect(results).not.toContainText("Astral Rain");
  }
});

test("cantrip pools open editable Search with the relevant tradition and rarity", async ({
  page,
}) => {
  for (const [provider, tradition, common] of [
    ["feats-srd:A7ofsoPva0UtjqrX", "occult", false],
    ["feats-srd:Pat4H0VbmApblZxc", "arcane", false],
    ["feats-srd:oQ6EZRFXbHWCx08C", "arcane", true],
  ] as const) {
    await page.goto(progression(provider));
    const browse = page.getByRole("link", { name: /^Search [0-9]+ spells/ }).first();
    await expect(browse).toBeVisible();
    const count = Number((await browse.innerText()).match(/\d+/)?.[0]);
    await browse.click();
    await expectSpellSearch(page, count);
    const { filter } = decodeSearchStateFromParams(new URL(page.url()).searchParams);
    expect(filter).toEqual(
      expect.objectContaining({
        kind: "all_of",
        children: expect.arrayContaining([
          expect.objectContaining({ kind: "in", field: "kind", values: ["cantrip"] }),
          expect.objectContaining({
            kind: "compare",
            field: "spell.focus",
            op: "eq",
            value: false,
          }),
          expect.objectContaining({
            kind: "set_match",
            field: "spell.traditions",
            op: "includes_any",
            values: [tradition],
          }),
        ]),
      }),
    );
    expect(
      filter?.kind === "all_of" &&
        filter.children.filter((node) => "field" in node && node.field === "rarity"),
    ).toMatchObject(common ? [{ kind: "compare", op: "eq", value: "common" }] : []);
    await expect(
      page.getByRole("region", { name: "Search results" }).getByRole("link").first(),
    ).toBeVisible();
    await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
    await expect(page.getByRole("dialog", { name: "Advanced filters" })).toContainText(
      new RegExp(tradition, "i"),
    );
    await page.keyboard.press("Escape");
    await page.goBack();
    await expect(browse).toBeFocused();
  }
});

const druidCasting = "classfeatures:b8pnRxGuNzG0buuh";
test("the primal list connects fixed and conditional providers and owns the browse action", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 814 });
  await page.goto(progression(druidCasting));
  const casting = page.getByRole("region", { name: "Spellcasting", exact: true });
  const list = casting.getByRole("link", { name: "Primal spells", exact: true });
  await expect(list).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Primal spells", exact: true }),
  ).toHaveCount(1);
  await expect(
    casting.getByRole("link", { name: "Druid Spellcasting", exact: true }),
  ).toHaveCount(0);
  await expect(
    casting.getByRole("link", { name: "Read Druid Spellcasting", exact: true }),
  ).toHaveCount(1);
  await expect(casting).toContainText("common primal spells");
  await expect(casting.locator('a[href^="/search"]')).toHaveCount(0);
  await expect(casting.getByRole("listitem")).toHaveCount(1);
  await list.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Primal spells" }),
  ).toBeFocused();
  const ways = page.getByRole("region", { name: "Available through", exact: true });
  const providers = ways.getByRole("listitem");
  await expect(providers).toHaveCount(4);
  await expect(providers.filter({ hasText: "Druid Spellcasting" })).toBeVisible();
  await expect(providers.filter({ hasText: "Druid Spellcasting" })).not.toContainText(
    "If your",
  );
  for (const [name, source] of [
    ["Sorcerer", "bloodline"],
    ["Witch", "patron"],
    ["Summoner", "eidolon"],
  ]) {
    await expect(providers.filter({ hasText: name + " Spellcasting" })).toContainText(
      "If your " + source + " gives you the primal tradition.",
    );
  }
  const browse = page.getByRole("link", { name: "Browse all primal spells in Search" });
  await browse.press("Enter");
  await expect(page).toHaveURL(/\/search\?/);
  const { filter } = decodeSearchStateFromParams(new URL(page.url()).searchParams);
  expect(filter).toMatchObject({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["cantrip", "spell"] },
      { kind: "compare", field: "spell.focus", op: "eq", value: false },
      {
        kind: "set_match",
        field: "spell.traditions",
        op: "includes_any",
        values: ["primal"],
      },
    ],
  });
  await expect(
    page.getByRole("region", { name: "Search results" }).getByRole("link").first(),
  ).toBeVisible();
  await page.goBack();
  await expect(browse).toBeFocused();
  await expect(providers).toHaveCount(4);
  await ways.getByRole("link", { name: "Sorcerer Spellcasting", exact: true }).click();
  await expect(casting.getByRole("listitem")).toHaveCount(4);
  await expect(
    casting.getByText("Your bloodline determines which spell list you use.", {
      exact: true,
    }),
  ).toHaveCount(1);
  for (const tradition of ["Arcane", "Divine", "Occult", "Primal"]) {
    await expect(
      casting.getByRole("link", { name: tradition + " spells", exact: true }),
    ).toBeVisible();
  }
});

test("a spell offer opens filtered Search and the graph shows only onward paths", async ({
  page,
}) => {
  const visit = page.waitForResponse(
    (r) =>
      r.url().endsWith("/api/progression/subject") &&
      r.request().postDataJSON()?.read?.kind === "spell_paths",
  );
  await page.goto(progression("feats-srd:oQ6EZRFXbHWCx08C"));
  const casting = page.getByRole("region", { name: "Spellcasting", exact: true });
  await expect(casting).toContainText(
    "Prepare 2 cantrips from your spellbook each day.",
  );
  const rule = "Choose 4 common arcane cantrips for your spellbook.";
  await expect(page.getByText(rule, { exact: true })).toHaveCount(1);
  const offer = (await visit).request().postDataJSON();
  const browse = casting.getByRole("link", { name: /^Search [0-9]+ spells/ });
  await browse.click();
  await expectSpellSearch(page, 50);
  await expect(page.locator("[data-record-key]").first()).toBeVisible();
  await page.goBack();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const inspector = page.getByLabel("Selected graph entry");
  await expect(inspector).toContainText(
    "Prepare 2 cantrips from your spellbook each day.",
  );
  await expect(inspector.getByRole("combobox")).toHaveCount(0);
  const picker = await openQuick(page);
  await picker.getByRole("textbox").fill("cantrips");
  await expect(
    picker.getByRole("link", {
      name: "Search spells · Choose 4 common arcane cantrips",
    }),
  ).toHaveAttribute("href", /filter=/);
  await closeQuick(picker);

  // Use the checked visit from the provider read. Search URLs are independent.
  const target = progressionSearch(
    { kind: "requirement", key: offer.key, visit_scope: offer.visit_scope },
    "graph",
  );
  await page.goto("/characters/progression" + stringifySearchParams(target));
  await expect(inspector).toContainText("Through Wizard Dedication");
  await expect(
    inspector.getByRole("link", { name: "Wizard Dedication", exact: true }),
  ).toBeVisible();
  await expect(inspector.getByText(rule, { exact: true })).toBeVisible();
  await expect(
    inspector
      .getByRole("region", { name: "Compare paths" })
      .getByRole("button", {
        name: /^Compare Basic Wizard Spellcasting and Spellbook · Choose 2 rank-1 arcane spells$/,
      })
      .first(),
  ).toBeVisible();
  // The active provider and comparisons are upstream. Only the six
  // cantrips with named prerequisites are drawable downstream.
  await expect(inspector.getByRole("link", { name: "Search 50 spells" })).toBeVisible();
  const menu = await openQuick(page);
  await expect(menu.getByRole("button", { name: "Add 6 for Offers" })).toBeVisible();
  await expect(menu.getByText("Shield", { exact: true })).toBeVisible();
  const provider = await quickEntry(page, "Wizard Dedication");
  await expect(provider).toContainText(rule);
  await drawGraph(page, "Wizard Dedication");
  await expect(graphCard(page, "Wizard Dedication")).not.toContainText("Leads to");
});

test("a spell list is one drawable capability, even when reached from two sources", async ({
  page,
}) => {
  await page.goto(progression(druidCasting, "graph"));
  const nodes = page.locator("[data-graph-node]");
  const list = graphCard(page, "Primal spells");
  await drawGraph(page, "Primal spells");
  await expect(list).toHaveCount(1);
  await list.click();
  const inspector = page.getByLabel("Selected graph entry");
  await expect(
    inspector.getByRole("link", { name: "Browse primal spells" }),
  ).toBeVisible();
  await expect(await quickEntry(page, "Sorcerer Spellcasting")).toContainText(
    "If your bloodline gives you the primal tradition.",
  );
  await drawGraph(page, "Sorcerer Spellcasting");
  await expect(nodes.filter({ hasText: "Sorcerer Spellcasting" })).toHaveCount(1);
  await expect(nodes.filter({ hasText: "Druid Spellcasting" })).toHaveCount(1);
  await expect(list).toHaveCount(1);
  await expect(nodes.filter({ hasText: /Rank [0-9]/ })).toHaveCount(0);
  const legend = page.getByRole("group", { name: "Connection legend" });
  const patterns = new Set<string>();
  for (const name of ["Grant", "Conditional grant"]) {
    const item = legend.getByText(name, { exact: true });
    await expect(item).toBeVisible();
    const pattern = await item.locator("line").getAttribute("stroke-dasharray");
    expect(pattern).toBeTruthy();
    patterns.add(pattern!);
    await expect(
      page.locator(`.x6-edge path[stroke-dasharray="${pattern}"]`).first(),
    ).toBeAttached();
  }
  expect(patterns.size).toBe(2);
});

test("casting totals stay local on narrow screens in class and feature Lists", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of [
    "/records/classes%3A9KiqZVG9r5g8mC4V?record_view=explore&record_tab=progression",
    progression("classfeatures:iXwqJyBsjJNrKJae"),
  ]) {
    await page.goto(path);
    const casting = page.locator(".progression-casting");
    const picker = casting.getByRole("combobox", { name: "Inspect level" });
    await expect(picker).toBeVisible();
    await expect(
      casting.getByRole("link", { name: "Class table", exact: true }),
    ).toHaveCSS("text-decoration-line", "underline");
    const tables = casting.getByRole("table");
    if (path.startsWith("/records/")) {
      await expect(tables).toHaveCount(2);
      await expect(tables.nth(1)).toHaveAccessibleName("Spontaneous apparition spells");
    } else {
      await expect(tables).toHaveCount(1);
      await expect(casting).toContainText("Your conscious mind adds three cantrips");
      await expect(casting).not.toContainText("Mind Over Matter");
    }
    for (const table of await tables.all()) {
      await expect(
        table.getByRole("rowheader", { name: "1", exact: true }),
      ).toBeVisible();
    }
    await picker.press("Enter");
    await picker.press("ArrowUp");
    await picker.press("Enter");
    for (const table of await tables.all()) {
      await expect(
        table.getByRole("rowheader", { name: "20", exact: true }),
      ).toBeVisible();
      await expect(table.locator("tbody tr")).toHaveCount(1);
      await expect(table.getByRole("columnheader", { name: "Rank 10" })).toBeVisible();
      const frame = table.locator("..");
      await frame.evaluate((el) => (el.scrollLeft = el.scrollWidth));
      expect(
        await frame.evaluate((el) =>
          Math.abs(
            el.querySelector("tbody th")!.getBoundingClientRect().left -
              el.getBoundingClientRect().left,
          ),
        ),
      ).toBeLessThanOrEqual(2);
    }
    if (!path.startsWith("/records/"))
      await expect(
        casting.getByRole("cell", { name: /^Level 20, .*Rank 10, 1/ }),
      ).toBeVisible();
    if (!path.startsWith("/records/"))
      await expect(casting).toContainText("Mind Over Matter");
    const notes = casting.locator(".spell-footnote").first();
    await expect(notes).toBeVisible();
    expect(
      await notes.evaluate(
        (el) =>
          el.getBoundingClientRect().top >=
          el.previousElementSibling!.getBoundingClientRect().bottom - 1,
      ),
    ).toBe(true);
    expect(
      await casting.evaluate((el) => el.scrollWidth - el.clientWidth),
    ).toBeLessThanOrEqual(1);
    await expect(
      casting.getByRole("button", { name: /^(Previous|Next) level$/ }),
    ).toHaveCount(0);
    await movePicker(picker, "ArrowUp");
    await expect(tables.first().getByRole("rowheader", { name: "19" })).toBeVisible();
  }
});

test("Explore keeps the Dragon Spit rule with its cantrips in both views", async ({
  page,
}) => {
  await page.goto(
    "/records/feats-srd%3AUsJtnrqWOs7puRZa?record_view=explore&record_tab=progression",
  );
  const rule = page.getByText("Choose one innate arcane cantrip to cast at will.", {
    exact: true,
  });
  const options = page.getByRole("region", { name: "Innate spells", exact: true });
  await expect(rule).toBeVisible();
  await expect(options).toContainText("Electric Arc");
  await expect(rule).toHaveCount(1);
  await page.getByText("Graph", { exact: true }).click();
  await expect(page.getByLabel("Selected graph entry").locator(rule)).toBeVisible();
  const cantrip = await quickEntry(page, "Electric Arc");
  await expect(
    cantrip.getByRole("button", { name: "Electric Arc", exact: true }),
  ).toBeVisible();
  await expect(rule).toHaveCount(1);
});

test("a dedication mind keeps both cantrip decisions without the class spell grants", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:OW3W2vMARiojda7e"));
  const link = (name: string) => page.getByRole("link", { name, exact: true });
  await link("Choose a conscious mind").click();
  await expect(page.getByText("Current path", { exact: true })).toBeVisible();
  const member = page
    .getByRole("region", { name: "Options", exact: true })
    .getByRole("link", { name: "The Tangible Dream", exact: true });
  await expect(member).toHaveAttribute("href", /scope=/);
  await member.click();
  const check = async (area: Locator) => {
    await expect(area).toContainText("Psi Development");
    await expect(area).toContainText("Imaginary Weapon");
    await expect(area).toContainText("Figment");
    await expect(area).toContainText("Shield");
    await expect(area).not.toContainText("Parallel Breakthrough");
    await expect(area).not.toContainText("Psychic class spells");
    await expect(area).not.toContainText("Astral Rain");
  };
  await expect(page.locator("body")).toContainText("Through Psychic Dedication");
  await check(page.locator("body"));
  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.getByLabel("Selected graph entry");
  await expect(inspector.getByRole("group", { name: "Current path" })).toContainText(
    "Through Psychic Dedication",
  );
  const picker = await openQuick(page, "The Tangible Dream");
  await check(picker);
  const first = picker.getByRole("region", {
    name: "Psychic Dedication with The Tangible Dream",
  });
  const second = picker.getByRole("region", {
    name: "Psi Development with The Tangible Dream",
  });
  for (const section of [first, second]) {
    await expect(section.getByText("Figment", { exact: true })).toBeVisible();
    await expect(section.getByText("Shield", { exact: true })).toBeVisible();
  }
  await expect(first.getByText("Imaginary Weapon", { exact: true })).toHaveCount(0);
  await expect(second.getByText("Imaginary Weapon", { exact: true })).toBeVisible();
  await closeQuick(picker);
  await link("View general progression").click();
  await expect(link("View general progression")).toBeHidden();
  const general = await openQuick(page, "The Tangible Dream");
  await general.getByRole("textbox").fill("Astral Rain");
  await expect(
    general.getByRole("region", { name: "Psychic class spells" }),
  ).toContainText("Astral Rain");
  await general.getByRole("textbox").fill("Imaginary Weapon");
  await expect(
    general.getByRole("region", {
      name: "Parallel Breakthrough with The Tangible Dream",
    }),
  ).toContainText("Imaginary Weapon");
});

test("a contribution source covers the picker and returns to the initiating link", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(progression(dream, "graph"));
  const picker = await openQuick(page, "The Tangible Dream");
  const search = picker.getByRole("textbox");
  await search.fill("Imaginary Weapon");
  const source = picker.getByRole("link", {
    name: "Read Psi Development",
    exact: true,
  });
  await source.press("Enter");
  const drawer = page.getByRole("dialog", { name: /^Psi Development/ });
  await expect(drawer).toBeVisible();
  await expect(picker).toHaveJSProperty("inert", true);
  await page.keyboard.press("Escape");
  await expect(source).toBeFocused();
  await expect(search).toHaveValue("Imaginary Weapon");
  await expect(picker).toHaveJSProperty("inert", false);
});

test("the two feat choices and the class grant to Imaginary Weapon stay independent", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(progression(imaginaryWeapon, "graph"));
  const nodes = page.locator("[data-graph-node]");
  const spell = graphCard(page, "Imaginary Weapon");
  const mind = graphCard(page, "The Tangible Dream");
  const providers = [
    ["Parallel Breakthrough", "Psi cantrip"],
    ["Psi Development", "Second psi cantrip"],
  ];
  await expect(spell).toHaveAccessibleName("Imaginary Weapon, Rank 1");
  await expect(mind).toHaveCount(1);
  for (const [provider, decision] of providers) {
    await drawGraph(page, provider, "Imaginary Weapon");
    await expect(graphCard(page, provider)).not.toContainText("Leads to");
    await expect(graphCard(page, decision)).toContainText("With The Tangible Dream");
    await spell.click();
    // Wait for the card inspector to replace the selected connection.
    await expect(
      page.getByLabel("Selected graph entry").getByRole("heading", {
        name: "Imaginary Weapon",
        exact: true,
      }),
    ).toBeVisible();
    await followPeer(page, decision);
    await expectPeer(page, provider);
    await followPeer(page, "Imaginary Weapon");
  }
  for (const [provider, decision] of providers) {
    await graphCard(page, provider).press("Delete");
    const prompt = confirmation(page);
    await expect(prompt).toContainText(provider);
    await expect(prompt).toContainText(decision);
    await expect(prompt).toContainText(/Keeps .*Imaginary Weapon/);
    await prompt.getByRole("button", { name: "Remove 2", exact: true }).click();
    await expect(graphCard(page, provider)).toHaveCount(0);
    await expect(graphCard(page, decision)).toHaveCount(0);
    await expect(spell).toHaveAccessibleName("Imaginary Weapon, Rank 1");
    await expect(mind).toHaveCount(1);
    await expectPeer(page, "The Tangible Dream");
  }
  await expect(nodes).toHaveCount(2);
});

test("Imaginary Weapon previews the exact class or feat route and returns to its book", async ({
  page,
}) => {
  // A link pasted with a literal colon must still return to the original drawing.
  const origin = "/characters/progression?record=" + dream + "&view=graph";
  await page.goto(origin);
  const picker = await openQuick(page, "The Tangible Dream");
  await picker.getByRole("textbox").fill("Imaginary Weapon");
  for (const [source, evidence] of [
    ["Psychic class spells", "Surface psi cantrip · Psychic level 1"],
    ["Parallel Breakthrough with The Tangible Dream", "Different conscious mind"],
    ["Psi Development with The Tangible Dream", "Mind chosen at Psychic Dedication"],
  ]) {
    const section = picker.getByRole("region", { name: source, exact: true });
    await expect(
      section.getByRole("button", { name: /^Imaginary Weapon\b/ }),
    ).toBeVisible();
    const book = section.getByRole("link", {
      name: "Preview Imaginary Weapon",
      exact: true,
    });
    await expect(book).toHaveAttribute("href", "/records/" + imaginaryWeapon);
    await book.click();
    const drawer = page.getByRole("dialog", { name: "Imaginary Weapon", exact: true });
    await expect(
      drawer.getByRole("button", { name: "Cantrip 1: Change rank" }),
    ).toBeVisible();
    const rule = drawer.getByRole("region", { name: "Connection rule" });
    await expect(rule).toContainText(evidence);
    if (source !== "Psychic class spells")
      await expect(rule).toContainText("Level 6 · Rank 1");
    await expect(
      drawer.getByRole("link", { name: "Explore from Imaginary Weapon" }),
    ).toHaveAttribute("href", progression(imaginaryWeapon, "graph"));
    await page.keyboard.press("Escape");
    await expect(page).toHaveURL(origin);
    await expect(book).toBeFocused();
    await expect(picker.getByRole("textbox")).toHaveValue("Imaginary Weapon");
    await expect(graphCard(page, "Imaginary Weapon")).toHaveCount(0);
  }
});

test("named spell routes preserve the source of access and independent ranks", async ({
  page,
}) => {
  await page.goto(progression(dream));
  const automatic = page.getByRole("region", {
    name: "Psychic class spells",
    exact: true,
  });
  for (const [spell, level] of [
    ["Imaginary Weapon", 1],
    ["Astral Rain", 6],
    ["Hologram Cage", 10],
  ] as const) {
    await expect(
      automatic.getByRole("listitem").filter({ hasText: spell }),
    ).toContainText("Psychic level " + level);
  }
  const contributed = page.getByRole("region", { name: "Contributes to", exact: true });
  await expect(contributed).toContainText("Parallel Breakthrough");
  await expect(contributed).toContainText("Psi Development");
  await expect(contributed).not.toContainText("Astral Rain");

  await page.goto(progression("classfeatures:Q1VfQZp49hkhY0HY"));
  const devotion = page
    .getByRole("region", { name: "Choose one devotion spell" })
    .getByRole("listitem");
  await expect(devotion).toHaveCount(3);
  await expect(devotion.filter({ hasText: "Lay on Hands" })).toContainText(
    "must allow heal",
  );
  await expect(devotion.filter({ hasText: "Touch of the Void" })).toContainText(
    "must allow harm",
  );
  await expect(devotion.filter({ hasText: "Shields of the Spirit" })).toBeVisible();
  await expect(devotion.filter({ hasText: "Shields of the Spirit" })).not.toContainText(
    "must allow",
  );

  await page.goto(progression("feats-srd:blMeVamjGz4ODWxq"));
  const arcane = page.getByRole("region", { name: "Innate spells", exact: true });
  await expect(arcane).toContainText("Arcane innate spell · at will · Rank 1");
  await expect(arcane).toContainText("Granted at level 1");
  await expect(arcane).toContainText(
    "Rank 3 if you’re a master in Arcana, or rank 4 if you’re legendary.",
  );

  await page.goto(progression("deities:HtRxo4J3elFteIqu"));
  const entry = page.getByRole("listitem").filter({ hasText: "Never Mind" });
  await expect(entry).toContainText("Cleric spell list · Rank 5");
  await expect(entry).toContainText("Base rank 6");
  await expect(entry).toContainText("does not allow casting below rank 6");
  await entry.getByRole("link", { name: "Never Mind", exact: true }).click();
  await expect(
    page.getByRole("heading", { name: "Never Mind", level: 1 }),
  ).toBeVisible();
  await expect(page.getByText(/^Spell · Rank 6 ·/)).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: "Arazni" })).toContainText(
    "Cleric spell list · Rank 5",
  );
});

test("a checked spell without onward paths stays readable and returns to its five-pick source", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const book = page.getByRole("link", { name: "Search 134 spells", exact: true });
  await book.click();
  await expectSpellSearch(page, 134);
  const results = page.getByRole("region", { name: "Search results" });
  await expect(results.getByText("500 Toads", { exact: true }).first()).toBeVisible();
  await expect(page.getByRole("group", { name: "Spell source" })).toHaveCount(0);
  await page.goBack();
  await expect(book).toBeVisible();
  await expect(page.getByText("Spells used in prerequisites · 6")).toBeVisible();
  await expect(page.getByRole("region", { name: "Options", exact: true })).toHaveCount(
    0,
  );
});

test("a responsive schedule keeps the same occurrence and only follows the active offer", async ({
  page,
}) => {
  const calls: string[] = [];
  page.on("request", (req) => {
    if (req.postData()?.includes("spell_paths")) calls.push(req.url());
  });
  await page.setViewportSize({ width: 1420, height: 920 });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const section = page.locator(".spell-offer").first();
  const row = (level: number) =>
    section.getByRole("button", { name: "Inspect level " + level, exact: true });
  const paths = section.locator(".spell-paths");
  await expect(row(1)).toHaveAttribute("aria-pressed", "true");
  await expect(section.locator("tbody tr")).toHaveCount(20);
  await expect(section.locator(".spell-paths-heading")).toContainText(
    "prerequisites · 6",
  );
  await expect(
    section.locator("tbody tr").first().locator(".spell-additions"),
  ).toHaveText("10 cantrips, 5 rank-1 spells");
  await expect(
    section.locator("tbody tr").nth(2).locator(".spell-additions"),
  ).toHaveText("2 spells of ranks 1–2");
  await expect(section.locator(".spell-return")).toHaveCSS("clip-path", "inset(50%)");
  await expect(
    page.getByRole("link", { name: "Arcane spellcasting", exact: true }),
  ).toHaveCount(0);
  expect(calls).toHaveLength(1);
  await section.getByRole("button", { name: "Cantrips · 10" }).click();
  await expect(section.getByRole("link", { name: "Search 57 spells" })).toBeVisible();
  await row(1).focus();
  const picker = section.getByRole("combobox", { name: "Inspect level" });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(picker).toBeFocused();
  await expect(section.getByRole("button", { name: "Cantrips · 10" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(section.locator("tbody tr")).toHaveCount(1);
  await page.setViewportSize({ width: 1420, height: 920 });
  await expect(row(1)).toBeFocused();
  await expect(section.getByRole("link", { name: "Search 57 spells" })).toBeVisible();
  await row(5).click();
  await expect(section.locator(".spell-paths-heading")).toContainText(
    "prerequisites · 11",
  );
  await expect(
    paths.getByRole("button", { name: /Show all|Prerequisites for/ }),
  ).toHaveCount(0);
  await expect(paths.locator(".spell-use")).toHaveCount(11);
  await expect(paths).toContainText("Rank 3");
  await expect(paths.getByRole("link", { name: "Interweave Dispel" })).toHaveCount(0);
  await expect(
    paths.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
  await expect(paths).toContainText("Spell Trickster Dedication");
  const browse = section.getByRole("link", { name: "Search 424 spells" });
  await browse.click();
  await expectSpellSearch(page, 424);
  await page.goBack();
  await expect(row(5)).toHaveAttribute("aria-pressed", "true");
  await expect(browse).toBeFocused();
  await expect(
    paths.getByRole("link", { name: "Lingering Flames", exact: true }),
  ).toBeVisible();
  await page.setViewportSize({ width: 320, height: 640 });
  await expect(picker).toBeVisible();
  expect(
    await section.evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBeLessThanOrEqual(1);
});

test("compact spell changes identify the previous offer and keep keyboard focus", async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 620 });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const section = page.locator(".spell-offer").first();
  const paths = section.locator(".spell-paths");
  await expect(paths).toBeVisible();
  for (const [name, label] of [
    ["Cantrips · 10", "Rank 1"],
    ["Level 2", "Cantrips"],
  ]) {
    const gate = Promise.withResolvers<void>();
    await page.route(
      "**/api/progression/subject",
      async (route) => {
        await gate.promise;
        await route.continue();
      },
      { times: 1 },
    );
    try {
      if (name === "Level 2")
        await movePicker(
          section.getByRole("combobox", { name: "Inspect level" }),
          "ArrowDown",
        );
      else await section.getByRole("button", { name, exact: true }).press("Enter");
      const previous = section.locator(".spell-previous");
      await expect(previous).toHaveText("Previous · Level 1 · " + label);
      expect(await previous.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(
        true,
      );
      await expect(paths).toHaveAttribute("inert", "");
    } finally {
      gate.resolve();
    }
    await expect(paths).toHaveAttribute("aria-busy", "false");
  }
  await movePicker(section.getByRole("combobox", { name: "Inspect level" }), "ArrowUp");
  await expect(section.getByRole("combobox", { name: "Inspect level" })).toBeFocused();
});

test("a pending, failed or superseded spell read cannot move the picker or reuse stale links", async ({
  page,
}) => {
  await page.setViewportSize({ width: 730, height: 840 });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const section = page.locator(".spell-offer").first();
  const picker = section.getByRole("combobox", { name: "Inspect level" });
  const paths = section.locator(".spell-paths");
  await expect(paths).toBeVisible();
  await picker.press("Enter");
  await picker.press("ArrowDown");
  await picker.press("Enter");
  await expect(
    section.getByRole("rowheader", { name: "2", exact: true }),
  ).toBeVisible();
  await expect(paths).toHaveAttribute("aria-busy", "false");
  const gate = Promise.withResolvers<void>();
  let requested = false;
  await page.route("**/api/progression/subject", async (route) => {
    if (!requested && route.request().postData()?.includes("spell_paths")) {
      requested = true;
      await gate.promise;
      await route.fulfill({
        status: 503,
        headers: {
          "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
        },
        json: { code: "invalid_request", message: "Could not load spell paths." },
      });
    } else await route.continue();
  });
  await section.evaluate((el) => {
    el.closest(".progression-page__main")!.scrollTop = 112;
    // Force a list mutation before the browser dispatches its queued scroll event.
    const marker = document.createComment("pending scroll");
    el.append(marker);
    marker.remove();
  });
  const pane = page.locator(".progression-page__main");
  expect(await pane.evaluate((el) => el.scrollTop)).toBe(112);
  const position = () =>
    section.evaluate((el) => [
      el.querySelector(".spell-picker")!.getBoundingClientRect().top,
      el.querySelector(".spell-slots")!.getBoundingClientRect().top,
    ]);
  const start = await position();
  const firstResult = () =>
    paths
      .locator(".spell-use")
      .first()
      .evaluate((el) => el.getBoundingClientRect().top);
  const resultTop = await firstResult();
  await movePicker(picker, "ArrowDown");
  await expect(paths).toHaveAttribute("inert", "");
  expect(await firstResult()).toEqual(resultTop);
  await expect(section.locator(".spell-paths-heading")).toContainText(
    "Previous · Level 2 · Rank 1",
  );
  expect(await position()).toEqual(start);
  await expect(
    section.getByRole("status", { name: "Checking spell prerequisites…" }),
  ).toBeVisible();
  expect(await position()).toEqual(start);
  expect(await firstResult()).toEqual(resultTop);
  gate.resolve();
  await expect(section.getByRole("alert")).toContainText("Spell paths unavailable");
  expect(await position()).toEqual(start);
  await section.getByRole("button", { name: "Retry" }).click();
  await expect(paths).toHaveAttribute("aria-busy", "false");
  await expect(
    section.getByRole("rowheader", { name: "3", exact: true }),
  ).toBeVisible();
  await expect(section.getByRole("alert")).toHaveCount(0);
  const stale = Promise.withResolvers<void>();
  const settled = Promise.withResolvers<void>();
  await page.route(
    "**/api/progression/subject",
    async (route) => {
      await stale.promise;
      const response = route.request().response();
      await route.continue();
      await (await response)?.finished();
      settled.resolve();
    },
    { times: 1 },
  );
  await movePicker(picker, "ArrowDown");
  await expect(paths).toHaveAttribute("inert", "");
  await movePicker(picker, "ArrowDown");
  await expect(paths).toHaveAttribute("aria-busy", "false");
  stale.resolve();
  await settled.promise;
  await expect(
    section.getByRole("rowheader", { name: "5", exact: true }),
  ).toBeVisible();
  await expect(section.getByRole("link", { name: "Search 424 spells" })).toBeVisible();
});

test("Bard keeps the restricted slot and no ordinary offer on the final levels", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:fEOj0eOBe34qYdAa"));
  const section = page.locator(".spell-offer").first();
  const inspect = (level: number) =>
    section
      .getByRole("button", { name: "Inspect level " + level, exact: true })
      .click();
  await expect(
    section.locator("tbody tr").first().locator(".spell-additions"),
  ).toHaveText("5 cantrips, 2 rank-1 spells");
  await inspect(5);
  await expect(section.locator(".spell-pick")).toContainText("2 rank-3 occult spells");
  await expect(section.getByRole("link", { name: "Search 353 spells" })).toBeVisible();
  await expect(section.locator(".spell-use")).toHaveCount(9);
  await expect(section).toContainText("Interweave Dispel");
  await inspect(6);
  await expect(section.locator(".spell-pick")).toContainText("1 rank-3 occult spell");
  await inspect(19);
  await expect(section.locator(".spell-focus")).toContainText("Magnum Opus");
  await expect(section.getByRole("link", { name: /Search .* spells/ })).toHaveCount(0);
  await inspect(20);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(
    section.getByRole("rowheader", { name: "20", exact: true }),
  ).toBeVisible();
  await expect(section.locator(".spell-paths")).toHaveCount(0);
  await expect(section).toContainText("No ordinary spell picks");
  await expect(
    section.getByRole("cell", { name: /^Level 20, .*Rank 10, 1/ }),
  ).toBeVisible();
});

test("a sparse archetype starts on acquisition without assigning a class level", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:SHUfHzElHZPXJFiP", "list"));
  const section = page.locator(".spell-offer").first();
  await expect(section).toContainText("When you gain a rank-1 slot on acquisition.");
  await expect(
    section.getByText("Add 2 common arcane spells of rank 1 to your spellbook.", {
      exact: true,
    }),
  ).toHaveCount(1);
  await expect(
    section.getByRole("link", { name: "Read Basic Wizard Spellcasting" }),
  ).toHaveCount(1);
  for (const rank of [1, 2, 3])
    await expect(
      section.getByRole("cell", { name: "1 rank-" + rank + " slot", exact: true }),
    ).toBeVisible();
  await expect(section.getByRole("combobox", { name: "Inspect level" })).toHaveCount(0);
  await expect(section.getByRole("button", { name: "On acquisition" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  const middle = section.getByRole("button", { name: "Inspect level 6" });
  await middle.press("Space");
  await expect(middle).toBeFocused();
  await expect(section).toContainText("When you gain a rank-2 slot at level 6.");
  await expect(section).toContainText(
    "Add 2 common arcane spells of rank 2 to your spellbook.",
  );
  await section.getByRole("cell", { name: "1 rank-3 slot" }).click();
  await expect(section).toContainText("When you gain a rank-3 slot at level 8.");
  await expect(
    section.getByRole("button", { name: "Inspect level 8" }),
  ).toHaveAttribute("aria-pressed", "true");
});

test("the selected row and its details heading are reachable in a short window", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1420, height: 490 });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const section = page.locator(".spell-offer").first();
  const row = section.getByRole("button", { name: "Inspect level 19", exact: true });
  await row.click();
  await expect(section.locator(".spell-paths-heading")).toContainText(
    "prerequisites · 15",
  );
  await row.press("ArrowRight");
  const heading = section.getByRole("heading", { name: "Level 19", exact: true });
  await expect(heading).toBeFocused();
  await expect(heading).toBeInViewport({ ratio: 1 });
  await heading.press("Tab");
  const back = section.getByRole("button", { name: "Back to row" });
  await expect(back).toBeFocused();
  await back.press("Enter");
  await expect(row).toBeFocused();
  await expect(row).toBeInViewport({ ratio: 1 });
});

test("short embedded schedules retain the timing when changing tradition", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    "/records/feats-srd%3Ax7vMKBSrxXmfs5C2?record_view=explore&record_tab=progression",
  );
  const area = page.locator(".spell-offer").first();
  const row = area.getByRole("button", { name: "Inspect level 14" });
  await row.press("Enter");
  await expect(area).toContainText("common arcane spells of rank 5");
  await movePicker(
    area.getByRole("combobox", { name: "Explore a tradition" }),
    "ArrowDown",
  );
  await expect(area).toContainText("common divine spells of rank 5");
  await expect(row).toHaveAttribute("aria-pressed", "true");
  await expect(area.getByRole("combobox")).toHaveCount(1);
  expect(
    await area.evaluate((el) => el.scrollWidth - el.clientWidth),
  ).toBeLessThanOrEqual(1);
});

test("a general spell visit keeps named sources separate from spell lists", async ({
  page,
}) => {
  await page.goto(progression("spells-srd:sxQZ6yqTn0czJxVd"));
  const lists = page.locator(".spell-list-links");
  await expect(
    page.getByRole("link", { name: "School of Battle Magic", exact: true }),
  ).toBeVisible();
  await expect(lists).toContainText("Arcane spells");
  await expect(lists).toContainText("Primal spells");
  await expect(page.locator(".spell-offer")).toHaveCount(0);
  await lists.getByText("Arcane spells").click();
  await expect(
    page.getByRole("heading", { name: "Arcane spells", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText("Wizard Spellcasting", { exact: true }).first(),
  ).toBeVisible();
});

test("Divine Font keeps one qualification and shows totals beside linked permissions", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:gblTFUOgolqFS9v4"));
  const capacity = page.locator(".spell-capacity");
  await expect(capacity.getByRole("columnheader")).toHaveText([
    "Level",
    "Total font slots",
  ]);
  await expect(capacity.getByRole("rowheader")).toHaveText(["1", "5", "15"]);
  await expect(capacity.locator("tbody button")).toHaveCount(0);
  const group = page.locator(".named-spells__row");
  await expect(group).toHaveCount(1);
  const [caption, spells] = await group
    .locator(":scope > div")
    .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect()));
  expect(spells.left).toBeCloseTo(caption.left, 0);
  expect(spells.top).toBeGreaterThanOrEqual(caption.bottom - 1);
  await expect(capacity.getByRole("cell")).toHaveText(["4", "5", "6"]);
  await expect(capacity.locator("p")).toHaveCount(1);
  await expect(capacity).toContainText("If both are allowed, choose one");
  for (const name of ["Heal", "Harm"])
    await expect(page.getByRole("link", { name, exact: true })).toBeVisible();
  await page.getByRole("link", { name: "Heal", exact: true }).click();
  await expect(page.getByText("Divine Font", { exact: true }).first()).toBeVisible();
  await expect(page.getByText(/Requires deity permission/).first()).toBeVisible();
  await expect(page.locator(".spell-offer")).toHaveCount(0);
});

test("apparition contributions share terms, with a separate primary vessel", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:M3q0KIyuMvSgUZH7"));
  const roster = page.locator(".named-spells");
  await expect(roster.locator(".named-spells__row")).toHaveCount(10);
  await expect(roster.getByText(/Dispersal removes/)).toHaveCount(1);
  await expect(roster.getByRole("link", { name: "Mist", exact: true })).toBeVisible();
  await expect(page.getByText(/While this apparition is primary/)).toBeVisible();
});

test("class-specific acquisition keeps the right scope and shared benefits", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:iXwqJyBsjJNrKJae"));
  const offer = page.locator(".spell-offer").first();
  await expect(offer).toContainText("Choose 1 rank-1 occult spell");
  await expect(offer).not.toContainText("As a psychic");
  await expect(offer).toContainText("retrain repertoire spells");
  await page.goto(progression("feats-srd:Wz0LLKjEi8GfKloV"));
  await expect(
    page.getByText(/one additional slot at each archetype rank/i),
  ).toHaveCount(1);
  await page.goto(progression("feats-srd:gc24C5CyWgqn1Lbl"));
  const casting = page.getByRole("region", { name: "Spellcasting", exact: true });
  await expect(casting).toContainText(
    "prepare your deity’s spells as divine spells in archetype slots of the appropriate rank",
  );
  await expect(casting.locator(".spell-capacity tbody th")).toHaveText([
    "On acquisition",
    "6",
    "8",
  ]);
  await expect(casting.locator(".spell-capacity tbody td")).toHaveText([
    "1 rank-1 slot",
    "1 rank-2 slot",
    "1 rank-3 slot",
  ]);
  await expect(casting).not.toContainText(/divine font/i);
  await expect(page.locator(".spell-offer")).toHaveCount(0);
});

test("same-rank alternatives identify the class and retain its own terms", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:A7ofsoPva0UtjqrX"));
  const area = page.locator(".spell-alternatives");
  await expect(
    area.getByRole("heading", { name: "Prepared", exact: true }),
  ).toBeVisible();
  await expect(
    area.getByRole("heading", { name: "Spontaneous", exact: true }),
  ).toBeVisible();
  await expect(area.locator(".spell-choices")).toHaveCount(0);
  await expect(area.getByText(/as a cleric, magus, witch or wizard/)).toHaveCount(1);
  await expect(area.locator(".spell-pick")).toHaveCount(4);
  const destinations = new Set();
  for (const name of ["Bard", "Psychic"]) {
    const link = area.getByRole("link", { name: "Search 40 spells · " + name });
    const terms = area.locator(".spell-pick").filter({ hasText: name });
    await expect(terms).toContainText(
      name === "Bard" ? "bard cantrips" : "As a psychic",
    );
    await expect(
      terms.getByText("Choose common spells or others you have access to.", {
        exact: true,
      }),
    ).toHaveCount(1);
    await expect(link).toHaveCSS("text-decoration-line", "underline");
    destinations.add(await link.getAttribute("href"));
  }
  const sorcerer = area.locator(".spell-pick").filter({ hasText: "sorcerer cantrips" });
  await expect(sorcerer).toContainText("Your bloodline determines the tradition.");
  await expect(area.getByText(/oracle cantrips/)).toHaveCount(1);
  for (const branch of [
    "Oracle",
    "Sorcerer · Arcane",
    "Sorcerer · Divine",
    "Sorcerer · Occult",
    "Sorcerer · Primal",
  ]) {
    const search = area.getByRole("link", {
      name: new RegExp("Search [1-9][0-9]* spells · " + branch + "$"),
    });
    await expect(search).toBeVisible();
    await expect(search).toHaveAttribute("href", /.+/);
    destinations.add(await search.getAttribute("href"));
  }
  expect(destinations.size).toBe(4);
  const paths = area
    .locator(".spell-use")
    .first()
    .getByRole("link", { name: "Detect Magic", exact: true });
  await expect(paths).toBeVisible();
  const bard = await paths.getAttribute("href");
  const picker = area.getByRole("combobox", { name: "Paths through" });
  await picker.press("Enter");
  await page.getByText("Psychic", { exact: true }).filter({ visible: true }).click();
  await expect(paths).not.toHaveAttribute("href", bard!);
  await expect(paths).toHaveAttribute("href", /.+/);
  await expect(area.locator(".spell-paths")).toHaveAttribute("aria-busy", "false");
  await expect(page.locator(".record-progression__pool-routes")).toHaveCount(8);
  await expect(
    page.locator(".record-progression__pool-routes a[data-progression-subject]"),
  ).toHaveCount(24);
  const primal = sorcerer.getByRole("link", { name: /Sorcerer · Primal$/ });
  await primal.click();
  await expectSpellSearch(page, 46);
  await page.getByRole("button", { name: "Clear refinements" }).click();
  await expect(
    page.getByRole("button", { name: "Clear Kind", exact: true }),
  ).toBeVisible();
  await expect(page).not.toHaveURL(/offer=/);
  await page.goBack();
  await expect(primal).toBeFocused();
  await expect(area.getByTitle("Psychic", { exact: true })).toBeVisible();
  await expect(paths).not.toHaveAttribute("href", bard!);
  await page.goto(progression("feats-srd:A7ofsoPva0UtjqrX", "graph"));
  const pickerPanel = await openQuick(page);
  await pickerPanel.getByRole("textbox").fill("cantrips");
  const occultSources = new Set();
  for (const name of ["Bard", "Psychic", "Sorcerer"]) {
    const search = pickerPanel.getByRole("link", {
      name: "Search " + name + " spells · Choose 2 occult cantrips",
      exact: true,
    });
    await expect(search).toHaveAttribute("href", /filter=/);
    await expect(
      pickerPanel.getByRole("button", {
        name: "Preview Choose 2 occult cantrips · " + name,
        exact: true,
      }),
    ).toBeVisible();
    occultSources.add(await search.getAttribute("href"));
  }
  expect(occultSources.size).toBe(1);
});

test("a display-only reference keeps the spell and its actual grant distinct", async ({
  page,
}) => {
  await page.goto(progression("familiar-abilities:ReIgBsaM95BTvHpN"));
  const cast = page.getByRole("region", { name: /^Casting options/ });
  const references = page.getByRole("region", { name: /^References/ });
  for (const section of [cast, references])
    await expect(
      section.getByRole("link", { name: "Heal", exact: true }),
    ).toBeVisible();
  await expect(cast).toContainText("Familiar casts on you once per day · One action");
  await expect(cast).toContainText("Requires rank-3 spell slots");
  await expect(cast).not.toContainText("Granted at level");
  await expect(page.getByRole("heading", { name: "Grants", exact: true })).toHaveCount(
    0,
  );
});

test("indirect curriculum spells share one qualification and keep separate targets", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:aObP7lhSmskzLhr6"));
  const grants = page.getByRole("region", { name: /^Granted by the dedication/ });
  await expect(grants.getByText(/Eligible for preparation or repertoire/)).toHaveCount(
    1,
  );
  await expect(grants.getByText(/Granted at level 2/)).toHaveCount(1);
  const spells = grants.locator('a[href*="record=spells-srd"]');
  await expect(spells).toHaveCount(18);
  const targets = await spells.evaluateAll((links) =>
    links.map((link) =>
      new URL((link as HTMLAnchorElement).href).searchParams.get("record"),
    ),
  );
  expect(new Set(targets).size).toBe(18);
});

test("a delayed tradition read keeps sources in place and shows complete named paths", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1420, height: 920 });
  const gate = Promise.withResolvers<void>();
  let called = 0;
  await page.route("**/api/progression/subject", async (route) => {
    if (route.request().postDataJSON()?.read?.kind !== "tradition_spell_paths")
      return route.continue();
    expect(route.request().postDataJSON()).not.toHaveProperty("visit_scope");
    if (++called !== 1) return route.continue();
    await gate.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Could not load spell paths." },
    });
  });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  await page.getByRole("link", { name: "Arcane spells", exact: true }).click();
  const wizard = page.getByRole("link", { name: "Wizard Spellcasting", exact: true });
  await expect(
    page.getByRole("status", { name: "Checking spell prerequisites…" }),
  ).toBeVisible();
  await wizard.focus();
  const start = await wizard.boundingBox();
  await expect(page.locator(".progression-list-outline")).toContainText(
    "Spells used in prerequisites",
  );
  gate.resolve();
  const retry = page.getByRole("button", { name: "Retry" });
  await expect(retry).toBeVisible();
  expect(await wizard.boundingBox()).toEqual(start);
  await retry.click();
  await wizard.focus();
  await expect(page.locator(".spell-use")).toHaveCount(22);
  await expect(wizard).toBeFocused();
  expect(await wizard.boundingBox()).toEqual(start);
  const dispel = page.locator(".spell-use").filter({ hasText: "Interweave Dispel" });
  await expect(dispel).toContainText("Dispel Magic in your spell repertoire");
  await expect(
    dispel.getByRole("link", { name: "Dispel Magic", exact: true }),
  ).toBeVisible();
  await expect(
    dispel.getByRole("link", { name: "Read Interweave Dispel", exact: true }),
  ).toBeVisible();
  const target = dispel.getByRole("link", { name: "Interweave Dispel", exact: true });
  await target.click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Interweave Dispel" }),
  ).toBeVisible();
  await page.goBack();
  await expect(target).toBeFocused();
  expect(called).toBe(2);
});

for (const host of ["standalone", "embedded"]) {
  test(
    host +
      " Wizard keeps one independent learning link and returns to the inspected level",
    async ({ page }) => {
      const wizard = "classfeatures:S6WW4Yyg4XonXGHD";
      await page.goto(
        host === "standalone"
          ? progression(wizard)
          : "/records/" + wizard + "?record_view=explore&record_tab=progression",
      );
      const action = page.getByRole("link", { name: "Learn a Spell", exact: true });
      await expect(action).toHaveCount(1);
      await expect(action).toHaveAttribute(
        "href",
        /records\/actionspf2e(:|%3A)Q5iIYCFdqJFM31GW/,
      );
      const row = page
        .getByRole("button", { name: "Inspect level 5", exact: true })
        .first();
      const link = page
        .getByRole("group", { name: "Spell details" })
        .getByRole("link", { name: /Search [\d,]+ spells/ })
        .first();
      await link.waitFor();
      const before = await link.getAttribute("href");
      const firstPaint = await row.evaluate((button) => {
        button.click();
        return new Promise((resolve) =>
          requestAnimationFrame(() =>
            resolve({
              selected: button.getAttribute("aria-pressed"),
              href: document
                .querySelector('[aria-label="Spell details"] a[href*="filter="]')
                ?.getAttribute("href"),
            }),
          ),
        );
      });
      await expect(link).not.toHaveAttribute("href", before!);
      expect(firstPaint).toEqual({
        selected: "true",
        href: await link.getAttribute("href"),
      });
      await expect(action).toHaveCount(1);
      await expect(
        page.getByText(/On a successful check, you can add an arcane spell/),
      ).toBeVisible();
      await expect(
        page.getByText(
          /Spellcasting rules|Cantrips automatically heighten|Prepare spells from your book in available slots/,
        ),
      ).toHaveCount(0);
      await expect(
        page
          .getByRole("group", { name: "Spell details" })
          .getByRole("link", { name: "Learn a Spell" }),
      ).toHaveCount(0);
      await action.click();
      await expect(page.getByRole("dialog")).toContainText("Critical Failure");
      await page.keyboard.press("Escape");
      await expect(action).toBeFocused();
      await expect(row).toHaveAttribute("aria-pressed", "true");
    },
  );
}
test("reference-only effects leave a readable source without empty headings", async ({
  page,
}) => {
  await page.route("**/api/records/progression", async (route) => {
    const request = route.request().postDataJSON();
    if (!request.list_page || request.read.scope !== "outcomes")
      return route.continue();
    const response = await route.fetch();
    const json = await response.json();
    for (const { route: link } of json.result.page.links)
      link.outcome.presentation.spell_placement = { kind: "reference_only" };
    await route.fulfill({ response, json });
  });
  await page.goto(progression("actionspf2e:Q5iIYCFdqJFM31GW"));
  const body = page.locator(".record-progression").first();
  await expect(body).toContainText("No linked progression is available");
  await expect(body.getByRole("heading", { name: "Spellcasting" })).toHaveCount(0);
  await body.getByRole("link", { name: "Read Learn a Spell", exact: true }).click();
  await expect(page.getByRole("dialog")).toContainText("Critical Failure");
});

test("learning requires instruction, and a successful check uses a previous source", async ({
  page,
}) => {
  await page.goto(progression("actionspf2e:Q5iIYCFdqJFM31GW"));
  await expect(
    page.getByText(
      /Requires the appropriate tradition and skill, instruction or writing/,
    ),
  ).toBeVisible();
  await expect(
    page.getByText(/Success allows learning under your casting source/),
  ).toBeVisible();
  await expect(
    page
      .locator(".spell-changes")
      .getByRole("link", { name: "Learn a Spell", exact: true }),
  ).toHaveCount(0);
});
test("a school keeps its extra preparations and initial pool, and substitution keeps its condition", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:E4GZDMn4DYk6qSEV"));
  await expect(page.getByText(/Prepare 1 additional curriculum cantrip/)).toBeVisible();
  await expect(
    page.getByText(/1 additional curriculum spell per available rank through rank 9/),
  ).toBeVisible();
  await expect(page.getByText(/1 Focus Point.*up to 3 points/)).toBeVisible();
  await expect(page.getByText(/Focus spells heighten to half/)).toHaveCount(0);
  await page.goto(progression("classfeatures:QzWXMCSGNfvvpYgF"));
  await expect(
    page.getByText(/Spend 10 minutes to replace 1 prepared spell/),
  ).toContainText("Interruption leaves the original prepared");
});
test("Bard keeps one source and the Occult list distinguishes additional and alternative requirements", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:fEOj0eOBe34qYdAa"));
  await expect(
    page.getByText(/Learn a heightened version at its own rank/),
  ).toBeVisible();
  const swaps = page.getByText(/When gaining a level and learning spells/);
  await expect(swaps).toContainText("same rank, including a cantrip");
  await expect(swaps).toContainText("during downtime");
  await expect(page.getByText("Spellcasting rules", { exact: true })).toHaveCount(0);
  await expect(page.getByText(/Cantrips automatically heighten/)).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: "Read Bard Spellcasting", exact: true }),
  ).toHaveCount(1);
  await page.getByRole("link", { name: "Occult spells", exact: true }).click();
  await expect(
    page
      .locator("[data-spell-tradition]")
      .getByRole("link", { name: "Browse all occult spells in Search" }),
  ).toBeVisible();
  const rows = page.locator(".spell-use");
  await expect(rows).toHaveCount(17);
  await expect(rows.first()).toContainText("Cantrip Detect Magic");
  await expect(rows.first()).not.toContainText("Also requires");
  const light = rows.filter({ hasText: "Shining Arms" });
  await expect(light).toContainText("Wild Lights");
  await expect(
    light.getByRole("link", { name: "Can cast Light", exact: true }),
  ).toHaveCount(1);
  await expect(light).toContainText("Also requires Spell Trickster Dedication");
  const disguise = rows.filter({ hasText: "Unyielding Disguise" });
  await expect(disguise).toHaveCount(2);
  for (const row of await disguise.all()) {
    await expect(row).toContainText(
      "Can cast Humanoid Form or Can cast Illusory Disguise",
    );
    await expect(row).not.toContainText("Also requires");
  }
});

test("school rules share identical searches and retain different rank and focus filters", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:5rFzX6JK6CXLFxUP"));
  const rules = page.locator(".spell-changes");
  await expect(
    rules.getByRole("link", { name: /Search all six elements/ }),
  ).toHaveCount(1);
  const actions = rules.getByRole("link", { name: /^Search/ });
  await expect(actions).toHaveCount(5);
  const hrefs = await actions.evaluateAll((els) =>
    els.map((el) => el.getAttribute("href")),
  );
  expect(new Set(hrefs).size).toBe(5);
  const focused = rules.getByRole("link", { name: /Search .*rank-3 focus spell/ });
  await focused.click();
  await expect(page).toHaveURL(/search/);
  await page.goBack();
  await expect(focused).toBeFocused();
});

test("a later Finder result survives changing the preferred destination", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  const search = page.getByRole("textbox", { name: "Find a progression subject" });
  await search.fill("spellcasting");
  await expect(
    page.getByRole("link", { name: "Wizard Spellcasting", exact: true }),
  ).toBeVisible();
  const result = page.getByRole("link", {
    name: "Master Wizard Spellcasting",
    exact: true,
  });
  await expect(result).toHaveCount(0);
  await page.getByRole("button", { name: "More results" }).click();
  await expect(result).toHaveAttribute("href", /feats-srd%3APMckhnGYMyiwUNiL/);
  await result.click();
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  await page.getByRole("link", { name: "Back to results" }).click();
  await expect(result).toBeFocused();
});

test("retired casting indexes recover through Find subject in both modes", async ({
  page,
}) => {
  const key = btoa(
    JSON.stringify({
      kind: "capability",
      target: { kind: "spellcasting", tradition: "arcane" },
    }),
  ).replace(/=+$/, "");
  const url = "/characters/progression?requirement=" + key + "&view=list";
  await page.goto(url);
  await expect(
    page.getByText(/This spellcasting overview has been removed/),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Copy progression link" })).toHaveCount(
    0,
  );
  const find = page.getByRole("link", { name: "Find subject", exact: true });
  const search = page.getByRole("textbox", { name: "Find a progression subject" });
  const index = page.getByRole("link", { name: "Arcane spellcasting", exact: true });
  await find.click();
  await search.fill("arcane spellcasting");
  await expect(
    page.getByRole("link", { name: "Wizard Spellcasting", exact: true }),
  ).toBeVisible();
  await expect(index).toHaveCount(0);
  await page.goto(url.replace("view=list", "view=graph"));
  await expect(
    page.getByText(/This spellcasting overview has been removed/),
  ).toBeVisible();
  await expect(page.locator("[data-graph-node]")).toHaveCount(0);
  await find.click();
  await search.fill("arcane spellcasting");
  await expect(index).toHaveCount(0);
  await page.getByRole("link", { name: "Wizard Spellcasting", exact: true }).click();
  await expect(page).toHaveURL(/record=classfeatures%3AS6WW4Yyg4XonXGHD/);
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  await expect(graphCard(page, "Wizard Spellcasting")).toBeVisible();
  await page.getByRole("link", { name: "Back to results" }).click();
  await expect(search).toHaveValue("arcane spellcasting");
  await expect(
    page.getByRole("link", { name: "Wizard Spellcasting", exact: true }),
  ).toBeVisible();
  await expect(index).toHaveCount(0);
});

for (const embedded of [false, true]) {
  test(
    "changing a level preserves the tall List and reading width " +
      (embedded ? "on a record" : "in the finder"),
    async ({ page }) => {
      await page.setViewportSize({ width: 1420, height: 1490 });
      const key = "classfeatures:S6WW4Yyg4XonXGHD";
      await page.goto(
        embedded
          ? "/records/" +
              encodeURIComponent(key) +
              "?record_view=explore&record_tab=progression"
          : progression(key),
      );
      const schedule = page.locator(".spell-offer").first();
      const row = schedule.getByRole("button", {
        name: "Inspect level 7",
        exact: true,
      });
      await expect(schedule.locator(".spell-use")).toHaveCount(6);
      const before = await row.boundingBox();
      await row.click();
      await expect(schedule.locator(".spell-use")).toHaveCount(13);
      await expect(schedule).toContainText(
        "Choose common spells or others you have access to.",
      );
      expect(await row.boundingBox()).toEqual(before);
      await expect(row).toBeFocused();
      await expect(schedule.getByRole("button", { name: /Show all/ })).toHaveCount(0);
      await row.press("ArrowRight");
      await expect(
        schedule.getByRole("heading", { name: "Level 7", exact: true }),
      ).toBeFocused();
      await expect(
        schedule.getByRole("button", { name: "Prerequisites", exact: true }),
      ).toHaveCount(0);
      await expect(
        schedule.getByRole("heading", { name: /Spells used in prerequisites/ }),
      ).toBeVisible();
    },
  );
}

test("late level focus remains visible through both responsive layouts", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1420, height: 920 });
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD"));
  const section = page.locator(".spell-offer").first();
  const last = section.getByRole("button", { name: "Inspect level 20", exact: true });
  await last.click();
  await expect(section.locator(".spell-use")).toHaveCount(15);
  await page.setViewportSize({ width: 390, height: 844 });
  const input = section.getByRole("combobox", { name: "Inspect level" });
  await expect(input).toBeFocused();
  await expect(section.locator(".spell-picker")).toBeInViewport({ ratio: 1 });
  await page.setViewportSize({ width: 1420, height: 920 });
  await expect(last).toBeFocused();
  await expect(last).toBeInViewport({ ratio: 1 });
  await expect(last).toHaveAttribute("aria-pressed", "true");
});

test("Wizard Graph keeps the Search rank independent of drawn paths and compares rank 3", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:S6WW4Yyg4XonXGHD", "graph"));
  const selected = page.getByLabel("Selected graph entry");
  await expect(selected).toContainText("Through dedicated study");
  await expect(selected.getByRole("combobox")).toHaveCount(0);
  await expect(selected).not.toContainText("Starting daily capacity");
  await expect(selected.getByLabel("Spellcasting changes")).toHaveCount(0);
  const menu = await openQuick(page);
  const book = menu.getByRole("region", { name: "Spellbook" });
  await expect(book.getByRole("button", { name: "Add 6 for Spellbook" })).toBeVisible();
  await expect(menu).not.toContainText("Arcane spellcasting");
  const all = book.getByRole("link", { name: "Search for Rank 6 arcane spells" });
  await expect(all).toHaveAttribute("href", /filter=/);
  await expect(book.getByRole("button", { name: /Rank 6/ })).toHaveCount(0);
  await menu.getByRole("button", { name: "Select multiple" }).click();
  await expect(book.getByRole("checkbox")).toHaveCount(7);
  await expect(book).not.toContainText("Rank 6 arcane spells");
  await menu.getByRole("button", { name: "Select multiple" }).click();
  await menu.getByRole("textbox").fill("rank 6");
  await all.press("Enter");
  await expectSpellSearch(page, 65);
  await page.goBack();
  await expect(
    page.getByRole("button", { name: "Add connections for Wizard Spellcasting" }),
  ).toBeFocused();
  await openQuick(page);
  await expect(menu.getByRole("textbox")).toHaveValue("rank 6");
  await expect(all).toBeVisible();
  await menu.getByRole("textbox").fill("arcane");
  await expect(menu).toContainText("Arcane cantrips");
  const third = "Rank 3 arcane spells";
  const link = book.getByRole("link", { name: "Search for " + third });
  const url = await link.getAttribute("href");
  const filter = new URL(url!, page.url()).searchParams.get("filter");
  expect(decodeFilterUrl(filter!)).toMatchObject({
    kind: "all_of",
    children: expect.arrayContaining([
      expect.objectContaining({ field: "spell.rank", op: "eq", value: 3 }),
    ]),
  });
  await drawGraph(page, third);
  await expect(graphCard(page, third)).toHaveAccessibleName(
    /Rank 3 arcane spells, From level 5/,
  );
  await expect(graphCard(page, third)).not.toContainText("used in prerequisites");
  await expect(graphCard(page, third)).toHaveAccessibleDescription("");
  await openQuick(page);
  await expect(link).toHaveAttribute("href", url!);
  await expect(book).toContainText("On graph");
  await expect(book).not.toContainText("0 matches");
  await closeQuick(menu);
  await graphCard(page, third).click();
  await expect(selected).toContainText("ranks 1–3");
  const search = selected.getByRole("link", { name: "Search 134 spells" });
  await expect(search).toBeVisible();
  const compare = selected.getByRole("button", {
    name: /^Compare Basic Wizard Spellcasting/,
  });
  await expect(compare).toHaveCount(1);
  await compare.click();
  await expect(graphCard(page, third)).toHaveCount(2);
  await expect(search).toBeVisible();
  const alternate = graphCard(page, third).and(page.locator('[aria-pressed="false"]'));
  await alternate.click();
  await expect(selected.getByRole("link", { name: "Search 95 spells" })).toBeVisible();
  await graphCard(page, third).and(page.locator('[aria-pressed="false"]')).click();
  await expect(search).toBeVisible();
  await search.click();
  await expectSpellSearch(page, 134);
  await page.goBack();
  await expect(search).toBeFocused();
  await expect(graphCard(page, third)).toHaveCount(2);
  await expect(
    graphCard(page, third).and(page.locator('[aria-pressed="true"]')),
  ).toHaveAccessibleName(/Rank 3 arcane spells, From level 5/);
  const options = await openQuick(page);
  await expect(options).toContainText("Spells used in prerequisites");
  await expect(options).toContainText("Vampiric Feast");
  await drawGraph(page, "Fireball");
  await graphCard(page, "Fireball").click();
  await drawGraph(page, "Lingering Flames");
  await graphCard(page, "Lingering Flames").click();
  await expect(selected).toContainText("Spell Trickster Dedication");
  await expect(graphCard(page, "Can cast Fireball")).toBeVisible();
});

test("an embedded curriculum lets both options be explored despite one shared pick", async ({
  page,
}) => {
  await page.goto(
    "/records/classfeatures%3AE4GZDMn4DYk6qSEV?record_view=explore&record_tab=progression",
  );
  await expect(
    page.getByRole("link", { name: "Earthbind", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(graphCard(page, "School of Battle Magic")).toBeVisible();
  await drawGraph(page, "Earthbind");
  await drawGraph(page, "Fireball");
  await expect(graphCard(page, "Earthbind")).toBeVisible();
  await expect(graphCard(page, "Fireball")).toBeVisible();
  await graphCard(page, "Fireball").click();
  await expect(page).toHaveURL(/records\/classfeatures%3AE4GZDMn4DYk6qSEV/);
  await page.goto(progression("spells-srd:sxQZ6yqTn0czJxVd", "graph"));
  await expect(graphCard(page, "Fireball")).toBeVisible();
  await expect(page.locator("[data-graph-node]")).toHaveCount(1);
  const picker = await openQuick(page);
  await expect(picker).toContainText("Spellbook choices");
  await picker.getByRole("textbox").fill("School of Battle Magic");
  await expect(
    picker.getByText("School of Battle Magic", { exact: true }),
  ).toBeVisible();
  await expect(
    page
      .getByLabel("Selected graph entry")
      .getByRole("region", { name: "Spell sources" }),
  ).toHaveCount(0);
  await picker.getByRole("textbox").fill("Wizard Spellcasting");
  await expect(picker.getByText("Wizard Spellcasting", { exact: true })).toHaveCount(1);
  await expect(
    picker.getByText("Basic Wizard Spellcasting", { exact: true }),
  ).toHaveCount(1);
  await drawGraph(page, "Wizard Spellcasting");
  await expect(graphCard(page, "Rank 3 arcane spells")).toContainText(
    "Through Wizard Spellcasting",
  );
  await expect(page.getByLabel("Selected graph entry")).not.toContainText(
    "Through Fireball",
  );
});

test("Master Wizard Spellcasting keeps Search after all drawable paths are added", async ({
  page,
}) => {
  const owner = "Master Wizard Spellcasting";
  await page.goto(progression("feats-srd:PMckhnGYMyiwUNiL", "graph"));
  const panel = await openQuick(page, owner);
  const book = panel.getByRole("region", { name: "Spellbook" });
  await expect(book.getByRole("button")).toHaveCount(0);
  await expect(book.getByRole("link")).toHaveCount(2);
  await expect(book).toContainText("Normally level 18");
  await expect(book).toContainText("Normally level 20");
  await drawGraph(page, "Master in spellcasting", owner);
  await drawGraph(page, "Wizard archetype feats", owner);
  await openQuick(page, owner);
  await panel.getByRole("textbox").clear();
  await expect(book.getByRole("link")).toHaveCount(2);
  await expect(panel.getByRole("button", { name: "Select multiple" })).toHaveCount(0);
  await expect(page.getByLabel("Selected graph entry")).toContainText(
    "1 rank-8 spell slot",
  );
});

test("unnumbered acquisition remains distinct from later spell upgrades", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:cIClNoUqtX2SGWfz"));
  const picker = page.getByRole("combobox", { name: "Inspect level" });
  const details = page.getByRole("group", { name: "Spell details" });
  await expect(details).toContainText("On acquisition");
  await expect(details).toContainText("rank-4");
  await movePicker(picker, "ArrowDown");
  await expect(details).toContainText("Level 12");
  await movePicker(picker, "ArrowUp");
  await expect(details).toContainText("On acquisition");
});

for (const embedded of [false, true]) {
  test(
    "rebinding a spell schedule retains the level but replaces the offer (" +
      (embedded ? "record" : "standalone") +
      ")",
    async ({ page }) => {
      const key = "classfeatures:gWcN75VNpSZ4FqNb";
      await page.setViewportSize({ width: embedded ? 390 : 1360, height: 900 });
      await page.goto(
        embedded
          ? "/records/" +
              encodeURIComponent(key) +
              "?record_view=explore&record_tab=progression"
          : progression(key),
      );
      const eidolon = page.locator('[data-progression-input="eidolon"]');
      const tradition = page.locator('[data-progression-input="eidolon-tradition"]');
      const details = page.getByRole("group", { name: "Spell details" });
      async function pick(field: Locator, label: string) {
        await field.getByRole("combobox").click();
        await page
          .locator(".ant-select-dropdown:visible")
          .getByText(label, { exact: true })
          .click();
        // A pending edit already shows the requested label with an ellipsis.
        // Wait for the bound field before opening the next menu.
        await expect(field.getByTitle(label, { exact: true })).toBeVisible();
      }
      await expect(eidolon).toBeVisible();
      await expect(details).toBeVisible();
      expect(
        await eidolon.evaluate(
          (field) =>
            !!(
              field.compareDocumentPosition(document.querySelector(".spell-offer")!) &
              Node.DOCUMENT_POSITION_FOLLOWING
            ),
        ),
      ).toBe(true);
      if (embedded) {
        await page.getByRole("combobox", { name: "Inspect level" }).click();
        await page
          .locator(".ant-select-dropdown:visible")
          .getByText("Level 5", { exact: true })
          .click();
      } else {
        await page
          .getByRole("button", { name: "Inspect level 5", exact: true })
          .click();
      }
      await expect(details).toContainText("Level 5");
      await pick(eidolon, "Dragon Eidolon");
      await expect(details).toContainText("Level 5");
      await pick(tradition, "Arcane");
      const arcane = details.getByRole("link", { name: "Search 424 spells" });
      await expect(arcane).toBeVisible();
      const href = await arcane.getAttribute("href");
      await pick(tradition, "Primal");
      await expect(details).toContainText("Level 5");
      const primal = details.getByRole("link", { name: "Search 350 spells" });
      await expect(primal).toBeVisible();
      await expect(primal).not.toHaveAttribute("href", href!);
      await expect(arcane).toHaveCount(0);
      const previous = page.url();
      await primal.click();
      await expectSpellSearch(page, 350);
      await page.goBack();
      await expect(page).toHaveURL(previous);
      await expect(primal).toBeFocused();
      await expect(details).toContainText("Level 5");
      await expect(eidolon.getByTitle("Dragon Eidolon")).toBeVisible();
      await expect(tradition.getByTitle("Primal")).toBeVisible();
      await expect(arcane).toHaveCount(0);
    },
  );
}

test("a Fey repertoire choice keeps the arcane exception on return from Search", async ({
  page,
}) => {
  await page.goto(progression("classfeatures:gWcN75VNpSZ4FqNb"));
  await page.getByRole("combobox", { name: /Explore/ }).click();
  await page.getByText("Primal · Fey", { exact: true }).last().click();
  const browse = page.getByRole("link", { name: "Search 131 spells" });
  await browse.click();
  await expectSpellSearch(page, 131);
  const includes = (field: string, ...values: string[]) => ({
    kind: "set_match",
    field,
    op: "includes_any",
    values,
  });
  const { filter } = decodeSearchStateFromParams(new URL(page.url()).searchParams);
  expect(filter).toMatchObject({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["spell"] },
      { kind: "compare", field: "spell.focus", op: "eq", value: false },
      {
        kind: "any_of",
        children: [
          includes("spell.traditions", "primal"),
          {
            kind: "all_of",
            children: [
              includes("spell.traditions", "arcane"),
              includes("traits", "illusion", "mental"),
            ],
          },
        ],
      },
      { kind: "compare", field: "spell.rank", op: "eq", value: 1 },
    ],
  });
  await page.goBack();
  await expect(browse).toBeFocused();
  await expect(page.getByTitle("Primal · Fey", { exact: true })).toBeVisible();
  const details = page.getByRole("group", { name: "Spell details" });
  await expect(details).toContainText("Repertoire · Choose 1 rank-1 spell");
  const exception = "Arcane illusion or mental spells also qualify.";
  await expect(details).toContainText(exception + " Cast them as primal.");
  expect((await page.getByRole("main").innerText()).split(exception)).toHaveLength(2);
});

test("an embedded Bard rank opens a qualified Search and keeps its record", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(
    "/records/classfeatures%3AfEOj0eOBe34qYdAa?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).click();
  const menu = await openQuick(page);
  await menu.getByRole("textbox").fill("rank 3");
  await menu.getByRole("button", { name: "Preview Rank 3 occult spells" }).click();
  await expect(menu).toContainText("At level 6, add 1 more.");
  await menu.getByRole("button", { name: "Back", exact: true }).click();
  const link = menu.getByRole("link", { name: "Search for Rank 3 occult spells" });
  await expect(link).toHaveAttribute("href", /filter=/);
  await expect(
    menu.evaluate((el) => el.scrollWidth - el.clientWidth),
  ).resolves.toBeLessThanOrEqual(1);
  await link.click();
  await expectSpellSearch(page, 353);
  await page.goBack();
  await expect(page).toHaveURL(/records\/classfeatures%3AfEOj0eOBe34qYdAa/);
  await expect(
    page.getByRole("button", { name: "Add connections for Bard Spellcasting" }),
  ).toBeFocused();
  await openQuick(page);
  await expect(menu.getByRole("textbox")).toHaveValue("rank 3");
});

test("a rank opens ordinary editable filters and returns to its graph", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:PMckhnGYMyiwUNiL", "graph"));
  const menu = await openQuick(page);
  const eighth = menu.getByRole("link", { name: "Search for Rank 8 arcane spells" });
  const source = page.url();
  const popup = page.context().waitForEvent("page");
  await eighth.click({ button: "middle" });
  const copy = await popup;
  try {
    await expectSpellSearch(copy, 23);
    const results = copy.getByRole("region", { name: "Search results" });
    const entries = results.locator("[data-record-key]");
    await expect(entries).toHaveCount(23);
    const keys = () =>
      entries.evaluateAll((rows) =>
        rows.map((row) => row.getAttribute("data-record-key")),
      );
    const original = await keys();
    await copy.getByText("Table", { exact: true }).click();
    await expect(results.getByRole("table", { name: "Search results" })).toBeVisible();
    await expect.poll(keys).toEqual(original);
    await expect(page).toHaveURL(source);
    await expect(eighth).toBeVisible();
  } finally {
    await copy.close();
  }
  await eighth.click();
  await expectSpellSearch(page, 23);
  const original = page.url();
  await expect(page.getByRole("group", { name: "Spell source" })).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(/view=graph/);
  await expect(
    page.getByRole("button", {
      name: "Add connections for Master Wizard Spellcasting",
    }),
  ).toBeFocused();
  await page.goForward();
  await expect(page).toHaveURL(original);
  await page.reload();
  await page.getByRole("button", { name: "Clear refinements" }).click();
  await page.getByRole("button", { name: "Clear Kind", exact: true }).click();
  await expect(page).not.toHaveURL(/filter=|offer=/);
});

test("named spell choices retain their conditions in List and the on-card picker", async ({
  page,
}) => {
  const local = "backgrounds:p6ABkjwqe6gMi5BW";
  await page.goto(progression(local));
  const spells = page.getByRole("region", { name: "Innate spells" });
  await expect(spells).toContainText("Choose one cantrip");
  await expect(
    spells
      .locator("span")
      .filter({ has: page.getByRole("link", { name: "Shield", exact: true }) })
      .last(),
  ).toContainText("Ilsurian");
  await page.goto(progression(local, "graph"));
  const picker = await openQuick(page, "Local Savior");
  await expect(picker).toContainText("Ilsurian");
  await expect(picker).toContainText("Sandpoint");
});

test("common award terms appear once and individual spell conditions follow the links", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:XhblStN7dwnWKmrO"));
  const section = page.getByRole("region", { name: "Repertoire spells" });
  await expect(section.getByText(/Surging Blood Magic/)).toHaveCount(1);
  await expect(section.getByText(/Temporary repertoire spell/)).toHaveCount(1);
  const humanoid = section
    .getByRole("listitem")
    .filter({ has: page.getByRole("link", { name: "Crisis of Faith", exact: true }) });
  const animal = section
    .getByRole("listitem")
    .filter({ has: page.getByRole("link", { name: "Summon Animal", exact: true }) });
  await expect(animal).toContainText("Base rank 1");
  await expect(animal).toContainText("animal or beast");
  await expect(humanoid).toContainText("humanoid");
  await expect(humanoid).not.toContainText("animal or beast");
  await humanoid.getByRole("link", { name: "Crisis of Faith", exact: true }).click();
  const reverse = page.getByRole("region", { name: "Available through" });
  await expect(reverse).toContainText("Surging Blood Magic");
  await expect(reverse).toContainText("humanoid");
  await page.goto(progression("feats-srd:vsSbYfsRTHveef24"));
  const additions = page.getByRole("region", { name: "Spell list additions" });
  await expect(additions.getByText(/Additional options only/)).toHaveCount(1);
  await expect(
    additions.getByRole("link", { name: "Suggestion", exact: true }),
  ).toHaveCount(1);
});

test("one shared use spans several ranks while separate rank allowances stay ordered", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:0UhGmal2reVQVhpQ"));
  const spells = page.getByRole("region", { name: "Innate spells" });
  const rows = spells.locator(".named-spells__row");
  await expect(rows).toHaveCount(2);
  await expect(rows.first()).toContainText("at will");
  await expect(rows.first()).toContainText("Speak with Animals");
  await expect(rows.first().getByRole("link", { name: /^Speak with /i })).toHaveCount(
    1,
  );
  await expect(rows.last()).toContainText("Choose when casting");
  await expect(rows.last().getByRole("link", { name: /^Speak with /i })).toHaveCount(3);
  for (const row of [rows.first(), rows.last()]) {
    const [label, links] = await row
      .locator(":scope > div")
      .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect()));
    expect(links.left).toBeCloseTo(label.left, 0);
    expect(links.top).toBeGreaterThanOrEqual(label.bottom);
  }
  await spells.getByRole("link", { name: "Speak with Plants", exact: true }).click();
  await expect(
    page.getByText("Neighborly Graces", { exact: true }).first(),
  ).toBeVisible();
  await expect(page.getByText(/One shared daily use/).first()).toBeVisible();
  await page.goto(progression("feats-srd:xxvKWQa2olCHoJ03", "graph"));
  const picker = await openQuick(page, "Basic Skysage Divination");
  await expect(picker).toContainText(
    /Rank 1 · Level 4.*Rank 2 · Level 6.*Rank 3 · Level 8/s,
  );
});

test("off-list qualifications leave room for rank actions in the narrow Graph picker", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 745 });
  await page.goto(
    "/records/feats-srd%3AAvfswILmh3BwNbyR?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).first().click();
  const panel = await openQuick(page, "Basic Sorcerer Spellcasting");
  await panel.getByRole("textbox").fill("primal");
  const rank = panel.getByRole("button", { name: /^Rank 2 primal spells/ });
  const row = panel
    .locator(".progression-graph__quick-row")
    .filter({ has: page.getByRole("button", { name: /^Rank 2 primal spells/ }) });
  const calm = row.getByRole("link", { name: "Calm", exact: true });
  await expect(calm).toBeVisible();
  const search = row.getByRole("link", { name: /Search for Rank 2/ });
  await expect(search).toBeInViewport();
  const url = new URL((await search.getAttribute("href"))!, page.url());
  expect(decodeFilterUrl(url.searchParams.get("filter")!)).toMatchObject({
    kind: "all_of",
    children: expect.arrayContaining([
      expect.objectContaining({
        kind: "any_of",
        children: expect.arrayContaining([
          expect.objectContaining({
            field: "record.key",
            values: expect.arrayContaining(["spells-srd:b515AZlB0sridKSq"]),
          }),
        ]),
      }),
    ]),
  });
  const button = await rank.boundingBox();
  expect(button!.width).toBeGreaterThan(120);
  expect((await calm.boundingBox())!.y).toBeGreaterThanOrEqual(
    button!.y + button!.height - 1,
  );
  await search.click();
  await expect(page).toHaveURL(/search.*filter=/);
});

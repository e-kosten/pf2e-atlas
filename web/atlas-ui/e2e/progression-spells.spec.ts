import { expect, test, type Locator } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";
import { decodeSearchStateFromParams } from "../src/shared/filters/searchState";

import { openQuick } from "./progressionGraph";

const dream = "classfeatures:8dAm3ULUqaK4N5a7";
const parallel = "feats-srd:KgD26HpSrKyciB8f";
const progression = (key: string, view = "list") =>
  "/characters/progression?record=" + encodeURIComponent(key) + "&view=" + view;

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
    const browse = page.getByRole("link", {
      name: "Browse " + tradition + " cantrips",
    });
    await expect(browse).toHaveCount(1);
    await browse.click();
    await expect(page).toHaveURL(/\/search\?/);
    const { filter } = decodeSearchStateFromParams(new URL(page.url()).searchParams);
    expect(filter).toMatchObject({
      kind: "all_of",
      children: [
        { kind: "in", field: "kind", values: ["cantrip"] },
        { kind: "compare", field: "spell.focus", value: false },
        { kind: "set_match", field: "spell.traditions", values: [tradition] },
        ...(common ? [{ kind: "compare", field: "rarity", value: "common" }] : []),
      ],
    });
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
  await expect(casting.getByRole("link", { name: "Druid Spellcasting" })).toHaveCount(
    0,
  );
  await expect(casting.locator('a[href^="/search"]')).toHaveCount(0);
  await expect(casting.getByRole("listitem")).toHaveCount(1);
  await list.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Primal spells" }),
  ).toBeFocused();
  const ways = page.getByRole("region", { name: "Available through", exact: true });
  const providers = ways.getByRole("listitem");
  await expect(providers).toHaveCount(4);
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
  const browse = page.getByRole("link", { name: "Browse primal spells" });
  await browse.press("Enter");
  await expect(page).toHaveURL(/\/search\?/);
  const { filter } = decodeSearchStateFromParams(new URL(page.url()).searchParams);
  expect(filter).toMatchObject({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["cantrip", "spell"] },
      { kind: "compare", field: "spell.focus", value: false },
      { kind: "set_match", field: "spell.traditions", values: ["primal"] },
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

test("a scoped spell list retains its path, provider and alternatives in Graph", async ({
  page,
}) => {
  await page.goto(progression("feats-srd:oQ6EZRFXbHWCx08C"));
  const rule = "Add 4 common arcane cantrips of your choice to your spellbook.";
  await expect(
    page.getByText("Prepare 2 cantrips from your spellbook each day.", { exact: true }),
  ).toBeVisible();
  const choices = page.getByRole("region", { name: "Choices", exact: true });
  await expect(choices).toContainText(rule);
  await expect(page.getByText(rule, { exact: true })).toHaveCount(1);
  await choices.getByRole("link", { name: "Arcane spells", exact: true }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Arcane spells" }),
  ).toBeVisible();
  await expect(page.getByText(rule, { exact: true })).toBeVisible();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const inspector = page.getByLabel("Selected graph entry");
  await expect(
    inspector.getByText("Through Wizard Dedication", { exact: true }),
  ).toBeVisible();
  await expect(inspector.getByText(rule, { exact: true })).toBeVisible();
  await expect(
    inspector.getByRole("button", { name: /^Draw Basic Wizard Spellcasting/ }).first(),
  ).toBeVisible();
  await inspector
    .getByRole("button", { name: "Draw Wizard Dedication in graph", exact: true })
    .click();
  await expect(
    page.locator("[data-graph-node]").filter({ hasText: "Wizard Dedication" }),
  ).toContainText("Leads to 68 options");
});

test("a spell list is one drawable capability, even when reached from two sources", async ({
  page,
}) => {
  await page.goto(progression(druidCasting, "graph"));
  const nodes = page.locator("[data-graph-node]");
  const list = nodes.filter({ hasText: /^Primal spells/ });
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await button("Draw Primal spells in graph").click();
  await expect(list).toHaveCount(1);
  await list.click();
  const inspector = page.getByLabel("Selected graph entry");
  await expect(
    inspector.getByRole("link", { name: "Browse primal spells" }),
  ).toBeVisible();
  await expect(inspector).toContainText(
    "If your bloodline gives you the primal tradition.",
  );
  await button("Draw Sorcerer Spellcasting in graph").click();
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

test("casting totals stay local on narrow screens in the class, feature and Graph inspector", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  for (const path of [
    "/records/classes%3A9KiqZVG9r5g8mC4V?record_view=explore&record_tab=progression",
    progression("classfeatures:iXwqJyBsjJNrKJae"),
    progression("classfeatures:iXwqJyBsjJNrKJae", "graph"),
  ]) {
    await page.goto(path);
    const casting = page.locator(".progression-casting");
    const toggle = casting.getByRole("button", {
      name: "Daily cantrips and spell slots",
    });
    await expect(toggle).toBeVisible();
    await toggle.scrollIntoViewIfNeeded();
    await toggle.focus();
    await expect(toggle).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(
      casting.getByRole("link", { name: "Class table", exact: true }).first(),
    ).toHaveCSS("text-decoration-line", "underline");
    const tables = casting.getByRole("table");
    if (path.startsWith("/records/")) {
      await expect(tables).toHaveCount(2);
      await expect(tables.nth(1)).toHaveAccessibleName("Spontaneous apparition spells");
    } else {
      await expect(tables).toHaveCount(1);
      await expect(casting).toContainText("Mind Over Matter");
      await expect(
        casting.getByRole("cell", { name: /^Level 20, .*Rank 10, 1/ }),
      ).toBeVisible();
    }
    const notes = casting.locator(".progression-casting__notes");
    await expect(notes).toBeVisible();
    expect(
      await notes.evaluate((footer) => {
        const frame = footer.previousElementSibling!.querySelector('[role="region"]')!;
        return (
          footer.getBoundingClientRect().top >= frame.getBoundingClientRect().bottom - 1
        );
      }),
    ).toBe(true);
    for (const table of await tables.all()) {
      await expect(table.getByRole("row")).toHaveCount(21);
      const pinned = await table.evaluate((t) => {
        const frame = t.parentElement!;
        frame.scrollTo(frame.scrollWidth, frame.scrollHeight);
        const rect = frame.getBoundingClientRect();
        return {
          horizontal: frame.scrollLeft > 0,
          vertical: frame.scrollTop > 0,
          header: Math.abs(
            t.querySelector("thead th:last-child")!.getBoundingClientRect().top -
              rect.top,
          ),
          level: Math.abs(
            t.querySelector("tbody tr:last-child th")!.getBoundingClientRect().left -
              rect.left,
          ),
        };
      });
      expect(pinned.horizontal && pinned.vertical).toBe(true);
      expect(pinned.header).toBeLessThan(1);
      expect(pinned.level).toBeLessThan(1);
    }
    expect(
      await casting.evaluate((el) => el.scrollWidth - el.clientWidth),
    ).toBeLessThanOrEqual(1);
    await toggle.press("Space");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(tables).toHaveCount(0);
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
  const options = page.getByRole("region", { name: "Options", exact: true });
  await expect(options.locator(rule)).toBeVisible();
  await expect(options).toContainText("Electric Arc");
  await expect(rule).toHaveCount(1);
  await page.getByText("Graph", { exact: true }).click();
  await expect(page.getByLabel("Selected graph entry")).toBeVisible();
  await expect(options.locator(rule)).toBeVisible();
  await expect(options).toContainText("Electric Arc");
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
    await expect(area).toContainText("Through Psychic Dedication");
    await expect(area).toContainText("Psi Development");
    await expect(area).toContainText("Imaginary Weapon");
    await expect(area).toContainText("Figment");
    await expect(area).toContainText("Shield");
    await expect(area).not.toContainText("Parallel Breakthrough");
    await expect(area).not.toContainText("Psychic class spells");
    await expect(area).not.toContainText("Astral Rain");
  };
  await check(page.locator("body"));
  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.locator(".progression-graph__inspector");
  await check(inspector);
  await link("View general progression").click();
  await expect(inspector).toContainText("Psychic class spells");
  await expect(inspector).toContainText("Astral Rain");
  await expect(inspector).toContainText("Parallel Breakthrough");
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
  await page.goto(progression("spells-srd:sUr5KCpeE6AXfvPp", "graph"));
  const nodes = page.locator("[data-graph-node]");
  const spell = nodes.filter({ hasText: /^Imaginary Weapon/ });
  const mind = nodes.filter({ hasText: /^The Tangible Dream/ });
  const providers = ["Parallel Breakthrough", "Psi Development"];
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await expect(spell).toHaveAccessibleName("Imaginary Weapon, Rank 1");
  await expect(mind).toHaveCount(1);
  for (const provider of providers) {
    await button("Draw " + provider + " in graph").click();
    await expect(nodes.filter({ hasText: provider })).toContainText(
      "Leads to 18 options",
    );
    await spell.click();
    await expect(button("Follow " + provider + " in graph")).toBeVisible();
  }
  for (const provider of providers) {
    await button(
      "Remove from graph for " + provider + " with The Tangible Dream",
    ).click();
    await expect(nodes.filter({ hasText: provider })).toHaveCount(0);
    await expect(spell).toHaveAccessibleName("Imaginary Weapon, Rank 1");
    await expect(mind).toHaveCount(1);
    await expect(button("Follow The Tangible Dream in graph")).toBeVisible();
  }
  await expect(nodes).toHaveCount(2);
  await page.goto(progression(dream, "graph"));
  for (const source of ["Psychic class spells", ...providers]) {
    const target = "Imaginary Weapon via " + source;
    await expect(button("Draw " + target + " in graph")).toBeVisible();
    await expect(button("Details for " + target)).toBeVisible();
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
  await expect(devotion.filter({ hasText: "Shields of the Spirit" })).not.toContainText(
    "must allow",
  );

  await page.goto(progression("feats-srd:blMeVamjGz4ODWxq"));
  const arcane = page.getByRole("region", { name: "Fixed grants" });
  await expect(arcane).toContainText("Arcane innate spell at will · Rank 1");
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

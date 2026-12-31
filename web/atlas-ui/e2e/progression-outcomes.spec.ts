import { drawGraph, graphCard, openQuick, closeQuick } from "./progressionGraph";
import { expect, test } from "@playwright/test";
import { catalogOffer, openCatalog } from "./progressionCatalog";
import type { ProgressionRequest, ProgressionView } from "../src/generated/atlas";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

test("finds a possible Expert grant and keeps its explanation in Progression", async ({
  page,
}) => {
  const kinds = encodeFilterUrl({
    kind: "in",
    field: "kind",
    values: ["ancestry_feat"],
  });
  await page.goto("/search?filter=" + kinds);
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Advanced filters" });
  const select = (name: string) =>
    dialog.getByRole("combobox", { name, exact: true }).first();
  await select("Add condition").fill("Grants proficiency");
  await select("Add condition").press("Enter");
  await expect(dialog).not.toContainText(/Each condition matches|indexed outcomes/);
  await expect(select("Duration")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Add duration" }).press("Enter");
  await expect(select("Duration")).toBeFocused();
  await dialog.getByRole("button", { name: "Edit Proficiency values" }).press("Enter");
  await page
    .getByRole("textbox", { name: "Search proficiency choices" })
    .fill("Deception");
  await page.getByRole("button", { name: /^Proficiency: Deception/ }).click();
  await select("Granted rank").click();
  await page
    .getByRole("option", { name: /^Expert/ })
    .first()
    .click();
  await expect(page.getByText("3 records", { exact: true })).toBeVisible();
  await dialog.getByRole("button", { name: "Close", exact: true }).click();
  await page.reload();
  const results = page.getByRole("region", { name: "Search results" });
  const expert = results.getByRole("link", { name: /^Expert Longevity/ });
  await expect(results.getByRole("link", { name: /^Endless Memories/ })).toBeVisible();
  await expect(expert).toBeVisible();
  await expect(results.getByRole("link", { name: /^Memory of Skill/ })).toBeVisible();
  await expect(results).not.toContainText("daily preparations");
  await expert.press("Enter");
  await expect(expert).toBeFocused();
  const open = page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first();
  await expect(open).toBeVisible();
  const explanation = page.getByText(
    "Both benefits last until your next daily preparations.",
    {
      exact: false,
    },
  );
  await expect(explanation).toHaveCount(0);
  await open.press("Enter");
  const section = page.getByRole("region", {
    name: "Proficiencies",
    exact: true,
  });
  await expect(explanation).toBeVisible();
  await expect(explanation).toHaveCount(1);
  await expect(
    section.getByRole("link", { name: /in Deception|in Thievery/ }),
  ).toHaveCount(0);
  const browse = section.getByRole("link", { name: "Browse skills" });
  await expect(browse).toHaveCount(1);
  await expect(browse).toHaveAttribute("href", "/characters/progression");
  await expect(expert).toBeVisible();
  await expect(expert).toHaveAttribute("aria-current", "true");
  await expect(
    page.getByRole("tab", { name: /Progression$/, selected: true }),
  ).toBeFocused();
});

test("navigates from a conditional sense to both permanent and temporary providers", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 814 });
  await page.goto("/characters/progression?record=feats-srd%3A8JyyB66LK0pOpnYv");
  const changes = page.getByRole("region", { name: "Senses" });
  const darkvision = changes.getByRole("link", { name: "Darkvision", exact: true });
  await expect(darkvision).toBeVisible();
  await darkvision.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: /^darkvision$/i }),
  ).toBeFocused();
  const ways = page.getByRole("region", { name: "Available through", exact: true });
  const provider = (name: string) =>
    ways.getByRole("link", { name, exact: true }).locator("xpath=ancestor::li[1]");
  await expect(provider("Acute Vision")).toContainText("Only while raging.");
  await expect(provider("Draconic Sight")).toContainText(
    "If your ancestry already gives you low-light vision.",
  );
  await expect(page.getByText("Standard skill increase")).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Required by" })).toContainText(
    "Defy the Darkness",
  );
});

test("explains Captivator’s single choice once and preserves all four paths", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AIrxtH1BFlUOS0DnQ");
  const section = page.getByRole("region", { name: "Proficiencies" });
  const table = section.getByRole("table", { name: "Choose one skill" });
  await expect(table.getByRole("columnheader")).toHaveText([
    "Skill",
    "If untrained",
    "If trained",
  ]);
  await expect(table.getByRole("rowheader")).toHaveText(["Deception", "Diplomacy"]);
  await expect(
    section.getByRole("link", { name: "Trained in spellcasting" }),
  ).toBeVisible();
  await expect(section.getByRole("link", { name: "Browse skills" })).toHaveCount(0);
  for (const skill of ["Deception", "Diplomacy"]) {
    const row = table
      .getByRole("row")
      .filter({ has: page.getByRole("rowheader", { name: skill, exact: true }) });
    const links = row.getByRole("link");
    await expect(links).toHaveCount(2);
    for (const [index, rank] of ["Trained", "Expert"].entries()) {
      await expect(links.nth(index)).toBeVisible();
      await expect(links.nth(index)).toHaveAccessibleName(rank + " in " + skill);
    }
  }
  await expect(section).not.toContainText("You can choose Deception");
});

test("keeps Lore alternatives and unnumbered acquisition visible before expanding", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AFhCsnHjdIUyKteCM");
  const section = page.getByRole("region", { name: "Proficiencies", exact: true });
  const schedule = section.locator("summary").filter({ hasText: "Astrology Lore" });
  await expect(schedule).toContainText("Lizardfolk Lore");
  await expect(section.getByText("Choose one Lore skill.")).toBeVisible();
  const choices = section.getByRole("table", { name: "Proficiency ranks" });
  await expect(choices).toBeHidden();
  await schedule.press("Enter");
  await expect(choices.getByRole("columnheader")).toHaveText([
    "Character level",
    "Astrology Lore",
    "Lizardfolk Lore",
  ]);
  await expect(
    choices.getByRole("link", { name: "Master in Astrology Lore" }),
  ).toBeVisible();
  await expect(
    choices.getByRole("link", { name: "Master in Lizardfolk Lore" }),
  ).toBeVisible();
  await page.goto("/characters/progression?record=backgrounds%3ArzyRtasSTfHS3e0y");
  await expect(
    section.getByText("Trained when acquired", { exact: true }),
  ).toBeVisible();
  await section.getByText("Boneyard Lore ranks", { exact: true }).press("Enter");
  await expect(
    section.getByRole("table", { name: "Boneyard Lore ranks" }).getByRole("rowheader"),
  ).toHaveText(["When acquired", "Level 3", "Level 7", "Level 15"]);
});

test("shows short inherited ranks inline and opens the full source schedule", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 814 });
  await page.goto("/characters/progression?record=feats-srd%3A3urmaBBJ1obyU90b");
  const section = page.getByRole("region", { name: "Proficiencies", exact: true });
  await expect(section.getByText("Levels 8–14", { exact: true })).toBeVisible();
  await expect(section.getByText("Level 15+", { exact: true })).toBeVisible();
  await expect(section.getByText("Hunting Lore ranks", { exact: true })).toHaveCount(0);
  await expect(section.getByRole("table")).toHaveCount(0);
  for (const rank of ["Master", "Legendary"]) {
    await expect(
      section.getByRole("link", { name: rank + " in Hunting Lore" }),
    ).toHaveText(rank);
  }
  await expect(section).not.toContainText(
    /When acquired|level [37] benefit|(?:Trained|Expert) in Hunting Lore/i,
  );
  for (const [rank, timing] of [
    ["Master", "Master when acquired"],
    ["Legendary", "Legendary at level 15"],
  ]) {
    const link = section.getByRole("link", { name: rank + " in Hunting Lore" });
    await link.press("Enter");
    const provider = page.locator("li.record-progression__relation").filter({
      has: page.getByRole("link", { name: /^Wild Hunter Dedication/ }),
    });
    await expect(provider).toContainText("Level 8");
    await expect(provider).toContainText(timing + " · Through Additional Lore");
    await page.goBack();
    await expect(link).toBeFocused();
  }
  const source = section.getByRole("link", { name: "Additional Lore", exact: true });
  await expect(source).toHaveAttribute(
    "href",
    /progression\?record=feats-srd(?:%3A|:)BocFD2KV0qgUC76x/,
  );
  await source.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Additional Lore", exact: true }),
  ).toBeFocused();
  await expect(section.getByRole("rowheader")).toHaveText([
    "When acquired",
    "Level 3",
    "Level 7",
    "Level 15",
  ]);
  await page.goBack();
  await expect(source).toBeFocused();
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(inspector).toContainText(
    "Master from level 8 · Legendary from level 15",
  );
  await inspector.getByText("Hunting Lore ranks", { exact: true }).click();
  await expect(
    inspector.getByRole("table", { name: "Hunting Lore ranks" }),
  ).toBeVisible();
  await expect(inspector).not.toContainText(
    /level [37] benefit|(?:Trained|Expert) in Hunting Lore/i,
  );
});

test("keeps each clan’s joint awards together with links to all three proficiencies", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AAJHMnoK9Xp1DTj4g");
  const section = page.getByRole("region", { name: "Proficiencies", exact: true });
  const table = section.getByRole("table", { name: "Proficiencies by choice" });
  await expect(table.getByRole("rowheader")).toHaveCount(12);
  await expect(table.getByRole("link")).toHaveCount(36);
  const row = table.getByRole("row").filter({ hasText: "Clan Gelderon" });
  await expect(row.getByRole("link")).toHaveText([
    "Athletics",
    "Nature",
    "Farming Lore",
  ]);
  await expect(section).toContainText("as determined by your GM");
  await expect(section).not.toContainText("Choose one skill.");
  await row.getByRole("link", { name: "Trained in Nature" }).press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Trained in Nature" }),
  ).toBeFocused();
});

test("keeps Ranger’s Nature exception on its own row under starting Skills", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classes%3AYix76sfxrIlltSTJ");
  const section = page.getByRole("region", {
    name: "Starting proficiencies",
    exact: true,
  });
  const skills = section.getByRole("listitem").filter({
    has: page.getByText("Skills", { exact: true }),
  });
  const nature = skills.getByRole("link", { name: "Trained in Nature", exact: true });
  const exception = skills.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Trained in Nature", exact: true }),
  });
  await expect(skills.getByRole("link", { name: "Trained in Survival" })).toBeVisible();
  await expect(exception.getByRole("link")).toHaveText(["Trained in Nature"]);
  await expect(exception).toContainText(
    "Doesn’t apply if you have the Vindicator feature.",
  );
  await expect(section.getByRole("link", { name: "Trained in Nature" })).toHaveCount(1);
  await nature.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Trained in Nature" }),
  ).toBeFocused();
  await page.goBack();
  await expect(nature).toBeFocused();
});

test("lists a shared skill once with the choices and exception that grant it", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classfeatures%3AZHabYxSgYK0XbjhM");
  const section = page.getByRole("region", { name: "Proficiencies" });
  const arcana = section.getByRole("link", { name: "Trained in Arcana", exact: true });
  await expect(arcana).toBeVisible();
  const row = section.getByRole("row").filter({
    has: page.getByRole("link", { name: "Trained in Arcana", exact: true }),
  });
  await expect(row).toContainText("Arcane Dragon, Barrage Dragon");
  await expect(row).toContainText("Sky Dragon (arcane)");
  await expect(row).not.toContainText("Sky Dragon (divine)");
  await expect(
    section.getByRole("row").filter({ hasText: "Trained in Religion" }),
  ).toContainText("Sky Dragon (divine)");
  await expect(section).toContainText(
    "Doesn’t apply if you gained this bloodline through Crossblooded Evolution.",
  );
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const graphRow = page
    .getByRole("complementary", { name: "Selected graph entry" })
    .getByRole("row")
    .filter({ hasText: "Trained in Arcana" });
  await expect(graphRow).toContainText("Arcane Dragon, Barrage Dragon");
  await expect(graphRow).toContainText("Sky Dragon (arcane)");
  await expect(graphRow).not.toContainText("Sky Dragon (divine)");
  await page.getByRole("radio", { name: "List", exact: true }).press("Space");
  await arcana.press("Enter");
  const ways = page.getByRole("region", { name: "Available through", exact: true });
  await expect(
    ways
      .getByRole("listitem")
      .filter({ hasText: "Arcane Dragon" })
      .filter({ hasText: "Barrage Dragon" })
      .first(),
  ).toBeVisible();
});

test("restores a negated temporary grant with its optional control visible", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "not",
    predicate: {
      kind: "exists",
      collection: "proficiency_grants",
      scope_id: "grant",
      predicate: { kind: "compare", field: "duration", op: "eq", value: "temporary" },
    },
  });
  await page.goto("/search?filter=" + filter);
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Advanced filters" });
  await expect(dialog).toContainText("doesn’t match");
  await expect(
    dialog.getByRole("combobox", { name: "Duration", exact: true }),
  ).toBeVisible();
  await expect(dialog).toContainText("Temporary");
  await expect(dialog.getByRole("button", { name: "Add duration" })).toHaveCount(0);
});

test("attribute modifiers keep the exact prerequisite and restore the previous visit", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AIrxtH1BFlUOS0DnQ");
  await page
    .getByRole("link", { name: "Charisma +2", exact: true })
    .first()
    .press("Enter");
  const title = page.getByRole("heading", { name: "Charisma prerequisites", level: 1 });
  await expect(title).toBeFocused();
  const previous = page.url();
  const selector = page.getByRole("combobox", { name: "Required modifier" });
  await expect(page.getByRole("region", { name: "18 records" })).toContainText(
    "Cathartic Mage Dedication",
  );
  await expect(page.getByText("No known connections.")).toHaveCount(0);
  let fail = true;
  const gate = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { key } = route.request().postDataJSON();
    if (fail && key.includes('"minimum":3')) {
      fail = false;
      await gate.promise;
      return route.fulfill({
        status: 400,
        headers: {
          "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
        },
        json: { code: "invalid_request", message: "Subject could not load." },
      });
    }
    return route.fallback();
  });
  await selector.press("ArrowDown");
  await page.getByRole("option", { name: "+3", exact: true }).click();
  await expect(
    page.getByRole("status").filter({ hasText: "Opening Charisma prerequisites" }),
  ).toBeVisible();
  await expect(page.getByRole("region", { name: "18 records" })).toBeVisible();
  await expect(page).toHaveURL(previous);
  gate.resolve();
  await page
    .getByRole("alert")
    .filter({ hasText: "Could not open Charisma prerequisites" })
    .getByRole("button", { name: "Retry" })
    .click();
  await expect(page.getByRole("region", { name: "4 records" })).toBeVisible();
  await expect(page).not.toHaveURL(previous);
  await page.goBack();
  await expect(page).toHaveURL(previous);
  await expect(selector).toBeFocused();
  await expect(page.getByRole("region", { name: "18 records" })).toBeVisible();
});

test("lost connectivity during a modifier change offers one shell retry and keeps the previous visit", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AIrxtH1BFlUOS0DnQ");
  await page.getByRole("link", { name: "Charisma +2", exact: true }).first().click();
  const selector = page.getByRole("combobox", { name: "Required modifier" });
  const original = page.getByRole("region", { name: "18 records" });
  await expect(original).toBeVisible();
  const previous = page.url();
  await page.route("**/api/progression/subject", async (route) => {
    const { key } = route.request().postDataJSON();
    if (key.includes('"minimum":3')) return route.abort();
    return route.fallback();
  });
  const change = async () => {
    await selector.press("ArrowDown");
    await page.getByRole("option", { name: "+3", exact: true }).click();
  };
  await change();
  const alert = page.getByRole("alert");
  await expect(alert).toHaveText(/Unable to connect to Atlas/);
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toHaveCount(1);
  await expect(original).toBeVisible();
  await expect(page).toHaveURL(previous);
  await page.unroute("**/api/progression/subject");
  await alert.getByRole("button", { name: "Retry" }).click();
  await expect(alert).toHaveCount(0);
  await change();
  await expect(page.getByRole("region", { name: "4 records" })).toBeVisible();
});

test("keeps automatic replacements scoped to the affected skill", async ({ page }) => {
  for (const [id, skills, expected] of [
    [
      "1r514EjD9YrZJ5rk",
      ["Crafting", "Thievery"],
      "automatically become trained in Crafting or Thievery",
    ],
    [
      "FhCsnHjdIUyKteCM",
      ["Survival", "Nature", "Occultism"],
      "Survival and either Nature or Occultism",
    ],
  ] as const) {
    await page.goto("/characters/progression?record=feats-srd%3A" + id);
    const section = page.getByRole("region", { name: "Proficiencies", exact: true });
    await expect(section).toContainText(expected);
    // The separate Lore schedule can have its own choice prompt.
    expect((await section.innerText()).split("Browse skills")[0]).not.toContain(
      "Choose one skill.",
    );
    for (const skill of skills)
      await expect(
        section.getByRole("link", { name: "Trained in " + skill, exact: true }),
      ).toHaveCount(1);
    await expect(
      section.getByRole("link", { name: "Browse skills", exact: true }),
    ).toHaveCount(1);
    await expect(section).not.toContainText("disagree");
    await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
    const inspector = page
      .getByRole("complementary", { name: "Selected graph entry" })
      .getByRole("region", { name: "Proficiencies", exact: true });
    await expect(inspector).toContainText(expected);
    await expect(inspector).not.toContainText("disagree");
    await expect(
      inspector.getByRole("link", { name: "Browse skills", exact: true }),
    ).toHaveCount(1);
    await page.getByRole("radio", { name: "List", exact: true }).press("Space");
    await expect(section).toContainText(expected);
  }
});

test("keeps a replacement pair together and independent choices separate in List and Graph", async ({
  page,
}) => {
  for (const [id, main, other] of [
    [
      "jTOxxy19o2VRJTbH",
      "Choose two different skills",
      "two other skills you’re trained in",
    ],
    [
      "bCWieNDC1CD35tin",
      "Become trained in one skill.",
      "already trained in both Stealth and Thievery",
    ],
  ] as const) {
    await page.goto("/characters/progression?record=feats-srd%3A" + id);
    const section = page.getByRole("region", { name: "Proficiencies", exact: true });
    await expect(section).toContainText(main);
    await expect(section).toContainText(other);
    await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
    const inspector = page
      .getByRole("complementary", { name: "Selected graph entry" })
      .getByRole("region", { name: "Proficiencies", exact: true });
    await expect(inspector).toContainText(main);
    await expect(inspector).toContainText(other);
    await expect(
      inspector.getByRole("link", { name: "Browse skills", exact: true }),
    ).toHaveCount(1);
    await page.getByRole("radio", { name: "List", exact: true }).press("Space");
    await expect(section).toContainText(main);
  }
});

test("an open skill choice links once to Skills and restores the opener on Back", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto("/characters/progression?record=feats-srd%3ARfyhlyql1GSoDkI2");
  const skills = page.getByRole("region", { name: "Proficiencies" });
  const destination = skills.getByRole("link", { name: "Browse skills", exact: true });
  await expect(destination).toHaveCount(1);
  await expect(destination).not.toHaveAttribute("aria-current", "page");
  await expect(skills.getByRole("link", { name: /Trained in/ })).toHaveCount(0);
  await destination.press("Enter");
  await expect(
    page.locator(".progression-finder__menus .ant-select").first(),
  ).toHaveText("Skills");
  await expect(page.getByRole("link", { name: "Expert in Deception" })).toBeVisible();
  await page.goBack();
  await expect(destination).toBeFocused();
  expect(
    await skills.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
});

test("a grant-only page stays visible while loading its named Lore continuation", async ({
  page,
}) => {
  const key = "feats-srd:QnB5ArlO4wlRXQ2E";
  const release = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<void>();
  let next: ProgressionView | undefined;
  await page.route("**/api/records/progression", async (route) => {
    const { record_key, read }: ProgressionRequest = route.request().postDataJSON();
    if (
      record_key !== key ||
      read.kind !== "graph" ||
      read.direction !== "outgoing" ||
      read.scope !== "outcomes"
    )
      return route.continue();
    if (read.offset === 0) {
      const response = await route.fetch();
      const view: ProgressionView = await response.json();
      if (view.result.kind !== "graph") throw new Error("Expected a page of grants");
      const { page } = view.result;
      const first = page.grants?.find((grant) => grant.browse_skills);
      if (!first) throw new Error("Expected an open skill choice");
      const remaining = page.grants?.filter((grant) => grant !== first);
      if (!remaining?.length) throw new Error("Expected a nonempty Lore continuation");
      next = {
        ...view,
        result: {
          ...view.result,
          offset: 1,
          page: { ...page, grants: remaining },
        },
      };
      return route.fulfill({
        response,
        json: {
          ...view,
          result: {
            ...view.result,
            page: { grants: [first], links: [], dependents: [], next_offset: 1 },
          },
        },
      });
    }
    if (read.offset !== 1 || !next) return route.continue();
    requested.resolve();
    await release.promise;
    return route.fulfill({
      json: next,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
    });
  });
  try {
    await page.goto("/characters/progression?record=" + encodeURIComponent(key));
    const section = page.getByRole("region", { name: "Proficiencies", exact: true });
    const browse = section.getByRole("link", { name: "Browse skills" });
    const lore = section.getByRole("link", { name: /Pathfinder Society Lore/ });
    await expect(browse).toHaveCount(1);
    await requested.promise;
    await expect(browse).toBeVisible();
    await expect(lore).toHaveCount(0);
    release.resolve();
    await expect(lore).toHaveCount(2);
    await expect(browse).toHaveCount(1);
    await expect(section.getByRole("table")).toHaveCount(2);
  } finally {
    release.resolve();
  }
});

test("Tome shows both picks in one schedule and offers the Skills directory", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto("/characters/progression?record=classfeatures%3AoADE2kM43wpF7MT5");
  const skills = page.getByRole("region", { name: "Proficiencies" });
  const table = skills.getByRole("table", { name: "Temporary skill ranks" });
  await expect(table.getByRole("rowheader")).toHaveText([
    "Daily preparations",
    "Level 3",
    "Level 5",
    "Adept · Level 7 or later",
    "Adept · Level 9",
    "Paragon · Level 17 or later",
  ]);
  await expect(table.getByRole("row").last().getByRole("cell")).toHaveText([
    "Legendary",
    "Legendary",
  ]);
  await expect(table.getByRole("link", { name: /Read .*Adept/i })).toBeVisible();
  await expect(table.getByRole("link", { name: /Read .*Paragon/i })).toBeVisible();
  await expect(skills).toContainText(/on your person/i);
  await expect(skills).toContainText(/daily preparations/i);
  await expect(skills.getByRole("link", { name: "Browse skills" })).toHaveCount(1);
  await expect(skills.getByRole("link", { name: /in Deception/ })).toHaveCount(0);
  expect(
    await skills.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
});

test("Dongun Education uses named Lore links and a shared schedule", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto("/characters/progression?record=feats-srd%3AqvxHGcOUYVG7Tqt4");
  const skills = page.getByRole("region", { name: "Proficiencies" });
  await expect(skills.getByRole("table")).toHaveCount(1);
  for (const level of [2, 7, 15])
    await expect(skills.getByRole("table")).toContainText("Level " + level);
  await expect(skills).not.toContainText(/Level 1\b/);
  await expect(skills.getByRole("link", { name: "Browse skills" })).toHaveCount(0);
  for (const name of ["Engineering", "Explosive", "Firearm"])
    await expect(
      skills.getByRole("link", { name: "Expert in " + name + " Lore", exact: true }),
    ).toHaveCount(1);
  expect(
    await skills.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
});

test("an open grant keeps only the selected skill route in Graph", async ({ page }) => {
  await page.goto("/characters/progression");
  await page.getByRole("link", { name: "Expert in Deception", exact: true }).click();
  const direct = page.getByRole("region", { name: "Available through", exact: true });
  const broad = page.getByRole("region", {
    name: "Available through a skill choice",
    exact: true,
  });
  await direct.getByRole("button", { name: /^Feats ·/ }).click();
  await broad.getByRole("button", { name: /^Feats ·/ }).click();
  await expect(direct).toContainText("Captivator Dedication");
  await expect(direct).not.toContainText("Memory of Skill");
  await expect(
    broad.getByRole("link", { name: "Memory of Skill", exact: true }),
  ).toHaveCount(1);
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const entry = page.getByRole("complementary", { name: "Selected graph entry" });
  await drawGraph(page, "Memory of Skill", "Expert in Deception");
  await graphCard(page, "Memory of Skill").click();
  const skills = entry.getByRole("region", { name: "Proficiencies", exact: true });
  await expect(skills.getByRole("link", { name: "Browse skills" })).toHaveCount(1);
  await expect(skills.getByText("The benefit lasts for 1 minute.")).toHaveCount(1);
  const picker = await openQuick(page, "Memory of Skill");
  await picker.getByRole("textbox").fill("Acrobatics");
  await expect(picker.getByText("No matching connections")).toBeVisible();
  await closeQuick(picker);
  await entry.getByRole("button", { name: "Inspect connections" }).click();
  const connections = page.getByRole("dialog", { name: "Connections", exact: true });
  await expect(
    connections.getByRole("button", { name: "Follow Expert in Deception in graph" }),
  ).toBeVisible();
  await connections
    .getByRole("button", { name: "Details for Expert in Deception", exact: true })
    .click();
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details).toContainText("Expert in Deception");
  await expect(details).toContainText("Memory of Skill");
  await expect(details).toContainText("The benefit lasts for 1 minute.");
  await expect(details).toContainText(
    "You can choose Deception if you’re trained in it.",
  );
});

test("Timing fits a narrow drawer and keeps legacy level comparisons separate", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 780 });
  const filter = (field: string) =>
    encodeFilterUrl({
      kind: "all_of",
      children: [
        { kind: "in", field: "kind", values: ["ancestry_feat"] },
        {
          kind: "exists",
          collection: "proficiency_grants",
          scope_id: "grant",
          predicate: {
            kind: "all_of",
            children: [
              { kind: "compare", field: "subject", op: "eq", value: "deception" },
              { kind: "compare", field: "rank", op: "gte", value: "trained" },
              { kind: "compare", field: "selection", op: "eq", value: "open" },
              { kind: "compare", field, op: "lte", value: 9 },
            ],
          },
        },
      ],
    });
  for (const legacy of [false, true]) {
    await page.goto(
      "/search?limit=100&filter=" + filter(legacy ? "level" : "earliest_level"),
    );
    if (!legacy) {
      const results = page.getByRole("region", { name: "Search results" });
      for (const name of [
        "Android Lore",
        "Old Soul",
        "Gildedsoul",
        "Elemental Lore",
        "Lizardfolk Lore",
      ]) {
        await expect(
          results.getByRole("link", { name: new RegExp("^" + name) }),
        ).toBeVisible();
      }
    } else {
      await expect(page.getByText("0 results", { exact: true }).first()).toBeVisible();
    }
    await page
      .getByRole("button", { name: /^Filters/ })
      .first()
      .click();
    await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
    const drawer = page.getByRole("dialog", { name: "Advanced filters" });
    if (legacy) {
      await expect(
        drawer.getByRole("textbox", { name: "Explicit stage level" }),
      ).toHaveValue("9");
      continue;
    }
    const input = drawer.getByRole("textbox", { name: "Earliest level" });
    await input.fill("");
    await expect(input).toBeFocused();
    await input.fill("5");
    const timing = drawer.getByRole("combobox", { name: "Timing", exact: true });
    await timing.click();
    const option = page.getByRole("option", { name: "When acquired", exact: true });
    await expect(option).toBeVisible();
    expect(
      await option
        .locator(".ant-select-item-option-content")
        .evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
    ).toBeTruthy();
    expect(
      await timing.evaluate((node) => node.closest('[title="Query builder"]') === null),
    ).toBeTruthy();
    await option.click();
    await expect(input).toHaveCount(0);
    await expect(drawer.getByTitle("When acquired", { exact: true })).toBeVisible();
  }
});

test("temporary skill choices share one explanation across all starting ranks", async ({
  page,
}) => {
  for (const [key, summary] of [
    ["feats-srd:7UDWeLq8OAL04gHR", "The benefit lasts for 1 minute."],
    ["feats-srd:aprpqUlRpRVXwAJv", "You also gain a temporary skill feat"],
  ] as const) {
    await page.goto("/characters/progression?record=" + encodeURIComponent(key));
    const skills = page.getByRole("region", { name: "Proficiencies", exact: true });
    await expect(skills.getByText(summary, { exact: false })).toHaveCount(1);
    await expect(skills).toContainText(/untrained/i);
    await expect(skills).toContainText(/expert/i);
    await expect(skills).toContainText(/master/i);
    await expect(skills.getByRole("link", { name: "Browse skills" })).toHaveCount(1);
    await expect(skills.getByRole("link", { name: /in Deception/ })).toHaveCount(0);
  }
});

test("keeps the original armor condition on the focused level 13 rank", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3ABStw1cANwx5baL6d");
  const grants = page.getByRole("region", { name: "Proficiencies" });
  const table = grants.getByRole("table");
  await expect(table.getByRole("columnheader")).toHaveText([
    "Starting proficiency",
    "Armor",
    "When acquired",
    "Level 13",
  ]);
  await expect(table.getByRole("rowheader")).toHaveText([
    "Untrained in light armor",
    "Trained in light armor and untrained in medium armor",
    "Trained in light armor and medium armor",
  ]);
  await expect(table.getByRole("link")).toHaveCount(6);
  const light = table.getByRole("row").nth(1);
  await expect(light.getByRole("cell")).toHaveText([
    "light armor",
    "Trained",
    "Expert",
  ]);
  const expert = light.getByRole("link", { name: /Expert in light armor/i });
  await expert.press("Enter");
  const providers = page.getByRole("region", {
    name: "Available through",
    exact: true,
  });
  await expect(providers).toContainText(
    "untrained in light armor when you took the feat",
  );
  await page.goBack();
  await expect(expert).toBeVisible();
  await expect(expert).toBeFocused();
});

test("keeps a GM-selected open skill separate from fixed training", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/characters/progression?record=backgrounds%3AwGB222d5UIBGYWsK");
  const grants = page.getByRole("region", { name: "Proficiencies" });
  await expect(grants).toContainText(
    "The GM chooses a skill the clockwork entity knows well.",
  );
  await expect(grants.getByRole("link", { name: "Trained in Arcana" })).toBeVisible();
  await expect(grants.getByRole("link", { name: "Browse skills" })).toHaveCount(1);
  await expect(grants.getByRole("link", { name: /in Deception/ })).toHaveCount(0);
  await page.goto("/characters/progression?record=heritages%3AFgysc0A1pFQE8PMA");
  await expect(grants).toContainText("one other Intelligence- or Wisdom-based skill");
  await expect(grants.getByRole("rowheader", { name: "Level 5" })).toHaveCount(2);
  await expect(grants.getByRole("link", { name: "Browse skills" })).toHaveCount(1);
  expect(
    await grants.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
});

test("shows a finite Lore choice and both ranks of a conditional grant", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3A9lyFxaoZjF1ZjVN9");
  const grants = page.getByRole("region", { name: "Proficiencies" });
  await expect(grants.getByRole("link")).toHaveText([
    "Trained in Guild Lore",
    "Trained in Legal Lore",
    "Trained in Mercantile Lore",
    "Trained in Underworld Lore",
  ]);
  await page.goto("/characters/progression?record=feats-srd%3Au6SDVWbzHnBBPNMo");
  await expect(grants).toContainText(
    "You become trained in Society if you were untrained",
  );
  await expect(grants).toContainText(
    "You become an expert in Society if you were already trained",
  );
});

test("Animist keeps one reading edge across prerequisite, access, grant, schedule and level rows", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3A5hFFM5TmhKYSQwtG");
  const section = page.getByRole("region", { name: "Proficiencies", exact: true });
  const table = section.getByRole("table", { name: "Temporary skill ranks" });
  const list = page.locator(".progression-list-reading");
  const offer = "Animist archetype feats";
  await expect(table).toBeVisible();
  await expect(list.locator("[data-list-section]")).toHaveText([
    "Prerequisites",
    "Proficiencies",
    "Spellcasting",
    /^Required by/,
    /^Choices/,
    /^Available through/,
  ]);
  const widths = [1440, 820, 390, 320, 1440];
  for (const width of widths) {
    await page.setViewportSize({ width, height: 900 });
    const left = await page
      .getByRole("heading", { name: "Animist Dedication", exact: true })
      .evaluate((el) => el.getBoundingClientRect().left);
    for (const row of [
      list.getByRole("heading", { name: "Prerequisites", exact: true }),
      list.getByRole("link", { name: "Wisdom +2", exact: true }),
      list.getByRole("heading", { name: "Spellcasting", exact: true }),
      list.getByRole("link", { name: "Choose a spellcasting archetype", exact: true }),
      list.getByRole("link", {
        name: "Multiclass dedications · Through Multitalented",
        exact: true,
      }),
      section.getByRole("heading", { name: "Proficiencies", exact: true }),
      section.getByRole("link", { name: "Trained in spellcasting", exact: true }),
      section.getByText("Lore skills of your bound apparition.", { exact: true }),
      table.getByRole("columnheader", { name: "When" }),
      table.getByRole("rowheader", { name: "Daily preparations" }),
      section.getByText(/^Choose an apparition/),
      catalogOffer(page, offer),
    ]) {
      await expect(row).toBeVisible();
      expect(
        Math.abs((await row.evaluate((el) => el.getBoundingClientRect().left)) - left),
      ).toBeLessThanOrEqual(1);
    }
  }
  const options = await openCatalog(page, offer);
  const level = options.getByRole("heading", { name: "Level 4", exact: true });
  for (const width of widths) {
    await page.setViewportSize({ width, height: 900 });
    await expect(level).toBeVisible();
    const left = await page
      .getByRole("heading", { name: offer, exact: true })
      .evaluate((el) => el.getBoundingClientRect().left);
    expect(await level.evaluate((el) => el.getBoundingClientRect().left)).toBeCloseTo(
      left,
      0,
    );
    const first = options
      .getByRole("link", { name: "Spiritual Awakening", exact: true })
      .first();
    const second = options
      .getByRole("link", { name: "Basic Animist Spellcasting", exact: true })
      .first();
    const start = await first.evaluate((el) => el.getBoundingClientRect().left);
    expect(await second.evaluate((el) => el.getBoundingClientRect().left)).toBeCloseTo(
      start,
      0,
    );
    if (width < 500) expect(start).toBeCloseTo(left, 0);
    else expect(start).toBeGreaterThan(left);
  }
});

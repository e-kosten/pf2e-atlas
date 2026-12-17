import { expect, test } from "@playwright/test";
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
  const open = page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first();
  await expect(open).toBeVisible();
  const explanation = page.getByText(
    "Both benefits last until your next daily preparations.",
    { exact: false },
  );
  await expect(explanation).toHaveCount(0);
  await open.click();
  const section = page.getByRole("region", {
    name: "Proficiencies",
    exact: true,
  });
  await section
    .locator("summary")
    .filter({ hasText: "Expert in one trained skill" })
    .press("Enter");
  const deception = section.getByRole("link", {
    name: "Expert in Deception",
    exact: true,
  });
  await expect(deception).toBeVisible();
  await expect(explanation).toBeVisible();
  await expect(
    section.getByRole("link", { name: "Expert in Thievery", exact: true }),
  ).toBeVisible();
  await expect(explanation).toHaveCount(1);
  await expect(section).not.toContainText("you can also choose Thievery");
  await deception.press("Enter");
  const embedded = page.locator('.progression-page__detail[data-embedded="true"]');
  await expect(
    embedded.getByRole("heading", { name: "Expert in Deception", exact: true }),
  ).toBeFocused();
  await expect(
    embedded.getByRole("region", { name: "Available through", exact: true }),
  ).toContainText("Captivator Dedication");
  await expect(expert).toBeVisible();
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
  const ways = page.getByRole("region", { name: "Available through" });
  await expect(ways).toContainText("Acute Vision");
  await expect(ways).toContainText("Only while raging.");
  await expect(ways).toContainText("Draconic Sight");
  await expect(ways).toContainText(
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
  await expect(section.getByRole("link").first()).toHaveText("Trained in spellcasting");
  for (const skill of ["Deception", "Diplomacy"]) {
    for (const rank of ["Expert", "Trained"]) {
      await expect(
        section.getByRole("link", { name: rank + " in " + skill, exact: true }),
      ).toBeVisible();
    }
  }
  await expect(section).not.toContainText("You can choose Deception");
});

test("lists a shared skill once with the choices and exception that grant it", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classfeatures%3AZHabYxSgYK0XbjhM");
  const section = page.getByRole("region", { name: "Proficiencies" });
  const arcana = section.getByRole("link", { name: "Trained in Arcana", exact: true });
  await expect(arcana).toBeVisible();
  const row = section.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Trained in Arcana", exact: true }),
  });
  await expect(row).toContainText("Arcane Dragon, Barrage Dragon");
  await expect(row).toContainText("Sky Dragon (arcane)");
  await expect(row).not.toContainText("Sky Dragon (divine)");
  await expect(
    section.getByRole("listitem").filter({ hasText: "Trained in Religion" }),
  ).toContainText("Sky Dragon (divine)");
  await expect(row).toContainText(
    "Doesn’t apply if you gained this bloodline through Crossblooded Evolution.",
  );
  await arcana.press("Enter");
  const ways = page.getByRole("region", { name: "Available through" });
  await expect(
    ways
      .getByRole("listitem")
      .filter({ hasText: "Arcane Dragon, Barrage Dragon" })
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
      return route.abort();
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

test("keeps both Natural Skill prompts navigable", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto("/characters/progression?record=feats-srd%3ARfyhlyql1GSoDkI2");
  const skills = page.getByRole("region", { name: "Proficiencies" });
  await expect(skills.locator("summary")).toHaveCount(2);
  await expect(skills.locator("details a")).toHaveCount(32);
  await skills.locator("summary").last().press("Enter");
  const destination = skills.locator("details").last().getByRole("link").first();
  await destination.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: /in Acrobatics/ }),
  ).toBeVisible();
  await page.goBack();
  await expect(destination).toBeFocused();
  expect(
    await skills.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
});

test("Tome shows both picks together and links each distinct skill rank once", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 800 });
  await page.goto("/characters/progression?record=classfeatures%3AoADE2kM43wpF7MT5");
  const skills = page.getByRole("region", { name: "Proficiencies" });
  const table = skills.getByRole("table", { name: "Temporary skill ranks" });
  await expect(table.getByRole("row").last().getByRole("cell")).toHaveText([
    "Legendary",
    "Legendary",
  ]);
  await expect(skills).toContainText("if it already has the adept benefit");
  const disclosure = skills.locator("details");
  await expect(disclosure).toHaveCount(1);
  const destination = disclosure.getByRole("link", {
    name: "Expert in Deception",
    exact: true,
  });
  await expect(destination).toBeHidden();
  await skills.getByText("Skill progression", { exact: true }).press("Enter");
  const rows = disclosure.getByRole("listitem");
  await expect(rows).toHaveCount(16);
  await expect(rows.first()).toContainText("Acrobatics");
  await expect(rows.last()).toContainText("Thievery");
  await expect(rows.filter({ hasText: "Deception" }).getByRole("link")).toHaveText([
    "Trained",
    "Expert",
    "Master",
    "Legendary",
  ]);
  const links = disclosure.getByRole("link");
  await expect(links).toHaveCount(64);
  expect(
    await links.evaluateAll(
      (nodes) => new Set(nodes.map((node) => node.getAttribute("href"))).size,
    ),
  ).toBe(64);
  expect(
    await skills.evaluate((node) => node.scrollWidth <= node.clientWidth + 1),
  ).toBeTruthy();
  await destination.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Expert in Deception" }),
  ).toBeVisible();
  await page.goBack();
  await expect(destination).toBeVisible();
  await expect(destination).toBeFocused();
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
    await page.goto("/search?filter=" + filter(legacy ? "level" : "earliest_level"));
    await expect(
      page.getByText(legacy ? "0 results" : "10 records", { exact: true }).first(),
    ).toBeVisible();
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
  for (const [key, summary, stages] of [
    [
      "feats-srd:7UDWeLq8OAL04gHR",
      "The benefit lasts for 1 minute.",
      ["Untrained → Trained", "Trained → Expert", "Expert → Master"],
    ],
    [
      "feats-srd:aprpqUlRpRVXwAJv",
      "You also gain a temporary skill feat",
      ["Untrained → Expert", "Trained or better → Master"],
    ],
  ] as const) {
    await page.goto("/characters/progression?record=" + encodeURIComponent(key));
    const skills = page.getByRole("region", { name: "Proficiencies", exact: true });
    await expect(skills.getByText(summary, { exact: false })).toHaveCount(1);
    await expect(skills.locator("summary")).toHaveText([...stages]);
    await skills.locator("summary").first().press("Enter");
    await expect(skills.getByRole("link", { name: /in Deception/ })).toHaveCount(1);
  }
});

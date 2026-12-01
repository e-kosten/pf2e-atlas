import { expect, test, type Locator, type Page } from "@playwright/test";
import { decodeFilterUrl, encodeFilterUrl } from "../src/shared/filters/filterUrl";

function search(...kinds: string[]) {
  return (
    "/search?filter=" + encodeFilterUrl({ kind: "in", field: "kind", values: kinds })
  );
}

async function openAdvanced(page: Page) {
  const advanced = page.getByRole("button", { name: "Advanced filters", exact: true });
  const disclosure = page.getByRole("button", { name: /^Filters/ });
  await expect
    .poll(async () => (await advanced.isVisible()) || (await disclosure.isVisible()))
    .toBe(true);
  if (!(await advanced.isVisible())) await disclosure.click();
  await advanced.click();
  return page.getByRole("dialog", { name: "Advanced filters", exact: true });
}

async function addCondition(where: Locator, label: string) {
  const add = where
    .getByRole("combobox", { name: "Add condition", exact: true })
    .first();
  await add.click();
  await add.fill(label);
  await add.press("Enter");
}

async function choose(page: Page, control: Locator, option: string | RegExp) {
  await control.click();
  await page
    .getByRole("option", { name: option, exact: typeof option === "string" })
    .click();
}

function skillChoices(page: Page) {
  return page
    .getByRole("dialog", { name: "Skill choices", exact: true })
    .or(page.getByRole("group", { name: "Skill choices", exact: true }));
}

async function selectAcrobatics(page: Page, collection: Locator) {
  await expect(collection.getByRole("combobox", { name: "Add condition" })).toHaveCount(
    0,
  );
  const trigger = collection.getByRole("button", {
    name: "Edit Skill values",
    exact: true,
  });
  await expect(trigger).toBeFocused();
  await trigger.click();
  const choices = skillChoices(page);
  await choices
    .getByRole("button", { name: "Skill: Acrobatics, activate to select", exact: true })
    .click();
  await choices.getByRole("textbox", { name: "Search skill choices" }).press("Escape");
  await expect(choices).toBeHidden();
}

test("authors a skill and its rank in Advanced and finds named and unrestricted requirements in List and Table", async ({
  page,
}) => {
  const { promise: hold, resolve: release } = Promise.withResolvers<void>();
  let held = false;
  await page.route("**/api/filters/editor", async (route) => {
    const filter = JSON.stringify(route.request().postDataJSON()?.filter);
    if (!held && filter?.includes("acrobatics") && filter?.includes("trained")) {
      held = true;
      await hold;
    }
    await route.continue();
  });
  await page.goto(search("skill_feat", "class_feat"));
  await expect(
    page.getByRole("button", { name: "Skill prerequisite", exact: true }),
  ).toHaveCount(0);
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Skill prerequisite");
  await expect(
    drawer.getByRole("combobox", { name: "Condition for Skill prerequisite" }),
  ).toHaveCount(0);
  const collection = drawer.locator(".filter-collection-condition");
  await selectAcrobatics(page, collection);
  await collection
    .getByRole("button", { name: "Add required rank", exact: true })
    .click();
  const rank = collection.getByRole("combobox", { name: "Required rank", exact: true });
  try {
    await rank.click();
    await rank.fill("Trained");
    await rank.press("Enter");
    await expect.poll(() => held).toBe(true);
    await expect(rank).toBeFocused();
  } finally {
    release();
  }
  await drawer.getByRole("button", { name: "Close", exact: true }).click();
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(
    pane.getByRole("link", { name: /^Acrobat Dedication\b/ }).first(),
  ).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ }).first()).toBeVisible();
  await page.getByText("Table", { exact: true }).click();
  const table = pane.getByRole("table");
  await expect(
    table.getByRole("row", { name: /Acrobat Dedication/ }).first(),
  ).toContainText(/trained in Acrobatics/i);
  await expect(table.getByRole("row", { name: /Assurance/ }).first()).toContainText(
    /trained in at least one skill/i,
  );
});

test("restores and removes a quick-authored skill URL on a narrow screen", async ({
  page,
}) => {
  // Version 4 URL from the quick filter's predicate shape, with Kind and Traits.
  const legacyFilter =
    "4.NoIghiA0oJZSBrGA7AJlUBjANmAzngPoBmApmAC4gC610Ie8FATmDBY5CCjgK6qlOoAahiZKMAPbIadUKXhlKAOjxJs2QgAdmpXQEdeMPO0EZw5zPDUwN8UvvjJKvXTXpWurZAnuOuLGzIpOi0tEA";
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/search?filter=" + legacyFilter + "&sort=level_asc");
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(
    pane.getByRole("link", { name: /^Cavalier Dedication\b/ }),
  ).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toHaveCount(0);
  const disclosure = page.getByRole("button", { name: "Filters (3)", exact: true });
  await expect(disclosure).toBeVisible();
  if ((await disclosure.getAttribute("aria-expanded")) === "false")
    await disclosure.click();
  const advanced = page.getByRole("button", { name: "Advanced filters", exact: true });
  await expect(advanced).toHaveAttribute(
    "aria-description",
    "Additional filters applied",
  );
  const drawer = await openAdvanced(page);
  const collection = drawer.locator(".filter-collection-condition");
  await expect(collection.getByText("Nature", { exact: true })).toBeVisible();
  await expect(collection.getByText("Trained", { exact: true })).toBeVisible();
  const currentFilter = () =>
    decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!);
  await choose(
    page,
    collection.getByRole("combobox", { name: "Required rank comparison" }),
    "at least",
  );
  await expect.poll(() => JSON.stringify(currentFilter())).toContain('"op":"gte"');
  await collection.locator("..").locator(":scope > [data-filter-remove]").click();
  await expect(collection).toHaveCount(0);
  await expect
    .poll(() => currentFilter())
    .toMatchObject({
      kind: "all_of",
      children: [
        { kind: "in", field: "kind", values: ["class_feat"] },
        { kind: "set_match", field: "traits", op: "includes", values: ["dedication"] },
      ],
    });
  await expect(page).toHaveURL(/[?&]sort=level_asc\b/);
  await page.reload();
  await expect(pane).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Filters (2)", exact: true }),
  ).toBeVisible();
});

test("applies inclusive skill and attribute thresholds in Advanced", async ({
  page,
}) => {
  await page.goto(search("skill_feat", "class_feat"));
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Skill prerequisite");
  let collection = drawer.locator(".filter-collection-condition");
  await selectAcrobatics(page, collection);
  await collection
    .getByRole("button", { name: "Add required rank", exact: true })
    .click();
  const bound = collection.getByRole("combobox", {
    name: "Required rank comparison",
  });
  await choose(page, bound, "at least");
  await choose(
    page,
    collection.getByRole("combobox", { name: "Required rank", exact: true }),
    /^Expert\b/,
  );
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(pane.getByRole("link", { name: /^Kip Up\b/ })).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toHaveCount(0);
  await choose(page, bound, "at most");
  await expect(pane.getByRole("link", { name: /^Assurance\b/ }).first()).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Kip Up\b/ })).toHaveCount(0);

  await choose(page, bound, "is any of");
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toHaveCount(0);
  await choose(
    page,
    collection.getByRole("combobox", { name: "Required rank", exact: true }),
    /^Trained\b/,
  );
  await expect(pane.getByRole("link", { name: /^Assurance\b/ }).first()).toBeVisible();

  await page.goto(search("class_feat", "general_feat", "skill_feat"));
  const attributeDrawer = await openAdvanced(page);
  await addCondition(attributeDrawer, "Attribute prerequisite");
  await expect(
    attributeDrawer.getByRole("combobox", {
      name: "Condition for Attribute prerequisite",
    }),
  ).toHaveCount(0);
  collection = attributeDrawer.locator(".filter-collection-condition");
  const attribute = collection.getByRole("combobox", {
    name: "Attribute",
    exact: true,
  });
  await choose(page, attribute, /^Charisma\b/);
  await collection
    .getByRole("button", { name: "Add required modifier", exact: true })
    .click();
  const operator = collection.getByRole("combobox", {
    name: "Required modifier comparison",
  });
  const modifier = collection.getByRole("textbox", {
    name: "Required modifier",
    exact: true,
  });
  await choose(page, operator, "at most");
  await modifier.fill("2");
  await expect(
    pane.getByRole("link", { name: /^Cathartic Mage Dedication\b/ }),
  ).toBeVisible();
  await expect(
    pane.getByRole("link", { name: /^Incredible Investiture\b/ }),
  ).toHaveCount(0);
  await choose(page, operator, "at least");
  await modifier.fill("3");
  await expect(
    pane.getByRole("link", { name: /^Incredible Investiture\b/ }),
  ).toBeVisible();
  await expect(
    pane.getByRole("link", { name: /^Cathartic Mage Dedication\b/ }),
  ).toHaveCount(0);
  await modifier.fill("2");
  await choose(page, attribute, /^Dexterity\b/);
  await expect(pane.getByRole("link", { name: /^Magus Dedication\b/ })).toBeVisible();
  await attributeDrawer.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByText("Table", { exact: true }).click();
  const magus = pane.getByRole("row", { name: /Magus Dedication/ });
  await expect(magus).toContainText(/Dexterity \+2/i);
});

test("keeps presence and imported compound prerequisites editable inside an outer group", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["class_feat"] },
      {
        kind: "any_of",
        children: [
          {
            kind: "exists",
            scope_id: "attribute",
            collection: "feat.attribute_prerequisites",
            predicate: { kind: "boolean_constant", value: true },
          },
          {
            kind: "exists",
            scope_id: "skill",
            collection: "feat.skill_prerequisites",
            predicate: {
              kind: "any_of",
              children: [
                { kind: "compare", field: "skill", op: "eq", value: "acrobatics" },
                { kind: "compare", field: "rank", op: "eq", value: "expert" },
              ],
            },
          },
        ],
      },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const collections = drawer.locator(".filter-collection-condition");
  const attribute = collections.filter({
    has: page.getByRole("combobox", { name: "Attribute", exact: true }),
  });
  await expect(attribute.getByRole("combobox", { name: "Add condition" })).toHaveCount(
    0,
  );
  const skill = collections.filter({
    has: page.getByRole("combobox", { name: "Condition for Skill", exact: true }),
  });
  await expect(
    skill.getByText("At least one condition matches", { exact: true }),
  ).toBeVisible();
  await choose(
    page,
    attribute.getByRole("combobox", { name: "Attribute", exact: true }),
    /^Charisma\b/,
  );
  const query = () => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!);
  await expect.poll(query).toMatchObject({
    children: [
      { field: "kind" },
      {
        kind: "any_of",
        children: [
          {
            collection: "feat.attribute_prerequisites",
            predicate: {
              kind: "compare",
              field: "attribute",
              op: "eq",
              value: "charisma",
            },
          },
          { collection: "feat.skill_prerequisites", predicate: { kind: "any_of" } },
        ],
      },
    ],
  });
  await expect(attribute.getByRole("combobox", { name: "Add condition" })).toHaveCount(
    0,
  );
});

test("keeps an existing negative prerequisite visible and editable", async ({
  page,
}) => {
  const prerequisite = {
    kind: "exists" as const,
    scope_id: "skill",
    collection: "feat.skill_prerequisites",
    predicate: {
      kind: "compare" as const,
      field: "skill",
      op: "eq" as const,
      value: "nature",
    },
  };
  const filter = encodeFilterUrl({ kind: "not", predicate: prerequisite });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const operator = drawer.getByRole("combobox", {
    name: "Condition for Skill prerequisite",
    exact: true,
  });
  await expect(operator).toBeVisible();
  await expect(
    drawer.getByText("has no", { exact: true }).filter({ visible: true }),
  ).toBeVisible();
  await choose(page, operator, "has");
  await expect(operator).toHaveCount(0);
  await expect(
    drawer.getByRole("combobox", { name: "Filter field", exact: true }),
  ).toBeFocused();
  await expect
    .poll(() => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!))
    .toMatchObject({
      kind: "exists",
      collection: prerequisite.collection,
      predicate: prerequisite.predicate,
    });
});

test("adds a second skill to a saved compact row without changing the shared rank", async ({
  page,
}) => {
  const scope = "feat.skill_prerequisites";
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["character_advancement"] },
      {
        kind: "exists",
        collection: scope,
        scope_id: "skills",
        predicate: {
          kind: "all_of",
          children: [
            { kind: "compare", field: "skill", op: "eq", value: "acrobatics" },
            { kind: "compare", field: "rank", op: "eq", value: "trained" },
          ],
        },
      },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const collection = drawer.locator(".filter-collection-compact");
  const trigger = collection.getByRole("button", {
    name: "Edit Skill values",
    exact: true,
  });
  await trigger.click();
  const search = page.getByRole("textbox", {
    name: "Search skill choices",
    exact: true,
  });
  await search.fill("Nature");
  await page
    .getByRole("button", { name: "Skill: Nature, activate to select", exact: true })
    .click();
  await search.press("Escape");
  await expect(search).toBeHidden();

  const query = () => decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!);
  await expect.poll(query).toMatchObject({
    children: [
      { field: "kind" },
      {
        collection: scope,
        predicate: {
          children: [
            { kind: "in", field: "skill", values: ["acrobatics", "nature"] },
            { kind: "compare", field: "rank", op: "eq", value: "trained" },
          ],
        },
      },
    ],
  });
  await expect(
    collection.getByRole("combobox", { name: "Required rank", exact: true }),
  ).toHaveCount(1);
  const removal = (skill: string) =>
    collection.getByRole("button", {
      name: `Remove selected ${skill} from Skill`,
      exact: true,
    });
  await expect(removal("Nature")).toBeVisible();
  await expect(removal("Acrobatics")).toBeVisible();
  await page.reload();
  await openAdvanced(page);
  await expect(removal("Nature")).toBeVisible();
  await expect(removal("Acrobatics")).toBeVisible();
  await removal("Acrobatics").click();
  await expect(removal("Acrobatics")).toHaveCount(0);
  await expect(removal("Nature")).toBeVisible();
  await expect(collection.getByText("Trained", { exact: true })).toBeVisible();
  await drawer.getByRole("button", { name: "Close", exact: true }).click();
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(
    pane.getByRole("link", { name: /^Cavalier Dedication\b/ }),
  ).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Acrobat Dedication\b/ })).toHaveCount(
    0,
  );
});

test("keeps skill choices usable while contextual counts refresh", async ({ page }) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["character_advancement"] },
      {
        kind: "exists",
        collection: "feat.skill_prerequisites",
        scope_id: "skills",
        predicate: {
          kind: "all_of",
          children: [
            { kind: "in", field: "skill", values: ["intimidation", "diplomacy"] },
            { kind: "compare", field: "rank", op: "eq", value: "expert" },
          ],
        },
      },
      { kind: "compare", field: "level_or_rank", op: "lte", value: 20 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const opener = drawer.getByRole("button", { name: "Edit Skill values" });
  const popup = skillChoices(page);
  const diplomacy = popup.getByRole("button", { name: /^Skill: Diplomacy,/ });
  const count = diplomacy.getByLabel(/matching records/);
  await opener.click();
  await expect(count).toBeVisible();
  const previous = await count.textContent();
  await popup.getByRole("textbox", { name: "Search skill choices" }).press("Escape");

  const { promise: hold, resolve: release } = Promise.withResolvers<void>();
  let requests = 0;
  let extraCounts = 0;
  await page.route("**/api/filters/counts", async (route) => {
    if (route.request().postDataJSON()?.field_id === "feat.skill_prerequisites[].skill")
      extraCounts += 1;
    await route.continue();
  });
  await page.route("**/api/filters/values", async (route) => {
    const data = route.request().postDataJSON();
    if (
      data?.kind === "contextual" &&
      data.field_id === "feat.skill_prerequisites[].skill"
    ) {
      requests += 1;
      await hold;
    }
    await route.continue();
  });
  try {
    await drawer.getByRole("textbox", { name: /Level.*maximum/ }).fill("4");
    await opener.click();
    await expect.poll(() => requests).toBe(1);
    await expect(diplomacy).toBeVisible();
    await expect(count).toHaveCount(0);
    await expect(popup.getByText(/^\d+ values$/)).toHaveCount(0);
    await expect(
      popup.getByRole("checkbox", { name: "Show all values" }),
    ).toBeEnabled();
    expect(extraCounts).toBe(0);
  } finally {
    release();
  }
  await expect(count).toBeVisible();
  await expect(count).not.toHaveText(previous ?? "");
});

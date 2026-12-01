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

async function selectAcrobatics(page: Page, collection: Locator) {
  await addCondition(collection, "Skill");
  const trigger = collection.getByRole("button", {
    name: "Edit Skill values",
    exact: true,
  });
  await expect(trigger).toBeFocused();
  await trigger.click();
  const choices = page.getByRole("dialog", { name: "Skill choices", exact: true });
  await choices
    .getByRole("button", { name: "Skill: Acrobatics, activate to select", exact: true })
    .click();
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
  const collection = drawer.locator(".filter-collection-condition");
  await selectAcrobatics(page, collection);
  await addCondition(collection, "Required rank");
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
    collection.getByRole("combobox", { name: "Condition for Required rank" }),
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
  await addCondition(collection, "Required rank");
  const bound = collection.getByRole("combobox", {
    name: "Condition for Required rank",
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

  await page.goto(search("class_feat", "general_feat", "skill_feat"));
  const attributeDrawer = await openAdvanced(page);
  await addCondition(attributeDrawer, "Attribute prerequisite");
  collection = attributeDrawer.locator(".filter-collection-condition");
  await addCondition(collection, "Attribute");
  const attribute = collection.getByRole("combobox", {
    name: "Attribute",
    exact: true,
  });
  await choose(page, attribute, /^Charisma\b/);
  await addCondition(collection, "Required modifier");
  const operator = collection.getByRole("combobox", {
    name: "Condition for Required modifier",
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

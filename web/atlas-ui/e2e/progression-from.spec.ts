import { expect, test, type Locator, type Page } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

const battleMedicine = "feats-srd:wYerMk6F1RZb0Fwt";
const wrestlerDedication = "feats-srd:5npovgLMUlvtot2J";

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

async function addCondition(drawer: Locator, name: string) {
  const add = drawer.getByRole("combobox", { name: "Add condition" }).first();
  await add.click();
  await add.fill(name);
  await add.press("Enter");
}

async function setDepth(page: Page, drawer: Locator, name: string) {
  await drawer.getByRole("combobox", { name: "Progression depth" }).click();
  await page.getByRole("option", { name, exact: true }).click();
}

async function setLinkType(page: Page, drawer: Locator, name: string) {
  await drawer.getByRole("combobox", { name: "Progression link type" }).click();
  await page.getByRole("option", { name, exact: true }).click();
}

test("one progression condition edits all three depths and restores the exact record", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  const choose = drawer.getByRole("button", { name: "Choose starting record" });
  await expect(choose).toBeFocused();
  await expect(
    drawer.getByTitle("Any progression path", { exact: true }),
  ).toBeVisible();
  await expect(drawer.getByTitle("Direct only", { exact: true })).toBeVisible();
  await setLinkType(page, drawer, "Prerequisites");
  await choose.press("Enter");

  const picker = page.getByRole("dialog", { name: "Choose a starting record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("Battle Medicine");
  await search.press("Enter");
  await picker.locator('[data-record-key="' + battleMedicine + '"]').click();
  await picker.getByRole("button", { name: "Choose record", exact: true }).click();
  await expect(picker).toBeHidden();
  const selected = drawer.getByRole("button", {
    name: "Change starting record Battle Medicine",
  });
  await expect(selected).toBeFocused();

  const pane = page.getByRole("region", { name: "Search results" });
  const medic = pane.getByRole("link", { name: /^Medic Dedication\b/ });
  const visit = pane.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(medic).toBeVisible();
  await expect(visit).toHaveCount(0);
  await setDepth(page, drawer, "Direct and indirect");
  await expect(medic).toBeVisible();
  await expect(visit).toBeVisible();
  await setDepth(page, drawer, "Indirect only");
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);

  await page.reload();
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);
  const restored = await openAdvanced(page);
  await expect(
    restored.getByRole("button", {
      name: "Change starting record Battle Medicine",
    }),
  ).toBeVisible();
  await expect(restored.getByTitle("Prerequisites", { exact: true })).toBeVisible();
  await expect(restored.getByTitle("Indirect only", { exact: true })).toBeVisible();
});

test("a result level filter allows a lower-level prerequisite to connect the chain", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      {
        kind: "progression_from",
        record_key: battleMedicine,
        link_type: "prerequisites",
        mode: "indirect",
      },
      { kind: "compare", field: "level", op: "eq", value: 4 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const results = page.getByRole("region", { name: "Search results" });
  const visit = results.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(visit).toBeVisible();
  await expect(results.getByRole("link", { name: /^Resuscitate\b/ })).toHaveCount(0);
  await visit.click();
  await page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first()
    .click();
  await expect(
    page
      .locator(".record-progression__view")
      .getByText("Medic Dedication", { exact: true })
      .first(),
  ).toBeVisible();
});

test("an unavailable starting record remains editable beside another condition", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      {
        kind: "progression_from",
        record_key: "feats-srd:missing000000000",
        link_type: "offers_and_grants",
        mode: "indirect",
      },
      { kind: "compare", field: "level", op: "eq", value: 4 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const missing = drawer.getByRole("button", {
    name: "Change starting record Record unavailable",
  });
  await expect(missing).toBeVisible();
  await missing
    .locator("xpath=ancestor::div[@data-rule-id]")
    .getByRole("button", { name: "Remove condition" })
    .click();
  await expect(missing).toHaveCount(0);
  await expect(drawer.getByText("Level", { exact: true })).toBeVisible();
});

test("the prerequisites picker follows exact indexed anchors across kinds", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "compare",
    field: "level",
    op: "eq",
    value: 4,
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  await setLinkType(page, drawer, "Prerequisites");
  await drawer.getByRole("button", { name: "Choose starting record" }).click();
  const picker = page.getByRole("dialog", { name: "Choose a starting record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("Spellstrike");
  await search.press("Enter");
  await expect(
    picker.locator('[data-record-key="actionspf2e:QDW9H8XLIjuW2fE4"]'),
  ).toBeVisible();
  await expect(
    picker.locator('[data-record-key="classfeatures:KVj5ofUwu3VJSrVw"]'),
  ).toHaveCount(0);
});

test("offers use the selected starting record and keep its identity when the link type changes", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "compare",
    field: "level",
    op: "eq",
    value: 2,
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  await setLinkType(page, drawer, "Offers and grants");
  await drawer.getByRole("button", { name: "Choose starting record" }).click();
  const picker = page.getByRole("dialog", { name: "Choose a starting record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("Wrestler Dedication");
  await search.press("Enter");
  await picker.locator('[data-record-key="' + wrestlerDedication + '"]').click();
  await picker.getByRole("button", { name: "Choose record", exact: true }).click();
  await expect(picker).toBeHidden();

  const results = page.getByRole("region", { name: "Search results" });
  const combatGrab = results.getByRole("link", { name: /^Combat Grab\b/ });
  const selected = drawer.getByRole("button", {
    name: "Change starting record Wrestler Dedication",
  });
  await expect(combatGrab).toBeVisible();
  await setLinkType(page, drawer, "Prerequisites");
  await expect(combatGrab).toHaveCount(0);
  await expect(selected).toBeVisible();
  await setLinkType(page, drawer, "Any progression path");
  await expect(combatGrab).toBeVisible();
  await expect(selected).toBeVisible();
});

test("Advanced prerequisite presence conditions compose with a progression filter", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "progression_from",
    record_key: battleMedicine,
    link_type: "prerequisites",
    mode: "any_depth",
  });
  await page.goto("/search?filter=" + filter);
  const results = page.getByRole("region", { name: "Search results" });
  const medic = results.getByRole("link", { name: /^Medic Dedication\b/ });
  const visit = results.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(medic).toBeVisible();
  await expect(visit).toBeVisible();
  const drawer = await openAdvanced(page);
  for (const [field, value] of [
    ["Has prerequisites", "Yes"],
    ["Has dependents", "No"],
  ]) {
    await addCondition(drawer, field);
    await drawer.getByRole("combobox", { name: field, exact: true }).click();
    const option = page
      .locator(".ant-select-dropdown:visible .ant-select-item-option")
      .filter({ hasText: new RegExp(`^${value}$`) });
    await option.click();
    await expect(option).toBeHidden();
  }
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);
});

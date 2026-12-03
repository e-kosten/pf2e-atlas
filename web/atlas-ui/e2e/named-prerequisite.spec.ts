import { expect, test, type Locator, type Page } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

const battleMedicine = "feats-srd:wYerMk6F1RZb0Fwt";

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
  await drawer.getByRole("combobox", { name: "Prerequisite depth" }).click();
  await page.getByRole("option", { name, exact: true }).click();
}

test("one named prerequisite condition edits all three depths and restores the exact record", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Named prerequisite");
  const choose = drawer.getByRole("button", { name: "Choose prerequisite record" });
  await expect(choose).toBeFocused();
  await choose.press("Enter");

  const picker = page.getByRole("dialog", { name: "Choose a prerequisite record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("Battle Medicine");
  await search.press("Enter");
  await picker.locator('[data-record-key="' + battleMedicine + '"]').click();
  await picker.getByRole("button", { name: "Choose record", exact: true }).click();
  await expect(picker).toBeHidden();
  const selected = drawer.getByRole("button", {
    name: "Change prerequisite record Battle Medicine",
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
      name: "Change prerequisite record Battle Medicine",
    }),
  ).toBeVisible();
  await expect(restored.getByTitle("Indirect only", { exact: true })).toBeVisible();
});

test("a result level filter allows a lower-level prerequisite to connect the chain", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "named_prerequisite", record_key: battleMedicine, mode: "indirect" },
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

test("an unavailable prerequisite remains editable beside another condition", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      {
        kind: "named_prerequisite",
        record_key: "feats-srd:missing000000000",
        mode: "indirect",
      },
      { kind: "compare", field: "level", op: "eq", value: 4 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const missing = drawer.getByRole("button", {
    name: "Change prerequisite record Record unavailable",
  });
  await expect(missing).toBeVisible();
  await missing
    .locator("xpath=ancestor::div[@data-rule-id]")
    .getByRole("button", { name: "Remove condition" })
    .click();
  await expect(missing).toHaveCount(0);
  await expect(drawer.getByText("Level", { exact: true })).toBeVisible();
});

test("the named prerequisite picker follows exact indexed anchors across kinds", async ({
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
  await addCondition(drawer, "Named prerequisite");
  await drawer.getByRole("button", { name: "Choose prerequisite record" }).click();
  const picker = page.getByRole("dialog", { name: "Choose a prerequisite record" });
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

test("Advanced prerequisite presence conditions compose with a named filter", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "named_prerequisite",
    record_key: battleMedicine,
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

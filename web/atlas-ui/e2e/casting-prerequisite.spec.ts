import { expect, test, type Locator, type Page } from "@playwright/test";
import type { QueryPredicate } from "../src/generated/atlas";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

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

async function select(page: Page, control: Locator, label: string) {
  await control.click();
  await page
    .locator(".ant-select-dropdown:visible .ant-select-item-option")
    .getByText(label, { exact: true })
    .click();
}

test("casting modes and same-spell access compose in one compact condition", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  const add = drawer.getByRole("combobox", { name: "Add condition" }).first();
  await add.click();
  await add.fill("Casting prerequisite");
  await add.press("Enter");
  const requirement = drawer.getByRole("combobox", { name: "Casting requirement" });
  const results = page.getByRole("region", { name: "Search results" });
  const reanimator = results.getByRole("link", { name: /^Reanimator Dedication/ });
  const necrologist = results.getByRole("link", { name: /^Necrologist Dedication/ });
  await select(page, requirement, "Any casting requirement");
  await expect(page).toHaveURL(/filter=/);
  await select(page, requirement, "Spell slots");
  await expect(reanimator).toBeVisible();
  await select(page, requirement, "Focus pool");
  await expect(results.getByRole("link", { name: /^Force Fang/ })).toBeVisible();
  await select(page, requirement, "Specific spell");
  const editSpell = drawer.getByRole("button", { name: "Edit Spell values" });
  await editSpell.press("Enter");
  await page
    .getByRole("textbox", { name: "Search spell choices" })
    .fill("Summon Undead");
  const choice = page.getByRole("button", { name: /^Spell: Summon Undead/ });
  await expect(choice.getByLabel("2 matching records")).toBeVisible();
  await choice.click();

  await expect(editSpell).toContainText("Summon Undead");
  await expect(reanimator).toBeVisible();
  await expect(necrologist).toBeVisible();
  await select(
    page,
    drawer.getByRole("combobox", { name: "Required spell access" }),
    "From a spell slot",
  );
  await expect(reanimator).toBeVisible();
  await expect(necrologist).toHaveCount(0);

  await page.reload();
  await expect(reanimator).toBeVisible();
  await expect(necrologist).toHaveCount(0);
  const restored = await openAdvanced(page);
  await expect(
    restored.getByRole("button", { name: "Edit Spell values" }),
  ).toContainText("Summon Undead");
  await expect(restored.getByTitle("From a spell slot", { exact: true })).toBeVisible();
});

test("a stale exact spell stays removable and leaves other conditions editable", async ({
  page,
}) => {
  const filter: QueryPredicate = {
    kind: "all_of",
    children: [
      {
        kind: "exists",
        collection: "feat.casting_prerequisites",
        scope_id: "casting",
        predicate: {
          kind: "all_of",
          children: [
            {
              kind: "compare",
              field: "spell",
              op: "eq",
              value: "spells-srd:missing000000000",
            },
            { kind: "state_match", field: "spell", state: "value" },
          ],
        },
      },
      { kind: "compare", field: "level", op: "lte", value: 4 },
    ],
  };
  await page.goto("/search?filter=" + encodeFilterUrl(filter));
  const drawer = await openAdvanced(page);
  const editSpell = drawer.getByRole("button", { name: "Edit Spell values" });
  await expect(editSpell).toContainText("Spell unavailable");
  const castingRow = editSpell.locator("xpath=ancestor::div[@data-rule-id][1]");
  await castingRow.getByRole("button", { name: "Remove condition" }).click();
  await expect(editSpell).toHaveCount(0);
  await expect(drawer.getByText("Level", { exact: true })).toBeVisible();
});

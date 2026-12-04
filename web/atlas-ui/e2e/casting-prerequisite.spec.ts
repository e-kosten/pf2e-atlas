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

test("casting modes and spell replacement counts fit in one compact condition", async ({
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
  await select(page, requirement, "Any named spell");
  await expect(page.getByText("51 records", { exact: true })).toBeVisible();
  await expect(drawer.getByRole("button", { name: "Edit Spell values" })).toHaveCount(
    0,
  );
  await select(page, requirement, "Specific spell");
  const editSpell = drawer.getByRole("button", { name: "Edit Spell values" });
  const modeRow = await requirement
    .locator("xpath=ancestor::div[contains(@class,'compact-select')][1]")
    .boundingBox();
  const spellRow = await editSpell.boundingBox();
  expect(modeRow).not.toBeNull();
  expect(spellRow).not.toBeNull();
  if ((page.viewportSize()?.width ?? 0) < 500) {
    expect(spellRow!.y).toBeGreaterThan(modeRow!.y);
  } else {
    expect(spellRow!.x).toBeGreaterThanOrEqual(modeRow!.x + modeRow!.width);
    expect(Math.abs(spellRow!.y - modeRow!.y)).toBeLessThanOrEqual(2);
  }
  await editSpell.press("Enter");
  await page
    .getByRole("textbox", { name: "Search spell choices" })
    .fill("Summon Undead");
  const choice = page.getByRole("button", { name: /^Spell: Summon Undead/ });
  await expect(choice.getByLabel("2 matching records")).toBeVisible();
  await choice.click();

  await expect(editSpell).toHaveText("Summon Undead");
  await expect(reanimator).toBeVisible();
  await expect(necrologist).toBeVisible();
  await expect(
    drawer.getByRole("button", { name: "Remove spell access requirement" }),
  ).toHaveCount(0);

  await editSpell.press("Enter");
  const search = page.getByRole("textbox", { name: "Search spell choices" });
  await search.fill("Fly");
  const otherSpell = page.getByRole("button", { name: /^Spell: Fly,/ });
  await expect(otherSpell.getByLabel("1 matching records")).toBeVisible();
  await search.press("Escape");

  await page.reload();
  await expect(reanimator).toBeVisible();
  await expect(necrologist).toBeVisible();
  const restored = await openAdvanced(page);
  await expect(restored.getByRole("button", { name: "Edit Spell values" })).toHaveText(
    "Summon Undead",
  );
});

test("a preview link keeps its spell access until the qualifier is removed", async ({
  page,
}) => {
  const filter: QueryPredicate = {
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
          value: "spells-srd:9WGeBwIIbbUuWKq0",
        },
        { kind: "state_match", field: "spell", state: "value" },
        { kind: "compare", field: "access", op: "eq", value: "from_spell_slot" },
        { kind: "state_match", field: "access", state: "value" },
      ],
    },
  };
  await page.goto("/search?filter=" + encodeFilterUrl(filter));
  const results = page.getByRole("region", { name: "Search results" });
  const necrologist = results.getByRole("link", { name: /^Necrologist Dedication/ });
  await expect(
    results.getByRole("link", { name: /^Reanimator Dedication/ }),
  ).toBeVisible();
  await expect(necrologist).toHaveCount(0);
  const drawer = await openAdvanced(page);
  await expect(drawer.getByText("From a spell slot", { exact: true })).toBeVisible();
  await drawer
    .getByRole("button", { name: "Remove spell access requirement" })
    .press("Enter");
  await expect(drawer.getByText("From a spell slot", { exact: true })).toHaveCount(0);
  await expect(drawer.getByRole("button", { name: "Edit Spell values" })).toBeFocused();
  await expect(necrologist).toBeVisible();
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

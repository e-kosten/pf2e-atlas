import { expect, test, type Page } from "@playwright/test";

const PSI_DEVELOPMENT = "feats-srd:HkbP5zbN2meRiP7w";
const PARALLEL_BREAKTHROUGH = "feats-srd:KgD26HpSrKyciB8f";
const IMAGINARY_WEAPON = "spells-srd:sUr5KCpeE6AXfvPp";
const ASTRAL_RAIN = "spells-srd:nUSi2B7RhIKjaiXQ";
const LAY_ON_HANDS = "spells-srd:zNN9212H2FGfM7VS";
const FIREBALL = "spells-srd:sxQZ6yqTn0czJxVd";
const OTHERWORLDLY_MAGIC = "feats-srd:Pat4H0VbmApblZxc";
const ANIMIST = "classes:9KiqZVG9r5g8mC4V";
const PSYCHIC = "classes:Inq4gH3P5PYjSQbD";
const FIGHTER = "classes:8zn3cD6GSmoo1LW4";
const BASIC_WIZARD_SPELLCASTING = "feats-srd:SHUfHzElHZPXJFiP";

async function openProgression(page: Page, record: string) {
  await page.goto(`/records/${record}?record_view=explore&record_tab=progression`);
}

async function openSpellAccess(page: Page) {
  await page.getByText("Spell access", { exact: true }).press("Enter");
}

test("Psychic choices show the exact conditional routes in both directions", async ({
  page,
}) => {
  await openProgression(page, PSI_DEVELOPMENT);
  await openSpellAccess(page);
  await page.getByText("Show spell options", { exact: true }).press("Enter");
  await expect(page.getByRole("link", { name: "Imaginary Weapon" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Astral Rain" })).toHaveCount(0);

  await openProgression(page, PARALLEL_BREAKTHROUGH);
  await openSpellAccess(page);
  await page.getByText("Show spell options", { exact: true }).press("Enter");
  await expect(page.getByRole("link", { name: "Imaginary Weapon" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Astral Rain" })).toHaveCount(0);

  await openProgression(page, IMAGINARY_WEAPON);
  await expect(page.getByRole("link", { name: "Psi Development" })).toBeVisible();
  await openProgression(page, ASTRAL_RAIN);
  await expect(page.getByRole("heading", { name: "Available through" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Parallel Breakthrough" })).toHaveCount(
    0,
  );
});

test("fixed grants and spell list additions have distinct available-through labels", async ({
  page,
}) => {
  await openProgression(page, LAY_ON_HANDS);
  await expect(
    page.getByRole("link", { name: "Blessed One Dedication" }),
  ).toBeVisible();
  await expect(page.getByText("Grants devotion spell", { exact: true })).toBeVisible();

  await openProgression(page, FIREBALL);
  await expect(page.getByRole("link", { name: "Sarenrae" })).toBeVisible();
  await expect(
    page.getByText("Adds to cleric spell list", { exact: true }).first(),
  ).toBeVisible();
});

test("advancement retains split tracks, qualified slots and archetype thresholds", async ({
  page,
}) => {
  await page.setViewportSize({ width: 430, height: 850 });
  await openProgression(page, ANIMIST);
  await openSpellAccess(page);
  await page
    .getByText("Spell slots by character level", { exact: true })
    .press("Enter");
  const table = page.getByRole("table", { name: "Spell slots by character level" });
  await expect(table.getByRole("row")).toHaveCount(21);
  const scroller = page.getByRole("region", { name: "Spell slot schedule" });
  await expect
    .poll(() =>
      scroller.evaluate((element) => element.scrollWidth > element.clientWidth),
    )
    .toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(430);
  await scroller.focus();
  await expect(scroller).toBeFocused();
  await expect(table.getByText("0+1*").first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Supreme Incarnation" })).toBeVisible();

  await openProgression(page, PSYCHIC);
  await openSpellAccess(page);
  await page
    .getByText("Spell slots by character level", { exact: true })
    .press("Enter");
  const finalRow = table
    .getByRole("row")
    .filter({ has: page.getByRole("rowheader", { name: "20", exact: true }) });
  await expect(finalRow.getByRole("cell").last()).toHaveText("1†");
  await expect(page.getByRole("link", { name: "Mind Over Matter" })).toBeVisible();

  await openProgression(page, BASIC_WIZARD_SPELLCASTING);
  await openSpellAccess(page);
  await page
    .getByText("Spell slots by character level", { exact: true })
    .press("Enter");
  await expect(table.getByRole("rowheader")).toHaveText(["4", "6", "8"]);
  await openProgression(page, FIGHTER);
  await expect(page.getByText("Class feats", { exact: true })).toBeVisible();
  await expect(page.getByText("Spell access", { exact: true })).toHaveCount(0);
});

test("a broad cantrip choice opens ordinary spell Search", async ({ page }) => {
  await openProgression(page, OTHERWORLDLY_MAGIC);
  await openSpellAccess(page);
  const browse = page.getByRole("link", { name: "Browse arcane cantrips" });
  await expect(browse).toBeVisible();
  await browse.click();
  await expect(page).toHaveURL(/\/search/);
});

test("the Graph expands one Psychic choice into its named spell options", async ({
  page,
}) => {
  const label = "Choose a second psi cantrip";
  await page.goto(
    `/records/${PSI_DEVELOPMENT}?record_view=explore&record_tab=progression&record_progression_view=graph`,
  );
  const entry = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(entry.getByRole("link", { name: "Imaginary Weapon" })).toHaveCount(0);
  await entry.getByRole("button", { name: `Show ${label} in graph` }).press("Enter");
  await expect(
    entry.getByRole("button", { name: `Locate ${label} in graph` }),
  ).toBeVisible();

  await page.locator(".x6-node").filter({ hasText: label }).click();
  const spell = entry.getByRole("link", { name: "Imaginary Weapon", exact: true });
  await expect(spell).toHaveAttribute("href", /sUr5KCpeE6AXfvPp\?rank=1$/);
  await expect(
    entry.getByText(/Surface psi cantrip.*The Tangible Dream/),
  ).toBeVisible();
  await expect(entry.getByRole("link", { name: "Astral Rain" })).toHaveCount(0);
});

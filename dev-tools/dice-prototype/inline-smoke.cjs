const { chromium, expect } = require("@playwright/test");
const assert = require("node:assert/strict");
const { requestRoll } = require("./roll-smoke-helpers.cjs");

const allSides = [4, 6, 8, 10, 12, 20];
const allTypes = "All dice types · d4 to d20";
const presets = [
  ["Fortune · keep higher", [20, 20], Math.max],
  ["Misfortune · keep lower", [20, 20], Math.min],
  ["Mixed dice · d8 + d6 + 4", [8, 6]],
  ["Large pool · 8d6", Array(8).fill(6)],
  [allTypes, allSides],
  ...allSides.map((sides) => [`Single d${sides}`, [sides]]),
];

// The virtual list can detach an option while Playwright scrolls to click it.
async function choosePreset(page, label) {
  const select = page.getByRole("combobox", { name: "Comparison dice" });
  await select.click();
  await expect(select).toHaveAttribute("aria-expanded", "true");
  const seen = new Set();
  for (;;) {
    const current = await select.evaluate((input) =>
      document.getElementById(input.getAttribute("aria-activedescendant"))?.getAttribute("aria-label"),
    );
    if (current === label) break;
    assert(!seen.has(current), `Missing preset: ${label}`);
    seen.add(current);
    await select.press("ArrowDown");
  }
  await select.press("Enter");
}

(async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto("http://127.0.0.1:8820");
    const grid = page.locator(".inline-grid");
    const roll = page.getByRole("button", { name: "Roll all", exact: true });
    await expect(page.getByText(allTypes, { exact: true })).toBeVisible();
    await expect(grid.locator(".dice-example")).toHaveCount(6);
    await expect(grid.locator("h3")).toHaveText(["Spin", "Tumble", "Rock", "Spin", "Tumble", "Rock"]);

    async function checkRoll(sides, keep, whilePending) {
      const response = await requestRoll(page, roll, { whilePending });
      const receipt = await response.json();
      await expect(roll).toBeEnabled({ timeout: 10000 });
      await expect(page.getByRole("alert")).toHaveCount(0);
      const dice = receipt.groups.flatMap((group) => group.dice);
      assert.deepEqual(dice.map((die) => die.sides), sides);
      const values = dice.map((die) => die.value);
      await expect(grid.locator(".dice-example")).toHaveCount(6);
      for (const card of await grid.locator(".dice-example").all()) {
        await expect(card.getByRole("button", { name: "Breakdown" })).toBeVisible();
        await expect(card.locator(".die-face > span, .facet-value")).toHaveText(values.map(String));
        await expect(card.locator(".die-caption")).toHaveText(
          dice.map((die) => "d" + die.sides + (die.kept ? "" : " · dropped")),
        );
        if (keep) {
          await expect(card.locator(".discarded")).toHaveCount(1);
          await expect(card.locator(".die:not(.discarded) .die-face")).toHaveText([String(keep(...values))]);
        }
      }
    }

    for (const [label, sides, keep] of presets) {
      await choosePreset(page, label);
      await checkRoll(sides, keep);
      if (label === allTypes) await page.screenshot({ path: "evidence/all-dice-types.png", fullPage: true });
      if (keep === Math.max) await page.screenshot({ path: "evidence/inline-fortune.png", fullPage: true });
      console.log("PASS", label);
    }
    await page.setViewportSize({ width: 390, height: 844 });
    await checkRoll([20]);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    await page.screenshot({ path: "evidence/inline-phone.png", fullPage: true });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await expect(grid.locator("canvas")).toHaveCount(0);
    await checkRoll([20], undefined, async () => {
      await expect(grid.locator('[aria-busy="true"]')).toHaveCount(6);
      assert.equal(await grid.locator(".rolling").count(), 0);
      assert.equal(await grid.locator(".die-face").evaluateAll((elements) =>
        elements.some((el) => el.getAnimations().length > 0),
      ), false);
    });
    await expect(grid.locator(".rolling")).toHaveCount(0);
    assert.deepEqual(errors, []);
    console.log("PASS phone, reduced motion, no page errors");
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});

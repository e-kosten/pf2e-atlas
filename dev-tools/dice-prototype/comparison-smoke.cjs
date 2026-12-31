const { chromium, expect } = require("@playwright/test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { requestRoll } = require("./roll-smoke-helpers.cjs");

(async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto("http://127.0.0.1:8820");
    await page.getByText("Animation comparison", { exact: true }).click();
    await page.getByText("Earlier tray experiments", { exact: true }).click();
    const roll = page.getByRole("button", { name: "Roll all", exact: true });
    const grid = page.locator(".comparison-grid");
    await expect(roll).toBeEnabled({ timeout: 30000 });

    async function checkRoll(label, reduced = false) {
      const response = await requestRoll(page, roll);
      const [result] = (await response.json()).groups;
      assert.equal(result.label, label);
      await expect(roll).toBeEnabled({ timeout: reduced ? 5000 : 35000 });
      await expect(grid.getByRole("alert")).toHaveCount(0);
      await expect(grid.locator('[data-engine="custom"] .die-face > span')).toHaveText(
        result.dice.map((die) => String(die.value)),
      );
      if (reduced) {
        await expect(grid.locator(".comparison-receipt")).toHaveText(["Animation paused", "Animation paused"]);
      } else {
        const supplied = grid.locator('[data-engine="three"] .comparison-receipt');
        await expect(supplied.locator("strong")).toHaveText(`Total ${result.total}`);
        await expect(supplied.locator("p")).toHaveText(result.breakdown);
        await expect(grid.locator('[data-engine="box"] .comparison-receipt strong')).toHaveText(/^Total \d+$/);
      }
    }

    const initiative = "Initiative · d20 + 5";
    for (const label of [
      "Damage · 2d6 + 4",
      "Mixed dice · d8 + d6 + 4",
      "Keep higher · 2d20 + 8",
      "Keep lower · 2d20 + 8",
      "Large pool · 8d6",
      initiative,
    ]) {
      await page.getByRole("combobox", { name: "Comparison dice" }).click();
      await page.getByText(label, { exact: true }).last().click();
      await checkRoll(label);
      console.log("PASS", label, await grid.locator("small.muted").allTextContents());
    }
    fs.mkdirSync("evidence", { recursive: true });
    await page.screenshot({ path: "evidence/comparison-desktop.png", fullPage: true });
    await page.setViewportSize({ width: 390, height: 844 });
    await checkRoll(initiative);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    await page.screenshot({ path: "evidence/comparison-phone.png", fullPage: true });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await expect(page.locator(".comparison-stage iframe")).toHaveCount(0);
    await checkRoll(initiative, true);
    assert.deepEqual(errors, []);
    console.log("PASS phone, reduced motion, no page errors");
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});

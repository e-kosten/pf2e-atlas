const { chromium, expect } = require("@playwright/test");
const assert = require("node:assert/strict");
const { requestRoll } = require("./roll-smoke-helpers.cjs");

(async () => {
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage();
    await page.goto("http://127.0.0.1:8820");
    await page.getByText("Animation comparison", { exact: true }).click();
    const roll = page.getByRole("button", { name: "Roll all", exact: true });
    const card = page.locator('[data-engine="plain-spin"]');
    const faces = card.locator(".die-face");
    const movingCount = () => faces.evaluateAll((elements) =>
      elements.filter((el) => el.getAnimations().some((a) => a.playState === "running")).length,
    );
    const positions = () => faces.evaluateAll((elements) =>
      elements.map((el) => el.getBoundingClientRect().toJSON()),
    );
    let resting;
    const response = await requestRoll(page, roll, {
      async whilePending() {
        await expect(faces).toHaveCount(6);
        await expect.poll(movingCount).toBe(6);
        await expect.poll(movingCount).toBe(0);
        await expect(roll).toBeDisabled();
        await expect(card.locator(".roll-result")).toHaveAttribute("aria-busy", "true");
        const transforms = await faces.evaluateAll((els) => els.map((el) => getComputedStyle(el).transform));
        assert.deepEqual(transforms, Array(6).fill("none"));
        resting = await positions();
      },
    });
    const receipt = await response.json();
    await expect(roll).toBeEnabled();
    await expect(card.locator(".die-face > span")).toHaveText(
      receipt.groups.map((group) => String(group.dice[0].value)),
    );
    assert.deepEqual(await positions(), resting);
    console.log("PASS spinning dice settle upright before delayed result; no position change on reveal");
  } finally {
    await browser.close();
  }
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});

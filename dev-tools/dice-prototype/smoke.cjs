const { chromium, expect } = require("@playwright/test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const { requestRoll } = require("./roll-smoke-helpers.cjs");
(async () => {
  fs.mkdirSync("evidence", { recursive: true });
  const browser = await chromium.launch();
  try {
    const page = await browser.newPage({
      viewport: { width: 1440, height: 1000 },
    });
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto("http://127.0.0.1:8820");
    await page.getByText("Initiative", { exact: true }).click();
    const batch = await requestRoll(page,
      page.getByRole("button", { name: "Roll unrolled (4)", exact: true }),
    );
    const { groups } = await batch.json();
    const actors = ["Kobold Warrior 1", "Kobold Warrior 2", "Kobold Scout", "Ogre Warrior"];
    assert.deepEqual(groups.map((g) => g.label), actors.map((name) => name + " · Perception"));
    assert.deepEqual(groups.map((g) => g.modifier), [3, 3, 8, 5]);
    await page
      .getByRole("button", { name: "Roll unrolled (0)", exact: true })
      .waitFor();
    await expect(page.locator(".initiative-row .roll-total")).toHaveText(
      groups.map((g) => `+${g.modifier} = ${g.total}`),
    );
    const order = page.locator(".initiative-order span");
    const entries = actors.map((name, index) => `${groups[index].total} ${name}`);
    assert.deepEqual((await order.allTextContents()).sort(), entries.sort());
    const totals = groups.map((g) => g.total).sort((a, b) => b - a);
    await expect(order.locator("b")).toHaveText(totals.map(String));
    await page.screenshot({
      path: "evidence/initiative-desktop.png",
      fullPage: true,
    });
    await page.getByText("Attacks & dice", { exact: true }).click();
    for (const name of [
      "Damage",
      "Mixed dice",
      "Keep higher",
      "Keep lower",
      "Eight dice",
    ]) {
      const card = page
        .locator(".dice-example")
        .filter({ has: page.getByRole("heading", { name, exact: true }) });
      await card.getByRole("button", { name: "Roll", exact: true }).click();
      await card.getByRole("button", { name: "Breakdown" }).first().waitFor();
      if (name === "Damage") {
        await expect(card.locator(".component-label span")).toHaveText(["Slashing", "Fire"]);
        await expect(card.locator(".component").first().locator(".die-caption")).toHaveText(["d6", "d6"]);
        await expect(card.locator(".component").last().locator(".die-caption")).toHaveText(["d6"]);
      }
      if (name === "Mixed dice")
        await expect(card.locator(".die-caption")).toHaveText(["d8", "d6"]);
      if (name.startsWith("Keep"))
        assert.equal(await card.locator(".discarded").count(), 1);
      if (name === "Eight dice")
        assert.equal(await card.locator(".die").count(), 8);
    }
    await page.screenshot({
      path: "evidence/dice-desktop.png",
      fullPage: true,
    });
    await page.getByText("Roll table", { exact: true }).first().click();
    await page.getByRole("button", { name: "Roll table", exact: true }).click();
    await page.locator(".table-rows .matched").waitFor();
    const value = Number(await page.locator(".table-result .die-face > span").textContent());
    const terrain = [
      [3, "Plains"], [5, "Desert"], [7, "Aquatic (lake, sea, or ocean)"],
      [9, "Mountain"], [11, "Forest"], [12, "Swamp"], [13, "Arctic"], [20, "Match the previous hex"],
    ].find(([upper]) => value <= upper);
    assert(value >= 1 && terrain, "Expected a d20 terrain result");
    await expect(page.locator(".table-rows .matched span:nth-child(2)")).toHaveText([terrain[1]]);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.getByText("Attacks & dice", { exact: true }).click();
    await page.screenshot({ path: "evidence/dice-phone.png", fullPage: true });
    assert.equal(
      await page.evaluate(
        () => document.documentElement.scrollWidth > innerWidth,
      ),
      false,
    );
    await page
      .getByRole("button", { name: "Preview settings", exact: true })
      .click();
    const pop = page.locator(".settings");
    await pop
      .locator("label")
      .filter({ hasText: "Simulate failure" })
      .getByRole("switch")
      .click();
    await page
      .getByRole("button", { name: "Preview settings", exact: true })
      .click();
    const attack = page
      .locator(".dice-example")
      .filter({
        has: page.getByRole("heading", { name: "Crossbow", exact: true }),
      });
    const failure = await requestRoll(page,
      attack.getByRole("button", { name: "Roll", exact: true }), { status: 503 },
    );
    await attack.getByRole("alert").waitFor();
    const retry = await requestRoll(page, attack.getByRole("button", { name: "Retry", exact: true }));
    const original = failure.request().postDataJSON();
    const repeated = retry.request().postDataJSON();
    assert.equal(repeated.id, original.id);
    assert.deepEqual(repeated.groups, original.groups);
    await attack
      .getByRole("button", { name: "Breakdown", exact: true })
      .waitFor();
    assert.equal(await attack.getByRole("alert").count(), 0);
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.getByText("Initiative", { exact: true }).click();
    await requestRoll(page, page.getByRole("button", { name: "Roll Kobold Warrior 1", exact: true }), {
      status: 503,
      async whilePending() {
        await expect(page.locator('.initiative-row [aria-busy="true"]')).toHaveCount(1);
        assert.equal(await page.locator(".rolling").count(), 0);
      },
    });
    await expect(page.getByRole("alert")).toContainText("Roll unavailable");
    assert.equal(await page.locator(".rolling").count(), 0);
    assert.deepEqual(errors, []);
    console.log(
      "PASS: batch attribution, mixed dice, separate damage, keep/drop,8dice, table, phone width, failure/retry, reduced-motion; no browser errors",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

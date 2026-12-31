import { expect, test, type Page } from "@playwright/test";

import {
  graphCard as card,
  openQuick,
  drawGraph,
  followPeer,
  expectPeer,
  removePeer,
  detailsPanel,
  confirmation,
  quickEntry,
  expectNoQuickEntry,
  closePicker as closeQuick,
} from "./progressionGraph";
import { renderedContrast } from "./renderedContrast";
import type { ProgressionSubjectRequest } from "../src/generated/atlas";

test("a prerequisite drawn between two archetype members also counts from the reverse side", async ({
  page,
}) => {
  const dedication = "Aldori Duelist Dedication";
  const pool = "Aldori Duelist archetype feats";
  await page.goto(
    "/characters/progression?record=feats-srd%3ApI97a5xSg4LbBY1g&view=graph",
  );
  await drawGraph(page, pool, dedication);
  await drawGraph(page, "Aldori Parry", pool);
  await drawGraph(page, "Aldori Riposte", pool);
  // Find can only see drawn cards. Finding a card in the other branch
  // selects it without adding its still-undrawn prerequisite relationship.
  await closeQuick(page);
  const previous = page.getByRole("button", { name: "Previous view" });
  await card(page, "Aldori Parry").press("/");
  const find = page.getByRole("textbox", { name: "Find drawn cards" });
  await find.fill("Aldori Riposte");
  await find.press("Enter");
  await expect(card(page, "Aldori Riposte")).toHaveAttribute("aria-pressed", "true");
  await expect(previous).toBeEnabled();
  await drawGraph(page, "Aldori Parry", "Aldori Riposte");
  await expect(previous).toBeDisabled();
  const picker = await openQuick(page, "Aldori Parry");
  await expect(picker.getByText(dedication, { exact: true })).toBeVisible();
  await expect(picker.getByText("Aldori Riposte", { exact: true })).toHaveCount(0);
  await closeQuick(page);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  const restored = await openQuick(page, "Aldori Parry");
  await expect(restored.getByText("Aldori Riposte", { exact: true })).toBeVisible();
});

const ambition = "feats-srd:PodajLVxqYSAqVox";
const psychic = "feats-srd:OW3W2vMARiojda7e";
const adopted = "feats-srd:ihN8gkHSdPG9Trte";
const inspector = (page: Page) =>
  page.getByRole("complementary", { name: "Selected graph entry" });
const currentPath = (page: Page) =>
  page.getByRole("group", { name: "Current path", exact: true });
const action = (page: Page, name: string) =>
  inspector(page).getByRole("button", { name, exact: true });

async function preview(page: Page, name: string) {
  const row = await quickEntry(page, name);
  await row.getByRole("button", { name: "Preview " + name, exact: true }).click();
  return page
    .getByRole("region", { name: "Preview " + name, exact: true })
    .getByRole("link", {
      name: "Explore from " + name,
      exact: true,
    });
}

async function readChoice(page: Page, name: string) {
  const row = await quickEntry(page, name);
  await row.getByRole("link", { name: "Preview " + name, exact: true }).click();
  return page
    .getByRole("dialog", { name, exact: true })
    .getByRole("link", { name: "Explore from " + name, exact: true });
}

async function allChoices(page: Page) {
  const panel = await openQuick(page);
  await panel.getByRole("textbox").fill("");
  return panel;
}
async function expectLevel(page: Page, n: number) {
  const panel = await allChoices(page);
  await expect(
    panel.getByRole("region", { name: new RegExp("· Level " + n + "$") }),
  ).toBeVisible();
  await closeQuick(page);
}

async function selectInput(page: Page, name: string, value: string) {
  await closeQuick(page);
  const control = currentPath(page).getByRole("combobox", { name, exact: true });
  await control.click();
  await control.fill(value);
  await page
    .locator(".ant-select-dropdown:visible")
    .getByText(value, { exact: true })
    .click();
}

async function chooseClass(page: Page, value: string, count: number) {
  await selectInput(page, "Your class", value);
  await expect(currentPath(page)).toContainText(value);
  await expect(currentPath(page)).toContainText("Leads to " + count + " options");
}

test("a cold scoped Graph can compare classes across List visits and remove either branch independently", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
  await expect(currentPath(page)).toHaveCount(0);
  await (await preview(page, "Choose a class feat")).click();
  // Leave the triggering rule mounted while the new graph is prepared.
  await expect(currentPath(page)).toBeVisible();
  await expect(
    page.getByRole("dialog", { name: "Add connections for Natural Ambition" }),
  ).toBeHidden();
  await chooseClass(page, "Wizard", 5);
  await expect(page).toHaveURL(/[?&]scope=.+&view=graph/);
  await page.reload();
  const source = card(page, "Choose a class feat");
  const reach = card(page, "Reach Spell");
  const charge = card(page, "Sudden Charge");
  await expect(source).toHaveAccessibleDescription("Leads to 212 options");
  await expect(
    currentPath(page).getByText("Current path", { exact: true }),
  ).toBeVisible();
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  await drawGraph(page, "Reach Spell");
  await expect(reach).toHaveCount(1);
  await expect(reach).toContainText("Wizard");
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(/view=list/);
  await expect(currentPath(page)).toContainText("Wizard");
  await chooseClass(page, "Fighter", 10);
  await page.getByText("Graph", { exact: true }).click();
  await expect(currentPath(page)).toContainText("Fighter");
  await expect(reach).toHaveCount(1);
  await expect(charge).toHaveCount(0);
  await drawGraph(page, "Sudden Charge");
  await expect(charge).toContainText("Fighter");
  const paths = inspector(page).getByRole("group", { name: "Drawn paths" });
  const wizard = paths.getByRole("button", { name: /Wizard/ });
  await wizard.press("Enter");
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  await expect(wizard).toHaveAttribute("aria-pressed", "true");
  const fighter = paths.getByRole("button", { name: /Fighter/ });
  await wizard.hover();
  expect(await renderedContrast(wizard)).toBeGreaterThanOrEqual(4.5);
  await expect(wizard.locator("svg")).toBeVisible();
  await expect(fighter.locator("svg")).toHaveCount(0);
  await expect(wizard).not.toHaveCSS(
    "border-top-color",
    await fighter.evaluate((el) => getComputedStyle(el).borderTopColor),
  );
  // Switch from keyboard to pointer while the inspector title has focus.
  // The first click must remove exactly that connection.
  await removePeer(page, "Reach Spell");
  await expect(reach).toHaveCount(0);
  await expect(charge).toHaveCount(1);
  await expect(card(page, "Natural Ambition")).toHaveCount(0);
  await paths.getByRole("button", { name: /Fighter/ }).click();
  await expect(currentPath(page)).toContainText("Leads to 10 options");
  await expectPeer(page, "Sudden Charge");
  await expect(source).toHaveCount(1);
});

async function drawAndFollow(page: Page, name: string) {
  await drawGraph(page, name);
  await followPeer(page, name);
}

test("entering Graph at a granted skill reuses its member when tracing back through the choice", async ({
  page,
}) => {
  test.setTimeout(75_000);
  const member = "Bloodline: Aberrant";
  const skill = "Trained in Occultism";
  await page.goto(
    "/characters/progression?record=classes%3A15Yc1r6s9CEhSTMe&view=list",
  );
  for (const name of ["Choose a bloodline", member, skill])
    await page.getByRole("link", { name, exact: true }).click();
  await expect(page.getByRole("heading", { name: skill, exact: true })).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();

  await drawAndFollow(page, member);
  await drawAndFollow(page, "Choose a bloodline");
  await drawGraph(page, "Sorcerer Dedication");
  await expectPeer(page, "Sorcerer Dedication");
  await followPeer(page, member);
  await expectPeer(page, skill);
  await expect(card(page, member)).toHaveCount(1);
  await expect(card(page, "Sorcerer Dedication")).toHaveCount(1);
});

test("editing a shared member keeps the drawing and its skill returns to the edited visit", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=classfeatures%3AD8qtAo2w4jsqjBrM&view=graph",
  );
  await drawGraph(page, "Choose a spellcasting archetype");
  await card(page, "Choose a spellcasting archetype").click();
  await drawGraph(page, "Psychic Dedication", "Choose a spellcasting archetype");
  await followPeer(page, "Psychic Dedication");
  await selectInput(page, "Conscious mind", "The Distant Grasp");
  await expect(currentPath(page)).toContainText("The Distant Grasp");
  await expect(currentPath(page)).toContainText("Leads to 9 options");
  await expect(card(page, "Eldritch Trickster")).toHaveCount(1);
  await drawGraph(page, "Telekinetic Projectile");
  await expect(card(page, "Telekinetic Projectile")).toHaveCount(1);
  await drawAndFollow(page, "Trained in Occultism");

  await followPeer(page, "Psychic Dedication");
  await expect(currentPath(page)).toContainText("The Distant Grasp");
  await expect(currentPath(page)).toContainText("Leads to 9 options");
  await followPeer(page, "First psi cantrip");
  await expectPeer(page, "Telekinetic Projectile");
  await expect(card(page, "Psychic Dedication")).toHaveCount(1);
  await expect(card(page, "Eldritch Trickster")).toHaveCount(1);
});

test("removing a shared supplier retires only its contributed benefit", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=classes%3AInq4gH3P5PYjSQbD&view=graph",
  );
  const choice = "Choose a conscious mind";
  await drawGraph(page, choice);
  await card(page, choice).click();
  await drawGraph(page, "Psychic Dedication", choice);
  await expectPeer(page, "Psychic Dedication");
  await drawGraph(page, "The Tangible Dream");
  await card(page, "The Tangible Dream").click();
  for (const via of [
    "Psychic class spells",
    "Psi Development with The Tangible Dream",
  ]) {
    const panel = await openQuick(page, "The Tangible Dream");
    await panel.getByRole("textbox").fill("Imaginary Weapon");
    const section = panel.getByRole("region", { name: via, exact: true });
    if (via.startsWith("Psi Development"))
      await expect(section).toContainText("Psychic Dedication");
    await section
      .locator(".progression-graph__next")
      .filter({ hasText: "Imaginary Weapon" })
      .click();
    await expect(panel).toBeVisible();
    await expect(
      section
        .locator(".progression-graph__next")
        .filter({ hasText: "Imaginary Weapon" }),
    ).toHaveCount(0);
    await expect(card(page, "Imaginary Weapon")).toHaveCount(1);
  }
  await closeQuick(page);
  await expect(card(page, "Psi Development")).toHaveCount(1);
  await card(page, "Second psi cantrip").click();
  const highlighted = page.locator("[data-connector-endpoint]");
  await expect(
    highlighted.filter({ has: card(page, "Psychic Dedication") }),
  ).toHaveCount(1);
  await expect(highlighted.filter({ has: card(page, "Psychic") })).toHaveCount(0);
  await card(page, choice).click();
  await card(page, "Psychic Dedication").press("Delete");
  const alert = page.getByRole("alertdialog");
  await expect(alert).toContainText("Psi Development");
  await expect(alert).toContainText("Second psi cantrip");
  await expect(alert).toContainText(/Keeps .*Imaginary Weapon/);
  await alert.getByRole("button", { name: /^Remove/ }).click();
  await expect(card(page, "Psychic Dedication")).toHaveCount(0);
  await expect(card(page, "Psi Development")).toHaveCount(0);
  await expect(card(page, "Second psi cantrip")).toHaveCount(0);
  await expect(card(page, "Imaginary Weapon")).toHaveCount(1);
  await card(page, "The Tangible Dream").click();
  await expectPeer(page, "Imaginary Weapon");
  await expect(inspector(page)).not.toContainText("Psi Development");
});

test("following each first cantrip carries just that decision through the graph", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(psychic) + "&view=graph",
  );
  await selectInput(page, "Conscious mind", "The Tangible Dream");
  await expect(currentPath(page)).toContainText("Leads to 9 options");
  const visit = page.url();
  for (const spell of ["Shield", "Figment"]) {
    await drawGraph(page, spell);
    await expect(card(page, spell)).toHaveCount(1);
  }
  for (const [pick, other] of [
    ["Shield", "Figment"],
    ["Figment", "Shield"],
  ]) {
    await card(page, pick).click();
    const follow = inspector(page).getByRole("link", {
      name: "Continue to Psi Development",
    });
    await follow.click();
    await expect(currentPath(page)).toContainText("Leads to 2 options");
    await expect(currentPath(page)).toContainText(pick);
    const panel = await openQuick(page, "Psi Development");
    await panel.getByRole("textbox").fill("");
    await expect(panel.getByText(other, { exact: true })).toBeVisible();
    await expect(panel.getByText(pick, { exact: true })).toHaveCount(0);
    await expect(panel.getByText("Imaginary Weapon", { exact: true })).toBeVisible();
    await closeQuick(page);
    await page.goBack();
    await expect(page).toHaveURL(visit);
    await expect(card(page, "Shield")).toHaveCount(1);
    await expect(card(page, "Figment")).toHaveCount(1);
    if (pick === "Shield") {
      await card(page, "Psychic Dedication").click();
      await inspector(page)
        .getByRole("group", { name: "Drawn paths" })
        .getByRole("button", { name: "The Tangible Dream", exact: true })
        .click();
    }
  }
});

for (const control of ["category and single additions", "checklist"]) {
  test(
    "Improved Flexibility draws all three immediate destinations from the " + control,
    async ({ page }) => {
      await page.goto(
        "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
      );
      const panel = await openQuick(page);
      if (control === "checklist") {
        await panel.getByRole("button", { name: "Select multiple" }).click();
        await panel.getByRole("checkbox", { name: "Select Choices" }).check();
        await panel.getByRole("checkbox", { name: /Ultimate Flexibility/ }).check();
        await panel.getByRole("button", { name: "Add 3", exact: true }).click();
      } else {
        await panel.getByRole("button", { name: "Add 2 for Choices" }).click();
        await expect(card(page, "First daily feat")).toBeVisible();
        await expect(panel).toBeVisible();
        await panel.getByRole("button", { name: /^Ultimate Flexibility/ }).click();
      }
      for (const name of [
        "First daily feat",
        "Second daily feat",
        "Ultimate Flexibility",
      ]) {
        await expect(card(page, name)).toHaveCount(1);
      }
      for (const [name, level, count] of [
        ["First daily feat", 8, 69],
        ["Second daily feat", 14, 102],
      ] as const) {
        await expect(card(page, name)).toHaveAccessibleName(
          name + ", Up to level " + level,
        );
        await expect(card(page, name)).toHaveAccessibleDescription(
          "Leads to " + count + " options",
        );
        await expect(card(page, name)).not.toContainText(
          "Through Improved Flexibility",
        );
      }
      await expect(card(page, "Sudden Charge")).toHaveCount(0);
      await expect(page.locator("[data-graph-node]")).toHaveCount(5);
    },
  );
}

test("a wider ordinary pool keeps drawn offers and only Draw adds its own origin", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(
    "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
  );
  await expect(card(page, "Improved Flexibility")).toContainText("Leads to 3 options");
  const pool = "Fighter class feats";
  const level = inspector(page).locator("[data-progression-input=level]");
  const limit = async (n: number, mode = "Up to") => {
    const radio = inspector(page).getByRole("radio", { name: mode, exact: true });
    if (!(await radio.isChecked())) {
      const previous = await level
        .getByText(/^\d+$/)
        .filter({ visible: true })
        .first()
        .innerText();
      await inspector(page)
        .getByRole("radiogroup", { name: "Feat level mode" })
        .getByText(mode, { exact: true })
        .click();
      await expect(radio).toBeChecked();
      await expect(
        level.getByText(previous, { exact: true }).filter({ visible: true }).first(),
      ).toBeVisible();
    }
    await level.getByRole("combobox").click();
    const name = (mode === "Up to" ? "Up to level " : "At level ") + n;
    await page.getByRole("option", { name, exact: true }).click();
    await expect(
      level.getByText(String(n), { exact: true }).filter({ visible: true }).first(),
    ).toBeVisible();
  };
  for (const [name, count] of [
    ["First daily feat", 69],
    ["Second daily feat", 102],
  ] as const) {
    await drawGraph(page, name);
    await expect(card(page, name)).toContainText("Leads to " + count + " options");
  }
  await followPeer(page, "Second daily feat");
  await expect(
    page.getByRole("dialog", { name: "Add connections for Second daily feat" }),
  ).toBeVisible();
  await closeQuick(page);
  // Both offers come from the same record. Their controls must retain
  // the original limits even when the current filter is the same.
  for (const [name, cap] of [
    ["First daily feat", 8],
    ["Second daily feat", 14],
  ] as const) {
    await expect(card(page, name)).toContainText("Up to level " + cap);
    await card(page, name).click();
    await expect(card(page, name)).toHaveAttribute("aria-pressed", "true");
    await expectPeer(page, "Improved Flexibility");
    await expect(inspector(page)).toContainText("of " + cap + "th level or lower");
  }
  await limit(3, "At level");
  await expect(level.getByRole("combobox", { name: "Feat level" })).toHaveCount(1);
  await expect(inspector(page)).toContainText("No options match this level.");
  await expect(
    page.getByRole("button", { name: "Add connections for Second daily feat" }),
  ).toHaveCount(0);
  await limit(8);
  await expectLevel(page, 8);
  await expect(inspector(page)).not.toContainText("No options match this level.");
  await expect(
    (await openQuick(page)).getByRole("region", { name: /· Level 10$/ }),
  ).toHaveCount(0);
  await closeQuick(page);
  await expect(card(page, "Second daily feat")).toContainText(
    "Up to level 14 · Leads to 102 options",
  );
  await card(page, "First daily feat").click();
  await limit(4);
  await card(page, "Second daily feat").click();
  await expect(
    level.getByText("8", { exact: true }).filter({ visible: true }).first(),
  ).toBeVisible();
  await expect(inspector(page).getByRole("radio", { name: "Up to" })).toBeChecked();
  await expectLevel(page, 8);

  await drawGraph(page, "Sudden Charge");
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
  await limit(14);
  await expectLevel(page, 14);

  await expectPeer(page, "Sudden Charge");
  await card(page, "First daily feat").click();
  await expect(
    level.getByText("4", { exact: true }).filter({ visible: true }).first(),
  ).toBeVisible();
  await expect(inspector(page).getByRole("radio", { name: "Up to" })).toBeChecked();
  await limit(16);
  await expect(
    inspector(page).getByRole("heading", { name: "Fighter class feats", exact: true }),
  ).toBeVisible();
  await expectLevel(page, 16);
  await expect(card(page, pool)).toHaveCount(0);
  await expect(card(page, "First daily feat")).toHaveCount(1);
  await expect(card(page, "Second daily feat")).toHaveCount(1);

  await drawGraph(page, "Sudden Charge");
  await expect(card(page, pool)).toContainText("Leads to 117 options");
  await expect(card(page, pool)).not.toContainText("Up to level");
  // An ordinary browse and the independently assigned second daily feat
  // have different selection purposes even when they name the same feat.
  await expect(card(page, "Sudden Charge")).toHaveCount(2);
  await page.goBack();
  await expect(card(page, pool)).toHaveCount(0);
  await expect(card(page, "First daily feat")).toHaveAttribute("aria-pressed", "true");
});

test("a widened pool and its original offer support independent drawing and removal", async ({
  page,
}) => {
  test.setTimeout(60_000);
  // Drawing a card can start the read before the inspector follows it.
  const release = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (read.kind === "choice_overview") {
      requested.resolve();
      await release.promise;
    }
    await route.continue();
  });
  const level = inspector(page).getByRole("combobox", { name: "Feat level" });
  try {
    const context = page.waitForEvent("requestfinished", (request) => {
      if (!request.url().endsWith("/api/progression/subject")) return false;
      const { read }: ProgressionSubjectRequest = request.postDataJSON();
      return read.kind === "path_context" && read.subject.kind === "pool";
    });
    await page.goto(
      "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
    );
    await drawGraph(page, "First daily feat");
    await followPeer(page, "First daily feat");
    await Promise.all([context, requested.promise]);
    await expect(
      inspector(page).getByRole("status", { name: "Checking connections…" }),
    ).toBeVisible();
    // The reader now owns the filter independently while the picker loads.
    await expect(level).toBeVisible();
  } finally {
    release.resolve();
  }
  await expect(
    page.getByRole("dialog", { name: "Add connections for First daily feat" }),
  ).toBeVisible();
  await closeQuick(page);
  await level.click();
  await page
    .locator(".ant-select-dropdown:visible")
    .getByRole("option", { name: "Up to level 16", exact: true })
    .click();
  await expect(
    inspector(page).getByRole("heading", { name: "Fighter class feats", exact: true }),
  ).toBeVisible();
  await expectLevel(page, 16);

  for (const feat of ["Sudden Charge", "Agile Shield Grip"]) {
    await drawGraph(page, feat);
    await expect(card(page, feat)).toHaveCount(1);
  }
  await card(page, "Sudden Charge").press("Delete");
  await card(page, "Agile Shield Grip").press("Delete");
  await expect(card(page, "Agile Shield Grip")).toHaveCount(0);
  await expect(card(page, "Sudden Charge")).toHaveCount(0);
  await drawGraph(page, "Sudden Charge");
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
  await expect(card(page, "First daily feat")).toHaveCount(1);
  await card(page, "Improved Flexibility").click();
  await removePeer(page, "First daily feat");
  await expect(card(page, "First daily feat")).toHaveCount(0);
  await expect(card(page, "Fighter class feats")).toHaveCount(1);
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
});

test("a selector is the only route from Natural Ambition to its answers", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
  const reach = card(page, "Reach Spell");
  const selector = "Choose a class feat";
  await drawGraph(page, selector);
  await expect(card(page, selector)).toHaveCount(1);
  await expectNoQuickEntry(page, "Reach Spell");
  await closeQuick(page);
  await followPeer(page, selector);
  await chooseClass(page, "Wizard", 5);
  await drawGraph(page, "Reach Spell");
  await expect(reach).toHaveCount(1);
  await expect(await allChoices(page)).toContainText("1 of 5 on graph");
  await closeQuick(page);
  await expectPeer(page, "Natural Ambition");
  await card(page, "Natural Ambition").click();
  await removePeer(page, selector);
  await expect(reach).toHaveCount(0);
  await expect(card(page, selector)).toHaveCount(0);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(reach).toHaveCount(1);
  await followPeer(page, selector);
  await expect(currentPath(page)).toContainText("Wizard");
  await expectPeer(page, "Reach Spell");
});

test("Elf draws two genuine collections and the adopted ancestry trace has an intermediate choice", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3APgKmsA2aKdbLU6O0&view=graph",
  );
  await expect(card(page, "Elf")).toHaveAccessibleDescription("Leads to 58 options");
  await expectNoQuickEntry(page, "Adopted Ancestry");
  await closeQuick(page);
  await (
    await allChoices(page)
  )
    .getByRole("button", { name: "Add 2 for Choices" })
    .click();
  await expect(card(page, "Elf heritages")).toHaveAccessibleDescription(
    "Leads to 8 options",
  );
  await expect(card(page, "Elf feats")).toHaveAccessibleDescription(
    "Leads to 50 options",
  );
  await expect(card(page, "Ancient Elf")).toHaveCount(0);
  await expect(card(page, "Elven Lore")).toHaveCount(0);
  await followPeer(page, "Elf feats");
  await expect(
    inspector(page).getByRole("link", { name: "Browse all Elf feats", exact: true }),
  ).toHaveCount(0);
  const adopted = await quickEntry(page, "Adopted Ancestry");
  const condition = /^Choose a common ancestry or one you have access to/;
  await expect(adopted).toContainText("Through Choose an ancestry");
  const book = adopted.getByRole("link", {
    name: "Preview Adopted Ancestry",
    exact: true,
  });
  await book.click();
  const rule = page
    .getByRole("dialog", { name: "Adopted Ancestry", exact: true })
    .getByRole("region", { name: "Connection rule", exact: true });
  await expect(
    rule.getByText("Through Choose an ancestry", { exact: true }),
  ).toBeVisible();
  await expect(rule.getByText(condition)).toHaveCount(1);
  await expect(rule).not.toContainText("Available through");
  await page.keyboard.press("Escape");
  await expect(book).toBeFocused();
  await drawGraph(page, "Adopted Ancestry");
  await expect(card(page, "Choose an ancestry")).toHaveCount(1);
  await expect(card(page, "Elf feats")).toHaveCount(1);
  const edges = page
    .getByRole("list", { name: "Graph connections" })
    .getByRole("button");
  await expect(
    edges.filter({ hasText: /^Adopted Ancestry offers Choose an ancestry$/ }),
  ).toHaveCount(1);
  await expect(
    edges.filter({ hasText: /^Choose an ancestry offers Elf feats$/ }),
  ).toHaveCount(1);
  await expect(edges.filter({ hasText: /^Adopted Ancestry .*Elf feats$/ })).toHaveCount(
    0,
  );
  await card(page, "Choose an ancestry").click();
  await expectPeer(page, "Elf feats");
});

test("Explore draws the restricted Elf feats card as one adopted ancestry answer without drawing its members", async ({
  page,
}) => {
  await page.goto(
    "/records/" + adopted + "?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).click();
  const graph = inspector(page);
  const elf = page.getByRole("link", { name: "Explore from Elf", exact: true });
  await drawGraph(page, "Choose an ancestry");
  await expect(elf).toHaveCount(0);
  await followPeer(page, "Choose an ancestry");
  const book = (await quickEntry(page, "Elf")).getByRole("link", {
    name: "Preview Elf",
    exact: true,
  });
  await expect(book).toHaveAttribute("href", /^\/records\/ancestries/);
  await book.click();
  await expect(elf).toHaveAttribute("href", /[?&]pool=.+&scope=.+&view=graph/);
  const destination = await elf.getAttribute("href");
  await page.keyboard.press("Escape");
  await expect(book).toBeFocused();
  const before = await page.locator("[data-graph-node]").count();
  await drawGraph(page, "Elf");
  await expect(card(page, "Elf feats")).toHaveAccessibleDescription(
    "Leads to 50 options",
  );
  await expect(card(page, "Elf")).toHaveCount(0);
  await expect(page.locator("[data-graph-node]")).toHaveCount(before + 1);
  await expectPeer(page, "Elf feats");
  await followPeer(page, "Elf feats");
  await expect(
    graph.getByRole("heading", { name: "Elf feats", exact: true }),
  ).toBeVisible();
  await expect(
    graph.getByRole("link", { name: "Adopted Ancestry", exact: true }),
  ).toBeVisible();
  await expect(
    graph.getByRole("link", { name: /View full Elf progression|Browse all Elf feats/ }),
  ).toHaveCount(0);
  await expect(
    page.getByRole("link", { name: /Open (full progression|this path in Characters)/ }),
  ).toHaveAttribute("href", destination!);
  await page.getByText("List", { exact: true }).click();
  await expect(
    page
      .locator(".progression-list-reading")
      .getByRole("link", { name: "Browse all Elf feats", exact: true }),
  ).toHaveCount(0);
  await page.getByText("Graph", { exact: true }).click();
  await expect(card(page, "Elf feats")).toHaveAttribute("aria-pressed", "true");
  await expect(card(page, "Adopted Ancestry")).toHaveCount(1);
  await expect(page).toHaveURL(/\/records\/feats-srd:ihN8gkHSdPG9Trte/);
});

for (const host of ["Explore", "Characters"]) {
  for (const method of ["Follow", "card"])
    test(
      host + " reopens the selected pool after losing the drawing via " + method,
      async ({ page }) => {
        if (host === "Explore") {
          await page.goto(
            "/records/" + adopted + "?record_view=explore&record_tab=progression",
          );
          await page.getByText("Graph", { exact: true }).click();
        } else {
          await page.goto(
            "/characters/progression?record=" +
              encodeURIComponent(adopted) +
              "&view=graph",
          );
        }
        const root = page.url();
        for (const name of ["Choose an ancestry", "Elf"]) {
          await drawGraph(page, name);
          if (method === "Follow")
            await followPeer(page, name === "Elf" ? "Elf feats" : name);
          else {
            const nextCard = card(page, name === "Elf" ? "Elf feats" : name);
            await nextCard.press("Enter");
            await expect(nextCard).toHaveAttribute("aria-pressed", "true");
            await expect(nextCard).toBeFocused();
          }
        }
        const heading = inspector(page).getByRole("heading", {
          name: "Elf feats",
          exact: true,
        });
        await expect(heading).toBeVisible();
        await expect(page).toHaveURL(root);
        await page.reload();
        await expect(heading).toBeVisible();
        const target = /[?&]pool=.+&scope=.+&view=graph/;
        if (host === "Explore") {
          await expect(page).toHaveURL(root);
          await expect(
            page.getByRole("link", { name: /Open this path in Characters/ }),
          ).toHaveAttribute("href", target);
        } else {
          await expect(page).toHaveURL(target);
        }
        await page.getByText("List", { exact: true }).click();
        await expect(
          page.getByRole("heading", { name: "Elf feats", exact: true }),
        ).toBeVisible();
        await expect(
          page.getByRole("heading", { name: "Options", exact: true }),
        ).toBeVisible();
      },
    );
}

test("Graph keeps the current drawing through superseded edits and a failed next answer group", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
  await (await preview(page, "Choose a class feat")).click();
  await expect(currentPath(page)).toBeVisible();
  const original = page.url();
  const delayed = Promise.withResolvers<void>();
  const sent = Promise.withResolvers<void>();
  let defer = true;
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (!defer || request.read.kind !== "path_context" || !request.read.edit)
      return route.continue();
    defer = false;
    const response = await route.fetch();
    await delayed.promise;
    await route.fulfill({ response });
    sent.resolve();
  });
  try {
    await selectInput(page, "Your class", "Wizard");
    await expect(page.getByText("Updating Your class…", { exact: true })).toBeVisible();
    await expect(currentPath(page)).toContainText("Leads to 212 options");
    await expect(page).toHaveURL(original);
    await chooseClass(page, "Fighter", 10);
  } finally {
    delayed.resolve();
  }
  await sent.promise;
  const fighter = page.url();
  await drawGraph(page, "Sudden Charge");
  const charge = card(page, "Sudden Charge");
  await expect(charge).toContainText("Fighter");
  const release = Promise.withResolvers<void>();
  const attempts: ProgressionSubjectRequest[] = [];
  await page.route("**/api/progression/subject", async (route) => {
    const request: ProgressionSubjectRequest = route.request().postDataJSON();
    if (request.read.kind !== "choice_overview" || !request.visit_scope)
      return route.continue();
    attempts.push(request);
    if (attempts.length > 1) return route.continue();
    await release.promise;
    await route.fulfill({
      status: 503,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
      json: { code: "invalid_request", message: "Could not load the selected group." },
    });
  });
  try {
    await selectInput(page, "Your class", "Wizard");
    await expect.poll(() => attempts.length).toBe(1);
    await expect(page.getByText("Updating Your class…", { exact: true })).toBeVisible();
    await expect(page).toHaveURL(fighter);
    await expect(charge).toContainText("Fighter");
    await expectPeer(page, "Sudden Charge");
    await expect(currentPath(page)).toContainText("Leads to 10 options");
  } finally {
    release.resolve();
  }
  const error = currentPath(page).getByRole("alert");
  await expect(error).toContainText("Could not update Your class.");
  await expect(page).toHaveURL(fighter);
  await expect(charge).toContainText("Fighter");
  await error.getByRole("button", { name: "Retry", exact: true }).click();
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  await expect(await quickEntry(page, "Reach Spell")).toBeVisible();
  await closeQuick(page);
  expect(attempts).toHaveLength(2);
  expect(attempts[0].visit_scope).toBe(attempts[1].visit_scope);
  await expect(charge).toContainText("Fighter");
  await page.goBack();
  await expect(page).toHaveURL(fighter);
  await expect(currentPath(page)).toContainText("Leads to 10 options");
  await expectPeer(page, "Sudden Charge");
});

for (const ordered of [
  ["Avenger", "Vindicator"],
  ["Vindicator", "Avenger"],
]) {
  test(
    "ambiguous member titles keep real paths after drawing " + ordered.join(" then "),
    async ({ page }) => {
      test.setTimeout(90000);
      await page.setViewportSize({ width: 1580, height: 980 });
      await page.goto(
        "/characters/progression?record=feats-srd%3AsmCDaPlpRDA47xjK&view=graph",
      );
      await drawGraph(page, "Choose a deity");
      await card(page, "Choose a deity").click();
      for (const provider of ordered) {
        await action(
          page,
          "Compare " + provider + " and Choose a deity · 458 options",
        ).click();
        await expect(card(page, provider)).toBeVisible();
      }
      await card(page, "Choose a deity").filter({ hasText: "458 options" }).click();
      await expect(
        inspector(page).getByRole("group", { name: "Drawn paths" }).getByRole("button"),
      ).toHaveCount(2);
      const member = action(page, "Explore from here");
      await expect(
        inspector(page).getByRole("link", { name: "Aminara", exact: true }),
      ).toHaveCount(0);
      await member.press("Enter");
      const picker = page.getByRole("dialog", { name: "Choose a path" });
      const a = picker.getByRole("link", { name: "Avenger", exact: true });
      const b = picker.getByRole("link", { name: "Vindicator", exact: true });
      await expect(a).toHaveAttribute("href", /scope=/);
      await expect(b).toHaveAttribute("href", /scope=/);
      expect(await a.getAttribute("href")).not.toBe(await b.getAttribute("href"));
      await page.keyboard.press("Escape");
      await expect(member).toBeFocused();
      await inspector(page)
        .getByRole("group", { name: "Drawn paths" })
        .getByRole("button", { name: "Vindicator", exact: true })
        .click();
      const explore = await readChoice(page, "Aminara");
      await expect(explore).toHaveAttribute("href", /scope=/);
      await explore.click();
      await expect(
        inspector(page).getByRole("heading", { name: "Aminara", exact: true }),
      ).toBeVisible();
      await page.getByText("List", { exact: true }).click();
      await expect(page).toHaveURL(/view=list/);
      await expect(page.getByText("Through Vindicator", { exact: true })).toBeVisible();
      await expect(
        page.getByRole("link", { name: "Trained in Nature", exact: true }),
      ).toHaveCount(0);
    },
  );
}
test("a card shortcut reads the selected visit and drawn members keep their dependents", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
  );
  await drawGraph(page, "First daily feat");
  await drawGraph(page, "Combat Flexibility", "First daily feat");
  await card(page, "Fighter class feats").click();
  await expect(card(page, "Combat Flexibility")).toHaveCount(1);

  await drawGraph(page, "Double Slice", "Fighter class feats");
  await followPeer(page, "Double Slice");
  await drawGraph(page, "Graceful Poise");
  await expect(card(page, "Double Slice")).toHaveCount(1);
  await followPeer(page, "Graceful Poise");
  await followPeer(page, "Double Slice");
  await action(page, "Actions for Double Slice").click();
  await page.getByRole("menuitem", { name: "Collapse outgoing branches" }).click();
  await expect(card(page, "Graceful Poise")).toHaveCount(0);
  await expect(card(page, "Double Slice")).toHaveCount(1);
});

test("removing one daily offer retains the surviving title, rules and list visit", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
  );
  await drawGraph(page, "First daily feat");
  await followPeer(page, "First daily feat");
  await expect(
    page.getByRole("dialog", { name: "Add connections for First daily feat" }),
  ).toBeVisible();
  await drawGraph(page, "Combat Flexibility", "First daily feat");
  await expect(card(page, "Fighter class feats")).toHaveCount(1);
  await removePeer(page, "Improved Flexibility");
  await expect(card(page, "First daily feat")).toHaveCount(0);
  await expect(card(page, "Fighter class feats")).toContainText("Up to level 8");
  await expect(inspector(page)).toContainText("Through Combat Flexibility");
  await expect(inspector(page)).not.toContainText("First daily choice");
  await removePeer(page, "Combat Flexibility");
  await expect(card(page, "Combat Flexibility")).toHaveCount(0);
  await expect(card(page, "Fighter class feats")).toContainText(
    "Up to level 8 · Through Combat Flexibility",
  );
  await expect(card(page, "Fighter class feats")).not.toContainText(
    "Improved Flexibility",
  );
  await expect(inspector(page)).toContainText("Through Combat Flexibility");
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(card(page, "Combat Flexibility")).toHaveCount(1);
  await page.reload();
  await expect(inspector(page)).toContainText("Through Combat Flexibility");
  await page.getByText("List", { exact: true }).click();
  await expect(
    page.getByText("Through Combat Flexibility", { exact: true }),
  ).toBeVisible();
});

async function sharedHumanFeats(page: Page, reverse = false) {
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
  const human = (await quickEntry(page, "Human feats")).locator(
    ".progression-graph__next",
  );
  await expect(human).toHaveCount(1);
  await human.click();
  await expect(human).toBeHidden();
  await followPeer(page, "Human feats");

  await expectPeer(page, "Natural Ambition");
  if (reverse) await drawGraph(page, "Human");
  else {
    const explore = await readChoice(page, "Adapted Cantrip");
    // No provider has been chosen yet. The two scoped paths are checked below.
    await expect(explore).toHaveAttribute(
      "href",
      "/characters/progression?record=feats-srd%3AX9tKWtQrAcmn26Nv&view=graph",
    );
    await expect(
      page.getByRole("dialog", { name: "Adapted Cantrip", exact: true }),
    ).not.toContainText("Available for the immediate pick.");
    await page.keyboard.press("Escape");
    await expect(explore).toBeHidden();
    await drawGraph(page, "Adapted Cantrip", "Human feats");
    await expect(card(page, "Adapted Cantrip")).toHaveCount(1);
  }
  await drawGraph(page, "Cultural Adaptability");
  await expect(card(page, "Cultural Adaptability")).toBeVisible();
  await expect(
    inspector(page).getByText("Through Cultural Adaptability", { exact: true }),
  ).toHaveCount(0);
  await expect(inspector(page)).not.toContainText("Available for the immediate pick.");
  if (!reverse) await drawGraph(page, "Human");
  await expect(card(page, "Human")).toBeVisible();
  await expectPeer(page, "Choose an ancestry");
  await expect(card(page, "Human feats")).toHaveCount(1);
  await expect(card(page, "Human feats")).toContainText("Leads to 42 options");
  await expectPeer(page, "Natural Ambition");
  await page.getByRole("button", { name: "Fit View" }).click();
  await card(page, "Natural Ambition").click();
  await card(page, "Human feats").click();
  const menu = await openQuick(page, "Human feats");
  await menu.getByRole("button", { name: "Choose path for Human feats" }).click();
  await expect(menu).toBeHidden();
  const paths = inspector(page).getByRole("group", {
    name: "Drawn paths",
    exact: true,
  });
  await expect(
    paths.getByRole("button", { name: "Cultural Adaptability", exact: true }),
  ).toBeVisible();
  await action(page, "Explore from here").click();
  const picker = page.getByRole("dialog", { name: "Choose a path" });
  await expect(picker.getByRole("link")).toHaveCount(2);
  for (const name of ["Human", "Cultural Adaptability"])
    await expect(picker.getByRole("link", { name, exact: true })).toHaveAttribute(
      "href",
      /scope=/,
    );
  await page.keyboard.press("Escape");
  return paths;
}

test("the supplier chosen after following a shared member survives reload", async ({
  page,
}) => {
  const paths = await sharedHumanFeats(page, true);
  await paths.getByRole("button", { name: "Human", exact: true }).click();
  await drawGraph(page, "Adapted Cantrip", "Human feats");
  await followPeer(page, "Adapted Cantrip");
  await expect(inspector(page)).toContainText("Through Human");
  await expectPeer(page, "Human feats");
  await expect(
    inspector(page).getByRole("link", { name: "Explore from here", exact: true }),
  ).toHaveAttribute("href", /scope=/);
  await page.reload();
  await expect(
    inspector(page).getByRole("heading", { name: "Adapted Cantrip", exact: true }),
  ).toBeVisible();
  await expect(inspector(page)).toContainText("Through Human");
});

test("a detached member keeps the last remaining source and its terms", async ({
  page,
}) => {
  const paths = await sharedHumanFeats(page, true);
  await paths
    .getByRole("button", { name: "Cultural Adaptability", exact: true })
    .click();
  await drawGraph(page, "Adapted Cantrip", "Human feats");
  await followPeer(page, "Adapted Cantrip");
  const panel = inspector(page);
  await expect(panel).toContainText("Through Cultural Adaptability");
  await expectPeer(page, "Human feats");
  await followPeer(page, "Human feats");
  await removePeer(page, "Human");
  await expect(card(page, "Human")).toHaveCount(0);
  await page
    .getByRole("list", { name: "Graph connections" })
    .getByRole("button", { name: /Human feats .*Adapted Cantrip/ })
    .press("Enter");
  await detailsPanel(page)
    .getByRole("button", { name: "Follow Adapted Cantrip in graph" })
    .click();
  await expect(panel).toContainText("Available for the immediate pick.");
  await action(page, "Actions for Adapted Cantrip").click();
  await page.getByRole("menuitem", { name: "Collapse incoming branches" }).click();
  await confirmation(page)
    .getByRole("button", { name: /^Remove/ })
    .click();
  await expect(card(page, "Human feats")).toHaveCount(0);
  await expect(panel).toContainText("Through Cultural Adaptability");
  await expect(panel).toContainText("Available for the immediate pick.");
  await page.getByText("List", { exact: true }).click();
  await expect(page).toHaveURL(/view=list/);
  await expect(
    page.getByText("Through Cultural Adaptability", { exact: true }),
  ).toBeVisible();
});

test("a general member trace survives adding and removing a verified supplier", async ({
  page,
}) => {
  await sharedHumanFeats(page);
  const details = detailsPanel(page);
  await expect(page.locator(".progression-graph__viewport")).not.toHaveAttribute(
    "data-layout-motion",
    "",
  );
  await page.getByRole("button", { name: "Fit View" }).click();
  await page
    .getByRole("button", { name: /Human feats .*Adapted Cantrip/ })
    .press("Enter");
  const immediate = details
    .getByRole("listitem")
    .filter({ hasText: "Available for the immediate pick." });
  await expect(immediate).toContainText("Through Cultural Adaptability");
  await expect(details.getByText("Through Human", { exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Back to graph entry" }).click();
  await expect(details).toBeHidden();
  await card(page, "Adapted Cantrip").press("Delete");
  await confirmation(page)
    .getByRole("button", { name: /^Remove/ })
    .click();
  await expect(card(page, "Adapted Cantrip")).toHaveCount(0);
  await inspector(page)
    .getByRole("group", { name: "Drawn paths" })
    .getByRole("button", { name: "Human", exact: true })
    .click();
  await expect(await quickEntry(page, "Adapted Cantrip")).toBeVisible();
  await closeQuick(page);
  await drawGraph(page, "Adopted Ancestry");
  await expect(card(page, "Choose an ancestry")).toHaveCount(2);
  await card(page, "Cultural Adaptability").press("Delete");
  await confirmation(page)
    .getByRole("button", { name: /^Remove/ })
    .click();
  await expect(card(page, "Cultural Adaptability")).toHaveCount(0);
  await expect(card(page, "Choose an ancestry")).toHaveCount(1);
  await expectPeer(page, "Choose an ancestry");
  await card(page, "Adopted Ancestry").press("Delete");
  await confirmation(page)
    .getByRole("button", { name: /^Remove/ })
    .click();
  await expect(card(page, "Human")).toBeVisible();
  await expect(card(page, "Human feats")).toHaveCount(1);
  await expectPeer(page, "Natural Ambition");
  await expect(card(page, "Natural Ambition")).toHaveCount(1);
  await removePeer(page, "Human");
  await expect(card(page, "Human")).toHaveCount(0);
  await expectPeer(page, "Natural Ambition");
  await expect(card(page, "Natural Ambition")).toHaveCount(1);
});

test("a cold scoped member returns through the same pool occurrence", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3APgKmsA2aKdbLU6O0&view=graph",
  );
  await drawGraph(page, "Elf feats");
  await followPeer(page, "Elf feats");

  const title = await readChoice(page, "Elven Lore");
  const url = await title.getAttribute("href");
  expect(url).toContain("scope=");
  await page.goto(url!);
  await drawGraph(page, "Elf feats");
  await followPeer(page, "Elf feats");
  await expectPeer(page, "Elven Lore");
  await expectNoQuickEntry(page, "Elven Lore");
  await closeQuick(page);
  await expect(card(page, "Elven Lore")).toHaveCount(1);
  await expect(card(page, "Elf feats")).toHaveCount(1);
});

import { expect, test, type Page } from "@playwright/test";

import { renderedContrast } from "./renderedContrast";
import type { ProgressionSubjectRequest } from "../src/generated/atlas";

const ambition = "feats-srd:PodajLVxqYSAqVox";
const psychic = "feats-srd:OW3W2vMARiojda7e";
const adopted = "feats-srd:ihN8gkHSdPG9Trte";
const inspector = (page: Page) =>
  page.getByRole("complementary", { name: "Selected graph entry" });
const currentPath = (page: Page) =>
  page.getByRole("group", { name: "Current path", exact: true });
const card = (page: Page, name: string) =>
  page
    .locator("[data-graph-node]")
    .filter({ has: page.getByText(name, { exact: true }) });
const action = (page: Page, name: string) =>
  inspector(page).getByRole("button", { name, exact: true });

async function selectInput(page: Page, name: string, value: string) {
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
  await inspector(page)
    .getByRole("link", { name: "Choose a class feat", exact: true })
    .click();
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
  await action(page, "Draw Reach Spell in graph").press("Enter");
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
  await action(page, "Draw Sudden Charge in graph").press("Enter");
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
  await action(page, "Remove Reach Spell from graph").click();
  await expect(reach).toHaveCount(0);
  await expect(charge).toHaveCount(1);
  await expect(card(page, "Natural Ambition")).toHaveCount(0);
  await paths.getByRole("button", { name: /Fighter/ }).click();
  await expect(currentPath(page)).toContainText("Leads to 10 options");
  await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
  await expect(source).toHaveCount(1);
});

async function drawAndFollow(page: Page, name: string) {
  await action(page, "Draw " + name + " in graph").click();
  await action(page, "Follow " + name + " in graph").click();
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
  await inspector(page)
    .getByRole("button", { name: /^Class features/ })
    .click();
  await drawAndFollow(page, member);
  await drawAndFollow(page, "Choose a bloodline");
  await action(page, "Draw Sorcerer Dedication in graph").click();
  await expect(action(page, "Follow Sorcerer Dedication in graph")).toBeVisible();
  await action(page, "Follow " + member + " in graph").click();
  await expect(action(page, "Follow " + skill + " in graph")).toBeVisible();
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
  await drawAndFollow(page, "Choose a spellcasting archetype");
  await drawAndFollow(page, "Psychic Dedication");
  await selectInput(page, "Conscious mind", "The Distant Grasp");
  await expect(currentPath(page)).toContainText("The Distant Grasp");
  await expect(currentPath(page)).toContainText("Leads to 9 options");
  await expect(card(page, "Eldritch Trickster")).toHaveCount(1);
  await action(page, "Draw Telekinetic Projectile in graph").click();
  await expect(card(page, "Telekinetic Projectile")).toHaveCount(1);
  await drawAndFollow(page, "Trained in Occultism");
  await inspector(page)
    .getByRole("region", { name: "Available through", exact: true })
    .getByRole("button", { name: /^Feats ·/ })
    .click();
  await action(page, "Follow Psychic Dedication in graph").click();
  await expect(currentPath(page)).toContainText("The Distant Grasp");
  await expect(currentPath(page)).toContainText("Leads to 9 options");
  await expect(action(page, "Follow Telekinetic Projectile in graph")).toBeVisible();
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
  await drawAndFollow(page, choice);
  await action(page, "Draw Psychic Dedication in graph").click();
  await expect(action(page, "Follow Psychic Dedication in graph")).toBeVisible();
  await drawAndFollow(page, "The Tangible Dream");
  await expect(
    inspector(page).getByRole("region", {
      name: "Psi Development with The Tangible Dream · Through Psychic Dedication",
      exact: true,
    }),
  ).toBeVisible();
  for (const via of ["Psychic class spells", "Psi Development"]) {
    await action(page, "Draw Imaginary Weapon via " + via + " in graph").click();
    await expect(
      action(page, "Follow Imaginary Weapon via " + via + " in graph"),
    ).toBeVisible();
  }
  await expect(card(page, "Psi Development")).toHaveCount(1);
  await card(page, "Second psi cantrip").click();
  const highlighted = page.locator("[data-connector-endpoint]");
  await expect(
    highlighted.filter({ has: card(page, "Psychic Dedication") }),
  ).toHaveCount(1);
  await expect(highlighted.filter({ has: card(page, "Psychic") })).toHaveCount(0);
  await card(page, choice).click();
  await action(page, "Remove Psychic Dedication from graph").click();
  const confirmation = page.getByRole("alertdialog");
  await expect(confirmation).toContainText("Psi Development");
  await expect(confirmation).toContainText("Second psi cantrip");
  await expect(confirmation).toContainText(/Keeps .*Imaginary Weapon/);
  await confirmation.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(card(page, "Psychic Dedication")).toHaveCount(0);
  await expect(card(page, "Psi Development")).toHaveCount(0);
  await expect(card(page, "Second psi cantrip")).toHaveCount(0);
  await expect(card(page, "Imaginary Weapon")).toHaveCount(1);
  await card(page, "The Tangible Dream").click();
  await expect(
    action(page, "Follow Imaginary Weapon via Psychic class spells in graph"),
  ).toBeVisible();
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
    await action(page, "Draw " + spell + " in graph").click();
    await expect(action(page, "Follow " + spell + " in graph")).toBeVisible();
  }
  for (const [pick, other] of [
    ["Shield", "Figment"],
    ["Figment", "Shield"],
  ]) {
    await action(page, "Follow " + pick + " in graph").click();
    const follow = inspector(page).getByRole("link", {
      name: "Continue to Psi Development",
    });
    await follow.click();
    await expect(currentPath(page)).toContainText("Leads to 2 options");
    await expect(currentPath(page)).toContainText(pick);
    await expect(action(page, "Draw " + other + " in graph")).toBeVisible();
    await expect(action(page, "Draw " + pick + " in graph")).toHaveCount(0);
    await expect(action(page, "Draw Imaginary Weapon in graph")).toBeVisible();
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

for (const control of ["card", "inspector"]) {
  test(
    "Improved Flexibility draws all three immediate destinations from the " + control,
    async ({ page }) => {
      await page.goto(
        "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
      );
      const expand =
        control === "card"
          ? page.getByRole("button", {
              name: "Expand downstream connections for Improved Flexibility",
              exact: true,
            })
          : action(page, "Draw downstream connections on graph");
      await expand.click();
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
    await action(page, "Draw " + name + " in graph").click();
    await expect(card(page, name)).toContainText("Leads to " + count + " options");
  }
  await action(page, "Follow Second daily feat in graph").click();
  // Both offers come from the same record. Their controls must retain
  // the original limits even when the current filter is the same.
  const offer = (level: number) =>
    "Improved Flexibility · " +
    (level === 8 ? "First" : "Second") +
    " daily feat · Up to level " +
    level;
  for (const cap of [8, 14]) {
    await expect(action(page, "Remove " + offer(cap) + " from graph")).toHaveCount(1);
    await expect(action(page, "Follow " + offer(cap) + " in graph")).toHaveCount(1);
  }
  await limit(3, "At level");
  const empty = inspector(page).getByRole("region", { name: "Options", exact: true });
  await expect(empty).toContainText("No options match this level.");
  await expect(empty.getByRole("combobox", { name: "Feat level" })).toHaveCount(1);
  await limit(8);
  await expect(action(page, "Options, Level 8")).toBeVisible();
  await expect(inspector(page)).not.toContainText("No options match this level.");
  await expect(action(page, "Options, Level 10")).toHaveCount(0);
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
  await expect(action(page, "Options, Level 8")).toBeVisible();
  await action(page, "Options, Level 1").click();
  await action(page, "Draw Sudden Charge in graph").click();
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
  await limit(14);
  await expect(action(page, "Options, Level 14")).toBeVisible();
  await action(page, "Options, Level 1").click();
  await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
  await card(page, "First daily feat").click();
  await expect(
    level.getByText("4", { exact: true }).filter({ visible: true }).first(),
  ).toBeVisible();
  await expect(inspector(page).getByRole("radio", { name: "Up to" })).toBeChecked();
  await limit(16);
  await expect(action(page, "Options, Level 16")).toBeVisible();
  await expect(card(page, pool)).toHaveCount(0);
  await expect(card(page, "First daily feat")).toHaveCount(1);
  await expect(card(page, "Second daily feat")).toHaveCount(1);
  await action(page, "Options, Level 1").click();
  await action(page, "Draw Sudden Charge in graph").click();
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
    await action(page, "Draw First daily feat in graph").click();
    await action(page, "Follow First daily feat in graph").click();
    await Promise.all([context, requested.promise]);
    await expect(
      inspector(page).getByRole("status", { name: "Checking members…" }),
    ).toBeVisible();
    // A temporary picker would close mid-selection when Options replaces it.
    await expect(level).toHaveCount(0);
  } finally {
    release.resolve();
  }
  await level.click();
  await page
    .locator(".ant-select-dropdown:visible")
    .getByRole("option", { name: "Up to level 16", exact: true })
    .click();
  await expect(action(page, "Options, Level 16")).toBeVisible();
  await action(page, "Options, Level 1").click();
  for (const feat of ["Sudden Charge", "Agile Shield Grip"]) {
    await action(page, "Draw " + feat + " in graph").click();
    await expect(card(page, feat)).toHaveCount(1);
  }
  await action(page, "Remove from graph for Options, Level 1").click();
  await expect(card(page, "Agile Shield Grip")).toHaveCount(0);
  await expect(card(page, "Sudden Charge")).toHaveCount(0);
  await action(page, "Draw Sudden Charge in graph").click();
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
  await expect(card(page, "First daily feat")).toHaveCount(1);
  await card(page, "Improved Flexibility").click();
  await action(page, "Remove First daily feat from graph").click();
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
  await action(page, "Draw " + selector + " in graph").click();
  await expect(card(page, selector)).toHaveCount(1);
  await expect(action(page, "Draw Reach Spell in graph")).toHaveCount(0);
  await action(page, "Follow " + selector + " in graph").click();
  await chooseClass(page, "Wizard", 5);
  await action(page, "Draw Reach Spell in graph").click();
  await expect(reach).toHaveCount(1);
  await expect(action(page, "Options")).toHaveAttribute(
    "aria-description",
    "1 of 5 on graph",
  );
  await expect(action(page, "Follow Natural Ambition in graph")).toBeVisible();
  await card(page, "Natural Ambition").click();
  await action(page, "Remove " + selector + " from graph").click();
  await expect(reach).toHaveCount(0);
  await expect(card(page, selector)).toHaveCount(0);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(reach).toHaveCount(1);
  await action(page, "Follow " + selector + " in graph").click();
  await expect(currentPath(page)).toContainText("Wizard");
  await expect(action(page, "Follow Reach Spell in graph")).toBeVisible();
});

test("Elf draws two genuine collections and the adopted ancestry trace has an intermediate choice", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3APgKmsA2aKdbLU6O0&view=graph",
  );
  await expect(card(page, "Elf")).toHaveAccessibleDescription("Leads to 58 options");
  await expect(action(page, "Draw Adopted Ancestry in graph")).toHaveCount(0);
  await action(page, "Draw on graph for Choices").click();
  await expect(card(page, "Elf heritages")).toHaveAccessibleDescription(
    "Leads to 8 options",
  );
  await expect(card(page, "Elf feats")).toHaveAccessibleDescription(
    "Leads to 50 options",
  );
  await expect(card(page, "Ancient Elf")).toHaveCount(0);
  await expect(card(page, "Elven Lore")).toHaveCount(0);
  await action(page, "Follow Elf feats in graph").click();
  await expect(
    inspector(page).getByRole("link", { name: "Browse all Elf feats", exact: true }),
  ).toHaveCount(0);
  await action(page, "Draw Adopted Ancestry in graph").click();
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
  await expect(action(page, "Follow Elf in graph")).toBeVisible();
});

test("Explore draws the restricted Elf feats card as one adopted ancestry answer without drawing its members", async ({
  page,
}) => {
  await page.goto(
    "/records/" + adopted + "?record_view=explore&record_tab=progression",
  );
  await page.getByText("Graph", { exact: true }).click();
  const graph = inspector(page);
  const elf = graph.getByRole("link", { name: "Elf", exact: true });
  await action(page, "Draw Choose an ancestry in graph").press("Enter");
  await expect(elf).toHaveCount(0);
  await action(page, "Follow Choose an ancestry in graph").press("Enter");
  await expect(elf).toHaveAttribute("href", /[?&]pool=.+&scope=.+&view=graph/);
  const destination = await elf.getAttribute("href");
  await expect(
    graph.getByRole("link", { name: "Read Elf", exact: true }),
  ).toHaveAttribute("href", /^\/records\/ancestries/);
  const before = await page.locator("[data-graph-node]").count();
  await action(page, "Draw Elf in graph").press("Enter");
  await expect(card(page, "Elf feats")).toHaveAccessibleDescription(
    "Leads to 50 options",
  );
  await expect(card(page, "Elf")).toHaveCount(0);
  await expect(page.locator("[data-graph-node]")).toHaveCount(before + 1);
  await expect(action(page, "Follow Elf in graph")).toBeVisible();
  await action(page, "Follow Elf in graph").press("Enter");
  await expect(
    graph.getByRole("heading", { name: "Elf feats", exact: true }),
  ).toBeVisible();
  await expect(graph.getByRole("link", { name: "Elf", exact: true })).toBeVisible();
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
          await action(page, "Draw " + name + " in graph").click();
          if (method === "Follow")
            await action(page, "Follow " + name + " in graph").click();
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
  await inspector(page)
    .getByRole("link", { name: "Choose a class feat", exact: true })
    .click();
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
  await action(page, "Draw Sudden Charge in graph").click();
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
    await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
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
  await expect(action(page, "Draw Reach Spell in graph")).toBeVisible();
  expect(attempts).toHaveLength(2);
  expect(attempts[0].visit_scope).toBe(attempts[1].visit_scope);
  await expect(charge).toContainText("Fighter");
  await page.goBack();
  await expect(page).toHaveURL(fighter);
  await expect(currentPath(page)).toContainText("Leads to 10 options");
  await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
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
      await action(page, "Draw Choose a deity in graph").click();
      await action(page, "Follow Choose a deity in graph").click();
      for (const provider of ordered) {
        await action(
          page,
          "Draw " + provider + " and Choose a deity (458 options)",
        ).click();
        await expect(card(page, provider)).toBeVisible();
      }
      await card(page, "Choose a deity").filter({ hasText: "458 options" }).click();
      const member = action(page, "Aminara");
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
      await member.click();
      await b.click();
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
  await action(page, "Draw First daily feat in graph").click();
  await page
    .getByRole("button", {
      name: "Expand prerequisites for First daily feat",
      exact: true,
    })
    .click();
  await expect(card(page, "Combat Flexibility")).toHaveCount(1);
  await action(page, "Options, Level 1").click();
  await action(page, "Draw Double Slice in graph").click();
  await action(page, "Follow Double Slice in graph").click();
  await action(page, "Draw Graceful Poise in graph").click();
  await expect(card(page, "Double Slice")).toHaveCount(1);
  await action(page, "Follow Graceful Poise in graph").click();
  await action(page, "Follow Double Slice in graph").click();
  await action(page, "Remove downstream connections from graph").click();
  await expect(card(page, "Graceful Poise")).toHaveCount(0);
  await expect(card(page, "Double Slice")).toHaveCount(1);
});

test("removing one daily offer retains the surviving title, rules and list visit", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
  );
  await action(page, "Draw First daily feat in graph").click();
  await action(page, "Follow First daily feat in graph").click();
  await action(page, "Draw Combat Flexibility · Up to level 8 in graph").click();
  await expect(card(page, "Fighter class feats")).toHaveCount(1);
  await action(
    page,
    "Remove Improved Flexibility · First daily feat · Up to level 8 from graph",
  ).click();
  await expect(card(page, "First daily feat")).toHaveCount(0);
  await expect(card(page, "Fighter class feats")).toContainText("Up to level 8");
  await expect(inspector(page)).toContainText("Through Combat Flexibility");
  await expect(inspector(page)).not.toContainText("First daily choice");
  await action(page, "Remove Combat Flexibility · Up to level 8 from graph").click();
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
  const human = inspector(page).getByRole("button", {
    name: /^Draw Human feats.* in graph$/,
  });
  await expect(human).toHaveCount(1);
  await human.click();
  await action(page, "Follow Human feats in graph").click();
  const follow = action(page, "Follow Natural Ambition in graph");
  await expect(follow).toBeVisible();
  if (reverse) await action(page, "Draw Human in graph").click();
  await action(page, "Draw Cultural Adaptability in graph").click();
  await expect(action(page, "Remove Cultural Adaptability from graph")).toBeVisible();
  await expect(
    inspector(page).getByText("Through Cultural Adaptability", { exact: true }),
  ).toHaveCount(0);
  await expect(inspector(page)).not.toContainText("Available for the immediate pick.");
  if (!reverse) await action(page, "Draw Human in graph").click();
  await expect(action(page, "Remove Human from graph")).toBeVisible();
  await expect(action(page, "Follow Cultural Adaptability in graph")).toBeVisible();
  await expect(card(page, "Human feats")).toHaveCount(1);
  await expect(card(page, "Human feats")).toContainText("Leads to 42 options");
  await expect(follow).toBeVisible();
  await page.getByRole("button", { name: "Fit View" }).click();
  await card(page, "Natural Ambition").click();
  await card(page, "Human feats").click();
  await expect(action(page, "Cultural Adaptability")).toBeVisible();
  const firstLevel = action(page, "Options, Level 1");
  if ((await firstLevel.getAttribute("aria-expanded")) === "false")
    await firstLevel.click();
  await expect(action(page, "Draw Adapted Cantrip in graph")).toBeVisible();
  await expect(inspector(page)).not.toContainText("Available for the immediate pick.");
  return follow;
}

test("the supplier chosen after following a shared member survives reload", async ({
  page,
}) => {
  await sharedHumanFeats(page, true);
  await action(page, "Draw Adapted Cantrip in graph").click();
  await action(page, "Follow Adapted Cantrip in graph").click();
  const paths = inspector(page).getByRole("group", { name: "Drawn paths" });
  const upstream = inspector(page).getByRole("region", {
    name: "Available through",
    exact: true,
  });
  const follow = action(page, "Follow Human feats in graph");
  await expect(follow).toHaveCount(1);
  await upstream.getByRole("button", { name: "Human feats", exact: true }).click();
  const picker = page.getByRole("dialog", { name: "Choose a path" });
  await expect(picker.getByRole("link")).toHaveText(["Human", "Cultural Adaptability"]);
  await page.keyboard.press("Escape");
  await paths.getByRole("button", { name: "Human", exact: true }).click();
  await expect(inspector(page)).toContainText("Through Human");
  await expect(follow).toHaveCount(1);
  await expect(
    upstream.getByRole("link", { name: "Human feats", exact: true }),
  ).toHaveCount(1);
  await page.reload();
  await expect(
    inspector(page).getByRole("heading", { name: "Adapted Cantrip", exact: true }),
  ).toBeVisible();
  await expect(inspector(page)).toContainText("Through Human");
});

test("a detached member keeps the last remaining source and its terms", async ({
  page,
}) => {
  await sharedHumanFeats(page, true);
  await action(page, "Draw Adapted Cantrip in graph").click();
  await action(page, "Follow Adapted Cantrip in graph").click();
  const panel = inspector(page);
  const sources = panel.getByRole("region", { name: "Available through", exact: true });
  await panel
    .getByRole("group", { name: "Drawn paths" })
    .getByRole("button", { name: "Cultural Adaptability", exact: true })
    .click();
  await expect(panel).toContainText("Through Cultural Adaptability");
  await expect(
    sources.getByRole("link", { name: "Human feats", exact: true }),
  ).toHaveCount(1);
  await action(page, "Follow Human feats in graph").click();
  await action(page, "Remove Human from graph").click();
  await action(page, "Follow Adapted Cantrip in graph").click();
  await expect(panel).toContainText("Available for the immediate pick.");
  await sources
    .getByRole("button", { name: /Remove from graph for Available through/ })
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
  const follow = await sharedHumanFeats(page);
  await action(page, "Details for Adapted Cantrip").click();
  const details = page.getByRole("complementary", {
    name: "Selected graph connection",
  });
  await expect(details).toContainText("Adapted Cantrip");
  await expect(details).not.toContainText("Available for the immediate pick.");
  await page.getByRole("button", { name: "Back to graph entry" }).click();
  await action(page, "Draw Adapted Cantrip in graph").click();
  await expect(action(page, "Remove Adapted Cantrip from graph")).toBeVisible();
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
  await action(page, "Remove Adapted Cantrip from graph").click();
  await expect(card(page, "Adapted Cantrip")).toHaveCount(0);
  await expect(action(page, "Draw Adapted Cantrip in graph")).toBeVisible();
  await action(page, "Draw Adopted Ancestry in graph").click();
  await expect(card(page, "Choose an ancestry")).toHaveCount(2);
  await action(page, "Remove Cultural Adaptability from graph").click();
  await expect(card(page, "Cultural Adaptability")).toHaveCount(0);
  await expect(card(page, "Choose an ancestry")).toHaveCount(1);
  await expect(action(page, "Follow Adopted Ancestry in graph")).toBeVisible();
  await action(page, "Remove Adopted Ancestry from graph").click();
  await expect(action(page, "Remove Human from graph")).toBeVisible();
  await expect(card(page, "Human feats")).toHaveCount(1);
  await expect(follow).toBeVisible();
  await expect(card(page, "Natural Ambition")).toHaveCount(1);
  await action(page, "Remove Human from graph").click();
  await expect(card(page, "Human")).toHaveCount(0);
  await expect(follow).toBeVisible();
  await expect(card(page, "Natural Ambition")).toHaveCount(1);
});

test("a cold scoped member returns through the same pool occurrence", async ({
  page,
}) => {
  await page.goto(
    "/characters/progression?record=ancestries%3APgKmsA2aKdbLU6O0&view=graph",
  );
  await action(page, "Draw Elf feats in graph").click();
  await action(page, "Follow Elf feats in graph").click();
  await action(page, "Options, Level 1").click();
  const title = inspector(page).getByRole("link", { name: "Elven Lore", exact: true });
  const url = await title.getAttribute("href");
  expect(url).toContain("scope=");
  await page.goto(url!);
  await action(page, "Draw Elf feats in graph").click();
  await action(page, "Follow Elf feats in graph").click();
  await expect(action(page, "Follow Elven Lore in graph")).toBeVisible();
  await expect(action(page, "Draw Elven Lore in graph")).toHaveCount(0);
  await expect(card(page, "Elven Lore")).toHaveCount(1);
  await expect(card(page, "Elf feats")).toHaveCount(1);
});

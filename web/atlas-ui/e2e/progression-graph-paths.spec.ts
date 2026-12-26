import { expect, test, type Page } from "@playwright/test";

import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
} from "../src/generated/atlas";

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
  await chooseClass(page, "Wizard", 5);
  await expect(page).toHaveURL(/[?&]scope=.+&view=graph/);
  await page.reload();
  const source = card(page, "Natural Ambition");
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
  await paths.getByRole("button", { name: /Wizard/ }).press("Enter");
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  // Switch from keyboard to pointer while the inspector title has focus.
  // The first click must remove exactly that connection.
  await action(page, "Remove Reach Spell from graph").click();
  await expect(reach).toHaveCount(0);
  await expect(charge).toHaveCount(1);
  await expect(card(page, "Adopted Ancestry")).toHaveCount(1);
  await expect(card(page, "Ancestral Paragon")).toHaveCount(1);
  await paths.getByRole("button", { name: /Fighter/ }).click();
  await expect(currentPath(page)).toContainText("Leads to 10 options");
  await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
  await expect(source).toHaveCount(1);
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
  const maximum = inspector(page).getByRole("combobox", { name: "Maximum level" });
  const limit = async (label: string) => {
    await maximum.click();
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText(label, { exact: true })
      .click();
    await expect(
      inspector(page)
        .getByText(label, { exact: true })
        .filter({ visible: true })
        .first(),
    ).toBeVisible();
  };
  for (const [name, count] of [
    ["First daily feat", 69],
    ["Second daily feat", 102],
  ] as const) {
    await action(page, "Draw pool " + name + " in graph").click();
    await expect(card(page, name)).toContainText("Leads to " + count + " options");
  }
  await action(page, "Follow Second daily feat in graph").click();
  // Both offers come from the same record. Their controls must retain
  // the original limits even when the current filter is the same.
  const offer = (level: number) => "Improved Flexibility · Up to level " + level;
  for (const cap of [8, 14]) {
    await expect(action(page, "Remove " + offer(cap) + " from graph")).toHaveCount(1);
    await expect(action(page, "Follow " + offer(cap) + " in graph")).toHaveCount(1);
  }
  await limit("Up to level 8");
  await expect(action(page, "Options, Level 10")).toHaveCount(0);
  await expect(card(page, "Second daily feat")).toContainText(
    "Up to level 14 · Leads to 102 options",
  );
  await card(page, "First daily feat").click();
  await limit("Up to level 4");
  await card(page, "Second daily feat").click();
  await expect(
    inspector(page)
      .getByText("Up to level 8", { exact: true })
      .filter({ visible: true })
      .first(),
  ).toBeVisible();
  await expect(action(page, "Options, Level 8")).toBeVisible();
  await action(page, "Options, Level 1").click();
  await action(page, "Draw Sudden Charge in graph").click();
  await expect(card(page, "Sudden Charge")).toHaveCount(1);
  await limit("Up to level 14");
  await expect(action(page, "Options, Level 14")).toBeVisible();
  await action(page, "Options, Level 1").click();
  await expect(action(page, "Follow Sudden Charge in graph")).toBeVisible();
  await card(page, "First daily feat").click();
  await expect(
    inspector(page)
      .getByText("Up to level 4", { exact: true })
      .filter({ visible: true })
      .first(),
  ).toBeVisible();
  await limit("Up to level 16");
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
  await page.goto(
    "/characters/progression?record=classfeatures%3AW2rwudMNcAxs8VoX&view=graph",
  );
  await action(page, "Draw pool First daily feat in graph").click();
  await action(page, "Follow First daily feat in graph").click();
  await inspector(page).getByRole("combobox", { name: "Maximum level" }).click();
  await page
    .locator(".ant-select-dropdown:visible")
    .getByText("Up to level 16", { exact: true })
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

test("a direct member and the same member via its pool stay independently removable", async ({
  page,
}) => {
  test.setTimeout(60_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
  await chooseClass(page, "Wizard", 5);
  const reach = card(page, "Reach Spell");
  const pool = card(page, "Wizard class feats");
  const group = action(page, "Possible choices");
  await action(page, "Draw Reach Spell in graph").click();
  await expect(reach).toHaveCount(1);
  await action(page, "Draw pool Wizard class feats in graph").click();
  await expect(pool).toHaveCount(1);
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Follow Wizard class feats in graph").click();
  await action(page, "Draw Reach Spell in graph").click();
  await expect(action(page, "Follow Reach Spell in graph")).toBeVisible();
  await expect(reach).toHaveCount(1);
  await action(page, "Follow Natural Ambition · Up to level 1 in graph").click();
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Remove Reach Spell from graph").click();
  await expect(action(page, "Draw Reach Spell in graph")).toBeVisible();
  await expect(reach).toHaveCount(1);
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Remove Wizard class feats from graph").click();
  await expect(pool).toHaveCount(0);
  await expect(reach).toHaveCount(0);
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
  await expect(
    graph.getByRole("link", { name: "View full Elf progression", exact: true }),
  ).toBeVisible();
  await expect(
    graph.getByRole("link", { name: "Browse all Elf feats", exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("link", { name: /Open (full progression|this path in Characters)/ }),
  ).toHaveAttribute("href", destination!);
  await page.getByText("List", { exact: true }).click();
  await expect(
    page
      .locator(".progression-list-reading")
      .getByRole("link", { name: "Browse all Elf feats", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(card(page, "Elf feats")).toHaveAttribute("aria-pressed", "true");
  await expect(card(page, "Adopted Ancestry")).toHaveCount(1);
  await expect(page).toHaveURL(/\/records\/feats-srd:ihN8gkHSdPG9Trte/);
});

test("Graph keeps the current drawing through superseded edits and a failed next answer group", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(ambition) + "&view=graph",
  );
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
  const attempts: ProgressionRequest[] = [];
  await page.route("**/api/records/progression", async (route) => {
    const request: ProgressionRequest = route.request().postDataJSON();
    if (
      request.record_key !== ambition ||
      request.read.kind !== "graph" ||
      request.read.direction !== "outgoing" ||
      request.read.offset ||
      !request.visit_scope
    )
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

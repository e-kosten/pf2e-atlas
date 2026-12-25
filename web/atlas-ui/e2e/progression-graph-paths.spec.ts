import { expect, test, type Page } from "@playwright/test";

import type {
  ProgressionRequest,
  ProgressionSubjectRequest,
} from "../src/generated/atlas";

const ambition = "feats-srd:PodajLVxqYSAqVox";
const psi = "feats-srd:HkbP5zbN2meRiP7w";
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

test("Psi Development keeps earlier drawings separate when the dedication cantrip changes", async ({
  page,
}) => {
  test.setTimeout(75_000);
  await page.goto(
    "/characters/progression?record=" + encodeURIComponent(psi) + "&view=graph",
  );
  const mind = "The Tangible Dream";
  const prior = "Cantrip chosen at dedication";
  const shield = card(page, "Shield");
  const weapon = card(page, "Imaginary Weapon");
  const paths = inspector(page).getByRole("group", { name: "Drawn paths" });
  const previousShield = paths.getByRole("button", { name: /Shield/ });
  const previousFigment = paths.getByRole("button", { name: /Figment/ });
  const drawWeapon = action(page, "Draw Imaginary Weapon in graph");
  const followWeapon = action(page, "Follow Imaginary Weapon in graph");
  const candidates = inspector(page).locator("[data-contribution-route]");

  await selectInput(page, "Mind at Psychic Dedication", mind);
  await expect(currentPath(page)).toContainText("Leads to 3 options");
  await action(page, "Draw Shield in graph").press("Enter");
  await expect(shield).toHaveCount(1);
  await selectInput(page, prior, "Shield");
  await expect(currentPath(page)).toContainText("Leads to 2 options");
  await expect(action(page, "Draw Figment in graph")).toBeVisible();
  await expect(candidates.filter({ hasText: "Shield" })).toHaveCount(0);
  await expect(shield).toHaveCount(1);
  await drawWeapon.press("Enter");
  await expect(followWeapon).toBeVisible();
  await expect(previousShield).toHaveAttribute("aria-pressed", "true");

  await selectInput(page, prior, "Figment");
  await expect(currentPath(page)).toContainText("Figment");
  await expect(action(page, "Draw Shield in graph")).toBeVisible();
  await expect(candidates.filter({ hasText: "Figment" })).toHaveCount(0);
  await drawWeapon.press("Enter");
  await expect(followWeapon).toBeVisible();
  await expect(previousFigment).toHaveAttribute("aria-pressed", "true");
  await expect(weapon).toHaveCount(1);
  await expect(weapon).toContainText("Figment");
  await expect(weapon).toContainText("Shield");

  await previousShield.press("Enter");
  await expect(currentPath(page)).toContainText("Shield");
  await expect(action(page, "Draw Figment in graph")).toBeVisible();
  await action(page, "Remove Imaginary Weapon from graph").press("Enter");
  await expect(drawWeapon).toBeVisible();
  await expect(weapon).toHaveCount(1);
  await expect(weapon).not.toContainText("Shield");
  await expect(shield).toHaveCount(1);
  await previousFigment.press("Enter");
  await expect(followWeapon).toBeVisible();
  await paths.getByRole("button", { name: mind, exact: true }).press("Enter");
  await expect(currentPath(page)).toContainText("Leads to 3 options");
  await expect(action(page, "Follow Shield in graph")).toBeVisible();
  await expect(drawWeapon).toBeVisible();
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
  const pool = card(page, "Wizard feats");
  const group = action(page, "Possible choices");
  await action(page, "Draw Reach Spell in graph").click();
  await expect(reach).toHaveCount(1);
  await action(page, "Draw pool Wizard feats in graph").click();
  await expect(pool).toHaveCount(1);
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Follow Wizard feats in graph").click();
  await action(page, "Draw Reach Spell in graph").click();
  await expect(action(page, "Follow Reach Spell in graph")).toBeVisible();
  await expect(reach).toHaveCount(1);
  await action(page, "Follow Natural Ambition in graph").click();
  await expect(currentPath(page)).toContainText("Leads to 5 options");
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Remove Reach Spell from graph").click();
  await expect(action(page, "Draw Reach Spell in graph")).toBeVisible();
  await expect(reach).toHaveCount(1);
  await expect(group).toHaveAttribute("aria-description", "1 of 5 on graph");
  await action(page, "Remove Wizard feats from graph").click();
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

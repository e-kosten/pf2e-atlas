import { expect, test, type Page } from "@playwright/test";
import { atlasPalettes } from "../src/shared/theme/themeDefinitions";
import { cssRgb, renderedContrast } from "./renderedContrast";
import { catalogOptions, levelPicker } from "./progressionCatalog";

const root = "/characters/progression";
const rogue = "classes:LO9STvskJemPkiAI";
const swashbuckler = "classes:uJ5aCzlw34GGdWjp";
const investigator = "classes:4wrSCyX6akmyo7Wj";
const toggle = (page: Page) =>
  page.getByRole("button", { name: "Leads to options", exact: true });
const choice = (page: Page, name: string) =>
  page.getByRole("link", { name, exact: true });
const openClass = (page: Page, id: string, view = "list") =>
  page.goto(root + "?record=" + encodeURIComponent(id) + "&view=" + view);
const inspector = (page: Page) =>
  page.getByRole("complementary", { name: "Selected graph entry" });
const draw = (page: Page, name: string) =>
  inspector(page)
    .getByRole("button", { name: "Draw " + name + " in graph", exact: true })
    .click();
const card = (page: Page, name: string) =>
  page
    .locator("[data-graph-node]")
    .filter({ has: page.getByText(name, { exact: true }) });
const options = (page: Page) =>
  catalogOptions(page).locator("ul.record-progression__relations > li");
async function scheduled(page: Page, kind: string, n: number) {
  await choice(page, kind + " feat · Level " + n).click();
  await expect(toggle(page)).toBeVisible();
}

test("Feats finds General picks with later options and preserves the local maximum on return", async ({
  page,
}) => {
  await page.goto(root);
  await page.getByRole("button", { name: "Feats", exact: true }).click();
  for (const name of ["General and skill feats", "Class feats"])
    await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
  await choice(page, "General feats").click();
  await catalogOptions(page).getByText("Up to", { exact: true }).click();
  await levelPicker(page).click();
  await page
    .locator(".ant-select-dropdown:visible")
    .getByText("3", { exact: true })
    .click();
  await expect(options(page)).toHaveCount(184);
  const generalOnly = page.getByRole("button", { name: "General only", exact: true });
  await generalOnly.click();
  await expect(options(page)).toHaveCount(27);
  await page.mouse.move(0, 0);
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    const selected = cssRgb(atlasPalettes[scheme].selection.background);
    await expect(generalOnly).toHaveCSS("background-color", selected);
    await expect(toggle(page)).not.toHaveCSS("background-color", selected);
    expect(await renderedContrast(generalOnly)).toBeGreaterThanOrEqual(4.5);
  }
  await expect(options(page).filter({ hasText: "Battle Medicine" })).toHaveCount(0);
  await toggle(page).press("Space");
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(options(page)).toHaveCount(9);
  await expect(toggle(page)).toBeFocused();
  await expect(options(page).filter({ hasNotText: "Leads to" })).toHaveCount(0);
  await generalOnly.click();
  await expect(options(page)).toHaveCount(39);
  const address = page.url();
  await page.reload();
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(options(page)).toHaveCount(39);
  await page
    .getByRole("list", { name: "Level 1", exact: true })
    .getByRole("link", { name: "Battle Medicine", exact: true })
    .click();
  await choice(page, "Medic Dedication").click();
  await choice(page, "Medic archetype feats").click();
  await expect(catalogOptions(page)).toContainText("Doctor's Visitation");
  await expect(catalogOptions(page)).toContainText("Treat Condition");
  for (const title of ["Medic Dedication", "Battle Medicine", "General feats"]) {
    await page.goBack();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
  }
  await expect(page).toHaveURL(address);
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(options(page)).toHaveCount(39);
});

test("Rogue distinguishes simultaneous picks and the class archetype requirement", async ({
  page,
}) => {
  await openClass(page, rogue);
  await scheduled(page, "General", 3);
  await expect(options(page)).toHaveCount(184);
  await expect(
    page
      .getByRole("list", { name: "Level 1", exact: true })
      .getByRole("link", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "General only", exact: true }).click();
  await expect(options(page)).toHaveCount(27);
  await page.goBack();
  await page.goBack();
  await scheduled(page, "Skill", 3);
  await expect(
    page.getByRole("button", { name: "General only", exact: true }),
  ).toHaveCount(0);
  await expect(options(page)).toHaveCount(157);
  await expect(
    page
      .getByRole("list", { name: "Level 1", exact: true })
      .getByRole("link", { name: "Battle Medicine", exact: true }),
  ).toBeVisible();
  await page.goBack();
  await choice(page, "Avenger").click();
  await choice(page, "Required level 2 class feat").click();
  await expect(options(page)).toHaveCount(1);
  await expect(options(page)).toContainText("Avenger Dedication");
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Avenger");
  await page.goBack();
  await scheduled(page, "Class", 2);
  await expect(page.getByRole("radio", { name: /Class feats/ })).toBeChecked();
  await page.getByRole("radio", { name: /Dedications/ }).click();
  await expect(choice(page, "Medic Dedication")).toBeVisible();
  await expect(choice(page, "Rogue Dedication")).toHaveCount(0);
  await expect(options(page).first()).not.toContainText("Avenger Dedication");
});

async function selectArchetype(page: Page, kind: string, name: string) {
  await page.getByRole("radio", { name: /Archetype feats/ }).click();
  if (kind === "Class") {
    await page.getByRole("button", { name: "Archetype", exact: true }).click();
    await page
      .getByRole("searchbox")
      .or(page.getByRole("textbox"))
      .filter({ visible: true })
      .last()
      .fill(name);
  } else {
    const picker = page.getByRole("combobox", { name: "Archetype", exact: true });
    await picker.click();
    await picker.fill(name);
  }
  await page.getByText(name, { exact: true }).click();
}

test("Graph groups Archer options by offered level even when only one level is available", async ({
  page,
}) => {
  for (const level of [4, 6]) {
    await openClass(page, rogue);
    await scheduled(page, "Class", level);
    await selectArchetype(page, "Class", "Archer Dedication");
    await expect(options(page).filter({ hasText: "Crossbow Ace" })).toHaveCount(1);
    await page.getByText("Graph", { exact: true }).click();
    const at = (n: number) =>
      inspector(page).getByRole("region", { name: "Options, Level " + n, exact: true });
    await expect(at(4)).toContainText("Crossbow Ace");
    await expect(at(4)).toContainText("Printed level 1");
    if (level === 4) {
      await expect(at(6)).toHaveCount(0);
    } else {
      await expect(at(6)).toContainText("Double Shot");
      await expect(at(6)).toContainText("Printed level 4");
    }
  }
});

test("Medic uses the offered cost of each level 4 feat in its own visit", async ({
  page,
}) => {
  for (const [kind, member] of [
    ["Class", "Doctor's Visitation"],
    ["Skill", "Treat Condition"],
  ]) {
    await openClass(page, rogue);
    await scheduled(page, kind, 4);
    await selectArchetype(page, kind, "Medic Dedication");
    await expect(options(page)).toHaveCount(1);
    await expect(options(page)).toContainText(member);
    await page.reload();
    await expect(options(page)).toContainText(member);
    if (kind === "Class") {
      await levelPicker(page).click();
      await page
        .locator(".ant-select-dropdown:visible")
        .getByText("6", { exact: true })
        .click();
      const leave = choice(page, "Leave this pick and browse Medic archetype feats");
      await expect(leave).toBeVisible();
      await expect(options(page)).toHaveCount(1);
      await leave.click();
      await expect(page).toHaveURL(/[?&]pool=/);
      await expect(page.getByRole("heading", { level: 1 })).toHaveText(
        "Medic archetype feats",
      );
      await page.goBack();
      await expect(options(page)).toHaveCount(1);
      await expect(options(page)).toContainText(member);
    }
  }
});

test("Skillful Lessons and Stylish Tricks retain independent restrictions on a narrow screen", async ({
  page,
}) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await openClass(page, investigator);
  await scheduled(page, "Skill", 3);
  await expect(catalogOptions(page)).toContainText("Skillful Lessons");
  await expect(choice(page, "Additional Lore")).toBeVisible();
  await openClass(page, swashbuckler);
  await scheduled(page, "Skill", 3);
  await expect(catalogOptions(page)).toContainText("Gymnast (Athletics)");
  await expect(catalogOptions(page)).toContainText("Wit (Diplomacy)");
  await page.getByRole("combobox", { name: "Style" }).click();
  await page.getByText("Gymnast · Athletics", { exact: true }).click();
  await expect(options(page)).toHaveCount(20);
  await expect(catalogOptions(page)).not.toContainText("Wit (Diplomacy)");
  await expect(catalogOptions(page)).toContainText("Acrobatics");
  await expect(catalogOptions(page)).toContainText("Athletics");
  await page.goBack();
  await expect(catalogOptions(page)).toContainText("Wit (Diplomacy)");
});

test("Graph draws only the requested scheduled pick and keeps its source after filtering", async ({
  page,
}) => {
  await openClass(page, rogue, "graph");
  const n = "General feat · Level 3";
  const revealFirstLevel = async () => {
    const level = inspector(page).getByRole("button", {
      name: "Options, Level 1",
      exact: true,
    });
    if ((await level.getAttribute("aria-expanded")) === "false") await level.click();
  };
  await draw(page, n);
  await expect(page.locator("[data-graph-node]")).toHaveCount(2);
  await card(page, n).click();
  await toggle(page).click();
  await expect(inspector(page)).toContainText(/Options\s*\(39\)/);
  await revealFirstLevel();
  await draw(page, "Battle Medicine");
  await expect(card(page, "Rogue")).toHaveCount(1);
  await expect(card(page, n)).toHaveCount(1);
  const only = page.getByRole("button", { name: "General only", exact: true });
  await only.click();
  await expect(inspector(page)).toContainText(/Options\s*\(9\)/);
  await card(page, "Battle Medicine").click();
  await expect(inspector(page)).toContainText("Through Rogue");
  await expect(page.locator("[data-graph-node]")).toHaveCount(3);
  await card(page, n).click();
  await expect(inspector(page)).toContainText(/Options\s*\(9\)/);
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  const skill = "Skill feat · Level 3";
  await card(page, "Rogue").click();
  await draw(page, skill);
  await card(page, skill).click();
  await revealFirstLevel();
  await draw(page, "Battle Medicine");
  await expect(page.locator("[data-graph-node]")).toHaveCount(4);
  await expect(card(page, "Battle Medicine")).toHaveCount(1);
  // Enter the shared card without first selecting either of its paths.
  await card(page, "Rogue").click();
  await card(page, "Battle Medicine").click();
  const paths = inspector(page).getByRole("group", { name: "Drawn paths" });
  for (const slot of [n, skill]) {
    await expect(
      paths.getByRole("button", { name: "Rogue · " + slot, exact: true }),
    ).toBeVisible();
    await expect(
      inspector(page).getByRole("button", {
        name: "Follow Rogue · " + slot + " in graph",
        exact: true,
      }),
    ).toBeVisible();
  }
  await paths.getByRole("button", { name: "Rogue · " + skill, exact: true }).click();
  await card(page, skill).click();
  await revealFirstLevel();
  await inspector(page)
    .getByRole("button", { name: "Remove Battle Medicine from graph", exact: true })
    .click();
  await expect(
    inspector(page).getByRole("button", {
      name: "Draw Battle Medicine in graph",
      exact: true,
    }),
  ).toBeVisible();
  await expect(card(page, "Battle Medicine")).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(
    inspector(page).getByRole("button", {
      name: "Follow Battle Medicine in graph",
      exact: true,
    }),
  ).toBeVisible();
});

test("Graph follows the required Avenger pick from Rogue", async ({ page }) => {
  await openClass(page, rogue, "graph");
  for (const name of ["Avenger", "Required level 2 class feat", "Avenger Dedication"]) {
    if (name === "Avenger Dedication") {
      await expect(toggle(page)).toBeVisible();
      await expect(inspector(page)).toContainText("This class archetype requires");
    }
    await draw(page, name);
    await card(page, name).click();
  }
  await expect(card(page, "Rogue")).toHaveCount(1);
  await expect(inspector(page)).toContainText("Avenger Dedication");
});

test("General only respects the level and source of General Training", async ({
  page,
}) => {
  await page.goto(root + "?browse=feats");
  await choice(page, "General feats").click();
  await choice(page, "General feats through General Training").click();
  const only = page.getByRole("button", { name: "General only", exact: true });
  await expect(options(page)).toHaveCount(103);
  await only.click();
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await expect(options(page)).not.toHaveCount(103);
  await toggle(page).click();
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(catalogOptions(page)).toContainText("Through General Training");
  await expect(catalogOptions(page)).not.toContainText("Level 2");
  await page.reload();
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(catalogOptions(page)).toContainText("Through General Training");
});

test("Fighter quick-add groups missing connections in inspector order and searches closed sections", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const name = "Add connections for Fighter";
  const add = page.getByRole("button", { name });
  const menu = page.getByRole("dialog", { name });
  const filter = menu.getByRole("textbox", { name: "Filter connections" });
  const slots = menu.getByRole("button", { name: /^Class feat slots/ });
  const pick = "Class feat · Level 2";
  await add.click();
  await expect(menu.getByRole("button", { expanded: false })).toHaveText([
    "Class features16",
    "Proficiencies14",
    "Choices1",
    "Class feat slots11",
    "General feat slots5",
    "Skill feat slots10",
    "Class archetypes1",
  ]);
  await slots.press("Enter");
  await expect(menu.getByRole("button", { name: /^Class feat · Level/ })).toHaveCount(
    11,
  );
  await expect(menu.getByRole("button", { name: /^General feat · Level/ })).toHaveCount(
    0,
  );
  await filter.fill("Reactive Strike");
  await expect(menu.getByRole("button", { name: /^Reactive Strike/ })).toBeVisible();
  await filter.fill("Skill feat slots");
  await expect(menu.getByRole("button", { name: /^Skill feat · Level/ })).toHaveCount(
    10,
  );
  await filter.clear();
  await expect(slots).toHaveAttribute("aria-expanded", "true");
  await menu.getByRole("button", { name: pick, exact: true }).click();
  await expect(card(page, pick)).toBeVisible();
  await expect(card(page, "Fighter")).toHaveAttribute("aria-pressed", "true");
  await add.click();
  await expect(slots).toHaveAttribute("aria-expanded", "true");
  await expect(menu.getByRole("button", { name: /^Class feat · Level/ })).toHaveCount(
    10,
  );
  await expect(menu.getByRole("button", { name: pick, exact: true })).toHaveCount(0);
});

test("clicking empty canvas dismisses graph popovers without changing selection", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const clickOutside = () =>
    page.locator(".progression-graph__viewport").click({ position: { x: 12, y: 12 } });
  const add = button("Add connections for Fighter");
  await add.click();
  await expect(add).toHaveAttribute("aria-expanded", "true");
  await clickOutside();
  await expect(add).toHaveAttribute("aria-expanded", "false");

  const pick = "Class feat · Level 2";
  await draw(page, pick);
  await card(page, pick).click();
  await button("Draw members for Options, Level 2").click();
  const group = button("Level 2 choices · 14 grouped");
  await group.click();
  const nested = button("Add connections for Dueling Parry");
  await nested.click();
  await expect(nested).toHaveAttribute("aria-expanded", "true");
  await expect(group).toHaveAttribute("aria-expanded", "true");
  await clickOutside();
  await expect(group).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(card(page, pick)).toHaveAttribute("aria-pressed", "true");
});

test("scheduled choices retain a member's prerequisites and extract it on drawing an input", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const pick = "Class feat · Level 8";
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await draw(page, pick);
  await card(page, pick).click();
  await button("Draw members for Options, Level 8").click();
  await button("Level 8 choices · 14 grouped").click();
  await button("Connection to Dueling Riposte").click();
  await expect(
    page.getByRole("complementary", { name: "Selected graph connection" }),
  ).toContainText("Dueling Parry");
  await button("Back to graph entry").click();
  await expect(card(page, "Dueling Parry")).toHaveCount(0);
  await button("Level 8 choices · 14 grouped").click();
  await button("Add connections for Dueling Riposte").click();
  const panel = page.getByRole("dialog", {
    name: "Add connections for Dueling Riposte",
  });
  await expect(
    panel.getByRole("heading", { name: "Requires", exact: true }),
  ).toBeVisible();
  await panel.getByRole("button", { name: /^Dueling Parry/ }).click();
  await expect(button("Level 8 choices · 13 grouped")).toBeVisible();
  await expect(card(page, "Dueling Parry")).toHaveCount(1);
  await expect(button("Dueling Parry is required by Dueling Riposte")).toHaveCount(1);
});

test("Fighter group quick-add preserves inspection, connected returns and removal undo", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const pick = "Class feat · Level 2";
  await draw(page, pick);
  await card(page, pick).click();
  await button("Draw members for Options, Level 2").click();
  const groupAdd = button("Add connections for Level 2 choices");
  await groupAdd.press("Enter");
  const filter = page.getByRole("textbox", { name: "Filter connections" });
  await expect(filter).toBeFocused();
  await filter.fill("Dueling Riposte");
  await button("Check more members (6 of 14)").click();
  const dialog = page.getByRole("dialog", {
    name: "Add connections for Level 2 choices",
  });
  const addition = dialog.getByRole("button", { name: /^Dueling Riposte/ });
  await expect(addition).toContainText("Level 8 · Leads to 3 options");
  await expect(addition).toContainText("Shows separately · Dueling Parry");
  await filter.press("Escape");
  await expect(groupAdd).toBeFocused();
  await groupAdd.press("Space");
  await expect(filter).toHaveValue("Dueling Riposte");
  await addition.click();
  await expect(button("Level 2 choices · 13 grouped")).toBeVisible();
  await expect(card(page, pick)).toHaveAttribute("aria-pressed", "true");
  const parry = card(page, "Dueling Parry");
  await parry.click({ button: "right" });
  await page.getByRole("menuitem", { name: "Return to group" }).click();
  await expect(button("Level 2 choices · 14 grouped")).toBeVisible();
  await expect(page.locator("[data-member]").filter({ has: parry })).toHaveCount(1);
  const line = button("Dueling Parry is required by Dueling Riposte");
  await expect(line).toHaveCount(1);
  await button("Hide inspector").click();
  await expect(inspector(page)).toHaveCount(0);
  await button("Add connections for Dueling Riposte").click();
  const next = page
    .getByRole("dialog")
    .getByRole("button", { name: /^Reflecting Riposte/ });
  await expect(next).toContainText("Mirror Shield");
  await expect(next).not.toContainText("Leads to");
  await expect(next).toContainText("Twin Riposte");
  await next.click();
  const reflecting = card(page, "Reflecting Riposte");
  await expect(reflecting).toHaveCount(1);
  const riposte = card(page, "Dueling Riposte");
  await riposte.press("Delete");
  const confirmation = page.getByRole("alertdialog");
  await expect(confirmation).toContainText("Reflecting Riposte");
  await expect(button("Cancel")).toBeFocused();
  await button("Cancel").press("Escape");
  await expect(confirmation).toHaveCount(0);
  await expect(riposte).toBeFocused();
  await riposte.press("Backspace");
  await confirmation.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(riposte).toHaveCount(0);
  await expect(reflecting).toHaveCount(0);
  await expect(line).toHaveCount(0);
  await button("Undo graph change").click();
  await expect(line).toHaveCount(1);
  await expect(reflecting).toHaveCount(1);
  await expect(page.locator("[data-member]").filter({ has: parry })).toHaveCount(1);
});

test("Fighter groups drawn options, extracts a branch and restores its exact selection", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const pick = "Class feat · Level 2";
  await draw(page, pick);
  await card(page, pick).click();
  await inspector(page)
    .getByRole("button", { name: "Draw members for Options, Level 2", exact: true })
    .click();
  const group = (count: number) =>
    page.getByRole("button", {
      name: "Level 2 choices · " + count + " grouped",
      exact: true,
    });
  const members = page.getByRole("dialog", { name: /Level 2 choices/ });
  const parry = page.getByRole("button", {
    name: "Dueling Parry, Level 2",
    exact: true,
  });
  const riposte = card(page, "Dueling Riposte");
  await expect(group(14)).toBeVisible();
  await expect(parry).toHaveCount(0);
  await group(14).press("Enter");
  await expect(members.getByRole("listitem")).toHaveCount(14);
  await members
    .getByRole("button", { name: "Add connections for Dueling Parry" })
    .click();
  const quick = page.getByRole("dialog", { name: "Add connections for Dueling Parry" });
  await expect(quick.getByRole("button", { name: /^Dueling Riposte/ })).toContainText(
    "Level 8 · Leads to 3 options",
  );
  await quick.getByRole("textbox").press("Escape");
  await expect(quick).toBeHidden();
  await expect(
    members.getByRole("button", { name: "Add connections for Dueling Parry" }),
  ).toBeFocused();
  await parry.click();
  await expect(members).toBeHidden();
  await draw(page, "Dueling Riposte");
  await expect(group(13)).toBeVisible();
  await expect(parry).toHaveCount(1);
  await expect(riposte).toHaveCount(1);
  const connector = page.getByRole("button", {
    name: "Dueling Parry is required by Dueling Riposte",
    exact: true,
  });
  await expect(connector).toHaveCount(1);
  await inspector(page)
    .getByRole("button", { name: "Remove from graph for Required by", exact: true })
    .click();
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Remove", exact: true })
    .click();
  await expect(group(14)).toContainText("Dueling Parry");
  await expect(parry).toHaveCount(0);
  await expect(connector).toHaveCount(0);
  await expect(riposte).toHaveCount(0);
  await group(14).press("Space");
  await expect(parry).toBeFocused();
  await parry.press("Escape");
  await expect(group(14)).toBeFocused();
  await page.getByRole("button", { name: "Undo graph change", exact: true }).click();
  await expect(group(13)).toBeVisible();
  await expect(connector).toHaveCount(1);
  await riposte.click();
  await draw(page, "Reflecting Riposte");
  await expect(card(page, "Reflecting Riposte")).toHaveCount(1);
  for (const input of ["Dueling Riposte", "Twin Riposte", "Mirror Shield"])
    await expect(card(page, input)).toHaveCount(1);
  await expect(group(13)).toBeVisible();
});

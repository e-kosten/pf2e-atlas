import { expect, test, type Page } from "@playwright/test";
import {
  closeQuick,
  drawGraph as draw,
  graphCard as card,
  graphCamera,
  openQuick,
} from "./progressionGraph";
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
  const avenger = options(page).filter({ has: choice(page, "Avenger Dedication") });
  await expect(avenger).toContainText("Prerequisites Avenger");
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
    const picker = await openQuick(page);
    const at = (n: number) =>
      picker.getByRole("region", { name: "Offers · Level " + n, exact: true });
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
  const offers = async (total: number) => {
    const picker = await openQuick(page, n);
    await picker.getByRole("textbox").clear();
    await expect(
      picker.getByRole("button", { name: "Add " + total + " for Offers", exact: true }),
    ).toBeVisible();
    await picker.getByRole("textbox").press("Escape");
  };
  await draw(page, n);
  await expect(page.locator("[data-graph-node]")).toHaveCount(2);
  await card(page, n).click();
  await toggle(page).click();
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await offers(39);
  await draw(page, "Battle Medicine", n);
  await expect(card(page, "Rogue")).toHaveCount(1);
  await expect(card(page, n)).toHaveCount(1);
  const only = page.getByRole("button", { name: "General only", exact: true });
  await only.click();
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await offers(9);
  await card(page, "Battle Medicine").click();
  await expect(inspector(page)).toContainText("Through Rogue");
  await expect(page.locator("[data-graph-node]")).toHaveCount(3);
  await card(page, n).click();
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await offers(9);
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  const skill = "Skill feat · Level 3";
  await card(page, "Rogue").click();
  await draw(page, skill, "Rogue");
  await card(page, skill).click();
  await draw(page, "Battle Medicine", skill);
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
  }
  const links = inspector(page).getByRole("button", { name: "Inspect connections" });
  await links.click();
  const panel = page.getByRole("dialog", { name: "Connections", exact: true });
  for (const slot of [n, skill])
    await expect(
      panel.getByRole("button", { name: "Follow " + slot + " in graph" }),
    ).toBeVisible();
  await panel.getByRole("button").first().press("Escape");
  await paths.getByRole("button", { name: "Rogue · " + skill, exact: true }).click();
  await card(page, skill).click();
  await expect(card(page, skill)).toHaveAttribute("aria-pressed", "true");
  await links.click();
  await panel.getByRole("button", { name: "Details for Battle Medicine" }).click();
  const detail = page.getByRole("complementary", { name: "Selected graph connection" });
  await detail.getByRole("button", { name: /^Remove connection / }).click();
  const restore = await openQuick(page, skill);
  await restore.getByRole("textbox").fill("Battle Medicine");
  await expect(restore.getByRole("button", { name: /^Battle Medicine/ })).toBeVisible();
  await restore.getByRole("textbox").press("Escape");
  await expect(card(page, "Battle Medicine")).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(
    page.getByRole("button", { name: /Skill feat · Level 3 offers Battle Medicine/ }),
  ).toHaveCount(1);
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
    await expect(card(page, name)).toHaveAttribute("aria-pressed", "true");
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
  await expect(options(page)).toHaveCount(15);
  await expect(choice(page, "Armor Proficiency")).toBeVisible();
  await expect(choice(page, "Battle Medicine")).toHaveCount(0);
  await toggle(page).click();
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(catalogOptions(page)).toContainText("Through General Training");
  await expect(options(page)).toHaveCount(6);
  await expect(choice(page, "Armor Proficiency")).toHaveCount(0);
  await expect(choice(page, "Shield Block")).toBeVisible();
  await expect(catalogOptions(page)).not.toContainText("Level 2");
  await page.reload();
  await expect(only).toHaveAttribute("aria-pressed", "true");
  await expect(toggle(page)).toHaveAttribute("aria-pressed", "true");
  await expect(catalogOptions(page)).toContainText("Through General Training");
  await expect(options(page)).toHaveCount(6);
  await expect(choice(page, "Shield Block")).toBeVisible();
});

test("Fighter quick-add groups missing connections and searches closed sections", async ({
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
    "Class features16 available",
    "Proficiencies14 available",
    "Choices1 available",
    "Class feat slots11 available",
    "General feat slots5 available",
    "Skill feat slots10 available",
    "Class archetypes1 available",
  ]);
  const bulk = menu.getByRole("button", { name: "Add 11 for Class feat slots" });
  const borders = (element: Element) => {
    const style = getComputedStyle(element);
    return [style.borderInlineStart, style.borderInlineEnd];
  };
  const resting = await bulk.evaluate(borders);
  await bulk.hover();
  expect(await bulk.evaluate(borders)).toEqual(resting);
  await slots.press("Enter");
  await expect(menu.getByRole("button", { name: /^Class feat · Level/ })).toHaveCount(
    11,
  );
  await expect(menu.getByRole("button", { name: /^General feat · Level/ })).toHaveCount(
    0,
  );
  // Keep direct + near Details and align the labelled actions separately. An overlay
  // scrollbar takes no layout width, so its strip must remain clear.
  await expect
    .poll(() =>
      menu.locator(".progression-graph__next-list").evaluate((list) => {
        const positions = (selector: string) =>
          [...list.querySelectorAll(selector + " .lucide-plus")].map(
            (icon) => icon.getBoundingClientRect().left,
          );
        const labels = positions(".progression-graph__scope-add");
        const direct = positions(".progression-graph__quick-row");
        const aligned = (xs: number[]) =>
          xs.length > 1 && Math.max(...xs) - Math.min(...xs) <= 1;
        const edge = list.getBoundingClientRect().right;
        return (
          aligned(labels) &&
          aligned(direct) &&
          direct[0] - labels[0] >= 12 &&
          [...list.querySelectorAll("button")].every(
            (button) => edge - button.getBoundingClientRect().right >= 14,
          )
        );
      }),
    )
    .toBe(true);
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
  await expect(menu).toBeVisible();
  await expect(slots).toHaveAttribute("aria-expanded", "true");
  await expect(menu.getByRole("button", { name: /^Class feat · Level/ })).toHaveCount(
    10,
  );
  await expect(menu.getByRole("button", { name: pick, exact: true })).toHaveCount(0);
});

test("quick-add keeps its first visible position through expansion, repeated adds and search", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1270, height: 800 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const trigger = page.getByRole("button", { name: "Add connections for Fighter" });
  await expect(trigger).toBeVisible();
  const frames = await page.evaluateHandle(() => {
    const samples: { x: number; y: number; empty: boolean }[] = [];
    let id: number;
    const sample = () => {
      const popup = document.querySelector(".progression-graph__quick-popover");
      if (popup && getComputedStyle(popup).opacity !== "0") {
        const rect = popup.getBoundingClientRect();
        const list = popup.querySelector(".progression-graph__next-list");
        if (rect.width && list)
          samples.push({
            x: rect.x,
            y: rect.y,
            empty: !list.querySelector("section, [role=status]"),
          });
      }
      id = requestAnimationFrame(sample);
    };
    sample();
    return () => {
      cancelAnimationFrame(id);
      return samples;
    };
  });
  await trigger.press("Enter");
  const menu = page.getByRole("dialog", { name: "Add connections for Fighter" });
  const search = menu.getByRole("textbox");
  await expect(search).toBeFocused();
  const slots = menu.getByRole("button", { name: /^Class feat slots/ });
  await slots.click();
  const add = (n: number) =>
    menu.getByRole("button", { name: "Class feat · Level " + n, exact: true });
  for (const level of [2, 4, 6]) {
    await add(level).press("Enter");
    await expect(add(level + 2)).toBeFocused();
    await expect(slots).toHaveAttribute("aria-expanded", "true");
    await expect(slots).toContainText(level / 2 + " of 11 on graph");
  }
  await search.fill("Bravery");
  await menu.getByRole("button", { name: /^Bravery/ }).click();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("Bravery");
  await expect(menu).toContainText("Added Bravery");
  await page.keyboard.type("Reactive Strike");
  await expect(menu.getByRole("button", { name: /^Reactive Strike/ })).toBeVisible();
  const samples = await frames.evaluate((stop) => stop());
  expect(samples.length).toBeGreaterThan(1);
  expect(samples.filter((sample) => sample.empty)).toEqual([]);
  for (const axis of ["x", "y"] as const) {
    const values = samples.map((sample) => sample[axis]);
    expect(Math.max(...values) - Math.min(...values)).toBeLessThanOrEqual(1);
  }
  await search.press("Escape");
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(card(page, "Bravery")).toHaveCount(0);
  for (const level of [2, 4, 6])
    await expect(card(page, "Class feat · Level " + level)).toBeVisible();
});

const stackedCards = (page: Page, level: number) =>
  page
    .getByRole("group", { name: "Level " + level + " choices", exact: true })
    .locator("[data-graph-node]");
const sharedLine = (page: Page, level: number) =>
  page
    .locator("[data-graph-connection]")
    .filter({ hasText: "Level " + level + " choices" });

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
  await add.click();
  await page.getByRole("button", { name: /^Class feat slots/ }).click();
  await button(pick).click();
  await expect(card(page, pick)).toBeVisible();
  await button("Close connections").click();
  await card(page, pick).click();
  await button("Add connections for " + pick).click();
  await button("Add 14 for Offers · Level 2").click();
  await expect(button("Add 14 for Offers · Level 2")).toHaveCount(0);
  await button("Close connections").click();
  await button("Hide inspector").click();
  await expect(stackedCards(page, 2)).toHaveCount(14);
  const nested = button("Add connections for Dueling Parry");
  await nested.click();
  await expect(nested).toHaveAttribute("aria-expanded", "true");
  await clickOutside();
  await expect(nested).toHaveAttribute("aria-expanded", "false");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(card(page, pick)).toHaveAttribute("aria-pressed", "true");
});

test("Fighter quick-add keeps hidden checks and commits a custom set with one Undo", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const opener = button("Add connections for Fighter");
  await opener.press("Enter");
  const menu = page.getByRole("dialog", { name: "Add connections for Fighter" });
  const filter = menu.getByRole("textbox");
  const select = button("Select multiple");
  await select.click();
  await expect(select).toHaveAttribute("aria-pressed", "true");
  await filter.fill("Bravery");
  await menu.getByRole("checkbox", { name: /^Bravery/ }).check();
  const level = "Class feat · Level 14";
  await filter.fill(level);
  await menu.getByRole("checkbox", { name: level, exact: true }).check();
  await expect(menu.getByText("2 selected · 1 hidden")).toBeVisible();
  await button("Show selected").click();
  await expect(menu.getByRole("checkbox", { checked: true })).toHaveCount(2);
  await expect(filter).toHaveValue(level);
  await button("Back to matches").click();
  await button("Add 2").click();
  await expect(select).toHaveAttribute("aria-pressed", "false");
  await expect(filter).toHaveValue(level);
  await closeQuick(menu);
  await expect(card(page, "Bravery")).toBeVisible();
  await expect(card(page, level)).toBeVisible();
  await button("Undo graph change").click();
  await expect(card(page, "Bravery")).toHaveCount(0);
  await expect(card(page, level)).toHaveCount(0);
  await opener.click();
  await expect(select).toHaveAttribute("aria-pressed", "false");
  await expect(filter).toHaveValue(level);
});

test("Fighter quick-add adds eight remaining slots without changing an existing feat", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const opener = button("Add connections for Fighter");
  const menu = page.getByRole("dialog", { name: "Add connections for Fighter" });
  const slots = menu.getByRole("button", { name: /^Class feat slots/ });
  const pick = (n: number) => "Class feat · Level " + n;
  await opener.click();
  await button("Select multiple").click();
  await slots.click();
  for (const level of [2, 8, 10])
    await menu.getByRole("checkbox", { name: pick(level), exact: true }).check();
  await expect(
    menu.getByRole("checkbox", { name: "Select Class feat slots" }),
  ).toBeChecked({ indeterminate: true });
  await button("Add 3").click();
  await expect(slots).toContainText("3 of 11 on graph");
  await closeQuick(menu);
  await button("Add connections for " + pick(2)).click();
  const pool = page.getByRole("dialog", { name: "Add connections for " + pick(2) });
  await pool.getByRole("textbox").fill("Dueling Parry");
  await pool.getByRole("button", { name: /^Dueling Parry/ }).click();
  await expect(card(page, "Dueling Parry")).toBeVisible();
  await closeQuick(pool);
  await opener.click();
  await expect(slots).toContainText("3 of 11 on graph");
  await button("Add 8 for Class feat slots").click();
  await expect(slots).toHaveCount(0);
  await closeQuick(menu);
  const drawn = page
    .locator("[data-graph-node]")
    .and(page.getByRole("button", { name: /^Class feat · Level / }));
  await expect(drawn).toHaveCount(11);
  for (const level of [1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20])
    await expect(button(pick(level))).toHaveCount(1);
  await expect(card(page, "Dueling Parry")).toBeVisible();
  await button("Undo graph change").click();
  await expect(drawn).toHaveCount(3);
  for (const level of [2, 8, 10]) await expect(button(pick(level))).toHaveCount(1);
  await expect(card(page, "Dueling Parry")).toBeVisible();
  // A compact schedule keeps the connected slot. Show the extra loss before cutting.
  const again = await openQuick(page, "Fighter");
  await again.getByRole("button", { name: "Add 8 for Class feat slots" }).click();
  await closeQuick(again);
  const remove = page
    .locator(".progression-graph__schedule-heading")
    .getByRole("button", { name: /^Remove 11 connections/ });
  await remove.focus();
  await expect(remove).toBeInViewport({ ratio: 0.99 });
  await remove.press("Enter");
  const prompt = page.getByRole("alertdialog", { name: "Remove from graph" });
  await expect(prompt).toContainText("11 connections · 12 cards removed");
  await expect(prompt).toContainText("Dueling Parry");
  await prompt.getByRole("button", { name: "Remove 12" }).click();
  await expect(drawn).toHaveCount(0);
  await expect(card(page, "Dueling Parry")).toHaveCount(0);
  await expect(card(page, "Fighter")).toBeFocused();
  await button("Undo graph change").click();
  await expect(drawn).toHaveCount(11);
  await expect(card(page, "Dueling Parry")).toBeVisible();
});

test("a stacked card opens its own removal menu by keyboard and pointer", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "Class feat · Level 2";
  await draw(page, slot);
  const choices = await openQuick(page, slot);
  await choices.getByRole("button", { name: "Add 14 for Offers · Level 2" }).click();
  await expect(stackedCards(page, 2)).toHaveCount(14);
  await closeQuick(choices);
  const feat = card(page, "Dueling Parry");
  const remove = page.getByRole("menuitem", { name: "Remove from graph" });
  await feat.press("Shift+F10");
  await expect(remove).toBeVisible();
  await expect(remove).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(remove).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(remove).toBeHidden();
  await expect(feat).toBeFocused();
  await feat.click({ button: "right" });
  await remove.click();
  await expect(feat).toHaveCount(0);
  await expect(stackedCards(page, 2)).toHaveCount(13);
  await expect(page.locator("[data-graph-node]:focus")).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(stackedCards(page, 2).and(feat)).toHaveCount(1);
});

test("quick-add filters downstream matches locally and keeps explicit hidden checks", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7";
  const picker = await openQuick(page, slot);
  const search = picker.getByRole("textbox");
  const toggle = picker.getByRole("button", {
    name: "Filter connections that lead to options",
  });
  await search.fill("Medicine");
  await expect(
    picker.getByRole("button", { name: "Add 4 matches for Offers", exact: true }),
  ).toBeVisible();
  await toggle.hover();
  await expect(page.getByRole("tooltip", { name: "Leads to options" })).toBeVisible();
  await picker.getByRole("button", { name: "Select multiple" }).click();
  await picker.getByRole("checkbox", { name: /^Paragon Battle Medicine/ }).check();
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(picker).toContainText("1 selected · 1 hidden");
  await picker.getByRole("button", { name: "Show selected" }).click();
  await expect(
    picker.getByRole("checkbox", { name: /^Paragon Battle Medicine/ }),
  ).toBeChecked();
  await picker.getByRole("button", { name: "Back to matches" }).click();
  await picker.getByRole("button", { name: "Cancel" }).click();
  await picker
    .getByRole("button", { name: "Add 3 matches for Offers · Level 1", exact: true })
    .click();
  await expect(card(page, "Battle Medicine")).toHaveCount(1);
  await expect(card(page, "Natural Medicine")).toHaveCount(1);
  await expect(card(page, "Prepare Elemental Medicine")).toHaveCount(1);
  await expect(card(page, "Paragon Battle Medicine")).toHaveCount(0);
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await closeQuick(picker);
  await openQuick(page, slot);
  await expect(search).toHaveValue("Medicine");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await toggle.click();
  await expect(
    picker.getByRole("button", { name: /^Paragon Battle Medicine/ }),
  ).toBeVisible();
  await closeQuick(picker);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(card(page, "Battle Medicine")).toHaveCount(0);
  await expect(card(page, "Natural Medicine")).toHaveCount(0);
  await expect(card(page, "Prepare Elemental Medicine")).toHaveCount(0);
});

test("a quick-add book retains the filtered list across delayed, nested and history reads", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  await expect(page).toHaveURL(/view=graph/);
  const url = page.url();
  // A fresh URL has no navigation state supplying a stable graph visit.
  await page.goto(root);
  await page.goto(url);
  const panel = await openQuick(page, "Fighter · General feat · Level 7");
  const filter = panel.getByRole("textbox");
  const read = panel.getByRole("link", { name: "Preview Numb to Death" });
  await filter.fill("Numb");
  await expect(read).toBeVisible();
  await expect(
    panel.getByRole("button", { name: /Inspect connection for Numb/ }),
  ).toHaveCount(0);
  const detail = "**/api/records/detail";
  let release!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(detail, async (route) => {
    await gate;
    await route.continue();
  });
  const pending = page.waitForRequest(detail);
  await read.press("Enter");
  await pending;
  await expect(read).toBeFocused();
  await read.press("Escape");
  release();
  await expect(read).toBeFocused();
  await page.unroute(detail);
  await read.click();
  const drawer = page.getByRole("dialog", { name: "Numb to Death", exact: true });
  const explore = drawer.getByRole("link", { name: "Explore from Numb to Death" });
  await expect(explore).toHaveAttribute("href", /scope=.*view=graph/);
  await expect(panel).toHaveJSProperty("inert", true);
  const facts = drawer.locator('[data-inspector-row="record"]');
  await expect(facts).toContainText("You have died at least once");
  await expect(facts).toContainText("Frequency once per day");
  await expect(drawer.getByText("General", { exact: true })).toHaveCount(1);
  await expect(drawer.getByRole("region", { name: "Connection rule" })).toHaveCount(0);
  await facts.getByRole("link", { name: "Diehard", exact: true }).click();
  await expect(
    page.getByRole("dialog", { name: "Diehard", exact: true }),
  ).toBeVisible();
  await expect(explore).toHaveCount(0);
  await page.goBack();
  await expect(explore).toBeVisible();
  await page.goBack();
  await expect(read).toBeFocused();
  await expect(filter).toHaveValue("Numb");
  await page.goForward();
  await expect(explore).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(read).toBeFocused();
  await expect(card(page, "Numb to Death")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
});

test("Escape after Shift+Tab cancels a pending book and leaves the filtered picker open", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const panel = await openQuick(page, "Fighter · General feat · Level 7");
  const filter = panel.getByRole("textbox");
  await filter.fill("Numb");
  const book = panel.getByRole("link", { name: "Preview Numb to Death" });
  await expect(book).toBeVisible();
  const detail = "**/api/records/detail";
  const blocked = Promise.withResolvers<void>();
  await page.route(
    detail,
    async (route) => {
      await blocked.promise;
      await route.continue();
    },
    { times: 1 },
  );
  try {
    const pending = page.waitForRequest(detail);
    await book.press("Enter");
    const request = await pending;
    await expect(book).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    // WebKit can skip buttons and land on the preceding preview link.
    await expect(book).not.toBeFocused();
    await expect(panel.locator(":focus")).toHaveCount(1);
    await page.keyboard.press("Escape");
    blocked.resolve();
    await (await request.response())?.finished();
    await expect(filter).toHaveValue("Numb");
    await expect(panel).toBeVisible();
    await expect(
      page.getByRole("dialog", { name: "Numb to Death", exact: true }),
    ).toHaveCount(0);
    await expect(card(page, "Numb to Death")).toHaveCount(0);
  } finally {
    blocked.resolve();
  }
});

test("quick-add lets a second book replace a pending read and keeps the original graph", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const panel = await openQuick(page, "Fighter · General feat · Level 7");
  await panel.getByRole("textbox").fill("Additional");
  const first = panel.getByRole("link", { name: "Preview Additional Lore" });
  const second = panel.getByRole("link", { name: "Preview Additional Circus Trick" });
  await expect(first).toHaveAttribute("href", /records/);
  await expect(second).toBeVisible();
  const detail = "**/api/records/detail";
  const blocked = Promise.withResolvers<void>();
  await page.route(
    detail,
    async (route) => {
      await blocked.promise;
      await route.continue();
    },
    { times: 1 },
  );
  try {
    const pending = page.waitForRequest(detail);
    await first.press("Enter");
    const request = await pending;
    await second.press("Enter");
    const drawer = page.getByRole("dialog", {
      name: "Additional Circus Trick",
      exact: true,
    });
    await expect(drawer).toBeVisible();
    blocked.resolve();
    await (await request.response())?.finished();
    await expect(
      drawer.getByRole("link", { name: "Explore from Additional Circus Trick" }),
    ).toHaveAttribute("href", /scope=/);
    await page.keyboard.press("Escape");
    await expect(second).toBeFocused();
    await expect(card(page, "Additional Lore")).toHaveCount(0);
    await expect(card(page, "Additional Circus Trick")).toHaveCount(0);
  } finally {
    blocked.resolve();
  }
});

for (const exit of ["Escape", "Close"]) {
  test(
    "exhausting both directions returns focus to Fast Recovery on " + exit,
    async ({ page }) => {
      await openClass(page, "classes:8zn3cD6GSmoo1LW4");
      await scheduled(page, "General", 7);
      await page.getByText("Graph", { exact: true }).click();
      await draw(page, "Fast Recovery", "Fighter · General feat · Level 7");
      const picker = await openQuick(page, "Fast Recovery");
      await picker.getByRole("button", { name: /^Constitution \+2/ }).click();
      await picker.getByRole("button", { name: "Add 2 for Declared grants" }).click();
      await expect(picker).toContainText("All connections shown");
      await expect(picker.getByRole("textbox")).toHaveCount(0);
      await expect(picker.getByRole("button", { name: "Select multiple" })).toHaveCount(
        0,
      );
      await expect(
        picker.getByRole("button", { name: "Close connections" }),
      ).toBeFocused();
      if (exit === "Escape") await page.keyboard.press("Escape");
      else await closeQuick(picker);
      await expect(card(page, "Fast Recovery")).toBeFocused();
      await expect(
        page.getByRole("button", { name: "Add connections for Fast Recovery" }),
      ).toHaveCount(0);
    },
  );
}

test("Forward restores the scrolled quick-add book and its focused link", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 388 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const picker = await openQuick(page, "Fighter · General feat · Level 7");
  const search = picker.getByRole("textbox");
  await search.fill("Numb");
  const book = picker.getByRole("link", { name: "Preview Numb to Death" });
  await book.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Numb to Death", exact: true });
  const body = drawer.locator(".record-preview-drawer__body");
  const link = body
    .locator('[data-inspector-row="record"]')
    .getByRole("link", { name: "Diehard", exact: true });
  await link.focus();
  const top = await body.evaluate((element) => {
    element.scrollTop = element.scrollHeight;
    return element.scrollTop;
  });
  expect(top).toBeGreaterThan(0);
  await page.goBack();
  await expect(book).toBeFocused();
  await expect(search).toHaveValue("Numb");
  await page.goForward();
  await expect(link).toBeFocused();
  await expect(body).toHaveJSProperty("scrollTop", top);
});

test("an older book reopened by Forward covers the current picker without replacing its search", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7";
  const picker = await openQuick(page, slot);
  const search = picker.getByRole("textbox");
  await search.fill("Natural Medicine");
  const book = picker.getByRole("link", { name: "Preview Natural Medicine" });
  await book.click();
  const drawer = page.getByRole("dialog", { name: "Natural Medicine", exact: true });
  await expect(drawer).toBeVisible();
  await page.goBack();
  await expect(book).toBeFocused();
  await closeQuick(picker);
  await openQuick(page, slot);
  await search.fill("Numb to Death");
  await page.goForward();
  await expect(drawer).toBeVisible();
  await expect(picker).toHaveJSProperty("inert", true);
  await page.keyboard.press("Escape");
  await expect(picker).toHaveJSProperty("inert", false);
  await expect(search).toHaveValue("Numb to Death");
});

test("adding while a book is pending retires the old preview and keeps the picker usable", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const picker = await openQuick(page, "Fighter · General feat · Level 7");
  const search = picker.getByRole("textbox");
  await search.fill("Natural Medicine");
  const book = picker.getByRole("link", { name: "Preview Natural Medicine" });
  const add = picker.getByRole("button", { name: /^Natural Medicine Level/ });
  await expect(add).toBeVisible();

  const detail = "**/api/records/detail";
  const release = Promise.withResolvers<void>();
  await page.route(
    detail,
    async (route) => {
      await release.promise;
      await route.continue();
    },
    { times: 1 },
  );
  try {
    const pending = page.waitForRequest(detail);
    await book.press("Enter");
    const request = await pending;
    await add.click();
    await expect(card(page, "Natural Medicine")).toHaveCount(1);
    release.resolve();
    await (await request.response())?.finished();
    await expect(search).toBeFocused();
    await expect(search).toHaveValue("Natural Medicine");
    await expect(picker).toHaveJSProperty("inert", false);
    await expect(
      page.getByRole("dialog", { name: "Natural Medicine", exact: true }),
    ).toHaveCount(0);
    await search.press("Escape");
    await expect(picker).toBeHidden();
    await page.getByRole("button", { name: "Undo graph change" }).click();
    await expect(card(page, "Natural Medicine")).toHaveCount(0);
  } finally {
    release.resolve();
  }
});

test("a narrow fullscreen picker restores scroll and focus after reading a choice", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  await page.getByRole("button", { name: "Open fullscreen graph" }).click();
  const panel = await openQuick(page, "Fighter · General feat · Level 7");
  await panel.getByRole("textbox").fill("a");
  const list = panel.locator(".progression-graph__next-list");
  const book = panel.getByRole("link", {
    name: "Preview Natural Medicine",
    exact: true,
  });
  const toggle = panel.getByRole("button", {
    name: "Filter connections that lead to options",
  });
  await toggle.click();
  await book.scrollIntoViewIfNeeded();
  await expect(book).toBeInViewport();
  const top = await list.evaluate((el) => el.scrollTop);
  expect(top).toBeGreaterThan(0);
  await book.click();
  const drawer = page.getByRole("dialog", { name: "Natural Medicine", exact: true });
  await expect(drawer).toBeVisible();
  await expect(panel).toHaveJSProperty("inert", true);
  await page.keyboard.press("Escape");
  await expect(book).toBeFocused();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(list).toHaveJSProperty("scrollTop", top);
  await expect(page.getByRole("dialog", { name: "Progression graph" })).toBeVisible();
  await closeQuick(panel);
});

test("the graph inspector keeps read and connection icons beside the title and links beside their source", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1500, height: 1040 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  await draw(page, "Numb to Death", "Fighter · General feat · Level 7");
  await card(page, "Numb to Death").click();
  const title = inspector(page).locator(".progression-graph__title");
  const read = title.getByRole("link", { name: "Read record" });
  await expect(read).toHaveAttribute("href", /records/);
  const connections = title.getByRole("button", { name: "Inspect connections" });
  await connections.hover();
  await expect(page.getByRole("tooltip", { name: "Connections" })).toBeVisible();
  await connections.press("Enter");
  const menu = page.getByRole("dialog", { name: "Connections", exact: true });
  await expect(menu).toBeVisible();
  await menu.getByRole("button").first().press("Escape");
  await expect(connections).toBeFocused();
  const path = inspector(page).getByRole("group", { name: "Current path" });
  await expect(path).toContainText("Through Fighter");
  await expect(path.getByRole("link", { name: "View all sources" })).toBeVisible();
  await expect(title).not.toContainText("Read record");
});

test("the starting slot stays while a choice pool and its unsupported branch can be removed", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1800, height: 1280 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7";
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await draw(page, "Natural Medicine", slot);
  await draw(page, "Herbalist Dedication", "Natural Medicine");
  await draw(page, "Dedication feats", "Herbalist Dedication");
  await draw(page, "Social Purview", "Dedication feats");
  await button("Fit View").click();
  await card(page, "Social Purview").click();
  await button("Select cards to remove").click();
  const panel = page.getByRole("region", { name: "Remove cards" });
  await expect(panel).toContainText("The starting card stays");
  const check = (name: string) =>
    page.getByRole("checkbox", { name: "Select " + name + " for removal" });
  await expect(check(slot)).toHaveCount(0);
  await check("Dedication feats").check();
  await expect(panel).toContainText("1 selected");
  await expect(panel).toContainText("Social Purview");
  await expect(panel).toContainText("Keeps Herbalist Dedication");
  await panel.getByRole("button", { name: "Remove 2" }).click();
  for (const name of ["Dedication feats", "Social Purview"])
    await expect(card(page, name)).toHaveCount(0);
  await expect(card(page, "Herbalist Dedication")).toBeVisible();
  await button("Undo graph change").click();
  for (const name of ["Dedication feats", "Social Purview"])
    await expect(card(page, name)).toBeVisible();
});

test("the reverse path protects Social Purview and removes the unsupported branch in one edit", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1700, height: 1100 });
  await openClass(page, "feats-srd:rNPeOwFZE5Ma18JJ", "graph");
  await draw(page, "Dedication feats", "Social Purview");
  await draw(page, "Herbalist Dedication", "Dedication feats");
  await draw(page, "Natural Medicine", "Herbalist Dedication");
  await page.getByRole("button", { name: "Fit View" }).click();
  await card(page, "Natural Medicine").click();
  await page.getByRole("button", { name: "Select cards to remove" }).click();
  await expect(
    page.getByRole("checkbox", { name: "Select Social Purview for removal" }),
  ).toHaveCount(0);
  await page
    .getByRole("checkbox", { name: "Select Dedication feats for removal" })
    .check();
  const panel = page.getByRole("region", { name: "Remove cards" });
  await expect(panel).toContainText("Keeps Social Purview");
  await panel.getByRole("button", { name: "Remove 3" }).click();
  const removed = ["Dedication feats", "Herbalist Dedication", "Natural Medicine"];
  for (const name of removed) await expect(card(page, name)).toHaveCount(0);
  await expect(card(page, "Social Purview")).toBeVisible();
  await page.getByRole("button", { name: "Undo graph change" }).click();
  for (const name of removed) await expect(card(page, name)).toBeVisible();
});

test("a prerequisite without an add button fits the checklist and restores from the rules", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  await draw(page, "Fast Recovery", "Fighter · General feat · Level 7");
  await draw(page, "Constitution +2", "Fast Recovery");
  const requirement = card(page, "Constitution +2");
  await page.getByRole("button", { name: "Fit View" }).click();
  await page.getByRole("button", { name: "Select cards to remove" }).click();
  const checkbox = page.getByRole("checkbox", {
    name: "Select Constitution +2 for removal",
  });
  await checkbox.check();
  expect(
    await checkbox.evaluate((e) => {
      const parent = e.closest(".progression-graph__node")!;
      const outer = parent.getBoundingClientRect();
      const text = parent
        .querySelector(".progression-graph__label")!
        .getBoundingClientRect();
      const check = e.getBoundingClientRect();
      return (
        check.left >= text.right &&
        check.right <= outer.right &&
        check.top >= outer.top &&
        check.bottom <= outer.bottom
      );
    }),
  ).toBe(true);
  const panel = page.getByRole("region", { name: "Remove cards" });
  await expect(panel).toContainText("Removes Constitution +2");
  await expect(panel).not.toContainText("Hides input");
  await panel.getByRole("button", { name: "Remove 1" }).click();
  await expect(requirement).toHaveCount(0);
  await card(page, "Fast Recovery").click();
  await inspector(page)
    .getByRole("button", { name: /Restore Constitution/ })
    .click();
  await expect(requirement).toBeVisible();
});

test("re-layout resumes direction checks for the entire visible stack before any card is selected", async ({
  page,
}) => {
  await page.setViewportSize({ width: 2037, height: 1477 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await button("Re-layout").click();
  await expect(button("Re-layout")).toBeEnabled();
  const choices = await openQuick(page, "Fighter · General feat · Level 7");
  await choices.getByRole("button", { name: /^Offers\b/ }).click();
  await button("Add 103 for Offers · Level 1").click();
  const stack = page.getByRole("group", { name: "Level 1 choices", exact: true });
  await expect(stackedCards(page, 1)).toHaveCount(103);
  await closeQuick(choices);
  await button("Fit View").click();
  await expect(stack).toBeInViewport({ ratio: 0.98 });
  await expect(button("Add connections for Fast Recovery")).toHaveAccessibleDescription(
    "Add upstream connections",
  );
  await expect(
    button("Add connections for Natural Medicine"),
  ).toHaveAccessibleDescription("Add upstream or downstream connections");
  await expect(stack.getByTitle("Check available connections")).toHaveCount(0);

  await button("Select cards to remove").click();
  await expect(stack.getByRole("checkbox")).toHaveCount(103);
  for (const name of [
    "Acrobatic Performer",
    "Incredible Initiative",
    "Weapon Proficiency",
  ]) {
    await stack
      .getByRole("checkbox", { name: "Select " + name + " for removal" })
      .check();
  }
  await expect(page.getByRole("region", { name: "Remove cards" })).toContainText(
    "3 selected",
  );
});

test("pans a full level of general feats and adds the prerequisite for Dubious Knowledge", async ({
  page,
}) => {
  const errors: Error[] = [];
  page.on("pageerror", (error) => errors.push(error));
  await page.setViewportSize({ width: 909, height: 1103 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7";
  const choices = await openQuick(page, slot);
  await choices.getByRole("button", { name: /^Offers\b/ }).click();
  const batches: string[][] = [];
  const rich: string[] = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/api/progression/graph-directions")) {
      batches.push(
        request.postDataJSON().visits.map((v: { record_key: string }) => v.record_key),
      );
    } else if (request.url().endsWith("/api/records/progression")) {
      rich.push(request.postDataJSON().record_key);
    }
  });
  await choices.getByRole("button", { name: "Add 103 for Offers · Level 1" }).click();
  await expect(stackedCards(page, 1)).toHaveCount(103);
  await closeQuick(choices);

  const stack = page.getByRole("group", { name: "Level 1 choices", exact: true });
  await expect(stack.locator("[data-direction-hint=up]")).toHaveCount(23);
  await expect(stack.locator("[data-direction-hint=down]")).toHaveCount(5);
  await expect(
    stack.getByRole("button", { name: "Add connections for Incredible Initiative" }),
  ).toHaveCount(0);
  expect(batches).toHaveLength(1);
  expect(new Set(batches[0]).size).toBe(24);
  expect(rich).toEqual([]);

  // Most of the viewport can be occupied by buttons. A drag over a
  // card must move the camera without activating the button on release.
  const feat = card(page, "Dubious Knowledge");
  await page.keyboard.press("Tab");
  await feat.focus();
  await expect(feat).toBeInViewport({ ratio: 0.98 });
  const drawing = page.locator(".progression-graph__viewport .x6-graph-svg-viewport");
  const start = (await drawing.getAttribute("transform"))!;
  const box = (await feat.boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + (x > 450 ? -70 : 70), y, { steps: 8 });
  await page.mouse.up();
  await expect(drawing).not.toHaveAttribute("transform", start);
  await expect(card(page, slot)).toHaveAttribute("aria-pressed", "true");
  await feat.click();
  await expect(feat).toHaveAttribute("aria-pressed", "true");

  const panel = await openQuick(page, "Dubious Knowledge");
  const requires = panel.getByRole("button", { name: /^Requires/ });
  await expect(requires).toBeVisible();
  if ((await requires.getAttribute("aria-expanded")) === "false")
    await requires.click();
  const name = "Trained in a skill used to Recall Knowledge";
  await panel.getByRole("button", { name, exact: true }).click();
  await expect(stackedCards(page, 1)).toHaveCount(102);
  await expect(panel).toContainText("Added " + name);
  await closeQuick(panel);
  await expect(feat).toBeInViewport({ ratio: 0.98 });
  await expect(card(page, name)).toBeInViewport({ ratio: 0.98 });
  const label = card(page, name).getByText(name, { exact: true });
  expect(await label.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(
    true,
  );
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(stackedCards(page, 1).and(feat)).toHaveCount(1);
  await expect(card(page, name)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("scheduled choices retain a member's prerequisites and extract it on drawing an input", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const pick = "Class feat · Level 8";
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await draw(page, pick);
  await card(page, pick).click();
  await openQuick(page, pick);
  await button("Add 14 for Offers · Level 8").click();
  await expect(button("Add 14 for Offers · Level 8")).toHaveCount(0);
  await button("Close connections").click();
  await expect(stackedCards(page, 8)).toHaveCount(14);
  await sharedLine(page, 8).press("Enter");
  const connections = page.getByRole("dialog", { name: "Connections from " + pick });
  await connections.getByRole("textbox").fill("Dueling Riposte");
  await connections
    .getByRole("button", { name: "Details for Dueling Riposte" })
    .click();
  await expect(
    page.getByRole("complementary", { name: "Selected graph connection" }),
  ).toContainText("Dueling Parry");
  await button("Back to graph entry").click();
  await expect(card(page, "Dueling Parry")).toHaveCount(0);
  await expect(sharedLine(page, 8)).toBeFocused();
  await button("Add connections for Dueling Riposte").click();
  const panel = page.getByRole("dialog", {
    name: "Add connections for Dueling Riposte",
  });
  await expect(
    panel.getByRole("heading", { name: "Requires", exact: true }),
  ).toBeVisible();
  await panel.getByRole("button", { name: /^Dueling Parry/ }).click();
  await expect(stackedCards(page, 8)).toHaveCount(13);
  await expect(card(page, "Dueling Parry")).toHaveCount(1);
  await expect(button("Dueling Parry is required by Dueling Riposte")).toHaveCount(1);
});

test("quick-add fetches later General feats without displacing the open level or exposing partial totals", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "General feat · Level 3";
  await draw(page, slot);
  const offsets: number[] = [];
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/progression/subject", async (route) => {
    const { read } = route.request().postDataJSON();
    if (read.kind === "choice_options" && read.offset > 0) {
      offsets.push(read.offset);
      await held;
    }
    await route.continue();
  });
  const panel = await openQuick(page, slot);
  const firstLevel = panel.getByRole("button", { name: /^Level 1\b/ });
  const first = panel.getByRole("button", { name: /^Acrobatic Performer/ });
  try {
    await expect(firstLevel).toBeVisible();
    await firstLevel.click();
    await expect(first).toBeVisible();
    await first.focus();
    await expect(first).toBeFocused();
    await expect(panel).not.toContainText(/72 loaded|Load more/);
    await expect(
      panel.getByRole("button", { name: /^Add \d+ for Offers/ }),
    ).toHaveCount(0);
    expect(offsets).toEqual([72]);
  } finally {
    release();
  }
  await expect(
    panel.getByRole("button", { name: "Add 184 for Offers", exact: true }),
  ).toBeVisible();
  expect(offsets).toEqual([72, 144]);
  await expect(firstLevel).toHaveAttribute("aria-expanded", "true");
  await expect(first).toBeFocused();
  await expect(
    panel.getByRole("button", { name: "Add 15 for Offers · Level 3" }),
  ).toBeVisible();
});

test("card chevrons follow available directions and rotate with the graph", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const plus = (name: string) =>
    page.getByRole("button", { name: "Add connections for " + name, exact: true });
  const fighter = plus("Fighter");
  await expect(fighter).toHaveAccessibleDescription("Add downstream connections");
  const spacing = await fighter.evaluate((button) => {
    const node = button.closest(".progression-graph__node")!.getBoundingClientRect();
    const arrow = button
      .querySelector("[data-direction-hint=down]")!
      .getBoundingClientRect();
    const plus = button.querySelector("svg > path")!.getBoundingClientRect();
    const scale = button.getBoundingClientRect().width / button.offsetWidth;
    return {
      inset: (node.right - arrow.right) / scale,
      gap: (arrow.left - plus.right) / scale,
    };
  });
  expect(spacing.inset).toBeGreaterThanOrEqual(6);
  expect(spacing.gap).toBeGreaterThanOrEqual(5);
  const slot = "General feat · Level 3";
  await draw(page, slot);
  await draw(page, "Alchemical Crafting", slot);
  const alchemy = plus("Alchemical Crafting");
  await expect(alchemy).toHaveAccessibleDescription("Add upstream connections");
  await expect(alchemy.locator("[data-direction-hint=up]")).toBeVisible();
  await expect(alchemy.locator("[data-direction-hint=down]")).toHaveCount(0);
  await page.getByRole("radio", { name: "Top down" }).locator("..").click();
  await expect(alchemy.locator("svg g")).toHaveAttribute("transform", /^rotate\(90/);
  await expect(fighter.locator("[data-direction-hint=down]")).toBeVisible();
  const menu = await openQuick(page, "Alchemical Crafting");
  await menu.getByRole("button", { name: "Add 1 for Requires" }).click();
  await expect(plus("Trained in Crafting")).toHaveAccessibleDescription(
    "Add upstream or downstream connections",
  );
});

test("shared line removal confirms beside its trigger and leaves the drawing in place", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "Class feat · Level 2";
  await draw(page, slot);
  const menu = await openQuick(page, slot);
  await menu.getByRole("button", { name: "Add 14 for Offers · Level 2" }).click();
  const stack = page.getByRole("group", { name: "Level 2 choices", exact: true });
  await expect(stackedCards(page, 2)).toHaveCount(14);
  await closeQuick(menu);
  const line = sharedLine(page, 2);
  await line.press("Enter");
  const remove = page.getByRole("button", {
    name: /^Remove connections from Class feat/,
  });
  const prompt = page.getByRole("alertdialog", { name: "Remove from graph" });
  const viewport = page.locator(".progression-graph__viewport");
  const before = await viewport.boundingBox();
  await remove.click();
  await expect(prompt).toBeInViewport({ ratio: 1 });
  await expect(prompt).toContainText("Dueling Parry");
  const anchor = (await remove.boundingBox())!;
  const box = (await prompt.boundingBox())!;
  expect(box.x).toBeLessThan(anchor.x + anchor.width);
  expect(box.x + box.width).toBeGreaterThan(anchor.x);
  expect(
    Math.max(box.y - anchor.y - anchor.height, anchor.y - box.y - box.height),
  ).toBeLessThan(36);
  expect(await viewport.boundingBox()).toEqual(before);
  await prompt.getByRole("button", { name: "Cancel" }).click();
  await expect(remove).toBeFocused();
  await expect(stack).toBeVisible();
  await remove.click();
  await expect(prompt).toBeVisible();
  await viewport.click({ position: { x: 12, y: 12 } });
  await expect(prompt).toHaveCount(0);
  await expect(stack).toBeVisible();
  await line.press("Enter");
  await remove.click();
  await prompt.getByRole("button", { name: "Remove 14" }).click();
  await expect(stack).toHaveCount(0);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(stack).toBeVisible();
});

test("fullscreen removal keeps the checklist above a usable graph", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1365, height: 1450 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "Class feat · Level 2";
  await draw(page, slot);
  await draw(page, "Dueling Parry", slot);
  await page.getByRole("button", { name: "Open fullscreen graph" }).click();
  const graph = page.locator(".progression-graph--fullscreen");
  const canvas = graph.locator(".progression-graph__canvas");
  const panel = graph.getByRole("region", { name: "Remove cards" });
  const cancel = panel.getByRole("button", { name: "Cancel" });
  const height = () => canvas.evaluate((node) => node.clientHeight);
  await expect(card(page, "Dueling Parry")).toBeVisible();
  const initial = await height();
  await graph.getByRole("button", { name: "Select cards to remove" }).click();
  await expect(cancel).toBeVisible();
  const checkLayout = async () => {
    const bar = (await panel.boundingBox())!;
    const button = (await cancel.boundingBox())!;
    const drawing = (await canvas.boundingBox())!;
    expect(button.y).toBeGreaterThanOrEqual(bar.y);
    expect(button.y + button.height).toBeLessThanOrEqual(bar.y + bar.height);
    expect(drawing.y).toBeCloseTo(bar.y + bar.height, 0);
  };
  await checkLayout();
  expect(await height()).toBeGreaterThan(initial * 0.85);
  const check = graph.getByRole("checkbox", {
    name: "Select Dueling Parry for removal",
  });
  await check.check();
  await expect(check).toBeFocused();
  await expect(panel).toContainText("1 selected");
  await page.setViewportSize({ width: 834, height: 1103 });
  await checkLayout();
  await expect(check).toBeChecked();
  await expect(check).toBeInViewport();
  await cancel.click();
  await expect(panel).toBeHidden();
  await expect(card(page, "Dueling Parry")).toBeVisible();
});

test("remove the remaining stack from its heading without losing the expanded path", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "Class feat · Level 2";
  await draw(page, slot);
  const menu = await openQuick(page, slot);
  await menu.getByRole("button", { name: "Add 14 for Offers · Level 2" }).click();
  await closeQuick(menu);
  const stack = page.getByRole("group", { name: "Level 2 choices", exact: true });
  await expect(
    stack.getByRole("button", { name: /^Remove 14 connections/ }),
  ).toBeVisible();
  const picker = await openQuick(page, "Dueling Parry");
  await picker.getByRole("button", { name: "Select multiple" }).click();
  const check = picker.getByRole("checkbox", { name: /^Dueling Riposte/ });
  await expect(check).toHaveAccessibleName(/Level 8.*Leads to 3 options/);
  await picker.getByRole("textbox").fill("leads to 3 options");
  await expect(check).toBeVisible();
  await closeQuick(picker);
  await draw(page, "Dueling Riposte", "Dueling Parry");
  const remove = stack.getByRole("button", { name: /^Remove 13 connections/ });
  await remove.focus();
  await expect(remove).toBeInViewport({ ratio: 0.99 });
  await remove.press("Enter");
  const prompt = page.getByRole("alertdialog", { name: "Remove from graph" });
  await expect(prompt).toContainText("13 connections");
  await expect(prompt).not.toContainText("Dueling Parry");
  await prompt.press("Escape");
  await expect(remove).toBeFocused();
  await remove.click();
  await prompt.getByRole("button", { name: "Remove 13" }).click();
  await expect(stack).toHaveCount(0);
  await expect(card(page, slot)).toBeFocused();
  await expect(
    page.getByRole("button", { name: "Dueling Parry is required by Dueling Riposte" }),
  ).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(stackedCards(page, 2)).toHaveCount(13);
  await expect(card(page, "Dueling Riposte")).toHaveCount(1);
});

test("Fighter stacked quick-add preserves inspection, extracts automatically and supports removal undo", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const pick = "Class feat · Level 2";
  await draw(page, pick);
  await card(page, pick).click();
  await openQuick(page, pick);
  await button("Add 14 for Offers · Level 2").click();
  await expect(button("Add 14 for Offers · Level 2")).toHaveCount(0);
  await button("Close connections").click();
  const parryAdd = button("Add connections for Dueling Parry");
  await parryAdd.press("Enter");
  const filter = page.getByRole("textbox", { name: "Filter connections" });
  await expect(filter).toBeFocused();
  await filter.fill("Dueling Riposte");
  const dialog = page.getByRole("dialog", {
    name: "Add connections for Dueling Parry",
  });
  const addition = dialog.getByRole("button", { name: /^Dueling Riposte/ });
  const metadata = addition.locator("small").first();
  const leads = addition.getByText("Leads to 3 options", { exact: true });
  await expect(leads).toBeVisible({ timeout: 15000 });
  await expect(metadata).toContainText("Level 8");
  const metaBox = (await metadata.boundingBox())!;
  expect((await leads.boundingBox())!.y).toBeGreaterThanOrEqual(
    metaBox.y + metaBox.height - 1,
  );
  await expect(addition).not.toContainText("Shows separately");
  const book = dialog.getByRole("link", { name: "Preview Dueling Riposte" });
  await book.press("Enter");
  const drawer = page.getByRole("dialog", {
    name: "Dueling Riposte reaction",
    exact: true,
  });
  await expect(drawer.locator('[data-inspector-row="record"]')).toContainText(
    "Dueling Parry",
  );
  await expect(drawer.locator(".action-cost__glyph")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(book).toBeFocused();
  await expect(filter).toHaveValue("Dueling Riposte");
  await expect(stackedCards(page, 2)).toHaveCount(14);
  await expect(card(page, pick)).toHaveAttribute("aria-pressed", "true");
  await filter.press("Escape");
  await expect(parryAdd).toBeFocused();
  await parryAdd.press("Space");
  await expect(filter).toHaveValue("Dueling Riposte");
  await addition.click();
  await expect(stackedCards(page, 2)).toHaveCount(13);
  await expect(filter).toHaveValue("Dueling Riposte");
  await closeQuick(dialog);
  await expect(card(page, pick)).toHaveAttribute("aria-pressed", "true");
  const parry = card(page, "Dueling Parry");
  await expect(stackedCards(page, 2).and(parry)).toHaveCount(0);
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
  await button("Close connections").click();
  const riposte = card(page, "Dueling Riposte");
  await riposte.press("Delete");
  const confirmation = page.getByRole("alertdialog");
  await expect(confirmation).toContainText("Reflecting Riposte");
  await expect(button("Cancel")).toBeFocused();
  await button("Cancel").press("Escape");
  await expect(confirmation).toHaveCount(0);
  await expect(riposte).toBeFocused();
  await riposte.press("Backspace");
  await confirmation.getByRole("button", { name: /^Remove [1-9]\d*$/ }).click();
  await expect(riposte).toHaveCount(0);
  await expect(reflecting).toHaveCount(0);
  await expect(card(page, pick)).toBeFocused();
  await expect(line).toHaveCount(0);
  await button("Undo graph change").click();
  await expect(line).toHaveCount(1);
  await expect(reflecting).toHaveCount(1);
  await expect(stackedCards(page, 2).and(parry)).toHaveCount(0);
});

test("removing a shared branch leaves both groups and the affected cards visible for confirmation", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1610, height: 960 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const fit = button("Fit View");
  for (const level of [2, 8]) {
    const slot = "Class feat · Level " + level;
    await draw(page, slot, "Fighter");
    await fit.click();
    await openQuick(page, slot);
    await button("Add 14 for Offers · Level " + level).click();
    await expect(stackedCards(page, level)).toHaveCount(14);
    await button("Close connections").click();
    await fit.click();
  }
  await draw(page, "Dueling Riposte", "Dueling Parry");
  await fit.click();
  await draw(page, "Reflecting Riposte", "Dueling Riposte");
  await fit.click();
  for (const level of [2, 8]) await expect(stackedCards(page, level)).toHaveCount(13);
  await card(page, "Dueling Riposte").press("Delete");
  const prompt = page.getByRole("alertdialog");
  await expect(prompt).not.toContainText("Returns to group");
  await expect(prompt).toContainText("Keeps Dueling Parry, Class feat · Level 8");
  await expect
    .poll(() =>
      prompt.evaluate((el) => {
        const rect = el.closest(".ant-popover")!.getBoundingClientRect();
        return [
          ...document.querySelectorAll(
            ".progression-graph__viewport .progression-graph__node",
          ),
        ]
          .filter((node) => {
            const card = node.getBoundingClientRect();
            return (
              card.left < rect.right &&
              card.right > rect.left &&
              card.top < rect.bottom &&
              card.bottom > rect.top
            );
          })
          .map((node) => node.textContent);
      }),
    )
    .toEqual([]);
  await button("Remove 4").click();
  await expect(stackedCards(page, 2)).toHaveCount(14);
  await expect(stackedCards(page, 8)).toHaveCount(13);
  await expect(card(page, "Dueling Riposte")).toHaveCount(0);
});

test("Fighter groups drawn options, extracts a branch and restores its exact selection", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const pick = "Class feat · Level 2";
  await draw(page, pick);
  await card(page, pick).click();
  const pool = await openQuick(page, pick);
  await pool.getByRole("button", { name: "Add 14 for Offers · Level 2" }).click();
  const members = page.getByRole("group", { name: "Level 2 choices", exact: true });
  const parry = card(page, "Dueling Parry");
  const riposte = card(page, "Dueling Riposte");
  await expect(stackedCards(page, 2)).toHaveCount(14);
  await closeQuick(pool);
  await expect(parry).toBeInViewport();
  const before = await parry.boundingBox();
  await members
    .getByRole("button", { name: "Add connections for Dueling Parry" })
    .click();
  const quick = page.getByRole("dialog", { name: "Add connections for Dueling Parry" });
  const entry = quick.getByRole("button", { name: /^Dueling Riposte/ });
  await expect(entry.locator("small").first()).toContainText("Level 8");
  await expect(entry.getByText("Leads to 3 options", { exact: true })).toBeVisible();
  await quick.getByRole("textbox").press("Escape");
  await expect(quick).toBeHidden();
  await expect(
    members.getByRole("button", { name: "Add connections for Dueling Parry" }),
  ).toBeFocused();
  await parry.click();
  await expect(members).toBeVisible();
  expect(await parry.boundingBox()).toEqual(before);
  await expect(inspector(page)).toContainText("Dueling Parry");
  await openQuick(page, "Dueling Parry");
  const search = quick.getByRole("textbox");
  await search.fill("Dueling Riposte");
  const option = quick.getByRole("button", { name: /^Dueling Riposte/ });
  await expect(option).toBeVisible();
  const position = await quick.boundingBox();
  await option.click();
  await expect(stackedCards(page, 2)).toHaveCount(13);
  await expect(parry).toHaveCount(1);
  await expect(riposte).toHaveCount(1);
  // The opener moved out of the stack with its card.
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("Dueling Riposte");
  await expect(quick).toContainText("Added Dueling Riposte");
  expect(await quick.boundingBox()).toMatchObject({ x: position!.x, y: position!.y });
  await search.press("Escape");
  await expect(
    page.getByRole("button", { name: "Add connections for Dueling Parry" }),
  ).toBeFocused();
  const connector = page.getByRole("button", {
    name: "Dueling Parry is required by Dueling Riposte",
    exact: true,
  });
  await expect(connector).toHaveCount(1);
  await riposte.press("Delete");
  await expect(stackedCards(page, 2).and(parry)).toHaveCount(1);
  await expect(parry).toHaveAttribute("aria-pressed", "true");
  await expect(connector).toHaveCount(0);
  await expect(riposte).toHaveCount(0);
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Undo graph change", exact: true }).click();
  await expect(stackedCards(page, 2)).toHaveCount(13);
  await expect(connector).toHaveCount(1);
  await riposte.click();
  await expect(riposte).toHaveAttribute("aria-pressed", "true");
  await draw(page, "Reflecting Riposte", "Dueling Riposte");
  await expect(card(page, "Reflecting Riposte")).toHaveCount(1);
  for (const input of ["Dueling Riposte", "Twin Riposte", "Mirror Shield"])
    await expect(card(page, input)).toHaveCount(1);
  await expect(stackedCards(page, 2)).toHaveCount(13);
});

test("large General feat stacks keep the last card reachable and undo as one change", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const slot = "General feat · Level 3";
  await draw(page, slot);
  const menu = await openQuick(page, slot);
  await menu.getByRole("button", { name: "Add 184 for Offers", exact: true }).click();
  const visible = page.locator(".progression-graph__choices [data-graph-node]");
  await expect(visible).toHaveCount(184);
  await closeQuick(menu);
  await visible.last().press("Enter");
  await expect(visible.last()).toBeInViewport({ ratio: 1 });
  await expect(visible.last()).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(visible).toHaveCount(0);
  await expect(card(page, slot)).toHaveCount(1);
});

test("incoming grant stacks keep the slot steady, filter exact connections and undo one stack cut", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1630, height: 1190 });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7",
    lore = "Additional Lore";
  await draw(page, lore, slot);
  const menu = await openQuick(page, lore);
  await menu.getByRole("button", { name: "Add 58 for Declared grants" }).click();
  const stack = page.getByRole("group", {
    name: "Declared grants · Level 1",
    exact: true,
  });
  const members = stack.locator("[data-graph-node]");
  const other = page.getByRole("group", { name: "Declared grants", exact: true });
  await expect(members).toHaveCount(43);
  await expect(other.locator("[data-graph-node]")).toHaveCount(7);
  await closeQuick(menu);
  await expect(card(page, slot)).toBeInViewport();
  const recipient = card(page, lore);
  const before = (await recipient.boundingBox())!;
  await draw(page, "Numb to Death", slot);
  await expect(card(page, "Numb to Death")).toBeInViewport();
  const after = (await recipient.boundingBox())!;
  expect(Math.abs(before.x - after.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(before.y - after.y)).toBeLessThanOrEqual(1);
  expect(after.height).toBeLessThan((await card(page, slot).boundingBox())!.height * 2);
  await page
    .getByRole("button", {
      name: "Declared grants · Level 1 · Additional Lore · 43 connections",
    })
    .press("Enter");
  const chooser = page.getByRole("dialog", { name: "Connections to Additional Lore" });
  const filter = chooser.getByRole("textbox");
  const remove = chooser.getByRole("button", { name: /^Remove connections from/ });
  await expect(remove).toBeVisible();
  await filter.fill("Athamaru");
  await expect(chooser.getByRole("button", { name: /^Details for/ })).toHaveCount(1);
  await expect(remove).toHaveCount(0);
  await filter.clear();
  await remove.click();
  const prompt = page.getByRole("alertdialog", { name: "Remove from graph" });
  await prompt.getByRole("button", { name: "Remove 43" }).click();
  await expect(stack).toHaveCount(0);
  await expect(other.locator("[data-graph-node]")).toHaveCount(7);
  for (const name of ["Jotunborn Lore", "Northridge Scholar", lore, "Numb to Death"])
    await expect(card(page, name)).toHaveCount(1);
  await page.getByRole("button", { name: "Undo graph change" }).click();
  await expect(members).toHaveCount(43);
});

async function openFighterStack(page: Page) {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await openClass(page, "classes:8zn3cD6GSmoo1LW4");
  await scheduled(page, "General", 7);
  await page.getByText("Graph", { exact: true }).click();
  const slot = "Fighter · General feat · Level 7";
  const choices = await openQuick(page, slot);
  await choices.getByRole("button", { name: /^Offers\b/ }).click();
  await choices.getByRole("button", { name: "Add 103 for Offers · Level 1" }).click();
  await expect(stackedCards(page, 1)).toHaveCount(103);
  await closeQuick(choices);
  return slot;
}

test("Find and the minimap navigate individual drawn cards without editing the stack", async ({
  page,
}) => {
  const slot = await openFighterStack(page);
  const canvas = page.locator(".progression-graph__viewport");
  const map = page.getByRole("group", { name: "Graph minimap" });
  const windowRect = map.locator(".progression-map__window");
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const previous = button("Previous view");
  const field = page.getByRole("textbox", { name: "Find drawn cards" });
  await expect(map).toBeVisible();
  await expect(previous).toBeDisabled();
  const before = await graphCamera(canvas);
  const initialWindow = await windowRect.boundingBox();
  await map.click({ position: { x: 147, y: 27 } });
  await expect.poll(() => graphCamera(canvas)).not.toEqual(before);
  expect((await graphCamera(canvas)).zoom).toBe(before.zoom);
  await expect.poll(() => windowRect.boundingBox()).not.toEqual(initialWindow);
  await previous.click();
  await expect.poll(() => graphCamera(canvas)).toEqual(before);
  await expect(previous).toBeDisabled();

  await map.press("ArrowDown");
  await expect.poll(async () => (await graphCamera(canvas)).y).toBeLessThan(before.y);
  const pan = await graphCamera(canvas);
  const win = (await windowRect.boundingBox())!;
  const x = win.x + win.width / 2,
    y = win.y + win.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 215, y + 23, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => graphCamera(canvas)).not.toEqual(pan);
  await previous.click();
  await expect.poll(() => graphCamera(canvas)).toEqual(pan);
  await previous.click();
  await expect.poll(() => graphCamera(canvas)).toEqual(before);
  await expect(previous).toBeDisabled();

  const feat = card(page, "Dubious Knowledge");
  await button("Find in graph").click();
  await expect(map).toBeHidden();
  await field.fill("not drawn anywhere");
  await expect(page.getByText("No matching cards on this graph")).toBeVisible();
  await field.fill("duBIous");
  await expect(feat).toHaveAttribute("data-find-match", "");
  await expect(feat).toBeInViewport({ ratio: 0.99 });
  await expect(card(page, slot)).toHaveAttribute("aria-pressed", "true");
  await field.press("Escape");
  await expect(button("Find in graph")).toBeFocused();
  await expect.poll(() => graphCamera(canvas)).toEqual(before);
  await expect(previous).toBeDisabled();

  await card(page, slot).focus();
  const beforeShortcut = await graphCamera(canvas);
  await page.keyboard.press("/");
  await field.fill("Dubious Knowledge");
  await field.press("Enter");
  await expect(feat).toBeFocused();
  await expect(feat).toHaveAttribute("aria-pressed", "true");
  await expect(feat).not.toHaveAttribute("data-find-match", "");
  await previous.click();
  await expect.poll(() => graphCamera(canvas)).toEqual(beforeShortcut);
  await expect(feat).toHaveAttribute("aria-pressed", "true");
  await expect(previous).toBeDisabled();
  await button("Focus selected").click();
  await expect(feat).toBeInViewport({ ratio: 0.99 });
  await feat.press("ArrowLeft");
  await expect(card(page, "Dirty Trick")).toBeFocused();
  await expect(feat).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("]");
  await expect(feat).toBeFocused();
  await feat.press("Tab");
  await expect(button("Add connections for Dubious Knowledge")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await feat.press("a");
  const panel = page.getByRole("dialog", {
    name: "Add connections for Dubious Knowledge",
  });
  await expect(panel).toBeVisible();
  await expect(map).toBeHidden();
  await closeQuick(panel);
  await expect(map).toBeVisible();

  await button("Undo graph change").click();
  await expect(stackedCards(page, 1)).toHaveCount(0);
  await expect(previous).toBeDisabled();
});

test("interrupting Find and removing a distant card keep keyboard focus visible", async ({
  page,
}) => {
  const slot = await openFighterStack(page);
  const button = (name: string) => page.getByRole("button", { name, exact: true });
  const field = page.getByRole("textbox", { name: "Find drawn cards" });
  const feat = card(page, "Dubious Knowledge");
  const canvas = page.locator(".progression-graph__viewport");
  await button("Find in graph").click();
  await field.fill("Dubious Knowledge");
  await feat.hover();
  const preview = await graphCamera(canvas);
  await page.mouse.wheel(0, 61);
  await expect(field).toBeHidden();
  await expect(button("Find in graph")).toBeFocused();
  await expect
    .poll(() => graphCamera(canvas))
    .toEqual({ ...preview, y: preview.y - 61 });
  await feat.press("Shift+F10");
  const remove = page.getByRole("menuitem", { name: "Remove from graph" });
  await expect(remove).toBeFocused();
  await remove.press("Enter");
  await expect(feat).toHaveCount(0);
  await expect(card(page, slot)).toBeFocused();
  await expect(card(page, slot)).toBeInViewport({ ratio: 0.97 });
  await button("Undo graph change").click();
  await expect(stackedCards(page, 1)).toHaveCount(103);
});

test("keeps a scheduled slot active through its heading, actions, and compact navigation", async ({
  page,
}) => {
  await openClass(page, "classes:8zn3cD6GSmoo1LW4", "graph");
  const choices = await openQuick(page, "Fighter");
  await choices.getByRole("button", { name: "Add 5 for General feat slots" }).click();
  await closeQuick(choices);
  const slot = "General feat · Level 7";
  const target = card(page, slot);
  const heading = page
    .locator(".progression-graph__schedule-heading")
    .getByRole("button");
  await page.getByRole("button", { name: "Find in graph" }).click();
  const field = page.getByRole("textbox", { name: "Find drawn cards" });
  await field.fill(slot);
  await field.press("Enter");
  await expect(target).toBeFocused();
  await target.press("Shift+Tab");
  await expect(heading).toBeFocused();
  await page.setViewportSize({ width: 390, height: 720 });
  await heading.press("Tab");
  await expect(target).toBeFocused();
  await target.press("Tab");
  await expect(
    page.getByRole("button", { name: "Add connections for " + slot }),
  ).toBeFocused();
  const more = page.getByRole("button", { name: "Graph navigation", exact: true });
  await more.click();
  await page.getByRole("menuitem", { name: "Show minimap" }).click();
  const map = page.getByRole("group", { name: "Graph minimap" });
  await expect(map).toBeVisible();
  await target.press("m");
  await expect(map).toBeHidden();
  await more.press("Enter");
  await page.getByRole("menuitem", { name: "Find in graph" }).click();
  await field.fill(slot);
  await field.press("Escape");
  await expect(more).toBeFocused();
  const sibling = card(page, "General feat · Level 11");
  await sibling.focus();
  await expect(target).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Open fullscreen graph" }).click();
  await expect(sibling).toHaveAttribute("tabindex", "0");
  await expect(target).toHaveAttribute("tabindex", "-1");
  await target.press("Shift+F10");
  const remove = page.getByRole("menuitem", { name: "Remove from graph" });
  await expect(remove).toBeFocused();
  await remove.press("Escape");
  await expect(target).toBeFocused();
  await expect(page.getByRole("dialog", { name: "Progression graph" })).toBeVisible();
});

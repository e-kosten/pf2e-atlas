import { expect, test } from "@playwright/test";
import { readUrl } from "./readingUrl";

test("card 18 reads inline and its references and copied section still reach their own destinations", async ({
  page,
}) => {
  const path = "/records/criticaldeck:Toz2ZIpy7N4pDmyi";
  await page.goto(path);
  await expect(
    page.getByRole("heading", { name: "Critical Fumble Deck #18", exact: true }),
  ).toHaveCount(1);
  for (const name of [
    "Overextended",
    "Aching Back",
    "Upset Stomach",
    "Critical Backlash",
  ]) {
    await expect(page.getByRole("heading", { name, exact: true })).toBeVisible();
  }
  const outcome = page
    .getByRole("navigation", { name: "On this page" })
    .getByRole("link", { name: "Aching Back" });
  const section = new URL((await outcome.getAttribute("href"))!, page.url());
  expect(readUrl(section).embedded_path).toEqual([
    { collection: "/pages", identity: { Stable: "rZHd27zct5D3dN6w" } },
  ]);
  await outcome.focus();
  await outcome.press("Enter");
  await expect(page.getByRole("heading", { name: "Aching Back" })).toBeFocused();
  expect(new URL(page.url()).pathname).toBe(path);
  expect(readUrl(new URL(page.url())).embedded_path).toHaveLength(0);
  const condition = page.getByRole("link", { name: "Fatigued", exact: true });
  await condition.click();
  await expect(
    page.getByRole("dialog", { name: "Fatigued", exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(condition).toBeFocused();
  await page.goto(section.href);
  await expect(page.getByRole("heading", { name: "Aching Back" })).toBeFocused();
});

test("the journal contents keeps ancestry dividers and GM Screen section pages in authored order", async ({
  page,
}) => {
  await page.goto("/records/journals:45SK8rdbbxvEHfMn");
  const contents = page.getByRole("region", { name: "Journal contents" });
  await expect(contents.getByRole("heading")).toHaveText([
    "Contents",
    "Common",
    "Uncommon",
    "Rare",
  ]);
  await expect(contents.getByRole("link", { name: "Common", exact: true })).toHaveCount(
    0,
  );
  await contents.getByRole("textbox", { name: "Find a page" }).fill("Dwarf");
  await expect(contents.getByRole("heading")).toHaveText(["Contents", "Common"]);
  const dwarf = contents.getByRole("link", { name: "Dwarf", exact: true });
  await dwarf.click();
  await expect(page.getByRole("dialog", { name: "Dwarf", exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dwarf).toBeFocused();
  await expect(contents.getByRole("textbox", { name: "Find a page" })).toHaveValue(
    "Dwarf",
  );

  await page.goto("/records/journals:S55aqwWIzpQRFhcq");
  await expect(contents.getByRole("heading")).toHaveText([
    "Contents",
    "Playing the Game",
    "Running the Game",
    "Subsystems and Variant Rules",
  ]);
  await expect(contents.getByRole("link").nth(0)).toHaveText("GM Screen");
  await expect(contents.getByRole("link").nth(1)).toHaveText("Player Screen");
  await contents.getByRole("textbox", { name: "Find a page" }).fill("Simple DCs");
  await expect(contents.getByRole("link")).toHaveText([
    "Running the Game",
    "Simple DCs",
  ]);
  await contents
    .getByRole("heading", { name: "Running the Game" })
    .getByRole("link")
    .click();
  await expect(
    page.getByRole("dialog", { name: "Running the Game", exact: true }),
  ).toContainText("Pathfinder GM Core");
});

test("archetype tags read inline and siblings open in the current reader", async ({
  page,
}) => {
  const journal = "/records/journals:vx5FGEG34AxI2dow";
  await page.goto(journal);
  const contents = page.getByRole("region", { name: "Journal contents" });
  const alterEgo = contents.getByRole("link", { name: "Alter Ego", exact: true });
  const address = await alterEgo.getAttribute("href");
  expect(address).toBeTruthy();
  await page.goto(address!);
  await expect(
    page.getByRole("heading", { name: "Alter Ego", exact: true }),
  ).toBeVisible();

  const tags = page.locator(".prepared-content ul[data-atlas-rule-tags]");
  await expect(tags.first()).toHaveText("Uncommon");
  await expect(tags.first()).toHaveCSS("list-style-type", "none");
  await expect(tags.filter({ hasText: /^archetypeskill$/ }).first()).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Change of Face", exact: true }),
  ).not.toHaveCount(0);
  await expect(page.getByText("Prerequisites", { exact: true }).first()).toBeVisible();
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: (url: string) => {
          document.documentElement.dataset.copiedJournalUrl = url;
          return Promise.resolve();
        },
      },
    });
  });
  await page.getByRole("button", { name: "Copy page link" }).click();
  const documentElement = page.locator("html");
  await expect(documentElement).toHaveAttribute("data-copied-journal-url", /\?at=/);
  const copied = new URL(
    (await documentElement.getAttribute("data-copied-journal-url"))!,
  );
  expect(copied.pathname).toBe(journal);
  expect(readUrl(copied).embedded_path).toEqual([
    { collection: "/pages", identity: { Stable: "HZHzpATOyhTjUDrR" } },
  ]);
  const archetype = tags
    .filter({ hasText: /^archetypeskill$/ })
    .first()
    .getByRole("link", { name: "archetype", exact: true });
  await archetype.click();
  await expect(
    page.getByRole("dialog", { name: "Archetype", exact: true }),
  ).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(
    page.getByRole("dialog", { name: "Archetype", exact: true }),
  ).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Add journal to list" })).toBeVisible();

  await page.getByRole("button", { name: "Contents", exact: true }).click();
  await expect(
    contents.getByRole("link", { name: "Alter Ego", exact: true }),
  ).toHaveAttribute("aria-current", "page");
  await contents.getByRole("textbox", { name: "Find a page" }).fill("Medic");
  await contents.getByRole("link", { name: "Medic", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Medic", exact: true })).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Medic", exact: true })).toHaveCount(0);
  await expect(
    contents.getByRole("link", { name: "Medic", exact: true }),
  ).toHaveAttribute("aria-current", "page");
  await expect(contents.getByRole("textbox", { name: "Find a page" })).toHaveValue(
    "Medic",
  );
  await page.goBack();
  await expect(
    page.getByRole("heading", { name: "Alter Ego", exact: true }),
  ).toBeVisible();
});

test("a slow sibling keeps the matched page and its contents visible in Search", async ({
  page,
}) => {
  await page.goto("/search?q=alter%20ego");
  await page.getByRole("link", { name: "Archetypes › Alter Ego", exact: true }).click();
  const reader = page.getByRole("region", { name: "Record preview" });
  const alterEgo = reader.getByRole("heading", { name: "Alter Ego", exact: true });
  await expect(alterEgo).toBeVisible();
  await reader.getByRole("button", { name: "Contents", exact: true }).click();
  const filter = page.getByRole("textbox", { name: "Find a page" });
  await filter.fill("Medic");
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route("**/api/records/detail", async (route) => {
    if (route.request().postData()?.includes("XWkyCVISmVtJ0ZY3")) await held;
    await route.continue();
  });
  try {
    await page.getByRole("link", { name: "Medic", exact: true }).click();
    await expect(reader.getByLabel("Updating record")).toBeVisible();
    await expect(alterEgo).toBeVisible();
    await expect(filter).toHaveValue("Medic");
    await expect(
      reader.getByRole("heading", { name: "Medic", exact: true }),
    ).toHaveCount(0);
  } finally {
    release();
  }
  await expect(
    reader.getByRole("heading", { name: "Medic", exact: true }),
  ).toBeVisible();
  await expect(filter).toHaveValue("Medic");
});

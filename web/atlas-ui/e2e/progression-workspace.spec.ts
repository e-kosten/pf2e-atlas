import { expect, test } from "@playwright/test";
import { decodeFilterUrl } from "../src/shared/filters/filterUrl";

test("opens short browse directories in one step", async ({ page }) => {
  await page.goto("/characters/progression");
  const results = page.getByRole("list", { name: "Progression subjects" });
  const more = page.getByRole("button", { name: "More results" });

  await expect(
    page.getByRole("button", { name: "Skills", exact: true }),
  ).toHaveAttribute("aria-pressed", "true");
  await expect(
    results.getByRole("link", { name: "Legendary in Thievery" }),
  ).toBeVisible();
  await expect(more).toHaveCount(0);

  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await expect(
    results.getByRole("link", { name: "Fighter", exact: true }),
  ).toBeVisible();
  await expect(more).toHaveCount(0);
  await expect(results.getByText(/^Class ·/)).toHaveCount(0);

  await page.getByRole("button", { name: "Companions", exact: true }).click();
  await expect(
    results.getByRole("link", { name: "A familiar", exact: true }),
  ).toBeVisible();
  await expect(results.getByText("Companion requirement", { exact: true })).toHaveCount(
    0,
  );
  await expect(more).toHaveCount(0);
});

test("finds a skill rank directly and preserves the finder and the subject link", async ({
  page,
}) => {
  await page.goto("/characters");
  const characters = page.getByRole("button", { name: "Characters", exact: true });
  await characters.click();
  await page
    .getByRole("menu", { name: "Characters" })
    .getByRole("link", { name: "Progression" })
    .click();
  const input = page.getByRole("textbox", { name: "Find a progression subject" });
  await input.fill("Medicine");
  const medicine = page
    .getByRole("listitem")
    .filter({ has: page.getByText("Medicine", { exact: true }) });
  await medicine.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
  const subject = page.getByRole("heading", {
    name: "Expert in Medicine",
    exact: true,
  });
  await expect(subject).toBeFocused();
  await expect(page).toHaveURL(/\/characters\/progression\?requirement=/);
  const direct = page.url();
  await page.getByRole("button", { name: "Back to results" }).click();
  const finder = page.getByRole("region", { name: "Find a progression subject" });
  await expect(finder.getByRole("textbox")).toHaveValue("Medicine");
  await page.keyboard.press("Escape");
  await expect(subject).toBeVisible();
  await page.reload();
  await expect(subject).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  await expect(
    page.locator(".progression-graph__viewport").getByRole("button", {
      name: "Expert in Medicine",
      exact: true,
    }),
  ).toBeVisible();
  await expect(page).toHaveURL(/view=graph/);
  await page.goto(direct);
  await expect(page.getByRole("region", { name: "Available through" })).toBeVisible();
  const find = page.getByRole("button", { name: "Find subject", exact: true });
  await find.click();
  await expect(input).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(find).toBeFocused();
});

test("distinguishes a spell and its qualified requirement in search", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Dispel Magic");
  const results = page.getByRole("list", { name: "Progression subjects" });
  await expect(
    results.getByRole("link", { name: "Dispel Magic", exact: true }),
  ).toHaveAttribute("href", /[?&]record=/);
  const requirement = results.getByRole("link", {
    name: "Dispel Magic in your spell repertoire",
    exact: true,
  });
  await expect(requirement).toHaveAttribute("href", /[?&]requirement=/);
  await requirement.click();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeVisible();
  await expect(
    page
      .getByRole("region", { name: "Referenced records" })
      .getByRole("link", { name: "Dispel Magic", exact: true }),
  ).toBeVisible();
  await page
    .locator(".progression-page__subject")
    .getByRole("link", { name: "Read record", exact: true })
    .click();
  await expect(page.getByRole("dialog", { name: "Dispel Magic" })).toBeVisible();
});

test("Back restores the finder visit and the exact result that opened a subject", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  const finder = page.getByRole("textbox", { name: "Find a progression subject" });
  const results = page.getByRole("list", { name: "Progression subjects" });
  await finder.fill("Dispel Magic");
  const requirement = results.getByRole("link", {
    name: "Dispel Magic in your spell repertoire",
  });
  await requirement.click();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeFocused();
  await page.getByRole("button", { name: "Back to results" }).click();
  await finder.fill("Expert Medicine");
  await results.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Expert in Medicine" })).toBeFocused();
  await page.goBack();
  await expect(
    page.getByRole("heading", { name: "Dispel Magic in your spell repertoire" }),
  ).toBeVisible();
  await page.goBack();
  await expect(finder).toHaveValue("Dispel Magic");
  await expect(requirement).toBeFocused();
});

test("keeps a typed graph visible until a new starting subject is ready", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page
    .getByRole("textbox", { name: "Find a progression subject" })
    .fill("Medic Dedication");
  await page
    .getByRole("list", { name: "Progression subjects" })
    .getByRole("link", { name: "Medic Dedication", exact: true })
    .click();
  await page
    .getByRole("link", { name: "Trained in Medicine", exact: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { name: "Trained in Medicine" }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const graph = page.locator(".progression-graph__viewport");
  await expect(
    graph.getByRole("button", { name: "Trained in Medicine", exact: true }),
  ).toBeVisible();

  const request = Promise.withResolvers<void>();
  const release = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const body = route.request().postDataJSON();
    if (body.read.kind === "overview" && body.key.includes('"minimum":"expert"')) {
      request.resolve();
      await release.promise;
    }
    await route.continue();
  });
  try {
    await page.getByRole("button", { name: "Back to results", exact: true }).click();
    const dialog = page.getByRole("region", { name: "Find a progression subject" });
    await dialog.getByRole("textbox").fill("expert medicine");
    await dialog.getByRole("link", { name: "Expert in Medicine", exact: true }).click();
    await request.promise;
    await expect(
      graph.getByRole("button", { name: "Trained in Medicine", exact: true }),
    ).toBeVisible();
  } finally {
    release.resolve();
  }
  await expect(
    page.getByRole("heading", { name: "Expert in Medicine", exact: true, level: 2 }),
  ).toBeVisible();
  await expect(
    graph.getByRole("button", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
  await page.route("**/api/progression/subject", async (route) => {
    const body = route.request().postDataJSON();
    if (body.read.kind !== "overview" || !body.key.includes('"minimum":"master"'))
      return route.fallback();
    await route.fulfill({
      status: 400,
      json: { code: "invalid_request", message: "Subject could not load." },
    });
  });
  await page.getByRole("button", { name: "Back to results", exact: true }).click();
  const dialog = page.getByRole("region", { name: "Find a progression subject" });
  await dialog.getByRole("textbox").fill("master medicine");
  await dialog.getByRole("link", { name: "Master in Medicine", exact: true }).click();
  await expect(
    page
      .getByRole("alert")
      .getByText("Could not open Master in Medicine.", { exact: false }),
  ).toBeVisible();
  await expect(
    graph.getByRole("button", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
});

for (const { query, root, target } of [
  { query: "Medic Dedication", root: "Medic Dedication", target: "Battle Medicine" },
  { query: "Trained Medicine", root: "Trained in Medicine", target: "Battle Medicine" },
]) {
  test(`restores the standalone graph and finder after following from ${root}`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto("/characters/progression");
    const finder = page.getByRole("textbox", { name: "Find a progression subject" });
    await finder.fill(query);
    await page
      .getByRole("list", { name: "Progression subjects" })
      .getByRole("link", { name: root, exact: true })
      .click();
    await page.getByText("Graph", { exact: true }).click();
    const entry = page.getByRole("complementary", { name: "Selected graph entry" });
    await expect(entry.getByRole("heading", { name: root, exact: true })).toBeVisible();
    const follow = entry.getByRole("button", {
      name: `Follow ${target} in graph`,
      exact: true,
    });
    const show = entry.getByRole("button", {
      name: `Show ${target} in graph`,
      exact: true,
    });
    await expect(follow.or(show)).toBeVisible();
    if (await show.isVisible()) await show.press("Enter");

    const address = page.url();
    await follow.press("Enter");
    const destination = entry.getByRole("heading", { name: target, exact: true });
    await expect(destination).toBeFocused();
    await expect(page).toHaveURL(address);
    await page.goBack();
    await expect(follow).toBeFocused();
    await page.goForward();
    await expect(destination).toBeVisible();
    await page.getByRole("button", { name: "Back to results", exact: true }).click();
    await expect(finder).toHaveValue(query);
    await page.keyboard.press("Escape");
    await expect(destination).toBeVisible();
  });
}

test("browses exact heritage choices and opens the same relationship in both directions", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Ancestries", exact: true }).click();
  const common = page.getByRole("list", { name: "Common", exact: true });
  await common.getByRole("link", { name: "Dwarf", exact: true }).click();
  const heritage = page.getByRole("link", {
    name: "Ancient-Blooded Dwarf",
    exact: true,
  });
  await expect(page.getByRole("heading", { name: "Heritage choices" })).toBeVisible();
  await heritage.click();
  await expect(page.getByRole("heading", { name: "Heritage of" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Dwarf", exact: true })).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Call on Ancient Blood", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
  const inspector = page.getByRole("complementary", { name: "Selected graph entry" });
  await expect(inspector.getByText("Dwarf", { exact: true })).toBeVisible();
});

test("links class advancement choices to the matching feat search", async ({
  page,
}) => {
  await page.goto("/characters/progression");
  await page.getByRole("button", { name: "Classes", exact: true }).click();
  await page.getByRole("link", { name: "Fighter", exact: true }).click();
  const table = page.getByRole("table", { name: "Advancement by level" });
  const secondLevel = table.getByRole("row").filter({
    has: page.getByRole("rowheader", { name: "2", exact: true }),
  });
  await secondLevel.getByRole("link", { name: "Class feat", exact: true }).click();
  await expect(page).toHaveURL(/\/search\?/);
  const filter = decodeFilterUrl(new URL(page.url()).searchParams.get("filter")!);
  expect(filter).toMatchObject({
    kind: "all_of",
    children: expect.arrayContaining([
      expect.objectContaining({
        kind: "compare",
        field: "kind",
        op: "eq",
        value: "class_feat",
      }),
      expect.objectContaining({
        kind: "set_match",
        field: "traits",
        op: "includes_any",
        values: ["fighter"],
      }),
      expect.objectContaining({
        kind: "set_match",
        field: "traits",
        op: "excludes_any",
        values: ["archetype"],
      }),
      expect.objectContaining({ kind: "compare", field: "level", op: "lte", value: 2 }),
    ]),
  });
});

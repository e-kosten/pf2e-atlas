import { expect, test } from "@playwright/test";

test("opens short browse directories in one step", async ({ page }) => {
  await page.goto("/characters/progression");
  const results = page.getByRole("list", { name: "Progression subjects" });
  const more = page.getByRole("button", { name: "More results" });

  await page.getByRole("button", { name: "Skills", exact: true }).click();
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
  await expect(subject).toBeVisible();
  await expect(page).toHaveURL(/\/characters\/progression\?requirement=/);
  const direct = page.url();
  await page.getByRole("button", { name: "Change subject" }).click();
  const finder = page.getByRole("dialog", { name: "Change subject" });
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
  await page.getByRole("link", { name: "Read record", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Dispel Magic" })).toBeVisible();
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
    .getByRole("link", { name: /Explore from trained in Medicine/i })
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
    await page.getByRole("button", { name: "Change subject", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Change subject" });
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
    page.getByRole("heading", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
  await page.getByText("Graph", { exact: true }).click();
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
  await page.getByRole("button", { name: "Change subject", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Change subject" });
  await dialog.getByRole("textbox").fill("master medicine");
  await dialog.getByRole("link", { name: "Master in Medicine", exact: true }).click();
  await expect(
    page.getByRole("alert").getByText("Unable to load progression"),
  ).toBeVisible();
  await expect(
    graph.getByRole("button", { name: "Expert in Medicine", exact: true }),
  ).toBeVisible();
});

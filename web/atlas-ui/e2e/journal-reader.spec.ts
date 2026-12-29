import { addReviewedRecord } from "./reviewedAddition";
import { expect, test } from "@playwright/test";
import { readUrl } from "./readingUrl";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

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

test("opens the GM and Player screens over the selected Search result", async ({
  page,
}) => {
  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: ["all_spells"] });
  await page.goto(`/search?q=fire&filter=${encodeURIComponent(filter)}`);
  const results = page.getByRole("region", { name: "Search results" });
  const selected = results.locator("[data-record-key]").first();
  await selected.click();
  await expect(selected).toHaveAttribute("aria-current", "true");
  const origin = page.url();
  const scroll = results.locator(".reference-results__scroll");
  const scrollTop = () => scroll.evaluate((element) => element.scrollTop);
  await scroll.evaluate((element) => (element.scrollTop = 240));
  const position = await scrollTop();

  const trigger = page.getByRole("button", { name: "Reference", exact: true });
  const menu = page.getByRole("menu", { name: "Reference", exact: true });
  await trigger.press("Enter");
  await expect(menu.getByRole("link")).toHaveText([
    "GM Screen",
    "Player Screen",
    "Ancestries",
    "Classes",
    "Archetypes",
  ]);
  await expect(menu.getByText("At the table", { exact: true })).toBeVisible();
  await expect(menu.getByText("Character options", { exact: true })).toBeVisible();

  for (const [name, linkLabel] of [
    ["GM Screen", "DCs by Level"],
    ["Player Screen", "Skill Actions"],
  ]) {
    const shortcut = menu.getByRole("link", { name, exact: true });
    const href = (await shortcut.getAttribute("href"))!;
    if (name === "GM Screen") {
      // Ant manages focus on the item while the anchor exposes a native href.
      const item = menu.getByRole("menuitem", { name, exact: true });
      await expect(item).toBeFocused();
      await page.keyboard.press("Enter");
    } else {
      await shortcut.click();
    }
    const drawer = page.getByRole("dialog", { name, exact: true });
    await expect(drawer).toBeVisible();
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    const fullPage = drawer.getByRole("link", { name: "Open reference full page" });
    const initialAddress = readUrl(new URL(href, origin));
    expect(
      readUrl(new URL((await fullPage.getAttribute("href"))!, origin)),
    ).toMatchObject({
      record_key: initialAddress.record_key,
      embedded_path: initialAddress.embedded_path,
    });

    const usefulLink = drawer.getByRole("link", { name: linkLabel, exact: true });
    await expect(usefulLink).toBeVisible();
    if (name === "GM Screen") {
      await usefulLink.click();
      const nested = page.getByRole("dialog", { name: linkLabel, exact: true });
      await expect(nested).toBeVisible();
      await expect(page.getByRole("dialog")).toHaveCount(1);
      await nested.getByRole("button", { name: "Back", exact: true }).click();
      await expect(drawer).toBeVisible();
    }
    await drawer.getByRole("button", { name: "Close reference preview" }).click();
    await expect(drawer).toBeHidden();
    await expect(trigger).toBeFocused();
    await expect(page).toHaveURL(origin);
    await expect(selected).toHaveAttribute("aria-current", "true");
    expect(await scrollTop()).toBe(position);
    await trigger.click();
  }

  const nativeLink = menu.getByRole("link", { name: "Player Screen", exact: true });
  const href = (await nativeLink.getAttribute("href"))!;
  const [nativePage] = await Promise.all([
    page.context().waitForEvent("page"),
    nativeLink.click({
      modifiers: [process.platform === "darwin" ? "Meta" : "Control"],
    }),
  ]);
  try {
    await expect(nativePage).toHaveURL(new URL(href, origin).href);
    await expect(
      nativePage.getByRole("heading", { name: "Player Screen", exact: true }),
    ).toBeVisible();
    await expect(page).toHaveURL(origin);
    await expect(page.getByRole("dialog")).toHaveCount(0);
  } finally {
    await nativePage.close();
  }
});

test("opens character options as full pages and returns to the Search selection with Back", async ({
  page,
}) => {
  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: ["all_spells"] });
  await page.goto(`/search?q=fire&filter=${encodeURIComponent(filter)}`);
  const results = page.getByRole("region", { name: "Search results" });
  const selected = results.locator("[data-record-key]").first();
  await selected.click();
  await expect(selected).toHaveAttribute("aria-current", "true");
  const origin = page.url();
  const scroll = results.locator(".reference-results__scroll");
  const scrollTop = () => scroll.evaluate((element) => element.scrollTop);
  await scroll.evaluate((element) => (element.scrollTop = 240));
  const position = await scrollTop();
  expect(position).toBeGreaterThan(0);

  const trigger = page.getByRole("button", { name: "Reference", exact: true });
  const menu = page.getByRole("menu", { name: "Reference", exact: true });
  const main = page.getByRole("main");
  for (const [name, linkLabel] of [
    ["Ancestries", "Dwarf"],
    ["Classes", "Champion"],
    ["Archetypes", "Rules"],
  ]) {
    await trigger.click();
    const shortcut = menu.getByRole("link", { name, exact: true });
    const destination = new URL((await shortcut.getAttribute("href"))!, origin);
    expect(readUrl(destination).embedded_path).toHaveLength(0);
    if (name === "Classes") {
      await menu.getByRole("menuitem", { name, exact: true }).press("Enter");
    } else {
      await shortcut.click();
    }
    await expect(page).toHaveURL(destination.href);
    await expect(menu).toBeHidden();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(
      main.getByRole("heading", { name, exact: true, level: 2 }),
    ).toBeVisible();
    if (name === "Classes") {
      await trigger.press("Enter");
      await menu.getByRole("menuitem", { name, exact: true }).press("Enter");
      await expect(menu).toBeHidden();
      await expect(trigger).toBeFocused();
      await main.getByRole("textbox", { name: "Find a page" }).fill("Champion");
    }
    await expect(
      main.getByRole("link", { name: linkLabel, exact: true }).first(),
    ).toBeVisible();
    await page.goBack();
    await expect(page).toHaveURL(origin);
    await expect(selected).toHaveAttribute("aria-current", "true");
    await expect.poll(scrollTop).toBe(position);
  }
});

test("cancels a pending screen and reports absent references in the destination reader", async ({
  page,
}) => {
  await page.goto("/lists");
  const origin = page.url();
  const trigger = page.getByRole("button", { name: "Reference", exact: true });
  const menu = page.getByRole("menu", { name: "Reference", exact: true });
  const drawer = page.getByRole("dialog");
  const held = Promise.withResolvers<void>();
  const requested = Promise.withResolvers<void>();
  await page.route("**/api/records/detail", async (route) => {
    const { record_key, embedded_path } = route.request().postDataJSON();
    if (record_key === "journals:kzxu2dI7tFxv6Ix6") {
      await route.fulfill({
        status: 404,
        json: { code: "record_not_found", message: "missing root" },
      });
      return;
    }
    if (record_key !== "journals:S55aqwWIzpQRFhcq") {
      await route.continue();
      return;
    }
    if (embedded_path[0]?.identity.Stable === "a7RGk2IiPaC3bLkf") {
      await route.fulfill({
        status: 400,
        json: {
          code: "invalid_request",
          message: "selected document does not exist in this source snapshot",
        },
      });
      return;
    }
    requested.resolve();
    await held.promise;
    await route.continue();
  });
  await page.clock.install();
  try {
    await trigger.click();
    await menu.getByRole("link", { name: "GM Screen", exact: true }).click();
    await requested.promise;
    await expect(trigger).toBeFocused();
    await expect(drawer).toHaveCount(0);
    await trigger.press("Escape");
  } finally {
    held.resolve();
  }
  // Let cancellation and the delayed-open timer complete.
  await page.clock.fastForward(550);
  await expect(drawer).toHaveCount(0);
  await trigger.click();
  await menu.getByRole("link", { name: "Player Screen", exact: true }).click();
  await expect(
    drawer.getByText("Unable to load this record", { exact: true }),
  ).toBeVisible();
  await drawer.getByRole("button", { name: "Close reference preview" }).click();
  await expect(trigger).toBeFocused();
  await expect(page).toHaveURL(origin);

  await trigger.click();
  await menu.getByRole("link", { name: "Classes", exact: true }).click();
  await expect(
    page.getByRole("main").getByText("Record unavailable", { exact: true }),
  ).toBeVisible();
  await expect(drawer).toHaveCount(0);
  await page.goBack();
  await expect(page).toHaveURL(origin);
});

test("closing the GM Screen returns to the selected encounter participant", async ({
  page,
}) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Reference menu encounter ${Date.now()}` },
  });
  expect(created.ok()).toBe(true);
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const added = await addReviewedRecord(page.request, path, {
      data: {
        request_id: crypto.randomUUID(),
        record_ref: "pathfinder-bestiary:LHHgGSs0ELCR4CYK",
        quantity: 1,
      },
    });
    expect(added.ok()).toBe(true);
    await page.goto(`/encounters/${encounter.slug}`);
    const participant = page.getByRole("button", { name: "Ghoul", exact: true });
    await participant.click();
    await expect(participant).toHaveAttribute("aria-pressed", "true");
    const inspector = page.locator(".encounter-record-pane");
    await expect(
      inspector.getByRole("heading", { name: "Special abilities" }),
    ).toBeAttached();
    const scrollTop = () => inspector.evaluate((element) => element.scrollTop);
    await inspector.evaluate((element) => (element.scrollTop = 120));
    const position = await scrollTop();
    expect(position).toBeGreaterThan(0);
    const origin = page.url();

    const trigger = page.getByRole("button", { name: "Reference", exact: true });
    await trigger.click();
    await page
      .getByRole("menu", { name: "Reference" })
      .getByRole("link", { name: "GM Screen" })
      .click();
    const reference = page.getByRole("dialog", { name: "GM Screen", exact: true });
    await expect(reference).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(reference).toBeHidden();
    await expect(trigger).toBeFocused();
    await expect(participant).toHaveAttribute("aria-pressed", "true");
    await expect(page).toHaveURL(origin);
    expect(await scrollTop()).toBe(position);
  } finally {
    expect((await page.request.delete(path)).ok()).toBe(true);
  }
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
  const result = page.getByRole("link", {
    name: "Alter Ego Archetype Archetypes",
    exact: true,
  });
  const row = page.locator(".reference-result").filter({ has: result });
  await expect(row.locator("a")).toHaveCount(1);
  await result.click();
  const selectedResult = page.locator('[data-result-key][aria-current="true"]');
  const selectedTitle = selectedResult.getByText("Alter Ego", { exact: true });
  await expect(selectedTitle).toHaveCount(1);
  await expect(
    page
      .locator(".reference-result__journal-pages a")
      .filter({ hasText: /^Archetypes › Alter Ego$/ }),
  ).toHaveCount(0);
  const reader = page.getByRole("region", { name: "Record preview" });
  const alterEgo = reader.getByRole("heading", { name: "Alter Ego", exact: true });
  await expect(alterEgo).toBeVisible();
  await expect(
    reader.getByRole("link", { name: "Return to Archetypes", exact: true }),
  ).toBeVisible();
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
  await expect(selectedTitle).toHaveCount(1);
  await page.reload();
  await expect(
    reader.getByRole("heading", { name: "Medic", exact: true }),
  ).toBeVisible();
  await expect(selectedTitle).toHaveCount(1);
});

test("named class pages get a result in journal scope and named rules pages in general search", async ({
  page,
}) => {
  const search = page.waitForResponse(
    (response) => response.url().endsWith("/api/search/page") && response.ok(),
  );
  await page.goto("/search?q=Fighter");
  await search;
  const fighterPage = page.getByRole("link", {
    name: "Fighter Class rules Classes",
    exact: true,
  });
  await expect(fighterPage).toHaveCount(0);

  const filter = encodeFilterUrl({ kind: "in", field: "kind", values: ["journal"] });
  await page.goto(`/search?q=Fighter&filter=${filter}`);
  await fighterPage.press("Enter");
  const reader = page.getByRole("region", { name: "Record preview" });
  await expect(
    reader.getByRole("heading", { name: "Fighter", exact: true }),
  ).toBeVisible();
  await expect(
    reader.getByRole("button", { name: "Copy page link", exact: true }),
  ).toBeVisible();

  await page.goto("/search?q=Simple%20DCs");
  const lookup = page.getByRole("link", {
    name: "Simple DCs Rules page GM Screen",
    exact: true,
  });
  await lookup.click();
  await expect(
    reader.getByRole("heading", { name: "Simple DCs", exact: true }),
  ).toBeVisible();
});

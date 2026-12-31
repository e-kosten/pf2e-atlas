import { encodeFilterUrl } from "../../src/shared/filters/filterUrl";
import { expect, test } from "./fixtures";
import { creatureFilter, landedSearch, noPageOverflow, sentinel } from "./reading";

test("four primary destinations remain readable and usable at narrow widths", async ({
  page,
}) => {
  await page.goto("/encounters");
  const views = page.getByLabel("Atlas views").getByRole("link");
  const characters = page.getByRole("button", { name: "Characters", exact: true });
  await expect(views).toHaveText(["Search", "Lists", "Encounters"]);
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 740 });
    for (const enlarged of [false, true]) {
      const style = enlarged
        ? await page.addStyleTag({
            content: '[aria-label="Atlas views"] a { font-size: 24px !important; }',
          })
        : null;
      await noPageOverflow(page);
      // Hit-test both ends of each rendered label, including when the menu reflows.
      // A clipped link can still have an in-viewport bounding box.
      for (const view of [...(await views.all()), characters]) {
        await expect(view).toBeInViewport();
        expect(
          await view.evaluate((link) => {
            const label = document.createRange();
            label.selectNodeContents(link);
            const rects = Array.from(label.getClientRects());
            return (
              rects.length > 0 &&
              rects.every((rect) =>
                [rect.left + 1, rect.right - 1].every((x) =>
                  link.contains(
                    document.elementFromPoint(x, rect.top + rect.height / 2),
                  ),
                ),
              )
            );
          }),
        ).toBe(true);
      }
      await style?.evaluate((node) => node.remove());
    }
  }
  await characters.press("Enter");
  const menu = page.getByRole("menu", { name: "Characters" });
  await expect(menu.getByRole("link")).toHaveText([
    "All characters",
    "Parties",
    "Progression",
  ]);
  await menu
    .getByRole("menuitem", { name: "All characters", exact: true })
    .press("Enter");
  await expect(page).toHaveURL(/\/characters\/?$/);
  await expect(characters).toHaveAttribute("data-active", "true");
  await characters.click();
  const allCharacters = menu.getByRole("link", { name: "All characters", exact: true });
  await expect(allCharacters).toHaveAttribute("aria-current", "page");
  const parties = menu.getByRole("link", { name: "Parties", exact: true });
  const [popup] = await Promise.all([
    page.context().waitForEvent("page"),
    parties.click({ button: "middle" }),
  ]);
  try {
    await expect(popup).toHaveURL(/\/parties\/?$/);
    await popup.getByRole("button", { name: "Characters", exact: true }).click();
    await expect(
      popup
        .getByRole("menu", { name: "Characters" })
        .getByRole("link", { name: "Parties", exact: true }),
    ).toHaveAttribute("aria-current", "page");
    await expect(page).toHaveURL(/\/characters\/?$/);
  } finally {
    await popup.close();
  }
});

test("an open reference and unfinished query survive crossing the reader breakpoint", async ({
  page,
}) => {
  await page.goto(landedSearch);
  const input = page.getByRole("combobox", { name: "Search records" });
  const profileNotice = page
    .getByRole("alert")
    .filter({ hasText: "Text search is unavailable" });
  await input.fill("unfinished search intent");
  await expect(profileNotice).toBeVisible();
  await expect(page.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  await page.setViewportSize({ width: 390, height: 664 });
  await expect(page.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  await expect(profileNotice).toBeHidden();
  await page.getByRole("button", { name: "Results", exact: true }).click();
  await expect(profileNotice).toBeVisible();
  await expect(input).toHaveValue("unfinished search intent");
  await expect(page.locator(`[data-record-key="${sentinel}"]`)).toBeFocused();
  await page.setViewportSize({ width: 1100, height: 700 });
  await expect(input).toHaveValue("unfinished search intent");
  await expect(page.getByRole("heading", { name: /^Signal Pulse\b/ })).toBeVisible();
  await noPageOverflow(page);
});

test("desktop Search can hide active filters while keeping the open reader", async ({
  page,
}) => {
  await page.goto(landedSearch);
  const hideFilters = page.getByRole("button", { name: "Hide filters", exact: true });
  const showFilters = page.getByRole("button", { name: "Filters (1)", exact: true });
  const kind = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  const chip = page.getByRole("button", {
    name: "Remove included Creature from Kind",
    exact: true,
  });
  const row = page.locator(`[data-record-key="${sentinel}"]`);
  const reader = page.getByRole("heading", { name: /^Signal Pulse\b/ });
  const clear = page.getByRole("button", { name: "Clear Kind", exact: true });

  await expect(hideFilters).toHaveAttribute("aria-expanded", "true");
  await expect(chip).toBeVisible();
  await expect(reader).toBeVisible();
  await expect(clear).toBeEnabled();
  const expandedRowTop = (await row.boundingBox())!.y;
  const expandedToggle = (await hideFilters.boundingBox())!;
  const clearBox = (await clear.boundingBox())!;
  expect(expandedToggle.x + expandedToggle.width).toBeCloseTo(
    clearBox.x + clearBox.width,
  );
  const filteredUrl = page.url();

  const heights = await hideFilters.evaluate(async (button: HTMLButtonElement) => {
    const toolbar = button.closest(".filter-toolbar")!;
    const height = () => toolbar.getBoundingClientRect().height;
    const frames = [height()];
    button.click();
    for (let frame = 0; frame < 8; frame++) {
      await new Promise(requestAnimationFrame);
      frames.push(height());
    }
    return frames;
  });
  expect(
    heights.slice(1).every((height, index) => height <= heights[index] + 0.5),
    `Filter toolbar heights during collapse: ${heights.join(", ")}`,
  ).toBe(true);
  await expect(showFilters).toHaveAttribute("aria-expanded", "false");
  await expect(showFilters).toBeFocused();
  await expect(kind).toBeHidden();
  await expect(chip).toBeHidden();
  const collapsedToggle = (await showFilters.boundingBox())!;
  expect(collapsedToggle.x + collapsedToggle.width).toBeCloseTo(
    expandedToggle.x + expandedToggle.width,
  );
  await expect
    .poll(async () => (await row.boundingBox())?.y)
    .toBeLessThan(expandedRowTop);
  await expect(reader).toBeVisible();
  await expect(page).toHaveURL(filteredUrl);
  await expect(page.getByRole("combobox", { name: "Search records" })).toBeVisible();

  // A deliberate disclosure choice survives the compact-height breakpoint.
  await page.setViewportSize({ width: 1100, height: 500 });
  await expect(showFilters).toHaveAttribute("aria-expanded", "false");
  await expect(chip).toBeVisible();
  await page.setViewportSize({ width: 1100, height: 700 });
  await expect(chip).toBeHidden();
  await showFilters.press("Enter");
  await expect(chip).toBeVisible();
  await kind.press("Escape");
  await expect(showFilters).toBeFocused();
  await expect(kind).toBeHidden();
  await expect(page).toHaveURL(filteredUrl);
});

test("focused desktop filters stay open when the toolbar becomes compact", async ({
  page,
}) => {
  await page.goto(`/search?filter=${creatureFilter}`);
  const kind = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  await expect(kind).toBeVisible();
  await kind.focus();

  await page.setViewportSize({ width: 1100, height: 500 });
  await expect(
    page.getByRole("button", { name: "Filters (1)", exact: true }),
  ).toHaveAttribute("aria-expanded", "true");
  await expect(kind).toBeFocused();
});

test("sparse desktop Search keeps filter actions beside the criteria", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "in",
    field: "kind",
    values: ["condition"],
  });
  await page.goto(`/search?filter=${filter}`);
  const clear = page.getByRole("button", { name: "Clear Kind", exact: true });
  const advanced = page.getByRole("button", { name: "Advanced filters", exact: true });
  const links = page.getByRole("button", { name: "Links", exact: true });
  const query = page.getByRole("combobox", { name: "Search records", exact: true });
  await expect(clear).toBeEnabled();

  const [linksBox, advancedBox, clearBox, queryBox] = await Promise.all([
    links.boundingBox(),
    advanced.boundingBox(),
    clear.boundingBox(),
    query.boundingBox(),
  ]);
  const gap = advancedBox!.x - (linksBox!.x + linksBox!.width);
  expect(gap).toBeGreaterThan(0);
  expect(gap).toBeCloseTo(clearBox!.x - (advancedBox!.x + advancedBox!.width));
  expect(queryBox!.width).toBeGreaterThan(300);
});

test("320 CSS pixel reflow keeps keyboard filters, results and the reader operable", async ({
  page,
}) => {
  // Effective-layout-width coverage for zoom/reflow. This is not physical-device
  // or browser text-enlargement evidence; those require the documented visual pass.
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto(`/search?filter=${creatureFilter}`);
  const filters = page.getByRole("button", { name: "Filters (1)", exact: true });
  const kind = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  await page.keyboard.press("Tab");
  // Walk native tab order rather than proving only programmatic focusability.
  for (
    let step = 0;
    step < 20 && !(await filters.evaluate((node) => node === document.activeElement));
    step++
  ) {
    await page.keyboard.press("Tab");
  }
  await expect(filters).toBeFocused();
  await expect(kind).toBeHidden();
  await page.keyboard.press("Enter");
  await expect(filters).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Tab");
  await expect(kind).toBeFocused();
  await page.keyboard.press("Enter");
  const drawer = page.getByRole("dialog", { name: "Kind", exact: true });
  await expect(drawer).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(kind).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(filters).toBeFocused();
  const row = page.locator(`[data-record-key="${sentinel}"]`);
  await row.press("Enter");
  await expect(page).toHaveURL(/\/search\/records\//);
  await expect(
    page.getByRole("heading", { name: "Atlas Sentinel", exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Results", exact: true }).click();
  await expect(row).toBeFocused();
  await noPageOverflow(page);
});

test("missing query assets leave a repairable text search and usable filter browsing", async ({
  page,
}) => {
  await page.goto(`/search?filter=${creatureFilter}`);
  await expect(page.locator(`[data-record-key="${sentinel}"]`)).toBeVisible();
  await page.getByRole("combobox", { name: "Search records" }).fill("lantern sentinel");
  await page.getByRole("combobox", { name: "Search records" }).press("Enter");
  await expect(
    page.getByRole("alert").filter({ hasText: "Text search is unavailable" }),
  ).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Search records" })).toHaveValue(
    "lantern sentinel",
  );
  await page.getByRole("button", { name: "Clear Kind", exact: true }).click();
  await expect(page.getByRole("combobox", { name: "Search records" })).toHaveValue(
    "lantern sentinel",
  );
  await page.getByRole("combobox", { name: "Search records" }).fill("");
  await page.getByRole("combobox", { name: "Search records" }).press("Enter");
  await expect(page.getByRole("combobox", { name: "Search records" })).toHaveValue("");
  await expect(page).toHaveURL(
    (url) => !url.searchParams.has("q") && !url.searchParams.has("filter"),
  );
  await expect(page.locator("[data-record-key]")).toHaveCount(0);
  await page.getByRole("button", { name: "Edit Kind filter", exact: true }).click();
  await page.getByRole("button", { name: /^Kind: Creature, neutral;/ }).click();
  await page.keyboard.press("Escape");
  await expect(page.locator(`[data-record-key="${sentinel}"]`)).toBeVisible();
});
test("short landscape filter popovers keep their footer reachable by pointer", async ({
  page,
}) => {
  await page.setViewportSize({ width: 844, height: 390 });
  await page.goto("/search");
  await page.getByRole("button", { name: "Filters", exact: true }).click();
  await page.getByRole("button", { name: "Edit Traits filter", exact: true }).click();
  const menu = page.getByRole("dialog", { name: "Traits choices", exact: true });
  const footer = menu.getByRole("checkbox", { name: "Show all values" });
  // The picker focuses its search field after the opening motion finishes.
  await expect(menu.getByLabel("Search traits choices", { exact: true })).toBeFocused();
  await expect(footer).toBeVisible();
  await expect
    .poll(async () => {
      const box = await menu.boundingBox();
      return !!box && box.y >= 0 && box.y + box.height <= 390;
    })
    .toBe(true);
  // Click at the current coordinates, without Playwright scrolling it into view.
  const box = await footer.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.click(box!.x + box!.width / 2, box!.y + box!.height / 2);
  await expect(footer).toBeChecked();
});

test("replacing the reference library restarts only the open vocabulary page", async ({
  page,
}) => {
  let changed = false;
  let continued = false;
  let recovered = false;
  await page.route("**/api/filters/values", async (route) => {
    const request = route.request().postDataJSON();
    if (request.kind !== "vocabulary" || request.field_id !== "traits")
      return route.continue();
    const original = await route.fetch({
      postData: { ...request, expected_artifact_generation: null },
    });
    const result = await original.json();
    if (changed && request.offset > 0) {
      continued = request.expected_artifact_generation === result.artifact_generation;
      await route.fulfill({
        response: original,
        status: 409,
        json: {
          code: "artifact_generation_changed",
          message: "The reference library changed.",
          recoverable_action: "refresh_results",
        },
      });
      return;
    }
    recovered ||=
      changed &&
      request.offset === 0 &&
      !request.expected_artifact_generation &&
      request.text === "test" &&
      request.selected_values.includes("fire");
    await route.fulfill({
      response: original,
      json: {
        ...result,
        artifact_generation: changed
          ? "replacement-generation"
          : result.artifact_generation,
        values: {
          ...result.values,
          total_values: 60,
          options: [
            { value: "fire", label: "Fire" },
            {
              value: "test",
              label: changed ? "Test after update" : "Test before update",
            },
          ],
        },
      },
    });
  });
  const filter = encodeFilterUrl({
    kind: "set_match",
    field: "traits",
    op: "includes_any",
    clause_id: "traits",
    values: ["fire"],
  });
  await Promise.all([
    page.waitForResponse((response) => response.url().endsWith("/api/search/page")),
    page.goto(`/search?filter=${encodeURIComponent(filter)}`),
  ]);
  await page.getByRole("button", { name: "Edit Traits filter", exact: true }).click();
  const menu = page.getByRole("dialog", { name: "Traits choices" });
  await menu.getByRole("checkbox", { name: "Show all values" }).check();
  const input = menu.getByLabel("Search traits choices", { exact: true });
  await Promise.all([
    page.waitForResponse(
      (r) =>
        r.url().endsWith("/api/filters/values") &&
        r.request().postDataJSON().text === "test",
    ),
    input.fill("test"),
  ]);
  await expect(
    menu.getByRole("button", { name: /^Traits: Test before update, neutral/ }),
  ).toBeVisible();
  changed = true;
  await menu.getByRole("button", { name: "More values" }).click();
  await expect(
    menu.getByRole("button", { name: /^Traits: Test after update, neutral/ }),
  ).toBeVisible();
  await expect(
    menu.getByRole("button", { name: /^Traits: Fire, included/ }),
  ).toBeVisible();
  await expect(menu.getByRole("button", { name: "Previous values" })).toBeDisabled();
  await expect(input).toHaveValue("test");
  expect(continued).toBe(true);
  expect(recovered).toBe(true);
  await test.info().attach("Recovered vocabulary page", {
    body: await menu.screenshot(),
    contentType: "image/png",
  });
});

test("a routed encounter keeps its focused, scrolled roster through reference publication", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 630 });
  const name = `Reference refresh ${crypto.randomUUID()}`;
  const created = await page.request.post("/api/encounters", { data: { name } });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  try {
    for (let index = 0; index < 16; index++) {
      const { revision } = await (await page.request.get(`${path}/revision`)).json();
      const added = await page.request.post(`${path}/participants/initiative-entry`, {
        data: {
          request_id: crypto.randomUUID(),
          expected_revision: revision,
          initiative: index + 1,
          display_name: `Turn ${index + 1}`,
        },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/encounters/${encounter.slug}`);
    const roster = page.getByLabel("Encounter participants", { exact: true });
    await expect(roster.locator("[data-participant-key]")).toHaveCount(16);
    await roster.focus();
    const before = await roster.evaluate((element) => {
      element.scrollTop = 120;
      return element.scrollTop;
    });
    expect(before).toBeGreaterThan(0);
    const renamed = name + " revised";
    expect(
      (
        await page.request.patch(path, {
          data: { name: { expected: name, value: renamed } },
        })
      ).ok(),
    ).toBeTruthy();
    await page.route(
      (url) => url.pathname === path,
      async (route) => {
        const response = await route.fetch();
        await held;
        await route.fulfill({ response });
      },
    );
    const pending = page.waitForRequest(
      (request) => new URL(request.url()).pathname === path,
    );
    await page.evaluate(() =>
      window.dispatchEvent(new Event("atlas-reference-updated")),
    );
    await pending;
    await expect(roster).toBeFocused();
    expect(await roster.evaluate((element) => element.scrollTop)).toBe(before);
    await expect(roster.locator("[data-participant-key]")).toHaveCount(16);
    release();
    await expect(page.getByText(renamed, { exact: true }).first()).toBeVisible();
    await expect(roster).toBeFocused();
    expect(await roster.evaluate((element) => element.scrollTop)).toBe(before);
  } finally {
    release();
    await page.request.delete(path);
  }
});

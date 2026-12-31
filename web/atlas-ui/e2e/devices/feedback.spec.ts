import { expect, test } from "./fixtures";
import { activate, noPageOverflow, sentinel } from "./reading";
import { readUrl } from "../readingUrl";
import type { SimilarityPartsView } from "../../src/generated/atlas";

test("a version change keeps one reachable recovery inside an open editor and preserves its draft", async ({
  page,
}, info) => {
  await page.goto("/lists");
  await activate(page.getByRole("button", { name: "New list", exact: true }), info);
  const dialog = page.getByRole("dialog", { name: "New list", exact: true });
  const name = dialog.getByRole("textbox", { name: /Name$/ });
  await name.fill("Retained version draft");
  let attempts = 0;
  await page.route("**/api/lists", async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    attempts++;
    await route.fulfill({
      status: 409,
      headers: {
        "content-type": "application/json",
        "x-atlas-api-contract": "incompatible-test-contract",
      },
      body: JSON.stringify({ message: "SQL private/path decoder consequences" }),
    });
  });
  await activate(
    dialog.getByRole("button", { name: "Create list", exact: true }),
    info,
  );
  const reload = dialog.getByRole("button", { name: "Reload page", exact: true });
  await expect(reload).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Reload page", exact: true }),
  ).toHaveCount(1);
  await expect(name).toHaveValue("Retained version draft");
  await name.focus();
  await expect(name).toBeFocused();
  await expect(
    page.getByText(/SQL private|different versions|Could not load HP/),
  ).toHaveCount(0);
  // Trial activation verifies the actual pointer target without discarding the draft.
  await reload.click({ trial: true });
  await noPageOverflow(page);
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
  await activate(dialog.getByRole("button", { name: "Discard", exact: true }), info);
  await expect(dialog).toBeHidden();
  await expect(
    page.getByRole("button", { name: "Reload page", exact: true }),
  ).toBeVisible();
  expect(attempts).toBe(1);
});

test("a lost write response preserves the draft and reconnecting never replays the action", async ({
  page,
}, info) => {
  await page.goto("/lists");
  await activate(page.getByRole("button", { name: "New list", exact: true }), info);
  const dialog = page.getByRole("dialog", { name: "New list", exact: true });
  const name = dialog.getByRole("textbox", { name: /Name$/ });
  const draft = `Unconfirmed draft ${info.project.name}`;
  await name.fill(draft);
  let attempts = 0;
  const committed: { list_key: string; slug: string }[] = [];
  await page.route("**/api/lists", async (route) => {
    if (route.request().method() !== "POST") return route.continue();
    attempts++;
    const response = await route.fetch();
    expect(response.ok()).toBeTruthy();
    committed.push((await response.json()).list);
    await route.abort("connectionreset");
  });
  try {
    await activate(
      dialog.getByRole("button", { name: "Create list", exact: true }),
      info,
    );
    const uncertain = dialog.getByText("List creation could not be confirmed", {
      exact: true,
    });
    const offline = dialog.getByText("Unable to connect to Atlas", { exact: true });
    const createAnother = dialog.getByRole("button", {
      name: /Create another list$/,
    });
    await expect(uncertain).toBeVisible();
    await expect(offline).toBeVisible();
    await expect(name).toHaveValue(draft);
    await expect(createAnother).toBeDisabled();
    await activate(dialog.getByRole("button", { name: "Retry", exact: true }), info);
    await expect(offline).toHaveCount(0);
    await expect(uncertain).toBeVisible();
    await expect(createAnother).toBeDisabled();
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await activate(dialog.getByRole("button", { name: "Discard", exact: true }), info);
    await activate(page.getByRole("button", { name: "New list", exact: true }), info);
    await expect(name).toHaveValue("");
    await expect(uncertain).toBeVisible();
    await expect(createAnother).toBeDisabled();
    await name.fill(draft);
    expect(attempts).toBe(1);

    await activate(
      dialog.getByRole("button", { name: "Check list directory", exact: true }),
      info,
    );
    const directory = dialog.getByRole("region", { name: "List directory" });
    const { slug } = committed[0];
    await expect(
      directory.getByRole("link", { name: `${draft} (${slug})`, exact: true }),
    ).toHaveAttribute("href", `/lists/${slug}`);
    await expect(name).toHaveValue(draft);
    await expect(createAnother).toBeEnabled();
    expect(attempts).toBe(1);
    await noPageOverflow(page);
  } finally {
    for (const list of committed)
      await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

test("blocked reference readiness has one notice without false model or empty-result states", async ({
  page,
}) => {
  await page.route("**/api/readiness", async (route) => {
    const response = await route.fetch();
    const data = await response.json();
    await route.fulfill({
      response,
      json: {
        ...data,
        status: "blocked",
        message: "SQL secret schema/path",
        reference_error: {
          code: "index_unavailable",
          message: "SQL secret schema/path",
        },
        search_profiles: data.search_profiles.map((profile: object) => ({
          ...profile,
          usable: false,
        })),
      },
    });
  });
  await page.goto("/search?q=signal");
  await expect(
    page.getByRole("status").filter({ hasText: "Reference unavailable" }),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toHaveCount(1);
  await expect(
    page.getByText(/No matching records|SQL secret|unavailable for text search/),
  ).toHaveCount(0);
  await noPageOverflow(page);
});

test("saved list entries remain usable when reference details cannot be checked", async ({
  page,
}, info) => {
  const slug = `unchecked-list-${Date.now()}`;
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Saved reference check" },
  });
  expect(created.ok()).toBeTruthy();
  const { list: savedList } = await created.json();
  try {
    const added = await page.request.post(`/api/lists/${savedList.list_key}/items`, {
      data: { record_ref: "browser-conditions:offguard00000001" },
    });
    expect(added.ok()).toBeTruthy();
    const { record_name: name } = await added.json();
    await page.route(
      new RegExp(`/api/lists/(?:${slug}|${savedList.list_key})(?:/filter)?$`),
      async (route) => {
        const response = await route.fetch();
        if (!response.ok() || route.request().method() === "DELETE") {
          await route.fulfill({ response });
          return;
        }
        const data = await response.json();
        await route.fulfill({
          response,
          json: {
            ...data,
            reference_error: {
              code: "index_unavailable",
              message: "internal diagnostic",
            },
            items: data.items.map((item: object) => ({
              ...item,
              record: undefined,
              status: "unchecked",
            })),
          },
        });
      },
    );
    await page.goto(`/lists/${slug}`);
    const list = page.getByRole("region", { name: "List items" });
    await expect(list.getByText(name, { exact: true })).toBeVisible();
    await expect(
      list.getByText("Reference details could not be checked"),
    ).toBeVisible();
    await expect(page.getByText("internal diagnostic")).toHaveCount(0);
    await info.attach("Saved list with unchecked references", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    await list.getByRole("button", { name: `Remove ${name}` }).click();
    await page.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(list.getByText(name, { exact: true })).toHaveCount(0);
    const saved = await page.request.post(`/api/lists/${savedList.list_key}/filter`, {
      data: {},
    });
    expect(saved.ok()).toBe(true);
    expect((await saved.json()).items).toEqual([]);
  } finally {
    await page.request.delete(`/api/lists/${savedList.list_key}`);
  }
});

test("a Similarity inventory outage preserves settings and recovers as a read", async ({
  page,
}, info) => {
  let offline = true;
  let attempts = 0;
  await page.route("**/api/search/similarity/parts", async (route) => {
    attempts++;
    if (offline) await route.abort("connectionreset");
    else await route.continue();
  });
  await page.goto("/search?similar=browser-rules:rule000000000001");
  // Adopt the initial result generation before opening a generation-bound inventory.
  await expect(
    page
      .getByRole("region", { name: "Search results", exact: true })
      .locator(".reference-result")
      .first(),
  ).toBeVisible();
  const settings = page.getByRole("button", { name: "Search settings", exact: true });
  async function openSettings() {
    await activate(settings, info);
    const dialog = page.getByRole("dialog", { name: "Search settings", exact: true });
    await expect(dialog).toBeVisible();
    // Touch can land during Ant's entrance prepare/start frames before settling.
    await expect(dialog).not.toHaveClass(/ant-zoom-(?:appear|enter)(?:[-\s]|$)/);
    return dialog;
  }
  let dialog = await openSettings();
  // The section preset is a mutable draft even while its inventory is unavailable.
  const sourceSections = dialog.getByRole("combobox", {
    name: "Source sections",
    exact: true,
  });
  await activate(sourceSections, info);
  await expect(sourceSections).toHaveAttribute("aria-expanded", "true");
  const dropdown = page.locator(".ant-select-dropdown:visible");
  await expect(dropdown).toBeVisible();
  await expect(dropdown).not.toHaveClass(/ant-slide-up-(?:appear|enter)(?:[-\s]|$)/);
  await activate(dropdown.getByText("Core sections", { exact: true }), info);
  await expect(sourceSections).toHaveAttribute("aria-expanded", "false");
  await expect(sourceSections.locator("..")).toHaveText("Core sections");
  await expect(
    dialog.getByRole("button", { name: "Choose sections", exact: true }),
  ).toBeEnabled();
  await expect(
    dialog.getByText("Unable to connect to Atlas", { exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toHaveCount(1);
  await expect(
    dialog.getByRole("button", { name: "Apply", exact: true }),
  ).toBeDisabled();
  await expect(
    page.getByText(/change could not be confirmed|Check the current values/i),
  ).toHaveCount(0);
  expect(attempts).toBe(2); // The existing single automatic read retry stays bounded.
  await noPageOverflow(page);
  await info.attach("similarity-read-outage", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
  offline = false;
  await activate(dialog.getByRole("button", { name: "Retry", exact: true }), info);
  await expect(
    dialog.getByText("Unable to connect to Atlas", { exact: true }),
  ).toHaveCount(0);
  await expect(
    dialog.getByRole("button", { name: "Apply", exact: true }),
  ).toBeEnabled();
  expect(attempts).toBe(3);
  await expect(sourceSections).toHaveAttribute("aria-expanded", "false");
  await expect(sourceSections.locator("..")).toHaveText("Core sections");
  await expect(dialog.getByText("Core sections", { exact: true })).toBeVisible();
  await activate(
    dialog.getByRole("button", { name: "Choose sections", exact: true }),
    info,
  );
  dialog = page.getByRole("dialog", { name: "Choose sections", exact: true });
  const identity = dialog.getByRole("checkbox", {
    name: "Signal Protocol: Name and identity",
    exact: true,
  });
  await expect(identity).toBeChecked();
  await activate(identity, info);
  await expect(identity).not.toBeChecked();
  await activate(
    dialog.getByRole("button", { name: "Back to search settings", exact: true }),
    info,
  );
  dialog = page.getByRole("dialog", { name: "Search settings", exact: true });
  await expect(dialog.getByText("Custom", { exact: true })).toBeVisible();
  await activate(
    dialog.getByRole("button", { name: "Choose sections", exact: true }),
    info,
  );
  dialog = page.getByRole("dialog", { name: "Choose sections", exact: true });
  await expect(identity).not.toBeChecked();
  await activate(dialog.getByRole("button", { name: "Apply", exact: true }), info);
  await expect(dialog).toBeHidden();
  const appliedUrl = page.url();
  dialog = await openSettings();
  await activate(
    dialog.getByRole("button", { name: "Choose sections", exact: true }),
    info,
  );
  dialog = page.getByRole("dialog", { name: "Choose sections", exact: true });
  await expect(identity).not.toBeChecked();
  await activate(identity, info);
  await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
  await expect(dialog).toBeHidden();
  expect(page.url()).toBe(appliedUrl);
  dialog = await openSettings();
  await activate(
    dialog.getByRole("button", { name: "Choose sections", exact: true }),
    info,
  );
  await expect(identity).not.toBeChecked();
  await noPageOverflow(page);
  await info.attach("similarity-read-recovered", {
    body: await page.screenshot(),
    contentType: "image/png",
  });
});

for (const section of [
  {
    kind: "root",
    seed: "browser-rules:rule000000000001",
    owner: "Signal Protocol",
    text: "The lantern flashes twice before the patrol advances.",
  },
  {
    kind: "owned",
    seed: sentinel,
    owner: "Signal Pulse",
    text: "Technique 68 directs the watchtower's lantern toward the narrow passage.",
  },
] as const) {
  test(`canonical ${section.kind} sections keep exact source reading and applied Custom/Core after reload`, async ({
    page,
  }, info) => {
    await page.goto(`/search?similar=${section.seed}`);
    await expect(
      page
        .getByRole("region", { name: "Search results", exact: true })
        .locator(".reference-result")
        .first(),
    ).toBeVisible();
    const settings = page.getByRole("button", { name: "Search settings", exact: true });
    const openSettings = async () => {
      await expect(
        page
          .getByRole("region", { name: "Search results", exact: true })
          .locator(".reference-result")
          .first(),
      ).toBeVisible();
      await activate(settings, info);
      const dialog = page.getByRole("dialog", { name: "Search settings", exact: true });
      await expect(dialog).toBeVisible();
      await expect(dialog).not.toHaveClass(/ant-zoom-(?:appear|enter)(?:[-\s]|$)/);
      return dialog;
    };
    const inventoryRead = page.waitForResponse(
      (response) =>
        response.url().endsWith("/api/search/similarity/parts") &&
        response.request().method() === "POST",
    );
    let dialog = await openSettings();
    const inventoryResponse = await inventoryRead;
    expect(inventoryResponse.ok()).toBeTruthy();
    const inventory: SimilarityPartsView = await inventoryResponse.json();
    const part = inventory.parts.find(
      (part) => part.kind === "section" && part.owner_label === section.owner,
    );
    if (!part || part.kind !== "section" || !part.navigation)
      throw new Error(`Missing canonical ${section.owner} section in real inventory`);
    expect(part.has_vectors).toBe(true);
    expect(part.owners).toHaveLength(section.kind === "root" ? 0 : 1);
    if (section.kind === "owned")
      expect(part.owners).toEqual([
        { collection: "/items", identity: { Stable: "signalpulse00001" } },
      ]);
    expect(part.navigation.passage).toBeDefined();
    expect(part.navigation.passage).not.toBeNull();
    await activate(
      dialog.getByRole("button", { name: "Choose sections", exact: true }),
      info,
    );
    dialog = page.getByRole("dialog", { name: "Choose sections", exact: true });
    const all = dialog.getByRole("checkbox", { name: "Select all", exact: true });
    await expect(all).toBeChecked();
    await activate(all, info);
    const selected = dialog.getByRole("checkbox", {
      name: `${section.owner}: ${part.label}`,
      exact: true,
    });
    await activate(selected, info);
    await expect(selected).toBeChecked();
    const row = dialog.locator(".search-settings__part-choice").filter({
      has: page.getByRole("checkbox", {
        name: `${section.owner}: ${part.label}`,
        exact: true,
      }),
    });
    const link = row.getByRole("link");
    expect(readUrl(new URL((await link.getAttribute("href"))!, page.url()))).toEqual(
      part.navigation,
    );
    const sourceRead = page.waitForResponse((response) => {
      if (
        !response.url().endsWith("/api/records/detail") ||
        response.request().method() !== "POST"
      )
        return false;
      const request = response.request().postDataJSON();
      return (
        request.record_key === section.seed &&
        JSON.stringify(request.embedded_path) === JSON.stringify(part.owners) &&
        JSON.stringify(request.passage) === JSON.stringify(part.navigation!.passage)
      );
    });
    await activate(link, info);
    const sourceResponse = await sourceRead;
    expect(sourceResponse.ok()).toBeTruthy();
    expect(sourceResponse.request().postDataJSON()).toMatchObject({
      expected_artifact_generation: inventory.artifact_generation,
      include_section_rendering: true,
    });
    expect((await sourceResponse.json()).selected).toEqual(part.navigation);
    const source = dialog.getByRole("region", { name: "Record preview", exact: true });
    await expect(source).toBeVisible();
    const owner = source.getByRole("heading", {
      name: new RegExp(`^${section.owner}\\b`),
    });
    await expect(owner).toBeVisible();
    await expect(owner).toBeFocused();
    const emphasized = source
      .locator(`[data-atlas-source-section="${part.section_ordinal}"]`)
      .filter({ hasText: section.text })
      .first();
    await expect(emphasized).toBeVisible();
    await expect(emphasized).toHaveClass(/source-section-selected/);
    await expect(emphasized).not.toHaveClass(/source-section-excluded/);
    await info.attach("Selected source section", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    await expect(
      dialog.getByText("Only highlighted sections are used for comparison.", {
        exact: true,
      }),
    ).toBeVisible();
    await activate(dialog.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(dialog).toBeHidden();
    await page.reload();
    dialog = await openSettings();
    const preset = dialog.getByRole("combobox", {
      name: "Source sections",
      exact: true,
    });
    await expect(preset.locator("..")).toHaveText("Custom");
    await activate(
      dialog.getByRole("button", { name: "Choose sections", exact: true }),
      info,
    );
    dialog = page.getByRole("dialog", { name: "Choose sections", exact: true });
    await expect(selected).toBeChecked();
    const identity = dialog.getByRole("checkbox", { name: /: Name and identity$/ });
    await expect(identity).not.toBeChecked();
    await expect(all).not.toBeChecked();
    await activate(
      dialog.getByRole("button", { name: "Back to search settings", exact: true }),
      info,
    );
    dialog = page.getByRole("dialog", { name: "Search settings", exact: true });
    await activate(preset, info);
    const dropdown = page.locator(".ant-select-dropdown:visible");
    await expect(dropdown).not.toHaveClass(/ant-slide-up-(?:appear|enter)(?:[-\s]|$)/);
    await activate(dropdown.getByText("Core sections", { exact: true }), info);
    await activate(dialog.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(dialog).toBeHidden();
    await page.reload();
    dialog = await openSettings();
    await expect(preset.locator("..")).toHaveText("Core sections");
    await activate(
      dialog.getByRole("button", { name: "Choose sections", exact: true }),
      info,
    );
    await expect(selected).toBeChecked({
      checked: inventory.core.selectors.includes(part.selector),
    });
    const identityPart = inventory.parts.find((part) => part.kind === "identity")!;
    await expect(identity).toBeChecked({
      checked: inventory.core.selectors.includes(identityPart.selector),
    });
    await noPageOverflow(page);
  });
}

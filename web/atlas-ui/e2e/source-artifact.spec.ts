import { addReviewedRecord } from "./reviewedAddition";
import { addEncounterPc, cleanupEncounterPcs } from "./encounterPc";
import { readUrl, recordUrl } from "./readingUrl";
import { test, expect } from "@playwright/test";
import { encodeFilterUrl, decodeFilterUrl } from "../src/shared/filters/filterUrl";
import type { RelatedRecordsView, SearchResultsPage } from "../src/generated/atlas";

test.afterEach(cleanupEncounterPcs);

test("narrow preview restores focus after reopening and keeps checks as plain text", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const name = "Preview lifecycle " + Date.now();
  await page.goto("/encounters");
  await page.getByRole("button", { name: "New encounter", exact: true }).click();
  const create = page.getByRole("dialog");
  await create.getByLabel("Name", { exact: true }).fill(name);
  const created = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/encounters" &&
      response.request().method() === "POST",
  );
  await create.getByRole("button", { name: "Create encounter", exact: true }).click();
  const { encounter } = await (await created).json();
  try {
    await expect(page).toHaveURL(/\/encounters\/preview-lifecycle-/);
    await page.getByRole("button", { name: "Add participants", exact: true }).click();
    await page
      .getByRole("menuitem", { name: "Add creature or hazard…", exact: true })
      .click();
    const picker = page.getByRole("dialog");
    await picker
      .getByRole("searchbox", { name: "Search records", exact: true })
      .fill("Ghoul");
    await picker
      .getByRole("searchbox", { name: "Search records", exact: true })
      .press("Enter");
    await picker
      .locator('[data-record-key="pathfinder-bestiary:LHHgGSs0ELCR4CYK"]')
      .click();
    await picker.getByRole("button", { name: "Add", exact: true }).click();
    await expect(picker.getByText("Added 1 × Ghoul.", { exact: true })).toBeVisible();
    await picker.getByRole("button", { name: "Close", exact: true }).click();
    await expect(picker).not.toBeVisible();
    await page.getByText("Ghoul", { exact: true }).first().click();
    const ability = page.getByRole("link", { name: "Consume Flesh", exact: true });
    const preview = page.getByRole("dialog").filter({
      has: page.getByRole("button", { name: "Close reference preview", exact: true }),
    });
    const abilityHeading = preview.getByRole("heading", { name: /^Consume Flesh\b/ });

    // Close while opening, before the final focus callback settles.
    await ability.focus();
    await ability.press("Enter");
    await expect(preview).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(ability).toBeFocused();

    // The same selection must reopen with fresh lifecycle state.
    await ability.press("Enter");
    await expect(abilityHeading).toBeFocused();
    const healing = preview.getByRole("button", {
      name: /^(Roll|View roll for) 1d6 healing$/,
    });
    await healing.focus();
    await healing.press("Enter");
    const roll = page.getByRole("dialog", { name: "Healing", exact: true });
    await expect(roll).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(roll).not.toBeVisible();
    await expect(healing).toBeFocused();
    await expect(preview).toBeVisible();
    await preview
      .getByRole("button", { name: "Close reference preview", exact: true })
      .click();
    await expect(preview).toHaveCount(0);
    await expect(ability).toBeFocused();

    // Following a real source link stays in the same Drawer. Grabbed's flat
    // check is readable prose rather than another interactive overlay.
    await page.getByRole("button", { name: "Back to roster", exact: true }).click();
    await page.getByRole("button", { name: "Add participants", exact: true }).click();
    await page
      .getByRole("menuitem", { name: "Add creature or hazard…", exact: true })
      .click();
    const hazardPicker = page.getByRole("dialog");
    await hazardPicker
      .getByRole("searchbox", { name: "Search records", exact: true })
      .fill("Waking Nightmare");
    await hazardPicker
      .getByRole("searchbox", { name: "Search records", exact: true })
      .press("Enter");
    await hazardPicker
      .locator('[data-record-key="pfs-season-3-bestiary:wun5VzDIMSZCVLuI"]')
      .click();
    // A fading loading icon can still contribute to the accessible name.
    const add = hazardPicker.getByRole("button", { name: /^(?:loading )?Add$/ });
    await expect(add).toBeEnabled();
    await add.click();
    await expect(
      hazardPicker.getByText("Added 1 × Waking Nightmare.", { exact: true }),
    ).toBeVisible();
    await hazardPicker.getByRole("button", { name: "Close", exact: true }).click();
    await expect(hazardPicker).not.toBeVisible();
    await page.getByText("Waking Nightmare", { exact: true }).first().click();
    const seize = page.getByRole("link", { name: /^Seize\b/ });
    await seize.click();
    await expect(preview.getByRole("heading", { name: /^Seize\b/ })).toBeVisible();
    await expect(preview.locator(".prepared-content")).toContainText("Trigger");
    await expect(preview.locator(".prepared-content")).toContainText("Effect");
    const grabbedReference = preview
      .locator(".prepared-content")
      .getByRole("link", { name: "Grabbed", exact: true });
    await grabbedReference.focus();
    await grabbedReference.press("Enter");
    await expect(
      preview.getByRole("heading", { name: "Grabbed", exact: true }),
    ).toBeVisible();
    const check = preview.locator('[data-atlas-interaction-kind="check"]').first();
    await expect(check).toHaveText("DC 5 flat check");
    await expect(check).not.toHaveAttribute("role");
    await expect(check).not.toHaveAttribute("tabindex");
    const content = preview.getByLabel("Reference content", { exact: true });
    await expect(content).toBeFocused();
    await content.press("Enter");
    await expect(page.getByRole("dialog")).toHaveCount(1);
    await page.keyboard.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(seize).toBeFocused();
    await seize.press("Enter");
    await expect(preview.getByRole("heading", { name: /^Seize\b/ })).toBeFocused();
    const next = preview.getByRole("link", { name: "Grabbed", exact: true });
    await next.focus();
    await next.press("Enter");
    await expect(
      preview.getByRole("heading", { name: "Grabbed", exact: true }),
    ).toBeVisible();
    await expect(content).toBeFocused();
    await page.keyboard.press("Tab");
    expect(
      await check.evaluate((element) => element.contains(document.activeElement)),
    ).toBe(false);
    await page.keyboard.press("Escape");
    await expect(preview).toHaveCount(0);
    await expect(seize).toBeFocused();
  } finally {
    const deleted = await page.request.delete(
      `/api/encounters/${encounter.encounter_key}`,
    );
    expect(deleted.ok()).toBeTruthy();
  }
});

test("roster confirms the original previewed batch after its response is lost", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Confirm original addition ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  const recordKey = "pfs-season-1-bestiary:7PXPcv8x3Wnc730i";
  try {
    const revision = (await (await page.request.get(path)).json()).revision;
    expect(
      (
        await page.request.patch(`${path}/difficulty`, {
          data: {
            expected_revision: revision,
            reference: { party_level: 4, party_size: 4 },
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await page.getByRole("button", { name: "Add participants" }).click();
    await page.getByRole("menuitem", { name: "Add creature or hazard…" }).click();
    const picker = page.getByRole("dialog", { name: "Add creature or hazard" });
    const search = picker.getByRole("searchbox", { name: "Search records" });
    await search.fill("Prefect");
    await search.press("Enter");
    await picker.locator(`[data-record-key="${recordKey}"]`).click();
    const previewed = page.waitForResponse((response) => {
      if (!response.url().endsWith("/addition-context")) return false;
      const addition = response.request().postDataJSON()?.addition;
      return addition?.quantity === 3 && addition.participant_variant === "elite";
    });
    await picker.getByRole("combobox", { name: "Adjustment" }).click();
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Elite", { exact: true })
      .click();
    await picker.getByRole("spinbutton", { name: "Quantity" }).fill("3");
    const {
      projected: { prepared_creature_choice: choice },
    } = await (await previewed).json();
    // The printed Elite Prefect already has the adjusted statistics.
    const eliteKey = "pfs-season-1-bestiary:UyJUEp0asfGDBvYa";
    expect(choice).toMatchObject({
      record_key: eliteKey,
      initial_adjustment: "normal",
    });
    let firstRequest;
    await page.route(
      "**/participants/record?**",
      async (route) => {
        firstRequest = route.request().postDataJSON();
        const saved = await route.fetch();
        expect(saved.ok()).toBeTruthy();
        await route.fulfill({
          status: 504,
          contentType: "application/json",
          body: JSON.stringify({ code: "operation_timeout", message: "Timed out" }),
        });
      },
      { times: 1 },
    );
    await picker.getByRole("button", { name: "Add", exact: true }).click();
    const retry = picker.getByRole("button", { name: "Retry to confirm" });
    await expect(retry).toBeEnabled();
    expect(firstRequest).toMatchObject({
      request_id: expect.any(String),
      record_ref: recordKey,
      quantity: 3,
      participant_variant: "elite",
      creature_scenario: { expected: choice },
    });
    await info.attach("Confirm original creature addition", {
      body: await picker.screenshot(),
      contentType: "image/png",
    });
    const replay = page.waitForRequest(
      (request) => new URL(request.url()).pathname === `${path}/participants/record`,
    );
    await retry.click();
    expect((await replay).postDataJSON()).toEqual(firstRequest);
    await expect(picker.getByText(/Added 3 ×/)).toBeVisible();
    const after = await (await page.request.get(path)).json();
    expect(after.participants).toMatchObject(
      Array.from({ length: 3 }, () => ({
        record_key: eliteKey,
        participant_variant: "normal",
      })),
    );
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("record reader preserves a stale encounter addition until the refreshed preview is reviewed", async ({
  page,
}, info) => {
  const recordKey = "pathfinder-bestiary:LHHgGSs0ELCR4CYK";
  const name = `Reader revision conflict ${Date.now()}`;
  const created = await page.request.post("/api/encounters", { data: { name } });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  const revision = async () => {
    const response = await page.request.get(`${path}/revision`);
    expect(response.ok()).toBeTruthy();
    return (await response.json()).revision as number;
  };
  const setLevel = async (revision: number, level: number) => {
    const result = await page.request.patch(`${path}/difficulty`, {
      data: {
        expected_revision: revision,
        reference: { party_level: level, party_size: 4 },
      },
    });
    expect(result.ok()).toBeTruthy();
  };
  const previewFor = () =>
    page.waitForResponse((response) => {
      if (!response.url().endsWith(`${path}/addition-context`) || !response.ok())
        return false;
      const request = response.request().postDataJSON();
      return request.addition?.quantity === 2;
    });
  const commit = () =>
    page.waitForResponse(
      (response) => new URL(response.url()).pathname === `${path}/participants/record`,
    );
  try {
    await setLevel(await revision(), 2);
    const originalRevision = await revision();
    await page.goto(`/records/${encodeURIComponent(recordKey)}`);
    await page
      .getByRole("button", { name: "Add to list or encounter", exact: true })
      .click();
    const dialog = page.getByRole("dialog", { name: "Add to…", exact: true });
    await dialog.getByRole("tab", { name: "Encounters" }).click();
    const selector = dialog.getByRole("combobox", { name: "Encounter", exact: true });
    await selector.click();
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText(name, { exact: true })
      .click();
    const quantity = dialog.getByRole("spinbutton", { name: "Quantity" });
    const preview = dialog.getByRole("region", {
      name: "Encounter difficulty preview",
    });
    const add = dialog.getByRole("button", { name: /^(?:loading )?Add$/ });
    const initial = previewFor();
    await quantity.fill("2");
    const first = await (await initial).json();
    await expect(preview).toContainText(`${first.projected.total_xp} XP`);
    await expect(add).toBeEnabled();

    await setLevel(originalRevision, 3);
    const currentRevision = await revision();
    expect(currentRevision).toBeGreaterThan(originalRevision);
    const staleCommit = commit();
    const revised = previewFor();
    await add.click();
    const rejected = await staleCommit;
    expect(rejected.status()).toBe(409);
    expect((await rejected.json()).code).toBe("encounter_turn_conflict");
    const rejectedGuards = new URL(rejected.url()).searchParams;
    expect(rejectedGuards.get("expected_revision")).toBe(String(originalRevision));
    expect(rejectedGuards.get("expected_artifact_generation")).toBe(
      first.artifact_generation,
    );
    expect(rejected.request().postDataJSON()).toMatchObject({
      record_ref: recordKey,
      quantity: 2,
    });
    expect((await (await page.request.get(path)).json()).participants).toHaveLength(0);
    const latest = await (await revised).json();
    expect(latest.projected.total_xp).not.toEqual(first.projected.total_xp);
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("alert")).toContainText(
      "Review the updated addition",
    );
    await expect(quantity).toHaveValue("2");
    await expect(preview).toContainText(`${latest.projected.total_xp} XP`);
    await expect(add).toBeEnabled();
    await info.attach("Revised addition preview", {
      body: await dialog.screenshot(),
      contentType: "image/png",
    });

    const retry = commit();
    await add.click();
    const accepted = await retry;
    expect(accepted.ok()).toBeTruthy();
    const acceptedGuards = new URL(accepted.url()).searchParams;
    expect(acceptedGuards.get("expected_revision")).toBe(String(currentRevision));
    expect(acceptedGuards.get("expected_artifact_generation")).toBe(
      latest.artifact_generation,
    );
    expect(accepted.request().postDataJSON()).toMatchObject({
      record_ref: recordKey,
      quantity: 2,
    });
    await expect(dialog).toBeHidden();
    const result = await (await page.request.get(path)).json();
    expect(
      result.participants.map(
        (participant: { record_key: string }) => participant.record_key,
      ),
    ).toEqual([recordKey, recordKey]);
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("record reader creates an encounter, previews its creature and confirms the same addition", async ({
  page,
}, info) => {
  const recordKey = "pfs-season-1-bestiary:7PXPcv8x3Wnc730i";
  await page.goto(`/records/${encodeURIComponent(recordKey)}`);
  const trigger = page.getByRole("button", {
    name: "Add to list or encounter",
    exact: true,
  });
  await trigger.click();
  const picker = page.getByRole("dialog");
  await picker.getByRole("tab", { name: "Encounters" }).click();
  await picker.getByRole("button", { name: "New encounter" }).click();
  await picker
    .getByRole("textbox", { name: "New encounter name" })
    .fill(`Confirm reader addition ${Date.now()}`);
  const add = picker.getByRole("button", { name: "Create & add", exact: true });
  await expect(add).toBeEnabled();
  await expect(
    picker.getByRole("region", { name: "Encounter addition preview" }),
  ).toContainText("1 ×");
  const name = await picker
    .getByRole("textbox", { name: "New encounter name" })
    .inputValue();
  await picker.press("Escape");
  await expect(picker.getByText("Discard this draft?")).toBeVisible();
  await picker.getByRole("button", { name: "Discard", exact: true }).click();
  await expect(picker).toBeHidden();
  const index = await (await page.request.get("/api/encounters")).json();
  expect(index.encounters.some((entry: { name: string }) => entry.name === name)).toBe(
    false,
  );
  await trigger.click();
  await picker.getByRole("tab", { name: "Encounters" }).click();
  await picker.getByRole("button", { name: "New encounter" }).click();
  await picker.getByRole("textbox", { name: "New encounter name" }).fill(name);
  let path = "";
  try {
    let original;
    await page.route(
      "**/api/encounter-drafts/create",
      async (route) => {
        original = route.request().postDataJSON();
        const response = await route.fetch();
        expect(response.ok()).toBeTruthy();
        path = `/api/encounters/${(await response.json()).encounter_key}`;
        await route.fulfill({
          status: 504,
          json: { code: "operation_timeout", message: "Timed out" },
        });
      },
      { times: 1 },
    );
    await add.click();
    const retry = picker.getByRole("button", { name: /Retry to confirm$/ });
    await expect(retry).toBeEnabled();
    expect(original).toMatchObject({
      name,
      expected_artifact_generation: expect.any(String),
      addition: {
        record_ref: recordKey,
        request_id: expect.any(String),
        creature_scenario: { expected: { record_key: expect.any(String) } },
      },
    });
    await picker.getByRole("button", { name: "Cancel" }).click();
    await expect(picker).toBeHidden();
    await trigger.click();
    await expect(retry).toBeEnabled();
    await info.attach("Confirm original reader addition", {
      body: await picker.screenshot(),
      contentType: "image/png",
    });
    const replay = page.waitForRequest((request) =>
      request.url().endsWith("/api/encounter-drafts/create"),
    );
    await retry.click();
    expect((await replay).postDataJSON()).toEqual(original);
    await expect(picker).toBeHidden();
    expect((await (await page.request.get(path)).json()).participants).toMatchObject([
      { record_key: recordKey },
    ]);
  } finally {
    if (path) expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("reader follows, closes and promotes exact owned selection through browser history", async ({
  page,
}) => {
  const key = "pathfinder-bestiary:LHHgGSs0ELCR4CYK";
  await page.goto(`/records/${key}`);
  const owned = page.getByRole("link", { name: "Consume Flesh", exact: true });
  await expect(owned).toBeVisible();
  const selectedUrl = new URL((await owned.getAttribute("href"))!, page.url());
  const selection = readUrl(selectedUrl);
  expect(selection.record_key).toBe(key);
  expect(selection.embedded_path).toHaveLength(1);
  await owned.click();
  const preview = page.getByRole("dialog").filter({
    has: page.getByRole("button", { name: "Close reference preview", exact: true }),
  });
  await expect(
    preview.getByRole("heading", { name: /^Consume Flesh\b/ }),
  ).toBeVisible();
  await preview
    .getByRole("button", { name: "Close reference preview", exact: true })
    .click();
  await expect(preview).toBeHidden();
  await expect(owned).toBeFocused();
  await owned.press("Enter");
  const full = preview.getByRole("link", {
    name: "Open reference full page",
    exact: true,
  });
  await expect(full).toBeVisible();
  expect(readUrl(new URL((await full.getAttribute("href"))!, page.url()))).toEqual(
    selection,
  );
  await full.click();
  await expect(page).toHaveURL(selectedUrl.href);
  await expect(page.getByRole("heading", { name: /^Consume Flesh\b/ })).toBeVisible();
  const owner = page.getByRole("link", { name: "Return to Ghoul", exact: true });
  const parentUrl = new URL((await owner.getAttribute("href"))!, page.url());
  expect(parentUrl.pathname).toBe(`/records/${key}`);
  expect(parentUrl.searchParams.has("at")).toBe(false);
  expect(readUrl(parentUrl, "focus").embedded_path).toEqual(selection.embedded_path);
  await owner.click();
  await expect(page.getByRole("heading", { name: "Ghoul", exact: true })).toBeVisible();
  await expect(page.getByRole("heading", { name: /^Consume Flesh\b/ })).toBeFocused();
  await page.goBack();
  await expect(page).toHaveURL(selectedUrl.href);
  await expect(page.getByRole("heading", { name: /^Consume Flesh\b/ })).toBeVisible();
  await page.goForward();
  await expect(page).toHaveURL(parentUrl.href);
  await expect(page.getByRole("heading", { name: /^Consume Flesh\b/ })).toBeFocused();
});
test("unknown manual HP stays unknown until corrected and survives reload", async ({
  page,
}) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Unknown HP ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const added = await addEncounterPc(page, path, {
      data: { display_name: "Unknown Hero" },
    });
    expect(added.ok()).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    const current = page.getByRole("button", { name: "Edit Current HP", exact: true });
    await expect(current).toHaveText("—");
    const amount = page.getByRole("textbox", { name: "HP change", exact: true });
    await expect(amount).toBeDisabled();
    await expect(
      page.getByRole("button", { name: "Damage", exact: true }),
    ).toBeDisabled();
    await expect(
      page.getByRole("button", { name: "Heal", exact: true }),
    ).toBeDisabled();
    await current.click();
    const input = page.getByRole("textbox", { name: "Current HP", exact: true });
    await expect(input).toHaveValue("");
    await input.fill("12");
    await input.press("Enter");
    await expect(current).toHaveText("12");
    await expect(amount).toBeEnabled();
    await amount.fill("1");
    await expect(
      page.getByRole("button", { name: "Damage", exact: true }),
    ).toBeEnabled();
    await expect(page.getByRole("button", { name: "Heal", exact: true })).toBeEnabled();
    const saved = await (await page.request.get(path)).json();
    expect(saved.participants).toHaveLength(1);
    expect(saved.participants[0].current_hp).toBe(12);
    expect(saved.participants[0].max_hp ?? null).toBeNull();
    await page.reload();
    await expect(current).toHaveText("12");
    await expect(amount).toHaveValue("");
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("saved list creation and adding an exact source survive reload", async ({
  page,
}) => {
  const suffix = Date.now().toString();
  await page.goto("/lists");
  await page.getByRole("button", { name: "New list", exact: true }).click();
  const listDialog = page.getByRole("dialog");
  await listDialog.getByLabel("Name", { exact: true }).fill("Browser List " + suffix);
  const created = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/lists" &&
      response.request().method() === "POST",
  );
  await listDialog.getByRole("button", { name: "Create list", exact: true }).click();
  const { list } = await (await created).json();
  try {
    await expect(page).toHaveURL(/\/lists\/browser-list-/);
    const listUrl = page.url();
    await expect(
      page.getByText("Browser List " + suffix, { exact: true }).first(),
    ).toBeVisible();
    await page.reload();
    await expect(
      page.getByText("Browser List " + suffix, { exact: true }).first(),
    ).toBeVisible();
    await page.goto("/records/pathfinder-bestiary%3ALHHgGSs0ELCR4CYK");
    await page
      .getByRole("button", { name: "Add to list or encounter", exact: true })
      .click();
    await page.getByRole("dialog").getByRole("combobox").click();
    // Ant virtualizes long lists; reveal the option rather than assuming it is mounted.
    const listPopup = page.locator(".atlas-select-popup:visible");
    const listOption = listPopup.getByText("Browser List " + suffix, { exact: true });
    await expect
      .poll(async () => {
        if (await listOption.isVisible()) return true;
        await listPopup
          .locator(".ant-select-dropdown-list-holder")
          .evaluate((element) => {
            element.scrollTop += element.clientHeight;
          });
        return false;
      })
      .toBe(true);
    await listOption.click();
    await page
      .getByRole("dialog")
      .getByRole("button", { name: "Add", exact: true })
      .click();
    await expect(page.getByRole("dialog")).not.toBeVisible();
    await page.goto(listUrl);
    const ghoul = page.locator(
      '[data-record-key="pathfinder-bestiary:LHHgGSs0ELCR4CYK"]',
    );
    await expect(ghoul).toBeVisible();
    await expect(ghoul).toContainText("Ghoul");
    await page.reload();
    await expect(ghoul).toBeVisible();
    await expect(ghoul).toContainText("Ghoul");
  } finally {
    expect((await page.request.delete(`/api/lists/${list.list_key}`)).ok()).toBe(true);
  }
});
test("Ghoul condition-adjusted facts and damaged elite HP survive reload", async ({
  page,
}) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Ghoul conditions ${Date.now()}` },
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
    await page.getByRole("button", { name: "Ghoul", exact: true }).click();
    const reference = page.locator(".encounter-reference");
    const current = page.getByRole("button", { name: "Edit Current HP", exact: true });
    await expect(current).toHaveText("20");
    for (const [label, value] of [
      ["AC", "16"],
      ["Fortitude", "+4"],
      ["Speed", "30 feet"],
    ]) {
      await expect(
        reference
          .locator(".record-fact")
          .filter({ has: page.getByText(label, { exact: true }) }),
      ).toContainText(value);
    }
    await expect(
      reference.getByRole("heading", { name: "Strikes", exact: true }),
    ).toBeVisible();
    await expect(
      reference.getByRole("heading", { name: "Special abilities", exact: true }),
    ).toBeVisible();
    await expect(
      reference.getByRole("link", { name: /^Ghoul Fever/ }).first(),
    ).toBeVisible();
    await expect(
      reference
        .locator(".record-fact")
        .filter({ has: page.getByText("Stealth", { exact: true }) }),
    ).toContainText("+7");
    await current.click();
    const hp = page.getByRole("textbox", { name: "Current HP", exact: true });
    await hp.fill("13");
    await hp.press("Enter");
    await expect(current).toHaveText("13");
    await page
      .getByRole("button", { name: "Participant settings", exact: true })
      .click();
    await page.getByRole("menuitem", { name: "Edit participant", exact: true }).click();
    const settings = page.getByRole("dialog", {
      name: "Participant settings",
      exact: true,
    });
    await settings.getByRole("combobox", { name: "Adjustment", exact: true }).click();
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Elite", { exact: true })
      .click();
    await settings.getByRole("button", { name: "Save", exact: true }).click();
    await expect(settings).toBeHidden();
    await expect(current).toHaveText("23");
    await page.getByRole("button", { name: "Add Condition", exact: true }).click();
    const editor = page.getByRole("dialog", { name: "Add condition", exact: true });
    await editor
      .getByRole("combobox", { name: "Add condition", exact: true })
      .fill("Clumsy");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Clumsy", { exact: true })
      .click();
    await editor.getByRole("button", { name: "Apply", exact: true }).click();
    await expect(editor).toBeHidden();
    await expect(
      page.getByRole("spinbutton", { name: "Clumsy value", exact: true }),
    ).toHaveValue("1");
    await expect(current).toHaveText("23");
    await expect(
      reference
        .locator(".record-fact")
        .filter({ has: page.getByText("AC", { exact: true }) })
        .getByRole("button", { name: "Show value explanation: 17", exact: true }),
    ).toBeVisible();
    await expect(
      reference.getByRole("button", {
        name: "Strike Jaws attack +10",
        exact: true,
      }),
    ).toBeVisible();
    const amount = page.getByRole("textbox", { name: "HP change", exact: true });
    await amount.fill("3");
    await page.getByRole("button", { name: "Damage", exact: true }).click();
    await expect(current).toHaveText("20");
    await amount.fill("3");
    await page.getByRole("button", { name: "Heal", exact: true }).click();
    await expect(current).toHaveText("23");
    await page.reload();
    await page.getByRole("button", { name: "Ghoul", exact: true }).click();
    await expect(
      page.getByRole("spinbutton", { name: "Clumsy value", exact: true }),
    ).toHaveValue("1");
    await expect(current).toHaveText("23");
    const saved = await (await page.request.get(path)).json();
    expect(saved.participants).toHaveLength(1);
    expect(saved.participants[0]).toMatchObject({
      current_hp: 23,
      max_hp: 30,
      participant_variant: "elite",
    });
    expect(saved.participants[0].conditions).toHaveLength(1);
    expect(saved.participants[0].conditions[0]).toMatchObject({
      name: "Clumsy",
      value: 1,
    });
  } finally {
    expect((await page.request.delete(path)).ok()).toBe(true);
  }
});
test("owned Ghoul Fever and named GM passage use actual selected detail routes", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/search?q=%22Ghoul%20Fever%22");
  const ghoul = page.locator(".reference-result").filter({
    has: page.locator('[data-record-key="pathfinder-bestiary:LHHgGSs0ELCR4CYK"]'),
  });
  await ghoul.locator("[data-record-key]").click();
  const feverLink = page
    .getByRole("region", { name: "Record preview", exact: true })
    .getByRole("heading", { name: /^Ghoul Fever/ })
    .getByRole("link", { name: "Ghoul Fever", exact: true })
    .first();
  // Use the parent ability's native link to check the complete owned identity,
  // including action cost, rather than the search match's selected prose field.
  await expect(feverLink).toBeVisible();
  const inlineFever = feverLink.locator("..");
  await expect(inlineFever).toHaveText("Ghoul Fever");
  await expect(inlineFever.locator(".action-cost")).toHaveCount(0);
  await page.goto((await feverLink.getAttribute("href"))!);
  await expect(page).toHaveURL(
    (url) => url.pathname.startsWith("/records/") && url.searchParams.has("at"),
  );
  const fever = page.getByRole("heading", { name: /^Ghoul Fever\b/ });
  await expect(fever).toBeVisible();
  await expect(fever).toHaveText(/^[\s]*Ghoul Fever[\s]*$/);
  await expect(fever.locator("[data-atlas-action-glyph]")).toHaveCount(0);
  await expect(page.getByText(/rises as a Ghoul the next midnight/)).toBeVisible();
  await page.screenshot({
    path: "../../scratch/browser-validation/ghoul-fever.png",
    fullPage: true,
  });
  await page.addInitScript(() =>
    localStorage.setItem(
      "atlas.search.preferences.v1",
      JSON.stringify({ version: 1, matchDisplay: "sections" }),
    ),
  );
  await page.goto("/search?q=%22Soul%20Degradation%22");
  await page.locator(".reference-result").first().locator("[data-record-key]").click();
  await page
    .getByRole("region", { name: "Search matches", exact: true })
    .getByRole("link", { name: "Soul Degradation (Curse 7)", exact: true })
    .first()
    .click();
  await expect(page).toHaveURL((url) => url.searchParams.has("at"));
  await expect(
    page.getByRole("heading", { name: /Soul Degradation/ }).first(),
  ).toBeVisible();
  await expect(page.locator(".prepared-content")).toContainText("Soul Degradation");
  await page.screenshot({
    path: "../../scratch/browser-validation/soul-degradation.png",
    fullPage: true,
  });
  expect(errors).toEqual([]);
});
test("semantic coverage, typed catalog and RollTables remain product surfaces", async ({
  page,
}) => {
  await page.goto("/search?q=%22Dragon%20Form%22");
  await expect(page.getByText(/^Top [\d,]+ matches$/)).toBeVisible();
  await expect(
    page.locator("[data-record-key]").filter({ hasText: "Dragon Form" }).first(),
  ).toBeVisible();
  await page.goto(
    "/search?filter=" +
      encodeURIComponent(
        encodeFilterUrl({
          kind: "compare",
          clause_id: "tables",
          field: "source.document_kind",
          op: "eq",
          value: "RollTable",
        }),
      ),
  );
  await expect(
    page.getByRole("region", { name: "Search results", exact: true }),
  ).toBeVisible();
  const tables = page.locator("[data-record-key]");
  await expect(tables).toHaveCount(25);
  const tableKeys = await tables.evaluateAll((rows) =>
    rows.map((row) => row.getAttribute("data-record-key")),
  );
  expect(tableKeys.every((key) => key?.startsWith("rollable-tables:"))).toBe(true);
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const advanced = page.getByRole("dialog", {
    name: "Advanced filters",
    exact: true,
  });
  await expect(
    advanced.getByRole("combobox", { name: "Add condition", exact: true }),
  ).toBeVisible();
  const importedFilter = decodeFilterUrl(
    new URL(page.url()).searchParams.get("filter")!,
  );
  expect(importedFilter).toMatchObject({
    kind: "compare",
    field: "source.document_kind",
    op: "eq",
    value: "RollTable",
  });
  await expect(page.getByText("Updating results", { exact: true })).not.toBeVisible();
  await page.screenshot({
    path: "../../scratch/browser-validation/rolltables-filter.png",
    fullPage: true,
  });
  await page.goto("/records/rollable-tables%3AN0pDFNCffTe2Du39");
  await expect(
    page.getByRole("heading", { name: "Wellspring Surges", exact: true }),
  ).toBeVisible();
  const resultRows = page.getByRole("table").locator("tbody tr");
  await expect(resultRows).toHaveCount(20);
  await expect(resultRows.first().getByRole("cell").first()).toHaveText("1");
  await expect(resultRows.first()).toContainText("Energy Unleashed");
  await expect(resultRows.last().getByRole("cell").first()).toHaveText("20");
  await expect(resultRows.last()).toContainText("Spell Surge");
  await expect(page.getByRole("button", { name: "Roll", exact: true })).toBeEnabled();
  await page.screenshot({
    path: "../../scratch/browser-validation/rolltable-detail.png",
    fullPage: true,
  });
});
test("versions compare complete records and Similar hands off to Search with browser history", async ({
  page,
}) => {
  const seed = "equipment-srd:7jolv0cuttvjI1JD";
  const relatedRequests: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).pathname === "/api/related")
      relatedRequests.push(request.url());
  });
  await page.goto(`/records/${seed}`);
  await expect(
    page.getByRole("heading", { name: "Wovenwood Shield (Minor)", exact: true }),
  ).toBeVisible();
  expect(relatedRequests).toHaveLength(0);
  const response = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/related" &&
      response.request().method() === "POST",
  );
  await page
    .getByRole("button", { name: "Explore related records", exact: true })
    .click();
  const availability: RelatedRecordsView = await (await response).json();
  expect(availability.variants.kind).toBe("content");
  const explore = page.getByRole("region", { name: "Explore record", exact: true });
  await explore.getByRole("tab", { name: "Versions", exact: true }).click();
  const variant = explore.locator(".reference-result").filter({
    has: page.getByRole("link", { name: /^Wovenwood Shield \(Moderate\)/ }),
  });
  const compare = variant.getByRole("button", { name: "Compare", exact: true });
  await compare.click();
  const dialog = page.getByRole("dialog", { name: "Variant comparison", exact: true });
  await expect(
    dialog.getByRole("heading", { name: "Wovenwood Shield (Minor)", exact: true }),
  ).toBeVisible();
  await expect(
    dialog.getByRole("heading", { name: "Wovenwood Shield (Moderate)", exact: true }),
  ).toBeVisible();
  await expect(dialog.getByText("85 gp", { exact: true })).toBeVisible();
  await expect(dialog.getByText("850 gp", { exact: true })).toBeVisible();
  await expect(
    dialog.getByRole("button", { name: "Explore related records", exact: true }),
  ).toHaveCount(0);
  await dialog.press("Escape");
  await expect(dialog).not.toBeVisible();
  await expect(compare).toBeFocused();
  await compare.press("Enter");
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Close", exact: true }).click();
  await expect(compare).toBeFocused();
  const similarResponse = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/search/page" &&
      response.request().postDataJSON()?.criteria?.kind === "similar_records",
  );
  await explore.getByRole("tab", { name: "Similar", exact: true }).click();
  const similar: SearchResultsPage = await (await similarResponse).json();
  expect(similar.mode.kind).toBe("similar_records");
  expect(similar.page.size).toBe(5);
  expect(similar.rows.length).toBeGreaterThan(0);
  expect(similar.rows.every((row) => row.record.record_key !== seed)).toBe(true);
  await expect(explore.locator(".reference-result")).toHaveCount(similar.rows.length);
  await expect(
    explore.getByRole("button", { name: /Next page|See more/i }),
  ).toHaveCount(0);
  const search = explore.getByRole("link", {
    name: "Search similar records",
    exact: true,
  });
  await expect(search).not.toHaveClass(/ant-btn-primary/);
  await search.click();
  expect(new URL(page.url()).searchParams.get("similar")).toBe(seed);
  await expect(
    page
      .locator(".reference-search-entry--similar")
      .getByRole("link", { name: "Wovenwood Shield (Minor)", exact: true }),
  ).toHaveAttribute("href", `/records/${seed}`);
  await expect(page.getByText("Top matches", { exact: true })).toBeVisible();
  await page.reload();
  await expect(
    page
      .locator(".reference-search-entry--similar")
      .getByRole("link", { name: "Wovenwood Shield (Minor)", exact: true }),
  ).toHaveAttribute("href", `/records/${seed}`);
  await page.goBack();
  await expect(
    explore.getByRole("tab", { name: "Similar", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await page.goBack();
  await expect(
    page.getByRole("button", { name: "Explore related records", exact: true }),
  ).toBeVisible();
  await expect(explore).not.toBeVisible();
  await page.goForward();
  await expect(
    explore.getByRole("tab", { name: "Similar", exact: true }),
  ).toHaveAttribute("aria-selected", "true");
  await search.click();
  await page
    .getByRole("button", { name: "Clear similar criterion", exact: true })
    .click();
  await expect(page).not.toHaveURL(/similar=/);
  await page
    .getByRole("combobox", { name: "Search records", exact: true })
    .fill("dragon");
  await page
    .getByRole("combobox", { name: "Search records", exact: true })
    .press("Enter");
  await expect(
    page.getByRole("combobox", { name: "Search records", exact: true }),
  ).toHaveValue("dragon");
  await expect(page).toHaveURL(
    (url) => url.searchParams.get("q") === "dragon" && !url.searchParams.has("similar"),
  );
});
test("missing keys and malformed selected routes report errors", async ({ page }) => {
  await page.goto("/records/spells-srd%3A0000000000000000");
  await expect(page.getByRole("alert")).toContainText("Record unavailable");
  await expect(page.getByRole("alert")).toContainText(
    "This record is not present in the current reference collection.",
  );
  await expect(page.getByRole("button", { name: "Retry", exact: true })).toBeVisible();
  await page.goto("/records/pathfinder-bestiary%3ALHHgGSs0ELCR4CYK?at=99.invalid");
  await expect(page.getByRole("alert")).toContainText("This link couldn’t be restored");
  await page.goto("/records/spells-srd%3A0000000000000000?at=99.invalid");
  await expect(page.getByRole("alert")).toContainText("This link couldn’t be restored");
});

for (const width of [1440, 390]) {
  test(`Psychic Similar follows the document from preview to copied Search and Custom sections at ${width}px`, async ({
    page,
    context,
  }, info) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height: width === 390 ? 844 : 1000 });
    const record_key = "journals:kzxu2dI7tFxv6Ix6";
    const embedded_path = [
      { collection: "/pages", identity: { Stable: "KVoEUJBAbAFUJTqw" } },
    ];
    await page.goto(
      recordUrl({
        record_key,
        embedded_path,
        field: null,
        passage: null,
        source_fingerprint: null,
      }),
    );
    await expect(
      page.getByRole("heading", { name: "Psychic", exact: true }),
    ).toBeVisible();
    await page
      .getByRole("button", { name: "Explore related records", exact: true })
      .click();
    const explore = page.getByRole("region", { name: "Explore record" });
    const previewRequest = page.waitForResponse(
      (response) =>
        response.url().endsWith("/api/search/page") &&
        response.request().postDataJSON()?.criteria?.kind === "similar_records",
    );
    await explore.getByRole("tab", { name: "Similar", exact: true }).click();
    const response = await previewRequest;
    expect(response.ok()).toBeTruthy();
    const preview: SearchResultsPage = await response.json();
    expect(preview.mode).toMatchObject({
      kind: "similar_records",
      source: { title: "Psychic", seed: { record_key, embedded_path } },
    });
    await expect(explore.locator(".reference-result")).toHaveCount(5);
    await info.attach("Psychic preview", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    const handoff = explore.getByRole("link", { name: "Search similar records" });
    const copied = await handoff.getAttribute("href");
    const fullRanking = page.waitForResponse(
      (response) =>
        response.url().endsWith("/api/search/page") &&
        response.request().postDataJSON()?.criteria?.kind === "similar_records",
    );
    await handoff.click();
    await expect(
      page
        .locator(".reference-search-entry--similar")
        .getByRole("link", { name: "Psychic", exact: true }),
    ).toBeVisible();
    const full: SearchResultsPage = await (await fullRanking).json();
    expect(full.mode).toEqual(preview.mode);
    expect(full.rows.slice(0, 5).map((row) => row.record.record_key)).toEqual(
      preview.rows.map((row) => row.record.record_key),
    );
    const restored = await context.newPage();
    await restored.setViewportSize({ width, height: width === 390 ? 844 : 1000 });
    await restored.goto(new URL(copied!, page.url()).href);
    await expect(
      restored
        .locator(".reference-search-entry--similar")
        .getByRole("link", { name: "Psychic", exact: true }),
    ).toBeVisible();
    await restored
      .getByRole("button", { name: "Search settings", exact: true })
      .click();
    await restored
      .getByRole("button", { name: "Choose sections", exact: true })
      .click();
    const dialog = restored.getByRole("dialog", { name: "Choose sections" });
    const group = dialog.getByRole("checkbox", {
      name: "All sections in Psychic",
      exact: true,
    });
    await expect(group).toBeChecked();
    await expect(
      dialog.getByRole("checkbox", { name: /^All sections in / }),
    ).toHaveCount(1);
    await expect(
      dialog.getByRole("checkbox", { name: "Roleplaying the Psychic", exact: true }),
    ).toBeVisible();
    if (width === 1440)
      await expect(
        dialog.getByRole("heading", { name: "Psychic", exact: true }),
      ).toBeVisible();
    await info.attach("Psychic sections", {
      body: await restored.screenshot(),
      contentType: "image/png",
    });
    await group.uncheck();
    await dialog
      .getByRole("checkbox", { name: "Psychic Spellcasting", exact: true })
      .check();
    const changed = restored.waitForResponse(
      (response) =>
        response.url().endsWith("/api/search/page") &&
        response.request().postDataJSON()?.criteria?.source_sections === "custom",
    );
    await dialog.getByRole("button", { name: "Apply", exact: true }).click();
    const subset = await changed;
    expect(subset.ok()).toBeTruthy();
    expect(subset.request().postDataJSON().criteria).toMatchObject({
      embedded_path,
      similarity: { parts: [expect.any(String)] },
    });
    await expect(restored.locator(".reference-search-entry--similar")).toContainText(
      "Psychic",
    );
    await restored.close();
    await page.goBack();
    await expect(explore.getByRole("tab", { name: "Similar" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });
}

test("full Search preserves the source title and opens the control for the failed comparison", async ({
  page,
}) => {
  const root = "journals:kzxu2dI7tFxv6Ix6";
  await page.goto("/search?similar=" + root);
  const source = page
    .locator(".reference-search-entry--similar")
    .getByRole("link", { name: "Classes", exact: true });
  await expect(source).toBeVisible();
  await page.getByRole("button", { name: "Choose sections", exact: true }).click();
  const sections = page.getByRole("dialog", { name: "Choose sections" });
  await expect(sections).toBeVisible();
  await sections.getByRole("button", { name: "Cancel", exact: true }).click();
  // Candidate work depends on the corpus. Keep the genuine title lookup and
  // filter UI, and deterministically exercise the separate candidate response.
  await page.route("**/api/search/page", async (route) => {
    if (route.request().postDataJSON()?.criteria?.kind !== "similar_records")
      return route.continue();
    await route.fulfill({
      status: 400,
      json: { code: "similarity_candidate_limit", message: "bounded candidate work" },
    });
  });
  await page.reload();
  await expect(source).toBeVisible();
  await page.getByRole("button", { name: "Narrow results", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Advanced filters" })).toBeVisible();
  expect(new URL(page.url()).searchParams.get("similar")).toBe(root);
});

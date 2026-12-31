import { addReviewedRecord } from "../reviewedAddition";
import { addEncounterPc } from "../encounterPc";
import { markdownSource } from "./markdownEditor";
import { expect, test } from "./fixtures";
import { activate, noPageOverflow } from "./reading";
import { expectControlGaps } from "./controlGeometry";

test("blank encounter names keep Create and Settings drafts open for correction", async ({
  page,
}, info) => {
  const name = `Patrol ${info.project.name} ${Date.now()}`;
  const corrected = `${name} revised`;
  await page.goto("/encounters");
  await activate(
    page.getByRole("button", { name: "New encounter", exact: true }),
    info,
  );
  const create = page.getByRole("dialog", { name: "New encounter", exact: true });
  const input = create.getByLabel("Name", { exact: true });
  const submit = create.getByRole("button", { name: "Create encounter", exact: true });
  await input.fill("   ");
  await activate(submit, info);
  await expect(create.getByText("Name is required.", { exact: true })).toBeVisible();
  await expect(input).toHaveValue("   ");
  await page.screenshot({
    path: info.outputPath("encounter-create-blank-name.png"),
    animations: "disabled",
  });

  await input.fill(name);
  const created = page.waitForResponse(
    (response) =>
      new URL(response.url()).pathname === "/api/encounters" &&
      response.request().method() === "POST",
  );
  await activate(submit, info);
  const response = await created;
  expect(response.ok()).toBeTruthy();
  const { encounter } = await response.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    await expect(page).toHaveURL(new RegExp(`/encounters/${encounter.slug}$`));
    await page.goto("/encounters");
    await activate(
      page.getByRole("button", { name: `Edit ${name}`, exact: true }),
      info,
    );
    const settings = page.getByRole("dialog", { name: "Settings", exact: true });
    const title = settings.getByLabel("Name", { exact: true });
    const save = settings.getByRole("button", { name: "Save", exact: true });
    const description = settings.getByRole("textbox", { name: "Description" });
    await description.fill("Night patrol");
    await title.fill("   ");
    await activate(save, info);
    await expect(
      settings.getByText("Name is required.", { exact: true }),
    ).toBeVisible();
    await expect(title).toHaveValue("   ");
    await expect(description).toHaveValue("Night patrol");
    await page.screenshot({
      path: info.outputPath("encounter-settings-blank-name.png"),
      animations: "disabled",
    });
    await title.fill(corrected);
    await activate(save, info);
    await expect(settings).toBeHidden();
    const saved = await (await page.request.get(path)).json();
    expect(saved.encounter.name).toBe(corrected);
    expect(saved.encounter.description).toBe("Night patrol");
  } finally {
    await page.request.delete(path);
  }
});

test("the hazard badge, reference and state action stay together through activation", async ({
  page,
}, info) => {
  const name = `Hazard header ${Date.now()}`;
  const created = await page.request.post("/api/encounters", { data: { name } });
  expect(created.ok()).toBe(true);
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const added = await addReviewedRecord(page.request, path, {
      data: {
        request_id: crypto.randomUUID(),
        record_ref: "browser-hazards:chime00000000001",
        quantity: 1,
      },
    });
    expect(added.ok()).toBe(true);
    await page.goto("/encounters");
    const indexRow = page
      .getByRole("row")
      .filter({ has: page.getByRole("link", { name, exact: true }) });
    const rowActions = indexRow.getByRole("button");
    await expectControlGaps(rowActions, 4, 2);
    const heights = await rowActions.evaluateAll((buttons) =>
      buttons.map((button) => button.getBoundingClientRect().height),
    );
    expect(heights[0]).toBe(heights[1]);
    await activate(indexRow.getByRole("link", { name, exact: true }), info);
    await activate(
      page.getByRole("button", { name: "Warning Chime", exact: true }),
      info,
    );

    const header = page.locator(".encounter-reference__header");
    const badge = header.getByText("Simple Hazard 7", { exact: true });
    const book = header.getByRole("link", { name: "View hazard reference" });
    const disable = header.getByRole("button", { name: "Disable", exact: true });
    const activateHazard = header.getByRole("button", {
      name: "Activate",
      exact: true,
    });
    for (const status of [disable, activateHazard]) {
      await expectControlGaps(badge.or(book).or(status), 8, 3);
      await activate(status, info);
    }
    await expect(disable).toBeEnabled();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(path);
  }
});

test("overnight review reopens a stale draft and checks current values after a lost response", async ({
  page,
}, info) => {
  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: `Recovery conflict ${info.project.name} ${Date.now()}` },
    })
  ).json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  const add = async (name: string, hp: number) => {
    const response = await addEncounterPc(page, path, {
      data: {
        display_name: name,
        max_hp: 30,
        current_hp: hp,
        initiative: 15,
      },
    });
    expect(response.ok()).toBeTruthy();
  };
  try {
    await add("Resting hero", 10);
    await page.goto(`/encounters/${encounter.slug}`);
    const cog = page.getByRole("button", { name: "Encounter actions", exact: true });
    const open = async () => {
      await activate(cog, info);
      await activate(
        page.getByRole("menuitem", { name: "Rest overnight", exact: true }),
        info,
      );
      return page.getByRole("dialog", { name: "Rest overnight", exact: true });
    };
    const dialog = await open();
    const amount = dialog.getByRole("spinbutton", {
      name: "HP recovery for Resting hero",
      exact: true,
    });
    const apply = dialog.getByRole("button", { name: "Rest overnight", exact: true });
    await amount.fill("7");
    await expect(apply).toBeEnabled();
    await add("Later arrival", 1);
    await amount.fill("8");
    await expect(dialog.getByRole("alert")).toHaveText(
      /Close this review and reopen it/,
    );
    await expect(amount).toHaveValue("8");
    await expect(apply).toBeDisabled();
    await expect(
      dialog.getByRole("checkbox", { name: "Rest Resting hero", exact: true }),
    ).toBeChecked();
    await expect(
      dialog.getByRole("checkbox", { name: "Rest Later arrival", exact: true }),
    ).toHaveCount(0);
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(cog).toBeFocused();
    const reopened = await open();
    await expect(
      reopened.getByRole("checkbox", { name: "Rest Later arrival", exact: true }),
    ).toBeChecked();
    await reopened
      .getByRole("spinbutton", { name: "HP recovery for Resting hero", exact: true })
      .fill("8");
    await reopened
      .getByRole("spinbutton", { name: "HP recovery for Later arrival", exact: true })
      .fill("5");
    const submit = reopened.getByRole("button", {
      name: /^(loading )?Rest overnight$/,
    });
    await expect(submit).toBeEnabled();
    await noPageOverflow(page);
    let submissions = 0;
    await page.route("**/api/encounters/*/recovery", async (route) => {
      submissions += 1;
      const saved = await route.fetch();
      expect(saved.ok()).toBeTruthy();
      await route.abort("connectionfailed");
    });
    await activate(submit, info);
    await expect(
      reopened.getByText("Recovery could not be confirmed", { exact: true }),
    ).toBeVisible();
    await expect(submit).toBeDisabled();
    const saved = await (await page.request.get(path)).json();
    expect(saved.participants.map((p: { current_hp: number }) => p.current_hp)).toEqual(
      [18, 6],
    );
    expect(submissions).toBe(1);
    await page.screenshot({
      path: info.outputPath("uncertain-recovery.png"),
      animations: "disabled",
    });
    await activate(
      reopened.getByRole("button", { name: "Close", exact: true }).last(),
      info,
    );
    await expect(reopened).toBeHidden();
    const latest = await open();
    await expect(
      latest
        .getByRole("row", { name: /Resting hero/ })
        .getByText("18", { exact: true })
        .first(),
    ).toBeVisible();
    expect(submissions).toBe(1);
  } finally {
    expect((await page.request.delete(path, { timeout: 5000 })).ok()).toBe(true);
  }
});

test("inline HP formulas stay bounded without displacing facts or actions", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `HP formulas ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addEncounterPc(page, path, {
          data: {
            display_name: "Formula Hero",
            current_hp: 300,
            max_hp: 500,
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Formula Hero", exact: true }),
      info,
    );
    const current = page.getByRole("button", { name: "Edit Current HP", exact: true });
    const panel = page.locator(".encounter-hp-panel");
    const actions = panel.locator(".encounter-hp-panel__actions");
    await expect(actions.getByRole("button")).toHaveCount(2);
    await activate(current, info);
    const input = page.getByRole("textbox", { name: "Current HP", exact: true });
    const shortWidth = (await input.boundingBox())!.width;
    const expectVisibleFormula = async (field: typeof input) => {
      // WebKit reserves a couple of caret pixels within the leading padding.
      const { overflow, hiddenStart } = await field.evaluate((node) => ({
        overflow: node.scrollWidth - node.clientWidth,
        hiddenStart:
          Math.abs(node.scrollLeft) - parseFloat(getComputedStyle(node).paddingLeft),
      }));
      expect(overflow).toBeLessThanOrEqual(2);
      expect(hiddenStart).toBeLessThanOrEqual(0);
    };
    // Check glyph visibility before the wider status group consumes the row cap.
    for (const draft of ["300+300", "888+888"]) {
      await input.fill("");
      await input.pressSequentially(draft);
      await expectVisibleFormula(input);
    }
    await input.press("Escape");
    const state = await (await page.request.get(path)).json();
    expect(
      (
        await page.request.patch(
          `${path}/participants/${state.participants[0].participant_key}/life-settings`,
          {
            data: {
              request_id: crypto.randomUUID(),
              expected_encounter_revision: state.revision,
              track_dying: false,
            },
          },
        )
      ).ok(),
    ).toBeTruthy();
    await page.reload();
    await activate(
      page.getByRole("button", { name: "Formula Hero", exact: true }),
      info,
    );
    await activate(current, info);
    await expect(actions.getByRole("button")).toHaveCount(3);
    const actionPosition = (await actions.boundingBox())!;
    const expectBoundedRow = async (field: typeof input) => {
      const panelBounds = (await panel.boundingBox())!;
      const fieldBounds = (await field.boundingBox())!;
      const groupBounds = (await actions.boundingBox())!;
      expect(fieldBounds.x).toBeGreaterThanOrEqual(panelBounds.x);
      expect(fieldBounds.x + fieldBounds.width).toBeLessThanOrEqual(
        panelBounds.x + panelBounds.width + 1,
      );
      expect(Math.abs(groupBounds.x - actionPosition.x)).toBeLessThan(2);
      expect(Math.abs(groupBounds.y - actionPosition.y)).toBeLessThan(2);
      const buttons = actions.getByRole("button");
      await expect(buttons).toHaveCount(3);
      for (const button of await buttons.all()) {
        const bounds = (await button.boundingBox())!;
        expect(bounds.x).toBeGreaterThanOrEqual(panelBounds.x);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(
          panelBounds.x + panelBounds.width + 1,
        );
        expect(Math.abs(bounds.y - groupBounds.y)).toBeLessThan(2);
      }
      const maximum = (await panel.locator(".encounter-hp-maximum").boundingBox())!;
      const values = panel.locator(".encounter-hp-panel__values");
      const valuesBounds = (await values.boundingBox())!;
      for (const fact of await values.locator(":scope > *").all()) {
        const bounds = (await fact.boundingBox())!;
        expect(bounds.x).toBeGreaterThanOrEqual(valuesBounds.x - 1);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(
          valuesBounds.x + valuesBounds.width + 1,
        );
      }
      if (!(await values.getByRole("textbox").count())) {
        expect(fieldBounds.x).toBeGreaterThanOrEqual(
          valuesBounds.x + valuesBounds.width,
        );
      }
      expect(
        Math.abs(
          maximum.y + maximum.height / 2 - fieldBounds.y - fieldBounds.height / 2,
        ),
      ).toBeLessThan(3);
      await noPageOverflow(page);
    };
    for (const draft of ["300+300", "888+888"]) {
      await input.fill("");
      await input.pressSequentially(draft);
      await expectBoundedRow(input);
    }
    const formula = "300 - 10 + 5 - 2";
    await input.fill(formula);
    const grownWidth = (await input.boundingBox())!.width;
    expect(grownWidth).toBeGreaterThan(shortWidth + 8);
    await expectBoundedRow(input);
    await input.fill(`300${"+1".repeat(180)}`);
    await expectBoundedRow(input);
    expect(await input.evaluate((node) => node.scrollWidth > node.clientWidth)).toBe(
      true,
    );
    await input.fill("300");
    expect((await input.boundingBox())!.width).toBeLessThan(grownWidth);
    await input.press("Escape");
    await expect(current).toHaveText("300");
    await activate(current, info);
    await input.fill(formula);
    await input.press("Enter");
    await expect(current).toHaveText("293");

    await activate(
      page.getByRole("button", { name: "Add temp HP", exact: true }),
      info,
    );
    const temporary = page.getByRole("textbox", { name: "Temporary HP", exact: true });
    await temporary.pressSequentially("300+300");
    await expectVisibleFormula(temporary);
    await expectBoundedRow(temporary);
    await temporary.fill(`300${"+1".repeat(180)}`);
    await expectBoundedRow(temporary);
    expect(
      await temporary.evaluate((node) => node.scrollWidth > node.clientWidth),
    ).toBe(true);
    await temporary.fill(formula);
    await temporary.press("Enter");
    const editTemporary = page.getByRole("button", {
      name: "Edit Temporary HP",
      exact: true,
    });
    await expect(editTemporary).toHaveText("293");
    await activate(editTemporary, info);
    await temporary.fill(`300${"+1".repeat(180)}`);
    await expectBoundedRow(temporary);
    await temporary.fill("");
    await temporary.press("Enter");
    await expect(
      page.getByRole("button", { name: "Add temp HP", exact: true }),
    ).toBeFocused();
    const saved = await (await page.request.get(path)).json();
    expect(saved.participants[0].current_hp).toBe(293);
    expect(saved.participants[0].temporary_hp).toBe(0);
    await noPageOverflow(page);
  } finally {
    expect((await page.request.delete(path)).ok()).toBeTruthy();
  }
});

test("persistent form uses visible workarea, flat DC, accessible damage row and stable focused editing", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Forms checkpoint ${Date.now()}` },
  });
  expect(created.ok()).toBe(true);
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addEncounterPc(page, path, {
          data: {
            display_name: "Form Hero",
            initiative: 20,
            current_hp: 30,
            max_hp: 30,
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(page.getByRole("button", { name: "Form Hero", exact: true }), info);
    await activate(
      page.getByRole("button", { name: "Add Condition", exact: true }),
      info,
    );
    const dialog = page.getByRole("dialog", { name: "Add condition", exact: true });
    const choice = dialog.getByRole("combobox", { name: "Add condition" });
    await choice.fill("Persistent Damage");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Persistent Damage", { exact: true })
      .click();
    const formula = dialog.getByRole("textbox", { name: "Damage formula" });
    await expect(formula).toHaveAttribute("placeholder", "Formula, e.g. 1d6");
    await expect(dialog.getByRole("spinbutton", { name: "Flat check DC" })).toHaveValue(
      "15",
    );
    await expect(
      dialog.getByRole("combobox", { name: "Persistent recovery" }),
    ).toHaveCount(0);
    await formula.fill("1d6");
    const type = dialog.getByRole("combobox", { name: "Damage type" });
    await type.fill("Fire");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Fire", { exact: true })
      .click();
    const formulaBounds = (await formula.boundingBox())!;
    const typeBounds = (await type.boundingBox())!;
    expect(
      Math.abs(
        formulaBounds.y +
          formulaBounds.height / 2 -
          typeBounds.y -
          typeBounds.height / 2,
      ),
    ).toBeLessThan(3);
    await expect(
      dialog.getByRole("button", { name: "Add duration", exact: true }),
    ).toBeVisible();
    await noPageOverflow(page);
    const bounds = (await dialog.boundingBox())!;
    const viewport = page.viewportSize()!;
    expect(bounds.y).toBeGreaterThanOrEqual(0);
    expect(bounds.y + bounds.height).toBeLessThanOrEqual(viewport.height + 1);
    const applyBounds = (await dialog
      .getByRole("button", { name: "Apply", exact: true })
      .boundingBox())!;
    expect(applyBounds.y + applyBounds.height).toBeLessThanOrEqual(
      bounds.y + bounds.height,
    );
    expect(
      await dialog
        .getByRole("button", { name: "Apply", exact: true })
        .evaluate((button) => !!(button as HTMLButtonElement).form),
    ).toBe(true);
    const before = await dialog.boundingBox();
    await formula.focus();
    await formula.press("End");
    await formula.pressSequentially("+1");
    await expect(formula).toBeFocused();
    expect(await dialog.boundingBox()).toEqual(before);
    await page.screenshot({
      path: info.outputPath("persistent-flat-form.png"),
      fullPage: true,
      animations: "disabled",
    });
    await activate(
      dialog.getByRole("button", { name: "Add duration", exact: true }),
      info,
    );
    await expect(dialog.getByRole("combobox", { name: "Whose turn" })).toBeVisible();
    await page.screenshot({
      path: info.outputPath("persistent-duration-form.png"),
      fullPage: true,
      animations: "disabled",
    });
    await activate(dialog.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(dialog).toHaveCount(0);
    const latest = await (await page.request.get(path)).json();
    expect(latest.participants[0].conditions[0].parameters).toMatchObject({
      formula: "1d6+1",
      damage_type: "fire",
      recovery: { kind: "specified", dc: 15 },
    });
  } finally {
    expect((await page.request.delete(path, { timeout: 5000 })).ok()).toBe(true);
  }
});

test("incomplete persistent damage is a reminder without eager errors or automation", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Reminder ${Date.now()}` },
  });
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    await addEncounterPc(page, path, {
      data: {
        display_name: "Reminder Hero",
        initiative: 20,
        current_hp: 30,
        max_hp: 30,
      },
    });
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Reminder Hero", exact: true }),
      info,
    );
    for (const label of ["Strike history", "Relationships", "Action context"])
      await expect(page.getByRole("button", { name: label, exact: true })).toHaveCount(
        0,
      );
    await activate(
      page.getByRole("button", { name: "Add Condition", exact: true }),
      info,
    );
    const dialog = page.getByRole("dialog", { name: "Add condition", exact: true });
    await dialog
      .getByRole("combobox", { name: "Add condition" })
      .fill("Persistent Damage");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Persistent Damage", { exact: true })
      .click();
    await expect(
      dialog.getByRole("button", { name: "Apply", exact: true }),
    ).toBeEnabled();
    await expect(dialog.locator(".ant-form-item-has-error")).toHaveCount(0);
    await activate(
      dialog.getByRole("button", { name: "Add details", exact: true }),
      info,
    );
    await dialog
      .getByRole("textbox", { name: "Condition note" })
      .fill("Burning until the blessing ends");
    await page.screenshot({
      path: info.outputPath("persistent-reminder.png"),
      animations: "disabled",
    });
    await activate(dialog.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(dialog).toBeHidden();
    let detail = await (await page.request.get(path)).json();
    expect(detail.participants[0].conditions[0].parameters.kind).toBe(
      "persistent_damage_reminder",
    );
    expect(detail.participants[0].persistent_damage_groups).toEqual([]);
    await page.reload();
    await activate(
      page.getByRole("button", { name: "Reminder Hero", exact: true }),
      info,
    );
    await expect(
      page.getByText("Burning until the blessing ends", { exact: true }),
    ).toBeVisible();
    await activate(
      page.getByRole("button", { name: "Edit Persistent Damage", exact: true }),
      info,
    );
    const edit = page.getByRole("dialog", {
      name: "Edit Persistent Damage",
      exact: true,
    });
    await edit.getByRole("textbox", { name: "Damage formula" }).fill("1d6");
    await edit.getByRole("combobox", { name: "Damage type" }).fill("Fire");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Fire", { exact: true })
      .click();
    await expect(
      edit.getByRole("button", { name: "Apply", exact: true }),
    ).toBeEnabled();
    await activate(edit.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(edit).toBeHidden();
    detail = await (await page.request.get(path)).json();
    expect(detail.participants[0].persistent_damage_groups).toHaveLength(1);
    expect(detail.participants[0].conditions[0].note).toBe(
      "Burning until the blessing ends",
    );
    const previousEpisode = detail.participants[0].conditions[0].parameters.episode_id;
    expect(previousEpisode).toMatch(/\S/);
    await activate(
      page.getByRole("button", { name: "Edit Persistent Damage", exact: true }),
      info,
    );
    await edit.getByRole("combobox", { name: "Damage type" }).fill("Cold");
    await page
      .locator(".ant-select-dropdown:visible")
      .getByText("Cold", { exact: true })
      .click();
    await expect(
      edit.getByRole("button", { name: "Apply", exact: true }),
    ).toBeEnabled();
    await activate(edit.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(edit).toBeHidden();
    detail = await (await page.request.get(path)).json();
    expect(detail.participants[0].conditions[0].parameters).toMatchObject({
      formula: "1d6",
      damage_type: "cold",
    });
    expect(detail.participants[0].conditions[0].parameters.episode_id).toMatch(/\S/);
    expect(detail.participants[0].conditions[0].parameters.episode_id).not.toBe(
      previousEpisode,
    );
    expect(detail.participants[0].persistent_damage_groups).toHaveLength(1);
    expect(detail.participants[0].conditions[0].note).toBe(
      "Burning until the blessing ends",
    );
    await activate(
      page.getByRole("button", { name: "Edit Persistent Damage", exact: true }),
      info,
    );
    await edit.getByRole("textbox", { name: "Condition note" }).fill("");
    await activate(edit.getByRole("button", { name: "Apply", exact: true }), info);
    await expect(edit).toBeHidden();
    const afterClear = await (await page.request.get(path)).json();
    expect(afterClear.participants[0].conditions[0]).not.toHaveProperty("note");
    expect(afterClear.participants[0].conditions[0].parameters).toEqual(
      detail.participants[0].conditions[0].parameters,
    );
  } finally {
    await page.request.delete(path);
  }
});

test("life status stays compact and stable while saving, without replacing the settings draft", async ({
  page,
}, info) => {
  const { encounter } = await (
    await page.request.post("/api/encounters", {
      data: { name: `Life settings ${Date.now()}` },
    })
  ).json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    expect(
      (
        await addReviewedRecord(page.request, path, {
          data: {
            request_id: crypto.randomUUID(),
            record_ref: "browser-actors:sentinel00000001",
            quantity: 1,
          },
        })
      ).ok(),
    ).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    const detail = await (await page.request.get(path)).json();
    await activate(
      page.locator(
        `[data-participant-key="${detail.participants[0].participant_key}"]`,
      ),
      info,
    );
    await activate(
      page.getByRole("button", { name: "Participant settings", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Edit participant", exact: true }),
      info,
    );
    const dialog = page.getByRole("dialog", {
      name: "Participant settings",
      exact: true,
    });
    const name = dialog.getByRole("textbox", { name: "Participant name", exact: true });
    await name.fill("Unfinished draft");
    await activate(
      dialog.getByRole("checkbox", { name: "Track dying", exact: true }),
      info,
    );
    const dead = dialog.getByRole("radio", { name: "Dead", exact: true });
    await expect(dead).toBeEnabled();
    const group = dialog.getByRole("radiogroup", { name: "Life status" });
    const geometry = await group.evaluate((element) => {
      const labels = [...element.querySelectorAll("label")].map((e) =>
        e.getBoundingClientRect(),
      );
      const box = element.getBoundingClientRect();
      return {
        trailing: box.right - labels.at(-1)!.right,
        width: box.width,
        optionWidth: labels.reduce((n, r) => n + r.width, 0),
      };
    });
    expect(geometry.trailing).toBeGreaterThanOrEqual(-1);
    expect(geometry.trailing).toBeLessThan(8);
    expect(geometry.width - geometry.optionWidth).toBeLessThan(12);
    await expect(
      dialog.getByRole("link", { name: "View creature reference", exact: true }),
    ).toHaveCount(0);
    await dead.scrollIntoViewIfNeeded();
    const nameNode = await name.elementHandle();
    const dialogNode = await dialog.elementHandle();
    let release!: () => void;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    await page.route("**/life-settings", async (route) => {
      await held;
      await route.continue();
    });
    try {
      await activate(dead.locator(".."), info);
      await expect(dead).toBeChecked();
      await expect(name).toBeEnabled();
      // Ant can retain the loading icon's accessible name during its exit motion.
      await expect(
        dialog.getByRole("button", { name: /^(?:loading )?Save$/ }),
      ).toBeDisabled();
      await page.screenshot({
        path: info.outputPath("life-status-pending.png"),
        animations: "disabled",
      });
    } finally {
      release();
    }
    await expect(dead).toBeEnabled();
    await expect(dead).toBeChecked();
    expect(await nameNode!.evaluate((element) => element.isConnected)).toBe(true);
    expect(await dialogNode!.evaluate((element) => element.isConnected)).toBe(true);
    await expect(name).toHaveValue("Unfinished draft");
    await activate(
      dialog.getByRole("radio", { name: "Alive", exact: true }).locator(".."),
      info,
    );
    await expect(
      dialog.getByRole("radio", { name: "Alive", exact: true }),
    ).toBeChecked();
    await expect(
      dialog.getByRole("radio", { name: "Alive", exact: true }),
    ).toBeEnabled();
    await page.screenshot({
      path: info.outputPath("life-status-confirmed.png"),
      animations: "disabled",
    });
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(dialog).toBeHidden();
    const original = page.getByRole("link", {
      name: "View creature reference",
      exact: true,
    });
    await expect(original).toBeVisible();
    expect(await original.getAttribute("href")).toContain(
      "/records/browser-actors:sentinel00000001",
    );
  } finally {
    expect((await page.request.delete(path, { timeout: 5000 })).ok()).toBe(true);
  }
});

test("overnight review preserves zero healing and unavailable HP through the real client", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Wire recovery ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    for (const participant of [
      { display_name: "Zero hero", current_hp: 0, max_hp: 20 },
      { display_name: "Unknown hero" },
    ]) {
      expect(
        (
          await addEncounterPc(page, path, {
            data: { ...participant },
          })
        ).ok(),
      ).toBeTruthy();
    }
    await page.goto(`/encounters/${encounter.slug}`);
    await activate(
      page.getByRole("button", { name: "Encounter actions", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Rest overnight", exact: true }),
      info,
    );
    const dialog = page.getByRole("dialog", { name: "Rest overnight", exact: true });
    const submit = dialog.getByRole("button", { name: "Rest overnight", exact: true });
    await expect(submit).toBeDisabled();
    await dialog
      .getByRole("spinbutton", { name: "HP recovery for Zero hero", exact: true })
      .fill("0");
    const preview = page.waitForResponse((response) => {
      if (!response.url().endsWith("/recovery/preview")) return false;
      const input = response.request().postDataJSON();
      return (
        input.action.participants.length === 2 &&
        input.action.participants.every(
          (participant: { healing: number | null }) => participant.healing === 0,
        )
      );
    });
    await dialog
      .getByRole("spinbutton", { name: "HP recovery for Unknown hero", exact: true })
      .fill("0");
    const wire = await (await preview).json();
    const zero = wire.participants.find(
      (participant: { display_name: string }) =>
        participant.display_name === "Zero hero",
    );
    const unknown = wire.participants.find(
      (participant: { display_name: string }) =>
        participant.display_name === "Unknown hero",
    );
    expect(zero).toMatchObject({ current_hp: 0, resulting_hp: 0, healing: 0 });
    expect(unknown).toMatchObject({ current_hp: null, resulting_hp: null, healing: 0 });
    await expect(
      dialog
        .getByRole("row")
        .filter({ hasText: "Zero hero" })
        .locator(".encounter-recovery__hp-result"),
    ).toHaveText("0 → 0 / 20");
    await expect(
      dialog
        .getByRole("row")
        .filter({ hasText: "Unknown hero" })
        .locator(".encounter-recovery__hp-result"),
    ).toHaveText("— → …");
    await expect(submit).toBeEnabled();
    await noPageOverflow(page);
    await activate(submit, info);
    await expect(dialog).toBeHidden();
    const saved = await (await page.request.get(path)).json();
    expect(
      saved.participants.find(
        (participant: { display_name: string }) =>
          participant.display_name === "Zero hero",
      ).current_hp,
    ).toBe(0);
    expect(
      saved.participants.find(
        (participant: { display_name: string }) =>
          participant.display_name === "Unknown hero",
      ),
    ).not.toHaveProperty("current_hp");
  } finally {
    expect((await page.request.delete(path, { timeout: 5000 })).ok()).toBe(true);
  }
});

test("encounter settings previews the saved GM note as Markdown and keeps sibling edits", async ({
  page,
}, info) => {
  const source = "## Ambush\n\n[Sentinel](record:browser-actors:sentinel00000001)";
  const created = await page.request.post("/api/encounters", {
    data: { name: `GM note ${Date.now()}`, note: source },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    const reads: string[] = [];
    page.on("request", (request) => {
      const url = new URL(request.url()).pathname;
      if (
        request.method() === "GET" &&
        (url === path ||
          url.startsWith(path + "/") ||
          url === `/api/encounters/${encounter.slug}`)
      )
        reads.push(url);
    });
    await page.goto("/encounters");
    await activate(
      page.getByRole("button", { name: `Edit ${encounter.name}`, exact: true }),
      info,
    );
    const settings = page.getByRole("dialog", { name: "Settings", exact: true });
    const description = settings.getByRole("textbox", { name: "Description" });
    await description.fill("Gatehouse");
    const expand = settings.getByRole("button", { name: "Expand editor" });
    await activate(expand, info);
    const full = page.getByRole("dialog", { name: "Encounter note", exact: true });
    await expect(full.getByRole("button", { name: "Save" })).toHaveCount(0);
    await expect(full.getByRole("textbox", { name: "Description" })).toHaveCount(0);
    await expect
      .poll(() =>
        markdownSource(full.getByRole("textbox", { name: "Note", exact: true })),
      )
      .toBe(source);
    await activate(full.getByText("Preview", { exact: true }), info);
    await expect(full.getByRole("heading", { name: "Ambush" })).toBeVisible();
    await expect(full.getByRole("link", { name: "Sentinel" })).toBeVisible();
    await activate(full.getByRole("button", { name: "Collapse editor" }), info);
    await expect(expand).toBeFocused();
    await expect(description).toHaveValue("Gatehouse");
    await activate(settings.getByRole("button", { name: "Save", exact: true }), info);
    await expect(settings).toBeHidden();
    expect(reads).toEqual([path + "/settings", path + "/settings"]);
    const saved = await (await page.request.get(path + "/settings")).json();
    expect(saved.note).toBe(source);
    expect(saved.encounter.description).toBe("Gatehouse");
  } finally {
    await page.request.delete(path);
  }
});

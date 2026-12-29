import type { APIRequestContext, Locator, Page, TestInfo } from "@playwright/test";
import type { UpdatePartyRequest } from "../../src/generated/http";
import { expect, test } from "./fixtures";
import { activate, noPageOverflow } from "./reading";
import type {
  CharacterSheetResponse,
  EncounterCreateView,
  EncounterDetailView,
  PartyDirectoryView,
  PartyView,
  PcReferenceView,
  ProgressionRequest,
  ProgressionSubjectRequest,
  ProgressionSubjectResponse,
  ProgressionView,
  RecordDetailView,
} from "../../src/generated/atlas";

function exportedCharacter(name: string, level = 7) {
  return JSON.stringify({
    success: true,
    build: {
      name,
      level,
      keyability: "int",
      abilities: { str: 10, dex: 16, con: 14, int: 18, wis: 12, cha: 8 },
      attributes: { ancestryhp: 8, classhp: 6, bonushp: 0, bonushpPerLevel: 0 },
      proficiencies: { stealth: 2, athletics: 0 },
      equipment: [
        ["Rope", 2, "Not Invested"],
        ["Rope", 1, "bag", "Not Invested"],
      ],
      equipmentContainers: { bag: { containerName: "Backpack", backpack: true } },
      feats: [],
      specials: ["Darkvision", "Night sight"],
      spellCasters: [],
    },
  });
}

async function openCharacterSection(
  scope: Page | Locator,
  name: string,
  info: TestInfo,
) {
  const tab = scope.getByRole("tab", { name, exact: true });
  const picker = scope.getByRole("combobox", { name: "Character sheet section" });
  await expect(tab.or(picker)).toBeVisible();
  if (await picker.isVisible()) {
    await activate(picker, info);
    const page = "page" in scope ? scope.page() : scope;
    await activate(page.getByRole("option", { name, exact: true }), info);
  } else {
    await activate(tab, info);
  }
  const pane = scope.getByRole("tabpanel", { name, exact: true });
  await expect(pane).toBeVisible();
  return pane;
}

async function expectSharedChecks(scope: Page | Locator) {
  const checks = scope.getByRole("tabpanel", { name: "Checks", exact: true });
  const attributes = checks.getByRole("region", { name: "Attributes", exact: true });
  await expect(attributes.getByText("Intelligence", { exact: true })).toBeVisible();
  await expect(attributes.getByText("+4", { exact: true })).toBeVisible();
  const skills = checks
    .getByRole("heading", { name: "Skills", exact: true })
    .locator("..");
  const skillRows = skills.getByRole("listitem");
  await expect(skillRows).toHaveCount(16);
  const stealth = skillRows.filter({ hasText: /\bStealth\b/ });
  await expect(stealth.getByText("Trained", { exact: true })).toBeVisible();
  await expect(
    stealth.getByRole("button", { name: "Show details for Stealth: +12" }),
  ).toBeVisible();
  return checks;
}

async function openRuleLinks(
  scope: Page | Locator,
  info: TestInfo,
  importReview = false,
) {
  if (!importReview)
    await activate(scope.getByRole("button", { name: "Character actions" }), info);
  await activate(
    (importReview ? scope : "page" in scope ? scope.page() : scope).getByRole(
      importReview ? "button" : "menuitem",
      { name: "Review imported rule links", exact: true },
    ),
    info,
  );
  const page = "page" in scope ? scope.page() : scope;
  await expect(
    page.getByRole("dialog", { name: "Rule links", exact: true }),
  ).toBeVisible();
  return page.getByRole("dialog", { name: /^(Rule links|Find a rule for .+)$/ });
}

async function createParty(
  request: APIRequestContext,
  name: string,
): Promise<PartyView> {
  const response = await request.post("/api/parties", { data: { name, members: [] } });
  expect(response.ok()).toBe(true);
  return response.json();
}

async function createEncounter(request: APIRequestContext, name: string) {
  const response = await request.post("/api/encounters", { data: { name } });
  expect(response.ok()).toBe(true);
  const { encounter } = (await response.json()) as EncounterCreateView;
  return encounter;
}

async function deleteCharacters(request: APIRequestContext, keys: string[]) {
  for (const key of keys) {
    const path = `/api/characters/${key}`;
    const response = await request.get(path);
    if (response.ok()) {
      const { character_revision } = (await response.json()) as PcReferenceView;
      await request.delete(path, { data: { expected_revision: character_revision } });
    }
  }
}

async function deleteParties(request: APIRequestContext, ...keys: string[]) {
  const { parties } = (await (
    await request.get("/api/parties")
  ).json()) as PartyDirectoryView;
  for (const { party_key, revision } of parties) {
    if (keys.includes(party_key))
      await request.delete(`/api/parties/${party_key}`, {
        data: { expected_revision: revision },
      });
  }
}

test("rule pagination restarts after a reference library change and links the recovered rule", async ({
  page,
}, info) => {
  const json = exportedCharacter("Rule pagination " + Date.now());
  const preview = await page.request.post("/api/characters/pathbuilder/preview", {
    data: { json },
  });
  expect(preview.ok()).toBeTruthy();
  const { artifact_generation } = await preview.json();
  const saved = await page.request.post("/api/characters/pathbuilder", {
    data: {
      json,
      request_id: crypto.randomUUID(),
      expected_artifact_generation: artifact_generation,
    },
  });
  expect(saved.ok()).toBeTruthy();
  const { character_key } = await saved.json();
  const pendingLink = Promise.withResolvers<void>();
  try {
    const requests: Array<[number, string | null]> = [];
    await page.route("**/api/search/page", async (route) => {
      const request = route.request().postDataJSON();
      if (request.criteria.query !== "Darkvision") return route.continue();
      requests.push([
        request.page.number,
        request.expected_artifact_generation ?? null,
      ]);
      const response = await route.fetch({
        postData: {
          ...request,
          page: { ...request.page, number: 1 },
          expected_artifact_generation: null,
        },
      });
      if (request.page.number === 2) {
        return route.fulfill({
          response,
          status: 409,
          json: { code: "artifact_generation_changed", message: "Library changed" },
        });
      }
      const data = await response.json();
      const old = requests.length === 1;
      const rows = [
        data.rows[0],
        ...Array.from({ length: old ? 9 : 8 }, (_, i) => ({
          ...data.rows[0],
          record: {
            ...data.rows[0].record,
            record_key: `feats:fixture${i}`,
            title: `Fixture rule ${i}`,
          },
        })),
      ];
      return route.fulfill({
        response,
        json: {
          ...data,
          rows,
          artifact_generation: old ? "prior-library" : artifact_generation,
          page: {
            ...data.page,
            count: rows.length,
            total: old ? 11 : 9,
            next_page: old ? 2 : null,
            has_more: old,
          },
        },
      });
    });
    await page.goto(`/characters/${character_key}`);
    const pane = await openCharacterSection(page, "Progression", info);
    const shortcut = pane.getByRole("button", { name: "Find rule for Night sight" });
    await activate(shortcut, info);
    const modal = page.getByRole("dialog", { name: "Find a rule for Night sight" });
    await expect(
      modal.getByRole("heading", { name: "Find a rule for Night sight" }),
    ).toBeVisible();
    await expect(modal.getByRole("button", { name: "Back to rule links" })).toHaveCount(
      0,
    );
    await activate(modal.getByRole("button", { name: "Close", exact: true }), info);
    await expect(modal).toBeHidden();
    await expect(pane).toBeVisible();
    await expect(shortcut).toBeFocused();
    await activate(shortcut, info);
    await expect(modal).toBeVisible();
    if (!info.project.use.hasTouch) {
      await page.keyboard.press("Escape");
      await expect(modal).toBeHidden();
      await expect(pane).toBeVisible();
      await expect(shortcut).toBeFocused();
      await activate(shortcut, info);
    }
    const search = page.getByRole("searchbox", { name: "Search Atlas rules" });
    await search.fill("Darkvision");
    await search.press("Enter");
    await activate(page.getByRole("button", { name: "Next Page" }), info);
    await expect(page.getByText("9 results", { exact: true })).toBeVisible();
    expect(requests).toEqual([
      [1, null],
      [2, "prior-library"],
      [1, null],
    ]);
    await expect(page.getByRole("group", { name: "Result pages" })).toHaveCount(0);
    await page.screenshot({
      path: info.outputPath("character-rule-search-recovered.png"),
      animations: "disabled",
    });
    const linkStarted = Promise.withResolvers<void>();
    await page.route(
      `**/api/characters/${character_key}/reference/*`,
      async (route) => {
        linkStarted.resolve();
        await pendingLink.promise;
        await route.continue();
      },
    );
    await activate(page.getByRole("link", { name: /^Darkvision\b/ }), info);
    const pickerUrl = page.url();
    await activate(page.getByRole("button", { name: "Link this rule" }), info);
    await linkStarted.promise;
    await expect(modal.getByRole("button", { name: "Close", exact: true })).toHaveCount(
      0,
    );
    await page.evaluate(
      () =>
        new Promise<void>((resolve) => {
          window.addEventListener("popstate", () => resolve(), { once: true });
          history.back();
        }),
    );
    await expect(page).toHaveURL(pickerUrl);
    await expect(modal).toBeVisible();
    pendingLink.resolve();
    await expect(modal).toBeHidden();
    await expect(pane).toBeVisible();
    await expect(shortcut).toHaveCount(0);
    await expect(
      pane.getByRole("link", { name: "Night sight", exact: true }),
    ).toBeFocused();
    await expect
      .poll(async () => {
        const character = (await (
          await page.request.get(`/api/characters/${character_key}`)
        ).json()) as PcReferenceView;
        return character.sections
          .flatMap((section) => section.abilities)
          .find((ability) => ability.label === "Night sight")?.manual;
      })
      .toBe(true);
  } finally {
    pendingLink.resolve();
    await deleteCharacters(page.request, [character_key]);
  }
});

test("a failed character sheet read can be retried on the same character", async ({
  page,
}, info) => {
  const json = exportedCharacter("Sheet retry " + Date.now());
  const preview = await page.request.post("/api/characters/pathbuilder/preview", {
    data: { json },
  });
  expect(preview.ok()).toBe(true);
  const saved = await page.request.post("/api/characters/pathbuilder", {
    data: {
      json,
      request_id: crypto.randomUUID(),
      expected_artifact_generation: (await preview.json()).artifact_generation,
    },
  });
  expect(saved.ok()).toBe(true);
  const { character_key, character_revision } = await saved.json();
  try {
    await page.route(
      `**/api/characters/${character_key}/sheet`,
      (route) =>
        route.fulfill({
          status: 500,
          contentType: "application/json",
          json: {
            code: "query_failed",
            message: "Could not read the reference catalog.",
          },
        }),
      { times: 1 },
    );
    await page.goto(`/characters/${character_key}`);
    await expect(
      page.getByText("Could not load character sheet", { exact: true }),
    ).toBeVisible();
    await activate(page.getByRole("button", { name: "Retry", exact: true }), info);
    await expect(page.getByText("Max HP", { exact: true })).toBeVisible();
    await expect(page).toHaveURL(new RegExp(character_key));
  } finally {
    await page.request.delete(`/api/characters/${character_key}`, {
      data: { expected_revision: character_revision },
    });
  }
});

test("editing a character waits for its new revision before refreshing the sheet", async ({
  page,
}, info) => {
  const name = `Revision refresh ${info.project.name} ${Date.now()}`;
  const json = exportedCharacter(name);
  const preview = await page.request.post("/api/characters/pathbuilder/preview", {
    data: { json },
  });
  expect(preview.ok()).toBe(true);
  const saved = await page.request.post("/api/characters/pathbuilder", {
    data: {
      json,
      request_id: crypto.randomUUID(),
      expected_artifact_generation: (await preview.json()).artifact_generation,
    },
  });
  expect(saved.ok()).toBe(true);
  const { character_key } = await saved.json();
  const released = Promise.withResolvers<void>();
  const refreshing = Promise.withResolvers<void>();
  let holdHeader = false;
  let sheetReads = 0;
  try {
    await page.route(`**/api/characters/${character_key}/sheet`, async (route) => {
      sheetReads++;
      await route.continue();
    });
    await page.route(`**/api/characters/${character_key}`, async (route) => {
      if (holdHeader && route.request().method() === "GET") {
        refreshing.resolve();
        await released.promise;
      }
      await route.continue();
    });
    await page.goto(`/characters/${character_key}`);
    const hp = page.getByText("Max HP", { exact: true });
    await expect(hp).toBeVisible();
    const firstReads = sheetReads;
    await activate(page.getByRole("button", { name: "Character actions" }), info);
    await activate(page.getByRole("menuitem", { name: "Edit name and level" }), info);
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox", { name: "Name" }).fill(`${name} updated`);
    holdHeader = true;
    await activate(dialog.getByRole("button", { name: "Save changes" }), info);
    await refreshing.promise;
    await expect(hp).toBeVisible();
    expect(sheetReads).toBe(firstReads);
    released.resolve();
    await expect(page.getByRole("heading", { name: `${name} updated` })).toBeVisible();
    await expect.poll(() => sheetReads).toBe(firstReads + 1);
    await expect(hp).toBeVisible();
  } finally {
    released.resolve();
    await deleteCharacters(page.request, [character_key]);
  }
});

test("Pathbuilder character rules stay shared between parties and encounters", async ({
  page,
}, info) => {
  const name = `Pathbuilder ${info.project.name} ${Date.now()}`;
  const party = await createParty(page.request, name);
  const second = await createParty(page.request, `${name} current`);
  const encounter = await createEncounter(page.request, name);
  let characterKey: string | undefined;
  let releaseSearch: (() => void) | undefined;
  try {
    await page.goto("/encounters");
    const characters = page.getByRole("button", { name: "Characters", exact: true });
    const characterPages = page.getByRole("menu", { name: "Characters" });
    await expect(
      page.getByRole("link", { name: "Encounters", exact: true }),
    ).toHaveAttribute("aria-current", "page");
    await activate(characters, info);
    await activate(
      characterPages.getByRole("link", { name: "All characters", exact: true }),
      info,
    );
    await expect(characters).toHaveAttribute("data-active", "true");
    await activate(characters, info);
    await expect(
      characterPages.getByRole("link", { name: "All characters", exact: true }),
    ).toHaveAttribute("aria-current", "page");
    await activate(
      characterPages.getByRole("link", { name: "Parties", exact: true }),
      info,
    );
    const directory = page.getByRole("navigation", {
      name: "Parties",
      includeHidden: true,
    });
    const mountedDirectory = await directory.elementHandle();
    const chooseParty = () =>
      activate(page.locator(`a[href="/parties/${party.party_key}"]`), info);
    await chooseParty();
    await expect(characters).toHaveAttribute("data-active", "true");
    await expect(
      page.getByRole("heading", { name: party.name, exact: true }),
    ).toBeVisible();
    expect(
      await directory.evaluate((node, original) => node === original, mountedDirectory),
    ).toBe(true);
    const backToParties = page.getByRole("link", { name: "Back to parties" });
    const principal = page.locator(".atlas-title-row:visible .atlas-title");
    if ((page.viewportSize()?.width ?? 0) < 768) {
      await expect(principal).toHaveText(party.name);
      await expect(directory).toBeHidden();
      await activate(backToParties, info);
      await expect(
        page.getByRole("heading", { name: "Parties", exact: true }),
      ).toBeVisible();
      await expect(page.locator(`a[href="/parties/${party.party_key}"]`)).toBeFocused();
      await chooseParty();
    } else {
      await expect(principal).toHaveText("Parties");
      await activate(page.locator(`a[href="/parties/${second.party_key}"]`), info);
      await expect(
        page.getByRole("heading", { name: second.name, exact: true }),
      ).toBeVisible();
      await chooseParty();
      expect(
        await directory.evaluate(
          (node, original) => node === original,
          mountedDirectory,
        ),
      ).toBe(true);
    }
    await noPageOverflow(page);
    await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
    await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
    const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
    await importer.getByLabel("Pathbuilder JSON").fill(exportedCharacter("Aster"));
    await activate(
      importer.getByRole("button", { name: "Continue", exact: true }),
      info,
    );
    await expect(
      importer.getByRole("textbox", { name: "Pathbuilder JSON" }),
    ).toBeHidden();
    await expect(
      importer.getByRole("heading", { name: /Aster.*Level 7/ }),
    ).toBeVisible();
    await expect(importer.getByText("1 linked · 1 unlinked")).toBeVisible();
    const importRules = await openRuleLinks(importer, info, true);
    await expect(importRules.getByRole("heading", { name: /^Features/ })).toBeVisible();
    await expect(importRules.getByText("Darkvision", { exact: true })).toHaveCount(1);
    await activate(
      importRules.getByRole("button", { name: "Change link for Darkvision" }),
      info,
    );
    const importResult = importRules.getByRole("link", { name: /^Darkvision\b/ });
    if (info.project.use.hasTouch) await activate(importResult, info);
    else await importResult.press("Enter");
    await expect(
      importRules.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    const correction = Promise.withResolvers<Record<string, string>>();
    const applyCorrection = Promise.withResolvers<void>();
    await page.route("**/api/characters/pathbuilder/preview", async (route) => {
      const draftLinks = route.request().postDataJSON().draft_links;
      if (!draftLinks) return route.continue();
      correction.resolve(draftLinks.rule_links);
      await applyCorrection.promise;
      await route.continue();
    });
    await activate(importRules.getByRole("button", { name: "Link this rule" }), info);
    try {
      expect(Object.keys(await correction.promise)).toHaveLength(1);
      await expect(
        importRules.getByText("Fixture darkvision reference content."),
      ).toBeVisible();
      await expect(
        importRules.getByRole("button", { name: "Close", exact: true }),
      ).toHaveCount(0);
    } finally {
      applyCorrection.resolve();
    }
    await expect(
      importRules.getByRole("region", { name: "PC abilities" }),
    ).toBeVisible();
    await activate(
      importRules.getByRole("button", { name: "Close", exact: true }),
      info,
    );
    await expect(importRules).toBeHidden();
    await activate(importer.getByRole("button", { name: "Add to party" }), info);
    await expect(page).toHaveURL(new RegExp(`/parties/${party.party_key}`));
    const importedRow = page.getByRole("row").filter({ hasText: "Aster" });
    const importedLink = importedRow.getByRole("link", { name: "Aster", exact: true });
    const characterPath = await importedLink.getAttribute("href");
    characterKey = characterPath!.split("/").filter(Boolean).at(-1)!;
    await activate(importedLink, info);
    await expect(
      page.getByRole("tabpanel", { name: "Checks", exact: true }),
    ).toBeVisible();
    await expect(page.getByText("Max HP", { exact: true })).toBeVisible();
    await expect(
      page.getByRole("tab", { name: "Rule links", exact: true }),
    ).toHaveCount(0);
    const checks = page.getByRole("tabpanel", { name: "Checks", exact: true });
    const attributes = checks.getByRole("region", { name: "Attributes", exact: true });
    await expect(attributes.getByText("Intelligence", { exact: true })).toBeVisible();
    await expect(checks.getByText("Key ability", { exact: true })).toHaveCount(0);
    await expect(
      checks.getByRole("heading", { name: "Perception & saves", exact: true }),
    ).toBeVisible();
    const athletics = checks
      .getByRole("heading", { name: "Skills", exact: true })
      .locator("..")
      .getByRole("listitem")
      .filter({ hasText: /\bAthletics\b/ });
    await expect(athletics.getByText("Untrained", { exact: true })).toBeVisible();
    await expect(
      athletics.getByRole("button", { name: "Show details for Athletics: +0" }),
    ).toBeVisible();
    const stealth = checks.getByRole("button", {
      name: "Show details for Stealth: +12",
    });
    const modifier = stealth.getByText("+12", { exact: true });
    await expect(modifier).toBeVisible();
    expect(
      await modifier.evaluate((node) => {
        const text = document.createRange();
        text.selectNodeContents(node);
        return text.getClientRects().length;
      }),
    ).toBe(1);
    await activate(stealth, info);
    const stealthDetails = page.getByRole("dialog", {
      name: "Show details for Stealth",
    });
    await expect(
      stealthDetails.getByText("Dexterity modifier", { exact: true }),
    ).toBeVisible();
    await activate(
      stealthDetails.getByRole("button", { name: "Close explanation" }),
      info,
    );
    await activate(
      attributes.getByRole("button", { name: "Show details for Intelligence: +4" }),
      info,
    );
    const intelligence = page.getByRole("dialog", {
      name: "Show details for Intelligence",
    });
    await expect(intelligence.getByText("18", { exact: true })).toBeVisible();
    await activate(
      intelligence.getByRole("button", { name: "Close explanation" }),
      info,
    );
    await page.getByLabel("Find in character", { exact: true }).fill("Key ability");
    await activate(page.getByRole("button", { name: /Key ability.*Profile/ }), info);
    const profile = page.getByRole("tabpanel", { name: "Profile", exact: true });
    await expect(profile.getByText("Intelligence", { exact: true })).toBeVisible();
    await expect(profile.getByText("Key ability", { exact: true })).toBeFocused();
    await expect(profile.locator("[data-character-find-hit]")).toContainText(
      "Key ability",
    );
    await openCharacterSection(page, "Checks", info);
    await expect(page.locator("[data-character-find-hit]")).toHaveCount(0);
    await activate(
      page.getByRole("button", { name: "Show maximum HP calculation" }),
      info,
    );
    const breakdown = page.getByRole("dialog", {
      name: "Show maximum HP calculation",
    });
    await expect(breakdown.getByText("64", { exact: true })).toBeVisible();
    await expect(
      breakdown.getByText("Constitution per level", { exact: true }),
    ).toBeVisible();
    await activate(breakdown.getByRole("button", { name: "Close explanation" }), info);
    await expect(
      checks.getByRole("region", { name: "Skills", exact: true }),
    ).toBeVisible();
    await expect(checks.getByRole("link", { name: "Jump to Skills" })).toHaveCount(0);
    await page.getByLabel("Find in character", { exact: true }).fill("Rope Backpack");
    await activate(
      page.getByRole("button", { name: /Rope.*Inventory.*Backpack/ }),
      info,
    );
    const inventory = page.getByRole("tabpanel", { name: "Inventory", exact: true });
    const backpack = inventory.getByRole("rowgroup").filter({
      has: page.getByRole("heading", { name: "Backpack", exact: true }),
    });
    await expect(backpack).toBeVisible();
    const ropeInBackpack = backpack
      .locator('[tabindex="-1"][id]')
      .filter({ hasText: /^Rope$/ });
    await expect(ropeInBackpack).toBeFocused();
    await expect(ropeInBackpack).toBeInViewport();
    await expect(inventory.getByText("Rope", { exact: true })).toHaveCount(2);
    const reference = await openRuleLinks(page, info);
    const imported = (await (
      await page.request.get(`/api/characters/${characterKey}`)
    ).json()) as PcReferenceView;
    expect(imported).not.toHaveProperty("abilities");
    expect(
      imported.sections
        .flatMap((section) => section.abilities)
        .find((ability) => ability.label === "Darkvision")?.manual,
    ).toBe(true);
    const darkvision = reference.getByRole("button", {
      name: "Darkvision",
      exact: true,
    });
    await expect(reference.getByRole("heading", { name: /^Features/ })).toBeVisible();
    const filter = reference.getByRole("textbox", { name: "Find an ability" });
    await filter.fill("Darkvision");
    const characterUrl = page.url();
    const shell = page.locator("#atlas-main");
    if (info.project.name === "desktop-chromium") {
      expect(
        await shell.evaluate((node) => node.scrollHeight - node.clientHeight),
      ).toBeLessThanOrEqual(1);
    }
    await activate(darkvision, info);
    await expect(page).toHaveURL(/\?ability=/);
    await expect(
      reference.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    if (info.project.name === "desktop-chromium") {
      expect(
        await shell.evaluate((node) => node.scrollHeight - node.clientHeight),
      ).toBeLessThanOrEqual(1);
    }
    const abilityUrl = page.url();
    await page.goBack();
    await expect(page).toHaveURL(characterUrl);
    await expect(filter).toHaveValue("Darkvision");
    await expect(darkvision).toBeFocused();
    await page.goForward();
    await expect(page).toHaveURL(abilityUrl);
    await expect(characters).toHaveAttribute("data-active", "true");
    await expect(
      reference.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    const backToAbilities = reference.getByRole("button", {
      name: "Back to abilities",
      exact: true,
    });
    if (info.project.name === "desktop-chromium") {
      await expect(backToAbilities).toHaveCount(0);
      await expect(
        reference.getByRole("region", { name: "PC abilities" }),
      ).toBeVisible();
      await activate(reference.getByRole("button", { name: "Clear selection" }), info);
    } else {
      await activate(backToAbilities, info);
    }
    await expect(page).toHaveURL(characterUrl);
    await expect(darkvision).toBeFocused();
    await activate(
      reference.getByRole("button", { name: "Link options for Darkvision" }),
      info,
    );
    await expect(
      page.getByRole("menuitem", { name: "Use automatic match" }),
    ).toBeVisible();
    await page.keyboard.press("Escape");
    await filter.fill("sight");
    let started!: () => void;
    const requestStarted = new Promise<void>((resolve) => {
      started = resolve;
    });
    const holdSearch = new Promise<void>((resolve) => {
      releaseSearch = resolve;
    });
    let held = false;
    await page.route("**/api/search/page", async (route) => {
      if (!held && route.request().postDataJSON()?.criteria?.query === "Night sight") {
        held = true;
        started();
        await holdSearch;
      }
      await route.continue();
    });
    await activate(
      reference.getByRole("button", { name: "Search for Night sight" }),
      info,
    );
    await requestStarted;
    const task = reference.getByRole("region", { name: "Ability search" });
    await expect(reference).toHaveAccessibleName("Find a rule for Night sight");
    await expect(
      task.getByRole("button", { name: "Back to rule links" }),
    ).toBeVisible();
    await expect(task.getByText("Searching Atlas…", { exact: true })).toBeVisible();
    await expect(task.getByText(/No rules found/)).toHaveCount(0);
    await expect(task.getByRole("link", { name: "Open full search" })).toHaveCount(0);
    const search = reference.getByLabel("Search Atlas rules");
    const pendingSearch = (await search.boundingBox())!;
    const pendingTask = (await task.boundingBox())!;
    releaseSearch!();
    await expect(task.locator(".reference-results__scroll")).toHaveAttribute(
      "aria-busy",
      "false",
    );
    await expect(search).toBeFocused();
    const loadedSearch = (await search.boundingBox())!;
    expect(Math.abs(pendingSearch.y - loadedSearch.y)).toBeLessThan(1);
    if (info.project.name === "desktop-chromium") {
      const loadedTask = (await task.boundingBox())!;
      expect(Math.abs(pendingTask.height - loadedTask.height)).toBeLessThan(1);
    }
    await search.fill("Darkvision");
    await search.press("Enter");
    await expect(page).toHaveURL(/q=Darkvision/);
    const lookupUrl = page.url();
    await page.goBack();
    await expect(page).toHaveURL(characterUrl);
    await expect(filter).toHaveValue("sight");
    await expect(
      reference.getByRole("button", { name: "Search for Night sight" }),
    ).toBeFocused();
    await page.goForward();
    await expect(page).toHaveURL(lookupUrl);
    await expect(search).toHaveValue("Darkvision");
    const result = task.getByRole("link", { name: /^Darkvision\b/ });
    await activate(result, info);
    await expect(
      reference.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    const ruleIdentity = task.locator(".record-reference__header").filter({
      has: page.getByRole("heading", { name: "Darkvision", exact: true }),
    });
    await expect(ruleIdentity.getByRole("button", { name: "Copy link" })).toBeVisible();
    await expect(
      ruleIdentity.getByRole("link", { name: "Open full page" }),
    ).toBeVisible();
    const results = reference.getByRole("button", {
      name: "Results",
      exact: true,
    });
    if (await results.isVisible()) {
      await activate(results, info);
      await expect(search).toHaveValue("Darkvision");
      await activate(result, info);
    } else {
      await expect(search).toBeVisible();
      await expect(search).toHaveValue("Darkvision");
    }
    await activate(reference.getByRole("button", { name: "Link this rule" }), info);
    await expect(
      reference.getByRole("button", { name: "Night sight", exact: true }),
    ).toBeVisible();
    await activate(
      reference.getByRole("button", { name: "Link options for Night sight" }),
      info,
    );
    await expect(page.getByRole("menuitem", { name: "Change link" })).toBeVisible();
    await expect(
      page.getByRole("menuitem", { name: "Use automatic match" }),
    ).toHaveCount(0);
    await page.keyboard.press("Escape");
    if (info.project.name === "desktop-chromium") {
      const viewport = page.viewportSize()!;
      await page.setViewportSize({ width: 500, height: 320 });
      await filter.fill("Darkvision");
      await activate(darkvision, info);
      const ruleText = reference.getByText("Fixture darkvision reference content.");
      await ruleText.scrollIntoViewIfNeeded();
      await expect(ruleText).toBeInViewport();
      expect(
        await reference
          .locator(".reference-reader__scroll")
          .evaluate((node) => node.scrollHeight - node.clientHeight),
      ).toBeLessThanOrEqual(1);
      await activate(
        reference.getByRole("button", { name: "Back to abilities", exact: true }),
        info,
      );
      await page.setViewportSize(viewport);
    }
    await page.goto(abilityUrl);
    await expect(
      reference.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    await expect(characters).toHaveAttribute("data-active", "true");
    const saved = (await (
      await page.request.get(`/api/characters/${characterKey}`)
    ).json()) as PcReferenceView;
    const joined = await page.request.patch(`/api/parties/${second.party_key}`, {
      data: {
        expected_revision: second.revision,
        edit: {
          kind: "append",
          members: [
            {
              character_key: characterKey,
              expected_character_revision: saved.character_revision,
            },
          ],
        },
      } satisfies UpdatePartyRequest,
    });
    expect(joined.ok()).toBe(true);
    await page.goto(`/parties/${second.party_key}`);
    const secondPartyUrl = page.url();
    await activate(page.getByRole("link", { name: "Aster", exact: true }), info);
    await expect(page).toHaveURL(new RegExp(`/characters/${characterKey}`));
    const baseCharacterUrl = page.url();
    await openRuleLinks(page, info);
    await expect(
      reference.getByRole("button", { name: "Night sight", exact: true }),
    ).toBeVisible();
    await page.goBack();
    await expect(reference).toBeHidden();
    await expect(page).toHaveURL(baseCharacterUrl);
    await expect(characters).toHaveAttribute("data-active", "true");
    await page.goBack();
    await expect(page).toHaveURL(secondPartyUrl);
    await expect(characters).toHaveAttribute("data-active", "true");
    await expect(
      page.getByRole("heading", { name: second.name, exact: true }),
    ).toBeVisible();
    await expect(
      page.locator(`a[href="/parties/${second.party_key}"]`),
    ).toHaveAttribute("aria-current", "page");
    await page.goto(`/encounters/${encounter.slug}`);
    await expect(
      page.getByRole("link", { name: "Encounters", exact: true }),
    ).toHaveAttribute("aria-current", "page");
    await expect(characterPages).toHaveCount(0);
    await activate(
      page.getByRole("button", { name: "Add participants", exact: true }),
      info,
    );
    await activate(
      page.getByRole("menuitem", { name: "Existing character", exact: true }),
      info,
    );
    const picker = page.getByRole("dialog", { name: "Choose a character" });
    await expect(
      picker.getByRole("combobox", { name: "Filter by party" }),
    ).toBeVisible();
    await picker.getByRole("textbox", { name: "Find a character" }).fill("Aster");
    await activate(
      picker
        .getByRole("listitem")
        .filter({ hasText: "Aster" })
        .getByRole("button", { name: /^Add Aster/ }),
      info,
    );
    await expect(page.locator("[data-participant-key]")).toHaveCount(1);
    await expect(picker.getByRole("textbox", { name: "Find a character" })).toHaveValue(
      "Aster",
    );
    await expect(picker.getByText("Aster added to the encounter.")).toBeVisible();
    await activate(picker.getByRole("button", { name: "Done" }), info);
    if (info.project.use.hasTouch)
      await activate(
        page.locator("[data-participant-key]").filter({ hasText: "Aster" }),
        info,
      );
    await activate(page.getByRole("button", { name: "View PC reference" }), info);
    const drawer = page.getByRole("dialog", { name: "Aster", exact: true });
    await expect
      .poll(() =>
        drawer.evaluate((element) =>
          Math.abs(element.getBoundingClientRect().right - innerWidth),
        ),
      )
      .toBeLessThan(0.5);
    const encounterRules = await openRuleLinks(drawer, info);
    await activate(
      encounterRules.getByRole("button", { name: "Night sight", exact: true }),
      info,
    );
    await expect(
      encounterRules.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(encounterRules).toBeHidden();
    await expect(drawer).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/encounters/${encounter.slug}`));
    await noPageOverflow(page);
  } finally {
    releaseSearch?.();
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    if (characterKey) await deleteCharacters(page.request, [characterKey]);
    await deleteParties(page.request, party.party_key, second.party_key);
  }
});

test("an empty saved sheet imports into the same character and returns focus", async ({
  page,
}, info) => {
  const name = `First import ${info.project.name} ${Date.now()}`;
  const response = await page.request.post("/api/characters", {
    data: { name, level: 7, request_id: crypto.randomUUID() },
  });
  expect(response.ok()).toBe(true);
  const { character_key } = await response.json();
  try {
    await page.goto(`/characters/${character_key}`);
    const characters = page.getByRole("button", { name: "Characters", exact: true });
    await expect(characters).toHaveAttribute("data-active", "true");
    const opener = page.getByRole("button", {
      name: "Import from Pathbuilder",
      exact: true,
    });
    const dialog = page.getByRole("dialog", { name: "New import from Pathbuilder" });
    await expect(opener).toBeVisible();
    await expect(page.getByText("Level 7", { exact: true })).toBeVisible();
    await expect(page.getByRole("region", { name: "Status" })).toHaveCount(0);
    await expect(page.getByRole("tab", { name: "Checks", exact: true })).toHaveCount(0);
    await activate(opener, info);
    await activate(dialog.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(opener).toBeFocused();

    await activate(opener, info);
    const input = dialog.getByLabel("Pathbuilder JSON");
    await input.fill("{");
    await activate(dialog.getByRole("button", { name: "Continue", exact: true }), info);
    await expect(
      dialog.getByText("Could not review character", { exact: true }),
    ).toBeVisible();
    await expect(input).toHaveValue("{");
    const payload = JSON.parse(exportedCharacter(name));
    payload.build.mods = { Athletics: { "Custom bonus": 2 } };
    payload.build.customPreviewPayload = {
      unrecognizedChoice: "moon-signet",
      nestedSettings: { tag: "nested marker" },
    };
    await input.fill(JSON.stringify(payload));
    await activate(dialog.getByRole("button", { name: "Continue", exact: true }), info);
    await expectSharedChecks(dialog);
    await activate(
      dialog.getByRole("button", { name: "Update character", exact: true }),
      info,
    );
    await expect(dialog).toBeHidden();
    await expect(page).toHaveURL(new RegExp(`/characters/${character_key}/?$`));
    const checks = await expectSharedChecks(page);
    await expect(page.getByText("Max HP", { exact: true })).toBeVisible();
    if (info.project.name === "desktop-chromium") {
      const skillRows = checks
        .getByRole("region", { name: "Skills", exact: true })
        .locator(".character-sheet__skill");
      const measurements = await skillRows.evaluateAll((rows) =>
        rows.map((row) => {
          const name = document.createRange();
          name.selectNodeContents(row.firstElementChild!);
          const proficiency = row.children[1];
          return {
            column: row.getBoundingClientRect().left,
            gap:
              proficiency.getBoundingClientRect().left -
              name.getBoundingClientRect().right,
          };
        }),
      );
      const sectionEdges = await checks
        .locator(".character-sheet__quick-checks, .character-sheet__skills")
        .evaluateAll((sections) =>
          sections.map((section) => {
            const { left, right } = section.getBoundingClientRect();
            return { left, right };
          }),
        );
      expect(sectionEdges.length).toBeGreaterThan(1);
      for (const edge of sectionEdges) {
        expect(edge.left).toBeCloseTo(sectionEdges[0].left, 0);
        expect(edge.right).toBeCloseTo(sectionEdges[0].right, 0);
      }
      expect(new Set(measurements.map((row) => row.column)).size).toBe(2);
      expect(Math.max(...measurements.map((row) => row.gap))).toBeLessThanOrEqual(240);
    }
    await expect(opener).toHaveCount(0);
    await expect(checks.getByText(/^Imported\b/)).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Character actions" })).toBeFocused();
    await activate(
      checks.getByRole("button", { name: /^Show details for Athletics:/ }),
      info,
    );
    const athletics = page.getByRole("dialog", { name: "Show details for Athletics" });
    await expect(athletics.getByText("Total modifier", { exact: true })).toBeVisible();
    await expect(athletics.getByText("Base modifier", { exact: true })).toHaveCount(0);
    await expect(athletics.getByText("Custom bonus", { exact: true })).toHaveCount(0);
    await activate(athletics.getByRole("button", { name: "Close explanation" }), info);
    const reported = checks
      .getByRole("heading", { name: "Pathbuilder reported modifiers" })
      .locator("..");
    await expect(reported.getByText("Custom bonus", { exact: true })).toBeVisible();
    await expect(reported.getByText("+2", { exact: true })).toBeVisible();
    const actions = page.getByRole("button", { name: "Character actions" });
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Additional import details" }),
      info,
    );
    const details = page.getByRole("dialog", { name: "Additional import details" });
    await expect(
      details.getByRole("heading", { name: "Custom preview payload" }),
    ).toBeVisible();
    await expect(details.getByText("moon-signet", { exact: true })).toBeVisible();
    await expect(details.getByText("nested marker", { exact: true })).toBeHidden();
    await activate(details.getByText("Nested settings", { exact: true }), info);
    await expect(details.getByText("nested marker", { exact: true })).toBeVisible();
    await activate(details.getByRole("button", { name: "Close", exact: true }), info);
    await expect(details).toBeHidden();
    await expect(actions).toBeFocused();
    await page.setViewportSize({ width: 390, height: 740 });
    await page.goto("/characters");
    const row = page.getByRole("row", { name: new RegExp(name) });
    await expect(row.getByRole("link", { name, exact: true })).toHaveCSS(
      "text-align",
      "start",
    );
  } finally {
    await deleteCharacters(page.request, [character_key]);
  }
});

test("Characters imports and manual PCs can be used in encounters", async ({
  page,
}, info) => {
  const stamp = `${info.project.name} ${Date.now()}`;
  const manualName = `Manual ${stamp}`;
  const importedName = `Imported ${stamp}`;
  const encounter = await createEncounter(page.request, stamp);
  const created: string[] = [];
  try {
    await page.goto("/characters");
    await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
    await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
    const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
    await importer.getByLabel("Pathbuilder JSON").fill(exportedCharacter(importedName));
    await activate(
      importer.getByRole("button", { name: "Continue", exact: true }),
      info,
    );
    await activate(importer.getByRole("button", { name: "Add character" }), info);
    await expect(page).toHaveURL(/\/characters\/[^/]+$/);
    const importedKey = new URL(page.url()).pathname.split("/").pop()!;
    created.push(importedKey);

    await page.goto(`/encounters/${encounter.slug}`);
    const add = page.getByRole("button", { name: "Add participants" });
    const menu = page.getByRole("menu", { name: "Add participants" });
    const enterManually = menu.getByRole("menuitem", { name: "Enter manually" });
    if (info.project.use.hasTouch) {
      await activate(add, info);
    } else {
      await add.focus();
      await page.keyboard.press("Enter");
    }
    await expect(menu).toBeVisible();
    await expect(
      menu.getByRole("menuitem", { name: /Pathbuilder|^Add PC/ }),
    ).toHaveCount(0);
    if (info.project.use.hasTouch) {
      await activate(enterManually, info);
    } else {
      await page.keyboard.press("Tab");
      await page.keyboard.press("Home");
      await expect(
        menu.getByRole("menuitem", { name: /Add creature or hazard/ }),
      ).toBeFocused();
      for (const name of [/Add custom turn/, "Existing character", "Enter manually"]) {
        await page.keyboard.press("ArrowDown");
        await expect(menu.getByRole("menuitem", { name })).toBeFocused();
      }
      await page.keyboard.press("Enter");
    }
    const manual = page.getByRole("dialog", { name: "Add PC", exact: true });
    await manual.getByLabel("Name", { exact: true }).fill(manualName);
    await manual.getByLabel("Max HP", { exact: true }).fill("30");
    await manual.getByLabel("Initiative", { exact: true }).fill("17");
    await activate(manual.getByRole("button", { name: "Add to encounter" }), info);
    await expect(page.locator("[data-participant-key]")).toHaveCount(1);
    const first = await (
      await page.request.get(`/api/encounters/${encounter.encounter_key}`)
    ).json();
    const participant = first.participants[0];
    const saved = await (await page.request.get("/api/characters")).json();
    const character = saved.characters.find(
      (item: { name: string }) => item.name === manualName,
    );
    expect(character).toBeDefined();
    created.push(character.character_key);
    expect(character.imported).toBe(false);
    await expect(add).toBeFocused();
    await activate(add, info);
    await activate(menu.getByRole("menuitem", { name: "Existing character" }), info);
    const picker = page.getByRole("dialog", { name: "Choose a character" });
    await picker.getByRole("textbox", { name: "Find a character" }).fill(importedName);
    await activate(
      picker
        .getByRole("listitem")
        .filter({ hasText: importedName })
        .getByRole("button", {
          name: /^Add /,
        }),
      info,
    );
    await expect(page.locator("[data-participant-key]")).toHaveCount(2);
    await activate(picker.getByRole("button", { name: "Done", exact: true }), info);
    await expect(add).toBeFocused();
    await activate(
      page.locator("[data-participant-key]").filter({ hasText: importedName }),
      info,
    );
    await activate(page.getByRole("button", { name: "View PC reference" }), info);
    const drawer = page.getByRole("dialog", { name: importedName, exact: true });
    await expect(drawer).toBeVisible();
    await expect(
      drawer.getByRole("tabpanel", { name: "Checks", exact: true }),
    ).toBeVisible();
    await expectSharedChecks(drawer);
    await expect(drawer.getByText("Max HP", { exact: true })).toHaveCount(0);
    const encounterRules = await openRuleLinks(drawer, info);
    await expect(
      encounterRules.getByRole("heading", { name: /^Features/ }),
    ).toBeVisible();
    await activate(
      encounterRules.getByRole("button", { name: "Close", exact: true }),
      info,
    );
    await expect(page.locator("[data-participant-key]")).toHaveCount(2);
    await activate(drawer.getByRole("button", { name: "Close", exact: true }), info);
    const live = await (
      await page.request.get(`/api/characters/${character.character_key}`)
    ).json();
    const removed = await page.request.delete(
      `/api/characters/${character.character_key}`,
      { data: { expected_revision: live.character_revision } },
    );
    expect(removed.ok()).toBe(true);
    const after = await (
      await page.request.get(`/api/encounters/${encounter.encounter_key}`)
    ).json();
    const retained = after.participants.find(
      (item: { participant_key: string }) =>
        item.participant_key === participant.participant_key,
    );
    expect(retained.display_name).toBe(participant.display_name);
    expect(retained.current_hp).toBe(participant.current_hp);
    expect(retained.initiative).toBe(participant.initiative);
    const reference = await (
      await page.request.get(
        `/api/encounters/${encounter.encounter_key}/participants/${participant.participant_key}/pc-reference`,
      )
    ).json();
    expect(reference.reference).toBeUndefined();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await deleteCharacters(page.request, created);
  }
});

test("a published character uses the shared checks and finds each owned occurrence", async ({
  page,
}, info) => {
  const recordKey = "paizo-pregens:larkAshbridge001";
  if (info.project.name === "phone-webkit")
    await page.setViewportSize({ width: 320, height: 500 });

  const requestedSheet = page.waitForResponse((response) => {
    const url = new URL(response.url());
    return (
      url.pathname === "/api/records/detail" &&
      response.request().postDataJSON()?.include_character_sheet === true &&
      response.request().postDataJSON()?.record_key === recordKey
    );
  });
  await page.goto(`/records/${recordKey}`);
  const sheetResponse = await requestedSheet;
  expect(sheetResponse.ok()).toBe(true);
  const { character_sheet } = (await sheetResponse.json()) as RecordDetailView;
  expect(character_sheet?.name).toBe("Lark Ashbridge");
  expect(JSON.stringify(character_sheet)).not.toContain(
    "The lost patrol used the north bridge.",
  );
  const checks = await expectSharedChecks(page);
  await expect(checks.getByText(/cold\s+4/i)).toBeVisible();
  const status = page.getByRole("region", { name: "Status" });
  await expect(status).toContainText("Ashwood Shield");
  await expect(status).toContainText("12 / 20 HP");
  const find = page.getByRole("textbox", { name: "Find in character" });
  const results = page.getByRole("list", { name: "Character search results" });
  await find.fill("the evening lantern");
  const deity = results.getByRole("button", { name: /Deity.*Profile/ });
  await expect(deity).toHaveCount(1);
  await activate(deity, info);
  const profile = page.getByRole("tabpanel", { name: "Profile", exact: true });
  await expect(profile.getByText("Deity", { exact: true })).toBeFocused();
  await expect(
    profile.getByRole("link", { name: "The Evening Lantern" }),
  ).toBeVisible();
  await expect(profile.getByText("Intelligence", { exact: true })).toBeVisible();

  await find.fill("Copper Bolts");
  const ammo = results.getByRole("button", { name: /Copper Bolts.*Inventory/ });
  await expect(ammo).toHaveCount(2);
  await activate(ammo.nth(1), info);
  const inventory = page.getByRole("tabpanel", { name: "Inventory", exact: true });
  await expect(inventory.getByRole("heading", { name: "Ammunition" })).toBeVisible();
  const packs = inventory.getByRole("link", { name: "Copper Bolts", exact: true });
  await expect(packs).toHaveCount(2);
  expect(await packs.nth(0).getAttribute("href")).not.toBe(
    await packs.nth(1).getAttribute("href"),
  );
  const secondPack = packs.nth(1);
  await expect(secondPack.locator("..")).toBeFocused();
  const secondItem = inventory
    .getByRole("row")
    .filter({ has: page.getByRole("link", { name: "Copper Bolts", exact: true }) })
    .nth(1);
  await expect(secondItem.getByText("3", { exact: true })).toBeVisible();
  await expect(page.locator("[data-character-find-hit]")).toHaveCount(1);
  await expect(secondItem).toHaveAttribute("data-character-find-hit", "");
  await expect(secondPack).toBeInViewport();
  await activate(secondPack, info);
  await expect(page.getByText("These bolts are bound with blue twine.")).toBeVisible();
  await expect(page.getByText("These bolts are bound with green twine.")).toHaveCount(
    0,
  );

  await page.goto(`/search/records/${recordKey}`);
  await expectSharedChecks(page);
  await find.fill("The lost patrol used the north bridge");
  await expect(page.getByText("No matches", { exact: true })).toBeVisible();
  await find.fill("Nightwatch Logbook");
  const logbook = results.getByRole("button", {
    name: /Nightwatch Logbook.*Inventory/,
  });
  await expect(logbook).toHaveCount(1);
  await activate(logbook, info);
  const logbookLink = inventory.getByRole("link", { name: "Nightwatch Logbook" });
  await expect(logbookLink.locator("..")).toBeFocused();
  await activate(logbookLink, info);
  await expect(page.getByText("Sleet in the western ravine.")).toBeVisible();
  await noPageOverflow(page);
});

test("a published character finds an expended preparation at its exact rank", async ({
  page,
}, info) => {
  const recordKey = "paizo-pregens:larkAshbridge001";
  await page.goto(`/records/${recordKey}`);
  await page
    .getByRole("textbox", { name: "Find in character" })
    .fill("Snowbreak Ward Rank 2 Prepared Expended");
  const results = page.getByRole("list", { name: "Character search results" });
  const preparation = results.getByRole("button", {
    name: /Snowbreak Ward.*Rank 2.*Prepared.*Expended/,
  });
  await expect(results.getByRole("button")).toHaveCount(1);
  await activate(preparation, info);
  const magic = page.getByRole("tabpanel", { name: "Magic" });
  const capacity = magic
    .locator(".actor-casting__row")
    .filter({ hasText: /Rank 2.*1 slot/ });
  await expect(capacity).toBeVisible();
  await expect(capacity).not.toContainText("available");
  const expended = magic
    .locator(".actor-casting__row")
    .filter({ hasText: "(expended)" });
  await expect(expended).toHaveText(/Rank 2.*1 slot.*Snowbreak Ward.*expended/);
  const spell = expended.getByRole("link", { name: "Snowbreak Ward", exact: true });
  await expect(spell.locator("..")).toBeFocused();
  await expect(page.locator("[data-character-find-hit]")).toHaveCount(1);
  await expect(spell.locator("..")).toHaveAttribute("data-character-find-hit", "");
  await expect(spell).toBeInViewport();
  const exactReading = page.waitForResponse((response) => {
    if (
      new URL(response.url()).pathname !== "/api/records/detail" ||
      response.request().method() !== "POST"
    )
      return false;
    const selection = response.request().postDataJSON();
    return selection?.record_key === recordKey && selection.spell_rank === 2;
  });
  await activate(spell, info);
  expect((await exactReading).ok()).toBe(true);
  await expect(page.getByText("A line of frost forms and melts.")).toBeVisible();
  await noPageOverflow(page);
});

for (const route of ["slug", "encounter_key"] as const) {
  test(`the mounted ${route} runner adopts a saved character and its new revision`, async ({
    page,
  }, info) => {
    const name = `Picker ${route} ${info.project.name} ${Date.now()}`;
    const encounter = await createEncounter(page.request, name);
    const keys: string[] = [];
    try {
      const created = await page.request.post("/api/characters", {
        data: { request_id: crypto.randomUUID(), name, level: 5 },
      });
      expect(created.ok()).toBe(true);
      const { character_key } = await created.json();
      keys.push(character_key);
      const api = `/api/encounters/${encounter.encounter_key}`;
      const revision = async () => {
        const response = await page.request.get(`${api}/revision`);
        expect(response.ok()).toBe(true);
        return (await response.json()).revision as number;
      };
      let expected = await revision();
      await page.goto(`/encounters/${encounter[route]}`);
      for (const count of [1, 2]) {
        await activate(page.getByRole("button", { name: "Add participants" }), info);
        await activate(
          page.getByRole("menuitem", { name: "Existing character" }),
          info,
        );
        const picker = page.getByRole("dialog", { name: "Choose a character" });
        await picker.getByRole("textbox", { name: "Find a character" }).fill(name);
        const committed = page.waitForResponse(
          (response) =>
            response.request().method() === "POST" &&
            new URL(response.url()).pathname === `${api}/participants/character`,
        );
        await activate(picker.getByRole("button", { name: /^Add / }), info);
        const response = await committed;
        expect(response.request().postDataJSON().expected_encounter_revision).toBe(
          expected,
        );
        expect(response.ok()).toBe(true);
        await activate(picker.getByRole("button", { name: "Done", exact: true }), info);
        await expect(picker).toBeHidden();
        await expect(
          page.locator("[data-participant-key]").filter({ hasText: name }),
        ).toHaveCount(count);
        const current = await revision();
        expect(current).toBeGreaterThan(expected);
        expected = current;
      }
    } finally {
      await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
      await deleteCharacters(page.request, keys);
    }
  });
}

test("party drag tracks the pointer and shows the reordered row on release @engine", async ({
  page,
}) => {
  const name = "Tamsin the Lantern Keeper of the Northern Watch";
  const names = [name, "Bram"];
  const keys: string[] = [];
  let party: PartyView | undefined;
  try {
    for (const character of names) {
      const response = await page.request.post("/api/characters", {
        data: { request_id: crypto.randomUUID(), name: character, level: 7 },
      });
      expect(response.ok()).toBe(true);
      keys.push((await response.json()).character_key);
    }
    const created = await page.request.post("/api/parties", {
      data: {
        name: `Party drag ${Date.now()}`,
        members: keys.map((character_key) => ({
          character_key,
          expected_character_revision: 0,
        })),
      },
    });
    expect(created.ok()).toBe(true);
    party = (await created.json()) as PartyView;
    await page.goto(`/parties/${party.party_key}`);

    const handle = page.getByRole("button", { name: `Reorder ${name}`, exact: true });
    const row = page.getByRole("row").filter({ has: handle });
    const target = page.getByRole("button", { name: "Reorder Bram", exact: true });
    const roster = page.getByRole("table");
    const order = roster.getByRole("link");
    await expect(order).toHaveText(names);
    const narrow = (page.viewportSize()?.width ?? 0) < 520;
    if (narrow) {
      const identity = row
        .getByRole("cell")
        .filter({ has: page.getByRole("link", { name, exact: true }) });
      await expect(identity).toContainText("Level 7");
      await expect(identity).toContainText("Manual");
      await expect(roster.getByRole("columnheader", { name: "Level" })).toHaveCount(0);
    } else {
      await expect(roster.getByRole("columnheader", { name: "Level" })).toBeVisible();
      await expect(
        row.getByRole("cell", { name: "Manual", exact: true }),
      ).toBeVisible();
    }
    const source = (await row.boundingBox())!;
    const from = (await handle.boundingBox())!;
    const to = (await target.boundingBox())!;
    const start = {
      x: Math.round(from.x + from.width / 2),
      y: Math.round(from.y + from.height / 2),
    };
    const end = { x: start.x + 12, y: Math.round(to.y + to.height / 2) };
    const preview = page.locator(".party-roster__drag-preview");

    await page.mouse.move(start.x, start.y);
    await page.mouse.down();
    await page.mouse.move(end.x, end.y, { steps: 12 });
    await expect
      .poll(async () => (await preview.boundingBox())?.y)
      .toBeCloseTo(source.y + end.y - start.y, 0);
    const dragged = (await preview.boundingBox())!;
    expect(dragged.x).toBeCloseTo(source.x + end.x - start.x, 0);
    expect(dragged.height).toBeCloseTo(source.height, 0);
    expect(Math.abs(dragged.y + dragged.height / 2 - end.y)).toBeLessThanOrEqual(1);

    await page.mouse.up();
    // Inspect the handoff in the first painted frames, before a drop animation could end.
    await page.evaluate(
      () =>
        new Promise<void>((resolve) => {
          requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
        }),
    );
    expect(await preview.count()).toBe(0);
    expect(await row.evaluate((element) => getComputedStyle(element).opacity)).toBe(
      "1",
    );
    await expect(order).toHaveText(["Bram", name]);
    await expect(roster).toHaveAttribute("aria-busy", "false");
    await page.reload();
    await expect(order).toHaveText(["Bram", name]);
  } finally {
    if (party) await deleteParties(page.request, party.party_key);
    await deleteCharacters(page.request, keys);
  }
});

test("party edit tasks preserve keyboard drafts and update shared characters explicitly", async ({
  page,
  browserName,
}, info) => {
  const name = `Party edits ${info.project.name} ${Date.now()}`;
  const first = await createParty(page.request, name);
  const second = await createParty(page.request, `${name} other`);
  const keys: string[] = [];
  try {
    for (const pc of ["Aster", "Bram"]) {
      const response = await page.request.post("/api/characters", {
        data: { request_id: crypto.randomUUID(), name: pc, level: 7 },
      });
      expect(response.ok()).toBe(true);
      keys.push((await response.json()).character_key);
    }
    const members = keys.map((character_key) => ({
      character_key,
      expected_character_revision: 0,
    }));
    expect(
      (
        await page.request.patch(`/api/parties/${first.party_key}`, {
          data: {
            expected_revision: first.revision,
            edit: { kind: "append", members },
          },
        })
      ).ok(),
    ).toBe(true);
    expect(
      (
        await page.request.patch(`/api/parties/${second.party_key}`, {
          data: {
            expected_revision: second.revision,
            edit: { kind: "append", members: [members[0]] },
          },
        })
      ).ok(),
    ).toBe(true);
    await page.goto(`/parties/${first.party_key}`);
    const actions = page.getByRole("button", { name: "Party actions", exact: true });
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Rename party", exact: true }),
      info,
    );
    const rename = page.getByRole("dialog", { name: "Rename party", exact: true });
    const partyName = rename.getByLabel("Party name", { exact: true });
    await expect(partyName).toBeFocused();
    await partyName.fill("A temporary rename");
    await partyName.fill(name);
    await page.keyboard.press("Escape");
    await expect(rename).toBeHidden();
    await expect(actions).toBeFocused();
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Set character levels…", exact: true }),
      info,
    );
    const levels = page.getByRole("dialog", {
      name: "Set character levels",
      exact: true,
    });
    const target = levels.getByRole("spinbutton", { name: "New level", exact: true });
    await expect(target).toBeFocused();
    await target.fill("-");
    await target.press("Enter");
    await expect(target).toHaveValue("-");
    await page.keyboard.press("Escape");
    await expect(
      levels.getByRole("button", { name: "Keep editing", exact: true }),
    ).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(target).toBeFocused();
    await expect(target).toHaveValue("-");
    await target.fill("");
    await target.pressSequentially("1.");
    await target.press("Enter");
    await expect(target).toHaveValue("1.");
    await page.keyboard.press("Escape");
    await expect(
      levels.getByRole("button", { name: "Keep editing", exact: true }),
    ).toBeFocused();
    const discard = levels.getByRole("button", { name: "Discard", exact: true });
    if (browserName === "webkit") {
      await discard.focus();
    } else {
      await page.keyboard.press("Tab");
      await expect(discard).toBeFocused();
    }
    await page.keyboard.press("Enter");
    await expect(levels).toBeHidden();
    await expect(actions).toBeFocused();
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Set character levels…", exact: true }),
      info,
    );
    await target.fill("7");
    await expect(
      levels.getByRole("button", { name: "Set character levels", exact: true }),
    ).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(levels).toBeHidden();
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Set character levels…", exact: true }),
      info,
    );
    await target.fill("8");
    await activate(levels.getByRole("checkbox", { name: "Bram", exact: true }), info);
    await expect(levels.getByText(second.name, { exact: false })).toHaveCount(0);
    await noPageOverflow(page);
    await activate(
      levels.getByRole("button", { name: "Set 1 character to level 8", exact: true }),
      info,
    );
    await expect(levels).toBeHidden();
    const saved: PartyView = await (
      await page.request.get(`/api/parties/${first.party_key}`)
    ).json();
    expect(saved.members.map((m) => [m.name, m.level])).toEqual([
      ["Aster", 8],
      ["Bram", 7],
    ]);
    const shared: PartyView = await (
      await page.request.get(`/api/parties/${second.party_key}`)
    ).json();
    expect(shared.members[0].level).toBe(8);
    await activate(actions, info);
    await activate(
      page.getByRole("menuitem", { name: "Rename party", exact: true }),
      info,
    );
    await partyName.fill(`${name} renamed`);
    await activate(rename.getByRole("button", { name: "Rename", exact: true }), info);
    await expect(rename).toBeHidden();
    await expect(
      page.getByRole("heading", { name: `${name} renamed`, exact: true }),
    ).toBeVisible();
  } finally {
    await deleteCharacters(page.request, keys);
    await deleteParties(page.request, first.party_key, second.party_key);
  }
});

test("Add PC transfers keyboard focus to each form and returns to its menu button @engine", async ({
  page,
}, info) => {
  const party = await createParty(
    page.request,
    `Keyboard Add PC ${info.project.name} ${Date.now()}`,
  );
  const add = page.getByRole("button", { name: "Add PC", exact: true });
  async function openMenu(firstCommand: string) {
    await add.press("Enter");
    await expect(add).toHaveAttribute("aria-expanded", "true");
    await expect(page.getByRole("menuitem", { name: firstCommand })).toBeFocused();
  }
  try {
    await page.goto("/characters");
    await openMenu("From Pathbuilder");
    await page.keyboard.press("Enter");
    const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
    await expect(importer.getByLabel("Pathbuilder JSON")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(importer).toBeHidden();
    await expect(add).toBeFocused();

    await openMenu("From Pathbuilder");
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Enter manually" })).toBeFocused();
    await page.keyboard.press("Enter");
    const manual = page.getByRole("dialog", { name: "New character" });
    await expect(manual.getByLabel("Name", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(manual).toBeHidden();
    await expect(add).toBeFocused();

    await page.goto(`/parties/${party.party_key}`);
    await openMenu("Existing character");
    await page.keyboard.press("Enter");
    const picker = page.getByRole("dialog", { name: "Choose a character" });
    await expect(picker).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(picker).toBeHidden();
    await expect(add).toBeFocused();

    await openMenu("Existing character");
    await page.keyboard.press("ArrowDown");
    await expect(
      page.getByRole("menuitem", { name: "From Pathbuilder" }),
    ).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Enter manually" })).toBeFocused();
    await page.keyboard.press("Enter");
    const inline = page.locator(".character-inline-editor");
    await expect(inline.getByLabel("Name", { exact: true })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(inline).toBeHidden();
    await expect(add).toBeFocused();
  } finally {
    await deleteParties(page.request, party.party_key);
  }
});

test("guards inline character drafts when leaving a party", async ({ page }, info) => {
  const party = await createParty(page.request, `Draft review ${Date.now()}`);
  try {
    await page.goto("/parties");
    await activate(page.locator(`a[href="/parties/${party.party_key}"]`), info);
    const add = page.getByRole("button", { name: "Add PC", exact: true });
    async function startDraft() {
      await activate(add, info);
      await activate(page.getByRole("menuitem", { name: "Enter manually" }), info);
    }
    await startDraft();
    const editor = page.locator(".character-inline-editor");
    const level = editor.getByLabel("Level", { exact: true });
    await level.fill("invalid");
    await page.evaluate(() => history.back());
    const discard = page.getByRole("dialog", { name: "Discard new character?" });
    await expect(discard).toBeVisible();
    await activate(discard.getByRole("button", { name: "Keep editing" }), info);
    await expect(discard).toBeHidden();
    await expect(level).toHaveValue("invalid");
    await level.fill(" ");
    await activate(editor.getByRole("button", { name: "Cancel", exact: true }), info);
    await expect(editor).toBeHidden();
    await expect(discard).toBeHidden();

    await startDraft();
    await editor.getByLabel("Name", { exact: true }).fill("A draft character");
    await page.evaluate(() => history.back());
    await expect(discard).toBeVisible();
    await activate(discard.getByRole("button", { name: "Discard", exact: true }), info);
    await expect(page).toHaveURL(/\/parties\/?$/);
  } finally {
    await deleteParties(page.request, party.party_key);
  }
});

test("Pathbuilder rule progression stays with the draft and follows Back and Forward", async ({
  page,
}, info) => {
  await page.route("**/api/records/detail", async (route) => {
    const response = await route.fetch();
    if (!response.ok()) return route.fulfill({ response });
    const detail: RecordDetailView = await response.json();
    if (detail.record.title !== "Darkvision") return route.fulfill({ response });
    // Give the checked fixture's linked feature a prerequisite and progression.
    detail.progression = {
      has_prerequisite_dependents: false,
      inline_links: [],
    };
    detail.presentation.content.push({
      locator: {
        record: detail.record.record_key,
        field: "system.prerequisites",
        embedded_path: [],
      },
      role: "prerequisite",
      source_fingerprint: null,
      body: { kind: "plain", text: "Trained in Medicine" },
    });
    await route.fulfill({ response, json: detail });
  });
  let requests = 0;
  let releaseFirst!: () => void;
  const firstResponse = new Promise<void>((resolve) => {
    releaseFirst = resolve;
  });
  await page.route("**/api/progression/subject", async (route) => {
    const { artifact_generation, key, read, visit_scope }: ProgressionSubjectRequest =
      route.request().postDataJSON();
    const json: ProgressionSubjectResponse = {
      artifact_generation,
      key,
      visit_scope,
      result:
        read.kind === "path_context"
          ? { kind: "path_context", context: { target: read.subject, visit_scope } }
          : {
              kind: "overview",
              node: {
                label: "Trained in Medicine",
                subject: { kind: "requirement", key },
              },
              incoming: { links: [], dependents: [] },
              outgoing: { links: [], dependents: [] },
            },
    };
    await route.fulfill({
      json,
      headers: {
        "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
      },
    });
  });
  await page.route("**/api/records/progression", async (route) => {
    const request: ProgressionRequest = route.request().postDataJSON();
    const headers = {
      "x-atlas-api-contract": route.request().headers()["x-atlas-api-contract"],
    };
    if (request.read.kind === "overview" && ++requests === 1) {
      await firstResponse;
      await route.fulfill({
        status: 500,
        headers,
        json: { message: "Progression is temporarily unavailable" },
      });
      return;
    }
    const result: ProgressionView = {
      artifact_generation: request.artifact_generation,
      record: {
        title: "Darkvision",
        navigation: {
          record_key: request.record_key,
          embedded_path: [],
          field: null,
          passage: null,
          source_fingerprint: null,
        },
      },
      result:
        request.read.kind === "graph"
          ? {
              ...request.read,
              subject: { kind: "record", record_key: request.record_key },
              page: { links: [], dependents: [] },
            }
          : {
              kind: "overview",
              family: { kind: "other" },
              workspace_header: { has_progression: true },
              access_pools: [],
              ancestry_feat_pools: [],
              available_through: {
                access_providers: { entries: [] },
                ancestry_routes: { entries: [] },
              },
              prerequisites: [
                {
                  body: {
                    kind: "proficiency",
                    minimum: "trained",
                    rank_label: "Trained",
                    subject: { kind: "skill", name: "Medicine" },
                  },
                  subject_key: "medicine-fixture",
                  path: "/medicine",
                  label: "Trained in Medicine",
                },
              ],
              required_by: { entries: [] },
            },
    };
    await route.fulfill({ headers, json: result });
  });

  try {
    await page.goto("/characters");
    const url = page.url();
    await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
    await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
    const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
    const json = exportedCharacter("Progression draft");
    await importer.getByLabel("Pathbuilder JSON").fill(json);
    await activate(importer.getByRole("button", { name: "Continue" }), info);
    const draftRules = await openRuleLinks(importer, info, true);
    const ability = draftRules.getByRole("button", { name: "Darkvision", exact: true });
    await activate(ability, info);
    const reader = draftRules.getByRole("region", { name: "Record preview" });
    const action = reader.getByRole("button", { name: "Progression", exact: true });
    if (info.project.use.hasTouch) await activate(action, info);
    else await action.press("Enter");
    await expect(reader.getByText("Loading progression…")).toBeVisible();
    await expect(
      reader.getByText("Fixture darkvision reference content."),
    ).toBeVisible();
    await activate(action, info);
    expect(requests).toBe(1);
    releaseFirst();
    await expect(reader.getByText("Unable to load progression")).toBeVisible();
    await activate(reader.getByRole("button", { name: "Retry" }), info);
    const explore = reader.getByRole("region", { name: "Explore record" });
    await expect(
      explore.getByText("Trained in Medicine", { exact: true }),
    ).toBeVisible();
    await expect(page).toHaveURL(url);
    await page.goBack();
    await expect(action).toBeVisible();
    if (!info.project.use.hasTouch) await expect(action).toBeFocused();
    if (info.project.use.hasTouch) await activate(action, info);
    else await action.press("Enter");
    const progression = explore.getByRole("tab", { name: /\bProgression$/ });
    await expect(progression).toHaveAttribute("aria-selected", "true");
    if (!info.project.use.hasTouch) await expect(progression).toBeFocused();
    const requirement = explore.getByRole("link", {
      name: "Trained in Medicine",
      exact: true,
    });
    await activate(requirement, info);
    const heading = explore.getByRole("heading", {
      name: "Trained in Medicine",
      exact: true,
    });
    await expect(heading).toBeVisible();
    const full = explore.getByRole("link", {
      name: "Open this path in Characters in a new tab",
    });
    await expect(full).toHaveAttribute("target", "_blank");
    await expect(full).toHaveAttribute("rel", /noopener/);
    await expect(full).toHaveAttribute("href", /progression\?requirement=/);
    await expect(page).toHaveURL(url);
    await activate(reader.getByRole("button", { name: "Read document" }), info);
    await expect(action).toBeVisible();
    await page.goForward();
    await expect(requirement).toBeVisible();
    await page.goForward();
    await expect(heading).toBeVisible();
    await page.goBack();
    await expect(requirement).toBeVisible();
    const similar = explore.getByRole("tab", { name: /\bSimilar$/ });
    await activate(similar, info);
    await expect(similar).toHaveAttribute("aria-selected", "true");

    await page.goBack();
    await expect(action).toBeVisible();
    if (!info.project.use.hasTouch) await expect(action).toBeFocused();
    await page.goForward();
    await expect(similar).toHaveAttribute("aria-selected", "true");
    if (!info.project.use.hasTouch) await expect(similar).toBeFocused();
    await activate(reader.getByRole("button", { name: "Read document" }), info);
    await expect(action).toBeVisible();
    await page.goForward();
    await expect(similar).toHaveAttribute("aria-selected", "true");

    const linkRule = draftRules.getByRole("button", {
      name: "Link rule for Night sight",
    });
    if (info.project.name === "desktop-chromium") {
      await activate(linkRule, info);
      const picker = draftRules.getByRole("region", { name: "Ability search" });
      await expect(draftRules).toHaveAccessibleName("Find a rule for Night sight");
      await activate(picker.getByRole("button", { name: "Back to rule links" }), info);
      await expect(similar).toHaveAttribute("aria-selected", "true");
    }

    await activate(
      draftRules.getByRole("button", { name: /^(Back to abilities|Clear selection)$/ }),
      info,
    );
    await expect(ability).toBeVisible();
    await expect(ability).toBeFocused();
    await page.goForward();
    await expect(action).toBeVisible();
    await page.goForward();
    await expect(similar).toHaveAttribute("aria-selected", "true");
    await activate(
      draftRules.getByRole("button", { name: "Close", exact: true }),
      info,
    );
    await expect(draftRules).toBeHidden();
    await activate(importer.getByRole("button", { name: "Edit import" }), info);
    await expect(importer.getByLabel("Pathbuilder JSON")).toHaveValue(json);
    await expect(page).toHaveURL(url);
    await activate(importer.getByRole("button", { name: "Continue" }), info);
    await openRuleLinks(importer, info, true);
    await expect(ability).toBeVisible();
    await expect(explore).toBeHidden();
  } finally {
    releaseFirst();
  }
});

test("character sheet keeps formulas together and level choices across import, page and drawer", async ({
  page,
}, info) => {
  const name = `Sheet layout ${info.project.name} ${Date.now()}`;
  const source = JSON.stringify({
    success: true,
    build: {
      name,
      level: 7,
      feats: [
        ["Later feat", null, "Class Feat", 10, "FutureFeat", "customChoice", "Feat"],
        [
          "Assurance",
          "Arcana",
          "Skill Feat",
          2,
          "Class FeatHuman Feat 1",
          "childChoice",
          "Human Feat 1",
        ],
        ["Starting feat", null, "Ancestry Feat", 0],
        [
          "Assurance",
          "Athletics",
          "Skill Feat",
          2,
          "Heritage Featversatile heritage",
          "childChoice",
          "Heritage Feat",
        ],
      ],
      specials: ["Darkvision"],
      spellCasters: [],
      weapons: [{ name: "Dagger", attack: 0, qty: 0, die: "d4", damageType: "P" }],
      equipment: [
        ["Rope", 2, "Not Invested"],
        ["Container", 0, "0", "Custom state"],
        ["Torch", 1, "satchel", "Not Invested"],
      ],
      equipmentContainers: {
        "0": { containerName: "Backpack", backpack: false },
        empty: { containerName: "Backpack", bagOfHolding: false },
        satchel: { containerName: "Satchel", backpack: false },
      },
      formula: [
        { type: "wandering chef", known: ["Iron Wine"] },
        { type: "other", known: ["Iron Wine", "Mender's Soup"] },
        { type: "Other", known: ["Trail Rations"] },
      ],
    },
  });
  let characterKey: string | undefined;
  const encounter = await createEncounter(page.request, name);
  try {
    await page.goto("/characters");
    await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
    await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
    const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
    await importer.getByLabel("Pathbuilder JSON").fill(source);
    await activate(
      importer.getByRole("button", { name: "Continue", exact: true }),
      info,
    );
    await openCharacterSection(importer, "Inventory", info);
    await expect(
      importer.getByRole("heading", { name: "Backpack (2)", exact: true }),
    ).toBeVisible();
    await expect(importer.getByText("Container", { exact: true })).toHaveCount(1);
    await expect(
      importer.getByRole("heading", {
        name: "Wandering chef",
        exact: true,
      }),
    ).toBeVisible();
    await openCharacterSection(importer, "Progression", info);
    await expect(importer.getByRole("heading", { name: /^Level / })).toHaveText([
      "Level 0",
      "Level 2",
      "Level 10",
    ]);
    const progression = importer.getByRole("tabpanel", { name: "Progression" });
    const arcana = progression
      .getByRole("listitem")
      .filter({ has: page.getByRole("heading", { name: "Assurance (Arcana)" }) })
      .last();
    await expect(arcana.getByText("Skill Feat", { exact: true })).toBeVisible();
    await expect(progression.getByText("Type", { exact: true })).toHaveCount(0);
    await expect(
      progression.getByRole("heading", { name: "Assurance (Athletics)" }),
    ).toBeVisible();
    const switcher = progression.getByRole("switch", { name: "Show feat sources" });
    await expect(switcher).not.toBeChecked();
    await expect(progression.getByText("Slot", { exact: true })).toBeHidden();
    if (info.project.use.hasTouch) await activate(switcher, info);
    else await switcher.press("Space");
    await expect(switcher).toBeChecked();
    await expect(
      arcana.getByText("Class Feat · Human Feat 1", { exact: true }),
    ).toBeVisible();
    await expect(
      progression.getByText("Heritage Featversatile heritage", { exact: true }),
    ).toBeVisible();
    await expect(progression.getByText("FutureFeat", { exact: true })).toBeVisible();
    await noPageOverflow(page);
    await activate(switcher, info);
    await expect(progression.getByText("Slot", { exact: true })).toBeHidden();
    await activate(
      importer.getByRole("button", { name: "Add character", exact: true }),
      info,
    );
    await expect(page).toHaveURL(/\/characters\/character_/);
    characterKey = new URL(page.url()).pathname.split("/").at(-1)!;
    await openCharacterSection(page, "Inventory", info);
    const inventory = page.getByRole("tabpanel", { name: "Inventory" });
    const itemTable = inventory.getByRole("table", { name: "Inventory", exact: true });
    await expect(itemTable.getByRole("columnheader")).toHaveText([
      "Item",
      "Qty",
      "Bulk",
    ]);
    const backpack = itemTable.getByRole("heading", {
      name: "Backpack (2)",
      exact: true,
    });
    const gear = backpack.locator("xpath=ancestor::tbody[1]");
    const chef = inventory
      .getByRole("heading", { name: "Wandering chef", exact: true })
      .locator("..");
    const otherGroups = inventory
      .getByRole("heading", { name: "Other", exact: true })
      .locator("..");
    await expect(otherGroups).toHaveCount(2);
    const other = otherGroups.first();
    await expect(
      otherGroups.last().getByText("Trail Rations", { exact: true }),
    ).toBeVisible();
    await expect(itemTable.getByRole("heading")).toHaveText([
      "Weapons",
      "Gear",
      "Backpack (1)",
      "Backpack (2)",
      "Satchel",
    ]);
    const zeroItem = itemTable.getByRole("row", { name: /^Container\b/ });
    await expect(zeroItem.getByRole("cell").first()).toHaveText("0");
    await activate(
      inventory
        .getByRole("navigation", { name: "Inventory sections" })
        .getByRole("link", { name: "Backpack (2)", exact: true }),
      info,
    );
    await expect(backpack).toBeFocused();
    await expect(backpack).toBeInViewport();
    const gearBox = (await gear.boundingBox())!;
    const chefBox = (await chef.boundingBox())!;
    const otherBox = (await other.boundingBox())!;
    expect(chefBox.y).toBeGreaterThanOrEqual(gearBox.y + gearBox.height);
    if (Math.abs(chefBox.x - otherBox.x) < 1) {
      expect(otherBox.y).toBeGreaterThanOrEqual(chefBox.y + chefBox.height);
    } else {
      expect(otherBox.y).toBeCloseTo(chefBox.y, 0);
      expect(otherBox.x).toBeGreaterThan(chefBox.x);
    }
    await activate(
      inventory.getByRole("link", { name: "Known formulas", exact: true }),
      info,
    );
    await expect(
      inventory.getByRole("heading", { name: "Known formulas", exact: true }),
    ).toBeFocused();
    await expect(inventory.getByText("Iron Wine", { exact: true })).toHaveCount(2);
    await expect(inventory.getByText("Custom state", { exact: true })).toBeVisible();
    const bounds = await itemTable.evaluate((node) => ({
      table: node.getBoundingClientRect().width,
      parent: node.parentElement!.getBoundingClientRect().width,
    }));
    expect(bounds.table).toBeCloseTo(bounds.parent, 0);
    await noPageOverflow(page);
    await openCharacterSection(page, "Progression", info);
    await expect(
      page
        .getByRole("tabpanel", { name: "Progression" })
        .getByRole("heading", { name: /^Level / }),
    ).toHaveText(["Level 0", "Level 2", "Level 10"]);
    const character = (await (
      await page.request.get(`/api/characters/${characterKey}`)
    ).json()) as PcReferenceView;
    const currentEncounter = await (
      await page.request.get(`/api/encounters/${encounter.encounter_key}`)
    ).json();
    const added = await page.request.post(
      `/api/encounters/${encounter.encounter_key}/participants/character`,
      {
        data: {
          request_id: crypto.randomUUID(),
          expected_encounter_revision: currentEncounter.revision,
          source: {
            kind: "existing",
            character_key: characterKey,
            expected_character_revision: character.character_revision,
          },
        },
      },
    );
    expect(added.ok()).toBe(true);
    await page.goto(`/encounters/${encounter.slug}`);
    if (info.project.use.hasTouch)
      await activate(
        page.locator("[data-participant-key]").filter({ hasText: name }),
        info,
      );
    await activate(page.getByRole("button", { name: "View PC reference" }), info);
    const drawer = page.getByRole("dialog", { name, exact: true });
    await openCharacterSection(drawer, "Inventory", info);
    await expect(drawer.getByText("Custom state", { exact: true })).toBeVisible();
    await expect(drawer.getByText("Iron Wine", { exact: true })).toHaveCount(2);
    await openCharacterSection(drawer, "Progression", info);
    await expect(drawer.getByRole("heading", { name: /^Level / })).toHaveText([
      "Level 0",
      "Level 2",
      "Level 10",
    ]);
    await expect(
      drawer.getByRole("heading", { name: "Assurance (Arcana)" }),
    ).toBeVisible();
    await expect(
      drawer.getByRole("switch", { name: "Show feat sources" }),
    ).not.toBeChecked();
    await noPageOverflow(page);
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    if (characterKey) await deleteCharacters(page.request, [characterKey]);
  }
});

test("Magic keeps the spell list readable and reveals preparations at their exported rank", async ({
  page,
}, info) => {
  const source = {
    success: true,
    build: {
      name: `Caster with a borrowed spellbook ${info.project.name} ${Date.now()}`,
      level: 7,
      abilities: { int: 18, cha: 12 },
      money: { gp: 0, sp: null },
      focusPoints: 1,
      focus: {
        arcane: {
          int: {
            abilityBonus: 4,
            proficiency: 4,
            itemBonus: 1,
            focusSpells: ["Life Boost"],
          },
        },
      },
      feats: [],
      specials: [],
      spellCasters: [
        {
          name: "Wizard",
          magicTradition: "arcane",
          ability: "int",
          proficiency: 4,
          spellcastingType: "prepared",
          perDay: [0, 2, 1, 3, 1],
          spells: [{ spellLevel: 1, list: ["Force Barrage"] }],
          prepared: [
            { spellLevel: 3, list: ["Force Barrage", "Force Barrage", "Haste"] },
          ],
        },
        {
          name: "Gnome innate magic",
          magicTradition: "primal",
          ability: "cha",
          proficiency: 2,
          spellcastingType: "innate",
          innate: true,
          perDay: [0, 0, 2],
          spells: [{ spellLevel: 2, list: ["See the Unseen"] }],
        },
        {
          name: "Bard",
          magicTradition: "occult",
          spellcastingType: "spontaneous",
          proficiency: 2,
          spells: [{ spellLevel: 1, list: ["Fear"] }],
        },
      ],
    },
  };
  await page.goto("/characters");
  await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
  await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
  const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
  await importer.getByLabel("Pathbuilder JSON").fill(JSON.stringify(source));
  await activate(importer.getByRole("button", { name: "Continue", exact: true }), info);
  await openCharacterSection(importer, "Inventory", info);
  const inventory = importer.getByRole("tabpanel", { name: "Inventory", exact: true });
  await expect(inventory.getByRole("heading", { name: "Inventory" })).toBeVisible();
  await expect(inventory.getByText("Coins 0 gp", { exact: true })).toBeVisible();
  await expect(inventory.getByRole("table")).toHaveCount(0);
  await openCharacterSection(importer, "Magic", info);
  const magic = importer.getByRole("tabpanel", { name: "Magic" });
  await expect(magic.getByText("Standard base values", { exact: true })).toHaveCount(0);
  const focusLink = magic.getByRole("link", { name: "Focus spells", exact: true });
  await expect(focusLink).toHaveAttribute("href", /^#/);
  if (info.project.use.hasTouch) await activate(focusLink, info);
  else await focusLink.press("Enter");
  const focusHeading = magic.getByRole("heading", {
    name: "Focus spells",
    exact: true,
  });
  await expect(focusHeading).toBeFocused();
  const focus = magic.getByRole("region", { name: "Focus spells", exact: true });
  await expect(focus.getByText("Focus pool 1 point", { exact: true })).toBeVisible();
  await expect(focus.locator(".character-magic__context")).toContainText(
    /Arcane.*Expert/,
  );
  const dc = focus.getByRole("button", { name: /Spell DC breakdown.*25/ });
  await expect(dc).toBeVisible();
  await activate(dc, info);
  const explanation = page.getByRole("dialog", { name: "Spell DC breakdown" });
  await expect(explanation).toContainText(/Base DC\s*10/);
  await expect(explanation).toContainText(/Intelligence\s*\+4/);
  await expect(explanation).toContainText(/Proficiency\s*\+11/);
  await expect(explanation).toContainText(/Reported item bonus \+1/);
  if (info.project.use.hasTouch) {
    await activate(
      explanation.getByRole("button", { name: "Close explanation" }),
      info,
    );
  } else {
    await explanation.press("Escape");
    await expect(dc).toBeFocused();
  }
  await expect(explanation).toBeHidden();
  await activate(magic.getByRole("link", { name: "Innate spells", exact: true }), info);
  const innate = magic.getByRole("region", { name: "Innate spells", exact: true });
  await expect(
    innate.getByRole("heading", { name: "Innate spells", exact: true }),
  ).toBeFocused();
  await expect(innate.getByText("See the Unseen", { exact: true })).toBeVisible();
  await expect(innate).not.toContainText(/slots|remaining|Innate Yes/);
  await expect(innate.locator(".character-magic__context")).toContainText(
    /Primal.*Expert/,
  );
  const innateDc = innate.getByRole("button", { name: /Spell DC breakdown.*22/ });
  await expect(
    innate.getByRole("button", { name: /Spell attack breakdown.*12/ }),
  ).toBeVisible();
  await activate(innateDc, info);
  await expect(explanation).toContainText(/Charisma\s*\+1/);
  await expect(explanation).toContainText(/Proficiency\s*\+11/);
  await expect(explanation).toContainText(/Base DC\s*10/);
  await activate(explanation.getByRole("button", { name: "Close explanation" }), info);
  await expect(explanation).toBeHidden();
  const preparedSpells = magic.getByRole("radio", { name: "Prepared spells" });
  const knownSpells = magic.getByRole("radio", { name: "Known spells" });
  const preparedRow = magic.locator(".actor-casting__row").filter({ hasText: "Haste" });
  await expect(preparedSpells).toBeChecked();
  await expect(preparedRow).toContainText(/Force Barrage\s*×2/);
  await expect(magic.getByText(/Rank 4.*1 slot/)).toBeVisible();
  await activate(knownSpells.locator(".."), info);
  await expect(knownSpells).toBeChecked();
  await expect(magic.getByText("Force Barrage", { exact: true }).first()).toBeVisible();
  await expect(magic.getByText("See the Unseen", { exact: true })).toBeVisible();
  await expect(magic.getByText("Fear", { exact: true })).toBeVisible();
  await expect(magic.getByText(/\bHaste$/)).toBeHidden();
  await expect(magic.getByText(/Rank 4.*1 slot/)).toBeVisible();
  if (info.project.use.hasTouch) await activate(preparedSpells.locator(".."), info);
  else await knownSpells.press("ArrowLeft");
  await expect(preparedSpells).toBeChecked();
  await expect(preparedRow).toContainText("Rank 3");
  await expect(preparedRow).toContainText(/Force Barrage\s*×2/);
  await expect(preparedRow).toContainText("Haste");
  await noPageOverflow(page);
  await activate(knownSpells.locator(".."), info);
  await expect(magic.getByText(/\bHaste$/)).toBeHidden();
  await expect(magic.getByText("Force Barrage", { exact: true }).first()).toBeVisible();

  const find = importer.getByRole("textbox", { name: "Find in character" });
  const results = importer.getByRole("list", { name: "Character search results" });
  for (const query of ["Spell attack +15", "Item bonus +1"]) {
    await find.fill(query);
    await activate(results.getByRole("button", { name: /Focus spells/ }), info);
    await expect(
      focus.getByRole("button", { name: /Spell attack breakdown.*15/ }),
    ).toBeFocused();
    await expect(
      page.getByRole("dialog", { name: "Spell attack breakdown" }),
    ).toBeHidden();
  }
  const bard = magic.getByRole("heading", { name: "Bard", exact: true }).locator("..");
  for (const query of ["Reported proficiency Bard", "Recorded rank Bard"]) {
    await find.fill(query);
    await activate(
      results.getByRole("button", { name: /Reported proficiency.*Magic.*Bard/ }),
      info,
    );
    await expect(bard.locator("[data-character-find-hit]")).toContainText(
      "Trained (reported)",
    );
  }
  await activate(bard.getByRole("button", { name: /Show casting details/ }), info);
  const recordedDetails = page.getByRole("dialog", { name: "Show casting details" });
  await expect(recordedDetails).toContainText(
    /enough information to calculate spell attack or DC/,
  );
  await activate(
    recordedDetails.getByRole("button", { name: "Close explanation" }),
    info,
  );
  await expect(recordedDetails).toBeHidden();
  await find.fill("Spell DC 22 Gnome");
  await activate(results.getByRole("button", { name: /Spell DC.*Magic.*Gnome/ }), info);
  await expect(innateDc).toBeFocused();
  await expect(explanation).toBeHidden();
  for (const query of ["Focus pool", "Points"]) {
    await find.fill(query);
    await activate(results.getByRole("button", { name: "Focus pool Magic" }), info);
    const pool = magic.locator("[data-character-find-hit]");
    await expect(pool).toHaveText("Focus pool 1 point");
    await expect(pool).toBeFocused();
    await expect(pool).toBeInViewport();
  }
  const preparedMatches = results.getByRole("button", {
    name: /Force Barrage.*Rank 3.*Prepared/,
  });
  for (const occurrence of [1, 2]) {
    await find.fill("Force Barrage");
    await expect(preparedMatches).toHaveText([/1 of 2$/, /2 of 2$/]);
    await activate(preparedMatches.nth(occurrence - 1), info);
    await expect(preparedSpells).toBeChecked();
    await expect(preparedRow.getByText(/^Force Barrage\s*×2$/)).toBeFocused();
    await activate(knownSpells.locator(".."), info);
  }

  await activate(
    importer.getByRole("button", { name: "Add character", exact: true }),
    info,
  );
  await expect(page).toHaveURL(/\/characters\/character_/);
  const characterKey = new URL(page.url()).pathname.split("/").at(-1)!;
  const encounter = await createEncounter(page.request, `Casting base ${Date.now()}`);
  try {
    const viewport = page.viewportSize()!;
    await openCharacterSection(page, "Inventory", info);
    await page.setViewportSize({ width: 320, height: 500 });
    const picker = page.getByRole("combobox", { name: "Character sheet section" });
    await picker.focus();
    await picker.press("Enter");
    await expect(
      page.getByRole("option", { name: "Magic", exact: true }),
    ).toBeVisible();
    await picker.press("ArrowDown");
    await picker.press("Enter");
    const magicPanel = page.getByRole("tabpanel", { name: "Magic" });
    await expect(magicPanel).toBeFocused();
    await expect(magicPanel).toBeInViewport();
    await page.setViewportSize(viewport);
    const attack = { name: /Spell attack breakdown.*15/ };
    await expect(page.getByRole("button", attack).first()).toBeVisible();
    const character = (await (
      await page.request.get(`/api/characters/${characterKey}`)
    ).json()) as PcReferenceView;
    const current = await (
      await page.request.get(`/api/encounters/${encounter.encounter_key}`)
    ).json();
    const added = await page.request.post(
      `/api/encounters/${encounter.encounter_key}/participants/character`,
      {
        data: {
          request_id: crypto.randomUUID(),
          expected_encounter_revision: current.revision,
          source: {
            kind: "existing",
            character_key: characterKey,
            expected_character_revision: character.character_revision,
          },
        },
      },
    );
    expect(added.ok()).toBe(true);
    await page.goto(`/encounters/${encounter.slug}`);
    if (info.project.use.hasTouch) {
      await activate(
        page.locator("[data-participant-key]").filter({ hasText: source.build.name }),
        info,
      );
    }
    await activate(page.getByRole("button", { name: "View PC reference" }), info);
    const drawer = page.getByRole("dialog", { name: source.build.name, exact: true });
    await openCharacterSection(drawer, "Magic", info);
    await expect(drawer.getByRole("button", attack).first()).toBeVisible();
    await expect(
      drawer
        .getByRole("region", { name: "Innate spells" })
        .getByRole("button", { name: /Spell DC breakdown.*22/ }),
    ).toBeVisible();
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await deleteCharacters(page.request, [characterKey]);
  }
});

test("character Find marks Speed, AC and Max HP in Status and respects encounter HP ownership", async ({
  page,
}, info) => {
  const json = exportedCharacter(`Movement ${info.project.name} ${Date.now()}`);
  const build = JSON.parse(json);
  Object.assign(build.build.attributes, { speed: 25, speedBonus: 5 });
  build.build.acTotal = { acTotal: 24 };
  const source = JSON.stringify(build);
  const preview = await page.request.post("/api/characters/pathbuilder/preview", {
    data: { json: source },
  });
  expect(preview.ok()).toBeTruthy();
  const { artifact_generation } = await preview.json();
  const saved = await page.request.post("/api/characters/pathbuilder", {
    data: {
      json: source,
      request_id: crypto.randomUUID(),
      expected_artifact_generation: artifact_generation,
    },
  });
  expect(saved.ok()).toBeTruthy();
  const { character_key } = await saved.json();
  const encounter = await createEncounter(page.request, "Status Find " + Date.now());
  try {
    await page.goto(`/characters/${character_key}`);
    await openCharacterSection(page, "Inventory", info);
    const inventory = page.getByRole("tabpanel", { name: "Inventory", exact: true });
    await expect(inventory).toBeVisible();
    const find = page.getByRole("textbox", { name: "Find in character" });
    const results = page.getByRole("list", { name: "Character search results" });
    const status = page.getByRole("region", { name: "Status", exact: true });
    for (const [query, result, value] of [
      ["Speed", /Speed.*Status/, "30 ft."],
      ["Armor Class", /AC.*Status/, "24"],
      ["Max HP", /Max HP.*Status/, "64"],
    ] as const) {
      await find.fill(query);
      await expect(results.getByRole("button")).toHaveCount(1);
      await activate(results.getByRole("button", { name: result }), info);
      await expect(inventory).toBeVisible();
      const marked = status.locator("[data-character-find-hit]");
      await expect(marked).toContainText(value);
      await expect(marked).toBeFocused();
      await expect(marked).toBeInViewport();
    }

    const character = await page.request.get(`/api/characters/${character_key}`);
    expect(character.ok()).toBeTruthy();
    const { character_revision } = (await character.json()) as PcReferenceView;
    const currentEncounter = await page.request.get(
      `/api/encounters/${encounter.encounter_key}`,
    );
    expect(currentEncounter.ok()).toBeTruthy();
    const { revision } = (await currentEncounter.json()) as EncounterDetailView;
    const added = await page.request.post(
      `/api/encounters/${encounter.encounter_key}/participants/character`,
      {
        data: {
          request_id: crypto.randomUUID(),
          expected_encounter_revision: revision,
          source: {
            kind: "existing",
            character_key,
            expected_character_revision: character_revision,
          },
        },
      },
    );
    expect(added.ok(), await added.text()).toBeTruthy();
    const updated = await page.request.get(
      `/api/encounters/${encounter.encounter_key}`,
    );
    const { participants } = (await updated.json()) as EncounterDetailView;
    const participant = participants[0];
    const hpChange = await page.request.post(
      `/api/encounters/${encounter.encounter_key}/participants/${participant.participant_key}/hp`,
      {
        data: {
          request_id: crypto.randomUUID(),
          expected_revision: participant.revision,
          action: {
            kind: "set_values",
            current: { input: "12" },
            maximum: { input: "72" },
            temporary: "3",
          },
        },
      },
    );
    expect(hpChange.ok(), await hpChange.text()).toBeTruthy();
    await page.goto(`/encounters/${encounter.slug}`);
    if (info.project.use.hasTouch)
      await activate(page.locator("[data-participant-key]"), info);
    await activate(page.getByRole("button", { name: "View PC reference" }), info);
    const drawer = page.getByRole("dialog", { name: build.build.name, exact: true });
    const drawerFind = drawer.getByRole("textbox", { name: "Find in character" });
    await drawerFind.fill("HP");
    await activate(drawer.getByRole("button", { name: /HP.*Status/ }), info);
    const hp = drawer
      .getByRole("region", { name: "Status", exact: true })
      .locator("[data-character-find-hit]");
    await expect(hp).toContainText("12 / 72+3 temp");
    await expect(hp).toBeFocused();
    await expect(
      drawer.getByRole("button", { name: "Show maximum HP calculation" }),
    ).toHaveCount(0);
    await drawerFind.fill("Speed");
    await activate(drawer.getByRole("button", { name: /Speed.*Status/ }), info);
    const speed = drawer
      .getByRole("region", { name: "Status", exact: true })
      .locator("[data-character-find-hit]");
    await expect(speed).toContainText("30 ft.");
    await expect(speed).toBeInViewport();
  } finally {
    await page.request.delete(`/api/encounters/${encounter.encounter_key}`);
    await deleteCharacters(page.request, [character_key]);
  }
});

test("a skill with unknown worn armor shows a subtotal before opening details", async ({
  page,
}, info) => {
  const source = JSON.parse(exportedCharacter("Skill subtotal"));
  source.build.proficiencies.acrobatics = 0;
  source.build.proficiencies.society = 0;
  source.build.armor = [{ name: "Unresolved armor fixture", qty: 1, worn: true }];
  await page.goto("/characters");
  await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
  await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
  const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
  await importer.getByLabel("Pathbuilder JSON").fill(JSON.stringify(source));
  await activate(importer.getByRole("button", { name: "Continue", exact: true }), info);
  const acrobatics = importer.getByRole("button", {
    name: "Show details for Acrobatics: +3 subtotal",
  });
  await expect(acrobatics.getByText("+3 subtotal", { exact: true })).toBeVisible();
  await activate(acrobatics, info);
  const details = page.getByRole("dialog", { name: "Show details for Acrobatics" });
  await expect(
    details.getByText("Armor check penalty unverified", { exact: true }),
  ).toBeVisible();
  await expect(details.getByText("Worn armor", { exact: true })).toBeVisible();
  const calculation = details.getByRole("region", { name: "Acrobatics calculation" });
  await expect(
    calculation.getByRole("columnheader", { name: "Source", exact: true }),
  ).toBeVisible();
  const subtotal = calculation.getByRole("row", { name: "Verified subtotal +3" });
  await expect(subtotal).toBeVisible();
  await expect(subtotal.getByRole("cell", { name: "+3" })).toHaveCSS(
    "text-align",
    "right",
  );
  await expect(calculation.getByText("Worn armor", { exact: true })).toHaveCount(0);
  await expect(details.getByText("Base modifier", { exact: true })).toHaveCount(0);
  await expect(details.getByRole("link")).toHaveCount(0);

  await activate(details.getByRole("button", { name: "Close explanation" }), info);
  await page.setViewportSize({ width: 800, height: 320 });
  await activate(
    importer.getByRole("button", { name: "Show details for Society: +4" }),
    info,
  );
  const shortDetails = page.getByRole("dialog", { name: "Show details for Society" });
  await expect(shortDetails.getByText("Total modifier", { exact: true })).toBeVisible();
  await expect
    .poll(() =>
      shortDetails.evaluate((panel) => panel.scrollHeight - panel.clientHeight),
    )
    .toBe(0);
});

test("character Find lands on partial movement and defense values in a Pathbuilder draft", async ({
  page,
}, info) => {
  const source = JSON.parse(exportedCharacter("Partial movement draft"));
  source.build.attributes.speed = 25;
  delete source.build.attributes.ancestryhp;
  source.build.acTotal = { acProfBonus: 10 };
  await page.goto("/characters");
  await activate(page.getByRole("button", { name: "Add PC", exact: true }), info);
  await activate(page.getByRole("menuitem", { name: "From Pathbuilder" }), info);
  const importer = page.getByRole("dialog", { name: "Import from Pathbuilder" });
  await importer.getByLabel("Pathbuilder JSON").fill(JSON.stringify(source));
  await activate(importer.getByRole("button", { name: "Continue", exact: true }), info);
  await openCharacterSection(importer, "Inventory", info);
  await importer.getByRole("textbox", { name: "Find in character" }).fill("Speed");
  await activate(importer.getByRole("button", { name: /Movement.*Status/ }), info);
  await expect(importer.getByRole("tabpanel", { name: "Inventory" })).toBeVisible();
  const movement = importer
    .getByRole("region", { name: "Status", exact: true })
    .locator("[data-character-find-hit]");
  await expect(movement.getByText("Base", { exact: true })).toBeVisible();
  await expect(movement.getByText("25 ft.", { exact: true })).toBeVisible();
  await expect(movement.getByRole("button")).toHaveCount(0);
  await expect(movement).toBeFocused();
  await expect(movement).toBeInViewport();

  const find = importer.getByRole("textbox", { name: "Find in character" });
  for (const [query, label] of [
    ["AC", "AC"],
    ["Armor Class", "AC"],
    ["Max HP", "Max HP"],
    ["Maximum HP", "Max HP"],
    ["Hit Points", "Max HP"],
  ]) {
    await openCharacterSection(importer, "Inventory", info);
    await find.fill(query);
    const results = importer.getByRole("list", { name: "Character search results" });
    await activate(
      results.getByRole("button", { name: `${label} Checks · Defenses`, exact: true }),
      info,
    );
    const checks = importer.getByRole("tabpanel", { name: "Checks", exact: true });
    const row = checks.locator("[data-character-find-hit]");
    const anchor = row.locator("[id][tabindex='-1']").filter({ hasText: label });
    await expect(anchor).toBeFocused();
    await expect(anchor).toBeInViewport();
  }
});

test("character Find restores focus after removal only if the removed row still had focus", async ({
  page,
}, info) => {
  const build = JSON.parse(
    exportedCharacter(`Find refresh ${info.project.name} ${Date.now()}`),
  );
  build.build.weapons = [{ name: "Dagger", display: "Old weapon" }];
  const json = JSON.stringify(build);
  const preview = await page.request.post("/api/characters/pathbuilder/preview", {
    data: { json },
  });
  expect(preview.ok()).toBe(true);
  const saved = await page.request.post("/api/characters/pathbuilder", {
    data: {
      json,
      request_id: crypto.randomUUID(),
      expected_artifact_generation: (await preview.json()).artifact_generation,
    },
  });
  expect(saved.ok()).toBe(true);
  const { character_key } = await saved.json();
  const characterPath = `/api/characters/${character_key}`;
  const sheetPath = `${characterPath}/sheet`;

  try {
    for (const clickAway of [true, false]) {
      await page.goto(`/characters/${character_key}`);
      const find = page.getByRole("textbox", { name: "Find in character" });
      await find.fill("Old weapon");
      const results = page.getByRole("list", { name: "Character search results" });
      await activate(
        results.getByRole("button", { name: /Old weapon.*Inventory/ }),
        info,
      );
      const oldWeapon = page.getByText("Old weapon", { exact: true });
      await expect(oldWeapon).toBeFocused();
      const marked = page.locator("[data-character-find-hit]");
      await expect(marked).toContainText("Old weapon");

      const arrived = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      await page.route(
        `**${characterPath}`,
        async (route) => {
          const response = await route.fetch();
          const reference = (await response.json()) as PcReferenceView;
          reference.character_revision++;
          await route.fulfill({ response, json: reference });
        },
        { times: 1 },
      );
      await page.route(
        `**${sheetPath}`,
        async (route) => {
          const response = await route.fetch();
          const replacement = (await response.json()) as CharacterSheetResponse;
          replacement.character_revision++;
          const weapons = replacement
            .sheet!.sections.find((section) => section.kind === "inventory")!
            .groups.find((group) => group.kind === "weapons")!;
          weapons.rows = [
            {
              ...weapons.rows[0],
              label: "Replacement weapon",
              occurrence_id: "replacement-weapon",
            },
          ];
          arrived.resolve();
          await release.promise;
          await route.fulfill({ response, json: replacement });
        },
        { times: 1 },
      );

      try {
        await page.evaluate(() => window.dispatchEvent(new Event("visibilitychange")));
        await arrived.promise;
        await expect(oldWeapon).toBeFocused();
        if (clickAway) {
          // The padding is outside any focusable control in either header layout.
          await page.locator(".topbar").click({ position: { x: 4, y: 4 } });
          await expect(page.locator("body")).toBeFocused();
          await expect(marked).toContainText("Old weapon");
        }
      } finally {
        release.resolve();
      }

      await expect(page.getByText("Replacement weapon", { exact: true })).toBeVisible();
      await expect(marked).toHaveCount(0);
      await expect(clickAway ? page.locator("body") : find).toBeFocused();
    }
  } finally {
    await deleteCharacters(page.request, [character_key]);
  }
});

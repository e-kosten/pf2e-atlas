import { expect, test, type Locator, type Page } from "@playwright/test";
import type {
  ProgressionView,
  QueryPredicate,
  SearchResultsPage,
} from "../src/generated/atlas";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";
import { catalogOffer, catalogOptions } from "./progressionCatalog";

const battleMedicine = "feats-srd:wYerMk6F1RZb0Fwt";
const wrestlerDedication = "feats-srd:5npovgLMUlvtot2J";
const warriorOfLegend = "classfeatures:HssOCNIpcsmoeQ8T";
const connectionTypes = [
  "Prerequisites",
  "Offers",
  "Automatic grants",
  "Conditional grants",
  "Required dedications",
];

async function openAdvanced(page: Page) {
  const advanced = page.getByRole("button", { name: "Advanced filters", exact: true });
  const disclosure = page.getByRole("button", { name: /^Filters/ });
  await expect
    .poll(async () => (await advanced.isVisible()) || (await disclosure.isVisible()))
    .toBe(true);
  if (!(await advanced.isVisible())) await disclosure.click();
  await advanced.click();
  return page.getByRole("dialog", { name: "Advanced filters", exact: true });
}

async function addCondition(drawer: Locator, name: string) {
  const add = drawer.getByRole("combobox", { name: "Add condition" }).first();
  await add.click();
  await add.fill(name);
  await add.press("Enter");
}

async function setDepth(page: Page, drawer: Locator, name: string) {
  await drawer.getByRole("combobox", { name: "Progression depth" }).click();
  await page.getByRole("option", { name, exact: true }).click();
}

async function openConnectionTypes(page: Page, drawer: Locator) {
  const field = drawer.getByRole("combobox", { name: "Progression connection types" });
  await field.click();
  const option = (name: string) => page.getByRole("option", { name, exact: true });
  await expect(option(connectionTypes[0])).toBeVisible();
  return { field, option };
}

async function setConnectionTypes(page: Page, drawer: Locator, ...selected: string[]) {
  const { field, option } = await openConnectionTypes(page, drawer);
  for (const name of [
    ...selected,
    ...connectionTypes.filter((type) => !selected.includes(type)),
  ]) {
    const checked = String(selected.includes(name));
    if ((await option(name).getAttribute("aria-selected")) !== checked) {
      await option(name).click();
      await expect(option(name)).toHaveAttribute("aria-selected", checked);
    }
  }
  await field.press("Escape");
  await expect(option(connectionTypes[0])).toBeHidden();
}

async function chooseStartingRecord(page: Page, recordKey: string, title: string) {
  const picker = page.getByRole("dialog", { name: "Choose a starting record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill(title);
  await search.press("Enter");
  await picker.locator('[data-record-key="' + recordKey + '"]').click();
  await picker.getByRole("button", { name: "Choose record", exact: true }).click();
  await expect(picker).toBeHidden();
}

test("one progression condition edits all three depths and restores the exact record", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  const choose = drawer.getByRole("button", { name: "Choose starting record" });
  await expect(choose).toBeFocused();
  await expect(drawer.getByTitle("Automatic grants", { exact: true })).toBeVisible();
  await expect(drawer.getByTitle("Direct only", { exact: true })).toBeVisible();
  const initial = await openConnectionTypes(page, drawer);
  for (const type of connectionTypes)
    await expect(initial.option(type)).toHaveAttribute(
      "aria-selected",
      String(type === "Automatic grants"),
    );
  await initial.field.press("Escape");
  await setConnectionTypes(page, drawer, ...connectionTypes);
  await expect(drawer.getByText("All connection types", { exact: true })).toBeVisible();
  await setConnectionTypes(page, drawer, "Prerequisites");
  const one = await openConnectionTypes(page, drawer);
  await expect(one.option("Prerequisites")).toBeDisabled();
  await one.field.press("Escape");
  await choose.press("Enter");
  await chooseStartingRecord(page, battleMedicine, "Battle Medicine");
  const selected = drawer.getByRole("button", {
    name: "Change starting record Battle Medicine",
  });
  await expect(selected).toBeFocused();

  const pane = page.getByRole("region", { name: "Search results" });
  const medic = pane.getByRole("link", { name: /^Medic Dedication\b/ });
  const visit = pane.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(medic).toBeVisible();
  await expect(visit).toHaveCount(0);
  await setDepth(page, drawer, "Direct and indirect");
  await expect(medic).toBeVisible();
  await expect(visit).toBeVisible();
  await setDepth(page, drawer, "Indirect only");
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);

  await page.reload();
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);
  const restored = await openAdvanced(page);
  await expect(
    restored.getByRole("button", {
      name: "Change starting record Battle Medicine",
    }),
  ).toBeVisible();
  await expect(restored.getByTitle("Prerequisites", { exact: true })).toBeVisible();
  await expect(restored.getByTitle("Indirect only", { exact: true })).toBeVisible();
});

test("a result level filter allows a lower-level prerequisite to connect the chain", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      {
        kind: "progression_from",
        record_key: battleMedicine,
        link_types: ["prerequisites"],
        mode: "indirect",
      },
      { kind: "compare", field: "level", op: "eq", value: 4 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const results = page.getByRole("region", { name: "Search results" });
  const visit = results.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(visit).toBeVisible();
  await expect(results.getByRole("link", { name: /^Resuscitate\b/ })).toHaveCount(0);
  await visit.click();
  await page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first()
    .click();
  const explore = page.getByRole("region", { name: "Explore record" });
  const link = explore
    .getByRole("region", { name: "Prerequisites", exact: true })
    .getByRole("link", { name: "Medic Dedication", exact: true });
  await expect(link).toBeVisible();
  const origin = page.url();
  await link.press("Enter");
  await expect(catalogOffer(page, "Medic archetype feats")).toBeVisible();
  await expect(page).toHaveURL(origin);
  await expect(visit).toBeVisible();
  await page.goBack();
  await expect(link).toBeFocused();
  await expect(page).toHaveURL(origin);
});

test("an unavailable starting record remains editable beside another condition", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      {
        kind: "progression_from",
        record_key: "feats-srd:missing000000000",
        link_types: ["offers", "grants"],
        mode: "indirect",
      },
      { kind: "compare", field: "level", op: "eq", value: 4 },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  const missing = drawer.getByRole("button", {
    name: "Change starting record Record unavailable",
  });
  await expect(missing).toBeVisible();
  await missing
    .locator("xpath=ancestor::div[@data-rule-id]")
    .getByRole("button", { name: "Remove condition" })
    .click();
  await expect(missing).toHaveCount(0);
  await expect(drawer.getByText("Level", { exact: true })).toBeVisible();
});

test("the prerequisites picker follows exact indexed anchors across kinds", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "compare",
    field: "level",
    op: "eq",
    value: 4,
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  await setConnectionTypes(page, drawer, "Prerequisites");
  await drawer.getByRole("button", { name: "Choose starting record" }).click();
  const picker = page.getByRole("dialog", { name: "Choose a starting record" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("Spellstrike");
  await search.press("Enter");
  await expect(
    picker.locator('[data-record-key="actionspf2e:QDW9H8XLIjuW2fE4"]'),
  ).toBeVisible();
  await expect(
    picker.locator('[data-record-key="classfeatures:KVj5ofUwu3VJSrVw"]'),
  ).toHaveCount(0);
});

test("offers use the selected starting record and keep its identity when the connection types change", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "compare",
    field: "level",
    op: "eq",
    value: 2,
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  await setConnectionTypes(page, drawer, "Offers");
  await drawer.getByRole("button", { name: "Choose starting record" }).click();
  await chooseStartingRecord(page, wrestlerDedication, "Wrestler Dedication");

  const results = page.getByRole("region", { name: "Search results" });
  const combatGrab = results.getByRole("link", { name: /^Combat Grab\b/ });
  const selected = drawer.getByRole("button", {
    name: "Change starting record Wrestler Dedication",
  });
  await expect(combatGrab).toBeVisible();
  await setConnectionTypes(page, drawer, "Prerequisites");
  await expect(combatGrab).toHaveCount(0);
  await expect(selected).toBeVisible();
  await setConnectionTypes(page, drawer, "Offers", "Automatic grants");
  await expect(combatGrab).toBeVisible();
  await expect(selected).toBeVisible();
});

test("List uses native class membership and preserves multiclass level caps", async ({
  request,
}) => {
  const readiness = await request.get("/api/readiness");
  expect(readiness.ok()).toBeTruthy();
  const { artifact_generation } = await readiness.json();
  const fighter = "classes:8zn3cD6GSmoo1LW4";
  const basicManeuver = "feats-srd:baD02AcIpU7xUBlD";
  const advancedManeuver = "feats-srd:euWpgjPNcDjeXAWQ";
  async function membership(record_key: string, printed_level: number) {
    const response = await request.post("/api/records/progression", {
      data: { record_key, artifact_generation, read: { kind: "available_through" } },
    });
    expect(response.ok()).toBeTruthy();
    const { result }: ProgressionView = await response.json();
    if (result.kind !== "available_through")
      throw new Error("Expected available through");
    const choices = result.choices ?? [];
    const native = choices.find(({ step }) => step?.provider === fighter);
    expect(native?.step?.member_routes).toContainEqual(
      expect.objectContaining({
        provider: fighter,
        mechanism: { kind: "class_feat" },
        printed_level,
      }),
    );
    return { subject: native!.subject, choices };
  }

  const low = await membership("feats-srd:dF1HR6TqyMz03o6F", 2);
  expect(
    low.choices.find(({ step }) => step?.provider === basicManeuver),
  ).toMatchObject({
    role: "pool",
    subject: low.subject,
    offer_maximum: 2,
  });
  const high = await membership("feats-srd:2HoDwBAmPIAoKUVF", 6);
  const advanced = high.choices.find(({ step }) => step?.provider === advancedManeuver);
  expect(advanced).toMatchObject({ role: "pool", subject: high.subject });
  expect(advanced?.offer_maximum).toBeUndefined();
  expect(high.choices.map(({ step }) => step?.provider)).not.toContain(basicManeuver);
});

test("a conditional grant stays opt-in when opening an earlier four-type search", async ({
  page,
}) => {
  const key = "classfeatures:3JLW5vPshsJf3nCY";
  const filter = encodeFilterUrl({
    kind: "progression_from",
    record_key: key,
    mode: "direct",
    link_types: ["prerequisites", "offers", "grants", "required_dedications"],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await expect(drawer.getByText("All connection types", { exact: true })).toHaveCount(
    0,
  );
  const previous = await openConnectionTypes(page, drawer);
  for (const type of connectionTypes)
    await expect(previous.option(type)).toHaveAttribute(
      "aria-selected",
      String(type !== "Conditional grants"),
    );
  await previous.field.press("Escape");
  const results = page.getByRole("region", { name: "Search results" });
  const action = results.getByRole("link", { name: /^Finish The Job\b/i });
  await expect(action).toHaveCount(0);
  await setConnectionTypes(page, drawer, "Conditional grants");
  await expect(action).toBeVisible();
  await page.reload();
  await expect(action).toBeVisible();
  const restored = await openAdvanced(page);
  await expect(
    restored.getByTitle("Conditional grants", { exact: true }),
  ).toBeVisible();
  await setConnectionTypes(page, restored, "Automatic grants");
  await expect(action).toHaveCount(0);
});

test("the selected connection types distinguish offers, grants and required dedications", async ({
  page,
}) => {
  const starts = [
    { key: wrestlerDedication, name: "Titan Wrestler", link_types: ["grants"] },
    {
      key: warriorOfLegend,
      name: "Warrior of Legend Dedication",
      link_types: ["required_dedications"],
    },
  ] as const;
  for (const { key, name, link_types } of starts) {
    const progression = {
      kind: "progression_from",
      record_key: key,
      mode: "direct",
    } as const;
    const results = page.getByRole("region", { name: "Search results" });
    const row = results.getByRole("link", { name: new RegExp("^" + name + "\\b") });
    const selected = encodeFilterUrl({ ...progression, link_types: [...link_types] });
    await page.goto("/search?filter=" + selected);
    await expect(row).toBeVisible();
    const offers = encodeFilterUrl({ ...progression, link_types: ["offers"] });
    await page.goto("/search?filter=" + offers);
    if (key === wrestlerDedication)
      await expect(results.getByRole("link", { name: /^Combat Grab\b/ })).toBeVisible();
    else
      await expect(
        results.getByText("No matching records.", { exact: true }),
      ).toBeVisible();
    await expect(row).toHaveCount(0);
  }
});

test("Advanced prerequisite presence conditions compose with a progression filter", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "progression_from",
    record_key: battleMedicine,
    link_types: ["prerequisites"],
    mode: "any_depth",
  });
  await page.goto("/search?filter=" + filter);
  const results = page.getByRole("region", { name: "Search results" });
  const medic = results.getByRole("link", { name: /^Medic Dedication\b/ });
  const visit = results.getByRole("link", { name: /^Doctor.s Visitation\b/ });
  await expect(medic).toBeVisible();
  await expect(visit).toBeVisible();
  const drawer = await openAdvanced(page);
  for (const [field, value] of [
    ["Has prerequisites", "Yes"],
    ["Has dependents", "No"],
  ]) {
    await addCondition(drawer, field);
    await drawer.getByRole("combobox", { name: field, exact: true }).click();
    const option = page
      .locator(".ant-select-dropdown:visible .ant-select-item-option")
      .filter({ hasText: new RegExp(`^${value}$`) });
    await option.click();
    await expect(option).toBeHidden();
  }
  await expect(visit).toBeVisible();
  await expect(medic).toHaveCount(0);
});

test("Saved Lists restores combined connection types beside a Level limit", async ({
  page,
}) => {
  const slug = "progression-filter-" + crypto.randomUUID();
  const created = await page.request.post("/api/lists", {
    data: { slug, name: slug },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    for (const record_ref of [
      "feats-srd:dF1HR6TqyMz03o6F",
      "feats-srd:KxaYlC50zzHysJj8",
      "feats-srd:w0nSRBNwexM5Dh0D",
    ]) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/lists/${slug}`);
    const drawer = await openAdvanced(page);
    await addCondition(drawer, "Progression from");
    await setConnectionTypes(page, drawer, "Offers", "Automatic grants");
    await drawer.getByRole("button", { name: "Choose starting record" }).click();
    await chooseStartingRecord(page, wrestlerDedication, "Wrestler Dedication");
    const combatGrab = page.getByRole("link", { name: /^Combat Grab\b/ });
    const titanWrestler = page.getByRole("link", { name: /^Titan Wrestler\b/ });
    const whirlingThrow = page.getByRole("link", { name: /^Whirling Throw\b/ });
    await expect(whirlingThrow).toBeVisible();
    await addCondition(drawer, "Level");
    const maximumName = /^Level(?: \/ Rank)? maximum$/i;
    await drawer.getByRole("textbox", { name: maximumName }).fill("4");
    await expect(combatGrab).toBeVisible();
    await expect(titanWrestler).toBeVisible();
    await expect(whirlingThrow).toHaveCount(0);

    await page.reload();
    await expect(combatGrab).toBeVisible();
    await expect(titanWrestler).toBeVisible();
    await expect(whirlingThrow).toHaveCount(0);
    const restored = await openAdvanced(page);
    await expect(restored.getByRole("textbox", { name: maximumName })).toHaveValue("4");
    await expect(
      restored.getByRole("button", {
        name: "Change starting record Wrestler Dedication",
      }),
    ).toBeVisible();
    const { field, option } = await openConnectionTypes(page, restored);
    for (const type of connectionTypes)
      await expect(option(type)).toHaveAttribute(
        "aria-selected",
        String(type === "Offers" || type === "Automatic grants"),
      );
    await field.press("Escape");
    await restored.getByRole("button", { name: "Close", exact: true }).click();
    await expect(restored).toBeHidden();
    const filters = page.getByRole("dialog", { name: "Filter saved records" });
    await filters.getByRole("button", { name: "Advanced filters" }).press("Escape");
    await expect(filters).toBeHidden();
    await combatGrab.click();
    await page.getByRole("link", { name: "Progression", exact: true }).click();
    const explore = page.getByRole("region", { name: "Explore record" });
    const incoming = explore.getByRole("region", {
      name: "Available through",
      exact: true,
    });
    const pool = incoming.getByRole("link", {
      name: "Wrestler archetype feats",
      exact: true,
    });
    await expect(pool).toBeVisible();
    await expect(page).toHaveURL(/record_tab=progression/);
    const origin = page.url();
    await pool.click();
    await expect(catalogOptions(page)).toContainText(
      "Showing sources for Combat Grab.",
    );
    const wrestler = incoming.getByRole("link", {
      name: "Wrestler Dedication",
      exact: true,
    });
    await wrestler.click();
    await expect(catalogOffer(page, "Wrestler archetype feats")).toBeVisible();
    await expect(page).toHaveURL(origin);
    await page.goBack();
    await expect(wrestler).toBeFocused();
    await page.goBack();
    await expect(pool).toBeFocused();
    await expect(titanWrestler).toBeVisible();
    await expect(whirlingThrow).toHaveCount(0);
  } finally {
    const deleted = await page.request.delete(`/api/lists/${list.list_key}`);
    expect(deleted.ok()).toBeTruthy();
  }
});

test("a verified class selection is a direct prerequisite after restoring Search", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  await addCondition(drawer, "Progression from");
  await setConnectionTypes(page, drawer, "Prerequisites");
  await drawer.getByRole("button", { name: "Choose starting record" }).click();
  await chooseStartingRecord(page, "classfeatures:3KPZ7svIO6kmmEKH", "Ruffian");
  const results = page.getByRole("region", { name: "Search results" });
  const verify = async () => {
    for (const name of [
      "Brutal Beating",
      "Ambushing Knockdown",
      "Vicious Debilitations",
    ])
      await expect(
        results.getByRole("link", { name: new RegExp("^" + name) }),
      ).toBeVisible();
  };
  await verify();
  await page.reload();
  await verify();
});

async function showMatchingSections(page: Page) {
  await page.addInitScript(() =>
    localStorage.setItem(
      "atlas.search.preferences.v1",
      JSON.stringify({ version: 1, matchDisplay: "sections" }),
    ),
  );
}

test("Psi Development and the contributing mind share one editable Search condition", async ({
  page,
}) => {
  await showMatchingSections(page);
  const provider = "feats-srd:HkbP5zbN2meRiP7w";
  const contributor = "classfeatures:8dAm3ULUqaK4N5a7";
  const target = "spells-srd:sUr5KCpeE6AXfvPp";
  await page.goto(
    "/search?filter=" +
      encodeFilterUrl({
        kind: "progression_from",
        mode: "direct",
        record_key: provider,
        link_types: ["offers"],
      }),
  );
  const results = page.getByRole("region", { name: "Search results" });
  await expect(page.getByText("18 records", { exact: true })).toBeVisible();
  const drawer = await openAdvanced(page);
  await drawer.getByRole("button", { name: "Choose contributor" }).click();
  const picker = page.getByRole("dialog", { name: "Choose a contributor" });
  const search = picker.getByRole("searchbox", { name: "Search records" });
  await search.fill("The Tangible Dream");
  await search.press("Enter");
  await picker.locator('[data-record-key="' + contributor + '"]').click();
  await picker.getByRole("button", { name: "Choose record", exact: true }).click();
  await expect(picker).toBeHidden();
  await expect(drawer.getByRole("combobox", { name: "Progression depth" })).toHaveCount(
    0,
  );
  await expect(page.getByText("3 records", { exact: true })).toBeVisible();
  await page.reload();
  const restored = await openAdvanced(page);
  await expect(
    restored.getByRole("button", { name: "Change starting record Psi Development" }),
  ).toBeVisible();
  await expect(
    restored.getByRole("button", { name: "Change contributor The Tangible Dream" }),
  ).toBeVisible();
  await restored.getByRole("button", { name: "Close", exact: true }).click();
  for (const name of ["Figment", "Shield", "Imaginary Weapon"]) {
    await expect(
      results.getByRole("link", { name: new RegExp("^" + name + "\\b") }),
    ).toBeVisible();
  }
  await expect(results.getByRole("link", { name: /^Astral Rain\b/ })).toHaveCount(0);
  await results.getByRole("link", { name: /^Imaginary Weapon\b/ }).click();
  const link = page.getByRole("link", {
    name: "View choice for Psi Development with The Tangible Dream",
  });
  await expect(link).toBeVisible();
  const preview = page.getByRole("region", { name: "Record preview", exact: true });
  await expect(
    preview.getByRole("link", { name: "Progression", exact: true }),
  ).toBeVisible();
  await expect(preview).not.toContainText("Progression: Progression");
  const url = new URL((await link.getAttribute("href"))!, page.url());
  for (const [key, value] of Object.entries({
    record: provider,
    contributor,
    target,
    role: "offers",
  }))
    expect(url.searchParams.get(key)).toBe(value);
  expect(url.searchParams.get("decision")).toBeTruthy();
  const origin = page.url();
  await link.click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Psi Development", exact: true }),
  ).toBeVisible();
  const selected = page
    .locator("[data-contribution-route]")
    .getByRole("link", { name: "Imaginary Weapon", exact: true });
  await expect(selected).toBeFocused();
  await page.goBack();
  await expect(link).toBeFocused();
  await link.press("Enter");
  await expect(selected).toBeFocused();
  await page.reload();
  await expect(selected).toBeFocused();
  await expect(selected).toBeInViewport();
  const menuButton = page.getByRole("button", { name: "Characters", exact: true });
  await menuButton.click();
  const bookmark = page
    .getByRole("menu", { name: "Characters" })
    .getByRole("link", { name: "Progression" });
  await expect(bookmark).toHaveAttribute(
    "href",
    new URL(page.url()).pathname + new URL(page.url()).search,
  );
  await page.keyboard.press("Escape");
  const gaps = await page.evaluateHandle(() => {
    const missing: string[] = [];
    const observer = new MutationObserver(() => {
      const title = document.querySelector("h1")?.innerText;
      if (title !== "Psi Development") missing.push(title ?? "missing");
    });
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    return { missing, observer };
  });
  await page.getByRole("radio", { name: "Graph", exact: true }).press("Space");
  const choice = page
    .getByRole("dialog", { name: "Add connections for Psi Development" })
    .getByRole("region", { name: "Psi Development with The Tangible Dream" })
    .getByRole("button", { name: /^Imaginary Weapon\b/ });
  await expect(choice).toBeFocused();
  await expect(choice).toBeInViewport();
  await page.getByRole("radio", { name: "List", exact: true }).press("Space");
  await expect(selected).toBeVisible();
  expect(
    await gaps.evaluate(({ missing, observer }) => {
      observer.disconnect();
      return missing;
    }),
  ).toEqual([]);
  expect(new URL(page.url()).searchParams.get("target")).toBe(target);
  await page.goBack();
  await expect(page).toHaveURL(origin);
  await expect(link).toBeVisible();
});

test("clearing either progression filter returns focus to its record picker", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "progression_with",
    provider: "feats-srd:HkbP5zbN2meRiP7w",
    contributor: "classfeatures:8dAm3ULUqaK4N5a7",
    role: "offers",
  });
  for (const [button, expected] of [
    ["Clear starting record", "Any provider"],
    ["Clear contributor", "Choose contributor"],
  ]) {
    await page.goto("/search?filter=" + filter);
    const drawer = await openAdvanced(page);
    await drawer.getByRole("button", { name: button, exact: true }).press("Enter");
    const picker = drawer.getByRole("button", { name: expected, exact: true });
    await expect(picker).toBeFocused();
    await expect(picker).toHaveText(expected);
  }
});

test("Second Adept grants a conditional benefit and has no direct offer for the same implement", async ({
  page,
}) => {
  await showMatchingSections(page);
  const direct = (role: "offers" | "conditional_grants") =>
    encodeFilterUrl({
      kind: "progression_with",
      contributor: "classfeatures:DhdLzrcMvB93Rjmt",
      provider: "classfeatures:ZEUxZ4Ta1kDPHiq5",
      role,
    });
  await page.goto("/search?filter=" + direct("conditional_grants"));
  const benefit = page
    .getByRole("region", { name: "Search results" })
    .getByRole("link", { name: /^Adept Benefit \(Regalia\)/ });
  await expect(benefit).toBeVisible();
  await benefit.click();
  const conditions = page.getByRole("link", {
    name: "View conditions for Second Adept with Regalia",
  });
  await expect(conditions).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  // Wait for the narrow reader to replace the split view before sending Enter.
  await expect(benefit).toBeHidden();
  await expect(conditions).toBeVisible();
  await conditions.press("Enter");
  await expect(
    page.getByRole("link", { name: "Adept Benefit (Regalia)", exact: true }),
  ).toBeFocused();
  await page.goBack();
  await expect(conditions).toBeFocused();
  await page.goto("/search?filter=" + direct("offers"));
  await expect(page.getByText("0 results", { exact: true }).first()).toBeAttached();
  await expect(page.getByText("No matching records.", { exact: true })).toBeVisible();
  await expect(benefit).toHaveCount(0);
});

test("Search progression proofs bind input and outcome on one member in both directions", async ({
  request,
}) => {
  const provider = "feats-srd:HkbP5zbN2meRiP7w";
  const contributor = "classfeatures:8dAm3ULUqaK4N5a7";
  const other = "classfeatures:rvpTsj9epRuNH3uB";
  const target = "spells-srd:sUr5KCpeE6AXfvPp";
  const search = async (filter: QueryPredicate, result_detail = "evidence") => {
    const response = await request.post("/api/search/page", {
      data: {
        criteria: { kind: "list_records", filter },
        page: { number: 1, size: 25 },
        result_detail,
      },
    });
    expect(response.ok()).toBeTruthy();
    const body: SearchResultsPage = await response.json();
    return body.rows;
  };
  const offers = (input: string, from?: string): QueryPredicate => ({
    kind: "progression_with",
    role: "offers",
    contributor: input,
    provider: from,
  });
  const reverse = (input: string): QueryPredicate => ({
    kind: "exists",
    collection: "progression_effects",
    scope_id: "offer",
    clause_id: "choice",
    predicate: {
      kind: "all_of",
      children: [
        { kind: "compare", field: "target", op: "eq", value: target },
        { kind: "compare", field: "contributor", op: "eq", value: input },
        { kind: "compare", field: "operation", op: "eq", value: "deferred_grant" },
        { kind: "compare", field: "selection", op: "eq", value: "named" },
      ],
    },
  });
  const spell = (await search(offers(contributor))).find(
    (row) => row.record.record_key === target,
  );
  const forward = spell?.progression_matches?.actions.find(
    (action) => action.provider === provider,
  );
  expect(forward).toMatchObject({
    provider,
    contributor,
    target,
    role: "offers",
    direction: "outgoing",
    decision: expect.stringMatching(/\S/),
  });
  const feat = (await search(reverse(contributor))).find(
    (row) => row.record.record_key === provider,
  );
  expect(feat?.progression_matches?.actions).toMatchObject([
    {
      provider,
      contributor,
      target,
      role: "offers",
      decision: forward?.decision,
      direction: "incoming",
      clause_id: "choice",
    },
  ]);
  expect(
    (await search(reverse(other))).some((row) => row.record.record_key === provider),
  ).toBe(false);
  const alternatives = await search(offers(other, provider));
  expect(alternatives.map((row) => row.record.title).sort()).toEqual([
    "Detect Magic",
    "Glimpse Weakness",
    "Guidance",
  ]);
  const records = await search(offers(contributor, provider), "records");
  expect(records.map((row) => row.record.title).sort()).toEqual([
    "Figment",
    "Imaginary Weapon",
    "Shield",
  ]);
  for (const row of records) {
    expect(row.progression_matches, row.record.record_key).toBeUndefined();
  }
  const paragon = "classfeatures:QEtgbY8N2V4wTbsI";
  expect(await search(offers("classfeatures:DhdLzrcMvB93Rjmt", paragon))).toEqual([]);
  expect(
    (await search(offers("classfeatures:EkNT2EhbClDQJUAG", paragon))).map(
      (row) => row.record.record_key,
    ),
  ).toEqual(["classfeatures:zOMYv2nl2gGICErA"]);
});

test("Search progression proofs page all 18 distinct Psi Development choices and restore focus", async ({
  browserName,
  page,
  request,
}) => {
  await showMatchingSections(page);
  const provider = "feats-srd:HkbP5zbN2meRiP7w";
  const search = async (filter: QueryPredicate) => {
    const response = await request.post("/api/search/page", {
      data: {
        criteria: { kind: "list_records", filter },
        page: { number: 1, size: 25 },
        result_detail: "evidence",
      },
    });
    expect(response.ok()).toBeTruthy();
    return (await response.json()) as SearchResultsPage;
  };
  const offered = await search({
    kind: "progression_from",
    mode: "direct",
    link_types: ["offers"],
    record_key: provider,
  });
  const targets = offered.rows.map((row) => row.record.record_key);
  expect(targets).toHaveLength(18);
  expect(new Set(targets).size).toBe(18);
  const reverse: QueryPredicate = {
    kind: "exists",
    collection: "progression_effects",
    scope_id: "paths",
    clause_id: "paths",
    predicate: { kind: "in", field: "target", values: targets },
  };
  const filter: QueryPredicate = {
    kind: "any_of",
    children: [reverse, { ...reverse, scope_id: "repeat", clause_id: "repeat" }],
  };
  const batch = await search(filter);
  const first = batch.rows.find(
    (row) => row.record.record_key === provider,
  )?.progression_matches;
  expect(first?.page).toMatchObject({ number: 1, total: 18, count: 3, next_page: 2 });
  const paths = [...first!.actions];
  const continuation = (
    number: number,
    artifact_generation = batch.artifact_generation,
  ) =>
    request.post("/api/records/progression", {
      data: {
        record_key: provider,
        artifact_generation,
        read: { kind: "search_matches", filter, number },
      },
    });
  for (let number = 2; number <= 6; number++) {
    const response = await continuation(number);
    expect(response.ok()).toBeTruthy();
    const { result }: ProgressionView = await response.json();
    if (result.kind !== "search_matches") throw new Error("Expected matching paths");
    expect(result.page).toMatchObject({
      number,
      total: 18,
      count: 3,
      has_more: number < 6,
    });
    paths.push(...result.actions);
  }
  expect(paths.map((action) => action.target).sort()).toEqual([...targets].sort());
  expect((await continuation(2, "stale")).status()).toBe(409);
  expect((await continuation(7)).status()).toBe(400);

  await page.goto("/search?filter=" + encodeFilterUrl(reverse));
  const results = page.getByRole("region", { name: "Search results" });
  await results.getByRole("link", { name: /^Psi Development\b/ }).click();
  const section = page.getByRole("region", { name: "Matching progression" });
  const links = section.getByRole("link", { name: /^View choice/ });
  await expect(links).toHaveCount(3);
  const next = section.getByLabel("Next progression matches page");
  const jump = section.getByRole("textbox", {
    name: "Current progression matches page",
  });
  await jump.focus();
  // macOS WebKit uses Option-Tab to include buttons in keyboard navigation.
  const includeButtons = browserName === "webkit" && process.platform === "darwin";
  await page.keyboard.press(includeButtons ? "Alt+Tab" : "Tab");
  await expect(next).toBeFocused();
  for (const number of ["2", "3"]) {
    await page.keyboard.press("Enter");
    await expect(jump).toHaveValue(number);
    await expect(next).toBeFocused();
  }
  await jump.fill("2");
  await jump.press("Enter");
  await expect(jump).toHaveValue("2");
  await expect(jump).toBeFocused();
  await expect(links.first()).toHaveAccessibleName(
    "View choice for " + paths[3].target_label + " with " + paths[3].contributor_label,
  );
  const href = await links.first().getAttribute("href");
  await links.first().press("Enter");
  await expect(
    page
      .locator("[data-contribution-route]")
      .getByRole("link", { name: paths[3].target_label, exact: true }),
  ).toBeFocused();
  await page.goBack();
  await expect(links.first()).toHaveAttribute("href", href!);
  await expect(links.first()).toBeFocused();
});

test("a stale focused progression path recovers on its provider without a workspace warning", async ({
  page,
}) => {
  const params = new URLSearchParams({
    record: "feats-srd:HkbP5zbN2meRiP7w",
    view: "list",
    decision: "/system/rules/1/choices",
    contributor: "classfeatures:8dAm3ULUqaK4N5a7",
    target: "spells-srd:sUr5KCpeE6AXfvPp",
    role: "conditional_grants",
  });
  const response = page.waitForResponse(
    (r) =>
      r.url().endsWith("/api/records/progression") &&
      r.request().postDataJSON()?.read.kind === "contribution",
  );
  await page.goto("/characters/progression?" + params);
  expect((await response).status()).toBe(400);
  await expect(page.getByRole("alert")).toContainText(
    "This progression path is no longer available",
  );
  await page
    .getByRole("alert")
    .getByRole("link", { name: "Open progression without the selected path" })
    .press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: "Psi Development" }),
  ).toBeVisible();
  await expect(
    page.getByRole("link", { name: "Imaginary Weapon", exact: true }),
  ).toBeVisible();
  expect(new URL(page.url()).searchParams.has("decision")).toBe(false);
});

test("Search progression proofs preserve the displayed page on retry and hide invalidated links", async ({
  page,
}) => {
  await showMatchingSections(page);
  const filter: QueryPredicate = {
    kind: "exists",
    collection: "progression_effects",
    scope_id: "paths",
    clause_id: "choices",
    predicate: {
      kind: "in",
      field: "target",
      values: [
        "spells-srd:sUr5KCpeE6AXfvPp",
        "spells-srd:TVKNbcgTee19PXZR",
        "spells-srd:0zU8CPejjQFnhZFI",
        "spells-srd:pwzdSlJgYqN7bs2w",
      ],
    },
  };
  const release = Promise.withResolvers<void>();
  let attempts = 0;
  await page.route("**/api/records/progression", async (route) => {
    const { read } = route.request().postDataJSON();
    if (read.kind !== "search_matches") return route.continue();
    const response = await route.fetch();
    if (++attempts === 1) {
      await release.promise;
      return route.fulfill({
        response,
        status: 400,
        json: { code: "invalid_request", message: "Page unavailable." },
      });
    }
    return route.fulfill({
      response,
      status: 409,
      json: {
        code: "artifact_generation_changed",
        message: "Reference collection changed.",
        recoverable_action: "refresh_results",
      },
    });
  });
  await page.goto("/search?filter=" + encodeFilterUrl(filter));
  await page
    .getByRole("region", { name: "Search results" })
    .getByRole("link", { name: /^Psi Development\b/ })
    .click();
  const section = page.getByRole("region", { name: "Matching progression" });
  const links = section.getByRole("link", { name: /View choice/ });
  await expect(links).toHaveCount(3);
  await section.getByLabel("Next progression matches page").click();
  try {
    await expect(
      section.getByRole("status", { name: "Loading progression matches…" }),
    ).toBeVisible();
    await expect(links).toHaveCount(3);
    await expect(section.getByRole("textbox")).toHaveValue("1", { timeout: 1000 });
  } finally {
    release.resolve();
  }
  await expect(section.getByRole("alert")).toContainText("Previously loaded matches");
  await expect(links).toHaveCount(3);
  await expect(section.getByRole("textbox")).toHaveValue("1", { timeout: 1000 });
  await section.getByRole("button", { name: "Retry" }).click();
  await expect(links).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Refresh results" }).first(),
  ).toBeVisible();
});

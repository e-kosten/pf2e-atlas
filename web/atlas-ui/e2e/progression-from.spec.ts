import { expect, test, type Locator, type Page } from "@playwright/test";
import type { ProgressionView } from "../src/generated/atlas";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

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
  await expect(explore.getByRole("region", { name: "Archetype feats" })).toBeVisible();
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
  async function providers(record_key: string) {
    const response = await request.post("/api/records/progression", {
      data: {
        record_key,
        artifact_generation,
        read: { kind: "access_providers", offset: 0 },
      },
    });
    expect(response.ok()).toBeTruthy();
    const { result }: ProgressionView = await response.json();
    if (result.kind !== "access_providers")
      throw new Error("Expected access providers");
    return result.page.entries.flatMap(({ routes }) => routes);
  }

  const low = await providers("feats-srd:dF1HR6TqyMz03o6F");
  expect(low.find((route) => route.provider === fighter)).toMatchObject({
    mechanism: { kind: "class_feat" },
    printed_level: 2,
  });
  expect(low.find((route) => route.provider === basicManeuver)).toMatchObject({
    mechanism: { kind: "multiclass_feat", selector: { maximum_feat_level: 2 } },
    printed_level: 2,
  });
  const high = await providers("feats-srd:2HoDwBAmPIAoKUVF");
  expect(high.find((route) => route.provider === fighter)).toMatchObject({
    mechanism: { kind: "class_feat" },
    printed_level: 6,
  });
  expect(high.find((route) => route.provider === advancedManeuver)).toMatchObject({
    mechanism: { kind: "multiclass_feat", selector: { maximum_feat_level: null } },
    printed_level: 6,
  });
  expect(high.map(({ provider }) => provider)).not.toContain(basicManeuver);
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
    data: { slug, name: "Progression filter check" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    for (const record_ref of [
      "feats-srd:dF1HR6TqyMz03o6F",
      "feats-srd:KxaYlC50zzHysJj8",
      "feats-srd:w0nSRBNwexM5Dh0D",
    ]) {
      const added = await page.request.post(`/api/lists/${slug}/items`, {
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
    const wrestler = explore
      .getByRole("link", { name: "Wrestler Dedication", exact: true })
      .first();
    await expect(wrestler).toBeVisible();
    const origin = page.url();
    await wrestler.click();
    await expect(
      explore.getByRole("region", { name: "Archetype feats" }),
    ).toBeVisible();
    await expect(page).toHaveURL(origin);
    await page.goBack();
    await expect(wrestler).toBeFocused();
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

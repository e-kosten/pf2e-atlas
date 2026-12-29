import { expect, test, type Locator, type Page } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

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

async function addCompanion(drawer: Locator) {
  const add = drawer.getByRole("combobox", { name: "Add condition" }).first();
  await add.click();
  await add.fill("Companion prerequisite");
  await add.press("Enter");
  return drawer.getByRole("combobox", { name: "Companion type", exact: true });
}

async function choose(page: Page, control: Locator, label: string) {
  await control.click();
  await page.getByRole("option", { name: label, exact: true }).click();
}

test("Advanced uses the same field-to-value spacing for Kind and Companion", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "all_of",
    children: [
      { kind: "in", field: "kind", values: ["character_advancement"] },
      {
        kind: "exists",
        collection: "feat.companion_prerequisites",
        scope_id: "companion",
        predicate: {
          kind: "all_of",
          children: [
            { kind: "state_match", field: "category", state: "value" },
            { kind: "compare", field: "category", op: "eq", value: "pet" },
          ],
        },
      },
    ],
  });
  await page.goto("/search?filter=" + filter);
  const drawer = await openAdvanced(page);
  await expect(drawer.getByTitle("Pet", { exact: true })).toBeVisible();

  const gapBeforeControl = (control: Locator) =>
    control.evaluate((input) => {
      const row = input.closest(".rule")!;
      const field = row.querySelector(".rule-fields")!.getBoundingClientRect();
      const select = input.closest(".ant-select")!.getBoundingClientRect();
      return select.top - field.bottom;
    });
  const operatorGap = await gapBeforeControl(
    drawer.getByRole("combobox", { name: "Condition for Kind", exact: true }),
  );
  const companionGap = await gapBeforeControl(
    drawer.getByRole("combobox", { name: "Companion type", exact: true }),
  );
  expect(companionGap).toBeCloseTo(operatorGap, 0);
});

test("one companion condition switches categories and restores from its URL", async ({
  page,
}) => {
  await page.goto("/search");
  const drawer = await openAdvanced(page);
  const companion = await addCompanion(drawer);
  await expect(page).not.toHaveURL(/filter=/);

  await companion.press("ArrowDown");
  await expect(page.getByRole("option")).toHaveText([
    "Any companion requirement",
    "Animal companion",
    "Familiar",
    "Construct companion",
    "Eidolon",
    "Pet",
  ]);
  await companion.press("Enter");
  await expect(page.getByText("39 records", { exact: true })).toBeVisible();
  await choose(page, companion, "Animal companion");
  await expect(page.getByText("27 records", { exact: true })).toBeVisible();
  await choose(page, companion, "Construct companion");
  await expect(page.getByText("3 records", { exact: true })).toBeVisible();

  await page.reload();
  const restored = await openAdvanced(page);
  await expect(
    restored.getByTitle("Construct companion", { exact: true }),
  ).toBeVisible();
  await restored.getByRole("button", { name: "Close", exact: true }).click();

  const beastLord = page
    .getByRole("region", { name: "Search results" })
    .getByRole("link", { name: /^Beast Lord Dedication/ });
  await beastLord.click();
  await page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first()
    .click();
  const progression = page.locator(".record-progression__view");
  await expect(progression.locator("[data-list-section]").first()).toHaveText(
    "Prerequisites",
  );
  await expect(progression.getByText(/mature animal companion/i).first()).toBeVisible();
  await expect(
    progression.getByText(/advanced construct companion/i).first(),
  ).toBeVisible();
  const link = progression
    .getByRole("link", { name: /^an advanced construct companion/i })
    .first();
  await expect(link).toHaveAttribute("href", /progression\?requirement=/);
  const origin = page.url();
  await link.click();
  await expect(
    page
      .locator(".progression-page__subject")
      .getByRole("heading", { name: /advanced construct companion/i }),
  ).toBeVisible();
  await expect(page).toHaveURL(origin);
  await page.goBack();
  await expect(link).toBeFocused();
});

test("Saved Lists keeps all choices and filters the list membership", async ({
  page,
}) => {
  const slug = "companion-filter-" + crypto.randomUUID();
  const created = await page.request.post("/api/lists", {
    data: { slug, name: "Companion filter check" },
  });
  expect(created.ok()).toBeTruthy();
  const { list } = await created.json();
  try {
    for (const record_ref of [
      "feats-srd:DgYC8yxISZ6Dfmky",
      "feats-srd:FQzAifYHaMd9Qf1R",
    ]) {
      const added = await page.request.post(`/api/lists/${list.list_key}/items`, {
        data: { record_ref },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/lists/${slug}`);
    const drawer = await openAdvanced(page);
    const companion = await addCompanion(drawer);
    const beastLord = page.getByRole("link", { name: /^Beast Lord Dedication/ });
    const creature = page.getByRole("link", { name: /^Creature of Myth/ });
    await choose(page, companion, "Any companion requirement");
    await expect(beastLord).toBeVisible();
    await expect(creature).toBeVisible();
    await choose(page, companion, "Construct companion");
    await expect(beastLord).toBeVisible();
    await expect(creature).toHaveCount(0);
    await choose(page, companion, "Pet");
    await expect(beastLord).toHaveCount(0);
    await expect(page.getByRole("link", { name: /^Storied Companion/ })).toHaveCount(0);
    await page.reload();
    const restored = await openAdvanced(page);
    await expect(restored.getByTitle("Pet", { exact: true })).toBeVisible();
  } finally {
    await page.request.delete(`/api/lists/${list.list_key}`);
  }
});

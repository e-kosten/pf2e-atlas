import { expect, test } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

test("finds a possible Expert grant and keeps its explanation in Progression", async ({
  page,
}) => {
  const kinds = encodeFilterUrl({
    kind: "in",
    field: "kind",
    values: ["ancestry_feat"],
  });
  await page.goto("/search?filter=" + kinds);
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Advanced filters" });
  const select = (name: string) =>
    dialog.getByRole("combobox", { name, exact: true }).first();
  await select("Add condition").fill("Grants proficiency");
  await select("Add condition").press("Enter");
  await expect(dialog).not.toContainText(/Each condition matches|indexed outcomes/);
  await expect(select("Duration")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Add duration" }).press("Enter");
  await expect(select("Duration")).toBeFocused();
  await dialog.getByRole("button", { name: "Edit Proficiency values" }).press("Enter");
  await page
    .getByRole("textbox", { name: "Search proficiency choices" })
    .fill("Deception");
  await page.getByRole("button", { name: /^Proficiency: Deception/ }).click();
  await select("Granted rank").click();
  await page
    .getByRole("option", { name: /^Expert/ })
    .first()
    .click();
  await expect(page.getByText("2 records", { exact: true })).toBeVisible();
  await dialog.getByRole("button", { name: "Close", exact: true }).click();
  await page.reload();
  const results = page.getByRole("region", { name: "Search results" });
  const expert = results.getByRole("link", { name: /^Expert Longevity/ });
  await expect(results.getByRole("link", { name: /^Endless Memories/ })).toBeVisible();
  await expect(expert).toBeVisible();
  await expect(results).not.toContainText("daily preparations");
  await expert.press("Enter");
  const open = page
    .getByRole("button", { name: "Progression", exact: true })
    .or(page.getByRole("link", { name: "Open progression", exact: true }))
    .first();
  await expect(open).toBeVisible();
  const explanation = page.getByText(
    "Both benefits last until your next daily preparations.",
    { exact: false },
  );
  await expect(explanation).toHaveCount(0);
  await open.click();
  const section = page.getByRole("region", {
    name: "Benefits and changes",
    exact: true,
  });
  const deception = section.getByRole("link", {
    name: "Expert in Deception",
    exact: true,
  });
  await expect(deception).toBeVisible();
  await expect(explanation).toBeVisible();
  await expect(
    section.getByRole("link", { name: "Expert in Thievery", exact: true }),
  ).toBeVisible();
  await expect(explanation).toHaveCount(1);
  await expect(section).not.toContainText("you can also choose Thievery");
  await deception.press("Enter");
  const embedded = page.locator('.progression-page__detail[data-embedded="true"]');
  await expect(
    embedded.getByRole("heading", { name: "Expert in Deception", exact: true }),
  ).toBeFocused();
  await expect(
    embedded.getByRole("region", { name: "Available through", exact: true }),
  ).toContainText("Captivator Dedication");
  await expect(expert).toBeVisible();
});

test("navigates from a conditional sense to both permanent and temporary providers", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 814 });
  await page.goto("/characters/progression?record=feats-srd%3A8JyyB66LK0pOpnYv");
  const changes = page.getByRole("region", { name: "Benefits and changes" });
  const darkvision = changes.getByRole("link", { name: "Darkvision", exact: true });
  await expect(darkvision).toBeVisible();
  await darkvision.press("Enter");
  await expect(
    page.getByRole("heading", { level: 1, name: /^darkvision$/i }),
  ).toBeFocused();
  const ways = page.getByRole("region", { name: "Available through" });
  await expect(ways).toContainText("Acute Vision");
  await expect(ways).toContainText("Only while raging.");
  await expect(ways).toContainText("Draconic Sight");
  await expect(ways).toContainText(
    "If your ancestry already gives you low-light vision.",
  );
  await expect(page.getByText("Standard skill increase")).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Required by" })).toContainText(
    "Defy the Darkness",
  );
});

test("explains Captivator’s single choice once and preserves all four paths", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=feats-srd%3AIrxtH1BFlUOS0DnQ");
  const section = page.getByRole("region", { name: "Benefits and changes" });
  await expect(
    section.getByText("Choose Deception or Diplomacy.", { exact: false }),
  ).toHaveCount(1);
  await expect(section).toContainText("or an expert if you’re already trained in it.");
  for (const skill of ["Deception", "Diplomacy"]) {
    for (const rank of ["Expert", "Trained"]) {
      await expect(
        section.getByRole("link", { name: rank + " in " + skill, exact: true }),
      ).toBeVisible();
    }
  }
  await expect(section).not.toContainText("You can choose Deception");
});

test("lists a shared skill once with the choices and exception that grant it", async ({
  page,
}) => {
  await page.goto("/characters/progression?record=classfeatures%3AZHabYxSgYK0XbjhM");
  const section = page.getByRole("region", { name: "Benefits and changes" });
  const arcana = section.getByRole("link", { name: "Trained in Arcana", exact: true });
  await expect(arcana).toBeVisible();
  const row = section.getByRole("listitem").filter({
    has: page.getByRole("link", { name: "Trained in Arcana", exact: true }),
  });
  await expect(row).toContainText("Arcane Dragon, Barrage Dragon");
  await expect(row).toContainText("Sky Dragon (arcane)");
  await expect(row).not.toContainText("Sky Dragon (divine)");
  await expect(
    section.getByRole("listitem").filter({ hasText: "Trained in Religion" }),
  ).toContainText("Sky Dragon (divine)");
  await expect(row).toContainText(
    "Doesn’t apply if you gained this bloodline through Crossblooded Evolution.",
  );
  await arcana.press("Enter");
  const ways = page.getByRole("region", { name: "Available through" });
  await expect(
    ways
      .getByRole("listitem")
      .filter({ hasText: "Arcane Dragon, Barrage Dragon" })
      .first(),
  ).toBeVisible();
});

test("restores a negated temporary grant with its optional control visible", async ({
  page,
}) => {
  const filter = encodeFilterUrl({
    kind: "not",
    predicate: {
      kind: "exists",
      collection: "proficiency_grants",
      scope_id: "grant",
      predicate: { kind: "compare", field: "duration", op: "eq", value: "temporary" },
    },
  });
  await page.goto("/search?filter=" + filter);
  await page.getByRole("button", { name: "Advanced filters", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Advanced filters" });
  await expect(dialog).toContainText("doesn’t match");
  await expect(
    dialog.getByRole("combobox", { name: "Duration", exact: true }),
  ).toBeVisible();
  await expect(dialog).toContainText("Temporary");
  await expect(dialog.getByRole("button", { name: "Add duration" })).toHaveCount(0);
});

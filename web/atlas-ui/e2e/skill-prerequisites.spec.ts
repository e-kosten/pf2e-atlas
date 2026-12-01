import { expect, test, type Page } from "@playwright/test";
import { encodeFilterUrl } from "../src/shared/filters/filterUrl";

function search(kind: string[], dedications = false) {
  const kindFilter = { kind: "in", field: "kind", values: kind } as const;
  const filter = encodeFilterUrl(
    dedications
      ? {
          kind: "all_of",
          children: [
            kindFilter,
            {
              kind: "set_match",
              field: "traits",
              op: "includes",
              values: ["dedication"],
            },
          ],
        }
      : kindFilter,
  );
  return "/search?filter=" + encodeURIComponent(filter);
}

async function selectSkill(page: Page, skill: string, requiredRank = "Trained") {
  const trigger = page.getByRole("button", { name: "Skill prerequisite", exact: true });
  await trigger.click();
  const dialog = page.getByRole("dialog", { name: "Skill prerequisite" });
  await dialog.getByRole("combobox", { name: "Prerequisite skill" }).click();
  await page.getByRole("option", { name: skill, exact: true }).click();
  await dialog.getByRole("combobox", { name: "Required rank" }).click();
  await page.getByRole("option", { name: requiredRank, exact: true }).click();
  await dialog.getByRole("button", { name: "Apply", exact: true }).press("Enter");
  await expect(dialog).toBeHidden();
  await expect(trigger).toBeFocused();
}

test("finds both named and unrestricted skill prerequisites in List and Table", async ({
  page,
}) => {
  const { promise: hold, resolve: release } = Promise.withResolvers<void>();
  let held = false;
  await page.route("**/api/filters/editor", async (route) => {
    const filter = route.request().postDataJSON()?.filter;
    if (!held && JSON.stringify(filter)?.includes("feat.skill_prerequisites")) {
      held = true;
      await hold;
    }
    await route.continue();
  });
  try {
    await page.goto(search(["skill_feat", "class_feat"]));
    await selectSkill(page, "Acrobatics");
    await expect.poll(() => held).toBe(true);
    await expect(
      page.getByRole("button", { name: "Skill prerequisite", exact: true }),
    ).toBeFocused();
  } finally {
    release();
  }
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(
    pane.getByRole("link", { name: /^Acrobat Dedication\b/ }).first(),
  ).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ }).first()).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Remove Skill prerequisite filter" }),
  ).toContainText("Trained Acrobatics");

  await page.getByText("Table", { exact: true }).click();
  const table = pane.getByRole("table");
  await expect(
    table.getByRole("row", { name: /Acrobat Dedication/ }).first(),
  ).toContainText(/trained in Acrobatics/i);
  await expect(table.getByRole("row", { name: /Assurance/ }).first()).toContainText(
    /trained in at least one skill/i,
  );
  await page.reload();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ }).first()).toBeVisible();
  await page.getByRole("button", { name: "Remove Skill prerequisite filter" }).click();
  await expect(
    page.getByRole("button", { name: "Remove Skill prerequisite filter" }),
  ).toHaveCount(0);
});

test("combines a skill alternative and the Dedication trait in Character Advancement", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto(search(["character_advancement"], true));
  const filter = page.getByRole("button", { name: "Skill prerequisite", exact: true });
  if (!(await filter.isVisible()))
    await page.getByRole("button", { name: /^Filters/ }).click();
  await selectSkill(page, "Nature");
  const pane = page.getByRole("region", { name: "Search results" });
  await expect(
    pane.getByRole("link", { name: /^Cavalier Dedication\b/ }),
  ).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toHaveCount(0);
});

test("uses inclusive required-rank bounds in Advanced filters", async ({ page }) => {
  await page.goto(search(["skill_feat", "class_feat"]));
  await selectSkill(page, "Acrobatics", "Expert");
  await page.getByRole("button", { name: "Advanced filters" }).click();
  const comparison = page.getByRole("combobox", {
    name: "Condition for Required rank",
  });
  const pane = page.getByRole("region", { name: "Search results" });
  await comparison.click();
  await page.getByRole("option", { name: "at least", exact: true }).click();
  await expect(pane.getByRole("link", { name: /^Kip Up\b/ })).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toHaveCount(0);

  await comparison.click();
  await page.getByRole("option", { name: "at most", exact: true }).click();
  await expect(pane.getByRole("link", { name: /^Assurance\b/ })).toBeVisible();
  await expect(pane.getByRole("link", { name: /^Kip Up\b/ })).toHaveCount(0);
});

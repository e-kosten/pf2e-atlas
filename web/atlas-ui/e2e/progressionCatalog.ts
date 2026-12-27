import { expect, type Page } from "@playwright/test";
import type { ProgressionSubjectRequest } from "../src/generated/atlas";

export const catalogOptions = (page: Page) =>
  page.getByRole("region", { name: "Options", exact: true });

export function catalogOffer(page: Page, name: string | RegExp) {
  return page
    .getByRole("region", { name: "Choices", exact: true })
    .getByRole("link", { name, exact: true });
}

export async function openCatalog(page: Page, name: string | RegExp) {
  const offer = catalogOffer(page, name);
  await expect(offer).toHaveAttribute("href", /[?&]pool=/);
  await offer.click();
  const members = catalogOptions(page);
  await expect(
    members.getByRole("heading", { name: "Options", exact: true }),
  ).toBeFocused();
  return members;
}

export function levelPicker(page: Page) {
  return catalogOptions(page).getByRole("combobox", {
    name: "Feat level",
    exact: true,
  });
}

export async function selectFeatLevel(page: Page, level: number | "any") {
  await requestFeatLevel(page, level);
  const options = catalogOptions(page);
  const exact = options.getByRole("radio", { name: "At level", exact: true });
  const value = options.locator("[data-progression-input=level]");
  if (await exact.count()) {
    await expect(exact).toBeChecked();
    await expect(
      value
        .getByText(level === "any" ? "Any" : String(level), { exact: true })
        .filter({ visible: true })
        .first(),
    ).toBeVisible();
  } else {
    await expect(
      value
        .getByText(level === "any" ? "Any level" : "At level " + level, { exact: true })
        .filter({ visible: true })
        .first(),
    ).toBeVisible();
  }
}

export async function requestFeatLevel(page: Page, level: number | "any") {
  await levelPicker(page).click();
  await page
    .getByRole("option", {
      name: level === "any" ? "Any level" : "At level " + level,
      exact: true,
    })
    .click();
}

export async function holdLevelEdit(page: Page, level: number) {
  const pending = Promise.withResolvers<void>();
  const resume = Promise.withResolvers<void>();
  await page.route("**/api/progression/subject", async (route) => {
    const { read }: ProgressionSubjectRequest = route.request().postDataJSON();
    if (
      read.kind === "path_context" &&
      read.edit?.input === "level" &&
      read.edit.value === "exact:" + level
    ) {
      pending.resolve();
      await resume.promise;
    }
    await route.continue().catch(() => {});
  });
  return { pending: pending.promise, release: resume.resolve };
}

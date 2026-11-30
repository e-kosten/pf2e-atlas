import { expect, test } from "@playwright/test";

const triarchs = "/families/creatures/kasesh-triarchs";
const wights = "/families/creatures/smokesight-wights";
const life = "vaultlines-bestiary:oxG6lUvCTbOZw3eB";
const death = "vaultlines-bestiary:dXZgWKqeOITEB4L2";
const balance = "vaultlines-bestiary:aSklrL75r03WPttz";
const hunter = "pfs-season-4-bestiary:pomHkkLGJxTvpAyA";
const eliteHunter = "pfs-season-4-bestiary:UDodAGDnGkGwYsMi";

for (const layout of ["desktop", "phone"] as const) {
  test.describe(layout, () => {
    test.use({
      viewport:
        layout === "phone"
          ? { width: 390, height: 844 }
          : { width: 1440, height: 1000 },
      hasTouch: layout === "phone",
      isMobile: layout === "phone",
    });

    test("Kasesh Triarchs are individually readable peers", async ({ page }, info) => {
      await page.goto(`/records/${life}`);
      await expect(
        page.getByRole("heading", { name: "Life", exact: true }),
      ).toBeVisible();
      await page.getByRole("button", { name: "Explore related records" }).click();
      const explore = page.getByRole("region", { name: "Explore record" });
      await expect(explore.getByRole("tab", { name: "Similar" })).toBeVisible();
      await expect(explore.getByRole("tab", { name: "Versions" })).toHaveCount(0);
      await page.getByRole("button", { name: "Read document" }).click();
      await page.getByRole("link", { name: "Kasesh Triarchs", exact: true }).click();
      await expect(page).toHaveURL(new RegExp(`${triarchs}$`));
      await expect(page.getByRole("heading", { name: "Family members" })).toBeVisible();
      await expect(page.locator("[data-record-key]")).toHaveCount(3);
      for (const key of [life, death, balance]) {
        await expect(page.locator(`[data-record-key="${key}"]`)).toHaveAttribute(
          "href",
          `/records/${key}`,
        );
      }
      await page.screenshot({ path: info.outputPath("kasesh-triarchs.png") });
      await page.locator(`[data-record-key="${death}"]`).click();
      const drawer = page.getByRole("dialog").filter({
        has: page.getByRole("button", { name: "Close reference preview" }),
      });
      await expect(drawer.getByRole("heading", { name: /^Death\b/ })).toBeVisible();
      await expect(
        drawer.getByRole("link", { name: "Kasesh Triarchs", exact: true }),
      ).toHaveAttribute("href", triarchs);
    });

    test("Smokesight Wight versions compare within one role", async ({
      page,
    }, info) => {
      await page.goto(wights);
      await expect(
        page.getByRole("heading", { name: "Smokesight Wights", exact: true }),
      ).toBeVisible();
      await expect(page.locator("[data-record-key]")).toHaveCount(12);
      for (const role of [
        "Hunter",
        "Stalker",
        "Prowler",
        "Captain",
        "Deadeye",
        "Commander",
      ]) {
        const group = page.locator("section.record-family__group").filter({
          has: page.getByRole("heading", { name: role, exact: true }),
        });
        await expect(group.getByRole("link")).toHaveCount(2);
      }
      await page.screenshot({
        path: info.outputPath("smokesight-wights.png"),
        fullPage: true,
      });
      await page.goto(`/records/${hunter}`);
      await page.getByRole("button", { name: "Explore related records" }).click();
      const explore = page.getByRole("region", { name: "Explore record" });
      await explore.getByRole("tab", { name: "Versions", exact: true }).click();
      const versions = explore.getByRole("tabpanel", { name: "Versions" });
      await expect(
        versions.getByRole("link", { name: /^Elite Smokesight Hunter Wight/ }),
      ).toHaveAttribute("href", `/records/${eliteHunter}`);
      await expect(versions.getByRole("link", { name: /Captain|Deadeye/ })).toHaveCount(
        0,
      );
      await versions.getByRole("button", { name: "Compare", exact: true }).click();
      const comparison = page.getByRole("dialog", { name: "Variant comparison" });
      await expect(
        comparison.getByRole("heading", {
          name: "Smokesight Hunter Wight",
          exact: true,
        }),
      ).toBeVisible();
      await expect(
        comparison.getByRole("heading", {
          name: "Elite Smokesight Hunter Wight",
          exact: true,
        }),
      ).toBeVisible();
      await page.screenshot({
        path: info.outputPath("smokesight-hunter-comparison.png"),
      });
    });
  });
}

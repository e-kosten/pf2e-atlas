import { expect, test } from "./fixtures";
import { activate, creatureFilter, sentinel, showSearchFilters } from "./reading";
import { renderedContrast } from "../renderedContrast";
import { atlasPalettes } from "../../src/shared/theme/themeDefinitions";

function rgb(hex: string) {
  return (
    "rgb(" +
    hex
      .slice(1)
      .match(/../g)!
      .map((part) => parseInt(part, 16))
      .join(", ") +
    ")"
  );
}

test("primary and destructive actions keep separate ink and safe focus through a live theme change", async ({
  page,
}, info) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/lists");
  const opener = page.getByRole("button", { name: "New list", exact: true });
  await activate(opener, info);
  const dialog = page.getByRole("dialog", { name: "New list", exact: true });
  const name = dialog.getByRole("textbox", { name: /Name$/ });
  await name.fill("Retained appearance draft");
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await expect(page.locator("html")).toHaveAttribute("data-theme", scheme);
    await expect(name).toHaveValue("Retained appearance draft");
    const check = async (verb: string, pair: typeof atlasPalettes.light.action) => {
      const button = dialog.getByRole("button", { name: verb, exact: true });
      await expect(button).toHaveCSS("background-color", rgb(pair.fill));
      await expect(button).toHaveCSS("color", rgb(pair.text));
      expect(await renderedContrast(button)).toBeGreaterThanOrEqual(4.5);
      expect(await renderedContrast(button, "edge")).toBeGreaterThanOrEqual(3);
      if (info.project.use.hasTouch) return;
      await button.hover();
      await expect(button).toHaveCSS("background-color", rgb(pair.hover));
      expect(await renderedContrast(button)).toBeGreaterThanOrEqual(4.5);
      await page.mouse.down();
      try {
        await expect(button).toHaveCSS("background-color", rgb(pair.pressed));
        expect(await renderedContrast(button)).toBeGreaterThanOrEqual(4.5);
        expect(await renderedContrast(button, "edge")).toBeGreaterThanOrEqual(3);
      } finally {
        // A discard prompt makes the draft fields inert. Release outside the button.
        await page.mouse.move(0, 0);
        await page.mouse.up();
      }
    };
    await check("Create list", atlasPalettes[scheme].action);
    await page.keyboard.press("Escape");
    const keep = dialog.getByRole("button", { name: "Keep editing" });
    await expect(keep).toBeFocused();
    await check("Discard", atlasPalettes[scheme].destructive);
    if (scheme === "light") await activate(keep, info);
    else
      await activate(
        dialog.getByRole("button", { name: "Discard", exact: true }),
        info,
      );
  }
  await expect(opener).toBeFocused();
});

test("an applied filter stays distinct from a neutral peer", async ({ page }, info) => {
  await page.goto("/search?filter=" + creatureFilter);
  await showSearchFilters(page, info);
  const kind = page.getByRole("button", { name: "Edit Kind filter", exact: true });
  const rarity = page
    .locator(".common-choice-trigger")
    .filter({ hasText: "Rarity" })
    .first();
  await expect(kind).toHaveAccessibleDescription(/Filter applied/);
  if (!info.project.use.hasTouch) await rarity.hover();
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await expect(page.locator("html")).toHaveAttribute("data-theme", scheme);
    await expect(kind).toHaveCSS(
      "background-color",
      rgb(atlasPalettes[scheme].selection.background),
    );
    expect(await renderedContrast(kind)).toBeGreaterThanOrEqual(4.5);
    expect(await renderedContrast(kind, "edge")).toBeGreaterThanOrEqual(3);
    await expect(rarity).not.toHaveCSS(
      "background-color",
      rgb(atlasPalettes[scheme].selection.background),
    );
    expect(await renderedContrast(rarity)).toBeGreaterThanOrEqual(4.5);
  }
});

test("only the current route has a marker and dropdown selection survives hover and keyboard focus", async ({
  page,
}, info) => {
  test.skip(!!info.project.use.hasTouch, "Desktop horizontal navigation");
  await page.goto("/characters/progression");
  const trigger = page.getByRole("button", { name: "Characters", exact: true });
  const peer = page.getByRole("menuitem", { name: "Lists", exact: true });
  const row = page.getByRole("menuitem", { name: "Progression", exact: true });
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await expect(page.locator("html")).toHaveAttribute("data-theme", scheme);
    await peer.hover();
    await expect(page.locator(".topbar__current")).toHaveCount(1);
    expect(
      await trigger.evaluate(
        (el) => getComputedStyle(el, "::before").borderBottomWidth,
      ),
    ).toBe("2px");
    expect(await peer.evaluate((el) => getComputedStyle(el, "::after").display)).toBe(
      "none",
    );
    await trigger.press("Enter");
    await page.mouse.move(0, 0);
    const link = row.getByRole("link");
    await expect(row).toHaveCSS("box-shadow", /inset/);
    expect(await renderedContrast(link)).toBeGreaterThanOrEqual(4.5);
    await row.hover();
    await expect(row).toHaveCSS(
      "background-color",
      rgb(atlasPalettes[scheme].selection.hover),
    );
    expect(await renderedContrast(link)).toBeGreaterThanOrEqual(4.5);
    await page.keyboard.press("End");
    await expect(link).toBeFocused();
    await expect(row).toHaveCSS("outline-style", "solid");
    expect(await renderedContrast(row, "ring")).toBeGreaterThanOrEqual(3);
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
  }
});

test("a selected Search result has one surface through hover", async ({
  page,
}, info) => {
  test.skip(
    !!info.project.use.hasTouch,
    "Pointer hover with the reader beside the results",
  );
  await page.goto(`/search/records/${sentinel}?filter=${creatureFilter}`);
  const row = page.locator(".reference-result--selected").first();
  const title = row.locator(".reference-result__title strong");
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    const palette = atlasPalettes[scheme];
    await page.mouse.move(0, 0);
    await expect(row).toHaveCSS("background-color", rgb(palette.selection.background));
    await title.hover();
    await expect(row).toHaveCSS("background-color", rgb(palette.selection.hover));
    await expect(row).toHaveCSS(
      "border-inline-start-color",
      rgb(palette.selection.border),
    );
    await expect(title).toHaveCSS("color", rgb(palette.text));
    await expect(row.locator(".reference-result__summary")).toHaveCSS(
      "background-color",
      "rgba(0, 0, 0, 0)",
    );
    expect(await renderedContrast(title)).toBeGreaterThanOrEqual(7);
    expect(
      await renderedContrast(row.locator(".reference-result__metadata")),
    ).toBeGreaterThanOrEqual(4.5);
  }
});

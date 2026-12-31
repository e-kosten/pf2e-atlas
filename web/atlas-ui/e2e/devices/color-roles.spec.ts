import { addEncounterPc } from "../encounterPc";
import { expect, test } from "./fixtures";
import { activate, creatureFilter, sentinel, showSearchFilters } from "./reading";
import {
  cssRgb as rgb,
  expectRaisedSegment,
  renderedContrast,
} from "../renderedContrast";
import { atlasPalettes } from "../../src/shared/theme/themeDefinitions";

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
      const fill = await button.evaluate(
        (node) => getComputedStyle(node).backgroundColor,
      );
      if (info.project.use.hasTouch) return fill;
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
      return fill;
    };
    const primary = await check("Create list", atlasPalettes[scheme].action);
    await page.keyboard.press("Escape");
    const keep = dialog.getByRole("button", { name: "Keep editing" });
    await expect(keep).toBeFocused();
    const destructive = await check("Discard", atlasPalettes[scheme].destructive);
    expect(destructive).not.toBe(primary);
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
    await expect(row).toHaveCSS("outline-color", rgb(atlasPalettes[scheme].focus));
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

test("a reader shares neutral chips and marks just the linked name", async ({
  page,
}) => {
  await page.goto(`/search/records/${sentinel}?filter=${creatureFilter}`);
  const header = page.locator(".record-reference__header").first();
  const linked = header.locator(".record-trait-badge:has(a)").first();
  const plain = header.locator(".record-trait-badge:not(:has(a))").first();
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    const palette = atlasPalettes[scheme];
    const title = header.getByRole("heading").first();
    await expect(title).toHaveCSS("font-family", /Lora/);
    await expect(title).toHaveCSS("color", rgb(palette.title.text));
    for (const chip of [linked, plain]) {
      await expect(chip).toHaveCSS("background-color", rgb(palette.trait.background));
      await expect(chip).toHaveCSS("border-top-color", rgb(palette.trait.border));
      await expect(chip).toHaveCSS("text-decoration-line", "none");
      expect(await renderedContrast(chip)).toBeGreaterThanOrEqual(7);
    }
    const link = linked.getByRole("link");
    await expect(link).toHaveCSS("text-decoration-line", "underline");
    await expect(link).toHaveCSS("text-decoration-color", rgb(palette.linkDecoration));
    await expect(link).toHaveCSS("color", rgb(palette.trait.text));
  }
});

test("appearance selection keeps its raised edge on hover and keyboard changes", async ({
  page,
}, info) => {
  await page.goto("/lists");
  await activate(page.getByRole("button", { name: "Theme", exact: true }), info);
  const system = page.getByRole("radio", { name: "System", exact: true });
  const light = page.getByRole("radio", { name: "Light", exact: true });
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    if (!info.project.use.hasTouch)
      await light.locator("xpath=ancestor::label").hover();
    await expect(system).toBeChecked();
    const { segment } = atlasPalettes[scheme];
    await expectRaisedSegment(system, segment);
  }
  if (!info.project.use.hasTouch) {
    await system.focus();
    await system.press("ArrowRight");
    await expect(light).toBeChecked();
    await expect(light).toBeFocused();
    await expect(light.locator("xpath=ancestor::label")).toHaveCSS(
      "outline-style",
      "solid",
    );
    await light.press("ArrowLeft");
    await expect(system).toBeChecked();
    await expectRaisedSegment(system, atlasPalettes.dark.segment);

    await page.emulateMedia({ forcedColors: "active" });
    const group = page.locator(".atlas-segmented").filter({ has: system });
    const selected = system.locator("xpath=ancestor::label");
    await expect(system).toBeFocused();
    await expect(selected).toHaveCSS("outline-offset", "-2px");
    await expect(group).toHaveCSS("outline-style", "solid");
    await expect(group).toHaveCSS("outline-width", "2px");
    await system.blur();
    await expect(group).toHaveCSS("outline-style", "none");
    await expect(system).toBeChecked();
    await expect(selected).toHaveCSS("outline-style", "solid");
  }
});

test("HP keeps an edge at both extremes and solid bonus points beside the current fill", async ({
  page,
}, info) => {
  const created = await page.request.post("/api/encounters", {
    data: { name: `Meter ${info.project.name} ${Date.now()}` },
  });
  expect(created.ok()).toBeTruthy();
  const { encounter } = await created.json();
  const path = `/api/encounters/${encounter.encounter_key}`;
  try {
    for (const [name, hp] of [
      ["Full", 48],
      ["Half", 24],
      ["Empty", 0],
    ] as const) {
      const added = await addEncounterPc(page, path, {
        data: { display_name: name, max_hp: 48, current_hp: hp },
      });
      expect(added.ok()).toBeTruthy();
    }
    await page.goto(`/encounters/${encounter.slug}`);
    for (const [name, current] of [
      ["Full", 48],
      ["Empty", 0],
      ["Half", 24],
    ] as const) {
      await activate(page.getByRole("button", { name, exact: true }), info);
      const meter = page.locator(".encounter-hp-meter").first();
      await expect(meter).toHaveAccessibleName(`HP remaining: ${current}/48`);
      if (current === 24) {
        await activate(
          page.getByRole("button", { name: "Add temp HP", exact: true }),
          info,
        );
        const input = page.getByRole("textbox", { name: "Temporary HP", exact: true });
        await input.fill("1");
        await input.press("Enter");
        await expect(meter).toHaveAccessibleName("HP remaining: 24/48 +1");
      }
      for (const scheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme: scheme });
        const { hp, surface } = atlasPalettes[scheme];
        await expect
          .poll(() => meter.evaluate((el) => getComputedStyle(el).boxShadow))
          .toContain(rgb(hp.edge));
        await expect(meter).toHaveCSS("height", "10px");
        if (current === 24) {
          const temp = meter.locator(".encounter-hp-meter__temporary");
          await expect(temp).toHaveCSS("background-color", rgb(hp.temporary));
          await expect(temp).toHaveCSS("background-image", "none");
          const bonus = (await temp.boundingBox())!;
          const currentFill = (await meter
            .locator(".encounter-hp-meter__current")
            .boundingBox())!;
          expect(bonus.width).toBeGreaterThan(0);
          expect(bonus.x).toBeCloseTo(currentFill.x + currentFill.width, 0);
          await expect
            .poll(() => temp.evaluate((el) => getComputedStyle(el).boxShadow))
            .toContain(rgb(surface));
          await expect(meter.locator(".encounter-hp-meter__current")).toHaveCSS(
            "background-color",
            rgb(hp.wounded),
          );
        }
      }
      const back = page.getByRole("button", { name: "Back to roster", exact: true });
      if (await back.isVisible()) await activate(back, info);
    }
  } finally {
    await page.request.delete(path);
  }
});

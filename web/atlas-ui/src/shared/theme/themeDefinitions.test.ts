import { theme as antTheme } from "antd";
// @ts-expect-error Vitest runs in Node; the product build intentionally omits Node types.
import { readFileSync } from "node:fs";
import {
  antDesignTheme,
  applyAtlasDocumentTheme,
  atlasPopoverStyles,
  atlasButtonClassNames,
  atlasRadioStyles,
  atlasCssVariables,
} from "./atlasTheme";
import {
  atlasPalettes,
  darkNeutralRamp,
  resolveAtlasPalette,
} from "./themeDefinitions";

function luminance(hex: string) {
  const channels = hex
    .slice(1)
    .match(/../g)!
    .map((part) => {
      const value = parseInt(part, 16) / 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
  return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
}

function contrast(foreground: string, background: string) {
  const values = [luminance(foreground), luminance(background)].sort((a, b) => b - a);
  return (values[0] + 0.05) / (values[1] + 0.05);
}

describe("shared control contrast", () => {
  for (const scheme of ["light", "dark"] as const) {
    it(`${scheme} keeps destructive confirmation labels readable in every enabled state`, () => {
      const { destructive, action } = resolveAtlasPalette(scheme);
      for (const [fill, ordinaryFill] of [
        [destructive.fill, action.fill],
        [destructive.hover, action.hover],
        [destructive.pressed, action.pressed],
      ]) {
        expect(contrast(action.text, ordinaryFill)).toBeGreaterThanOrEqual(4.5);
        expect(fill).not.toBe(ordinaryFill);
        expect(contrast(destructive.text, fill)).toBeGreaterThanOrEqual(4.5);
      }
    });

    it(`${scheme} separates action, current, neutral and keyboard states`, () => {
      const p = resolveAtlasPalette(scheme);
      for (const bg of [
        p.surface,
        p.elevated,
        p.subtle,
        p.background,
        p.menu.background,
        p.selection.background,
        p.hover,
      ]) {
        for (const ink of [
          p.action.border,
          p.destructive.border,
          p.selection.border,
          p.focus,
          p.inspected,
        ]) {
          expect(contrast(ink, bg), ink + " on " + bg).toBeGreaterThanOrEqual(3);
        }
        expect(contrast(p.text, bg)).toBeGreaterThanOrEqual(7);
      }
      for (const bg of [p.surface, p.elevated, p.subtle, p.background]) {
        expect(contrast(p.border, bg)).toBeGreaterThanOrEqual(3);
        expect(contrast(p.hint, bg)).toBeGreaterThanOrEqual(4.5);
      }
      expect(contrast(p.resource.text, p.resource.fill)).toBeGreaterThanOrEqual(4.5);
      expect(p.hover).not.toBe(p.selection.background);
      expect(p.focus).not.toBe(p.status.success.text);
      expect(p.focus).not.toBe(p.selection.border);
      expect(antDesignTheme(scheme).components?.Dropdown?.colorPrimary).toBe(p.text);
    });

    it(`${scheme} keeps selected radio, quiet button, tab and segmented ink readable`, () => {
      const palette = resolveAtlasPalette(scheme);
      const config = antDesignTheme(scheme);
      const radio = config.components!.Radio!;
      const styles = atlasRadioStyles(scheme);
      if (typeof styles !== "function")
        throw new Error("Radio uses a semantic styles function");
      const selected = styles({ props: { checked: true } });
      const ink = String(selected?.label?.color);
      for (const background of [
        radio.buttonCheckedBg,
        radio.buttonSolidCheckedBg,
        radio.buttonSolidCheckedHoverBg,
        radio.buttonSolidCheckedActiveBg,
      ]) {
        expect(contrast(ink, String(background))).toBeGreaterThanOrEqual(4.5);
      }
      expect(styles({ props: { checked: true, disabled: true } })).toEqual({});
      const button = config.components!.Button!;
      expect(
        contrast(String(button.defaultHoverColor), String(button.defaultHoverBg)),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(String(button.defaultActiveColor), String(button.defaultActiveBg)),
      ).toBeGreaterThanOrEqual(4.5);
      for (const background of [
        palette.selection.background,
        palette.selection.hover,
      ]) {
        expect(contrast(palette.selection.text, background)).toBeGreaterThanOrEqual(
          4.5,
        );
      }
      for (const surface of [palette.surface, palette.elevated, palette.background]) {
        expect(
          contrast(String(config.components!.Tabs!.itemSelectedColor), surface),
        ).toBeGreaterThanOrEqual(4.5);
        expect(
          contrast(String(config.components!.Tabs!.itemActiveColor), surface),
        ).toBeGreaterThanOrEqual(4.5);
        expect(contrast(palette.link, surface)).toBeGreaterThanOrEqual(4.5);
      }
      const segmented = config.components!.Segmented!;
      expect(
        contrast(String(segmented.itemSelectedColor), String(segmented.itemSelectedBg)),
      ).toBeGreaterThanOrEqual(4.5);
    });
  }
  it("keeps solid label metrics when disabled and limits quiet styles to enabled controls", () => {
    if (typeof atlasButtonClassNames !== "function")
      throw new Error("Button uses a semantic class function");
    expect(
      atlasButtonClassNames({ props: { color: "primary", variant: "solid" } }),
    ).toEqual({ root: "atlas-primary-action" });
    expect(
      atlasButtonClassNames({
        props: { color: "primary", variant: "solid", disabled: true },
      }),
    ).toEqual({ root: "atlas-primary-action" });
    expect(
      atlasButtonClassNames({
        props: { color: "primary", variant: "outlined", disabled: true },
      }),
    ).toEqual({});
    expect(
      atlasButtonClassNames({ props: { color: "primary", variant: "outlined" } })?.root,
    ).toContain("atlas-accent-control--outlined");
    expect(
      atlasButtonClassNames({ props: { color: "danger", variant: "solid" } })?.root,
    ).toBe("atlas-destructive-confirm");
  });
});

describe("Atlas product palette", () => {
  for (const scheme of ["light", "dark"] as const) {
    it(`${scheme} keeps text, rarity, and HP roles distinguishable`, () => {
      const palette = atlasPalettes[scheme];
      for (const surface of [palette.background, palette.surface, palette.elevated]) {
        expect(contrast(palette.text, surface)).toBeGreaterThanOrEqual(7);
        expect(contrast(palette.muted, surface)).toBeGreaterThanOrEqual(4.5);
      }
      expect(contrast(palette.action.text, palette.action.fill)).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(
        contrast(palette.selection.text, palette.selection.background),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(palette.shell.text, palette.shell.background),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(palette.brand.text, palette.shell.background),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(palette.tooltip.text, palette.tooltip.background),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(palette.navigation.activeText, palette.navigation.activeBackground),
      ).toBeGreaterThanOrEqual(4.5);
      expect(
        contrast(palette.navigation.hoverText, palette.navigation.hoverBackground),
      ).toBeGreaterThanOrEqual(4.5);
      for (const badge of Object.values(palette.rarity)) {
        expect(contrast(badge.text, badge.background)).toBeGreaterThanOrEqual(4.5);
      }
      expect(Object.keys(palette.rarity)).toEqual([
        "common",
        "uncommon",
        "rare",
        "unique",
      ]);
      for (const fill of [
        palette.hp.healthy,
        palette.hp.wounded,
        palette.hp.critical,
        palette.hp.temporary,
      ]) {
        expect(contrast(fill, palette.hp.missing)).toBeGreaterThanOrEqual(3);
      }
    });

    it(`${scheme} keeps shared treatments legible across their actual surfaces`, () => {
      const p = atlasPalettes[scheme];
      const readable = (ink: string, bg: string, target = 4.5) =>
        expect(contrast(ink, bg), ink + " on " + bg).toBeGreaterThanOrEqual(target);
      expect(p.link).toBe(p.text);
      readable(p.trait.text, p.trait.background, 7);
      readable(p.linkDecoration, p.trait.background, 3);
      readable(p.control.glyph, p.control.accent);
      for (const panel of [
        p.surface,
        p.elevated,
        p.background,
        p.subtle,
        p.selection.background,
      ]) {
        readable(p.title.text, panel);
        readable(p.hint, panel);
        readable(p.hp.edge, panel, 3);
        readable(p.xp.edge, panel, 3);
        readable(p.linkDecoration, panel, 3);
        for (const badge of Object.values(p.rarity)) readable(badge.border, panel, 3);
      }
      for (const badge of [
        ...Object.values(p.status),
        ...Object.values(p.filter),
        ...Object.values(p.rarity),
      ]) {
        readable(badge.text, badge.background);
        readable(badge.border, badge.background, 3);
      }
      expect(Object.values(p.rarity.unique)).not.toContain(p.hp.temporary);
      for (const fill of [p.hp.healthy, p.hp.wounded, p.hp.critical, p.hp.temporary])
        readable(fill, p.surface, 3);
      for (const fill of [p.xp.low, p.xp.moderate, p.xp.high]) {
        readable(fill, p.xp.track, 3);
        readable(fill, p.surface, 3);
      }
      readable(p.xp.edge, p.xp.track, 3);
      const segment = p.segment;
      readable(segment.text, segment.track);
      readable(segment.selectedText, segment.selected);
      readable(p.text, segment.hover);
      readable(p.text, segment.pressed);
      readable(segment.edge, segment.track, 3);
      readable(segment.edge, segment.selected, 3);
      const config = antDesignTheme(scheme);
      expect(config.components?.Tooltip?.colorTextLightSolid).toBe(p.tooltip.text);
    });

    it(`${scheme} passes accepted anchors through Ant and CSS tokens`, () => {
      const palette = atlasPalettes[scheme];
      const config = antDesignTheme(scheme);
      const tokens = antTheme.getDesignToken(config);
      const variables = atlasCssVariables(scheme);

      expect(antDesignTheme(scheme)).toBe(config);
      expect(variables["--focus" as keyof typeof variables]).toBe(palette.focus);
      expect(tokens.controlOutline).toBe(palette.focus);
      expect(tokens.colorPrimaryBorder).toBe(palette.focus);
      expect(tokens.colorPrimary.toLowerCase()).toBe(
        palette.control.accent.toLowerCase(),
      );
      expect(tokens.colorBgLayout.toLowerCase()).toBe(palette.background.toLowerCase());
      expect(tokens.colorBgContainer.toLowerCase()).toBe(palette.surface.toLowerCase());
      expect(tokens.colorText.toLowerCase()).toBe(palette.text.toLowerCase());
      expect(tokens.colorTextDescription.toLowerCase()).toBe(
        palette.muted.toLowerCase(),
      );
      expect(tokens.colorPrimaryBg.toLowerCase()).toBe(
        palette.selection.background.toLowerCase(),
      );
      expect(tokens.colorLink.toLowerCase()).toBe(palette.link.toLowerCase());
      expect(variables["--hp-temp" as keyof typeof variables]).toBe(
        palette.hp.temporary,
      );
      expect(variables["--rarity-common-text" as keyof typeof variables]).toBe(
        palette.rarity.common.text,
      );
      expect(variables["--rarity-rare-text" as keyof typeof variables]).toBe(
        palette.rarity.rare.text,
      );
      expect(variables["--rarity-unique-text" as keyof typeof variables]).toBe(
        palette.rarity.unique.text,
      );
      expect(variables["--filter-include-text" as keyof typeof variables]).toBe(
        palette.filter.include.text,
      );
      expect(variables["--filter-exclude-text" as keyof typeof variables]).toBe(
        palette.filter.exclude.text,
      );
      expect(variables["--selection-text" as keyof typeof variables]).toBe(
        palette.selection.text,
      );
      expect(variables["--context-bar-bg" as keyof typeof variables]).toBe(
        palette.contextBar,
      );
      expect(variables["--brand-text" as keyof typeof variables]).toBe(
        palette.brand.text,
      );
      expect(variables["--brand-mark-ring" as keyof typeof variables]).toBe(
        palette.brand.mark.ring,
      );
      expect(variables["--brand-mark-die-face-9" as keyof typeof variables]).toBe(
        palette.brand.mark.dieFaces[9],
      );
      expect(tokens.colorBgSpotlight.toLowerCase()).toBe(
        palette.tooltip.background.toLowerCase(),
      );
      expect(tokens.colorTextLightSolid.toLowerCase()).toBe(
        palette.control.glyph.toLowerCase(),
      );
      expect(config.components?.Menu).toMatchObject({
        itemColor: palette.shell.text,
        itemSelectedColor: palette.navigation.activeText,
        itemSelectedBg: palette.navigation.activeBackground,
        itemHoverColor: palette.navigation.hoverText,
        itemHoverBg: palette.navigation.hoverBackground,
        darkItemSelectedColor: palette.navigation.activeText,
        darkItemColor: palette.shell.text,
        darkItemSelectedBg: palette.navigation.activeBackground,
        darkItemHoverColor: palette.navigation.hoverText,
        darkItemHoverBg: palette.navigation.hoverBackground,
      });
      expect(config.components?.Tabs).toMatchObject({
        inkBarColor: palette.navigation.activeText,
        itemActiveColor: palette.navigation.pressedText,
        itemHoverColor: palette.navigation.hoverText,
        itemSelectedColor: palette.navigation.activeText,
      });
      expect(config.components?.Segmented).toMatchObject({
        trackBg: palette.segment.track,
        itemColor: palette.segment.text,
        itemHoverBg: palette.segment.hover,
        itemActiveBg: palette.segment.pressed,
        itemSelectedBg: palette.segment.selected,
        itemSelectedColor: palette.segment.selectedText,
        boxShadowTertiary: expect.stringContaining(palette.segment.edge),
      });
      expect(config.components?.Table?.headerBg).toBe(palette.surface);
      expect(atlasPopoverStyles(scheme).root.filter).toContain(palette.border);
      expect(atlasPopoverStyles(scheme).root.filter).toContain(palette.shadow);
      expect(atlasPopoverStyles(scheme).container.boxShadow).toBe("none");
    });
  }

  it.each(["light", "dark"] as const)(
    "%s makes comparison reference text readable and visibly quieter than selected content",
    (scheme) => {
      const variables = atlasCssVariables(scheme);
      const p = atlasPalettes[scheme];
      expect(variables).toMatchObject({
        "--comparison-reference-text": p.comparison.prose,
        "--comparison-reference-badge-text": p.comparison.badge,
      });
      const referenceContrast = contrast(p.comparison.prose, p.surface);
      expect(referenceContrast).toBeGreaterThanOrEqual(4.5);
      expect(referenceContrast).toBeLessThanOrEqual(5);
      expect(contrast(p.text, p.surface)).toBeGreaterThan(referenceContrast * 2);
      expect(contrast(p.comparison.badge, p.trait.background)).toBeGreaterThanOrEqual(
        4.5,
      );
      const channels = (hex: string) =>
        hex
          .slice(1)
          .match(/../g)!
          .map((part) => parseInt(part, 16));
      const mixedHex = (match: RegExpMatchArray) => {
        const foreground = channels(match[1]);
        const background = channels(match[3]);
        const weight = Number(match[2]) / 100;
        return (
          "#" +
          foreground
            .map((value, index) =>
              Math.round(value * weight + background[index] * (1 - weight))
                .toString(16)
                .padStart(2, "0"),
            )
            .join("")
        );
      };
      const selectedMix = String(
        variables["--comparison-selected-bg" as keyof typeof variables],
      ).match(/color-mix\(in srgb, (#[a-f0-9]+) (\d+)%, (#[a-f0-9]+)\)/i)!;
      expect(selectedMix).not.toBeNull();
      expect(contrast(p.text, mixedHex(selectedMix))).toBeGreaterThanOrEqual(7);
    },
  );

  it("maps one ordered ink ramp through every dark structural role", () => {
    const ramp = darkNeutralRamp;
    const palette = resolveAtlasPalette("dark");
    const config = antDesignTheme("dark");
    const tokens = antTheme.getDesignToken(config);
    const variables = atlasCssVariables("dark");
    const orderedColors = [
      ramp.shell,
      ramp.background,
      ramp.surface,
      ramp.elevated,
      ramp.subtle,
      ramp.separator,
      ramp.border,
    ];

    expect(antDesignTheme("dark")).toBe(config);
    orderedColors.slice(1).forEach((color, index) => {
      expect(luminance(color)).toBeGreaterThan(luminance(orderedColors[index]));
    });
    expect(palette).toMatchObject({
      background: ramp.background,
      surface: ramp.surface,
      elevated: ramp.elevated,
      subtle: ramp.subtle,
      separator: ramp.separator,
      border: ramp.border,
      contextBar: ramp.surface,
      shell: { background: ramp.shell, border: ramp.separator },
      tooltip: { background: ramp.shell },
    });
    expect(tokens.colorBgLayout.toLowerCase()).toBe(ramp.background.toLowerCase());
    expect(tokens.colorBgContainer.toLowerCase()).toBe(ramp.surface.toLowerCase());
    expect(tokens.colorFillAlter.toLowerCase()).toBe(ramp.subtle.toLowerCase());
    expect(variables["--panel-subtle" as keyof typeof variables]).toBe(
      tokens.colorFillAlter,
    );
    for (const surface of [
      ramp.shell,
      ramp.background,
      ramp.surface,
      ramp.elevated,
      ramp.subtle,
    ]) {
      expect(contrast(palette.text, surface)).toBeGreaterThanOrEqual(7);
      expect(contrast(palette.muted, surface)).toBeGreaterThanOrEqual(4.5);
    }
    expect(contrast(palette.action.fill, ramp.surface)).toBeGreaterThanOrEqual(3);
    expect(contrast(palette.selection.border, ramp.surface)).toBeGreaterThanOrEqual(3);
    expect(contrast(ramp.border, ramp.surface)).toBeGreaterThanOrEqual(3);
  });

  it("keeps the quiet dark rarity boundaries visible on the default surface", () => {
    const palette = atlasPalettes.dark;

    for (const role of ["common", "unique"] as const) {
      expect(
        contrast(palette.rarity[role].border, palette.surface),
      ).toBeGreaterThanOrEqual(3);
    }
  });

  it("projects the bright dark text palette through shared text roles", () => {
    const palette = resolveAtlasPalette("dark");
    const config = antDesignTheme("dark");
    const tokens = antTheme.getDesignToken(config);
    const variables = atlasCssVariables("dark");

    expect(palette.selection.text).toBe(palette.text);
    expect(palette.shell.text).toBe(palette.text);
    expect(tokens.colorText).toBe(palette.text);
    expect(tokens.colorTextDescription).toBe(palette.muted);
    expect(variables["--text" as keyof typeof variables]).toBe(palette.text);
    expect(variables["--muted" as keyof typeof variables]).toBe(palette.muted);
    expect(variables["--shell-text" as keyof typeof variables]).toBe(palette.text);
    expect(variables["--selection-text" as keyof typeof variables]).toBe(
      palette.selection.text,
    );
    expect(resolveAtlasPalette("dark")).toBe(atlasPalettes.dark);
  });

  it("keeps the pre-React light fallback aligned with runtime variables", () => {
    const themeFallbackCss = readFileSync("src/styles/theme.css", "utf8") as string;
    const root = themeFallbackCss.match(/:root\s*\{([\s\S]*?)\}/)?.[1];
    expect(root).toBeDefined();
    const fallback = Object.fromEntries(
      Array.from(root!.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/g), (match) => [
        match[1],
        normalizeCssValue(match[2]),
      ]),
    );

    const variables = atlasCssVariables("light");
    expect(Object.keys(fallback).sort()).toEqual(
      [...Object.keys(variables), "--document-measure"].sort(),
    );
    for (const [name, value] of Object.entries(variables)) {
      expect(fallback[name], name).toBe(normalizeCssValue(String(value)));
    }
  });

  it.each(["light", "dark"] as const)(
    "applies %s appearance to the document and favicon",
    (scheme) => {
      const favicon = document.createElement("link");
      favicon.dataset.atlasFavicon = "";
      favicon.rel = "icon";
      document.head.append(favicon);

      applyAtlasDocumentTheme(document, scheme);

      expect(document.documentElement.dataset.theme).toBe(scheme);
      expect(document.documentElement.style.colorScheme).toBe(scheme);
      expect(document.documentElement.style.getPropertyValue("--wordmark-font")).toBe(
        '"Lora Variable", Lora, Georgia, serif',
      );
      expect(favicon.getAttribute("href")).toBe(`/favicon-${scheme}.svg`);

      favicon.remove();
    },
  );
});

function normalizeCssValue(value: string) {
  return value.trim().replace(/\s+/g, " ").toLowerCase();
}

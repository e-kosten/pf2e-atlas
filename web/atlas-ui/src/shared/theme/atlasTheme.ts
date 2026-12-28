import type { ButtonProps, GlobalToken, RadioProps, ThemeConfig } from "antd";
import { theme as antTheme } from "antd";
import type { CSSProperties } from "react";
import {
  resolveAtlasPalette,
  type AtlasPalette,
  type ResolvedColorScheme,
} from "./themeDefinitions";

export type ColorSchemePreference = "system" | "light" | "dark";
export type { ResolvedColorScheme } from "./themeDefinitions";

export const COLOR_SCHEME_STORAGE_KEY = "atlas-ui-color-scheme";

export const atlasTheme = {
  radius: { sm: 4, md: 6, lg: 8, pill: 999 },
  controlHeight: 34,
  density: { panelGap: 16, panelPadding: 16 },
};

const FONT_FAMILY =
  'Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
const WORDMARK_FONT_FAMILY = '"Lora Variable", Lora, Georgia, serif';

/** Semantic hooks keep quiet controls readable without changing solid action fills. */
export const atlasButtonClassNames: NonNullable<ButtonProps["classNames"]> = ({
  props,
}) => {
  // Keep the label metrics stable when a pending action becomes disabled.
  if (props.variant === "solid") {
    if (props.color === "danger") return { root: "atlas-destructive-confirm" };
    if (props.color === "primary") return { root: "atlas-primary-action" };
  }
  if (props.disabled) return {};
  if (props.color === "danger") return { root: "atlas-quiet-danger" };
  if (props.color !== "primary") return {};
  return {
    root: [
      "atlas-accent-control",
      props.variant === "outlined" || props.variant === "dashed"
        ? "atlas-accent-control--outlined"
        : props.variant === "filled"
          ? "atlas-accent-control--filled"
          : props.variant === "link"
            ? "atlas-accent-control--link"
            : "atlas-accent-control--text",
    ].join(" "),
  };
};

export function atlasRadioStyles(
  scheme: ResolvedColorScheme,
): NonNullable<RadioProps["styles"]> {
  const palette = resolveAtlasPalette(scheme);
  // Radio reuses primary for both glyph fills and button ink. Style the public
  // label slot so readable button text does not alter the ordinary radio glyph.
  return ({ props }) =>
    props.disabled
      ? {}
      : {
          label: { color: props.checked ? palette.selection.text : palette.text },
          root: props.checked ? { borderColor: palette.selection.border } : {},
        };
}

export function atlasCssVariables(scheme: ResolvedColorScheme): CSSProperties {
  const palette = resolveAtlasPalette(scheme);
  const token = antTheme.getDesignToken(antDesignTheme(scheme));
  return {
    "--theme-font": FONT_FAMILY,
    "--font-size-small": `${token.fontSizeSM}px`,
    "--wordmark-font": WORDMARK_FONT_FAMILY,
    "--title-font": WORDMARK_FONT_FAMILY,
    "--title-text": palette.title.text,
    "--title-rule": palette.title.rule,
    "--link-decoration": palette.linkDecoration,
    "--trait-bg": palette.trait.background,
    "--trait-border": palette.trait.border,
    "--trait-text": palette.trait.text,
    "--segment-selected": palette.segment.selected,
    "--segment-edge": palette.segment.edge,
    "--control-accent": palette.control.accent,
    "--hp-edge": palette.hp.edge,
    "--xp-track": palette.xp.track,
    "--xp-edge": palette.xp.edge,
    "--xp-low": palette.xp.low,
    "--xp-moderate": palette.xp.moderate,
    "--xp-high": palette.xp.high,
    "--dice-outline": palette.dice.outline,
    "--dice-shade": palette.dice.shade,
    "--pressed": palette.pressed,
    "--danger-bg": palette.status.error.background,
    "--heading-color": palette.text,
    "--record-kind-text": palette.recordKind.text,
    "--record-kind-bg": palette.recordKind.background,
    "--record-kind-border": palette.recordKind.border,
    "--context-bar-bg": palette.contextBar,
    "--shell-bg": palette.shell.background,
    "--shell-text": palette.shell.text,
    "--shell-border": palette.shell.border,
    "--shell-nav-hover-text": palette.navigation.hoverText,
    "--shell-nav-selected-text": palette.navigation.activeText,
    "--shell-nav-hover-bg": palette.navigation.hoverBackground,
    "--brand-text": palette.brand.text,
    "--brand-mark-ring": palette.brand.mark.ring,
    "--brand-mark-cardinal": palette.brand.mark.cardinal,
    "--brand-mark-shade": palette.brand.mark.shade,
    "--brand-mark-outline": palette.brand.mark.outline,
    "--brand-mark-die-rim": palette.brand.mark.dieRim,
    "--brand-mark-die-field": palette.brand.mark.dieField,
    ...Object.fromEntries(
      palette.brand.mark.dieFaces.map((color, index) => [
        `--brand-mark-die-face-${index}`,
        color,
      ]),
    ),
    "--filter-include-text": palette.filter.include.text,
    "--filter-include-bg": palette.filter.include.background,
    "--filter-include-border": palette.filter.include.border,
    "--filter-exclude-text": palette.filter.exclude.text,
    "--filter-exclude-bg": palette.filter.exclude.background,
    "--filter-exclude-border": palette.filter.exclude.border,
    ...Object.fromEntries(
      Object.entries(palette.rarity).flatMap(([rarity, colors]) => [
        [`--rarity-${rarity}-text`, colors.text],
        [`--rarity-${rarity}-bg`, colors.background],
        [`--rarity-${rarity}-border`, colors.border],
      ]),
    ),
    "--bg": token.colorBgLayout,
    "--panel": token.colorBgContainer,
    "--panel-subtle": token.colorFillAlter,
    "--panel-elevated": token.colorBgElevated,
    "--text": token.colorText,
    "--muted": token.colorTextDescription,
    // Comparison reference text stays readable but clearly recedes from selected prose.
    "--comparison-reference-text": palette.comparison.prose,
    // Badge ink needs more contrast against its neutral pill background.
    "--comparison-reference-badge-text": palette.comparison.badge,
    "--comparison-selected-bg": `color-mix(in srgb, ${token.controlItemBgActive} 35%, ${token.colorBgContainer})`,
    "--text-dimmed": palette.muted,
    "--line": token.colorBorderSecondary,
    "--split": token.colorSplit,
    "--action-fill": palette.action.fill,
    "--action-hover": palette.action.hover,
    "--action-pressed": palette.action.pressed,
    "--action-text": palette.action.text,
    "--action-border": palette.action.border,
    "--resource-fill": palette.resource.fill,
    "--resource-text": palette.resource.text,
    "--focus": palette.focus,
    "--hover": palette.hover,
    "--field-border": palette.border,
    "--inspected": palette.inspected,
    "--menu-edge": palette.menu.edge,
    "--destructive-border": palette.destructive.border,
    "--destructive-fill": palette.destructive.fill,
    "--destructive-hover": palette.destructive.hover,
    "--destructive-pressed": palette.destructive.pressed,
    "--destructive-text": palette.destructive.text,
    "--link": token.colorLink,
    "--selection-bg": token.colorPrimaryBg,
    "--selection-text": palette.selection.text,
    "--selection-hover-bg": token.colorPrimaryBgHover,
    "--selection-border": palette.selection.border,
    "--warning": token.colorWarningText,
    "--danger": token.colorErrorText,
    "--shadow": token.boxShadowSecondary,
    "--overlay-backdrop": token.colorBgMask,
    "--hp-current": palette.hp.healthy,
    "--hp-bloodied": palette.hp.wounded,
    "--hp-critical": palette.hp.critical,
    "--hp-current-text": palette.status.success.text,
    "--hp-bloodied-text": palette.status.warning.text,
    "--hp-critical-text": palette.status.error.text,
    "--hp-temp": palette.hp.temporary,
    "--hp-missing": palette.hp.missing,
    "--radius-sm": `${atlasTheme.radius.sm}px`,
    "--radius-md": `${atlasTheme.radius.md}px`,
    "--radius-lg": `${atlasTheme.radius.lg}px`,
    "--radius-pill": `${atlasTheme.radius.pill}px`,
    "--space-micro": `${token.paddingXXS}px`,
    "--space-control": `${token.paddingXS}px`,
    "--space-group": `${token.padding}px`,
    "--space-section": `${token.paddingLG}px`,
    "--control-height": `${atlasTheme.controlHeight}px`,
    "--panel-gap": `${atlasTheme.density.panelGap}px`,
    "--panel-padding": `${atlasTheme.density.panelPadding}px`,
  } as CSSProperties;
}

export function applyAtlasDocumentTheme(
  document: Document,
  scheme: ResolvedColorScheme,
) {
  document.documentElement.dataset.theme = scheme;
  document.documentElement.style.colorScheme = scheme;
  Object.entries(atlasCssVariables(scheme)).forEach(([property, value]) => {
    document.documentElement.style.setProperty(property, String(value));
  });
  document
    .querySelector<HTMLLinkElement>("link[data-atlas-favicon]")
    ?.setAttribute("href", `/favicon-${scheme}.svg`);
}

export function antDesignTheme(scheme: ResolvedColorScheme): ThemeConfig {
  return scheme === "light" ? lightThemeConfig : darkThemeConfig;
}

export function atlasPopoverStyles(scheme: ResolvedColorScheme): {
  root: CSSProperties;
  container: CSSProperties;
} {
  const palette = resolveAtlasPalette(scheme);
  return {
    root: {
      filter: `drop-shadow(0 0 1px ${palette.border}) drop-shadow(0 12px 28px ${palette.shadow})`,
    },
    container: { boxShadow: "none" },
  };
}

function statusTokens(palette: AtlasPalette): Partial<GlobalToken> {
  return Object.fromEntries(
    Object.entries(palette.status).flatMap(([role, colors]) => {
      const name = `color${role[0].toUpperCase()}${role.slice(1)}`;
      return [
        [name, colors.text],
        [`${name}Hover`, colors.text],
        [`${name}Active`, colors.text],
        [`${name}Text`, colors.text],
        [`${name}TextHover`, colors.text],
        [`${name}TextActive`, colors.text],
        [`${name}Bg`, colors.background],
        [`${name}BgHover`, colors.background],
        [`${name}Border`, colors.border],
        [`${name}BorderHover`, colors.border],
      ];
    }),
  ) as Partial<GlobalToken>;
}

function themeConfig(scheme: ResolvedColorScheme, palette: AtlasPalette): ThemeConfig {
  const statuses = statusTokens(palette);
  return {
    algorithm: (seed, map) => ({
      ...(scheme === "dark" ? antTheme.darkAlgorithm : antTheme.defaultAlgorithm)(
        seed,
        map,
      ),
      // Dark derivation otherwise re-tones the authored accent.
      colorPrimary: palette.control.accent,
      colorLink: palette.link,
      colorLinkHover: palette.link,
      colorLinkActive: palette.link,
      ...statuses,
    }),
    token: {
      ...statuses,
      borderRadius: atlasTheme.radius.md,
      controlHeight: atlasTheme.controlHeight,
      fontFamily: FONT_FAMILY,
      colorPrimary: palette.control.accent,
      colorPrimaryHover: palette.control.accent,
      colorPrimaryActive: palette.control.accent,
      colorPrimaryText: palette.selection.text,
      colorPrimaryTextHover: palette.selection.text,
      colorPrimaryTextActive: palette.selection.text,
      colorPrimaryBg: palette.selection.background,
      colorPrimaryBgHover: palette.selection.hover,
      colorPrimaryBorder: palette.focus,
      lineWidthFocus: 2,
      colorPrimaryBorderHover: palette.selection.border,
      colorLink: palette.link,
      colorLinkHover: palette.link,
      colorLinkActive: palette.link,
      controlOutline: palette.focus,
      colorBgBase: palette.surface,
      colorBgLayout: palette.background,
      colorBgContainer: palette.surface,
      colorBgElevated: palette.elevated,
      colorFillAlter: palette.subtle,
      colorBgTextHover: palette.hover,
      colorBgTextActive: palette.pressed,
      controlItemBgHover: palette.hover,
      colorTextBase: palette.text,
      colorText: palette.text,
      colorTextSecondary: palette.muted,
      colorTextDescription: palette.muted,
      colorTextPlaceholder: palette.hint,
      colorTextTertiary: palette.muted,
      colorTextQuaternary: palette.muted,
      colorTextDisabled: palette.muted,
      colorBgContainerDisabled: palette.subtle,
      colorBorder: palette.border,
      colorBorderSecondary: palette.separator,
      colorSplit: palette.separator,
      colorTextLightSolid: palette.control.glyph,
      colorBgSolid: palette.shell.background,
      colorBgSolidHover: palette.navigation.hoverBackground,
      colorBgSolidActive: palette.shell.background,
      colorBgSpotlight: palette.tooltip.background,
      colorBgMask: palette.backdrop,
      controlItemBgActive: palette.selection.background,
      controlItemBgActiveHover: palette.selection.hover,
      boxShadow: `0 8px 24px ${palette.shadow}`,
      boxShadowSecondary: `0 6px 18px ${palette.shadow}`,
    },
    components: {
      Dropdown: {
        colorPrimary: palette.text,
        colorBgElevated: palette.menu.background,
        controlItemBgHover: palette.hover,
      },
      Menu: {
        horizontalItemHoverColor: palette.navigation.hoverText,
        horizontalItemSelectedColor: palette.navigation.activeText,
        horizontalItemSelectedBg: palette.navigation.activeBackground,
        itemBg: palette.shell.background,
        itemColor: palette.shell.text,
        itemSelectedColor: palette.navigation.activeText,
        itemSelectedBg: palette.navigation.activeBackground,
        itemHoverColor: palette.navigation.hoverText,
        itemHoverBg: palette.navigation.hoverBackground,
        darkItemBg: palette.shell.background,
        darkItemColor: palette.shell.text,
        darkItemSelectedColor: palette.navigation.activeText,
        darkItemSelectedBg: palette.navigation.activeBackground,
        darkItemHoverColor: palette.navigation.hoverText,
        darkItemHoverBg: palette.navigation.hoverBackground,
      },
      Button: {
        primaryColor: palette.action.text,
        primaryShadow: "none",
        dangerShadow: "none",
        defaultShadow: "none",
        dangerColor: palette.destructive.text,
        borderRadius: atlasTheme.radius.md,
        controlHeight: atlasTheme.controlHeight,
        defaultHoverColor: palette.text,
        defaultHoverBg: palette.hover,
        defaultHoverBorderColor: palette.border,
        defaultActiveColor: palette.text,
        defaultActiveBg: palette.pressed,
        defaultActiveBorderColor: palette.border,
      },
      Tooltip: { colorTextLightSolid: palette.tooltip.text },
      Checkbox: { colorWhite: palette.control.glyph },
      Radio: {
        colorWhite: palette.control.glyph,
        buttonCheckedBg: palette.selection.background,
        buttonSolidCheckedBg: palette.selection.background,
        buttonSolidCheckedColor: palette.selection.text,
        buttonSolidCheckedHoverBg: palette.selection.hover,
        buttonSolidCheckedActiveBg: palette.selection.hover,
      },
      Switch: {
        colorTextLightSolid: palette.control.glyph,
        handleBg: palette.control.glyph,
      },
      Segmented: {
        trackBg: palette.segment.track,
        itemColor: palette.segment.text,
        itemHoverBg: palette.segment.hover,
        itemHoverColor: palette.text,
        itemActiveBg: palette.segment.pressed,
        itemSelectedBg: palette.segment.selected,
        itemSelectedColor: palette.segment.selectedText,
        boxShadowTertiary: `inset 0 0 0 1px ${palette.segment.edge}, 0 1px 2px ${palette.shadow}`,
      },
      Input: {
        activeBorderColor: palette.focus,
        activeShadow: "none",
        borderRadius: atlasTheme.radius.md,
        controlHeight: atlasTheme.controlHeight,
      },
      InputNumber: {
        activeBorderColor: palette.focus,
        activeShadow: "none",
        borderRadius: atlasTheme.radius.md,
        controlHeight: atlasTheme.controlHeight,
      },
      Select: {
        activeBorderColor: palette.focus,
        activeOutlineColor: "transparent",
        optionSelectedColor: palette.text,
        optionSelectedBg: palette.selection.background,
        optionActiveBg: palette.hover,
        borderRadius: atlasTheme.radius.md,
        controlHeight: atlasTheme.controlHeight,
      },
      Tabs: {
        inkBarColor: palette.navigation.activeText,
        itemActiveColor: palette.navigation.pressedText,
        itemHoverColor: palette.navigation.hoverText,
        itemSelectedColor: palette.navigation.activeText,
      },
      Table: {
        borderColor: palette.separator,
        headerBg: palette.surface,
        headerColor: palette.text,
        headerSplitColor: palette.separator,
        headerSortActiveBg: palette.selection.background,
        headerSortHoverBg: palette.selection.hover,
        rowHoverBg: palette.hover,
        rowSelectedBg: palette.selection.background,
        rowSelectedHoverBg: palette.selection.hover,
      },
      Tag: { borderRadiusSM: atlasTheme.radius.pill },
    },
  };
}

// Stable objects prevent appearance changes from remounting document readers.
const lightThemeConfig = themeConfig("light", resolveAtlasPalette("light"));
const darkThemeConfig = themeConfig("dark", resolveAtlasPalette("dark"));

function controlDefaults(scheme: ResolvedColorScheme) {
  return {
    theme: antDesignTheme(scheme),
    segmented: { className: "atlas-segmented" },
    button: { classNames: atlasButtonClassNames },
    radio: { styles: atlasRadioStyles(scheme) },
    dropdown: { classNames: { menu: "atlas-menu", item: "atlas-menu-item" } },
    popover: { styles: atlasPopoverStyles(scheme) },
    select: {
      classNames: {
        popup: { root: "atlas-select-popup", listItem: "atlas-select-option" },
      },
    },
  };
}

export const atlasControlDefaults = {
  light: controlDefaults("light"),
  dark: controlDefaults("dark"),
};

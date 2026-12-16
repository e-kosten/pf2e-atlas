export type ResolvedColorScheme = "light" | "dark";
export type StatusRole = "success" | "warning" | "error" | "info";
export type RarityRole = "common" | "uncommon" | "rare" | "unique";

const darkTextPalette = { text: "#F7F1E7", muted: "#B8AFA1" } as const;

export interface BadgeColors {
  text: string;
  background: string;
  border: string;
}

export interface DarkNeutralRamp {
  shell: string;
  background: string;
  surface: string;
  elevated: string;
  subtle: string;
  separator: string;
  border: string;
}

export interface BrandMarkColors {
  ring: string;
  cardinal: string;
  shade: string;
  outline: string;
  dieRim: string;
  dieField: string;
  dieFaces: readonly [
    string,
    string,
    string,
    string,
    string,
    string,
    string,
    string,
    string,
    string,
  ];
}

export const darkNeutralRamp = {
  shell: "#090908",
  background: "#0E0D0C",
  surface: "#151311",
  elevated: "#1B1815",
  subtle: "#221D19",
  separator: "#342C25",
  border: "#897967",
} as const satisfies DarkNeutralRamp;

interface ActionColors {
  fill: string;
  hover: string;
  pressed: string;
  text: string;
  border: string;
}

export interface AtlasPalette {
  action: ActionColors;
  destructive: ActionColors;
  resource: { fill: string; text: string };
  hover: string;
  pressed: string;
  focus: string;
  inspected: string;
  hint: string;
  menu: { background: string; edge: string };
  link: string;
  background: string;
  surface: string;
  elevated: string;
  subtle: string;
  text: string;
  muted: string;
  border: string;
  separator: string;
  selection: {
    background: string;
    text: string;
    hover: string;
    border: string;
  };
  contextBar: string;
  shell: BadgeColors;
  brand: {
    text: string;
    mark: BrandMarkColors;
  };
  tooltip: {
    background: string;
    text: string;
  };
  navigation: {
    activeText: string;
    hoverText: string;
    pressedText: string;
    activeBackground: string;
    hoverBackground: string;
  };
  recordKind: BadgeColors;
  filter: {
    include: BadgeColors;
    exclude: BadgeColors;
  };
  rarity: Record<RarityRole, BadgeColors>;
  status: Record<StatusRole, BadgeColors>;
  hp: {
    healthy: string;
    wounded: string;
    critical: string;
    temporary: string;
    missing: string;
  };
  backdrop: string;
  shadow: string;
}

// One product identity, expressed as parchment in daylight and a warmer table
// palette in low light. Semantic roles remain stable between appearances.
export const atlasPalettes: Record<ResolvedColorScheme, AtlasPalette> = {
  light: {
    action: {
      fill: "#CBA65F",
      hover: "#D9B773",
      pressed: "#B9904C",
      text: "#292621",
      border: "#876428",
    },
    destructive: {
      fill: "#8C333A",
      hover: "#9D4349",
      pressed: "#74272E",
      text: "#FFFFFF",
      border: "#74272E",
    },
    resource: { fill: "#765319", text: "#FFFCF4" },
    hover: "#EBE7DF",
    pressed: "#E4DCCF",
    focus: "#185A83",
    inspected: "#716B62",
    hint: "#6D6459",
    menu: { background: "#FFFDF8", edge: "#D8CEBF" },
    link: "#346C63",
    background: "#F6EFE3",
    surface: "#FFFCF4",
    elevated: "#FFFDF8",
    subtle: "#EFE4D4",
    text: "#292621",
    muted: "#685F54",
    border: "#937E68",
    separator: "#D6C6AD",
    selection: {
      background: "#F5EBD5",
      text: "#765319",
      hover: "#EEE0C2",
      border: "#765319",
    },
    contextBar: "#FFFCF4",
    shell: { background: "#F6EFE3", text: "#292621", border: "#D6C6AD" },
    brand: {
      text: "#8C333A",
      mark: {
        ring: "#8C333A",
        cardinal: "#FFFCF4",
        shade: "#D6C6AD",
        outline: "#74272E",
        dieRim: "#8C333A",
        dieField: "#F6EFE3",
        dieFaces: [
          "#F6EFE3",
          "#F3EBDD",
          "#F5EDE1",
          "#F4ECDF",
          "#F2E9DB",
          "#DDD0BD",
          "#F1E8D9",
          "#D5C6B1",
          "#F3EADC",
          "#DACCB9",
        ],
      },
    },
    tooltip: { background: "#292621", text: "#FFFFFF" },
    navigation: {
      activeText: "#765319",
      hoverText: "#292621",
      pressedText: "#765319",
      activeBackground: "#F6EFE3",
      hoverBackground: "#EBE7DF",
    },
    recordKind: { text: "#2D625A", background: "#EEF4F0", border: "#9EB8B1" },
    filter: {
      include: { text: "#2D625A", background: "#EEF4F0", border: "#9EB8B1" },
      exclude: { text: "#8C2934", background: "#F6E2E3", border: "#C87A80" },
    },
    rarity: {
      common: { text: "#5D554B", background: "#F1E9DC", border: "#C3B096" },
      uncommon: { text: "#78451F", background: "#F5E2D0", border: "#C98B5C" },
      rare: { text: "#7D2730", background: "#F4DDDE", border: "#C67A80" },
      unique: { text: "#63377D", background: "#ECE0F2", border: "#A987BD" },
    },
    status: {
      success: { text: "#2E6B32", background: "#E7F2E5", border: "#80AA7D" },
      warning: { text: "#855000", background: "#F7E8CF", border: "#D4A55B" },
      error: { text: "#8C2934", background: "#F6E2E3", border: "#C87A80" },
      info: { text: "#315F78", background: "#E2EEF3", border: "#7EA4B6" },
    },
    hp: {
      healthy: "#2E7D32",
      wounded: "#C46A00",
      critical: "#B12A37",
      temporary: "#74877D",
      missing: "#F0E8DC",
    },
    backdrop: "rgba(41, 38, 33, 0.5)",
    shadow: "rgba(72, 52, 33, 0.18)",
  },
  dark: {
    action: {
      fill: "#D6BA86",
      hover: "#E4CC9E",
      pressed: "#C3A56E",
      text: "#1B1815",
      border: "#D6BA86",
    },
    destructive: {
      fill: "#AD4D3B",
      hover: "#B35844",
      pressed: "#963B2F",
      text: "#FFF8EF",
      border: "#EE9A89",
    },
    resource: { fill: "#D6BA86", text: "#1B1815" },
    hover: "#2B2926",
    pressed: "#3F3A33",
    focus: "#93CFEE",
    inspected: "#ACA59B",
    hint: darkTextPalette.muted,
    menu: { background: "#24211E", edge: "#594F44" },
    link: "#D6BA86",
    background: darkNeutralRamp.background,
    surface: darkNeutralRamp.surface,
    elevated: darkNeutralRamp.elevated,
    subtle: darkNeutralRamp.subtle,
    text: darkTextPalette.text,
    muted: darkTextPalette.muted,
    border: darkNeutralRamp.border,
    separator: darkNeutralRamp.separator,
    selection: {
      background: "#302A20",
      text: "#D6BA86",
      hover: "#413727",
      border: "#D6BA86",
    },
    contextBar: darkNeutralRamp.surface,
    shell: {
      background: darkNeutralRamp.shell,
      text: darkTextPalette.text,
      border: darkNeutralRamp.separator,
    },
    brand: {
      text: "#D6BA86",
      mark: {
        ring: "#D6BA86",
        cardinal: "#F3E9D7",
        shade: "#D6BA86",
        outline: "#C4B6A1",
        dieRim: "#7F2F24",
        dieField: "#E4D9C6",
        dieFaces: [
          "#E4D9C6",
          "#DFD3C0",
          "#E3D7C4",
          "#E1D5C2",
          "#DCD1BD",
          "#8F8576",
          "#D7CBB7",
          "#807567",
          "#DBCFBB",
          "#8B8072",
        ],
      },
    },
    tooltip: { background: darkNeutralRamp.shell, text: "#FFF8EF" },
    navigation: {
      activeText: "#D6BA86",
      hoverText: darkTextPalette.text,
      pressedText: "#D6BA86",
      activeBackground: darkNeutralRamp.shell,
      hoverBackground: "#2B2926",
    },
    recordKind: { text: "#A8C7B0", background: "#29312B", border: "#5C7662" },
    filter: {
      include: { text: "#A8C7B0", background: "#29312B", border: "#5C7662" },
      exclude: { text: "#EE9A89", background: "#422622", border: "#B95540" },
    },
    rarity: {
      common: { text: "#C4B6A1", background: "#302E2A", border: "#756858" },
      uncommon: { text: "#E1B27A", background: "#3D2E21", border: "#865722" },
      rare: { text: "#E8A093", background: "#422622", border: "#B55D49" },
      unique: { text: "#D2AFE8", background: "#35283D", border: "#845DA0" },
    },
    status: {
      success: { text: "#A8C99F", background: "#273126", border: "#668F59" },
      warning: { text: "#E4B66D", background: "#3B2E1E", border: "#C98224" },
      error: { text: "#EE9A89", background: "#422622", border: "#B95540" },
      info: { text: "#9FC3D5", background: "#24343C", border: "#5D879A" },
    },
    hp: {
      healthy: "#668F59",
      wounded: "#C98224",
      critical: "#D8583F",
      temporary: "#A39784",
      missing: "#38342F",
    },
    backdrop: "rgba(0, 0, 0, 0.72)",
    shadow: "rgba(0, 0, 0, 0.5)",
  },
};

export function resolveAtlasPalette(scheme: ResolvedColorScheme): AtlasPalette {
  return atlasPalettes[scheme];
}

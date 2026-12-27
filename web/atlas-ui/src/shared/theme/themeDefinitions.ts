export type ResolvedColorScheme = "light" | "dark";
export type StatusRole = "success" | "warning" | "error" | "info";
export type RarityRole = "common" | "uncommon" | "rare" | "unique";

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

// Ordered from light to dark. Keep stops private so features depend on intent.
const neutral = [
  "#FFFDF7",
  "#FAF5EA",
  "#EFE5D4",
  "#DACBB4",
  "#C1B39E",
  "#958674",
  "#7C6B57",
  "#615345",
  "#463B32",
  "#332B25",
  "#28211D",
  "#1D1916",
  "#12100E",
  "#0A0908",
] as const;
const brass = [
  "#E7CF9F",
  "#D6BA86",
  "#CBA65F",
  "#B78D48",
  "#866124",
  "#654513",
] as const;
const wax = [
  "#F7E0D8",
  "#DB997A",
  "#B0412C",
  "#9D3023",
  "#771D19",
  "#581816",
  "#432019",
] as const;

function dieFaces(
  light: string,
  mid: string,
  shade: string,
): BrandMarkColors["dieFaces"] {
  return [light, light, light, light, light, shade, mid, shade, light, mid];
}

function alpha(stop: string, opacity: number) {
  const rgb = [1, 3, 5].map((i) => Number.parseInt(stop.slice(i, i + 2), 16));
  return `rgba(${rgb.join(", ")}, ${opacity})`;
}

// Keep the six percent hover layer opaque, including on sticky table cells.
function selectedHover(ink: string, tint: string) {
  const channels = [1, 3, 5].map((i) =>
    Math.round(
      Number.parseInt(ink.slice(i, i + 2), 16) * 0.06 +
        Number.parseInt(tint.slice(i, i + 2), 16) * 0.94,
    ),
  );
  return `#${channels.map((n) => n.toString(16).padStart(2, "0")).join("")}`;
}

export const darkNeutralRamp = {
  shell: neutral[13],
  background: neutral[12],
  surface: neutral[11],
  elevated: neutral[10],
  subtle: neutral[9],
  separator: neutral[8],
  border: neutral[5],
} as const satisfies DarkNeutralRamp;

interface ActionColors {
  fill: string;
  hover: string;
  pressed: string;
  text: string;
  border: string;
}

export interface AtlasPalette {
  title: { text: string; rule: string };
  linkDecoration: string;
  control: { accent: string; glyph: string };
  trait: BadgeColors;
  comparison: { prose: string; badge: string };
  segment: {
    track: string;
    text: string;
    hover: string;
    pressed: string;
    selected: string;
    selectedText: string;
    edge: string;
  };
  dice: { outline: string; shade: string };
  xp: { low: string; moderate: string; high: string; track: string; edge: string };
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
    edge: string;
    healthy: string;
    wounded: string;
    critical: string;
    temporary: string;
    missing: string;
  };
  backdrop: string;
  shadow: string;
}

const lightAccents = {
  sage: { text: "#385C36", background: "#E9EFDE", border: "#537649" },
  plum: { text: "#63377D", background: "#ECE0F2", border: "#855F97" },
  teal: { text: "#345C65", background: "#E5EEEB", border: "#4E7078" },
} as const;
const darkAccents = {
  sage: { text: "#B6CD9F", background: "#273126", border: "#82AA73" },
  plum: { text: "#D2AFE8", background: "#35283D", border: "#A17EBE" },
  teal: { text: "#A3C9CD", background: "#233235", border: "#7CAEB7" },
  critical: "#EB7059",
} as const;

export const atlasPalettes: Record<ResolvedColorScheme, AtlasPalette> = {
  light: {
    action: {
      fill: brass[2],
      hover: brass[1],
      pressed: brass[3],
      text: neutral[10],
      border: brass[4],
    },
    destructive: {
      fill: wax[4],
      hover: wax[3],
      pressed: wax[5],
      text: neutral[0],
      border: wax[5],
    },
    resource: { fill: brass[5], text: neutral[0] },
    hover: neutral[2],
    pressed: neutral[3],
    focus: lightAccents.sage.text,
    inspected: neutral[6],
    hint: neutral[7],
    menu: { background: neutral[0], edge: neutral[6] },
    link: neutral[10],
    background: neutral[2],
    surface: neutral[1],
    elevated: neutral[0],
    subtle: neutral[2],
    text: neutral[10],
    muted: neutral[7],
    border: neutral[6],
    separator: neutral[3],
    selection: {
      background: wax[0],
      text: neutral[10],
      hover: selectedHover(neutral[10], wax[0]),
      border: wax[4],
    },
    contextBar: neutral[1],
    shell: { background: neutral[2], text: neutral[10], border: neutral[3] },
    brand: {
      text: wax[4],
      mark: {
        ring: wax[4],
        cardinal: neutral[0],
        shade: neutral[3],
        outline: wax[5],
        dieRim: wax[4],
        dieField: neutral[2],
        dieFaces: dieFaces(neutral[1], neutral[2], neutral[3]),
      },
    },
    tooltip: { background: neutral[10], text: neutral[0] },
    navigation: {
      activeText: wax[4],
      hoverText: neutral[10],
      pressedText: wax[4],
      activeBackground: neutral[2],
      hoverBackground: neutral[3],
    },
    recordKind: { text: neutral[10], background: neutral[2], border: neutral[6] },
    filter: {
      include: lightAccents.sage,
      exclude: { text: wax[4], background: wax[0], border: wax[3] },
    },
    rarity: {
      common: { text: neutral[7], background: neutral[2], border: neutral[6] },
      uncommon: { text: brass[5], background: neutral[1], border: brass[4] },
      rare: { text: wax[4], background: wax[0], border: wax[3] },
      unique: lightAccents.plum,
    },
    status: {
      success: lightAccents.sage,
      warning: { text: brass[5], background: neutral[1], border: brass[4] },
      error: { text: wax[4], background: wax[0], border: wax[3] },
      info: lightAccents.teal,
    },
    hp: {
      healthy: "#327942",
      wounded: "#AC6108",
      critical: wax[2],
      temporary: lightAccents.plum.border,
      missing: neutral[2],
      edge: neutral[6],
    },
    backdrop: alpha(neutral[10], 0.5),
    shadow: alpha(neutral[8], 0.18),
    title: { text: wax[4], rule: brass[3] },
    linkDecoration: wax[4],
    control: { accent: wax[4], glyph: neutral[0] },
    trait: { text: neutral[10], background: neutral[2], border: neutral[3] },
    comparison: { prose: neutral[6], badge: neutral[7] },
    segment: {
      track: neutral[2],
      text: neutral[7],
      hover: neutral[3],
      pressed: neutral[3],
      selected: neutral[0],
      selectedText: neutral[10],
      edge: neutral[6],
    },
    dice: { outline: wax[4], shade: wax[4] },
    xp: {
      low: lightAccents.sage.text,
      moderate: brass[5],
      high: wax[3],
      track: neutral[2],
      edge: neutral[6],
    },
  },
  dark: {
    action: {
      fill: brass[1],
      hover: brass[0],
      pressed: brass[2],
      text: neutral[10],
      border: brass[1],
    },
    destructive: {
      fill: wax[3],
      hover: wax[2],
      pressed: wax[4],
      text: neutral[0],
      border: wax[1],
    },
    resource: { fill: brass[1], text: neutral[10] },
    hover: neutral[9],
    pressed: neutral[8],
    focus: darkAccents.sage.text,
    inspected: neutral[5],
    hint: neutral[4],
    menu: { background: neutral[10], edge: neutral[5] },
    link: neutral[1],
    background: darkNeutralRamp.background,
    surface: darkNeutralRamp.surface,
    elevated: darkNeutralRamp.elevated,
    subtle: darkNeutralRamp.subtle,
    text: neutral[1],
    muted: neutral[4],
    border: darkNeutralRamp.border,
    separator: darkNeutralRamp.separator,
    selection: {
      background: wax[6],
      text: neutral[1],
      hover: selectedHover(neutral[1], wax[6]),
      border: wax[1],
    },
    contextBar: neutral[11],
    shell: { background: darkNeutralRamp.shell, text: neutral[1], border: neutral[8] },
    brand: {
      text: brass[1],
      mark: {
        ring: brass[1],
        cardinal: neutral[1],
        shade: brass[1],
        outline: brass[2],
        dieRim: wax[5],
        dieField: neutral[3],
        dieFaces: dieFaces(neutral[2], neutral[3], neutral[4]),
      },
    },
    tooltip: { background: neutral[13], text: neutral[1] },
    navigation: {
      activeText: brass[1],
      hoverText: neutral[1],
      pressedText: brass[1],
      activeBackground: neutral[13],
      hoverBackground: neutral[9],
    },
    recordKind: { text: neutral[1], background: neutral[9], border: neutral[5] },
    filter: {
      include: darkAccents.sage,
      exclude: { text: wax[1], background: wax[6], border: wax[1] },
    },
    rarity: {
      common: { text: neutral[4], background: neutral[9], border: neutral[5] },
      uncommon: { text: brass[1], background: neutral[10], border: brass[3] },
      rare: { text: wax[1], background: wax[6], border: wax[1] },
      unique: darkAccents.plum,
    },
    status: {
      success: darkAccents.sage,
      warning: { text: brass[1], background: neutral[10], border: brass[3] },
      error: { text: wax[1], background: wax[6], border: wax[1] },
      info: darkAccents.teal,
    },
    hp: {
      healthy: "#75B475",
      wounded: "#E39B36",
      critical: darkAccents.critical,
      temporary: darkAccents.plum.text,
      missing: neutral[9],
      edge: neutral[5],
    },
    backdrop: alpha(neutral[13], 0.72),
    shadow: alpha(neutral[13], 0.5),
    title: { text: neutral[1], rule: brass[2] },
    linkDecoration: brass[1],
    control: { accent: brass[1], glyph: neutral[10] },
    trait: { text: neutral[1], background: neutral[9], border: neutral[7] },
    comparison: { prose: neutral[5], badge: neutral[4] },
    segment: {
      track: neutral[12],
      text: neutral[4],
      hover: neutral[10],
      pressed: neutral[8],
      selected: neutral[9],
      selectedText: neutral[1],
      edge: neutral[5],
    },
    dice: { outline: brass[1], shade: brass[1] },
    xp: {
      low: darkAccents.sage.text,
      moderate: brass[1],
      high: darkAccents.critical,
      track: neutral[9],
      edge: neutral[5],
    },
  },
};

export function resolveAtlasPalette(scheme: ResolvedColorScheme): AtlasPalette {
  return atlasPalettes[scheme];
}

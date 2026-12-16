import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";

const web = new URL("../web/atlas-ui/", import.meta.url);
const requireWeb = createRequire(new URL("package.json", web));
const ts = requireWeb("typescript");
const { createElement } = requireWeb("react");
const { renderToStaticMarkup } = requireWeb("react-dom/server");

function loadBrandModule(path) {
  const source = readFileSync(new URL(path, web), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
    },
  });
  const exports = {};
  new Function("require", "exports", outputText)(requireWeb, exports);
  return exports;
}

const { AtlasMark } = loadBrandModule("src/shared/branding/AtlasMark.tsx");
const { atlasPalettes } = loadBrandModule(
  "src/shared/theme/themeDefinitions.ts",
);
const target = new URL(".generated/bootstrap/", import.meta.url);
const bootstrap = new URL("bootstrap/", import.meta.url);
mkdirSync(target, { recursive: true });

function themeColors(scheme, selector = ":root") {
  const palette = atlasPalettes[scheme];
  const { text, mark } = palette.brand;
  const { dieFaces, ...colors } = mark;
  const variables = Object.entries(colors).map(
    ([key, value]) =>
      `--brand-mark-${key.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`)}: ${value};`,
  );
  dieFaces.forEach((value, index) =>
    variables.push(`--brand-mark-die-face-${index}: ${value};`),
  );
  const { action, selection } = palette;
  variables.push(
    `--opening-accent: ${selection.text};`,
    `--opening-muted: ${palette.muted};`,
  );
  const setupColors = {
    primary: action.fill,
    "primary-hover": action.hover,
    "primary-active": action.pressed,
    "on-primary": action.text,
    "primary-border": action.border,
    focus: palette.focus,
    line: palette.separator,
    progress: selection.text,
    "secondary-bg": palette.surface,
    "secondary-text": palette.text,
    "secondary-border": palette.border,
    "interaction-text": palette.text,
    "interaction-hover": palette.hover,
    "interaction-active": palette.pressed,
    "interaction-border": palette.border,
  };
  for (const [role, color] of Object.entries(setupColors)) {
    variables.push(`--setup-${role}: ${color};`);
  }
  return `${selector} { --brand-text: ${text}; ${variables.join(" ")} }`;
}

const font = "@fontsource-variable/lora/files/lora-latin-wght-normal.woff2";
const styles = readFileSync(
  new URL("src/styles/ui/atlas-mark.css", web),
  "utf8",
).replace(font, "lora.woff2");
writeFileSync(
  new URL("branding.css", target),
  [
    themeColors("light"),
    `@media (prefers-color-scheme: dark) { ${themeColors("dark")} }`,
    styles,
  ].join("\n"),
);
copyFileSync(requireWeb.resolve(font), new URL("lora.woff2", target));
copyFileSync(
  new URL("node_modules/@fontsource-variable/lora/LICENSE", web),
  new URL("lora-license.txt", target),
);
for (const file of [
  "opening.css",
  "opening-status.js",
  "setup.css",
  "setup.js",
]) {
  copyFileSync(new URL(file, bootstrap), new URL(file, target));
}
const mark = renderToStaticMarkup(createElement(AtlasMark));
const openingStatus = `<div id="opening-status" hidden>
  <div class="opening-compass" aria-hidden="true">${mark}</div>
  <p role="status">Opening Atlas…</p>
</div>`;
const html = readFileSync(new URL("index.html", bootstrap), "utf8")
  .replace("<!-- opening-status -->", openingStatus)
  .replace("<!-- atlas-mark -->", mark);
writeFileSync(new URL("index.html", target), html);
const openingScript = readFileSync(
  new URL("opening-handoff.js", bootstrap),
  "utf8",
)
  .replace("/* status markup */ null", JSON.stringify(openingStatus))
  .replace(
    "/* opening styles */ null",
    JSON.stringify(readFileSync(new URL("opening.css", bootstrap), "utf8")),
  )
  .replace(
    "/* mark styles */ null",
    JSON.stringify(styles.slice(styles.indexOf(".atlas-mark {"))),
  )
  .replace(
    "/* light colors */ null",
    JSON.stringify(themeColors("light", "#atlas-opening-cover")),
  )
  .replace(
    "/* dark colors */ null",
    JSON.stringify(themeColors("dark", "#atlas-opening-cover")),
  );
const openingStatusScript = readFileSync(
  new URL("opening-status.js", bootstrap),
  "utf8",
);
writeFileSync(
  new URL("opening-handoff.js", target),
  `${openingStatusScript}\n${openingScript}`,
);

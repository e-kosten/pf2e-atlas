import ts from "typescript";

// Only check complete names. Dynamic rarity templates are covered by palette parity.
export const cssVariableUse = /var\(\s*(--[a-z0-9-]+)(?=\s*[,)])/g;

const guide = "docs/theme-design.md#choosing-a-role";
const ink = /^(color|stroke|fill|outline|outlineColor)$/;
const fill =
  /^(?:[\w$.]+\.colorPrimary|[\w$.]+\.action\.fill|["'`]var\(--action-fill\)["'`])$/;

// Exact product-specific overrides only. Generic repairs belong in atlasTheme.
const exceptions = new Map([
  [
    "src/shared/records/SpellRankControl.tsx",
    {
      defaultBg: '"var(--record-kind-bg)"',
      defaultColor: '"var(--record-kind-text)"',
      defaultBorderColor: '"var(--record-kind-border)"',
    },
  ],
  [
    "src/features/encounters/EncounterRecoveryModal.tsx",
    {
      rowSelectedBg: "token.colorBgContainer",
      rowSelectedHoverBg: "token.colorFillAlter",
    },
  ],
]);

export function roleViolations(file, source) {
  const problems = [];
  const report = (start, role, hint) => {
    const line = source.slice(0, start).split("\n").length;
    problems.push(`${file}:${line}: ${role} — ${hint} (${guide})`);
  };
  const inkHint = "use text, selection ink or the focus role";
  if (file === "src/shared/theme/themeDefinitions.ts") {
    checkPalette(file, source, report);
    return problems;
  }
  if (file.endsWith(".css")) {
    if (file !== "src/styles/theme.css") {
      for (const hit of source.matchAll(
        /([^{}]*\b(?:ant|atlas)-segmented[^{}]*)\{([^{}]*)\}/g,
      )) {
        if (
          /(?:selected|:checked|thumb)/.test(hit[1]) &&
          /(?:^|;)\s*(?:background(?:-color)?|box-shadow|color|border(?:-color)?)\s*:/.test(
            hit[2],
          )
        )
          report(
            hit.index + hit[0].indexOf(hit[1].trim()),
            "Segmented",
            "use the shared neutral selection in atlasTheme.ts",
          );
      }
    }
    for (const hit of source.matchAll(
      /(?:^|[;{])\s*((?:color|fill|stroke|outline(?:-color)?)\s*:[^;{}]*?var\(\s*--action-fill\b)/g,
    ))
      report(hit.index + hit[0].indexOf(hit[1]), "--action-fill", inkHint);
    return problems;
  }
  if (
    /\.(test|spec)\.tsx?$/.test(file) ||
    file.startsWith("src/shared/theme/") ||
    !/colorPrimary|action\.fill|--action-fill|ConfigProvider|themeDefinitions|Segmented/.test(
      source,
    )
  )
    return problems;

  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const ramps = new Set(["darkNeutralRamp", "neutral", "brass", "wax"]);
  const namespaces = new Set();
  for (const statement of tree.statements) {
    if (
      !ts.isImportDeclaration(statement) ||
      !statement.moduleSpecifier.text?.endsWith("themeDefinitions")
    )
      continue;
    const bindings = statement.importClause?.namedBindings;
    if (bindings && ts.isNamespaceImport(bindings)) namespaces.add(bindings.name.text);
    if (bindings && ts.isNamedImports(bindings))
      for (const item of bindings.elements) {
        const imported = (item.propertyName ?? item.name).text;
        if (ramps.has(imported))
          report(
            item.getStart(tree),
            imported,
            "use a semantic role from the theme owner",
          );
      }
  }
  function visit(node, inTheme = false, inSegmentStyles = false) {
    if (
      namespaces.size &&
      (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) &&
      ts.isIdentifier(node.expression) &&
      namespaces.has(node.expression.text)
    ) {
      const member = ts.isPropertyAccessExpression(node)
        ? node.name
        : node.argumentExpression;
      if (ramps.has(member.text))
        report(
          member.getStart(tree),
          member.text,
          "use a semantic role from the theme owner",
        );
    }
    if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(tree);
      if (
        name === "theme" &&
        node.parent.parent.tagName.getText(tree) === "ConfigProvider"
      )
        inTheme = true;
      if (name === "styles" && node.parent.parent.tagName.getText(tree) === "Segmented")
        inSegmentStyles = true;
      const value = node.initializer;
      if (ink.test(name) && value) {
        const expression = ts.isJsxExpression(value) ? value.expression : value;
        if (expression && fill.test(expression.getText(tree)))
          report(node.getStart(tree), expression.getText(tree), inkHint);
      }
    }
    if (ts.isPropertyAssignment(node)) {
      const name = node.name.text;
      const value = node.initializer.getText(tree);
      const owner = node.parent.parent;
      const slot = ts.isPropertyAssignment(owner) ? owner.name.text : undefined;
      if (
        (!inTheme && slot === "Segmented" && /^itemSelected(Bg|Color)$/.test(name)) ||
        (inSegmentStyles &&
          slot === "item" &&
          /^(background|backgroundColor|border|borderColor|boxShadow|color)$/.test(
            name,
          ))
      )
        report(node.getStart(tree), name, "use the shared neutral Segmented selection");
      if (ink.test(name) && fill.test(value))
        report(node.getStart(tree), value, inkHint);
      if (
        inTheme &&
        /(?:^color|Color|Bg|Background|Shadow|Border$|Fill$)/.test(name) &&
        exceptions.get(file)?.[name] !== value
      )
        report(
          node.getStart(tree),
          name,
          "project shared control colors in atlasTheme.ts",
        );
    }
    ts.forEachChild(node, (child) => visit(child, inTheme, inSegmentStyles));
  }
  visit(tree);
  return problems;
}

export function withoutFallback(file, source) {
  if (file !== "src/styles/theme.css") return source;
  // The palette parity test checks these declarations in both directions.
  return source.replace(/^:root\s*\{[^}]*\}/, (root) =>
    root.replace(/^\s*--[\w-]+:[^;]+;/gm, (declaration) =>
      declaration.replace(/[^\n]/g, " "),
    ),
  );
}

// Literal inventory. Other roles, including branding, reuse the three ramps.
function checkPalette(file, source, report) {
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  const ramps = new Map([
    ["neutral", 14],
    ["brass", 6],
    ["wax", 7],
  ]);
  const exceptions =
    /^(?:(?:light|dark)Accents\.(?:sage|plum|teal)\.(?:text|border|background)|darkAccents\.critical|atlasPalettes\.(?:light|dark)\.(?:focus|hp\.(?:healthy|wounded|temporary)))$/;
  const seen = new Set();
  function luminance(hex) {
    const [r, g, b] = hex
      .slice(1)
      .match(/../g)
      .map((channel) => {
        const x = parseInt(channel, 16) / 255;
        return x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
      });
    return r * 0.2126 + g * 0.7152 + b * 0.0722;
  }
  function visit(node, path = "") {
    if (ts.isVariableDeclaration(node)) path = node.name.getText(tree);
    if (ts.isPropertyAssignment(node)) path += "." + node.name.text;
    if (ts.isArrayLiteralExpression(node) && ramps.has(path)) {
      const stops = node.elements;
      if (stops.length !== ramps.get(path))
        report(
          node.getStart(tree),
          path,
          "review changes to the shared stop inventory",
        );
      let last = Infinity;
      for (const stop of stops) {
        if (
          !ts.isStringLiteral(stop) ||
          !/^#[0-9a-f]{6}$/i.test(stop.text) ||
          luminance(stop.text) >= last
        )
          report(
            stop.getStart(tree),
            path,
            "order six-digit color stops from light to dark",
          );
        else last = luminance(stop.text);
      }
    }
    if (ts.isStringLiteral(node) && /^#[0-9a-f]{3,8}$/i.test(node.text)) {
      const key = node.text.toLowerCase();
      if (!ramps.has(path) && !exceptions.test(path))
        report(
          node.getStart(tree),
          path,
          "choose an existing stop or document a functional accent",
        );
      if (seen.has(key))
        report(
          node.getStart(tree),
          key,
          "reuse the original stop through a semantic role",
        );
      seen.add(key);
    }
    if (
      ts.isElementAccessExpression(node) &&
      ramps.has(node.expression.getText(tree))
    ) {
      const ramp = node.expression.getText(tree);
      const i = Number(node.argumentExpression.getText(tree));
      if (!Number.isInteger(i) || i < 0 || i >= ramps.get(ramp))
        report(node.getStart(tree), ramp, "choose a valid palette stop");
    }
    ts.forEachChild(node, (child) => visit(child, path));
  }
  visit(tree);
}

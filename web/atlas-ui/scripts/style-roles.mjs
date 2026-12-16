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
  if (file.endsWith(".css")) {
    for (const hit of source.matchAll(
      /(?:^|[;{])\s*((?:color|fill|stroke|outline(?:-color)?)\s*:[^;{}]*?var\(\s*--action-fill\b)/g,
    ))
      report(hit.index + hit[0].indexOf(hit[1]), "--action-fill", inkHint);
    return problems;
  }
  if (
    /\.(test|spec)\.tsx?$/.test(file) ||
    file.startsWith("src/shared/theme/") ||
    !/colorPrimary|action\.fill|--action-fill|ConfigProvider/.test(source)
  )
    return problems;

  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true);
  function visit(node, inTheme = false) {
    if (ts.isJsxAttribute(node)) {
      const name = node.name.getText(tree);
      if (
        name === "theme" &&
        node.parent.parent.tagName.getText(tree) === "ConfigProvider"
      )
        inTheme = true;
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
    ts.forEachChild(node, (child) => visit(child, inTheme));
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

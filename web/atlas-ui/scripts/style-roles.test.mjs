import assert from "node:assert/strict";
import test from "node:test";
import { roleViolations, withoutFallback, cssVariableUse } from "./style-roles.mjs";

const check = (source) => roleViolations("src/feature.tsx", source);

function expectViolation(violations, expected) {
  assert.equal(violations.length, 1);
  assert.match(violations[0], expected);
}

test("reject direct action ink, including icons and multiline CSS", () => {
  expectViolation(
    check("\n<Check style={{ color: token.colorPrimary }} />"),
    /feature.tsx:2: token.colorPrimary/,
  );
  expectViolation(check("<Icon stroke={p.action.fill} />"), /p\.action\.fill/);
  expectViolation(check('<Icon fill="var(--action-fill)" />'), /--action-fill/);
  expectViolation(
    roleViolations("a.css", "a {\n outline: 2px solid\n var(--action-fill); }"),
    /a\.css:2: --action-fill/,
  );
  assert.deepEqual(check("<Icon style={{color: token.colorPrimaryText}} />"), []);
  assert.deepEqual(
    roleViolations(
      "a.css",
      "a {border-color:var(--action-border);background:var(--action-fill)}",
    ),
    [],
  );
});
test("flag generic palette repairs while allowing unrelated providers and normal buttons", () => {
  expectViolation(
    check(
      "<ConfigProvider theme={{components:{Segmented:{itemSelectedBg: token.colorBgBase}}}}/>",
    ),
    /itemSelectedBg .*atlasTheme/,
  );
  assert.deepEqual(
    check(
      '<ConfigProvider theme={{token:{motion:false}}} getPopupContainer={popup}><Button type={primary ? "primary" : "default"} danger aria-pressed /></ConfigProvider>',
    ),
    [],
  );
  const example =
    "<ConfigProvider theme={{components:{Table:{rowSelectedBg:token.colorBgContainer}}}}/>";
  assert.deepEqual(
    roleViolations("src/features/encounters/EncounterRecoveryModal.tsx", example),
    [],
  );
  expectViolation(check(example), /rowSelectedBg/);
  expectViolation(
    roleViolations(
      "src/features/encounters/EncounterRecoveryModal.tsx",
      example.replace("colorBgContainer", "colorBgBase"),
    ),
    /rowSelectedBg/,
  );
});
test("the light fallback exemption ends at its root declarations", () => {
  const source = ":root {\n  --label: #abc;\n  color: #bad;\n}\na{color:#def}";
  const checked = withoutFallback("src/styles/theme.css", source);
  assert.doesNotMatch(checked, /#abc/);
  assert.match(checked, /#bad/);
  assert.match(checked, /#def/);
  assert.equal(checked.indexOf("#def"), source.indexOf("#def"));
  assert.equal(withoutFallback("another.css", source), source);
});

test("check complete rarity names including typos, without treating interpolation as a role", () => {
  const source =
    "var(--rarity-${role}-text) var(--rarity-raer-bg) var( --rarity-rare-border, transparent)";
  assert.deepEqual(
    Array.from(source.matchAll(cssVariableUse), (match) => match[1]),
    ["--rarity-raer-bg", "--rarity-rare-border"],
  );
});

test("keep neutral raised selection in the theme while permitting geometry", () => {
  const style = (s) => roleViolations("src/example.css", s);
  expectViolation(
    style(".ant-segmented-item-selected {background: var(--action-fill)}"),
    /example.css:1: Segmented/,
  );
  expectViolation(
    style(".atlas-segmented label:has(input:checked) { box-shadow: none }"),
    /Segmented/,
  );
  assert.deepEqual(style(".ant-segmented-item-label {width:40px}"), []);
  assert.deepEqual(style(".ant-segmented-thumb {transition: none}"), []);
  expectViolation(
    check('import {darkNeutralRamp as stops} from "../themeDefinitions"'),
    /darkNeutralRamp/,
  );
  assert.deepEqual(check('import type {AtlasPalette} from "../themeDefinitions"'), []);
});
test("check the Segmented owner without confusing unrelated item styles", () => {
  expectViolation(
    check('<Segmented styles={{item:{background:"var(--action-fill)"}}}/>'),
    /feature.tsx:1: background .*shared neutral Segmented/,
  );
  expectViolation(
    check("const components={Segmented:{itemSelectedBg:fill}}"),
    /itemSelectedBg .*shared neutral Segmented/,
  );
  assert.deepEqual(
    check(
      "const components={Menu:{itemSelectedBg:fill}}; <Segmented styles={{item:{width:40}}}/>",
    ),
    [],
  );
  assert.deepEqual(check("<><Other styles={{item:{color:text}}}/><Segmented/></>"), []);
});
test("namespace imports can access roles without picking raw palette stops", () => {
  const imported = 'import * as palette from "../themeDefinitions";\n';
  expectViolation(
    check(imported + "palette.darkNeutralRamp.surface"),
    /feature.tsx:2: darkNeutralRamp/,
  );
  expectViolation(check(imported + 'palette["darkNeutralRamp"]'), /semantic role/);
  assert.deepEqual(check(imported + "palette.atlasPalettes.light"), []);
});
test("palette stops are ordered, unique and used through valid roles", () => {
  const validate = (source) =>
    roleViolations("src/shared/theme/themeDefinitions.ts", source);
  const scale =
    'const brass=["#ffffff","#eeeeee","#dddddd","#cccccc","#bbbbbb","#aaaaaa"]';
  assert.deepEqual(
    validate(
      scale + '; const lightAccents={sage:{text:"#123456"}}; const title=brass[5]',
    ),
    [],
  );
  assert.match(validate(scale.replace("#eeeeee", "#111111"))[0], /light to dark/);
  expectViolation(validate(scale.replace('"#eeeeee",', "")), /stop inventory/);
  assert.match(
    validate(scale.replace("#eeeeee", "#FFFFFF")).join(" "),
    /reuse the original/,
  );
  expectViolation(validate('const chip="#abcdab"'), /functional accent/);
  assert.deepEqual(
    validate('const atlasPalettes={light:{focus:"#123456",hp:{temporary:"#567890"}}}'),
    [],
  );
  expectViolation(
    validate('const atlasPalettes={dark:{hp:{missing:"#123456"}}}'),
    /functional accent/,
  );
  expectViolation(validate("const chip=neutral[14]"), /valid palette stop/);
});

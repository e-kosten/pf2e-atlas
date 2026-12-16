import assert from "node:assert/strict";
import test from "node:test";
import { roleViolations, withoutFallback, cssVariableUse } from "./style-roles.mjs";

const check = (source) => roleViolations("src/feature.tsx", source);
test("reject direct action ink, including icons and multiline CSS", () => {
  assert.match(
    check("\n<Check style={{ color: token.colorPrimary }} />")[0],
    /feature.tsx:2: token.colorPrimary/,
  );
  assert.equal(check("<Icon stroke={p.action.fill} />").length, 1);
  assert.equal(check('<Icon fill="var(--action-fill)" />').length, 1);
  assert.equal(
    roleViolations("a.css", "a {\n outline: 2px solid\n var(--action-fill); }").length,
    1,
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
  assert.equal(
    check(
      "<ConfigProvider theme={{components:{Segmented:{itemSelectedBg: token.colorBgBase}}}}/>",
    ).length,
    1,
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
  assert.equal(check(example).length, 1);
});
test("the light fallback exemption ends at its root declarations", () => {
  const source = ":root {\n  --label: #abc;\n  color: #bad;\n}\na{color:#def}";
  const checked = withoutFallback("src/styles/theme.css", source);
  assert.doesNotMatch(checked, /#abc/);
  assert.match(checked, /#bad/);
  assert.match(checked, /#def/);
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

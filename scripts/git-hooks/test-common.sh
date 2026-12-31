#!/bin/sh

set -eu

# Fixture timings must not appear as real validation measurements in CI.
unset GITHUB_STEP_SUMMARY

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo_root=$(CDPATH='' cd -- "$script_dir/../.." && pwd -P)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/atlas-git-hooks-test.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
ATLAS_VALIDATION_OUTPUT_ROOT="$tmp/evidence"
export ATLAS_VALIDATION_OUTPUT_ROOT

fake_bin="$tmp/bin"
log="$tmp/commands.log"
mkdir -p "$fake_bin"

cat > "$fake_bin/cargo" <<'EOF_CARGO'
#!/bin/sh
printf 'cargo %s\n' "$*" >> "$ATLAS_TEST_COMMAND_LOG"
if [ "${1:-}" = metadata ]; then printf '{"target_directory":"%s/target","packages":[]}\n' "$PWD"; exit 0; fi
printf 'cargo detail output for %s\n' "$*"
[ "${ATLAS_TEST_FAIL_CARGO:-0}" -eq 0 ] || exit 19
[ "$*" != "${ATLAS_TEST_FAIL_CARGO_COMMAND:-}" ] || exit 19
exit 0
EOF_CARGO
chmod +x "$fake_bin/cargo"
cat > "$fake_bin/rustc" <<'EOF_RUSTC'
#!/bin/sh
pinned=$(sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)
printf 'rustc %s (fixture)\n' "$pinned"
EOF_RUSTC
chmod +x "$fake_bin/rustc"


cat > "$fake_bin/npm" <<'EOF_NPM'
#!/bin/sh
printf 'npm %s\n' "$*" >> "$ATLAS_TEST_COMMAND_LOG"
printf 'npm detail output for %s\n' "$*"
[ "${ATLAS_TEST_FAIL_NPM:-0}" -eq 0 ] || exit 23
exit 0
EOF_NPM
chmod +x "$fake_bin/npm"

# Exercise the actual hook and selector against real Git history. Every compiler
# and frontend command still resolves to the logging stubs above.
fixture="$tmp/repo"
mkdir -p "$fixture/.githooks" "$fixture/scripts/git-hooks" "$fixture/crates/example/src" "$fixture/web/atlas-ui/src"
cp "$repo_root/.githooks/pre-commit" "$repo_root/.githooks/pre-merge-commit" "$fixture/.githooks/"
cp "$repo_root/scripts/git-hooks/common.sh" "$fixture/scripts/git-hooks/common.sh"
cp "$repo_root/scripts/verify-changed.sh" "$repo_root/scripts/verify.sh" "$fixture/scripts/"
mkdir -p "$fixture/scripts/validation" "$fixture/scripts/release"
cp "$repo_root/scripts/validation/run-check.mjs" "$repo_root/scripts/validation/run-process.mjs" "$repo_root/scripts/validation/verify.mjs" "$repo_root/scripts/validation/plan.mjs" "$repo_root/scripts/validation/inputs.mjs" "$repo_root/scripts/validation/status.mjs" "$repo_root/scripts/validation/tooling.mjs" "$repo_root/scripts/validation/run-check.sh" "$repo_root/scripts/validation/launch.sh" "$fixture/scripts/validation/"
for skill_check in skill.ts skill.test.ts; do
  printf 'import { appendFileSync } from "node:fs"; appendFileSync(process.env.ATLAS_TEST_COMMAND_LOG, "skill check\\n");\n' >"$fixture/scripts/validation/$skill_check"
done
for stub in validation/research.sh release/validate-release-tooling.sh release/test-release-tools.sh release/test-prepare-release.sh; do
  # shellcheck disable=SC2016 # The fixture expands its own environment.
  printf '#!/bin/sh\nprintf "extra check\\n" >> "$ATLAS_TEST_COMMAND_LOG"\n' >"$fixture/scripts/$stub"
done
printf 'import os\nwith open(os.environ["ATLAS_TEST_COMMAND_LOG"], "a") as log: log.write("audit check\\n")\n' >"$fixture/scripts/validation/dependency-audit.py"
mkdir -p "$fixture/scripts/development"
printf 'exit 0\n' >"$fixture/scripts/git-hooks/test-common.sh"
printf 'import { appendFileSync } from "node:fs"; appendFileSync(process.env.ATLAS_TEST_COMMAND_LOG,"tooling check\\n");\n' >"$fixture/scripts/validation/fixture.test.mjs"
mkdir -p "$fixture/scripts/development" "$fixture/web/atlas-ui"
cp "$repo_root/scripts/development/preflight.mjs" "$fixture/scripts/development/"
cp "$repo_root/web/atlas-ui/package.json" "$fixture/web/atlas-ui/"
cp "$repo_root/rust-toolchain.toml" "$fixture/"
for package in web/atlas-ui dev-tools/source-contracts dev-tools/release; do
  mkdir -p "$fixture/$package/node_modules"
  printf '{}\n' >"$fixture/$package/node_modules/.package-lock.json"
done
git init --quiet "$fixture"
git -C "$fixture" config user.name 'Atlas hook fixture'
git -C "$fixture" config user.email 'atlas-hook-fixture@example.invalid'
git -C "$fixture" config commit.gpgsign false
git -C "$fixture" config core.hooksPath /dev/null
printf 'reference documentation\n' >"$fixture/README.md"
printf 'pub fn example() {}\n' >"$fixture/crates/example/src/lib.rs"
printf 'export const value = 0;\n' >"$fixture/web/atlas-ui/src/example.ts"
git -C "$fixture" add .
git -C "$fixture" commit --quiet -m 'test: initial fixture'

: >"$log"
quiet_output=$(cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" "$fixture/scripts/verify-changed.sh" --all 2>&1)
if printf '%s\n' "$quiet_output" | grep -Eq '(cargo|npm) detail output'; then
  echo "quiet changed-path verification surfaced successful command detail output" >&2
  exit 1
fi

grep -q 'cargo fmt --check' "$log" || {
  echo "fast changed-path verification did not run cargo fmt" >&2
  exit 1
}
grep -q 'npm --prefix web/atlas-ui run format:check' "$log" || {
  echo "fast changed-path verification did not run web format check" >&2
  exit 1
}
if grep -Eq '^cargo (clippy|nextest|test|build)|^npm .* run (lint|typecheck|verify)$' "$log"; then
  echo "commit checks unexpectedly ran compilation, lint or tests" >&2
  exit 1
fi
printf 'crates/example/src/lib.rs\nweb/atlas-ui/src/example.ts\n' >"$tmp/application-paths"
: >"$log"
verbose_output=$(cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" "$fixture/scripts/verify-changed.sh" --paths-file "$tmp/application-paths" --full --verbose 2>&1)
if ! printf '%s\n' "$verbose_output" | grep -Eq '(cargo|npm) detail output'; then
  echo "verbose full changed-path verification did not surface command detail output" >&2
  exit 1
fi

grep -q '^cargo nextest run --workspace --locked$' "$log" || {
  echo "full changed-path verification did not run workspace tests" >&2
  exit 1
}
grep -q '^cargo test --workspace --doc --locked$' "$log" || {
  echo "full changed-path verification did not run doctests" >&2
  exit 1
}
grep -q 'cargo build --workspace' "$log" || {
  echo "full changed-path verification did not run cargo build" >&2
  exit 1
}
grep -q '^npm --prefix web/atlas-ui run verify:bundle$' "$log" || {
  echo "full changed-path verification did not check and build the frontend" >&2
  exit 1
}
grep -q '^npm --prefix web/atlas-ui run test$' "$log" || {
  echo "full changed-path verification did not run frontend tests" >&2
  exit 1
}

# A failing test phase must fail the actual gate, with its diagnostic intact.
for command in 'nextest run --workspace --locked' 'test --workspace --doc --locked'; do
  set +e
  (cd "$fixture"; ATLAS_TEST_FAIL_CARGO_COMMAND="$command" ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" \
    scripts/verify.sh) >"$tmp/test-failure" 2>&1
  status=$?
  set -e
  [ "$status" -eq 19 ] || { echo "test phase failure was hidden: $command" >&2; exit 1; }
  grep -Fq "cargo detail output for $command" "$tmp/test-failure"
done
# Missing or incompatible nextest must fail before formatting starts.
for command in 'nextest --version' 'nextest show-config version'; do
  : >"$log"
  set +e
  (cd "$fixture"; ATLAS_TEST_FAIL_CARGO_COMMAND="$command" ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" \
    scripts/verify.sh) >"$tmp/missing-runner" 2>&1
  status=$?
  set -e
  [ "$status" -eq 19 ] || { echo "nextest prerequisite failure was hidden: $command" >&2; exit 1; }
  grep -Fq "cargo detail output for $command" "$tmp/missing-runner"
  grep -Eq 'Failed nextest (availability|configuration)' "$tmp/missing-runner"
  if grep -q '^cargo fmt' "$log"; then
    echo "formatting ran after a failed prerequisite: $command" >&2
    exit 1
  fi
done

case_count=0
check_output="$tmp/check-output"

# The same classifier applies to staged commits and range consumers.
printf 'staged documentation\n' >"$fixture/README.md"
git -C "$fixture" add README.md
for staged_hook in pre-commit pre-merge-commit; do
  : >"$log"
  (
    cd "$fixture/web/atlas-ui"
    ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" sh "$fixture/.githooks/$staged_hook"
  ) >"$check_output" 2>&1
  [ ! -s "$log" ] || { echo "$staged_hook did not recognize staged docs" >&2; exit 1; }
  case_count=$((case_count + 1))
  printf 'Passed hook fixture: staged docs skip %s\n' "$staged_hook"
done
printf 'bad whitespace  \n' >"$fixture/README.md"
git -C "$fixture" add README.md
for staged_hook in pre-commit pre-merge-commit; do
  if (cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" sh ".githooks/$staged_hook") >"$check_output" 2>&1; then
    echo "$staged_hook accepted staged whitespace errors" >&2
    exit 1
  fi
done
printf 'valid documentation\n' >"$fixture/README.md"
git -C "$fixture" add README.md
mkdir -p "$fixture/scratch/plans"
printf 'executable fixture\n' >"$fixture/scratch/plans/probe.sh"
git -C "$fixture" add scratch/plans/probe.sh
: >"$log"
(
  cd "$fixture/web/atlas-ui"
  ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" sh "$fixture/.githooks/pre-commit"
) >"$check_output" 2>&1
grep -q '^cargo fmt --check$' "$log" || { echo 'staged unknown skipped Rust gate' >&2; exit 1; }
grep -q '^npm --prefix web/atlas-ui run format:check$' "$log" || { echo 'staged unknown skipped web gate' >&2; exit 1; }
case_count=$((case_count + 1))
printf 'Passed hook fixture: staged unknown uses both fast gates\n'

if (cd "$fixture"; ATLAS_TEST_FAIL_CARGO=1 ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" sh .githooks/pre-commit) >"$check_output" 2>&1; then
  echo 'commit accepted a failed Rust formatting check' >&2
  exit 1
fi
if (cd "$fixture"; ATLAS_TEST_FAIL_NPM=1 ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" sh .githooks/pre-commit) >"$check_output" 2>&1; then
  echo 'commit accepted a failed frontend formatting check' >&2
  exit 1
fi

for entry in 'README.md:0:0' 'crates/example/src/lib.rs:1:0' 'web/atlas-ui/src/example.ts:0:1' 'crates/atlas-app-model/src/filter.rs:1:1' 'unknown.config:1:1'; do
  path=${entry%%:*}
  expected=${entry#*:}
  printf '%s\n' "$path" >"$fixture/paths-input"
  : >"$log"
  (cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --paths-file paths-input) >"$check_output" 2>&1
  rust_count=$(grep -c '^cargo fmt --check$' "$log" || true)
  web_count=$(grep -c '^npm --prefix web/atlas-ui run format:check$' "$log" || true)
  [ "$rust_count:$web_count" = "$expected" ] || { echo "wrong formatting surface for $path" >&2; exit 1; }
done

# Skill prose runs only its focused check; mixed changes retain both surfaces.
printf 'README.md\nskills/pf2e-atlas-cli/SKILL.md\n' >"$fixture/paths-input"
: >"$log"
(cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --paths-file paths-input --full) >"$check_output" 2>&1
[ "$(grep -c '^skill check$' "$log")" -eq 2 ]
if grep -Eq '^(cargo|npm) ' "$log"; then echo 'skill-only change ran application checks' >&2; exit 1; fi
cp "$fixture/scripts/validation/skill.ts" "$tmp/valid-skill-check"
printf 'throw new Error("invalid skill");\n' >"$fixture/scripts/validation/skill.ts"
if (cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --paths-file paths-input --full) >"$check_output" 2>&1; then
  echo 'skill validation failure ignored' >&2; exit 1
fi
cp "$tmp/valid-skill-check" "$fixture/scripts/validation/skill.ts"
printf 'crates/example/src/lib.rs\n' >>"$fixture/paths-input"
(cd "$fixture"; scripts/verify-changed.sh --paths-file paths-input --list) >"$check_output"
grep -q '^rust=true$' "$check_output"
grep -q '^skill=true$' "$check_output"

# Literal path input must not discard a final line without a newline.
printf 'unknown-tooling-file' >"$fixture/paths-input"
: >"$log"
(
  cd "$fixture"
  ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --paths-file paths-input --full
) >"$check_output" 2>&1
grep -q '^cargo nextest run --workspace --locked$' "$log" || { echo 'unterminated path skipped workspace tests' >&2; exit 1; }
grep -q '^cargo test --workspace --doc --locked$' "$log" || { echo 'unterminated path skipped doctests' >&2; exit 1; }
grep -q '^npm --prefix web/atlas-ui run verify:bundle$' "$log" || { echo 'unterminated path skipped web gate' >&2; exit 1; }
case_count=$((case_count + 1))
printf 'Passed hook fixture: literal final path without newline is classified\n'

: >"$log"
if (
  cd "$fixture"
  ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --range does-not-exist --full
) >"$check_output" 2>&1; then
  echo 'invalid diff range incorrectly succeeded' >&2
  exit 1
fi
[ ! -s "$log" ] || { echo 'invalid range executed gates' >&2; exit 1; }
case_count=$((case_count + 1))
printf 'Passed hook fixture: invalid diff range fails before gates\n'

printf 'git-hook common smoke tests and %s fixture cases passed\n' "$case_count"

# Explicit surfaces, dependency fan-out, and conservative unknown inputs.
for entry in \
  'README.md:00000000000' \
  'web/atlas-ui/src/app.tsx:01000010000' \
  'web/atlas-ui/e2e/devices/conditions.spec.ts:00000010001' \
  'web/atlas-ui/playwright.devices.config.ts:00000010001' \
  'scripts/browser-fixture.mjs:00000010100' \
  'crates/atlas-dev/src/main.rs:00000001000' \
  'scripts/development/build-preview.mjs:00000000100' \
  'scripts/development/build-preview.test.mjs:00000000100' \
  'crates/atlas-cli/src/main.rs:10000000000' \
  'crates/atlas-cli-support/src/lib.rs:10000001000' \
  'crates/atlas-runtime/src/lib.rs:10000010000' \
  'docs/research/evaluations/frozen/README.md:00001000000' \
  'docs/research/evaluations/frozen/judgments.jsonl:00001000000' \
  'docs/research/evaluations/frozen/verify.ts:00001000000' \
  'dev-tools/source-contracts/tests/fixture.md:00100000000' \
  'dev-tools/release/src/check.ts:00010000000' \
  'crates/atlas-foundry-model/src/lib.rs:10100010000' \
  'crates/atlas-web/openapi.json:11000010000' \
  'web/atlas-ui/src/generated/http.ts:11000010000' \
  'dev-tools/openapi/package-lock.json:11000010010' \
  'Cargo.lock:10000011010' \
  'crates/atlas-cli/Cargo.toml:10000011010' \
  'skills/pf2e-atlas-cli/SKILL.md:00000100000' \
  'scripts/validation/skill.ts:00000100100' \
  'scripts/validation/research.sh:00001000100' \
  '.cargo/config.toml:11111111110' \
  '.github/workflows/ci.yml:11111111110' \
  'unknown.config:11111111110' \
  'web/atlas-ui/package-lock.json:01000010010' \
  'dev-tools/source-contracts/package-lock.json:00100000010' \
  'scripts/validation/dependency-audit.py:00000000110'; do
  changed_path=${entry%:*}
  expected=${entry##*:}
  printf '%s\n' "$changed_path" >"$fixture/paths-input"
  : >"$log"
  (cd "$fixture"; scripts/verify-changed.sh --paths-file paths-input --list) >"$check_output"
  actual=$(sed -e '/^corpus=/d' -e '/^desktop=/d' -e '/^windows-desktop=/d' -e '/^fanout=/d' -e 's/.*=true/1/' -e 's/.*=false/0/' "$check_output" | tr -d '\n')
  [ "$actual" = "$expected" ] || { echo "wrong selection for $changed_path: $actual" >&2; exit 1; }
done
for entry in \
  'desktop/src-tauri/src/main.rs:desktop windows-desktop' \
  'desktop/src-tauri/Cargo.toml:audit desktop windows-desktop' \
  'desktop/src-tauri/Cargo.lock:audit desktop windows-desktop' \
  'desktop/package-lock.json:audit desktop windows-desktop' \
  'desktop/bundle-windows.ps1:desktop windows-desktop' \
  'desktop/bundle-macos.sh:desktop' \
  'desktop/bundle-release-macos.sh:release' \
  'desktop/release-config.mjs:desktop release windows-desktop' \
  'crates/atlas-cli/src/commands/web/managed.rs:desktop rust windows-desktop' \
  'crates/atlas-desktop-protocol/src/lib.rs:browser desktop rust windows-desktop' \
  'crates/atlas-maintenance/src/setup.rs:browser desktop rust windows-desktop' \
  'crates/atlas-maintenance/src/desktop_reference.rs:browser desktop rust windows-desktop' \
  'crates/atlas-runtime/embedding-seeds.json:browser desktop rust windows-desktop' \
  'crates/atlas-embedding-contract/src/catalog.rs:browser desktop rust' \
  'crates/atlas-search/src/lib.rs:browser desktop rust' \
  'crates/atlas-web/src/assets.rs:browser desktop rust windows-desktop' \
  'dev-tools/source-contracts/source-pin.json:source windows-desktop' \
  'dev-tools/release/.npmrc:release windows-desktop' \
  'dev-tools/release/src/cli/generate-notices.ts:release windows-desktop' \
  'web/atlas-ui/apiContract.ts:browser desktop web windows-desktop' \
  'web/atlas-ui/src/app/DesktopTabs.tsx:browser desktop web windows-desktop' \
  'web/atlas-ui/src/features/search/SearchView.tsx:browser desktop web' \
  'web/atlas-ui/src/shared/branding/AtlasMark.tsx:browser desktop web windows-desktop' \
  'web/atlas-ui/public/third-party-notices.txt:browser desktop web windows-desktop' \
  'web/atlas-ui/playwright.config.ts:corpus web-format' \
  'web/atlas-ui/e2e/journeys.spec.ts:corpus web-format' \
  'web/atlas-ui/e2e/devices/journeys.spec.ts:browser web-format' \
  'web/atlas-ui/e2e/renderedContrast.ts:browser corpus web-format' \
  'web/atlas-ui/e2e/readingUrl.ts:browser corpus web-format'; do
  printf '%s\n' "${entry%:*}" >"$fixture/paths-input"
  (cd "$fixture"; scripts/verify-changed.sh --paths-file paths-input --list) >"$check_output"
  actual=$(sed -n 's/=true$//p' "$check_output" | sort | paste -sd ' ' -)
  [ "$actual" = "${entry##*:}" ] || { echo "wrong narrowing for ${entry%:*}: $actual" >&2; exit 1; }
done
# Full local dispatch follows ownership: browser-only checks build/type/lint
# their app fixture inputs, while developer-only checks do not invoke npm.
for changed_path in web/atlas-ui/src/app.tsx web/atlas-ui/e2e/devices/conditions.spec.ts web/atlas-ui/e2e/filter-ux.spec.ts crates/atlas-dev/src/main.rs scripts/development/build-preview.mjs crates/example/src/lib.rs; do
  printf '%s\n' "$changed_path" >"$fixture/paths-input"
  : >"$log"
  (cd "$fixture"; ATLAS_TEST_COMMAND_LOG="$log" PATH="$fake_bin:$PATH" scripts/verify-changed.sh --paths-file paths-input --full) >"$check_output" 2>&1
  case "$changed_path" in
    web/atlas-ui/src/*)
      grep -q '^npm --prefix web/atlas-ui run verify$' "$log"
      if grep -q '^cargo ' "$log"; then echo 'frontend-only change ran Cargo' >&2; exit 1; fi
      ;;
    web/atlas-ui/e2e/devices/*)
      grep -q '^npm --prefix web/atlas-ui run verify:bundle$' "$log"
      if grep -q '^cargo ' "$log"; then echo 'frontend-only change ran Cargo' >&2; exit 1; fi
      if grep -q '^npm --prefix web/atlas-ui run verify$' "$log"; then echo 'non-unit surface ran full frontend verify' >&2; exit 1; fi
      ;;
    web/atlas-ui/e2e/*)
      grep -q '^npm --prefix web/atlas-ui run check$' "$log"
      grep -q '^npm --prefix web/atlas-ui run test:e2e:list$' "$log"
      if grep -Eq '^cargo |^npm .* run (verify|build)' "$log"; then
        echo 'corpus discovery ran an application build or tests' >&2
        exit 1
      fi
      ;;
    scripts/development/*)
      grep -q '^tooling check$' "$log"
      if grep -Eq '^npm |^cargo ' "$log"; then echo 'Node tooling ran application checks' >&2; exit 1; fi
      ;;
    crates/atlas-dev/*)
      grep -q '^cargo test -p atlas-dev -p atlas-cli-support --locked$' "$log"
      grep -q '^cargo build -p atlas-dev --locked$' "$log"
      if grep -Eq '^npm |^cargo .*--workspace' "$log"; then echo 'standalone developer change ran application checks' >&2; exit 1; fi
      ;;
    *)
      grep -q '^npm --prefix web/atlas-ui run build$' "$log"
      grep -q '^cargo nextest run --workspace --locked$' "$log"
      grep -q '^cargo test --workspace --doc --locked$' "$log"
      if grep -q '^npm --prefix web/atlas-ui run verify$' "$log"; then echo 'non-unit surface ran full frontend verify' >&2; exit 1; fi
      ;;
  esac
done
printf 'UI, browser, standalone developer and core Rust dispatch regressions passed.\n'

# Validate the real diff path, including deleted source of a rename and file modes.
git -C "$fixture" add .
git -C "$fixture" commit --quiet -m 'test: fixture baseline'
mkdir -p "$fixture/docs"
git -C "$fixture" mv crates/example/src/lib.rs docs/removed-example.md
git -C "$fixture" commit --quiet -m 'test: rename source to prose'
(cd "$fixture"; scripts/verify-changed.sh --range HEAD~1...HEAD --list) >"$check_output"
grep -q '^rust=true$' "$check_output"
grep -q '^windows-desktop=false$' "$check_output"
mkdir -p "$fixture/desktop"
printf 'installer fixture\n' >"$fixture/desktop/bundle-windows.ps1"
git -C "$fixture" add desktop/bundle-windows.ps1
git -C "$fixture" commit --quiet -m 'test: add Windows installer fixture'
git -C "$fixture" mv desktop/bundle-windows.ps1 CONTRIBUTING.md
git -C "$fixture" commit --quiet -m 'test: rename Windows installer to prose'
(cd "$fixture"; scripts/verify-changed.sh --range HEAD~1...HEAD --list) >"$check_output"
grep -q '^windows-desktop=true$' "$check_output"
chmod +x "$fixture/README.md"
git -C "$fixture" add README.md
(cd "$fixture"; scripts/verify-changed.sh --staged --list) >"$check_output"
[ "$(grep -c '=true$' "$check_output")" -eq 14 ]
grep -q '^windows-desktop=true$' "$check_output"

# The real research runner rejects missing verifiers and propagates failures.
cp "$repo_root/scripts/validation/research.sh" "$fixture/scripts/validation/research.sh"
mkdir -p "$fixture/docs/research/evaluations/frozen"
if (cd "$fixture"; sh scripts/validation/research.sh) >"$check_output" 2>&1; then
  echo 'research dataset without verifier accepted' >&2; exit 1
fi
printf 'throw new Error("invalid archived evidence");\n' >"$fixture/docs/research/evaluations/frozen/verify.ts"
if (cd "$fixture"; sh scripts/validation/research.sh) >"$check_output" 2>&1; then
  echo 'research verifier failure ignored' >&2; exit 1
fi
printf 'console.log("evidence verified");\n' >"$fixture/docs/research/evaluations/frozen/verify.ts"
(cd "$fixture"; sh scripts/validation/research.sh) >"$check_output" 2>&1
grep -q 'evidence verified' "$check_output"
printf 'Validation surface, rename, mode and research failure regressions passed.\n'

# Timed checks retain failures, replay diagnostics and report duration to CI.
summary="$tmp/timing-summary"
set +e
(
  cd "$fixture"
  GITHUB_STEP_SUMMARY="$summary"
  export GITHUB_STEP_SUMMARY
  sh "$repo_root/scripts/validation/run-check.sh" 'failure fixture' sh -c 'echo required-diagnostic; exit 23'
) >"$check_output" 2>&1
status=$?
set -e
[ "$status" -eq 23 ] || { echo 'timing wrapper changed failure status' >&2; exit 1; }
grep -q 'required-diagnostic' "$check_output"
grep -Eq 'failure fixture: [0-9]+s \(exit 23\)' "$summary"
printf 'Timing failure propagation and CI summary regression passed.\n'

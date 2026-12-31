#!/usr/bin/env sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)

for script in \
  "$repo_root/scripts/verify.sh" \
  "$repo_root/scripts/prepare-release.sh" \
  "$repo_root/scripts/install/atlas-installer.sh" \
  "$repo_root/scripts/release/test-release-tools.sh" \
  "$repo_root/scripts/release/test-prepare-release.sh" \
  "$repo_root/scripts/release/test-prep-retries.sh"
do
  sh -n "$script"
done

node "$repo_root/scripts/release/cargo-dist.mjs" check

npm --prefix "$repo_root/dev-tools/release" run verify

ruby -e 'require "yaml"; ARGV.each { |path| YAML.load_file(path) }' "$repo_root"/.github/workflows/*.yml

if command -v pwsh >/dev/null 2>&1; then
  pwsh -NoProfile -Command "\$tokens = \$null; \$errors = \$null; \$null = [System.Management.Automation.Language.Parser]::ParseFile('$repo_root/scripts/install/atlas-installer.ps1', [ref]\$tokens, [ref]\$errors); if (\$errors.Count -gt 0) { \$errors | ForEach-Object { Write-Error \$_ }; exit 1 }"
  pwsh -NoProfile -Command "\$tokens = \$null; \$errors = \$null; \$null = [System.Management.Automation.Language.Parser]::ParseFile('$repo_root/scripts/release/test-installer.ps1', [ref]\$tokens, [ref]\$errors); if (\$errors.Count -gt 0) { \$errors | ForEach-Object { Write-Error \$_ }; exit 1 }"
else
  printf 'warning: pwsh not found; PowerShell parser validation is skipped locally\n' >&2
fi

if command -v actionlint >/dev/null 2>&1; then
  (cd "$repo_root" && actionlint)
else
  printf 'warning: actionlint not found; workflow semantic lint is skipped locally\n' >&2
fi

printf 'release tooling static validation passed\n'

#!/usr/bin/env sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/atlas-release-test.XXXXXX")
cleanup() {
  rm -rf "$tmp"
}
trap cleanup EXIT INT TERM

# The release-install entry point must finish the transfer before executing any bytes.
download_bin="$tmp/download-bin"
mkdir "$download_bin" "$tmp/install-downloads"
cat > "$download_bin/curl" <<'CURL_FIXTURE'
#!/bin/sh
set -eu
while [ "$1" != '-o' ]; do shift; done
case "$TRANSFER" in
  failed) exit 22 ;;
  empty) : > "$2" ;;
  partial|ok)
    cat > "$2" <<'INSTALL_FIXTURE'
#!/bin/sh
printf '%s\n' "$@" > "$INSTALL_ARGS"
exit "${INSTALL_EXIT:-0}"
INSTALL_FIXTURE
    [ "$TRANSFER" = ok ] || exit 18 ;;
esac
CURL_FIXTURE
chmod +x "$download_bin/curl"
run_release_install() {
  PATH="$download_bin:$PATH" TMPDIR="$tmp/install-downloads" INSTALL_ARGS="$tmp/installer-args" \
    sh "$repo_root/scripts/release/install-published.sh" v9.9.9 --install-dir "folder with spaces"
}
for transfer in failed partial empty; do
  if TRANSFER="$transfer" run_release_install; then
    echo "release-install accepted a $transfer transfer" >&2
    exit 1
  fi
  [ ! -e "$tmp/installer-args" ]
done
TRANSFER=ok run_release_install
printf '%s\n' --version release/v9.9.9 --install-dir 'folder with spaces' > "$tmp/expected-args"
cmp "$tmp/expected-args" "$tmp/installer-args"
status=0
TRANSFER=ok INSTALL_EXIT=37 run_release_install || status=$?
[ "$status" = 37 ]
[ -z "$(ls -A "$tmp/install-downloads")" ]

dist="$tmp/dist"
mkdir -p "$dist"
node "$repo_root/dev-tools/release/dist/src/cli/generate-notices.js" \
  --output "$dist/THIRD-PARTY-NOTICES.md" >/dev/null

make_unix_archive_in() {
  dest="$1"
  target="$2"
  body="$3"
  variant="${4:-full}"
  prefix="atlas-cli"
  [ "$variant" != "cli-only" ] || prefix="atlas-cli-only"
  work="$tmp/work/$dest/$prefix-$target"
  mkdir -p "$work/$target"
  printf '%s\n' "$body" > "$work/$target/atlas"
  chmod +x "$work/$target/atlas"
  cp "$repo_root/LICENSE" "$work/$target/LICENSE"
  cp "$repo_root/README.md" "$work/$target/README.md"
  cp "$dist/THIRD-PARTY-NOTICES.md" "$work/$target/THIRD-PARTY-NOTICES.md"
  tar -cJf "$dest/$prefix-$target.tar.xz" -C "$work" "$target"
}

make_unix_archive() {
  target="$1"
  variant="${2:-full}"
  version="${3:-9.9.9}"
  make_unix_archive_in "${4:-$dist}" "$target" "#!/bin/sh
case \"\$1\" in
  --version) printf 'atlas $version\\n' ;;
  build-info) printf '{\\n  \"status\": \"ok\",\\n  \"data\": {\\n    \"version\": \"9.9.9\",\\n    \"variant\": \"$variant\"\\n  }\\n}\\n' ;;
  *) exit 2 ;;
esac" "$variant"
}

make_windows_archive() {
  target="$1"
  variant="${2:-full}"
  prefix="atlas-cli"
  [ "$variant" != "cli-only" ] || prefix="atlas-cli-only"
  archive="$dist/$prefix-$target.zip"
  node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" windows-archive "$archive" "$repo_root" "$dist/THIRD-PARTY-NOTICES.md"
}

for target in \
  aarch64-apple-darwin \
  x86_64-unknown-linux-gnu \
  aarch64-unknown-linux-gnu
do
  make_unix_archive "$target" full
  make_unix_archive "$target" cli-only
done

for target in \
  x86_64-pc-windows-msvc
do
  make_windows_archive "$target" full
  make_windows_archive "$target" cli-only
done

cp "$repo_root/scripts/install/atlas-installer.sh" "$dist/atlas-installer.sh"
cp "$repo_root/scripts/install/atlas-installer.ps1" "$dist/atlas-installer.ps1"
printf '{}\n' > "$dist/dist-manifest.json"
printf 'desktop image fixture\n' > "$dist/atlas-desktop-aarch64-apple-darwin.dmg"
printf 'desktop installer fixture\n' > "$dist/atlas-desktop-x86_64-pc-windows-msvc-setup.exe"

fixtures="$repo_root/dev-tools/release/dist/tests/release-fixtures.js"
node "$fixtures" updater "$dist" v9.9.9
node "$repo_root/dev-tools/release/dist/src/cli/generate-release-manifest.js" v9.9.9 "$dist"
node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" dist-manifest "$dist/dist-manifest.json"
node "$repo_root/dev-tools/release/dist/src/cli/validate-release-assets.js" v9.9.9 "$dist"
grep -q 'ONNX Runtime: MIT' "$dist/THIRD-PARTY-NOTICES.md" || {
  echo "generated notices are missing ONNX Runtime coverage" >&2
  exit 1
}

expect_asset_rejection() {
  if node "$repo_root/dev-tools/release/dist/src/cli/validate-release-assets.js" v9.9.9 "$1" >"$tmp/invalid-assets.log" 2>&1; then
    echo "asset validation accepted invalid fixture $1" >&2
    exit 1
  fi
  if ! grep -Fq -- "$2" "$tmp/invalid-assets.log"; then
    echo "expected asset rejection containing '$2' for $1" >&2
    cat "$tmp/invalid-assets.log" >&2
    exit 1
  fi
}

bad_manifest_dist="$tmp/bad-manifest-dist"
cp -R "$dist" "$bad_manifest_dist"
node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" remove-target "$bad_manifest_dist/atlas-release-manifest.json"
expect_asset_rejection "$bad_manifest_dist" 'manifest is missing required target asset or has duplicates: aarch64-apple-darwin'

bad_checksum_dist="$tmp/bad-checksum-dist"
cp -R "$dist" "$bad_checksum_dist"
sed 's/^[0-9a-f][0-9a-f]*/0000000000000000000000000000000000000000000000000000000000000000/' "$bad_checksum_dist/SHA256SUMS" > "$bad_checksum_dist/SHA256SUMS.new"
mv "$bad_checksum_dist/SHA256SUMS.new" "$bad_checksum_dist/SHA256SUMS"
expect_asset_rejection "$bad_checksum_dist" 'checksum metadata mismatch for atlas-cli'

bad_manifest_checksum_dist="$tmp/bad-manifest-checksum-dist"
cp -R "$dist" "$bad_manifest_checksum_dist"
node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" bad-manifest-checksum "$bad_manifest_checksum_dist/atlas-release-manifest.json"
expect_asset_rejection "$bad_manifest_checksum_dist" 'checksum metadata mismatch for atlas-cli'

bad_dist_manifest_dist="$tmp/bad-dist-manifest-dist"
cp -R "$dist" "$bad_dist_manifest_dist"
node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" missing-artifact "$bad_dist_manifest_dist/dist-manifest.json"
expect_asset_rejection "$bad_dist_manifest_dist" 'dist-manifest.json references missing asset: missing.tar.xz'

case "$(uname -s):$(uname -m)" in
  Darwin:arm64) host_target="aarch64-apple-darwin" ;;
  Darwin:x86_64) host_target="" ;;
  Linux:x86_64|Linux:amd64) host_target="x86_64-unknown-linux-gnu" ;;
  Linux:aarch64|Linux:arm64) host_target="aarch64-unknown-linux-gnu" ;;
  *) host_target="" ;;
esac

if [ -n "$host_target" ]; then
  assembly="$dist"
  dist="$tmp/public"
  node "$fixtures" public-release "$assembly" v9.9.9 "$dist"
  fake_bin="$tmp/bin"
  install_dir="$tmp/install"
  mkdir -p "$fake_bin" "$install_dir"
  cat > "$fake_bin/curl" <<'EOF_CURL'
#!/bin/sh
dest=
url=
headers=
while [ "$#" -gt 0 ]; do
  case "$1" in
    -D)
      headers="$2"
      shift 2
      ;;
    -o|-O)
      dest="$2"
      shift 2
      ;;
    http://*|https://*)
      url="$1"
      shift
      ;;
    *)
      shift
      ;;
  esac
done
[ -n "$dest" ] || exit 2
[ -n "$url" ] || exit 2
if [ -n "${ATLAS_URL_LOG:-}" ]; then printf '%s\n' "$url" >> "$ATLAS_URL_LOG"; fi
case "${ATLAS_TEST_BOOTSTRAP:-}" in
  failed) exit 22 ;;
  empty) : > "$dest"; exit 0 ;;
esac
case "$url" in
  */releases/latest)
    location=${ATLAS_LATEST_LOCATION:-"https://github.com/e-kosten/pf2e-atlas/releases/tag/release%2Fv9.9.9"}
    if [ -n "${ATLAS_URL_LOG:-}" ] && [ "$(grep -c '/releases/latest$' "$ATLAS_URL_LOG")" -gt 1 ]; then
      location="https://github.com/e-kosten/pf2e-atlas/releases/tag/release/v9.9.10"
    fi
    if [ -n "$headers" ]; then
      printf 'HTTP/2 302\r\nLocation: %s\r\n\r\n' "$location" > "$headers"
      exit 0
    fi
    printf '  HTTP/1.1 302 Found\n  Location: %s\n' "$location" >&2
    exit 8
    ;;
esac
file=${url##*/}
case "$url" in
  */releases/latest/download/atlas-installer.sh) ;;
  */releases/latest/download/*) exit 3 ;;
esac
cp "$ATLAS_FAKE_RELEASE_DIR/$file" "$dest"
EOF_CURL
  chmod +x "$fake_bin/curl"

  quick_start="$tmp/quick-start.sh"
  awk '/^## Standalone CLI$/ { section = 1; next } section && /^```bash$/ { code = 1; next } code && /^```$/ { exit } code { print }' \
    "$repo_root/docs/installation.md" > "$quick_start"
  [ -s "$quick_start" ]
  for bootstrap_failure in failed empty; do
    if PATH="$fake_bin:$PATH" ATLAS_TEST_BOOTSTRAP="$bootstrap_failure" sh "$quick_start"; then
      echo "quick start accepted a $bootstrap_failure installer download" >&2
      exit 1
    fi
  done
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" ATLAS_INSTALL_DIR="$tmp/quick-start-install" \
    ATLAS_URL_LOG="$tmp/latest-urls" sh "$quick_start" >/dev/null
  [ "$("$tmp/quick-start-install/atlas" --version)" = "atlas 9.9.9" ]

  [ "$(grep -c '/releases/latest$' "$tmp/latest-urls")" -eq 1 ]
  [ "$(grep -c '/releases/download/release/v9.9.9/' "$tmp/latest-urls")" -eq 3 ]

  wget_bin="$tmp/wget-bin"
  mkdir "$wget_bin"
  cp "$fake_bin/curl" "$wget_bin/wget"
  for tool in uname grep wc tr sed awk mktemp rm mkdir cat tar find head chmod cp mv shasum; do
    tool_path=$(command -v "$tool") || {
      [ "$tool" = shasum ] || exit 1
      tool_path=$(command -v sha256sum)
      tool=sha256sum
    }
    ln -s "$tool_path" "$wget_bin/$tool"
  done
  # GNU tar invokes xz through PATH to unpack the fixture.
  if xz_path=$(command -v xz); then
    ln -s "$xz_path" "$wget_bin/xz"
  fi
  PATH="$wget_bin" ATLAS_FAKE_RELEASE_DIR="$dist" \
    ATLAS_LATEST_LOCATION="/e-kosten/pf2e-atlas/releases/tag/v9.9.9" ATLAS_URL_LOG="$tmp/wget-urls" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$tmp/wget-install" --yes >/dev/null
  [ "$(grep -c '/releases/latest$' "$tmp/wget-urls")" -eq 1 ]
  [ "$(grep -c '/releases/download/v9.9.9/' "$tmp/wget-urls")" -eq 3 ]
  [ "$("$tmp/wget-install/atlas" --version)" = "atlas 9.9.9" ]

  explicit_start="$tmp/explicit-start.sh"
  explicit_tag=rc/v9.9.9-rc.1
  rc_dist="$tmp/rc-dist"
  cp -R "$dist" "$rc_dist"
  make_unix_archive "$host_target" full "9.9.9-rc.1" "$rc_dist"
  node "$fixtures" build-public-release "$rc_dist" v9.9.9-rc.1 "$tmp/rc-public"
  rc_dist="$tmp/rc-public"
  awk '/^```bash$/ { code = ""; next }
       /^```$/ { if (code ~ /--version VERSION/) { print code; exit }; next }
       { code = code $0 "\n" }' "$repo_root/docs/installation.md" |
    sed "s|VERSION|$explicit_tag|g" > "$explicit_start"
  [ -s "$explicit_start" ]
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$rc_dist" ATLAS_INSTALL_DIR="$tmp/explicit-install" \
    ATLAS_URL_LOG="$tmp/explicit-urls" sh "$explicit_start" >/dev/null
  [ "$("$tmp/explicit-install/atlas" --version)" = "atlas 9.9.9-rc.1" ]
  [ "$(wc -l < "$tmp/explicit-urls" | tr -d ' ')" -eq 4 ]
  if grep -vF "/releases/download/$explicit_tag/" "$tmp/explicit-urls"; then
    echo "explicit installer bootstrap did not forward the release tag" >&2
    exit 1
  fi

  dry_run_dir="$tmp/dry-run-install"
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" ATLAS_URL_LOG="$tmp/dry-run-urls" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$dry_run_dir" --version latest --dry-run >/dev/null
  [ ! -e "$tmp/dry-run-urls" ]
  [ ! -e "$dry_run_dir/atlas" ] || {
    echo "installer dry-run wrote an atlas binary" >&2
    exit 1
  }

  first_output=$(PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$install_dir" --version v9.9.9 --yes)
  printf '%s\n' "$first_output" | grep -q 'is not on PATH' || {
    echo "installer did not print PATH guidance" >&2
    exit 1
  }
  printf '%s\n' "$first_output" | grep -Fq "After a fresh install or Atlas upgrade, run 'atlas setup'" || {
    echo "installer did not print setup guidance" >&2
    exit 1
  }
  installed_version=$("$install_dir/atlas" --version)
  [ "$installed_version" = "atlas 9.9.9" ] || {
    echo "unexpected installed version: $installed_version" >&2
    exit 1
  }

  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$install_dir" --version v9.9.9 --yes >/dev/null

  node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" target-last "$dist/atlas-release-manifest.json" "$host_target"
  for choice in --without-web preserve-cli --with-web preserve-full; do
    case "$choice" in
      --without-web|--with-web) set -- "$choice" ;;
      *) set -- ;;
    esac
    PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
      "$repo_root/scripts/install/atlas-installer.sh" \
      --install-dir "$install_dir" --version v9.9.9 --yes "$@" >/dev/null
    variant=$("$install_dir/atlas" build-info --json | sed -n 's/.*"variant": "\([^"]*\)".*/\1/p')
    case "$choice" in
      --without-web|preserve-cli) [ "$variant" = "cli-only" ] ;;
      *) [ "$variant" = "full" ] ;;
    esac
  done
  if "$repo_root/scripts/install/atlas-installer.sh" --without-web --with-web --dry-run >"$tmp/conflict.log" 2>&1; then
    echo "installer accepted conflicting web choices" >&2; exit 1
  fi
  grep -Fq -- "--with-web and --without-web cannot be combined" "$tmp/conflict.log"
  cat > "$install_dir/atlas" <<'BROKEN_ATLAS'
#!/bin/sh
printf 'invalid build information\n'
BROKEN_ATLAS
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version v9.9.9 --without-web --yes >/dev/null
  [ "$("$install_dir/atlas" build-info --json | sed -n 's/.*"variant": "\([^"]*\)".*/\1/p')" = "cli-only" ]
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version v9.9.9 --with-web --yes >/dev/null
  [ "$("$install_dir/atlas" build-info --json | sed -n 's/.*"variant": "\([^"]*\)".*/\1/p')" = "full" ]
  legacy_dist="$tmp/legacy-dist"
  cp -R "$dist" "$legacy_dist"
  # A real old binary rejects the new command rather than returning modern metadata.
  make_unix_archive_in "$legacy_dist" "$host_target" '#!/bin/sh
[ "$1" = "--version" ] || exit 2
printf "atlas 9.9.9\n"'
  node "$repo_root/dev-tools/release/dist/src/cli/generate-release-manifest.js" v9.9.9 "$legacy_dist"
  node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" legacy-manifest "$legacy_dist/atlas-release-manifest.json"
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$legacy_dist" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version v9.9.9 --yes >/dev/null
  if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$legacy_dist" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version v9.9.9 --without-web --yes >"$tmp/legacy.log" 2>&1; then
    echo "installer silently substituted full for unavailable CLI-only" >&2; exit 1
  fi
  grep -Fq -- "release does not contain exactly one cli-only asset for $host_target" "$tmp/legacy.log"
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" \
    "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version v9.9.9 --yes >/dev/null

  detached_dir="$tmp/detached-install"
  mkdir "$detached_dir"
  cp "$install_dir/atlas" "$detached_dir/atlas"
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" ATLAS_YES=0 \
    node - "$repo_root/scripts/install/atlas-installer.sh" "$detached_dir" <<'DETACHED_INSTALLER'
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const { readFileSync } = require('node:fs');
const path = require('node:path');

const [installer, installDir] = process.argv.slice(2);
const installed = path.join(installDir, 'atlas');
const previous = readFileSync(installed);
const args = ['--install-dir', installDir, '--version', 'v9.9.9', '--without-web'];
const options = { detached: true, encoding: 'utf8', timeout: 30_000 };

const refused = spawnSync(installer, args, options);
assert.ifError(refused.error);
assert.equal(refused.status, 1, refused.stderr);
assert.match(refused.stderr, /rerun with --yes or ATLAS_YES=1/);
assert.doesNotMatch(refused.stderr, /\/dev\/tty/);
assert.deepEqual(readFileSync(installed), previous);

const accepted = spawnSync(installer, [...args, '--yes'], options);
assert.ifError(accepted.error);
assert.equal(accepted.status, 0, accepted.stderr);
const buildInfo = spawnSync(installed, ['build-info', '--json'], { encoding: 'utf8' });
assert.ifError(buildInfo.error);
assert.equal(buildInfo.status, 0, buildInfo.stderr);
assert.equal(JSON.parse(buildInfo.stdout).data.variant, 'cli-only');
DETACHED_INSTALLER

  nightly_tag="nightly/20261018092300.gabcdef123456"
  nightly_version="9.9.9-nightly.${nightly_tag#nightly/}"
  nightly_dist="$tmp/nightly-dist"
  cp -R "$dist" "$nightly_dist"
  make_unix_archive "$host_target" full "$nightly_version" "$nightly_dist"
  node "$fixtures" build-public-release "$nightly_dist" "v$nightly_version" "$tmp/nightly-public"
  nightly_dist="$tmp/nightly-public"
  nightly_install="$tmp/nightly-install"
  printf '%s\n' "$nightly_tag" > "$nightly_dist/nightly-version.txt"
  url_log="$tmp/nightly-urls"
  PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$nightly_dist" ATLAS_URL_LOG="$url_log" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$nightly_install" --version nightly --yes >/dev/null
  [ "$(head -n 1 "$url_log")" = "https://github.com/e-kosten/pf2e-atlas/releases/download/nightly/latest/nightly-version.txt" ]
  expected_urls=$(printf '%s\n' \
    'https://github.com/e-kosten/pf2e-atlas/releases/download/nightly/latest/nightly-version.txt' \
    "https://github.com/e-kosten/pf2e-atlas/releases/download/$nightly_tag/SHA256SUMS" \
    "https://github.com/e-kosten/pf2e-atlas/releases/download/$nightly_tag/atlas-release-manifest.json" \
    "https://github.com/e-kosten/pf2e-atlas/releases/download/$nightly_tag/atlas-cli-$host_target.tar.xz" | LC_ALL=C sort)
  [ "$(LC_ALL=C sort "$url_log")" = "$expected_urls" ] || {
    echo "nightly installer requested unexpected release assets" >&2
    exit 1
  }
  for wrong_tag in nightly/20261018092400.gabcdef123456 nightly/20261018092300.gabcdef123457; do
    printf '%s\n' "$wrong_tag" > "$nightly_dist/nightly-version.txt"
    if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$nightly_dist" \
      "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$nightly_install" --version nightly --yes >"$tmp/identity.log" 2>&1; then
      echo "installer accepted a different nightly identity" >&2
      exit 1
    fi
    grep -q 'manifest version does not match' "$tmp/identity.log"
  done
  [ "$("$nightly_install/atlas" --version)" = "atlas $nightly_version" ]
  printf 'v9.9.9\n'  > "$nightly_dist/nightly-version.txt"
  if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$nightly_dist" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$nightly_install" --version nightly --yes >"$tmp/pointer.log" 2>&1
  then
    echo "nightly installer accepted a stable channel pointer" >&2
    exit 1
  fi
  grep -Fq -- "invalid nightly channel pointer" "$tmp/pointer.log"
  [ "$("$nightly_install/atlas" --version)" = "atlas $nightly_version" ]
  [ "$("$install_dir/atlas" --version)" = "atlas 9.9.9" ]

  identity_dist="$tmp/identity-dist"
  cp -R "$dist" "$identity_dist"
  node "$fixtures" build-public-release "$identity_dist" v1.2.3 "$tmp/identity-public"
  identity_dist="$tmp/identity-public"
  for version in v9.9.9 v1.2.3; do
    cp "$install_dir/atlas" "$tmp/before-mismatch"
    if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$identity_dist" \
      "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$install_dir" --version "$version" --yes >"$tmp/identity.log" 2>&1; then
      echo "installer accepted a mismatching version" >&2
      exit 1
    fi
    case "$version" in
      v9.9.9) grep -q 'manifest version does not match' "$tmp/identity.log" ;;
      v1.2.3) grep -q 'downloaded atlas version mismatch' "$tmp/identity.log" ;;
    esac
    cmp "$tmp/before-mismatch" "$install_dir/atlas"
  done

  mkdir -p "$tmp/directory-install/atlas" "$tmp/link-install" "$tmp/linked-directory"
  ln -s "$tmp/linked-directory" "$tmp/link-install/atlas"
  for destination in "$tmp/directory-install" "$tmp/link-install"; do
    if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$dist" ATLAS_URL_LOG="$tmp/directory-urls" \
      "$repo_root/scripts/install/atlas-installer.sh" --install-dir "$destination" --version v9.9.9 --yes >"$tmp/directory.log" 2>&1; then
      echo "installer accepted a directory-valued destination" >&2
      exit 1
    fi
    grep -q 'install destination is a directory' "$tmp/directory.log"
    [ -z "$(ls -A "$destination/atlas/")" ]
  done
  [ ! -e "$tmp/directory-urls" ]
  [ "$(readlink "$tmp/link-install/atlas")" = "$tmp/linked-directory" ]

  rollback_dist="$tmp/rollback-dist"
  cp -R "$dist" "$rollback_dist"
  cat > "$tmp/rollback-binary" <<'ROLLBACK_BINARY'
#!/bin/sh
case "$1" in
  --version)
    case "$0" in */extract/*) printf 'atlas 9.9.9\n' ;; *) printf 'atlas 9.9.10\n' ;; esac
    ;;
  build-info) printf '{\n  "variant": "full"\n}\n' ;;
esac
ROLLBACK_BINARY
  make_unix_archive_in "$rollback_dist" "$host_target" "$(cat "$tmp/rollback-binary")"
  node "$repo_root/dev-tools/release/dist/src/cli/generate-release-manifest.js" v9.9.9 "$rollback_dist" >/dev/null
  bundled_cli="$tmp/bundled-atlas"
  mv "$install_dir/atlas" "$bundled_cli"
  ln -s "$bundled_cli" "$install_dir/atlas"
  fresh_dir="$tmp/fresh-rollback"
  dangling_dir="$tmp/dangling-rollback"
  mkdir "$dangling_dir"
  ln -s "$tmp/missing-bundled-atlas" "$dangling_dir/atlas"
  for destination in "$install_dir" "$fresh_dir" "$dangling_dir"; do
    status=0
    PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$rollback_dist" \
      "$repo_root/scripts/install/atlas-installer.sh" \
      --install-dir "$destination" --version v9.9.9 --yes >"$tmp/rollback.log" 2>&1 || status=$?
    if [ "$status" -ne 1 ] ||
      ! grep -q 'installed atlas failed its version check' "$tmp/rollback.log" ||
      grep -q 'Installed atlas to' "$tmp/rollback.log"
    then
      cat "$tmp/rollback.log" >&2
      echo "installer did not report post-move validation failure" >&2
      exit 1
    fi
  done
  [ "$(readlink "$install_dir/atlas")" = "$bundled_cli" ]
  [ "$("$bundled_cli" --version)" = "atlas 9.9.9" ]
  [ ! -e "$fresh_dir/atlas" ]
  [ "$(readlink "$dangling_dir/atlas")" = "$tmp/missing-bundled-atlas" ]

  bad_dist="$tmp/bad-dist"
  cp -R "$dist" "$bad_dist"
  first_sum=$(awk -v archive="atlas-cli-$host_target.tar.xz" '$2 == archive { print $1; exit }' "$bad_dist/SHA256SUMS")
  [ -n "$first_sum" ] || {
    echo "missing checksum for $host_target" >&2
    exit 1
  }
  replacement="0000000000000000000000000000000000000000000000000000000000000000"
  sed "s/$first_sum/$replacement/" "$bad_dist/SHA256SUMS" > "$bad_dist/SHA256SUMS.new"
  mv "$bad_dist/SHA256SUMS.new" "$bad_dist/SHA256SUMS"
  if PATH="$fake_bin:$PATH" ATLAS_FAKE_RELEASE_DIR="$bad_dist" \
    "$repo_root/scripts/install/atlas-installer.sh" \
    --install-dir "$install_dir" --version v9.9.9 --yes >"$tmp/checksum.log" 2>&1
  then
    echo "installer accepted a checksum mismatch" >&2
    exit 1
  fi
  grep -Fq -- "checksum mismatch for atlas-cli-$host_target.tar.xz" "$tmp/checksum.log"
  [ "$(readlink "$install_dir/atlas")" = "$bundled_cli" ]
  dist="$assembly"
fi

bad_archive_dist="$tmp/bad-archive-dist"
cp -R "$dist" "$bad_archive_dist"
bad_work="$tmp/bad-work"
mkdir -p "$bad_work/atlas-cli-aarch64-apple-darwin/vendor/pf2e"
printf '{}\n' > "$bad_work/atlas-cli-aarch64-apple-darwin/vendor/pf2e/source.json"
tar -cJf "$bad_archive_dist/atlas-cli-aarch64-apple-darwin.tar.xz" -C "$bad_work" atlas-cli-aarch64-apple-darwin
node "$repo_root/dev-tools/release/dist/src/cli/generate-release-manifest.js" v9.9.9 "$bad_archive_dist"
expect_asset_rejection "$bad_archive_dist" 'release archive contains runtime data that must not be bundled: atlas-cli-aarch64-apple-darwin.tar.xz:'

bad_zip_dist="$tmp/bad-zip-dist"
cp -R "$dist" "$bad_zip_dist"
node "$repo_root/dev-tools/release/dist/tests/release-fixtures.js" bad-zip "$bad_zip_dist/atlas-cli-x86_64-pc-windows-msvc.zip"
node "$repo_root/dev-tools/release/dist/src/cli/generate-release-manifest.js" v9.9.9 "$bad_zip_dist"
expect_asset_rejection "$bad_zip_dist" 'release archive contains runtime data that must not be bundled: atlas-cli-x86_64-pc-windows-msvc.zip:'

printf 'release tool smoke tests passed\n'

# Develop the desktop app

## Windows x64

Use the pinned [Rust toolchain](../rust-toolchain.toml), Node 26, and the
Microsoft C++ v143 Build Tools with the Windows SDK and x64 redistributable.
Build from a Windows x64
PowerShell session after installing those [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
npm --prefix web/atlas-ui ci
npm --prefix desktop ci
npm --prefix dev-tools/release ci --ignore-scripts
./desktop/bundle-windows.ps1
```

The unsigned per-user setup executable is in
`target/x86_64-pc-windows-msvc/release/bundle/nsis`. It includes the matching
`atlas.exe` and the app-local Visual C++ runtime. The installer supplies
WebView2 if needed. The Windows desktop CI workflow
installs the package on a clean runner, checks the bundled CLI and protocol
registration, and uploads the installer as a build artifact.

Start **PF2e Atlas** from the Start menu. Choose **Set up Atlas** to prepare a
new workspace. In the Windows tabs prototype, use **File → New Tab** (Ctrl+T)
to bring up the tab strip. Ctrl-click, middle-click, and **Open Link in New Tab**
open Atlas links in background tabs. Drag a tab to reorder it. Hold it near either
edge of a crowded tab strip to scroll toward the first or last tab. To reorder a
focused tab with the keyboard, press Alt+Shift+Left or Alt+Shift+Right. Ctrl+Tab
and Ctrl+Shift+Tab switch tabs.
Ctrl+W closes the selected tab, and
Ctrl+N opens a separate window. Tabs and windows share the local service and
workspace. Atlas links opened from another app select an open matching tab or
open the destination in a foreground tab. **Terminal and Agent
Access** in the app menu shows the path to the bundled command for PowerShell.

Test installation and first run from a disposable Windows user account or VM.
Check that setup opens Search in the same window, a second window shares saved
state, and a copied Atlas link opens the correct destination both while the app
is running and after it exits. Close the last product window and reopen the app
to verify it reuses the prepared workspace.

With a creature selected in a running encounter, press **Ctrl+F** and enter
an offscreen statistic such as **Speed**. Verify that WebView2 highlights
the text and brings its value into view. Move through a repeated word in both
directions, then press **Esc** and check the selected creature and turn.
In a second tab, search for a phrase specific to the first tab’s creature
description and check that the hidden page contributes no matches.

## macOS build

Build a local app from the checkout on Apple Silicon. You need the Xcode
command-line tools, the pinned [Rust toolchain](../rust-toolchain.toml) and Node 26.

```sh
npm --prefix web/atlas-ui ci
npm --prefix desktop ci
sh desktop/bundle-macos.sh
```

For the published DMG, see [macOS desktop installation](../docs/installation.md#macos-desktop-app).

Open **PF2e Atlas.app** in `target/debug/bundle/macos`. Keep the bundle together
with its CLI in `Contents/MacOS/atlas`. This build is for local testing.

For the adaptive Dock and Finder icon, build with full Xcode 26 or later selected.
You can select it for a single build with
`DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer sh desktop/bundle-macos.sh`.
A local build with Command Line Tools uses the static icon. The release DMG
requires the adaptive icon catalog.

Edit the layered artwork in [Atlas.icon](src-tauri/icons/Atlas.icon) with Icon
Composer. Keep its compass geometry aligned with the web favicons. If the
Default artwork changes, export it again and regenerate `Atlas.icns` for the
static fallback.

## Use the app

Choose **Set up Atlas** when the workspace is empty. The app downloads the
pinned reference data and opens the workspace in the same window as soon as
the keyword index is ready. You can browse and search while Atlas prepares
semantic search. Saves are paused across Atlas sessions during setup and resume
when setup ends. Select the setup activity in the toolbar to see progress or cancel.
If you cancel after keyword search is ready, use **Resume semantic setup** to
continue later. If precomputed embeddings are unavailable, choose
**Retry download** or **Build embeddings locally**. The local build can take an
hour or more. When semantic search becomes ready, the next submitted search uses
it by default. Use **Rerun this search** to apply it to the current keyword results.
If the view fails to open, choose **Retry opening Atlas** to
use the prepared workspace. If Atlas asks you to upgrade
a workspace, close any other Atlas sessions using that workspace and choose
**Update workspace**.

On macOS, **PF2e Atlas → Settings…** (⌘,) opens a separate window. Use its
**Search & data** pane for workspace maintenance. On Windows, open **Settings**
(Ctrl+,) and choose **Search and reference data**. Close the Settings tab to
return to your work.

To change how the Progression graph scrolls, open **Settings → Navigation**
or choose **Graph controls and shortcuts** on the graph. Start with
**Automatic**. If your mouse wheel pans when you want to zoom, choose
**Mouse**. Choose **Trackpad** to pan by scrolling and zoom by pinching.
These settings apply in Progression and fullscreen. Scrolling over a graph
inside a record still moves the page. Atlas saves your choice locally.
A different browser profile or local service port starts with its own setting.

Each Atlas build pins a Foundry PF2e revision. After installing a build with
a different pin, confirm **Apply bundled reference data** to prepare that
build's reference data. Use **Check and repair reference data** to check the
current pin and prepare any missing assets. Atlas keeps your selected record
and drafts open. If the reference data changed while Search was open, use
**Refresh results** when prompted to read from the new version. For a custom
source, use the Atlas CLI to maintain its reference data.

On macOS, use **File → New Tab** (⌘T) or **File → New Window** (⌘N) to open a fresh
Search view. Command-click, middle-click, or choose **Open Link in New Tab**
from an Atlas link’s context menu to open its destination in a background tab.
All windows and tabs share the local workspace and service with a compatible
`atlas web` session. Choose **Quit PF2e Atlas** to release the app’s connection
to the service.

Use the **Back** and **Forward** arrows beside Theme or the commands in **View**
to revisit pages in the active workspace tab. On macOS, use two-finger trackpad
swipes or **⌘[** and **⌘]**. On Windows, use **Alt+Left** and **Alt+Right**.
On macOS, reloading or reconnecting starts a fresh history at the current page.

Press **⌘F** on macOS or **Ctrl+F** on Windows to find text on the current
page. In a running encounter, try **Speed** or **Fortitude** to bring that
statistic into view. Use the arrows to move between matches and **Esc** to
close Find. On macOS you can also choose **Edit → Find…**.

Use **View → Zoom In**, **Zoom Out**, or **Actual Size** to scale the entire
view. Atlas saves one zoom level for all windows and tabs.

Use the link icon in an entity header, or choose **Edit → Copy Atlas Link**
for the page's main entity. On a list page, the Edit menu copies the list link.
Use the reader's icon to copy the record link. The menu item becomes available
when the entity loads.

Paste into a rich-text editor for a linked entity name or into a plain-text
field for the `pf2e-atlas://v1/…` URL. Atlas links continue to work if the local
service moves to a different port. Saved list and encounter links use stable
keys and require that entity in the active workspace. In the browser, the same
icon copies the entity's web URL. On a journal page, **Copy page link** copies
the exact page. An updated desktop build can open those page links. Existing
whole-journal links still open the journal.

Opening a record link from another app goes to the standalone record page.
An existing tab on that page is selected. Search and list previews stay in their
own tabs. On macOS, you can also use `atlas open '<link>'`. Atlas opens a new tab
in the most recently active window when the page is not open, or opens a window
directly to the destination.

On macOS, open **Settings → Terminal** to link the bundled command at
`~/.local/bin/atlas`, or select **Choose bin folder…** to use another
existing directory. During setup, use **PF2e Atlas → Terminal and Agent Access**.
Atlas asks for confirmation before replacing an existing executable. If the folder is already
on your shell's PATH, check that `command -v atlas` resolves to the path shown
by the app. The command continues to work when the app is closed. Use
`atlas open` or `atlas open '<link>'` to open the app from the terminal.
Replacing the bundle at the same path keeps the link working. If you move the
bundle, remove the old link after checking where it points, then enable the
command again from the new location.

## Startup appearance

Follow the [shared theme roles](../web/atlas-ui/docs/theme-design.md#choosing-a-role).
`prepare-bootstrap.mjs` projects the web palette into setup and the injected
opening cover. Regenerate with `node desktop/prepare-bootstrap.mjs` from the
repository root. Check both schemes and the handoff when the stored appearance
differs from the system preference. Keep the canvas in `bootstrap/opening.css`,
`src-tauri/src/tab_links.js` and `src-tauri/src/appearance.rs` aligned with the
shared background. Opening and setup progress use the control accent. Run
`node --test desktop/bootstrap.test.mjs desktop/release-config.test.mjs` from
the repository root to check the startup mirrors.

## Test with a disposable workspace

The debug build accepts an alternate home for Atlas subprocesses. Use an empty
directory to exercise setup from scratch, or a disposable copy of a stopped
workspace to test upgrades. Quit the app before switching between test homes.

```sh
test_home="$(mktemp -d)"
open -n 'target/debug/bundle/macos/PF2e Atlas.app' \
  --env "ATLAS_PILOT_HOME=$test_home" --env "PATH=/nonexistent"
```

Use the same `HOME` when you invoke the bundled CLI to test service sharing or
standalone commands. See the
[desktop service boundary](../docs/architecture/decisions/0029-local-web-app-boundary.md#macos-desktop-host)
for ownership and transport details.

For changes to selection, setup or channel switching, build the host and
bundled CLI together. Their private requests and receipts must agree on the
version in [atlas-desktop-protocol](../crates/atlas-desktop-protocol/src/lib.rs).
Keep the launcher's input pipe open while testing a lease. Closing it ends
that lease. An updater descriptor check needs no workspace, while an actual
switch checks both workspace locations. Test recovery against the exact
selection reviewed, including a change made between review and confirmation.

Run these checks from the repository root for CLI integration, startup
messages and bundle configuration. They leave the app closed.

```sh
cargo test --locked -p atlas-cli --no-default-features --test desktop
node --test desktop/bootstrap.test.mjs desktop/release-config.test.mjs
```

### macOS native smoke

On a graphical Mac, run the smoke tests for startup, setup, recovery, and
reference maintenance in background Atlas windows. Build the debug bundle
with `sh desktop/bundle-macos.sh` to generate its smoke receipt.

```sh
node desktop/smoke-macos.mjs --background
```

The runner checks the debug bundle and bundled CLI before opening windows.
Each case uses a separate debug app copy and disposable workspace. The
background suite runs `selector`, `normal`, `retry`, `preflight`, and
`reference`, and reports the checks each case exercised.
To verify activation and window order, leave a regular app window large
enough to overlap Atlas in front and use `--observe-window-order`. Keep that
window open and active during the observation. Pass the bundle path and
scenario to run a focused check.

```sh
node desktop/smoke-macos.mjs --background --observe-window-order 'target/debug/bundle/macos/PF2e Atlas.app' selector
```

Use foreground coverage for the complete suite, including native menus,
keyboard focus, tab selection, history, and macOS link activation. Give the
user a heads-up before foreground testing on their desktop, or use an
available isolated graphical session.
The existing no-flag invocation also runs the foreground suite.

```sh
node desktop/smoke-macos.mjs --foreground
```

The smoke tests use one local fixture record. They verify setup opens Search
in the same native window and force a failed render and a failed readiness check to verify
that retry opens the requested record in that window. Each case runs offline and
pauses after the keyword commit, then cancels from Search & data in Settings and
verifies that editing is available again. A separate managed-source fixture
opens Settings from two workspace windows, checks that both use the same
Settings window, and exercises cancellation, a no-op check and reference
publication. The link scenario sends real macOS URL
events to an isolated app bundle. It checks a cold launch, a warm open with the
same record in a Search preview, and reuse of the standalone record tab.
Embedding generation is skipped.

On a Mac with a trackpad, test both horizontal swipe directions and cancel a
partially completed swipe. Repeat from Search and from a scrolled record.
Check Back at the first page after startup retry. With a dirty character open,
try repeated inputs while the discard prompt is open, then keep editing and
verify the route and draft are still present. On Windows, exercise the header,
View menu and Alt shortcuts in the focused tab after switching windows and
tabs.

## Qualify Windows updater transitions

After pushing a candidate branch, run the disposable native updater rehearsal
with the GitHub CLI. Replace `BRANCH` with that branch:

```sh
gh workflow run windows-desktop.yml --ref BRANCH -f qualify-updater=true
```

This optional workflow builds test installers with disposable updater signatures
and serves them over local HTTPS on a fresh Windows runner. It drives the installed
app through WebView2, verifies that NSIS replaces both the host and CLI after
the old processes exit, and checks separate-copy startup and refusal after
database identity or migration-history changes during installation.
The direct upgrade starts from the published November 23, 2026 nightly. With
its CLI locked, the candidate installer must preserve the previous package.
The in-app handoff exercises a shared terminal lease, an unanswered window, a
pending save, cancellation with the draft retained, and confirmed discard.
A second handoff locks the bundled command at installer startup, resumes the
previous build with its pending selection, and retries from Settings.
The separate-copy case exercises tab shortcuts, draft navigation, selected-text
search, protocol links and delivery across a managed service restart in WebView2.

Two recovery cases use the pending-switch format from Atlas 0.1.0 with compatible
workspaces created by the candidate CLI. Each starts with the separate copy
selected and different saved lists in the two workspaces.

- **Missing target.** Resume the previous workspace and retry the expired
  Nightly. The local feed must return 404 for that exact manifest. Cancel the
  switch, restart and review the available Nightly without installing it.
- **Missing previous build.** The fixture checks that the previous Nightly is
  absent from the local feed. Install a newer disposable Stable in place and
  choose **Open my separate workspace**. Atlas checks the installed build
  locally without downloading the previous installer.

Both cases check the app and bundled CLI default across restart and compare
saved-workspace exports for both copies. They exercise recovery with the older
selection format on current data. The predecessor case covers schema upgrade.

The test installer uses a guarded restart worker to preserve its isolated data
and browser-profile paths. It exercises target startup admission; it does not
qualify NSIS's ordinary `RunAsUser` restart environment. The default installer
workflow and published packages use their normal restart path.

Inspect the run's `windows-updater-qualification-*` artifact for screenshots,
process/digest checks and refusal evidence. A passing run includes `result.json`
with the candidate commit and all seven cases completed. Check
`missing-target/recovery.json` and `missing-previous/recovery.json` for the 404
source and matching before and after digests. The artifact excludes signing
keys, workspace exports and databases. The scripts require a disposable GitHub
Actions runner and refuse a runner with existing Atlas data or a running Atlas app.

### Updating the Windows installer template

The Windows NSIS template follows the Tauri CLI version in `package-lock.json`.
The Atlas changes keep previous files during an upgrade and stage the full
payload before committing it. Compare the template against its pinned upstream
source when updating Tauri. From the repository root in PowerShell, run

```powershell
$upstream = Join-Path $env:TEMP 'tauri-2.12.4-installer.nsi'
Invoke-WebRequest https://raw.githubusercontent.com/tauri-apps/tauri/tauri-cli-v2.12.4/crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi -OutFile $upstream
Get-FileHash -LiteralPath $upstream
git diff --no-index -- $upstream desktop/src-tauri/installer.nsi
```

The pinned source has SHA-256
`d00089d3b1a2c4a30d7b6e098079100cb8f25e980f84d4515aca4597b95e967d`.

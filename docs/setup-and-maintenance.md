# Setup and maintenance

Use this guide to update reference content, check setup problems, back up your
saved work, or remove downloaded files.

## Update reference data

Run setup after installing Atlas and after upgrading to a newer version:

```bash
atlas setup
```

Setup prepares the reference content supported by your installed Atlas version.
It keeps your saved lists and encounters and reuses search data where possible.
Standard English setup downloads precomputed embeddings when it needs vectors for
a requested search model. Atlas also downloads the model weights for searches
when they are missing.
Restart any running `atlas web` command after upgrading Atlas to use the new version.

## Check a setup problem

Check what Atlas needs without downloading or changing anything:

```bash
atlas setup --check
```

Follow the reported action. If setup was interrupted, rerun `atlas setup` to
resume it. You may need to wait until an update finishes before using Atlas again.
Do not delete your workspace to resolve a setup error: it contains your saved work.

If the precomputed embeddings are unavailable, retry setup. To generate the
missing embeddings on your computer instead, run
`atlas setup --build-embeddings-locally` with the same setup options.
The desktop setup window also offers **Build embeddings locally**. Generating
embeddings locally can take an hour or longer.

If you set a locale, use letters A–Z or a–z, digits and hyphens. To repair an
invalid saved locale, run `atlas setup --locale en` or specify another available
catalog. A valid request survives an interrupted download. Invalid locale or
batch-size settings leave the previous request intact. The embedding batch size
must be positive whenever the workspace requests any search model, including
models retained from earlier setup.

If setup names a missing or unreadable source pack, restore that folder and rerun
setup. For a custom source, remove its manifest declaration only when you intend
to remove that pack's reference content. Atlas keeps the previous reference
content available after a discovery failure. A readable empty pack is valid.
Successful rebuilds report admitted, partial, quarantined and excluded source
counts; JSON output includes excluded file paths and reasons under
`build.admission.exclusions`.

### Upgrade an older prerelease workspace

The current Atlas upgrades workspaces from schemas 42 through 57 in place. Choose **Update
workspace** in the macOS app or run `atlas setup` in the terminal. Close other
Atlas desktop and `atlas web` sessions for that workspace first. For an older
schema, download the CLI archive for your platform from the
[schema 42 predecessor release](https://github.com/e-kosten/pf2e-atlas/releases/tag/fixtures/schema-42-predecessor/v1).
Extract it to a separate directory and run `atlas setup` (or `atlas.exe setup`
on Windows) using that executable and the workspace path. After it reaches
schema 42, switch to the current Atlas and run setup again.

The progression update requires the source files to rebuild reference data.
Setup reuses compatible embeddings. Older Atlas versions cannot open an
upgraded workspace. If reference preparation stops after the schema upgrade,
restore any missing source files and run `atlas setup` again.

Before changing the schema, Atlas retains one saved-state archive beside the
database at `workspace.sqlite.upgrade-archive.json`. It includes saved lists,
characters, parties, encounters and the requested reference configuration.
Reference data and embeddings stay in the workspace. Atlas reads and checks
the new archive before replacing the previous one. If capture or validation
fails, Atlas leaves both the database and the previous archive in place. If
migration fails after capture, the database rolls back and the new archive
stays available.

To recover saved work, follow the
[workspace restore procedure](cli-examples.md#back-up-and-restore-saved-workspace-data)
with the upgrade archive and a separate database path.

If your old version stored reference and saved state in separate files, follow
the reported error and keep those files for recovery.

## Manage search models in Atlas Desktop

On macOS, open **PF2e Atlas → Settings…** (⌘,) and select **Search & data**.
On Windows, open **Settings** (Ctrl+,) and select **Search and reference data**.
**Search models** lets
you keep BGE Base, EmbeddingGemma, both, or keyword-only search. Choose a
default and select **Apply**. Automatic uses the only installed
model, or BGE Base when both are installed. Similar records needs a model.

Adding or removing models keeps browsing and the previous search index available
during preparation. Editing pauses until setup finishes. Reference data must
match the bundled version before changing which models are installed. You can
change the default among usable installed models without rebuilding the index.
An open search keeps its selected model until you submit a new search or
choose to rerun it. A model specified in a link or your Search settings takes
precedence over the workspace default.

On macOS, select **Terminal** in Settings to link the bundled command at
`~/.local/bin/atlas` or choose a custom bin folder. Run `command -v atlas` to see
which command your shell uses. On Windows, **Terminal access** in Settings
provides the PowerShell command for the bundled CLI.

## Run setup without downloads

To rerun setup using files already on your computer:

```bash
atlas setup --offline
```

This flag controls setup's downloads. Normal local searches use the data you have
already prepared. Offline setup cannot fetch missing source, query models, or precomputed embeddings.

## Data locations

Atlas stores reference data, saved lists and encounters in `workspace.sqlite`.
These are the default locations:

| System | Workspace file | Downloaded source and model folder |
| --- | --- | --- |
| macOS | `~/Library/Application Support/pf2e-atlas/workspace.sqlite` | `~/Library/Caches/pf2e-atlas/` |
| Linux | `~/.local/share/pf2e-atlas/workspace.sqlite` | `~/.cache/pf2e-atlas/` |
| Windows | `%LOCALAPPDATA%\pf2e-atlas\workspace.sqlite` | `%LOCALAPPDATA%\pf2e-atlas\` |

`~` means your home folder. On Windows, paste `%LOCALAPPDATA%\pf2e-atlas` into
File Explorer's address bar. On Linux, `XDG_DATA_HOME` and `XDG_CACHE_HOME` replace
`~/.local/share` and `~/.cache` if you have configured them.

On Windows, downloads and the workspace share a parent folder. Use the
[cleanup commands](#remove-downloaded-files) to remove downloads while keeping
your workspace.

Downloaded source and models can be fetched again. Your workspace contains saved
work that cannot be recovered by downloading reference content again.

## Back up and restore your workspace

Before testing a nightly or switching to an older Atlas version:

1. Stop `atlas web` with Ctrl+C and wait for all other Atlas commands, including
   agent lookups and setup, to finish.
2. Find `workspace.sqlite` using the table above. If you use `--index`, use that
   file's name and location for the remaining steps.
3. Copy the database file and any accompanying files whose names begin with its
   filename into a separate backup folder. For the default workspace, these are
   `workspace.sqlite` and any files beginning with `workspace.sqlite`. Keep the
   files together and leave the originals in place. Record the output of
   `atlas --version` alongside the backup.

The backup contains reference data as well as your lists and encounters. You do
not need to copy downloaded source or models. Keep Atlas stopped until copying
finishes so the files describe the same point in time.

To restore, stop all Atlas commands again. Move the current database file and its
accompanying files into a separate folder, then copy the backed-up files into
their original location, using the same filenames. Start with the Atlas version recorded for that
backup. Restoring returns your saved work to the point when the backup was made.
Switching executables alone does not undo changes to your workspace.

## Remove downloaded files

First preview what would be removed:

```bash
atlas setup clean --all --check
```

To remove those downloaded source and model files:

```bash
atlas setup clean --all --yes
```

Use `--embeddings` instead of `--all` to select only model files, or
`--source-checkout` to select only the downloaded PF2e source. `--check` always
previews without removing anything. Removing both caches requires `--yes`.

Keep installation options such as `--locale` and `--embedding-batch-size` off
cleanup commands. Atlas refuses cache paths that overlap the selected database
or either managed workspace, even with a custom `--index`.

Cleanup keeps your workspace, lists and encounters. Searching by meaning needs
the model files; run `atlas setup` to download them again when needed.

## Uninstall Atlas

Remove the `atlas` executable from the location printed by the installer. Your
workspace remains at the location above. Cache cleanup and uninstalling the
executable do not remove your saved work.

## Advanced: choose other locations

Use these options when you need a different workspace or cache directory:

- `--index /path/to/workspace.sqlite` selects a workspace for the command.
- `--embedding-cache-path /path/to/hf-models` selects the model cache.
- `--source /path/to/pf2e` selects the source checkout for setup. Atlas does not
  update that checkout; use the supported PF2e version or setup reports a mismatch.

`--path-mode global` is the default and uses the locations above. Contributors
can use `--path-mode repo` inside a repository checkout for `.atlas/workspace.sqlite`,
`.cache/pf2e/<supported-commit>` and `.cache/hf-models`. See
[development setup](development/setup-and-preview.md) before preparing a development
workspace. Setup remembers its source, language and selected models for later runs.

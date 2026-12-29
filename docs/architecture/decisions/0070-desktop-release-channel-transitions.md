# ADR0070 Desktop release channel transitions

## Decision

Atlas Desktop follows the channel of the installed build. A user may explicitly
review and install a different channel. A pending return to Stable records the
intended workspace and whether checking for Nightly updates should continue. Desktop
preferences and pending switch recovery live in one versioned, atomically
updated configuration file outside SQLite.

The existing workspace is the initial default. A separate managed workspace is
an opt-in snapshot with a new identity. Runtime owns the two fixed managed paths
and one versioned, atomically replaced selection/journal in application-data
storage beside the workspaces. The lightweight desktop protocol owns its closed
messages; the host reads and saves them through the bundled CLI with revision
comparison and a short configuration lock. There is no mirrored desktop-only
selection. Ordinary probes resolve only the active path. Switching and cleanup
also check the inactive location. Protected recovery of the original requires
the observed selection to match under the lock, including file absence or the
exact malformed contents reviewed. Unsupported or unreadable files and pending
transitions cannot be overwritten through this path.

Desktop and current-version global CLI commands follow the same committed
selection. Explicit paths and repository mode take precedence. The host pins
its selected path for all subprocesses, including setup, so an already running
app cannot silently move to a different workspace. A switch commits the shared
selection only after the expected target build has opened the reviewed workspace
service successfully. Pending installation, setup refusal or resuming the previous
build leaves the prior default intact. Existing CLI processes retain their paths.
A missing selected workspace or invalid configuration fails closed; explicit
paths and protected native recovery remain available.

The copy is durable and can remain selected on Stable. The original workspace is
preserved. Repeated switches can reopen the other retained workspace, with clear
reuse wording rather than promising to make a fresh copy. The selection is
independent of the release channel. Older standalone binaries cannot honor this
new setting and require an explicit path or upgrade.

The existing publisher key authenticates both the updater package and a
detached descriptor that binds its digest and release identity to the
packaged CLI's migration ledger. Storage authenticates workspace history using
the same comparison it uses at ordinary startup. A matching older prefix
permits a supported upgrade subject to the existing migration validation,
backups and recovery. Historical releases without proof remain eligible for
ordinary primary-workspace updates.

The host records a reviewed destination before installing. The incoming build
checks the expected release and workspace identity under storage admission
before routing probes and setup, and commits selection after the workspace
service starts successfully. Before recording an installation on Windows, the
host pauses native input, collects a draft report from every product window
and requests confirmation before discarding edits. A missing report, pending
save or independent bundled CLI session postpones the handoff. NSIS stages
the host, CLI and runtime together and keeps the previous files until every
replacement succeeds. Startup repeats admission to handle a concurrent change during
that handoff. Protected bootstrap recovery is available before a workspace
service starts. A user who resumed the previous app may cancel a pending
switch. The host checks the approved selection revision and serializes cancel
with claiming a retry. In protected startup, a user can explicitly direct a
replacement build to the previously committed workspace, or opt into the
original copy. Admission uses the installed build's migration ledger and
verifies workspace identity again at launch. The pending record is cleared
only when that recovery route has opened its workspace service.

## Consequences

A compatible channel switch can continue the same active campaign. A separate
workspace remains available across installs. Workspaces may diverge through independent
edits. The recovery archive remains available for explicit saved-data transfer
into an empty workspace. Installing a different binary manually uses that
build's startup checks and configuration capabilities.

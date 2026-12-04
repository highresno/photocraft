# Magnus's PhotoCraft

This is a personal version of PhotoCraft, used by one person (Magnus). It follows the original
at its own pace; see `UPSTREAM.md`.

## Rules for AI agents here

`AGENTS.md` is upstream's file and describes how the code is organised; keep it unchanged so
syncs merge cleanly. Its process rules (claims, upstream issues, RFCs, CI, pull request etiquette)
are for the storytold project, not for this repository. Here:

- Magnus is the operator and decides. Iterate fast; small direct commits are fine.
- Do not open issues or pull requests on `storytold/*` unless Magnus asks.
- GitHub Actions are switched off for this repository. Builds happen on Magnus's own computer.
- Our changes should live in as few, clearly marked places as possible (`// fork:` comments), so
  upstream syncs stay easy.
- Every sync with upstream is logged in `UPSTREAM.md`.

## Running from source (fastest way to see a change)

On Windows (PowerShell), from the repository folder:

```powershell
.\scripts\fork\dev.ps1
```

It runs `cargo run -p photocraft -- --new-instance` with the dev profile (dependencies optimised,
our crates built quickly), and its own settings folder so it never touches the installed app.

## Updates: main and experimental channels

The app checks **only** `highresno/photocraft` releases (code: `crates/ui-egui/src/fork_updates.rs`,
marked `// fork:` where it plugs in). Upstream's own updater would otherwise offer storytold's
builds and replace this version.

- **main** channel: normal GitHub releases, published from the `main` branch.
- **experimental** channel: GitHub prereleases, published from the `experimental` branch. A copy
  on this channel is offered whichever release is newest, main or experimental.
- A build follows the channel it was published on. To try the other channel on one run, start it
  with the environment variable `PHOTOCRAFT_UPDATE_CHANNEL=experimental` (or `main`).
- When an update is offered, the release notes open in a window beside the update prompt, so you
  read them before choosing Update.

### Publishing an update (on Magnus's PC, no GitHub Actions)

```powershell
git switch experimental        # or main
.\scripts\fork\publish.ps1 -Channel experimental -Notes "What this build is for"
```

The script refuses to run on the wrong branch or with uncommitted work, picks the next version
number, writes the release notes from the commits since the last release, builds and packages
(`packaging/windows/package.ps1`), tags, and uploads the release with `gh`. `-DryRun` shows the
version and notes without building.

Version numbers: upstream `X.Y.Z` becomes `X.Y.(Z*1000+n)` (0.23.1 → 0.23.1001, 0.23.1002, ...),
one counter for both channels. They are plain version numbers, so the installers and the
updater's own comparisons work unchanged.

First install: download the `-portable.zip` (or the `.msi`) from the newest release on
https://github.com/highresno/photocraft/releases. After that, Help ▸ Check for Updates (and the
check at start) keeps it current.

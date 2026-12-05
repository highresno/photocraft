# Magnus's PhotoCraft

This is a personal version of PhotoCraft, used by one person (Magnus). It follows the original
at its own pace; see `UPSTREAM.md`.

## Rules for AI agents here

`AGENTS.md` is upstream's file and describes how the code is organised; keep it unchanged so
syncs merge cleanly. Its process rules (claims, upstream issues, RFCs, CI, pull request etiquette)
are for the storytold project, not for this repository. Here:

- Magnus is the operator and decides. Iterate fast; small direct commits are fine.
- AI work always goes to `experimental` (direct commits or pull requests against it). Never push
  to `main` unless Magnus asks; see "Merging to Stable" below.
- Commit messages are Magnus's release notes: the update popover shows each commit's first line.
  Write it as one short plain-English sentence about what he will notice in the app ("Ctrl +
  right-drag changes brush hardness"), not about code ("hr_update: refactor poll"). Split work so
  each commit is one noticeable change; put technical detail in the commit body.
- Keep `experimental` linear: rebase on `origin/experimental` before pushing (`git pull
  --rebase`), never merge it into your branch, so no merge commits reach the history. (The
  popover hides merge commits and `[skip ci]`-style tags anyway.)
- Do not open issues or pull requests on `storytold/*` unless Magnus asks.
- GitHub Actions are switched off for this repository. Builds happen on Magnus's own computer.
- Our changes should live in as few, clearly marked places as possible (`// fork:` comments), so
  upstream syncs stay easy.
- Every feature or change Magnus asks for gets an entry under "Local changes" in `UPSTREAM.md`
  (what, why, files, what to do on sync), in the same commit. Every sync with upstream is logged
  there too.

## Running from source (fastest way to see a change)

On Windows (PowerShell), from the repository folder:

```powershell
.\scripts\fork\dev.ps1
```

It runs `cargo run -p photocraft -- --new-instance` with the dev profile (dependencies optimised,
our crates built quickly), and its own settings folder so it never touches the installed app.

## Updates: the round button (Stable and Experimental)

Magnus's standard update system. The round button at the right end of the title bar, next to the window controls,
opens the Updates popover. Two channels:

- **Stable** follows `main`. **Experimental** follows `experimental`, where all AI work lands.
- Experimental checks every 15 seconds (`git ls-remote`, no API quota), Stable at start and every
  6 hours. A new change shows a dot on the button and a toast.
- **Update and restart** builds on this PC: fetch the branch into the update checkout, build
  only what changed (`cargo build --profile hr`, incremental), run the new build's `--version`,
  stage it, close the app, and the launcher swaps the build in and starts it. Tens of seconds
  for a small change; the first build after a big upstream sync takes minutes.
- Crash on launch: the new build must write its health marker within 30 seconds; if not, the
  launcher puts the previous build back, starts it, and flags the commit. The app reports it as a
  GitHub issue in `highresno/photocraft` (with the log), where the AI reads it. A failed build is
  reported the same way, and the app stays on the build it has.
- Each channel has its own settings: Stable uses `%APPDATA%\Photocraft` (the normal place),
  Experimental `%LOCALAPPDATA%\PhotoCraftHR\data\experimental`, copied from Stable at its first
  start. Experimental never writes to Stable's settings.
- Help > Check for Updates opens the popover. The original PhotoCraft updater (GitHub releases,
  `craft-update`) is switched off.

Code: `crates/ui-egui/src/hr_update/` (engine and popover), `apps/photocraft-hr` (launcher and
swap helper), `[profile.hr]` in `Cargo.toml`, and the `// fork:` lines that plug them in
(`lib.rs`, `app.rs`, `app/frame.rs`, `panels/title_bar.rs`, `updates_ui.rs`,
`apps/photocraft/src/services.rs`, `apps/photocraft/src/main.rs`).

### Layout on Magnus's PC

`%LOCALAPPDATA%\PhotoCraftHR`: `src\` (the checkout the button builds; never edit it),
`target\` (build cache), `app\current\`, `app\previous\`, `photocraft-hr.exe` (the Start
menu and desktop shortcut "Photo" points here), `state.json`, `health\`, `logs\`.

One-time setup, or to refresh the launcher after it changed (PowerShell):

```powershell
irm https://raw.githubusercontent.com/highresno/photocraft/experimental/scripts/fork/setup.ps1 | iex
```

Test hooks: `PHOTOCRAFT_HR_EXPERIMENTAL_BRANCH` / `PHOTOCRAFT_HR_STABLE_BRANCH` point a channel at
another branch, for end-to-end tests on a scratch branch.

### Merging to Stable (only when Magnus asks)

Tag the old `main` as `stable-YYYYMMDD-HHMM`, merge `experimental` into `main`, check that `main`
builds, push both, and tell Magnus the tag. The tag is for rolling back on request.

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

## Consistency rules (Magnus's app principles)

Magnus renames things as the app grows and wants it to feel like one system. Every agent follows
these, whether or not it has the "magnus-app-principles" skill:

- **UI names are not code names.** Code keeps the generic, stable name (`mask`, `effect`,
  `Shape`); what Magnus sees comes from ONE table, `crates/ui-egui/src/hr_labels.rs`. A rename is
  a row there plus a row in `GLOSSARY.md` (old name kept under "Old UI names"). Don't rename
  identifiers, command ids or settings keys for a UI rename. Add glossary rows for what you touch.
- **Names and search aliases (standing rule).** A feature's shown name and its other names live
  in ONE row of `FEATURES` in `hr_labels.rs`: the command id (the code name, never renamed), the
  name Magnus sees when it differs from the code's label, and search aliases. When you add or
  touch a feature that other apps (Photoshop, Illustrator, After Effects, Blender, Figma…) call
  something else, add those names as aliases in the same commit. On a rename, change `name`: our
  old name goes (it is not kept as an alias), other apps' names stay. Search (Ctrl+Space) ranks an
  exact alias like an exact name, above loose letter matches. Lists of features (the vector
  effects: `panels/hr_vector_fx_list.rs`) hold command ids, never names, so a name is written once.
- **Everything is in Search (standing rule).** Every user-facing feature must be found by Search
  (Ctrl+Space): a command, tool, panel, effect or mode. Register a new engine command module in
  `crates/engine/src/cmd/hr_registry.rs` (never directly in `cmd.rs`); Search then lists it by
  itself, with its path from `PLACES` in `crates/ui-egui/src/hr_search.rs`. Only a step that a
  tool, panel or drag runs with its own params goes in `INTERNAL` there, with the reason. A
  feature that needs a panel's choices to run from Search gets an arm in `hr_search::invoke`
  (open its dialog or panel). A UI-only switch (a mode, a view) becomes a shell command
  (`SHELL_COMMANDS`, empty menu path when it has no menu place). Add other apps' names as aliases.
- **Effects work the same everywhere (standing rule).** Every effect (pixel effect, layer effect,
  vector effect) must work on a pixel layer, a Vector layer and one shape inside a Vector layer,
  be draggable between them, and update at once, unless it truly can't (vector effects don't go
  on pixel layers). What you build for one kind of effect, build for the others too. A new effect
  joins the lists in `crates/engine/src/cmd/fx_layer_cmds/hr_everywhere_tests.rs`; one that can't
  work somewhere is listed there with the reason. Use the native version per layer kind where it
  exists (`hr_vector_native.rs`).
- **Same concept, same code.** Before building a dialog, menu, row, picker, panel or mask
  behaviour, look in `COMPONENTS.md` and search the app for something similar. Reuse it and add a
  flag or parameter for what differs; never a parallel copy. If you find two implementations of
  one concept, merge them (or list it for Magnus when it is big). If a feature must deviate from
  the existing pattern, say so to Magnus up front.
- **Tokens.** Colours, sizes, spacing, radii, fonts and icon sizes come from `theme::Tokens` and
  the shared metrics (`widgets/bar.rs`, the rows in `COMPONENTS.md`), never literals in a widget.
- **One place per thing, small files.** A rule, label, metric or behaviour lives in one place. New
  features get their own focused file; split a file past ~800 lines or when it mixes concerns.
- **Keep the maps current.** A new shared component gets a row in `COMPONENTS.md`, a new concept
  a row in `GLOSSARY.md`, in the same commit.
- **Feature areas (standing rule).** Every fork feature belongs to an area in
  `docs/fork/README.md`, documented like a plugin in `docs/fork/<area>.md` (files, hook points,
  data, how to remove it, how to build on it). A new feature or change updates its area's file in
  the same commit, and fork comments are tagged `// fork(<area>):` so `git grep` finds every hook.
- **Consistency check every ~10 merged changes** (with the build check): scan recent commits for
  new duplication, hard-coded labels, colours or sizes, and components that bypass
  `COMPONENTS.md`. Fix the small ones; list the big ones for Magnus.

## Running from source (fastest way to see a change)

On Windows (PowerShell), from the repository folder:

```powershell
.\scripts\fork\dev.ps1
```

It runs `cargo run -p photocraft -- --new-instance` with the dev profile (dependencies optimised,
our crates built quickly), and its own settings folder so it never touches the installed app.

## Updates: the round button (Stable and Experimental)

Magnus's standard update system. The round button at the bottom of the toolbar (in the title bar while no toolbar shows) opens the Updates popover. Two channels:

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
swap helper), `[profile.hr]` in `Cargo.toml`, and the `// fork(updater):` lines that plug them in
(`git grep -n "fork(updater"`). Every file, hook and removal step: `docs/fork/updater.md`.

### Layout on Magnus's PC

`%LOCALAPPDATA%\PhotoCraftHR`: `src\` (the checkout the button builds; never edit it),
`target\` (build cache), `app\current\`, `app\previous\`, `photocraft-hr.exe` (the Start
menu and desktop shortcut "Imagine" points here), `state.json`, `health\`, `logs\`.

One-time setup (PowerShell; since 2026-12-12 the update button also brings launcher changes, so
this is needed only on a new PC or to repair the install):

```powershell
irm https://raw.githubusercontent.com/highresno/photocraft/experimental/scripts/fork/setup.ps1 | iex
```

Test hooks: `PHOTOCRAFT_HR_EXPERIMENTAL_BRANCH` / `PHOTOCRAFT_HR_STABLE_BRANCH` point a channel at
another branch, for end-to-end tests on a scratch branch.

### Merging to Stable (only when Magnus asks)

Tag the old `main` as `stable-YYYYMMDD-HHMM`, merge `experimental` into `main`, check that `main`
builds, push both, and tell Magnus the tag. The tag is for rolling back on request.

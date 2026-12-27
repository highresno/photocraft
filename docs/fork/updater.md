# Update system and fork setup

Slug: `updater` · Code tag: `fork(updater)` · Last reviewed: 2026-12-12

## What Magnus sees

- **The round update button** at the very bottom of the toolbar, or in the title bar next to the
  window controls while no toolbar shows (Focus Mode, toolbar hidden, Home). 26 pt, a `rotate-cw` icon, an accent
  dot when a change is waiting, a progress ring on its edge while an update runs. Hidden in a
  plain `cargo run` (no update home). (UPSTREAM.md › Own update system; › Update button
  in the toolbar)
- **The Updates popover** beside the toolbar, growing upwards (under the button in the title bar): "Updates" + "Checked … ago", Stable | Experimental,
  a notice (build failed, offline, crashed) when there is one, then one body: "You're up to
  date" + Check for updates, "N new changes" (three newest + "and N older", which unfolds the rest) + Update and restart
  / Not now, a channel switch (Switch and restart), or the update's progress (Fetching changes,
  Building what changed with "N changed parts", Running quick tests, Restarting) + Cancel. A
  "Update history" row opens its own popover beside it (`history_ui.rs`): every stored update
  grouped by day, five commit lines each, "and N more" / "Show less". Experimental has
  "Update automatically". Esc or a click outside closes it. Help › Check for Updates opens it
  and checks at once.
- **Toasts** bottom right: "New change on Experimental" (View / Not now), "Updating in 3 seconds"
  (Stop) with automatic updates on, "A change is waiting" (Update and restart / Not now) when an
  automatic update meets unsaved work, "Updated to <hash>", "The update failed to build", "Update cancelled", "Back
  online".
- **Unsaved work**: Update and restart builds at once, also with unsaved documents (you keep
  working meanwhile); after the build, the app's own Save / Don't Save prompt asks per document,
  and the "Restarting" overlay comes only once all are answered. Cancel there keeps the app open
  and the build installs when the app closes. One question, not two (2026-12-12).
- **The launcher updates itself**: the button builds the launcher (`photocraft-hr.exe`) with the
  app, and a healthy new build puts a changed launcher in place. No `setup.ps1` run for launcher
  fixes (2026-12-12).
- **Crash rollback**: a new build that doesn't start healthy within 30 s is swapped back; the app
  shows "Crashed on launch / Going back to the previous version", a notice, and files a GitHub
  issue. A failed build is reported the same way and the app stays on the build it has.
- **Two channels, two settings folders**: Stable (`main`) uses `%APPDATA%\Photocraft`;
  Experimental (`experimental`) uses `%LOCALAPPDATA%\PhotoCraftHR\data\experimental`, copied from
  Stable at its first start. Experimental checks every 15 s, Stable at start and every 6 h.
- **The name Imagine** in the window title, taskbar, Home header, About, Save/Open file type,
  status bar, every message and the exe's Windows name; no PhotoCraft branding or upstream links
  anywhere (Help menu, About). Start menu and desktop shortcut "Imagine". (UPSTREAM.md › App
  name "Imagine"; › No PhotoCraft branding)
- **Aperture app icon** (six blades on a lavender tile) for the exe, installer, title bar and
  Home. (UPSTREAM.md › Aperture app icon)
- **One Imagine window**: files opened from Explorer open as tabs in the running Imagine, on both
  channels. (UPSTREAM.md › One Imagine window)
- **Preferences** has no "Automatically Check for Updates" (upstream's updater is off; the button
  checks by itself).

## Why

- 2026-12-04: Magnus iterates fast with AI and wants to see a change within seconds, never wait
  for GitHub builds or open GitHub, and never be "updated" back to the original. Upstream's own
  updater (`craft-update`, ArtCraft catalogue, storytold releases) must stay off.
- 2026-12-04: the standard look and behaviour is his `update-popover` skill (round button,
  copy, states, Update history). No help text, no version picker; accent only for the active
  channel, primary button, progress and the dot.
- 2026-12-04: a deliberate failure test once reached his real install and he thought the update
  system was broken: never test failures in `%LOCALAPPDATA%\PhotoCraftHR` or on his branches.
- 2026-12-05: two swap helpers once ran at once and left him without an app; the swap is now
  single (`swap.lock`) and the launcher heals a missing `app\current`.
- 2026-12-06: renamed "Photo" → "Imagine"; remove all PhotoCraft branding.
- 2026-12-07: one Imagine open at all times.
- 2026-12-08: the restart overlay must never cover the save prompt.
- 2026-12-12: one unsaved-work question, not two: the app's own save prompt is enough.
- 2026-12-12: the update button brings launcher changes too (`refresh_launcher`).

## How it works

**Update home** `%LOCALAPPDATA%\PhotoCraftHR` (`PHOTOCRAFT_HR_HOME`, set by the launcher for every
app it starts; the app's updater is active only when it is set): `src\` (the checkout the button
builds; never edit), `target\` (incremental build cache), `app\current|previous|staged|failed`,
`photocraft-hr.exe`, `state.json`, `health\<commit>`, `logs\` (`hr.log`, `build-<hash>.log`,
20 kept), `build_total`, `running.lock`, `swap.lock`, `instance\` (single-instance lock),
`data\experimental\`, `tools\ffmpeg\` (animation area), `shortcut-renamed-imagine` (marker).

**State** `state.json` (`engine::State`, read by the app and launcher; unknown fields kept):
`installed {channel, commit}`, `previous`, `selected`, `auto_update`, `flagged` (commits that
crashed on launch: never auto-installed again), `event` (`updated` / `crashed`, written by the
launcher, read once by the app), `history` (50 newest installs with their commit lines).

**App side** `crates/ui-egui/src/hr_update/`:
- `engine.rs` (no UI): `Channel` (branch + test hook env vars), `State`, `check` (`git
  ls-remote`, then fetch + `rev-list`/`log` when the head moved), `readable` (strips `[skip ci]`
  and `area:` prefixes), `run_job` (fetch → checkout → `cargo build --profile hr -p photocraft
  -p photocraft-hr --message-format=json` counting only non-fresh artefacts → `--version` smoke
  test → copy app and launcher to `app\staged` + `stage.json`), `refresh_launcher` (after the
  health marker: a changed `app\current\photocraft-hr.exe` replaces the one in the home; the old
  one is renamed to `photocraft-hr.exe.old`, removed at a later start), `report` (GitHub issue in `highresno/photocraft` through `gh`, once
  per open title), `rename_shortcuts` (old "Photo" / "PhotoCraft (Magnus)" → "Imagine", once),
  `prune`, and `ensure_ffmpeg` (owned by the animation area, only hosted here).
- `mod.rs`: `Hr`, the runtime (`PhotocraftApp::hr_rt`): timers per channel, health marker after
  4 s, the launcher's event, toasts, the job, restart (`photocraft-hr --swap`, then
  `ViewportCommand::Close` through the app's own unsaved prompt), `close_wait`. Entry points:
  `tick` (frame start), `open_and_check` (Help › Check for Updates).
- `history_ui.rs`: the Update history popover beside the Updates popover.
- `ui.rs`: `button_in_toolbar`, `button_in_title_bar` (fallback), `Place` (where the popovers open), `show` (popover, toasts, overlay). Buttons are
  the shared `widgets::primary_button` / `secondary_button` / `dialog_buttons`; toasts are
  `widgets/hr_toast.rs`.

**Launcher** `apps/photocraft-hr` (no workspace deps but `serde_json`): `photocraft-hr [files]`
heals `app\current` and starts it with the installed channel's settings folder
(`PHOTOCRAFT_CONFIG_DIR` for Experimental, copied from Stable the first time).
`photocraft-hr --swap` takes `swap.lock`, waits for `running.lock` (the app holds it), reads
`stage.json`, moves current → previous and staged → current, writes `state.json`, starts the new
build and waits 30 s for `health\<commit>`; without it, rolls back, flags the commit and writes
the `crashed` event.

**One window** `apps/photocraft/src/hr_instance.rs`: every build the launcher starts shares the
single-instance lock folder `<home>\instance`; a file opened straight on `app\current\photocraft.exe`
is handed to the launcher.

**Name** `APP_NAME` (`crates/ui-egui/src/lib.rs`) is the one place. `hr_app_name.rs` replaces
"PhotoCraft" with it in every translated string (`i18n.rs` hooks) and the status line.

**Setup** `scripts/fork/setup.ps1` (one pasted line): clone into `src`, `cargo build --profile hr`,
install, write `state.json`, make the "Imagine" shortcuts. `scripts/fork/dev.ps1` runs from source
with its own settings folder. `[profile.hr]` in `Cargo.toml`: release without LTO, incremental.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/hr_update/mod.rs` - runtime and logic; `engine.rs` - engine, tests;
    `ui.rs` - button, popover, toasts, dialog, overlay.
  - `apps/photocraft-hr/` - launcher and swap helper (`src/main.rs`, `Cargo.toml`).
  - `apps/photocraft/src/hr_instance.rs` - shared single-instance lock, hand-over; test.
  - `crates/ui-egui/src/hr_app_name.rs` - "PhotoCraft" → `APP_NAME` in shown text.
  - `scripts/fork/setup.ps1`, `scripts/fork/dev.ps1`.
  - `assets/app-icon/` (our files; README carries the `fork(updater)` note).
  - `FORK.md`, `UPSTREAM.md`, `CLAUDE.md` (fork rules and sync log).
- **Hook points in upstream files** (`git grep -n "fork(updater"`):
  - `Cargo.toml` - `[profile.hr]`.
  - `xtask/src/layers.rs` - `hr` crate exempt from layering.
  - `crates/ui-egui/src/lib.rs` - `APP_NAME`, `mod hr_app_name`, `mod hr_update`, `hr_rt` field.
  - `crates/ui-egui/src/app/frame.rs` - `hr_update::tick` (frame start), `hr_update::show`.
  - `crates/ui-egui/src/panels/title_bar.rs` - the fallback button in the far-end group; window title.
  - `crates/ui-egui/src/panels/toolbar.rs` - the footer with the button.
  - `crates/ui-egui/src/updates_ui.rs` - Help › Check for Updates opens our popover.
  - `crates/ui-egui/src/prefs/prefs_ui/fields.rs` - hides Automatically Check for Updates.
  - `crates/ui-egui/src/i18n.rs` - `tr`, `tr_ctx`, `tr_id`, `trn` through `hr_app_name`.
  - `crates/ui-egui/src/panels/chrome_ui.rs`, `canvas/canvas_overlay.rs` - status line renamed.
  - `crates/ui-egui/src/dialogs.rs` - About title and body without upstream blurb/links.
  - `crates/ui-egui/src/gpu_status.rs` - System Info first line.
  - `crates/ui-egui/src/menus/items.rs` - Help links to the original removed.
  - `crates/ui-egui/src/menus/native_menu.rs` - `APP_NAME` for the macOS app menu.
  - `apps/photocraft/src/main.rs` - `mod hr_instance`, original updater module kept off,
    window title, lock folder in `claim_single_instance`, hand-over to the launcher, a message.
  - `apps/photocraft/src/services.rs` - `check_updates: None`, `last_update: None`; "Imagine
    (*.pcraft)" file type names (also `services/tests.rs`).
  - `apps/photocraft/src/startup_report.rs` - start-failure text.
  - `apps/photocraft/build.rs` - ProductName / FileDescription "Imagine".
  - Not ours, but nearby: `canvas/start_screen.rs` (Home header, shell area), `crates/engine/src/hr_ffmpeg.rs`
    and `hr_damage_guard.rs` read `PHOTOCRAFT_HR_HOME` (animation / upstream-fixes areas).
- **Data and settings**: `state.json` and the update home above; Experimental's settings folder;
  env vars `PHOTOCRAFT_HR_HOME`, `PHOTOCRAFT_HR_STABLE_BRANCH`, `PHOTOCRAFT_HR_EXPERIMENTAL_BRANCH`,
  `PHOTOCRAFT_BUILD_SHA` (build-time commit, read by `build_info::git_sha`). No document fields
  and no preferences of our own; upstream's `general.automaticallyCheckUpdates` is only hidden.
- **Shared maps**: `GLOSSARY.md` rows "Imagine" and "Update button / Updates popover". No
  `hr_labels.rs` row (Help › Check for Updates keeps upstream's name). `COMPONENTS.md` row
  "Toast card" (shared with locks).

## Depends on / used by

- Uses: `widgets/hr_toast.rs` (locks area), `widgets/buttons.rs`, `widgets::bar::CONTROL_H`,
  `icons::paint`, the save prompt (`app.discard`, menus-prompts area), `has_unsaved_work`.
- Used by: the animation area (ffmpeg download hosted in `hr_update`), `hr_damage_guard` logs
  under the update home, the toolbar area (the button is the toolbar's footer).
- Removing this area breaks: Magnus's whole install and update path. Don't, unless he moves to
  another way of installing.

## Removing it entirely

1. Delete `crates/ui-egui/src/hr_update/`, `apps/photocraft-hr/`, `apps/photocraft/src/hr_instance.rs`,
   `scripts/fork/setup.ps1`, and the `[profile.hr]` block and the `hr` layers row.
2. Revert every `fork(updater)` hook line above to upstream (`git grep -n "fork(updater"`):
   `hr_rt`, the two frame calls, the button in the toolbar's footer and the title bar, the Check for Updates branch in
   `updates_ui.rs`, the prefs hide, the lock-folder and hand-over lines in `main.rs`; put
   `check_updates`/`last_update` back to upstream's updater only if Magnus wants storytold's
   releases.
3. For the name: set `APP_NAME` back to "PhotoCraft" or delete it with `hr_app_name.rs` and its
   i18n hooks; revert `build.rs`. For the icon: restore upstream's `assets/app-icon/`.
4. Check: `cargo check -p photocraft-ui-egui -p photocraft`, `cargo xtask layers`,
   `git grep "fork(updater"` returns nothing. On his PC the update home folder can then be
   deleted by hand.

## Building on it

- Copy, states and order follow the `update-popover` skill (`reference/engine-spec.md`); change
  the skill first when Magnus wants a different standard, then this app, then Vector.
- Logic goes in `mod.rs` (`Hr`) or `engine.rs` (blocking work, runs on threads); drawing in
  `ui.rs`. Use the shared buttons, toast and tokens; no own button styles.
- New state fields: add to `engine::State` with `#[serde(default)]`; the launcher keeps unknown
  fields because it edits `state.json` as JSON. A launcher change reaches his PC with the button
  (since 2026-12-12): it is built with the app and swapped in by the new build once it is
  healthy, so the swap that installs it still runs the old launcher's code. Keep `--swap`
  compatible with what older apps stage.
- Test with `cargo test -p photocraft-ui-egui --lib hr_update` and `cargo test -p photocraft --bin
  photocraft hr_instance`; end-to-end only in a scratch home and branch (test hook env vars).
- Every commit's first line is a release note in the popover: plain English, no prefixes.

## On sync

- Keep upstream's updater off whatever it becomes (`services.rs`), and our button in the title
  bar's far-end group. If upstream rebuilds the title bar or `frame.rs`, re-hook `tick`/`show`.
- New upstream strings with "PhotoCraft" are renamed through i18n automatically; new spots that
  show the name prominently use `APP_NAME`. Keep our icon files.
- If upstream changes `claim_single_instance` or `LaunchContext`, keep `hr_instance::lock_dir()`.
- Upstream's craft UI framework (#15449) replaced the title bar and i18n paths: a full tag merge
  would need these hooks redone by hand (see the upstream sync plan).

## Known weaknesses

- The popover draws with literal sizes (372 pt wide, 13/12/15 pt text, 34 pt rows) instead of
  tokens; it matches the skill's prototype.
- `report` needs `gh` logged in on the PC; without it failures are only logged.
- Crash detection is only "no health marker in 30 s"; a crash after start is not rolled back.

## History

- 2026-12-04: own update system, launcher, Aperture icon, name "Photo".
- 2026-12-05: single swap helper, heal; button moved beside the window controls, 26 pt.
- 2026-12-06: name "Imagine", no PhotoCraft branding, shortcut rename.
- 2026-12-07: one Imagine window.
- 2026-12-08: restart asks about unsaved documents first (`09af455`).
- 2026-12-12: area review: tags, `ui.rs` split (`ff6b3d2`), shared buttons (`e1bf0a5`), log and
  marker pruning (`4034885`), Automatically Check for Updates hidden.
- 2026-12-25: imagine always starts, also with damaged settings or after a failed swap
  (UPSTREAM.md › Fixes from the full app test).

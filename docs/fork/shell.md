# Window and theme

Slug: `shell` · Code tag: `fork(shell)` · Last reviewed: 2026-12-12

## What Magnus sees

- **One dark theme with UI Brightness.** Upstream's Studio (Dark), lightened. Preferences ›
  Interface › Appearance has one **UI Brightness** slider, 1 (darker) to 10 (lighter), default 5;
  it moves every surface and text colour together, live. View › Darken / Lighten Interface
  (Ctrl+Shift+F1 / F2) step it by one. No light mode, no other themes, no theme toggle in the
  title bar, no Window › Theme menu. Selected things show: the active dock tab is bright,
  underlined in the accent colour and joins its panel over a darker strip; selected rows
  (layers, channels, presets…) get an accent tint. (UPSTREAM.md › One dark theme)
- **Compact window buttons.** Windows minimize / maximize / close sit in 34 pt slots with a
  rounded 28 x 26 pt hover face (close turns red) and 9 pt glyphs; the whole slot still takes the
  click. (Compact window buttons)
- **Title bar order.** From the start: the app icon with the menus, the Pixel / Vector switch, the
  tool options, the layout tabs, the window controls (before them the update button while no
  toolbar shows it). No search button (Ctrl+Space), no theme toggle. The pieces belong to
  `menus-prompts`, `toolbar`, `panels` and `updater`; this area owns only the order. (Menus in the
  app icon, Layout tabs, Update button in the toolbar)
- **Home.** No side rail or heading: the app icon and name centred on top, then the New Document
  presets and Preset Details with Create, fixed at the top; only Recent (or the first-run drop
  area) scrolls, with its scrollbar at the window edge and the wheel working anywhere on Home.
  (Centred Home screen; Home: presets stay on top, Recent scrolls)
- **New Document.** Ctrl+N opens a "New Document" tab at once (Home in a tab) instead of a
  dialog; open documents keep their tabs beside it, unchanged in look. Four big cards: Clipboard
  (when an image is copied), Last used, Square 1024 x 1024, Full HD 1920 x 1080, then presets
  saved with **Add** beside the Name field (right-click › Delete). Click picks, double-click,
  Create or Enter makes the document; arrow keys move between cards; a newly copied image
  selects Clipboard when Imagine gets focus back. Closing another document from the strip keeps the New Document
  tab, also after its save prompt. (Short New Document dialog and Home presets;
  New Document tab on Ctrl+N; New Document tab keeps the tab look)
- **Background as a fill layer.** New documents get a Solid Color fill layer "Background" in the
  chosen colour (locked since 2026-12-10, see `locks`), not upstream's pixel Background.
  (Fill background in new documents)
- **Preferences apply instantly.** Every change applies and saves at once; one Close button.
  (Preferences apply instantly)
- **Canvas fills the window.** No scrollbars, no status bar row: a small pill at the canvas's
  bottom-left shows zoom %, size in px and mm, the px | mm switch and DPI (see
  `guides-fields-text`) and, on hover (or 2 s after a new message), mode, layers, status and jobs; a Fit on Screen icon at the bottom-right. Both stay inside the rulers
  (`rulers::content_rect`), never on top of them. Window › Status Bar hides both.
  (Canvas fills the window: no scrollbars, floating info)

## Why

- 2026-12-04: Magnus only uses one dark theme; other themes are clutter. The original was too
  dark and he could not see which tab or row was selected. 2026-12-06: he wanted a much bigger
  brightness range. **Do not bring back other themes, light mode or theme pickers.**
- 2026-12-05: native window buttons looked too big and old-fashioned.
- 2026-12-04/05: he only uses a few sizes and wants them one click away, Home less cluttered and
  branded. 2026-12-06: Ctrl+N should give a new tab right away. 2026-12-09: presets always on top.
- 2026-12-04: pressing Apply in Preferences felt old-fashioned; he navigates with mouse and
  keyboard only, so scrollbars and the status row just took canvas space.

## How it works

- **Theme.** `theme::FIXED_THEME = Some(Studio)` is the one switch: every place that would show a
  theme choice checks it (`app/prefs.rs` resolves to it, `appearance.rs` hides the rows and makes
  Darken / Lighten step brightness, `menus/items.rs` drops `window.theme.*`, `title_bar.rs` drops
  the toggle). `studio_tokens(kind, level)` blends a dark set and `studio_lightest` (step 10)
  with factor `f = (4 + 2·(level − 5)) / 9`, clamped to 10..248 per channel, so step 5 is the
  original look and every other step moves twice as far. The level lives in a static
  (`STUDIO_LEVEL`) set from the pref `interface.uiBrightness` by `sync_appearance` each frame.
  Selected markers: `row_selected` tint in `studio_lightest`, dock tab strip / label in
  `panel_docking.rs`, channel rows in `channels_panel.rs`.
- **Home / New Document.** `start_screen` lays out the fixed top (`render_start_top`: icon,
  `new_doc_ui::home_presets`) and a full-width scroll area for Recent. `home_presets` draws the
  dialog's `body` (cards from `fork_cards`, Preset Details, Add) plus Create, Enter and the
  clipboard re-read. The New Document tab is `ui.chrome.home = Some(document count)` (upstream's
  Home flag: it clears itself when the count changes); `hr_new_tab::strip` draws the tabs above it
  (`studio_strip` copies upstream's Studio tab look). `file.new` with no params opens the tab
  (`menus/invoke.rs`); with params it creates directly.
- **Fill background.** The dialog adds `"backgroundLayer":"fill"` in `command_params`; the engine's
  `file.new` builds the fill layer (`hr_model::locked_background`) when it is set. Default `pixel`
  keeps scripts, CLI and tests on upstream's Background.
- **Preferences.** `prefs_ui::apply_live` runs after each frame of the Preferences dialog and
  applies the draft once no field is being typed in and no mouse button is down.
- **Canvas.** `view_cmds::shows_scrollbars` returns false; `frame.rs` skips the status bar row;
  `canvas_overlay::show` draws the pill and Fit icon (called from `tabs.rs`).

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/canvas/canvas_overlay.rs` - floating info pill and Fit icon.
  - `crates/ui-egui/src/canvas/tabs/hr_new_tab.rs` - New Document tab and its tab strip.
  - `assets/icons/clipboard.svg`, `assets/icons/history.svg` - Clipboard / Last used card icons
    (rows in `icon_data.rs`).
- **Hook points in upstream files** (`git grep -n "fork(shell"`):
  - `ui-egui/src/theme.rs` - `FIXED_THEME`, `STUDIO_LEVEL`, `studio_level`, `set_studio_level`,
    `studio_tokens`, `studio_lightest`, the Studio arm of `for_kind`.
  - `ui-egui/src/app/prefs.rs` - theme resolves to `FIXED_THEME`.
  - `ui-egui/src/prefs/prefs_ui/appearance.rs` - `selected_theme`, `step_brightness`,
    `sync_appearance`, `AppearanceRows::matching`, `level_row` (shared with `layers-panel`'s Layer
    Stripes).
  - `ui-egui/src/prefs/prefs_ui/fields.rs` - UI Brightness row in Appearance.
  - `ui-egui/src/prefs/prefs_ui/dialogs.rs` - `apply_live`; `prefs_ui.rs` - module doc.
  - `ui-egui/src/dialogs.rs` - Preferences Close button, `apply_live` call, New Document widths.
  - `ui-egui/src/menus/items.rs` - no Window › Theme.
  - `ui-egui/src/panels/title_bar.rs` - control order, no search / theme toggle.
  - `ui-egui/src/panels/titlebar.rs` - `BUTTON_WIDTH`, `FACE`, Windows caption face and glyphs.
  - `ui-egui/src/panels/panel_docking.rs` - active tab strip and tab label colour.
  - `ui-egui/src/panels/channels_panel.rs` - selected channel tint.
  - `ui-egui/src/canvas/start_screen.rs` - Home layout (`HOME_COLUMN`, `HOME_MIN_SCROLL`,
    `render_start_top`, `render_start_recent`; upstream's rail and buttons kept with
    `allow(dead_code)` so syncs merge).
  - `ui-egui/src/panels/brand.rs` - `paint_icon` for Home.
  - `ui-egui/src/dialogs/new_doc_ui.rs` - `FORK_PRESETS`, `fork_cards`, `add_preset`,
    `delete_menu`, `Card::Saved`/`label`, `body` (cards, arrows, Add), `home_presets` (Create,
    Enter, clipboard), `command_params` (fill). Upstream's tabs/Saved/Save Preset kept as dead code.
  - `ui-egui/src/canvas/tabs.rs` - `mod hr_new_tab`, strip call, overlay call.
  - `ui-egui/src/menus/invoke.rs` - `file.new` without params opens the tab.
  - `ui-egui/src/canvas.rs` - `mod canvas_overlay`; `app/frame.rs` - no status bar row;
    `menus/view_cmds.rs` - `shows_scrollbars` false.
  - `engine/src/cmd.rs` - fill branch of `file.new` (tagged `shell, locks`);
    `engine/src/cmd/document_preset_cmds.rs` - validates `backgroundLayer`.
- **Data and settings**: pref `interface.uiBrightness` (u32 1..10, default 5;
  `engine/src/prefs.rs`, range in `prefs/validate.rs`). Saved New Document presets are upstream's
  `document.presets.*`. `file.new` param `backgroundLayer: "pixel"|"fill"`. Upstream's theme prefs
  (`appearanceMode`, `lightTheme`, `darkTheme`, `theme`, `favoriteThemes`) stay saved but are
  ignored. No document fields.
- **Shared maps**: `hr_labels.rs` FEATURES rows for `view.darkenInterface`,
  `view.lightenInterface`, `file.new` (search aliases). Tokens: all colours come from `Tokens`
  (overlay uses `hr_tokens::with_alpha`).
- **Tests**: `engine/src/tests.rs` `file_new_fill_background_is_a_locked_fill_layer`. Upstream's
  New Document / Preferences UI tests that click tabs, Save Preset or OK/Apply are `#[ignore]`d
  (area `upstream-fixes`).

## Depends on / used by

- Uses: `updater` (update button, app name, icon), `panels` (layout tabs, docking), `menus-prompts` (app icon menu),
  `toolbar` (Pixel / Vector switch, tool options in the title bar), `locks` (locked Background),
  `artboards` (artboard documents build their own Background), `colour` (compact picker for the
  custom background colour), `menus-prompts` (save prompt when closing a tab from the strip).
- Used by: every area (tokens and brightness), `layers-panel` (`level_row` for Layer Stripes).

## Removing it entirely

1. Theme: set `FIXED_THEME = None` and revert the `fork(shell)` lines in `theme.rs` to upstream's
   Studio tokens; revert `appearance.rs`, `fields.rs`, `items.rs`, `title_bar.rs` theme lines,
   `panel_docking.rs` and `channels_panel.rs` markers. Keep `interface.uiBrightness` in prefs (or
   drop it with its validate row; old settings files just carry an unknown key).
2. Window buttons: restore `BUTTON_WIDTH = 46.0` and upstream's Windows branch in `titlebar.rs`.
3. Home / New Document: delete `hr_new_tab.rs`, revert `tabs.rs`, `invoke.rs` (`file.new`),
   `start_screen.rs`, `new_doc_ui.rs` and the `dialogs.rs` widths to upstream; un-ignore the
   upstream tests. Drop the two icons and their `icon_data.rs` rows.
4. Fill background: remove the `fill` branch and its validation; the param can stay accepted.
5. Preferences: revert the `dialogs.rs` button row and `apply_live` call.
6. Canvas: delete `canvas_overlay.rs`, revert `canvas.rs`, `tabs.rs`, `frame.rs`, `view_cmds.rs`.
7. Check: `cargo check -p photocraft-ui-egui -p photocraft-engine`; `git grep "fork(shell"`
   returns nothing.

## Building on it

- New colours: add to `Tokens` (both the dark set and `studio_lightest`) so UI Brightness moves
  them; fixed-meaning colours go in `hr_tokens.rs`. Never literals in widgets.
- Anything upstream adds that picks a theme: hide it behind `FIXED_THEME`.
- New Document cards: extend `fork_cards` / `FORK_PRESETS`; Home and the tab reuse `body`, so
  never draw a second card grid.
- New status bar content from upstream goes into `canvas_overlay.rs`.
- Update this file, the UPSTREAM.md entry and `hr_labels.rs` in the same commit.

## On upstream sync

- Studio restyled: take it, keep `FIXED_THEME`, the brightness blend and its range, and the
  selected-state markers. Drop new themes / light-mode work.
- `start_screen` or `new_doc_ui::body` changed: take theirs and re-apply the centred column,
  fixed top, `fork_cards` two by two, Add and the Home extras.
- `tabs()` restyled: copy it into `hr_new_tab::studio_strip`.
- Windows caption painting changed: keep the rounded face and 34 pt slot.
- Preferences buttons reworked: keep instant apply and one Close (take upstream's live apply if
  it adds one).
- Status bar content added: add it to the overlay. Keep scrollbars off.

## Known weaknesses

- `hr_new_tab::studio_strip` is a copy of upstream's Studio tab drawing; it drifts when upstream
  restyles tabs.
- Upstream's theme code (other themes, pickers, pro tab strip branch in `hr_new_tab::strip`) stays
  as dead weight so syncs merge.
- Upstream's New Document / Preferences UI tests are ignored, so the fork's dialog has little test
  cover.

## History

- 2026-12-04..09: built (see UPSTREAM.md entries named above).
- 2026-12-12: area review: retagged `fork(shell)`, Darken / Lighten Interface step UI Brightness,
  UI Brightness box takes math, search aliases, engine test updated to the locked Background.
- 2026-12-12: closing an unsaved document from the New Document tab's strip keeps the tab after
  the save prompt (`PhotocraftApp::hr_keep_new_tab`, `hr_new_tab::follow_close`).
- 2026-12-25: messages are short and plain, and an error shows once (UPSTREAM.md › Fixes from the
  full app test).
- 2026-12-25: settings that did nothing are gone, and there is one Show Tooltips (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: new Document's fields line up, and the window can't get too small for its panels
  (UPSTREAM.md › Fixes from the full app test).

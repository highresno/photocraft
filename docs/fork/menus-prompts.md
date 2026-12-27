# Right-click menus and prompt cards

Slug: `menus-prompts` · Code tag: `fork(menus-prompts)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Canvas right-click = the layer's own menu.** With the Move tool, or a selection tool with
  nothing selected, a right-click on the canvas shows the Layers panel's right-click menu for the
  active layer (same rows, order and greying), then Free Transform, Select All, Reselect, Color
  Range and Load Selection. Without an active layer the short `NO_SELECTION_MENU` shows.
  UPSTREAM.md › Canvas menus use the layer menu, › Canvas right-click layer actions.
- **Move tool: Layers submenu on top.** The Move tool's menu starts with "Layers", a submenu (on
  hover) of the layers under the pointer, topmost first; picking one selects it. On the
  pasteboard the pasteboard colour menu opens instead. Ctrl+right-click (any tool) still lists the
  layers there. UPSTREAM.md › Move tool right-click menu.
- **Save prompt as a menu.** "Save “name”?" with the file's thumbnail, then rows Save (lit, Enter
  or S/Y), Save All (N) (A, only with several unsaved), Don't Save (D/N, ⌘D on macOS), Cancel
  (Esc/C); "2 of 3 unsaved" when several are asked. Revert shows Revert (R) and Cancel. From a
  tab's × (or middle click) or the window's × it hangs under the pointer with a notch and nothing
  dims; otherwise it is centred over a light dim. UPSTREAM.md › Save prompt as a menu, › Save
  prompt at the pointer.
- **Small questions as menu cards** in the middle of the window, same look as the save prompt:
  a mask dropped on the trash (Apply / Delete (D) / Cancel, or Delete / Cancel), Delete Anchor
  Point on a live shape (Yes / No, Don't ask again), Save's two "Replace?" questions, and the
  Rasterize question (Rasterize / Convert to Smart Object, R / S; Convert first on vector
  layers). Enter = first row, Esc or a click outside = Cancel; the card is modal like every other
  dialog. UPSTREAM.md › Prompts as menu cards.
- **Contextual task bar for everything** (not only Crop): one floating bar at the bottom centre
  of the canvas (until dragged by its grip; it then stays where dropped) with a few next steps for
  the situation: selection (Generative Fill prompt + Deselect), layer mask (Density, Feather,
  Invert, Select and Mask, Disable, Apply, Delete), path (Simplify, Smooth, corners, Remove
  Anchors, Cut, Join, Path to Shape, Shape to Path, Make Selection, Combine), several layers
  (Align, Distribute, Group, Merge, Smart Object), pixel, vector (fill/stroke controls, Edit
  Anchors, Combine, Join), type (font, size, colour, alignment, Warp, Convert) and smart object.
  Actions that can't run now are left out. ⋯ has Icons only, Bar actions (per situation) and
  Reset bar actions. It steps aside while the pointer is pressed on the canvas, and hides during
  a transform, under a dialog and with the Crop/Frame tools (their own bars). View › Contextual
  Task Bar turns it off. UPSTREAM.md › Contextual task bar.
- **Menus in the app icon.** A click on the icon at the start of the title bar opens File … Help in a
  column; the row under the pointer opens its menu beside it. A second click, a click elsewhere or
  Escape closes it. Alt+letter and F10 work, ↑ ↓ → ← move. UPSTREAM.md › Menus in the app icon.
- **Alt never touches the menu bar.** Alt alone (tap or hold) or Alt as a modifier (Alt+wheel
  zoom) neither focuses File nor underlines letters. F10 and Alt+letter still work. UPSTREAM.md ›
  Alt never touches the menu bar.

## Why

- 2026-12-04: Free Transform and Smart Object one right-click away, as in Photoshop.
- 2026-12-05: the full layer menu on the Move tool, with the layer picker kept inside it.
- 2026-12-07 (consistency system): "one menu per concept": a layer's menu is the same wherever it
  opens; one look and one piece of code for every small question.
- 2026-12-05: a best-in-class context bar he can place; a bar that jumps from object to object
  is distracting; no "suggested next step" button. Prototype:
  https://claude.ai/artifact/Pkrs5SJfgDqU76tX5DEYri
- 2026-12-06/07: the save prompt under the pointer, picked version "A · Menu" (with notch) from
  https://claude.ai/artifact/UrhREPUADrrjwghRFvKNyp. Keep it matching that prototype.
- 2026-12-04: he zooms with Alt + wheel all the time; the menu bar must never light up.

## How it works

- **Canvas menu** (`canvas/canvas_tool_menu.rs`, upstream file): `rows(menu)` picks a static row
  list per tool and state; for the Move tool it returns `NO_SELECTION_MENU`. When it opens,
  `layer_menu_rows(app)` builds `CanvasToolMenu::layer_menu` (serde skip) from
  `layer_menu_ui::canvas_entries` (the Layers panel's `entries` minus commands this build lacks)
  plus the canvas rows. `shown_rows` is the ONE list that drawing, `available`, the control
  channel (`control/inspect.rs`) and tests read. `CanvasToolMenu::layers` holds the Move tool's
  Layers submenu (`LAYER_PICK`, `show_layers_flyout`); `canvas/layer_pick_ui.rs::is_gesture` keeps
  the plain Move right-click going to `canvas_tool_menu::open_at`.
- **Menu-card look** (`dialogs/hr_menu_prompt.rs`): `frame`, `header`, `row` (icon, label,
  optional detail line, key chip, `Look::Primary/Danger/Plain`, `quiet` dims the lit row while
  another row has focus), `divider`, `check_row` (Don't show/ask again), `hang_pos` + `paint_notch`
  for prompts opened from something under the pointer, and **`card`**: the ONE prompt card
  (window centred or hanging under a point with its notch, modal, row letter keys, Enter = first
  row, Esc or a click outside = cancel, first row focused, optional checkbox line under the first
  divider; `CardRow`, `CardCheck`, `CardPlace`, `CardAnswer`). The save prompt, the card prompts
  and Convert to Smart Object's prompt all go through `card` (2026-12-12).
- **Card prompts** (`dialogs/hr_card_prompt.rs`): `card(fields)` maps an open upstream dialog
  (by its marker field: `mask_trash_prompt`, `live_shape_prompt`, `rasterize_prompt`,
  `disk_change_prompt`, `replace_prompt`) to rows; `show` draws it with `hr_menu_prompt::card`
  (transparent backdrop, centred) and returns OK/Cancel. The hook at the top of the dialog loop in
  `dialogs.rs` then calls upstream's `confirm`/`cancel`, so automation (`ui.dialog.confirm`,
  `cancel`, `set`) is unchanged. A row's `choice` goes into the fields first.
- **Save prompt** (`dialogs/discard_ui.rs` upstream + `discard_ui/hr_popover.rs`): `discard_ui::show`
  builds a `View` and calls `hr_popover::ask` (rows and letter keys, drawn by
  `hr_menu_prompt::card`; under the pointer when `Prompt::at` is set). `Prompt::total` gives "2 of 3". The pointer point
  comes from `PhotocraftApp::discard_at`, set by `canvas/tabs.rs::close_at_pointer` (both tab
  strips, `tabs/hr_new_tab.rs`) and the window × in `panels/titlebar.rs`, and taken by
  `discard_ui`.
- **Contextual task bar** (`tools/hr_context_bar.rs`): `situation(app)` (selection → path tool →
  several layers → targeted mask → layer kind) picks a static `Action` list; each action is a
  menu command run through `menus::invoke` and shown only when `menus::is_enabled` (or a
  `special` run/can-run pair, or `path_rule` for path commands that follow the canvas menu's
  rules). Extra fields per situation: type (`type_tool::hr_compact_bar`, child of the Type options
  bar), vector shape (`hr_shape_paint`), mask (`mask_fields`), corners (`hr_live_corners`),
  Generative Fill (`hr_genfill_ui::bar`). Drawn by upstream's `widgets/task_bar.rs` (grip, ⋯,
  place) with fork changes: one home (`position` ignores the anchor), no Pin row,
  `MoreMenu::hr_rows`/`Shown::hr_picked` for the extra ⋯ rows. Anchor commands are reachable from
  `menus::invoke`/`is_enabled` through hooks in `menus/invoke.rs` and `menus/state.rs`.
- **Alt and the menu bar** (`menus/menu_keys.rs`): `Keys::alt_tap_focus` (default off) gates
  upstream's Alt-tap focus; `show_underlines` only while Alt is held alone; auto-repeat of a held
  Alt never re-arms the tap. `Keys::allow_alt_tap_focus` (tests only) turns upstream's behaviour
  back on for upstream's harness tests.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/menus/hr_app_menu.rs` - the app icon's menu: icon, column, hover, closing. The
    menus in it are `menus/bar.rs` `menus`; keys in `menu_nav.rs` (`Nav::column`) and `menu_keys.rs`.
  - `crates/ui-egui/src/dialogs/hr_menu_prompt.rs` - the shared menu-card look and `card`.
  - `crates/ui-egui/src/dialogs/hr_card_prompt.rs` - which upstream dialogs become cards, and their rows.
  - `crates/ui-egui/src/dialogs/discard_ui/hr_popover.rs` - the save prompt's rows and keys.
  - `crates/ui-egui/src/tools/hr_context_bar.rs` - the context bar's situations and actions.
  - `crates/ui-egui/src/tools/type_tool/hr_bar.rs` - the bar's type controls.
  - `assets/icons/save.svg`, `save-all.svg` (Hugeicons, MIT; rows in `ATTRIBUTION.md`).
- **Hook points in upstream files** (`git grep -n "fork(menus-prompts"`):
  - `canvas/canvas_tool_menu.rs` - `layers` and `layer_menu` fields, `NO_SELECTION_MENU` layer
    rows, `Tool::Move` in `applies` and `rows`, `shown_rows`, `layer_menu_rows`, Layers submenu
    (`LAYER_PICK`, `show_layers_flyout`, hover/open rules, `menu_rect_if_open`).
  - `canvas/canvas_tool_menu/tests.rs` - `hr.*` rows accepted as known commands.
  - `canvas/layer_pick_ui.rs` - `is_gesture`: the plain Move right-click is not the layer list.
  - `canvas.rs` - comment at the Ctrl+right-click branch; `hr_context_bar::draw` call.
  - `control/dispatch.rs` - comment at the right-click layer list; `control/inspect.rs` - the
    context bar is reported too.
  - `panels/layer_menu_ui.rs` - `canvas_entries` (and `exists`).
  - `dialogs.rs` - `hr_card_prompt::show` hook at the top of the dialog loop; module lines.
  - `dialogs/discard_ui.rs` - `Prompt::total`, `Prompt::at`, `discard_at.take()`, the call into
    `hr_popover::ask`, `use egui::Key` test-only; `discard_ui/tests.rs`, `discard_ui/tests/tiff_tests.rs` - row tests.
  - `canvas/tabs.rs` - `close_at_pointer` and its two calls; `canvas/tabs/hr_new_tab.rs` one call.
  - `panels/titlebar.rs` - the window × sets `discard_at` (under the × face).
  - `lib.rs` - `PhotocraftApp::discard_at`; `app.rs` - its default.
  - `icon_data.rs` - `save`, `save-all` icons.
  - `tools.rs` - `hr_context_bar` module; `tools/type_tool.rs` re-export `hr_compact_bar`;
    `tools/type_tool/options_bar.rs` - the bar's type controls hook.
  - `widgets/task_bar.rs` - `MoreMenu::hr_rows`, `HrRow`, `Shown::hr_picked`, home position,
    no Pin, `hr_row`.
  - `menus/invoke.rs`, `menus/state.rs` - anchor commands run/enabled for the bar.
  - `state.rs` - `Panels::hr_task_bar_icons_only`, `hr_task_bar_actions`.
  - `menus/menu_keys.rs` - `alt_tap_focus`, `allow_alt_tap_focus`, `show_underlines`, repeat
    handling; `menus/menu_keys/harness_tests.rs` - harness builders turn upstream's tap on, plus
    `fork_alt_alone_leaves_the_menu_bar_alone`.
  - `crates/ui-egui/tests/it/crop_task_bar.rs` - three follow/pin tests ignored.
- **Data and settings**: UI state `panels.hrTaskBarIconsOnly`, `panels.hrTaskBarActions`
  (situation key → action key → on/off), `panels.taskBar` (upstream place, reused);
  `CanvasToolMenu::layers` (serde default) and `layer_menu` (not saved). Card prompts keep
  upstream's dialog fields and preferences (`skip` → `prefs.dialogs`). No doc or `.pcraft` fields.
- **Shared maps**: `GLOSSARY.md` rows "Contextual task bar", "Save prompt"; `COMPONENTS.md`
  › Menus, prompts, popovers (menu card, card prompt, floating next-steps bar, layer right-click
  menu). No `hr_labels.rs` rows of its own.

## Depends on / used by

- Uses: Layers panel menu (`layer_menu_ui::entries`, [layers-panel.md](layers-panel.md));
  anchor commands and Live Corners ([vector-tools.md](vector-tools.md)); Generative Fill bar
  ([generative-fill.md](generative-fill.md)); shape paint chips ([vector-panels.md](vector-panels.md)).
- Used by: Convert to Smart Object's prompt (`hr_smart_fx_prompt`,
  [smart-objects-io.md](smart-objects-io.md)) draws with `hr_menu_prompt`; mask trash
  ([masks.md](masks.md)) and Rasterize ([vector-layers.md](vector-layers.md)) open card prompts.
- Removing this area breaks: `hr_smart_fx_prompt` (needs another look), the context bar's place
  in the Slim selection bar design (Generative Fill prompt lives in the bar).

## Removing it entirely

1. Delete the own files above; drop `save`/`save-all` from `icon_data.rs` and `ATTRIBUTION.md`.
2. Revert every `fork(menus-prompts)` hook to upstream (`git grep -n "fork(menus-prompts"`):
   the canvas menu goes back to upstream's `rows`; `discard_ui::show` back to upstream's buttons
   (bring back upstream's mnemonic tests); `task_bar.rs` back to following the anchor with Pin;
   un-ignore the three `crop_task_bar` tests; `menu_keys.rs` back to upstream's Alt tap.
3. Drop `Panels::hr_task_bar_*` (old UI state files just ignore the keys) and
   `PhotocraftApp::discard_at`.
4. Give `hr_smart_fx_prompt` its own card (or remove it with smart-objects-io).
5. `cargo check -p photocraft-ui-egui`; `git grep "fork(menus-prompts"` returns nothing.

## Building on it

- A new yes/no question: add a `card` arm in `hr_card_prompt.rs` for the upstream dialog (keep it
  a normal dialog for automation). A new prompt of our own: draw it with `hr_menu_prompt::card`
  (header closure + `CardRow`s); never a new frame, row style or own key/close handling.
- A new canvas right-click row for layers: add it to the Layers panel menu (`layer_menu_ui::entries`)
  so both menus get it; canvas-only rows go in `layer_menu_rows`.
- A new context bar action: an `Action` in the situation's list, as a menu command (so it greys
  and runs like the menu). A new situation: a `Situation` variant with a stable `key` (saved).
  Don't make a second bar.
- Keep `shown_rows` the one list the menu, `available`, inspect and tests read.
- Update this file, the `UPSTREAM.md` entry, and `COMPONENTS.md`/`GLOSSARY.md` rows in the same commit.

## On upstream sync

- `canvas_tool_menu.rs` changes often: our hooks are a few lines each; if upstream adds a canvas
  row for layers, add it to the Layers panel menu instead. New `CanvasToolMenu` literals need
  `layers: Vec::new()` and `layer_menu: Vec::new()`.
- New small upstream confirmations: add a `card` arm. Changed fields (`message`, `choice`,
  `skip`, `canApply`) → update `card`.
- Save prompt: fold upstream's new buttons or keys into `hr_popover` rows; their mnemonic tests
  stay dropped.
- Task bar: if upstream adds contexts (#2815, #2708…), move them into `hr_context_bar` situations;
  keep `position` ignoring the anchor and the Pin row out.
- Alt: if upstream fixes the held-Alt repeat themselves, take theirs; keep letters only while Alt
  is held alone.

## Known weaknesses

- Three ways to close a menu card: card prompts and the save prompt are modal (click outside =
  Cancel), the Convert to Smart Object prompt is a plain area that cancels on an outside press.
  Same result, different code.
- `hr_menu_prompt` has literal colours (white-alpha key chips, shadow) and sizes instead of
  tokens; one place, but not themeable.
- `NO_SELECTION_MENU` now only shows without an active layer, where all its layer rows are greyed.
- Context bar actions with an empty label show the command's own name (menu catalogue or engine
  label through `i18n::tr_id`, so `hr_labels` renames reach the bar); about half keep a shorter
  bar name of their own ("Apply Mask" for Layer Mask › Apply, adjustment rows without "…"), and
  those can still drift from the menu.
- `canvas_tool_menu.rs` is ~2000 lines (upstream file); split only with an upstream sync.
- Upstream's `dialogs/delete_layer_prompt.rs` is never opened (the trash no longer asks); left in
  place for clean syncs.
- No UI test ran after the 2026-12-12 changes (cloud builds are off; `cargo check` only).

## History

- 2026-12-04: canvas right-click layer actions; Alt leaves the menu bar alone.
- 2026-12-05: Move tool right-click menu with Layers submenu; contextual task bar for everything.
- 2026-12-06: save prompt at the pointer.
- 2026-12-07: save prompt as a menu (`hr_menu_prompt`); small questions as menu cards
  (`74d54a858`); Rasterize card (`025376ec4`); canvas menus use the layer menu (`337afeac7`).
- 2026-12-12: area review: tagged `fork(menus-prompts)`; dead Delete Layer card arm removed; card
  prompts modal (click outside cancels); `check_row` shared with the Smart Object prompt; Bar
  actions labels go through the label table.
- 2026-12-12: invisible cleanup: one `hr_menu_prompt::card` for the three prompt cards (the Smart
  Object prompt is now modal like the others); context bar names from the command where the bar
  had the same name.
- 2026-12-12: every "Don't show again" box reads "Don't ask again" (one `hr_labels` row).
- 2026-12-12: a question too long for the card's header (Delete Anchor Point on a live shape)
  shows once, in full under it, instead of also cut short in the header (found by J9's tests).
- 2026-12-25: menu items that can't run are greyed out (UPSTREAM.md › Fixes from the full app
  test).
- 2026-12-25: dialog fields come in a logical order (UPSTREAM.md › Fixes from the full app test).

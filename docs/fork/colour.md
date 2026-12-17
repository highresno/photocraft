# Colour

Slug: `colour` · Code tag: `fork(colour)` · Last reviewed: 2026-12-17

## What Magnus sees

- **Compact Color Picker** (UPSTREAM.md › Compact color picker): every Color Picker (foreground,
  background, type, effects, fills, strokes, gradient stops, other dialogs' colour fields) is one
  small popover with no title, opened beside the pointer. A press outside closes it and keeps the
  colour (like OK); Esc cancels. Top: foreground/background chips when it edits a tool colour
  (click one to edit it; both apply on OK), swap, default black/white. Tabs: **Square** (field +
  the chosen component as a track, with H also S and B tracks, a value field cycling HEX / RGB /
  HSL / OKLCH with Copy, and the open Swatches folder as tiles with +) and **Values** (an HSB
  wheel over all of Photoshop's numbers and radios, Only Web Colors, print gamut warning). The
  pipette icon makes the image the eyedropper for one sample.
- **One colour picker everywhere** (UPSTREAM.md › One colour picker everywhere, 2026-12-17):
  every place that picks a colour shows the same picker face (square, tracks, value field,
  swatch folder), applied live: the Color panel (with the foreground/background chips, swap and
  default), the box beside the brush picker (right-click with a painting tool), the Solid Color
  tab of a shape's Fill/Stroke box, and Shift+Alt+right-click on the canvas (opens the Color
  Picker at the pointer instead of Photoshop's HUD square). Swatch tiles look the same in the
  picker and in the Swatches panel (one tile, one edge colour token).
- **Swatches by folder** (UPSTREAM.md › Swatches by folder): the Swatches panel lists folders
  (name, count, colour strip); a click opens one, with a "Folders" back row and the colours as
  tiles in three sizes. Edit… (or double-click) opens Edit Swatch (colour, hex, name, folder);
  right-click: Rename, Copy Hex, Move to, Delete; folders: Open, Rename Folder, Delete Folder
  (asks first on a small card, since swatches have no undo). Drag a folder row to reorder the
  folders (2026-12-17). Names only need to be unique inside
  a folder: every client folder can have its own "Primary".
  Footer: tile size, New Folder, add the foreground colour, Delete.
- **Swatches feed the open Color Picker** (UPSTREAM.md › Swatches feed the open Color Picker):
  while a picker is open, a click on a swatch sets the picker's new colour (CMYK with its inks)
  and folders can still be opened.
- **Swatch Picker tool** (UPSTREAM.md › Swatch Picker tool): Eyedropper group, key I. A click
  samples like the Eyedropper and asks for name and folder ("New Swatch"); the last folder (or
  the panel's open one) is chosen again, so Enter adds the next colour to the same set.
- **Style Picker tool** (UPSTREAM.md › Style Picker tool): Eyedropper group of both toolbars,
  key I. Click a shape or type layer: the selected shapes take its fill, stroke and opacity (one
  History step, "Copy Style"). Alt-click: the other way round. Shift-click: only the colour under
  the pointer as fill. Nothing selected: the clicked style becomes the next shape's chips.
- **Eyedropper colour preview** (UPSTREAM.md › Eyedropper colour preview) and **One color picker
  pointer** (UPSTREAM.md › One color picker pointer): the Eyedropper, Swatch Picker and Alt with
  painting tools show the arrow + tool icon box with a live colour chip of what a click picks.
  Photoshop's big sampling ring is off by default (Eyedropper options › Show Sampling Ring).

- **Pixel and Vector colours** (UPSTREAM.md › Pixel and Vector colours): Pixel and Vector keep
  their own foreground/background. Working on shapes (where the chips are Fill and Stroke) no
  longer replaces the brush colours; switching back brings them back, and Vector gets its last
  Fill/Stroke back the next time.

## Why

- 2026-12-05: Magnus picked the compact picker from the "Color picker options" comparison and
  wants ONE picker everywhere, changed in one place; then narrower, no title, S/B tracks, close
  on outside click, no automatic eyedropper, the wheel next to the brush popup.
- 2026-12-05: one Swatches folder per client, only that client's colours shown; picks client
  colours from the panel into fills as in Photoshop; builds swatch sets straight from images
  fast (click, Enter, click).
- 2026-12-05/07: see the colour before clicking; one picker look everywhere (Alt stays Alt: Ctrl
  is the temporary Move tool).
- 2026-12-07: select an object and eyedrop another to copy fill, stroke colour and size, as in
  Illustrator.

- 2026-12-17: Magnus: "every colour picker must be the one I built, always, everywhere"; he
  still saw several kinds (Color panel modes, brush wheel, shape box, HUD). Approved all six
  review items (names per folder, Delete Folder card, one tile, tokens, commands, drag folders).

Must keep working: one picker face for every caller, OK/Cancel/outside-press semantics, the open
Swatches folder shared by panel, picker and Swatch Picker, the Style Picker as one History step.

## How it works

**Color Picker.** Upstream's `color_picker_ui` keeps the state (`color`, `__hsv`, `__lab`,
`__cmyk`, `__mode`, `__orig`), OK (`confirm`) and live preview; only the face is ours:
`hr_popover::body` (called from `dialogs.rs` instead of upstream's `body`). Fork-only dialog
fields: `__hrEyedrop` (pipette armed; `eyedrop_top` makes the canvas and the control channel
sample only then, `sample_at` disarms after one sample), `__hrOther` (the other tool colour,
applied on OK by `hr_popover::other_param` into the same `tools.setColors`).
`hr_popover::wheel_hsv` is the one HSB wheel (Values tab). The face itself is
`hr_popover::face` (`Face` = library, open folder, width, pipette, can add); the dialog's `body`
and every live place call it. `dialogs/color_picker_ui/hr_live.rs` shows the face outside the
dialog: `live` keeps a picker state Map in egui temp data, reseeded when the colour changes
from outside, and returns the picked colour; `tool_colours` adds the chips, swap and default
(`hr_brush_popup::apply`) and applies through `set_tool_colour` (`tools.setColors` with a
per-gesture `coalesce` key, then `apply_color::foreground/background_changed`). Callers: the
Color panel (`color_panel`, from `panels/dock.rs`), `tools/hr_brush_wheel.rs`, and
`tools/paint_picker.rs` (Solid Color tab, via `live`). The Q wheel and the Style Picker set tool
colours through the same command. Shift+Alt+right-press with the mouse opens the Color Picker
(`paint_mouse.rs`); the control channel's pointer still opens upstream's HUD. Upstream's `color_picker_ui::body`
is no longer called (its tests that click it are `#[ignore]`d, UPSTREAM.md › Tests).

**Swatches.** All edits go through upstream's `swatches.*` commands; the fork adds
`swatches.edit` (colour and/or name in place, in `engine/src/cmd/swatch_cmds.rs`). Names are
unique per folder (`swatch_cmds::unique_in`; `fork(colour)` lines in add, rename, edit, move,
newGroup, import and reset-append), so a name alone means its first match and the UI passes
`group`: `swatches_ui::in_open_folder` adds the open folder to the panel's commands,
`use_swatch_in_picker` looks there first, and Edit Swatch keeps the folder it opened in
(`__group`). The panel face
is `panels/swatches_ui/hr_view.rs` (`hr_panel`), called from `panels/dock.rs`. While a picker is
open, the modal layer hides the panel from egui's pointer, so `picker_click`/`picker_hover` read
raw input and `swatches_ui::use_swatch_in_picker` calls `color_picker_ui::set_new_color`.

**Swatch Picker** (`dialogs/hr_swatch_pick.rs`): `canvas/tool_input.rs` `fork_tool_event` samples
with `cursors::eyedropper_color` and opens a Command dialog (`__hrSwatchPick`, or `__hrSwatchEdit`
for Edit Swatch); `dialogs.rs` `fork_command_body` / `fork_confirm_command` route body and OK.
OK runs `swatches.add` (Edit: `swatches.edit`, colour only when changed, then `swatches.move`).
Delete Folder opens the same kind of Command dialog (`__hrSwatchDeleteFolder`,
`hr_swatch_pick::open_delete_folder`), drawn as an `hr_menu_prompt` card by
`dialogs/hr_card_prompt.rs` (its `card` arm); OK runs `swatches.deleteGroup`. Automation sees an
ordinary dialog (`ui.dialog.confirm` deletes).

**Style Picker**: UI `tools/hr_style_picker.rs` (`pointer`), engine
`engine/src/cmd/hr_style_picker_cmds.rs` (`vector.copyStyle`, registered in `cmd/hr_registry.rs`,
INTERNAL in `hr_search.rs`). Next-shape paint goes through `hr_shape_paint::adopt`
([vector-panels](vector-panels.md)).

**Pointer chip**: `canvas/cursors.rs` `eyedropper_pick` (split from `sample_eyedropper`),
`hr_pick_preview` (keeps the status bar), `alt_pick_cursor`; `canvas.rs` `hr_picker_cursor`;
drawing in `canvas/tool_cursor/hr_icon.rs` `picker` and `CHIP*` (the file is the toolbar area's).

**Pixel and Vector colours**: `tools/hr_color_sides.rs` `tick` runs every frame (`app/frame.rs`).
The side is `hr_vector_toolbar || apply_color::recolours_shapes(tool)` (the same as
`hr_shape_paint::vector_context` minus the mask rule); on a change it swaps
`session.tools.foreground/background` with `ToolOptions::hr_color_sides.other` and, entering
Vector, `hr_shape_paint::adopt`s the selected shape's paint. It does nothing while
`tools.mask_targeted` (the mask swap in `ToolState::target_mask` owns the pair then).

One place per rule: picker face `hr_popover.rs`; HSB wheel `wheel_hsv`; hex text
`color_picker_ui::hex`; the swatch the picker shows `swatches_ui::use_swatch_in_picker`; what an
Eyedropper click picks `cursors::eyedropper_pick`.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/dialogs/color_picker_ui/hr_popover.rs` - the picker face, `wheel_hsv`,
    `eyedrop_armed`, `other_param`, format parsing (+ tests).
  - `crates/ui-egui/src/dialogs/color_picker_ui/hr_live.rs` - the face outside the dialog
    (Color panel, brush box, shape box), tool colours through `tools.setColors`.
  - `crates/ui-egui/src/tools/hr_brush_wheel.rs` - the picker box beside the brush picker.
  - `crates/ui-egui/src/tools/hr_color_sides.rs` - Pixel and Vector colour pairs (+ tests).
  - `crates/ui-egui/src/panels/swatches_ui/hr_view.rs` - the folder Swatches panel.
  - `crates/ui-egui/src/widgets/hr_swatch_cell.rs` - one swatch tile (panel grid and picker row);
    module line in `widgets.rs`.
  - `crates/ui-egui/src/dialogs/hr_swatch_pick.rs` - New Swatch / Edit Swatch dialog.
  - `crates/ui-egui/src/tools/hr_style_picker.rs` - Style Picker canvas logic.
  - `crates/engine/src/cmd/hr_style_picker_cmds.rs` - `vector.copyStyle` (+ tests).
  - `assets/icons/swatch-picker.svg`, `assets/icons/style-picker.svg` (Hugeicons copies;
    ATTRIBUTION.md row), `assets/icons/hugeicons/swatch.svg`, `paint-roller.svg` (shared folder).
- **Hook points in upstream files** (`git grep -n "fork(colour"`):
  - `dialogs/color_picker_ui.rs` - `eyedrop_top`, disarm in `sample_at`, `set_new_color`,
    `other_param` in `confirm`, `mod hr_popover`.
  - `dialogs/hr_card_prompt.rs` - the Delete Folder card arm (the file is menus-prompts').
  - `dialogs.rs` - popover body, opens at the pointer, 12 pt margin, own width, no title band,
    outside press confirms; `fork_command_body` /
    `fork_confirm_command` and the `owns` list (Swatch Picker; shared with
    guides-fields-text's bleed guide), `mod hr_swatch_pick`.
  - `canvas.rs` - `eyedrop_top` (2), `hr_picker_cursor`, Swatch Picker cursor arm.
  - `canvas/cursors.rs` - Eyedropper pointer in `alt_pick_cursor`, `hr_pick_preview`,
    `eyedropper_pick` split. `canvas/tool_cursor/hr_icon.rs` - `picker`, chip, StylePicker arm.
  - `canvas/tool_input.rs` - Swatch/Style Picker in `fork_tool_event`.
  - `app/frame.rs` - `hr_color_sides::tick`; `state/tool_options.rs` - `hr_color_sides`;
    `tools.rs` - its module line.
  - `canvas/paint_mouse.rs` - picker box beside the brush picker; Shift+Alt+right-press opens
    the Color Picker (no HUD), and then no brush picker.
  - `panels/dock.rs` - Color tab = `hr_live::color_panel`; `panels/panel_docking.rs` - Color tab
    has no mode menu; `panels/color_panel_ui.rs` - `panel`/`panel_menu` made `pub` (unused, kept
    for syncs and its tests).
  - `tools/paint_picker.rs` - Solid Color tab shows the face; `Library` fields `pub(crate)`.
  - `tools/hr_tool_wheel.rs` `set_colour`, `tools/hr_style_picker.rs` `set_foreground` -
    `tools.setColors`. `panels/preset_panels.rs` - `group_drop_before` `pub(crate)` (folder drag).
  - `hr_tokens.rs` - `swatch::edge`.
  - `tools/hr_brush_popup.rs` - `ColorPick` and `apply` for the wheel's buttons (brushes' file).
  - `control/dispatch.rs` - `eyedrop_top` for automation sampling.
  - `panels/swatches_ui.rs` - `mod hr_view`, `hr_panel`, `used`, `use_swatch_in_picker`.
    `panels/dock.rs` - calls `hr_panel`. `panels/preset_panels.rs` - `hr_swatch_open`.
  - `panels/options_bar.rs` - Swatch Picker uses the Eyedropper options.
  - `panels/toolbar.rs`, `state/tool.rs` (variants, `ALL`, labels, key I), `icons.rs`,
    `icon_data.rs`, `tools/tool_reset.rs`, `tools.rs`, `lib.rs` - the two tools and modules.
    (Also untagged `Tool::SwatchPicker`/`StylePicker` arms in other areas' files:
    `panels/hr_vector_toolbar.rs`, `panels/hr_artboards.rs`, `icon_huge.rs`, `icon_optical.rs`.)
  - `tools/frame_tool.rs`, `tools/shape_gradient_ui.rs` - last egui pickers replaced by ours.
  - Engine: `cmd.rs` (module), `cmd/swatch_cmds.rs` (`swatches.edit`), `shell_commands.rs`
    (`tools.select.swatchPicker`, `.stylePicker`), `cmd/hr_registry.rs` (one line).
  - Tests: `tools/eyedropper_ui.rs`, `mixer_cursor_tests.rs`, `tests/it/eyedropper_ring.rs`
    (ring default off). `scripts/fork/hugeicons.py` (RENAME rows).
- **Data and settings**: no doc or `.pcraft` fields. Swatches live in upstream's presets.
  UI state: `PresetUi::hr_swatch_open` (open folder), `presets_ui.sizes["swatches"]` (tile size).
  Tool options: `hr_color_sides` (which side the colours are, the other side's pair),
  `hr_eyedropper_ring` (field `eyedropper_ring`, default off), `hr_swatch_folder`.
  egui persisted: `hr-color-popover-tab`, `hr-color-popover-format`. Dialog fields listed above.
- **Shared maps**: `hr_labels.rs` aliases for `tools.select.stylePicker` and
  `tools.select.swatchPicker`; GLOSSARY.md rows "Swatch Picker / Style Picker", "Color Picker
  (popover)"; COMPONENTS.md rows "Colour well → picker", "Hex text of a colour".

## Depends on / used by

- Needs: [vector-panels](vector-panels.md) (`hr_shape_paint` for chips, `background_changed`
  hooks in `confirm` and `swatches_ui`), [toolbar](toolbar.md) (`hr_icon` pointer box, tool
  groups), [transform](transform.md) (`hr_move_select::tolerance` for picking), brushes
  (`hr_brush_popup`).
- Used by: everything that opens a colour (live-effects' effect colour swatches, masks' overlay
  colour, guides' colour boxes) through upstream's `request*` functions; removing the popover
  gives them upstream's dialog back.

## Removing it entirely

1. Delete the own files above; drop `mod hr_popover`, `mod hr_view`/`hr_panel`,
   `mod hr_swatch_pick`, `hr_brush_wheel`, `hr_color_sides` (and its `frame.rs` and `tool_options.rs` lines), `hr_style_picker`, `hr_style_picker_cmds` and their
   `lib.rs`/`tools.rs`/`cmd.rs`/`hr_registry.rs` lines.
2. Revert every `fork(colour)` hook to upstream v0.23.1 (`dialogs.rs` back to
   `color_picker_ui::body`, `top` instead of `eyedrop_top`, pipette cursor). In shared lines
   (`fork(colour, guides-fields-text)`) remove only the Swatch Picker branch.
3. Remove `Tool::SwatchPicker`/`StylePicker` everywhere (`git grep -n "SwatchPicker\|StylePicker"`)
   and their shell commands, icons, aliases and GLOSSARY rows.
4. Keep `swatches.edit` only if something else uses it. Saved UI state with `hr_swatch_open` /
   `hr_swatch_folder` / `hr_eyedropper_ring` still loads (serde ignores unknown keys).
5. Un-ignore the upstream Color Picker tests; restore upstream's `eyedropper_ring` default (on)
   and its tests. `cargo check -p photocraft-engine -p photocraft-ui-egui`;
   `git grep "fork(colour"` returns nothing.

## Building on it

- A new colour control: use `widgets::color_edit_button_srgba` or `color_picker_ui::request*`
  (COMPONENTS.md); never an inline egui picker or a second picker face.
- A change to the picker's look goes in `hr_popover.rs` only; new fields are `__hr*` keys.
- Swatch features go in `hr_view.rs` and through `swatches.*` commands (new engine behaviour in
  `swatch_cmds.rs` behind a `fork(colour)` line, or a new `hr_*` module).
- A new picker tool: a `Tool` variant with arms where SwatchPicker has them, an icon, a
  `tools.select.*` shell command and its aliases in `hr_labels.rs`.
- Update this file, the UPSTREAM.md entry, GLOSSARY.md and COMPONENTS.md in the same commit.

## On upstream sync

- Upstream's `color_picker_ui::body` stays unused; if upstream changes the picker's fields,
  update `hr_popover.rs`. Upstream tests that click the old dialog may fail.
- New exhaustive `match tool` blocks need `SwatchPicker`/`StylePicker` arms (next to
  `ColorSampler`); keep `Tool::ALL` and `shell_commands::TOOLS` in the same order.
- If upstream lets panels take input under dialogs, drop `picker_click`/`picker_hover`.
- If upstream changes the Eyedropper cursor or `sample_eyedropper`, keep `hr_picker_cursor`
  before the pipette fallback and re-split `eyedropper_pick`; keep the ring default off.
- Upstream Swatches features land in `swatches_ui::panel`, which we no longer show: port them
  to `hr_view.rs`.

## Known weaknesses

- Swatch names are unique per folder only; a command (or agent) that names a swatch without
  `group` gets the first folder's match.
- Swatches have no undo; Delete Folder asks first (2026-12-12), deleting single swatches doesn't.
- `hr_popover.rs` and `hr_view.rs` still use literal font sizes and some layout sizes (no font
  size tokens yet); swatch edge and radii are shared.
- The picker's folder dropdown lists folders in library order, not the panel's dragged order.
- The control channel's `ui.pointer` Shift+Alt+right still opens upstream's HUD (its tests).
- The shape Fill/Stroke box lost Photoshop's Recently Used Colors row (the face has none).
- Upstream tests for the HUD (mouse), the old Color panel body and the Photoshop paint popover
  are `#[ignore = "fork(colour): ..."]` (`color_hud.rs`, `canvas/paint_mouse/tests/right_click.rs`,
  `tools/vector_ui/paint_tests.rs`, `color_panel_tests.rs` wheel fit); the Color panel tests
  now call the unused upstream `color_panel_ui::panel`.
- The Q wheel's hub still has its own colour disc + brightness ring (question to Magnus).

## History

- 2026-12-05: compact Color Picker, folder Swatches, Swatches feed the picker, Swatch Picker,
  Eyedropper colour preview.
- 2026-12-06: last egui pickers replaced (Frame tool, shape gradient stops).
- 2026-12-07: Style Picker tool; one picker pointer (ring off by default).
- 2026-12-12: area review: `fork(colour)` tags, this file, Edit Swatch keeps CMYK swatches
  (`280eb73`), "color" spelling and "1 color" (`4857745`), Search aliases (`2104183`), dead
  `screen_picker::hr_icon_button` removed, ATTRIBUTION row for the two tool icons.
- 2026-12-12: invisible cleanup: one swatch tile component (`widgets/hr_swatch_cell.rs`) for the
  Swatches panel and the picker's row.
- 2026-12-12 (fix round J5): Delete Folder asks on a card; swatch names unique per folder;
  Pixel and Vector keep their own colours; the brush picker's Colors row removed, Switch and
  Default under the wheel.
- 2026-12-17: one colour picker everywhere (Color panel, brush box, shape box, Shift+Alt+right-
  click); one swatch tile look and edge token; Style Picker and Q wheel colours through
  `tools.setColors`; drag Swatches folders to reorder.

# Brushes

Slug: `brushes` · Code tag: `fork(brushes)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Ctrl+right-drag changes the hardness** with any painting tool (and Quick Selection): left
  softer, right harder, the size stays. The circle stays where the drag began, with the
  Diameter/Hardness/Opacity readout. A plain Ctrl+right-click without dragging still lists the
  layers under the pointer, and while the right button is down Ctrl does not turn the brush into
  the temporary Move tool. Alt+right-drag (upstream) still changes the size.
  (UPSTREAM.md › Brush shortcuts and popup)
- **The pointer returns** to where an Alt+ or Ctrl+right-drag began when the drag ends, so the
  brush is where it was. (UPSTREAM.md › Brush resize keeps the brush in place)
- **The brush popup** (right-click with a brush, or the options-bar brush chip; Photoshop's Brush
  Preset picker) starts small: the tip's angle widget, Size, Hardness (round tips), an **active
  brush row** (tip, live stroke preview and preset name), a **Colors row** (foreground and
  background chips that open the Color Picker centred over the popup, Switch Colors, Default
  Colors) and a folded **Brushes** row with the preset count. A click on the Brushes row unfolds
  the library with every group and folder closed; a click on the active brush row unfolds it with
  only the current preset's group open. Folded, the popup is about 290 × 310 points and has no
  grip; unfolded, it takes the size its grip was dragged to (kept across runs). It folds again
  every time it opens. The Background Eraser keeps upstream's own popup. The small colour wheel
  beside the popup belongs to the colour area (UPSTREAM.md › Compact color picker).
  (UPSTREAM.md › Brush shortcuts and popup)
- **Brush previews show the whole soft edge**: tip thumbnails and stroke previews (Brushes panel,
  brush popup, Brush Tip Shape) fit a soft round tip's whole falloff instead of cutting it flat.
  (UPSTREAM.md › Brush previews show the whole soft edge)
- **The Brush cursor is filled with the colour**: the round cursor of the Brush and Color
  Replacement tools is filled with the foreground colour at half opacity; shaped tips keep their
  outline only. (UPSTREAM.md › Brush cursor filled with the colour)
- Search (Ctrl+Space) finds the Brushes and Brush Settings panels by other apps' names too (Brush
  Library, Brush Presets, Brush Studio, Brush Editor…).

## Why

- 2026-12-04, Magnus paints a lot and wants the most used brush settings and colours one
  right-click away, in a small popup instead of a long preset list. Upstream follows Photoshop
  (Ctrl is the temporary Move tool, the picker always shows the whole library); his choice wins.
- 2026-12-05: soft brushes were clipped flat at the preview edges; he wanted correct previews.
- 2026-12-06: he resizes the brush right where he is about to paint, so it must not move.
- 2026-12-07: he wanted to see the colour he paints with inside the brush circle.
- Must keep working through any sync: the four popup behaviours (folded start, active row, Colors
  row, compact size), Ctrl+right-drag = hardness without the Move tool, the pointer return, the
  filled cursor.

## How it works

No document data. Everything is UI on top of upstream's brush engine and runs through upstream
commands, so each change is journaled (Rule 1): `tools.setBrush` (size/hardness, one `coalesce`
key per drag), `tools.swapColors`, `tools.defaultColors`, and the Color Picker dialog.

- **Hardness drag**: `brush_resize::is_hardness_gesture` (Ctrl, no Alt/Shift) arms the same
  resize upstream uses for Alt+right-drag (`canvas/paint_mouse.rs` `canvas_buttons`);
  `Resize::hardness_only` makes `update` set only the hardness from the horizontal screen
  movement (`hardened`, at upstream's `HARDNESS_TRAVEL` rate). `input/hold_keys.rs`
  `hr_right_with_brush` keeps Ctrl from becoming the Move tool while the right button is down.
  `warp_back` sends `ViewportCommand::CursorPosition` to the anchor on release (and from
  `release_stale`).
- **Popup**: upstream's `brush_picker::body` draws it; it calls `hr_brush_popup::active_row`,
  `colors_row` and `library_toggle` and returns their clicks as `Pick`s (`Pick::Color`), which
  `brush_picker::apply` runs through `hr_brush_popup::apply`. The fold state is an egui temp
  value (`library_id`), cleared by `brush_picker::open` (`reset`). `paint_mouse.rs` `show_picker`
  sizes the popup: `hr_brush_popup::library_shown` decides compact (`FOLDED_W`, `FOLDED_H`) or
  the dragged size, and hides the grip while folded. The colour chips are the shared colour well
  `widgets::color_swatch_button`. In unit tests the additions are off unless a test sets
  `hr_brush_popup::ON_IN_TESTS`, so upstream's picker tests keep testing upstream's picker.
- **Previews**: `panels/brush_preview.rs` `preview_pixels` and `tip_alpha` size a round tip by
  `paint::tip_reach` instead of its radius.
- **Filled cursor**: `canvas.rs` `hr_brush_fill` (Brush, Color Replacement) passes the colour to
  `brush_cursor::cursor`, which draws `tool_cursor::filled_circle` (`Shape::FilledCircle`) for a
  plain round tip; `rasterize` fills every pixel of the disc under the outline (`over`), and the
  painted fallback in `show` fills the circle first.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/tools/hr_brush_popup.rs` - active brush row, Colors row, folding library,
    compact size, `apply` for colour picks; unit tests at the bottom.
  - `crates/ui-egui/src/hr_brush_tests.rs` - Ctrl+right-drag, Ctrl+right-click, picker colours
    and folding (`cargo test -p photocraft-ui-egui --lib hr_brush`).
- **Hook points in upstream files** (`git grep -n "fork(brushes)"`):
  - `crates/ui-egui/src/tools/brush_resize.rs` - `Resize::hardness_only`, `is_hardness_gesture`,
    `hardened`, the hardness branch in `pointer` and `update`, `warp_back`.
  - `crates/ui-egui/src/canvas/paint_mouse.rs` - Ctrl+right arms the resize; compact size, no grip
    while folded, colours passed to `body`.
  - `crates/ui-egui/src/input/hold_keys.rs` - `hr_right_with_brush` in `cmd_move_held`.
  - `crates/ui-egui/src/tools/brush_picker.rs` - `Pick::Color`, `closes`, `open` (fold), `apply`,
    `body`'s `colors` argument, min height only when unfolded, the three popup calls.
  - `crates/ui-egui/src/panels/brush_preview.rs` - reach-based sizing in `preview_pixels`,
    `tip_alpha`.
  - `crates/ui-egui/src/tools/brush_cursor.rs` - `cursor`'s `fill` argument.
  - `crates/ui-egui/src/canvas/tool_cursor.rs` - `Shape::FilledCircle`, `filled_circle`, `over`,
    the fill in `show` and `rasterize`.
  - `crates/ui-egui/src/canvas.rs` - `hr_brush_fill` and its call in the brush cursor branch.
  - `crates/ui-egui/src/lib.rs` (`pub use tools::hr_brush_popup`, `mod hr_brush_tests`),
    `tools.rs` (`pub mod hr_brush_popup`), `widgets/tests.rs` (one upstream picker test unfolds
    the library).
- **Shared with the colour area** (tagged there, not here): `tools/hr_brush_wheel.rs`, its call
  and the picker rect in `paint_mouse.rs` `show_picker`, `hr_brush_popup::over_picker` /
  `picker_rect_id` and `dialogs.rs` (Color Picker centred over the popup).
- **Data and settings**: none saved by this area. Egui memory: the fold flag (temp) and
  upstream's persisted picker size. Upstream preferences it reads: `tools.rightClickWithPaintingTools`
  (`brushPicker` opens the popup), `tools.varyRoundBrushHardnessOnHud`, `cursors.brushPreviewColor`.
- **Shared maps**: `GLOSSARY.md` rows Brush popup, Hardness drag, Brush cursor colour fill;
  `hr_labels.rs` FEATURES `window.panel.brushes`, `window.panel.brushSettings` (aliases);
  `COMPONENTS.md` row "Brush popup / brush wheel".

## Depends on / used by

Needs upstream's brush engine, `brush_resize`, `brush_picker`, the Color Picker dialog
(`color_picker_ui::open`) and the shared colour well. Used by the colour area (the brush wheel
sits beside the popup and uses its rect). Removing this area breaks nothing else; the wheel keeps
working beside upstream's picker.

## Removing it entirely

1. Delete `tools/hr_brush_popup.rs` and `hr_brush_tests.rs`; drop their lines in `lib.rs` and
   `tools.rs`. Move `over_picker`/`picker_rect_id` into `hr_brush_wheel.rs` first if the colour
   area stays.
2. Revert every `fork(brushes)` hook to upstream: `brush_picker.rs` (no `Pick::Color`, no
   `colors` argument; update callers in `paint_mouse.rs` and `widgets/tests.rs`),
   `paint_mouse.rs`, `hold_keys.rs`, `brush_resize.rs`, `brush_preview.rs`, `brush_cursor.rs`
   (drop `fill`), `tool_cursor.rs` (drop `FilledCircle` arms and `over`), `canvas.rs`.
3. Remove the GLOSSARY rows, the two `hr_labels.rs` alias rows and the four UPSTREAM.md entries.
4. `cargo check -p photocraft-ui-egui`; `git grep "fork(brushes)"` returns nothing.

## Building on it

- New popup rows go in `hr_brush_popup.rs` as a function `body` calls, returning a `Pick`, never
  by running commands from the draw code. Keep `active()` checks so upstream tests stay valid.
- Colour chips use `widgets::color_swatch_button`; icons `icons::button`; colours `Tokens`.
- New right-button gestures go next to `is_hardness_gesture` in `brush_resize.rs` and must keep
  Ctrl+right-click's layer list and Shift+Alt+right (HUD colour picker) working.
- Update this file, the UPSTREAM.md entry, GLOSSARY.md and hr_labels.rs in the same commit.

## On upstream sync

- If upstream reworks the brush picker, the right-button gestures or Ctrl's temporary Move tool,
  re-apply the four popup behaviours and the hardness drag on top (ask Magnus only if upstream
  now has its own version).
- If upstream adds its own pointer return or pointer lock to `brush_resize`, drop `warp_back`.
- If upstream changes how previews are sized and soft tips are no longer clipped, keep theirs.
- If upstream changes `Shape` or `rasterize` in `tool_cursor.rs`, keep the `FilledCircle` arms.
- Run `cargo test -p photocraft-ui-egui --lib hr_brush` after a sync.

## Known weaknesses

- Four upstream brush picker tests are `#[ignore]`d (2026-12-06 audit) although
  `hr_brush_popup::ON_IN_TESTS` exists to keep them valid; they could likely run again.
- Ctrl+right-drag on a sampled (non-round) tip changes a hardness that does nothing for that tip.
- The filled cursor has no test; the fill colour is the raw foreground (no colour management,
  wrong for CMYK/Lab documents' on-screen look).
- The Colors row, the brush wheel beside it and the toolbar chips are three ways to the same
  colours; see the review report.
- Popup sizes (`FOLDED_W`, `FOLDED_H`, `CHIP`, row heights) and font sizes are local constants.

## History

- 2026-12-04: Ctrl+right-drag hardness, Colors row, folding library, active brush row.
- 2026-12-05: previews show the whole soft edge.
- 2026-12-06: pointer returns after a resize drag.
- 2026-12-07: Brush cursor filled with the colour.
- 2026-12-12: area review: retagged `fork(brushes)`, this doc, colour chips use the shared colour
  well, popup text through translation, search aliases for the brush panels.

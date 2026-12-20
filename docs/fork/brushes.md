# Brushes

Slug: `brushes` · Code tag: `fork(brushes)` · Last reviewed: 2026-12-19

## What Magnus sees

- **Right-drags change one brush value each**, always sideways (right is more), with any
  painting tool (and Quick Selection), since 2026-12-19:
  - **Shift+right-drag: hardness.** With a shaped (non-round) tip, which has no hardness, the
    drag changes nothing and shows nothing. A plain Shift+right-click still opens the blend mode
    menu.
  - **Ctrl+right-drag: flow** (1–100 %), in tools that paint with flow (Brush, Eraser outside
    Pencil/Block mode, Clone Stamp, History Brush); elsewhere it changes nothing. A plain
    Ctrl+right-click still lists the layers under the pointer, and while the right button is down
    Ctrl does not turn the brush into the temporary Move tool.
  - **Alt+right-drag and Ctrl+Alt+drag: size only.** Up/down no longer changes the hardness (or
    the opacity with "Vary Round Brush Hardness on HUD" off), so that preference no longer affects
    the canvas drag.
  - The circle stays where the drag began, and the readout beside it shows only the value being
    changed ("Diameter", "Hardness" or "Flow").
  (UPSTREAM.md › Brush shortcuts and popup)
- **The pointer returns** to where an Alt+, Shift+ or Ctrl+right-drag began when the drag ends, so the
  brush is where it was. (UPSTREAM.md › Brush resize keeps the brush in place)
- **The brush popup** (right-click with a brush, or the options-bar brush chip; Photoshop's Brush
  Preset picker) starts small: the tip's angle widget, Size, Hardness (round tips), **Flow**
  (tools with flow, since 2026-12-19), an **active
  brush row** (tip, live stroke preview and preset name) and a folded **Brushes** row with the preset count. A click on the Brushes row unfolds
  the library with every group and folder closed; a click on the active brush row unfolds it with
  only the current preset's group open. Folded, the popup is about 290 × 310 points and has no
  grip; unfolded, it takes the size its grip was dragged to (kept across runs). It folds again
  every time it opens. The Background Eraser keeps upstream's own popup. The small colour wheel
  beside the popup, with Switch Colors and Default Colors under it, belongs to the colour area
  (UPSTREAM.md › Compact color picker); the Colors row that was here went on 2026-12-12.
  (UPSTREAM.md › Brush shortcuts and popup)
- **Brush previews show the whole soft edge**: tip thumbnails and stroke previews (Brushes panel,
  brush popup, Brush Tip Shape) fit a soft round tip's whole falloff instead of cutting it flat.
  (UPSTREAM.md › Brush previews show the whole soft edge)
- **The Brush cursor is filled with the colour**: the round cursor of the Brush and Color
  Replacement tools is filled with the foreground colour at half opacity; shaped tips keep their
  outline only. (UPSTREAM.md › Brush cursor filled with the colour)
- **The Brush cursor shows the hardness**: that fill fades toward the circle's edge as the tip's
  dabs do (solid for a hard tip, a soft glow for a soft one), like the Alt+right-drag preview.
  (UPSTREAM.md › Brush cursor shows the hardness)
- **The brush cursor stays while dragging**: a right-drag that changes the size, hardness or flow
  keeps the normal painting cursor where the drag began and changes it live, instead of switching
  to the red preview. The other painting tools (Eraser, Smudge, Dodge…) fill their circle with a
  see-through grey so the hardness shows there too. With Painting Cursors on Standard or Precise, or
  Caps Lock on, the red preview stays. (UPSTREAM.md › Brush cursor stays while dragging)
- **The Eraser shares the Brush's brush**: tip, size, hardness, opacity, flow, smoothing and the
  rest are one brush for both tools, so a change made with one shows in the other. The Eraser's
  Mode (Brush, Pencil, Block) stays its own; other painting tools keep their own brushes.
  (UPSTREAM.md › Eraser shares the Brush's brush)
- Search (Ctrl+Space) finds the Brushes and Brush Settings panels by other apps' names too (Brush
  Library, Brush Presets, Brush Studio, Brush Editor…).

## Why

- 2026-12-04, Magnus paints a lot and wants the most used brush settings and colours one
  right-click away, in a small popup instead of a long preset list. Upstream follows Photoshop
  (Ctrl is the temporary Move tool, the picker always shows the whole library); his choice wins.
- 2026-12-05: soft brushes were clipped flat at the preview edges; he wanted correct previews.
- 2026-12-06: he resizes the brush right where he is about to paint, so it must not move.
- 2026-12-07: he wanted to see the colour he paints with inside the brush circle.
- 2026-12-19: he got a different brush on the Eraser than on the Brush and wants them the same.
- 2026-12-19: he wanted hardness and flow each on their own drag (Shift and Ctrl), the size drag
  to be the size only, and Flow in the popup.
- Must keep working through any sync: the four popup behaviours (folded start, active row, Colors
  row, compact size), Shift+right-drag = hardness, Ctrl+right-drag = flow without the Move tool,
  size-only Alt drags, the one-value readout, the popup's Flow row, the pointer return, the filled
  cursor.

## How it works

No document data. Everything is UI on top of upstream's brush engine and runs through upstream
commands, so each change is journaled (Rule 1): `tools.setBrush` (size/hardness/flow, one `coalesce`
key per drag), `tools.swapColors`, `tools.defaultColors`, and the Color Picker dialog.

- **One-value drags**: `brush_resize::is_hardness_gesture` (Shift alone) and `is_flow_gesture`
  (Ctrl, no Alt/Shift) arm the same resize upstream uses for Alt+right-drag
  (`canvas/paint_mouse.rs` `canvas_buttons`, which also skips the Shift blend mode menu when a
  drag starts). `drag_value` picks `Resize::value` (`DragValue::Size`/`Hardness`/`Flow`);
  `update` sets only that value from the horizontal screen movement (size as upstream's
  `resized` with no vertical part; hardness and flow via `hardened` at upstream's
  `HARDNESS_TRAVEL` rate, flow at least 1 %). `live` (round tip for hardness, `has_flow` for
  flow) makes a drag that can change nothing change and draw nothing. `draw` shows a one-row
  readout. `input/hold_keys.rs` `hr_right_with_brush` keeps Ctrl from becoming the Move tool
  while the right button is down.
  `warp_back` sends `ViewportCommand::CursorPosition` to the anchor on release (and from
  `release_stale`).
- **Popup**: upstream's `brush_picker::body` draws it; it calls `hr_brush_popup::flow_row`
  (shown when `paint_mouse.rs` `show_picker` set `set_flow_row` from `brush_resize::has_flow`),
  `active_row` and `library_toggle`. (`hr_brush_popup::apply` and `ColorPick` now serve the colour wheel's
  Switch/Default buttons.) The fold state is an egui temp
  value (`library_id`), cleared by `brush_picker::open` (`reset`). `paint_mouse.rs` `show_picker`
  sizes the popup: `hr_brush_popup::library_shown` decides compact (`FOLDED_W`, `FOLDED_H`) or
  the dragged size, and hides the grip while folded. In unit tests the additions are off unless a test sets
  `hr_brush_popup::ON_IN_TESTS`, so upstream's picker tests keep testing upstream's picker.
- **Shared Eraser brush**: upstream swaps the session brush per tool in
  `paint_mouse::sync_tool_brush` (saved per tool in `tool_brushes`, `Preferences::tool_brushes`).
  `hr_shared_eraser_brush::slot` maps the Eraser to the Brush there, so `brush_tool` never
  becomes the Eraser and the swap between the two is a no-op. `restore_brushes` maps a saved
  Eraser owner to the Brush and drops a saved Eraser brush; `reset_all` gives the Eraser none.
  Off in unit tests unless a test sets `hr_shared_eraser_brush::ON_IN_TESTS`.
- **Previews**: `panels/brush_preview.rs` `preview_pixels` and `tip_alpha` size a round tip by
  `paint::tip_reach` instead of its radius.
- **Filled cursor**: `canvas.rs` `hr_brush_fill` (Brush, Color Replacement) passes the colour to
  `brush_cursor::cursor`, which draws `tool_cursor::filled_circle` (`Shape::FilledCircle`) for a
  plain round tip; `rasterize` fills every pixel of the disc under the outline (`over`), and the
  painted fallback in `show` fills the circle first. `brush_cursor::hr_falloff` samples
  `paint::tip_falloff` across the drawn circle into `Shape::FilledCircle.falloff`
  (`tool_cursor::Falloff`, `FALLOFF_SAMPLES`), which scales the fill per pixel (`falloff_at`) and
  per ring in the painted fallback (`paint_soft_disc`).
- **Steady cursor while dragging**: the painting cursor branch of `draw_default_tool_cursor` is its
  own function, `canvas.rs` `brush_tip_cursor`. `brush_resize::draw` calls it at the anchor when
  `brush_resize::hr_steady` (tip outline preferences, no Caps Lock), inside
  `tool_cursor::hr_painted`, which makes `native` false so the shapes are painted at the anchor
  instead of becoming the OS cursor at the pointer. Otherwise upstream's red `tip_preview` draws.
  `hr_brush_fill` gives the other brushlike tools `Tokens::hr_cursor_neutral_fill`.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/tools/hr_brush_popup.rs` - Flow row, active brush row, folding library,
    compact size, `apply` for the wheel's Switch/Default; unit tests at the bottom.
  - `crates/ui-egui/src/tools/hr_shared_eraser_brush.rs` - the Eraser's brush slot and its
    tests (`cargo test -p photocraft-ui-egui --lib hr_shared_eraser`).
  - `crates/ui-egui/src/hr_brush_tests.rs` - Shift/Ctrl/Alt+right-drags, Shift/Ctrl+right-click,
    the Flow row, wheel Switch/Default and folding (`cargo test -p photocraft-ui-egui --lib hr_brush`).
- **Hook points in upstream files** (`git grep -n "fork(brushes)"`):
  - `crates/ui-egui/src/tools/brush_resize.rs` - `Resize::value`, `DragValue`,
    `is_hardness_gesture`, `is_flow_gesture`, `drag_value`, `has_flow`, `live`, `hardened`, the
    one-value branches in `pointer`, `update` and `draw`, `warp_back`; tests in
    `brush_resize/tests.rs` and `brush_hud_rate_tests.rs` changed for the size-only drag (marked
    `fork(brushes)`).
  - `crates/ui-egui/src/canvas/paint_mouse.rs` - Shift/Ctrl+right arm the resize, a drag skips
    the blend mode menu; the Flow row flag; compact size, no grip while folded, colours passed to
    `body`.
  - `crates/ui-egui/src/input/hold_keys.rs` - `hr_right_with_brush` in `cmd_move_held`.
  - `crates/ui-egui/src/tools/brush_picker.rs` - `Pick::Color`, `closes`, `open` (fold), `apply`,
    `body`'s `colors` argument, min height only when unfolded, the popup calls (Flow row too).
  - `crates/ui-egui/src/panels/brush_preview.rs` - reach-based sizing in `preview_pixels`,
    `tip_alpha`.
  - `crates/ui-egui/src/tools/brush_cursor.rs` - `cursor`'s `fill` argument.
  - `crates/ui-egui/src/canvas/tool_cursor.rs` - `Shape::FilledCircle`, `filled_circle`, `over`,
    the fill in `show` and `rasterize`.
  - `crates/ui-egui/src/canvas.rs` - `hr_brush_fill` and its call in the brush cursor branch;
    `brush_tip_cursor` (upstream's brush cursor branch moved into a function).
  - `crates/ui-egui/src/tools/brush_resize.rs` - `hr_steady` and the steady cursor in `draw`.
  - `crates/ui-egui/src/canvas/tool_cursor.rs` - `hr_painted`, `hr_painting` and the check in
    `native`.
  - `crates/ui-egui/src/theme.rs` - `Tokens::hr_cursor_neutral_fill`.
  - `crates/ui-egui/src/canvas/paint_mouse.rs` `sync_tool_brush` (`slot`), `tool_memory.rs`
    `restore_brushes`, `tools/tool_reset.rs` `reset_all` - the shared Eraser brush.
  - `crates/ui-egui/src/lib.rs` (`pub use tools::hr_brush_popup`, `mod hr_brush_tests`),
    `tools.rs` (`pub mod hr_brush_popup`), `widgets/tests.rs` (one upstream picker test unfolds
    the library).
- **Shared with the colour area** (tagged there, not here): `tools/hr_brush_wheel.rs`, its call
  and the picker rect in `paint_mouse.rs` `show_picker`, `hr_brush_popup::over_picker` /
  `picker_rect_id` and `dialogs.rs` (Color Picker centred over the popup).
- **Data and settings**: none saved by this area. Egui memory: the fold flag (temp) and
  upstream's persisted picker size. Upstream preferences it reads: `tools.rightClickWithPaintingTools`
  (`brushPicker` opens the popup), `cursors.brushPreviewColor`. `tools.varyRoundBrushHardnessOnHud`
  is hidden from Preferences (`prefs/validate.rs` HIDDEN_UNTIL_IMPLEMENTED): the drag no longer varies hardness.
- **Shared maps**: `GLOSSARY.md` rows Brush popup, Hardness drag, Brush cursor colour fill;
  `hr_labels.rs` FEATURES `window.panel.brushes`, `window.panel.brushSettings` (aliases);
  `COMPONENTS.md` row "Brush popup / brush wheel".

## Depends on / used by

Needs upstream's brush engine, `brush_resize`, `brush_picker`, the Color Picker dialog
(`color_picker_ui::open`) and the shared colour well. Used by the colour area (the brush wheel
sits beside the popup and uses its rect). Removing this area breaks nothing else; the wheel keeps
working beside upstream's picker.

## Removing it entirely

1. Delete `tools/hr_brush_popup.rs`, `tools/hr_shared_eraser_brush.rs` and `hr_brush_tests.rs`;
   drop their lines in `lib.rs` and `tools.rs`. Move `over_picker`/`picker_rect_id` into `hr_brush_wheel.rs` first if the colour
   area stays.
2. Revert every `fork(brushes)` hook to upstream: `brush_picker.rs` (no `Pick::Color`, no
   `colors` argument; update callers in `paint_mouse.rs` and `widgets/tests.rs`),
   `paint_mouse.rs`, `hold_keys.rs`, `brush_resize.rs`, `brush_preview.rs`, `brush_cursor.rs`
   (drop `fill`), `tool_cursor.rs` (drop `FilledCircle` arms, `over` and `hr_painted`),
   `canvas.rs` (inline `brush_tip_cursor` back into `draw_default_tool_cursor`), `theme.rs`
   (`hr_cursor_neutral_fill`),
   `tool_memory.rs` and `tool_reset.rs` (the shared Eraser brush).
3. Remove the GLOSSARY rows, the two `hr_labels.rs` alias rows and the four UPSTREAM.md entries.
4. `cargo check -p photocraft-ui-egui`; `git grep "fork(brushes)"` returns nothing.

## Building on it

- New popup rows go in `hr_brush_popup.rs` as a function `body` calls, returning a `Pick`, never
  by running commands from the draw code. Keep `active()` checks so upstream tests stay valid.
- Colour chips use `widgets::color_swatch_button`; icons `icons::button`; colours `Tokens`.
- New right-button gestures go next to `is_hardness_gesture`/`is_flow_gesture` in
  `brush_resize.rs` (a new `DragValue`) and must keep Ctrl+right-click's layer list,
  Shift+right-click's blend mode menu and Shift+Alt+right (HUD colour picker) working.
- Update this file, the UPSTREAM.md entry, GLOSSARY.md and hr_labels.rs in the same commit.

## On upstream sync

- If upstream reworks the brush picker, the right-button gestures or Ctrl's temporary Move tool,
  re-apply the popup behaviours and the one-value drags on top (ask Magnus only if upstream
  now has its own version).
- If upstream adds its own pointer return or pointer lock to `brush_resize`, drop `warp_back`.
- If upstream changes how previews are sized and soft tips are no longer clipped, keep theirs.
- If upstream changes `Shape` or `rasterize` in `tool_cursor.rs`, keep the `FilledCircle` arms.
- Run `cargo test -p photocraft-ui-egui --lib hr_brush` after a sync.

## Known weaknesses

- The colour in the filled cursor is the same display colour as the colour chips (raw
  foreground, no colour management), so on CMYK/Lab documents it can differ slightly from the
  painted result. Same for every colour chip in the app.
- Popup sizes (`FOLDED_W`, `FOLDED_H`, row heights) and font sizes are local constants.

## History

- 2026-12-04: Ctrl+right-drag hardness, Colors row, folding library, active brush row.
- 2026-12-05: previews show the whole soft edge.
- 2026-12-06: pointer returns after a resize drag.
- 2026-12-12: Colors row removed (Switch/Default under the colour wheel, colour area).
- 2026-12-07: Brush cursor filled with the colour.
- 2026-12-17: shaped tips ignore the hardness drag; filled cursor uses the shared display colour
- 2026-12-19: Shift+right-drag = hardness, Ctrl+right-drag = flow, Alt drags size only, one-value
  readout, Flow row in the popup.
  (`cursors::display_color`) and has a test; four upstream brush picker tests switched on again.
- 2026-12-19: Brush cursor fill fades with the hardness (test `filled_circle_fades_with_the_falloff`).
- 2026-12-19: the brush cursor stays and changes live during a right-drag; grey fill for the other
  painting tools.
- 2026-12-12: area review: retagged `fork(brushes)`, this doc, colour chips use the shared colour
  well, popup text through translation, search aliases for the brush panels.

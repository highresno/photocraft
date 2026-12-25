# Vector panels

Slug: `vector-panels` · Code tag: `fork(vector-panels)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Stroke panel** (UPSTREAM.md › Stroke panel): Window › Stroke, a tab of the Character group.
  Weight with Vector's preset list, Cap, Corner + Limit, Align Stroke, Dashed Line with three
  dash/gap pairs (px), Profile (varying width, the same menu as the Width tool's options:
  `panels/hr_width_profiles.rs`, saved profiles in the tool option `hr_width_profiles`), and for line shapes arrowheads on/off, swap and width/length scale. Edits
  every selected shape (and the shapes of a selected Vector layer), one History step per gesture.
  Cap/Corner/Align/Limit/dashes only change shapes that already have a stroke; Weight adds a
  stroke in the Stroke chip's colour. With differing shapes Weight shows "—" and a toggle lights
  only when all share it.
- **Align panel** (UPSTREAM.md › Align panel like Vector's): Window › Align. Align Objects (with
  Horizontal & Vertical Align Center), Distribute Objects, Distribute Spacing with a value, Align
  To Selection / Key Object / Artboard. The key object is the active layer and stays put; one
  layer aligns to its artboard.
- **Pathfinder panel** (UPSTREAM.md › Merge Shapes panel, › Align panel like Vector's): Window ›
  Pathfinder (panel id still `mergeShapes`). Shape Modes (Alt-click: compound shape), Expand,
  Pathfinders (Divide, Trim, Merge, Crop, Outline, Minus Back; Divide/Outline work on one shape),
  panel menu with Repeat, Pathfinder Options (precision, remove redundant points, remove
  unpainted), Make/Expand Compound Shape.
- **Fill and Stroke chips** (UPSTREAM.md › Fill and stroke chips, › Gradient chips stay inside
  their box): in Vector mode or with a shape/Pen/path tool (and no mask targeted) the toolbar's
  colour chips are Fill (front) and Stroke (back, a ring). They show the selected shapes' paint
  ("?" when they differ, red slash for None), and a new colour from the Color Picker, Color panel,
  Swatches recolours every selected shape. X swaps, D resets (white fill, black
  stroke), None button under the fill chip (Alt: stroke), right-click menu Color / Gradient / None.
  The options bar and Properties › Appearance have the same Fill, swap button, Stroke and width,
  and reach every selected shape (Direct Selection picks included).
- **Gradients on shapes** (UPSTREAM.md › Pixel tools on vectors, 2026-12-08 parts): the Gradient
  tool fills the selected shapes (one shared gradient across several), and the shape's gradient
  is edited exactly like a Gradient Fill layer's (canvas handles, Gradient Editor, options bar).
  Clicking a gradient Fill chip opens the Gradient Editor on the shape.
- **Paint on shapes without rasterizing** (UPSTREAM.md › Pixel tools on vectors, › Paint on a new
  layer above): brushes paint on a new clipped layer above a shape; Eraser uses a mask; Paint
  Bucket sets the clicked shape's fill; painting a Smart Object, type or fill layer paints on a new
  empty layer above it.

## Why

- 2026-12-05: Magnus wanted Vector's Stroke, Align and Pathfinder panels in Photo, and the colour
  chips to drive vector shapes like in Vector/Illustrator.
- 2026-12-07: "colour everything selected on the canvas, like Illustrator" (Direct Selection picks,
  options bar and Properties reach all selected shapes).
- 2026-12-08: shape gradients were hard to edit; they must work like Illustrator's (grill: the
  Gradient tool fills the SELECTED shapes only; several share one gradient).
- 2026-12-09: X with a mask targeted must not touch the shape (chips follow the mask then).
- Phase 1 of the vector + pixel plan: never rasterize silently (Affinity-style).

Must keep working: one History step per gesture, mask targets taking over the chips, upstream's
`layer.align.*` / `layer.distribute.*` unchanged, saved layouts finding panel id `mergeShapes`.

## How it works

No new document fields: everything edits upstream's `ShapeLayer.fill` / `.stroke` (`ShapeStroke`)
and `LiveShape::ArrowLine` through upstream's `shape.edit`, so files and PSD are unchanged.

**Engine commands** (registered from `cmd/hr_registry.rs`): `vector.pathfinder`
(`cmd/hr_pathfinder_cmds.rs`, uses `hr-pathops`), `align.objects`, `align.distribute`,
`align.distributeSpacing` (`cmd/layer_multi_cmds/hr_align.rs`, reuses `align_bounds`,
`move_layers`, `with_links`, `top_level`), `vector.paintInside`, `vector.fillAt`,
`vector.gradientFill` (`cmd/hr_vector_paint_cmds.rs`). `gradient.fill.set/.stop/.get` take a shape
through fork lines in `gradient_fill_cmds.rs` (helpers `layer_gradient`, `gradient_frame`,
`put_gradient`, `edit_group`, `shared_gradient`, `edit_many`). Compound shapes reuse upstream's
`layer.combineShapes.*`.

**One place per rule.**
- What "selected shapes" are, the vector context, chips' shown paint, swap/default/None, and the
  multi-shape `shape.edit`: `tools/hr_shape_paint.rs` (`vector_context`, `targets`,
  `direct_picks`, `sync`, `adopt`, `paint_changed`, `edit_all`, `edit_each`, `swap`, `defaults`, `set_none`,
  `shown`, `mixed`, `paint_chip`). Every caller (toolbar, apply_color, options bar, Properties,
  Color Picker, Style Picker, shortcuts) goes through it.
- Panel buttons and hints: `panels/hr_vector_panels.rs` `icon_button`, `hint` (COMPONENTS.md; also
  used by masks, transform and linked-shape panels).
- Gradient chip drawing: `widgets::gradient_rounded` (COMPONENTS.md).
- Chip colours with a fixed meaning: `hr_tokens::chip`.
- Which pixel tool does what on a shape: `tools/hr_vector_paint.rs` `action`.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/panels/hr_stroke_panel.rs` - Stroke panel (+ test); edits through
    `hr_shape_paint::edit_each`, the loop `edit_all` uses too.
  - `crates/ui-egui/src/panels/hr_vector_panels.rs` - Align and Pathfinder panels, shared
    `icon_button`/`hint`.
  - `crates/ui-egui/src/tools/hr_shape_paint.rs` - Fill/Stroke chips logic, drawing, tests.
  - `crates/ui-egui/src/tools/hr_vector_paint.rs` - pixel tools and Gradient tool on shapes,
    `press_new_layer`.
  - `crates/engine/src/cmd/hr_pathfinder_cmds.rs`, `cmd/layer_multi_cmds/hr_align.rs`,
    `cmd/hr_vector_paint_cmds.rs` - engine commands (+ tests).
  - Icons `assets/icons/path-op-{divide,trim,crop,outline,minus-back}.svg`, `assets/icons/dc-*.svg`
    (16, from Vector); ATTRIBUTION.md rows 18-19.
- **Hook points in upstream files** (`git grep -n "fork(vector-panels"`):
  - Engine: `cmd.rs` (mods `hr_pathfinder_cmds`, `hr_vector_paint_cmds`), `lib.rs` (re-export),
    `cmd/layer_multi_cmds.rs` (mod `hr_align`), `cmd/gradient_fill_cmds.rs` (shape gradients, 6
    lines), `cmd/brush_cmds.rs` (Eraser hides on a shape's mask, `hr_vector_mask`),
    `presets/gradients.rs` (a gradient preset keeps a shape's layout).
  - Registration: `cmd/hr_registry.rs` lines for the three spec lists (search-names' file).
  - UI wiring: `lib.rs`, `tools.rs` (`align_bar` pub(crate), mods), `panels.rs` (mods),
    `panels/dock.rs` (Character tabs 2-4 bodies), `dock.rs` (Character tab names, shared with
    image-trace), `panels/panel_docking.rs` (PANELS rows, icons), `menu_catalog.rs` (Window ›
    Align, Pathfinder, Stroke), `icon_data.rs` (icons), `scripts/fork/hugeicons.py` (RENAME).
  - Chips: `panels/toolbar.rs` (`color_chips`: sync, Fill/Stroke tips, gradient click, None
    button and menus, swap/default, `hr_chip`), `panels/apply_color.rs` (`recolour`
    pub(crate), `background_changed`, foreground hook), `panels/color.rs`,
    `panels/color_panel_ui.rs`, `panels/swatches_ui.rs`, `dialogs/color_picker_ui.rs`
    (background → stroke), `dialogs/shape_fill_ui.rs` (`edit_all`), `input/shortcut_dispatch.rs`
    (X/D), `tools/shape_options.rs` and `tools/vector_ui/options.rs` ("?", width field, swap,
    `edit_all`), `tools/shape_paint_ui.rs` (`gradient_rounded`, `paint_mixed`),
    `widgets/color.rs` (`gradient_rounded`).
  - Gradients and paint: `tools/gradient_ui.rs` (shape widget, `fill_of`/`frame_of`, drag,
    preview, no handles without shapes), `canvas/tool_input.rs` (press: paint on shapes, new
    layer above).
  - Also calling in from other areas: `panels/layers.rs` `header_targets` (`direct_picks`,
    layers-panel), `tools/hr_style_picker.rs`, `hr_mask_props.rs`,
    `hr_transform_panel.rs`, `hr_linked_ui.rs` (`icon_button`/`hint`).
- **Data and settings**: no doc or `.pcraft` fields. egui-persisted UI memory under
  `hr-vector-panels`: `pf-options` (precision, remove redundant, remove unpainted), `pf-last`
  (Repeat), `align-to`, `align-spacing`. Upstream `ToolOptions` fields used as the next shape's
  paint: `shape_fill`, `shape_fill_gradient`, `shape_stroke_gradient`, `stroke_width`,
  `shape_stroke`; `hr_vector_toolbar` (toolbar area) decides the vector context.
- **Shared maps**: `hr_labels.rs` FEATURES rows `window.panel.mergeShapes`, `window.panel.align`,
  `window.panel.stroke`, `vector.paintInside`; GLOSSARY.md rows Pathfinder, Align, Stroke panel,
  Fill and Stroke chips, Gradient fill; COMPONENTS.md rows panel icon buttons, Swap button,
  gradient chip; `hr_tokens::chip`.
- **Search**: the three panels are found through their Window rows; `vector.pathfinder`,
  `align.*`, `vector.fillAt`, `vector.gradientFill` are in `hr_search.rs` `INTERNAL` (panel or
  tool steps with their own params).

## Depends on / used by

- Needs: [vector-layers](vector-layers.md) (Vector layer rules, `hr-pathops`/`hr-vgeom`),
  [toolbar](toolbar.md) (Vector mode flag, toolbar chips' place), [masks](masks.md)
  (`any_mask_targeted`), [vector-effects](vector-effects.md) (`is_generated` skips effect output),
  upstream `shape.edit`, `gradient.fill.*`, `layer.combineShapes.*`.
- Used by: [vector-tools](vector-tools.md) (swap button, Fill/Stroke in the Pen bar, Detach
  scopes in `hr_pathfinder_cmds`), [masks](masks.md) / transform / linked shapes (`icon_button`,
  `hint`), [layers-panel](layers-panel.md) (`direct_picks`), Style Picker
  ([colour](colour.md), [toolbar](toolbar.md)).

## Removing it entirely

1. Delete the own files and icons above; drop ATTRIBUTION.md rows 18-19 (keep path-op icons that
   the Pen bar uses: `path-op-{new-layer,combine,subtract,intersect,exclude,merge}`).
2. Revert every `fork(vector-panels` line (`git grep -n "fork(vector-panels"`) to upstream; in
   `dock.rs` keep the Image Trace tab name; remove the hr_registry spec lines.
3. Replace `icon_button`/`hint` callers in masks, transform and linked-shape panels with a shared
   widget elsewhere first (they import them from `hr_vector_panels`).
4. Remove the FEATURES, GLOSSARY, COMPONENTS rows and `hr_tokens::chip`.
5. No file migration needed (no saved fields). Saved layouts with the `align`, `mergeShapes`,
   `stroke` tabs drop them on restore.
6. Check: `cargo check -p photocraft-engine -p photocraft-ui-egui --tests`,
   `git grep "fork(vector-panels"` empty.

## Building on it

- A new stroke option goes in `hr_stroke_panel.rs` through `set_stroke` (stroked shapes only) and
  upstream `shape.edit` params; a new paint behaviour in `hr_shape_paint.rs` so every surface
  (chips, options bar, Properties, Color Picker) gets it at once. Never call `shape.edit` for
  fill/stroke from a new place without `edit_all` (or `edit_each` when each shape needs its own
  fields, as the Stroke panel does).
- New Align or Pathfinder operations: engine first (`hr_align.rs`, `hr_pathfinder_cmds.rs`, with
  a graceful-failure test), then a button through `icon_button`.
- Shape gradients: extend `hr_vector_paint_cmds.rs` helpers, not `gradient_ui.rs`.
- Same commit: this file, UPSTREAM.md entry with `- Area:` line, GLOSSARY/COMPONENTS rows,
  `hr_labels` aliases for other apps' names.

## On upstream sync

- If upstream reworks the colour chips or `apply_color`, keep the `hr_shape_paint` calls (sync,
  chip drawing, swap/default/none in a vector context, background → stroke) and the mask check.
- If upstream adds its own stroke panel or changes `ShapeStroke`, map the Stroke panel to it.
- If upstream lets `gradient.fill.*` edit shape fills itself, drop our helpers.
- If upstream changes the press order in `tool_input.rs`, keep our calls before the rasterize
  prompt; upstream rasterize-prompt tests expect the prompt for tools we now handle.
- If upstream gives Character its own tabs or a new panel registry, move the three panels with
  them (keep id `mergeShapes`).
- `hr_align` reuses `align_bounds`, `move_layers`, `with_links`, `top_level` from
  `layer_multi_cmds`; follow their renames.

## Known weaknesses

- No arrowhead library, dash alignment, Trap or Use Preview Bounds (Photo's shape
  model lacks them); arrowheads only on line shapes.
- The key object is not highlighted on the canvas, and changes only by clicking another layer.
- Pathfinder Options and Align To live in egui UI memory, not Preferences (lost if that resets).
- The chips copy the selected shape's paint into the foreground/background colours; since
  2026-12-12 Pixel and Vector keep separate pairs, so the pixel colours come back on leaving
  ([colour](colour.md) › Pixel and Vector colours).
- The name "Pathfinder" is Illustrator's feature name (Magnus's choice; upstream's naming rule
  would avoid it).

## History

- 2026-12-05: Stroke, Align, Pathfinder panels and Fill/Stroke chips (`92d034ac8` and following).
- 2026-12-07: all selected shapes, "?" for differing paints.
- 2026-12-08: shape gradients edited like Gradient Fill layers; shared gradient on several shapes.
- 2026-12-09: chips follow a targeted mask; gradient chips clipped to their box.
- 2026-12-12: area review: tags, this doc, Stroke panel no longer adds strokes from Cap/Corner/
  Align, Pathfinder one-shape hint, chip tokens, search aliases.
- 2026-12-12: invisible cleanup: the Stroke panel and `edit_all` share one "edit every selected
  shape" loop (`edit_each`).
- 2026-12-23: Profile row (UPSTREAM.md › Width tool).
- 2026-12-25: retouching works on vectors, on a new layer above, in one undo step (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: drawing an open line keeps the fill for your next shapes (UPSTREAM.md › Fixes from
  the full app test).

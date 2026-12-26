# Vector effects

Slug: `vector-effects` · Code tag: `fork(vector-effects)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Live vector effects in the Effects list** (UPSTREAM.md › Live Symmetry and Offset Path;
  › More live vector effects): a Vector layer (or one shape in it) can hold vector effects, in
  the same Effects list as the pixel effects: eye, delete, duplicate, drag to reorder, drag to
  another Vector layer or shape (refused on pixel layers), effect mask. They run bottom to top,
  before the pixel effects. Added from the Effects menu's **Vector** tab, the Layers
  vector-effects button and Search. Fifteen effects in four groups:
  - Path: **Symmetry** (Vertical, Horizontal, Both, Radial 2–32 with Mirror; Angle, Center,
    Weld, Clip; axis with centre and turn handles on the image), **Offset Path** (Outside /
    Inside, Distance, Round / Miter / Bevel joins; also stroke-only shapes and open lines).
  - Warp: **Lattice Warp** (1–16 × 1–16 grid round the shapes, Smooth / Straight, Start From
    presets Arc … Rise, Reset; drag grid points on the image, ⇧ keeps a point on its row or column).
  - Shape: **Trim Path** (Start, End, Offset; all paths as one run, or Each Path Separately),
    **Roughen**, **Zig Zag**, **Round Corners**, **Pucker & Bloat**, **Twist** (with
    Smoothness), **Repeat** (Radial, Grid, Along a Path = a chosen shape of the layer, the top one by default,
    is the guide), **Blend** (steps from each shape to the next one up, straight or along a
    chosen Path shape), **Copy Shape** (each shape drawn as a
    live copy of a shape picked from Layers).
  - Fill: **Halftone**, **Line Fill**, **Scribble Fill** (real shapes that replace the fill, the
    stroke or both; size follows an Even / Linear / Radial ramp, or the replaced paint's own
    gradient: "Fill's Gradient").
- **Settings** look like the pixel effects' (UPSTREAM.md › Vector Effects test notes): a click
  shows them in Properties, a double-click in the settings window; every number is a slider row
  whose double-click puts the default back, every choice a row with a dim label. Numbers and
  Lattice Warp points can be keyframed in Animation mode.
- **Like Blender modifiers** (› More live vector effects; › Vector Effects test notes): the drawn
  shapes keep their own points; the result shapes are never picked, listed, edited, combined or
  painted. A click on a result picks the drawn shape. **Apply** (in an effect's settings) bakes
  that effect and the shown vector effects below it into the shapes; those above stay live.
- **Effects on one shape** (› Vector Effects test notes): with a shape selected, a new vector
  effect goes on that shape only (Symmetry and Blend always go on the layer). Its effects run
  before the layer's.
- **Vector-native Stroke and Color Overlay** (› Vector-native effects): on a Vector layer at
  Fill 100 % a Stroke effect is a real vector stroke round everything the layer shows and a Color
  Overlay (Normal, 100 %) recolours the shapes; elsewhere they stay pixel effects.
- **Vector-native Extrude** (› Extrude): on a Vector layer its sides are generated shapes behind all
  the fronts when colours are solid and opaque, without Fade, up to 40 shapes; else pixels.
- **Apply All Effects / Apply Vector Effects** (layer and effect-row right-click; Search):
  Vector layer: vector effects become shapes, then shown pixel effects merge the layer into
  pixels (Apply Vector Effects keeps it vectors); any other layer: Rasterize Layer Style. On a
  single shape inside a Vector layer the row says **Apply Vector Effects** (it bakes only the
  shape's vector effects; its pixel effects stay live), since 2026-12-12.
- **Effects work the same everywhere** (› Effects work the same everywhere): a shape's pixel
  effects show at once and run once on all its results (one generated "(Effects)" group).

## Why

- 2026-12-06: Magnus approved the Symmetry spec and asked for Offset Path in/out (phase 4).
- 2026-12-07: "they must sit in the Effects list like Gaussian Blur"; then the eleven more
  effects plus a Blender-like lattice he named **Lattice Warp** (not "Envelope Distort").
- 2026-12-07 21:17: effects must behave like Blender modifiers and never touch his base points
  until he applies.
- 2026-12-07: an effect behaves natively for the layer kind it is on (Stroke = vector stroke on a
  Vector layer). Rule for every future effect.
- 2026-12-07: two kinds, "Vector Effects" and "Pixel Effects"; no trailing "…" on names.
- 2026-12-08 (test notes): results are never editable before Apply; Trim, Offset, Halftone,
  Twist and slider fixes; effects on single shapes; Copy Shape.
- 2026-12-08/09: "effects work the same everywhere" (FORK.md standing rule).

Must keep working: drawn shapes untouched until Apply; PSD/SVG/`.pcraft` export the results as
real shapes; old files with `hrphoto:vectorFx` XMP open with their effects in the list.

## How it works

**Data.** A vector effect is a stage of the layer's live Effects list (`Effects::live`,
`photocraft_doc::SmartFilter`) whose command starts with `vector.fx.` (`VECTOR_STAGE_PREFIX`,
`is_vector_stage`); its settings are the stage params. A Stroke / Color Overlay stage drawn as
vectors is tagged `__hrVector` (`VECTOR_NATIVE`) by `hr_vector_native::mark`.
`photocraft_doc::is_vector_filter` (vector stage or tagged) is the ONE test the pixel stack uses
to skip a stage. No new doc or manifest field: stages, params and layer XMP are saved as they are.

**Results.** After every edit (`Session::edit_with`) and when a document opens (`add_document`),
`hr_vector_fx::refresh` rebuilds, per Vector layer, real shape layers right above each drawn
shape (XMP `hrphoto:fxOf` = source id; `is_generated`, `source_of`), and sets the drawn shape to
Fill `HIDDEN` (1e-6) so only the results show; the source's own Fill is remembered on the results
(`hrphoto:fxFill`) and comes back when the effects go. A Vector layer's `hrphoto:fxKey` (a hash
of ops, masks, sources, pixel effects, Copy Shape sources) skips the rebuild when nothing changed.
Bounds: `MAX_GENERATED` 4000 results, `more::MAX_POINTS` 20 000 points, clamped params.

**Geometry.** `hr_vector_fx::op_of` turns a stage into an `Op` (`Symmetry`, `Offset`, `More(more::Fx)`);
`pieces` / `geometry` run the ops on a shape's path with a `Ctx` (guide outline for Along a Path,
next shape for Blend, Trim run, Copy Shape sources). `more` (`hr_vector_fx_more.rs`) holds the
eleven newer effects, `copy` Copy Shape, `shape` effects on one shape (`own_ops`, `expand_shape`),
`masks` effect masks (switch combinations, shared with the masks area).

**Commands.** `vector.fx.<name>` (15, add a stage, `more_spec!` in `hr_vector_fx::specs`),
`vector.effects` (scripts: edit the first stage of each kind; `{"apply": index}` = Apply),
`layer.effects.applyAll` / `layer.effects.applyVector` (`hr_apply_effects.rs`). Stage edits use
the live-effects commands (`layer.smartFilter.setParams`, `.setVisible`, `.delete`,
`layer.liveEffects.duplicate`).

**Moves.** `hr_vector_fx::follow_layer_move` moves Symmetry/Repeat centres and the lattice box
when the whole Vector layer moved; `not_generated` keeps a result from becoming the active layer.

**UI.** `panels/hr_vector_fx_list.rs` is the ONE list (command id, icon, group); names come from
the engine label through `hr_labels::FEATURES`. `hr_vector_fx_ui::stage_page` draws an effect's
page (called by `hr_fx_props::show_filter`) under the shared `hr_fx_props::effect_header`, with `pick_row`, `number_row`, `hint`;
`hr_vector_fx_more_ui::form` draws the newer effects from field tables, and the lattice page.
On-canvas: Symmetry axis (`hr_vector_fx_ui::draw` / `pointer`) and lattice grid
(`hr_vector_fx_more_ui`), colour `hr_tokens::EFFECT_GUIDE`.

## Files

- **Own files** (delete on removal):
  - `crates/engine/src/cmd/hr_vector_fx.rs` - stages (`Op`, `op_of`), settings, XMP markers,
    migration, `is_generated` / `source_of`; declares the parts below and re-exports their API.
  - `crates/engine/src/cmd/hr_vector_fx_geom.rs` - Symmetry copies and clip, Offset Path, Blend
    looks, `pieces` / `geometry` (`Ctx`).
  - `crates/engine/src/cmd/hr_vector_fx_regen.rs` - `refresh` (split into `needs_refresh`,
    `vector_layers`, `layer_key`, `regenerate`, `generate_source`, `result_shape`,
    `tidy_outside`), results placement, `follow_layer_move`.
  - `crates/engine/src/cmd/hr_vector_fx_cmds.rs` - commands, `expand` (Apply), `specs`.
  - `crates/engine/src/cmd/hr_vector_fx_more.rs` - Lattice Warp … Scribble Fill, Blend, Copy Shape
    params, `parse`, `apply`; parts: `hr_vector_fx_more_paths.rs` (Trim, Roughen, Zig Zag, Pucker &
    Bloat, Twist, Repeat, Blend steps, curve helpers), `hr_vector_fx_more_lattice.rs` (Lattice
    Warp), `hr_vector_fx_more_fills.rs` (Halftone, Line Fill, Scribble).
  - `crates/engine/src/cmd/hr_vector_fx_copy.rs` - Copy Shape sources.
  - `crates/engine/src/cmd/hr_vector_fx_shape.rs` - effects on one shape.
  - `crates/engine/src/cmd/hr_vector_fx_masks.rs` - effect masks on vectors (shared with [masks](masks.md)).
  - `crates/engine/src/cmd/hr_vector_fx_tests.rs`, `hr_vector_fx_more_tests.rs` - tests.
  - `crates/engine/src/cmd/hr_vector_native.rs` - Stroke / Color Overlay as vectors.
  - `crates/engine/src/cmd/hr_vector_extrude.rs`, `hr_vector_extrude_tests.rs` - Extrude's sides as shapes
    (`SideStage` in `hr_vector_fx_regen.rs`).
  - `crates/engine/src/cmd/hr_apply_effects.rs` - Apply All / Apply Vector Effects.
  - `crates/ui-egui/src/panels/hr_vector_fx_list.rs`, `hr_vector_fx_ui.rs`, `hr_vector_fx_more_ui.rs` - UI.
- **Hook points in upstream files** (`git grep -n "fork(vector-effects"`):
  - `crates/doc/src/lib.rs` - `VECTOR_STAGE_PREFIX`, `is_vector_stage`, `VECTOR_NATIVE`,
    `is_vector_filter`; `live_active` skips vector-only stacks.
  - `crates/doc/src/hr_anim.rs` - `FX_VECTOR` / `VECTOR_FIELDS`, `FX_LATTICE`, `Loc` for vector slots.
  - `crates/engine/src/cmd.rs` - module lines.
  - `crates/engine/src/session/execute.rs` - `follow_layer_move`, `refresh`, `not_generated` in `edit_with`.
  - `crates/engine/src/session/documents.rs` - `refresh` on open.
  - `crates/engine/src/cmd/pick_cmds.rs`, `layer_multi_cmds/selection.rs` - a result picks/selects its source.
  - `crates/engine/src/cmd/hr_pathfinder_cmds.rs`, `hr_shape_builder_cmds.rs`, `hr_vector_tools_cmds.rs`,
    `hr_anim_cmds.rs` - skip results; animated effects regenerate.
  - `crates/io/src/hr_vector_export.rs`, `psd_export/document.rs` - vector stages are already shapes.
  - `crates/ui-egui/src/panels.rs` (modules), `panels/layers.rs` (results not listed),
    `panels/layer_menu_ui.rs` (Apply All / Apply Vector Effects), `canvas/tool_input.rs` (axis
    handles), `tools/vector_ui/overlay.rs` (axis drawing), `tools/vector_ui/path_ops.rs`,
    `tools/direct_select.rs`, `tools/hr_anchor_edit.rs`, `tools/hr_move_select.rs`,
    `tools/hr_shape_paint.rs`, `tools/hr_vector_tools.rs` (results are never edited).
  - `crates/ui-egui/src/hr_tokens.rs` - `EFFECT_GUIDE`.
- **Callers tagged by other areas**: `fx_layer_cmds.rs`, `fx_layer_cmds/hr_transfer.rs`
  (`takes_vector_effects`), `smart_cmds/rendering.rs`, `hr_live_draft.rs` ([live-effects](live-effects.md));
  `menus/hr_effects_tabs.rs`, `menus/bar.rs`, `menus/enable_rules.rs`, `panels/hr_fx_props.rs`,
  `panels/smart_ui.rs` (`lands_on`); `hr_search.rs`, `dialogs/hr_palette.rs`
  ([search-names](search-names.md)); `hr_linked.rs`, `tools/hr_live_shape.rs`, `tools/hr_vector_paint.rs`,
  `hr_vector_paint_cmds.rs` ([vector-tools](vector-tools.md)); `panels/hr_vector_panels.rs`,
  `panels/hr_layers_finder.rs`; doc `hr_fill.rs` (`keeps_fill`).
- **Data and settings**: stage commands `vector.fx.*` and their params (saved with the live
  list); params key `__hrVector`; layer XMP `hrphoto:fxOf`, `hrphoto:fxKey`, `hrphoto:fxFill`,
  legacy `hrphoto:vectorFx` (migrated on open by `hr_vector_fx::migrate`). Animation slots
  `0x6000+` (`FX_VECTOR`) and `0x6800+` (`FX_LATTICE`). No preferences.
- **Shared maps**: `hr_labels.rs` FEATURES rows `vector.fx.*`, `layer.effects.applyAll` /
  `applyVector`; `GLOSSARY.md` rows (Vector effect, result shape, Apply, the effects); `COMPONENTS.md`
  (vector effect settings rows).

## Depends on / used by

- Needs [vector-layers](vector-layers.md) (`hr_vector_layer`, `hr-*` geometry crates),
  [live-effects](live-effects.md) (the Effects list, stage commands, settings window),
  [masks](masks.md) (effect masks), [animation](animation.md) (keyframe slots).
- Used by: [vector-tools](vector-tools.md) and [vector-panels](vector-panels.md) (skip results),
  [search-names](search-names.md) (the list), [smart-objects-io](smart-objects-io.md) (export).
  Removing this area breaks: none of those at runtime once their `is_generated` /
  `is_vector_filter` calls are removed with it.

## Removing it entirely

1. Delete the own files above (keep `hr_vector_fx_masks.rs` only if moved to masks; it needs this area).
2. Revert every `fork(vector-effects)` line (`git grep -n "fork(vector-effects"`), and the
   callers listed above (they call `is_generated`, `source_of`, `refresh`, `hr_vector_fx_list`).
3. Keep `is_vector_stage` / `is_vector_filter` returning false (or drop the stages on open) so old
   files with vector stages don't hand them to the pixel stack. Drop the anim slots.
4. Remove the FEATURES rows, GLOSSARY rows, `EFFECT_GUIDE`, and the UPSTREAM.md entries.
5. `cargo check -p photocraft-doc -p photocraft-engine -p photocraft-io -p photocraft-ui-egui`;
   `git grep "fork(vector-effects"` returns nothing.

## Building on it

- A new vector effect: its params struct in `hr_vector_fx_more.rs` (`Fx` arm, `parse`,
  `COMMANDS`), its geometry in the matching part (`_paths`, `_lattice`, `_fills`), one `more_spec!` line, one row in `hr_vector_fx_list::VECTOR_EFFECTS`, a
  field table in `hr_vector_fx_more_ui.rs` (numbers through `slider_row_with` with a reset), a
  FEATURES row with other apps' names, a GLOSSARY row. Animatable numbers go in `VECTOR_FIELDS`.
- Results must stay out of every edit tool: use `is_generated` / `source_of`, never a new marker.
- A pixel effect that makes sense as vectors: a `native` arm in `hr_vector_native.rs`.
- Guards: `hr_vector_fx_tests.rs`, `hr_vector_fx_more_tests.rs`, `fx_layer_cmds/hr_everywhere_tests.rs`,
  `hr_vector_fx_list` test (every effect listed once).
- Update this file, UPSTREAM.md (with an `Area:` line), GLOSSARY.md and hr_labels.rs in the same commit.

## On upstream sync

Upstream knows nothing about it; results are ordinary shape layers. Watch upstream changes to
`edit_with` / `add_document` (the refresh hooks), pick and selection code, the smart filter list
(`SmartFilter` fields), PSD export of smart filters, and `layer.rasterize.layerStyle`.

## Known weaknesses

- Every edit rebuilds all Vector layers' keys (`refresh` walks the document); fine so far.
- Blend along a Path bends each pair's steps on the same spine (ends pinned to the two shapes'
  middles); with three or more shapes every pair follows the whole spine. Steps are not turned
  with it.

## History

- 2026-12-06: Symmetry and Offset Path (XMP), moved into the Effects list on 2026-12-07.
- 2026-12-07: eleven more effects, Along a Path, Blend (`ea75c12`, `40cae8f`); modifiers rule,
  Apply (`4c3f32b`); vector-native Stroke / Color Overlay, Apply All Effects (`41a3dee`).
- 2026-12-08: results never editable (`f67c258`), axis drag (`a9e2683`), Offset on strokes,
  Trim run, Apply To, Twist Smoothness, shared settings rows (`57d4772`), single shapes
  (`12ddace`), Copy Shape (`ce7a145`), effect masks (`cdec4d8`).
- 2026-12-09: effects the same everywhere (`eba9482`), Fill split (`9adcf3e`).
- 2026-12-12: area review: tags, this page, one guide colour token, shared hint, slider resets,
  baked names, hidden pixel effects no longer rasterize on Apply All, search aliases.
- 2026-12-12: invisible cleanup: `hr_vector_fx.rs` and `hr_vector_fx_more.rs` split into focused
  files (pure moves), `refresh` split into small functions (clippy's complexity limit passes).
- 2026-12-12: a single shape's menu row reads "Apply Vector Effects" (`layer_menu_ui::apply_label`,
  `hr_apply_effects::bakes_shape_only`).
- 2026-12-12: sliders reach the engine's limits: Blend Steps 1–500, Repeat Radial Copies 1–100.
- 2026-12-15: Lattice Warp shapes follow a dragged point live (one undo step per drag); Twist
  `center` param + handle and Repeat (Radial) circle handle (`panels/hr_vector_fx_points.rs`);
  Roughen's wiggle is keyed per segment.
- 2026-12-17: Repeat › Along a Path picks its path shape (`hr_vector_fx::guide_choices`,
  `Kind::Guide`); Halftone / Line Fill ramp "Fill's Gradient" (`more::Shade`,
  `hr_vector_fx_geom::shade_of`); Blend `spine` (`more::blend_on_spine`, `Ctx::spine`, regen
  `spine_id`/`spine_pd`).
- 2026-12-26: Extrude's sides as vector shapes.

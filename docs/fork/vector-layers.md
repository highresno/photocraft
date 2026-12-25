# Vector layers and vector engine

Slug: `vector-layers` · Code tag: `fork(vector-layers)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Vector layers** (UPSTREAM.md › Vector layers): one layer that holds many shapes, each with
  its own fill and stroke, like an Illustrator layer. Layers panel: kind "Vector Layer", folds
  with a caret, collapsed when new. Properties says "Vector Layer" / "Vector Shape". Every new
  shape (shape tools, Pen in Vector mode, Path to Vector, paste as Vector) lands in the active
  Vector layer, in the one the active layer is inside, or in a new "Vector N".
- **One vector layer type** (UPSTREAM.md › One vector layer type): a loose shape layer (from a
  PSD/SVG/PDF/Affinity file, Ungroup, dragged out, Type to Shape…) is wrapped in its own Vector
  layer, in the same History step or as the file opens. Photoshop still gets a plain shape layer
  when a Vector layer holds one shape and has neutral properties.
- **Emptied Vector layers go away** (UPSTREAM.md › Emptied Vector layers go away): delete, cut or
  move out the last shape and the Vector layer goes too, in the same step.
- **Sharp type and shapes when zoomed in** (UPSTREAM.md › Sharp type and shapes when zoomed in):
  past 100 % the part in view is re-rendered at the zoom's scale in the background (~0.1 s after
  the view settles) and drawn over the canvas. Exports never change. Effect layers, live effects
  and smart filters made of colour changes and blurs (Gaussian, Box, Motion, High Pass) render
  again at the zoom's scale, with the blur sizes scaled, so they look the same, only sharp; any
  other filter keeps the sharp view off where its layer reaches.
- **Vector layer thumbnails** (UPSTREAM.md › Vector layer thumbnails): a shape or Vector layer
  shows its whole shape(s), fitted into the square over a checkerboard; shapes inside a Vector
  layer show at their own Opacity and Fill (2026-12-12). An empty Vector layer shows the spline
  icon.
- **Vector path engine** (UPSTREAM.md › Vector path engine): the geometry and boolean crates
  behind Merge Shapes, Shape Builder, Offset, Outline Stroke, Scissors, Image Trace. Not visible
  by itself.

## Why

- 2026-12-05: Magnus wants Photo vector-first, with a Vector layer type "like Smart Object" that
  holds several shapes. "Shape" is called "Vector" in the UI.
- 2026-12-06: ONE layer type for vectors, not Photoshop shape layers beside Vector layers.
  Pixel mode = paths, Vector mode = shapes, convertible.
- 2026-12-06: an empty Vector layer should not be left behind.
- 2026-12-05: type and shapes looked rasterized when zoomed in; they must look like vectors.
- 2026-12-05: thumbnails like his Vector app (whole shape, fitted).
- 2026-12-05 22:19: the Vector app will stop existing; Imagine is the one vector app. The
  `hr-*` crates are now Imagine's own code, not a mirror.

Must keep working: a PSD round trip (Photoshop sees a group of shape layers, or one shape
layer), old files with loose shapes open as Vector layers, tests and the CLI keep upstream's
placement (the rule is only on in the app).

## How it works

**Data.** A Vector layer is a `LayerContent::Group` whose `Layer::xmp` packet contains
`hrphoto:layerType="vector"` (`hr_vector_layer::MARK`/`PACKET`). No new doc or `.pcraft` field:
PSD, PSB and `.pcraft` keep the XMP, so the marker survives every format that keeps layer XMP.
Children are ordinary `LayerContent::Shape` layers (or groups of them, and the generated shapes
of vector effects).

**The one place for the rules** is `crates/engine/src/hr_vector_layer.rs`; the marker itself and
its test sit one level down, in `crates/doc/src/hr_vector_layer.rs` (`MARK`, `PACKET`,
`is_vector_layer`), so PSD export uses the same test:

- `is_vector_layer(l)` = the marker test (calls the doc one); `is_vector_kind(l)` = "shows as Vector to Magnus"
  (a Vector layer or a shape layer). Use these, never repeat the checks.
- `owner(doc, id)` = the Vector layer `id` is or is in; `object_of(doc, id)` = the object a click
  picks inside a Vector layer; `outline_near` = click near a thin stroke (used by `pick_cmds`).
- `new_layer(name)` makes one; `insert_shape` puts a new shape into one (called by
  `shape.create` and `path.toShape`).
- `adopt_loose` wraps loose shapes (on open in `add_document`, and after every edit in
  `Session::edit_with`). `drop_emptied` removes Vector layers emptied by the edit.
- A global switch `set_enabled` (the app turns it on in `main.rs`; tests and the CLI keep it off)
  gates `insert_shape`, `adopt_loose_if_enabled` and `drop_emptied_if_enabled`.

**PSD export.** `io::psd_export::hr_single_shape` writes a Vector layer with one shape child and
neutral properties as that plain shape layer (io is below engine, so it repeats the marker
string; keep the two in step).

**Sharp zoom.** UI `canvas/hr_sharp_zoom.rs` decides when (zoom > 1, plain view, no preview, not
turned/flipped/pixel-aspect, view settled 0.12 s), plans a region (visible + 1/8 margin, snapped
to 32 px) and renders it on a thread with engine `hr_sharp_view::sharp_view`: a doc copy cropped
to the region, scaled by Image Size's `resample_doc` (Nearest for pixels, vectors re-rendered),
composited. Limits: 6 MP per render, scale 2–16, 48 MP of vector layers. Filter stacks:
`hr_sharp_fx.rs` (a `#[path]` module of `hr_sharp_view`): `POINTWISE` colour filters and `SIZED`
blurs (their size param × scale, within the filter's max) make a stack that scales; those layers
keep their stack (`scale_stack`) and render again after the resample (`render_stacks`, children
and lower layers first, via `smart_cmds::refresh`). `worth_it(doc, region, scale)` refuses only
when a stack that doesn't scale reaches the region (+512 px). `canvas.rs` clears `sharp_plain` when anything but
the plain document is shown.

**Thumbnails.** `ui-egui/src/app/hr_vector_thumbs.rs` composites the cached rasters of the
shapes (`ShapeLayer::cache`) into a fitted 64 px square, cached in `app.thumbs` under the layer
key with a fingerprint of the surfaces and their opacities. `layer_row.rs::draw_layer_thumb`
takes this branch first.

**Geometry crates.** `crates/hr-vgeom` (package `vectorcraft-geom`, L0) and `crates/hr-pathops`
(`vectorcraft-pathops`, L1), copied from Vector at 76f7cd8, package names kept. Used by engine
(`hr_pathfinder_cmds`, Shape Builder, vector effects, Scissors…) and by `hr-trace` / `hr-fit`.

## Files

- **Own files** (delete on removal):
  - `crates/engine/src/hr_vector_layer.rs` - rules, tests.
  - `crates/doc/src/hr_vector_layer.rs` - the marker (`MARK`, `PACKET`) and `is_vector_layer`,
    shared by engine and PSD export (`pub mod` line in `crates/doc/src/lib.rs`).
  - `crates/engine/src/hr_sharp_view.rs` - scaled region composite.
  - `crates/ui-egui/src/canvas/hr_sharp_zoom.rs` - background render and overlay.
  - `crates/ui-egui/src/app/hr_vector_thumbs.rs` - fitted thumbnails.
  - `crates/hr-vgeom/`, `crates/hr-pathops/` - geometry and path operations (only remove if no
    other area uses them; vector-tools, vector-panels, vector-effects and image-trace do).
- **Hook points in upstream files** (`git grep -n "fork(vector-layers"`):
  - `Cargo.toml` - workspace deps `kurbo`, `linesweeper` (comment line; linesweeper shares the
    craft-libs rev with Image Trace's codecs).
  - `crates/engine/Cargo.toml` - deps on `vectorcraft-geom`, `vectorcraft-pathops`.
  - `xtask/src/layers.rs` - layer rows for the copied crates (shared with image-trace).
  - `apps/photocraft/src/main.rs` - `hr_vector_layer::set_enabled(true)`.
  - `crates/engine/src/lib.rs` - `mod hr_sharp_view`, `mod hr_vector_layer`.
  - `crates/engine/src/session/execute.rs` - `adopt_loose_if_enabled`, `drop_emptied_if_enabled`
    in `edit_with`.
  - `crates/engine/src/session/documents.rs` - `adopt_loose_if_enabled` in `add_document`.
  - `crates/engine/src/cmd/vector_cmds/shape.rs` - `insert_shape` in `shape_create` and
    `path_to_shape`.
  - `crates/io/src/psd_export.rs` - `hr_single_shape` and its use in `emit`;
    `psd_export/tests.rs` - its test.
  - `crates/ui-egui/src/app.rs` - `mod hr_vector_thumbs`.
  - `crates/ui-egui/src/canvas.rs` - `mod hr_sharp_zoom`, the `sharp_plain` flag (3 lines) and
    the `hr_sharp_zoom::paint` call before the channel overlays.
  - `crates/ui-egui/src/panels/layer_row.rs` - the thumbnail early branch, the spline icon.
  - `crates/ui-egui/src/panels/props_layout.rs` - kinds "Vector Shape" / "Vector Layer".
- **Data and settings**: the XMP marker only. No preference, no manifest field, no files on disk.
- **Shared maps**: `GLOSSARY.md` row "Vector layer"; `COMPONENTS.md` row "Vector layer test";
  `hr_labels.rs` renames "Shape Layer" → "Vector Layer" etc. (owned by `search-names`).

Callers elsewhere (other areas own those lines): vector effects (`hr_vector_fx*`,
`hr_vector_native`), pick and Move (`pick_cmds.rs`), paste (`edit_cmds.rs`,
`vector_clipboard.rs`), Live Effects on groups (`fx_layer_cmds.rs`, `filters.rs`), rasterize
prompt, brush on masks, Export Vector, Layers panel rows, artboards, locks. `git grep
hr_vector_layer::` lists them (about 80 uses).

## Depends on / used by

- Needs: upstream groups and shape layers, `layer_place::insert_new`, Image Size's
  `crop_doc`/`resample_doc`, the Layers panel thumbnail cache (`app/thumbs.rs`, layers-panel).
- Used by: [vector-tools](vector-tools.md), [vector-panels](vector-panels.md),
  [vector-effects](vector-effects.md), [live-effects](live-effects.md) (effects on Vector
  layers), [layers-panel](layers-panel.md), [smart-objects-io](smart-objects-io.md) (paste,
  Export Vector, Edit SVG contents), [image-trace](image-trace.md), [artboards](artboards.md),
  [masks](masks.md), [animation](animation.md).
- Removing this area breaks every vector feature above. In practice only parts are removable:
  sharp zoom and thumbnails stand alone.

## Removing it entirely

Sharp zoom only: delete `hr_sharp_view.rs`, `canvas/hr_sharp_zoom.rs`, the two `mod` lines and
the `sharp_plain` lines and `hr_sharp_zoom::paint` call in `canvas.rs`.

Thumbnails only: delete `app/hr_vector_thumbs.rs`, its `mod` line, and the early branch in
`layer_row.rs::draw_layer_thumb`.

Vector layers (only after removing the areas that use them):

1. Delete `hr_vector_layer.rs` and its `mod` line; remove the calls in `execute.rs`,
   `documents.rs`, `shape.rs` (back to `layer_place::insert_new`), `main.rs`, `layer_row.rs`,
   `props_layout.rs`, `psd_export.rs` (+ test).
2. Leave the XMP in old files: without the code they open as ordinary groups of shape layers.
3. Geometry crates: remove from `Cargo.toml` members/deps, `engine/Cargo.toml`, `xtask/src/
   layers.rs` once nothing depends on `vectorcraft-geom`/`vectorcraft-pathops`.
4. Check: `cargo check -p photocraft-engine -p photocraft-io -p photocraft-ui-egui`,
   `cargo xtask layers`, and `git grep "fork(vector-layers"` returns nothing.

## Building on it

- Anything "is this vector / which Vector layer / where does a new shape go" calls
  `hr_vector_layer`; add new rules there, not in the caller.
- A new command that creates shape layers inserts them with `hr_vector_layer::insert_shape` (or
  `new_layer` for a whole set), so the "one layer type" rule holds without relying on
  `adopt_loose` afterwards.
- A new edit hook in `edit_with` that can move or delete shapes goes before
  `adopt_loose_if_enabled` / `drop_emptied_if_enabled`.
- Sharp zoom: a new layer kind drawn from vectors joins `hr_sharp_view::is_vector`; anything
  that can't be scaled faithfully makes `worth_it` false.
- Tests: `hr_vector_layer` unit tests (gather, adopt, pick, empty), `psd_export/tests.rs` (single
  shape). Update this file, `UPSTREAM.md`, `GLOSSARY.md` and `COMPONENTS.md` in the same commit.

## On upstream sync

- `edit_with` / `add_document` reworked: keep the two `*_if_enabled` calls, in order, after
  `fx_layer_cmds::refresh_all`.
- `shape.create` / `path.toShape` change how they insert: keep `insert_shape`.
- `crop_doc`, `resample_doc`, `for_each_surface` in `image_cmds.rs` change: adjust `sharp_view`.
  If upstream adds its own high-zoom vector display, drop ours and ask Magnus.
- `draw_layer_thumb` or the thumbnail cache changes: keep the early branch before its `match`.
- PSD export `emit` reworked: keep the `hr_single_shape` branch.
- Upstream never touches `crates/hr-*`.

## Known weaknesses

- Sharp zoom is still off near a stack with a filter outside `POINTWISE`/`SIZED` (Sharpen, Noise,
  Stylize, the Compositor effects…); effect layers usually cover the whole canvas, so then it is
  off for the whole view. Adding a filter: its size param goes in `SIZED` once its look at scale
  is checked. Never compared side by side in the app yet (cloud: cargo check only).
- Sharp zoom hides on every edit and returns ~0.1 s after; a long drag shows the pixel canvas.
- `adopt_loose` and `drop_emptied` walk the whole document after every edit (cheap today; watch
  with very large layer counts).
- Thumbnails are 64 px like the rest of the panel, soft at Large size on a HiDPI screen.
- `hr-vgeom`/`hr-pathops` property tests that needed Vector's testkit were left out.

## History

- 2026-12-05: Vector layers, sharp zoom, thumbnails, path engine copied from Vector.
- 2026-12-06: one vector layer type (`adopt_loose`, PSD single shape), emptied Vector layers go.
- 2026-12-07: sharp zoom redraws the pixel grid on top.
- 2026-12-12: review; code tagged `fork(vector-layers)`; thumbnails respect shape Opacity/Fill.
- 2026-12-12: the Vector layer marker test moved into the document model; PSD export uses it.
- 2026-12-12: sharp zoom keeps working with effect layers, live effects (also on Vector layers)
  and smart filters made of colour changes and blurs (`hr_sharp_fx.rs`).
- 2026-12-25: new layers go above a Vector layer, not inside it (UPSTREAM.md › Fixes from the full
  app test).

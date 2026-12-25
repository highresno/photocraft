# Image Trace

Slug: `image-trace` · Code tag: `fork(image-trace)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Layer › Image Trace…** (`image.trace`; UPSTREAM.md › Image Trace, Simplify and Smooth): traces
  the active layer as it shows on the canvas, live effects, live filters, masks and fill opacity
  included, at full opacity (UPSTREAM.md › Image Trace traces what you see) (pixel layer, Smart Object, shape or type
  layer; only the selected part when there is a selection) into a new Vector layer "Image Trace N"
  right above it, and hides the source. One History step. The dialog previews live on the canvas
  at full resolution. Presets (Default, Auto Color, High/Low Fidelity Photo, 3/6/16 Colors, Shades
  of Gray, Black and White Logo, Sketched Art, Silhouettes, Line Art, Technical Drawing, Outline,
  Flat Logo, Custom) fill the fields; changing a field turns the preset into Custom; fields the
  mode does not use are hidden. Result: one shape per colour (Abutting), one shape per run of a
  colour in stacking order (Overlapping), or one shape per traced path with Separate Shapes (up to
  3,000, then joined by colour again).
- **Trace runs in the background** (UPSTREAM.md › Image Trace in the background): the app keeps
  drawing while it traces; after a moment a progress window shows the stage (Reading the layer,
  Cleaning up with AI, Tracing, Fitting curves) with Cancel (or Esc). Cancel leaves the document
  as it was. The dialog's live preview stops a running preview as soon as a field changes.
- **Optimal curves, arc snapping, gradients, AI Clean-Up** (UPSTREAM.md › Optimal curve fitting,
  gradients and AI clean-up): on by default the traced curves are refitted with fewer anchors and
  snapped to exact lines and circular arcs, without opening gaps between shapes that share an
  edge. Gradients (Color/Grayscale) turns traced linear gradients into gradient fills. AI Clean-Up
  traces a Real-ESRGAN upscaled, de-noised copy (model downloaded with the other AI models); without
  the model it traces as usual.
- **Window › Image Trace** (UPSTREAM.md › Image Trace panel): a dockable panel (6th tab of the
  Character group) with the same fields, Trace, Preview… (opens the dialog from these settings)
  and Reset. Its settings are saved as soon as they change and shared with the dialog. Trace and
  Preview… are off (reason on hover) when the active layer can't be traced or a job runs on the
  document.
- **Layer › Vector › Simplify… / Smooth…** (`vector.simplify`, `vector.smooth`): refit the
  selected vector shapes (or the shapes of a selected Vector layer) with live preview. Simplify
  opens at Auto-Simplify's level and has Method Best/Optimal/Classic, Corner Angle, Straight
  Lines and Snap. Also on the contextual task bar (owned by `toolbar`).
- **Search** finds Image Trace as Live Trace, Vectorize, Trace Bitmap, Auto Trace and Convert to
  Vector; Simplify as Simplify Path / Reduce Points; Smooth as Smooth Path / Smooth Curves.

## Why

- 2026-12-05: Magnus calls Image Trace "the most important" feature: "as good as Illustrator or
  better". He wanted Simplify and Smooth in the same family. Vector will be retired, so Vector's
  tracer moved here and is built on in Imagine only.
- 2026-12-06 (phase 1 of the improvement run): better curve fitting, gradients and AI clean-up.
- 2026-12-06: he asked where the Image Trace panel was (Vector and Illustrator have one).

Must keep working: the trace never edits the source (only hides it); one undo step; shapes that
share an edge stay gap-free after any refit; a missing AI model never blocks a trace.

## How it works

**Engine.** `crates/engine/src/cmd/hr_trace_cmds.rs` registers the three commands (through
`hr_registry.rs`). `image.trace` checks its params and the layer (`traceable`), then runs as a
background job (`jobs::run`, document locked): `trace_layer` does the work on a worker against a
copy of the document, reporting progress (`READ_DONE`/`CLEAN_DONE`/`TRACE_DONE`) and checking
Cancel between stages, per colour layer inside the tracer (`trace_watched`) and per tile in AI
Clean-Up (`photocraft_ml::upscale`'s `tick`); `put_trace` adds the result as one History step on
the UI thread. Inline (tests, CLI, the dialog preview's own session) the same code runs at once.
`trace_layer` renders the layer alone as the canvas shows it
(`rasterize_style_cmds::render_alone`, shared with Rasterize › Layer Style) over its bounds plus
its effects' reach, crops to the content (clipped to the canvas), masks alpha with the selection, builds a `vectorcraft_trace::Raster` and
calls `trace_within` (budget `MAX_ANCHORS` 3,000,000). `trace_params` starts from the preset and
lays every given field on top (`CUSTOM` = start from defaults); auto grouping is off (the Vector
layer is the group). Then:

- AI Clean-Up (`ai_upscaled`): `photocraft_ml::upscale` (slot 3, Real-ESRGAN general x4v3) ×4,
  box-averaged down to ×2 or ×1 to stay within `CLEAN_MAX_SIDE` 4096 px; cached in `CLEANED` (by
  pixel hash) so the live preview does not upscale again; noise and stroke width scale with the
  factor, and `scale_result` maps the result back.
- Refit (`refit_traced`): every subpath of every path goes through `photocraft_hr_fit::refit_shared`
  in one call (shared edges refitted once). Tolerance from Paths (`trace_tolerance`), corner angle
  from Corners. Exact shapes (the Shapes option) are left alone.
- Shapes: joined by `Look` (colour, stroke width and cap, own gradient). Abutting joins every path
  of a look into one even-odd path (they never overlap); Overlapping joins only consecutive runs,
  each path its own `PathOp::Combine` component, so stacking order and nested same-colour paths
  survive. Each shape is checked by `photocraft_vector::flatten::validate_shape`, then the edit
  inserts a Vector layer (`hr_vector_layer::new_layer`) above the source.

`vector.simplify` / `vector.smooth` use `targets_for`/`shape_of` from `hr_pathfinder_cmds`, refit each
subpath (`refit`), and write the path back with `refresh_shape`. Simplify's Best keeps whichever of
the classic fit (`vectorcraft_pathops::simplify_with`) and the optimal fit (`hr_fit::fit_subpath`)
has fewer anchors; Straight Lines is classic only. Smooth runs `smooth_level` and then an optimal
refit at 0.25 px.

**Fitting core.** `crates/hr-fit` (`photocraft-hr-fit`, L1): Raph Levien's optimal Bézier fitting
(kurbo `simplify_bezpath`), line/arc snapping, jog collapse, seam-aware `refit_shared`. A refit is
kept only with fewer anchors and within tolerance. Also used by the vector tools (Vector Pencil,
Smooth tool; `hr_vector_tools_cmds.rs`, owned by `vector-tools`).

**Tracer.** `crates/hr-trace` (package `vectorcraft-trace`, L1) is Vector's `crates/trace` at
76f7cd8, ~22k lines with tests, now Imagine's own copy.

**UI.** The dialogs are upstream's generated command dialogs (`filter_dialog`), listed in `PREVIEWED`
and `FULL_RESOLUTION_PREVIEW`. `hr_trace_ui.rs` holds the rules: `defaults` (Simplify opens at
`auto_simplify_level`; trace remembers its preset values in `__hrPreset`/`__hrPresetValues`),
`sync_preset` (preset → fields, field change → Custom), `hidden` (fields per mode). The panel
`panels/hr_trace_panel.rs` reuses `filter_dialog::{fields_for, body, params_of, remember, open}`.
Field labels come from the param keys; the two that read wrong are fixed in `hr_labels::exact`.

## Files

- **Own files** (delete on removal):
  - `crates/hr-trace/` - the tracer (package `vectorcraft-trace`).
  - `crates/hr-fit/` - the shared fitting core (package `photocraft-hr-fit`).
  - `crates/engine/src/cmd/hr_trace_cmds.rs` - `image.trace`, `vector.simplify`, `vector.smooth`, tests.
  - `crates/ui-egui/src/hr_trace_ui.rs` - dialog rules.
  - `crates/ui-egui/src/panels/hr_trace_panel.rs` - Window › Image Trace.
  - `crates/ml/src/upscale.rs` - Real-ESRGAN tiled upscaling.
- **Hook points in upstream files** (`git grep -n "fork(image-trace)"`):
  - `Cargo.toml` - `craft-image-codecs` workspace dep (the tracer decodes through it).
  - `crates/engine/Cargo.toml` - `vectorcraft-trace`, `photocraft-hr-fit` deps.
  - `crates/engine/src/cmd.rs` - `pub mod hr_trace_cmds`; `cmd/hr_registry.rs` - `specs()`.
  - `crates/engine/src/cmd/rasterize_style_cmds.rs` - `render_alone` (moved out of `bake_one`,
    shared with Rasterize › Layer Style).
  - `crates/ml/src/lib.rs` - `mod upscale`, `upscale_ready`, `upscale`; `crates/ml/src/native.rs` -
    `UPSCALE_URL`/`UPSCALE_DIR`, slot 3 in `SLOT_NAMES`, `fetch`, `noted` skipping a cancel, and the model names (shared rows
    with `ai-selection` / `generative-fill`).
  - `crates/ui-egui/src/dialogs/filter_dialog.rs` - `FULL_RESOLUTION_PREVIEW`, `PREVIEWED`,
    `apply_command_defaults`, `body` (`sync_preset`, `hidden`).
  - `crates/ui-egui/src/lib.rs` (mod), `menu_catalog.rs` (Layer rows, Window row), `panels.rs` (mod),
    `panels/dock.rs` (Character tab 5 body), `dock.rs` (Character tab names, shared with
    `vector-panels`), `panels/panel_docking.rs` (`PANELS` row; icon row tagged `panels`).
  - `xtask/src/layers.rs` - `vectorcraft-trace`, `hr-fit` at L1 (shared row with `vector-layers`).
- **Data and settings**: no doc or `.pcraft` field (the result is ordinary Vector layer shapes).
  Preference `dialogs["image.trace"]`, `dialogs["vector.simplify"]`, `dialogs["vector.smooth"]`
  (remembered fields, shared by dialog and panel). Model folder `realesr-general-x4v3-qai/` in the
  app's models folder (`photocraft_ml` slot 3, "Image Trace clean-up"): Qualcomm AI Hub's ONNX export
  (`real_esrgan_general_x4v3-onnx-float.zip` v0.67.0, BSD-3-Clause, SHA-256 pinned in `native.rs`;
  `.onnx` + `.data`, fixed 128 × 128 input, so `upscale.rs` feeds 128-px windows with edges
  repeated). The old third-party mirror's folder `realesr-general-x4v3/` is deleted once the new
  model is in.
- **Shared maps**: `hr_labels.rs` FEATURES rows `image.trace`, `window.panel.imageTrace`,
  `vector.simplify`, `vector.smooth` and two `exact` label rows; `GLOSSARY.md` row "Image Trace".

## Depends on / used by

Needs `vector-layers` (Vector layer, `hr-vgeom`, `hr-pathops`, `hr_pathfinder_cmds` helpers),
`ai-selection`/`generative-fill`'s model download system (`photocraft-ml` slots), and the
generated dialogs. Used by `vector-tools` (`hr-fit` for Vector Pencil and Smooth) and `toolbar`'s
contextual task bar (Simplify/Smooth buttons). Removing `hr-fit` breaks those vector tools.

## Removing it entirely

1. Delete the own files above (keep `crates/hr-fit` if the vector tools stay, and move it to them).
2. Revert every `fork(image-trace)` hook line; remove the three menu rows, the Window row, the
   `PANELS` row and dock tab (shift later Character tabs), and the four FEATURES rows.
3. Drop slot 3 from `photocraft-ml` (`SLOTS`, names, fetch) and its download.
4. Remove `vectorcraft-trace` (and `hr-fit` if unused) from `xtask/src/layers.rs` and the engine
   manifest; drop `craft-image-codecs` from the workspace if nothing else uses it.
5. Old documents still open: traced results are plain shapes. Old `dialogs[...]` prefs are ignored.
6. `cargo check -p photocraft-engine -p photocraft-ui-egui -p photocraft-ml`, and
   `git grep "fork(image-trace)"` returns nothing.

## Building on it

- New trace options: add the field to `TRACE_PARAMS` and `trace_params` (and `preset_fields` if a
  preset sets it), its visibility rule to `hr_trace_ui::hidden`; dialog and panel follow.
- Curve fitting changes go in `crates/hr-fit` only (Trace, Simplify, Smooth and the vector tools
  share it). Measure anchors before/after on the same input (the disc test: 16 → 5).
- Tracer changes go in `crates/hr-trace`; it is no longer synced from Vector.
- AI steps go through `photocraft-ml` slots, never a second model loader.
- Same commit: this file, an `UPSTREAM.md` entry, FEATURES aliases in `hr_labels.rs`.
- Guards: `hr_trace_cmds.rs` tests (trace/undo, Simplify never adds anchors, disc refit, gradients,
  AI without model, bad params), `crates/hr-fit/src/tests.rs`, `crates/hr-trace/src/tests.rs`.

## On upstream sync

Upstream has no Image Trace. If upstream renames `filter_dialog::body`, `PREVIEWED`,
`FULL_RESOLUTION_PREVIEW` or `apply_command_defaults`, move the hooks. The Character dock group is
upstream's; if it changes, re-add the tab. kurbo stays at the workspace's 0.13.

## Known weaknesses

- AI Clean-Up on images over 2048 px still upscales ×4 in memory (hundreds of MB) before averaging;
  over 4.2 MP it fails and traces without clean-up.
- No auto grouping, symmetry detection or SAM object grouping; gradients are linear only.
- The result is not a live trace: changing settings later means undo and trace again.
- The Overlapping fix (2026-12-12) has no test yet (cloud runs only `cargo check`).

## History

- 2026-12-05: Image Trace, Simplify and Smooth from Vector (`789520247`, pre-squash hash).
- 2026-12-06: `hr-fit`, optimal curves, arc snapping, gradients, AI Clean-Up (`36a641495`, pre-squash);
  Image Trace panel; panel settings saved at once (audit).
- 2026-12-12: area review: tags, this doc, Overlapping stacking fix, no raster copy per preview,
  search aliases, field labels.
- 2026-12-12 (fix jobs): Trace as a background job with progress and Cancel; traces what you
  see (live effects included); panel Trace off when it can't trace. Clean-up model from Qualcomm AI
  Hub's official export instead of a third-party mirror, checksum-checked.
- 2026-12-25: image Trace › Flat Logo keeps rings between shapes of the same colour (UPSTREAM.md ›
  Fixes from the full app test).

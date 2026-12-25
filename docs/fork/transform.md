# Transform

Slug: `transform` · Code tag: `fork(transform)` · Last reviewed: 2026-12-17

## What Magnus sees

- **Images keep their original.** A pixel layer that is scaled, rotated, skewed or distorted
  (Free Transform, the Move tool's box, Transform Again, Image Rotation › Arbitrary, Properties)
  remembers its original pixels. Scaling down and back up, or turning many times, stays sharp.
  The layer is still a normal pixel layer: brushes, eraser, filters and fills work on it, and the
  change is written back into the original. Preferences › General › Keep Quality When
  Transforming (on) switches it on. (UPSTREAM.md › Non-destructive layer transforms)
- **Move tool box.** With the Move tool the selected layers always show a box with handles.
  Dragging a corner or edge scales, just outside a corner turns, applied on release as one undo
  step, with no commit/cancel and the Move bar kept. Corners scale freely, Shift keeps proportions,
  Alt scales from the centre. A large layer opens the box at once with a quick preview. A click on
  an empty spot deselects layers, on the canvas too. (Move tool transform box)
- **Turned box.** A turned image or smart object shows its box along its own edges, in Free
  Transform and in the Move tool's box, so the options bar's W/H/angle are relative to the
  original. Warp first makes the box upright. (Reset Transform and turned box)
- **Window › Transform** (a tab beside Properties; Search: N Panel, Location, Anchor Point…):
  the active layer's own **Position** X/Y (where its pivot is, from the top-left of its
  artboard, in the rulers' unit), **Rotation**, **Scale** X/Y in % of the original (linked by
  default), **Size** W × H (typing it sets Scale), **Pivot** X/Y (offset from the layer's centre in
  its original pixels; moving it leaves the layer still) with **Center Pivot**, then "Original: W ×
  H px" and **Reset Transform** (back to 100 %, unturned, centred where it is; no loss). Painting,
  filters and point edits don't change the numbers. Every layer kind but adjustment, fill,
  artboard and frame layers. In Animation mode the Position, Rotation and Scale fields key with K
  (both Scale fields key the one Scale track for now). Properties has no Transform section and no
  X/Y/W/H any more. (Transform panel; Reset Transform and turned box)
- **Reset Transform** also in the right-click menu (and Layer › Smart Objects, Search: Reset
  Image, Reset Rotation, Reset Scale, Original Size, Restore Original). On a pixel layer it is
  offered only while the layer is scaled, turned, skewed or bent. (Reset Transform and turned box;
  Reset Transform on the canvas menu)
- **Move tool = Vector's Selection tool.** A click always picks the object under it as a whole
  (a group whole; a shape inside a Vector layer by itself), on every layer kind and in both
  toolbar modes; Auto-Select and its target are gone from the options bar. Thin strokes are hit
  within 4 screen points; hovering outlines a shape along its own path. Selected pixels still
  move on a raster layer in Pixel mode, never with the Vector toolbar or a vector active.
  (Move tool like Vector's Selection tool)
- **Select behind and isolation mode.** Ctrl-click picks the next object below the selected one,
  cycling. Double-click a group to isolate it: picks and marquees stay inside, the rest dims, the
  options bar shows "Isolation: name" with Exit Isolation; Esc or a double-click on nothing
  leaves. A double-click on a layer inside a group selects it alone. (Select behind and isolation
  mode)
- **Free Transform opens fast** on large layers (the preview reads a tile row at a time).
  (Free Transform opens fast on large layers)

## Why

- 2026-12-07, Magnus: the old automatic Smart Object on Free Transform stopped him painting on
  pencil strokes and photos after a transform. Agreed: Affinity-style layers that keep their
  original instead. Pref stays on by default.
- 2026-12-05: the Move tool must feel like Illustrator's/Vector's Selection tool (always a box,
  drag a handle, done). Big type was hard to scale (slow box): quick preview.
- 2026-12-05/06: the Move tool works exactly like Vector's Selection tool (Affinity-like, on
  every layer); Illustrator habits: select behind, isolation mode (improvement phase 4).
- 2026-12-08/09 grill: after a rotation the box went upright, so he couldn't see how the image
  was turned and had no way back. Name "Reset Transform", keeps the centre, W/H/angle in
  Properties, the box follows the layer's turn; pixel layers and smart objects now, Vector layers
  and type later.
- Must keep working: a whole pixel layer's transform always renders from its original; any other
  edit reaches the original before the next command; the original is saved in `.pcraft`.

## How it works

**Data.** `Layer::hr_xform: Option<Box<PixelXform>>` (`crates/doc/src/hr_xform.rs`):
`source` (original pixels), `map` (3×3 source → document, row-major) and `rendered` (the
content as it was when the source last matched it, sharing its tiles). The layer's content is
always what it shows, so the compositor, tools, selections and PSD export never see the original.

**Engine** (`crates/engine/src/hr_xform.rs`, the one place for the rules):
- `transform` (hooked in `transform_cmds::apply_transform`, whole raster layer, no selection):
  renders the content from `source` through `h · map`. The first real transform (not a whole-pixel
  move) creates the original when the preference is on.
- `reconcile`: after other edits, a whole-pixel move only moves the map; anything else is sampled
  back (bilinear, alpha-weighted) tile by tile where pixels changed. Colour-mode change, an
  unusable map or a write-back past 160 MP of original drops the original (`lose_original`), and
  the status bar says so once (`hr_xform::take_notice`, read each frame in `app/frame.rs`).
- `Session::hr_xform_sync`: `reconcile` on the active document before and after every dispatch
  (`jobs.rs`), so job results reach the original too.
- `geometry` (hooked in `canvas_geom::transform_layer_geometry`): Image Size, Canvas Size, Crop and
  canvas turns move the map with the document.
- `set_enabled`: the preference, set in `prefs.rs` `apply_prefs`.

**Reset Transform and turned box** (`crates/engine/src/cmd/hr_orient_cmds.rs`): `of(doc, layer)`
gives an `Orientation` (original's frame + map) for a pixel layer with an original or an unwarped
smart object (smart source boxes cached, 32 entries). `parts()` reads W/H/angle/shear,
`turned()`/`transformed()` decide the turned box and the Reset button, `pixels_resettable` the
menu row and `enabled`. Commands: `layer.smartObjects.resetTransform` (upstream id; smart objects
keep upstream's reset, pixel layers render afresh from the original via `can_reset`/`reset`) and
`layer.hrSetTransform` (Properties fields; Search leaves it out as internal).

**UI.** `tools/transform_tool/hr_space.rs`: a turned layer's Free Transform session uses the
original's frame as `rect` and its corners as `quad`; `HrSpace` on the preview maps that back to
the document (`doc_box`) for the texture, the styled preview and the commit (`edit.transform`
gets document `rect`/`quad`); `flatten` before Warp. `canvas/transform_controls.rs` draws and
hit-tests the Move tool's box as a quad. `tools/transform_tool/hr_move_live.rs`: a handle press
opens upstream's Free Transform session with `quick` (capped 2048 texel preview, no covering
layers) and sets `frame_tool.auto_transform`, so the canvas commits on release; `live()` keeps the
Move options bar and the Illustrator-style modifiers (`drag_modes.rs`). 

**Transform panel** (`crates/engine/src/cmd/hr_placement.rs`, `panels/hr_transform_panel.rs`):
`hr_placement::read` gives a `Placement` (pos, rotation, scale X/Y, base size, pivot offset).
Pixel layers: `hr_orient_cmds::of` + `hr_anim::pivot` (original's pixels), or the content's
centre at 100 % before they have an original. Other kinds: `hr_anim::stored_pose` (x, y, width
scale, rotation; the pivot is the pose's position) + `stored_shape` (height scale, size at
100 %), or, never placed, centred at 100 % (smart objects: relative to their source via `of`).
`layer.hrPlace` moves the pivot first (layer still), then builds the target map: pixel layers
`R·[[sx, k], [0, sy]]` around the pivot (shear kept) through `transform_by_map`; others the
difference of two `T·R·S` matrices through `transform_by`, then stores pose and shape. The panel
is the Properties group's second tab (`dock.rs`, `panels/dock.rs`, `panel_docking.rs`).

**Move tool picking** (`tools/hr_move_select.rs`, one place for the Move tool's pick rules):
`auto_selects` (always), `target` (always "group"), `tolerance` (4 screen pt), `vector_like`
(pixels never float), `draw_hover_paths`, `double_click` (isolate a group or pick inside it) and
`mod isolation` (enter/exit/name/draw). The engine keeps the isolated group
(`pick_cmds::set_isolation`/`isolated`, one per app, checked against the document id) and honours
it in `layer.pickAt` and the marquee; `layer.pickAt` also takes `tolerance` and `behind`.

## Files

- **Own files** (delete on removal):
  - `crates/doc/src/hr_xform.rs` - `PixelXform` (original, map, rendered).
  - `crates/engine/src/hr_xform.rs` - transform, reconcile, sync, geometry, preference flag; tests.
  - `crates/engine/src/cmd/hr_orient_cmds.rs` - `of`, `Orientation`, `Parts`, Reset Transform for
    pixel layers, `layer.hrSetTransform`; tests.
  - `crates/engine/src/cmd/hr_placement.rs` - Transform panel numbers (`read`, `layer.hrPlace`); tests.
  - `crates/ui-egui/src/panels/hr_transform_panel.rs` - Window › Transform.
  - `crates/ui-egui/src/tools/transform_tool/hr_space.rs` - turned box in Free Transform.
  - `crates/ui-egui/src/tools/hr_move_select.rs` - Move tool picking, double-click, isolation mode.
  - `crates/ui-egui/src/tools/transform_tool/hr_move_live.rs` - Move tool box drag (also holds
    `hand_press_off_box`, tagged `fork(artboards)`).
- **Hook points in upstream files** (`git grep -n "fork(transform"`):
  - doc: `lib.rs` (mod, `Layer::hr_xform` field and its `None` in `Layer::new`).
  - format: `manifest.rs` (`LayerM.hr_xform`, `PixelXformM`), `convert.rs` (`hr_xform_m` on save,
    rebuild on load; a damaged original falls back to the shown pixels).
  - engine: `lib.rs`, `cmd.rs` (mods), `cmd/hr_registry.rs` (specs, untagged list line),
    `cmd/transform_cmds.rs` (`apply_transform`: render from the original, skip upstream warp),
    `canvas_geom.rs` (`geometry`), `jobs.rs` (sync before/after dispatch), `prefs.rs` (pref field,
    `set_enabled`), `cmd/smart_cmds.rs` (Reset spec's `enabled`/`run`, `reset_smart_transform`
    re-export), `cmd/smart_cmds/tests.rs` (raster keeps its original), `cmd/layer_multi_cmds/damage.rs`
    (field ignored).
  - ui-egui: `panels.rs`, `tools/transform_tool.rs` (mods, `TransformPreview::hr_space`),
    `transform_tool/begin.rs` (turned box open, quick preview, timing log, Warp flattens),
    `transform_tool/commit.rs` (commit in document space), `transform_tool/draw.rs`
    (`texture_quad`, texel scale), `transform_tool/preview.rs` (`AbovePlan::hr_none`),
    `transform_tool/drag_modes.rs` (box modifiers), `transform_tex.rs` (tile-row reading + test),
    `canvas/transform_controls.rs` (quad box, quick open, auto commit), `canvas.rs` (quad hover
    cursor), `panels/layer_props_ui.rs` (`HR_TRANSFORM_IN_PROPERTIES` hides the section; `LINK_W`
    shared), `panels/properties.rs` (`layer_controls` X/Y/W/H hidden), `dock.rs` + `panels/dock.rs` +
    `panels/panel_docking.rs` (Transform tab and icon), `menu_catalog.rs` (Window › Transform),
    doc `hr_anim.rs` (`stored_shape`, `set_stored_pose`), engine `cmd.rs`/`hr_registry.rs` (mod, specs),
    `hr_anim_cmds.rs` (`ensure_pivot` shared),
    `panels/layer_menu_ui.rs` (Reset row for pixel layers), `panels/options_bar.rs` (Move bar kept),
    `state/tool_options.rs` (`hr_move_show_transform` on, Move target "group"),
    `tools/move_box.rs` (empty click deselects; test; marquee target), `prefs/prefs_ui/fields.rs`
    (pref label), `tools.rs` (mod), `canvas.rs` (Move double-click), `canvas/tool_input.rs`
    (pick on press, select behind), `canvas/move_ui.rs` (`vector_like`: no floating pixels),
    `tools/move_hover.rs` (hover pick and path outline), `tools/move_distance.rs` (group target),
    `tools/vector_ui/overlay.rs` (isolation veil), `input/shortcuts.rs` (Esc leaves isolation),
    `panels/options_bar.rs` (no Auto-Select, Isolation chip), `hr_tokens.rs` (`ISOLATION_VEIL`).
  - engine `cmd/pick_cmds.rs` (`move_auto_select_target` with tolerance, `pick_targets`,
    isolation, `behind`, marquee filter); `hr_vector_layer.rs` `object_of`/`outline_near` belong
    to [vector-layers](vector-layers.md).
- **Data and settings**: `Layer::hr_xform`; `.pcraft` `LayerM.hr_xform` (`PixelXformM`: source
  surface + map, `#[serde(default)]`, written only while consistent); not in PSD. Preference
  `general.keepQualityOnTransform` (on). Tool option `hr_move_show_transform` (on).
- **Shared maps**: `hr_labels.rs` aliases for `layer.smartObjects.resetTransform`; `hr_search.rs`
  `INTERNAL` row for `layer.hrSetTransform`; `GLOSSARY.md` rows Reset Transform, Original (kept
  original), Move tool box.

## Depends on / used by

- Uses: upstream Free Transform (`transform_tool`), smart object placement (`smart_cmds`).
- Used by: [animation](animation.md) (`hr_anim_cmds` poses render from the original),
  [locks](locks.md) (`hr_lock_guard` compares maps: a moved original is a move),
  [pixel-effects](pixel-effects.md) (`hr_flare_follow`: flare pins follow the map),
  [artboards](artboards.md) (Hand with an open box). Neighbour: Direct Selection's share of
  "Move tool like Vector's Selection tool" (`direct_select.rs`) is [vector-tools](vector-tools.md);
  `hr_style_picker.rs` reuses `tolerance`.
- Removing this area breaks: animation poses on pixel layers (they create an original), the
  lock guard's and flare follower's `hr_xform` reads (they compile against the field).

## Removing it entirely

1. Delete the own files above; drop their `mod` lines (`doc/lib.rs`, `engine/lib.rs`, `cmd.rs`,
   `panels.rs`, `transform_tool.rs`) and the `hr_registry` line.
2. Revert each `fork(transform)` hook to upstream: `apply_transform` (no `hr` branch),
   `transform_layer_geometry`, `jobs.rs` sync calls, `prefs.rs` field and `set_enabled`,
   `smart_cmds.rs` Reset spec back to `has_smart`/upstream `reset_transform`, `begin.rs`/
   `commit.rs`/`draw.rs` (no `hr_space`), `transform_controls.rs` back to rects,
   `canvas.rs` cursor, `layer_menu_ui.rs` row, `layer_props_ui.rs` call, Move box hooks
   (`options_bar.rs`, `drag_modes.rs`, `tool_options.rs`, `move_box.rs`, `preview.rs`), and
   `transform_tex.rs` if upstream reads by tile rows by then.
3. Data: drop `Layer::hr_xform` (and fix `animation`, `locks`, `pixel-effects` readers). Keep
   `LayerM.hr_xform` as an ignored optional field so old files still open, or drop it (serde
   ignores unknown fields).
4. Check: `cargo check -p photocraft-doc -p photocraft-engine -p photocraft-format -p
   photocraft-ui-egui`; `git grep "fork(transform"` returns nothing.

## Building on it

- Rules for originals live in `engine/src/hr_xform.rs` only; reading "where does the original
  land" goes through `hr_orient_cmds::of` (never re-derive from the map elsewhere).
- Vector layers and type (planned, see memory "Transform in Properties"): extend `of` with their
  own frame/map and `Parts`, so the turned box, Properties rows and Reset work unchanged.
- A new transform entry point must go through `transform_cmds::apply_transform` (or
  `transform_by_map`) so originals stay consistent.
- Tests: `engine/src/hr_xform.rs` tests, `hr_orient_cmds` tests, `smart_cmds/tests.rs`
  (quality round trip), `transform_tex.rs` grouped reading.
- Update this file, the `UPSTREAM.md` entry, `GLOSSARY.md` and `hr_labels.rs` aliases in the
  same commit.

## On upstream sync

- A new `Layer` field upstream sits next to ours (`Layer::new`, `damage.rs` destructure, format
  convert).
- If upstream changes `apply_transform`'s pixel branch or how Image Size/turns call
  `transform_layer_geometry`, re-hook `hr_xform::transform` / `geometry`.
- Free Transform session (`rect`/`quad` meaning, commit) or Move tool controls change: re-check
  `hr_space` and the quad hooks.
- Move box reuses `frame_tool.auto_transform`; if upstream renames it, give `hr_move_live` its own
  flag. Upstream tests that expect a closed box, Layer target or no deselect on empty canvas need
  our behaviour.
- Upstream smart object Reset Transform: keep the fork `enabled`/`run` wrapper.

## Known weaknesses

- Strokes painted on a scaled-down layer are stored at the painted resolution (sampled up), not
  re-painted at full size.
- Warp, transforming selected pixels and masks still resample; their result is written back.
- A colour-mode change or a write-back past 160 MP still drops the original (now with a
  status-bar message: `"X" no longer keeps its original pixels (…)`).
- `.pcraft` files hold both the original and the shown pixels for every transformed layer.
- Transform panel, step 1 of 3: Scale X/Y key one uniform Scale track; no key diamonds yet; the
  pivot moves only by its fields (Alt-drag on the canvas is step 3); several selected layers:
  only the active one changes. A Vector layer's, shape's or type's "original" is how it was when
  first placed (or keyed), and its size at 100 % is not updated by later point edits.
- Free Transform of a shape, type or group that was never placed doesn't start a pose, so its
  Scale stays 100 % until the panel or a key sets one.
- The turned box is for one layer; several selected layers get an upright box.
- Vector layers and type: no Reset Transform, no turned box yet.
- `auto_selects` and `target` always answer the same; they are kept as the one place callers ask,
  and upstream's Auto-Select options (`move_auto_select`, `move_target` "group") are now unused.
- Isolation is one global per app (not per document) and is not shown in the Layers panel.

## History

- 2026-12-05: Move tool transform box; quick preview for large layers.
- 2026-12-06: Reset Transform on the canvas menu (smart objects).
- 2026-12-07: Non-destructive layer transforms (`d61147e1d`); Free Transform reads by tile rows.
- 2026-12-09: Reset Transform for pixel layers, Properties rows, turned box (`00d367213`, `78a135ce1`).
- 2026-12-12: area review: tags, this doc; Reset Transform offered only when a pixel layer is
  actually scaled or turned. Move tool picking, select behind and isolation mode joined this
  area; isolation veil colour is a token.
- 2026-12-12: a layer that loses its original says so in the status bar (colour mode, a change
  too large to write back).
- 2026-12-25: rotate and Flip turn all selected layers as one, and shapes and text no longer creep
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: image Size, Rotate Canvas and Flip Canvas keep animated layers on their path
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: the Transform panel shows an artboard's position and size (UPSTREAM.md › Fixes from
  the full app test).
- 2026-12-25: rotating, flipping and resizing the image is faster (UPSTREAM.md › Fixes from the
  full app test).

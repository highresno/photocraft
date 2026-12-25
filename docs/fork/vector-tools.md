# Vector tools

Slug: `vector-tools` · Code tag: `fork(vector-tools)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Pen and Direct Selection like Vector / Illustrator** (UPSTREAM.md › Vector-style path tools):
  Smart Guides (magenta guide + "anchor / path / align / intersect" label) place Pen anchors and
  snap Direct Selection and Path Selection drags; rubber band on by default; Enter keeps the
  finished path selected; Alt on an anchor of the path being drawn converts it. Direct Selection:
  neighbour handles show, Shift keeps a handle at 45°, Shift-marquee toggles, double-click on an
  anchor toggles corner/smooth, Ctrl + double-click on a handle retracts just that handle,
  Delete removes selected anchors (or the whole path / shape). Path Selection shows no box. Path
  to Shape / Shape to Path / Make Smooth / Make Corner in the path right-click menu; a vector mask
  made from the Work Path uses it up. The shape box (shape tools) scales each corner freely, Shift
  proportional, Alt from the centre, and a press just outside a corner turns it.
- **Direct Selection across shapes** (UPSTREAM.md › Move tool like Vector's Selection tool, the
  Direct Selection half): a marquee picks anchors on several shapes, they drag together, a press
  inside a shape grabs all its anchors, a click on empty canvas deselects.
- **Free Transform Path box** (UPSTREAM.md › Free Transform Path box on selected anchors): the
  path menu's Free Transform Path and Ctrl+T with a path tool open the on-canvas box; only the
  selected anchors move.
- **Live Corners** (UPSTREAM.md › Live corners on paths): round widget inside selected corner
  anchors (Direct Selection), drag rounds them, "Corner:" field in the options bar. On shapes the
  corners last (sharp path + radii kept), never pinch, and a fully rounded edge stays level.
- **Shapes follow point edits live** (UPSTREAM.md › Shapes follow point edits live): every
  geometry drag shows the real shape (fill, stroke, vector effects) with a faint outline of the
  old one.
- **Join and Cut** (UPSTREAM.md › Join in the anchor right-click menu): Join two end points (also
  on two shapes) or close an open path; Cut Path at Selected Anchor Points.
- **Shape Builder** (UPSTREAM.md › Shape Builder tool): Vector toolbar, Shift+M; drag merges the
  regions crossed, Alt deletes.
- **Scissors** (UPSTREAM.md › Scissors tool): click a segment or anchor to cut the path there.
- **Width** (UPSTREAM.md › Width tool): drag a stroke's edge to vary its width along the path;
  width points stay where they were put when the path changes.
- **Illustrator-style vector tools** (UPSTREAM.md › Illustrator-style vector tools): Vector Pencil
  (Fidelity, Fill new pencil strokes, continues/closes paths), Smooth, Knife, Vector Eraser,
  Rotate, Reflect, Scale, Shear (click = reference point, drag, Shift, Alt copies, exact values +
  Apply / Copy in the options bar). No keys yet.
- **Linked Duplicate** (UPSTREAM.md › Linked Duplicate): copies of shapes that share one geometry;
  link badge "×N", Follow Position / Reset Position in Properties, Unlink.
- **Copy and paste paths as vector shapes** (UPSTREAM.md › Copy and paste paths as vector shapes):
  Ctrl+C with a path selected copies it as a vector shape (also SVG/PDF on the OS clipboard).
- **Vector Brush removed** (UPSTREAM.md › Vector Brush tool removed): old strokes leave quietly on
  open.

## Why

- 2026-12-05: Photo's Photoshop-style path tools felt worse than Vector's; make them work like
  Vector's (Illustrator), keep Photo's path data (Paths panel, shape layers, vector masks, PSD).
- 2026-12-05 22:12: Live Corners must be non-destructive, like Illustrator.
- 2026-12-06 13:01: vector tools must work like Illustrator (15 years of muscle memory), but
  modernize what Illustrator does badly. One shortcut set for every mode (16:20); 2026-12-09: he
  builds his own shortcut system, so new vector tools have no keys yet.
- 2026-12-08/09: shapes must follow point edits live; Vector Brush goes (Vector Pencil covers it).
- 2026-12-09: Linked Duplicate (Blender-style shared geometry); paths must paste onto Vector layers.

Must keep working: PSD round trip of paths and shapes (live corners and links live in layer XMP
and Photoshop sees plain rounded shapes), undo as one step per gesture, and upstream's path
commands (`path.*`) for MCP.

## How it works

**Engine commands** (all registered from `cmd/hr_registry.rs`): `path.roundCorners`, `path.cut`,
`path.join` (fork: `append`), `path.cutAtAnchors`, `path.transformAnchors`, `path.hrCopy`,
`vector.shapeBuilder`, `vector.shapeBuilderRegions`, `vector.pencil`, `vector.smoothAlong`,
`vector.knife`, `vector.erase`, `vector.transformTool`, `layer.hrLinkedDuplicate`,
`layer.hrUnlinkShape`, `layer.hrLinkFollow`. Tool selection ids `tools.select.shapeBuilder`,
`.scissors`, `.width`, `.vectorPencil`, `.smooth`, `.knife`, `.vectorEraser`, `.rotate`, `.reflect`,
`.scale`, `.shear` in `shell_commands.rs`.

**One place per rule.**
- Live Corners: `engine/src/hr_live_corners.rs` keeps the sharp path + per-anchor radii in the
  layer's XMP (`hrphoto:liveCorners`); every upstream path edit goes through `edit_path` in
  `path_edit_cmds.rs`, which edits the sharp path and rounds again; geometry is
  `vector/src/hr_round.rs` (`round_with`, `round_each`).
- Linked shapes: `cmd/hr_linked.rs` `sync`, run once after every edit in `Session::edit_with`;
  commands that combine or bake a shape open `hr_linked::scope(Mode::Detach)`.
- Smart Guides: `tools/hr_path_guides.rs` (targets, snapping, drawing) for Pen, Direct Selection
  and Path Selection.
- Anchor edits (Delete, corner/smooth, handle retract, Join across shapes, mask uses the Work
  Path): `tools/hr_anchor_edit.rs`.
- Live preview of any geometry drag: `tools/hr_live_shape.rs` (display-only document copy, first
  in `canvas/display.rs` `display_doc`, applies the mask ghost itself). New reshape tools feed it
  (COMPONENTS.md row).
- Fork tools' pointer events: `canvas/tool_input.rs` `fork_tool_event`; their overlays:
  `tools/vector_ui/overlay.rs`; their options: `panels/options_bar.rs` /
  `hr_vector_tools::options`.
- Cut/erase red: `hr_tokens::CUT`.

UI tool state (Shape Builder regions and drag, vector tool trails, reference point, options bar
values) lives on the app: `PhotocraftApp::hr_vector_tools` and `hr_shape_builder` (each a
`Mutex<State>`, read through the module's `state(app)`), not in module statics.

## Files

- **Own files** (delete on removal):
  - Engine: `crates/engine/src/hr_live_corners.rs`, `hr_retired_brush.rs`;
    `cmd/path_edit_cmds/{hr_round_corners,hr_cut,hr_join}.rs`; `cmd/hr_shape_builder_cmds.rs`;
    `cmd/hr_vector_tools_cmds.rs` + `hr_vector_tools_tests.rs`; `cmd/hr_linked.rs` +
    `hr_linked_tests.rs`; `cmd/edit_cmds/hr_path_copy.rs`.
  - Geometry: `crates/vector/src/hr_round.rs`; the width
    along a stroke: `crates/doc/src/hr_width.rs` (data, presets, curve), `crates/vector/src/hr_width.rs`
    + `hr_width/{outline,follow,edit}.rs` (drawing, outline, points that stay put, the tool's drags);
    engine `cmd/hr_width_cmds.rs`; export `crates/io/src/hr_width_export.rs`; UI `tools/hr_width_tool.rs`.
  - UI: `crates/ui-egui/src/tools/{hr_path_guides,hr_anchor_edit,hr_path_transform,
    hr_live_corners,hr_live_shape,hr_shape_builder,hr_scissors,hr_vector_tools}.rs`;
    `hr_path_clipboard.rs`; `panels/hr_linked_ui.rs`.
  - Icons: `assets/icons/{shape-builder,vector-pencil,smooth-tool,knife,vector-eraser,reflect,
    shear}.svg` (rows in `ATTRIBUTION.md`); Scissors uses the existing `scissors` icon.
- **Hook points in upstream files** (`git grep -n "fork(vector-tools)"`, about 200 lines):
  - Engine: `Cargo.toml` (`kurbo`), `lib.rs` (mods), `cmd.rs` (mods), `shell_commands.rs` (tool
    ids), `path_edit_cmds.rs` (mods, Live Corners in `edit_path`, `path.transformAnchors`),
    `session/execute.rs` (`hr_linked::sync`), `session/documents.rs` (`drop_strokes`),
    `edit_cmds.rs` (paste into the Vector layer, `path.hrCopy` module), `vector_cmds.rs` +
    `vector_cmds/shape.rs` (`new_fill_stroke` pub(crate)), Detach scopes in
    `hr_pathfinder_cmds.rs`, `hr_shape_builder_cmds.rs`, `hr_apply_effects.rs`, `hr_cut.rs`,
    `hr_vector_tools_cmds.rs`; `crates/vector/src/lib.rs` (mod).
  - UI wiring: `lib.rs`, `tools.rs`, `panels.rs` (mods), `state/tool.rs` (variants, `ALL`,
    names, no keys, `VectorBrush` alias), `state/tool_options.rs` (Pencil/Smooth/size fields,
    rubber band and Pen mode defaults), `icons.rs`, `icon_data.rs`,
    `canvas/tool_cursor/hr_icon.rs`, `tools/tool_reset.rs`, `panels/hr_vector_toolbar.rs`
    (slots), `panels/options_bar.rs`, `canvas/tool_input.rs` (`fork_tool_event` arms, Live
    Corners press), `input/shortcuts.rs` (Delete anchors, Shift+M), `canvas.rs` (Live Corners
    cursor, turn cursor, Shape Builder refresh, linked outline).
  - Path tools: `tools/direct_select.rs` (26 hooks: Smart Guides, multi-shape anchors, Live
    Corners sharp path, double-clicks, Shift-click, ghost), `tools/vector_ui/{pen,overlay,
    options,path_ops,paths_panel,shapes}.rs`, `tools/vector_ui.rs`, `tools/shape_bounds_box.rs`,
    `tools/shape_options.rs` (swap), `tools/transform_tool.rs` + `transform_tool/{begin,commit,
    draw}.rs` (path box, live preview), `canvas/canvas_tool_menu.rs` (`PEN_MENU` rows, Free
    Transform Path), `canvas/display.rs` (live shape), `menus/invoke.rs`, `menu_catalog.rs`
    (Join/Cut), `app/commands.rs` (path copy, mask uses path, linked status).
  - Linked UI: `panels/layer_row.rs`, `panels/layer_props_ui.rs`, `panels/layer_menu_ui.rs`.
  - Tests that pin our behaviour instead of Photoshop's: `canvas/canvas_tool_menu/tests.rs`,
    `shape_bounds_box_tests.rs`, `tools/vector_ui/{tests,pen_enter_deselects_tests,
    pen_rubber_band_tests}.rs`, `tools/direct_select/convert_point_drag_segment_tests.rs`.
- **Data and settings**: layer XMP `hrphoto:liveCorners` (sharp path + radii),
  `hrphoto:linkedShape` / `hrphoto:linkedFree` (saved in `.pcraft` and PSD through XMP; no
  manifest field); `hrphoto:vectorBrush` is only read, to drop old strokes. Tool options (saved
  with the UI state): `hr_pencil_fidelity` (50), `hr_pencil_fill` (off), `hr_smooth_strength`
  (50), `hr_vtool_size` (20), `pen_rubber_band` default on, `vector_mode` default `"shape"`. No
  preferences of its own (the vector-mask view pref belongs to [masks](masks.md)).
  The width of a stroke is `ShapeStroke.widths` in the document (not XMP; written only when a
  stroke varies); saved profiles are the tool option `hr_width_profiles`.
- **Shared maps**: `GLOSSARY.md` rows Shape Builder, Scissors, the vector tools, Live Corners,
  Smart Guides, Join/Cut, Free Transform Path, Linked Duplicate; `COMPONENTS.md` row "Live shape
  while its geometry is dragged"; `hr_labels.rs` aliases for `path.join`, `path.cutAtAnchors`,
  the Linked Duplicate commands and the `tools.select.*` ids; `hr_search.rs` internal commands;
  `hr_tokens::CUT`.

## Depends on / used by

- Needs: [vector-layers](vector-layers.md) (Vector layer rules, `hr-pathops`/`hr-vgeom` for
  Shape Builder, Knife, Eraser), upstream's path model and `path_edit_cmds::edit_path`,
  [vector-panels](vector-panels.md) (`hr_shape_paint`: Fill/Stroke, swap button, chips),
  [toolbar](toolbar.md) (Vector toolbar slots, tool keys), [masks](masks.md)
  (`hr_vector_mask_view::Ghost` in the live preview).
- Used by: [vector-effects](vector-effects.md) (Detach scope, live preview refresh),
  [menus-prompts](menus-prompts.md) (contextual task bar calls Live Corners and Join),
  [transform](transform.md) (Move tool shares `direct_select` hit tests),
  [smart-objects-io](smart-objects-io.md) (`hr_vector_copy::add_document` for path copy).
- Removing this area breaks: nothing outside it except the calls listed above.

## Removing it entirely

1. Delete the own files above and their `mod`/`use` lines (`git grep -n "fork(vector-tools)"`).
2. `state/tool.rs`: remove the fork tool variants from `Tool`, `ALL`, names and keys (keep the
   `VectorBrush` alias pointing at an existing tool, or drop it and let old UI state reset);
   `shell_commands.rs`: remove the `tools.select.*` rows in the same order. Remove their arms in
   `icons.rs`, `icon_data.rs`, `hr_icon.rs`, `tool_reset.rs`, `hr_vector_toolbar.rs`,
   `options_bar.rs`, `tool_input.rs`, `overlay.rs`.
3. Revert the hook lines in `direct_select.rs`, `vector_ui/*`, `shape_bounds_box.rs`,
   `transform_tool/*`, `canvas_tool_menu.rs`, `canvas.rs`, `display.rs`, `shortcuts.rs`,
   `app/commands.rs`, `menus/invoke.rs`, `menu_catalog.rs`, `edit_cmds.rs`,
   `path_edit_cmds.rs`, `execute.rs`, `documents.rs` to upstream; drop the Detach scopes.
4. Restore upstream's expectations in the tests listed under Files.
5. Old files: XMP packets stay and are ignored; shapes keep their rounded paths; linked copies
   become ordinary shapes.
6. Remove `kurbo` from `crates/engine/Cargo.toml` if nothing else uses it, the GLOSSARY,
   COMPONENTS, `hr_labels.rs`, `hr_search.rs` rows and `hr_tokens::CUT`.
7. Check: `cargo check -p photocraft-vector -p photocraft-engine -p photocraft-ui-egui`, and
   `git grep "fork(vector-tools)"` returns nothing.

## Building on it

- A new vector tool: a `Tool` variant (after the existing fork ones, in `Tool::ALL` and
  `shell_commands::TOOLS` in the same order), a slot in `hr_vector_toolbar.rs`, engine work as a
  command in its own `cmd/hr_*_cmds.rs` registered in `hr_registry.rs`, UI in its own
  `tools/hr_*.rs` hooked through `fork_tool_event`, `overlay.rs` and `options_bar.rs`. No key
  (Magnus assigns keys). Add an icon row in `ATTRIBUTION.md`, a `tools.select.<id>` alias row in
  `hr_labels.rs` with other apps' names, and a GLOSSARY row.
- Anything that changes path geometry goes through `path_edit_cmds::edit_path` (so Live Corners
  stay) and, if it combines or bakes shapes, opens `hr_linked::scope(Mode::Detach)`.
- A new command that replaces a shape's path keeps its widths by itself (`hr_width_cmds::follow`
  runs after every edit); one that makes new shapes out of a stroked one calls
  `hr_width_cmds::carry`.
- A drag that reshapes geometry feeds `hr_live_shape` (live shape + ghost), never its own
  outline-only preview.
- Snapping of anchors uses `hr_path_guides`, not a second snapping system.
- Colours from `theme::Tokens` / `hr_tokens` (accent for guides, `CUT` for cut/erase).
- Tests: engine `hr_vector_tools_tests.rs`, `hr_linked_tests.rs`, unit tests in
  `hr_live_corners.rs`, `hr_round.rs`, `hr_cut.rs`, `hr_join.rs`, `hr_shape_builder_cmds.rs`; UI
  `canvas_tool_menu/tests.rs`, `shape_bounds_box_tests.rs`. Update this file and `UPSTREAM.md` in
  the same commit.

## On upstream sync

- Upstream edits `direct_select.rs`, `vector_ui/*`, `transform_tool/*` and
  `canvas_tool_menu.rs` often: our hooks are one or two lines each; re-apply them where the code
  moved. Upstream tests asserting Photoshop's Enter-deselects / rubber band off stay changed.
- New upstream tools: keep `Tool::ALL` and `shell_commands::TOOLS` in the same order.
- `edit_path`, `path.transform`, `begin_path`, `PEN_MENU`, `display_doc` or `Drag::Edit`
  reworked: keep the Live Corners route, the `anchors` param, our menu rows and the live-shape
  check first.
- Upstream path Smart Guides or corner rounding for paths: ask Magnus which to keep.
- `edit_with` reworked: keep `hr_linked::sync` after the edit closure; `add_document`: keep
  `drop_strokes` first.

## Known weaknesses

- Live Corners last only on shape layers; on the Work Path, saved paths and vector masks they are
  baked after the session (no XMP there).
- UI tool state (Shape Builder, vector tools) is per app, still shared between documents and
  not visible to the control channel.
- Shape Builder asks the engine for all regions synchronously whenever the document changes; slow
  with many complex shapes.
- Scissors cuts only at segments and anchors (a handle click says so in the status bar).
- Width: arrowhead lines and live text have no varying width; the tool's own clicks have not been
  tried in the running app.
- The fork tools have no keyboard shortcuts (by Magnus's choice, pending his shortcut review).
- `direct_select.rs` carries 26 fork hooks in an upstream file; it is the hardest file to sync.
- Engine tests for the tools were written but not run in the cloud.

## History

- 2026-12-05: Vector-style path tools, Free Transform Path box, Live Corners, Shape Builder,
  Scissors.
- 2026-12-06: Illustrator-style vector tools; Live Corners never pinch.
- 2026-12-23: Width tool.
- 2026-12-07: Join and Cut in the anchor menu (across shapes).
- 2026-12-09: Shapes follow point edits live; Vector Brush removed; Linked Duplicate; copy and
  paste paths as vector shapes.
- 2026-12-10: Live Corners full round edge level; Smart Guides skip linked copies.
- 2026-12-12: review; code tagged `fork(vector-tools)`; cut/erase red as `hr_tokens::CUT`;
  Search aliases for the vector tools; GLOSSARY rows.
- 2026-12-12: invisible cleanup: vector tool and Shape Builder state moved from module statics onto the app.
- 2026-12-25: the Smooth tool rounds corners (UPSTREAM.md › Fixes from the full app test).

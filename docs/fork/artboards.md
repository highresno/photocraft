# Artboards

Slug: `artboards` · Code tag: `fork(artboards)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Every document is artboards** (UPSTREAM.md › Illustrator-style artboards): File › New always
  makes "Artboard 1"; a JPG, PNG, plain PSD or older .pcraft opens wrapped in "Artboard 1" the
  size of the image. Boards are transparent; a board colour becomes a locked Solid Color
  "Background" layer at the bottom of its layers (New Document › Transparent makes none, and then
  keeps "Layer 1"). There is no canvas edge or canvas shadow, only the boards on the pasteboard.
- **The active artboard is the canvas** (UPSTREAM.md › The active artboard is the canvas): the
  board of the active layer (picked in Layers, the Artboards panel or by working on the canvas).
  Rulers count from its corner, the grid is drawn per board, each guide belongs to one board,
  Info / Properties › Document / layer X-Y measure from it, Select All and Inverse, Align to
  Canvas, F / Ctrl+0 (fit), flat exports (Save As PNG/JPG…, Export, Quick Export, Save for Web,
  Print, Render Video), Copy Merged, filter centres, Image Rotation (also Arbitrary), Trim and
  Reveal All use it. A 90°/180° turn or flip turns the board's guides with it.
  View › Fit All Artboards on Screen (Shift+F) shows every board.
- **Image › Artboard Size** (Photoshop's Canvas Size, renamed) resizes the active board around
  the anchor; layers stay. **Image Size** scales the whole document so the active board gets the
  typed size. **Crop** frames the active board; Delete Cropped Pixels is off by default
  (`hr_crop_delete`).
- **Artboards work like canvases** (UPSTREAM.md › Artboards work like canvases): every layer
  belongs to a board. Moving or transforming never changes board by itself; a Move drag, or a
  drag inside the Free Transform box, released with the pointer over another board moves the
  layers there (a Move drag also gives that board an accent outline while dragging). Paste goes to the active board (centred if it lies off it); Paste in Place joins the
  board it lies on. Delete Artboard deletes the board with its layers (one undo step); the last
  board can't be deleted.
- **Layers render only inside their artboard** (UPSTREAM.md › Layers render only inside their
  artboard): Adjustment Layers (effect layers), fill-layer effects, live/smart filter edges, Copy,
  Layer via Copy, Copy of a mask and Auto Tone/Contrast/Color stop at the layer's board.
- **Artboards panel** (UPSTREAM.md › Artboards panel): Window › Artboards (tab 4 of the
  Navigator group). Rows top first (shape, name, size, layer count). Click = active board,
  double-click = zoom to it, middle-click = delete, right-click = Zoom to Artboard, Rename,
  Duplicate, Add Artboard Beside, Delete. Footer: trash, +, Artboard tool (icon button, lit while boards are unlocked). The Layers panel shows
  only the active board's layers under a header line (double-click = Artboard Size); the All
  Artboards button in the Layers header shows every board. A press with a painting/drawing tool
  inside another board first selects that board's top layer. Smart Object rows say "linked ×N";
  the layer menu has Duplicate to Artboard › board.
- **Edit Artboards** (UPSTREAM.md › Edit Artboards toggle): boards are locked on the canvas. The
  Artboard tool is the edit mode (picking it unlocks; any tool but Artboard/Hand/Zoom/Rotate View
  locks again). While unlocked, clicks and marquees pick only boards. The Artboard tool has no key.
- **Artboards past the top and left** (UPSTREAM.md › Artboards past the top and left): boards can
  be dragged or added above/left; the view follows the document's shift, nothing jumps.
- **Artboard row in Layers; new documents get only the Background** (UPSTREAM.md › Artboard row
  in Layers): board rows (header line, All mode) are never selected by a click.
- **Start on a layer** (UPSTREAM.md › Start on a layer): a new or opened document starts with the
  top layer inside its board active, never the board itself.
- **Off-board layers**: a selected layer dragged wholly off its board shows faintly with a dashed
  box, and a Move press there picks it so it can be dragged back. While transforming, the part
  past the active board shows faintly.

Lives in other areas but depends on this one: "Ignore Artboard Edges" on effects
([live-effects.md](live-effects.md)), Copy Full
Layers / Copy what the canvas shows and Export Vector's artboard clip (smart-objects-io), the
locked Background layer (locks).

## Why

- 2026-12-05: in Illustrator all artboards share one layer stack and it gets messy; Layers should
  show the board he works in. Smart Objects reused across boards (edit once, all update).
- 2026-12-06: canvas vs artboard is confusing; he wants Illustrator's model (always artboards).
- 2026-12-07: boards kept moving by accident; they change only on purpose (Edit Artboards).
- 2026-12-08 21:40 (angry): rulers, grid, Ctrl+A and Properties used the hidden canvas. "Why can't
  an artboard just work like a canvas?" He chose: active board = canvas everywhere; content
  outside boards is not wanted ("everything should be in artboard A, B or another"); layers must
  not hop boards by their centre; Ctrl+V pastes into the selected board.
- 2026-12-09: a copied FLARE Adjustment Layer came out twice the board's width.

Must keep working: PSD round trip with Photoshop artboards; upstream's tests and the CLI (the
model is off there); `.pcraft` files with guides keep their board links; nothing a person sees
measures the hidden canvas.

## How it works

**Data.** An artboard is still upstream's top-level group with `Layer::artboard()`
(`photocraft_doc::Artboard { rect, background, preset }`), so PSD export/import, Export ›
Artboards to Files and every upstream `layer.artboard.*` command keep working. The document's own
canvas (`doc.bounds()`, `doc.size`) is only the hidden area that holds every board; it grows with
`artboard_cmds::fit_canvas`. Fork fields:

- `Guides::hr_boards: Vec<GuideBoard>` (doc `lib.rs`): which board each guide belongs to, keyed by
  orientation and position like `Guides::colors`. Saved in `.pcraft` (it is part of `Guides`),
  remapped with layer ids on load (`format/convert.rs`). `Guides::board`, `set_board`,
  `prune_colors`.
- `Document::hr_origin: [i64; 2]` (doc `lib.rs`): how far the document was shifted right/down to
  keep boards right of and below (0, 0). Not saved (`convert.rs` loads 0).

**One switch.** `hr_model::set_enabled(true)` in `apps/photocraft/src/main.rs`. Everything checks
`hr_model::enabled()`; tests and the CLI keep upstream behaviour. `hr_model::set_editing` is the
Edit Artboards switch (shell sets it, `pick_cmds` reads `boards_locked`/`editing`).

**The one place for each rule.**

- "The active board": `hr_canvas::board_of(doc, active)` (active layer's board, else the top one);
  `hr_canvas::board` = the same while the model is on; `hr_model::active_board(session)` adds the
  rect.
- "The canvas" a feature means: `hr_canvas::rect`/`rect_of`/`corner`/`size`/`ruler_zero`
  (engine), `canvas/hr_canvas.rs` (shell, for a document that may not be the active one). A
  layer's own area: `hr_canvas::layer_rect`. Code with only a `Document` finds the active layer
  with `hr_canvas::noted_active` (recorded by `note_active` in `jobs.rs` `dispatch` at the start of
  every command).
- Flat outputs: `hr_canvas::flat_board` (`hr_model::flat_view`), the active board as its own
  document.
- Membership: `hr_model::settle_if_enabled` after every edit (called from `Session::edit_with`,
  `session/execute.rs`, with the session's `hr_boards` hints: the view centre the UI notes before a
  paste, `note_view_centre`, and Paste in Place, `note_paste_in_place`): pastes/places go to `view_board`, loose top-level layers are adopted
  (`adopt_loose`, `owner_for`), guides settle (`hr_canvas::settle_guides`). Where a layer sits:
  `hr_model::nest_bounds` (never an effect layer's rendered pixels). Move drops: `drop_board`
  (`layer.translate`'s `at`; `edit.transform`'s `at`, sent by
  `tools/transform_tool/hr_board_drop.rs` from the last drag inside the box) and `nest_into`
  (moves.rs, also called at the end of `transform_cmds.rs` `transform_doc`). Boards stay transparent:
  `transparent_boards_if_enabled` after every edit.
- Opening: `hr_model::ensure_if_enabled` (wrap in Artboard 1, adopt loose layers and guides) in
  `color_cmds::open_document`, `cmd.rs` file.new, `edit_cmds` New from Clipboard, `app/files.rs`,
  `dialogs/open_prompt.rs`.
- Board operations: `hr_model::artboard_size`, `crop`, `image_size_board`/`snap_board_size`,
  `delete_keep_layers` (`layer.artboard.delete`); `hr_board_ops::turn` (with `turn_guides`), `rotate_arbitrary`, `trim`, `reveal_all`.
- Shell: Layers scope and the Artboards panel `panels/hr_artboards.rs` (scope is egui temp data
  per document, following the active layer; never saved); Edit Artboards
  `tools/hr_edit_artboards.rs` (`sync` each frame); off-board ghost `canvas/hr_off_board.rs`;
  view follows `hr_origin` in `canvas/hr_board_origin.rs`.

**Commands.** Upstream ids, no new engine command except `layer.artboard.delete` (spec in
`artboard_cmds.rs`). Shell: `view.hrFitAllArtboards`, `window.panel.artboards`. `layer.translate`
takes `at`; `layer.artboard.addBeside` takes `background`/`color`.

## Files

- **Own files** (delete on removal):
  - `crates/engine/src/cmd/artboard_cmds/hr_model.rs` - the model: switch, membership, open, board ops.
  - `crates/engine/src/cmd/artboard_cmds/hr_canvas.rs` - active board = canvas, guides per board, flat board, off-board.
  - `crates/engine/src/cmd/artboard_cmds/hr_board_ops.rs` - Image Rotation (incl. Arbitrary, guides follow), Trim, Reveal All on the active board.
  - `crates/engine/tests/hr_artboard_membership.rs` - the model's own test binary (global switch), incl. the `doc.bounds()` ratchet.
  - `crates/ui-egui/src/panels/hr_artboards.rs` - Artboards panel, Layers scope, All button, linked label, Duplicate to Artboard.
  - `crates/ui-egui/src/tools/hr_edit_artboards.rs` - Edit Artboards switch and the footer's Artboard tool icon button.
  - `crates/ui-egui/src/canvas/hr_canvas.rs` - shell view of the canvas.
  - `crates/ui-egui/src/canvas/hr_off_board.rs` - faint off-board layers, `GHOST_ALPHA`.
  - `crates/ui-egui/src/canvas/hr_board_origin.rs` - view follows `hr_origin`.
  - `crates/ui-egui/src/tools/transform_tool/hr_board_drop.rs` - Free Transform box dropped on another board.
- **Hook points in upstream files** (`git grep -n "fork(artboards"` lists every line; a few are
  shared `fork(live-effects, artboards)`):
  - App: `apps/photocraft/src/main.rs` (turns the model on).
  - doc: `lib.rs` (`Guides::hr_boards`, `GuideBoard`, `board`/`set_board`/`prune_colors`, `hr_origin`).
  - format: `convert.rs` (guide board remap, `hr_origin` = 0).
  - engine: `artboard_cmds.rs` (mods, `fit_canvas` loose bounds and `note_shift`, addBeside
    background, delete spec), `cmd.rs` (Image Rotation hook, file.new, Select All/Inverse),
    `canvas_geom.rs` (guide boards follow canvas maps), `color_cmds.rs` (open), `edit_cmds.rs`
    (Copy Merged, copy one layer, Layer via Copy, copy mask, Auto Tone, paste in place, New from
    Clipboard, ruler origin), `extra_cmds.rs` (Reveal All), `file_cmds/save.rs` (flat encode),
    `fx_layer_cmds.rs` + `smart_cmds/rendering.rs` (board as render area, shared with
    live-effects), `image_cmds.rs` (Image Size, Artboard Size, Crop, Trim, label), `filters.rs`
    (filter centre), `layer_multi_cmds.rs` + `align.rs` + `moves.rs` (clip_to_rect, align bounds,
    nest_into, drop_board), `pick_cmds.rs` (Edit Artboards gate, off-board pick), `print_cmds.rs`,
    `video_cmds.rs`, `web_cmds/quick.rs`, `web_cmds/save_web.rs` (flat view), `doc_state.rs`
    (start on a layer), `hr_lock_guard.rs` (origin shift), `jobs.rs` (`note_active`),
    `session/execute.rs` (settle with `hr_boards`, transparent boards), `lib.rs` (`Session::hr_boards`),
    `shell_commands.rs` (Artboard tool has no key).
  - ui-egui: `canvas.rs` (mods, no canvas shadow/edge, press hook, Edit Artboards sync, off-board
    draw, origin follow, F fits the board, Hand past the transform box), `canvas/artboard_ui.rs`
    (pasteboard quads, Fit All Artboards, `fit_rect` pub(crate), transparent board background),
    `canvas/move_ui.rs` + `canvas/paint.rs` (drop board and its outline), `canvas/rulers.rs`
    (rulers, grid, guides per board), `canvas/tool_input.rs` (unsnapped "+"/handle press),
    `canvas/view_xform.rs` (`fit_view_in`), `tools/artboard_tool.rs`, `tools/crop_ui.rs`,
    `tools/move_hover.rs`, `tools/transform_tool/draw.rs` (`add_clipped`),
    `tools/transform_tool/hr_move_live.rs`, `tools/transform_tool.rs` + `pointer.rs` + `commit.rs`
    (box drop), `tools.rs`, `dialogs/` (`sizing.rs`, `new_doc_ui.rs`,
    `open_prompt.rs`, `export_dialog.rs` (with own `hr_export_boards.rs`: Artboard menu, All
    Artboards, board preview), `file_ui/web.rs`, `blur_pins.rs`, `hr_flare_pins.rs`,
    `filter_preview_ui.rs`, `camera_raw_ui/convert.rs`, `gallery_ui.rs`, `liquify_ui.rs`),
    `panels/` (`layers.rs`, `layer_row.rs`, `info.rs`, `doc_props_ui.rs`, `layer_props_ui.rs`,
    `dock.rs`, `panel_docking.rs`), `panels.rs`, `dock.rs`, `menu_catalog.rs`, `menus/invoke.rs`
    (paste notes the view centre), `menus/view_cmds/dispatch.rs`, `app/files.rs`,
    `state/panel_state.rs`, `state/tool_options.rs`, `state.rs` (`UiState::hr_board_prev_tool`, the
    tool Edit Artboards returns to).
- **Data and settings**: `Guides::hr_boards` (saved in .pcraft), `Document::hr_origin` (not
  saved); preferences `layersPanelOptions.hrAllArtboards` (`hr_all_artboards`), tool option
  `hr_crop_delete` (Crop › Delete Cropped Pixels, default off). Nothing new in PSD.
- **Shared maps**: `hr_labels.rs` FEATURES rows `image.canvasSize` (shown "Artboard Size…"),
  `window.panel.artboards`, `view.hrFitAllArtboards`; `GLOSSARY.md` rows Artboard, Active
  artboard, Artboard Size, Artboards panel, Fit All Artboards, Edit Artboards.

## Depends on / used by

- Uses: upstream's artboard groups and commands, `locks` (locked Background, `hr_lock_guard`).
- Used by: [live-effects.md](live-effects.md) (effect layers and smart stacks render over
  `layer_rect`; Ignore Artboard Edges), smart-objects-io (Copy
  takes what the board shows; vector export clips boards), guides-fields-text (guides per board),
  layers-panel (header line, All button sits in the Finder header).
- Removing this area breaks: every `hr_canvas::*` caller (they would need `doc.bounds()` back),
  the live-effects hooks marked `fork(live-effects, artboards)`.

## Removing it entirely

1. Delete the own files above; remove their `mod` lines (`artboard_cmds.rs`, `canvas.rs`,
   `panels.rs`, `tools.rs`).
2. Revert every `fork(artboards)` hook to upstream: callers of `hr_canvas::rect*`/`layer_rect`/
   `flat_view`/`preview_bounds` go back to `doc.bounds()` / the document; restore the
   `"Canvas Size…"` shortcut Cmd+Alt+C only if Copy Full Layers moves off it.
3. Keep `Guides::hr_boards` with `#[serde(default)]` (or drop it in doc + format together; old
   files still open since it is defaulted). Drop `Document::hr_origin` with its literals.
4. Remove `set_enabled(true)` from `main.rs`, the FEATURES rows and GLOSSARY rows, the
   `hrAllArtboards` / `hr_crop_delete` options.
5. Check: `cargo check -p photocraft-engine -p photocraft-ui-egui -p photocraft`,
   `git grep "fork(artboards"` returns only shared lines you rewrote.

## Building on it

- Anything that means "the canvas" asks `hr_canvas` (engine) or `canvas/hr_canvas.rs` (shell).
  Never add `doc.bounds()` / `doc.size.` for what a person sees: the ratchet test
  `no_new_feature_measures_the_hidden_canvas` (baseline 458 on 2026-12-12) fails. Lower the baseline when you
  remove uses.
- "Which board" is `hr_canvas::board_of` / `hr_model::board_at` / `owner_for`; don't write another
  `artboards().rev().find(...)`.
- New flat output: run it through `hr_model::flat_view`. New per-layer render: `layer_rect`.
- A new edit that places layers: make its History label contain "Paste" or "Place" if it should
  land on the active board, else `adopt_loose` gives it the board it lies on.
- Engine tests go in `crates/engine/tests/hr_artboard_membership.rs` (the model is a process-wide
  switch, so not in the shared test binary).
- Same commit: this file, the UPSTREAM.md entry (with `- Area:` line), GLOSSARY.md, hr_labels.rs
  aliases for other apps' names.

## On upstream sync

- Upstream moved its UI to the craft UI framework and split the engine (after v0.23.1): every
  ui-egui hook here must be re-placed; the engine hooks move to `engine-core`.
- If upstream changes `canvas_size`, `crop`, `trim`, `turn`, `encode`, `open_document`,
  `file.new`, `layer.translate`'s nest / `auto_nest`, `fit_canvas`/`add_beside`'s shift,
  `clip_to_canvas`, the Layers row listing or the Navigator tabs: re-apply the one-line hooks.
- A new upstream use of `doc.bounds()` that means the visible canvas: route it through `hr_canvas`
  and set the ratchet to the new count.
- If upstream ever stores artboards outside layer groups, move `hr_model` onto that.

## Known weaknesses

- The hidden canvas still exists: ~458 lines read `doc.bounds()`/`doc.size`; each is a possible
  "measures the wrong canvas" bug (ratchet only stops new ones). Clean-up rounds (2026-12-12,
  fix round J1): round 1 moved whole-canvas analyses, Slices From Guides, the status bar size,
  Crop's ratios and Fit Layers' fallback to the active board; round 2 the Gradient tool and Paint
  Bucket (the layer's board) and mask thumbnails in Layers (framed on the layer's board); round 3
  the Crop tool's Original Ratio, X (swap) and ratio-from-selection frame; round 4 (J1b) filters,
  Stroke, Clear, Lens Correction, retouch tools, Render filters (the layer's board), selections,
  Symmetry, snapping, guide layouts, Histogram, Export size, new Gradient Fill layers (the active
  board), point selections (`hr_canvas::at_point`) and pasteboard clicks (`on_pasteboard`).
  Many of the rest are storage (tiles,
  GPU textures, masks over the whole document) and must stay; the ones still worth moving are
  listed in the history below.
- Three process-wide switches are left in `hr_model`/`hr_canvas`: `ENABLED` (the model is on: an
  app setting like `hr_vector_layer::set_enabled`, read by ~150 lines, many with only a
  `Document`), `EDITING` (Edit Artboards: read by upstream's pick functions, which get only a
  `Document`) and `ACTIVE` (each document's active layer, for flat exports, Print and jobs on
  other threads, which get only a `Document`). Moving them means passing the session through
  upstream signatures; not worth the merge cost now. The paste hints and Edit Artboards' previous
  tool moved to the session and UI state on 2026-12-12.
- Image Rotation › Arbitrary drops the board's guides (as upstream's canvas loses all guides at
  an arbitrary angle); Color Sampler points don't follow a board turn.
- A drag inside the Free Transform box shows no accent outline on the board it will drop on
  (the Move drag does); the board is picked when the box is applied.
- Liquify and Filter Gallery show only the board but still compute over the whole hidden canvas.
- An existing Gradient Fill layer is laid out in the hidden canvas by the compositor (CPU and
  GPU); only new ones are laid out over their board. The Magnetic Lasso's edge tracer and Select ›
  Modify's "apply at canvas bounds" still use the hidden canvas.
- Live effects whose centre was stored against the old hidden canvas may sit elsewhere once.
- The Artboards panel draws its rows with literal sizes, not a shared row component; "Outside
  Artboards" only appears if adoption failed.
- Not reproduced in the cloud: "+" buttons and Hand after paste fixes were reasoned, not run.

## History

- 2026-12-05: Artboards panel, Layers scoped to the active board (`c47270fff`, `579eed84e`).
- 2026-12-06: Illustrator-style artboards (`9fbba08ca`), membership follows position.
- 2026-12-07: Edit Artboards (`1749b87fe`), effect layers no longer jump boards (`88e291342`),
  Image Size on the active board (`343faf4bf`), Start on a layer.
- 2026-12-08: Artboard tool is the edit mode (`e33600948`), boards past top/left (`60ac68a10`),
  active board = canvas (`0c12c16e2`..`47a890e9b`), round 2 (`23984645a`), Ctrl+V into the active
  board (`d31f6a929`).
- 2026-12-09: layers render only inside their board.
- 2026-12-12: review: tagged `fork(artboards)`, one "active board" rule (`board_of`), panel zoom
  uses `fit_rect`, Artboard Size moved into FEATURES (code label back to upstream), search aliases,
  Delete greyed out for the last board in the panel menu, shared `GHOST_ALPHA`. Hidden-canvas
  rounds 1–4 (ratchet 528 → 458).
- 2026-12-25: very large new documents open without freezing (UPSTREAM.md › Fixes from the full
  app test).
- 2026-12-25: crop, Canvas Size and Reveal All always change the artboard with the image
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: nothing to notice: the test for Solid Color layers matches how they are drawn now
  (UPSTREAM.md › Fixes from the full app test).

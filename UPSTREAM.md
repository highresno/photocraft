# Upstream sync log

This repository (`highresno/photocraft`) is Magnus's own version of PhotoCraft. It is **not** a
GitHub fork: it carries the full history of the original, and the original is a git remote.

| | |
|---|---|
| Original (upstream) | https://github.com/storytold/photocraft |
| Remote name | `upstream` |
| Base release | **v0.23.1** (`45066c48292e92229ada3459a83453439514c83d`, 2026-11-11) |
| Currently synced to | **v0.23.1** plus single merged fixes (see the log below) |

## Branches

- `main`: **Stable**, the version Magnus uses every day.
- `experimental`: **Experimental**, where all AI work lands first. Merged into `main` only when
  Magnus asks (FORK.md › Merging to Stable).

## How to take changes from the original (procedure for an AI)

**Imagine goes its own way (Magnus, 2026-12-12).** We no longer plan a full merge of an upstream
release tag: upstream rewrote its UI on the craft UI framework (#15449) and split the engine, so a
tag merge is ~457 conflicting files, and Magnus wants his own style, not a shared base. Instead we
take **single merged upstream fixes** (mainly engine, file formats, crashes), and only when Magnus
asks for a round.

1. `git remote add upstream https://github.com/storytold/photocraft` (if missing), then
   `git fetch upstream`.
2. List the candidate merged PRs since the last round (see the newest "merged upstream fixes" log
   entry for where to continue) with a short note on what each fixes, and wait for Magnus's OK.
3. Take each approved PR as its own commit on `experimental`: `git diff <merge>^1 <merge>` without
   docs, `git apply --check`, then `git apply -3`. Engine paths after the split need remapping
   (`crates/engine-core/src/cmd` -> `crates/engine/src/cmd`). Where it collides with a local
   change, **our code wins**: skip it and note why.
4. Before touching a local change's files, read its area doc in [`docs/fork/`](docs/fork/README.md)
   and its "On sync" note below.
5. `cargo check` (and the tests of the touched crates when they can run), then push to
   `experimental`. Into `main` only when he says so.
6. Log the round below: PRs taken, PRs looked at but skipped and why, where the next round starts.

## Local changes

### Merged Copy in the Layers menu (since 2026-12-30)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: the right-click menu under the layers has, below New Group, **Merged Copy** (everything
  visible as one new pixel layer) and **Merged Copy as Smart Layer** (copies of every layer inside
  one Smart Object, hidden ones too, still hidden). Both land on top of the whole stack, are one
  undo step and leave the layers below as they are. Stamp Visible is now called Merged Copy
  everywhere; its shortcut (Ctrl+Alt+Shift+E) still puts the copy above the active layer.
- Why: Magnus (2026-12-30) wants a merged copy without losing the layers, flat or editable.
- Files: `crates/engine/src/cmd/hr_merged_copy.rs` (new, `layer.mergedCopySmart`),
  `cmd/stamp_cmds.rs` (`"place":"top"`, `need_visible`), `cmd/smart_cmds/unpack.rs` (Convert to
  Layers gives ids already in the document fresh ones), `cmd/hr_registry.rs`, `cmd.rs`, `lib.rs`;
  `crates/ui-egui/src/panels/layers_empty_menu.rs`, `hr_labels.rs`, `hr_search.rs`, test in
  `layers_empty_area_menu_tests.rs`.
- On sync: keep the `place` branch in `stamp_visible`; the smart one uses upstream's
  `layers_to_smart` unchanged.

### PDF Options (since 2026-12-29)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: Save As, Save a Copy and Artboards to PDF open one window before writing a PDF.
  - **Preset**: Print (PDF/X-4), Print (PDF/X-1a), Proof (sRGB, JPEG, at most 150 PPI), Custom, and saved
    presets (the + beside the menu), which hold every setting. The print presets leave Scale and PPI
    alone. A setting changed by hand turns the preset to Custom. The last preset comes back.
  - **Artboards**: the active one, all with a page each, or all on one page as they lie.
  - **Scale** (1:1 to 1:20 or Custom) and **PPI**, the written file's own: 1:10 at 100 PPI is a
    100 PPI file. The document stays as it is, and vectors and text stay vectors and text.
  - **Bleed**, in the file's unit, measured inwards from the artboard's edge. It starts at what New
    Bleed Guide's guides give, and scales along. Without Include Bleed the page ends at the trim line.
  - **Standard**, **Color Profile** (the document's, sRGB, one on the PC or a file) and
    **Compression**. Only the file is converted, never the document.
  - The size of the page and of what is left inside the trim line, or that there is no bleed.
  - PDF/X is refused, not mislabelled, without a real press's CMYK profile (the app's own only
    resembles one), with a page past 5080 mm, or for X-1a with an ICC version 4 profile.
- Why: Magnus (2026-12-29): he sends large prints as 1:10 PDFs with a PPI he picks himself, and asked
  for the best version, with standard presets as in Photoshop, to send straight to the print shop.
- How: `io::pdf::hr_output::sheet` lays an artboard out (what the page shows, its unit, its pixels);
  the page matrix scales, and only pictures are resampled (Image Size's Bicubic Automatic).
  `hr_ink::Ink` converts pictures and drawing operators (relative colorimetric, black point
  compensation) as they are written; `hr_standard` has PDF/X's rules, output intent and metadata.
  X-1a joins everything see-through and what is under it into one opaque CMYK picture
  (`hr_pages::Parts::flatten`). Commands take `file_cmds::PDF_PAGE_KEYS`, which skip the window.
  Profiles Adobe's apps installed are listed too (`installed_profiles::profile_dirs`).
  The original's `raster_pdf` (JPEG pages for Artboards to PDF) is gone.
- Checked with a separate script for the rules of ISO 15930-1 and -7, qpdf, and Ghostscript and
  Poppler renders. Not in Acrobat's Preflight or at a print shop.
- Files: own `io/src/pdf/hr_output.rs`, `hr_ink.rs`, `hr_standard.rs`,
  `engine/src/cmd/file_cmds/hr_pdf_page.rs`, `engine/tests/hr_pdf_print.rs`,
  `ui-egui/src/dialogs/hr_pdf_options_ui.rs` and `hr_pdf_form.rs`; hooks in
  `io/src/{lib,pdf,export_estimate}.rs`, `io/src/pdf/{hr_pages,text}.rs`,
  `engine/src/cmd/{file_cmds,artboard_cmds}.rs`, `file_cmds/save.rs` (`for_file` takes the page),
  `engine/src/installed_profiles.rs`, `automation/src/rpc.rs`, `apps/photocraft/src/services.rs`,
  `ui-egui/src/{app,lib,dialogs,services}.rs`, `app/{files,frame}.rs`, `menus/view_cmds/dialogs.rs`.
  `SaveOpts` and `FormatChoices` are `Clone`, no longer `Copy`.
- On sync: keep our `export_with` page argument; if upstream adds PDF options of its own, put ours in
  its window and drop what it has.

### Guides and bleed in PSD and PDF (since 2026-12-29)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: a PSD keeps the guides' own colours and which artboard each guide belongs to, also when an
  opened PSD's guides are changed and it is saved again. New Bleed Guide on a second artboard beside
  the first makes all four guides there. A PDF page of an artboard with bleed guides carries the
  trim line (TrimBox) and the bleed (BleedBox), as InDesign writes them; no crop marks. If the
  guides no longer sit evenly (one moved or deleted, the board resized), the PDF is saved without
  the boxes and the save says so.
- Why: Magnus (2026-12-29): he makes print files; the printer must see where to cut.
- How: `GuideBoard::bleed` marks the guides New Bleed Guide makes and `doc::hr_bleed::trim` reads
  them. A guide's position is also its key, so a second board's guide at the same position is put
  1/65536 px off (`Guides::hr_place`). PSD: `artb` lists (`guideIndeces`) come from the guides'
  boards and are read back; image resources 1092 and 1097 are written new when a guide has a colour
  of its own (layout from Photoshop's files; not opened in real Photoshop here).
- Files: own `doc/src/hr_bleed.rs`, `io/src/hr_guide_boards.rs`, `io/src/pdf/hr_output.rs`,
  `engine/tests/hr_bleed_export.rs`; hooks in `doc/src/lib.rs`, `io/src/{guides_map,comps_map,
  psd_import,pdf}.rs`, `io/src/psd_export/document.rs`, `engine/src/cmd/{edit_cmds,artboard_cmds}.rs`,
  `engine/src/cmd/artboard_cmds/{hr_canvas,hr_board_ops}.rs`.
- On sync: if upstream writes 1092 itself, drop `guides_map::fresh_resources`; if it stores a bleed
  per document or board, read that in `hr_output` and drop the mark. Keep `PrintPage::hr_entries`.

### Export As exports the artboard you choose (since 2026-12-29)

- What: Export As shows the active artboard's size (before: the whole hidden canvas, 42605 × 9156
  for a 9156 × 9156 board) and, with several boards, an Artboard menu: any board, or All Artboards
  (one file each, named as Layer › Export As names several layers). A typed Width no longer
  squeezes the picture. Save for Web shows the active board too. The preview of a big picture is
  flattened small first instead of resizing every layer, and its spinner is visible.
- Every flat output (Save As TIFF/PNG…, Quick Export, Print) follows a board picked just before:
  the active layer is now recorded when it changes, not only when the next command starts.
- Save As to a TIFF from a document with several artboards is always a copy: the TIFF holds only the
  active one, so the document keeps its own file and stays unsaved (`hr_canvas::flat_drops_boards`,
  `app/files.rs` `saves_copy`), and Save As suggests .imagine instead of the TIFF it came from.
- Why: Magnus (2026-12-29, decision card): the numbers did not follow the artboard.
- Files: own `ui-egui/src/dialogs/hr_export_boards.rs`; hooks in `dialogs/export_dialog.rs`
  (`write_batch` is the file loop shared by layers and boards), `dialogs/file_ui/web.rs`,
  `web_preview.rs`, `dialogs.rs`; engine `artboard_cmds/hr_canvas.rs` (`one_board`),
  `session/documents.rs` (`note_layer_change`). A big TIFF shows no size estimate.
- On sync: keep the `fork(artboards)` hooks in `export_dialog.rs`; if upstream reworks the dialog,
  its size must come from `boards::opening` and its document from `boards::source`.

### Pixels or millimetres per file (since 2026-12-29)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: the canvas info pill always shows zoom, the active artboard's size in px and in mm, a
  px | mm switch and the DPI (a click opens Image Size); mode, layers and status still come on
  hover. The switch changes the unit of rulers, guides, positions, sizes, artboards, corner radii,
  stroke widths and dashes, pointer readouts and the grid (100 px / 10 mm, each spacing editable in
  Preferences). Brushes, feather and effects stay px, type stays in its own unit. Each `.imagine`
  file remembers its unit; new files take New Document's; files without one open in px. In Search:
  Show Measurements in Pixels / in Millimeters (no shortcut).
- Why: Magnus (2026-12-29, grill): he makes print files and needs pixels, mm and DPI together.
  Separate from the Pixel | Vector switch on purpose. Always 1:1, no print scale.
- How: everything still reads upstream's one setting `unitsAndRulers.rulers`. `hr_units::sync` copies
  the shown file's `Document::hr_unit` into it and writes a change back to the file, outside
  history and without an unsaved mark (as Grid overlays). `widgets::length_field` is the field for a
  length of the drawing.
- Files: own `ui-egui/src/hr_units.rs`, `ui-egui/src/widgets/hr_length.rs`; `hr_unit` beside
  `hr_overlays` in `doc/src/lib.rs`, `format/src/{manifest,convert}.rs`, `damage.rs`,
  `session/history.rs` (`carry_overlays`); `hr_every_px`, `hr_every_mm`, `hr_grid_for` in
  `engine/src/prefs.rs`; `shell_commands.rs`; ui-egui `canvas/canvas_overlay.rs`, `app/frame.rs`,
  `prefs/prefs_ui/save.rs`, `dialogs.rs`, `dialogs/new_doc_ui.rs`, `hr_search.rs`, `hr_labels.rs`,
  `widgets/{fields,hr_segmented}.rs`, and the fields in `tools/` and `panels/` that call
  `length_field` or `length_text`.
- On sync: if upstream adds a px-only field for a size, radius or stroke width, use `length_field`;
  if it stores a unit per document itself, prefer theirs and drop `hr_unit` and `sync`.

### AI Upscale (since 2026-12-28)
- Area: [docs/fork/ai-upscale.md](docs/fork/ai-upscale.md)
- What: Image › AI Upscale… makes the image 2 or 4 times as large with an AI model on this PC.
  Faithful (VOSR 2.0) stays true to the original; Creative (Kandinsky ImageSR 2.0) draws new
  detail, with a Creativity slider 0–8. Before and after of a part of the image in the dialog.
  Text, shapes and Vector layers are drawn again from their vectors; pictures inside Smart
  Objects, transformed layers' originals, masks and cut-out edges are enlarged by the model.
  Models are downloaded once from the dialog. Image Size is unchanged.
- Why: Magnus (2026-12-28, "Fix upscale på best muligvis"), after the comparison with Photoshop's
  Generative Upscale. Quality ahead of speed and download size.
- Files: `crates/ml/src/{vosr,kandinsky,tiles,packs}.rs` and `kandinsky.dgl` (new; `packs.rs` took over
  Generative Fill's downloads), `cmd/hr_upscale_{cmds,layers,pixels,tests}.rs`,
  `dialogs/hr_upscale_ui.rs`; hooks tagged `fork(ai-upscale)`. The download button is shared:
  `hr_genfill_ui::model_download`.
- On sync: `resample_doc` in `image_cmds.rs` does the resize; if upstream makes it resize more kinds
  of pixels, see whether the model should do those too. If upstream adds its own Generative
  Upscale, compare results and keep the better one.

### Adjustment Layers show a change at once (since 2026-12-29)
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)
- What: hiding a layer under an Adjustment Layer, or switching an effect under it off, shows after
  about 0.15 s, also on very large artboards. Until the full render is done it is a rough one made
  from a reduced copy; when an effect can't be reduced (Add Noise) the picture below shows without
  the effects. A small change (a brush stroke) keeps the old render meanwhile, as before. And a
  render that got lost on the way is made again by itself, without a click or a mouse move.
- Why: Magnus (2026-12-29, "oppdateres ikke adjustmentlayeret og viser gammelt"). On a 9156 x 9156
  artboard the old picture stayed for 6 to 7 s, with nothing to tell that a new one was coming.
- How: before the full renders the worker makes a preview of all outdated layers, bottom to top
  (`cmd/hr_live_preview.rs`), and sends it as one. It is never recorded as current, so the full
  render always follows. `fx_layer_cmds::shows_far_off` decides whether the change is worth it.
  `hr_live_async::install` looks at an unchanged document again after 1, 2, 4 ... 64 s while
  something is outdated, and `next_poll` keeps frames coming for that. The app also asks for a
  frame after the panels are drawn: a render started by a click in a panel got none before.
- Files: engine `cmd/hr_live_preview.rs` (new), `cmd/{hr_live_job,hr_live_async,hr_live_draft}.rs`,
  `cmd/fx_layer_cmds.rs`, `cmd/fx_layer_cmds/{hr_effect_shown,hr_shown,hr_below_memo}.rs`,
  `cmd/fx_layer_cmds/hr_background_tests.rs`; ui-egui `app/frame.rs` (two `next_poll` calls).
- On sync: keep the second `next_poll` call right after `jobs_ui::keep_polling` in `frame.rs`.

### Adjustment Layers never freeze the app (since 2026-12-27)
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)
- What: switching an Adjustment Layer, its effects or a layer below it off and on answers at once;
  the picture follows a moment later, and at once when that state was shown a little while ago.
  Every effect that isn't quick renders in the background, the first time too. After Undo the
  layer shows the right picture (it could keep an older one, which hid content pasted below it).
  When an effect can't be rendered (too little memory, say) the layers below show without it, the
  app says so once and tries again by itself; it used to keep the old picture for good. Distort
  effects and other effects with a place on the image stay put when something below is hidden. A
  soft mask on an Adjustment Layer counts once (it counted twice, so soft edges came out too thin).
  Clipped ones and ones with a blend mode draw on the graphics card (they sent the whole canvas to
  the slow compositor).
- Why: Magnus (2026-12-27, "de tar mye slag nå, og crasher nesten hvis man skrur de av og på",
  then "Ja, rett alt" to the plan). 24 MP, three stacked, 4 cores: hiding the bottom one froze the
  window for 5.4 s, now 0.1 s; showing it again is instant.
- How: one worker per document renders bottom to top on its own copy (`cmd/hr_live_job.rs`), stops
  what a newer edit made useless, and retries a failure after 0.5, 3 and 10 s. Which render a layer
  shows is known by its tiles, not by a note of the last one (`fx_layer_cmds/hr_effect_shown.rs`),
  which also remembers the last few renders within a cap. A cache with no tiles means "not
  rendered": the compositor then shows the picture below unchanged (`hr_effect_layer::pointwise`).
  Commands that bake the picture (Flatten, Merge, Copy Merged…) wait for the renders
  (`hr_live_async::finish`).
- Files: engine `cmd/hr_live_job.rs` (new), `cmd/fx_layer_cmds/hr_effect_shown.rs` (new),
  `cmd/fx_layer_cmds/hr_background_tests.rs` (new, guards), `cmd/fx_layer_cmds.rs`,
  `cmd/fx_layer_cmds/{hr_live,hr_shown,hr_below_memo,hr_look_group,hr_adjust_layers}.rs`,
  `cmd/{hr_live_async,hr_live_draft,hr_flare_follow,brush_cmds}.rs`, `cmd/smart_cmds.rs`,
  `cmd/smart_cmds/{rendering,hr_budget}.rs`, `jobs.rs`; doc `hr_effect_layer.rs`; compose
  `hr_effect_layer.rs`, `content.rs`; gpu `plan/planner.rs` (`content_pass`, `atop_any`,
  `hr_effect_layer`), `compose.wgsl` (`fs_lerp` mode and `F_GATE`), `tests/it/parity.rs`.
- On sync: keep the mask guard in compose `render_content` and gpu `content_pass`, and the
  `fs_lerp` lines. If upstream adds a command that bakes the shown picture into pixels, add its id
  to `hr_live_async::bakes`.

### Menus in the app icon (since 2026-12-27)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: File … Help are no longer in the title bar. A click on the app icon opens them in a column
  below it; the row the pointer is on opens its menu beside it (Effects and Help with their search),
  a second click on the icon, a click elsewhere or Escape closes it. Alt+letter and F10 open the
  column too; there ↑ ↓ move, → or Enter opens, ← goes back from a menu to the column. The pointer
  can cut across the rows to the open menu. The title bar reads: icon, Pixel / Vector, the tool
  options, the layout tabs, the window buttons. With the macOS menu bar the icon is only the mark;
  with the system title bar it now shows, since it is the menu.
- Why: Magnus wants the bar like his Create app's and the room for the tool options.
- Files: `crates/ui-egui/src/menus/hr_app_menu.rs` (new: icon, column, hover, closing),
  `menus/bar.rs` (`menus` draws either upstream's bar, `menu_bar`, which tests use, or the column,
  `app_menu`; one `popup` closure hangs a menu from either), `menus/menu_nav.rs` (`Nav::column`,
  `back`, `close`), `menus/menu_keys.rs` (arrow keys in the column), `panels/title_bar.rs`,
  `panels/hr_focus_mode.rs` (an open column keeps the revealed bar).
- On sync: take upstream's changes to a menu's contents into the `popup` closure in `bar.rs`; keep
  the title bar calling `app_menu`.

### Layout tabs (since 2026-12-27)
- Area: [docs/fork/panels.md](docs/fork/panels.md)
- What: the layouts stand side by side at the far end of the title bar, one click each (it replaces
  the layout switcher and its menu with pictures). As in Magnus's Create app: the current one is
  accent on an accent tint; drag a tab sideways to reorder; double-click to rename it in place;
  right-click for Save Changes to "name", Revert to Saved, Save as New Layout… (makes "name copy" and
  asks for its name in place), Rename…, Delete… (Default: Reset to Default, Save as New Layout…). A
  layout whose panels moved keeps them unsaved when another is picked, and gets them back on return,
  also after a restart. Tabs that don't fit go into a » menu; beside the tool options they take at
  most 45 % of the bar.
- Differs from Create: Delete… asks first (a deleted layout can't be brought back).
- 2026-12-29: going from an upstream preset (Painting, run by command) to Default shows Default's own
  panels; the preset's used to be kept as unsaved changes to Default.
- Why: Magnus wants to reach another layout in one click.
- Files: `crates/ui-egui/src/panels/hr_layout_tabs.rs` (new, look and gestures), `menus/hr_layouts.rs`
  (new: order, switching, unsaved panels), `menus/workspace_ui.rs` (`panels_value`, `apply_value`
  split out; its commands tell `hr_layouts`), `menus/invoke.rs` (Default, Reset to Default),
  `state.rs` (`Panels::hr_layout_order`, `hr_layout_live`), `panels/hr_focus_mode.rs` (`Live` keeps
  them out of saved layouts), `panels/title_bar.rs`. `panels/hr_layout_switcher.rs` is gone.
- On sync: keep our end of the title bar. Every way to another layout goes through
  `hr_layouts::switch`.

### Update button in the toolbar (since 2026-12-27)
- Area: [docs/fork/updater.md](docs/fork/updater.md)
- What: the round update button stands at the very bottom of the toolbar and keeps its place when the
  tools above it scroll. Updates (and Update history beside it) opens next to the toolbar, growing
  upwards, on whichever side the toolbar is. While no toolbar shows (Focus Mode, toolbar hidden, the
  Home screen) the button is in the title bar beside the window buttons.
- Why: Magnus wants the title bar for tools and layouts.
- Files: `crates/ui-egui/src/hr_update/ui.rs` (`button_in_toolbar`, `button_in_title_bar`,
  `toolbar_room`, `Place`), `hr_update/history_ui.rs`, `panels/toolbar.rs` (footer),
  `panels/title_bar.rs`.
- On sync: keep the footer under the toolbar's scroll area.

### No animation (since 2026-12-27)
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)
- What: Imagine is a photo and vector editor only. The Animation side of the title bar switch is gone
  (Pixel | Vector), and with it our timeline, keyframes and coloured value fields, Auto Key, easing
  panel, Draw per Frame, Mask per Frame, onion skin, Animate on Film Grain / Glitch / VHS / Text Art /
  Fractal Noise, video files (open, stream, export) and the ffmpeg download. The original's own
  Timeline, Video Layers, Rasterize Video, Render Video, Video Frames to Layers, Purge Video Cache and
  Motion workspace have no menu place, shortcut row or Search row (`hr_removed.rs`), and a saved
  layout can't open the Timeline (one line in `app/frame.rs`).
- Files made earlier open as still pictures of the frame they were saved on
  (`crates/doc/src/hr_still.rs`, called by the engine when a file opens): a layer drawn per frame
  becomes a group with every drawing in it as a layer (only the shown one visible), the masks of
  other frames become channels, a video layer becomes a pixel layer (frames painted on
  it: hidden layers beside it), keyframes are dropped.
- Why: Magnus, 2026-12-27: this should not be an animation app after all.
- Replaces the entries Animation mode (2026-12-07) and Keyframes for every Effect (2026-12-15);
  their code is in the history before this change.
- On sync: the original's `timeline_cmds.rs`, `video_cmds.rs`, `timeline_ui.rs`, `doc/src/video.rs` are
  kept as they are, so they merge cleanly; a new video or timeline menu item goes in
  `hr_removed::command` (a test finds it).

### Extrude (since 2026-12-26)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md) (vector sides:
  [docs/fork/vector-effects.md](docs/fork/vector-effects.md))
- What: a live effect in Effects › Layer Styles, after Stroke, that puts sides behind flat text,
  shapes and cut-outs (from the alpha) so they look solid; the front stays as it is and text stays
  editable. **Type** Straight (Angle, Depth) or Vanishing Point (the point, Depth in % of the way,
  Lock to Image keeps the point still when the layer moves). **Side Color** From Front (the front's
  edge colour, Darken), Color or Gradient; **Fade** makes the back transparent (a long shadow).
  The light follows Global Light or has its own angle; Shading 0 = flat sides. Arrow tip, point and
  depth are dragged on the image. Effects above it in the list
  include the depth (Drop Shadow, Stroke); those below get depth themselves.
- On a Vector layer the sides are real vector shapes, all behind all fronts, sharp at any zoom, when
  the colours are solid, nothing is see-through, there is no Fade and the layer has at most 40
  shapes; otherwise, and on one shape inside a Vector layer, they are pixels. Text and shapes on
  other layers are computed from the alpha again in the sharp zoomed-in view. PSD gets pixels.
- The original's Extrude filter (blocks and pyramids, `filter.stylize.extrude`) is gone from the
  menu and Search; its command stays, so old files and actions render the same.
- 2026-12-27: with several artboards, the vanishing point (and every other point an effect places on
  the image: flares, blur pins, centres) stays put when its layer joins another board; it used to
  jump by the distance between the boards (`cmd/hr_flare_follow.rs` `rehome`, test in
  `tests/hr_artboard_membership.rs`). A Vector layer's own box leaves the sides out there.
- Why: Magnus asked for a way to fake 3D on text, shapes and cut-outs (grill 2026-12-26: flat
  front, no turning in 3D, no rounded edges; the old filter out of the menu and Search).
- Files: `crates/algo/src/hr_looks/extrude.rs` (new; `Look::Extrude` in `hr_looks/mod.rs`),
  `crates/engine/src/hr_extrude_cmds.rs` (new: command, params, Global Light, first size, handles'
  start), `crates/engine/src/cmd/hr_vector_extrude.rs` (new: vector sides) with hooks in
  `cmd/hr_vector_native.rs`, `hr_vector_fx_regen.rs`, `hr_vector_fx_cmds.rs`; `crates/doc/src/lib.rs`
  (`EXTRUDE_STAGE`), `hr_fill.rs`; engine `filters_ext.rs`, `filters/validation.rs`,
  `hr_looks_cmds.rs`, `cmd/hr_fx_centre.rs`, `cmd/hr_flare_follow.rs`, `cmd/hr_live_async.rs`,
  `cmd/smart_cmds/rendering.rs` (the stage key holds the light), `hr_sharp_fx.rs`,
  `hr_sharp_view.rs`; ui-egui `panels/hr_extrude_ui.rs` (new: form and handles), hooks in
  `panels/hr_fx_handles.rs`, `panels/hr_fx_props.rs`, `panels/hr_noise_ui.rs` (its gradient editor),
  `dialogs/filter_dialog.rs`, `menus/hr_effects_layout.rs`, `menus/items.rs`, `hr_labels.rs`.
- On sync: nothing upstream owns changes behaviour. If upstream changes its Extrude filter, take it:
  ours has its own command id. In `run_filter` and `filter_dialog::body` keep the marked lines.

### Fixes from the full app test (since 2026-12-25)

The whole app was tested on 2026-12-24 (report "Testrapport og plan for hele Imagine"); Magnus
approved fixing all of it. Each line: what changed, why, where, and what to do on a sync.

- **A newly added effect is the one selected in Layers.** The row picked before stayed selected,
  so Delete took the wrong effect. Every way of adding one ends in hr_fx_props::reveal_added.
  Files: `crates/ui-egui/src/panels/hr_fx_props.rs`,
  `crates/ui-egui/src/panels/hr_fx_quick_add.rs`, `crates/ui-egui/src/panels/hr_fx_select.rs`,
  `crates/ui-egui/src/dialogs/layer_style.rs`, `crates/ui-egui/src/panels/hr_vector_fx_ui.rs`.
- **PSD files look right in Photoshop, also with Adjustment Layers and effects in any order.**
  Seven effects on an Adjustment Layer vanished in a PSD and effects in another order than
  Photoshop's fixed one looked wrong. They are written as Photoshop layers where it has them, else
  baked to pixels with a notice. Files: `crates/engine/src/cmd/fx_layer_cmds/hr_psd_split.rs`,
  `crates/engine/src/cmd/fx_layer_cmds/hr_free_order.rs`,
  `crates/engine/src/cmd/fx_layer_cmds/hr_psd_bake.rs`, `crates/engine/src/cmd/fx_layer_cmds.rs`,
  `crates/io/src/psd_export.rs`, `crates/io/src/psd_export/document.rs`.
- **SVG and AI export keeps text, images, the background and effects.** Only shapes were written,
  without a word. What a format can't hold is named in the notice. Files:
  `crates/io/src/hr_vector_export.rs`, `crates/engine/src/hr_smart_unpack.rs`,
  `crates/ui-egui/src/hr_vector_export_ui.rs`, `crates/engine/src/cmd/file_cmds/save.rs`,
  `crates/engine/src/cmd/file_cmds.rs`.
- **Imagine warns before a save that would lose effects.** OpenRaster dropped them silently. One card (hr_save_loss_prompt) asks first and offers Save as Imagine.
  Files: `crates/io/src/ora.rs`,
  `crates/engine/src/cmd/file_cmds/paths.rs`, `crates/engine/src/cmd/file_cmds/tests.rs`,
  `crates/ui-egui/src/dialogs/hr_save_loss_prompt.rs`, `crates/ui-egui/src/dialogs.rs`,
  `crates/ui-egui/src/dialogs/hr_card_prompt.rs`, `crates/ui-egui/src/app/files.rs`.
- **Generative Expand puts everything back when it fails, and is one undo step.** The canvas
  stayed grown and empty. The canvas grows in the same step as the fill, when there is one. Files:
  `crates/engine/src/cmd/hr_genfill_cmds.rs`.
- **Very large new documents open without freezing.** The first draw of an empty document grew
  with its area. Even areas are reduced as one colour (compose uniform). Files:
  `crates/compose/src/uniform.rs`, `crates/compose/src/tests.rs`.
- **Imagine always starts, also with damaged settings or after a failed swap.** The launcher
  starts the build that is there and falls back to the one before. Files:
  `apps/photocraft-hr/src/main.rs`, `crates/ui-egui/src/hr_update/mod.rs`.
- **Convert to Vector keeps letters inside letters, such as Ø, © and ®, and underlines.** Contours
  are nested by containment instead of winding alone, and underline and strikethrough become
  shapes. Files: `crates/text/src/render.rs`, `crates/engine/src/cmd/type_extra_cmds.rs`,
  `crates/engine/src/cmd/type_extra_cmds/tests.rs`, `crates/engine/src/cmd/hr_text_look.rs`,
  `crates/engine/src/cmd/color_cmds.rs`, `crates/format/tests/it/common/mod.rs`.
- **32 Bits/Channel no longer makes the image darker.** The values are converted to linear light
  with the profile (cms hr_linear), as Photoshop does, and back. Files:
  `crates/cms/src/hr_linear.rs`, `crates/cms/src/lib.rs`, `crates/engine/src/cmd/image_cmds.rs`,
  `crates/engine/src/cmd/image_cmds/tests.rs`, `crates/engine/src/cmd/smart_cmds/source.rs`,
  `crates/engine/src/cmd/smart_cmds/rendering.rs`,
  `crates/engine/src/cmd/smart_cmds/hr_sharp_contents.rs`,
  `crates/engine/src/cmd/smart_cmds/tests/source_flatten.rs`,
  `crates/engine/src/cmd/smart_cmds/tests/svg_profile.rs`, `crates/engine/tests/it/smart_psd.rs`.
- **Crop, Canvas Size and Reveal All always change the artboard with the image.** A crop with a
  selection came back on reopening, a smaller canvas exported at the old size, and Reveal All did
  nothing for content outside the board. Files:
  `crates/engine/src/cmd/artboard_cmds/hr_board_ops.rs`,
  `crates/engine/tests/hr_artboard_membership.rs`.
- **Rotate and Flip turn all selected layers as one, and shapes and text no longer creep.** Each
  turn used a box rounded to pixels; the exact box is used now (hr_exact_box), and 90/180 and Flip
  take every selected layer. Files: `crates/engine/src/cmd/transform_cmds/hr_exact_box.rs`,
  `crates/engine/src/cmd/transform_cmds.rs`, `crates/engine/src/cmd/extra_cmds.rs`,
  `crates/ui-egui/src/tools/transform_tool/begin.rs`,
  `crates/engine/src/cmd/transform_cmds/multi_tests.rs`.
- **Remove says why when Cloud AI fails.** It switched to Native without a word. Files:
  `crates/algo/src/remove_ai.rs`, `crates/engine/src/cmd/retouch_cmds/remove.rs`.
- **Every panel in the Window menu opens right away.** Align, Artboards, Image Trace, Pathfinder,
  Stroke and Transform did nothing until a panel had been moved. Properties also grows with a tall
  window now. Files: `crates/ui-egui/src/panels/panel_docking.rs`,
  `crates/ui-egui/src/menus/tests.rs`, `crates/ui-egui/src/dock.rs`,
  `crates/ui-egui/src/dock/tests.rs`.
- **Image Trace › Flat Logo keeps rings between shapes of the same colour.** A white ring between
  two red circles vanished. Files: `crates/engine/src/cmd/hr_trace_cmds.rs`.
- **Glow, Light Leak, Bokeh, Dust and Lens Flare run on the graphics card.** The shader compiler
  on Windows refused loops that write to arrays, so all five fell back to the processor. The loops
  are written out, and one failing effect no longer stops the rest. Files:
  `crates/gpu/src/hr_light_fx.wgsl`, `crates/gpu/src/hr_light_fx.rs`,
  `crates/gpu/tests/it/hr_light_fx.rs`.
- **Retouching works on vectors, on a new layer above, in one undo step.** Patch and Content-Aware
  Move did nothing on a Vector layer, Sample All Layers stayed on afterwards, and painting on text
  or vectors took two undos. Files: `crates/ui-egui/src/tools/hr_vector_paint.rs`,
  `crates/ui-egui/src/app/frame.rs`, `crates/ui-egui/src/tools/retouch_ui.rs`.
- **The Smooth tool rounds corners.** It left corner points alone. Files:
  `crates/engine/src/cmd/hr_vector_tools_cmds.rs`,
  `crates/engine/src/cmd/hr_vector_tools_tests.rs`.
- **Drawing an open line keeps the fill for your next shapes.** An open Pen path turned Fill off
  for everything after it. Files: `crates/ui-egui/src/tools/hr_shape_paint.rs`,
  `crates/ui-egui/src/tools/hr_color_sides.rs`.
- **Flame and Tree move with their layer, and Wave no longer brings in the far side.** They were
  placed by the canvas, and Wave wrapped around by default. Files: `crates/algo/src/render2.rs`,
  `crates/engine/src/cmd/render_cmds.rs`, `crates/engine/src/cmd/hr_flare_follow.rs`,
  `crates/engine/src/filters.rs`, `crates/engine/src/cmd/atn_cmds/steps_distort.rs`,
  `crates/engine/src/cmd/atn_cmds/tests.rs`, `crates/io/src/smart_map/export.rs`.
- **New layers go above a Vector layer, not inside it.** With a shape selected a new pixel or text
  layer landed among the shapes. Files: `crates/engine/src/layer_place.rs`,
  `crates/engine/src/layer_place_tests.rs`.
- **Menu items that can't run are greyed out.** About twenty could be clicked and gave a technical
  error (Merge Down, Rasterize Shape, Crop without a selection, Convert to Layers on an Adjustment
  Layer…). Files: `crates/ui-egui/src/menus/enable_rules.rs`, `crates/engine/src/cmd/ops.rs`,
  `crates/engine/src/cmd/smart_cmds.rs`.
- **Search finds Remove Background, Opacity, brush size, New Snapshot and many more.** Commands
  without a menu place were left out. hr_search/no_menu.rs lists them or says why not, and a test
  stops new gaps. The usual feature comes first: Flip Horizontal, Duplicate, Mask, Resize. Files:
  `crates/ui-egui/src/hr_search`, `crates/ui-egui/src/hr_search.rs`,
  `crates/engine/src/shell_commands.rs`, `crates/ui-egui/src/hr_labels.rs`,
  `crates/ui-egui/src/dialogs/hr_palette.rs`, `GLOSSARY.md`.
- **Equalize, Replace Color and Match Color work on every kind of layer.** They worked on pixel
  layers only. Match Color and Shadows/Highlights are faster too. Files:
  `crates/engine/src/cmd/adjust_cmds.rs`, `crates/engine/src/cmd/adjust_cmds/tests.rs`,
  `crates/ui-egui/src/dialogs/equalize_ui.rs`,
  `crates/engine/src/cmd/fx_layer_cmds/hr_everywhere_tests.rs`.
- **PDF export keeps vectors sharp and text selectable.** The whole page was one picture. Shapes
  and text are written as such, with a picture only for what PDF can't hold (pdf/hr_pages.rs).
  Files: `crates/io/src/pdf/hr_pages.rs`, `crates/io/src/pdf.rs`, `crates/io/src/pdf/tests.rs`,
  `crates/io/src/lib.rs`.
- **Imagine opens JPEG XL files.** They could be saved but not opened. Files: `crates/codecs`,
  `apps/photocraft/src/services.rs`.
- **The selected layers are remembered in the file.** A reopened or recovered file starts with the
  layers that were selected when it was saved. Files: `crates/doc/src/lib.rs`, `crates/format`,
  `crates/engine/src/cmd/layer_multi_cmds/damage.rs`, `crates/ui-egui/src/prefs/prefs_ui/save.rs`,
  `crates/doc/src/hr_variants.rs`.
- **Generative Fill's variants are saved in the file.** They were gone after a restart. Files:
  `crates/engine/src/cmd/hr_genfill_more.rs`, `crates/ui-egui/src/hr_genfill_ui.rs`.
- **Select and Mask opens without a selection, and its two dead buttons are gone.** Refine Hair
  and Object Aware were always grey. Files: `crates/engine/src/cmd/smartselect_cmds.rs`,
  `crates/engine/src/cmd/smartselect_cmds/tests.rs`,
  `crates/ui-egui/src/dialogs/select_mask_ui.rs`,
  `crates/ui-egui/src/dialogs/select_mask_ui/tests.rs`, `crates/ui-egui/src/menus/state.rs`.
- **The Transform panel shows an artboard's position and size.** It was empty for an artboard.
  Files: `crates/ui-egui/src/panels/hr_transform_panel.rs`.
- **AI models give their memory back after two minutes, so effects stay fast.** They held up to 12
  GB until the app closed. Files: `crates/ml`.
- **Content-Aware Scale enlarges large images in seconds.** Enlarging found every seam at full
  height; it uses the averaged rows shrinking already used. Files: `crates/algo/src/seam.rs`,
  `crates/algo/src/seam/tests.rs`, `crates/algo/examples/bench_seam_cas.rs`.
- **Shadows/Highlights, Oil Paint, Median and Color Halftone are faster.** Work is spread over all
  cores and skipped where nothing changes. Files: `crates/algo/src/tone.rs`,
  `crates/algo/src/tone`, `crates/algo/src/noise.rs`, `crates/algo/src/pixelate.rs`,
  `crates/algo/src/oil.rs`.
- **Rotating, flipping and resizing the image is faster.** Turned pixels are copied tile by tile,
  and resized rows written, on all cores. Files: `crates/algo/src/resample.rs`,
  `crates/engine/src/pixels.rs`, `crates/engine/src/pixels`.
- **Messages are short and plain, and an error shows once.** Saving a PNG warned every time,
  locked layers had four wordings and an error could open twice (hr_messages.rs). Files:
  `crates/ui-egui/src/hr_messages.rs`, `crates/ui-egui/src/canvas/canvas_overlay.rs`,
  `crates/ui-egui/src/notices.rs`, `crates/ui-egui/src/state.rs`, `crates/ui-egui/src/jobs_ui.rs`,
  `COMPONENTS.md`.
- **The Slice, Count and Measurement tools are gone.** Made for old web pages and research.
  hr_removed.rs is the one list; the engine keeps the commands so old files and actions work. The
  Ruler tool stays. Files: `crates/ui-egui/src/hr_removed.rs`,
  `crates/ui-egui/src/panels/toolbar.rs`, `crates/ui-egui/src/panels/hr_vector_toolbar.rs`,
  `crates/ui-egui/src/input/tool_shortcuts.rs`, `crates/ui-egui/src/tools/analysis_ui.rs`,
  `crates/ui-egui/src/tools/slice_ui.rs`, `crates/ui-egui/src/menus.rs`,
  `crates/ui-egui/src/menus/hr_adjust_menu.rs`, `crates/ui-egui/src/menus/items.rs`,
  `crates/ui-egui/src/menus/workspace_ui.rs`, `crates/ui-egui/src/menu_catalog.rs`,
  `crates/ui-egui/src/preferences_submenu_tests.rs`,
  `crates/ui-egui/src/prefs/prefs_ui/shortcuts.rs`, `crates/ui-egui/src/lib.rs`,
  `crates/engine/src/prefs/cmds.rs`.
- **Settings that did nothing are gone, and there is one Show Tooltips.** Eight settings nothing
  read. Unsaved work is also backed up every 3 minutes instead of 10. Files:
  `crates/engine/src/prefs.rs`, `crates/engine/src/prefs`,
  `crates/ui-egui/src/prefs/prefs_ui/appearance.rs`, `crates/ui-egui/src/prefs/prefs_ui/tests.rs`.
- **Layer › Vector Mask has one Current Path item.** Vector Mask from Current Path did the same
  thing. Files: `crates/engine/src/cmd/vector_cmds.rs`,
  `crates/engine/src/cmd/vector_cmds/shape.rs`, `crates/ui-egui/src/menus/invoke.rs`.
- **Dialog fields come in a logical order.** New Artboard, Fit Image, Apply Image and more listed
  them alphabetically. Files: `crates/ui-egui/src/menus/view_cmds/dialogs.rs`.
- **The text bar and the Character fields fit, and a new text stroke is visible.** What the
  floating bar shows (font, size, alignment, colour, warp, Character) is not repeated in the bar
  at the top. A new stroke takes the foreground colour, not white. Files:
  `crates/ui-egui/src/tools/type_tool`, `crates/ui-egui/src/tools/hr_context_bar.rs`,
  `crates/ui-egui/src/widgets/task_bar.rs`, `crates/ui-egui/src/tools/type_box_preview.rs`.
- **New Document's fields line up, and the window can't get too small for its panels.** Right
  edges differed by up to 36 points. Files: `crates/ui-egui/src/dialogs/new_doc_ui.rs`,
  `crates/ui-egui/src/panels/titlebar.rs`.
- **Settings use proper names such as sRGB and Don't Enlarge, and every effect is called Effect.**
  Names came straight from the code (hr_field_names.rs). Files:
  `crates/ui-egui/src/hr_field_names.rs`, `crates/ui-egui/src/prefs/prefs_ui/fields.rs`,
  `crates/ui-egui/src/dialogs/filter_dialog.rs`, `crates/ui-egui/src/panels/history.rs`.
- **Help texts and developer numbers are gone from panels and dialogs.** Magnus's rule of
  2026-12-19: no help texts in the app. Files: `crates/ui-egui/src`.
- **A PSD with Color to Alpha on an Adjustment Layer opens with its picture again.** Export hides
  the layers that a baked Adjustment Layer replaces. They now carry their own mark (PHOTOLYH), so
  Imagine shows them again when it opens the file; other apps still see the baked result. Before,
  the document opened empty. Files: crates/io/src/hr_psd_layers.rs, crates/io/src/lib.rs,
  fx_layer_cmds/hr_psd_bake.rs, test in hr_psd_split.rs. Files: `crates/io/src/hr_psd_layers.rs`,
  `crates/io/src/lib.rs`, `crates/engine/src/cmd/fx_layer_cmds/hr_psd_bake.rs`,
  `crates/engine/src/cmd/fx_layer_cmds/hr_psd_split.rs`.
- **Rim Light and Volumetric Light on an Adjustment Layer no longer freeze the window.** The first
  render, which runs the AI subject model, always goes to the background, also for effects added
  after it on the same Adjustment Layer. Files: smart_cmds/rendering.rs, hr_sharp_fx.rs,
  hr_live_async.rs (with test). Files: `crates/engine/src/cmd/smart_cmds/rendering.rs`,
  `crates/engine/src/hr_sharp_fx.rs`, `crates/engine/src/cmd/hr_live_async.rs`.
- **Nothing to notice: the test for Solid Color layers matches how they are drawn now.** The
  nightly run failed on a compose test that still expected Solid Color layers to be composited
  pixel by pixel. Since the very-large-documents change they take the one-colour shortcut. The old
  test now uses a gradient, and a new one compares the shortcut with the full composite
  (see-through, Multiply, masked, clipped, in an artboard, outside the canvas). Files:
  crates/compose/src/tests.rs. Files: `crates/compose/src/tests.rs`.
<!-- full-test-end -->

Each entry also belongs to a feature area documented in [`docs/fork/`](docs/fork/README.md)
(files, hook points, how to remove it); read the area doc before syncing or changing it.

Everything Magnus has that the original does not, so a sync can tell **his choices** from
**upstream's defaults**. Whoever adds or changes a local feature adds or updates its entry here in
the same commit. Format:

```
### <short name> (since <date>)
- What: what it does, in a sentence or two.
- Why: what Magnus wants from it (the intent to protect).
- Files: paths, and "// fork:" lines.
- On sync: what to do when upstream changes this area.
```

### Text Weight and Stroke (since 2026-12-23)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: Properties › Character has a Weight slider and number (100–900) right under Style for
  every font, starting at the font's own weight. A font with a Weight axis uses the axis and its
  own limits, as upstream does; any other font gets its letter shapes made thinner or thicker.
  Letters move apart (or closer) so the gaps between them stay, hairlines and counters never
  close, and the capital height stays. It works on the selected letters, else the whole layer,
  and Convert to Vector keeps it. Picking another font or style starts at that font's own weight.
- What (Faux Bold): the Faux Bold button, its right-click rows, its Character Styles row and
  Ctrl+Shift+B are gone; Weight does it. Files and PSDs that have it look as before (`faux_bold`
  and the engine's `fauxBold` stay); setting Weight on such text replaces it.
- What (Stroke): under Weight, a Stroke width (0 = none). With a stroke come its colour, Position
  (Outside, Center, Inside) and Corners (Round, Miter, Bevel); Outside and Round from the start.
  Width and colour belong to the selected letters, position and corners to the layer. An
  Outside stroke lies behind every letter, so it never covers a neighbour; Center and Inside lie
  on the letters. A new stroke
  takes the Stroke chip's colour, as on shapes. The Stroke effect is unchanged, beside it.
- What (elsewhere): Convert to Vector keeps weight and stroke; text with several colours or
  strokes becomes one Vector layer with a shape per look. PDF draws such text from its pixels.
  PSD writes the stroke in the type engine's own keys (width and colour; it has none for position
  and corners) and a clearly heavier Weight as Faux Bold; the saved pixels are exact.
- Why: Magnus wants to change the thickness of any text easily, not only of variable fonts, and
  outlines on live text as in his Create prototype.
- Files: `crates/text/src/hr_weight.rs` (own: the shapes and the advance),
  `crates/engine/src/cmd/hr_text_look.rs` (own: the command keys),
  `crates/ui-egui/src/tools/type_tool/hr_text_look_ui.rs` (own: the panel rows), `CharStyle::thickness`
  in `crates/doc/src/text.rs`, hooks tagged `fork(guides-fields-text)` in `crates/text/src/render.rs`
  (`weighted`, `has_weighted`, used by the raster and the outlines), `layout/style.rs`
  (`letter_spacing`), `cmd/type_cmds.rs`, `type_tool/fonts.rs` (`slider_row`) and `defaults.rs`.
  Stroke: `crates/text/src/render/hr_stroke.rs` (own: the drawing), `CharStyle::stroke_width_pt`,
  `stroke_color`, `TextLayer::stroke` (`TextStroke`), hooks in `render.rs`, `layout.rs`,
  `psd/build.rs`, `psd/import.rs`, `io/src/pdf/text.rs`, `format` manifest and convert,
  `cmd/type_extra_cmds.rs` (`text_shapes`), `cmd/color_cmds.rs`, `type_tool/panel.rs`.
- On sync: keep every outline going through `weighted`; if upstream adds its own synthetic
  weight, keep one of the two, with Magnus's rules above. The same if it adds a text stroke; map
  the saved `stroke_width_pt`, `stroke_color` and `TextLayer::stroke` onto it.

### Eraser shares the Brush's brush (since 2026-12-19)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: the Eraser paints with the same brush as the Brush tool: tip, size, hardness, spacing,
  opacity, flow, pressure, smoothing and dynamics. A change made with either tool (options bar,
  brush popup, drags, a preset, Reset Tool) shows up in the other. The Eraser's Mode (Brush,
  Pencil, Block) stays its own; other painting tools keep their own brushes as upstream does.
- Why: Magnus doesn't want the Eraser to end up with a different brush than the one he paints
  with. Upstream (Photoshop, #6212) keeps one brush per tool.
- Files: `crates/ui-egui/src/tools/hr_shared_eraser_brush.rs` (own: `slot`, `owns_brush`,
  tests), hooks tagged `fork(brushes)` in `canvas/paint_mouse.rs` (`sync_tool_brush` uses
  `slot`), `tool_memory.rs` (`restore_brushes`: owner mapped, an old Eraser brush dropped),
  `tools/tool_reset.rs` (`reset_all` gives the Eraser no brush), `tools.rs` (module line).
- On sync: keep the `slot` call first in `sync_tool_brush`. Upstream tests that use the Eraser
  as "another tool" still run with upstream's behaviour (`ON_IN_TESTS` is off for them).

### Grid overlays (since 2026-12-18)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: an arrow beside Properties › Rulers & Grids › Grid opens the Grid popout: grid mode
  (Spacing / Divided N × M / Off), composition guides (several at once, the Crop tool's list plus
  Center Cross and Corner Diagonals), an aspect-ratio frame with the outside dimmed, Action/Title
  safe zones (Classic 90/80, EBU R 95, Custom), social media zones for 9:16 (TikTok, Reels,
  Shorts; approximate, adjustable), a template image kept in the file, one colour per group,
  line opacity, dashed. Grid (Ctrl+') shows or hides all of it. Saved per document
  (`Document::hr_overlays`, manifest `hrOverlays` + blob), outside history: no undo step, no
  unsaved mark, undo keeps the current overlays. Never in exports. Each guide/safe zone is a
  `view.overlay.*` command (Search); `view.overlays.set/frame/social/image` for the rest.
- Why: Magnus (2026-12-18, research + grill): the overlays video people, designers and
  photographers like, in one place; Photoshop only shows thirds while cropping.
- Files: own `doc/src/hr_overlays.rs`, `engine/src/cmd/hr_overlay_cmds.rs`,
  `ui-egui/src/canvas/hr_overlays.rs`, `ui-egui/src/panels/hr_overlays_popout.rs`, two icons;
  `fork(guides-fields-text)` lines in `doc/src/lib.rs`, `format/src/{manifest,convert}.rs`,
  `engine/src/{cmd.rs,lib.rs,session.rs,session/history.rs}`, `cmd/hr_registry.rs`,
  `cmd/{history_options_cmds,history_select_cmds}.rs`, `cmd/layer_multi_cmds/damage.rs`,
  `ui-egui/src/{canvas.rs,canvas/rulers.rs,panels.rs,panels/doc_props_ui.rs,tools/crop_overlay.rs,icon_data.rs,hr_search.rs,hr_labels.rs}`.
- On sync: a new upstream `Document` field must be added next to `hr_overlays` in the exhaustive
  destructures (`damage.rs`); if upstream reshapes undo/redo or the history jump, keep the
  `carry_overlays` call wherever a history state replaces the document; keep the `draw_grid`
  block (per board) and the arrow after the Grid button.

### Sharp type and shapes in scaled-up Smart Objects (since 2026-12-18)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: a Smart Object scaled above 100 % whose contents hold type, shapes or vector masks (or a
  nested Smart Object without filters) renders its contents at the placement's size, as Image
  Size does: vectors drawn again sharp, pixel layers resampled (Bicubic), then placed with the
  transform divided by that factor (the SVG path already did this). Effects are not run again:
  a vector layer whose Effects are only Drop Shadow / Outer Glow / outside Stroke (no masks) gets
  them as layer styles drawn around the sharp type; other Effects lists, Adjustment Layers that
  aren't plain colour changes and nested Smart Objects with filters show their finished picture,
  magnified. Cap 64 MP for the scaled contents; scale-down unchanged; warp and Stack Mode keep
  the old path. While dragging the transform the preview is the stretched picture as before; the
  sharp render comes on commit. Cached in RAM per size (source cache).
- Why: Magnus (2026-12-18, grill): Smart Objects act as one flat picture, but type and shapes
  inside must not go soft when scaled up; speed over re-running effects.
- Files: `crates/engine/src/cmd/smart_cmds/hr_sharp_contents.rs` (new), `smart_cmds.rs` (mod
  line), `smart_cmds/rendering.rs` (`place`: one `fork(smart-objects-io)` block).
- On sync: if upstream changes `place`, keep our block before the 100 % source path.

### Convert to Layers keeps the Effects (since 2026-12-18)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Layer › Smart Objects › Convert to Layers always gives a group named after the Smart
  Object (also for one layer inside), carrying its visibility, opacity, blend mode, layer and
  vector masks and locks. The Smart Object's own Effects (filters, layer effects, each effect's
  mask and the overall Effects mask) move to an Adjustment Layer "<name> Effects" clipped to the
  group, right above it; upstream discarded them. One undo step. Result: `{"layer", "group": true,
  "effectsLayer"}` (upstream's `discardedSmartFilters` is gone).
- Why: Magnus (2026-12-18, grill): unpacking must not lose the look; one rule every time.
- Files: `crates/engine/src/cmd/smart_cmds/unpack.rs` (`unpacked`, `convert_to_layers`; upstream's
  `foldable` removed), `fx_layer_cmds.rs` (`effect_layer` pub(crate)), `smart_cmds.rs` (params
  doc), tests in `smart_cmds/tests.rs` (fold expectations changed to the group),
  `ui-egui/src/hr_labels.rs` (aliases).
- On sync: if upstream changes `unpack.rs`, keep our `unpacked` (always a group + Effects layer).

### Effect caches sized by RAM (since 2026-12-17)
- What: the caches that keep Effects fast (rendered stages, partial re-render memory, the pictures
  under Adjustment Layers) take a share of the computer's RAM instead of fixed sizes: stages 1/16
  (768 MB to 6 GB), partial re-renders 1/8 (3 GB to 12 GB, 16 lists instead of 8), pictures below
  Adjustment Layers 1/32 (400 MB to 3 GB). Never less than before.
- Why: Magnus (2026-12-17, Adjustment Layer fixes): on a big PC several 24 MP layers with long
  Effects lists pushed each other out of the fixed caches and rendered again from nothing.
- Files: `crates/engine/src/cmd/smart_cmds/hr_budget.rs` (new), `smart_cmds.rs` (mod line),
  `smart_cmds/stack_cache.rs` (`BUDGET` const → `hr_budget::stages()`),
  `smart_cmds/hr_incremental.rs` (`BUDGET` → `hr_budget::incremental()`, `LISTS` 16).
- On sync: if upstream changes `stack_cache`'s budget, keep the call to `hr_budget::stages()`.

### Adjustment Layers replace what is below (since 2026-12-17)
- What: an Adjustment Layer now replaces the picture below with its Effects' version of it; its
  opacity and mask mix the two (After Effects). It used to draw its render over the picture below,
  so transparency counted twice (an empty one turned 50 % alpha into 75 %, a blur on a
  transparent document kept the sharp edge). A clipped one sees only its base layer (it used to
  see every layer below). In a Pass Through group it sees below the group; in any other group
  only the group. One whose Effects are all plain colour adjustments (the 16 Photoshop kinds, at
  Normal and full strength, no masks of their own) draws per tile like Photoshop's adjustment
  layers, on the GPU through the LUT passes: nothing to render, 5 of them at 24 MP cost ~11 ms per
  brush dab. Slow ones render in the background with a rough preview while dragging (as live
  Effects). Stacked ones redraw only around an edit: each keeps its own picture of what is below
  (they took each other's), and a re-render keeps the tiles that didn't change. A Global Light
  change re-renders them. 24 MP, test build, Gaussian + Hue/Sat + Curves + Unsharp each: 2 stacked
  1.65 s → ~80 ms per dab, 3 stacked ~110 ms.
- Why: Magnus (2026-12-17, research "Research Adjustment Layer quality and speed", then "Kjør alle
  fixer"): it should work like After Effects and stay fast. His choices: clipped = base only; a
  Pass Through group reaches below; old files convert once colour-only ones are fast.
- Files: doc `hr_effect_layer.rs` (marker, `is_effect_layer`, per-tile resolver registry,
  `acts_as_adjustment`); compose `hr_effect_layer.rs` (replace mix), hooks in `composite.rs`
  (`composite_layer_plain`, `composite_atop_any`, `blend_back_rgb`), guards in `native.rs`,
  `native_lab.rs`, `uniform.rs`, `cmyk.rs`, `cmyk_split.rs`, `extents.rs` (bounds, damage reach
  like an adjustment for colour-only ones), `content.rs`; gpu `plan/planner.rs`
  (`hr_effect_layer`, `atop_any` arm); engine `fx_layer_cmds.rs` (`refresh_all`, `effect_stamp`,
  Global Light in the memo, `stale_effect_layers`), `fx_layer_cmds/hr_below.rs`,
  `hr_pointwise.rs`, `hr_below_memo.rs` (one picture per layer), `hr_live.rs`,
  `hr_effect_layer_tests.rs`, `session/documents.rs` (register), `hr_live_async.rs`,
  `hr_live_draft.rs`, `layer_multi_cmds/moves.rs` (`clip_to_rect` keeps clear tiles).
- On sync: the compose hooks are at the top of two upstream functions; keep them first. If
  upstream changes `clip_to_rect`, keep the `clear_in` check. Area doc: `docs/fork/live-effects.md`.

### Strokes show under Adjustment Layers while painting (since 2026-12-17)
- What: painting on a layer under an Adjustment Layer with a blur or other rendered effect shows
  the stroke through it while you paint (every 4th step, like groups with Effects; a slow one
  shows its rough version). It used to show only when the stroke ended. Colour-only Adjustment
  Layers follow every step already (per tile).
- Why: Magnus (2026-12-17, Adjustment Layer fixes).
- Files: `crates/engine/src/cmd/brush_cmds.rs` (`refresh_effect_layers_above`),
  `fx_layer_cmds.rs` (`refresh_effect_layers_while_painting`, `changed_tiles`).
- On sync: keep the call at the end of `refresh_live_effects`.

### PSD saves bake Adjustment Layers Photoshop can't show (since 2026-12-17)
- What: an Adjustment Layer that isn't all Photoshop adjustments (a blur, a glow, a look…) goes to
  a PSD as a pixel layer with its rendered picture, name, opacity, blend, mask and clipping, so
  Photoshop shows what Imagine shows. It used to be an empty placed layer. Imagine's own layer
  goes along in the `phLy` block, so reopening the PSD in Imagine brings it back live.
- Why: Magnus (2026-12-17, Adjustment Layer fixes): "ferdig bilde (bakt)".
- Files: `crates/engine/src/cmd/fx_layer_cmds/hr_psd_bake.rs` (new), `fx_layer_cmds.rs` (mod
  line), `file_cmds/save.rs` (after `for_psd`), `crates/io/src/lib.rs` (`hr_keep_layer`).
- On sync: nothing upstream has; keep the call after `for_psd` in `save.rs`.

### Effects open live (since 2026-12-17)
- What: choosing an effect (Effects menu, Layers fx menu, Search) puts it on the layer at once with
  the settings its old dialog opened at, selects it, shows its page in Properties and opens its
  small settings window, the same as a double-click later. The old first-time dialog (preview box,
  zoom, OK/Cancel) no longer shows for live effects. Still the old way: a targeted layer mask,
  Effects mask, channel or Quick Mask (the filter then changes those pixels), effects with their
  own big window (Camera Raw, Liquify, Filter Gallery, Adaptive Wide Angle) and non-effect dialogs.
- Why: Magnus 2026-12-17: the first window looked different and had a preview, which is not
  needed when everything is live; always use the one that comes afterwards.
- Files: `crates/ui-egui/src/panels/hr_fx_quick_add.rs` (`intercept` builds the dialog, confirms it
  at once, `poll` picks up the new stage, also after a background render); hooks
  `menus/invoke.rs` (`invoke_unguarded`), `app/frame.rs` (poll), `panels.rs`.
- On sync: upstream changes to `filter_dialog::open` / `adjust_dialog::open` / `dialogs::confirm`
  flow through unchanged; a new upstream filter with its own window: add it to `has_form`'s
  exclusions.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Adjustments cleanup (since 2026-12-19)
- What: from Magnus's test of every adjustment (2026-12-19). Effects › Pixel lists its groups and
  the one Blur alphabetically (Adjustments, Blur, Camera … Stylize), Classic and Plug-ins last.
  Brightness/Contrast has no Use Legacy box (an effect saved with it still renders that way).
  Blending Options' Mode list previews the hovered mode on the image. Two or three choices in an
  effect are segmented buttons (Color Balance's Tone, Selective Color's Method, Photo Filter's
  Filter/Color, every schema form choice of 2–3), on/off a checkbox, more a dropdown; Color Balance
  now fits Properties. Color Lookup shows only the LUT menu, a Load LUT… button (file picker,
  starts in the LUT folder), Interpolation and Dither; upstream's file/data/encoding/format params
  stay for agents and old files (since 2026-12-20 a new choice in the LUT menu drops LUT data kept
  inside the effect, which the engine would read over the menu, and an emptied hidden field leaves
  the settings: `hr_lut_ui::picked`, `drop_if_empty`). Every colour box looks like the toolbar's colour chips (one
  painter). Gradient Map: no Color row and no Add Stop button; a click on the bar adds a stop, a
  double-click on a stop opens its Color Picker, dragging it off removes it; its preset menu saves
  the map's gradient to the shared gradient library ("My Gradients") and deletes library entries.
  Shadows/Highlights, HDR Toning, Match Color, Replace Color and Equalize are live effects added
  like the others (no old dialog first): HDR Toning no longer flattens the image; Match Color keeps
  its source's colour statistics in the effect (`sourceStats`, refreshed when Source changes);
  Replace Color with several samples, a subtraction, localized clusters or Lab bounds, and Equalize
  with a selection, stay pixel edits.
- Why: Magnus wants every effect live, one look and one set of controls everywhere.
- Files: ui `menus/hr_effects_layout.rs` (`LAST`, `ALPHABETICAL_ROWS`, `rank`),
  `widgets/hr_segmented.rs` (new), `widgets/color.rs` (`paint_well`, `paint_well_frame`,
  `picker_for`), `dialogs/hr_lut_ui.rs` (new), `dialogs/adjust_editors/{basic,selective_color,
  gradient_map,ui_tests}.rs`, `dialogs/adjust_dialog.rs` (preset requests), `dialogs.rs`
  (Load LUT… browse), `dialogs/filter_dialog.rs` (segmented choices, LUT rows hidden),
  `dialogs/smart_filter_dialog.rs` (`HOVER_BLEND`), `panels/hr_fx_blend.rs`, `panels/hr_fx_props.rs`
  (Load LUT… in Properties), `panels/hr_fx_quick_add.rs` (image.adjustments.* with a form add live),
  `panels/toolbar.rs`, `tools/shape_paint_ui.rs`; engine `cmd/adjust_cmds/hr_live.rs` (new),
  `cmd/adjust_cmds.rs`, `cmd/extra_cmds.rs` (`equalize_pixels` shared).
- On sync: upstream changes to these adjustments' commands or dialogs: keep the live path first in
  each command (`adjust_as_smart_filter`) and the form hooks.

### Distort effects (since 2026-12-19)
- What: Magnus's review of Effects › Pixel › Distort (2026-12-19). Twirl, Pinch, Spherize and
  Polar Coordinates failed with "invalid parameters" (their centre and size from 2026-12-16 were
  never allowed by the parameter check); fixed. The centred distortions and Shear get on-image
  handles whenever selected (centre, edge dots for the ellipse's size; Shear's curve points: drag,
  press the curve to add, double-click to remove). ZigZag is shown as "Pond Ripple" (alias ZigZag)
  and fills its ellipse. Ripple left the menu and Search: Wave does it, and search "Ripple" finds
  Wave; Wave gained Horizontal/Vertical Scale, Phase (moves the waves) and
  Transparent edges, and re-renders only around an edit unless it wraps. Displace no longer opens
  the file picker: Properties shows a Source menu (None, the document's layers, Browse…). A layer
  source is read live at every render (painting it re-renders the Displace; a hidden layer works);
  a browsed image is kept inside the effect. Offset copies whole rows (much faster on big layers)
  and its Horizontal/Vertical fields sit in the form's label column like every other row.
  Later the same day: the centred distortions got an Edges dropdown (Transparent as before,
  Repeat Edges, Mirror Edges; Polar Coordinates defaults to Repeat Edges): the filter runs on the
  layer extended that way over its ellipse, cut back to the layer's box
  (`cmd/hr_distort_edges.rs`). Polar Coordinates now fills the ellipse its handles show (it was a
  circle fitted to the shorter side, with the source's edge rows smeared round it and a hard cut
  at the bounds) and leaves pixels outside the ellipse as they are, like Twirl.
- Why: Magnus wants every Distort effect to work, have clear names and be editable on the image.
- Files: engine `filters/validation.rs` (centre/size, Wave keys), `filters.rs` (Wave params, no
  embedded map for a source layer), `filters_ext.rs` (Displace `sourceLayer`, spec),
  `cmd/hr_displace_source.rs` (new: map from a layer, freshness key, `with_file`),
  `cmd/hr_distort_edges.rs` (new: Edges), `filters.rs` (`hr_distort_edges::run` around both runs),
  `cmd/hr_live_depth.rs` (scope carries the Displace map too), `cmd/smart_cmds/filters.rs`
  (setParams drops the kept image for a source); algo `lib.rs` + `distort.rs` (Wave scale/phase,
  halo), `distort2.rs` (Pond Ripple ellipse), `other.rs` (Offset rows); ui
  `dialogs/hr_displace_ui.rs` (new), `dialogs/filter_dialog.rs` (Source row, Int rows in the label
  column, Displace's %), `panels/hr_distort_handles.rs` (new), `panels/hr_fx_handles.rs`
  (delegates), `panels/hr_fx_props.rs` (Browse…, hint), `dialogs/hr_shear_curve.rs` (shared
  points), `menus/hr_effects_layout.rs` (Ripple removed), `hr_labels.rs` (names and aliases).
- On sync: upstream changes to `FilterParams::Wave` or `distort::wave`: keep `scale_x/scale_y/phase`;
  to Offset in `other.rs`: keep the row copy; to Displace's map resolving: keep the
  `sourceLayer` branch in `filters_ext::resolve` and setParams.
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)

### Puppet and Perspective Warp effects (since 2026-12-19)
- What: Puppet Warp and Perspective Warp are live effects in Effects › Pixel › Distort and left
  the Edit menu and Search (no old names kept). Each has Intensity (0–100, default 100): toward 0
  every pin or plane corner slides back to where it started; 0 is the original picture. While the effect is selected in Layers its points are on
  the image with the shared point rule: Puppet pins on the layer's mesh (click the mesh away from a
  pin to add one, drag to bend, Delete/Backspace or Alt-click removes; Mode, Density, Expansion,
  Show Mesh in Properties); Perspective Warp starts with one plane over the layer's pixels and has
  a Layout/Warp switch (Layout on the left; a newly selected effect always starts in Layout, the
  same one keeps its mode while it is edited. Layout moves the planes, draws a new plane where you
  drag away from them, joins a corner dropped on another's; Warp drags corners, joined corners move
  together; Delete or Alt-click removes a plane). Both have **Edges** like the centred distortions
  (Transparent as before, Repeat Edges, Mirror Edges; a dropdown): what fills the gap where a pin
  or corner pulls the picture in from the layer's edge. The layer never grows.
- Why: Magnus wants both non-destructive like every other effect, adjustable later.
- Files: engine `cmd/hr_warp_fx.rs` (new: commands `filter.distort.hrPuppetWarp` /
  `hrPerspectiveWarp`, intensity, render hook, edges reach), `cmd/hr_distort_edges.rs` (`takes_edges`), `filters.rs` (hook), `cmd.rs`, `cmd/hr_registry.rs`,
  `fx_layer_cmds/hr_everywhere_tests.rs`; ui `panels/hr_warp_handles.rs` (new),
  `panels/hr_fx_handles.rs` (delegates), `panels/hr_fx_window.rs` (Delete, mesh each frame),
  `panels/hr_blur_ui.rs` (pointer hot), `panels/hr_fx_props.rs` (keeps the mode on re-read),
  `dialogs/filter_dialog.rs` (Mode row),
  `menus/hr_effects_layout.rs` (`LEFT_EDIT`), `hr_labels.rs` (aliases), `panels.rs`.
- On sync: upstream's `edit.puppetWarp` / `edit.perspectiveWarp` and their tools stay (actions,
  control channel); only the menu rows go. Changes to `distort_cmds::{puppet_params,
  perspective_params, puppet_surface, perspective_surface}` signatures need `hr_warp_fx` updated.
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)

### Light effects review (since 2026-12-19)
- What: from Magnus's review of the Light effects (2026-12-19). Every effect page fits
  Properties at any width: dropdowns never widen their row, schema forms line their labels up in
  one column sized to the panel, Lens Flare's buttons share the width and its long hint is gone.
  On-image handles show whenever the effect is selected in Layers (also the generic point
  handles). Relight lights relative to a flat, face-on surface, so its defaults keep the picture's
  tones (it washed everything out before). Lighting Effects is shown as "Studio Lights" (search
  alias Lighting Effects) and draws the picked light's reach on the image (spot cone, point reach).
  The Effects menu has no Layer Styles tab: Layer Styles is a group in the alphabetical Pixel
  list. The Layers footer has a Pixel and a Vector effects button in place of the fx button; each
  shows only its own list (no tabs, no Looks: the Looks library keeps its own button), Vector
  greyed unless the layer is a Vector layer. The footer's + is a menu: New Layer, Adjustment
  Layer, Solid Color, Gradient, Pattern (no separators, no "…"); the separate fill/adjustment
  button is gone. Alt-click on + still opens the New Layer dialog, Ctrl-click adds below.
  Effect handles on the image follow the Layers selection: they show only while that effect's
  row is selected (or its settings window is open); before, the effect Properties last showed
  kept them up after a click on the layer's own row. Shift while dragging a width or height
  handle of a round effect (Spin and Iris Blur, Twirl, Pinch, Spherize …) makes it a circle
  (`hr_fx_handles::equal_axes`).
  Field, Iris and Spin Blur add a pin where you click the picture while the effect is selected
  (before, only with its settings window open; `blur_pins::adds_pin_at`). Shape Blur is no longer
  a Blur type (Magnus: remove it; no search alias); a stage that uses it still renders.
  While an effect with handles is selected in Layers, the image belongs to its handles: nothing
  else moves or paints (except where a click adds a pin), pan and zoom still work, and Esc or a click on the layer's row lets go
  (`hr_fx_window::canvas_handles_active`, `locked_out`, Esc in `note_row_pick`).
  Progressive Blur's Start and End are free points (`startX`/`startY`/`endX`/`endY`, fractions of
  the bounds; algo `progressive::Settings::points`): the one you drag follows the pointer, the
  other stays. Without them (older files) it renders by angle/start/end as before; the first drag
  switches it, and the form then hides Angle, Start and End.
  Blur pins: a press within a pin's ring reach takes that pin (`PIN_REACH`; inside the selected
  pin's ring drags it), so only a click clearly away from every pin adds one; Delete/Backspace
  removes the selected pin (or flare) with the window open or not, and never the effect while a
  pin is selected (`blur_pins::pin_selected`); Alt-click on a pin removes it.
  The same rule now covers every effect whose points you add on the image, from one place
  (`hr_fx_handles::POINT_REACH`, `removing`; Delete in `hr_fx_window::pin_delete_key`): Field,
  Iris and Spin Blur pins, Lens Flare's flares (Alt-click removes; it copied before, Duplicate
  still copies), Shear's curve points (Alt-click or double-click removes, Delete removes the last
  taken; the ends stay).
  The effect pointer (`panels/hr_fx_pointer.rs`): while an effect with handles is selected, the
  image acts as a plain pointer tool whatever tool is picked: no tool cursor (brush outline etc.),
  the options bar shows only the effect's name, the pointer is the plain arrow off the handles
  (it was "not allowed"). The tool is not changed, so it is back as soon as the effect is let go;
  picking another tool lets go of the effect.
- Why: Magnus wants every effect page to fit and work alike, and the light effects readable.
  GPU versions of Lens Flare, Light Leak, Bokeh and Dust are a later round (his choice).
- Files: ui `widgets/dropdown.rs` (`combo_list` width), `dialogs/hr_flare_pins.rs`,
  `dialogs/filter_dialog.rs` (label column), `panels/hr_fx_window.rs` (passive handles),
  `panels/hr_studio_lights_outline.rs` (new), `panels/hr_fx_handles.rs` (draws the outline),
  `hr_labels.rs` (Studio Lights row), `menus/hr_effects_tabs.rs` (tabs, `effect_list_menu`),
  `panels/hr_fx_footer.rs` (new), `panels/layers.rs` (footer, + menu; its tests updated:
  `new_layer_button_tests`, `transform_switch_tests`, `new_group_button_tests`,
  `layer_row_ui/tests`); algo `relight.rs` (shading).
- On sync: upstream changes to `relight.rs`'s shading: keep `shade / flat`; to the Layers footer:
  keep the `hr_fx_footer::buttons` call.
- Colour wells on an effect's Properties page open the shared Color Picker (Magnus 2026-12-19,
  Vignette's Color did nothing): `color_picker_ui::follow_inline` does for a form outside a dialog
  what the dialog loop does for `request_field`; called in `panels/hr_fx_props.rs` after
  `filter_dialog::body`. On sync: keep that call if upstream reworks the Properties page.
- Text Art's Characters field shows for ASCII as well as Custom, and ASCII draws the characters
  typed there (sorted by ink), else its default set (Magnus 2026-12-19). Files: engine
  `cmd/hr_text_art.rs`, ui `panels/hr_film_ui.rs`.
- Effect forms: labels on the left, controls lined up on the right (Magnus 2026-12-19). The
  schema form (`filter_dialog::body`) draws its label column with `widgets::form_label`
  (left-aligned; `column_label` stays right-aligned for upstream's dialogs) and dropdowns, segmented
  buttons and text fields fill to the right edge. Blur's Type, Match Color's Source Layer and
  Displace's Source join the column. Files: `widgets/label_column.rs`, `dialogs/filter_dialog.rs`,
  `panels/hr_blur_ui.rs` (`type_row` takes the column), `dialogs/hr_displace_ui.rs`, `dialogs/blur_pins.rs`.
- Replace Color's eyedroppers work from Properties (Magnus 2026-12-19): armed there, the image is
  the eyedropper while that effect's row is selected (`filter_dialog::props_eyedropper_armed` /
  `props_eyedropper_sample`, `hr_fx_props::filter_fields`, hooks in `canvas.rs`).
- Preferences › General › Open Effect Settings When Added (off by default, Magnus 2026-12-19): a new
  effect is selected with its page in Properties; its settings window opens only with this on.
  Files: engine `prefs.rs` (`General::open_effect_settings_when_added`), ui `panels/hr_fx_quick_add.rs`
  (`poll`), `prefs/prefs_ui/fields.rs` (label).
- Effect Blending Options live at the top of Properties (Magnus 2026-12-19, grill): the header's
  Blending button is an on/off toggle for Mode + Opacity above the effect's settings, for every
  effect, remembered across restarts (`Panels::hr_fx_blend_inline`, kept out of saved layouts by
  `hr_focus_mode::Live`). The small Blending Options window is gone; the menu item, Search, the
  Layers effect menu and blend icon select the effect, show it in Properties and turn the section
  on. Changes apply at once (one History step per press), hover previews a mode. Files:
  `panels/hr_fx_blend.rs` (rewritten), `panels/hr_fx_props.rs` (`effect_header` takes
  `Option<bool>`, `filter_header` draws the section), `panels/hr_look_props.rs`,
  `panels/hr_vector_fx_ui.rs`, `dialogs/smart_filter_dialog.rs` (`blend_form` layout), `state.rs`,
  `panels/hr_focus_mode.rs`, `app/frame.rs` (overlay call removed).
- Motion Blur's middle point is only drawn, never grabbed: a press near it takes the arrow's tip
  (`hr_fx_handles::grabbable`; Magnus 2026-12-19).
- Path Blur blurs the whole layer: pixels about 1000 px from the path were left sharp (a hard edge)
  because the direction test used an absolute floor on weights of 1/(d²+1); it now compares with
  the weights' sum. Files: algo `gallery.rs` (`path`), test `tests/ext.rs`
  `path_blur_reaches_far_from_its_path`. On sync: keep the relative test if upstream changes `path`.
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md),
  [docs/fork/live-effects.md](docs/fork/live-effects.md)

### No help texts (since 2026-12-19)
- What: Magnus's standing rule: no help or hint texts in the app (he tests things himself). Gone:
  the handle hints under effect pages (Blur Gallery pins, Light Leak/Bokeh/Dust, Distort, point
  handles), the vector effects' explanations, the Effects menu's Alt-click and "Vector effects
  work on Vector layers" lines, empty-state instructions (Swatches, Paths, Actions, Notes, Looks,
  Align), tool option hints (Vector Pencil, Vector Eraser, Knife, transform tools), Select and
  Mask's key hints, Grid Overlays' notes, Generative Fill's notes, Bleed Guide, Filter Gallery's
  colours note, Print's Emulsion note, the Gradient editor caption, the stroke editor's open-path
  note, Graphics preferences' explanations, Variables' and Insert Menu Item's intros. Kept:
  errors, warnings, questions in prompts, values (sizes, key object), tooltips.
- Why: they take room; he asks an AI or tries things when unsure.
- Files: the ui files above (`git log -1 --stat` of "Help texts are gone from effect pages, panels
  and tools").
- On sync: new upstream hint labels: leave them out.

### Adjustments are live effects (since 2026-12-17)
- What: Curves, Levels, Hue/Saturation and the other adjustments live only as live effects, in
  Effects › Pixel › Adjustments (first in the tab, Image › Adjustments' old order and separators;
  Desaturate left out, "desaturate" finds Hue/Saturation). Removed from menus, Search and the
  Layers panel: Image › Adjustments, Image › Auto Tone/Contrast/Color, Photoshop's 16 adjustment
  layer kinds (Curves Layer …), the Adjustments panel (Window › Adjustments; saved layouts drop it
  on load) and every adjustment and Auto shortcut (Ctrl+L/M/U/B/I, Ctrl+Shift+U,
  Ctrl+Alt+Shift+B, Ctrl+Shift+L, Ctrl+Alt+Shift+L, Ctrl+Shift+B). Layer › New Adjustment Layer
  makes the After Effects-style Adjustment Layer at once (no submenu). Levels and Curves get an
  Auto menu (Auto Tone, Auto Contrast, Auto Color) on RGB. Alt-click on an effect in the Effects
  menu (or the Layers fx menu) puts it on a new Adjustment Layer. Opening a file will turn each
  Photoshop adjustment layer into an Adjustment Layer with that adjustment as its effect (name,
  mask, opacity, blend, clipping kept; a Color Lookup without its file, or a kind Imagine can't
  render, stays as it was); `CONVERT_ON_OPEN`, off from 36936b3 until colour-only Adjustment
  Layers drew per tile, on again since 2026-12-17 (› Adjustment Layers replace what is below). A PSD save writes an Adjustment Layer whose effects are all Photoshop
  adjustments as Photoshop adjustment layers (one; several stacked; faded or masked ones in a
  pass-through group); anything else goes as before.
  Properties (later 2026-12-17): a click on any effect's row shows all its settings, adjustments
  included (their own editor under the same header as every effect; changes apply at once; the
  eyedroppers stay in the double-click window, which is now the same small window as other effects).
  Effects with their own big window (Camera Raw, Filter Gallery, Liquify, Adaptive Wide Angle) show
  an Open Settings button, effects without settings say so. A click on the "Effects" row shows the
  list's own page: Add Effect, show/hide and delete all, and every effect (click to open it). A new
  Adjustment Layer gets no white layer mask any more (a selection or path still becomes its mask).
  The Properties page and the settings window each keep their own editor state (`editor_body`
  salts the editor memory with its place), so an adjustment can be edited in either while both show.
  Files: `panels/hr_fx_adjust_props.rs`, `panels/hr_fx_list_props.rs` (new), `panels/hr_fx_props.rs`
  (`filter_header` shared, routes), `panels/hr_fx_window.rs` (`overlay_fits`), `panels/smart_ui.rs`
  (`ui.hrEffectsSelect`), `panels/layers.rs`, `dialogs/adjust_dialog.rs` (`editor_body`,
  `live_stage_fields`, `HR_STAGE` target), engine `fx_layer_cmds.rs` (`new_effect_layer` mask off).
- Why: Magnus (2026-12-17): the same thing in two places is one too many; he hates destructive
  filters; to change the layers below you use the Adjustment Layer with whatever effects you want.
  His rule: stop keeping old things.
- Files: `crates/ui-egui/src/menus/hr_adjust_menu.rs` (menu reshaping, called from
  `hr_effects_layout::arrange`), `menus/hr_effects_tabs.rs` (`run_on_adjustment_layer`, hint),
  `menus/bar.rs` (Alt-click hook), `dialogs/adjust_editors/hr_auto.rs` (+ hooks in `levels.rs`,
  `curves.rs`), `crates/engine/src/cmd/hr_auto_tone.rs` (the one Auto implementation; `edit_cmds.rs`
  `auto_adjust` uses it), `crates/engine/src/cmd/fx_layer_cmds/hr_adjust_layers.rs` (`adopt` on
  open from `session/documents.rs`, `for_psd` from `file_cmds/save.rs`), `hr_labels.rs` (aliases).
  `// fork(live-effects)` lines: engine `cmd.rs` (adjustment shortcuts None), `edit_cmds.rs` (Auto
  shortcuts None), ui `menu_catalog.rs` (shortcuts None), `dock.rs` (Properties tabs),
  `panels/dock.rs`, `panels/properties.rs` (Adjustments grid deleted), engine `kys.rs` (a
  Photoshop `.kys` row "Levels…" binds the Levels effect, never a hidden adjustment layer kind;
  2026-12-19), `panels/panel_docking.rs`
  (`hr_drop_retired`, no `adjustments` panel), `panels/layers.rs` and `layers_empty_menu.rs` (no
  adjustment kinds), `menus/view_cmds/options.rs`. Tests that were about the removed UI were cut:
  `dock/tests.rs` `studio_properties_card_shows_the_adjustments_tab` (Adjustments tab) and
  `shortcut_dispatch/tests.rs` `alt_choosing_an_adjustment_from_the_menu_reopens_the_last_settings`
  (Alt on Image › Adjustments; Alt in the Effects menu means Adjustment Layer now); the menu-aim
  tests in `menu_nav/tests.rs` use Type › Anti-Alias/Orientation instead of Image › Mode/Adjustments.
- On sync: upstream's commands (`image.adjustments.*`, `layer.newAdjustmentLayer.*`,
  `image.auto*`) and `LayerContent::Adjustment` stay (live effects run `image.adjustments.*`;
  imports still read adjustment layers before `adopt`). New upstream adjustment kinds: add them to
  `hr_adjust_layers::LAYER_KINDS` if Photoshop has them as layers. New upstream UI that lists
  `layer.newAdjustmentLayer.*` or opens the Adjustments panel: leave it out the same way.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Imagine files (.imagine) with build stamp (since 2026-12-17)
- What: the native file is saved as `.imagine` (same bundle as `.pcraft`, new extension); old
  `.pcraft` files still open. Save on an old `.pcraft` writes `name.imagine` beside it and moves
  the old file to the Recycle Bin once the new one is written (a toast says so); when
  `name.imagine` already exists, Save As asks. Every native save stamps the Imagine build that
  created and last saved the file (commit, commit time UTC, channel) in the manifest's
  `metadata.hr_builds`; File › File Info shows it ("Imagine Build"), opening a file saved by a
  newer build shows a toast, and a PSD/PSB names the build in XMP `xmp:CreatorTool`. The update
  button registers `.imagine` (and still `.pcraft`) with the Imagine icon (marker
  `file-type-imagine-v2`).
- Why: Magnus wants the files to be his own (double-click opens Imagine, no mix-up with the
  original app), and to be able to find out a year from now which build wrote a file when
  something looks different. His rule: keep only the minimum of old things, here opening `.pcraft`.
- Files: `crates/doc/src/hr_builds.rs` (stamp types, running build), `crates/ui-egui/src/hr_file_format.rs`
  (Save on .pcraft, Recycle Bin, toast, File Info rows), `crates/engine/src/cmd/file_cmds/hr_build_stamp.rs`
  (PSD CreatorTool); `// fork(smart-objects-io)` lines in `doc/src/lib.rs` (`Metadata::hr_builds`),
  `format/src/{lib,manifest,convert}.rs` (`EXTENSION` = "imagine", `LEGACY_EXTENSION`,
  `is_native_extension`, `MetadataM::hr_builds`), `io/src/lib.rs` (`has_native_extension`),
  extension lists in `io/src/export_estimate.rs`, engine `file_cmds/{paths,batch_run,save}.rs`,
  `print_cmds.rs` (package format "imagine"), `video_cmds.rs`, `smart_cmds/{placing,contents}.rs`,
  automation `files.rs`/`workspace.rs`, ui-egui `app.rs` (tick), `app/files.rs` (`saved`, default
  extension), `menus/invoke.rs` (`file.save`), `menus/view_cmds/dialogs.rs` (File Info),
  `control/dispatch.rs`, `home_recent_ui.rs`, `prefs_ui/fields.rs` (label), `hr_update/{mod,engine,file_type}.rs`
  (running build, `PHOTOCRAFT_BUILD_DATE` = commit time, registry), apps `services.rs`, `web.rs`,
  cli `batch.rs`, `scripts/fork/setup.ps1`. `info.rs` `find_attr` became `pub(super)`.
- On sync: upstream's `craft_pcraft_format::EXTENSION` is no longer re-exported as ours; new
  upstream code that compares against `photocraft_format::EXTENSION` should use
  `is_native_extension` so `.pcraft` keeps opening. A new `Metadata` field upstream: keep
  `hr_builds` next to it. Recovery (autosave) bundles stay `.pcraft` internally on purpose.
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)

### Fast edits under Effects (since 2026-12-15)
- What: painting on, moving or editing a layer with many live Effects (or a layer under an
  Adjustment Layer) re-runs each Effect only around what changed, pasting into its last result,
  instead of the whole list over the whole layer. A move shifts the Effects that move with the
  layer. Same pixels as a full render (tests compare them).
- Why: Magnus wants many stacked Effects and to keep moving and adding things under them at full
  speed (target: 20 Effects on 24 MP fluid).
- Files: `crates/engine/src/cmd/smart_cmds/hr_incremental.rs` (new), `smart_cmds/rendering.rs`
  `render_in` (`chain`, `rel`, `resume`/`known`/`remember`), `fx_layer_cmds/hr_below_memo.rs`
  (new) + `FxSource::render`, `crates/compose/src/fx_cache.rs` (`hr_with_local_effects`),
  `compose/src/ctx.rs`, `compose/src/effects.rs` (`maps_are_local` made `pub`),
  `crates/algo/src/hr_looks/mod.rs` (`reads_whole_picture`), tests
  `fx_layer_cmds/hr_perf_tests.rs`. All `// fork(live-effects)`.
- On sync: if upstream changes `render_in`'s stage loop, keep `resume` before it and the `outs`
  push in it. If `FilterParams::halo` or `effects::margin` change meaning, the reach used here
  follows them. If upstream makes the CPU effect maps local by itself, drop `hr_with_local_effects`.

### Copy and paste paths as vector shapes (since 2026-12-09)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md) (main); clipboard side also [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: with a path tool (Pen, Path Selection, Direct Selection) and a path selected (anchors or
  components on the Work Path, a saved path or a vector mask, or a Work/saved path selected in the
  Paths panel), Edit › Copy copies the selected components (whole path when no anchors are
  picked) as one vector shape with the Pen's Fill and Stroke (foreground fill when both are off).
  Paste puts it in place, inside the active Vector layer (else a new Vector layer). Any shape
  pasted while a Vector layer (or a shape in one) is active now goes inside that Vector layer, on
  top, as in Illustrator. The copy also goes to the OS clipboard as SVG and PDF.
- Why: Magnus 2026-12-09: "Paths må kunne kopieres og limes inn på et vector layer".
- Files: `crates/engine/src/cmd/edit_cmds/hr_path_copy.rs` (new, command `path.hrCopy`,
  registered in `hr_registry.rs`, internal in `ui-egui/src/hr_search.rs`), `// fork:` lines in
  `edit_cmds.rs` (`paste_layers` Vector-layer insert, module), `vector_cmds.rs` and
  `vector_cmds/shape.rs` (`new_fill_stroke` pub(crate)); `crates/ui-egui/src/hr_path_clipboard.rs`
  (new), `// fork:` lines in `app/commands.rs`, `lib.rs`, `hr_vector_copy.rs` (`add_document`).
- On sync: if upstream adds Photoshop-style path copy/paste (paste into the active path), keep ours
  for Vector layers and route path-only pastes to theirs.

### Layer Stripes (since 2026-12-09)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: every other top-level item in the Layers panel sits on a lighter or darker band. A layer
  with its Effects rows, a Vector layer with its shapes, a group with all it holds, share one
  band; inside a group (not a Vector layer) its direct items alternate again at half strength.
  Under All Artboards each board's items count from its heading. Selection and hover look as
  before (bands are painted under the rows). Preferences › Appearance › Layer Stripes (1–10,
  under UI Brightness): 5 = no stripes (default), 6–10 lighter per step, 1–4 darker. Finder rows
  also got their own narrow clip-arrow column before the triangle slot, so a clipped group or a
  clipped layer with effects shows its arrow (the triangle used to take its place).
- Why: Magnus (2026-12-09, grill): tell layers apart at a glance; he picked nested half-strength
  stripes, selection wins, the name "Layer Stripes" beside UI Brightness, and the clip column.
- Files: `crates/ui-egui/src/panels/hr_layer_stripes.rs` (new), `hr_tokens.rs` (`stripes`);
  `// fork:` lines in `panels/layers.rs` (row loop), `panels.rs`; `prefs_ui/appearance.rs`
  (`brightness_row` became the shared `level_row`), `prefs_ui/fields.rs`; engine `prefs.rs`
  (`Interface::layer_stripes`), `prefs/validate.rs`. Clip column: `hr_layers_finder.rs`
  (`CLIP_W`, `clip_shift`), `layer_row.rs` `finder_slot`, effect sub-row indents in
  `layer_drag.rs` `effect_rows` and `smart_ui.rs` `filter_rows`.
- On sync: upstream has neither. If upstream reworks the Layers row loop, keep the
  `stripes.row` call before each drawn row and `finish` after the loop.

### Linked Duplicate (since 2026-12-09)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: Linked Duplicate (layer right-click, Search) copies the selected vector shapes, or the
  shapes of a selected Vector layer, into a new Vector layer just above. The copies share ONE
  geometry (points and live shape settings, like Blender's linked data): edit the points of any
  copy and every copy changes, in one History step. Fill, stroke, effects, opacity and blending
  stay each copy's own. Copies share their position too (move/scale/turn one, all follow), unless
  Properties › Transform › Follow Position is off for a copy: then it moves alone and still gets
  point edits; Reset Position puts it back. Rows show a link icon and "×N" (sub-label "linked
  ×N"); the other copies of a selected one get a faint outline on the canvas. Unlink (right-click)
  makes a copy ordinary. Only Linked Duplicate links: Duplicate, Copy/Paste and Duplicate to
  Artboard make plain shapes. Pathfinder, Shape Builder, Apply (Vector) Effects, Scissors and a
  Knife/Eraser cut unlink the copy they change (status bar says so); the others keep their shape.
  Deleting a copy leaves the others; the last one becomes an ordinary shape.
- Why: Magnus (2026-12-09, grill in thread "Plan linked vector shape instances"): one shape used
  behind an image and again above it with other fill/stroke/effects, edited in one place. He
  chose: edit anywhere (Blender), geometry only shared, per shape (not whole Vector layer), name
  "Linked Duplicate", shared position with a per-copy Follow Position switch, own Vector layer
  above, live settings shared, combine/bake unlinks that copy, plain Duplicate unlinked, icon +
  ×N + outline, delete leaves the others.
- Files: engine `crates/engine/src/cmd/hr_linked.rs` (marks in the shape's XMP:
  `hrphoto:linkedShape`, `hrphoto:linkedFree` = the free copy's map; the ONE rule `sync`, run from
  `session/execute.rs` `edit_with` (`// fork:` line); commands `layer.hrLinkedDuplicate`,
  `layer.hrUnlinkShape`, `layer.hrLinkFollow`; tests `hr_linked_tests.rs`), registered in
  `cmd/hr_registry.rs`; `// fork:` Detach scope lines in `hr_pathfinder_cmds.rs`,
  `hr_shape_builder_cmds.rs`, `hr_apply_effects.rs`, `path_edit_cmds/hr_cut.rs`,
  `hr_vector_tools_cmds.rs`; `hr_vector_fx.rs` `attr`/`with_attr` made `pub(crate)`. UI
  `crates/ui-egui/src/panels/hr_linked_ui.rs` (row badge, canvas outline, Properties rows) with
  `// fork:` lines in `layer_row.rs`, `layer_props_ui.rs`, `canvas.rs`, `layer_menu_ui.rs`,
  `app/commands.rs` (status), `hr_search.rs` (PLACES), `hr_labels.rs` (aliases);
  `layer_row_ui.rs` `ICON_W` made `pub(crate)`.
- 2026-12-10 (Magnus: a dragged point on a linked copy jumped): Smart Guides no longer snap a
  dragged point to the same points on the other copies (they move with it; `hr_path_guides.rs`
  `Targets::of_app`), and `fit` counts a change of a corner triangle (three spots or fewer) as a
  whole-shape move only when it is a move, uniform scale or turn, so dragging one corner is a
  reshape every copy gets.
- On sync: upstream has no linked shapes. Keep the `sync` call after the edit closure in
  `edit_with`. PSD keeps the marks in the layer XMP (Photoshop sees plain shapes). Saved in
  `.pcraft` through the XMP too (no format change).

### Effects work the same everywhere (since 2026-12-09)
- What: every effect works on a pixel layer, a Vector layer and one shape inside it, unless it
  can't (vector effects change outlines, so they don't go on pixel layers). (1) A pixel effect on
  a shape (Gaussian Blur…) shows at once, also when the Vector layer has vector effects (before,
  it showed only after Roughen was edited: the layer's regeneration key ignored the shapes' pixel
  effects). (2) Vector effects (Roughen, Repeat…) can be dragged between Vector layers and the
  shapes in them, like pixel effects; a drop on a pixel layer is refused with the reason in the
  status bar, and no drop line shows there. (3) When a shape with pixel effects makes several
  results (Repeat, Symmetry, a split by an effect mask), they go in one generated group that runs
  the shape's pixel effects once on all of them together, as in Vector (one shadow behind the
  whole row, and much faster with many copies). (4) While the pointer is held down, a slow
  Effects stack shows a rough render (made on a copy of the document reduced by 2–8, its pixel
  sizes scaled the way filter dialog previews scale them) at once; the full one follows on
  release. Follows Preferences › Performance › Low Resolution Previews. (5) Standing rule in
  `FORK.md`, and a test that runs every layer effect, a set of pixel effects and the vector
  effects on all three kinds of layer.
- Why: Magnus (2026-12-08): effects must behave alike; what works for pixel effects should work
  for vector effects and on single shapes, unless impossible, now and for future effects.
- Files: engine `cmd/hr_vector_fx.rs` (`pixel_effects_print` in `key_of`, `has_pixel_effects`,
  `place`, `finish_held`, `gen_ids` keeps generated groups), `cmd/hr_vector_fx_shape.rs`
  (Apply on a shape: a generated group gets no vector stages), `cmd/fx_layer_cmds/hr_transfer.rs`
  (`takes_vector_effects`), `cmd/hr_live_draft.rs` (new), `cmd/fx_layer_cmds.rs` (`refresh_live`
  draft branch, test module), `cmd/hr_live_async.rs` (no stale scan while dragging), `cmd.rs`
  (module line), `cmd/fx_layer_cmds/hr_everywhere_tests.rs` (new). `ui-egui`:
  `panels/smart_ui.rs` (`lands_on`), `jobs_ui.rs` (`tick` registers the scaler and the pointer
  state), `dialogs/filter_dialog.rs` (`scale_preview_params` made `pub(crate)`).
- On sync: if upstream changes filter preview scaling (`preview_factor`,
  `scale_preview_params`), the rough render follows it by itself. If upstream changes
  `proxy_document` (what it shrinks), check that live stacks still render on it.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### A tool key always picks the main tool (since 2026-12-09)
- What: a tool letter enters its group at the group's main (first toolbar) tool, never the last
  one used, and pressing the letter again (with or without Shift) steps to the next tool in the
  group in toolbar order. The Artboard tool has no key any more, so V is only the Move tool. The
  "Use Shift Key for Tool Switch" preference no longer changes the letters. Clicking a toolbar
  slot still picks its last-used tool; Mouse 4 still cycles the slot.
  Since later on 2026-12-09, A is only the Direct Selection tool (as in Illustrator); Path
  Selection has no key and stays in the toolbar flyout, since Move covers its job.
- Why: Magnus 2026-12-09: after using the Artboard tool, V gave Artboard instead of Move. He wants
  one global key system that always means the same tool, no Illustrator letters for now (he says
  when something must change), one set for Pixel and Vector.
- Files: `crates/ui-egui/src/input/shortcuts.rs` (`select_tool_by_key`), `state/tool.rs`
  (`Tool::key`, Artboard and Path Selection `\0`), engine `shell_commands.rs` (`TOOLS` artboard
  and pathSelection `None`); tests
  `input/tool_key_default_tests.rs`, `prefs/prefs_ui/shortcut_capture_tests.rs`. Map of all keys:
  project file `shortcuts/verktoy-snarveier-i-dag.md`.
- On sync: keep our `select_tool_by_key` (upstream's uses the group memory and the Shift
  preference). If upstream adds tools to a letter, check the group's first toolbar tool is the
  one Magnus expects.
- 2026-12-12: Preferences › Tools no longer shows "Use Shift Key for Tool Switch", which does
  nothing here; hidden in `prefs/prefs_ui/fields.rs` `field_visible` (one `fork(toolbar)` line),
  the stored value and upstream's tests of it untouched.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Every feature in Search (since 2026-12-09)
- Area: [docs/fork/search-names.md](docs/fork/search-names.md)
- What: Search (Ctrl+Space) lists every command the fork adds, not only menu items: the 15
  vector effects (Roughen, Symmetry, Offset Path…, under "Effects › Vector Effects"), Generative
  Fill (opens its dialog), Apply All Effects / Apply Vector Effects, Shy Layer, Paint Inside,
  Join and Cut Path at Selected Anchor Points. The engine registers all fork commands from one list,
  `cmd/hr_registry.rs` (`specs`, `ids`); Search adds every id there that no menu has, unless
  `hr_search::INTERNAL` names it (steps a tool, panel or drag runs with its own params, each with
  its reason). A row's path comes from `hr_search::PLACES` by id prefix. Rows that can't run now
  are greyed and say why in place of the path (the engine's reason; "Works on Vector layers" for
  vector effects). The Pixel / Vector switch is two shell commands
  (`view.hrPixelMode`, `view.hrVectorMode`, no menu place, ticked while
  current), so Search and Keyboard Shortcuts reach it. Aliases for all of them in `FEATURES`.
  Standing rule in `FORK.md`; tests in `hr_search.rs` fail when a new fork command has no place.
- Why: Magnus found Roughen and other features missing from Search; everything he can use must be
  findable there, also what we build later, without anyone remembering to add it.
- Files: engine `cmd/hr_registry.rs` (new; the fork's `v.extend` lines moved there from `cmd.rs`,
  which now calls it once), `shell_commands.rs` (the mode commands). `ui-egui`: `hr_search.rs`
  (new), `dialogs/hr_palette.rs` (`entries` adds the extras, `Entry::hint`), `menus/invoke.rs`,
  `menus/state.rs` (enabled, checked), `panels/hr_mode_switch.rs` (`Mode::command`),
  `hr_labels.rs` (aliases), `lib.rs`. `FORK.md`, `COMPONENTS.md`, `GLOSSARY.md`.
- On sync: a new upstream command with a menu is found as before. If upstream registers commands
  in `cmd.rs` near our `hr_registry` line, keep the one line. A new fork command module goes in
  `hr_registry::specs`, never in `cmd.rs`.
- 2026-12-12 (J9 tests): Lock Others (⌥-click a row's padlock) shows "Layers" as its place in
  Search (`PLACES` in `hr_search.rs`); the place test skips commands a `menu_catalog` row holds
  (Unlock All Layers shows its Layer menu path).

### Layers render only inside their artboard (since 2026-12-09)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: an After Effects-style Adjustment Layer (effect layer) renders the layers below it only
  over its own artboard, and its effects stop at the board's edge, so its box, Copy and every
  export are the board's size. A fill layer's Effects start from its fill over its board. Live
  and smart filter stacks repeat edge pixels at the board's edge (as destructive filters already
  did). Copy, Layer via Copy, Copy of a mask and Auto Tone/Contrast/Color of one layer take only
  what its board shows (Copy Full Layers still takes everything).
- Why: Magnus (2026-12-09) copied a FLARE Adjustment Layer and got a picture twice the board's
  width: it rendered over the hidden canvas behind every board (which only grows). Finishes the
  2026-12-08 rule "the active artboard is the canvas" for everything that renders per layer.
- How: one rule, `artboard_cmds::hr_canvas::layer_rect(doc, layer)` (the layer's board; the
  document's canvas with the model off, so upstream's tests keep their behaviour);
  `hr_model::preview_bounds` now calls it. `fx_layer_cmds` (`FxSource::area`, `stack_area`,
  `stale` keyed by the board, `fill_source`), `fx_layer_cmds/hr_shown.rs`,
  `smart_cmds/rendering.rs` (`render_in`: board extent, effect layers clipped with
  `layer_multi_cmds::clip_to_rect`, now `pub(crate)`), `edit_cmds.rs` (`copy`, Layer via Copy,
  `copy_mask`, `auto_adjust`). Test `effect_layers_and_copy_stay_inside_their_board` in
  `crates/engine/tests/hr_artboard_membership.rs`; its `doc.bounds()` ratchet lowered to 528.
- On sync: if upstream changes how effect layers or smart stacks pick their canvas, or `copy`'s
  single-layer arm, route the area through `hr_canvas::layer_rect` again.

### The active artboard is the canvas (since 2026-12-08)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: the artboard you work in (the active layer's board, picked in Layers or on the canvas)
  behaves like a Photoshop canvas, and switching board switches everything with it. Rulers count
  from its top-left corner (a dragged zero point is kept relative to the board); the grid is drawn
  inside every board from its own corner and never outside; each guide belongs to one board (it
  runs across that board only, can be grabbed only there, moves with the board and goes when the
  board is deleted; guides from older files join the board they cross, the active one first).
  Info, Properties › Document (W/H = the board's size) and the layer X/Y fields measure from the
  board. Select › All and Inverse and Align to Canvas use the board.
- Why: Magnus (2026-12-08): after the switch to artboards, rulers, grid, Ctrl+A and Properties
  used the hidden canvas behind all boards ("why can't an artboard just work like a canvas?").
- How: one rule, `artboard_cmds::hr_canvas` (engine): `rect`/`rect_of`/`corner`/`size`/
  `ruler_zero` give the active board (the document's canvas with the model off, so tests and the
  CLI keep upstream's behaviour). The shell asks `canvas/hr_canvas.rs`. Never use `doc.bounds()`
  or `doc.size` for "the canvas" in a feature the person sees: ask `hr_canvas`. Guides: doc field
  `Guides::hr_boards` (keyed by orientation and position like `colors`, saved in .pcraft,
  remapped with layer ids on load), `hr_canvas::settle_guides` after every edit (from
  `hr_model::settle_if_enabled`) and `adopt` when a document opens; `canvas_geom` maps them like
  the colours.
- Files: `crates/engine/src/cmd/artboard_cmds/hr_canvas.rs` (new),
  `crates/ui-egui/src/canvas/hr_canvas.rs` (new); `// fork:` lines in `crates/doc/src/lib.rs`
  (`Guides::hr_boards`, `GuideBoard`, `board`, `set_board`, `prune_colors`),
  `crates/format/src/convert.rs` (remap), `crates/engine/src/canvas_geom.rs`,
  `artboard_cmds.rs` (mod), `hr_model.rs` (settle, ensure), `edit_cmds.rs` (ruler origin),
  `cmd.rs` (Select All, Inverse), `layer_multi_cmds/align.rs`; ui-egui `canvas/rulers.rs`
  (rulers, guide readout, `draw_grid`, `draw_guides`, `guide_at`), `panels/info.rs`,
  `panels/doc_props_ui.rs`, `panels/layer_props_ui.rs`, `canvas.rs` (mod).
- 2026-12-12 hidden-canvas clean-up, round 1 (Magnus, feature review #8: route "the canvas"
  through one rule, in rounds): Select Subject (Select menu and the layer menu's mask from
  subject), Focus Area and Color Range look only at the active board; Slices From Guides cuts the
  active board; the status bar's document size, Crop's ratio/size presets and Fixed Size % and
  Fit Layers on Screen with nothing selected use the active board. New `hr_canvas::area(doc)`
  (active board for code with only a `Document`). Files: `smartselect_cmds.rs` (`SubjectCache`
  keeps the board it looked at), `layer_menu_cmds.rs`, `selection_cmds.rs` `color_range_area`,
  `slice_cmds.rs` `from_guides`; ui-egui `panels/chrome_ui.rs`, `panels/options_bar.rs`,
  `menus/view_cmds/arrange.rs`. Ratchet baseline 528 → 516. Left on purpose: Magic Wand, Quick
  Selection, lasso and Object Selection clicks (a click on another board must still work; they
  would need the press to pick that board first), Lens Correction (its filter frame and render
  canvas must move together), Symmetry and gradient fill layers (engine and UI together).
- 2026-12-12 hidden-canvas clean-up, round 2: the Gradient tool without a selection fills the
  layer's artboard, and the Paint Bucket floods only there (`paint_cmds.rs` `layer_canvas`); layer
  mask and vector mask thumbnails in Layers frame the layer's artboard instead of the whole hidden
  canvas (`app/thumbs.rs` `mask_thumb`, `panels/mask_thumbs_ui.rs` `vector_thumb_image_in`; cache
  keys include the board). Ratchet baseline 516 → 509. Left: the Histogram panel (its proxy
  cache is per document), Generative Fill (AI thread), New Layer's neutral fill.
- 2026-12-12 hidden-canvas clean-up, round 3: the Crop tool's Original Ratio, X (swap portrait
  and landscape) and the ratio frame that replaces a selection's frame use the active artboard
  (`tools/crop_ui.rs`). Ratchet 509 → 506. What is left is mostly storage that must stay (tiles,
  GPU textures and view sizes in `canvas.rs`, `textures.rs`, `gpu_canvas.rs`, `channel_view.rs`,
  `view_xform.rs`; whole-document commands such as Image Size, Canvas Size, Crop, mode and profile
  conversions; allocation budgets). Still worth moving later: point-based selection clicks, Lens
  Correction, Symmetry, gradient fill layers, the Histogram, the Export dialog's size fields
  (they show the flat board through `flat_view` already, but read `doc.size` for the scale
  estimate), Paste Into / Stroke / Fill areas in `extra_cmds.rs`.
- 2026-12-12 hidden-canvas clean-up, round 4 (fix round J1b; Magnus "fix everything"): the
  layer's board is the canvas for filters run without a selection (`extra_cmds` `map_pixels_in`,
  plug-ins, Replace Color), Stroke, Clear/Delete, Create Layers from effects, Rasterize Layer
  Style, the Render filters (Flame, Tree, Picture Frame: drawn over the active board), Lens
  Correction / Adaptive Wide Angle / RAW Develop (`lens_cmds` `run_filter` and the lens frame, the
  Wide Angle dialog's frame with it), Remove Background, the Magic Eraser, and the Patch, Remove
  and Content-Aware Move tools (they no longer sample another board). The active board is the
  canvas for Paste Into/Outside, Magic Wand / Select Similar / lasso (`selection_cmds`
  `sample_pixels`, `shown_gray`, `sample_rgba8`, `polygon_selection`), Select Sky, Crop and
  Straighten Photos, Define Pattern without a selection, Painting Symmetry's default centre and
  its drawn axes (`symmetry_ui::board_segments`), a pasted vector's default centre, a placed
  Custom Shape's default size (also when dropped from the Shapes panel), the Shape dialog's
  percent sizes, snapping to the document's edges and centre (`snap.rs`), New Guide Layout's
  "document" target, the Crop tool's Straighten fit, the Histogram panel and the tone editors'
  histograms (`widgets/tone.rs`, cache key includes the board), the Export As size and file-size
  estimate, the vector-effects centre snap and fallback centre, and the Type Mask overlay.
  Quick Selection, Object Selection (click, box, refine click and the Object Finder hover) and Select and
  Mask's Quick brush look at the board under the point (`hr_canvas::at_point`). A right-click,
  Magic Wand deselect or Free Transform click counts as "on the pasteboard" only off every board
  (`canvas/hr_canvas.rs` `on_pasteboard`). A new Gradient Fill layer spans the active board
  (`gradient_fill_cmds::hr_lay_out_on_board`: the compositor still lays fills out in the
  document's canvas, so the board's handles are re-expressed there). New helpers
  `hr_canvas::rect_in`, `at_point`. Test `lasso_and_symmetry_use_the_active_board`; ratchet
  506 → 458. Left on purpose: Liquify and other Distort filters (mesh, cell size and the dialog's
  proxy must move together), Filter Gallery, Generative Fill and Image Trace (their own fix
  jobs), Select › Modify's "apply at canvas bounds", the Magnetic Lasso's edge tracer, Color
  Range's sample points (picking on another board is allowed), existing gradient fill layers
  (laid out in the document's canvas by the compositor, CPU and GPU alike; moving that means a
  per-board canvas in `compose` and `gpu`), Copy CSS, Print and storage (tiles, textures, masks,
  whole-document commands, allocation budgets). On sync: these are one-line `// fork(artboards)`
  swaps of `doc.bounds()`; if upstream rewrites one of those functions, route its canvas through
  `hr_canvas` again.
- 2026-12-12 (Magnus, feature review: yes): Image › Image Rotation › Arbitrary turns only the
  active board too (`hr_board_ops::rotate_arbitrary`, hook at the top of `mode_cmds.rs`
  `rotate_arbitrary`: upstream's rotation runs on the board as its own document and the result
  goes back centred, grown to fit; the board's guides go). A 90°/180° turn or flip now turns the
  board's guides with it (`hr_board_ops::turn_guides`; before, they stayed put). On sync: keep
  the hook in `rotate_arbitrary` before upstream's code.
- 2026-12-12: New Guide and Edit Selected Guides count typed positions from the active board's
  ruler zero, and % is of that board (`hr_canvas::guide_zero`, used by `edit_cmds.rs`
  `guide_position` and `dialogs/new_guide_ui.rs` `frame`). Before, "100 px" was measured from
  the hidden canvas's corner and landed on another board. `view.newGuide`/`view.editGuide` take
  `"absolute": true` for document pixels (a ruler drag in `canvas/rulers.rs`, ⌥-click turn in
  `canvas/guide_select.rs`, an untouched position in `dialogs/guide_edit.rs`); `view.moveGuide`
  is always document pixels. With the model off nothing changes (zero = the document's corner).
  On sync: if upstream changes `guide_position`, keep the zero offset and the `absolute` flag.
- Fit on Screen (F, Ctrl+0, a newly opened document) fits the active board
  (`view_xform::fit_view_in`, called in `canvas.rs` `sync_view_to_document`); View › Fit All
  Artboards on Screen (Shift+F, new `view.hrFitAllArtboards`: `menu_catalog.rs`,
  `menus/view_cmds/dispatch.rs`, `artboard_ui::fit_all_artboards`) shows every board.
- Flat outputs are the active board (`hr_canvas::flat_board`, behind `hr_model::flat_view`):
  Save As/Export As PNG, JPG, TIFF…, the Export dialog, Quick Export (`web_cmds/quick.rs`), Save
  for Web (`save_web.rs`), Print (`print_cmds.rs` `print_image`, `layout`), Render Video
  (`video_cmds.rs`). Copy Merged with no selection
  copies the board (`edit_cmds.rs` `copy`). Code that only gets a `Document` finds its active
  layer through `hr_canvas::noted_active`, recorded at the start of every command
  (`note_active` in `jobs.rs` `dispatch`). Export › Artboards to Files still writes every board.
- Filters measure from the layer's artboard: a destructive filter's centre and Clouds/Fibers size
  (`filters.rs`, `doc_bounds`), live and smart filters that are not drawn inside the object
  (`smart_cmds/rendering.rs` `render_in`: `board`, hashed into the placed key), points that
  follow a moved layer (`hr_flare_follow.rs`), and the shell's pins and centres
  (`dialogs/blur_pins.rs`, `dialogs/hr_flare_pins.rs`, `panels/hr_fx_props.rs` `filter_bounds`).
  A filter dialog's preview window opens on the board's centre (`filter_preview_ui.rs`). Live
  effects whose centre was stored against the old hidden canvas may sit somewhere else once.
- Image › Image Rotation (90°, 180°, flips), Trim and Reveal All change only the active board and
  its layers (`artboard_cmds/hr_board_ops.rs`, new; hooks at the top of `cmd.rs` `turn`,
  `image_cmds.rs` `trim`, `extra_cmds.rs` Reveal All). A turned board keeps its centre. Trim
  runs upstream's Trim on the board as its own document and sets the board to the result; pixels
  past the board stay, hidden. With one board covering the whole document upstream's command runs
  (same result). Not covered: Rotation › Arbitrary still turns the whole document; a board's
  guides don't turn with it.
- Crop: Delete Cropped Pixels (the Crop options bar checkbox) is off by default (Magnus chose
  non-destructive), saved under a new key `hr_crop_delete` so an old saved "on" does not carry
  over (`state/tool_options.rs`). When on, a crop that resizes a board (`hr_model::crop`, now with
  `delete`) also cuts the board's pixel layers to the new board in the same undo step
  (`image_cmds::delete_cropped_pixels`, now `pub(crate)`).
- Tests (in `crates/engine/tests/hr_artboard_membership.rs`, the model's own binary): Select All
  and flat exports are the active board, the ruler zero point is kept relative to the board, a
  guide belongs to its board and moves with it, and a ratchet
  (`no_new_feature_measures_the_hidden_canvas`) that fails when new code adds uses of
  `doc.bounds()`/`doc.size.` in engine or ui-egui (baseline 532 on 2026-12-08; on sync, route
  new uses that mean the visible canvas through `hr_canvas`, then set the new count).
- Paste and Place go to the active board (`hr_model::view_board` asks `hr_canvas::noted_active`
  first; the view centre is only the fallback).
- Round 2 (2026-12-08, Magnus): dragging a layer onto another board makes that board the one
  Layers and Artboards show (`panels/hr_artboards.rs` `Seen` also watches the active layer's
  board); a middle-click on a board row in Artboards deletes it, as in Layers; boards added with
  the "+" buttons get the Artboard tool bar's background like drawn ones (`layer.artboard.addBeside`
  takes `background`/`color`; `tools/artboard_tool.rs`, `panels/hr_artboards.rs`); while
  transforming, the moving pixels show faintly in full and solid only inside the active board,
  not cut at the hidden canvas edge (`tools/transform_tool/draw.rs` `add_clipped`, `clip_to_rect`);
  a selected layer dragged wholly off its board shows faintly with a dashed box
  (`canvas/hr_off_board.rs`) and a Move press there picks it (`hr_canvas::off_board_at`, hooked in
  `pick_cmds::pick`), so it can be dragged back. On sync: if upstream changes `clip_to_canvas`,
  keep its board clip in `add_clipped`.
- On sync: a new `Guides { .. }` literal upstream needs `..Default::default()`. If upstream
  changes how guides map under `transform_doc_marks`, map `hr_boards` the same way. If upstream
  adds a feature that measures "the canvas", route it through `hr_canvas`.

### Feature area docs (since 2026-12-12)
- What: every fork feature is grouped into 26 areas, each documented like a plugin in
  `docs/fork/<area>.md` (files, hook points, data, removal, how to build on it); fork comments are
  tagged `// fork(<area>):`.
- Why: Magnus (2026-12-12): be able to say "remove this entirely" and know every file it touches,
  and keep all AI work documented the same way.
- Files: `docs/fork/` (README index, `_template.md`, `review-checklist.md`, one file per area),
  FORK.md › Feature areas rule, the note above "Local changes".
- On sync: docs only; nothing upstream touches. Keep `fork(<area>)` tags when resolving conflicts.
- Area: [docs/fork/README.md](docs/fork/README.md)

### Shy layers and the Controls view (since 2026-12-08)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: a button beside the Layers panel's type menu ("All") switches the list between Standard
  and Controls. Controls keeps only the layers themselves (thumbnail and name): the right side
  (lock, kind, effects, blend icon) and effects lists go, and the eye column holds a Shy switch
  instead of the eye. In Standard, a shy layer (and everything inside a shy group) folds into a
  thin line; consecutive shy layers share one line; a click on the line unfolds them (for the
  session) and a click folds them again. Searching or filtering shows shy layers as usual. Shy
  never changes visibility or rendering; it is undoable, allowed on locked layers, and saved in
  the native file (not in PSD).
- Why: Magnus (2026-12-08): After Effects-style shy to tidy a big stack without changing what
  shows; the Controls view is meant to get more per-layer switches later.
- Files: `crates/doc/src/lib.rs` (`Layer::hr_shy`), `crates/format/src/manifest.rs` +
  `convert.rs` (`hr_shy`, default false), `crates/engine/src/cmd/hr_shy_cmds.rs` (new,
  `layer.setShy`, registered in `cmd.rs`), `crates/ui-egui/src/panels/hr_layers_controls.rs`
  (new: view button, switch column, shy lines), `// fork:` lines in `panels/layers.rs` (row
  loop), `panels/layer_row.rs` (eye column / indicators), `panels/hr_layers_finder.rs` (button
  on the Finder line), `state/panel_state.rs` (`hrControls`), `hr_labels.rs` (aliases).
- On sync: a new `Layer { .. }` literal upstream needs `hr_shy: false`. If upstream reworks the
  Layers row loop or row layout, keep the shy fold before each row and the Controls branches.

### Effects ignore artboard edges (since 2026-12-08)
- What: Bevel & Emboss has a checkbox "Ignore Artboard Edges" (on by default, also for existing
  and opened bevels). Where a layer is cut off by the canvas (the artboard), that edge is no
  longer bevelled: the effect's shape carries on past the canvas (each pixel outside takes the
  nearest canvas pixel), so only edges that show on the artboard get a bevel. Off = upstream's
  behaviour. Param `ignoreCanvasEdges` on `bevelEmboss` (Properties, effect window, automation).
- Why: Magnus (2026-12-08): a vector shape running past the artboard got an emboss along the
  artboard's edges; "the canvas should not define an end, only what actually shows".
- How: doc field `Bevel::ignore_canvas_edges` (`serde(default = "yes")`) and
  `Effect::ignores_canvas_edges` (the one place to add the setting to another effect: Inner
  Shadow, Inner Glow, Stroke and Satin read the same shape). compose `effect_shape` wraps the
  shape in `hr_canvas_edges::extend_past`, which every path goes through: CPU compositor, the
  live Effects stack (`style_stage_in`, one effect per render) and the GPU (`layer_shape`). GPU:
  the flag is in `fx::shape_key`/`group_key`, and shape damage on the canvas edge is grown past
  it (`hr_canvas_edges::grow_damage` in `fx_passes.rs`). On the legacy fixed-order list, a bevel
  with the setting extends the shape for the layer's other effects too.
- Files: `crates/compose/src/hr_canvas_edges.rs` (new, with tests), `// fork:` lines in
  `crates/doc/src/effects.rs`, `crates/compose/src/extents.rs` (`effect_shape`), `lib.rs`,
  `crates/gpu/src/fx.rs`, `crates/gpu/src/fx_passes.rs`, `crates/engine/src/layer_style.rs`
  (default, params doc, `overlay_bevel`), `crates/ui-egui/src/dialogs/layer_style.rs` (spec row,
  `values_of`); `ignore_canvas_edges` in every `Bevel { .. }` literal (`true` in the app and PSD
  import `io/effects_map.rs`, `false` in upstream's tests so their oracles are unchanged).
- 2026-12-08 (Magnus: "no effect on or off"): his Vector layer's remaining edge came from Inner
  Glow. Inner Shadow, Inner Glow, Satin and Stroke got the same checkbox (on by default):
  `FxCommon::ignore_canvas_edges` (`serde(default = "yes")`, `FxCommon::new` sets it), param
  `ignoreCanvasEdges` in `overlay_common`, `Effect::has_canvas_edge_setting` picks where the
  dialog shows it (`values_of`). Upstream tests using `FxCommon::new` now have it on: a test
  whose layer touches the canvas edge with one of these may need `ignore_canvas_edges: false`.
  Test: `crates/engine/src/cmd/fx_layer_cmds/hr_canvas_edges_tests.rs` (pixel and Vector layer).
- On sync: a new `Bevel { .. }` or `FxCommon { .. }` literal from upstream needs the field. If upstream changes
  `effect_shape` or the GPU shape damage, keep the wrapper and the damage growth. The free
  Transform preview (`tools/transform_fx.rs`) builds its own shape and still shows the edge while
  dragging.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Artboards work like canvases (since 2026-12-08)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: an artboard is a Photoshop canvas, and you can have many. Nothing lives outside an
  artboard: a layer that ends up on the top level (Layers panel, an older file, a command) joins
  the board it lies on, overlaps most or is nearest to, without moving. A layer belongs to its
  board: moving, transforming or nudging it never changes board, however far it hangs past the
  edge (the board clips it, so what you see in a board is what renders and exports). Only a
  Move-tool drag released with the pointer over another board moves it there (the pointer
  decides, not the layer's centre), and while you drag over another board it gets an accent
  outline as a warning. Edit › Paste goes to the selected (active) board (2026-12-08, Magnus:
  "Ctrl+V must paste into the selected artboard"; before: the board at the view centre),
  keeping its spot when it lies on that board, else centred on it; Paste in Place
  joins the board it lies on. Delete Artboard deletes the board with its layers (one undo step;
  before, the layers stayed on the pasteboard). "Outside Artboards" in the Artboards panel no
  longer appears, since nothing is outside.
- Why: Magnus (2026-12-08): "everything should be in artboard A, B or another"; layers jumping
  between A and B by their centre made boards feel broken; he wants to nudge a layer near the
  next board without it hopping over.
- How: one rule in `hr_model` (engine): `settle_if_enabled` no longer re-homes moved layers by
  centre; it puts pastes/places on the board in view (`into_board`, `view_board`, the UI's
  `note_view_centre`) and gives loose layers a board (`adopt_loose`, `owner_for`, also in
  `ensure` on open). `layer.translate` takes `at` (pointer at release); with the model on,
  `nest` uses `drop_board`/`board_at` and `nest_into` (moves.rs) instead of centre auto-nesting.
  Clipping to the board was already upstream's compositor (`composite_artboard`).
- Files: `crates/engine/src/cmd/artboard_cmds/hr_model.rs`, `// fork:` lines in
  `layer_multi_cmds/moves.rs` (`nest_into`, `nest_with`, translate's nest), `layer_multi_cmds.rs`,
  `cmd.rs` (translate params doc), `artboard_cmds.rs` (delete spec); ui-egui
  `canvas/move_ui.rs` (`finish` passes `at`, `drop_target`), `canvas/gesture.rs`,
  `canvas/paint.rs` (outline), `menus/invoke.rs` (paste notes the view centre). Test:
  `crates/engine/tests/hr_artboard_membership.rs`.
- On sync: if upstream changes `auto_nest` or `layer.translate`'s nest, keep `nest_with`'s picker
  and the `drop_board` branch. With the model off (tests, CLI) upstream's behaviour is unchanged.
  Not covered yet: a move made with Free Transform's box stays on its board (no pointer rule).
- 2026-12-12 (Magnus, feature review: yes): a drag inside the Free Transform box released over
  another board takes the layers there too, as a Move drag does. The box remembers where the last
  drag inside it ended (`tools/transform_tool/hr_board_drop.rs`, hook in `pointer.rs`), the commit
  sends it as `edit.transform`'s `at` (`commit.rs`), and `transform_cmds.rs` `transform_doc` ends
  with `hr_model::drop_board` + `nest_into`. Handle drags and a release off every board keep the
  board. On sync: keep the `at` hook at the end of `transform_doc` and in the commit params.

### Feature names and search aliases (since 2026-12-08)
- Area: [docs/fork/search-names.md](docs/fork/search-names.md)
- What: one row per feature in `FEATURES` (`crates/ui-egui/src/hr_labels.rs`): command id, the
  name Magnus sees when it differs from the code's label, and search aliases (other apps' names:
  Camera Raw Filter, Layer Style, Refine Edge, Canvas Size, Trim Paths, Repeater…). A renamed
  label is renamed by id in menus and Search and as text elsewhere (Layers rows, dialog titles),
  unless several commands share it. Search (Ctrl+Space) also matches aliases and upstream's own
  `SEARCH_KEYWORDS`, an exact alias ranks like an exact name (above loose letter matches), and in
  English it now shows Magnus's names (it showed the code label). The vector effects are one list,
  `panels/hr_vector_fx_list.rs` (command id, icon, menu group; no names): the Effects menu's Vector
  Effects tab and the Layers icons read it, separators come from the groups. A vector effect's
  History name is made from its label (`more_spec!`), so a name is written once. Standing rule in
  `FORK.md`.
- Why: Magnus wants a name in one place, renames in chat, and Search to find things by the names
  other apps use.
- Files: `ui-egui`: `hr_labels.rs`, `dialogs/hr_palette.rs` (`Entry::aliases`, `score_entry`,
  English names via `tr_id`), `panels/hr_vector_fx_list.rs` (new), `panels/hr_vector_fx_ui.rs`,
  `panels/hr_vector_fx_more_ui.rs` (their tables removed), `menus/hr_effects_tabs.rs`; engine
  `cmd/hr_vector_fx.rs` (`more_spec!`). `FORK.md`, `GLOSSARY.md`, `COMPONENTS.md`.
- Tools (2026-12-12): tool rows read their aliases by `tools.select.*` id (rows in `FEATURES`:
  Selection Tool, Pan, Rotate Canvas, AI Remove…), show the key set in Keyboard Shortcuts, and a
  pick switches tools through `tool_memory::select` like the toolbar.
- On sync: if upstream extends `SEARCH_KEYWORDS`, Search picks it up by itself. If upstream gives
  its search aliases, keep ours in `FEATURES` and add theirs.

### Smart Glow (since 2026-12-08)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: Effects › Stylize › Smart Glow (Pixel Effects tab; live like every filter, so it works on
  pixel, Vector, type and group layers). Light from an emissive surface, like a 3D renderer's
  compositor glare: **Style** Bloom (hot and tight near the source, fading wide and smooth) or Fog
  Glow (a very wide haze), **Glow From** (the layer's shape, or its bright areas with
  **Threshold** and a soft-knee **Softness**), **Size** (reach in pixels), **Strength** (0–2000 %,
  above 100 the source acts brighter than white so the core runs to white), **Color** + **Tint**
  (0 = the light keeps the source's own colours) and **Light Over Shape** (off: glows only round
  the shape, behind it). Strength by area is painted in the effect's own mask. Outer Glow is
  unchanged.
- How: `Look::SmartGlow` in `hr_looks/glow.rs`. Emission in linear light, an energy-conserving blur
  pyramid (4×4 [1 3 3 1] downsample, bilinear + tent upsample, levels summed at equal weight for
  Bloom, wide levels weighted up ×1.3 per level and size ×2 for Fog Glow) on a ≤1024 px copy
  (`prepare`); the finest level is blurred per tile from the real pixels. The light is added, and
  linear values past white run to white keeping their hue. Defaults: Bloom, Shape, size 80,
  strength 600, tint 0.
- 2026-12-08 rework: the first version (core/halo/bloom, heat, screened in display space) did not
  look like Blender's Bloom / Fog Glow on emission, which Magnus wanted. Old saved `spread` is read
  as `size`; old `core`/`bloom`/`heat` are ignored.
- Why: Magnus uses glow a lot and wanted a modern one for pixel and vector work.
- Files: `crates/algo/src/hr_looks/glow.rs` (new), `hr_looks/mod.rs`; engine `hr_looks_cmds.rs`;
  ui-egui `menus/items.rs` (`PLACE_AFTER`), `hr_labels.rs` (aliases).
- 2026-12-17: renamed **Glow** (search no longer finds "Smart Glow"; the command id stays
  `filter.stylize.hrSmartGlow`), and three styles added: **Streaks** (rays out of every bright
  point; **Rays** 2 = one anamorphic line, 4 = a cross, 6–8 = a star; **Angle**; Size = ray
  length; drawn on a ≤1536 px copy as one-sided exponential streaks built in log2(length)
  doubling passes, 30 % of the light stays a tight core), **Diffusion** (the pyramid's light
  screened over the picture: a soft mist that never burns to white; Strength 600 screens
  the light in once) and **Film Halo** (halation: light from the source's brightness, tinted film red
  #ff4514, Tint moves it toward Color). The old `spread` fallback is gone (Magnus: stop keeping
  old things). Why: the 2026-12-17 effects research (halation and star/streak glows are the
  big 2026 film-look trend; Camera Raw Glow, Blender Glare, Resolve Film Look Creator), built
  as modes of one Glow (same concept, same code).
- 2026-12-17 (later): a full pass after Magnus showed the old defaults washing a normal photo
  to white. **Glow From** is now Bright Areas (default) or Whole Layer; the Whole Layer light
  is what Smart Glow always did. Defaults Threshold 85, Size 60 (range 1–500, Fog Glow no
  longer doubles it), **Strength 0–400 %, 100 = a natural glow** (gain per Glow From and
  Style: bright areas 1.5, whole layer 6, Film Halo 3, Diffusion 1.2, tuned on renders of a
  photo and a neon test). Diffusion now softens the whole picture by brightness (no Glow From
  or Threshold); Film Halo always glows from the highlights (no Glow From). The form shows only
  the fields the Style uses (`panels/hr_glow_ui.rs`: Rays/Angle for Streaks, Threshold/Softness
  for Bright Areas, Light Over Shape for Whole Layer). Saved Glows with the old `shape` or
  large strengths open with the new meaning (no conversion kept).
- On sync: nothing upstream knows about it.

### Section headers with on/off (since 2026-12-08)
- What: a folding group of effect settings can carry a check box in its header that turns the
  whole group off (its controls dim, its values stay). Lens Flare's panel is regrouped this way
  (Magnus picked the layout 2026-12-08): Size, Intensity and Angle stay on top under Lens and
  Tint; then **Glow** (Glow, Halo, Softness; open by default), **Starburst** (Starburst, Starburst
  Size, Rays, Irregularity), **Ghosts** (Ghosts, Ghost Count, Ghost Size, Coating, Coating Shift,
  Chromatic Aberration), **Streak**, **Aperture** (Aperture Blades, Blade Roundness; off = round),
  **Lens Dirt** and **Light from Image** (its box replaces the old "Flares from bright parts of the
  image" check box). Off: Glow zeroes glow and halo, Starburst zeroes starburst and rays. A flare
  saves the groups that are off as `"off": [...]` (left out when empty, so older files load
  unchanged).
- Why: Magnus wants a quick way to switch a whole part of an effect off and back on without
  losing its settings, and controls that belong together side by side; other effects with
  groups should reuse the same header.
- Files: `crates/ui-egui/src/widgets/hr_section.rs` (new: `toggle_section`), `widgets.rs` (mod
  line), `dialogs/hr_flare_pins.rs` (`body`, `part_section`, `image_light`),
  `crates/algo/src/hr_flare.rs` (`HrFlarePart`, `off`, `is_on`, `set_on`, `lit` called in `prep`),
  `crates/engine/src/filters_ext.rs` (params doc).
- On sync: upstream has no Lens Flare of this kind; nothing to merge. If upstream adds its own
  folding-section widget, consider moving `toggle_section` onto it.

### Effect renders show no progress dialog (since 2026-12-08)
- What: re-rendering an effect (Lens Flare's values, a slider in Properties, Show/Hide, reorder,
  an Effects-menu effect, Liquify/Filter Gallery OK on an effect) no longer pops the modal
  "Edit Effect…" progress dialog over the image. Progress and Cancel show only in the canvas info
  pill (it stays visible even when the pill is folded to the zoom); Esc still cancels. One rule in
  `jobs_ui`: every job whose command is `filter.*` or `layer.smartFilter.*` is shown like a place.
  When the info pill is hidden (Screen Mode, status bar off), the dialog still shows, so progress
  is never invisible. In Properties, an edit made while the last render runs waits for it and
  then applies the newest values (it used to be refused with a "still running" message).
- Why: Magnus works on the image while effects render; the dialog flashed up, got in the way, and
  duplicated the pill's progress bar. Same behaviour for every effect, not per effect.
- Files: `crates/ui-egui/src/jobs_ui.rs` (`progress_in_canvas`, `is_effect_render`, replaces
  upstream's `place_uses_status_bar`; fork comment in `dialog`), `panels/hr_fx_props.rs`
  (`wait_for_render`).
- On sync: if upstream changes `dialog`'s skip rules or `place_uses_status_bar`, keep effect
  commands out of the modal. Other long jobs (Content-Aware Fill, saves in the foreground, …)
  keep upstream's dialog.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Copy Full Layers (since 2026-12-08)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Edit › Copy Full Layers (Ctrl+Alt+C, also in the layer right-click menu next to a new
  plain Copy row) copies the selected layers whole, with everything they hold: art moved past
  their artboard's edge or off the canvas is kept, not cut. Hidden layers among several stay
  hidden; a pixel selection is ignored. Paste recreates the layers as Copy does. Artboard Size
  lost its Ctrl+Alt+C (Magnus picked this 2026-12-08); it stays in the Image menu and Search.
- Why: Copy (Ctrl+C) gives what the canvas shows; Magnus also needs the full element when he has
  moved it partly outside a board and wants to use it elsewhere.
- Files: `crates/engine/src/cmd/edit_cmds.rs` (`copy_full`, `unclipped` flag on
  `shown_in_place`, `edit.copyFullLayers` spec), `crates/ui-egui/src/menu_catalog.rs` (Edit row,
  Artboard Size shortcut), `panels/layer_menu_ui.rs`, `app/commands.rs` (OS clipboard mirror),
  shortcut test in `input/shortcut_dispatch/tests.rs`; test
  `copy_full_layers_keeps_art_past_the_board_edge` in `edit_cmds/tests.rs`.
- On sync: if upstream adds a Cmd+Alt+C binding or changes `copy`, keep Copy Full Layers on its
  own command rendering in place with the ancestor boards turned into plain groups.

### Copying layers copies what the canvas shows (since 2026-12-08)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Copy with several layers selected (or a group, fill or other layer without pixels of its
  own) puts on the clipboard what those layers show on the canvas: still inside their artboard
  (cut at its edge), under their groups' opacity and blending, and with a hidden layer among them
  left hidden. The board's own background is left out unless the board itself is copied. Paste
  still recreates the layers whole, as before.
- Why: copying from the Layer Stack gave a picture twice the board's width (art past the edge)
  with hidden layers showing, not what Magnus saw.
- Files: `crates/engine/src/cmd/edit_cmds.rs` (`shown_in_place`, the `(None, Some(_))` arm of
  `copy`, `// fork:` lines); test `several_layers_copied_from_a_board_show_what_the_canvas_shows`
  in `edit_cmds/tests.rs`.
- On sync: if upstream changes how `copy` renders whole layers, keep rendering them in place in
  the stack (board clip, hidden stays hidden) for the clipboard pixels.

### Effects menu layout (since 2026-12-09)
- What: the Effects menu (and the Layers panel's Add Effect menu, which is now the very same menu)
  has a search field on top, focused as it opens, that finds effects in both tabs ("Vector ›
  Trim Path", "Light › Rim Light"); while typing, the results replace the tabs. The tabs are called
  **Pixel** and **Vector**, and the one that opens follows the active layer (Vector layer → Vector).
  The Pixel tab is sorted by what an effect does: Last Effect, then Layer Styles (the ten layer
  effects + Blending Options; Magnus's name, kept by `hr_labels::exact`; first Shadow & Glow; Layer › Effects keeps them too), Blur (Blur Gallery folded in),
  Sharpen (+ High Pass), Light (Lens Flare, Rim/Volumetric Light, Lighting Effects, Relight, Smart
  Glow), Distort (+ Liquify, Offset), Stylize, Retro, Pixelate, Noise, Generate (Clouds, Fibers,
  Flame, Tree, Picture Frame), Correct (RAW Develop, Lens Correction, Adaptive Wide Angle,
  Vanishing Point, Color to Alpha), Classic (Blur, Blur More, Sharpen, Sharpen More, Sharpen
  Edges, Facet, Fragment, Custom, HSB/HSL, Minimum, Maximum, Video, Filter Gallery, Classic Lens
  Flare), Plug-ins. Other, Render, Blur Gallery and Video are gone as submenus. Convert to Smart
  Object left the Effects menu (every effect is live; Layer › Smart Objects and Search keep it).
- Why: Magnus feared the Pixel tab would fill up; he chose (grill, 2026-12-09) two tabs with
  groups by purpose, old effects in Classic, the same menu in Layers, and a search field.
- Files: `crates/ui-egui/src/menus/hr_effects_layout.rs` (new: `arrange`, groups and moves by
  command id), `menus/items.rs` (one fork line calling it), `menus/hr_effects_tabs.rs` (search,
  tab follows layer, `content`, `add_effect_menu`), `menus/search.rs` (`help_search` became the
  shared `menu_search` with a `SearchField`; `shown` counts both fields), `menus/bar.rs` (Filter
  branch calls `content`), `menus.rs` (mod lines), `dialogs/layer_style.rs`
  (`show_add_effect_menu` replaces `add_effect_menu`; `ADD_ORDER` shared), `panels/layers.rs`,
  `panels/layer_drag.rs`, `panels/smart_ui.rs` (fork lines call it), `menus/tests.rs` (Color to
  Alpha test now checks the groups).
- On sync: upstream's catalogue and engine keep their Filter submenus; a new upstream filter lands
  in its own submenu's group (or keeps an unknown submenu, shown before Classic). Add it to `MOVES`
  if it belongs elsewhere. If upstream changes `help_search`, keep `menu_search` shared (its field
  is vertically centred, fork line).
- Keys (same day): in the Effects menu and the Layers fx menu, ↑ / ↓ move, → opens a group, ← closes
  it, ↩ picks (also a search result picked with ↑ / ↓); with the search field empty ← / → go to
  the menu (`menu_nav.rs` fork lines: `empty_field_shown`, `mark_open`; the fx menu calls
  `Nav::keys` with its own popup as the one top menu).
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Effects menu tabs (since 2026-12-08)
- What: the Effects (Filter) menu opens with two tabs at the top, **Pixel Effects** (the whole
  filter catalogue, as before) and **Vector Effects** (Symmetry, Offset Path and every other live
  vector effect, greyed with a hint unless the active layer is a Vector layer). The tab picked
  last is kept while the app runs; a click on a tab keeps the menu open. Every effect layer kind
  is added from one of the two tabs. The Layers panel's Add Effect menu (fx button, the Effects
  row's +) now lists only the layer styles, Drop Shadow to Pattern Overlay, plus Blending
  Options; its Vector Effects / Pixel Effects submenus, the live-filter list and All Effects are
  gone, and so is the separate vector-effect button in the Layers footer. Stroke and Color Overlay
  still draw as vectors on a Vector layer (decided by the layer, not the menu).
- Why: Magnus wants effect layers in one place (the Effects menu, split in two) and the Layers
  panel's effects to be only the standard layer styles.
- Files: `crates/ui-egui/src/menus/hr_effects_tabs.rs` (new: tabs, vector rows, click), `menus.rs`
  (mod line), `menus/bar.rs` (fork lines: Filter closes on outside clicks, tabs, vector click),
  `dialogs/layer_style.rs` (`add_effect_menu` cut down; `pixel_effect_items`, `all_effects_menu`,
  `LIVE_FILTERS`, `VECTOR_NATIVE_KINDS` removed), `panels/layers.rs` (footer vector button
  removed), `panels/hr_vector_fx_ui.rs` (`menu_items`, `vector_fx_menu` removed).
- On sync: if upstream rewrites `menus/bar.rs`'s popup, put the Filter branch back. The macOS
  native menu has no tabs and still lists the filter catalogue only.
- Layer Styles tab (2026-12-17, Magnus): a third tab, **Layer Styles**, after Pixel and Vector,
  holds Drop Shadow … Pattern Overlay and Blending Options; the Layer Styles submenu left the
  Pixel tab. The rows keep their place in `hr_effects_layout` (Filter › Layer Styles, so Search
  shows the same path); `hr_effects_tabs::content` splits them out by that group. Files:
  `menus/hr_effects_tabs.rs`.
- No "…" (2026-12-12, Magnus: no "…" on effect names, Pixel tab like Vector): while the Effects
  menu draws, `hr_effects_tabs::plain_name` drops a trailing "…" from row names (rows, submenus,
  search results). Hook: one `fork(live-effects)` line at the end of `menus/state.rs`
  `translated_menu_label`. The labels in the catalogue keep their "…".
- One look for effect settings (same feature, Magnus 2026-12-08: Pixel and Vector Effects should
  feel like one program): every number is a slider row (double-click resets), a choice is a dim
  label + dropdown, labels are short Title Case with the same word for the same idea. Pixel side:
  every angle setting shows ° (`angle2`, `rampAngle`, `blurAngle`…, not only `angle`), and a
  numbered setting reads "Angle 2" instead of "Angle2" (`dialogs/filter_dialog.rs`, fork lines
  in `label` and the unit choice). Vector side: `panels/hr_vector_fx_ui.rs`,
  `panels/hr_vector_fx_more_ui.rs`.
- On sync: if upstream rewrites the unit choice or `label` in `filter_dialog.rs`, keep both rules.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Prompts as menu cards (since 2026-12-07)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: the small yes/no questions look like the save prompt: a card in the middle of the window
  with an icon, title and the question, then the answers as menu rows with their key (Enter for
  the default, Esc or a click outside to cancel, D for Delete beside Apply; modal like every other
  dialog since 2026-12-12). Covers a layer or vector mask dropped on the trash (Delete Layer had a
  card until 2026-12-12, but the Layers panel no longer asks, so it was dead code), Delete Anchor Point on a live
  shape (Don't show again), Save's two "Replace?" questions, and the Rasterize question
  (Rasterize, Convert to Smart Object where offered, first on vector layers; R / S keys). They are
  still the same dialogs in
  the UI state, so the control channel, `ui.dialog.confirm`/`cancel` and the prompts' own
  `confirm` code are unchanged.
- Why: Magnus wants one look and one piece of code per concept; these were the last window-style
  questions.
- Files: `crates/ui-egui/src/dialogs/hr_card_prompt.rs` (new: which dialogs, their rows),
  `dialogs.rs` (module and the `hr_card_prompt::show` hook at the top of the dialog loop).
- 2026-12-12: a question longer than the header's one line shows only in full under it (it was also
  shown cut short in the header).
- On sync: if upstream adds a new small confirmation, add it to `hr_card_prompt::card`. If upstream
  changes these prompts' fields (`message`, `choice`, `skip`, `canApply`), update `card`.
- 2026-12-12: one wording: every "Don't show again" box (cards, alerts, TIFF Options, Delete Note)
  shows "Don't ask again", like the Smart Object prompt. One `exact` row in `hr_labels.rs`; the
  code keeps upstream's text. Two kittest label lookups updated (`delete_anchor_live_shape_tests`,
  `tiff_options_tests`).

### Canvas menus use the layer menu (since 2026-12-07)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: right-clicking the canvas with the Move tool, or with a selection tool when nothing is
  selected, shows the Layers panel's own right-click menu for the active layer (same rows, order
  and greying, Copy/Paste/Apply Effects, masks, merge…), then Free Transform, Select All, Reselect,
  Color Range and Load Selection. The Move tool keeps its Layers submenu on top. Without an active
  layer the old short menu (`NO_SELECTION_MENU`) shows.
- Why: Magnus wants one menu per concept: a layer's menu is the same wherever it opens.
- Files: `crates/ui-egui/src/canvas/canvas_tool_menu.rs` (`layer_menu` field, `shown_rows`,
  `layer_menu_rows`; `NO_SELECTION_MENU_SMART` and `smart_layer` removed), `control/inspect.rs`
  (lists `shown_rows`), `panels/layer_menu_ui.rs` (`canvas_entries`, `exists`),
  `transform_type_tests.rs` (literal).
- On sync: upstream's `rows` is unchanged except the Move branch; if upstream adds a canvas row
  for layers, add it to the Layers panel menu instead.

### One label table, glossary and component map (since 2026-12-07)
- Area: [docs/fork/search-names.md](docs/fork/search-names.md)
- What: every display name that differs from upstream lives in one table,
  `crates/ui-egui/src/hr_labels.rs` (whole-string renames like Shape → Vector, the Filter menu
  shown as Effects, Layer Style / Smart Filter → Effects in menus and Search). `GLOSSARY.md` lists
  each concept's UI name, code name and old names; `COMPONENTS.md` lists the shared component to
  reuse for each UI concept. `FORK.md` › Consistency rules tells every agent to use them. Small
  duplicates merged at the same time: one "is this vector?" test
  (`photocraft_engine::hr_vector_layer::is_vector_kind`, was repeated in 6 places), one hex
  formatter (`color_picker_ui::hex` in the Swatch Picker), one icon button and hint for the Stroke,
  Align and Merge Shapes panels (Stroke's buttons grew from 26 to 28 pt to match).
- Why: Magnus renames things in the UI often and wants the app consistent, with one place per
  concept so a change is made once.
- Files: `GLOSSARY.md`, `COMPONENTS.md`, `FORK.md` (new section), `crates/ui-egui/src/hr_labels.rs`
  (renamed from `hr_vector_names.rs`), `lib.rs`, `i18n.rs`, `menus.rs` (`top_title` delegates),
  `menus/items.rs`, `panels/hr_vector_panels.rs`, `panels/hr_stroke_panel.rs`,
  `dialogs/hr_swatch_pick.rs`, `crates/engine/src/hr_vector_layer.rs` and
  its callers. Fixed-meaning colours (layer kind colours) live in
  `crates/ui-egui/src/hr_tokens.rs`, used by `panels/hr_layers_finder.rs`.
- Effects names (later the same day): the menu catalogue (`menu_catalog.rs`), the layer menu
  (`panels/layer_menu_ui.rs`) and the canvas menus keep upstream's text again ("Layer Style",
  "Copy Layer Style", "Rasterize Layer Style", "Disable Smart Filters"…); `hr_labels` shows them as
  Effects (word renames Layer Style/Smart Filter in every English string, whole-string rows, and
  `english_id` for Smart Filter's Blending Options). Only the merge of the Smart Filter rows into
  the Layer Style submenu stays a structural fork edit in the catalogue (`menu_segment` sends the
  engine's Smart Filter commands there too).
- On sync: new upstream strings that Magnus's names replace go in `hr_labels.rs`, nowhere else.

### One mask system (since 2026-12-09)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: two kinds of mask in the UI: **Layer Mask** (every pixel mask: the layer's own, an
  effect's own, the Effects list's) and **Vector Mask**. Selecting any of them shows the same
  Properties section: Density, Feather, Expand, a row of icon buttons (Invert, Disable/Enable,
  Apply, Clear, Delete, Load as Selection; greyed where the kind can't, Apply on effect masks
  stays off so effects stay live), Select and Mask/Color Range for the layer's own mask, and the
  overlay settings (Show Overlay, Overlay Opacity, Overlay Color). A selected mask shows that
  overlay where it hides (red at 50 % by default). The overlay setting is ONE preference
  (`layerMaskOverlay` {color, opacity, show}) for every mask: change it on one, all follow. `\`
  (`layer.toggleMaskOverlay`) now turns it on or off globally (and ends a ⇧⌥ view). Mask
  Options… on effect masks opens Properties. The Effects mask got Density/Feather/Expand (it had
  no Properties) and its Feather/Expand now render.
- Why: Magnus 2026-12-09 (grill-me in thread "Build one global mask system"): one global mask
  system, same view settings everywhere, no separate "Effect Mask" name.
- Files: `crates/ui-egui/src/panels/hr_mask_props.rs` (section, buttons, overlay controls),
  `panels/hr_mask_overlay.rs` (overlay of a selected pixel mask, display only, through the
  rubylith in `canvas/channel_view.rs::ensure`), `tools/hr_vector_mask_view.rs` (vector masks:
  any tool, shared colours), `panels/hr_mask_kit.rs` (`apply`, pub helpers, Mask Options…),
  `panels/properties.rs` (one dispatch), `panels/mask_props_ui.rs` (old layer/vector/effect mask
  sections and `overlay_controls` removed; Invert left the Refine row), `hr_labels.rs` (Effect
  Mask / Effects Mask → Layer Mask; Search name "Show or Hide Mask Overlay"); engine
  `cmd/hr_mask_options.rs`, `layer_mask_props_cmds.rs` (`"mask":"effects"`),
  `mask_view_cmds.rs` (`\`), `smart_cmds/rendering.rs` (Effects mask feather), `prefs.rs`
  (`LayerMaskOverlay::show`; the old `general.vectorMask*Overlay*` prefs are gone, replacing
  "Vector mask overlay controls" below), test `mask_view_cmds/tests.rs` updated to the new `\`.
- On sync: if upstream changes the Properties mask sections, the `\` command or the rubylith,
  keep ours; new mask settings go in `hr_mask_props` for every kind.

- 2026-12-09 (Magnus: "layer mask overlay must work like the vector mask's"): a selected layer
  mask on a layer with pixels of its own (pixel, type, smart, Vector) no longer shows a flat
  rubylith over the hidden part; like a vector mask, the hidden pixels are drawn tinted in the
  overlay colour under the layer and the visible part keeps its colours. One view for both:
  `tools/hr_vector_mask_view.rs` (`Ghost.pixel` lifts only the selected mask from the tinted
  duplicate; `shows_pixel_mask`), and `hr_mask_overlay::auto_view` steps aside for those layers.
  Adjustment/group layers and effect masks keep the rubylith (nothing of theirs is hidden). On
  sync: keep both checks.

- 2026-12-10 (Magnus: layer mask overlay showed white holes while painting and red squares
  after each stroke): during a brush stroke the canvas showed the live stroke's document without
  the overlay, and the commit repainted only the stroke's last steps with it. The live stroke now
  gets the same overlay (`canvas/display.rs`, under the stroke's own key, so damage tracking still
  repaints only what the brush touched), and the tinted duplicate keeps one id per layer
  (`Ghost::build`) so the GPU keeps its textures between steps. On sync: keep the fork block in
  `display_doc`'s live-stroke branch.

- 2026-12-12 (J9 tests): while a mask is shown on its own (⌥-click, gray) or as the ⇧⌥ rubylith,
  the tinted copy is not added (`hr_vector_mask_view::ghost` returns `None` when the document has a
  `channel_view.layer_mask`): that view draws the mask itself, the copy tinted it twice in overlay
  mode and changed the shown layers, so every brush step re-uploaded the whole mask view
  (`canvas::tests::mask_view_uploads_each_live_stroke_before_release`).

### No default mask on adjustment layers (since 2026-12-10)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: a new adjustment layer (Curves, Levels, Hue/Saturation…) gets no layer mask unless a
  selection or path is active (those still become its mask). The effects inside an Adjustment
  Layer keep their mask from the start; the AE-style Adjustment Layer itself gets none since
  2026-12-17 (Magnus: "Adjustment Layer gets a layer mask on spawn, drop it"). Layers panel › Panel
  Options has "Use Default Masks on Adjustment Layers" (off) to bring Photoshop's white mask back.
- Why: Magnus 2026-12-10: "only Effect layers and the effects inside them get a mask from the start".
- Files: engine `cmd/adjust_params.rs` (`useDefaultMasksOnAdjustmentLayers` in
  `ui.layersPanelOptions`, default true so the engine/CLI and upstream tests keep Photoshop's
  behaviour), test in `engine/src/tests.rs`; ui `state/panel_state.rs`
  (`hr_masks_on_adjustment_layers`, default false), `panels/layers_panel_ui.rs` (checkbox),
  `app.rs` (writes the options at start when preferences are saved, so the engine sees the off
  default).
- On sync: if upstream changes `new_adjustment` or the panel options, keep the option read.

### Mask colours (since 2026-12-09)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: whenever a pixel mask becomes the target (layer mask, an effect's own mask, the
  Effects mask), the colours reset to black foreground, white background; he can pick others
  while there, but the next mask starts at black/white again (also when moving straight from one
  mask to another). Leaving the mask brings back the colours he had before. D on a mask gives
  black/white. Upstream (Photoshop, #2166) remembered a separate mask pair starting at
  white/black.
- Why: Magnus 2026-12-09.
- Files: engine `doc_state.rs` (`MASK_COLORS` black/white, `target_mask` always starts there,
  `reset_mask_colors`), `crates/ui-egui/src/app/targets.rs` (`sync_mask_targets`,
  `targeted_pixel_mask`, `MASK_KEY`), tests in `engine/src/tests.rs` and
  `prefs/prefs_ui/tests.rs` updated to the new behaviour.
- On sync: if upstream changes `target_mask` or the mask colour pair, keep the reset.

### One mask behaviour everywhere (since 2026-12-07)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: every mask in the Layers panel (layer mask, vector mask, an effect's own mask, the
  overall Effects mask; on any layer kind: pixel, group, Vector, Smart, adjustment) behaves the
  same. One right-click menu for all (Disable/Enable, Delete, Clear, Apply or Rasterize, Invert,
  Add/Subtract/Intersect Mask with Selection, Mask from Selection, Select and Mask…, Apply Filter
  to Mask, Mask Properties…, Mask Options…; what a kind can't do is greyed, never left out). Same
  clicks: click targets, ⇧ disables, ⌥ views alone (⇧⌥ overlay), ⌘ loads the selection,
  middle-click deletes/clears. Same drawing (red X when off, purple outline when targeted). Same
  drag and drop: drag any mask onto another layer (or onto a mask thumbnail or an effect row) to
  move it, ⌥ copies; drop on the trash removes it. Vector masks can now be dragged between layers
  (they could not). Deliberate differences: a vector mask is a path (no grayscale view, no Select
  and Mask/filters, only to vector-mask places); effect masks and the Effects mask always exist,
  so they Clear instead of Delete.
- Why: Magnus: dragging a vector mask didn't work, and masks behaved differently everywhere; the
  app must use one code path so it stays consistent.
- Files: `crates/ui-egui/src/panels/hr_mask_kit.rs` (menu, clicks, drawing, drag and drop);
  engine `crates/engine/src/cmd/hr_mask_transfer.rs` (`layer.mask.transfer`, `layer.mask.selection`);
  `mask_view_cmds::viewed_mask` also shows an effect's mask and live layers' Effects mask; thin
  `// fork:` hooks in `panels/smart_ui.rs`, `layer_drag.rs`, `layer_row.rs`, `layers.rs`,
  `layer_menu_ui.rs` (`show_mask`/`show_vector_mask` delegate), `mask_thumbs_ui.rs`
  (`click_command` delegates). Replaces the separate effect-mask menus and the "Vector mask menu"
  entry below.
- On sync: if upstream changes the layer-mask menu or mask drag (#10485, #4575), keep ours and
  add any new item to `hr_mask_kit::menu` for all kinds.
- 2026-12-12: Mask Options… opens Properties for every mask kind, the layer mask too (it opened
  upstream's Layer Mask Display Options dialog, the only exception). `hr_mask_kit::menu`; the
  upstream test in `panels/layer_menu_ui/tests.rs` now checks that no display-options dialog
  opens. The dialog still opens from the Channels row (double-click the layer mask channel).
- 2026-12-12: one name in menus and History too: Layer › Effects shows "Delete / Disable Layer
  Mask of All Effects" (was "… Shared Effects Mask", `hr_labels.rs` `exact`), and the History
  steps say Layer Mask: our `fx_layer_cmds/hr_free_order.rs` ("Delete Layer Mask", "Layer Mask
  Options", …), the `fx_layer_cmds.rs` label "Edit Effect's Layer Mask", and two `fork(masks)`
  lines in upstream's `smart_cmds.rs` (`edit_filters` names). On sync: keep those two names.

### Imagine icon on .pcraft files (since 2026-12-15)
- What: at its first start after this update, the app registers `.pcraft` for the current
  Windows user (`HKCU\Software\Classes`, no admin): file type `Imagine.Document` with the app
  icon (`app\current\photocraft.exe,0`) and open command (`photocraft-hr.exe "%1"`), plus
  `Applications\photocraft-hr.exe` with the same icon and the name "Imagine", since an earlier
  "Open with" choice of the launcher wins over the file type. Then it tells Explorer the
  associations changed (SHChangeNotify through PowerShell). Runs once (marker
  `file-type-pcraft-v1` in the update home); bump the marker to rerun.
- Why: Magnus saw .pcraft files with a blank icon and "Opens with photocraft-hr".
- Files: `crates/ui-egui/src/hr_update/file_type.rs` (new), `hr_update/mod.rs` (`mod file_type`
  and one `// fork(updater):` spawn in `from_env`).
- On sync: nothing upstream touches; if upstream adds its own installer file association, keep
  ours for the launcher (it points at the update home, which upstream's installer does not know).
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### One Imagine window (since 2026-12-07)
- What: files opened from Explorer (double-click, Open with, drag onto the shortcut) while
  Imagine runs open as new tabs in the running window, which comes to the front, on both
  channels. Upstream's single-instance (`single_instance.rs`) does the hand-over; we only change
  where its lock lives: under the update home (`%LOCALAPPDATA%\PhotoCraftHR\instance`) for every
  build the launcher starts, instead of the settings folder. The launcher's `--new-instance` after
  an update is ignored there (the old app has closed by then; a launch that meets a closing one
  waits and becomes the primary), so the build an update starts also receives files. A file
  opened straight on `app\current\photocraft.exe` is handed to `photocraft-hr.exe` first, so it
  gets the channel's settings and the same lock.
- Why: Magnus wants one Imagine open at all times. Before, Experimental (`PHOTOCRAFT_CONFIG_DIR`
  set) skipped single-instance, every update restart used `--new-instance`, and a direct
  `photocraft.exe` launch used Stable's folder, so each opened file got its own window.
- Files: `apps/photocraft/src/hr_instance.rs` (new), `apps/photocraft/src/main.rs` (`// fork:`
  lines at `mod hr_instance`, before `launch_args::parse`, and in `claim_single_instance`).
- On sync: if upstream changes `claim_single_instance` or `LaunchContext`, keep the lock folder
  from `hr_instance::lock_dir()` and the two overrides. Drop ours if upstream gains a configurable
  lock folder.
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### Free Transform opens fast on large layers (since 2026-12-07)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: the Free Transform preview reads the layer about one tile row (256 pixel rows) at a time
  instead of one pixel row at a time, so each tile is read once instead of up to 256 times. The
  preparing job logs how long it took (`Free Transform prepare took …`, a warning from 1 s).
- Why: Magnus waited 30+ s on "Preparing Free Transform – Reading the layer" for a 4096 × 4096
  layer. In the cloud the same read takes about half a second, so the slow part on his PC was the
  repeated tile access (contended tiles or tiles coming back from the scratch disk); the log line
  shows it if it still happens.
- Files: `crates/ui-egui/src/tools/transform_tex.rs` (`read_surface`, `// fork:` comment and the
  test `grouped_reading_keeps_every_row_in_place`), `crates/ui-egui/src/tools/transform_tool/begin.rs`
  (`// fork:` timing in `prepare`).
- On sync: if upstream changes `read_surface`, keep reading whole groups of rows per task (one
  `read_rgba8_into` per group); drop ours if upstream already reads by tile rows. The timing lines
  can go if upstream adds its own.

### Distortions centred on their layer (since 2026-12-15)
- What: live Twirl, Pinch, Spherize, Zig Zag, Polar Coordinates and Radial Blur start at the
  centre of their layer, sized to it, with a centre handle on the image and Radius X/Y; old saved
  ones move to the layer's centre once.
- Why: they centred on the canvas/artboard, so on a small layer they did nothing visible
  (Magnus chose: all, old files too).
- Files: `crates/engine/src/cmd/hr_fx_centre.rs` (new), `smart_cmds/rendering.rs` (`bounds_for`),
  `fx_layer_cmds/hr_live.rs` (`settle_all`), `hr_flare_follow.rs` (radius scales),
  `filters.rs`/`filters_ext.rs` params docs, `ui-egui/src/dialogs/filter_dialog.rs` (defaults).
  `// fork(pixel-effects)`.
- On sync: if upstream gives these filters their own centre params, map them onto
  `centerX/centerY` and drop ours.

### Effect fixes from the 2026-12-15 rating (since 2026-12-15)
- What: Outer/Inner Glow Jitter works (gradient glows scatter their colours); Stroke no longer
  offers Overprint (kept in files, no visible effect); Blur, Blur More, Sharpen, Sharpen More,
  Sharpen Edges, Despeckle and the classic Lens Flare left the Effects menu and Search (old files
  still render them); Clouds, Difference Clouds, Fibers, Tiles and Pointillize show colour swatches
  instead of hidden values; Iris Blur's radius no longer scales like a pixel size; Progressive
  Blur has start/end handles on the image; Adaptive Wide Angle re-opens its window on
  double-click and updates the same effect; Picture Frame, Tree and Flame stay live Effects on
  Vector layers, shapes, type and Smart Objects; Roughen keeps its wiggle when one segment is
  reshaped; Shear's curve has an editor (replaces the Amount slider); Lighting Effects can hold
  several lights (chips pick which one the fields and handles edit); High Pass blurs like
  Gaussian Blur (box passes for wide radii) and Ripple re-renders only around an edit; Lattice
  Warp's shapes follow while a point is dragged; Twist has a centre and Repeat (Radial) a circle
  handle on the image; Scale Effects and Image Size › Scale Styles also scale live pixel effects'
  sizes (blur radius, distance…), not only Layer Styles; Rim Light and Volumetric Light keep up
  to 8 subject/depth answers and reuse them after small edits (no model re-run per dab).
- Why: Magnus's effect rating (report 2026-12-15): settings that did nothing or were hidden, and
  effects that duplicate better ones.
- Files: `crates/compose/src/effects/paint.rs` (`paint_glow` jitter), `crates/gpu/src/plan/planner.rs`
  (jittered glow falls back to CPU), `ui-egui/src/dialogs/layer_style.rs` (spec),
  `ui-egui/src/menus/hr_effects_layout.rs` (`REMOVED`), `ui-egui/src/dialogs/hr_json_colour.rs`
  (new) + `filter_dialog.rs` arm, `engine/src/cmd/hr_flare_follow.rs`,
  `ui-egui/src/panels/hr_fx_handles.rs` (Progressive), `dialogs/wide_angle_ui.rs`
  (`open_smart_filter`) + `panels/smart_ui.rs`, `engine/src/cmd/render_cmds.rs` (`draw`),
  `engine/src/cmd/hr_vector_fx_more_paths.rs` (`roughen`), `ui-egui/src/dialogs/hr_shear_curve.rs`
  + `hr_lights.rs` (new; arms in `filter_dialog.rs`), `algo/src/distort2.rs` (`shear_curve_at`),
  `algo/src/sharpen.rs` (`high_pass`), `algo/src/lib.rs` (Ripple halo),
  `ui-egui/src/panels/hr_vector_fx_more_ui.rs` (lattice drag), `panels/hr_vector_fx_points.rs`
  (new), `engine/src/cmd/hr_vector_fx_more.rs` (`Twist::center`),
  `fx_layer_cmds/hr_stage_ids.rs` (`scale_live_effects`), `hr_live_draft.rs` (`Scaler::scale_by`),
  `ui-egui/src/dialogs/filter_dialog.rs` (`scale_params_by`), `algo/src/hr_looks/guide.rs`
  (`thumb`, `Answers`) + `volumetric.rs` (depth kept). `// fork(live-effects)`,
  `// fork(pixel-effects)`.
- On sync: if upstream implements jitter or overprint itself, drop ours; if it removes or renames
  one of the hidden commands, drop it from `REMOVED`.

### Lens Flare (since 2026-12-07)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: Filter › Render › Lens Flare… (and the Add Effect menu) is a new live effect with any
  number of flares, edited on the image like Field Blur: click adds a flare, drag moves it (Alt
  copies), the dashed circle sizes it, the small ring sets intensity (one turn = 300 %), the square
  turns rays/streak/ghost shapes (Shift snaps 15°), the diamond is the optical centre the ghosts
  line up through. Per flare: lens preset (Zoom, 35mm Prime, 105mm Prime, Anamorphic with a blue
  streak), tint, size, intensity, angle, glow, rays, ghosts, streak, halo, chromatic aberration,
  softness. Works on empty layers (the light becomes the layer's pixels) and Adjustment Layers.
  Upstream's Photoshop-matched
  single flare stays as "Classic Lens Flare…". In the live effect's window a render landing
  mid-drag no longer resets the form (`panels/hr_fx_props.rs` keeps the fields while the pointer
  is down, and keeps `__selected` on a re-read); this also helps Blur Gallery pins.
- Why: Magnus wants After Effects-style flares he can place and scale, without
  destructive filters.
- Files: `crates/algo/src/hr_flare.rs` (renderer, presets; `FilterParams::HrLensFlare`),
  `crates/engine/src/filters_ext.rs` (`filter.render.hrLensFlare`), `crates/ui-egui/src/dialogs/hr_flare_pins.rs`
  (canvas handles + settings, reached through `// fork:` early returns in `dialogs/blur_pins.rs`),
  `panels/hr_fx_props.rs`, `dialogs/layer_style.rs` (`LIVE_FILTERS`), `menus/items.rs`
  (`PLACE_AFTER`), `menu_catalog.rs` (classic row renamed).
- On sync: if upstream changes `blur_pins.rs`, keep the early returns to `hr_flare_pins`. If it
  renames or changes `filter.render.lensFlare`, only the "Classic" catalogue label is ours. New
  `FilterParams` matches in `crates/algo/src/lib.rs` need the `HrLensFlare` arm.
- Later the same day:
  - Tools off while the window is open: with the live effect's handles on the canvas, the active
    tool (Move etc.) gets no canvas presses; pan and zoom still work (`// fork:` in `canvas.rs`,
    `canvas_handles_active`).
  - Scale from the circle: dragging the dashed circle or its four round handles scales the flare
    by the drag distance (Shift: 10 % steps).
  - Follow the layer: flares, the optical centre and Blur Gallery pins (and other live effects'
    centre/light/end points) move, scale and turn when their layer is moved, scaled or turned.
    `crates/engine/src/cmd/hr_flare_follow.rs`, called after each edit in `session/execute.rs`;
    reads the layer's non-destructive transform (exact), else its content box (a move, or a
    uniform scale for non-pixel layers). Canvas-size changes are left alone.
  - Realism (Magnus picked all four after research; clean-room, own code from papers): FFT
    diffraction starburst from the aperture shape (`hr_flare/star.rs`, rustfft: blades,
    roundness, irregularity, size, amount), ghosts placed and coloured by paraxial ray tracing of
    four lens prescriptions with thin-film coatings (`hr_flare/lens.rs`: ghost count, ghost size,
    coating Uncoated/Single/Multi/Vintage, coating shift), procedural lens dirt lit by the flare
    (`hr_flare/dirt.rs`: amount, type Dust/Smudges/Scratches/Mixed, scale, spread, variation), and
    Light from Image (`hr_flare/image.rs`: the image's highlights make bloom, mirrored ghosts and a
    streak; flat stage keys `fromImage`, `imageThreshold`…`imageSoftness`, `imageLens`,
    `imageCoating`). Settings in folding sections of the flare panel.
- 2026-12-09 (Magnus, via grill cards):
  - Core section: the hot round centre is its own group (`HrFlarePart::Core`) with on/off, Core
    Brightness (0–300 %) and Core Size (10–400 %); off leaves only streak/glow/etc. Before, the
    core was always drawn.
  - Stretch (25–400 %, 100 = round): squashes the whole flare into an oval along its angle, ghosts
    included (each ghost oval, still on the optical axis); the renderer measures in the
    unsquashed frame (`shade`). On the canvas the size circle is an oval; the round handles sit at
    its axis ends: along the angle they change the stretch, across it the size (stretch makes up
    so the width stays). Shift: 10 % steps. The dashed outline still scales uniformly.
  - New keyable slots appended (`FLARE_FIELDS` + `stretch`, `FLARE_MORE` + `core`, `coreSize`), so
    older keys keep their meaning; old files load with core 100 %, stretch 100 % (serde default).
  - Sharp at full size: the starburst's FFT grid follows its size on screen (256–2048, power of
    two, `star::grid_for`; cache capped at ~3 largest patterns), instead of a 256 grid stretched
    10–20×. Smudge and ghost noise get octaves down to ~2 px (`dirt::octaves`).
  - Follows the layer: a Move (`layer.translate`, `layer_multi_cmds/moves.rs` `// fork:` line)
    carries effect points by its exact offset (`hr_flare_follow::translate`), so a flare on an
    empty layer (no content box) moves too. `follow` skips a layer whose effect params the edit
    already changed, or whose artboard moved with it (points are board fractions).
  - On sync: if upstream changes `translate` in `moves.rs`, keep the fork line after
    `move_layers_wrapped`.
- 2026-12-12: at low Fill the flare's light stays, like Smart Glow's (`doc/src/hr_fill.rs`
  `FILL_FREE_LIGHTS` listed only the classic flare).

### Edit Artboards toggle (since 2026-12-07)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: artboards are locked on the canvas. No tool moves or resizes them and a click never picks
  one (the Move tool's empty-spot click no longer grabs the board; the Artboard tool shows no
  handles). The "Edit Artboards" button (Artboards panel footer, first item of the Artboard tool
  bar) unlocks them: it switches to the Artboard tool, and while on, canvas clicks and marquees pick
  only artboards, never content. Off again, or picking a tool other than Artboard/Move/Hand/Zoom/
  Rotate View, locks them and selects the board's top layer. Off at every start.
- Why: Magnus kept moving/scaling boards by accident; boards should only change on purpose
  (Illustrator-ish).
- Files: `crates/engine/src/cmd/artboard_cmds/hr_model.rs` (`set_editing`, `editing`,
  `boards_locked`), `crates/engine/src/cmd/pick_cmds.rs` (`layers_hit_near`,
  `layers_in_rect_with_locks`), `crates/ui-egui/src/tools/hr_edit_artboards.rs` (new),
  `// fork:` lines in `tools/artboard_tool.rs`, `panels/hr_artboards.rs`, `canvas.rs`, `tools.rs`.
- On sync: only active with the Illustrator-style model (`hr_model::enabled`), so upstream tests
  are unaffected. If upstream changes how picks reach artboards (#1531) or the Artboard tool's
  pointer, keep the lock gate in front of them.
- 2026-12-08 (Magnus: the Artboard tool did nothing): picking the Artboard tool from the toolbar
  or ⇧V left the boards locked, so it could not move, draw or add boards. Now the Artboard tool
  *is* the edit mode, as in Illustrator: picking it unlocks the boards (`hr_edit_artboards::sync`,
  also before each tool event), any tool but Artboard/Hand/Zoom/Rotate View locks them (Move no
  longer keeps them unlocked). The Edit Artboards button left the tool's bar (it stays in the
  Artboards panel footer and switches to the tool). The tool no longer makes the board itself the
  selected layer: a press on another board selects that board's top layer (`press_selects`), so
  the Layers artboard row stays unselectable. A press on a "+" button or handle is hit-tested
  unsnapped (`artboard_tool::press_event`, hook in `canvas/tool_input.rs`), since snapping could
  pull the click off the button onto the board edge.
- 2026-12-12 (Magnus, feature review: yes): the footer's text button "Edit Artboards" is now an
  ordinary icon button with the Artboard tool's icon, like the panel's trash and +, lit while the
  boards are unlocked (`hr_edit_artboards::footer_button`, `panels/hr_artboards.rs` footer row).

### Artboards past the top and left (since 2026-12-08)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: artboards can be dragged up and left, and the top and left "+" buttons work. The canvas
  still starts at (0, 0), so a board placed above or left of it shifts the whole document
  right/down (upstream `fit_canvas`); now the shift is recorded in `Document::hr_origin` and the
  view moves its centre with it (also on undo/redo), so nothing jumps on screen. An artboard
  document no longer re-centres when its canvas grows or shrinks. The locked-layer guard compares
  locked layers with the shift applied, so a locked layer no longer blocks that move.
- Why: Magnus: boards moved down/right but not up/left; top/left "+" did nothing visible (the
  view re-centred and the moved board landed back on the same screen spot).
- Files: `crates/doc/src/lib.rs` (`hr_origin` field, not saved), `crates/format/src/convert.rs`
  (load as 0), `crates/engine/src/cmd/layer_multi_cmds/damage.rs` (destructurings),
  `artboard_cmds.rs` + `artboard_cmds/hr_model.rs` (`note_shift`), `hr_lock_guard.rs`
  (`origin_shift`), `crates/ui-egui/src/canvas/hr_board_origin.rs` (new) and its hook in
  `canvas.rs` `sync_view_to_document`.
- On sync: if upstream adds a Document field or changes `fit_canvas`/`add_beside`'s shift, keep
  `note_shift` next to every `translate_doc` that keeps boards past the origin.

### Smart Object previews without Vector (since 2026-12-12)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: when an AI or PDF Smart Object is edited in Illustrator and saved, Imagine makes the
  layer's new preview itself with its own PDF reader (the one File › Open uses), instead of
  running `vectorcraft-cli` from the Vector app's install. Plain painted shapes stay vector
  shapes in the preview; a page with images, clips, gradients or text becomes one transparent
  picture (300 dpi, lowered to fit 15 MB). The preview SVG is page-sized in CSS pixels, as the
  CLI gave. EPS and PostScript-only AI still use the CLI when one is installed; without it the
  error says to save with PDF compatibility.
- Why: Magnus is retiring the Vector app; without it Illustrator round trips stopped updating
  (feature review 2026-12-12, item 1, option A approved).
- Files: new `crates/io/src/pdf_import/hr_pdf_preview.rs` (child of `pdf_import.rs` so it reuses
  its private renderer helpers; one `pub mod` line there and a `pub use` in `io/src/lib.rs`);
  `apps/photocraft/src/vector_conversion.rs` (`prepare`/`render_preview` take an optional CLI,
  `needs_cli`), `external_svg.rs` (CLI looked up only for EPS / PostScript AI, never required);
  `apps/photocraft/Cargo.toml` turns on io's `pdf-editable` feature (only this preview uses it in
  the app; File › Open keeps raster PDF import). Tests: `hr_pdf_preview` unit tests,
  `vector_conversion::pdf_compatible_sources_need_no_vectorcraft_cli`.
- On sync: if upstream changes `pdf_import.rs` helpers (`render_page`, `open_error`,
  `effective_dpi`), adapt the preview module; if upstream makes VectorCraft's converter optional
  itself, compare and keep the in-app path for PDF/AI.

### Edit SVG Smart Objects in Imagine; Paste › Vector works (since 2026-12-07)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: (1) The Paste dialog's Vector button works: SVG code copied as text (or SVG from
  Figma/Illustrator/Vector) becomes one Vector layer of editable shapes, centred on the active
  layer's artboard, else in the view; one undo step; errors show in the status bar. The shell
  refused `as: "vector"` ("`as` must be pixels, path or shape") before it reached the engine.
  (2) Edit Contents (double-click) on an SVG Smart Object opens it in Imagine itself, in a new
  tab, with its shapes in one Vector layer ("Vector 1"), instead of starting the old Vector app.
  Save (Ctrl+S) or closing the tab writes the contents back **as SVG** (`<name>.svg`, so the Smart
  Object stays a sharp vector; upstream wrote a `.pcraft` bundle) and updates every instance, one
  undo step. Layers the SVG can't hold go in as embedded images (Export Vector rules). AI/PDF/EPS
  still open in Illustrator; without Illustrator the dialog asks for another application. The
  retired Vector app is no longer offered.
- Why: Magnus 2026-12-07: Vector didn't paste; Imagine is now his main vector app, so Smart
  Objects should open in a layer here, not in Vector.
- Files: `// fork:` lines in `crates/ui-egui/src/app/commands.rs` (`as` list),
  `smart_svg_ui/paste_as.rs` (`vector_center`), `smart_svg_ui.rs` (SVG goes to the internal
  editor, `open_preferred`, no VectorCraft choice, "Imagine (internal editor)");
  `crates/engine/src/cmd/smart_cmds/contents.rs` (`edit_contents` Vector layer, `commit_child`
  SVG write-back), `cmd/vector_clipboard.rs` (`hr_vector_layer_of`). Tests:
  `app/clipboard_tests.rs` (`svg_code_pastes_as_one_vector_layer_of_shapes`), and
  `smart_svg_ui/tests.rs` expects `.svg` after save-back (was `.pcraft`).
- On sync: if upstream changes `edit_contents`/`commit_child`, keep the SVG branch; if upstream
  adds `vector` to the shell's paste modes, drop our line.

### Effects on Convert to Smart Object (since 2026-12-06)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: converting a layer (or several) with live effects to a Smart Object asks where the
  effects go: "Keep on Smart Object" (the effects, their masks and the Effects mask move to the
  Smart Object's own Effects list and apply outside) or "Move Inside" (as before: the layer keeps
  them inside the contents). One undo step. The prompt opens at the pointer from the Layers
  panel's right-click menu, else in the middle; Enter = Keep, Esc/click outside = cancel.
  Since 2026-12-07 it is drawn like the save prompt (see Save prompt as a menu): header, rows
  Keep on Smart Object (lit, Enter or K) / Move Inside (M) with a short line each, Don't ask
  again, Cancel (Esc); hangs under the pointer with a notch.
  "Don't ask again" saves the answer to Preferences › General › Effects When Converting to Smart
  Object (`general.smartObjectEffects`: askEachTime / keepOnSmartObject / moveInside). Layers
  without effects, automation and explicit params never ask. Engine param
  `layer.smartObjects.convertToSmartObject {"effects":"outside"|"inside"}` (default inside).
  Several layers: their effects stack bottom to top on the Smart Object; a Smart Object among
  them keeps its own effects inside.
- Why: Magnus wants to choose, as in his After Effects-style workflow (live Effects).
- Files: `crates/engine/src/cmd/smart_cmds/hr_fx_outside.rs` (new), `smart_cmds/placing.rs`
  (`convert`, fork lines), `smart_cmds.rs` (mod/pub use), `prefs.rs` (`SmartObjectEffects`,
  `General::smart_object_effects`), `prefs/validate.rs`; `crates/ui-egui/src/dialogs/hr_smart_fx_prompt.rs`
  (new), hooks in `dialogs.rs`, `lib.rs`, `menus/invoke.rs` (`invoke_early_commands`),
  `smart_svg_ui.rs` (`show`), `panels/layers.rs` (pointer anchor), `prefs/prefs_ui/fields.rs` (labels).
- On sync: if upstream changes `convert`/`layer_to_smart`, keep the strip-before/put-after
  steps around them; if upstream adds its own prompt for this, drop ours.

### Brush resize keeps the brush in place (since 2026-12-06)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: after an Alt+right-drag (size), Shift+right-drag (hardness) or Ctrl+right-drag (flow) brush resize, the mouse
  pointer jumps back to where the drag began, as in Photoshop. The brush circle already stayed
  there during the drag; before, the pointer ended wherever the drag let go, so the brush
  "moved" on release.
- Why: Magnus resizes the brush right where he is about to paint.
- Files: `crates/ui-egui/src/tools/brush_resize.rs` (`warp_back`, called on release and from
  `release_stale`; `// fork:` comment).
- On sync: if upstream adds its own pointer return or pointer lock to brush_resize, drop ours.

### Tool list (since 2026-12-17; replaced the tool wheel of 2026-12-06)
- What: Q (Edit › Keyboard Shortcuts › Tool List, command `tools.hrToolList`) opens every tool
  of both modes in one popover centred on the canvas: the Pixel toolbar's sections and groups,
  then a "Vector" section with the Vector toolbar's own tools, each row an icon, a short name
  (no "Tool") and its key. Groups are split by thin lines into as few balanced columns as fit
  (at most six), so all tools show without scrolling. Type to find a tool (others fade), arrows
  and Enter pick, a click picks, the active tool is marked. Holding Q, pointing at a tool and
  letting go picks it; a tap leaves the list open. Esc, Q (with nothing typed) or a click
  outside closes it. No colours in it. Preferences › Tools › Show Toolbar (on, key
  `showEdgeToolbar`) stays; Window › Tools turns it on. Quick Mask has no default key.
- Why: Magnus scrapped the pie wheel (and its colour hub) on 2026-12-17 for a proper list,
  after a prototype (https://claude.ai/artifact/KzAWh3dWpKyMXLEemhj5yq) and a grill. The wheel's
  code, command `tools.hrToolWheel` and preference `tools.toolWheel` are gone (an old
  `toolWheel` value in a preferences file is ignored).
- Files: `crates/ui-egui/src/tools/hr_tool_list.rs`; `panels/hr_vector_toolbar.rs`
  (`every_tool`, `PIXEL_SECTION_NAMES`, shared with `prefs_ui/toolbar_editor.rs`,
  `show_toolbar`); `// fork(toolbar):` lines in `tools.rs`, `app/frame.rs`, `menus/invoke.rs`,
  `menus/state.rs`; `hr_labels.rs` (aliases); engine `prefs.rs` (`showEdgeToolbar`),
  `shell_commands.rs` (`tools.hrToolList`, Q), `cmd/channel_cmds.rs` + `menu_catalog.rs`
  (Quick Mask key removed).
- On sync: keep Quick Mask without Q. If upstream changes `TOOL_SECTIONS`, the list follows.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Focus mode (since 2026-12-06)
- What: Tab (`window.hrFocusMode`, rebindable; N is free again) slides the toolbar, the dock and
  the title bar out to their own sides; the canvas grows with the slide. Left are the canvas and
  the profile's chosen panels as floating windows (default: Layers on the right, Properties on
  the left, centred on the height, against the edge). The windows move and resize, and their
  place and size are kept per layout profile (`Panels::hr_focus_windows`, keyed by workspace
  name), with a slim 20pt header. Ctrl-click a panel in the Window menu adds or removes it for
  the current profile and keeps the menu open (a dot before the shortcut marks it); closing a
  window removes it. Tools comes from the Q wheel unless Window › Tools is
  chosen, then the toolbar stays. The title bar shows a small mark at the top; hovering the top
  edge brings it down over the canvas (stays while a menu is open). In Full Screen Mode Tab still
  shows the chrome as upstream. Upstream's Tab (Show/Hide All Panels) has no key now.
  Preferences › Interface › Focus Mode Window Background Opacity (40–100 %, default 100) fades
  only the windows' background, and the contextual task bar's while in Focus mode
  (`interface.focusWindowOpacity`; `// fork:` line in `widgets/task_bar.rs`).
  Also: the edge toolbar is visible again by default (pref key renamed to
  `tools.showEdgeToolbar` so the earlier hidden default is dropped).
- Why: Magnus wants one key between "everything" and "just the image plus a few floating
  panels", per layout profile, animated so each part goes to its own side.
- Files: `crates/ui-egui/src/panels/hr_focus_mode.rs` (new); `// fork:` lines in
  `crates/engine/src/shell_commands.rs` (Tab), `engine/src/prefs.rs` (showEdgeToolbar),
  `panels.rs`, `state.rs` (`hr_focus`, `hr_focus_windows`), `panel_docking.rs`
  (`hr_panel_body`, `hr_panel_title`), `menus/invoke.rs`, `menus/state.rs`, `menus/bar.rs`
  (Ctrl-click, menu stays open), `menus/render.rs` (mark), `tools/hr_tool_wheel.rs` (chip sync) and `app/frame.rs`
  (title bar and `focus_layout` guards).
- On sync: keep the guards in `app/frame.rs`; upstream tests expecting Tab for Show/Hide All
  Panels need our key.
- 2026-12-12: switching layouts (or Revert to Saved) no longer turns Focus mode off or moves its
  windows back to where they were when the layout was saved: `apply_custom` keeps the live
  `hr_focus`, `hr_focus_windows` and `hr_flyout_widths` (`hr_focus_mode::Live`), and saved layouts
  no longer store them. Renaming a layout keeps its Focus windows, deleting one drops them, and
  Save as New Layout starts the new one with the current layout's windows.
- Area: [docs/fork/panels.md](docs/fork/panels.md)

### Camera Raw fixes from upstream community pull requests (since 2026-12-06)
- What: Camera Raw and raw-decoding fixes from unmerged community pull requests on
  storytold/photocraft, ported as-is, one commit each (list below).
- Why: Magnus asked to bring Camera Raw as close to Photoshop as the community has found.
- Files: as each pull request (`crates/raw`, `crates/algo/src/camera_raw*`,
  `crates/ui-egui/src/dialogs/camera_raw*`), no `// fork:` lines.
- On sync: upstream has moved Camera Raw to craft-libs (`craft_develop`, `craft-raw`) since
  v0.23.1. When syncing, take upstream's Camera Raw and drop these; check that each listed fix
  exists there (or ask Magnus before losing one).
- Ported:
  - #10413 (marshiyar): Broken lossless DNG files are refused instead of misread. Last commit on the PR: "raw: bound lossless-JPEG DNG decoding by its data and reject shared tile bytes".
  - #10530 (lucas persson): DNG files use the tone curve stored in the file. Last commit on the PR: "[ai] raw: keep ProfileToneCurve spline samples between their knots".
  - #13334 (rgoza1996): Camera Raw noise reduction keeps bright HDR highlights, and its filters run faster. Last commit on the PR: "fix(algo): preserve HDR highlights in Camera Raw noise reduction".
  - #13868 (Dominic Anaeto): Raw files with broken sensor sizes are refused safely. Last commit on the PR: "Stop per-occurrence scans of shared Affinity arrays; check raw sensor-area arithmetic".
  - #20663 (logikacl): Canon EOS 800D raw files get measured colours. Last commit on the PR: "Raw: measured Canon EOS 800D colour profile (ForwardMatrix + tone curve)".
  - #7237 (nrq6993-a11y): The Camera Raw vignette fits the frame like Photoshop at midpoint 0 and roundness 100. Last commit on the PR: "Fix rustfmt on vignette roundness regression test.".
  - #7378 (Yorgos S.): Raw photos from cameras without a built-in profile get natural colours instead of washed-out ones. Last commit on the PR: "Address review: sync the table with LightCraft, NOTICE commit, calibration precedence, rustfmt".
  - #6167 (Harrison O'Connor-Hoover): Olympus raw files with compact packing now open. Last commit on the PR: "raw: update ORF compatibility and provenance notes".
<!-- camera-raw-fixes-end -->
- Area: [docs/fork/upstream-fixes.md](docs/fork/upstream-fixes.md)

### Slim selection bar (since 2026-12-06)
- What: with a selection, the floating task bar holds only Generative Fill's prompt (a sparkle
  button before it generates, as does Enter) and Deselect. Fill, Content-Aware Fill, Modify ▾,
  Invert, Mask, Layer via Copy (icon buttons) and Generative Fill's Reference, model, Fast/Best
  and the model's setup (Add API key / Download / progress) moved into the selection tools'
  options at the top, after Select and Mask…, shown only while something is selected. Quick
  Selection and Object Selection got the Select and Mask… button too, so the group appears there.
- Why: Magnus (2026-12-06) found the floating bar far too wide; only the prompt belongs there.
- Files: `crates/ui-egui/src/hr_selection_options.rs` (new), `tools/hr_context_bar.rs` (SELECTION
  list, MODIFY made pub(crate)), `hr_genfill_ui.rs` (bar() with a selection, `setup_controls`,
  helpers pub(crate)), `panels/properties.rs` (`select_and_mask_button` calls the group),
  `panels.rs` (re-export), `tools/retouch_ui.rs` (Quick/Object Selection), `lib.rs` (mod).
- On sync: if upstream changes the selection tools' options or `select_and_mask_button`, keep
  the one `hr_selection_options::draw` call after the button.

### Generative Fill (since 2026-12-06)
- Area: [docs/fork/generative-fill.md](docs/fork/generative-fill.md)
- What: with a selection, the contextual task bar has a prompt field, Reference (layers that guide
  the look), Fast/Best and Generate. FLUX 3 Image Klein runs locally through stable-diffusion.cpp
  (`sd-cli`, prebuilt from its latest GitHub release: CUDA 12 build when `nvidia-smi` answers,
  else Vulkan) on a crop around the selection scaled to ~1 MP (Fast, 16 steps) or 1.6 MP (Best,
  28 steps); 4 variants. A selection covering ≥ 90 % of its crop (e.g. Select All) runs as a
  reference edit (`-r` + prompt, no init image: the documented Klein edit); a smaller one as
  inpaint (`-i` + `--mask`, strength 1) with the crop as reference too. Each run writes the exact
  `sd-cli` command, its full `-v` output and exit code to `<app data>/logs/generative-fill.log`
  (previous run: `generative-fill.old.log`); failures name that path in the error. (2026-12-07:
  Select All + "give the tiger sunglasses" only redrew the tiger.) The result is a new **Generative layer** above the active layer (alpha
  = the selection); its prompt/seed/quality/crop live in the layer's XMP (`hrgen:data`), so it
  can be regenerated after reopening. With a Generative layer active the bar shows ‹ n/N ›,
  its prompt and Regenerate; Properties shows the same plus variant buttons. Variants are kept in
  memory for the session only. Nothing downloads until "Download model (~9 GB)" is pressed:
  `leejet/flux-3-image-klein-GGUF` Q8_0 (FLUX Kommunity License), `Comfy-Org/flux2-dev` VAE,
  `Qwen/Qwen3-VL-4B-Instruct-GGUF` Q4_K_M (Apache-2.0), into `<models>/generative/`.
  `PHOTOCRAFT_SD_CLI` points at another sd-cli.
- Why: Magnus wants Photoshop's Generative Fill, local first (decided 2026-12-06; cloud models
  later as an option), better: variants with any model, re-editable layer, references.
- Files: `crates/ml/src/genfill.rs` (+ `GenRequest`/`GenSetup`/`generate` in `lib.rs`,
  `download_with` in `native.rs`), `crates/engine/src/cmd/hr_genfill_cmds.rs`
  (`image.generativeFill`, `image.generativeVariant`, `image.generativeSetup`; `// fork:` lines in
  `cmd.rs`, engine `Cargo.toml`), `crates/ui-egui/src/hr_genfill_ui.rs` (+ `// fork:` lines in
  `lib.rs`, `tools/hr_context_bar.rs` `lead`, `panels/properties.rs`, `state/tool_options.rs`,
  ui-egui `Cargo.toml`).
- On sync: upstream has no Generative Fill. If upstream adds one, compare and ask Magnus which to
  keep. If upstream changes Layer `xmp` handling, keep `hrgen:data` round-tripping.
- Unverified (cloud can't run it): sd-cli flags for FLUX 3 Klein with `-i`/`--mask` (falls back
  to a reference-only edit if sd-cli exits with an error), output naming with `-b`, release asset names.
- Cloud models and Generative Expand (2026-12-06, phase 2): a Model menu in the bar and
  Properties: This PC, **FLUX Fill** (BFL `flux-pro-1.0-fill`, real mask inpainting, polled job) or
  **Nano Banana** (Gemini `gemini-3.1-flash-image` via `generateContent`; image + mask image +
  instruction; only the selected area is kept). Keys: "Add API key" in the bar
  (`image.generativeCloudKey`, not journaled) saved in `<models>/../cloud-keys.json`, or
  `BFL_API_KEY` / `GEMINI_API_KEY`; `geminiModel` overrides the Gemini model id. The layer
  remembers its model. `image.generativeExpand {left,top,right,bottom,overlap,…}` (Image ›
  Generative Expand…, and Expand… in the bar on a Generative layer) grows the canvas (two
  `image.canvasSize` steps), selects the new area plus a feathered 16 px band inside the old edge
  and runs Generative Fill there. The Remove tool's Cloud AI mode now uses the cloud model with a
  key (FLUX Fill first) through `remove_ai::cloud_fill`; without a key it says how to add one; a
  failing cloud call falls back to the classical fill. Files: `crates/ml/src/cloud.rs` (new; deps
  `base64`, `image`), fork lines in `ml/src/lib.rs`, `algo/src/remove_ai.rs`,
  `engine/src/cmd/retouch_cmds/remove.rs`, `ui-egui/src/hr_genfill_ui.rs`,
  `state/tool_options.rs` (`hr_gen_model`), `dialogs/filter_dialog.rs` (has_dialog),
  `menu_catalog.rs` (Image row), `tools/retouch_ui.rs` (tooltip). Unverified: the live cloud
  APIs (no keys in the cloud session).
- No black frame on Expand (2026-12-09): Magnus's first expand ("expand image", Fast, 4
  variants) came back as a black frame in every variant. The log showed the GPU (CUDA, RTX 4090
  Laptop) doing ~20 s per variant; the cause was the input: the composite of new, transparent
  canvas was sent as black RGB, and Klein copies its reference image. Now every transparent or
  selected pixel is unknown, pre-filled pull-push from the photo around it, and repainted (the
  model mask includes transparent pixels); when over a fifth of the selection was empty canvas the
  prompt gets an "extend this photo outward" instruction in front of the user's words. Fast/Best
  tooltips now say ~20 s / ~1 min a variant (measured). Files:
  `crates/engine/src/cmd/hr_genfill_prep.rs` (new), `rgba_of` + `generate_work` in
  `hr_genfill_cmds.rs`, `// fork:` line in `cmd.rs`, tooltips in `ui-egui/src/hr_genfill_ui.rs`.
  On sync: nothing upstream.
- Slow / stuck local runs (2026-12-15): Magnus's Best run (1552x1040, 15 % selection, 1 variant)
  sat at 94 % for over 10 minutes; the same settings took 56 s on 2026-12-09. Likely cause: the
  app's own AI models (SAM, subject, LaMa, depth, upscale; ONNX Runtime on DirectML) stay loaded
  on the graphics card all session, so sd-cli (≈10–12 GB at Best) spills into shared system memory
  and crawls. Now Generative Fill drops those models first (`native::release_gpu`; they reload on
  next use), decodes with `--vae-tiling` (the full-size decode needed ~4 GB more), writes the log
  every 3 s while it runs ("still running after …", latest progress line), and logs an
  `nvidia-smi` snapshot (memory, power, clocks, throttle reasons) before and after. Files:
  `crates/ml/src/genfill.rs`, `native.rs` (`release_gpu`), `depth.rs` and `upscale.rs` (`release`).
  On sync: nothing upstream.
- Variants menu (2026-12-09, Magnus via grill): a 1–8 "variants" dropdown (time per count in its
  tooltip) next to the prompt in the task bar (selection and Generative layer) and under Quality
  in Properties; one remembered setting `hr_gen_variants` (default 2; the engine default is 2
  too). Files: `ui-egui/src/hr_genfill_ui.rs` (`variants_picker`), `state/tool_options.rs`,
  `hr_genfill_cmds.rs` (default). On sync: nothing upstream.
- Layer Mask instead of a cut edge (2026-12-09): the Generative layer keeps the whole generated
  crop (opaque) and gets a Layer Mask made from the selection, so its edge can be feathered,
  expanded or painted later (Regenerate reads the area from that mask; old layers: alpha; a mask
  the user already has is kept). A soft zone repainted past the selection plus local colour
  matching was tried the same day and taken out: Magnus found the results much worse. Files:
  `hr_genfill_cmds.rs` (`plan`, `layer_pixels`, `soft_mask`). On sync: nothing upstream.
- Variants one by one (2026-12-09, Magnus via grill: "vis fortløpende", Esc keeps the finished
  ones): `image.generativeFill` makes only the first variant (the layer appears at once) and
  queues the rest; the app's frame tick (`hr_genfill_ui::tick`, `// fork:` line in
  `app/frame.rs`) starts `image.generativeMore {layer}` (not journaled, not locking the
  document), which runs `sd-cli` once per variant (seed + k) and appends each to the session's
  variants as soon as it is ready; "Making variant n of N…" shows in the bar and Properties.
  Esc/cancel stops it and keeps what is made; a Regenerate in between makes it stop quietly
  (variants carry their run's seed). Cost: the model loads once per variant (~4 s each on his
  PC). Files: `engine/src/cmd/hr_genfill_more.rs` (new, child module of `hr_genfill_cmds.rs`),
  `hr_genfill_cmds.rs` (`generate_work` count/seed offset, `cache_append`, spec),
  `ui-egui/src/hr_genfill_ui.rs` (`tick`, `making_label`), `hr_search.rs` (INTERNAL row).
  On sync: nothing upstream.
- Expand checks first (2026-12-12, feature review #12): Generative Expand refuses before the
  canvas grows when the chosen model can't run (AI off, local model missing/downloading/failed,
  cloud model without a key), so there is no grown, empty canvas to undo. Files:
  `hr_genfill_cmds.rs` (`model_unavailable`, `expand_canvas` split out of `generative_expand`,
  test). On sync: nothing upstream.

### AI Remove tool with LaMa (since 2026-12-06)
- Area: [docs/fork/generative-fill.md](docs/fork/generative-fill.md)
- What: the Remove tool fills with LaMa (big-lama, Apache-2.0, ONNX export `Carve/LaMa-ONNX`
  `lama_fp32.onnx`, ~200 MB, downloaded at start-up next to SAM/BiRefNet) when the model is
  ready and the pixels are RGB. A square crop around the hole (2× its size, ≥ 512 px) goes to the
  model at 512 × 512; the colour drift is corrected on a ring outside the hole; on crops much
  larger than 512 px the classical fill's fine grain is added to the soft AI result. Otherwise
  (model off/missing, CMYK/Lab/Gray, transparency around the hole, model error) the classical
  patch fill runs as before. Options bar **Mode: Local AI / Cloud AI / Native** (state
  `remove_mode`, param `"mode"`; old `"ai": false` = native); Cloud gives a clear "not set up yet"
  error until a cloud model is connected; with Local chosen and the model not downloaded, a note
  says Native is used. With the model ready the sampling window has at least 192 px of context.
- Why: Magnus wants a local Generative Fill; phase 1 is an AI Remove that continues structure the
  patch fill can't (lines, edges, things behind people). Decided 2026-12-06: local first, cloud
  models only as a later option.
- Files: `crates/ml` (`inpaint`, `inpaint_ready`, `prep::resize_*`, third download slot),
  `crates/algo/src/remove_ai.rs` (new), `// fork:` lines in `crates/algo/src/lib.rs`,
  `crates/engine/src/cmd/retouch_cmds/remove.rs` and the params doc in `retouch_cmds.rs`;
  `// fork:` lines in `ui-egui/src/tools/retouch_ui.rs` (Mode dropdown), `state/tool_options.rs`
  (`remove_mode`), `tools/tool_reset.rs`.
- On sync: if upstream changes `remove.rs`'s `run_remove`/`plan`, keep the AI call in front of
  `remove_with` and the wider window when `remove_ai::ready()`.

### Community bug fixes from upstream pull requests (since 2026-12-06)
- What: bug fixes from community pull requests on storytold/photocraft that were not merged
  upstream (open or closed), ported as-is, one commit each (list below).
- Why: Magnus asked to take in real bug fixes others already found, so we do not hit them later.
- Files: as each pull request (code plus its tests); no `// fork:` lines, the code is upstream-style.
- On sync: if upstream merges the same PR or fixes the same bug its own way, take upstream's
  version and drop ours. Upstream has since split `crates/engine` into `engine-core` etc., so
  expect these to conflict by path, not by meaning.
- Ported:
  - #9060 (David Huu Pham): CMYK values typed in the Color panel stay as typed. Last commit on the PR: "fix(engine): protect both target colour pairs from CMYK eviction".
  - #9214 (DuBearte): Color Lookup no longer adds grain to 16- and 32-bit images. Last commit on the PR: "fix(compose, gpu): Color Lookup dithers only 8-bit documents (#9115)".
  - #9873 (NetterSilver): Progress bars no longer get stuck at 0%. Last commit on the PR: "Fix job progress getting stuck at 0% after a -0.0 report".
  - #9949 (denstu473): Converting point text to paragraph text no longer wraps lines when indents are set. Last commit on the PR: "fix(type): include paragraph indents in converted frame width".
  - #10038 (Finn Newick): Save for Web fits in small windows. Last commit on the PR: "fix(ui): Save for Web fits windows smaller than its minimum size (#9965)".
  - #10123 (athulsreekumar): The Levels histogram stretches with the dialog. Last commit on the PR: "fix(ui): stretch the Levels histogram with the panel".
  - #10181 (Hugobert): Rasterizing a pattern or fill layer keeps the document's colours. Last commit on the PR: "test: add pixel assertions for pattern fill layer test".
  - #10244 (Max Mittelstädt): PFM images with out-of-range values open without broken pixels. Last commit on the PR: "fix: clamp overflowing PFM samples".
  - #10374 (DuBearte): Gradients and Patterns lists fill their panel. Last commit on the PR: "fix(ui): Gradients and Patterns lists fill the panel (#10339)".
  - #10634 (geneing): Auto-Align no longer bends layers that were already lined up. Last commit on the PR: "fix(align): stop bending aligned brackets".
  - #10650 (Martinus): Placed JPEGs with broken headers are refused instead of read wrongly. Last commit on the PR: "fix(io): reject incomplete JPEG frame component records".
  - #11139 (Dylan M. Taylor): The Camera Raw window fits short screens. Upstream branch: `fix/camera-raw-window-size` (its last commit is a merge).
  - #11610 (Dylan M. Taylor): Select All then Copy gives File > New the right clipboard size. Upstream branch: `fix/select-all-copy-new-size-11605` (its last commit is a merge).
  - #11625 (FredApps): Replace Contents fits new contents into the Smart Object's frame. Upstream branch: `fix/smartobject-replace-fit-11529` (its last commit is a merge).
  - #11727 (Dylan M. Taylor): The brush resize readout stays next to the circle. Upstream branch: `fix/11702-brush-resize-readout` (its last commit is a merge).
  - #13154 (wwewtech): Copy and Cut during Free Transform apply the transform first. Last commit on the PR: "fix(ui): Edit > Copy/Cut during Free Transform commits the transform first (#12876)".
  - #13394 (Dylan M. Taylor): Large point text from PSD files opens in the right place. Upstream branch: `fix/psd-point-text-origin-11615` (its last commit is a merge).
  - #13483 (Dylan M. Taylor): Combining selections no longer drops a whole-canvas selection. Upstream branch: `fix/13183-combine-keeps-full-default-selection` (its last commit is a merge).
  - #13539 (Daniel Alejandro Coll Tejeda): Levels and Curves histograms show only the selected area. Last commit on the PR: "fix(ui-egui): apply selection masking to HistSource::Colors".
  - #13556 (Finn Newick): Gradients no longer band on NVIDIA graphics cards. Last commit on the PR: "fix(gpu): gradient fills and overlays take the CPU's sine and cosine (#13555)".
  - #13837 (NaufalDzz): Pressing OK in File Info without changes adds no undo step. Last commit on the PR: "File Info: OK without changes adds no history step (#13820)".
  - #15475 (crastinator): Exposure's darkest tones match Photoshop. Last commit on the PR: "fix(compose): Exposure's darkest results follow the reference's linear toe (#14635)".
  - #15823 (hnoerenberg): Quick Selection no longer cuts off the edge of the object you click. Last commit on the PR: "fix(segment): a Quick Selection click reads the ring outside its footprint".
  - #17935 (KEEP_DARK [-อาร์ต-]): Word jumps in Thai text keep vowels and tone marks with their word. Last commit on the PR: "fix(text): keep Thai vowels and tone marks in their word".
  - #18750 (Sandip Patel): The Layer menu has a separator between Combine Shapes and Align. Last commit on the PR: "Fix #18448: add separator between Combine Shapes and Align in Layer menu".
<!-- community-fixes-end -->
- Area: [docs/fork/upstream-fixes.md](docs/fork/upstream-fixes.md)

### Layers header grid (since 2026-12-07, one line since 2026-12-09)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: the Layers panel's header is one line: search field (takes the free width), type menu,
  view button, All Artboards (only when the document has artboards), the layer count (gives way
  first on a narrow panel) and the fold button at the right edge; 6 pt gaps, 24 pt square buttons.
  Until 2026-12-09 a second line held blend mode, Opacity, Fill and All Artboards in a shared grid.
- Why: Magnus first wanted the two lines aligned; on 2026-12-09 he moved blend mode, Opacity and
  Fill to Properties and All Artboards up beside the view buttons.
- Files: `panels/hr_layers_finder.rs` (`bar`), `panels/layers.rs` (`HR_GRID_*`),
  `panels/hr_artboards.rs` (`all_button`).
- On sync: fork-only code.

### Finder Layers panel (since 2026-12-05)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: the Layers panel opens with a Finder: a "Find a layer" search field (Esc or the x clears
  it), a type menu "All ⌄" (items All / PIX / VEC / TXT / ADJ / SMO / FIL in their kinds' colours),
  a divider, the count ("12 layers", "3 of 12 layers" while finding; hidden first on a narrow
  panel) and ONE Expand/Collapse toggle button (collapses all while anything is open, else
  expands all; chevrons in or out show which), all on ONE line; the type menu is 140 pt wide and
  opens under its button (2026-12-06, was four
  lines of search, chips, count; Magnus wanted more room for layers); under
  that blend mode, Opacity and Fill share one line (labels give way on a narrow panel), then the
  list. While searching or filtering, a row shows when it matches or
  holds a match, with every group open, and the matched part of each name is highlighted. Rows
  use one Finder layout at every thumbnail size (Small 34 pt, Medium 44, Large 58, None without
  thumbnails; Small is switched on once): no dividers, eye, a slot for the group triangle or the
  clip arrow, faint nesting lines, a square thumbnail with a checkerboard (empty layers too), the
  name, at the right, in fixed columns in one order from the right edge (2026-12-06): the lock, the kind as three monospaced letters in its kind's colour, the Effects rings (only with effects; without them the blend-mode icon takes their place, 2026-12-07), then a blend-mode icon instead of the mode's name (moon darken, sun lighten, contrast, circle-minus compare, palette colour, sparkles dissolve; name on hover) (`panels/layer_row_ui.rs` `indicators` Finder branch, `Indicator::Kind`/`BlendIcon`). Kind colours: (PIX blue, VEC orange, TXT
  green, ADJ yellow (adjustments and effect layers), SMO violet, FIL teal, GRP/FRM/ART grey; a shape inside a Vector layer shows a small orange dot instead of VEC), the lock; the selected row is tinted, without an outline. No colour bar; a colour
  label tints the eye cell, and a labelled group tints its contents' eye cells too. Clipped layers stay in line: only the arrow
  shows the clip. A layer with effects (live effects or Smart Filters) has its triangle in the
  same slot as a group's (no longer at the row's right), and Expand all / Collapse all open and
  close groups and effects lists alike; `layer.setEffectsExpanded` now also accepts layers whose
  list is live effects (`engine/src/cmd/fx_view_cmds.rs`, fork line). The layer mask's
  right-click menu has Clear Layer Mask (mask all white, one undo step; engine
  `layer.layerMask.clear` in `cmd/ops.rs` + `cmd.rs`, menu in `panels/layer_menu_ui.rs`). Under Apply Layer Mask sits Invert Layer Mask (2026-12-07, Magnus asked):
  it targets the mask and runs Invert (`image.adjustments.invert`, `target: mask`), so it is one
  undo step and shows Ctrl+I, which already inverts a targeted mask; with a selection only its
  inside inverts, like Ctrl+I. UI only, in `show_mask` (`panels/layer_menu_ui.rs`). State: `layersPanelOptions.hrFindText` (not saved), `hrFindKind`,
  `hrFinderMigrated`.
- Why: Magnus picked the "Finder" design out of six clickable prototypes
  (https://claude.ai/artifact/5xaRVoLKasDiCqgrc6C6vN) and wants the app to look like it; clipped
  layers must not move; square thumbnails, no colour bar, type shown by colour, and the same look
  at every thumbnail size.
- Files: `crates/ui-egui/src/panels/hr_layers_finder.rs` (new), `// fork:` lines in
  `panels/layers.rs` (bar, rows, colour bar), `panels/layer_row.rs` (Finder row layout, kind label,
  match highlight, no dividers/outline in Finder rows, row heights per thumbnail size),
  `panels.rs`, `state/panel_state.rs`.
- On sync: if upstream reworks `layers()` or `layer_row()`, re-add the hook lines; upstream's own
  filter row (Filter Options › Show) still works and filters on top of the Finder. The Pro theme
  keeps upstream's rows.

### Contextual task bar (since 2026-12-05)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: the floating Contextual Task Bar shows for much more than the Crop tool: a selection, a
  layer mask, path editing (pen and path tools), several layers, and pixel, vector, type and smart
  object layers, each with its own few next steps (menu commands; ones that can't run now are
  left out, not greyed). It always stands in one place: the bottom centre of the canvas until it
  is dragged by its grip, then where it was dropped, for every situation (no following the
  object, no Pin). ⋯ has Icons only, Bar actions (turn each action of this situation on or off,
  kept per situation) and Reset bar actions. It steps aside while the pointer is pressed on the
  canvas. The Crop tool keeps its own contents in the same bar and place; the Frame tool keeps
  its own bar.
  Type shows font, style, size, colour and alignment (the Type options bar's controls); a vector
  shape shows Fill, swap, Stroke colour, width and dashes, and Radius (the shape options bar);
  paths show Simplify…, Smooth… (`vector.simplify`/`vector.smooth`), Make Corner/Smooth, Remove
  Anchor Points and the Corner field while corners are selected; a layer mask shows Density and
  Feather fields (`layer.layerMask.edit`).
  Join and Cut Path at Selected Anchor Points (Vector's): engine `path.join` / `path.cutAtAnchors`
  (`engine/src/cmd/path_edit_cmds/hr_join.rs`), UI commands `hr.path.join` / `hr.path.cutAtAnchors`
  in `tools/hr_anchor_edit.rs`, in Layer › Vector and the bar (Path; Join also for shapes). The
  anchor commands (Make Smooth/Corner, Shape to Path, Join, Cut) now also run through
  `menus::invoke`/`is_enabled` (`menus/invoke.rs`, `menus/state.rs`), so the bar can show them.
  2026-12-06: with a path tool on a vector shape the Path actions offer Vector to Path, not Path
  to Vector (that one only for a work or saved path or a path being drawn); Fill/Stroke Path and
  Create Vector Mask follow the canvas right-click menu's rules (`path_rule` in the bar).
- Why: Magnus wants a best-in-class context-aware bar he can place where he likes, and found a
  bar that jumps from object to object distracting. He did not want a "suggested next step"
  button. Prototype: https://claude.ai/artifact/Pkrs5SJfgDqU76tX5DEYri
- Files: `ui-egui/src/tools/hr_context_bar.rs` (new: situations, actions, drawing),
  `tools.rs` (module), `canvas.rs` (draw call after the Crop bar), `widgets/task_bar.rs`
  (`position` home instead of following the anchor, no Pin row, `MoreMenu::hr_rows` extra menu
  rows, `Shown::hr_picked`, unit test), `state.rs` (`Panels::hr_task_bar_icons_only`,
  `hr_task_bar_actions`), `control/inspect.rs` (reports this bar too),
  `tests/it/crop_task_bar.rs` (three follow/pin tests ignored), `tools/type_tool/hr_bar.rs`
  (new, child of `options_bar.rs`, re-exported as `type_tool::hr_compact_bar`). All `// fork:`.
- On sync: if upstream adds contexts to its bar (#2815, #2708…), move their contents into
  `hr_context_bar` situations; keep `position` ignoring the anchor and the Pin row out.

### Live Effects (since 2026-12-05)
- What: Layer Styles are called Effects (Layer › Effects, Copy/Paste/Clear Effects, dialog title).
  Effects are added one at a time: the Layers footer fx button, a plus on a layer's "Effects" row
  and Layer › Effects › <effect>… each add a NEW instance and open a small one-effect editor (only
  that effect's page, Preview, Cancel, OK; `layer_style::open_single`, field `single`). Double-click
  an effect's row edits just that one; double-click "Effects" opens the full dialog. Every kind can
  be added several times; kinds Photoshop takes once keep their extra copies in PSD under Photo's
  own `photoMulti<key>` list inside `lfx2` (Photoshop shows the first).
- Why: Magnus wants live, non-destructive effects he adds one by one (several Bevels allowed),
  listed under the layer, and later blur/noise etc. as live effects without Smart Objects, ending
  with free (After Effects-style) order. Plan + prototype: project memory `live-effects-plan`.
- Files: `crates/ui-egui/src/dialogs/layer_style.rs` (`multi`, `Single`, `open_single`,
  `add_effect_menu`, `single_body`), `dialogs.rs` (title, size), `panels/layers.rs` (fx menu),
  `panels/layer_drag.rs` (row double-click, plus), `menus/invoke.rs`, `menu_catalog.rs`,
  `panels/layer_menu_ui.rs`, `crates/io/src/effects_map.rs` (`PHOTO_MULTI`). All `// fork:`.
- On sync: keep the labels and the one-effect editor; if upstream reworks the Layer Style dialog,
  re-attach `single_body`. Command ids (`layer.layerStyle.*`) are unchanged.
- Flat export (2026-12-07): a one-layer document whose layer has live Effects is no longer
  written straight from the layer's pixels (`crates/io/src/flat.rs` `plain_layer` checks
  `live_active`), so PNG/JPEG/… saves keep the effects. Keep that check if upstream changes
  `plain_layer`.
- Properties (same feature): a click on an effect's row selects it (highlighted) and Properties
  shows only that effect's settings (the dialog's page, applied at once, a drag = one History
  step; on/off, duplicate, delete in its header). Adding an effect (fx button, the row's plus,
  Layer › Effects) adds it in one step and shows it there; double-click still opens the small
  one-effect window. A layer row click goes back to the layer. Files: `panels/hr_fx_props.rs`
  (new), `panels/properties.rs`, `panels/layers.rs` (`ui.hrFxSelect`), `panels/layer_drag.rs`,
  `layer_style.rs` (`add_effect`, `properties_page`, `apply_coalesced`), `panels.rs`.
- Live filters (same feature): a filter on a pixel, type or shape layer is no longer destructive.
  It becomes a live filter: `Effects::live` (doc) is a stand-in smart object (`LIVE_SOURCE`) whose
  smart filters run on the layer's own pixels; its cache is what the layer shows. `Layer::surface()`
  now returns what the layer shows; the old meaning is `Layer::source_surface()` (engine and io use
  it everywhere, by a bulk rename). The smart filter commands, dialogs and Layers rows ("Live
  Filters") edit it through `Layer::filter_stack`. `fx_layer_cmds::refresh_live` (after every edit)
  reruns a stack when the layer's tiles changed; the smart filter stage cache keeps a settings
  change cheap. Params `"destructive": true` apply a filter to the pixels as before. The Add Effect
  menu lists common filters too. Type/shape layers take filters without the rasterize prompt.
  `.pcraft` saves the stack (`EffectsM::live`); PSD export bakes such layers into pixels of what
  they show (`psd_export/document.rs` `bake_live_filters`), so Photoshop sees the same picture but
  not the live filters (Photo keeps its own copy in the file, see Audit fixes below). Compose fast paths skip such layers (`native*.rs`, `uniform.rs`), and the
  proxy, viewport, CMYK stand-in and sharp zoom paths scale the live render too.
  Known gaps: a brush stroke on such a layer shows filtered when the stroke ends; filters can't be
  dragged between layers onto a layer without a stack.
  Files (all `// fork:`): `crates/doc/src/lib.rs`, `crates/format/src/{manifest,convert}.rs`,
  `crates/engine/src/cmd/fx_layer_cmds.rs` (live section), `filters.rs`, `smart_cmds.rs`,
  `smart_cmds/{filters,rendering}.rs`, `layer_multi_cmds{.rs,/damage.rs}`, `hr_sharp_view.rs`,
  `crates/compose/src/{viewport,proxy,native,native_lab,uniform,cmyk_split}.rs`,
  `crates/io/src/psd_export/document.rs`, `crates/ui-egui/src/panels/smart_ui.rs`.
  On sync: upstream code that calls `Layer::surface()` to EDIT pixels must use `source_surface()`;
  run `grep -rn "\.surface()" crates/engine crates/io` after a sync and rename new hits.
- Live filter settings in Properties (same feature): a click on a live filter's row shows its
  settings (the filter dialog's form, `filter_dialog::body`) in Properties, applied at once with
  `layer.smartFilter.setParams` (a drag = one History step); header has on/off, Blending Options
  and delete. Camera Raw, Liquify and the Filter Gallery keep their own windows. Double-click still
  opens the dialog, which now works on live filters too (`smart_filter_dialog.rs` snapshot/open use
  `Layer::filter_stack`). Files: `panels/hr_fx_props.rs` (filter section), `panels/smart_ui.rs`
  (`ui.hrFilterSelect`), `panels/layers.rs`, `dialogs/filter_dialog.rs` (`open` split into
  `fields_for`), `dialogs/smart_filter_dialog.rs`. On sync: if upstream changes `filter_dialog::open`,
  keep the `fields_for` split.
- Free order (same feature, Magnus chose it over Photoshop's fixed order): on a layer with live
  filters, effects (shadow, stroke, bevel...) live in the same stack as the filters, as stages with
  command `layer.liveEffects.style` and params `{"fx": <Effect>}`, and everything runs in list order
  like After Effects (a blur above a stroke blurs the stroke). The stage is drawn by the compositor
  alone on the stack's pixels so far (`fx_layer_cmds::style_stage_in`, called from
  `smart_cmds/rendering.rs` `render_in`). Adding the first filter moves the layer's effects into the
  stack under it (interior effects, stroke, then shadow/glow); adding an effect to such a layer puts
  it on top of the stack. The header row is "Live Effects"; drag, eye, delete and Blending Options
  work as for filters; Properties shows the effect's page (`layer.liveEffects.setStyle`) with a
  duplicate button (`layer.liveEffects.duplicate`). Effects still in `Effects::items` (old files,
  or added in the full Effects dialog) draw on top in Photoshop's order as before. PSD: such layers
  are baked as before. A stage's cache key includes the document's global light (2026-12-12; before,
  changing it alone did not redraw stacked bevels/shadows).
  Files: `crates/engine/src/cmd/fx_layer_cmds.rs` (free order section, 3 commands),
  `crates/engine/src/layer_style.rs` (`build_entry` split out of `replace_effects`),
  `smart_cmds/rendering.rs`, `ui-egui` `panels/hr_fx_props.rs`, `panels/smart_ui.rs` (labels),
  `dialogs/layer_style.rs` (`first_entry`, `add_effect`). On sync: if upstream changes
  `replace_effects`, keep the per-entry code in `build_entry`.
- One Effects list (same feature, Magnus 2026-12-06: "effects and filters are the same thing"):
  on pixel, type and shape layers every effect lives in the live stack from the start (free order
  always). An opened file's effects move in (`fx_layer_cmds::adopt_styles`, called from
  `Session::add_document`), so do effects added from the menus or confirmed in the full Effects
  dialog. The layer never becomes a Smart Object. Layers shows one "Effects" row with a plus, then
  the effects; each has its own mask thumbnail (white from the start, `Effects::stage_masks` by the
  stage id `"__hrId"` kept in the stage params; `fx_layer_cmds::tidy_stages`). A click on the mask
  targets it (`set_stage_mask_target`; `filter_mask_surface` paints into it); a click on the name
  goes back to the pixels. Double-click opens the effect's settings in an overlay in the middle of
  the screen (`hr_fx_props::show_overlay`): changes apply at once, a click outside or OK keeps them,
  Cancel/Esc restores the effect. Smart-object-only checks for filter commands, the filter mask and
  Blending Options now take any layer's effects (`smart_cmds.rs` `active_stack`, `targets.rs`,
  `menus/invoke.rs`). PSD export: a stack of only layer effects (no filters, no painted masks) is
  written as normal Photoshop layer effects; anything else is baked as before. `.pcraft` saves the
  masks (`LiveM::stage_masks`). Known gaps: Copy/Paste Layer Style doesn't see effects in the stack;
  groups and Vector layers can't take live filters yet. Files: `crates/doc/src/lib.rs`
  (`Effects::stage_masks`), `crates/format/src/{manifest,convert}.rs`, `crates/io/src/psd_import.rs`,
  `crates/io/src/psd_export/document.rs`, `crates/engine/src/cmd/fx_layer_cmds.rs`,
  `smart_cmds{.rs,/filters.rs,/rendering.rs}`, `session/documents.rs`, `layer_menu_cmds.rs`,
  `ui-egui` `panels/{smart_ui,layers,hr_fx_props}.rs`, `app/{frame,targets}.rs`,
  `dialogs/{layer_style,smart_filter_dialog}.rs`, `menus/invoke.rs`, `tools/hr_vector_mask_view.rs`.
  On sync: a new `Effects { .. }` literal upstream needs `stage_masks: Vec::new()`.
- Masks before effects (same feature): a layer's pixel and vector masks cut its pixels before its
  effects run (`fx_layer_cmds::masked_source`, also for a smart object whose stack holds an effect),
  so a Drop Shadow falls from the cut-out, as in Photoshop. The compositor then skips those masks
  for such layers (`Layer::masks_in_stack`; compose `extents::mask_vals`, gpu `planner::mask_use`;
  compose `masks::layer_masks` builds them). Smart objects use the same one Effects list with masks
  (`takes_effect_stack`, `stack_owner`); PSD bakes a smart object whose stack holds an effect.
  On sync: new compose/gpu paths that apply `layer.mask` directly must skip `masks_in_stack` layers.
- Old Effects window retired (same feature, Magnus 2026-12-06 "clean up after yourself"): no menu,
  button or double-click opens the big Layer Style dialog any more. `layer.layerStyle.blendingOptions`
  without params (menus, right-click, double-click on a layer row, the fx menu) opens a small
  Blending Options overlay (`hr_fx_props::open_blending`/`show_blending`: the dialog's blending page,
  applied at once as one History step, outside click/OK keeps, Cancel/Esc undoes). A group's effect
  row double-click opens that effect in the effect overlay (`open_item_overlay`). The full dialog
  stays only for automation (`ui.dialog` "layerStyle"). Effect pages in Properties and overlays are
  compact (`layer_style.rs` `COMPACT`, `label_w()`: narrower labels, no second heading); check box
  labels wrap (`widgets/buttons.rs`). Files: `panels/hr_fx_props.rs`, `menus/invoke.rs`,
  `panels/layer_drag.rs`, `dialogs/layer_style{.rs,/contour.rs}`, `widgets/buttons.rs`, `app/frame.rs`.
- Effect masks that work (same feature, Magnus 2026-12-06 "masking on effects didn't work"): the
  stage cache knows a stage mask by its pixels (`fx_layer_cmds::mask_fingerprint` hashes tile bytes;
  tile addresses stay the same when painted in place and get reused after a free, so an address key
  showed stale, tile-shaped renders), and a smart object's effect mask takes the paint too
  (`smart_cmds/filters.rs` `filter_mask_surface`). Engine test `fx_layer_cmds/hr_stage_mask_tests.rs`
  checks every pixel = mix(unfiltered, filtered, mask) after direct, live, white strokes and undo.
- Effect masks while painting (same feature, Magnus 2026-12-06 "big pixel blocks"): the canvas
  redraws only what a stroke's live preview showed, and that preview never re-rendered the live
  effects, so tiles kept the old effect. Now `LiveStroke::refresh_live_effects` (brush_cmds.rs)
  re-renders the layer's live stack under the stroke (every step for an effect mask, every 4th for
  pixels); `strokes.rs` skips the "already shown" commit shortcut and `Session::hint_damage`
  (session/execute.rs) keeps the full damage for live-effect layers; `render_in` caches a stage's
  output before its mask (`unmasked` keys), so painting a mask only mixes again. Test
  `the_canvas_preview_and_redraw_match_a_full_render`. On sync: re-check those three spots.
- Effect mask menu (same feature, Magnus 2026-12-06 "same right-click menu as other masks"):
  right-click on an effect's mask thumbnail: Disable/Enable, Delete (white again), Invert, Add/
  Subtract/Intersect Mask with Selection, Mask from Selection (engine `layer.liveEffects.stageMask`
  in `fx_layer_cmds.rs`, menu `smart_ui.rs` `stage_mask_menu`; a disabled one is crossed red).
  The Effects row shows no shared mask any more unless the layer already has one. Select and Mask
  and Mask Options are not in it yet.
- Names say Effects (same feature, Magnus 2026-12-06): the Layer › Smart Filter menu joined Layer ›
  Effects (Turn Off Layer's Effects, Delete/Disable Effects Mask, Effect Blending Options…); Clear
  Effects also clears a smart object's filters (`layer_style.rs`), so Clear Smart Filters left the
  menu. Row badge and drag tips, Rasterize Effects, Effect Color picker titles say Effects
  (`menu_catalog.rs`, `layer_row_ui.rs`, `smart_ui.rs`, `canvas_tool_menu.rs`, `layer_menu_ui.rs`,
  `comps_ui.rs`, `dialogs/layer_style*`, `smart_filter_dialog.rs`). The Effects rings sit at the row's far right, past the lock
  (`layer_row_ui.rs` `indicators`). On sync: keep these labels.
  Since the 2026-12-06 audit: engine commands that add their own menu items or search entries say
  Effects instead of Layer Style / Smart Filter (`menus/items.rs`, one rename for all), Filter ›
  Convert for Smart Filters reads Convert to Smart Object, and the old shared mask's items read
  Delete/Disable Shared Effects Mask (each effect's own mask has its right-click menu).
- Audit fixes (same feature, Magnus 2026-12-06 "fix every hole in the report"):
  - A live or smart filter reserves its working memory like a destructive one
    (`filters.rs` `apply_filter_to_surface_in`), and a stacked effect refuses a huge area
    (`fx_layer_cmds::style_stage_in`), so a filter on a huge layer is an error, not an abort.
  - Lock Transparency: a pixel layer's live filters keep its alpha, stage by stage
    (`smart_cmds/rendering.rs` `lock_alpha`); the lock is part of `masks_fingerprint`, so
    toggling it re-renders. Layer effects in the stack still draw outside, as in Photoshop.
  - An effect's colour swatch or gradient stop in Properties (and the effect overlay) opens the
    compact Color Picker through the swatch-widget route (`layer_style.rs` `panel_color`,
    `layer_style/color_picker.rs` `take_panel_request`/`set_panel_color`); before, only the
    dialog took the request, so nothing opened.
  - The live render memo holds up to 1024 layers (`LIVE_MEMO_ENTRIES`, was 32), so a file with
    many effect layers no longer re-renders them all after each edit.
  - Hide/Show All Effects, the Effects eye, Scale Effects, Create Layer and Image Size › Scale
    Styles see effects in the filter stack too (`fx_layer_cmds::{has_any_effects, stage_effects,
    scale_stage_effects, remove_style_stages}`; `fx_visibility_cmds.rs`, `extra_cmds.rs`
    `set_all_effects`, `layer_menu_cmds.rs`, `image_cmds.rs`). On a smart object the Effects eye
    and Hide All switch its stack (`filters_enabled`). On sync: keep these calls if upstream
    rewrites those commands.
  - PSD keeps Photo's layers: a layer PSD export bakes (live filters, a smart object with stacked
    effects, a hidden stack) or a smart object with painted effect masks also carries the layer
    as Photo has it, a one-layer `.pcraft` in private block `phLy` (`crates/io/src/hr_psd_layers.rs`,
    `psd_export/document.rs` `keep_original`). Opening the PSD in Photo restores it
    (`psd_import.rs` `finish_import`) unless the record's pixels or effects changed elsewhere (a
    fingerprint; then a warning). Photoshop still sees the baked pixels. An opened PSD's effects keep
    their `lfx2` block (`stack_styles` no longer clears `psd_raw`), written back verbatim while the
    stack holds exactly those effects. `Session::add_document` renders live stacks at once.
    On sync: if upstream starts using key `phLy`, rename ours.
  - A smart object that can't render (source missing, a Photoshop-only filter) keeps its layer
    effects on the layer when opened, instead of moving them into a stack where they would vanish
    (`fx_layer_cmds::adopt_styles`). A new or edited smart filter gets its stage id before the
    render (`smart_cmds/filters.rs`), so the stage cache is reused (toggling the top filter is instant).
  - Tests: upstream's unit tests that check filters changing pixels directly, or smart filter
    params without our `__hrId`, call `fx_layer_cmds::upstream_filters_for_test()` first (a
    test-only, per-thread switch that turns Live Effects routing off; 34 tests, marked `// fork:`).
    `tests/it/smart_psd.rs` skips `__hr*` keys, `tests/paste_style_options.rs` ignores the pasted
    stack's contents id, and `convert_profile_options` `rasterize_placed_freezes_...` is ignored
    (same look, effects sit in a different list). On sync: re-add the switch call to new or
    rewritten upstream filter tests that fail because the filter went live.

- Effects on groups and Vector layers (Magnus 2026-12-06: filters straight on a layer, a mask per
  effect, never destructive, as good on vector as on pixels):
  - What: a filter or effect on a group (a Vector layer is one) goes in the group's own Effects
    list, live, like on a pixel layer; it no longer becomes a Smart Object. The stack runs on the
    group's children composited on their own (`fx_layer_cmds::group_source`), re-rendered when a
    child changes (`group_fingerprint`, tile addresses held weakly in the memo) and during a brush
    stroke inside it (`brush_cmds` `refresh_group_effects`). The compositor draws such a group's
    render instead of its children (`Layer::live_group`; CPU `content.rs`, `composite.rs`,
    `extents.rs`, `fx_cache.rs`, native/CMYK fast paths fall back; GPU `planner.rs` `content`,
    `lower.rs`, `fx.rs`). A group with Effects renders isolated (no pass-through).
  - Fill layers too (2026-12-06; a new document's Background is a Solid Color fill): filters and
    effects go in the fill layer's Effects list, run on its fill rendered alone
    (`fx_layer_cmds::fill_source`, `fill_fingerprint`), and the compositor draws their render
    (`Layer::live_active` takes Fill; CPU `content.rs`, `composite.rs` `occludes_below`,
    `fx_cache.rs`, `cmyk.rs`; GPU `planner.rs` `content_pass`/`content`, `lower.rs`). The layer
    stays a fill layer (its colour stays editable).
  - PSD (2026-12-06): a stack of effects, then filters, then effects (no effect between two
    filters) goes to PSD as a Smart Object too: the effects before the filters on the layer inside
    it, the ones after on the Smart Object layer, so a type layer with a shadow and a blur stays
    editable text in Photoshop (`psd_export/document.rs` `as_smart_object`). Only effects between
    filters, painted effect masks or channel limits still turn the layer into pixels.
  - Background renders (2026-12-06): a stack whose last render took 120 ms or more no longer
    holds up the edit. The layer keeps its last render while a worker renders the new one
    (`cmd/hr_live_async.rs`: `schedule`, `install` from `Session::poll_jobs`, no history step,
    only when the layer's inputs are unchanged); Undo/Redo and edits made meanwhile are caught by
    the same poll (`fx_layer_cmds::stale_live`). Mid-stroke refreshes skip slow stacks
    (`brush_cmds`). A stack that fails to render says so in the status bar. Switched on only in
    the app (`apps/photocraft/src/main.rs`), so tests, CLI and scripts render inline as before;
    `ui-egui/src/app/frame.rs` keeps frames coming while a render runs.
  - Effect masks (each effect's own and a live filter mask) move, transform and resize with the
    layer: `ops.rs` `translate_layer_wrapped`, `transform_cmds.rs` `apply_transform`,
    `image_cmds.rs` `for_each_surface` (also moves the live render).
  - A filter on some colour channels (Channels panel) is live too: the channels go in the stage's
    params (`STAGE_CHANNELS`, `__hrChannels`) and `smart_cmds/rendering.rs` keeps the other
    channels. Lens Blur with an alpha-channel depth is still refused as a live filter.
  - Mask Options for an effect's mask: Properties shows Density and Feather while an effect mask
    is targeted (`mask_props_ui.rs` `effect_mask_properties`, `properties.rs`), through
    `layer.liveEffects.stageMask` action `options`; the mix blurs the feather in
    (`fx_layer_cmds::effective_stage_mask`, `smart_cmds/rendering.rs`). No Select and Mask for
    effect masks yet (load the mask as a selection, refine it, then Effect Mask from Selection).
  - PSD: a layer or group whose Effects are only filters Photoshop has (no layer effects, no
    painted effect mask, no channel limit) is written as a Smart Object with those filters as
    Smart Filters, its contents the layer itself (a group: its layers) as an embedded PSD, so the
    filters stay editable in Photoshop (`psd_export/document.rs` `as_smart_object`). Anything
    else is still written as the rendered pixels. Photo keeps its own layer in `phLy` either way.
  - Fixed: Photo's own layers in a PSD (`phLy`) came back unreadable about half the time (a block
    of odd length was read back a padding byte longer, and the ZIP inside wants its end record
    last): `hr_psd_layers::zip_only` cuts the bundle at its real end.
  - Tests: `fx_layer_cmds/hr_group_fx_tests.rs`.
  - On sync: upstream changes to group compositing (pass-through, group effects) must keep the
    `live_group()` guards; new group recursions in compose/gpu need one too.
- 2026-12-06: a filter never lands on a targeted effect mask. With an effect's mask selected,
  adding a filter (Filter menu, Layer › Effects, the Effects plus) adds a new live effect to the
  stack, as Magnus expected; painting, fills and Image › Adjustments (⌘I) still edit the mask, and
  so do filters while the mask is shown on its own (⌥-click). Photoshop instead filters the
  targeted smart-filter mask. Files: `ui-egui/src/app/targets.rs` (`follows_effect_mask`, used in
  `with_mask_target`), `dialogs/filter_dialog.rs` (two call sites), tests in
  `panels/smart_ui.rs`. On sync: new places that call `follows_filter_mask` in the shell should
  call `follows_effect_mask` instead.
- 2026-12-06: effect mask menus. Right-click an effect's mask: "Clear Effect Mask" (all white;
  replaces Delete, which did the same, since every effect keeps a mask; engine action `clear`) and
  "Apply Filter to Mask" (Gaussian Blur, Motion Blur, Median, Add Noise, Minimum, Maximum), the
  deliberate way to filter a mask (`app/targets.rs` `filter_on_mask`, action `ui.hrMaskFilter` in
  `panels/layers.rs`). The "Effects" row now always shows the overall Effects mask (the stack's
  shared filter mask, saved as before), as small as an effect's own mask; it masks the whole
  stack's result, and each effect's own mask still applies inside it. Its right-click menu:
  Disable/Enable, Clear, Invert, Apply Filter to Mask (`smart_ui.rs` `fork_header_geometry`,
  `fork_effects_mask_menu`, `fork_mask_filter_menu`).
- 2026-12-06: an effect's settings window (double-click) is movable and no longer locks the
  image. Drag it by its title or background; it reopens where it was left (one place for plain
  effects, opening in the middle, and one for effects with handles, opening at the right). A
  click on the image no longer closes it; pan and zoom work under it. Effects that place things on
  the image get their handles while the window is open, as in Filter › Blur Gallery: Field, Iris,
  Spin Blur and Tilt-Shift use upstream's pins (`blur_pins`: click to add a pin, drag pins, rings
  and shape handles, ⌫ removes the selected pin; flat `centerX`/`centerY` params become the first
  pin, `blur_pins::adopt_live`); Radial Blur's and Lens Flare's centre, Lighting Effects' light
  and target, and Path Blur's start and end get draggable points (`panels/hr_fx_handles.rs`), the
  numeric fields stay. Why: Magnus found the centred, locked window useless for Field Blur. Files:
  `panels/hr_fx_props.rs` (window, `canvas_fields`, `with_canvas_fields`, `canvas_handles_active`,
  `pin_delete_key`, `note_canvas`), `panels/hr_fx_handles.rs`, `// fork:` lines in
  `dialogs/blur_pins.rs` (`canvas`/`draw` split into `canvas_on`/`draw_fields`, `adopt_live`),
  `dialogs.rs` (`add_free_rect`), `canvas.rs` (`under_dialog`, `pinning`), `canvas/paint.rs`,
  `input/shortcuts.rs`. On sync: if upstream changes `blur_pins::canvas`/`draw`, keep the split;
  new on-image point params (`*X`/`*Y` pairs) can be added to `hr_fx_handles::PAIRS`.
- 2026-12-07 Drag effects between layers: drag an effect's row (or the whole "Effects" row) onto
  another layer's row, or between rows of its Effects list, to move it there; ⌥-drag copies it.
  Works on every layer that takes effects (pixel, type, Vector/group, fill, smart object,
  Adjustment Layer), not only smart objects as upstream's Smart Filter drag. Each effect keeps
  its own mask (re-keyed so ids can't clash); the whole list brings the Effects mask when the
  target has none. One undo step. Reorder within a list was already there. Why: Magnus couldn't
  drag a Gaussian Blur to another layer. Files: `crates/engine/src/cmd/fx_layer_cmds/hr_transfer.rs`
  (`layer.liveEffects.transfer`, tests), one spec in `fx_layer_cmds.rs`; `// fork:` in
  `panels/smart_ui.rs` (`drop_action` now sends the new command, `takes_dropped_effects`,
  `cross_drop`, `drop_on_row`). On sync: if upstream changes `layer.smartFilter.transfer` or the
  Smart Filter drag, keep sending `layer.liveEffects.transfer`. Vector effects (Symmetry,
  Offset Path) never move: they generate their Vector layer's shapes.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Effect Blending Options apply live (since 2026-12-17)

- What: an effect's Blending Options (Mode and Opacity per effect, from the sliders icon, the
  effect's right-click menu, the Properties header or Search) open a small movable overlay that
  changes the image while you drag, for every effect kind (pixel, vector, layer styles). OK,
  Enter or a click outside keeps it (one History step), Cancel/Esc puts it back. No preview
  thumbnail or spinner any more.
- Why: Magnus: upstream's Smart Filter Blending Options dialog only changed the image after OK
  (its preview rendered a second copy of the whole live stack that never reached the canvas)
  and showed an empty area with a spinner.
- Files: `crates/ui-egui/src/panels/hr_fx_blend.rs` (new), `panels.rs` (mod line), `app/frame.rs`
  (draws it), callers in `panels/smart_ui.rs`, `panels/hr_fx_menu.rs`, `panels/hr_fx_props.rs`,
  `menus/invoke.rs` (`layer.smartFilter.blendingOptions` without values now opens the overlay and
  returns `{"overlay": "blendingOptions"}`), `panels/hr_fx_window.rs` (`clicked_outside` shared),
  `dialogs/smart_filter_dialog.rs` (Mode/Opacity form split out as `blend_form`, `// fork(live-effects)`).
- On sync: upstream's `smart_filter_dialog` stays in place (its tests still use it); if upstream
  changes its form, keep `blend_form` as the shared piece.
- 2026-12-17: the layer's Blending Options overlay (`hr_fx_window.rs` `show_blending`) is movable
  too and opens where it was last left (it was pinned to the middle of the screen, over the image).
  Same for both overlays: drag by the title or background; a press on them is not a press on the image.

### Effects that stopped showing (since 2026-12-08)
- What: live Effects no longer go silently inactive. A stack counts as up to date only when the
  render the layer shows right now was made from the inputs it has now (filters and settings,
  stage/Effects masks, layer masks, Lens Blur depth, canvas, format, global light, pixels or a
  group's children). Before, the source memo (`LIVE_MEMOS`) was written when a render *started*,
  so a background render (`hr_live_async`) that was cancelled, dropped because another job ran, or
  never installed left the stack marked "rendered" while it showed an old render or none; only an
  edit or Undo that changed the layer's pixels brought the effects back. The memo also ignored
  settings, so anything changing them without an explicit re-render went unseen.
- Why: Magnus saw Inner Glow, Stroke and Bevel on a Vector layer stop showing although switched on,
  several times, and could not get them back.
- Files: `crates/engine/src/cmd/fx_layer_cmds/hr_shown.rs` (new: `stamp`, `note`,
  `shows_current`, tests), `fx_layer_cmds.rs` (`refresh_live`, `stale_live` use `shows_current`;
  `refresh_live_layer_in` calls `note`; `live_stale`/`group_stale` removed; `LIVE_MEMOS` now only
  picks the stage-cache key), `hr_live_async.rs` (`stamp` shared, `install` notes the installed
  render and rescans after a dropped one).
- On sync: upstream has none of this (fork-only Live Effects).
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Tests (since 2026-12-06)
- What: 507 of upstream's interface tests (504 at the audit) (`photocraft-ui-egui` lib) carry
  `#[ignore = "fork(upstream-fixes): ..."]` (`"fork: ..."` until 2026-12-12): they check UI Photo replaced or changed on purpose (old colour
  picker and Layer Style dialogs, New Document tabs, toolbar and options-bar icon, themes and
  Apply in Preferences, rasterize prompts, vector tools, Layers rows...), or need fonts or a GPU
  the cloud test machine lacks (26, own reason text). Real faults they showed were fixed instead:
  the UI Brightness slider and its number now have accessible names (`prefs_ui/appearance.rs`),
  and the canvas menu test accepts Photo's `hr.*` actions. Engine test changes: see Live Effects ›
  Audit fixes. Result 2026-12-06: engine lib + integration all green; UI lib 6564 pass, 0 fail
  (`jobs_ui` `a_running_save_shows_...` can time out under load; passes alone).
- Bug hunt 2026-12-06 (phase 5): filters accept `"destructive": true` again (the strict param
  check rejected it, so "apply to pixels" never worked; `filters/validation.rs`);
  `multi_channel_editing` small-selection test uses it (channel filters are live now); the Select
  and Mask outputs test lists Effect Mask; the save-progress tab test finds any of the tab's
  accessibility nodes (Photo lists it twice). Engine lib + integration + panic_hunt green, UI lib
  green.
- 2026-12-12 (feature review job J8, "fix everything"): the 10 biggest switched-off files gone
  through: Preferences, SVG Smart Object, Vector paint, Rasterize prompt, New Document, Shape box,
  Type canvas, Layer transfer, Layer rows, Docking, plus `panels.rs` (toolbar/title). 179 ignores
  there → 31; 27 tests of UI that is gone deleted (themes and Apply in Preferences, the Studio
  lock button, Layer Style from the fx button, toolbar header/Quick Mask buttons, Studio floating
  Properties, the drawn document title, choose-an-editor and Convert-to-Smart-Object prompts,
  preset-resolution cards, screen pick in the colour popover); ~120 adapted to Imagine and running
  again (UI Brightness, live Preferences with Close, Vector/AI/PDF Smart Objects editing in
  Imagine/Illustrator, painting a type/SO/fill layer on a new layer, filters live on type, the card
  prompts, New Document cards and Add/Delete presets, compact colour picker, Shift for proportions
  in the shape box, the fork's tab labels and toolbar slots). The 31 left each say why: a CJK
  font the cloud lacks (14), a GPU (1), upstream row/dock geometry to re-measure (8), and canvas
  Move drags onto another tab (8: the press starts no drag in the test harness; check in the app).
  Also fixed: `failed_preference_saves_are_retried` and `the_eyes_on_the_effects_rows_...` (failing
  since earlier fork changes). Production code: only `prefs_ui.rs` test-only imports.
  Whole UI lib 2026-12-12: 6670 pass; 68 failures in other files came from other fork changes
  before this job (listed to the feature-docs thread).
- 2026-12-12 (job J9, "fix everything"): the 64 failures left (68 counted by J8; 4 had gone) all
  fixed, none switched off or deleted. Real faults fixed in the app (own commits): a long prompt
  question shown twice, Lock Image Pixels refusing a Smart Object's effect mask, the selected-mask
  overlay copy redrawing the whole Alt-click mask view per brush step, Lock Others without a
  Search place, and the lock toast leaking between parallel tests. The rest check UI Imagine
  changed on purpose and were adapted: Blend Mode/Opacity/Fill live in Properties (found by name,
  taller test windows, the Background shows Document properties), tool letters enter a group at
  its main tool and V never gives the Artboard tool, the Filter menu reads Effects (via
  `hr_labels::top_menu`) and opens tabs (the tall-menu scroll test uses Layer), ⌘⌥C is Copy Full
  Layers (the Help-field test uses ⌘⌥I), masks start black/white and reset on each entry,
  adjustment layers get no mask unless Panel Options turns it on, `\` switches the overlay
  preference, locked layers answer with the toast, Crop's Delete Cropped Pixels starts off, glows
  and Stroke have Ignore Artboard Edges, the Layers header ends in the type menu, an effect's
  settings open in Properties, and Lens Flare joins the proxy-approximate previews (diff 0.7 %).
  Whole UI lib: 6745 pass, 0 fail (`jobs_ui` `a_running_save_...` still times out under load only).
- Why: Magnus 2026-12-06 picked "switch off the old ones, fix the real faults".
- Files: the test files themselves (`git grep -n 'ignore = "fork(upstream-fixes' crates`).
- On sync: upstream changes to an ignored test merge as usual; if upstream deletes one, drop it.
  New upstream tests that fail here: check whether they show a real fault before ignoring them.
- Area: [docs/fork/upstream-fixes.md](docs/fork/upstream-fixes.md)

### Delete layers without asking (since 2026-12-05)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: the Layers panel's trash button deletes the selected layers at once, no "Delete layer?"
  prompt (Undo brings them back). After a click in the Layers panel, Delete or Backspace deletes
  the selected layers in one History step, even while a path tool has anchors or a work path
  selected on the canvas, as long as the pointer is over the panel; with the pointer over the
  canvas, selected anchors or a selected path go instead (2026-12-06 audit). A pixel selection keeps Edit › Clear (clears the pixels), and a
  targeted layer mask is deleted first, as the key does elsewhere. Typing in a field is untouched.
- Why: Magnus finds the confirmation redundant (Undo is enough) and wants to delete layers from
  the keyboard after picking them in Layers.
- Files: `ui-egui/src/input/hr_layers_delete.rs` (new), `input.rs` (module), `input/shortcuts.rs`
  (`handle_keys`), `panels/layers.rs` (`note_panel` call; trash sends no `__trash`),
  `panels/mask_thumbs_ui/tests.rs` (trash test expects no prompt). All `// fork:`.
  `dialogs/delete_layer_prompt.rs` is left as upstream; nothing opens it any more.
- On sync: if upstream changes the trash click, keep it sending plain `layer.delete`; keep the
  `hr_layers_delete::keys` call before the pen/work-path key handlers.

### Delete in Layers deletes only what is selected (since 2026-12-06)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: a middle-click in Layers deletes exactly the item under the pointer, at once (Undo brings
  it back): a layer row, its layer or vector mask thumbnail, one effect row, an effect's own mask
  (made white again), the Effects row (all effects) or the shared effects mask. Delete/Backspace
  with an effect, an effect mask or the Effects row selected deletes only that, not the layer.
- Why: Magnus wants quick deletes of single items and found it confusing that Delete on a
  selected effect deleted the whole layer (our layer-delete key ran before upstream's smart filter
  key handler).
- Files: `ui-egui/src/input/hr_layers_delete.rs` (`selected_effect_item`, `middle_clicked`,
  `stage_mask_delete`), `panels/layer_row.rs` (`fork_middle_delete`), `panels/smart_ui.rs`
  (`fork_middle_delete`, effect-mask and shared-mask thumbs), `panels/layer_drag.rs` (style
  effect rows). All `// fork:`.
- On sync: if upstream adds its own middle-click or Delete handling for these rows, keep ours
  (one item at a time, no prompt).

### New Bleed Guide (since 2026-12-05)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: View › Guides › New Bleed Guide… asks for the bleed in mm (default 3 mm; a bare number
  is mm, other units and arithmetic work) and a colour (the guide colour boxes, magenta by
  default), then adds four guides that far in from each canvas edge in one undo step
  ("New Bleed Guides"). The canvas edge is the outer bleed edge; the guides mark the trim. The
  last values are remembered (since 2026-12-12 also across restarts). Command: `view.newBleedGuide`
  `{"bleed", "color"}`.
- Why: Magnus prepares print files and wants trim lines for a given bleed in one go.
- Files: `engine/src/cmd/edit_cmds.rs` (`new_bleed_guides`, spec next to `view.newGuide`),
  `ui-egui/src/dialogs/hr_bleed_guide.rs` (new), `dialogs.rs` (body, route, confirm, module,
  `open_command_dialog`), `lib.rs`, `menu_catalog.rs`, `menus/view_cmds/dispatch.rs`,
  `menus/view_cmds/dialogs.rs`. All `// fork(guides-fields-text):`.
- On sync: keep the catalog row after New Guide Layout…; if upstream reshapes guide colours or
  command dialogs, move the arms along.
- 2026-12-12: the guides go around the active artboard (`hr_canvas::rect`), not the hidden area
  that holds every board.
- 2026-12-12: the Bleed field is read by the number fields' parser in the dialog (`in_mm`), so
  brackets, powers and an unfinished `3+` work as in every other number field; the engine reads
  only what that parser can't (a percentage).
- 2026-12-12: the last bleed and colour are kept in Preferences (`prefs.dialogs["view.newBleedGuide"]`),
  so they come back after a restart (Magnus said yes in the feature review).

### Guide colours as clickable boxes (since 2026-12-05)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: New Guide / Edit Selected Guides and New Guide Layout show Color as a row of boxes
  (the nine guide colours, then a "+" box for Custom… that opens the Color Picker) instead of
  a dropdown. The chosen box is ringed.
- Why: Magnus finds one click on a box much faster than opening a list.
- Files: `ui-egui/src/dialogs/new_guide_ui.rs` (`color_swatch_row`, `SwatchPick`, body),
  `dialogs/guide_layout_ui.rs` (`preset_for`, colour group; `color_options` removed),
  `dialogs/guide_layout_ui/tests.rs`. All `// fork:`.
- On sync: if upstream changes these dialogs' Color rows, keep the box row; new guide colours in
  `GUIDE_COLORS` appear as boxes automatically.

### Double-click a guide to edit it (since 2026-12-05)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: double-clicking a guide with the Move tool selects it and opens Edit Selected Guides
  (position, orientation, colour) instead of Preferences › Guides, Grid & Slices. The guide's
  right-click menu keeps Edit Selected Guides and gains "Guide Preferences…" at the bottom.
- Why: Magnus edits single guides far more often than their preferences, and right-click was
  the only quick way in.
- Files: `ui-egui/src/canvas.rs` (the `Tool::Move ... double_clicked()` arm, `// fork:`),
  `canvas/canvas_tool_menu.rs` (`GUIDE_MENU`, `// fork:`), `canvas/guide_select/tests.rs`.
- On sync: if upstream changes the guide double-click or `GUIDE_MENU`, keep double-click →
  `view.editSelectedGuides` and the Guide Preferences… row.

### Swatches by folder (since 2026-12-05)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: the Swatches panel lists folders (name, colour count, a strip of its colours); a click
  opens one, and it fills the panel with a "Folders" back row and its colours as rounded tiles
  that stretch to the panel width (Small, Medium, Large with names; tooltip with name and hex;
  accent ring on the selected one). Double-click or right-click › Edit… opens Edit Swatch
  (colour through the Color Picker or typed hex, name, folder; `swatches.edit` command added in
  `engine/src/cmd/swatch_cmds.rs`; since 2026-12-12 the colour is only sent when changed, so a
  CMYK swatch keeps its inks on a rename or move). Right-click also: Rename, Copy Hex, Move to, Delete; on folders
  Open, Rename Folder, Delete Folder (since 2026-12-12 it asks first on a small card: "Delete the
  folder “X”?", with how many colours go and that it can't be undone; Delete Folder / Cancel).
  Footer (pinned to the panel's bottom edge): tile size as
  a segmented control with drawn grid glyphs, New Folder (created, opened and named
  in place), Add the foreground colour (into the open folder), Delete. The open folder is saved
  (`PresetUi::hr_swatch_open`). The Swatch Picker suggests the open folder first and the panel
  follows the folder chosen there. Replaces the old flat list with the size slider. Since
  2026-12-12 swatch names only need to be unique inside their folder (upstream: across the whole
  library), so two client folders can each have a "Primary"; a swatch moved into a folder that
  has its name gets " 2" there. Commands take `group` to say which one; the panel, Edit Swatch
  and the picker's swatch clicks pass the open folder.
- Why: Magnus keeps one folder per client and only wants to see that client's colours, laid out
  so they are easy to pick, in a more modern panel.
- Files: `ui-egui/src/panels/swatches_ui/hr_view.rs` (new), `panels/swatches_ui.rs` (mod +
  `hr_panel`), `panels/dock.rs` (calls `hr_panel`), `panels/preset_panels.rs`
  (`hr_swatch_open`), `dialogs/hr_swatch_pick.rs` (also Edit Swatch and the Delete Folder
  question, `open_delete_folder`), `dialogs/hr_card_prompt.rs` (its card arm),
  `engine/src/cmd/swatch_cmds.rs` (`swatches.edit`).
- On sync: upstream's `swatches_ui::panel` (shared preset browser) stays untouched and its tests
  still use it; if upstream adds Swatches features there, port them to `hr_view.rs`. Per-folder
  names are `fork(colour)` lines in `swatch_cmds.rs` (`unique_in`, add, rename, edit, move,
  newGroup, import, reset-append); if upstream touches those, keep the per-folder rule and its test
  `swatch_names_are_unique_per_folder_only`. Folder
  drag-reordering is not in the new view (the stored order is still honoured).

### Swatches feed the open Color Picker (since 2026-12-05)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: while a Color Picker is open (Solid Color, foreground, any colour swatch), clicking a
  swatch in the Swatches panel sets the picker's new colour (a CMYK swatch with its inks); the
  foreground stays. Folders and the "Folders" back row also work then, so any folder can be
  browsed. Before, the picker's modal layer swallowed panel clicks and only the canvas sampled.
- Why: Magnus picks his client colours from the Swatches panel into fills, as in Photoshop.
- Files: `crates/ui-egui/src/panels/swatches_ui/hr_view.rs` (`picker_click`/`picker_hover` read
  the raw click like the canvas eyedropper does), `panels/swatches_ui.rs`
  (`use_swatch_in_picker`), `dialogs/color_picker_ui.rs` (`set_new_color`); `// fork:` lines.
- On sync: if upstream lets panels take input under its dialogs, or adds its own swatch-to-
  picker path, drop ours and keep the behaviour.

### Swatch Picker tool (since 2026-12-05)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: a new tool in the Eyedropper group (key I, own row in Keyboard Shortcuts). Each click
  on the canvas samples the colour like the Eyedropper (same Sample Size and Sample settings)
  and opens a small "New Swatch" dialog: Name (the hex to start with) and Folder (the Swatches
  groups, plus "New Folder…" with a name field). The last folder is remembered
  (`hr_swatch_folder` in tool options), so Enter alone adds the next colour to the same set.
  OK runs `swatches.add`, which creates a missing folder. Icon: Hugeicons "swatch"; pointer:
  the standard arrow with icon box.
- Why: Magnus builds swatch sets straight from images and wants it fast: click, Enter, click.
- Files: `ui-egui/src/dialogs/hr_swatch_pick.rs` (new), `state/tool.rs` (`Tool::SwatchPicker`,
  label, key), `state/tool_options.rs`, `panels/toolbar.rs`, `icons.rs`, `icon_data.rs`,
  `icon_huge.rs`, `assets/icons/swatch-picker.svg`, `assets/icons/hugeicons/swatch.svg`,
  `scripts/fork/hugeicons.py` (RENAME), `canvas/tool_input.rs`,
  `canvas/tool_cursor/hr_icon.rs`, `dialogs.rs` (body, route, confirm, module), `lib.rs`,
  `engine/src/shell_commands.rs` (`tools.select.swatchPicker`), plus `Tool::SwatchPicker` arms
  in exhaustive matches (search `SwatchPicker`).
- On sync: new upstream exhaustive `match tool` blocks need a `Tool::SwatchPicker` arm (usually
  next to `Tool::ColorSampler`). Keep `Tool::ALL` and `shell_commands::TOOLS` in the same order.

### Style Picker tool (since 2026-12-07)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: a new tool in the Eyedropper group of both toolbars (key I, own row in Keyboard
  Shortcuts), Illustrator's Eyedropper on objects. With shapes selected, a click on another
  vector shape gives them its fill (colour or gradient), stroke (paint, width, dashes, caps,
  joins, alignment) and layer opacity in one History step ("Copy Style"); a Vector layer in the
  selection means all its shapes. A type layer gives (and takes) its text colour. Alt-click:
  the clicked object takes the selection's style. Shift-click: only the colour under the
  pointer, as the selection's fill. With nothing else selected, the click makes the clicked
  style the next shape's Fill/Stroke chips and stroke options. Locked layers are skipped. Icon:
  Hugeicons "paint-roller"; pointer: the standard arrow with icon box.
- Why: Magnus (2026-12-07) wants to select an object and eyedrop another to copy its fill,
  stroke colour and stroke size, as in Illustrator.
- Files: `engine/src/cmd/hr_style_picker_cmds.rs` (new, `vector.copyStyle`), `engine/src/cmd.rs`,
  `engine/src/shell_commands.rs` (`tools.select.stylePicker`), `ui-egui/src/tools/hr_style_picker.rs`
  (new), `tools.rs`, `tools/hr_shape_paint.rs` (`adopt`, split out of `sync`),
  `canvas/tool_input.rs`, `canvas/tool_cursor/hr_icon.rs`, `state/tool.rs` (`Tool::StylePicker`,
  label, key), `panels/toolbar.rs`, `panels/hr_vector_toolbar.rs`, `panels/hr_artboards.rs`,
  `tools/tool_reset.rs`, `icons.rs`, `icon_data.rs`, `icon_huge.rs`, `icon_optical.rs`,
  `assets/icons/style-picker.svg`, `assets/icons/hugeicons/paint-roller.svg`,
  `scripts/fork/hugeicons.py` (RENAME; `knife` pinned to its own drawn icon).
- On sync: as the Swatch Picker: new upstream exhaustive `match tool` blocks need a
  `Tool::StylePicker` arm; keep `Tool::ALL` and `shell_commands::TOOLS` in the same order.

### Math in every number field (since 2026-12-05)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: every number field takes arithmetic (`+ - * / ^`, brackets, units), and an unfinished
  entry reads as what was typed so far (`1024-` is 1024, `(2+3` is 5) instead of an error. The
  guide dialog's Position is worked out in the UI with the same parser (brackets and powers
  too), so "1024-" no longer turns into "1024 px-" and an error. The few plain egui DragValues
  that had no parser (RAM limit, JPEG quality, web preview zoom, arrowhead sizes, a prefs
  percent) now use the shared one.
- Why: Magnus wants to type sums in any box, like Illustrator/Figma, without errors mid-typing.
- Files: `ui-egui/src/widgets/numeric_expression.rs` (`completed`, `strict`),
  `widgets/tests.rs`, `dialogs/new_guide_ui.rs` (`evaluated`, `engine_text`), and
  `.custom_parser(crate::widgets::parse_num)` on DragValues in `prefs/prefs_ui/graphics.rs`,
  `prefs/prefs_ui/fields.rs`, `dialogs/jpeg_options_ui.rs`, `dialogs/file_ui/web_preview.rs`,
  `tools/vector_ui/options.rs`.
- On sync: if upstream changes the expression parser, keep the "try as typed, then completed"
  fallback. New upstream DragValues should get `custom_parser(parse_num)`.

### Hugeicons (since 2026-12-05)
- What: the app draws Hugeicons Free (stroke rounded, MIT) instead of Tabler: 175 of the 196 icons
  in `assets/icons/`. Call sites keep upstream's Lucide names; `icon_huge.rs` maps a name to the
  SVG in `assets/icons/hugeicons/`, and `icons::white_icons_raw` takes Hugeicons first, then Tabler,
  then the original. The 21 with no good Hugeicons match keep their Tabler or upstream glyph:
  Remove (bandage-sparkle), clip below/release, crop overlays diagonal/golden ratio/golden
  spiral/triangle, font similar, gradient, history brush, marquee row/column, painting symmetry,
  Freeform Pen, slice select, spirit level, symmetry diagonal/dual, text warp, threshold, vertical
  type mask. The SVGs are written with the app's 1.75 stroke (Hugeicons draws 1.5) so they match
  the fallbacks; `star-filled` is Hugeicons' star filled. The toolbar's optical sizes, the
  pointers' points and the Pen nibs are re-measured on the new glyphs.
- Why: Magnus prefers Hugeicons' look, and its families of tool variants (pen, pen add, pen
  minus; pointer add/subtract selection) for modes. Every pick was shown to him first in an icon
  atlas (https://claude.ai/artifact/25rDmR8pJmnZ2kHkD8AorC), where he can pick another icon.
- Files: `crates/ui-egui/src/icon_huge.rs` (generated), `assets/icons/hugeicons/` (SVGs and
  licence), `scripts/fork/hugeicons.py` (the name map; converts the npm package's JS arrays to
  SVG; rerun to regenerate), `// fork:` lines in `icons.rs` (`white_icons_raw`) and `lib.rs`,
  `scripts/fork/icon_optical.py` and `icon_optical.rs` (regenerated), the hotspots in
  `canvas/tool_cursor/hr_icon.rs` and `pen.rs` (`hotspot_in_box`) and the Pen hotspot tests in
  `canvas/tool_cursor/tests.rs`, a row in `ATTRIBUTION.md`. Tabler stays as the fallback set.
- On sync: nothing to merge by hand. An icon upstream adds shows its Tabler twin or Lucide glyph
  until it gets a line in the script's `RENAME` map (or has a Hugeicons twin of the same name)
  and the script is rerun; then rerun `icon_optical.py` if it is a tool icon. If upstream changes
  the Pen cursor tests, keep our nib positions.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Tabler icons (since 2026-12-04)
- What: the app draws Tabler Icons (MIT) instead of upstream's Lucide icons: 150 of the 196 in
  `assets/icons/`, including the Threshold adjustment (Tabler `square-half` replaces our own
  `threshold.svg`). Call sites keep upstream's Lucide names; `icon_tabler.rs` maps a name to the
  Tabler SVG in `assets/icons/tabler/`, and `icons::white_icons` swaps the bytes when it builds the
  icon set. Same 24 px grid, round caps, stroke 1.75 as before. 46 stay as they were, because
  Tabler has nothing close: upstream's own Photoshop glyphs (path ops merge, clip, distribute
  edges, symmetry, crop overlays diagonal/triangle, marquee row/column, type mask, text warp,
  vertical align, slice, sampler, gradient, spirit level, font similar/variable) and the
  Lucide-derived tool variants (pen family, eraser variants, brush replace, history brush, quick
  selection, magnetic lasso, Patch `lasso-select`, Remove `bandage-sparkle`, painting symmetry).
- Why: Tabler has far more icons than Lucide and is Magnus's standard in his other apps.
- Files: `crates/ui-egui/src/icon_tabler.rs` (generated), `assets/icons/tabler/` (SVGs and
  licence), `scripts/fork/tabler_icons.py` (the name map; rerun to regenerate), `// fork:` lines in
  `icons.rs` (`white_icons`) and `lib.rs`, a row in `ATTRIBUTION.md`.
- On sync: nothing to merge by hand. An icon upstream adds keeps its Lucide look until it gets a
  line in the script's `RENAME` map (or has a Tabler twin of the same name) and the script is
  rerun. If upstream renames an icon, its old name's line in the map just stops matching.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Effect layers (since 2026-12-04)
- What: Layer › New Adjustment Layer › Adjustment Layer (first in that submenu and in the Layers
  panel's fill/adjustment button; called "Adjustment Layer" in the UI as in After Effects, "effect
  layer" in code, command `layer.new.effectLayer`) makes an After Effects-style adjustment layer: a smart object whose contents are the live composite of
  the layers below it (its siblings, so inside a group only the group's layers). Effects are smart
  filters: anything from the Filter menu (and the adjustments that can be smart filters) stacks
  on it, with the usual per-filter on/off, order, settings, blending and filter mask. Opacity,
  blend mode and layer mask work as on any layer. After every edit the layers below are compared
  by tile pointers (no pixel reads); only when they changed is the composite below rendered again
  and the stack rerun. The composite below is the first stage in the smart filter stage cache, so
  editing one effect reruns only it and those above. Marker: an embedded smart source named
  `photocraft-effect-layer` with no bytes. Position is locked; a move or transform is undone.
  In the Layers panel it is its own kind, styled like an adjustment layer: a sparkles icon tile
  instead of a thumbnail, a white layer mask from the start, the sub-label "Effects" (no "Smart
  Object" or badge), an "Effects" header row over the stack (mask thumbnail only once it has a
  filter mask), "Adjustment Layer" in Properties; double-clicking the icon doesn't open Edit Contents.
  Each adjustment type also has its own Lucide icon (`adjustment_icon` in `layer_row.rs`, used by
  the Adjustments grid in `properties.rs` too; new files in `assets/icons/`, listed in
  `icon_data.rs` and `ATTRIBUTION.md`; `threshold.svg` is original).
  Known gaps: a brush stroke under it shows when the stroke ends, not while painting; Edit
  Contents and PSD export don't know the marker (PSD gets an empty placed layer).
- Why: Magnus wants to go a step beyond Photoshop: effect layers like After Effects, where any
  effect hits everything below.
- Files: `crates/engine/src/cmd/fx_layer_cmds.rs` (new), `// fork:` lines in `cmd.rs`, `lib.rs`,
  `session/execute.rs` (`edit_with` calls `fx_layer_cmds::refresh_all`),
  `cmd/smart_cmds/rendering.rs` (`render_in` takes its first stage from `fx_layer_cmds::source`),
  `cmd/layer_multi_cmds.rs` and `layer_multi_cmds/damage.rs` (`stack_pixels_equal`, `grow_hint`),
  `crates/ui-egui/src/menu_catalog.rs`, `crates/ui-egui/src/panels/layers.rs`, `layer_row.rs`,
  `smart_ui.rs`, `props_layout.rs`, `properties.rs`, `icon_data.rs`, `assets/icons/`,
  `ATTRIBUTION.md`.
- On sync: keep the three hooks; if upstream reshapes `render_in`'s placed stage or `edit_with`,
  re-attach them there. If upstream adds its own adjustment-style filter layers, ask Magnus which to
  keep.
- 2026-12-06: the render memo keeps up to 256 effect layers (was 8), so files with many effect
  layers no longer re-render all of them after every edit.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Toolbar editor with icons (since 2026-12-04)
- What: Edit > Keyboard Shortcuts and Menus > Toolbar is a visual editor. A live preview of the
  toolbar sits on top (sections, dividers, flyout triangles; the slot of the tool under the
  pointer is marked), then every flyout slot as a card of its tools (check box, icon, name, key
  cap), grouped by section headings and laid out in as many columns as the dialog is wide. A
  click shows or hides a tool and applies at once (the real toolbar follows); "Show All" replaces
  Restore Defaults. The dialog is wider (980 instead of 720) on every tab.
- Why: Magnus found the old narrow text checklist hard to use and wanted the icons and the whole
  dialog used; settings should apply instantly like Preferences.
- Files: `crates/ui-egui/src/prefs/prefs_ui/toolbar_editor.rs` (new), `// fork:` lines in
  `prefs_ui.rs` (module), `prefs_ui/dialogs.rs` (`toolbar_tab` delegates, dialog width) and
  `prefs_ui/shortcuts.rs` (passes `app`).
- On sync: if upstream changes `TOOL_SECTIONS`, the editor follows (check the five section names
  in `SECTION_NAMES`). If upstream reworks its Toolbar tab, keep ours and drop theirs, or adopt
  theirs if it already shows icons and applies live.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### AI Object Selection and Select Subject (since 2026-12-04)
- Area: [docs/fork/ai-selection.md](docs/fork/ai-selection.md)
- What: Object Selection (box, click and the hover Object Finder) uses SAM 2.1 Hiera-Small, and
  Select Subject / Remove Background use BiRefNet lite, both run locally on the CPU through ONNX
  Runtime (`ort` crate, prebuilt runtime linked statically at build time). The weights (about
  300 MB, SAM 2.1 Apache-2.0 from `vietanhdev/segment-anything-2.1-onnx-models`, BiRefNet MIT
  from `onnx-community/BiRefNet_lite-ONNX`) are downloaded once at start-up in the background into
  `%LOCALAPPDATA%\PhotoCraft\models`; until they are there, and in tests, CLI and web, the classical
  algorithms run as before. SAM's coarse mask is edge-refined with upstream's GrabCut band re-cut;
  BiRefNet's soft mask is used as is (hair). `PHOTOCRAFT_AI=0` turns it off,
  `PHOTOCRAFT_MODELS_DIR` moves the models.
- Why: Magnus found the classical Object Selection weak and wants the best open models.
- Files: new crate `crates/ml` (no workspace deps; stubs on wasm), `crates/algo/src/segment/ai.rs`,
  `// fork:` lines in `segment.rs`, `segment/subject.rs` (`select_subject_with`),
  `segment/grabcut.rs` (`object_select`, `object_at`), `crates/algo/Cargo.toml`, root
  `Cargo.toml`, `xtask/src/layers.rs`, `apps/photocraft/Cargo.toml` and `src/main.rs`
  (`photocraft_ml::enable()`).
- On sync: keep the three early-return hooks at the top of those functions; if upstream adds its
  own learned segmenter, compare quality and ask Magnus which to keep.
- 2026-12-06: when a model is wanted but can't run (still downloading, download failed, model
  error), the status bar says so and that the classic method was used (`photocraft_ml::take_notice`,
  polled in `ui-egui/src/app/frame.rs`); a failed download is retried in the background when the
  model is wanted, at most once a minute (`native.rs` `wanted`, `fetch_slot`).
- 2026-12-06: on Windows the models (SAM, BiRefNet, LaMa, Real-ESRGAN) run on the graphics card
  through ONNX Runtime's DirectML (fastest GPU preferred), falling back to the CPU if a model
  can't open there (`native.rs` `open`/`open_with`; `ort` feature `directml` for Windows in
  `crates/ml/Cargo.toml`; pyke's Windows binaries already contain DirectML).
  `PHOTOCRAFT_AI_CPU=1` keeps them on the CPU.
- 2026-12-12: Cancel during Remove Background is honoured after the model run; Search finds
  Object Selection, Select Subject and Remove Background by other apps' names (`hr_labels.rs`).
- 2026-12-12: every AI model download is checked against the SHA-256 its source publishes
  (`native.rs` `download_with`, `*_SHA256` constants, `depth::SHA256`, `genfill::FILES`; the
  Generative Fill runtime by GitHub's release `digest`); a mismatch deletes the file. New
  dependency `sha2` (MIT/Apache-2.0). Image Trace's Real-ESRGAN now comes from Qualcomm AI Hub's
  official ONNX export (BSD-3-Clause, fixed 128 px input: `upscale.rs` tiles in 128-px windows)
  instead of a third-party Hugging Face mirror. On sync: nothing upstream; if a model's source
  updates the file, update its URL and SHA-256 together.
- 2026-12-12 (feature review Q14): refine clicks. Right after Object Selection picks an object
  (click or box), and while nothing else changed, Shift-click next to it / Alt-click inside it adds
  a positive / negative SAM point and replaces the object instead of adding or subtracting a whole
  other object. Files: `engine/src/cmd/smartselect_cmds/hr_object_refine.rs` (new),
  `smartselect_cmds.rs` (three `// fork(ai-selection)` lines), `engine/src/lib.rs`
  (`object_refine` field), `algo/src/segment/ai.rs` (`object_with_prompt`). On sync: if upstream
  changes `object_at_point`/`object_selection`, keep the `refine` call first and `remember` after
  `apply`.

### Canvas right-click layer actions (since 2026-12-04)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: right-clicking the canvas with a selection tool and nothing selected shows the active
  layer's actions first (Blending Options, Duplicate/Delete Layer, Group from Layers, Convert to
  Smart Object / to Layers, Rasterize Layer / Layer Style, Free Transform), then Select All,
  Reselect, Color Range and Load Selection. Rows grey out like their Layer menu twins.
- Why: Magnus wants Free Transform and Smart Object one right-click away, as in Photoshop.
- Files: `NO_SELECTION_MENU` in `crates/ui-egui/src/canvas/canvas_tool_menu.rs` (`fork:` line),
  its label assertion in `canvas_tool_menu/tests.rs`.
- On sync: if upstream changes `NO_SELECTION_MENU`, keep our layer rows on top of theirs.

### Alt never touches the menu bar (since 2026-12-04)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: Alt alone, tapped or held, never focuses File or underlines the menu letters, and Alt as
  a modifier (wheel zoom, drags, clicks) leaves the bar alone too. F10 still puts the keyboard on
  the bar, and Alt+letter still opens that menu (with underlines).
- Why: Magnus zooms with Alt + wheel all the time; the menu bar lit up every time. The first fix
  only covered Alt used as a modifier; a plain Alt tap still focused File, which he doesn't want.
- Cause: the bar reads raw key events, where a held Alt's auto-repeat says `repeat: false`, so it
  re-armed the tap after the wheel had cancelled it. Underlines also showed whenever Alt was down.
- The highlight was upstream's own Photoshop-on-Windows imitation in `menu_keys.rs` (an Alt tap
  focuses the bar), not a Windows system menu.
- Files: `crates/ui-egui/src/menus/menu_keys.rs` (`fork:` field `alt_tap_focus`, default off;
  `fork:` lines in `show_underlines` and in `Keys::keys`, which drops the tap unless it is on).
  `menu_keys/harness_tests.rs`: upstream's tests turn it on with `Keys::allow_alt_tap_focus`
  (test only) in their harness builders; `fork_alt_alone_leaves_the_menu_bar_alone` covers ours.
- On sync: if upstream fixes the repeat themselves, take theirs; keep "letters only while Alt is
  held alone" in `show_underlines`.

### Short New Document dialog and Home presets (since 2026-12-04)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: File > New shows no category tabs and no Saved presets, only four big cards (two by
  two): Square (1024 x 1024), Full HD (1920 x 1080), Clipboard (when an image is copied) and
  Last used (the last document created). Since 2026-12-06 Clipboard and Last used come first, and only
  the card clicked shows selected (Last used no longer lights up beside a same-size Clipboard). It opens on Clipboard if there is one, else Last used.
  Preset Details stays on the right, always in full, and the cards are as tall as it. Save Preset
  is gone; instead an Add button beside the name field (2026-12-05) saves the settings as a preset
  with that name (same name replaces it). Saved presets come after the four cards (three rows,
  then scrolling), on Home too; right-click > Delete removes one. They are upstream's saved
  document presets (`document.presets.*`, kept in preferences). The Home screen shows the
  dialog's whole contents (cards and Preset Details, from `body`) with a Create button under
  them (2026-12-05), in a column as wide as that (`HOME_COLUMN`): a click picks a card, a double-click or Create makes the document. Custom
  background colour on Home opens the compact Color Picker right there (2026-12-06 audit; it used
  to open the whole New Document dialog over Home).
  The Clipboard card shows a clipboard icon and Last used a history icon (Hugeicons, base copies
  `assets/icons/{clipboard,history}.svg` with lines in `icon_data.rs`) instead of a page shape.
- Why: Magnus only ever uses these sizes and wants them one click away.
- Files: `crates/ui-egui/src/dialogs/new_doc_ui.rs` (`FORK_PRESETS`, `fork_cards`,
  `home_presets`, `body`), `crates/ui-egui/src/dialogs.rs` (two `fork:` width lines),
  `crates/ui-egui/src/canvas/start_screen.rs` (one `fork:` call).
- On sync: if upstream changes `body`, take theirs and re-apply: replace the tabs and grid with
  `fork_cards` two by two (height from the details column), drop `save_preset`, and add the
  `__forkPicked` default. Upstream's UI tests in `new_doc_ui/tests.rs` that click tabs or Save
  Preset no longer match our dialog.

### Home: presets stay on top, Recent scrolls (since 2026-12-09)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: on Home the app icon and New Document presets stay fixed at the top; only Recent (or the
  first-run drop area) scrolls. Its scroll area spans the page's full width, so the scrollbar sits
  against the window's right edge, and the mouse wheel scrolls Recent wherever the pointer is on
  Home (over the fixed top too). A window too short for the fixed top (under `HOME_MIN_SCROLL`
  left) scrolls the whole page instead.
- Why: Magnus could only scroll with the wheel over the column, the bar sat in the middle of the
  window, and he wants the presets always at the top.
- Files: `crates/ui-egui/src/canvas/start_screen.rs` (`start_screen`, `render_start_top`,
  `render_start_recent`, which replace `render_start_content`).
- On sync: if upstream changes `start_screen`, keep the split (fixed top, full-width scroll area
  for Recent, wheel forwarding).

### Tidier Layers panel (since 2026-12-04)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: the filter row (Kind dropdown and type icons) is hidden by default. The selected layer's thumbnail has no white border or white corner
  brackets; the targeted thumbnail (layer, mask or vector mask) always gets a purple outline round
  the whole box instead. Every row has Photoshop's dividers (a line under it and one beside the
  eye column), the clip arrow is drawn in full text colour, and a clip group's base has its name
  underlined. Right-clicking the empty area under the layers opens an Add menu (New Layer, New
  Group, Adjustment Layer, adjustment and fill layers) with the thumbnail choices in a submenu. Smart objects get a bigger, high-contrast badge (white
  page with a folded corner on a dark tile, like Photoshop's). Layer thumbnails always frame the layer's own pixels (Photoshop's Clip
  Thumbnails to Layer Bounds, forced on), scaled to cover the whole box and cropped (never
  letterboxed), with no checkerboard behind them; the two clip choices are hidden from the
  right-click menu (and since 2026-12-12 Panel Options › Thumbnail Contents and the panel menu's
  Clip Thumbnails to Layer Bounds too: `layers_empty_menu::SHOW_CLIP_CHOICES`, used in
  `layers_panel_ui.rs` and `layer_row_ui.rs` `panel_menu`, `fork(layers-panel)` lines). Since the second pass (2026-12-04): every thumbnail (layer, layer mask,
  vector mask, fill, adjustment, effect, type, smart object) is square with no border and as
  tall as the row, so it meets the divider above and below; a top-level one starts at the eye
  column's divider. Mask and vector mask thumbnails cover their box too. Solid Color and gradient
  fills fill the whole box, with the fill marker (line and small triangle) on a dark band along
  the bottom. The purple target outline is square and inside the thumbnail; badges sit inside it.
  Rows have no gap between them, so the dividers meet and the eye column's line runs through
  effect and Smart Filter rows too; the selected row is square, its outline drawn over the
  thumbnails. Small thumbnails get a compact one-line 28 pt row (Medium keeps 40).
  Third pass: the purple target outline is one drawing for every kind (`paint_brackets`): the
  thumbnail's rect snapped to whole physical pixels, four solid bars of one whole-pixel width
  inside it, clipped to it. Thumbnails, dividers and the eye column's line share one pixel
  geometry (`RowPixels`, `thumb_rect`, `paint_eye_divider` in `panels/layer_row.rs`; `snap` in
  `mask_thumbs_ui.rs`), so a thumbnail ends exactly on the divider at any UI scale. A hidden
  layer's thumbnails (layer and masks) are greyed out like its name.
- Why: Magnus never uses the filter row and wants the room for the layer list; he finds
  Photoshop's Layers panel clearer about where layers start and end and what clips to what.
- Files: `crates/ui-egui/src/state/panel_state.rs` (`// fork:` default `show_filters: false`,
  saved under the new key `showFilterRow` so the old saved `showFilters: true` is ignored),
  test in `panels/layers_panel_ui.rs`. Filter Options › Show in the panel menu still turns it on. Outline: `paint_brackets` in `panels/mask_thumbs_ui.rs` and
  `paint_target_brackets` and the thumbnail border in `draw_layer_thumb`, `panels/layer_row.rs`
  (`// fork:`). Dividers: `paint_row_background`; underline: `is_clip_base` and
  `paint_row_name`; arrow colour in `layer_row`, all in `panels/layer_row.rs`.
  Right-click on the empty area under the layers: `show_empty` in `panels/layers_empty_menu.rs`
  (add layers first, thumbnail choices in a Thumbnails submenu), called from `panels/layers.rs`;
  `open_menu` in `layers_empty_area_menu_tests.rs` opens the submenu.
  Thumbnails: `let clip = true` and `thumb_image_cover` in `app/thumbs.rs` (`layer_thumb`,
  `mask_thumb_kind`), `draw_layer_thumb`, `edge_to_edge_geometry`, `thumb_rect`,
  `paint_row_dividers`, `paint_selected_outline` and `EYE_GAP` in `panels/layer_row.rs`
  (`layer_thumb_fit` is kept only for upstream's test); `paint`, `paint_brackets` and
  `vector_thumb_image` in `panels/mask_thumbs_ui.rs` (its vector test now expects the cover crop);
  `paint_thumbnail`/`thumbnail_frame` in `dialogs/solid_fill_ui.rs`, the gradient one in
  `tools/gradient_ui.rs`; badges in `panels/smart_ui.rs`; sub-row dividers in `smart_ui.rs`
  (`filter_rows`) and `panels/layer_drag.rs` (`effect_rows`); `item_spacing.y = 0` in the rows'
  scroll area in `panels/layers.rs`. Upstream UI tests that measure row or thumbnail positions
  may need our numbers. `SHOW_CLIP_CHOICES` in `panels/layers_empty_menu.rs`. The Panel
  Options dialog's Thumbnail Contents setting has no effect while this holds.
  Smart object badge: `paint_smart_badge` in `panels/smart_ui.rs` (`// fork:` in `thumb_badge`).
- On sync: keep the default off. If upstream renames or reworks the filter row, ask Magnus.

### New Document tab on Ctrl+N (since 2026-12-06)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: File > New (Ctrl+N) no longer opens the New Document dialog. It opens a "New Document"
  tab at once: the Home screen (cards, Preset Details, Create) with, when documents are open, a
  tab strip showing their tabs and the selected New Document tab. Creating a document replaces
  the tab; clicking another tab or the New Document tab's x closes it. The dialog still opens for
  a custom background colour, and `file.new` with params still creates directly.
- Why: Magnus wants Ctrl+N to give a new tab right away, with Home in it.
- Files: `crates/ui-egui/src/canvas/tabs/hr_new_tab.rs` (new), `canvas/tabs.rs` (`mod` line and
  one call before `start_screen`), `menus/invoke.rs` (`file.new` without params).
- On sync: keep our `file.new` arm in `invoke.rs`. Upstream tests that expect Ctrl+N or an empty
  `file.new` to open the dialog no longer match.
- Enter (2026-12-06): Enter on the Home/New Document page creates the selected preset, like
  Create (a text field being edited commits first). Skipped while a dropdown or dialog is open,
  and (2026-12-07) while Search (Ctrl+Space) is open or a text field has the keyboard, so Enter
  in Search runs the found command instead of making a new document.
  File: `dialogs/new_doc_ui.rs` (`home_presets`, `fork:` lines).
- Clipboard card (2026-12-06): when Photo gets window focus back, Home reads the OS clipboard
  again; a newly copied image selects the Clipboard card at its size, and a selected Clipboard
  card follows size changes. Same file, `home_presets`.
- Arrow keys (2026-12-07): arrow keys move the selected preset card (two per row) and fill the
  details, while no field or dropdown has the keyboard. Same file, `body`.
- Save prompt (2026-12-12): closing an unsaved document from the strip kept its save prompt but
  then lost the New Document tab (Home clears itself when the document count changes). The strip
  now remembers the count (`PhotocraftApp::hr_keep_new_tab`, `lib.rs` + `app.rs` `fork(shell)`
  lines) and `hr_new_tab::follow_close`, called at the top of `home_screen_up` (`app/frame.rs`,
  one `fork(shell)` line), opens the tab again once the document has closed; Cancel leaves it.

### Centred Home screen (since 2026-12-05)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: Home has no left rail (New/Open buttons, Home, Learn, Website/Discord/GitHub) and no
  heading row. The app icon and name sit centred on top, with the New Document cards and Recent
  in a centred column (four cards wide) under them.
- Why: Magnus wanted Home less cluttered and clearly branded as Photo.
- Files: `crates/ui-egui/src/canvas/start_screen.rs` (`start_screen`, `render_start_content`,
  `HOME_COLUMN`, `allow(dead_code)` on the unused rail and buttons),
  `crates/ui-egui/src/panels/brand.rs` (`paint_icon`).
- On sync: if upstream changes `start_screen`, take theirs and lay it out again as one centred
  column calling `render_start_content`; keep the icon block in place of the heading row.

### Lock icon on every layer row (since 2026-12-04)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: each layer row has a lock as big as the eye (15 pt). Unlocked: a faint open lock that
  brightens under the pointer; a click locks the layer (Lock All). Fully locked: a filled lock in
  the accent colour; partly locked (transparency, pixels, position): the outline lock in the
  accent colour. A click on a locked one unlocks it (the Background becomes a normal layer, as
  upstream). Tooltip "Lock layer" / "Unlock layer".
- Why: Magnus found the lock too small next to the eye, wanted it always there, and the locked
  state clearly visible.
  Right-click on it: the partial locks (transparent pixels, image pixels, position, artboard
  nesting, all), checked when on, since the header's Lock row is gone.
- Files: `panels/layer_row_ui.rs` (`LOCK_W`, `paint_lock`, `paint_filled_lock`, the always-added
  `Indicator::Lock` in `indicators` and `reserved_width`); `lock_menu` in `panels/layer_row.rs`.
  The click is upstream's (`simple_lock_toggle` in `panels/layers.rs`).
- On sync: if upstream changes the indicators, keep the lock always present.

### Layers panel header: blend mode, Opacity and Fill moved to Properties (since 2026-12-09)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: in the Studio theme the Layers panel has no blend mode, Opacity, Fill or Lock rows. The
  Properties panel shows the blend mode menu (full width) above its Opacity and Fill sliders, for
  layers and for adjustment layers; they change every selected layer, as the Layers header did,
  and hovering a mode previews it. The Photoshop (pro) theme keeps upstream's Layers rows.
  (2026-12-04 to 12-09: blend mode, Opacity and Fill sat in the Layers header.)
- Why: Magnus: Opacity and Fill were already in Properties, so the blend mode joins them there
  and the Layers panel gets tidier.
- Files: `panels/hr_props_blend.rs` (new), `// fork:` calls in `panels/properties.rs`
  (`layer_controls`, `adjustment_controls`; `pct_slider` takes the targets),
  `header_targets` at the end of `panels/layers.rs` (shared), and the `if t.pro` gates in
  `layers`. Upstream UI tests that look for the Layers header's blend menu, Opacity or "Lock
  layer" in the Studio theme no longer find them.
- On sync: if upstream changes its header rows, only the pro branch takes it; keep Studio's
  controls in `hr_props_blend`.

### Deleting the last layer leaves an empty one (since 2026-12-04)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: deleting the only layer (or a group holding every layer) no longer fails with "a document
  must keep at least one layer"; it is deleted and a fresh empty transparent layer takes its
  place, in the same undo step.
- Why: Magnus found the warning annoying; he just wants the layer gone.
- Files: `crates/engine/src/new_layer.rs` (`refill_if_empty`), `// fork` calls in
  `crates/engine/src/cmd.rs` (`layer.delete`) and `cmd/layer_multi_cmds/structure.rs`
  (`delete_selected`); tests in `crates/engine/tests/it/layer_delete_last.rs` and
  `crates/engine/src/tests.rs`. Other commands that delete layers (Delete Hidden Layers etc.)
  still refuse as upstream does.
- On sync: keep the two calls after upstream's delete; if upstream changes the guard, keep ours.

### Preferences apply instantly (since 2026-12-04)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: every change in Edit > Preferences applies and saves as soon as it is made (a text or
  number field when it loses focus, a slider when it is let go). The OK / Cancel / Apply row is
  replaced by one Close button; Esc and the close box keep changes too. Reset Section and the
  "Applies at next launch." notes are upstream's and stay.
- Why: Magnus found pressing Apply all the time tiring and old-fashioned; he wants settings to
  behave like a modern app's, with no commit step.
- Files: `crates/ui-egui/src/prefs/prefs_ui/dialogs.rs` (`apply_live`),
  `crates/ui-egui/src/prefs/prefs_ui.rs` (re-export), `crates/ui-egui/src/dialogs.rs` (two
  `// fork:` spots: the button row and the call after each frame).
- On sync: if upstream reworks the Preferences dialog or its buttons, keep instant apply and a
  single Close; if upstream adds its own live-apply, prefer theirs and drop ours. Upstream tests
  that click OK / Apply / Cancel on Preferences may need adjusting.

### Canvas fills the window: no scrollbars, floating info (since 2026-12-04)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: the canvas has no scrollbars (and so no frame/gutter along its right and bottom edges),
  and the full-width status bar is gone. Its contents (zoom %, colour mode and depth, size,
  layer count, status messages, background jobs) float in a small pill at the canvas's
  bottom-left. It hides itself down to just the zoom % and shows the rest while the pointer is
  over it (and for 2 s after a new status message). Fit on Screen is a single
  floating icon at the bottom-right. Window > Status Bar still shows/hides both.
  Since 2026-12-27 both stay inside the rulers (`rulers::content_rect`, as the contextual task
  bar does): the zoom box covered the left ruler's numbers.
- Why: Magnus navigates with mouse and keyboard only; scrollbars, the frame and the bottom row
  just took usable canvas space.
- Files: `crates/ui-egui/src/canvas/canvas_overlay.rs` (new), `// fork:` lines in
  `canvas.rs` (mod), `canvas/tabs.rs` (calls the overlay), `app/frame.rs` (status bar not drawn),
  `menus/view_cmds.rs` (`shows_scrollbars` returns false); tests adjusted in
  `canvas/zoom_window_fit.rs` and `tools/crop_ui/tests.rs` (scrollbar drag test ignored).
- On sync: keep scrollbars off and the status bar row hidden. If upstream adds new status bar
  content in `panels/status_bar.rs` / `chrome_ui.rs::status_bar_pro`, add it to the overlay.

### Own update system (since 2026-12-04)
- What: the round update button at the right end of the title bar with the Updates popover; Stable
  (`main`) and Experimental (`experimental`) channels; Experimental checks every 15 s; updates
  build only what changed on Magnus's PC and restart; a build that crashes on launch is rolled
  back; each channel has its own settings folder; a folded "Update history" in the popover lists
  every installed update with its commit messages (Magnus asked for it, 2026-12-04).
  Since 2026-12-05 the swap helper runs one at a time (`swap.lock`), reads `stage.json` only
  after the app has closed, never rolls back without a previous build to go back to, and the
  launcher puts `previous` or `failed` back when `app/current` is missing. Two helpers once ran
  at once (the app staged a newer build while the first waited), moved both builds away and
  left Magnus with no app and a blank Start menu icon.
  Since 2026-12-08 "Update and restart" with unsaved documents asks Save / Don't Save first and
  shows the "Restarting" overlay only once every document is answered (`close_wait`,
  `follow_close_wait` in `hr_update/mod.rs`, fed `app.discard.is_some()`); Cancel keeps the app
  and the change installs at the next exit. Before, the overlay covered the save prompt.
- Why: Magnus iterates fast with AI and wants to see changes within seconds, never wait for
  GitHub builds, and never be "updated" back to the original. **Upstream's own updater must stay
  switched off**: it would offer storytold's releases and replace his version.
- Since 2026-12-19 (Magnus) "Update history" is a row in the Updates popover that opens its own
  popover beside it (`hr_update/history_ui.rs`): every stored update (50), grouped under Today /
  Yesterday / weekday and date, each with its time, channel and commit and five lines; "and N
  more" unfolds the rest, "Show less" folds them. Esc closes it first. The new-changes list's "and
  N older" unfolds too (a check now fetches up to 50 commits, `engine::PENDING_MAX`; the popover
  still shows three until unfolded). On sync: our own code, nothing upstream touches.
- Since 2026-12-12 old build logs and health markers are pruned (20 kept) and Preferences no longer
  shows upstream's Automatically Check for Updates.
- Since 2026-12-12 (Magnus: "fix everything" in the review) "Update and restart" no longer asks
  "You have unsaved work" first: it builds at once, and the app's own Save / Don't Save prompt
  asks per document before the restart (as since 2026-12-08). The "A change is waiting" toast's
  button says "Update and restart" (was "Save and update", which saved nothing). One question
  instead of two. Gone: `unsaved_dialog`, `press_update` (`mod.rs`), `unsaved_dialog` (`ui.rs`).
- Since 2026-12-12 the button updates the launcher too: `run_job` builds `-p photocraft -p
  photocraft-hr` and stages `photocraft-hr.exe` beside the app in `app/staged`; once the new
  build is healthy, the app (`engine::refresh_launcher`, called after the health marker) swaps it
  into the update home when it differs (Windows lets a running exe be renamed: the old one goes to
  `photocraft-hr.exe.old`, deleted at a later start). Launcher fixes no longer need `setup.ps1`.
- Files: `crates/ui-egui/src/hr_update/` (`mod.rs` logic, `engine.rs`, `ui.rs` drawing), `apps/photocraft-hr/`, `[profile.hr]` in `Cargo.toml`,
  `scripts/fork/setup.ps1`, and the `// fork:` lines in `crates/ui-egui/src/lib.rs`, `app.rs`,
  `app/frame.rs`, `panels/title_bar.rs`, `updates_ui.rs`, `apps/photocraft/src/services.rs`
  (`check_updates: None`, `last_update: None`), `apps/photocraft/src/main.rs`.
- On sync: keep upstream's updater off, whatever it becomes, and keep ours plugged into the
  title bar and the frame loop. If upstream moves the theme toggle or rebuilds the title bar,
  put the button back in the far-end group, next to the window controls. Test: `cargo test -p photocraft-ui-egui --lib hr_update`.
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### One dark theme (since 2026-12-04)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: the app has exactly one look: upstream's **Studio (Dark)** theme (the restyled UI that
  came with v0.23), lightened, with a **UI Brightness** slider (1 to 10, default 5) in Preferences ›
  Interface › Appearance that moves every surface and text colour together between a darker
  grey (step 1, panels #232326) and a mid-dark grey (step 10, panels #36363A); upstream's
  near-black is darker than step 1. Since 2026-12-06 step 5 is unchanged but every other step
  moves twice as far from it (step 1 panels about #1B1B1D, step 10 about #414145), clamped off
  pure black and white; Magnus wanted a much bigger range. No light
  mode, no other dark themes, no theme toggle in the title bar, no Window › Theme menu, no theme
  rows in Preferences › Interface. View › Darken / Lighten Interface (Ctrl+Shift+F1 / F2) step
  UI Brightness down / up by one (since 2026-12-12; they did nothing before). Saved theme prefs are
  ignored. Selected states are made visible: the active dock panel tab is bright, underlined in
  the accent colour and joins its panel over a darker strip; selected list rows (layers,
  channels, presets, actions, paths, Preferences sections...) get an accent tint.
- Why: Magnus only uses this dark theme and sees the others as clutter; the original was too
  dark (a first small step was still too dark), and in it he could not tell which tab or row was selected. **Do not bring back upstream's
  other themes, light mode or theme pickers, and drop new themes or light-mode work from upstream.**
  If upstream restyles Studio, take the restyle but keep the UI Brightness slider and
  its range, not near-black and keep the selected-state markers.
- Files: `crates/ui-egui/src/theme.rs` (`FIXED_THEME`, `studio_tokens`, `studio_lightest`,
  `set_studio_level`), `interface.uiBrightness` in `crates/engine/src/prefs.rs` and
  `prefs/validate.rs`, and the `// fork:`
  lines in `prefs/prefs_ui/appearance.rs` (`brightness_row`, `sync_appearance`), `prefs/prefs_ui/fields.rs`, `app/prefs.rs`, `panels/title_bar.rs`,
  `menus/items.rs`, `panels/panel_docking.rs`, `panels/layer_row.rs`, `panels/channels_panel.rs`.
  The other themes' code and the engine's theme prefs stay as upstream has them (unused), so
  syncs merge cleanly; `FIXED_THEME = None` would bring the pickers back.
- On sync: keep `FIXED_THEME` and the guards. If upstream renames or replaces Studio, point
  `FIXED_THEME` at its successor and re-apply the lightening. If upstream adds a new theme
  picker, menu or toggle, hide it behind `FIXED_THEME` too. The update button stays where the
  theme toggle was (far right group of the title bar).

### Dockable panels, no icon rail (since 2026-12-04)
- What: the vertical icon rail beside the right dock is gone. Panels open from the Window menu and
  are normal dockable panels: drag a tab to stack, regroup or float it, like Photoshop. Properties
  docks in the column instead of floating over the canvas. Default dock: Color, Properties,
  Layers on the right. The arrangement is remembered between launches (Remember Workspace
  Changes). A layout saved while the rail existed is reset once to this default (`hrDock` marker
  in the saved `panelLayout`). A column collapsed to icons shows each panel's own icon
  (palette, layers, clock, brush...) with its name on hover, instead of its initial in a box
  (upstream has no option for this; `icon()` in `panel_docking.rs`).
- Why: Magnus found the rail, which switched one panel at a time, tiring and unreliable; he wants
  to pick panels from Window and place them himself.
- Files: `// fork:` lines in `crates/ui-egui/src/prefs/prefs_ui/startup.rs` (`panels.rail =
  false`), `crates/ui-egui/src/dock.rs` (`HR_DOCK_KEY`, `hr_default_dock`, marker in
  `snapshot`, reset in `restore`), `crates/ui-egui/src/panels/panel_docking.rs`
  (`HR_FLOAT_PROPERTIES`).
- Area: [docs/fork/panels.md](docs/fork/panels.md)
- On sync: keep the rail off and Properties docked whatever upstream does to the rail or the
  Studio layout. Bump `HR_DOCK_VERSION` only if a saved layout must be reset again. If upstream
  removes the rail itself, drop the `rail = false` line.

### Layouts: one Default plus my own (since 2026-12-04)
- What (the switcher itself is now tabs, see "Layout tabs"): the workspace switcher in the title bar (was "Essentials") is a layout switcher: one
  **Default** layout (upstream's Essentials preset: Color, Properties, Layers), Magnus's saved
  layouts, then Save Layout…, Rename Layout…, Delete Layout… and Reset to Default. Upstream's
  other presets (Photography, Painting, Pixel Art, Graphic and Web, Motion) are hidden there and
  in Window › Workspace, which has the same items. Deleting the current layout goes back to
  Default; Reset to Default always goes to Default. Saving under an existing name replaces it.
- Why: Magnus wants one default and his own layouts, not a list of presets he never chose.
- Files: `crates/ui-egui/src/menus/workspace_ui.rs` (`HR_LAYOUTS`, `hr_*`, rename command
  `window.workspace.renameWorkspace`), `// fork:` lines in `panels/title_bar.rs`,
  `menus/items.rs`, `menus/invoke.rs`, `dock.rs` (`hr_known_workspace` in `restore`).
  (2026-12-12: the old switcher dropdown's `hr_switcher_options`/`hr_starts_group` were removed;
  `dropdown_grouped` now serves the Swatch Picker only.)
- 2026-12-12: the Window › Workspace names live in `hr_labels.rs` FEATURES (Default, Reset to
  Default, Save as New Layout…, Delete Layout…, Lock Layout, with Photoshop's Workspace names as
  search aliases), so the menu, Search and the title-bar switcher say the same; the switcher's
  "Reset Default" reads "Reset to Default".
- 2026-12-12: the submenu itself reads **Window › Layouts** (Magnus approved the review). Code,
  ids and menu paths keep "Workspace"; `hr_labels::submenu` / `shown_path` rename it where menu
  paths are shown (`menus/render.rs` two `fork(search-names)` lines, `menus/search.rs` two,
  `dialogs/hr_palette.rs` breadcrumb). Search still finds it by "Workspace".
- Area: [docs/fork/panels.md](docs/fork/panels.md)
- On sync: keep the switcher to Default + saved layouts + actions. If upstream adds presets,
  hide them too. `HR_LAYOUTS = false` brings upstream's switcher back. Saved layouts live in
  upstream's `Preferences::workspaces`; if upstream changes that storage, migrate his layouts.

### Brush shortcuts and popup (since 2026-12-04)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: (1) **Ctrl+right-drag** with a painting tool changes the brush **hardness** only (left
  softer, right harder, the size stays), the way Alt+right-drag changes the size (since
  2026-12-19: Shift+right-drag is the hardness and Ctrl+right-drag the flow, see below); a plain
  Ctrl+right-click without dragging still lists the layers under the pointer, and while the right
  button is down Ctrl no longer turns the brush into the temporary Move tool. (2) The **Brush
  Preset picker** (right-click with a brush, or the options-bar brush chip) had a **Colors** row
  under Size/Hardness (removed 2026-12-12: Switch Colors and Default Colors moved under the
  colour wheel beside the picker, see Compact color picker). (3) The picker's **preset library starts folded** each time
  it opens (only Size, Hardness and the active brush show); a click on the "Brushes" row unfolds it, and
  then every group and folder starts closed. (4) Under Hardness, an **active brush
  row** shows the current brush's tip, a stroke preview and its preset name, live as Size and
  Hardness change; a click unfolds the library with that preset's group open. Folded, the picker has its own compact,
  roughly square size; the size dragged with the grip applies to the unfolded library.
- Why: Magnus paints a lot and wants the most used brush settings and colours one right-click
  away, with a small popup instead of a long preset list. Upstream follows Photoshop (Ctrl is the
  temporary Move tool, the picker always shows the full library); his choice wins here.
- Files: `crates/ui-egui/src/tools/hr_brush_popup.rs`, `crates/ui-egui/src/hr_brush_tests.rs`, and
  the `// fork:` lines in `tools/brush_resize.rs` (`is_hardness_gesture`, `hardened`,
  `Resize::hardness_only`), `tools/brush_picker.rs` (`Pick::Color`, `body`'s `colors` argument,
  the fold in `body` and `open`), `canvas/paint_mouse.rs` (`canvas_buttons`, `show_picker`),
  `input/hold_keys.rs` (`hr_right_with_brush`), `tools.rs`, `lib.rs`, `widgets/tests.rs`.
- 2026-12-17: Ctrl+right-drag does nothing with a shaped (non-round) tip, which has no hardness
  (`brush_resize.rs` `update`).
- 2026-12-19 (Magnus): **Shift+right-drag** now changes the hardness and **Ctrl+right-drag the
  flow** (1–100 %, only in tools that paint with flow: Brush, Eraser outside Pencil/Block mode,
  Clone Stamp, History Brush; elsewhere nothing happens). **Alt+right-drag and Ctrl+Alt+drag
  change the size only** (upstream also changes the hardness, or opacity, vertically; so the
  "Vary Round Brush Hardness on HUD" preference no longer affects the canvas drag; Select and
  Mask and Liquify keep upstream's drag). Each drag's readout shows only its value. Plain
  Shift/Ctrl+right-clicks keep the blend mode menu and the layer list. The brush popup has a
  **Flow** row under Hardness for the same tools. Files: `brush_resize.rs` (`DragValue`,
  `is_flow_gesture`, `drag_value`, `has_flow`, `live`, `update`, `draw`) and its upstream
  `tests.rs` (size-only expectations), `brush_hud_rate_tests.rs` (size-only readout),
  `paint_mouse.rs`, `hold_keys.rs` (comment), `hr_brush_popup.rs` (`set_flow_row`,
  `flow_row`), `brush_picker.rs` (one call), `hr_brush_tests.rs`. On sync: if upstream changes
  its HUD drag, keep ours one value per drag.
- 2026-12-20: "Vary Round Brush Hardness on HUD" is hidden from Preferences (added to
  `HIDDEN_UNTIL_IMPLEMENTED` in `crates/engine/src/prefs/validate.rs`): nothing reads it since the
  drags above. The setting still loads and saves. On sync: keep it hidden while our drags stand.
- On sync: keep all four behaviours. If upstream reworks the brush picker, the right-button
  gestures or Ctrl's temporary Move tool, re-apply them on top of the new code (ask Magnus only
  if upstream now offers its own version of the same thing). Test:
  `cargo test -p photocraft-ui-egui --lib hr_brush`.

### Brush previews show the whole soft edge (since 2026-12-05)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: brush tip thumbnails and stroke previews (Brushes panel, brush popup, Brush Tip Shape)
  fit a soft round tip's whole falloff, which reaches up to ~1.7 times its radius, instead of
  cutting it flat at the preview's edges. The stroke's wave is a little lower and its ends are
  inset by the tip's reach.
- Why: Magnus saw soft brushes clipped flat at the edges and wanted correct previews.
- Files: the `// fork:` lines in `crates/ui-egui/src/panels/brush_preview.rs` (`preview_pixels`,
  `tip_alpha`).
- On sync: if upstream changes how previews are sized, keep upstream's code if soft tips are no
  longer clipped; otherwise re-apply the reach-based sizing.

### Fork tooling and rules (since 2026-12-04)
- What: `FORK.md` (rules for AI here), this file, `CLAUDE.md`, `scripts/fork/dev.ps1`.
- Why: so any AI knows this is Magnus's version, works on `experimental`, and syncs safely.
- Files: as listed. Upstream has a `CLAUDE.md` that only says `@AGENTS.md`.
- On sync: keep ours (it includes both FORK.md and AGENTS.md). Never edit upstream's `AGENTS.md`.
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### App name "Imagine" (since 2026-12-06; "Photo" 2026-12-04 to 2026-12-06)
- What: the app calls itself "Imagine" where Magnus sees it: window and taskbar title, the title
  bar, Home screen header, About window, the exe's Windows name (ProductName, FileDescription), and
  the Start menu and desktop shortcut "Imagine" (the update system replaces the old "Photo" and
  "PhotoCraft (Magnus)" shortcuts once, at the first start after the update; the marker file is
  `shortcut-renamed-imagine` in the update home). Pinned taskbar shortcuts keep their old label.
  Every UI string that said "PhotoCraft" follows `APP_NAME` (see No PhotoCraft branding).
- Why: Magnus renamed his app: first "Photo" (2026-12-04), then "Imagine" (2026-12-06).
- Files: `APP_NAME` in `crates/ui-egui/src/lib.rs`, `// fork: app name` lines in
  `panels/title_bar.rs`, `canvas/start_screen.rs`, `dialogs.rs`, `apps/photocraft/src/main.rs`,
  `apps/photocraft/build.rs`; tests in `crates/ui-egui/src/panels.rs`; `rename_shortcuts` and
  `OLD_SHORTCUTS` in `hr_update/engine.rs` (called from `hr_update/mod.rs`); shortcut name in
  `scripts/fork/setup.ps1`. Crate, binary and folder names, the eframe app id,
  `%APPDATA%\Photocraft`, `%LOCALAPPDATA%\PhotoCraftHR` and the repository stay "photocraft"
  so syncs, settings, layouts and the updater keep working. The docs and notes still say "Photo"
  in many places; that means this app.
- On sync: keep `crate::APP_NAME` where upstream writes "PhotoCraft" in those places. If upstream
  adds a new spot that shows the app name prominently (a window title, splash, About), use
  `APP_NAME` there too and ask Magnus only if unsure.
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### No PhotoCraft branding (since 2026-12-06)
- What: no text in the app says "PhotoCraft" any more: every UI string (menus such as About,
  dialog titles, messages, the status bar, notices, Save/Open file type) shows `APP_NAME` ("Imagine") instead.
  The Help menu no longer links to the original's website, Discord, GitHub or issue tracker, and
  the About window has no upstream blurb or links.
- Why: Magnus asked to remove all PhotoCraft branding (2026-12-06).
- Files: `crates/ui-egui/src/hr_app_name.rs` (replacement, interned for `&str` lookups), hooked in
  `i18n.rs` (`tr`, `tr_ctx`, `tr_id`, `trn`), the status line in `panels/chrome_ui.rs` and
  `canvas/canvas_overlay.rs`; `menus/items.rs` (Help links removed), `menus/native_menu.rs`,
  `dialogs.rs` (About), `gpu_status.rs`; `apps/photocraft/src/{main.rs,startup_report.rs,services.rs}`
  (+ `services/tests.rs`). Ids, crate names, settings folders, file markers, logs and saved names
  (shortcut set, action set) are unchanged; only the shown text changes.
- On sync: new upstream strings with "PhotoCraft" are renamed automatically when they go through
  translation. Upstream tests that assert English text containing "PhotoCraft" may need "Photo".
  Keep the hooks in `i18n.rs` if upstream reshapes those functions.
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### Aperture app icon (since 2026-12-04)
- What: our own app icon, six aperture blades on a lavender tile, in every size (`.ico` for the
  exe and installer, `.icns`, hicolor PNGs, the title-bar mark).
- Why: Magnus's own branding for his Photoshop-style app. It is the first of a family of matching
  icons for his other apps, so it must not be replaced by upstream's icon.
- Files: `assets/app-icon/` (all files, with a `fork:` note in its README), the app icon row in
  `ATTRIBUTION.md`. No code changes.
- On sync: keep our files in `assets/app-icon/` and our `ATTRIBUTION.md` row. If upstream adds new
  icon sizes or files, render them from our `photocraft.svg` (`packaging/icons.sh`).
- Area: [docs/fork/updater.md](docs/fork/updater.md)

### Search on Ctrl+Space (since 2026-12-04)
- Area: [docs/fork/search-names.md](docs/fork/search-names.md)
- What: Edit › Search (the command search box) opens with a tap of Ctrl+Space instead of Ctrl+F,
  and appears at the mouse pointer (kept on screen) instead of top centre. Ctrl+Space held while
  clicking or dragging is still the temporary Zoom In, as in Photoshop. A tap is press and release
  within half a second with no click, scroll or other key in between. Ctrl+F is now unbound.
- Why: Magnus wants the search one quick keypress away, right where he is working.
- Files: `crates/ui-egui/src/input/hr_search_tap.rs` (tap detection and position, all logic), and
  `// fork:` lines in `input.rs`, `input/shortcuts.rs` (`handle`), `input/shortcut_dispatch.rs`
  (Search left out of normal dispatch when it shares a held key), `dialogs/palette.rs` (position),
  `menu_catalog.rs` and `crates/engine/src/shell_commands.rs` (default key), and
  `crates/engine/src/prefs/customize.rs` (not reported as a shortcut conflict); test labels in
  `prefs/prefs_ui/shortcut_capture_tests.rs`.
- On sync: keep `Cmd+Space` as Search's default. If upstream changes how temporary tools or the
  palette work (`hold_keys.rs`, `palette.rs`), re-check that a tap searches and a hold zooms; ask
  Magnus only if upstream gives Ctrl+Space a new meaning.

### Command search with favorites (since 2026-12-05)
- Area: [docs/fork/search-names.md](docs/fork/search-names.md)
- What: the Ctrl+Space search is redesigned. A proper search field (centred icon and text,
  accent border while typing, Esc key cap). Each row has an icon, the command's real name
  ("Delete Layer", not "Layer"), its menu path as a muted breadcrumb, and its shortcut as key
  caps. One highlight (the selected row; the pointer moves it). Empty search lists Favorites,
  then Recent, or a short hint when both are empty. Typing does fuzzy matching with the matched
  letters marked, ranked by word starts, favorites and recent use, under group headers (Favorites,
  Recent, Tools, Commands, Panels). The star on a row (or Ctrl+D) adds or removes a favorite;
  Alt+Up/Down reorders favorites. Favorites and recent commands are saved across restarts.
  Since 2026-12-12 Recent lists only what was picked in Search (`hr_palette::note_pick`, saved as
  `"picked"`), not every command run from menus and keys, which buried the picks under Undo and
  Deselect.
  Unimplemented Photoshop menu items are no longer listed.
- Why: Magnus found the old list ugly and hard to read and wanted a favorites section.
- Files: `crates/ui-egui/src/dialogs/hr_palette.rs` (everything), and `// fork:` lines in
  `dialogs.rs` (module), `dialogs/palette.rs` (`show` hands over), `input/shortcuts.rs`
  (`handle`: Ctrl+D and Alt+arrows go to the search while it is open), `panels.rs`
  (`layer_row` visible for the adjustment icons). Saved in `Preferences::dialogs["hr.search"]`
  (`favorites`, `recent`).
- On sync: upstream's `palette.rs` stays as it is; if upstream improves its palette, compare and
  keep ours (or set `hr_palette::ENABLED = false` to go back). If upstream renames menu ids,
  saved favorites with old ids are simply skipped. Keep `note_recent`'s egui id
  (`palette-recent`) in step with `sync_recent`.

### F fits the canvas, Ctrl+F changes screen mode (since 2026-12-04)
- What: F runs View › Fit on Screen (whole canvas in view, centred); Ctrl+0 still works as its
  second key. Cycle Screen Mode moves from F to Ctrl+F (free since Search moved to Ctrl+Space).
  Menu, toolbar tooltip and canvas Fit button show the new keys.
- Why: Magnus wants one quick key to see the whole picture.
- Files: `// fork:` lines in `crates/engine/src/shell_commands.rs` (default keys),
  `crates/engine/src/prefs/shortcuts.rs` (`ALTERNATE_SHORTCUTS`: Ctrl+0), `menu_catalog.rs`,
  `panels/toolbar.rs` (tooltip); labels in `canvas/canvas_overlay.rs`; test labels in
  `panels.rs` and `input/shortcut_dispatch/tests.rs`.
- On sync: keep `F` for `view.fitOnScreen` and `Cmd+F` for `view.screenMode.cycle`. If upstream
  binds Ctrl+F or plain F to something new, keep ours and tell Magnus.

### Tool letters follow the toolbar (since 2026-12-10)
- What: a tool letter steps only through the tools the toolbar shows now. When the toolbar shows
  none of a letter's tools (B in Vector mode), the letter picks the group's main tool (Brush) and
  stays in the mode; a passing slot at the end of the Vector toolbar shows that tool while it is
  active. The toolbar slot shows the active tool's own icon while one of its tools is active (the
  group's standard icon otherwise), and the slot a letter or Mouse 4/5 lands on flashes briefly.
- Why: Magnus (2026-12-10 voice test, grill cards): pressing B in Vector mode cycled Brush, Pencil,
  Color Replacement and Mixer, none of them in the Vector toolbar, so he could not see what he got.
  He wants what the pointer shows to be what the toolbar shows; no badge by the pointer.
- Files: `crates/ui-egui/src/input/hr_tool_flash.rs` (flash, `shown_of`), `// fork:` lines in
  `input.rs`, `input/shortcuts.rs` (`select_tool_by_key`), `input/hr_tool_cycle.rs` (`run`),
  `panels/toolbar.rs` (slot icon, flash), `panels/hr_vector_toolbar.rs` (`visible` adds the passing
  slot, `visible_own` is the old `visible`).
- On sync: if upstream reworks `select_tool_by_key` or the slot button, keep the filter to
  `shown_of` and the `note`/`paint` calls.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Cycle tools with mouse buttons (since 2026-12-04)
- What: two commands, Next Tool in Group and Previous Tool in Group (Keyboard Shortcuts › Tools,
  no key by default), step the active tool through its toolbar slot (Lasso → Polygonal →
  Magnetic), wrapping and skipping tools hidden in Edit › Toolbar. Mouse buttons 4 (Back) and 5
  (Forward), with or without modifiers, can be recorded as a shortcut for any command; button 4 is
  Next Tool in Group by default. (A badge naming the new tool by the pointer was removed on
  2026-12-09: Magnus found it covered his work; the toolbar icon shows the tool.)
- Why: Magnus has extra mouse buttons and wants one to cycle tools.
- Files: `crates/ui-egui/src/input/hr_tool_cycle.rs` (commands, mouse bindings and their default,
  all logic and tests), and `// fork:` lines in `input.rs`, `input/shortcuts.rs`
  (`default_shortcut`, `pretty`, `handle_keys`), `menus/invoke.rs`,
  `menus/state.rs`, `prefs/prefs_ui/shortcuts.rs` (listed under Tools,
  mouse capture) and `crates/engine/src/shell_commands.rs` (the two commands).
- On sync: if upstream adds mouse-button shortcuts of its own, drop our binding code and keep
  `Mouse4` = Next Tool in Group. If it changes `TOOL_SECTIONS` or the Shift-cycle code, re-check
  the cycle order.
- 2026-12-06: in Vector mode, a tool the Vector toolbar doesn't show (a marquee picked with M)
  still cycles through its Pixel toolbar slot (`hr_vector_toolbar::pixel_slot`), so the same
  button works in both modes (Magnus: no mode-specific shortcuts).
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Non-destructive layer transforms (since 2026-12-07; replaces Keep quality when transforming)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: a pixel layer that is scaled, rotated, skewed or distorted (Free Transform, Transform
  Again, Image Rotation › Arbitrary) keeps its original pixels plus a map (3×3, source → document)
  in `Layer::hr_xform`. Every new transform renders the layer from the original through the
  combined map, so scaling down and back up, or turning many times, stays sharp. The layer stays a
  normal pixel layer: brush, pencil, eraser, filters and fills work on it directly, and after every
  command (and before the next one, for background jobs) the changed pixels are sampled back into
  the original (`hr_xform::reconcile`); a whole-pixel move only moves the map. Image Size, Canvas
  Size, Crop and canvas turns move the map with the document. Preferences > General > Keep Quality
  When Transforming (`general.keepQualityOnTransform`, on) now switches this on for new layers; the
  old automatic smart-object conversion (`transform_tool/hr_keep_quality.rs`) is gone. Saved in
  `.pcraft` (`hr_xform` on the layer: source surface + map; older files and other apps ignore it);
  PSD and flat exports write what the layer shows. A change in colour mode, or a write-back past
  160 MP of original, drops the original (the layer keeps what it shows) and the status bar says
  so once (`hr_xform::take_notice`, shown from `app/frame.rs`; since 2026-12-12). Warp, selections being
  transformed and masks still resample as upstream does; their result is written back.
- Why: Magnus (2026-12-07): auto smart object stopped him painting on pencil strokes and photos
  after a transform; he agreed to Affinity-style layers that keep their original instead.
- Files: `crates/doc/src/hr_xform.rs` (new, `PixelXform`), field in `crates/doc/src/lib.rs`;
  `crates/engine/src/hr_xform.rs` (new); `// fork:` lines in `cmd/transform_cmds.rs`
  (`apply_transform`), `canvas_geom.rs` (`transform_layer_geometry`), `jobs.rs` (`dispatch`,
  sync before and after), `prefs.rs` (`apply_prefs`), `cmd/layer_multi_cmds/damage.rs`;
  `crates/format/src/{manifest,convert}.rs` (`PixelXformM`).
- On sync: a new `Layer` field upstream adds sits next to ours (literal in `Layer::new`, destructure
  in `damage.rs`, format convert). If upstream changes `apply_transform`'s pixel branch or how
  Image Size/turns call `transform_layer_geometry`, re-hook `hr_xform::transform` / `geometry`.

### Sharp type and shapes when zoomed in (since 2026-12-05)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: past 100 % zoom, when the part in view holds type, shape layers or vector masks, Photo
  composites that part again in the background at the zoom's scale (pixel layers as they are,
  Nearest Neighbor; type, shapes, smart objects and layer styles re-rendered from their vector
  data, as Image Size does) and draws it over the canvas. Edges stay crisp at any zoom. Any edit
  or live preview hides it until the new render is ready (about 0.1 s after the view settles).
  The document and exports are unchanged. Off for turned, flipped or pixel-aspect views, live
  previews and 32-bit HDR preview. Since 2026-12-12 effect layers, live effects (Vector layers
  too) and smart filters whose filters are all colour changes or blurs (Gaussian, Box, Motion,
  High Pass) render again at the zoom's scale with their blur sizes scaled (`hr_sharp_fx.rs`);
  only a stack with another filter, where it reaches the view, turns the sharp view off (those
  keep sizes in pixels and would look different scaled up). Capped at 6 MP per render, scale
  2 to 16. Since 2026-12-07 the overlay draws the pixel grid again on top when View › Show ›
  Pixel Grid is on (it used to cover the canvas's grid, which then flashed in only during a
  drag, when the overlay is down; with the grid off nothing is drawn).
- Why: Magnus felt type and shapes looked rasterized, not vector. They already re-render from
  vector after every transform; only the zoomed-in display showed document pixels.
- Files: `crates/engine/src/hr_sharp_view.rs` (new: builds and composites the scaled region),
  `crates/engine/src/hr_sharp_fx.rs` (new: which filter stacks scale, and rendering them again),
  `crates/ui-egui/src/canvas/hr_sharp_zoom.rs` (new: background render and overlay), `// fork:`
  lines in `crates/engine/src/lib.rs` (mod) and `crates/ui-egui/src/canvas.rs` (mod, the
  `sharp_plain` flag in `paint_canvas` and the call before the channel overlays).
- On sync: if upstream changes `crop_doc`, `resample_doc` or `for_each_surface` in
  `image_cmds.rs`, adjust `sharp_view`. If upstream adds its own vector display at high zoom,
  drop this and ask Magnus.

### Options bar metrics (since 2026-12-05)

- What: every control in the tool options bar under the menu has the same size, for every tool:
  26 pt tall (number fields, dropdowns, buttons, icon buttons), the theme's small radius, number
  fields 60 or 80 pt wide (a tool's own width is snapped to the nearer), icon buttons 26 pt with a
  16 pt glyph, 8 pt between controls, 5 pt from a label to its field, 2 pt inside a segmented icon
  group, and 18 pt group separators. Dropdowns there are drawn like the number fields.
- Why: Magnus found the bar's mixed heights, widths and paddings untidy.
- Files: `crates/ui-egui/src/widgets/bar.rs` (all metrics), and `// fork:` lines in `widgets.rs`,
  `widgets/fields.rs` (`value_field_in`), `widgets/buttons.rs` (`button_layout`),
  `widgets/panel.rs` (`vline`), `widgets/dropdown.rs` (`combo_button`), `icons.rs`
  (`button_with_icon_size_tip`), `panels/options_bar.rs` (`bar::begin`/`end`, `opt_label`),
  `tools/eraser_ui.rs` and `tools/shape_options.rs` (their labels use `opt_label`). The widgets
  only change while `bar::active(ui)`, so panels, dialogs and popups keep upstream's sizes.
- On sync: keep the `bar::active` checks in those widgets. A new options-bar control that draws
  itself (not through these widgets) should read `widgets::bar` too.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Vector-style path tools (since 2026-12-05)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: the Pen and Direct Selection work like the Pen and Direct Selection in Magnus's Vector
  app (Illustrator-style) instead of Photoshop's, on Photo's own path data (Paths panel, shape
  layers, vector masks and PSD export are unchanged). Pen: Smart Guides place each anchor onto
  the anchors and segments of the paths on the canvas, into line with them, onto 45° lines from
  the last and the first anchor, and where two lines cross; hovering shows the magenta guide and
  its label ("anchor", "path", "align", "intersect"), and the rubber band (now on by default) ends
  there. Shift slides the anchor along its 45° step into line. Enter leaves the finished path
  selected and shown, so the next path joins it instead of replacing it. Alt on an anchor of the
  path being drawn (not the last) works as Convert Point. Direct Selection: the anchor pressed on
  snaps to the same targets while a drag moves the selected anchors, a dragged handle snaps too
  and Shift keeps it at 45° round its anchor, a selected anchor also shows the neighbouring
  handles that shape its two segments (and they can be dragged), and Shift-marquee toggles the
  anchors inside instead of only adding them. The box round selected shape layers (Path
  Selection and the shape tools): a corner scales each way on its own (Shift keeps proportions,
  Alt scales from the centre), and with Path Selection a press just outside a corner turns the
  shapes round the box's centre (Shift: 45° steps), with the turn cursor. Since 2026-12-05 22:41 (Magnus) Path
  Selection shows no box at all, as Illustrator's Direct Selection: only path, anchors and
  handles; the Move tool transforms whole shapes (`shows` in `tools/shape_bounds_box.rs`; the
  shape tools keep the box). Path to Shape, first in
  the canvas path menu (Pen, Path Selection, Direct Selection) and in a Paths panel row's menu,
  makes a shape layer of the path (engine `path.toShape`: foreground fill, no stroke; the Work
  Path goes into it), one undo step. Path Selection: moving a path or its selected components
  snaps the anchor nearest the press to the same Smart Guides. The Pen's mode follows the Pixel /
  Vector switch (see "Pixel / Vector toolbar switch"; the earlier vector-first default and its
  one-time prefs migration are gone, 2026-12-06): in Shape (shown as Vector) mode drawing makes a
  vector shape in the selected Vector layer (or a new one), and Vector to Path turns it into a path
  afterwards. In Shape mode its bar has the
  shape tools' Fill, Stroke colour, width and dash controls. A swap button between the Fill and
  Stroke swatches (every tool that shows them, and Properties › Appearance since 2026-12-10, one
  shared button `hr_shape_paint::swap_button`/`swap_if`) swaps the selected shape's fill and
  stroke and the next shape's (foreground/background colours, gradients, on/off). Delete/Backspace with
  selected anchors (Direct Selection, the anchor tools, the idle Pen, Path Selection's selected
  components) deletes them with their segments in one step, and what is left stays selected; with
  all of a path's anchors selected the whole path goes (Work Path, saved path, shape layer or
  vector mask); Path Selection with nothing selected deletes the active shape layer. A
  double-click on an anchor with Direct Selection toggles corner/smooth (smooth handles in line
  with the neighbours), and the path right-click menu has Make Smooth / Make Corner for the
  selected anchors. Ctrl + double-click on one handle (Direct Selection, or Ctrl held over a Pen
  or anchor tool) pulls only that handle back into its anchor, so that side's segment goes in
  straight while the other handle keeps its curve; one undo step (2026-12-08, Magnus;
  `press_handle` in `tools/hr_anchor_edit.rs`, a `// fork:` hook in `press` in
  `tools/direct_select.rs`; on sync: keep the hook before the handle drag starts). Shape to Path (path right-click menu, under Path to Shape) turns the active
  shape layer into the Work Path and removes the layer. While a path tool edits a targeted
  vector mask, the part of the layer the mask hides shows tinted white (or red; Preferences ›
  General › Show Hidden Part While Editing a Vector Mask: white, red, off). Display only: the
  canvas shows a copy of the document with a tinted, unmasked duplicate of the layer under it;
  saving, export and the composite never see it. A vector mask made from the Work Path (canvas
  menu Create Vector Mask, Paths panel, Layer › Vector Mask › Current Path) uses the path up: the
  Work Path is deleted in the same undo step, so only the mask's outline is left to edit.
- Why: Magnus finds Vector's path tools much better than the Photoshop-style ones upstream
  cloned, and wants Photo's to feel the same.
- Files: `crates/ui-egui/src/tools/hr_path_guides.rs` (all the snapping and its drawing), and
  `// fork:` lines in `tools.rs`, `lib.rs`, `tools/vector_ui/pen.rs` (`pen_down`, `pen_enter`),
  `tools/vector_ui/overlay.rs` (rubber band end, hover guides), `tools/direct_select.rs`
  (`pointer`, `shown_handles`, `marquee`, `draw_overlay`), `state/tool_options.rs` (`pen_rubber_band` default), and the tests that pinned the
  Photoshop behaviour (`pen_rubber_band_tests.rs`, `pen_enter_deselects_tests.rs`,
  `shape_bounds_box_tests.rs`); the box's `// fork:` code in `tools/shape_bounds_box.rs` (`Drag`
  fields `rotate` and `from_center`, `scale_vector`, `rotate_hit`, `rotate_dir`, `turn`, and
  their hooks in `pointer` and `draw`) and the turn cursor in `canvas.rs`. Path to Shape: the
  `PEN_MENU` row, its `entry_enabled` and `choose_pen` arms in `canvas/canvas_tool_menu.rs`,
  `path_context_actions` and the action result in `tools/vector_ui/paths_panel.rs`. Path
  Selection: `// fork:` lines in `path_selection_preview` and `path_selection_finish`, and
  `hr_moving_path`, in `tools/vector_ui/path_ops.rs` (re-exported in `tools/vector_ui.rs`). Pen
  Shape mode and swap: the Pen bar in
  `tools/vector_ui/options.rs`, the swap button in `tools/shape_options.rs` (`options_bar`), and
  `tools/hr_shape_paint.rs`. Delete and corner/smooth: `tools/hr_anchor_edit.rs`, with
  `// fork:` hooks in `input/shortcuts.rs` (Delete key), `tools/direct_select.rs` (`press`) and
  `canvas/canvas_tool_menu.rs` (Make Smooth / Make Corner / Shape to Path `PEN_MENU` rows, `entry_enabled`, `choose_pen`).
  Vector mask view: `tools/hr_vector_mask_view.rs`, a `// fork:` branch before Duotone in
  `canvas/display.rs` (`display_doc`), the `VectorMaskEditOverlay` choice and
  `general.vector_mask_edit_overlay` in `engine/src/prefs.rs` (+ `prefs/validate.rs` choices),
  and its label in `prefs/prefs_ui/fields.rs`. Mask uses the path: `mask_uses_work_path` /
  `drop_work_path` in `tools/hr_anchor_edit.rs`, two `// fork:` lines in `app/commands.rs`
  (`run`), and `pen_menu_creates_mask_deletes_path_and_opens_named_path_dialogs` in
  `canvas/canvas_tool_menu/tests.rs` (redraws the Work Path after the mask).
- On sync: big divergence from upstream in the path tools. Upstream edits these files often:
  keep our hooks (they are one or two lines each) and re-apply them where upstream moved the
  code. If upstream adds its own path Smart Guides, ask Magnus which to keep. Upstream tests that
  assert Photoshop's Enter-deselects or Rubber Band-off behaviour stay changed to ours.

### Vector art into Photo as a Smart Object (since 2026-12-05)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- 2026-12-07 (Magnus: never ask, always Vector): Edit › Paste no longer opens the dialog. SVG
  (also SVG code copied as text) pastes as Vector at once; art with no shapes, or PDF-only art
  (Illustrator), goes in as a Smart Object. Smart Object is now Edit › Paste Special › Paste as
  Smart Object (`edit.pasteSpecial.hrPasteAsSmartObject`: shell command in
  `crates/engine/src/shell_commands.rs`, `menu_catalog.rs`, `menus/invoke.rs`, `menus/state.rs`).
  The dialog code in `paste_as.rs` was removed; the description below is the old dialog.
- What: Edit › Paste (Ctrl+V) of vector art copied in Vector or Illustrator opens a Paste
  dialog with two big buttons (since 2026-12-05, Magnus's wish; was a Photoshop-like radio list
  with Pixels/Path/Shape): Smart Object, or Vector (`edit.paste {"as":"vector"}`: every shape as
  its own object in one Vector layer; needs SVG, Illustrator-only PDF offers Smart Object). Path
  is reached with Vector to Path. Smart Object places the SVG (or PDF) as an
  embedded "Vector Smart Object". Edit Contents (double-click its thumbnail) now opens the editor
  straight away instead of the editor-choice dialog: SVG in Vector (since 2026-12-07: in Imagine
  itself, see "Edit SVG Smart Objects in Imagine"), AI/PDF/EPS in Illustrator
  when it is installed, else Vector; the dialog appears only when neither is found. Saving in the
  editor updates the layer (upstream's external SVG sync). On Windows the clipboard is now also
  read under the registered formats `image/svg+xml` and `Portable Document Format` /
  `application/pdf` / `PDF` (upstream read SVG only as text). Vector is found through its
  launcher `%LOCALAPPDATA%\VectorCraftHR\vectorcraft-hr.exe`, and its CLI (for AI/PDF previews)
  beside `app\current\vectorcraft.exe`. `edit.paste {"as":"smartObject"}` does the Smart Object
  paste for automation.
- Why: Magnus wants the Illustrator → Photoshop workflow between Vector and Photo (and with real
  Illustrator): paste as a linked, sharp Smart Object, double-click to edit in the vector app,
  save, and see the change in Photo.
- Files: `crates/ui-egui/src/smart_svg_ui/paste_as.rs` (new: dialog and Smart Object paste);
  `// fork:` lines in `crates/ui-egui/src/smart_svg_ui.rs` (`paste` state, `open_preferred`,
  intercept and show hooks), `smart_svg_ui/browser.rs` (`offer_paste_as` stub),
  `menus/invoke.rs` (`edit.paste` offers the dialog), `file_open.rs` (`place_bytes_with`
  crate-visible), `services.rs` (`clipboard_get_pdf`); `apps/photocraft/src/services.rs`
  (`windows_registered_clipboard`, SVG and PDF readers), `apps/photocraft/src/external_svg.rs`
  (Vector HR paths), `clipboard-win` in `apps/photocraft/Cargo.toml`. Vector's side: its
  UPSTREAM.md entry of the same name (builds `vectorcraft-cli`).
- On sync: if upstream adds its own Paste dialog or Smart Object paste, prefer theirs and drop
  `paste_as.rs`. Keep Edit Contents opening the editor directly. If upstream changes the
  editor-choice flow (`confirm`, `Pending`) or the clipboard services, re-apply the hooks.

### Paste vector logos as Shape or Path (since 2026-12-05)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Paste › Shape Layer and Path accept copied art with several shapes, groups and clip
  paths (a logo of several letters). Shape: neighbouring shapes with the same solid fill, stroke
  and opacity join into one shape layer with compound subpaths; different looks become separate
  shape layers in a "Pasted Shapes" group; a rectangular clip around everything (artboard/page
  clip) is dropped; a clip that really cuts becomes the layer's vector mask; group opacity and
  blending move onto the layers; images or rasterised parts come along as pixel layers. Path: all
  outlines in one path (clips and pixel parts are left out with a warning). Upstream refused
  anything but one ungrouped shape ("Shape requires one editable shape without clipping or group
  blending").
- Why: Magnus pasted a two-letter logo from Vector/Illustrator as Shape and Path and got that error.
- Files: `crates/engine/src/cmd/vector_clipboard/hr_multi.rs` (new); `// fork:` lines in
  `crates/engine/src/cmd/vector_clipboard.rs` (the old `shape`/`paths`/`neutral_group` checks
  removed, calls to `hr_multi`); tests in `crates/engine/tests/vector_paste_options.rs` (old
  refusals changed to the new results, plus `grouped_logo_with_clip_pastes_as_shapes_and_path`).
- Also: `edit.paste {"as":"vector"}` (fork mode, `hr_multi::vector_layer`) puts every shape as its
  own object in one Vector layer (`hr_vector_layer`), with pixel parts beside it in a group; the
  Paste dialog's Vector button uses it.
- On sync: if upstream starts accepting several shapes itself, prefer theirs and drop `hr_multi`.
  Otherwise keep the two calls in `paste()` and drop upstream's one-shape checks again.

### Move tool transform box (since 2026-12-05)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: the Move tool works like Vector's (Illustrator's) Selection tool. The selected layers
  always show a box with handles (Show Transform Controls, now on by default and stored under a
  new key so an old saved "off" is ignored; the options bar checkbox still turns it off). Dragging
  a corner or edge scales, just outside the box turns; the drag is applied on release as one undo
  step, with no commit/cancel and the Move bar kept. Corners scale freely, Shift keeps
  proportions, Alt scales from the centre (as Use Legacy Free Transform). Keep Quality When
  Transforming still applies (same commit). Several layers, groups, shapes and smart objects
  work as upstream's Free Transform does. Auto-Select picks the outermost group by default; a
  double-click on a layer inside a group selects that layer alone (type layers outside groups
  still edit on double-click). A click on any empty spot deselects layers, on the canvas too.
- Why: Magnus wants the Move tool to feel like Illustrator's Selection tool and Vector's.
- Files: `crates/ui-egui/src/tools/transform_tool/hr_move_live.rs` (new),
  `crates/ui-egui/src/tools/hr_move_select.rs` (new), `// fork:` lines in `transform_tool.rs`
  (mod), `transform_tool/drag_modes.rs` (`drag_mods`), `canvas/transform_controls.rs`
  (`begin_transform_controls_at`), `panels/options_bar.rs`, `canvas.rs` (Move double-click),
  `tools.rs` (mod), `tools/move_box.rs` (empty click), `state/tool_options.rs` (defaults), and
  the tests that pinned upstream defaults (`move_target_default_tests.rs`, `move_box.rs` tests).
- Large layers (Magnus, 2026-12-05 23:20: big type was hard to scale): a handle press opens the
  box at once with a quick preview (`hr_move_live::quick`, `is_quick` in `begin.rs`, 
  `AbovePlan::hr_none` in `preview.rs`): from 4 MP up the layer's own rendered pixels are read at
  most 2048 texels long and covering layers are not composited over it while dragging; upstream
  instead prepared layers over 16 MP in a background job, and the drag made meanwhile was lost.
  The release renders at full quality as before.
- On sync: the live session reuses the frame tool's commit-on-release flag
  (`frame_tool.auto_transform`, checked in `canvas/tool_input.rs`); if upstream renames or drops
  it, give `hr_move_live` its own flag. Upstream tests that expect a closed box, Layer target or
  no deselect on empty canvas will fail: update them to our behaviour.

### Tool icon cursors (since 2026-12-05)

- What: on the canvas every tool without its own pointer shows a small modern arrow (rounded
  arrowhead, no tail, white with a dark edge) with the tool's toolbar icon in a white box below
  and to the right of it (box 28 pt, 6 pt further out than the arrow's corner, icon 19 pt in black
  strokes, no shadow). The click lands on the arrow's tip for every tool. Preferences › Cursors ›
  Crosshair Pointer with Tool Icon (`cursors.crosshairToolPointer`, off by default) swaps the arrow
  for a small crosshair, the click on its centre. The arrow (crosshair) is the OS cursor bitmap
  (follows the mouse without lag, sharp at any display scaling); the icon box is painted by the
  app beside it (egui Area at Tooltip order) so it can fade: while any mouse button is held (pen
  click-drag, painting, a marquee, a move) the box fades out in 0.12 s and fades back in on
  release; the arrow always stays. No hiding when idle. Where bitmaps can't be uploaded the arrow
  is painted too. The Pen
  tools get it too. Tools that have their own pointer keep it (brush outlines, eyedropper, sampler,
  bucket, hand, zoom, rotate, count, type I-beam, red eye), and so do the modifier badges
  (+ / − / convert) and Move's copy arrow. Other Cursors = Precise still gives the crosshair alone.
  History: first the tool's icon itself was the pointer with a purple dot on its point (morning of
  2026-12-05); Magnus replaced that with this style, picked in the cursor lab
  (https://claude.ai/artifact/66kDWhyLmTi6qFqsR5kvWC).
- Why: Magnus could not tell which tool was active; several tools shared the same pointer. The
  arrow keeps one familiar click point for every tool.
- Files: `crates/ui-egui/src/canvas/tool_cursor/hr_icon.rs` (which tools, the composed SVG bitmap,
  box overlay and fade, painted fallback, `set_crosshair`), the `crosshairToolPointer` field in
  `crates/engine/src/prefs.rs` (`Cursors`) and its label in `prefs/prefs_ui/fields.rs`,
  `set_crosshair` in `app/frame.rs`, `pen_cursor` in `canvas/cursors.rs`, `// fork:` lines in
  `canvas/tool_cursor.rs` (module) and `canvas.rs` (`hr_tool_icon`, called in the
  Frame/Artboard/Crop branches and after the `icon` match in `draw_default_tool_cursor`).
- On sync: if upstream gives a tool its own cursor, drop it from `hr_icon::has_box`. Upstream's Pen
  cursor code (`tool_cursor::pen`, `pen.rs`) stays as the fallback and is otherwise unused.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Eyedropper colour preview (since 2026-12-05)
- Area: [docs/fork/colour.md](docs/fork/colour.md)

- What: the Eyedropper and the Swatch Picker use the standard tool pointer (arrow + icon box, see
  Tool icon cursors) instead of upstream's pipette, and a small rounded colour chip (20 pt, white
  mat, dark edge) sits right of the icon box, filled live with the colour a click would pick
  (Sample Size and Sample respected; the Eyedropper also the targeted mask and grey when painting
  into a mask). No chip off the image or over transparency. The chip is painted with the icon box
  and fades with it while a mouse button is held. The
  sampling ring while dragging and Other Cursors = Precise behave as before.
- Why: Magnus wanted to see which colour he gets before clicking, and still see the tool icon.
- Files: `canvas/tool_cursor/hr_icon.rs` (`picker`, `paint`, `CHIP*`), `hr_pick_preview` and
  `eyedropper_pick` (split out of `sample_eyedropper`) in `canvas/cursors.rs`, `hr_picker_cursor`
  and the Eyedropper/Swatch Picker arms in `canvas.rs` (`draw_default_tool_cursor`).
- On sync: if upstream changes the Eyedropper cursor branch or `sample_eyedropper`, keep our
  `hr_picker_cursor` call before its pipette fallback and re-split `eyedropper_pick`.

### Even toolbar icons (since 2026-12-05)
- What: every icon in the toolbar (tools, their flyouts, the "…" button, Quick Mask and Screen
  Mode), the toolbar editor and the options bar's tool icon reads the same size, centred, with
  the same 1.75 stroke. Icons from different sets fill their 24-unit box differently (Tabler
  leaves 2 units of margin, our own and Lucide's reach the edge, a square looks bigger than a
  circle), so the ink box ranged from 15.8 (Crop) to 22.8 (Color Replacement) units. Each
  toolbar icon now gets a scale and centre offset (viewBox change, stroke divided by the scale);
  measured ink is 18 to 21 units, centred. Quick Mask, Screen Mode and "…" use the tools' glyph
  size (they were smaller in the Pro themes). Cursors and other icons are untouched.
- Why: Magnus saw some toolbar icons look bigger than others.
- Files: `crates/ui-egui/src/icon_optical.rs` (generated table, `apply`, tests),
  `scripts/fork/icon_optical.py` (measures with resvg, regenerates the table, `--check` checks
  every toolbar icon, `--sheet DIR` draws before/after sheets), `// fork:` lines in `icons.rs`
  (`toolbar_icons`, `paint_tool`, `tool_button_tip`), `lib.rs`, `panels/toolbar.rs`,
  `panels/options_bar.rs`, and `paint_tool` in `prefs/prefs_ui/toolbar_editor.rs`.
- On sync: if upstream adds a tool or changes a tool's icon, rerun the script (the Rust test
  `every_toolbar_icon_is_corrected_and_resolves` fails until then). If upstream changes the
  toolbar's button calls, keep them on `tool_button_tip` / `paint_tool`.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Move tool right-click menu (since 2026-12-05)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: a plain right-click on the canvas with the Move tool opens the same layer menu as the
  selection tools (Blending Options … Load Selection, always these rows, with or without a
  selection). A "Layers" row at the top opens a submenu (on hover) listing the layers under the
  pointer, topmost first; picking one selects it. Without layers under the pointer the row is
  left out; on the pasteboard the pasteboard colour menu opens as before. Ctrl+right-click with
  any tool (Move included) still opens upstream's plain layer list.
- Why: Magnus wanted the full layer menu on the Move tool, with the layer picker kept inside it.
- Files: `crates/ui-egui/src/canvas/canvas_tool_menu.rs` (`layers` field, `Tool::Move` in
  `applies` and `rows`, `LAYER_PICK`, `show_layers_flyout`, the Layers row in `show`,
  `menu_rect_if_open`), `is_gesture` in `canvas/layer_pick_ui.rs`, comments in `canvas.rs` and
  `control/dispatch.rs`; tests in `layer_pick_ui.rs`, `canvas_menu_tests.rs`, `control/tests.rs`.
- On sync: if upstream changes `is_gesture` or the Move tool's right-click, keep the plain
  right-click going to `canvas_tool_menu::open_at`. New `CanvasToolMenu` literals need
  `layers: Vec::new()`.

### Vector mask overlay controls (since 2026-12-05; replaced 2026-12-09 by One mask system)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: Properties › Vector Mask (when a layer's vector mask is targeted) has an Overlay Strength
  slider (0–100 %) and an Overlay Color swatch (opens the Color Picker) under Density and
  Feather. They set the tint over the part the mask hides while a path tool edits it (see
  Vector-style path tools). Both are preferences (`general.vectorMaskOverlayColor`, default
  `#ffffff`, and `general.vectorMaskOverlayOpacity`, default 65), so they apply to every vector
  mask and are kept between sessions; they also show in Preferences › General. Changing either
  sets `general.vectorMaskEditOverlay` back to "white" (the custom tint); "red" and "off" stay.
- Why: Magnus wanted to adjust how strong the helper tint is and pick its colour.
- Files: `crates/engine/src/prefs.rs` (two fields in `General`), `prefs/validate.rs` (range,
  colour), `crates/ui-egui/src/tools/hr_vector_mask_view.rs` (`overlay_color`, preview key),
  `panels/mask_props_ui.rs` (`overlay_controls`), labels in `prefs/prefs_ui/fields.rs`.
- On sync: if upstream rewrites the Properties mask sections, call `overlay_controls` again
  from the vector-mask section.

### Free Transform Path box on selected anchors (since 2026-12-05)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: Free Transform Path in the path right-click menu (Pen, Path Selection, Direct Selection)
  opens the on-canvas box instead of the Translate/Scale/Angle dialog. When only some anchors
  are selected, the box frames those anchors and scaling, turning and moving move just them,
  each with its handles (Vector/Illustrator style); with nothing or everything selected the whole
  path transforms as before. Ctrl+T with Path/Direct Selection does the same. Enter/OK commits as
  one undo step, Esc cancels. Warp on selected anchors is refused (whole path only).
- Why: Magnus wants path transforms to work like Vector's (Illustrator's).
- Files: `crates/ui-egui/src/tools/hr_path_transform.rs` (new); new engine command
  `path.transformAnchors` in `crates/engine/src/cmd/path_edit_cmds.rs`; `// fork:` lines in
  `tools/vector_ui/path_ops.rs` (`free_transform_path_any_tool`), `tools/vector_ui.rs`,
  `tools/direct_select.rs` (`still_valid_for_transform`), `tools/transform_tool.rs`,
  `transform_tool/begin.rs` (`begin_path_any_tool`, box bounds), `transform_tool/commit.rs`,
  `transform_tool/draw.rs`, `canvas/canvas_tool_menu.rs` (`choose_pen`), `tools.rs`, `lib.rs`.
- On sync: if upstream changes `path.transform`, `begin_path` or the Pen menu's dispatch, keep the
  box route and the `anchors` param; upstream's numeric dialog stays reachable through MCP.

### Live corners on paths (since 2026-12-05)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: Direct Selection shows a small round widget just inside every selected corner anchor
  of any path (Work Path, saved paths, shape layers, vector masks, pen-drawn or not), as in
  Vector / Illustrator. Dragging it rounds all selected corners together with one radius (each
  capped at what its segments allow), with a live preview and an "R:" readout, committed on
  release as one History step ("Round Corners"). The arc's two new anchors stay selected and
  remember the sharp path they came from, so the widget can be dragged again (smaller, back to
  sharp, or larger) while that path is unchanged. The options bar shows "Corner:" with the radius
  as a field for the same corners. Smooth points and open ends get no widget.
- Lasting corners on shape layers (Magnus, 2026-12-05 22:12: they disappeared too easily,
  non-destructive is best): a shape layer keeps its sharp path and each corner's own radius in a
  fork XMP packet on the layer (`hrphoto:liveCorners`, saved in .pcraft and PSD; the drawn path,
  and so PSD's shape and every other reader, is the rounded one). Direct Selection shows and edits
  the sharp anchors (rounded outline drawn round them); every path command (`edit_path`) edits
  the sharp path and rounds again, so moving other anchors, handles, the whole path, colours and
  undo keep the corners, and their widgets stay draggable. A change made without the path
  commands (Free Transform, a move) is matched back: a move, scale or turn of the whole shape
  keeps all corners (radius scaled with it); a corner whose two arc ends were pulled apart, a
  corner's own anchor deleted or made smooth, or radius 0 loses only that corner; a different
  anchor count from elsewhere bakes the corners. Vector to Path and exports take the rounded path.
- No pinching (Magnus, 2026-12-06: dragging past the max folded the shape): two rounded corners
  that share a segment never take more than its length together (their cuts are scaled down in
  proportion in `round_with`), and the widget's cap counts the shape's other rounded corners, so
  dragging further just stops at the largest round.
- Full round edge (Magnus, 2026-12-10: a rectangle rounded to the max still got pointed ends):
  when two corners use up the edge between them, the trimmed segment is a point with no
  direction, and the arcs took the chord's slant there. `round_with` now takes the untrimmed
  segment's direction at the cut (`dir_along`), so the arcs meet level. On sync: ours only.
- Why: Magnus missed Illustrator's round-corner widget on hard corners of shapes.
- Files: `crates/vector/src/hr_round.rs` (geometry: trim both segments, cubic arc; `round_each`
  per-anchor radii), `crates/engine/src/hr_live_corners.rs` (lasting corners: packet, `source`,
  `edit`, `set_radius`, matching foreign changes), `// fork:` in `engine/src/lib.rs`,
  `cmd/path_edit_cmds.rs` (`edit_path`), `ui-egui/src/tools/direct_select.rs` (`path_of`,
  `candidates`, outline), `tools/vector_ui/path_ops.rs` (`active_shape_path`),
  `crates/engine/src/cmd/path_edit_cmds/hr_round_corners.rs` (`path.roundCorners`, optional
  `from` path), `crates/ui-egui/src/tools/hr_live_corners.rs` (widgets, drag, field), and
  `// fork:` lines in `vector/src/lib.rs`, `engine/src/cmd.rs`, `cmd/path_edit_cmds.rs`,
  `ui-egui/src/tools.rs`, `lib.rs`, `canvas/tool_input.rs`, `canvas.rs` (cursor),
  `tools/vector_ui/overlay.rs`, `tools/vector_ui/options.rs`.
- On sync: upstream's live-shape corner widgets (`tools/corner_radius.rs`) stay as they are and
  still handle live rectangles/polygons with Path Selection. If upstream adds its own corner
  rounding for paths, compare and keep one.

### Fill background in new documents (since 2026-12-05)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: New Document (dialog and Home presets) makes the bottom layer a Solid Color fill layer
  named "Background" in the chosen Background Contents colour (white by default), shown as a
  normal layer, instead of upstream's locked pixel Background. It was unlocked until 2026-12-10;
  since then it starts locked (padlock on its row; UPSTREAM.md › Locked layers stay locked). Transparent still gives
  an empty "Layer 1"; artboard documents are unchanged.
- Why: Magnus wants the background editable as a colour (2026-12-05: "never locked"; on
  2026-12-10 he chose a locked start so painting on it makes a new layer).
- Files: `file.new` takes `"backgroundLayer":"pixel"|"fill"` (default `pixel`, so actions,
  scripts, CLI and tests keep upstream's Background) in `crates/engine/src/cmd.rs`, validated in
  `cmd/document_preset_cmds.rs`; the dialog passes `fill` in `new_doc_ui::command_params`
  (`crates/ui-egui/src/dialogs/new_doc_ui.rs`). Test in `crates/engine/src/tests.rs`. All
  `// fork:` lines.
- On sync: if upstream changes how `file.new` builds the Background or adds params to it, keep
  the fill branch before `Document::with_background` and the param in `validate_new_params`.

### Toolbar shows each group's standard icon (since 2026-12-05)
- What: a toolbar slot always shows its group's standard (first) icon, highlighted while any tool
  of the group is active; picking a variant (Healing Brush, Pencil...) no longer swaps the icon.
  A click still selects the group's last-used tool (tooltip names it). The options bar's tool
  icon at the top shows the actual active tool and gets a chevron; clicking the icon or chevron
  opens a menu of the other (visible) tools in that group to switch between.
- Why: Magnus found it confusing that the toolbar showed a variant instead of the usual icon.
- Files: `// fork:` lines in `panels/toolbar.rs` (slot icon). The options-bar icon and its group
  menu (`panels/hr_tool_group_menu.rs`) were removed with that icon (see "Options bar without
  tool icon"); the module was deleted in the 2026-12-06 audit.
- 2026-12-10: while one of the slot's tools is active, the slot shows that tool's icon (Magnus
  wants the toolbar to show what the pointer has); see "Tool letters follow the toolbar".
- On sync: if upstream reworks the slot button, keep `shown` (the active tool, else the first tool
  of the slot) for the slot icon.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Pixel / Vector toolbar switch (since 2026-12-05)
- What: a two-part switch (Pixel | Vector) in the title bar, right after the app icon. Vector
  swaps the whole toolbar for a fixed vector-focused set (selection, pen, type, shapes, line,
  eyedropper, artboard, view tools); Pixel is upstream's toolbar. Only the tools change: panels,
  workspace and layout stay. Each side remembers its last tool. Kept in the tool options
  (`hr_vector_toolbar`, `hr_pixel_tool`, `hr_vector_tool`). The options-bar group menu and Next/
  Previous Tool in Group follow the shown toolbar. No user regrouping (Magnus's call).
- Why: Magnus wants Photo more vector-based, like Affinity's Pixel/Vector personas, with Vector's
  tools brought in over time (plan: project memory "vector-in-photo-plan").
- Files: `crates/ui-egui/src/panels/hr_vector_toolbar.rs` (new: `VECTOR_SECTIONS`, switch),
  `// fork:` lines in `panels/toolbar.rs` (`visible_sections_in`), `input/hr_tool_cycle.rs`,
  `panels/title_bar.rs`, `state/tool_options.rs`,
  `panels.rs` (mod).
- Also (Magnus, 2026-12-05 19:19): the Pen and the shape tools draw paths in Pixel mode and
  vector shapes in Vector mode (`follow_mode`, applied on each switch and at start in
  `tool_memory.rs`). A Path/Vector choice made in the options bar is kept for that side, across
  switches and restarts (`hr_pixel_modes`, `hr_vector_modes`, 2026-12-06 audit). This replaces the
  always vector-first Pen default.
- On sync: if upstream changes `TOOL_SECTIONS` or how the toolbar reads it, keep the toolbar
  reading `hr_vector_toolbar::sections(app)`. New upstream vector tools may belong in
  `VECTOR_SECTIONS` too.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Rename layers in place (since 2026-12-05)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: renaming a layer in the Layers panel edits the name text where it stands, in the row's
  own font and position, with no box: only a thin accent line under it. The name is no longer
  drawn behind the field, and the field no longer covers the kind label under it. Keys are
  unchanged (Enter, Tab or a click elsewhere commits, Esc cancels, the whole name is selected).
- Why: Magnus found the boxed field odd-looking and misplaced; he wanted modern inline editing.
- Files: `crates/ui-egui/src/panels/layer_row.rs` (`row_name_font`, `paint_row_name`, the
  rename rect), `panels/layer_row_ui.rs` (`rename_field` takes the font, frameless field);
  `// fork:` comments.
- On sync: if upstream changes `rename_field` or the row's name painting, keep the field
  frameless at the name's rect and font, and skip painting the name while it is edited.

### Compact window buttons (since 2026-12-05)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: the Windows minimize / maximize / close buttons are 34 pt slots instead of the native
  46 pt, with a rounded 28 x 26 pt hover face (close turns red) and thinner 9 pt glyphs. The whole
  slot, full bar height, still takes the click, so the maximized corner still hits Close. The
  Pixel / Vector switch got a polish at the same time: each half sized to its icon and label,
  icon and text level, one accent pill that slides between the halves, hover lifts the label.
- Why: Magnus found the native-sized buttons too big and old-fashioned, and the switch not
  quite finished.
- Files: `crates/ui-egui/src/panels/titlebar.rs` (`BUTTON_WIDTH`, `FACE`, the Windows branch of
  `caption_buttons`, `paint_windows_glyph`; `// fork:` comments), `panels/hr_vector_toolbar.rs`.
- On sync: if upstream changes the Windows caption painting, keep the rounded face and the
  smaller slot; Linux (round) buttons are upstream's.

### Fill and stroke chips (since 2026-12-05)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: in Vector mode, or with a shape tool, a Pen or a path selection tool, the toolbar's
  foreground / background chips are Vector's Fill and Stroke: the front chip is the fill, the back
  one the stroke (drawn as a ring), None shows as a red slash. They show the selected shape's fill
  and stroke (copied into the colours when the selection or document changes). A new foreground
  or background (chip Color Picker, Color panel, Swatches, Alt-click) recolours the fill or
  stroke of every selected shape, Vector layers' shapes included, one History step, and the next
  shape uses it. Swap swaps fill and stroke, Default gives white fill / black stroke, a small None
  button under the fill chip (Alt: stroke) and the chips' right-click menu turn one off. Pixel
  mode with other tools is unchanged.
- Why: Magnus wants the colour chips to drive vector shapes like in Vector/Illustrator.
- Files: `crates/ui-egui/src/tools/hr_shape_paint.rs` (logic, drawing, tests), `// fork:` lines in
  `panels/toolbar.rs` (`color_chips`, `hr_chip`), `panels/apply_color.rs` (`recolour`,
  `background_changed`), `dialogs/color_picker_ui.rs`, `panels/color.rs`,
  `panels/color_panel_ui.rs`, `panels/swatches_ui.rs`.
- On sync: if upstream reworks the chips or `apply_color`, keep the `hr_shape_paint` calls
  (sync, chip drawing, swap/default/none in a vector context, background → stroke).
- 2026-12-07 (Magnus: colour everything selected on the canvas, like Illustrator): "selected
  shapes" also include every shape Direct Selection has anchors on (a marquee over several). Fill
  and stroke changes from the options bar, the Properties panel and their Color Picker reach all
  selected shapes in one History step (`hr_shape_paint::edit_all`; a new stroke colour keeps each
  shape's width; geometry stays on the one edited). X and D swap / reset fill and stroke on them
  in a vector context (`hr_shape_paint::shortcut`, hooked in `input/shortcut_dispatch.rs`). When the
  selected shapes differ, the chips show "?" and the Stroke panel's Weight "—", its Cap/Corner/Align
  buttons lighting only when all share them. Files: `tools/hr_shape_paint.rs`, `// fork:` lines in
  `tools/shape_options.rs`, `tools/vector_ui/options.rs`, `dialogs/shape_fill_ui.rs`,
  `input/shortcut_dispatch.rs`, `panels/toolbar.rs` (`hr_chip`), `panels/hr_stroke_panel.rs`. On
  sync: keep those calls going through `edit_all` / `shortcut`.
  Later the same day: the options bar's and Properties' Fill/Stroke swatches show "?" and their
  Stroke width is empty when the selected shapes differ (`mark_mixed` / `paint_mixed` in
  `tools/shape_paint_ui.rs` `swatch`, `width_field`), and the Layers panel's blend mode, Opacity,
  Fill and locks also reach shapes picked with Direct Selection (`direct_picks`, fork lines in
  `panels/layers.rs`).
- 2026-12-09 (Magnus: X with a shape's effect mask targeted also swapped the shape's fill and
  stroke): the chips are Fill and Stroke only while no mask is the target. With a layer mask,
  vector mask, an effect's own mask or the overall Effects mask targeted, X, D, the chips, the
  Color Picker / Color panel and the tool wheel work on the mask's foreground/background pair and
  leave the shape alone. One check: `vector_context` asks `PhotocraftApp::any_mask_targeted`
  (`app/targets.rs`), so every Fill/Stroke path follows it. On sync: keep that check.

### Pixel and Vector colours (since 2026-12-12)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: Pixel and Vector each keep their own foreground/background pair. In a vector context
  (Vector toolbar, or a shape, Pen or path selection tool) the chips are Fill and Stroke and pick
  up the selected shape's paint; before, that overwrote the brush colours for good. Now, when the
  side changes, the pair in use is put aside and the other side's comes back (entering Vector with
  shapes selected still shows their fill and stroke). The first time Vector is used it starts from
  the pixel colours. A targeted mask keeps its own pair (Mask colours); nothing switches while a
  mask is the target. Both pairs are saved with the tool options.
- Why: Magnus lost the colour he painted with after working on shapes (feature review
  2026-12-12, approved "fix everything").
- Files: `crates/ui-egui/src/tools/hr_color_sides.rs` (new: `Sides`, `tick`, tests),
  `state/tool_options.rs` (`hr_color_sides`), `app/frame.rs` (one `tick` line per frame),
  `tools.rs` (module).
- On sync: nothing upstream; if upstream adds its own per-tool colours, drop `hr_color_sides`.

### Shape is called Vector (since 2026-12-05)
- What: in the English UI, shape layers are "Vector" layers: Path to Vector, Vector to Path,
  Convert to Vector, Rasterize Vector, New Vector Layer, the Pen's Vector mode, the Properties
  kind "Vector Shape" and so on. Geometry names (Custom Shape, Rectangle, Shape Blur, brush tip
  shape, Combine Shapes) keep "Shape". Ids, commands, files and other languages are unchanged.
- Why: Magnus wants Photo vector-first; "Shape" was Photoshop's word.
- Files: `crates/ui-egui/src/hr_labels.rs` (the list; was `hr_vector_names.rs`), `// fork:` lines in
  `i18n.rs` (`tr`, `tr_ctx`, `tr_id` look the list up first for English), `lib.rs` (mod),
  `panels/props_layout.rs` (`kind_label`).
- On sync: new upstream strings about shape layers can be added to the list. Strings the engine
  makes (history names, default layer names) are not renamed.

### One vector layer type (since 2026-12-06)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: in the app every shape layer lives in a Vector layer. A shape layer outside one (from an
  opened PSD/SVG/PDF/Affinity file, dragged out of a group, Ungroup, Type to Shape, Pathfinder on
  loose shapes...) is wrapped in its own Vector layer named after it, in the same History step
  (or as the file opens). Its effects, mask, blending and opacity stay on the shape; clipping and
  visibility move to the Vector layer. PSD export writes a Vector layer that holds one shape and
  has neutral properties as that plain shape layer, so Photoshop shows an editable shape layer.
  Shape to Path works on a selected Vector layer or several shapes at once (one Work Path, the
  shapes and the emptied Vector layers removed, one step). Pixel mode: Pen and shape tools draw
  paths; Vector mode: vector shapes (unchanged, see Vector-style path tools).
- Why: Magnus wants one layer type for vectors (2026-12-06), not Photoshop shape layers beside
  Vector layers; paths in Pixel mode and shapes in Vector mode, each convertible to the other.
- Files: `crates/engine/src/hr_vector_layer.rs` (`adopt_loose`), `// fork:` lines in
  `engine/src/session/execute.rs` (`edit_with`, after `fx_layer_cmds::refresh_all`) and
  `session/documents.rs` (`add_document`); `crates/io/src/psd_export.rs` (`hr_single_shape`, used
  in `emit`; test in `psd_export/tests.rs`); `ui-egui/src/tools/hr_anchor_edit.rs`
  (`selected_shapes`, `shape_to_path`).
- On sync: keep the `adopt_loose_if_enabled` calls if upstream reworks `edit_with` or
  `add_document`; tests and the CLI leave it off (only the app calls `set_enabled`).

### Emptied Vector layers go away (since 2026-12-06)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: in the app, a Vector layer whose last shape is deleted, cut or moved out is removed in
  the same History step (Undo brings both back). If it was the active layer, the layer below it
  (else above, else its parent) becomes active. A Vector layer that was already empty stays.
- Why: Magnus (2026-12-06): an empty Vector layer should not be left behind.
- Files: `crates/engine/src/hr_vector_layer.rs` (`drop_emptied`, test
  `an_emptied_vector_layer_goes_away`), one `// fork:` line in `engine/src/session/execute.rs`
  (`edit_with`, right after `adopt_loose_if_enabled`).
- On sync: keep the call next to `adopt_loose_if_enabled` if upstream reworks `edit_with`.

### Vector layers (since 2026-12-05)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: a Vector layer is a layer group marked in its own XMP packet
  (`hrphoto:layerType="vector"`), shown in the Layers panel with the spline icon and the kind
  "Vector Layer", collapsed. In the app, every new shape (shape tools, Pen in Vector mode, Path to
  Vector) goes into a Vector layer in the same History step: into the active Vector layer, into
  the one the active layer is in, else into a new "Vector N" made around it. PSD, PSB and
  `.pcraft` keep it as a group of shape layers plus the marker, so Photoshop opens a group.
- Why: Magnus wants a Vector layer type, like Smart Object, that holds several shapes.
- Files: `crates/engine/src/hr_vector_layer.rs` (new: marker, `insert_shape`, `owner`), `// fork:`
  lines in `engine/src/lib.rs` (mod), `engine/src/cmd/vector_cmds/shape.rs` (`shape_create` and
  `path_to_shape` call `insert_shape`), `apps/photocraft/src/main.rs` (`set_enabled(true)`; tests
  and the CLI keep upstream's placement), `ui-egui/src/panels/layer_row.rs` (icon),
  `panels/props_layout.rs` (kind).
- On sync: if upstream changes how `shape.create` / `path.toShape` insert the layer, keep the
  `insert_shape` call. Next steps: merge shapes inside a Vector layer, Align and Shape Builder.

### Vector path engine (since 2026-12-05)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: Vector's geometry and path-operation crates, copied from highresno/vector
  (`crates/geom`, `crates/pathops`) into `crates/hr-vgeom` and `crates/hr-pathops`, package names
  kept (`vectorcraft-geom`, `vectorcraft-pathops`) so the code is unchanged. Their property tests
  that need Vector's testkit were left out. Workspace deps `kurbo` (0.13, serde) and `linesweeper`
  (craft-libs git rev, as in Vector).
- Why: booleans, Pathfinder, Shape Builder regions, offset and outline stroke for Photo's vector
  shapes, the same as in Vector.
- On sync: nothing upstream touches these. To refresh, copy the two folders from Vector again
  (keep the fork Cargo.toml files).
- Layer check (2026-12-06 audit): `cargo xtask layers` knows `vectorcraft-geom` (L0),
  `vectorcraft-pathops` and `vectorcraft-trace` (L1) and the `photocraft-hr` launcher (exempt)
  (`xtask/src/layers.rs`, `// fork:` rows). On sync: keep those rows in `TABLE`.

### Merge Shapes panel (since 2026-12-05)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: `vector.pathfinder {op}` (engine, `cmd/hr_pathfinder_cmds.rs`): Unite, Minus Front,
  Intersect, Exclude, Divide, Trim, Merge, Crop, Outline, Minus Back on the selected vector shapes
  (or the shapes in a selected Vector layer), replaced by the results, each keeping its source's
  fill and stroke, one History step. Window › Merge Shapes and Window › Align are dockable panels
  (tabs 2 and 3 of the Character group), usable in Pixel and Vector mode.
- Why: Magnus wants Merge Shapes / Shape Builder and Align as normal panels.
- Files: `crates/engine/src/cmd/hr_pathfinder_cmds.rs` (new), `// fork:` lines in `engine/src/cmd.rs`,
  `engine/Cargo.toml`; `crates/ui-egui/src/panels/hr_vector_panels.rs` (new), `// fork:` lines in
  `panels/panel_docking.rs` (PANELS, icons), `dock.rs` (Character tabs), `panels/dock.rs` (bodies),
  `menu_catalog.rs` (Window rows), `panels.rs` (mod), `tools.rs` + `tools/align_bar.rs` (shared
  consts). Icons `path-op-{divide,trim,crop,outline,minus-back}` (`assets/icons`, `icon_data.rs`,
  Hugeicons RENAME in `scripts/fork/hugeicons.py`, `icon_huge.rs`, ATTRIBUTION.md).
- On sync: if upstream gives Character its own tabs or panels a new registry, move the two panels
  with them.

### Shape Builder tool (since 2026-12-05)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: a Shape Builder tool in the Vector toolbar (own slot after Line; no key). It works on the
  selected vector shapes and every shape of a Vector layer that is selected or holds a selected
  shape. Hover highlights the region under the pointer (filled areas cut where they overlap);
  dragging across regions merges them into one new shape on release (look of the shape on top where
  the drag started, placed just above it); Alt + drag deletes the regions. One History step.
- Why: Magnus wants Vector's (Illustrator's) Shape Builder in Photo's Vector mode.
- Files: engine `cmd/hr_shape_builder_cmds.rs` (new: `vector.shapeBuilder {points, erase}`,
  `vector.shapeBuilderRegions`), `cmd/hr_pathfinder_cmds.rs` (helpers made `pub(super)`),
  `// fork:` lines in `engine/src/cmd.rs` and `shell_commands.rs` (`tools.select.shapeBuilder`);
  ui-egui `tools/hr_shape_builder.rs` (new), `Tool::ShapeBuilder` in `state/tool.rs`, `// fork:`
  lines in `tools.rs`, `lib.rs`, `canvas.rs` (region refresh), `canvas/tool_input.rs` (events),
  `tools/vector_ui/overlay.rs` (drawing), `icons.rs`, `tools/tool_reset.rs`,
  `canvas/tool_cursor/hr_icon.rs`, `panels/hr_vector_toolbar.rs`. Icon `shape-builder`
  (`assets/icons/shape-builder.svg`, Hugeicons `union-circle`, `icon_optical.rs`).
- Shift+M (Magnus, 2026-12-05) picks the Shape Builder, as in Illustrator, switching to the
  Vector toolbar and keeping the selected objects (`// fork:` block before `select_tool_by_key` in
  `input/shortcuts.rs`). Photoshop's Shift+M marquee cycling gives way, except while a marquee tool is active
  (then Shift+M cycles the marquees, 2026-12-06 audit); M still picks the marquees.
  Not when the Shape Builder has its own shortcut in Edit › Keyboard Shortcuts.
- On sync: if upstream adds tools, keep `Tool::ALL` and `shell_commands::TOOLS` in the same order.

### Scissors tool (since 2026-12-05)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: a Scissors tool in the Vector toolbar (own slot after Shape Builder; no key). A click on a
  segment or anchor of the active path (selected vector shape, vector mask, Work Path or selected
  saved path) cuts it there: a closed path opens, an open path splits in two (the second part
  stays in the same component). Hover highlights the segment and where the cut goes. One History
  step ("Scissors").
- Why: Magnus wants Vector's (Illustrator's) vector tools in Photo's Vector mode.
- Files: engine `cmd/path_edit_cmds/hr_cut.rs` (new, `path.cut`), `// fork:` lines in
  `path_edit_cmds.rs`, `cmd.rs`, `shell_commands.rs` (`tools.select.scissors`); ui-egui
  `tools/hr_scissors.rs` (new), `Tool::Scissors` in `state/tool.rs`, `// fork:` lines in
  `tools.rs`, `lib.rs`, `canvas/tool_input.rs`, `tools/vector_ui/overlay.rs`,
  `tools/direct_select.rs` (`shows`), `tools/anchor_tools.rs` (`draw_hit` made `pub(crate)`),
  `icons.rs`, `tools/tool_reset.rs`, `canvas/tool_cursor/hr_icon.rs`, `icon_optical.rs`,
  `panels/hr_vector_toolbar.rs`. Uses the existing `scissors` icon.
- On sync: as for the Shape Builder tool (keep `Tool::ALL` and `TOOLS` in the same order).

### Width tool (since 2026-12-23)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: a stroke can vary in width along its path, and stays editable. The Width tool (Vector
  toolbar, own slot after Line; no key) drags the stroke's edge out or in, ⌥ on one side only; a
  point moves along the stroke (⌥ copies it), ⇧-click picks several, Delete removes them, Esc
  drops a drag. The tool options show the profile and the picked points' Width, Left, Right and
  Position. The Stroke panel and the tool share the Profile menu: Uniform, Lens, Taper Start,
  Taper End, Pinch, Teardrop, Wave and Magnus's own saved profiles.
- Magnus's choice (2026-12-23): points stay where he put them when the path is edited, cut,
  joined, extended or reversed (`hr_width::follow` / `carry`), they do not stretch along as in
  Illustrator.
- Differs from Illustrator: Inside and Outside alignment keep working on closed shapes, and a
  closed shape shows only the points he made (the hidden helper opposite the first is `auto`).
- Dashes, gradient and pattern strokes, vector effects (also applied) and morphing follow the
  width. A Line tool line without arrowheads becomes a stroked path first
  (`vector.lineToStroke`). Text needs Convert to Vector. PSD, SVG, AI, PDF and the clipboard get
  the stroke as an outlined shape (`io/src/hr_width_export.rs`).
- Data: `ShapeStroke.widths` (`doc/src/hr_width.rs`): one profile for all subpaths or one each,
  widths as multiples of half the weight. Empty = as before, and then not written to the file.
- Files: new `crates/doc/src/hr_width.rs`, `crates/vector/src/hr_width.rs` + `hr_width/`, engine
  `cmd/hr_width_cmds.rs` + tests, `crates/io/src/hr_width_export.rs`, ui-egui
  `tools/hr_width_tool.rs`, `panels/hr_width_profiles.rs`, `assets/icons/dc-width.svg`. `// fork:`
  lines where strokes are drawn, measured, parsed, exported and where tools are listed
  (`git grep -n "Width tool\|hr_width"`).
- On sync: a new `ShapeStroke { .. }` literal needs `widths: Vec::new()`; code that measures a
  stroke's reach uses `reach_width()`; keep `Tool::ALL` and `TOOLS` in the same order. If upstream
  adds its own variable width, move `widths` to it and keep the points-stay-put rule.

### Filters on vector layers (since 2026-12-05)
- What: a filter chosen on a Vector layer no longer sits greyed out. Since 2026-12-05 evening it
  asks nothing: the layer becomes a Smart Object and the filter a smart filter on it, with a
  status-bar note (one Undo takes it back; Edit Contents edits the shapes). Since 2026-12-06 a
  single vector shape (and a type layer) takes the filter directly as a live effect in its
  Effects list instead (see "Live Effects"). Since 2026-12-06 (later) Vector layers and every
  other group do too ("Effects on groups" under Live Effects): nothing converts any more; the
  prompt below only shows for filters the engine refuses on such a layer.
  A filter that can't be a smart filter still asks "Convert to Smart Object / Rasterize / Cancel"
  (Rasterize turns a shape into pixels, a Vector layer into one pixel layer).
- Why: Magnus asked how filters work on vector layers; vector-first means the editable choice.
- Files: `// fork:` blocks in `crates/ui-egui/src/dialogs/rasterize_prompt.rs` (`filter_needs`,
  `vector_kind`, `vector_first`, `intercept_filter`, `confirm_filter`) and `dialogs.rs` (buttons).
- On sync: if upstream adds its own shape/group filter prompt, drop ours for theirs but keep Smart
  Object as the default for vector layers.

### Vector export (SVG, Illustrator) (since 2026-12-05)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: File › Export › Export Vector (SVG, Illustrator)… opens a window: format (SVG, or
  Illustrator .ai = a PDF page Illustrator opens), a preview of the file with two toggles (Show
  Vector / Show Images), and every visible top-level layer with Vector / Image / Omit (Vector
  greyed with the reason when it can't be one). Nothing is lost by default: vector shapes and
  Vector layers stay real vectors (solid paint; linear/radial gradients as SVG gradients), the
  rest goes in as images placed where they are (consecutive image layers rendered together,
  cropped). A layer that depends on what is under it (adjustment or effect layer, blend mode,
  clipping mask) turns everything under it into the same image, so the file looks like the
  canvas. In .ai the images are one picture under the vectors (vectors under an image join it),
  shapes at full opacity, solid paint only. Type goes in as an image for now (real text later).
  RGB and Grayscale documents. Saving a copy with a .svg or .ai name writes the defaults.
  A layer with anything in its Effects list (filters or effects) goes in as an image too, with
  its effects (2026-12-06; before, the effects were silently left out).
  The Layers panel marks a vector shape or Vector layer that this export would write as an image
  with a small picture icon; hovering it gives the reason (`panels/layer_row_ui.rs`
  `Indicator::VectorAsImage`, from `hr_vector_export::image_reason`; Magnus 2026-12-06).
- Why: Magnus wants SVG/Illustrator export that keeps vectors as vectors, loses nothing, and
  shows before export what stays vector and what is rasterized.
- Files: `crates/io/src/hr_vector_export.rs` (new: `rows`, `preview`, `export_svg_with`,
  `export_ai_with`), `hr_vector_page` appended to `crates/io/src/pdf.rs`, `// fork:` lines in
  `io/src/lib.rs` (mod, svg/ai in `export_stages_with_renderer`);
  `crates/ui-egui/src/hr_vector_export_ui.rs` (new), `// fork:` lines in `ui-egui/src/lib.rs`,
  `app/frame.rs`, `menu_catalog.rs`, `menus/invoke.rs`, `menus/state.rs`,
  `engine/src/shell_commands.rs` (`file.export.hrVector`).
- On sync: if upstream adds its own SVG export, compare and keep the better one; keep the preview
  and the per-layer choice.

### Pixel tools on vectors (since 2026-12-05)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: pixel tools on a vector shape or Vector layer no longer ask "Rasterize?". Brush, Pencil,
  Mixer Brush, Clone/Pattern Stamp, Healing, Spot Healing, Remove, Blur, Sharpen and Smudge paint
  on a new pixel layer right above, clipped to the shape (`vector.paintInside`); the sampling
  tools switch to sampling the layers below. Dodge and Burn get a clipped 50 % grey Overlay
  layer (RGB/Grayscale). The Eraser adds a layer mask (or uses it) and hides with it, whatever
  the background colour. The Paint Bucket sets the clicked shape's fill to the foreground colour
  (`vector.fillAt`); the live Gradient tool's drag sets the shape's gradient fill, laid out in
  its bounds (`vector.gradientFill`). On a Vector layer the shape under the click is used.
  Other pixel tools (Color Replacement, Background/Magic Eraser, History Brushes, Sponge, Red
  Eye, classic Gradient) still ask to rasterize.
- Why: Magnus approved phase 1 of the vector + pixel plan (Affinity-style: never rasterize
  silently, paint inside shapes on clipped layers).
- Files: `crates/engine/src/cmd/hr_vector_paint_cmds.rs` (new), `// fork:` lines in
  `engine/src/cmd.rs` and `engine/src/cmd/brush_cmds.rs` (`stroke_target`, `hr_vector_mask`);
  `crates/ui-egui/src/tools/hr_vector_paint.rs` (new), `// fork:` lines in `tools.rs`, `lib.rs`,
  `canvas/tool_input.rs` (press), `tools/gradient_ui.rs` (`finish`).
- On sync: if upstream changes the press order in `tool_input.rs`, keep our call before the
  rasterize prompt.
- 2026-12-08 (Magnus: gradients on Vector layers were hard to edit and worked worse than in
  Vector/Illustrator): a shape's gradient fill is edited exactly like a Gradient Fill layer's.
  `gradient.fill.set/.stop/.get` also take a vector shape (helpers `layer_gradient`,
  `gradient_frame`, `put_gradient` in `hr_vector_paint_cmds.rs`; `// fork:` lines in
  `gradient_fill_cmds.rs` `gradient_of`, `has_gradient_fill`, `frame_with_align`,
  `replace_fill`), so the Gradient tool's canvas widget (start/end, stops, midpoints, add/delete
  stops, double-click colour) and the Gradient Editor work on a shape with the same code
  (`gradient_ui.rs` `fill_of`/`frame_of`, preview through `put_gradient`). After a Gradient tool
  drag on a Vector layer the filled shape becomes active, so its widget shows at once. Fill chip
  (`hr_shape_paint.rs`, `toolbar.rs`): clicking a gradient fill opens the Gradient Editor on the
  shape instead of the Color Picker (which made it solid); its right-click menu has Color,
  Gradient and None (Illustrator's three buttons). Gradients panel on a shape keeps the gradient's
  layout (`presets/gradients.rs` select). On sync: if upstream lets `gradient.fill.*` edit shape
  fills itself, drop our helpers.
- 2026-12-08 evening (Magnus, grill-me decisions): the Gradient tool fills the SELECTED SHAPES only;
  a Vector layer alone gets nothing (status "Select the shapes to fill with a gradient"). Several
  selected shapes get one shared gradient (`vector.gradientFill` `"layers"`: the same start/end on
  the canvas, laid out in each shape's own frame, so a shape moved later takes its part along). One
  set of canvas handles edits them all, and so do the Gradient Editor and the options bar:
  `gradient.fill.set/.stop` edit every selected shape sharing the gradient (`edit_group`,
  `shared_gradient`, `edit_many` in `hr_vector_paint_cmds.rs`). Shapes whose gradients differ show
  no handles; a new drag unifies them. The drag preview shows only inside the shapes
  (`gradient_ui.rs` `display_doc`, `hr_vector_paint.rs` `preview_new`). No modifier key for
  per-shape: select that shape alone (Shift stays 45°, Alt the eyedropper). The fill chip's
  Gradient menu item lays one gradient across the selected shapes.

### Copy vector art for After Effects (since 2026-12-15)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: the same Copy of vector layers also puts an After Effects shape plan on the Windows
  clipboard (format `Imagine.AEShapes`, JSON `imagine-ae-shapes` v1), next to PNG, SVG and PDF.
  Magnus's Vector Paste panel for After Effects (highresno/vector-paste) builds it as native
  shape layers: one AE layer per copied layer (a Vector layer's shapes become groups), names and
  stacking kept, coordinates relative to the source artboard (its centre goes to the comp
  centre), live rectangles/ellipses as parametric shapes, path operations merged, linear/radial
  gradients, inside/outside strokes, and a list of what AE won't get (effects, masks, blend
  modes). Other apps ignore the format, so Copy to Illustrator/Vector/Figma is unchanged.
- Why: Magnus 2026-12-15: "paste inn vector filer ... direkte inn til After Effects" with the
  same position and layer structure as in Imagine.
- Files: `crates/engine/src/hr_ae_shapes.rs` + `hr_ae_shapes_tests.rs` (new),
  `crates/engine/src/lib.rs` (mod line); `crates/io/src/hr_vector_export.rs` (`gradient_line`,
  `gradient_frame`, `rgb` made shared, SVG export uses them);
  `crates/ui-egui/src/hr_vector_copy.rs` (artboard of the copy, third format),
  `ui-egui/src/services.rs` (`ClipboardAddVectorFn` takes `(format, bytes)` entries),
  `apps/photocraft/src/services.rs` (passes them to `windows_add_clipboard`).
- On sync: nothing upstream touches. Changing the plan format means changing
  `lib/plan.js` in highresno/vector-paste in the same go and bumping `VERSION`.

### Copy vector art (since 2026-12-05)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Edit › Copy of vector shapes, Vector layers or groups of shapes (no pixel selection)
  also puts SVG (`image/svg+xml`) and PDF (`Portable Document Format`) on the Windows clipboard
  next to the image, so Vector and Illustrator paste editable vectors. Photo's own Paste keeps
  using its internal copy.
  Since 2026-12-12 Copy Full Layers (Ctrl+Alt+C) does the same (it ignores a pixel selection).
- Why: phase 1 of the vector + pixel plan (Photo → Vector/Illustrator without losing vectors).
- Files: `crates/ui-egui/src/hr_vector_copy.rs` (new, uses `io::hr_vector_export`),
  `// fork:` lines in `ui-egui/src/services.rs` (`clipboard_add_vector`), `app/commands.rs`,
  `lib.rs`; `apps/photocraft/src/services.rs` (`windows_add_clipboard`).
- On sync: if upstream writes SVG on Copy itself, drop ours.

### Illustrator-style artboards (since 2026-12-06)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: no Photoshop canvas any more; the work is always on an artboard. File › New always makes
  "Artboard 1" (the Artboards checkbox is gone), and a file that opens without artboards (JPG, PNG,
  plain PSD, older .pcraft, New from Clipboard) is wrapped in "Artboard 1" the size of the image
  (a Background becomes a normal layer; the board is white behind it, else transparent). Image ›
  Canvas Size is called **Artboard Size** and resizes the active artboard around the anchor
  (layers stay put); the Crop tool's frame starts on the active artboard, and with several boards
  (or a board that no longer fills the canvas) the crop resizes that board instead of the canvas.
  Pixels past a board are kept, only hidden. A flat export (Save As/Export As PNG, JPG, …) of a
  one-board document is the board: the pasteboard and loose layers stay out. Delete Artboard in the
  Artboards panel keeps the layers (new `layer.artboard.delete`), and the last board can't be
  deleted. The Move tool's hover outline ends at the board, so a full-canvas layer no longer draws a
  big frame around everything. Image Size already scales boards with their content; the Move tool's
  auto-nesting already moves a layer to the board it lands on; PSD keeps Photoshop artboards.
  (Superseded 2026-12-08 by "Artboards work like canvases": membership no longer follows
  position, nothing is loose, Delete Artboard deletes the layers.) Membership followed position (`hr_model::settle_if_enabled`, called from `Session::edit_with`
  after edits that place or move layers: Paste, Place, Duplicate, transforms, Align, Move…): a new
  or moved layer joins the board its centre is on; a layer on no board goes above every board so a
  board's background never hides it (also in `auto_nest`, moves.rs); a paste centred off every board
  lands in the middle of the active board (Paste in Place keeps its spot). The selected Hand pans
  with a transform box open when the press is off the box (`hr_move_live::hand_press_off_box`,
  hooked in `canvas.rs`); upstream's Hand yielded to an open box everywhere, so after a paste it
  did nothing until a click closed the box.
  Where a layer sits for membership is `hr_model::nest_bounds` (2026-12-07, used by settle and
  `auto_nest`): its own content, never an effect layer's (After Effects-style Adjustment Layer)
  rendered pixels, which change whenever the layers below change; before, any Paste/Duplicate/Move
  re-rendered FLARE-type effect layers and settle threw them off their board to the top. Groups
  measure without their effect layers. Settle skips layers with Lock Position, Lock All or the
  artboard lock; a Duplicate's copies stay where Duplicate put them (a copy of a layer hanging
  past its board fell off it before); artboard edits (new, Add Beside, move, resize,
  Delete Artboard) re-home only layers on no board (they join a board now under them, the rest go
  above every board; board layers stay with their board). Effect layers refresh again after a
  layer changed board. Test: `crates/engine/tests/hr_artboard_membership.rs` (own binary, the
  model is a process-wide switch).
  Image Size (2026-12-07) works on the active artboard: the dialog starts from its size
  (`dialogs/sizing.rs`), `image.imageSize` turns the typed size into a factor for the whole
  document (`hr_model::image_size_board`, `image_cmds.rs`), so that board gets exactly that size
  (`hr_model::snap_board_size`) and other boards scale by the same factor. Before, it used the
  hidden canvas (all boards and gaps), so typing the board's own size squeezed every board.
  Layers on no board render on the pasteboard: `fit_canvas` also grows the canvas to their bounds
  (`hr_model::loose_bounds`), after settling and when a document opens.
  No canvas edge in an artboard document: the pasteboard reaches a few screen pixels past the canvas
  (`artboard_ui::pasteboard_quads`, no light seam) and the canvas Line border and drop shadow are
  off (`canvas.rs`).
  RAW Develop previews the layer's artboard, not the hidden canvas (`hr_model::preview_bounds`,
  `dialogs/camera_raw_ui/convert.rs`); Liquify and Filter Gallery fit and show only that artboard
  (`hr_view` in `liquify_ui.rs`, `gallery_ui.rs`; their maths still run on the canvas, as OK does).
  Vanishing Point works on the main canvas, so it needs nothing.
  Artboards are always transparent (`hr_model::transparent_boards`, on open, File › New and after
  every edit): a board's white/black/custom background becomes a Solid Color fill layer
  "Background" at the bottom of its layers; New Document › Transparent makes none. The artboard
  background controls (Artboard tool bar, Properties) are hidden. Every export keeps alpha where
  its format has it (upstream's encoders); JPG and the like flatten as before.
- Why: Magnus (2026-12-06) finds canvas vs artboard confusing and wants Illustrator's model.
- How: an artboard is still upstream's top-level artboard group inside (so PSD, Artboards to
  Files and every artboard command keep working); the Layers panel already hides it (Artboards
  panel scope). The model is on only in the desktop app (`hr_model::set_enabled(true)` in
  `apps/photocraft/src/main.rs`), so tests and the CLI keep upstream's behaviour.
- Files: `crates/engine/src/cmd/artboard_cmds/hr_model.rs` (new), `// fork:` lines in
  `artboard_cmds.rs` (mod, `layer.artboard.delete` spec), `cmd.rs` (file.new), `color_cmds.rs`
  (`open_document`), `edit_cmds.rs` (New from Clipboard), `image_cmds.rs` (canvas size, crop, label),
  `file_cmds/save.rs` (`encode`), `ui-egui`: `menu_catalog.rs`, `dialogs/sizing.rs`,
  `dialogs/new_doc_ui.rs`, `dialogs/open_prompt.rs`, `dialogs/export_dialog.rs`, `app/files.rs`,
  `tools/crop_ui.rs`, `tools/move_hover.rs`, `panels/hr_artboards.rs`.
- On sync: if upstream changes `canvas_size`, `crop`, `encode` or `open_document`, re-apply the
  one-line hooks. If upstream ever stores artboards outside layer groups, move `hr_model` onto it.
### Artboards panel (since 2026-12-05)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: Window › Artboards, a dockable panel (tab 4 of the Navigator group) listing the artboards
  top first (shape in its background colour, name, size, layer count) and "Outside Artboards" when
  top-level layers are on no board. Click = that artboard is active (its top layer selected);
  double-click = zoom to it; right-click = Zoom to Artboard, Rename, Duplicate, Add Artboard Beside,
  Delete; + and trash at the bottom. In a document with artboards the Layers panel shows only the
  active artboard's layers, under a line naming it (click selects the artboard itself); the All
  button at the end of the Opacity/Fill row shows every artboard (saved as
  `layersPanelOptions.hrAllArtboards`). The active artboard follows the active layer (canvas click,
  new layer, undo, ⌥[ ]); a press with any tool but Move, Artboard, Hand, Zoom, Rotate View and the
  samplers inside another artboard first selects that artboard's top layer. Zoom/pan never change
  it. Smart Object rows say "linked ×N" when N layers share the contents; the layer menu has
  Duplicate to Artboard › <board> (copy into that board, same spot, Smart Objects stay linked).
  View state only: nothing new in the document or PSD.
- Why: Magnus finds one shared layer stack for all artboards (Illustrator) messy; he wants Layers
  to show the artboard he works in, and Smart Objects reused across artboards.
- Files: `crates/ui-egui/src/panels/hr_artboards.rs` (new), `// fork:` lines in `panels.rs` (mod),
  `dock.rs` (Navigator tabs), `panels/dock.rs` (body), `panels/panel_docking.rs` (PANELS, icon),
  `menu_catalog.rs` (Window row), `state/panel_state.rs` (`hr_all_artboards`), `panels/layers.rs`
  (header, scoped rows, All button via `hr_with_all_button`), `panels/layer_row.rs` (linked label,
  Duplicate to Artboard), `canvas.rs` (`handle_primary_canvas_input` press hook).
- On sync: if upstream changes the Layers panel's row listing (`panel_rows`) or the Navigator tabs,
  re-apply the two hooks; if upstream adds its own artboard filter, prefer theirs for the rows and
  keep the panel.
### Smart Objects unpack on vector export (since 2026-12-05)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: File › Export › Export Vector writes a Smart Object whose contents are vectors (SVG,
  Illustrator/PDF through its SVG preview or editable PDF import, nested Photo/PSD documents of
  shapes, also Smart Objects inside them) as real vector paths, placed with the Smart Object's
  size, position and rotation (strokes scale with it). The same Smart Object in several places or
  artboards unpacks at each. Skipped (stays an image) with warp, perspective, stack mode, visible
  smart filters, or contents with pixels, type, pixel masks or effects. Artboards now export as
  vectors too: a clipped group with the artboard background (SVG `clipPath`, PDF `re W n`).
- Why: Magnus works with the same vector Smart Object in several artboards and wants it to come
  out as vectors together with the rest.
- Files: `crates/engine/src/hr_smart_unpack.rs` (new; registered in `engine/src/lib.rs`),
  `// fork:` re-export of `display_source` in `engine/src/cmd/smart_cmds.rs` (and `pub(crate)` in
  `smart_cmds/rendering.rs`), `ui-egui/src/hr_vector_export_ui.rs` (uses the unpacked copy),
  `io/src/hr_vector_export.rs` (artboard clip + background).
- On sync: if upstream changes how Smart Object sources map to the canvas (`source_box`,
  `place`), check the mapping in `hr_smart_unpack::contents`.

### Vector layer thumbnails (since 2026-12-05)
- Area: [docs/fork/vector-layers.md](docs/fork/vector-layers.md)
- What: in the Layers panel a shape layer's thumbnail shows its whole shape (fill and stroke),
  fitted into the square with a small margin over a checkerboard, instead of a cover-cropped crop
  of its bounds (a rectangle filled the box). A Vector layer shows all its visible shapes together
  the same way, instead of the spline icon (kept for an empty Vector layer). Since 2026-12-12 the
  shapes inside show at their own Opacity and Fill (and their groups' Opacity).
- Why: Magnus wants the thumbnails of his Vector app (fitted, whole shape).
- Files: `crates/ui-egui/src/app/hr_vector_thumbs.rs` (new; `pub(crate) mod` in `app.rs`), and a
  `// fork:` early branch at the top of `draw_layer_thumb` in `ui-egui/src/panels/layer_row.rs`.
- On sync: if upstream changes `draw_layer_thumb` or the thumbnail cache (`thumbs`,
  `store_thumb`), keep the early branch before its `match`.

### Move tool like Vector's Selection tool (since 2026-12-05)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: the Move tool is Vector's Selection tool on every layer and in both toolbar modes
  (Magnus, like Affinity): a click always picks what is under it as a whole object (Auto-Select
  and its Group/Layer menu are gone from the options bar; Ctrl does not turn picking off). With
  the Vector toolbar or a vector active, selected pixels never float; on a raster layer in Pixel
  mode they still move. Grouping is upstream's Ctrl+G / Ctrl+Shift+G (a group in a Vector layer
  is picked whole, double-click gets the shape inside). Everywhere, a Vector
  layer works like a Vector/Illustrator layer: a click or marquee picks the objects in it (a shape,
  or a group in it as a whole; double-click a group's shape to get the shape), not the whole
  layer, even when the whole Vector layer was selected. Thin strokes are hit within 4 screen points of their path. Hovering outlines a shape
  along its own path instead of a box. Direct Selection: a press inside a shape (off its path)
  takes all its anchors and drags the whole shape. Only the selected shape (the active shape
  layer, or the path being edited) shows its anchors and can be hit there; other shapes are
  picked first by a press inside or on them, and a click on empty canvas deselects the shape so
  its anchors go (`hr_shown`, `fill_hit`, `marquee` fork block). A Direct Selection marquee over several
  shapes (selected or not) selects the anchors inside on all of them (`hr_more`); dragging one
  moves them all in one History step (extra `path.moveAnchors` with a shared `coalesce` key).
  A click on an image layer selects that layer. A press on a shape's body with some of its anchors selected
  drags those selected anchors (and other shapes' selected ones), not all; with none selected it
  takes all. `fill_hit` reads the sharp path of a shape with Live Corners (it read the drawn
  path, whose arc anchors the commands don't know, so the drag snapped back).
  2026-12-07 (Magnus: moving points on several shapes only sometimes worked): with two or more
  anchors selected, a press within reach of any selected anchor, on any shape, drags them all
  before a handle or another shape's segment nearby can take the press (`hr_selected_anchor_at`);
  a press on a segment whose two anchors are selected drags the whole selection too (`seg_ends`).
- Why: Magnus wants the Move tool to work exactly like Vector's Selection tool when working with
  vectors, and Direct Selection like Vector's.
- Files: `crates/engine/src/hr_vector_layer.rs` (`object_of`, `outline_near`), `// fork:` lines in `engine/src/cmd/pick_cmds.rs` (`top_group`,
  `layers_hit_near`, `hr_move_auto_select_target`, `layer.pickAt` `tolerance`), and in ui-egui
  `tools/hr_move_select.rs` (`vector_like`, `auto_selects`, `target`, `tolerance`,
  `draw_hover_paths`) with `// fork:` lines in `canvas/tool_input.rs`, `canvas/move_ui.rs`
  (`moves_selected_pixels_with`), `tools/move_hover.rs`, `tools/move_box.rs`,
  `tools/move_distance.rs`, `tools/direct_select.rs` (`fill_hit`; a press on an image layer
  selects that layer), `panels/options_bar.rs` (Auto-Select controls hidden).
- On sync: if upstream changes `layer.pickAt`, `top_group` or how the Move press reads
  `move_auto_select`/`move_target`, keep the calls to `hr_move_select`.

### One colour picker everywhere (since 2026-12-17)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: the compact Color Picker's face (square, tracks, value field, swatch folder) is the only
  colour picker: the Color panel shows it (foreground/background chips, swap, default; no mode
  menu), the box beside the brush picker shows it instead of the HSB wheel, a shape's Fill/Stroke
  box shows it on its Solid Color tab (no Recently Used row or folder list), and
  Shift+Alt+right-click on the canvas opens the Color Picker at the pointer instead of the HUD.
  Swatch tiles have one look in picker and panel. Style Picker and Q wheel set colours through
  `tools.setColors`. Swatches panel folders drag to reorder (stored in `group_order`).
- Why: Magnus 2026-12-17: "all colour pickers must use the picker I built, always, everywhere";
  and the six items of the colour review.
- Files: new `dialogs/color_picker_ui/hr_live.rs`; `hr_popover.rs` (`Face`, `face`, `chip_pair`,
  `swap_default`, `add_swatch`), `tools/hr_brush_wheel.rs`, `tools/paint_picker.rs`,
  `widgets/hr_swatch_cell.rs`, `hr_tokens.rs` (`swatch`), `panels/swatches_ui/hr_view.rs`;
  `// fork(colour):` lines in `panels/dock.rs`, `panels/panel_docking.rs`,
  `panels/color_panel_ui.rs` (`pub`), `canvas/paint_mouse.rs`, `tools/hr_tool_wheel.rs`,
  `tools/hr_style_picker.rs`, `panels/preset_panels.rs` (`group_drop_before` pub(crate)).
- On sync: upstream's Color panel (`color_panel_ui::panel`), HUD (`color_hud`) and the shape
  paint popover's solid list are no longer shown; port upstream improvements to the face if
  wanted. Upstream tests of those are `#[ignore = "fork(colour): ..."]`; keep them ignored or
  delete with the upstream code. If upstream changes `tools.setColors` params, update
  `hr_live::set_tool_colour`.

### Compact color picker (since 2026-12-05)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: every Color Picker (foreground/background, type, layer styles, fills, strokes, gradient
  stops, other dialogs' colour fields) is a compact popover instead of Photoshop's big dialog,
  with no title band. It opens beside the pointer and closes on a press outside it, keeping the
  colour (as OK); Esc cancels. Top: foreground and background chips when it edits a tool colour
  (click one to edit it; both changes apply on OK), swap, black and white (D and X work while it
  is open, 2026-12-19). Tabs: Square (the
  radio-chosen component, H by default, as a horizontal track, and with H also S and B tracks)
  and Values (a compact HSB wheel over all of Photoshop's numbers and radios, Only Web Colors,
  print gamut warning; no value row or swatches there). The
  image is the eyedropper only after the pipette icon is clicked (one sample, then off). A value
  field cycles HEX, RGB, HSL and OKLCH with Copy; the Swatches panel's open folder as tiles (same
  open folder as the panel; Alt-click sets the background; + adds to that folder); Cancel / OK.
  Beside the brush picker (right-click with a painting tool) sits the same face, live (since
  2026-12-17, see One colour picker everywhere; before that an HSB wheel).
- Why: Magnus picked it from the color picker comparison (artifact "Color picker options") and
  wants one picker everywhere, changed in one place; he then asked for it narrower, without the
  title, with S/B tracks instead of Wheel/Sliders tabs, closing on an outside click, no automatic
  eyedropper, and the wheel next to the brush popup.
- Files: `crates/ui-egui/src/dialogs/color_picker_ui/hr_popover.rs` (the whole face, `wheel_hsv`),
  `tools/hr_brush_wheel.rs`; `// fork:` lines in `dialogs/color_picker_ui.rs` (module,
  `eyedrop_top`, `sample_at` disarms, `confirm_target` applies the other tool colour),
  `dialogs.rs` (body call, width, no min width, no title band, margin, opens at the pointer,
  outside press confirms), `canvas.rs` and `control/dispatch.rs` (`eyedrop_top` instead of `top`
  for the image eyedropper), `canvas/paint_mouse.rs` (wheel beside the brush picker),
  `tools.rs`, `lib.rs`. (`screen_picker::hr_icon_button` was unused and is gone since 2026-12-12.)
- On sync: upstream's `color_picker_ui::body` is no longer called; keep the host calling
  `hr_popover::body`. If upstream changes the picker's fields (`color`, `__hsv`, `__lab`, `__cmyk`,
  `__mode`, `__orig`), update `hr_popover.rs`. Upstream tests that click the old dialog's
  buttons or sample the image with the picker open may fail.
- The last two egui pickers are gone (2026-12-06 audit): the Frame tool's Stroke colour uses
  `widgets::color_edit_button_srgba`, and a shape gradient's colour stop opens the picker through
  `request_for_widget` instead of an inline egui colour field (`tools/frame_tool.rs`,
  `tools/shape_gradient_ui.rs` `stop_picker_id`; `shape_paint_ui.rs` lost `picker_color`/`picker_rgba`).

### Window menu opens fork panels (since 2026-12-05)
- What: Window › Align, Artboards and Merge Shapes are no longer greyed out; any panel in the
  docking registry (`PANELS`) is enabled in the Window menu and opens in its group (or floating).
- Why: they were greyed out in Pixel and Vector mode because the enabled check fell through to the
  engine, which does not know our panels.
- Files: one `// fork:` arm in `crates/ui-egui/src/menus/state.rs` (`is_enabled`) and one line in
  `menus/items.rs` (`is_live`: a catalogue item that is not live is always greyed; the first fix
  missed this). Guard test `hr_window_menu_tests` in `panels/panel_docking.rs` checks every
  `PANELS` entry is live and enabled.
- Area: [docs/fork/panels.md](docs/fork/panels.md)
- On sync: if upstream rewrites `is_enabled` or `is_live`, keep both rules for `window.panel.<registered
  panel>`.

### Toolbar editor per mode (since 2026-12-05)
- What: Edit › Keyboard Shortcuts and Menus › Toolbar has Pixel and Vector tabs (opens on the
  current mode). Each mode has its own shown tools: Pixel keeps `prefs.toolbar.hidden`, Vector
  uses `ToolOptions::hr_vector_hidden`, and its "More Tools" section adds any Pixel tool to the
  Vector toolbar (`hr_vector_extra`, shown as one extra section at the end).
- Why: Magnus wants to choose himself which tools each mode offers; the editor only listed the
  Pixel tools.
- Files: `prefs/prefs_ui/toolbar_editor.rs` (tabs, sections, card/preview take (tool, shown)),
  `panels/hr_vector_toolbar.rs` (`visible`, `visible_slot`, `extra_slots`, section names),
  `state/tool_options.rs` (two fields), `// fork:` lines in `panels/toolbar.rs`,
  `input/hr_tool_cycle.rs`.
- On sync: if upstream changes `TOOL_SECTIONS` or the toolbar editor, keep both tabs.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Toolbar colour chips on top (since 2026-12-05)
- What: the colour chips (foreground/background, or fill/stroke) sit at the top of the toolbar,
  under its header, in both modes. The Quick Mask and Screen Mode buttons are gone from the
  toolbar; F and the Select / View menus still run them (Q is the tool wheel). Later the same day: the header row
  (two-column and move-to-other-side buttons) is gone too, so the chips are at the very top; the
  toolbar is always one column (`toolbar_double` forced off).
- Why: Magnus wants the colours in the same place in both modes and found the two buttons
  unnecessary.
- Files: `crates/ui-egui/src/panels/toolbar.rs` (`toolbar`: chips moved up, footer, the bottom
  block removed).
- On sync: upstream's changes to the bottom block (quick mask / screen mode buttons) can be
  dropped. Upstream tests that click those buttons (`panels.rs` around "Edit in Quick Mask Mode",
  `panels/type_flyout_tests.rs` screen mode tests) fail here; skip or adapt them.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Icon panel flyouts (since 2026-12-05)
- What: a panel that flies out of a column collapsed to icons fills the dock's height, top to
  bottom; its width is remembered per panel (`Panels::hr_flyout_widths`); its icon gets the
  active tool's accent tile.
- Why: Magnus wanted the flyouts to use the whole height, keep the width he gave each one, and
  show clearly which icon is open.
- Files: `crates/ui-egui/src/panels/panel_docking.rs` (`show_layout` draws a copy of the layout
  with the flyout's group at full height and its saved width, drops height drags and stores width
  drags; `in_iconic_column`, `hr_flyout_layout`; `PanelContent::paint_icon`), `state.rs` (field).
- Area: [docs/fork/panels.md](docs/fork/panels.md)
- On sync: craft-ui places the flyout (`render/iconic.rs`); if it changes how `group.height` or
  `flyout_width` are used, adapt `hr_flyout_layout`.
- 2026-12-06: switching between icons in different groups (Character → Align) flashed one frame:
  craft-ui switches the flyout while drawing, after our layout copy was made for the old panel, so
  the new one showed for a frame at the column's width and with its group's old tab. `show_layout`
  now asks egui to redo the pass (`request_discard`) when the flyout changed, so the new panel
  appears at once, like switching tabs. On sync: if craft-ui switches the flyout before drawing it,
  the discard can go.

### Stroke panel (since 2026-12-05)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: Window › Stroke, a dockable panel (tab 5 of the Character group) laid out like Vector's
  Stroke panel: Weight with Vector's preset list, Cap, Corner + Limit, Align Stroke, Dashed Line
  with three dash/gap pairs (in px; stored in widths as Photo does), and for line shapes
  arrowheads on/off, swap and width/length scale. Edits every selected vector shape (and the
  shapes of a selected Vector layer) through `shape.edit`, one History step per gesture. No
  arrowhead library. Since 2026-12-23 it has a Profile row (see Width tool).
- Why: Magnus wanted Vector's Stroke panel in Photo.
- Files: `crates/ui-egui/src/panels/hr_stroke_panel.rs` (new), `// fork:` lines in `panels.rs`,
  `panels/dock.rs`, `panels/panel_docking.rs` (PANELS, icon), `dock.rs` (Character tabs),
  `menu_catalog.rs` (Window row). Icons `assets/icons/dc-*.svg` copied from Vector
  (`icon_data.rs`, ATTRIBUTION.md).
- On sync: if upstream adds its own stroke panel or changes `ShapeStroke`, map the panel to it.
- 2026-12-12 (area review): Cap, Corner, Align, Limit and dashes change only shapes that already
  have a stroke (greyed out while none does); before, they gave fill-only shapes a default 3 px
  stroke in the fill's colour. Weight on a shape without a stroke adds one in the Stroke chip's
  colour (`set_stroke`, `set_weight`, test in `hr_stroke_panel.rs`).

### Align panel like Vector's (since 2026-12-05)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: Window › Align now matches Vector's Align panel: Align Objects (with Horizontal &
  Vertical Align Center), Distribute Objects, Distribute Spacing with a spacing value, and Align
  To Selection / Key Object / Artboard. The key object is the active layer (last clicked) and
  stays put; with a key, Distribute uses the exact spacing. One layer aligns to its artboard.
  Engine: `align.objects`, `align.distribute`, `align.distributeSpacing`
  (`cmd/layer_multi_cmds/hr_align.rs`); upstream's `layer.align.*` are unchanged. Window ›
  Merge Shapes is renamed Pathfinder (panel id `mergeShapes` kept so saved layouts still work)
  and gains Vector's Expand button, Alt-click compound shapes (`layer.combineShapes.*`), a panel
  menu (Repeat, Pathfinder Options, Make/Expand Compound Shape); `vector.pathfinder` takes
  Divide/Outline on one shape, drops strokes for Trim/Merge/Crop, lets Merge join same-paint
  shapes, and takes `precision`, `removeRedundantPoints`, `removeUnpainted`.
- Why: Magnus wanted Photo's Align and Pathfinder panels to be Vector's.
- Files: `crates/engine/src/cmd/layer_multi_cmds/hr_align.rs` (new), `// fork:` lines in
  `layer_multi_cmds.rs` (mod) and `cmd.rs` (specs); `cmd/hr_pathfinder_cmds.rs`;
  `crates/ui-egui/src/panels/hr_vector_panels.rs`.
- On sync: nothing upstream to merge unless its align code moves; `hr_align` reuses
  `align_bounds`, `move_layers`, `with_links`, `top_level` from `layer_multi_cmds`.

### Options bar without tool icon (since 2026-12-05)
- What: the tool options bar no longer starts with the active tool's icon, its group chevron
  menu and the right-click Reset Tool / Reset All Tools menu.
- Why: Magnus never used them ("bloat").
- Files: `crates/ui-egui/src/panels/options_bar.rs` (block removed). The unused group menu
  module `panels/hr_tool_group_menu.rs` was deleted (2026-12-06 audit).
- On sync: drop upstream changes to that icon block; upstream tests that use the options bar's
  tool icon fail here.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Image Trace, Simplify and Smooth (since 2026-12-05)
- What: Layer › Image Trace… (`image.trace`) traces the active layer (pixel layer, Smart Object,
  shape or type layer; only the selected part when there is a selection) with Vector's tracer and
  puts the result in a new Vector layer "Image Trace N" above it, one shape per colour (or one per
  traced shape with Separate Shapes, up to 3,000), and hides the source, in one History step.
  Presets (Default, Auto Color, High/Low Fidelity Photo, 3/6/16 Colors, Shades of Gray, Black and
  White Logo, Sketched Art, Silhouettes, Line Art, Technical Drawing, Outline, Flat Logo) fill the
  fields; changing a field makes the preset Custom; fields the mode doesn't use are hidden. Layer ›
  Vector › Simplify… (`vector.simplify {level|auto, cornerAngle, straightLines}`, opens at
  Auto-Simplify's level) and Smooth… (`vector.smooth {level}`) refit the selected vector shapes (or
  the shapes of a selected Vector layer). All three dialogs preview live on the canvas at full
  resolution. Gradients and Auto Grouping of the tracer are not used yet.
  2026-12-12: with Method Overlapping, only a run of one colour in stacking order is joined (each
  path its own part), so a colour traced above others no longer drops under them or cuts holes.
- Why: Magnus calls Image Trace the most important feature to get right, and wants Simplify and
  Smooth with it; Photo becomes his one app (Vector will be retired), so Vector's tracer and path
  refits move here.
- Files: `crates/hr-trace` (new: Vector's `crates/trace` at 76f7cd8, package name kept),
  workspace `craft-image-codecs` dep in `Cargo.toml`; `crates/engine/src/cmd/hr_trace_cmds.rs`
  (new), `// fork:` lines in `engine/src/cmd.rs`, `engine/Cargo.toml`;
  `crates/ui-egui/src/hr_trace_ui.rs` (new), `// fork:` lines in `dialogs/filter_dialog.rs`
  (PREVIEWED, FULL_RESOLUTION_PREVIEW, `apply_command_defaults`, `body`), `menu_catalog.rs`
  (Layer rows), `lib.rs` (mod).
- On sync: if upstream renames `filter_dialog::body`/`PREVIEWED` or adds its own Image Trace,
  move the hooks or drop ours. `crates/hr-trace` is now Imagine's own copy (Vector is retired).
- Area: [docs/fork/image-trace.md](docs/fork/image-trace.md)

### Optimal curve fitting, gradients and AI clean-up in Image Trace (since 2026-12-06)
- What: one shared curve-fitting core, `crates/hr-fit` (`photocraft-hr-fit`): Raph Levien's optimal
  Bézier fitting (kurbo's `simplify_bezpath`), snapping of pieces to exact straight lines and
  circular arcs, collapse of the 1 px "jogs" a trace leaves beside level flats, and a seam-aware
  refit (`refit_shared`) that refits every edge two shapes share once, so abutting shapes never
  open a gap. A refit is only kept with fewer anchors and within the tolerance. Image Trace uses it
  by default (`optimalCurves`, `snapArcs`; a traced disc: 16 → 5 anchors), Simplify has
  `method` Best (default: classic or optimal, whichever has fewer anchors)/Optimal/Classic and
  `snap`, Smooth refits its result. Image Trace's `gradients` option now works: traced linear
  gradients become gradient fills (canvas-aligned). `aiCleanup` traces a Real-ESRGAN
  (general x4v3, BSD-3, ~5 MB, downloaded with the other models) upscaled and de-noised copy
  (×4, or ×2/×1 averaged down to fit 4096 px) and scales the result back; the upscale is cached
  for the live preview; without the model it traces as usual and reports `"aiCleanup":"not ready"`.
- Why: Magnus's top feature; asked for better curve fitting, gradients and AI clean-up
  (2026-12-06 phase 1).
- Files: `crates/hr-fit` (new; registered in `xtask/src/layers.rs`), `crates/ml/src/upscale.rs`
  (new) + fork lines in `crates/ml/src/{lib,native}.rs` (slot 3, `upscale`, `upscale_ready`),
  `crates/engine/src/cmd/hr_trace_cmds.rs`, `crates/engine/Cargo.toml`,
  `crates/ui-egui/src/hr_trace_ui.rs` (gradients hidden for B&W and Flat Logo).
- On sync: nothing upstream touches; kurbo is the workspace's 0.13.
- Area: [docs/fork/image-trace.md](docs/fork/image-trace.md)

### Toolbar up to the title bar (since 2026-12-05)
- What: the toolbar column starts right under the title bar; the options bar starts to its right
  (the toolbar is drawn before the options bar). The dock-edge layout (toolbar beside the dock)
  keeps the old order.
- Why: Magnus wants the toolbar to reach up to the Photo icon.
- Files: `crates/ui-egui/src/app/frame.rs` (`toolbar_first`, the toolbar/dock flags computed
  before the options bar).
- On sync: if upstream reorders the panels in `frame.rs`, keep the toolbar before the options bar.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Tool options in the title bar (since 2026-12-05)
- What: the tool options sit in the title bar, after the Pixel/Vector switch, up to the layout tabs;
  the separate options bar row is gone while the title bar shows (it comes back when the menu bar
  is hidden). They scroll sideways with the wheel when they do not fit; empty space still drags
  the window. No centred document title (the tab names the file). The help texts at the end of
  the tool options are gone everywhere (`hint` draws nothing; removed at the call sites in
  `tools/vector_ui/options.rs` (Path/Direct Selection, Pen, Freeform, Curvature, Add/Delete Anchor
  "No options"), `tools/retouch_ui.rs` (Patch, Content-Aware Move, Clone/Healing source, Art
  History, Quick/Object Selection, Red Eye), `tools/eyedropper_ui.rs`, `tools/slice_ui.rs` (locked
  note), `tools/analysis_ui.rs` (Color Sampler)). A thin divider separates the switch from the options.
  Window › Options still shows or hides them.
- Why: Magnus wanted the room: one row less, no repeated file name, no hint texts.
- Files: `panels/options_bar.rs` (`contents` split out of `options_bar`, `in_title_bar`, `hint`
  draws nothing), `panels/title_bar.rs` (title replaced by the options; `title_job`/`title_x`
  unused), `app/frame.rs` (`options_in_title`), `tools/analysis_ui.rs` (one hint).
- On sync: upstream edits to `options_bar`'s inner block go into `contents`. Upstream tests that
  look for the title text or the options bar row fail here.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Slimmer toolbar (since 2026-12-05)
- What: the toolbar column is 40 pt wide (was 50) with 32 pt tool slots, 4 pt side margins,
  18 pt glyphs and slightly smaller colour chips (19 pt, 11 pt offset) in the non-Pro themes.
- Why: Magnus wants it closer to Photoshop's width and more room for the canvas.
- Files: `crates/ui-egui/src/panels/toolbar.rs` (`toolbar_columns`, margin `m`, `chip_metrics`,
  `toolbar_icon_size`).
- On sync: keep our numbers; upstream tests on the old sizes (`type_flyout_tests.rs`
  `toolbar_icon_size`) fail here.
- Area: [docs/fork/toolbar.md](docs/fork/toolbar.md)

### Reset Transform on the canvas menu (since 2026-12-06)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: right-clicking the canvas on a smart object (Move tool, or a selection tool with nothing
  selected) shows Reset Transform under Free Transform. It runs upstream's
  `layer.smartObjects.resetTransform` (100 % of the contents' own size, no rotation, skew or warp,
  centred where the object is; one undo step). Layer › Smart Objects and the Layers panel menu
  already had it upstream.
- Why: Magnus wanted a quick way back to the smart object's original size and orientation.
- Files: since 2026-12-07 the canvas menu is the Layers panel's own menu (see "Canvas menus use
  the layer menu"), which already has Reset Transform for smart objects.

### Photo files by default (since 2026-12-06)
- Area: [docs/fork/smart-objects-io.md](docs/fork/smart-objects-io.md)
- What: Save / Save As on a new document, or on a file whose format can't keep everything
  (JPEG with layers, etc.), suggests Photo's own `.pcraft` instead of PSD; the "Photo" type is
  first in the Save As list. A document opened from a PSD still saves back to its PSD.
- Why: Magnus works in Photo from now on; PSD is only for print shops, clients and After Effects.
- Files: `crates/ui-egui/src/app/files.rs` (suggested extension), `apps/photocraft/src/services.rs`
  (`SAVE_FILTERS` order). Both `// fork:`.
- On sync: keep `pcraft` as the fallback extension and Photo first in `SAVE_FILTERS`; upstream UI
  tests that expect a `.psd` suggestion will differ.
- 2026-12-07: the type is labelled "Imagine (*.pcraft)" in the Save As and Open lists (was
  "Photo"), so it's clear it is the `.pcraft` work file. `services/tests.rs` expects that label
  first in `SAVE_FILTERS`.

### Image Trace panel (since 2026-12-06)
- What: Window › Image Trace, a dockable panel (tab 6 of the Character group) with the same fields
  as Layer › Image Trace… (preset, mode, only the fields the mode uses), Trace (runs `image.trace`
  on the active layer), Preview… (opens the dialog with live preview from these settings) and Reset.
  Its settings are saved as soon as they change, so they survive a restart (2026-12-06 audit).
  Trace and Preview… are off, with the reason on hover, when the command is (layer can't be
  traced, empty, or a job runs on the document) (2026-12-12 review).
- Why: Magnus asked where the Image Trace panel was (Vector/Illustrator have one).
- Files: `crates/ui-egui/src/panels/hr_trace_panel.rs` (new); `// fork:` lines in `panels.rs`,
  `panels/dock.rs` (body), `dock.rs` (Character tabs), `panels/panel_docking.rs` (PANELS, icon),
  `menu_catalog.rs` (Window row).
- On sync: reuses `filter_dialog::{fields_for, body, params_of, remember, open}`; follow their
  renames.
- Area: [docs/fork/image-trace.md](docs/fork/image-trace.md)

### Image Trace in the background (since 2026-12-12)
- What: Layer › Image Trace and the panel's Trace run as a background job: progress window with
  the stage and Cancel (Esc), the app keeps drawing, Cancel leaves the document unchanged. AI
  Clean-Up reports progress per tile and stops on Cancel.
- Why: 2026-12-12 feature review (#2): a big photo or AI Clean-Up froze the app with no progress
  and no way out. Magnus: "Fiks opp alt".
- Files: `crates/engine/src/cmd/hr_trace_cmds.rs` (`image_trace` → `jobs::run` with
  `trace_layer`/`put_trace`); `crates/ml/src/upscale.rs` + `lib.rs` (`upscale` takes a `tick`);
  one `// fork(image-trace)` condition in `crates/ml/src/native.rs` (`noted` doesn't report a
  cancel as a failure).
- On sync: uses upstream's `jobs::run`, `JobCtx::{progress, check, cancelled}`; follow renames.
- Area: [docs/fork/image-trace.md](docs/fork/image-trace.md)

### Image Trace traces what you see (since 2026-12-12)
- What: Image Trace traces the layer as the canvas shows it: live effects (stroke, shadow, glow…),
  live filters, masks and fill opacity included, at full opacity and Normal blending.
- Why: 2026-12-12 feature review (Q13): before, it traced only the layer's own pixels; Magnus
  approved "trace what you see".
- Files: `crates/engine/src/cmd/hr_trace_cmds.rs` (`trace_layer`); upstream
  `crates/engine/src/cmd/rasterize_style_cmds.rs`: the "render this layer alone" part of
  `bake_one` moved into `pub fn render_alone` (tagged `fork(image-trace)`), used by both.
- On sync: if upstream changes `bake_one`'s render, take theirs and move it into `render_alone`
  again (or call theirs from `trace_layer`).
- Area: [docs/fork/image-trace.md](docs/fork/image-trace.md)

### Paint on a new layer above (since 2026-12-06)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: painting a Smart Object, type layer or fill layer no longer asks "must be rasterized".
  Brush, Pencil, Mixer Brush, Clone/Pattern Stamp, Healing, Spot Healing, Remove, Blur, Sharpen,
  Smudge, Paint Bucket and classic Gradient add an empty pixel layer right above
  (`layer.new.layer`), select it and paint there in the same press; the sampling tools switch to
  sampling the layers below. Tools that only change existing pixels (Eraser, Dodge, Burn, Sponge,
  Color Replacement, History Brushes, Magic Eraser, Red Eye) still ask to rasterize.
- Why: Magnus asked for a new empty layer instead of the rasterize message.
- Files: `press_new_layer` in `crates/ui-egui/src/tools/hr_vector_paint.rs`; `// fork:` call in
  `canvas/tool_input.rs` (`ToolEvent::Down`, after `hr_vector_paint::press`).
- On sync: upstream's tests in `dialogs/rasterize_prompt/tests.rs` and
  `tools/remove_type_layer_tests.rs` that expect the prompt for these tools on Smart Object, type
  and fill layers now see a new layer instead; adapt them if upstream changes the prompt.

### Live Symmetry and Offset Path (since 2026-12-06)
- Area: [docs/fork/vector-effects.md](docs/fork/vector-effects.md)
- What: a Vector layer can carry live vector effects, set in Properties › Vector Effects (for the
  Vector layer or any shape in it). Symmetry: Vertical, Horizontal, Both, or Radial with 2–32
  copies and optional mirroring; centre and angle; Weld (each shape and its mirror images become
  one shape) and Clip (cut at the axis first). On the canvas, with Move / Direct Selection /
  Path Selection, the axis shows with a centre handle (drag; snaps to the canvas middle) and a
  turn handle (drag; Shift 15° steps); a Pen path being drawn shows mirrored. Offset Path:
  Outside / Inside, distance, round / miter / bevel joins, miter limit; runs before Symmetry.
  Each effect has an on/off checkbox and Remove; Expand turns the result into plain shapes.
- How: settings in the Vector layer's XMP (`hrphoto:vectorFx`). After every edit and when a
  document opens, `hr_vector_fx::refresh` writes the result as real shape layers right above each
  drawn shape (marked `hrphoto:fxOf`), and draws the drawn shape at Fill 0.0001 % (`HIDDEN`) so
  only the result shows; a click on a result picks the drawn shape. So PSD, SVG and `.pcraft`
  export real vectors. Skipped while nothing changed (`hrphoto:fxKey`). Open (stroke-only) paths
  are mirrored but not offset, welded or clipped. No per-effect mask (the Effects list's masks
  are for pixel effects).
- Why: Magnus approved the Symmetry spec and asked for Offset Path in/out (phase 4).
- Files: engine `crates/engine/src/cmd/hr_vector_fx.rs` (+ `hr_vector_fx_tests.rs`), registered
  in `cmd.rs`; `// fork:` lines in `session/execute.rs` (`edit_with`), `session/documents.rs`
  (`add_document`), `pick_cmds.rs` (`top_group`); `hr_vector_tools_cmds.rs` (`path_data`,
  `to_photo_like` pub(super)). UI `crates/ui-egui/src/panels/hr_vector_fx_ui.rs`; `// fork:`
  lines in `panels.rs`, `panels/layer_props_ui.rs`, `tools/vector_ui/overlay.rs`,
  `canvas/tool_input.rs` (`fork_tool_event`).
- Fill: a source's own Fill opacity goes to its results and comes back when the effect is removed
  (remembered as `hrphoto:fxFill` on the results); a Fill changed by hand regenerates them.
- Layers panel (2026-12-06): the generated shapes are not listed; only the shapes drawn by hand
  show (`// fork:` filter in `panels/layers.rs`).
- On sync: nothing upstream knows about it; generated shapes are ordinary shape layers.
- Effects list (2026-12-07, Magnus: they must sit in the Effects list like Gaussian Blur):
  Symmetry and Offset Path are now stages of the Vector layer's Effects list (stage commands
  `vector.fx.symmetry` / `vector.fx.offsetPath`, also the commands that add one; settings in the
  stage params). Eye, delete, duplicate, drag to reorder and the effect mask work as for other
  effects; several of each are allowed and they run bottom to top (before pixel effects). Click
  shows the settings in Properties, double-click in the settings window; the Symmetry axis
  handles show while its settings are open (or with Move / Direct / Path Selection). An effect
  mask hides the effect where black: generated shapes get the masks (multiplied) and a generated
  "(Original)" copy of each drawn shape shows with the inverse. The pixel stack skips vector
  stages (`photocraft_doc::is_vector_stage`, `Layer::live_active`, `smart_cmds` `render_in`,
  `fx_layer_cmds` `pixel_stages` in `refresh_live`/`stale_live`/`refresh_live_layer_in`), and
  vector export ignores them (`io/hr_vector_export.rs`). Old files' `hrphoto:vectorFx` XMP moves
  into the list on open (`hr_vector_fx::migrate`). `vector.effects` stays for scripts (edits the
  first stage of each kind). Added from the fx menu (Vector section, only on Vector layers) and a
  new Layers footer button between fx and the mask button (icon `vector-shape`, vector effects
  only). The old Properties "Vector Effects" section is gone. Files: `crates/doc/src/lib.rs`,
  engine `cmd/hr_vector_fx.rs` (+ tests), `smart_cmds/rendering.rs`, `fx_layer_cmds.rs`; UI
  `panels/hr_vector_fx_ui.rs`, `panels/hr_fx_props.rs`, `panels/layers.rs`,
  `dialogs/layer_style.rs`, `panels/layer_props_ui.rs`. PSD: a stack of only vector effects is
  written as the plain group (results as shapes) with Photo's own copy kept; mixed with pixel
  effects the group is baked to pixels, as for other filters Photoshop lacks.

### Select behind and isolation mode (since 2026-12-06)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- What: with the Move tool, Ctrl-click (Cmd on macOS) selects the next object below the selected
  one at that point, cycling, as Illustrator does. A double-click on a group isolates it: picks
  and marquees reach only inside it, everything outside its bounds dims, the options bar shows
  "Isolation: name" with Exit Isolation; Esc or a double-click on nothing leaves.
- Why: Magnus's improvement phase 4 (Illustrator habits).
- Files: engine `pick_cmds.rs` (`pick_targets`, `behind` param, `set_isolation`/`isolated`,
  marquee filter; test in `hr_vector_tools_tests.rs`); UI `tools/hr_move_select.rs`
  (`double_click`, `mod isolation`), `// fork:` lines in `canvas/tool_input.rs` (behind on the
  pick), `tools/vector_ui/overlay.rs`, `panels/options_bar.rs` (Move), `input/shortcuts.rs` (Esc).
- On sync: upstream's double-click-into-group behaviour is replaced by isolation for groups.

### Illustrator-style vector tools (since 2026-12-06)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: new tools on the Vector toolbar: Vector Pencil (smooth shapes from a freehand drag,
  Fidelity, continues the selected open path from its end, closes near the start or with Alt),
  Smooth (refits the part of the selected shapes it is dragged over), Knife (cuts filled shapes
  apart, Alt straight), Vector Eraser (round brush that erases area from shapes and parts of
  stroked paths), Rotate, Reflect, Scale and Shear (click sets the reference point, drag
  transforms with outline preview, Shift snaps/uniform, Alt copies; options bar has exact values
  with Apply / Copy). Tool keys are the same in Pixel and Vector mode (Photoshop's); Vector mode
  had Illustrator's letters for a day; first the clashing ones, then all were removed on
  2026-12-06 (Magnus: no different keys per mode; he will review all shortcuts later).
- Why: Magnus's improvement phase 4: vector tools must work like Illustrator (15 years of muscle
  memory).
- Files: engine `crates/engine/src/cmd/hr_vector_tools_cmds.rs` (+ `hr_vector_tools_tests.rs`;
  `vector.pencil`, `vector.smoothAlong`, `vector.knife`, `vector.erase`, `vector.transformTool`),
  registered in `cmd.rs`; `kurbo` added to `crates/engine/Cargo.toml`; tool ids in
  `shell_commands.rs`. UI `crates/ui-egui/src/tools/hr_vector_tools.rs`,
  `// fork:` lines in `state/tool.rs`, `state/tool_options.rs`,
  `icons.rs`, `icon_data.rs`, `icon_optical.rs` (regenerated), `tools.rs`, `lib.rs`,
  `canvas/tool_input.rs`, `canvas/tool_cursor/hr_icon.rs`,
  `tools/vector_ui/overlay.rs`, `tools/vector_ui.rs` and `shapes.rs` (fill/stroke params
  pub(crate)), `tools/tool_reset.rs`, `panels/options_bar.rs`, `panels/hr_vector_toolbar.rs`.
  Icons `assets/icons/{vector-pencil,smooth-tool,knife,vector-eraser,reflect,shear}.svg` (own
  drawings, in ATTRIBUTION.md).
- On sync: if upstream adds tools to `Tool`, keep ours in `Tool::ALL` and bump its length.

### Shapes follow point edits live (since 2026-12-09)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: while a shape's geometry is dragged (Direct Selection anchors, handles, segments, the
  Curvature/Convert Point drags, anchors on other selected shapes, Live Corners widgets, the Free
  Transform Path box), the canvas shows the shape itself changing: fill, stroke and the Vector
  layer's vector effects. The old shape stays as a thin, fainter accent outline (Illustrator-like).
  Release commits as before (one History step). Vector masks of other layers follow the same way.
  Locked layers don't preview. A selected mask's overlay (hidden part tinted, Show Overlay on)
  stays on during the drag: the preview copy gets `hr_vector_mask_view::Ghost` applied too
  (2026-12-09 fix: Magnus saw the view jump from overlay to plain masked while editing anchors,
  because this preview came first in `display_doc` and skipped the overlay).
- Why: Magnus (2026-12-08): only an outline moved and the shape rebuilt on release; he wanted the
  shape to follow, with an outline of the old one left behind. He chose: all geometry edits live,
  vector effects live, pixel effects update on release.
- How: display-only document copy (like the other canvas previews), cached per document,
  revision and dragged paths: the layers' paths replaced, `refresh_shape`, then
  `hr_vector_fx::refresh`; pixel effect stages are not re-run (layer styles the compositor draws
  itself do follow).
- Files: `crates/ui-egui/src/tools/hr_live_shape.rs` (new); `// fork:` lines in
  `canvas/display.rs` (first preview checked), `lib.rs`, `tools.rs`, `tools/direct_select.rs`
  (`Edit::preview` pub(crate), ghost in `draw_overlay`), `tools/hr_live_corners.rs`
  (`live_preview`, ghost), `tools/transform_tool.rs` + `transform_tool/draw.rs` (`hr_live_path`,
  ghost).
- On sync: if upstream reorders `canvas::display::display_doc` or changes `Drag::Edit`, keep our
  check first and adapt the field names.

### Vector Brush tool removed (2026-12-09)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: the Vector Brush tool (added 2026-12-07) is gone: tool, toolbar slot, options, icon,
  engine commands `vector.brush` / `vector.brushEdit`. Strokes it drew (shape layers with
  `hrphoto:vectorBrush` in their XMP) are removed quietly when a document opens, with any Vector
  layer they leave empty; no message, no undo step; the file on disk changes only on save. A saved
  "VectorBrush" tool choice loads as the Vector Pencil (`serde(alias)` in `state/tool.rs`).
- Why: Magnus (2026-12-08): the Vector Pencil does the job well, so the brush can go; he chose
  quiet removal of old strokes.
- Files: engine `crates/engine/src/hr_retired_brush.rs` (`drop_strokes`), called first in
  `Session::add_document` (`session/documents.rs`), registered in `lib.rs`.
- On sync: nothing upstream touches; keep the `add_document` line.

### Select and Mask on effect masks (since 2026-12-06)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: an effect's own mask has "Select and Mask…" in its right-click menu. The workspace opens
  on that mask (its pixels are the starting selection) and OK writes the refined edge back into
  it, one undo step. `select.refineEdge` gained output `"effectMask"` and `"target":"effectMask"`;
  with an effect mask targeted and no selection, effectMask is the default output.
- Why: Magnus's improvement phase 3 (effects gaps): effect masks should be as good as layer masks.
- Files: `// fork:` lines in `crates/engine/src/cmd/smartselect_cmds.rs` (`refine_edge`,
  `has_selection_or_mask`, params doc); `write_stage_mask` in `fx_layer_cmds.rs`; test in
  `fx_layer_cmds/hr_stage_mask_tests.rs`; `effect_stage` and the "Effect Mask" output in
  `crates/ui-egui/src/dialogs/select_mask_ui.rs`; the menu item in `panels/smart_ui.rs`
  (`stage_mask_menu`).
- On sync: if upstream changes `refine_edge`'s output list or the workspace's OUTPUTS, keep
  `effectMask` last.

### Vector mask menu (since 2026-12-06)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: right-clicking a vector-mask thumbnail in the Layers panel opens a mask menu like the
  layer mask's: Disable/Enable Vector Mask, Delete Vector Mask, Invert Vector Mask, Rasterize
  Vector Mask, and Add/Subtract/Intersect Mask with Selection. (Select and Mask… and Mask
  Options… refine pixels, so they are only on the layer-mask menu.) It used to open the full
  layer menu.
- Why: Magnus asked: vector masks should get the same kind of menu as layer masks.
- Files: `show_vector_mask` in `crates/ui-egui/src/panels/layer_menu_ui.rs`; three `// fork:`
  lines in `row_context_menu` in `panels/layer_row.rs`.
- On sync: if upstream gives the vector mask its own thumbnail menu, drop ours.

### Live Lens Blur depth (since 2026-12-06)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: Lens Blur stays a live effect when its depth comes from an alpha channel or the layer
  mask (it used to refuse to be live). The depth is read from the document at render time and the
  effect re-renders when that channel or mask changes.
- Why: Magnus's improvement phase 3 (effects gaps): no destructive Lens Blur needed for depth.
- Files: `crates/engine/src/cmd/hr_live_depth.rs` (new: thread-local depth during a live render,
  `depth_for`, `scope`, `fill`, `stack_key`); `// fork:` lines in `cmd.rs` (module),
  `filters.rs` (`apply_filter_to_surface_in`, the old refusal removed), `smart_cmds/rendering.rs`
  (`render_in`) and `fx_layer_cmds.rs` (live cache keys mix in the depth).
- On sync: if upstream makes Lens Blur depth live itself, drop `hr_live_depth.rs` and these lines.

### RAW Develop, Lens Correction, Wide Angle, Liquify, plug-ins and Image › Adjustments as live Effects (since 2026-12-07)
- What: RAW Develop Filter (Camera Raw), Lens Correction, Adaptive Wide Angle, Liquify and
  plug-in filters on a pixel, type, shape, fill or group layer are no longer destructive: they go
  into the layer's Effects list like every other filter (own effect mask, eye, order, a selection
  becomes the mask). Double-click reopens their own full window (RAW Develop, Liquify, Filter
  Gallery) with the stored settings, previewed on the pixels below that effect; a new one previews
  on what the layer shows now. Smart objects keep their own list as before. Params
  `"destructive": true` still edit the pixels. Puppet Warp and Perspective Warp are transforms and
  stay as they were. A layer mask cuts the pixels before the effects, so a live Liquify warps the
  masked image (the mask thumbnail itself stays as painted).
- Image › Adjustments (same feature, Magnus 2026-12-07: nothing destructive): every adjustment in
  the menu (Levels, Curves, Hue/Saturation…, Shadows/Highlights), Desaturate (a Hue/Saturation
  effect) and Auto Tone / Auto Contrast / Auto Color (the Levels they find, measured on what the
  layer shows) are live Effects on those layers too. A targeted layer mask, alpha channel, Quick
  Mask or colour-channel set is still edited directly, and `"destructive": true` edits the pixels.
  Replace Color, Match Color and HDR Toning stay pixel edits. In unit tests adjustments stay pixel
  edits unless the test calls `fx_layer_cmds::live_adjustments_for_test()` (upstream's tests check
  pixels). Files: `adjust_cmds.rs` (`adjust_as_smart_filter`, `has_adjustable`), `cmd.rs`
  (Desaturate), `edit_cmds.rs` (`auto_adjust`), `fx_layer_cmds.rs` (`adjustments_go_live`).
- Why: Magnus (2026-12-07): Camera Raw Filter landed destructively on a pixel layer; he wants no
  destructive filters (project memory `live-effects-plan`).
- Files: `crates/engine/src/cmd/fx_layer_cmds.rs` (`add_live_filter`, `goes_live`,
  `live_params`); `// fork:` lines in `lens_cmds.rs` (`run_filter`, `filterable`),
  `distort_cmds.rs` (`run_on_layer`), `plugin_cmds.rs` (`run`); upstream unit tests of those three
  call `upstream_filters_for_test()`; `tests/multi_channel_editing.rs` geometric colour-set test
  passes `"destructive": true`. UI: `dialogs/distort_ui.rs` (`active_shown_pixels`),
  `camera_raw_ui/open.rs`, `gallery_ui.rs`, `liquify_ui.rs` (`open_smart_filter` reads
  `Layer::filter_stack`).
- On sync: if upstream changes these commands' pixel-layer path, keep the live branch before it.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Join in the anchor right-click menu (since 2026-12-07)
- Area: [docs/fork/vector-tools.md](docs/fork/vector-tools.md)
- What: the path right-click menu has Join and Cut Path at Selected Anchor Points right after Make
  Corner (greyed when they can't run). Join is enabled with two selected end points of open paths
  (same place: they merge, else a straight segment joins them) or a whole open path (it closes),
  as in Vector. The two end points may be on two different vector shapes: ⇧-click with Direct
  Selection now adds an anchor of another shape (a marquee already could), and Join moves the
  lower shape's path into the upper one and deletes the lower shape (and its Vector layer if left
  empty), as one History step.
- Why: Magnus asked to select two points and get Join from the right-click menu.
- Files: `canvas/canvas_tool_menu.rs` (`PEN_MENU` rows, `entry_enabled`, `choose_pen`) and its
  test; `tools/hr_anchor_edit.rs` (`is_end`, `cross_join`, `join_across`, stricter
  `join_enabled`); `tools/direct_select.rs` (`press`, ⇧-click across shapes, `// fork:`); engine
  `path_edit_cmds/hr_join.rs` (`path.join` takes `append`, a path added before joining).
- On sync: if upstream changes `PEN_MENU` or Direct Selection's ⇧-click, keep these rows and the
  `// fork:` block in `press`.

### Mask Expand (since 2026-12-07)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: Properties › Vector Mask, Layer Mask and Effect Mask have an Expand slider under Density
  and Feather (-100 to +100 px). Positive grows the mask's shape, negative shrinks it, with a
  round edge, before the feather. Live and non-destructive: the path and mask pixels stay as
  they are. Saved in Photo files; PSD has no such setting, so a PSD export leaves it out.
- Why: Magnus asked for an Expand slider next to Feather and Density.
- Files: `crates/doc` (`expand` on `VectorMask`, serde default, and `LayerMask`; every literal
  got `expand: 0.0`), `crates/format` (`MaskM.expand`, convert), `crates/compose/src/masks.rs`
  and `masks/hr_expand.rs` (distance-transform grow/shrink inside `build_mask`; `has_feather`
  also routes an Expand through the combined mask), cache keys in `compose/fx_cache.rs`,
  `compose/uniform.rs`, `gpu/src/fx.rs`, reach in `compose/extents.rs` and engine
  `layer_multi_cmds/damage.rs`; commands `layer.layerMask.edit`, `layer.vectorMask.edit`,
  `layer.liveEffects.stageMask` (options) take `expand` (`layer_mask_props_cmds::expand_param`);
  Apply/Rasterize mask bake it (`layer_menu_cmds.rs`, `vector_mask.rs`); UI
  `panels/mask_props_ui.rs` (third slider row).
- On sync: a new `LayerMask`/`VectorMask` literal upstream fails to compile until it gets
  `expand: 0.0`. If upstream changes `build_mask`, keep the two `hr_expand::expand` calls just
  before each `gaussian`.

### Vector mask overlay on adjustment layers and groups (since 2026-12-07)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: the tint over the part a vector mask hides (while a path tool edits it) now also shows on
  adjustment layers (Curves, Levels…), groups and Vector layers, and on clipped adjustment
  layers. Those layers have no pixels of their own, so the whole canvas (artboard) outside the
  mask is tinted with the chosen colour and strength, as on a pixel layer. Display only.
  2026-12-17: After Effects-style Adjustment Layers too (`covers_canvas` takes the layer): the
  tinted copy drawn under one showed its effects unmasked over the whole picture, so the mask
  looked broken and no tint showed. A pixel mask on one shows the rubylith, as on adjustment layers.
- Why: Magnus saw no tint on a Curves layer; it should work as on a pixel layer.
- Files: `crates/ui-egui/src/tools/hr_vector_mask_view.rs` (`covers_canvas`, the tint layer in
  `Ghost::build`: a solid fill above the layer with the inverted vector mask).
- On sync: nothing upstream; the file is ours.

### Locked layers stay locked (since 2026-12-07)
- Area: [docs/fork/locks.md](docs/fork/locks.md)
- What: a layer locked with the padlock (Lock All), or inside a locked group, can no longer be
  moved, transformed, painted, edited, deleted or given new effects, by any tool or command,
  ours or upstream's. The step is taken back and the status bar says "Could not complete your
  request because the layer "X" is locked." Renaming, show/hide, the lock buttons, label colour
  and reordering in the Layers panel stay allowed, and so does Convert to Smart Object (the locked
  layer goes inside unchanged, as upstream's tests expect). Document-wide commands (Image Size, Crop,
  mode, Flatten Image, Undo/history, open/save, actions, layer comps) are not checked. Canvas
  clicks and marquees already skipped locked layers (upstream `pick_cmds`).
- Why: Magnus could delete, move and edit locked layers: many of our tools (Illustrator-style
  Move, Direct Selection, anchors, live Effects, Align, Pathfinder, Shape Builder…) never
  checked locks. One central guard instead of a check in every command.
- Files: `crates/engine/src/hr_lock_guard.rs` (compare every fully locked layer before/after a
  command, cached renders ignored), `jobs.rs` (`dispatch` calls `hr_lock_violation`, which rolls
  the step back), `lib.rs` (module), `crates/ui-egui/src/app.rs` (status bar message).
- On sync: keep the `hr_lock_violation` call just before `let out = match (r, pending)` in
  `Session::dispatch`. A new `Layer` field that changes what a layer draws should be compared in
  `hr_lock_guard::same`.
- 2026-12-10 rework (Magnus, grill in thread "Rethink layer locks and locked background"):
  - New documents and new artboards: the Solid Color "Background" fill layer comes fully locked
    (`hr_model::locked_background`, used by `transparent_boards` and `file.new`). Opened JPG/PNG
    keep a paintable bottom layer.
  - The row padlock is one full lock; partial locks only in Lock Layers…. ⌥-click the padlock =
    Lock Others (`layer.lockOthers`); Layer › Unlock All Layers (`layer.unlockAll`); both in
    `crates/engine/src/cmd/hr_lock_cmds.rs`, registered in `hr_registry.rs`, no shortcuts.
  - Guard also checks Lock Image Pixels (content) and Lock Position (content moved, same size) on
    every layer kind, the non-destructive transform (`hr_xform`), and background jobs (filters):
    `apply_job` in `jobs.rs` runs `hr_lock_violation` too. Deleting the unlocked group/artboard
    around a locked layer is allowed (Illustrator).
  - Mixed selection: a refused command drops the locked layers from the selection and runs again
    on the rest (`hr_lock_guard::narrow_selection`, called in `dispatch`). Select All Layers skips
    locked layers (`selection.rs`).
  - Clicks go through fully locked layers for the vector pick too (`vector_ui::pick_shape_at`).
  - Messages: "Layer "X" is locked." as a toast with Unlock and OK (`hr_lock_toast.rs`; shared
    toast card `widgets/hr_toast.rs`, also used by the Updates toasts). Upstream's "… because the
    layer is locked." alert dialogs are still opened (automation and tests see them) and turned
    into the toast by `dialogs::show` (`hr_lock_toast::adopt`).
  - Painting (brush-like tools, Paint Bucket, classic Gradient) on the locked Background makes a
    new empty layer above it and paints there (`hr_lock_toast::paint_above_locked_background`,
    called first in `canvas/tool_input.rs::press_refused`).
  - On sync: keep the `narrow_selection` retry in `dispatch`, the `hr_lock_violation` call in
    `apply_job`, the `adopt` line in `dialogs::show`, and the `locks_at(..).all` skip in
    `select_all_layers` and `pick_shape_at`.
- 2026-12-19 (tests): the Background Eraser erases a Lock Transparent Pixels layer again, as
  upstream's #11905 tests expect (`TRANSPARENCY_FREE` in `hr_lock_guard.rs`), and Lock Position on
  a Smart Object compares its placement, not what its smart filters show, so Liquify, Puppet Warp
  and Perspective Warp as smart filters work on it as upstream intends (`moved`). On sync: keep both.
- 2026-12-12 review: toasts shown at once stack instead of covering each other
  (`widgets/hr_toast.rs`); the locked toast stays while the pointer is on it and always names the
  layer ("Layer "X" is locked", also for upstream's alerts).
- 2026-12-12 (Magnus approved the review: "Fiks opp alt"): locked layers are refused at the press,
  not rolled back after. `crates/ui-egui/src/hr_lock_press.rs` (new) holds one rule,
  `locked_target`, for: painting tools on Lock All or Lock Image Pixels (not the locked Background
  of a new document, which paints on a new layer above), the Move tool over selected layers that
  are all locked in place, Direct/Path Selection on the active locked shape's path, and the Vector
  tools Smooth, Knife, Vector Eraser, Rotate, Reflect, Scale, Shear when every selected layer is
  locked. The pointer shows the no-entry sign there (`canvas.rs`, before the transform cursors),
  and the press is refused with the locked toast (`canvas/tool_input.rs`, before
  `fork_tool_event`; drag and release swallowed via `PhotocraftApp::hr_lock_refused`). Upstream's
  own press refusals (Move `move_lock`, Lock All painting `brush_refusal`, one-layer Free
  Transform) stay and already end in the same toast. Free Transform with several layers drops
  locked ones from a mixed selection and refuses when all are locked
  (`hr_lock_press::before_transform` in `transform_tool/begin.rs`).
  On sync: keep the `hr_lock_press::press` block in `tool_event_with_view` and the cursor arm in
  `draw_canvas_tool_cursor`.
- 2026-12-12 (J9 tests): Lock Image Pixels leaves a Smart Object's effect (filter) mask editable,
  like the layer mask: `content_same` ignores `filter_mask` (Edit › Stroke on the targeted effect
  mask of a pixel-locked Smart Object was rolled back).
- 2026-12-12 (J9 tests): `hr_lock_guard`'s last refusal and `hr_lock_toast`'s toast are
  `thread_local` instead of process-wide statics. In the app nothing changes (commands and frames
  run on the UI thread); parallel UI tests no longer show another test's toast (its extra "OK"
  broke unrelated dialogs' tests).
- 2026-12-12: the guard also keeps Lock Transparent Pixels on pixel layers
  (`hr_lock_guard::transparency_kept`: alpha must not change, a move or transform is allowed), so
  our own tools can't paint outside the pixels of such a layer either.

### Save prompt at the pointer (since 2026-12-06)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: closing an unsaved document with the × on its tab, or a middle click on the tab, opens the
  "save changes?" prompt right under the mouse pointer (kept on screen). Ctrl+W, the menus and
  quitting keep it centred.
- Why: Magnus asked; the answer buttons are then next to where he clicked.
- Files: `canvas/tabs.rs` (`close_at_pointer`, used by both tab strips), `canvas/tabs/hr_new_tab.rs`,
  `dialogs/discard_ui.rs` (`Prompt::at`, the modal's area), `lib.rs` (`discard_at`), `app.rs`; all
  marked `// fork:` in `crates/ui-egui/src`.
- On sync: if upstream changes how tabs close or how the prompt is drawn, keep `close_at_pointer`
  and the `at` branch around `egui::Modal`.

### Save prompt as a menu (since 2026-12-07)
- Area: [docs/fork/menus-prompts.md](docs/fork/menus-prompts.md)
- What: the "Unsaved changes" prompt (Yes / No / Cancel with "(Y)es" letters and an Apply to All
  box) is now a small menu: the file's thumbnail and "Save “name”?" on top ("2 of 3 unsaved" when
  several files are asked about), then rows Save (lit) / Save All (N) / Don't Save / Cancel, each
  with its key on the right (Enter or S, A, D, Esc; Y, N and C still work, ⌘D on macOS). Opened
  from a tab's × or the window's ×, it hangs under the pointer with a notch pointing at it and
  nothing behind it dims; otherwise it is centred over a light dim. Revert shows Revert (red, R)
  and Cancel. Same rows on every platform. Save All replaces Apply to All (Don't Save All stays for
  control clients as `dontSaveAll`).
- Why: Magnus found the old box ugly and picked version "A · Menu" (with the notch) from the
  prototype https://claude.ai/artifact/UrhREPUADrrjwghRFvKNyp.
- Files: `dialogs/hr_menu_prompt.rs` (the shared menu-prompt look: frame, header, rows, key
  chips, notch; also used by Convert to Smart Object's prompt), `dialogs/discard_ui/hr_popover.rs` (rows and keys), `dialogs/discard_ui.rs` (`show`
  calls it; `Prompt::total` replaces `apply_all`; the old `button_labels` mnemonics are gone),
  `dialogs/discard_ui/tests.rs` (row tests replace the Yes/No/mnemonic ones), `panels/titlebar.rs`
  (the window × sets `discard_at`), `icon_data.rs` + `assets/icons/save.svg`, `save-all.svg`
  (Hugeicons floppy-disk and save-all, MIT).
- On sync: if upstream changes the prompt's buttons or keys, keep `hr_popover` and fold their
  behaviour into its rows; upstream's mnemonic tests for this prompt stay dropped.

### Start on a layer (since 2026-12-07)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- What: a new or opened document starts with the top layer inside its artboard active, not the
  artboard itself.
- Why: Magnus could not paint or draw on a new document before picking a layer.
- Files: `crates/engine/src/doc_state.rs` (`DocState::new`, marked `// fork:`).
- On sync: if upstream changes how the first active layer is chosen, keep the artboard step-in.

### Double-click folds effects (since 2026-12-07)
- What: double-clicking an Adjustment Layer (effect layer) row folds or unfolds its list of
  effects; double-clicking the "Effects" row under any layer folds that list. The name still
  renames, mask thumbnails still open their settings.
- Why: Magnus asked, to tidy the Layers panel quickly.
- Files: `panels/layer_row.rs` (`handle_row_double_click`), `panels/smart_ui.rs` (`filter_rows`),
  marked `// fork:`.
- On sync: keep the branches if upstream changes the row double-click handling.
- Changed 2026-12-17: a double-click on "Effects" now folds only the effect rows under it; the
  "Effects" row stays (see Effect rows in Layers).
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Effect locks (since 2026-12-17)
- What: in the Finder layout the "Effects" row and every live effect have a lock in the layers'
  lock column. A locked effect can't change kind, settings, blending or place in the list, and
  can't be deleted; showing or hiding it stays allowed (as with a locked layer). The "Effects"
  row's lock locks or unlocks the whole list (filled = all locked, outline = some). Engine
  command `layer.effects.setLocked {layer?, index?, locked?}` (undoable); the lock is the private
  params key `__hrLocked` (stripped before the filter runs; no format change). Enforced by the
  lock guard after every command.
- Why: Magnus 2026-12-17: effect rows get locks like the other rows, each its own real lock.
- Files: engine `cmd/smart_cmds/hr_fx_lock.rs` (new: command, `violation`, test),
  `cmd/smart_cmds.rs` (module line), `cmd/hr_registry.rs`, `hr_lock_guard.rs` (calls the
  effect check at the end of `violation`); ui `panels/hr_fx_columns.rs` (`lock`),
  `panels/smart_ui.rs` (lock slot), `panels/layer_row_ui.rs` (`paint_filled_lock` `pub(crate)`).
- On sync: nothing upstream has this; keep the `__hr` key convention (`run_params`).

### Effect rows line up (since 2026-12-17)
- What: in the Finder layout an Effects list reads like a group inside its layer. The "Effects"
  row sits one level in with its own fold arrow (a click folds the effects under it; the
  double-click still works); its effects stand right under it, a thin line under its arrow. Every nesting line runs right under
  the arrow it belongs to (layer rows too: they were off by the clip column), and effect rows
  draw no eye divider. Effect rows keep their own height; masks stand in the thumbnail column of
  their level, names where a layer's name starts. The eye is a small circle in the layers' eye
  column (filled on, outlined off). The plus and each effect's Blending Options button (pink,
  `hr_tokens::kind::EFFECT`) stand in the kind column under PIX/GRP. Layer rows no longer show
  the Effects rings.
- Why: Magnus 2026-12-17 (grill, prototype, then two rounds of feedback on the build): lines
  that didn't belong to an arrow, effects not lining up.
- Files: ui `panels/hr_fx_columns.rs` (new: levels, lines, fold arrow, circle, right columns),
  `panels/smart_ui.rs` (`filter_rows`, `fork_stage_mask_thumb`, `fork_add_effect_plus`),
  `panels/hr_layers_finder.rs` (`nest_line_x`), `panels/layer_row.rs` (`finder_slot` lines,
  `edge_to_edge_geometry` `pub(crate)`), `panels/layer_row_ui.rs` (no rings in Finder, `LOCK_W`
  `pub(crate)`), `hr_tokens.rs` (`EFFECT`), `panels.rs` (module line).
- On sync: if upstream changes `filter_rows`' eye, mask or button placement, keep the `fc`
  branches (Finder only; the Pro theme keeps upstream's layout). The Photoshop-style
  `effect_rows` list (older files) is unchanged.

### Effect rows in Layers (since 2026-12-17)
- What: double-click on a layer's "Effects" row folds only the effect rows under it (Drop
  Shadow…); the "Effects" row stays, shows the count ("Effects (2)"), and a second double-click
  brings them back. The layer's own arrow shows and hides the "Effects" row: on a group the one
  arrow opens and closes its contents and its Effects row together, so every layer with effects
  has one arrow (groups had none for their effects, and a folded group list could not be opened
  again).
- Why: Magnus 2026-12-17 (grill): the double-click closed the whole list and on groups nothing
  opened it again.
- Files: engine `doc_state.rs` (`fx_rows_folded`, view state), `cmd/fx_view_cmds.rs`
  (`layer.setEffectsExpanded` param `rows`); ui `panels/smart_ui.rs` (`filter_rows`),
  `panels/layer_drag.rs` (`effect_rows`), `panels/layers.rs` (group closed hides its Effects row),
  `panels/hr_layers_finder.rs` (`group_closed`, new effect opens a closed group),
  `panels/layer_tree_ui.rs` (`disclosure`: the group's arrow sets its Effects row too).
- Selecting several (same day): Ctrl-click adds or removes an effect row, Shift-click takes the
  range from the last clicked one (one layer's list). The eye, Delete (key, footer bin), dragging
  (reorder or onto another layer, ⌥ copies) act on all selected, as one Undo step (`coalesce`).
  **Ctrl+D** duplicates the selected effects (each copy right above its original, the copies
  selected) while an effect row was the last thing clicked; after a click elsewhere Ctrl+D is
  Deselect again. Files: `panels/hr_fx_select.rs` (new: the set, Ctrl+D arming, multi-row
  commands), `panels/smart_ui.rs` (`filter_rows` clicks/eye, `reorder_drop`, `cross_drop`,
  `drop_on_row` take the doc, `keys` Ctrl+D, `multi_trash`, `run_all`), `panels/layer_row.rs`
  (passes the doc), `panels/layers.rs` (footer bin), `input/hr_layers_delete.rs`.
- On sync: keep the branches if upstream changes `smart_ui.rs`'s selection, drops or `keys`.
- Right-click menus (same day): on an effect row (acting on every selected effect): Effect
  Settings…, Blending Options…, Duplicate (Ctrl+D), Delete, Hide/Show, Copy Effect(s), Paste
  Effects, Move Up/Down, Edit Effect Mask, Clear Effect Mask (every live effect has its own
  mask from the start, so "Add Mask" = edit it), Reset to Defaults (a layer style to its factory
  settings, a filter to its schema defaults; mask and channels kept). On the "Effects" row: Add
  Effect ▸ (the Effects menu), Copy All Effects, Paste Effects, Hide/Show All Effects, Delete All
  Effects, Fold/Unfold Effects, then upstream's layer style items that apply to the whole list
  (Blending Options, Apply All Effects, Global Light, Create Layer, Scale Effects). No Apply per
  effect (destructive; Magnus). Paste onto another layer copies with `layer.liveEffects.transfer`
  (copy), onto the same layer duplicates. Files: `panels/hr_fx_menu.rs` (new),
  `panels/hr_fx_select.rs` (copy/paste, move steps), `panels/smart_ui.rs` (`filter_rows`
  context menus; `fork_open_effect` pub(crate)), `dialogs/filter_dialog.rs` (`schema_defaults`),
  `panels/layer_menu_ui.rs` (`effects_items`).
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

- Several at once (2026-12-17, fix): Delete, hide/show and move of several selected effects run
  as ONE command (`layer.smartFilter.delete`/`setVisible` take `indices`, `layer.smartFilter.move`
  takes `order`): one command per row started a second render while the first still ran, so only
  one effect went. Selected effect rows get the same accent tint as a selected layer
  (`panels/hr_fx_rows.rs`). Files: engine `cmd/smart_cmds/filters.rs`, `cmd/smart_cmds.rs`
  (params docs); ui `panels/hr_fx_select.rs`. On sync: keep the fork branches at the top of the
  three closures.
### Effects fold like a group (since 2026-12-09; was "Folded effects keep their Effects row", 12-08)
- What: a layer's effects list folds like a group's contents: the triangle (drawn by the same
  `layer_tree_ui::paint_disclosure` as a group's), double-click or Collapse all hides the whole
  list, the "Effects" row too; the Effects rings on the row's right still show it has effects. Open,
  the "Effects" row (eye for all, overall mask) leads the list. Adding an effect to a folded list
  opens it. (12-08 to 12-09 a folded list kept an "Effects N" row; Magnus 2026-12-09: "Effects N
  never needs to show alone".)
- Why: Magnus wants layers with effects to collapse exactly like a folder, so the panel reads as
  one tree.
- Files: `panels/layers.rs` (skips the effects rows when folded, `// fork:`),
  `panels/hr_layers_finder.rs` (`open_on_new_effect`, triangle), `panels/layer_tree_ui.rs`
  (`paint_disclosure`). The header-only branches in `smart_ui.rs` `filter_rows` and
  `layer_drag.rs` `effect_rows` (`folded`) stay but are no longer reached.
- On sync: if upstream changes how folded effects are drawn, keep the skip in the row loop.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### One color picker pointer (since 2026-12-07)
- Area: [docs/fork/colour.md](docs/fork/colour.md)
- What: Alt with the Brush and other painting tools shows exactly the Eyedropper tool's hover
  pointer (arrow, Eyedropper icon box, live colour chip). Photoshop's big sampling ring is off by
  default (Eyedropper options bar › Show Sampling Ring turns it back on; saved as
  `hr_eyedropper_ring`, so old settings don't bring it back).
- Why: Magnus wanted one picker look everywhere, the Eyedropper's hover with the colour, nothing
  extra. (A first try with a square box was wrong and is reverted.) He wrote Ctrl; it stays Alt,
  since Ctrl in painting tools is the temporary Move tool and Ctrl+Alt resizes the brush.
- Files: `canvas/cursors.rs` (`alt_pick_cursor`), `state/tool_options.rs` (`eyedropper_ring`),
  tests in `tools/eyedropper_ui.rs`, `control/tests.rs`, `tests/it/eyedropper_ring.rs`.
- On sync: keep the `hr_icon::picker` call in `alt_pick_cursor` and the ring's default.
  `hr_pick_preview` keeps the status bar as it was: its per-frame sampling command would clear it.

### Gradient Fill with a white mask (since 2026-12-07)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: the Gradient tool's new Gradient Fill layer always has a layer mask; all white without a
  selection (the selection's shape with one, as before).
- Why: Magnus asked, to paint the gradient away at once.
- Files: `crates/engine/src/cmd/gradient_fill_cmds.rs` (`create`), test in
  `gradient_fill_selection_tests.rs`.
- On sync: keep the mask step in `create`.

### New Document tab keeps the tab look (since 2026-12-07)
- Area: [docs/fork/shell.md](docs/fork/shell.md)
- What: with the New Document tab (Ctrl+N) open, the open documents' tabs look exactly as
  without it (Studio cards with mode/depth); the New Document tab is a selected card.
- Why: Magnus saw every tab change look when pressing Ctrl+N.
- Files: `canvas/tabs/hr_new_tab.rs` (`studio_strip`, `finish`).
- On sync: if upstream restyles `tabs()`, copy the change into `studio_strip`.

### Footer buttons fit narrow panels (since 2026-12-07)
- Area: [docs/fork/layers-panel.md](docs/fork/layers-panel.md)
- What: a panel footer never runs past the panel's visible right edge; the Layers footer buttons
  shrink (26 to 16 pt) in a narrow panel, Delete, New Layer and Group stay in view longest, and a
  short Layers panel keeps its footer visible (the rows scroll).
- Why: in Tab Focus Mode a narrow Layers window hid Delete, New Layer and New Group.
- Files: `widgets/panel.rs` (`panel_footer`), `panels/layers.rs` (`hr_footer_button_size`,
  `rows_h`).
- On sync: keep the clip clamp in `panel_footer` and the size variable in the Layers footer.

### Brush cursor filled with the colour (since 2026-12-07)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: the Brush's (and Color Replacement's) round cursor circle is filled with the foreground
  colour, half see-through. Shaped tips keep their outline only.
- Why: Magnus wanted to see the colour he paints with in the circle.
- Files: `canvas/tool_cursor.rs` (`Shape::FilledCircle`, `filled_circle`, `over`),
  `tools/brush_cursor.rs` (`cursor` takes `fill`), `canvas.rs` (`hr_brush_fill`).
- 2026-12-17: the fill uses the shared display colour (`canvas/cursors.rs` `display_color`, as the
  colour chips and Eyedropper ring); test `filled_circle_shows_the_colour_inside_and_nothing_outside`.
- On sync: if upstream changes `Shape` or `rasterize`, keep the FilledCircle arms.

### Brush cursor shows the hardness (since 2026-12-19)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: the filled Brush cursor fades toward its edge as the tip's falloff does, so a soft brush
  looks soft and a hard one solid, like the Alt+right-drag preview.
- Why: Magnus saw size and colour in the cursor but not the hardness.
- Files: `canvas/tool_cursor.rs` (`Falloff`, `FALLOFF_SAMPLES`, `SOLID`, `falloff_at`,
  `paint_soft_disc`, `FilledCircle.falloff`), `tools/brush_cursor.rs` (`hr_falloff`),
  `canvas/tool_cursor/tests.rs` (`filled_circle_fades_with_the_falloff`).
- On sync: keep the `falloff` field and its use in `rasterize` and `show`.

### Brush cursor stays while dragging (since 2026-12-19)
- Area: [docs/fork/brushes.md](docs/fork/brushes.md)
- What: a right-drag that changes the brush (Alt for size, and the hardness and flow drags) keeps
  the normal painting cursor where the drag began and changes it live, instead of switching to the
  red preview. Painting tools that paint no colour (Eraser, Smudge, Dodge…) fill their cursor with
  a see-through grey so the hardness shows. Painting Cursors on Standard or Precise, or Caps Lock,
  keep the red preview.
- Why: Magnus found the jump from his cursor to a different, red one distracting.
- Files: `canvas.rs` (`brush_tip_cursor`, split out of `draw_default_tool_cursor`; `hr_brush_fill`),
  `tools/brush_resize.rs` (`draw`, `hr_steady`), `canvas/tool_cursor.rs` (`hr_painted`,
  `hr_painting`, the check in `native`), `theme.rs` (`Tokens::hr_cursor_neutral_fill`).
- On sync: if upstream changes the painting cursor branch of `draw_default_tool_cursor`, carry
  the change into `brush_tip_cursor`; keep the `hr_painted` check in `tool_cursor::native`.

### Point/paragraph text toggle (since 2026-12-07)
- Area: [docs/fork/guides-fields-text.md](docs/fork/guides-fields-text.md)
- What: right-clicking a text layer shows "Convert to Point Text" (paragraph text) or "Convert to
  Paragraph Text" (point text) right under Edit Type…. The Path Selection and Direct Selection
  arrows now open this type layer menu over text instead of the path menu. The floating
  contextual bar for a text layer has the same toggle (only the one that applies shows).
- Why: Magnus wanted a quick point/area type toggle on text layers.
- Files: `canvas/canvas_tool_menu.rs` (`type_layer_menu!` row order, `type_layer_at`),
  `canvas/canvas_tool_menu/type_layer_menu_tests.rs`, `tools/hr_context_bar.rs` (`TYPE`).
- On sync: if upstream reorders `type_layer_menu!`, keep the Convert row after Edit Type…; keep
  the arrow tools in `type_layer_at`.

### Light and retro effects (since 2026-12-07)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: six new effects, all live (Effects list, Adjustment Layers) or destructive like any filter,
  ideas taken from Compositor's feature list (MIT, Swift; no code copied, written from scratch):
  Effects › Blur › Progressive Blur… (sharp to blurred along a direction), Effects › Sharpen ›
  Tonal Contrast… (local contrast per shadows/midtones/highlights), Effects › Retro › Dither…
  (Atkinson, Floyd–Steinberg, Bayer 2/4/8, halftone dots/lines/diamonds, 8×8 patterns, ASCII;
  chunky pixels, square or dot, B&W / two colours / original), Effects › Retro › Scanlines… (CRT
  lines: thickness by brightness, dots, wobble, displacement with occlusion, glow, RGB split),
  Effects › Render › Rim Light… (up to three coloured back lights on the subject's edge with glow;
  subject = a cut-out layer's alpha, else the Select Subject model) and Effects › Render ›
  Volumetric Light… (light, beams, haze by depth; on-canvas centre handle). All are in the Add
  Effect menu too. The patterns and the ASCII glyph bitmaps are our own.
- Depth: a fifth AI model, Depth Anything V2 small (Apache-2.0, ONNX by onnx-community, ~99 MB),
  downloads with the others (`crates/ml/src/depth.rs`, slot 4 "Volumetric Light"). Without it
  the haze guesses that the top of the picture is farther.
- Why: Magnus asked for Compositor's Volumetric Light, Rim Light, Progressive Blur, Tonal Contrast,
  Dither ("Obra Dinn" look) and Scanlines as effects.
- Files: `crates/algo/src/hr_looks/` (kernels; `FilterParams::HrLook`, whole-picture `prepare`
  hook at the top of `apply_tiled_with_impl` in `crates/algo/src/lib.rs`), `crates/engine/src/hr_looks_cmds.rs`
  (commands, params; hooked in `filters_ext::params_for` and `cmd.rs`), `crates/ml/src/depth.rs`,
  `crates/ml/src/native.rs` (slot 4), `ui-egui`: `dialogs/layer_style.rs` (`LIVE_FILTERS`),
  `dialogs/filter_dialog.rs` (full-resolution preview, angle dials), `menus/items.rs` (`PLACE_AFTER`).
- On sync: new `FilterParams` matches in `crates/algo/src/lib.rs` need the `HrLook` arm; keep the
  `hr_prepared` lines in `apply_tiled_with_impl`.
- 2026-12-12: Search finds each of them (and Lens Flare) by other apps' names (`hr_labels.rs`
  FEATURES: Light Rays, God Rays, Clarity, Gradient Blur, 1-Bit, CRT…).
- 2026-12-12 (feature review Q11): Rim Light and Volumetric Light say in their settings (dialog and
  Properties) when they guess because the subject or depth model isn't ready
  (`ui-egui/src/hr_ai_guess_note.rs`, called from `filter_dialog::body`;
  `photocraft_ml::subject_ready` / `depth_ready`). On sync: if upstream renames `filter_dialog::body`, move the one call.
- **Volumetric Light speed** (2026-12-18): Magnus: "Volumetric Light is super slow and makes
  everything else lag". Research doc: https://claude.ai/artifact/N76Vd2c4EqbbcxJ3ktPkM2 (24 MP:
  ~1.1 s on 4 cores, most of it the per-pixel framework; parts on the app's own thread). He
  approved all fixes:
  1. Never on the app's thread: a stack with a look that reads the whole picture (Volumetric,
     Rim, Depth Fog, Glow, Light Leak, Bokeh, Dust, diffusing Dither) renders in the background
     even the first time, on a duplicate and on a never-timed stack (`hr_live_async::defer_first`,
     `defer` now takes the stack; call sites in `fx_layer_cmds.rs`, `fx_layer_cmds/hr_live.rs`,
     `brush_cmds.rs`). The layer shows without the effect until the render lands.
  2. Background renders run in their own rayon pool of (cores − 2) threads (`hr_live_async::pool`),
     so the compositor keeps cores; each waits 120 ms (`SETTLE`) and quits if a newer change came.
  3. Volumetric Light and Depth Fog left `FULL_RESOLUTION_PREVIEW` (`dialogs/filter_dialog.rs`):
     they get the rough preview while dragging. The rough render runs the AI models never, only
     their kept answers (`hr_looks::without_models`, used by `hr_live_draft::render`); a kept
     depth/subject answer is found at another size too and stretched (`guide::Answers::get`).
  4. `volumetric::prepare` keeps its picture analysis (depth, subject, luma, bloom; by the guide's
     hash, 4 kept) and its beams (per light position and length, 2 kept): colour, intensity, haze
     and distance changes no longer march again. Beams and planes run in parallel (rayon).
  5. Beams: three radial passes of 8 taps (coarse to fine, like a 512-sample march) instead of one
     40-sample march: no steps in long beams. The guide (8× smaller than a 24 MP picture) is
     enlarged edge-aware (joint bilateral on a luma plane, plane 7, `volumetric::taps`): haze and
     light stop at the subject's edge instead of a soft halo.
  Files: `crates/algo/src/hr_looks/{volumetric,guide,mod}.rs`, `crates/engine/src/cmd/{hr_live_async,
  hr_live_draft}.rs`, `fx_layer_cmds.rs`, `fx_layer_cmds/hr_live.rs`, `brush_cmds.rs`,
  `ui-egui/src/dialogs/filter_dialog.rs`. On sync: nothing upstream owns changes behaviour.
- **Light effects on the GPU** (2026-12-18): Magnus picked the GPU plan (fix 6): Volumetric Light,
  Depth Fog and Rim Light drawn by the graphics card, beams on the GPU at a quarter of a 6000 px
  picture (~1536 px), automatic fall back to the CPU, one delivery; later (07:45) a setting to
  choose CPU or GPU and a CPU/GPU tag on every effect so a fall back shows.
  - How: the CPU still makes the small guide (cached analysis); `hr_looks::gpu` holds a
    `GpuLooks` trait the app installs (`set_gpu`). `apply_tiled_with_impl` (`algo/src/lib.rs`,
    two `fork(pixel-effects)` hooks) tries it for these three looks on RGB 8/16/32-bit pixels
    without a selection, before (Volumetric: `volumetric::prepare_gpu`, the picture read once at
    1536 px and halved for the analysis) or after (Fog, Rim: their normal guide) `prepare`; `None`
    runs the CPU kernel. The pass (`gpu/src/hr_looks.{rs,wgsl}`, `LightLooks`) uploads the guide,
    runs the three beam passes, lights the picture in chunks (4096 px at 8 bits, 2048 deeper) and
    reads them back into a copy. The shader mirrors `volumetric.rs`, `fog.rs`, `rim.rs`
    (`Light`, `fog_plane`, `open_plane`, `shaft_noise` are the CPU side's one place for the
    numbers); change both together. The effect's own mask, Opacity and Blend still mix on the
    CPU after it, as for every effect (cheap next to the effect).
  - App: `ui-egui/src/hr_gpu_looks.rs` builds the pass once on a thread on the canvas's device
    (`GpuCanvas::hr_device`), installs it from `app/frame.rs` while Preferences › Performance ›
    "Draw Effects on the Graphics Card (GPU)" (`performance.effectsOnGpu`, default on) is on,
    Rendering Mode isn't CPU, `PHOTOCRAFT_CPU_EFFECTS` is unset and the card is real (not a
    software adapter). A GPU error removes it for the session with a status-bar message.
    `row_tag` puts a CPU/GPU tag on every pixel effect's row (`panels/smart_ui.rs`); for the three
    it shows where the last draw happened (`hr_looks::gpu::last_on_gpu`).
  - Tests: `crates/gpu/tests/it/hr_looks.rs` (GPU vs CPU at 8 bits with/without alpha and 16
    bits: Fog and Rim identical, Volumetric mean < 0.005, sharper shaft edges; area pass-through).
  - On sync: upstream doesn't have these effects; the hooks in `lib.rs`, `frame.rs`, `smart_ui.rs`,
    `gpu_canvas.rs`, `prefs.rs` (`Performance::effects_on_gpu`) and `prefs_ui/fields.rs` are small.
- **Glow, Light Leak, Bokeh, Dust and Lens Flare on the GPU** (2026-12-19): Magnus asked why Lens
  Flare and Light Leak showed "CPU" (they had no GPU version); grill picks: Glow joins the round;
  full quality while dragging when the card draws the whole stack; mask/Opacity/Blend mixing stays
  on the CPU for a later round.
  - How: the CPU still prepares each effect (marks, leaks and their colours, flares, ghosts, the
    starburst FFT pattern, Glow's wide levels, Lens Flare's light from the image), now handed to
    the card as jobs (`algo/src/hr_looks/gpu_jobs.rs`, built by `light_leak::gpu_job`,
    `glow::gpu_job`, `hr_flare/gpu.rs`). `apply_tiled_with_impl`'s hooks became one call,
    `hr_looks::gpu::run` (GPU before or after `prepare`, else the prepared params for the CPU).
    The pass (`gpu/src/hr_light_fx.{rs,wgsl}`, `LightFx`, built inside `LightLooks`; a driver
    that can't build it leaves only these five on the CPU) draws per chunk: Bokeh/Dust marks as
    instanced quads added up in half floats then screened; Light Leak and Lens Flare per pixel in
    one pass; Glow's light over the chunk and its halo, the finest blur as 3+3 box passes (index
    clamped like `box_line_n`), then the wide levels and `light_up`/`mist`. The shader mirrors
    `sprites.rs`, `light_leak.rs`, `glow.rs`, `hr_flare.rs`, `hr_flare/dirt.rs` and
    `hr_flare/star.rs`; change both together. Star patterns now live in an `Arc` (shared with
    the job without a copy); a job too big for the card's buffers runs on the CPU.
  - Dragging: `engine/src/cmd/hr_live_gpu_drag.rs`: when every shown pixel effect of a slow
    stack is drawn on the GPU (`hr_looks::gpu::draws`), `hr_live_draft::render` shows full-size
    renders from one worker that always renders the newest state (instead of the rough reduced
    render). `hr_live_async::render_layer` is the background render, shared by both.
  - App: `hr_gpu_looks::gpu_label` lists the five, so their rows show "GPU".
  - Tests: `crates/gpu/tests/it/hr_light_fx.rs` (11 cases × 8 bits with/without alpha and 16
    bits: mean 0, largest a step at 8 bits; area pass-through). Run with lavapipe in the cloud,
    not on a real card or in the app.
  - On sync: upstream doesn't have these effects. `Star::rgb` became `Arc<Vec<…>>` (fork file).

### Fractal Noise (since 2026-12-19)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: a new live effect, Effects › Generate › Fractal Noise (after Clouds, which is unchanged):
  After Effects-style fractal noise filling the layer, on every kind of layer. Fractal Type (12),
  Noise Type (Block, Linear, Soft Linear, Spline), Invert, Contrast, Brightness, Overflow,
  Complexity; Transform (Rotation, Scale or Width/Height, Offset); Sub Settings (Influence,
  Scaling, Rotation, Offset, Center Subscale); Evolution with Cycle Evolution and Seed; colours
  with Gradient Map's gradient editor (reused, not copied).
- Why: Magnus found Clouds too simple and wanted After Effects' Fractal Noise (grill 2026-12-19:
  own effect in Generate; nearly all AE settings; colours like Gradient Map).
- Files: `crates/algo/src/hr_looks/fractal_noise.rs` (new; `Look::FractalNoise` in
  `hr_looks/mod.rs`), `crates/engine/src/hr_noise_cmds.rs` (new: command, params; one line in
  `hr_looks_cmds::specs`, `filters_ext::params_for`, `lib.rs`), `engine/src/cmd/hr_fx_clock.rs`
  (frame stamp), ui-egui `panels/hr_noise_ui.rs` (new), hooks in `dialogs/filter_dialog.rs`,
  `dialogs.rs`, `panels/hr_fx_props.rs`, `panels.rs`, `menus/hr_effects_layout.rs`,
  `menus/items.rs`, `hr_labels.rs`; test row in `engine/src/cmd/fx_layer_cmds/hr_everywhere_tests.rs`.
- On sync: nothing upstream owns changes behaviour. If upstream changes `filter_dialog::body`,
  keep the `hr_noise_ui::skip` line and the `gradient` row next to the other fork rows; if the
  Gradient Map editor's `EditorCx` changes, update `hr_noise_ui::gradient_row`.

### Light Leak, Bokeh and Dust (since 2026-12-17)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: three new live pixel effects in Effects › Light (after Lens Flare), on every kind of
  layer and on an empty layer above a picture. **Light Leak**: 1–5 leaks, each a Blob (soft glow
  round a bright crescent, its edges split into a rainbow by the Prism section) or an Edge (warm
  film burn from the frame's edge); size and angle per leak; Random places them anew. **Bokeh**:
  out-of-focus discs, octagons by default (Blades), bright rim, softness, size variation.
  **Dust**: specks, hairs and Depth (specks near the lens, big and soft). Bokeh and Dust come
  from a Scatter over an area or from the picture's Bright Areas. All three: presets, Tint mixed
  with the picture's colour, on-image handles while the effect is selected (leak centre + ring
  dot to turn/size; area centre + rim), Drift.
- Why: Magnus asked for a light leak like his prism reference photo and bokeh/dust like his
  overlay references (grill 2026-12-17: three effects, pins on canvas, prism section, octagon +
  blades, scatter AND bright areas, colour from image + tint, drift, Light group, Blob + Edge,
  specks + hairs + depth, 3–4 presets each).
- Files: `crates/algo/src/hr_looks/{sprites,light_leak,bokeh,dust}.rs` (new; `Look` variants in
  `hr_looks/mod.rs`; `hr_flare.rs` `dirt` now `pub(crate)` for the film-burn noise),
  `crates/engine/src/hr_light_cmds.rs` (new: commands, params, presets, leak layout; one line in
  `hr_looks_cmds::specs` and in `filters_ext::params_for`), `crates/doc/src/hr_fill.rs`
  (`FILL_FREE_LIGHTS`), ui-egui `panels/hr_light_ui.rs` and `panels/hr_light_handles.rs` (new),
  hooks in `panels/hr_fx_handles.rs`, `panels/hr_fx_window.rs`, `panels/hr_fx_props.rs`,
  `dialogs/filter_dialog.rs`, `hr_trace_ui.rs` (`sync_preset` shared), `hr_labels.rs`, engine
  `cmd/hr_flare_follow.rs` (leaks follow their layer),
  `menus/hr_effects_layout.rs`, `menus/items.rs`; test list in
  `engine/src/cmd/fx_layer_cmds/hr_everywhere_tests.rs`.
- On sync: nothing upstream owns changes behaviour; if upstream changes `filter_dialog::body`,
  keep the `hr_light_ui::hidden`/`sync` lines next to the Glow and Trace ones.
- 2026-12-17 fix: a picked preset jumped back to Custom and Random didn't move the leaks (the
  form applied the pick a frame before the preset filled the values): `filter_dialog::body` runs
  `sync_preset` and `hr_light_ui::sync` again at its end. Leaks and Blades stay whole numbers.
- 2026-12-19: Light Leak's leaks are placed by hand, each with its own settings (Magnus: "points
  I place myself, not a Leaks slider; each point has its own settings"; grill in thread "Place
  light leak points by hand"). A press on the picture away from every leak adds one there with
  the selected leak's look; a press on a leak selects it (drag to move, ring dot to turn/size),
  Alt-click or Delete removes it (the last stays). Leak chips (1 2 3 + −) above the fields, the
  same row as Lighting Effects' lights (`hr_lights::chips`). The form shows only the selected
  leak's settings: Preset, Type, Size, Angle, Intensity, Softness, Tint, Image Color, Prism
  (Strength, Width, Angle). Up to 16 leaks (`MAX_LEAKS`). The Leaks slider and Seed/Random are
  gone from the form (`leaks` and `seed` stay in the params). Params: leak `n`'s keys are
  `hr_light_cmds::LEAK_KEYS` + `n` (`intensity3`, `tint3` …), flat. Effects saved before keep their look: a leak
  without its own value takes the old shared `intensity`, `tint` … (engine `leaks`), and the form
  moves those into every leak (`hr_light_ui::sync`). A preset fills the selected leak
  (`hr_fx_presets::sync_item`). GPU: each leak's look is in its own four record rows
  (`hr_light_fx.rs` `leak_rows`, `leak_light` in the shader). Files: the Light Leak files above,
  `crates/algo/src/hr_looks/gpu_jobs.rs`, `crates/gpu/src/hr_light_fx.{rs,wgsl}`,
  `crates/gpu/tests/it/hr_light_fx.rs`,
  ui `panels/hr_fx_presets.rs` (`sync_item`), `dialogs/hr_lights.rs` (`chips`),
  `dialogs/filter_dialog.rs` (chips call, label without the number), `panels/hr_fx_window.rs`
  (Delete).

### Flame, Tree and Picture Frame are live (since 2026-12-07)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: Effects › Render › Flame…, Tree… and Picture Frame… on a pixel layer add a live Effect
  (changeable later) instead of drawing into the pixels. A live Flame keeps the path it followed
  (`__paths` in its params). New layer, a locked layer, a targeted channel or some colour
  channels, and `"destructive": true` still draw pixels as before. With this, every Filter menu
  command that is a filter becomes a live Effect (audit test `engine/src/cmd/fx_layer_cmds/hr_live_audit_tests.rs`,
  ignored; Vanishing Point stays a pixel edit: it paints into perspective planes).
- Why: Magnus asked that every filter can be used as an effect.
- Files: `crates/engine/src/cmd/render_cmds.rs` (`draw` live branch, `*_prims`, `apply_to_surface`),
  `crates/engine/src/filters.rs` (`apply_filter_to_surface_in` hook).
- On sync: if upstream changes `render_cmds.rs`, keep the prims builders separate from `draw`.

### Looks (since 2026-12-17)
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)
- What: a **Look** is a named group of effects in a layer's Effects list: one row (eye, opacity,
  blend, fold arrow) with its effects indented under it. Select effects and press Ctrl+G (or
  right-click › Group as Look) to make one; Effects menu › Looks › New Look adds an empty one.
  Its Properties page shows its name, opacity, Add Effect and its effects (the Effects-list
  code, no masks), Save to Library… and Ungroup. Selecting the Look row moves, deletes,
  duplicates and drags the whole Look. The **Looks library** (button next to fx in Layers,
  Effects › Looks › Looks Library, Search "Looks Library"): saved Looks as cards with a picture,
  search over names and the effects inside, folder chips, favourites, drag to order; hovering a
  card shows it on the canvas, a click inserts a copy (one History step, Undo toast); right-click
  Insert, Favourite, Move to, Show in Explorer, Delete; footer saves the selected Look. Files:
  `Documents\Imagine\Looks\<folder>\<name>.look` (JSON: the effects' values, plus a small picture), `library.json` for favourites and order; shared by Stable and
  Experimental, untouched by updates. No built-in Looks.
- Why: Magnus 2026-12-17 (plan + grill, 12 decisions, prototype approved: "ser veldig riktig ut,
  vi kjører på"): presets of several effects that survive updates, one look across the app.
- How: no new doc struct. The Look row is a stage with command `layer.liveEffects.look`
  (`photocraft_doc::LOOK_STAGE`, params `{"name"}`; `is_vector_filter` is true for it so neither
  renderer draws it). Its effects sit right under it, each marked `__hrLook: <Look's stage id>`;
  a hidden Look hides them, keeping their own eyes in `__hrLookHid`. `hr_look_group::tidy` (run by
  `tidy_stages`) relinks after every edit (copies, moves, pastes). A Look's opacity/blend: the
  renderer (`smart_cmds/rendering.rs`, `look_key`/`look_resume`/`look_mix`) keeps the pixels
  before its first effect and mixes the Look's result over them at its last effect. Saving goes
  through `layer.liveEffects.lookJson`, inserting through `layer.liveEffects.insertLook`.
- Files: doc `lib.rs` (`LOOK_STAGE`, `is_vector_filter`); engine
  `cmd/fx_layer_cmds/hr_look_group.rs` (own: commands groupLook, ungroupLook, leaveLook,
  insertLook, renameLook, lookJson, duplicateLook, joinLook, look), `fx_layer_cmds.rs` (mod),
  `hr_stage_ids.rs` (tidy), `hr_live.rs` (untidy check), `hr_registry.rs`,
  `smart_cmds/rendering.rs`, `layer_menu_cmds.rs` (`reveal` made pub), `shell_commands.rs`
  (`window.hrLooksLibrary`), `hr_everywhere_tests.rs`; ui-egui `panels/hr_look_rows.rs`,
  `panels/hr_look_props.rs`, `panels/hr_looks_store.rs`, `panels/hr_looks_library.rs` (own),
  `panels.rs`, `panels/smart_ui.rs` (rows, labels, Ctrl+G/Ctrl+D), `panels/hr_fx_menu.rs`,
  `panels/hr_fx_list_props.rs` (`effect_rows` shared), `panels/hr_fx_props.rs`,
  `panels/layers.rs` (library button), `canvas/display.rs` (hover preview), `app.rs` (popover
  and toast each frame), `menus/hr_effects_tabs.rs` (Looks tab), `menus/state.rs`,
  `menus/invoke.rs`, `hr_labels.rs`, `hr_search.rs`.
- On sync: upstream changes to `render_in` need the three Look hooks re-attached (key, resume,
  mix). A new upstream per-stage feature works inside Looks by itself (the effects are ordinary
  stages). If upstream gets its own effect presets, compare before keeping two.
- Known gaps: dragging or stepping an effect out below its Look doesn't take it out (use Remove
  from Look); the Fill-split shown track ignores a Look's opacity; the hover preview renders
  the whole stack synchronously (slow on very big pictures).

### One Blur effect (since 2026-12-17)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: every blur is ONE effect, "Blur", at the top of the Effects menu's Pixel tab, with a Type
  dropdown at the top of its settings (Gaussian, Box, Surface, Smart, Average · Motion, Path, Spin,
  Zoom · Lens, Shape, Field, Iris, Tilt-Shift, Progressive; lines between the groups). The fields
  change with the type; each type keeps its own settings on the effect; a new Blur is Gaussian.
  Radial Blur's Spin and Spin Blur are one type (Spin); Zoom is Radial Blur zooming (no Method
  field). Layers rows say "Motion Blur" etc. A Blur selected in Layers shows its on-image handles
  without its window; they take the pointer only on a handle. Every separate blur row left the
  menu and Search; Search finds "Blur" by other apps' names. Old files: Blur and Blur More become a
  small Gaussian, Radial Blur Spin becomes Spin (one turn, centre kept, ellipse over the picture).
- Why: Magnus 2026-12-17 ("alle blur skal inni en master blur effekt som heter Blur"; grill: one
  type per look, settings kept per type, start Gaussian, one Search row with aliases, handles when
  selected, old files converted, Pixel tab only, three groups).
- How: a stage keeps its type's own command id, so rendering, saving, PSD and actions run the old
  filters unchanged; `engine/src/cmd/hr_blur.rs` is the type list, the switch command
  `layer.liveEffects.setBlurType` (settings per type in the stage param `__hrBlurTypes`) and
  `adopt` for old files. UI `panels/hr_blur_ui.rs`.
- Files: engine `cmd/hr_blur.rs` (own), `cmd.rs` (mod), `cmd/hr_registry.rs`, `cmd/smart_cmds.rs`
  (`hr_replace_stack`), `session/documents.rs` (`adopt`); ui-egui `panels/hr_blur_ui.rs` (own),
  `panels.rs`, `dialogs.rs`, `dialogs/filter_dialog.rs`, `dialogs/blur_pins.rs`,
  `panels/hr_fx_props.rs`, `panels/hr_fx_window.rs`, `panels/hr_fx_handles.rs`,
  `panels/smart_ui.rs` (`filter_label`), `menus/hr_effects_layout.rs`, `hr_labels.rs`,
  `hr_search.rs`, `menus/tests.rs`.
- On sync: upstream changes to a blur filter's params flow through unchanged (the type runs that
  command). A new upstream blur: add it to `TYPES` and `REMOVED`. If upstream renames a blur id,
  update `TYPES` and `adopt` for old files.
- One form for every type (2026-12-17, Magnus's review grill): the main strength is called
  "Blur" in every type and sits right under Type (px; ° for Spin; % for Zoom and Path); then
  direction, shape, details, points last. Pixel strengths start at 10 px, reach 1000 px (engine
  clamps raised: Surface, Smart, Lens, the Blur Gallery, Path, Progressive) on a log slider;
  Quality left Zoom and Smart (always best/high; `TYPES.fixed`, old files set on open). Every
  angle is one dial −180°…180° (Motion, Lens rotation, the pins). Lens folds into Iris,
  Highlights, Noise, Depth. Field, Iris, Spin and Tilt-Shift show the selected pin's numbers
  (Blur, Angle, Width/Height, Roundness, Feather; Focus, Transition) beside its handles. Motion
  gets an arrow on the image (direction = angle, length = Blur). Only what the form shows changed: param keys stay, so files, PSD and actions read them.
  Files: `panels/hr_blur_ui.rs` (`FORMS`, `arrange`, `label`, `log`, `dial`, `section`),
  `dialogs/filter_dialog.rs` (body, `fields_for`, `schema_defaults` use `arrange`),
  `dialogs/blur_pins/hr_fields.rs` (own), `widgets/hr_log_row.rs` (own), `widgets/hr_section.rs`
  (`section_header`), `panels/hr_fx_handles.rs` (Motion arrow), `panels/hr_fx_props.rs` (Motion
  bounds = the layer's pixels), engine `filters.rs`, `filters_ext.rs`, `filters/validation.rs`,
  `hr_looks_cmds.rs`, algo `blur2.rs`, `gallery.rs`, `lib.rs`, `hr_looks/progressive.rs` (1000 px
  clamps, each `// fork(pixel-effects)`). On sync: an upstream change to those clamps keeps ours.
- Ring = slider (2026-12-19, Magnus: "the control point and the slider don't speak the same
  language"): the Blur pins' ring arc (Field, Iris, Tilt-Shift) and a turn on it use the Blur
  slider's log scale (`widgets/hr_log_row.rs` `log_fraction`/`log_value`, `blur_pins::Kind::
  fraction`), so halfway round the ring is halfway along the slider (about 31 px), not 500 px.
  Spin stays linear on both. Files: `dialogs/blur_pins.rs`, `widgets/hr_log_row.rs`,
  `widgets.rs`, `blur_pins_tests.rs`.
- A Search row per type (2026-12-19, Magnus: "søker jeg zoom blur så er det den som blir valgt i
  blur dropdownen"; the one row with aliases found Blur but showed only "Blur  Effects" and added
  a Gaussian). Search lists each type as "Blur  Effects › Blur › <Type>" (id `<Blur id>#<key>`,
  so favorites and Recent keep it); picking it adds a Blur with that type already set in the
  dialog before it is confirmed (one History step, as if picked in the Type dropdown). The types'
  other names moved from the Blur row to `hr_labels::BLUR_TYPES`. Files: `hr_search.rs`
  (`type_rows`, `split_type`, `invoke`), `dialogs/hr_palette.rs` (`entries`),
  `panels/hr_fx_quick_add.rs` (`intercept_as`), `panels/hr_blur_ui.rs` (`preset_dialog`),
  `hr_labels.rs`. On sync: nothing upstream; a new type gets a `BLUR_TYPES` row (a test checks).

### Camera and retro effects (since 2026-12-17)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: seven new live pixel effects. Effects › Pixel › **Camera** (new group): Chromatic
  Aberration (Lens with a centre handle / Straight with an angle; Red/Cyan, Blue/Yellow,
  Green/Magenta or Spectrum fringes), Vignette (ellipse on the image with a centre and an edge
  handle; Natural = exposure in linear light with Highlights protection, or Color), Film Grain
  (size, roughness, colour grain, midtone-weighted). **Retro**: Glitch (Slices, RGB Split, Blocks,
  Jitter, Seed), VHS (colour bleed, softness, tape noise, tracking band, wobble, fade), Text Art
  (ASCII, Code Rain, Blocks, Custom characters drawn from a real monospace font; colours from the
  picture, one colour or green). **Light**: Depth Fog (depth model or a gradient with near/far
  handles; colour from the far parts of the picture). Each has a Preset menu. Dither lost its ASCII style: old files open it as Text Art.
  Search finds them by other apps' names (RGB Split, Datamosh, VCR, ASCII, Matrix, Mist…);
  "VHS" left Scanlines' aliases.
- Why: Magnus 2026-12-17 (/grill-me, thread "Add Film Grain, Vignette, Glitch and more"): the
  first pack from the missing-effects research plus Glitch, VHS and an ASCII/"Matrix" look; three
  separate effects, both CA types, new grain replaces the gallery one in the menu, ellipse
  handles for Vignette, AI depth with gradient fallback, the four Text Art sets, named Text Art,
  Camera/Retro/Light placement, 3–4 presets each.
- How: ordinary `hr_looks` kernels (`FilterParams::HrLook`), so they are live, work on pixel
  layers, Vector layers and shapes, as Adjustment Layers and destructively. Text Art's glyph atlas
  is rendered by the engine (`cmd/hr_text_art.rs`, type engine, cached; built on its own one-thread
  pool with the cache unlocked, so a parallel effect render can't lock itself while the type engine
  rasterizes, Magnus 2026-12-19: froze on Preset › Default) and carried in the params
  like a guide; without fonts it falls back to our 5 × 7 bitmaps. Presets: engine `cmd/hr_fx_presets.rs`, one
  UI rule `panels/hr_fx_presets.rs` (Image Trace now uses it too).
- Files: algo `hr_looks/{kit,chroma,vignette,grain,glitch,vhs,text_art,fog}.rs` (own),
  `hr_looks/mod.rs`, `hr_looks/dither.rs` (ASCII out), `hr_looks/volumetric.rs`
  (`model_farness`, `equalize` shared); engine `hr_looks_cmds.rs`, `cmd/hr_fx_presets.rs`, `cmd/hr_text_art.rs` (own), `cmd.rs` (mods), `cmd/hr_blur.rs` (`adopt_with` shared), `session/documents.rs` (adopt),
  `cmd/smart_cmds/hr_incremental.rs` (local looks), `cmd/fx_layer_cmds/hr_everywhere_tests.rs`;
  ui-egui `panels/hr_film_ui.rs`, `panels/hr_fx_presets.rs` (own), `panels.rs`,
  `dialogs/filter_dialog.rs` (preset sync, hidden fields, full-resolution preview),
  `panels/hr_fx_handles.rs` (Vignette ellipse, handles off by mode), `hr_ai_guess_note.rs`,
  `hr_trace_ui.rs`, `hr_labels.rs`, `menus/hr_effects_layout.rs` (`GROUPS` Camera); `GLOSSARY.md`,
  `COMPONENTS.md`, `docs/fork/pixel-effects.md`.
- On sync: all ours; nothing upstream changes. If upstream adds a Camera or Retro submenu of its
  own, our ids keep theirs apart (`filter.camera.hr*`, `filter.retro.hr*`). Upstream's gallery
  Film Grain leaves the Effects menu (`REMOVED` in `menus/hr_effects_layout.rs`) and stays in the
  Filter Gallery.


### VHS made convincing (since 2026-12-19)
- Area: [docs/fork/pixel-effects.md](docs/fork/pixel-effects.md)
- What: VHS rebuilt after Red Giant Universe VHS, Sapphire VHS Damage and ntsc-rs. Mode (Play,
  Pause = noise bars and one field twice, Fast Forward = many thin rolling bands), Tape Quality
  (SP/LP/EP). Signal: Bleed, Color Delay, Softness, Sharpen (tape halo), Color Noise, Fade. Tape:
  Noise (stretched grain + snow streaks with tails), Dropouts, Wobble, Jitter (frame hop),
  Interlace. Tracking: 0–5 bands, Band Height, Band Position (the first band; a line handle on the
  image), the others placed by Seed; the picture bends into each band. Head Switching (ragged bottom strip) + its height. On-Screen Text
  (off by default): PLAY/PAUSE/FF and tape speed, counter, clock and date in our own 5 × 7
  letters, recorded on the tape so they bleed and tear. Settings fold into groups. Presets:
  Default, Clean, Home Video, Worn, Fast Forward, Paused, Broken. Old VHS effects open with the
  new defaults (they gain head switching, sharpen etc.).
- Why: Magnus 2026-12-19 (thread "Make the VHS effect convincing"): the old VHS was limited, its
  tracking band always in the same place. He picked: Seed + drag handle, Play/Pause/Fast
  Forward, on-screen text.
- Files: algo `hr_looks/vhs.rs` (rewritten, row-based with running sums), `hr_looks/vhs_osd.rs`
  (own), `hr_looks/mod.rs`; engine `hr_looks_cmds.rs` (params + spec), `cmd/hr_fx_presets.rs`;
  ui-egui `panels/hr_film_ui.rs` (hidden fields, `section`, `vhs_band`), `panels/hr_fx_handles.rs`
  (band handle + line), `dialogs/filter_dialog.rs` (section hook; all-capitals choice names such
  as "SP" stay as written).
- On sync: all ours except the two small hooks in `filter_dialog.rs` (`// fork(pixel-effects)`).
### Effects menu (since 2026-12-07)
- What: the Filter menu is called **Effects** in the menu bar, the macOS menu and Search (every
  filter in it adds a live Effect). Internally the menu path stays "Filter", so catalogue rows,
  plug-ins and shortcuts are untouched. (The Add Effect menu's "All Effects" was removed on
  2026-12-08; see Effects menu tabs.)
- Why: Magnus asked to rename Filters once every filter works as an effect.
- Files: `menus.rs` (`top_title`), `menus/bar.rs`, `menus/native_menu.rs`, `dialogs/palette.rs`,
  `dialogs/hr_palette.rs`, `dialogs/layer_style.rs` (`all_effects_menu`); UI tests that click the
  menu by its label now say "Effects".
- On sync: if upstream renames `TOP_MENUS`, keep `top_title` for "Filter".
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Effect masks on Vector layers (since 2026-12-08)
- Area: [docs/fork/masks.md](docs/fork/masks.md)
- What: every effect's own mask, and the "Effects" row's overall mask, now work on Vector layers
  exactly as on pixel layers (Magnus: he could not mask the Stroke effect). Before, the vector
  side only read the masks of `vector.fx.*` stages: a vector Stroke or Color Overlay ignored its
  mask, the overall Effects mask did nothing to vector effects, a shape's own vector effects
  ignored their masks, and all vector effects' masks were multiplied into one, so painting one
  effect's mask hid the others too.
- How: one lookup for both sides: `fx_layer_cmds::layer_stage_mask` (a stage's mask unless plain
  white; `stage_mask` uses it) and `fx_layer_cmds::effects_mask` (the overall mask, also used by
  the pixel stack in `smart_cmds/rendering.rs`). `hr_vector_fx_masks.rs`: a masked vector effect
  (layer or shape) or vector Color Overlay is a switch; each shape is drawn once per on/off
  combination (at most 5 masked effects per shape, the rest show everywhere), masked to the
  product of the effects' masks (inverted where off) times the overall mask; where the overall
  mask hides effects, an "(Original)" copy shows. A vector Stroke gets its own mask times the
  overall one. The regeneration key fingerprints all these masks.
- Files: engine `cmd/hr_vector_fx_masks.rs` (new), `cmd/hr_vector_fx.rs` (`refresh`,
  `LayerVariant`, `add_strokes`, `staged_ops`), `cmd/hr_vector_fx_shape.rs` (`staged_own_ops`),
  `cmd/hr_vector_native.rs` (`staged_effects_of`), `cmd/fx_layer_cmds.rs`,
  `cmd/smart_cmds/rendering.rs`; tests in `cmd/hr_vector_fx_tests.rs`.
- On sync: fork-only code; if upstream changes `filter_mask` handling in `rendering.rs`, keep the
  `effects_mask` call.

### Vector-native effects and Apply All Effects (since 2026-12-07)
- Area: [docs/fork/vector-effects.md](docs/fork/vector-effects.md)
- What: an effect behaves natively for the layer it is on (Magnus: a rule for all effects from
  now on). On a Vector layer **Stroke** is a real vector stroke round everything the layer shows
  (a generated shape on top, crisp, exported as a vector) and **Color Overlay** (Normal, 100 %)
  recolours the shapes; on other layers both stay pixel effects. In the Add Effect menu they sit
  under Vector Effects on a Vector layer. Shadows, glows, bevel, satin, gradient and pattern
  overlays and filters need pixels and stay pixel effects. The layer right-click menu (and the
  effect rows' menu) gets **Apply All Effects** (Vector layer: vector effects become shapes,
  then pixel effects merge the layer into pixels; other layers: Rasterize Layer Style) and, on a
  Vector layer with vector effects, **Apply Vector Effects** (shapes stay vectors, pixel effects
  stay live).
- How: `hr_vector_native::mark` (run first in `hr_vector_fx::refresh`) tags such a stage's params
  with `__hrVector`; `photocraft_doc::is_vector_filter` (vector stages + tagged ones) replaces
  `is_vector_stage` where the pixel stack skips stages (`Layer::live_active`, `pixel_stages`,
  `smart_cmds` `render_in`, io `hr_vector_export`, PSD `as_smart_object`). Commands
  `layer.effects.applyAll` / `layer.effects.applyVector` (`cmd/hr_apply_effects.rs`).
- Files: engine `cmd/hr_vector_native.rs`, `cmd/hr_apply_effects.rs`, lines in `cmd.rs`,
  `cmd/hr_vector_fx.rs` (refresh, expand), `fx_layer_cmds.rs`, `smart_cmds/rendering.rs`; doc
  `lib.rs`; io `hr_vector_export.rs`, `psd_export/document.rs`; UI `panels/layer_menu_ui.rs`,
  `dialogs/layer_style.rs`.
- Copy Effects and Clear Effects are enabled for a layer whose effects are only live stages
  (vector effects, a vector Stroke): `menus/enable_rules.rs` `kind_blocks` looks at the live
  list too. On sync: keep that check if upstream rewrites the rule.
- 2026-12-12: on a single shape in a Vector layer the menu row reads "Apply Vector Effects" (the
  same command, which bakes only the shape's vector effects there): `layer_menu_ui::apply_label`
  (Layers panel menu) and one `fork(vector-effects)` loop in `canvas/canvas_tool_menu.rs`
  `layer_menu_rows`; `hr_apply_effects::bakes_shape_only` decides.
- On sync: nothing upstream knows about it.

### More live vector effects (since 2026-12-07)
- Area: [docs/fork/vector-effects.md](docs/fork/vector-effects.md)
- What: eleven more vector effects for a Vector layer's Effects list (Layers' vector-effects
  button and the fx menu's Vector section), live like Symmetry and Offset Path: **Lattice Warp**
  (a grid of points round the layer's shapes; 1–16 columns and rows, Smooth or Straight bending,
  start-from presets Arc, Arch, Bulge, Squeeze, Flag, Wave, Fish, Rise, Reset; drag the points on
  the canvas, Shift keeps a point on its row or column; straight sides get extra points so they
  bend; the original shapes stay as drawn), **Trim Path** (start, end, offset; whole path or each
  subpath), **Roughen**, **Zig Zag** (corners or smooth waves), **Round Corners**, **Pucker &
  Bloat**, **Twist**, **Repeat** (radial copies or a grid), and three fills that turn a filled
  shape into real shapes in its fill: **Halftone** (dots, squares, diamonds), **Line Fill**
  (engraving lines, optional waves) and **Scribble Fill**; the fills' size follows a linear or
  radial ramp.
  Also (same day, Magnus asked): **Repeat › Along a Path** (the top shape of the Vector layer is
  the path and only guides; the other shapes are spread along it, turned with it or not) and
  **Blend** (steps that turn each shape into the next one above it, outline and solid colours
  and strokes; a guide shape is left out of the chain).
- How: `hr_vector_fx::more` (`Op::More`) maps the geometry like the other vector stages;
  regeneration, masks, Expand and PSD/SVG export work unchanged. Along a Path and
  Blend need the other shapes: `hr_vector_fx::refresh` passes a `Ctx` (guide outline, next shape)
  to `pieces`, which now returns each piece's own fill/stroke (Blend's steps). Blend matches the
  outlines by resampling them (`more::blend_paths`), so its steps are fine polylines.
- Like modifiers (2026-12-07, Magnus: the effects seemed to add points to his shapes): the
  generated result is never edited, picked or listed as the user's points. Direct Selection,
  Path Selection hit-testing, hover outlines, Shape to Path, Merge Shapes, Shape Builder, Align,
  vector tools and shape paint skip generated shapes (`hr_vector_fx::is_generated`); a click on a
  result picks its drawn shape (`path_ops::pick_shape_at`). **Apply** in an effect's settings
  (`vector.effects {"apply": index}`) bakes that effect and the shown vector effects below it
  into the shapes; the ones above stay live. Files: `// fork:` lines in `direct_select.rs`,
  `vector_ui/path_ops.rs`, `hr_move_select.rs`, `hr_anchor_edit.rs`, `hr_vector_tools.rs`,
  `hr_vector_panels.rs`, `hr_shape_paint.rs`, engine `hr_pathfinder_cmds.rs`,
  `hr_shape_builder_cmds.rs`, `hr_vector_tools_cmds.rs`.
- Two kinds of effects (2026-12-07, Magnus): on a Vector layer the Add Effect menu (fx button,
  Effects row's +) has a **Vector Effects** and a **Pixel Effects** submenu; on other layers only
  pixel effects apply and are listed directly (no vector items). Effect names there have no
  trailing "…" (`effect_name`). Files: `dialogs/layer_style.rs` (`add_effect_menu`,
  `pixel_effect_items`, `all_effects_menu`).
- Why: Magnus asked for Claude's list of vector effects plus a Blender-like lattice warp.
- Files: engine `cmd/hr_vector_fx_more.rs` (+ `hr_vector_fx_more_tests.rs`), `// fork:` lines in
  `cmd/hr_vector_fx.rs` (Op, op_of, pieces, stage_params, new_params, specs); UI
  `panels/hr_vector_fx_more_ui.rs`, lines in `panels/hr_vector_fx_ui.rs` and `panels.rs`.
- 2026-12-12: the Blend Steps slider goes to 500 and Repeat's Radial Copies to 100, as far as the
  engine clamps (`hr_vector_fx_more_ui.rs` field table).
- On sync: nothing upstream knows about it.

### Vector Effects test notes (since 2026-12-08)
- Area: [docs/fork/vector-effects.md](docs/fork/vector-effects.md)
- Why: Magnus's test notes on the vector effects (2026-12-08). Core rule: a live effect's
  generated shapes and points are never edited before Apply; the drawn shape stays editable.
- Live results can't be edited (fix): a press on a generated shape with Direct Selection (fill
  hit, no Group mode) picked the generated shape itself, so its points (Roughen, Round Corners,
  Pucker & Bloat, Blend steps) could be dragged. Now every pick resolves to the drawn shape
  (`pick_cmds::pick_targets`), `layer.select` on a result selects its source, an edit can never
  leave a result as the active layer (`hr_vector_fx::not_generated` in `session/execute.rs`), and
  Direct Selection's `writable` and `path_ops::active_shape_path` refuse results.
- Symmetry axis is steady: the centre handle keeps the offset from where it was grabbed (it
  jumped to the pointer), and the shapes follow the axis live while it is dragged, one History
  step per drag (`coalesce`), instead of jumping on release (`panels/hr_vector_fx_ui.rs`). When
  a whole Vector layer moves (it is the active layer, or all its shapes moved by the same amount),
  Symmetry's centre, Repeat's centre and Lattice Warp's grid move with it, so the mirror no longer
  slides the other way (`hr_vector_fx::follow_layer_move`, called in `session/execute.rs`).
- Offset Path works on stroke-only shapes: a closed outline without fill grows or shrinks, an open
  line becomes the outline round it at the distance (`hr_vector_fx::offset_line`).
- Trim Path: "Each subpath on its own" did nothing because every shape was always trimmed on its
  own. Now off = all paths of the Vector layer are trimmed as one long run, one after the other
  (`more::trim_run`, `Ctx::trim`, lengths measured where the Trim stage gets the shapes); on =
  each path from its own start. The checkbox is "Trim Each Path Separately" with a hint. Shapes
  "closing" after Offset Path: Offset makes a closed area, and the fill closed Trim's cut again;
  a filled shape cut open now draws as a line (its stroke, or the fill paint at 2 px)
  (`hr_vector_fx::pieces`).
- Halftone, Line Fill and Scribble Fill have "Apply To: Fill, Stroke": the pattern replaces the
  fill area, the stroke's area (`outline_stroke`, in the stroke's paint) or both; the paint not
  chosen is drawn as it is (`more::Targets`, `pattern_targets`, `pattern_in`, the fill-pattern
  arm of `hr_vector_fx::geometry`). Patterns no longer get the source's stroke drawn round every
  dot. With the Even ramp one slider sets both ends (Halftone "Size", Line Fill "Width"; `Kind::Both`),
  and Even ignores Invert (`more::tone`). Min/Max labels: Min Size/Max Size, Min Width/Max Width.
- Twist has a Smoothness setting (`resolution`, pieces per radius, 2–200, default 24; was a
  fixed 8), so its curves no longer look under-divided. It still turns each shape about its own
  middle.
- Vector effect settings look like the pixel effects' (shared pattern agreed with the Effects
  menu work): every number is a slider row (double-click resets it to the default), every choice
  is one row with a dim label (`hr_vector_fx_ui::pick_row`, `number_row`); Symmetry and Offset
  Path use them too. Labels: Type, Amount, Ridges, Smooth, Each Path Separately, Rotate Copies,
  Loops, Line Width, Center X/Y.
- Vector effects on single shapes: with a shape in a Vector layer selected, a new vector effect
  goes in that shape's own Effects list and changes only it (with the Vector layer selected it
  goes on the layer, as before). Symmetry and Blend always go on the layer (drawing mirrored,
  several shapes). A shape's effects run before the layer's; generated copies never carry them;
  Apply on a shape's effect (and Apply All / Apply Vector Effects on the shape) bakes it into that
  shape only, keeping its effects above live and the layer's effects live (`hr_vector_fx_shape.rs`:
  `own_ops`, `any_own`, `strip_vector`, `expand_shape`; `hr_vector_fx::fx_target`, `shapes_of`;
  `hr_apply_effects.rs`; the shape's own Lattice Warp grid shows first in
  `hr_vector_fx_more_ui::pick`). Effect masks on a shape's own stages are not used yet.
- New vector effect **Copy Shape**: each shape it gets (or each copy from effects below it) is
  drawn as a live copy of a shape layer picked by name from anywhere in the Layers panel;
  Sample: Fill and Stroke / Fill / Stroke; Source Appearance: With Its Effects (its own and its
  Vector layer's vector effects, Blend/Copy/Along a Path left out so nothing loops) / Original
  Shape; Position: Centered on Each Shape / Where the Shape Is. Changes to the picked shape
  regenerate (its pieces are in the regeneration key). Files: `cmd/hr_vector_fx_copy.rs`,
  `more::COPY`/`CopyShape`, `Ctx::copies` and the Copy arm in `hr_vector_fx::geometry`, spec in
  `hr_vector_fx::specs`, UI `Kind::Layer` and `COPY` fields in `hr_vector_fx_more_ui.rs`; glossary rows.
- On sync: nothing upstream knows about it.
- 2026-12-12 review: every vector effect slider resets on double-click (Spacing X/Y, Size/Width
  with an Even ramp, Lattice Warp Columns/Rows too); applied results keep the shape's own name
  (`hr_vector_fx::baked_name`, also " (Effects)" groups and shape-level Apply); Apply All Effects
  merges a Vector layer into pixels only for pixel effects that show (`has_pixel_effects`);
  Search aliases Array (Repeat), Wiggle Paths (Roughen), Offset Paths (Offset Path); one guide
  colour `hr_tokens::EFFECT_GUIDE`, one hint helper; params docs list Twist `resolution` and the
  fill patterns' `fill` / `stroke`.

- 2026-12-17 (Magnus: "fiks" on the review's open items): Repeat › Along a Path has a "Path"
  choice (Top Shape or any drawn shape of the Vector layer; `hr_vector_fx::guide_choices`,
  `Kind::Guide` in `hr_vector_fx_more_ui.rs`). Halftone and Line Fill have the Ramp "Fill's
  Gradient": size follows how dark the replaced fill or stroke paint is at each spot
  (`more::Shade`, `pattern_in(.., shade)`, `fills::tone`, `hr_vector_fx_geom::shade_of` via
  `photocraft_vector::Paint`). Blend has a "Path" choice (`spine`): the steps follow that shape,
  which only guides (`more::blend_on_spine`, `Ctx::spine`, regen `spine_id`). Tests in
  `hr_vector_fx_more_tests.rs`.

### Fill hides the layer, not its Effects (since 2026-12-09)
- What: Fill Opacity (Blending Options › Advanced Blending, the Fill field in Layers/Properties)
  fades only the layer's own pixels. Effects in the Effects list stay at full strength and are
  computed from the full original: all 10 layer effects (Blend Interior Effects as Group makes
  overlays, satin and inner glow follow Fill, as in Photoshop) and the light effects (Smart Glow,
  Rim Light, Volumetric Light, Lens Flare: at Fill 0 % only their light shows). Other filters
  above an effect work on what is shown. Same on every layer kind; on a Vector layer below Fill
  100 % Stroke and Color Overlay are drawn in pixels (so they keep their strength). Layer Opacity
  still fades everything.
- Why: Magnus (2026-12-09), agreed in a grill: he missed Photoshop's Fill 0 % trick (layer gone,
  effects stay); before, the stack baked effects with the pixels and Fill faded both.
- Files: `crates/doc/src/hr_fill.rs` (`keeps_fill`, `FILL_FREE_LIGHTS`, `Layer::fill_in_stack`,
  `Layer::drawn_fill`); `engine/src/cmd/fx_layer_cmds/hr_fill_split.rs` (shown track: `fade`,
  `add_light`, `style_stage_shown`); `smart_cmds/rendering.rs` `render_in` (second "shown" track
  next to the full one, own stage-cache keys, result = shown track); `fx_layer_cmds.rs`
  (`render_scratch` split out of `style_stage_in`); `hr_shown.rs` stamp includes Fill;
  `hr_vector_native.rs` `mark` (native only at Fill 100 %); `cmd.rs` setProps re-renders smart
  objects; `hr_sharp_view.rs` and `io/psd_export/document.rs` `bake` write Fill 100 % for baked
  renders. Compositor: every `layer.fill_opacity` read in `compose` (composite, cmyk, cmyk_split,
  native, native_lab, fx_cache, effects/composite) and `gpu` (fx, plan/planner) became
  `layer.drawn_fill()`.
- On sync: upstream code that reads `fill_opacity` in `compose`/`gpu` must read `drawn_fill()`
  instead (a plain `sed` over those crates); if upstream changes `render_in`, keep the shown track.
- Area: [docs/fork/live-effects.md](docs/fork/live-effects.md)

### Gradient chips stay inside their box (since 2026-12-09)
- Area: [docs/fork/vector-panels.md](docs/fork/vector-panels.md)
- What: a gradient in a Fill or Stroke chip (Properties › Appearance, the contextual task bar,
  the options bar, the toolbar's Fill/Stroke chips) is clipped to the chip's rounded box or
  circle, like a colour chip; before, the ramp was a square drawn past the rounded border.
- Why: Magnus (2026-12-09): "gradient thumbnail faller utenfor boksen sin flere steder".
- Files: `crates/ui-egui/src/widgets/color.rs` (`gradient_rounded`, new shared helper, exported in
  `widgets.rs`), `tools/hr_shape_paint.rs` (`ramp_of`, `paint_chip`), `// fork:` line in
  `tools/shape_paint_ui.rs` (`swatch`).
- On sync: if upstream changes `shape_paint_ui::swatch`'s gradient arm, keep the
  `gradient_rounded` call there.

### Transform panel (since 2026-12-17)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- Why: Magnus (grill 2026-12-10, changed 2026-12-17): a Blender-style Transform panel (2D only)
  with the layer's own Position, Rotation and Scale, which painting and other edits don't change,
  Properties was too full, so the transform fields left
  it entirely for their own window. Decisions: numbers are the layer's own transform; Scale X/Y
  linked by default; all layer kinds; a fixed pivot (Pivot X/Y + Center Pivot) the layer turns
  and scales around; Size W × H editable (sets Scale); Position from the top-left of the layer's
  artboard in the rulers' unit. Step 1 of 2 (2: Alt-drag the pivot on the canvas, several selected layers
  change relatively).
- Engine: `crates/engine/src/cmd/hr_placement.rs` (`read` → `Placement`, `layer.hrPlace`).
  Pixel layers use their kept original's map and `hrphoto:pivot` (an original is made on the first change). Other kinds use the stored pose
  (`hrphoto:pose`) plus `hrphoto:poseShape` (height scale, size at 100 %), in
  `crates/doc/src/hr_pose.rs` (`stored_shape`; `set_stored_pose` keeps the height's share on a
  uniform scale). `crates/engine/src/cmd/hr_pose.rs` keeps them with the picture.
- UI: `panels/hr_transform_panel.rs`; registered as a tab of the Properties group (`dock.rs`
  `Group::Properties` tabs, `panels/dock.rs` body, `panel_docking.rs` `PANELS` + icon), Window ›
  Transform (`menu_catalog.rs`), search aliases (`hr_labels.rs`). Properties lost its Transform
  section (`layer_props_ui.rs` `HR_TRANSFORM_IN_PROPERTIES`, still drawn in upstream's tests) and
  the X/Y/W/H readout (`properties.rs` `layer_controls`). `panels/hr_xform_props.rs` deleted: its
  Original line and Reset Transform moved to the panel, its W/H %/angle are Scale and Rotation.
  Linked Duplicate's Follow Position rows moved to the panel too.
- On sync: if upstream changes Properties' Transform section or `layer_controls`, keep them
  hidden; a new tab in upstream's Properties group shifts our tab index (`(Group::Properties, 1)`).

### Reset Transform and turned box (since 2026-12-09)
- Area: [docs/fork/transform.md](docs/fork/transform.md)
- Why: Magnus (2026-12-08): images remember their original size, but after a rotation the box
  went upright again, so he couldn't see how the image was turned, and there was no way back to
  the original. Agreed in a grill: name "Reset Transform" (search: Reset Image, Reset Rotation),
  keeps the centre, W/H/angle in Properties, the box follows the layer's turn, pixel layers and
  smart objects now (Vector layers and type later).
- Engine: `crates/engine/src/cmd/hr_orient_cmds.rs` reads where a layer's original lands (`of`:
  a pixel layer's `hr_xform` map, a smart object's placement and source box, cached per source),
  as W/H % and angle (`parts`). `layer.smartObjects.resetTransform` now also works on pixel layers
  with a kept original (renders afresh from the original, no loss); smart objects keep upstream's
  reset (`smart_cmds.rs` spec: `// fork:` enabled/run; `placing.rs` `reset_transform` made
  `pub(crate)`). New `layer.hrSetTransform` (scaleX/scaleY % of the original, angle) for the
  Properties fields, about the layer's centre.
- UI: Properties › Transform shows "Original: W × H px", W/H % (linked), angle and a Reset
  Transform button (`panels/hr_xform_props.rs`, one line in `layer_props_ui.rs`). Right-click
  menu offers Reset Transform on such pixel layers (`layer_menu_ui.rs`). Search aliases in
  `hr_labels.rs`.
- Turned box: Free Transform of a turned layer (no selection) opens along its own edges: the
  session's `rect` is the original's frame and `quad` its corners, so the options bar reads W/H/angle
  relative to the original, as Photoshop does for smart objects
  (`tools/transform_tool/hr_space.rs`; `TransformPreview::hr_space`; `begin.rs` begin/enter_warp,
  `draw.rs` texture_quad/texel_scale, `commit.rs` commit in document space). Warp first makes the
  box upright (`hr_space::flatten`, which also restarts the session's own undo steps). The Move
  tool's transform controls draw and hit-test as a quad (`canvas/transform_controls.rs`
  `transform_controls_quad` and `_q` functions; `canvas.rs` hover cursor).
- On sync: if upstream changes Free Transform's session (rect/quad meaning, commit) or the Move
  tool's controls, re-check these hooks; if upstream changes smart object Reset Transform, keep
  the fork enabled/run wrapper.

### Artboard row in Layers; new documents get only the Background (since 2026-12-08)
- Area: [docs/fork/artboards.md](docs/fork/artboards.md)
- Why: Magnus (2026-12-08): a new document got two layers (empty Layer 1 + the Background fill);
  he wants only the Background. The artboard row in Layers got highlighted by mistake when
  clicked; he wants it not selectable, and a double-click to open Artboard Size.
- New documents: with a background colour and the artboard model on, `file.new` drops the empty
  "Layer 1" from the new board (`crates/engine/src/cmd.rs`, `// fork:` in file.new). Transparent
  documents keep Layer 1 (nothing to paint on otherwise). Upstream's `new_artboard_document` is
  unchanged.
- Artboard row: the header line over Layers (`panels/hr_artboards.rs::layers_header`) and the
  board rows in All mode (`panels/layer_row.rs`, two `// fork:` lines) no longer select the board
  on click and have no selected highlight. Double-click selects the board's top layer (so it is
  the active board) and opens Image › Artboard Size (`image.canvasSize` with the dialog;
  `hr_artboards::size_dialog_actions`). Double-click no longer renames a board row.
- On sync: if upstream changes `file.new` or the row click/double-click code in `layer_row.rs`,
  keep the two fork checks.

Newest first.

### 2026-12-08: merged upstream fixes, round 1 (cherry-pick)

Magnus's plan (2026-12-08): for now, take hand-picked fixes that upstream **merged** on its `main`
(not open community PRs), a few rounds, only when he asks; stability is the goal. A full merge of
an upstream release tag comes later. A trial merge of upstream `main` (#22005, after v0.24.3) into
`experimental` gave ~457 conflicting files (98 modify/delete), because upstream moved its UI to
the craft UI framework (#15449) and split `crates/engine` into `engine-core`, `engine-paint` and
`engine-vector`. Before this round `main` was set to `experimental` (`ee71d4208`); the old `main`
is tag `stable-20261208-1958`.

Method: patch = `git diff <merge>^1 <merge>` without docs; `git apply --index`, else `-3`; for
later PRs remap `crates/engine-core/src/` to `crates/engine/src/`. One commit per PR, the PR
number in the commit body. When a fix collides with our own code, ours wins and the fix is
skipped (Magnus's rule). Reviewed: merged PRs up to **#22005**; the next round starts after it.

Taken (37):
- As-is: #5073, #8455, #8691, #9462, #9748, #9858, #10381, #10458, #10499, #10570, #10579,
  #10581, #10641, #11046, #11152, #11354, #11410, #11699, #11861, #12002, #12644, #13198, #13262,
  #13382, #13430, #13612, #13916, #14825, #15110, #15338, #15717, #16666.
- Hand-ported: #8750 (Merge Down keeps the lower layer's style live), #9059 (Pencil 1 px bends;
  a test module of another PR dropped), #14680 (Duplicate Image history and unsaved state),
  #17300 (Edit Contents closed unsaved discards), #19398 (pasted layers all selected).

Looked at, not taken (and why):
- Wanted, but build on upstream's new UI framework or a newer craft-libs pin: #13817 (GPU loss
  without a crash), #17007 (no freeze every 5 s from the agent link; the fix is in craft-libs),
  #16063 (fonts installed while running), #17101 (checkerboard line at the image edge), #16589
  (files dropped on Home). Revisit with the full merge.
- Performance tied to the new UI: #15496, #17143, #17149, #18385, #18386, #21703, #21704.
- Need the engine split or shared crates: #10643, #10644, #10663, #10805, #11082, #11197, #13421,
  #15626, #15727, #16149, #16420, #16531, #16532, #16550, #16894.
- Collide with our own Layers, brush or type changes: #12246, #13124, #13127, #12132, #19701.
- Photoshop-matching behaviour not needed now: #10678, #11871, #11874, #13613, #14286, #17104,
  #17584, #18252, #19403, #19405, #19478, #19484, #19729, #20961, #21945.
- Mac only (later): #21862.
- Everything else merged since v0.23.1 (grouped list, 715 PRs):
  `/mnt/project-files/upstream/upstream-prs-siden-v0.23.1.md` in the project files; mostly
  Photoshop-parity polish, tests, CI and internal moves.

### 2026-12-06: Camera Raw community fixes (cherry-pick)

- Went through the ~510 unmerged pull requests touching Camera Raw or raw decoding; ported the
  ones that fit our v0.23.1-based code. See "Camera Raw fixes" under Local changes.

### 2026-12-06: community bug fixes (cherry-pick)

- Went through the ~6,200 unmerged pull requests on storytold/photocraft; ported the bug fixes that
  apply to our code and that upstream `main` does not have. See "Community bug fixes" under
  Local changes for the list.

### 2026-12-04: base v0.23.1

- Created this repository from upstream tag `v0.23.1` (`45066c482`), full history.
- Nothing skipped.

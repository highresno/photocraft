# Guides, number fields and type

Slug: `guides-fields-text` · Code tag: `fork(guides-fields-text)` · Last reviewed: 2026-12-12

## What Magnus sees

- **New Bleed Guide.** View › Guides › New Bleed Guide… asks for a bleed (default 3 mm; a bare
  number is mm, other units and sums work) and a colour (the guide colour boxes, magenta by
  default), then adds four guides that far in from each edge of the active artboard in one undo
  step ("New Bleed Guides"). The board edge is the outer bleed edge; the guides mark the trim.
  The last values come back next time, also after a restart. (UPSTREAM.md › New Bleed Guide)
  A PDF saved from the artboard then tells the printer where to cut (TrimBox) and how far the bleed
  goes (BleedBox). (UPSTREAM.md › Guides and bleed in PSD and PDF)
- **PDF Options.** Save As, Save a Copy and Artboards to PDF ask for a Preset (PDF/X-4, PDF/X-1a,
  Proof, saved ones), Artboards, Scale, PPI (of the written file, whatever the scale), Bleed, Standard,
  Color Profile and Compression, and show the resulting size. (UPSTREAM.md › PDF Options)
- **Guides in PSD.** Own colours and each guide's artboard are saved and read back.
- **Guide colours as boxes.** New Guide, Edit Selected Guides, New Guide Layout and New Bleed
  Guide show Color as a row of boxes (the nine guide colours, then "+" for Custom… which opens
  the Color Picker); the chosen box is ringed. (UPSTREAM.md › Guide colours as clickable boxes)
- **New Guide counts from the active artboard.** New Guide's and Edit Selected Guides' Position
  is measured from the rulers' zero point of the active artboard (its corner, or where the zero
  point was dragged), and % is of that board, as the rulers show it. A guide dragged from a ruler
  lands where it is dropped. (UPSTREAM.md › The active artboard is the canvas)
- **Double-click a guide** with the Move tool: it is selected and Edit Selected Guides opens. The
  guide's right-click menu ends with "Guide Preferences…". (UPSTREAM.md › Double-click a guide to
  edit it)
- **Math in every number field.** `+ - * / ^`, brackets and units everywhere a number is typed;
  an unfinished entry reads as what was typed so far (`1024-` is 1024, `(2+3` is 5). New Guide's
  Position and the Bleed field use the same parser. (UPSTREAM.md › Math in every number field)
- **Point/paragraph toggle.** Right-click on a text layer (Type tool, Path Selection or Direct
  Selection arrow) shows "Convert to Point Text" or "Convert to Paragraph Text" right under Edit
  Type…; the contextual task bar for a text layer has the same toggle. (UPSTREAM.md ›
  Point/paragraph text toggle)
- **Text Weight.** Properties › Character has a Weight slider (100–900) under Style for every font;
  fonts without a Weight axis get their letter shapes made thinner or thicker, and the letters move
  so the gaps stay. Works on the selected letters. (UPSTREAM.md › Text Weight and Stroke)
- **Text Stroke.** Under Weight: a stroke width, and once above 0 its colour, Position and Corners.
  Width and colour per selected letters, position and corners per layer; an Outside stroke is drawn behind all letters.
  (UPSTREAM.md › Text Weight and Stroke)
- **Grid overlays.** A small arrow beside Properties › Rulers & Grids › Grid opens the Grid
  popout. Grid (Ctrl+') still shows or hides everything chosen there. Grid: Spacing (the
  Preferences grid, as before), Divided (N × M equal cells, 2–24) or Off. Composition: Rule of
  Thirds, Diagonal, Golden Triangle, Golden Ratio (phi grid), Golden Spiral, Center Cross, Corner
  Diagonals, several at once, with a turn button for the ones that have orientations. Frame:
  16:9, 9:16, 4:5, 1:1, 4:3, 1.85:1, 2.39:1 or Custom, centred and as large as fits, with Dim
  Outside. Safe Zones: Action and Title, Classic 90/80 % (default), EBU R 95 93/90 % or Custom;
  they follow the frame when one is set. Social Media (9:16): TikTok, Instagram Reels or YouTube
  Shorts, approximate covered margins you can adjust, drawn only on a 9:16 frame or artboard.
  Overlay Image: any picture (PNG with transparency for templates) stretched over the frame
  with its own opacity, kept inside the file. Look: one colour each for composition (and the
  divided grid), safe/social zones and the frame, line opacity, Dashed. Everything is drawn on
  every artboard, never in exports. (UPSTREAM.md › Grid overlays)
- The overlays are saved with the file. Changing them is not an undo step and does not make the
  file unsaved (they are saved with the next save); undo never takes them back.
- The Crop tool's overlay menu (and O) has the same list, Center Cross and Corner Diagonals
  included.
- **px | mm.** The canvas info pill shows the active artboard's size in px and mm, a px | mm switch
  and the DPI (click: Image Size). Rulers, guides, positions, sizes, corner radii, stroke widths
  and the grid follow it; brushes, feather, effects and type do not. Each file remembers its unit;
  files without one open in px. (UPSTREAM.md › Pixels or millimetres per file)
- Search (Ctrl+Space) finds these by other apps' names: Bleed, Trim Marks, Area Type, Point
  Type, Text Box, Edit Guide, Rule of Thirds, Safe Margins, Title Safe, Crosshair, Phi Grid,
  Fibonacci Spiral, Aspect Ratio Guide, Passepartout, TikTok Safe Zone, Custom Overlay…

## Why

- 2026-12-05, Magnus prepares print files and wants the trim lines for a given bleed in one go.
- 2026-12-05, one click on a colour box beats opening a list; he edits single guides far more
  often than their preferences.
- 2026-12-05, he types sums in any box, like Illustrator/Figma, and must never get an error
  halfway through typing.
- 2026-12-07, a quick point/area type toggle on text layers.
- 2026-12-23, Magnus (grill): change the thickness of any text easily, in Properties only, per
  selected letters; gaps between letters stay. Outlines on live text as in his Create prototype;
  the Stroke effect stays beside it.
- 2026-12-18, Magnus (research + grill): Grid gets the overlays video people, designers and
  photographers use (thirds, safe zones, frames, social zones, golden guides, template image).
  Decisions: arrow beside Grid; saved per file; Classic safe zones by default; one colour per
  group; template image inside the file; same list in Crop; same overlays on every artboard;
  social zones built in and adjustable; O stays Dodge outside Crop; no unsaved mark, no undo.
- Must keep working: every new number field takes math; the bleed follows the active artboard
  (the artboard is the canvas, see [artboards.md](artboards.md)).

## How it works

- **Bleed.** Engine command `view.newBleedGuide` `{"bleed", "color"}` (`edit_cmds.rs`
  `new_bleed_guides`): bleed in mm (number, or text read by `Unit::eval_length` with mm as the
  bare unit), converted at the document resolution, measured in from `hr_canvas::rect` (the
  active artboard, or the document canvas with the artboard model off). One `s.edit` step; a
  guide already at the spot is not doubled; the colour goes through `guide_color` like New
  Guide. `hr_canvas::settle_guides` then gives the four guides to the active board. The dialog
  (`dialogs/hr_bleed_guide.rs`) is an ordinary command dialog (`__hrBleedGuide` mark): it reads
  the field with the number-field parser (`in_mm`) and sends a number, or the text when that
  parser can't read it (a percentage), and keeps the last values in a static (`LAST`, not saved).
- **Bleed in PDF.** The command puts its guides with `Guides::hr_place` and marks them
  (`GuideBoard::bleed`, saved in `.imagine`). `doc/src/hr_bleed.rs` `trim` turns a board's marks into
  a trim line (one guide at the same distance from every edge, else `Uneven`); `io/src/pdf/hr_output.rs`
  writes it on the page, for Save As PDF and Artboards to PDF. Crop marks are left out on purpose.
- **PDF Options.** `dialogs/hr_pdf_options_ui.rs` holds the save while its window is up (as JPEG
  Options does) and reads its size line from the same `io/src/pdf/hr_output.rs` `sheet` that writes
  the page. `dialogs/hr_pdf_form.rs` has the choices and presets (kept in `prefs.dialogs` as
  `hrPdfPresets` and `hrPdfOptions`, written like a recorded save step). A new choice is a field of
  `PdfPage`, a key in engine `file_cmds/hr_pdf_page.rs`, a field of `Form` and a row in the window.
  Colours go through `io/src/pdf/hr_ink.rs`; PDF/X's rules are in `hr_standard.rs`. Bleed outwards
  would be a larger `region` in `hr_output::lay_out`. To remove it: drop those six files and the
  `pdf_page` fields. Tests: `engine/tests/hr_pdf_print.rs` (`HR_PDF_OUT=<folder>` keeps the files for
  other programs). Limits: 1:1 to 1:1000, 300000 px a side, about 6 GB of memory.
- **Guides in PSD.** `io/src/hr_guide_boards.rs` (each board's list) and
  `io/src/guides_map.rs` `fresh_resources` (colours). Tests: `engine/tests/hr_bleed_export.rs`.
- **Colour boxes.** One widget, `new_guide_ui::color_swatch_row` → `SwatchPick` (Preset / Custom),
  used by New Guide, Edit Selected Guides (same dialog), New Guide Layout (`guide_layout_ui.rs`
  `preset_for` maps `#rrggbb` back to a box) and New Bleed Guide. The colours are the engine's
  `edit_cmds::GUIDE_COLORS`.
- **Double-click.** `canvas.rs` `Tool::Move` double-click arm: `rulers::guide_at` →
  `guide_select::select` → `menus::invoke(GUIDE_EDIT)`. `GUIDE_MENU` gains Guide Preferences….
- **Math.** `widgets/numeric_expression.rs`: `parse_with_units` tries the text as typed
  (`strict`), then `completed` (trailing operators and `(` dropped, open brackets closed, at most
  32). Fields built on `widgets/fields.rs` get it automatically; a plain egui `DragValue` needs
  `.custom_parser(crate::widgets::parse_num)`. New Guide's Position is evaluated in the UI first
  (`new_guide_ui::evaluated`, ruler unit, % of the document's width/height) and falls back to
  the engine's own reading (`engine_text`).
- **Point/paragraph.** Upstream's commands `type.convertToPointText` /
  `type.convertToParagraphText`; the fork only moves the row (`type_layer_menu!`), opens the type
  menu for the two arrow tools (`type_layer_at`) and adds the bar buttons (`hr_context_bar`
  `TYPE`, owned by [menus-prompts.md](menus-prompts.md)).
- **Text Weight and Stroke.** `type.setStyle` keys `thickness`, `strokeWidth`, `strokeColor`
  (letters), `strokePosition`, `strokeCorners` (layer); `"colorTarget":"stroke"` makes the Color
  Picker's `color` the stroke's. Weight: `render::weighted` moves each glyph's outline
  (`hr_weight`), for the raster, the outlines and the advance alike. Stroke: `render/hr_stroke.rs`
  covers the outline with boxes and joins of one winding, so wide strokes get no holes; outside
  strokes are painted before all fills, centre and inside ones after (inside cut to the letter).

- **Grid overlays.** Data `photocraft_doc::hr_overlays::Overlays` on `Document::hr_overlays`
  (fractions of the frame; `sanitized` clamps file and command values). Saved in the native
  manifest (`DocM::hr_overlays`, the image as blob `hr_overlay_image`). Engine commands
  `cmd/hr_overlay_cmds.rs` change it with `Arc::make_mut` and `view_revision`, no `s.edit`
  (no history, revision unchanged so the file stays clean); undo, redo, rollback, Step Backward
  and history jumps call `carry_overlays`, so a restored state keeps the current overlays.
  Drawing: `rulers::draw_grid` calls `canvas/hr_overlays.rs` `draw_board` per artboard; the
  composition lines are `crop_overlay::guides` (one geometry for Crop and Grid). Popout:
  `panels/hr_overlays_popout.rs`, its edits as `view.overlays.set` patches and the toggle
  commands; Choose Image… is a file picker then `view.overlays.image`.

- **px | mm.** `hr_units.rs` `sync` (once a frame, from `prefs_ui::tick`) keeps upstream's setting
  `unitsAndRulers.rulers` and the shown file's `Document::hr_unit` equal: a file that comes up
  gives the setting its unit, a changed setting is written to the file (no history, not unsaved).
  Readers use the setting as before. `widgets/hr_length.rs` `length_field` / `length_text` show a
  px value in that unit; `grid_in` swaps the grid's spacing. `sync` is off in tests.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/dialogs/hr_bleed_guide.rs` - New Bleed Guide dialog.
  - `crates/text/src/hr_weight.rs`, `crates/text/src/render/hr_stroke.rs`,
    `crates/engine/src/cmd/hr_text_look.rs`, `crates/ui-egui/src/tools/type_tool/hr_text_look_ui.rs`
    - text Weight and Stroke (their hooks: UPSTREAM.md › Text Weight and Stroke).
  - `crates/doc/src/hr_overlays.rs` - Grid overlays data.
  - `crates/engine/src/cmd/hr_overlay_cmds.rs` - `view.overlays.*`, `view.overlay.*` commands.
  - `crates/ui-egui/src/canvas/hr_overlays.rs` - drawing.
  - `crates/ui-egui/src/panels/hr_overlays_popout.rs` - the Grid popout.
  - `crates/ui-egui/src/hr_units.rs`, `crates/ui-egui/src/widgets/hr_length.rs` - px | mm.
  - `assets/icons/crop-overlay-center.svg`, `crop-overlay-center-diagonal.svg`.
- **Hook points in upstream files** (`git grep -n "fork(guides-fields-text)"`):
  - `crates/engine/src/cmd/edit_cmds.rs` - `new_bleed_guides` and its `spec!` after `view.newGuide`.
  - `crates/ui-egui/src/dialogs.rs` - `hr_bleed_guide::owns`, `open_command_dialog` arm, `pub mod
    hr_bleed_guide`; `fork_command_body` / `fork_confirm_command` are shared with colour
    (`fork(colour, guides-fields-text)`).
  - `crates/ui-egui/src/lib.rs` - `pub use dialogs::hr_bleed_guide`.
  - `crates/ui-egui/src/menu_catalog.rs` - View › Guides › New Bleed Guide… row.
  - `crates/ui-egui/src/menus/view_cmds/dispatch.rs`, `menus/view_cmds/dialogs.rs` - route the
    command to its dialog.
  - `crates/ui-egui/src/dialogs/new_guide_ui.rs` - `SwatchPick`, `color_swatch_row`, the Color row,
    `evaluated`, `engine_text`, `params`.
  - `crates/ui-egui/src/dialogs/guide_layout_ui.rs` - `preset_for` (replaced `color_options`),
    the Color row.
  - `crates/ui-egui/src/canvas.rs` - double-click a guide.
  - `crates/ui-egui/src/canvas/canvas_tool_menu.rs` - Convert row near the top of
    `type_layer_menu!`, arrows in `type_layer_at`, Guide Preferences… in `GUIDE_MENU`.
  - `crates/ui-egui/src/widgets/numeric_expression.rs` - `strict`, `completed` and the fallback.
  - `.custom_parser(parse_num)` added on upstream DragValues: `prefs/prefs_ui/graphics.rs` (RAM
    limit), `prefs/prefs_ui/fields.rs` (percent), `dialogs/jpeg_options_ui.rs` (quality),
    `dialogs/file_ui/web_preview.rs` (zoom), `tools/vector_ui/options.rs` (arrowheads). (The UI
    Brightness / Layer Stripes box in `prefs_ui/appearance.rs` has it too; that file is shell's.)
  - Tests: `widgets/tests.rs` (unfinished entries), `numeric_expression.rs` tests (`2+`, `(2*3`
    left the reject list), `canvas/guide_select/tests.rs` (double-click),
    `dialogs/guide_layout_ui/tests.rs` (colour boxes), `canvas/canvas_tool_menu/type_layer_menu_tests.rs`
    (row order, arrow tools).
- **Data and settings**: no doc or `.pcraft` fields of its own (bleed guides are ordinary guides;
  their board link is artboards' `Guides::hr_boards`). New Guide keeps upstream's remembered
  values (`prefs.dialogs["view.newGuide"]`, its `positionPx` counted from the ruler zero since
  2026-12-12); the bleed dialog keeps its last values in `prefs.dialogs["view.newBleedGuide"]`
  (`bleed`, `color`, `customColor`).
- **Grid overlays hooks**: `doc/src/lib.rs` (`hr_overlays` field, `Document::new`),
  `format/src/manifest.rs` + `convert.rs` (save/load), `engine/src/cmd.rs` (mod),
  `cmd/hr_registry.rs`, `session/history.rs` (`carry_overlays` + 3 calls), `session.rs`,
  `lib.rs` (re-export), `history_options_cmds.rs`, `history_select_cmds.rs`,
  `layer_multi_cmds/damage.rs` (field ignored), `ui-egui/src/canvas.rs` (mod),
  `canvas/rulers.rs` (`draw_grid`), `panels.rs` (mod), `panels/doc_props_ui.rs` (arrow, Choose
  Image), `tools/crop_overlay.rs` (Center, CenterDiagonal), `icon_data.rs`, `hr_search.rs`
  (INTERNAL rows, PLACES row, `invoke` arm).
- **Shared maps**: `hr_labels.rs` FEATURES rows for `view.newBleedGuide`,
  `view.editSelectedGuides`, `type.convertToPointText`, `type.convertToParagraphText`;
  `GLOSSARY.md` rows Bleed Guide, Guide colour boxes, Math in number fields, Point Text /
  Paragraph Text; `COMPONENTS.md` rows Number field (math allowed), Row of guide colour boxes.
  Grid overlays: FEATURES rows `view.show.grid`, `view.overlay.*`, `view.overlays.*`;
  GLOSSARY row Grid overlays; COMPONENTS row Composition guide geometry.

## Depends on / used by

- Needs [artboards.md](artboards.md) (`hr_canvas::rect`, guides per board) and the Color Picker
  from [colour.md](colour.md) (Custom… box). The point/paragraph bar buttons live in
  [menus-prompts.md](menus-prompts.md)'s context bar.
- Every number field in the app (all areas) uses the math parser; removing it only brings back
  upstream's stricter parser.

## Removing it entirely

1. Delete `dialogs/hr_bleed_guide.rs`; remove its `owns`, `open_command_dialog` arm, `pub mod`,
   `pub use`, menu catalog row, the two `view_cmds` arms and the bleed part of
   `fork_command_body` / `fork_confirm_command` (keep colour's part).
2. Remove `new_bleed_guides` and its `spec!` from `edit_cmds.rs`.
3. Revert `new_guide_ui.rs` and `guide_layout_ui.rs` hooks to upstream's dropdown (`color_options`)
   and upstream's `params` (first-number unit, engine evaluates).
4. Revert the `canvas.rs` double-click arm and `GUIDE_MENU`'s last two rows.
5. Revert `type_layer_menu!`'s order and `type_layer_at`'s `arrow` line; fix the menu tests.
6. Revert `numeric_expression.rs` to upstream (`strict` body inline, no `completed`) and put "2+",
   "(2*3" back in its reject list; drop the unfinished-entry block in `widgets/tests.rs`. The
   `custom_parser` lines can stay (harmless) or go.
7. Grid overlays: delete its own files, the `hr_overlays` field and manifest fields, the
   `carry_overlays` calls, the `draw_grid` block, the arrow in `doc_props_ui.rs`, the two crop
   overlay variants and icons, and the `hr_search` rows (files saved with overlays still open:
   the manifest field is ignored when unknown).
8. Text Weight and Stroke: delete the four own files, the `CharStyle` and `TextLayer` fields, the
   manifest field and the tagged hooks (files saved with them open without them).
9. Remove the FEATURES, GLOSSARY and COMPONENTS rows and the UPSTREAM.md entries; check
   `git grep "fork(guides-fields-text)"` is empty and `cargo check -p photocraft-engine -p
   photocraft-ui-egui`.

## Building on it

- A new number field: use `widgets/fields.rs`, or add `.custom_parser(crate::widgets::parse_num)`
  to a plain `DragValue`; a text field that means a length uses
  `numeric_expression::parse_with_units` with `Units` (see `hr_bleed_guide::in_mm`). Never a new
  parser.
- A new guide-making feature (margins, columns, safe area): a command next to `new_bleed_guides`
  that measures from `hr_canvas::rect`, colours via `guide_color`, one `s.edit`; its dialog
  reuses `color_swatch_row`.
- A guide colour choice anywhere: `color_swatch_row`, never a dropdown.
- A new overlay: a field on `Overlays` (with a default and a clamp in `sanitized`), its drawing
  in `draw_board`, its row in the popout, a toggle command if it is on/off (Search finds it), a
  FEATURES row with other apps' names. A new composition guide: a `CropOverlay` variant (Crop
  and Grid both get it).
- Update this file, its UPSTREAM.md entry, the FEATURES aliases and GLOSSARY in the same commit.

## On upstream sync

- Keep the New Bleed Guide catalog row after New Guide Layout…; move the dialog arms if upstream
  reshapes command dialogs.
- If upstream changes the guide dialogs' Color rows, keep the box row; new `GUIDE_COLORS` appear
  as boxes automatically.
- Keep double-click → `view.editSelectedGuides` and the Guide Preferences… row.
- Keep the "as typed, then completed" fallback if upstream changes the parser; new upstream
  `DragValue`s get `custom_parser(parse_num)`.
- Keep the Convert row after Edit Type… and the arrow tools in `type_layer_at`.

## Known weaknesses

- Bleed guides never get tidied: a second bleed leaves the old four; there is no "bleed" kind of
  guide or bleed preview outside the board. (Report item 2.)
- New Bleed Guide's dialog: the bleed is always mm, whatever the ruler unit (on purpose: print).
- `color_swatch_row` uses fixed sizes (6 px gap, 18 px box) and black/white ink for "+".
- No engine test for `view.newBleedGuide` yet (cloud runs cargo check only).
- Grid overlays: tests written but not run in the cloud (check only). Social margins are
  third-party estimates. The popout opens from Search only when Properties shows Rulers &
  Grids. Opening the popout from Search while Properties is hidden waits until it is shown.

## History

- 2026-12-05: New Bleed Guide, guide colour boxes, double-click a guide, math in every number field.
- 2026-12-07: point/paragraph toggle in the type layer menu and context bar.
- 2026-12-12: area review: tags, this page; bleed guides follow the active artboard; Bleed field
  takes math like every number field; Search aliases.
- 2026-12-12 (fix round J1): New Guide / Edit Selected Guides count from the active artboard's
  ruler zero, % of the board (`hr_canvas::guide_zero`; `"absolute": true` for ruler drags and
  ⌥-click turns); the Bleed dialog remembers its values across restarts.
- 2026-12-18: Grid overlays (popout beside Grid, saved per file, shared with Crop).
- 2026-12-23: text Weight for every font, text Stroke, the Faux Bold button gone.
- 2026-12-25: convert to Vector keeps letters inside letters, such as Ø, © and ®, and underlines
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: the text bar and the Character fields fit, and a new text stroke is visible
  (UPSTREAM.md › Fixes from the full app test).

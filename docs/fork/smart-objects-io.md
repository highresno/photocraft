# Smart Objects, import and export

Slug: `smart-objects-io` · Code tag: `fork(smart-objects-io)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Imagine files by default.** Save / Save As on a new document, or on a file whose format
  can't keep everything, suggests `.imagine`; "Imagine (*.imagine)" is first in the Save As list.
  A PSD still saves back to its PSD. (UPSTREAM.md › Photo files by default)
- **`.imagine` files with a build stamp.** Old `.pcraft` files open; Save on one writes
  `name.imagine` and moves the `.pcraft` to the Recycle Bin (toast). Each save records the build
  that created and last saved the file; File Info › Imagine Build shows it, a file from a newer
  build gives a toast on open, PSDs carry it in `xmp:CreatorTool`. (UPSTREAM.md › Imagine files
  (.imagine) with build stamp)
- **Paste of vector art from other apps never asks.** SVG (Vector, Illustrator, Figma, or SVG
  code copied as text) pastes as one Vector layer of editable shapes, centred on the active
  layer's artboard, else in the view; one undo step. Art without shapes, or PDF-only art
  (Illustrator), goes in as a Smart Object. (Vector art into Photo as a Smart Object; Edit SVG
  Smart Objects in Imagine)
- **Edit › Paste Special › Paste as Smart Object** places the clipboard's SVG (or PDF) as an
  embedded "Vector Smart Object" that stays sharp at any size. Search: Paste as Vector Smart Object.
- **Paste › Shape / Path of logos** (automation `edit.paste {"as":"shape"|"path"}`): several
  shapes, groups and clip paths are accepted; same look joins into one shape, different looks
  become a "Pasted Shapes" group; a real clip becomes a vector mask. (Paste vector logos as Shape
  or Path)
- **Edit Contents (double-click) of a Vector Smart Object**: SVG opens in a new Imagine tab with
  its shapes in one Vector layer ("Vector 1"); Save or closing the tab writes it back **as SVG**
  and updates every instance, one undo step. AI/PDF/EPS open in Illustrator straight away; without
  Illustrator the dialog asks for another application. The retired Vector app is never offered.
  When Illustrator saves an AI or PDF, Imagine reads it itself and updates the layer: plain
  shapes stay sharp vectors, anything else (images, gradients, text) shows as a 300 dpi picture.
  EPS needs the old Vector CLI; without it the status bar asks to save with PDF compatibility.
  (Smart Object previews without Vector)
- **Copy also goes to After Effects.** The same Copy adds an After Effects shape plan
  (`Imagine.AEShapes`) that the Vector Paste panel in AE (highresno/vector-paste) builds as shape
  layers in the same place and stacking. (Copy vector art for After Effects)
- **Copy gives other apps editable vectors.** Copy (and Copy Full Layers) of vector shapes,
  Vector layers or groups of shapes puts SVG and PDF on the Windows clipboard next to the picture.
  With a path tool and a path selected, Copy copies the path as one vector shape (Pen's Fill and
  Stroke) and Paste puts it inside the active Vector layer. (Copy vector art; Copy and paste paths
  as vector shapes)
- **Copy is what the canvas shows; Copy Full Layers (Ctrl+Alt+C) is everything.** Copy of several
  layers, a group or a layer without pixels gives what they show in place (cut at the artboard,
  groups' opacity applied, hidden stays hidden). Copy Full Layers keeps art past the board edge.
  Both are in Edit and the layer right-click menu. (Copying layers copies what the canvas shows;
  Copy Full Layers)
- **File › Export › Export Vector (SVG, Illustrator)…**: format, preview with Show Vector / Show
  Images toggles, and Vector / Image / Omit per top-level layer (Vector greyed with the reason).
  Vectors stay vectors (solid paint, linear/radial gradients); the rest goes in as placed images;
  vector Smart Objects unpack into real paths; artboards become clipped groups. The Layers panel
  marks a vector this export would write as an image with a small picture icon. Saving a copy
  as `.svg`/`.ai` writes the defaults. Search: Export SVG, Save as AI. (Vector export; Smart
  Objects unpack on vector export)
- **Convert to Smart Object with effects asks where they go**: Keep on Smart Object / Move
  Inside, as a menu card at the pointer; "Don't ask again" sets Preferences › General › Effects
  When Converting to Smart Object. (Effects on Convert to Smart Object)
- **Sharp type and shapes in scaled-up Smart Objects**: above 100 % the contents are drawn
  again at the new size, so type and shapes stay crisp; effects inside are not run again (their
  finished picture is magnified), except shadow/glow/outside stroke around type, drawn sharp.
  (Sharp type and shapes in scaled-up Smart Objects)
- **Convert to Layers keeps the Effects**: the contents always land in a group named after the
  Smart Object; its Effects move to an Adjustment Layer clipped to the group. Search: Unpack Smart
  Object. (Convert to Layers keeps the Effects)
- **PSD round trip of Imagine-only layers** (shared with live-effects): a layer Photoshop can't
  show is written as its pixels plus a private `phLy` block holding the real layer, which Imagine
  restores on open unless the PSD's layer was changed elsewhere.
- **Old animated files** open as still pictures with every drawing kept: `doc/hr_still.rs`, called
  first in `Session::add_document`; masks of other frames in `format/convert.rs` (UPSTREAM.md › No
  animation).

## Why

- 2026-12-05: Illustrator → Photoshop workflow between Vector/Illustrator and Photo: paste as a
  sharp Smart Object, double-click to edit, save, see the change. Export that keeps vectors as
  vectors and shows before export what gets rasterised.
- 2026-12-06: Photo (Imagine) is his main workflow; `.pcraft` is the default work file, PSD only
  for print shops, clients and After Effects.
- 2026-12-07: "never ask on paste": SVG always pastes as Vector; Smart Object only through Paste
  Special. Imagine is his vector app, so SVG Smart Objects are edited in Imagine, not in Vector.
- 2026-12-08: Copy should give what the canvas shows; Copy Full Layers for the whole element.
- 2026-12-09: "Paths må kunne kopieres og limes inn på et vector layer".
- Must keep working: SVG Smart Objects stay SVG after editing; nothing is lost silently on
  export (a layer that can't be vector says why); Paste never opens a dialog.

## How it works

**Paste.** The interactive Edit › Paste (`menus/invoke.rs`) reads the OS clipboard, then
`smart_svg_ui::offer_paste_as` (`paste_as.rs::offer`): when the clipboard holds SVG/PDF from
another app (and no newer copy made in Imagine) it runs `edit.paste {"as":"vector","center"}`
(engine `vector_clipboard.rs` › `hr_multi::vector_layer`), falling back to `place_smart` when
there are no shapes. `paste_as::intercept` handles `edit.paste {"as":"smartObject"}` and Paste
as Smart Object (`app.place_bytes_with`, the upstream Place path). The shell lists `vector` as a
valid `as` (`app/commands.rs`). Windows clipboard readers: `apps/photocraft/src/services.rs`
`windows_registered_clipboard` (`image/svg+xml`, `Portable Document Format`).

**Copy.** Engine `edit_cmds.rs` `copy` (the `(None, Some(_))` arm renders `shown_in_place`),
`copy_full` (`edit.copyFullLayers`), `hr_path_copy.rs` (`path.hrCopy`, uses
`vector_cmds::new_fill_stroke`); paste of a shape into an active Vector layer is the fork line in
`paste_layers`. UI: `app/commands.rs` after a successful copy calls `hr_vector_copy::after_copy`
(Copy, Copy Full Layers) or `hr_path_clipboard::after_copy` (`path.hrCopy`); both end in
`hr_vector_copy::add_document` → `io::hr_vector_export::{export_svg, export_ai}` →
`services.clipboard_add_vector` (`windows_add_clipboard`). `hr_path_clipboard::intercept` turns
⌘C into `path.hrCopy` when a path tool has a path selected.

**Edit Contents.** Upstream's flow (`smart_svg_ui.rs` intercept → editor-choice `Pending` →
`confirm` → `ExternalSvgSession`, polled and written back with `layer.smartObjects.updateSvg` /
`updateVectorSource`) is kept. Fork: SVG returns early so the engine's internal editor runs
(`smart_cmds/contents.rs` `edit_contents` builds one Vector layer via
`vector_clipboard::hr_vector_layer_of`; `commit_child` writes SVG back with `export_svg`);
AI/PDF/EPS go to `open_preferred` (Illustrator, else the dialog on "Other application"). The
watcher (`external_svg.rs`) turns each save into a display SVG with
`vector_conversion::render_preview`: PDF and PDF-compatible AI through
`io::hr_pdf_preview::svg` (craft-pdf: `pdf_editable::page` shapes when the page has only painted
paths, else a transparent raster; written by `hr_vector_export::export_svg`, wrapped page-sized
in CSS px); EPS / PostScript-only AI through `vectorcraft-cli` when installed (`needs_cli`).

**Export Vector.** `io/src/hr_vector_export.rs`: `rows` (per layer: effective choice, why not
vector, forced reason), `preview`, `export_svg_with`, `export_ai_with` (one PDF page through
`pdf.rs::hr_vector_page`), `image_reason` (Layers panel icon). `io/src/lib.rs` routes `.svg`/`.ai`
in `export_stages_with_renderer` to the defaults. Engine `hr_smart_unpack.rs` replaces vector
Smart Objects by placed shape groups (`unpack`, via `smart_cmds::display_source`) before rows and
export. UI window `hr_vector_export_ui.rs` (state in a static, preview cached by doc revision).

**Convert to Smart Object with effects.** Engine `smart_cmds/hr_fx_outside.rs` (`take`/`put`,
`convert_has_effects`, `has_movable_effects`) hooked into `placing.rs::convert` by
`{"effects":"outside"|"inside"}`. UI `dialogs/hr_smart_fx_prompt.rs` (the shared `hr_menu_prompt::card`,
`intercept` from `menus/invoke.rs`, `show` from `smart_svg_ui::show`, pointer anchor from
`panels/layers.rs`); pref `general.smartObjectEffects`.

**Default save format.** `app/files.rs` suggested extension (`pcraft`), `SAVE_FILTERS` order in
`apps/photocraft/src/services.rs`.

## Files

- **Own files** (delete on removal):
  - engine: `src/hr_smart_unpack.rs`, `src/hr_ae_shapes.rs` (+ `_tests.rs`), `src/cmd/vector_clipboard/hr_multi.rs`,
    `src/cmd/edit_cmds/hr_path_copy.rs`, `src/cmd/smart_cmds/hr_fx_outside.rs`.
  - engine hooks: `cmd/smart_cmds/unpack.rs` (`unpacked`: always a group, Effects on a clipped
    Adjustment Layer), `cmd/fx_layer_cmds.rs` (`effect_layer` pub(crate)),
    `cmd/smart_cmds/hr_sharp_contents.rs` (own file) + `smart_cmds/rendering.rs` (`place` block).
  - io: `src/hr_vector_export.rs`, `src/pdf_import/hr_pdf_preview.rs`; shared with
    live-effects: `src/hr_psd_layers.rs`.
  - doc: `src/hr_builds.rs`; engine: `src/cmd/file_cmds/hr_build_stamp.rs`; ui-egui: `src/hr_file_format.rs`
    (.imagine extension and build stamp; hooks listed in UPSTREAM.md › Imagine files (.imagine)).
  - ui-egui: `src/smart_svg_ui/paste_as.rs`, `src/hr_vector_copy.rs`, `src/hr_path_clipboard.rs`,
    `src/hr_vector_export_ui.rs`, `src/dialogs/hr_smart_fx_prompt.rs`.
- **Hook points in upstream files** (`git grep -n "fork(smart-objects-io"`):
  - engine: `lib.rs` (`mod hr_smart_unpack`), `cmd/edit_cmds.rs` (`shown_in_place`, copy arm,
    `copy_full` + spec, paste into Vector layer, `hr_path_copy` mod), `cmd/hr_registry.rs`
    (`hr_path_copy_specs`), `cmd/vector_clipboard.rs` (Mode::Vector, `hr_vector_layer_of`,
    `hr_multi` calls), `cmd/vector_cmds.rs` + `vector_cmds/shape.rs` (`new_fill_stroke`
    pub(crate)), `cmd/smart_cmds.rs` (mods, `display_source`), `smart_cmds/contents.rs`
    (Vector layer, SVG write-back), `smart_cmds/placing.rs` (effects outside),
    `prefs.rs` + `prefs/validate.rs` (`SmartObjectEffects`), `shell_commands.rs`
    (`file.export.hrVector`, `edit.pasteSpecial.hrPasteAsSmartObject`); tests in
    `edit_cmds/tests.rs`.
  - io: `lib.rs` (mod, svg/ai export, `pub use pdf_import::hr_pdf_preview`), `pdf.rs`
    (`hr_vector_page`), `pdf_import.rs` (`pub mod hr_pdf_preview`); `psd_export/document.rs`
    and `psd_import.rs` lines tagged `fork(live-effects, smart-objects-io)`.
  - ui-egui: `lib.rs` (mods), `app/commands.rs` (path copy intercept, `vector` paste mode,
    after-copy SVG/PDF), `app/files.rs` (default `.pcraft`), `app/frame.rs` (Export Vector
    window), `file_open.rs` (`place_bytes_with` crate-visible), `services.rs`
    (`ClipboardAddVectorFn`, `clipboard_get_pdf`, `clipboard_add_vector`), `smart_svg_ui.rs`
    (paste hooks, SVG to the internal editor, `open_preferred`, no VectorCraft choice),
    `smart_svg_ui/browser.rs` (stubs), `menu_catalog.rs` (Export Vector, Copy Full Layers, Paste
    as Smart Object rows), `menus/invoke.rs`, `menus/state.rs`, `dialogs.rs`,
    `panels/layer_menu_ui.rs` (Copy / Copy Full Layers rows), `panels/layer_row_ui.rs`
    (`VectorAsImage` icon), `panels/layers.rs` (prompt anchor), `prefs/prefs_ui/fields.rs`
    (labels), `input/shortcut_dispatch/tests.rs`, `app/clipboard_tests.rs`, `smart_svg_ui/tests.rs`
    (`.svg` after save-back).
  - apps/photocraft: `services.rs` (`SAVE_FILTERS` order, Windows clipboard read/write),
    `external_svg.rs` (Vector HR paths, `vectorcraft-cli` only for EPS), `vector_conversion.rs`
    (in-app AI/PDF preview); `clipboard-win` and io's `pdf-editable` feature in `Cargo.toml`.
- **Data and settings**: preference `general.smartObjectEffects` (askEachTime /
  keepOnSmartObject / moveInside). PSD private block `phLy` (with live-effects). Smart Object
  sources stay upstream's `SmartSource::Embedded` (SVG keeps `.svg`). No `.pcraft` manifest field
  of its own.
- **Shared maps**: `hr_labels.rs` FEATURES aliases for `file.export.hrVector`,
  `edit.pasteSpecial.hrPasteAsSmartObject`, `edit.copyFullLayers`; `GLOSSARY.md` › Files, import
  and export, and › Layers (Copy Full Layers); `COMPONENTS.md` (menu card prompt row).

## Depends on / used by

- Needs: [vector-layers](vector-layers.md) (`hr_vector_layer` for paste and Edit Contents),
  [artboards](artboards.md) (board clip in Copy and Export Vector, paste centre),
  [live-effects](live-effects.md) (effects on convert, PSD baking), upstream smart objects, SVG
  import, PDF writer, Place.
- Used by: [menus-prompts](menus-prompts.md) (menu card shared with the save prompt),
  [image-trace](image-trace.md) (traced shapes export through Export Vector),
  [vector-tools](vector-tools.md) (path copy).
- Removing this area breaks: vector round trips with Illustrator, the `.pcraft` default, and the
  Layers panel's "exports as image" icon.

## Removing it entirely

1. Delete the own files above, and the `mod`/`pub use` hook lines for them.
2. Revert every `fork(smart-objects-io)` line to upstream (`git grep -n "fork(smart-objects-io"`):
   restore upstream's one-shape checks in `vector_clipboard.rs`, `contents.rs` writing `.pcraft`,
   the VectorCraft editor in `smart_svg_ui.rs`, `copy` taking layers out of the stack, the
   suggested `.psd` and `SAVE_FILTERS` order.
3. Drop the three menu rows and shell commands, `SmartObjectEffects` and its pref key (old
   preference files ignore unknown keys), and the `VectorAsImage` indicator.
4. Keep `hr_psd_layers.rs` while live-effects exists (remove both together).
5. Drop the GLOSSARY section and hr_labels aliases. Check: `cargo check -p photocraft-engine -p
   photocraft-io -p photocraft-ui-egui`, and `git grep "fork(smart-objects-io"` returns nothing.

## Building on it

- New export formats or options go in `io/src/hr_vector_export.rs` (one `rows` truth for what is
  vector and why), shown by `hr_vector_export_ui.rs`; never a second vector writer.
- Clipboard vectors: always through `hr_vector_copy::add_document` (SVG + PDF together).
- Paste of foreign art: extend `paste_as::offer` / `hr_multi`; Paste must never ask (Magnus
  2026-12-07). Smart Object stays only in Paste Special.
- Smart Object editors: extend `open_preferred`; SVG is always edited in Imagine.
- Tests: `hr_pdf_preview` unit tests, `vector_conversion.rs` tests, `edit_cmds/tests.rs` (copy what the canvas shows, Copy Full Layers),
  `engine/tests/vector_paste_options.rs`, `app/clipboard_tests.rs`, `smart_svg_ui/tests.rs`,
  `hr_smart_unpack` unit test, `hr_psd_layers` unit tests.
- Update this file, the UPSTREAM.md entry, `GLOSSARY.md` and `hr_labels.rs` aliases in the same
  commit.

## On upstream sync

- Upstream Paste dialog or Smart Object paste: prefer theirs, drop `paste_as.rs`; keep "never
  ask" for SVG.
- `edit_contents` / `commit_child` / editor-choice flow changes: keep the SVG branch and
  `open_preferred`.
- Upstream accepting several shapes in Paste Shape/Path: prefer theirs, drop `hr_multi`.
- Upstream SVG export or SVG-on-Copy: compare and keep the preview and per-layer choice.
- `copy` changes: keep rendering whole layers in place for the clipboard pixels.
- Smart Object source mapping (`source_box`, `place`): re-check `hr_smart_unpack::contents`.
- UI tests expecting a `.psd` suggestion will differ.

## Known weaknesses

- EPS (and PostScript-only AI) Edit Contents still needs `vectorcraft-cli` for the preview; save
  as AI/PDF with PDF compatibility instead. AI/PDF previews with images, gradients, clips or text
  are a 300 dpi picture, not vectors (the editable PDF reader can't hold them yet); only the
  first page/artboard is shown.
- Export Vector: type goes in as an image; `.ai` is a PDF page (solid paint only); RGB and
  Grayscale documents only.
- Clipboard vectors are Windows only (macOS/Linux shells have no `clipboard_add_vector`).
- `smart_svg_ui.rs` keeps upstream's unused `Editor::VectorCraft` variant (left so syncs merge).
- Copy (Ctrl+C) puts the board-clipped picture but the unclipped SVG on the clipboard.
- Many upstream `smart_svg_ui/tests.rs` tests are `#[ignore]`d since the 2026-12-06 audit.

- Sharp scaled-up contents: layers with other Effects, non-colour Adjustment Layers and nested
  Smart Objects with filters stay magnified pixels; each new scale (1/16 steps) renders the
  contents once more.

## History

- 2026-12-05: Paste dialog, Smart Object paste, Copy vector art, Export Vector, unpack.
- 2026-12-06: Imagine files by default; effects on Convert to Smart Object.
- 2026-12-07: Paste never asks; SVG Smart Objects edited in Imagine.
- 2026-12-08: Copy what the canvas shows; Copy Full Layers. 2026-12-09: path copy.
- 2026-12-12: area review: tags, this doc, Copy Full Layers adds SVG/PDF, Export Vector buttons,
  search aliases. Later: AI/PDF Smart Object previews read in Imagine (no Vector CLI).
- 2026-12-15: Copy adds the After Effects shape plan (`Imagine.AEShapes`) for Vector Paste.
- 2026-12-17: `.imagine` extension (old `.pcraft` opens, goes to the Recycle Bin on Save) and the
  build stamp (created/saved build, File Info, newer-build toast, PSD CreatorTool).
- 2026-12-18: Convert to Layers always makes a group and keeps the Effects on a clipped
  Adjustment Layer.
- 2026-12-18: type and shapes inside scaled-up Smart Objects render sharp at the new size.
- 2026-12-25: pSD files look right in Photoshop, also with Adjustment Layers and effects in any
  order (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: sVG and AI export keeps text, images, the background and effects (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: imagine warns before a save that would lose effects (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: 32 Bits/Channel no longer makes the image darker (UPSTREAM.md › Fixes from the full
  app test).
- 2026-12-25: pDF export keeps vectors sharp and text selectable (UPSTREAM.md › Fixes from the
  full app test).
- 2026-12-25: imagine opens JPEG XL files (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: a PSD with Color to Alpha on an Adjustment Layer opens with its picture again
  (UPSTREAM.md › Fixes from the full app test).

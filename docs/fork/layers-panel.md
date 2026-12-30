# Layers panel

Slug: `layers-panel` · Code tag: `fork(layers-panel)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Finder header** (one line): "Find a layer" search (Esc or x clears), type menu "All ⌄"
  (PIX / VEC / TXT / ADJ / SMO / FIL in their colours, full names dimmed), the Standard/Controls
  view button, All Artboards (only with artboards), the count ("12 layers", "3 of 12 layers";
  gives way first on a narrow panel) and one Expand all / Collapse all toggle at the right edge.
  Searching or filtering shows every row that matches or holds a match, groups open, the match
  highlighted. UPSTREAM.md › Finder Layers panel, › Layers header grid.
- **Finder rows** at every thumbnail size (Small 34 pt, Medium 44, Large 58, None): eye (tinted
  by the colour label, inherited from a labelled group), faint nesting lines, a narrow clip-arrow
  column, the triangle slot (groups and effects lists alike), a square checkered thumbnail, the
  name, and on the right in fixed columns: lock, kind code (3 mono letters in the kind's colour; a
  shape inside a Vector layer gets an orange dot), Effects rings, blend-mode icon (name on hover).
  Selected = tint only, no dividers. UPSTREAM.md › Finder Layers panel.
- **No blend mode / Opacity / Fill in Layers**: they are in Properties (all selected layers,
  hover previews the mode). UPSTREAM.md › Layers panel header: … moved to Properties.
- **Effect rows line up** (2026-12-17): an Effects list reads like a group in its layer: "Effects"
  one level in with its own fold arrow, effects right under it; lines run under their arrows; masks
  and names in the layer columns of their level; eye = circle; plus and pink Blending Options in
  the kind column. `panels/hr_fx_columns.rs`, used by `smart_ui::filter_rows` (`fc`). Remove:
  drop the `fc` branches and the module. UPSTREAM.md › Effect rows line up.
- **Shy layers + Controls view**: the view button switches Standard / Controls. Controls = thumb
  and name only, eye column becomes a Shy switch. In Standard, shy layers (and a shy group's
  contents) fold into a 7 pt line; consecutive ones share it; a click unfolds them for the
  session. Search/filter shows them. UPSTREAM.md › Shy layers and the Controls view.
- **Layer Stripes**: Preferences › Appearance › Layer Stripes (1–10, 5 = off). Bands per
  top-level item, half strength inside groups. UPSTREAM.md › Layer Stripes.
- **Delete without asking**: trash button, Delete/Backspace after a click in Layers (pointer over
  the panel wins over selected anchors on canvas), middle-click deletes exactly the item under the
  pointer (row, mask, one effect, Effects row). A selected effect deletes only itself. Deleting
  the last layer leaves an empty one. UPSTREAM.md › Delete layers without asking, › Delete in
  Layers deletes only what is selected, › Deleting the last layer leaves an empty one.
- **Rename in place**: no box, the name's own font with a thin accent line. UPSTREAM.md › Rename
  layers in place.
- **Tidier rows and thumbnails**: filter row hidden by default, thumbnails square and cover-cropped
  to the layer's own pixels, purple target outline, fills fill the square, hidden layers' thumbs
  greyed, right-click on empty area = Add menu (thumbnail choices in a submenu). UPSTREAM.md ›
  Tidier Layers panel.
- **Lock on every row** (15 pt): click locks/unlocks, Alt-click = Lock Others, right-click =
  partial locks. UPSTREAM.md › Lock icon on every layer row (behaviour of locks: [locks.md](locks.md)).
- **Footer fits narrow panels**; the rows scroll in a short panel. UPSTREAM.md › Footer buttons
  fit narrow panels.

## Why

- 2026-12-05 Magnus picked prototype 4 "Finder" of six (https://claude.ai/artifact/5xaRVoLKasDiCqgrc6C6vN):
  "akkurat det jeg har sett etter". He was unhappy twice when the build did not match the
  prototype: **keep the app matching that look**.
- Clipped layers must not move sideways (the arrow alone shows the clip). Square thumbnails, no
  colour bar, type by colour, the same layout at every thumbnail size (2026-12-05).
- Header on one line for more list room (2026-12-06/09); blend/Opacity/Fill in Properties (12-09).
- Shy: After Effects-style tidy without changing what renders (12-08). Controls view is meant to
  get more per-layer switches later.
- Delete must be quick (Undo is enough), and only what is selected goes (12-05/06).
- Effects fold exactly like a folder (12-09): see [live-effects.md](live-effects.md).

## How it works

- **UI state** lives in `LayersPanelOptions` (`state/panel_state.rs`): `hrFindText` (not saved),
  `hrFindKind`, `hrFinderMigrated` (one-time switch to Small thumbnails), `hrControls`,
  `showFilterRow` (default off), `hrAllArtboards` (artboards area). Saved by
  `layers_panel_ui::persist_options`. The control channel can read and set them.
- **Finder** (`panels/hr_layers_finder.rs`): `bar` draws the header and stores the query and the
  "Finder layout" flag in egui temp data (`compact(ctx)` is true in every theme but Pro);
  `rows` replaces the row list while searching; `kind_of`/`kind_color` are the ONE place for
  kind codes and colours (`hr_tokens::kind`); `count` counts the same rows the list shows.
- **Rows** (`panels/layer_row.rs`, `layer_row_ui.rs`): upstream's `layer_row` with fork branches:
  `finder_slot` (nesting lines, clip column, triangle), `edge_to_edge_geometry` (row/thumb sizes),
  `RowPixels`/`thumb_rect` (one pixel geometry), `indicators` Finder branch (lock, kind, rings,
  blend icon), `fork_rename_field`, `fork_middle_delete`, `fork_thumb_overlays`.
- **Shy** (`panels/hr_layers_controls.rs` + engine `layer.setShy`): `shy_rows` marks rows that
  fold, `shy_line` draws the line (open runs in egui temp data, per session), `switch_column` is
  the Controls view's eye column. Doc field `Layer::hr_shy`.
- **Stripes** (`panels/hr_layer_stripes.rs`): `Stripes::row` before each drawn row reserves a
  `Shape::Noop` and paints the band when the item ends, so bands lie under the rows.
- **Delete keys** (`input/hr_layers_delete.rs`): `note_panel` remembers a press inside Layers;
  `keys` runs before the pen/anchor handlers in `input/shortcuts.rs`; `selected_effect_item`
  picks an effect-side item first; `middle_clicked` is the one middle-click test.
- **Engine**: `layer.setShy` (`cmd/hr_shy_cmds.rs`, undoable, allowed on locked layers),
  `new_layer::refill_if_empty` called after `layer.delete` and `delete_selected`.

## Files

- **Own files**:
  - `crates/ui-egui/src/panels/hr_layers_finder.rs` - header, Finder rows filter, kinds, count.
  - `crates/ui-egui/src/panels/hr_layers_controls.rs` - view button, Shy switch, shy lines.
  - `crates/ui-egui/src/panels/hr_layer_stripes.rs` - Layer Stripes.
  - `crates/ui-egui/src/panels/hr_props_blend.rs` - blend mode, Opacity, Fill in Properties.
  - `crates/ui-egui/src/input/hr_layers_delete.rs` - Delete/Backspace and middle-click delete.
  - `crates/engine/src/cmd/hr_shy_cmds.rs` - `layer.setShy` (+ tests).
- **Hook points** (`git grep -n "fork(layers-panel"`):
  - `ui-egui/src/panels.rs`, `input.rs` - module lines.
  - `panels/layers.rs` - Finder bar and rows, no header rows in Studio, row loop (shy, stripes,
    effects fold, Controls), empty-area menu, trash without prompt, footer size, `HR_GRID_*`,
    `header_targets` (shared with Properties).
  - `panels/layer_row.rs` - Finder row layout, thumbnails edge to edge, dividers, outline, label
    tint, Controls eye column, lock click/menu, kind label, rename, middle-click, name match.
  - `panels/layer_row_ui.rs` - lock slot and drawing, Kind/BlendIcon indicators, frameless rename.
  - `panels/layer_tree_ui.rs` - `paint_disclosure` shared by groups and effects.
  - `panels/layers_empty_menu.rs` - Add menu first (with Merged Copy and Merged Copy as
    Smart Layer), thumbnails submenu, no clip choices.
  - engine `cmd/hr_merged_copy.rs` (`layer.mergedCopySmart`), `cmd/stamp_cmds.rs` (`"place":"top"`).
  - `panels/properties.rs` - `hr_props_blend::controls` call.
  - `app/thumbs.rs` - cover-cropped layer and mask thumbnails.
  - `dialogs/solid_fill_ui.rs`, `tools/gradient_ui.rs` - fill thumbnails fill the square.
  - `state/panel_state.rs` - the options above.
  - `input/shortcuts.rs` - `hr_layers_delete::keys` call.
  - `prefs/prefs_ui/fields.rs` - Layer Stripes slider row.
  - engine `cmd.rs` (`layer.delete` refill), `cmd/layer_multi_cmds/structure.rs` (refill),
    `cmd/layer_multi_cmds/damage.rs` (`hr_shy` ignored), `new_layer.rs` (`refill_if_empty`),
    `prefs.rs` (`layer_stripes`).
  - doc `lib.rs` (`Layer::hr_shy`); format `manifest.rs`, `convert.rs` (`hr_shy`).
- **Layers-panel behaviour in other areas' files (tagged by those areas)**: `mask_thumbs_ui.rs`
  (square thumbs, `snap`, `paint_brackets`; masks area), `smart_ui.rs` and `layer_drag.rs`
  (effect sub-row dividers, clip column indent, middle-click on effect rows; live-effects area),
  `engine/src/cmd/fx_view_cmds.rs` (effects expand on live effects), `app/hr_vector_thumbs.rs` and
  `draw_layer_thumb`'s early branch (vector-layers area), `hr_artboards.rs` (All button, header,
  scope; artboards area), `widgets/panel.rs` (`panel_footer`; panels area), `prefs_ui/appearance.rs`
  (`level_row`, shared with UI Brightness).
- **Data and settings**: `Layer::hr_shy` (doc), `.pcraft` manifest `hr_shy`
  (`#[serde(default)]`, skipped when false; not in PSD); UI state `layersPanelOptions.hrFindText`,
  `hrFindKind`, `hrFinderMigrated`, `hrControls`, `showFilterRow`; preference
  `interface.layerStripes` (1–10, default 5). Shy lines' open state and the Finder flags live in
  egui temp data only.
- **Shared maps**: `hr_labels.rs` FEATURES `layer.setShy` aliases; `hr_search.rs` (`layer.setShy`
  under Layers); `hr_tokens.rs` (`kind`, `stripes`, `FIND_MATCH`); `GLOSSARY.md` › Layers (Finder,
  Expand/Collapse all, Standard/Controls view, Layer Stripes, Shy, kinds); `COMPONENTS.md` (kind
  lookup, header control box `field_box`, layer row, level row).

## Depends on / used by

- Uses: [live-effects.md](live-effects.md) (effects lists, rings, fold), [masks.md](masks.md)
  (mask thumbs, `hr_mask_kit`), [locks.md](locks.md) (lock commands), [artboards.md](artboards.md)
  (scope, All button), [vector-layers.md](vector-layers.md) (`is_vector_layer`, vector thumbs).
- Used by: Properties (`header_targets`), Artboards panel (`field_box`, `middle_clicked`).
- Removing this area breaks: `hr_artboards.rs` (`field_box`, `middle_clicked`), `layer_drag.rs`
  and `smart_ui.rs` (`clip_shift`, `middle_clicked`).

## Removing it entirely

1. Delete the own files above; remove their module lines in `panels.rs`, `input.rs`, `cmd.rs`
   and the `hr_shy_cmds::specs()` line in `cmd/hr_registry.rs`.
2. Revert every `fork(layers-panel` hook to upstream (`git grep -n "fork(layers-panel"`); in
   `layers.rs` drop the `if t.pro` gates so upstream's header rows show again, and call
   `delete_layer_prompt` from the trash with `__trash: true` again.
3. Keep `Layer::hr_shy` and the manifest field (or drop both together) so older files still open;
   the `damage.rs` and `convert.rs` lines follow the field.
4. Drop the `LayersPanelOptions` fork fields and `Interface::layer_stripes` (+ `prefs/validate.rs`).
5. Fix the users listed under "Removing this area breaks".
6. `cargo check -p photocraft-ui-egui -p photocraft-engine`; `git grep "fork(layers-panel"` is empty.

## Building on it

- New per-layer switches (After Effects-style) go in `hr_layers_controls::switch_column`, each
  with an engine command like `layer.setShy`.
- New layer kinds: add the code in `hr_layers_finder::kind_of`/`kind_label_text`/`kind_name`, the
  colour in `hr_tokens::kind`, a GLOSSARY row. Never colour a kind elsewhere.
- Row changes: Finder rows first (`compact(ctx)`); the Pro branches are upstream's look and are
  not reachable in Imagine (one Studio theme), keep them only for syncs.
- Anything deleted from Layers goes through `hr_layers_delete` (one rule: only what is selected,
  no prompt). Header controls use `field_box` and `HR_GRID_BTN`/`HR_GRID_GAP`.
- Update this file, `UPSTREAM.md` (with an `- Area:` line), `GLOSSARY.md`, `COMPONENTS.md` and
  `hr_labels.rs` in the same commit. Tests: `hr_layers_controls` unit test, `hr_shy_cmds` tests,
  `engine/tests/it/layer_delete_last.rs`, `panels/mask_thumbs_ui/tests.rs` (trash, no prompt).

## On upstream sync

- If upstream reworks `layers()`'s row loop or `layer_row()`: re-add the Finder bar/rows, shy
  fold, stripes `row`/`finish`, Controls branches, effects-fold skip, the Finder slot and kind.
- A new `Layer { .. }` literal upstream needs `hr_shy: false`.
- Upstream's header rows only go to the Pro branch; keep Studio's in `hr_props_blend`.
- Keep the trash sending plain `layer.delete` and `hr_layers_delete::keys` before the pen keys.
- If upstream changes `rename_field` or name painting, keep it frameless at the name's rect.
- Upstream UI tests that measure row/thumbnail positions or look for the Layers header's blend
  menu/Opacity in Studio no longer match (known).

## Known weaknesses

- `layer_row.rs` is 1030+ lines (upstream file plus fork branches); split only with an upstream sync.
- Shy-line open state is per session and keyed by the run's first layer: reordering a run
  re-folds it.
- The Finder search matches names only, not effect names or text content.
- `dialogs/delete_layer_prompt.rs` and its card arm in `dialogs/hr_card_prompt.rs` are never
  reached (the trash no longer asks).
- UI layout tests were not re-run after the Finder rows (cloud builds are off).

## History

- 2026-12-04: tidier rows, thumbnails, lock on every row, last-layer refill.
- 2026-12-05: Finder (`4fe22025a`, `564da6215`, `10d669061`, `df923f7bd`), delete without
  asking, rename in place.
- 2026-12-06: header on two lines, then one toggle (`afccbbe40`, `390228492`), row right side
  order (`f16284da1`), Delete only what is selected.
- 2026-12-08: Shy + Controls view (`e9313e063`).
- 2026-12-09: Layer Stripes (`9d3740b88`, `6f25f2cee`), effects fold like a group (`8cf7b068a`),
  blend/Opacity/Fill to Properties, one header line (`cedb3f0e5`).
- 2026-12-12: area review: tags, this doc, count fixed to match the list.
- 2026-12-12: Panel Options › Thumbnail Contents and the panel menu's Clip Thumbnails to Layer
  Bounds are hidden (thumbnails always frame the layer's pixels), like the right-click choices.
- 2026-12-25: the selected layers are remembered in the file (UPSTREAM.md › Fixes from the full
  app test).

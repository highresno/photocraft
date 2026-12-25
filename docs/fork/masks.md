# Masks

Slug: `masks` · Code tag: `fork(masks)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Two kinds of mask, one name each.** Every pixel mask is a **Layer Mask**: the layer's own,
  an effect's own and the Effects list's overall mask. A path mask is a **Vector Mask**. (UPSTREAM.md ›
  One mask system)
- **One Properties section for every mask.** Click any mask thumbnail: Properties shows Density,
  Feather, Expand, a row of icon buttons (Invert, Disable/Enable, Apply, Clear, Delete, Load as
  Selection; greyed where the kind can't), Select and Mask… / Color Range… for the layer's own
  mask, and the overlay settings (Show Overlay, Overlay Opacity, Overlay Color). Apply is greyed
  on effect masks so effects stay live. (One mask system)
- **Overlay where the mask hides.** A selected mask shows its hidden part: on a layer with pixels
  of its own (pixel, type, smart, Vector) the hidden pixels are drawn tinted under the layer; on
  adjustment layers, groups and for effect masks a rubylith covers the canvas. Red at 50 % by
  default, ONE setting for all masks; `\` turns it on or off everywhere. It stays on while
  painting the mask. (One mask system; Vector mask overlay on adjustment layers and groups)
- **Expand** slider (-100…+100 px) next to Density and Feather on every mask: grows or shrinks
  the edge, round, before the feather, live and non-destructive. Saved in Photo files, not in
  PSD. (Mask Expand)
- **One mask behaviour in the Layers panel.** Same right-click menu for all masks (items a kind
  can't do are greyed, never hidden), same clicks (click targets, ⇧ disables, ⌥ views alone,
  ⇧⌥ overlay, ⌘ loads selection, middle-click deletes/clears), same drawing (red X when off,
  purple outline when targeted), same drag and drop (move, ⌥ copies, onto other layers, mask
  thumbnails, effect rows, trash). (One mask behaviour everywhere; replaces Vector mask menu)
- **Select and Mask on an effect's mask**: opens on that mask, OK writes back into it. (Select
  and Mask on effect masks)
- **One name**: the Effects list's mask is "Layer Mask" everywhere: Layer › Effects › Delete /
  Disable Layer Mask of All Effects, and History steps "Delete Layer Mask", "Layer Mask Options",
  "Invert Layer Mask"… for one effect's mask (2026-12-12; were "Shared Effects Mask" and
  "Effect Mask").
- **Mask Options…** in any mask's menu opens Properties, where every mask shows its overlay
  colour and opacity (2026-12-12; the layer mask's used to open Layer Mask Display Options).
- **Effect masks on Vector layers** work as on pixel layers (vector Stroke, Color Overlay, every
  vector effect, a shape's own effects, the overall Effects mask). (Effect masks on Vector layers)
- **Mask colours**: entering any pixel mask sets black/white every time; the pixel colours come
  back on leaving. (Mask colours)
- **No default mask on new adjustment layers** (Layers › Panel Options › "Use Default Masks on
  Adjustment Layers", off). Effect layers and their effects still start masked. (No default mask
  on adjustment layers)
- **Gradient Fill layers** from the Gradient tool always get a mask, all white without a
  selection. (Gradient Fill with a white mask)

## Why

- 2026-12-07, Magnus: "masks must not drift apart": same concept, same code, same menus,
  same behaviour on every layer kind. Vector masks could not be dragged; menus differed.
- 2026-12-09 grill ("Build one global mask system"): one mask system, one overlay setting, no
  separate "Effect Mask" name. Layer mask overlay must look like the vector mask's.
- 2026-12-07: Expand slider next to Feather and Density.
- 2026-12-08: he could not mask the Stroke effect on a Vector layer.
- 2026-12-09: mask colours always start black/white. 2026-12-10: only Effect layers and their
  effects start with a mask.
- Must keep working: every mask kind goes through the same code (`hr_mask_kit`, `hr_mask_props`,
  `layer.mask.*`); a new mask feature is built for every kind at once.

## How it works

**Data.** `LayerMask::expand` and `VectorMask::expand` (px, `crates/doc`), saved as
`MaskM.expand` in `.pcraft` (`#[serde(default)]`), not written to PSD. Effect masks live in
`Effects::stage_masks` keyed by the stage's `"__hrId"`; the Effects list's mask is
`SmartObject::filter_mask` (both owned by [live-effects](live-effects.md); this area gives them
the mask behaviour).

**UI.** `MaskRef` (`hr_mask_kit.rs`) names a mask: `Layer`, `Vector`, `Effect { stage, index }`,
`Effects`. Everything in the Layers panel (menu, modifier clicks, thumbnail drawing, drag, drop,
trash) takes a `MaskRef`; layer rows (`layer_row.rs`, `mask_thumbs_ui.rs`), effect rows
(`smart_ui.rs`) and the timeline (`hr_anim*.rs`) only call it. `hr_mask_props::targeted` finds
the one targeted mask; `properties.rs` calls `hr_mask_props::show` for it. The overlay:
`hr_mask_overlay::auto_view` (rubylith, display only, through `canvas/channel_view.rs::ensure`)
or `hr_vector_mask_view::ghost` (tinted duplicate under the layer, or an inverted tint fill above
adjustment layers/groups), chosen by `shows_pixel_mask`. Mask colours: `app/targets.rs`
`sync_mask_targets` + engine `DocState::target_mask` / `reset_mask_colors`.

**Engine commands.** `layer.layerMask.edit` (density, feather, `expand`, `"mask":"effects"` for
the Effects mask via `hr_mask_options::edit_effects_mask`), `layer.vectorMask.edit` (`expand`),
`layer.liveEffects.stageMask` (`action`: options/clear/toggle/invert/fromSelection…),
`layer.mask.transfer` and `layer.mask.selection` (`hr_mask_transfer.rs`, any slot),
`layer.toggleMaskOverlay` (`\`, `hr_mask_options::toggle_overlay`), `layer.layerMask.clear`,
`select.refineEdge` output `"effectMask"`. Shell actions: `ui.maskTarget`, `ui.vectorMaskTarget`,
`ui.filterMaskTarget`, `ui.hrStageMask`, `ui.hrMaskFilter` (`panels/layers.rs`).

**Compose.** `compose/src/masks.rs::build_mask` calls `hr_expand::expand` (exact distance
transform) before each `gaussian`; `grow_px` widens the area read. Cache keys and reach
include `expand` (`fx_cache.rs`, `uniform.rs`, `gpu/src/fx.rs`, `extents.rs`, engine
`layer_multi_cmds/damage.rs`). Effect masks: `fx_layer_cmds::layer_stage_mask`, `effects_mask`,
`hides_somewhere`, `effective_stage_mask` (one lookup for pixel and vector effects);
vector side `hr_vector_fx_masks.rs`.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/panels/hr_mask_kit.rs` - MaskRef, menu, clicks, thumbnails, drag/drop.
  - `crates/ui-egui/src/panels/hr_mask_props.rs` - the one Properties section, buttons, overlay settings.
  - `crates/ui-egui/src/panels/hr_mask_overlay.rs` - rubylith overlay of a selected pixel mask.
  - `crates/ui-egui/src/tools/hr_vector_mask_view.rs` - tinted ghost view (vector masks, layer masks on pixel layers).
  - `crates/engine/src/cmd/hr_mask_transfer.rs` - `layer.mask.transfer`, `layer.mask.selection`.
  - `crates/engine/src/cmd/hr_mask_options.rs` - Effects mask options, `\` toggle.
  - `crates/compose/src/masks/hr_expand.rs` - Expand (distance transform), `MAX_EXPAND`.
  - `crates/engine/src/cmd/hr_vector_fx_masks.rs` - effect masks on Vector layers (shared with vector-effects).
- **Hook points in upstream files** (`git grep -n "fork(masks"`):
  - compose: `masks.rs` (mod, Expand in `build_mask`, margin), `extents.rs` (Expand reach).
  - doc: `lib.rs` (`LayerMask::expand`), `vector.rs` (`VectorMask::expand`).
  - format: `manifest.rs` (`MaskM.expand`); `convert.rs` reads/writes it (no tag, struct fields).
  - engine: `cmd.rs` (mods), `cmd/hr_registry.rs` (specs), `adjust_params.rs` (default mask
    option), `fx_layer_cmds.rs` (stage mask options/clear, lookups, write from Select and Mask),
    `gradient_fill_cmds.rs` (white mask), `layer_mask_props_cmds.rs` (`expand_param`, effects
    mask), `layer_multi_cmds/damage.rs`, `mask_view_cmds.rs` (viewed mask, `\`), `ops.rs`
    (`layer.layerMask.clear`), `smart_cmds/rendering.rs` (Effects mask feather/expand),
    `smartselect_cmds.rs` (effectMask output), `vector_cmds/vector_mask.rs` (Expand on
    rasterize), `doc_state.rs` (mask colours), `prefs.rs` (`LayerMaskOverlay::show`),
    `hr_vector_fx.rs` (vector effect masks).
  - ui-egui: `lib.rs`, `panels.rs`, `tools.rs` (mods), `app.rs` (writes the adjustment-mask
    option), `app/targets.rs` (mask colours, any mask targeted), `canvas/channel_view.rs`
    (overlay), `canvas/display.rs` (ghost, live stroke), `dialogs/select_mask_ui.rs` (effect
    mask output), `panels/layer_drag.rs`, `layer_menu_ui.rs`, `layer_row.rs`, `layers.rs`,
    `mask_thumbs_ui.rs`, `smart_ui.rs` (all delegate to `hr_mask_kit`), `layers_panel_ui.rs`
    (checkbox), `mask_props_ui.rs` (Expand row, `sliders_with`), `properties.rs` (one section),
    `state/panel_state.rs` (`hr_masks_on_adjustment_layers`).
  - Tests carrying the tag: `engine/src/tests.rs`, `layer_mask_props_cmds/tests.rs`,
    `mask_view_cmds/tests.rs`, `gradient_fill_*tests.rs`, `fx_layer_cmds/hr_stage_mask_tests.rs`,
    `hr_vector_fx_tests.rs`, `prefs/prefs_ui/tests.rs`, `dialogs/filter_dialog/tests.rs`.
- **Data and settings**: `LayerMask.expand`, `VectorMask.expand` (doc, serde default 0),
  `.pcraft` `MaskM.expand`; preference `layerMaskOverlay` {`color` "#ff0000", `opacity` 50,
  `show` true}; `ui.layersPanelOptions.useDefaultMasksOnAdjustmentLayers` (engine default true,
  app default off via `PanelState::hr_masks_on_adjustment_layers`).
- **Shared maps**: `hr_labels.rs` (`"Effect Mask"`/`"Effects Mask"` → "Layer Mask", FEATURES row
  `layer.toggleMaskOverlay` "Show or Hide Mask Overlay", `select.selectAndMask` aliases);
  `hr_search.rs` INTERNAL rows for `layer.liveEffects.stageMask`, `layer.mask.transfer`,
  `layer.mask.selection`; `GLOSSARY.md` › Effects and masks; `COMPONENTS.md` mask rows.

## Depends on / used by

- Needs [live-effects](live-effects.md) (stage masks, Effects list, `refresh_stack`) and the
  Layers panel rows ([layers-panel](layers-panel.md)).
- Used by [animation](animation.md) (Mask per Frame uses `set_layer_mask_target`, mask thumbs),
  [vector-effects](vector-effects.md) (masks on vector effects), [locks](locks.md)
  (`check_all_unlocked` in transfer).
- Removing this area breaks: effect mask menus/drag in the Effects rows, the Properties mask
  section, mask overlay, and every doc literal with `expand: 0.0`.

## Removing it entirely

1. Delete the own files above (keep `hr_vector_fx_masks.rs` only if vector-effects stays).
2. Revert every `fork(masks)` hook to upstream (`git grep -n "fork(masks"`); in `layer_menu_ui.rs`
   and `mask_thumbs_ui.rs` restore upstream's mask menu and click handling; in
   `mask_props_ui.rs` restore upstream's layer/vector mask sections.
3. Keep `expand` on `LayerMask`/`VectorMask`/`MaskM` (serde default) so Photo files still open,
   or drop it and the compose calls together; remove `expand` from cache keys and reach.
4. Prefs: drop `LayerMaskOverlay::show` (serde default ignores it in old files); restore the
   upstream `\` command in `mask_view_cmds.rs` and Photoshop's white/black mask colours.
5. `hr_labels.rs`: remove the Effect Mask rows; `GLOSSARY.md`, `COMPONENTS.md` rows.
6. Check: `cargo check -p photocraft-ui-egui`, `git grep "fork(masks"` returns nothing.

## Building on it

- A new mask action goes into `hr_mask_kit` (menu + `MaskRef` match) for EVERY kind, greyed
  where a kind can't; the button row in `hr_mask_props::buttons` if it belongs there.
- A new mask setting: a field on `LayerMask`/`VectorMask` (serde default, `.pcraft`), the edit
  commands, one slider in `mask_props_ui::sliders_with`, and the compose path in `build_mask`.
- Engine moves of masks use `hr_mask_transfer` slots; never write a new per-kind command.
- Overlay changes: only `hr_mask_overlay` / `hr_vector_mask_view`, reading `layerMaskOverlay`.
- Names shown come from `hr_labels.rs`; every pixel mask is "Layer Mask".
- Tests: `hr_mask_kit` tests, `hr_mask_transfer` tests, `hr_expand` tests,
  `fx_layer_cmds/hr_stage_mask_tests.rs`, `hr_vector_fx_tests.rs`, `mask_view_cmds/tests.rs`.
- Update this file, `UPSTREAM.md`, `GLOSSARY.md`, `COMPONENTS.md` in the same commit.

## On upstream sync

- New `LayerMask`/`VectorMask` literals upstream fail to compile until they get `expand: 0.0`.
- If upstream changes `build_mask`, keep the `hr_expand::expand` calls before each `gaussian`.
- Upstream changes to the layer-mask menu or mask drag (#10485, #4575): keep ours, add any new
  item to `hr_mask_kit::menu` for all kinds.
- Upstream changes to Properties mask sections, `\`, the rubylith, `target_mask` or
  `new_adjustment`: keep our reads (see each `UPSTREAM.md` entry's "On sync").
- `select.refineEdge` outputs: keep `effectMask` last.

## Known weaknesses

- A vector mask on a clipped pixel layer shows no overlay at all.
- At most 5 masked effects per shape on Vector layers are drawn per on/off combination; more
  show everywhere (`hr_vector_fx_masks.rs`).
- Expand is not written to PSD (no such setting there): a PSD export loses it silently.
- Engine tests for effect masks on Vector layers were added but only `cargo check` ran in the cloud.

## History

- 2026-12-06: Select and Mask on effect masks; vector mask menu.
- 2026-12-07: Mask Expand; vector mask overlay on adjustment layers/groups; one mask behaviour
  everywhere (`b8919da`); Gradient Fill with a white mask.
- 2026-12-08: effect masks on Vector layers (`cdec4d8`).
- 2026-12-09: one mask system (`01d2d7f`); mask colours; layer mask overlay like vector mask (`bf5681f`).
- 2026-12-10: overlay during brush strokes (`97b4d92`); no default mask on adjustment layers.
- 2026-12-12: area review: tags, this doc, Select and Mask output label, effect mask tooltips.
- 2026-12-12: Mask Options… opens Properties for every mask, the layer's own too.
- 2026-12-12: Layer menu and History say Layer Mask for the Effects masks ("Delete Layer Mask of
  All Effects", "Delete Layer Mask", …), not "Shared Effects Mask" / "Effect Mask".
- 2026-12-12: a mask shown on its own (⌥-click) or as the ⇧⌥ rubylith gets no tinted overlay
  copy under it (`hr_vector_mask_view::ghost`): it tinted twice and made each brush step redraw
  the whole mask view instead of the painted spot.
- 2026-12-25: select and Mask opens without a selection, and its two dead buttons are gone
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: layer › Vector Mask has one Current Path item (UPSTREAM.md › Fixes from the full app
  test).

# Live Effects core

Slug: `live-effects` · Code tag: `fork(live-effects)` · Last reviewed: 2026-12-27

## What Magnus sees

- **One Effects list under every layer** (pixel, type, Vector/group, fill, smart object,
  Adjustment Layer): layer styles (Drop Shadow … Pattern Overlay) and every filter are the same
  thing, live, in free (After Effects) order. Each effect has an eye, its own mask (white from the
  start), drag to reorder, drag (⌥ = copy) onto another layer, middle-click deletes. The "Effects"
  row on top has the eye for all, the overall Effects mask and a **+**. The list folds like a group
  (the layer's one arrow, a group's together with its contents; double-click on an Adjustment
  Layer; Collapse all). Double-click on "Effects" folds only the effect rows, the row stays.
  (UPSTREAM.md › Live Effects; › Double-click folds effects; › Effects fold like a group; › Effect
  rows in Layers)
- **Settings**: a click on an effect shows its page in Properties (applies at once, a drag is one
  History step). A double-click opens a movable settings window over the image (OK / click
  outside keeps, Cancel/Esc restores); effects that place points on the image (Blur Gallery,
  Radial Blur, Lens Flare, Lighting Effects, Path Blur) get on-image handles while it is open.
  Blending Options is a small movable overlay that remembers its place (since 2026-12-17); the
  old big Layer Style window is gone. (› Live Effects)
  One effect's Blending Options (Mode, Opacity) is a small movable overlay that changes the image
  while you drag (`panels/hr_fx_blend.rs`, since 2026-12-17; before, upstream's Smart Filter
  dialog only showed the change after OK).
  Every effect has a page: adjustments show their own editor (`hr_fx_adjust_props.rs`), effects
  with a big window an Open Settings button, the rest "no settings". A click on the "Effects" row
  shows the list's page (`hr_fx_list_props.rs`). (› Adjustments are live effects)
  Adding an effect skips the old dialog: it goes on live and opens its page and small window
  (`hr_fx_quick_add.rs`). (› Effects open live)
- **Effects menu** (the old Filter menu): search field on top, tabs **Pixel**, **Vector** and
  **Layer Styles** (the tab follows the active layer; Layer Styles since 2026-12-17), the Pixel
  tab grouped by purpose (Last Effect, Blur, Sharpen, Light, Distort, Stylize, Retro, Pixelate, Noise, Generate, Correct, Classic,
  Plug-ins). The Layers fx button and the "Effects" **+** open the very same menu. Arrow keys
  work. Effect names show without a trailing "…", on both tabs and in its search results
  (2026-12-12). (› Effects menu; › Effects menu tabs; › Effects menu layout)
- **Nothing destructive**: Filter menu items, RAW Develop, Lens Correction, Adaptive Wide Angle,
  Liquify, plug-ins and Image › Adjustments (incl. Desaturate, Auto Tone/Contrast/Color) add a
  live effect. A targeted mask/channel still gets edited directly. (› RAW Develop … as live Effects)
- **Adjustment Layer** (After Effects style; Layer › New Adjustment Layer):
  a layer whose Effects run on the composite of everything below it and replace it (opacity and
  mask mix the result with what is below, as in After Effects). Clipped: it sees only its base.
  In a Pass Through group it sees below the group; in any other group only the group. Colour-only
  ones draw per tile like Photoshop's adjustment layers; slow ones render in the background; a
  brush stroke under one shows while painting. (› Adjustment Layers replace what is below)
- **Adjustments are effects** (2026-12-17): Curves, Levels … are in Effects › Pixel › Adjustments
  only; no Image › Adjustments, no Photoshop adjustment layer kinds, no Adjustments panel, no
  adjustment keys. Levels/Curves have an Auto menu (Tone, Contrast, Color). Alt-click on an effect
  puts it on a new Adjustment Layer. Opened adjustment layers become Adjustment Layers; a PSD save
  writes pure-adjustment Adjustment Layers back as Photoshop adjustment layers.
  (› Adjustments are live effects)
- **Looks** (2026-12-17): a named group of effects in the Effects list (one row with eye,
  opacity, blend, fold arrow; its effects indented under it). Ctrl+G / Group as Look on selected
  effects, Effects › Looks › New Look, Ungroup, Remove from Look; its Properties page lists its
  effects. The Looks library (button next to fx, Effects › Looks, Search) saves Looks to
  `Documents\Imagine\Looks` with a picture, folders, favourites, search and drag order; hover
  previews on the canvas, click inserts a copy. (› Looks)
- **Fill hides the layer, not its Effects** (Photoshop's Fill 0 % trick). (› Fill hides the layer…)
- **Ignore Artboard Edges** (on by default) on Bevel & Emboss, Inner Shadow, Inner Glow, Satin,
  Stroke: the canvas edge is not an edge of the shape. (› Effects ignore artboard edges)
- **Renders don't block**: every stack that isn't quick renders on a worker while the old render
  stays; a state shown a moment ago (an eye off and on) comes back without rendering;
  a rough reduced render shows while dragging; progress shows only in the canvas info pill, not
  a modal dialog. (› Live Effects › Background renders; › Effects work the same everywhere;
  › Effect renders show no progress dialog; › Effects that stopped showing; › Adjustment Layers
  never freeze the app)

## Why

Magnus (2026-12-05/06): "effects and filters are the same thing"; he hates destructive filters,
wants After Effects-style free order, one list, a mask per effect, and layers must never turn into
Smart Objects for this. 2026-12-07: "nothing destructive" (adjustments too). 2026-12-09: "effects
work the same everywhere" (standing rule in FORK.md). Must keep working through any sync: live
stacks re-render from the layer's own pixels, never bake silently, and old `.pcraft`/PSD files
open with their effects moved into the list.

## How it works

- **Data.** A layer's live list is `Effects::live: Option<Box<SmartObject>>` (doc), a stand-in
  smart object whose source is `LIVE_SOURCE` and whose `smart_filters` are the stages; its cache
  is what the layer shows. `Layer::surface()` returns what the layer shows, `source_surface()`
  its own pixels. A layer effect inside the list is a stage with command `layer.liveEffects.style`
  (`STYLE_STAGE`) and params `{"fx": <Effect>}`. Each stage has an id `"__hrId"` (`STAGE_ID`) in
  its params; its mask is `Effects::stage_masks[(id, LayerMask)]`. The overall Effects mask is the
  stand-in's `filter_mask`. Channel-limited filters keep `"__hrChannels"`. Smart objects use their
  own `smart_filters` the same way (`Layer::filter_stack`, `takes_effect_stack`, `stack_owner`).
  `Effects::items` (Photoshop's fixed-order list) is only left for old files/groups and draws on top.
- **Engine.** `crates/engine/src/cmd/fx_layer_cmds.rs` is the centre (Adjustment Layers and the
  command list; it re-exports its parts so callers use one path: `fx_layer_cmds/hr_live.rs` live
  filters and group/fill sources, `hr_free_order.rs` layer effects as stages, `hr_stage_ids.rs`
  stage ids and effect masks): adding (`add_live_filter`,
  `goes_live`, `adjustments_go_live`), adopting old effects (`adopt_styles` from
  `Session::add_document`), sources (`masked_source`, `group_source`, `fill_source`),
  `refresh_live` after every edit (`session/execute.rs`), stage masks (`stage_mask`,
  `effective_stage_mask`, `mask_fingerprint`), helpers for other commands (`has_any_effects`,
  `stage_effects`, `scale_stage_effects`, `remove_style_stages`). Rendering is
  `smart_cmds/rendering.rs` `render_in` (stage cache keys, unmasked keys, the Fill "shown" track,
  Lock Transparency, artboard edges) calling `fx_layer_cmds::style_stage_in` for layer effects.
  Partial re-renders (2026-12-15): `smart_cmds/hr_incremental.rs` remembers each list's last
  render (start + every stage) and, when only some pixels changed, re-runs each stage over the
  changed rectangle grown by its reach (`FilterParams::halo`, `effects::margin`), pasting into the
  remembered result; a move shifts the stages that move with the layer; global stages fall back
  to the normal loop. Layer effects there render with `photocraft_compose::hr_with_local_effects`
  (maps over the rect only). Under an Adjustment Layer `fx_layer_cmds/hr_below_memo.rs`
  composites only what `step_damage` says changed below, one remembered picture per Adjustment
  Layer (by contents id; stacked ones used to take each other's). Guards: the `*_looks_like_a_full_render`
  tests in `fx_layer_cmds/hr_perf_tests.rs` (also the ignored timing runs).
  Up-to-date check: `hr_shown` (stamp of every input). Background: `hr_live_async` (switched on
  only in `apps/photocraft/src/main.rs`; tests/CLI render inline; since 2026-12-18 whole-picture
  looks always go there (`defer_first`), in their own (cores − 2) rayon pool after a 120 ms settle). Since 2026-12-27 `hr_live_job` is the
  one worker per document: bottom to top, on its own copy of the document, outdated renders
  cancelled, failures retried; `hr_live_async` keeps the switch, `quick` (an edit waits up to 150 ms),
  `finish` (before commands that bake pixels, `bakes`) and `install`. `fx_layer_cmds/hr_effect_shown.rs`
  knows which render an Adjustment Layer shows (by its tiles) and remembers the last few. A cache
  without tiles = not rendered: the picture below shows. Guards: `hr_background_tests.rs` (+ ignored
  random sessions and timing runs). Since 2026-12-29 the worker first sends a rough picture of every
  outdated layer (`hr_live_preview`), for changes that are worth it (`shows_far_off`). Rough drag preview:
  `hr_live_draft`. Fill split: `hr_fill_split` + doc `hr_fill`. Effect drag between layers:
  `hr_transfer` (`layer.liveEffects.transfer`).
  Adjustment Layers (2026-12-17): doc `hr_effect_layer.rs` (marker, `is_effect_layer`, the
  per-tile resolver registry), compose `hr_effect_layer.rs` (replace mix, hooked at the top of
  `composite_layer_plain` and `composite_atop_any`; guards in `native*.rs`, `uniform.rs`,
  `cmyk*.rs`, `extents.rs`, `content.rs`), gpu `plan/planner.rs` `hr_effect_layer` (LUT passes +
  AdjMix per tile, else Lerp in the layer's blend mode; `atop_any` for clipped ones), engine `fx_layer_cmds/hr_pointwise.rs`
  (which stacks draw per tile), `hr_below.rs` (what a layer sees: clip base, Pass Through),
  `hr_psd_bake.rs` (PSD), `refresh_effect_layers_while_painting` (from `brush_cmds.rs`), cache
  sizes `smart_cmds/hr_budget.rs`. `layer_multi_cmds/moves.rs` `clip_to_rect` keeps tiles that
  are already clear (so a re-render changes tile pointers only where it changed).
  Guards: `fx_layer_cmds/hr_effect_layer_tests.rs` (+ ignored timing run).
- **Commands.** `layer.new.effectLayer`, `layer.liveEffects.stackStyle`, `.setStyle`,
  `.duplicate`, `.stageMask` (actions enable/disable/toggle/clear/invert/fromSelection/add/
  subtract/intersect/options), `.transfer`; existing `layer.smartFilter.*` and
  `layer.layerStyle.*` commands work on any layer's list. Param `"destructive": true` on a filter
  edits pixels as upstream.
- **Compositor.** Layers with an active list draw their render (`Layer::live_active`,
  `live_group`, `masks_in_stack`); every CPU fast path and the GPU planner skip or fall back for
  them. Every `fill_opacity` read in compose/gpu is `drawn_fill()`.
- **UI.** Layers rows: `panels/smart_ui.rs` `filter_rows` (the one list) and `layer_drag.rs`
  `effect_rows` (legacy `Effects::items`), both painted by `panels/hr_fx_rows.rs` (background,
  name, the "Effects" row's plus). Properties: `panels/hr_fx_props.rs` (`effect_header` is the one
  page header, also used by vector effects); the settings window, its canvas hooks and Blending
  Options: `panels/hr_fx_window.rs` (re-exported through `hr_fx_props`). On-image points:
  `hr_fx_handles.rs` (also the shared handle look `strokes`/`segment`/`ring`, colours in
  `hr_tokens::handle`, used by Lens Flare); upstream `blur_pins` for pins. Effect pages: `dialogs/layer_style.rs` (`single_body`, `properties_page`, `COMPACT`,
  `add_effect`, `ADD_ORDER`, `kind_label`) and `filter_dialog.rs` `fields_for`. Menu:
  `menus/hr_effects_tabs.rs` (search, tabs, `add_effect_menu`) and `menus/hr_effects_layout.rs`
  (groups by command id). Names: `hr_labels.rs` (`WORDS`, `exact`, `top_menu`). Progress:
  `jobs_ui.rs` `is_effect_render`.

## Files

- **Own files** (delete on removal):
  - engine: `cmd/fx_layer_cmds.rs`, `cmd/fx_layer_cmds/{hr_live,hr_free_order,hr_stage_ids,hr_shown,hr_transfer,hr_fill_split,hr_below_memo,hr_effect_shown}.rs`,
    tests `cmd/fx_layer_cmds/{hr_audit_tests,hr_canvas_edges_tests,hr_everywhere_tests,hr_group_fx_tests,hr_live_audit_tests,hr_stage_mask_tests,hr_perf_tests,hr_background_tests}.rs`,
    `cmd/hr_live_async.rs`, `cmd/hr_live_job.rs`, `cmd/hr_live_preview.rs`, `cmd/hr_live_draft.rs`, `cmd/smart_cmds/hr_incremental.rs`.
  - doc: `src/hr_fill.rs`. compose: `src/hr_canvas_edges.rs`.
  - ui-egui: `panels/hr_fx_props.rs`, `panels/hr_fx_window.rs`, `panels/hr_fx_blend.rs`, `panels/hr_fx_rows.rs`,
    `panels/hr_fx_handles.rs`, `menus/hr_effects_tabs.rs`,
    `menus/hr_effects_layout.rs`; Looks: engine `cmd/fx_layer_cmds/hr_look_group.rs`, ui-egui
    `panels/{hr_look_rows,hr_look_props,hr_looks_library,hr_looks_store}.rs`.
  - shared with smart-objects-io: `crates/io/src/hr_psd_layers.rs` (Photo's layer in PSD `phLy`).
- **Hook points in upstream files** (`git grep -n "fork(live-effects"`; 130+ files):
  - doc `lib.rs` (`Effects::live`, `stage_masks`, `STYLE_STAGE`, `live_active`, `live_group`,
    `masks_in_stack`, `filter_stack`), `effects.rs` (ignore canvas edges);
    format `manifest.rs`/`convert.rs` (`LiveM`).
  - compose `cmyk*.rs`, `composite.rs`, `content.rs`, `extents.rs`, `fx_cache.rs`, `masks.rs`
    (`layer_masks`), `native*.rs`, `proxy.rs`, `uniform.rs`, `viewport.rs`, `lib.rs`;
    gpu `fx.rs`, `fx_passes.rs`, `plan/{lower,planner}.rs`.
  - engine `cmd.rs` (mods, Desaturate, setProps re-render), `lib.rs`, `session/{execute,documents}.rs`,
    `jobs.rs` (async install), `filters.rs` + `filters/validation.rs` (live routing, memory
    admission, `destructive`), `smart_cmds{.rs,/filters.rs,/rendering.rs}`, `layer_style.rs`
    (`build_entry`, Clear Effects), `layer_menu_cmds.rs`, `fx_visibility_cmds.rs`, `fx_view_cmds.rs`,
    `extra_cmds.rs`, `image_cmds.rs`, `ops.rs`, `transform_cmds.rs`, `brush_cmds.rs` (refresh under
    a stroke), `lens_cmds.rs`, `distort_cmds.rs`, `plugin_cmds.rs`, `adjust_cmds.rs`, `edit_cmds.rs`
    (Auto Tone), `layer_multi_cmds{.rs,/damage.rs}`, `color_channels.rs`, `hr_sharp_view.rs`;
    upstream tests that call `upstream_filters_for_test()` / `live_adjustments_for_test()`.
  - io `effects_map.rs` (`PHOTO_MULTI`), `flat.rs`, `psd_export/document.rs` (bake / Smart
    Object export), `psd_import.rs`, `lib.rs`.
  - ui-egui `panels/{smart_ui,layer_drag,layers,layer_row,layer_row_ui,properties,props_layout,mask_props_ui}.rs`,
    `panels.rs`, `dialogs/{layer_style,layer_style/color_picker,filter_dialog,smart_filter_dialog,blur_pins,distort_ui,gallery_ui,liquify_ui,camera_raw_ui/open,palette,hr_palette}.rs`,
    `dialogs.rs`, `menus{.rs,/bar.rs,/items.rs,/invoke.rs,/search.rs,/menu_nav.rs,/native_menu.rs,/enable_rules.rs,/tests.rs}`,
    `menu_catalog.rs`, `app/{frame,targets}.rs`, `canvas.rs`, `canvas/{paint,strokes,canvas_tool_menu}.rs`,
    `input/shortcuts.rs`, `jobs_ui.rs`, `icon_data.rs`, `widgets/buttons.rs`; `apps/photocraft/src/main.rs`.
  - **Untagged bulk changes**: `Layer::surface()` → `source_surface()` wherever engine/io edit
    pixels; `layer.fill_opacity` → `layer.drawn_fill()` in compose and gpu; `stage_masks:
    Vec::new()` in `Effects { .. }` literals; `ignore_canvas_edges` in `Bevel`/`FxCommon` literals.
- **Data and settings**: doc `Effects::live`, `Effects::stage_masks`, `Bevel::ignore_canvas_edges`,
  `FxCommon::ignore_canvas_edges` (`serde(default = "yes")`); `.pcraft` `EffectsM::live: Option<LiveM>`
  (`#[serde(default)]`, `LiveM::stage_masks`); stage params `__hrId`, `__hrChannels`, `__hrVector`;
  smart-object marker `photocraft-effect-layer`; PSD private keys `photoMulti<key>` (in `lfx2`) and
  block `phLy`. No preferences of its own (the background render switch is code, in `main.rs`).
  Memos: `MEMOS` (256 Adjustment Layers), `LIVE_MEMOS` (1024 layers), `hr_incremental::MEMOS`
  (last render of 16 lists), `hr_below_memo::BELOW` (one per Adjustment Layer, up to 16),
  `stack_cache` (64 stages), `hr_pointwise::MEMO` (64 resolved lists); byte budgets from the RAM
  (`smart_cmds/hr_budget.rs`: stages 1/16, partial re-renders 1/8, pictures below 1/32, never
  below the old fixed sizes). Edit › Purge clears them.
- **Shared maps**: `hr_labels.rs` (`FEATURES` Effects rows, `WORDS` Layer Style/Smart Filter →
  Effects, `exact`, `top_menu` Filter → Effects), `GLOSSARY.md` › Effects and masks,
  `COMPONENTS.md` (Effects menu, effect settings in Properties, Adjustment Layer test).

## Depends on / used by

- Needs: upstream smart objects and smart filter stage cache, `layer_style` effects, the
  compositor. Uses [masks](masks.md) (`hr_mask_kit` for every mask thumbnail and menu),
  [artboards](artboards.md) (the stack renders over the layer's artboard).
- Used by: [pixel-effects](pixel-effects.md) (every new pixel effect is a stage), [vector-effects](vector-effects.md)
  (vector stages live in the same list; `hr_vector_native`), [smart-objects-io](smart-objects-io.md)
  (PSD export/import, Convert to Smart Object), [layers-panel](layers-panel.md) (rows, folding),
  [transform](transform.md).
- Removing this area breaks all of those: effects would fall back to upstream's destructive
  filters and Photoshop-order layer styles.

## Removing it entirely

1. Revert every `fork(live-effects` hook line to upstream (`git grep -n "fork(live-effects"`),
   then the untagged bulk changes above (`source_surface` → `surface`, `drawn_fill` →
   `fill_opacity`).
2. Delete the own files listed above and their `mod` lines (`cmd.rs`, `panels.rs`, `menus.rs`,
   `compose/lib.rs`, `doc/lib.rs`, `fx_layer_cmds.rs` submodules).
3. Keep `Effects::live`/`stage_masks` and `LiveM` reading for one release, converting a live
   list back to `Effects::items` + destructive bake on open, so Magnus's files keep their look;
   then drop them. Remove the `photoMulti`/`phLy` PSD handling with smart-objects-io.
4. Pixel effects, vector effects, Fill split and Adjustment Layers must go first or together.
5. Check: `cargo check -p photocraft-doc -p photocraft-compose -p photocraft-gpu -p photocraft-engine -p photocraft-io -p photocraft-ui-egui`,
   `git grep "fork(live-effects"` returns nothing, upstream filter tests pass without
   `upstream_filters_for_test`.

## Building on it

- A new filter/effect is a command in the engine; `filters.rs` routes it live by itself. Give it
  a group in `menus/hr_effects_layout.rs` `MOVES` if its upstream submenu is wrong, aliases in
  `hr_labels.rs` `FEATURES`, and on-image points in `hr_fx_handles::PAIRS` (`*X`/`*Y` params).
- It must work on pixel, Vector layer and one shape (FORK.md rule; test
  `fx_layer_cmds/hr_everywhere_tests.rs`); add a vector-native path in `hr_vector_native` when it
  makes sense.
- Never add a second effect list, menu or settings page: reuse `filter_rows`, `hr_fx_props`,
  `show_add_effect_menu`, `hr_mask_kit`.
- A new input to a render (a doc field the stage reads) must go into `hr_shown::stamp` and, if
  it changes a stage's output, its stage cache key in `rendering.rs`.
- Guards: `hr_stage_mask_tests` (mask mix per pixel), `hr_group_fx_tests`, `hr_audit_tests`,
  `hr_live_audit_tests` (every Filter menu command goes live), `hr_canvas_edges_tests`,
  `hr_shown` tests, `the_canvas_preview_and_redraw_match_a_full_render`.
- Update this file, the UPSTREAM.md entry, GLOSSARY.md and COMPONENTS.md in the same commit.

## On upstream sync

- Code that edits pixels through `Layer::surface()` must use `source_surface()`
  (`grep -rn "\.surface()" crates/engine crates/io`). New compose/gpu `fill_opacity` reads →
  `drawn_fill()`. New compose/gpu group recursions or mask paths need the `live_group()` /
  `masks_in_stack` guards. New `Effects`/`Bevel`/`FxCommon` literals need the fork fields.
- If upstream reshapes `render_in`, `edit_with`, `replace_effects`, `filter_dialog::open`,
  `blur_pins::canvas/draw`, `help_search`, the Filter popup in `menus/bar.rs` or `jobs_ui::dialog`,
  re-attach the hooks there (details in the UPSTREAM.md entries).
- New upstream filter tests that fail because the filter went live: add
  `upstream_filters_for_test()`. A new upstream filter lands in its submenu's group by itself.

## Known weaknesses

- Looks: dragging or stepping an effect out below its Look keeps it in (use Remove from Look);
  the Fill-split shown track ignores a Look's opacity; the library's hover preview renders the
  whole stack synchronously.
- Two row drawers for effects remain (`smart_ui::filter_rows` for the one list,
  `layer_drag::effect_rows` for legacy `Effects::items` on groups/old files). Their painting is
  shared (`hr_fx_rows`, 2026-12-12); the data is not converted, so the clicks still differ.
- PSD export bakes anything Photoshop can't express (effects between filters, painted effect
  masks, channel limits) into pixels; Photo restores it from `phLy` only.
- PSD export writes an Adjustment Layer that isn't all Photoshop adjustments as its rendered
  pixels (Photoshop can't change it live); Imagine restores it from `phLy`. Edit Contents does
  nothing on one.
- An Adjustment Layer with a blur or other non-colour effect renders the whole stack on the CPU
  (partially after the first render). 24 MP test build: 1 layer ~35 ms per dab, 2 stacked ~80 ms,
  3 stacked ~110 ms. Colour-only ones are per tile (~11 ms per dab with 5 of them).
- The GPU path for Adjustment Layers (`planner.rs` `hr_effect_layer`) was planned but not run in
  the cloud (no GPU); a non-Normal blend on a rendered one falls back to the CPU compositor.
- Partial re-renders use one changed rectangle: two dabs far apart re-run the box around both.
  A stage that reads the whole picture (centred distortions, Gradient/Pattern Overlay, Rim Light,
  Shadows/Highlights…) runs whole, and everything above it too.
- The macOS native menu has no Pixel/Vector tabs or search.
- No Select and Mask straight on an effect mask from its own menu (masks area).

## History

- 2026-12-04: Adjustment Layer (effect layers). 2026-12-05/06: Effects list, live filters, free
  order, one list, stage masks, groups/fill layers, background renders, PSD round trip.
- 2026-12-07: adjustments and RAW/Liquify/plug-ins live; Effects menu name; effects drag between layers.
- 2026-12-08: Effects menu tabs, no progress dialog, Ignore Artboard Edges, stale-render fix.
- 2026-12-09: Effects menu layout (search, groups), effects everywhere, rough drag preview, Fill split, fold like a group.
- 2026-12-17: Looks (groups of effects) and the Looks library.
- 2026-12-17: adjustments only as effects (Image › Adjustments, Photoshop adjustment layer kinds,
  Adjustments panel and keys gone; Auto menu; Alt-click → Adjustment Layer; open/PSD conversion).
- 2026-12-12: area review: tags, this doc; global light change re-renders stacked effects;
  dead folded-row code removed; Effects-row double-click folds on every layer; one highlight for
  a selected effect row; effect names written once (`ADD_ORDER` → `KINDS`).
- 2026-12-12: no "…" after effect names in the Effects menu (`hr_effects_tabs::plain_name`).
- 2026-12-17: Layer Styles is its own Effects menu tab (after Pixel and Vector).
- 2026-12-17: double-click on "Effects" folds only the effect rows (`fx_rows_folded`, param
  `rows`); a group's arrow opens and closes its Effects row with its contents.
- 2026-12-17: several effects selected (Ctrl/Shift-click, `hr_fx_select`); Ctrl+D duplicates them.
- 2026-12-17: right-click menus on effect rows and the "Effects" row (`hr_fx_menu`).
- 2026-12-17: Adjustment Layers replace what is below (was drawn over it: 50 % alpha became
  75 %), clipped = base only, Pass Through groups reach below, colour-only ones per tile (old
  adjustment layers convert on open again), background/rough renders, stroke shows while painting,
  stacked ones redraw only around the edit (2 stacked at 24 MP 1.65 s → ~80 ms per dab), caches
  by RAM, Global Light refreshes them, PSD bakes the rest.
- 2026-12-15: partial re-renders (`hr_incremental`, `hr_below_memo`): a dab under 20 Effects
  1.9 s → 0.14 s, under an Adjustment Layer 3.7 s → 0.19 s (3 MP, test build).
- 2026-12-15: Scale Effects / Image Size scale live pixel effects' pixel sizes too
  (`scale_live_effects`, `hr_live_draft::Scaler::scale_by`); Lens Blur's depth is part of its
  stage key (`hr_live_depth::filter_depth_key`).
- 2026-12-17: an effect's Blending Options apply live while dragging (`hr_fx_blend.rs`), for
  every effect kind; upstream's Smart Filter Blending Options dialog (preview thumbnail with a
  spinner, change only on OK) is no longer opened from the UI.
- 2026-12-19: adjustments cleanup (UPSTREAM.md › Adjustments cleanup): Pixel groups alphabetical,
  segmented buttons for 2–3 choices (`widgets/hr_segmented.rs`), Color Lookup's Load LUT…
  (`dialogs/hr_lut_ui.rs`), hover preview of blend modes, Shadows/Highlights, HDR Toning, Match
  Color, Replace Color and Equalize live (`engine cmd/adjust_cmds/hr_live.rs`), one colour box look.
- 2026-12-19: Light review: effect pages fit Properties (dropdown width, label column); handles
  show when the effect is selected; no Layer Styles tab (a Pixel group); Layers footer Pixel and
  Vector buttons (`panels/hr_fx_footer.rs`, `hr_effects_tabs::effect_list_menu`: each its own list alone, no tabs).
- 2026-12-25: a newly added effect is the one selected in Layers (UPSTREAM.md › Fixes from the
  full app test).
- 2026-12-25: pSD files look right in Photoshop, also with Adjustment Layers and effects in any
  order (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: equalize, Replace Color and Match Color work on every kind of layer (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: a PSD with Color to Alpha on an Adjustment Layer opens with its picture again
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: rim Light and Volumetric Light on an Adjustment Layer no longer freeze the window
  (UPSTREAM.md › Fixes from the full app test).

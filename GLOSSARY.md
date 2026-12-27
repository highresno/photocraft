# Glossary: what Magnus calls things, and what the code calls them

Magnus renames things in the UI as the app grows. The code keeps the most generic, stable name
(often upstream's), so a rename touches only the label table and this file, never identifiers.

**How to rename something in the UI**

1. A command (menu item, effect, panel): its row in `FEATURES` in `crates/ui-egui/src/hr_labels.rs`
   (command id, shown name, search aliases); the new name then shows in menus, Search, Layers rows
   and dialog titles. Words or texts that are not one command (Shape → Vector everywhere): `exact` /
   `WORDS` in the same file. English only; other languages and ids are untouched.
2. Update the row below: new UI name. Our old name goes; other apps' names stay as aliases in
   `FEATURES` (Search finds them).
3. Do not rename code identifiers, command ids, file keys or settings keys unless the concept
   itself changed.

Columns: **UI name** (what Magnus sees) | **Code name** (types, modules, command ids) | **Where** |
**Old UI names / notes**.

## App and modes

| UI name | Code name | Where | Old UI names / notes |
|---|---|---|---|
| Duplicate Image… | `image.duplicate` | `hr_labels.rs` `FEATURES` | Duplicate… in the Image menu (until 2026-12-25); Photoshop: Duplicate |
| Flip View Horizontal | `view.flipHorizontal` | `hr_labels.rs` `FEATURES` | Flip Horizontal in the View menu (until 2026-12-25); Photoshop: Flip Horizontal |
| Don't ask again (box on prompts and alerts) | upstream's "Don't show again", `dont_show_again.rs`, `skip` fields | `hr_labels.rs` `exact` | Don't show again (until 2026-12-12) |
| Imagine | `photocraft` (crates, folders, settings), `APP_NAME` | `crates/ui-egui/src/lib.rs`, `hr_app_name.rs` | Photo (2026-12-04..06), PhotoCraft (upstream) |
| Pixel / Vector / Animation (switch) | `ToolOptions::hr_vector_toolbar`, `hr_anim_mode`; `hr_anim::Mode`; commands `view.hrPixelMode`, `view.hrVectorMode`, `view.hrAnimationMode` | `panels/hr_mode_switch.rs` (look, title bar), `panels/hr_vector_toolbar.rs` | toolbar mode |
| Animation mode | `hr_anim`; command `view.hrAnimationMode` | `panels/hr_anim.rs`, `crates/engine/src/cmd/hr_anim*` | third mode |
| Mask per Frame | `Layer::hr_mask_frames` (`HrMaskCell`); commands `anim.maskPerFrame`, `anim.maskDrawing` | `doc/src/hr_mask_frames.rs`, `panels/hr_anim/rows.rs` | mask button on a timeline row; AE: animated mask / roto |
| Draw per Frame | frames group (XMP `hrphoto:layerType="frames"`, drawings `hrphoto:cell`); commands `anim.drawPerFrame`, `anim.drawing`, `anim.setCells`/`copyCells`/`deleteCells`, `anim.newFrameLayer` | `engine/src/cmd/hr_frames_cmds.rs`, docs/fork/animation.md | Frame layer, Drawing layer (2026-12-07, dropped: no separate layer type) |
| Keyframe, Auto Key, key on change | `HrTrack`, `HrKey` on `Timeline::hr_tracks`; `anim.setKey` etc.; `AnimUi::auto_key`, `ToolOptions::hr_anim_key_on_change` | `doc/src/hr_anim.rs`, `engine/src/cmd/hr_anim_cmds.rs` | AE stopwatch (not used) |
| Easing panel (curve, presets) | `hr_anim::ease`; `anim.setEasing`; `ToolOptions::hr_anim_presets` | `panels/hr_anim/ease.rs` | Motion 4 style; replaces the toolbar in Animation mode |
| Onion skin | `ToolOptions::hr_anim_onion` | `doc/src/hr_anim.rs` `apply_with` | |
| Export video… | `anim.exportVideo` | `engine/src/cmd/hr_export_cmds.rs` | Render, Render Queue (aliases) |
| Focus Mode | `window.hrFocusMode`, `Panels::hr_focus`, `hr_focus_windows` (per layout) | `panels/hr_focus_mode.rs`, docs/fork/panels.md | Tab key; search: Zen Mode, Hide UI |
| Tool list | `hr_tool_list`, command `tools.hrToolList` | `tools/hr_tool_list.rs`, tools from `hr_vector_toolbar::every_tool` | Tool wheel, pie toolbar (removed 2026-12-17) |
| Layouts (tabs in the title bar), Window › Layouts | workspaces (`Preferences::workspaces`), `hr_layouts`, `hr_layout_tabs`, `workspace_ui::hr_*` | `panels/hr_layout_tabs.rs`, `menus/hr_layouts.rs`, `menus/workspace_ui.rs`, `hr_labels::submenu`, docs/fork/panels.md | Photoshop: Workspaces; Window › Workspace (until 2026-12-12) |
| Default (layout) | `Essentials` preset, `window.workspace.essentials` | `menus/workspace_ui.rs` | Essentials (upstream) |
| Save as New Layout…, Delete Layout…, Rename Layout…, Lock Layout, Reset to Default | `window.workspace.newWorkspace` / `deleteWorkspace` / `renameWorkspace` / `lockWorkspace` / `resetWorkspace` | names in `hr_labels.rs` FEATURES | New/Delete/Lock Workspace, Reset Workspace (upstream); Save Layout… (until 2026-12-12) |
| Menu (the app icon, File … Help) | `hr_app_menu`, `menus::app_menu`; upstream's `menu_bar` | `menus/hr_app_menu.rs`, `menus/bar.rs`, docs/fork/menus-prompts.md | menu bar (until 2026-12-27) |
| Update button (bottom of the toolbar) / Updates popover | `hr_update` | `crates/ui-egui/src/hr_update/` | Stable = `main`, Experimental = `experimental` |
| Search (Ctrl+Space) | command palette, `hr_palette`; extras `hr_search` | `dialogs/hr_palette.rs`, `hr_search.rs`, engine `cmd/hr_registry.rs` | lists every fork command |
| Favorites, Recent (in Search) | `Preferences::dialogs["hr.search"]` (`favorites`, `recent`); `palette-recent` | `dialogs/hr_palette.rs` | star or Ctrl+D; docs/fork/search-names.md |
| New Document tab | `hr_new_tab` | `canvas/tabs/hr_new_tab.rs` | New dialog |

## Layers

| UI name | Code name | Where | Old UI names / notes |
|---|---|---|---|
| Vector layer | `LayerContent::Shape`, `hr_vector_layer` (group form) | `crates/engine/src/hr_vector_layer.rs` | Shape layer (Photoshop/upstream) |
| Linked Duplicate, linked shape, Follow Position, Reset Position, Unlink | `hr_linked` (XMP `hrphoto:linkedShape` / `linkedFree`); commands `layer.hrLinkedDuplicate`, `layer.hrUnlinkShape`, `layer.hrLinkFollow` | `crates/engine/src/cmd/hr_linked.rs`, `panels/hr_linked_ui.rs` | Blender: linked data / Alt+D; Illustrator: symbol instance; Figma: component instance. Not a Smart Object (those share whole contents) |
| Pixel layer | `LayerContent::Raster` | `crates/doc` | |
| Type layer | `LayerContent::Text` | `crates/doc` | Text layer |
| Adjustment Layer (After Effects style) | effect layer, `photocraft_doc::hr_effect_layer::is_effect_layer`, `layer.new.effectLayer`; replaces the picture below (`compose::hr_effect_layer`) | `crates/engine/src/cmd/fx_layer_cmds.rs` | |
| Colour-only Adjustment Layer (draws per tile) | `fx_layer_cmds::hr_pointwise::resolve` | compositor + GPU LUT passes, no render kept | |
| What an Adjustment Layer sees | `fx_layer_cmds::hr_below::below` (clip base; Pass Through reaches below the group) | | |
| Adjustments (Effects › Pixel group: Curves, Levels …) | `image.adjustments.*` live effects | `crates/ui-egui/src/menus/hr_adjust_menu.rs` | Image › Adjustments (gone 2026-12-17) |
| Adjustment layer (Photoshop kind) | `LayerContent::Adjustment` (only while a file opens and in PSD saves; opened ones become Adjustment Layers, `hr_adjust_layers`) | `crates/doc` | Curves Layer, Levels Layer … (gone 2026-12-17) |
| Smart Object | `LayerContent::Smart` | `crates/doc` | kind chip SMO |
| Transform panel (Position, Rotation, Scale, Size, Pivot) | `window.panel.transform`, `layer.hrPlace`, `cmd/hr_placement.rs` | Window › Transform, `panels/hr_transform_panel.rs` | Blender: N panel › Transform (Location, Dimensions); AE: Anchor Point; was Properties › Transform until 2026-12-17 |
| Pivot | `hrphoto:pivot` (pixel layers), the stored pose's position (others) | Transform panel, `hr_placement` | Blender: Origin; AE: Anchor Point |
| Reset Transform (also for images) | `layer.smartObjects.resetTransform`, `hr_orient_cmds` | Transform panel, right-click, Layer › Smart Objects | search: Reset Image, Reset Rotation |
| Original (an image keeps its original) / Keep Quality When Transforming | `Layer::hr_xform` (`PixelXform`), `general.keepQualityOnTransform` | `crates/engine/src/hr_xform.rs`, docs/fork/transform.md | Affinity: non-destructive pixel layer transforms; replaced auto Smart Object on Free Transform (2026-12-07) |
| Move tool box (Show Transform Controls) | `hr_move_live`, `hr_move_show_transform` | `tools/transform_tool/hr_move_live.rs` | Illustrator: Selection tool bounding box |
| Fill layer | `LayerContent::Fill` | `crates/doc` | kind chip FIL |
| Fill (Fill Opacity) | `Layer::fill_opacity`; `drawn_fill`, `fill_in_stack` | `crates/doc/src/hr_fill.rs` | fades the layer's own pixels; Effects and light effects keep their strength |
| Layer kinds PIX / VEC / TXT / ADJ / SMO / FIL | `hr_layers_finder::kind_of` / `kind_color` | `panels/hr_layers_finder.rs` | one place for kind names and colours |
| Artboard | top-level group with `Layer::artboard()` (`photocraft_doc::Artboard`); model `artboard_cmds::hr_model` | `crates/engine/src/cmd/artboard_cmds/hr_model.rs`; area doc `docs/fork/artboards.md` | Illustrator: Artboard; Figma: Frame |
| Active artboard (= "the canvas") | `artboard_cmds::hr_canvas` (`board_of`, `rect`, `layer_rect`, `flat_board`); shell `canvas/hr_canvas.rs` | `crates/engine/src/cmd/artboard_cmds/hr_canvas.rs` | never `doc.bounds()` / `doc.size` for what Magnus sees as the canvas |
| Artboard Size | `image.canvasSize` (code label "Canvas Size…", shown name in `hr_labels.rs` FEATURES) | `artboard_cmds/hr_model.rs::artboard_size` | Canvas Size (Photoshop) |
| Artboards panel, All Artboards (Layers) | `panels/hr_artboards.rs`, `window.panel.artboards`, `LayersPanelOptions::hr_all_artboards` | `crates/ui-egui/src/panels/hr_artboards.rs` | |
| Fit All Artboards on Screen (Shift+F) | `view.hrFitAllArtboards`, `artboard_ui::fit_all_artboards` | `canvas/artboard_ui.rs` | Illustrator: Fit All in Window |
| Finder (Layers search) | `hr_layers_finder` | `panels/hr_layers_finder.rs` | |
| Expand all / Collapse all (Layers header toggle) | `hr_layers_finder::fold_button`; `layer.setExpanded` + `layer.setEffectsExpanded` with `all` | `panels/hr_layers_finder.rs` | Photoshop: Alt-click a group triangle; folds groups and effects lists alike |
| Fold Effects (double-click on "Effects": hide the effect rows, the row stays) | `DocState::fx_rows_folded`; `layer.setEffectsExpanded` with `rows` | `panels/smart_ui.rs`, `panels/hr_fx_menu.rs` | After Effects: twirl an effect group closed |
| Duplicate Effect (Ctrl+D on selected effect rows) | `layer.liveEffects.duplicate`, `hr_fx_select::duplicate` | `panels/hr_fx_select.rs` | After Effects: Edit › Duplicate (Ctrl+D) on effects |
| Standard / Controls view (Layers) | `LayersPanelOptions::hr_controls` | `panels/hr_layers_controls.rs` | new 2026-12-08; Controls = row switches in the eye column |
| Layer Stripes (Preferences › Appearance) | `interface.layerStripes` (`Interface::layer_stripes`), `hr_layer_stripes` | `panels/hr_layer_stripes.rs` | new 2026-12-09; zebra / alternating row colours; 5 = off |
| Shy (layer) | `Layer::hr_shy`, `layer.setShy` | `crates/engine/src/cmd/hr_shy_cmds.rs`, `panels/hr_layers_controls.rs` | After Effects: Shy; panel-only, never hides on canvas |
| Lock (padlock on the row) = full lock | `Locks::all`; `layer.lockLayers`; guard `hr_lock_guard` | `crates/engine/src/hr_lock_guard.rs`, `panels/layer_row.rs` | Photoshop: Lock All; Illustrator: Lock; Blender: Disable Selection. Partial locks (Pixels, Position, Transparency, Artboard) only in Lock Layers… |
| Unlock All Layers, Lock Others (Alt-click padlock) | `layer.unlockAll`, `layer.lockOthers` | `crates/engine/src/cmd/hr_lock_cmds.rs` | Illustrator: Unlock All, Lock Others; new 2026-12-10 |
| Locked toast ("Layer … is locked" + Unlock) | `hr_lock_toast`, toast card `widgets/hr_toast.rs` | `crates/ui-egui/src/hr_lock_toast.rs` | replaced Photoshop's locked-layer alert dialogs 2026-12-10 |
| Generative layer | `hrgen:data` in layer XMP | `hr_genfill_ui.rs`, `engine/src/hr_genfill_cmds.rs` | |
| Copy Full Layers (Ctrl+Alt+C) | `edit.copyFullLayers` (`copy_full`) | `crates/engine/src/cmd/edit_cmds.rs` | new 2026-12-08; Copy (Ctrl+C) = what the canvas shows |

## Effects and masks

| UI name | Code name | Where | Old UI names / notes |
|---|---|---|---|
| Effect (everywhere) | `smartFilter`, `liveEffect`, `fx`; commands `layer.smartFilter.*` | `hr_labels.rs` `WORDS` | Smart Filter, Live Effect (in History and notices, until 2026-12-25) |
| Effects (on a layer) | layer style, `lfx`, `layer.layerStyle.*`, `layer.liveEffects.*` | `dialogs/layer_style.rs`, `panels/hr_fx_props.rs` | Layer Style, Smart Filters (upstream) |
| Effects menu | menu path `"Filter"` | `hr_labels::top_menu` | Filter |
| Look (a named group of effects in a layer's Effects list; saved ones in the Looks library) | "look group": a stage with command `layer.liveEffects.look` (`photocraft_doc::LOOK_STAGE`) and its effects marked `__hrLook`; file `.look` in `Documents\Imagine\Looks`; not the pixel effects in `hr_looks_cmds` / `algo::hr_looks` (Progressive Blur etc.), an older use of the word | `engine/src/cmd/fx_layer_cmds/hr_look_group.rs`, `ui-egui/src/panels/hr_look_rows.rs`, `hr_look_props.rs`, `hr_looks_library.rs`, `hr_looks_store.rs` | new 2026-12-17; aliases Preset, Effect Preset, Effect Group, Recipe |
| Looks library | `window.hrLooksLibrary` popover | `panels/hr_looks_library.rs` | new 2026-12-17 |
| Pixel / Vector (tabs) | the Effects menu's two tabs: the `"Filter"` rows / `hr_vector_fx*` | `menus/hr_effects_tabs.rs` | Pixel Effects / Vector Effects (until 2026-12-09); Add Effect submenus (until 2026-12-08) |
| Last Effect | `filter.lastFilter` | `hr_labels::exact` | Last Filter |
| Layer Styles (group), Light, Generate, Correct, Classic | Pixel tab groups; the `"Filter"` submenus stay upstream's in code (Render, Other, Blur Gallery, Video) and `layer.layerStyle.*` for Layer Styles (Drop Shadow … Blending Options; the whole string "Layer Styles" is kept by `hr_labels::exact`, other texts still say Effects) | `menus/hr_effects_layout.rs` (`MOVES`, `SUBMENUS`, `GROUPS`) | Render, Other, Blur Gallery, Video (until 2026-12-09); Shadow & Glow, Layer Effects (earlier names of the Layer Styles group, 2026-12-09) |
| (the list of vector effects) | `hr_vector_fx_list::VECTOR_EFFECTS` (command id, icon, group) | `panels/hr_vector_fx_list.rs` | one list; names come from the engine label + `FEATURES` |
| Ignore Artboard Edges (Bevel & Emboss, Inner Shadow, Inner Glow, Satin, Stroke) | `Bevel::ignore_canvas_edges`, `FxCommon::ignore_canvas_edges`, param `ignoreCanvasEdges`, `hr_canvas_edges` | `crates/compose/src/hr_canvas_edges.rs` | canvas edge = artboard edge; new 2026-12-08 |
| Glow | `filter.stylize.hrSmartGlow`, `Look::SmartGlow` | `crates/algo/src/hr_looks/glow.rs`, `engine/src/hr_looks_cmds.rs` | Effects › Light; styles Bloom, Fog Glow, Streaks, Diffusion, Film Halo; aliases Neon, Bloom, Glare, Starburst, Halation, Diffusion; Smart Glow (until 2026-12-17) |
| Rim Light, Volumetric Light | `filter.render.hrRimLight`, `filter.render.hrVolumetricLight`, `Look::RimLight`/`VolumetricLight` | `crates/algo/src/hr_looks/{rim,volumetric}.rs` | Effects › Light; aliases Back Light, Light Rays, God Rays |
| CPU / GPU tag (on an effect's row in Layers); Draw Effects on the Graphics Card (GPU) (Preferences › Performance) | `hr_gpu_looks::row_tag`; `performance.effectsOnGpu`; `hr_looks::gpu::GpuLooks` | `crates/ui-egui/src/hr_gpu_looks.rs`, `crates/algo/src/hr_looks/gpu.rs`, `crates/gpu/src/hr_looks.rs` | GPU = drawn by the graphics card, CPU = by the processor (also a fall back) |
| Blur (one effect; Type: Gaussian, Box, Surface, Smart, Average · Motion, Path, Spin, Zoom · Lens, Shape, Field, Iris, Tilt-Shift, Progressive) | the stage keeps its type's own command (`filter.blur.*`, `filter.blurGallery.*`, Zoom = `filter.blur.radialBlur` method zoom); `hr_blur::TYPES`, switch `layer.liveEffects.setBlurType`, per-type settings in param `__hrBlurTypes`; the menu row is `filter.blur.gaussianBlur` | `engine/src/cmd/hr_blur.rs`, `ui-egui/src/panels/hr_blur_ui.rs` | Gaussian Blur…, Motion Blur…, Radial Blur…, the Blur Gallery and every other separate blur (until 2026-12-17); a Layers row says "Motion Blur" |
| Blur (a Blur type's main strength) | the type's own key: `radius`, `distance` (Motion), `speed` (Path), `blurAngle` (Spin), `amount` (Zoom), `blur` (Field, Iris, Tilt-Shift) | `panels/hr_blur_ui.rs` `FORMS` | Radius, Distance, Speed, Blur Angle, Amount (until 2026-12-17) |
| Progressive Blur, Tonal Contrast | `filter.blur.hrProgressiveBlur`, `filter.sharpen.hrTonalContrast` | `crates/algo/src/hr_looks/{progressive,tonal}.rs` | aliases Gradient Blur, Clarity, Local Contrast |
| Dither, Scanlines (Retro) | `filter.retro.hrDither`, `filter.retro.hrScanlines` | `crates/algo/src/hr_looks/{dither,scanlines}.rs` | aliases 1-Bit, Pixel Art, CRT |
| Camera (group) | `"Camera"` submenu of `filter.camera.*` | `menus/hr_effects_layout.rs` `GROUPS` | Pixel tab group: Chromatic Aberration, Vignette, Film Grain; new 2026-12-17 |
| Chromatic Aberration | `filter.camera.hrChromaticAberration`, `Look::ChromaticAberration` | `crates/algo/src/hr_looks/chroma.rs` | Type Lens / Straight; aliases RGB Split, Color Fringe, Prism |
| Vignette | `filter.camera.hrVignette`, `Look::Vignette` | `crates/algo/src/hr_looks/vignette.rs` | Style Natural / Color; Midpoint (param `midpoint`); aliases Lens Vignette, Dark Corners |
| Film Grain | `filter.camera.hrFilmGrain`, `Look::FilmGrain` | `crates/algo/src/hr_looks/grain.rs` | not the gallery's `filter.gallery.filmGrain` (Classic › Filter Gallery); aliases Grain, Film Noise |
| Glitch, VHS (Retro) | `filter.retro.hrGlitch`, `filter.retro.hrVhs` | `crates/algo/src/hr_looks/{glitch,vhs}.rs` | aliases Datamosh, VCR, Tape (VHS was a Scanlines alias until 2026-12-17) |
| Text Art (Retro) | `filter.retro.hrTextArt`, `Look::TextArt` | `crates/algo/src/hr_looks/text_art.rs`, engine `cmd/hr_text_art.rs` | Types ASCII, Code Rain, Blocks, Custom; aliases ASCII, Matrix, Code Rain; was Dither's ASCII style (until 2026-12-17) |
| Puppet Warp, Perspective Warp (Distort) | `filter.distort.hrPuppetWarp`, `filter.distort.hrPerspectiveWarp` (live; params `pins` / `planes`, `intensity`); upstream's `edit.puppetWarp` / `edit.perspectiveWarp` stay unlisted | engine `cmd/hr_warp_fx.rs`, ui `panels/hr_warp_handles.rs` | Edit › Puppet Warp / Perspective Warp (until 2026-12-19); Mode Warp / Layout; aliases Puppet Pin, Corner Pin |
| Depth Fog (Light) | `filter.render.hrDepthFog`, `Look::DepthFog` | `crates/algo/src/hr_looks/fog.rs` | Depth From Depth Model / Gradient; aliases Fog, Mist, Haze, Atmosphere |
| Preset (effect field) | param `preset` (+ stage keys `__hrPreset`, `__hrPresetValues`) | `panels/hr_fx_presets.rs`, engine `cmd/hr_fx_presets.rs` | picking fills fields, a change by hand → Custom; Image Trace uses the same rule |
| Animate, Animation Speed | params `animate`, `animationSpeed`; stage key `__hrFrame` | engine `cmd/hr_fx_clock.rs`, algo `hr_looks/kit.rs` `clock` | effects that change every frame by themselves (Film Grain, Glitch, VHS, Text Art) |
| Vector effect (Symmetry, Offset Path, Lattice Warp, Trim Path, Roughen, Zig Zag, Round Corners, Pucker & Bloat, Twist, Repeat, Blend, Copy Shape, Halftone, Line Fill, Scribble Fill) | live stage `vector.fx.*` (`is_vector_stage`), `hr_vector_fx::Op`, `more::Fx` | `cmd/hr_vector_fx*.rs`, `panels/hr_vector_fx*.rs`; area doc `docs/fork/vector-effects.md` | Lattice Warp was Warp (2026-12-07); never "Envelope Distort" |
| (an effect's result shapes) | generated shapes, XMP `hrphoto:fxOf`, `hr_vector_fx::is_generated` / `source_of` | `cmd/hr_vector_fx.rs` | never listed, picked or edited; the drawn shape is the *source* |
| Apply (on a vector effect) | `vector.effects {"apply": index}`, `hr_vector_fx::expand` | `panels/hr_vector_fx_ui.rs` | Expand (until 2026-12-07) |
| Apply Vector Effects | `layer.effects.applyVector` | `cmd/hr_apply_effects.rs` | |
| (Stroke / Color Overlay drawn as vectors) | vector-native stage, params `__hrVector`, `is_vector_filter` | `cmd/hr_vector_native.rs` | |
| Copy Shape | vector effect `vector.fx.copyShape` (`more::CopyShape`) | `cmd/hr_vector_fx_copy.rs` | new 2026-12-08 |
| Each Path Separately | Trim Path's `individually` | `cmd/hr_vector_fx_more.rs` | Each subpath on its own (until 2026-12-08) |
| Apply To (Fill, Stroke) | fill patterns' `fill` / `stroke` (`more::Targets`) | `cmd/hr_vector_fx_more.rs` | new 2026-12-08 |
| Add Effect menu (Layers fx button, the "Effects" row's +) | the Effects menu itself, `dialogs/layer_style.rs` `show_add_effect_menu` → `menus/hr_effects_tabs.rs` `add_effect_menu` | `menus/hr_effects_tabs.rs` | layer styles only (2026-12-08 to 2026-12-09) |
| Effect settings window (double-click an effect) | effect overlay, `hr_fx_props::show_overlay`, on-image points `hr_fx_handles` | `panels/hr_fx_props.rs` | Layer Style dialog (upstream, retired 2026-12-06) |
| Apply All Effects | `cmd::hr_apply_effects` | engine | Rasterize Layer Style |
| Layer mask | `Layer::mask`, `MaskRef::Layer`, mask kind `"layer"` | `crates/doc`, `panels/hr_mask_kit.rs` | |
| Vector mask | `Layer::vector_mask`, `MaskRef::Vector`, mask kind `"vector"` | `crates/doc`, `panels/hr_mask_kit.rs` | |
| Layer Mask (on an effect) | `Effects::stage_masks`, `MaskRef::Effect`, mask kind `"effect"` | `panels/hr_mask_kit.rs`, `hr_mask_props.rs` | Effect Mask (until 2026-12-09); one effect's own mask, keyed by `"__hrId"` |
| Layer Mask (on the Effects list) | smart filter mask, `SmartObject::filter_mask`, `MaskRef::Effects`, mask kind `"effects"` | `panels/hr_mask_kit.rs`, `hr_mask_props.rs` | Effects Mask (until 2026-12-09), Filter mask, Shared Effects Mask (menus until 2026-12-12); menu rows "Delete / Disable Layer Mask of All Effects" |
| Mask overlay (Show Overlay, Overlay Opacity, Overlay Color) | rubylith, `prefs.layer_mask_overlay` {color, opacity, show}, `\` = `layer.toggleMaskOverlay` | `panels/hr_mask_props.rs`, `hr_mask_overlay.rs`, `tools/hr_vector_mask_view.rs` | one setting for every mask; Vector Mask Overlay Strength/Color (until 2026-12-09) |
| Lens Flare | `filter.render.hrLensFlare`, `FilterParams::HrLensFlare`, `hr_flare*` | `crates/algo/src/hr_flare.rs`, `dialogs/hr_flare_pins.rs` | upstream's single flare is "Classic Lens Flare…"; aliases Flare, Anamorphic Flare |
| Light Leak (leaks placed by hand, each with its own settings) | `filter.render.hrLightLeak`, `Look::LightLeak`, leak `n` = `LEAK_KEYS` + `n` (`x1`…`prismAngle16`; Blob, Edge), Prism, `__selected` | `crates/algo/src/hr_looks/light_leak.rs`, `engine/src/hr_light_cmds.rs`, `panels/hr_light_handles.rs`, `panels/hr_light_ui.rs` | Effects › Light; presets Prism, Warm Film, Cool Light (per leak); the Leaks slider and Random (until 2026-12-19); aliases Light Leaks, Film Burn, Prism |
| Studio Lights | `filter.render.lightingEffects`, `FilterParams::LightingEffects` (`lights` list), `hr_lights.rs` | `crates/algo/src/render.rs`, `dialogs/hr_lights.rs`, `panels/hr_fx_handles.rs` (lamp and target dots), `panels/hr_studio_lights_outline.rs` (reach on the image) | Lighting Effects (upstream / Photoshop, until 2026-12-19; kept as alias) |
| Bokeh | `filter.render.hrBokeh`, `Look::Bokeh` (Blades, Edge, Source, area `centerX/centerY/spread`, Drift) | `crates/algo/src/hr_looks/bokeh.rs`, `hr_looks/sprites.rs` | Effects › Light; presets Night City, Glitter, Soft; aliases Light Orbs, Sparkles (the Blur type Lens is a different thing: it blurs) |
| Fractal Noise | `filter.render.hrFractalNoise`, `Look::FractalNoise` (Fractal Type, Noise Type, Overflow, Sub Settings, Evolution, `gradient` like Gradient Map's) | `crates/algo/src/hr_looks/fractal_noise.rs`, `engine/src/hr_noise_cmds.rs`, `panels/hr_noise_ui.rs` | Effects › Generate, after Clouds (Clouds stays as it is); After Effects' name; aliases Turbulent Noise, Noise Texture, Perlin Noise |
| Extrude | `filter.stylize.hrExtrude` (`EXTRUDE_STAGE`), `Look::Extrude` (Straight, Vanishing Point) | `crates/algo/src/hr_looks/extrude.rs`, engine `hr_extrude_cmds.rs`, `cmd/hr_vector_extrude.rs` | Effects › Layer Styles; aliases 3D Extrude, Block Shadow, Long Shadow. Not `filter.stylize.extrude`, the original's blocks filter (hidden) |
| Dust | `filter.render.hrDust`, `Look::Dust` (specks, Hairs, Depth) | `crates/algo/src/hr_looks/dust.rs`, `hr_looks/sprites.rs` | Effects › Light; presets Fine, Heavy, Snow; aliases Dust Particles, Specks, Film Dust |
| Pond Ripple | `filter.distort.zigZag`, `FilterParams::ZigZag` (`style` pondRipples/outFromCenter/aroundCenter, ellipse `centerX/centerY/radiusX/radiusY`) | `crates/algo/src/distort2.rs`, `panels/hr_distort_handles.rs` | ZigZag (upstream / Photoshop, until 2026-12-19; kept as alias) |
| Wave | `filter.distort.wave`, `FilterParams::Wave` (+ `horizontalScale`, `verticalScale`, `phase`) | `crates/algo/src/distort.rs` | takes over Ripple (`filter.distort.ripple`, out of menu and Search 2026-12-19; old files still render it); alias Ripple |
| Displace › Source | `filter.distort.displace` `sourceLayer` (layer id; -1 none, -2 the kept image), embedded map `__displacePsd` + `mapName` | `engine/src/cmd/hr_displace_source.rs`, `dialogs/hr_displace_ui.rs` | Map Document / map file fields (upstream; still in the command) |
| (Effects group of a shape's copies) | generated group, `hr_vector_fx::finish_held`, named "<shape> (Effects)" | `cmd/hr_vector_fx.rs` | hidden in Layers; runs a shape's pixel effects once on all its Repeat/Symmetry results; new 2026-12-09 |
| Rough preview while dragging | `cmd::hr_live_draft` | engine, `jobs_ui::tick` | slow Effects render reduced while the pointer is down; new 2026-12-09 |

## Tools and panels

| UI name | Code name | Where | Old UI names / notes |
|---|---|---|---|
| (removed) Slice, Slice Select, Count, Measurement Log and Scale | `Tool::Slice`, `Tool::SliceSelect`, `Tool::Count`; `slice.*`, `count.*`, `measurementLog.*` | `hr_removed.rs` (one list) | removed from the UI 2026-12-25; engine commands kept for old files and actions |
| Brush popup (right-click with a brush: Size, Hardness, Flow, active brush, folding Brushes library; colour wheel with Switch/Default beside it) | Brush Preset picker, `brush_picker`, `hr_brush_popup` (`library_open`, `active_row`), `hr_brush_wheel` | `tools/brush_picker.rs`, `tools/hr_brush_popup.rs`, docs/fork/brushes.md | Photoshop: Brush Preset picker |
| Hardness drag (Shift+right-drag) | `brush_resize::is_hardness_gesture`, `DragValue::Hardness` | `tools/brush_resize.rs` | size drag is Alt+right-drag (size only here); Ctrl+right-drag until 2026-12-19 |
| Flow drag (Ctrl+right-drag) | `brush_resize::is_flow_gesture`, `DragValue::Flow`, `has_flow` | `tools/brush_resize.rs`, `input/hold_keys.rs` | Photoshop: none (Flow is in the options bar) |
| Brush cursor colour fill | `Shape::FilledCircle`, `tool_cursor::filled_circle`, `canvas::hr_brush_fill` | `canvas/tool_cursor.rs`, `tools/brush_cursor.rs` | Brush and Color Replacement colour; other painting tools grey (`Tokens::hr_cursor_neutral_fill`) |
| Steady brush cursor (the cursor stays where a right-drag began and changes live) | `brush_resize::hr_steady`, `canvas::brush_tip_cursor`, `tool_cursor::hr_painted` | `tools/brush_resize.rs`, `canvas.rs` | replaces the red brush preview while dragging; the red one stays for Standard/Precise cursors |
| Shared Eraser brush (the Eraser uses the Brush's brush) | `hr_shared_eraser_brush::slot` | `tools/hr_shared_eraser_brush.rs`, `canvas/paint_mouse.rs` | Photoshop keeps one brush per tool |
| Pathfinder panel | `window.panel.mergeShapes`, `vector.pathfinder` | `panels/hr_vector_panels.rs`, `engine/src/cmd/hr_pathfinder_cmds.rs` | Merge Shapes panel (until 2026-12) |
| Align panel (Align To: Selection, Key Object, Artboard) | `window.panel.align`, `align.objects/distribute/distributeSpacing` | `panels/hr_vector_panels.rs`, `cmd/layer_multi_cmds/hr_align.rs` | key object = the active layer; upstream's `layer.align.*` stay |
| Stroke panel | `window.panel.stroke`, `shape.edit` `stroke` | `panels/hr_stroke_panel.rs` | |
| Weight (text) | `thickness`, the `wght` axis, `CharStyle::thickness` | `cmd/hr_text_look.rs`, `crates/text/src/hr_weight.rs` | Faux Bold (`faux_bold`, old files only) |
| Stroke (text) | `strokeWidth`, `strokeColor`, `strokePosition`, `strokeCorners`, `TextStroke` | `cmd/hr_text_look.rs`, `crates/text/src/render/hr_stroke.rs` | the Stroke effect is another thing |
| Fill and Stroke chips | foreground / background in a vector context, `hr_shape_paint` | `tools/hr_shape_paint.rs`, `panels/toolbar.rs` | the colour chips outside a vector context |
| Gradient fill (on a vector shape) | `Fill::Gradient` on `ShapeLayer.fill`, `vector.gradientFill` | `cmd/hr_vector_paint_cmds.rs`, `tools/gradient_ui.rs` | edited like a Gradient Fill layer |
| Shape Builder | `hr_shape_builder` | `tools/hr_shape_builder.rs` | |
| Scissors | `Tool::Scissors`, `path.cut` | `tools/hr_scissors.rs`, `cmd/path_edit_cmds/hr_cut.rs` | |
| Width, width point, Profile (varying stroke width) | `Tool::Width`, `ShapeStroke.widths`, `WidthPoint`, `WidthProfile`, `shape.edit` `stroke.widths` | `tools/hr_width_tool.rs`, `panels/hr_width_profiles.rs`, `doc/src/hr_width.rs`, `vector/src/hr_width.rs` | a point's `auto` = hidden helper on closed shapes |
| Vector Pencil, Smooth, Knife, Vector Eraser, Rotate, Reflect, Scale, Shear | `Tool::VectorPencil` … `Tool::Shear`, `vector.pencil/smoothAlong/knife/erase/transformTool` | `tools/hr_vector_tools.rs`, `cmd/hr_vector_tools_cmds.rs` | Vector Brush (removed 2026-12-09) |
| Live Corners (corner widget, Corner: field) | `path.roundCorners`, XMP `hrphoto:liveCorners` | `tools/hr_live_corners.rs`, `engine/src/hr_live_corners.rs`, `vector/src/hr_round.rs` | |
| Smart Guides (path tools) | `hr_path_guides` | `tools/hr_path_guides.rs` | |
| Join, Cut Path at Selected Anchor Points | `path.join`, `path.cutAtAnchors` | `cmd/path_edit_cmds/hr_join.rs`, `tools/hr_anchor_edit.rs` | |
| Free Transform Path (box on selected anchors) | `path.transformAnchors` | `tools/hr_path_transform.rs` | |
| Image Trace | `hr_trace` | `hr_trace_ui.rs`, `panels/hr_trace_panel.rs` | |
| Generative Fill / Expand | `image.generativeFill`, `image.generativeExpand` | `hr_genfill_ui.rs` | |
| Remove tool (Local / Cloud / Native) | `remove_ai`, LaMa | `crates/algo/src/remove_ai.rs` | |
| Object Selection (AI), Select Subject, Remove Background | `tools.select.objectSelection`, `select.subject`, `layer.removeBackground`; models SAM 2.1 / BiRefNet in `photocraft_ml` | `crates/algo/src/segment/ai.rs`, `crates/ml`, docs/fork/ai-selection.md | Object Finder = hover highlight; search: Magic Select, Remove BG. Refine click = ⇧/⌥ on the object just picked adds/removes a part (`select.object` answers `"refined": true`) |
| Swatch Picker / Style Picker | `hr_swatch_pick`, `hr_style_picker` | `dialogs/hr_swatch_pick.rs`, `tools/hr_style_picker.rs` | |
| Pixel and Vector colours (each side keeps its own foreground/background) | `hr_color_sides`, `Sides` | `tools/hr_color_sides.rs`, docs/fork/colour.md | In Vector the chips are Fill and Stroke |
| Swatches folder | swatch group, `Group<Swatch>`, `swatches.*Group` | `panels/swatches_ui/hr_view.rs`, `cmd/swatch_cmds.rs` | Photoshop: swatch group. Swatch names are unique per folder (`group` param picks which) |
| Contextual task bar | `hr_context_bar`, `widgets::task_bar` | `tools/hr_context_bar.rs` | |
| Save prompt | discard prompt, `hr_menu_prompt` | `dialogs/discard_ui/hr_popover.rs` | Unsaved changes dialog |
| Color Picker (popover) | `color_picker_ui::hr_popover` | `dialogs/color_picker_ui/hr_popover.rs` | |
| Color panel | `hr_live::color_panel` (upstream `color_panel_ui` unused) | `dialogs/color_picker_ui/hr_live.rs` | Shows the Color Picker's face, live. |
| Bleed Guide | `view.newBleedGuide`, `hr_bleed_guide` | `dialogs/hr_bleed_guide.rs`, engine `edit_cmds.rs` `new_bleed_guides` | |
| Guide colour boxes | `color_swatch_row`, `GUIDE_COLORS` | `dialogs/new_guide_ui.rs` | the Color dropdown (until 2026-12-05) |
| Math in number fields | `numeric_expression` (`completed`, `strict`), `widgets::parse_num` | `widgets/numeric_expression.rs` | |
| Point Text / Paragraph Text | `type.convertToPointText`, `type.convertToParagraphText` | `canvas/canvas_tool_menu.rs` (`type_layer_menu!`) | Illustrator: Point Type / Area Type |
| Edit Artboards | `hr_edit_artboards` | `tools/hr_edit_artboards.rs` | |
| Grid Overlays (Grid popout: Composition, Frame, Safe Zones, Social Media, Overlay Image) | `Document::hr_overlays` (`photocraft_doc::hr_overlays::Overlays`); commands `view.overlays.*`, `view.overlay.<guide>` | `canvas/hr_overlays.rs`, `panels/hr_overlays_popout.rs`, docs/fork/guides-fields-text.md | AE: Proportional Grid, Title/Action Safe; Lightroom: crop overlays; Resolve: Safe Area; monitors: frame lines |
| Center Cross, Corner Diagonals (composition guides) | `CropOverlay::Center`, `CenterDiagonal` | `tools/crop_overlay.rs` (Crop and Grid) | Blender: Center, Center Diagonal |

## Files, import and export

| UI name | Code name | Where | Old UI names / notes |
|---|---|---|---|
| Imagine file (`.imagine`, "Imagine (*.imagine)") | native format, `photocraft-format` (`EXTENSION`; `.pcraft` = `LEGACY_EXTENSION`, opened only) | `crates/format`; default in `app/files.rs`; `ui-egui/src/hr_file_format.rs` | `.pcraft` (until 2026-12-17); "Photo" (Save As list until 2026-12-07); the default save format since 2026-12-06 |
| Imagine Build (File Info: Created with, Last saved with) | `HrBuilds`, `BuildStamp` (`metadata.hr_builds` in the manifest) | `crates/doc/src/hr_builds.rs`, `ui-egui/src/hr_file_format.rs` | |
| Export Vector (SVG, Illustrator) | `file.export.hrVector`, `hr_vector_export` | `crates/io/src/hr_vector_export.rs`, `ui-egui/src/hr_vector_export_ui.rs` | search: Export SVG, Save as AI; docs/fork/smart-objects-io.md |
| Paste (SVG from another app) | `edit.paste {"as":"vector"}`, `hr_multi::vector_layer`; `smart_svg_ui::offer_paste_as` | `crates/engine/src/cmd/vector_clipboard/hr_multi.rs`, `smart_svg_ui/paste_as.rs` | Paste dialog (2026-12-05 to 12-07) |
| Paste as Smart Object | `edit.pasteSpecial.hrPasteAsSmartObject`, `edit.paste {"as":"smartObject"}` | `smart_svg_ui/paste_as.rs` | Photoshop: Paste as Vector Smart Object |
| Vector Smart Object | `LayerContent::Smart` with an SVG/AI/PDF/EPS source | `crates/doc`, `smart_svg_ui.rs` | Edit Contents: SVG opens in an Imagine tab, AI/PDF/EPS in Illustrator |
| Copy (vectors to After Effects) | `hr_ae_shapes` (plan `imagine-ae-shapes`, clipboard `Imagine.AEShapes`) | `crates/engine/src/hr_ae_shapes.rs`, `ui-egui/src/hr_vector_copy.rs` | read by the Vector Paste panel in AE (highresno/vector-paste) |
| Copy (vectors to other apps) | `hr_vector_copy`, `hr_path_clipboard`, `path.hrCopy` | `ui-egui/src/hr_vector_copy.rs`, `hr_path_clipboard.rs`, `engine/src/cmd/edit_cmds/hr_path_copy.rs` | SVG + PDF next to the image on the Windows clipboard |

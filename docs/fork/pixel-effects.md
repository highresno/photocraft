# Pixel effects

Slug: `pixel-effects` · Code tag: `fork(pixel-effects)` · Last reviewed: 2026-12-12

The effects of our own on the **Pixel** tab of the Effects menu, and the upstream render filters
we made live. They are ordinary filters: the [Live Effects core](live-effects.md) makes each one a
stage in a layer's Effects list (eye, own mask, order, Adjustment Layers), and the same command
with `"destructive": true` edits pixels.

## What Magnus sees

- **Blur** (top of the Pixel tab): ONE effect for every blur. A **Type** dropdown at the top of its
  settings, in three groups with lines between them: Gaussian, Box, Surface, Smart, Average ·
  Motion, Path, Spin, Zoom · Lens, Shape, Field, Iris, Tilt-Shift, Progressive. The fields under it
  change with the type; each type keeps its own settings when you switch away and back. A new Blur
  starts as Gaussian. A Layers row says which ("Motion Blur"). Selected in Layers, a Blur shows
  its handles (centre, pins, lines) on the image without opening its window; they take the mouse
  only on a handle. Search lists every type as its own row ("Blur  Effects › Blur › Zoom"),
  found by its name and other apps' names (Zoom Blur, Tilt-Shift, Bokeh…); picking one adds a Blur
  already of that type. Old files: Blur/Blur More become a small Gaussian, Radial Blur's Spin becomes Spin.
  (UPSTREAM.md › One Blur effect)
- **Lens Flare** (Effects › Light): any number of flares, placed and tuned on the image. Click
  adds a flare, drag moves (Alt copies), the dashed oval sizes and stretches it, the small ring
  sets intensity (one turn = 300 %), the square turns it (Shift 15°), the diamond is the optical
  centre the ghosts line up through. Per flare: lens preset (Zoom, 35mm, 105mm, Anamorphic), tint,
  size, stretch, intensity, angle, and folding groups with an on/off box each: Core, Glow,
  Starburst (FFT diffraction from the aperture), Ghosts (ray-traced from lens data, coatings),
  Streak, Aperture, Lens Dirt. Light from Image makes the picture's own highlights flare. Every
  value and the optical centre can be keyframed. Flares follow their layer when it moves, scales
  or turns, also on an empty layer. Upstream's single flare is "Classic Lens Flare…" (Classic
  group). (UPSTREAM.md › Lens Flare)
- **Glow** (Effects › Light; was Smart Glow until 2026-12-17): glow like a 3D renderer's glare on
  an emissive surface; Style Bloom / Fog Glow / Streaks (Rays, Angle) / Diffusion / Film Halo,
  Glow From Bright Areas (Threshold, Softness) / Whole Layer (Light Over Shape), Size 1–500,
  Strength 0–400 % (100 = natural; past it the core runs to white), Color + Tint. The form
  shows only the fields the Style uses (`panels/hr_glow_ui.rs`). (› Smart Glow)
- **Light Leak, Bokeh, Dust** (Effects › Light, after Lens Flare): light over the picture, also on
  an empty layer above it. Each has a Preset menu (Light Leak: Prism, Warm Film, Cool Light; Bokeh:
  Night City, Glitter, Soft; Dust: Fine, Heavy, Snow; changing a value by hand makes it Custom) and
  (Bokeh, Dust) a Seed with Random. **Light Leak**: up to 16 leaks placed by hand (a press on the
  picture adds one with the selected leak's look; Alt-click or Delete removes one; chips
  1 2 3 + − above the fields pick, add, remove), each with its own settings shown when it is
  selected: its own Preset, Type Blob (soft glow round a bright crescent) or Edge (warm film burn
  from the frame's edge), Size, Angle, Intensity, Softness, Tint, Image Color and a Prism section
  that splits the crescent's edges into a rainbow (Strength, Width, Angle). Params: leak `n`'s
  keys are `hr_light_cmds::LEAK_KEYS` + `n`; old effects' shared values go to every leak.
  **Bokeh**: out-of-focus discs, octagons by default (Blades 0–12, under 3 = round), Edge (bright
  rim), Softness, Size and Size Variation. **Dust**: specks and thin Hairs, Depth = how many specks
  are near the lens (big and soft). Both take Source Scatter or Bright Areas (Threshold) and gather
  in an area. Colour: Tint mixed with the picture's colour under each mark (Image Color). Selected
  in Layers they show their handles on the image: every leak's centre (select, move) and the
  selected leak's ring dot (turn and size); the area's centre and rim. Drift moves every disc and speck along its own path:
  key it for floating dust. Every value can be keyframed. (UPSTREAM.md › Light Leak, Bokeh and Dust)
- **Extrude** (Layer Styles, after Stroke): sides behind the layer's own shape, straight back or
  toward a vanishing point; colour from the front, own or gradient; Fade; Global Light or own angle;
  handles on the image (`panels/hr_extrude_ui.rs`). Vector sides on Vector layers: see
  [vector-effects](vector-effects.md). To remove: the files and hooks listed there. (› Extrude)
- **Rim Light** (Light): up to three coloured lights behind the subject, lighting its edge; the
  subject is a cut-out layer's alpha, else the Select Subject model. **Volumetric Light** (Light):
  a light with beams and haze by depth; centre handle on the image; depth from the Depth Anything
  model when downloaded, else "the top is farther". (› Light and retro effects)
- **Progressive Blur** (Blur): sharp to blurred along a direction. **Tonal Contrast** (Sharpen):
  local contrast per shadows/midtones/highlights. **Dither** and **Scanlines** (Retro): 1-bit /
  halftone looks and CRT lines. (› Light and retro effects)
- **Camera** group (2026-12-17): **Chromatic Aberration** (Type Lens with a centre handle, or
  Straight with an angle; fringes Red/Cyan, Blue/Yellow, Green/Magenta or a Spectrum rainbow),
  **Vignette** (an ellipse on the image: centre handle plus a handle on its edge for Midpoint;
  Style Natural = exposure in linear light, Highlights spares bright parts; Color = paints a
  colour; Roundness −100 rounded rectangle … 100 circle) and **Film Grain** (soft clumps of a size,
  Roughness, Color Grain, more in the midtones; the gallery's old Film Grain is only in Classic ›
  Filter Gallery). **Retro**: **Glitch** (Slices, RGB Split, Blocks, Jitter; each off at 0; Seed
  with the form's Random button), **VHS** (Mode Play/Pause/Fast Forward, Tape Quality SP/LP/EP; Signal, Tape, Tracking with 0–5
  bands and a band handle, Head Switching, On-Screen Text; settings in folding groups) and
  **Text Art** (ASCII, Code Rain, Blocks, Custom characters; colours from the picture, one colour
  or green; was Dither's ASCII style, old files convert). **Light**: **Depth Fog** (distance from
  the depth model, or a gradient with near/far handles; colour from the far parts of the picture).
  Every one has a Preset menu (picking one fills the fields; a change by hand makes it Custom).
  Film Grain, Glitch, VHS and Text Art have Animate (on) + Animation Speed: in Animation mode they
  change every frame. (› Camera and retro effects)
- **Fractal Noise** (Generate, after Clouds; 2026-12-19): After Effects-style noise filling the
  layer. Fractal Type (Basic, Turbulent Basic/Smooth/Sharp, Dynamic, Dynamic Twist, Max, Rocky,
  Strings, Smeary, Swirly, Cloudy), Noise Type (Block, Linear, Soft Linear, Spline), Invert,
  Contrast, Brightness, Overflow (Clip, Soft Clamp, Wrap Back), Complexity (octaves); colours with
  Gradient Map's own gradient editor (presets, stops, Reverse, Dither; black to white). Folding
  groups: Transform (Rotation, Uniform Scaling/Scale or Width/Height, Offset), Sub Settings
  (Influence, Scaling, Rotation, Offset, Center Subscale; closed), Evolution (Evolution, Cycle
  Evolution + Cycle in revolutions, Seed) and Animate (**off by default**; on: Evolution Speed °
  per frame, Drift px per frame toward Drift Angle). Clouds is unchanged. (› Fractal Noise)
- **Flame, Tree, Picture Frame** (Generate) are live: changeable later; a live Flame keeps the path
  it followed. (› Flame, Tree and Picture Frame are live)
- **Lens Blur with a depth map** (alpha channel or layer mask) stays live and re-renders when the
  depth is painted. (› Live Lens Blur depth)
- At **Fill 0 %** the lights (Glow, Rim Light, Volumetric Light, both Lens Flares, Light Leak, Bokeh, Dust) keep
  their light; only the layer's own pixels fade (live-effects › Fill hides the layer…).
- **Search** finds them by other apps' names too (Light Rays, God Rays, Clarity, CRT, 1-Bit…).
- **Twirl, Pinch, Spherize, Zig Zag, Polar Coordinates and Radial Blur** (live) sit on their
  layer: they start at the layer's centre, sized to it, with a centre point to drag on the image
  and Radius X/Y settings; old files move to the layer's centre once (2026-12-15).
- **Distort** (2026-12-19): the centred ones and Shear have on-image handles while selected
  (centre + edge dots of the ellipse; Shear's curve points). ZigZag is shown as **Pond Ripple**.
  Ripple is gone from the menu and Search: **Wave** does it (search "Ripple" finds Wave) and has
  Scale and a Phase to animate. **Displace**'s Source menu picks a layer (read live) or an image
  (Browse…, kept in the effect); adding it opens no file picker. **Offset** copies rows (fast).
  The centred ones have **Edges** (Transparent, Repeat Edges, Mirror Edges; a dropdown on his
  word); Polar Coordinates fills its ellipse and defaults to Repeat Edges.
- **Puppet Warp, Perspective Warp** (2026-12-19): live Distort effects (no longer in Edit) with
  Intensity (100 = full warp, 0 = original). Pins / plane corners on the image while selected;
  Perspective Warp has Layout and Warp (starts in Layout). Both have Edges (Transparent, Repeat
  Edges, Mirror Edges) like the centred distortions.

## Why

- Lens Flare (2026-12-07): After Effects-style flares he can place, scale and animate, never
  destructive. Realism picks (starburst, lens ghosts, dirt, light from image) and core/stretch
  (2026-12-09) were his grill choices.
- Light and retro effects (2026-12-07): picked from Compositor's feature list (MIT; ideas only,
  no code copied). Smart Glow (2026-12-08): "Blender Bloom/Fog Glow on emission look much
  better" than the first version.
- Every filter must be usable as an effect (2026-12-07); effects behave natively per layer kind.
- Must keep: old saved params load (new flare slots appended so old
  keyframes keep meaning; core/stretch default 100 %).

## How it works

- **Kernels (algo).** `FilterParams::HrLensFlare` (`hr_flare.rs` renders; `hr_flare/{star,lens,dirt,image}.rs`)
  and `FilterParams::HrLook(Look)` (`hr_looks/`, one file per look). They are normal tiled
  kernels; looks that must see the whole picture (error diffusion, subject, depth, beams, glow
  pyramid) build a `Guide` once per run in `hr_looks::prepare`, called from the `hr_prepared` hook
  at the top of `apply_tiled_with_impl`. Rim Light/Volumetric Light call `photocraft_ml::subject`
  and `photocraft_ml::depth` directly (`guide.rs`, `volumetric.rs`); without the model they fall
  back (subject: a cut-out layer's alpha; depth: top of the picture is farther), and their settings
  say so in a dim line (`ui-egui/src/hr_ai_guess_note.rs`, from `filter_dialog::body`, so dialog
  and Properties both show it; `photocraft_ml::subject_ready`/`depth_ready`).
- **Commands (engine).** Looks: `hr_looks_cmds.rs` (`filter.blur.hrProgressiveBlur`,
  `filter.sharpen.hrTonalContrast`, `filter.retro.hrDither`, `filter.retro.hrScanlines`,
  `filter.render.hrRimLight`, `filter.render.hrVolumetricLight`, `filter.stylize.hrSmartGlow`),
  each `run_filter`, params built in `params_for` (reached from `filters_ext::params_for`).
  Lens Flare: `filter.render.hrLensFlare` in `filters_ext.rs` (`hr_lens_flare` param builder +
  spec). Flame/Tree/Picture Frame: `render_cmds.rs` `draw` adds a live stage; `apply_to_surface`
  redraws it from params (`__paths` for Flame), called from `filters::apply_filter_to_surface_in`.
- **Points follow the layer.** `cmd/hr_flare_follow.rs`: `follow` after every edit
  (`session/execute.rs`), `translate` for a Move (`layer_multi_cmds/moves.rs`). Handles every
  `*X/*Y` point pair (centre, light, target, start, end, optical) and Lens Flare's flares, and
  scales `radiusX`/`radiusY` with the layer.
- **One Blur's form.** `panels/hr_blur_ui.rs` `FORMS`: per type the main key (shown as "Blur",
  first), its range (10 px default, 1000 px, log slider via `widgets::log_row`), the order of the
  rest; `arrange` is used by `filter_dialog::body`, `fields_for` and `schema_defaults`. Lens's
  folding groups: `LENS_SECTIONS` + `widgets::section_header`. Pin numbers:
  `dialogs/blur_pins/hr_fields.rs`. Motion's arrow: `hr_fx_handles` `motion_points`. Keyframes
  follow their type: `hr_blur::move_keys` (keys parked under `__hrBlurKeys` in the type's memory).
- **One Blur.** `cmd/hr_blur.rs`: `TYPES` (key, label, command, group, fixed params), `SET_TYPE`
  (`layer.liveEffects.setBlurType`: stores the old type's settings in the stage's `__hrBlurTypes`,
  brings the new type's back or its defaults, keeps `__hrId`/target; `exact` for the window's
  Cancel; one History step through `smart_cmds::hr_replace_stack`), `adopt` (old Blur, Blur More,
  Radial Spin, from `Session::add_document`). Each stage keeps its type's own command, so render,
  save, PSD and actions are the old filters' code. UI: `panels/hr_blur_ui.rs` (`type_row` at the
  top of `filter_dialog::body` and `blur_pins::body`; `apply_dialog` from `dialogs.rs`,
  `apply_stage` from `hr_fx_props::show_filter`, `restore_type` from the window's Cancel,
  `passive_hot` + `hr_fx_handles::hits`/`blur_pins::hits` for handles without the window via
  `hr_fx_window::canvas_fields`). Menu: Gaussian's row moved to the top as "Blur"
  (`hr_labels` FEATURES name + aliases), every other blur in `hr_effects_layout::REMOVED`.
- **Centred distortions.** `cmd/hr_fx_centre.rs`: `CENTRED` ids; `settle_all` (from
  `refresh_live`) puts a stage's centre on its layer's content box once (marker `__hrCentre`),
  `bounds_for` gives the render its ellipse box (`smart_cmds/rendering.rs`), `defaults` fills a
  new effect's page (`filter_dialog::fields_for`). Params docs got `centerX/centerY/radiusX/radiusY`.
- **Displace from a layer.** `cmd/hr_displace_source.rs`: `map_for` renders the `sourceLayer` over
  the owner's artboard (empty = mid-grey) into `hr_live_depth`'s scope; `key` joins the stage key
  and `stack_key`; `with_file` embeds a browsed image (`mapName`). Form: `dialogs/hr_displace_ui.rs`.
- **Distort Edges.** `cmd/hr_distort_edges.rs` `run` wraps the algo call in `filters.rs` (live and
  destructive): extends the surface over the ellipse box by clamping/reflecting into the content
  box, then zeroes what lands outside the content box.
- **Distort handles.** `panels/hr_distort_handles.rs`, reached from `hr_fx_handles` like the
  light handles; Shear shares `hr_shear_curve::{points, store}`.
- **Puppet and Perspective Warp.** `cmd/hr_warp_fx.rs` runs upstream's `distort_cmds` warps with
  each `dst` moved toward its `src` by `intensity`; hooked first in `filters::apply_filter_to_surface_in`.
  Handles `panels/hr_warp_handles.rs`: the Puppet mesh is built from the layer's own pixels in
  `prepare` (called from `hr_fx_window::note_row_pick`) and kept in egui temp data; Layout is a
  `__` field, so switching it is no edit; `keep_mode` (called from `hr_fx_props`, next to
  `__selected`) keeps it while the same effect is re-read and starts any other in Layout.
  Edges: `hr_warp_fx::apply_to_surface` runs the warp through `hr_distort_edges::run` (listed in
  its `takes_edges`), with the layer's box grown by the longest pin or corner move.
- **Live Lens Blur depth.** `cmd/hr_live_depth.rs`: `depth_for` + `scope` (thread-local depth
  during one stage, `smart_cmds/rendering.rs`), `fill` (filters.rs), `stack_key` (freshness in
  `fx_layer_cmds.rs` and `hr_shown.rs`).
- **UI.** Lens Flare's canvas handles and settings: `dialogs/hr_flare_pins.rs`, reached through
  early returns in upstream `dialogs/blur_pins.rs` (so it shares the Blur Gallery pin plumbing and
  the live effect window, `panels/hr_fx_window.rs`). Other effects use the generic
  `filter_dialog::fields_for` page from their params doc; their on-image points (Volumetric
  centre) come from `panels/hr_fx_handles.rs`. Full-resolution preview and angle dials:
  `filter_dialog.rs` `FULL_RESOLUTION_PREVIEW`, `ANGLE_DIAL`. Menu place: `menus/items.rs`
  `PLACE_AFTER` (catalogue submenu), then `menus/hr_effects_layout.rs` `MOVES` (Light, Generate,
  Classic).
- **Animation.** Flare values are keyable through `HrProp::Fx { stage, slot }` (`doc/hr_anim.rs`
  `FLARE_FIELDS`, `FLARE_MORE` from `FX_MORE`, `IMAGE_FIELDS` from `FX_IMAGE`, optical centre).
  New slots are always appended. Owned by [animation](animation.md); used here.

## Files

- **Own files** (delete on removal):
  - algo: `src/hr_flare.rs`, `src/hr_flare/{star,lens,dirt,image}.rs`,
    `src/hr_looks/{mod,guide,progressive,tonal,dither,scanlines,rim,volumetric,glow}.rs`,
    `src/hr_looks/{sprites,light_leak,bokeh,dust,kit,chroma,vignette,grain,glitch,vhs,text_art,fog}.rs`,
    `src/hr_looks/fractal_noise.rs`.
  - engine: `src/hr_looks_cmds.rs`, `src/hr_light_cmds.rs`, `src/hr_noise_cmds.rs`, `src/cmd/hr_flare_follow.rs`, `src/cmd/hr_live_depth.rs`, `src/cmd/hr_displace_source.rs`, `src/cmd/hr_distort_edges.rs`, `src/cmd/hr_warp_fx.rs`,
    `src/cmd/hr_fx_centre.rs`, `src/cmd/hr_blur.rs`, `src/cmd/hr_fx_clock.rs` (Animate: frame into
    `__hrFrame`), `src/cmd/hr_fx_presets.rs` (camera/retro presets), `src/cmd/hr_text_art.rs` (glyph
    atlas, Dither ASCII → Text Art).
  - ml: `src/depth.rs` (Depth Anything V2 small).
  - ui-egui: `src/dialogs/hr_flare_pins.rs`, `src/panels/hr_blur_ui.rs`, `src/panels/hr_light_ui.rs`,
    `src/panels/hr_light_handles.rs`, `src/panels/hr_distort_handles.rs`, `src/panels/hr_warp_handles.rs`, `src/dialogs/hr_displace_ui.rs`, `src/panels/hr_film_ui.rs` (hidden fields, which handles show), `src/panels/hr_noise_ui.rs` (Fractal Noise's groups and gradient row),
    `src/panels/hr_fx_presets.rs` (the one Preset rule: Image Trace, Light Leak/Bokeh/Dust, camera/retro).
- **Hook points in upstream files** (`git grep -n "fork(pixel-effects"`):
  - algo `lib.rs`: module lines, `FilterParams::{HrLook, HrLensFlare}`, `renders_from_nothing`,
    `label`, `halo_ext`, `kernel` arms, `hr_prepared` in `apply_tiled_with_impl`.
  - doc `hr_anim.rs` (Fx slots, shared with animation), `hr_fill.rs` `FILL_FREE_LIGHTS`.
  - engine `cmd.rs` (mods, `hr_looks_cmds::specs()`), `lib.rs`, `filters_ext.rs` (Lens Flare
    spec/params, `params_for` → looks), `filters.rs` (render_cmds live, depth `fill`, alpha depth),
    `render_cmds.rs` (live `draw`, `__paths`, `apply_to_surface`), `session/execute.rs` (`follow`),
    `layer_multi_cmds/moves.rs` (`translate`), `hr_anim_cmds.rs` (auto-key effect values),
    `smart_cmds/rendering.rs` + `fx_layer_cmds.rs` (depth, tagged with live-effects).
  - ml `lib.rs` (`depth`, `subject_ready`, `depth_ready`); `native.rs` slot 4 "Volumetric Light" (file tagged by ai-selection).
  - ui-egui `dialogs.rs` (mod), `dialogs/blur_pins.rs` (9 early returns to `hr_flare_pins`),
    `dialogs/filter_dialog.rs` (preview, dials, guess note), `hr_ai_guess_note.rs` (own file), `menu_catalog.rs` (Classic Lens Flare label),
    `menus/items.rs` (`PLACE_AFTER`), `panels/hr_anim.rs` (`set_fx_tags`), `hr_labels.rs` (aliases).
  - Light Leak, Bokeh and Dust: `hr_looks_cmds::specs` (one line), `filters_ext::params_for` (one
    line), `hr_flare.rs` (`dirt` made `pub(crate)`), ui-egui `panels/hr_fx_handles.rs` (dispatch to
    `hr_light_handles`; `dot`, `bounds`, `to_doc`, `screen` shared), `panels/hr_fx_window.rs`
    (handles while selected), `panels/hr_fx_props.rs` (hint), `filter_dialog::body` (`hidden`,
    `sync`), `hr_trace_ui::sync_preset` (now the shared preset rule).
  - Fractal Noise: `hr_looks/mod.rs` (`Look::FractalNoise` arms), engine `lib.rs` (mod),
    `hr_looks_cmds::specs` and `filters_ext::params_for` (one line each), `cmd/hr_fx_clock.rs`
    (stamps the frame only with Animate on), ui-egui `panels.rs` (mod), `filter_dialog::body`
    (`hr_noise_ui::skip`, the `gradient` row), `dialogs.rs` `filter_body` and
    `panels/hr_fx_props.rs` (`provide`/`after`: the gradient library for the editor and its
    Save/Delete/Import), `menus/hr_effects_layout.rs` (Generate), `menus/items.rs`
    (`PLACE_AFTER`), `hr_labels.rs` (aliases); test row in `hr_everywhere_tests.rs`.
- **Data and settings**: only filter-stage params (saved with the layer's Effects list): Lens
  Flare `flares` (array, see the command's params doc), `opticalX/Y`, `fromImage`, `image*`;
  looks by their params doc ; Flame `__paths`. No
  preferences. Model files: `depth-anything-v2-small/model.onnx` (~99 MB) in the AI model folder,
  downloaded with the other models (slot 4).
- **Shared maps**: `hr_labels.rs` FEATURES (one row per effect, aliases), `GLOSSARY.md` › Effects
  and masks (Lens Flare, Glow, Rim/Volumetric, Progressive/Tonal, Dither/Scanlines),
  `COMPONENTS.md` (`widgets/hr_section.rs` toggle section, used by Lens Flare).

## Depends on / used by

- Needs: [live-effects](live-effects.md) (stages, settings window, `hr_fx_handles`, Fill split),
  [ai-selection](ai-selection.md) (model download, `subject`), [artboards](artboards.md) (points
  are board fractions), [animation](animation.md) (Fx slots).
- Used by: [animation](animation.md) (keyed flare values), [vector-effects](vector-effects.md)
  (pixel effects on Vector layers run through the same stage).
- Removing this area breaks: saved files with these stages (they would render as unknown filters,
  i.e. untouched pixels).

## Removing it entirely

1. Delete the own files and their `mod` lines (`algo/lib.rs`, `engine/cmd.rs`, `engine/lib.rs`,
   `ui-egui/dialogs.rs`, `ml/lib.rs` `depth`).
2. Revert every `fork(pixel-effects` hook (`git grep -n "fork(pixel-effects"`): `FilterParams`
   variants and their match arms, `hr_prepared`, `PLACE_AFTER`/`MOVES` rows, `blur_pins` early
   returns, `filter_dialog` rows, the `hrLensFlare` spec in `filters_ext.rs`, the Classic label in
   `menu_catalog.rs`, `render_cmds` live branch (back to drawing pixels), the depth hooks.
3. Drop slot 4 from `ml/native.rs` (`SLOTS`, names) and the Fx slot code in `doc/hr_anim.rs`
   only if animation goes too (else keep it and let unknown stages ignore keys).
4. Files: stages with these command ids stay in the list but render nothing; bake them first if
   the look must be kept.
5. Check: `cargo check -p photocraft-algo -p photocraft-doc -p photocraft-engine -p photocraft-ml -p photocraft-ui-egui`;
   `git grep "fork(pixel-effects"` and `git grep "hrLensFlare\|hr_looks"` return nothing.

## Building on it

- A new look: a file in `algo/src/hr_looks/`, a `Look` variant (label, halo, `renders_from_nothing`,
  optional `prepare`), its command + params doc in `engine/src/hr_looks_cmds.rs` (add to `IDS`,
  the hostile-params test covers it), a group in `menus/hr_effects_layout.rs`, aliases in
  `hr_labels.rs`, a `GLOSSARY.md` row. If it adds light on top, add it to `FILL_FREE_LIGHTS`. If it
  places points, use `*X/*Y` param pairs so `hr_fx_handles` and `hr_flare_follow` pick them up.
- Settings pages come from the params doc (`filter_dialog::fields_for`); don't write a custom
  dialog unless it needs canvas interaction like Lens Flare.
- New flare fields: append to `FLARE_MORE`/`IMAGE_FIELDS` (never reorder: keyed slots are saved).
- Tests: kernel tests in each `hr_looks/*.rs` and `hr_flare*.rs`, `hr_looks_cmds` hostile params,
  `hr_flare_follow` tests, `render_cmds` live tests, `hr_live_audit_tests` (every filter goes live).
- Update this file, the UPSTREAM.md entry and GLOSSARY.md in the same commit.

## On upstream sync

- New `FilterParams` variants or matches in `algo/lib.rs` need `HrLook`/`HrLensFlare` arms; keep
  the `hr_prepared` lines in `apply_tiled_with_impl`.
- If upstream changes `blur_pins.rs`, keep the early returns to `hr_flare_pins`. If it renames
  `filter.render.lensFlare`, only the Classic label is ours.
- If upstream changes `render_cmds.rs`, keep the prims builders separate from `draw`.
- If upstream changes `translate` in `moves.rs`, keep the line after `move_layers_wrapped`.
- If upstream makes Lens Blur depth live itself, drop `hr_live_depth.rs` and its hooks.

## Known weaknesses

- Lens Flare's handles share their look with effect points (`hr_fx_handles::strokes`/`ring`/
  `segment`, `hr_tokens::handle`) since 2026-12-12; Blur Gallery pins (upstream `blur_pins`) keep
  their own drawing.
- Depth Anything was never run on the real model in the cloud; Volumetric haze quality unverified.
- Rim Light/Volumetric run the AI model inside a filter run: the first render after download is
  slow (since 2026-12-18 always in the background, never during a rough preview), and the
  result depends on whether the model is there (same file looks different on another machine;
  the settings now say when it guesses, the result itself is not stored).
- Volumetric Light speed (2026-12-18, UPSTREAM.md › Light and retro effects): analysis and beams
  kept between runs, 3-pass beam blur, edge-aware enlargement of the guide, rough preview while
  dragging. Since 2026-12-18 Volumetric Light, Depth Fog and Rim Light draw on the graphics card
  (`hr_looks/gpu.rs`, `gpu/src/hr_looks.{rs,wgsl}`, `ui-egui/src/hr_gpu_looks.rs`; UPSTREAM.md ›
  Light effects on the GPU); since 2026-12-19 also Glow, Light Leak, Bokeh, Dust and Lens Flare
  (`hr_looks/gpu_jobs.rs`, `hr_flare/gpu.rs`, `gpu/src/hr_light_fx.{rs,wgsl}`, full quality while
  dragging: `engine/src/cmd/hr_live_gpu_drag.rs`); every other pixel effect still costs the per-pixel CPU framework
  (~1 s on 24 MP on 4 cores). Not measured on a real card yet (cloud has only a software one).
- Effect names in the Pixel tab keep the trailing "…" (Magnus's no-"…" rule was stated for
  vector effects; unclear for pixel ones).
- None of them is in `fx_layer_cmds/hr_everywhere_tests.rs` `FILTERS` yet (FORK.md rule); add
  them and run the test once (Tonal/Rim/Volumetric need a real picture, not a flat square).
- PSD: these stages are baked to pixels on export (live-effects).

## History

- 2026-12-07: Lens Flare, light and retro effects, Flame/Tree/Picture Frame live (`bc98fcb`).
- 2026-12-08: Smart Glow (`7d2d532`), reworked Blender-style (`b11e826`); flare groups with on/off.
- 2026-12-09: flare core/stretch/sharper starburst (`cc19c05`), flares follow a Move (`3724fc2`).
- 2026-12-12: area review: tags, this doc, both Lens Flares keep their light at low Fill, search
  aliases for every pixel effect.
- 2026-12-12 (fix jobs): Rim Light / Volumetric Light settings say when they guess (no model).
- 2026-12-19: Glow, Light Leak, Bokeh, Dust and Lens Flare on the GPU, full quality while dragging.
- 2026-12-15: centred distortions on their layer with a centre handle (`hr_fx_centre`).
- 2026-12-19: Puppet Warp and Perspective Warp as live Distort effects with Intensity.
- 2026-12-17: Camera and retro effects: Chromatic Aberration, Vignette, Film Grain (Camera),
  Glitch, VHS, Text Art (Retro), Depth Fog (Light); presets; Animate per frame; Dither's ASCII
  style became Text Art.
- 2026-12-15: effect rating fixes: Glow Jitter works; Stroke Overprint hidden; 7 duplicate
  effects (Blur, Blur More, Sharpen, Sharpen More, Sharpen Edges, Despeckle, classic Lens Flare)
  out of menu/Search (`hr_effects_layout::REMOVED`); colour swatches for Clouds/Fibers/Tiles/
  Pointillize (`dialogs/hr_json_colour.rs`); Shear curve editor (`dialogs/hr_shear_curve.rs`);
  Lighting light chips (`dialogs/hr_lights.rs`); Progressive Blur handles (`hr_fx_handles.rs`);
  Adaptive Wide Angle re-opens (`wide_angle_ui::open_smart_filter`); Picture Frame/Tree/Flame
  live on every non-group layer; High Pass via Gaussian Blur's box passes; Ripple local halo;
  Rim/Volumetric keep 8 subject/depth answers matched by thumbnail (`hr_looks/guide.rs`).
- 2026-12-17: Light Leak, Bokeh and Dust (grill in thread "Add Light Leak and Bokeh/Dust effects").
- 2026-12-19: Fractal Noise (grill in thread "Add Fractal Noise effect": own effect next to
  Clouds, nearly all of After Effects' settings, Gradient Map's gradient, Animate off with
  Evolution Speed + Drift + Cycle).
- 2026-12-19: Light review: Relight keeps flat tones (`shade / flat`); Lighting Effects shown as
  Studio Lights with its light's reach drawn on the image (`panels/hr_studio_lights_outline.rs`).
- 2026-12-25: glow, Light Leak, Bokeh, Dust and Lens Flare run on the graphics card (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: flame and Tree move with their layer, and Wave no longer brings in the far side
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: content-Aware Scale enlarges large images in seconds (UPSTREAM.md › Fixes from the
  full app test).
- 2026-12-25: shadows/Highlights, Oil Paint, Median and Color Halftone are faster (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-26: Extrude (grill in thread "/-grillme"); the blocks and pyramids Extrude left the menu
  and Search.
- 2026-12-27: effect points keep their place when their layer joins another artboard
  (`hr_flare_follow::rehome`, UPSTREAM.md › Extrude).

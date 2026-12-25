# Animation Mode

Slug: `animation` · Code tag: `fork(animation)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Pixel | Vector | Animation switch.** A capsule in the title bar
  (one look, `panels/hr_mode_switch.rs`), text only, accent pill on the active side. Animation
  keeps the Pixel or Vector toolbar it was entered from. Search: Animation Mode (Timeline,
  Animate, Motion). (UPSTREAM.md › Animation mode)
- **Timeline across the bottom.** Layers in Layers order (no artboard rows; groups and Vector
  layers fold with the Layers panel's own open state), under each only its animated properties.
  Header: first/previous key/play/next key/last, frame number and timecode, frame rate per
  document, Start/End (inclusive, Blender style; Ctrl+Home / Ctrl+End set them to the playhead,
  range edges in the ruler, right-click ruler), Auto Key, New drawing, Onion skin, Export video…,
  "…" (Animated values key on change). Playback loops Start..End and the view follows it.
  (Animation mode; Timeline layer list)
- **Keyframes.** Opacity, Position, Scale, Rotation of any layer (pixel, shape, Vector, type,
  Smart Object, group) and effect values: every number and colour of every Effect (pixel effects,
  Layer Styles; `hr_anim_params`), plus Lens Flare, vector effects and Lattice Warp points.
  Fields of animated values are coloured like Blender's (yellow on a key, green between keys,
  orange changed but not keyed). K over a field keys it, Alt+K deletes, right-click Add/Delete
  Keyframe and Clear Animation; timeline row right-click › Add Keyframe › Position/Scale/
  Rotation/Opacity. Animated values key on change (default on); Auto Key keys every change.
  Move keys Position; Free Transform keys Scale and Rotation too (also on shapes, type, Smart
  Objects and groups that are animated).
  Keys: click/Shift-click/box select, drag to move, Ctrl-click linear, F9 / Shift+F9 /
  Ctrl+Shift+F9 easy ease, Ctrl+Alt+H hold, Delete. No stopwatch icons.
- **Easing panel** (Motion 4 style) replaces the toolbar in Animation mode: Move/Brush/Eraser/Hand
  on top, a curve with two handles for the selected keys, Out/In influence, the user's own named
  presets (none built in), Apply, Save preset.
- **Wheel and keys.** Over the timeline: scroll moves rows (ruler too), sideways or Shift+scroll
  pans time, Alt+scroll zooms around the pointer, middle-drag pans, Home fits, thin scrollbars on
  hover. Anywhere in Animation mode: Ctrl+scroll steps a frame (up = forward), Ctrl+Shift+scroll
  jumps keys. Space plays, Left/Right step, Shift+Left/Right go to Start/End, Up/Down jump keys
  (while the pointer is over the timeline or it was clicked last). Pixel/Vector modes unchanged.
- **Draw per Frame.** A film-strip switch on a pixel layer's timeline row and in the layer
  right-click menu. With Auto Key on, painting a frame without its own drawing gives it one (a
  copy of the one before for a picture, blank for an empty layer); off, you edit the drawing you
  see. Drawings are green blocks: select, drag, Alt-drag copies, drag the right edge for length,
  Delete, right-click Copy to Playhead. Layers panel shows the layer as one row with the drawing
  at the playhead. Onion skin (on by default) shows the drawings before/after at 25 %.
- **Mask per Frame.** A mask button beside the film strip on any layer with a layer mask: the mask
  is drawn per frame, shown as a "Layer Mask" line of blocks that behave like drawings. Rows with
  a mask show its thumbnail (click paints the mask). (Timeline layer list)
- **Video in.** MOV (ProRes 4444 with alpha), MP4, WebM, MKV, AVI, MXF… open as video layers to draw
  on (File › Open, drop, New Video Layer from File); footage streams from disk at any length;
  Animation mode opens. ffmpeg is downloaded once by the updater.
- **Export video…** ProRes 422 HQ / 4444 MOV, MP4 H.264, WebM VP9, GIF, PNG sequence; Start to End or
  whole timeline; 50/100/200 %. Runs in the background with progress and Cancel; the save dialog
  starts in the last export folder. File › Export › Render Video… opens this same menu (switching
  to Animation mode). Search: Export video (Render, Render Video, Render Queue).
- **Locks.** A locked layer (Lock All) keeps playing, but its keys, drawings and fields can't
  change.

## Why

- 2026-12-07 (approved prototype, artifact "Animation mode", `/mnt/project-files/animation-mode/`):
  animate layer values and draw frame by frame in one timeline, export MOV ProRes. Blender value
  colours, no stopwatches; After Effects key behaviour and shortcuts; Motion 4 easing panel in
  place of the toolbar; presets start empty.
- 2026-12-07 10:04: no separate Frame/Drawing layer type and no + button; every pixel layer has
  "Draw per Frame". Auto Key decides new drawing vs edit (Blender Grease Pencil style). Nothing
  animates by itself.
- 2026-12-08 (roast-me): the wheel rules above; the canvas must never stop updating while
  thumbnails move (root fix in `with_timeline`, safety net `hr_damage_guard`).
- 2026-12-10: no artboard rows, folding like Layers, Mask per Frame on any layer kind.
- Must keep working: one shortcut set for all modes (Magnus 2026-12-06), K only over a value
  field in Animation mode (elsewhere K = Frame tool), every action is an `anim.*` / `timeline.*`
  command so automation can do it all.

## How it works

**Data.** Keys live on the document's timeline: `Timeline::hr_tracks` (`Vec<HrTrack>`, serde
`hrTracks`), each track = layer id + `HrProp` (Opacity, X, Y, Scale, Rotation, or `Fx {stage,
slot}` for an effect value) + `HrKey`s (frame, value, Bézier out/in handles, hold). Evaluation
and all rules are in `crates/doc/src/hr_anim.rs` (`HrTrack::eval`, `apply_with`, `field_state`,
`pose`, effect slots `fx_value`/`set_fx_value`). Pose: pixel layers get an original
(`Layer::hr_xform`, area `transform`) and a pivot (XMP `hrphoto:pivot`); the pose is read from the
map. Other kinds remember their pose in XMP `hrphoto:pose="x,y,scale,rotation"`. Draw per Frame =
a group marked XMP `hrphoto:layerType="frames"` (plus `hrphoto:newDrawing="copy"` for pictures);
each child is a drawing with `hrphoto:cell="start,len"`. Mask per Frame = `Layer::hr_mask_frames`
(`HrMaskCell` list, `crates/doc/src/hr_mask_frames.rs`).

**Applying a frame.** `timeline_cmds::with_timeline` (every playhead move) calls
`hr_anim_cmds::apply`: track values, drawings and masks of the frame (`hr_anim::apply_with`,
onion skin from the engine flag), effect re-renders for animated effect values (`refresh_fx`),
poses (`apply_poses`: pixel layers re-render from their original; others go through
`transform_cmds::transform_by` with the delta from the remembered pose). It also reports the
repainted area (`step_damage`). `hr_damage_guard::check` (from `jobs.rs`
`note_command_damage`) widens a short redraw area in documents with a timeline and logs it to
`PhotoCraftHR\logs\canvas.log`.

**Keying.** `Session` runs `hr_anim_cmds::after_edit(before, doc)` after every command
(`session/execute.rs`): with the UI's flags (`set_flags`: mode, Auto Key, key on change, onion),
changed animated values get a key at the playhead, a Move-tool move shifts a remembered pose, and
`store_frame_masks` writes a mask painted on a frame back to its drawing/cell. Commands:
`anim.setKey`, `deleteKey`, `clear`, `deleteKeys`, `moveKeys`, `setEasing`, `setFps`, `info`
(`cmd/hr_anim_cmds.rs`); `anim.drawPerFrame`, `drawing`, `setCells`, `copyCells`, `deleteCells`,
`newFrameLayer` (automation only) (`cmd/hr_frames_cmds.rs`); `anim.maskPerFrame`, `maskDrawing`
(`cmd/hr_mask_frames_cmds.rs`, mask cells also go through `setCells`/`copyCells`/`deleteCells`);
`anim.exportVideo` (`cmd/hr_export_cmds.rs`). All registered in `cmd/hr_registry.rs`. Shared
helpers (`bad`, `has_timeline`, `unlocked`, `current`) are in `hr_anim_cmds.rs`. Locks:
`hr_lock_guard` refuses edits on locked layers; `timeline.*` and `anim.setFps` are exempt.

**Video.** `crates/engine/src/hr_ffmpeg.rs` finds ffmpeg (`PHOTOCRAFT_FFMPEG`, the updater's
`<PHOTOCRAFT_HR_HOME>/tools/ffmpeg/bin`, or `PATH`), probes and decodes; `hr_stream.rs` decodes
forward from the playhead into a shared 3 GB frame cache (36 frames ahead, one decoder per
thread). `video_cmds::load_frames` / `sync` / `store` hooks: an unpainted frame stays empty and
shows the footage. Export: `hr_export_cmds::snapshot` + `render` on a thread (UI: `ExportJob` in
`panels/hr_anim/export.rs`), each frame composited (`apply_plain`, `file_cmds::flattened`) and piped as
raw RGBA into ffmpeg, clipped to the active artboard.

**UI.** `panels/hr_anim.rs` (the module; everything outside uses `panels::hr_anim::…`): `Mode`,
`mode`, `set_mode`, `active`; `AnimUi`; `frame` (every frame: engine flags, queued field actions,
export polling, Ctrl+wheel steps, playback); `wheel_hook` (raw input, takes Ctrl+wheel before egui
zooms); `claim_keys` (from `input/shortcuts.rs`); `frame_press` (from `canvas/tool_input.rs`,
before a paint press); `open_video` / `after_video`. Its files in `panels/hr_anim/`:
`fields.rs` field tags (`field_tag`, `tag_next`, `take_field_tag`, `field_drawn`, `set_fx_tags`,
`fx_tag`) that `widgets/fields.rs` `value_field_box` reads to colour a field and offer K / the key
menu; `timeline.rs` the bottom `panel`, its header (transport, fps, Start/End, Auto Key, New
drawing, Onion skin) and the actions loop; `tracks.rs` the rows (view, wheel, pan, each line's
keys or drawings, ruler and range, key/drawing selection and drags, right-click menu, playhead,
scrollbars); `names.rs` the names column (caret, name, film strip, mask, lock, ‹ ◆ ›, clicks);
`export.rs` Export video (menu, background job, `export_video` for Search); `rows.rs` which layers
get a row, folding, mask thumbnails and buttons; `ease.rs` the easing panel (`toolbar.rs` hands it
the toolbar's place). `hr_mode_switch.rs`: the switch's look. Fixed colours: `hr_tokens::anim`
(KEY, ANIM, PEND, REC and inks, plus the timeline's tints: `row_tint`, `row_line`, `LOCKED_VEIL`,
`OUT_OF_RANGE`, `ON_ACCENT`, `STRIP_HOLE`, `ease_grid`, `ease_frame`, `DELETE_HOT`).

## Files

- **Own files** (delete on removal):
  - `crates/doc/src/hr_anim.rs` - tracks, keys, easing, evaluation, poses, effect slots, frames
    marks and cells, onion skin, field state.
  - `crates/doc/src/hr_anim_params.rs` - slots for any Effect's numbers and colours: a path in
    its params hashed into the `0x2000..0x6000` slot block, read/write, labels.
  - `crates/doc/src/hr_mask_frames.rs` - Mask per Frame cells.
  - `crates/engine/src/cmd/hr_anim_cmds.rs` - key commands, `apply`, `after_edit`, poses, flags.
  - `crates/engine/src/cmd/hr_frames_cmds.rs` - Draw per Frame commands.
  - `crates/engine/src/cmd/hr_mask_frames_cmds.rs` - Mask per Frame commands.
  - `crates/engine/src/cmd/hr_export_cmds.rs` - video export.
  - `crates/engine/src/hr_ffmpeg.rs`, `crates/engine/src/hr_stream.rs` - video in.
  - `crates/engine/src/hr_damage_guard.rs` - canvas redraw safety net.
  - `crates/ui-egui/src/panels/hr_anim.rs` - mode, view state, every-frame hooks, keys.
  - `crates/ui-egui/src/panels/hr_anim/` - `fields.rs`, `timeline.rs`, `tracks.rs`, `names.rs`,
    `export.rs`, `rows.rs` (timeline rows), `ease.rs` (easing panel).
  - `crates/ui-egui/src/panels/hr_mode_switch.rs` - the mode switch look (shared with `toolbar`).
- **Hook points in upstream files** (`git grep -n "fork(animation"`; also `fork(toolbar,
  animation)`, `fork(locks, animation)`, `fork(pixel-effects, animation)`):
  - doc `lib.rs` - modules, `Layer::hr_mask_frames` (struct, `new`, `reassign_ids`); `video.rs` -
    `Timeline::hr_tracks`.
  - format `manifest.rs` (`MaskCellM`, layer field), `convert.rs` (mask cells both ways, tracks
    follow remapped layer ids).
  - engine `lib.rs` (modules), `cmd.rs` (modules), `cmd/hr_registry.rs` (specs),
    `cmd/timeline_cmds.rs` (`apply` + `step_damage` in `with_timeline`), `session/execute.rs`
    (`after_edit`), `jobs.rs` (`hr_damage_guard::check`), `cmd/video_cmds.rs` (ffmpeg load,
    streamed footage in `sync`/`store`), `cmd/layer_multi_cmds/damage.rs` (field ignored),
    `hr_lock_guard.rs` (exempt `anim.setFps`, `timeline.*`; `hr_mask_frames` compared),
    `cmd/transform_cmds.rs` (`after_transform` in `transform_doc`: Free Transform moves a pose).
  - ui-egui `menus/invoke.rs` (Render Video… → `open_export_menu`), `panels.rs` (modules), `app.rs` (`wheel_hook`), `app/frame.rs` (`frame`, `panel`),
    `input/shortcuts.rs` (`claim_keys`), `widgets/fields.rs` (tag lines in `value_field_box`),
    `canvas/tool_input.rs` (`frame_press`), `file_open.rs` (video opens as a layer),
    `menus/view_cmds/dialogs.rs` (path-only picker, `after_video`), `panels/toolbar.rs` (easing
    panel), `panels/title_bar.rs` (switch),
    `panels/properties.rs` (Opacity field tag), `panels/layer_menu_ui.rs` (Draw per Frame rows),
    `panels/layer_row.rs` and `layer_tree_ui.rs` (a layer drawn per frame is one row with the
    playhead drawing's thumbnail), `state.rs` (`UiState::hr_anim`), `state/tool_options.rs`
    (fields below), `hr_update/engine.rs` + `mod.rs` (`ensure_ffmpeg`).
  - Effect value tags in other areas: `panels/hr_fx_props.rs`, `dialogs/hr_flare_pins.rs`
    (Lens Flare), `panels/hr_vector_fx_more_ui.rs` (vector effects, Lattice Warp); engine
    `cmd/hr_flare_follow.rs` uses `hr_anim::content_box`.
- **Data and settings**:
  - `.pcraft`: timeline `hrTracks` (with the timeline), layer `hrMaskFrames`; XMP on layers:
    `hrphoto:layerType="frames"`, `hrphoto:newDrawing="copy"`, `hrphoto:cell`, `hrphoto:pivot`,
    `hrphoto:pose`. PSD keeps drawings as a group and only the playhead's mask.
  - Tool options (saved): `hr_anim_mode` (off), `hr_anim_key_on_change` (on), `hr_anim_presets`
    (empty), `hr_anim_onion` (on). View state (not saved): `UiState::hr_anim` (`AnimUi`: Auto
    Key, playback, zoom/scroll, selection, export choices, running export).
  - Disk: `%LOCALAPPDATA%\PhotoCraftHR\tools\ffmpeg\bin` (ffmpeg), `logs\canvas.log`.
- **Shared maps**: `hr_labels.rs` rows `anim.exportVideo`, `anim.drawPerFrame`,
  `anim.maskPerFrame`, `view.hrPixelMode`/`hrVectorMode`/`hrAnimationMode`; `hr_search.rs`
  `INTERNAL` (`anim.info`, `drawing`, `setCells`, `copyCells`, `deleteCells`, `maskDrawing`,
  `newFrameLayer`) and `PLACES` (`anim.` → Animation); shell command `view.hrAnimationMode`
  (engine `shell_commands.rs`); `GLOSSARY.md` rows (Pixel / Vector / Animation, Animation mode,
  Mask per Frame, Draw per Frame, Keyframe, Easing panel, Onion skin, Export video);
  `COMPONENTS.md` row (mode switch); `hr_tokens::anim`.

## Depends on / used by

- Needs: [transform](transform.md) (`hr_xform` originals for pixel-layer poses,
  `transform_by`), [locks](locks.md) (guard), [masks](masks.md) (`hr_mask_kit`
  `set_layer_mask_target`), [toolbar](toolbar.md) (`hr_vector_toolbar::set_mode`,
  `cap_centred_y`), [updater](updater.md) (ffmpeg download), [artboards](artboards.md) (export
  clips to the active artboard).
- Used by: [pixel-effects](pixel-effects.md) (Lens Flare keyable values), [vector-effects](vector-effects.md)
  (keyable vector effect values), [toolbar](toolbar.md),
  [search-names](search-names.md).
- Removing this area breaks: effect value keying in Lens Flare / vector effects pages (their
  `tag_next`/`set_fx_tags` calls), the third side of the switch, video opening.

## Removing it entirely

1. Delete the own files above.
2. Revert every `git grep -n "fork(animation"` line to upstream; for shared lines
   (`fork(toolbar, animation)` etc.) remove only the animation part: the switch goes back to
   Pixel | Vector (move `hr_mode_switch.rs` to two sides or into `hr_vector_toolbar.rs`).
3. Remove the effect tag calls in `hr_fx_props.rs`, `hr_flare_pins.rs`,
   `hr_vector_fx_more_ui.rs` and `HrProp::Fx` users; `hr_flare_follow.rs` needs its own
   `content_box`.
4. Keep `Timeline::hr_tracks` and `Layer::hr_mask_frames` as ignored `#[serde(default)]` fields
   (or the manifest fields) so files saved with animation still open.
5. Drop the tool options fields (serde ignores old keys), the `hr_labels`, `hr_search`,
   `shell_commands`, `GLOSSARY.md`, `COMPONENTS.md` rows, `hr_tokens::anim`, `ensure_ffmpeg`.
6. `cargo check -p photocraft-doc -p photocraft-format -p photocraft-engine -p
   photocraft-ui-egui`; `git grep "fork(animation"` returns nothing.

## Building on it

- A new animatable property: a `HrProp` variant (or an effect slot via `FxField` tables and
  `fx_value`/`set_fx_value`) in `doc/src/hr_anim.rs`, read/write there, then tag its field with
  `hr_anim::tag_next(ui, field_tag(...))` (or `set_fx_tags` + `fx_tag` for effect pages). Don't
  colour fields yourself: `value_field_box` does it from the tag.
- New timeline behaviour goes through an engine command (`anim.*` in the matching `hr_*_cmds.rs`,
  registered in `hr_registry.rs`); the UI only queues it. Respect locks with `unlocked`.
- Anything per frame on a layer (drawings, masks) reuses the cell model (`cell`/`set_cell`,
  `HrMaskCell`) and `setCells`/`copyCells`/`deleteCells`, not new commands.
- New timeline UI: put it in the `panels/hr_anim/` file it belongs to, or a new one there; keep each
  under ~800 lines. Colours from `hr_tokens::anim` / `Tokens`, never literals.
- Same commit: this file, `UPSTREAM.md` › Animation mode, `GLOSSARY.md`, `hr_labels.rs` aliases
  (After Effects / Blender names), `hr_search.rs` if a command is internal.
- Tests: `hr_anim.rs`, `hr_anim_cmds.rs`, `hr_frames_cmds.rs`, `hr_mask_frames_cmds.rs`,
  `hr_export_cmds.rs`, `hr_ffmpeg.rs`, `hr_stream.rs` unit tests; UI `hr_anim.rs` (mode keeps
  toolbar), `hr_anim/tracks.rs` (ruler steps), `hr_anim/ease.rs`.

## On upstream sync

- Upstream changing `Timeline` or `timeline_cmds`: keep `hr_tracks` and the `apply` +
  `step_damage` lines in `with_timeline`.
- A new `Layer` field upstream: keep `hr_mask_frames` in every literal and in the manifest.
- `value_field_box` reworked: move the three tag lines.
- `video_cmds` load/sync/store reworked: keep the ffmpeg branch and the streamed-footage rule.
- Upstream adding its own keyframes, mask animation or video export: map ours onto it rather
  than keep two.

## Known weaknesses

- Upstream's image-sequence Render Video still runs for automation with `dir` (ignores our keys).
- Free Transform reads back position, uniform scale and turn only: a non-uniform scale keys the
  average scale, Distort/Perspective keep the old pose. Vector masks are not per frame.
- "White boxes" seen 2026-12-08: likely fixed by the redraw fix, unconfirmed.
- `doc/src/hr_anim.rs` ~920 lines. (The timeline UI was split into `panels/hr_anim/` on
  2026-12-12; `tracks.rs` is the largest at ~800 lines.)
- Export clones the document per frame; slow on big documents. Cancelling a PNG sequence leaves
  the frames written so far.
- Engine tests for this area were last run 2026-12-07; this review only ran `cargo check`.

## History

- 2026-12-07: phase 1 mode + opacity keys (`dc10bc584`), easing panel (`a39697c52`), Frame layers
  (`156823bcd`), video in (`2ce7c35a5`), export (`59cf6e98a`), onion skin (`6be2a98e0`), streaming
  (`4e7f2310e`), background export (`7c880d34e`), Draw per Frame on any pixel layer (`d4360dd78`),
  position/scale/rotation (`a139e8bd0`, `756013ec9`), masks per drawing (`c25143b8e`).
- 2026-12-08: canvas redraw fix and safety net (`163bcd7f6`), wheel rules (`4592637c9`).
- 2026-12-10: timeline rows without artboards, folding, Mask per Frame (`47cc9b44a`).
- 2026-12-12: area review: one mode switch look for title bar and tool wheel; export errors in the
  status bar; export starts in the last export folder; "drawn per frame" wording; Search aliases
  moved to Draw per Frame; shared engine helpers; `fork(animation)` tags. Later: Render Video…
  opens Export video; Free Transform keys Scale/Rotation of shapes, type, Smart Objects, groups.
- 2026-12-15: keyframes for every Effect's numbers and colours (`hr_anim_params`; Properties
  fields of filters and Layer Styles are tagged through `set_fx_param_tags` / `fx_key_tag`).
- 2026-12-25: exported videos move layers that have effects, and onion skin no longer fades your
  drawings (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: imagine warns before a save that would lose animation or effects (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-25: image Size, Rotate Canvas and Flip Canvas keep animated layers on their path
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: copied layers and new Smart Objects keep their animation (UPSTREAM.md › Fixes from
  the full app test).
- 2026-12-25: ctrl+C and Ctrl+V copy keyframes in the timeline (UPSTREAM.md › Fixes from the full
  app test).

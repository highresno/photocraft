# Layer locks

Slug: `locks` · Code tag: `fork(locks)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Locked means locked, everywhere.** A layer locked with the padlock (Lock All), or inside a
  locked group, can't be moved, transformed, painted, edited, deleted or given effects by any
  tool or command, ours or upstream's. Renaming, show/hide, Shy, the lock buttons, label colour,
  reordering in the Layers panel and Convert to Smart Object stay allowed. Lock Image Pixels and
  Lock Position are enforced the same way for what they cover. (UPSTREAM.md › Locked layers stay
  locked)
- **The locked toast.** A refused change shows a card at the bottom right: `Layer "X" is locked`
  with **Unlock** and **OK**. It goes after 4 s, stays while the pointer is on it, and stacks
  above an update toast instead of covering it. Upstream's "Could not use the … tool because the
  layer is locked." alerts become the same toast; so do locked keyframes and drawings in the
  timeline. Unlock frees the layer (or the locked group around it); on the real Background it
  makes it a normal layer, as the padlock does.
- **Mixed selections.** With locked and unlocked layers selected, a command skips the locked ones
  (they leave the selection) and runs on the rest. Select All Layers leaves locked layers out.
- **Stopped at the press, with a no-entry pointer.** Over a locked layer that a press would edit,
  the pointer is a no-entry sign, and the press does nothing but show the locked toast: painting
  tools (Lock All or Lock Image Pixels), the Move tool over selected layers that are all locked in
  place, Direct/Path Selection on a locked shape's path, and the Vector tools that reshape the
  selected shapes. Free Transform with several layers leaves the locked ones out, or refuses when
  they are all locked.
- **Clicks go through locked layers** on the canvas (auto-select, marquee, the Vector pick), as in
  Illustrator; a locked layer is only selected in the Layers panel.
- **Lock Transparent Pixels** is kept by every tool and command: paint that would land on the
  see-through parts of a pixel layer is taken back with the same toast. Moving and transforming the
  layer stay allowed, as in Photoshop. The Background Eraser is the exception: it erases to
  transparency on such a layer, as in Photoshop (`TRANSPARENCY_FREE` in `hr_lock_guard.rs`).
- **Lock Position on a Smart Object** checks its placement (transform, perspective, warp): smart
  filters such as Liquify or Puppet Warp may still move what it shows, as filters may on any
  position-locked layer (2026-12-19).
- **Locked Background in new documents and new artboards**: the Solid Color "Background" fill
  layer comes fully locked. Painting on it (brushes, Paint Bucket, classic Gradient) makes a new
  empty layer above it and paints there. Opened JPG/PNG keep a paintable bottom layer.
- **Layer › Unlock All Layers** (`layer.unlockAll`) and **⌥-click a row's padlock = Lock Others**
  (`layer.lockOthers`, again to free them). No shortcuts (Ctrl+/ stays Lock Layers…).
- The row padlock itself (one full lock; right-click for partial locks) belongs to
  [layers-panel.md](layers-panel.md) (UPSTREAM.md › Lock icon on every layer row).

- **Effect locks** (2026-12-17): every live effect and the "Effects" row have a lock in Layers
  (Finder layout). `engine/src/cmd/smart_cmds/hr_fx_lock.rs` holds the command
  `layer.effects.setLocked` and `violation`, which `hr_lock_guard::violation` calls last. The
  lock is the `__hrLocked` params key. Remove: drop the module, its registry line, the guard
  call and the lock slot in `smart_ui::filter_rows`. UPSTREAM.md › Effect locks.

## Why

- 2026-12-07, Magnus: he could move, edit and delete locked layers; many fork tools never checked
  locks. One central guard instead of a check in every command.
- 2026-12-10 grill ("Rethink layer locks and locked background"): locked layers pass clicks
  through; editing a locked layer is told with a toast with Unlock, no error box; locked means
  locked everywhere (a Background colour change needs Unlock first); mixed selections skip locked
  layers; Unlock All + Lock Others like Illustrator, no new shortcuts.
- Must keep working: a new tool or command needs no lock check of its own for Lock All; the guard
  catches it. Every refusal reaches the user through the one toast.

## How it works

**Engine guard** (`crates/engine/src/hr_lock_guard.rs`). `Session::dispatch` (`jobs.rs`) keeps
upstream's `before` snapshot; after a synchronous command succeeds it calls
`hr_lock_violation`, which runs `violation(id, before, after)`: for every layer that was locked
(Lock All, Pixels or Position, itself or through a group) it checks the after-document. Lock
All: the layer vanished (unless its unlocked group/artboard was deleted around it) or `same()`
says it draws differently (all props, mask, per-frame masks, content without caches, the
non-destructive transform). Pixels: `draws_same`. Position: `moved` (same size, other place). Transparency (pixel layers):
`transparency_kept` - alpha unchanged everywhere (`alpha_same`, ½ of an 8-bit level tolerance,
shared tiles skipped), unless the transform map changed or the content moved (neither bounds
inside the other), which is a move, not paint.
A violation puts the before-document back and returns `Layer "X" is locked`. Then
`narrow_selection` drops locked layers from a mixed selection and `dispatch` runs again once.
Background jobs (filters) are checked in `apply_job` the same way. Document-wide commands are
exempt (`EXEMPT_PREFIXES`: `image.`, `file.`, `history.`, `actions.`, `layerComp.`, `document.`,
`view.`, `edit.undo/redo/purge`, `timeline.`; `EXEMPT`: `layer.flattenImage`, `anim.setFps`,
`layer.smartObjects.convertToSmartObject`). An artboard origin shift is replayed on `before`
first so it is not an edit (artboards area).

Commands that can refuse up front call `refuse_if_locked(cmd, doc, id)` (animation keys, frame
drawings, mask frames). Every refusal is noted in a static `LAST_REFUSAL` (`note_refusal_for`)
with the layer that owns the lock (`lock_owner_of`).

**Shell.** `PhotocraftApp::ui` (`app.rs`) calls `hr_lock_toast::take` (moves the refusal into the
toast and clears the same status-bar text) and `hr_lock_toast::show` every frame.
`dialogs::show` hands every Error dialog to `hr_lock_toast::adopt`, which turns upstream's
"… layer is locked." alerts into the toast (the dialog still opens first, so automation and tests
see it). `hr_lock_toast::refuse(app, id)` is for refusals the shell makes itself (the timeline).
`paint_above_locked_background` runs first in `canvas/tool_input.rs::press_refused`. The card
itself is the shared toast `widgets/hr_toast.rs` (also the Updates toasts).

**Press refusal** (`crates/ui-egui/src/hr_lock_press.rs`). `locked_target(app, tool, p)` is the
one rule for "this press would edit a locked layer"; `shows_locked_cursor` feeds the no-entry
pointer (`canvas.rs::draw_canvas_tool_cursor`, `cursors::no_entry_cursor`, the Mixer Brush's
sign) and `press` the refusal in `tool_event_with_view` (`canvas/tool_input.rs`, before
`fork_tool_event`; `PhotocraftApp::hr_lock_refused` swallows the drag and release). `press`
leaves the Move tool and Lock All painting to upstream's own press refusals (`move_lock`,
`brush_refusal`; their alerts become the toast). `before_transform` runs first in
`transform_tool::begin`.

**Commands**: `layer.unlockAll`, `layer.lockOthers` (`cmd/hr_lock_cmds.rs`, registered in
`cmd/hr_registry.rs`, menu row in `menu_catalog.rs`). No saved data of its own: locks are
upstream's `Layer::locks`.

## Files

- **Own files** (delete on removal):
  - `crates/engine/src/hr_lock_guard.rs` - the guard, `Refusal`, `refuse_if_locked`,
    `narrow_selection`, `lock_owner_of`, `locked_message`; tests.
  - `crates/engine/src/cmd/hr_lock_cmds.rs` - Unlock All Layers, Lock Others; tests.
  - `crates/ui-egui/src/hr_lock_toast.rs` - the toast, `adopt`, `refuse`, Unlock, paint above
    the locked Background.
  - `crates/ui-egui/src/hr_lock_press.rs` - refusal at the press and the no-entry pointer.
  - `crates/ui-egui/src/widgets/hr_toast.rs` - the shared toast card (shared with `updater`;
    keep it if only this area goes).
- **Hook points in upstream files** (`git grep -n "fork(locks"`):
  - `crates/engine/src/lib.rs` - `mod hr_lock_guard`.
  - `crates/engine/src/cmd.rs` - `mod hr_lock_cmds`; `file.new` with `backgroundLayer: "fill"`
    pushes `hr_model::locked_background`.
  - `crates/engine/src/jobs.rs` - `dispatch`: the `hr_lock_violation` call and the
    `narrow_selection` retry; `fn hr_lock_violation`; `apply_job`: the job check.
  - `crates/engine/src/cmd/layer_multi_cmds/selection.rs` - `select_all_layers` skips locked.
  - `crates/ui-egui/src/lib.rs` - `mod hr_lock_toast`; `widgets.rs` - `mod hr_toast`.
  - `crates/ui-egui/src/app.rs` - `take` + `show` each frame.
  - `crates/ui-egui/src/dialogs.rs` - `adopt` in `show`.
  - `crates/ui-egui/src/canvas/tool_input.rs` - `paint_above_locked_background` in `press_refused`;
    the `hr_lock_press::press` block in `tool_event_with_view`.
  - `crates/ui-egui/src/canvas.rs` - the no-entry arm in `draw_canvas_tool_cursor`.
  - `crates/ui-egui/src/tools/transform_tool/begin.rs` - `before_transform` in `begin`.
  - `crates/ui-egui/src/lib.rs` / `app.rs` - field `hr_lock_refused`.
  - `crates/ui-egui/src/menu_catalog.rs` - Layer › Unlock All Layers.
  - `crates/ui-egui/src/tools/vector_ui/path_ops.rs` - `pick_shape_at` skips locked layers.
- **Hooks in other areas' fork files**: `cmd/hr_registry.rs` (specs), `cmd/artboard_cmds/hr_model.rs`
  (`locked_background`, artboards), `cmd/hr_anim_cmds.rs`, `cmd/hr_frames_cmds.rs`,
  `cmd/hr_mask_frames_cmds.rs` (`refuse_if_locked`), `panels/hr_anim.rs` (`hr_lock_toast::refuse`
  for locked keys/drawings), `panels/layer_row.rs` (⌥-click → `LOCK_OTHERS`), `hr_update/mod.rs`
  (uses `hr_toast`).
- **Data and settings**: none of its own (upstream `Layer::locks`, saved by upstream).
- **Shared maps**: `hr_labels.rs` FEATURES rows `layer.unlockAll`, `layer.lockOthers`;
  `GLOSSARY.md` rows Lock, Unlock All/Lock Others, Locked toast; `COMPONENTS.md` rows Toast card,
  Layer locks.

## Depends on / used by

- Needs upstream's `Locks`, `Document::effective_locks`/`locks_at`, history snapshots in
  `dispatch`, and `layer_multi_cmds::surfaces_same`/`layer_bounds`/`set_selection`.
- Used by [artboards](artboards.md) (locked board Background, origin shift),
  [layers-panel](layers-panel.md) (row padlock, Lock Others), animation (keys and drawings refuse
  up front), [updater](README.md) (toast card), [transform](README.md) (`hr_xform` is compared).
- Removing it breaks: Lock Others on the padlock, the locked board Background (it would be an
  unlocked fill), timeline refusals (they would need their own message again).

## Removing it entirely

1. Delete `hr_lock_guard.rs`, `hr_lock_cmds.rs`, `hr_lock_toast.rs` (keep `widgets/hr_toast.rs`
   while the updater uses it).
2. Revert the hook lines listed above to upstream; drop the `hr_registry.rs` line, the menu row,
   the two `hr_labels.rs` rows and the glossary/components rows.
3. In `hr_anim_cmds.rs`, `hr_frames_cmds.rs`, `hr_mask_frames_cmds.rs` replace `refuse_if_locked`
   with a plain `effective_locks(id).all` check returning an error; in `panels/hr_anim.rs`
   replace `hr_lock_toast::refuse` with a status-bar message; in `layer_row.rs` drop the ⌥-click.
4. Decide whether new docs/boards keep a locked Background (`hr_model::locked_background`).
5. `cargo check -p photocraft-engine -p photocraft-ui-egui`; `git grep "fork(locks"` is empty.

## Building on it

- A new tool or command: nothing to do for Lock All; the guard catches it. Refusing up front
  (before a drag starts) is nicer: call `hr_lock_guard::refuse_if_locked` in the engine, or
  `hr_lock_toast::refuse` in the shell. Never write a new lock message or dialog.
- A new `Layer` field that changes what a layer draws: compare it in `hr_lock_guard::same`.
- A new document-wide command that must change locked layers: add it to `EXEMPT`/`EXEMPT_PREFIXES`
  with the reason.
- Another toast: use `widgets::hr_toast::show`/`button`; toasts stack by themselves.
- Tests live in the two engine files (`cargo test -p photocraft-engine hr_lock`).

## On upstream sync

- Keep the `hr_lock_violation` call just before `let out = match (r, pending)` in
  `Session::dispatch`, the `narrow_selection` retry and the `apply_job` check.
- New upstream `Layer` fields: add to `same()` if they change what is drawn.
- Upstream lock alerts must keep "layer is locked" in their text for `adopt` to catch them.
- Keep the `adopt` line in `dialogs::show` and the `locks_at(..).all` skip in
  `select_all_layers` and `pick_shape_at`.

## Known weaknesses

- Tools outside `hr_lock_press::locked_target` (other fork tools) still rely on the guard taking
  the step back after the fact. The Move tool's no-entry pointer shows over the locked layers'
  bounds even where a click would pass through to a layer below.
- Lock Transparency: a flip or scale-up of a layer without a kept original (Keep Quality off)
  looks like paint to the guard and is refused.
- Every checked command compares the whole layer tree (cheap: tiles compare by pointer), and
  `apply_job` clones the document before a job lands.
- The engine and toast tests were never run after the 2026-12-10 rework (cloud does `cargo check`
  only).

## History

- 2026-12-07: central guard (`hr_lock_guard`), status-bar message.
- 2026-12-10: rework after grill: toast with Unlock (`3b19e9b`), Unlock All + Lock Others
  (`28881fe`), locked Background in new docs/boards, paint above it (`d95b557`), pixels/position
  locks, jobs, mixed selections, clicks through locked layers.
- 2026-12-12: review: tags, this doc; toasts stack, toast stays under the pointer and always names
  the layer, timeline refusals use the toast, per-frame masks compared.
- 2026-12-12: refused at the press with a no-entry pointer (`hr_lock_press.rs`) for painting,
  Move, Direct/Path Selection and the Vector reshape tools; Free Transform skips locked layers.
- 2026-12-12: Lock Transparent Pixels in the guard (`transparency_kept`).
- 2026-12-12: Lock Image Pixels no longer refuses edits to a Smart Object's effect (filter) mask;
  it is a mask, like the layer mask (`content_same` in `hr_lock_guard.rs`).
- 2026-12-12: the last refusal (engine) and the shown toast (UI) are kept per thread, so two
  sessions on two threads (parallel tests) don't show each other's "Layer is locked" toast.
- 2026-12-25: menu items that can't run are greyed out (UPSTREAM.md › Fixes from the full app
  test).

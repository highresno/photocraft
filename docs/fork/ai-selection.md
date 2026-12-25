# AI selection

Slug: `ai-selection` · Code tag: `fork(ai-selection)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Object Selection tool (W) uses SAM 2.1.** Drawing a box selects the object inside it; a
  click selects the object under the pointer; the hover highlight (Object Finder, upstream's)
  shows what a click would take. Shift/Alt add and subtract whole objects as before, except on
  the object just picked: **Shift-click next to it adds the part it missed, Alt-click inside it
  takes a part away** (the model runs again with every click so far and the object is replaced;
  "refine clicks", 2026-12-12). Any other edit in between, or no AI model, gives the classic
  whole-object add/subtract. (UPSTREAM.md › AI Object Selection and Select Subject)
- **Select › Subject and Layer › Remove Background use BiRefNet lite**: soft edges around hair
  and fur. Select and Mask's Select Subject button uses the same path.
- **Models download by themselves** the first time the app starts (about 300 MB for these two,
  into `%LOCALAPPDATA%\PhotoCraft\models`, shared by Stable and Experimental). Until they are
  there, or if a model fails, the classic algorithms run and the status bar says so once:
  "Select Subject: the AI model is still downloading. The classic method was used this time."
  A failed download is retried in the background when the model is wanted (at most once a
  minute).
- **Every model download is checked** against the SHA-256 its source publishes; a file with other
  bytes is deleted and the status says "checksum mismatch" (the download is tried again later).
- **On Windows the models run on the graphics card** (DirectML; fastest GPU), else on the CPU.
- **Search** (Ctrl+Space) finds them by other apps' names: Magic Select, Segment Anything, Remove
  BG, Lift Subject, … (rows in `hr_labels.rs`).

## Why

- 2026-12-04, Magnus: the classical Object Selection was weak; he wants the best open models,
  locally. SAM 3 was skipped because its licence is not Apache/MIT.
- 2026-12-06: falling back silently looked like "the AI is bad"; the status bar must say when the
  classic method ran instead.
- Must keep working: every AI call has a classical fallback, and tests, the CLI and the web build
  never load a model (`photocraft_ml::enable` is only called by the desktop app).

## How it works

- **`crates/ml` (`photocraft-ml`)** has no workspace dependencies (upstream never touches it). It
  owns the shared model runtime that later AI areas reuse: the models folder (`models_dir`),
  checked downloads (`download_with` hashes while it writes and only renames the `.part` file into
  place when the SHA-256 matches the pinned `*_SHA256` constant; `download_zip` checks the zip),
  background downloads into numbered slots (`fetch_slot`; 0 BiRefNet, 1 SAM, 2 LaMa, 3
  Real-ESRGAN, 4 Depth), status per slot, the "model not used" notice (`note`, `noted`,
  `wanted`, `take_notice`), and opening an ONNX session on GPU or CPU (`open`). Slot names for
  the user live in `SLOT_NAMES` / `MODEL_NAMES` in `native.rs`, once.
- **SAM** (`native::segment`): the encoder runs once per image (cached by pixel hash in
  `prep::hash`), each prompt then runs only the decoder. Decoder inputs are matched by name and
  shape at runtime (the export's tensor names were never checked from the cloud). With one click
  the best scored of the three alternative masks is picked; with a box or several points the
  single-mask answer.
- **BiRefNet** (`native::subject`): the largest output is the mask, through a sigmoid.
- **`crates/algo/src/segment/ai.rs`** sits in front of the classical functions:
  `object_in_rect`, `object_at_point`, `subject` answer `None` when the model is off or not ready
  (caller runs the classic method), `Some(None)` when the model found nothing. SAM's mask is
  re-cut at the edge with upstream's GrabCut and `finish_region`; BiRefNet's soft mask is used as
  is. A click whose object covers more than 85 % of the canvas counts as "background, nothing".
- The three hooks are early returns at the top of upstream's `object_select`, `object_at`
  (`segment/grabcut.rs`) and `select_subject_with` (`segment/subject.rs`), so every upstream
  caller (tool, Object Finder, Select Subject, Remove Background, Select and Mask, actions) gets
  the AI path without changes.
- Environment: `PHOTOCRAFT_AI=0` (off), `PHOTOCRAFT_MODELS_DIR` (folder), `PHOTOCRAFT_AI_CPU=1`
  (no GPU).

## Files

- **Own files** (delete on removal):
  - `crates/ml/` - the crate: `lib.rs` (public API), `native.rs` (downloads, runtime, SAM,
    BiRefNet, LaMa), `prep.rs` (resize/normalise/hash). `genfill.rs`, `cloud.rs` and the LaMa,
    upscale and depth parts belong to [generative-fill.md](generative-fill.md),
    [image-trace.md](image-trace.md) and [pixel-effects.md](pixel-effects.md).
  - `crates/algo/src/segment/ai.rs` - the AI front of the classical selections (+ test);
    `object_with_prompt` for refine clicks.
  - `crates/engine/src/cmd/smartselect_cmds/hr_object_refine.rs` - refine clicks: the object just
    picked (`ObjectRefine`: document `Arc` right after it, the selection before it, its clicks/box)
    and the ⇧/⌥ click that re-runs SAM with all of them.
- **Hook points in upstream files** (`git grep -n "fork(ai-selection)"`):
  - `crates/algo/src/segment.rs` - `pub mod ai;`
  - `crates/algo/src/segment/grabcut.rs` - early returns in `object_select` and `object_at`.
  - `crates/algo/src/segment/subject.rs` - early return in `select_subject_with` (honours Cancel).
  - `crates/engine/src/cmd/smartselect_cmds.rs` - `mod hr_object_refine`, `refine` at the top of
    `object_at_point`, `remember` after `apply` there and in `object_selection` (box).
  - `crates/engine/src/lib.rs` - `Session::object_refine`.
  - `crates/algo/Cargo.toml`, root `Cargo.toml`, `apps/photocraft/Cargo.toml` - the dependency.
  - `apps/photocraft/src/main.rs` - `photocraft_ml::enable()` at start-up.
  - `crates/ui-egui/src/app/frame.rs` - shows `photocraft_ml::take_notice()` in the status bar.
  - `xtask/src/layers.rs` - `ml` registered as a standalone crate.
- **Data and settings**: no document fields, no preferences. Models on disk:
  `<models>/birefnet-lite/model.onnx`, `<models>/sam2.1-hiera-small/*encoder*.onnx` and
  `*decoder*.onnx` (from a zip). Sources: `onnx-community/BiRefNet_lite-ONNX` (MIT),
  `vietanhdev/segment-anything-2.1-onnx-models` (Apache-2.0), both on Hugging Face.
- **Shared maps**: `hr_labels.rs` FEATURES rows for `tools.select.objectSelection`,
  `select.subject`, `layer.removeBackground`; one `GLOSSARY.md` row (Tools and panels).

## Depends on / used by

- Needs nothing from other areas. Used by: [generative-fill.md](generative-fill.md) (Remove's
  LaMa, Generative Fill's download helpers), [image-trace.md](image-trace.md) (Real-ESRGAN slot),
  [pixel-effects.md](pixel-effects.md) (Rim Light calls `photocraft_ml::subject`, Volumetric
  Light the depth slot). Removing the whole crate breaks all of those; removing only AI
  selection means deleting `ai.rs` and its three hooks and keeping the crate.

## Removing it entirely

1. Delete `crates/algo/src/segment/ai.rs`; remove `pub mod ai;` and the three early returns
   (`grabcut.rs` ×2, `subject.rs`). Upstream's classical code below them is untouched.
2. If no other area still uses `crates/ml`: delete it, its line in root `Cargo.toml`,
   `crates/algo/Cargo.toml`, `apps/photocraft/Cargo.toml`, `crates/engine/Cargo.toml`,
   `crates/ui-egui/Cargo.toml`, `xtask/src/layers.rs`, the `enable()` call in `main.rs` and the
   notice in `frame.rs`. Otherwise drop only slots 0 and 1 from `native.rs` (keep slot numbers
   of the others or renumber `SLOT_NAMES`/`MODEL_NAMES`/`fetch_slot` together).
3. Remove the three FEATURES rows and the GLOSSARY row.
4. Check: `cargo check -p photocraft-algo -p photocraft-ml -p photocraft-ui-egui -p photocraft`;
   `git grep "fork(ai-selection)"` returns nothing. Model files on Magnus's PC can stay.

## Building on it

- A new local model: a new slot in `native.rs` (`SLOTS`, `SLOT_NAMES`, `MODEL_NAMES`, `STATUS`,
  `fetch_slot`), its inference in its own file like `depth.rs`/`upscale.rs`, opened with
  `open` (GPU first) and wrapped in `noted(slot, …)` so failures reach the status bar. Never a
  second downloader or notice channel.
- New selection behaviour (negative clicks, refine with more points) goes in `ai.rs` +
  `ml::Prompt` (it already has negative points); the tool side is upstream's Object Selection.
- Keep every AI call optional with a classical fallback; tests never call `enable`.
- Update this file, `UPSTREAM.md` (with an `Area:` line), `GLOSSARY.md` and `hr_labels.rs` in the
  same commit.

## On upstream sync

- Keep the three early-return hooks at the top of `object_select`, `object_at` and
  `select_subject_with`; if upstream renames or splits them, move the hooks along.
- Upstream's `docs/architecture.md` plans its own `ml` crate (`photocraft-ml`, gap G15). If it
  ever lands, the names collide: rename ours (e.g. `hr-ml`) or adopt theirs, and ask Magnus
  which segmentation model to keep if theirs has one.

## Known weaknesses

- No UI shows model status or download progress; `photocraft_ml::status()` is only an API.
- Refine clicks: the hover highlight still shows the whole object under the pointer, not the
  refined result; a Shift-click within a quarter of the object's size of it counts as refining
  (a separate object that close is folded into the same object).
- BiRefNet's mask is 1024 × 1024 stretched over the image: on big photos the soft edge is
  smooth but not pixel-sharp.
- SAM decoder tensor names were matched by guesswork; an export update could break it (the
  notice then says so and the classic method runs).

## History

- 2026-12-04: SAM 2.1 + BiRefNet with classical fallback (`d07d17345`).
- 2026-12-06: status-bar notice and background retry; DirectML on Windows.
- 2026-12-12: area review: tagged `fork(ai-selection)`, Cancel honoured after the model,
  search aliases, model names listed once.
- 2026-12-12 (fix jobs): every model download pinned to its published SHA-256; refine clicks
  (`engine/src/cmd/smartselect_cmds/hr_object_refine.rs`, `ai::object_with_prompt`).
- 2026-12-25: aI models give their memory back after two minutes, so effects stay fast
  (UPSTREAM.md › Fixes from the full app test).

# AI Upscale

Slug: `ai-upscale` · Code tag: `fork(ai-upscale)` · Last reviewed: 2026-12-28

## What Magnus sees

- **Image › AI Upscale…** makes the whole image 2 or 4 times as wide and high with a local AI model
  (UPSTREAM.md › AI Upscale). The dialog holds:
  - **Before** and **after** of a part of the image, side by side; drag to look at another part.
  - **Scale**: 2x or 4x. **Style**: Faithful (sharp and true to the original) or Creative (draws new
    detail), with **Creativity** 0–8. **New Size**.
  - **Download model** in the right picture until the chosen style's model is on this PC (Faithful
    about 2 GB, Creative about 5 GB). OK waits for it.
- Text, shapes and Vector layers are drawn again from their vectors, so they stay perfectly sharp.
  Pictures inside Smart Objects are redrawn too, and a transformed layer grows from its original
  pixels. Masks and cut-out edges get sharp with the pictures.
- It runs as a background job with progress and Esc, and is one History step.
- Image › Image Size… is unchanged.

## Why

- 2026-12-28, Magnus: "Fix upscale på best muligvis" (after the comparison with Photoshop's
  Generative Upscale). Quality goes ahead of speed and download size.
- Must keep working: nothing is sent off the PC; nothing downloads until he presses Download; type and
  shapes never go through a model.

## How it works

**The two models** (chosen after a comparison on 2026-12-28; both may be used commercially):

| Style | Model | Runs in | Tile |
|---|---|---|---|
| Faithful | VOSR 2.0, 8-bit ONNX (Apache-2.0) | ONNX Runtime (DirectML, else the processor) | 512 px, overlap 64 |
| Creative | Kandinsky ImageSR 2.0 4B, 8-bit (MIT), with the FLUX.1 VAE (Apache-2.0) | stable-diffusion.cpp, script `kandinsky.dgl` | 1024 px, overlap 256 |

**ml crate.** `lib.rs`: `Upscaler`, `upscaler_setup`, `upscaler_download`, `upscaler_run` (an image in, finished
rows out, so any size works). `tiles.rs` cuts, fades and joins the tiles and takes each tile's broad
colours from the original (diffusion models drift in colour). `vosr.rs`: always draws at 4x and
halves for 2x, which measured better than a direct 2x (text: 34.1 against 28.9 dB). The noise belongs to
the place in the image, not to the tile, so neighbours agree in the overlap. Afterwards 70 % of what
the original still says differently is put back, unless the original has visible JPEG blocks
(`blockiness`), which must not come back. If the graphics card fails or answers nonsense, the
processor takes over. `kandinsky.rs`: writes the tiles as PNG files, one `sd-cli` run redraws them all
(the model loads once), then they are joined. `packs.rs`: the downloads of every on-request model
and of stable-diffusion.cpp (Generative Fill's too); a runtime from before 2026-12-28 has no
`imagine-release.txt` and is replaced by a newer one the first time Creative is downloaded, since older ones
can't run scripts.

**Engine.** `cmd/hr_upscale_cmds.rs`: `image.aiUpscale`, `image.aiUpscaleSetup`, and the dialog's `preview`.
`cmd/hr_upscale_layers.rs`: which pictures go through the model. The contents of Smart Objects are enlarged
the same way (3 levels deep) and the placement divided by the factor; a transformed layer's kept
original (`hr_xform`) is enlarged instead of what it shows, or only drawn again when it has the pixels
already; then `resample_doc` (Image Size) resizes everything, and the new pictures and masks replace the
resized ones. `cmd/hr_upscale_pixels.rs`: one picture: see-through areas are filled from their
surroundings before the model sees them, transparency is enlarged as a picture of its own (by the
Faithful model; plainly when only Creative is downloaded), 32-bit pictures are shown to the model as
screen values and get their highlights back.

**UI.** `dialogs/hr_upscale_ui.rs`: an ordinary command dialog. The preview runs on its own thread
once the choices settle, and stops when they change or the dialog goes away.

## Files

- **Own files:** `crates/ml/src/{vosr,kandinsky,tiles,packs}.rs`, `crates/ml/src/kandinsky.dgl`,
  `crates/engine/src/cmd/hr_upscale_{cmds,layers,pixels,tests}.rs`,
  `crates/ui-egui/src/dialogs/hr_upscale_ui.rs`, this file. (`packs.rs` is shared with Generative Fill.)
- **Hook points** (`git grep -n "fork(ai-upscale)"`): `engine/src/cmd.rs` (modules), `cmd/hr_registry.rs`
  (commands), `ui-egui/src/dialogs.rs` (body, confirm, OK waits, open), `menu_catalog.rs` (the menu row),
  `hr_search.rs` (opens the dialog; setup is internal), `panels/actions.rs` (editing a recorded step),
  `ml/src/{lib,native}.rs`.
- **Data and settings:** the dialog's last choices in Preferences `dialogs["image.aiUpscale"]`. Models in
  `<models>/vosr-2.0-int8/`, `<models>/kandinsky-imagesr-2.0/`, runtime in `<models>/generative/runtime/`. Log of a
  Creative run: `<app data>/logs/ai-upscale.log`. Nothing new in the file format.
- **Shared maps:** `hr_labels.rs` (aliases), `GLOSSARY.md`, `COMPONENTS.md` (model download button).

## Depends on / used by

[generative-fill](generative-fill.md) (runtime, `fill_unknown`, the download button), [ai-selection](ai-selection.md)
(the ONNX side of the ml crate), [transform](transform.md) (`hr_xform`), Image Size (`resample_doc`).
Nothing builds on it.

## Removing it entirely

Delete the own files except `packs.rs`, take out the hook lines, `upscaler_*` and `Upscaler` in `ml/src/lib.rs`, the
`hr_labels.rs`, glossary and component rows. Check: `cargo check -p photocraft-ui-egui`, `git grep "fork(ai-upscale)"`.

## Building on it

A better model: a new file beside `vosr.rs` with `FILES`, a `Pack` and an `upscale` of the same shape,
and an arm in `Upscaler`; tiling, colours, layers and dialog stay. To look at a real result from the
command line: the ignored test `upscale_a_picture` in `vosr.rs`. Tests: `hr_upscale_tests.rs` (with a
stand-in model), `tiles.rs`, `vosr.rs`, `packs.rs`.

## On upstream sync

If `resample_doc` changes what it resizes, check that pictures and masks are still replaced after it.
A new kind of layer with pixels needs an arm in `hr_upscale_layers.rs`. If upstream gets its own
Generative Upscale, compare the results and keep the better one.

## Known weaknesses

- Tested on a processor only (2026-12-28): DirectML and CUDA runs, speed and memory use on a
  graphics card, and Photoshop side by side are unverified.
- Faithful can break small letters with a stroke through them (ø) in tiny text inside pictures.
- Linked, warped, distorted or stack-mode Smart Objects are enlarged plainly; the result says how
  many (`plain`).
- CMYK, Lab, Indexed and Bitmap images are refused.
- Changing a Generative layer's variant after an upscale puts it back at its old place and size, as after
  Image Size.

## History

- 2026-12-28: built.

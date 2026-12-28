# Generative Fill and AI Remove

Slug: `generative-fill` · Code tag: `fork(generative-fill)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Generative Fill.** With a selection, the floating task bar holds a prompt field, a sparkle
  button (Generate, also Enter) and a Variants menu (1–8, default 2). The rest sits in the
  selection tools' options at the top, after Select and Mask…: Reference (up to 9 layers whose
  look guides the result), the Model menu (This PC, FLUX Fill, Nano Banana), Fast/Best, and the
  model's setup (Download model (~9 GB), its progress, Retry, or Add API key for a cloud model)
  until Generate can run. An empty prompt removes what is selected. (UPSTREAM.md › Generative Fill)
- **Generative layer.** The result is a new layer above the active one, named "Generative:
  <prompt>", holding the whole generated crop with a **Layer Mask** made from the selection
  (feather, expand or paint it like any mask). The first variant shows as soon as it is ready;
  the others follow one by one ("Making variant 2 of 4…"); Esc stops and keeps what is made.
  (Variants one by one; Layer Mask instead of a cut edge)
- **On a Generative layer** the task bar shows ‹ n / N ›, the prompt, Variants, Model, Quality,
  Regenerate (a new seed) and Expand…; Properties shows the same with variant buttons and the
  seed. The layer remembers prompt, seed, quality, crop, model and the variant shown in its XMP,
  so Regenerate works after reopening; the variant images themselves live in memory until the
  app closes.
- **Generative Expand.** Image › Generative Expand… (and Expand… on a Generative layer): pixels to
  add on each side; the canvas grows (its own History step), the new area plus a 16 px feathered
  band inside the old edge is selected and filled. (Cloud models and Generative Expand; No black
  frame on Expand) If the model or its API key is missing, Expand says so before the canvas
  changes.
- **Cloud models** with Magnus's own API key: FLUX Fill (Black Forest Labs) and Nano Banana
  (Google Gemini). Keys are pasted with Add API key and saved on this PC only.
- **Remove tool Mode: Local AI / Cloud AI / Native.** Local AI = LaMa on this PC (downloaded at
  start-up, ~200 MB); Cloud AI = the cloud model with a key (Add API key appears next to Mode
  when none is saved); Native = the classical patch fill. Local without the model says "AI model
  not ready: using Native". (UPSTREAM.md › AI Remove tool with LaMa)

## Why

- 2026-12-06, Magnus: Photoshop's Generative Fill, but local first and better (variants with any
  model, a re-editable layer, references). Cloud models only as an option, with his own key.
- 2026-12-06: Remove tool must offer Local / Cloud / Native.
- 2026-12-09 grill: variants shown one by one ("vis fortløpende"), Esc keeps finished ones, a
  1–8 Variants menu (one remembered setting), the edge as a normal Layer Mask. A soft repainted
  zone with colour matching was tried and taken out the same day ("mye verre"): do not retry seam
  tricks without asking him.
- Must keep working: the pixels below are never changed; a Generative layer can always be
  regenerated from its XMP; nothing downloads until he presses Download.

## How it works

**ml crate (`crates/ml`, fork crate shared with [ai-selection](ai-selection.md)).**
`packs.rs` downloads the models and the runtime (shared with [ai-upscale](ai-upscale.md)). `genfill.rs` runs stable-diffusion.cpp's `sd-cli` as a subprocess with FLUX 3 Image Klein
(Q8_0 GGUF), the FLUX.2 VAE and the Qwen3-VL 4B text encoder, all downloaded on request into
`<models>/generative/` (runtime: CUDA 12 build when `nvidia-smi` answers, else Vulkan; Windows
only). Every download is checked: the model files against the SHA-256 in `FILES`, the runtime zips
against the `digest` GitHub publishes for each release file (a file without one is not picked). A selection covering ≥ 90 % of its crop runs as a reference edit (`-r` + prompt), a
smaller one as inpaint (`-i` + `--mask`, the crop also as reference); if inpaint exits with an
error it retries as a reference edit. Before a local run the app drops its own AI models from the
graphics card (`native::release_gpu`) so `sd-cli` has all its memory; the decode is tiled
(`--vae-tiling`). Each run is logged to `<app data>/logs/generative-fill.log` (previous:
`.old.log`), written every 3 s while it runs, with an `nvidia-smi` snapshot before and after. `cloud.rs` calls BFL `flux-pro-1.0-fill` (polled job) or Gemini
`generateContent` (`gemini-3.1-flash-image`, overridable by the `geminiModel` key). LaMa
(`native.rs` slot 2, `inpaint`) is the Remove tool's local model. `lib.rs` exposes
`GenRequest`, `GenSetup`, `generate`, `gen_setup`, `gen_download`, `cloud_*`, `inpaint*`.

**Engine.** `cmd/hr_genfill_cmds.rs`: `plan` reads params, the selection (or the layer's mask on
Regenerate) and a crop around it (half the selection's size on each side, ≤ 12 000 px a side);
`generate_work` composites the crop (the layer being regenerated hidden), scales it to ~1 MP
(Fast, 16 steps) or 1.6 MP (Best, 28 steps), pre-fills transparent/selected pixels
(`hr_genfill_prep.rs`, pull-push) and calls the local or cloud model; `correct_shift` takes out
the mean colour drift on a 4 px ring. The job's finish writes the first variant into a new or
the regenerated layer, adds the Layer Mask (`soft_mask`, plain selection coverage) and the XMP
(`meta_xmp`, namespace `https://highres.no/ns/photo-genfill/1.0/`, attribute `hrgen:data`,
JSON `v:1`). Variants are kept in a static cache (8 layers) keyed by layer id and run seed.
`hr_genfill_more.rs` queues the remaining variants; the app's frame tick starts
`image.generativeMore`, which makes them one at a time (seed + k) and appends each.

Commands: `image.generativeFill`, `image.generativeVariant`, `image.generativeMore` (not
journaled), `image.generativeExpand` (two `image.canvasSize` steps, `select.rect`, then a fill),
`image.generativeCloudKey` (not journaled; never returns the key), `image.generativeSetup`.
Remove: `paint.remove` param `"mode"` (`local`/`cloud`/`native`; old `"ai": false` = native),
parsed in `retouch_cmds/remove.rs`, which calls `photocraft_algo::remove_ai::{ai_fill,
cloud_fill}` before the classical `remove_with` (fallback whenever the AI answers `None`).

**UI.** `hr_genfill_ui.rs` draws everything: `bar` (task bar lead for Selection and a Generative
layer), `properties`, `model_picker`, `reference_button`, `quality`, `variants_picker`,
`setup_controls`, `remove_key_button`, `tick`.

## Files

- **Own files** (delete on removal):
  - `crates/ml/src/genfill.rs` - local runtime, downloads, `sd-cli` runs, log.
  - `crates/ml/src/cloud.rs` - cloud models and keys.
  - `crates/algo/src/remove_ai.rs` - LaMa / cloud in front of the Remove tool's fill.
  - `crates/engine/src/cmd/hr_genfill_cmds.rs` (+ child `hr_genfill_more.rs`) and
    `hr_genfill_prep.rs` - the commands.
  - `crates/ui-egui/src/hr_genfill_ui.rs` - bar, Properties, pickers, key and download buttons.
- **Hook points in upstream files** (`git grep -n "fork(generative-fill)"`):
  - `crates/algo/src/lib.rs` - `pub mod remove_ai`.
  - `crates/engine/Cargo.toml` - `photocraft-ml` dependency.
  - `crates/engine/src/cmd.rs` - the two modules; `cmd/hr_registry.rs` - `specs()` line.
  - `crates/engine/src/cmd/retouch_cmds/remove.rs` - `Mode`, `parse_mode`, Cloud check, wider
    window, AI call, tests; `retouch_cmds.rs` - the `"mode"` text in the params doc.
  - `crates/ui-egui/Cargo.toml` - `photocraft-ml`; `lib.rs` - `mod hr_genfill_ui`.
  - `crates/ui-egui/src/app/frame.rs` - `hr_genfill_ui::tick`.
  - `crates/ui-egui/src/tools/hr_context_bar.rs` - `Situation::Selection`/`Pixel` lead (shared
    with menus-prompts).
  - `crates/ui-egui/src/hr_selection_options.rs` - Reference, Model, Quality, setup (file owned
    by menus-prompts).
  - `crates/ui-egui/src/panels/properties.rs` - `hr_genfill_ui::properties`.
  - `crates/ui-egui/src/dialogs/filter_dialog.rs` - `image.generativeExpand` gets a dialog.
  - `crates/ui-egui/src/menu_catalog.rs` - Image › Generative Expand….
  - `crates/ui-egui/src/state/tool_options.rs` - fields and defaults.
  - `crates/ui-egui/src/tools/retouch_ui.rs` - Remove Mode dropdown, `remove_key_button`,
    `"mode"` param; `tools/tool_reset.rs` - `remove_mode` reset.
  - `crates/ml/src/lib.rs`, `native.rs`, `Cargo.toml` - the API above, LaMa slot, `base64`/`image`
    deps for cloud.
- **Data and settings**:
  - Layer XMP `hrgen:data` (JSON: `v, prompt, seed, count, quality, crop, pick, model`): saved
    in `.pcraft` and PSD as ordinary layer XMP; no manifest field of our own.
  - Tool options (saved with the UI state): `remove_mode` ("local"), `hr_gen_prompt`,
    `hr_gen_quality` ("fast"), `hr_gen_refs`, `hr_gen_model` ("local"), `hr_gen_variants` (2).
  - Disk: `<models>/generative/` (runtime + ~9 GB models), `<models>/lama/lama_fp32.onnx`,
    `<models>/../cloud-keys.json` (API keys, plain JSON), `<app data>/logs/generative-fill.log`.
    `<models>` = `%LOCALAPPDATA%\PhotoCraft\models` or `PHOTOCRAFT_MODELS_DIR`.
  - Environment: `PHOTOCRAFT_SD_CLI`, `BFL_API_KEY`, `GEMINI_API_KEY`, `PHOTOCRAFT_AI=0`.
- **Shared maps**: `hr_labels.rs` aka row for `image.generativeFill`; `hr_search.rs` INTERNAL
  rows for Variant, CloudKey, More, Setup and the Search dialog for Generative Fill (owned by
  [search-names](search-names.md)); `GLOSSARY.md` rows "Generative layer", "Generative Fill /
  Expand", "Remove tool (Local / Cloud / Native)".

## Depends on / used by

Needs [ai-selection](ai-selection.md)'s ml crate plumbing (`native.rs` downloads, `enable`,
notices), [masks](masks.md) (the Layer Mask on the Generative layer, Regenerate reads it),
[menus-prompts](menus-prompts.md) (task bar and selection options that host the controls), the
jobs system and `layer_place`. Nothing else builds on it. Removing it breaks: the Remove tool's
Mode dropdown (Native only remains) and Search's Generative Fill entry.

## Removing it entirely

1. Delete the own files above.
2. Revert every `fork(generative-fill)` hook line; in `remove.rs` drop `Mode`/`parse_mode` and
   call `remove_with` directly with the old margin; drop `remove_mode` from tool options, reset
   and params.
3. Remove `CLOUD_PROVIDERS`, `cloud_*`, `Gen*`, `gen_*`, `generate`, `inpaint*` from
   `ml/src/lib.rs`, LaMa (slot 2) from `native.rs` (renumber `SLOTS`, `SLOT_NAMES`), and the
   `base64`/`image` deps if nothing else uses them.
4. Drop the `hr_labels.rs`, `hr_search.rs` and `GLOSSARY.md` rows.
5. Old files keep opening: `hrgen:data` is only XMP; the layers become plain pixel layers with a
   mask. Saved `hr_gen_*` tool options are ignored by serde.
6. `cargo check -p photocraft-ui-egui`; `git grep "fork(generative-fill)"` returns nothing.

## Building on it

- New models: a local runtime goes in `ml/genfill.rs` (or a sibling file) behind `generate`; a
  cloud model gets an id in `CLOUD_PROVIDERS`, a branch in `cloud::generate`/`inpaint`, an
  env key in `env_key`, and the hint in `key_button`. Engine and UI pick it up from the list.
- New per-layer settings go in `Meta` (keep `from_json` tolerant: old layers lack the field).
- Anything shown for a Generative layer goes through `hr_genfill_ui` so task bar and Properties
  stay the same; controls with a selection go in `hr_selection_options` via this file's pickers.
- The Generative layer's edge is a normal Layer Mask: build edge features in [masks](masks.md).
- Tests: `hr_genfill_cmds.rs` tests (XMP round trip, model size, hole, drift, bad params,
  Expand canvas), `remove.rs` `hr_mode_tests`, `ml` `genfill` tests. Update this file,
  `UPSTREAM.md` and `GLOSSARY.md` in the same commit.

## On upstream sync

Upstream has no Generative Fill. If it adds one, compare and ask Magnus which to keep. Keep layer
`xmp` round-tripping (`hrgen:data`). If upstream changes `remove.rs` (`run_remove`/`plan`), keep
the AI call in front of `remove_with` and the wider window when the model is ready.

## Known weaknesses

- Local runtime download picks Windows builds only: no Mac (his brother's planned Mac build).
- Variants live in memory only: after a restart only the chosen one is left.
- The variant time tooltips assume the local model, also for cloud models.
- `gen_setup()` checks files on disk every frame while the setup controls show.
- API keys sit in plain JSON next to the models folder (not the OS keychain).
- Live cloud APIs and LaMa's ONNX I/O were never run in a test here; LaMa runs on the CPU unless
  DirectML loads.
- Downloaded models (FLUX Kommunity Licence, Qwen Apache-2.0, LaMa Apache-2.0) are not listed in
  `ATTRIBUTION.md` or About.

## History

- 2026-12-06: AI Remove with LaMa (`f03ecc0e9`), Mode Local/Cloud/Native (`3592ce48b`),
  Generative Fill (`fcbee4868`), cloud models and Generative Expand (`b82d72e82`).
- 2026-12-07: Select All runs as a reference edit, run log (`898279614`).
- 2026-12-09: no black frame on Expand (`929d851f5`), Variants menu, Layer Mask edge, variants one
  by one (`f3453ffa1`, `b04b3bc43`, `b0ae7b934`); soft zone reverted (`9ec883e68`).
- 2026-12-12: area review: tags, this file; Regenerate always draws a new seed; Add API key next
  to the Remove tool's Mode; a failed download no longer hides other status messages.
- 2026-12-12 (fix jobs): downloads checksum-checked (models pinned, runtime by GitHub's digest);
  Generative Expand checks the model or API key before the canvas grows (`model_unavailable`).
- 2026-12-15: slow / stuck local run: free the app's AI models from the graphics card first, tiled
  decode, live log with graphics card snapshot.
- 2026-12-25: generative Expand puts everything back when it fails, and is one undo step
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: remove says why when Cloud AI fails (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: generative Fill's variants are saved in the file (UPSTREAM.md › Fixes from the full
  app test).

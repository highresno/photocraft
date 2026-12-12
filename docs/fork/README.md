# Imagine feature areas (fork docs)

Everything Magnus's Imagine has that upstream PhotoCraft does not, split into **areas**. Each
area is documented like a plugin: what it does, every file and hook point it touches, how to
remove it entirely, and how to build on it. `UPSTREAM.md` › Local changes stays the per-change
log for upstream syncs; each of its entries belongs to one area below.

## Rules

- **Every new feature or change belongs to an area.** Add it to that area's file in the same
  commit (and its `UPSTREAM.md` entry as before). A feature that fits no area gets a new row here
  and a new file from [`_template.md`](_template.md).
- **Tag the code.** Fork lines in upstream files are marked `// fork(<slug>): why`, so
  `git grep -n "fork(<slug>)"` lists every hook point of an area. Whole fork files (most `hr_*`
  files, `crates/hr-*`, `apps/photocraft-hr`) start with `//! fork(<slug>): what it is`. A plain
  `// fork:` is legacy: retag it when you touch it.
- **Lines that serve two areas** name both: `// fork(masks, locks): ...`.
- Reviewing an area (clean-up pass): follow [`review-checklist.md`](review-checklist.md).

## Areas

| # | Area | Slug | Doc | Reviewed |
|---|------|------|-----|----------|
| 1 | Update system and fork setup (updater, launcher, name Imagine, icon, branding) | `updater` | [updater.md](updater.md) | 2026-12-12 |
| 2 | Window and theme (dark theme, brightness, title bar, window buttons, Home, New Document) | `shell` | [shell.md](shell.md) | 2026-12-12 |
| 3 | Panels and layouts (docking, layouts, Window menu, flyouts, Focus Mode) | `panels` | [panels.md](panels.md) | 2026-12-12 |
| 4 | Toolbar and tool switching (Pixel/Vector, editor, tool wheel, shortcuts, options bar, cursors) | `toolbar` | [toolbar.md](toolbar.md) | 2026-12-12 |
| 5 | Search and names (Ctrl+Space, favourites, `hr_labels.rs`, glossary, aliases) | `search-names` | [search-names.md](search-names.md) | 2026-12-12 |
| 6 | Layers panel (Finder Layers, header, shy layers, rename, delete, thumbnails) | `layers-panel` | [layers-panel.md](layers-panel.md) | 2026-12-12 |
| 7 | Right-click menus and prompt cards (canvas menu, save prompt, card prompts) | `menus-prompts` | [menus-prompts.md](menus-prompts.md) | 2026-12-12 |
| 8 | Layer locks | `locks` | [locks.md](locks.md) | 2026-12-12 |
| 9 | Masks (vector-mask overlay, Expand, Select and Mask on effect masks) | `masks` | [masks.md](masks.md) | 2026-12-12 |
| 10 | Transform (non-destructive layers, Move tool box and picking, select behind, isolation, Reset Transform) | `transform` | [transform.md](transform.md) | 2026-12-12 |
| 11 | Vector layers and vector engine (one layer type, sharp zoom, `hr-*` geometry crates) | `vector-layers` | [vector-layers.md](vector-layers.md) | 2026-12-12 |
| 12 | Vector tools (pen/path, Shape Builder, Scissors, Live Corners, Join, linked shapes) | `vector-tools` | [vector-tools.md](vector-tools.md) | 2026-12-12 |
| 13 | Vector panels (Stroke, Align, Merge Shapes, fill/stroke chips, gradients) | `vector-panels` | [vector-panels.md](vector-panels.md) | 2026-12-12 |
| 14 | Live Effects core (effect list, effect layers, Effects menu, live adjustments, async renders) | `live-effects` | [live-effects.md](live-effects.md) | 2026-12-12 |
| 15 | Pixel effects (Lens Flare, Smart Glow, light/retro, Flame/Tree/Frame, Lens Blur depth) | `pixel-effects` | [pixel-effects.md](pixel-effects.md) | 2026-12-12 |
| 16 | Vector effects (Symmetry, Offset, Lattice, Trim, Halftone, Apply All) | `vector-effects` | [vector-effects.md](vector-effects.md) | 2026-12-12 |
| 17 | Artboards | `artboards` | [artboards.md](artboards.md) | 2026-12-12 |
| 18 | Smart Objects, import and export (SVG, PSD, Photo files, copy layers) | `smart-objects-io` | [smart-objects-io.md](smart-objects-io.md) | 2026-12-12 |
| 19 | Image Trace | `image-trace` | [image-trace.md](image-trace.md) | 2026-12-12 |
| 20 | Generative Fill and AI Remove | `generative-fill` | [generative-fill.md](generative-fill.md) | 2026-12-12 |
| 21 | AI selection (SAM, BiRefNet, Select Subject) | `ai-selection` | [ai-selection.md](ai-selection.md) | 2026-12-12 |
| 22 | Animation Mode | `animation` | [animation.md](animation.md) | 2026-12-12 |
| 23 | Brushes (shortcuts, hardness, previews, cursor, resize) | `brushes` | [brushes.md](brushes.md) | 2026-12-12 |
| 24 | Colour (colour picker, swatches, eyedropper, Style/Swatch Picker) | `colour` | [colour.md](colour.md) | 2026-12-12 |
| 25 | Guides, number fields and type (bleed guide, math in fields, point/paragraph) | `guides-fields-text` | [guides-fields-text.md](guides-fields-text.md) | 2026-12-12 |
| 26 | Upstream fixes and tests (cherry-picks, community fixes, switched-off tests) | `upstream-fixes` | [upstream-fixes.md](upstream-fixes.md) | 2026-12-12 |

Shared maps that every area uses: `GLOSSARY.md` (names), `COMPONENTS.md` (shared widgets),
`crates/ui-egui/src/hr_labels.rs` (shown names and search aliases), `crates/ui-egui/src/hr_tokens.rs`
(fixed-meaning colours).

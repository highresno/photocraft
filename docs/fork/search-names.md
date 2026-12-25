# Search and names

Slug: `search-names` · Code tag: `fork(search-names)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Search on Ctrl+Space** (⌘Space on a Mac): a quick tap opens Search at the mouse pointer
  (kept on screen); held while clicking or dragging it is still the temporary Zoom In. Ctrl+F is
  free (Cycle Screen Mode took it). UPSTREAM.md › Search on Ctrl+Space.
- **The Search window**: one field (Esc cap on the right), rows with icon, the command's real
  name ("Delete Layer", not "Layer"), its menu path as a muted breadcrumb and its keys as caps.
  Typing matches fuzzily, marks the matched letters, and groups rows under Favorites, Recent,
  Tools, Commands, Panels. Empty field lists Favorites, then Recent. UPSTREAM.md › Command search
  with favorites.
- **Favorites**: the star on a row or Ctrl+D adds/removes one; Alt+↑/↓ reorders them (empty
  field). Favorites and recent commands survive a restart.
- **Every feature is found**, also ones without a menu place (vector effects, Generative Fill,
  Shy Layer, Join, Pixel / Vector / Animation mode…), with a place as path. Rows that can't run now
  are greyed and say why instead of the path. UPSTREAM.md › Every feature in Search.
- **Other apps' names find things**: "Camera Raw Filter", "Refine Edge", "Layer Style", "Trim
  Paths", "Repeater", and for tools "Selection Tool", "Pan", "Rotate Canvas", "AI Remove"…; an
  exact other name ranks like the real name. UPSTREAM.md › Feature names and search aliases.
- **Magnus's names everywhere**: Shape layer → Vector layer, Filter menu → Effects, Layer Style /
  Smart Filter → Effects, Effect Mask → Layer Mask, and a few own names ("Effect Blending
  Options…", "Show or Hide Mask Overlay", "Reset Position"), in menus, Search, Layers rows and
  dialog titles. English only. UPSTREAM.md › One label table, glossary and component map.

## Why

- 2026-12-04: Search one quick keypress away, where he is working.
- 2026-12-05: the old list was "ugly and hard to read"; he wanted a favourites section.
- 2026-12-08: a name in ONE place; renames are made in chat; Search must find things by the names
  other apps use (15 years of Illustrator/Photoshop/AE muscle memory).
- 2026-12-09: Roughen and others were missing from Search. Everything he can use must be in
  Search, also what we build later, without anyone remembering to add it. Unavailable rows are
  greyed with a reason, not hidden (grill cards).
- 2026-12-07: the app must not drift apart: one label table, one glossary, one component map.

## How it works

- **Opening**: `input/hr_search_tap.rs` watches the Search key (`DEFAULT` = `Cmd+Space`, or the
  user's own key for `edit.search`). `tick` arms on key down and opens Search on a quick release
  with nothing else in between; `owns_key` tells `shortcut_dispatch` to leave that key alone;
  `anchor` places the window at the pointer when it opened.
- **Window**: `dialogs/palette.rs::show` (upstream) hands over to `dialogs/hr_palette.rs::show`
  while `hr_palette::ENABLED` is true. `entries` builds every row each frame the window is open:
  live menu items (`menus::menu_items`, `menus::is_live`), plus `hr_search::extras`, plus
  `Tool::ALL`. `rows` scores and groups them; `score_entry` matches the name, path, English name
  and aliases. Fuzzy matching is in `hr_palette/fuzzy.rs`; row names (`display_name_en`, verb
  submenus), icons (`command_icon`, `panel_icon`) and key caps in `hr_palette/names.rs`.
- **Running a row**: `note_pick` records the pick as recent, then a command goes through
  `menus::invoke`, a tool through `tool_memory::select` (same switch as the toolbar).
- **Favorites / recent**: saved in `Preferences::dialogs["hr.search"]` as `{"favorites": [ids],
  "picked": [ids]}` (`hr_palette::saved`/`save`). Recent is only what was picked in Search
  (`note_pick`, newest first, 8 kept; since 2026-12-12). Upstream's `palette-recent` list (every
  command run from menus and keys) is no longer read, nor the old saved `"recent"` list. Favorites
  are capped at 64. `claim_keys` (called first in `input/shortcuts.rs`) takes Ctrl+D and Alt+↑/↓
  while Search is open.
- **Extras**: the engine registers every fork command from ONE list,
  `crates/engine/src/cmd/hr_registry.rs` (`specs`, `ids`). `hr_search::extras` lists each id there
  that no menu has and that `INTERNAL` doesn't name (each with its reason). `PLACES` gives the
  path by id prefix (a test fails without one). `hint` is the greyed row's reason (engine
  `enabled` error; vector effects "Works on Vector layers"). `invoke` runs picks that need a
  panel's params (mode switch, vector effect, Generative Fill dialog, Export Video);
  `is_enabled`/`checked` serve the three mode shell commands `view.hrPixelMode`,
  `view.hrVectorMode`, `view.hrAnimationMode`.
- **Names**: `hr_labels.rs` is the ONE table. `FEATURES` = one row per command id (tools by their
  `tools.select.*` id): optional shown `name`, and `aliases`. `english_id` (by id) and `english`
  (whole strings: `exact`, then a renamed feature's unique label, then `WORDS`) are checked first
  by `i18n::tr`, `tr_ctx` and `tr_id` when the language is English. `top_menu` shows Filter as
  Effects; `menu_segment` puts the engine's Smart Filter commands in the Layer Style submenu.
  `aliases` = our aliases + upstream's `search_keywords`. The app name (Imagine) is a separate
  rewrite (`hr_app_name`, updater area).
- **Maps**: `GLOSSARY.md` (concept → UI name, code name, old names), `COMPONENTS.md` (shared
  component per UI concept), `hr_tokens.rs` (fixed-meaning colours), rules in `FORK.md` ›
  Consistency rules.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/dialogs/hr_palette.rs` - the Search window, entries, ranking, favorites.
  - `crates/ui-egui/src/dialogs/hr_palette/fuzzy.rs` - fuzzy matcher (`Match`, `fuzzy`).
  - `crates/ui-egui/src/dialogs/hr_palette/names.rs` - row names, icons, key caps.
  - `crates/ui-egui/src/hr_search.rs` - extras, `INTERNAL`, `PLACES`, `hint`, `invoke`.
  - `crates/ui-egui/src/input/hr_search_tap.rs` - Ctrl+Space tap vs hold.
  - `crates/ui-egui/src/hr_labels.rs` - the label table.
  - `crates/ui-egui/src/hr_tokens.rs` - fixed-meaning colours (shared map; used by animation and
    Layers panel areas).
  - `crates/engine/src/cmd/hr_registry.rs` - the fork's one command list (every area adds here).
  - `GLOSSARY.md`, `COMPONENTS.md` (repo root).
- **Hook points in upstream files** (`git grep -n "fork(search-names"`):
  - `crates/ui-egui/src/lib.rs` - `mod hr_labels`, `mod hr_search`, `mod hr_tokens`.
  - `crates/ui-egui/src/dialogs.rs` - `pub mod hr_palette`.
  - `crates/ui-egui/src/dialogs/palette.rs` - header note; `show` hands over; pointer anchor.
  - `crates/ui-egui/src/input.rs` - `mod hr_search_tap`.
  - `crates/ui-egui/src/input/shortcuts.rs` - `hr_search_tap::tick`, `hr_palette::claim_keys`.
  - `crates/ui-egui/src/input/shortcut_dispatch.rs` - Search left out of normal dispatch on its key.
  - `crates/ui-egui/src/i18n.rs` - `tr`, `tr_ctx`, `tr_id` check `hr_labels` first (English).
  - `crates/ui-egui/src/menu_catalog.rs` - Edit › Search… default `Cmd+Space`.
  - `crates/ui-egui/src/menus/invoke.rs` - `hr_search::invoke` arm.
  - `crates/ui-egui/src/menus/state.rs` - mode commands enabled and ticked.
  - `crates/ui-egui/src/panels.rs` - `layer_row` visible (adjustment icons for Search rows).
  - `crates/ui-egui/src/dialogs/hr_palette.rs` (`fork(live-effects, search-names)`) and
    `menus.rs`, `menus/items.rs` (`fork(live-effects)`) - `top_title` / `menu_segment` from
    `hr_labels`.
  - `crates/engine/src/shell_commands.rs` - `edit.search` default key; the three mode commands.
  - `crates/engine/src/cmd.rs` - `mod hr_registry`; one `v.extend(hr_registry::specs())`.
  - `crates/engine/src/prefs/customize.rs` - Search sharing Zoom In's key is not a conflict.
  - Also used: `panels/hr_vector_fx_list.rs` (vector effects list, ids only; vector-effects area),
    `panels/hr_anim.rs` (`Mode::from_command`, `export_video`; animation area).
- **Data and settings**: `Preferences::dialogs["hr.search"]` (`favorites`, `picked`; an old
  `recent` list is left unread); user key for
  `edit.search` in `Preferences::shortcuts`. egui temp ids: `palette-query`,
  `palette-sel`, `hr-palette-was-open`, `hr-search-keys`. No document or
  `.pcraft` fields.
- **Shared maps**: `hr_labels.rs` itself; `GLOSSARY.md` row "Search (Ctrl+Space)"; `COMPONENTS.md`
  rows "Display names and search aliases", "Command search", "What Search lists beyond the menus".

## Depends on / used by

- Needs: upstream's menus (`menu_items`, `is_live`, `is_enabled`), `menus::invoke`,
  `tool_memory::select`, `tool_shortcuts`, `shortcuts::effective_shortcut`, `icons`.
- Used by every area: each fork command is found through `hr_registry`; each rename goes through
  `hr_labels`. [live-effects.md](live-effects.md) (Effects names, `top_menu`),
  [masks.md](masks.md) (Layer Mask names), [vector-layers.md](vector-layers.md) (Shape → Vector),
  animation (mode commands), [layers-panel.md](layers-panel.md) (`hr_tokens` kind colours).
- Removing the label table breaks every renamed name (Vector, Effects, Layer Mask) at once.

## Removing it entirely

1. Search window only: set `hr_palette::ENABLED = false` (upstream's palette returns), or delete
   `dialogs/hr_palette*` and the hook lines in `dialogs.rs`, `palette.rs`, `input/shortcuts.rs`.
   Saved `hr.search` prefs are then ignored (harmless).
2. Ctrl+Space: delete `input/hr_search_tap.rs`, its lines in `input.rs`, `shortcuts.rs`,
   `shortcut_dispatch.rs`, `customize.rs`, `palette.rs`; put upstream's `Cmd+F` back in
   `menu_catalog.rs` and `shell_commands.rs` (Cycle Screen Mode then needs a new key).
3. Extras: delete `hr_search.rs` and its hooks in `lib.rs`, `menus/invoke.rs`, `menus/state.rs`,
   `hr_palette::entries`; the mode commands in `shell_commands.rs` go too (Keyboard Shortcuts
   loses them). Keep `hr_registry.rs` (every fork area registers there).
4. Names: deleting `hr_labels.rs` means reverting the `i18n.rs`, `menus.rs`, `menus/items.rs`,
   `palette.rs` hooks and every area's renamed names show upstream text again. Don't, unless
   the whole fork goes.
5. Check: `cargo check -p photocraft-ui-egui -p photocraft-engine`, `git grep "fork(search-names"`.

## Building on it

- New fork command: register its module in `hr_registry::specs`; give it a place in `PLACES`, or
  a row in `INTERNAL` with the reason; if it needs panel params, an arm in `hr_search::invoke`.
- New UI-only switch: a shell command (`SHELL_COMMANDS`), empty menu path if no menu place.
- Rename: a `FEATURES` row (`named`) for one command, `exact`/`WORDS` for texts; a row in
  `GLOSSARY.md`. Never change ids, menu catalogue text or settings keys.
- Aliases: add other apps' names to `FEATURES` (`aka`) in the same commit as the feature; tools by
  `tools.select.*` id. Test `every_feature_row_names_a_real_command` checks the ids.
- Search ranking or look: `score_entry`/`rows` in `hr_palette.rs`; matching in `fuzzy.rs`; don't
  touch upstream's `palette.rs` helpers.
- Tests that guard it: `hr_search.rs` (every listed fork command has a place; vector effects
  listed; `INTERNAL` rows real), `hr_labels.rs` (renames, real ids), `hr_palette` tests (ranking,
  marks, names, key caps).
- Update this file, `UPSTREAM.md`, `GLOSSARY.md`, `COMPONENTS.md` in the same commit.

## On upstream sync

- `palette.rs`: upstream keeps its own `show`; ours hands over. If upstream improves its palette,
  compare and keep ours (or switch `ENABLED` off). Our Recent doesn't use upstream's
  `note_recent` list.
- `hold_keys.rs` / temporary tools: re-check that a tap searches and a hold zooms. Ask Magnus
  only if upstream gives Ctrl+Space a new meaning.
- `cmd.rs`: keep the one `hr_registry` line if upstream registers commands nearby.
- New upstream strings that Magnus's names replace go in `hr_labels.rs`, nowhere else. If upstream
  extends `SEARCH_KEYWORDS`, Search picks it up by itself.
- Upstream renamed menu ids: saved favorites with old ids are skipped silently.

## Known weaknesses

- Search rebuilds every row (≈1000, with enabled state, hints and aliases) each frame it is
  open; fine today, but a cache per open/query would be cheaper.
- Sizes and font sizes in `hr_palette.rs` are local constants/literals, not shared metrics.
- Tool names can't be renamed through `FEATURES` `name` (only aliases); a tool label renames
  only through `exact`.
- Star tooltip says "Ctrl+D" also on a Mac (footer uses the platform key).
- Few aliases yet for tools and for many upstream commands; the standing rule only covers new
  work.
- `hr_vector_fx_list.rs` still carries a plain `fork:` header (vector-effects area to retag).

## History

- 2026-12-04: Search on Ctrl+Space.
- 2026-12-05: Search redesigned with favorites (`hr_palette.rs`).
- 2026-12-07: one label table, glossary, component map (`ad754d5`, `31288d4`).
- 2026-12-12: Recent = picks made in Search only (Magnus approved the review's option A).
- 2026-12-08: feature names and search aliases (`5681503`).
- 2026-12-09: every feature in Search (`9610e9a`).
- 2026-12-12: area review: tags, this doc; tool rows show the user's key and switch tools like the
  toolbar; tool aliases; scrim from the theme; `hr_palette.rs` split.
- 2026-12-12: Lock Others shows "Layers" as its place in Search.
- 2026-12-25: search finds Remove Background, Opacity, brush size, New Snapshot and many more
  (UPSTREAM.md › Fixes from the full app test).
- 2026-12-25: settings use proper names such as sRGB and Don't Enlarge, and every effect is called
  Effect (UPSTREAM.md › Fixes from the full app test).

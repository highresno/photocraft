# Toolbar and tool switching

Slug: `toolbar` · Code tag: `fork(toolbar)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Pixel / Vector switch.** A capsule in the title bar (left of the layout switcher; Animation is
  its third side, see the `animation` area). Vector swaps only the
  toolbar for a fixed vector set (selection, pen, pencil, type, shapes, Shape Builder, cutters,
  rotate/reflect/scale/shear, samplers, artboard, view tools); panels and layout stay. Each side
  remembers its last tool and its Pen/shape Path-or-Vector choice; the Pen and shapes draw paths
  in Pixel and vector shapes in Vector. Search: Pixel Mode / Vector Mode. (UPSTREAM.md › Pixel /
  Vector toolbar switch)
- **Toolbar.** One 40 pt column right under the title bar, colour chips at the very top, 32 pt
  slots with 18 pt glyphs, no Quick Mask / Screen Mode buttons, no header row, "…" (Edit Toolbar)
  at the end. A slot shows its group's standard icon, or the active tool's own icon while one of
  its tools is active; a click picks the group's last-used tool. (Slimmer toolbar, Toolbar colour
  chips on top, Toolbar up to the title bar, Toolbar shows each group's standard icon)
- **Even icons.** Every toolbar icon is scaled and centred so all read the same size. Icon sets:
  Hugeicons first, Tabler as fallback, upstream's Lucide last. (Even toolbar icons, Hugeicons,
  Tabler icons)
- **Edit › Toolbar** is a visual editor with Pixel and Vector tabs: a live preview, one card per
  flyout slot (check box, icon, name, key), applies at once, "Show All". The Vector tab's "More
  Tools" adds any Pixel tool to the Vector toolbar. (Toolbar editor with icons, Toolbar editor
  per mode)
- **Tool list.** Q opens every tool of both modes in one popover centred on the canvas: the
  Pixel toolbar's sections and groups plus a "Vector" section, icon + short name + key, groups
  split by thin lines into up to six balanced columns (no scrolling). Type to find (others fade),
  arrows + Enter, click; the active tool is marked. Hold Q, point, let go picks; a tap keeps it
  open. Esc, Q or a click outside closes it. Preferences › Tools › Show Toolbar (on). Quick Mask
  has no default key. (Tool list)
- **Tool letters.** One key set for every mode. A letter enters its group at the main (first
  toolbar) tool and steps through the group on repeat (Shift or not), only through tools the
  toolbar shows. With none shown (B in Vector mode) it picks the main tool and a passing slot at
  the end of the Vector toolbar shows it. V = Move only, A = Direct Selection only, Artboard and
  Path Selection have no key; the new vector tools have none yet (Magnus picks keys himself; map:
  project file `shortcuts/verktoy-snarveier-i-dag.md`). The slot a key lands on flashes.
  (A tool key always picks the main tool, Tool letters follow the toolbar)
- **Mouse 4 / 5.** Next / Previous Tool in Group (Keyboard Shortcuts › Tools); Mouse 4 is Next by
  default, and any command can take Mouse 4/5 with modifiers. (Cycle tools with mouse buttons)
- **Tool options in the title bar.** After the Help menu, up to the mode switch; scroll sideways
  when they don't fit; no help texts, no tool icon or Reset Tool menu at the start. Every control
  uses one set of metrics (26 pt tall, fields 60/80 wide, 8/5 pt gaps, 18 pt separators). The
  separate row comes back when the menu bar is hidden. (Tool options in the title bar, Options bar
  without tool icon, Options bar metrics)
- **Tool pointers.** A small rounded arrow (or a crosshair, Preferences › Cursors › Crosshair
  Pointer with Tool Icon) with the tool's icon in a white box beside it that fades while a button
  is held. Tools with their own pointer keep it. (Tool icon cursors)

## Why

- 2026-12-05: Photo should be vector-first like Affinity's personas; only the toolbar changes, no
  user regrouping ("dumt"). Pen/shapes follow the mode (19:19).
- 2026-12-05: mixed control sizes in the options bar looked untidy; icons of uneven size; wider
  room for the canvas (slimmer toolbar, options in the title bar, no hints, no tool icon).
- 2026-12-05: he could not tell which tool was active from the pointer (icon cursors, cursor lab).
- 2026-12-06: picked the colour-wheel pie (version B) as the standard way to pick tools; later the
  same day he wanted the edge toolbar back on by default with the wheel.
- 2026-12-17: scrapped the wheel and its colour hub for a list of ALL tools (both modes in one,
  no mode switch in it), dense, centred on the canvas, short names, no colours, hold-release
  kept (prototype https://claude.ai/artifact/KzAWh3dWpKyMXLEemhj5yq, grill).
- 2026-12-06 16:20 and 2026-12-09: one shortcut set for Pixel, Vector and Animation; a letter
  always means the same tool; he reviews all keys himself at the end. Don't change his keys.
- 2026-12-10: what the pointer has must be what the toolbar shows (B in Vector mode); no badge by
  the pointer.
- Must keep working: the toolbar, letters and Mouse 4/5 all read the same shown slots
  (`hr_vector_toolbar::visible`), so they never disagree.

## How it works

**The shown toolbar** is one function: `panels/hr_vector_toolbar.rs` `visible(app)` returns
sections of `(slot index, tools)`: Pixel = upstream's `TOOL_SECTIONS` minus `prefs.toolbar.hidden`;
Vector = `VECTOR_SECTIONS` minus `ToolOptions::hr_vector_hidden`, plus `extra_slots` (Pixel slots
holding `hr_vector_extra` tools, index 1000+), plus a passing slot (index 3000) for an active tool
the Vector toolbar leaves out. `visible_own` is the same without the passing slot. The toolbar
(`panels/toolbar.rs`), Next/Previous in Group
(`input/hr_tool_cycle.rs` `slot_of`) and the letters (`input/hr_tool_flash.rs` `shown_of`) all
read it. Which tool a slot picks is `toolbar::slot_tool` (active, else last used from
`group_tools`, else first).

**Switching mode**: `hr_vector_toolbar::set_mode` stores the side's tool (`hr_pixel_tool` /
`hr_vector_tool`) and Path/Vector choice (`hr_pixel_modes` / `hr_vector_modes`), flips
`hr_vector_toolbar`, applies `follow_mode`, and selects the remembered tool. The commands
`view.hrPixelMode` / `view.hrVectorMode` and the capsule (`hr_anim::switch`, `hr_anim::set_mode`)
call it. `tool_memory.rs` applies `follow_mode` at start.

**Letters**: `input/shortcuts.rs` `select_tool_by_key` builds the letter's group from `Tool::key`
(`state/tool.rs`), sorts by `toolbar::toolbar_position`, filters through `shown_of`, steps, and
switches through `tool_memory::switch` (the same path `tool_memory::select` uses for the toolbar,
tool list and Mouse 4/5, minus clearing the held-key spring and pen marker), and calls
`hr_tool_flash::note`; `hr_tool_flash::paint` draws the 0.6 s flash on the toolbar slot.

**Mouse buttons**: `hr_tool_cycle.rs` owns the `tool.nextInGroup` / `tool.previousInGroup`
commands (shell commands in the engine), the `Mouse4`/`Mouse5` names, their default (`DEFAULTS`),
`dispatch_buttons` (called from `shortcuts::handle_keys`) and the recording in Keyboard Shortcuts.

**Tool list**: command `tools.hrToolList` (key Q, `shell_commands.rs`) calls `hr_tool_list::invoke`
(from `menus/invoke.rs`); `hr_tool_list::show` runs every frame from `app/frame.rs`. Its tools
come from `hr_vector_toolbar::every_tool` (Pixel `TOOL_SECTIONS` with `PIXEL_SECTION_NAMES`,
which Edit › Toolbar shares, plus the Vector-only slots of `VECTOR_SECTIONS`); `layout` splits
the groups into balanced columns; it draws an
Area over the window, and closes on key up (pick), Esc, click outside or a second press.

**Options bar**: `panels/options_bar.rs` `contents` draws a tool's options; `in_title_bar` puts
them in the title bar (`panels/title_bar.rs`, `app/frame.rs` `options_in_title`). `widgets/bar.rs`
holds the metrics; `bar::begin` marks the bar's layer, and the shared widgets (`fields`,
`buttons`, `dropdown`, `panel::vline`, `icons::button_with_icon_size_tip`) snap their size while
`bar::active(ui)`.

**Icons and pointers**: `icons.rs` maps names through `icon_huge.rs` then `icon_tabler.rs`
(generated by `scripts/fork/hugeicons.py`, `tabler_icons.py`); `icon_optical.rs` (generated by
`scripts/fork/icon_optical.py`) scales/centres toolbar glyphs (`icons::toolbar_icons`,
`toolbar_source`, `paint_tool`, `tool_button_tip`). `canvas/tool_cursor/hr_icon.rs` builds the
arrow bitmap and the fading icon box; `has_box` lists the tools that get it; `canvas.rs`
`hr_tool_icon` and `canvas/cursors.rs` `pen_cursor` call it.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/panels/hr_vector_toolbar.rs` - Vector set, shown slots, mode switching,
    `follow_mode`, `cap_centred_y` (text helper also used by `hr_anim` and the layout switcher).
  - `crates/ui-egui/src/tools/hr_tool_list.rs` - the tool list (Q).
  - `crates/ui-egui/src/input/hr_tool_cycle.rs` - Next/Previous in Group, mouse buttons.
  - `crates/ui-egui/src/input/hr_tool_flash.rs` - slot flash, `shown_of`.
  - `crates/ui-egui/src/prefs/prefs_ui/toolbar_editor.rs` - Edit › Toolbar editor.
  - `crates/ui-egui/src/widgets/bar.rs` - options bar metrics.
  - `crates/ui-egui/src/icon_optical.rs` + `scripts/fork/icon_optical.py` - even toolbar icons.
  - `crates/ui-egui/src/icon_huge.rs`, `assets/icons/hugeicons/`, `scripts/fork/hugeicons.py`;
    `crates/ui-egui/src/icon_tabler.rs`, `assets/icons/tabler/`, `scripts/fork/tabler_icons.py` -
    icon sets (rows in `ATTRIBUTION.md`).
  - `crates/ui-egui/src/canvas/tool_cursor/hr_icon.rs` - tool pointers.
  - `crates/ui-egui/src/input/tool_key_default_tests.rs` - letter tests.
- **Hook points in upstream files** (`git grep -n "fork(toolbar"`):
  - `panels/toolbar.rs` - widths, glyph and chip sizes, sections from `hr_vector_toolbar::visible`,
    one column, chips on top, no bottom buttons, slot icon, flash, `slot_tool` pub(crate).
  - `panels/options_bar.rs` - `contents` split, `bar::begin`, `opt_label` gap, `hint` empty,
    no tool icon, `in_title_bar`.
  - `panels/title_bar.rs` - no title, options in the title bar, mode switch placement.
  - `app/frame.rs` - crosshair pref, toolbar shown only with Show Toolbar, toolbar before options
    bar, options in the title bar, tool list drawn.
  - `input/shortcuts.rs` - Mouse names in `pretty`/`default_shortcut`, `dispatch_buttons`,
    `select_tool_by_key`. `input.rs` - modules.
  - `state/tool.rs` - `Tool::key` (Artboard, Path Selection, vector tools without keys).
  - `state/tool_options.rs` - the `hr_*` fields below. `tool_memory.rs` - `follow_mode` at start,
    `switch` (the shared tool-switch step letters use).
  - `menus/invoke.rs`, `menus/state.rs` - cycle commands, tool list command, Window › Tools.
  - `prefs/prefs_ui.rs`, `prefs_ui/dialogs.rs` (editor, 980 width), `prefs_ui/shortcuts.rs`
    (cycle commands under Tools, mouse capture), `prefs_ui/fields.rs` (crosshair label).
  - `icons.rs` - icon set lookup, toolbar icon helpers, options-bar icon size. `lib.rs`,
    `panels.rs`, `tools.rs` - modules.
  - `widgets.rs`, `widgets/fields.rs`, `buttons.rs`, `dropdown.rs`, `panel.rs` - bar metrics.
  - `canvas.rs`, `canvas/cursors.rs`, `canvas/tool_cursor.rs`, `tool_cursor/pen.rs`,
    `tool_cursor/tests.rs` - icon pointers, Hugeicons pen nibs.
  - Hint removals: `tools/analysis_ui.rs`, `slice_ui.rs`, `vector_ui/options.rs`; `opt_label` in
    `tools/eraser_ui.rs`, `shape_options.rs`.
  - `menu_catalog.rs`, engine `cmd/channel_cmds.rs` - Quick Mask without Q.
  - Engine `shell_commands.rs` - `tool.nextInGroup`, `tool.previousInGroup`, `tools.hrToolList`.
  - Engine `prefs.rs` - `Tools::show_toolbar`, `Cursors::crosshair_tool_pointer`.
- **Data and settings**:
  - Preferences: `tools.showEdgeToolbar` (true; the old `showToolbar` key is ignored on purpose),
    `cursors.crosshairToolPointer` (false), `toolbar.hidden` (Pixel),
    `shortcuts["tool.nextInGroup"]` etc. (default `Mouse4` from `hr_tool_cycle::DEFAULTS`),
    `shortcuts["tools.hrToolList"]` (default Q).
  - Remembered tool options (`ToolOptions`, serde default): `hr_vector_toolbar`, `hr_pixel_tool`,
    `hr_vector_tool`, `hr_pixel_modes`, `hr_vector_modes`, `hr_vector_hidden`, `hr_vector_extra`.
  - No document or `.pcraft` fields.
- **Shared maps**: `hr_labels.rs` FEATURES rows for `tools.hrToolList`, `tool.nextInGroup`,
  `tool.previousInGroup`, `edit.toolbar`, `window.toggle.toolbar`, `view.hrPixelMode`,
  `view.hrVectorMode`; `GLOSSARY.md` rows "Pixel / Vector (switch)", "Tool list";
  `COMPONENTS.md` (options bar metrics).

## Depends on / used by

- Needs: [animation](animation.md) for the capsule (`hr_anim::switch`, third mode; the easing
  panel replaces the toolbar in Animation mode); [vector-panels](vector-panels.md) for the
  Fill/Stroke chips the toolbar shows; [vector-tools](vector-tools.md) and
  [colour](colour.md) for the tools in `VECTOR_SECTIONS` and the pickers.
- Used by: [panels](panels.md) (Focus mode hides the toolbar, keeps the tool list),
  [search-names](search-names.md) (mode commands), every tool's options (bar metrics).
- Removing this area breaks: the mode commands and `hr_anim::switch` (they call `set_mode`), the
  vector tools' place in the toolbar, `cap_centred_y` users.

## Removing it entirely

1. Delete the own files above (keep the icon SVG folders only if another area still uses them).
2. Revert every `fork(toolbar)` hook to upstream (`git grep -n "fork(toolbar"`), including the
   widths and the bottom Quick Mask / Screen Mode block in `toolbar.rs`, the tool icon block in
   `options_bar.rs`, the title text in `title_bar.rs`, Quick Mask's Q, `Tool::key` letters.
3. Move `cap_centred_y` into `hr_anim.rs` (or drop the Animation switch too).
4. Drop the `ToolOptions` `hr_*` fields above (serde ignores unknown keys, so old settings load)
   and the three preference fields.
5. Remove the FEATURES rows and the glossary rows. `cargo check -p photocraft-ui-egui -p
   photocraft-engine`; `git grep "fork(toolbar"` returns nothing.

## Building on it

- A new tool: add it to `TOOL_SECTIONS` and/or `VECTOR_SECTIONS` (never a third list), give it
  an icon (rerun `icon_optical.py`, the `every_toolbar_icon_is_corrected_and_resolves` test
  fails until then), decide `has_box` in `hr_icon.rs`, and leave its key `'\0'` unless Magnus
  names one. Add other apps' names in `hr_labels.rs`.
- Anything that needs "the tools shown now" reads `hr_vector_toolbar::visible` (or `visible_own`);
  which tool a slot means is `toolbar::slot_tool`. Don't copy either.
- New options-bar controls use the shared widgets so `widgets::bar` sizes them; a control that
  draws itself reads `bar::CONTROL_H` etc.
- Keys: one set for every mode; no mode-specific keys (Magnus 2026-12-06, 2026-12-09).
- Update this file, the UPSTREAM.md entry, GLOSSARY/COMPONENTS and `hr_labels.rs` in the same
  commit. Tests: `hr_vector_toolbar` tests, `hr_tool_cycle` tests, `tool_key_default_tests.rs`,
  `prefs_ui/shortcut_capture_tests.rs`, `icon_optical` tests.

## On upstream sync

- `TOOL_SECTIONS` changes: `PIXEL_SECTION_NAMES`, the cycle order and the tool list follow;
  new vector tools may belong in `VECTOR_SECTIONS`; new icons need `icon_optical.py`.
- Keep our `select_tool_by_key` (upstream's uses group memory and the Shift preference) with
  its `shown_of` filter and flash.
- Upstream edits to the options bar's inner block go into `contents`; drop changes to its tool
  icon block and the toolbar's bottom buttons. Keep the `bar::active` checks in the widgets.
- Upstream tests that expect Q = Quick Mask, the toolbar's old sizes, its bottom buttons, the
  options bar row or its tool icon fail here by design.
- If upstream adds mouse-button shortcuts, drop ours and keep Mouse4 = Next Tool in Group.

## Known weaknesses

- `cap_centred_y` is a text helper living in `hr_vector_toolbar.rs` but used by other areas.
- `hr_tool_list.rs` uses literal row sizes (22 pt rows, 11 pt headings, 10.5 pt key caps) like Edit › Toolbar's cards.
- Letters set `app.ui.tool` directly; Next/Previous and the tool list go through
  `tool_memory::select`. Works today, but two paths to pick a tool.
- Unit tests always see the toolbar (`show_toolbar` is true under `cfg!(test)`).
- Nothing here has been tried in the app by an agent (project rule: Magnus tests).

## History

- 2026-12-04..10: built (see UPSTREAM.md entries named above).
- 2026-12-12: area review: tags, this file, wheel names the tool a release picks and shows the
  active tool's icon (shared `slot_tool`), search aliases (`ce9fe00`, `c439df0`, `b7340e8`).
- 2026-12-12: invisible cleanup: letters switch tools through `tool_memory::switch` like the
  toolbar, wheel and mouse buttons (leaving the Frame tool by letter now also ends its drag).
- 2026-12-12: Preferences › Tools hides "Use Shift Key for Tool Switch" (it does nothing since
  letters enter their group and cycle, 2026-12-09); the stored value stays.
- 2026-12-25: the Slice, Count and Measurement tools are gone (UPSTREAM.md › Fixes from the full
  app test).

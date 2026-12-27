# Panels and layouts

Slug: `panels` · Code tag: `fork(panels)` · Last reviewed: 2026-12-12

## What Magnus sees

- **Dockable panels, no icon rail.** Panels open from the Window menu and dock like Photoshop's:
  drag a tab to stack, regroup or float it. Default dock: Color, Properties, Layers on the right.
  Properties docks in the column (upstream floated it as a card over the canvas). The arrangement
  is remembered between launches (Remember Workspace Changes). A column collapsed to icons shows
  each panel's own icon with its name on hover. UPSTREAM.md › Dockable panels, no icon rail.
- **Icon flyouts.** A panel that flies out of an icon column fills the dock's height, opens at the
  width last given to that panel, and its icon gets the accent tile. UPSTREAM.md › Icon panel
  flyouts.
- **Window menu opens every panel**, the fork's own included (Align, Pathfinder, Stroke, Image
  Trace, Artboards). UPSTREAM.md › Window menu opens fork panels.
- **Layouts.** Tabs at the far end of the title bar: **Default** (upstream's Essentials preset) and
  Magnus's saved layouts, one click each. Drag to reorder, double-click to rename in place,
  right-click for Save Changes to "name", Revert to Saved (or Reset to Default), Save as New Layout…,
  Rename…, Delete…. A layout keeps panels moved but not saved while another is used. Those that don't
  fit go into a » menu. Window › Layouts (upstream's
  Workspace submenu, renamed 2026-12-12) has the same:
  Default, his layouts, Reset to Default, Save as New Layout…, Rename Layout…, Delete Layout…,
  Lock Layout. Upstream's other presets are hidden. Deleting the current layout goes back to
  Default. UPSTREAM.md › Layouts: one Default plus my own, › Layout tabs.
- **Focus Mode (Tab).** The toolbar, the dock and the title bar slide out to their own sides; the
  canvas grows with them. The layout's chosen panels float as windows (default Layers right,
  Properties left), movable by their slim header and resizable; place and size are kept per
  layout. Ctrl-click a panel in the Window menu to add it to or remove it from this layout's Focus
  Mode (a dot marks it; the menu stays open). Closing a window removes it. Hovering the top edge
  brings the title bar back (a small pill marks it). Tools come from the Q tool list unless Window ›
  Tools is chosen. Preferences › Interface › Focus Mode Window Background Opacity (40–100 %)
  fades the windows' and the task bar's background. In Full Screen Mode Tab still shows the
  chrome as upstream. Search finds it as Zen Mode, Hide UI, Distraction Free…. UPSTREAM.md › Focus
  mode.

## Why

- 2026-12-04: the rail switched one panel at a time and felt tiring and unreliable; Magnus wants
  to pick panels from Window and place them himself, and one Default plus his own layouts instead
  of presets he never chose.
- 2026-12-05: flyouts should use the whole height, keep the width he gave each one and show which
  icon is open; the plain layout dropdown was unloved, the search button redundant.
- 2026-12-06: one key between "everything" and "just the image plus a few floating panels", per
  layout profile, each part sliding to its own side. Same day: the edge toolbar and the Q wheel
  both on by default.
- Must keep working: the default dock, panels docking anywhere, the per-layout Focus windows,
  and Tab = Focus Mode.

## How it works

- **Docking** is upstream's craft-ui `DockArea` driven by `panels/panel_docking.rs` (registry
  `PANELS`: id, label, native group). Our hooks there: `HR_FLOAT_PROPERTIES = false` (Properties
  docks), the flyout copy of the layout (`in_iconic_column`, `hr_flyout_layout`, widths saved from
  `Action::ResizeFlyoutWidth` into `Panels::hr_flyout_widths`, `request_discard` when the flyout
  switched), `PanelContent::icon` (each panel's icon) and `paint_icon` (accent tile),
  `hr_panel_body`/`hr_panel_title` (a panel's body and name outside the dock).
- **Rail off and default dock**: `prefs_ui/startup.rs` sets `panels.rail = false` at every start;
  `dock.rs` writes `"hrDock": 1` into the remembered `panelLayout` (`snapshot`) and `restore`
  resets a layout without it once to `hr_default_dock`.
- **Layouts** are upstream's saved workspaces (`Preferences::workspaces`, name → JSON of
  `panels`, `dockTabs`, `dock`, `docking`, …). `menus/workspace_ui.rs` holds the fork part:
  `HR_LAYOUTS` (off = upstream's switcher back), the Default name (`HR_DEFAULT_KEY` =
  "Essentials", shown "Default"), `hr_rename`
  (`window.workspace.renameWorkspace`), `hr_update_layout` (Save Changes), `hr_known_workspace`
  (an upstream preset name reads as Default). `menus/hr_layouts.rs` holds
  the tab order (`Panels::hr_layout_order`), switching and the unsaved panels of the layouts not
  shown (`Panels::hr_layout_live`); `panels/hr_layout_tabs.rs` draws the tabs. Window › Workspace: `menus/items.rs`
  `hr_workspace_items` hides the presets and inserts Rename Layout…; every shown name is a row in
  `hr_labels.rs` FEATURES.
- **Focus Mode** is `panels/hr_focus_mode.rs`. `Panels::hr_focus` (not saved) is on/off;
  `Panels::hr_focus_windows` maps layout name → `Vec<FocusWindow { id, rect }>`. `progress`
  animates 0→1 and leaves the Window-menu marks and opacity in egui temp data; `show` draws the
  slide (toolbar and dock in moved children, spacer panels, the canvas, the title bar over it)
  and then `floating_windows` (egui `Window`s, header-only dragging, sizes stored back). A layout
  switch keeps the live `hr_focus`, `hr_focus_windows` and `hr_flyout_widths` (`Live::take` /
  `put_back` in `apply_custom`; `Live::strip` keeps them out of saved layouts); rename moves a
  layout's windows (`rename_profile`), delete drops them (`forget_profile`), Save as New copies
  them (`copy_profile`).
- **Command** `window.hrFocusMode` (engine `shell_commands.rs`, key Tab; upstream's
  `window.togglePanels` lost its key). Run in `menus/invoke.rs`; always enabled; checked =
  `hr_focus`.

## Files

- **Own files** (delete on removal):
  - `crates/ui-egui/src/panels/hr_focus_mode.rs` - Focus Mode.
  - `crates/ui-egui/src/panels/hr_layout_tabs.rs` - the layout tabs: look, drag, rename, menu.
  - `crates/ui-egui/src/menus/hr_layouts.rs` - tab order, switching, unsaved panels, tab actions.
- **Hook points in upstream files** (`git grep -n "fork(panels)"`, plus `fork(shell, panels)`):
  - `crates/engine/src/shell_commands.rs` - `window.hrFocusMode` (Tab); Tab taken from
    `window.togglePanels`.
  - `crates/engine/src/prefs.rs` - `InterfacePrefs::focus_window_opacity` (+ default 100);
    `prefs/validate.rs` - its 40–100 range.
  - `crates/ui-egui/src/prefs/prefs_ui/fields.rs` - its Preferences label;
    `prefs/prefs_ui/startup.rs` - `panels.rail = false`.
  - `crates/ui-egui/src/state.rs` - `Panels::hr_flyout_widths`, `hr_focus`, `hr_focus_windows`.
  - `crates/ui-egui/src/dock.rs` - `HR_DOCK_KEY`/`HR_DOCK_VERSION`, marker in `snapshot`, reset
    in `restore`, `hr_default_dock`, `hr_known_workspace` call.
  - `crates/ui-egui/src/panels/panel_docking.rs` - `HR_FLOAT_PROPERTIES`, flyout layout and
    width, flyout discard, `in_iconic_column`, `hr_flyout_layout`, `hr_panel_body`,
    `hr_panel_title`, `icon`, `paint_icon`, `hr_window_menu_tests`.
  - `crates/ui-egui/src/panels.rs` - `mod hr_focus_mode`, `mod hr_layout_tabs`.
  - `crates/ui-egui/src/panels/title_bar.rs` - the layout tabs at the far end (order line
    tagged `fork(shell, panels)`; the tabs call sits in the `HR_LAYOUTS` branch).
  - `crates/ui-egui/src/app/frame.rs` - Focus Mode `progress` and the title-bar guard; the
    `focus_layout` branch that hands the content area to `hr_focus_mode::show` (the later
    `!focus_layout` guards on the timeline, toolbar, options bar and dock belong to it).
  - `crates/ui-egui/src/menus/workspace_ui.rs` - Rename Layout…, Default name check, delete goes
    to Default, layout dialog titles, `HR_LAYOUTS`, `panels_value`, `apply_value`, `hr_rename`, `hr_update_layout`,
    `Live` in `apply_custom` and `new_workspace`, Focus profile rename/delete/copy.
  - `crates/ui-egui/src/menus/items.rs` - every docked panel's Window item is live;
    `hr_workspace_items`.
  - `crates/ui-egui/src/menus/state.rs` - Focus Mode enabled/checked; `window.panel.<any
    registered panel>` enabled.
  - `crates/ui-egui/src/menus/invoke.rs` - Reset to Default goes to Default; Focus Mode toggle
    (Full Screen Mode keeps upstream's Tab).
  - `crates/ui-egui/src/menus/bar.rs` - Window menu stays open on Ctrl-click; Ctrl-click picks a
    Focus panel. `menus/render.rs` - the Focus dot and keeping the menu open.
  - `crates/ui-egui/src/widgets/task_bar.rs` - task bar background faded in Focus Mode.
  - `crates/ui-egui/src/canvas/tabs_tests.rs` - plain Tab enters Focus Mode.
- **Data and settings**: `prefs.panelLayout` (remembered layout, with `"hrDock": 1` and `panels`
  incl. `hr_flyout_widths`, `hr_focus_windows`); `Preferences::workspaces` (saved layouts; since
  2026-12-12 without `hr_focus_windows`/`hr_flyout_widths`); `interface.focusWindowOpacity`.
  `hr_focus` is never saved. No document data.
- **Shared maps**: `hr_labels.rs` FEATURES rows for `window.workspace.*` and `window.hrFocusMode`;
  `GLOSSARY.md` rows Focus Mode, Layouts, Default (layout), layout actions.

## Depends on / used by

- Needs craft-ui docking (`Layout`, `Node`, `DockArea`, `flyout`), the Window menu, upstream's
  workspaces, the toolbar (`toolbar` area: Q tool list, `show_toolbar`) 
  and `widgets/tab_strip.rs`.
- Used by: `menus-prompts` (task bar opacity), `toolbar` (Focus hides the toolbar unless Tools is
  chosen, `hr_tool_list.rs` reads `hr_focus`), `animation` (`hr_anim` uses the switcher's height
  `H`; timeline hidden in Focus), `vector-panels`/`image-trace`/`artboards` (their panels in
  `PANELS` rely on the Window-menu rule and get icons here).
- Removing this area breaks: nothing else's code except those reads of `hr_focus`,
  `hr_focus_mode::bar_fill`.

## Removing it entirely

1. Delete `panels/hr_focus_mode.rs` and `panels/hr_layout_tabs.rs`, `menus/hr_layouts.rs` and their `mod` lines.
2. Revert every `fork(panels)` hook line to upstream (`git grep -n "fork(panels"`); in
   `title_bar.rs` restore the search button and the upstream workspace dropdown (or set
   `HR_LAYOUTS = false` first and drop the branch). In `frame.rs` drop the `focus` /
   `focus_layout` branches and guards.
3. Replace the reads elsewhere: `hr_tool_list.rs` (`hr_focus`), `hr_anim.rs` (`H` → the options
   bar's `CONTROL_H`), `task_bar.rs` (`bar_fill`).
4. Remove the FEATURES rows for `window.workspace.*`/`window.hrFocusMode` and the GLOSSARY rows.
5. Prefs: `focusWindowOpacity` can go (unknown keys are ignored). Saved layouts and
   `panelLayout` keep loading (extra `hrDock`/`hr_*` keys are ignored by serde).
6. `cargo check -p photocraft-engine -p photocraft-ui-egui`; `git grep "fork(panels"` is empty.

## Building on it

- A new dockable panel: one row in `PANELS` (`panel_docking.rs`), its body in `body`, an icon arm
  in `PanelContent::icon`; Window, Focus Mode and the layout pictures then work by themselves
  (`hr_window_menu_tests` guards the Window item). Give it search aliases in FEATURES.
- Anything that must survive a layout switch but lives in `Panels` goes into
  `hr_focus_mode::Live` (and `strip`), or the switch resets it to the saved copy.
- New layout actions: a function in `hr_layouts.rs`, a row in `hr_layout_tabs::menu` and its `Act`; the name in FEATURES if it is also a Window item.
- Floating windows of Focus Mode reuse `hr_panel_body`; never copy a panel's drawing.
- Update this file, the `UPSTREAM.md` entry, GLOSSARY and FEATURES in the same commit.

## On upstream sync

- Keep the rail off and Properties docked whatever upstream does to the rail or Studio layout;
  bump `HR_DOCK_VERSION` only if every remembered layout must reset again.
- If upstream rewrites `is_enabled`/`is_live`, keep `window.panel.<registered panel>` live.
- craft-ui places the flyout (`render/iconic.rs`): adapt `hr_flyout_layout` if `group.height` or
  `flyout_width` change meaning; drop the discard if craft-ui switches the flyout before drawing.
- The layout pictures read craft-ui's `Layout`/`Node`: a new node kind needs an arm (`_` draws a
  plain panel).
- If upstream adds presets, hide them in `hr_workspace_items`; if `Preferences::workspaces`
  changes shape, migrate Magnus's layouts. Upstream tests expecting Tab for Show/Hide All Panels
  need our key. Keep the `frame.rs` guards.

## Known weaknesses

- Focus windows are stored by layout name in screen points; a smaller window or another monitor
  can put them in odd places (egui keeps them on screen, not where they were relative to the
  canvas).
- The floating windows have no docking: a panel can't be dragged from a Focus window back into
  the dock, and dock tabs can't be dragged into Focus Mode.
- `panel_docking.rs` is 1,860 lines (upstream's file); our part is small and stays there.
- Tab sizes (12 pt padding, 13 pt text) are constants in `hr_layout_tabs.rs`, not tokens; Focus window sizes in `default_rect` too.
- Panel labels in `PANELS` (e.g. Pathfinder for `mergeShapes`) are names in code, not
  FEATURES rows.
- No tests for Focus Mode windows or layout switches beyond the Tab and Window-menu tests;
  upstream's workspace tests are `#[ignore]`d (UPSTREAM.md › Tests).

## History

- 2026-12-04: dockable panels, no rail; Default + own layouts.
- 2026-12-05: Window menu opens fork panels; icon flyouts; title-bar layout switcher.
- 2026-12-06: Focus Mode (`265210e94`); flyout switch flash fixed.
- 2026-12-12: area review: layout switches keep Focus Mode and its windows; rename/delete/save-as
  carry them (`82bffc04f`); dead switcher code removed (`b1930e4ce`); Window › Workspace names
  in FEATURES (`30ea2ddc9`); hooks tagged `fork(panels)`.
- 2026-12-12: Window › Workspace shows as Window › Layouts (`hr_labels::submenu`).
- 2026-12-25: every panel in the Window menu opens right away (UPSTREAM.md › Fixes from the full
  app test).
- 2026-12-25: help texts and developer numbers are gone from panels and dialogs (UPSTREAM.md ›
  Fixes from the full app test).
- 2026-12-27: layout tabs instead of the switcher; unsaved panels kept per layout.

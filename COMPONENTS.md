# Shared components: use these, don't build a new one

Before building any UI, look here for the standard piece. Reuse it and add only what is truly
different (a flag or a parameter on the shared code), never a parallel copy. When you add a new
shared component, add a row here in the same commit. Paths are under `crates/ui-egui/src/`.

## Look (tokens and metrics)

| Concept | Use | Notes |
|---|---|---|
| Tools and commands removed from the UI | `hr_removed.rs` `tool`, `command`, `kept_tools` | a list of tools a person sees uses `kept_tools`, not `Tool::ALL` |
| Text of a message to a person (status, notice, error) | `hr_messages.rs` `plain`, `worth_saying` | one wording for a locked layer; drops file paths and engine words |
| Name of a settings or dialog field from its key (`dontEnlarge` → Don't Enlarge, `srgb` → sRGB) | `hr_field_names.rs` `field` | Preferences, form dialogs, effect dialogs; never print a key yourself |
| Colours, radii, fonts | `theme::Tokens::get(ctx)` (`t.text`, `t.text_dim`, `t.accent`…), `theme::medium(size)` | never `Color32::from_rgb` in a widget |
| Fixed-meaning colours (layer kinds) | `hr_tokens.rs` (`kind::VECTOR`…, `with_alpha`) | same in every theme; add new ones here, never literals |
| Layer kind names and colour lookup (PIX/VEC/TXT/ADJ/SMO/FIL) | `panels/hr_layers_finder.rs` `kind_of`, `kind_color` | every place that colours a layer kind |
| Options bar sizes | `widgets/bar.rs` (26pt controls, gaps) | the shared widgets read it while the bar draws |
| Panel icon buttons and small hints (fork panels) | `panels/hr_vector_panels.rs` `icon_button`, `hint` | Stroke, Align, Pathfinder panels |
| Icons | `icons::button`, `icons::button_with_icon_size`, `icons::paint`, `icons::tool_icon` | names map once in `icons.rs` / `icon_huge.rs` |
| Display names and search aliases | `hr_labels.rs` `FEATURES` (by command id), `exact`/`WORDS` for texts (see `GLOSSARY.md`) | never hard-code a renamed label; other apps' names go in `aliases` |
| A list of features (vector effects) | `panels/hr_vector_fx_list.rs` `VECTOR_EFFECTS` | ids, icons and groups only, never names |
| Auto Tone / Auto Contrast / Auto Color | `dialogs/adjust_editors/hr_auto.rs` `menu` (engine `cmd::hr_auto_tone`, one implementation) | Levels and Curves editors; never a second auto-levels |
| Vector effect settings rows (choice row, number row with double-click reset, dim hint) | `panels/hr_vector_fx_ui.rs` `pick_row`, `number_row`, `hint`; field tables in `hr_vector_fx_more_ui.rs` | every vector effect page; numbers always reset to their default on double-click |
| Composition guide geometry (thirds, golden, spiral, triangle, diagonals, centre) | `tools/crop_overlay.rs` `CropOverlay`, `guides` (unit-square polylines) | Crop tool and Grid overlays (`canvas/hr_overlays.rs`); a new guide is a variant there |
| Guides of an effect on the image (Symmetry axis, Lattice Warp grid) | colour `hr_tokens::EFFECT_GUIDE` | `hr_vector_fx_ui::draw`, `hr_vector_fx_more_ui` |

## Controls

| Concept | Use | Notes |
|---|---|---|
| Number field (math allowed) | `widgets/fields.rs`; plain `DragValue` needs `.custom_parser(crate::widgets::parse_num)` | `widgets/numeric_expression.rs` |
| Length of the drawing (size, position, radius, stroke width), and its readout | `widgets/hr_length.rs` `length_field`, `length_field_named`, `length_text` | kept in px, shown in the file's px/mm; never a `value_field` with "px" for these. Brush sizes, feather and effects stay px |
| Slider / slider row | `widgets/slider.rs` `slider`, `slider_row`, `slider_line`, `form_slider_line` (label on the left edge, for our forms) | |
| 1–10 Darker/Lighter preference slider (5 = default look) | `prefs/prefs_ui/appearance.rs` `level_row` | UI Brightness, Layer Stripes |
| Dropdown | `widgets/dropdown.rs` `dropdown*` | keyboard type-ahead built in |
| Toggle, primary button | `widgets/buttons.rs` | |
| Box of a header control (Layers header: type menu, view, All Artboards, fold) | `panels/hr_layers_finder.rs` `field_box`; size/gap `layers::HR_GRID_BTN`, `HR_GRID_GAP` | looks like the search field beside it |
| Angle | `widgets/angle_dial.rs` | |
| Swap Fill and Stroke button (options bar, Properties) | `hr_shape_paint::swap_button` + `swap_if` | one button, one action, wherever Fill and Stroke chips sit |
| Stroke width Profile menu | `panels/hr_width_profiles.rs` `menu` | Stroke panel and the Width tool's options; presets and saved profiles in one list |
| Edit every selected shape | `hr_shape_paint::edit_all` (paint fields follow the edited shape) and `edit_each` (each shape its own `shape.edit` fields, one History step) | options bar, Properties, Fill/Stroke chips, Stroke panel; never loop `shape.edit` yourself |
| Row of guide colour boxes (presets + Custom…) | `dialogs/new_guide_ui.rs` `color_swatch_row`, `SwatchPick` | New Guide, Edit Selected Guides, New Guide Layout, New Bleed Guide |
| Swatch tile (colour square, ring, accessible name) | `widgets/hr_swatch_cell.rs` `cell`, `radius`, `tip`, `add_tile`; edge `hr_tokens::swatch::edge` | Swatches panel grid and folder strips, colour picker swatch row |
| Colour picker face, live (no dialog) | `dialogs/color_picker_ui/hr_live.rs` `live` / `tool_colours` (face = `hr_popover::face`) | Color panel, box beside the brush picker, shape Fill/Stroke Solid Color tab. Never draw another colour picker. |
| Colour well → picker | `widgets/color.rs` → `dialogs/color_picker_ui/hr_popover.rs` | ONE picker look everywhere |
| Colour box look (fill, light inner + dark outer line, checker only when see-through) | `widgets/color.rs` `paint_well`, `paint_well_frame`, `well_radius` | every colour well and the toolbar chips; never draw a colour box yourself |
| Color Picker for a colour with no well (double-click a gradient stop) | `widgets::picker_for` | Gradient Map stops |
| Choice of 2–3 (segmented buttons) | `widgets/hr_segmented.rs` `segmented`, `segmented_row`, `segmented_sized` (lower rows) | on/off = checkbox, 4+ = dropdown (Magnus 2026-12-19); every effect's settings |
| Gradient in a rounded chip or circle | `widgets::gradient_rounded` | clips to the chip's corners; with `widgets::checker_rounded` under it for transparency |
| Hex text of a colour | `color_picker_ui::hex` | |
| Text field right-click menu | `widgets/text_field_menu.rs` | automatic |
| Section label, hairline, panel footer, pill tab | `widgets/panel.rs` | |
| Folding group of settings, optional on/off box in its header | `widgets/hr_section.rs` `toggle_section`; `section_header` + `section_open` for a flat list of rows | Lens Flare's groups, Lens Blur's groups; use for any effect's groups |
| Number with a log slider from 0 (wide pixel ranges) | `widgets/hr_log_row.rs` `log_row` | Blur's strength on the pins (0–1000 px) |
| Download of an AI model (button with size, progress, Retry) | `hr_genfill_ui.rs` `model_download`; the download itself `photocraft_ml` `packs.rs` `Pack` | Generative Fill, AI Upscale |
| Tabs that fit any width | `widgets/tab_strip.rs` (`fit`, `overflow_button`) | panel tabs, layout tabs |
| Tabs you drag to reorder and rename in place | `panels/hr_layout_tabs.rs` | the title bar's layouts |
| Pixel / Vector switch (title bar) | `panels/hr_mode_switch.rs` `switch`, `widths`, `sides`, `paint` | one look in both places; modes in its `Mode` |

## Menus, prompts, popovers

| Concept | Use | Notes |
|---|---|---|
| Menu that opens on press (panel buttons) | `widgets/press_menu.rs` | |
| Layer right-click menu (rows, effects) | `panels/layer_menu_ui.rs` `entries`, `show`, `show_effects` | one builder for layer and effect rows |
| Mask right-click menu, clicks, drawing, drag and drop (layer, vector, effect, Effects masks) | `panels/hr_mask_kit.rs` `menu`, `modifier_click`, `target`, `remove`, `paint_thumb`, `set_layer_mask_target` (Layers), `start_drag`, `drop_on`, `trash_action`; engine `layer.mask.transfer`, `layer.mask.selection` | ONE for every mask kind; items a kind can't do are greyed |
| Mask Properties (sliders, mask buttons, overlay settings) and the mask overlay | `panels/hr_mask_props.rs` `targeted`, `show`; `panels/hr_mask_overlay.rs`; vector: `tools/hr_vector_mask_view.rs` | ONE section for every mask kind; overlay colour/opacity/on-off is one preference (`layerMaskOverlay`) |
| Effects menu (search, Pixel / Vector / Looks tabs; Layer Styles a Pixel group) = Add Effect menu | `menus/hr_effects_tabs.rs` (`content`, `add_effect_menu`), groups in `menus/hr_effects_layout.rs`; `dialogs/layer_style.rs` `show_add_effect_menu`, `add_effect` | menu bar Effects, Layers footer Pixel and Vector buttons (`panels/hr_fx_footer.rs`, `effect_list_menu`: one list alone, no tabs), Effects row + |
| Search field inside a menu | `menus/search.rs` `menu_search` (`SearchField`) | Help menu, Effects menu |
| Small question as a menu card (Save prompt style) | `dialogs/hr_menu_prompt.rs` `card` (`CardRow`, `CardPlace`, `CardCheck`; keys, Enter/Esc, focus, click outside), pieces `frame`, `header`, `row`, `divider` | Save prompt, card prompts, Convert to Smart Object prompt |
| Small question (delete, replace, apply, rasterize) | `dialogs/hr_card_prompt.rs`: add a `card` arm for the dialog | same look as the Save prompt; stays a normal dialog for automation |
| Alert with "Don't show again" | `dialogs/dont_show_again.rs` | |
| Toast card (bottom right, title, text, small buttons) | `widgets/hr_toast.rs` `show`, `button` | Updates toasts, locked-layer toast (`hr_lock_toast.rs`), file toasts (`hr_file_format.rs`) |
| Floating next-steps bar | `widgets/task_bar.rs` + `tools/hr_context_bar.rs` | add actions to the context bar, not a new bar; leave an action's label empty to show the command's name |
| Command search | `dialogs/hr_palette.rs` | |
| What Search lists beyond the menus | `hr_search.rs` (`extras`, `INTERNAL`, `PLACES`, `hint`, `invoke`); engine `cmd/hr_registry.rs` | every fork command is found automatically; see FORK.md › Everything is in Search |
| Every tool of both modes, grouped (sections, groups) | `panels/hr_vector_toolbar.rs` `every_tool`, `PIXEL_SECTION_NAMES` | Q tool list; Edit › Toolbar's Pixel headings |
| Brush popup / brush wheel | `tools/hr_brush_popup.rs`, `tools/hr_brush_wheel.rs` | |

## Panels and docking

| Concept | Use | Notes |
|---|---|---|
| New dockable panel | `PANELS` row + `dock.rs` group + `panels/dock.rs` `dock_body` + `menu_catalog` row + icon; Window menu needs `menus/items.rs` `is_live` and `menus/state.rs` | see project notes |
| Layer row (thumb, mask thumbs, effects rows) | `panels/layer_row.rs`, `panels/mask_thumbs_ui.rs` | masks of every kind use the same row |
| Effect settings in Properties | `panels/hr_fx_props.rs` (`effect_header`, `filter_header`), adjustments `hr_fx_adjust_props.rs` (`adjust_dialog::editor_body`), the "Effects" row `hr_fx_list_props.rs` | every effect kind gets a page under the same header; never return to the layer page for an effect |
| Effect page header (icon, name, delete, duplicate, Blending Options, eye) | `panels/hr_fx_props.rs` `effect_header` | layer, pixel and vector effects |
| A list of effect rows in Properties (eye, icon, name, click selects) | `panels/hr_fx_list_props.rs` `effect_rows` | the Effects row's page and a Look's page |
| Look (group of effects): rows in Layers, Properties page, library | `panels/hr_look_rows.rs`, `hr_look_props.rs`, `hr_looks_library.rs` (popover, hover preview, Undo toast), files `hr_looks_store.rs`; engine `fx_layer_cmds/hr_look_group.rs` | never a second effect list: a Look's effects are ordinary stages |
| Effect settings window + Blending Options window | `panels/hr_fx_window.rs` | |
| Effect rows in Layers (background, name, Add Effect plus) | `panels/hr_fx_rows.rs` | both effect row drawers |
| Effect selection in Layers (several rows, Ctrl+D, multi-row commands, Copy/Paste Effect) + its right-click menus | `panels/hr_fx_select.rs`, `panels/hr_fx_menu.rs` (`row_menu`, `header_menu`) | Effects list rows, keys, footer bin, right-click menu |
| On-image effect handles (outline + line, ring, segment, point `dot`) | `panels/hr_fx_handles.rs` `strokes`, `ring`, `segment`, `dot`, `DOT`/`GRAB`; colours `hr_tokens::handle` | effect points, Lens Flare, Light Leak/Bokeh/Dust (`hr_light_handles`) (not Blur Gallery pins) |
| Effect presets (a Preset choice fills the fields; a hand edit makes it Custom) | `panels/hr_fx_presets.rs` `sync_with`, `sync`, `sync_item` (one item's own preset, keys with its number: a Light Leak leak); presets in engine `cmd/hr_fx_presets.rs` (camera/retro), `hr_light_cmds::preset_fields`, `hr_trace_cmds::preset_fields` | Image Trace, Light Leak, Bokeh, Dust, the camera and retro effects; a new effect with presets uses `sync_with` |
| Item chips for an effect with several items (label, 1 2 3 …, + and −) | `dialogs/hr_lights.rs` `chips` (`Chip`, `ChipHover`) | Lighting Effects' lights, Light Leak's leaks (`hr_light_ui::chooser`) |
| Live shape while its geometry is dragged + old-outline ghost | `tools/hr_live_shape.rs` (`display_doc`, `ghost`, `current_outline`) | any new tool that reshapes a shape feeds its path here instead of an outline-only preview |

## Engine side

| Concept | Use | Notes |
|---|---|---|
| Every user action | a command in `crates/engine` (`*_cmds.rs` / `cmd/hr_*.rs`) | UI dispatches by id |
| Layer locks | engine central guard `hr_lock_guard` (Lock All, Pixels, Position, Transparency; jobs too; mixed selections skip locked layers) | don't re-check locks in tools; refusals show the locked toast with Unlock; refusal at the press + no-entry pointer: `hr_lock_press::locked_target` (add a tool there) |
| Vector layer test | `photocraft_engine::hr_vector_layer::is_vector_layer` (Vector layer; the marker and test itself: `photocraft_doc::hr_vector_layer`, used by PSD export), `is_vector_kind` (Vector layer or shape), `owner`, `object_of`, `insert_shape` | never repeat the XMP or Shape checks; area doc `docs/fork/vector-layers.md` |
| Adjustment Layer test | `photocraft_doc::hr_effect_layer::is_effect_layer` (any crate; `fx_layer_cmds::is_effect` delegates) | compose/gpu guards use it; never test the marker yourself |
| What an Adjustment Layer sees / draws per tile | `fx_layer_cmds::hr_below::below`, `hr_pointwise::resolve` | one place for clip/Pass Through rules and the fast-path test |
| Effects cache sizes | `smart_cmds::hr_budget` (`stages`, `incremental`, `below`, from the RAM) | no fixed byte caps in new caches |
| A layer's original size and angle | `photocraft_engine::cmd::hr_orient_cmds::of` / `parts` | pixel layers with a kept original, smart objects; the turned box and Properties read it |

use super::layer_drag::{MaskDrag, fx_drop, layer_drag_and_drop, mask_drag_key, mask_drop, start_fx_drag, starts_mask_drag};
use super::layers::simple_lock_toggle;
use super::{Color32, Layer, LayerContent, PhotocraftApp, Pos2, Rect, Sense, Stroke, StrokeKind, Tokens, Value, icons, json, pos2, theme, vec2};

/// How a Layers panel row is selected: in the (multi-)selection, the primary/active layer, and
/// whether several layers are selected.
#[derive(Clone, Copy)]
pub(super) struct RowSel {
    pub(super) selected: bool,
    pub(super) primary: bool,
    pub(super) multi: bool,
}

/// The badge beside the pointer over a thumbnail ⌘-click loads with these modifiers: none for a
/// new selection, + for ⇧ (add), − for ⌥ (subtract), × for ⇧⌥ (intersect).
pub(crate) fn thumb_load_badge(m: egui::Modifiers) -> Option<crate::tool_feedback::Badge> {
    crate::tool_feedback::Badge::from_mode(crate::channels_panel::load_operation(m))
}

/// The cursor over a thumbnail ⌘-click loads as a selection: a pointing hand, with the selection
/// mode's badge (#7824).
fn thumb_load_cursor(ctx: &egui::Context, p: Pos2, m: egui::Modifiers) {
    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    if let Some(badge) = thumb_load_badge(m) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("thumb-load-badge")));
        crate::tool_feedback::draw_badge(&painter, p, badge, false);
    }
}

/// `layer.select` mode for a click with these modifiers (Photoshop: ⌘-click toggles, ⇧-click
/// selects a range, a plain click selects one layer).
fn select_mode(m: egui::Modifiers) -> &'static str {
    if m.command {
        "toggle"
    } else if m.shift {
        "range"
    } else {
        "replace"
    }
}

/// A drag down the Layers panel's eye column (Photoshop): the first eye toggles and every row
/// swept over gets the same visibility, once per row, all in one history step.
#[derive(Clone)]
struct EyeSweep {
    visible: bool,
    /// The `coalesce` key shared by the drag's `layer.setProps` calls.
    key: u64,
    swept: Vec<u64>,
}

/// Starts an eye-column sweep from `eye`, or applies a running one to the row `row` of `l`.
fn eye_sweep(ctx: &egui::Context, l: &Layer, row: Rect, eye: &egui::Response, actions: &mut Vec<(String, Value)>) {
    let id = egui::Id::unique("layer-eye-sweep");
    let set =
        |visible: bool, key: u64| ("layer.setProps".to_string(), json!({"layer": l.id.0, "visible": visible, "coalesce": format!("layer-eye-sweep:{key}")}));
    if eye.drag_started() {
        start_eye_sweep(ctx, l, id, actions, &set);
    } else {
        continue_eye_sweep(ctx, l, row, id, actions, &set);
    }
}

fn start_eye_sweep(ctx: &egui::Context, layer: &Layer, id: egui::Id, actions: &mut Vec<(String, Value)>, set: &impl Fn(bool, u64) -> (String, Value)) {
    let sweep = EyeSweep { visible: !layer.visible, key: ctx.cumulative_pass_nr(), swept: vec![layer.id.0] };
    actions.push(set(sweep.visible, sweep.key));
    ctx.data_mut(|data| data.insert_temp(id, sweep));
}

fn continue_eye_sweep(
    ctx: &egui::Context,
    layer: &Layer,
    row: Rect,
    id: egui::Id,
    actions: &mut Vec<(String, Value)>,
    set: &impl Fn(bool, u64) -> (String, Value),
) {
    let Some(mut sweep) = ctx.data(|data| data.get_temp::<EyeSweep>(id)) else { return };
    if !sweep_pointer_down(ctx) {
        ctx.data_mut(|data| data.remove::<EyeSweep>(id));
        return;
    }
    let Some((y0, y1)) = swept_pointer_range(ctx) else { return };
    if y1 < row.top() || y0 >= row.bottom() || sweep.swept.contains(&layer.id.0) {
        return;
    }
    if layer.visible != sweep.visible {
        actions.push(set(sweep.visible, sweep.key));
    }
    sweep.swept.push(layer.id.0);
    ctx.data_mut(|data| data.insert_temp(id, sweep));
}

fn sweep_pointer_down(ctx: &egui::Context) -> bool {
    ctx.input(|input| input.pointer.primary_down())
}

/// The pointer segment between frames catches rows even when a fast drag skips them visually.
fn swept_pointer_range(ctx: &egui::Context) -> Option<(f32, f32)> {
    let (position, delta) = ctx.input(|input| (input.pointer.interact_pos(), input.pointer.delta()));
    let p = position?;
    Some(((p.y - delta.y).min(p.y), (p.y - delta.y).max(p.y)))
}

/// A Frame row's second thumbnail (its image) beside the frame outline's: paints both targets'
/// brackets and handles the click that picks Frame / Image / Both and a double-click that opens
/// a smart-object image. Returns whether the click was taken.
#[allow(clippy::too_many_arguments)]
fn frame_content_thumb(
    app: &mut PhotocraftApp,
    ctx: &egui::Context,
    ui: &egui::Ui,
    painter: &egui::Painter,
    (doc, l, _rect): (&photocraft_doc::Document, &Layer, Rect), // fork(layers-panel): placed by `thumb` now
    (thumb, x, ts, selected): (Rect, f32, f32, bool),
    resp: &egui::Response,
    actions: &mut Vec<(String, Value)>,
) -> bool {
    let t = Tokens::get(ctx);
    let target = crate::frame_tool::target(app, l);
    if selected && target != crate::frame_tool::Target::Content {
        crate::mask_thumbs_ui::paint_brackets(painter, thumb, t.text);
    }
    let content_thumb = crate::mask_thumbs_ui::snap(ctx, Rect::from_min_size(pos2(x, thumb.top()), thumb.size())); // fork: level with, and as big as, the frame thumbnail
    let child = l.children().and_then(|c| c.first());
    if let Some(child) = child {
        draw_layer_thumb(app, ctx, ui, doc, child, content_thumb, false);
    } else {
        icons::paint(ui, content_thumb, "frame-placeholder", ts.min(24.0), t.icon);
    }
    if selected && target != crate::frame_tool::Target::Frame {
        crate::mask_thumbs_ui::paint_brackets(painter, content_thumb, t.text);
    }
    let pos = resp.interact_pointer_pos();
    let on_content = pos.is_some_and(|p| content_thumb.contains(p));
    let mut clicked = false;
    if resp.clicked() && !ui.input(|i| i.modifiers.command) && (on_content || pos.is_some_and(|p| thumb.contains(p))) {
        let target = if ui.input(|i| i.modifiers.shift) {
            crate::frame_tool::Target::Both
        } else if on_content {
            crate::frame_tool::Target::Content
        } else {
            crate::frame_tool::Target::Frame
        };
        crate::frame_tool::select(app, l.id, target);
        clicked = true;
    }
    if resp.double_clicked()
        && on_content
        && let Some(child) = child
        && matches!(child.content, LayerContent::Smart(_))
    {
        actions.push(("layer.smartObjects.editContents".into(), json!({"layer": child.id.0})));
    }
    clicked
}

/// Marker in the clipped row's existing 12-point slot, beside its thumbnail.
pub(super) fn paint_clipping_indicator(painter: &egui::Painter, at: Pos2, color: Color32) {
    let tip = at + vec2(5.0, 3.0);
    let stroke = Stroke::new(1.0, color);
    painter.add(egui::Shape::line(vec![at + vec2(9.0, -4.0), at + vec2(5.0, -4.0), tip], stroke));
    painter.add(egui::Shape::line(vec![at + vec2(2.0, 0.0), tip, at + vec2(8.0, 0.0)], stroke));
}

/// fork(layers-panel): a clipped layer's arrow on a dark tab at its thumbnail's lower-left corner, so the row
/// stays in line with the layers around it (UPSTREAM.md › Finder Layers panel).
fn paint_clip_badge(painter: &egui::Painter, t: &Tokens, thumb: Rect) {
    let tab = Rect::from_min_size(pos2(thumb.left(), thumb.bottom() - 11.0), vec2(13.0, 11.0));
    painter.rect_filled(tab, egui::CornerRadius { nw: 0, ne: 3, sw: 0, se: 0 }, t.dock);
    paint_clipping_indicator(painter, pos2(tab.left() + 1.5, tab.center().y + 0.5), t.accent);
}

/// Height of an artboard's row. Photoshop sets artboards apart from layers and groups in the
/// Layers panel: a shorter row with the name in bold and no thumbnail (a board is a canvas, not a
/// folder), so the boards read as headings over their layers (#10218).
pub(super) const ARTBOARD_ROW_H: f32 = 26.0;

/// One row of the Layers panel for `l`, `depth` levels inside groups or artboards: it paints the
/// row, queues what a click or drag on it asks for in `actions`, and returns the row's rect.
#[allow(clippy::too_many_arguments)]
pub(super) fn layer_row(
    app: &mut PhotocraftApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    doc: &photocraft_doc::Document,
    l: &Layer,
    depth: usize,
    row: RowSel,
    actions: &mut Vec<(String, Value)>,
) -> Rect {
    let row = RowSel { selected: row.selected || (l.frame.is_some() && crate::frame_tool::selected(app).is_some_and(|f| f.id == l.id)), ..row };
    let selected = row.selected;
    let t = Tokens::get(ctx);
    // The Layers Panel Options thumbnail size controls rows and both layer/mask thumbnails.
    let (base, row_h) = crate::layers_panel_ui::thumbnail_geometry(app.ui.layers_panel_options.thumbnail_size, t.pro);
    // fork(layers-panel): thumbnails fill the row's height, edge to edge with the dividers (UPSTREAM.md › Tidier Layers panel).
    let (base, row_h) = edge_to_edge_geometry(app.ui.layers_panel_options.thumbnail_size, base, row_h);
    // A board's row is a compact heading with no thumbnail, never taller than a layer's (with
    // thumbnails off every row is already compact). A board with a mask keeps its usual row,
    // thumbnail and all: the thumbnail is what clicks go back to from the mask, what ends the mask
    // view, what carries the target brackets, and what spaces the mask's chain from the triangle.
    let compact = l.artboard().is_some() && l.mask.is_none() && l.vector_mask.is_none();
    let (base, row_h) = if compact { (0.0, row_h.min(ARTBOARD_ROW_H)) } else { (base, row_h) };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::click_and_drag());
    // With thumbnails off no mask thumbnail is drawn, so none may keep catching drags from older frames.
    if base == 0.0 {
        crate::mask_thumbs_ui::forget(ctx, l.id.0);
    }
    // A drag from a mask's thumbnail drags that mask, not the layer (#3113, #3119).
    let mask_drag = starts_mask_drag(ctx, l, &resp);
    if let Some(kind) = mask_drag {
        ctx.data_mut(|d| d.insert_temp::<MaskDrag>(mask_drag_key(), (l.id.0, kind.into())));
    }
    let mask_drag = mask_drag.is_some();
    layer_drag_and_drop(app, ctx, ui, l, rect, &resp, actions);
    fx_drop(ctx, ui, l, rect, actions);
    mask_drop(ctx, ui, l, rect, actions);
    crate::smart_ui::drop_on_row(ctx, ui, doc, l, rect, actions);
    if resp.drag_started() && !mask_drag {
        crate::layer_transfer::begin_from_panel(app, ctx, l.id);
    }
    // Rows are painted: name them for screen readers and UI tests.
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &l.name));
    // A row scrolled out of view only keeps its place (#125): a layout's hundreds of rows would
    // otherwise lay out names, icons and thumbnails every frame. Group rows stay whole: their
    // disclosure triangle is a widget (accessibility, scroll-to).
    if !ui.is_rect_visible(rect) && !l.is_group() && !resp.context_menu_opened() && crate::layer_row_ui::renaming(ctx) != Some(l.id.0) {
        return rect;
    }
    let painter = ui.painter_at(rect.expand(1.0));
    let is_hovered = resp.hovered() || app.canvas_hover_layer == Some(l.id);
    if resp.hovered() {
        app.hover_layer = Some(l.id);
    }
    // fork(layers-panel): a group's colour label also tints its contents' eye cells (UPSTREAM.md › Finder Layers panel).
    let label = super::hr_layers_finder::effective_label(doc, l);
    paint_row_background(&painter, &t, (l, label), rect, selected, is_hovered);
    // fork(layers-panel): a top-level thumbnail starts right at the eye column's divider (it was 4 pt right of it).
    let mut x = rect.left() + 6.0 - EYE_GAP;
    // fork(layers-panel): the Controls view puts the row's switches (Shy) in the eye column (UPSTREAM.md › Shy layers).
    let controls = super::hr_layers_controls::on(app);
    let eye_resp = if controls { super::hr_layers_controls::switch_column(ui, l, eye_cell(rect), actions) } else { eye_column(app, ui, l, row, rect, actions) };
    // Everything but the thumbnails, the indentation and the name, so a narrow panel squeezes
    // the indentation first, then the thumbnails (a layer with two masks has three).
    let others = 6.0
        + 28.0
        + if l.is_group() { crate::layer_tree_ui::TRIANGLE_W } else { 0.0 }
        + if l.clipped { 12.0 } else { 0.0 }
        + super::hr_layers_finder::clip_shift(ctx) // fork(layers-panel): the Finder's clip column
        + crate::layer_row_ui::reserved_width(l);
    let ts = if base == 0.0 { 0.0 } else { crate::mask_thumbs_ui::thumb_size(l, base, rect.width() - others) };
    let fixed = others + if ts == 0.0 { 0.0 } else { ts + 6.0 + crate::mask_thumbs_ui::width(l, ts) };
    // A layer inside a group (or an artboard) indents one step more than its depth, past the
    // triangle's column, so it sits right of its parent: with only its depth its thumbnail lined
    // up under the group's, hiding the hierarchy. Top-level rows don't move.
    // fork(layers-panel): Finder rows (UPSTREAM.md › Finder Layers panel): eye, a slot for the group
    // triangle or the clip arrow on every row, faint lines for the nesting, then the thumbnail.
    let finder = super::hr_layers_finder::compact(ctx);
    let toggled = if finder {
        finder_slot(app, ui, (&painter, &t), (l, depth, fixed), rect, &mut x, actions)
    } else {
        let steps = if !l.is_group() && depth > 0 { depth + 1 } else { depth };
        x += 28.0 + crate::layer_row_ui::indent(steps, rect.width(), fixed);
        let toggled = crate::layer_tree_ui::disclosure(ui, rect, &mut x, l, actions);
        if l.clipped && ts == 0.0 {
            paint_clipping_indicator(&painter, pos2(x, rect.center().y), t.text); // fork(layers-panel): full text colour
            x += 12.0;
        }
        toggled
    };
    if finder {
        x += 4.0;
    }
    // fork(layers-panel): the thumbnail sits on the row's top edge and ends on the divider under it.
    let thumb = thumb_rect(ctx, rect, x, ts);
    if ts > 0.0 {
        draw_layer_thumb(app, ctx, ui, doc, l, thumb, row.primary);
        if !finder && l.clipped {
            paint_clip_badge(&painter, &t, thumb); // fork(layers-panel): UPSTREAM.md › Finder Layers panel
        }
        x += ts + 6.0;
    }
    let mut frame_clicked = false;
    if l.frame.is_some() && ts > 0.0 {
        frame_clicked = frame_content_thumb(app, ctx, ui, &painter, (doc, l, rect), (thumb, x, ts, selected), &resp, actions);
        x += ts + 6.0;
    }
    // With thumbnails disabled the labels and disclosure controls remain interactive.
    let masks = if ts > 0.0 {
        crate::mask_thumbs_ui::paint(app, ctx, ui, &painter, doc, l, &mut x, thumb.center().y, thumb.height(), actions)
    } else {
        Default::default()
    };
    fork_thumb_overlays(&painter, &t, (l, ts, thumb, &masks), rect, selected && !finder); // fork(layers-panel)
    let rc = RowCtx { l, doc, row, rect, ts, thumb, resp: &resp, masks: &masks };
    paint_target_brackets(app, &painter, &t, &rc);
    // Right-hand indicators first; the name gets what is left and ends in "…" (#144).
    let fx_open = app.session.active().is_none_or(|d| !d.fx_collapsed.contains(&l.id));
    // fork(layers-panel): the Controls view keeps only the layer itself: no lock, kind, effects or blend icon.
    let (name_right, indicators, fx_toggled) =
        if controls { (rect.right() - 8.0, Vec::new(), false) } else { crate::layer_row_ui::indicators(ui, &painter, rect, x, l, fx_open, actions) };
    // Dragging the fx badge drags all the layer's effects, not the layer (Photoshop). Like the eye,
    // it takes the drag from the row; clicks still reach the row.
    if let Some(&(_, badge)) = indicators.iter().find(|(k, _)| *k == crate::layer_row_ui::Indicator::Fx)
        && ui.interact(badge, ui.scope_id().with(("fx-badge", l.id.0)), Sense::drag()).drag_started()
    {
        start_fx_drag(ctx, l.id, None);
    }
    // Clicking the lock icon unlocks the layer, and makes the Background a normal one (Photoshop,
    // #4723). It takes the click from the row, so the row isn't selected.
    if let Some(&(_, lock)) = indicators.iter().find(|(k, _)| *k == crate::layer_row_ui::Indicator::Lock) {
        let lock_resp = ui.interact(lock, ui.scope_id().with(("row-lock", l.id.0)), Sense::click());
        // fork(layers-panel, locks): ⌥-click locks every other layer, or frees them (Illustrator's Lock Others).
        if lock_resp.clicked() && ui.input(|i| i.modifiers.alt) {
            actions.push((photocraft_engine::cmd::hr_lock_cmds::LOCK_OTHERS.into(), json!({"layer": l.id.0})));
        } else if lock_resp.clicked() {
            actions.push(simple_lock_toggle(doc.is_background(l.id), l, &json!({"layer": l.id.0})));
        }
        // fork(layers-panel, locks): the partial locks the header's Lock row had, on a right-click of the row's lock.
        lock_resp.context_menu(|ui| lock_menu(ui, l, actions));
    }
    // fork(layers-panel): the row's kind on its right (UPSTREAM.md › Finder Layers panel).
    if let Some(&(_, slot)) = indicators.iter().find(|(k, _)| *k == crate::layer_row_ui::Indicator::Kind) {
        super::hr_layers_finder::kind_label(&painter, &t, (doc, l), slot);
    }
    let name_rect = paint_row_name(&painter, &t, &rc, x, name_right);
    super::hr_linked_ui::row_badge(ui, &painter, doc, l, (name_rect, name_right, rect)); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
    crate::layer_row_ui::record(
        ctx,
        crate::layer_row_ui::RowRects { layer: l.id.0, row: rect, thumbnail: (ts > 0.0).then_some(thumb), name: name_rect, indicators },
    );
    // ⌘-click a layer, mask or vector-mask thumbnail loads its transparency / mask / path as a
    // selection (⇧ add, ⌥ subtract, ⇧⌥ intersect) instead of changing the layer selection.
    let load_at = |m: egui::Modifiers, p: Pos2| {
        if !m.command {
            return None;
        }
        if l.frame.is_some() && thumb.contains(p) {
            return Some(crate::mask_thumbs_ui::load_params(l, crate::mask_thumbs_ui::MaskKind::Vector, m));
        }
        if let Some(kind) = masks.hit(p) {
            return Some(crate::mask_thumbs_ui::load_params(l, kind, m));
        }
        // The Background has no transparency to load: Photoshop treats the click as a plain one.
        (ts > 0.0 && !doc.is_background(l.id) && thumb.expand(2.0).contains(p))
            .then(|| json!({"channel": "transparency", "layer": l.id.0, "operation": crate::channels_panel::load_operation(m)}))
    };
    let thumb_load = resp.clicked().then(|| (ui.input(|i| i.modifiers), resp.interact_pointer_pos())).and_then(|(m, pos)| load_at(m, pos?));
    // Over a thumbnail that ⌘ would load, the cursor says what the click does, as in Photoshop (#7824).
    if let Some(p) = resp.hover_pos() {
        let m = ui.input(|i| i.modifiers);
        if load_at(m, p).is_some() {
            thumb_load_cursor(ctx, p, m);
        }
    }
    // ⇧-click a mask thumbnail: disable / enable that mask; ⌥-click a layer mask: view it.
    let mask_toggle = resp.clicked().then(|| (ui.input(|i| i.modifiers), resp.interact_pointer_pos())).and_then(|(m, pos)| {
        let kind = masks.hit(pos?)?;
        crate::mask_thumbs_ui::click_command(l, kind, m)
    });
    if let Some(p) = thumb_load {
        actions.push(("select.loadSelection".into(), p));
    } else if let Some(cmd) = mask_toggle {
        actions.push(cmd);
    } else if resp.clicked() && !frame_clicked && !eye_resp.clicked() && !toggled && !fx_toggled && !masks.clicked && l.artboard().is_none() {
        // fork(artboards): an artboard row isn't selected by a click (UPSTREAM.md › Artboard row in Layers).
        if l.frame.is_some() {
            app.ui.frame_tool.selected = Some(l.id.0);
            app.ui.frame_tool.target =
                if l.children().is_some_and(|c| !c.is_empty()) { crate::frame_tool::Target::Both } else { crate::frame_tool::Target::Frame };
        }
        select_row_on_click(app, ui, &rc, actions);
    }
    // Double-click: the name renames in place (over the row's full height, not just the glyphs:
    // #651); the Background, which can't be renamed while it's locked, becomes a normal layer; an
    // adjustment, fill or shape thumbnail opens its settings (a solid colour: the Color Picker,
    // #2812) and a Smart Object thumbnail its contents, and a type thumbnail edits its text;
    // anywhere else on the row opens Layer Style (#350, #537).
    // The first click already made this the active layer.
    if l.artboard().is_some() {
        // fork(artboards): double-clicking an artboard row opens Artboard Size for it (UPSTREAM.md › Artboard row in Layers).
        if resp.double_clicked() {
            actions.extend(super::hr_artboards::size_dialog_actions(l));
        }
    } else {
        handle_row_double_click(app, ui.ctx(), &rc, name_rect, actions);
    }
    fork_rename_field(ui, &t, &rc, (name_rect, x, name_right), actions); // fork(layers-panel)
    row_context_menu(app, ui, &rc, &eye_resp, actions);
    fork_middle_delete(l, &resp, &masks, actions); // fork(layers-panel)
    rect
}

/// fork(layers-panel): a middle-click deletes the mask thumbnail under the pointer, else the layer itself
/// (UPSTREAM.md › Delete in Layers deletes only what is selected).
fn fork_middle_delete(l: &Layer, resp: &egui::Response, masks: &crate::mask_thumbs_ui::MaskRects, actions: &mut Vec<(String, Value)>) {
    if !crate::input::hr_layers_delete::middle_clicked(resp) {
        return;
    }
    // fork(masks): a mask goes the way every mask does (UPSTREAM.md › One mask behaviour everywhere).
    match resp.interact_pointer_pos().and_then(|p| masks.hit(p)) {
        Some(kind) => actions.extend(crate::hr_mask_kit::remove(l, kind.into())),
        None => actions.push(("layer.delete".into(), json!({"layer": l.id.0}))),
    }
}

/// fork(layers-panel): a Finder row's left slots (UPSTREAM.md › Finder Layers panel): faint nesting lines, the
/// clip arrow's column (UPSTREAM.md › Layer Stripes), then the group or effects triangle. Returns whether a triangle toggled.
fn finder_slot(
    app: &PhotocraftApp,
    ui: &mut egui::Ui,
    (painter, t): (&egui::Painter, &Tokens),
    (l, depth, fixed): (&Layer, usize, f32),
    rect: Rect,
    out_x: &mut f32,
    actions: &mut Vec<(String, Value)>,
) -> bool {
    let mut x = rect.left() + super::hr_layers_finder::SLOT_X;
    let step = crate::layer_row_ui::indent(1, rect.width(), fixed).min(14.0);
    for d in 0..depth {
        let lx = super::hr_layers_finder::nest_line_x(rect.left(), d, step); // fork(layers-panel): under its arrow
        painter.line_segment([pos2(lx, rect.top()), pos2(lx, rect.bottom())], Stroke::new(1.0, t.separator));
    }
    x += depth as f32 * step;
    // The clip arrow has its own column, so a group's or an effects list's triangle never hides it.
    if l.clipped {
        paint_clipping_indicator(painter, pos2(x, rect.center().y), t.accent);
    }
    x += super::hr_layers_finder::CLIP_W;
    let toggled = if l.is_group() {
        crate::layer_tree_ui::disclosure(ui, rect, &mut x, l, actions)
    } else if super::hr_layers_finder::has_effects(l) {
        // A layer's effects list opens and closes from the same slot as a group's contents.
        let open = app.session.active().is_none_or(|d| !d.fx_collapsed.contains(&l.id));
        let clicked = super::hr_layers_finder::effects_disclosure(ui, painter, rect, x, l, open, actions);
        x += crate::layer_tree_ui::TRIANGLE_W;
        clicked
    } else {
        x += crate::layer_tree_ui::TRIANGLE_W;
        false
    };
    *out_x = x;
    toggled
}

/// fork(layers-panel): a hidden layer's thumbnails are greyed out, like its name; the selected row's outline
/// goes over the edge-to-edge thumbnails (`outline`: Finder rows show only the tint).
fn fork_thumb_overlays(
    painter: &egui::Painter,
    t: &Tokens,
    (l, ts, thumb, masks): (&Layer, f32, Rect, &crate::mask_thumbs_ui::MaskRects),
    rect: Rect,
    outline: bool,
) {
    if !l.visible && ts > 0.0 {
        let veil = t.dock.gamma_multiply(0.65);
        for r in std::iter::once(thumb).chain(masks.thumbs.iter().map(|(_, r)| *r)) {
            painter.rect_filled(r, 0.0, veil);
        }
    }
    if outline {
        paint_selected_outline(painter, t, rect, true);
    }
}

/// fork(layers-panel): the rename edits the name where it stands, in its own font (UPSTREAM.md › Rename layers
/// in place).
fn fork_rename_field(ui: &mut egui::Ui, t: &Tokens, rc: &RowCtx<'_>, (name_rect, x, name_right): (Option<Rect>, f32, f32), actions: &mut Vec<(String, Value)>) {
    let rect = rc.rect;
    let edit_rect = match name_rect {
        Some(n) => Rect::from_min_max(n.min, pos2(name_right.max(n.left() + 40.0), n.max.y)),
        None => Rect::from_min_max(pos2(x, rect.center().y - 9.0), pos2(name_right.max(x + 40.0), rect.center().y + 9.0)),
    };
    let name_font = row_name_font(t, rc.l, rc.row.selected);
    if let Some(done) = crate::layer_row_ui::rename_field(ui, rc.l.id.0, edit_rect, name_font) {
        actions.push(done);
    }
}

/// What the row helpers share once the row's thumbnails are laid out.
struct RowCtx<'a> {
    l: &'a Layer,
    doc: &'a photocraft_doc::Document,
    row: RowSel,
    rect: Rect,
    ts: f32,
    thumb: Rect,
    resp: &'a egui::Response,
    masks: &'a crate::mask_thumbs_ui::MaskRects,
}

fn eye_cell(rect: Rect) -> Rect {
    Rect::from_min_max(rect.left_top(), pos2((rect.left() + 30.0).min(rect.right()), rect.bottom()))
}

/// The row's fill (selection / hover), the label colour behind the eye column and the pro dividers.
fn paint_row_background(painter: &egui::Painter, t: &Tokens, (l, label): (&Layer, photocraft_doc::LabelColor), rect: Rect, selected: bool, is_hovered: bool) {
    if t.pro {
        if selected {
            painter.rect_filled(rect, 0.0, t.row_selected);
        } else if is_hovered {
            painter.rect_filled(rect, 0.0, t.hover.gamma_multiply(0.5));
            painter.rect_filled(rect, 0.0, t.accent.gamma_multiply(0.12));
        }
    } else if selected {
        // fork(layers-panel): square corners, so the selection meets the dividers and the edge-to-edge thumbnails.
        painter.rect_filled(rect, 0.0, t.hover);
        // fork(layers-panel): an accent tint and outline, so the selected layer is easy to see (UPSTREAM.md › One dark theme).
        painter.rect_filled(rect, 0.0, t.row_selected);
    } else if is_hovered {
        painter.rect_filled(rect, 0.0, t.hover.gamma_multiply(0.5));
        painter.rect_filled(rect, 0.0, t.accent.gamma_multiply(0.12));
    }
    if l.artboard().is_some() && !selected && !is_hovered {
        // A faint band behind a board's row, so where each board starts stands out in a long
        // list. Under the label colour and the dividers, which keep their look on every row.
        painter.rect_filled(rect, 0.0, t.hover.gamma_multiply(0.35));
    }
    let eye_cell = eye_cell(rect);
    if let Some((_, background)) = t.layer_label_colors(label) {
        painter.rect_filled(eye_cell, 0.0, background);
    }
    // fork(layers-panel): every theme draws the dividers (a line under each row, one beside the eye column), so
    // where one layer ends and the next begins reads at a glance, as in Photoshop.
    {
        // Paint dividers over the label so the eye column stays distinct.
        // fork(layers-panel): both on whole pixels inside the row (the last pixel row is the divider), so with no
        // gap between rows the eye column's line runs on unbroken and meets every row's line.
        if !super::hr_layers_finder::compact(painter.ctx()) {
            paint_row_dividers(painter, t, rect); // fork(layers-panel): Finder rows have no dividers
        }
    }
}

/// fork(layers-panel): the eye column's divider and the line under the row, on whole pixels inside `rect`.
pub(crate) fn paint_row_dividers(painter: &egui::Painter, t: &Tokens, rect: Rect) {
    paint_eye_divider(painter, t, rect);
    let g = RowPixels::of(painter.ctx(), rect);
    painter.rect_filled(Rect::from_min_max(pos2(rect.left(), g.bottom - g.line), pos2(rect.right(), g.bottom)), 0.0, t.separator);
}

/// fork(layers-panel): the eye column's divider down `rect` (layer, effect and Smart Filter rows alike).
pub(crate) fn paint_eye_divider(painter: &egui::Painter, t: &Tokens, rect: Rect) {
    let g = RowPixels::of(painter.ctx(), rect);
    painter.rect_filled(Rect::from_min_max(pos2(g.eye_x, g.top), pos2(g.eye_x + g.line, g.bottom)), 0.0, t.separator);
}

/// fork(layers-panel): a row's edges on whole physical pixels: one geometry for the dividers and the
/// thumbnails, so a thumbnail ends exactly where the divider under it starts at any UI scale.
#[derive(Clone, Copy)]
struct RowPixels {
    top: f32,
    bottom: f32,
    /// Left edge of the eye column's divider (it ends at 30 pt, where a top-level thumbnail starts).
    eye_x: f32,
    /// Width of a divider: one physical pixel per whole step of UI scale.
    line: f32,
}

impl RowPixels {
    fn of(ctx: &egui::Context, rect: Rect) -> Self {
        let ppp = ctx.pixels_per_point();
        let px = |v: f32| (v * ppp).round() / ppp;
        Self { top: px(rect.top()), bottom: px(rect.bottom()), eye_x: px(rect.left() + 30.0) - ppp.round().max(1.0) / ppp, line: ppp.round().max(1.0) / ppp }
    }
}

/// fork(layers-panel): the thumbnail's rect at layout `x`: as tall as the row above its divider (centred there
/// when it was shrunk for a narrow panel), never over the eye column's divider, on whole pixels.
fn thumb_rect(ctx: &egui::Context, rect: Rect, x: f32, ts: f32) -> Rect {
    let g = RowPixels::of(ctx, rect);
    let room = g.bottom - g.line - g.top;
    let side = if ts >= room - 1.0 { room } else { ts };
    let top = g.top + ((room - side) / 2.0).max(0.0);
    let r = crate::mask_thumbs_ui::snap(ctx, Rect::from_min_size(pos2(x.max(g.eye_x + g.line), top), vec2(side, side)));
    // Rounding may not move it onto a divider.
    Rect::from_min_max(pos2(r.left().max(g.eye_x + g.line), r.top().max(g.top)), pos2(r.right(), r.bottom().min(g.bottom - g.line)))
}

/// fork(layers-panel): gap between the eye column's divider and a top-level thumbnail in upstream's layout.
const EYE_GAP: f32 = 4.0;

/// fork(layers-panel): the row and thumbnail size: the thumbnail is as tall as the row above its divider, so
/// it meets the line above and below. Small gets a compact one-line row so it still differs from
/// Medium (whose row is 40 pt either way).
pub(crate) fn edge_to_edge_geometry(size: crate::state::LayerThumbnailSize, base: f32, row_h: f32) -> (f32, f32) {
    if base == 0.0 {
        return (base, row_h);
    }
    // fork(layers-panel): Finder rows (UPSTREAM.md › Finder Layers panel): one layout at every size, the
    // thumbnail with 5 pt above and below it.
    match size {
        crate::state::LayerThumbnailSize::Small => return (24.0, 34.0),
        crate::state::LayerThumbnailSize::Medium => return (34.0, 44.0),
        crate::state::LayerThumbnailSize::Large => return (48.0, 58.0),
        crate::state::LayerThumbnailSize::None => {}
    }
    (row_h - 1.0, row_h)
}

/// fork(layers-panel): the selected row's accent outline, drawn after the thumbnails that reach its edges.
fn paint_selected_outline(painter: &egui::Painter, t: &Tokens, rect: Rect, selected: bool) {
    if selected && !t.pro {
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
    }
}

/// The eye column: visibility toggle (⌥ shows only this layer), sweep-drag and its colour menu.
fn eye_column(app: &mut PhotocraftApp, ui: &mut egui::Ui, l: &Layer, row: RowSel, rect: Rect, actions: &mut Vec<(String, Value)>) -> egui::Response {
    let ctx = &ui.ctx().clone();
    let t = Tokens::get(ctx);
    let selected = row.selected;
    let eye_cell = eye_cell(rect);
    // The whole eye column takes drags too (so a drag starting on it never reorders the row): dragging down
    // the eyes gives every row swept over the visibility the first eye toggled to (#8467).
    let eye_resp = ui.interact(eye_cell, ui.scope_id().with(("eye", l.id.0)), Sense::click_and_drag());
    // A hidden layer's eye box is left empty (still clickable; the whole column takes the click, #8467).
    if l.visible {
        // Centre the drawing in the column while preserving the visibility hit area.
        icons::paint(ui, eye_cell, "eye", 15.0, t.layer_label_icon(l.label));
    }
    eye_sweep(ctx, l, rect, &eye_resp, actions);
    if eye_resp.clicked() {
        // ⌥-click shows only this layer; ⌥-click it again to restore the others.
        if ui.input(|i| i.modifiers.alt) {
            actions.push(("layer.showOnly".into(), json!({"layer": l.id.0})));
        } else {
            actions.push(("layer.setProps".into(), json!({"layer": l.id.0, "visible": !l.visible})));
        }
    }
    eye_resp.context_menu(|ui| {
        crate::widgets::style_spectrum_popup_menu(ui);
        crate::layer_menu_ui::color_choices(app, ui, l, row.multi && selected, actions);
    });
    eye_resp
}

fn paint_target_brackets(app: &PhotocraftApp, painter: &egui::Painter, t: &Tokens, rc: &RowCtx<'_>) {
    let (l, thumb) = (rc.l, rc.thumb);
    let mask_rect = rc.masks.thumb(crate::mask_thumbs_ui::MaskKind::Pixel);
    let vector_rect = rc.masks.thumb(crate::mask_thumbs_ui::MaskKind::Vector);
    // Photoshop frames the targeted thumbnail (pixels, mask or vector mask) of the active layer
    // with corner brackets.
    if rc.row.primary && rc.ts > 0.0 {
        let target = if app.ui.filter_mask_target == Some(l.id.0) && app.filter_mask_targeted() {
            // The Smart Filters row's filter mask thumbnail carries the brackets.
            None
        } else if app.ui.vector_mask_target && vector_rect.is_some() {
            vector_rect
        } else if app.ui.mask_target {
            mask_rect.or(Some(thumb))
        } else {
            Some(thumb)
        };
        // fork(layers-panel): the targeted thumbnail (layer, mask or vector mask) gets the purple outline.
        if let Some(r) = target {
            crate::mask_thumbs_ui::paint_brackets(painter, r, t.text);
        }
    }
}

/// fork(layers-panel): whether `l` is the base of a clip group (the layer directly above it is clipped).
fn is_clip_base(doc: &photocraft_doc::Document, l: &Layer) -> bool {
    if l.clipped {
        return false;
    }
    let Some(path) = doc.path_of(l.id) else { return false };
    let Some((&idx, parent)) = path.split_last() else { return false };
    let list = if parent.is_empty() { Some(&doc.layers[..]) } else { doc.layer_at(parent).and_then(|p| p.children()) };
    list.and_then(|list| list.get(idx.saturating_add(1))).is_some_and(|above| above.clipped)
}

/// The font of a row's name. fork(layers-panel): shared with the in-place rename, so the edited text keeps the
/// name's look (UPSTREAM.md › Rename layers in place).
fn row_name_font(t: &Tokens, l: &Layer, selected: bool) -> egui::FontId {
    let size = if t.pro { 12.0 } else { 13.0 };
    if l.artboard().is_some() {
        // Artboards are named in bold, as in Photoshop.
        theme::semibold(size)
    } else if selected && !t.pro {
        theme::medium(13.0)
    } else {
        egui::FontId::proportional(size)
    }
}

/// The layer name (and the kind sub-label of non-pixel rows); returns the name's rect.
fn paint_row_name(painter: &egui::Painter, t: &Tokens, rc: &RowCtx<'_>, x: f32, name_right: f32) -> Option<Rect> {
    let (l, doc, rect, ts, selected) = (rc.l, rc.doc, rc.rect, rc.ts, rc.row.selected);
    let name_color = if l.visible { t.text } else { t.text_faint };
    let font = row_name_font(t, l, selected);
    // Photoshop before 2026 set the Background layer's name in italics; 2026 sets it upright.
    let italic = !t.pro && doc.is_background(l.id);
    // Photoshop rows show only the name; the kind sub-label is a Studio-theme addition.
    // fork(layers-panel): a compact (Small) row has room for the name only.
    let is_pixel =
        t.pro || ts == 0.0 || rect.height() < 34.0 || matches!(l.content, LayerContent::Raster(_)) || super::hr_layers_finder::compact(painter.ctx());
    let name_rect = crate::layer_row_ui::truncated(painter, &l.name, font, name_color, italic, name_right - x).map(|galley| {
        let text_pos = pos2(x, rect.center().y - galley.size().y / 2.0 - if is_pixel { 0.0 } else { 7.0 });
        let r = Rect::from_min_size(text_pos, galley.size());
        // fork(layers-panel): while the name is being renamed, the edit field draws it in the same place instead
        // (UPSTREAM.md › Rename layers in place).
        let editing = crate::layer_row_ui::renaming(painter.ctx()) == Some(l.id.0);
        if !editing {
            super::hr_layers_finder::paint_match(painter, &l.name, row_name_font(t, l, selected), text_pos, r.height()); // fork(layers-panel)
            painter.galley(text_pos, galley, name_color);
        }
        // fork(layers-panel): a clip group's base has its name underlined, as in Photoshop.
        if !editing && is_clip_base(doc, l) {
            let y = r.bottom() - 1.0;
            painter.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, name_color));
        }
        r
    });
    if !is_pixel {
        let sub = match &l.content {
            LayerContent::Adjustment(a) => tl!(a.label()).to_string(),
            // fork(live-effects): an effect layer is its own kind, not a smart object (UPSTREAM.md › Effect layers).
            LayerContent::Smart(sm) if photocraft_engine::fx_layer_cmds::is_effect(sm) => "Effects".to_string(),
            // fork(artboards): a Smart Object whose contents other layers share (UPSTREAM.md › Artboards panel).
            LayerContent::Smart(sm) if super::hr_artboards::linked_count(rc.doc, sm) > 1 => {
                format!("{} · {} ×{}", tl!("Smart Object"), tl!("linked"), super::hr_artboards::linked_count(rc.doc, sm))
            }
            // fork(vector-tools): a linked shape (UPSTREAM.md › Linked Duplicate).
            LayerContent::Shape(_) if super::hr_linked_ui::count(rc.doc, l) > 1 => {
                format!("{} · {} ×{}", tl!(l.content.kind_name()), tl!("linked"), super::hr_linked_ui::count(rc.doc, l))
            }
            LayerContent::Group(_) if l.frame.is_some() => tl!("Frame").to_string(),
            // fork(animation): a layer drawn per frame (UPSTREAM.md › Animation mode).
            LayerContent::Group(g) if photocraft_doc::hr_anim::is_frames(l) => {
                crate::i18n::trn(crate::i18n::current(), g.children.len() as u64, "Per frame · {n} drawing", "Per frame · {n} drawings")
            }
            LayerContent::Group(g) => crate::i18n::trn(crate::i18n::current(), g.children.len() as u64, "Group · {n} layer", "Group · {n} layers"),
            other => tl!(other.kind_name()).to_string(),
        };
        crate::layer_row_ui::label(painter, x, rect.center().y + 8.0, name_right, &sub, egui::FontId::proportional(11.0), t.text_faint);
    }
    name_rect
}

/// A plain click on the row: select the layer and retarget pixels / mask / vector mask.
fn select_row_on_click(app: &mut PhotocraftApp, ui: &egui::Ui, rc: &RowCtx<'_>, actions: &mut Vec<(String, Value)>) {
    let (l, doc, resp, masks, row, ts, thumb) = (rc.l, rc.doc, rc.resp, rc.masks, rc.row, rc.ts, rc.thumb);
    let ctx = ui.ctx();
    let mask_rect = masks.thumb(crate::mask_thumbs_ui::MaskKind::Pixel);
    let m = ui.input(|i| i.modifiers);
    let pos = resp.interact_pointer_pos();
    let on_thumb = ts > 0.0 && pos.is_some_and(|p| thumb.expand(2.0).contains(p));
    // ⌘-click on the Background thumbnail stands in for the plain click (there is no
    // transparency to load): it selects the Background alone, not toggled into the set.
    let mode = if m.command && on_thumb && doc.is_background(l.id) { "replace" } else { select_mode(m) };
    actions.push(("layer.select".into(), json!({"layer": l.id.0, "mode": mode})));
    crate::smart_ui::deselect(ctx, doc.id);
    // A thumbnail explicitly selects content or a mask. Selecting an adjustment/fill row
    // defaults to its mask, but clicking its content thumbnail must leave the mask target.
    let on_mask = mask_rect.zip(pos).is_some_and(|(r, p)| r.expand(2.0).contains(p));
    let on_vector = pos.and_then(|p| masks.hit(p)) == Some(crate::mask_thumbs_ui::MaskKind::Vector);
    // Clicking the layer thumbnail leaves mask view (#196).
    let viewing = app.session.active().and_then(photocraft_engine::mask_view_cmds::current).filter(|v| v.layer == l.id);
    if let Some(v) = viewing.filter(|_| on_thumb) {
        let mask = if v.filter { "filter" } else { "layer" };
        actions.push((photocraft_engine::mask_view_cmds::ID.into(), json!({"layer": l.id.0, "mode": "off", "mask": mask})));
    }
    let content_less = matches!(l.content, LayerContent::Adjustment(_) | LayerContent::Fill(_));
    if on_vector {
        // The vector mask thumbnail targets the vector mask: the path tools edit it and the
        // Paths panel selects the layer's path.
        app.ui.selected_path = Some("layer".into());
        actions.push(("ui.vectorMaskTarget".into(), json!(true)));
    } else if on_mask || (content_less && l.mask.is_some() && !on_thumb) {
        if on_mask {
            // The mask thumbnail also switches Properties to the mask (#3369).
            app.ui.properties_layer = None;
        }
        actions.push(("ui.maskTarget".into(), json!(true)));
    } else if on_thumb || !row.primary {
        actions.push(("ui.maskTarget".into(), json!(false)));
    }
    // ⌥-click the layer thumbnail: fit the layer on screen, as Photoshop does.
    if on_thumb && m.alt && !m.shift && !m.command {
        actions.push(("view.fitLayersOnScreen".into(), Value::Null));
    }
}

/// Double-click: rename, un-background, open the thumbnail's settings or the row's Layer Style.
fn handle_row_double_click(app: &mut PhotocraftApp, ctx: &egui::Context, rc: &RowCtx<'_>, name_rect: Option<Rect>, actions: &mut Vec<(String, Value)>) {
    let (l, doc, resp, masks, ts, thumb, rect) = (rc.l, rc.doc, rc.resp, rc.masks, rc.ts, rc.thumb, rc.rect);
    // A frame row's thumbnails are handled in the row; its name still renames in place.
    if resp.double_clicked()
        && l.frame.is_some()
        && name_rect.is_some_and(|n| resp.interact_pointer_pos().is_some_and(|p| Rect::from_x_y_ranges(n.x_range(), rect.y_range()).expand(2.0).contains(p)))
        && let Some(done) = crate::layer_row_ui::start_rename(ctx, l.id.0, &l.name)
    {
        // One rename at a time: starting this one commits any other (#314).
        actions.push(done);
    }
    if resp.double_clicked() && l.frame.is_none() {
        let pos = resp.interact_pointer_pos();
        let on = |r: Rect| pos.is_some_and(|p| r.expand(2.0).contains(p));
        if crate::doc_props_ui::is_background(doc, l) {
            actions.push(("layer.new.layerFromBackground".into(), json!({})));
        } else if name_rect.is_some_and(|n| on(Rect::from_x_y_ranges(n.x_range(), rect.y_range()))) {
            if let Some(done) = crate::layer_row_ui::start_rename(ctx, l.id.0, &l.name) {
                // One rename at a time: starting this one commits any other (#314).
                actions.push(done);
            }
        } else if let Some(kind) = pos.and_then(|p| masks.hit(p)) {
            match kind {
                crate::mask_thumbs_ui::MaskKind::Pixel => actions.push(("ui.maskTarget".into(), json!(true))),
                crate::mask_thumbs_ui::MaskKind::Vector => actions.push(("ui.vectorMaskTarget".into(), json!(true))),
            }
            if let Some((cmd, val)) = crate::mask_thumbs_ui::double_click_command(app, kind) {
                // The preference launches Select and Mask on a pixel mask.
                actions.push((cmd.into(), val));
            } else {
                // Otherwise double-click opens the mask's settings (Density/Feather).
                actions.push(("ui.properties".into(), json!(true)));
            }
        } else if photocraft_engine::fx_layer_cmds::is_effect_layer(l) && super::hr_layers_finder::has_effects(l) {
            // fork(live-effects): double-click an effect layer folds or unfolds its effects (UPSTREAM.md › Double-click folds effects).
            actions.push(("layer.setEffectsExpanded".into(), json!({"layer": l.id.0})));
        } else if pos.and_then(|p| masks.hit(p)).is_none() {
            let id = match &l.content {
                LayerContent::Adjustment(_) | LayerContent::Fill(_) | LayerContent::Shape(_) if ts > 0.0 && on(thumb) => "layer.layerContentOptions",
                // fork(live-effects): an effect layer has no contents to edit (UPSTREAM.md › Effect layers).
                LayerContent::Smart(_) if ts > 0.0 && on(thumb) && !photocraft_engine::fx_layer_cmds::is_effect_layer(l) => "layer.smartObjects.editContents",
                LayerContent::Text(_) if ts > 0.0 && on(thumb) => "type.editText",
                _ => "layer.layerStyle.blendingOptions",
            };
            if crate::menus::is_enabled(app, id) {
                // Null params: run like the menu item, dialog included.
                actions.push((id.into(), Value::Null));
            }
        }
    }
}

/// The visibility icon has its own color menu, the layer-mask thumbnail its mask menu (#4575)
/// and a pixel layer's thumbnail Select Pixels and the thumbnail settings (#12324).
fn row_context_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, rc: &RowCtx<'_>, eye_resp: &egui::Response, actions: &mut Vec<(String, Value)>) {
    let (l, resp, masks, row) = (rc.l, rc.resp, rc.masks, rc.row);
    let (ctx, selected) = (&ui.ctx().clone(), row.selected);
    // The visibility icon has its own color menu, the layer-mask thumbnail its mask menu
    // (#4575) and a pixel layer's thumbnail its thumbnail menu; elsewhere the full layer menu.
    let on_mask_id = ui.scope_id().with(("mask-menu", l.id.0));
    let on_thumb_id = ui.scope_id().with(("thumb-menu", l.id.0));
    if resp.secondary_clicked() {
        let pos = resp.interact_pointer_pos();
        let on_mask = pos.and_then(|p| masks.hit(p)) == Some(crate::mask_thumbs_ui::MaskKind::Pixel);
        let on_vmask = pos.and_then(|p| masks.hit(p)) == Some(crate::mask_thumbs_ui::MaskKind::Vector); // fork(masks): vector mask menu
        // A pixel layer's thumbnail; not the Background's, which has no transparency to load.
        // Type, shape, smart object, fill, adjustment and group thumbnails keep the layer menu
        // with their own items (Rasterize, Edit Contents…).
        let pixels = matches!(l.content, LayerContent::Raster(_)) && l.frame.is_none() && !rc.doc.is_background(l.id);
        let on_thumb = !on_mask && pixels && rc.ts > 0.0 && pos.is_some_and(|p| masks.hit(p).is_none() && rc.thumb.expand(2.0).contains(p));
        ctx.data_mut(|d| {
            d.insert_temp(on_mask_id, on_mask);
            d.insert_temp(on_thumb_id, on_thumb);
            d.insert_temp(on_mask_id.with("vector"), on_vmask); // fork(masks): vector mask menu
        });
    }
    if !eye_resp.secondary_clicked() && !eye_resp.context_menu_opened() {
        resp.context_menu(|ui| {
            crate::widgets::style_spectrum_popup_menu(ui);
            if ui.ctx().data(|d| d.get_temp::<bool>(on_mask_id)).unwrap_or(false) {
                crate::layer_menu_ui::show_mask(app, ui, l, actions);
                return;
            }
            // fork(masks): the vector-mask thumbnail gets its own mask menu (UPSTREAM.md › Vector mask menu).
            if ui.ctx().data(|d| d.get_temp::<bool>(on_mask_id.with("vector"))).unwrap_or(false) {
                crate::layer_menu_ui::show_vector_mask(app, ui, l, actions);
                return;
            }
            if ui.ctx().data(|d| d.get_temp::<bool>(on_thumb_id)).unwrap_or(false) {
                super::layers_empty_menu::show_thumbnail(app, ui, l.id.0, actions);
                return;
            }
            // Right-clicking inside a multi-selection keeps it and acts on every selected layer.
            let on_set = row.multi && selected;
            if crate::layer_menu_ui::show(app, ui, l, on_set, actions)
                && let Some(done) = crate::layer_row_ui::start_rename(ui.ctx(), l.id.0, &l.name)
            {
                actions.push(done);
            }
            super::hr_artboards::duplicate_to_menu(ui, rc.doc, l, on_set, actions); // fork(artboards): UPSTREAM.md › Artboards panel
        });
    }
}

/// Screen rect and UVs for a layer thumbnail: the document-shaped part of the square cell and of
/// the letterboxed square texture, so tall and wide documents don't show empty bars.
#[allow(dead_code)] // fork(layers-panel): the layer thumbnail now covers its box (app/thumbs.rs); kept for upstream tests.
pub(super) fn layer_thumb_fit(cell: Rect, w: u32, h: u32) -> (Rect, Rect) {
    crate::channels_panel::fit_thumb(cell, w, h)
}

fn draw_layer_thumb(app: &mut PhotocraftApp, ctx: &egui::Context, ui: &egui::Ui, doc: &photocraft_doc::Document, l: &Layer, rect: Rect, _selected: bool) {
    let t = Tokens::get(ctx);
    let p = ui.painter();
    if let Some(f) = &l.frame {
        let path = f.path.clone();
        for line in photocraft_vector::flatten::flatten_path(&path, 0.01) {
            let mut points: Vec<Pos2> =
                line.pts.iter().map(|&(x, y)| pos2(rect.left() + x as f32 * rect.width(), rect.top() + y as f32 * rect.height())).collect();
            if line.closed
                && let Some(p) = points.first().copied()
            {
                points.push(p);
            }
            ui.painter().add(egui::Shape::line(points, Stroke::new(1.0, t.icon)));
        }
        return;
    }
    // fork(layers-panel, vector-layers): shape and Vector layers show their whole shape(s), fitted over a checkerboard
    // (UPSTREAM.md › Vector layer thumbnails).
    if crate::app::hr_vector_thumbs::wants(l)
        && let Some(tex) = app.hr_vector_thumb(ctx, l)
    {
        crate::widgets::checker(p, rect, (rect.width() / 8.0).clamp(3.0, 6.0));
        p.image(tex, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        crate::smart_ui::thumb_badge(ui, l, rect);
        return;
    }
    // fork(animation): a layer drawn per frame shows the drawing at the playhead (UPSTREAM.md › Animation mode).
    if photocraft_doc::hr_anim::is_frames(l) {
        let f = doc.timeline.as_ref().map_or(0, |t| u32::try_from(t.current).unwrap_or(u32::MAX));
        let shown =
            l.children().and_then(|ch| ch.iter().find(|d| photocraft_doc::hr_anim::cell(d).is_some_and(|c| photocraft_doc::hr_anim::cell_covers(c, f))));
        if let Some(d) = shown {
            if ui.is_rect_visible(rect) {
                let (tex, _frame) = app.layer_thumb(ctx, doc, d);
                p.image(tex, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        } else {
            p.rect_filled(rect, 0.0, t.field);
        }
        return;
    }
    match &l.content {
        // fork(live-effects): effect layers show their own icon, not the composite below (UPSTREAM.md › Effect layers).
        LayerContent::Smart(_) if photocraft_engine::fx_layer_cmds::is_effect_layer(l) => {
            p.rect_filled(rect, 0.0, /* fork(layers-panel): square corners */ t.field);
            icons::paint(ui, rect, "sparkles", 18.0, t.icon);
        }
        LayerContent::Adjustment(_) | LayerContent::Group(_) => {
            p.rect_filled(rect, 0.0, /* fork(layers-panel): square corners */ t.field);
            // fork(live-effects): each adjustment has its own icon (UPSTREAM.md › Effect layers).
            let icon = match &l.content {
                LayerContent::Adjustment(a) => adjustment_icon(a.label()),
                _ if photocraft_engine::hr_vector_layer::is_vector_layer(l) => "spline", // fork(vector-layers): Vector layers
                _ => "folder",
            };
            icons::paint(ui, rect, icon, 18.0, t.icon);
        }
        LayerContent::Text(_) => {
            // Photoshop: type layers show a "T" tile rather than a pixel thumbnail.
            p.rect_filled(rect, 0.0, Color32::from_gray(if t.pro { 222 } else { 236 })); // fork(layers-panel): square corners
            icons::paint(ui, rect, "type", 20.0, Color32::from_gray(40));
        }
        // Gradient fills show the gradient itself (Photoshop); solid ones their colour.
        LayerContent::Fill(f) if crate::gradient_ui::paint_thumbnail(ui, l.id, f, rect) => {}
        LayerContent::Fill(photocraft_doc::Fill::Solid(color)) => {
            crate::solid_fill_ui::paint_thumbnail(ui, crate::solid_fill_ui::thumbnail_color(app, doc.id, l.id, *color), rect);
        }
        LayerContent::Fill(_) => {
            let c = [128, 128, 128, 255];
            p.rect_filled(rect, 0.0, /* fork(layers-panel): square corners */ Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]));
        }
        _ => {
            // Keep row layout and outside thumbnail decorations when the image is clipped.
            if ui.is_rect_visible(rect) {
                // The texture is a letterboxed square: draw only the part its frame (the document,
                // or the layer's bounds) fills.
                // fork(layers-panel): the texture already covers the whole square (cropped), so it fills the box;
                // no checkerboard behind it, and square corners.
                let (tex, _frame) = app.layer_thumb(ctx, doc, l);
                if super::hr_layers_finder::compact(ctx) {
                    crate::widgets::checker(p, rect, (rect.width() / 6.0).clamp(3.0, 6.0)); // fork(layers-panel): Finder
                }
                p.image(tex, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
    }
    // fork(layers-panel): no border: the thumbnail is square and fills the row up to the dividers, which frame
    // it (an outside border ran over them). The targeted one gets a purple outline.
    crate::smart_ui::thumb_badge(ui, l, rect);
}

/// fork(live-effects): the icon of an adjustment, by its English label (Layers panel tile and Adjustments grid).
pub(crate) fn adjustment_icon(label: &str) -> &'static str {
    match label {
        "Brightness/Contrast" => "sun",
        "Levels" => "chart-no-axes-column",
        "Curves" => "chart-spline",
        "Exposure" => "aperture",
        "Vibrance" => "droplets",
        "Hue/Saturation" => "rainbow",
        "Color Balance" => "scale",
        "Black & White" => "contrast",
        "Photo Filter" => "camera",
        "Channel Mixer" => "blend",
        "Color Lookup" => "table",
        "Invert" => "arrow-down-up",
        "Posterize" => "blocks",
        "Threshold" => "threshold",
        "Gradient Map" => "gradient",
        "Selective Color" => "pipette",
        _ => "contrast",
    }
}

/// fork(layers-panel, locks): the row lock's right-click menu: each of Photoshop's locks, checked when on.
fn lock_menu(ui: &mut egui::Ui, l: &Layer, actions: &mut Vec<(String, Value)>) {
    crate::widgets::style_spectrum_popup_menu(ui);
    let lk = l.locks;
    for (key, label, on) in [
        ("transparency", tl!("Lock transparent pixels"), lk.transparency),
        ("pixels", tl!("Lock image pixels"), lk.pixels),
        ("position", tl!("Lock position"), lk.position),
        ("artboard", tl!("Prevent auto-nesting in and out of Artboards and Frames"), lk.artboard),
        ("all", tl!("Lock all"), lk.all),
    ] {
        // Lock Image Pixels includes Lock Transparent Pixels, which waits for it (#4892).
        let enabled = key != "transparency" || !lk.pixels;
        let text = crate::menu_keys::menu_row_text(ui, on, label, None);
        if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
            actions.push(("layer.setProps".into(), json!({"layer": l.id.0, "locks": { key: !on }})));
            ui.close();
        }
    }
}

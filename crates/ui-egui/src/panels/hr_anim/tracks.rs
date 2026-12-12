//! fork(animation): the Animation timeline's rows (UPSTREAM.md › Animation mode): the view (wheel, pan,
//! fit), each line's keys or drawings, the ruler with Start/End, key and drawing selection and
//! drags, the playhead and the scrollbars. The names column is `names`.

use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use photocraft_doc::LayerId;
use photocraft_doc::hr_anim::HrKey;
use serde_json::{Value, json};

use super::rows::{MASK_LINE, Row};
use super::timeline::Snap;
use super::{AnimUi, Drag, KeyRef};
use crate::PhotocraftApp;
use crate::hr_tokens::anim::KEY;
use crate::hr_tokens::{anim, with_alpha};
use crate::theme::{self, Tokens};

/// Width of the names column, row height, the ruler and the scrollbars.
pub(super) const LC: f32 = 230.0;
pub(super) const ROW_H: f32 = 22.0;
pub(super) const RULER_H: f32 = 24.0;
pub(super) const BAR: f32 = 6.0;

/// The ruler's label step: 1, 2, 5, 10, 20, 50… frames, at least ~56 points apart.
fn tick_step(zoom: f32) -> usize {
    let mut step = 1usize;
    for m in [1usize, 2, 5].iter().cycle().scan(1usize, |base, &m| {
        let v = *base * m;
        if m == 5 {
            *base *= 10;
        }
        Some(v)
    }) {
        step = m;
        if m as f32 * zoom >= 56.0 || m >= 1_000_000 {
            break;
        }
    }
    step
}

/// Whether a row's lines show under it. A group's children (and its lines) follow its open state
/// in Layers; other rows fold on their own.
pub(super) fn row_open(a: &AnimUi, r: &Row) -> bool {
    match r.folder {
        Some(open) => open,
        None => !a.closed.contains(&r.id.0),
    }
}

/// One drawn cell of a Drawing layer.
struct DrawnCell {
    id: u64,
    rect: Rect,
    locked: bool,
    start: u32,
    len: u32,
}

/// One drawn key, for hit tests and the marquee.
struct Drawn {
    key: KeyRef,
    at: Pos2,
    locked: bool,
}

/// What the lines drew this frame: keys and drawings for hit tests and the marquee, and each
/// line's names cell for clicks.
#[derive(Default)]
struct Hits {
    keys: Vec<Drawn>,
    cells: Vec<DrawnCell>,
    rows: Vec<(usize, Option<usize>, Rect)>,
}

/// The timeline area's parts and view this frame.
struct View {
    t: Tokens,
    area: Rect,
    ruler: Rect,
    rows_rect: Rect,
    track_rect: Rect,
    track_left: f32,
    /// Points per frame, the frame at the left edge, the rows' scroll and the frames in view.
    zoom: f32,
    sx: f32,
    sy: f32,
    view_frames: f32,
}

impl View {
    /// The x of the middle of frame `f`.
    fn fx(&self, f: f32) -> f32 {
        self.track_left + (f - self.sx) * self.zoom + self.zoom * 0.5
    }

    /// The frame under x.
    fn frame_at(&self, x: f32) -> f32 {
        ((x - self.track_left) / self.zoom + self.sx).floor()
    }

    /// The frame under x, fractional (for drags).
    fn frame_f(&self, x: f32) -> f32 {
        (x - self.track_left) / self.zoom + self.sx
    }
}

/// The rows under the timeline header: names column, keys and drawings, ruler, playhead.
pub(super) fn tracks(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap, area: Rect, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    // fork(animation): mask thumbnails of the rows with a layer mask, and whether painting goes to the mask.
    let app_mask_target = app.ui.mask_target;
    let mask_tex = super::rows::mask_textures(app, &ctx, &snap.rows);
    let a = &mut app.ui.hr_anim;
    // A new document starts with its whole range in view.
    let track_left = area.left() + LC;
    let track_w = (area.right() - track_left - BAR - 2.0).max(40.0);
    a.track_w = track_w;
    fit_and_prune(a, snap, track_w);

    let ruler = Rect::from_min_max(area.min, pos2(area.right(), area.top() + RULER_H));
    let rows_rect = Rect::from_min_max(pos2(area.left(), ruler.bottom()), pos2(area.right() - BAR, area.bottom() - BAR));
    let track_rect = Rect::from_min_max(pos2(track_left, rows_rect.top()), rows_rect.max);
    let ruler_track = Rect::from_min_max(pos2(track_left, ruler.top()), pos2(rows_rect.right(), ruler.bottom()));

    let lines = layout(a, snap);
    let content_h = lines.len() as f32 * ROW_H;
    let max_y = (content_h - rows_rect.height()).max(0.0);
    a.scroll_y = a.scroll_y.clamp(0.0, max_y);
    let total_frames = (snap.duration as f32).max(snap.we as f32) + 10.0;

    // Input on the track area.
    let resp = ui.interact(track_rect, egui::Id::unique("hr-anim-tracks"), Sense::click_and_drag());
    let ruler_resp = ui.interact(ruler_track, egui::Id::unique("hr-anim-ruler"), Sense::click_and_drag());
    let hover = ui.rect_contains_pointer(area);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    if hover {
        wheel(a, &ctx, pointer, track_left, max_y);
    }
    pan_and_follow(a, &ctx, hover, snap, (max_y, total_frames, track_w));
    let v = View { t, area, ruler, rows_rect, track_rect, track_left, zoom: a.zoom, sx: a.scroll_x, sy: a.scroll_y, view_frames: track_w / a.zoom };

    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(ruler, 0.0, t.chrome);
    // Rows.
    let mut hits = Hits::default();
    for (n, (i, j)) in lines.iter().enumerate() {
        let y = rows_rect.top() + n as f32 * ROW_H - v.sy;
        if y + ROW_H < rows_rect.top() || y > rows_rect.bottom() {
            continue;
        }
        let Some(row) = snap.rows.get(*i) else { continue };
        let r = Rect::from_min_size(pos2(area.left(), y), vec2(rows_rect.width(), ROW_H));
        let lc = Rect::from_min_max(r.min, pos2(track_left, r.bottom()));
        let tc = Rect::from_min_max(pos2(track_left, r.top()), r.max);
        let clip_rows = painter.with_clip_rect(rows_rect);
        if paint_line(&clip_rows, a, row, *j, (r, tc), &v, &mut hits).is_none() {
            continue;
        }
        hits.rows.push((*i, *j, lc));
        let cell = super::names::Cell { snap, lc, rows_rect, mask_target: app_mask_target, mask_tex: &mask_tex };
        if super::names::cell(ui, a, row, *j, &cell, acts).is_none() {
            continue;
        }
        if row.locked {
            clip_rows.rect_filled(tc, 0.0, anim::LOCKED_VEIL);
        }
    }
    painter.vline(track_left - 0.5, area.y_range(), Stroke::new(1.0, t.separator));

    super::names::clicks(&ctx, a, snap, rows_rect, &hits.rows, app_mask_target, acts);
    ruler_and_range(a, &painter, snap, &v, &ruler_resp, pointer, acts);
    key_input(a, &app.session, &ctx, &resp, &v, &hits, acts);
    let mq = painter.with_clip_rect(track_rect);
    finish_drags(a, &ctx, &mq, &t, &v, &hits, acts);
    key_menu(a, &ctx, &resp, snap, pointer, &hits, acts);
    playhead(&painter, &t, snap, &v);

    // Thin scrollbars, like the app's.
    scrollbars(&mut app.ui.hr_anim, ui, (rows_rect, track_left), (total_frames, content_h));
}

/// A new document starts with its whole range in view; keys and drawings that no longer exist
/// leave the selection.
fn fit_and_prune(a: &mut AnimUi, snap: &Snap, track_w: f32) {
    if a.fitted_for != Some(snap.doc) {
        a.fitted_for = Some(snap.doc);
        let span = (snap.we - snap.ws).max(10) as f32 + 2.0;
        a.zoom = (track_w / span).clamp(1.0, 60.0);
        a.scroll_x = snap.ws as f32 - 1.0;
        a.scroll_y = 0.0;
        a.sel.clear();
    }
    a.sel_cells.retain(|c| {
        snap.rows.iter().any(|r| {
            r.cells.as_ref().is_some_and(|cs| cs.iter().any(|x| x.0 == *c))
                || r.mask.as_ref().and_then(|m| m.cells.as_ref()).is_some_and(|cs| cs.iter().any(|x| x.0 == *c))
        })
    });
    // Keys that no longer exist leave the selection.
    a.sel.retain(|k| snap.rows.iter().any(|r| r.id.0 == k.layer && r.tracks.iter().any(|tr| tr.prop == k.prop && tr.keys.iter().any(|x| x.frame == k.frame))));
}

/// The lines shown: each row, then (when open) its mask line and its tracks.
// fork(animation): a row folds like in Layers: a group's children follow its open state there; the mask
// line and the tracks fold with the row's caret (UPSTREAM.md › Animation mode).
fn layout(a: &AnimUi, snap: &Snap) -> Vec<(usize, Option<usize>)> {
    let mut lines: Vec<(usize, Option<usize>)> = Vec::new();
    for (i, r) in snap.rows.iter().enumerate() {
        lines.push((i, None));
        if row_open(a, r) {
            if r.mask_line() {
                lines.push((i, Some(MASK_LINE)));
            }
            for j in 0..r.tracks.len() {
                lines.push((i, Some(j)));
            }
        }
    }
    lines
}

/// fork(animation): wheel over the timeline (Magnus 2026-12-08): plain scroll moves the rows (ruler too),
/// sidelong scroll (trackpad, tilt wheel) or Shift + scroll pans time, Alt + scroll zooms around
/// the pointer. Ctrl + scroll steps frames everywhere (`wheel_hook`).
fn wheel(a: &mut AnimUi, ctx: &egui::Context, pointer: Option<Pos2>, track_left: f32, max_y: f32) {
    let (dx, dy, mods) = ctx.input(|i| {
        let (mut dx, mut dy) = (0.0f32, 0.0f32);
        for e in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = e {
                let k = match unit {
                    egui::MouseWheelUnit::Point => 1.0,
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 50.0,
                };
                dx += delta.x * k;
                dy += delta.y * k;
            }
        }
        let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
        (ok(dx), ok(dy), i.modifiers)
    });
    if (dx != 0.0 || dy != 0.0) && !(mods.ctrl || mods.command) {
        if mods.alt {
            if let Some(p) = pointer {
                let d = dy + dx;
                let f_at = a.scroll_x + (p.x - track_left) / a.zoom;
                a.zoom = (a.zoom * (1.0f32 + d * 0.0025).clamp(0.5, 2.0)).clamp(0.5, 80.0);
                a.scroll_x = f_at - (p.x - track_left) / a.zoom;
            }
        } else if mods.shift {
            // Some systems already turn Shift + wheel into sidelong scroll; take either.
            a.scroll_x -= (dx + dy) / a.zoom;
        } else {
            a.scroll_y = (a.scroll_y - dy).clamp(0.0, max_y);
            a.scroll_x -= dx / a.zoom;
        }
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
    }
}

/// Middle-drag pans; the playhead stays in view while it plays or steps, unless the view is being
/// moved.
fn pan_and_follow(a: &mut AnimUi, ctx: &egui::Context, hover: bool, snap: &Snap, (max_y, total_frames, track_w): (f32, f32, f32)) {
    if hover && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle)) {
        a.drag = Drag::Pan;
    }
    if a.drag == Drag::Pan {
        let (delta, down) = ctx.input(|i| (i.pointer.delta(), i.pointer.button_down(egui::PointerButton::Middle)));
        a.scroll_x -= delta.x / a.zoom;
        a.scroll_y = (a.scroll_y - delta.y).clamp(0.0, max_y);
        if !down {
            a.drag = Drag::None;
        }
    }
    let view_frames = track_w / a.zoom;
    if a.last_current != Some(snap.current) && a.drag == Drag::None {
        let c = snap.current as f32;
        if c < a.scroll_x || c + 1.0 > a.scroll_x + view_frames {
            a.scroll_x = if a.playing { c } else { c - view_frames * 0.5 };
        }
    }
    a.last_current = Some(snap.current);
    a.scroll_x = a.scroll_x.clamp(-2.0, (total_frames - view_frames).max(-2.0));
}

/// The track side of one line: a Drawing layer's drawings (or the mask line's masks), a folded
/// layer's key marks, or a property's keys. `None` when the line's property is gone.
fn paint_line(clip_rows: &egui::Painter, a: &AnimUi, row: &Row, j: Option<usize>, (r, tc): (Rect, Rect), v: &View, hits: &mut Hits) -> Option<()> {
    let (t, zoom) = (&v.t, v.zoom);
    if j.is_none() {
        clip_rows.rect_filled(tc, 0.0, anim::row_tint());
    }
    clip_rows.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, anim::row_line()));
    let dim = |c: Color32| if row.locked { c.gamma_multiply(0.45) } else { c };
    let mask_cells = (j == Some(MASK_LINE)).then(|| row.mask.as_ref().and_then(|m| m.cells.as_deref())).flatten();
    match j {
        _ if (j.is_none() && row.cells.is_some()) || mask_cells.is_some() => {
            // A Drawing layer: its drawings as blocks, each from its first frame for its length
            // (and the masks of Mask per Frame on the mask line, the same way).
            for &(id, start, len) in mask_cells.or(row.cells.as_deref()).unwrap_or(&[]) {
                let sel_c = a.sel_cells.contains(&id);
                let (mut st, mut ln) = (start as i64, len as i64);
                match &a.drag {
                    Drag::Cells { delta, copy: false, .. } if sel_c => st += delta,
                    Drag::Edge { id: e, delta, .. } if *e == id => ln = (ln + delta).max(1),
                    _ => {}
                }
                let x1 = v.fx(st as f32) - zoom * 0.5;
                let x2 = v.fx((st + ln) as f32) - zoom * 0.5;
                let cr = Rect::from_min_max(pos2(x1 + 0.5, tc.top() + 3.0), pos2(x2 - 0.5, tc.bottom() - 3.0));
                if cr.right() < tc.left() || cr.left() > tc.right() {
                    hits.cells.push(DrawnCell { id, rect: cr, locked: row.locked, start, len });
                    continue;
                }
                clip_rows.rect(cr, 3.0, dim(anim::CLIP_FILL), Stroke::new(1.0, dim(with_alpha(anim::CLIP, 90))), StrokeKind::Inside);
                if cr.width() > 10.0 {
                    clip_rows.circle_filled(pos2(cr.left() + 5.5, cr.center().y), 2.5, dim(anim::CLIP));
                }
                if sel_c {
                    clip_rows.rect_stroke(cr.expand(1.0), 3.0, Stroke::new(1.5, t.accent), StrokeKind::Outside);
                }
                if let Drag::Cells { delta, copy: true, .. } = &a.drag
                    && sel_c
                {
                    let ghost = cr.translate(vec2(*delta as f32 * zoom, 0.0));
                    clip_rows.rect_stroke(ghost, 3.0, Stroke::new(1.0, t.accent), StrokeKind::Inside);
                }
                hits.cells.push(DrawnCell { id, rect: cr, locked: row.locked, start, len });
            }
        }
        None => {
            // Keys of every property, as small marks, when folded.
            if !row_open(a, row) || row.tracks.is_empty() {
                let mut frames: Vec<u32> = row.tracks.iter().flat_map(|tr| tr.keys.iter().map(|k| k.frame)).collect();
                frames.sort_unstable();
                frames.dedup();
                for f in frames {
                    let c = pos2(v.fx(f as f32), tc.center().y);
                    if tc.x_range().contains(c.x) {
                        clip_rows.add(Shape::convex_polygon(
                            vec![c + vec2(0.0, -3.0), c + vec2(3.0, 0.0), c + vec2(0.0, 3.0), c + vec2(-3.0, 0.0)],
                            dim(t.text_faint),
                            Stroke::NONE,
                        ));
                    }
                }
            }
        }
        Some(j) => {
            let tr = row.tracks.get(j)?;
            // Spans between keys.
            for w in tr.keys.windows(2) {
                let (x1, x2) = (v.fx(w[0].frame as f32).max(tc.left()), v.fx(w[1].frame as f32).min(tc.right()));
                if x2 > x1 {
                    clip_rows.rect_filled(Rect::from_min_max(pos2(x1, tc.center().y - 1.0), pos2(x2, tc.center().y + 1.0)), 0.0, dim(anim::KEY_SPAN));
                }
            }
            for (k, key) in tr.keys.iter().enumerate() {
                let at = pos2(v.fx(key.frame as f32), tc.center().y);
                if !(tc.left() - 8.0..=tc.right() + 8.0).contains(&at.x) {
                    continue;
                }
                let kr = KeyRef { layer: row.id.0, prop: tr.prop, frame: key.frame };
                let mut shown = at;
                if let Drag::Keys { delta, .. } = a.drag
                    && a.sel.contains(&kr)
                {
                    shown.x += delta as f32 * zoom;
                }
                let prev_hold = k.checked_sub(1).and_then(|p| tr.keys.get(p)).is_some_and(|p| p.hold);
                let fill = if a.sel.contains(&kr) { KEY } else { t.icon };
                paint_key(clip_rows, shown, key, prev_hold, dim(fill));
                hits.keys.push(Drawn { key: kr, at, locked: row.locked });
            }
        }
    }
    Some(())
}

/// Outside Start..End is darker; the ruler's ticks and range handles; a drag in the ruler scrubs,
/// the range edges move Start and End, right-click sets them.
fn ruler_and_range(a: &mut AnimUi, painter: &egui::Painter, snap: &Snap, v: &View, ruler_resp: &egui::Response, pointer: Option<Pos2>, acts: &mut Vec<(String, Value)>) {
    let t = &v.t;
    let (area, ruler, rows_rect, track_left, zoom, sx) = (v.area, v.ruler, v.rows_rect, v.track_left, v.zoom, v.sx);
    let (xs, xe) = (v.fx(snap.ws as f32) - zoom * 0.5, v.fx(snap.we as f32) - zoom * 0.5);
    let shade = anim::OUT_OF_RANGE;
    let dark = painter.with_clip_rect(Rect::from_min_max(pos2(track_left, area.top()), pos2(rows_rect.right(), rows_rect.bottom())));
    if xs > track_left {
        dark.rect_filled(Rect::from_min_max(pos2(track_left, area.top()), pos2(xs, rows_rect.bottom())), 0.0, shade);
    }
    if xe < rows_rect.right() {
        dark.rect_filled(Rect::from_min_max(pos2(xe, area.top()), pos2(rows_rect.right(), rows_rect.bottom())), 0.0, shade);
    }
    // Ruler ticks.
    let ruler_track = Rect::from_min_max(pos2(track_left, ruler.top()), pos2(rows_rect.right(), ruler.bottom()));
    let ruler_p = painter.with_clip_rect(ruler_track);
    let step = tick_step(zoom);
    let first = ((sx.max(0.0) as usize) / step) * step;
    let mut f = first;
    while (f as f32) < sx + v.view_frames + 1.0 && f < 2_000_000 {
        let x = v.fx(f as f32);
        ruler_p.vline(x, (ruler.bottom() - 8.0)..=ruler.bottom(), Stroke::new(1.0, t.field_border));
        ruler_p.text(pos2(x + 3.0, ruler.bottom() - 9.0), Align2::LEFT_BOTTOM, f.to_string(), theme::mono(10.0), t.text_faint);
        let minor = step / 5;
        if minor >= 1 && zoom * minor as f32 >= 6.0 {
            for m in 1..5 {
                let xm = v.fx((f + m * minor) as f32);
                ruler_p.vline(xm, (ruler.bottom() - 4.0)..=ruler.bottom(), Stroke::new(1.0, t.separator));
            }
        }
        f += step;
    }
    for (x, end) in [(xs, false), (xe, true)] {
        let hot = ruler_resp.hover_pos().is_some_and(|p| (p.x - x).abs() <= 5.0) || a.drag == (Drag::Range { end });
        let col = if hot { t.text } else { t.text_dim };
        ruler_p.vline(x, ruler.y_range(), Stroke::new(2.0, col));
        let flag = if end {
            Rect::from_min_max(pos2(x - 6.0, ruler.top()), pos2(x, ruler.top() + 6.0))
        } else {
            Rect::from_min_max(pos2(x, ruler.top()), pos2(x + 6.0, ruler.top() + 6.0))
        };
        ruler_p.rect_filled(flag, 0.0, col);
    }
    painter.hline(ruler.x_range(), ruler.bottom() - 0.5, Stroke::new(1.0, t.separator));
    painter.text(pos2(area.left() + 10.0, ruler.center().y), Align2::LEFT_CENTER, tl!("Layers"), theme::medium(11.0), t.text_faint);

    // Ruler: drag scrubs; the range edges move Start and End; right-click sets them.
    if ruler_resp.drag_started() || ruler_resp.clicked() {
        let near = ruler_resp.interact_pointer_pos().map(|p| ((p.x - xs).abs() <= 5.0, (p.x - xe).abs() <= 5.0));
        a.drag = match near {
            Some((true, _)) => Drag::Range { end: false },
            Some((_, true)) => Drag::Range { end: true },
            _ => Drag::Scrub,
        };
    }
    if let Some(p) = ruler_resp.interact_pointer_pos().filter(|_| ruler_resp.dragged() || ruler_resp.clicked() || ruler_resp.drag_started()) {
        let f = v.frame_at(p.x).max(0.0) as i64;
        match a.drag {
            Drag::Scrub if f != snap.current as i64 => acts.push(("timeline.setFrame".into(), json!({ "frame": f }))),
            Drag::Range { end: false } if f != snap.ws as i64 => acts.push(("hr.range".into(), json!({ "start": f }))),
            Drag::Range { end: true } if f != snap.we as i64 - 1 => acts.push(("hr.range".into(), json!({ "end": f }))),
            _ => {}
        }
    }
    if ruler_resp.drag_stopped() || (ruler_resp.clicked() && !ruler_resp.dragged()) {
        a.drag = Drag::None;
    }
    let ruler_frame = ruler_resp.interact_pointer_pos().or(pointer).map(|p| v.frame_at(p.x).max(0.0) as i64);
    ruler_resp.context_menu(|ui| {
        if let Some(f) = ruler_frame {
            if ui.button(tl!("Set Start Here")).clicked() {
                acts.push(("hr.range".into(), json!({ "start": f })));
                ui.close();
            }
            if ui.button(tl!("Set End Here")).clicked() {
                acts.push(("hr.range".into(), json!({ "end": f })));
                ui.close();
            }
        }
    });
}

/// The key nearest `p` within reach.
fn hit_key(hits: &Hits, p: Pos2) -> Option<&Drawn> {
    hits.keys.iter().filter(|d| (d.at.x - p.x).abs() <= 6.5 && (d.at.y - p.y).abs() <= 7.0).min_by(|a, b| (a.at.x - p.x).abs().total_cmp(&(b.at.x - p.x).abs()))
}

/// The drawing under `p`.
fn hit_cell(hits: &Hits, p: Pos2) -> Option<&DrawnCell> {
    hits.cells.iter().find(|c| c.rect.expand2(vec2(3.0, 0.0)).contains(p))
}

/// A press on the tracks. Keys: click selects, Shift-click toggles, Ctrl-click toggles linear,
/// drag moves. Drawings: click selects, Shift-click toggles, drag moves (Alt: copies), the right
/// edge sets the length. A drag on empty space draws a box; a click there moves the playhead.
fn key_input(a: &mut AnimUi, session: &photocraft_engine::Session, ctx: &egui::Context, resp: &egui::Response, v: &View, hits: &Hits, acts: &mut Vec<(String, Value)>) {
    let mods = ctx.input(|i| i.modifiers);
    let press = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten()).filter(|p| v.track_rect.contains(*p) && resp.hovered());
    let press_cell = press.and_then(|p| hit_cell(hits, p).map(|c| (p, c)));
    if let Some((p, c)) = press_cell {
        let at = v.frame_f(p.x);
        if c.locked {
            // fork(locks): the locked toast with Unlock, as everywhere else.
            crate::hr_lock_toast::refuse(session, LayerId(c.id));
        } else if (p.x - c.rect.right()).abs() <= 4.0 && !mods.shift {
            a.drag = Drag::Edge { id: c.id, start: c.start, len: c.len, from: at, delta: 0 };
        } else if mods.shift {
            if let Some(i) = a.sel_cells.iter().position(|x| *x == c.id) {
                a.sel_cells.remove(i);
            } else {
                a.sel_cells.push(c.id);
            }
        } else {
            if !a.sel_cells.contains(&c.id) {
                a.sel_cells = vec![c.id];
                a.sel.clear();
            }
            a.drag = Drag::Cells { from: at, delta: 0, copy: mods.alt };
        }
    }
    if let Some(p) = press.filter(|_| press_cell.is_none()) {
        match hit_key(hits, p) {
            Some(d) if d.locked => crate::hr_lock_toast::refuse(session, LayerId(d.key.layer)),
            Some(d) => {
                let k = d.key;
                if mods.command {
                    let keys = if a.sel.contains(&k) { a.sel.clone() } else { vec![k] };
                    let list: Vec<Value> = keys.iter().map(KeyRef::json).collect();
                    acts.push(("anim.setEasing".into(), json!({"keys": list, "type": "toggleLinear"})));
                } else if mods.shift {
                    if let Some(i) = a.sel.iter().position(|s| *s == k) {
                        a.sel.remove(i);
                    } else {
                        a.sel.push(k);
                    }
                } else {
                    if !a.sel.contains(&k) {
                        a.sel = vec![k];
                    }
                    a.drag = Drag::Keys { from: v.frame_f(p.x), delta: 0 };
                }
            }
            None => {
                let base = if mods.shift { a.sel.clone() } else { Vec::new() };
                if !mods.shift {
                    a.sel_cells.clear();
                }
                a.drag = Drag::Marquee { start: p, base };
            }
        }
    }
}

/// Follows a key, drawing, edge or box drag, and runs it on release.
fn finish_drags(a: &mut AnimUi, ctx: &egui::Context, mq: &egui::Painter, t: &Tokens, v: &View, hits: &Hits, acts: &mut Vec<(String, Value)>) {
    let (down, latest) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    let Some(p) = latest else { return };
    let delta_from = |from: f32| (v.frame_f(p.x) - from).round() as i64;
    match a.drag.clone() {
        Drag::Keys { from, .. } => {
            let delta = delta_from(from);
            a.drag = Drag::Keys { from, delta };
            if !down {
                if delta != 0 {
                    let keys: Vec<Value> = a.sel.iter().map(KeyRef::json).collect();
                    acts.push(("anim.moveKeys".into(), json!({"keys": keys, "delta": delta})));
                    a.sel = a.sel.iter().map(|k| KeyRef { frame: u32::try_from((i64::from(k.frame) + delta).max(0)).unwrap_or(0), ..*k }).collect();
                }
                a.drag = Drag::None;
            }
        }
        Drag::Cells { from, copy, .. } => {
            let delta = delta_from(from);
            a.drag = Drag::Cells { from, delta, copy };
            if !down {
                let moved: Vec<Value> = hits
                    .cells
                    .iter()
                    .filter(|c| a.sel_cells.contains(&c.id))
                    .map(|c| json!({"layer": c.id, "start": (i64::from(c.start) + delta).max(0), "len": c.len}))
                    .collect();
                if delta != 0 && !moved.is_empty() {
                    acts.push((if copy { "anim.copyCells" } else { "anim.setCells" }.into(), json!({ "cells": moved })));
                }
                a.drag = Drag::None;
            }
        }
        Drag::Edge { id, start, len, from, .. } => {
            let delta = delta_from(from);
            a.drag = Drag::Edge { id, start, len, from, delta };
            if !down {
                let n = (i64::from(len) + delta).max(1);
                if n != i64::from(len) {
                    acts.push(("anim.setCells".into(), json!({"cells": [{"layer": id, "start": start, "len": n}]})));
                }
                a.drag = Drag::None;
            }
        }
        Drag::Marquee { start, base } => {
            let moved = (p - start).length() >= 4.0;
            let bx = Rect::from_two_pos(start, p);
            if moved {
                let mut sel = base.clone();
                for d in hits.keys.iter().filter(|d| !d.locked && bx.contains(d.at)) {
                    if !sel.contains(&d.key) {
                        sel.push(d.key);
                    }
                }
                a.sel = sel;
                for c in hits.cells.iter().filter(|c| !c.locked && c.rect.intersects(bx)) {
                    if !a.sel_cells.contains(&c.id) {
                        a.sel_cells.push(c.id);
                    }
                }
                mq.rect(bx, 0.0, t.accent.gamma_multiply(0.12), Stroke::new(1.0, t.accent), StrokeKind::Inside);
            }
            if !down {
                if !moved {
                    a.sel = base;
                    let f = v.frame_at(start.x).max(0.0) as i64;
                    acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                }
                a.drag = Drag::None;
            }
        }
        _ => {}
    }
}

/// Right-click on the tracks: Copy to Playhead and Delete for selected drawings, easing and
/// Delete for selected keys. Also the resize cursor over a drawing's right edge.
fn key_menu(a: &mut AnimUi, ctx: &egui::Context, resp: &egui::Response, snap: &Snap, pointer: Option<Pos2>, hits: &Hits, acts: &mut Vec<(String, Value)>) {
    // Right-click on a key: easing and delete for the selected keys.
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        if let Some(d) = hit_key(hits, p).filter(|d| !d.locked)
            && !a.sel.contains(&d.key)
        {
            a.sel = vec![d.key];
            a.sel_cells.clear();
        } else if let Some(c) = hit_cell(hits, p).filter(|c| !c.locked)
            && !a.sel_cells.contains(&c.id)
        {
            a.sel_cells = vec![c.id];
            a.sel.clear();
        }
    }
    let sel = a.sel.clone();
    let sel_cells: Vec<&DrawnCell> = hits.cells.iter().filter(|c| a.sel_cells.contains(&c.id)).collect();
    let first = sel_cells.iter().map(|c| c.start).min().unwrap_or(0);
    let copy_here: Vec<Value> =
        sel_cells.iter().map(|c| json!({"layer": c.id, "start": (i64::from(c.start) - i64::from(first) + snap.current as i64).max(0), "len": c.len})).collect();
    let cell_ids: Vec<u64> = sel_cells.iter().map(|c| c.id).collect();
    // The cursor shows a drawing's right edge can be dragged.
    if let Some(p) = pointer
        && (matches!(a.drag, Drag::Edge { .. })
            || hits.cells.iter().any(|c| !c.locked && (p.x - c.rect.right()).abs() <= 4.0 && c.rect.y_range().contains(p.y)))
    {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    resp.context_menu(|ui| {
        if !cell_ids.is_empty() {
            if ui.button(tl!("Copy to Playhead")).clicked() {
                acts.push(("anim.copyCells".into(), json!({ "cells": copy_here.clone() })));
                ui.close();
            }
            if ui.add(egui::Button::new(tl!("Delete Drawings")).shortcut_text("Delete")).clicked() {
                acts.push(("anim.deleteCells".into(), json!({ "layers": cell_ids.clone() })));
                ui.close();
            }
            if sel.is_empty() {
                return;
            }
            ui.separator();
        }
        let has = !sel.is_empty();
        let list: Vec<Value> = sel.iter().map(KeyRef::json).collect();
        for (label, keys, kind) in [
            ("Easy Ease", "F9", "easyEase"),
            ("Easy Ease In", "Shift+F9", "easeIn"),
            ("Easy Ease Out", "Ctrl+Shift+F9", "easeOut"),
            ("Linear", "Ctrl+click", "linear"),
            ("Toggle Hold Keyframe", "Ctrl+Alt+H", "hold"),
        ] {
            if ui.add_enabled(has, egui::Button::new(crate::i18n::t(label)).shortcut_text(keys)).clicked() {
                acts.push(("anim.setEasing".into(), json!({"keys": list.clone(), "type": kind})));
                ui.close();
            }
        }
        ui.separator();
        if ui.add_enabled(has, egui::Button::new(tl!("Delete Keyframes")).shortcut_text("Delete")).clicked() {
            acts.push(("anim.deleteKeys".into(), json!({ "keys": list.clone() })));
            ui.close();
        }
    });
}

/// The playhead: a line over the rows and a badge in the ruler (dragging it scrubs too).
fn playhead(painter: &egui::Painter, t: &Tokens, snap: &Snap, v: &View) {
    let px = v.fx(snap.current as f32);
    if px >= v.track_left && px <= v.rows_rect.right() {
        let ph = painter.with_clip_rect(Rect::from_min_max(pos2(v.track_left, v.area.top()), pos2(v.rows_rect.right(), v.rows_rect.bottom())));
        ph.vline(px, v.ruler.top()..=v.rows_rect.bottom(), Stroke::new(1.0, t.accent));
        let badge = Rect::from_center_size(pos2(px, v.ruler.top() + 11.0), vec2(32.0, 18.0));
        ph.rect_filled(badge, 4.0, t.accent);
        ph.text(badge.center(), Align2::CENTER_CENTER, snap.current.to_string(), theme::mono(10.0), anim::ON_ACCENT);
    }
}

fn scrollbars(a: &mut AnimUi, ui: &mut Ui, (rows_rect, track_left): (Rect, f32), (total_frames, content_h): (f32, f32)) {
    let t = Tokens::get(ui.ctx());
    let view_frames = a.track_w / a.zoom;
    // fork(animation): the bars show only while the pointer is over the timeline (or one is dragged), and
    // fade in and out (Magnus 2026-12-08).
    let whole = Rect::from_min_max(pos2(rows_rect.left(), rows_rect.top() - RULER_H), rows_rect.max + vec2(BAR, BAR));
    let shown = ui.rect_contains_pointer(whole) || matches!(a.drag, Drag::HBar { .. } | Drag::VBar { .. });
    let fade = ui.ctx().animate_bool_with_time(egui::Id::unique("hr-anim-bars"), shown, 0.15);
    let tint = |hot: bool| (if hot { t.text_faint } else { t.field_border }).gamma_multiply(fade);
    // Horizontal.
    let hb = Rect::from_min_max(pos2(track_left, rows_rect.bottom()), pos2(rows_rect.right(), rows_rect.bottom() + BAR));
    let span = total_frames + 2.0;
    let frac_w = (view_frames / span).clamp(0.05, 1.0);
    let frac_x = ((a.scroll_x + 2.0) / span).clamp(0.0, 1.0 - frac_w);
    let thumb = Rect::from_min_size(pos2(hb.left() + frac_x * hb.width(), hb.top() + 1.0), vec2(frac_w * hb.width(), BAR - 2.0));
    let hr = ui.interact(hb, egui::Id::unique("hr-anim-hbar"), Sense::drag());
    if hr.drag_started()
        && let Some(p) = hr.interact_pointer_pos()
    {
        a.drag = Drag::HBar { grab: if thumb.contains(p) { p.x - thumb.left() } else { thumb.width() / 2.0 } };
    }
    if let (Drag::HBar { grab }, Some(p)) = (a.drag.clone(), hr.interact_pointer_pos()) {
        let fx = ((p.x - grab - hb.left()) / hb.width()).clamp(0.0, 1.0 - frac_w);
        a.scroll_x = fx * span - 2.0;
        if hr.drag_stopped() {
            a.drag = Drag::None;
        }
    }
    let hot = hr.hovered() || matches!(a.drag, Drag::HBar { .. });
    if frac_w < 1.0 {
        ui.painter().rect_filled(thumb, 3.0, tint(hot));
    }
    // Vertical.
    let vb = Rect::from_min_max(pos2(rows_rect.right(), rows_rect.top()), pos2(rows_rect.right() + BAR, rows_rect.bottom()));
    if content_h > rows_rect.height() {
        let frac_h = (rows_rect.height() / content_h).clamp(0.08, 1.0);
        let max_y = content_h - rows_rect.height();
        let frac_y = (a.scroll_y / max_y).clamp(0.0, 1.0) * (1.0 - frac_h);
        let thumb = Rect::from_min_size(pos2(vb.left() + 1.0, vb.top() + frac_y * vb.height()), vec2(BAR - 2.0, frac_h * vb.height()));
        let vr = ui.interact(vb, egui::Id::unique("hr-anim-vbar"), Sense::drag());
        if vr.drag_started()
            && let Some(p) = vr.interact_pointer_pos()
        {
            a.drag = Drag::VBar { grab: if thumb.contains(p) { p.y - thumb.top() } else { thumb.height() / 2.0 } };
        }
        if let (Drag::VBar { grab }, Some(p)) = (a.drag.clone(), vr.interact_pointer_pos()) {
            let fy = ((p.y - grab - vb.top()) / vb.height()).clamp(0.0, 1.0 - frac_h);
            a.scroll_y = if frac_h < 1.0 { fy / (1.0 - frac_h) * max_y } else { 0.0 };
            if vr.drag_stopped() {
                a.drag = Drag::None;
            }
        }
        let hot = vr.hovered() || matches!(a.drag, Drag::VBar { .. });
        ui.painter().rect_filled(thumb, 3.0, tint(hot));
    }
}

/// A keyframe drawn like After Effects': each half shows its side's interpolation (a half
/// diamond for linear, an hourglass half for ease, a half square for hold).
fn paint_key(p: &egui::Painter, c: Pos2, key: &HrKey, prev_hold: bool, fill: Color32) {
    let stroke = Stroke::new(0.9, anim::KEY_OUTLINE);
    let left: Vec<Pos2> = if prev_hold {
        vec![pos2(0.0, -5.5), pos2(-5.5, -5.5), pos2(-5.5, 5.5), pos2(0.0, 5.5)]
    } else if key.in_linear() {
        vec![pos2(0.0, -6.0), pos2(-6.0, 0.0), pos2(0.0, 6.0)]
    } else {
        vec![pos2(0.0, -1.6), pos2(-5.0, -6.0), pos2(-5.0, 6.0), pos2(0.0, 1.6)]
    };
    let right: Vec<Pos2> = if key.hold {
        vec![pos2(0.0, 5.5), pos2(5.5, 5.5), pos2(5.5, -5.5), pos2(0.0, -5.5)]
    } else if key.out_linear() {
        vec![pos2(0.0, 6.0), pos2(6.0, 0.0), pos2(0.0, -6.0)]
    } else {
        vec![pos2(0.0, 1.6), pos2(5.0, 6.0), pos2(5.0, -6.0), pos2(0.0, -1.6)]
    };
    let shift = |v: Vec<Pos2>| v.into_iter().map(|q| c + q.to_vec2()).collect::<Vec<_>>();
    let (l, r) = (shift(left), shift(right));
    p.add(Shape::convex_polygon(l.clone(), fill, Stroke::NONE));
    p.add(Shape::convex_polygon(r.clone(), fill, Stroke::NONE));
    let mut outline = l;
    outline.extend(r);
    p.add(Shape::closed_line(outline, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruler_steps_grow_with_zoom_out() {
        assert!(tick_step(60.0) <= tick_step(10.0));
        assert!(tick_step(10.0) <= tick_step(1.0));
        assert!(tick_step(0.01) >= 1000);
    }
}

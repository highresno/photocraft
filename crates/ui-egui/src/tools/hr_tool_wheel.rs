//! fork(toolbar): the tool wheel (UPSTREAM.md › Tool wheel). Holding its key (Q by default, Edit ›
//! Keyboard Shortcuts › Tool Wheel) opens a pie of the toolbar's slots around the pointer, Pixel or
//! Vector as the switch says. Move toward a tool and let go of the key to pick it; a slot with a
//! group opens its tools as an outer arc. A quick tap leaves the wheel open until a click picks a
//! tool, a click outside or Esc closes it, or the key is pressed again. The hub is a colour wheel
//! (hue and saturation) inside a brightness ring, with small foreground/background chips and a
//! swap button in the ring's gap. Preferences › Tools › Tool Wheel turns it off; Show Toolbar
//! brings the classic toolbar back.

use egui::{Color32, Mesh, Pos2, Rect, Sense, Shape, Stroke, Vec2, pos2, vec2};
use photocraft_color::convert::{hsb_to_rgb, rgb_to_hsb};
use serde_json::json;

use crate::PhotocraftApp;
use crate::state::Tool;
use crate::theme::Tokens;

/// The command whose key opens the wheel.
pub const COMMAND: &str = "tools.hrToolWheel";
/// Its default key, also in `shell_commands.rs`.
const DEFAULT_KEY: &str = "Q";

// Radii (points) at full size: hub, tool ring, group arc, colour disc and brightness ring.
const HUB: f32 = 104.0;
const R1: f32 = 112.0;
const R2: f32 = 182.0;
const R3: f32 = 190.0;
const R4: f32 = 240.0;
const GLASS: f32 = 190.0;
const DISC: f32 = 62.0;
const RA: f32 = 72.0;
const RB: f32 = 90.0;
/// The brightness ring starts at the lower left (dark) and runs clockwise to the lower right (light).
const RING_START: f32 = 135.0;
const RING_SWEEP: f32 = 270.0;
/// Degrees between sections and between slots.
const SECTION_GAP: f32 = 5.0;
const SLOT_GAP: f32 = 1.2;
/// A key press shorter than this, with the pointer still, leaves the wheel open.
const TAP_SECONDS: f64 = 0.25;
const OPEN_SECONDS: f64 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Disc,
    Ring,
}

#[derive(Clone, Debug)]
struct Wheel {
    center: Pos2,
    /// Where the pointer was when the key went down.
    origin: Pos2,
    opened_at: f64,
    /// Open while the key is held; false once a tap left it open.
    held: bool,
    /// The group whose tools show as the outer arc.
    sub_for: Option<usize>,
    edit_bg: bool,
    drag: Option<Drag>,
    /// Hue, saturation, brightness being edited (hue kept for greys), with the colour it made.
    hsb: [f32; 3],
    made: [f32; 3],
}

fn id() -> egui::Id {
    egui::Id::unique("hr-tool-wheel")
}

fn get(ctx: &egui::Context) -> Option<Wheel> {
    ctx.data(|d| d.get_temp::<Option<Wheel>>(id())).flatten()
}

fn put(ctx: &egui::Context, w: Option<Wheel>) {
    ctx.data_mut(|d| d.insert_temp(id(), w));
}

/// Preferences › Tools › Show Toolbar (on by default, saved as `showEdgeToolbar`). Unit tests
/// always see the toolbar: they drive its buttons (the Hand tool's double-click, flyouts).
pub fn show_toolbar(app: &PhotocraftApp) -> bool {
    cfg!(test) || app.session.prefs().tools.show_toolbar
}

/// Preferences › Tools › Tool Wheel.
pub fn enabled(app: &PhotocraftApp) -> bool {
    app.session.prefs().tools.tool_wheel
}

fn key(app: &PhotocraftApp) -> Option<egui::KeyboardShortcut> {
    crate::shortcuts::parse(app.session.prefs().shortcut(COMMAND, Some(DEFAULT_KEY))?)
}

/// The command: the key went down. Opens the wheel at the pointer, or closes a tapped-open one.
pub fn invoke(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !enabled(app) {
        return;
    }
    if let Some(w) = get(ctx) {
        // Auto-repeat of the held key keeps it open; a fresh press closes a tapped-open wheel.
        if !w.held {
            put(ctx, None);
        }
        return;
    }
    let screen = ctx.content_rect();
    let p = ctx.input(|i| i.pointer.latest_pos()).filter(|p| screen.contains(*p)).unwrap_or(screen.center());
    let m = R4 + 8.0;
    let center = pos2(clamp_mid(p.x, screen.left() + m, screen.right() - m), clamp_mid(p.y, screen.top() + m, screen.bottom() - m));
    let rgb = colour(app, false);
    let hsb = rgb_to_hsb(rgb);
    let now = ctx.input(|i| i.time);
    put(ctx, Some(Wheel { center, origin: p, opened_at: now, held: true, sub_for: None, edit_bg: false, drag: None, hsb, made: rgb }));
}

/// `v` clamped to `lo..=hi`, or the middle when the range is empty (a tiny window).
fn clamp_mid(v: f32, lo: f32, hi: f32) -> f32 {
    if lo > hi { (lo + hi) / 2.0 } else { v.clamp(lo, hi) }
}

fn colour(app: &PhotocraftApp, bg: bool) -> [f32; 3] {
    let c = if bg { app.session.tools.background } else { app.session.tools.foreground };
    [c[0], c[1], c[2]].map(|v| v.clamp(0.0, 1.0))
}

fn set_colour(app: &mut PhotocraftApp, ctx: &egui::Context, bg: bool, rgb: [f32; 3]) {
    let c = [rgb[0], rgb[1], rgb[2], 1.0];
    let gesture = crate::apply_color::gesture(ctx);
    if bg {
        app.session.tools.background = c;
        crate::apply_color::background_changed(app, gesture);
    } else if app.session.tools.foreground != c {
        app.session.tools.foreground = c;
        crate::apply_color::foreground_changed(app, gesture);
    }
}

fn swap(app: &mut PhotocraftApp) {
    if crate::hr_shape_paint::vector_context(app) {
        if let Err(e) = crate::hr_shape_paint::swap(app) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    } else if app.run("tools.swapColors", json!({})).is_ok() {
        crate::type_tool::foreground_changed(app);
    }
}

struct Slot {
    tools: Vec<Tool>,
    a1: f32,
    a2: f32,
}

impl Slot {
    fn mid(&self) -> f32 {
        (self.a1 + self.a2) / 2.0
    }
}

/// The toolbar's visible slots around the circle, the first centred at the top.
fn slots(app: &PhotocraftApp) -> Vec<Slot> {
    let sections = crate::panels::hr_vector_toolbar::visible(app);
    let n: usize = sections.iter().map(Vec::len).sum();
    if n == 0 {
        return Vec::new();
    }
    let gaps = sections.len() as f32 * SECTION_GAP + n.saturating_sub(sections.len()) as f32 * SLOT_GAP;
    let w = ((360.0 - gaps) / n as f32).max(1.0);
    let mut a = -90.0 - w / 2.0;
    let mut out = Vec::with_capacity(n);
    for (si, section) in sections.into_iter().enumerate() {
        for (k, (_, tools)) in section.into_iter().enumerate() {
            if k > 0 {
                a += SLOT_GAP;
            } else if si > 0 {
                a += SECTION_GAP;
            }
            out.push(Slot { tools, a1: a, a2: a + w });
            a += w;
        }
    }
    out
}

/// The outer arc of slot `s`'s group: start angle and width of each tool.
fn sub_span(s: &Slot) -> (f32, f32) {
    let k = s.tools.len() as f32;
    let w = ((s.a2 - s.a1) * 1.1).clamp(13.0, 17.0);
    let total = k * w + (k - 1.0).max(0.0) * SLOT_GAP;
    (s.mid() - total / 2.0, w)
}

/// The tool a pick of `slot` selects: the toolbar's own rule (active, else last used, else first).
fn slot_tool(app: &PhotocraftApp, slot: &[Tool]) -> Tool {
    crate::panels::toolbar::slot_tool(app.ui.tool, &app.ui.group_tools, slot)
}

/// Angle difference `a - b` folded into -180..180.
fn delta(a: f32, b: f32) -> f32 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

fn polar(c: Pos2, r: f32, deg: f32) -> Pos2 {
    let a = deg.to_radians();
    c + vec2(a.cos(), a.sin()) * r
}

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    None,
    Slot(usize),
    Sub(usize, usize),
    Outside,
}

fn hit(w: &Wheel, slots: &[Slot], p: Pos2, k: f32) -> Hit {
    let d = p - w.center;
    let r = d.length() / k.max(0.01);
    if r < R1 - 8.0 {
        return Hit::None;
    }
    let a = d.y.atan2(d.x).to_degrees();
    if let Some(i) = w.sub_for
        && let Some(s) = slots.get(i)
        && s.tools.len() > 1
        && (R2 + 2.0..=R4 + 30.0).contains(&r)
    {
        let (start, sw) = sub_span(s);
        let off = delta(a, start).rem_euclid(360.0);
        let step = sw + SLOT_GAP;
        let total = s.tools.len() as f32 * step;
        if off <= total {
            let j = ((off / step) as usize).min(s.tools.len() - 1);
            return Hit::Sub(i, j);
        }
    }
    if !w.held && r > R2 + 24.0 {
        return Hit::Outside;
    }
    let near = slots.iter().enumerate().min_by(|(_, x), (_, y)| delta(a, x.mid()).abs().total_cmp(&delta(a, y.mid()).abs())).map(|(i, _)| i);
    near.map_or(Hit::None, Hit::Slot)
}

/// Run every frame: show the wheel when open, and close it when its key comes up.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    // The toolbar's chips keep the Fill and Stroke chips in step; without the toolbar, do it here.
    if !show_toolbar(app) || app.ui.panels.hr_focus {
        crate::hr_shape_paint::sync(app, ctx);
    }
    let Some(mut w) = get(ctx) else { return };
    if !enabled(app) {
        put(ctx, None);
        return;
    }
    let slots = slots(app);
    let now = ctx.input(|i| i.time);
    let open = ((now - w.opened_at) / OPEN_SECONDS).clamp(0.0, 1.0) as f32;
    if open < 1.0 {
        ctx.request_repaint();
    }
    let ease = 1.0 - (1.0 - open).powi(3);
    let k = 0.9 + 0.1 * ease;
    let pointer = ctx.input(|i| i.pointer.latest_pos());
    let modes = mode_rects(w.center, k);
    let on_modes = pointer.is_some_and(|p| modes[0].union(modes[2]).expand(2.0).contains(p));
    let mut here = pointer.map_or(Hit::None, |p| hit(&w, &slots, p, k));
    if let Hit::Slot(i) = here {
        w.sub_for = slots.get(i).filter(|s| s.tools.len() > 1).map(|_| i);
        here = pointer.map_or(here, |p| hit(&w, &slots, p, k));
    }
    // The Pixel | Vector switch above the wheel is no tool.
    if on_modes {
        here = Hit::None;
    }
    // Esc closes without picking.
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        put(ctx, None);
        return;
    }
    let pick = |app: &mut PhotocraftApp, h: Hit| match h {
        Hit::Slot(i) => slots.get(i).map(|s| slot_tool(app, &s.tools)),
        Hit::Sub(i, j) => slots.get(i).and_then(|s| s.tools.get(j)).copied(),
        _ => None,
    };
    // The key came up: a quick tap with the pointer still leaves it open, otherwise pick and close.
    if w.held {
        let down = key(app).is_some_and(|sc| ctx.input(|i| i.key_down(sc.logical_key)));
        if !down {
            let moved = pointer.is_some_and(|p| (p - w.origin).length() > 8.0);
            if now - w.opened_at < TAP_SECONDS && !moved && w.drag.is_none() {
                w.held = false;
            } else {
                if let Some(t) = pick(app, here) {
                    crate::tool_memory::select(app, t);
                }
                put(ctx, None);
                return;
            }
        }
    }
    let screen = ctx.content_rect();
    let mut close = false;
    let t = Tokens::get(ctx);
    egui::Area::new(id().with("area")).order(egui::Order::Foreground).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        // Covers the window, so the canvas under the wheel gets no clicks while it is open.
        let cover = ui.interact(screen, id().with("cover"), Sense::click_and_drag());
        cover.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Menu, true, tl!("Tool Wheel")));
        let p = ui.painter().clone();
        let c = w.center;
        paint_tools(app, ui, &t, &w, &slots, here, (k, ease));
        // Colour hub.
        let (pressed, down, released) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released()));
        let chips = chip_rects(c, k);
        if pressed && let Some(pp) = pointer {
            let r = (pp - c).length() / k;
            let a = (pp - c).y.atan2((pp - c).x).to_degrees();
            if on_modes {
                // Pixel | Vector above the wheel: the same switch as the title bar's.
                // fork(toolbar, animation): the nearest of Pixel | Vector | Animation.
                let pick =
                    modes.iter().enumerate().min_by(|a, b| (a.1.center().x - pp.x).abs().total_cmp(&(b.1.center().x - pp.x).abs())).map_or(0, |(i, _)| i);
                if let Some(m) = crate::panels::hr_anim::Mode::ALL.get(pick) {
                    crate::panels::hr_anim::set_mode(app, *m);
                }
                w.sub_for = None;
                ctx.request_repaint();
            } else if chips.2.contains(pp) {
                swap(app);
                let rgb = colour(app, w.edit_bg);
                w.hsb = rgb_to_hsb(rgb);
                w.made = rgb;
            } else if chips.0.contains(pp) || chips.1.contains(pp) {
                w.edit_bg = chips.1.contains(pp) && !chips.0.contains(pp);
                let rgb = colour(app, w.edit_bg);
                w.hsb = rgb_to_hsb(rgb);
                w.made = rgb;
            } else if r <= DISC + 4.0 {
                w.drag = Some(Drag::Disc);
            } else if (RA - 6.0..=RB + 8.0).contains(&r) && (a - RING_START).rem_euclid(360.0) <= RING_SWEEP + 8.0 {
                w.drag = Some(Drag::Ring);
            } else if !w.held && here != Hit::None {
                if let Some(tool) = pick(app, here) {
                    crate::tool_memory::select(app, tool);
                }
                close = true;
            }
        }
        // A double-click on a chip opens the colour picker for it (at the pointer) and closes the wheel.
        let double = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary));
        if double && let Some(pp) = pointer.filter(|pp| chips.0.contains(*pp) || chips.1.contains(*pp)) {
            let bg_chip = chips.1.contains(pp) && !chips.0.contains(pp);
            crate::color_picker_ui::open(app, if bg_chip { "background" } else { "foreground" });
            close = true;
        }
        if let (Some(drag), true, Some(pp)) = (w.drag, down, pointer) {
            let d = (pp - c) / k;
            let a = d.y.atan2(d.x).to_degrees().rem_euclid(360.0);
            match drag {
                Drag::Disc => {
                    w.hsb[0] = a;
                    w.hsb[1] = (d.length() / DISC).clamp(0.0, 1.0);
                }
                Drag::Ring => {
                    let mut off = (a - RING_START).rem_euclid(360.0);
                    if off > RING_SWEEP {
                        off = if off > RING_SWEEP + (360.0 - RING_SWEEP) / 2.0 { 0.0 } else { RING_SWEEP };
                    }
                    w.hsb[2] = off / RING_SWEEP;
                }
            }
            let rgb = hsb_to_rgb(w.hsb);
            if rgb != w.made {
                w.made = rgb;
                set_colour(app, ctx, w.edit_bg, rgb);
            }
        }
        if released || !down {
            w.drag = None;
        }
        // Someone else changed the colour (X, D, the Color panel): follow it.
        let now_rgb = colour(app, w.edit_bg);
        if w.drag.is_none() && crate::color_picker_ui::hex(now_rgb) != crate::color_picker_ui::hex(w.made) {
            w.hsb = rgb_to_hsb(now_rgb);
            w.made = now_rgb;
        }
        paint_hub(app, &p, &t, &w, k, ease, chips);
        paint_modes(app, &p, &t, modes, pointer, ease);
    });
    put(ctx, if close { None } else { Some(w) });
}

/// The Pixel and Vector halves of the switch centred above the wheel (as the name is below it).
fn mode_rects(c: Pos2, k: f32) -> [Rect; 3] {
    // fork(toolbar, animation): Pixel | Vector | Animation (UPSTREAM.md › Animation mode).
    let widths = [58.0, 64.0, 88.0];
    let h = 24.0;
    let total: f32 = widths.iter().sum();
    let mid = c - vec2(0.0, (R4 + 22.0) * k);
    let mut x = mid.x - total / 2.0;
    widths.map(|w| {
        let r = Rect::from_min_size(pos2(x, mid.y - h / 2.0), vec2(w, h));
        x += w;
        r
    })
}

fn paint_modes(app: &PhotocraftApp, p: &egui::Painter, t: &Tokens, rects: [Rect; 3], pointer: Option<Pos2>, ease: f32) {
    let all = rects[0].union(rects[2]).expand(3.0);
    p.rect(all, all.height() / 2.0, alpha(t.chrome, 0.94 * ease), Stroke::new(1.0, alpha(t.card_border, ease)), egui::StrokeKind::Inside);
    let now = crate::panels::hr_anim::mode(app);
    for (r, m) in rects.into_iter().zip(crate::panels::hr_anim::Mode::ALL) {
        let on = m == now;
        let label = m.label();
        let hot = pointer.is_some_and(|q| r.contains(q));
        if on {
            p.rect_filled(r, r.height() / 2.0, alpha(t.accent, ease));
        } else if hot {
            p.rect_filled(r, r.height() / 2.0, alpha(t.hover, ease));
        }
        let ink = if on {
            Color32::WHITE
        } else if hot {
            t.text
        } else {
            t.text_dim
        };
        p.text(r.center(), egui::Align2::CENTER_CENTER, tl!(label), egui::FontId::proportional(13.0), alpha(ink, ease));
    }
}

/// Foreground chip, background chip and swap button, in the brightness ring's gap.
fn chip_rects(c: Pos2, k: f32) -> (Rect, Rect, Rect) {
    let at = |x: f32, y: f32, s: f32| Rect::from_min_size(c + vec2(x, y) * k, Vec2::splat(s * k));
    (at(-24.0, 68.0, 20.0), at(-12.0, 78.0, 20.0), at(8.0, 66.0, 22.0))
}

fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// An annular wedge from `a1` to `a2` degrees between radii `r1` and `r2`.
fn wedge(c: Pos2, r1: f32, r2: f32, a1: f32, a2: f32, fill: Color32, stroke: Stroke) -> Vec<Shape> {
    let n = (((a2 - a1).abs() / 3.0).ceil() as usize).max(2);
    let outer: Vec<Pos2> = (0..=n).map(|i| polar(c, r2, a1 + (a2 - a1) * i as f32 / n as f32)).collect();
    let inner: Vec<Pos2> = (0..=n).map(|i| polar(c, r1, a1 + (a2 - a1) * i as f32 / n as f32)).collect();
    let mut mesh = Mesh::default();
    for i in 0..=n {
        mesh.colored_vertex(outer[i], fill);
        mesh.colored_vertex(inner[i], fill);
    }
    for i in 0..n as u32 {
        let b = i * 2;
        mesh.add_triangle(b, b + 1, b + 2);
        mesh.add_triangle(b + 1, b + 3, b + 2);
    }
    let mut shapes = vec![Shape::mesh(mesh)];
    if stroke.width > 0.0 {
        let mut ring = outer;
        ring.extend(inner.into_iter().rev());
        shapes.push(Shape::closed_line(ring, stroke));
    }
    shapes
}

fn paint_tools(app: &PhotocraftApp, ui: &egui::Ui, t: &Tokens, w: &Wheel, slots: &[Slot], here: Hit, (k, ease): (f32, f32)) {
    let p = ui.painter();
    let c = w.center;
    // Soft shadow, then the glass disc.
    for (i, a) in [(14.0, 0.05), (9.0, 0.08), (5.0, 0.10)] {
        p.circle_filled(c + vec2(0.0, 6.0), (GLASS + i) * k, Color32::from_black_alpha((a * 255.0 * ease) as u8));
    }
    p.circle(c, GLASS * k, alpha(t.chrome, 0.94 * ease), Stroke::new(1.0, alpha(Color32::from_white_alpha(18), ease)));
    let cur = app.ui.tool;
    for (i, s) in slots.iter().enumerate() {
        let on = s.tools.contains(&cur);
        let hot = here == Hit::Slot(i) || matches!(here, Hit::Sub(j, _) if j == i);
        let (fill, stroke) = if on {
            (t.accent_soft, Stroke::new(1.0, alpha(t.accent_border, ease)))
        } else if hot {
            (t.hover, Stroke::NONE)
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        p.extend(wedge(c, R1 * k, R2 * k, s.a1, s.a2, alpha(fill, ease), stroke));
        let tint = if on {
            t.accent_text
        } else if hot {
            t.text
        } else {
            t.icon
        };
        // As the toolbar slot: the active tool's own icon while it is active, else the standard one.
        let shown = if on { cur } else { s.tools.first().copied().unwrap_or(cur) };
        paint_icon(ui, shown, polar(c, (R1 + R2) / 2.0 * k, s.mid()), 24.0 * k, alpha(tint, ease));
        if s.tools.len() > 1 {
            p.circle_filled(polar(c, (R2 - 7.0) * k, s.mid()), 2.0 * k, alpha(t.text_faint, ease));
        }
    }
    // The open group's tools as an outer arc.
    if let Some(i) = w.sub_for
        && let Some(s) = slots.get(i)
        && s.tools.len() > 1
    {
        let (start, sw) = sub_span(s);
        let mut a = start;
        for (j, &tool) in s.tools.iter().enumerate() {
            let on = tool == cur;
            let hot = here == Hit::Sub(i, j);
            let fill = if hot && !on { t.hover } else { t.card };
            let stroke = Stroke::new(1.0, alpha(if on { t.accent_border } else { t.card_border }, ease));
            p.extend(wedge(c, R3 * k, R4 * k, a, a + sw, alpha(fill, ease), stroke));
            if on {
                p.extend(wedge(c, R3 * k, R4 * k, a, a + sw, alpha(t.accent_soft, ease), Stroke::NONE));
            }
            let tint = if on {
                t.accent_text
            } else if hot {
                t.text
            } else {
                t.icon
            };
            paint_icon(ui, tool, polar(c, (R3 + R4) / 2.0 * k, a + sw / 2.0), 21.0 * k, alpha(tint, ease));
            a += sw + SLOT_GAP;
        }
    }
    // The name of the tool under the pointer (else the current one), below the wheel.
    let named = match here {
        // The tool a release here picks, so the name never promises another one.
        Hit::Slot(i) => slots.get(i).map(|s| slot_tool(app, &s.tools)),
        Hit::Sub(i, j) => slots.get(i).and_then(|s| s.tools.get(j)).copied(),
        _ => None,
    }
    .unwrap_or(cur);
    let mut text = tl!(named.label()).to_string();
    if let Some(sc) = crate::tool_shortcuts::shortcut(app, named) {
        text = format!("{text}   {}", crate::shortcuts::pretty(&sc));
    }
    let font = egui::FontId::proportional(13.0);
    let galley = p.layout_no_wrap(text, font, alpha(t.text, ease));
    let pill = Rect::from_center_size(c + vec2(0.0, (R4 + 22.0) * k), galley.size() + vec2(20.0, 10.0));
    p.rect(pill, 6.0, alpha(t.chrome, 0.94 * ease), Stroke::new(1.0, alpha(t.card_border, ease)), egui::StrokeKind::Inside);
    p.galley(pill.center() - galley.size() / 2.0, galley, t.text);
}

fn paint_icon(ui: &egui::Ui, tool: Tool, at: Pos2, size: f32, tint: Color32) {
    let r = Rect::from_center_size(at, Vec2::splat(size));
    egui::Image::new(crate::icons::toolbar_source(crate::icons::tool_icon(tool))).tint(tint).paint_at(ui, r);
}

fn c32(rgb: [f32; 3]) -> Color32 {
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

fn paint_hub(app: &PhotocraftApp, p: &egui::Painter, t: &Tokens, w: &Wheel, k: f32, ease: f32, (fg, bg, sw): (Rect, Rect, Rect)) {
    let c = w.center;
    let [h, s, v] = w.hsb;
    p.circle(c, HUB * k, alpha(t.card, ease), Stroke::new(1.0, alpha(t.card_border, ease)));
    // Hue around, saturation outwards, at the current brightness: a fan with a grey centre.
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, alpha(c32(hsb_to_rgb([0.0, 0.0, v])), ease));
    let n = 90u32;
    for i in 0..=n {
        let a = i as f32 * 360.0 / n as f32;
        mesh.colored_vertex(polar(c, DISC * k, a), alpha(c32(hsb_to_rgb([a, 1.0, v])), ease));
    }
    for i in 0..n {
        mesh.add_triangle(0, i + 1, i + 2);
    }
    p.add(Shape::mesh(mesh));
    p.circle_stroke(c, DISC * k + 0.5, Stroke::new(1.0, alpha(Color32::from_white_alpha(30), ease)));
    // Brightness ring: this hue and saturation from black to full.
    let mut ring = Mesh::default();
    let m = 90u32;
    for i in 0..=m {
        let f = i as f32 / m as f32;
        let a = RING_START + f * RING_SWEEP;
        let col = alpha(c32(hsb_to_rgb([h, s, f])), ease);
        ring.colored_vertex(polar(c, RB * k, a), col);
        ring.colored_vertex(polar(c, RA * k, a), col);
    }
    for i in 0..m {
        let b = i * 2;
        ring.add_triangle(b, b + 1, b + 2);
        ring.add_triangle(b + 1, b + 3, b + 2);
    }
    p.add(Shape::mesh(ring));
    let col = c32(hsb_to_rgb(w.hsb));
    knob(p, polar(c, s * DISC * k, h), 7.0 * k, col, ease);
    knob(p, polar(c, (RA + RB) / 2.0 * k, RING_START + v * RING_SWEEP), 10.0 * k, col, ease);
    // The chips: background under foreground; the one being edited ringed in the accent.
    for (r, bg_chip) in [(bg, true), (fg, false)] {
        p.rect_filled(r, 4.0, alpha(c32(colour(app, bg_chip)), ease));
        p.rect_stroke(r, 4.0, Stroke::new(1.5, alpha(Color32::WHITE, ease)), egui::StrokeKind::Inside);
        let ring = if w.edit_bg == bg_chip { Stroke::new(2.0, alpha(t.accent, ease)) } else { Stroke::new(1.0, alpha(Color32::from_black_alpha(160), ease)) };
        p.rect_stroke(r.expand(1.0), 5.0, ring, egui::StrokeKind::Outside);
    }
    let pointer = p.ctx().input(|i| i.pointer.latest_pos());
    let hot = pointer.is_some_and(|q| sw.contains(q));
    if hot {
        p.rect_filled(sw, 5.0, alpha(t.hover, ease));
    }
    let ink = if hot { t.text } else { t.icon };
    crate::widgets::swap_arrow::paint(p, sw.center() - vec2(6.5, 6.5), alpha(ink, ease));
}

fn knob(p: &egui::Painter, at: Pos2, r: f32, fill: Color32, ease: f32) {
    p.circle_filled(at, r, alpha(fill, ease));
    p.circle_stroke(at, r, Stroke::new(2.5, alpha(Color32::WHITE, ease)));
    p.circle_stroke(at, r + 1.8, Stroke::new(1.0, alpha(Color32::from_black_alpha(150), ease)));
}

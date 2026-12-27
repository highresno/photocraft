//! fork(toolbar): the Pixel | Vector switch (UPSTREAM.md › Pixel / Vector toolbar switch), drawn one way wherever it shows: in the title bar and above the tool wheel. A capsule, text
//! only, an accent pill on the active side, a soft fill on the hovered one.

use egui::{Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::PhotocraftApp;
use crate::theme::{self, Tokens};

/// The two sides of the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Pixel,
    Vector,
}

impl Mode {
    pub(crate) const ALL: [Mode; 2] = [Mode::Pixel, Mode::Vector];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::Pixel => "Pixel",
            Mode::Vector => "Vector",
        }
    }

    /// The shell command that switches to this mode, so Search and shortcuts reach it (UPSTREAM.md ›
    /// Every feature in Search).
    pub(crate) fn command(self) -> &'static str {
        match self {
            Mode::Pixel => "view.hrPixelMode",
            Mode::Vector => "view.hrVectorMode",
        }
    }

    /// The mode command `id` switches to.
    pub(crate) fn from_command(id: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.command() == id)
    }

    pub(crate) fn tip(self) -> &'static str {
        match self {
            Mode::Pixel => "Pixel tools in the toolbar",
            Mode::Vector => "Vector tools in the toolbar",
        }
    }
}

pub(crate) fn mode(app: &PhotocraftApp) -> Mode {
    if app.ui.tool_options.hr_vector_toolbar { Mode::Vector } else { Mode::Pixel }
}

pub(crate) fn set_mode(app: &mut PhotocraftApp, m: Mode) {
    super::hr_vector_toolbar::set_mode(app, m == Mode::Vector);
}

/// Most the switch can be wide, for the title bar to leave room for it.
pub(crate) const SWITCH_W: f32 = 150.0;
/// Room left and right of a side's label.
const PAD: f32 = 13.0;
/// Gap between the capsule's edge and the pill.
const INSET: f32 = 2.0;

fn font() -> egui::FontId {
    theme::medium(12.5)
}

fn ink_w(g: &egui::Galley) -> f32 {
    if g.mesh_bounds.is_positive() { g.mesh_bounds.width() } else { g.size().x }
}

/// Width of each side: its label and the padding around it.
pub(crate) fn widths(ctx: &egui::Context) -> [f32; 2] {
    Mode::ALL.map(|m| ctx.fonts_mut(|f| (PAD + ink_w(&f.layout_no_wrap(tl!(m.label()).to_string(), font(), Color32::WHITE)) + PAD).round()))
}

/// The two sides in a row from `left`, `h` tall, centred on `cy`.
pub(crate) fn sides(left: f32, cy: f32, h: f32, widths: [f32; 2]) -> [Rect; 2] {
    let mut x = left;
    widths.map(|w| {
        let r = Rect::from_min_size(pos2(x, cy - h / 2.0), vec2(w, h));
        x += w;
        r
    })
}

/// The capsule around `sides`, the pill at `pill` (where it is in its slide), and the labels.
/// `hot` is the hovered side; `fade` fades everything (the tool wheel opening).
pub(crate) fn paint(p: &egui::Painter, t: &Tokens, sides: &[Rect; 2], pill: Rect, now: Mode, hot: Option<usize>, fade: f32) {
    let a = |c: Color32| c.gamma_multiply(fade.clamp(0.0, 1.0));
    let all = sides[0].union(sides[1]).expand(INSET);
    p.rect(all, all.height() / 2.0, a(t.card), Stroke::new(1.0, a(t.card_border)), StrokeKind::Inside);
    let font = font();
    for (i, (r, m)) in sides.iter().zip(Mode::ALL).enumerate() {
        if hot == Some(i) && m != now {
            p.rect_filled(*r, r.height() / 2.0, a(t.hover));
        }
    }
    p.rect_filled(pill, pill.height() / 2.0, a(t.accent));
    for (i, (r, m)) in sides.iter().zip(Mode::ALL).enumerate() {
        let ink = if m == now {
            Color32::WHITE
        } else if hot == Some(i) {
            t.text
        } else {
            t.text_dim
        };
        let g = p.layout_no_wrap(tl!(m.label()).to_string(), font.clone(), ink);
        let gx = (r.center().x - ink_w(&g) / 2.0 - if g.mesh_bounds.is_positive() { g.mesh_bounds.left() } else { 0.0 }).round();
        let gy = super::hr_vector_toolbar::cap_centred_y(p, font.clone(), r.center().y);
        p.galley_with_override_text_color(pos2(gx, gy), g, a(ink));
    }
}

/// The switch in the title bar; the pill slides to the side you pick.
pub(crate) fn switch(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let h = crate::widgets::bar::CONTROL_H;
    let now = mode(app);
    let w = widths(ui.ctx());
    let total = (w.iter().sum::<f32>() + 2.0 * INSET).min(SWITCH_W);
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    let halves = sides(rect.left() + INSET, rect.center().y, h - 2.0 * INSET, w);
    let on_i = Mode::ALL.iter().position(|m| *m == now).unwrap_or(0);
    let Some(on_r) = halves.get(on_i).copied() else { return };
    let slide = |key: &str, v: f32| ui.ctx().animate_value_with_time(egui::Id::unique(("hr-mode-pill", key)), v, 0.2);
    let (pl, pr) = (slide("l", on_r.left()), slide("r", on_r.right()));
    let pill = Rect::from_min_max(pos2(pl, on_r.top()), pos2(pr.max(pl), on_r.bottom()));
    let mut clicked = None;
    let mut hovered = None;
    let mut focused = None;
    for (i, (r, m)) in halves.iter().zip(Mode::ALL).enumerate() {
        let resp = ui.interact(*r, egui::Id::unique(("hr-mode-switch", i)), Sense::click());
        let on = m == now;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tl!(m.label())));
        let resp = resp.on_hover_text(tl!(m.tip()));
        if resp.hovered() {
            hovered = Some(i);
        }
        if resp.clicked() && !on {
            clicked = Some(m);
        }
        if resp.has_focus() {
            focused = Some(*r);
        }
    }
    paint(ui.painter(), &t, &halves, pill, now, hovered, 1.0);
    if let Some(r) = focused {
        ui.painter().rect_stroke(r, r.height() / 2.0, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
    }
    if let Some(m) = clicked {
        set_mode(app, m);
    }
}

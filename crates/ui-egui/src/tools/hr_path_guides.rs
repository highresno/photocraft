//! fork(vector-tools): Smart Guides for the path tools, the way Magnus's Vector app has them (UPSTREAM.md ›
//! Vector-style path tools).
//!
//! The Pen places each anchor onto the anchors and segments of the paths on the canvas, into line
//! with them (horizontally and vertically), onto the 45° construction lines through the anchor it
//! draws from and the path's first anchor, and onto where two of those lines cross. Hovering shows
//! the magenta guide and its label ("anchor", "path", "align", "intersect") before the click, and
//! the rubber band ends where the click will put the anchor. With Shift the anchor stays on its
//! 45° step and slides along it into line with the other anchors.
//!
//! Direct Selection snaps the same way while it drags anchors (the one pressed on lands on the
//! targets, the others follow) and handles (Shift keeps a handle at 45° steps round its anchor).
//!
//! The guides follow View › Show › Smart Guides and the Smart Guides colour in Preferences.

use egui::{Align2, FontId, Modifiers, Pos2, Stroke, vec2};
use photocraft_doc::vector::Path;

use crate::PhotocraftApp;
use crate::direct_select::{Edit, PathRef};
use crate::state::Tool;

/// How near (screen pixels) a target pulls a point, as Vector's default Snapping Tolerance.
const SNAP_PX: f64 = 5.0;

/// Something the guides show: a line from the target to the snapped point, or a label there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark {
    Line([f64; 2], [f64; 2]),
    Label([f64; 2], &'static str),
}

/// A line a point can land on: through `at`, along the unit vector `dir`.
#[derive(Clone, Copy, Debug)]
struct Guide {
    at: [f64; 2],
    dir: [f64; 2],
}

/// What points snap to.
#[derive(Default)]
pub(crate) struct Targets {
    anchors: Vec<[f64; 2]>,
    /// Cubic segments: start, its out handle, the end's in handle, end.
    segments: Vec<[[f64; 2]; 4]>,
    /// Points whose 45° diagonals are construction lines (their horizontals and verticals are
    /// there already, as alignments with an anchor).
    origins: Vec<[f64; 2]>,
}

/// Are Smart Guides on (View › Show › Smart Guides)?
pub(crate) fn on(app: &PhotocraftApp) -> bool {
    app.session.active().is_some() && app.ui.view.shows(app.ui.view.show.smart_guides)
}

fn tolerance(app: &PhotocraftApp) -> f64 {
    SNAP_PX / f64::from(app.point_zoom().max(0.01))
}

/// Has the pointer moved a screen pixel or more from `start`?
fn moved_px(app: &PhotocraftApp, start: [f64; 2], end: [f64; 2]) -> bool {
    dist(start, end) * f64::from(app.point_zoom()) >= 1.0
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cubic(s: &[[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let f = |i: usize| u * u * u * s[0][i] + 3.0 * u * u * t * s[1][i] + 3.0 * u * t * t * s[2][i] + t * t * t * s[3][i];
    [f(0), f(1)]
}

impl Guide {
    fn distance(&self, p: [f64; 2]) -> f64 {
        cross(sub(p, self.at), self.dir).abs()
    }

    fn project(&self, p: [f64; 2]) -> [f64; 2] {
        let t = dot(sub(p, self.at), self.dir);
        [self.at[0] + self.dir[0] * t, self.at[1] + self.dir[1] * t]
    }

    /// Where the two lines cross; none when they run (nearly) parallel.
    fn cross_with(&self, o: &Guide) -> Option<[f64; 2]> {
        let den = cross(self.dir, o.dir);
        if den.abs() < 1e-6 {
            return None;
        }
        let t = cross(sub(o.at, self.at), o.dir) / den;
        Some([self.at[0] + self.dir[0] * t, self.at[1] + self.dir[1] * t])
    }
}

impl Targets {
    /// The anchors and segments of `path`, but for the anchors `skip` names and the segments that
    /// touch them (the ones being dragged).
    fn add_path(&mut self, path: &Path, skip: &[[usize; 2]]) {
        for (s, sp) in path.subpaths.iter().enumerate() {
            let n = sp.knots.len();
            for (k, kn) in sp.knots.iter().enumerate() {
                if !skip.contains(&[s, k]) {
                    self.anchors.push([kn.anchor.x, kn.anchor.y]);
                }
            }
            let segs = if sp.closed { n } else { n.saturating_sub(1) };
            for k in 0..segs {
                let j = (k + 1) % n.max(1);
                if skip.contains(&[s, k]) || skip.contains(&[s, j]) {
                    continue;
                }
                let (Some(a), Some(b)) = (sp.knots.get(k), sp.knots.get(j)) else { continue };
                self.segments.push([[a.anchor.x, a.anchor.y], [a.out_ctrl.x, a.out_ctrl.y], [b.in_ctrl.x, b.in_ctrl.y], [b.anchor.x, b.anchor.y]]);
            }
        }
    }

    /// The paths on the canvas (the Pen path being drawn, the active paths, the visible shape
    /// layers, the work path); on `skip`'s path, without its anchors being dragged.
    fn of_app(app: &PhotocraftApp, skip: Option<(PathRef, &[[usize; 2]])>) -> Self {
        let mut t = Targets::default();
        // fork(vector-tools): a linked shape's copies move with the points being dragged, so their copies of
        // those points are no targets either: snapping to them made the point jump (UPSTREAM.md ›
        // Linked Duplicate).
        let linked: Vec<u64> = match (skip, app.session.active()) {
            (Some((PathRef::Layer(id), _)), Some(st)) => {
                photocraft_engine::cmd::hr_linked::copies(&st.doc, photocraft_doc::LayerId(id)).into_iter().map(|l| l.0).collect()
            }
            _ => Vec::new(),
        };
        for (r, path) in crate::direct_select::candidates(app) {
            let none: &[[usize; 2]] = &[];
            let sibling = matches!(r, PathRef::Layer(id) if linked.contains(&id));
            let skipped = skip.filter(|(s, _)| *s == r || sibling).map_or(none, |(_, a)| a);
            t.add_path(&path, skipped);
        }
        t
    }

    /// The nearest point on a segment within `tol` of `p`.
    fn on_path(&self, p: [f64; 2], tol: f64) -> Option<[f64; 2]> {
        const N: usize = 32;
        let mut best: Option<(f64, [f64; 2])> = None;
        for s in &self.segments {
            // Skip segments whose control box is out of reach.
            let (lo, hi) =
                s.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), q| ([lo[0].min(q[0]), lo[1].min(q[1])], [hi[0].max(q[0]), hi[1].max(q[1])]));
            if p[0] < lo[0] - tol || p[0] > hi[0] + tol || p[1] < lo[1] - tol || p[1] > hi[1] + tol {
                continue;
            }
            let coarse = (0..=N).map(|i| i as f64 / N as f64).map(|t| (dist(cubic(s, t), p), t)).fold((f64::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a });
            let step = 1.0 / N as f64;
            let fine = (0..=24)
                .map(|i| (coarse.1 - step + 2.0 * step * f64::from(i) / 24.0).clamp(0.0, 1.0))
                .map(|t| (dist(cubic(s, t), p), cubic(s, t)))
                .fold((f64::MAX, p), |a, b| if b.0 < a.0 { b } else { a });
            if fine.0 <= tol && best.is_none_or(|b| fine.0 < b.0) {
                best = Some(fine);
            }
        }
        best.map(|(_, q)| q)
    }

    /// The alignment and construction lines within `tol` of `p`, nearest first.
    fn guides_near(&self, p: [f64; 2], tol: f64) -> Vec<(f64, Guide)> {
        let d = std::f64::consts::FRAC_1_SQRT_2;
        let mut out: Vec<(f64, Guide)> = Vec::new();
        for &a in &self.anchors {
            for dir in [[0.0, 1.0], [1.0, 0.0]] {
                let g = Guide { at: a, dir };
                let dd = g.distance(p);
                if dd <= tol {
                    out.push((dd, g));
                }
            }
        }
        for &o in &self.origins {
            for dir in [[d, d], [d, -d]] {
                let g = Guide { at: o, dir };
                let dd = g.distance(p);
                if dd <= tol && dist(o, p) > tol {
                    out.push((dd, g));
                }
            }
        }
        // Nearest line first; on a tie the anchor nearest along it, so its guide is shortest.
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(dist(a.1.at, p).total_cmp(&dist(b.1.at, p))));
        out
    }

    /// Where `p` goes, and the guides that say why.
    pub(crate) fn snap(&self, p: [f64; 2], tol: f64) -> ([f64; 2], Vec<Mark>) {
        if let Some(a) = self.anchors.iter().copied().filter(|a| dist(*a, p) <= tol).min_by(|a, b| dist(*a, p).total_cmp(&dist(*b, p))) {
            return (a, vec![Mark::Label(a, "anchor")]);
        }
        let near = self.guides_near(p, tol);
        // Two lines crossing near the pointer win over one: the point lines up both ways.
        let mut crossing: Option<(f64, [f64; 2], Guide, Guide)> = None;
        for (i, (_, g)) in near.iter().take(8).enumerate() {
            for (_, h) in near.iter().take(8).skip(i + 1) {
                if let Some(x) = g.cross_with(h).filter(|x| dist(*x, p) <= tol * 1.5)
                    && crossing.is_none_or(|c| dist(x, p) < c.0)
                {
                    crossing = Some((dist(x, p), x, *g, *h));
                }
            }
        }
        if let Some((_, x, g, h)) = crossing {
            return (x, vec![Mark::Line(g.at, x), Mark::Line(h.at, x), Mark::Label(x, "intersect")]);
        }
        if let Some(q) = self.on_path(p, tol) {
            return (q, vec![Mark::Label(q, "path")]);
        }
        if let Some((_, g)) = near.first() {
            let q = g.project(p);
            return (q, vec![Mark::Line(g.at, q), Mark::Label(q, "align")]);
        }
        (p, Vec::new())
    }

    /// `p` held on its 45° step from `origin` (Shift), slid along it onto an anchor or into line
    /// with one when that is within `tol`.
    pub(crate) fn snap_on_ray(&self, origin: [f64; 2], p: [f64; 2], tol: f64) -> ([f64; 2], Vec<Mark>) {
        let q = crate::stroke_constraint::snap45(origin, p);
        let len = dist(q, origin);
        if len < 1e-9 {
            return (q, Vec::new());
        }
        let ray = Guide { at: origin, dir: [(q[0] - origin[0]) / len, (q[1] - origin[1]) / len] };
        if let Some(a) = self
            .anchors
            .iter()
            .copied()
            .filter(|a| dist(*a, origin) > tol && ray.distance(*a) <= tol * 0.25 && dist(ray.project(*a), q) <= tol)
            .min_by(|a, b| dist(*a, q).total_cmp(&dist(*b, q)))
        {
            let x = ray.project(a);
            return (x, vec![Mark::Label(x, "anchor")]);
        }
        let best = self
            .guides_near(q, tol * 4.0)
            .into_iter()
            .filter_map(|(_, g)| ray.cross_with(&g).filter(|x| dist(*x, q) <= tol).map(|x| (dist(x, q), x, g)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match best {
            Some((_, x, g)) => (x, vec![Mark::Line(g.at, x), Mark::Label(x, "align")]),
            None => (q, Vec::new()),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pen

/// Where a Pen click at `p` puts its new anchor, and the guides showing why: `None` with Smart
/// Guides off. `shift` holds it on its 45° step from the last anchor.
pub(crate) fn pen_point(app: &PhotocraftApp, p: [f64; 2], shift: bool) -> Option<([f64; 2], Vec<Mark>)> {
    if !on(app) {
        return None;
    }
    let mut t = Targets::of_app(app, None);
    let pen = app.ui.pen.as_ref().filter(|pen| !pen.curvature);
    let last = pen.and_then(|pen| pen.knots.last()).map(|k| k[0]);
    if let Some(pen) = pen {
        t.origins.extend(last);
        t.origins.extend(pen.knots.first().map(|k| k[0]).filter(|f| Some(*f) != last));
    }
    let tol = tolerance(app);
    Some(match last {
        Some(origin) if shift => t.snap_on_ray(origin, p, tol),
        _ => t.snap(p, tol),
    })
}

/// Does Pen + Alt at `p` act as the Anchor Point tool on the path being drawn: is the pointer on
/// one of its anchors other than the last (whose handles the Pen's own Alt takes)?
pub(crate) fn pen_alt_converts(app: &PhotocraftApp, tool: Tool, mods: Modifiers, p: [f64; 2]) -> bool {
    if tool != Tool::Pen || !mods.alt || mods.command {
        return false;
    }
    let Some(pen) = app.ui.pen.as_ref().filter(|pen| !pen.dragging && !pen.curvature && pen.knots.len() >= 2) else { return false };
    let last = pen.knots.len() - 1;
    matches!(
        crate::direct_select::hit_target(app, p, false),
        Some((PathRef::Pen, _, photocraft_vector::edit::Hit::Anchor([0, k]))) if k != last
    )
}

/// The guides for where a Pen click at the pointer would put its anchor, while the pointer
/// hovers: none where the click closes, continues, adds to or deletes from a path instead.
pub(crate) fn draw_pen_hover(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2) {
    let mods = painter.ctx().input(|i| i.modifiers);
    let Some(h) = app.hover_doc else { return };
    let tool = app.ui.tool;
    if tool != Tool::Pen || mods.command || mods.alt || app.ui.pen.as_ref().is_some_and(|p| p.dragging || p.moving.is_some()) {
        return;
    }
    if crate::vector_ui::closes_path_at(app, tool, h[0], h[1])
        || crate::vector_ui::continues_path_at(app, tool, h[0], h[1])
        || crate::anchor_tools::pen_auto(app, tool, mods, h).is_some()
    {
        return;
    }
    if let Some((_, marks)) = pen_point(app, h, mods.shift) {
        draw(app, painter, to_scr, &marks);
    }
}

// ---------------------------------------------------------------------------------------------
// Direct Selection

/// Where a Direct Selection drag of `edit` from `start` to `end` goes with the guides (`end` is
/// already held to 45° for anchors with Shift), and the guides showing why.
pub(crate) fn snap_drag(app: &PhotocraftApp, target: PathRef, base: &Path, edit: &Edit, start: [f64; 2], end: [f64; 2], shift: bool) -> ([f64; 2], Vec<Mark>) {
    let knot = |[s, k]: [usize; 2]| base.subpaths.get(s).and_then(|sp| sp.knots.get(k));
    let at = |k: &photocraft_doc::Knot| [k.anchor.x, k.anchor.y];
    let d = sub(end, start);
    let tol = tolerance(app);
    // A click (no move yet) stays a click: the guides never nudge what it pressed.
    if !moved_px(app, start, end) {
        return (end, Vec::new());
    }
    match edit {
        Edit::Anchors(list) | Edit::Curvature(list) if on(app) => {
            // The anchor pressed on: the selected one nearest the press.
            let Some((pressed, a)) = list.iter().filter_map(|r| knot(*r).map(|k| (*r, at(k)))).min_by(|x, y| dist(x.1, start).total_cmp(&dist(y.1, start)))
            else {
                return (end, Vec::new());
            };
            let mut t = Targets::of_app(app, Some((target, list)));
            // Its neighbours' diagonals: the 45° lines a reshaped corner lines up on.
            if let Some(sp) = base.subpaths.get(pressed[0]) {
                let n = sp.knots.len();
                let around = [
                    pressed[1].checked_sub(1).or((sp.closed && n > 1).then(|| n - 1)),
                    Some(pressed[1] + 1).filter(|j| *j < n).or((sp.closed && n > 1).then_some(0)),
                ];
                t.origins.extend(around.into_iter().flatten().filter(|j| !list.contains(&[pressed[0], *j])).filter_map(|j| sp.knots.get(j)).map(at));
            }
            let moved = [a[0] + d[0], a[1] + d[1]];
            let (q, marks) = if shift { t.snap_on_ray(a, moved, tol) } else { t.snap(moved, tol) };
            ([start[0] + q[0] - a[0], start[1] + q[1] - a[1]], marks)
        }
        Edit::Handle(k, _, from, _) => {
            let Some(anchor) = knot(*k).map(at) else { return (end, Vec::new()) };
            let moved = [from.x + d[0], from.y + d[1]];
            let (q, marks) = if on(app) {
                let mut t = Targets::of_app(app, Some((target, &[*k])));
                t.origins.push(anchor);
                // Its own anchor's horizontal and vertical are lines it lines up on too.
                t.anchors.push(anchor);
                if shift {
                    t.snap_on_ray(anchor, moved, tol)
                } else {
                    let (q, marks) = t.snap(moved, tol);
                    // Landing on its own anchor would retract it: leave it where it is.
                    if dist(q, anchor) < 1e-9 { (moved, Vec::new()) } else { (q, marks) }
                }
            } else if shift {
                (crate::stroke_constraint::snap45(anchor, moved), Vec::new())
            } else {
                (moved, Vec::new())
            };
            ([start[0] + q[0] - from.x, start[1] + q[1] - from.y], marks)
        }
        _ => (end, Vec::new()),
    }
}

// ---------------------------------------------------------------------------------------------
// Path Selection

/// Where a Path Selection drag from `start` to `end` goes with the guides: the moving anchor
/// nearest the press lands on the targets, the rest of the path follows.
pub(crate) fn snap_path_move(app: &PhotocraftApp, start: [f64; 2], end: [f64; 2]) -> ([f64; 2], Vec<Mark>) {
    // A click (no move yet) stays a click: the guides never nudge what it pressed.
    if !on(app) || !moved_px(app, start, end) {
        return (end, Vec::new());
    }
    let Some((target, path, moving)) = crate::vector_ui::hr_moving_path(app) else { return (end, Vec::new()) };
    let at = |[s, k]: [usize; 2]| path.subpaths.get(s).and_then(|sp| sp.knots.get(k)).map(|kn| [kn.anchor.x, kn.anchor.y]);
    let Some(held) = moving.iter().filter_map(|r| at(*r)).min_by(|a, b| dist(*a, start).total_cmp(&dist(*b, start))) else { return (end, Vec::new()) };
    let t = Targets::of_app(app, Some((target, &moving)));
    let d = sub(end, start);
    let (q, marks) = t.snap([held[0] + d[0], held[1] + d[1]], tolerance(app));
    ([start[0] + q[0] - held[0], start[1] + q[1] - held[1]], marks)
}

/// The guides of a Path Selection drag in progress.
pub(crate) fn draw_path_move(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2) {
    let Some(d) = app.drag.as_ref().filter(|d| d.tool == Tool::PathSelection) else { return };
    let end = d.points.last().map_or(d.start, |p| [p[0], p[1]]);
    let (_, marks) = snap_path_move(app, d.start, end);
    draw(app, painter, to_scr, &marks);
}

// ---------------------------------------------------------------------------------------------
// Drawing

/// Draw `marks` in the Smart Guides colour: the lines run on past the point a little, as Vector's
/// construction lines do.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, marks: &[Mark]) {
    if !on(app) {
        return;
    }
    let color = crate::snap_ui::smart_color(app);
    for m in marks {
        match m {
            Mark::Line(a, b) => {
                let (a, b) = (to_scr(*a), to_scr(*b));
                let v = b - a;
                let len = v.length();
                let ext = if len > 0.5 { v / len * 24.0 } else { vec2(0.0, 0.0) };
                painter.line_segment([a - ext * 0.5, b + ext], Stroke::new(1.0, color));
            }
            Mark::Label(p, text) => {
                let c = to_scr(*p);
                painter.text(c + vec2(9.0, 7.0), Align2::LEFT_TOP, *text, FontId::proportional(11.0), color);
            }
        }
    }
}

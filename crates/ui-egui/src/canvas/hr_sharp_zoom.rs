//! fork(vector-layers): sharp type and shapes when zoomed in (UPSTREAM.md › Sharp type and shapes when zoomed in).
//!
//! Past 100 % the canvas shows the document's pixels magnified, so type and shape edges look
//! jagged. When the part in view holds type or shapes, it is composited again in the background
//! at the zoom's scale ([`photocraft_engine::hr_sharp_view`]: pixel layers as they are, vector
//! layers re-rendered from their outlines) and drawn over the canvas. Any edit hides it until the
//! new one is ready; the document and exports never change.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;

use photocraft_engine::hr_sharp_view;
use photocraft_geom::Rect as DRect;

use super::PhotocraftApp;
use super::view_xform::ViewXform;

/// How long the view must stay put before a render starts, in seconds.
const SETTLE: f64 = 0.12;
/// The region snaps outward to multiples of this many document pixels.
const SNAP: i32 = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Want {
    doc: u64,
    revision: u64,
    display: u64,
    region: DRect,
    scale: u32,
}

impl Want {
    fn same_state(&self, o: &Want) -> bool {
        (self.doc, self.revision, self.display) == (o.doc, o.revision, o.display)
    }
}

struct Shown {
    tex: egui::TextureHandle,
    want: Want,
}

#[derive(Default)]
struct ViewState {
    shown: Option<Shown>,
    job: Option<(Want, mpsc::Receiver<Result<photocraft_compose::Buffer, String>>)>,
    /// The visible region last frame and since when it has been the same.
    settling: Option<(DRect, f64)>,
    /// A state and region found not worth rendering, or that failed: not tried again.
    skip: Option<Want>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<u64, ViewState>> = RefCell::new(HashMap::new());
}

/// Inputs from `paint_canvas`.
pub(super) struct SharpInput<'a> {
    pub ctx: &'a egui::Context,
    pub painter: &'a egui::Painter,
    pub xf: &'a ViewXform,
    pub idx: usize,
    pub output: Option<u32>,
    /// Physical screen pixels per document pixel.
    pub zoom: f32,
    /// Identifies the canvas view.
    pub key: u64,
    /// View › Show › Pixel Grid is on. The overlay covers the canvas's own grid, so it draws
    /// the grid again on top; otherwise the grid only showed while the overlay was down (a drag).
    pub pixel_grid: bool,
}

/// Draws the sharp overlay for the view, starting or collecting its background render.
/// `plain` is false when the canvas shows anything but the document as it is (a preview, a
/// flipped or turned view, Pattern Preview…): then nothing is drawn.
pub(super) fn paint(app: &mut PhotocraftApp, input: SharpInput<'_>, plain: bool) {
    let SharpInput { ctx, painter, xf, idx, output, zoom, key, pixel_grid } = input;
    let active = plain && zoom.is_finite() && zoom > 1.01 && xf.rotation.abs() <= 0.05 && !xf.flip && (xf.aspect - 1.0).abs() < 1e-4;
    if !active || app.filter_preview.is_some() {
        VIEWS.with_borrow_mut(|v| {
            if let Some(s) = v.get_mut(&key) {
                s.settling = None;
            }
        });
        return;
    }
    let (doc, preview_key) = super::display_doc(app, idx);
    let Some(revision) = app.session.documents().get(idx).map(|st| st.revision) else { return };
    // Only the document as it is: any live preview (a drag, a stroke, a dialog) shows its own.
    if preview_key != 0 || super::display::hdr_preview(app, &doc).is_some() {
        return;
    }
    let (display, display_key) = super::canvas_display(app, &doc, output);
    let now = ctx.input(|i| i.time);
    let visible = super::textures::visible_doc_rect(xf).intersect(&doc.bounds());
    if visible.is_empty() {
        return;
    }
    let state = Want { doc: doc.id.0, revision, display: display_key, region: visible, scale: 0 };
    let tex = VIEWS.with_borrow_mut(|views| {
        // Views that went away (a closed window or document) give theirs up past a few.
        if views.len() > 8 {
            views.retain(|k, _| *k == key);
        }
        let v = views.entry(key).or_default();
        // A finished render.
        if let Some((want, rx)) = &v.job {
            match rx.try_recv() {
                Ok(Ok(buf)) => {
                    let want = *want;
                    v.job = None;
                    if want.same_state(&state) && buf.rect.width() == want.region.width() * want.scale {
                        let img = super::display_image(display.as_deref(), &buf);
                        let name = format!("hr-sharp-{key}");
                        let tex = match v.shown.take() {
                            Some(mut s) if s.tex.size() == img.size => {
                                s.tex.set(img, egui::TextureOptions::LINEAR);
                                s.tex
                            }
                            _ => ctx.load_texture(name, img, egui::TextureOptions::LINEAR),
                        };
                        v.shown = Some(Shown { tex, want });
                    }
                }
                Ok(Err(e)) => {
                    log::debug!("sharp zoom: {e}");
                    v.skip = Some(*want);
                    v.job = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => v.job = None,
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(30)),
            }
        }
        if v.shown.as_ref().is_some_and(|s| !s.want.same_state(&state)) {
            v.shown = None;
        }
        // The view must settle before a new render starts.
        let settled = match v.settling {
            Some((r, since)) if r == visible => now - since >= SETTLE,
            _ => {
                v.settling = Some((visible, now));
                false
            }
        };
        // Already shown at the full scale the zoom wants: nothing to plan.
        let covered = v.shown.as_ref().is_some_and(|s| s.want.region.contains_rect(&visible) && s.want.scale >= wanted_scale(zoom));
        if !covered && v.job.is_none() {
            if !settled {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(SETTLE));
            } else if let Some(want) = plan(&doc, visible, zoom, state)
                && v.skip != Some(want)
                // What is shown may be as sharp as the budget allows here.
                && !v.shown.as_ref().is_some_and(|s| s.want.region.contains_rect(&visible) && s.want.scale >= want.scale)
            {
                if hr_sharp_view::worth_it(&doc, want.region, want.scale) {
                    v.job = start(ctx, doc.clone(), want);
                } else {
                    v.skip = Some(want);
                }
            }
        }
        v.shown.as_ref().map(|s| (s.tex.id(), s.want.region))
    });
    if let Some((tex, r)) = tex {
        let checker = app.session.prefs().transparency_and_gamut.square().map(|square| (super::checker(app, ctx), square));
        let area = [r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32];
        super::paint::paint_cpu_detail(painter, xf, doc.bounds(), false, checker, tex, area);
        if pixel_grid && crate::pixel_grid::shows_at(zoom) {
            crate::pixel_grid::paint(app, painter, xf, idx, output, visible);
        }
    }
}

/// The scale a render for `zoom` aims for.
fn wanted_scale(zoom: f32) -> u32 {
    (zoom.ceil() as u32).clamp(2, hr_sharp_view::MAX_SCALE)
}

/// The region and scale to render for `visible` at `zoom`: the part in view with a margin for
/// small pans, snapped so nearby views ask for the same region.
fn plan(doc: &photocraft_doc::Document, visible: DRect, zoom: f32, state: Want) -> Option<Want> {
    let mx = (visible.width() / 8) as i32;
    let my = (visible.height() / 8) as i32;
    let snap_down = |v: i32| v.div_euclid(SNAP) * SNAP;
    let snap_up = |v: i32| v.saturating_add(SNAP - 1).div_euclid(SNAP) * SNAP;
    let padded = DRect::new(
        snap_down(visible.x0.saturating_sub(mx)),
        snap_down(visible.y0.saturating_sub(my)),
        snap_up(visible.x1.saturating_add(mx)),
        snap_up(visible.y1.saturating_add(my)),
    )
    .intersect(&doc.bounds());
    // Without room for the margin at this zoom, just the part in view.
    for region in [padded, visible] {
        if let Some(scale) = hr_sharp_view::scale_for(doc, region, zoom) {
            return Some(Want { region, scale, ..state });
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn start(
    ctx: &egui::Context,
    doc: std::sync::Arc<photocraft_doc::Document>,
    want: Want,
) -> Option<(Want, mpsc::Receiver<Result<photocraft_compose::Buffer, String>>)> {
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::Builder::new()
        .name("hr-sharp-zoom".into())
        .spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| hr_sharp_view::sharp_view(&doc, want.region, want.scale)))
                .unwrap_or_else(|_| Err("sharp view panicked".into()));
            let _ = tx.send(r);
            ctx.request_repaint();
        })
        .ok()?;
    Some((want, rx))
}

#[cfg(target_arch = "wasm32")]
fn start(
    _ctx: &egui::Context,
    _doc: std::sync::Arc<photocraft_doc::Document>,
    _want: Want,
) -> Option<(Want, mpsc::Receiver<Result<photocraft_compose::Buffer, String>>)> {
    None
}

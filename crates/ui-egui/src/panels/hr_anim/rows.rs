//! fork(animation): the Animation timeline's layer rows (UPSTREAM.md › Animation mode): which layers get a
//! row and what each row shows on its right. Artboards get no row (their layers sit at the top
//! level); groups, Vector layers and anything else with children fold with the same open/closed
//! state as the Layers panel (`layer.setExpanded`). A layer with a layer mask shows the mask's
//! thumbnail (click targets the mask, like in Layers) and a mask button beside the Draw per Frame
//! film strip that switches Mask per Frame (`anim.maskPerFrame`), on every layer kind.

use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};
use photocraft_doc::hr_anim::{HrFieldState, HrKey, HrProp};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The line index that stands for a row's mask line (Mask per Frame cells), next to its tracks.
pub(crate) const MASK_LINE: usize = usize::MAX;

/// Side of a row's mask thumbnail.
const MASK_THUMB: f32 = 16.0;

pub(crate) struct TrackSnap {
    pub(crate) prop: HrProp,
    pub(crate) keys: Vec<HrKey>,
    pub(crate) value: f64,
    pub(crate) state: HrFieldState,
}

/// A row's layer mask.
pub(crate) struct MaskSnap {
    pub(crate) enabled: bool,
    /// Mask per Frame cells (cell id, start, length); `None` when off.
    pub(crate) cells: Option<Vec<(u64, u32, u32)>>,
    /// Drawn per frame: each drawing keeps its own mask already, so the button shows on.
    pub(crate) per_drawing: bool,
}

pub(crate) struct Row {
    pub(crate) id: LayerId,
    pub(crate) name: String,
    pub(crate) depth: usize,
    pub(crate) locked: bool,
    pub(crate) tracks: Vec<TrackSnap>,
    /// A layer drawn per frame: its drawings (layer, start, length).
    pub(crate) cells: Option<Vec<(u64, u32, u32)>>,
    /// A plain pixel layer, which can be switched to Draw per Frame.
    pub(crate) pixel: bool,
    /// It has content that can move, scale and turn (not an adjustment or fill layer).
    pub(crate) movable: bool,
    /// It has child rows (a group or Vector layer with layers in it): whether they are open.
    pub(crate) folder: Option<bool>,
    pub(crate) mask: Option<MaskSnap>,
}

impl Row {
    /// Whether anything shows under the row (children, the mask line, tracks) and can fold.
    pub(crate) fn has_under(&self) -> bool {
        self.folder.is_some() || !self.tracks.is_empty() || self.mask_line()
    }
    /// Whether the row has a line of mask cells under it.
    pub(crate) fn mask_line(&self) -> bool {
        self.mask.as_ref().is_some_and(|m| m.cells.is_some())
    }
}

pub(crate) fn collect(doc: &Document, layers: &[Layer], depth: usize, out: &mut Vec<Row>) {
    for l in layers.iter().rev() {
        // An artboard is a region, not a layer to animate: its layers stand on their own.
        if l.artboard().is_some() {
            if let Some(ch) = l.children()
                && depth < 64
            {
                collect(doc, ch, depth, out);
            }
            continue;
        }
        let tracks = doc
            .timeline
            .as_ref()
            .map(|t| {
                t.hr_tracks
                    .iter()
                    .filter(|tr| tr.layer == l.id && !tr.keys.is_empty())
                    .map(|tr| TrackSnap {
                        prop: tr.prop,
                        keys: tr.keys.clone(),
                        value: tr.prop.read(l),
                        state: photocraft_doc::hr_anim::field_state(doc, l.id, tr.prop),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let frames = photocraft_doc::hr_anim::is_frames(l);
        let cells = frames
            .then(|| l.children().unwrap_or(&[]).iter().filter_map(|d| photocraft_doc::hr_anim::cell(d).map(|(s, n)| (d.id.0, s, n))).collect::<Vec<_>>());
        let pixel = matches!(l.content, LayerContent::Raster(_)) && l.video.is_none() && !l.is_group();
        let movable = !matches!(l.content, LayerContent::Adjustment(_) | LayerContent::Fill(_));
        // A Drawing layer's drawings are its cells, not rows of their own.
        let kids = l.children().filter(|ch| !frames && !ch.is_empty());
        let folder = kids.and(match &l.content {
            LayerContent::Group(g) => Some(g.expanded),
            _ => None,
        });
        let mask = l.mask.as_ref().map(|m| MaskSnap {
            enabled: m.enabled,
            cells: photocraft_doc::hr_mask_frames::is_on(l).then(|| l.hr_mask_frames.iter().map(|c| (c.id, c.start, c.len)).collect()),
            per_drawing: frames,
        });
        out.push(Row { id: l.id, name: l.name.clone(), depth, locked: doc.effective_locks(l.id).all, tracks, cells, pixel, movable, folder, mask });
        if let Some(ch) = kids
            && folder == Some(true)
            && depth < 64
        {
            collect(doc, ch, depth + 1, out);
        }
    }
}

/// Width the row's right-hand buttons take (film strip, mask button, mask thumbnail, lock).
pub(crate) fn buttons_w(row: &Row) -> f32 {
    let strip = row.pixel || row.cells.is_some();
    6.0 + if strip { 26.0 } else { 0.0 } + if row.mask.is_some() { 26.0 + 22.0 } else { 0.0 } + if row.locked { 24.0 } else { 0.0 }
}

/// The x of the next button slot left of the film strip.
fn slot_x(row: &Row, lc: Rect) -> f32 {
    let strip = row.pixel || row.cells.is_some();
    lc.right() - 16.0 - if strip { 26.0 } else { 0.0 }
}

/// The lock's centre x, left of the film strip and the mask's controls.
pub(crate) fn lock_x(row: &Row, lc: Rect) -> f32 {
    slot_x(row, lc) - if row.mask.is_some() { 26.0 + 22.0 } else { 0.0 }
}

/// The mask button and thumbnail of a row with a layer mask (see the module docs).
pub(crate) fn mask_controls(
    ui: &mut Ui,
    (row, lc, clip): (&Row, Rect, Rect),
    (tex, targeted): (Option<egui::TextureId>, bool),
    acts: &mut Vec<(String, Value)>,
) {
    let Some(m) = &row.mask else { return };
    let t = Tokens::get(ui.ctx());
    let names = ui.painter().with_clip_rect(clip);
    let y = lc.center().y;
    // Mask per Frame button, beside the film strip.
    let on = m.cells.is_some() || m.per_drawing;
    let br = Rect::from_center_size(pos2(slot_x(row, lc), y), vec2(22.0, 20.0));
    let bresp = ui.interact(br.intersect(clip), egui::Id::unique(("hr-anim-mask-frames", row.id.0)), Sense::click());
    let tip = if m.per_drawing {
        tl!("Each drawing keeps its own mask (Draw per Frame)")
    } else if on {
        tl!("Mask per Frame is on: click for one mask on every frame")
    } else {
        tl!("Mask per Frame: draw this layer's mask frame by frame")
    };
    let bresp = bresp.on_hover_text(tip);
    bresp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, !m.per_drawing, on, tl!("Mask per Frame")));
    if bresp.hovered() && !m.per_drawing {
        names.rect_filled(br, t.radius_sm, t.hover);
    }
    let ink = if on {
        t.accent
    } else if bresp.hovered() {
        t.text
    } else {
        t.text_faint
    };
    crate::icons::paint(ui, br, "layer-mask", 14.0, ink);
    if bresp.clicked() && !m.per_drawing && !row.locked {
        acts.push(("anim.maskPerFrame".into(), json!({"layer": row.id.0, "on": !on})));
    }
    // The mask itself: click targets it, so painting goes to the mask.
    let side = MASK_THUMB.min(lc.height() - 4.0);
    let tr = crate::panels::mask_thumbs_ui::snap(ui.ctx(), Rect::from_center_size(pos2(br.left() - 4.0 - side / 2.0, y), vec2(side, side)));
    let tresp = ui.interact(tr.intersect(clip), egui::Id::unique(("hr-anim-mask-thumb", row.id.0)), Sense::click());
    let tresp = tresp.on_hover_text(tl!("Layer Mask: click to paint on it"));
    tresp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, targeted, tl!("Layer Mask")));
    crate::panels::hr_mask_kit::paint_thumb(&names, &t, tr, tex, m.enabled, targeted);
    if tresp.clicked() {
        acts.push(("layer.select".into(), json!({"layer": row.id.0})));
        acts.push(("ui.maskTarget".into(), json!(true)));
    }
}

/// The mask thumbnails of the rows with a layer mask, by layer id (the same cache as Layers).
pub(crate) fn mask_textures(app: &mut PhotocraftApp, ctx: &egui::Context, rows: &[Row]) -> std::collections::HashMap<u64, egui::TextureId> {
    let mut out = std::collections::HashMap::new();
    let Some(doc) = app.session.active().map(|st| st.doc.clone()) else { return out };
    for r in rows.iter().filter(|r| r.mask.is_some()) {
        if let Some(m) = doc.layer(r.id).and_then(|l| l.mask.as_ref()) {
            out.insert(r.id.0, app.mask_thumb(ctx, &doc, r.id, m));
        }
    }
    out
}

/// Whether point `p` is on a row's right-hand controls (no row selection there).
pub(crate) fn on_controls(row: &Row, lc: Rect, p: Pos2) -> bool {
    p.x >= lc.right() - buttons_w(row)
}

//! fork(layers-panel): Layer Stripes (UPSTREAM.md › Layer Stripes). Every other top-level item in the Layers
//! panel sits on a lighter or darker band: a layer with its Effects rows, a Vector layer with its
//! shapes, a group with everything in it. Inside a group (not a Vector layer) its direct items
//! alternate again at half strength, each with what it holds. Preferences › Appearance › Layer
//! Stripes sets the strength: 5 = no stripes, 6–10 lighter per step, 1–4 darker. The bands are
//! painted under the rows, so selection and hover keep their look.

use egui::{Rect, Shape, layers::ShapeIdx, pos2};
use photocraft_doc::Layer;

use crate::hr_tokens::stripes::{DARKER, LIGHTER, STEP_ALPHA};

struct Band {
    idx: ShapeIdx,
    top: f32,
    on: bool,
}

/// One frame's bands, fed the drawn rows top to bottom.
pub(crate) struct Stripes {
    /// Signed steps from 5 (0 = off).
    steps: i32,
    top: Option<Band>,
    sub: Option<Band>,
    top_count: usize,
    sub_count: usize,
    /// The open top-level item is a Vector layer: its shapes share its band.
    top_vector: bool,
    /// 1 under an artboard's heading row (All Artboards): the board's items count as top-level.
    base: usize,
}

impl Stripes {
    pub(crate) fn new(level: u32) -> Self {
        Self { steps: level.clamp(1, 10) as i32 - 5, top: None, sub: None, top_count: 0, sub_count: 0, top_vector: false, base: 0 }
    }

    /// Call before a row is drawn, with the row's depth in the tree.
    pub(crate) fn row(&mut self, ui: &egui::Ui, depth: usize, l: &Layer) {
        if self.steps == 0 {
            return;
        }
        if depth == 0 {
            self.base = 0;
        }
        if depth == 0 && l.artboard().is_some() {
            // A board's heading has its own band; its items start the count again.
            self.close_sub(ui);
            self.close_top(ui);
            self.base = 1;
            self.top_count = 0;
            return;
        }
        let Some(depth) = depth.checked_sub(self.base) else { return };
        if depth == 0 {
            self.close_sub(ui);
            self.close_top(ui);
            self.top = Some(open(ui, self.top_count % 2 == 1));
            self.top_count += 1;
            self.sub_count = 0;
            self.top_vector = photocraft_engine::hr_vector_layer::is_vector_layer(l);
        } else if depth == 1 && !self.top_vector {
            self.close_sub(ui);
            self.sub = Some(open(ui, self.sub_count % 2 == 1));
            self.sub_count += 1;
        }
    }

    /// Call after the last row: closes the open bands at the list's end.
    pub(crate) fn finish(mut self, ui: &egui::Ui) {
        self.close_sub(ui);
        self.close_top(ui);
    }

    fn close_top(&mut self, ui: &egui::Ui) {
        if let Some(band) = self.top.take() {
            paint(ui, band, self.steps as f32);
        }
    }

    fn close_sub(&mut self, ui: &egui::Ui) {
        if let Some(band) = self.sub.take() {
            paint(ui, band, self.steps as f32 / 2.0);
        }
    }
}

fn open(ui: &egui::Ui, on: bool) -> Band {
    // A placeholder now, filled once the item's last row is known, so the band lies under the rows.
    Band { idx: ui.painter().add(Shape::Noop), top: ui.cursor().top(), on }
}

fn paint(ui: &egui::Ui, band: Band, steps: f32) {
    if !band.on {
        return;
    }
    let max = ui.max_rect();
    let rect = Rect::from_min_max(pos2(max.left(), band.top), pos2(max.right(), ui.cursor().top()));
    if rect.height() <= 0.0 {
        return;
    }
    let base = if steps > 0.0 { LIGHTER } else { DARKER };
    let alpha = (steps.abs() * STEP_ALPHA).round().clamp(0.0, 255.0) as u8;
    let color = egui::Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha);
    ui.painter().set(band.idx, Shape::rect_filled(rect, 0.0, color));
}

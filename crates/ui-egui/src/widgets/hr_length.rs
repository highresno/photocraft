//! fork(guides-fields-text): a length of the drawing, kept in document pixels and shown in the unit
//! the file is measured in (UPSTREAM.md › Pixels or millimetres per file). Sizes, positions, corner
//! radii and stroke widths use these; brush sizes, feather and effects stay plain pixel fields.
//!
//! In pixels they are exactly [`value_field`](super::value_field) with "px".

use egui::{Response, Ui};
use photocraft_engine::prefs::{Unit, fmt_decimals};

use super::fields::{FieldOpts, value_field_in};
use super::units::{FieldUnits, field_resolution_id};

/// Up to this many pixels at most is a stroke width or the like, which steps finer.
const SMALL_PX: f32 = 1000.0;
/// Room for a long length ("2116.67 mm").
const LONG_W: f32 = 84.0;

fn unit_id() -> egui::Id {
    egui::Id::unique("hr-length-unit")
}

/// The unit lengths show in (the rulers'). The app sets it each frame; pixels without it.
pub fn set_length_unit(ctx: &egui::Context, unit: Unit) {
    // A radius has nothing to be a percentage of.
    let unit = if unit == Unit::Percent { Unit::Pixels } else { unit };
    ctx.data_mut(|d| d.insert_temp(unit_id(), unit));
}

/// The unit and resolution lengths convert at right now.
pub fn length_units(ctx: &egui::Context) -> FieldUnits {
    ctx.data(|d| {
        let (dpi, ppi) = d.get_temp::<(f64, f64)>(field_resolution_id()).unwrap_or((72.0, 72.0));
        FieldUnits { unit: d.get_temp::<Unit>(unit_id()).unwrap_or_default(), dpi, ppi }
    })
}

impl FieldUnits {
    /// `px` document pixels in this unit.
    pub fn shown(&self, px: f64) -> f64 {
        self.unit.from_px(px, self.dpi, 1.0, self.ppi)
    }

    /// `v` of this unit in document pixels.
    pub fn px(&self, v: f64) -> f64 {
        self.unit.to_px(v, self.dpi, 1.0, self.ppi)
    }
}

/// `px` as a readout ("12.5 mm"); in pixels with `px_places` decimals.
pub fn length_text(ctx: &egui::Context, px: f64, px_places: usize) -> String {
    let u = length_units(ctx);
    let places = if u.unit == Unit::Pixels { px_places } else { u.unit.decimals() };
    format!("{} {}", fmt_decimals(u.shown(px), places), u.unit.suffix())
}

fn field(ui: &mut Ui, px: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, name: Option<&str>, blank: bool) -> Response {
    let u = length_units(ui.ctx());
    if u.unit == Unit::Pixels {
        let opts = FieldOpts { decimals: blank.then_some(2), blank_when_zero: blank, ..Default::default() };
        return value_field_in(ui, px, range, "px", width, 0.0, opts, name).0;
    }
    let small = *range.end() <= SMALL_PX;
    let step = match (u.unit, small) {
        (Unit::Millimeters | Unit::Points, true) => 0.1,
        (Unit::Millimeters | Unit::Points, false) => 1.0,
        (_, true) => 0.01,
        (_, false) => 0.1,
    };
    let shown = |px: f32| u.shown(f64::from(px)) as f32;
    let mut v = shown(*px);
    let opts = FieldOpts { decimals: Some(u.unit.decimals() as u32), units: Some(u), blank_when_zero: blank, step: Some(step), ..Default::default() };
    let width = if small { width } else { width.max(LONG_W) };
    let r = value_field_in(ui, &mut v, shown(*range.start())..=shown(*range.end()), u.unit.suffix(), width, 0.0, opts, name).0;
    if r.changed() {
        *px = (u.px(f64::from(v)) as f32).clamp(*range.start(), *range.end());
    }
    r
}

/// A [`value_field`](super::value_field) for a length: `px` and `range` in document pixels.
pub fn length_field(ui: &mut Ui, px: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32) -> Response {
    field(ui, px, range, width, None, false)
}

/// A [`length_field`] with an accessible name.
pub fn length_field_named(ui: &mut Ui, name: &str, px: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32) -> Response {
    field(ui, px, range, width, Some(name), false)
}

/// A [`length_field`] that is empty while `px` is 0 (the selected shapes differ).
pub fn length_field_blank(ui: &mut Ui, px: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32) -> Response {
    field(ui, px, range, width, None, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_reads_in_the_files_unit() {
        let ctx = egui::Context::default();
        assert_eq!(length_text(&ctx, 12.34, 1), "12.3 px");
        super::super::set_field_resolution(&ctx, 254.0, 72.0);
        set_length_unit(&ctx, Unit::Millimeters);
        assert_eq!(length_text(&ctx, 125.0, 1), "12.5 mm");
        let u = length_units(&ctx);
        assert!((u.px(u.shown(77.0)) - 77.0).abs() < 1e-9);
        set_length_unit(&ctx, Unit::Percent);
        assert_eq!(length_units(&ctx).unit, Unit::Pixels);
    }
}

//! fork(pixel-effects): the selected pin's numbers in the Field, Iris, Spin and Tilt-Shift types
//! of Blur (UPSTREAM.md › One Blur effect). The handles on the image and these fields edit the
//! same pin, so each follows the other. Sizes show in document pixels (the pin stores them as
//! fractions of the bounds' shorter side); angles turn on the one dial, −180°…180°.

use serde_json::{Map, Value};

use super::{Kind, MAX_BLUR, MAX_FEATHER, MAX_SPIN, MIN_RADIUS, bounds, pins, select, set_pins, short_side};

/// The selected pin `i`'s rows: Blur, then its size, angle and shape.
pub(super) fn rows(ui: &mut egui::Ui, f: &mut Map<String, Value>, k: Kind, i: usize) {
    let mut list = pins(f);
    let side = bounds(f).map(short_side);
    let Some(pin) = list.get_mut(i) else { return };
    let before = *pin;
    let mut v = pin.blur as f32;
    if k == Kind::Spin {
        crate::widgets::slider_row(ui, tl!("Blur"), &mut v, 0.0..=MAX_SPIN as f32, "°", None);
    } else {
        crate::widgets::log_row(ui, tl!("Blur"), &mut v, 0.0..=MAX_BLUR as f32, "px");
    }
    if v != pin.blur as f32 {
        pin.blur = f64::from(v).clamp(0.0, k.max());
    }
    if let Some(s) = pin.iris.as_mut() {
        // The dial turns counter-clockwise; the pin's angle is clockwise on screen.
        let mut a = (-s.angle) as f32;
        if crate::widgets::angle_dial_row(ui, tl!("Angle"), &mut a, -180.0..=180.0).changed() {
            s.angle = -f64::from(a);
        }
        if let Some(side) = side {
            let size = |ui: &mut egui::Ui, label: &str, r: &mut f64| {
                let mut px = (*r * side * 2.0) as f32;
                if crate::widgets::slider_row(ui, label, &mut px, 1.0..=(side * 2.0) as f32, "px", None).changed() {
                    *r = (f64::from(px) / side / 2.0).clamp(MIN_RADIUS, 1.0);
                }
            };
            size(ui, tl!("Width"), &mut s.rx);
            size(ui, tl!("Height"), &mut s.ry);
        }
        if k == Kind::Iris {
            let mut r = s.roundness as f32;
            if crate::widgets::slider_row(ui, tl!("Roundness"), &mut r, 0.0..=100.0, "%", None).changed() {
                s.roundness = f64::from(r);
            }
            let mut fe = (s.feather * 100.0) as f32;
            if crate::widgets::slider_row(ui, tl!("Feather"), &mut fe, 0.0..=(MAX_FEATHER * 100.0) as f32, "%", None).changed() {
                s.feather = f64::from(fe) / 100.0;
            }
        }
        *s = s.clean();
    }
    if let Some(t) = pin.tilt.as_mut() {
        let mut a = t.angle as f32;
        if crate::widgets::angle_dial_row(ui, tl!("Angle"), &mut a, -180.0..=180.0).changed() {
            t.angle = f64::from(a);
        }
        if let Some(side) = side {
            let width = |ui: &mut egui::Ui, label: &str, w: &mut f64, lo: f64| {
                let mut px = (*w * side) as f32;
                if crate::widgets::slider_row(ui, label, &mut px, 0.0..=side as f32, "px", None).changed() {
                    *w = (f64::from(px) / side).clamp(lo, 1.0);
                }
            };
            width(ui, tl!("Focus"), &mut t.focus, 0.0);
            width(ui, tl!("Transition"), &mut t.transition, 0.01);
        }
        *t = t.clean();
    }
    if *pin != before {
        set_pins(f, &list);
        select(f, Some(i));
    }
}

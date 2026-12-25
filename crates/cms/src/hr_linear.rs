//! fork(colour): a profile in linear light and the same colours with an ordinary tone curve
//! (UPSTREAM.md › Fixes from the full app test: 32 Bits/Channel). A 32-bit document keeps the tone
//! curve it had, so it looks the same; only one tagged with a linear profile (OpenEXR, HDR,
//! Photoshop's 32-bit files) holds linear light.

use crate::builtin::{Builtin, linear_gray};
use crate::curve::{Curve, srgb_trc};
use crate::profile::{ColorSpace, Profile};

impl Profile {
    /// Whether the values of this RGB or Gray profile are linear light.
    pub fn is_linear_light(&self) -> bool {
        match self.color_space {
            ColorSpace::Rgb => self.is_matrix_shaper() && self.trc.as_ref().is_some_and(|t| t.iter().all(Curve::is_identity)),
            ColorSpace::Gray => self.gray_trc.as_ref().is_some_and(Curve::is_identity),
            _ => false,
        }
    }

    /// The same primaries in linear light: linear sRGB when they can't be told (a table profile).
    pub fn linear_light(&self) -> Profile {
        if self.is_linear_light() {
            return self.clone();
        }
        if self.color_space == ColorSpace::Gray {
            return linear_gray().clone();
        }
        if self.color_space != ColorSpace::Rgb || !self.is_matrix_shaper() || self.same_primaries(Builtin::Srgb.profile()) {
            return Builtin::LinearSrgb.profile().clone();
        }
        let mut p = self.clone();
        p.trc = Some([Curve::Gamma(1.0), Curve::Gamma(1.0), Curve::Gamma(1.0)]);
        p.description = format!("{} (Linear)", self.description);
        p.with_encoded_bytes()
    }

    /// The everyday profile of a linear one: sRGB for linear sRGB, otherwise its primaries with
    /// the sRGB curve (sGray for gray).
    pub fn everyday_light(&self) -> Profile {
        if !self.is_linear_light() {
            return self.clone();
        }
        if self.color_space == ColorSpace::Gray {
            return Builtin::SGray.profile().clone();
        }
        if self.same_primaries(Builtin::Srgb.profile()) {
            return Builtin::Srgb.profile().clone();
        }
        let mut p = self.clone();
        p.trc = Some([srgb_trc(), srgb_trc(), srgb_trc()]);
        p.description = format!("{} (sRGB curve)", self.description.trim_end_matches(" (Linear)"));
        p.with_encoded_bytes()
    }

    fn same_primaries(&self, other: &Profile) -> bool {
        match (&self.matrix, &other.matrix) {
            (Some(a), Some(b)) => a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() < 1e-3),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_everyday_twins_undo_each_other() {
        for b in [Builtin::Srgb, Builtin::DisplayP3, Builtin::AdobeRgbCompat, Builtin::SGray] {
            let p = b.profile();
            let lin = p.linear_light();
            assert!(lin.is_linear_light() && !p.is_linear_light(), "{b:?}");
            assert!(!lin.everyday_light().is_linear_light(), "{b:?}");
        }
        assert!(Builtin::Srgb.profile().linear_light().same_colors(Builtin::LinearSrgb.profile()));
        assert!(Builtin::LinearSrgb.profile().everyday_light().same_colors(Builtin::Srgb.profile()));
    }
}

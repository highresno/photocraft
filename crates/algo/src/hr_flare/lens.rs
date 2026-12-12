//! fork(pixel-effects): ghosts from lens data (UPSTREAM.md › Lens Flare). Each lens is a small prescription of
//! our own (curvature, thickness, glass index per surface). A ghost is light reflected twice,
//! back at surface `j` and forward again at surface `i`, before reaching the sensor. Tracing two
//! paraxial rays along that path (the matrix method of Lee & Eisemann 2013, from the paper) gives
//! where the ghost sits on the axis through the optical centre (its magnification) and how large
//! the aperture's image is there; the two surfaces' anti-reflection coatings give its colour.

use super::{HrCoating, HrFlareLens};

/// One surface: curvature (1/radius, mm⁻¹; 0 = flat), distance to the next (mm), index after.
struct Surf {
    c: f64,
    d: f64,
    n: f64,
}

const fn s(r: f64, d: f64, n: f64) -> Surf {
    Surf { c: if r == 0.0 { 0.0 } else { 1.0 / r }, d, n }
}

const ZOOM: &[Surf] = &[
    s(95.0, 2.2, 1.85),
    s(48.0, 9.0, 1.60),
    s(-420.0, 0.3, 1.0),
    s(44.0, 6.0, 1.72),
    s(120.0, 4.0, 1.0),
    s(-160.0, 1.4, 1.80),
    s(22.0, 5.5, 1.0),
    s(-30.0, 1.2, 1.62),
    s(32.0, 4.2, 1.85),
    s(-210.0, 3.0, 1.0),
    s(0.0, 3.0, 1.0),
    s(60.0, 4.5, 1.59),
    s(-38.0, 1.3, 1.85),
    s(-95.0, 0.4, 1.0),
    s(34.0, 5.0, 1.50),
    s(-70.0, 2.0, 1.0),
    s(-26.0, 1.4, 1.83),
    s(-60.0, 38.0, 1.0),
];

const PRIME35: &[Surf] = &[
    s(52.0, 2.0, 1.70),
    s(26.0, 7.5, 1.0),
    s(48.0, 6.0, 1.80),
    s(-180.0, 3.0, 1.0),
    s(0.0, 4.0, 1.0),
    s(-24.0, 1.3, 1.70),
    s(70.0, 5.0, 1.75),
    s(-32.0, 0.4, 1.0),
    s(90.0, 4.5, 1.62),
    s(-55.0, 36.0, 1.0),
];

const PRIME105: &[Surf] = &[
    s(62.0, 7.0, 1.50),
    s(-180.0, 0.5, 1.0),
    s(40.0, 6.5, 1.60),
    s(-300.0, 2.0, 1.72),
    s(28.0, 9.0, 1.0),
    s(0.0, 12.0, 1.0),
    s(-45.0, 2.0, 1.65),
    s(-80.0, 58.0, 1.0),
];

const ANAMORPHIC: &[Surf] = &[
    s(140.0, 4.0, 1.62),
    s(-260.0, 6.0, 1.0),
    s(-90.0, 2.5, 1.52),
    s(75.0, 10.0, 1.0),
    s(58.0, 6.0, 1.70),
    s(-200.0, 3.0, 1.0),
    s(0.0, 4.0, 1.0),
    s(-30.0, 1.5, 1.75),
    s(45.0, 6.0, 1.62),
    s(-42.0, 40.0, 1.0),
];

fn prescription(lens: HrFlareLens) -> &'static [Surf] {
    match lens {
        HrFlareLens::Zoom => ZOOM,
        HrFlareLens::Prime35 => PRIME35,
        HrFlareLens::Prime105 => PRIME105,
        HrFlareLens::Anamorphic => ANAMORPHIC,
    }
}

fn n_before(l: &[Surf], i: usize) -> f64 {
    if i == 0 { 1.0 } else { l.get(i - 1).map_or(1.0, |p| p.n) }
}

/// Refraction at a surface of curvature `c` (as met along the path) from index `n1` to `n2`.
fn refract(y: f64, u: f64, n1: f64, n2: f64, c: f64) -> f64 {
    (n1 * u - (n2 - n1) * c * y) / n2
}

/// The ray (y, u) at the last surface after the direct path, without the final gap.
fn direct(l: &[Surf], mut y: f64, mut u: f64) -> (f64, f64) {
    for (i, sf) in l.iter().enumerate() {
        u = refract(y, u, n_before(l, i), sf.n, sf.c);
        if i + 1 < l.len() {
            y += sf.d * u;
        }
    }
    (y, u)
}

/// The ray after the ghost path: reflected back at `j`, forward again at `i` (i < j).
fn ghost(l: &[Surf], i: usize, j: usize, mut y: f64, mut u: f64) -> (f64, f64) {
    // Forward to j.
    for k in 0..j {
        let sf = &l[k];
        u = refract(y, u, n_before(l, k), sf.n, sf.c);
        y += sf.d * u;
    }
    // Back off j (hit from the front).
    u += 2.0 * l[j].c * y;
    // Backward to i, refracting through the surfaces between (their curvature turns round).
    let mut k = j;
    while k > i + 1 {
        k -= 1;
        y += l[k].d * u;
        u = refract(y, u, l[k].n, n_before(l, k), -l[k].c);
    }
    y += l[i].d * u;
    // Forward again off i (hit from behind).
    u -= 2.0 * l[i].c * y;
    y += l[i].d * u;
    for (k, sf) in l.iter().enumerate().skip(i + 1) {
        u = refract(y, u, n_before(l, k), sf.n, sf.c);
        if k + 1 < l.len() {
            y += sf.d * u;
        }
    }
    (y, u)
}

/// Reflectance (per RGB wavelength) of the interface between indices `a` and `b` with `coating`.
fn reflectance(a: f64, b: f64, coating: HrCoating, shift: f64, index: usize) -> [f64; 3] {
    let (n0, ns) = (a.min(b), a.max(b));
    let bare = ((ns - n0) / (ns + n0)).powi(2);
    if (ns - n0).abs() < 1e-6 {
        return [0.0; 3];
    }
    let design = match coating {
        HrCoating::Uncoated => return [bare; 3],
        HrCoating::Single => 550.0,
        HrCoating::Multi => 450.0 + ((index * 73) % 200) as f64,
        HrCoating::Vintage => 680.0,
    } + shift;
    let nc: f64 = 1.38;
    let r01 = (n0 - nc) / (n0 + nc);
    let r12 = (nc - ns) / (nc + ns);
    let scale = if coating == HrCoating::Multi { 0.4 } else { 1.0 };
    [610.0, 550.0, 465.0].map(|lambda: f64| {
        let delta2 = std::f64::consts::PI * design.max(200.0) / lambda;
        let c = delta2.cos();
        let num = r01 * r01 + r12 * r12 + 2.0 * r01 * r12 * c;
        let den = 1.0 + r01 * r01 * r12 * r12 + 2.0 * r01 * r12 * c;
        // A thin coating never reflects less than a trace; vintage ones more.
        (num / den).max(bare * 0.03) * scale
    })
}

/// A ghost: where it sits along the axis (0 = the flare, 1 = the optical centre, through to the
/// other side), its radius as a fraction of the image's shorter side, its strength and colour.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LensGhost {
    pub t: f32,
    pub r: f32,
    pub strength: f32,
    pub rgb: [f32; 3],
}

/// The `count` strongest ghosts of `lens` with `coating`.
pub(crate) fn ghosts(lens: HrFlareLens, coating: HrCoating, shift: f32, count: usize) -> Vec<LensGhost> {
    let l = prescription(lens);
    let n = l.len();
    let (yl, ul) = direct(l, 1.0, 0.0);
    let bfd = if ul.abs() > 1e-9 { (-yl / ul).clamp(5.0, 400.0) } else { 50.0 };
    let f = if ul.abs() > 1e-9 { (-1.0 / ul).abs().clamp(5.0, 2000.0) } else { 50.0 };
    let sensor = |(y, u): (f64, f64)| y + bfd * u;
    // A small field angle; heights are linear in it, so magnifications don't depend on it.
    let theta = 0.01;
    let yd = sensor(direct(l, 0.0, theta));
    let aperture = f / (2.0 * 2.8);
    let mut out: Vec<(f64, LensGhost)> = Vec::new();
    for j in 1..n {
        for i in 0..j {
            let ri = reflectance(n_before(l, i), l[i].n, coating, f64::from(shift), i);
            let rj = reflectance(n_before(l, j), l[j].n, coating, f64::from(shift), j);
            let rgb = [ri[0] * rj[0], ri[1] * rj[1], ri[2] * rj[2]];
            let mean = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
            if mean <= 1e-12 {
                continue;
            }
            let yg = sensor(ghost(l, i, j, 0.0, theta));
            let m = if yd.abs() > 1e-12 { yg / yd } else { 0.0 };
            let rm = sensor(ghost(l, i, j, aperture, 0.0)).abs();
            if !m.is_finite() || !rm.is_finite() {
                continue;
            }
            // The aperture's image, as a fraction of a sensor whose shorter side spans ±f/2.
            let r = (rm / f).clamp(0.004, 0.9);
            // Light spread over the ghost's area: small ghosts are bright.
            let power = mean * (0.02 / r).powi(2).min(400.0);
            let peak = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-12);
            let col = rgb.map(|c| (c / peak) as f32);
            out.push((power, LensGhost { t: (1.0 - m).clamp(-3.0, 4.0) as f32, r: r as f32, strength: 0.0, rgb: col }));
        }
    }
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.truncate(count.clamp(1, 32));
    let top = out.first().map_or(1.0, |g| g.0).max(1e-12);
    out.into_iter().map(|(p, g)| LensGhost { strength: ((p / top).powf(0.45) * 0.7) as f32, ..g }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lens_and_coating_gives_finite_ghosts() {
        for lens in HrFlareLens::ALL {
            for coating in HrCoating::ALL {
                let g = ghosts(lens, coating, 0.0, 12);
                assert!(!g.is_empty());
                assert!(g.iter().all(|g| g.t.is_finite() && g.r > 0.0 && g.strength.is_finite() && g.rgb.iter().all(|c| c.is_finite())));
            }
        }
    }

    #[test]
    fn a_single_coating_tints_ghosts_but_bare_glass_does_not() {
        let bare = reflectance(1.0, 1.6, HrCoating::Uncoated, 0.0, 0);
        assert!((bare[0] - bare[2]).abs() < 1e-12);
        let coated = reflectance(1.0, 1.6, HrCoating::Single, 0.0, 0);
        assert!(coated[1] < coated[0] && coated[1] < coated[2], "green is suppressed most: {coated:?}");
    }
}

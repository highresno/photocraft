//! fork(vector-effects): Lattice Warp: the grid, its presets and how it bends a path (part of
//! `hr_vector_fx_more`).

use super::{Lattice, densified, fin, from_cubics, map_cubic};
use vectorcraft_geom::{PathData, Point};

// ---- Lattice Warp ----

pub(super) fn cr(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(-t3 + 2.0 * t2 - t) / 2.0, (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0, (-3.0 * t3 + 4.0 * t2 + t) / 2.0, (t3 - t2) / 2.0]
}

/// How far the lattice moves the point at grid position (`u`, `v`) (cells; clamped to the grid).
pub(super) fn displacement(l: &Lattice, u: f64, v: f64) -> [f64; 2] {
    let (cols, rows) = (l.cols as usize, l.rows as usize);
    let u = if u.is_finite() { u.clamp(0.0, cols as f64) } else { 0.0 };
    let v = if v.is_finite() { v.clamp(0.0, rows as f64) } else { 0.0 };
    let at = |i: isize, j: isize| -> [f64; 2] {
        let i = i.clamp(0, cols as isize) as usize;
        let j = j.clamp(0, rows as isize) as usize;
        l.points.get(j * (cols + 1) + i).copied().unwrap_or([0.0, 0.0])
    };
    let i0 = (u.floor() as usize).min(cols.saturating_sub(1)) as isize;
    let j0 = (v.floor() as usize).min(rows.saturating_sub(1)) as isize;
    let (fu, fv) = (u - i0 as f64, v - j0 as f64);
    let mut d = [0.0, 0.0];
    if l.mode == "linear" {
        for (dj, wv) in [(0, 1.0 - fv), (1, fv)] {
            for (di, wu) in [(0, 1.0 - fu), (1, fu)] {
                let p = at(i0 + di, j0 + dj);
                d[0] += wu * wv * p[0];
                d[1] += wu * wv * p[1];
            }
        }
        return d;
    }
    let (wu, wv) = (cr(fu), cr(fv));
    for (b, wb) in wv.iter().enumerate() {
        for (a, wa) in wu.iter().enumerate() {
            let p = at(i0 + a as isize - 1, j0 + b as isize - 1);
            d[0] += wa * wb * p[0];
            d[1] += wa * wb * p[1];
        }
    }
    d
}

/// Where the lattice moves document point `q`.
pub fn lattice_point(l: &Lattice, q: [f64; 2]) -> [f64; 2] {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let u = (q[0] - l.rect[0]) / w * f64::from(l.cols);
    let v = (q[1] - l.rect[1]) / h * f64::from(l.rows);
    let d = displacement(l, u, v);
    [q[0] + d[0], q[1] + d[1]]
}

/// Where each lattice point is now (row by row), for drawing the grid.
pub fn lattice_grid(l: &Lattice) -> Vec<[f64; 2]> {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let mut out = Vec::new();
    for j in 0..=l.rows {
        for i in 0..=l.cols {
            let base = [l.rect[0] + w * f64::from(i) / f64::from(l.cols), l.rect[1] + h * f64::from(j) / f64::from(l.rows)];
            let d = l.points.get((j * (l.cols + 1) + i) as usize).copied().unwrap_or([0.0, 0.0]);
            out.push([base[0] + d[0], base[1] + d[1]]);
        }
    }
    out
}

/// The offsets for a lattice of `cols` × `rows` cells that bends the shapes as `l` does now.
pub fn lattice_resampled(l: &Lattice, cols: u32, rows: u32) -> Vec<[f64; 2]> {
    let (cols, rows) = (cols.clamp(1, 16), rows.clamp(1, 16));
    let mut out = Vec::new();
    for j in 0..=rows {
        for i in 0..=cols {
            out.push(displacement(l, f64::from(i) / f64::from(cols) * f64::from(l.cols), f64::from(j) / f64::from(rows) * f64::from(l.rows)));
        }
    }
    out
}

/// The lattice presets: (id, label).
pub const LATTICE_PRESETS: [(&str, &str); 8] =
    [("arc", "Arc"), ("arch", "Arch"), ("bulge", "Bulge"), ("squeeze", "Squeeze"), ("flag", "Flag"), ("wave", "Wave"), ("fish", "Fish"), ("rise", "Rise")];

/// The offsets of preset `preset` with strength `bend` (−1 to 1) for a lattice of `l`'s size.
pub fn lattice_preset(l: &Lattice, preset: &str, bend: f64) -> Vec<[f64; 2]> {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let b = fin(bend, -1.0, 1.0, 0.5);
    let mut out = Vec::new();
    for j in 0..=l.rows {
        for i in 0..=l.cols {
            let s = f64::from(i) / f64::from(l.cols);
            let t = f64::from(j) / f64::from(l.rows);
            let (x, y) = (2.0 * s - 1.0, 2.0 * t - 1.0);
            let pi = std::f64::consts::PI;
            let d = match preset {
                "arc" => [0.0, -b * h * 0.5 * (1.0 - x * x)],
                "arch" => [0.0, -b * h * 0.5 * (1.0 - x * x) * (1.0 - t * 0.5)],
                "bulge" => [b * w * 0.25 * x * (1.0 - y * y), b * h * 0.25 * y * (1.0 - x * x)],
                "squeeze" => [-b * w * 0.25 * x * (1.0 - y * y), 0.0],
                "flag" => [0.0, b * h * 0.2 * (2.0 * pi * s).sin() * s],
                "wave" => [0.0, b * h * 0.2 * (2.0 * pi * s).sin()],
                "fish" => [0.0, b * h * 0.35 * y * ((pi * s).sin() - 0.6 * s)],
                "rise" => [0.0, -b * h * 0.3 * (pi * (s - 0.5)).sin()],
                _ => [0.0, 0.0],
            };
            out.push(d);
        }
    }
    out
}

pub(super) fn lattice(g: &PathData, l: &Lattice) -> PathData {
    let cell = ((l.rect[2] - l.rect[0]) / f64::from(l.cols)).min((l.rect[3] - l.rect[1]) / f64::from(l.rows));
    let f = |q: Point| {
        let r = lattice_point(l, [q.x, q.y]);
        Point::new(r[0], r[1])
    };
    let subs = g
        .subpaths
        .iter()
        .map(|sp| from_cubics(&densified(sp, (cell / 4.0).max(0.5)).iter().map(|k| map_cubic(k, &f)).collect::<Vec<_>>(), sp.closed))
        .collect();
    PathData::new(subs)
}

//! fork(ai-upscale): AI Upscale's Faithful model, VOSR 2.0 (Apache-2.0; ONNX export by moonbox-dev,
//! 8-bit weights, about 2 GB), a one-step diffusion model trained to restore, not to invent.
//!
//! The model redraws a 512 × 512 picture that was enlarged four times. Any size works: the image is
//! done in such tiles, which overlap ([`GRID`]) and fade into each other. Seams stay
//! invisible because every tile gets the same noise at the same place of the whole image and is
//! brought back to the original's own colours before the tiles are blended.
//!
//! Then the result is checked against the original: scaled down again it should be the same picture,
//! so most of what differs is put back ([`KEEP`]). In our measurements that brings details closer to
//! the truth on clean images; on JPEG pictures with visible blocks it would bring the damage back,
//! so [`blockiness`] turns it down.

use std::sync::Mutex;

use ort::session::{Session, SessionInputValue};

use crate::native::{Outputs, f32_input, fail, lock, open, open_cpu, run};
use crate::packs::{File, Pack, Runtime};
use crate::tiles::{Grid, Place, Px, Tile, add, cubic, match_colours, minus};
use crate::{Error, Image};

macro_rules! part {
    ($name:literal) => {
        concat!("https://huggingface.co/moonbox-dev/VOSR-ONNX/resolve/46811283f2b767d9d634cdd3d8e465594712df61/int8/", $name, "/model.onnx")
    };
}

pub(crate) const FILES: [File; 4] = [
    ("image_encoder.onnx", part!("image_encoder"), 460_494_444, "991f96af4a0dedf5da19d5a69a8c77f106138cacffdc82fadeef2397dd3c37cd"),
    ("vae_encoder.onnx", part!("vae_encoder"), 38_701_657, "c3efac4d5f173692c45002aa90d79f155898697db73cfcef1fb90a56d07ea161"),
    ("transformer.onnx", part!("transformer"), 1_409_190_442, "e38ab963051515bdc39fb1a096d8eb3ee895355cdc1b658bbd7ce9fa3af8bd62"),
    ("vae_decoder.onnx", part!("vae_decoder"), 50_689_496, "3ca755f97a8d57ad5f793c757f0d3a65200067d98528f110d765b4b28ef989ba"),
];
pub(crate) static PACK: Pack = Pack::new("vosr-2.0-int8", &FILES, Runtime::No);

/// The model's fixed picture side.
const SIDE: usize = 512;
/// The model was trained to enlarge four times.
const GRID: Grid = Grid { side: SIDE, overlap: 64, factor: 4 };
/// Pixels of the model's picture per latent cell.
const CELL: usize = 8;
/// How much of the difference from the original is put back on a clean image.
const KEEP: f32 = 0.7;

pub(crate) struct Model {
    /// In [`FILES`] order.
    parts: [Session; 4],
    cpu: bool,
}

pub(crate) static MODEL: Mutex<Option<Model>> = Mutex::new(None);

pub(crate) fn release() {
    *lock(&MODEL) = None;
}

/// `img` enlarged by `scale` (2 or 4), handed to `sink(first row, rows)` in bands from the top.
/// `skip(x, y, side)` answers whether a square of the original doesn't matter (nothing shows there):
/// it is enlarged plainly. `tick(done)` gets the share done and stops the run by answering false.
///
/// Twice the size is also made through four times: scaled back down that came out clearly closer to the
/// truth than giving the model a picture enlarged twice.
pub(crate) fn upscale(
    img: Image<'_>,
    scale: usize,
    seed: u64,
    skip: &dyn Fn(usize, usize, usize) -> bool,
    tick: &dyn Fn(f32) -> bool,
    sink: &mut dyn FnMut(usize, &[Px]),
) -> Result<(), Error> {
    let keep = KEEP * clean_share(blockiness(img));
    let mut guard = lock(&MODEL);
    let total = GRID.places(img).len().max(1);
    let mut done = 0usize;
    GRID.stitch(
        img,
        scale == 2,
        &mut |at| {
            if !tick(done as f32 / total as f32) {
                return Err(fail("cancelled"));
            }
            done += 1;
            let up = GRID.enlarged(img, at);
            if skip(at.x / GRID.factor, at.y / GRID.factor, GRID.small()) {
                return Ok(up);
            }
            restore(&mut guard, &GRID.original(img, at), up, at, seed, keep)
        },
        sink,
    )
}

/// The model's version of a tile (`up`: enlarged plainly, `small`: its original pixels).
fn restore(model: &mut Option<Model>, small: &Tile, up: Tile, at: Place, seed: u64, keep: f32) -> Result<Tile, Error> {
    let mut sr = redraw(model, &up, at, seed)?;
    match_colours(&mut sr, &up);
    if keep > 0.0 {
        let rest = minus(small, &cubic(&sr, small.side));
        add(&mut sr, &cubic(&rest, SIDE), keep);
    }
    for p in &mut sr.px {
        *p = p.map(|v| v.clamp(0.0, 1.0));
    }
    Ok(sr)
}

/// Runs the model, and once more on the processor if the graphics card can't (an error, or an
/// answer that isn't a picture).
fn redraw(model: &mut Option<Model>, up: &Tile, at: Place, seed: u64) -> Result<Tile, Error> {
    if model.is_none() {
        *model = Some(load(false)?);
    }
    let m = model.as_mut().ok_or(Error::NotReady)?;
    match infer(m, up, at, seed) {
        Err(_) if !m.cpu => {
            *model = None;
            let m = model.insert(load(true)?);
            infer(m, up, at, seed)
        }
        r => r,
    }
}

fn load(cpu: bool) -> Result<Model, Error> {
    let part = |i: usize| -> Result<Session, Error> {
        let p = PACK.file(i).ok_or(Error::NotReady)?;
        if cpu { open_cpu(&p) } else { open(&p) }
    };
    Ok(Model { parts: [part(0)?, part(1)?, part(2)?, part(3)?], cpu })
}

fn infer(m: &mut Model, up: &Tile, at: Place, seed: u64) -> Result<Tile, Error> {
    let n = SIDE * SIDE;
    let mut x = vec![0.0f32; 3 * n];
    for (i, p) in up.px.iter().enumerate() {
        for (c, v) in p.iter().enumerate() {
            if let Some(o) = x.get_mut(c * n + i) {
                *o = v.clamp(0.0, 1.0) * 2.0 - 1.0;
            }
        }
    }
    let shape = vec![1, 3, SIDE as i64, SIDE as i64];
    let [encoder, vae, transformer, decoder] = &mut m.parts;
    let (tokens_shape, tokens) = first(run(encoder, vec![("lq".into(), f32_input(shape.clone(), x.clone())?)])?)?;
    let (latent_shape, latent) = first(run(vae, vec![("lq".into(), f32_input(shape, x)?)])?)?;
    let noise = noise(&latent_shape, at, seed, latent.len());
    let inputs: Vec<(String, SessionInputValue<'static>)> = vec![
        ("lq_latent".into(), f32_input(latent_shape.clone(), latent)?),
        ("noise".into(), f32_input(latent_shape, noise)?),
        ("tokens".into(), f32_input(tokens_shape, tokens)?),
    ];
    let (z_shape, z) = first(run(transformer, inputs)?)?;
    let (_, image) = first(run(decoder, vec![("latent".into(), f32_input(z_shape, z)?)])?)?;
    if image.len() != 3 * n || image.iter().any(|v| !v.is_finite()) {
        return Err(fail("the model's answer is not a picture"));
    }
    let px = (0..n).map(|i| [0, 1, 2].map(|c| (image.get(c * n + i).copied().unwrap_or(0.0) + 1.0) / 2.0)).collect();
    Ok(Tile { side: SIDE, px })
}

fn first(outs: Outputs) -> Result<(Vec<i64>, Vec<f32>), Error> {
    outs.into_iter().next().map(|(_, s, d)| (s, d)).ok_or_else(|| fail("a model part gave no answer"))
}

/// Standard normal noise fixed to the place in the whole image, so tiles agree where they overlap.
fn noise(shape: &[i64], at: Place, seed: u64, len: usize) -> Vec<f32> {
    let dim = |i: usize| shape.get(i).and_then(|d| usize::try_from(*d).ok()).unwrap_or(1).max(1);
    let (h, w) = (dim(2), dim(3));
    (0..len)
        .map(|i| {
            let (c, y, x) = (i / (h * w), i / w % h, i % w);
            let cell = ((c as u64) << 56) ^ (((at.y / CELL + y) as u64) << 28) ^ (at.x / CELL + x) as u64;
            let a = scramble(seed ^ scramble(cell));
            let b = scramble(a);
            let unit = |v: u64| (v >> 11) as f64 / (1u64 << 53) as f64;
            ((-2.0 * (1.0 - unit(a)).ln()).sqrt() * (std::f64::consts::TAU * unit(b)).cos()) as f32
        })
        .collect()
}

/// SplitMix64.
fn scramble(v: u64) -> u64 {
    let mut z = v.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// How much stronger the steps between neighbouring pixels are at every eighth pixel than elsewhere:
/// about 1 for a clean picture, more for one with visible JPEG blocks.
fn blockiness(img: Image<'_>) -> f32 {
    let grey = |x: usize, y: usize| img.px.get(y * img.w + x).map_or(0.0, |p| 0.3 * p[0] + 0.6 * p[1] + 0.1 * p[2]);
    // Real edges are stronger than block edges: they count no more than this.
    const STEP: f32 = 0.06;
    let ratio = |long: usize, across: usize, at: &dyn Fn(usize, usize) -> f32| -> f32 {
        if long < 24 || across < 8 {
            return 1.0;
        }
        let mut sums = [0.0f64; 8];
        let mut counts = [0usize; 8];
        for a in (0..across).step_by((across / 512).max(1)) {
            for l in 0..long - 1 {
                let d = (at(l + 1, a) - at(l, a)).abs().min(STEP);
                if let (Some(s), Some(c)) = (sums.get_mut(l % 8), counts.get_mut(l % 8)) {
                    *s += f64::from(d);
                    *c += 1;
                }
            }
        }
        let mut means: Vec<f64> = sums.iter().zip(counts).map(|(s, c)| s / c.max(1) as f64).collect();
        means.sort_by(f64::total_cmp);
        match (means.get(3), means.last()) {
            (Some(mid), Some(top)) if *mid > 1e-5 => (top / mid) as f32,
            _ => 1.0,
        }
    };
    let across = ratio(img.w, img.h, &|l, a| grey(l, a));
    let down = ratio(img.h, img.w, &|l, a| grey(a, l));
    across.min(down)
}

/// How far a picture with `blockiness` counts as clean (`0..=1`). Measured: clean pictures and JPEGs of
/// quality 90 give 1.01–1.07, quality 50 1.11–1.28, quality 30 1.17–1.43.
fn clean_share(blockiness: f32) -> f32 {
    ((1.16 - blockiness) / 0.1).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_belongs_to_the_place_not_the_tile() {
        let shape = [1, 16, 64, 64];
        let a = noise(&shape, Place { x: 0, y: 0 }, 1, 16 * 64 * 64);
        let b = noise(&shape, Place { x: 448, y: 0 }, 1, 16 * 64 * 64);
        for y in 0..64 {
            assert_eq!(a[y * 64 + 56..y * 64 + 64], b[y * 64..y * 64 + 8], "the shared columns");
        }
        let mean = a.iter().sum::<f32>() / a.len() as f32;
        let var = a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32;
        assert!(mean.abs() < 0.02 && (var - 1.0).abs() < 0.03);
        assert_ne!(a, noise(&shape, Place { x: 0, y: 0 }, 2, 16 * 64 * 64));
    }

    #[test]
    fn jpeg_blocks_are_told_from_clean_pictures() {
        let (w, h) = (96, 96);
        let smooth: Vec<Px> = (0..w * h).map(|i| [((i % w) as f32 * 0.11).sin() * 0.2 + 0.5 + ((i / w) as f32 * 0.09).cos() * 0.2; 3]).collect();
        // Each 8 x 8 block a little lighter or darker than it was.
        let blocks: Vec<Px> = smooth.iter().enumerate().map(|(i, p)| p.map(|v| v + if (i % w / 8 + i / w / 8) % 2 == 0 { 0.02 } else { -0.02 })).collect();
        assert_eq!(clean_share(blockiness(Image { w, h, px: &smooth })), 1.0);
        assert_eq!(clean_share(blockiness(Image { w, h, px: &blocks })), 0.0);
        assert_eq!(blockiness(Image { w: 2, h: 2, px: &smooth[..4] }), 1.0);
    }

    /// Runs the real model on a picture, for a look at the result: `UPSCALE_IN=a.png UPSCALE_OUT=b.png`
    /// (and `UPSCALE_SCALE`, `UPSCALE_CREATIVITY` for the Creative model), with the models in
    /// `PHOTOCRAFT_MODELS_DIR`.
    #[test]
    #[ignore = "needs the downloaded models"]
    fn upscale_a_picture() {
        let var = |k: &str| std::env::var(k).ok();
        let (w, h, px) = crate::genfill::read_png(std::path::Path::new(&var("UPSCALE_IN").unwrap())).unwrap();
        let img = Image { w, h, px: &px };
        let scale = var("UPSCALE_SCALE").map_or(4, |s| s.parse().unwrap());
        println!("blockiness {:.3}, clean {:.2}", blockiness(img), clean_share(blockiness(img)));
        let mut out = Vec::new();
        let tick = |f: f32| {
            println!("{:.0} %", f * 100.0);
            true
        };
        let mut sink = |_: usize, rows: &[Px]| out.extend_from_slice(rows);
        match var("UPSCALE_CREATIVITY") {
            Some(c) => crate::kandinsky::upscale(img, scale, c.parse().unwrap(), 1, &|_, _, _| false, &tick, &mut sink).unwrap(),
            None if var("UPSCALE_LOOK").is_some() => return,
            None => upscale(img, scale, 1, &|_, _, _| false, &tick, &mut sink).unwrap(),
        }
        crate::genfill::write_png(std::path::Path::new(&var("UPSCALE_OUT").unwrap()), w * scale, h * scale, &|i| out[i].map(crate::genfill::to8)).unwrap();
    }
}

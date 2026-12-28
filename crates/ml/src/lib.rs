//! fork(ai-selection): local AI models (docs/fork/ai-selection.md). Selection is this crate's core;
//! Generative Fill, Image Trace and the pixel effects reuse its download and runtime.
//!
//! Open models run through ONNX Runtime (on the graphics card through DirectML on Windows, else
//! on the CPU; see `native::open`):
//!
//! - **SAM 2.1** (Meta, Hiera-Small, Apache-2.0): "select the thing I clicked or boxed". The
//!   image encoder runs once per image (cached by pixel hash); each click or box then only runs
//!   the small prompt decoder.
//! - **BiRefNet lite** (ZhengPeng7, MIT): Select Subject / background removal, with soft edges
//!   around hair and fur.
//! - **LaMa** (big-lama, Samsung AI, Apache-2.0): the Remove tool's fill. It understands
//!   structure (lines, edges, repeating shapes) that the classical patch fill can't continue.
//! - **VOSR 2.0** and **Kandinsky ImageSR 2.0** (AI Upscale), see `vosr.rs` and `kandinsky.rs`.
//! - **Real-ESRGAN** (Image Trace clean-up) and **Depth Anything V2** (Volumetric Light), see
//!   `upscale.rs` and `depth.rs`.
//!
//! Nothing here runs until the app calls [`enable`] (the desktop app does at start-up; tests,
//! the CLI and the web build never do). The weights are not in the repository: [`enable`]
//! downloads them once into the models folder in the background. Until they are there, every
//! call answers [`Error::NotReady`] and the callers fall back to the classical algorithms.
//!
//! This crate depends on nothing in the workspace, so upstream syncs never touch it.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(not(target_arch = "wasm32"))]
mod genfill;
#[cfg(not(target_arch = "wasm32"))]
mod kandinsky; // fork(ai-upscale): AI Upscale › Creative
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
mod packs; // fork(ai-upscale): models downloaded on request, and stable-diffusion.cpp
#[cfg(not(target_arch = "wasm32"))]
mod prep;
#[cfg(not(target_arch = "wasm32"))]
mod tiles; // fork(ai-upscale): an image enlarged in tiles
#[cfg(not(target_arch = "wasm32"))]
mod vosr; // fork(ai-upscale): AI Upscale › Faithful
#[cfg(not(target_arch = "wasm32"))]
mod upscale; // fork(image-trace): AI clean-up for Image Trace
#[cfg(not(target_arch = "wasm32"))]
mod cloud;
#[cfg(not(target_arch = "wasm32"))]
mod depth;

/// Side of the square image both models take.
pub const INPUT: usize = 1024;

/// A straight RGB image (`0..=1`), row-major. Any size: it is stretched to the model's input.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub w: usize,
    pub h: usize,
    pub px: &'a [[f32; 3]],
}

/// A model's answer over the whole input image (stretched), `w × h` values row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    /// SAM: logits (inside where `> 0`). BiRefNet: probabilities `0..=1`.
    pub v: Vec<f32>,
}

impl Mask {
    /// Bilinear sample at normalised image position `(u, v)` (`0..=1` across the image).
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if self.w == 0 || self.h == 0 || self.v.len() < self.w * self.h {
            return 0.0;
        }
        let (u, v) = (if u.is_finite() { u } else { 0.0 }, if v.is_finite() { v } else { 0.0 });
        let fx = (u * self.w as f32 - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (v * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |x: usize, y: usize| self.v.get(y * self.w + x).copied().unwrap_or(0.0);
        let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
        let bottom = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

/// What SAM should segment, in normalised image coordinates (`0..=1`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Prompt {
    /// Clicks: `(u, v, positive)`. Negative clicks mark what is not part of the object.
    pub points: Vec<(f32, f32, bool)>,
    /// A box `[u0, v0, u1, v1]` around the object.
    pub rect: Option<[f32; 4]>,
}

/// Why a model gave no answer. Callers fall back to the classical algorithms on any of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// [`enable`] was never called (tests, CLI, web) or the user switched AI off.
    Off,
    /// The model is still downloading, or its download failed.
    NotReady,
    /// The model ran but failed (bad file, unexpected tensors). Carries the reason.
    Failed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Off => write!(f, "AI models are off"),
            Error::NotReady => write!(f, "AI model not downloaded yet"),
            Error::Failed(why) => write!(f, "AI model failed: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// Switches the models on and starts downloading any that are missing, in the background.
/// `PHOTOCRAFT_AI=0` keeps them off; `PHOTOCRAFT_MODELS_DIR` overrides the models folder.
pub fn enable() {
    #[cfg(not(target_arch = "wasm32"))]
    native::enable();
}

/// fork(ai-selection): the latest message about an AI model that could not be used (still downloading, failed),
/// once, for the status bar. The caller fell back to the classic method.
pub fn take_notice() -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::take_notice();
    #[cfg(target_arch = "wasm32")]
    None
}

/// Whether [`enable`] switched the models on.
pub fn enabled() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::enabled();
    #[cfg(target_arch = "wasm32")]
    false
}

/// One line per model: ready, downloading or failed (for logs and an About/status line).
pub fn status() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    return native::status();
    #[cfg(target_arch = "wasm32")]
    String::from("AI models are not available in the browser")
}

/// BiRefNet: how likely each pixel belongs to the image's main subject.
pub fn subject(img: Image<'_>) -> Result<Mask, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::noted(0, native::subject(img));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = img;
        Err(Error::Off)
    }
}

/// SAM 2.1: the object the prompt points at, as logits (inside where `> 0`).
pub fn segment(img: Image<'_>, prompt: &Prompt) -> Result<Mask, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::noted(1, native::segment(img, prompt));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (img, prompt);
        Err(Error::Off)
    }
}

/// fork(generative-fill): whether LaMa is downloaded and switched on (so callers can give it more context).
pub fn inpaint_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::ready(2).is_ok();
    #[cfg(target_arch = "wasm32")]
    false
}

/// fork(generative-fill): LaMa: `img` with the `hole` (`w × h`, true = remove) filled in, at `img`'s size. The model
/// works at 512 × 512, so callers hand it a window around the hole and keep only the hole.
pub fn inpaint(img: Image<'_>, hole: &[bool]) -> Result<Vec<[f32; 3]>, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::noted(2, native::inpaint(img, hole));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (img, hole);
        Err(Error::Off)
    }
}

/// fork(pixel-effects): whether the Select Subject model (BiRefNet) is downloaded and switched on (Rim Light and
/// Volumetric Light guess the subject without it).
pub fn subject_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::ready(0).is_ok();
    #[cfg(target_arch = "wasm32")]
    false
}

/// fork(pixel-effects): whether the depth model (Depth Anything) is downloaded and switched on (Volumetric Light
/// guesses depth without it).
pub fn depth_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::ready(4).is_ok();
    #[cfg(target_arch = "wasm32")]
    false
}

/// fork(image-trace): whether the Image Trace clean-up model (Real-ESRGAN) is downloaded and switched on.
pub fn upscale_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return native::ready(3).is_ok();
    #[cfg(target_arch = "wasm32")]
    false
}

/// fork(image-trace): Real-ESRGAN: `img` four times as wide and high, de-noised and sharpened (JPEG blocks,
/// blur and scan noise cleaned up), returned as `(w, h, pixels)`. Run in tiles, so any size
/// works; callers keep the input to about a megapixel (the output is sixteen times that).
/// `tick` gets the share done after each tile; `false` stops it with `Failed("cancelled")`.
pub fn upscale(img: Image<'_>, tick: &dyn Fn(f32) -> bool) -> Result<(usize, usize, Vec<[f32; 3]>), Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::noted(3, upscale::upscale(img, tick));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (img, tick);
        Err(Error::Off)
    }
}

/// fork(pixel-effects): Depth Anything V2 (small): how near each pixel is, `0..=1` (1 = nearest), over the
/// whole image at the model's resolution. Volumetric Light's haze follows it.
pub fn depth(img: Image<'_>) -> Result<Mask, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return native::noted(4, depth::depth(img));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = img;
        Err(Error::Off)
    }
}

/// fork(generative-fill): the cloud models (id, name) Generative Fill and the Remove tool can use with an API key.
pub const CLOUD_PROVIDERS: &[(&str, &str)] = &[("flux-fill", "FLUX Fill (Black Forest Labs)"), ("nano-banana", "Nano Banana (Google Gemini)")];

/// fork(generative-fill): whether cloud model `provider` has an API key (saved, or `BFL_API_KEY` / `GEMINI_API_KEY`).
pub fn cloud_has_key(provider: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return cloud::has_key(provider);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = provider;
        false
    }
}

/// fork(generative-fill): saves (empty: forgets) the API key of cloud model `provider`, on this computer only.
pub fn cloud_set_key(provider: &str, key: &str) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    return cloud::set_key(provider, key);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (provider, key);
        Err("not available in the browser".into())
    }
}

/// fork(generative-fill): Generative Fill with cloud model `provider` (see [`generate`]).
pub fn cloud_generate(provider: &str, req: &GenRequest<'_>, cancel: &dyn Fn() -> bool, progress: &dyn Fn(f32)) -> Result<Vec<Vec<[f32; 3]>>, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return cloud::generate(provider, req, cancel, progress);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (provider, req, cancel, progress);
        Err(Error::Off)
    }
}

/// fork(generative-fill): whether the Remove tool's Cloud AI can run (AI on and a cloud model with a key).
pub fn cloud_inpaint_ready() -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return enabled() && cloud::default_provider().is_some();
    #[cfg(target_arch = "wasm32")]
    false
}

/// fork(generative-fill): the Remove tool's Cloud AI: `img` with `hole` filled by a cloud model (see [`inpaint`]).
pub fn cloud_inpaint(img: Image<'_>, hole: &[bool]) -> Result<Vec<[f32; 3]>, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return cloud::inpaint(img, hole);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (img, hole);
        Err(Error::Off)
    }
}

/// fork(generative-fill): what Generative Fill needs before it can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenSetup {
    /// Not downloaded: about `bytes` to fetch.
    Missing { bytes: u64 },
    /// Downloading `file`; `done` of about `total` bytes.
    Downloading { done: u64, total: u64, file: String },
    Ready,
    Failed(String),
}

/// fork(generative-fill): one Generative Fill request: a crop (`w × h`, a multiple of 16 each side, about one
/// megapixel), the area to repaint, the prompt and optional reference images.
#[derive(Clone, Debug)]
pub struct GenRequest<'a> {
    pub w: usize,
    pub h: usize,
    pub image: &'a [[f32; 3]],
    /// `w × h`, true = repaint.
    pub mask: &'a [bool],
    pub refs: Vec<Image<'a>>,
    /// Empty: fill the area from its surroundings (remove).
    pub prompt: &'a str,
    pub seed: u64,
    /// Variants (images) to make, 1–8.
    pub count: u32,
    /// Sampling steps (FLUX Klein: 16 fast, 28 best).
    pub steps: u32,
}

/// fork(generative-fill): the Generative Fill setup state (nothing is downloaded until [`gen_download`]).
pub fn gen_setup() -> GenSetup {
    #[cfg(not(target_arch = "wasm32"))]
    return genfill::setup();
    #[cfg(target_arch = "wasm32")]
    GenSetup::Failed("not available in the browser".into())
}

/// fork(generative-fill): starts downloading the Generative Fill runtime and model (about 9 GB) in the background.
pub fn gen_download() {
    #[cfg(not(target_arch = "wasm32"))]
    genfill::download();
}

/// fork(generative-fill): runs Generative Fill: `count` images at the request's size. `cancel` is polled; the
/// run stops when it answers true. `progress` gets `0..1`.
pub fn generate(req: &GenRequest<'_>, cancel: &dyn Fn() -> bool, progress: &dyn Fn(f32)) -> Result<Vec<Vec<[f32; 3]>>, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    return genfill::generate(req, cancel, progress);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (req, cancel, progress);
        Err(Error::Off)
    }
}

/// fork(ai-upscale): AI Upscale's two models (docs/fork/ai-upscale.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upscaler {
    /// VOSR 2.0: sharp and true to the original.
    Faithful,
    /// Kandinsky ImageSR 2.0: draws new detail, more of it the higher the creativity (0–8).
    Creative { creativity: u32 },
}

/// fork(ai-upscale): the highest `creativity`.
pub const MAX_CREATIVITY: u32 = 8;

/// fork(ai-upscale): whether `model` is downloaded (nothing is until [`upscaler_download`]).
pub fn upscaler_setup(model: Upscaler) -> GenSetup {
    #[cfg(not(target_arch = "wasm32"))]
    return upscaler_pack(model).setup();
    #[cfg(target_arch = "wasm32")]
    {
        let _ = model;
        GenSetup::Failed("not available in the browser".into())
    }
}

/// fork(ai-upscale): starts downloading `model` in the background.
pub fn upscaler_download(model: Upscaler) {
    #[cfg(not(target_arch = "wasm32"))]
    upscaler_pack(model).download();
    #[cfg(target_arch = "wasm32")]
    let _ = model;
}

#[cfg(not(target_arch = "wasm32"))]
fn upscaler_pack(model: Upscaler) -> &'static packs::Pack {
    match model {
        Upscaler::Faithful => &vosr::PACK,
        Upscaler::Creative { .. } => &kandinsky::PACK,
    }
}

/// fork(ai-upscale): `img` redrawn `scale` (2 or 4) times as wide and high, in tiles, so any size works. The
/// finished rows go to `sink(first row, rows)` from the top. `skip(x, y, side)` answers whether nothing
/// shows in a square of `img` (it is then enlarged plainly). `tick` gets the share done; answering false
/// stops the run with `Failed("cancelled")`.
pub fn upscaler_run(
    model: Upscaler,
    img: Image<'_>,
    scale: usize,
    seed: u64,
    skip: &dyn Fn(usize, usize, usize) -> bool,
    tick: &dyn Fn(f32) -> bool,
    sink: &mut dyn FnMut(usize, &[[f32; 3]]),
) -> Result<(), Error> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !enabled() {
            return Err(Error::Off);
        }
        let n = img.w.checked_mul(img.h).filter(|n| *n > 0 && img.px.len() >= *n);
        if n.is_none() || !matches!(scale, 2 | 4) {
            return Err(Error::Failed("nothing to enlarge".into()));
        }
        native::used();
        let res = match model {
            Upscaler::Faithful => vosr::upscale(img, scale, seed, skip, tick, sink),
            Upscaler::Creative { creativity } => kandinsky::upscale(img, scale, creativity, seed, skip, tick, sink),
        };
        native::used();
        res
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (model, img, scale, seed, skip, tick, sink);
        Err(Error::Off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_sample_is_bilinear_and_safe() {
        let m = Mask { w: 2, h: 1, v: vec![0.0, 1.0] };
        assert_eq!(m.sample(0.0, 0.5), 0.0);
        assert_eq!(m.sample(1.0, 0.5), 1.0);
        assert!((m.sample(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(Mask { w: 0, h: 0, v: vec![] }.sample(0.5, 0.5), 0.0);
        assert_eq!(Mask { w: 4, h: 4, v: vec![1.0] }.sample(0.5, 0.5), 0.0);
        assert!(m.sample(f32::NAN, 0.5).is_finite());
    }

    #[test]
    fn off_until_enabled() {
        let px = vec![[0.5f32; 3]; 4];
        let img = Image { w: 2, h: 2, px: &px };
        assert_eq!(subject(img), Err(Error::Off));
        assert_eq!(segment(img, &Prompt::default()), Err(Error::Off));
        assert_eq!(inpaint(img, &[true; 4]), Err(Error::Off));
        assert_eq!(upscale(img, &|_| true).map(|_| ()), Err(Error::Off));
        assert_eq!(upscaler_run(Upscaler::Faithful, img, 2, 0, &|_, _, _| false, &|_| true, &mut |_, _| {}), Err(Error::Off));
    }
}

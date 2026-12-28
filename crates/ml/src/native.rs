//! fork(ai-selection): model download and ONNX Runtime inference (native only).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::SessionInputValue;
use ort::value::{Tensor, TensorElementType, ValueType};

use crate::{Error, INPUT, Image, Mask, Prompt, prep};

// fork(ai-models): every model download is pinned to the SHA-256 of the file its source publishes
// (Hugging Face shows it on the file's page); a file with other bytes is thrown away, never loaded.
/// SAM 2.1 Hiera-Small, exported to ONNX (encoder + decoder) by the AnyLabeling author (Meta publishes no ONNX).
const SAM_URL: &str = "https://huggingface.co/vietanhdev/segment-anything-2.1-onnx-models/resolve/main/sam2.1_hiera_small_20260221.zip";
const SAM_SHA256: &str = "7c232acd0a95053704aa2ae9f9a3e8f9e93899fa51335b14d38e34bb7267973d";
const SAM_DIR: &str = "sam2.1-hiera-small";
/// BiRefNet lite (1024 × 1024), ONNX export by onnx-community.
const SUBJECT_URL: &str = "https://huggingface.co/onnx-community/BiRefNet_lite-ONNX/resolve/main/onnx/model.onnx";
const SUBJECT_SHA256: &str = "5600024376f572a557870a5eb0afb1e5961636bef4e1e22132025467d0f03333";
const SUBJECT_DIR: &str = "birefnet-lite";
/// fork(generative-fill): LaMa (big-lama, Apache-2.0) inpainting at 512 × 512, ONNX export by Carve (opset 17).
const LAMA_URL: &str = "https://huggingface.co/Carve/LaMa-ONNX/resolve/main/lama_fp32.onnx";
const LAMA_SHA256: &str = "1faef5301d78db7dda502fe59966957ec4b79dd64e16f03ed96913c7a4eb68d6";
const LAMA_DIR: &str = "lama";
/// LaMa's fixed input side.
const LAMA_INPUT: usize = 512;
/// fork(image-trace): Real-ESRGAN general x4v3 (xinntao, BSD-3-Clause; SRVGGNetCompact, about 5 MB): Image
/// Trace's AI clean-up (upscale and de-noise before tracing). fork(ai-models): the ONNX export Qualcomm AI Hub
/// publishes (BSD-3-Clause, 128 × 128 input, float; a zip with the `.onnx` and its `.data` weights), replacing
/// a third-party mirror. A new folder, so the old mirror's file is never mistaken for it.
pub(crate) const UPSCALE_URL: &str = "https://qaihub-public-assets.s3.us-west-2.amazonaws.com/qai-hub-models/models/real_esrgan_general_x4v3/releases/v0.67.0/real_esrgan_general_x4v3-onnx-float.zip";
const UPSCALE_SHA256: &str = "4f3619c89eb0727ff9170b977578d160fa4d696680a0cac4c7f870b52973033b";
pub(crate) const UPSCALE_DIR: &str = "realesr-general-x4v3-qai";
/// Refuse absurd downloads (the real files are a few hundred MB).
const MAX_DOWNLOAD: u64 = 4 << 30;

static ENABLED: AtomicBool = AtomicBool::new(false);
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);
static STATUS: Mutex<[Status; SLOTS]> = Mutex::new([Status::Missing, Status::Missing, Status::Missing, Status::Missing, Status::Missing]);
static SAM: Mutex<Option<Sam>> = Mutex::new(None);
static SUBJECT: Mutex<Option<Session>> = Mutex::new(None);
static LAMA: Mutex<Option<Session>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
enum Status {
    Missing,
    Downloading,
    Ready,
    Failed(String),
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The models folder: `PHOTOCRAFT_MODELS_DIR`, else the per-user app data folder.
pub(crate) fn models_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("PHOTOCRAFT_MODELS_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        return env("LOCALAPPDATA").map(|d| d.join("PhotoCraft").join("models"));
    }
    if cfg!(target_os = "macos") {
        return env("HOME").map(|d| d.join("Library/Application Support/PhotoCraft/models"));
    }
    env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("photocraft").join("models"))
}

pub fn enable() {
    if std::env::var("PHOTOCRAFT_AI").is_ok_and(|v| v == "0" || v.eq_ignore_ascii_case("off")) {
        return;
    }
    if ENABLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(dir) = models_dir() else {
        *lock(&STATUS) = std::array::from_fn(|_| Status::Failed("no models folder".into()));
        return;
    };
    *lock(&DIR) = Some(dir.clone());
    let spawned = std::thread::Builder::new().name("photocraft-ml-download".into()).spawn(move || {
        for slot in 0..SLOTS {
            fetch_slot(slot, &dir);
        }
    });
    if let Err(e) = spawned {
        *lock(&STATUS) = std::array::from_fn(|_| Status::Failed(e.to_string()));
    }
}

/// Number of model slots (see [`SLOT_NAMES`]).
const SLOTS: usize = 5;
/// fork(ai-selection): what each slot's model is for, as the user knows it.
const SLOT_NAMES: [&str; SLOTS] = ["Select Subject", "Object Selection", "Remove", "Image Trace clean-up", "Volumetric Light"];
/// The model in each slot, for [`status`].
const MODEL_NAMES: [&str; SLOTS] = ["BiRefNet lite", "SAM 2.1 small", "LaMa", "Real-ESRGAN", "Depth Anything V2 small"];
/// A failed download is tried again when the model is wanted, at most this often.
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(60);
static LAST_TRY: Mutex<[Option<std::time::Instant>; SLOTS]> = Mutex::new([None; SLOTS]);
/// fork(ai-selection): the latest "the AI model wasn't used" message, for the app's status bar.
static NOTICE: Mutex<Option<String>> = Mutex::new(None);

/// Downloads model `slot` into `dir` unless it is already there.
fn fetch_slot(slot: usize, dir: &Path) {
    if let Some(t) = lock(&LAST_TRY).get_mut(slot) {
        *t = Some(std::time::Instant::now());
    }
    match slot {
        0 => fetch(0, &dir.join(SUBJECT_DIR), || subject_file(dir), |d| download(SUBJECT_URL, SUBJECT_SHA256, &d.join("model.onnx"))),
        1 => fetch(1, &dir.join(SAM_DIR), || sam_files(dir), |d| download_zip(SAM_URL, SAM_SHA256, d)),
        2 => fetch(2, &dir.join(LAMA_DIR), || lama_file(dir), |d| download(LAMA_URL, LAMA_SHA256, &d.join("lama_fp32.onnx"))),
        3 => {
            fetch(3, &dir.join(UPSCALE_DIR), || crate::upscale::file(dir), |d| download_zip(UPSCALE_URL, UPSCALE_SHA256, d));
            if crate::upscale::file(dir).is_some() {
                let _ = std::fs::remove_dir_all(dir.join(crate::upscale::OLD_DIR));
            }
        }
        4 => fetch(
            4,
            &dir.join(crate::depth::DIR),
            || crate::depth::file(dir),
            |d| download(crate::depth::URL, crate::depth::SHA256, &d.join(crate::depth::FILE)),
        ),
        _ => {}
    }
}

/// fork(ai-selection): tell the user (through [`take_notice`]) that the model for `slot` was not used.
pub(crate) fn note(slot: usize, why: &str) {
    let name = SLOT_NAMES.get(slot).copied().unwrap_or("AI");
    *lock(&NOTICE) = Some(format!("{name}: {why} The classic method was used this time."));
}

/// fork(ai-selection): `res`, noting a model that ran but failed (see [`note`]).
pub(crate) fn noted<T>(slot: usize, res: Result<T, Error>) -> Result<T, Error> {
    used(); // the idle time counts from the end of a run
    if let Err(Error::Failed(why)) = &res
        && why != "empty prompt"
        && why != "cancelled" // fork(image-trace): a cancel is not a failure to report
    {
        note(slot, &format!("the AI model failed ({why})."));
    }
    res
}

/// fork(ai-selection): the latest message about an AI model that couldn't be used, once.
pub fn take_notice() -> Option<String> {
    lock(&NOTICE).take()
}

/// [`ready`] for a model the user is waiting for: when it can't run, say why (see [`note`]) and
/// try a failed download again in the background.
pub(crate) fn wanted(slot: usize) -> Result<PathBuf, Error> {
    let res = ready(slot);
    if res.is_ok() {
        used();
    }
    if res.is_err() && enabled() {
        let st = lock(&STATUS).get(slot).cloned();
        match st {
            Some(Status::Failed(e)) => {
                let due = lock(&LAST_TRY).get(slot).copied().flatten().is_none_or(|t| t.elapsed() >= RETRY_AFTER);
                let dir = lock(&DIR).clone();
                if let (true, Some(dir)) = (due, dir) {
                    if let Some(t) = lock(&LAST_TRY).get_mut(slot) {
                        *t = Some(std::time::Instant::now());
                    }
                    let _ = std::thread::Builder::new().name("photocraft-ml-retry".into()).spawn(move || fetch_slot(slot, &dir));
                }
                note(slot, &format!("the AI model could not be downloaded ({e}); trying again in the background."));
            }
            _ => note(slot, "the AI model is still downloading."),
        }
    }
    res
}

/// Downloads model `slot` into `dir` unless `present` already finds it.
fn fetch<T>(slot: usize, dir: &Path, present: impl Fn() -> Option<T>, get: impl FnOnce(&Path) -> Result<(), String>) {
    let set = |s: Status| {
        if let Some(st) = lock(&STATUS).get_mut(slot) {
            *st = s;
        }
    };
    if present().is_some() {
        return set(Status::Ready);
    }
    set(Status::Downloading);
    let res = std::fs::create_dir_all(dir).map_err(|e| e.to_string()).and_then(|()| get(dir));
    match res.and_then(|()| present().map(|_| ()).ok_or_else(|| "download incomplete".to_string())) {
        Ok(()) => set(Status::Ready),
        Err(e) => set(Status::Failed(e)),
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

pub fn status() -> String {
    if !enabled() {
        return "AI models: off".into();
    }
    let st = lock(&STATUS).clone();
    SLOT_NAMES
        .iter()
        .zip(MODEL_NAMES)
        .zip(st.iter())
        .map(|((slot, model), s)| (format!("{slot} ({model})"), s))
        .map(|(n, s)| match s {
            Status::Missing => format!("{n}: not downloaded"),
            Status::Downloading => format!("{n}: downloading"),
            Status::Ready => format!("{n}: ready"),
            Status::Failed(e) => format!("{n}: failed ({e})"),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn ready(slot: usize) -> Result<PathBuf, Error> {
    if !enabled() {
        return Err(Error::Off);
    }
    if lock(&STATUS).get(slot) != Some(&Status::Ready) {
        return Err(Error::NotReady);
    }
    lock(&DIR).clone().ok_or(Error::NotReady)
}

// ---------------------------------------------------------------------------------------------
// Downloads

fn download(url: &str, sha256: &str, dest: &Path) -> Result<(), String> {
    download_with(url, sha256, dest, MAX_DOWNLOAD, &|_, _| true)
}

/// fork(ai-models): the error for a download whose bytes are not the pinned file.
pub(crate) const MISMATCH: &str = "the downloaded file is not the expected model (checksum mismatch); it was deleted";

/// fork(ai-models): `bytes`' SHA-256 as lowercase hex.
pub(crate) fn sha256_hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads `url` to `dest` (through a `.part` file), at most `limit` bytes. `progress(done,
/// total)` is called as it goes (`total` 0 when the server doesn't say); returning false stops.
/// fork(ai-models): the bytes must hash to `sha256` (hex); otherwise the file is deleted and the
/// download fails with [`MISMATCH`], so a swapped or damaged file never reaches `dest`.
pub(crate) fn download_with(url: &str, sha256: &str, dest: &Path, limit: u64, progress: &dyn Fn(u64, u64) -> bool) -> Result<(), String> {
    use sha2::Digest;
    if sha256.len() != 64 {
        return Err(format!("{url}: no checksum to check the download against"));
    }
    let part = dest.with_extension("part");
    let mut hasher = sha2::Sha256::new();
    let resp = ureq::get(url).header("User-Agent", "Photocraft-dev").call().map_err(|e| format!("{url}: {e}"))?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let mut reader = resp.into_body().into_with_config().limit(limit).reader();
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        let chunk = buf.get(..n).unwrap_or_default();
        hasher.update(chunk);
        file.write_all(chunk).map_err(|e| e.to_string())?;
        done = done.saturating_add(n as u64);
        if !progress(done, total) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err("download stopped".into());
        }
    }
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    if !sha256_hex(&hasher.finalize()).eq_ignore_ascii_case(sha256) {
        let _ = std::fs::remove_file(&part);
        return Err(MISMATCH.into());
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

/// Downloads a zip and extracts its model files (flattened to their file names) into `dir`.
fn download_zip(url: &str, sha256: &str, dir: &Path) -> Result<(), String> {
    let zip_path = dir.join("download.zip");
    download(url, sha256, &zip_path)?;
    let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        // Only the file name: nothing can land outside `dir`.
        let Ok(entry_name) = entry.name().map(|n| n.to_string()) else { continue };
        let Some(name) = Path::new(&entry_name).file_name().map(|n| n.to_owned()) else { continue };
        let lower = name.to_string_lossy().to_lowercase();
        if lower.starts_with('.') || !(lower.ends_with(".onnx") || lower.contains(".data") || lower.ends_with(".onnx_data")) {
            continue;
        }
        let out = dir.join(&name);
        let part = out.with_extension("part");
        let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        std::io::copy(&mut (&mut entry).take(MAX_DOWNLOAD), &mut f).map_err(|e| e.to_string())?;
        drop(f);
        std::fs::rename(&part, &out).map_err(|e| e.to_string())?;
    }
    drop(archive);
    let _ = std::fs::remove_file(&zip_path);
    Ok(())
}

fn subject_file(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(SUBJECT_DIR).join("model.onnx");
    p.is_file().then_some(p)
}

fn lama_file(dir: &Path) -> Option<PathBuf> {
    let p = dir.join(LAMA_DIR).join("lama_fp32.onnx");
    p.is_file().then_some(p)
}

/// SAM's (encoder, decoder) files: the `.onnx` files whose names say which they are.
fn sam_files(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut enc = None;
    let mut dec = None;
    for e in std::fs::read_dir(dir.join(SAM_DIR)).ok()?.flatten() {
        let p = e.path();
        let name = p.file_name()?.to_string_lossy().to_lowercase();
        if !name.ends_with(".onnx") {
            continue;
        }
        if name.contains("encoder") {
            enc = Some(p);
        } else if name.contains("decoder") {
            dec = Some(p);
        }
    }
    Some((enc?, dec?))
}

// ---------------------------------------------------------------------------------------------
// Inference

/// fork(generative-fill): drops every model this process holds on the graphics card (AI selection, AI Remove,
/// depth, upscale), so Generative Fill's own runtime gets all of its memory. Without this, a model loaded
/// earlier in the session keeps gigabytes there, the runtime spills into shared system memory and runs
/// several times slower. Each model loads again the next time it is used.
pub(crate) fn release_gpu() {
    *lock(&SAM) = None;
    *lock(&SUBJECT) = None;
    *lock(&LAMA) = None;
    crate::depth::release();
    crate::upscale::release();
    crate::vosr::release();
}

/// How long a model may sit unused before its memory is given back. It held gigabytes for the rest of
/// the session, and every other effect became several times slower for lack of room (UPSTREAM.md ›
/// Fixes from the full app test); opening it again takes a second or two.
const IDLE: std::time::Duration = std::time::Duration::from_secs(120);
static LAST_USE: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// A model was used: keeps them all for another [`IDLE`], and starts the thread that then frees them.
pub(crate) fn used() {
    let first = lock(&LAST_USE).replace(std::time::Instant::now()).is_none();
    if first {
        // Without a thread the models stay, as before.
        let _ = std::thread::Builder::new().name("ai-idle".into()).spawn(|| {
            loop {
                let left = lock(&LAST_USE).map_or(IDLE, |t| IDLE.saturating_sub(t.elapsed()));
                if left.is_zero() {
                    release_idle();
                    *lock(&LAST_USE) = None;
                    return;
                }
                std::thread::sleep(left);
            }
        });
    }
}

/// Drops the models nobody is using right now.
fn release_idle() {
    fn free<T>(m: &Mutex<Option<T>>) {
        if let Ok(mut g) = m.try_lock() {
            *g = None;
        }
    }
    free(&SAM);
    free(&SUBJECT);
    free(&LAMA);
    free(&crate::depth::MODEL);
    free(&crate::upscale::MODEL);
    free(&crate::vosr::MODEL);
}

pub(crate) fn fail(e: impl std::fmt::Display) -> Error {
    Error::Failed(e.to_string())
}

/// fork(ai-selection): opens a model on the graphics card (DirectML, on Windows) when it can, else on the CPU.
/// `PHOTOCRAFT_AI_CPU=1` keeps every model on the CPU.
pub(crate) fn open(path: &Path) -> Result<Session, Error> {
    let gpu = cfg!(windows) && !std::env::var("PHOTOCRAFT_AI_CPU").is_ok_and(|v| v == "1");
    if gpu && let Ok(s) = open_with(path, true) {
        return Ok(s);
    }
    open_with(path, false)
}

/// [`open`] on the CPU, for a model the graphics card can't run (fork(ai-upscale)).
pub(crate) fn open_cpu(path: &Path) -> Result<Session, Error> {
    open_with(path, false)
}

fn open_with(path: &Path, gpu: bool) -> Result<Session, Error> {
    let builder = Session::builder().map_err(fail)?;
    #[allow(unused_mut)] // changed on Windows only
    let mut builder = builder.with_optimization_level(GraphOptimizationLevel::Level3).map_err(fail)?;
    #[cfg(windows)]
    if gpu {
        use ort::ep::directml::PerformancePreference;
        // DirectML runs one node at a time and plans its own memory (ONNX Runtime's DirectML notes).
        let dml = ort::ep::DirectML::default().with_performance_preference(PerformancePreference::HighPerformance).build().error_on_failure();
        builder = builder.with_memory_pattern(false).map_err(fail)?.with_parallel_execution(false).map_err(fail)?.with_execution_providers([dml]).map_err(fail)?;
    }
    #[cfg(not(windows))]
    let _ = gpu;
    builder.commit_from_file(path).map_err(fail)
}

/// The tensor shape an input declares (`None` for non-tensors).
fn tensor_shape(t: &ValueType) -> Option<(TensorElementType, Vec<i64>)> {
    match t {
        ValueType::Tensor { ty, shape, .. } => Some((*ty, shape.to_vec())),
        _ => None,
    }
}

/// Every float output of a run: (name, shape, values).
pub(crate) type Outputs = Vec<(String, Vec<i64>, Vec<f32>)>;

pub(crate) fn run(session: &mut Session, inputs: Vec<(String, SessionInputValue<'static>)>) -> Result<Outputs, Error> {
    let names: Vec<String> = session.outputs().iter().map(|o| o.name().to_string()).collect();
    let out = session.run(inputs).map_err(fail)?;
    let mut res = Vec::new();
    for n in names {
        if let Some(v) = out.get(&n)
            && let Ok((shape, data)) = v.try_extract_tensor::<f32>()
        {
            res.push((n, shape.to_vec(), data.to_vec()));
        }
    }
    Ok(res)
}

pub(crate) fn f32_input(shape: Vec<i64>, data: Vec<f32>) -> Result<SessionInputValue<'static>, Error> {
    let dims: Vec<usize> = shape.iter().map(|d| (*d).max(1) as usize).collect();
    Ok(Tensor::from_array((dims, data)).map_err(fail)?.into_dyn().into())
}

/// A small integer or float tensor of the declared element type.
fn typed_input(ty: TensorElementType, shape: Vec<usize>, vals: &[f64]) -> Result<SessionInputValue<'static>, Error> {
    Ok(match ty {
        TensorElementType::Int64 => Tensor::from_array((shape, vals.iter().map(|v| *v as i64).collect::<Vec<_>>())).map_err(fail)?.into_dyn().into(),
        TensorElementType::Int32 => Tensor::from_array((shape, vals.iter().map(|v| *v as i32).collect::<Vec<_>>())).map_err(fail)?.into_dyn().into(),
        TensorElementType::Bool => Tensor::from_array((shape, vals.iter().map(|v| *v != 0.0).collect::<Vec<_>>())).map_err(fail)?.into_dyn().into(),
        _ => Tensor::from_array((shape, vals.iter().map(|v| *v as f32).collect::<Vec<_>>())).map_err(fail)?.into_dyn().into(),
    })
}

fn sigmoid(v: f32) -> f32 {
    1.0 / (1.0 + (-v).exp())
}

/// The last two dimensions of a mask-like output as (h, w), with the number of masks before them.
fn mask_dims(shape: &[i64]) -> Option<(usize, usize, usize)> {
    let n = shape.len();
    if n < 2 {
        return None;
    }
    let h = usize::try_from(*shape.get(n - 2)?).ok()?;
    let w = usize::try_from(*shape.get(n - 1)?).ok()?;
    let count = shape.get(..n - 2)?.iter().map(|d| usize::try_from(*d).unwrap_or(1).max(1)).product::<usize>();
    (h > 0 && w > 0).then_some((count, h, w))
}

pub fn subject(img: Image<'_>) -> Result<Mask, Error> {
    let dir = wanted(0)?;
    let mut guard = lock(&SUBJECT);
    if guard.is_none() {
        let path = subject_file(&dir).ok_or(Error::NotReady)?;
        *guard = Some(open(&path)?);
    }
    let session = guard.as_mut().ok_or(Error::NotReady)?;
    let input = session.inputs().first().map(|i| i.name().to_string()).ok_or_else(|| fail("model has no input"))?;
    let x = f32_input(vec![1, 3, INPUT as i64, INPUT as i64], prep::tensor(img))?;
    let outs = run(session, vec![(input, x)])?;
    // The final prediction is the full-size output (some exports also return side outputs).
    let (_, shape, data) = outs
        .into_iter()
        .filter(|(_, s, _)| mask_dims(s).is_some())
        .max_by_key(|(_, s, _)| mask_dims(s).map_or(0, |(_, h, w)| h * w))
        .ok_or_else(|| fail("no mask output"))?;
    let (_, h, w) = mask_dims(&shape).ok_or_else(|| fail("bad mask shape"))?;
    let v: Vec<f32> = data.iter().take(w * h).map(|l| sigmoid(*l)).collect();
    if v.len() < w * h {
        return Err(fail("mask output too short"));
    }
    Ok(Mask { w, h, v })
}

struct Sam {
    enc: Session,
    dec: Session,
    /// The last image's hash and its encoder outputs.
    cache: Option<(u64, Outputs)>,
}

pub fn segment(img: Image<'_>, prompt: &Prompt) -> Result<Mask, Error> {
    let dir = wanted(1)?;
    if prompt.points.is_empty() && prompt.rect.is_none() {
        return Err(fail("empty prompt"));
    }
    let mut guard = lock(&SAM);
    if guard.is_none() {
        let (e, d) = sam_files(&dir).ok_or(Error::NotReady)?;
        *guard = Some(Sam { enc: open(&e)?, dec: open(&d)?, cache: None });
    }
    let sam = guard.as_mut().ok_or(Error::NotReady)?;
    let key = prep::hash(img);
    if sam.cache.as_ref().is_none_or(|(k, _)| *k != key) {
        sam.cache = None;
        let input = sam.enc.inputs().first().map(|i| i.name().to_string()).ok_or_else(|| fail("encoder has no input"))?;
        let x = f32_input(vec![1, 3, INPUT as i64, INPUT as i64], prep::tensor(img))?;
        sam.cache = Some((key, run(&mut sam.enc, vec![(input, x)])?));
    }
    let feats = sam.cache.as_ref().map(|(_, f)| f).ok_or(Error::NotReady)?;

    // Prompt points in the encoder's 1024 × 1024 frame. Box corners are labels 2 and 3; without
    // a box a padding point (label −1) follows the clicks, as SAM's prompt encoder expects.
    let s = INPUT as f64;
    let mut coords: Vec<f64> = Vec::new();
    let mut labels: Vec<f64> = Vec::new();
    for (u, v, pos) in &prompt.points {
        coords.extend([f64::from(u.clamp(0.0, 1.0)) * s, f64::from(v.clamp(0.0, 1.0)) * s]);
        labels.push(if *pos { 1.0 } else { 0.0 });
    }
    if let Some([u0, v0, u1, v1]) = prompt.rect {
        coords.extend([u0, v0, u1, v1].map(|c| f64::from(c.clamp(0.0, 1.0)) * s));
        labels.extend([2.0, 3.0]);
    } else {
        coords.extend([0.0, 0.0]);
        labels.push(-1.0);
    }
    let n = labels.len();

    let mut inputs: Vec<(String, SessionInputValue<'static>)> = Vec::new();
    for i in sam.dec.inputs() {
        let name = i.name().to_string();
        let lower = name.to_lowercase();
        let (ty, shape) = tensor_shape(i.dtype()).ok_or_else(|| fail(format!("decoder input {name} is not a tensor")))?;
        let value = if let Some((_, fshape, data)) = feats.iter().find(|(n, _, _)| *n == name) {
            f32_input(fshape.clone(), data.clone())?
        } else if lower.contains("coord") {
            typed_input(ty, vec![1, n, 2], &coords)?
        } else if lower.contains("label") {
            typed_input(ty, vec![1, n], &labels)?
        } else if lower.contains("has_mask") {
            typed_input(ty, vec![1], &[0.0])?
        } else if lower.contains("mask_input") || lower.contains("mask") {
            let dims: Vec<usize> = if shape.len() == 4 { shape.iter().map(|d| (*d).max(1) as usize).collect() } else { vec![1, 1, 256, 256] };
            let len = dims.iter().product();
            typed_input(ty, dims, &vec![0.0; len])?
        } else if lower.contains("size") {
            typed_input(ty, vec![2], &[img.h as f64, img.w as f64])?
        } else if let Some((_, fshape, data)) = feats.iter().find(|(_, fs, _)| fs.len() == shape.len() && fs.iter().zip(&shape).all(|(a, b)| *b < 0 || a == b)) {
            // An encoder output under another name: match it by shape.
            f32_input(fshape.clone(), data.clone())?
        } else {
            return Err(fail(format!("unknown decoder input {name}")));
        };
        inputs.push((name, value));
    }
    let outs = run(&mut sam.dec, inputs)?;
    let scores = outs.iter().find(|(n, _, _)| n.to_lowercase().contains("iou") || n.to_lowercase().contains("score")).map(|(_, _, d)| d.clone()).unwrap_or_default();
    let (_, shape, data) = outs
        .iter()
        .filter(|(n, s, _)| !n.to_lowercase().contains("iou") && !n.to_lowercase().contains("score") && s.len() >= 3)
        .max_by_key(|(n, s, _)| (n.to_lowercase().contains("low_res") as u8 == 0, mask_dims(s).map_or(0, |(_, h, w)| h * w)))
        .ok_or_else(|| fail("no mask output"))?;
    let (count, h, w) = mask_dims(shape).ok_or_else(|| fail("bad mask shape"))?;
    // With four masks the first is the single-mask answer (best for a box or several clicks) and
    // the other three are alternatives for one ambiguous click: pick the best scored of those.
    let best = |range: std::ops::Range<usize>| range.max_by(|a, b| scores.get(*a).unwrap_or(&0.0).total_cmp(scores.get(*b).unwrap_or(&0.0))).unwrap_or(0);
    let single_click = prompt.rect.is_none() && prompt.points.len() == 1;
    let pick = match count {
        0 | 1 => 0,
        4 if !single_click => 0,
        4 => best(1..4),
        c => best(0..c),
    };
    let start = pick.checked_mul(w * h).ok_or_else(|| fail("mask too large"))?;
    let v = data.get(start..start + w * h).ok_or_else(|| fail("mask output too short"))?.to_vec();
    Ok(Mask { w, h, v })
}

pub fn inpaint(img: Image<'_>, hole: &[bool]) -> Result<Vec<[f32; 3]>, Error> {
    let dir = wanted(2)?;
    let n = img.w.checked_mul(img.h).ok_or_else(|| fail("image too large"))?;
    if n == 0 || img.px.len() < n || hole.len() < n {
        return Err(fail("image and hole sizes don't match"));
    }
    let mut guard = lock(&LAMA);
    if guard.is_none() {
        let path = lama_file(&dir).ok_or(Error::NotReady)?;
        *guard = Some(open(&path)?);
    }
    let session = guard.as_mut().ok_or(Error::NotReady)?;
    let s = LAMA_INPUT;
    let image = prep::resize_planar(img, s);
    let mask = prep::resize_mask(img.w, img.h, hole, s);
    let mut inputs: Vec<(String, SessionInputValue<'static>)> = Vec::new();
    for i in session.inputs() {
        let name = i.name().to_string();
        let value = if name.to_lowercase().contains("mask") {
            f32_input(vec![1, 1, s as i64, s as i64], mask.clone())?
        } else {
            f32_input(vec![1, 3, s as i64, s as i64], image.clone())?
        };
        inputs.push((name, value));
    }
    let outs = run(session, inputs)?;
    let (_, shape, data) = outs.into_iter().find(|(_, sh, _)| sh.len() == 4 && sh.get(1) == Some(&3)).ok_or_else(|| fail("no image output"))?;
    let (_, oh, ow) = mask_dims(&shape).ok_or_else(|| fail("bad output shape"))?;
    let plane = oh * ow;
    if data.len() < 3 * plane {
        return Err(fail("output too short"));
    }
    // Some exports end in `* 255`, others in `0..=1`.
    let scale = if data.iter().take(3 * plane).any(|v| *v > 1.5) { 1.0 / 255.0 } else { 1.0 };
    let out: Vec<[f32; 3]> = (0..plane)
        .map(|i| {
            let c = |k: usize| (data.get(k * plane + i).copied().unwrap_or(0.0) * scale).clamp(0.0, 1.0);
            [c(0), c(1), c(2)]
        })
        .collect();
    Ok(prep::resize_rgb(&out, ow, oh, img.w, img.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_dims_reads_trailing_axes() {
        assert_eq!(mask_dims(&[1, 3, 256, 256]), Some((3, 256, 256)));
        assert_eq!(mask_dims(&[1, 1, 1024, 768]), Some((1, 1024, 768)));
        assert_eq!(mask_dims(&[5]), None);
        assert_eq!(mask_dims(&[1, -1, 0]), None);
    }

    /// fork(ai-models): a mistyped checksum would make its model fail to download every time.
    #[test]
    fn pinned_checksums_are_sha256_hex() {
        let pins = [SAM_SHA256, SUBJECT_SHA256, LAMA_SHA256, UPSCALE_SHA256, crate::depth::SHA256];
        let packs = crate::genfill::FILES.iter().chain(&crate::vosr::FILES).chain(&crate::kandinsky::FILES);
        for pin in pins.into_iter().chain(packs.map(|f| f.3)) {
            assert!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{pin}");
        }
    }
}

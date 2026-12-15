//! fork(generative-fill): local Generative Fill through stable-diffusion.cpp (MIT) and FLUX 3 Image Klein.
//!
//! Nothing is downloaded until the user asks ([`download`]): about 9 GB in the models folder's
//! `generative/` subfolder:
//!
//! - `runtime/`: stable-diffusion.cpp's prebuilt Windows binaries from its latest GitHub release
//!   (the CUDA 12 build and its runtime when `nvidia-smi` answers, else the Vulkan build). The
//!   `PHOTOCRAFT_SD_CLI` variable points at another `sd-cli` instead.
//! - FLUX 3 Image Klein, Q8_0 GGUF (`leejet/flux-3-image-klein-GGUF`; FLUX Kommunity License: free
//!   for individuals and companies under USD 5 M revenue), the FLUX.2 VAE
//!   (`Comfy-Org/flux2-dev`) and the Qwen3-VL 4B text encoder (Apache-2.0, Q4_K_M).
//!
//! [`generate`] writes the crop, its mask and the reference images as PNGs to a temporary
//! folder, runs `sd-cli` once for every variant batch, and reads the results back. The model
//! repaints the masked area (init image + mask) and sees the crop and the references as
//! reference images; when the runtime refuses the mask, it runs as a plain reference edit and
//! the caller keeps only the selection anyway.

use std::io::{BufRead, BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::native::{download_with, lock, models_dir};
use crate::{Error, GenRequest, GenSetup};

const RELEASES: &str = "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases/latest";

/// (file name, URL, approximate size in bytes, SHA-256). fork(ai-models): each download must hash to the
/// SHA-256 its Hugging Face page publishes, or it is deleted.
pub(crate) const FILES: [(&str, &str, u64, &str); 3] = [
    (
        "flux3-image-klein-Q8_0.gguf",
        "https://huggingface.co/leejet/flux-3-image-klein-GGUF/resolve/main/flux3-image-klein-Q8_0.gguf",
        6_000_000_000,
        "8b71ffd749bcacbd50cc0acca4f2d31a044c94412743e1e780db99bf13f89752",
    ),
    (
        "flux2-vae.safetensors",
        "https://huggingface.co/Comfy-Org/flux2-dev/resolve/main/split_files/vae/flux2-vae.safetensors",
        340_000_000,
        "d64f3a68e1cc4f9f4e29b6e0da38a0204fe9a49f2d4053f0ec1fa1ca02f9c4b5",
    ),
    (
        "Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        "https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct-GGUF/resolve/main/Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        2_500_000_000,
        "66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a",
    ),
];
/// Rough size of the runtime download (the CUDA build with its runtime libraries).
const RUNTIME_BYTES: u64 = 700_000_000;
/// The largest single file we accept (the model is about 6 GB).
const MAX_FILE: u64 = 16 << 30;
/// Output images larger than this are refused (they would not come from our request).
const MAX_PIXELS: u64 = 64 << 20;

static STATE: Mutex<Option<GenSetup>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);

fn dir() -> Option<PathBuf> {
    models_dir().map(|d| d.join("generative"))
}

fn sd_cli(dir: &Path) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PHOTOCRAFT_SD_CLI").filter(|p| !p.is_empty()).map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let names: &[&str] = if cfg!(windows) { &["sd-cli.exe", "sd.exe"] } else { &["sd-cli", "sd"] };
    find_file(&dir.join("runtime"), names, 3)
}

fn find_file(dir: &Path, names: &[&str], depth: u32) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| names.iter().any(|m| n.eq_ignore_ascii_case(m))) {
            return Some(p);
        }
    }
    if depth == 0 {
        return None;
    }
    subdirs.into_iter().find_map(|d| find_file(&d, names, depth - 1))
}

fn missing_bytes(dir: &Path) -> u64 {
    let files: u64 = FILES.iter().filter(|(n, _, _, _)| !dir.join(n).is_file()).map(|(_, _, b, _)| *b).sum();
    files + if sd_cli(dir).is_none() { RUNTIME_BYTES } else { 0 }
}

pub fn setup() -> GenSetup {
    if let Some(s) = lock(&STATE).clone()
        && !matches!(s, GenSetup::Ready)
    {
        return s;
    }
    let Some(d) = dir() else { return GenSetup::Failed("no models folder".into()) };
    match missing_bytes(&d) {
        0 => GenSetup::Ready,
        bytes => GenSetup::Missing { bytes },
    }
}

pub fn download() {
    if matches!(lock(&STATE).as_ref(), Some(GenSetup::Downloading { .. })) {
        return;
    }
    let Some(d) = dir() else {
        *lock(&STATE) = Some(GenSetup::Failed("no models folder".into()));
        return;
    };
    *lock(&STATE) = Some(GenSetup::Downloading { done: 0, total: missing_bytes(&d), file: String::new() });
    let spawned = std::thread::Builder::new().name("photocraft-gen-download".into()).spawn(move || {
        let res = download_all(&d);
        *lock(&STATE) = Some(match res {
            Ok(()) => GenSetup::Ready,
            Err(e) => GenSetup::Failed(e),
        });
    });
    if let Err(e) = spawned {
        *lock(&STATE) = Some(GenSetup::Failed(e.to_string()));
    }
}

fn download_all(d: &Path) -> Result<(), String> {
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let total = missing_bytes(d);
    let base = Arc::new(Mutex::new(0u64));
    let report = |file: &str, done: u64| {
        let before = *lock(&base);
        *lock(&STATE) = Some(GenSetup::Downloading { done: before.saturating_add(done), total, file: file.to_string() });
        true
    };
    if sd_cli(d).is_none() {
        runtime(d, &report)?;
        *lock(&base) += RUNTIME_BYTES;
    }
    for (name, url, bytes, sha256) in FILES {
        let dest = d.join(name);
        if dest.is_file() {
            continue;
        }
        download_with(url, sha256, &dest, MAX_FILE, &|done, _| report(name, done))?;
        *lock(&base) += bytes;
    }
    if sd_cli(d).is_none() {
        return Err("the runtime download has no sd-cli".into());
    }
    Ok(())
}

/// Downloads and unpacks stable-diffusion.cpp's Windows build from its latest release.
fn runtime(d: &Path, report: &dyn Fn(&str, u64) -> bool) -> Result<(), String> {
    let rt = d.join("runtime");
    std::fs::create_dir_all(&rt).map_err(|e| e.to_string())?;
    let resp = ureq::get(RELEASES).header("User-Agent", "Photocraft-dev").call().map_err(|e| format!("release list: {e}"))?;
    let mut body = String::new();
    resp.into_body().into_with_config().limit(8 << 20).reader().read_to_string(&mut body).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    // fork(ai-models): (name, URL, SHA-256). GitHub publishes each release file's SHA-256 as its
    // `digest` ("sha256:…"); the download must match it. A file without one is never picked.
    let assets: Vec<(String, String, String)> = json
        .get("assets")
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let sha = x.get("digest")?.as_str()?.strip_prefix("sha256:")?.to_string();
                    Some((x.get("name")?.as_str()?.to_lowercase(), x.get("browser_download_url")?.as_str()?.to_string(), sha))
                })
                .collect()
        })
        .unwrap_or_default();
    let nvidia = Command::new("nvidia-smi").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let pick = |want: &dyn Fn(&str) -> bool| assets.iter().find(|(n, _, _)| n.ends_with(".zip") && want(n)).cloned();
    let win = |n: &str| n.contains("win") && (n.contains("x64") || n.contains("amd64"));
    let mut zips = Vec::new();
    if nvidia && let Some(a) = pick(&|n| win(n) && n.contains("cuda12") && !n.starts_with("cudart")) {
        zips.push(a);
        if let Some(rt) = pick(&|n| n.starts_with("cudart") && (n.contains("cu12") || n.contains("cuda12"))) {
            zips.push(rt);
        }
    } else if let Some(a) = pick(&|n| win(n) && n.contains("vulkan")) {
        zips.push(a);
    }
    if zips.is_empty() {
        return Err("no Windows build with a published checksum found in stable-diffusion.cpp's latest release".into());
    }
    for (name, url, sha256) in zips {
        let zip_path = rt.join(&name);
        download_with(&url, &sha256, &zip_path, MAX_FILE, &|done, _| report(&name, done))?;
        unzip(&zip_path, &rt)?;
        let _ = std::fs::remove_file(&zip_path);
    }
    Ok(())
}

/// Extracts every file of a zip flat into `dir` (file names only: nothing lands outside it).
fn unzip(zip_path: &Path, dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let Ok(entry_name) = entry.name().map(|n| n.to_string()) else { continue };
        let Some(name) = Path::new(&entry_name).file_name().map(|n| n.to_owned()) else { continue };
        let out = dir.join(&name);
        let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut (&mut entry).take(MAX_FILE), &mut f).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Running

fn fail(e: impl std::fmt::Display) -> Error {
    Error::Failed(e.to_string())
}

fn write_png(path: &Path, w: usize, h: usize, px: &dyn Fn(usize) -> [u8; 3]) -> Result<(), Error> {
    let file = std::fs::File::create(path).map_err(fail)?;
    let mut enc = png::Encoder::new(BufWriter::new(file), u32::try_from(w).map_err(fail)?, u32::try_from(h).map_err(fail)?);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(fail)?;
    let data: Vec<u8> = (0..w * h).flat_map(px).collect();
    writer.write_image_data(&data).map_err(fail)?;
    writer.finish().map_err(fail)
}

fn to8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn read_png(path: &Path) -> Result<(usize, usize, Vec<[f32; 3]>), Error> {
    let file = std::fs::File::open(path).map_err(fail)?;
    let mut dec = png::Decoder::new(BufReader::new(file));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().map_err(fail)?;
    let size = reader.output_buffer_size().ok_or_else(|| fail("image too large"))?;
    if size as u64 > MAX_PIXELS * 4 {
        return Err(fail("image too large"));
    }
    let mut buf = vec![0u8; size];
    let info = reader.next_frame(&mut buf).map_err(fail)?;
    let (w, h) = (info.width as usize, info.height as usize);
    let step = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Indexed => return Err(fail("unexpected indexed output")),
    };
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = buf.get(y * info.line_size..).unwrap_or_default();
        for x in 0..w {
            let at = |k: usize| f32::from(row.get(x * step + k).copied().unwrap_or(0)) / 255.0;
            px.push(if step < 3 { [at(0); 3] } else { [at(0), at(1), at(2)] });
        }
    }
    Ok((w, h, px))
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn generate(req: &GenRequest<'_>, cancel: &dyn Fn() -> bool, progress: &dyn Fn(f32)) -> Result<Vec<Vec<[f32; 3]>>, Error> {
    if !crate::enabled() {
        return Err(Error::Off);
    }
    let d = dir().ok_or(Error::NotReady)?;
    let cli = sd_cli(&d).ok_or(Error::NotReady)?;
    if FILES.iter().any(|(n, _, _, _)| !d.join(n).is_file()) {
        return Err(Error::NotReady);
    }
    let n = req.w.checked_mul(req.h).ok_or_else(|| fail("image too large"))?;
    if n == 0 || req.image.len() < n || req.mask.len() < n {
        return Err(fail("image and mask sizes don't match"));
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err(fail("another generation is running"));
    }
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            BUSY.store(false, Ordering::SeqCst);
        }
    }
    let _release = Release;

    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_nanos()).unwrap_or(0);
    let tmp = TempDir(std::env::temp_dir().join(format!("photo-genfill-{}-{stamp}", std::process::id())));
    let out_dir = tmp.0.join("out");
    std::fs::create_dir_all(&out_dir).map_err(fail)?;
    let init = tmp.0.join("init.png");
    let mask = tmp.0.join("mask.png");
    write_png(&init, req.w, req.h, &|i| req.image.get(i).copied().unwrap_or([0.0; 3]).map(to8))?;
    write_png(&mask, req.w, req.h, &|i| if req.mask.get(i).copied().unwrap_or(false) { [255; 3] } else { [0; 3] })?;
    let mut refs = Vec::new();
    for (k, r) in req.refs.iter().enumerate().take(9) {
        let p = tmp.0.join(format!("ref{k}.png"));
        write_png(&p, r.w, r.h, &|i| r.px.get(i).copied().unwrap_or([0.0; 3]).map(to8))?;
        refs.push(p);
    }

    let count = req.count.clamp(1, 8);
    let prompt = if req.prompt.trim().is_empty() { "remove the object, continue the background naturally" } else { req.prompt.trim() };
    // fork(generative-fill): FLUX Klein follows an instruction only as a reference edit (`-r` + prompt, no init
    // image): that is stable-diffusion.cpp's documented use. A selection that covers (almost) the
    // whole crop is such an edit; a smaller one repaints only the masked area (init + mask) and
    // still sees the crop as a reference, so the prompt steers what is drawn there.
    let covered = req.mask.iter().take(n).filter(|m| **m).count();
    let edit = covered * 10 >= n * 9;
    let base = |masked: bool| {
        let mut c = Command::new(&cli);
        c.arg("--diffusion-model").arg(d.join(FILES[0].0));
        c.arg("--vae").arg(d.join(FILES[1].0));
        c.arg("--llm").arg(d.join(FILES[2].0));
        c.arg("-p").arg(prompt);
        c.arg("-r").arg(&init);
        for r in &refs {
            c.arg("-r").arg(r);
        }
        if masked {
            c.arg("-i").arg(&init).arg("--mask").arg(&mask).arg("--strength").arg("1.0");
        }
        c.args(["--cfg-scale", "1.0", "--sampling-method", "euler"]);
        // fork(generative-fill): decode in tiles: a full-size decode needs about 4 GB more graphics memory.
        c.arg("--vae-tiling");
        c.arg("--steps").arg(req.steps.clamp(1, 60).to_string());
        c.arg("-W").arg(req.w.to_string()).arg("-H").arg(req.h.to_string());
        c.arg("-s").arg((req.seed & 0x7fff_ffff).to_string());
        c.arg("-b").arg(count.to_string());
        c.arg("-o").arg(out_dir.join("out.png"));
        c.arg("-v");
        c.current_dir(cli.parent().unwrap_or(Path::new(".")));
        c
    };
    let mut log = RunLog::start();
    log.line(&format!(
        "prompt: {prompt:?}\nmode: {}\nsize: {}x{}, selection covers {}%, variants {count}, steps {}, seed {}, references {}",
        if edit { "edit (reference + prompt)" } else { "inpaint (init + mask + reference)" },
        req.w,
        req.h,
        covered * 100 / n,
        req.steps,
        req.seed & 0x7fff_ffff,
        refs.len()
    ));
    // fork(generative-fill): the runtime needs about 10–12 GB of graphics memory at Best; free ours first.
    crate::native::release_gpu();
    log.line(&gpu_snapshot("graphics card before"));
    let res = run(base(!edit), count, cancel, progress, &mut log);
    log.line(&gpu_snapshot("graphics card after"));
    if !edit
        && let Err(Error::Failed(why)) = &res
        && why.contains("exit")
    {
        // The runtime refused init image + mask for this model: a plain reference edit.
        log.line("inpaint refused: retrying as a reference edit");
        clear_dir(&out_dir);
        run(base(false), count, cancel, progress, &mut log).map_err(|e| log.fail(e))?;
    } else {
        res.map_err(|e| log.fail(e))?;
    }

    let mut outs: Vec<PathBuf> = std::fs::read_dir(&out_dir).map_err(fail)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))).collect();
    outs.sort();
    let mut images = Vec::new();
    for p in outs {
        let (w, h, px) = read_png(&p)?;
        images.push(if (w, h) == (req.w, req.h) { px } else { crate::prep::resize_rgb(&px, w, h, req.w, req.h) });
    }
    log.line(&format!("read {} image(s)", images.len()));
    if images.is_empty() {
        return Err(log.fail(fail("the model wrote no image")));
    }
    Ok(images)
}

fn clear_dir(d: &Path) {
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Runs `sd-cli`, reporting its step counter (`n/m`) as progress over `count` images; the last
/// lines of its output go into the error when it fails.
fn run(mut c: Command, count: u32, cancel: &dyn Fn() -> bool, progress: &dyn Fn(f32), log: &mut RunLog) -> Result<(), Error> {
    log.command(&c);
    let started = std::time::Instant::now();
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = c.spawn().map_err(|e| fail(format!("could not start sd-cli: {e}")))?;
    let tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let all: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let frac: Arc<Mutex<(u32, f32)>> = Arc::new(Mutex::new((0, 0.0)));
    let mut readers = Vec::new();
    let streams: Vec<Box<dyn Read + Send>> = [child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)].into_iter().flatten().collect();
    for s in streams {
        let (tail, frac, all) = (tail.clone(), frac.clone(), all.clone());
        readers.push(std::thread::spawn(move || {
            let mut r = BufReader::new(s);
            let mut buf = Vec::new();
            // sd-cli redraws its progress bar with `\r`: split on both.
            while r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                for line in String::from_utf8_lossy(&buf).split('\r') {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(f) = step_fraction(line) {
                        let mut g = lock(&frac);
                        if f < g.1 - 0.5 || f >= 1.0 {
                            let mut a = lock(&all);
                            if a.len() < LOG_LINES {
                                a.push(line.chars().take(1000).collect());
                            }
                        }
                        if f < g.1 - 0.5 {
                            g.0 += 1;
                        }
                        g.1 = f;
                    } else {
                        let mut a = lock(&all);
                        if a.len() < LOG_LINES {
                            a.push(line.chars().take(1000).collect());
                        }
                    }
                    let mut t = lock(&tail);
                    t.push(line.chars().take(300).collect());
                    let excess = t.len().saturating_sub(12);
                    t.drain(..excess);
                }
                buf.clear();
            }
        }));
    }
    let mut last_flush = std::time::Instant::now();
    let status = loop {
        if cancel() {
            let _ = child.kill();
            let _ = child.wait();
            log.line("cancelled");
            return Err(fail("cancelled"));
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {}
            Err(e) => return Err(fail(e)),
        }
        let (done, f) = *lock(&frac);
        progress(((done as f32 + f) / count.max(1) as f32).clamp(0.0, 0.99));
        // fork(generative-fill): the log shows the run so far, so a slow or stuck run can be read while it runs.
        if last_flush.elapsed() >= Duration::from_secs(3) {
            last_flush = std::time::Instant::now();
            log.live(&lock(&all), &lock(&tail), started.elapsed());
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    for r in readers {
        let _ = r.join();
    }
    log.output(&lock(&all), status.code(), started.elapsed());
    if !status.success() {
        let t = lock(&tail).join("\n");
        return Err(fail(format!("sd-cli exit {}: {t}", status.code().unwrap_or(-1))));
    }
    Ok(())
}

/// Lines of `sd-cli` output kept in the log per run.
const LOG_LINES: usize = 4000;

/// fork(generative-fill): `generative-fill.log` in the app's data folder (next to `models`): the exact `sd-cli`
/// command, every line it printed and how it ended, for the last run (the one before is kept as
/// `generative-fill.old.log`), so a bad or failed result can be diagnosed.
pub fn log_path() -> Option<PathBuf> {
    models_dir().and_then(|m| m.parent().map(|p| p.join("logs").join("generative-fill.log")))
}

struct RunLog {
    text: String,
}

impl RunLog {
    fn start() -> Self {
        if let Some(p) = log_path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::rename(&p, p.with_extension("old.log"));
        }
        let mut log = RunLog { text: String::new() };
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
        log.line(&format!("Generative Fill (local), unix time {unix}"));
        log
    }

    fn line(&mut self, s: &str) {
        self.text.push_str(s);
        self.text.push('\n');
        self.flush();
    }

    fn command(&mut self, c: &Command) {
        let quote = |s: &std::ffi::OsStr| {
            let s = s.to_string_lossy();
            if s.contains([' ', '"']) { format!("\"{}\"", s.replace('"', "\\\"")) } else { s.into_owned() }
        };
        let args: Vec<String> = std::iter::once(c.get_program()).chain(c.get_args()).map(quote).collect();
        self.line(&format!("\n> {}", args.join(" ")));
    }

    fn output(&mut self, lines: &[String], code: Option<i32>, took: Duration) {
        let mut s = String::new();
        for l in lines {
            s.push_str("  ");
            s.push_str(l);
            s.push('\n');
        }
        s.push_str(&format!("exit code {} after {:.1} s", code.map_or_else(|| "none".into(), |c| c.to_string()), took.as_secs_f32()));
        self.line(&s);
    }

    /// Writes the log with the output so far (and the latest progress line) without keeping it.
    fn live(&self, lines: &[String], tail: &[String], took: Duration) {
        let Some(p) = log_path() else { return };
        let mut s = self.text.clone();
        for l in lines {
            s.push_str("  ");
            s.push_str(l);
            s.push('\n');
        }
        if let Some(t) = tail.last() {
            s.push_str(&format!("  latest: {t}\n"));
        }
        s.push_str(&format!("still running after {:.0} s\n", took.as_secs_f32()));
        let _ = std::fs::write(p, s);
    }

    /// Logs the error and adds where the log is to its message.
    fn fail(&mut self, e: Error) -> Error {
        match e {
            Error::Failed(why) if why != "cancelled" => {
                self.line(&format!("FAILED: {why}"));
                let at = log_path().map(|p| format!(" (log: {})", p.display())).unwrap_or_default();
                Error::Failed(format!("{why}{at}"))
            }
            e => e,
        }
    }

    fn flush(&self) {
        if let Some(p) = log_path() {
            let _ = std::fs::write(p, &self.text);
        }
    }
}

/// fork(generative-fill): graphics card memory, load, power and clock from `nvidia-smi`, so a log shows whether
/// the card was short of memory or held back (on battery, too hot) when a run was slow.
fn gpu_snapshot(label: &str) -> String {
    let mut c = Command::new("nvidia-smi");
    c.args(["--query-gpu=memory.used,memory.total,utilization.gpu,power.draw,power.limit,clocks.sm,clocks.max.sm,temperature.gpu,pstate,clocks_throttle_reasons.active", "--format=csv"]);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    match c.output() {
        Ok(o) if o.status.success() => format!("{label}:\n{}", String::from_utf8_lossy(&o.stdout).trim_end()),
        _ => format!("{label}: nvidia-smi not available"),
    }
}

/// `5/16` in a progress line → 5/16.
fn step_fraction(line: &str) -> Option<f32> {
    let bar = line.rfind('|')?;
    let rest = line.get(bar + 1..)?.trim_start();
    let (a, b) = rest.split_once('/')?;
    let a: f32 = a.trim().parse().ok()?;
    let b: f32 = b.split_whitespace().next()?.parse().ok()?;
    (b > 0.0).then(|| (a / b).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sd_cli_progress() {
        assert_eq!(step_fraction("  |=====>        | 4/16 - 1.20s/it"), Some(0.25));
        assert_eq!(step_fraction("[INFO] loading model"), None);
        assert_eq!(step_fraction("|| 3/0"), None);
    }

    #[test]
    fn png_round_trips() {
        let dir = std::env::temp_dir().join(format!("photo-gen-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.png");
        write_png(&p, 3, 2, &|i| [i as u8 * 40, 0, 255]).unwrap();
        let (w, h, px) = read_png(&p).unwrap();
        assert_eq!((w, h), (3, 2));
        assert!((px[5][0] - 200.0 / 255.0).abs() < 1e-6 && px[0][2] == 1.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

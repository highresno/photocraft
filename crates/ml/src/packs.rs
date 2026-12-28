//! fork(ai-upscale): models downloaded only when the user asks (Generative Fill, AI Upscale), and the
//! stable-diffusion.cpp runtime two of them share.
//!
//! A [`Pack`] is a folder of files under the models folder, each checked against its published
//! SHA-256, plus (when it needs one) the runtime: stable-diffusion.cpp's prebuilt Windows binaries
//! from its latest GitHub release (the CUDA 12 build and its libraries when `nvidia-smi` answers,
//! else the Vulkan build), in `generative/runtime`. `PHOTOCRAFT_SD_CLI` points at another `sd-cli`.
//!
//! A runtime unpacked before AI Upscale existed can lack the model scripts it runs. Such a copy
//! has no [`STAMP`] file, and [`Runtime::Scripts`] then downloads the runtime again.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::GenSetup;
use crate::native::{download_with, lock, models_dir};

const RELEASES: &str = "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases/latest";
/// Rough size of the runtime download (the CUDA build with its runtime libraries).
const RUNTIME_BYTES: u64 = 700_000_000;
/// The largest single file we accept (Generative Fill's model is about 6 GB).
const MAX_FILE: u64 = 16 << 30;
/// Names the release a runtime came from.
const STAMP: &str = "imagine-release.txt";
/// One runtime download at a time, whichever pack asked.
static RUNTIME: Mutex<()> = Mutex::new(());

/// (file name, URL, approximate size in bytes, SHA-256).
pub(crate) type File = (&'static str, &'static str, u64, &'static str);

/// Whether a pack runs through stable-diffusion.cpp.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runtime {
    No,
    Any,
    /// A runtime new enough to run model scripts (`-M dgl`).
    Scripts,
}

pub(crate) struct Pack {
    folder: &'static str,
    pub files: &'static [File],
    runtime: Runtime,
    state: Mutex<Option<GenSetup>>,
}

impl Pack {
    pub const fn new(folder: &'static str, files: &'static [File], runtime: Runtime) -> Self {
        Self { folder, files, runtime, state: Mutex::new(None) }
    }

    pub fn dir(&self) -> Option<PathBuf> {
        models_dir().map(|d| d.join(self.folder))
    }

    /// The path of file `i`, once downloaded.
    pub fn file(&self, i: usize) -> Option<PathBuf> {
        let p = self.dir()?.join(self.files.get(i)?.0);
        p.is_file().then_some(p)
    }

    fn missing_bytes(&self, dir: &Path) -> u64 {
        let files: u64 = self.files.iter().filter(|(n, _, _, _)| !dir.join(n).is_file()).map(|(_, _, b, _)| *b).sum();
        files + if self.runtime_missing() { RUNTIME_BYTES } else { 0 }
    }

    fn runtime_missing(&self) -> bool {
        match self.runtime {
            Runtime::No => false,
            Runtime::Any => sd_cli().is_none(),
            Runtime::Scripts => sd_cli().is_none() || !runs_scripts(),
        }
    }

    pub fn setup(&self) -> GenSetup {
        if let Some(s) = lock(&self.state).clone()
            && !matches!(s, GenSetup::Ready)
        {
            return s;
        }
        let Some(d) = self.dir() else { return GenSetup::Failed("no models folder".into()) };
        match self.missing_bytes(&d) {
            0 => GenSetup::Ready,
            bytes => GenSetup::Missing { bytes },
        }
    }

    /// Starts the download in the background, unless it is running.
    pub fn download(&'static self) {
        let Some(d) = self.dir() else {
            *lock(&self.state) = Some(GenSetup::Failed("no models folder".into()));
            return;
        };
        let total = self.missing_bytes(&d);
        {
            let mut st = lock(&self.state);
            if matches!(st.as_ref(), Some(GenSetup::Downloading { .. })) {
                return;
            }
            *st = Some(GenSetup::Downloading { done: 0, total, file: String::new() });
        }
        let spawned = std::thread::Builder::new().name("photocraft-gen-download".into()).spawn(move || {
            let res = self.download_all(&d, total);
            *lock(&self.state) = Some(match res {
                Ok(()) => GenSetup::Ready,
                Err(e) => GenSetup::Failed(e),
            });
        });
        if let Err(e) = spawned {
            *lock(&self.state) = Some(GenSetup::Failed(e.to_string()));
        }
    }

    fn download_all(&self, d: &Path, total: u64) -> Result<(), String> {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        let base = Mutex::new(0u64);
        let report = |file: &str, done: u64| {
            let before = *lock(&base);
            *lock(&self.state) = Some(GenSetup::Downloading { done: before.saturating_add(done), total, file: file.to_string() });
            true
        };
        if self.runtime_missing() {
            let _one = lock(&RUNTIME);
            // Another pack may have fetched it meanwhile.
            if self.runtime_missing() {
                runtime(&report)?;
            }
            *lock(&base) += RUNTIME_BYTES;
        }
        for (name, url, bytes, sha256) in self.files {
            let dest = d.join(name);
            if dest.is_file() {
                continue;
            }
            download_with(url, sha256, &dest, MAX_FILE, &|done, _| report(name, done))?;
            *lock(&base) += bytes;
        }
        if self.runtime_missing() {
            return Err("the runtime download has no sd-cli".into());
        }
        Ok(())
    }
}

fn runtime_dir() -> Option<PathBuf> {
    models_dir().map(|d| d.join("generative").join("runtime"))
}

/// The runtime the user pointed at with `PHOTOCRAFT_SD_CLI`.
fn own_cli() -> Option<PathBuf> {
    std::env::var_os("PHOTOCRAFT_SD_CLI").filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// stable-diffusion.cpp's command line program.
pub(crate) fn sd_cli() -> Option<PathBuf> {
    if let Some(p) = own_cli() {
        return p.is_file().then_some(p);
    }
    let names: &[&str] = if cfg!(windows) { &["sd-cli.exe", "sd.exe"] } else { &["sd-cli", "sd"] };
    find_file(&runtime_dir()?, names, 3)
}

fn runs_scripts() -> bool {
    own_cli().is_some() || runtime_dir().is_some_and(|d| d.join(STAMP).is_file())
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

/// Downloads and unpacks stable-diffusion.cpp's Windows build from its latest release, next to the
/// runtime in use, which it replaces once everything is there.
fn runtime(report: &dyn Fn(&str, u64) -> bool) -> Result<(), String> {
    let rt = runtime_dir().ok_or("no models folder")?;
    let fresh = rt.with_extension("new");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).map_err(|e| e.to_string())?;
    let resp = ureq::get(RELEASES).header("User-Agent", "Photocraft-dev").call().map_err(|e| format!("release list: {e}"))?;
    let mut body = String::new();
    resp.into_body().into_with_config().limit(8 << 20).reader().read_to_string(&mut body).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let nvidia = Command::new("nvidia-smi").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let zips = pick_zips(&json, nvidia);
    if zips.is_empty() {
        return Err("no Windows build with a published checksum found in stable-diffusion.cpp's latest release".into());
    }
    let mut before = 0u64;
    for (name, url, sha256) in zips {
        let zip_path = fresh.join(&name);
        let last = std::cell::Cell::new(0u64);
        download_with(&url, &sha256, &zip_path, MAX_FILE, &|done, _| {
            last.set(done);
            report(&name, before.saturating_add(done))
        })?;
        before = before.saturating_add(last.get());
        unzip(&zip_path, &fresh)?;
        let _ = std::fs::remove_file(&zip_path);
    }
    let tag = json.get("tag_name").and_then(|t| t.as_str()).unwrap_or("unknown");
    std::fs::write(fresh.join(STAMP), tag).map_err(|e| e.to_string())?;
    let old = rt.with_extension("old");
    let _ = std::fs::remove_dir_all(&old);
    if rt.exists() {
        std::fs::rename(&rt, &old).map_err(|e| format!("the runtime is in use ({e}); try again when no generation is running"))?;
    }
    if let Err(e) = std::fs::rename(&fresh, &rt) {
        let _ = std::fs::rename(&old, &rt);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// fork(ai-models): the release's zips to unpack as (name, URL, SHA-256). GitHub publishes each release
/// file's SHA-256 as its `digest` ("sha256:…"); the download must match it. A file without one is never
/// picked.
fn pick_zips(release: &serde_json::Value, nvidia: bool) -> Vec<(String, String, String)> {
    let assets: Vec<(String, String, String)> = release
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
    let pick = |want: &dyn Fn(&str) -> bool| assets.iter().find(|(n, _, _)| n.ends_with(".zip") && want(n)).cloned();
    let win = |n: &str| n.contains("win") && (n.contains("x64") || n.contains("amd64"));
    let mut zips = Vec::new();
    if nvidia && let Some(a) = pick(&|n| win(n) && n.contains("cuda12") && !n.starts_with("cudart")) {
        zips.push(a);
        zips.extend(pick(&|n| n.starts_with("cudart") && (n.contains("cu12") || n.contains("cuda12"))));
    } else if let Some(a) = pick(&|n| win(n) && n.contains("vulkan")) {
        zips.push(a);
    }
    zips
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_build_for_the_graphics_card_and_only_with_a_checksum() {
        let asset = |n: &str, d: Option<&str>| serde_json::json!({"name": n, "browser_download_url": format!("https://x/{n}"), "digest": d});
        let rel = serde_json::json!({"assets": [
            asset("sd-master-1-abc-bin-win-cuda12-x64.zip", Some("sha256:aa")),
            asset("cudart-sd-bin-win-cu12-x64.zip", Some("sha256:bb")),
            asset("sd-master-1-abc-bin-win-vulkan-x64.zip", None),
        ]});
        let names = |nv| pick_zips(&rel, nv).into_iter().map(|z| z.0).collect::<Vec<_>>();
        assert_eq!(names(true), ["sd-master-1-abc-bin-win-cuda12-x64.zip", "cudart-sd-bin-win-cu12-x64.zip"]);
        assert!(names(false).is_empty(), "no checksum, not picked");
        assert!(pick_zips(&serde_json::json!({}), true).is_empty());
    }
}

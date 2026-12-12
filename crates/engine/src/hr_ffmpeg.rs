//! fork(animation): video files through ffmpeg (UPSTREAM.md › Animation mode). MOV (ProRes and others), MP4,
//! WebM, MKV and the like open as video layers whose frames ffmpeg reads from the file as they are
//! needed (`hr_stream`). ffmpeg is not part of the app: the update system
//! downloads it once to `<PHOTOCRAFT_HR_HOME>/tools/ffmpeg/bin`; `PHOTOCRAFT_FFMPEG` or one on the
//! `PATH` also works.

use std::path::{Path, PathBuf};
use std::process::Command;

/// File extensions opened as video.
pub const VIDEO_EXTS: &[&str] = &["mov", "mp4", "m4v", "mkv", "webm", "avi", "mxf", "mpg", "mpeg", "wmv", "flv", "ogv", "3gp", "mts", "m2ts"];

/// Whether `path` names a video file (by extension).
pub fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

fn exe(stem: &str) -> String {
    if cfg!(windows) { format!("{stem}.exe") } else { stem.to_string() }
}

/// Where the update system keeps ffmpeg, when the app was started by its launcher.
pub fn tools_dir() -> Option<PathBuf> {
    std::env::var_os("PHOTOCRAFT_HR_HOME").map(|h| PathBuf::from(h).join("tools").join("ffmpeg").join("bin"))
}

/// The ffmpeg to run, if one is found.
pub fn ffmpeg() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("PHOTOCRAFT_FFMPEG").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if let Some(p) = tools_dir().map(|d| d.join(exe("ffmpeg"))).filter(|p| p.is_file()) {
        return Some(p);
    }
    let mut c = Command::new("ffmpeg");
    c.arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    hide(&mut c);
    c.status().ok().filter(|s| s.success()).map(|_| PathBuf::from("ffmpeg"))
}

pub(crate) fn hide(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = c;
}

fn missing() -> String {
    "Opening video needs ffmpeg. Imagine downloads it by itself the first time it starts after an update; try again in a minute, or restart Imagine.".into()
}

/// What ffmpeg reports about the first video stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub fps: Option<f32>,
    /// Frame count from the clip's duration and rate.
    pub frames: Option<usize>,
}

/// Read size and frame rate from ffmpeg's description of `path`.
pub fn probe(path: &Path) -> Result<Probe, String> {
    let ff = ffmpeg().ok_or_else(missing)?;
    let mut c = Command::new(ff);
    c.args(["-hide_banner", "-i"]).arg(path);
    hide(&mut c);
    let out = c.output().map_err(|e| format!("ffmpeg: {e}"))?;
    parse_probe(&String::from_utf8_lossy(&out.stderr)).ok_or_else(|| format!("`{}` has no video ffmpeg can read", path.display()))
}

/// The size and rate on ffmpeg's first `Video:` line ("… 1920x1080 …, 25 fps, …").
fn parse_probe(text: &str) -> Option<Probe> {
    let line = text.lines().find(|l| l.contains("Video:"))?;
    let size = line.split([' ', ',']).find_map(|tok| {
        let (w, h) = tok.split_once('x')?;
        Some((w.parse::<u32>().ok()?, h.trim_end_matches(']').parse::<u32>().ok()?))
    })?;
    let words: Vec<&str> = line.split([' ', ',']).filter(|w| !w.is_empty()).collect();
    let rate =
        |unit: &str| words.windows(2).find(|w| w[1] == unit).and_then(|w| w[0].parse::<f32>().ok()).filter(|f| f.is_finite() && *f > 0.0 && *f <= 1000.0);
    let fps = rate("fps").or_else(|| rate("tbr"));
    // "Duration: 00:01:23.45, start: …"
    let duration = text.lines().find_map(|l| {
        let d = l.trim().strip_prefix("Duration:")?.trim().split(',').next()?.trim();
        let mut parts = d.split(':').map(|p| p.parse::<f64>().ok());
        let (h, m, s) = (parts.next()??, parts.next()??, parts.next()??);
        Some(h * 3600.0 + m * 60.0 + s)
    });
    let frames = duration.zip(fps).map(|(d, f)| (d * f64::from(f)).round()).filter(|n| n.is_finite() && *n >= 1.0 && *n <= 1.0e9).map(|n| n as usize);
    (size.0 > 0 && size.1 > 0).then_some(Probe { width: size.0, height: size.1, fps, frames })
}

/// Decode `path` into numbered PNGs (with alpha when the video has it) in `dir`.
pub fn decode(path: &Path, dir: &Path) -> Result<(), String> {
    let ff = ffmpeg().ok_or_else(missing)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut c = Command::new(ff);
    c.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-vsync", "0", "-pix_fmt", "rgba"])
        .arg(dir.join("%06d.png"));
    hide(&mut c);
    let out = c.output().map_err(|e| format!("ffmpeg: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ffmpeg could not read `{}`: {}", path.display(), err.lines().last().unwrap_or("unknown error")));
    }
    Ok(())
}

/// A fresh temporary folder for one decode.
pub fn temp_dir() -> PathBuf {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("imagine-video-{}-{n}", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_size_and_rate_from_ffmpegs_description() {
        let text = "Input #0, mov,mp4\n  Duration: 00:01:00.00, start: 0.000000, bitrate: 176000 kb/s\n  Stream #0:0[0x1](und): Video: prores (HQ) (apch / 0x68637061), yuv422p10le(tv, bt709), 1920x1080, 176000 kb/s, SAR 1:1 DAR 16:9, 25 fps, 25 tbr, 12800 tbn (default)";
        assert_eq!(parse_probe(text), Some(Probe { width: 1920, height: 1080, fps: Some(25.0), frames: Some(1500) }));
        let text = "Stream #0:0: Video: vp9 (Profile 0), yuva420p(tv), 640x360 [SAR 1:1 DAR 16:9], 29.97 tbr, 1k tbn";
        assert_eq!(parse_probe(text).map(|p| (p.width, p.fps)), Some((640, Some(29.97))));
        assert_eq!(parse_probe("Stream #0:0: Audio: aac"), None);
    }

    /// A real ProRes 4444 clip with alpha opens as a video layer (skipped without ffmpeg).
    #[test]
    fn a_prores_clip_opens_as_a_video_layer() {
        if ffmpeg().is_none() {
            return;
        }
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mov");
        let ok = Command::new(ffmpeg().unwrap())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x48:rate=12:duration=0.5",
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4444",
                "-pix_fmt",
                "yuva444p10le",
            ])
            .arg(&clip)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        assert_eq!(probe(&clip).map(|p| (p.width, p.height, p.fps)), Ok((64, 48, Some(12.0))));
        let mut s = crate::Session::new();
        s.execute("file.new", serde_json::json!({"width": 64, "height": 48})).unwrap();
        s.execute("layer.videoLayers.newVideoLayerFromFile", serde_json::json!({"path": clip.to_string_lossy()})).unwrap();
        let t = s.active().unwrap().doc.timeline.clone().unwrap();
        assert_eq!(t.duration, 6);
        // The footage stays in the file: the layer holds no frame pixels, yet shows the picture.
        let st = s.active().unwrap();
        let l = st.doc.layer(st.active_layer.unwrap()).unwrap();
        assert!(l.video.as_ref().unwrap().frames.iter().all(|f| f.tile_count() == 0));
        assert!(matches!(&l.content, photocraft_doc::LayerContent::Raster(r) if r.tile_count() > 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn knows_video_by_extension() {
        assert!(is_video(Path::new("clip.MOV")) && is_video(Path::new("a/b.webm")));
        assert!(!is_video(Path::new("still.png")));
    }
}

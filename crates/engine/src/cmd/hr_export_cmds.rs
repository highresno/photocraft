//! fork: Animation mode's video export (UPSTREAM.md › Animation mode). Every frame of the range is
//! composited with its keyframed values, Frame layer drawings and video frames, and piped as raw
//! RGBA into ffmpeg, which writes QuickTime ProRes 422 HQ or 4444 (with transparency), MP4 H.264,
//! WebM VP9, an animated GIF or a PNG sequence.

use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

const CMD: &str = "anim.exportVideo";

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: CMD.into(), msg: msg.into() }
}

/// ffmpeg's output arguments for `format`.
fn encoder(format: &str) -> Option<&'static [&'static str]> {
    Some(match format {
        "prores422hq" => &["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le", "-vendor", "apl0"],
        "prores4444" => &["-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", "yuva444p10le", "-vendor", "apl0"],
        "h264" => &["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-movflags", "+faststart"],
        "webm" => &["-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "30", "-pix_fmt", "yuva420p"],
        "gif" | "png" => &[],
        _ => return None,
    })
}

/// The scale and padding filter: chroma-subsampled formats need even sizes.
fn filter(format: &str, scale: f64) -> String {
    let even = matches!(format, "h264" | "webm" | "prores422hq");
    let mut f = Vec::new();
    if (scale - 1.0).abs() > 1e-6 {
        f.push(format!("scale=trunc(iw*{scale}/2)*2:trunc(ih*{scale}/2)*2:flags=lanczos"));
    } else if even {
        f.push("pad=ceil(iw/2)*2:ceil(ih/2)*2".to_string());
    }
    if format == "gif" {
        f.push("split[a][b];[a]palettegen=reserve_transparent=1[p];[b][p]paletteuse".to_string());
    }
    f.join(",")
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let base = snapshot(s)?;
    render(base, p, &|_, _| true)
}

/// The active document as it would export: painted video frames stored. Cheap (pixels are
/// shared), so the app can hand it to a background thread and keep working.
pub fn snapshot(s: &Session) -> Result<photocraft_doc::Document> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let mut base = (*st.doc).clone();
    crate::video_cmds::store(&mut base);
    Ok(base)
}

/// Write `base`'s animation as video with `anim.exportVideo`'s params. `progress(done, total)`
/// is told after every frame; returning `false` stops the export (the file is left unfinished).
pub fn render(base: photocraft_doc::Document, p: &Value, progress: &dyn Fn(usize, usize) -> bool) -> Result<Value> {
    let path = p.get("path").and_then(Value::as_str).ok_or_else(|| bad("need `path`"))?.to_string();
    let format = p.get("format").and_then(Value::as_str).unwrap_or("prores422hq").to_string();
    let args = encoder(&format).ok_or_else(|| bad(format!("unknown `format` {format:?} (prores422hq|prores4444|h264|webm|gif|png)")))?;
    let scale = p.get("scale").and_then(Value::as_f64).unwrap_or(1.0);
    if !(0.05..=8.0).contains(&scale) {
        return Err(bad("`scale` must be from 0.05 to 8"));
    }
    let whole = p.get("range").and_then(Value::as_str) == Some("all");
    let ff = crate::hr_ffmpeg::ffmpeg()
        .ok_or_else(|| EngineError::Other("Exporting video needs ffmpeg, which Imagine downloads by itself after an update; try again in a minute.".into()))?;
    let t = base.timeline.clone().ok_or_else(|| bad("no timeline"))?;
    let (first, end) = if whole { (0, t.duration.max(1)) } else { (t.work_start, t.work_end.max(t.work_start + 1)) };
    let fps = if t.fps.is_finite() && t.fps > 0.0 { t.fps } else { 30.0 };
    let fmt = base.pixel_format();
    // The active artboard (UPSTREAM.md › The active artboard is the canvas).
    let bounds = crate::artboard_cmds::hr_canvas::rect(&base, crate::artboard_cmds::hr_canvas::noted_active(&base));
    let (w, h) = (bounds.width().max(1) as usize, bounds.height().max(1) as usize);
    if w.saturating_mul(h) > 16384 * 16384 {
        return Err(bad("the canvas is too large to export as video"));
    }
    let out = if format == "png" {
        let stem = path.strip_suffix(".png").unwrap_or(&path);
        format!("{stem}_%04d.png")
    } else {
        path.clone()
    };
    let mut c = Command::new(ff);
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{fps}"), "-i", "-"]);
    let vf = filter(&format, scale);
    if !vf.is_empty() {
        c.args(["-vf", &vf]);
    }
    c.args(args).arg(&out).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| EngineError::Other(format!("ffmpeg: {e}")))?;
    let mut stdin = child.stdin.take().ok_or_else(|| EngineError::Other("ffmpeg: no input pipe".into()))?;
    let mut px = vec![[0.0f32; 4]; w * h];
    let mut bytes = vec![0u8; w * h * 4];
    let mut written = 0usize;
    let mut failed = None;
    let total = end.saturating_sub(first);
    let mut cancelled = false;
    for f in first..end {
        if !progress(written, total) {
            cancelled = true;
            break;
        }
        let mut doc = base.clone();
        if let Some(t) = &mut doc.timeline {
            t.current = f;
        }
        crate::video_cmds::sync(&mut doc);
        crate::cmd::hr_anim_cmds::apply_plain(&mut doc);
        let surf = crate::file_cmds::flattened(&doc, fmt);
        surf.read_rgba_into(bounds, &mut px);
        for (o, p) in bytes.chunks_exact_mut(4).zip(px.iter()) {
            for (b, v) in o.iter_mut().zip(p.iter()) {
                *b = (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        if let Err(e) = stdin.write_all(&bytes) {
            failed = Some(e.to_string());
            break;
        }
        written += 1;
    }
    drop(stdin);
    crate::hr_stream::release();
    let result = child.wait_with_output().map_err(|e| EngineError::Other(format!("ffmpeg: {e}")))?;
    if cancelled {
        if format != "png" {
            let _ = std::fs::remove_file(&out);
        }
        return Err(EngineError::Other("Export cancelled.".into()));
    }
    if !result.status.success() || failed.is_some() {
        let err = String::from_utf8_lossy(&result.stderr);
        return Err(EngineError::Other(format!("ffmpeg could not write the video: {}", err.lines().last().or(failed.as_deref()).unwrap_or("unknown error"))));
    }
    Ok(json!({"frames": written, "file": out, "format": format}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Export Video",
        menu: &[],
        shortcut: None,
        params: "{path, format?:\"prores422hq\"|\"prores4444\"|\"h264\"|\"webm\"|\"gif\"|\"png\", range?:\"work\"|\"all\", scale?:1} → {frames, file}",
        enabled: |s| match s.active() {
            Some(d) if d.doc.timeline.is_some() => Ok(()),
            Some(_) => Err("no timeline".into()),
            None => Err("no document".into()),
        },
        journal: false,
        run: export,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opacity keys render into a real ProRes 4444 file (skipped without ffmpeg).
    #[test]
    fn keyframed_opacity_exports_as_prores() {
        if crate::hr_ffmpeg::ffmpeg().is_none() {
            return;
        }
        let dir = crate::hr_ffmpeg::temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("anim.mov");
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 32, "height": 24, "background": "transparent"})).unwrap();
        s.execute("timeline.create", json!({"duration": 6, "fps": 12.0})).unwrap();
        s.execute("anim.setKey", json!({"frame": 0, "value": 0.0})).unwrap();
        s.execute("anim.setKey", json!({"frame": 5, "value": 1.0})).unwrap();
        let r = s.execute(CMD, json!({"path": out.to_string_lossy(), "format": "prores4444"})).unwrap();
        assert_eq!(r["frames"], json!(6));
        let probe = crate::hr_ffmpeg::probe(&out).unwrap();
        assert_eq!((probe.width, probe.height), (32, 24));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_formats_and_scales_are_refused() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 8, "height": 8})).unwrap();
        s.execute("timeline.create", json!({"duration": 2})).unwrap();
        assert!(s.execute(CMD, json!({"path": "x.mov", "format": "avi"})).is_err());
        assert!(s.execute(CMD, json!({"path": "x.mov", "scale": 0.0})).is_err());
        assert!(s.execute(CMD, json!({})).is_err());
    }
}

//! fork(animation): video layers read their frames from the file as they are needed (UPSTREAM.md ›
//! Animation mode), the way After Effects does, so a clip of any length opens at once and only
//! uses memory for the frames around the playhead and the frames you painted on.
//!
//! A streamed video layer is a `VideoSource::File` whose path is a video file. Its `frames` hold
//! empty surfaces except where the user painted; an empty frame shows the footage. One ffmpeg
//! process per file decodes forward from the playhead into a shared frame cache and reads ahead,
//! so playback and export run from memory; a jump starts a new process at the new frame.

use photocraft_color::PixelFormat;
use photocraft_geom::Rect;
use photocraft_raster::Surface;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Frames decoded ahead of the playhead.
const AHEAD: usize = 36;
/// Memory the frame cache may hold, shared by every clip.
const CACHE_BYTES: u64 = 3 << 30;
/// Longest wait for one frame before the layer keeps what it shows.
const WAIT: Duration = Duration::from_secs(15);
/// A decoder nobody reads from for this long stops.
const IDLE: Duration = Duration::from_secs(20);

/// What a clip is: its size, rate and length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub frames: usize,
}

struct Decoder {
    start: usize,
    next: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    info: HashMap<String, Result<Info, String>>,
    cache: HashMap<(String, usize), (Surface, u64)>,
    order: VecDeque<(String, usize)>,
    bytes: u64,
    /// Per reader (the app, an export): where it is, and the decoder working for it.
    want: HashMap<Reader, usize>,
    decoders: HashMap<Reader, Decoder>,
}

fn state() -> &'static (Mutex<State>, Condvar) {
    static S: std::sync::OnceLock<(Mutex<State>, Condvar)> = std::sync::OnceLock::new();
    S.get_or_init(|| (Mutex::new(State::default()), Condvar::new()))
}

/// One clip as read by one thread, so the app scrubbing and an export reading the same file
/// each keep their own decoder instead of restarting each other's.
type Reader = (String, std::thread::ThreadId);

fn reader(path: &str) -> Reader {
    (path.to_string(), std::thread::current().id())
}

/// Stop the decoders this thread started (an export calls this when it ends).
pub fn release() {
    let me = std::thread::current().id();
    let (m, cv) = state();
    let mut st = m.lock().unwrap_or_else(PoisonError::into_inner);
    st.decoders.retain(|(_, t), d| {
        if *t == me {
            d.stop.store(true, Ordering::Relaxed);
        }
        *t != me
    });
    st.want.retain(|(_, t), _| *t != me);
    cv.notify_all();
}

fn lock() -> MutexGuard<'static, State> {
    state().0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether frames of `source` come from the file rather than from memory.
pub fn is_streamed(path: &str) -> bool {
    crate::hr_ffmpeg::is_video(Path::new(path))
}

/// Size, rate and length of the clip at `path` (asked of ffmpeg once per file).
pub fn info(path: &str) -> Result<Info, String> {
    if let Some(i) = lock().info.get(path) {
        return i.clone();
    }
    let i = crate::hr_ffmpeg::probe(Path::new(path)).map(|p| {
        let fps = p.fps.unwrap_or(30.0);
        let frames = p.frames.unwrap_or(1).max(1);
        Info { width: p.width, height: p.height, fps, frames }
    });
    lock().info.insert(path.to_string(), i.clone());
    i
}

/// Frame `index` of the clip at `path`, in `fmt`. `None` when the file can't be read.
pub fn frame(path: &str, index: usize, fmt: PixelFormat) -> Option<Surface> {
    let info = info(path).ok()?;
    let index = index.min(info.frames.saturating_sub(1));
    let key = (path.to_string(), index);
    let me = reader(path);
    let (m, cv) = state();
    let mut st = m.lock().unwrap_or_else(PoisonError::into_inner);
    st.want.insert(me.clone(), index);
    cv.notify_all();
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some((s, _)) = st.cache.get(&key).cloned() {
            if let Some(pos) = st.order.iter().position(|k| *k == key) {
                st.order.remove(pos);
                st.order.push_back(key);
            }
            return Some(if s.format() == fmt { s } else { s.convert(fmt) });
        }
        // A decoder that will reach this frame soon is kept; anything else starts over here.
        let covers = st.decoders.get(&me).is_some_and(|d| {
            let next = d.next.load(Ordering::Relaxed);
            !d.done.load(Ordering::Relaxed) && d.start <= index && index <= next + AHEAD
        });
        if !covers {
            if st.decoders.get(&me).is_some_and(|d| d.done.load(Ordering::Relaxed) && d.start <= index && d.next.load(Ordering::Relaxed) <= index) {
                // The clip ended before this frame (its length was an estimate): show its last.
                let last = (0..index).rev().take(4).find_map(|i| st.cache.get(&(path.to_string(), i)).map(|e| e.0.clone()));
                if let Some(s) = last {
                    return Some(if s.format() == fmt { s } else { s.convert(fmt) });
                }
            }
            if let Some(old) = st.decoders.remove(&me) {
                old.stop.store(true, Ordering::Relaxed);
                cv.notify_all();
            }
            let d = spawn(me.clone(), info, index, fmt)?;
            st.decoders.insert(me.clone(), d);
        }
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        st = cv.wait_timeout(st, deadline - now).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Start ffmpeg decoding `path` forward from frame `start` into the cache.
#[cfg(not(target_arch = "wasm32"))]
fn spawn(me: Reader, info: Info, start: usize, fmt: PixelFormat) -> Option<Decoder> {
    let path = me.0.as_str();
    use std::process::{Command, Stdio};
    let ff = crate::hr_ffmpeg::ffmpeg()?;
    // Half a frame early, so the first frame out is exactly `start`.
    let at = ((start as f64 - 0.5) / f64::from(info.fps)).max(0.0);
    let mut c = Command::new(ff);
    c.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-ss", &format!("{at:.6}"), "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-vsync", "0", "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::hr_ffmpeg::hide(&mut c);
    let mut child = c.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let d = Decoder { start, next: Arc::new(AtomicUsize::new(start)), stop: Arc::new(AtomicBool::new(false)), done: Arc::new(AtomicBool::new(false)) };
    let (next, stop, done, path) = (d.next.clone(), d.stop.clone(), d.done.clone(), me.0.clone());
    let spawned = std::thread::Builder::new().name("video-frames".into()).spawn(move || {
        let (w, h) = (info.width as usize, info.height as usize);
        let rect = Rect::new(0, 0, info.width as i32, info.height as i32);
        let mut buf = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
        let (m, cv) = state();
        while !stop.load(Ordering::Relaxed) {
            // Read ahead only so far past the playhead.
            {
                let mut st = m.lock().unwrap_or_else(PoisonError::into_inner);
                let idle = Instant::now();
                loop {
                    let want = st.want.get(&me).copied().unwrap_or(start);
                    if stop.load(Ordering::Relaxed) || next.load(Ordering::Relaxed) <= want + AHEAD {
                        break;
                    }
                    // Nobody has asked for a while: let ffmpeg go; a new request starts another.
                    if idle.elapsed() > IDLE {
                        stop.store(true, Ordering::Relaxed);
                        break;
                    }
                    st = cv.wait_timeout(st, Duration::from_millis(500)).unwrap_or_else(PoisonError::into_inner).0;
                }
            }
            if stop.load(Ordering::Relaxed) || out.read_exact(&mut buf).is_err() {
                break;
            }
            let mut s = Surface::from_interleaved(PixelFormat::RGBA8, rect, &buf);
            if fmt != PixelFormat::RGBA8 {
                s = s.convert(fmt);
            }
            let n = next.load(Ordering::Relaxed);
            let mut st = m.lock().unwrap_or_else(PoisonError::into_inner);
            insert(&mut st, (path.clone(), n), s, buf.len() as u64 * (fmt.bytes_per_pixel() as u64).max(1) / 4);
            next.store(n + 1, Ordering::Relaxed);
            cv.notify_all();
        }
        let _ = child.kill();
        let _ = child.wait();
        done.store(true, Ordering::Relaxed);
        cv.notify_all();
    });
    spawned.ok().map(|_| d)
}

#[cfg(target_arch = "wasm32")]
fn spawn(_: Reader, _: Info, _: usize, _: PixelFormat) -> Option<Decoder> {
    None
}

fn insert(st: &mut State, key: (String, usize), s: Surface, bytes: u64) {
    match st.cache.insert(key.clone(), (s, bytes)) {
        Some((_, was)) => st.bytes = st.bytes.saturating_sub(was).saturating_add(bytes),
        None => {
            st.bytes = st.bytes.saturating_add(bytes);
            st.order.push_back(key);
        }
    }
    while st.bytes > CACHE_BYTES && st.order.len() > AHEAD {
        let Some(old) = st.order.pop_front() else { break };
        if let Some((_, was)) = st.cache.remove(&old) {
            st.bytes = st.bytes.saturating_sub(was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clip longer than the read-ahead plays from the file frame by frame, jumps included.
    #[test]
    fn frames_come_from_the_file_in_order_and_after_a_jump() {
        let Some(ff) = crate::hr_ffmpeg::ffmpeg() else { return };
        let dir = crate::hr_ffmpeg::temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("count.mov");
        // Each frame's red value is its number, so the test can tell frames apart.
        let ok = std::process::Command::new(ff)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:size=16x16:rate=10:duration=12",
                "-vf",
                "geq=r='N*2':g=0:b=0",
            ])
            .args(["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le"])
            .arg(&clip)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let p = clip.to_string_lossy().to_string();
        let i = info(&p).unwrap();
        assert_eq!((i.width, i.height), (16, 16));
        assert!((115..=125).contains(&i.frames), "{}", i.frames);
        let red = |n: usize| frame(&p, n, PixelFormat::RGBA8).map(|s| s.rgba(8, 8)[0] * 255.0).unwrap();
        let (a, b) = (red(3), red(4));
        assert!(b > a, "{a} {b}");
        let far = red(100);
        assert!((far - 200.0).abs() < 6.0, "{far}");
        let back = red(5);
        assert!((back - 10.0).abs() < 6.0, "{back}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

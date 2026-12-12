//! fork(animation): a safety net for the canvas's redraw area in animated documents (UPSTREAM.md › Animation
//! mode). The canvas redraws only the area a command reports; a command that changes pixels it
//! doesn't report leaves stale pixels on screen while the Layers thumbnails move on. In a
//! document with a timeline, every command's report is checked against what really changed;
//! a short report is widened (so the canvas stays right) and logged to
//! `<PHOTOCRAFT_HR_HOME>/logs/canvas.log`, so the command at fault can be found and fixed.

use photocraft_doc::Document;
use photocraft_geom::{Rect, TILE_SIZE};

use crate::DocState;

/// Largest log kept; past it, nothing more is written.
const MAX_LOG: u64 = 1 << 20;

/// `r` grown outwards to whole tiles: a stroke reports its dabs, but changes whole tiles.
fn to_tiles(r: Rect) -> Rect {
    let lo = |v: i32| v.div_euclid(TILE_SIZE).saturating_mul(TILE_SIZE);
    let hi = |v: i32| v.saturating_add(TILE_SIZE - 1).div_euclid(TILE_SIZE).saturating_mul(TILE_SIZE);
    Rect::new(lo(r.x0), lo(r.y0), hi(r.x1), hi(r.y1))
}

/// Check command `id`'s reported redraw area against `before` → the current document.
pub(crate) fn check(id: &str, before: &Document, st: &mut DocState) {
    if st.doc.timeline.is_none() && before.timeline.is_none() {
        return;
    }
    let Some(reported) = st.last_damage else { return };
    let real = crate::layer_multi_cmds::step_damage(before, &st.doc);
    let fixed = match real {
        None => None,
        Some(r) if r.is_empty() => return,
        Some(r) if to_tiles(reported).contains_rect(&r) => return,
        Some(r) => Some(if reported.is_empty() { r } else { reported.union(&r) }),
    };
    log(&format!("{id}: reported {reported:?}, changed {real:?}; redrawing {fixed:?}"));
    st.last_damage = fixed;
}

fn log(line: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Write;
        let Some(home) = std::env::var_os("PHOTOCRAFT_HR_HOME") else { return };
        let dir = std::path::PathBuf::from(home).join("logs");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("canvas.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG) {
            return;
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{secs} {line}");
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = line;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_report_is_widened_to_what_changed() {
        let mut s = crate::Session::new();
        s.execute("file.new", serde_json::json!({"width": 600, "height": 300})).unwrap();
        s.execute("timeline.create", serde_json::json!({"duration": 10, "fps": 24.0})).unwrap();
        s.execute("layer.new.layer", serde_json::json!({})).unwrap();
        let before = s.active().unwrap().doc.clone();
        s.execute("edit.fillForeground", serde_json::json!({})).unwrap();
        let st = s.active_mut().unwrap();
        // As if the fill had reported only a corner.
        st.last_damage = Some(Rect::new(0, 0, 4, 4));
        check("test", &before, st);
        assert!(st.last_damage.is_none_or(|d| d.contains(500, 250)), "{:?}", st.last_damage);
    }
}

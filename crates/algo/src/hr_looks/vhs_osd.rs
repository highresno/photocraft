//! fork(pixel-effects): VHS's on-screen text (UPSTREAM.md › Camera and retro effects › VHS): the player's
//! status ("PLAY ▶", "PAUSE ❚❚", "FF ▶▶") and tape speed top left, the tape counter top right and
//! a camcorder clock and date bottom left, in our own blocky 5 × 7 letters, white with a dark
//! shadow. It is drawn into the picture before the tape plays it, so it bleeds and tears with it.

use photocraft_geom::Rect;

/// Rows of a 5 × 7 letter, top first; bit 4 is the left column.
fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '\'' => [0x0C, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        // The player's symbols: ▶ and a pause bar.
        '>' => [0x10, 0x18, 0x1C, 0x1E, 0x1C, 0x18, 0x10],
        '|' => [0x1B, 0x1B, 0x1B, 0x1B, 0x1B, 0x1B, 0x1B],
        _ => return None,
    })
}

/// What the overlay shows.
#[derive(Clone, Debug, Default)]
pub(crate) struct Lines {
    pub status: Option<String>,
    pub speed: Option<String>,
    pub counter: Option<String>,
    pub clock: Option<String>,
    pub date: Option<String>,
}

/// The laid-out text: each line's top-left corner and letters, and the letter pixel size.
pub(crate) struct Osd {
    items: Vec<(i32, i32, Vec<char>)>,
    s: i32,
}

/// One letter is 5 pixels and a gap wide.
const ADVANCE: i32 = 6;

impl Osd {
    /// `lines` laid out over `b`, letters `size` (1–100) of the picture's height.
    pub(crate) fn new(b: Rect, size: f32, lines: Lines) -> Osd {
        let h = b.height().max(1) as f32;
        let s = ((h * size.clamp(1.0, 100.0) / 100.0 * 0.015).round() as i32).clamp(1, 256);
        let (mx, my) = ((b.width() as f32 * 0.06) as i32, (h * 0.07) as i32);
        let line = 7 * s + 3 * s;
        let mut items = Vec::new();
        let text = |t: &str| t.to_uppercase().chars().take(40).collect::<Vec<char>>();
        let (left, top) = (b.x0 + mx, b.y0 + my);
        if let Some(t) = lines.status {
            items.push((left, top, text(&t)));
        }
        if let Some(t) = lines.speed {
            items.push((left, top + line, text(&t)));
        }
        if let Some(t) = lines.counter {
            let t = text(&t);
            let w = t.len() as i32 * ADVANCE * s;
            items.push((b.x1 - mx - w, top, t));
        }
        let bottom = b.y1 - my - 7 * s;
        match (lines.clock, lines.date) {
            (Some(c), Some(d)) => {
                items.push((left, bottom - line, text(&c)));
                items.push((left, bottom, text(&d)));
            }
            (Some(t), None) | (None, Some(t)) => items.push((left, bottom, text(&t))),
            (None, None) => {}
        }
        Osd { items, s }
    }

    /// The letter pixel size, which is also the shadow's offset.
    pub(crate) fn pixel(&self) -> i32 {
        self.s
    }

    /// Whether `(x, y)` is on a letter.
    pub(crate) fn ink(&self, x: i32, y: i32) -> bool {
        let s = self.s;
        for (x0, y0, chars) in &self.items {
            if y < *y0 || y >= y0 + 7 * s || x < *x0 {
                continue;
            }
            let col = (x - x0) / s;
            let (k, gx) = (col / ADVANCE, col % ADVANCE);
            let Some(c) = chars.get(k as usize) else { continue };
            if gx >= 5 {
                continue;
            }
            let row = ((y - y0) / s) as usize;
            if glyph(*c).and_then(|g| g.get(row).copied()).is_some_and(|bits| bits >> (4 - gx) & 1 == 1) {
                return true;
            }
        }
        false
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_sits_top_right_and_the_date_bottom_left() {
        let b = Rect::new(0, 0, 640, 480);
        let osd = Osd::new(b, 40.0, Lines { counter: Some("0:00:00".into()), date: Some("JAN. 01 1996".into()), ..Lines::default() });
        let inked = |r: Rect| (r.y0..r.y1).any(|y| (r.x0..r.x1).any(|x| osd.ink(x, y)));
        assert!(inked(Rect::new(320, 0, 640, 120)), "counter top right");
        assert!(inked(Rect::new(0, 360, 320, 480)), "date bottom left");
        assert!(!inked(Rect::new(0, 0, 320, 120)), "no status asked for");
    }
}

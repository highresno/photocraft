//! fork(guides-fields-text): guides that mark the trim of a print (UPSTREAM.md › Guides and bleed
//! in PSD and PDF).
//!
//! New Bleed Guide marks its four guides (`GuideBoard::bleed`), and a PDF page takes its trim line
//! from them ([`trim`]). The mark sits on the guide's artboard entry, so it moves, scales and turns
//! with the guide, and goes when the guide is moved by hand or deleted.

use crate::{Document, GuideBoard, Guides, LayerId};

/// A guide's position is also its key, so two boards can't have a guide at one position. The second
/// board's is put this far off: 1/65536 px, too little to see and lost in a PSD's 1/32 px steps.
const NUDGE: f64 = 1.0 / 65536.0;
/// How many boards can share one position.
const MAX_SHARED: u32 = 256;
/// How far the four bleeds may differ, in pixels: Image Size rounds a board's edges to whole pixels.
const EVEN: f64 = 1.01;

impl Guides {
    /// Puts a guide of `board` at `at` and returns its exact position. A guide the board already has
    /// there is used; one of another board stays that board's.
    pub fn hr_place(&mut self, vertical: bool, at: f64, board: LayerId) -> f64 {
        let near = f64::from(MAX_SHARED) * NUDGE;
        if let Some(b) = self.hr_boards.iter().find(|b| b.board == board && b.vertical == vertical && (b.position - at).abs() < near) {
            return b.position;
        }
        let list = if vertical { &mut self.vertical } else { &mut self.horizontal };
        let owned = |p: f64| self.hr_boards.iter().any(|b| b.vertical == vertical && b.position == p);
        let mut pos = at;
        for _ in 0..MAX_SHARED {
            if !owned(pos) {
                break;
            }
            pos += NUDGE;
        }
        if !list.contains(&pos) {
            list.push(pos);
        }
        self.set_board(vertical, pos, board);
        pos
    }

    /// Marks the guide of `board` at `position` as a bleed guide, or not.
    pub fn hr_mark_bleed(&mut self, vertical: bool, position: f64, board: LayerId, on: bool) {
        for b in self.hr_boards.iter_mut().filter(|b| b.board == board && b.vertical == vertical && b.position == position) {
            b.bleed = on;
        }
    }

    /// The guides of `board` stop being its bleed guides (a new bleed replaces them).
    pub fn hr_clear_bleed(&mut self, board: LayerId) {
        self.hr_boards.iter_mut().filter(|b| b.board == board).for_each(|b| b.bleed = false);
    }
}

/// Where an artboard's print is cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trim {
    /// The board has no bleed guides.
    None,
    /// It has, but not one at the same distance from every edge (one was moved or deleted, or the
    /// board was resized), so where to cut is unknown.
    Uneven,
    /// `[left, top, right, bottom]` in document pixels.
    At([f64; 4]),
}

/// The trim line of artboard `board`, from its bleed guides.
pub fn trim(doc: &Document, board: LayerId) -> Trim {
    let Some(r) = doc.layer(board).and_then(|l| l.artboard()).map(|a| a.rect) else { return Trim::None };
    let marked: Vec<&GuideBoard> = doc.guides.hr_boards.iter().filter(|b| b.board == board && b.bleed).collect();
    if marked.is_empty() {
        return Trim::None;
    }
    let ends = |vertical: bool| match marked.iter().filter(|b| b.vertical == vertical).map(|b| b.position).collect::<Vec<_>>()[..] {
        [a, b] => Some((a.min(b), a.max(b))),
        _ => None,
    };
    let (Some((x0, x1)), Some((y0, y1))) = (ends(true), ends(false)) else { return Trim::Uneven };
    let bleeds = [x0 - f64::from(r.x0), y0 - f64::from(r.y0), f64::from(r.x1) - x1, f64::from(r.y1) - y1];
    let (least, most) = bleeds.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    if least > 0.0 && most - least <= EVEN && x1 > x0 && y1 > y0 { Trim::At([x0, y0, x1, y1]) } else { Trim::Uneven }
}

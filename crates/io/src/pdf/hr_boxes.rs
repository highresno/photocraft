//! fork(guides-fields-text): the page boxes a printer reads (UPSTREAM.md › Guides and bleed in PSD
//! and PDF): an artboard with bleed guides gets a TrimBox where the print is cut and a BleedBox out
//! to the page's edge.

use photocraft_doc::hr_bleed::{Trim, trim};
use photocraft_doc::{Document, LayerId};

/// The page dictionary entries for `board` (empty without bleed guides), and what to tell the
/// person when its guides don't say where to cut.
pub fn entries(doc: &Document, board: LayerId, name: &str) -> (String, Option<String>) {
    let Some(r) = doc.layer(board).and_then(|l| l.artboard()).map(|a| a.rect) else { return Default::default() };
    match trim(doc, board) {
        Trim::None => Default::default(),
        Trim::Uneven => (
            String::new(),
            Some(format!("\"{name}\" was saved without trim and bleed: its bleed guides are not at the same distance from every edge; make them again with New Bleed Guide")),
        ),
        Trim::At([x0, y0, x1, y1]) => {
            let k = 72.0 / f64::from(doc.resolution_dpi.max(1.0));
            let (left, top) = (f64::from(r.x0), f64::from(r.y1));
            // PDF counts up from the bottom-left corner.
            let cut = [(x0 - left) * k, (top - y1) * k, (x1 - left) * k, (top - y0) * k];
            let (w, h) = (f64::from(r.width()) * k, f64::from(r.height()) * k);
            let [a, b, c, d] = cut;
            (format!(" /TrimBox [{a:.3} {b:.3} {c:.3} {d:.3}] /BleedBox [0 0 {w:.2} {h:.2}]"), None)
        }
    }
}

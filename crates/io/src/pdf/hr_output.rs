//! fork(guides-fields-text): the scale, PPI and bleed picked when saving a PDF (UPSTREAM.md › PDF
//! Options).
//!
//! The document is never resized: the page's own matrix makes it smaller, so vectors and text stay
//! what they are, and only pictures are resampled, to the PPI the written file is to have.

use photocraft_doc::hr_bleed::{Trim, trim};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use photocraft_geom::Rect;
use photocraft_raster::{Interrupt, Surface};

use crate::IoError;

/// The longest page side in user units; a longer page counts in bigger units (PDF 1.6).
const MAX_SIDE: f64 = 14_400.0;
/// The most a picture on a page may measure a side.
const MAX_PIXELS: f64 = 300_000.0;

/// How a PDF page is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PdfPage {
    /// The page is 1:`scale` of the document.
    pub scale: f64,
    /// Pixels per inch of the written page, whatever the scale; `None` is the document's own.
    pub ppi: Option<f64>,
    /// Keep the bleed around the trim line; `false` cuts the page there. Nothing without bleed guides.
    pub bleed: bool,
}

impl Default for PdfPage {
    fn default() -> Self {
        Self { scale: 1.0, ppi: None, bleed: true }
    }
}

impl PdfPage {
    pub const SCALE: std::ops::RangeInclusive<f64> = 1.0..=1000.0;
    pub const PPI: std::ops::RangeInclusive<f64> = 1.0..=9999.0;
}

/// One artboard laid out as a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// What the page shows, in document pixels (`[left, top, right, bottom]`).
    region: [f64; 4],
    /// The whole pixels around it: what is drawn.
    pub(super) image: Rect,
    /// The size `image` is written at.
    pub(super) out: (u32, u32),
    /// Page units per document pixel.
    pub(super) k: f64,
    /// Points per page unit.
    unit: f64,
    /// The page dictionary's extra entries.
    pub entries: String,
    /// What to tell the person about it.
    pub warnings: Vec<String>,
    /// The page in millimetres.
    pub mm: (f64, f64),
    /// The page in pixels.
    pub pixels: (u32, u32),
}

/// Whether `board` has bleed that can be left out.
pub fn has_bleed(doc: &Document, board: LayerId) -> bool {
    matches!(trim(doc, board), Trim::At(_))
}

/// Lays `board` (named `name`, at `rect`) out as `page` asks.
pub fn sheet(doc: &Document, board: LayerId, name: &str, rect: Rect, page: PdfPage) -> Result<Sheet, IoError> {
    lay_out(doc, trim(doc, board), name, rect, page)
}

/// The whole canvas of `doc` as a page at its own size.
pub(super) fn canvas(doc: &Document) -> Result<Sheet, IoError> {
    lay_out(doc, Trim::None, "", doc.bounds(), PdfPage::default())
}

fn lay_out(doc: &Document, cut: Trim, name: &str, rect: Rect, page: PdfPage) -> Result<Sheet, IoError> {
    let bad = |what: &str| Err(IoError::Unsupported(format!("PDF: {what}")));
    if !PdfPage::SCALE.contains(&page.scale) {
        return bad("the scale must be from 1:1 to 1:1000");
    }
    if page.ppi.is_some_and(|p| !PdfPage::PPI.contains(&p)) {
        return bad("the PPI must be from 1 to 9999");
    }
    let dpi = f64::from(doc.resolution_dpi.max(1.0));
    let whole = [rect.x0, rect.y0, rect.x1, rect.y1].map(f64::from);
    let mut warnings = Vec::new();
    let cut = match cut {
        Trim::At(t) => Some(t),
        Trim::None => None,
        Trim::Uneven => {
            warnings.push(format!(
                "\"{name}\" was saved without trim and bleed: its bleed guides are not at the same distance from every edge; make them again with New Bleed Guide"
            ));
            None
        }
    };
    let region = cut.filter(|_| !page.bleed).unwrap_or(whole);
    let [x0, y0, x1, y1] = region;
    let (w, h) = (x1 - x0, y1 - y0);
    // Guides made by a drag can miss a whole pixel by a hair; that is not another row of pixels.
    let image = Rect::new((x0 + 1e-3).floor() as i32, (y0 + 1e-3).floor() as i32, (x1 - 1e-3).ceil() as i32, (y1 - 1e-3).ceil() as i32).intersect(&rect);
    let factor = page.ppi.unwrap_or(dpi) / (dpi * page.scale);
    let pixels = |v: f64| (v * factor).round().max(1.0);
    let (iw, ih) = (f64::from(image.width()), f64::from(image.height()));
    if image.is_empty() || pixels(iw.max(ih)) > MAX_PIXELS {
        return bad("the page would have too many pixels; choose a lower PPI or a smaller scale");
    }
    // Points on the page per document pixel, before the page's unit.
    let pt = 72.0 / (dpi * page.scale);
    let unit = (w.max(h) * pt / MAX_SIDE).ceil().max(1.0);
    let k = pt / unit;
    let mut entries = String::new();
    if unit > 1.0 {
        entries.push_str(&format!(" /UserUnit {unit}"));
        warnings.push("the page is longer than 5080 mm; some programs show it smaller than it is".into());
    }
    if let Some([a, b, c, d]) = cut.filter(|_| page.bleed) {
        // PDF counts up from the bottom-left corner.
        let [l, bottom, r, top] = [(a - x0) * k, (y1 - d) * k, (c - x0) * k, (y1 - b) * k];
        entries.push_str(&format!(" /TrimBox [{l:.3} {bottom:.3} {r:.3} {top:.3}] /BleedBox [0 0 {:.2} {:.2}]", w * k, h * k));
    }
    Ok(Sheet {
        region,
        image,
        out: (pixels(iw) as u32, pixels(ih) as u32),
        k,
        unit,
        entries,
        warnings,
        mm: (w * pt * 25.4 / 72.0, h * pt * 25.4 / 72.0),
        pixels: (pixels(w) as u32, pixels(h) as u32),
    })
}

impl Sheet {
    /// The page's size in its own units.
    pub fn paper(&self) -> (f64, f64) {
        let [x0, y0, x1, y1] = self.region;
        ((x1 - x0) * self.k, (y1 - y0) * self.k)
    }

    /// Where the drawn pixels lie on the page (`x, y, width, height`).
    pub(super) fn rect(&self) -> (f64, f64, f64, f64) {
        let [x0, _, _, y1] = self.region;
        let r = self.image;
        ((f64::from(r.x0) - x0) * self.k, (y1 - f64::from(r.y1)) * self.k, f64::from(r.width()) * self.k, f64::from(r.height()) * self.k)
    }

    /// `ops`, drawn in document pixels (y down), on the page.
    pub(super) fn placed(&self, ops: &str) -> String {
        let [x0, _, _, y1] = self.region;
        let k = self.k;
        format!("q {k} 0 0 -{k} {} {} cm\n{ops}Q\n", -x0 * k, y1 * k)
    }

    /// Whether the page needs what PDF 1.6 added.
    pub fn large(&self) -> bool {
        self.unit > 1.0
    }

    /// `s`, drawn over [`Self::image`], at the size it is written at, and the area it then fills.
    pub(super) fn fitted(&self, s: Surface, ctl: &Interrupt) -> Result<(Surface, Rect), IoError> {
        let r = self.image;
        if self.out == (r.width(), r.height()) {
            return Ok((s, r));
        }
        ctl.check().map_err(|_| IoError::Cancelled)?;
        let (sx, sy) = self.factors();
        let at_origin = if (r.x0, r.y0) == (0, 0) { s } else { photocraft_algo::resample::translate_surface(&s, r.x0.saturating_neg(), r.y0.saturating_neg()) };
        let canvas = Rect::new(0, 0, r.width() as i32, r.height() as i32);
        let small = photocraft_algo::resample::resize_surface_in_canvas(&at_origin, sx, sy, photocraft_algo::resample::Resample::BicubicAutomatic, canvas);
        ctl.check().map_err(|_| IoError::Cancelled)?;
        Ok((small, Rect::new(0, 0, self.out.0 as i32, self.out.1 as i32)))
    }

    fn factors(&self) -> (f64, f64) {
        (f64::from(self.out.0) / f64::from(self.image.width().max(1)), f64::from(self.out.1) / f64::from(self.image.height().max(1)))
    }

    /// The matrix that places picture `r` (within what [`Self::fitted`] fills) in document pixels.
    pub(super) fn picture(&self, r: Rect, area: Rect) -> String {
        let (sx, sy) = self.factors();
        let x = f64::from(self.image.x0) + f64::from(r.x0 - area.x0) / sx;
        let bottom = f64::from(self.image.y0) + f64::from(r.y1 - area.y0) / sy;
        format!("{} 0 0 -{} {x} {bottom} cm", f64::from(r.width()) / sx, f64::from(r.height()) / sy)
    }
}

/// Calls `row` with bands of `r` of `s`, so a large picture is never held as floats.
pub(super) fn in_bands(s: &Surface, r: Rect, mut row: impl FnMut(&[f32])) {
    let mut values = Vec::new();
    let mut y = r.y0;
    while y < r.y1 {
        let end = y.saturating_add(256).min(r.y1);
        s.read_region_into(Rect::new(r.x0, y, r.x1, end), &mut values);
        row(&values);
        y = end;
    }
}

/// `doc` with its layers on one see-through artboard as large as the canvas: how a document without
/// artboards is laid out as a page. `None` when it has artboards.
pub(super) fn boarded(doc: &Document) -> Option<Document> {
    if !doc.artboards().is_empty() {
        return None;
    }
    let mut out = doc.clone();
    let mut board = Layer::group(doc.name.clone(), std::mem::take(&mut out.layers));
    if let LayerContent::Group(g) = &mut board.content {
        let mut a = photocraft_doc::comps::Artboard::new(doc.bounds());
        a.background = photocraft_doc::comps::ArtboardBackground::Transparent;
        g.artboard = Some(a);
    }
    out.layers = vec![board];
    Some(out)
}

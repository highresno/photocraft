//! fork(smart-objects-io): display previews of AI/PDF Smart Objects, read by Imagine itself.
//!
//! When an AI (PDF-compatible) or PDF Smart Object is edited in Illustrator and saved, the
//! layer needs an SVG preview of the new contents. This used to come from the Vector app's
//! `vectorcraft-cli`; it now comes from the PDF reader Imagine already uses for File › Open.
//!
//! The first page is read as vector shapes where it can be (painted paths, through the editable
//! PDF importer when that feature is built in); a page with images, clips, gradients or text is
//! drawn as one transparent picture instead. Either way the result goes through Export Vector's
//! SVG writer (`hr_vector_export::export_svg`), so there is one SVG writer in the app. The SVG's
//! size is the page size in CSS pixels (1 pt = 4/3 px), as the old converter gave.

use crate::{IoError, hr_vector_export};
use craft_pdf::raster::{self, RenderCache};
use photocraft_color::{ColorMode, PixelFormat, SampleType};
use photocraft_doc::{Document, Layer, LayerContent};
use photocraft_geom::{Rect, Size};
use photocraft_raster::{Interrupt, Surface};
use std::fmt::Write as _;

/// The largest preview SVG the Smart Object display path accepts.
const MAX_SVG_BYTES: usize = 15 * 1024 * 1024;
/// Picture resolutions tried, best first, until the SVG fits [`MAX_SVG_BYTES`].
const RASTER_DPI: [f64; 3] = [300.0, 150.0, 72.0];
/// The most picture pixels one preview may hold.
const MAX_RASTER_PIXELS: u64 = 24_000_000;

/// True when [`svg`] can read `bytes`: a PDF, or an AI saved with PDF compatibility.
pub fn is_readable(bytes: &[u8]) -> bool {
    super::is_pdf(bytes)
}

/// An SVG preview of the first page of a PDF or PDF-compatible AI file.
pub fn svg(bytes: &[u8], ctl: &Interrupt) -> Result<Vec<u8>, IoError> {
    if !super::is_pdf(bytes) {
        return Err(IoError::Unsupported("Imagine reads AI and PDF Smart Objects saved with PDF compatibility; this file is not".into()));
    }
    ctl.check().map_err(|_| IoError::Cancelled)?;
    let pdf = craft_pdf::open_slice_with_options(bytes, None, &craft_pdf::OpenOptions::default()).map_err(super::open_error)?;
    let page = pdf.pages().first().ok_or_else(|| IoError::Unsupported("PDF has no pages".into()))?;
    let (width_pt, height_pt) = page.render_dimensions();
    let (width_pt, height_pt) = (f64::from(width_pt), f64::from(height_pt));
    if !width_pt.is_finite() || !height_pt.is_finite() || width_pt <= 0.0 || height_pt <= 0.0 {
        return Err(IoError::Unsupported("PDF page has no area".into()));
    }

    #[cfg(feature = "pdf-editable")]
    if let Some(svg) = vector(page, width_pt, height_pt, ctl)? {
        return Ok(svg);
    }

    let mut last = None;
    for requested in RASTER_DPI {
        let dpi = super::effective_dpi(
            requested,
            &[(width_pt, height_pt)],
            u64::from(raster::MAX_SIDE),
            raster::MAX_PIXELS.min(MAX_RASTER_PIXELS),
            MAX_RASTER_PIXELS,
        );
        let doc = picture(page, width_pt, height_pt, dpi, ctl)?;
        let svg = wrap(&doc, width_pt, height_pt)?;
        if svg.len() <= MAX_SVG_BYTES {
            return Ok(svg);
        }
        last = Some(svg.len());
    }
    Err(IoError::Unsupported(format!("the preview is too large ({} MB) even at 72 dpi", last.unwrap_or(0) >> 20)))
}

/// The page as vector shapes, or `None` when it holds something only a picture can show.
#[cfg(feature = "pdf-editable")]
fn vector(page: &craft_pdf::syntax::page::Page<'_>, width_pt: f64, height_pt: f64, ctl: &Interrupt) -> Result<Option<Vec<u8>>, IoError> {
    // Shapes keep full precision at any size; 4/3 px per point is the SVG's own unit.
    let width = super::page_pixels(width_pt, 96.0);
    let height = super::page_pixels(height_pt, 96.0);
    let rect = Rect::new(0, 0, width as i32, height as i32);
    let layers = match crate::pdf_editable::page(page, rect, ctl) {
        Ok(layers) => layers,
        Err(crate::pdf_editable::EditableError::Cancelled) => return Err(IoError::Cancelled),
        Err(crate::pdf_editable::EditableError::Unsupported(_)) => return Ok(None),
    };
    // Text from the PDF may need its embedded font, which a preview can't keep: draw it instead.
    if layers.is_empty() || layers.iter().any(|layer| matches!(&layer.content, LayerContent::Text(_))) {
        return Ok(None);
    }
    let mut doc = Document::new("Artwork", Size::new(width, height), ColorMode::Rgb, SampleType::U8);
    doc.resolution_dpi = 96.0;
    doc.layers = layers;
    let svg = wrap(&doc, width_pt, height_pt)?;
    Ok((svg.len() <= MAX_SVG_BYTES).then_some(svg))
}

/// The page drawn on a transparent background at `dpi`, as a one-layer document.
fn picture(page: &craft_pdf::syntax::page::Page<'_>, width_pt: f64, height_pt: f64, dpi: f64, ctl: &Interrupt) -> Result<Document, IoError> {
    let width = super::page_pixels(width_pt, dpi);
    let height = super::page_pixels(height_pt, dpi);
    if width > raster::MAX_SIDE || height > raster::MAX_SIDE || u64::from(width) * u64::from(height) > MAX_RASTER_PIXELS {
        return Err(IoError::Unsupported("PDF page is too large for a preview".into()));
    }
    let cache = RenderCache::new();
    let options = raster::Options {
        scale: [(dpi / 72.0) as f32; 2],
        size: Some([width, height]),
        offset: [0.0, 0.0],
        // Transparent, unlike File › Open: a logo's empty areas must stay see-through.
        background: [0, 0, 0, 0],
        color_replacement: None,
    };
    let rendered = super::render_page(page, &cache, &options, ctl).map_err(|error| super::render_error(1, dpi, error))?;
    let bytes = rendered.bytes();
    let mut surface = Surface::new(PixelFormat::new(ColorMode::Rgb, SampleType::U8, true));
    // craft-pdf gives premultiplied RGBA8; the surface holds straight alpha. Row bands keep the
    // f32 buffer small.
    const BAND_ROWS: usize = 256;
    let row_bytes = width as usize * 4;
    let band_bytes = row_bytes.saturating_mul(BAND_ROWS);
    let mut data: Vec<f32> = Vec::new();
    if data.try_reserve_exact(band_bytes).is_err() {
        return Err(IoError::Unsupported("PDF preview needs more memory than is available".into()));
    }
    for (band, rows) in bytes.chunks(band_bytes).enumerate() {
        ctl.check().map_err(|_| IoError::Cancelled)?;
        data.clear();
        for px in rows.chunks_exact(4) {
            let (r, g, b, a) = (f32::from(px[0]), f32::from(px[1]), f32::from(px[2]), f32::from(px[3]));
            if a <= 0.0 {
                data.extend([0.0; 4]);
            } else {
                data.extend([(r / a).min(1.0), (g / a).min(1.0), (b / a).min(1.0), a / 255.0]);
            }
        }
        let top = (band * BAND_ROWS) as i32;
        let band_height = (rows.len() / row_bytes) as u32;
        surface.write_region(Rect::from_xywh(0, top, width, band_height), &data);
    }
    let mut doc = Document::new("Artwork", Size::new(width, height), ColorMode::Rgb, SampleType::U8);
    doc.resolution_dpi = dpi as f32;
    doc.layers.push(Layer::new("Artwork", LayerContent::Raster(surface)));
    Ok(doc)
}

/// `doc` as SVG, sized to the page in CSS pixels whatever resolution `doc` was made at.
fn wrap(doc: &Document, width_pt: f64, height_pt: f64) -> Result<Vec<u8>, IoError> {
    let inner = hr_vector_export::export_svg(doc)?.bytes;
    let inner = String::from_utf8(inner).map_err(|_| IoError::Unsupported("the preview SVG is not UTF-8".into()))?;
    let inner = inner.strip_prefix("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n").unwrap_or(&inner);
    let (w, h) = (width_pt * 4.0 / 3.0, height_pt * 4.0 / 3.0);
    let (vw, vh) = (doc.size.width, doc.size.height);
    let mut out = String::with_capacity(inner.len() + 200);
    let _ = write!(out, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {vw} {vh}" preserveAspectRatio="none">{inner}</svg>"#);
    Ok(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-page PDF written by our own PDF writer: a red square in the left half of a page that
    /// is otherwise empty.
    fn red_square_pdf() -> Vec<u8> {
        let mut doc = Document::new("Square", Size::new(80, 40), ColorMode::Rgb, SampleType::U8);
        doc.resolution_dpi = 72.0;
        let mut surface = Surface::new(PixelFormat::new(ColorMode::Rgb, SampleType::U8, true));
        let data: Vec<f32> = (0..40 * 40).flat_map(|_| [1.0, 0.0, 0.0, 1.0]).collect();
        surface.write_region(Rect::from_xywh(0, 0, 40, 40), &data);
        doc.layers.push(Layer::new("Square", LayerContent::Raster(surface)));
        crate::pdf::export(&doc, false, &Interrupt::NONE).unwrap().bytes
    }

    #[test]
    fn a_pdf_becomes_a_page_sized_svg_that_keeps_its_empty_areas_clear() {
        let svg = svg(&red_square_pdf(), &Interrupt::NONE).unwrap();
        let raster = crate::svg::rasterize_bounded(&svg, 1.0, 24_000_000).unwrap();
        // 80 × 40 pt is about 107 × 53 CSS px.
        assert!(raster.rect.width() > 80 && raster.rect.height() > 40, "{:?}", raster.rect);
        let (x0, y0) = (raster.rect.x0, raster.rect.y0);
        let left = raster.get(x0 + raster.rect.width() as i32 / 4, y0 + raster.rect.height() as i32 / 2);
        assert!(left[3] > 0.9 && left[0] > 0.9 && left[1] < 0.1, "left half is red: {left:?}");
    }

    #[test]
    fn non_pdf_sources_are_refused_without_a_panic() {
        for bytes in [&b""[..], b"%!PS-Adobe-3.0 EPSF-3.0", b"%PDF-1.7 not really", b"<svg/>"] {
            assert!(svg(bytes, &Interrupt::NONE).is_err());
        }
    }
}

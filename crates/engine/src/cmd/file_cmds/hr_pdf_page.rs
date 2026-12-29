//! fork(guides-fields-text): what a save's params ask of a PDF (UPSTREAM.md › PDF Options).

use std::borrow::Cow;

use photocraft_doc::{ColorMode, Document};
use photocraft_io::pdf::hr_ink::PdfProfile;
use photocraft_io::pdf::hr_output::{Boards, PdfPage};
use photocraft_io::pdf::hr_standard::{Standard, check};

use super::{EngineError, Result, Value, json};

/// The params a PDF save takes; any of them answers PDF Options.
pub const PDF_PAGE_KEYS: [&str; 8] = ["pdfScale", "pdfPpi", "pdfBleed", "pdfBleedMm", "pdfArtboards", "pdfProfile", "pdfJpeg", "pdfStandard"];

/// The profile named `spec` (a built-in id or a file's path) for a PDF.
pub fn pdf_profile(spec: &str) -> Result<PdfProfile> {
    crate::color_cmds::resolve_profile(spec, None, None).map(|p| PdfProfile::new(spec, &p))
}

/// [`PDF_PAGE_KEYS`] in command `cmd`'s params; `None` when none is given.
pub fn pdf_page_param(p: &Value, cmd: &str) -> Result<Option<PdfPage>> {
    let given = |k: &str| p.get(k).filter(|v| !v.is_null());
    if PDF_PAGE_KEYS.iter().all(|k| given(k).is_none()) {
        return Ok(None);
    }
    let bad = |msg: String| EngineError::BadParams { cmd: cmd.into(), msg };
    let number = |k: &str, range: std::ops::RangeInclusive<f64>| {
        given(k)
            .map(|v| {
                v.as_f64()
                    .filter(|n| range.contains(n))
                    .ok_or_else(|| bad(format!("`{k}` must be a number from {} to {}, got {v}", range.start(), range.end())))
            })
            .transpose()
    };
    let word = |k: &str| given(k).map(|v| v.as_str().ok_or_else(|| bad(format!("`{k}` must be a string, got {v}")))).transpose();
    let d = PdfPage::default();
    let page = PdfPage {
        scale: number("pdfScale", PdfPage::SCALE)?.unwrap_or(d.scale),
        ppi: number("pdfPpi", PdfPage::PPI)?,
        bleed: given("pdfBleed").map(|v| v.as_bool().ok_or_else(|| bad(format!("`pdfBleed` must be true or false, got {v}")))).transpose()?.unwrap_or(d.bleed),
        bleed_mm: number("pdfBleedMm", PdfPage::BLEED_MM)?,
        boards: word("pdfArtboards")?
            .map(|s| Boards::parse(s).ok_or_else(|| bad(format!("`pdfArtboards` must be \"active\", \"all\" or \"whole\", got \"{s}\""))))
            .transpose()?
            .unwrap_or_default(),
        profile: word("pdfProfile")?.map(pdf_profile).transpose()?,
        jpeg: number("pdfJpeg", 0.0..=12.0)?.map(|q| q.round() as u8),
        standard: word("pdfStandard")?
            .map(|s| Standard::parse(s).ok_or_else(|| bad(format!("`pdfStandard` must be \"x1a\" or \"x4\", got \"{s}\""))))
            .transpose()?,
    };
    check(&page).map_err(|e| bad(e.to_string()))?;
    Ok(Some(page))
}

/// Adds `page` to a recorded save step.
pub fn record_pdf_page(page: &PdfPage, step: &mut Value) {
    step["pdfScale"] = json!(page.scale);
    step["pdfBleed"] = json!(page.bleed);
    step["pdfArtboards"] = json!(page.boards.id());
    let more = [
        ("pdfPpi", page.ppi.map(|v| json!(v))),
        ("pdfBleedMm", page.bleed_mm.map(|v| json!(v))),
        ("pdfProfile", page.profile.as_ref().map(|p| json!(p.spec))),
        ("pdfJpeg", page.jpeg.map(|v| json!(v))),
        ("pdfStandard", page.standard.map(|v| json!(v.id()))),
    ];
    for (key, value) in more {
        if let Some(v) = value {
            step[key] = v;
        }
    }
}

/// `doc` with its colours named, so the file says what its numbers mean: a document without a
/// profile is in the working space.
pub(super) fn tagged<'a>(doc: Cow<'a, Document>, page: &PdfPage) -> Cow<'a, Document> {
    if *page == PdfPage::default() || doc.icc_profile.is_some() || doc.mode != ColorMode::Rgb {
        return doc;
    }
    let icc = crate::color_cmds::document_profile(&doc).to_bytes();
    let mut doc = doc;
    doc.to_mut().icc_profile = Some(icc);
    doc
}

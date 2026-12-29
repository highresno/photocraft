//! fork(guides-fields-text): the PDF page a save asks for (UPSTREAM.md › PDF Options).

use photocraft_io::pdf::hr_output::PdfPage;

use super::{EngineError, Result, Value, json};

/// `"pdfScale"` (N of 1:N), `"pdfPpi"` and `"pdfBleed"` in command `cmd`'s params; `None` when none
/// is given.
pub fn pdf_page_param(p: &Value, cmd: &str) -> Result<Option<PdfPage>> {
    let given = |k: &str| p.get(k).filter(|v| !v.is_null());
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
    let scale = number("pdfScale", PdfPage::SCALE)?;
    let ppi = number("pdfPpi", PdfPage::PPI)?;
    let bleed = given("pdfBleed").map(|v| v.as_bool().ok_or_else(|| bad(format!("`pdfBleed` must be true or false, got {v}")))).transpose()?;
    if scale.is_none() && ppi.is_none() && bleed.is_none() {
        return Ok(None);
    }
    let d = PdfPage::default();
    Ok(Some(PdfPage { scale: scale.unwrap_or(d.scale), ppi, bleed: bleed.unwrap_or(d.bleed) }))
}

/// Adds `page` to a recorded save step.
pub fn record_pdf_page(page: PdfPage, step: &mut Value) {
    step["pdfScale"] = json!(page.scale);
    if let Some(ppi) = page.ppi {
        step["pdfPpi"] = json!(ppi);
    }
    step["pdfBleed"] = json!(page.bleed);
}

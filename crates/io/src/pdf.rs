//! The PDF writer (ISO 32000-1 basics): one raster page per file.
//!
//! A small, self-contained writer used by two paths: File › Save a Copy / Save As › PDF (#3401)
//! through [`export`], and File › Print through [`print_pdf`] (called by the engine, which adds
//! paper geometry, printer marks and labels around the image). One page holds a
//! Flate-compressed image XObject, optional printer marks as vector operators and optional
//! Helvetica text; an embedded ICC profile rides in an ICCBased colour space. Multi-page PDF,
//! layer-preserving PDF and PDF import stay open (FILE-215-10).
//!
//! Spot channels leave as plates (FILE-215-17): one 8-bit image XObject per channel in a
//! `/Separation` colour space named after the channel, painted over the composite with overprint
//! on, so a RIP or a separating rasteriser (Ghostscript `tiffsep`, `psdcmyk`) keeps each one as
//! its own named plate instead of mixing it into CMYK. The plates carry no mask: a viewer that
//! ignores overprint shows the last plate opaque, Acrobat's Overprint Preview and any separating
//! RIP show the real result, and an explicit image mask makes Illustrator report "An unknown
//! imaging construct was encountered". An artboard page carries its own region of every plate.

use std::io::Write as _;

use photocraft_color::{ColorMode, PixelFormat};
use photocraft_doc::Document;

use crate::{ExportResult, IoError};

pub mod hr_ink; // fork(guides-fields-text)
pub mod hr_output; // fork(guides-fields-text)
mod hr_pages; // fork(smart-objects-io)
pub mod hr_standard; // fork(guides-fields-text)
mod selection;
mod shapes;
mod text;

/// The image placed on a page: 8-bit interleaved samples, 1 (gray), 3 (RGB) or 4 (CMYK,
/// 1 = full ink), with the profile it was authored in if any.
pub struct PrintImage {
    pub width: u32,
    pub height: u32,
    pub channels: usize,
    pub data: Vec<u8>,
    pub icc: Option<Vec<u8>>,
}

/// One spot plate: a named `/Separation` colorant with 8-bit ink density over the whole image
/// box (`width × height` samples, 255 = solid ink), and the CMYK a viewer mixes to show it.
pub struct SpotPlate {
    /// The colorant name, as the channel is named. A RIP names the plate after it.
    pub name: String,
    /// The alternate colour (`/DeviceCMYK`, 1 = full ink) of the tint transform: how a viewer
    /// previews the ink. A RIP prints the plate, not this.
    pub cmyk: [f32; 4],
    /// The ink colour as CIE L*a*b* (D50) and as encoded sRGB, and the solidity (0..1), for the
    /// XMP description a converter reads to rebuild the spot channel (see [`plates_xmp`]).
    pub lab: [f32; 3],
    pub srgb: [f32; 3],
    pub solidity: f32,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Printer marks around the image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Marks {
    pub corner_crop: bool,
    pub center_crop: bool,
    pub registration: bool,
}

/// One page: paper (pt), image box (pt, origin bottom-left), marks, texts and spot plates.
///
/// The image is optional: a Multichannel document is nothing but its plates. The plates are
/// painted over the image box in order, each with overprint on, so painting one never knocks
/// the others (or the image) out.
pub struct PrintPage {
    pub paper: (f64, f64),
    pub image: Option<PrintImage>,
    pub rect: (f64, f64, f64, f64),
    pub marks: Marks,
    pub description: Option<String>,
    pub label: Option<String>,
    /// The page's name in the PDF `/PageLabels` tree (Unicode-capable; not drawn on the page).
    pub page_label: Option<String>,
    pub plates: Vec<SpotPlate>,
    /// fork(guides-fields-text): the page's own dictionary entries (trim, bleed, unit; [`hr_output`]).
    pub hr_entries: String,
    /// fork(guides-fields-text): the page needs PDF 1.6 (a side past 5080 mm).
    pub hr_large: bool,
}

pub(super) fn pdf_string(s: &str) -> String {
    let mut o = String::from("(");
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                o.push('\\');
                o.push(c);
            }
            c if c.is_ascii() && !c.is_ascii_control() => o.push(c),
            _ => o.push('?'),
        }
    }
    o.push(')');
    o
}

/// A PDF text string with UTF-16BE hex (the Unicode-capable form, byte-order mark included).
fn pdf_unicode_string(s: &str) -> String {
    let mut o = String::from("<FEFF");
    for u in s.encode_utf16() {
        o.push_str(&format!("{u:04X}"));
    }
    o.push('>');
    o
}

/// `s` as a PDF name object (ISO 32000-1 §7.3.5): `/` then the UTF-8 bytes, every byte outside
/// the regular printable ASCII range, `#` and the delimiters as `#xx`. An empty name would be
/// the bare `/`, which some readers reject, so it becomes `/Spot`.
fn pdf_name(s: &str) -> String {
    let mut o = String::from("/");
    for b in s.bytes() {
        let regular = (0x21..=0x7e).contains(&b) && !matches!(b, b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%');
        if regular {
            o.push(char::from(b));
        } else {
            o.push_str(&format!("#{b:02X}"));
        }
    }
    if o.len() == 1 {
        o.push_str("Spot");
    }
    o
}

fn deflate(data: &[u8]) -> Vec<u8> {
    // Fast: print PDFs are transient and large. Level 3, not 1: zlib-rs level 1 writes static
    // Huffman blocks only (13-30% bigger on photos); level 3 is the lowest that is never bigger
    // than miniz's level 1 was, at about twice its time.
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(3));
    let _ = e.write_all(data);
    e.finish().unwrap_or_default()
}

/// Vector marks around `(x, y, w, h)`.
fn marks_ops(m: Marks, (x, y, w, h): (f64, f64, f64, f64)) -> String {
    let mut s = String::from("q 0 G 0.3 w\n");
    let (gap, len) = (6.0, 18.0);
    let line = |s: &mut String, x0: f64, y0: f64, x1: f64, y1: f64| s.push_str(&format!("{x0:.2} {y0:.2} m {x1:.2} {y1:.2} l S\n"));
    if m.corner_crop {
        for (cx, cy, dx, dy) in [(x, y, -1.0, -1.0), (x + w, y, 1.0, -1.0), (x, y + h, -1.0, 1.0), (x + w, y + h, 1.0, 1.0)] {
            line(&mut s, cx + dx * gap, cy, cx + dx * (gap + len), cy);
            line(&mut s, cx, cy + dy * gap, cx, cy + dy * (gap + len));
        }
    }
    if m.center_crop {
        let (mx, my) = (x + w / 2.0, y + h / 2.0);
        line(&mut s, mx, y - gap, mx, y - gap - len);
        line(&mut s, mx, y + h + gap, mx, y + h + gap + len);
        line(&mut s, x - gap, my, x - gap - len, my);
        line(&mut s, x + w + gap, my, x + w + gap + len, my);
    }
    if m.registration {
        let r = 5.0;
        let off = gap + len / 2.0;
        for (cx, cy) in [(x + w / 2.0, y - off), (x + w / 2.0, y + h + off), (x - off, y + h / 2.0), (x + w + off, y + h / 2.0)] {
            // Circle (four Béziers) plus crosshair.
            let k = 0.5523 * r;
            s.push_str(&format!(
                "{:.2} {cy:.2} m {:.2} {:.2} {:.2} {:.2} {cx:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {cy:.2} c {:.2} {:.2} {:.2} {:.2} {cx:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {cy:.2} c S\n",
                cx + r, cx + r, cy + k, cx + k, cy + r, cy + r, cx - k, cy + r, cx - r, cy + k, cx - r, cx - r, cy - k, cx - k, cy - r, cy - r, cx + k, cy - r, cx + r, cy - k, cx + r
            ));
            line(&mut s, cx - r * 1.6, cy, cx + r * 1.6, cy);
            line(&mut s, cx, cy - r * 1.6, cx, cy + r * 1.6);
        }
    }
    s.push_str("Q\n");
    s
}

/// An image XObject dictionary and its Flate-compressed samples, as one object body.
fn image_object(width: u32, height: u32, colour_space: &str, data: &[u8]) -> Vec<u8> {
    let z = deflate(data);
    let mut body = format!(
        "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace {colour_space} /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
        z.len()
    )
    .into_bytes();
    body.extend_from_slice(&z);
    body.extend_from_slice(b"\nendstream");
    body
}

/// A one-page PDF.
pub fn print_pdf(page: &PrintPage) -> Vec<u8> {
    print_pdf_pages(std::slice::from_ref(page), &[String::new()], &selection::SelectionFont::default(), (&[], None), (None, &hr_standard::Press::default()), &photocraft_raster::Interrupt::NONE)
        .unwrap_or_default()
}

/// A PDF with one page per entry; `vectors[i]` (when present) is drawn over page `i`, after its
/// image and before its plates and marks (the top layers kept as paths and selectable text), and
/// the selection font their text refers to is `/FSelect`. `xmp` is the packet of the catalog's
/// `/Metadata` stream, if any.
///
/// Objects: 1 catalog, 2 pages, then per page its page, contents, image and one XObject per
/// plate; then the shared font, ICC profile, overprint ExtGState and XMP metadata stream, each
/// only when present, the selection font's three objects, and last the page-label tree.
fn print_pdf_pages(
    pages: &[PrintPage],
    vectors: &[String],
    selection_font: &selection::SelectionFont,
    // fork(smart-objects-io): what artboard pages' operators refer to, and the document's profile
    // with its channel count for pages without a picture.
    (extras, page_icc): (&[hr_pages::Extras], Option<(&Vec<u8>, usize)>),
    // fork(guides-fields-text): the kind of file, with the packet.
    (xmp, press): (Option<&str>, &hr_standard::Press<'_>),
    ctl: &photocraft_raster::Interrupt,
) -> std::result::Result<Vec<u8>, IoError> {
    if ctl.check().is_err() {
        return Err(IoError::Cancelled);
    }
    if pages.is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    // fork(guides-fields-text): the page's unit came with PDF 1.6.
    if pages.iter().any(|p| p.hr_large)
        && let Some(minor) = out.get_mut(7)
    {
        *minor = b'6';
    }
    if let (Some(s), Some(minor)) = (&press.standard, out.get_mut(7)) {
        *minor = s.standard.minor();
    }
    let mut offsets: Vec<usize> = Vec::new();
    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let n = pages.len();
    // A label tree is written only for a non-empty name: an all-empty tree would be `/Nums []`,
    // and filtering the first empty name away would start the tree at page index 1, not 0.
    let labels_on = pages.iter().any(|p| p.page_label.as_deref().is_some_and(|label| !label.is_empty()));
    // Object numbers, handed out in the order the objects are written.
    let mut next = 3usize;
    let mut take = |present: bool| {
        let o = present.then_some(next);
        next += usize::from(present);
        o
    };
    struct PageObjects {
        page: usize,
        contents: usize,
        image: Option<usize>,
        plates: Vec<usize>,
        /// fork(smart-objects-io): each patch's picture and transparency.
        patches: Vec<(usize, usize)>,
    }
    // Field initialisers run in this order.
    let page_objects: Vec<PageObjects> = pages
        .iter()
        .enumerate()
        .map(|(i, p)| PageObjects {
            page: take(true).unwrap_or_default(),
            contents: take(true).unwrap_or_default(),
            image: take(p.image.is_some()),
            plates: p.plates.iter().filter_map(|_| take(true)).collect(),
            patches: extras.get(i).map_or(&[][..], |e| &e.patches).iter().filter_map(|_| Some((take(true)?, take(true)?))).collect(),
        })
        .collect();
    let font_obj = take(true).unwrap_or_default();
    // The profile is the document's, shared by every page's image.
    let icc = pages.iter().find_map(|p| p.image.as_ref().and_then(|i| i.icc.as_ref().map(|icc| (icc, i.channels)))).or(page_icc);
    let icc_obj = take(icc.is_some());
    let gs_obj = take(pages.iter().any(|p| !p.plates.is_empty()));
    let xmp_obj = take(xmp.is_some());
    let selection_base = next;
    let selection_objects = selection_font.objects(selection_base);
    let labels_obj = labels_on.then_some(selection_base + selection_objects.len());
    // fork(guides-fields-text): PDF/X's own objects come last.
    let standard_base = selection_base + selection_objects.len() + usize::from(labels_on);
    let standard = press.standard.as_ref().map(|s| s.parts(standard_base));
    let intents = standard.as_ref().map(|s| s.catalog.as_str()).unwrap_or_default();

    let metadata = xmp_obj.map(|o| format!(" /Metadata {o} 0 R")).unwrap_or_default();
    let page_labels = labels_obj.map(|o| format!(" /PageLabels {o} 0 R")).unwrap_or_default();
    obj(&mut out, format!("<< /Type /Catalog /Pages 2 0 R{metadata}{page_labels}{intents} >>").as_bytes());
    let kids = page_objects.iter().map(|p| format!("{} 0 R", p.page)).collect::<Vec<_>>().join(" ");
    obj(&mut out, format!("<< /Type /Pages /Kids [{kids}] /Count {n} >>").as_bytes());
    for (i, (page, objects)) in pages.iter().zip(&page_objects).enumerate() {
        let (pw, ph) = page.paper;
        let (x, y, w, h) = page.rect;
        let mut xobjects = String::new();
        if let Some(o) = objects.image {
            xobjects.push_str(&format!("/Im0 {o} 0 R "));
        }
        for (k, o) in objects.plates.iter().enumerate() {
            xobjects.push_str(&format!("/Sp{k} {o} 0 R "));
        }
        // fork(smart-objects-io): the artboard page's patches, opacities and gradients; colours set
        // by operators are in the document's profile, as the pictures are.
        let extra = extras.get(i);
        for (k, (o, _)) in objects.patches.iter().enumerate() {
            xobjects.push_str(&format!("/Pa{k} {o} 0 R "));
        }
        let states = extra.map(hr_pages::Extras::states).unwrap_or_default();
        let overprint = gs_obj.filter(|_| !page.plates.is_empty()).map(|o| format!("/GS0 {o} 0 R ")).unwrap_or_default();
        let mut ext_gstate = if states.is_empty() && overprint.is_empty() { String::new() } else { format!("/ExtGState << {overprint}{states}>> ") };
        ext_gstate.push_str(&extra.map(hr_pages::Extras::shadings).unwrap_or_default());
        if let (Some(o), Some((_, channels)), Some(_)) = (icc_obj, icc, extra) {
            let default = match channels {
                1 => "DefaultGray",
                4 => "DefaultCMYK",
                _ => "DefaultRGB",
            };
            ext_gstate.push_str(&format!("/ColorSpace << /{default} [/ICCBased {o} 0 R] >> "));
        }
        // fork(guides-fields-text): PDF/X takes no font that isn't in the file, and see-through things
        // are mixed in the press's inks.
        let f1 = if standard.is_some() { String::new() } else { format!("/F1 {font_obj} 0 R ") };
        let group = if standard.is_some() && extra.is_some_and(hr_pages::Extras::transparent) { " /Group << /S /Transparency /CS /DeviceCMYK >>" } else { "" };
        obj(
            &mut out,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}]{}{group} /Resources << /XObject << {xobjects}>> {ext_gstate}/Font << {f1}/FSelect {selection_base} 0 R >> >> /Contents {} 0 R >>",
                page.hr_entries, objects.contents
            )
            .as_bytes(),
        );
        // An explicit white page, so every viewer (and rasteriser) shows paper, not transparency.
        let mut content = format!("q 1 g 0 0 {pw:.2} {ph:.2} re f Q\n");
        if objects.image.is_some() {
            content.push_str(&format!("q {w:.3} 0 0 {h:.3} {x:.3} {y:.3} cm /Im0 Do Q\n"));
        }
        if let Some(v) = vectors.get(i) {
            content.push_str(v);
        }
        // Each plate overprints what is already on the page: with `/OP true` a Separation paints
        // its own colorant only, leaving the others (and the composite) as they are.
        for k in 0..page.plates.len() {
            content.push_str(&format!("q /GS0 gs {w:.3} 0 0 {h:.3} {x:.3} {y:.3} cm /Sp{k} Do Q\n"));
        }
        content.push_str(&marks_ops(page.marks, page.rect));
        let any_marks = page.marks.corner_crop || page.marks.center_crop || page.marks.registration;
        let pad = if any_marks { 30.0 } else { 6.0 };
        if let Some(l) = page.label.as_deref().filter(|l| !l.is_empty()) {
            content.push_str(&format!("BT /F1 8 Tf 0 g {:.2} {:.2} Td {} Tj ET\n", x, y + h + pad, pdf_string(l)));
        }
        if let Some(d) = page.description.as_deref().filter(|d| !d.is_empty()) {
            content.push_str(&format!("BT /F1 8 Tf 0 g {:.2} {:.2} Td {} Tj ET\n", x, y - pad - 8.0, pdf_string(d)));
        }
        let c = deflate(content.as_bytes());
        let mut body = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", c.len()).into_bytes();
        body.extend_from_slice(&c);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &body);
        if let Some(img) = &page.image {
            let device = match img.channels {
                1 => "/DeviceGray",
                4 => "/DeviceCMYK",
                _ => "/DeviceRGB",
            };
            let cs = match icc_obj {
                Some(o) if img.icc.is_some() => format!("[/ICCBased {o} 0 R]"),
                _ => device.to_string(),
            };
            obj(&mut out, &hr_ink::picture_object((img.width, img.height), &cs, (&img.data, img.channels), press.quality, None));
        }
        for p in &page.plates {
            // A tint transform from the colorant's density to its alternate: 0 → paper, 1 → `cmyk`
            // (an exponential interpolation function with N = 1 is linear).
            let cmyk = p.cmyk.map(|v| format!("{:.4}", v.clamp(0.0, 1.0))).join(" ");
            let cs = format!("[/Separation {} /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [{cmyk}] /N 1 >>]", pdf_name(&p.name));
            // No mask on the plate: where it has no ink it paints "0" of its own colorant, which a
            // separating RIP reads as no ink and overprint keeps the other plates under. (A stencil
            // or colour-key mask would let plain viewers show every plate, but Illustrator reports
            // an explicit image mask as an unknown imaging construct, and Quartz draws nothing for a
            // colour-key-masked Separation image.)
            obj(&mut out, &image_object(p.width, p.height, &cs, &p.data));
        }
        for (p, (_, mask)) in extras.get(i).map_or(&[][..], |e| &e.patches).iter().zip(&objects.patches) {
            let device = match p.channels {
                1 => "/DeviceGray",
                4 => "/DeviceCMYK",
                _ => "/DeviceRGB",
            };
            let cs = icc_obj.map_or(device.to_string(), |o| format!("[/ICCBased {o} 0 R]"));
            obj(&mut out, &hr_pages::patch_object(p, &cs, *mask, press.quality));
            obj(&mut out, &hr_pages::mask_object(p));
        }
    }
    obj(&mut out, if standard.is_some() { b"null" } else { b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>" });
    if let Some((icc, channels)) = icc {
        let device = match channels {
            1 => "/DeviceGray",
            4 => "/DeviceCMYK",
            _ => "/DeviceRGB",
        };
        let z = deflate(icc);
        let mut body = format!("<< /N {channels} /Alternate {device} /Filter /FlateDecode /Length {} >>\nstream\n", z.len()).into_bytes();
        body.extend_from_slice(&z);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &body);
    }
    if gs_obj.is_some() {
        obj(&mut out, b"<< /Type /ExtGState /OP true /op true /OPM 1 >>");
    }
    if let Some(xmp) = xmp {
        // Unfiltered, as the XMP specification asks of a packet in a PDF, so a reader can find it
        // by scanning for the packet header.
        let mut body = format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n", xmp.len()).into_bytes();
        body.extend_from_slice(xmp.as_bytes());
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &body);
    }
    for body in &selection_objects {
        obj(&mut out, body);
    }
    if labels_obj.is_some() {
        // Every page gets an entry: a number-tree range runs until the next key, so omitting an
        // empty name would make that page inherit the previous page's label. An empty
        // dictionary gives the page the default (decimal) label instead.
        let nums = pages
            .iter()
            .enumerate()
            .map(|(i, p)| match p.page_label.as_deref().filter(|label| !label.is_empty()) {
                Some(label) => format!("{i} << /P {} >>", pdf_unicode_string(label)),
                None => format!("{i} << >>"),
            })
            .collect::<Vec<_>>()
            .join(" ");
        obj(&mut out, format!("<< /Nums [{nums}] >>").as_bytes());
    }
    for body in standard.iter().flat_map(|s| &s.objects) {
        obj(&mut out, body);
    }
    let more = standard.as_ref().map(|s| s.trailer.as_str()).unwrap_or_default();
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R{more} >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes());
    Ok(out)
}

/// `s` as XML character data.
fn xml_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// The RDF namespace every XMP packet's `rdf:RDF` element is in.
const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";

/// Where a description joins an XMP packet's RDF element, found as XML rather than by its
/// spelling, so the prefix the packet binds to RDF, whitespace in its end tag and markup in
/// comments make no difference: the byte offset of the element's end tag (`closed` false), or of
/// the `/>` of a self-closing element (`closed` true) together with its qualified name, so the
/// caller can expand it. None when the packet does not parse or has no RDF element.
fn rdf_insertion(xmp: &str) -> Option<(usize, Option<&str>)> {
    // roxmltree does not take a byte order mark ahead of the prolog; offsets below are into `xmp`.
    let bom = xmp.strip_prefix('\u{feff}').map_or(0, |_| '\u{feff}'.len_utf8());
    let body = xmp.get(bom..)?;
    let doc = crate::xml::parse(body, roxmltree::ParsingOptions::default()).ok()?;
    let rdf = doc.descendants().find(|n| n.is_element() && n.tag_name().namespace() == Some(RDF_NS) && n.tag_name().name() == "RDF")?;
    let range = rdf.range();
    let text = body.get(range.clone())?;
    if let Some(open) = text.strip_suffix("/>") {
        // `<r:RDF …/>`: the qualified name follows the `<`, up to whitespace or the `/`.
        let name = open.get(1..)?;
        let end = name.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(name.len());
        return Some((bom + range.end - 2, Some(name.get(..end)?)));
    }
    // The end tag is the last thing in the element's own range.
    Some((bom + range.start + text.rfind("</")?, None))
}

/// The XMP namespace of the spot-plate description.
pub const SPOT_PLATES_NS: &str = "http://ns.getartcraft.com/photocraft/spot-plates/1.0/";

/// The XMP packet of a spot-plate PDF: the document's own packet (`doc_xmp`, if any) with one
/// `rdf:Description` added under [`SPOT_PLATES_NS`] that lists the plates in painting order, so a
/// converter can rebuild each spot channel with its real ink colour, which the Separation
/// colour space's CMYK alternate cannot carry:
///
/// ```xml
/// <rdf:Description rdf:about="" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
///                  xmlns:pcsp="http://ns.getartcraft.com/photocraft/spot-plates/1.0/">
///  <pcsp:plates>
///   <rdf:Seq>
///    <rdf:li rdf:parseType="Resource">
///     <pcsp:index>0</pcsp:index>                 <!-- 0-based, the order the plates are painted -->
///     <pcsp:name>Underbase White</pcsp:name>     <!-- the Separation colorant name, as the channel is named -->
///     <pcsp:labL>100.00</pcsp:labL>              <!-- ink colour, CIE L*a*b*, D50 -->
///     <pcsp:labA>0.00</pcsp:labA>
///     <pcsp:labB>0.00</pcsp:labB>
///     <pcsp:srgb>#FFFFFF</pcsp:srgb>             <!-- the same colour as encoded sRGB, for convenience -->
///     <pcsp:solidity>100</pcsp:solidity>         <!-- 0–100, Photoshop's Spot Channel Options › Solidity -->
///    </rdf:li>
///   </rdf:Seq>
///  </pcsp:plates>
/// </rdf:Description>
/// ```
///
/// An alpha-type channel of a Multichannel document lists as black with solidity 0. The plates
/// are the document's, the same on every page of an artboard export.
fn plates_xmp(doc_xmp: Option<&str>, plates: &[SpotPlate]) -> String {
    // The description binds `rdf` itself: the packet it joins may bind another prefix to RDF.
    let mut d = format!("  <rdf:Description rdf:about=\"\" xmlns:rdf=\"{RDF_NS}\" xmlns:pcsp=\"{SPOT_PLATES_NS}\">\n   <pcsp:plates>\n    <rdf:Seq>\n");
    // Two decimals, never "-0.00".
    let two = |v: f32| {
        let v = (v * 100.0).round() / 100.0;
        if v == 0.0 { 0.0 } else { v }
    };
    for (i, p) in plates.iter().enumerate() {
        let hex = p.srgb.map(|v| format!("{:02X}", (v.clamp(0.0, 1.0) * 255.0).round() as u8)).concat();
        d.push_str(&format!(
            "     <rdf:li rdf:parseType=\"Resource\">\n      <pcsp:index>{i}</pcsp:index>\n      <pcsp:name>{}</pcsp:name>\n      <pcsp:labL>{:.2}</pcsp:labL>\n      <pcsp:labA>{:.2}</pcsp:labA>\n      <pcsp:labB>{:.2}</pcsp:labB>\n      <pcsp:srgb>#{hex}</pcsp:srgb>\n      <pcsp:solidity>{}</pcsp:solidity>\n     </rdf:li>\n",
            xml_text(&p.name),
            two(p.lab[0]),
            two(p.lab[1]),
            two(p.lab[2]),
            (p.solidity * 100.0).round() as u32
        ));
    }
    d.push_str("    </rdf:Seq>\n   </pcsp:plates>\n  </rdf:Description>\n");
    // Into the document's packet when it has one, inside its RDF element; else a packet of its
    // own. A packet that does not parse or has no RDF element has nowhere for the description to
    // go and is kept as it is rather than replaced; so is one whose insertion offset falls off a
    // char boundary, which the parser never yields but a document-supplied packet must not panic.
    if let Some(xmp) = doc_xmp {
        let Some((at, self_closing)) = rdf_insertion(xmp) else {
            return xmp.to_owned();
        };
        // A self-closing element's tail skips its `/>`.
        let tail_at = if self_closing.is_some() { at + 2 } else { at };
        let (Some(head), Some(tail)) = (xmp.get(..at), xmp.get(tail_at..)) else {
            return xmp.to_owned();
        };
        let mut out = String::with_capacity(xmp.len() + d.len() + 16);
        out.push_str(head);
        match self_closing {
            // `<r:RDF …/>` becomes `<r:RDF …>` + the description + `</r:RDF>`.
            Some(name) => {
                out.push_str(">\n");
                out.push_str(&d);
                out.push_str(" </");
                out.push_str(name);
                out.push('>');
            }
            None => out.push_str(&d),
        }
        out.push_str(tail);
        return out;
    }
    format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"{RDF_NS}\">\n{d} </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
    )
}

/// The channels of `doc` that leave as plates, in channel order (the first prints first,
/// underneath): every channel of a Multichannel document, the spot channels of any other.
fn plate_channels(doc: &Document) -> impl Iterator<Item = &photocraft_doc::AlphaChannel> {
    let multichannel = doc.mode == ColorMode::Multichannel;
    doc.channels.iter().filter(move |ch| multichannel || ch.spot.is_some())
}

/// The spot plates of `doc` over `sheet` (the canvas, or one artboard), in channel order.
///
/// In a Multichannel document every channel is a plate: its spot channels at the ink density
/// they store (1 = solid), an alpha-type channel as the transparent black ink the composite shows
/// it as (1 − value, as `photocraft_compose::multichannel` prints it). Any other document keeps
/// its alpha channels as masks and exports only its spot channels. The alternate colour is the
/// ink colour separated through the CMYK profile in use (`Color::in_mode`); it only previews the
/// plate, as Photoshop's does. Solidity is a preview attribute too: it is not part of the plate
/// image or its tint transform, and only the XMP description ([`plates_xmp`]) carries it.
fn plates_of(doc: &Document, sheet: &hr_output::Sheet, ctl: &photocraft_raster::Interrupt) -> std::result::Result<Vec<SpotPlate>, IoError> {
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    plate_channels(doc)
        .map(|ch| {
            let (ink, alpha_type) = match ch.spot {
                Some((ink, _)) => (ink, false),
                None => (photocraft_color::Color::BLACK, true),
            };
            let n = ch.surface.channels().max(1);
            let (surface, rect) = sheet.fitted(ch.surface.clone(), ctl)?;
            let mut data: Vec<u8> = Vec::with_capacity(rect.width() as usize * rect.height() as usize);
            hr_output::in_bands(&surface, rect, |values| {
                data.extend(values.chunks(n).map(|px| px.first().copied().unwrap_or(0.0)).map(|v| to8(if alpha_type { 1.0 - v } else { v })));
            });
            let srgb = ink.to_rgb();
            Ok(SpotPlate {
                name: ch.name.clone(),
                cmyk: ink.in_mode(ColorMode::Cmyk).c,
                lab: photocraft_color::convert::srgb_to_lab(srgb),
                srgb,
                solidity: ch.spot.map_or(0.0, |(_, s)| s.clamp(0.0, 1.0)),
                width: rect.width(),
                height: rect.height(),
                data,
            })
        })
        .collect()
}

/// The vector operators for the contiguous visible top prefix of `doc`, top to bottom, with the
/// indices of the layers they replace, and the selection font covering their text (plus, when a
/// lower candidate is rejected during emission, that layer's unused characters).
/// Hidden and blocked layers contribute no characters, so they cannot exhaust the font's codes.
fn collect_vectors(doc: &Document) -> (Vec<(usize, String)>, selection::SelectionFont) {
    enum Candidate<'a> {
        Ops(String),
        Text(text::PreparedText<'a>),
    }
    let mut candidates = Vec::new();
    if doc.icc_profile.is_none() {
        let mut repertoire = std::collections::BTreeSet::new();
        for (index, layer) in doc.layers.iter().enumerate().rev() {
            if !layer.visible {
                continue;
            }
            if layer.blend != photocraft_color::BlendMode::Normal
                || layer.opacity != 1.0
                || layer.fill_opacity != 1.0
                || layer.clipped
                || layer.mask.is_some()
                || layer.vector_mask.is_some()
                || (layer.effects.enabled && !layer.effects.items.is_empty())
                || layer.excluded_channels != 0
                || layer.blend_if != Default::default()
                || layer.advanced != Default::default()
                || layer.video.is_some()
            {
                break;
            }
            let candidate = match &layer.content {
                photocraft_doc::LayerContent::Shape(shape) => match shapes::shape_path(shape, doc.mode) {
                    Some(ops) => Candidate::Ops(ops),
                    None => break,
                },
                photocraft_doc::LayerContent::Text(text_layer) => {
                    let Some(prepared) = text::prepare(text_layer, doc.mode, doc.resolution_dpi) else { break };
                    for ch in text_layer.text.chars() {
                        repertoire.insert(ch);
                        if repertoire.len() > 255 {
                            break;
                        }
                    }
                    if repertoire.len() > 255 {
                        break;
                    }
                    Candidate::Text(prepared)
                }
                _ => break,
            };
            candidates.push((index, candidate));
        }
    }
    let selection_font = selection::SelectionFont::new(candidates.iter().filter_map(|(_, candidate)| match candidate {
        Candidate::Text(prepared) => Some(prepared.text()),
        Candidate::Ops(_) => None,
    }));
    let mut layers = Vec::with_capacity(candidates.len());
    for (index, candidate) in candidates {
        let ops = match candidate {
            Candidate::Ops(ops) => ops,
            Candidate::Text(prepared) => match text::ops(&prepared, doc.mode, &selection_font) {
                Some(ops) => ops,
                // Keep the successful upper vectors; this layer and everything below stay raster.
                None => break,
            },
        };
        layers.push((index, ops));
    }
    (layers, selection_font)
}

/// Pixels in `rect`, saturating on overflow.
fn rect_pixels(rect: photocraft_geom::Rect) -> u64 {
    u64::from(rect.width()).saturating_mul(u64::from(rect.height()))
}

/// File › Save As / Save a Copy › PDF (#3401): the flattened document at its print size
/// (pixels ÷ resolution × 72 pt). One page per artboard when the document has artboards, else one
/// page for the whole document. Layers and transparency are dropped — the warning says so — and
/// the embedded profile travels with the images.
///
/// On a whole-document page the topmost simple shape and text layers stay vectors over the
/// flattened rest, with selectable text ([`collect_vectors`]); artboard pages are drawn by
/// [`hr_pages`] (fork).
///
/// With `spot_plates`, the document's spot channels follow each page's image and vectors as
/// overprinting `/Separation` plates (FILE-215-17), an artboard page carrying its own region of
/// each, and a Multichannel document, which is nothing but its channels, is written as plates
/// alone. Without it a Multichannel document has nothing to write and is refused.
pub fn export(doc: &Document, spot_plates: bool, ctl: &photocraft_raster::Interrupt) -> std::result::Result<ExportResult, IoError> {
    export_with(doc, spot_plates, doc.metadata.xmp.as_deref(), hr_output::PdfPage::default(), ctl)
}

/// [`export`] with the XMP packet to embed (`doc_xmp`: the document's, or `None` when the save
/// embeds no metadata). With spot plates the packet gains their description ([`plates_xmp`]);
/// without plates it is written as it is, and nothing when there is none.
pub fn export_with(
    doc: &Document,
    spot_plates: bool,
    doc_xmp: Option<&str>,
    page: hr_output::PdfPage, // fork(guides-fields-text)
    ctl: &photocraft_raster::Interrupt,
) -> std::result::Result<ExportResult, IoError> {
    // fork(guides-fields-text): a page that isn't simply the canvas is laid out as an artboard.
    hr_standard::check(&page)?;
    if (page != hr_output::PdfPage::default() || hr_output::canvas(doc).is_ok_and(|s| s.large()))
        && let Some(boarded) = hr_output::boarded(doc)
    {
        return export_with(&boarded, spot_plates, doc_xmp, page, ctl);
    }
    ctl.check().map_err(|_| IoError::Cancelled)?;
    let (w, h) = (usize::try_from(doc.size.width).unwrap_or(0), usize::try_from(doc.size.height).unwrap_or(0));
    if w == 0 || h == 0 {
        return Err(IoError::Unsupported("PDF needs a document with non-zero width and height; nothing was written".into()));
    }
    // The composite's channels per pixel; None for a Multichannel document, which has no composite.
    let device = match doc.mode {
        ColorMode::Rgb => Some(3),
        ColorMode::Grayscale => Some(1),
        ColorMode::Cmyk => Some(4),
        ColorMode::Multichannel if spot_plates && !doc.channels.is_empty() => None,
        ColorMode::Multichannel => {
            return Err(IoError::Unsupported(
                "a Multichannel PDF is its channels as spot plates; with no channels, or spot plates left out, there is nothing to write".into(),
            ));
        }
        m => {
            return Err(IoError::Unsupported(format!(
                "PDF saves RGB, Grayscale, CMYK and Multichannel documents; {m:?} needs converting to RGB first (Image > Mode)"
            )));
        }
    };
    let fmt = doc.pixel_format();
    let n = fmt.channels().max(1);
    let paper = if doc.mode == ColorMode::Cmyk { 0.0 } else { 1.0 };
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    // fork(guides-fields-text): the file's own colours.
    let ink = hr_ink::Ink::new(doc, &page)?;
    let flat = page.standard == Some(hr_standard::Standard::X1a);
    let icc = ink.icc.clone();
    let plate_count = if spot_plates { plate_channels(doc).count() } else { 0 };
    // Straight alpha, composited here over paper: white in RGB/Gray (1 = full light), zero ink
    // in CMYK (0 = paper).
    let image_of = |surface: &photocraft_raster::Surface, rect: photocraft_geom::Rect, device: usize| {
        let mut data = Vec::with_capacity((rect.width() as usize * rect.height() as usize).saturating_mul(device));
        hr_output::in_bands(surface, rect, |values| {
            for px in values.chunks(n) {
                let a = px.last().copied().unwrap_or(1.0).clamp(0.0, 1.0);
                for v in px.iter().take(device) {
                    data.push(to8(v * a + paper * (1.0 - a)));
                }
            }
        });
        PrintImage { width: rect.width(), height: rect.height(), channels: ink.channels(device), data: ink.bytes(data, device), icc: icc.clone() }
    };
    let page_of = |image: Option<PrintImage>, sheet: &hr_output::Sheet, page_label: Option<String>| -> std::result::Result<PrintPage, IoError> {
        let plates = if spot_plates { plates_of(doc, sheet, ctl)? } else { Vec::new() };
        Ok(PrintPage {
            paper: sheet.paper(),
            image,
            rect: sheet.rect(),
            marks: Marks::default(),
            description: None,
            label: None,
            page_label,
            plates,
            hr_entries: sheet.entries.clone(),
            hr_large: sheet.large(),
        })
    };
    let mut warnings = Vec::new();
    let artboards = doc.artboards();
    if device.is_some() && artboards.is_empty() {
        warnings.push("PDF was saved flattened: layers, masks-as-editable and transparency are not preserved (#3401)".into());
    }
    let mut extras = Vec::new(); // fork(smart-objects-io): artboard pages' own objects
    let (pages, vectors, selection_font) = if !artboards.is_empty() {
        // Every page's encoded pixels are kept until the PDF is assembled; bound that peak.
        // fork(guides-fields-text): 6 GB, for prints of many metres; memory is checked before a save.
        const MAX_PDF_EXPORT_BYTES: u64 = if cfg!(target_pointer_width = "64") { 6 << 30 } else { 1 << 30 };
        let whole = (page.boards == hr_output::Boards::Whole).then(|| hr_output::whole(doc, &page)).transpose()?;
        let sheets = artboards
            .iter()
            .filter(|(_, _, a)| a.rect.width() > 0 && a.rect.height() > 0)
            .map(|(id, name, a)| Ok((*id, match &whole {
                Some(w) => w.part(a.rect),
                None => hr_output::sheet(doc, *id, name, a.rect, &page)?,
            })))
            .collect::<std::result::Result<std::collections::HashMap<_, _>, IoError>>()?;
        let page_pixels: u64 = sheets.values().fold(0u64, |px, s| px.saturating_add(u64::from(s.out.0).saturating_mul(u64::from(s.out.1))));
        // A page keeps `device` bytes a pixel for its composite and one a pixel for each plate.
        let retained = page_pixels.saturating_mul((ink.channels(device.unwrap_or(0)) + plate_count) as u64);
        // One page renders at a time: its composite in the document's own sample format, read back
        // a few rows at a time. The whole-document canvas is never held.
        let largest = sheets.values().map(|s| rect_pixels(s.image)).max().unwrap_or(0);
        let temporary = largest.saturating_mul(n as u64).saturating_mul(fmt.sample.bytes() as u64);
        let estimate = retained.saturating_add(temporary);
        if estimate > MAX_PDF_EXPORT_BYTES {
            return Err(IoError::Unsupported(format!(
                "PDF export would need about {} MB; choose a lower PPI or a smaller scale, or export fewer artboards at a time",
                estimate >> 20
            )));
        }
        // One document shell is reused for every page. Each page renders a document holding only
        // its artboard group (the same isolation as `artboard_document`), so an overlapping board
        // cannot paint on another board's page. Layer pixels are shared with `doc`; this one
        // clone and the per-page group clone hold no new pixel buffers, but they are outside the
        // 1 GiB estimate because they are not retained page data.
        let mut one = doc.clone();
        // fork(smart-objects-io): vectors and text stay sharp on artboard pages ([`hr_pages`]).
        let mut letters = std::collections::BTreeSet::new();
        let mut boards: Vec<_> = artboards
            .iter()
            // A hidden artboard still gets its page, drawn from its own content rather than left
            // blank by the group's visibility.
            .filter_map(|(id, name, a)| Some((hr_pages::parts(doc, doc.layer(*id)?, &mut letters), (*name).to_string(), a.rect, sheets.get(id)?)))
            .collect();
        let font = selection::SelectionFont::new(boards.iter().flat_map(|(p, ..)| p.texts()));
        let mut pages = Vec::with_capacity(boards.len());
        let mut vectors = Vec::with_capacity(boards.len());
        let mut pictures = Vec::new();
        // fork(guides-fields-text): the one page every board is on.
        let (mut spread, mut spread_ops) = (hr_pages::Extras::default(), String::new());
        if flat {
            boards.iter_mut().for_each(|(p, ..)| p.flatten(doc, &ink, &font));
        }
        for (parts, name, rect, sheet) in &boards {
            // fork(guides-fields-text)
            if whole.is_none() {
                warnings.extend(sheet.warnings.iter().cloned());
            }
            let Some(device) = device else {
                if whole.is_some() {
                    continue;
                }
                pages.push(page_of(None, sheet, Some(name.clone()))?);
                vectors.push(String::new());
                continue;
            };
            let mut own = hr_pages::Extras::default();
            let drawn = hr_pages::page(doc, &mut one, parts, (*rect, sheet), (&font, &ink, flat), if whole.is_some() { &mut spread } else { &mut own }, ctl)?;
            pictures.extend(hr_pages::pixelated(parts));
            if whole.is_some() {
                let picture = drawn.under.map(|(s, area)| (image_of(&s, area, device), area));
                spread_ops.push_str(&hr_pages::on_spread(sheet, *rect, picture, &drawn.ops, &mut spread));
                continue;
            }
            pages.push(page_of(drawn.under.map(|(s, area)| image_of(&s, area, device)), sheet, Some(name.clone()))?);
            vectors.push(if drawn.ops.is_empty() { String::new() } else { sheet.placed(&drawn.ops) });
            extras.push(own);
        }
        if let Some(w) = &whole {
            warnings.extend(w.warnings.iter().cloned());
            pages.push(page_of(None, w, None)?);
            vectors.push(if spread_ops.is_empty() { String::new() } else { w.placed(&spread_ops) });
            extras.push(spread);
        }
        if pages.is_empty() {
            return Err(IoError::Unsupported("PDF: the document's artboards have no area".into()));
        }
        if !pictures.is_empty() && device.is_some() {
            warnings.push(format!("in the PDF these layers are pictures, not vectors or text: {}", pictures.join(", ")));
        }
        (pages, vectors, font)
    } else {
        let canvas = photocraft_geom::Rect::new(0, 0, w as i32, h as i32);
        // Simple topmost shapes and text layers can be drawn over the flattened backdrop without
        // changing compositing. Stop at the first unsupported visible layer, since it may depend
        // on the backdrop (adjustments, blend modes, masks, effects, or clipping). A Multichannel
        // document has no composite for them to sit on: it is its plates alone.
        let (vector_layers, selection_font) = if device.is_some() { collect_vectors(doc) } else { (Vec::new(), selection::SelectionFont::default()) };
        let image = device.map(|device| {
            let mut backdrop = doc.clone();
            for (index, _) in &vector_layers {
                if let Some(layer) = backdrop.layers.get_mut(*index) {
                    layer.visible = false;
                }
            }
            let surface = photocraft_compose::flatten_to_surface(&backdrop, PixelFormat::new(fmt.mode, fmt.sample, true), None);
            image_of(&surface, canvas, device)
        });
        // The vector layers, bottom to top, in the document's pixel space (y down), over the
        // image and under the plates.
        let mut vectors = String::new();
        let sheet = hr_output::canvas(doc)?;
        if !vector_layers.is_empty() {
            for (_, ops) in vector_layers.iter().rev() {
                vectors.push_str(ops);
            }
            vectors = sheet.placed(&vectors);
        }
        (vec![page_of(image, &sheet, None)?], vec![vectors], selection_font)
    };
    // The plates are the document's: every page has the same ones, over its own region.
    let plates = pages.first().map(|p| p.plates.as_slice()).unwrap_or_default();
    if !plates.is_empty() {
        let names: Vec<&str> = plates.iter().map(|p| p.name.as_str()).collect();
        warnings.push(format!(
            "{} spot plate{} written as overprinting Separation colorants ({}), 8-bit; their preview colours are the inks separated to CMYK",
            plates.len(),
            if plates.len() == 1 { "" } else { "s" },
            names.join(", ")
        ));
    } else if doc.channels.iter().any(|ch| ch.spot.is_some()) {
        warnings.push("spot channels were not written: spot plates were left out".into());
    }
    // fork(guides-fields-text): PDF/X describes itself.
    let stamp = page.standard.zip(page.profile.as_ref()).map(|(s, p)| hr_standard::Stamp::new(s, p, &doc.name));
    let own_xmp = stamp.as_ref().map(hr_standard::Stamp::xmp);
    let doc_xmp = own_xmp.as_ref().map_or(doc_xmp, |x| x.as_deref());
    let press = hr_standard::Press { quality: page.jpeg, standard: stamp };
    let xmp = if flat {
        None // Newer than the PDF 1.3 of PDF/X-1a.
    } else if plates.is_empty() { doc_xmp.map(str::to_owned) } else { Some(plates_xmp(doc_xmp, plates)) };
    if !doc.metadata.text.is_empty() {
        warnings.push("free-form text metadata is not supported by PDF; it will be dropped".into());
    }
    Ok(ExportResult { bytes: print_pdf_pages(&pages, &vectors, &selection_font, (&extras, icc.as_ref().zip(device.map(|d| ink.channels(d)))), (xmp.as_deref(), &press), ctl)?, warnings })
}

#[cfg(test)]
mod tests;

/// fork(smart-objects-io): one page for the Illustrator export (UPSTREAM.md › Vector export): an optional RGB8
/// picture of the whole page (`(w, h, bytes)`) under `ops`, path operators in document pixels, y
/// down.
pub(crate) fn hr_vector_page(
    doc: &Document,
    image: Option<(u32, u32, Vec<u8>)>,
    ops: &str,
    ctl: &photocraft_raster::Interrupt,
) -> std::result::Result<Vec<u8>, IoError> {
    let dpi = f64::from(doc.resolution_dpi.max(1.0));
    let scale = 72.0 / dpi;
    let (pw, ph) = (f64::from(doc.size.width) * scale, f64::from(doc.size.height) * scale);
    let image = image.map(|(width, height, data)| PrintImage { width, height, channels: 3, data, icc: None });
    let page = PrintPage {
        paper: (pw, ph),
        image,
        rect: (0.0, 0.0, pw, ph),
        marks: Marks::default(),
        description: None,
        label: None,
        page_label: None,
        plates: Vec::new(),
        hr_entries: String::new(),
        hr_large: false,
    };
    let vectors = format!("q {scale} 0 0 -{scale} 0 {ph} cm\n{ops}Q\n");
    print_pdf_pages(&[page], &[vectors], &selection::SelectionFont::default(), (&[], None), (None, &hr_standard::Press::default()), ctl)
}

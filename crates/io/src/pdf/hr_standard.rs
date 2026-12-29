//! fork(guides-fields-text): PDF/X, the files a print shop asks for (UPSTREAM.md › PDF Options).
//!
//! A file is only marked PDF/X when it is one: [`check`] refuses what can't be, before anything is
//! drawn. PDF/X-1a (ISO 15930-1:2001) is inks only, with nothing see-through; PDF/X-4
//! (ISO 15930-7:2010) keeps transparency. Both name the press they are made for with its ICC
//! profile, have a trim line on every page, and carry no RGB, so what is sent is what is printed.

use photocraft_cms::{Builtin, ColorSpace, Profile, ProfileClass};

use super::hr_ink::PdfProfile;
use super::hr_output::PdfPage;
use super::{RDF_NS, deflate, pdf_unicode_string, xml_text};
use crate::IoError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    X1a,
    X4,
}

impl Standard {
    pub fn id(self) -> &'static str {
        match self {
            Standard::X1a => "x1a",
            Standard::X4 => "x4",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Standard::X1a, Standard::X4].into_iter().find(|v| v.id() == s)
    }

    /// The minor version of the file.
    pub(super) fn minor(self) -> u8 {
        match self {
            Standard::X1a => b'3',
            Standard::X4 => b'6',
        }
    }
}

/// Whether `profile` describes a real press, as PDF/X needs: a CMYK output profile, and not one of
/// the app's own, which only resemble a press.
pub fn is_press(profile: &Profile) -> bool {
    profile.class == ProfileClass::Output && profile.color_space == ColorSpace::Cmyk && !Builtin::ALL.iter().any(|b| b.profile().same_bytes(profile))
}

/// Whether `page` can be written as what it says it is.
pub fn check(page: &PdfPage) -> Result<(), IoError> {
    let Some(standard) = page.standard else { return Ok(()) };
    let bad = |why: &str| Err(IoError::Unsupported(format!("PDF/X {why}")));
    let Some(profile) = page.profile.as_ref().and_then(|p| Profile::parse(&p.icc).ok()) else {
        return bad("needs the print shop's color profile");
    };
    if !is_press(&profile) {
        return bad("needs a CMYK profile made for a printing press");
    }
    if standard == Standard::X1a && profile.version.0 > 2 {
        return Err(IoError::Unsupported("PDF/X-1a needs a version 2 color profile; choose PDF/X-4 for this one".into()));
    }
    Ok(())
}

/// What the file as a whole says about itself.
#[derive(Default)]
pub(super) struct Press<'a> {
    /// JPEG quality of the pictures (0–12); lossless without.
    pub quality: Option<u8>,
    pub standard: Option<Stamp<'a>>,
}

/// A PDF/X file's name for itself: the same in every place that repeats it.
pub(super) struct Stamp<'a> {
    pub standard: Standard,
    profile: &'a PdfProfile,
    title: String,
    at: chrono::DateTime<chrono::Utc>,
    id: String,
}

/// The objects and entries PDF/X adds.
pub(super) struct Parts {
    pub objects: Vec<Vec<u8>>,
    /// Entries of the catalog, and of the trailer.
    pub catalog: String,
    pub trailer: String,
}

fn now() -> chrono::DateTime<chrono::Utc> {
    let since = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default();
    chrono::DateTime::from_timestamp(i64::try_from(since.as_secs()).unwrap_or(0), 0).unwrap_or_default()
}

impl<'a> Stamp<'a> {
    pub fn new(standard: Standard, profile: &'a PdfProfile, title: &str) -> Self {
        let title: String = title.chars().filter(|c| !c.is_control()).collect();
        let title = if title.trim().is_empty() { "Untitled".into() } else { title };
        let id = blake3::hash(format!("{title}\n{:?}", web_time::SystemTime::now()).as_bytes()).to_hex().chars().take(32).collect();
        Self { standard, profile, title, at: now(), id }
    }

    /// The objects, numbered from `first`.
    pub fn parts(&self, first: usize) -> Parts {
        let Self { standard, profile, title, at, id } = self;
        let name = if profile.name.is_empty() { "CMYK" } else { &profile.name };
        let z = deflate(&profile.icc);
        let mut icc = format!("<< /N 4 /Alternate /DeviceCMYK /Filter /FlateDecode /Length {} >>\nstream\n", z.len()).into_bytes();
        icc.extend_from_slice(&z);
        icc.extend_from_slice(b"\nendstream");
        let date = at.format("(D:%Y%m%d%H%M%S+00'00')");
        let version = match standard {
            Standard::X1a => " /GTS_PDFXVersion (PDF/X-1:2001) /GTS_PDFXConformance (PDF/X-1a:2001)",
            Standard::X4 => "",
        };
        let info = format!(
            "<< /Title {} /Creator (Imagine) /Producer (Imagine) /CreationDate {date} /ModDate {date} /Trapped /False{version} >>",
            pdf_unicode_string(title)
        );
        // "Custom": the press is described by the profile inside, not by a name in ICC's list.
        let intent = format!(
            "<< /Type /OutputIntent /S /GTS_PDFX /OutputConditionIdentifier (Custom) /OutputCondition {0} /Info {0} /DestOutputProfile {first} 0 R >>",
            pdf_unicode_string(name)
        );
        Parts {
            objects: vec![icc, info.into_bytes()],
            catalog: format!(" /OutputIntents [{intent}]"),
            trailer: format!(" /Info {} 0 R /ID [<{id}> <{id}>]", first + 1),
        }
    }

    /// The packet of a PDF/X-4 file. PDF/X-1a is older than packets.
    pub fn xmp(&self) -> Option<String> {
        if self.standard == Standard::X1a {
            return None;
        }
        let when = self.at.format("%Y-%m-%dT%H:%M:%SZ");
        let uuid: String = self.id.char_indices().flat_map(|(i, c)| [8, 12, 16, 20].contains(&i).then_some('-').into_iter().chain([c])).collect();
        Some(format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n <rdf:RDF xmlns:rdf=\"{RDF_NS}\">\n  <rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:xmpMM=\"http://ns.adobe.com/xap/1.0/mm/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" xmlns:pdfxid=\"http://www.npes.org/pdfx/ns/id/\">\n   <pdfxid:GTS_PDFXVersion>PDF/X-4</pdfxid:GTS_PDFXVersion>\n   <dc:format>application/pdf</dc:format>\n   <dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n   <xmp:CreatorTool>Imagine</xmp:CreatorTool>\n   <xmp:CreateDate>{when}</xmp:CreateDate>\n   <xmp:ModifyDate>{when}</xmp:ModifyDate>\n   <xmp:MetadataDate>{when}</xmp:MetadataDate>\n   <xmpMM:DocumentID>uuid:{uuid}</xmpMM:DocumentID>\n   <xmpMM:VersionID>1</xmpMM:VersionID>\n   <xmpMM:RenditionClass>default</xmpMM:RenditionClass>\n   <pdf:Producer>Imagine</pdf:Producer>\n   <pdf:Trapped>False</pdf:Trapped>\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>",
            xml_text(&self.title)
        ))
    }
}

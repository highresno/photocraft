//! fork(guides-fields-text): the colours a PDF is written in (UPSTREAM.md › PDF Options). The page is
//! drawn in the document's colours and converted as it is written, pictures and drawing operators
//! alike, so the document itself never changes.

use std::fmt::Write as _;
use std::sync::Arc;

use photocraft_cms::{ColorSpace, Intent, Profile, Transform, TransformOptions};
use photocraft_codecs::{ChannelLayout, EncodeOptions, Format, Image, SampleType};
use photocraft_color::{Color, ColorMode};
use photocraft_doc::Document;

use super::deflate;
use super::hr_output::PdfPage;
use crate::IoError;

/// A profile picked for a PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfProfile {
    /// How it was named (an id or a file's path), for recorded steps.
    pub spec: String,
    /// Its own description.
    pub name: String,
    pub icc: Arc<Vec<u8>>,
}

impl PdfProfile {
    pub fn new(spec: &str, profile: &Profile) -> Self {
        Self { spec: spec.into(), name: profile.description.trim().into(), icc: profile.to_bytes() }
    }
}

/// Steps a converted gradient is cut into between two stops: the mix of two inks is not the ink of
/// the mix.
const GRADIENT_STEPS: usize = 16;

/// From the document's colours to the file's.
pub(super) struct Ink {
    mode: ColorMode,
    to: Option<(Arc<Transform>, usize)>,
    /// The profile the file's colours are tagged with; device colours without one.
    pub icc: Option<Vec<u8>>,
}

fn channels(mode: ColorMode) -> Option<usize> {
    match mode {
        ColorMode::Rgb => Some(3),
        ColorMode::Grayscale => Some(1),
        ColorMode::Cmyk => Some(4),
        _ => None,
    }
}

impl Ink {
    /// The document's own colours.
    pub fn same(mode: ColorMode) -> Self {
        Self { mode, to: None, icc: None }
    }

    /// What `page` asks for.
    pub fn new(doc: &Document, page: &PdfPage) -> Result<Self, IoError> {
        let own = doc.icc_profile.as_ref().map(|p| p.to_vec());
        let Some(profile) = &page.profile else { return Ok(Self { mode: doc.mode, to: None, icc: own }) };
        let bad = |e: &dyn std::fmt::Display| IoError::Unsupported(format!("PDF: the color profile \"{}\" can't be used: {e}", profile.name));
        let dst = Profile::parse(&profile.icc).map_err(|e| bad(&e))?;
        let outputs = match dst.color_space {
            ColorSpace::Rgb => 3,
            ColorSpace::Cmyk => 4,
            _ => return Err(bad(&"it is not an RGB or CMYK profile")),
        };
        if !dst.can_be_destination() {
            return Err(bad(&"colors can't be converted to it"));
        }
        // A file for print names its colours in the output intent, once for the whole file.
        let tag = |icc: Option<Vec<u8>>| if page.standard.is_some() { None } else { icc };
        let source = match doc.mode {
            ColorMode::Rgb => ColorSpace::Rgb,
            ColorMode::Cmyk => ColorSpace::Cmyk,
            // Gray is one ink, black, in print as on screen; plates are inks already.
            _ => return Ok(Self { mode: doc.mode, to: None, icc: tag(own) }),
        };
        let src = doc.icc_profile.as_ref().and_then(|b| Profile::parse(b).ok()).filter(|p| p.color_space == source);
        // Inks nobody described are the press's own: kept as they are, like the same profile's.
        let kept = source == dst.color_space && src.as_ref().map_or(source == ColorSpace::Cmyk, |s| s.to_bytes() == dst.to_bytes());
        let icc = tag(Some(profile.icc.to_vec()));
        if kept {
            return Ok(Self { mode: doc.mode, to: None, icc });
        }
        let builtin = if source == ColorSpace::Cmyk { photocraft_cms::Builtin::CoatedCmyk } else { photocraft_cms::Builtin::Srgb };
        let src = src.unwrap_or_else(|| builtin.profile().clone());
        let options = TransformOptions { intent: Intent::RelativeColorimetric, bpc: true, ..Default::default() };
        let t = photocraft_cms::transform::cached(&src, &dst, options).map_err(|e| bad(&e))?;
        Ok(Self { mode: doc.mode, to: Some((t, outputs)), icc })
    }

    /// Channels of a picture in the file, for one of `n` channels in the document.
    pub fn channels(&self, n: usize) -> usize {
        self.to.as_ref().map_or(n, |(_, out)| *out)
    }

    /// 8-bit samples of `n` channels in the file's colours.
    pub fn bytes(&self, data: Vec<u8>, n: usize) -> Vec<u8> {
        let Some((t, out)) = self.to.as_ref().filter(|(t, _)| t.inputs() == n && n > 0) else { return data };
        let mut dst = vec![0; (data.len() / n).saturating_mul(*out)];
        t.convert_u8(&data, n, &mut dst, *out, false);
        dst
    }

    /// The values of `c` in the file.
    fn values(&self, c: &Color) -> Option<Vec<f32>> {
        let c = c.in_mode(self.mode);
        let own: Vec<f32> = c.c.iter().take(channels(self.mode)?).map(|v| v.is_finite().then(|| v.clamp(0.0, 1.0))).collect::<Option<_>>()?;
        let Some((t, n)) = self.to.as_ref().filter(|(t, _)| t.inputs() == own.len()) else { return Some(own) };
        let mut out = vec![0.0; *n];
        t.eval(&own, &mut out);
        // Four decimals are finer than any press; a hair of ink is none.
        Some(out.iter().map(|v| (v.clamp(0.0, 1.0) * 1e4).round() / 1e4).collect())
    }

    /// `c`, followed by the operator that sets it (fill, or stroke).
    pub fn color_ops(&self, c: &Color, stroke: bool) -> Option<String> {
        let values = self.values(c)?;
        let mut out = String::new();
        for v in &values {
            let _ = write!(out, "{v} ");
        }
        out.push_str(match (values.len(), stroke) {
            (3, false) => "rg\n",
            (3, true) => "RG\n",
            (1, false) => "g\n",
            (1, true) => "G\n",
            (_, false) => "k\n",
            (_, true) => "K\n",
        });
        Some(out)
    }

    pub fn mode(&self) -> ColorMode {
        self.mode
    }

    /// Whether colours change on the way to the file.
    pub fn converts(&self) -> bool {
        self.to.is_some()
    }

    /// The colour space and stops of a gradient of the document's RGB `stops`.
    pub fn gradient(&self, stops: Vec<(f32, [f32; 3])>) -> (&'static str, Vec<(f32, String)>) {
        let words = |v: &[f32]| v.iter().map(|v| v.clamp(0.0, 1.0).to_string()).collect::<Vec<_>>().join(" ");
        if self.to.is_none() {
            return ("/DeviceRGB", stops.into_iter().map(|(at, c)| (at, words(&c))).collect());
        }
        let ink = |c: [f32; 3]| words(&self.values(&Color::rgb(c[0], c[1], c[2])).unwrap_or_default());
        let mut out = Vec::new();
        for pair in stops.windows(2) {
            let [(a, ca), (b, cb)] = pair else { continue };
            for i in 0..GRADIENT_STEPS {
                let f = i as f32 / GRADIENT_STEPS as f32;
                let mix: [f32; 3] = std::array::from_fn(|k| ca.get(k).zip(cb.get(k)).map_or(0.0, |(x, y)| x + (y - x) * f));
                out.push((a + (b - a) * f, ink(mix)));
            }
        }
        if let Some((at, c)) = stops.last() {
            out.push((*at, ink(*c)));
        }
        (if self.channels(3) == 4 { "/DeviceCMYK" } else { "/DeviceRGB" }, out)
    }
}

/// Photoshop's 0–12 quality as the encoder's 1–100.
fn encoder_quality(q: u8) -> u8 {
    (f32::from(q.min(12)) / 12.0 * 99.0 + 1.0).round() as u8
}

fn jpeg_of(width: u32, height: u32, channels: usize, data: Vec<u8>, quality: u8) -> Option<Vec<u8>> {
    let layout = match channels {
        1 => ChannelLayout::Gray,
        3 => ChannelLayout::Rgb,
        4 => ChannelLayout::Cmyk,
        _ => return None,
    };
    let image = Image::from_raw(width, height, layout, SampleType::U8, data).ok()?;
    let options = EncodeOptions {
        jpeg_quality: encoder_quality(quality),
        // Full colour detail where quality is asked for, as Export As does.
        jpeg_chroma_subsampling: quality < 8,
        embed_icc: false,
        embed_metadata: false,
        ..Default::default()
    };
    photocraft_codecs::encode(&image, Format::Jpeg, &options).ok()
}

/// A picture object: as JPEG at `quality` (0–12) when given and the picture is not too large for
/// one, else lossless. `mask` is the object of its transparency, `alpha` that transparency.
pub(super) fn picture_object(
    (width, height): (u32, u32),
    colour_space: &str,
    (data, channels): (&[u8], usize),
    quality: Option<u8>,
    transparency: Option<(usize, &[u8])>,
) -> Vec<u8> {
    let samples = || match transparency {
        Some((_, alpha)) => filled(data, alpha, width as usize, channels),
        None => data.to_vec(),
    };
    let jpeg = quality.and_then(|q| jpeg_of(width, height, channels, samples(), q));
    let mask = transparency.map(|(o, _)| format!(" /SMask {o} 0 R")).unwrap_or_default();
    // A CMYK JPEG holds paper as 255.
    let decode = if jpeg.is_some() && channels == 4 { " /Decode [1 0 1 0 1 0 1 0]" } else { "" };
    let (filter, bytes) = jpeg.map_or_else(|| ("/FlateDecode", deflate(data)), |j| ("/DCTDecode", j));
    let mut body = format!(
        "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace {colour_space} /BitsPerComponent 8{mask}{decode} /Filter {filter} /Length {} >>\nstream\n",
        bytes.len()
    )
    .into_bytes();
    body.extend_from_slice(&bytes);
    body.extend_from_slice(b"\nendstream");
    body
}

/// `data` with the colour of see-through pixels taken from their neighbours: they are black under
/// the mask, and JPEG would smear that into the picture's edges.
fn filled(data: &[u8], alpha: &[u8], width: usize, n: usize) -> Vec<u8> {
    let mut out = data.to_vec();
    if width == 0 || n == 0 {
        return out;
    }
    let mut above: Option<usize> = None;
    for (y, row) in alpha.chunks(width).enumerate() {
        let base = y * width;
        let copy = |out: &mut Vec<u8>, from: usize, to: usize| {
            if from.saturating_add(1).saturating_mul(n) <= out.len() && to.saturating_add(1).saturating_mul(n) <= out.len() {
                out.copy_within(from * n..(from + 1) * n, to * n);
            }
        };
        let Some(first) = row.iter().position(|a| *a > 0) else {
            if let Some(a) = above {
                (0..row.len()).for_each(|x| copy(&mut out, a * width + x, base + x));
                above = Some(y);
            }
            continue;
        };
        (0..first).for_each(|x| copy(&mut out, base + first, base + x));
        let mut last = first;
        for (x, a) in row.iter().enumerate().skip(first) {
            if *a > 0 {
                last = x;
            } else {
                copy(&mut out, base + last, base + x);
            }
        }
        if above.is_none() {
            // The empty rows over the first painted one.
            for up in 0..y {
                (0..row.len()).for_each(|x| copy(&mut out, base + x, up * width + x));
            }
        }
        above = Some(y);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing under a transparent edge is left black for JPEG to smear.
    #[test]
    fn see_through_pixels_take_a_neighbours_colour() {
        let alpha = [0, 0, 0, 0, 255, 0, 0, 0, 0];
        let mut data = vec![0; 9];
        data[4] = 200;
        assert_eq!(filled(&data, &alpha, 3, 1), vec![200; 9]);
    }
}

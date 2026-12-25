//! fork(search-names): the names dialogs give their fields when they are made from a setting's key
//! (`convertToSrgb` → "Convert to sRGB"). The one place for it: Preferences, command dialogs and
//! effect settings all ask here, so the same key reads the same everywhere (UPSTREAM.md › Fixes from the full app test).

/// Words that aren't simply capitalized: abbreviations, and names with their own spelling.
const WORDS: &[(&str, &str)] = &[
    ("srgb", "sRGB"),
    ("rgb", "RGB"),
    ("cmyk", "CMYK"),
    ("hsb", "HSB"),
    ("hdr", "HDR"),
    ("dpi", "DPI"),
    ("ppi", "PPI"),
    ("fps", "FPS"),
    ("pdf", "PDF"),
    ("png", "PNG"),
    ("jpeg", "JPEG"),
    ("jpg", "JPG"),
    ("svg", "SVG"),
    ("tiff", "TIFF"),
    ("psd", "PSD"),
    ("exr", "EXR"),
    ("xmp", "XMP"),
    ("exif", "EXIF"),
    ("icc", "ICC"),
    ("gpu", "GPU"),
    ("cpu", "CPU"),
    ("ui", "UI"),
    ("hud", "HUD"),
    ("lut", "LUT"),
    ("id", "ID"),
    ("url", "URL"),
    ("mb", "(MB)"),
    ("ms", "(ms)"),
    ("cw", "Clockwise"),
    ("ccw", "Counterclockwise"),
    ("dont", "Don't"),
];

/// Words kept in lower case inside a name.
const SMALL: &[&str] = &["a", "an", "and", "as", "at", "by", "for", "from", "in", "of", "on", "or", "than", "the", "to", "with"];

/// A setting's key as a name, in title case. A key that already reads as text ("iPhone 14 Pro
/// Max") or is an abbreviation ("SP") is kept.
pub(crate) fn field(key: &str) -> String {
    if key.contains(' ') || (key.len() > 1 && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())) {
        return key.to_string();
    }
    let mut out = String::new();
    for word in split(key) {
        let first = out.is_empty();
        if !first {
            out.push(' ');
        }
        let lower = word.to_lowercase();
        if let Some((_, name)) = WORDS.iter().find(|(w, _)| *w == lower) {
            out.push_str(name);
        } else if !first && SMALL.contains(&lower.as_str()) {
            out.push_str(&lower);
        } else {
            let mut chars = word.chars();
            out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
            out.push_str(chars.as_str());
        }
    }
    out
}

/// The words of a camelCase or snake_case key; a run of capitals ("aiHQ") and the digits after a
/// word ("source1") are a word each.
fn split(key: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut last: Option<char> = None;
    for c in key.chars() {
        let new = match last {
            None | Some('_' | '-') => true,
            Some(l) => (c.is_uppercase() && !l.is_uppercase()) || (c.is_ascii_digit() && l.is_alphabetic() && !l.is_uppercase()),
        };
        last = Some(c);
        if matches!(c, '_' | '-') {
            continue;
        }
        match words.last_mut() {
            Some(w) if !new => w.push(c),
            _ => words.push(c.to_string()),
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::field;

    #[test]
    fn keys_read_as_names() {
        for (key, name) in [
            ("convertToSrgb", "Convert to sRGB"),
            ("dontEnlarge", "Don't Enlarge"),
            ("cw", "Clockwise"),
            ("rgb", "RGB"),
            ("effectCacheMb", "Effect Cache (MB)"),
            ("source1Channel", "Source 1 Channel"),
            ("useAntialias", "Use Antialias"),
            ("maximizePsdCompatibility", "Maximize PSD Compatibility"),
            ("iPhone 14 Pro Max", "iPhone 14 Pro Max"),
            ("SP", "SP"),
            ("radius", "Radius"),
        ] {
            assert_eq!(field(key), name);
        }
    }
}

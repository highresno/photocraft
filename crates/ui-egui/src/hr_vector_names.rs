//! fork: Magnus's Photo calls Photoshop's "shape layers" Vector layers (UPSTREAM.md › Shape is
//! called Vector). The English UI strings below are shown with "Vector" in their place; ids,
//! commands, files and other languages are unchanged. Names of geometry (Custom Shape, Rectangle,
//! Shape Blur, brush tip shape) keep "Shape".

/// The English string shown instead of `s`, if it is one of the renamed ones.
pub(crate) fn english(s: &str) -> Option<&'static str> {
    Some(match s {
        "Shape" => "Vector",
        "Shape Layer" => "Vector Layer",
        "Convert to Shape" => "Convert to Vector",
        "Rasterize Shape" => "Rasterize Vector",
        "New Shape Layer" => "New Vector Layer",
        "Edit Shape" => "Edit Vector",
        "Shape Layer Info" => "Vector Layer Info",
        "Make Shape from Path" => "Make Vector from Path",
        "Path to Shape" => "Path to Vector",
        "Shape to Path" => "Vector to Path",
        "Pasted Shape" => "Pasted Vector",
        "Filter for shape layers" => "Filter for vector layers",
        "Path and Shape Layer need SVG on the clipboard" => "Path and Vector Layer need SVG on the clipboard",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn layer_words_change_and_geometry_words_stay() {
        assert_eq!(super::english("Path to Shape"), Some("Path to Vector"));
        assert_eq!(super::english("Custom Shape Tool"), None);
        assert_eq!(super::english("Shape Blur…"), None);
    }
}

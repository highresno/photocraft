//! fork: the ONE table of Magnus's display names (UPSTREAM.md › One label table; `GLOSSARY.md` at
//! the repository root lists every concept with its UI name and code name).
//!
//! Code, command ids, menu paths used for logic, files and settings keep upstream's (generic)
//! English. What Magnus sees is looked up here, so renaming something in the UI is one row here
//! plus one row in `GLOSSARY.md`, never a hunt through the code. Only English is renamed; other
//! languages show their own translation.
//!
//! - [`english`]: whole strings (every `tr`/`tr_ctx`/`tr_id` lookup checks this first).
//! - [`top_menu`]: names of top-level menus.
//! - [`command_label`] / [`menu_segment`]: word renames inside engine command labels and menu
//!   paths that the menus and Search build from `command_specs()`.
//!
//! The app's name ("Imagine" for "PhotoCraft") is applied separately by `hr_app_name`, since it
//! rewrites inside any text, translated or not.

/// The English string shown instead of `s`, if it is one of the renamed ones.
///
/// Shape layers are Vector layers (UPSTREAM.md › Shape is called Vector). Names of geometry
/// (Custom Shape, Rectangle, Shape Blur, brush tip shape) keep "Shape".
pub(crate) fn english(s: &str) -> Option<&'static str> {
    Some(match s {
        // Shape layer → Vector layer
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

/// The name a top-level menu shows. The Filter menu is called Effects, since every filter in it
/// adds a live Effect; inside, menu paths keep "Filter" (UPSTREAM.md › Effects menu).
pub(crate) fn top_menu(top: &str) -> &str {
    match top {
        "Filter" => "Effects",
        _ => top,
    }
}

/// Word renames inside an engine command's label: Layer Style and Smart Filter are Effects
/// (UPSTREAM.md › Live Effects).
pub(crate) fn command_label(label: &str) -> String {
    label.replace("Layer Style", "Effects").replace("Smart Filters", "Effects").replace("Smart Filter", "Effect")
}

/// One segment of an engine command's menu path, renamed the same way as [`command_label`].
pub(crate) fn menu_segment(s: &str) -> &str {
    match s {
        "Layer Style" | "Smart Filter" => "Effects",
        _ => s,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layer_words_change_and_geometry_words_stay() {
        assert_eq!(super::english("Path to Shape"), Some("Path to Vector"));
        assert_eq!(super::english("Custom Shape Tool"), None);
        assert_eq!(super::english("Shape Blur…"), None);
    }

    #[test]
    fn effects_words_replace_upstream_names() {
        assert_eq!(super::command_label("Copy Layer Style"), "Copy Effects");
        assert_eq!(super::command_label("Disable Smart Filter Mask"), "Disable Effect Mask");
        assert_eq!(super::menu_segment("Smart Filter"), "Effects");
        assert_eq!(super::top_menu("Filter"), "Effects");
        assert_eq!(super::top_menu("Layer"), "Layer");
    }
}

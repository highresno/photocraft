//! fork: the ONE table of Magnus's display names (UPSTREAM.md › One label table; `GLOSSARY.md` at
//! the repository root lists every concept with its UI name and code name).
//!
//! Code, command ids, menu paths used for logic, files and settings keep upstream's (generic)
//! English. What Magnus sees is looked up here, so renaming something in the UI is one row here
//! plus one row in `GLOSSARY.md`, never a hunt through the code. Only English is renamed; other
//! languages show their own translation.
//!
//! - [`english`]: whole strings and renamed words (every `tr`/`tr_ctx`/`tr_id` lookup checks
//!   this first), [`english_id`]: a command's label by its id.
//! - [`top_menu`]: names of top-level menus.
//! - [`menu_segment`]: where an engine command's menu path lands when upstream's submenus were
//!   merged.
//!
//! So code and menu catalogue rows keep upstream's text ("Copy Layer Style"); never write a
//! renamed label into them.
//!
//! The app's name ("Imagine" for "PhotoCraft") is applied separately by `hr_app_name`, since it
//! rewrites inside any text, translated or not.

/// The English string shown instead of `s`, if it is renamed: a whole-string row of [`exact`]
/// first, else `s` with the words of [`WORDS`] replaced.
pub(crate) fn english(s: &str) -> Option<&'static str> {
    exact(s).or_else(|| words(s))
}

/// The English label shown for command `id` when its own name needs more than [`english`] (the
/// same upstream label means different things under different ids).
pub(crate) fn english_id(id: &str) -> Option<&'static str> {
    Some(match id {
        "layer.smartFilter.blendingOptions" => "Effect Blending Options…",
        _ => return None,
    })
}

/// Words renamed inside any English UI text, in this order. Layer Style and Smart Filter are
/// Effects (UPSTREAM.md › Live Effects).
const WORDS: &[(&str, &str)] = &[("Layer Styles", "Effects"), ("Layer Style", "Effects"), ("Smart Filters", "Effects"), ("Smart Filter", "Effect")];

/// `s` with [`WORDS`] replaced, made once and kept (the UI's own fixed texts, so bounded).
fn words(s: &str) -> Option<&'static str> {
    if !WORDS.iter().any(|(from, _)| s.contains(from)) {
        return None;
    }
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, PoisonError};
    static CACHE: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = CACHE.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(v) = map.get(s) {
        return Some(v);
    }
    if map.len() >= 4096 {
        return None;
    }
    let v: &'static str = Box::leak(WORDS.iter().fold(s.to_owned(), |acc, (from, to)| acc.replace(from, to)).into_boxed_str());
    map.insert(s.to_owned(), v);
    Some(v)
}

/// Whole strings renamed. Shape layers are Vector layers (UPSTREAM.md › Shape is called Vector);
/// names of geometry (Custom Shape, Rectangle, Shape Blur, brush tip shape) keep "Shape".
fn exact(s: &str) -> Option<&'static str> {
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
        // The Smart Filter menu joined Effects (UPSTREAM.md › Live Effects)
        "Disable Smart Filters" => "Turn Off Layer's Effects",
        "Delete Filter Mask" => "Delete Shared Effects Mask",
        "Disable Filter Mask" => "Disable Shared Effects Mask",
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

/// One segment of an engine command's menu path: the Smart Filter menu joined Layer Style (shown
/// as Effects), so its commands land in the same submenu as the catalogue's rows.
pub(crate) fn menu_segment(s: &str) -> &str {
    match s {
        "Smart Filter" => "Layer Style",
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
        assert_eq!(super::english("Copy Layer Style"), Some("Copy Effects"));
        assert_eq!(super::english("Disable Smart Filters"), Some("Turn Off Layer's Effects"));
        assert_eq!(super::english("Smart Filter Options"), Some("Effect Options"));
        assert_eq!(super::english("Drop Shadow"), None);
        assert_eq!(super::top_menu("Filter"), "Effects");
        assert_eq!(super::top_menu("Layer"), "Layer");
    }
}

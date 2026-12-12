//! fork(search-names): the names, icons and key caps of the command search's rows (split from
//! `hr_palette.rs`).

use crate::icons;

/// Submenus whose items read as "<submenu> <item>": Layer › Delete › Layer is "Delete Layer".
const VERB_SUBMENUS: &[&str] = &["Delete", "Rasterize", "Align", "Distribute", "Purge", "Snap To", "Show", "New", "Paste Special"];

/// The name a command is listed under, from its English label and menu path.
pub(super) fn display_name_en(label: &str, path: &[String], ambiguous: bool) -> String {
    let label = clean(label);
    let Some(sub) = path.get(1..).and_then(|p| p.last()).map(String::as_str) else { return label };
    if sub == "New Adjustment Layer" || sub == "New Fill Layer" {
        return if label.ends_with("Layer") { label } else { format!("{label} Layer") };
    }
    if sub == "Transform" && label == "Again" {
        return "Transform Again".into();
    }
    if VERB_SUBMENUS.contains(&sub) {
        let first = sub.split(' ').next().unwrap_or(sub);
        if sub == "Paste Special" || label.starts_with(first) {
            return label;
        }
        return format!("{sub} {label}");
    }
    if ambiguous { format!("{sub}: {label}") } else { label }
}

pub(super) fn clean(label: &str) -> String {
    label.trim().trim_end_matches('…').trim_end_matches("...").trim().to_string()
}

/// The icon of a panel, by its `window.panel.<name>` id.
fn panel_icon(name: &str) -> &'static str {
    match name {
        "color" => "palette",
        "swatches" => "swatch-book",
        "gradients" => "gradient",
        "patterns" => "grid-2x2",
        "properties" => "sliders-horizontal",
        "adjustments" => "adjustment-layer",
        "character" | "characterStyles" | "glyphs" => "type",
        "paragraph" | "paragraphStyles" => "align-left",
        "navigator" => "navigation",
        "histogram" => "gauge",
        "info" => "info",
        "history" => "clock",
        "actions" => "play",
        "layerComps" => "copy",
        "layers" => "layers",
        "channels" => "blend",
        "paths" => "pen-tool",
        "brushes" | "brushSettings" => "brush",
        "cloneSource" => "stamp",
        "styles" => "sparkles",
        "shapes" => "pentagon",
        "notes" => "message-square",
        "timeline" => "play",
        "tools" => "pointer",
        "options" => "settings",
        "measurementLog" => "ruler",
        _ => "panel-right",
    }
}

/// The icon of a menu command: the most specific rule wins, then its menu's.
pub(super) fn command_icon(id: &str, label: &str, path: &[String]) -> &'static str {
    let l = id.to_ascii_lowercase();
    let has = |s: &str| l.contains(s);
    if let Some(p) = id.strip_prefix("window.panel.") {
        return panel_icon(p);
    }
    let sub = path.get(1).map(String::as_str).unwrap_or("");
    if sub == "Adjustments" || sub == "New Adjustment Layer" {
        return crate::panels::layer_row::adjustment_icon(&clean(label));
    }
    let rules: &[(&str, &str)] = &[
        ("undo", "undo-2"),
        ("redo", "redo-2"),
        ("stepbackward", "undo-2"),
        ("stepforward", "redo-2"),
        ("search", "search"),
        ("preferences", "settings"),
        ("shortcut", "settings"),
        ("file.new", "file-plus"),
        ("file.open", "folder-open"),
        ("file.close", "x"),
        ("file.export", "file"),
        ("file.save", "file"),
        ("place", "image"),
        ("cut", "scissors"),
        ("copy", "copy"),
        ("paste", "copy"),
        ("fill", "paint-bucket"),
        ("stroke", "square"),
        ("freetransform", "scaling"),
        ("transform", "scaling"),
        ("rotat", "rotate-cw"),
        ("flip", "arrow-left-right"),
        ("crop", "crop"),
        ("trim", "crop"),
        ("imagesize", "scaling"),
        ("canvassize", "scaling"),
        ("image.mode", "palette"),
        ("layer.delete", "trash"),
        ("delete", "trash"),
        ("group", "folder"),
        ("layer.new", "square-plus"),
        ("duplicate", "copy"),
        ("vectormask", "vector-shape"),
        ("mask", "layer-mask"),
        ("layerstyle", "sparkles"),
        ("align", "align-edge-left"),
        ("distribute", "distribute-horizontal"),
        ("arrange", "layers"),
        ("merge", "layers"),
        ("flatten", "layers"),
        ("rasterize", "grid-2x2"),
        ("smartobject", "frame-placeholder"),
        ("lock", "lock"),
        ("link", "link"),
        ("hide", "eye-off"),
        ("show", "eye"),
        ("subject", "wand-sparkles"),
        ("select.all", "square-dashed"),
        ("deselect", "square-dashed"),
        ("select.", "square-dashed"),
        ("zoomin", "zoom-in"),
        ("zoomout", "zoom-out"),
        ("fit", "maximize-2"),
        ("zoom", "zoom-in"),
        ("guide", "ruler"),
        ("ruler", "ruler"),
        ("grid", "grid-3x3"),
        ("snap", "magnet"),
        ("screenmode", "app-window"),
        ("panels", "panels-top-left"),
        ("workspace", "panels-top-left"),
        ("filter.blur", "droplet"),
        ("filter.sharpen", "triangle"),
        ("filter.noise", "sparkles"),
        ("filter.render", "cloud"),
        ("filter.distort", "spline"),
        ("filter.", "wand-sparkles"),
        ("image.", "image"),
        ("layer.", "layers"),
        ("type.", "type"),
        ("text", "type"),
        ("view.", "eye"),
        ("window.", "app-window"),
        ("help.", "info"),
        ("file.", "file"),
        ("edit.", "pencil"),
    ];
    rules.iter().find(|(k, icon)| has(k) && icons::exists(icon)).map_or("circle-dot", |(_, icon)| icon)
}

/// A shortcut as separate key caps in the platform's notation: `Cmd+Shift+N` → Ctrl, Shift, N.
pub(super) fn key_caps(raw: &str) -> Vec<String> {
    let mut parts: Vec<&str> = raw.split('+').collect();
    if raw.ends_with('+') {
        parts.pop();
        if parts.last().copied() == Some("") {
            parts.pop();
        }
        parts.push("+");
    }
    parts.into_iter().filter(|p| !p.is_empty()).map(crate::shortcuts::pretty).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submenu_items_get_their_real_name() {
        let p = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(display_name_en("Layer", &p(&["Layer", "Delete"]), true), "Delete Layer");
        assert_eq!(display_name_en("Type", &p(&["Layer", "Rasterize"]), true), "Rasterize Type");
        assert_eq!(display_name_en("Levels…", &p(&["Layer", "New Adjustment Layer"]), true), "Levels Layer");
        assert_eq!(display_name_en("Delete", &p(&["Layer", "Layer Mask"]), true), "Layer Mask: Delete");
        assert_eq!(display_name_en("Undo", &p(&["Edit"]), true), "Undo");
    }

    #[test]
    fn key_caps_split_modifiers_and_plus() {
        assert_eq!(key_caps("Cmd++").last().map(String::as_str), Some("+"));
        assert_eq!(key_caps("Shift+F5").len(), 2);
    }
}

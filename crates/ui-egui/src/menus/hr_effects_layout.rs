//! fork(live-effects): the Effects menu's Pixel tab, sorted by what an effect does (UPSTREAM.md › Effects menu
//! layout). Upstream's menu catalogue and the engine keep their Filter submenus ("Render",
//! "Other", "Blur Gallery"); [`arrange`] moves each Filter row into Magnus's groups once, where
//! the menu items are built, so the menu bar, the Layers panel's Add Effect menu, Help search and
//! Search (Ctrl+Space) all show the same places.
//!
//! The groups and the one Blur are in alphabetical order, Classic and Plug-ins last (Magnus,
//! 2026-12-19); the Adjustments group keeps Image › Adjustments' order inside it (`hr_adjust_menu`,
//! UPSTREAM.md › Adjustments are live effects).
//!
//! The layer effects (Drop Shadow … Pattern Overlay) form the Layer Styles group, by
//! their `layer.layerStyle.*` command ids (Layer › Effects keeps them too); the menu shows that group as its own tab (`hr_effects_tabs`).

use super::items::MenuItem;
use crate::PhotocraftApp;

/// The groups that close the Pixel tab, in this order, after a separator. Every other group
/// (Adjustments, Camera, Light … and one a plug-in or upstream adds later) and every row in
/// [`ALPHABETICAL_ROWS`] sorts alphabetically above them (Magnus, 2026-12-19).
const LAST: &[&str] = &[CLASSIC, "Plug-ins"];

/// Rows at the top level of the tab that sort among the groups by the name shown: `(command id,
/// shown name)`. The one Blur is Gaussian Blur's row, shown as "Blur".
const ALPHABETICAL_ROWS: &[(&str, &str)] = &[("filter.blur.gaussianBlur", "Blur")];

/// The group of the layer effects.
pub(super) const LAYER_STYLES: &str = "Layer Styles";
/// The group of the old effects Magnus rarely uses; Search still finds them.
const CLASSIC: &str = "Classic";

/// Filter rows that leave upstream's submenu: `(command id, group)`. An empty group puts the row
/// at the top of the tab; [`REMOVED`] rows leave the menu.
const MOVES: &[(&str, &str)] = &[
    // fork(pixel-effects): the one Blur, at the top level of the tab, sorted as "Blur" ([`ALPHABETICAL_ROWS`]); its types are in its Type dropdown (UPSTREAM.md › One Blur effect)
    ("filter.blur.gaussianBlur", ""),
    // The big windows
    ("filter.cameraRaw", "Correct"),
    ("filter.lensCorrection", "Correct"),
    ("filter.adaptiveWideAngle", "Correct"),
    ("filter.vanishingPoint", "Correct"),
    ("filter.other.colorToAlpha", "Correct"),
    ("filter.liquify", "Distort"),
    ("filter.other.offset", "Distort"),
    ("filter.other.highPass", "Sharpen"),
    // Render splits into Light and Generate
    ("filter.render.hrLensFlare", "Light"),
    ("filter.render.hrRimLight", "Light"),
    ("filter.render.hrVolumetricLight", "Light"),
    ("filter.render.lightingEffects", "Light"),
    ("filter.render.relight", "Light"),
    ("filter.stylize.hrSmartGlow", "Light"),
    // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    ("filter.render.hrLightLeak", "Light"),
    ("filter.render.hrBokeh", "Light"),
    ("filter.render.hrDust", "Light"),
    ("filter.stylize.hrExtrude", LAYER_STYLES), // fork(pixel-effects): UPSTREAM.md › Extrude
    ("filter.render.clouds", "Generate"),
    ("filter.render.differenceClouds", "Generate"),
    ("filter.render.hrFractalNoise", "Generate"), // fork(pixel-effects): UPSTREAM.md › Fractal Noise
    ("filter.render.fibers", "Generate"),
    ("filter.render.flame", "Generate"),
    ("filter.render.tree", "Generate"),
    ("filter.render.pictureFrame", "Generate"),
    // Old effects
    ("filter.filterGallery", CLASSIC),
    ("filter.pixelate.facet", CLASSIC),
    ("filter.pixelate.fragment", CLASSIC),
    ("filter.other.custom", CLASSIC),
    ("filter.other.hsbHsl", CLASSIC),
    ("filter.other.minimum", CLASSIC),
    ("filter.other.maximum", CLASSIC),
    ("filter.video.deInterlace", CLASSIC),
    ("filter.video.ntscColors", CLASSIC),
];

/// Filter submenus folded into a group as a whole: `(upstream submenu, group)`.
const SUBMENUS: &[(&str, &str)] = &[("Render", "Light"), ("Other", CLASSIC), ("Video", CLASSIC)];

/// Rows that leave the Effects menu: every effect is live already, so Convert to Smart Object
/// (still in Layer › Smart Objects and Search) only confused here. The fixed versions of other
/// effects (Blur = a small Gaussian Blur, Sharpen = a small Unsharp Mask, Despeckle = a small
/// Surface Blur) and Classic Lens Flare (the new Lens Flare does all it did) are gone from the menu
/// and Search too (Magnus, 2026-12-15); files that use them still render them. Every other blur is a
/// type of the one Blur (its row is Gaussian Blur's, shown as "Blur"), so they leave too (2026-12-17).
const REMOVED: &[&str] = &[
    "filter.convertForSmartFilters",
    "filter.blur.blur",
    "filter.blur.blurMore",
    "filter.blur.average",
    "filter.blur.boxBlur",
    "filter.blur.lensBlur",
    "filter.blur.motionBlur",
    "filter.blur.radialBlur",
    "filter.blur.shapeBlur",
    "filter.blur.smartBlur",
    "filter.blur.surfaceBlur",
    "filter.blur.hrProgressiveBlur",
    "filter.blurGallery.fieldBlur",
    "filter.blurGallery.irisBlur",
    "filter.blurGallery.tiltShift",
    "filter.blurGallery.pathBlur",
    "filter.blurGallery.spinBlur",
    "filter.sharpen.sharpen",
    "filter.sharpen.sharpenMore",
    "filter.sharpen.sharpenEdges",
    "filter.noise.despeckle",
    "filter.render.lensFlare",
    // fork(pixel-effects): the new Film Grain (Camera) replaces it; Filter Gallery still has it
    // (UPSTREAM.md › Camera and retro effects)
    "filter.gallery.filmGrain",
    // fork(pixel-effects): Wave does all Ripple did; Search finds Wave by "Ripple" (UPSTREAM.md › Distort effects)
    "filter.distort.ripple",
    // fork(pixel-effects): the blocks and pyramids filter; Extrude is now the effect in Layer Styles (Magnus
    // 2026-12-26, UPSTREAM.md › Extrude)
    "filter.stylize.extrude",
];

/// fork(pixel-effects): Edit rows that became live effects in Effects › Pixel › Distort and leave the menus
/// and Search, with no old name kept (Magnus 2026-12-19; UPSTREAM.md › Puppet and Perspective Warp
/// effects). Upstream's commands stay for actions and the control channel.
const LEFT_EDIT: &[&str] = &["edit.puppetWarp", "edit.perspectiveWarp"];

/// The group `item` (a Filter row) belongs to; `""` = the top of the tab.
fn group_of(item: &MenuItem) -> String {
    if let Some((_, g)) = MOVES.iter().find(|(id, _)| *id == item.id) {
        return (*g).to_string();
    }
    let Some(sub) = item.path.get(1) else { return String::new() };
    SUBMENUS.iter().find(|(s, _)| s == sub).map_or_else(|| sub.clone(), |(_, g)| (*g).to_string())
}

/// Where a row sorts: `(tier, name)`. Tier 0 = the top rows (Last Effect), 1 = the alphabetical
/// list of groups and [`ALPHABETICAL_ROWS`], 2.. = [`LAST`] in its order.
fn rank(group: &str, id: &str) -> (usize, String) {
    if group.is_empty() {
        return match ALPHABETICAL_ROWS.iter().find(|(i, _)| *i == id) {
            Some((_, name)) => (1, name.to_lowercase()),
            None => (0, String::new()),
        };
    }
    match LAST.iter().position(|g| *g == group) {
        Some(i) => (2 + i, String::new()),
        None => (1, group.to_lowercase()),
    }
}

fn row(id: &str, label: &str, path: Vec<String>, enabled: bool) -> MenuItem {
    MenuItem { id: id.into(), label: label.into(), path, shortcut: None, enabled, checked: None, color: None }
}

/// Re-sorts the Filter rows of `items` into Magnus's groups, in place of upstream's submenus, and
/// adds Layer Styles first. Rows keep their order inside a group; a separator goes between rows
/// that came from different upstream submenus (Blur, then the Blur Gallery ones).
pub(crate) fn arrange(app: &PhotocraftApp, items: &mut Vec<MenuItem>) {
    items.retain(|i| !LEFT_EDIT.contains(&i.id.as_str()));
    super::hr_adjust_menu::arrange(items); // the adjustments join the Effects rows (UPSTREAM.md › Adjustments are live effects)
    let Some(start) = items.iter().position(|i| i.path.first().is_some_and(|p| p == "Filter")) else { return };
    let is_filter = |i: &MenuItem| i.path.first().is_some_and(|p| p == "Filter");
    let filter: Vec<MenuItem> = items.iter().filter(|i| is_filter(i)).cloned().collect();
    items.retain(|i| !is_filter(i));
    // The Adjustments group keeps Image › Adjustments' order and separators (a stable sort keeps them together).
    let is_adjust = |i: &MenuItem| i.path.get(1).is_some_and(|g| g == super::hr_adjust_menu::ADJUSTMENTS);
    let top = |g: &str| -> Vec<String> { if g.is_empty() { vec!["Filter".into()] } else { vec!["Filter".into(), g.into()] } };
    // (rank, upstream submenu, item) of every row that stays; separators are made anew.
    let mut placed: Vec<((usize, String), String, MenuItem)> = Vec::new();
    for it in filter.iter().filter(|i| is_adjust(i)) {
        placed.push((rank(super::hr_adjust_menu::ADJUSTMENTS, &it.id), super::hr_adjust_menu::ADJUSTMENTS.into(), it.clone()));
    }
    let mut extrude = None;
    for mut it in filter.into_iter().filter(|i| !is_adjust(i) && i.id != "---" && !REMOVED.contains(&i.id.as_str())) {
        let from = it.path.get(1).cloned().unwrap_or_default();
        let group = group_of(&it);
        it.path = if from.is_empty() || group.is_empty() || group == from {
            let mut p = top(&group);
            p.extend(it.path.iter().skip(2).cloned());
            p
        } else {
            top(&group)
        };
        if it.id == photocraft_engine::hr_extrude_cmds::EXTRUDE {
            extrude = Some(it); // it stands among the layer styles, after Stroke
            continue;
        }
        placed.push((rank(&group, &it.id), from, it));
    }
    for &kind in crate::layer_style::ADD_ORDER {
        let Some(label) = crate::layer_style::kind_label(kind) else { continue };
        let id = format!("layer.layerStyle.{kind}");
        let enabled = super::state::is_enabled(app, &id);
        placed.push((rank(LAYER_STYLES, &id), String::new(), row(&id, label, top(LAYER_STYLES), enabled)));
        if kind == "stroke"
            && let Some(it) = extrude.take()
        {
            placed.push((rank(LAYER_STYLES, &it.id), String::new(), it));
        }
    }
    const BLENDING: &str = "layer.layerStyle.blendingOptions";
    placed.push((rank(LAYER_STYLES, BLENDING), "blend".into(), row(BLENDING, "Blending Options…", top(LAYER_STYLES), super::state::is_enabled(app, BLENDING))));
    placed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out: Vec<MenuItem> = Vec::with_capacity(placed.len() + 16);
    let mut last: Option<((usize, String), String)> = None;
    for (r, from, it) in placed {
        if let Some((lr, lf)) = &last {
            let new_source = *lr == r && *lf != from && it.path.get(1).is_none_or(|g| g != CLASSIC);
            // A separator after the top rows, and before the groups that close the tab.
            if lr.0 != r.0 && (lr.0 == 0 || r.0 == 2) {
                out.push(row("---", "---", top(""), false));
            } else if new_source && r.0 != 0 {
                out.push(row("---", "---", top(it.path.get(1).map_or("", String::as_str)), false));
            }
        }
        last = Some((r, from));
        out.push(it);
    }
    let at = start.min(items.len());
    items.splice(at..at, out);
}

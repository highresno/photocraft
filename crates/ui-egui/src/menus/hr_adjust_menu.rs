//! fork(live-effects): adjustments are live effects (UPSTREAM.md › Adjustments are live effects).
//! Image › Adjustments moves, in its order and with its separators, to Effects › Pixel ›
//! Adjustments (Desaturate left out: it is Hue/Saturation at -100); Photoshop's adjustment layer
//! kinds (Curves Layer, Levels Layer …), Auto Tone/Contrast/Color (an Auto button in Levels and
//! Curves now) and the Adjustments panel leave the menus and Search; Layer › New Adjustment Layer
//! makes the After Effects-style Adjustment Layer at once. Upstream's catalogue and commands stay;
//! this pass reshapes the one item list every menu and Search read.

use super::items::MenuItem;

/// The Effects menu group the adjustments go to.
pub(super) const ADJUSTMENTS: &str = "Adjustments";

/// Rows that leave the menus and Search.
fn gone(id: &str) -> bool {
    id.starts_with("layer.newAdjustmentLayer.")
        || matches!(id, "image.autoTone" | "image.autoContrast" | "image.autoColor" | "image.adjustments.desaturate" | "window.panel.adjustments")
}

/// Drops separators that open or close a submenu or follow another one in it.
pub(crate) fn tidy_separators(items: &mut Vec<MenuItem>) {
    let mut keep = vec![true; items.len()];
    for i in 0..items.len() {
        let Some(it) = items.get(i) else { continue };
        if it.id != "---" {
            continue;
        }
        let same = |j: usize| items.get(j).is_some_and(|o| o.path == it.path);
        let prev_real = (0..i).rev().find(|&j| same(j) && keep.get(j).copied().unwrap_or(false)).and_then(|j| items.get(j)).is_some_and(|o| o.id != "---");
        let next_real = (i + 1..items.len()).find(|&j| same(j)).and_then(|j| items.get(j)).is_some_and(|o| o.id != "---");
        if !prev_real || !next_real {
            if let Some(k) = keep.get_mut(i) {
                *k = false;
            }
        }
    }
    let mut k = keep.into_iter();
    items.retain(|_| k.next().unwrap_or(true));
}

/// Reshapes `items` as the module doc says. The moved rows go just before the first Effects
/// (Filter) row, for `hr_effects_layout` to place.
pub(super) fn arrange(items: &mut Vec<MenuItem>) {
    items.retain(|i| !gone(&i.id));
    let is_adjust = |i: &MenuItem| i.path.len() == 2 && i.path.first().is_some_and(|p| p == "Image") && i.path.get(1).is_some_and(|p| p == "Adjustments");
    let mut moved: Vec<MenuItem> = items.iter().filter(|i| is_adjust(i)).cloned().collect();
    items.retain(|i| !is_adjust(i));
    for it in &mut moved {
        it.path = vec!["Filter".into(), ADJUSTMENTS.into()];
    }
    // Layer › New Adjustment Layer: no submenu, just the Adjustment Layer.
    items.retain(|i| !(i.id == "---" && i.path.get(1).is_some_and(|p| p == "New Adjustment Layer")));
    if let Some(it) = items.iter_mut().find(|i| i.id == photocraft_engine::fx_layer_cmds::NEW) {
        it.path = vec!["Layer".into()];
        it.label = "New Adjustment Layer".into();
    }
    let at = items.iter().position(|i| i.path.first().is_some_and(|p| p == "Filter")).unwrap_or(items.len());
    items.splice(at..at, moved);
    tidy_separators(items);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &[&str], id: &str) -> MenuItem {
        MenuItem { id: id.into(), label: id.into(), path: path.iter().map(|s| s.to_string()).collect(), shortcut: None, enabled: true, checked: None, color: None }
    }

    #[test]
    fn adjustments_move_to_effects_and_the_image_menu_keeps_no_double_separators() {
        let mut items = vec![
            row(&["Image"], "image.mode"),
            row(&["Image"], "---"),
            row(&["Image", "Adjustments"], "image.adjustments.curves"),
            row(&["Image", "Adjustments"], "---"),
            row(&["Image", "Adjustments"], "image.adjustments.desaturate"),
            row(&["Image"], "---"),
            row(&["Image"], "image.autoTone"),
            row(&["Image"], "---"),
            row(&["Image"], "image.imageSize"),
            row(&["Layer", "New Adjustment Layer"], "layer.newAdjustmentLayer.curves"),
            row(&["Filter"], "filter.blur.gaussianBlur"),
        ];
        arrange(&mut items);
        let image: Vec<&str> = items.iter().filter(|i| i.path.first().is_some_and(|p| p == "Image")).map(|i| i.id.as_str()).collect();
        assert_eq!(image, ["image.mode", "---", "image.imageSize"]);
        let adjust: Vec<&str> = items.iter().filter(|i| i.path.get(1).is_some_and(|p| p == ADJUSTMENTS)).map(|i| i.id.as_str()).collect();
        assert_eq!(adjust, ["image.adjustments.curves"], "Desaturate gone, no dangling separator");
        assert!(!items.iter().any(|i| i.id.starts_with("layer.newAdjustmentLayer.")));
    }
}

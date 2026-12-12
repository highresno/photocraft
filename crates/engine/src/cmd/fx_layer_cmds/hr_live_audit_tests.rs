//! fork(live-effects): every Filter menu command becomes a live Effect on a pixel layer (UPSTREAM.md › Live
//! Effects › Every filter is an Effect), except the few that are destructive on purpose.

use super::*;
use crate::Session;

/// Filter menu commands that don't add an Effect here: not filters (Last Filter repeats one,
/// Convert to Smart Object, installing a plug-in), Vanishing Point (paints into perspective
/// planes), and filters that need input this test doesn't give (Displace's map, the Filter
/// Gallery's list, Liquify's strokes); given it, they are live too.
const NOT_LIVE: &[&str] = &[
    "filter.lastFilter",
    "filter.convertForSmartFilters",
    "plugin.install",
    "filter.vanishingPoint",
    "filter.distort.displace",
    "filter.filterGallery",
    "filter.liquify",
];

fn layer_with_pixels() -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": 48, "height": 48})).unwrap();
    s.execute("layer.new.layer", json!({})).unwrap();
    s.edit("pixels", |doc, active| {
        let surf = doc.layer_mut(active.unwrap()).unwrap().surface_mut().unwrap();
        let fmt = surf.format();
        let r = Rect::new(8, 8, 40, 40);
        let px: Vec<f32> = (0..r.width() * r.height()).flat_map(|i| photocraft_raster::from_rgba(&fmt, [(i % 7) as f32 / 7.0, 0.4, 0.8, 1.0])).collect();
        surf.write_region(r, &px);
        Ok(())
    })
    .unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    (s, id)
}

#[test]
#[ignore = "audit: lists Filter menu commands that don't become live Effects"]
fn every_filter_is_live() {
    let mut not_live = Vec::new();
    for spec in crate::command_specs().iter().filter(|c| c.menu.first() == Some(&"Filter")) {
        let (mut s, id) = layer_with_pixels();
        let res = s.execute(spec.id, json!({}));
        let live = s.active().and_then(|d| d.doc.layer(id)).is_some_and(|l| l.effects.live.as_ref().is_some_and(|sm| !sm.smart_filters.is_empty()));
        if !live {
            not_live.push(format!(
                "{} ({}) -> {}",
                spec.id,
                spec.menu.join(" > "),
                match res {
                    Ok(_) => "ran".to_string(),
                    Err(e) => e.to_string(),
                }
            ));
        }
    }
    eprintln!("NOT LIVE:\n{}", not_live.join("\n"));
    let unexpected: Vec<_> = not_live.iter().filter(|l| !NOT_LIVE.iter().any(|id| l.starts_with(&format!("{id} ")))).collect();
    assert!(unexpected.is_empty(), "{unexpected:#?}");
}

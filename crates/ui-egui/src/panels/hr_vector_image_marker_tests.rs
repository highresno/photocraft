//! fork(smart-objects-io): a vector shape that Export Vector would write as an image is marked in the Layers panel
//! (UPSTREAM.md › Vector export).

use egui::vec2;
use egui_kittest::Harness;
use photocraft_doc::{Layer, LayerContent, ShapeLayer, SmartFilter, SmartObject};
use serde_json::json;

use crate::PhotocraftApp;
use crate::layer_row_ui::{Indicator, recorded};

#[test]
fn a_shape_with_effects_is_marked_as_an_image_for_vector_export() {
    let mut s = photocraft_engine::Session::new();
    s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
    let plain = Layer::new("plain", LayerContent::Shape(ShapeLayer::default()));
    let mut blurred = Layer::new("blurred", LayerContent::Shape(ShapeLayer::default()));
    let mut live = SmartObject::live();
    live.smart_filters.push(SmartFilter {
        command: "filter.blur.gaussianBlur".into(),
        params: json!({"radius": 2.0}),
        blend: photocraft_color::BlendMode::Normal,
        opacity: 1.0,
        visible: true,
    });
    blurred.effects.live = Some(Box::new(live));
    let (plain_id, blurred_id) = (plain.id, blurred.id);
    s.edit("marker fixture", |doc, _| {
        doc.layers.push(plain);
        doc.layers.push(blurred);
        Ok(())
    })
    .unwrap();
    let mut h = Harness::builder().with_size(vec2(1440.0, 900.0)).with_max_steps(64).build_eframe(move |cc| {
        PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
        PhotocraftApp::new(s, crate::Services::default())
    });
    h.run_steps(8);
    let rows = recorded(&h.ctx);
    let marked =
        |id: photocraft_doc::LayerId| rows.iter().find(|r| r.layer == id.0).is_some_and(|r| r.indicators.iter().any(|(k, _)| *k == Indicator::VectorAsImage));
    assert!(marked(blurred_id));
    assert!(!marked(plain_id));
}

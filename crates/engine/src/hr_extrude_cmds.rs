//! fork(pixel-effects): the Extrude command (UPSTREAM.md › Extrude): sides behind a flat layer, straight
//! back or toward a vanishing point, so text, shapes and cut-outs look solid. It runs through
//! [`crate::filters::run_filter`] like every filter, so it is a live Effect on every kind of layer;
//! on a Vector layer the sides are real shapes (`cmd::hr_vector_extrude`).

use photocraft_algo::FilterParams;
use photocraft_algo::hr_looks::Look;
use photocraft_algo::hr_looks::extrude::{Kind, Settings, SideColor};
use photocraft_doc::{Document, SmartFilter};
use photocraft_geom::Rect;
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::hr_noise_cmds::{b, colour, f, s, stops};

pub const EXTRUDE: &str = photocraft_doc::EXTRUDE_STAGE;

/// The vanishing point in document pixels, `[x, y]`, set by the sharp zoomed-in view only.
pub(crate) const POINT_PX: &str = "__pointPx";

/// The settings `p` describes.
pub(crate) fn settings(p: &Value) -> Settings {
    let d = Settings::default();
    let gradient = p.get("gradient").cloned().unwrap_or(Value::Null);
    let px = p.get(POINT_PX).and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]));
    Settings {
        kind: Kind::from_name(s(p, "type", "straight")),
        angle: f(p, "angle", d.angle),
        depth: f(p, "depth", d.depth),
        point_depth: f(p, "pointDepth", d.point_depth),
        point: [f(p, "pointX", d.point[0]), f(p, "pointY", d.point[1])],
        point_px: px,
        side: SideColor::from_name(s(p, "sideColor", "fromFront")),
        darken: f(p, "darken", d.darken),
        color: p.get("color").and_then(colour).unwrap_or(d.color),
        stops: stops(&gradient),
        reverse: b(&gradient, "reverse", false),
        fade: f(p, "fade", d.fade),
        light: f(p, "lightAngle", d.light),
        shading: f(p, "shading", d.shading),
        ..d
    }
}

/// The filter params for Extrude, `None` for any other id.
pub(crate) fn params_for(id: &str, p: &Value) -> Option<FilterParams> {
    (id == EXTRUDE).then(|| FilterParams::HrLook(Look::Extrude(settings(p))))
}

/// Whether stage `f` is lit by the document's Global Light.
pub(crate) fn follows_global_light(f: &SmartFilter) -> bool {
    f.command == EXTRUDE && b(&f.params, "useGlobalLight", true)
}

/// Stage `f` with the light it is drawn with in `doc`: the document's when it follows it.
pub(crate) fn lit<'a>(doc: &Document, f: &'a SmartFilter) -> std::borrow::Cow<'a, SmartFilter> {
    if !follows_global_light(f) {
        return std::borrow::Cow::Borrowed(f);
    }
    let mut f = f.clone();
    if !f.params.is_object() {
        f.params = json!({});
    }
    if let Some(o) = f.params.as_object_mut() {
        o.insert("lightAngle".into(), json!(doc.global_light.angle));
    }
    std::borrow::Cow::Owned(f)
}

/// Fills in a new Extrude's size from its layer (`content`; `board` when it is empty): a depth of
/// a quarter of its height, and the vanishing point under it. Values already set stay.
pub(crate) fn settle(p: &mut serde_json::Map<String, Value>, board: Rect, content: Rect) {
    let area = if content.is_empty() { board } else { content };
    let (w, h) = (f64::from(area.width().max(1)), f64::from(area.height().max(1)));
    let (bw, bh) = (f64::from(board.width().max(1)), f64::from(board.height().max(1)));
    let round = |v: f64| (v * 10000.0).round() / 10000.0;
    let mut put = |k: &str, v: f64| {
        if p.get(k).and_then(Value::as_f64).is_none() {
            p.insert(k.into(), json!(v));
        }
    };
    put("depth", (h.min(w) * 0.25).clamp(8.0, 400.0).round());
    put("pointX", round((f64::from(area.x0) + w / 2.0 - f64::from(board.x0)) / bw));
    put("pointY", round((f64::from(area.y0) + h * 2.0 - f64::from(board.y0)) / bh));
}

/// Notes in the Extrudes of `l` (a layer of the sharp view's copy of `doc`) where their vanishing point
/// lies in the view of region `r` at `scale`: there the layer's artboard is cut, so fractions of it
/// would point elsewhere.
pub(crate) fn place_in_view(doc: &Document, l: &mut photocraft_doc::Layer, r: Rect, scale: u32) {
    let board = crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id);
    let Some(sm) = l.filter_stack_mut() else { return };
    for f in sm.smart_filters.iter_mut().filter(|f| f.command == EXTRUDE) {
        let at = settings(&f.params).point;
        let px = |k: f32, lo: i32, size: u32, from: i32| (f64::from(lo) + f64::from(k) * f64::from(size) - f64::from(from)) * f64::from(scale);
        let point = json!([px(at[0], board.x0, board.width(), r.x0), px(at[1], board.y0, board.height(), r.y0)]);
        if let Some(o) = f.params.as_object_mut() {
            o.insert(POINT_PX.into(), point);
        }
    }
}

/// The box of layer `id`'s own content, without the sides: where the on-image handles start.
pub fn front_box(doc: &Document, id: photocraft_doc::LayerId) -> Option<Rect> {
    let l = doc.layer(id)?;
    let b = if crate::hr_vector_layer::is_vector_layer(l) {
        doc.walk()
            .into_iter()
            .filter(|(_, _, s)| matches!(s.content, photocraft_doc::LayerContent::Shape(_)) && s.visible && !crate::cmd::hr_vector_fx::is_generated(s))
            .filter(|(_, _, s)| crate::hr_vector_layer::owner(doc, s.id) == Some(id))
            .fold(Rect::EMPTY, |b, (_, _, s)| {
                // The shape as drawn, whichever artboard it hangs past.
                let r = photocraft_doc::hr_pose::content_box(s);
                if r.is_empty() {
                    b
                } else if b.is_empty() {
                    r
                } else {
                    b.union(&r)
                }
            })
    } else {
        photocraft_doc::hr_pose::content_box(l)
    };
    (!b.is_empty()).then_some(b)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: EXTRUDE,
        label: "Extrude…",
        menu: &["Filter", "Stylize"],
        shortcut: None,
        params: r##"{"type":"straight|vanishingPoint"="straight","angle":-180..180=-45,"depth":0..2000=60,"pointDepth":0..100=30,"pointX":-10..10=0.5,"pointY":-10..10=1,"lockToImage":bool=false,"sideColor":"fromFront|color|gradient"="fromFront","darken":0..100=38,"color":color=#212633,"gradient":json,"fade":0..100=0,"useGlobalLight":bool=true,"lightAngle":-180..180=120,"shading":0..100=100} (sides behind the layer's own shape, its alpha, so flat art looks solid; the front stays as it is. straight: back along angle (degrees counter-clockwise from three o'clock) by depth px; vanishingPoint: shrinking toward pointX/pointY (fractions of the layer's artboard) by pointDepth % of the way. lockToImage: the point stays put when the layer moves, so layers can share one. sideColor: fromFront = the front's edge colour, darken % darker; color; gradient = {"stops": [[location 0..1, "#rrggbb"], …], "reverse": bool} from front to back. fade: how transparent the back is, 100 = a long shadow. The light follows the document's Global Light, or lightAngle; shading 0 = flat colour)"##,
        enabled: crate::filters::has_filterable_layer,
        run: |s, p| crate::filters::run_filter(s, EXTRUDE, p),
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_from_empty_and_hostile_params() {
        assert!(params_for(EXTRUDE, &Value::Null).is_some());
        assert!(params_for("filter.stylize.extrude", &Value::Null).is_none());
        let s = settings(&json!({"type": 4, "depth": "x", "pointX": -1e300, "color": "#zz", "gradient": {"stops": ["a", [0.5]]}, "__pointPx": [1]}));
        assert_eq!((s.kind, s.depth, s.point_px), (Kind::Straight, 60.0, None));
        assert!(s.stops.is_empty());
    }

    #[test]
    fn the_light_follows_the_document_until_it_has_its_own() {
        let mut doc = Document::new("t", photocraft_doc::Size::new(10, 10), photocraft_color::ColorMode::Rgb, photocraft_color::SampleType::U8);
        doc.global_light.angle = 33.0;
        let stage = |p: Value| SmartFilter { command: EXTRUDE.into(), params: p, blend: photocraft_doc::BlendMode::Normal, opacity: 1.0, visible: true };
        assert_eq!(settings(&lit(&doc, &stage(Value::Null)).params).light, 33.0);
        assert_eq!(settings(&lit(&doc, &stage(json!({"useGlobalLight": false, "lightAngle": 70}))).params).light, 70.0);
    }

    #[test]
    fn a_new_extrude_is_sized_by_its_layer() {
        let mut p = json!({"depth": 12}).as_object().cloned().unwrap();
        settle(&mut p, Rect::new(0, 0, 1000, 1000), Rect::new(400, 100, 600, 200));
        assert_eq!((p["depth"].clone(), p["pointX"].clone(), p["pointY"].clone()), (json!(12), json!(0.5), json!(0.3)));
    }
}

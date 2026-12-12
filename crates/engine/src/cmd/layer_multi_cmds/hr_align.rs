//! fork(vector-panels): Vector's Align panel on Photo's layers (UPSTREAM.md › Align panel like Vector's). Align
//! Objects, Distribute Objects and Distribute Spacing, each aligning to the selection, a key object
//! or the artboard, with an exact spacing when there is a key object. Works on the selected layers
//! (a shape inside a Vector layer is a layer of its own, so it aligns alone). Upstream's
//! `layer.align.*` / `layer.distribute.*` stay as they are.

use super::damage::align_bounds;
use super::moves::{move_layers, with_links};
use super::selection::{selected, top_level};
use super::{Document, EngineError, LayerId, Rect, Result, Session, Value, bad, json};
use crate::commands::CommandSpec;

const ALIGN: &str = "align.objects";
const DISTRIBUTE: &str = "align.distribute";
const SPACING: &str = "align.distributeSpacing";

/// Largest spacing accepted (px).
const MAX_SPACING: f64 = 1_000_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Start,
    Center,
    End,
}

/// One axis edge: `vertical` is the y axis.
#[derive(Clone, Copy, Debug)]
struct Edge {
    vertical: bool,
    side: Side,
}

impl Edge {
    fn lo_hi(self, r: &Rect) -> (f64, f64) {
        if self.vertical { (f64::from(r.y0), f64::from(r.y1)) } else { (f64::from(r.x0), f64::from(r.x1)) }
    }
    fn value(self, r: &Rect) -> f64 {
        let (a, b) = self.lo_hi(r);
        match self.side {
            Side::Start => a,
            Side::Center => (a + b) / 2.0,
            Side::End => b,
        }
    }
    /// The edge value of a rect of `r`'s size placed flush against `lo` (start) or `hi` (end).
    fn flush(self, r: &Rect, at: f64, end: bool) -> f64 {
        let (a, b) = self.lo_hi(r);
        let lo = if end { at - (b - a) } else { at };
        lo + (self.value(r) - a)
    }
    fn delta(self, d: f64) -> (i32, i32) {
        let d = d.round().clamp(-1.0e9, 1.0e9) as i32;
        if self.vertical { (0, d) } else { (d, 0) }
    }
}

/// `{horizontal: left|center|right}` and/or `{vertical: top|center|bottom}`.
fn edges(cmd: &str, p: &Value) -> Result<Vec<Edge>> {
    let mut out = Vec::new();
    if let Some(v) = p.get("horizontal") {
        let side = match v.as_str() {
            Some("left") => Side::Start,
            Some("center") => Side::Center,
            Some("right") => Side::End,
            _ => return Err(bad(cmd, "`horizontal` must be left, center or right")),
        };
        out.push(Edge { vertical: false, side });
    }
    if let Some(v) = p.get("vertical") {
        let side = match v.as_str() {
            Some("top") => Side::Start,
            Some("center") => Side::Center,
            Some("bottom") => Side::End,
            _ => return Err(bad(cmd, "`vertical` must be top, center or bottom")),
        };
        out.push(Edge { vertical: true, side });
    }
    if out.is_empty() {
        return Err(bad(cmd, "give `horizontal` or `vertical`"));
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum To {
    Selection,
    Key(LayerId),
    Artboard,
}

fn to_param(cmd: &str, p: &Value, items: &[(LayerId, Rect)]) -> Result<To> {
    match p.get("to").and_then(Value::as_str).unwrap_or("selection") {
        "selection" => Ok(To::Selection),
        "artboard" => Ok(To::Artboard),
        "key" => {
            let key = p.get("key").and_then(Value::as_u64).map(LayerId).ok_or_else(|| bad(cmd, "`to: key` needs `key`, a selected layer id"))?;
            if items.iter().any(|(id, _)| *id == key) { Ok(To::Key(key)) } else { Err(bad(cmd, "the key object must be one of the selected layers")) }
        }
        other => Err(bad(cmd, format!("`to` must be selection, key or artboard, not `{other}`"))),
    }
}

fn spacing_param(cmd: &str, p: &Value) -> Result<Option<f64>> {
    match p.get("spacing") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|v| v.is_finite() && v.abs() <= MAX_SPACING).map(Some).ok_or_else(|| bad(cmd, "`spacing` must be a number of pixels")),
    }
}

/// Selected top-level layers that have content bounds, bottom to top.
fn items(doc: &Document, sel: &[LayerId]) -> Vec<(LayerId, Rect)> {
    top_level(doc, sel).into_iter().filter_map(|id| Some((id, align_bounds(doc.layer(id)?, doc.bounds(), doc.pixel_format().sample)?))).collect()
}

/// The artboard holding the first item, else the canvas.
fn board(doc: &Document, items: &[(LayerId, Rect)]) -> Rect {
    items
        .first()
        .and_then(|(id, _)| doc.artboard_of(*id).filter(|b| b != id))
        .and_then(|b| doc.layer(b)?.artboard().map(|a| a.rect))
        .unwrap_or_else(|| doc.bounds())
}

/// Applies `moves` (one per item, linked layers follow) in one History step named `label`.
fn apply(s: &mut Session, label: &str, plan: impl FnOnce(&Document, &[(LayerId, Rect)]) -> Result<Vec<(LayerId, i32, i32)>>) -> Result<Value> {
    let sel = selected(s);
    let before = s.active().ok_or(EngineError::NoDocument)?.doc.clone();
    let moved = s.edit(label, |doc, _| {
        let items = items(doc, &sel);
        if items.is_empty() {
            return Err(EngineError::Other("the selected layers have no content to align".into()));
        }
        let moves = plan(doc, &items)?;
        let mut out: Vec<(LayerId, i32, i32)> = Vec::new();
        for (id, dx, dy) in moves {
            for l in with_links(doc, &[id]) {
                if !out.iter().any(|o| o.0 == l) {
                    out.push((l, dx, dy));
                }
            }
        }
        let ids: Vec<LayerId> = out.iter().map(|m| m.0).collect();
        let keep = top_level(doc, &ids);
        out.retain(|m| keep.contains(&m.0));
        move_layers(doc, &before, &out)?;
        Ok(out.iter().filter(|m| m.1 != 0 || m.2 != 0).count())
    })?;
    Ok(json!({"moved": moved}))
}

fn align(s: &mut Session, p: &Value) -> Result<Value> {
    let edges = edges(ALIGN, p)?;
    let p = p.clone();
    apply(s, "Align", move |doc, items| {
        let to = to_param(ALIGN, &p, items)?;
        // One object aligns to the artboard, as in Vector and Illustrator.
        let target = match to {
            To::Key(key) => items.iter().find(|(id, _)| *id == key).map(|(_, r)| *r).unwrap_or(Rect::EMPTY),
            To::Artboard => board(doc, items),
            To::Selection if items.len() == 1 => board(doc, items),
            To::Selection => items.iter().fold(Rect::EMPTY, |a, (_, b)| a.union(b)),
        };
        if target.is_empty() {
            return Err(EngineError::Other("nothing to align to".into()));
        }
        Ok(items
            .iter()
            .filter(|(id, _)| to != To::Key(*id))
            .map(|(id, r)| {
                let (mut dx, mut dy) = (0, 0);
                for e in &edges {
                    let (x, y) = e.delta(e.value(&target) - e.value(r));
                    dx += x;
                    dy += y;
                }
                (*id, dx, dy)
            })
            .collect())
    })
}

fn distribute(s: &mut Session, p: &Value) -> Result<Value> {
    let edges = edges(DISTRIBUTE, p)?;
    let spacing = spacing_param(DISTRIBUTE, p)?;
    let p = p.clone();
    apply(s, "Distribute", move |doc, items| {
        let to = to_param(DISTRIBUTE, &p, items)?;
        let n = items.len();
        let mut moves: Vec<(LayerId, i32, i32)> = items.iter().map(|(id, _)| (*id, 0, 0)).collect();
        for e in &edges {
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|a, b| e.value(&items[*a].1).total_cmp(&e.value(&items[*b].1)));
            let want: Vec<f64> = match (to, spacing) {
                // From the key object, its edges `spacing` apart.
                (To::Key(key), Some(g)) => {
                    let k = order.iter().position(|i| items[*i].0 == key).unwrap_or(0);
                    let base = e.value(&items[order[k]].1);
                    (0..n).map(|j| base + (j as f64 - k as f64) * g).collect()
                }
                (To::Artboard, _) if n >= 2 => {
                    let b = board(doc, items);
                    let (lo, hi) = e.lo_hi(&b);
                    let first = e.flush(&items[order[0]].1, lo, false);
                    let last = e.flush(&items[order[n - 1]].1, hi, true);
                    (0..n).map(|j| first + (last - first) * j as f64 / (n - 1) as f64).collect()
                }
                _ if n >= 3 => {
                    let first = e.value(&items[order[0]].1);
                    let last = e.value(&items[order[n - 1]].1);
                    (0..n).map(|j| first + (last - first) * j as f64 / (n - 1) as f64).collect()
                }
                _ => return Err(EngineError::Other("distributing needs three or more layers, or a key object with a spacing".into())),
            };
            for (j, i) in order.iter().enumerate() {
                let (dx, dy) = e.delta(want[j] - e.value(&items[*i].1));
                moves[*i].1 += dx;
                moves[*i].2 += dy;
            }
        }
        Ok(moves)
    })
}

fn distribute_spacing(s: &mut Session, p: &Value) -> Result<Value> {
    let vertical = match p.get("axis").and_then(Value::as_str) {
        Some("vertical") => true,
        Some("horizontal") => false,
        _ => return Err(bad(SPACING, "`axis` must be horizontal or vertical")),
    };
    let spacing = spacing_param(SPACING, p)?;
    let p = p.clone();
    apply(s, "Distribute Spacing", move |doc, items| {
        let to = to_param(SPACING, &p, items)?;
        let e = Edge { vertical, side: Side::Start };
        let n = items.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|a, b| {
            let (a0, a1) = e.lo_hi(&items[*a].1);
            let (b0, b1) = e.lo_hi(&items[*b].1);
            (a0 + a1).total_cmp(&(b0 + b1))
        });
        let size = |i: usize| {
            let (a, b) = e.lo_hi(&items[i].1);
            b - a
        };
        let mut start = vec![0.0; n];
        match (to, spacing) {
            (To::Key(key), Some(g)) => {
                // The key object stays; the others line up `g` apart on both sides of it.
                let k = order.iter().position(|i| items[*i].0 == key).unwrap_or(0);
                start[k] = e.lo_hi(&items[order[k]].1).0;
                for j in k + 1..n {
                    start[j] = start[j - 1] + size(order[j - 1]) + g;
                }
                for j in (0..k).rev() {
                    start[j] = start[j + 1] - g - size(order[j]);
                }
            }
            _ => {
                let (lo, hi) = match to {
                    To::Artboard if n >= 2 => e.lo_hi(&board(doc, items)),
                    _ if n >= 3 => (e.lo_hi(&items[order[0]].1).0, e.lo_hi(&items[order[n - 1]].1).1),
                    _ => return Err(EngineError::Other("distributing needs three or more layers, or a key object with a spacing".into())),
                };
                let total: f64 = order.iter().map(|i| size(*i)).sum();
                let gap = (hi - lo - total) / (n - 1) as f64;
                let mut cursor = lo;
                for j in 0..n {
                    start[j] = cursor;
                    cursor += size(order[j]) + gap;
                }
            }
        }
        Ok(order
            .iter()
            .enumerate()
            .map(|(j, i)| {
                let (dx, dy) = e.delta(start[j] - e.lo_hi(&items[*i].1).0);
                (items[*i].0, dx, dy)
            })
            .collect())
    })
}

fn can_align(s: &Session) -> std::result::Result<(), String> {
    if selected(s).is_empty() { Err("no layer selected".into()) } else { Ok(()) }
}

fn can_distribute(s: &Session) -> std::result::Result<(), String> {
    if selected(s).len() >= 2 { Ok(()) } else { Err("select two or more layers".into()) }
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: ALIGN,
            label: "Align Objects",
            menu: &[],
            shortcut: None,
            params: r#"{"horizontal":"left|center|right"?,"vertical":"top|center|bottom"?,"to":"selection|key|artboard"="selection","key":layerId?} (Vector's Align Objects; one layer aligns to its artboard or the canvas)"#,
            enabled: can_align,
            run: align,
            journal: true,
        },
        CommandSpec {
            id: DISTRIBUTE,
            label: "Distribute Objects",
            menu: &[],
            shortcut: None,
            params: r#"{"horizontal":"left|center|right"?,"vertical":"top|center|bottom"?,"to":"selection|key|artboard","key":layerId?,"spacing":px?} (Vector's Distribute Objects; with a key object and spacing, edges that far apart from the key)"#,
            enabled: can_distribute,
            run: distribute,
            journal: true,
        },
        CommandSpec {
            id: SPACING,
            label: "Distribute Spacing",
            menu: &[],
            shortcut: None,
            params: r#"{"axis":"horizontal|vertical","to":"selection|key|artboard","key":layerId?,"spacing":px?} (Vector's Distribute Spacing: equal gaps, or exactly `spacing` from the key object)"#,
            enabled: can_distribute,
            run: distribute_spacing,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn three() -> (Session, Vec<u64>) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 400, "height": 200, "background": "white"})).unwrap();
        let mut ids = Vec::new();
        for (x, w) in [(10, 20), (100, 40), (300, 30)] {
            ids.push(s.execute("shape.create", json!({"rect": [x, 50, w, 20], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
        }
        s.execute("layer.select", json!({"layer": ids[0]})).unwrap();
        for id in &ids[1..] {
            s.execute("layer.select", json!({"layer": id, "mode": "add"})).unwrap();
        }
        (s, ids)
    }

    fn x0(s: &Session, id: u64) -> i32 {
        let d = s.active().unwrap();
        let l = d.doc.layer(photocraft_doc::LayerId(id)).unwrap();
        super::align_bounds(l, d.doc.bounds(), d.doc.pixel_format().sample).unwrap().x0
    }

    #[test]
    fn key_object_stays_and_spacing_is_exact() {
        let (mut s, ids) = three();
        s.execute("align.distributeSpacing", json!({"axis": "horizontal", "to": "key", "key": ids[1], "spacing": 5})).unwrap();
        assert_eq!(x0(&s, ids[1]), 100, "the key stays");
        assert_eq!(x0(&s, ids[0]), 100 - 5 - 20);
        assert_eq!(x0(&s, ids[2]), 100 + 40 + 5);
    }

    #[test]
    fn align_left_to_key() {
        let (mut s, ids) = three();
        s.execute("align.objects", json!({"horizontal": "left", "to": "key", "key": ids[2]})).unwrap();
        assert!(ids.iter().all(|id| x0(&s, *id) == 300));
    }

    #[test]
    fn bad_params_are_errors() {
        let (mut s, _) = three();
        for (cmd, p) in [
            ("align.objects", json!({})),
            ("align.objects", json!({"horizontal": "up"})),
            ("align.objects", json!({"horizontal": "left", "to": "key"})),
            ("align.objects", json!({"horizontal": "left", "to": "key", "key": 999_999})),
            ("align.distribute", json!({"vertical": "top", "spacing": "x"})),
            ("align.distributeSpacing", json!({"axis": 3})),
        ] {
            assert!(s.execute(cmd, p.clone()).is_err(), "{cmd} {p}");
        }
    }
}

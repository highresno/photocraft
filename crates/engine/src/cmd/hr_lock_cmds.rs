//! fork(locks): Unlock All Layers and Lock Others (UPSTREAM.md › Locked layers stay locked), as in
//! Illustrator: Unlock All frees every layer at once; Lock Others (⌥-click a row's padlock) locks
//! every layer but the one clicked, or frees them again when they all are.

use photocraft_doc::{Document, LayerId, LayerPath};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const UNLOCK_ALL: &str = "layer.unlockAll";
pub const LOCK_OTHERS: &str = "layer.lockOthers";

fn has_layers(s: &Session) -> std::result::Result<(), String> {
    let st = s.active().ok_or("no document open")?;
    if st.doc.layers.is_empty() { Err("no layers".into()) } else { Ok(()) }
}

/// Every layer loses its locks. The Background keeps the position and transparency locks that make
/// it the Background (the padlock on its row turns it into a normal layer).
fn unlock_all(s: &mut Session, _p: &Value) -> Result<Value> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let background = st.doc.background().map(|b| b.id);
    let paths: Vec<LayerPath> =
        st.doc.walk().into_iter().filter(|(_, _, l)| unlocked(l.locks, background == Some(l.id)) != l.locks).map(|(p, _, _)| p).collect();
    if !paths.is_empty() {
        s.edit("Unlock All Layers", |doc, _| {
            let bg = doc.background().map(|b| b.id);
            for path in &paths {
                if let Some(l) = doc.layer_at_mut(path) {
                    l.locks = unlocked(l.locks, bg == Some(l.id));
                }
            }
            Ok(())
        })?;
    }
    Ok(json!({"layers": paths.len()}))
}

fn unlocked(locks: photocraft_doc::Locks, background: bool) -> photocraft_doc::Locks {
    if background {
        photocraft_doc::Locks { transparency: locks.transparency, position: locks.position, ..Default::default() }
    } else {
        photocraft_doc::Locks::default()
    }
}

/// The layers Lock Others locks for `id`: its siblings and the siblings of every group around it.
/// Locking a group covers what is inside it, so nothing deeper needs its own lock.
fn others(doc: &Document, id: LayerId) -> Option<Vec<LayerPath>> {
    let path = doc.path_of(id)?;
    let mut out = Vec::new();
    for depth in 0..path.len() {
        let own = path.get(depth).copied()?;
        let siblings = match depth {
            0 => doc.layers.len(),
            _ => doc.layer_at(path.get(..depth)?)?.children().map_or(0, <[_]>::len),
        };
        for i in (0..siblings).filter(|i| *i != own) {
            let mut p: LayerPath = path.get(..depth)?.to_vec();
            p.push(i);
            out.push(p);
        }
    }
    Some(out)
}

/// Lock Others: every other layer gets Lock All, or loses it when all of them have it already.
fn lock_others(s: &mut Session, p: &Value) -> Result<Value> {
    let id = crate::commands::layer_param(s, p)?;
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let paths = others(&st.doc, id).ok_or(EngineError::NoLayer(id))?;
    if paths.is_empty() {
        return Ok(json!({"locked": false, "layers": 0}));
    }
    let lock = !paths.iter().all(|p| st.doc.layer_at(p).is_some_and(|l| l.locks.all));
    s.edit(if lock { "Lock Others" } else { "Unlock Others" }, |doc, _| {
        for path in &paths {
            if let Some(l) = doc.layer_at_mut(path) {
                l.locks.all = lock;
            }
        }
        Ok(())
    })?;
    Ok(json!({"locked": lock, "layers": paths.len()}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: UNLOCK_ALL,
            label: "Unlock All Layers",
            menu: &[],
            shortcut: None,
            params: "{} (every layer loses its locks; the Background stays the Background)",
            enabled: has_layers,
            run: unlock_all,
            journal: true,
        },
        CommandSpec {
            id: LOCK_OTHERS,
            label: "Lock Others",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id|name?} (no layer: the active one) → {locked, layers}. Locks every other layer, or unlocks them when all are locked."#,
            enabled: has_layers,
            run: lock_others,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use photocraft_doc::{Layer, LayerId};
    use serde_json::json;

    use crate::Session;

    /// A white Background, a group "G" holding "A" and "B", and "C" on top.
    fn session() -> (Session, [LayerId; 4]) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 8, "height": 8, "background": "white"})).unwrap();
        let ids = s
            .edit("Fixture", |doc, _| {
                let f = doc.pixel_format();
                let (a, b, c) = (Layer::raster("A", f), Layer::raster("B", f), Layer::raster("C", f));
                let ids = [a.id, b.id, c.id];
                let g = Layer::group("G", vec![a, b]);
                let gid = g.id;
                doc.layers.push(g);
                doc.layers.push(c);
                Ok([ids[0], ids[1], ids[2], gid])
            })
            .unwrap();
        (s, ids)
    }

    fn locked(s: &Session, id: LayerId) -> bool {
        s.active().unwrap().doc.layer(id).unwrap().locks.all
    }

    #[test]
    fn lock_others_locks_siblings_and_toggles_back() {
        let (mut s, [a, b, c, g]) = session();
        s.execute("layer.lockOthers", json!({"layer": a.0})).unwrap();
        assert!(locked(&s, b) && locked(&s, c), "siblings at every level");
        assert!(!locked(&s, a) && !locked(&s, g), "the layer and the group around it stay free");
        s.execute("layer.lockOthers", json!({"layer": a.0})).unwrap();
        assert!(!locked(&s, b) && !locked(&s, c));
    }

    #[test]
    fn unlock_all_frees_layers_and_keeps_the_background() {
        let (mut s, [a, _, c, _]) = session();
        s.execute("layer.lockOthers", json!({"layer": a.0})).unwrap();
        s.execute("layer.unlockAll", json!({})).unwrap();
        let d = &s.active().unwrap().doc;
        assert!(!d.layer(c).unwrap().locks.any());
        assert!(d.background().is_some(), "the Background is still the Background");
    }

    #[test]
    fn bad_params_are_errors() {
        let (mut s, _) = session();
        assert!(s.execute("layer.lockOthers", json!({"layer": 999_999})).is_err());
    }
}

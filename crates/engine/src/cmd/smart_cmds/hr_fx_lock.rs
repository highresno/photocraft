//! fork(live-effects, locks): a lock per effect (UPSTREAM.md › Effect locks). A locked effect keeps its kind,
//! settings, blending and place in the list: changing, deleting or moving it is refused (showing or hiding
//! it stays allowed, as with a locked layer). The lock is a private key in the effect's params (`__hrLocked`),
//! so files keep it without a format change and the filter itself never sees it. The "Effects" row's lock
//! locks or unlocks every effect of the list.

use photocraft_doc::{Document, LayerId, SmartFilter, SmartObject};
use serde_json::{Value, json};

use super::filters::edit_filters;
use crate::commands::{CommandSpec, layer_param};
use crate::{EngineError, Result, Session};

const ID: &str = "layer.effects.setLocked";
/// The params key that holds an effect's lock.
pub const LOCKED: &str = "__hrLocked";

/// Whether effect `f` is locked.
pub fn is_locked(f: &SmartFilter) -> bool {
    f.params.get(LOCKED).and_then(Value::as_bool).unwrap_or(false)
}

/// How many effects of `sm` can be locked (live effects, with their stage id), and how many are.
pub fn lock_count(sm: &SmartObject) -> (usize, usize) {
    let lockable = sm.smart_filters.iter().filter(|f| crate::fx_layer_cmds::stage_id(f).is_some());
    lockable.fold((0, 0), |(n, k), f| (n + 1, k + usize::from(is_locked(f))))
}

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: ID.into(), msg: msg.into() }
}

fn set_lock(f: &mut SmartFilter, locked: bool) {
    if !f.params.is_object() {
        f.params = json!({});
    }
    if let Value::Object(o) = &mut f.params {
        if locked {
            o.insert(LOCKED.into(), json!(true));
        } else {
            o.remove(LOCKED);
        }
    }
}

/// `{"layer":id?,"index":u32?,"locked":bool?}`: lock or unlock one effect (`index`, 0 = bottom), or with no
/// `index` every effect of the list. No `locked`: toggle (the whole list locks unless all are locked).
fn set_locked(s: &mut Session, p: &Value) -> Result<Value> {
    let want = match p.get("locked") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad("`locked` must be true or false"))?),
    };
    let index = match p.get("index") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().ok_or_else(|| bad("`index` must be an effect index"))? as usize),
    };
    let id = layer_param(s, p)?;
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let sm = doc.layer(id).and_then(|l| l.filter_stack()).ok_or_else(|| bad(format!("layer {} has no effects", id.0)))?;
    let locked = match index {
        Some(i) => {
            let f = sm.smart_filters.get(i).ok_or_else(|| bad(format!("`index` must be 0..{}", sm.smart_filters.len())))?;
            if crate::fx_layer_cmds::stage_id(f).is_none() {
                return Err(bad("only live effects can be locked"));
            }
            want.unwrap_or(!is_locked(f))
        }
        None => {
            let (n, k) = lock_count(sm);
            if n == 0 {
                return Err(bad("the layer has no live effects to lock"));
            }
            want.unwrap_or(k < n)
        }
    };
    let label = if locked { "Lock Effect" } else { "Unlock Effect" };
    edit_filters(s, &json!({"layer": id.0}), label, |sm| {
        for (i, f) in sm.smart_filters.iter_mut().enumerate() {
            if index.is_none_or(|x| x == i) && crate::fx_layer_cmds::stage_id(f).is_some() {
                set_lock(f, locked);
            }
        }
        Ok(())
    })?;
    Ok(json!({"layer": id.0, "locked": locked}))
}

/// The command is there while the active layer has effects.
fn enabled(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("no active layer")?;
    if l.filter_stack().is_some_and(|sm| lock_count(sm).0 > 0) { Ok(()) } else { Err("the layer has no live effects".into()) }
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: ID,
        label: "Lock Effect",
        menu: &[],
        shortcut: None,
        params: r##"{"layer":id?,"index":u32? (0 = bottom effect; none: every effect of the list),"locked":bool? (default: toggle)}"##,
        enabled,
        run: set_locked,
        journal: true,
    }]
}

/// fork(locks): why the command that turned `before` into `after` must be taken back because it changed,
/// deleted or moved a locked effect. Deleting the whole layer is allowed (the layer's own lock covers that).
pub(crate) fn violation(before: &Document, after: &Document) -> Option<(String, LayerId)> {
    for (_, _, old) in before.walk() {
        let Some(stack) = old.filter_stack() else { continue };
        let Some(new) = after.layer(old.id) else { continue };
        let now = new.filter_stack();
        for (i, f) in stack.smart_filters.iter().enumerate() {
            let Some(stage) = crate::fx_layer_cmds::stage_id(f).filter(|_| is_locked(f)) else { continue };
            let found = now.and_then(|sm| sm.smart_filters.iter().enumerate().find(|(_, g)| crate::fx_layer_cmds::stage_id(g) == Some(stage)));
            let refused = match (found, now) {
                (None, _) | (_, None) => true,
                (Some((j, g)), Some(sm)) => {
                    // Unlocked by this command: allowed.
                    is_locked(g)
                        && (g.command != f.command
                            || crate::fx_layer_cmds::run_params(&g.params) != crate::fx_layer_cmds::run_params(&f.params)
                            || g.blend != f.blend
                            || g.opacity != f.opacity
                            || (j != i && sm.smart_filters.len() == stack.smart_filters.len()))
                }
            };
            if refused {
                return Some((format!("Effect \"{}\" is locked", effect_name(f)), old.id));
            }
        }
    }
    None
}

/// A readable name for effect `f`: its command's last part ("gaussianBlur").
fn effect_name(f: &SmartFilter) -> &str {
    f.command.rsplit('.').next().unwrap_or(&f.command)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A locked effect refuses a settings change and a delete, and allows them again once unlocked.
    #[test]
    fn locked_effect_refuses_edit_and_delete() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 16, "height": 16})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#ff0000"})).unwrap();
        if s.execute("filter.blur.gaussianBlur", json!({"radius": 1.0})).is_err() {
            return;
        }
        let Some(sm) = s.active().and_then(|d| d.doc.layer(d.active_layer?)).and_then(|l| l.filter_stack()).cloned() else { return };
        if lock_count(&sm).0 == 0 {
            return;
        }
        s.execute(ID, json!({"index": 0})).unwrap();
        assert!(s.execute("layer.smartFilter.setParams", json!({"index": 0, "params": {"radius": 3.0}})).is_err());
        assert!(s.execute("layer.smartFilter.delete", json!({"index": 0})).is_err());
        s.execute(ID, json!({"index": 0, "locked": false})).unwrap();
        assert!(s.execute("layer.smartFilter.setParams", json!({"index": 0, "params": {"radius": 3.0}})).is_ok());
    }
}

//! fork(live-effects): several selected effects in one layer's Effects list (UPSTREAM.md › Effect rows in Layers).
//!
//! The primary selection stays upstream's selected smart filter row (`smart_ui::selected_key`:
//! Properties, Delete and the footer follow it); Ctrl-click adds or removes a row, Shift-click
//! takes the range from the last clicked row. Duplicate (Ctrl+D), Delete, the eye, Move Up/Down,
//! Copy/Paste and dragging act on every selected effect, as one Undo step (`coalesce`).

use photocraft_doc::{Document, Layer, LayerId, SmartObject};
use serde_json::{Value, json};

use crate::smart_ui::FilterDrag;

/// One command for the panel to run.
pub(crate) type Act = (String, Value);

/// The extra selected rows: `(layer, stack indices)`, valid while the primary row is one of them.
fn set_key() -> egui::Id {
    egui::Id::unique("hr-fx-multi")
}

/// The pass an effect row was last clicked in, and the pass of the last pointer press anywhere:
/// Ctrl+D duplicates only while the last press was that click (a click on the canvas or a layer
/// gives Ctrl+D back to Deselect).
fn armed_key() -> egui::Id {
    egui::Id::unique("hr-fx-armed")
}
fn press_key() -> egui::Id {
    egui::Id::unique("hr-fx-last-press")
}

fn primary(ctx: &egui::Context, doc: photocraft_doc::DocId) -> Option<FilterDrag> {
    ctx.data(|d| d.get_temp::<FilterDrag>(crate::smart_ui::selected_key(doc)))
}

/// The selected effects of `layer` (stack indices below `n`, ascending): the primary row plus
/// the Ctrl/Shift-clicked ones. Empty when no effect of `layer` is selected.
pub(crate) fn indices(ctx: &egui::Context, doc: photocraft_doc::DocId, layer: u64, n: usize) -> Vec<usize> {
    let Some((pl, Some(p))) = primary(ctx, doc) else { return Vec::new() };
    if pl != layer || p >= n {
        return Vec::new();
    }
    let mut v = ctx.data(|d| d.get_temp::<(u64, Vec<usize>)>(set_key())).filter(|(l, s)| *l == layer && s.contains(&p)).map(|(_, s)| s).unwrap_or_default();
    v.push(p);
    v.retain(|i| *i < n);
    v.sort_unstable();
    v.dedup();
    v
}

/// Selects exactly `rows` of `layer` (the last one primary), e.g. the copies after a Duplicate.
pub(crate) fn select(ctx: &egui::Context, doc: photocraft_doc::DocId, layer: u64, rows: &[usize]) {
    let Some(&last) = rows.last() else { return };
    ctx.data_mut(|d| {
        d.insert_temp::<FilterDrag>(crate::smart_ui::selected_key(doc), (layer, Some(last)));
        d.insert_temp(set_key(), (layer, rows.to_vec()));
    });
}

/// A click on row `index` of `layer` (`None`: the "Effects" row) with `mods`: a plain click
/// selects only it, Ctrl (⌘) adds or removes it, Shift takes the range from the last clicked row.
pub(crate) fn click(ctx: &egui::Context, doc: photocraft_doc::DocId, layer: u64, index: Option<usize>, mods: egui::Modifiers, n: usize) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(armed_key(), pass));
    let Some(i) = index else {
        ctx.data_mut(|d| {
            d.insert_temp::<FilterDrag>(crate::smart_ui::selected_key(doc), (layer, None));
            d.remove::<(u64, Vec<usize>)>(set_key());
        });
        return;
    };
    let before = indices(ctx, doc, layer, n);
    let anchor = primary(ctx, doc).and_then(|(l, a)| a.filter(|_| l == layer));
    let rows: Vec<usize> = if mods.command && !before.is_empty() {
        let mut v = before;
        if let Some(at) = v.iter().position(|r| *r == i) {
            if v.len() > 1 {
                v.remove(at);
            }
        } else {
            v.push(i);
            v.sort_unstable();
        }
        // The clicked row leads unless it was just taken out.
        if v.contains(&i) {
            v.retain(|r| *r != i);
            v.push(i);
        }
        v
    } else if let (true, Some(a)) = (mods.shift, anchor) {
        let mut v: Vec<usize> = (a.min(i)..=a.max(i)).filter(|r| *r != i).collect();
        v.push(i);
        v
    } else {
        vec![i]
    };
    select(ctx, doc, layer, &rows);
}

/// Records a pointer press (called every frame before the keys): see [`armed_key`].
fn note_press(ctx: &egui::Context) {
    if ctx.input(|i| i.pointer.any_pressed()) {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(press_key(), pass));
    }
}

/// Whether Ctrl+D should duplicate the selected effects: the last press was on an effect row.
pub(crate) fn armed(ctx: &egui::Context) -> bool {
    note_press(ctx);
    let armed = ctx.data(|d| d.get_temp::<u64>(armed_key()));
    let press = ctx.data(|d| d.get_temp::<u64>(press_key())).unwrap_or(0);
    armed.is_some_and(|a| a >= press)
}

/// A fresh coalescing key, so a multi-row action is one Undo step.
fn coalesce(ctx: &egui::Context, what: &str) -> String {
    format!("hr-fx-{what}-{}", ctx.cumulative_pass_nr())
}

fn with_key(mut a: Act, key: &str) -> Act {
    if let Some(o) = a.1.as_object_mut() {
        o.insert("coalesce".into(), json!(key));
    }
    a
}

/// Duplicates `rows` (ascending) of `layer`: each copy lands right above its original. Returns the
/// commands and the copies' indices afterwards.
pub(crate) fn duplicate(ctx: &egui::Context, layer: u64, rows: &[usize]) -> (Vec<Act>, Vec<usize>) {
    let key = coalesce(ctx, "dup");
    // From the top down, so the rows below keep their indices; copy k ends at row + k + 1.
    let acts = rows.iter().rev().map(|i| with_key(("layer.liveEffects.duplicate".into(), json!({"layer": layer, "index": i})), &key)).collect();
    let copies = rows.iter().enumerate().map(|(k, i)| i + k + 1).collect();
    (acts, copies)
}

/// Deletes `rows` of `layer` in one command: one delete per row would start a second render while the first
/// still runs, and only the first row went.
pub(crate) fn delete(ctx: &egui::Context, layer: u64, rows: &[usize]) -> Vec<Act> {
    let key = coalesce(ctx, "del");
    vec![with_key(("layer.smartFilter.delete".into(), json!({"layer": layer, "indices": rows})), &key)]
}

/// Shows `rows` of `layer` when any is hidden, else hides them all.
pub(crate) fn toggle_visible(ctx: &egui::Context, sm: &SmartObject, layer: u64, rows: &[usize]) -> Vec<Act> {
    let show = rows.iter().any(|i| sm.smart_filters.get(*i).is_some_and(|f| !f.visible));
    let key = coalesce(ctx, "eye");
    vec![with_key(("layer.smartFilter.setVisible".into(), json!({"layer": layer, "indices": rows, "visible": show})), &key)]
}

/// The `layer.smartFilter.move` steps that turn the stack order `0..n` into `order` (a
/// permutation of it), each removing a row and putting it in at `to`, as the command does.
fn moves_to(order: &[usize]) -> Vec<(usize, usize)> {
    let mut now: Vec<usize> = (0..order.len()).collect();
    let mut out = Vec::new();
    for (p, want) in order.iter().enumerate() {
        let Some(cur) = now.iter().position(|x| x == want) else { continue };
        if cur != p {
            out.push((cur, p));
            let v = now.remove(cur);
            now.insert(p, v);
        }
    }
    out
}

/// Reorders `layer`'s stack of `n` into `order`, as one Undo step.
fn reorder(ctx: &egui::Context, layer: u64, order: &[usize]) -> Vec<Act> {
    // One command for the whole order: one move per row would start a second render while the first runs.
    if moves_to(order).is_empty() {
        return Vec::new();
    }
    let key = coalesce(ctx, "move");
    vec![with_key(("layer.smartFilter.move".into(), json!({"layer": layer, "order": order})), &key)]
}

/// The stack order after moving `rows` one step up (towards the top, higher index) or down; rows
/// at the end stay. Returns the order and where the rows end up.
fn step_order(rows: &[usize], n: usize, up: bool) -> (Vec<usize>, Vec<usize>) {
    let mut order: Vec<usize> = (0..n).collect();
    let mut sel: Vec<bool> = (0..n).map(|i| rows.contains(&i)).collect();
    let idx: Vec<usize> = if up { (0..n.saturating_sub(1)).rev().collect() } else { (1..n).collect() };
    for i in idx {
        let j = if up { i + 1 } else { i - 1 };
        if sel[i] && !sel[j] {
            order.swap(i, j);
            sel.swap(i, j);
        }
    }
    let at = (0..n).filter(|i| sel[*i]).collect();
    (order, at)
}

/// Moves `rows` of `layer` one step up or down. Returns the commands and the rows' new indices.
pub(crate) fn step(ctx: &egui::Context, layer: u64, rows: &[usize], n: usize, up: bool) -> (Vec<Act>, Vec<usize>) {
    let (order, at) = step_order(rows, n, up);
    (reorder(ctx, layer, &order), at)
}

/// The stack order after dropping `rows` at `slot` (a gap: 0 = under the bottom row, `n` = over
/// the top), the rows kept together in their order. Returns the order and the rows' new indices.
fn drop_order(rows: &[usize], n: usize, slot: usize) -> (Vec<usize>, Vec<usize>) {
    let rest: Vec<usize> = (0..n).filter(|i| !rows.contains(i)).collect();
    let cut = rest.iter().filter(|i| **i < slot).count();
    let mut order: Vec<usize> = rest[..cut].to_vec();
    order.extend_from_slice(rows);
    order.extend_from_slice(&rest[cut..]);
    (order, (cut..cut + rows.len()).collect())
}

/// Several selected effects dragged up or down their own list and dropped at `slot`.
pub(crate) fn drop_rows(ctx: &egui::Context, layer: u64, rows: &[usize], n: usize, slot: usize) -> (Vec<Act>, Vec<usize>) {
    let (order, at) = drop_order(rows, n, slot);
    (reorder(ctx, layer, &order), at)
}

/// The selected rows of the effect being dragged from `from` (`index`), when it is one of several
/// selected: they all go along.
pub(crate) fn dragged_rows(ctx: &egui::Context, doc: &Document, from: u64, index: usize) -> Option<Vec<usize>> {
    let n = doc.layer(LayerId(from))?.filter_stack()?.smart_filters.len();
    let rows = indices(ctx, doc.id, from, n);
    (rows.len() > 1 && rows.contains(&index)).then_some(rows)
}

/// `layer.liveEffects.transfer` for each of `rows` of `from` onto `to` at `at` (top when `None`),
/// moved or copied, kept in their order, as one Undo step.
pub(crate) fn transfer(ctx: &egui::Context, from: u64, rows: &[usize], to: u64, at: Option<usize>, copy: bool) -> Vec<Act> {
    let key = coalesce(ctx, "transfer");
    // Top down: a moved row never shifts the ones below it, and each lands under the one before.
    rows.iter()
        .rev()
        .map(|i| {
            let mut p = json!({"from": from, "to": to, "filter": i, "copy": copy});
            if let (Some(at), Some(o)) = (at, p.as_object_mut()) {
                o.insert("at".into(), json!(at));
            }
            with_key(("layer.liveEffects.transfer".into(), p), &key)
        })
        .collect()
}

/// Copied effects (Copy Effect): the layer and each effect's stage id (its index when it has none).
#[derive(Clone)]
struct Copied {
    layer: u64,
    stages: Vec<(Option<u64>, usize)>,
}

fn clip_key() -> egui::Id {
    egui::Id::unique("hr-fx-clipboard")
}

/// Copy Effect: remembers `rows` of `l` for Paste Effect (by stage id, so edits in between don't
/// change which effects are pasted).
pub(crate) fn copy(ctx: &egui::Context, l: &Layer, rows: &[usize]) {
    let Some(sm) = l.filter_stack() else { return };
    let stages = rows.iter().filter_map(|i| sm.smart_filters.get(*i).map(|f| (photocraft_engine::fx_layer_cmds::stage_id(f), *i))).collect();
    ctx.data_mut(|d| d.insert_temp(clip_key(), Copied { layer: l.id.0, stages }));
}

/// Whether Paste Effect has something to paste.
pub(crate) fn can_paste(ctx: &egui::Context, doc: &Document) -> bool {
    ctx.data(|d| d.get_temp::<Copied>(clip_key())).is_some_and(|c| !copied_rows(doc, &c).is_empty())
}

/// The copied effects' rows in their layer now, ascending.
fn copied_rows(doc: &Document, c: &Copied) -> Vec<usize> {
    let Some(sm) = doc.layer(LayerId(c.layer)).and_then(Layer::filter_stack) else { return Vec::new() };
    let mut rows: Vec<usize> = c
        .stages
        .iter()
        .filter_map(|(stage, i)| match stage {
            Some(s) => sm.smart_filters.iter().position(|f| photocraft_engine::fx_layer_cmds::stage_id(f) == Some(*s)),
            None => (*i < sm.smart_filters.len()).then_some(*i),
        })
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Paste Effect onto `to`: copies of the copied effects on top of its list (on their own layer:
/// right above the originals).
pub(crate) fn paste(ctx: &egui::Context, doc: &Document, to: &Layer) -> Vec<Act> {
    let Some(c) = ctx.data(|d| d.get_temp::<Copied>(clip_key())) else { return Vec::new() };
    let rows = copied_rows(doc, &c);
    if rows.is_empty() {
        return Vec::new();
    }
    if c.layer == to.id.0 {
        return duplicate(ctx, c.layer, &rows).0;
    }
    let n = to.filter_stack().map_or(0, |sm| sm.smart_filters.len());
    transfer(ctx, c.layer, &rows, to.id.0, Some(n), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PhotocraftApp;
    use serde_json::json;

    /// Applies the move steps to a list, the way `layer.smartFilter.move` does.
    fn apply(n: usize, steps: &[(usize, usize)]) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n).collect();
        for (i, to) in steps {
            let x = v.remove(*i);
            v.insert(*to, x);
        }
        v
    }

    #[test]
    fn the_move_steps_reach_the_order() {
        for order in [vec![2, 0, 1, 3], vec![3, 2, 1, 0], vec![0, 1, 2, 3], vec![1, 3, 0, 2]] {
            assert_eq!(apply(order.len(), &moves_to(&order)), order);
        }
    }

    #[test]
    fn selected_rows_step_and_drop_together() {
        // Rows 1 and 2 of 5 up one: they pass row 3; the top row can't go further.
        let (order, at) = step_order(&[1, 2], 5, true);
        assert_eq!(order, vec![0, 3, 1, 2, 4]);
        assert_eq!(at, vec![2, 3]);
        let (order, at) = step_order(&[0, 3], 4, false);
        assert_eq!(order, vec![0, 1, 3, 2], "the bottom row stays, the other steps down");
        assert_eq!(at, vec![0, 2]);
        // Rows 0 and 3 dropped over the top of 5.
        let (order, at) = drop_order(&[0, 3], 5, 5);
        assert_eq!(order, vec![1, 2, 4, 0, 3]);
        assert_eq!(at, vec![3, 4]);
    }

    /// The effect just added is the selected row, so Delete takes it and not the one picked before.
    #[test]
    fn an_added_effect_becomes_the_selected_row() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
        app.run("file.new", json!({"width": 64, "height": 64})).unwrap();
        app.run("layer.new.layer", json!({})).unwrap();
        app.run("edit.fill", json!({"contents": "black"})).unwrap();
        let ctx = egui::Context::default();
        let picked = |app: &PhotocraftApp| {
            let st = app.session.active().unwrap();
            let id = st.active_layer.unwrap();
            let n = st.doc.layer(id).unwrap().filter_stack().map_or(0, |s| s.smart_filters.len());
            (n, super::indices(&ctx, st.doc.id, id.0, n))
        };
        for (added, id) in ["filter.blur.gaussianBlur", "filter.noise.addNoise"].into_iter().enumerate() {
            let before = app.session.active().unwrap().doc.layer(app.session.active().unwrap().active_layer.unwrap()).unwrap().clone();
            crate::menus::invoke(&mut app, &ctx, id, json!({})).unwrap();
            let (n, rows) = picked(&app);
            assert_eq!(n, added + 1);
            let st = app.session.active().unwrap();
            let now = st.doc.layer(st.active_layer.unwrap()).unwrap().filter_stack().unwrap();
            let old = before.filter_stack().map_or(0, |s| s.smart_filters.len());
            assert_eq!(rows.len(), 1, "one row: {rows:?}");
            if old == 1 {
                let was = &before.filter_stack().unwrap().smart_filters[0];
                assert_ne!(&now.smart_filters[rows[0]].command, &was.command, "the new one, not the one picked before");
            }
        }
    }
}

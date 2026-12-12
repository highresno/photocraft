//! fork(vector-tools): `path.cut`, Vector's (Illustrator's) Scissors on any path (UPSTREAM.md › Scissors tool).
//! Cuts a path at an anchor, or at a point on a segment (an anchor is added there first): a closed
//! subpath opens there, an open one splits in two (the second part stays in the same component,
//! so a shape keeps drawing as before). One History step.

use photocraft_doc::{Path, PathOp};
use photocraft_vector::edit;
use serde_json::Value;

use super::{edit_path, knot};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, has_doc};
use crate::{Result, Session};

const CMD: &str = "path.cut";

/// Cut `path` at anchor `[s, k]`.
pub(super) fn cut(path: &mut Path, [s, k]: [usize; 2]) -> std::result::Result<(), String> {
    let sp = path.subpaths.get(s).ok_or("no such subpath")?.clone();
    let n = sp.knots.len();
    if k >= n || n < 2 {
        return Err("no such anchor".into());
    }
    if sp.closed {
        // Open at the anchor: it starts and ends the subpath, without a handle on the outside.
        let mut knots: Vec<_> = sp.knots.iter().cycle().skip(k).take(n + 1).cloned().collect();
        if let Some(first) = knots.first_mut() {
            first.in_ctrl = first.anchor;
        }
        if let Some(last) = knots.last_mut() {
            last.out_ctrl = last.anchor;
        }
        if let Some(t) = path.subpaths.get_mut(s) {
            t.knots = knots;
            t.closed = false;
        }
        return Ok(());
    }
    if k == 0 || k + 1 >= n {
        return Err("an open path's end point can't be cut".into());
    }
    let mut a = sp.knots.get(..=k).ok_or("no such anchor")?.to_vec();
    let mut b = sp.knots.get(k..).ok_or("no such anchor")?.to_vec();
    if let Some(last) = a.last_mut() {
        last.out_ctrl = last.anchor;
    }
    if let Some(first) = b.first_mut() {
        first.in_ctrl = first.anchor;
    }
    if let Some(t) = path.subpaths.get_mut(s) {
        t.knots = std::mem::take(&mut a);
    }
    path.subpaths.insert(s + 1, photocraft_doc::Subpath { closed: false, knots: b, op: PathOp::Join });
    Ok(())
}

fn path_cut(s: &mut Session, p: &Value) -> Result<Value> {
    let _linked = crate::cmd::hr_linked::scope(crate::cmd::hr_linked::Mode::Detach); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
    let k = knot(CMD, p)?;
    let t = match p.get("t") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|t| *t > 0.0 && *t < 1.0).ok_or_else(|| bad(CMD, "`t` must be strictly between 0 and 1"))?),
    };
    edit_path(s, CMD, p, "Scissors", |path| {
        let at = match t {
            Some(t) => edit::add_anchor(path, k, t)?,
            None => k,
        };
        cut(path, at)
    })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Scissors",
        menu: &[],
        shortcut: None,
        params: r#"{"subpath":n,"knot":n,"t"?:0..1, target as path.addAnchor} (with `t`: cut on the segment from that knot; else at the knot) → {name,path}"#,
        enabled: has_doc,
        run: path_cut,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use photocraft_doc::{Path, Subpath};

    use super::cut;

    #[test]
    fn cutting_a_closed_square_opens_it_and_an_open_line_splits() {
        let mut p = Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)])], ..Default::default() };
        cut(&mut p, [0, 2]).unwrap();
        assert!(!p.subpaths[0].closed);
        assert_eq!(p.subpaths[0].knots.len(), 5);
        cut(&mut p, [0, 2]).unwrap();
        assert_eq!(p.subpaths.len(), 2);
        assert!(cut(&mut p, [0, 0]).is_err());
    }
}

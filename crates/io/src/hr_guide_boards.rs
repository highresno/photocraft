//! fork(guides-fields-text): which artboard each guide belongs to ⇄ PSD (UPSTREAM.md › Guides and
//! bleed in PSD and PDF).
//!
//! An artboard's `artb` block lists its guides (`guideIndeces`) by their place in image resource
//! 1032. Imagine knows each guide's board (`Guides::hr_boards`), so the lists are written from that
//! and read back into it. A guide with no board is listed by the boards it crosses, as before.

use photocraft_doc::{Document, Guides, LayerId};
use photocraft_geom::Rect;
use photocraft_psd::descriptor::{Value, VersionedDescriptor};

use crate::comps_map::{ARTBOARD_KEYS, guides_in};

const KEY: &str = "guideIndeces";

/// The place in resource 1032 of every guide of `board` (vertical first, as it is written).
fn owned(guides: &Guides, board: LayerId) -> Vec<i32> {
    let all = guides.vertical.iter().map(|p| (true, *p)).chain(guides.horizontal.iter().map(|p| (false, *p)));
    all.enumerate().filter(|(_, (v, p))| guides.board(*v, *p) == Some(board)).map(|(i, _)| i as i32).collect()
}

/// The guides a new `artb` block of `board` lists.
pub(crate) fn listed(guides: &Guides, board: LayerId, rect: Rect) -> Vec<i32> {
    let all: Vec<(bool, f64)> = guides.vertical.iter().map(|p| (true, *p)).chain(guides.horizontal.iter().map(|p| (false, *p))).collect();
    let free = |i: &i32| usize::try_from(*i).ok().and_then(|i| all.get(i)).is_some_and(|(v, p)| guides.board(*v, *p).is_none());
    let mut list = owned(guides, board);
    list.extend(guides_in(guides, rect).into_iter().filter(free));
    list.sort_unstable();
    list
}

fn read(data: &[u8]) -> Option<Vec<i32>> {
    let (vd, _) = VersionedDescriptor::parse_prefix(data).ok()?;
    match vd.descriptor.get(KEY) {
        Some(Value::List(v)) => Some(v.iter().filter_map(|i| if let Value::Integer(i) = i { Some(*i) } else { None }).collect()),
        _ => Some(Vec::new()),
    }
}

/// An imported `artb` block kept for the rest of what it holds, with the board's guides as they are
/// now: a kept list would point at other guides once one was added, removed or reordered. `None`
/// while the list is right.
pub(crate) fn refreshed(guides: &Guides, board: LayerId, data: &[u8]) -> Option<Vec<u8>> {
    let mut stored = read(data)?;
    stored.sort_unstable();
    let now = owned(guides, board);
    if stored == now {
        return None;
    }
    let (mut vd, _) = VersionedDescriptor::parse_prefix(data).ok()?;
    let list = Value::List(now.into_iter().map(Value::Integer).collect());
    match vd.descriptor.items.iter_mut().find(|(k, _)| k.is(KEY)) {
        Some((_, v)) => *v = list,
        None => vd.descriptor = vd.descriptor.with(KEY, list),
    }
    let mut out = vd.to_bytes();
    if out.len() % 2 == 1 {
        out.push(0);
    }
    Some(out)
}

/// Gives each guide of an opened PSD the artboard that lists it. A guide no board or several boards
/// list stays free, and the engine gives it the board it crosses. `resource` is 1032.
pub(crate) fn import(doc: &mut Document, resource: &[u8]) {
    let boards: Vec<(LayerId, Vec<i32>)> = doc
        .layers
        .iter()
        .filter(|l| l.artboard().is_some())
        .filter_map(|l| Some((l.id, read(&l.psd_blocks.iter().find(|(k, _)| ARTBOARD_KEYS.contains(&k))?.1)?)))
        .collect();
    if boards.is_empty() {
        return;
    }
    // `parse_guides` split the resource into two lists, each in the file's order.
    let (mut across, mut down) = (0usize, 0usize);
    for (i, g) in resource.get(16..).unwrap_or_default().as_chunks::<5>().0.iter().enumerate() {
        let vertical = g[4] != 1;
        let at = if vertical { &mut down } else { &mut across };
        let slot = *at;
        *at += 1;
        let mut owners = boards.iter().filter(|(_, list)| i32::try_from(i).is_ok_and(|i| list.contains(&i))).map(|(id, _)| *id);
        let (Some(owner), None) = (owners.next(), owners.next()) else { continue };
        let list = if vertical { &doc.guides.vertical } else { &doc.guides.horizontal };
        let Some(pos) = list.get(slot).copied() else { break };
        if doc.guides.board(vertical, pos).is_none() {
            doc.guides.set_board(vertical, pos, owner);
            continue;
        }
        // Another board's guide has this very position: this one gets its own.
        let list = if vertical { &mut doc.guides.vertical } else { &mut doc.guides.horizontal };
        list.remove(slot);
        let len = list.len();
        let colour = doc.guides.color(vertical, pos);
        let own = doc.guides.hr_place(vertical, pos, owner);
        let list = if vertical { &mut doc.guides.vertical } else { &mut doc.guides.horizontal };
        if list.len() > len {
            list.pop();
        }
        list.insert(slot, own);
        if colour.is_some() {
            doc.guides.set_color(vertical, own, colour);
        }
    }
}

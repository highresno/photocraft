//! fork(live-effects): the Looks library on disk (UPSTREAM.md › Looks).
//!
//! `Documents\Imagine\Looks` (`IMAGINE_LOOKS_DIR` overrides it, for tests), shared by Stable and
//! Experimental and kept through updates. One file per Look, `<folder>\<name>.look`: the Look as
//! `layer.liveEffects.lookJson` gives it plus a small picture (`"thumb"`: width, height and RGBA
//! bytes in base64). Folders are the library's folders; `library.json` holds the favourites and
//! the order. Every read is bounded and a bad file is skipped, never a crash.

use serde_json::{Value, json};

/// The largest Look file read (its picture included).
const MAX_FILE: u64 = 4 * 1024 * 1024;
/// The most Looks listed.
const MAX_LOOKS: usize = 2000;
/// The longest side of a Look's picture.
pub(crate) const THUMB: u32 = 160;

/// One saved Look.
#[derive(Clone, Debug)]
pub(crate) struct Saved {
    /// Path under the library folder, `/`-separated: `Film/Warm Film.look`.
    pub rel: String,
    pub name: String,
    /// Its folder (`""`: the library's top).
    pub folder: String,
    /// The Look itself (`effects` and the rest).
    pub look: Value,
    /// Its picture: width, height, RGBA.
    pub thumb: Option<(usize, usize, Vec<u8>)>,
    pub favourite: bool,
}

/// What the library holds now.
#[derive(Clone, Debug, Default)]
pub(crate) struct Library {
    pub looks: Vec<Saved>,
    /// Every folder, empty ones too.
    pub folders: Vec<String>,
}

/// The library folder.
pub(crate) fn root() -> Option<std::path::PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(d) = std::env::var_os("IMAGINE_LOOKS_DIR").filter(|d| !d.is_empty()) {
            return Some(d.into());
        }
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).filter(|h| !h.is_empty())?;
        Some(std::path::PathBuf::from(home).join("Documents").join("Imagine").join("Looks"))
    }
}

/// A file or folder name made safe: no separators or reserved characters, not empty.
pub(crate) fn safe_name(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '-' } else { c }).take(80).collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() { "Look".into() } else { s }
}

#[cfg(not(target_arch = "wasm32"))]
fn meta(root: &std::path::Path) -> Value {
    std::fs::read(root.join("library.json")).ok().filter(|b| b.len() < 1_000_000).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}))
}

#[cfg(not(target_arch = "wasm32"))]
fn write_meta(root: &std::path::Path, m: &Value) -> Result<(), String> {
    write_atomic(&root.join("library.json"), &serde_json::to_vec_pretty(m).map_err(|e| e.to_string())?)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make the Looks folder: {e}"))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Couldn't save the Look: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Couldn't save the Look: {e}"))
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

fn decode_thumb(v: &Value) -> Option<(usize, usize, Vec<u8>)> {
    use base64::Engine;
    let w = v.get("w")?.as_u64()? as usize;
    let h = v.get("h")?.as_u64()? as usize;
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    let px = base64::engine::general_purpose::STANDARD.decode(v.get("rgba")?.as_str()?).ok()?;
    (px.len() == w * h * 4).then_some((w, h, px))
}

/// Read the library (an empty one when there is no folder yet).
pub(crate) fn load() -> Library {
    #[cfg(target_arch = "wasm32")]
    {
        Library::default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(root) = root() else { return Library::default() };
        let m = meta(&root);
        let favs = strings(&m, "favourites");
        let order = strings(&m, "order");
        let mut lib = Library::default();
        let mut dirs = vec![(root.clone(), String::new())];
        while let Some((dir, folder)) = dirs.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let path = e.path();
                let Ok(ft) = e.file_type() else { continue };
                let name = e.file_name().to_string_lossy().to_string();
                if ft.is_dir() && folder.is_empty() {
                    lib.folders.push(name.clone());
                    dirs.push((path, name));
                    continue;
                }
                if !ft.is_file() || path.extension().and_then(|x| x.to_str()) != Some("look") || lib.looks.len() >= MAX_LOOKS {
                    continue;
                }
                if e.metadata().map_or(true, |m| m.len() > MAX_FILE) {
                    continue;
                }
                let Some(v) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
                if photocraft_engine::fx_layer_cmds::hr_look_group::look_stages(&v).is_err() {
                    continue;
                }
                let rel = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
                let shown = v.get("name").and_then(Value::as_str).map_or_else(|| name.trim_end_matches(".look").to_string(), str::to_string);
                lib.looks.push(Saved { favourite: favs.contains(&rel), thumb: v.get("thumb").and_then(decode_thumb), rel, name: shown, folder: folder.clone(), look: v });
            }
        }
        lib.folders.sort_by_key(|f| f.to_lowercase());
        // Saved order first (dragged), then newest names alphabetically.
        lib.looks.sort_by_key(|l| (order.iter().position(|o| *o == l.rel).unwrap_or(usize::MAX), l.name.to_lowercase()));
        lib
    }
}

/// Save `look` (from `layer.liveEffects.lookJson`) as `name` in `folder` with picture `thumb`.
/// A Look of the same name in that folder is replaced. Returns its path under the library.
pub(crate) fn save(name: &str, folder: &str, mut look: Value, thumb: Option<(usize, usize, Vec<u8>)>) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (name, folder, &mut look, thumb);
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use base64::Engine;
        let root = root().ok_or("No Documents folder to keep Looks in")?;
        let file = format!("{}.look", safe_name(name));
        let folder = if folder.is_empty() { String::new() } else { safe_name(folder) };
        let rel = if folder.is_empty() { file.clone() } else { format!("{folder}/{file}") };
        if let Some(o) = look.as_object_mut() {
            o.insert("name".into(), json!(name.trim()));
            if let Some((w, h, px)) = thumb {
                o.insert("thumb".into(), json!({"w": w, "h": h, "rgba": base64::engine::general_purpose::STANDARD.encode(px)}));
            }
        }
        let path = if folder.is_empty() { root.join(&file) } else { root.join(&folder).join(&file) };
        write_atomic(&path, &serde_json::to_vec(&look).map_err(|e| e.to_string())?)?;
        Ok(rel)
    }
}

/// Favourite or not.
pub(crate) fn set_favourite(rel: &str, on: bool) -> Result<(), String> {
    update_meta(|m| {
        let mut favs = strings(m, "favourites");
        favs.retain(|f| f != rel);
        if on {
            favs.push(rel.to_string());
        }
        m["favourites"] = json!(favs);
    })
}

/// The Looks in this order (a drag in the library).
pub(crate) fn set_order(rels: &[String]) -> Result<(), String> {
    update_meta(|m| m["order"] = json!(rels))
}

fn update_meta(f: impl FnOnce(&mut Value)) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = f;
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let root = root().ok_or("No Documents folder to keep Looks in")?;
        let mut m = meta(&root);
        if !m.is_object() {
            m = json!({});
        }
        f(&mut m);
        write_meta(&root, &m)
    }
}

/// A Look's file, if it is inside the library (never a path that leaves it).
#[cfg(not(target_arch = "wasm32"))]
fn file_of(rel: &str) -> Option<std::path::PathBuf> {
    let root = root()?;
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.is_empty() || parts.len() > 2 || parts.iter().any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains('\\') || p.contains(':')) {
        return None;
    }
    Some(parts.iter().fold(root, |p, s| p.join(s)))
}

/// Delete a Look's file.
pub(crate) fn delete(rel: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = rel;
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = file_of(rel).ok_or("Not a Look in the library")?;
        std::fs::remove_file(path).map_err(|e| format!("Couldn't delete the Look: {e}"))?;
        let _ = set_favourite(rel, false);
        Ok(())
    }
}

/// Move a Look into `folder` (`""`: the top). Returns its new path.
pub(crate) fn move_to(rel: &str, folder: &str) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (rel, folder);
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let from = file_of(rel).ok_or("Not a Look in the library")?;
        let file = from.file_name().map(|f| f.to_string_lossy().to_string()).ok_or("Not a Look in the library")?;
        let folder = if folder.is_empty() { String::new() } else { safe_name(folder) };
        let new_rel = if folder.is_empty() { file.clone() } else { format!("{folder}/{file}") };
        let to = file_of(&new_rel).ok_or("Not a folder of the library")?;
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&from, &to).map_err(|e| format!("Couldn't move the Look: {e}"))?;
        let fav = strings(&root().map(|r| meta(&r)).unwrap_or_default(), "favourites").contains(&rel.to_string());
        if fav {
            let _ = set_favourite(rel, false);
            let _ = set_favourite(&new_rel, true);
        }
        Ok(new_rel)
    }
}

/// Make an empty folder.
pub(crate) fn new_folder(name: &str) -> Result<String, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = name;
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let root = root().ok_or("No Documents folder to keep Looks in")?;
        let name = safe_name(name);
        std::fs::create_dir_all(root.join(&name)).map_err(|e| format!("Couldn't make the folder: {e}"))?;
        Ok(name)
    }
}

/// Show the library folder (or one Look's file) in Explorer / Finder.
pub(crate) fn reveal(rel: Option<&str>) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = rel;
        Err("The Looks library needs the desktop app".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let root = root().ok_or("No Documents folder to keep Looks in")?;
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let target = rel.and_then(file_of).unwrap_or(root);
        photocraft_engine::layer_menu_cmds::reveal(&target.to_string_lossy(), false).map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn names_never_leave_the_library() {
        let up = safe_name("../../x");
        assert!(!up.contains('/') && !up.starts_with('.'), "{up}");
        assert_eq!(safe_name("  "), "Look");
        assert_eq!(safe_name("a:b*c"), "a-b-c");
        assert!(file_of("../secret.look").is_none());
        assert!(file_of("a/b/c.look").is_none());
    }

    #[test]
    fn a_bad_picture_is_dropped() {
        assert!(decode_thumb(&json!({"w": 2, "h": 2, "rgba": "AAAA"})).is_none());
        assert!(decode_thumb(&json!({"w": 99999, "h": 1, "rgba": ""})).is_none());
    }
}

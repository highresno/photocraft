//! fork(search-names): the command search (Ctrl+Space), redesigned for Magnus (UPSTREAM.md › Command search with
//! favorites). One list of rows with an icon, the command's real name, its menu path as a muted
//! breadcrumb and its shortcut as key caps; favorites (star, Ctrl+D) and recent commands when
//! nothing is typed; fuzzy matching that marks the matched letters; group headers.
//!
//! Upstream's `palette.rs` keeps its matching helpers and tests; its `show` hands over to [`show`].
//! Favorites and recent commands are saved in `Preferences::dialogs["hr.search"]`.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Modifiers, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use serde_json::{Value, json};

use crate::i18n::Lang;
use crate::theme::{self, Tokens};
use crate::{PhotocraftApp, icons};

/// Off brings upstream's search back.
pub const ENABLED: bool = true;

/// The key in `Preferences::dialogs` that holds `{"favorites": [...], "recent": [...]}`.
const PREF_KEY: &str = "hr.search";
/// How many recently run commands are kept.
const RECENT_CAP: usize = 8;
/// How many favorites can be kept (a safety cap, far above real use).
const FAVORITES_CAP: usize = 64;

// Layout (points). Rows and the field share the same left inset so icons line up.
const WIDTH: f32 = 600.0;
const PAD: f32 = 8.0;
const FIELD_H: f32 = 44.0;
const ROW_H: f32 = 36.0;
const HEADER_H: f32 = 28.0;
const INSET: f32 = 12.0;
const ICON: f32 = 16.0;
const STAR_SLOT: f32 = 28.0;
const LIST_MAX_H: f32 = 432.0;

/// The section a row is listed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Group {
    Favorites,
    Recent,
    Tools,
    Commands,
    Panels,
}

impl Group {
    fn label(self) -> String {
        match self {
            Group::Favorites => tl!("Favorites").into(),
            Group::Recent => tl!("Recent").into(),
            Group::Tools => tl!("Tools").into(),
            Group::Commands => tl!("Commands").into(),
            Group::Panels => tl!("Panels").into(),
        }
    }
}

/// Something the search can run: a menu command, a panel or a tool (`tool:<Name>`).
#[derive(Clone, Debug)]
struct Entry {
    id: String,
    /// The name shown, in the UI language ("Delete Layer", not "Layer").
    name: String,
    /// The English name, matched too (commands are documented in English).
    name_en: String,
    /// The menu path shown after the name ("Layer › Delete").
    path: String,
    path_en: String,
    keys: Vec<String>,
    /// Other names it is found by (other apps' names; `hr_labels::aliases`), English.
    aliases: Vec<&'static str>,
    icon: &'static str,
    enabled: bool,
    /// Why it can't run now, shown in place of the path while greyed (`hr_search::hint`).
    hint: Option<String>,
    kind: Group,
}

/// A listed row: an entry, its section, its score and the name's matched characters.
#[derive(Clone, Debug)]
struct Row {
    entry: Entry,
    group: Group,
    score: i32,
    marks: Vec<usize>,
    favorite: bool,
}

// ---------------------------------------------------------------------------------------------
// Matching

/// A fuzzy match: higher scores are better; `marks` are char indices into the matched text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Match {
    pub score: i32,
    pub marks: Vec<usize>,
}

/// Best subsequence alignment of `query` in `text`, case-insensitive in `lang`. Rewards letters
/// at word starts (after a space, punctuation or a lower-to-upper case change), runs of
/// consecutive letters and a match at the very start; each skipped letter costs a little.
/// Spaces in the query are ignored. `None` when the letters don't all appear in order.
pub(crate) fn fuzzy(lang: Lang, query: &str, text: &str) -> Option<Match> {
    let q: Vec<char> = lang.lowercase(query).chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(Match { score: 0, marks: Vec::new() });
    }
    // Lowercase per character, remembering which original character each lowered one came from,
    // so the marks point into `text` even where lowercasing changes the length.
    let src: Vec<char> = text.chars().collect();
    let mut t: Vec<char> = Vec::new();
    let mut orig: Vec<usize> = Vec::new();
    for (i, c) in src.iter().enumerate() {
        for lc in lang.lowercase(&c.to_string()).chars() {
            t.push(lc);
            orig.push(i);
        }
    }
    let (n, m) = (q.len(), t.len());
    if n > m || m > 400 {
        return None;
    }
    let word_start = |j: usize| -> bool {
        if j == 0 {
            return true;
        }
        let (Some(&prev), Some(&oi), Some(&pi)) = (t.get(j - 1), orig.get(j), orig.get(j - 1)) else { return false };
        if !prev.is_alphanumeric() {
            return true;
        }
        let cur = src.get(oi).copied().unwrap_or(' ');
        let before = src.get(pi).copied().unwrap_or(' ');
        oi != pi && cur.is_uppercase() && before.is_lowercase()
    };
    const NONE: i32 = i32::MIN / 4;
    let mut sc = vec![NONE; n * m];
    let mut from = vec![usize::MAX; n * m];
    for (i, &qc) in q.iter().enumerate() {
        // The best earlier match of the previous query letter at k <= j - 2, stored as score + k
        // so the gap penalty (j - 1 - k skipped letters) is one subtraction.
        let mut best = NONE;
        let mut best_k = usize::MAX;
        for j in i..m {
            if i > 0 && j >= 2 {
                let k = j - 2;
                let v = sc[(i - 1) * m + k];
                if v > NONE && v + k as i32 > best {
                    best = v + k as i32;
                    best_k = k;
                }
            }
            if t[j] != qc {
                continue;
            }
            let bonus = 1 + if word_start(j) { 8 } else { 0 };
            if i == 0 {
                sc[j] = bonus + if j == 0 { 6 } else { -(j.min(6) as i32) };
                continue;
            }
            let mut cand = NONE;
            let mut ck = usize::MAX;
            let cons = sc[(i - 1) * m + j - 1];
            if cons > NONE {
                cand = cons + 6;
                ck = j - 1;
            }
            if best > NONE {
                let g = best - (j as i32 - 1);
                if g > cand {
                    cand = g;
                    ck = best_k;
                }
            }
            if cand > NONE {
                sc[i * m + j] = cand + bonus;
                from[i * m + j] = ck;
            }
        }
    }
    let last = (n - 1) * m;
    let (mut j, score) = (0..m).map(|j| (j, sc[last + j])).filter(|(_, s)| *s > NONE).max_by_key(|(j, s)| (*s, std::cmp::Reverse(*j)))?;
    let mut marks = Vec::with_capacity(n);
    for i in (0..n).rev() {
        if let Some(&o) = orig.get(j) {
            marks.push(o);
        }
        if i > 0 {
            j = from[i * m + j];
            if j == usize::MAX {
                return None;
            }
        }
    }
    marks.reverse();
    marks.dedup();
    Some(Match { score: score - (m as i32 / 10), marks })
}

/// The score of `entry` for `query` and the matched characters of its name.
fn score_entry(lang: Lang, query: &str, e: &Entry) -> Option<Match> {
    let on_name = fuzzy(lang, query, &e.name);
    let on_path = fuzzy(lang, query, &format!("{} {}", e.path, e.name)).map(|m| Match { score: m.score - 12, marks: Vec::new() });
    let on_en = if lang == Lang::EN {
        None
    } else {
        fuzzy(Lang::EN, query, &e.name_en)
            .or_else(|| fuzzy(Lang::EN, query, &format!("{} {}", e.path_en, e.name_en)))
            .map(|m| Match { score: m.score - 6, marks: Vec::new() })
    };
    // fork(search-names): other names (UPSTREAM.md › Feature names and search aliases).
    let on_alias = e.aliases.iter().filter_map(|a| fuzzy(Lang::EN, query, a)).max_by_key(|m| m.score).map(|m| Match { score: m.score - 8, marks: Vec::new() });
    let mut best = [on_name, on_path, on_en, on_alias].into_iter().flatten().max_by_key(|m| m.score)?;
    let q = lang.lowercase(query.trim());
    let name = lang.lowercase(&e.name);
    let aliases: Vec<String> = e.aliases.iter().map(|a| Lang::EN.lowercase(a)).collect();
    let word_start = |s: &str| s.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q));
    if name == q || lang.lowercase(&e.name_en) == q {
        best.score += 1000;
    } else if aliases.iter().any(|a| *a == q) {
        // An exact other name ranks like an exact name, above any loose letter match.
        best.score += 900;
    } else if name.starts_with(&q) {
        best.score += 120;
    } else if aliases.iter().any(|a| a.starts_with(&q)) {
        best.score += 100;
    } else if word_start(&name) {
        best.score += 30;
    } else if aliases.iter().any(|a| word_start(a)) {
        best.score += 25;
    }
    // Keep the matched letters on the name when the name matched at all.
    if best.marks.is_empty()
        && let Some(m) = fuzzy(lang, query, &e.name)
    {
        best.marks = m.marks;
    }
    Some(best)
}

// ---------------------------------------------------------------------------------------------
// Names, icons and key caps

/// Submenus whose items read as "<submenu> <item>": Layer › Delete › Layer is "Delete Layer".
const VERB_SUBMENUS: &[&str] = &["Delete", "Rasterize", "Align", "Distribute", "Purge", "Snap To", "Show", "New", "Paste Special"];

/// The name a command is listed under, from its English label and menu path.
fn display_name_en(label: &str, path: &[String], ambiguous: bool) -> String {
    let label = clean(label);
    let Some(sub) = path.get(1..).and_then(|p| p.last()).map(String::as_str) else { return label };
    if sub == "New Adjustment Layer" || sub == "New Fill Layer" {
        return if label.ends_with("Layer") { label } else { format!("{label} Layer") };
    }
    if sub == "Transform" && label == "Again" {
        return "Transform Again".into();
    }
    if VERB_SUBMENUS.contains(&sub) {
        let first = sub.split(' ').next().unwrap_or(sub);
        if sub == "Paste Special" || label.starts_with(first) {
            return label;
        }
        return format!("{sub} {label}");
    }
    if ambiguous { format!("{sub}: {label}") } else { label }
}

fn clean(label: &str) -> String {
    label.trim().trim_end_matches('…').trim_end_matches("...").trim().to_string()
}

/// The icon of a panel, by its `window.panel.<name>` id.
fn panel_icon(name: &str) -> &'static str {
    match name {
        "color" => "palette",
        "swatches" => "swatch-book",
        "gradients" => "gradient",
        "patterns" => "grid-2x2",
        "properties" => "sliders-horizontal",
        "adjustments" => "adjustment-layer",
        "character" | "characterStyles" | "glyphs" => "type",
        "paragraph" | "paragraphStyles" => "align-left",
        "navigator" => "navigation",
        "histogram" => "gauge",
        "info" => "info",
        "history" => "clock",
        "actions" => "play",
        "layerComps" => "copy",
        "layers" => "layers",
        "channels" => "blend",
        "paths" => "pen-tool",
        "brushes" | "brushSettings" => "brush",
        "cloneSource" => "stamp",
        "styles" => "sparkles",
        "shapes" => "pentagon",
        "notes" => "message-square",
        "timeline" => "play",
        "tools" => "pointer",
        "options" => "settings",
        "measurementLog" => "ruler",
        _ => "panel-right",
    }
}

/// The icon of a menu command: the most specific rule wins, then its menu's.
fn command_icon(id: &str, label: &str, path: &[String]) -> &'static str {
    let l = id.to_ascii_lowercase();
    let has = |s: &str| l.contains(s);
    if let Some(p) = id.strip_prefix("window.panel.") {
        return panel_icon(p);
    }
    let sub = path.get(1).map(String::as_str).unwrap_or("");
    if sub == "Adjustments" || sub == "New Adjustment Layer" {
        return crate::panels::layer_row::adjustment_icon(&clean(label));
    }
    let rules: &[(&str, &str)] = &[
        ("undo", "undo-2"),
        ("redo", "redo-2"),
        ("stepbackward", "undo-2"),
        ("stepforward", "redo-2"),
        ("search", "search"),
        ("preferences", "settings"),
        ("shortcut", "settings"),
        ("file.new", "file-plus"),
        ("file.open", "folder-open"),
        ("file.close", "x"),
        ("file.export", "file"),
        ("file.save", "file"),
        ("place", "image"),
        ("cut", "scissors"),
        ("copy", "copy"),
        ("paste", "copy"),
        ("fill", "paint-bucket"),
        ("stroke", "square"),
        ("freetransform", "scaling"),
        ("transform", "scaling"),
        ("rotat", "rotate-cw"),
        ("flip", "arrow-left-right"),
        ("crop", "crop"),
        ("trim", "crop"),
        ("imagesize", "scaling"),
        ("canvassize", "scaling"),
        ("image.mode", "palette"),
        ("layer.delete", "trash"),
        ("delete", "trash"),
        ("group", "folder"),
        ("layer.new", "square-plus"),
        ("duplicate", "copy"),
        ("vectormask", "vector-shape"),
        ("mask", "layer-mask"),
        ("layerstyle", "sparkles"),
        ("align", "align-edge-left"),
        ("distribute", "distribute-horizontal"),
        ("arrange", "layers"),
        ("merge", "layers"),
        ("flatten", "layers"),
        ("rasterize", "grid-2x2"),
        ("smartobject", "frame-placeholder"),
        ("lock", "lock"),
        ("link", "link"),
        ("hide", "eye-off"),
        ("show", "eye"),
        ("subject", "wand-sparkles"),
        ("select.all", "square-dashed"),
        ("deselect", "square-dashed"),
        ("select.", "square-dashed"),
        ("zoomin", "zoom-in"),
        ("zoomout", "zoom-out"),
        ("fit", "maximize-2"),
        ("zoom", "zoom-in"),
        ("guide", "ruler"),
        ("ruler", "ruler"),
        ("grid", "grid-3x3"),
        ("snap", "magnet"),
        ("screenmode", "app-window"),
        ("panels", "panels-top-left"),
        ("workspace", "panels-top-left"),
        ("filter.blur", "droplet"),
        ("filter.sharpen", "triangle"),
        ("filter.noise", "sparkles"),
        ("filter.render", "cloud"),
        ("filter.distort", "spline"),
        ("filter.", "wand-sparkles"),
        ("image.", "image"),
        ("layer.", "layers"),
        ("type.", "type"),
        ("text", "type"),
        ("view.", "eye"),
        ("window.", "app-window"),
        ("help.", "info"),
        ("file.", "file"),
        ("edit.", "pencil"),
    ];
    rules.iter().find(|(k, icon)| has(k) && icons::exists(icon)).map_or("circle-dot", |(_, icon)| icon)
}

/// A shortcut as separate key caps in the platform's notation: `Cmd+Shift+N` → Ctrl, Shift, N.
fn key_caps(raw: &str) -> Vec<String> {
    let mut parts: Vec<&str> = raw.split('+').collect();
    if raw.ends_with('+') {
        parts.pop();
        if parts.last().copied() == Some("") {
            parts.pop();
        }
        parts.push("+");
    }
    parts.into_iter().filter(|p| !p.is_empty()).map(crate::shortcuts::pretty).collect()
}

/// Every command, panel and tool the search can list. Separators, Edit › Search itself and
/// Photoshop menu items PhotoCraft doesn't implement are left out.
fn entries(app: &PhotocraftApp, lang: Lang) -> Vec<Entry> {
    let menus = crate::menus::menu_items(app);
    let mut seen = std::collections::HashSet::new();
    let mut items: Vec<_> =
        menus.into_iter().filter(|m| m.label != "---" && m.id != "edit.search" && crate::menus::is_live(&m.id) && seen.insert(m.id.clone())).collect();
    // fork(search-names): every command we added without a menu place (UPSTREAM.md › Every feature in Search).
    for x in crate::hr_search::extras(&seen) {
        let path = x.path.iter().map(|p| (*p).to_string()).collect();
        let enabled = crate::menus::is_enabled(app, x.id);
        items.push(crate::menus::MenuItem { id: x.id.into(), label: x.label.into(), path, shortcut: None, enabled, checked: None, color: None });
    }
    // A label used by more than one command needs its submenu to tell them apart.
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for m in &items {
        *counts.entry(clean(&m.label)).or_default() += 1;
    }
    let mut out: Vec<Entry> = items
        .into_iter()
        .map(|m| {
            let ambiguous = counts.get(&clean(&m.label)).copied().unwrap_or(0) > 1;
            // fork(search-names): Magnus's names in English too (UPSTREAM.md › Feature names and search aliases).
            let name_en = display_name_en(crate::i18n::tr_id(Lang::EN, &m.id, &m.label), &m.path, ambiguous);
            let local_label = clean(crate::i18n::tr_id(lang, &m.id, &m.label));
            let local_path: Vec<String> = m.path.iter().map(|p| crate::i18n::tr(lang, crate::menus::top_title(p)).to_string()).collect(); // fork(live-effects, search-names): top_title
            let name = if lang == Lang::EN {
                name_en.clone()
            } else if m.path.len() > 1 && (ambiguous || name_en != clean(&m.label)) {
                format!("{}: {local_label}", local_path.last().cloned().unwrap_or_default())
            } else {
                local_label
            };
            let panel = m.id.starts_with("window.panel.");
            let shortcut = crate::shortcuts::effective_shortcut(app, &m.id, m.shortcut.as_deref());
            let icon = if crate::panels::hr_vector_fx_list::contains(&m.id) { crate::panels::hr_vector_fx_list::icon(&m.id) } else { command_icon(&m.id, &m.label, &m.path) };
            Entry {
                hint: if m.enabled { None } else { crate::hr_search::hint(app, &m.id) },
                icon,
                keys: shortcut.as_deref().map(key_caps).unwrap_or_default(),
                path: local_path.join(" › "),
                path_en: m.path.join(" › "),
                name,
                name_en,
                enabled: m.enabled,
                aliases: crate::hr_labels::aliases(&m.id),
                kind: if panel { Group::Panels } else { Group::Commands },
                id: m.id,
            }
        })
        .collect();
    for tool in crate::state::Tool::ALL {
        let label = tl!(tool.label()).to_string();
        // The tool's key as Keyboard Shortcuts has it now, not only its default letter.
        let keys = crate::tool_shortcuts::shortcut(app, tool).as_deref().map(key_caps).unwrap_or_default();
        out.push(Entry {
            id: format!("tool:{tool:?}"),
            name: label,
            name_en: tool.label().to_string(),
            path: String::new(),
            path_en: String::new(),
            keys,
            icon: icons::tool_icon(tool),
            hint: None,
            aliases: crate::hr_labels::aliases(&crate::tool_shortcuts::id(tool)),
            enabled: true,
            kind: Group::Tools,
        });
    }
    out
}

/// The rows to list for `query`: favorites then recent when it is empty; otherwise every match,
/// grouped, groups ordered by their best match.
fn rows(entries: Vec<Entry>, lang: Lang, query: &str, favorites: &[String], recent: &[String]) -> Vec<Row> {
    let find = |id: &String| entries.iter().find(|e| &e.id == id).cloned();
    if query.trim().is_empty() {
        let mut out: Vec<Row> =
            favorites.iter().filter_map(find).map(|entry| Row { entry, group: Group::Favorites, score: 0, marks: Vec::new(), favorite: true }).collect();
        out.extend(recent.iter().filter(|id| !favorites.contains(id)).filter_map(find).map(|entry| Row {
            entry,
            group: Group::Recent,
            score: 0,
            marks: Vec::new(),
            favorite: false,
        }));
        return out;
    }
    let mut out: Vec<Row> = entries
        .into_iter()
        .filter_map(|entry| {
            let m = score_entry(lang, query, &entry)?;
            let favorite = favorites.contains(&entry.id);
            let recent_rank = recent.iter().position(|r| r == &entry.id);
            let mut score = m.score;
            if favorite {
                score += 40;
            }
            if let Some(r) = recent_rank {
                score += 24 - 2 * r as i32;
            }
            if !entry.enabled {
                score -= 30;
            }
            let group = if favorite {
                Group::Favorites
            } else if recent_rank.is_some() {
                Group::Recent
            } else {
                entry.kind
            };
            Some(Row { entry, group, score, marks: m.marks, favorite })
        })
        .collect();
    // Weak matches (scattered letters) only fill in when nothing better exists.
    let top = out.iter().map(|r| r.score).max().unwrap_or(0);
    out.retain(|r| r.score >= top.min(0) - 20 || r.score > 0);
    let mut best: std::collections::HashMap<Group, i32> = std::collections::HashMap::new();
    for r in &out {
        let b = best.entry(r.group).or_insert(i32::MIN);
        *b = (*b).max(r.score);
    }
    out.sort_by(|a, b| {
        let ga = best.get(&a.group).copied().unwrap_or(0);
        let gb = best.get(&b.group).copied().unwrap_or(0);
        gb.cmp(&ga).then(a.group.cmp(&b.group)).then(b.score.cmp(&a.score)).then(a.entry.name.cmp(&b.entry.name))
    });
    // At most a screenful per group, a few screens in all.
    let mut per: std::collections::HashMap<Group, usize> = std::collections::HashMap::new();
    out.retain(|r| {
        let c = per.entry(r.group).or_default();
        *c += 1;
        *c <= if r.group == Group::Commands { 30 } else { 12 }
    });
    out
}

// ---------------------------------------------------------------------------------------------
// Saved favorites and recent commands

fn saved(app: &PhotocraftApp, key: &str) -> Vec<String> {
    app.session
        .prefs()
        .dialogs
        .get(PREF_KEY)
        .and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

fn save(app: &mut PhotocraftApp, key: &str, list: &[String]) {
    app.session.prefs.edit(|p| {
        let slot = p.dialogs.entry(PREF_KEY.to_string()).or_insert_with(|| json!({}));
        if !slot.is_object() {
            *slot = json!({});
        }
        slot[key] = json!(list);
    });
}

pub(crate) fn favorites(app: &PhotocraftApp) -> Vec<String> {
    saved(app, "favorites")
}

/// Add `id` to the favorites, or remove it when it is one.
pub(crate) fn toggle_favorite(app: &mut PhotocraftApp, id: &str) {
    let mut f = favorites(app);
    if let Some(i) = f.iter().position(|x| x == id) {
        f.remove(i);
    } else if f.len() < FAVORITES_CAP {
        f.push(id.to_string());
    }
    save(app, "favorites", &f);
}

/// Move favorite `id` one place up (`-1`) or down (`1`).
fn move_favorite(app: &mut PhotocraftApp, id: &str, by: i32) -> bool {
    let mut f = favorites(app);
    let Some(i) = f.iter().position(|x| x == id) else { return false };
    let j = i as i64 + i64::from(by);
    if j < 0 || j as usize >= f.len() {
        return false;
    }
    f.swap(i, j as usize);
    save(app, "favorites", &f);
    true
}

/// The recent commands live in egui memory for the session (upstream's `palette::note_recent`
/// writes them there from every menu, shortcut and search run); this keeps a saved copy, so they
/// survive a restart. Loaded once, saved whenever the list changes.
fn sync_recent(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let list_id = egui::Id::unique("palette-recent"); // upstream's `palette::recent_id`
    let loaded_id = egui::Id::unique("hr-search-recent-loaded");
    let mut list: Vec<String> = ctx.data(|d| d.get_temp(list_id).unwrap_or_default());
    let stored = saved(app, "recent");
    if !ctx.data(|d| d.get_temp::<bool>(loaded_id).unwrap_or(false)) {
        ctx.data_mut(|d| d.insert_temp(loaded_id, true));
        for id in stored.iter() {
            if !list.contains(id) && list.len() < RECENT_CAP {
                list.push(id.clone());
            }
        }
        ctx.data_mut(|d| d.insert_temp(list_id, list.clone()));
    }
    if list != stored {
        save(app, "recent", &list);
    }
}

// ---------------------------------------------------------------------------------------------
// Keys the app's shortcuts must leave to the search

/// Called before the app's shortcuts run: while the search is open, Ctrl+D stars the selected row
/// (instead of Deselect) and Alt+↑/↓ move a favorite.
pub(crate) fn claim_keys(app: &PhotocraftApp, ctx: &egui::Context) {
    if !app.ui.palette_open {
        return;
    }
    let star = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::D));
    let up = ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowUp));
    let down = ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowDown));
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("hr-search-keys"), (star, up, down)));
}

// ---------------------------------------------------------------------------------------------
// Drawing

pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    sync_recent(app, ctx);
    let was_open_id = egui::Id::unique("hr-palette-was-open");
    let opened = app.ui.palette_open && !ctx.data(|d| d.get_temp::<bool>(was_open_id).unwrap_or(false));
    ctx.data_mut(|d| d.insert_temp(was_open_id, app.ui.palette_open));
    let keys_id = egui::Id::unique("hr-search-keys");
    let (key_star, key_up, key_down) = ctx.data_mut(|d| d.remove_temp::<(bool, bool, bool)>(keys_id)).unwrap_or_default();
    if !app.ui.palette_open {
        return;
    }
    let t = Tokens::get(ctx);
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("palette-scrim")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let r = ui.allocate_exact_size(screen.size(), Sense::click()).1;
        ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(90));
        if r.clicked() {
            app.ui.palette_open = false;
        }
    });
    let lang = Lang::from_pref(&app.session.prefs().interface.language);
    let qid = egui::Id::unique("palette-query");
    let sel_id = egui::Id::unique("palette-sel");
    let mut q: String = ctx.data_mut(|d| d.get_temp(qid).unwrap_or_default());
    let mut sel: usize = ctx.data_mut(|d| d.get_temp(sel_id).unwrap_or(0));
    let favs = favorites(app);
    let recent: Vec<String> = ctx.data(|d| d.get_temp(egui::Id::unique("palette-recent")).unwrap_or_default());
    let mut list = rows(entries(app, lang), lang, &q, &favs, &recent);

    let (down, up, enter, esc) =
        ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    let mut keyboard_moved = false;
    if down && !list.is_empty() {
        sel = (sel + 1) % list.len();
        keyboard_moved = true;
    }
    if up && !list.is_empty() {
        sel = if sel == 0 { list.len() - 1 } else { sel - 1 };
        keyboard_moved = true;
    }
    sel = sel.min(list.len().saturating_sub(1));
    // Ctrl+D stars the selected row; Alt+↑/↓ move a favorite (empty query only, where the
    // favorites are listed in their saved order).
    let mut toggle: Option<String> = key_star.then(|| list.get(sel).map(|r| r.entry.id.clone())).flatten();
    if (key_up || key_down)
        && q.trim().is_empty()
        && let Some(r) = list.get(sel).filter(|r| r.group == Group::Favorites)
    {
        let id = r.entry.id.clone();
        if move_favorite(app, &id, if key_up { -1 } else { 1 }) {
            sel = if key_up { sel.saturating_sub(1) } else { sel + 1 };
            list = rows(entries(app, lang), lang, &q, &favorites(app), &recent);
            keyboard_moved = true;
        }
    }

    let mut run: Option<String> = None;
    let pointer_moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO);
    let anchor = crate::input::hr_search_tap::anchor(ctx, screen, WIDTH, opened).unwrap_or(pos2(screen.center().x, screen.top() + 110.0));
    egui::Area::new(egui::Id::unique("palette")).order(egui::Order::Tooltip).pivot(Align2::CENTER_TOP).fixed_pos(anchor).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(CornerRadius::same(t.radius_lg as u8))
            .shadow(egui::Shadow { offset: [0, 18], blur: 48, spread: 0, color: t.shadow })
            .inner_margin(egui::Margin::same(PAD as i8))
            .show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                search_field(ui, &t, &mut q);
                ui.add_space(PAD);
                if list.is_empty() {
                    empty_state(ui, &t, q.trim().is_empty());
                } else {
                    egui::ScrollArea::vertical().max_height(LIST_MAX_H).auto_shrink([false, true]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        let w = ui.available_width();
                        let mut last_group = None;
                        for (i, r) in list.iter().enumerate() {
                            if last_group != Some(r.group) {
                                if last_group.is_some() {
                                    ui.add_space(4.0);
                                }
                                group_header(ui, &t, w, r.group);
                                last_group = Some(r.group);
                            }
                            let out = row(ui, &t, w, r, i == sel, i);
                            if out.hovered && pointer_moved {
                                sel = i;
                            }
                            if i == sel && keyboard_moved {
                                ui.scroll_to_rect(out.rect, None);
                            }
                            if out.star_clicked {
                                toggle = Some(r.entry.id.clone());
                            } else if out.clicked && r.entry.enabled {
                                run = Some(r.entry.id.clone());
                            }
                        }
                    });
                }
                ui.add_space(PAD);
                footer(ui, &t, q.trim().is_empty() && list.get(sel).is_some_and(|r| r.group == Group::Favorites));
            });
    });
    if let Some(id) = toggle {
        toggle_favorite(app, &id);
    }
    if enter
        && run.is_none()
        && let Some(r) = list.get(sel).filter(|r| r.entry.enabled)
    {
        run = Some(r.entry.id.clone());
        // dialogs::show runs later in the same frame and would read this Enter as its OK button,
        // instantly closing the dialog we are about to open (#536).
        ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    }
    if esc {
        app.ui.palette_open = false;
    }
    if !app.ui.palette_open {
        q.clear();
        sel = 0;
    }
    ctx.data_mut(|d| {
        d.insert_temp(qid, q.clone());
        d.insert_temp(sel_id, sel);
    });
    if let Some(id) = run {
        app.ui.palette_open = false;
        ctx.data_mut(|d| {
            d.insert_temp(qid, String::new());
            d.insert_temp(sel_id, 0usize);
        });
        if let Some(tool) = id.strip_prefix("tool:") {
            if let Some(tl) = crate::state::Tool::from_name(tool) {
                // The same switch as the toolbar and the tool keys (ends Frame, type-on-path, …).
                crate::tool_memory::select(app, tl);
                crate::palette::note_recent(ctx, &id);
            }
        } else if let Err(e) = crate::menus::invoke(app, ctx, &id, json!({})) {
            app.ui.status = e;
        }
    }
}

/// The search field: a field-coloured box with the icon and text centred, an accent border while
/// it has the caret, and Esc as a key cap on the right.
fn search_field(ui: &mut egui::Ui, t: &Tokens, q: &mut String) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD_H), Sense::hover());
    let id = egui::Id::unique("hr-search-field");
    let focused = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_filled(rect, t.radius, t.field);
    let border = if focused { Stroke::new(1.5, t.accent_border) } else { Stroke::new(1.0, t.field_border) };
    ui.painter().rect_stroke(rect, t.radius, border, egui::StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(pos2(rect.left() + INSET + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
    icons::paint(ui, icon_rect, "search", ICON, if focused { t.text_dim } else { t.text_faint });
    let esc_w = caps_width(ui, &["Esc".to_string()]);
    let text_left = icon_rect.right() + 10.0;
    let text_rect = Rect::from_min_max(pos2(text_left, rect.top()), pos2(rect.right() - INSET - esc_w - 8.0, rect.bottom()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect).layout(Layout::left_to_right(Align::Center)), |ui| {
        let te = egui::TextEdit::singleline(q)
            .id(id)
            .hint_text(egui::RichText::new(tl!("Search commands, tools and panels")).color(t.text_faint))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(FontId::proportional(15.0))
            .text_color(t.text)
            .align(Align2::LEFT_CENTER)
            .desired_width(text_rect.width());
        let resp = ui.add(te);
        // Only when focus is missing: every request_focus interrupts the IME, and doing that each
        // frame makes Wayland input methods drop key releases (#585).
        if !resp.has_focus() {
            resp.request_focus();
        }
    });
    let caps_pos = pos2(rect.right() - INSET - esc_w, rect.center().y);
    paint_caps(ui, t, caps_pos, &["Esc".to_string()], false);
}

fn group_header(ui: &mut egui::Ui, t: &Tokens, w: f32, g: Group) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, HEADER_H), Sense::hover());
    ui.painter().text(pos2(rect.left() + INSET, rect.bottom() - 7.0), Align2::LEFT_BOTTOM, g.label(), theme::medium(12.0), t.text_faint);
}

struct RowOut {
    rect: Rect,
    hovered: bool,
    clicked: bool,
    star_clicked: bool,
}

fn row(ui: &mut egui::Ui, t: &Tokens, w: f32, r: &Row, selected: bool, i: usize) -> RowOut {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
    let star_rect = Rect::from_center_size(pos2(rect.right() - STAR_SLOT / 2.0 - 2.0, rect.center().y), Vec2::splat(24.0));
    let star = ui.interact(star_rect, egui::Id::unique(("hr-search-star", i)), Sense::click());
    let hovered = resp.hovered() || star.hovered();
    let p = ui.painter();
    // One state: the selected row (keyboard or pointer) is the only highlighted one.
    if selected {
        p.rect_filled(rect, t.radius, t.accent_soft);
    }
    let enabled = r.entry.enabled;
    let icon_tint = if !enabled {
        t.text_faint
    } else if selected {
        t.text
    } else {
        t.text_dim
    };
    let icon_rect = Rect::from_center_size(pos2(rect.left() + INSET + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
    if icons::exists(r.entry.icon) {
        icons::paint(ui, icon_rect, r.entry.icon, ICON, icon_tint);
    }
    // Right side: star slot, then key caps.
    let caps_w = caps_width(ui, &r.entry.keys);
    let caps_right = rect.right() - STAR_SLOT - 6.0;
    if !r.entry.keys.is_empty() {
        paint_caps(ui, t, pos2(caps_right - caps_w, rect.center().y), &r.entry.keys, selected);
    }
    if r.favorite || selected || hovered {
        let (name, tint) = if r.favorite {
            ("star-filled", if star.hovered() { t.text } else { t.accent })
        } else {
            ("star", if star.hovered() { t.text } else { t.text_faint })
        };
        if star.hovered() {
            ui.painter().rect_filled(star_rect, t.radius_sm, t.hover);
        }
        icons::paint(ui, star_rect, name, 14.0, tint);
    }
    let star = star.on_hover_text(if r.favorite { tl!("Remove from favorites (Ctrl+D)") } else { tl!("Add to favorites (Ctrl+D)") });
    // Name with matched letters marked, then the muted path, clipped before the key caps.
    let text_left = icon_rect.right() + 10.0;
    let text_right = if r.entry.keys.is_empty() { caps_right } else { caps_right - caps_w - 12.0 };
    let name_color = if enabled { t.text } else { t.text_faint };
    let mark_color = if enabled { t.accent_text } else { t.text_dim };
    let mut job = LayoutJob::default();
    let plain = TextFormat { font_id: FontId::proportional(14.0), color: name_color, ..Default::default() };
    let marked = TextFormat { font_id: theme::semibold(14.0), color: mark_color, ..Default::default() };
    for (ci, ch) in r.entry.name.chars().enumerate() {
        let f = if r.marks.contains(&ci) { marked.clone() } else { plain.clone() };
        job.append(&ch.to_string(), 0.0, f);
    }
    // fork(search-names): a greyed row says why instead of where (UPSTREAM.md › Every feature in Search).
    if let Some(hint) = r.entry.hint.as_ref().filter(|_| !enabled) {
        job.append(hint, 10.0, TextFormat { font_id: FontId::proportional(12.0), color: t.text_dim, valign: Align::Center, ..Default::default() });
    } else if !r.entry.path.is_empty() {
        job.append(&r.entry.path, 10.0, TextFormat { font_id: FontId::proportional(12.0), color: t.text_faint, valign: Align::Center, ..Default::default() });
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width((text_right - text_left).max(20.0));
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let pos = Pos2::new(text_left, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, name_color);
    if hovered && !enabled {
        resp.clone().on_hover_text(r.entry.hint.clone().unwrap_or_else(|| tl!("Not available right now").to_string()));
    }
    RowOut { rect, hovered, clicked: resp.clicked(), star_clicked: star.clicked() }
}

fn caps_width(ui: &egui::Ui, keys: &[String]) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    let font = theme::mono(11.0);
    let mut w = 0.0;
    for k in keys {
        let tw = ui.fonts_mut(|f| f.layout_no_wrap(k.clone(), font.clone(), Color32::WHITE).size().x);
        w += (tw + 10.0).max(20.0) + 4.0;
    }
    w - 4.0
}

/// Key caps left to right from `left`, vertically centred on `left.y`.
fn paint_caps(ui: &egui::Ui, t: &Tokens, left: Pos2, keys: &[String], on_selected: bool) {
    let font = theme::mono(11.0);
    let mut x = left.x;
    for k in keys {
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(k.clone(), font.clone(), t.text_dim));
        let w = (galley.size().x + 10.0).max(20.0);
        let r = Rect::from_min_size(pos2(x, left.y - 10.0), vec2(w, 20.0));
        let p = ui.painter();
        p.rect_filled(r, t.radius_sm, if on_selected { t.card } else { t.field });
        p.rect_stroke(r, t.radius_sm, Stroke::new(1.0, t.field_border), egui::StrokeKind::Inside);
        p.galley(pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0), galley, t.text_dim);
        x += w + 4.0;
    }
}

fn empty_state(ui: &mut egui::Ui, t: &Tokens, no_query: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), if no_query { 120.0 } else { 80.0 }), Sense::hover());
    let p = ui.painter();
    if no_query {
        icons::paint(ui, Rect::from_center_size(rect.center() - vec2(0.0, 26.0), Vec2::splat(20.0)), "star", 20.0, t.text_faint);
        p.text(rect.center() + vec2(0.0, 4.0), Align2::CENTER_CENTER, tl!("Your favorites and recent commands show here"), theme::medium(14.0), t.text_dim);
        p.text(
            rect.center() + vec2(0.0, 26.0),
            Align2::CENTER_CENTER,
            tl!("Type to search. Star a row, or press Ctrl+D, to keep it at the top."),
            FontId::proportional(12.0),
            t.text_faint,
        );
    } else {
        p.text(rect.center() - vec2(0.0, 8.0), Align2::CENTER_CENTER, tl!("No matching commands"), theme::medium(14.0), t.text_dim);
        p.text(rect.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, tl!("Try fewer letters or another word"), FontId::proportional(12.0), t.text_faint);
    }
}

fn footer(ui: &mut egui::Ui, t: &Tokens, reorder: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let mut x = rect.left() + 4.0;
    let mut hint = |keys: &[&str], label: String| {
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        let w = caps_width(ui, &keys);
        paint_caps(ui, t, pos2(x, rect.center().y), &keys, false);
        x += w + 6.0;
        let g = ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(12.0), t.text_faint);
        x = g.right() + 16.0;
    };
    hint(&["↑", "↓"], tl!("Move").into());
    hint(&[&crate::shortcuts::pretty("Enter")], tl!("Run").into());
    hint(&[&crate::shortcuts::pretty("Cmd"), "D"], tl!("Favorite").into());
    if reorder {
        hint(&[&crate::shortcuts::pretty("Alt"), "↑", "↓"], tl!("Reorder").into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_starts_beat_scattered_letters() {
        let a = fuzzy(Lang::EN, "gb", "Gaussian Blur").map(|m| m.score);
        let b = fuzzy(Lang::EN, "gb", "Debug Settings").map(|m| m.score);
        assert!(a > b);
        assert_eq!(fuzzy(Lang::EN, "gblur", "Gaussian Blur").map(|m| m.marks), Some(vec![0, 9, 10, 11, 12]));
        assert!(fuzzy(Lang::EN, "xyz", "Gaussian Blur").is_none());
    }

    #[test]
    fn marks_follow_the_best_alignment() {
        // "lay" should mark "Lay" of "Layer", not scattered letters.
        let m = fuzzy(Lang::EN, "lay", "Delete Layer").map(|m| m.marks);
        assert_eq!(m, Some(vec![7, 8, 9]));
    }

    #[test]
    fn submenu_items_get_their_real_name() {
        let p = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(display_name_en("Layer", &p(&["Layer", "Delete"]), true), "Delete Layer");
        assert_eq!(display_name_en("Type", &p(&["Layer", "Rasterize"]), true), "Rasterize Type");
        assert_eq!(display_name_en("Levels…", &p(&["Layer", "New Adjustment Layer"]), true), "Levels Layer");
        assert_eq!(display_name_en("Delete", &p(&["Layer", "Layer Mask"]), true), "Layer Mask: Delete");
        assert_eq!(display_name_en("Undo", &p(&["Edit"]), true), "Undo");
    }

    #[test]
    fn an_exact_other_name_beats_scattered_letters() {
        let entry = |name: &str, path: &str, aliases: Vec<&'static str>| Entry {
            id: name.into(),
            name: name.into(),
            name_en: name.into(),
            path: path.into(),
            path_en: path.into(),
            keys: Vec::new(),
            aliases,
            icon: "",
            enabled: true,
            hint: None,
            kind: Group::Commands,
        };
        let raw = entry("RAW Develop Filter", "Effects", crate::hr_labels::aliases("filter.cameraRaw"));
        let mixer = entry("Channel Mixer Layer", "Layer › New Adjustment Layer", Vec::new());
        let q = "camera raw filter";
        let a = score_entry(Lang::EN, q, &raw).map(|m| m.score);
        let b = score_entry(Lang::EN, q, &mixer).map_or(i32::MIN, |m| m.score);
        assert!(a.is_some_and(|a| a > b + 500), "{a:?} vs {b}");
    }

    #[test]
    fn key_caps_split_modifiers_and_plus() {
        assert_eq!(key_caps("Cmd++").last().map(String::as_str), Some("+"));
        assert_eq!(key_caps("Shift+F5").len(), 2);
    }
}

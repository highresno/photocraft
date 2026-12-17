//! fork(live-effects): the Looks library popover (UPSTREAM.md › Looks).
//!
//! Opened by the library button next to fx in the Layers panel (also the Effects menu's Looks tab,
//! Search and a Look's Properties). Saved Looks as cards with their picture: search (names and the
//! effects inside), folder chips, favourites, drag to order. Hovering a card shows the Look on the
//! canvas (on a copy of the document; nothing is recorded); a click inserts it on the selected
//! layer, one History step, with an Undo toast. The footer saves the selected Look. Files:
//! [`super::hr_looks_store`]; Look stages: `fx_layer_cmds::hr_look_group`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Id, Key, Pos2, Rect, RichText, Sense, Stroke, vec2};
use photocraft_doc::{DocId, Document, LayerId};
use photocraft_engine::fx_layer_cmds::hr_look_group as look;
use serde_json::{Value, json};

use super::hr_looks_store::{self as store, Library, Saved};
use crate::PhotocraftApp;
use crate::icons;
use crate::theme::Tokens;

/// The shell command that opens and closes the library (Search, Effects menu).
pub(crate) const ID: &str = "window.hrLooksLibrary";
/// The popover's width (the prototype's 452 px).
const WIDTH: f32 = 452.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const COLUMNS: usize = 3;
/// Most of the grid shown before it scrolls.
const GRID_MAX: f32 = 340.0;
/// The Undo toast's time on screen.
const TOAST: Duration = Duration::from_secs(5);
/// Preview keys (`canvas::display_doc`) are `BASE` plus a hash of the Look, layer and revision.
const BASE: u64 = 1 << 41;

/// Which Looks the chips show.
#[derive(Clone, PartialEq, Default)]
enum Show {
    #[default]
    All,
    Favourites,
    Folder(String),
}

/// The footer's save form.
struct SaveForm {
    layer: LayerId,
    index: usize,
    name: String,
    folder: String,
    focus: bool,
}

/// A Look under the pointer, shown on the canvas.
struct Hover {
    doc: DocId,
    revision: u64,
    layer: LayerId,
    rel: String,
    look: Value,
    frame: u64,
    /// The document shown for it, by key (`None`: it couldn't be shown).
    shown: Option<(u64, Option<Arc<Document>>)>,
}

#[derive(Default)]
struct State {
    open: bool,
    /// The library button and the frame it was drawn in, for placing the popover above it
    /// (centred when the Layers panel isn't showing).
    anchor: Option<(Rect, u64)>,
    /// The frame the popover opened in: that frame's click doesn't close it.
    opened: u64,
    query: String,
    show: Show,
    lib: Option<Library>,
    /// The effects' names inside each Look (by path), for search and the cards' tooltips.
    effects: HashMap<String, Vec<String>>,
    thumbs: HashMap<String, egui::TextureHandle>,
    save: Option<SaveForm>,
    new_folder: Option<String>,
    drag: Option<String>,
    hover: Option<Hover>,
    error: Option<String>,
    toast: Option<(String, Instant)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn reload(s: &mut State) {
    let lib = store::load();
    s.effects = lib
        .looks
        .iter()
        .map(|l| {
            let names = look::look_stages(&l.look).map(|st| st.iter().filter(|f| !look::is_look(f)).map(super::smart_ui::filter_label).collect()).unwrap_or_default();
            (l.rel.clone(), names)
        })
        .collect();
    s.thumbs.retain(|rel, _| lib.looks.iter().any(|l| l.rel == *rel));
    if let Show::Folder(f) = &s.show
        && !lib.folders.contains(f)
    {
        s.show = Show::All;
    }
    s.lib = Some(lib);
}

/// Open the library (Effects menu, Search, shell command).
pub(crate) fn open(app: &PhotocraftApp) {
    with(|s| {
        s.open = true;
        s.opened = app.frame;
        s.error = None;
        reload(s);
    });
}

/// Open or close the library ([`ID`]).
pub(crate) fn toggle(app: &PhotocraftApp) -> serde_json::Value {
    if is_open() {
        close();
    } else {
        open(app);
    }
    json!({"open": is_open()})
}

/// The Effects menu's Looks tab: a saved Look's row id is this plus its path in the library.
pub(crate) const ITEM_PREFIX: &str = "hrLook:";

/// The saved Looks (path, name), for the Effects menu's Looks tab.
pub(crate) fn saved() -> Vec<(String, String)> {
    with(|s| {
        if s.lib.is_none() {
            reload(s);
        }
        s.lib.as_ref().map(|l| l.looks.iter().map(|x| (x.rel.clone(), x.name.clone())).collect()).unwrap_or_default()
    })
}

/// A Looks-tab row picked in the Effects menu: inserts that Look. False for any other id.
pub(crate) fn run_item(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) -> bool {
    let Some(rel) = id.strip_prefix(ITEM_PREFIX) else { return false };
    if let Err(e) = insert(app, ctx, rel) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    true
}

/// Whether the library is open.
pub(crate) fn is_open() -> bool {
    with(|s| s.open)
}

/// Open the library with the save form for the Look at `index` of `layer` (a Look's right-click
/// Save to Library…, its Properties button).
pub(crate) fn open_save(app: &mut PhotocraftApp, ctx: &egui::Context, layer: LayerId, index: usize) {
    let name = app
        .session
        .active()
        .and_then(|st| st.doc.layer(layer))
        .and_then(|l| l.filter_stack())
        .and_then(|sm| sm.smart_filters.get(index))
        .filter(|f| look::is_look(f))
        .map(look::look_name)
        .unwrap_or_else(|| "Look".into());
    open(app);
    with(|s| {
        let folder = match &s.show {
            Show::Folder(f) => f.clone(),
            _ => String::new(),
        };
        s.save = Some(SaveForm { layer, index, name, folder, focus: true });
    });
    ctx.request_repaint();
}

/// The library button next to fx in the Layers panel's footer; draws the popover above it.
pub(crate) fn button(app: &mut PhotocraftApp, ui: &mut egui::Ui, size: f32) {
    let showing = is_open();
    let tip = tl!("Looks library");
    let b = icons::button(ui, "swatch-book", size, showing, tip);
    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    let frame = app.frame;
    with(|s| s.anchor = Some((b.rect, frame)));
    if b.clicked() {
        if showing {
            close();
        } else {
            open(app);
        }
    }
}

fn close() {
    with(|s| {
        s.open = false;
        s.save = None;
        s.new_folder = None;
        s.drag = None;
        s.hover = None;
    });
}

/// The popover and the Undo toast, each frame (from the app's frame, after the panels).
pub(crate) fn frame(app: &mut PhotocraftApp, ctx: &egui::Context) {
    toast(app, ctx);
    if !is_open() {
        return;
    }
    let t = Tokens::get(ctx);
    let frame_now = app.frame;
    let anchor = with(|s| s.anchor).filter(|(_, f)| f + 2 >= frame_now).map(|(r, _)| r);
    let content = ctx.content_rect();
    let pos = match anchor {
        Some(a) => Pos2::new((a.left() - 8.0).clamp(content.left() + 8.0, (content.right() - WIDTH - 8.0).max(content.left() + 8.0)), a.top() - 8.0),
        None => content.center() + vec2(-WIDTH / 2.0, 200.0),
    };
    let mut hovered: Option<String> = None;
    let mut acts: Vec<Act> = Vec::new();
    let area = egui::Area::new(Id::unique("hr-looks-library")).order(egui::Order::Foreground).pivot(Align2::LEFT_BOTTOM).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(PAD)
            .show(ui, |ui| {
                ui.set_width(WIDTH - 2.0 * PAD);
                body(app, ui, &t, &mut hovered, &mut acts);
            });
    });
    // Leaving a card ends its preview at once.
    let frame_nr = app.frame;
    let target = app.session.active().and_then(|st| st.active_layer.map(|l| (st.doc.id, st.revision, l)));
    with(|s| {
        let lib_look = |rel: &str| s.lib.as_ref().and_then(|l| l.looks.iter().find(|x| x.rel == rel)).map(|x| x.look.clone());
        match (hovered.as_deref(), target) {
            (Some(rel), Some((doc, revision, layer))) if s.drag.is_none() => {
                let same = s.hover.as_ref().is_some_and(|h| h.rel == rel && h.doc == doc && h.revision == revision && h.layer == layer);
                if same {
                    if let Some(h) = s.hover.as_mut() {
                        h.frame = frame_nr;
                    }
                } else if let Some(look) = lib_look(rel) {
                    s.hover = Some(Hover { doc, revision, layer, rel: rel.to_string(), look, frame: frame_nr, shown: None });
                }
            }
            _ => s.hover = None,
        }
    });
    for a in acts {
        run(app, ctx, a);
    }
    // Esc, or a click outside the popover (and its button), closes it.
    let (esc, clicked_outside) = ctx.input(|i| {
        let out = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !anchor.is_some_and(|a| a.contains(p)));
        (i.key_pressed(Key::Escape), out)
    });
    let menu_open = egui::Popup::is_any_open(ctx);
    let fresh = with(|s| s.opened + 1 >= frame_nr);
    if esc && !menu_open {
        if with(|s| s.save.is_some() || s.new_folder.is_some()) {
            with(|s| {
                s.save = None;
                s.new_folder = None;
            });
        } else {
            close();
        }
    } else if clicked_outside && !menu_open && !fresh {
        close();
    }
}

/// What a click in the popover asks for, run after drawing.
enum Act {
    Insert(String),
    Favourite(String, bool),
    Move(String, String),
    Reveal(Option<String>),
    Delete(String),
    NewFolder(String),
    Save,
    Order(String, String),
}

fn body(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: &Tokens, hovered: &mut Option<String>, acts: &mut Vec<Act>) {
    let (count, folders) = with(|s| s.lib.as_ref().map_or((0, Vec::new()), |l| (l.looks.len(), l.folders.clone())));
    // Header: title, count, close.
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Looks")).color(t.text).font(crate::theme::semibold(14.0)));
        chip_label(ui, t, &count.to_string());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icons::button(ui, "x", 22.0, false, tl!("Close")).clicked() {
                close();
            }
        });
    });
    ui.add_space(8.0);
    // Search.
    with(|s| {
        let field = egui::TextEdit::singleline(&mut s.query).hint_text(tl!("Search Looks and effects")).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0));
        ui.add(field);
    });
    ui.add_space(8.0);
    // Folder chips.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let show = with(|s| s.show.clone());
        if chip(ui, t, tl!("All"), show == Show::All).clicked() {
            with(|s| s.show = Show::All);
        }
        if chip(ui, t, &format!("★ {}", tl!("Favourites")), show == Show::Favourites).clicked() {
            with(|s| s.show = Show::Favourites);
        }
        for f in &folders {
            if chip(ui, t, f, show == Show::Folder(f.clone())).clicked() {
                with(|s| s.show = Show::Folder(f.clone()));
            }
        }
        let editing = with(|s| s.new_folder.is_some());
        if editing {
            let mut done = None;
            with(|s| {
                if let Some(name) = s.new_folder.as_mut() {
                    let r = ui.add(egui::TextEdit::singleline(name).hint_text(tl!("Folder name")).desired_width(110.0));
                    if !r.has_focus() && !r.lost_focus() {
                        r.request_focus();
                    }
                    if r.lost_focus() {
                        done = Some(ui.input(|i| i.key_pressed(Key::Enter)).then(|| name.trim().to_string()).filter(|n| !n.is_empty()));
                    }
                }
            });
            if let Some(name) = done {
                with(|s| s.new_folder = None);
                if let Some(name) = name {
                    acts.push(Act::NewFolder(name));
                }
            }
        } else if dashed_chip(ui, t, &format!("+ {}", tl!("New folder"))).clicked() {
            with(|s| s.new_folder = Some(String::new()));
        }
    });
    ui.add_space(10.0);
    grid(app, ui, t, hovered, acts, &folders);
    if let Some(e) = with(|s| s.error.clone()) {
        ui.add_space(6.0);
        ui.label(RichText::new(e).color(t.danger).size(12.0));
    }
    ui.add_space(8.0);
    ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, t.separator));
    ui.add_space(8.0);
    footer(app, ui, t, acts, &folders);
}

/// The Looks the search and chips leave.
fn visible(s: &State) -> Vec<Saved> {
    let Some(lib) = &s.lib else { return Vec::new() };
    let q = s.query.trim().to_lowercase();
    lib.looks
        .iter()
        .filter(|l| match &s.show {
            Show::All => true,
            Show::Favourites => l.favourite,
            Show::Folder(f) => l.folder == *f,
        })
        .filter(|l| {
            q.is_empty()
                || l.name.to_lowercase().contains(&q)
                || l.folder.to_lowercase().contains(&q)
                || s.effects.get(&l.rel).is_some_and(|e| e.iter().any(|n| n.to_lowercase().contains(&q)))
        })
        .cloned()
        .collect()
}

fn grid(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: &Tokens, hovered: &mut Option<String>, acts: &mut Vec<Act>, folders: &[String]) {
    let (looks, total) = with(|s| (visible(s), s.lib.as_ref().map_or(0, |l| l.looks.len())));
    if total == 0 {
        empty(ui, t, tl!("No Looks yet"), tl!("Select effects in Layers and press Ctrl+G to make a Look, then press Save selected Look."));
        return;
    }
    if looks.is_empty() {
        empty(ui, t, tl!("No Looks found"), tl!("Try another name, effect or folder."));
        return;
    }
    let can_insert = app.session.is_enabled(look::INSERT) || app.session.is_enabled(look::LOOK);
    let card_w = ((WIDTH - 2.0 * PAD) - GAP * (COLUMNS as f32 - 1.0)) / COLUMNS as f32;
    let thumb_h = (card_w * 0.72).round();
    let card_h = thumb_h + 44.0;
    egui::ScrollArea::vertical().max_height(GRID_MAX).auto_shrink([false, true]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for row in looks.chunks(COLUMNS) {
            ui.horizontal(|ui| {
                for l in row {
                    let r = card(ui, t, l, vec2(card_w, card_h), thumb_h, can_insert, acts);
                    if r.hovered() || r.contains_pointer() {
                        *hovered = Some(l.rel.clone());
                    }
                    // Drag to order: drop on another card puts it there.
                    if r.drag_started() {
                        with(|s| s.drag = Some(l.rel.clone()));
                    }
                    if let Some(from) = with(|s| s.drag.clone())
                        && from != l.rel
                        && r.contains_pointer()
                    {
                        ui.painter().rect_stroke(r.rect, t.radius, Stroke::new(2.0, t.accent), egui::StrokeKind::Outside);
                        if ui.input(|i| i.pointer.any_released()) {
                            acts.push(Act::Order(from, l.rel.clone()));
                        }
                    }
                    r.context_menu(|ui| card_menu(ui, l, folders, can_insert, acts));
                }
            });
        }
    });
    if ui.input(|i| i.pointer.any_released()) {
        with(|s| s.drag = None);
    }
}

fn card(ui: &mut egui::Ui, t: &Tokens, l: &Saved, size: egui::Vec2, thumb_h: f32, can_insert: bool, acts: &mut Vec<Act>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let hot = r.hovered() && can_insert;
    let p = ui.painter_at(rect.expand(2.0));
    let radius = CornerRadius::same(t.radius.clamp(0.0, 255.0) as u8);
    p.rect(rect, radius, if hot { t.hover } else { t.field }, Stroke::new(1.0, if hot { t.accent_border } else { t.field_border }), egui::StrokeKind::Inside);
    let thumb = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(rect.width() - 8.0, thumb_h - 4.0));
    match texture(ui.ctx(), l) {
        Some(tex) => {
            // Cover the box, cropped to its shape.
            let ts = tex.size_vec2();
            let scale = (thumb.width() / ts.x).max(thumb.height() / ts.y);
            let shown = vec2(thumb.width() / (ts.x * scale), thumb.height() / (ts.y * scale));
            let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), shown);
            egui::Image::new(&tex).uv(uv).corner_radius(CornerRadius::same((t.radius_sm).clamp(0.0, 255.0) as u8)).paint_at(ui, thumb);
        }
        None => {
            p.rect_filled(thumb, CornerRadius::same(t.radius_sm.clamp(0.0, 255.0) as u8), t.dock);
            icons::paint(ui, Rect::from_center_size(thumb.center(), vec2(22.0, 22.0)), "layers", 22.0, t.text_faint);
        }
    }
    // Favourite star, top right of the picture.
    let star = Rect::from_min_size(egui::pos2(thumb.right() - 24.0, thumb.top() + 4.0), vec2(20.0, 20.0));
    let star_r = ui.interact(star, Id::unique("hr-look-star").with(&l.rel), Sense::click());
    if l.favourite || r.hovered() || star_r.hovered() {
        p.circle_filled(star.center(), 10.0, Color32::from_black_alpha(120));
        let name = if l.favourite { "star-filled" } else { "star" };
        icons::paint(ui, Rect::from_center_size(star.center(), vec2(13.0, 13.0)), name, 13.0, if l.favourite { t.warning } else { Color32::WHITE });
    }
    let fav_tip = if l.favourite { tl!("Remove from Favourites") } else { tl!("Add to Favourites") };
    if star_r.on_hover_text(fav_tip).clicked() {
        acts.push(Act::Favourite(l.rel.clone(), !l.favourite));
    } else if r.clicked() && can_insert {
        acts.push(Act::Insert(l.rel.clone()));
    }
    let text_left = rect.left() + 8.0;
    let name_y = thumb.bottom() + 8.0;
    let name = p.layout_no_wrap(l.name.clone(), crate::theme::semibold(12.0), t.text);
    let name = elide(&p, name, &l.name, rect.width() - 16.0, crate::theme::semibold(12.0), t.text);
    p.galley(egui::pos2(text_left, name_y), name, t.text);
    let n = with(|s| s.effects.get(&l.rel).map_or(0, Vec::len));
    let effects = if n == 1 { tl!("1 effect").to_string() } else { crate::i18n::fmt(tl!("{n} effects"), &[("n", &n.to_string())]) };
    let sub = if l.folder.is_empty() { effects } else { format!("{effects} · {}", l.folder) };
    let sub_g = p.layout_no_wrap(sub.clone(), egui::FontId::proportional(11.0), t.text_dim);
    let sub_g = elide(&p, sub_g, &sub, rect.width() - 16.0, egui::FontId::proportional(11.0), t.text_dim);
    p.galley(egui::pos2(text_left, name_y + 17.0), sub_g, t.text_dim);
    let tip = with(|s| s.effects.get(&l.rel).map(|e| e.join("\n")).unwrap_or_default());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, can_insert, &l.name));
    if tip.is_empty() { r } else { r.on_hover_text_at_pointer(tip) }
}

/// `galley` cut with "…" to fit `width`.
fn elide(p: &egui::Painter, galley: Arc<egui::Galley>, text: &str, width: f32, font: egui::FontId, color: Color32) -> Arc<egui::Galley> {
    if galley.size().x <= width {
        return galley;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut n = chars.len();
    while n > 1 {
        n -= 1;
        let s: String = chars[..n].iter().collect::<String>() + "…";
        let g = p.layout_no_wrap(s, font.clone(), color);
        if g.size().x <= width {
            return g;
        }
    }
    galley
}

fn texture(ctx: &egui::Context, l: &Saved) -> Option<egui::TextureHandle> {
    if let Some(t) = with(|s| s.thumbs.get(&l.rel).cloned()) {
        return Some(t);
    }
    let (w, h, px) = l.thumb.as_ref()?;
    let img = egui::ColorImage::from_rgba_unmultiplied([*w, *h], px);
    let tex = ctx.load_texture(format!("hr-look-{}", l.rel), img, egui::TextureOptions::LINEAR);
    with(|s| s.thumbs.insert(l.rel.clone(), tex.clone()));
    Some(tex)
}

fn card_menu(ui: &mut egui::Ui, l: &Saved, folders: &[String], can_insert: bool, acts: &mut Vec<Act>) {
    if ui.add_enabled(can_insert, egui::Button::new(tl!("Insert"))).clicked() {
        acts.push(Act::Insert(l.rel.clone()));
        ui.close();
    }
    let fav = if l.favourite { tl!("Remove from Favourites") } else { tl!("Add to Favourites") };
    if ui.button(fav).clicked() {
        acts.push(Act::Favourite(l.rel.clone(), !l.favourite));
        ui.close();
    }
    ui.menu_button(tl!("Move to"), |ui| {
        if ui.add_enabled(!l.folder.is_empty(), egui::Button::new(tl!("No folder"))).clicked() {
            acts.push(Act::Move(l.rel.clone(), String::new()));
            ui.close();
        }
        for f in folders {
            if ui.add_enabled(*f != l.folder, egui::Button::new(f)).clicked() {
                acts.push(Act::Move(l.rel.clone(), f.clone()));
                ui.close();
            }
        }
    });
    if ui.button(reveal_label()).clicked() {
        acts.push(Act::Reveal(Some(l.rel.clone())));
        ui.close();
    }
    ui.separator();
    if ui.button(tl!("Delete")).clicked() {
        acts.push(Act::Delete(l.rel.clone()));
        ui.close();
    }
}

fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") { tl!("Show in Finder") } else { tl!("Show in Explorer") }
}

fn empty(ui: &mut egui::Ui, t: &Tokens, title: &str, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(22.0);
        ui.add(icons::image("swatch-book", 28.0, t.text_faint));
        ui.add_space(8.0);
        ui.label(RichText::new(title).color(t.text).font(crate::theme::semibold(13.0)));
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(text).color(t.text_dim).size(12.0)).wrap());
        ui.add_space(22.0);
    });
}

/// The selected Look in Properties or Layers: (layer, index).
fn selected_look(app: &PhotocraftApp, ctx: &egui::Context) -> Option<(LayerId, usize)> {
    let (layer, index) = super::hr_fx_props::selected_filter(ctx)?;
    let st = app.session.active()?;
    let f = st.doc.layer(LayerId(layer))?.filter_stack()?.smart_filters.get(index)?;
    look::is_look(f).then_some((LayerId(layer), index))
}

fn footer(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: &Tokens, acts: &mut Vec<Act>, folders: &[String]) {
    let form = with(|s| s.save.is_some());
    if form {
        save_form(ui, t, acts, folders);
        return;
    }
    let selected = selected_look(app, ui.ctx());
    ui.horizontal(|ui| {
        let folder = icons::button(ui, "folder", 22.0, false, reveal_label());
        if folder.clicked() {
            acts.push(Act::Reveal(None));
        }
        let path = if cfg!(windows) { r"Documents\Imagine\Looks" } else { "Documents/Imagine/Looks" };
        ui.label(RichText::new(path).font(crate::theme::mono(11.0)).color(t.text_dim));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(tl!("Save selected Look")).color(t.primary_text).size(12.0)).fill(t.primary_bg).corner_radius(t.radius_sm);
            let r = ui.add_enabled(selected.is_some(), b);
            let r = if selected.is_none() { r.on_disabled_hover_text(tl!("Select a Look in Layers first")) } else { r };
            if r.clicked()
                && let Some((layer, index)) = selected
            {
                let name = app.session.active().and_then(|st| st.doc.layer(layer)?.filter_stack()?.smart_filters.get(index).map(look::look_name)).unwrap_or_else(|| "Look".into());
                with(|s| {
                    let folder = if let Show::Folder(f) = &s.show { f.clone() } else { String::new() };
                    s.save = Some(SaveForm { layer, index, name, folder, focus: true });
                });
            }
        });
    });
}

fn save_form(ui: &mut egui::Ui, t: &Tokens, acts: &mut Vec<Act>, folders: &[String]) {
    let mut cancel = false;
    ui.horizontal(|ui| {
        with(|s| {
            let Some(f) = s.save.as_mut() else { return };
            let r = ui.add(egui::TextEdit::singleline(&mut f.name).hint_text(tl!("Name")).desired_width(150.0));
            if f.focus {
                r.request_focus();
                f.focus = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                acts.push(Act::Save);
            }
            let shown = if f.folder.is_empty() { tl!("No folder").to_string() } else { f.folder.clone() };
            craft_ui::ComboBox::from_id_salt("hr-look-save-folder").selected_text(shown).width(110.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut f.folder, String::new(), tl!("No folder"));
                for name in folders {
                    ui.selectable_value(&mut f.folder, name.clone(), name);
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(RichText::new(tl!("Save")).color(t.primary_text).size(12.0)).fill(t.primary_bg).corner_radius(t.radius_sm);
            if ui.add(b).clicked() {
                acts.push(Act::Save);
            }
            if ui.button(tl!("Cancel")).clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        with(|s| s.save = None);
    }
}

fn chip(ui: &mut egui::Ui, t: &Tokens, label: &str, on: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(label).size(12.0).color(if on { t.accent_text } else { t.text_dim }))
        .fill(if on { t.accent_soft } else { t.field })
        .stroke(Stroke::new(1.0, if on { t.accent_border } else { t.field_border }))
        .corner_radius(CornerRadius::same(255));
    let r = ui.add(b);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    r
}

fn dashed_chip(ui: &mut egui::Ui, t: &Tokens, label: &str) -> egui::Response {
    let b = egui::Button::new(RichText::new(label).size(12.0).color(t.text_dim)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(255));
    let r = ui.add(b);
    let rr = r.rect.shrink(0.5);
    let pts = [rr.left_top(), rr.right_top(), rr.right_bottom(), rr.left_bottom(), rr.left_top()];
    ui.painter().extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, t.field_border), 4.0, 3.0));
    r
}

fn chip_label(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    egui::Frame::NONE.fill(t.field).corner_radius(CornerRadius::same(255)).inner_margin(egui::Margin::symmetric(7, 1)).show(ui, |ui| {
        ui.label(RichText::new(text).size(11.0).color(t.text_dim));
    });
}

fn run(app: &mut PhotocraftApp, ctx: &egui::Context, a: Act) {
    let result: Result<(), String> = match a {
        Act::Insert(rel) => insert(app, ctx, &rel),
        Act::Favourite(rel, on) => store::set_favourite(&rel, on),
        Act::Move(rel, folder) => store::move_to(&rel, &folder).map(|_| ()),
        Act::Reveal(rel) => store::reveal(rel.as_deref()),
        Act::Delete(rel) => store::delete(&rel),
        Act::NewFolder(name) => store::new_folder(&name).map(|f| with(|s| s.show = Show::Folder(f))),
        Act::Save => save(app, ctx),
        Act::Order(from, to) => reorder(&from, &to),
    };
    with(|s| {
        s.error = result.err();
        reload(s);
    });
    ctx.request_repaint();
}

fn insert(app: &mut PhotocraftApp, ctx: &egui::Context, rel: &str) -> Result<(), String> {
    let (lk, name) = with(|s| s.lib.as_ref().and_then(|l| l.looks.iter().find(|x| x.rel == rel)).map(|x| (x.look.clone(), x.name.clone()))).ok_or("That Look is gone")?;
    let mut look = lk;
    if let Some(o) = look.as_object_mut() {
        o.remove("thumb");
    }
    let layer = app.session.active().and_then(|st| st.active_layer).ok_or("Select a layer first")?;
    let out = app.run(look::INSERT, json!({"layer": layer.0, "look": look}))?;
    if let Some(index) = out.get("index").and_then(Value::as_u64) {
        super::hr_fx_props::reveal_filter(app, ctx, layer, index as usize);
    }
    close();
    with(|s| s.toast = Some((name, Instant::now())));
    Ok(())
}

fn save(app: &mut PhotocraftApp, ctx: &egui::Context) -> Result<(), String> {
    let Some((layer, index, name, folder)) = with(|s| s.save.as_ref().map(|f| (f.layer, f.index, f.name.trim().to_string(), f.folder.clone()))) else { return Ok(()) };
    if name.is_empty() {
        return Err(tl!("Give the Look a name").into());
    }
    let look = app.run(look::EXPORT, json!({"layer": layer.0, "index": index}))?;
    let thumb = app.session.active().map(|st| {
        let img = photocraft_compose::thumbnail(&st.doc, store::THUMB);
        (img.width as usize, img.height as usize, img.pixels)
    });
    let rel = store::save(&name, &folder, look, thumb)?;
    with(|s| {
        s.save = None;
        s.thumbs.remove(&rel);
        s.show = if folder.is_empty() { Show::All } else { Show::Folder(store::safe_name(&folder)) };
    });
    ctx.request_repaint();
    Ok(())
}

fn reorder(from: &str, to: &str) -> Result<(), String> {
    let mut rels: Vec<String> = with(|s| s.lib.as_ref().map(|l| l.looks.iter().map(|x| x.rel.clone()).collect()).unwrap_or_default());
    let Some(a) = rels.iter().position(|r| r == from) else { return Ok(()) };
    let moved = rels.remove(a);
    let b = rels.iter().position(|r| r == to).map_or(rels.len(), |b| if b >= a { b + 1 } else { b });
    rels.insert(b.min(rels.len()), moved);
    with(|s| s.drag = None);
    store::set_order(&rels)
}

/// The Undo toast after an insert.
fn toast(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some((name, at)) = with(|s| s.toast.clone()) else { return };
    if at.elapsed() > TOAST {
        with(|s| s.toast = None);
        return;
    }
    let t = Tokens::get(ctx);
    let title = crate::i18n::fmt(tl!("Look {name} added"), &[("name", &name)]);
    let mut undo = false;
    let r = crate::widgets::hr_toast::show(ctx, Id::unique("hr-look-toast"), &t, &title, "", |ui| {
        undo = crate::widgets::hr_toast::button(ui, &t, tl!("Undo"));
    });
    if r.hovered() {
        with(|s| s.toast = Some((name.clone(), Instant::now())));
    }
    if undo {
        if let Err(e) = app.run("edit.undo", json!({})) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        with(|s| s.toast = None);
    }
    ctx.request_repaint_after(Duration::from_millis(250));
}

/// The document to show while a Look is hovered in the library (`canvas::display_doc`).
pub(crate) fn display_doc(app: &mut PhotocraftApp, idx: usize) -> Option<(Arc<Document>, u64)> {
    let frame = app.frame;
    let st = app.session.documents().get(idx)?;
    let (doc_id, revision, doc) = (st.doc.id, st.revision, st.doc.clone());
    with(|s| {
        let h = s.hover.as_mut().filter(|h| h.doc == doc_id && h.revision == revision && h.frame + 1 >= frame)?;
        let key = preview_key(revision, h.layer, &h.rel);
        if let Some((k, shown)) = &h.shown
            && *k == key
        {
            return shown.clone().map(|d| (d, key));
        }
        let shown = match look::preview(&doc, h.layer, &h.look) {
            Ok(d) => Some(Arc::new(photocraft_engine::mode_cmds::display_document(&d).unwrap_or(d))),
            Err(e) => {
                log::warn!("Look preview: {e}");
                None
            }
        };
        h.shown = Some((key, shown.clone()));
        shown.map(|d| (d, key))
    })
}

fn preview_key(revision: u64, layer: LayerId, rel: &str) -> u64 {
    let seed = revision.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ layer.0.rotate_left(17);
    let h = rel.bytes().fold(seed, |h, b| h.wrapping_mul(0x100_0000_01b3) ^ u64::from(b));
    (h & ((1 << 36) - 1)) | BASE
}

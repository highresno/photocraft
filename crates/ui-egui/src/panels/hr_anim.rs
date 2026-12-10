//! fork: Animation mode (UPSTREAM.md › Animation mode), the third side of the Pixel / Vector
//! switch. It opens a compact timeline at the bottom of the window: the layers in Layers order,
//! and under each only the properties that are animated, with their keyframes. Value fields of
//! animated properties are coloured like Blender's (yellow on a key, green between keys, orange
//! changed but not keyed); K over a field keys it, Alt+K removes the key, right-click offers both.
//! Keys behave like After Effects' (F9 Easy Ease, Shift+F9 in, Ctrl+Shift+F9 out, Ctrl-click
//! linear, Ctrl+Alt+H hold). Every change runs an engine `anim.*` or `timeline.*` command, so the
//! control channel can do all of it too.

use std::collections::BTreeSet;

use egui::{Align2, Color32, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use photocraft_doc::LayerId;
use photocraft_doc::hr_anim::{HrFieldState, HrKey, HrProp};
use serde_json::{Value, json};

use super::hr_anim_rows::{MASK_LINE, Row, collect};
use crate::PhotocraftApp;
use crate::theme::{self, Tokens};

// Blender's state colours for animated values: shared tokens (`hr_tokens::anim`).
use crate::hr_tokens::anim::{ANIM, ANIM_INK, ANIM_TEXT, KEY, KEY_INK, PEND, PEND_INK, REC};
use crate::hr_tokens::{anim, with_alpha};

/// Width of the names column, row heights, the ruler and the header.
const LC: f32 = 230.0;
const ROW_H: f32 = 22.0;
const RULER_H: f32 = 24.0;
const HEAD_H: f32 = 34.0;
const BAR: f32 = 6.0;

/// The three sides of the switch at the right of the title bar (and above the tool wheel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Pixel,
    Vector,
    Animation,
}

impl Mode {
    pub(crate) const ALL: [Mode; 3] = [Mode::Pixel, Mode::Vector, Mode::Animation];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::Pixel => "Pixel",
            Mode::Vector => "Vector",
            Mode::Animation => "Animation",
        }
    }

    /// fork: the shell command that switches to this mode, so Search and shortcuts reach it
    /// (UPSTREAM.md › Every feature in Search).
    pub(crate) fn command(self) -> &'static str {
        match self {
            Mode::Pixel => "view.hrPixelMode",
            Mode::Vector => "view.hrVectorMode",
            Mode::Animation => "view.hrAnimationMode",
        }
    }

    /// The mode command `id` switches to.
    pub(crate) fn from_command(id: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.command() == id)
    }

    pub(crate) fn tip(self) -> &'static str {
        match self {
            Mode::Pixel => "Pixel tools in the toolbar",
            Mode::Vector => "Vector tools in the toolbar",
            Mode::Animation => "Animate layers on a timeline",
        }
    }
}

pub(crate) fn mode(app: &PhotocraftApp) -> Mode {
    let o = &app.ui.tool_options;
    if o.hr_anim_mode {
        Mode::Animation
    } else if o.hr_vector_toolbar {
        Mode::Vector
    } else {
        Mode::Pixel
    }
}

/// Switch to `m`. Animation keeps the Pixel or Vector toolbar it was entered from.
pub(crate) fn set_mode(app: &mut PhotocraftApp, m: Mode) {
    match m {
        Mode::Animation => {
            if !app.ui.tool_options.hr_anim_mode {
                app.ui.tool_options.hr_anim_mode = true;
                app.ui.hr_anim.playing = false;
                ensure_timeline(app);
            }
        }
        Mode::Pixel | Mode::Vector => {
            app.ui.tool_options.hr_anim_mode = false;
            app.ui.hr_anim.playing = false;
            super::hr_vector_toolbar::set_mode(app, m == Mode::Vector);
        }
    }
}

pub(crate) fn active(app: &PhotocraftApp) -> bool {
    app.ui.tool_options.hr_anim_mode
}

/// One keyframe, as the engine's `keys` params name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRef {
    pub layer: u64,
    pub prop: HrProp,
    pub frame: u32,
}

impl KeyRef {
    fn json(&self) -> Value {
        json!({"layer": self.layer, "prop": self.prop.id(), "frame": self.frame})
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    Scrub,
    Keys {
        from: f32,
        delta: i64,
    },
    Marquee {
        start: Pos2,
        base: Vec<KeyRef>,
    },
    Range {
        end: bool,
    },
    Pan,
    /// Selected drawings moved (Alt: copied) by `delta` frames.
    Cells {
        from: f32,
        delta: i64,
        copy: bool,
    },
    /// A drawing's right edge: its new length.
    Edge {
        id: u64,
        start: u32,
        len: u32,
        from: f32,
        delta: i64,
    },
    HBar {
        grab: f32,
    },
    VBar {
        grab: f32,
    },
}

/// The timeline's view state (not saved).
#[derive(Clone, Debug, PartialEq)]
pub struct AnimUi {
    /// Auto Key: every value you change gets a keyframe.
    pub auto_key: bool,
    pub playing: bool,
    last_tick: f64,
    /// Points per frame.
    zoom: f32,
    /// The frame at the left edge of the track area (fractional).
    scroll_x: f32,
    scroll_y: f32,
    /// Layers whose property rows are folded away.
    closed: BTreeSet<u64>,
    pub(crate) sel: Vec<KeyRef>,
    /// Selected drawings of Drawing layers (layer ids).
    pub(crate) sel_cells: Vec<u64>,
    /// The easing panel's curve, and the selection it was read from.
    pub(crate) curve: [f32; 4],
    pub(crate) curve_for: Vec<KeyRef>,
    /// A preset being named (index when renaming) in the easing panel.
    pub(crate) naming: Option<(Option<usize>, String)>,
    pub(crate) naming_focus: bool,
    /// Export video choices: format index, whole timeline, size index.
    export: (usize, bool, usize),
    /// A video export running in the background.
    job: Option<ExportJob>,
    onion_shown: Option<(bool, Option<u64>)>,
    drag: Drag,
    /// The pointer was over the timeline last frame, or it was clicked last (for its keys).
    hovered: bool,
    focused: bool,
    wheel: f32,
    wheel_keys: f32,
    last_current: Option<usize>,
    fitted_for: Option<u64>,
    created_for: BTreeSet<u64>,
    track_w: f32,
}

impl Default for AnimUi {
    fn default() -> Self {
        AnimUi {
            auto_key: false,
            playing: false,
            last_tick: 0.0,
            zoom: 10.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            closed: BTreeSet::new(),
            sel: Vec::new(),
            sel_cells: Vec::new(),
            curve: [0.33, 0.0, 0.67, 1.0],
            curve_for: Vec::new(),
            naming: None,
            naming_focus: true,
            export: (0, false, 0),
            job: None,
            onion_shown: None,
            drag: Drag::None,
            hovered: false,
            focused: false,
            wheel: 0.0,
            wheel_keys: 0.0,
            last_current: None,
            fitted_for: None,
            created_for: BTreeSet::new(),
            track_w: 600.0,
        }
    }
}

/// A video export on its own thread: frames done, frames in all, a stop request, the outcome.
#[derive(Clone, Default)]
struct ExportJob(std::sync::Arc<ExportState>);

#[derive(Default)]
struct ExportState {
    done: std::sync::atomic::AtomicUsize,
    total: std::sync::atomic::AtomicUsize,
    cancel: std::sync::atomic::AtomicBool,
    result: std::sync::Mutex<Option<Result<Value, String>>>,
}

impl std::fmt::Debug for ExportJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExportJob")
    }
}

impl PartialEq for ExportJob {
    fn eq(&self, o: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0)
    }
}

impl ExportJob {
    fn progress(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.0.done.load(Relaxed), self.0.total.load(Relaxed))
    }
    fn take_result(&self) -> Option<Result<Value, String>> {
        self.0.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }
}

/// Start exporting the active document's animation in the background, so the app stays usable.
fn start_export(app: &mut PhotocraftApp, params: Value) -> Result<(), String> {
    if app.ui.hr_anim.job.is_some() {
        return Err("An export is already running.".into());
    }
    let base = photocraft_engine::cmd::hr_export_cmds::snapshot(&app.session).map_err(|e| e.to_string())?;
    let job = ExportJob::default();
    let state = job.0.clone();
    std::thread::Builder::new()
        .name("video-export".into())
        .spawn(move || {
            use std::sync::atomic::Ordering::Relaxed;
            let r = photocraft_engine::cmd::hr_export_cmds::render(base, &params, &|done, total| {
                state.done.store(done, Relaxed);
                state.total.store(total, Relaxed);
                !state.cancel.load(Relaxed)
            });
            *state.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r.map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
    app.ui.hr_anim.job = Some(job);
    Ok(())
}

/// Report a finished background export in the status bar; keep repainting while one runs.
fn poll_export(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(job) = app.ui.hr_anim.job.clone() else { return };
    match job.take_result() {
        Some(Ok(v)) => {
            app.ui.status = crate::i18n::fmt(crate::i18n::t("Exported {n} frames."), &[("n", &v["frames"].to_string())]);
            app.ui.status_error = false;
            app.ui.hr_anim.job = None;
        }
        Some(Err(e)) => {
            app.ui.status = e;
            app.ui.status_error = true;
            app.ui.hr_anim.job = None;
        }
        None => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
    }
}

/// Give the active document a timeline (once per document), so keys have somewhere to go.
fn ensure_timeline(app: &mut PhotocraftApp) {
    let Some(st) = app.session.active() else { return };
    if st.doc.timeline.is_some() {
        return;
    }
    let id = st.doc.id.0;
    if !app.ui.hr_anim.created_for.insert(id) {
        return;
    }
    let _ = app.run("timeline.create", json!({"duration": 120, "fps": 24.0}));
}

// ---------------------------------------------------------------------------------------------
// Value fields

/// What a value field shows for an animatable property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldTag {
    layer: LayerId,
    prop: HrProp,
    state: HrFieldState,
    keys: bool,
}

impl FieldTag {
    pub(crate) fn fill(&self) -> Option<Color32> {
        match self.state {
            HrFieldState::Static => None,
            HrFieldState::OnKey => Some(KEY),
            HrFieldState::Animated => Some(ANIM),
            HrFieldState::Changed => Some(PEND),
        }
    }

    pub(crate) fn ink(&self) -> Option<Color32> {
        match self.state {
            HrFieldState::Static => None,
            HrFieldState::OnKey => Some(KEY_INK),
            HrFieldState::Animated => Some(ANIM_INK),
            HrFieldState::Changed => Some(PEND_INK),
        }
    }
}

/// The tag for `prop` of `layer`: coloured whenever it is animated, keyable in Animation mode.
pub(crate) fn field_tag(app: &PhotocraftApp, layer: LayerId, prop: HrProp) -> Option<FieldTag> {
    let doc = &app.session.active()?.doc;
    doc.timeline.as_ref()?;
    let state = photocraft_doc::hr_anim::field_state(doc, layer, prop);
    let keys = active(app);
    (keys || state != HrFieldState::Static).then_some(FieldTag { layer, prop, state, keys })
}

fn next_tag_id() -> egui::Id {
    egui::Id::unique("hr-anim-next-field")
}
fn hovered_field_id() -> egui::Id {
    egui::Id::unique("hr-anim-hovered-field")
}
fn queue_id() -> egui::Id {
    egui::Id::unique("hr-anim-queue")
}

/// The next value field drawn this frame shows `tag`.
pub(crate) fn tag_next(ui: &Ui, tag: Option<FieldTag>) {
    let n = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| match tag {
        Some(t) => {
            d.insert_temp(next_tag_id(), (n, t));
        }
        None => {
            d.remove::<(u64, FieldTag)>(next_tag_id());
        }
    });
}

fn fx_tags_id() -> egui::Id {
    egui::Id::unique("hr-anim-fx-tags")
}

/// fork: tags for an effect's values (UPSTREAM.md › Lens Flare), for an editor that only knows
/// its fields: [`fx_tag`] hands them out by slot this frame.
pub(crate) fn set_fx_tags(app: &PhotocraftApp, ctx: &egui::Context, layer: LayerId, stage: u64, slots: &[u16]) {
    let n = ctx.cumulative_pass_nr();
    let tags: Vec<(u16, FieldTag)> = slots.iter().filter_map(|&slot| field_tag(app, layer, HrProp::Fx { stage, slot }).map(|t| (slot, t))).collect();
    ctx.data_mut(|d| d.insert_temp(fx_tags_id(), (n, tags)));
}

/// fork: the tag [`set_fx_tags`] gave `slot` this frame.
pub(crate) fn fx_tag(ctx: &egui::Context, slot: u16) -> Option<FieldTag> {
    let n = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<(u16, FieldTag)>)>(fx_tags_id()))
        .filter(|(at, _)| *at == n)
        .and_then(|(_, v)| v.into_iter().find(|(s, _)| *s == slot).map(|(_, t)| t))
}

/// Called by the value field: the tag meant for it, if any.
pub(crate) fn take_field_tag(ui: &Ui) -> Option<FieldTag> {
    let n = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| take(d, next_tag_id())).filter(|(at, _)| *at == n).map(|(_, t)| t)
}

fn take(d: &mut egui::util::IdTypeMap, id: egui::Id) -> Option<(u64, FieldTag)> {
    let v = d.get_temp::<(u64, FieldTag)>(id);
    d.remove::<(u64, FieldTag)>(id);
    v
}

/// Called by the value field once drawn: note it under the pointer (for K) and give it the
/// keyframe menu.
pub(crate) fn field_drawn(ui: &Ui, resp: &egui::Response, rect: Rect, tag: FieldTag) {
    if !tag.keys {
        return;
    }
    if ui.rect_contains_pointer(rect) {
        let n = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| d.insert_temp(hovered_field_id(), (n, tag)));
    }
    let on_key = tag.state == HrFieldState::OnKey;
    let animated = tag.state != HrFieldState::Static;
    let target = json!({"layer": tag.layer.0, "prop": tag.prop.id()});
    resp.context_menu(|ui| {
        if menu_row(ui, if on_key { "Replace Keyframe" } else { "Add Keyframe" }, "K") {
            queue(ui.ctx(), "anim.setKey", target.clone());
        }
        if ui.add_enabled(on_key, egui::Button::new(tl!("Delete Keyframe")).shortcut_text("Alt+K")).clicked() {
            queue(ui.ctx(), "anim.deleteKey", target.clone());
            ui.close();
        }
        if ui.add_enabled(animated, egui::Button::new(tl!("Clear Animation"))).clicked() {
            queue(ui.ctx(), "anim.clear", target.clone());
            ui.close();
        }
    });
}

fn menu_row(ui: &mut Ui, label: &str, keys: &str) -> bool {
    let clicked = ui.add(egui::Button::new(crate::i18n::t(label)).shortcut_text(keys)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn queue(ctx: &egui::Context, id: &str, params: Value) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(String, Value)>>(queue_id()).push((id.to_string(), params)));
}

/// The keyable field under the pointer last frame.
fn hovered_field(ctx: &egui::Context) -> Option<FieldTag> {
    let n = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, FieldTag)>(hovered_field_id())).filter(|(at, _)| at + 1 >= n).map(|(_, t)| t)
}

// ---------------------------------------------------------------------------------------------
// Every frame

/// Engine flags, queued field actions, playback and Ctrl + wheel steps. Runs every frame.
pub(crate) fn frame(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let on = active(app);
    let onion = app.ui.tool_options.hr_anim_onion;
    photocraft_engine::cmd::hr_anim_cmds::set_flags(on, app.ui.hr_anim.auto_key, app.ui.tool_options.hr_anim_key_on_change, onion);
    // The onion skin comes and goes with the mode and its button: show the frame again.
    let shown = Some((on && onion, app.session.active().map(|st| st.doc.id.0)));
    if app.ui.hr_anim.onion_shown != shown {
        app.ui.hr_anim.onion_shown = shown;
        if let Some(c) = timeline(app).map(|t| t.current) {
            let _ = app.run("timeline.setFrame", json!({ "frame": c }));
        }
    }
    poll_export(app, ctx);
    for (id, p) in ctx.data_mut(|d| d.remove_temp::<Vec<(String, Value)>>(queue_id())).unwrap_or_default() {
        run(app, &id, p);
    }
    if !on {
        app.ui.hr_anim.playing = false;
        return;
    }
    // Ctrl + wheel, taken out of the input in `wheel_hook`.
    let a = &mut app.ui.hr_anim;
    let (steps, key_steps) = (a.wheel.trunc(), a.wheel_keys.trunc());
    a.wheel -= steps;
    a.wheel_keys -= key_steps;
    if steps != 0.0 {
        step_frames(app, steps as i64);
    }
    if key_steps != 0.0 {
        jump_key(app, key_steps > 0.0);
    }
    playback(app, ctx);
}

/// Ctrl + wheel anywhere steps one frame per notch (wheel up = forward), Ctrl + Shift + wheel
/// jumps between keyframes; in Animation mode they replace the canvas's Ctrl + wheel. Called from
/// the raw input hook, before egui turns Ctrl + wheel into a zoom.
pub(crate) fn wheel_hook(app: &mut PhotocraftApp, raw: &mut egui::RawInput) {
    if !active(app) {
        return;
    }
    let a = &mut app.ui.hr_anim;
    raw.events.retain(|e| match e {
        egui::Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.ctrl || modifiers.command => {
            let per_notch = match unit {
                egui::MouseWheelUnit::Point => 50.0,
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 1.0,
            };
            let d = (delta.y + delta.x) / per_notch;
            if d.is_finite() {
                if modifiers.shift {
                    a.wheel_keys = (a.wheel_keys + d).clamp(-100.0, 100.0);
                } else {
                    a.wheel = (a.wheel + d).clamp(-10_000.0, 10_000.0);
                }
            }
            false
        }
        _ => true,
    });
}

fn run(app: &mut PhotocraftApp, id: &str, p: Value) {
    if let Err(e) = app.run(id, p) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn timeline(app: &PhotocraftApp) -> Option<&photocraft_doc::Timeline> {
    app.session.active()?.doc.timeline.as_ref()
}

fn set_frame(app: &mut PhotocraftApp, f: i64) {
    let Some(t) = timeline(app) else { return };
    let f = f.clamp(0, t.duration.saturating_sub(1) as i64);
    if f as usize != t.current {
        run(app, "timeline.setFrame", json!({"frame": f}));
    }
}

fn step_frames(app: &mut PhotocraftApp, d: i64) {
    app.ui.hr_anim.playing = false;
    if let Some(c) = timeline(app).map(|t| t.current as i64) {
        set_frame(app, c.saturating_add(d));
    }
}

/// All keyframe frames of the document, sorted.
fn key_frames(app: &PhotocraftApp) -> Vec<u32> {
    let mut v: Vec<u32> = timeline(app).map(|t| t.hr_tracks.iter().flat_map(|tr| tr.keys.iter().map(|k| k.frame)).collect()).unwrap_or_default();
    v.sort_unstable();
    v.dedup();
    v
}

fn jump_key(app: &mut PhotocraftApp, forward: bool) {
    app.ui.hr_anim.playing = false;
    let Some(c) = timeline(app).map(|t| t.current as u32) else { return };
    let keys = key_frames(app);
    let next = if forward { keys.iter().copied().find(|f| *f > c) } else { keys.iter().rev().copied().find(|f| *f < c) };
    if let Some(f) = next {
        set_frame(app, i64::from(f));
    }
}

fn playback(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !app.ui.hr_anim.playing {
        return;
    }
    let Some((fps, cur, ws, we)) = timeline(app).map(|t| (t.fps, t.current, t.work_start, t.work_end)) else {
        app.ui.hr_anim.playing = false;
        return;
    };
    let now = ctx.input(|i| i.time);
    let period = 1.0 / f64::from(fps.max(1.0));
    let a = &mut app.ui.hr_anim;
    if now - a.last_tick >= period {
        // Skip ahead when a frame took longer than one period, so playback keeps real time.
        let n = (((now - a.last_tick) / period).floor() as usize).clamp(1, 1000);
        a.last_tick = if now - a.last_tick > 4.0 * period { now } else { a.last_tick + n as f64 * period };
        let len = we.saturating_sub(ws).max(1);
        let next = if cur < ws || cur >= we { ws } else { ws + (cur - ws + n) % len };
        run(app, "timeline.setFrame", json!({"frame": next}));
    }
    ctx.request_repaint();
}

fn toggle_play(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let a = &mut app.ui.hr_anim;
    a.playing = !a.playing;
    a.last_tick = ctx.input(|i| i.time);
}

fn set_range(app: &mut PhotocraftApp, start: Option<i64>, end: Option<i64>) {
    let Some((d, ws, we)) = timeline(app).map(|t| (t.duration as i64, t.work_start as i64, t.work_end as i64)) else { return };
    // Start and End are shown inclusive, like Blender; the engine's end is exclusive.
    let mut s = start.unwrap_or(ws).max(0);
    let mut e = end.map(|e| e + 1).unwrap_or(we).max(1);
    if start.is_some() && s >= e {
        e = s + 1;
    }
    if end.is_some() && s >= e {
        s = e - 1;
    }
    let mut p = json!({"workStart": s, "workEnd": e});
    if e > d {
        p["duration"] = json!(e.min(1_000_000));
    }
    run(app, "timeline.setProps", p);
}

fn easing(app: &mut PhotocraftApp, kind: &str, keys: &[KeyRef]) {
    if keys.is_empty() {
        return;
    }
    let keys: Vec<Value> = keys.iter().map(KeyRef::json).collect();
    run(app, "anim.setEasing", json!({"keys": keys, "type": kind}));
}

/// Keyboard: K / Alt+K over a value field, F9 easing and Ctrl+Alt+H on selected keys, and the
/// timeline's own keys while the pointer is over it (Space plays, arrows step).
pub(crate) fn claim_keys(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !active(app) || ctx.text_edit_focused() || ctx.memory(|m| m.focused().is_some()) {
        return;
    }
    let take = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    if let Some(tag) = hovered_field(ctx) {
        let target = json!({"layer": tag.layer.0, "prop": tag.prop.id()});
        if take(Modifiers::ALT, Key::K) {
            run(app, "anim.deleteKey", target);
        } else if take(Modifiers::NONE, Key::K) {
            run(app, "anim.setKey", target);
        }
    }
    let cells = app.ui.hr_anim.sel_cells.clone();
    if !cells.is_empty()
        && app.ui.hr_anim.focused
        && app.ui.hr_anim.sel.is_empty()
        && (take(Modifiers::NONE, Key::Delete) || take(Modifiers::NONE, Key::Backspace))
    {
        app.ui.hr_anim.sel_cells.clear();
        run(app, "anim.deleteCells", json!({ "layers": cells }));
    }
    let sel = app.ui.hr_anim.sel.clone();
    if !sel.is_empty() {
        if take(Modifiers::COMMAND | Modifiers::SHIFT, Key::F9) {
            easing(app, "easeOut", &sel);
        } else if take(Modifiers::SHIFT, Key::F9) {
            easing(app, "easeIn", &sel);
        } else if take(Modifiers::NONE, Key::F9) {
            easing(app, "easyEase", &sel);
        }
        if take(Modifiers::COMMAND | Modifiers::ALT, Key::H) {
            easing(app, "hold", &sel);
        }
        if app.ui.hr_anim.focused && (take(Modifiers::NONE, Key::Delete) || take(Modifiers::NONE, Key::Backspace)) {
            let keys: Vec<Value> = sel.iter().map(KeyRef::json).collect();
            app.ui.hr_anim.sel.clear();
            run(app, "anim.deleteKeys", json!({ "keys": keys }));
            if !cells.is_empty() {
                app.ui.hr_anim.sel_cells.clear();
                run(app, "anim.deleteCells", json!({ "layers": cells }));
            }
        }
    }
    if take(Modifiers::COMMAND, Key::Home) {
        let c = timeline(app).map(|t| t.current as i64);
        set_range(app, c, None);
    }
    if take(Modifiers::COMMAND, Key::End) {
        let c = timeline(app).map(|t| t.current as i64);
        set_range(app, None, c);
    }
    let a = &app.ui.hr_anim;
    if !(a.hovered || a.focused) {
        return;
    }
    if take(Modifiers::NONE, Key::Space) {
        toggle_play(app, ctx);
    }
    let (ws, we) = timeline(app).map(|t| (t.work_start as i64, t.work_end as i64 - 1)).unwrap_or((0, 0));
    if take(Modifiers::SHIFT, Key::ArrowLeft) {
        app.ui.hr_anim.playing = false;
        set_frame(app, ws);
    } else if take(Modifiers::NONE, Key::ArrowLeft) {
        step_frames(app, -1);
    }
    if take(Modifiers::SHIFT, Key::ArrowRight) {
        app.ui.hr_anim.playing = false;
        set_frame(app, we);
    } else if take(Modifiers::NONE, Key::ArrowRight) {
        step_frames(app, 1);
    }
    if take(Modifiers::NONE, Key::ArrowUp) {
        jump_key(app, true);
    }
    if take(Modifiers::NONE, Key::ArrowDown) {
        jump_key(app, false);
    }
    if app.ui.hr_anim.hovered && take(Modifiers::NONE, Key::Home) {
        app.ui.hr_anim.fitted_for = None;
    }
}

/// After a video layer was added: show it on Animation mode's timeline.
pub(crate) fn after_video(app: &mut PhotocraftApp) {
    set_mode(app, Mode::Animation);
    app.ui.hr_anim.fitted_for = None;
}

/// File › Open (or a drop) of a video file: a new video layer in the open document, so you can
/// draw on it; with no document open, a new one the video's size first.
pub(crate) fn open_video(app: &mut PhotocraftApp, path: &str) -> Result<(), String> {
    if app.session.active().is_none() {
        let probe = photocraft_engine::hr_ffmpeg::probe(std::path::Path::new(path))?;
        let name = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Video").to_string();
        app.run("file.new", json!({"width": probe.width, "height": probe.height, "name": name, "background": "transparent"}))?;
    }
    app.run("layer.videoLayers.newVideoLayerFromFile", json!({ "path": path }))?;
    after_video(app);
    app.sync_views();
    Ok(())
}

/// A press with a painting tool on a Drawing layer (or one of its drawings) paints the drawing at
/// the playhead: with Auto Key on in Animation mode a frame without its own drawing gets a new
/// one; otherwise the drawing you see. Called before the press is checked and painted.
pub(crate) fn frame_press(app: &mut PhotocraftApp, tool: crate::state::Tool) {
    let Some(st) = app.session.active() else { return };
    let Some(id) = st.active_layer else { return };
    // fork: Mask per Frame: painting the mask with Auto Key gives the frame its own mask.
    if st.doc.timeline.is_some()
        && st.doc.layer(id).is_some_and(photocraft_doc::hr_mask_frames::is_on)
        && crate::canvas::paint_target(app) == json!("mask")
        && crate::rasterize_prompt::paints_pixels(app, tool)
    {
        if active(app) && app.ui.hr_anim.auto_key {
            run(app, "anim.maskDrawing", json!({ "layer": id.0, "auto": true }));
        }
        return;
    }
    if st.doc.timeline.is_none() || photocraft_engine::cmd::hr_frames_cmds::frames_of(&st.doc, id).is_none() {
        return;
    }
    let target = crate::canvas::paint_target(app);
    let mask = target == json!("mask");
    if !crate::rasterize_prompt::paints_pixels(app, tool) || !(mask || target == json!("pixels")) {
        return;
    }
    let auto = active(app) && app.ui.hr_anim.auto_key;
    if !mask {
        run(app, "anim.drawing", json!({ "auto": auto }));
        return;
    }
    // Painting the mask: it is the drawing's at the playhead, shown on the layer, so with Auto Key
    // the frame gets its own drawing (keeping the mask before it) and the layer's mask stays the
    // target.
    let Some(group) = app.session.active().and_then(|st| photocraft_engine::cmd::hr_frames_cmds::frames_of(&st.doc, id)) else { return };
    if auto {
        run(app, "anim.drawing", json!({ "auto": true }));
        if app.session.active().and_then(|st| st.active_layer) != Some(group) {
            let _ = app.run("layer.select", json!({ "layer": group.0 }));
        }
        app.ui.mask_target = true;
    }
}

// ---------------------------------------------------------------------------------------------
// The timeline panel

struct Snap {
    doc: u64,
    fps: f32,
    duration: usize,
    current: usize,
    ws: usize,
    we: usize,
    rows: Vec<Row>,
    active: Option<LayerId>,
    size: (u32, u32),
}

fn snapshot(app: &PhotocraftApp) -> Option<Snap> {
    let st = app.session.active()?;
    let t = st.doc.timeline.as_ref()?;
    let mut rows = Vec::new();
    collect(&st.doc, &st.doc.layers, 0, &mut rows);
    Some(Snap {
        doc: st.doc.id.0,
        fps: t.fps,
        duration: t.duration.max(1),
        current: t.current,
        ws: t.work_start,
        we: t.work_end.max(t.work_start + 1),
        rows,
        active: st.active_layer,
        size: (st.doc.size.width, st.doc.size.height),
    })
}

/// The bottom timeline, shown in Animation mode.
pub(crate) fn panel(app: &mut PhotocraftApp, ui: &mut Ui) {
    if !active(app) || app.session.active().is_none() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    egui::Panel::bottom("hr-anim-timeline")
        .resizable(true)
        .default_size(250.0)
        .size_range(120.0..=720.0)
        .frame(egui::Frame::NONE.fill(t.dock))
        .show(ui, |ui| body(app, ui));
}

fn body(app: &mut PhotocraftApp, ui: &mut Ui) {
    ensure_timeline(app);
    let t = Tokens::get(ui.ctx());
    let full = ui.max_rect();
    ui.allocate_rect(full, Sense::hover());
    let Some(snap) = snapshot(app) else {
        ui.painter().text(full.center(), Align2::CENTER_CENTER, tl!("Open a document to animate it."), theme::medium(12.0), t.text_faint);
        return;
    };
    let ctx = ui.ctx().clone();
    // Hover and focus for the timeline's keys (Space, arrows, Delete).
    let pointer_in = ui.rect_contains_pointer(full);
    app.ui.hr_anim.hovered = pointer_in;
    if ctx.input(|i| i.pointer.any_pressed()) {
        app.ui.hr_anim.focused = pointer_in;
    }
    let head = Rect::from_min_size(full.min, vec2(full.width(), HEAD_H));
    ui.painter().hline(full.x_range(), full.top() + 0.5, Stroke::new(1.0, t.separator));
    ui.painter().hline(full.x_range(), head.bottom() - 0.5, Stroke::new(1.0, t.separator));
    let mut acts: Vec<(String, Value)> = Vec::new();
    header(app, ui, &snap, head, &mut acts);
    let area = Rect::from_min_max(pos2(full.left(), head.bottom()), full.max);
    tracks(app, ui, &snap, area, &mut acts);
    for (id, p) in acts {
        if id == "hr.play" {
            toggle_play(app, &ctx);
        } else if id == "hr.prevKey" {
            jump_key(app, false);
        } else if id == "hr.nextKey" {
            jump_key(app, true);
        } else if id == "hr.range" {
            set_range(app, p.get("start").and_then(Value::as_i64), p.get("end").and_then(Value::as_i64));
        } else if id == "ui.maskTarget" {
            super::hr_mask_kit::set_layer_mask_target(app, p.as_bool().unwrap_or(false));
        } else {
            if id == "timeline.setFrame" {
                app.ui.hr_anim.playing = false;
            }
            run(app, &id, p);
        }
    }
}

#[derive(Clone, Copy)]
enum Glyph {
    Start,
    PrevKey,
    Play,
    Pause,
    NextKey,
    End,
}

fn glyph_button(ui: &mut Ui, g: Glyph, tip: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let resp = resp.on_hover_text(crate::i18n::t(tip));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t(tip)));
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
    }
    let c = rect.center();
    let ink = if resp.hovered() { t.text } else { t.icon };
    let p = ui.painter();
    let tri = |pts: Vec<Pos2>| Shape::convex_polygon(pts, ink, Stroke::NONE);
    let stroke = Stroke::new(1.5, ink);
    match g {
        Glyph::Start => {
            p.line_segment([c + vec2(-5.0, -6.0), c + vec2(-5.0, 6.0)], stroke);
            p.add(tri(vec![c + vec2(5.0, -6.0), c + vec2(5.0, 6.0), c + vec2(-3.0, 0.0)]));
        }
        Glyph::End => {
            p.line_segment([c + vec2(5.0, -6.0), c + vec2(5.0, 6.0)], stroke);
            p.add(tri(vec![c + vec2(-5.0, -6.0), c + vec2(3.0, 0.0), c + vec2(-5.0, 6.0)]));
        }
        Glyph::PrevKey => {
            p.line_segment([c + vec2(2.0, -5.0), c + vec2(-3.0, 0.0)], stroke);
            p.line_segment([c + vec2(-3.0, 0.0), c + vec2(2.0, 5.0)], stroke);
        }
        Glyph::NextKey => {
            p.line_segment([c + vec2(-2.0, -5.0), c + vec2(3.0, 0.0)], stroke);
            p.line_segment([c + vec2(3.0, 0.0), c + vec2(-2.0, 5.0)], stroke);
        }
        Glyph::Play => {
            p.add(tri(vec![c + vec2(-4.0, -6.0), c + vec2(6.0, 0.0), c + vec2(-4.0, 6.0)]));
        }
        Glyph::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-3.0, 0.0), vec2(3.0, 11.0)), 1.0, ink);
            p.rect_filled(Rect::from_center_size(c + vec2(3.0, 0.0), vec2(3.0, 11.0)), 1.0, ink);
        }
    }
    resp
}

fn vsep(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 18.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, t.separator));
}

/// Frames as `mm:ss:ff`.
fn timecode(frame: usize, fps: f32) -> String {
    let fps_i = (fps.round() as usize).max(1);
    let secs = frame / fps_i;
    format!("{:02}:{:02}:{:02}", secs / 60, secs % 60, frame % fps_i)
}

const FPS_CHOICES: [f32; 9] = [12.0, 15.0, 23.976, 24.0, 25.0, 29.97, 30.0, 50.0, 60.0];

fn fps_label(f: f32) -> String {
    if (f - f.round()).abs() < 1e-3 { format!("{} fps", f.round()) } else { format!("{f:.3} fps").replace("0 fps", " fps") }
}

fn header(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap, rect: Rect, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let inner = rect.shrink2(vec2(8.0, 4.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing.x = 4.0;
    let playing = app.ui.hr_anim.playing;
    if glyph_button(ui, Glyph::Start, "First frame (Shift+Left)").clicked() {
        acts.push(("timeline.setFrame".into(), json!({"frame": snap.ws})));
    }
    if glyph_button(ui, Glyph::PrevKey, "Previous keyframe (Down, or Ctrl+Shift+scroll)").clicked() {
        acts.push(("hr.prevKey".into(), Value::Null));
    }
    if glyph_button(ui, if playing { Glyph::Pause } else { Glyph::Play }, if playing { "Pause (Space)" } else { "Play (Space)" }).clicked() {
        acts.push(("hr.play".into(), Value::Null));
    }
    if glyph_button(ui, Glyph::NextKey, "Next keyframe (Up, or Ctrl+Shift+scroll)").clicked() {
        acts.push(("hr.nextKey".into(), Value::Null));
    }
    if glyph_button(ui, Glyph::End, "Last frame (Shift+Right)").clicked() {
        acts.push(("timeline.setFrame".into(), json!({"frame": snap.we.saturating_sub(1)})));
    }
    // Frame number and time.
    let (r, _) = ui.allocate_exact_size(vec2(150.0, 26.0), Sense::hover());
    let g = ui.painter().layout_no_wrap(format!("{:04}", snap.current), theme::mono(13.0), t.text);
    let gw = g.size().x;
    ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, t.text);
    ui.painter().text(pos2(r.left() + 14.0 + gw, r.center().y), Align2::LEFT_CENTER, timecode(snap.current, snap.fps), theme::mono(11.0), t.text_faint);
    vsep(ui);
    // Frame rate (per document).
    let mut choices: Vec<f32> = FPS_CHOICES.to_vec();
    if !choices.iter().any(|f| (f - snap.fps).abs() < 1e-3) {
        choices.push(snap.fps);
    }
    let labels: Vec<String> = choices.iter().map(|f| fps_label(*f)).collect();
    let options: Vec<(usize, &str)> = labels.iter().enumerate().map(|(i, l)| (i, l.as_str())).collect();
    let mut pick = choices.iter().position(|f| (f - snap.fps).abs() < 1e-3).unwrap_or(0);
    if crate::widgets::dropdown(ui, "hr-anim-fps", tl!("Frame rate"), &mut pick, &options, 92.0)
        && let Some(f) = choices.get(pick)
    {
        acts.push(("anim.setFps".into(), json!({"fps": f})));
    }
    vsep(ui);
    // Start and End, inclusive like Blender's.
    ui.label(egui::RichText::new(tl!("Start")).color(t.text_dim)).on_hover_text(tl!("First frame of the animation (Ctrl+Home sets it to the playhead)"));
    let mut s = snap.ws as f32;
    if crate::widgets::value_field(ui, &mut s, 0.0..=999_999.0, "", 60.0).changed() {
        acts.push(("hr.range".into(), json!({"start": s.round() as i64})));
    }
    ui.label(egui::RichText::new(tl!("End")).color(t.text_dim)).on_hover_text(tl!("Last frame of the animation (Ctrl+End sets it to the playhead)"));
    let mut e = snap.we.saturating_sub(1) as f32;
    if crate::widgets::value_field(ui, &mut e, 0.0..=999_999.0, "", 60.0).changed() {
        acts.push(("hr.range".into(), json!({"end": e.round() as i64})));
    }
    vsep(ui);
    auto_key_button(app, ui);
    // New drawing at the playhead, on the Drawing layer the active layer is or is a drawing of.
    let in_frames = app.session.active().and_then(|st| st.active_layer.map(|id| (st, id))).is_some_and(|(st, id)| {
        let doc = &st.doc;
        doc.layer(id).is_some_and(|l| photocraft_doc::hr_anim::is_frames(l) || photocraft_doc::hr_anim::cell(l).is_some())
    });
    if in_frames
        && ui
            .add(egui::Button::new(egui::RichText::new(tl!("New drawing")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0)))
            .on_hover_text(tl!("New drawing at the playhead on the selected Drawing layer"))
            .clicked()
    {
        acts.push(("anim.drawing".into(), json!({"auto": true})));
    }
    if snap.rows.iter().any(|r| r.cells.is_some()) {
        let on = app.ui.tool_options.hr_anim_onion;
        let ink = if on { t.accent_text } else { t.text_dim };
        let mut b = egui::Button::new(egui::RichText::new(tl!("Onion skin")).color(ink)).min_size(vec2(0.0, 26.0));
        b = if on { b.fill(t.accent_soft) } else { b.frame(false) };
        let r = ui.add(b).on_hover_text(tl!("Show the drawings before and after"));
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tl!("Onion skin")));
        if r.clicked() {
            app.ui.tool_options.hr_anim_onion = !on;
        }
    }
    export_button(app, ui, snap);
    let more = glyph_more(ui);
    egui::Popup::menu(&more).show(|ui| {
        let mut koc = app.ui.tool_options.hr_anim_key_on_change;
        if ui.checkbox(&mut koc, tl!("Animated values key on change")).changed() {
            app.ui.tool_options.hr_anim_key_on_change = koc;
        }
    });
}

/// Formats offered by Export video: engine id, name, note, file extension.
const EXPORTS: [(&str, &str, &str, &str); 6] = [
    ("prores422hq", "QuickTime MOV, ProRes 422 HQ", "For editing in Premiere, Resolve, Final Cut. Large files.", "mov"),
    ("prores4444", "QuickTime MOV, ProRes 4444", "Keeps transparency. For overlays and motion graphics.", "mov"),
    ("h264", "MP4, H.264", "Small file for sharing and the web.", "mp4"),
    ("webm", "WebM, VP9", "For the web, can keep transparency.", "webm"),
    ("gif", "Animated GIF", "Short loops, 256 colours.", "gif"),
    ("png", "PNG sequence", "One image per frame, with transparency.", "png"),
];
const SCALES: [(f64, &str); 3] = [(1.0, "100%"), (2.0, "200%"), (0.5, "50%")];

fn export_button(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap) {
    let t = Tokens::get(ui.ctx());
    // While an export runs: its progress and a way to stop it, in place of the button.
    if let Some(job) = app.ui.hr_anim.job.clone() {
        let (done, total) = job.progress();
        let text = crate::i18n::fmt(crate::i18n::t("Exporting {done} / {total}"), &[("done", &done.to_string()), ("total", &total.to_string())]);
        ui.add(egui::ProgressBar::new(if total == 0 { 0.0 } else { done as f32 / total as f32 }).desired_width(140.0).text(text));
        if ui.add(egui::Button::new(egui::RichText::new(tl!("Cancel")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0))).clicked() {
            job.0.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    }
    let resp = ui.add(egui::Button::new(egui::RichText::new(tl!("Export video…")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0)));
    let mut go = None;
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(320.0);
        let (mut fi, mut all, mut si) = app.ui.hr_anim.export;
        ui.label(egui::RichText::new(tl!("Format")).color(t.text_dim));
        for (i, (_, name, note, _)) in EXPORTS.iter().enumerate() {
            let r = ui.radio(fi == i, egui::RichText::new(crate::i18n::t(name)).color(t.text)).on_hover_text(crate::i18n::t(note));
            if r.clicked() {
                fi = i;
            }
            ui.label(egui::RichText::new(crate::i18n::t(note)).size(11.0).color(t.text_faint));
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Frames")).color(t.text_dim));
            let mut pick = usize::from(all);
            if crate::widgets::dropdown(ui, "hr-anim-export-range", tl!("Frames"), &mut pick, &[(0, tl!("Start to End")), (1, tl!("Whole timeline"))], 140.0) {
                all = pick == 1;
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Size")).color(t.text_dim));
            let w = snap.size.0 as f64;
            let h = snap.size.1 as f64;
            let labels: Vec<String> = SCALES.iter().map(|(k, pct)| format!("{} × {} ({pct})", (w * k).round(), (h * k).round())).collect();
            let opts: Vec<(usize, &str)> = labels.iter().enumerate().map(|(i, l)| (i, l.as_str())).collect();
            crate::widgets::dropdown(ui, "hr-anim-export-size", tl!("Size"), &mut si, &opts, 180.0);
        });
        app.ui.hr_anim.export = (fi, all, si);
        ui.add_space(4.0);
        if crate::widgets::primary_button(ui, tl!("Export"), 120.0).clicked() {
            go = Some((fi, all, si));
            ui.close();
        }
    });
    if let Some((fi, all, si)) = go {
        let _ = export_with(app, fi, all, si);
    }
}

/// Asks where to save and exports the video with format `fi`, all frames or Start to End, and
/// size `si` (the Export video menu's choices).
fn export_with(app: &mut PhotocraftApp, fi: usize, all: bool, si: usize) -> Result<Value, String> {
    let &(format, _, _, ext) = EXPORTS.get(fi).ok_or("unknown video format")?;
    let scale = SCALES.get(si).map_or(1.0, |s| s.0);
    let name = app.session.active().map_or_else(|| "Animation".to_string(), |st| st.doc.name.clone());
    let stem = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("Animation").to_string();
    app.pick_save(&format!("{stem}.{ext}"), move |app, path| {
        start_export(app, json!({"path": path, "format": format, "range": if all { "all" } else { "work" }, "scale": scale})).map(|()| Value::Null)
    })
}

/// fork: Export Video from Search: the last choices of the Export video menu (UPSTREAM.md ›
/// Every feature in Search).
pub(crate) fn export_video(app: &mut PhotocraftApp) -> Result<Value, String> {
    if app.ui.hr_anim.job.is_some() {
        return Err("a video export is already running".into());
    }
    let (fi, all, si) = app.ui.hr_anim.export;
    export_with(app, fi, all, si)
}

fn glyph_more(ui: &mut Ui) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let resp = resp.on_hover_text(tl!("Keyframe options"));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Keyframe options")));
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius_sm, t.hover);
    }
    for dx in [-6.0, 0.0, 6.0] {
        ui.painter().circle_filled(rect.center() + vec2(dx, 0.0), 1.4, t.icon);
    }
    resp
}

fn auto_key_button(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let on = app.ui.hr_anim.auto_key;
    let label = tl!("Auto Key");
    let g = ui.painter().layout_no_wrap(label.to_string(), theme::medium(12.0), t.text);
    let w = 10.0 + 10.0 + 6.0 + g.size().x + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let resp = resp.on_hover_text(tl!("Auto Key: every value you change gets a keyframe"));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let bg = if on {
        with_alpha(REC, 40)
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, t.radius_sm, bg);
    let dot = pos2(rect.left() + 15.0, rect.center().y);
    if on {
        ui.painter().circle_filled(dot, 7.0, with_alpha(REC, 50));
        ui.painter().circle_filled(dot, 5.0, REC);
    } else {
        ui.painter().circle_stroke(dot, 4.5, Stroke::new(1.5, t.text_dim));
    }
    let ink = if on {
        anim::REC_TEXT
    } else if resp.hovered() {
        t.text
    } else {
        t.text_dim
    };
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 26.0, rect.center().y - g.size().y / 2.0), g, ink);
    if resp.clicked() {
        app.ui.hr_anim.auto_key = !on;
    }
}

/// The ruler's label step: 1, 2, 5, 10, 20, 50… frames, at least ~56 points apart.
fn tick_step(zoom: f32) -> usize {
    let mut step = 1usize;
    for m in [1usize, 2, 5].iter().cycle().scan(1usize, |base, &m| {
        let v = *base * m;
        if m == 5 {
            *base *= 10;
        }
        Some(v)
    }) {
        step = m;
        if m as f32 * zoom >= 56.0 || m >= 1_000_000 {
            break;
        }
    }
    step
}

/// One drawn key, for hit tests and the marquee.
/// A small film strip: a frame with sprocket holes; filled when Draw per Frame is on.
fn paint_strip(p: &egui::Painter, c: Pos2, on: bool, ink: Color32) {
    let r = Rect::from_center_size(c, vec2(14.0, 11.0));
    if on {
        p.rect_filled(r, 2.0, ink);
    } else {
        p.rect_stroke(r, 2.0, Stroke::new(1.25, ink), egui::StrokeKind::Inside);
    }
    let hole = if on { Color32::from_black_alpha(160) } else { ink };
    for i in 0..3 {
        let x = r.left() + 3.5 + i as f32 * 3.5;
        for y in [r.top() + 2.0, r.bottom() - 2.0] {
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(1.6, 1.4)), 0.0, hole);
        }
    }
}

/// Whether a row's lines show under it. A group's children (and its lines) follow its open state
/// in Layers; other rows fold on their own.
fn row_open(a: &AnimUi, r: &Row) -> bool {
    match r.folder {
        Some(open) => open,
        None => !a.closed.contains(&r.id.0),
    }
}

/// One drawn cell of a Drawing layer.
struct DrawnCell {
    id: u64,
    rect: Rect,
    locked: bool,
    start: u32,
    len: u32,
}

struct Drawn {
    key: KeyRef,
    at: Pos2,
    locked: bool,
}

fn tracks(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap, area: Rect, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    // fork: mask thumbnails of the rows with a layer mask, and whether painting goes to the mask.
    let app_mask_target = app.ui.mask_target;
    let mask_tex = super::hr_anim_rows::mask_textures(app, &ctx, &snap.rows);
    let a = &mut app.ui.hr_anim;
    // A new document starts with its whole range in view.
    let track_left = area.left() + LC;
    let track_w = (area.right() - track_left - BAR - 2.0).max(40.0);
    a.track_w = track_w;
    if a.fitted_for != Some(snap.doc) {
        a.fitted_for = Some(snap.doc);
        let span = (snap.we - snap.ws).max(10) as f32 + 2.0;
        a.zoom = (track_w / span).clamp(1.0, 60.0);
        a.scroll_x = snap.ws as f32 - 1.0;
        a.scroll_y = 0.0;
        a.sel.clear();
    }
    a.sel_cells.retain(|c| {
        snap.rows.iter().any(|r| {
            r.cells.as_ref().is_some_and(|cs| cs.iter().any(|x| x.0 == *c))
                || r.mask.as_ref().and_then(|m| m.cells.as_ref()).is_some_and(|cs| cs.iter().any(|x| x.0 == *c))
        })
    });
    // Keys that no longer exist leave the selection.
    a.sel.retain(|k| snap.rows.iter().any(|r| r.id.0 == k.layer && r.tracks.iter().any(|tr| tr.prop == k.prop && tr.keys.iter().any(|x| x.frame == k.frame))));

    let ruler = Rect::from_min_max(area.min, pos2(area.right(), area.top() + RULER_H));
    let rows_rect = Rect::from_min_max(pos2(area.left(), ruler.bottom()), pos2(area.right() - BAR, area.bottom() - BAR));
    let track_rect = Rect::from_min_max(pos2(track_left, rows_rect.top()), rows_rect.max);
    let ruler_track = Rect::from_min_max(pos2(track_left, ruler.top()), pos2(rows_rect.right(), ruler.bottom()));

    // Row layout.
    // fork: a row folds like in Layers: a group's children follow its open state there; the mask
    // line and the tracks fold with the row's caret (UPSTREAM.md › Animation mode).
    let mut lines: Vec<(usize, Option<usize>)> = Vec::new();
    for (i, r) in snap.rows.iter().enumerate() {
        lines.push((i, None));
        if row_open(a, r) {
            if r.mask_line() {
                lines.push((i, Some(MASK_LINE)));
            }
            for j in 0..r.tracks.len() {
                lines.push((i, Some(j)));
            }
        }
    }
    let content_h = lines.len() as f32 * ROW_H;
    let max_y = (content_h - rows_rect.height()).max(0.0);
    a.scroll_y = a.scroll_y.clamp(0.0, max_y);
    let total_frames = (snap.duration as f32).max(snap.we as f32) + 10.0;

    // Input on the track area.
    let resp = ui.interact(track_rect, egui::Id::unique("hr-anim-tracks"), Sense::click_and_drag());
    let ruler_resp = ui.interact(ruler_track, egui::Id::unique("hr-anim-ruler"), Sense::click_and_drag());
    let hover = ui.rect_contains_pointer(area);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    // fork: wheel over the timeline (Magnus 2026-12-08): plain scroll moves the rows (ruler too),
    // sidelong scroll (trackpad, tilt wheel) or Shift + scroll pans time, Alt + scroll zooms around
    // the pointer. Ctrl + scroll steps frames everywhere (`wheel_hook`).
    if hover {
        let (dx, dy, mods) = ctx.input(|i| {
            let (mut dx, mut dy) = (0.0f32, 0.0f32);
            for e in &i.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = e {
                    let k = match unit {
                        egui::MouseWheelUnit::Point => 1.0,
                        egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => 50.0,
                    };
                    dx += delta.x * k;
                    dy += delta.y * k;
                }
            }
            let ok = |v: f32| if v.is_finite() { v } else { 0.0 };
            (ok(dx), ok(dy), i.modifiers)
        });
        if (dx != 0.0 || dy != 0.0) && !(mods.ctrl || mods.command) {
            if mods.alt {
                if let Some(p) = pointer {
                    let d = dy + dx;
                    let f_at = a.scroll_x + (p.x - track_left) / a.zoom;
                    a.zoom = (a.zoom * (1.0f32 + d * 0.0025).clamp(0.5, 2.0)).clamp(0.5, 80.0);
                    a.scroll_x = f_at - (p.x - track_left) / a.zoom;
                }
            } else if mods.shift {
                // Some systems already turn Shift + wheel into sidelong scroll; take either.
                a.scroll_x -= (dx + dy) / a.zoom;
            } else {
                a.scroll_y = (a.scroll_y - dy).clamp(0.0, max_y);
                a.scroll_x -= dx / a.zoom;
            }
            ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        }
    }
    // Middle-drag pans.
    if hover && ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Middle)) {
        a.drag = Drag::Pan;
    }
    if a.drag == Drag::Pan {
        let (delta, down) = ctx.input(|i| (i.pointer.delta(), i.pointer.button_down(egui::PointerButton::Middle)));
        a.scroll_x -= delta.x / a.zoom;
        a.scroll_y = (a.scroll_y - delta.y).clamp(0.0, max_y);
        if !down {
            a.drag = Drag::None;
        }
    }
    // The playhead stays in view while it plays or steps, unless the view is being moved.
    let view_frames = track_w / a.zoom;
    if a.last_current != Some(snap.current) && a.drag == Drag::None {
        let c = snap.current as f32;
        if c < a.scroll_x || c + 1.0 > a.scroll_x + view_frames {
            a.scroll_x = if a.playing { c } else { c - view_frames * 0.5 };
        }
    }
    a.last_current = Some(snap.current);
    a.scroll_x = a.scroll_x.clamp(-2.0, (total_frames - view_frames).max(-2.0));
    let (zoom, sx, sy) = (a.zoom, a.scroll_x, a.scroll_y);
    let fx = |f: f32| track_left + (f - sx) * zoom + zoom * 0.5;
    let frame_at = |x: f32| ((x - track_left) / zoom + sx).floor();

    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(ruler, 0.0, t.chrome);
    // Rows.
    let clip_rows = painter.with_clip_rect(rows_rect);
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut drawn_cells: Vec<DrawnCell> = Vec::new();
    let mut row_clicks: Vec<(usize, Option<usize>, Rect)> = Vec::new();
    for (n, (i, j)) in lines.iter().enumerate() {
        let y = rows_rect.top() + n as f32 * ROW_H - sy;
        if y + ROW_H < rows_rect.top() || y > rows_rect.bottom() {
            continue;
        }
        let Some(row) = snap.rows.get(*i) else { continue };
        let r = Rect::from_min_size(pos2(area.left(), y), vec2(rows_rect.width(), ROW_H));
        let lc = Rect::from_min_max(r.min, pos2(track_left, r.bottom()));
        let tc = Rect::from_min_max(pos2(track_left, r.top()), r.max);
        if j.is_none() {
            clip_rows.rect_filled(tc, 0.0, Color32::from_white_alpha(4));
        }
        clip_rows.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, Color32::from_white_alpha(8)));
        let dim = |c: Color32| if row.locked { c.gamma_multiply(0.45) } else { c };
        let mask_cells = (*j == Some(MASK_LINE)).then(|| row.mask.as_ref().and_then(|m| m.cells.as_deref())).flatten();
        match j {
            _ if (j.is_none() && row.cells.is_some()) || mask_cells.is_some() => {
                // A Drawing layer: its drawings as blocks, each from its first frame for its length
                // (and the masks of Mask per Frame on the mask line, the same way).
                for &(id, start, len) in mask_cells.or(row.cells.as_deref()).unwrap_or(&[]) {
                    let sel_c = a.sel_cells.contains(&id);
                    let (mut st, mut ln) = (start as i64, len as i64);
                    match &a.drag {
                        Drag::Cells { delta, copy: false, .. } if sel_c => st += delta,
                        Drag::Edge { id: e, delta, .. } if *e == id => ln = (ln + delta).max(1),
                        _ => {}
                    }
                    let x1 = fx(st as f32) - zoom * 0.5;
                    let x2 = fx((st + ln) as f32) - zoom * 0.5;
                    let cr = Rect::from_min_max(pos2(x1 + 0.5, tc.top() + 3.0), pos2(x2 - 0.5, tc.bottom() - 3.0));
                    if cr.right() < tc.left() || cr.left() > tc.right() {
                        drawn_cells.push(DrawnCell { id, rect: cr, locked: row.locked, start, len });
                        continue;
                    }
                    clip_rows.rect(cr, 3.0, dim(anim::CLIP_FILL), Stroke::new(1.0, dim(with_alpha(anim::CLIP, 90))), StrokeKind::Inside);
                    if cr.width() > 10.0 {
                        clip_rows.circle_filled(pos2(cr.left() + 5.5, cr.center().y), 2.5, dim(anim::CLIP));
                    }
                    if sel_c {
                        clip_rows.rect_stroke(cr.expand(1.0), 3.0, Stroke::new(1.5, t.accent), StrokeKind::Outside);
                    }
                    if let Drag::Cells { delta, copy: true, .. } = &a.drag
                        && sel_c
                    {
                        let ghost = cr.translate(vec2(*delta as f32 * zoom, 0.0));
                        clip_rows.rect_stroke(ghost, 3.0, Stroke::new(1.0, t.accent), StrokeKind::Inside);
                    }
                    drawn_cells.push(DrawnCell { id, rect: cr, locked: row.locked, start, len });
                }
            }
            None => {
                // Keys of every property, as small marks, when folded.
                if !row_open(a, row) || row.tracks.is_empty() {
                    let mut frames: Vec<u32> = row.tracks.iter().flat_map(|tr| tr.keys.iter().map(|k| k.frame)).collect();
                    frames.sort_unstable();
                    frames.dedup();
                    for f in frames {
                        let c = pos2(fx(f as f32), tc.center().y);
                        if tc.x_range().contains(c.x) {
                            clip_rows.add(Shape::convex_polygon(
                                vec![c + vec2(0.0, -3.0), c + vec2(3.0, 0.0), c + vec2(0.0, 3.0), c + vec2(-3.0, 0.0)],
                                dim(t.text_faint),
                                Stroke::NONE,
                            ));
                        }
                    }
                }
            }
            Some(j) => {
                let Some(tr) = row.tracks.get(*j) else { continue };
                // Spans between keys.
                for w in tr.keys.windows(2) {
                    let (x1, x2) = (fx(w[0].frame as f32).max(tc.left()), fx(w[1].frame as f32).min(tc.right()));
                    if x2 > x1 {
                        clip_rows.rect_filled(Rect::from_min_max(pos2(x1, tc.center().y - 1.0), pos2(x2, tc.center().y + 1.0)), 0.0, dim(anim::KEY_SPAN));
                    }
                }
                for (k, key) in tr.keys.iter().enumerate() {
                    let at = pos2(fx(key.frame as f32), tc.center().y);
                    if !(tc.left() - 8.0..=tc.right() + 8.0).contains(&at.x) {
                        continue;
                    }
                    let kr = KeyRef { layer: row.id.0, prop: tr.prop, frame: key.frame };
                    let mut shown = at;
                    if let Drag::Keys { delta, .. } = a.drag
                        && a.sel.contains(&kr)
                    {
                        shown.x += delta as f32 * zoom;
                    }
                    let prev_hold = k.checked_sub(1).and_then(|p| tr.keys.get(p)).is_some_and(|p| p.hold);
                    let fill = if a.sel.contains(&kr) { KEY } else { t.icon };
                    paint_key(&clip_rows, shown, key, prev_hold, dim(fill));
                    drawn.push(Drawn { key: kr, at, locked: row.locked });
                }
            }
        }
        row_clicks.push((*i, *j, lc));
        // Names column.
        let names = painter.with_clip_rect(lc.intersect(rows_rect));
        names.rect_filled(lc, 0.0, t.dock);
        let selected = snap.active == Some(row.id) && j.is_none();
        if selected {
            names.rect_filled(Rect::from_min_size(lc.min, vec2(2.0, ROW_H)), 0.0, t.accent);
        }
        names.hline(lc.x_range(), lc.bottom() - 0.5, Stroke::new(1.0, Color32::from_white_alpha(8)));
        let indent = 8.0 + row.depth.min(8) as f32 * 12.0;
        match j {
            None => {
                // Right-click a layer: key its position, scale, rotation or opacity at the playhead.
                let mresp = ui.interact(lc.intersect(rows_rect), egui::Id::unique(("hr-anim-row-menu", row.id.0)), Sense::click());
                mresp.context_menu(|ui| {
                    let l = row.id.0;
                    ui.add_enabled_ui(!row.locked, |ui| {
                        ui.label(egui::RichText::new(tl!("Add Keyframe")).color(t.text_faint));
                        let pose = row.movable || row.tracks.iter().any(|tr| tr.prop.is_pose());
                        let mut items: Vec<(&str, Vec<&str>)> = Vec::new();
                        if pose {
                            items.push(("Position", vec!["x", "y"]));
                            items.push(("Scale", vec!["scale"]));
                            items.push(("Rotation", vec!["rotation"]));
                        }
                        items.push(("Opacity", vec!["opacity"]));
                        for (label, props) in items {
                            if ui.button(crate::i18n::t(label)).clicked() {
                                for prop in props {
                                    acts.push(("anim.setKey".into(), json!({"layer": l, "prop": prop})));
                                }
                                ui.close();
                            }
                        }
                        if let Some(m) = row.mask.as_ref().filter(|m| !m.per_drawing) {
                            ui.separator();
                            let on = m.cells.is_some();
                            let label = if on { tl!("Stop Mask per Frame") } else { tl!("Mask per Frame") };
                            if ui.button(label).clicked() {
                                acts.push(("anim.maskPerFrame".into(), json!({"layer": l, "on": !on})));
                                ui.close();
                            }
                        }
                        if row.pixel || row.cells.is_some() {
                            ui.separator();
                            let on = row.cells.is_some();
                            let label = if on { tl!("Stop Drawing per Frame") } else { tl!("Draw per Frame") };
                            if ui.button(label).clicked() {
                                acts.push(("anim.drawPerFrame".into(), json!({"layer": l, "on": !on})));
                                ui.close();
                            }
                        }
                    });
                });
                if row.has_under() {
                    let open = row_open(a, row);
                    let c = pos2(lc.left() + indent + 6.0, lc.center().y);
                    let pts = if open {
                        vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
                    } else {
                        vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
                    };
                    names.add(Shape::convex_polygon(pts, t.text_faint, Stroke::NONE));
                }
                let ink = if row.locked {
                    t.text_faint
                } else if selected {
                    t.accent_text
                } else {
                    t.text
                };
                let strip = row.pixel || row.cells.is_some();
                let name_right = lc.right() - super::hr_anim_rows::buttons_w(row);
                let g = names.layout(row.name.clone(), theme::medium(12.0), ink, f32::INFINITY);
                let gy = lc.center().y - g.size().y / 2.0;
                names.with_clip_rect(Rect::from_min_max(lc.min, pos2(name_right, lc.bottom())).intersect(rows_rect)).galley(
                    pos2(lc.left() + indent + 16.0, gy),
                    g,
                    ink,
                );
                // Draw per Frame: the film strip switches the layer between one picture and a
                // drawing per frame.
                if strip {
                    let on = row.cells.is_some();
                    let sr = Rect::from_center_size(pos2(lc.right() - 16.0, lc.center().y), vec2(22.0, 20.0));
                    let sresp = ui.interact(sr.intersect(rows_rect), egui::Id::unique(("hr-anim-per-frame", row.id.0)), Sense::click());
                    let tip = if on {
                        tl!("Draw per Frame is on: click for one picture on every frame")
                    } else {
                        tl!("Draw per Frame: a drawing per frame on this layer")
                    };
                    let sresp = sresp.on_hover_text(tip);
                    sresp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, tl!("Draw per Frame")));
                    if sresp.hovered() {
                        names.rect_filled(sr, t.radius_sm, t.hover);
                    }
                    paint_strip(
                        &names,
                        sr.center(),
                        on,
                        if on {
                            t.accent
                        } else if sresp.hovered() {
                            t.text
                        } else {
                            t.text_faint
                        },
                    );
                    if sresp.clicked() && !row.locked {
                        acts.push(("anim.drawPerFrame".into(), json!({"layer": row.id.0, "on": !on})));
                    }
                }
                // fork: the mask's thumbnail and its Mask per Frame button (UPSTREAM.md › Animation mode).
                let targeted = selected && app_mask_target;
                super::hr_anim_rows::mask_controls(ui, (row, lc, lc.intersect(rows_rect)), (mask_tex.get(&row.id.0).copied(), targeted), acts);
                if row.locked {
                    let lx = super::hr_anim_rows::lock_x(row, lc);
                    let lr = Rect::from_center_size(pos2(lx, lc.center().y), vec2(20.0, 20.0));
                    let lresp = ui.interact(lr.intersect(rows_rect), egui::Id::unique(("hr-anim-unlock", row.id.0)), Sense::click());
                    let lresp = lresp.on_hover_text(tl!("Locked in Layers: click to unlock"));
                    if lresp.hovered() {
                        names.rect_filled(lr, t.radius_sm, t.hover);
                    }
                    crate::icons::paint(ui, lr, "lock", 13.0, t.accent);
                    if lresp.clicked() {
                        acts.push(("layer.setProps".into(), json!({"layer": row.id.0, "locks": {"all": false}})));
                    }
                }
            }
            Some(MASK_LINE) => {
                let x0 = lc.left() + indent + 22.0;
                names.text(pos2(x0, lc.center().y), Align2::LEFT_CENTER, tl!("Layer Mask"), theme::medium(12.0), dim(t.text_dim));
            }
            Some(j) => {
                let Some(tr) = row.tracks.get(*j) else { continue };
                let x0 = lc.left() + indent + 22.0;
                names.text(pos2(x0, lc.center().y), Align2::LEFT_CENTER, crate::i18n::t(&tr.prop.label()), theme::medium(12.0), dim(t.text_dim));
                // Value, coloured by its state, then ‹ ◆ ›.
                let vcol = match tr.state {
                    HrFieldState::OnKey => KEY,
                    HrFieldState::Animated => ANIM_TEXT,
                    HrFieldState::Changed => PEND,
                    HrFieldState::Static => t.text,
                };
                let bx = lc.right() - 60.0;
                names.text(pos2(bx - 6.0, lc.center().y), Align2::RIGHT_CENTER, tr.prop.format(tr.value), theme::mono(11.0), dim(vcol));
                let frame = snap.current as u32;
                let on_key = tr.keys.iter().any(|k| k.frame == frame);
                let prev = tr.keys.iter().rev().find(|k| k.frame < frame).map(|k| k.frame);
                let next = tr.keys.iter().find(|k| k.frame > frame).map(|k| k.frame);
                let target = json!({"layer": row.id.0, "prop": tr.prop.id()});
                for (b, (glyph, tip)) in
                    [("‹", "Previous key"), (if on_key { "◆" } else { "◇" }, if on_key { "Delete keyframe" } else { "Add keyframe" }), ("›", "Next key")]
                        .into_iter()
                        .enumerate()
                {
                    let br = Rect::from_min_size(pos2(bx + b as f32 * 18.0, lc.center().y - 9.0), vec2(16.0, 18.0));
                    let bresp = ui.interact(br.intersect(rows_rect), egui::Id::unique(("hr-anim-kn", row.id.0, tr.prop.id(), b)), Sense::click());
                    let bresp = bresp.on_hover_text(crate::i18n::t(tip));
                    if bresp.hovered() {
                        names.rect_filled(br, 3.0, t.hover);
                    }
                    let ink = if b == 1 && on_key {
                        KEY
                    } else if bresp.hovered() {
                        t.text
                    } else {
                        t.text_faint
                    };
                    if b == 1 {
                        let c = br.center();
                        let pts = vec![c + vec2(0.0, -4.5), c + vec2(4.5, 0.0), c + vec2(0.0, 4.5), c + vec2(-4.5, 0.0)];
                        if on_key {
                            names.add(Shape::convex_polygon(pts, ink, Stroke::NONE));
                        } else {
                            names.add(Shape::closed_line(pts, Stroke::new(1.5, ink)));
                        }
                    } else {
                        names.text(br.center(), Align2::CENTER_CENTER, glyph, theme::medium(13.0), ink);
                    }
                    if bresp.clicked() {
                        match b {
                            0 => {
                                if let Some(f) = prev {
                                    acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                                }
                            }
                            1 => acts.push((if on_key { "anim.deleteKey" } else { "anim.setKey" }.into(), target.clone())),
                            _ => {
                                if let Some(f) = next {
                                    acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                                }
                            }
                        }
                    }
                }
            }
        }
        if row.locked {
            clip_rows.rect_filled(tc, 0.0, Color32::from_black_alpha(40));
        }
    }
    painter.vline(track_left - 0.5, area.y_range(), Stroke::new(1.0, t.separator));

    // Clicks in the names column: caret folds, name selects the layer.
    if let Some(p) = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten())
        && rows_rect.contains(p)
        && let Some((i, None, lc)) = row_clicks.iter().find(|(_, _, r)| r.contains(p))
        && let Some(row) = snap.rows.get(*i)
        && !super::hr_anim_rows::on_controls(row, *lc, p)
    {
        let indent = 8.0 + row.depth.min(8) as f32 * 12.0;
        if row.has_under() && p.x < lc.left() + indent + 14.0 {
            match row.folder {
                // A group folds like in Layers (Alt: every group).
                Some(open) => {
                    let all = ctx.input(|i| i.modifiers.alt);
                    acts.push(("layer.setExpanded".into(), json!({"layer": row.id.0, "expanded": !open, "all": all})));
                }
                None => {
                    if !a.closed.remove(&row.id.0) {
                        a.closed.insert(row.id.0);
                    }
                }
            }
        } else if snap.active != Some(row.id) || app_mask_target {
            acts.push(("layer.select".into(), json!({"layer": row.id.0})));
            if app_mask_target {
                acts.push(("ui.maskTarget".into(), json!(false)));
            }
        }
    }

    // Outside Start..End is darker; the range handles sit in the ruler.
    let (xs, xe) = (fx(snap.ws as f32) - zoom * 0.5, fx(snap.we as f32) - zoom * 0.5);
    let shade = Color32::from_black_alpha(97);
    let dark = painter.with_clip_rect(Rect::from_min_max(pos2(track_left, area.top()), pos2(rows_rect.right(), rows_rect.bottom())));
    if xs > track_left {
        dark.rect_filled(Rect::from_min_max(pos2(track_left, area.top()), pos2(xs, rows_rect.bottom())), 0.0, shade);
    }
    if xe < rows_rect.right() {
        dark.rect_filled(Rect::from_min_max(pos2(xe, area.top()), pos2(rows_rect.right(), rows_rect.bottom())), 0.0, shade);
    }
    // Ruler ticks.
    let ruler_p = painter.with_clip_rect(ruler_track);
    let step = tick_step(zoom);
    let first = ((sx.max(0.0) as usize) / step) * step;
    let mut f = first;
    while (f as f32) < sx + view_frames + 1.0 && f < 2_000_000 {
        let x = fx(f as f32);
        ruler_p.vline(x, (ruler.bottom() - 8.0)..=ruler.bottom(), Stroke::new(1.0, t.field_border));
        ruler_p.text(pos2(x + 3.0, ruler.bottom() - 9.0), Align2::LEFT_BOTTOM, f.to_string(), theme::mono(10.0), t.text_faint);
        let minor = step / 5;
        if minor >= 1 && zoom * minor as f32 >= 6.0 {
            for m in 1..5 {
                let xm = fx((f + m * minor) as f32);
                ruler_p.vline(xm, (ruler.bottom() - 4.0)..=ruler.bottom(), Stroke::new(1.0, t.separator));
            }
        }
        f += step;
    }
    for (x, end) in [(xs, false), (xe, true)] {
        let hot = ruler_resp.hover_pos().is_some_and(|p| (p.x - x).abs() <= 5.0) || a.drag == (Drag::Range { end });
        let col = if hot { t.text } else { t.text_dim };
        ruler_p.vline(x, ruler.y_range(), Stroke::new(2.0, col));
        let flag = if end {
            Rect::from_min_max(pos2(x - 6.0, ruler.top()), pos2(x, ruler.top() + 6.0))
        } else {
            Rect::from_min_max(pos2(x, ruler.top()), pos2(x + 6.0, ruler.top() + 6.0))
        };
        ruler_p.rect_filled(flag, 0.0, col);
    }
    painter.hline(ruler.x_range(), ruler.bottom() - 0.5, Stroke::new(1.0, t.separator));
    painter.text(pos2(area.left() + 10.0, ruler.center().y), Align2::LEFT_CENTER, tl!("Layers"), theme::medium(11.0), t.text_faint);

    // Ruler: drag scrubs; the range edges move Start and End; right-click sets them.
    if ruler_resp.drag_started() || ruler_resp.clicked() {
        let near = ruler_resp.interact_pointer_pos().map(|p| ((p.x - xs).abs() <= 5.0, (p.x - xe).abs() <= 5.0));
        a.drag = match near {
            Some((true, _)) => Drag::Range { end: false },
            Some((_, true)) => Drag::Range { end: true },
            _ => Drag::Scrub,
        };
    }
    if let Some(p) = ruler_resp.interact_pointer_pos().filter(|_| ruler_resp.dragged() || ruler_resp.clicked() || ruler_resp.drag_started()) {
        let f = frame_at(p.x).max(0.0) as i64;
        match a.drag {
            Drag::Scrub if f != snap.current as i64 => acts.push(("timeline.setFrame".into(), json!({ "frame": f }))),
            Drag::Range { end: false } if f != snap.ws as i64 => acts.push(("hr.range".into(), json!({ "start": f }))),
            Drag::Range { end: true } if f != snap.we as i64 - 1 => acts.push(("hr.range".into(), json!({ "end": f }))),
            _ => {}
        }
    }
    if ruler_resp.drag_stopped() || (ruler_resp.clicked() && !ruler_resp.dragged()) {
        a.drag = Drag::None;
    }
    let ruler_frame = ruler_resp.interact_pointer_pos().or(pointer).map(|p| frame_at(p.x).max(0.0) as i64);
    ruler_resp.context_menu(|ui| {
        if let Some(f) = ruler_frame {
            if ui.button(tl!("Set Start Here")).clicked() {
                acts.push(("hr.range".into(), json!({ "start": f })));
                ui.close();
            }
            if ui.button(tl!("Set End Here")).clicked() {
                acts.push(("hr.range".into(), json!({ "end": f })));
                ui.close();
            }
        }
    });

    // Keys: click selects, Shift-click toggles, Ctrl-click toggles linear, drag moves; a drag on
    // empty space draws a box; a click on empty space moves the playhead.
    let mods = ctx.input(|i| i.modifiers);
    let hit = |p: Pos2| {
        drawn.iter().filter(|d| (d.at.x - p.x).abs() <= 6.5 && (d.at.y - p.y).abs() <= 7.0).min_by(|a, b| (a.at.x - p.x).abs().total_cmp(&(b.at.x - p.x).abs()))
    };
    let press = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten()).filter(|p| track_rect.contains(*p) && resp.hovered());
    let cell_hit = |p: Pos2| drawn_cells.iter().find(|c| c.rect.expand2(vec2(3.0, 0.0)).contains(p));
    let press_cell = press.and_then(|p| cell_hit(p).map(|c| (p, c)));
    if let Some((p, c)) = press_cell {
        let at = (p.x - track_left) / zoom + sx;
        if c.locked {
            app.ui.status = tl!("This layer is locked in Layers. Unlock it to change its drawings.").to_string();
            app.ui.status_error = true;
        } else if (p.x - c.rect.right()).abs() <= 4.0 && !mods.shift {
            a.drag = Drag::Edge { id: c.id, start: c.start, len: c.len, from: at, delta: 0 };
        } else if mods.shift {
            if let Some(i) = a.sel_cells.iter().position(|x| *x == c.id) {
                a.sel_cells.remove(i);
            } else {
                a.sel_cells.push(c.id);
            }
        } else {
            if !a.sel_cells.contains(&c.id) {
                a.sel_cells = vec![c.id];
                a.sel.clear();
            }
            a.drag = Drag::Cells { from: at, delta: 0, copy: mods.alt };
        }
    }
    if let Some(p) = press.filter(|_| press_cell.is_none()) {
        match hit(p) {
            Some(d) if d.locked => {
                app.ui.status = tl!("This layer is locked in Layers. Unlock it to change its keyframes.").to_string();
                app.ui.status_error = true;
            }
            Some(d) => {
                let k = d.key;
                if mods.command {
                    let keys = if a.sel.contains(&k) { a.sel.clone() } else { vec![k] };
                    let list: Vec<Value> = keys.iter().map(KeyRef::json).collect();
                    acts.push(("anim.setEasing".into(), json!({"keys": list, "type": "toggleLinear"})));
                } else if mods.shift {
                    if let Some(i) = a.sel.iter().position(|s| *s == k) {
                        a.sel.remove(i);
                    } else {
                        a.sel.push(k);
                    }
                } else {
                    if !a.sel.contains(&k) {
                        a.sel = vec![k];
                    }
                    a.drag = Drag::Keys { from: (p.x - track_left) / zoom + sx, delta: 0 };
                }
            }
            None => {
                let base = if mods.shift { a.sel.clone() } else { Vec::new() };
                if !mods.shift {
                    a.sel_cells.clear();
                }
                a.drag = Drag::Marquee { start: p, base };
            }
        }
    }
    let (down, latest) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
    match a.drag.clone() {
        Drag::Keys { from, .. } => {
            if let Some(p) = latest {
                let delta = (((p.x - track_left) / zoom + sx) - from).round() as i64;
                a.drag = Drag::Keys { from, delta };
                if !down {
                    if delta != 0 {
                        let keys: Vec<Value> = a.sel.iter().map(KeyRef::json).collect();
                        acts.push(("anim.moveKeys".into(), json!({"keys": keys, "delta": delta})));
                        a.sel = a.sel.iter().map(|k| KeyRef { frame: u32::try_from((i64::from(k.frame) + delta).max(0)).unwrap_or(0), ..*k }).collect();
                    }
                    a.drag = Drag::None;
                }
            }
        }
        Drag::Cells { from, copy, .. } => {
            if let Some(p) = latest {
                let delta = (((p.x - track_left) / zoom + sx) - from).round() as i64;
                a.drag = Drag::Cells { from, delta, copy };
                if !down {
                    let moved: Vec<Value> = drawn_cells
                        .iter()
                        .filter(|c| a.sel_cells.contains(&c.id))
                        .map(|c| json!({"layer": c.id, "start": (i64::from(c.start) + delta).max(0), "len": c.len}))
                        .collect();
                    if delta != 0 && !moved.is_empty() {
                        acts.push((if copy { "anim.copyCells" } else { "anim.setCells" }.into(), json!({ "cells": moved })));
                    }
                    a.drag = Drag::None;
                }
            }
        }
        Drag::Edge { id, start, len, from, .. } => {
            if let Some(p) = latest {
                let delta = (((p.x - track_left) / zoom + sx) - from).round() as i64;
                a.drag = Drag::Edge { id, start, len, from, delta };
                if !down {
                    let n = (i64::from(len) + delta).max(1);
                    if n != i64::from(len) {
                        acts.push(("anim.setCells".into(), json!({"cells": [{"layer": id, "start": start, "len": n}]})));
                    }
                    a.drag = Drag::None;
                }
            }
        }
        Drag::Marquee { start, base } => {
            if let Some(p) = latest {
                let moved = (p - start).length() >= 4.0;
                let bx = Rect::from_two_pos(start, p);
                if moved {
                    let mut sel = base.clone();
                    for d in drawn.iter().filter(|d| !d.locked && bx.contains(d.at)) {
                        if !sel.contains(&d.key) {
                            sel.push(d.key);
                        }
                    }
                    a.sel = sel;
                    for c in drawn_cells.iter().filter(|c| !c.locked && c.rect.intersects(bx)) {
                        if !a.sel_cells.contains(&c.id) {
                            a.sel_cells.push(c.id);
                        }
                    }
                    let mq = painter.with_clip_rect(track_rect);
                    mq.rect(bx, 0.0, t.accent.gamma_multiply(0.12), Stroke::new(1.0, t.accent), StrokeKind::Inside);
                }
                if !down {
                    if !moved {
                        a.sel = base;
                        let f = frame_at(start.x).max(0.0) as i64;
                        acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                    }
                    a.drag = Drag::None;
                }
            }
        }
        _ => {}
    }
    // Right-click on a key: easing and delete for the selected keys.
    if resp.secondary_clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        if let Some(d) = hit(p).filter(|d| !d.locked)
            && !a.sel.contains(&d.key)
        {
            a.sel = vec![d.key];
            a.sel_cells.clear();
        } else if let Some(c) = cell_hit(p).filter(|c| !c.locked)
            && !a.sel_cells.contains(&c.id)
        {
            a.sel_cells = vec![c.id];
            a.sel.clear();
        }
    }
    let sel = a.sel.clone();
    let sel_cells: Vec<&DrawnCell> = drawn_cells.iter().filter(|c| a.sel_cells.contains(&c.id)).collect();
    let first = sel_cells.iter().map(|c| c.start).min().unwrap_or(0);
    let copy_here: Vec<Value> =
        sel_cells.iter().map(|c| json!({"layer": c.id, "start": (i64::from(c.start) - i64::from(first) + snap.current as i64).max(0), "len": c.len})).collect();
    let cell_ids: Vec<u64> = sel_cells.iter().map(|c| c.id).collect();
    // The cursor shows a drawing's right edge can be dragged.
    if let Some(p) = pointer
        && (matches!(a.drag, Drag::Edge { .. })
            || drawn_cells.iter().any(|c| !c.locked && (p.x - c.rect.right()).abs() <= 4.0 && c.rect.y_range().contains(p.y)))
    {
        ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    resp.context_menu(|ui| {
        if !cell_ids.is_empty() {
            if ui.button(tl!("Copy to Playhead")).clicked() {
                acts.push(("anim.copyCells".into(), json!({ "cells": copy_here.clone() })));
                ui.close();
            }
            if ui.add(egui::Button::new(tl!("Delete Drawings")).shortcut_text("Delete")).clicked() {
                acts.push(("anim.deleteCells".into(), json!({ "layers": cell_ids.clone() })));
                ui.close();
            }
            if sel.is_empty() {
                return;
            }
            ui.separator();
        }
        let has = !sel.is_empty();
        let list: Vec<Value> = sel.iter().map(KeyRef::json).collect();
        for (label, keys, kind) in [
            ("Easy Ease", "F9", "easyEase"),
            ("Easy Ease In", "Shift+F9", "easeIn"),
            ("Easy Ease Out", "Ctrl+Shift+F9", "easeOut"),
            ("Linear", "Ctrl+click", "linear"),
            ("Toggle Hold Keyframe", "Ctrl+Alt+H", "hold"),
        ] {
            if ui.add_enabled(has, egui::Button::new(crate::i18n::t(label)).shortcut_text(keys)).clicked() {
                acts.push(("anim.setEasing".into(), json!({"keys": list.clone(), "type": kind})));
                ui.close();
            }
        }
        ui.separator();
        if ui.add_enabled(has, egui::Button::new(tl!("Delete Keyframes")).shortcut_text("Delete")).clicked() {
            acts.push(("anim.deleteKeys".into(), json!({ "keys": list.clone() })));
            ui.close();
        }
    });

    // Playhead: a line over the rows and a badge in the ruler (dragging it scrubs too).
    let px = fx(snap.current as f32);
    if px >= track_left && px <= rows_rect.right() {
        let ph = painter.with_clip_rect(Rect::from_min_max(pos2(track_left, area.top()), pos2(rows_rect.right(), rows_rect.bottom())));
        ph.vline(px, ruler.top()..=rows_rect.bottom(), Stroke::new(1.0, t.accent));
        let badge = Rect::from_center_size(pos2(px, ruler.top() + 11.0), vec2(32.0, 18.0));
        ph.rect_filled(badge, 4.0, t.accent);
        ph.text(badge.center(), Align2::CENTER_CENTER, snap.current.to_string(), theme::mono(10.0), Color32::WHITE);
    }

    // Thin scrollbars, like the app's.
    scrollbars(&mut app.ui.hr_anim, ui, (rows_rect, track_left), (total_frames, content_h));
}

fn scrollbars(a: &mut AnimUi, ui: &mut Ui, (rows_rect, track_left): (Rect, f32), (total_frames, content_h): (f32, f32)) {
    let t = Tokens::get(ui.ctx());
    let view_frames = a.track_w / a.zoom;
    // fork: the bars show only while the pointer is over the timeline (or one is dragged), and
    // fade in and out (Magnus 2026-12-08).
    let whole = Rect::from_min_max(pos2(rows_rect.left(), rows_rect.top() - RULER_H), rows_rect.max + vec2(BAR, BAR));
    let shown = ui.rect_contains_pointer(whole) || matches!(a.drag, Drag::HBar { .. } | Drag::VBar { .. });
    let fade = ui.ctx().animate_bool_with_time(egui::Id::unique("hr-anim-bars"), shown, 0.15);
    let tint = |hot: bool| (if hot { t.text_faint } else { t.field_border }).gamma_multiply(fade);
    // Horizontal.
    let hb = Rect::from_min_max(pos2(track_left, rows_rect.bottom()), pos2(rows_rect.right(), rows_rect.bottom() + BAR));
    let span = total_frames + 2.0;
    let frac_w = (view_frames / span).clamp(0.05, 1.0);
    let frac_x = ((a.scroll_x + 2.0) / span).clamp(0.0, 1.0 - frac_w);
    let thumb = Rect::from_min_size(pos2(hb.left() + frac_x * hb.width(), hb.top() + 1.0), vec2(frac_w * hb.width(), BAR - 2.0));
    let hr = ui.interact(hb, egui::Id::unique("hr-anim-hbar"), Sense::drag());
    if hr.drag_started()
        && let Some(p) = hr.interact_pointer_pos()
    {
        a.drag = Drag::HBar { grab: if thumb.contains(p) { p.x - thumb.left() } else { thumb.width() / 2.0 } };
    }
    if let (Drag::HBar { grab }, Some(p)) = (a.drag.clone(), hr.interact_pointer_pos()) {
        let fx = ((p.x - grab - hb.left()) / hb.width()).clamp(0.0, 1.0 - frac_w);
        a.scroll_x = fx * span - 2.0;
        if hr.drag_stopped() {
            a.drag = Drag::None;
        }
    }
    let hot = hr.hovered() || matches!(a.drag, Drag::HBar { .. });
    if frac_w < 1.0 {
        ui.painter().rect_filled(thumb, 3.0, tint(hot));
    }
    // Vertical.
    let vb = Rect::from_min_max(pos2(rows_rect.right(), rows_rect.top()), pos2(rows_rect.right() + BAR, rows_rect.bottom()));
    if content_h > rows_rect.height() {
        let frac_h = (rows_rect.height() / content_h).clamp(0.08, 1.0);
        let max_y = content_h - rows_rect.height();
        let frac_y = (a.scroll_y / max_y).clamp(0.0, 1.0) * (1.0 - frac_h);
        let thumb = Rect::from_min_size(pos2(vb.left() + 1.0, vb.top() + frac_y * vb.height()), vec2(BAR - 2.0, frac_h * vb.height()));
        let vr = ui.interact(vb, egui::Id::unique("hr-anim-vbar"), Sense::drag());
        if vr.drag_started()
            && let Some(p) = vr.interact_pointer_pos()
        {
            a.drag = Drag::VBar { grab: if thumb.contains(p) { p.y - thumb.top() } else { thumb.height() / 2.0 } };
        }
        if let (Drag::VBar { grab }, Some(p)) = (a.drag.clone(), vr.interact_pointer_pos()) {
            let fy = ((p.y - grab - vb.top()) / vb.height()).clamp(0.0, 1.0 - frac_h);
            a.scroll_y = if frac_h < 1.0 { fy / (1.0 - frac_h) * max_y } else { 0.0 };
            if vr.drag_stopped() {
                a.drag = Drag::None;
            }
        }
        let hot = vr.hovered() || matches!(a.drag, Drag::VBar { .. });
        ui.painter().rect_filled(thumb, 3.0, tint(hot));
    }
}

/// A keyframe drawn like After Effects': each half shows its side's interpolation (a half
/// diamond for linear, an hourglass half for ease, a half square for hold).
fn paint_key(p: &egui::Painter, c: Pos2, key: &HrKey, prev_hold: bool, fill: Color32) {
    let stroke = Stroke::new(0.9, anim::KEY_OUTLINE);
    let left: Vec<Pos2> = if prev_hold {
        vec![pos2(0.0, -5.5), pos2(-5.5, -5.5), pos2(-5.5, 5.5), pos2(0.0, 5.5)]
    } else if key.in_linear() {
        vec![pos2(0.0, -6.0), pos2(-6.0, 0.0), pos2(0.0, 6.0)]
    } else {
        vec![pos2(0.0, -1.6), pos2(-5.0, -6.0), pos2(-5.0, 6.0), pos2(0.0, 1.6)]
    };
    let right: Vec<Pos2> = if key.hold {
        vec![pos2(0.0, 5.5), pos2(5.5, 5.5), pos2(5.5, -5.5), pos2(0.0, -5.5)]
    } else if key.out_linear() {
        vec![pos2(0.0, 6.0), pos2(6.0, 0.0), pos2(0.0, -6.0)]
    } else {
        vec![pos2(0.0, 1.6), pos2(5.0, 6.0), pos2(5.0, -6.0), pos2(0.0, -1.6)]
    };
    let shift = |v: Vec<Pos2>| v.into_iter().map(|q| c + q.to_vec2()).collect::<Vec<_>>();
    let (l, r) = (shift(left), shift(right));
    p.add(Shape::convex_polygon(l.clone(), fill, Stroke::NONE));
    p.add(Shape::convex_polygon(r.clone(), fill, Stroke::NONE));
    let mut outline = l;
    outline.extend(r);
    p.add(Shape::closed_line(outline, stroke));
}

// ---------------------------------------------------------------------------------------------
// The mode switch

/// Most the switch can be wide, for the title bar to leave room for it.
pub(crate) const SWITCH_W: f32 = 236.0;
const PAD: f32 = 13.0;
const INSET: f32 = 2.0;

/// Pixel | Vector | Animation: the tool wheel's capsule look, text only, with one accent pill
/// that slides to the active side.
pub(crate) fn switch(app: &mut PhotocraftApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let h = super::hr_layout_switcher::H;
    let now = mode(app);
    let font = theme::medium(12.5);
    let galleys = Mode::ALL.map(|m| ui.painter().layout_no_wrap(tl!(m.label()).to_string(), font.clone(), t.text));
    let widths = galleys.clone().map(|g| (PAD + ink_w(&g) + PAD).round());
    let total = (widths.iter().sum::<f32>() + 2.0 * INSET).min(SWITCH_W);
    let (rect, _) = ui.allocate_exact_size(vec2(total, h), Sense::hover());
    ui.painter().rect(rect, h / 2.0, t.card, Stroke::new(1.0, t.card_border), StrokeKind::Inside);
    let mut x = rect.left() + INSET;
    let halves: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let r = Rect::from_min_size(pos2(x, rect.top() + INSET), vec2(*w, h - 2.0 * INSET));
            x += w;
            r
        })
        .collect();
    let on_i = Mode::ALL.iter().position(|m| *m == now).unwrap_or(0);
    let Some(on_r) = halves.get(on_i).copied() else { return };
    let anim = |key: &str, v: f32| ui.ctx().animate_value_with_time(egui::Id::unique(("hr-mode-pill", key)), v, 0.2);
    let (pl, pr) = (anim("l", on_r.left()), anim("r", on_r.right()));
    let pill = Rect::from_min_max(pos2(pl, on_r.top()), pos2(pr.max(pl), on_r.bottom()));
    let mut clicked = None;
    let mut hovered = None;
    for (i, m) in Mode::ALL.into_iter().enumerate() {
        let Some(r) = halves.get(i) else { continue };
        let resp = ui.interact(*r, egui::Id::unique(("hr-mode-switch", i)), Sense::click());
        let on = m == now;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tl!(m.label())));
        let resp = resp.on_hover_text(tl!(m.tip()));
        if resp.hovered() && !on {
            hovered = Some(i);
        }
        if resp.clicked() && !on {
            clicked = Some(m);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(*r, r.height() / 2.0, Stroke::new(1.0, t.accent_border), StrokeKind::Inside);
        }
    }
    ui.painter().rect_filled(pill, pill.height() / 2.0, t.accent);
    for (i, m) in Mode::ALL.into_iter().enumerate() {
        let (Some(r), Some(g)) = (halves.get(i), galleys.get(i)) else { continue };
        let ink = if m == now {
            Color32::WHITE
        } else if hovered == Some(i) {
            t.text
        } else {
            t.text_dim
        };
        let gx = (r.center().x - ink_w(g) / 2.0 - if g.mesh_bounds.is_positive() { g.mesh_bounds.left() } else { 0.0 }).round();
        let gy = super::hr_vector_toolbar::cap_centred_y(ui.painter(), font.clone(), r.center().y);
        ui.painter().galley_with_override_text_color(pos2(gx, gy), g.clone(), ink);
    }
    if let Some(m) = clicked {
        set_mode(app, m);
    }
}

fn ink_w(g: &egui::Galley) -> f32 {
    if g.mesh_bounds.is_positive() { g.mesh_bounds.width() } else { g.size().x }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruler_steps_grow_with_zoom_out() {
        assert!(tick_step(60.0) <= tick_step(10.0));
        assert!(tick_step(10.0) <= tick_step(1.0));
        assert!(tick_step(0.01) >= 1000);
    }

    #[test]
    fn animation_mode_keeps_the_toolbar_it_came_from() {
        let mut app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        set_mode(&mut app, Mode::Vector);
        set_mode(&mut app, Mode::Animation);
        assert_eq!(mode(&app), Mode::Animation);
        assert!(app.ui.tool_options.hr_vector_toolbar);
        set_mode(&mut app, Mode::Pixel);
        assert_eq!(mode(&app), Mode::Pixel);
        assert!(!app.ui.tool_options.hr_anim_mode);
    }
}

//! fork(animation): Animation mode (UPSTREAM.md › Animation mode), the third side of the Pixel / Vector
//! switch. It opens a compact timeline at the bottom of the window: the layers in Layers order,
//! and under each only the properties that are animated, with their keyframes. Value fields of
//! animated properties are coloured like Blender's (yellow on a key, green between keys, orange
//! changed but not keyed); K over a field keys it, Alt+K removes the key, right-click offers both.
//! Keys behave like After Effects' (F9 Easy Ease, Shift+F9 in, Ctrl+Shift+F9 out, Ctrl-click
//! linear, Ctrl+Alt+H hold). Every change runs an engine `anim.*` or `timeline.*` command, so the
//! control channel can do all of it too.
//!
//! Files: this one holds the mode, the timeline's view state and what runs every frame (keys,
//! wheel, playback); `fields` the coloured value fields, `timeline` the panel and its header,
//! `tracks` the rows, ruler and keys, `names` the names column, `export` Export video, `ease`
//! the easing panel and `rows` which layers get a row.

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Pos2};
use photocraft_doc::hr_anim::HrProp;
use serde_json::{Value, json};

pub(crate) use super::hr_mode_switch::{SWITCH_W, switch};
use crate::PhotocraftApp;

pub(crate) mod ease;
mod export;
mod fields;
mod names;
pub(crate) mod rows;
mod timeline;
mod tracks;

pub(crate) use export::{export_video, open_export_menu};
use export::{ExportJob, poll_export};
pub(crate) use fields::{FieldTag, field_drawn, field_tag, fx_key_tag, fx_tag, set_fx_param_tags, set_fx_tags, tag_next, take_field_tag};
use fields::{hovered_field, queue_id};
pub(crate) use timeline::panel;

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

    /// fork(animation): the shell command that switches to this mode, so Search and shortcuts reach it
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
    /// Ctrl+C in the timeline: the copied keyframes ([`copy_keys`]).
    copied: Vec<Value>,
    /// The active layer then: another one selected since is where the keys go.
    copied_on: Option<u64>,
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
    /// File › Export › Render Video asked for the Export video menu; it opens on the next frame.
    open_export: bool,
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
            copied: Vec::new(),
            copied_on: None,
            curve: [0.33, 0.0, 0.67, 1.0],
            curve_for: Vec::new(),
            naming: None,
            naming_focus: true,
            export: (0, false, 0),
            job: None,
            open_export: false,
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

/// Ctrl+C on selected keyframes: they wait, with their values and easing, for [`paste_keys`].
pub(crate) fn copy_keys(app: &mut PhotocraftApp) {
    let Some(t) = timeline(app) else { return };
    let mut out = Vec::new();
    for r in &app.ui.hr_anim.sel {
        let key = t.hr_tracks.iter().find(|tr| tr.layer.0 == r.layer && tr.prop == r.prop).and_then(|tr| tr.key_at(r.frame));
        if let Some(mut v) = key.and_then(|k| serde_json::to_value(k).ok()) {
            (v["layer"], v["prop"]) = (json!(r.layer), json!(r.prop.id()));
            out.push(v);
        }
    }
    if !out.is_empty() {
        app.ui.hr_anim.copied = out;
        app.ui.hr_anim.copied_on = app.session.active().and_then(|st| st.active_layer).map(|l| l.0);
    }
}

/// Ctrl+V: the copied keyframes at the playhead, selected; keys of one layer go to another layer selected since.
pub(crate) fn paste_keys(app: &mut PhotocraftApp) {
    let keys = app.ui.hr_anim.copied.clone();
    let mut p = json!({ "keys": keys });
    if let Some(id) = app.session.active().and_then(|st| st.active_layer).filter(|l| Some(l.0) != app.ui.hr_anim.copied_on) {
        p["layer"] = json!(id.0);
    }
    match app.run("anim.pasteKeys", p) {
        Ok(v) => {
            let key = |k: &Value| {
                let prop = HrProp::from_id(k["prop"].as_str()?)?;
                Some(KeyRef { layer: k["layer"].as_u64()?, prop, frame: u32::try_from(k["frame"].as_u64()?).ok()? })
            };
            app.ui.hr_anim.sel = v["keys"].as_array().map(|l| l.iter().filter_map(key).collect()).unwrap_or_default();
        }
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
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
    if app.ui.hr_anim.focused {
        if !app.ui.hr_anim.sel.is_empty() && take(Modifiers::COMMAND, Key::C) {
            copy_keys(app);
        }
        if !app.ui.hr_anim.copied.is_empty() && take(Modifiers::COMMAND, Key::V) {
            paste_keys(app);
        }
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
    // fork(animation): Mask per Frame: painting the mask with Auto Key gives the frame its own mask.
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

#[cfg(test)]
mod tests {
    use super::*;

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

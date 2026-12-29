//! fork(live-effects): Adjustment Layers in the app's background mode (UPSTREAM.md › Adjustment Layers never
//! freeze the app): what shows after Undo, after a failed render and under a soft mask, how often
//! layers render, and ignored runs with random clicks and with timings:
//! `cargo test -p photocraft-engine --lib hr_background -- --ignored --nocapture`
//! (`SEEDS=1-30` picks random sessions, `HR_BENCH_SIZE=6000x4000` the size of the timed picture).

use std::time::{Duration, Instant};

use super::hr_perf_tests::{dab, picture_layer};
use super::*;
use crate::Session;
use crate::cmd::hr_live_async as la;

/// Background renders for this test's thread, as in the app. One such test at a time: a failed
/// render empties the caches all of them share.
struct Background {
    _alone: std::sync::MutexGuard<'static, ()>,
}
impl Background {
    fn on() -> Self {
        static ALONE: Mutex<()> = Mutex::new(());
        let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        la::test_on(true);
        Self { _alone: alone }
    }
}
impl Drop for Background {
    fn drop(&mut self) {
        la::test_on(false);
    }
}

/// The whole app's settings, for the ignored runs only (they are global).
fn app_mode(on: bool) {
    crate::hr_vector_layer::set_enabled(true);
    crate::artboard_cmds::hr_model::set_enabled(true);
    la::set_enabled(on);
}

fn new_doc(w: i32, h: i32) -> (Session, LayerId) {
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h, "background": "white"})).unwrap();
    let bg = s.active().unwrap().active_layer.unwrap();
    (s, bg)
}

/// A red box pasted right above layer `base`.
fn paste_red(s: &mut Session, base: LayerId, r: Rect) -> LayerId {
    s.edit("Paste", |doc, active| {
        let mut l = Layer::raster("pasted", doc.pixel_format());
        l.surface_mut().unwrap().fill_rect(r, &[1.0, 0.0, 0.0, 1.0]);
        let id = crate::layer_place::insert_new(doc, Some(base), l, crate::layer_place::Place::Above);
        *active = Some(id);
        Ok(id)
    })
    .unwrap()
}

fn at(s: &Session, x: i32, y: i32) -> Vec<f32> {
    let d = &s.active().unwrap().doc;
    let r = Rect::new(x, y, x + 1, y + 1);
    photocraft_compose::composite_to_surface(d, r, d.pixel_format(), None).read_region(r)
}

fn is_red(p: &[f32]) -> bool {
    p[0] > 0.9 && p[1] < 0.1
}

fn slow(s: &Session, id: LayerId) {
    if let Some(LayerContent::Smart(sm)) = s.active().unwrap().doc.layer(id).map(|l| &l.content) {
        la::timed(sm.contents_id, Duration::from_secs(1));
    }
}

fn renders(s: &Session) -> Vec<LayerId> {
    la::test_renders(s.active().unwrap().doc.id)
}

fn params(s: &Session, id: LayerId) -> Value {
    match &s.active().unwrap().doc.layer(id).unwrap().content {
        LayerContent::Smart(sm) => sm.smart_filters[0].params.clone(),
        _ => Value::Null,
    }
}

fn size() -> (i32, i32) {
    let s = std::env::var("HR_BENCH_SIZE").unwrap_or_else(|_| "6000x4000".into());
    let (a, b) = s.split_once('x').unwrap();
    (a.parse().unwrap(), b.parse().unwrap())
}

fn adj(s: &mut Session, fx: &[(&str, Value)]) -> LayerId {
    s.execute(NEW, json!({})).unwrap();
    let id = s.active().unwrap().active_layer.unwrap();
    for (c, p) in fx {
        let mut p = p.clone();
        p["layer"] = json!(id.0);
        s.execute(c, p).unwrap();
    }
    id
}

fn stale(s: &Session) -> usize {
    let d = &s.active().unwrap().doc;
    stale_effect_layers(d).len() + stale_live(d).len()
}

/// Poll as the app does every 16 ms until nothing is stale. Returns (ms, longest poll on UI thread).
fn settle(s: &mut Session) -> (f64, f64, bool) {
    let t = Instant::now();
    let mut worst = 0.0f64;
    loop {
        let p = Instant::now();
        s.poll_jobs();
        worst = worst.max(p.elapsed().as_secs_f64() * 1000.0);
        if !la::busy() && stale(s) == 0 {
            return (t.elapsed().as_secs_f64() * 1000.0, worst, true);
        }
        if t.elapsed() > Duration::from_secs(120) {
            return (t.elapsed().as_secs_f64() * 1000.0, worst, false);
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

fn vis(s: &mut Session, id: LayerId, v: bool) -> f64 {
    let t = Instant::now();
    s.execute("layer.setProps", json!({"layer": id.0, "visible": v})).unwrap();
    t.elapsed().as_secs_f64() * 1000.0
}

fn blur() -> Vec<(&'static str, Value)> {
    vec![("filter.blur.gaussianBlur", json!({"radius": 12})), ("image.adjustments.curves", json!({}))]
}

fn sharp() -> Vec<(&'static str, Value)> {
    vec![("filter.sharpen.unsharpMask", json!({"amount": 80, "radius": 3, "threshold": 0})), ("filter.sharpen.hrTonalContrast", json!({}))]
}

fn grain() -> Vec<(&'static str, Value)> {
    vec![("filter.noise.addNoise", json!({"amount": 4})), ("image.adjustments.levels", json!({}))]
}

fn comp(d: &Document) -> Vec<f32> {
    photocraft_compose::composite_to_surface(d, d.bounds(), d.pixel_format(), None).read_region(d.bounds())
}

/// A layer pasted below an Adjustment Layer vanished: Undo brought back a document holding the
/// render from before the paste, which counted as current and covered the new layer for good.
#[test]
fn undo_never_brings_back_a_picture_that_hides_a_pasted_layer() {
    let _on = Background::on();
    let (mut s, bg) = new_doc(400, 300);
    let fx = adj(&mut s, &blur());
    settle(&mut s);
    slow(&s, fx);
    let n = paste_red(&mut s, bg, Rect::new(100, 80, 300, 220));
    // Another edit before the background render has landed, and that one undone after.
    s.execute("layer.setProps", json!({"layer": n.0, "name": "logo"})).unwrap();
    settle(&mut s);
    assert!(is_red(&at(&s, 200, 150)));
    s.execute("edit.undo", json!({})).unwrap();
    assert!(settle(&mut s).2);
    assert!(s.active().unwrap().doc.layer(n).is_some());
    assert!(is_red(&at(&s, 200, 150)), "the pasted layer shows: {:?}", at(&s, 200, 150));
}

/// A render that fails lets the layers below show, says so once, and is tried again by itself.
#[test]
fn a_failed_render_shows_what_is_below_and_is_tried_again() {
    let _on = Background::on();
    let (mut s, bg) = new_doc(256, 256);
    let fx = adj(&mut s, &blur());
    settle(&mut s);
    let doc_id = s.active().unwrap().doc.id;
    crate::smart_cmds::test_fail(doc_id, true);
    paste_red(&mut s, bg, Rect::new(60, 60, 200, 200));
    let t = Instant::now();
    while !is_red(&at(&s, 128, 128)) && t.elapsed() < Duration::from_secs(5) {
        s.poll_jobs();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(is_red(&at(&s, 128, 128)), "the pasted layer shows without the effect: {:?}", at(&s, 128, 128));
    // Not blurred yet: the box still has its hard edge.
    assert!(!is_red(&at(&s, 58, 128)) && at(&s, 58, 128)[1] > 0.99);
    crate::smart_cmds::test_fail(doc_id, false);
    let t = Instant::now();
    while stale(&s) > 0 && t.elapsed() < Duration::from_secs(15) {
        s.poll_jobs();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(stale(&s), 0, "rendered with no new edit");
    assert!(at(&s, 58, 128)[1] < 0.9, "and the blur shows: {:?}", at(&s, 58, 128));
    assert!(is_effect_layer(s.active().unwrap().doc.layer(fx).unwrap()));
}

/// The same with renders in the command itself (the CLI, a save).
#[test]
fn a_failed_render_in_a_command_shows_what_is_below() {
    let (mut s, bg) = new_doc(256, 256);
    adj(&mut s, &blur());
    let doc_id = s.active().unwrap().doc.id;
    crate::smart_cmds::test_fail(doc_id, true);
    paste_red(&mut s, bg, Rect::new(60, 60, 200, 200));
    crate::smart_cmds::test_fail(doc_id, false);
    assert!(is_red(&at(&s, 128, 128)), "{:?}", at(&s, 128, 128));
}

/// Off and on again shows what it showed before, without a single new render; the first time,
/// each layer above renders once.
#[test]
fn an_eye_off_and_on_again_renders_nothing_twice() {
    let _on = Background::on();
    let (mut s, _) = new_doc(500, 400);
    picture_layer(&mut s, 500, 400);
    let ids: Vec<LayerId> = [blur(), sharp(), grain(), blur()].iter().map(|f| adj(&mut s, f)).collect();
    settle(&mut s);
    let on = comp(&s.active().unwrap().doc);
    for id in &ids {
        slow(&s, *id);
    }
    renders(&s);
    vis(&mut s, ids[0], false);
    settle(&mut s);
    assert_eq!(renders(&s), ids[1..].to_vec(), "the layers above, once each, lowest first");
    let off = comp(&s.active().unwrap().doc);
    for _ in 0..3 {
        vis(&mut s, ids[0], true);
        assert_eq!(stale(&s), 0, "at once");
        assert!(comp(&s.active().unwrap().doc) == on);
        vis(&mut s, ids[0], false);
        assert_eq!(stale(&s), 0, "at once");
        assert!(comp(&s.active().unwrap().doc) == off);
    }
    s.execute("edit.undo", json!({})).unwrap();
    s.poll_jobs();
    assert_eq!(stale(&s), 0);
    assert!(comp(&s.active().unwrap().doc) == on);
    assert_eq!(renders(&s), vec![], "nothing rendered again");
}

/// Flatten Image right after an effect was added keeps the effect, though it was still rendering.
#[test]
fn flatten_waits_for_the_effects() {
    let _on = Background::on();
    let (mut s, bg) = new_doc(300, 200);
    paste_red(&mut s, bg, Rect::new(100, 50, 200, 150));
    let fx = adj(&mut s, &blur());
    settle(&mut s);
    let want = comp(&s.active().unwrap().doc);
    vis(&mut s, bg, false);
    settle(&mut s);
    crate::smart_cmds::purge_stack_cache();
    slow(&s, fx);
    vis(&mut s, bg, true);
    assert!(stale(&s) > 0, "still rendering");
    s.execute("layer.flattenImage", json!({})).unwrap();
    let got = comp(&s.active().unwrap().doc);
    assert!(got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.01), "the blur is in the flat image");
}

/// Hiding a layer below shrank a Twirl on the Adjustment Layer: its box is the picture below, and
/// a smaller one was taken for the layer being scaled.
#[test]
fn hiding_a_layer_below_leaves_the_effects_settings_alone() {
    let (mut s, bg) = new_doc(600, 520);
    paste_red(&mut s, bg, Rect::new(40, 40, 340, 300));
    let fx = adj(&mut s, &[("filter.distort.twirl", json!({"angle": 40}))]);
    let before = params(&s, fx);
    assert!(before.get("radiusX").is_some());
    vis(&mut s, bg, false);
    assert_eq!(params(&s, fx), before);
}

/// A half-strength mask mixes the effect with the picture below; it used to cut the render too, so
/// an opaque picture turned a quarter transparent.
#[test]
fn a_soft_mask_counts_once() {
    let (mut s, _) = new_doc(64, 64);
    let fx = adj(&mut s, &[("image.adjustments.invert", json!({})), ("filter.blur.gaussianBlur", json!({"radius": 1}))]);
    s.edit("mask", |doc, _| {
        let mut m = photocraft_doc::LayerMask::reveal_all();
        m.surface.fill_rect(Rect::new(0, 0, 64, 64), &[0.5]);
        doc.layer_mut(fx).unwrap().mask = Some(m);
        Ok(())
    })
    .unwrap();
    let p = at(&s, 32, 32);
    assert!((p[3] - 1.0).abs() < 0.01 && (0..3).all(|c| (p[c] - 0.5).abs() < 0.01), "{p:?}");
}

/// What shows at once, before the full renders, in `s` after its last change.
fn preview(s: &Session) -> Option<Document> {
    let doc = s.active().unwrap().doc.clone();
    let p = crate::cmd::hr_live_preview::make(&doc, &[], &|| false)?;
    let mut d = (*doc).clone();
    assert!(p.put(&mut d));
    assert!(!stale_effect_layers(&d).is_empty(), "the full render still follows");
    Some(d)
}

fn pixel(d: &Document, x: i32, y: i32) -> Vec<f32> {
    let r = Rect::new(x, y, x + 1, y + 1);
    photocraft_compose::composite_to_surface(d, r, d.pixel_format(), None).read_region(r)
}

/// On a large file the old picture stayed for seconds after a layer under a slow Adjustment Layer
/// was hidden, or an effect was switched off.
#[test]
fn hiding_a_layer_or_an_effect_shows_before_the_full_render() {
    let _on = Background::on();
    let (mut s, bg) = new_doc(400, 300);
    let red = paste_red(&mut s, bg, Rect::new(0, 0, 400, 300));
    s.execute("filter.other.offset", json!({"layer": red.0, "horizontal": 200, "vertical": 0, "undefinedAreas": "transparent"})).unwrap();
    // Grain can't be made from a reduced copy.
    let fx = adj(&mut s, &[("filter.noise.addNoise", json!({"amount": 1}))]);
    assert!(settle(&mut s).2);
    assert!(is_red(&at(&s, 300, 150)) && !is_red(&at(&s, 100, 150)));

    let live = |s: &mut Session, id: LayerId| {
        slow(s, fx);
        s.execute("layer.smartFilter.setVisible", json!({"layer": id.0, "index": 0})).unwrap();
        preview(s).expect("a picture at once")
    };
    let d = live(&mut s, red);
    assert!(is_red(&pixel(&d, 100, 150)), "an effect under it off: {:?}", pixel(&d, 100, 150));
    assert!(settle(&mut s).2);

    slow(&s, fx);
    vis(&mut s, red, false);
    let d = preview(&s).expect("a picture at once");
    assert!(!is_red(&pixel(&d, 300, 150)), "a layer under it off: {:?}", pixel(&d, 300, 150));
    assert!(settle(&mut s).2);

    // A small change keeps the old render meanwhile: it is right nearly everywhere.
    slow(&s, fx);
    paste_red(&mut s, bg, Rect::new(10, 10, 30, 30));
    let doc = s.active().unwrap().doc.clone();
    assert!(crate::cmd::hr_live_preview::make(&doc, &[], &|| false).is_none());
    assert!(settle(&mut s).2);
    assert!(is_red(&at(&s, 20, 20)));
}

/// A render that got lost on the way is made again, without another click.
#[test]
fn a_lost_render_is_made_again() {
    let _on = Background::on();
    let (mut s, bg) = new_doc(400, 300);
    let red = paste_red(&mut s, bg, Rect::new(100, 80, 300, 220));
    let fx = adj(&mut s, &blur());
    settle(&mut s);
    slow(&s, fx);
    vis(&mut s, red, false);
    s.poll_jobs();
    crate::cmd::hr_live_job::lose(s.active().unwrap().doc.id);
    assert!(settle(&mut s).2);
    assert!(!is_red(&at(&s, 200, 150)));
}

// The ignored runs.

fn rss() -> (u64, u64) {
    let t = std::fs::read_to_string("/proc/self/status").unwrap();
    let g = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).unwrap().trim().trim_end_matches(" kB").trim().parse::<u64>().unwrap() / 1024;
    (g("VmRSS:"), g("VmHWM:"))
}
fn report(what: &str, n: usize, ui: f64, st: (f64, f64, bool)) {
    let (r, h) = rss();
    eprintln!("{what:<46} UI thread {ui:>7.0} ms | done after {:>7.0} ms (poll {:>5.0}) ok={} | renders {:>3} | RSS {r} MB peak {h}", st.0, st.1, st.2, n);
}
#[test]
#[ignore]
fn hr_background_toggle_times() {
    app_mode(true);
    let (w, h) = size();
    for n in [1usize, 3, 5] {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": w, "height": h, "background": "white"})).unwrap();
        let below = picture_layer(&mut s, w, h);
        let sets = [blur(), sharp(), grain(), blur(), sharp()];
        let ids: Vec<LayerId> = sets.iter().take(n).map(|f| adj(&mut s, f)).collect();
        settle(&mut s);
        eprintln!("=== {w}x{h}, {n} Adjustment Layer(s)");
        for round in 0..2 {
            for (name, id) in [("bottom Adjustment Layer", ids[0]), ("top Adjustment Layer", *ids.last().unwrap()), ("picture layer below", below)] {
                for v in [false, true] {
                    renders(&s);
                    let ui = vis(&mut s, id, v);
                    let st = settle(&mut s);
                    report(&format!("#{round} {name} {}", if v { "on" } else { "off" }), renders(&s).len(), ui, st);
                }
                if n == 1 && name.starts_with("top") { break; }
            }
        }
        // Rapid clicking on the eye.
        renders(&s);
        let mut worst = 0.0f64;
        let t = Instant::now();
        for i in 0..10 {
            worst = worst.max(vis(&mut s, ids[0], i % 2 == 1));
            let p = Instant::now();
            while p.elapsed() < Duration::from_millis(250) {
                let q = Instant::now();
                s.poll_jobs();
                worst = worst.max(q.elapsed().as_secs_f64() * 1000.0);
                std::thread::sleep(Duration::from_millis(16));
            }
        }
        let clicks = t.elapsed().as_secs_f64() * 1000.0;
        let st = settle(&mut s);
        report(&format!("10 quick eye clicks on the bottom ({clicks:.0} ms)"), renders(&s).len(), worst, st);
        // One effect's eye.
        for v in [false, true] {
            renders(&s);
            let t = Instant::now();
            s.execute("layer.smartFilter.setVisible", json!({"layer": ids[0].0, "index": 0, "visible": v})).unwrap();
            let ui = t.elapsed().as_secs_f64() * 1000.0;
            let st = settle(&mut s);
            report(&format!("effect eye {} (inline)", if v { "on" } else { "off" }), renders(&s).len(), ui, st);
        }
        eprintln!("history + document: {} MB", s.active().unwrap().memory_bytes() >> 20);
        crate::smart_cmds::purge_stack_cache();
    }
}

/// The picture as it should be: every render thrown away and made again, bottom to top.
fn truth(d: &Document) -> Vec<f32> { comp(&truth_doc(d)) }
fn truth_doc(d: &Document) -> Document {
    fn fresh(ls: &mut [Layer]) {
        for l in ls {
            if let LayerContent::Smart(sm) = &mut l.content && is_effect(sm) {
                sm.contents_id = SmartContentsId::fresh();
                sm.cache = None;
            }
            if let Some(sm) = l.effects.live.as_deref_mut() {
                sm.contents_id = SmartContentsId::fresh();
                sm.cache = None;
            }
            if let Some(c) = l.children_mut() { fresh(c); }
        }
    }
    let mut d = d.clone();
    fresh(&mut d.layers);
    la::inline(|| hr_below_memo::without(|| refresh_all(&mut d)));
    d
}
fn explain(d: &Document) {
    let t = truth_doc(d);
    for (_, _, l) in d.walk() {
        let Some(m) = t.layer(l.id) else { continue };
        if let (LayerContent::Smart(a), LayerContent::Smart(b)) = (&l.content, &m.content) {
            let r = d.bounds();
            let dif = match (&a.cache, &b.cache) {
                (Some(x), Some(y)) => {
                    let (p, q) = (x.read_region(r), y.read_region(r));
                    let n = x.format().channels();
                    let w = r.width() as usize;
                    let mut bb = [usize::MAX, usize::MAX, 0, 0];
                    let mut c = 0;
                    for (i, (u, v)) in p.chunks(n).zip(q.chunks(n)).enumerate() {
                        if u.iter().zip(v).any(|(u, v)| (u - v).abs() > 0.02) { c += 1; bb = [bb[0].min(i % w), bb[1].min(i / w), bb[2].max(i % w), bb[3].max(i / w)]; }
                    }
                    format!("{c} px differ in {bb:?}; content {:?} vs {:?}", x.content_bounds(), y.content_bounds())
                }
                (x, y) => format!("cache {} vs {}", x.is_some(), y.is_some()),
            };
            eprintln!("     >> {} {:?}: {dif}\n        has   {:?}\n        truth {:?}", l.id.0, l.name, a.smart_filters.iter().map(|f| format!("{} {}", f.command, f.params)).collect::<Vec<_>>(), b.smart_filters.iter().map(|f| f.params.to_string()).collect::<Vec<_>>());
        }
    }
}
/// The canvas as the app keeps it: only the reported damage is drawn again.
struct Canvas { rev: u64, bounds: Rect, surf: Surface }
impl Canvas {
    fn new(s: &Session) -> Self {
        let st = s.active().unwrap();
        Self { rev: st.revision, bounds: st.doc.bounds(), surf: photocraft_compose::composite_to_surface(&st.doc, st.doc.bounds(), st.doc.pixel_format(), None) }
    }
    fn frame(&mut self, s: &Session) {
        let st = s.active().unwrap();
        if st.revision == self.rev { return; }
        let span = self.rev >= st.damage_from() && self.rev < st.revision && self.bounds == st.doc.bounds();
        match st.last_damage.filter(|_| span) {
            Some(r) => {
                let r = r.intersect(&st.doc.bounds());
                if !r.is_empty() {
                    let p = photocraft_compose::composite_to_surface(&st.doc, r, st.doc.pixel_format(), None);
                    self.surf.write_region(r, &p.read_region(r));
                }
                self.rev = st.revision;
            }
            None => *self = Self::new(s),
        }
    }
}
fn settle_canvas(s: &mut Session, c: &mut Canvas) -> bool {
    let t = Instant::now();
    loop {
        c.frame(s);
        s.poll_jobs();
        c.frame(s);
        if !la::busy() && (stale(s) == 0 || !la::enabled()) { return true; }
        if t.elapsed() > Duration::from_secs(20) { return false; }
        std::thread::sleep(Duration::from_millis(5));
    }
}
struct Rng(u64);
impl Rng {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}
fn all(s: &Session) -> Vec<(LayerId, bool, bool)> {
    s.active().unwrap().doc.walk().into_iter().filter(|(_, _, l)| l.artboard().is_none()).map(|(_, _, l)| (l.id, is_effect_layer(l), l.is_group())).collect()
}

fn fuzz(asynchronous: bool, seeds: std::ops::Range<u64>) {
    app_mode(asynchronous);
    crate::cmd::hr_live_draft::register(crate::cmd::hr_live_draft::Scaler { factor: |_, _, k| k, scale: |_, _, _| {}, scale_by: |_, _, _| {} });
    let seeds = std::env::var("SEEDS").ok().and_then(|v| { let (a, b) = v.split_once('-')?; Some(a.parse().ok()?..b.parse().ok()?) }).unwrap_or(seeds);
    let fxs: Vec<(&str, Value)> = vec![
        ("filter.blur.gaussianBlur", json!({"radius": 3})),
        ("image.adjustments.curves", json!({"points": [[0, 40], [255, 200]]})),
        ("image.adjustments.invert", json!({})),
        ("filter.sharpen.unsharpMask", json!({"amount": 80, "radius": 2, "threshold": 0})),
        ("image.adjustments.hueSaturation", json!({"hue": 60})),
        ("filter.sharpen.hrTonalContrast", json!({})),
        ("filter.distort.twirl", json!({"angle": 40})),
        ("layer.layerStyle.dropShadow", json!({})),
        ("filter.camera.hrVignette", json!({})),
        ("filter.noise.addNoise", json!({"amount": 20})),
    ];
    let fxs: Vec<_> = fxs.into_iter().filter(|(c, _)| std::env::var("NOTWIRL").is_err() || !c.contains("twirl")).collect();
    let mut bad = 0;
    for seed in seeds {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut s = Session::new();
        let (w, h) = (600, 520);
        s.execute("file.new", json!({"width": w, "height": h, "background": if seed % 2 == 0 {"white"} else {"transparent"}})).unwrap();
        if seed % 3 != 0 {
            // Two artboards, the picture and its Adjustment Layers on the second.
            s.execute("layer.new.artboard", json!({"rect": [0, 0, 280, 500]})).unwrap();
            s.execute("layer.new.artboard", json!({"rect": [300, 10, 280, 500]})).unwrap();
        }
        picture_layer(&mut s, w, h);
        for _ in 0..2 {
            let f = fxs[r.n(fxs.len())].clone();
            adj(&mut s, &[f]);
        }
        if asynchronous { settle(&mut s); }
        let mut canvas = Canvas::new(&s);
        let mut log = Vec::new();
        for step in 0..14 {
            let ls = all(&s);
            let (id, _, _) = ls[r.n(ls.len())];
            // Some clicks land while the button is still held (an eye toggled at the press).
            let held = asynchronous && r.n(3) == 0;
            crate::cmd::hr_live_draft::set_dragging(held);
            if held {
                for (id, _, _) in &ls {
                    let d = &s.active().unwrap().doc;
                    if let Some(LayerContent::Smart(sm)) = d.layer(*id).map(|l| &l.content) { la::timed(sm.contents_id, Duration::from_secs(1)); }
                    if let Some(sm) = d.layer(*id).and_then(|l| l.effects.live.as_deref()) { la::timed(sm.contents_id, Duration::from_secs(1)); }
                }
            }
            let mut ex = |s: &mut Session, c: &str, p: Value| {
                let e = s.execute(c, p.clone());
                log.push(format!("{c} {p}{}", e.err().map_or(String::new(), |e| format!(" -> {e}"))));
            };
            match r.n(19) {
                // Effects under an Adjustment Layer: added to a layer, their eyes, all of them, one deleted.
                12 | 13 => {
                    let (c, mut p) = fxs[r.n(fxs.len())].clone();
                    ex(&mut s, "layer.select", json!({"layer": id.0}));
                    p["layer"] = json!(id.0);
                    ex(&mut s, c, p);
                }
                14 | 15 | 16 => ex(&mut s, "layer.smartFilter.setVisible", json!({"layer": id.0, "index": r.n(2)})),
                17 => ex(&mut s, "layer.smartFilter.disableSmartFilters", json!({"layer": id.0})),
                0 | 1 | 2 => {
                    let v = s.active().unwrap().doc.layer(id).unwrap().visible;
                    ex(&mut s, "layer.setProps", json!({"layer": id.0, "visible": !v}));
                }
                3 | 4 => {
                    // Copy a layer (or part of it) and paste it above layer `id`.
                    let src = ls[r.n(ls.len())].0;
                    ex(&mut s, "layer.select", json!({"layer": src.0}));
                    if r.n(2) == 0 {
                        ex(&mut s, "select.rect", json!({"x": 100, "y": 90, "width": 180, "height": 200}));
                    }
                    ex(&mut s, "edit.copy", json!({}));
                    ex(&mut s, "layer.select", json!({"layer": id.0}));
                    ex(&mut s, "edit.paste", json!({}));
                }
                5 => {
                    ex(&mut s, "layer.select", json!({"layer": id.0}));
                    ex(&mut s, "layer.new.layer", json!({}));
                    let n = s.active().unwrap().active_layer.unwrap();
                    if s.active().unwrap().doc.layer(n).unwrap().surface().is_some() && !is_effect_layer(s.active().unwrap().doc.layer(n).unwrap()) {
                        let (x, y) = (r.n(500) as i32, r.n(400) as i32);
                        dab(&mut s, n, x, y);
                        log.push(format!("dab {} {x},{y}", n.0));
                    }
                }
                6 | 7 => ex(&mut s, "edit.undo", json!({})),
                8 => ex(&mut s, "edit.redo", json!({})),
                9 => {
                    ex(&mut s, "layer.select", json!({"layer": id.0}));
                    let (c, p) = fxs[r.n(fxs.len())].clone();
                    ex(&mut s, NEW, json!({}));
                    let me = s.active().unwrap().active_layer.unwrap();
                    let mut p = p;
                    p["layer"] = json!(me.0);
                    ex(&mut s, c, p);
                }
                10 => ex(&mut s, "layer.setProps", json!({"layer": id.0, "opacity": 0.6})),
                11 => ex(&mut s, "layer.duplicate", json!({"layer": id.0})),
                _ => {
                    let c = ["layer.arrange.bringForward", "layer.arrange.sendBackward"][r.n(2)];
                    ex(&mut s, c, json!({"layer": id.0}));
                }
            }
            canvas.frame(&s);
            if held {
                s.poll_jobs();
                canvas.frame(&s);
                crate::cmd::hr_live_draft::set_dragging(false);
            }
            if asynchronous && r.n(3) == 0 {
                // The next click comes before the render lands; make some stacks count as slow.
                for (id, _, _) in all(&s) {
                    if let Some(LayerContent::Smart(sm)) = s.active().unwrap().doc.layer(id).map(|l| &l.content) {
                        la::timed(sm.contents_id, Duration::from_secs(1));
                    }
                }
                s.poll_jobs();
                continue;
            }
            let st = (0, 0, settle_canvas(&mut s, &mut canvas));
            let d = s.active().unwrap().doc.clone();
            let (a, b) = (comp(&d), truth(&d));
            let shown = canvas.surf.read_region(d.bounds());
            let off = a.iter().zip(&shown).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            if off > 0.02 {
                eprintln!("CANVAS NOT REDRAWN seed {seed} step {step}: worst {off}\n   {}", log.join("\n   "));
                for (dep, _, l) in d.walk() { eprintln!("     {dep:?} {} {:?} vis {} op {} clip {} {}", l.id.0, l.name, l.visible, l.opacity, l.clipped, l.content.kind_name()); }
                explain(&d);
                bad += 1;
                break;
            }
            let worst = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
            if worst > 0.02 || !st.2 {
                let n = d.pixel_format().channels();
                let cnt = a.chunks(n).zip(b.chunks(n)).filter(|(x, y)| x.iter().zip(*y).any(|(p, q)| (p - q).abs() > 0.02)).count();
                eprintln!("BAD seed {seed} step {step}: worst {worst} in {cnt} px, settled {}\n   {}", st.2, log.join("\n   "));
                for (dep, _, l) in d.walk() { eprintln!("     {dep:?} {} {:?} vis {} op {} clip {} {}", l.id.0, l.name, l.visible, l.opacity, l.clipped, l.content.kind_name()); }
                explain(&d);
                bad += 1;
                break;
            }
        }
    }
    eprintln!("{bad} bad");
    assert_eq!(bad, 0);
}
#[test]
#[ignore]
fn hr_background_fuzz_inline() { fuzz(false, 1..120) }
#[test]
#[ignore]
fn hr_background_fuzz_async() { fuzz(true, 1..80) }

/// Paste under stacked Adjustment Layers: how long until the pasted layer is in the picture.
#[test]
#[ignore]
fn hr_background_paste_below() {
    app_mode(true);
    let (w, h) = size();
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h, "background": "white"})).unwrap();
    let below = picture_layer(&mut s, w, h);
    for f in [blur(), sharp(), grain()] { adj(&mut s, &f); }
    settle(&mut s);
    for id in all(&s) { if let Some(LayerContent::Smart(sm)) = s.active().unwrap().doc.layer(id.0).map(|l| &l.content) { la::timed(sm.contents_id, Duration::from_secs(1)); } }
    s.execute("layer.select", json!({"layer": below.0})).unwrap();
    s.execute("select.rect", json!({"x": 1500, "y": 1500, "width": 1200, "height": 900})).unwrap();
    s.execute("edit.copy", json!({})).unwrap();
    let r = Rect::new(w / 2, h / 2, w / 2 + 1, h / 2 + 1);
    let at = |s: &Session| { let d = &s.active().unwrap().doc; photocraft_compose::composite_to_surface(d, r, d.pixel_format(), None).read_region(r) };
    // Red, so it is easy to see.
    s.execute("edit.paste", json!({})).unwrap();
    settle(&mut s);
    let before = at(&s);
    renders(&s);
    let t = Instant::now();
    s.edit("Paste red", |doc, active| {
        let mut l = Layer::raster("red", doc.pixel_format());
        l.surface_mut().unwrap().fill_rect(Rect::new(w / 2 - 500, h / 2 - 500, w / 2 + 500, h / 2 + 500), &[1.0, 0.0, 0.0, 1.0]);
        let id = crate::layer_place::insert_new(doc, *active, l, crate::layer_place::Place::AutoEditable);
        *active = Some(id);
        Ok(())
    }).unwrap();
    let ui = t.elapsed().as_secs_f64() * 1000.0;
    let mut seen = None;
    while t.elapsed() < Duration::from_secs(60) {
        s.poll_jobs();
        if seen.is_none() && at(&s) != before { seen = Some(t.elapsed().as_secs_f64() * 1000.0); }
        if !la::busy() && stale(&s) == 0 { break; }
        std::thread::sleep(Duration::from_millis(16));
    }
    eprintln!("paste under 3: UI {ui:.0} ms, first visible {seen:?} ms, final {:.0} ms, renders {}", t.elapsed().as_secs_f64() * 1000.0, renders(&s).len());
}
#[test]
#[ignore]
fn hr_background_fast_hit_then_slow() {
    app_mode(true);
    let (w, h) = (4000, 3000);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": w, "height": h, "background": "white"})).unwrap();
    picture_layer(&mut s, w, h);
    let a = adj(&mut s, &blur());
    let b = adj(&mut s, &sharp());
    settle(&mut s);
    let ca = |s: &Session, id: LayerId| match &s.active().unwrap().doc.layer(id).unwrap().content { LayerContent::Smart(sm) => sm.contents_id, _ => unreachable!() };
    let cb = ca(&s, b);
    la::timed(cb, Duration::from_secs(1));
    for i in 0..6 {
        let ui = vis(&mut s, a, i % 2 == 1);
        let st = settle(&mut s);
        eprintln!("toggle {i}: UI {ui:.0} ms, done {:.0}", st.0);
        if i == 2 {
            // An unrelated setting of b touched and put back: a cache hit, timed as fast.
            for v in [false, true] {
                let t = Instant::now();
                s.execute("layer.smartFilter.setVisible", json!({"layer": b.0, "index": 1, "visible": v})).unwrap();
                eprintln!("   effect eye {v}: UI {:.0} ms", t.elapsed().as_secs_f64() * 1000.0);
                settle(&mut s);
            }
        }
    }
}


/// Magnus's file: a 9156 px artboard among others on a 42605 px canvas, locked Add Noise over a picture
/// with another hidden below. Layers and effects under the Adjustment Layer off and on.
#[test]
#[ignore]
fn hr_background_big_boards() {
    app_mode(true);
    let b: i32 = std::env::var("BOARD").ok().and_then(|v| v.parse().ok()).unwrap_or(9156);
    let mut s = Session::new();
    s.execute("file.new", json!({"width": b * 42605 / 9156, "height": b, "background": "transparent"})).unwrap();
    let step = b + b / 100;
    for i in 1..4 {
        s.execute("layer.new.artboard", json!({"rect": [i * step, 0, b, b], "background": "transparent"})).unwrap();
    }
    s.execute("layer.new.artboard", json!({"rect": [0, 0, b, b], "background": "transparent"})).unwrap();
    let fill = |s: &mut Session, name: &str, c: [f32; 4]| {
        s.execute("layer.new.layer", json!({})).unwrap();
        let id = s.active().unwrap().active_layer.unwrap();
        s.edit(name, |doc, _| {
            doc.layer_mut(id).unwrap().surface_mut().unwrap().fill_rect(Rect::new(0, 0, b, b), &c);
            Ok(())
        })
        .unwrap();
        id
    };
    let v2 = fill(&mut s, "V2", [0.0, 0.0, 1.0, 1.0]);
    let v1 = fill(&mut s, "V1", [1.0, 0.0, 0.0, 1.0]);
    s.execute("filter.blur.gaussianBlur", json!({"layer": v1.0, "radius": 30})).unwrap();
    let noise = [("filter.noise.addNoise", json!({"amount": 5}))];
    let a = adj(&mut s, &noise);
    s.execute("layer.lockLayers", json!({"layer": a.0, "all": true})).ok();
    s.execute("layer.lockLayers", json!({"layer": v1.0, "all": true})).ok();
    for (d, _, l) in s.active().unwrap().doc.walk() {
        eprintln!("  {d:?} {} {} {} live {}", l.id.0, l.name, l.content.kind_name(), l.effects.live.is_some());
    }
    eprintln!("start {:?} notice {:?}", settle(&mut s), la::take_notice());
    let mut check = |what: &str, s: &mut Session, c: &str, p: Value| {
        let old = at(s, b / 2, b / 2);
        let t = Instant::now();
        let e = s.execute(c, p).err();
        let ui = t.elapsed().as_millis();
        let mut first = (at(s, b / 2, b / 2) != old).then_some(ui);
        while first.is_none() && t.elapsed() < Duration::from_secs(20) && (la::busy() || stale(s) > 0) {
            s.poll_jobs();
            if at(s, b / 2, b / 2) != old {
                first = Some(t.elapsed().as_millis());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        let st = settle(s);
        let st = (t.elapsed().as_secs_f64() * 1000.0, st.1, st.2);
        eprint!("[new picture after {first:?} ms] ");
        let rss = std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with("VmRSS")).map(str::to_string);
        eprintln!("{what:<22} err {e:?} UI {ui} ms done {:.0} ms worst poll {:.0} ok {} px {:?} notice {:?} {rss:?}", st.0, st.1, st.2, at(s, b / 2, b / 2), la::take_notice());
    };
    for _ in 0..2 {
        check("V1 off", &mut s, "layer.setProps", json!({"layer": v1.0, "visible": false}));
        check("V1 on", &mut s, "layer.setProps", json!({"layer": v1.0, "visible": true}));
        check("effect on V1 off", &mut s, "layer.smartFilter.setVisible", json!({"layer": v1.0, "index": 0}));
        check("effect on V1 on", &mut s, "layer.smartFilter.setVisible", json!({"layer": v1.0, "index": 0}));
        check("V2 off", &mut s, "layer.setProps", json!({"layer": v2.0, "visible": false}));
        check("V1 off", &mut s, "layer.setProps", json!({"layer": v1.0, "visible": false}));
        check("both on", &mut s, "edit.undo", json!({}));
        check("undo", &mut s, "edit.undo", json!({}));
    }
}

//! fork: Magnus's standard update system (see FORK.md): the round button beside the theme toggle,
//! its popover, two channels (Stable = `main`, Experimental = `experimental`), local incremental
//! builds, crash rollback through the `photocraft-hr` launcher.
//!
//! Active only when the app was started by the launcher (`PHOTOCRAFT_HR_HOME` is set); a plain
//! `cargo run` shows no button.

pub mod engine;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, Vec2, pos2, vec2};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use engine::{Change, Channel, CheckResult, Event, JobMsg, Pending, Progress, State, short};

const EXPERIMENTAL_EVERY: Duration = Duration::from_secs(15);
const STABLE_EVERY: Duration = Duration::from_secs(6 * 3600);
const HEALTH_AFTER: Duration = Duration::from_secs(4);
const POPOVER_W: f32 = 372.0;

#[derive(Default)]
pub(crate) struct Runtime {
    hr: Option<Box<Hr>>,
    init: bool,
}

struct Job {
    rx: Receiver<JobMsg>,
    cancel: Arc<AtomicBool>,
    channel: Channel,
    progress: Progress,
    /// The commit the job builds, once known (from the check).
    target: String,
    message: String,
}

#[derive(Clone, PartialEq)]
enum NoticeKind {
    BuildFailed,
    Offline,
    Crashed,
}

struct Notice {
    kind: NoticeKind,
    title: String,
    message: String,
    log: Option<String>,
    show_log: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum ToastKind {
    NewChange,
    AutoCountdown,
    Waiting,
    Info,
}

struct Toast {
    kind: ToastKind,
    title: String,
    text: String,
    since: Instant,
}

struct Overlay {
    title: String,
    detail: String,
    bad: bool,
    until: Instant,
}

struct Hr {
    home: PathBuf,
    state: State,
    /// The commit this process was built from.
    running: String,
    _lock: Option<std::fs::File>,
    started: Instant,
    health_written: bool,
    pending: [Option<Pending>; 2],
    checked_at: Option<Instant>,
    next_check: [Instant; 2],
    check: Option<(Channel, Receiver<CheckResult>)>,
    check_requested: bool,
    offline: bool,
    job: Option<Job>,
    notice: Option<Notice>,
    open: bool,
    dot: bool,
    toast: Option<Toast>,
    unsaved_dialog: bool,
    overlay: Option<Overlay>,
    countdown: Option<Instant>,
    close_at: Option<Instant>,
    /// fork: a restart waiting on the save prompt (commit, whether the prompt has shown). The
    /// overlay waits until every document is answered, so it never covers the prompt.
    close_wait: Option<(String, bool, Instant)>,
    /// Heads a toast was already shown for.
    announced: Vec<String>,
    history_open: bool,
    /// Next look at `state.json` for the launcher's event: it writes "updated" only after this
    /// build's health marker, so later than the read at start.
    event_poll: Instant,
}

fn idx(c: Channel) -> usize {
    match c {
        Channel::Stable => 0,
        Channel::Experimental => 1,
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

impl Hr {
    fn from_env() -> Option<Box<Self>> {
        let home = PathBuf::from(std::env::var_os("PHOTOCRAFT_HR_HOME")?);
        let state = match State::load(&home) {
            Ok(s) => s,
            Err(e) => {
                log::warn!("Updates: {e}");
                return None;
            }
        };
        let running = photocraft_engine::build_info::git_sha().map(str::to_string).unwrap_or_else(|| state.installed.commit.clone());
        // fork: the shortcuts are named "Imagine" now; replace old ones once, off the UI thread.
        let shortcut_home = home.clone();
        if let Err(e) = std::thread::Builder::new().name("hr-shortcuts".into()).spawn(move || engine::rename_shortcuts(&shortcut_home)) {
            log::warn!("Updates: {e}");
        }
        // fork: ffmpeg for video, downloaded once in the background (UPSTREAM.md › Animation mode).
        let ffmpeg_home = home.clone();
        if let Err(e) = std::thread::Builder::new().name("hr-ffmpeg".into()).spawn(move || engine::ensure_ffmpeg(&ffmpeg_home)) {
            log::warn!("Updates: {e}");
        }
        let lock = std::fs::File::create(home.join("running.lock")).ok().filter(|f| f.try_lock().is_ok());
        let now = Instant::now();
        Some(Box::new(Self {
            home,
            state,
            running,
            _lock: lock,
            started: now,
            health_written: false,
            pending: [None, None],
            checked_at: None,
            next_check: [now, now],
            check: None,
            check_requested: false,
            offline: false,
            job: None,
            notice: None,
            open: false,
            dot: false,
            toast: None,
            unsaved_dialog: false,
            overlay: None,
            countdown: None,
            close_at: None,
            close_wait: None,
            announced: Vec::new(),
            history_open: false,
            event_poll: now,
        }))
    }

    fn save(&self) {
        if let Err(e) = self.state.save(&self.home) {
            log::warn!("Updates: {e}");
        }
    }

    fn src(&self) -> PathBuf {
        self.home.join("src")
    }

    fn toast(&mut self, kind: ToastKind, title: impl Into<String>, text: impl Into<String>) {
        self.toast = Some(Toast { kind, title: title.into(), text: text.into(), since: Instant::now() });
    }

    /// The launcher's report of what happened at the last update.
    fn take_event(&mut self) {
        let Some(event) = self.state.event.take() else { return };
        self.save();
        match event {
            Event::Updated { commit, message } => {
                let from = self.state.previous.as_ref().map(|p| p.commit.clone()).unwrap_or_default();
                let changes = engine::changes_between(&self.src(), &from, &commit);
                let entry = engine::HistoryEntry { time: now_unix(), channel: self.state.installed.channel, commit: commit.clone(), changes };
                self.state.history.insert(0, entry);
                self.state.history.truncate(engine::HISTORY_MAX);
                self.save();
                self.toast(ToastKind::Info, format!("Updated to {}", short(&commit)), message);
            }
            Event::Crashed { commit, back_to } => {
                self.overlay = Some(Overlay {
                    title: "Crashed on launch".into(),
                    detail: "Going back to the previous version".into(),
                    bad: true,
                    until: Instant::now() + Duration::from_millis(1800),
                });
                self.notice = Some(Notice {
                    kind: NoticeKind::Crashed,
                    title: "The new version crashed on launch".into(),
                    message: format!("The app went back to {} automatically. Change {} is flagged and the AI has been told.", short(&back_to), short(&commit)),
                    log: None,
                    show_log: false,
                });
                let log = app_log_tail();
                engine::report(
                    format!("Crashed on launch: {}", short(&commit)),
                    format!("Commit {commit} crashed on launch (no health marker) and was rolled back to {back_to}.\n\nApp log (end):\n\n```\n{log}\n```\n"),
                );
            }
        }
    }

    fn installed_channel(&self) -> Channel {
        self.state.installed.channel
    }

    fn every(c: Channel) -> Duration {
        match c {
            Channel::Experimental => EXPERIMENTAL_EVERY,
            Channel::Stable => STABLE_EVERY,
        }
    }

    fn start_check(&mut self, c: Channel, ctx: &egui::Context) {
        if self.check.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let src = self.src();
        let installed = self.state.installed.commit.clone();
        let known = self.pending[idx(c)].as_ref().map(|p| p.head.clone());
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().name("update check".into()).spawn(move || {
            let _ = tx.send(engine::check(&src, c, &installed, known.as_deref()));
            ctx.request_repaint();
        });
        if spawned.is_ok() {
            self.check = Some((c, rx));
        }
        self.next_check[idx(c)] = Instant::now() + Self::every(c);
    }

    fn poll_check(&mut self, unsaved: bool) {
        let Some((c, rx)) = &self.check else { return };
        let c = *c;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => CheckResult::Failed("the check stopped".into()),
        };
        self.check = None;
        self.checked_at = Some(Instant::now());
        match result {
            CheckResult::Found(p) => {
                if self.offline {
                    self.offline = false;
                    if self.notice.as_ref().is_some_and(|n| n.kind == NoticeKind::Offline) {
                        self.notice = None;
                        self.toast(ToastKind::Info, "Back online", "");
                    }
                }
                let new = c == self.installed_channel() && p.count > 0 && !self.announced.contains(&p.head);
                let head = p.head.clone();
                let flagged = self.state.flagged.contains(&head);
                let message = p.changes.first().map(|ch| ch.message.clone()).unwrap_or_default();
                self.pending[idx(c)] = Some(p);
                if new {
                    self.announced.push(head);
                    self.dot = true;
                    // A head that crashed on launch is never installed again by itself (no loop);
                    // the popover still offers it, marked "crashed last time".
                    if c == Channel::Experimental && self.job.is_none() && !flagged {
                        if self.state.auto_update && self.state.selected == Channel::Experimental {
                            if unsaved {
                                self.toast(ToastKind::Waiting, "A change is waiting", message);
                            } else {
                                self.countdown = Some(Instant::now() + Duration::from_secs(3));
                                self.toast(ToastKind::AutoCountdown, "Updating in 3 seconds", message);
                            }
                        } else if !self.open {
                            self.toast(ToastKind::NewChange, "New change on Experimental", message);
                        }
                    }
                }
            }
            CheckResult::Unchanged => {
                self.offline = false;
            }
            CheckResult::Offline => {
                self.offline = true;
                if self.check_requested {
                    self.offline_notice();
                }
            }
            CheckResult::Failed(e) => log::warn!("Update check: {e}"),
        }
        self.check_requested = false;
    }

    fn offline_notice(&mut self) {
        self.notice = Some(Notice { kind: NoticeKind::Offline, title: "You're offline".into(), message: String::new(), log: None, show_log: false });
    }

    /// The pending update or switch for the selected channel, if any.
    fn shown_pending(&self) -> Option<&Pending> {
        let p = self.pending[idx(self.state.selected)].as_ref()?;
        if self.state.selected != self.installed_channel() || p.count > 0 { Some(p) } else { None }
    }

    fn start_job(&mut self, ctx: &egui::Context) {
        if self.job.is_some() {
            return;
        }
        self.notice = None;
        self.countdown = None;
        let c = self.state.selected;
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let home = self.home.clone();
        let total = std::fs::read_to_string(home.join("build_total")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(600);
        let stop = cancel.clone();
        let ctx2 = ctx.clone();
        let spawned = std::thread::Builder::new().name("update".into()).spawn(move || {
            let (inner_tx, inner_rx) = channel();
            let forward = std::thread::spawn(move || {
                for m in inner_rx {
                    if tx.send(m).is_err() {
                        break;
                    }
                    ctx2.request_repaint();
                }
            });
            engine::run_job(&home, c, total, &stop, &inner_tx);
            drop(inner_tx);
            let _ = forward.join();
        });
        if spawned.is_err() {
            return;
        }
        let (target, message) = self.pending[idx(c)]
            .as_ref()
            .map(|p| (p.head.clone(), p.changes.first().or(p.head_change.as_ref()).map(|ch| ch.message.clone()).unwrap_or_default()))
            .unwrap_or_default();
        self.job = Some(Job {
            rx,
            cancel,
            channel: c,
            progress: Progress { step: engine::FETCH, index: 1, of: engine::STEPS, percent: 0.0, detail: String::new() },
            target,
            message,
        });
    }

    fn poll_job(&mut self, ctx: &egui::Context, unsaved: bool) {
        loop {
            let Some(job) = &mut self.job else { return };
            let msg = match job.rx.try_recv() {
                Ok(m) => m,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => JobMsg::Failed("the update stopped".into()),
            };
            match msg {
                JobMsg::Progress(p) => job.progress = p,
                JobMsg::Ready { commit, message } => {
                    job.target = commit.clone();
                    job.message = message;
                    job.progress = Progress { step: engine::RESTART, index: engine::STEPS, of: engine::STEPS, percent: 100.0, detail: String::new() };
                    self.restart(&commit, ctx, unsaved);
                    return;
                }
                JobMsg::Cancelled => {
                    self.job = None;
                    self.toast(ToastKind::Info, "Update cancelled", "");
                }
                JobMsg::Offline => {
                    self.job = None;
                    self.offline = true;
                    self.offline_notice();
                }
                JobMsg::BuildFailed { log, log_path } => {
                    let channel = job.channel;
                    let target = job.target.clone();
                    self.job = None;
                    let tail: Vec<&str> = log.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
                    // An automatic update fails out of sight: say so outside the popover too.
                    self.dot = true;
                    if !self.open {
                        self.toast(
                            ToastKind::Info,
                            "The update failed to build",
                            format!("You're still on {}. Open Updates for the log.", short(&self.running)),
                        );
                    }
                    self.notice = Some(Notice {
                        kind: NoticeKind::BuildFailed,
                        title: "The build failed".into(),
                        message: format!("You're still on {}. The error was sent back to the AI, which will fix it.", short(&self.running)),
                        log: Some(tail.join("\n")),
                        show_log: false,
                    });
                    engine::report(
                        format!("Build failed on {}: {}", channel.label(), short(&target)),
                        format!(
                            "Building {target} (branch `{}`) on Magnus's PC failed. Full log on the PC: `{}`\n\n```\n{log}\n```\n",
                            channel.branch(),
                            log_path.display()
                        ),
                    );
                }
                JobMsg::Failed(e) => {
                    self.job = None;
                    self.notice = Some(Notice {
                        kind: NoticeKind::BuildFailed,
                        title: "The build failed".into(),
                        message: format!("You're still on {}.", short(&self.running)),
                        log: Some(e),
                        show_log: false,
                    });
                }
            }
        }
    }

    /// Hands over to the swap helper and closes the app (through its usual unsaved-work prompt).
    fn restart(&mut self, commit: &str, ctx: &egui::Context, unsaved: bool) {
        let mut c = std::process::Command::new(engine::helper(&self.home));
        c.arg("--swap").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        engine::hide_window(&mut c);
        if let Err(e) = c.spawn() {
            self.job = None;
            self.notice = Some(Notice {
                kind: NoticeKind::BuildFailed,
                title: "The build failed".into(),
                message: format!("You're still on {}.", short(&self.running)),
                log: Some(format!("Could not start the update helper: {e}")),
                show_log: false,
            });
            return;
        }
        self.open = false;
        if unsaved {
            // Ask about unsaved documents first; the overlay comes once they are all answered.
            self.close_wait = Some((commit.to_string(), false, Instant::now()));
            self.close_at = Some(Instant::now());
            ctx.request_repaint();
            return;
        }
        self.show_restarting(commit);
        self.close_at = Some(Instant::now() + Duration::from_millis(400));
        ctx.request_repaint_after(Duration::from_millis(400));
    }

    fn show_restarting(&mut self, commit: &str) {
        self.overlay = Some(Overlay {
            title: "Restarting".into(),
            detail: format!("Opening {}", short(commit)),
            bad: false,
            until: Instant::now() + Duration::from_secs(20),
        });
    }

    /// fork: follows the save prompt a restart opened. All answered: show the overlay while the
    /// app closes. Cancelled: keep the app, and the helper installs at the next exit.
    fn follow_close_wait(&mut self, unsaved: bool, asking: bool) {
        let Some((commit, seen, since)) = self.close_wait.as_mut() else { return };
        if self.close_at.is_some() {
            return;
        }
        if !unsaved {
            let commit = commit.clone();
            self.close_wait = None;
            self.show_restarting(&commit);
            return;
        }
        if asking {
            *seen = true;
            return;
        }
        // The prompt went away with work still unsaved (Cancel), or never came up.
        if *seen || since.elapsed() > Duration::from_secs(3) {
            self.close_wait = None;
            if self.job.as_ref().is_some_and(|j| j.progress.step == engine::RESTART) {
                self.job = None;
            }
            self.toast(ToastKind::Info, "A change is waiting", "It installs when the app closes.");
        }
    }

    fn tick(&mut self, ctx: &egui::Context, unsaved: bool, asking: bool) {
        let now = Instant::now();
        if !self.health_written && now.duration_since(self.started) >= HEALTH_AFTER {
            self.health_written = true;
            let dir = self.home.join("health");
            let _ = std::fs::create_dir_all(&dir);
            if let Err(e) = std::fs::write(dir.join(&self.running), b"ok") {
                log::warn!("Updates: could not write the health marker: {e}");
            }
        }
        if now.duration_since(self.started) < HEALTH_AFTER + Duration::from_secs(10) && now >= self.event_poll {
            self.event_poll = now + Duration::from_millis(500);
            if let Ok(fresh) = State::load(&self.home)
                && fresh.event.is_some()
            {
                self.state = fresh;
                self.take_event();
            }
        }
        self.poll_check(unsaved);
        self.poll_job(ctx, unsaved);
        if self.job.is_none() && self.close_at.is_none() {
            for c in [self.installed_channel(), self.state.selected] {
                if now >= self.next_check[idx(c)] {
                    self.start_check(c, ctx);
                }
            }
        }
        if let Some(at) = self.countdown
            && now >= at
        {
            self.countdown = None;
            self.toast = None;
            if unsaved {
                self.toast(ToastKind::Waiting, "A change is waiting", "");
            } else {
                self.start_job(ctx);
            }
        }
        if let Some(at) = self.close_at
            && now >= at
        {
            self.close_at = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.follow_close_wait(unsaved, asking);
        if self.overlay.as_ref().is_some_and(|o| now >= o.until) {
            self.overlay = None;
            // A close the user cancelled keeps the app; the helper still waits and installs at exit.
            if self.job.as_ref().is_some_and(|j| j.progress.step == engine::RESTART) {
                self.job = None;
                self.toast(ToastKind::Info, "A change is waiting", "It installs when the app closes.");
            }
        }
        if self.toast.as_ref().is_some_and(|t| matches!(t.kind, ToastKind::Info | ToastKind::NewChange) && now.duration_since(t.since) > Duration::from_secs(8))
        {
            self.toast = None;
        }
        // Keep the "Checked 9 s ago" line and the checks moving.
        ctx.request_repaint_after(Duration::from_secs(1));
    }

    fn press_update(&mut self, ctx: &egui::Context, unsaved: bool) {
        if unsaved {
            self.unsaved_dialog = true;
        } else {
            self.start_job(ctx);
        }
    }
}

/// The app's log, for crash reports.
fn app_log_tail() -> String {
    let dir = std::env::var_os("PHOTOCRAFT_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Photocraft")));
    let Some(dir) = dir else { return String::new() };
    let text = std::fs::read_to_string(dir.join("logs").join("photocraft.1.log"))
        .or_else(|_| std::fs::read_to_string(dir.join("logs").join("photocraft.log")))
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(80).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

fn hr(app: &mut PhotocraftApp) -> Option<&mut Hr> {
    if !app.hr_rt.init {
        app.hr_rt.init = true;
        app.hr_rt.hr = Hr::from_env();
        if let Some(h) = app.hr_rt.hr.as_mut() {
            h.take_event();
        }
    }
    app.hr_rt.hr.as_deref_mut()
}

/// Help ▸ Check for Updates: opens the popover and checks now.
pub(crate) fn open_and_check(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    let Some(h) = hr(app) else { return false };
    h.open = true;
    h.dot = false;
    h.check_requested = true;
    let c = h.state.selected;
    h.pending[idx(c)] = None;
    h.start_check(c, ctx);
    true
}

/// Once per frame.
pub(crate) fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let unsaved = app.has_unsaved_work();
    let asking = app.discard.is_some(); // fork: the save prompt is up
    if let Some(h) = hr(app) {
        h.tick(ctx, unsaved, asking);
    }
}

// ------------------------------------------------------------------------------------- the button

/// The round button in the title bar, next to the window controls.
pub(crate) fn button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some(h) = hr(app) else { return };
    let t = Tokens::get(ui.ctx());
    // fork: the options bar's control height, with the progress ring on the button's own edge so
    // nothing reaches outside it (UPSTREAM.md › Title bar: layout menu and update button).
    let side = crate::widgets::bar::CONTROL_H;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let busy = h.job.is_some();
    let name = if busy {
        "Updating"
    } else if h.dot {
        "Update available"
    } else {
        "Updates"
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let resp = resp.on_hover_text(name);
    let p = ui.painter();
    let c = rect.center();
    let r = side / 2.0 - 0.5;
    let fill = if h.open {
        t.pressed
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    let edge = if h.open || resp.has_focus() { t.accent_border } else { t.field_border };
    p.circle(c, r, fill, Stroke::new(1.0, edge));
    crate::icons::paint(ui, rect, "rotate-cw", 14.0, if busy || h.open { t.accent } else { t.icon });
    if let Some(job) = &h.job {
        // The ring runs on the button's edge, inside its 26 pt.
        let frac = (job.progress.percent / 100.0).clamp(0.02, 1.0);
        let ring = r - 0.75;
        p.circle_stroke(c, ring, Stroke::new(1.5, t.accent_soft));
        let n = 48;
        let pts: Vec<egui::Pos2> = (0..=n)
            .map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / n as f32;
                c + vec2(a.cos(), a.sin()) * ring
            })
            .collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.0, t.accent)));
    } else if h.dot {
        let d = c + vec2(r * 0.68, -r * 0.68);
        p.circle_filled(d, 4.5, t.chrome);
        p.circle_filled(d, 3.25, t.accent);
    }
    if resp.clicked() {
        h.open = !h.open;
        if h.open {
            h.dot = false;
            if matches!(h.toast.as_ref().map(|t| t.kind), Some(ToastKind::NewChange)) {
                h.toast = None;
            }
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("hr-update-button"), rect));
}

// ------------------------------------------------------------------------------------ the popover

fn primary(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32, enabled: bool) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.primary_text).font(crate::theme::medium(13.0)))
        .fill(t.primary_bg)
        .corner_radius(t.radius)
        .min_size(vec2(width, 34.0));
    ui.add_enabled(enabled, b).clicked()
}

fn secondary(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text).font(crate::theme::medium(13.0)))
        .fill(t.field)
        .stroke(Stroke::new(1.0, t.field_border))
        .corner_radius(t.radius)
        .min_size(vec2(width, 34.0));
    ui.add(b).clicked()
}

fn ghost(ui: &mut egui::Ui, t: &Tokens, label: &str, width: f32) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text_dim).font(crate::theme::medium(13.0))).frame(false).min_size(vec2(width, 30.0));
    ui.add(b).clicked()
}

fn small(ui: &mut egui::Ui, t: &Tokens, label: &str) -> bool {
    let b = egui::Button::new(RichText::new(label).color(t.text).size(12.0)).fill(t.field).stroke(Stroke::new(1.0, t.field_border)).corner_radius(t.radius_sm);
    ui.add(b).clicked()
}

fn change_list(ui: &mut egui::Ui, t: &Tokens, p: &Pending, flagged: &[String], now: i64) {
    let mut list: Vec<&Change> = p.changes.iter().collect();
    if list.is_empty()
        && let Some(h) = &p.head_change
    {
        list.push(h);
    }
    for (i, ch) in list.iter().enumerate() {
        if i > 0 {
            ui.separator();
        }
        ui.label(RichText::new(&ch.message).color(t.text).font(crate::theme::medium(13.0)));
        let mut meta = format!("{} · {}", short(&ch.commit), engine::ago(ch.time, now));
        if p.older {
            meta.push_str(" · older than current");
        }
        if flagged.iter().any(|f| f == &ch.commit) {
            meta.push_str(" · crashed last time");
        }
        ui.label(RichText::new(meta).color(t.text_dim).size(12.0));
    }
    if p.count > list.len() {
        ui.label(RichText::new(format!("and {} older", p.count - list.len())).color(t.text_dim).size(12.0));
    }
}

fn toggle(ui: &mut egui::Ui, t: &Tokens, on: &mut bool, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    let p = ui.painter();
    let (bg, border, knob) = if *on { (t.accent_soft, t.accent, t.accent) } else { (t.field, t.field_border, t.text_dim) };
    p.rect(rect, CornerRadius::same(10), bg, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    let x = if *on { rect.right() - 10.0 } else { rect.left() + 10.0 };
    p.circle_filled(pos2(x, rect.center().y), 7.0, knob);
    if resp.clicked() {
        *on = !*on;
        return true;
    }
    false
}

fn progress_block(ui: &mut egui::Ui, t: &Tokens, p: &Progress) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(p.step).color(t.text).font(crate::theme::semibold(13.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0}%", p.percent)).color(t.text_dim));
        });
    });
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(3), t.field);
    let mut fill = rect;
    fill.set_width(rect.width() * (p.percent / 100.0).clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, CornerRadius::same(3), t.accent);
    ui.horizontal(|ui| {
        ui.label(RichText::new(&p.detail).color(t.text_dim).size(12.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("Step {} of {}", p.index, p.of)).color(t.text_dim).size(12.0));
        });
    });
}

enum Act {
    None,
    Update,
    Cancel,
    Check,
    Dismiss,
    Retry,
}

fn popover(h: &mut Hr, ctx: &egui::Context, t: &Tokens, unsaved: bool) {
    let Some(btn) = ctx.data(|d| d.get_temp::<Rect>(egui::Id::unique("hr-update-button"))) else { return };
    let pos = pos2((btn.right() - POPOVER_W).max(8.0), btn.bottom() + 8.0);
    let now = now_unix();
    let mut act = Act::None;
    let area = egui::Area::new(egui::Id::unique("hr-update-popover")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg + 4.0)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(POPOVER_W - 32.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                let w = ui.available_width();
                // Header.
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Updates").color(t.text).font(crate::theme::semibold(15.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let checked = if h.check.is_some() {
                            "Checking".to_string()
                        } else {
                            match h.checked_at {
                                Some(at) if at.elapsed() < Duration::from_secs(45) && at.elapsed() >= Duration::from_secs(5) => {
                                    format!("Checked {} s ago", at.elapsed().as_secs())
                                }
                                Some(at) if at.elapsed() >= Duration::from_secs(45) => format!("Checked {} min ago", (at.elapsed().as_secs() / 60).max(1)),
                                _ => "Checked just now".to_string(),
                            }
                        };
                        ui.label(RichText::new(checked).color(t.text_dim).size(12.0));
                    });
                });
                // Channel selector.
                let busy = h.job.is_some();
                egui::Frame::NONE.fill(t.field).stroke(Stroke::new(1.0, t.field_border)).corner_radius(t.radius).inner_margin(3).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let half = (ui.available_width() - 2.0) / 2.0;
                        for c in [Channel::Stable, Channel::Experimental] {
                            let on = h.state.selected == c;
                            let b = egui::Button::new(RichText::new(c.label()).color(if on { t.text } else { t.text_dim }).font(crate::theme::medium(13.0)))
                                .fill(if on { t.card } else { Color32::TRANSPARENT })
                                .stroke(if on { Stroke::new(1.0, t.accent) } else { Stroke::NONE })
                                .corner_radius(t.radius_sm)
                                .min_size(vec2(half, 28.0));
                            let r = ui.add_enabled(!busy, b);
                            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, !busy, on, c.label()));
                            if r.clicked() && !on {
                                h.state.selected = c;
                                h.save();
                                if h.pending[idx(c)].is_none() {
                                    h.next_check[idx(c)] = Instant::now();
                                }
                            }
                        }
                    });
                });
                // Notice.
                if let Some(n) = &mut h.notice {
                    let color = if n.kind == NoticeKind::Offline { t.warning } else { t.danger };
                    let inner = egui::Frame::NONE
                        .fill(t.field)
                        .corner_radius(t.radius)
                        .inner_margin(egui::Margin { left: 13, right: 10, top: 9, bottom: 9 })
                        .show(ui, |ui| {
                            ui.set_width(w - 23.0);
                            ui.label(RichText::new(&n.title).color(t.text).font(crate::theme::semibold(13.0)));
                            if !n.message.is_empty() {
                                ui.label(RichText::new(&n.message).color(t.text_dim).size(13.0));
                            }
                            if n.show_log
                                && let Some(log) = &n.log
                            {
                                egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                                    ui.label(RichText::new(log).font(crate::theme::mono(11.0)).color(t.text_dim));
                                });
                            }
                            ui.horizontal(|ui| match n.kind {
                                NoticeKind::BuildFailed => {
                                    if small(ui, t, "Try again") {
                                        act = Act::Retry;
                                    }
                                    if n.log.is_some() && small(ui, t, if n.show_log { "Hide log" } else { "Show log" }) {
                                        n.show_log = !n.show_log;
                                    }
                                    if small(ui, t, "Dismiss") {
                                        act = Act::Dismiss;
                                    }
                                }
                                NoticeKind::Offline => {
                                    if small(ui, t, "Try again") {
                                        act = Act::Retry;
                                    }
                                }
                                NoticeKind::Crashed => {
                                    if small(ui, t, "Dismiss") {
                                        act = Act::Dismiss;
                                    }
                                }
                            });
                        });
                    let r = inner.response.rect;
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, color);
                }
                // Body.
                if let Some(job) = &h.job {
                    ui.label(RichText::new(format!("Updating to {}", short(&job.target))).color(t.text).font(crate::theme::semibold(13.0)));
                    if !job.message.is_empty() {
                        ui.label(RichText::new(&job.message).color(t.text_dim).size(13.0));
                    }
                    progress_block(ui, t, &job.progress);
                    let can_cancel = job.progress.step != engine::RESTART;
                    let b = egui::Button::new(RichText::new("Cancel").color(t.text).font(crate::theme::medium(13.0)))
                        .fill(t.field)
                        .stroke(Stroke::new(1.0, t.field_border))
                        .corner_radius(t.radius)
                        .min_size(vec2(w, 34.0));
                    if ui.add_enabled(can_cancel, b).clicked() {
                        act = Act::Cancel;
                    }
                } else if let Some(p) = h.shown_pending().cloned() {
                    let switch = h.state.selected != h.installed_channel();
                    if !switch {
                        let title = if p.count == 1 { "1 new change".to_string() } else { format!("{} new changes", p.count) };
                        ui.label(RichText::new(title).color(t.text).font(crate::theme::semibold(13.0)));
                    }
                    change_list(ui, t, &p, &h.state.flagged, now);
                    if primary(ui, t, if switch { "Switch and restart" } else { "Update and restart" }, w, true) {
                        act = Act::Update;
                    }
                    if ghost(ui, t, "Not now", w) {
                        h.open = false;
                    }
                } else if h.state.selected != h.installed_channel() || h.pending[idx(h.state.selected)].is_none() && h.check.is_some() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(t.accent));
                        ui.label(RichText::new("Checking").color(t.text_dim));
                    });
                } else {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(1.5, t.accent));
                        crate::icons::paint(ui, r, "check", 15.0, t.accent);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new("You're up to date").color(t.text).font(crate::theme::semibold(13.0)));
                            if let Some(ch) = h.pending[idx(h.state.selected)].as_ref().and_then(|p| p.head_change.clone()) {
                                ui.label(RichText::new(&ch.message).color(t.text_dim).size(13.0));
                                ui.label(RichText::new(format!("{} · {}", short(&ch.commit), engine::ago(ch.time, now))).color(t.text_dim).size(12.0));
                            } else {
                                ui.label(RichText::new(short(&h.running)).color(t.text_dim).size(12.0));
                            }
                        });
                    });
                    if secondary(ui, t, "Check for updates", w) {
                        act = Act::Check;
                    }
                }
                // Installed updates, newest first: read-only, folded by default.
                if !h.state.history.is_empty() {
                    ui.separator();
                    let (row, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, h.history_open, "Update history"));
                    let tint = if resp.hovered() { t.text } else { t.text_dim };
                    ui.painter().text(row.left_center(), Align2::LEFT_CENTER, "Update history", crate::theme::medium(13.0), tint);
                    let chevron = Rect::from_center_size(pos2(row.right() - 8.0, row.center().y), Vec2::splat(16.0));
                    crate::icons::paint(ui, chevron, if h.history_open { "chevron-up" } else { "chevron-down" }, 14.0, tint);
                    if resp.clicked() {
                        h.history_open = !h.history_open;
                    }
                    if h.history_open {
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (i, e) in h.state.history.iter().enumerate() {
                                if i > 0 {
                                    ui.add_space(8.0);
                                }
                                ui.label(
                                    RichText::new(format!("{} · {} · {}", engine::ago(e.time, now), e.channel.label(), short(&e.commit)))
                                        .color(t.text_dim)
                                        .size(12.0),
                                );
                                for ch in e.changes.iter().take(5) {
                                    ui.label(RichText::new(&ch.message).color(t.text).size(13.0));
                                }
                                if e.changes.len() > 5 {
                                    ui.label(RichText::new(format!("and {} more", e.changes.len() - 5)).color(t.text_dim).size(12.0));
                                }
                            }
                        });
                    }
                }
                // Footer: Experimental only.
                if h.state.selected == Channel::Experimental {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Update automatically").color(t.text).font(crate::theme::medium(13.0)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut on = h.state.auto_update;
                            if toggle(ui, t, &mut on, "Update automatically") {
                                h.state.auto_update = on;
                                h.save();
                            }
                        });
                    });
                }
            });
    });
    match act {
        Act::None => {}
        Act::Update => h.press_update(ctx, unsaved),
        Act::Cancel => {
            if let Some(j) = &h.job {
                j.cancel.store(true, Ordering::Relaxed);
            }
        }
        Act::Check => {
            h.check_requested = true;
            let c = h.state.selected;
            h.pending[idx(c)] = None;
            h.start_check(c, ctx);
        }
        Act::Dismiss => h.notice = None,
        Act::Retry => {
            let kind = h.notice.as_ref().map(|n| n.kind.clone());
            h.notice = None;
            if kind == Some(NoticeKind::Offline) {
                h.check_requested = true;
                let c = h.state.selected;
                h.start_check(c, ctx);
            } else {
                h.press_update(ctx, unsaved);
            }
        }
    }
    // Escape or a click outside closes it.
    let popup = area.response.rect;
    let (esc, clicked_outside) = ctx.input(|i| {
        let outside = i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !popup.contains(p) && !btn.contains(p));
        (i.key_pressed(egui::Key::Escape), outside)
    });
    if esc || clicked_outside {
        h.open = false;
    }
}

fn toast_ui(h: &mut Hr, ctx: &egui::Context, t: &Tokens, unsaved: bool) {
    let Some(toast) = &h.toast else { return };
    let kind = toast.kind;
    let mut close = false;
    let mut view = false;
    let mut update = false;
    let mut stop = false;
    egui::Area::new(egui::Id::unique("hr-update-toast")).order(egui::Order::Foreground).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -42.0)).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.card_border))
            .corner_radius(t.radius_lg)
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: t.shadow })
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(292.0);
                ui.label(RichText::new(&toast.title).color(t.text).font(crate::theme::semibold(13.0)));
                if !toast.text.is_empty() {
                    ui.label(RichText::new(&toast.text).color(t.text_dim).size(13.0));
                }
                ui.horizontal(|ui| match kind {
                    ToastKind::NewChange => {
                        if small(ui, t, "View") {
                            view = true;
                        }
                        if small(ui, t, "Not now") {
                            close = true;
                        }
                    }
                    ToastKind::AutoCountdown => {
                        if small(ui, t, "Stop") {
                            stop = true;
                        }
                    }
                    ToastKind::Waiting => {
                        if small(ui, t, "Save and update") {
                            update = true;
                        }
                        if small(ui, t, "Not now") {
                            close = true;
                        }
                    }
                    ToastKind::Info => {}
                });
            });
    });
    if view {
        h.toast = None;
        h.open = true;
        h.dot = false;
    }
    if close {
        h.toast = None;
    }
    if stop {
        h.toast = None;
        h.countdown = None;
    }
    if update {
        h.toast = None;
        // "Save and update": the app's own close prompt saves the documents before the restart.
        let _ = unsaved;
        h.start_job(ctx);
    }
}

fn unsaved_dialog(h: &mut Hr, ctx: &egui::Context, t: &Tokens) {
    if !h.unsaved_dialog {
        return;
    }
    let mut go = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::unique("hr-unsaved")).show(ctx, |ui| {
        ui.set_width(360.0);
        ui.label(RichText::new("You have unsaved work").color(t.text).font(crate::theme::semibold(15.0)));
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if primary(ui, t, "Save and update", 140.0, true) {
                go = true;
            }
            if secondary(ui, t, "Cancel", 90.0) {
                cancel = true;
            }
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cancel = true;
    }
    if go {
        h.unsaved_dialog = false;
        h.start_job(ctx);
    }
    if cancel {
        h.unsaved_dialog = false;
    }
}

fn overlay(h: &Hr, ctx: &egui::Context, t: &Tokens) {
    let Some(o) = &h.overlay else { return };
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("hr-update-overlay")).order(egui::Order::Tooltip).fixed_pos(screen.min).show(ctx, |ui| {
        let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(rect, 0.0, t.chrome.gamma_multiply(0.96));
        let mut child = ui.new_child(
            egui::UiBuilder::new().max_rect(Rect::from_center_size(rect.center(), vec2(320.0, 120.0))).layout(egui::Layout::top_down(egui::Align::Center)),
        );
        if o.bad {
            let (r, _) = child.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
            child.painter().circle_stroke(r.center(), 14.0, Stroke::new(3.0, t.danger));
        } else {
            child.add(egui::Spinner::new().size(32.0).color(t.accent));
        }
        child.label(RichText::new(&o.title).color(t.text).font(crate::theme::semibold(15.0)));
        child.label(RichText::new(&o.detail).color(t.text_dim).size(13.0));
    });
}

/// The popover, toasts, the unsaved-work dialog and the restart overlay.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let unsaved = app.has_unsaved_work();
    let Some(h) = hr(app) else { return };
    let t = Tokens::get(ctx);
    if h.open {
        popover(h, ctx, &t, unsaved);
    }
    toast_ui(h, ctx, &t, unsaved);
    unsaved_dialog(h, ctx, &t);
    overlay(h, ctx, &t);
}

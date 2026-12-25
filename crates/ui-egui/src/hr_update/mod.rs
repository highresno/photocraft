//! fork(updater): Magnus's standard update system (see FORK.md, docs/fork/updater.md): the round
//! button at the right end of the title bar, its popover, two channels (Stable = `main`,
//! Experimental = `experimental`), local incremental builds, crash rollback through the
//! `photocraft-hr` launcher. This file holds the logic (`Hr`); `ui.rs` draws it.
//!
//! Active only when the app was started by the launcher (`PHOTOCRAFT_HR_HOME` is set); a plain
//! `cargo run` shows no button.

pub mod engine;
mod file_type;
mod history_ui;
mod ui;

pub(crate) use ui::{button, show};

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::PhotocraftApp;
use engine::{Channel, CheckResult, Event, JobMsg, Pending, Progress, State, short};

const EXPERIMENTAL_EVERY: Duration = Duration::from_secs(15);
const STABLE_EVERY: Duration = Duration::from_secs(6 * 3600);
const HEALTH_AFTER: Duration = Duration::from_secs(4);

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
    overlay: Option<Overlay>,
    countdown: Option<Instant>,
    close_at: Option<Instant>,
    /// fork(updater): a restart waiting on the save prompt (commit, whether the prompt has shown). The
    /// overlay waits until every document is answered, so it never covers the prompt.
    close_wait: Option<(String, bool, Instant)>,
    /// Heads a toast was already shown for.
    announced: Vec<String>,
    /// The Update history popover beside the Updates popover is open.
    history_open: bool,
    /// Updates in Update history unfolded past "and N more" (by commit), until the app closes.
    history_expanded: Vec<String>,
    /// The new-changes list is unfolded past "and N older".
    pending_expanded: bool,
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
        let mut state = State::load(&home).unwrap_or_else(|e| {
            // fork(updater): a damaged file costs the history, never the update button.
            log::warn!("Updates: {e}");
            State::default()
        });
        if state.installed.commit.is_empty()
            && let Some(sha) = photocraft_engine::build_info::git_sha()
        {
            state.installed.commit = sha.to_string();
        }
        let running = photocraft_engine::build_info::git_sha().map(str::to_string).unwrap_or_else(|| state.installed.commit.clone());
        // fork(smart-objects-io): saved files remember this build (UPSTREAM.md › Imagine files (.imagine) with build stamp).
        photocraft_doc::hr_builds::set_current(photocraft_doc::hr_builds::BuildStamp {
            commit: running.clone(),
            date: photocraft_engine::build_info::build_date().unwrap_or_default().to_string(),
            channel: state.installed.channel.label().to_string(),
        });
        // fork(updater): the shortcuts are named "Imagine" now; replace old ones once, off the UI thread.
        let shortcut_home = home.clone();
        if let Err(e) = std::thread::Builder::new().name("hr-shortcuts".into()).spawn(move || engine::rename_shortcuts(&shortcut_home)) {
            log::warn!("Updates: {e}");
        }
        // fork(updater): .pcraft files show the Imagine icon and open in Imagine; registered once.
        let file_type_home = home.clone();
        if let Err(e) = std::thread::Builder::new().name("hr-file-type".into()).spawn(move || file_type::register(&file_type_home)) {
            log::warn!("Updates: {e}");
        }
        // fork(animation): ffmpeg for video, downloaded once in the background (UPSTREAM.md › Animation mode).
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
            overlay: None,
            countdown: None,
            close_at: None,
            close_wait: None,
            announced: Vec::new(),
            history_open: false,
            history_expanded: Vec::new(),
            pending_expanded: false,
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

    /// fork(updater): follows the save prompt a restart opened. All answered: show the overlay while the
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
            // One marker per started build: keep the newest few, not every build since setup.
            engine::prune(&dir, "", 20);
            // A healthy build brings its launcher along (no setup.ps1 run for launcher fixes).
            let home = self.home.clone();
            if let Err(e) = std::thread::Builder::new().name("hr-launcher".into()).spawn(move || {
                if engine::refresh_launcher(&home) {
                    log::info!("Updates: the launcher was updated");
                }
            }) {
                log::warn!("Updates: {e}");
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
    let asking = app.discard.is_some(); // fork(updater): the save prompt is up
    if let Some(h) = hr(app) {
        h.tick(ctx, unsaved, asking);
    }
}

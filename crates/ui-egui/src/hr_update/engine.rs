//! fork(updater): the update engine (no UI): the state file shared with the launcher, git checks, and the
//! update job that fetches, builds, smoke-tests and stages a new build. See FORK.md.

use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

/// The GitHub repository failures are reported to (as issues, which the AI reads).
pub const REPO: &str = "highresno/photocraft";

/// An update channel and the branch it follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    #[default]
    Experimental,
}

impl Channel {
    pub fn branch(self) -> String {
        // Test hook: point a channel at another branch (end-to-end tests on a scratch branch).
        let (var, default) = match self {
            Self::Stable => ("PHOTOCRAFT_HR_STABLE_BRANCH", "main"),
            Self::Experimental => ("PHOTOCRAFT_HR_EXPERIMENTAL_BRANCH", "experimental"),
        };
        std::env::var(var).ok().filter(|b| !b.trim().is_empty()).unwrap_or_else(|| default.to_string())
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Experimental => "Experimental",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub channel: Channel,
    pub commit: String,
}

/// What the launcher did last, for the app to report once at its next start.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    Updated { commit: String, message: String },
    Crashed { commit: String, back_to: String },
}

/// One installed update, as the history lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Unix seconds.
    pub time: i64,
    pub channel: Channel,
    pub commit: String,
    /// The commits it brought, newest first (subjects only, at most 50).
    #[serde(default)]
    pub changes: Vec<HistoryChange>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryChange {
    pub commit: String,
    pub message: String,
}

/// How far back the popover's Update history reaches (seconds).
pub const HISTORY_SHOWN_FOR: i64 = 86_400;

/// How many of `history` (newest first) the popover shows: those from the last 24 hours, or the
/// newest one when none is that recent, so the section never opens empty.
pub fn recent_history(history: &[HistoryEntry], now: i64) -> usize {
    let n = history.iter().take_while(|e| now.saturating_sub(e.time) <= HISTORY_SHOWN_FOR).count();
    n.max(history.len().min(1))
}

/// How many updates the history keeps.
pub const HISTORY_MAX: usize = 50;

/// `state.json` in the update home, shared with `photocraft-hr` (the launcher and swap helper).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub installed: Installed,
    #[serde(default)]
    pub previous: Option<Installed>,
    #[serde(default)]
    pub selected: Channel,
    #[serde(default)]
    pub auto_update: bool,
    #[serde(default)]
    pub flagged: Vec<String>,
    #[serde(default)]
    pub event: Option<Event>,
    /// Every installed update, newest first, with its commit messages (the popover's history).
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    /// Fields the launcher writes that this build doesn't know.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

impl State {
    pub fn load(home: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(home.join("state.json")).map_err(|e| format!("could not read state.json: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("state.json is not valid: {e}"))
    }

    pub fn save(&self, home: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = home.join("state.json.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("could not write state: {e}"))?;
        std::fs::rename(&tmp, home.join("state.json")).map_err(|e| format!("could not write state: {e}"))
    }
}

/// One commit as the popover lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub commit: String,
    pub message: String,
    /// Unix seconds.
    pub time: i64,
}

/// What a check found for one channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    pub channel: Channel,
    pub head: String,
    /// Commits on the channel newer than the installed one, newest first (at most three).
    pub changes: Vec<Change>,
    /// All of them.
    pub count: usize,
    /// The head is not newer than the installed commit (a switch to an older Stable).
    pub older: bool,
    /// The head commit itself, for "You're up to date" and for a switch to an older head.
    pub head_change: Option<Change>,
}

/// A check's answer.
#[derive(Debug)]
pub enum CheckResult {
    Found(Pending),
    /// The remote head is the one already known.
    Unchanged,
    Offline,
    Failed(String),
}

/// A git command in the update checkout, without a console window on Windows.
pub fn git(src: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C").arg(src).stdin(Stdio::null());
    hide_window(&mut c);
    c
}

pub fn hide_window(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = c;
}

/// fork(animation): ffmpeg for opening and exporting video (UPSTREAM.md › Animation mode). Downloaded once
/// into `<home>/tools/ffmpeg/bin` (the engine looks there through `PHOTOCRAFT_HR_HOME`), a
/// release "essentials" build; ffmpeg is a separate program the app runs, never linked in.
/// Windows only; a failure is logged and retried at the next start.
pub fn ensure_ffmpeg(home: &Path) {
    if !cfg!(windows) {
        return;
    }
    let tools = home.join("tools");
    let bin = tools.join("ffmpeg").join("bin");
    if bin.join("ffmpeg.exe").is_file() {
        return;
    }
    let zip = tools.join("ffmpeg-download.zip");
    let unpack = tools.join("ffmpeg-unpack");
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    // Download, unpack, then move the build's bin folder into place; only a complete copy lands.
    let script = format!(
        "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
         New-Item -ItemType Directory -Force -Path '{tools}' | Out-Null; \
         Invoke-WebRequest -UseBasicParsing -Uri 'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip' -OutFile '{zip}'; \
         if (Test-Path '{unpack}') {{ Remove-Item -Recurse -Force '{unpack}' }}; \
         Expand-Archive -Path '{zip}' -DestinationPath '{unpack}' -Force; \
         $b = Get-ChildItem -Path '{unpack}' -Recurse -Filter ffmpeg.exe | Select-Object -First 1; \
         New-Item -ItemType Directory -Force -Path '{dest}' | Out-Null; \
         Copy-Item -Path (Join-Path $b.DirectoryName '*') -Destination '{bin}' -Recurse -Force; \
         Remove-Item -Recurse -Force '{unpack}'; Remove-Item -Force '{zip}'",
        tools = q(&tools),
        zip = q(&zip),
        unpack = q(&unpack),
        dest = q(&bin),
        bin = q(&bin),
    );
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]).stdin(Stdio::null());
    hide_window(&mut c);
    match c.output() {
        Ok(o) if o.status.success() => log::info!("Updates: ffmpeg installed in {}", bin.display()),
        Ok(o) => log::warn!("Updates: ffmpeg download failed: {}", String::from_utf8_lossy(&o.stderr).trim()),
        Err(e) => log::warn!("Updates: ffmpeg download failed: {e}"),
    }
}

/// The Start menu and desktop shortcut name ("Imagine"), set by `scripts/fork/setup.ps1`.
pub const SHORTCUT: &str = "Imagine";

/// Shortcut names used before the rename to "Imagine" ("Photo" until 2026-12-06), replaced
/// once by [`rename_shortcuts`].
const OLD_SHORTCUTS: [&str; 2] = ["PhotoCraft (Magnus)", "Photo"];

/// Replace the old Start menu and desktop shortcuts with one named [`SHORTCUT`] (same target,
/// icon and folder), once: a marker file in the update home records that it ran. Pinned
/// taskbar shortcuts are left alone, since renaming one breaks the pin. Windows only; errors
/// are logged and retried at the next start.
pub fn rename_shortcuts(home: &Path) {
    // A new marker name per rename, so a PC that already ran the "Photo" rename runs it again.
    let marker = home.join("shortcut-renamed-imagine");
    if !cfg!(windows) || marker.exists() {
        return;
    }
    let olds = OLD_SHORTCUTS.iter().map(|n| format!("'{n}.lnk'")).collect::<Vec<_>>().join(",");
    let script = format!(
        "$ErrorActionPreference='Stop'; $sh = New-Object -ComObject WScript.Shell; \
         foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) {{ \
           foreach ($old in @({olds})) {{ $p = Join-Path $dir $old; if (Test-Path -LiteralPath $p) {{ \
             $o = $sh.CreateShortcut($p); $n = $sh.CreateShortcut((Join-Path $dir '{SHORTCUT}.lnk')); \
             $n.TargetPath = $o.TargetPath; $n.WorkingDirectory = $o.WorkingDirectory; $n.IconLocation = $o.IconLocation; \
             $n.Description = '{SHORTCUT}, with its own update channels'; $n.Save(); Remove-Item -LiteralPath $p }} }} }}"
    );
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script]).stdin(Stdio::null());
    hide_window(&mut c);
    match run(&mut c) {
        Ok(_) => {
            if let Err(e) = std::fs::write(&marker, b"") {
                log::warn!("Updates: shortcut marker: {e}");
            }
        }
        Err(e) => log::warn!("Updates: renaming shortcuts: {e}"),
    }
}

fn run(c: &mut Command) -> Result<String, String> {
    let out = c.output().map_err(|e| format!("could not run {}: {e}", c.get_program().to_string_lossy()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn looks_offline(error: &str) -> bool {
    let e = error.to_ascii_lowercase();
    ["could not resolve host", "unable to access", "failed to connect", "timed out", "network", "connection"].iter().any(|w| e.contains(w))
}

/// A commit subject as Magnus reads it: without CI tags (`[skip ci]`) and without a code-area
/// prefix (`hr_update: `, `publish.ps1: `), first letter capitalised.
pub fn readable(subject: &str) -> String {
    let mut s = subject.trim().to_string();
    // Trailing bracket tags.
    while s.ends_with(']') {
        let Some(open) = s.rfind('[') else { break };
        s.truncate(open);
        s = s.trim_end().to_string();
    }
    // A leading area prefix: one lowercase token with code characters, then ": ".
    if let Some((prefix, rest)) = s.split_once(": ") {
        let code_like = !prefix.contains(' ')
            && prefix.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && prefix.chars().any(|c| matches!(c, '_' | '/' | '.' | '-' | ':'))
            || prefix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
        if code_like && !rest.trim().is_empty() {
            s = rest.trim().to_string();
        }
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => s,
    }
}

/// Parses `git log --format=%H%x1f%s%x1f%ct` output.
pub fn parse_log(text: &str) -> Vec<Change> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\u{1f}');
            let commit = parts.next()?.trim().to_string();
            let message = readable(parts.next()?);
            let time = parts.next()?.trim().parse().ok()?;
            (!commit.is_empty()).then_some(Change { commit, message, time })
        })
        .collect()
}

/// The remote head of `channel` (cheap: `git ls-remote`, no API quota).
fn remote_head(src: &Path, channel: Channel) -> Result<String, String> {
    let branch = channel.branch();
    let out = run(git(src).args(["ls-remote", "origin"]).arg(format!("refs/heads/{branch}")))?;
    out.split_whitespace().next().map(str::to_string).ok_or_else(|| format!("the branch {branch} was not found"))
}

/// Asks the remote for `channel`'s head and, when it differs from what is known, fetches it and
/// works out what is new compared with `installed` (blocking; runs on a worker thread).
pub fn check(src: &Path, channel: Channel, installed: &str, known_head: Option<&str>) -> CheckResult {
    let head = match remote_head(src, channel) {
        Ok(h) => h,
        Err(e) if looks_offline(&e) => return CheckResult::Offline,
        Err(e) => return CheckResult::Failed(e),
    };
    if known_head == Some(head.as_str()) {
        return CheckResult::Unchanged;
    }
    let branch = channel.branch();
    if let Err(e) = run(git(src).args(["fetch", "--quiet", "origin"]).arg(&branch)) {
        return if looks_offline(&e) { CheckResult::Offline } else { CheckResult::Failed(e) };
    }
    let fmt = "--format=%H%x1f%s%x1f%ct";
    let range = format!("{installed}..{head}");
    let count = run(git(src).args(["rev-list", "--count", "--no-merges"]).arg(&range)).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    let changes = run(git(src).args(["log", "--no-merges", "-n", "3", fmt]).arg(&range)).map(|t| parse_log(&t)).unwrap_or_default();
    let head_change = run(git(src).args(["log", "--no-merges", "-n", "1", fmt]).arg(&head)).ok().and_then(|t| parse_log(&t).into_iter().next());
    let older = count == 0 && head != installed;
    CheckResult::Found(Pending { channel, head, changes, count, older, head_change })
}

/// The commits between `from` and `to` in the update checkout, newest first (just `to` when
/// `from` is unknown or not an ancestor).
pub fn changes_between(src: &Path, from: &str, to: &str) -> Vec<HistoryChange> {
    let fmt = "--format=%H%x1f%s%x1f%ct";
    let listed = if from.is_empty() { Err(String::new()) } else { run(git(src).args(["log", "--no-merges", "-n", "50", fmt]).arg(format!("{from}..{to}"))) };
    let mut changes = listed.map(|t| parse_log(&t)).unwrap_or_default();
    if changes.is_empty() {
        changes = run(git(src).args(["log", "--no-merges", "-n", "1", fmt]).arg(to)).map(|t| parse_log(&t)).unwrap_or_default();
    }
    changes.into_iter().map(|c| HistoryChange { commit: c.commit, message: c.message }).collect()
}

/// A step of the update job.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub step: &'static str,
    pub index: usize,
    pub of: usize,
    pub percent: f32,
    pub detail: String,
}

#[derive(Debug)]
pub enum JobMsg {
    Progress(Progress),
    /// Staged in `app/staged`; the swap helper takes it from here.
    Ready {
        commit: String,
        message: String,
    },
    Cancelled,
    Offline,
    BuildFailed {
        log: String,
        log_path: PathBuf,
    },
    Failed(String),
}

pub const STEPS: usize = 4;
pub const FETCH: &str = "Fetching changes";
pub const BUILD: &str = "Building what changed";
pub const TEST: &str = "Running quick tests";
pub const RESTART: &str = "Restarting";

pub fn exe_name(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

/// Fetches `channel`'s head into the update checkout, builds it with the incremental `hr` profile,
/// runs the built app's `--version`, and stages the build. Sends progress on `tx`.
pub fn run_job(home: &Path, channel: Channel, build_total: usize, cancel: &Arc<AtomicBool>, tx: &Sender<JobMsg>) {
    let msg = match job(home, channel, build_total, cancel, tx) {
        Ok(m) | Err(m) => m,
    };
    let _ = tx.send(msg);
}

fn job(home: &Path, channel: Channel, build_total: usize, cancel: &Arc<AtomicBool>, tx: &Sender<JobMsg>) -> Result<JobMsg, JobMsg> {
    let src = home.join("src");
    let send = |step, index, percent: f32, detail: String| {
        let _ = tx.send(JobMsg::Progress(Progress { step, index, of: STEPS, percent, detail }));
    };
    let stop = || cancel.load(Ordering::Relaxed);

    send(FETCH, 1, 2.0, String::new());
    let branch = channel.branch();
    run(git(&src).args(["fetch", "--quiet", "origin"]).arg(&branch)).map_err(|e| if looks_offline(&e) { JobMsg::Offline } else { JobMsg::Failed(e) })?;
    let commit = run(git(&src).args(["rev-parse"]).arg(format!("origin/{branch}"))).map_err(JobMsg::Failed)?;
    run(git(&src).args(["checkout", "--quiet", "--force"]).arg(&commit)).map_err(JobMsg::Failed)?;
    let message = run(git(&src).args(["log", "--no-merges", "-n", "1", "--format=%s"]).arg(&commit)).map(|m| readable(&m)).unwrap_or_default();
    // fork(smart-objects-io): the commit time is the build's date, stamped in saved files (UPSTREAM.md › Imagine files (.imagine) with build stamp).
    let built = run(git(&src).args(["log", "-n", "1", "--format=%ct"]).arg(&commit)).ok().and_then(|t| commit_time(&t)).unwrap_or_default();
    if stop() {
        return Err(JobMsg::Cancelled);
    }

    send(BUILD, 2, 8.0, String::new());
    let logs = home.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    prune(&logs, "build-", KEEP_BUILD_LOGS);
    let log_path = logs.join(format!("build-{}.log", short(&commit)));
    let target = home.join("target");
    let mut cmd = Command::new("cargo");
    cmd.current_dir(&src)
        // The launcher too, so a launcher change arrives with the button (`refresh_launcher`).
        .args(["build", "--profile", "hr", "-p", "photocraft", "-p", "photocraft-hr", "--message-format=json-render-diagnostics"])
        .env("CARGO_TARGET_DIR", &target)
        .env("PHOTOCRAFT_BUILD_SHA", &commit)
        .env("PHOTOCRAFT_BUILD_DATE", &built)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| JobMsg::Failed(format!("could not start cargo: {e}")))?;
    let stderr = child.stderr.take();
    let err_path = log_path.clone();
    // The compiler's own output goes to the log, in full.
    let err_thread = std::thread::spawn(move || {
        let mut file = std::fs::File::create(&err_path).ok();
        let mut tail = Vec::<String>::new();
        if let Some(stderr) = stderr {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(f) = file.as_mut() {
                    let _ = writeln!(f, "{line}");
                }
                tail.push(line);
                if tail.len() > 400 {
                    tail.remove(0);
                }
            }
        }
        tail
    });
    let total = build_total.max(1);
    let mut done = 0usize;
    let mut rebuilt = 0usize;
    let mut rendered = Vec::<String>::new();
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if stop() {
                let _ = child.kill();
                break;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            match v["reason"].as_str() {
                Some("compiler-artifact") => {
                    done += 1;
                    // Cargo lists every part, also the ones it reuses from the cache ("fresh"):
                    // the detail names only what is really compiled.
                    if !v["fresh"].as_bool().unwrap_or(false) {
                        rebuilt += 1;
                    }
                    let pct = 8.0 + 80.0 * (done as f32 / total.max(done) as f32);
                    let detail = if rebuilt == 0 {
                        "Checking what changed".to_string()
                    } else {
                        format!("{rebuilt} changed {}", if rebuilt == 1 { "part" } else { "parts" })
                    };
                    send(BUILD, 2, pct, detail);
                }
                Some("compiler-message") => {
                    if let Some(r) = v["message"]["rendered"].as_str() {
                        rendered.push(r.to_string());
                    }
                }
                _ => {}
            }
        }
    }
    let status = child.wait().map_err(|e| JobMsg::Failed(e.to_string()))?;
    let tail = err_thread.join().unwrap_or_default();
    if stop() {
        return Err(JobMsg::Cancelled);
    }
    if !status.success() {
        let mut log = rendered.join("\n");
        log.push('\n');
        log.push_str(&tail.join("\n"));
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path) {
            let _ = writeln!(f, "\n---- compiler messages ----\n{}", rendered.join("\n"));
        }
        return Err(JobMsg::BuildFailed { log, log_path });
    }
    let total_file = home.join("build_total");
    let _ = std::fs::write(total_file, done.to_string());

    send(TEST, 3, 92.0, String::new());
    let built = target.join("hr").join(exe_name("photocraft"));
    let mut smoke = Command::new(&built);
    smoke.arg("--version").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    hide_window(&mut smoke);
    let ok = smoke.status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err(JobMsg::BuildFailed { log: format!("The new build did not start: {} --version failed.", built.display()), log_path });
    }
    if stop() {
        return Err(JobMsg::Cancelled);
    }

    let staged = home.join("app").join("staged");
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged).map_err(|e| JobMsg::Failed(e.to_string()))?;
    std::fs::copy(&built, staged.join(exe_name("photocraft"))).map_err(|e| JobMsg::Failed(format!("could not stage the build: {e}")))?;
    // The launcher travels with the build; the new app puts it in place (`refresh_launcher`).
    let launcher = target.join("hr").join(exe_name("photocraft-hr"));
    if launcher.exists()
        && let Err(e) = std::fs::copy(&launcher, staged.join(exe_name("photocraft-hr")))
    {
        log::warn!("Updates: could not stage the launcher: {e}");
    }
    let stage = serde_json::json!({ "channel": channel, "commit": commit, "message": message });
    std::fs::write(staged.join("stage.json"), stage.to_string()).map_err(|e| JobMsg::Failed(e.to_string()))?;
    send(TEST, 3, 98.0, String::new());
    Ok(JobMsg::Ready { commit, message })
}

/// Puts the launcher that came with the installed build (`app/current/photocraft-hr`) in the update
/// home when it differs from the one there, so launcher fixes arrive through the update button
/// instead of a new `setup.ps1` run. Windows lets a running program be renamed but not
/// overwritten: the old one moves to `photocraft-hr.old` (deleted at a later start), the new one
/// is copied in, and a failed copy puts the old one back. Best effort; returns whether it changed.
pub fn refresh_launcher(home: &Path) -> bool {
    let name = exe_name("photocraft-hr");
    let live = home.join(&name);
    let old = home.join(format!("{name}.old"));
    let _ = std::fs::remove_file(&old);
    let Ok(new) = std::fs::read(home.join("app").join("current").join(&name)) else { return false };
    if new.is_empty() || std::fs::read(&live).is_ok_and(|cur| cur == new) {
        return false;
    }
    if live.exists()
        && let Err(e) = std::fs::rename(&live, &old)
    {
        log::warn!("Updates: could not move the old launcher aside: {e}");
        return false;
    }
    let tmp = home.join(format!("{name}.new"));
    match std::fs::write(&tmp, &new).and_then(|()| std::fs::rename(&tmp, &live)) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Updates: could not install the new launcher: {e}");
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::rename(&old, &live);
            false
        }
    }
}

/// How many build logs `logs/` keeps (one is written per update).
const KEEP_BUILD_LOGS: usize = 20;

/// Deletes all but the `keep` newest files in `dir` whose names start with `prefix`. Best effort.
pub fn prune(dir: &Path, prefix: &str, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix) && e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}

/// Files a GitHub issue in [`REPO`] (the AI reads them) with `body`; best effort, on its own thread.
pub fn report(title: String, body: String) {
    let _ = std::thread::Builder::new().name("report".into()).spawn(move || {
        let path = std::env::temp_dir().join(format!("photocraft-report-{}.md", std::process::id()));
        // GitHub caps an issue body at 65536 characters: keep the end, where the error is.
        let body: String = if body.chars().count() > 60_000 { body.chars().rev().take(60_000).collect::<Vec<_>>().into_iter().rev().collect() } else { body };
        // Once per failure: each start rebuilds a broken head again, so skip a title already open.
        let mut list = Command::new("gh");
        list.args(["issue", "list", "--repo", REPO, "--state", "open", "--limit", "100", "--json", "title", "--jq", ".[].title"]).stdin(Stdio::null());
        hide_window(&mut list);
        if let Ok(out) = list.output()
            && String::from_utf8_lossy(&out.stdout).lines().any(|t| t.trim() == title)
        {
            return;
        }
        if std::fs::write(&path, body).is_err() {
            return;
        }
        let mut c = Command::new("gh");
        c.args(["issue", "create", "--repo", REPO, "--title"])
            .arg(&title)
            .arg("--body-file")
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_window(&mut c);
        if c.status().map(|s| !s.success()).unwrap_or(true) {
            log::warn!("Could not report to GitHub: {title}");
        }
        let _ = std::fs::remove_file(&path);
    });
}

/// The swap helper beside the update home's state file.
pub fn helper(home: &Path) -> PathBuf {
    home.join(exe_name("photocraft-hr"))
}

/// The first seven characters of a commit.
/// `git log --format=%ct` (Unix seconds) as `YYYY-MM-DD HH:MM` UTC, the form a build stamp keeps.
fn commit_time(unix: &str) -> Option<String> {
    let secs = unix.trim().parse::<i64>().ok()?;
    chrono::DateTime::from_timestamp(secs, 0).map(|t| t.format("%Y-%m-%d %H:%M").to_string())
}

pub fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

/// "just now", "26 min ago", "3 h ago", "2 d ago".
pub fn ago(time: i64, now: i64) -> String {
    let d = (now - time).max(0);
    if d < 45 {
        "just now".into()
    } else if d < 3600 {
        format!("{} min ago", (d / 60).max(1))
    } else if d < 86_400 {
        format!("{} h ago", d / 3600)
    } else {
        format!("{} d ago", d / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_shows_the_last_day_or_else_the_newest_update() {
        let at = |time| HistoryEntry { time, ..Default::default() };
        let now = 10 * HISTORY_SHOWN_FOR;
        let mixed = [at(now - 60), at(now - HISTORY_SHOWN_FOR + 1), at(now - 2 * HISTORY_SHOWN_FOR)];
        assert_eq!(recent_history(&mixed, now), 2);
        assert_eq!(recent_history(&mixed[2..], now), 1);
        assert_eq!(recent_history(&[], now), 0);
    }

    #[test]
    fn log_lines_parse_and_junk_is_skipped() {
        let text = "abc1234def\u{1f}Fix crop\u{1f}1700000000\nnot a line\n\u{1f}x\u{1f}1\n";
        let changes = parse_log(text);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].message, "Fix crop");
    }

    #[test]
    fn subjects_lose_ci_tags_and_code_prefixes() {
        assert_eq!(readable("hr_update: a failed build shows a toast [skip ci]"), "A failed build shows a toast");
        assert_eq!(readable("Brush: Ctrl+right-drag sets hardness [skip ci]"), "Brush: Ctrl+right-drag sets hardness");
        assert_eq!(readable("fix: crop handles"), "Crop handles");
        assert_eq!(readable("Use our own app icon"), "Use our own app icon");
    }

    #[test]
    fn relative_times_grow_with_age() {
        assert_eq!(ago(100, 110), "just now");
        assert_eq!(ago(0, 26 * 60), "26 min ago");
        assert_eq!(ago(0, 3 * 3600), "3 h ago");
        assert_eq!(ago(0, 2 * 86_400), "2 d ago");
    }

    #[test]
    fn prune_keeps_only_the_newest_matching_files() {
        let dir = std::env::temp_dir().join(format!("hr-prune-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5 {
            std::fs::write(dir.join(format!("build-{i}.log")), b"").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        std::fs::write(dir.join("hr.log"), b"").unwrap();
        prune(&dir, "build-", 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["build-3.log", "build-4.log", "hr.log"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_keeps_fields_it_does_not_know() {
        let json = r#"{"installed":{"channel":"stable","commit":"abc"},"selected":"experimental","future":42}"#;
        let state: State = serde_json::from_str(json).unwrap();
        assert_eq!(state.installed.channel, Channel::Stable);
        let back = serde_json::to_string(&state).unwrap();
        assert!(back.contains("\"future\":42"));
    }

    #[test]
    fn refresh_launcher_installs_a_changed_launcher_once() {
        let home = std::env::temp_dir().join(format!("hr-launcher-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let current = home.join("app").join("current");
        std::fs::create_dir_all(&current).unwrap();
        let name = exe_name("photocraft-hr");
        std::fs::write(home.join(&name), b"old").unwrap();
        std::fs::write(current.join(&name), b"new").unwrap();
        assert!(refresh_launcher(&home));
        assert_eq!(std::fs::read(home.join(&name)).unwrap(), b"new");
        // Same launcher: nothing to do, and the set-aside copy is cleaned up.
        assert!(!refresh_launcher(&home));
        assert!(!home.join(format!("{name}.old")).exists());
        let _ = std::fs::remove_dir_all(&home);
    }
}

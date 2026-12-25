//! fork(updater): the launcher and update swap helper for Magnus's PhotoCraft (see FORK.md).
//!
//! It lives in the update home (`%LOCALAPPDATA%\PhotoCraftHR`) beside `state.json`:
//!
//! - `photocraft-hr [files…]` starts the installed build (`app/current`) with the channel's data
//!   folder. The Start menu shortcut points here.
//! - `photocraft-hr --swap` is started by the app after it staged a new build (`app/staged`). It
//!   waits for the app to exit, swaps the builds (keeping one previous), starts the new one and
//!   waits for its health marker. Without one in time it restores the previous build, flags the
//!   commit and starts the previous build again.
#![windows_subsystem = "windows"]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const WAIT_FOR_EXIT: Duration = Duration::from_secs(15 * 60);
const WAIT_FOR_HEALTH: Duration = Duration::from_secs(30);

fn main() {
    let Some(home) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) else { return };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = if args.first().map(String::as_str) == Some("--swap") { swap(&home) } else { launch(&home, &args).map(|_| ()) };
    if let Err(e) = result {
        log(&home, &format!("error: {e}"));
        std::process::exit(1);
    }
}

fn log(home: &Path, line: &str) {
    let dir = home.join("logs");
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("hr.log")) {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{secs}] {line}");
    }
}

fn exe(stem: &str) -> String {
    format!("{stem}{}", std::env::consts::EXE_SUFFIX)
}

/// `state.json`. A missing or damaged file never keeps the app from starting: it is written again
/// from what is installed (the damaged one stays beside it as `state.damaged.json`).
fn read_state(home: &Path) -> Value {
    let path = home.join("state.json");
    let read = fs::read(&path).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| e.to_string()));
    let why = match read {
        Ok(state) if state["installed"]["channel"].is_string() => return state,
        Ok(_) => "it does not name the installed build".to_string(),
        Err(e) => e,
    };
    log(home, &format!("state.json: {why}; writing a new one"));
    let _ = fs::rename(&path, home.join("state.damaged.json"));
    let state = json!({ "installed": installed_build(home), "selected": installed_build(home)["channel"] });
    if let Err(e) = write_state(home, &state) {
        log(home, &e);
    }
    state
}

/// The channel and commit of `app/current`, from the note the update left in it. Without one
/// (the first setup): Experimental when it has its own settings, else Stable.
fn installed_build(home: &Path) -> Value {
    let stage: Option<Value> = fs::read(home.join("app").join("current").join("stage.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let text = |k: &str| stage.as_ref().and_then(|s| s[k].as_str()).map(str::to_string);
    let guess = if home.join("data").join("experimental").exists() { "experimental" } else { "stable" };
    json!({ "channel": text("channel").unwrap_or_else(|| guess.into()), "commit": text("commit").unwrap_or_default() })
}

fn write_state(home: &Path, state: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let tmp = home.join("state.json.tmp");
    fs::write(&tmp, text).map_err(|e| format!("state.json: {e}"))?;
    fs::rename(&tmp, home.join("state.json")).map_err(|e| format!("state.json: {e}"))
}

/// The settings folder the original app uses (Stable keeps it).
fn stable_data() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Photocraft"))
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if lower == "logs" || lower.starts_with("instance.") || lower.ends_with(".lock") {
            continue;
        }
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            copy_dir(&path, &to.join(&name))?;
        } else {
            fs::copy(&path, to.join(&name))?;
        }
    }
    Ok(())
}

/// Starts `app/current` for `channel`.
fn start(home: &Path, channel: &str, args: &[String], new_instance: bool) -> Result<Child, String> {
    let app = home.join("app").join("current").join(exe("photocraft"));
    let mut c = Command::new(&app);
    c.args(args).env("PHOTOCRAFT_HR_HOME", home).stdin(Stdio::null());
    if new_instance {
        c.arg("--new-instance");
    }
    if channel == "experimental" {
        // Experimental never writes to Stable's settings: its own copy, made at its first start.
        let data = home.join("data").join("experimental");
        if !data.exists()
            && let Some(stable) = stable_data().filter(|p| p.exists())
            && let Err(e) = copy_dir(&stable, &data)
        {
            log(home, &format!("could not copy Stable's settings: {e}"));
        }
        let _ = fs::create_dir_all(&data);
        c.env("PHOTOCRAFT_CONFIG_DIR", &data);
    } else {
        c.env_remove("PHOTOCRAFT_CONFIG_DIR");
    }
    c.spawn().map_err(|e| format!("could not start {}: {e}", app.display()))
}

fn launch(home: &Path, args: &[String]) -> Result<Child, String> {
    heal(home);
    let state = read_state(home);
    let channel = state["installed"]["channel"].as_str().unwrap_or("stable").to_string();
    start(home, &channel, args, false)
}

/// Retries a file operation for a few seconds: Windows keeps an exited program's files locked
/// for a moment.
fn retry(mut op: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut last = Ok(());
    for _ in 0..40 {
        last = op();
        if last.is_ok() {
            return last;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    last
}

fn remove_dir(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    retry(|| fs::remove_dir_all(path))
}

/// Puts a build back in `app/current` when it is missing, so the shortcut always starts
/// something: the previous build first, then one that was set aside as crashed.
fn heal(home: &Path) {
    let apps = home.join("app");
    let current = apps.join("current");
    if current.join(exe("photocraft")).exists() {
        return;
    }
    for spare in ["previous", "failed", "staged"] {
        let from = apps.join(spare);
        if !from.join(exe("photocraft")).exists() {
            continue;
        }
        let _ = remove_dir(&current);
        if retry(|| fs::rename(&from, &current)).is_ok() {
            log(home, &format!("no installed build: put app/{spare} back as the current build"));
            return;
        }
    }
}

fn swap(home: &Path) -> Result<(), String> {
    // One swap at a time. Two helpers racing each other once moved both builds away and left
    // no app at all; a second helper leaves the work to the first, which installs whatever is
    // staged when the app has closed.
    let swap_lock = File::create(home.join("swap.lock")).map_err(|e| e.to_string())?;
    if swap_lock.try_lock().is_err() {
        log(home, "another update is already being installed");
        return Ok(());
    }
    let result = swap_locked(home);
    heal(home);
    if result.is_err() && !running(home) {
        // The app closed for this update: open the installed build again, whatever went wrong.
        launch(home, &[])?;
    }
    drop(swap_lock);
    result
}

/// Whether the app is open (it holds this lock until it exits).
fn running(home: &Path) -> bool {
    File::create(home.join("running.lock")).is_ok_and(|f| f.try_lock().is_err())
}

fn swap_locked(home: &Path) -> Result<(), String> {
    let apps = home.join("app");
    let (current, previous, staged) = (apps.join("current"), apps.join("previous"), apps.join("staged"));
    log(home, "swap: waiting for the app to close");

    // The running app holds this lock until it exits.
    let lock = File::create(home.join("running.lock")).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + WAIT_FOR_EXIT;
    loop {
        if lock.try_lock().is_ok() {
            break;
        }
        if Instant::now() > deadline {
            log(home, "the app did not close; the staged build waits for the next update");
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = lock.unlock();
    drop(lock);

    // Read what is staged only now: the app may have staged a newer build while we waited.
    let stage: Value =
        serde_json::from_slice(&fs::read(staged.join("stage.json")).map_err(|e| format!("stage.json: {e}"))?).map_err(|e| format!("stage.json: {e}"))?;
    let commit = stage["commit"].as_str().unwrap_or_default().to_string();
    let channel = stage["channel"].as_str().unwrap_or("experimental").to_string();
    let message = stage["message"].as_str().unwrap_or_default().to_string();
    if !staged.join(exe("photocraft")).exists() {
        return Err(format!("the staged build of {commit} is missing; keeping the current one"));
    }
    log(home, &format!("swap to {channel} {commit}"));

    // Before anything moves: a damaged one is written again from the build in `app/current`.
    let state = read_state(home);

    // Swap: one previous build is kept for the rollback.
    remove_dir(&previous).map_err(|e| format!("could not remove the old previous build: {e}"))?;
    retry(|| fs::rename(&current, &previous)).map_err(|e| format!("could not move the current build aside: {e}"))?;
    if let Err(e) = retry(|| fs::rename(&staged, &current)) {
        let _ = retry(|| fs::rename(&previous, &current));
        return Err(format!("could not install the new build: {e}"));
    }
    let mut state = state;
    let before = state["installed"].clone();
    state["previous"] = before.clone();
    state["installed"] = json!({ "channel": channel, "commit": commit });
    write_state(home, &state)?;

    let health = home.join("health").join(&commit);
    let _ = fs::remove_file(&health);
    let mut child = start(home, &channel, &[], true)?;
    let deadline = Instant::now() + WAIT_FOR_HEALTH;
    let healthy = loop {
        if health.exists() {
            break true;
        }
        if matches!(child.try_wait(), Ok(Some(_))) || Instant::now() > deadline {
            break false;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if healthy {
        state["event"] = json!({ "kind": "updated", "commit": commit, "message": message });
        write_state(home, &state)?;
        log(home, &format!("updated to {commit}"));
        return Ok(());
    }

    // Crashed on launch: back to the previous build.
    log(home, &format!("{commit} crashed on launch; rolling back"));
    let _ = child.kill();
    let _ = child.wait();
    if !previous.join(exe("photocraft")).exists() {
        // Nothing to go back to: keep the new build rather than leave no app.
        return Err(format!("{commit} did not report healthy, but there is no previous build; keeping it"));
    }
    let failed = apps.join("failed");
    remove_dir(&failed).map_err(|e| e.to_string())?;
    retry(|| fs::rename(&current, &failed)).map_err(|e| format!("could not move the crashed build aside: {e}"))?;
    if let Err(e) = retry(|| fs::rename(&previous, &current)) {
        let _ = retry(|| fs::rename(&failed, &current));
        return Err(format!("could not restore the previous build: {e}"));
    }
    let back_to = before["commit"].as_str().unwrap_or_default().to_string();
    let back_channel = before["channel"].as_str().unwrap_or("stable").to_string();
    state["installed"] = before;
    state["previous"] = Value::Null;
    if let Some(list) = state["flagged"].as_array_mut() {
        list.push(json!(commit));
    } else {
        state["flagged"] = json!([commit]);
    }
    state["event"] = json!({ "kind": "crashed", "commit": commit, "back_to": back_to });
    write_state(home, &state)?;
    start(home, &back_channel, &[], true)?;
    let _ = remove_dir(&failed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("photocraft-hr-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("app").join("current")).unwrap();
        home
    }

    #[test]
    fn a_damaged_state_is_written_again_from_the_installed_build() {
        for damaged in ["", "{\"installed\": {\"chan", "[]", "{}"] {
            let home = home("state");
            fs::write(home.join("state.json"), damaged).unwrap();
            fs::write(home.join("app/current/stage.json"), r#"{"channel":"experimental","commit":"abc"}"#).unwrap();
            assert_eq!(read_state(&home)["installed"], json!({"channel": "experimental", "commit": "abc"}), "{damaged:?}");
            let saved: Value = serde_json::from_slice(&fs::read(home.join("state.json")).unwrap()).unwrap();
            assert_eq!(saved["installed"]["commit"], "abc");
            let _ = fs::remove_dir_all(&home);
        }
    }

    /// The update closed the app; whatever stops the swap, the installed build opens again.
    #[cfg(unix)]
    #[test]
    fn a_failed_swap_starts_the_installed_build() {
        use std::os::unix::fs::PermissionsExt as _;
        let home = home("swap");
        let app = home.join("app/current/photocraft");
        fs::write(&app, "#!/bin/sh\ntouch \"$PHOTOCRAFT_HR_HOME/started\"\n").unwrap();
        fs::set_permissions(&app, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(swap(&home).is_err(), "nothing is staged");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !home.join("started").exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(home.join("started").exists());
        let _ = fs::remove_dir_all(&home);
    }
}

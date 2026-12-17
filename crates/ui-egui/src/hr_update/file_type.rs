//! fork(updater): registers `.imagine` (and the older `.pcraft`) as an Imagine document for the current Windows user, so
//! Explorer shows the Imagine icon on the files and opens them in Imagine (UPSTREAM.md ›
//! Imagine icon on .pcraft files).
//!
//! Writes only under `HKCU\Software\Classes` (no admin rights): the `Imagine.Document` file
//! type (name, icon, open command), `.imagine` and `.pcraft` pointing at it, and the `Applications\photocraft-hr.exe`
//! entry that Windows uses when the user picked the launcher through "Open with" (that choice
//! wins over the file type, so it needs the icon and the name "Imagine" too). Then Explorer
//! is told the associations changed so the icons refresh without a restart.

use std::path::Path;
use std::process::{Command, Stdio};

use super::engine::hide_window;

/// The file type name in the registry.
const PROG_ID: &str = "Imagine.Document";

/// Bump to run the registration again on every PC (after changing what it writes).
const MARKER: &str = "file-type-imagine-v2";

/// Register the `.imagine` and `.pcraft` file types once per update home; errors are logged and retried at the
/// next start. Windows only.
pub fn register(home: &Path) {
    let marker = home.join(MARKER);
    if !cfg!(windows) || marker.exists() {
        return;
    }
    let launcher = home.join("photocraft-hr.exe");
    // The launcher has no icon of its own; the app's exe is swapped in place, so this path stays.
    let icon = format!("\"{}\",0", home.join("app").join("current").join("photocraft.exe").display());
    let open = format!("\"{}\" \"%1\"", launcher.display());
    let classes = r"HKCU\Software\Classes";
    let app_key = format!(r"{classes}\Applications\photocraft-hr.exe");
    let entries: [(String, Option<&str>, &str); 10] = [
        (format!(r"{classes}\{PROG_ID}"), None, "Imagine Document"),
        (format!(r"{classes}\{PROG_ID}\DefaultIcon"), None, &icon),
        (format!(r"{classes}\{PROG_ID}\shell\open\command"), None, &open),
        (format!(r"{classes}\.imagine"), None, PROG_ID),
        (format!(r"{classes}\.imagine\OpenWithProgids"), Some(PROG_ID), ""),
        (format!(r"{classes}\.pcraft"), None, PROG_ID),
        (format!(r"{classes}\.pcraft\OpenWithProgids"), Some(PROG_ID), ""),
        (app_key.clone(), Some("FriendlyAppName"), "Imagine"),
        (format!(r"{app_key}\DefaultIcon"), None, &icon),
        (format!(r"{app_key}\shell\open\command"), None, &open),
    ];
    for (key, name, value) in &entries {
        let mut c = Command::new("reg");
        c.args(["add", key]);
        match name {
            Some(n) => c.args(["/v", n]),
            None => c.arg("/ve"),
        };
        c.args(["/t", "REG_SZ", "/d", value, "/f"]).stdin(Stdio::null()).stdout(Stdio::null());
        hide_window(&mut c);
        match c.output() {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                log::warn!("Updates: registering file types ({key}): {}", String::from_utf8_lossy(&o.stderr).trim());
                return;
            }
            Err(e) => {
                log::warn!("Updates: registering file types: {e}");
                return;
            }
        }
    }
    notify_explorer();
    if let Err(e) = std::fs::write(&marker, b"") {
        log::warn!("Updates: file type marker: {e}");
    }
}

/// SHChangeNotify(SHCNE_ASSOCCHANGED) through PowerShell (the UI crate has no unsafe or Win32
/// bindings), so Explorer redraws the file icons now.
fn notify_explorer() {
    let script = "Add-Type -Namespace HrShell -Name N -MemberDefinition \
        '[DllImport(\"shell32.dll\")] public static extern void SHChangeNotify(int e, uint f, IntPtr a, IntPtr b);'; \
        [HrShell.N]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)";
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).stdin(Stdio::null());
    hide_window(&mut c);
    if let Err(e) = c.output() {
        log::warn!("Updates: refreshing Explorer icons: {e}");
    }
}

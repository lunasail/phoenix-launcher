//! Phoenix Setup: one file that installs or updates Phoenix for this Windows user.
//! `/S` works without questions, `/DESKTOP` adds the desktop icon then.
//! An update of Phoenix itself adds `/OPEN` to come back with its window, or `/QUIET` to come back without one.
#![windows_subsystem = "windows"]
use setup::*;
use winreg::{enums::*, RegKey};

static APP: &[u8] = include_bytes!(env!("PHOENIX_EXE"));
static REMOVER: &[u8] = include_bytes!(env!("PHOENIX_UNINSTALL"));
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Windows 11 always has this; some Windows 10 PCs don't.
fn web_view() -> bool {
    let id = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    [(HKEY_LOCAL_MACHINE, "SOFTWARE\\WOW6432Node\\"), (HKEY_LOCAL_MACHINE, "SOFTWARE\\"), (HKEY_CURRENT_USER, "Software\\")]
        .into_iter()
        .any(|(h, s)| RegKey::predef(h).open_subkey(format!("{s}{id}")).and_then(|k| k.get_value::<String, _>("pv")).is_ok_and(|v| !v.is_empty() && v != "0.0.0.0"))
}

fn main() {
    let has = |f: &str| std::env::args().any(|a| a.eq_ignore_ascii_case(f));
    let title = "Phoenix Setup";
    let Some(p) = Place::find() else { std::process::exit(1) };
    if has("/S") {
        let icon = has("/DESKTOP") || p.icon().exists();
        let r = install(&p, APP, REMOVER, VERSION, icon);
        // after a failure the version from before comes back, so nobody is left without a Phoenix
        if (has("/OPEN") || has("/QUIET")) && p.exe().exists() && p.running().is_empty() {
            let mut c = std::process::Command::new(p.exe());
            if has("/QUIET") {
                c.arg("--quiet");
            }
            let _ = c.spawn();
        }
        std::process::exit(r.is_err() as i32);
    }
    if !web_view() {
        if let Some((0, _)) = ask(title, "One thing is missing", "Phoenix draws its window with Microsoft's WebView2, which this PC doesn't have. Install it from Microsoft first, then run this again.", &["Open Microsoft's page", "Cancel"], None, "") {
            open("https://developer.microsoft.com/microsoft-edge/webview2/#download")
        }
        return;
    }
    let old = p.version();
    let (head, mut go) = match &old {
        Some(v) if v == VERSION => (format!("Phoenix {VERSION} is already installed"), "Install again"),
        Some(v) => (format!("Update Phoenix from {v} to {VERSION}"), "Update"),
        None => (format!("Install Phoenix {VERSION}"), "Install"),
    };
    let mut text = "A library, hours, notes and tracker link already on this PC are kept.".to_string();
    if !p.running().is_empty() {
        text += "\n\nPhoenix is open and will be closed first. If a game is running, its time so far is kept.";
        go = if old.is_some() { "Close it and update" } else { "Close it and install" };
    }
    let icon = old.is_none() || p.icon().exists();
    let Some((0, icon)) = ask(title, &head, &text, &[go, "Cancel"], Some(("Put an icon on the desktop", icon)), &format!("Goes to {}. No admin rights needed.", p.dir.display())) else { return };
    match install(&p, APP, REMOVER, VERSION, icon) {
        Ok(()) => {
            if let Some((0, _)) = ask(title, "Phoenix is ready", "You'll find it in the Start menu. To remove it, use Installed apps in Windows Settings.", &["Open Phoenix", "Close"], None, "") {
                open(&p.exe().display().to_string())
            }
        }
        Err(e) => {
            ask(title, "Phoenix wasn't installed", &e, &["Close"], None, "");
        }
    }
}

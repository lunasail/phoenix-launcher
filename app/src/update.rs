//! New versions of Phoenix. Only one that carries the maker's signature is ever put in place, and only while no game runs or when the player forces it.
use crate::{pc, unix, Store};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use shared::Upgrade;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The public half of the key. The other half is on the maker's PC and in no program.
const KEY: &str = match option_env!("PHOENIX_UPDATE_KEY") {
    Some(k) => k,
    None => include_str!("update.pub"),
};
const FILE: &str = "PhoenixSetup.exe";

/// What the website says about the newest version.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Sheet {
    version: String,
    file: String,
    size: u64,
    sha256: String,
    notes: Vec<String>,
    sig: String,
}
impl Sheet {
    /// Everything that is signed. A changed letter anywhere makes the signature worthless.
    fn text(&self) -> String {
        format!("phoenix-update-1\n{}\n{}\n{}\n{}\n{}", self.version, self.file, self.size, self.sha256, self.notes.join("\n"))
    }
    fn genuine(&self, key: &str) -> bool {
        let get = |s: &str| -> Option<Vec<u8>> {
            let s = s.trim();
            (s.is_ascii() && s.len() % 2 == 0).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
        };
        let (Some(k), Some(s)) = (get(key).and_then(|k| <[u8; 32]>::try_from(k).ok()), get(&self.sig).and_then(|s| Signature::from_slice(&s).ok())) else { return false };
        VerifyingKey::from_bytes(&k).is_ok_and(|k| k.verify_strict(self.text().as_bytes(), &s).is_ok())
    }
    fn sane(&self) -> bool {
        self.file.ends_with(".exe") && self.file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) && (1..60_000_000).contains(&self.size)
    }
}
/// 1.10.0 is newer than 1.9.2.
fn newer(a: &str, b: &str) -> bool {
    let n = |v: &str| -> Option<Vec<u32>> { v.split('.').map(|p| p.parse().ok()).collect() };
    matches!((n(a), n(b)), (Some(a), Some(b)) if a.len() == 3 && a > b)
}

/// Only a Phoenix the installer put there can be replaced by it.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|e| e.with_file_name("Uninstall.exe").exists())
}
fn place(st: &Store) -> PathBuf {
    st.cache.with_file_name("update").join(FILE)
}
fn tell(app: &AppHandle, f: impl FnOnce(&mut Upgrade)) {
    f(&mut app.state::<Store>().update.lock().unwrap());
    let _ = app.emit("changed", ());
}
fn whole(b: &[u8], s: &Sheet) -> bool {
    b.len() as u64 == s.size && Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect::<String>() == s.sha256
}

fn get(url: &str, most: u64, secs: u64) -> Result<Vec<u8>, String> {
    let mut r = ureq::get(url).config().timeout_global(Some(Duration::from_secs(secs))).build().call().map_err(|_| "The update page can't be reached right now.")?;
    r.body_mut().with_config().limit(most).read_to_vec().map_err(|_| "The download stopped halfway. Phoenix will try again.".into())
}

/// Looks for a newer version and fetches it, so it only has to be put in place.
pub fn check(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<Store>();
    let _one = st.updating.lock().unwrap();
    let base = format!("{}/phoenix", crate::tracker::site());
    let s: Sheet = match get(&format!("{base}/latest.json"), 200_000, 20)?.as_slice() {
        // the website answers every unknown page with itself, so this means nothing was ever put there
        b if b.trim_ascii_start().starts_with(b"<") => Sheet::default(),
        b => serde_json::from_slice(b).map_err(|_| "The update page sent something Phoenix couldn't read.")?,
    };
    if !newer(&s.version, VERSION) {
        tell(app, |u| *u = Upgrade { at: unix(), ..Default::default() });
        return Ok(());
    }
    if !s.genuine(KEY) || !s.sane() {
        return Err("That update isn't signed by Phoenix, so it was left alone.".into());
    }
    let to = place(&st);
    let ready = std::fs::read(&to).is_ok_and(|b| whole(&b, &s));
    tell(app, |u| *u = Upgrade { version: s.version.clone(), notes: s.notes.clone(), ready, at: unix() });
    if ready || !installed() {
        *st.sheet.lock().unwrap() = Some(s);
        return Ok(());
    }
    let b = get(&format!("{base}/{}", s.file), s.size + 1, 900)?;
    if !whole(&b, &s) {
        return Err("The download wasn't complete. Phoenix will try again.".into());
    }
    let _ = std::fs::create_dir_all(to.parent().unwrap());
    let tmp = to.with_extension("tmp");
    std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, &to)).map_err(|_| "The update couldn't be saved.")?;
    *st.sheet.lock().unwrap() = Some(s);
    tell(app, |u| u.ready = true);
    Ok(())
}

/// Hands over to the installer, which closes this Phoenix and opens the new one. A running game isn't touched by that,
/// but only `force` does it then: Phoenix is gone for a few seconds and its window comes to the front.
pub fn install(app: &AppHandle, quiet: bool, force: bool) -> Result<(), String> {
    let st = app.state::<Store>();
    if !force && st.now.lock().unwrap().is_some() {
        return Err("A game is running. The update waits until you're done.".into());
    }
    if !installed() {
        return Err("This copy of Phoenix wasn't put here by its installer, so it can't update itself.".into());
    }
    let (to, s) = (place(&st), st.sheet.lock().unwrap().clone().ok_or("There's no update ready yet.")?);
    // looked at again, as it may have waited for days
    if !std::fs::read(&to).is_ok_and(|b| whole(&b, &s)) {
        let _ = std::fs::remove_file(&to);
        tell(app, |u| u.ready = false);
        return Err("The update has to be fetched again first.".into());
    }
    let held = st.edge.held.lock().unwrap().clone();
    st.data.lock().unwrap().carry = Some((unix(), held));
    st.save();
    std::process::Command::new(&to).args(["/S", if quiet { "/QUIET" } else { "/OPEN" }]).spawn().map(drop).map_err(|_| "Windows couldn't start the update.".into())
}

pub fn run(app: AppHandle) {
    let st = app.state::<Store>();
    // the one that was just put in place isn't needed any more
    let _ = std::fs::remove_file(place(&st));
    let wait = std::env::var("PHOENIX_TRACKER").map(|_| 6).unwrap_or(45);
    std::thread::sleep(Duration::from_secs(wait));
    let (mut next, mut away) = (0, 0);
    loop {
        let busy = st.now.lock().unwrap().is_some();
        let on = st.data.lock().unwrap().settings.update;
        if on && !busy && unix() >= next {
            next = unix() + if check(&app).is_ok() { 12 * 3600 } else { 3600 };
        }
        // with its window closed and nothing going on, nobody notices a restart
        away = if app.get_webview_window("main").is_none() && app.get_webview_window("guide").is_none() && !busy { away + 1 } else { 0 };
        if on && away >= 10 && st.update.lock().unwrap().ready && pc::quiet_for() > 120.0 {
            away = 0;
            let _ = install(&app, true, false);
        }
        std::thread::sleep(Duration::from_secs(if wait < 10 { 1 } else { 30 }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn versions_count_up() {
        assert!(newer("1.10.0", "1.9.2") && newer("2.0.0", "1.9.9"));
        assert!(!newer("1.2.0", "1.2.0") && !newer("1.1.9", "1.2.0") && !newer("", "1.0.0") && !newer("9", "1.0.0") && !newer("1.2.x", "1.0.0"));
    }

    #[test]
    fn only_the_right_signature_counts() {
        let k = SigningKey::from_bytes(&[7; 32]);
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let key = hex(k.verifying_key().as_bytes());
        let mut s = Sheet { version: "1.3.0".into(), file: "Phoenix-Setup-1.3.0.exe".into(), size: 9, sha256: "ab".into(), notes: vec!["New".into()], ..Default::default() };
        s.sig = hex(&k.sign(s.text().as_bytes()).to_bytes());
        assert!(s.genuine(&key) && s.sane());
        assert!(!s.genuine(&hex(SigningKey::from_bytes(&[8; 32]).verifying_key().as_bytes())));
        let odd: [fn(&mut Sheet); 6] = [|s| s.version = "1.4.0".into(), |s| s.sha256 = "ac".into(), |s| s.size = 10, |s| s.notes.clear(), |s| s.sig = "zz".into(), |s| s.sig.clear()];
        for f in odd {
            let mut t = s.clone();
            f(&mut t);
            assert!(!t.genuine(&key));
        }
        assert!(!Sheet { file: "../x.exe".into(), ..s.clone() }.sane());
        assert!(!Sheet { file: "x.msi".into(), ..s }.sane());
    }
}

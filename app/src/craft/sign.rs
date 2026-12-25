//! Signing in with Microsoft, so Phoenix can start the game itself. The password is only ever typed on Microsoft's own page.
//! What Microsoft gives back is kept encrypted for this Windows user, and never leaves this PC except to Microsoft and Mojang.
use super::rinth::AGENT;
use super::start::MICROSOFT_ID;
use super::{hand, lock, Shop, Step};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// On. It needs Phoenix's own ID in MICROSOFT_ID (start.rs), approved by Mojang.
/// Without that the sign-in is turned down, and the Minecraft Launcher still starts the game.
const APPROVED: bool = true;

/// A stand-in on this PC while testing, for Microsoft, Mojang and the loaders alike.
fn stand_in() -> Option<String> {
    std::env::var("PHOENIX_MSA").ok().filter(|u| u.starts_with("http://localhost:"))
}
pub fn at(url: &str) -> String {
    match stand_in() {
        Some(b) => format!("{b}/{}", url.trim_start_matches("https://")),
        None => url.into(),
    }
}
fn allowed() -> bool {
    APPROVED || stand_in().is_some()
}

#[derive(Clone, Serialize, Deserialize)]
struct Me {
    name: String,
    uuid: String,
    refresh: String,
}
/// What starting the game needs. No Debug, so it can't end up in a message by accident.
#[derive(Clone)]
pub struct Pass {
    pub name: String,
    pub uuid: String,
    pub token: String,
    until: i64,
}
pub struct Sign {
    file: PathBuf,
    me: Mutex<Option<Me>>,
    pass: Mutex<Option<Pass>>,
    code: Mutex<Option<(String, String)>>,
    turn: AtomicU64,
}
impl Sign {
    pub fn open(dir: &Path) -> Sign {
        let file = dir.join("minecraft.key");
        let me = std::fs::read(&file).ok().and_then(|b| crate::pc::unlock(&b)).and_then(|b| serde_json::from_slice(&b).ok());
        Sign { file, me: Mutex::new(me), pass: Default::default(), code: Default::default(), turn: AtomicU64::new(0) }
    }
    /// "off", "out" or "in", the player's name, and the code to type while signing in
    pub fn state(&self) -> (String, String, Option<(String, String)>) {
        let me = lock(&self.me).as_ref().map(|m| m.name.clone());
        let how = if !allowed() { "off" } else if me.is_some() { "in" } else { "out" };
        (how.into(), me.unwrap_or_default(), lock(&self.code).clone())
    }
    pub fn ready(&self) -> bool {
        allowed() && lock(&self.me).is_some()
    }
    fn keep(&self, me: Me) -> Result<(), String> {
        let b = serde_json::to_vec(&me).ok().and_then(|b| crate::pc::lock(&b)).ok_or("Windows couldn't keep the sign-in safe, so it wasn't saved.")?;
        super::files::write(&self.file, &b)?;
        *lock(&self.me) = Some(me);
        Ok(())
    }
    fn forget(&self) -> Result<(), String> {
        *lock(&self.me) = None;
        *lock(&self.pass) = None;
        match std::fs::remove_file(&self.file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("The sign-in couldn't be deleted: {e}")),
            _ => Ok(()),
        }
    }
    /// A pass that is good for this start, renewed when the last one is getting old.
    pub fn pass(&self, step: &Step) -> Result<Pass, String> {
        if let Some(p) = lock(&self.pass).clone().filter(|p| p.until > crate::unix() + 1800) {
            return Ok(p);
        }
        step.say("Signing in", 0.02);
        let me = lock(&self.me).clone().ok_or(AGAIN)?;
        let (code, v) = form("token", &[("client_id", MICROSOFT_ID), ("grant_type", "refresh_token"), ("refresh_token", &me.refresh), ("scope", SCOPE)])?;
        if code != 200 {
            if v["error"] == "invalid_grant" {
                self.forget()?;
                return Err(AGAIN.into());
            }
            return Err(refused(&v));
        }
        self.enter(&v, Some(&me))
    }
    /// From Microsoft's answer to a pass for the game.
    fn enter(&self, v: &Value, old: Option<&Me>) -> Result<Pass, String> {
        let token = v["access_token"].as_str().ok_or(ODD)?;
        let refresh = v["refresh_token"].as_str().map(String::from).or(old.map(|o| o.refresh.clone())).ok_or(ODD)?;
        // Microsoft gives a new one each time, and the old one may stop working
        if let Some(o) = old {
            self.keep(Me { refresh: refresh.clone(), ..o.clone() })?;
        }
        let p = mojang(token)?;
        self.keep(Me { name: p.name.clone(), uuid: p.uuid.clone(), refresh })?;
        *lock(&self.pass) = Some(p.clone());
        Ok(p)
    }
}

const SCOPE: &str = "XboxLive.signin offline_access";
const AGAIN: &str = "Microsoft wants you to sign in again. Then press Play once more.";
const ODD: &str = "Microsoft sent something Phoenix couldn't read.";

fn answer(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, who: &str) -> Result<(u16, Value), String> {
    let mut a = r.map_err(|_| format!("{who} can't be reached right now."))?;
    Ok((a.status().as_u16(), a.body_mut().with_config().limit(4_000_000).read_json().unwrap_or_default()))
}
fn form(what: &str, l: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let url = at(&format!("https://login.microsoftonline.com/consumers/oauth2/v2.0/{what}"));
    answer(ureq::post(url).header("User-Agent", AGENT).config().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().send_form(l.iter().copied()), "Microsoft")
}
fn post(url: &str, who: &str, b: Value) -> Result<(u16, Value), String> {
    answer(ureq::post(at(url)).header("User-Agent", AGENT).header("Accept", "application/json").config().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().send_json(b), who)
}
fn get(url: &str, token: &str) -> Result<(u16, Value), String> {
    answer(ureq::get(at(url)).header("User-Agent", AGENT).header("Authorization", format!("Bearer {token}")).config().timeout_global(Some(Duration::from_secs(30))).http_status_as_error(false).build().call(), "Mojang")
}
fn refused(v: &Value) -> String {
    match v["error"].as_str().unwrap_or("") {
        "unauthorized_client" | "invalid_client" => "Microsoft doesn't accept Phoenix's ID.".into(),
        "authorization_declined" | "access_denied" => "The sign-in was turned down on Microsoft's page.".into(),
        "expired_token" => "The code ran out. Try again.".into(),
        "" => ODD.into(),
        e => format!("Microsoft turned the sign-in down ({}).", e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect::<String>()),
    }
}
fn xbox(n: u64) -> String {
    match n {
        2148916227 => "Xbox has banned this account.".into(),
        2148916233 => "This Microsoft account has no Xbox profile yet. Make one on xbox.com, then try again.".into(),
        2148916235 => "Xbox isn't available in this account's country.".into(),
        2148916236 | 2148916237 => "Xbox wants to check your age first. Sign in on xbox.com, then try again.".into(),
        2148916238 => "This is a child's account. An adult has to add it to a Microsoft family first.".into(),
        n => format!("Xbox turned the sign-in down (code {n})."),
    }
}
/// Through Xbox to Mojang, and only for an account that has the game.
fn mojang(token: &str) -> Result<Pass, String> {
    let (c, v) = post("https://user.auth.xboxlive.com/user/authenticate", "Xbox", json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={token}")}, "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"}))?;
    let xbl = v["Token"].as_str().filter(|_| c == 200).ok_or(format!("Xbox turned the sign-in down (code {c})."))?;
    let (c, v) = post("https://xsts.auth.xboxlive.com/xsts/authorize", "Xbox", json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl]}, "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"}))?;
    if c != 200 {
        return Err(xbox(v["XErr"].as_u64().unwrap_or(c as u64)));
    }
    let (Some(xsts), Some(uhs)) = (v["Token"].as_str(), v["DisplayClaims"]["xui"][0]["uhs"].as_str()) else { return Err("Xbox sent something Phoenix couldn't read.".into()) };
    let (c, v) = post("https://api.minecraftservices.com/authentication/login_with_xbox", "Mojang", json!({"identityToken": format!("XBL3.0 x={uhs};{xsts}")}))?;
    let token = match (c, v["access_token"].as_str()) {
        (200, Some(t)) => t.to_string(),
        (403, _) => return Err("Mojang hasn't approved Phoenix's ID, so it can't start the game yet. The Minecraft Launcher still can.".into()),
        (429, _) => return Err("Mojang had too many sign-ins from here. Try again in a few minutes.".into()),
        _ => return Err(format!("Mojang turned the sign-in down (code {c}).")),
    };
    let until = crate::unix() + v["expires_in"].as_i64().unwrap_or(0).clamp(0, 86400);
    let own = |v: &Value| v["items"].as_array().into_iter().flatten().any(|i| i["name"].as_str().is_some_and(|n| n == "game_minecraft" || n == "product_minecraft"));
    let (c, v) = get("https://api.minecraftservices.com/entitlements/mcstore", &token)?;
    if c != 200 {
        return Err(format!("Mojang couldn't say whether this account has the game (code {c})."));
    }
    // with Game Pass it is only on this second list
    if !own(&v) {
        let id = crate::pc::random().map(|b| super::files::hex(&b[..16])).unwrap_or_default();
        let id = [0..8, 8..12, 12..16, 16..20, 20..32].map(|r| id.get(r).unwrap_or("").to_string()).join("-");
        let (c, v) = get(&format!("https://api.minecraftservices.com/entitlements/license?requestId={id}"), &token)?;
        if c != 200 || !own(&v) {
            return Err("This Microsoft account doesn't have Minecraft: Java Edition.".into());
        }
    }
    let (c, v) = get("https://api.minecraftservices.com/minecraft/profile", &token)?;
    let (name, uuid) = (v["name"].as_str().unwrap_or(""), v["id"].as_str().unwrap_or(""));
    if c == 404 {
        return Err("This account has no name in the game yet. Open the Minecraft Launcher once and pick one.".into());
    }
    if c != 200 || name.is_empty() || name.contains(char::is_whitespace) || uuid.len() != 32 || !uuid.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Mojang sent something Phoenix couldn't read.".into());
    }
    Ok(Pass { name: name.into(), uuid: uuid.into(), token, until })
}
/// The page to type the code on. Only Microsoft's own.
fn page(u: &str) -> &str {
    if ["https://www.microsoft.com/", "https://microsoft.com/", "https://login.microsoftonline.com/", "https://login.live.com/"].iter().any(|h| u.starts_with(h)) && !u.chars().any(|c| c.is_whitespace() || c == '"') { u } else { "https://www.microsoft.com/link" }
}

/// Asks for a code, shows it, and waits until it was typed on Microsoft's page. Returns the player's name.
#[tauri::command(async)]
pub fn craft_sign_in(app: AppHandle, shop: State<Shop>) -> Result<String, String> {
    if !allowed() {
        return Err("Mojang hasn't approved Phoenix's ID yet, so the Minecraft Launcher starts the game for now.".into());
    }
    let s = &shop.sign;
    let turn = s.turn.fetch_add(1, SeqCst) + 1;
    let mine = || s.turn.load(SeqCst) == turn;
    let (c, v) = form("devicecode", &[("client_id", MICROSOFT_ID), ("scope", SCOPE)])?;
    let (Some(device), Some(code)) = (v["device_code"].as_str().filter(|_| c == 200), v["user_code"].as_str()) else { return Err(refused(&v)) };
    *lock(&s.code) = Some((code.into(), page(v["verification_uri"].as_str().unwrap_or("")).into()));
    let _ = app.emit("craft", ());
    let (mut every, end) = (v["interval"].as_u64().unwrap_or(5).clamp(1, 60), crate::unix() + v["expires_in"].as_i64().unwrap_or(900).clamp(60, 1800));
    let r = loop {
        for _ in 0..every * 4 {
            std::thread::sleep(Duration::from_millis(250));
            if !mine() {
                return Err("Stopped.".into());
            }
        }
        if crate::unix() > end {
            break Err("The code ran out. Try again.".into());
        }
        match form("token", &[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", MICROSOFT_ID), ("device_code", device)]) {
            Ok((200, v)) => break s.enter(&v, None),
            Ok((_, v)) if v["error"] == "authorization_pending" => {}
            Ok((_, v)) if v["error"] == "slow_down" => every += 5,
            Ok((_, v)) => break Err(refused(&v)),
            // a hiccup on the way, the code is still good
            Err(_) => {}
        }
    };
    if mine() {
        *lock(&s.code) = None;
    }
    let _ = app.emit("craft", ());
    r.map(|p| p.name)
}
#[tauri::command]
pub fn craft_sign_stop(app: AppHandle, shop: State<Shop>) {
    shop.sign.turn.fetch_add(1, SeqCst);
    *lock(&shop.sign.code) = None;
    let _ = app.emit("craft", ());
}
#[tauri::command(async)]
pub fn craft_sign_page(shop: State<Shop>) -> Result<(), String> {
    let c = lock(&shop.sign.code).clone();
    hand::web(&c.ok_or("The code ran out. Try again.")?.1)
}
#[tauri::command(async)]
pub fn craft_sign_out(app: AppHandle) -> Result<(), String> {
    let r = app.state::<Shop>().sign.forget();
    let _ = app.emit("craft", ());
    r
}
/// Which way Play goes once the player is signed in.
#[tauri::command(async)]
pub fn craft_way(app: AppHandle, shop: State<Shop>, launcher: bool) -> Result<(), String> {
    lock(&shop.keep).by_launcher = launcher;
    shop.save()?;
    let _ = app.emit("craft", ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_microsofts_pages() {
        assert_eq!(page("https://www.microsoft.com/link"), "https://www.microsoft.com/link");
        for u in ["https://www.microsoft.com.evil.example/link", "http://www.microsoft.com/link", "", "https://microsoft.com/a\" b"] {
            assert_eq!(page(u), "https://www.microsoft.com/link");
        }
    }
    #[test]
    fn the_sign_in_is_kept_encrypted() {
        let d = std::env::temp_dir().join(format!("phoenix-sign-{}", std::process::id()));
        let s = Sign::open(&d);
        s.keep(Me { name: "Alex".into(), uuid: "0".repeat(32), refresh: "very-secret".into() }).unwrap();
        let b = std::fs::read(d.join("minecraft.key")).unwrap();
        assert!(!String::from_utf8_lossy(&b).contains("very-secret") && !String::from_utf8_lossy(&b).contains("Alex"));
        assert_eq!(Sign::open(&d).state().1, "Alex");
        s.forget().unwrap();
        assert!(!d.join("minecraft.key").exists() && Sign::open(&d).state().1.is_empty());
        let _ = std::fs::remove_dir_all(d);
    }
}

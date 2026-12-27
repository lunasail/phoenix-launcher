//! Keeps this PC and the games tracker website in step.
//! Only the website's /api/launcher is used, with a key made for this PC alone.
use crate::{pc, unix, Data, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use shared::*;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The website, or a copy of it running on this PC while testing.
pub fn site() -> String {
    std::env::var("PHOENIX_TRACKER").ok().filter(|u| u.starts_with("http://localhost:")).unwrap_or_else(|| "https://games.lunasail.com".into())
}

/// What both sides agreed on last time, which tells who changed something since.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    pub status: String,
    pub score: Option<f32>,
    pub note: String,
    pub fav: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub game_id: u32,
    pub slug: String,
    pub title: String,
    pub summary: Option<String>,
    pub steam_appid: Option<u32>,
    pub image: Option<String>,
    pub cover: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub release_date: Option<String>,
    pub categories: Vec<String>,
    pub platforms: Vec<String>,
    pub status: String,
    pub favorite: bool,
    pub score: Option<f32>,
    pub hours: Option<f64>,
    pub notes: Option<String>,
    pub size: Option<String>,
    pub release_precision: Option<String>,
    pub active: bool,
    pub platform_dates: Vec<PlatDate>,
    pub gold: bool,
    pub times_played: u32,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    /// "year" when only the year is known; the date is then 1 January.
    pub finished_precision: Option<String>,
    pub series: Option<String>,
    pub main_hours: Option<f64>,
    pub critics: Option<f64>,
    pub own_categories: bool,
    pub own_image: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlatDate {
    pub platform: String,
    pub release_date: Option<String>,
    pub precision: Option<String>,
}

/// Phoenix's word for a status in the website's words. Empty when the website has none.
pub fn to_site(s: &str) -> &'static str {
    match s {
        "Playing" | "Paused" => "ongoing",
        "Live" => "live",
        "Endless" => "endless",
        "Finished" => "finished",
        "Planned" => "planned",
        "Watching" => "watching",
        "Abandoned" => "abandoned",
        _ => "",
    }
}
fn from_site(s: &str) -> &'static str {
    match s {
        "ongoing" => "Playing",
        "live" => "Live",
        "endless" => "Endless",
        "finished" => "Finished",
        "planned" => "Planned",
        "watching" => "Watching",
        "abandoned" => "Abandoned",
        _ => "",
    }
}

fn plain(t: &str) -> String {
    t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Days since 1970 for a date like 2026-12-22.

/// Which days a game launches on, by the same rules as the website's calendar, or roughly when if no day is known.
fn launches(e: &Entry, today: i64) -> (Vec<Launch>, Option<Tbc>) {
    let date = e.release_date.as_deref().and_then(day);
    let sure = |p: &Option<String>| p.as_deref().unwrap_or("day") == "day";
    // stores write "some time in 2027" as the last day of that year
    let real = |d: &i64| *d < today || !matches!(ymd(*d), (_, 12, 31));
    let kind = match (e.release_precision.as_deref().unwrap_or("day"), date) {
        ("day", Some(d)) if !real(&d) => "year",
        // the website used to leave out how sure it is, and wrote "some time in 2027" as January 1
        (_, Some(d)) if e.release_precision.is_none() && d > today && matches!(ymd(d), (_, 1, 1)) => "year",
        (k, _) => k,
    };
    if kind != "day" || date.is_none() {
        if !matches!(e.status.as_str(), "planned" | "watching") {
            return (vec![], None);
        }
        let t = match (kind, date.map(|d| (d, ymd(d)))) {
            ("month", Some((d, (y, m, _)))) => Tbc { until: d + 30, text: format!("{} {y}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1]) },
            ("quarter", Some((d, (y, m, _)))) => Tbc { until: d + 91, text: format!("Q{} {y}", (m + 2) / 3) },
            ("year", Some((_, (y, ..)))) => Tbc { until: days(y, 12, 31), text: y.to_string() },
            _ => Tbc { until: 99_999, text: "No date yet".into() },
        };
        return (vec![], Some(t));
    }
    let mut by: Vec<(i64, Vec<String>)> = vec![];
    for p in e.platform_dates.iter().filter(|p| sure(&p.precision)) {
        let Some(d) = p.release_date.as_deref().and_then(day).filter(real) else { continue };
        match by.iter_mut().find(|x| x.0 == d) {
            Some(x) => x.1.push(p.platform.clone()),
            None => by.push((d, vec![p.platform.clone()])),
        }
    }
    if by.is_empty() {
        by.extend(date.map(|d| (d, e.platforms.clone())));
    }
    by.sort();
    let mut out: Vec<Launch> = vec![];
    for (d, plats) in by {
        match out.first_mut() {
            // time zones make one launch look like two
            Some(f) if d - f.day <= 3 => f.plats.extend(plats),
            f => {
                let later = f.is_some();
                out.push(Launch { day: d, plats, later })
            }
        }
    }
    (out, None)
}

/// Facts from the website, for games Steam doesn't know.
fn facts(e: &Entry) -> Info {
    let word = |c: &str| match c {
        "rpg" => "RPG",
        "action" => "Action",
        "adventure" => "Adventure",
        "shooter" => "Shooter",
        "strategy" => "Strategy",
        "sports" => "Sports",
        "racing" => "Racing",
        "roguelike" => "Roguelike",
        "survival" => "Survival",
        "fighting" => "Fighting",
        "open-world" => "Adventure",
        "puzzle" | "family" => "Casual",
        "simulation" => "Simulation",
        "horror" => "Horror",
        "platformer" => "Platformer",
        _ => "Other",
    };
    let first: Vec<&str> = e.categories.iter().map(|c| word(c)).filter(|g| *g != "Other").collect();
    let genre = match first.as_slice() {
        ["Action", "RPG", ..] | ["RPG", "Action", ..] => "Action RPG",
        [g, ..] => g,
        _ => "Other",
    };
    let sure = e.release_precision.as_deref().unwrap_or("day") == "day";
    let s = |v: &Option<String>| v.clone().unwrap_or_default();
    Info { title: e.title.clone(), desc: s(&e.summary), dev: s(&e.developer), publ: s(&e.publisher), release: e.release_date.as_deref().filter(|_| sure).and_then(day).unwrap_or(0) * 86400, genre: genre.into(), live: e.status == "live", cover: s(&e.cover), hero: s(&e.image), ..Default::default() }
}

/// One value after both sides may have changed it.
fn pick<T: Clone + PartialEq>(base: Option<&T>, here: &T, there: &T, empty: bool) -> T {
    match base {
        Some(b) if here == b => there.clone(),
        Some(_) => here.clone(),
        // first time together: the website wins unless it has nothing
        None if empty => here.clone(),
        None => there.clone(),
    }
}
/// Notes are never thrown away: if both sides wrote something, both stay.
fn pick_note(base: Option<&String>, here: &str, there: &str) -> String {
    let same = base.map(|b| b == here).unwrap_or(here.is_empty());
    let other = base.map(|b| b == there).unwrap_or(there.is_empty());
    match (same, other) {
        (true, _) => there.into(),
        (_, true) => here.into(),
        _ if there.contains(here) => there.into(),
        _ if here.contains(there) => here.into(),
        _ => format!("{there}\n\n{here}"),
    }
}

/// What still has to be sent after both sides were compared.
#[derive(Default)]
pub struct Push {
    pub games: Vec<Value>,
    pub sessions: Vec<Value>,
    /// Agreed on once the website has taken the changes
    after: Vec<(String, Base)>,
    sent: HashSet<(String, i64)>,
}

fn steam_of(d: &Data, g: &Game) -> u32 {
    if g.steam_id > 0 {
        g.steam_id
    } else {
        d.matches.get(&g.id).copied().unwrap_or(0)
    }
}

/// Compares the library here with the website's, takes over what changed there and lists what changed here.
pub fn reconcile(d: &mut Data, list: &[Entry]) -> Push {
    let there: HashSet<u32> = list.iter().map(|e| e.game_id).collect();
    // removed on the website: games on this PC stay, ones that only came from there go
    d.games.retain(|g| g.src != "Tracker" || there.contains(&g.site));
    for g in d.games.iter_mut().filter(|g| g.site > 0 && !there.contains(&g.site)) {
        untie(g);
        d.bases.remove(&g.id);
    }
    let mut taken: HashSet<String> = d.games.iter().filter(|g| g.site > 0 && g.src != "Tracker").map(|g| g.id.clone()).collect();
    let mut push = Push::default();
    for e in list {
        d.cards.insert(e.game_id, facts(e));
        let appid = e.steam_appid.unwrap_or(0);
        let name = plain(&e.title);
        let mut at = d.games.iter().position(|g| g.site == e.game_id && g.src != "Tracker");
        if at.is_none() {
            let fits = |by_name: bool| {
                d.games
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.src != "Tracker" && !taken.contains(&g.id))
                    .filter(|(_, g)| {
                        let s = steam_of(d, g);
                        if by_name {
                            // two different store numbers are two different games, whatever they're called
                            !name.is_empty() && plain(&g.title) == name && (s == 0 || appid == 0 || s == appid)
                        } else {
                            appid > 0 && s == appid
                        }
                    })
                    .max_by_key(|(_, g)| (g.installed, g.minutes()))
                    .map(|x| x.0)
            };
            at = fits(false).or_else(|| fits(true));
        }
        let stand_in = format!("site:{}", e.game_id);
        let old = d.games.iter().position(|g| g.id == stand_in);
        match (at, old) {
            (Some(i), Some(o)) => {
                // the real game turned up on this PC, or was added by hand, so it takes the stand-in's place
                let old = d.games[o].clone();
                let g = &mut d.games[i];
                if g.status.is_empty() {
                    g.status = old.status;
                }
                if g.note.is_empty() {
                    g.note = old.note;
                }
                g.score = g.score.or(old.score);
                g.fav |= old.fav;
                g.fix = g.fix.or(old.fix.map(|f| (f.0, g.seen())));
                d.bases.remove(&stand_in);
                d.games.remove(o);
                at = Some(if o < i { i - 1 } else { i });
            }
            (None, Some(o)) => at = Some(o),
            (None, None) => {
                d.games.push(Game { id: stand_in, title: e.title.clone(), src: "Tracker".into(), ..Default::default() });
                at = Some(d.games.len() - 1);
            }
            _ => {}
        }
        let Some(at) = at else { continue };
        let g = &mut d.games[at];
        taken.insert(g.id.clone());
        g.site = e.game_id;
        g.slug = e.slug.clone();
        let hours = (e.hours.unwrap_or(0.0) * 60.0).round() as u64;
        // the website never lowers hours by itself, so someone did, and that counts from now on
        if hours + 3 < g.site_min {
            g.fix = Some((hours, g.seen()));
        }
        g.site_min = hours;
        g.gold = e.gold;
        g.times = e.times_played;
        g.started = e.started_at.clone().unwrap_or_default();
        g.finished = finished(e);
        g.series = e.series.clone().unwrap_or_default();
        g.main_h = e.main_hours.unwrap_or(0.0) as f32;
        g.critic = e.critics.unwrap_or(0.0).round() as u32;
        g.own_genre = e.own_categories;
        g.own_art = e.own_image;
        g.plats = e.platforms.clone();
        g.size = e.size.clone().unwrap_or_default();
        g.active = e.active;
        (g.launches, g.tbc) = launches(e, unix() / 86400);
        if g.src == "Tracker" {
            g.title = e.title.clone();
            g.steam_id = appid;
            g.launch = if appid > 0 && e.platforms.iter().any(|p| p == "pc") { format!("steam://install/{appid}") } else { String::new() };
        }

        let base = d.bases.get(&g.id).cloned();
        let b = base.as_ref();
        let their = Base { status: e.status.clone(), score: e.score, note: e.notes.clone().unwrap_or_default(), fav: e.favorite };
        let here = to_site(&g.status).to_string();
        let status = if here.is_empty() { their.status.clone() } else { pick(b.map(|b| &b.status), &here, &their.status, their.status.is_empty()) };
        // "Paused" only exists here, so it survives as long as the website still says it's being played
        if to_site(&g.status) != status {
            g.status = from_site(&status).into();
        }
        g.score = pick(b.map(|b| &b.score), &g.score, &their.score, their.score.is_none());
        g.note = pick_note(b.map(|b| &b.note), &g.note, &their.note);
        g.fav = match b {
            Some(b) => pick(Some(&b.fav), &g.fav, &their.fav, false),
            None => g.fav || their.fav,
        };
        let now = Base { status, score: g.score, note: g.note.clone(), fav: g.fav };

        let mut m = Map::new();
        if now.status != their.status {
            m.insert("status".into(), json!(now.status));
        }
        if now.score != their.score {
            m.insert("score".into(), json!(now.score));
        }
        if now.note != their.note {
            m.insert("notes".into(), if now.note.is_empty() { Value::Null } else { json!(now.note) });
        }
        if now.fav != their.fav {
            m.insert("favorite".into(), json!(now.fav));
        }
        let edited = !m.is_empty();
        let hours = (g.counted() * 10 / 60) as f64 / 10.0;
        if hours > e.hours.unwrap_or(0.0) + 0.04 {
            m.insert("hours".into(), json!(hours));
        }
        if !m.is_empty() {
            m.insert("gameId".into(), json!(e.game_id));
            push.games.push(Value::Object(m));
        }
        // until the website has the changes, its own values stay the common ground
        if edited {
            push.after.push((g.id.clone(), now));
        }
        d.bases.insert(g.id.clone(), their);
    }
    let sites: HashMap<&str, u32> = d.games.iter().filter(|g| g.site > 0).map(|g| (g.id.as_str(), g.site)).collect();
    for s in d.sessions.iter().filter(|s| !s.sent && s.secs > 0) {
        if let Some(n) = sites.get(s.id.as_str()) {
            push.sessions.push(json!({"gameId": n, "startedAt": s.start, "seconds": s.secs.min(604_800)}));
            push.sent.insert((s.id.clone(), s.start));
        }
    }
    push
}

/// The website has taken everything in `p`.
fn done(d: &mut Data, p: Push) {
    for (id, b) in p.after {
        d.bases.insert(id, b);
    }
    for s in d.sessions.iter_mut().filter(|s| p.sent.contains(&(s.id.clone(), s.start))) {
        s.sent = true;
    }
}

pub fn call(method: &str, path: &str, key: Option<&str>, body: Option<Value>, secs: u64) -> Result<Value, String> {
    let url = format!("{}/api/launcher{path}", site());
    let auth = key.map(|k| format!("Bearer {k}"));
    let limit = Some(Duration::from_secs(secs));
    let r = match (method, body) {
        ("GET" | "DELETE", _) => {
            let mut r = if method == "GET" { ureq::get(&url) } else { ureq::delete(&url) };
            if let Some(a) = &auth {
                r = r.header("authorization", a);
            }
            r.config().timeout_global(limit).http_status_as_error(false).build().call()
        }
        (_, b) => {
            let mut r = if method == "PUT" { ureq::put(&url) } else { ureq::post(&url) };
            if let Some(a) = &auth {
                r = r.header("authorization", a);
            }
            r.config().timeout_global(limit).http_status_as_error(false).build().send_json(b.unwrap_or(json!({})))
        }
    };
    match r {
        Ok(mut a) => {
            let n = a.status().as_u16();
            let v: Result<Value, _> = a.body_mut().with_config().limit(20_000_000).read_json();
            if n < 300 {
                return v.map_err(|_| "Your tracker sent something Phoenix couldn't read.".into());
            }
            let why = v.ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            Err(match (n, why.as_str()) {
                (401, _) => UNLINKED.into(),
                (404, "Not in your library") => "This game isn't in your tracker any more.".into(),
                (404, _) => OLD.into(),
                (409, w) if !w.is_empty() => format!("{w}."),
                (422, _) => "Your tracker didn't accept one of the values. Nothing was changed.".into(),
                _ => format!("Your tracker had a problem (code {n})."),
            })
        }
        Err(_) => Err("Your tracker can't be reached. Phoenix will try again.".into()),
    }
}
/// The website is older than this Phoenix.
pub const OLD: &str = "Your tracker needs its next update before Phoenix can do this.";
const UNLINKED: &str = "This PC was unlinked on your tracker. Link it again to keep syncing.";

fn key_file(st: &Store) -> std::path::PathBuf {
    st.file.with_file_name("tracker.key")
}
/// The key, readable only by this Windows user on this PC.
pub fn load_key(file: &std::path::Path) -> Option<String> {
    String::from_utf8(pc::unlock(&std::fs::read(file.with_file_name("tracker.key")).ok()?)?).ok()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Asks the player to approve this PC in the browser and waits for the answer.
pub fn link(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<Store>();
    let turn = st.linking.fetch_add(1, SeqCst) + 1;
    let port_err = |_| "Windows didn't let Phoenix wait for the browser's answer.".to_string();
    let l = TcpListener::bind("127.0.0.1:0").map_err(port_err)?;
    let port = l.local_addr().map_err(port_err)?.port();
    l.set_nonblocking(true).map_err(port_err)?;
    let (Some(a), Some(b)) = (pc::random(), pc::random()) else { return Err("Windows couldn't make a safe random number.".into()) };
    let (verifier, state) = (hex(&a), hex(&b[..16]));
    let name: String = std::env::var("COMPUTERNAME").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).take(60).collect();
    let page = format!("{}/link?port={port}&state={state}&challenge={}&name={name}", site(), hex(&Sha256::digest(verifier.as_bytes())));
    if site().starts_with("http://localhost") {
        // while testing, leave the address in a file instead of opening the everyday browser
        let _ = std::fs::write(st.file.with_file_name("link.txt"), &page);
    } else {
        pc::open(&page, "", "")?;
    }

    let until = Instant::now() + Duration::from_secs(600);
    loop {
        if st.linking.load(SeqCst) != turn {
            return Err(String::new()); // cancelled, or started again
        }
        if Instant::now() > until {
            return Err("Nobody approved this PC in the browser, so it isn't linked.".into());
        }
        let Ok((mut s, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = s.set_nonblocking(false);
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let mut first = String::new();
        let _ = BufReader::new(std::io::Read::take(&s, 4096)).read_line(&mut first);
        let code = answer(&first, &state);
        let r = code.map(|c| call("POST", "/token", None, Some(json!({"code": c, "verifier": verifier})), 30));
        let (code, title, text) = match &r {
            Some(Ok(_)) => ("200 OK", "This PC is linked", "You can close this tab and go back to Phoenix."),
            Some(Err(_)) => ("200 OK", "That didn't work", "Go back to Phoenix and press Link this PC again."),
            None => ("404 Not Found", "Nothing here", ""),
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>Phoenix</title><body style=\"margin:0;height:100vh;display:grid;place-content:center;text-align:center;background:#070918;color:#eef1ff;font:18px 'Segoe UI',sans-serif\"><h1>{title}</h1><p>{text}</p>");
        let _ = write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len());
        let Some(r) = r else { continue };
        let v = r.map_err(|e| if e == UNLINKED { "That link has expired. Try again.".into() } else { e })?;
        let key = v["token"].as_str().ok_or("Your tracker didn't send a key.")?.to_string();
        let safe = pc::lock(key.as_bytes()).ok_or("Windows couldn't store the key safely.")?;
        std::fs::write(key_file(&st), safe).map_err(|_| "The key couldn't be saved.")?;
        *st.key.lock().unwrap() = Some(key);
        let mut d = st.data.lock().unwrap();
        forget(&mut d);
        return Ok(());
    }
}

/// The one-time code out of the browser's request, if it carries our own random state.
fn answer(line: &str, state: &str) -> Option<String> {
    let q = line.strip_prefix("GET /linked?")?.split(' ').next()?;
    let get = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
    (get("state")? == state).then_some(())?;
    get("code").filter(|c| c.len() == 64 && c.bytes().all(|b| b.is_ascii_hexdigit())).map(String::from)
}

/// Drops what came from the link. Notes, scores and hours of games on this PC stay.
fn forget(d: &mut Data) {
    // a stand-in with changes the website never got stays, so they can still go up after linking again
    let bases = std::mem::take(&mut d.bases);
    d.games.retain(|g| {
        g.src != "Tracker" || bases.get(&g.id).is_some_and(|b| (to_site(&g.status), g.score, g.note.as_str(), g.fav) != (b.status.as_str(), b.score, b.note.as_str(), b.fav))
    });
    d.games.iter_mut().filter(|g| g.src != "Tracker").for_each(untie);
    d.sessions.iter_mut().for_each(|s| s.sent = false);
    d.cards.clear();
    d.synced = 0;
    d.sync_error.clear();
}

fn drop_key(st: &Store) {
    *st.key.lock().unwrap() = None;
    let _ = std::fs::remove_file(key_file(st));
}

pub fn unlink(st: &Store) {
    // send what is still waiting first
    let _ = sync(st);
    let key = st.key.lock().unwrap().clone();
    let _busy = st.syncing.lock().unwrap();
    if let Some(k) = key {
        // if this fails the key still works there, but nothing on this PC knows it any more
        let _ = call("DELETE", "/device", Some(&k), None, 15);
    }
    drop_key(st);
    forget(&mut st.data.lock().unwrap());
    st.save();
}

pub fn sync(st: &Store) -> Result<(), String> {
    let _busy = st.syncing.lock().unwrap();
    let Some(key) = st.key.lock().unwrap().clone() else { return Ok(()) };
    let r: Result<(), String> = (|| {
        // without this the website says Live, for versions that don't know Endless
        let v = call("GET", "/library?endless=1", Some(&key), None, 40)?;
        let list: Vec<Entry> = serde_json::from_value(v["entries"].clone()).map_err(|_| "Your tracker sent something Phoenix couldn't read.")?;
        let mut p = reconcile(&mut st.data.lock().unwrap(), &list);
        // the website takes up to 1000 at a time
        while !p.games.is_empty() || !p.sessions.is_empty() {
            let (g, s) = (p.games.drain(..p.games.len().min(500)).collect::<Vec<_>>(), p.sessions.drain(..p.sessions.len().min(500)).collect::<Vec<_>>());
            call("POST", "/push", Some(&key), Some(json!({"games": g, "sessions": s})), 40)?;
        }
        done(&mut st.data.lock().unwrap(), p);
        Ok(())
    })();
    if r.as_ref().is_err_and(|e| e == UNLINKED) {
        drop_key(st);
        forget(&mut st.data.lock().unwrap());
    }
    {
        let mut d = st.data.lock().unwrap();
        match &r {
            Ok(()) => {
                d.synced = unix();
                d.sync_error.clear();
            }
            Err(e) => d.sync_error = e.clone(),
        }
    }
    st.save();
    r
}

fn key_and_site(st: &Store, id: &str) -> Result<(String, u32), String> {
    let key = st.key.lock().unwrap().clone().ok_or("Link this PC to your tracker first.")?;
    let n = st.data.lock().unwrap().games.iter().find(|g| g.id == id).map(|g| g.site).unwrap_or(0);
    if n == 0 { Err("This game isn't in your tracker.".into()) } else { Ok((key, n)) }
}

/// Everything about a game that can be edited on the website.
pub fn page(st: &Store, id: &str) -> Result<Value, String> {
    let (key, n) = key_and_site(st, id)?;
    Ok(call("GET", &format!("/games/{n}"), Some(&key), None, 30)?["game"].take())
}

/// The day a game was finished, or only the year when the website knows no more.
fn finished(e: &Entry) -> String {
    let mut d = e.finished_at.clone().unwrap_or_default();
    if e.finished_precision.as_deref() == Some("year") && d.is_char_boundary(4) {
        d.truncate(4);
    }
    d
}
/// The player's changes in the website's words.
fn for_site(mut m: Map<String, Value>) -> Map<String, Value> {
    if let Some(s) = m.get_mut("status") {
        *s = json!(to_site(s.as_str().unwrap_or("")));
    }
    if let Some(y) = m.get("finishedAt").and_then(|v| v.as_str()).filter(|d| d.len() == 4).map(String::from) {
        m.insert("finishedAt".into(), json!(format!("{y}-01-01")));
        m.insert("finishedPrecision".into(), json!("year"));
    }
    m
}

/// Puts the player's own changes on a game here. `null` clears a field.
fn apply(g: &mut Game, m: &Map<String, Value>) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    for (k, v) in m {
        match k.as_str() {
            "status" => g.status = text(v),
            "score" => g.score = v.as_f64().map(|s| s as f32),
            "notes" => g.note = text(v),
            "gold" => g.gold = v == true,
            "active" => g.active = v == true,
            "timesPlayed" => g.times = v.as_u64().unwrap_or(0) as u32,
            "startedAt" => g.started = text(v),
            "finishedAt" => g.finished = text(v),
            "hours" => {
                let min = (v.as_f64().unwrap_or(0.0) * 60.0).round() as u64;
                g.fix = Some((min, g.seen()));
                g.site_min = if g.site > 0 { min } else { 0 };
            }
            _ => {}
        }
    }
    g.gold &= g.score == Some(10.0);
    g.active &= matches!(g.status.as_str(), "Live" | "Endless");
}

/// Saves edits: `mine` is the player's side, `game` the game's own details. Only changed fields are in there.
pub fn edit(st: &Store, id: &str, mine: Map<String, Value>, game: Map<String, Value>) -> Result<(), String> {
    let tracked = st.data.lock().unwrap().games.iter().any(|g| g.id == id && g.site > 0) && st.key.lock().unwrap().is_some();
    if tracked {
        // changes still waiting go first, so they can't overwrite these a moment later
        sync(st)?;
        let _busy = st.syncing.lock().unwrap();
        let (key, n) = key_and_site(st, id)?;
        if !game.is_empty() {
            call("PUT", &format!("/games/{n}"), Some(&key), Some(Value::Object(game)), 60)?;
        }
        if !mine.is_empty() {
            call("PUT", &format!("/library/{n}"), Some(&key), Some(Value::Object(for_site(mine.clone()))), 30)?;
        }
    } else if !game.is_empty() {
        return Err("Add this game to your tracker first.".into());
    }
    {
        let mut d = st.data.lock().unwrap();
        let d = &mut *d;
        if let Some(g) = d.games.iter_mut().find(|g| g.id == id) {
            apply(g, &mine);
            if tracked {
                d.bases.insert(g.id.clone(), Base { status: to_site(&g.status).into(), score: g.score, note: g.note.clone(), fav: g.fav });
            }
        }
    }
    st.save();
    if tracked {
        // the edit is safe already, so a failed refresh isn't the player's problem
        let _ = sync(st);
    }
    Ok(())
}

/// Takes a game out of the tracker. If it's on this PC it stays in Phoenix.
pub fn remove(st: &Store, id: &str) -> Result<(), String> {
    {
        let _busy = st.syncing.lock().unwrap();
        let (key, n) = key_and_site(st, id)?;
        call("DELETE", &format!("/library/{n}"), Some(&key), None, 30)?;
        let mut d = st.data.lock().unwrap();
        d.games.retain(|g| g.id != id || g.src != "Tracker");
        if let Some(g) = d.games.iter_mut().find(|g| g.id == id) {
            untie(g);
        }
        d.bases.remove(id);
    }
    st.save();
    let _ = sync(st);
    Ok(())
}

/// Forgets what only the website knew about a game.
fn untie(g: &mut Game) {
    g.site = 0;
    g.site_min = 0;
    g.slug.clear();
    g.active = false;
    g.launches.clear();
    g.tbc = None;
    g.gold = false;
    g.own_genre = false;
    g.own_art = false;
}

/// What the player said about how a game goes into the tracker.
#[derive(Clone, Debug, Deserialize)]
pub struct Entering {
    pub title: String,
    pub status: String,
    pub score: Option<f32>,
    pub fav: bool,
    /// Today where the player is, like 2026-12-22.
    pub today: String,
}
impl Entering {
    /// The day it was started: today for a game that goes in as being played, unless the tracker knows a day already.
    fn start(&self, known: &str) -> Option<&str> {
        (self.status == "Playing" && known.is_empty() && shared::day(&self.today).is_some()).then_some(self.today.as_str())
    }
    /// The game for the website, then the player's own side of it. A score or heart that wasn't given leaves the website's alone.
    fn bodies(&self, steam: u32) -> Result<(Value, Value), String> {
        let (title, status) = (self.title.trim(), to_site(&self.status));
        if title.is_empty() {
            return Err("A game needs a name.".into());
        }
        if status.is_empty() {
            return Err("Pick how far you are first.".into());
        }
        let mut game = json!({"title": title.chars().take(200).collect::<String>(), "status": status});
        if steam > 0 {
            game["steamAppid"] = json!(steam);
        }
        let mut mine = json!({"status": status});
        if let Some(s) = self.score {
            mine["score"] = json!(s);
        }
        if self.fav {
            mine["favorite"] = json!(true);
        }
        Ok((game, mine))
    }
}
/// Puts a game that is only on this PC into the tracker too, the way the player said.
pub fn add(app: &AppHandle, id: &str, how: Entering) -> Result<(), String> {
    let st = app.state::<Store>();
    let key = st.key.lock().unwrap().clone().ok_or("Link this PC to your tracker first.")?;
    let steam = crate::shown(&st.data.lock().unwrap()).into_iter().find(|g| g.id == id).ok_or("That game isn't in the list any more.")?.steam_id;
    let (game, mine) = how.bodies(steam)?;
    let v = call("POST", "/games", Some(&key), Some(game), 40)?;
    let n = v["gameId"].as_u64().ok_or("Your tracker didn't answer as expected.")? as u32;
    {
        let mut d = st.data.lock().unwrap();
        if d.games.iter().any(|g| g.site == n && g.src != "Tracker" && g.id != id) {
            return Err("Your tracker already has this game, tied to another copy on this PC.".into());
        }
        d.bases.remove(id);
        if let Some(g) = d.games.iter_mut().find(|g| g.id == id) {
            g.site = n;
            g.status = how.status.clone();
            g.score = how.score;
            g.fav = how.fav;
        }
    }
    // a game the website had already would keep its old progress otherwise
    let told = call("PUT", &format!("/library/{n}"), Some(&key), Some(mine), 30);
    sync(&st)?;
    told?;
    // only now it's clear whether the website had a start date
    let known = st.data.lock().unwrap().games.iter().find(|g| g.site == n).map(|g| g.started.clone()).unwrap_or_default();
    let dated = how.start(&known).map(|day| {
        call("PUT", &format!("/library/{n}"), Some(&key), Some(json!({"startedAt": day})), 30)?;
        if let Some(g) = st.data.lock().unwrap().games.iter_mut().find(|g| g.site == n) {
            g.started = day.into();
        }
        st.save();
        Ok::<(), String>(())
    });
    let app = app.clone();
    std::thread::spawn(move || {
        // prices and details take the website a while
        let _ = call("POST", &format!("/games/{n}/refresh"), Some(&key), None, 290);
        app.state::<Store>().poke(0);
    });
    match dated {
        Some(Err(_)) => Err("It's in your tracker, but the start date couldn't be saved. You can set it with Edit.".into()),
        _ => Ok(()),
    }
}

/// Waits until there is something to sync. It never polls, so the website's database can sleep.
pub fn run(app: AppHandle, rx: std::sync::mpsc::Receiver<u64>) {
    let st = app.state::<Store>();
    let mut due: Option<Instant> = None;
    let mut wait = 120;
    loop {
        let got = match due {
            None => match rx.recv() {
                Ok(s) => Some(s),
                Err(_) => return,
            },
            Some(d) => rx.recv_timeout(d.saturating_duration_since(Instant::now())).ok(),
        };
        if let Some(s) = got {
            due = Some(Instant::now() + Duration::from_secs(s));
            continue;
        }
        due = None;
        if st.key.lock().unwrap().is_none() {
            continue;
        }
        let _ = app.emit("changed", ());
        match sync(&st) {
            Ok(()) => {
                wait = 120;
                if st.data.lock().unwrap().settings.online {
                    crate::fetch(&st);
                    st.save();
                }
            }
            Err(e) if e == UNLINKED => {}
            Err(_) => {
                due = Some(Instant::now() + Duration::from_secs(wait));
                wait = (wait * 2).min(3600);
            }
        }
        let _ = app.emit("changed", ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, title: &str, steam: u32) -> Game {
        Game { id: id.into(), title: title.into(), src: "Steam".into(), installed: true, steam_id: steam, ..Default::default() }
    }
    fn entry(n: u32, title: &str, steam: u32) -> Entry {
        Entry { game_id: n, title: title.into(), steam_appid: (steam > 0).then_some(steam), status: "ongoing".into(), platforms: vec!["pc".into()], ..Default::default() }
    }
    fn data(games: Vec<Game>) -> Data {
        Data { games, ..Default::default() }
    }

    #[test]
    fn first_sync_takes_the_websites_values_and_sends_what_it_lacks() {
        let mut g = game("steam:7", "Hades", 7);
        g.note = "from the pc".into();
        g.score = Some(6.0);
        g.store_min = 125;
        let mut d = data(vec![g]);
        let e = Entry { score: Some(9.0), status: "finished".into(), ..entry(1, "HADES", 7) };
        let p = reconcile(&mut d, &[e]);
        assert_eq!((d.games.len(), d.games[0].site, d.games[0].score, d.games[0].status.as_str()), (1, 1, Some(9.0), "Finished"));
        assert_eq!(p.games, vec![json!({"gameId": 1, "notes": "from the pc", "hours": 2.0})]);
    }

    #[test]
    fn a_change_here_is_sent_until_it_arrives_and_only_then() {
        let mut d = data(vec![game("steam:7", "Hades", 7)]);
        let e = entry(1, "Hades", 7);
        let p = reconcile(&mut d, &[e.clone()]);
        done(&mut d, p);
        d.games[0].score = Some(8.5);
        for _ in 0..2 {
            // the first try never reached the website
            assert_eq!(reconcile(&mut d, &[e.clone()]).games, vec![json!({"gameId": 1, "score": 8.5})]);
        }
        let p = reconcile(&mut d, &[e.clone()]);
        done(&mut d, p);
        let e = Entry { score: Some(8.5), ..e };
        assert!(reconcile(&mut d, &[e.clone()]).games.is_empty());
        // now it changes there, or is cleared there
        reconcile(&mut d, &[Entry { score: None, ..e }]);
        assert_eq!(d.games[0].score, None);
    }

    #[test]
    fn notes_written_on_both_sides_are_both_kept() {
        assert_eq!(pick_note(Some(&"a".into()), "b", "c"), "c\n\nb");
        assert_eq!(pick_note(Some(&"a".into()), "a", "c"), "c");
        assert_eq!(pick_note(Some(&"a".into()), "", "a"), "");
        assert_eq!(pick_note(None, "b", "c"), "c\n\nb");
        assert_eq!(pick_note(None, "", "c"), "c");
    }

    #[test]
    fn paused_stays_while_the_website_says_playing() {
        let mut d = data(vec![game("steam:7", "Hades", 7)]);
        let e = entry(1, "Hades", 7);
        reconcile(&mut d, &[e.clone()]);
        d.games[0].status = "Paused".into();
        assert!(reconcile(&mut d, &[e.clone()]).games.is_empty());
        assert_eq!(d.games[0].status, "Paused");
        reconcile(&mut d, &[Entry { status: "finished".into(), ..e }]);
        assert_eq!(d.games[0].status, "Finished");
    }

    #[test]
    fn website_games_stand_in_until_the_real_one_is_installed() {
        let mut d = data(vec![]);
        let e = Entry { score: Some(7.0), ..entry(3, "Celeste", 50) };
        reconcile(&mut d, &[e.clone()]);
        assert_eq!((d.games[0].id.as_str(), d.games[0].installed, d.games[0].launch.as_str()), ("site:3", false, "steam://install/50"));
        d.games[0].note = "typed while offline".into();
        d.games.insert(0, game("steam:50", "Celeste", 50));
        let p = reconcile(&mut d, &[e]);
        assert_eq!(d.games.len(), 1);
        assert_eq!((d.games[0].id.as_str(), d.games[0].score, d.games[0].note.as_str()), ("steam:50", Some(7.0), "typed while offline"));
        assert_eq!(p.games, vec![json!({"gameId": 3, "notes": "typed while offline"})]);
    }

    #[test]
    fn a_stand_in_next_to_the_linked_real_game_is_merged() {
        let mut real = game("own:slormancer", "The Slormancer", 0);
        real.site = 12;
        let mut double = game("site:12", "The Slormancer", 0);
        (double.src, double.site, double.installed, double.note) = ("Tracker".into(), 12, false, "kept".into());
        for l in [vec![real.clone(), double.clone()], vec![double, real]] {
            let mut d = data(l);
            reconcile(&mut d, &[entry(12, "The Slormancer", 0)]);
            assert_eq!((d.games.len(), d.games[0].id.as_str(), d.games[0].note.as_str(), d.games[0].site), (1, "own:slormancer", "kept", 12));
        }
    }

    #[test]
    fn same_name_with_another_store_number_is_another_game() {
        let mut d = data(vec![game("steam:1", "Prey", 1)]);
        reconcile(&mut d, &[entry(9, "Prey", 2)]);
        assert_eq!((d.games.len(), d.games[0].site), (2, 0));
    }

    #[test]
    fn a_game_goes_in_the_way_the_player_said() {
        let e = Entering { title: " Hades ".into(), status: "Paused".into(), score: Some(8.5), fav: false, today: "2026-12-27".into() };
        let (game, mine) = e.bodies(7).unwrap();
        assert_eq!(game, json!({"title": "Hades", "status": to_site("Paused"), "steamAppid": 7}));
        assert_eq!(mine, json!({"status": to_site("Paused"), "score": 8.5}));
        assert!(Entering { status: String::new(), ..e.clone() }.bodies(0).is_err() && Entering { title: " ".into(), ..e }.bodies(0).is_err());
        for s in ["Playing", "Live", "Endless", "Paused", "Finished", "Planned", "Watching", "Abandoned"] {
            assert!(!to_site(s).is_empty(), "{s}");
        }
    }

    #[test]
    fn only_a_game_added_as_playing_starts_today() {
        let e = |s: &str| Entering { title: "Hades".into(), status: s.into(), score: None, fav: false, today: "2026-12-27".into() };
        assert_eq!(e("Playing").start(""), Some("2026-12-27"));
        assert_eq!(e("Playing").start("2025-03-04"), None);
        for s in ["Live", "Endless", "Paused", "Finished", "Planned", "Watching", "Abandoned"] {
            assert_eq!(e(s).start(""), None, "{s}");
        }
        assert_eq!(Entering { today: String::new(), ..e("Playing") }.start(""), None);
    }

    #[test]
    fn a_game_can_be_finished_in_just_a_year() {
        let mut d = data(vec![game("steam:7", "Hades", 7)]);
        let e = Entry { finished_at: Some("2024-01-01".into()), finished_precision: Some("year".into()), ..entry(1, "Hades", 7) };
        reconcile(&mut d, &[e.clone()]);
        assert_eq!(d.games[0].finished, "2024");
        reconcile(&mut d, &[Entry { finished_precision: Some("day".into()), ..e }]);
        assert_eq!(d.games[0].finished, "2024-01-01");
        let send = |v: Value| Value::Object(for_site(v.as_object().unwrap().clone()));
        assert_eq!(send(json!({"finishedAt": "2023", "status": "Finished"})), json!({"finishedAt": "2023-01-01", "finishedPrecision": "year", "status": "finished"}));
        assert_eq!(send(json!({"finishedAt": "2023-05-06"})), json!({"finishedAt": "2023-05-06"}));
        assert_eq!(send(json!({"finishedAt": null})), json!({"finishedAt": null}));
    }

    #[test]
    fn endless_goes_both_ways() {
        // it was Live as far as Phoenix knew
        let mut d = data(vec![game("steam:7", "Factorio", 7)]);
        let e = |s: &str| Entry { status: s.into(), ..entry(1, "Factorio", 7) };
        reconcile(&mut d, &[e("live")]);
        assert_eq!(d.games[0].status, "Live");
        assert!(reconcile(&mut d, &[e("endless")]).games.is_empty());
        assert_eq!(d.games[0].status, "Endless");
        reconcile(&mut d, &[e("live")]);
        d.games[0].status = "Endless".into();
        assert_eq!(reconcile(&mut d, &[e("live")]).games, vec![json!({"gameId": 1, "status": "endless"})]);
    }

    #[test]
    fn hours_only_go_up_and_sessions_are_sent_once() {
        let mut g = game("steam:7", "Hades", 7);
        g.own_secs = 3 * 3600;
        let mut d = data(vec![g]);
        d.sessions.push(Session { id: "steam:7".into(), start: 1000, secs: 10800, ..Default::default() });
        let e = Entry { hours: Some(12.0), ..entry(1, "Hades", 7) };
        let p = reconcile(&mut d, &[e.clone()]);
        assert!(p.games.is_empty());
        assert_eq!(p.sessions, vec![json!({"gameId": 1, "startedAt": 1000, "seconds": 10800})]);
        assert_eq!(d.games[0].minutes(), 720);
        done(&mut d, p);
        assert!(reconcile(&mut d, &[e]).sessions.is_empty());
    }

    #[test]
    fn hours_typed_in_win_and_new_play_time_goes_on_top() {
        let mut g = game("steam:7", "Hades", 7);
        g.store_min = 3000;
        let mut d = data(vec![g]);
        let e = Entry { hours: Some(50.0), ..entry(1, "Hades", 7) };
        reconcile(&mut d, &[e.clone()]);
        let m = json!({"hours": 20.0, "score": 10.0, "gold": true, "status": "Finished", "startedAt": "2026-01-02"});
        apply(&mut d.games[0], m.as_object().unwrap());
        assert_eq!((d.games[0].minutes(), d.games[0].gold, d.games[0].started.as_str()), (1200, true, "2026-01-02"));
        let e = Entry { hours: Some(20.0), score: Some(10.0), gold: true, status: "finished".into(), ..e };
        d.bases.insert("steam:7".into(), Base { status: "finished".into(), score: Some(10.0), ..Default::default() });
        assert!(reconcile(&mut d, &[e.clone()]).games.is_empty());
        // an hour more in Steam
        d.games[0].store_min = 3060;
        assert_eq!(reconcile(&mut d, &[e.clone()]).games, vec![json!({"gameId": 1, "hours": 21.0})]);
        // lowered on the website instead
        let e = Entry { hours: Some(21.0), ..e };
        reconcile(&mut d, &[e.clone()]);
        assert!(reconcile(&mut d, &[Entry { hours: None, ..e }]).games.is_empty());
        assert_eq!(d.games[0].minutes(), 0);
        apply(&mut d.games[0], json!({"score": 9.0, "notes": null}).as_object().unwrap());
        assert!(!d.games[0].gold);
    }

    #[test]
    fn removing_a_game_on_the_website_keeps_the_one_on_this_pc() {
        let mut d = data(vec![game("steam:7", "Hades", 7)]);
        reconcile(&mut d, &[entry(1, "Hades", 7), entry(2, "On PS5", 0)]);
        assert_eq!(d.games.len(), 2);
        d.games[0].note = "mine".into();
        reconcile(&mut d, &[]);
        assert_eq!((d.games.len(), d.games[0].site, d.games[0].note.as_str()), (1, 0, "mine"));
    }

    #[test]
    fn unlinking_keeps_changes_that_were_never_sent() {
        let mut d = data(vec![game("steam:7", "Hades", 7)]);
        let list = [entry(1, "Hades", 7), entry(2, "On PS5", 0), entry(3, "Also on PS5", 0)];
        reconcile(&mut d, &list);
        d.games[0].score = Some(9.0);
        d.games[1].note = "not sent yet".into();
        forget(&mut d);
        assert_eq!(d.games.iter().map(|g| (g.id.as_str(), g.site)).collect::<Vec<_>>(), [("steam:7", 0), ("site:2", 2)]);
        let p = reconcile(&mut d, &list);
        assert_eq!(p.games, vec![json!({"gameId": 1, "score": 9.0}), json!({"gameId": 2, "notes": "not sent yet"})]);
    }

    #[test]
    fn only_the_right_browser_answer_counts() {
        let c = "a".repeat(64);
        assert_eq!(answer(&format!("GET /linked?code={c}&state=ff HTTP/1.1"), "ff"), Some(c.clone()));
        assert_eq!(answer(&format!("GET /linked?code={c}&state=fe HTTP/1.1"), "ff"), None);
        assert_eq!(answer("GET /favicon.ico HTTP/1.1", "ff"), None);
    }

    fn on(size: &str, date: &str, sure: &str, plats: &[(&str, &str, &str)]) -> Entry {
        let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
        Entry { size: some(size), status: "planned".into(), release_date: some(date), release_precision: some(sure), platform_dates: plats.iter().map(|p| PlatDate { platform: p.0.into(), release_date: some(p.1), precision: some(p.2) }).collect(), platforms: plats.iter().map(|p| p.0.into()).collect(), ..Default::default() }
    }

    #[test]
    fn launches_follow_the_websites_calendar() {
        let t = day("2026-12-22").unwrap();
        let look = |e: Entry| { let (l, b) = launches(&e, t); (l.iter().map(|l| (ymd(l.day), l.plats.join("+"), l.later)).collect::<Vec<_>>(), b.map(|b| b.text)) };
        // a day apart is one launch, months apart is a later one
        assert_eq!(look(on("aaa", "2026-05-26", "day", &[("pc", "2026-05-26", "day"), ("switch2", "2027-03-18", "day"), ("xbox", "2026-05-27", "day")])), (vec![((2026, 5, 26), "pc+xbox".into(), false), ((2027, 3, 18), "switch2".into(), true)], None));
        assert_eq!(look(on("indie", "2027-01-01", "quarter", &[("pc", "2027-01-01", "quarter"), ("ps5", "2027-03-31", "day")])), (vec![], Some("Q1 2027".into())));
        assert_eq!(look(on("aaa", "2027-12-31", "day", &[("switch2", "2027-12-31", "day")])).1, Some("2027".into()));
        assert_eq!(look(on("aa", "", "tba", &[("pc", "", "tba")])).1, Some("No date yet".into()));
        assert_eq!(look(on("aa", "2020-03-06", "day", &[("xbox", "", "day")])).0.len(), 1);
        // before the website sends platform dates, the main date is used
        let old = Entry { platform_dates: vec![], release_precision: None, ..on("", "2026-12-08", "day", &[("pc", "2026-12-08", "day")]) };
        let vague = Entry { release_precision: None, platform_dates: vec![], ..on("", "2027-01-01", "day", &[]) };
        assert_eq!(look(vague), (vec![], Some("2027".into())));
        assert_eq!(look(old).0, vec![((2026, 12, 8), "pc".into(), false)]);
    }

    #[test]
    fn dates_and_the_key_survive_the_round_trip() {
        assert_eq!((day("1970-01-01"), day("2026-12-22"), day("bad")), (Some(0), Some(20_809), None));
        assert!((-200_000..200_000).all(|d| { let (y, m, n) = ymd(d); (1..=12).contains(&m) && (1..=31).contains(&n) && days(y, m, n) == d }));
        let locked = pc::lock(b"phx_secret").unwrap();
        assert!(!locked.windows(6).any(|w| w == b"secret"));
        assert_eq!(pc::unlock(&locked).unwrap(), b"phx_secret");
    }
}

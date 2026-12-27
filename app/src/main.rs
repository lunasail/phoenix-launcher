#![cfg_attr(not(test), windows_subsystem = "windows")]
mod album;
mod clock;
mod craft;
mod deeds;
mod edge;
mod gone;
mod guide;
mod live;
mod marks;
mod mode;
mod near;
mod online;
mod pc;
mod perf;
mod pulse;
mod ready;
mod scan;
mod specs;
mod tracker;
mod update;
mod voice;

use serde::{Deserialize, Serialize};
use shared::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

pub fn unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Everything kept on disk, in one small file.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    settings: Settings,
    games: Vec<Game>,
    infos: HashMap<u32, (i64, Info)>,
    /// Steam store numbers for games from elsewhere, 0 when there is none.
    matches: HashMap<String, u32>,
    sessions: Vec<Session>,
    /// Sessions still running, so a crash or power cut loses a minute at most.
    open: HashMap<String, (i64, u64)>,
    /// Phoenix left for a moment to update while a game ran: when, and the game whose clock was paused by hand
    carry: Option<(i64, Option<String>)>,
    /// What the website and this PC last agreed on, per game.
    bases: HashMap<String, tracker::Base>,
    /// Facts from the website, by its game number.
    cards: HashMap<u32, Info>,
    synced: i64,
    sync_error: String,
    /// Goes up when the store is asked for more than before, so old answers are fetched again
    facts: u32,
    /// Folders measured here: when, and how many bytes
    sizes: HashMap<String, (i64, u64)>,
    /// Pictures taken out of the album
    album_off: HashSet<String>,
    /// What a running game's mode changed
    undo: Option<mode::Undo>,
    /// Where the guide's window was, and how big
    guide_at: Option<(f64, f64, f64, f64)>,
    /// The colours of games: the picture they came from, and the colour
    hues: HashMap<String, (String, String)>,
    /// Descriptions from Wikipedia for games the store doesn't have, by plain title. Empty when there is none.
    stories: HashMap<String, (i64, String)>,
    tag_names: HashMap<u32, String>,
    /// Prism's hours and Phoenix's are added up for Minecraft now, and hours typed in before know that
    summed: bool,
    /// What planned games ask of a PC: when it was read, the minimum and the recommended
    reqs: HashMap<u32, (i64, Wants, Wants)>,
}
type Wants = Vec<(String, String)>;

struct Store {
    data: Mutex<Data>,
    now: Mutex<Option<Now>>,
    scanning: AtomicBool,
    details: Mutex<HashMap<u32, Details>>,
    pc: Pc,
    file: PathBuf,
    key: Mutex<Option<String>>,
    /// Counts link attempts, so a new one or a cancel ends the old one.
    linking: AtomicU32,
    asking: AtomicBool,
    syncing: Mutex<()>,
    ask: Mutex<std::sync::mpsc::Sender<u64>>,
    edge: edge::Edge,
    album: Mutex<Vec<album::Pic>>,
    shots: Mutex<std::sync::mpsc::Sender<album::Job>>,
    /// Small copies of screenshots
    cache: PathBuf,
    rare: Mutex<HashMap<u32, HashMap<String, f32>>>,
    /// Logos and icons were looked for since Phoenix started
    marked: Mutex<HashSet<char>>,
    /// Held while a game mode is being set or put back
    moding: Mutex<()>,
    /// When friends were asked for, and who they are
    friends: Mutex<(i64, Friends)>,
    sky: Mutex<(i64, Option<(f64, f64)>, Option<Sky>)>,
    update: Mutex<Upgrade>,
    updating: Mutex<()>,
    sheet: Mutex<Option<update::Sheet>>,
    /// A picture is being looked at for its colour
    tinting: AtomicBool,
    pulses: Mutex<HashMap<String, (i64, Pulse)>>,
    /// Games being uninstalled, and since when
    leaving: Mutex<HashMap<String, i64>>,
}
impl Store {
    /// Sync in this many seconds, counted from the latest call.
    fn poke(&self, secs: u64) {
        let _ = self.ask.lock().unwrap().send(secs);
    }
    fn save(&self) {
        let Ok(d) = self.data.lock() else { return };
        let Ok(s) = serde_json::to_vec(&*d) else { return };
        let tmp = self.file.with_extension("tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &self.file);
        }
    }
}

/// Puts a fresh scan into the saved list without losing what the player added.
/// A game known only by its folder can turn out to be a store's. All that was kept for it moves along, unless it's running right now: then that waits for the next look.
fn hand_over(d: &mut Data, found: &mut Vec<Game>, now: Option<&str>) {
    let known: HashSet<String> = d.games.iter().map(|g| g.id.clone()).collect();
    let moves: Vec<(String, String)> = found
        .iter()
        .filter(|n| n.src != "Your own" && !n.dir.is_empty() && !known.contains(&n.id))
        .filter_map(|n| Some((d.games.iter().find(|g| g.src == "Your own" && !g.manual && g.dir.eq_ignore_ascii_case(&n.dir))?.id.clone(), n.id.clone())))
        .collect();
    for (old, new) in moves {
        if now == Some(old.as_str()) || d.open.contains_key(&old) {
            let g = d.games.iter().find(|g| g.id == old).cloned();
            found.retain(|n| n.id != new);
            found.extend(g);
            continue;
        }
        d.games.iter_mut().filter(|g| g.id == old).for_each(|g| g.id = new.clone());
        d.sessions.iter_mut().filter(|s| s.id == old).for_each(|s| s.id = new.clone());
        if let Some(x) = d.matches.remove(&old) {
            d.matches.insert(new.clone(), x);
        }
        if let Some(x) = d.sizes.remove(&old) {
            d.sizes.insert(new.clone(), x);
        }
        if let Some(x) = d.bases.remove(&old) {
            d.bases.insert(new.clone(), x);
        }
        if let Some(x) = d.hues.remove(&old) {
            d.hues.insert(new, x);
        }
    }
}

fn merge(old: Vec<Game>, found: Vec<Game>, s: &Settings) -> Vec<Game> {
    let mut o: HashMap<String, Game> = old.into_iter().map(|g| (g.id.clone(), g)).collect();
    let mut out: Vec<Game> = found
        .into_iter()
        .map(|mut n| {
            if let Some(g) = o.remove(&n.id) {
                n.status = g.status;
                n.score = g.score;
                n.note = g.note;
                n.fav = g.fav;
                n.idle = g.idle;
                n.hidden = g.hidden;
                n.own_secs = g.own_secs;
                n.last = n.last.max(g.last);
                n.manual = g.manual;
                n.site = g.site;
                n.slug = g.slug;
                n.site_min = g.site_min;
                n.plats = g.plats;
                n.size = g.size;
                n.active = g.active;
                n.launches = g.launches;
                n.tbc = g.tbc;
                n.gold = g.gold;
                n.times = g.times;
                n.started = g.started;
                n.finished = g.finished;
                n.main_h = g.main_h;
                n.critic = g.critic;
                n.series = g.series;
                n.own_genre = g.own_genre;
                n.own_art = g.own_art;
                n.fix = g.fix;
                n.mode = g.mode;
                n.guide = g.guide;
                n.branch = g.branch;
                n.pin = g.pin;
                n.reset = g.reset;
                n.season = g.season;
                if n.steam_id == 0 {
                    n.steam_id = g.steam_id;
                }
                if g.manual {
                    n.title = g.title;
                }
            }
            n
        })
        .collect();
    for mut g in o.into_values() {
        let on = match g.src.as_str() {
            "Steam" => s.steam,
            "Epic" => s.epic,
            "Xbox" => s.xbox,
            _ => true,
        };
        if on {
            g.installed = g.manual && std::path::Path::new(&g.exe).exists();
        }
        let kept = g.manual || g.own_secs > 0 || g.store_min > 0 || g.score.is_some() || !g.note.is_empty() || g.fav || g.fix.is_some() || g.site > 0 || !g.status.is_empty() || !g.guide.is_empty() || !g.branch.is_empty() || g.pin;
        if kept || !on {
            out.push(g);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn shown(d: &Data) -> Vec<Game> {
    let s = &d.settings;
    d.games
        .iter()
        .filter(|g| match g.src.as_str() {
            "Steam" => s.steam,
            "Epic" => s.epic,
            "Xbox" => s.xbox,
            _ => true,
        })
        .filter_map(|g| {
            let mut g = g.clone();
            let id = if g.steam_id > 0 { g.steam_id } else { d.matches.get(&g.id).copied().unwrap_or(0) };
            g.steam_id = id;
            g.info = d.infos.get(&id).map(|x| Info { tags: vec![], ..x.1.clone() }).or_else(|| d.cards.get(&g.site).cloned());
            if let Some(i) = &g.info {
                if g.src == "Steam" {
                    // demos, tools and soundtracks aren't games to track
                    if !matches!(i.kind, 0 | 2) && !g.manual && g.site == 0 {
                        return None;
                    }
                    if !i.title.is_empty() {
                        g.title = i.title.clone();
                    }
                }
            }
            // what the tracker says wins, so an edit there or here shows
            if let (Some(c), Some(i)) = (d.cards.get(&g.site).filter(|_| g.site > 0), &mut g.info) {
                for (to, from) in [(&mut i.title, &c.title), (&mut i.desc, &c.desc), (&mut i.dev, &c.dev), (&mut i.publ, &c.publ), (&mut i.cover, &c.cover)] {
                    if !from.is_empty() {
                        to.clone_from(from)
                    }
                }
                if g.own_genre || i.genre.is_empty() || i.genre == "Other" {
                    i.genre.clone_from(&c.genre);
                }
                if g.own_art || i.hero.is_empty() {
                    i.hero.clone_from(&c.hero);
                }
                if c.release > 0 {
                    i.release = c.release;
                }
                g.title.clone_from(&i.title);
            }
            // League of Legends and others aren't on Steam, so the store has no words for them
            if g.info.as_ref().is_none_or(|i| i.desc.is_empty()) {
                if let Some((_, t)) = d.stories.get(&online::plain(&g.title)).filter(|t| !t.1.is_empty()) {
                    let i = g.info.get_or_insert_with(|| Info { title: g.title.clone(), ..Default::default() });
                    i.desc.clone_from(t);
                    i.wiki = true;
                    if !g.own_genre && (i.genre.is_empty() || i.genre == "Other") {
                        i.genre = online::told_genre(t).into();
                    }
                }
            }
            g.disk = match (g.installed, g.disk) {
                (false, _) => 0,
                (_, 0) => d.sizes.get(&g.id).map(|x| x.1).unwrap_or(0),
                (_, n) => n,
            };
            (!g.title.is_empty()).then_some(g)
        })
        .collect()
}

fn scan_now(app: AppHandle) {
    let st = app.state::<Store>();
    if st.scanning.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        let _ = app.emit("changed", ());
        let s = st.data.lock().unwrap().settings.clone();
        let mut found = scan::all(&s);
        if let Some(g) = craft::home_game(&app) {
            // its launcher only opens the packs, so it isn't a second game
            found.retain(|g| !matches!(g.title.as_str(), "Minecraft Launcher" | "Minecraft: Java Edition"));
            found.push(g);
        }
        {
            let now = st.now.lock().unwrap().as_ref().map(|n| n.id.clone());
            let mut d = st.data.lock().unwrap();
            hand_over(&mut d, &mut found, now.as_deref());
            let old = std::mem::take(&mut d.games);
            d.games = merge(old, found, &s);
        }
        // show the list right away, art and genres follow
        let _ = app.emit("changed", ());
        if s.online {
            fetch(&st);
            let _ = app.emit("changed", ());
            look_up(&st);
            tell(&app);
        }
        st.save();
        st.poke(0);
        st.scanning.store(false, SeqCst);
        let _ = app.emit("changed", ());
        measure(&app);
    });
}

/// Steam and Epic say how big their games are. The other folders are added up here, once a week, never while a game runs.
fn measure(app: &AppHandle) {
    let st = app.state::<Store>();
    let todo: Vec<(String, String)> = {
        let mut d = st.data.lock().unwrap();
        let old = unix() - 7 * 86400;
        let here: HashMap<String, String> = d.games.iter().filter(|g| g.installed && g.disk == 0 && !g.dir.is_empty()).map(|g| (g.id.clone(), g.dir.clone())).collect();
        d.sizes.retain(|id, _| here.contains_key(id));
        here.into_iter().filter(|(id, _)| d.sizes.get(id).is_none_or(|x| x.0 < old)).collect()
    };
    if todo.is_empty() {
        return;
    }
    pc::background(true);
    for (id, dir) in todo {
        if st.now.lock().unwrap().is_some() {
            break;
        }
        let n = scan::weigh(std::path::Path::new(&dir));
        st.data.lock().unwrap().sizes.insert(id, (unix(), n));
    }
    pc::background(false);
    st.save();
    let _ = app.emit("changed", ());
}

/// Names, art and genres from the Steam store, asked for once a week at most.
fn look_up(st: &Store) {
    let (games, matches) = {
        let d = st.data.lock().unwrap();
        (d.games.clone(), d.matches.clone())
    };
    let todo: Vec<&Game> = games.iter().filter(|g| !matches!(g.src.as_str(), "Steam" | "Tracker") && g.steam_id == 0 && !matches.contains_key(&g.id)).collect();
    for four in todo.chunks(4) {
        std::thread::scope(|t| {
            for g in four {
                // a failed request is left out so the next scan tries again
                t.spawn(move || {
                    if let Ok(n) = online::find_exact(&g.title) {
                        st.data.lock().unwrap().matches.insert(g.id.clone(), n);
                    }
                });
            }
        });
    }
    fetch(st);
}

/// A few words about games the store knows nothing of, asked for once a month at most. The installed ones come first,
/// and they are asked for slowly, because Wikipedia turns away anyone in a hurry.
fn tell(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        let todo: Vec<String> = {
            let d = st.data.lock().unwrap();
            let old = unix() - 30 * 86400;
            let bare = |g: &Game| !g.hidden && (g.installed || g.site > 0) && g.info.as_ref().is_none_or(|i| i.desc.is_empty());
            let mut l: Vec<Game> = shown(&d).into_iter().filter(bare).filter(|g| d.stories.get(&online::plain(&g.title)).is_none_or(|x| x.0 < old)).collect();
            l.sort_by_key(|g| (!g.installed, std::cmp::Reverse(g.last)));
            l.into_iter().map(|g| g.title).take(60).collect()
        };
        let (mut n, mut no) = (0, 0);
        for t in &todo {
            // the first few at once, then one every seven seconds
            if n >= 5 {
                std::thread::sleep(Duration::from_secs(7));
            }
            n += 1;
            let mut got = online::story(t);
            if got.is_err() && no < 3 {
                no += 1;
                std::thread::sleep(Duration::from_secs(61));
                got = online::story(t);
            }
            let Ok(x) = got else { break };
            let any = !x.is_empty();
            st.data.lock().unwrap().stories.insert(online::plain(t), (unix(), x));
            if any {
                let _ = app.emit("changed", ());
            }
        }
        if n > 0 {
            st.save();
        }
        BUSY.store(false, Ordering::Release);
    });
}

fn fetch(st: &Store) {
    let ids: Vec<u32> = {
        let d = st.data.lock().unwrap();
        let old = unix() - 7 * 86400;
        let mut v: Vec<u32> = d.games.iter().map(|g| if g.steam_id > 0 { g.steam_id } else { d.matches.get(&g.id).copied().unwrap_or(0) }).filter(|i| *i > 0 && d.infos.get(i).is_none_or(|x| x.0 < old)).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    for c in ids.chunks(50) {
        if let Ok(list) = online::infos(c) {
            let mut d = st.data.lock().unwrap();
            for i in list {
                d.infos.insert(i.steam_id, (unix(), i));
            }
        }
    }
}

/// Turns a finished run into a saved session. Very short runs are dropped.
fn close_session(d: &mut Data, id: &str, start: i64, secs: u64, end: i64, ran: (f32, f32, u32, u32)) {
    d.open.remove(id);
    if secs < d.settings.mini as u64 * 60 || secs == 0 {
        return;
    }
    d.sessions.push(Session { id: id.into(), start, secs, sent: false, end, fps: ran.0, low: ran.1, temp: ran.2, hot: ran.3, driver: specs::driver_now() });
    if let Some(g) = d.games.iter_mut().find(|g| g.id == id) {
        g.own_secs += secs;
        g.last = g.last.max(start + secs as i64);
    }
}

/// Hours typed in for Minecraft count from what was seen then. That was the larger of two numbers once, and is their sum now.
fn add_up(d: &mut Data) {
    if !std::mem::replace(&mut d.summed, true) {
        for g in d.games.iter_mut().filter(|g| g.src == "Minecraft") {
            let more = g.seen() - g.store_min.max(g.own_secs / 60);
            if let Some(f) = &mut g.fix {
                f.1 += more;
            }
        }
    }
}

/// Closes what was still running when Phoenix left. After an update in the middle of a game nothing is closed:
/// its clock goes on, and what comes back is the game whose clock was paused by hand.
fn come_back(d: &mut Data, t: i64) -> Option<String> {
    if let Some((_, held)) = d.carry.take().filter(|c| (0..300).contains(&(t - c.0))) {
        return held;
    }
    for (id, (start, secs)) in std::mem::take(&mut d.open) {
        close_session(d, &id, start, secs, 0, Default::default());
    }
    None
}

struct Run {
    clock: clock::Clock,
    start: i64,
    gone: u32,
    /// Its game mode was looked at
    moded: bool,
    ran: perf::Tally,
}

/// Sets up this PC for a game, if the player asked for that.
fn mode_on(app: &AppHandle, id: &str) {
    let st = app.state::<Store>();
    let _one = st.moding.lock().unwrap();
    let (m, old) = {
        let mut d = st.data.lock().unwrap();
        let Some(m) = d.games.iter().find(|g| g.id == id && g.installed && !g.dir.is_empty()).map(|g| g.mode.clone()).filter(Mode::on) else { return };
        if let Some(u) = d.undo.as_mut().filter(|u| u.game == id) {
            u.at = unix();
            return;
        }
        (m, d.undo.take())
    };
    if let Some(u) = old {
        mode::end(&u);
    }
    let mut u = mode::Undo { game: id.into(), at: unix(), ..Default::default() };
    st.data.lock().unwrap().undo = Some(u.clone());
    mode::begin(&m, &mut u);
    st.data.lock().unwrap().undo = Some(u);
    st.save();
    let _ = app.emit("changed", ());
    if m.close.is_empty() {
        return;
    }
    // programs take a while to close, the game doesn't wait for them
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        let _one = st.moding.lock().unwrap();
        for (exe, _) in &m.close {
            let mine = |d: &Data| d.undo.as_ref().is_some_and(|u| u.game == id);
            if !mine(&st.data.lock().unwrap()) {
                return;
            }
            if let Some(a) = mode::close(exe) {
                if let Some(u) = &mut st.data.lock().unwrap().undo {
                    u.apps.push(a);
                }
                st.save();
            }
        }
    });
}
/// Puts everything back. The lock makes it wait for programs that are still closing.
fn mode_off(app: &AppHandle, id: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        let _one = st.moding.lock().unwrap();
        let u = st.data.lock().unwrap().undo.take_if(|u| u.game == id);
        if let Some(u) = u {
            mode::end(&u);
            st.save();
            let _ = app.emit("changed", ());
        }
    });
}

fn play_clock(app: AppHandle) {
    let st = app.state::<Store>();
    let mut procs = clock::Procs::default();
    // a game that ran during an update goes on where it was, and one that was closed meanwhile ends like any other
    let mut runs: HashMap<String, Run> = st.data.lock().unwrap().open.iter().map(|(id, (start, secs))| (id.clone(), Run { clock: clock::Clock::from(*secs), start: *start, gone: 0, moded: true, ran: Default::default() })).collect();
    let mut javas = HashMap::new();
    let least = st.data.lock().unwrap().settings.mini as u64 * 60;
    let mut times = craft::left(&app, runs.contains_key(craft::MINE), least);
    let mut pack = times.iter().max_by_key(|t| t.1.0).map(|t| t.0.clone());
    let mut last = Instant::now();
    let mut n = 0u32;
    // open only while a game runs: None wasn't tried yet
    let mut ear: Option<Option<perf::Ear>> = None;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        // a long gap means the PC slept, which isn't play time
        let dt = last.elapsed().as_secs_f64().min(3.0);
        last = Instant::now();
        n = n.wrapping_add(1);
        let undo;
        let (games, set): (Vec<(String, String, Option<u32>)>, Settings) = {
            let d = st.data.lock().unwrap();
            undo = d.undo.as_ref().map(|u| (u.game.clone(), u.at));
            (d.games.iter().filter(|g| g.installed && !g.dir.is_empty()).map(|g| (g.id.clone(), g.dir.to_lowercase(), g.idle)).collect(), d.settings.clone())
        };
        let list = procs.list();
        let front = clock::front_pid();
        let idle = procs.idle_for(set.pad);
        let held = st.edge.held.lock().unwrap().clone();
        let mut seen: HashMap<&str, (bool, Vec<u32>)> = HashMap::new();
        for (pid, path) in &list {
            if let Some(g) = games.iter().filter(|g| clock::inside(path, &g.1)).max_by_key(|g| g.1.len()) {
                let s = seen.entry(&g.0).or_default();
                s.0 |= *pid == front;
                s.1.push(*pid);
            }
        }
        let packs = craft::find_running(&app, &list, &mut javas);
        for (pid, _) in &packs {
            let s = seen.entry(craft::MINE).or_default();
            s.0 |= *pid == front;
            s.1.push(*pid);
        }
        pack = craft::turn(&packs, front, pack);
        // the game in front is the one to show, otherwise the one started last
        let mut now: Option<((bool, i64, String), Now)> = None;
        let mut ended = false;
        if set.perf && seen.keys().any(|id| runs.get(*id).is_some_and(|r| r.clock.secs >= 1.0)) {
            let all: Vec<u32> = seen.values().flat_map(|s| s.1.iter().copied()).collect();
            perf::watch(&all);
            ear.get_or_insert_with(|| perf::Ear::open("PhoenixFrames").inspect(|e| e.listen()));
        } else if ear.take().is_some() {
            perf::watch(&[]);
        }
        let heat = (set.perf && n % 5 == 0 && ear.is_some()).then(perf::gpu).flatten();
        for (id, (is_front, pids)) in &seen {
            let limit = games.iter().find(|g| g.0 == *id).and_then(|g| g.2).unwrap_or(set.idle);
            let r = runs.entry(id.to_string()).or_insert_with(|| Run { clock: Default::default(), start: unix(), gone: 0, moded: false, ran: Default::default() });
            r.gone = 0;
            let was = r.clock.secs;
            // a clock paused by hand waits for a hand
            let state = if held.as_deref() == Some(*id) { "held" } else { r.clock.tick(dt, *is_front || !set.front, idle, (limit > 0).then_some(limit as f64 * 60.0)) };
            // what Minecraft's clock gains or gives back belongs to one pack
            if let Some(p) = pack.as_ref().filter(|_| *id == craft::MINE) {
                let t = times.entry(p.clone()).or_insert_with(|| (unix(), 0.0));
                t.1 = (t.1 + r.clock.secs - was).max(0.0);
            }
            if ear.is_some() {
                perf::take(pids, &mut r.ran, if matches!(ear, Some(Some(_))) { dt } else { 0.0 }, state == "on");
                if let (Some(t), "on") = (heat, state) {
                    r.ran.warm(t);
                }
            }
            // launchers that idle in the background stay quiet until time has really counted
            if r.clock.secs >= 1.0 && !r.moded {
                r.moded = true;
                // started from somewhere else, so its mode isn't on yet
                if undo.as_ref().is_none_or(|u| u.0 != *id) {
                    let (app, id) = (app.clone(), id.to_string());
                    std::thread::spawn(move || mode_on(&app, &id));
                }
            }
            let order = (*is_front, r.start, id.to_string());
            if r.clock.secs >= 1.0 && now.as_ref().is_none_or(|x| order > x.0) {
                now = Some((order, Now { id: id.to_string(), secs: r.clock.secs as u64, state: state.into() }));
            }
        }
        runs.retain(|id, r| {
            if seen.contains_key(id.as_str()) {
                return true;
            }
            r.gone += 1;
            // games that restart themselves get a few seconds of grace
            if r.gone < 8 {
                return true;
            }
            close_session(&mut st.data.lock().unwrap(), id, r.start, r.clock.secs as u64, unix() - r.gone as i64, r.ran.sum());
            if id == craft::MINE {
                pack = None;
                craft::keep_time(&app, std::mem::take(&mut times), r.clock.secs as u64 >= set.mini as u64 * 60);
            }
            mode_off(&app, id.clone());
            st.edge.held.lock().unwrap().take_if(|h| h == id);
            ended = true;
            false
        });
        // a game that never showed up, or wasn't running any more when Phoenix came back
        if let Some((id, _)) = undo.filter(|u| !runs.contains_key(&u.0) && unix() - u.1 > 180) {
            mode_off(&app, id);
        }
        if ended {
            st.save();
            st.poke(1);
            let _ = app.emit("changed", ());
        }
        if !runs.is_empty() {
            st.data.lock().unwrap().open = runs.iter().map(|(k, r)| (k.clone(), (r.start, r.clock.secs as u64))).collect();
            if n % 60 == 0 {
                if runs.contains_key(craft::MINE) {
                    craft::during(&app, &times);
                }
                st.save();
            }
        }
        let now = now.map(|x| x.1);
        let mut cur = st.now.lock().unwrap();
        if *cur != now {
            *cur = now.clone();
            let _ = app.emit("now", now);
        }
    }
}

/// The colour of the game that runs, or was played last. The first time its picture is looked at in the background.
fn hue_of(app: &AppHandle, st: &Store, d: &Data, games: &[Game], now: Option<&Now>) -> String {
    if !d.settings.hue {
        return String::new();
    }
    let Some(g) = now.and_then(|n| games.iter().find(|g| g.id == n.id)).or_else(|| games.iter().filter(|g| !g.hidden && g.last > 0).max_by_key(|g| g.last)) else { return String::new() };
    let Some(pic) = g.info.as_ref().map(|i| if i.cover.is_empty() { &i.hero } else { &i.cover }).filter(|u| u.starts_with("https://")) else { return String::new() };
    if let Some((from, c)) = d.hues.get(&g.id) {
        if from == pic {
            return c.clone();
        }
    }
    if d.settings.online && !st.tinting.swap(true, SeqCst) {
        let (app, id, pic, wide) = (app.clone(), g.id.clone(), pic.clone(), g.info.as_ref().map(|i| i.hero.clone()).unwrap_or_default());
        std::thread::spawn(move || {
            let st = app.state::<Store>();
            // a grey cover says nothing, the wide picture might
            let found = match marks::hue(&pic, &st.cache) {
                Ok(None) if wide != pic && wide.starts_with("https://") => marks::hue(&wide, &st.cache),
                r => r,
            };
            match found {
                Ok(c) => {
                    st.data.lock().unwrap().hues.insert(id, (pic, c.unwrap_or_default()));
                    st.save();
                    st.tinting.store(false, SeqCst);
                    let _ = app.emit("changed", ());
                }
                Err(_) => {
                    // no connection, so not again right away
                    std::thread::sleep(Duration::from_secs(120));
                    st.tinting.store(false, SeqCst);
                }
            }
        });
    }
    String::new()
}

#[tauri::command]
fn snapshot(app: AppHandle, st: State<Store>) -> Snapshot {
    let now = st.now.lock().unwrap().clone();
    let d = st.data.lock().unwrap();
    let games = shown(&d);
    let hue = hue_of(&app, &st, &d, &games, now.as_ref());
    let link = Link {
        on: st.key.lock().unwrap().is_some(),
        asking: st.asking.load(SeqCst),
        busy: st.syncing.try_lock().is_err(),
        last: d.synced,
        error: d.sync_error.clone(),
        games: d.games.iter().filter(|g| g.site > 0).count(),
    };
    Snapshot { link, games, version: update::VERSION.into(), update: st.update.lock().unwrap().clone(), hue, settings: d.settings.clone(), sessions: d.sessions.clone(), now, pc: st.pc.clone(), scanning: st.scanning.load(SeqCst), mode: d.undo.as_ref().map(|u| u.game.clone()).unwrap_or_default(), off_shots: d.album_off.len(), leaving: st.leaving.lock().unwrap().keys().cloned().collect() }
}

#[tauri::command]
fn rescan(app: AppHandle) {
    scan_now(app)
}

#[tauri::command(async)]
fn launch(app: AppHandle, st: State<Store>, id: String) -> Result<(), String> {
    let g = st.data.lock().unwrap().games.iter().find(|g| g.id == id).cloned().ok_or("That game isn't in the list any more.")?;
    if g.src == "Your own" && !g.installed {
        return Err("The game's file is gone. Add it again to fix this.".into());
    }
    if g.src == "Minecraft" {
        edge::goto(app.clone(), st, "packs".into());
        return Ok(());
    }
    if g.launch.is_empty() && g.src != "Riot" {
        return Err("This one isn't on this PC.".into());
    }
    mode_on(&app, &id);
    let dir = if g.src == "Your own" { std::path::Path::new(&g.exe).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default() } else { String::new() };
    if g.src == "Riot" {
        return pc::open(&g.exe, &format!("--launch-product={} --launch-patchline=live", g.launch), "");
    }
    pc::open(&g.launch, "", &dir)
}

#[tauri::command(async)]
fn open_store(steam_id: u32) -> Result<(), String> {
    pc::open(&format!("https://store.steampowered.com/app/{steam_id}"), "", "")
}

/// Opens the browser and waits there for a yes, so the button answers at once.
#[tauri::command]
fn link(app: AppHandle) {
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        st.asking.store(true, SeqCst);
        let _ = app.emit("changed", ());
        match tracker::link(&app) {
            Err(e) if e.is_empty() => return, // cancelled, or a newer try took over
            Err(e) => {
                st.data.lock().unwrap().sync_error = e;
            }
            Ok(()) => {
                st.poke(0);
                show(&app)
            }
        }
        st.asking.store(false, SeqCst);
        let _ = app.emit("changed", ());
    });
}

#[tauri::command]
fn link_cancel(app: AppHandle, st: State<Store>) {
    st.linking.fetch_add(1, SeqCst);
    st.asking.store(false, SeqCst);
    let _ = app.emit("changed", ());
}

#[tauri::command(async)]
fn unlink(app: AppHandle, st: State<Store>) {
    tracker::unlink(&st);
    let _ = app.emit("changed", ());
}

/// The window came to the front, or the player asked for it.
#[tauri::command]
fn sync(st: State<Store>, now: bool) {
    if now || unix() - st.data.lock().unwrap().synced > 120 {
        st.poke(0)
    }
}

#[tauri::command(async)]
fn track(app: AppHandle, id: String, title: String, status: String, score: Option<f32>, fav: bool, today: String) -> Result<(), String> {
    let r = tracker::add(&app, &id, tracker::Entering { title, status, score, fav, today });
    let _ = app.emit("changed", ());
    r
}

/// Web pages only, so nothing here can start a program.
#[tauri::command(async)]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return Err("That isn't a web address.".into());
    }
    pc::open(&url, "", "")
}

#[tauri::command(async)]
fn page(st: State<Store>, id: String) -> Result<serde_json::Value, String> {
    tracker::page(&st, &id)
}

type Fields = serde_json::Map<String, serde_json::Value>;
#[tauri::command(async)]
fn edit(app: AppHandle, st: State<Store>, id: String, mine: Fields, game: Fields) -> Result<(), String> {
    let r = tracker::edit(&st, &id, mine, game);
    let _ = app.emit("changed", ());
    r
}

#[tauri::command(async)]
fn remove(app: AppHandle, st: State<Store>, id: String) -> Result<(), String> {
    let r = tracker::remove(&st, &id);
    let _ = app.emit("changed", ());
    r
}

#[tauri::command(async)]
fn open_tracker(st: State<Store>, id: String) -> Result<(), String> {
    let slug = st.data.lock().unwrap().games.iter().find(|g| g.id == id).map(|g| g.slug.clone()).unwrap_or_default();
    if slug.is_empty() || !slug.chars().all(|c| c.is_alphanumeric() || c == '-') {
        return Err("This game isn't in your tracker.".into());
    }
    pc::open(&format!("{}/game/{slug}", tracker::site()), "", "")
}

#[tauri::command]
fn patch(app: AppHandle, st: State<Store>, id: String, p: Patch) {
    let mut shared = false;
    if let Some(g) = st.data.lock().unwrap().games.iter_mut().find(|g| g.id == id) {
        shared = g.site > 0 && (p.note.is_some() || p.score.is_some() || p.status.is_some() || p.fav.is_some());
        if let Some(v) = p.note {
            g.note = v;
        }
        if let Some(v) = p.score {
            g.score = (v > 0.0).then_some(v.min(10.0));
            g.gold &= g.score == Some(10.0);
        }
        if let Some(v) = p.status {
            g.status = v;
        }
        if let Some(v) = p.fav {
            g.fav = v;
        }
        if let Some(v) = p.idle {
            g.idle = (v >= 0).then_some(v as u32);
        }
        if let Some(v) = p.hidden {
            g.hidden = v;
        }
        if let Some(v) = p.mode {
            g.mode = v;
        }
        if let Some(v) = p.guide {
            g.guide = if v.is_empty() || guide::image(&v).is_some() { v } else { guide::page(&v).map(|u| u.to_string()).unwrap_or_default() };
        }
        if let Some(v) = p.branch {
            g.branch = v.trim().chars().take(20).collect();
        }
        if let Some(v) = p.pin {
            g.pin = v;
        }
        if let Some(v) = p.reset {
            g.reset = (v.0 > -2).then_some((v.0.min(1439), v.1.min(7)));
        }
        if let Some(v) = p.season {
            g.season = (v.1 > 0).then(|| (v.0.chars().take(40).collect(), v.1));
        }
    }
    st.save();
    if shared {
        st.poke(4);
    }
    let _ = app.emit("changed", ());
}

#[tauri::command]
fn set_settings(app: AppHandle, st: State<Store>, s: Settings) {
    let old = std::mem::replace(&mut st.data.lock().unwrap().settings, s.clone());
    if old.boot != s.boot {
        pc::set_boot(s.boot);
    }
    st.save();
    let _ = app.emit("changed", ());
    if s.edge && (old.edge, old.edge_left, old.edge_tuck, old.edge_clock, &old.theme) != (s.edge, s.edge_left, s.edge_tuck, s.edge_clock, &s.theme) {
        st.edge.peek();
    }
    if (old.steam, old.epic, old.xbox, &old.dirs, old.online) != (s.steam, s.epic, s.xbox, &s.dirs, s.online) {
        scan_now(app);
    }
}

#[tauri::command(async)]
fn details(st: State<Store>, steam_id: u32) -> Details {
    if !st.data.lock().unwrap().settings.online {
        return Details::default();
    }
    if let Some(d) = st.details.lock().unwrap().get(&steam_id) {
        return d.clone();
    }
    let d = online::details(steam_id);
    if d.found {
        st.details.lock().unwrap().insert(steam_id, d.clone());
    }
    d
}

/// Looks for screenshots anew. It only reads folders, so this takes a moment at most.
#[tauri::command(async)]
fn album(st: State<Store>) -> Vec<Shot> {
    let (games, runs, win, off) = {
        let d = st.data.lock().unwrap();
        let done = d.sessions.iter().map(|s| (s.id.clone(), s.start, if s.end > 0 { s.end } else { s.start + s.secs as i64 }));
        let open = d.open.iter().map(|(id, x)| (id.clone(), x.0, unix()));
        (shown(&d), done.chain(open).collect::<Vec<_>>(), d.settings.win_shots, d.album_off.clone())
    };
    let l = album::collect(&games, &runs, win, &off);
    album::tidy(&st.cache, &l);
    let out = l.iter().map(|p| p.shot.clone()).collect();
    *st.album.lock().unwrap() = l;
    out
}
/// Looks for a newer Phoenix because the player asked.
#[tauri::command(async)]
fn update_check(app: AppHandle) -> Result<(), String> {
    update::check(&app)
}
#[tauri::command(async)]
fn update_now(app: AppHandle, force: bool) -> Result<(), String> {
    update::install(&app, false, force)
}
/// Whether Windows lets this account see frame rates.
#[tauri::command(async)]
fn perf_state() -> bool {
    perf::allowed()
}
/// Asks Windows for that, once. The player sees Windows' own question first.
#[tauri::command(async)]
fn perf_allow() -> Result<(), String> {
    let get = |k: &str| std::env::var(k).unwrap_or_default().replace('\'', "''");
    let who = format!("{}\\{}", get("USERDOMAIN"), get("USERNAME"));
    if who.len() < 3 || who.contains('"') {
        return Err("Phoenix couldn't tell which Windows account this is.".into());
    }
    // S-1-5-32-559 is Windows' own group for exactly this, whatever it's called in the player's language
    pc::open_admin("powershell.exe", &format!("-NoProfile -WindowStyle Hidden -Command \"Add-LocalGroupMember -SID S-1-5-32-559 -Member '{who}'\"")).map_err(|_| "Windows didn't get a yes, so nothing was changed.".into())
}
fn picture(st: &Store, key: &str) -> Option<PathBuf> {
    st.album.lock().unwrap().iter().find(|p| p.shot.key == key).map(|p| p.path.clone())
}
/// Takes a picture out of the album. The file stays where it is.
#[tauri::command]
fn album_hide(app: AppHandle, st: State<Store>, key: String) {
    st.data.lock().unwrap().album_off.insert(key);
    st.save();
    let _ = app.emit("changed", ());
}
#[tauri::command]
fn album_reset(app: AppHandle, st: State<Store>) {
    st.data.lock().unwrap().album_off.clear();
    st.save();
    let _ = app.emit("changed", ());
}
#[tauri::command(async)]
fn album_show(st: State<Store>, key: String) -> Result<(), String> {
    let p = picture(&st, &key).filter(|p| p.exists()).ok_or("That picture is gone.")?;
    pc::open("explorer.exe", &format!("/select,\"{}\"", p.display()), "")
}

#[tauri::command(async)]
fn deeds(st: State<Store>, steam_id: u32) -> Deeds {
    let mut rare = st.rare.lock().unwrap().get(&steam_id).cloned();
    if rare.is_none() && st.data.lock().unwrap().settings.online {
        rare = online::rarity(steam_id).ok();
        if let Some(r) = &rare {
            st.rare.lock().unwrap().insert(steam_id, r.clone());
        }
    }
    deeds::read(steam_id, &rare.unwrap_or_default())
}

/// Says at once which logos or icons are ready. Missing ones are made in the background, once each time Phoenix runs.
#[tauri::command(async)]
fn marks(app: AppHandle, st: State<Store>, kind: String) -> Marks {
    let kind = if kind == "l" { 'l' } else { 'i' };
    let games: Vec<Game> = shown(&st.data.lock().unwrap()).into_iter().filter(|g| !g.hidden).collect();
    marks::renew(&st.cache, &games);
    let ready = marks::collect(&games, kind, false, &st.cache, || true);
    if st.marked.lock().unwrap().insert(kind) {
        std::thread::spawn(move || {
            let st = app.state::<Store>();
            let online = st.data.lock().unwrap().settings.online;
            // the ones on the tree first
            let mut games = games;
            games.sort_by_key(|g| std::cmp::Reverse((g.installed, g.site > 0, g.minutes())));
            marks::gather(&games, kind, online, &st.cache, || st.now.lock().unwrap().is_some(), |m| drop(app.emit("marks", m)));
        });
    }
    ready
}

#[tauri::command(async)]
fn mode_info(st: State<Store>) -> ModeInfo {
    let dirs: Vec<String> = st.data.lock().unwrap().games.iter().filter(|g| g.installed && !g.dir.is_empty()).map(|g| g.dir.to_lowercase()).collect();
    mode::info(&dirs)
}

#[tauri::command(async)]
fn search(term: String) -> Result<Vec<(u32, String)>, String> {
    online::search(&term)
}

#[tauri::command(async)]
fn match_game(app: AppHandle, st: State<Store>, id: String, steam_id: u32) {
    st.data.lock().unwrap().matches.insert(id.clone(), steam_id);
    if let Some(g) = st.data.lock().unwrap().games.iter_mut().find(|g| g.id == id) {
        g.steam_id = steam_id;
        g.site = 0;
        g.slug.clear();
        g.site_min = 0;
        g.launches.clear();
        g.tbc = None;
    }
    st.data.lock().unwrap().bases.remove(&id);
    look_up(&st);
    tell(&app);
    st.save();
    st.poke(0);
    let _ = app.emit("changed", ());
}

#[tauri::command(async)]
fn pick_exe() -> Option<(String, String)> {
    let f = rfd::FileDialog::new().add_filter("Games", &["exe", "lnk"]).set_title("Pick the game's program").pick_file()?;
    let dir = f.parent()?.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Some((f.to_string_lossy().into_owned(), dir))
}

#[tauri::command(async)]
fn pick_dir() -> Option<String> {
    rfd::FileDialog::new().set_title("Pick a folder that holds games").pick_folder().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn default_dirs() -> Vec<String> {
    scan::default_dirs()
}

#[tauri::command(async)]
fn add_game(app: AppHandle, st: State<Store>, title: String, exe: String, steam_id: u32) -> Result<String, String> {
    let p = PathBuf::from(&exe);
    if !p.is_file() {
        return Err("That file doesn't exist.".into());
    }
    let dir = p.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let mut g = scan::own_game(title.trim(), &dir, &exe);
    g.manual = true;
    g.steam_id = steam_id;
    let id = g.id.clone();
    {
        let mut d = st.data.lock().unwrap();
        if d.games.iter().any(|x| x.id == id) {
            return Err("That game is already in your list.".into());
        }
        d.games.push(g);
    }
    look_up(&st);
    tell(&app);
    st.save();
    let _ = app.emit("changed", ());
    Ok(id)
}

#[tauri::command]
fn win(app: AppHandle, act: String) {
    let Some(w) = app.get_webview_window("main") else { return };
    let _ = match act.as_str() {
        "min" => w.minimize(),
        "full" => w.set_fullscreen(true),
        "wind" => w.set_fullscreen(false),
        "max" => {
            if w.is_maximized().unwrap_or(false) {
                w.unmaximize()
            } else {
                w.maximize()
            }
        }
        _ => w.close(),
    };
}

/// Brings the window up. It is built anew after a close to the tray, so nothing but
/// the small play clock stays in memory while a game runs.
fn show(app: &AppHandle) {
    let app = app.clone();
    // building a window straight from an event would lock up on Windows
    std::thread::spawn(move || {
        let w = match app.get_webview_window("main") {
            Some(w) => w,
            None => match open_window(&app) {
                Ok(w) => w,
                Err(_) => return,
            },
        };
        let _ = w.unminimize();
        let _ = w.set_focus();
    });
}

/// Leaves with the running game's time on disk, to the second.
fn quit(app: &AppHandle) {
    app.state::<Store>().save();
    app.exit(0)
}

fn open_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::default()).title("Phoenix").inner_size(1360.0, 840.0).min_inner_size(1024.0, 660.0).center().decorations(false).shadow(true).background_color(tauri::window::Color(7, 9, 24, 255)).build()
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| if args.iter().any(|a| a == "--quit") { quit(app) } else { show(app) }))
        .invoke_handler(tauri::generate_handler![snapshot, voice::sounded, live::friend, rescan, launch, open_store, patch, set_settings, details, search, match_game, pick_exe, pick_dir, default_dirs, add_game, win, link, link_cancel, unlink, sync, track, open_tracker, page, edit, remove, open_url, edge::edge_state, edge::edge_peek, edge::hold, edge::goto, edge::goto_take, album, album_hide, album_reset, album_show, deeds, mode_info, marks, live::friends, live::places, live::sky, live::power, guide::guide_pick, guide::guide_open, guide::guide_out, update_check, update_now, perf_state, perf_allow, specs::specs, pulse::pulse, near::alike, near::firsts, near::fits, gone::leave_plan, gone::leave, gone::leave_stop, gone::leave_folder, craft::craft_state, craft::craft_stop, craft::craft_home, craft::craft_copy, craft::craft_versions, craft::craft_counts, craft::craft_new, craft::craft_mods, craft::craft_look, craft::craft_search, craft::craft_about, craft::craft_about_file, craft::craft_within, craft::craft_plan, craft::craft_shader, craft::craft_install, craft::craft_update, craft::craft_switch, craft::craft_drop, craft::craft_points, craft::craft_back, craft::craft_play, craft::craft_open, craft::craft_tune, craft::craft_javas, craft::craft_java, craft::craft_folder, craft::craft_forget, craft::craft_leaving, craft::craft_pack, craft::craft_file, craft::hand::craft_wait, craft::hand::craft_wait_stop, craft::sign::craft_sign_in, craft::sign::craft_sign_stop, craft::sign::craft_sign_page, craft::sign::craft_sign_out, craft::sign::craft_way])
        .register_asynchronous_uri_scheme_protocol("shot", |ctx, req, to| {
            let p = req.uri().path();
            let (kind, key) = (p.chars().nth(1).unwrap_or('f'), p.rsplit('/').next().unwrap_or("").to_string());
            let _ = ctx.app_handle().state::<Store>().shots.lock().unwrap().send((key, kind, to));
        })
        .setup(|app| {
            // the installer asks a running Phoenix to close this way; with none running there's nothing to do
            if std::env::args().any(|a| a == "--quit") {
                std::process::exit(0);
            }
            let dir = std::env::var_os("PHOENIX_DATA").map(PathBuf::from).map_or_else(|| app.path().app_data_dir(), Ok)?;
            std::fs::create_dir_all(&dir)?;
            let file = dir.join("library.json");
            let mut data: Data = match std::fs::read(&file) {
                Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
                    // never overwrite a file that couldn't be read
                    let _ = std::fs::rename(&file, dir.join(format!("library-unreadable-{}.json", unix())));
                    Data::default()
                }),
                Err(_) => Data::default(),
            };
            add_up(&mut data);
            let held = come_back(&mut data, unix());
            // a game that still runs shows up within seconds, otherwise its mode is put back then
            if let Some(u) = &mut data.undo {
                // programs closed long ago aren't missed any more
                if unix() - u.at > 12 * 3600 {
                    u.apps.clear();
                }
                u.at = unix() - 165;
            }
            if data.facts < 3 {
                data.facts = 3;
                data.infos.values_mut().for_each(|x| x.0 = 0);
            }
            app.manage(craft::Shop::open(&dir));
            let (ask, asked) = std::sync::mpsc::channel();
            let key = tracker::load_key(&file);
            let cache = if std::env::var_os("PHOENIX_DATA").is_some() { dir.join("shots") } else { app.path().app_local_data_dir()?.join("shots") };
            let (shots, wanted) = std::sync::mpsc::channel();
            app.manage(Store { key: Mutex::new(key), linking: AtomicU32::new(0), asking: AtomicBool::new(false), syncing: Mutex::new(()), ask: Mutex::new(ask), data: Mutex::new(data), now: Mutex::new(None), scanning: AtomicBool::new(false), edge: Default::default(), details: Default::default(), album: Default::default(), shots: Mutex::new(shots), cache: cache.clone(), rare: Default::default(), moding: Mutex::new(()), marked: Default::default(), friends: Default::default(), sky: Default::default(), update: Default::default(), updating: Mutex::new(()), sheet: Default::default(), tinting: AtomicBool::new(false), pulses: Default::default(), leaving: Default::default(), pc: pc::read(), file });
            *app.state::<Store>().edge.held.lock().unwrap() = held;
            let wanted = std::sync::Arc::new(Mutex::new(wanted));
            for _ in 0..3 {
                let (h, w, c) = (app.handle().clone(), wanted.clone(), cache.clone());
                std::thread::spawn(move || album::serve(|| w.lock().unwrap().recv().ok(), |kind, k| if kind == 'g' { guide::picture(&h.state::<Store>(), k) } else if kind == 'm' { craft::picture(&h, k) } else { picture(&h.state::<Store>(), k) }, &c));
            }

            if !std::env::args().any(|a| a == "--quiet") {
                open_window(app.handle())?;
            }
            let menu = Menu::with_items(app, &[&MenuItem::with_id(app, "open", "Open Phoenix", true, None::<&str>)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("no icon")?)
                .tooltip("Phoenix")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| if e.id() == "quit" { quit(app) } else { show(app) })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show(t.app_handle())
                    }
                })
                .build(app)?;
            let h = app.handle().clone();
            std::thread::spawn(move || play_clock(h));
            let h = app.handle().clone();
            std::thread::spawn(move || tracker::run(h, asked));
            let h = app.handle().clone();
            std::thread::spawn(move || edge::run(h));
            let h = app.handle().clone();
            std::thread::spawn(move || update::run(h));
            let h = app.handle().clone();
            std::thread::spawn(move || ready::run(h));
            scan_now(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Phoenix couldn't start")
        .run(|app, e| {
            match e {
                // no exit code means the last window closed, not that someone chose Quit
                RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
                RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { .. }, .. } if label == "guide" => guide::keep(app),
                // the Edge strip is a window too, so the big one decides
                RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } if label == "main" && !app.state::<Store>().data.lock().unwrap().settings.tray => quit(app),
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn craft_hours_add_up() {
        let g = |src: &str, fix| Game { src: src.into(), store_min: 6000, own_secs: 1200 * 60, fix, ..Default::default() };
        assert_eq!((g("Minecraft", None).minutes(), g("Steam", None).minutes()), (7200, 6000));
        let mut d = Data { games: vec![g("Minecraft", Some((50, 6000))), g("Steam", Some((50, 6000)))], ..Default::default() };
        add_up(&mut d);
        add_up(&mut d);
        assert_eq!(d.games.iter().map(|g| g.minutes()).collect::<Vec<_>>(), [50, 50]);
    }

    fn g(id: &str, src: &str) -> Game {
        Game { id: id.into(), title: id.into(), src: src.into(), installed: true, ..Default::default() }
    }

    #[test]
    fn a_rescan_keeps_what_the_player_added() {
        let mut a = g("steam:1", "Steam");
        a.note = "hello".into();
        a.score = Some(8.5);
        a.own_secs = 600;
        a.mode.hdr = true;
        a.disk = 5;
        let out = merge(vec![a], vec![g("steam:1", "Steam"), g("steam:2", "Steam")], &Settings::default());
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].note.as_str(), out[0].score, out[0].own_secs, out[0].installed), ("hello", Some(8.5), 600, true));
        assert_eq!((out[0].mode.hdr, out[0].disk), (true, 0));
    }

    #[test]
    fn a_game_goes_on_after_an_update() {
        let at = |carry| Data { games: vec![g("steam:1", "Steam")], open: [("steam:1".to_string(), (1000, 1200))].into(), carry, ..Default::default() };
        let mut d = at(Some((5000, Some("steam:1".into()))));
        assert_eq!(come_back(&mut d, 5010).as_deref(), Some("steam:1"));
        assert_eq!((d.sessions.len(), d.open.len(), d.carry.is_none()), (0, 1, true));
        // gone for longer, or without an update, it's a session of its own
        for c in [Some((5000, None)), None] {
            let mut d = at(c);
            assert_eq!(come_back(&mut d, 9000), None);
            assert_eq!((d.sessions.len(), d.sessions[0].secs, d.open.len()), (1, 1200, 0));
        }
    }

    #[test]
    fn removed_games_stay_only_if_they_matter() {
        let mut played = g("epic:a", "Epic");
        played.own_secs = 4000;
        let out = merge(vec![played, g("epic:b", "Epic")], vec![], &Settings::default());
        assert_eq!(out.len(), 1);
        assert!(!out[0].installed);
    }

    #[test]
    fn a_folder_game_keeps_its_hours_when_a_store_claims_it() {
        let mut own = g("own:f", "Your own");
        (own.dir, own.own_secs, own.note) = ("D:\\Games\\F".into(), 4000, "hello".into());
        let mut epic = g("epic:f", "Epic");
        epic.dir = "d:\\games\\f".into();
        let kept = || Data { games: vec![own.clone()], sessions: vec![Session { id: "own:f".into(), secs: 4000, ..Default::default() }], matches: [("own:f".to_string(), 7)].into(), ..Default::default() };
        let (mut d, mut found) = (kept(), vec![epic.clone()]);
        hand_over(&mut d, &mut found, None);
        let out = merge(std::mem::take(&mut d.games), found, &Settings::default());
        assert_eq!((out.len(), out[0].id.as_str(), out[0].src.as_str(), out[0].own_secs, out[0].note.as_str()), (1, "epic:f", "Epic", 4000, "hello"));
        assert_eq!((d.sessions[0].id.as_str(), d.matches.get("epic:f")), ("epic:f", Some(&7)));
        // while it runs nothing changes under it
        let (mut d, mut found) = (kept(), vec![epic]);
        hand_over(&mut d, &mut found, Some("own:f"));
        assert_eq!((found.len(), found[0].id.as_str(), d.sessions[0].id.as_str()), (1, "own:f", "own:f"));
    }

    #[test]
    fn a_store_that_is_off_loses_nothing() {
        let s = Settings { epic: false, ..Default::default() };
        let out = merge(vec![g("epic:b", "Epic")], vec![], &s);
        assert!(out[0].installed);
    }

    #[test]
    fn short_runs_are_dropped_and_long_ones_kept() {
        let mut d = Data { games: vec![g("own:x", "Your own")], ..Default::default() };
        close_session(&mut d, "own:x", 1000, 90, 1100, Default::default());
        assert!(d.sessions.is_empty());
        close_session(&mut d, "own:x", 1000, 1800, 3100, (92.4, 61.0, 64, 71));
        assert_eq!((d.sessions[0].fps, d.sessions[0].hot), (92.4, 71));
        assert_eq!((d.sessions.len(), d.games[0].own_secs, d.games[0].last), (1, 1800, 2800));
    }
}

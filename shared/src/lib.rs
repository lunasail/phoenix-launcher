//! Types that the Windows side and the window both use.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod craft;
pub mod gear;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub steam_id: u32,
    pub title: String,
    pub kind: i32,
    pub desc: String,
    pub dev: String,
    pub publ: String,
    pub release: i64,
    pub genre: String,
    pub live: bool,
    pub review_pct: u32,
    pub review_label: String,
    pub reviews: u64,
    pub cover: String,
    pub hero: String,
    /// The big picture, for a whole window. Empty when the store has none.
    pub wide: String,
    pub price: String,
    pub price_full: String,
    pub off: u32,
    pub deck: u32,
    /// The store's tags, strongest first. They stay on the Windows side.
    pub tags: Vec<u32>,
    /// The text comes from Wikipedia, because the store has none
    pub wiki: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    pub title: String,
    pub date: i64,
    pub feed: String,
    pub url: String,
    /// It tells what changed in the game
    pub patch: bool,
}

/// The heavier facts, fetched when a game is studied.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub shots: Vec<String>,
    pub metacritic: u32,
    pub min: Vec<(String, String)>,
    pub rec: Vec<(String, String)>,
    pub genres: Vec<String>,
    pub features: Vec<String>,
    pub news: Vec<News>,
    pub achievements: u32,
    pub found: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub src: String,
    pub installed: bool,
    pub dir: String,
    pub exe: String,
    pub launch: String,
    /// Minutes the store itself counted.
    pub store_min: u64,
    /// Seconds this launcher counted.
    pub own_secs: u64,
    pub last: i64,
    pub steam_id: u32,
    // what the player added
    pub status: String,
    pub score: Option<f32>,
    pub note: String,
    pub fav: bool,
    /// None uses the universal limit, 0 never pauses.
    pub idle: Option<u32>,
    pub hidden: bool,
    pub manual: bool,
    /// The game's number on the tracker website, 0 when it isn't there.
    pub site: u32,
    pub slug: String,
    /// Minutes the website knows of, such as hours played on a console.
    pub site_min: u64,
    pub plats: Vec<String>,
    /// "aaa", "aa" or "indie", as the website sorts them.
    pub size: String,
    /// A live game that is being played these days, set on the website.
    pub active: bool,
    pub launches: Vec<Launch>,
    pub tbc: Option<Tbc>,
    /// The best mark of all, only with a score of 10.
    pub gold: bool,
    pub times: u32,
    /// Dates like 2026-12-22, empty when unknown.
    pub started: String,
    /// Also just a year like 2026, when that is all that is known.
    pub finished: String,
    /// Hours to beat the main story, 0 when unknown.
    pub main_h: f32,
    /// Critics out of 100, 0 when unknown.
    pub critic: u32,
    pub series: String,
    /// Picked by hand on the tracker, so the Steam store doesn't win.
    pub own_genre: bool,
    pub own_art: bool,
    /// Minutes the player typed in, and what was counted at that moment.
    pub fix: Option<(u64, u64)>,
    /// Bytes on this PC, 0 when it isn't there or not measured yet.
    pub disk: u64,
    pub mode: Mode,
    /// A web page or a picture on this PC, pinned to look at while playing
    pub guide: String,
    /// The branch the player put it on, empty follows the genre
    pub branch: String,
    /// Always on the Edge strip
    pub pin: bool,
    /// When a live game starts its day anew: minutes after midnight UTC, and the day its week starts, 1 is Monday. -1 means never.
    pub reset: Option<(i32, u32)>,
    /// The season's name and its last moment
    pub season: Option<(String, i64)>,
    pub info: Option<Info>,
}

/// Someone from the player's Steam friends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Friend {
    pub id: String,
    pub name: String,
    pub face: String,
    pub online: bool,
    /// What they play, empty when nothing
    pub title: String,
    /// The same game in this list, empty when it isn't there
    pub game: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Friends {
    pub ok: bool,
    /// Why there is no list: "off", "link", "steam", "key", "private", "site" or "away"
    pub why: String,
    pub list: Vec<Friend>,
}
/// The weather at the player's place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sky {
    /// "clear", "cloud", "fog", "rain", "snow" or "storm"
    pub kind: String,
    pub hard: bool,
    pub night: bool,
    pub temp: i32,
    pub wind: u32,
}
/// How full the controller is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Power {
    pub pct: u32,
    /// Only known in four steps
    pub rough: bool,
    pub plugged: bool,
}
/// What uninstalling a game would do, told before it happens.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Leave {
    /// Phoenix can do it. When not, `say` tells why
    pub ok: bool,
    pub say: String,
    /// What the button says
    pub act: String,
    pub dir: String,
    pub size: u64,
    pub warn: Vec<String>,
}
/// A newer Phoenix, empty when this is the newest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Upgrade {
    pub version: String,
    pub notes: Vec<String>,
    /// It's on this PC and only has to be put in place
    pub ready: bool,
    /// When it was looked for
    pub at: i64,
}

/// Which games have a logo ("l") or an icon ("i") ready, by the hash of their id.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Marks {
    pub kind: String,
    pub have: std::collections::HashSet<u32>,
}
pub fn hash(s: &str) -> u32 {
    s.bytes().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32))
}

/// What changes on this PC while a game runs. All of it is put back afterwards.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mode {
    pub hdr: bool,
    /// A sound device by Windows' own name for it, empty leaves it as it is.
    pub sound: String,
    pub sound_name: String,
    /// Programs to close: the file name, and what people call it.
    pub close: Vec<(String, String)>,
}
impl Mode {
    pub fn on(&self) -> bool {
        self.hdr || !self.sound.is_empty() || !self.close.is_empty()
    }
}
/// What a game mode can change on this PC.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModeInfo {
    /// The main screen can show HDR
    pub hdr: bool,
    pub sounds: Vec<(String, String)>,
    pub apps: Vec<(String, String)>,
}

/// A picture taken in a game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub key: String,
    pub game: String,
    pub at: i64,
    pub from: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deed {
    pub name: String,
    /// Empty for a secret one that isn't earned yet
    pub desc: String,
    pub got: bool,
    pub at: i64,
    pub hidden: bool,
    /// How many percent of all players have it, 0 when unknown.
    pub pct: f32,
    pub icon: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Deeds {
    pub got: u32,
    pub total: u32,
    pub list: Vec<Deed>,
}

impl Game {
    /// Steam already counts its own hours, so ours are not added on top.
    pub fn minutes(&self) -> u64 {
        self.counted().max(self.site_min)
    }
    /// What the store and the play clock saw.
    pub fn seen(&self) -> u64 {
        // what Prism counted was before Phoenix, so both are part of the whole
        if self.src == "Minecraft" { self.store_min + self.own_secs / 60 } else { self.store_min.max(self.own_secs / 60) }
    }
    /// The same, starting from the hours the player typed in, if any.
    pub fn counted(&self) -> u64 {
        match self.fix {
            Some((set, then)) => set + self.seen().saturating_sub(then),
            None => self.seen(),
        }
    }
    /// How much of the main story is behind the player, 0 to 1.
    pub fn done(&self) -> Option<f64> {
        match self.status.as_str() {
            "Finished" => Some(1.0),
            _ if self.main_h > 0.0 && !matches!(self.status.as_str(), "Live" | "Endless") => Some((self.hours() / self.main_h as f64).min(0.99)),
            _ => None,
        }
    }
    pub fn hours(&self) -> f64 {
        self.minutes() as f64 / 60.0
    }
    pub fn genre(&self) -> &str {
        if !self.branch.is_empty() {
            return &self.branch;
        }
        match &self.info {
            Some(i) if !i.genre.is_empty() => &i.genre,
            _ => "Other",
        }
    }
    /// "indie", "aa" or "aaa": the tracker's word, or the same guess the website makes for a game it doesn't list.
    pub fn tier(&self) -> &'static str {
        match self.size.as_str() {
            "aaa" => return "aaa",
            "aa" => return "aa",
            "indie" => return "indie",
            _ => {}
        }
        let Some(i) = &self.info else { return "indie" };
        const TOP: [&str; 24] = ["sony", "playstation", "microsoft", "xbox", "bethesda", "nintendo", "electronic arts", "activision", "blizzard", "ubisoft", "take-two", "rockstar", "2k", "capcom", "square enix", "bandai namco", "sega", "warner bros", "wb games", "cd projekt", "epic games", "riot", "valve", "konami"];
        const MID: [&str; 19] = ["embracer", "koei tecmo", "krafton", "nexon", "level-5", "atlus", "focus entertainment", "deep silver", "plaion", "thq nordic", "paradox", "devolver", "team17", "nacon", "bigben", "kadokawa", "nis america", "marvelous", "spike chunsoft"];
        let who = i.publ.to_lowercase();
        let by = |l: &[&str]| l.iter().any(|p| who.contains(p));
        // the full price, so a sale doesn't make a game smaller
        let full = if i.price_full.is_empty() { &i.price } else { &i.price_full };
        let usd: Option<f64> = full.trim_start_matches('$').parse().ok();
        match usd {
            _ if by(&TOP) && usd.is_none_or(|p| p >= 20.0) => "aaa",
            Some(p) if p >= 59.0 => "aaa",
            _ if by(&TOP) || by(&MID) || usd.is_some_and(|p| p >= 25.0) || i.reviews > 50_000 => "aa",
            _ => "indie",
        }
    }
    pub fn live(&self) -> bool {
        self.info.as_ref().map(|i| i.live).unwrap_or(false)
    }
    /// Played on servers that can be down, reset and change season.
    pub fn served(&self) -> bool {
        self.status == "Live" || self.live() || self.src == "Riot" || self.title == "Fortnite" || self.reset.is_some() || self.season.is_some()
    }
    /// The kinds a game belongs to, for taking whole kinds off the tree.
    pub fn is_kind(&self, kind: &str, now: i64) -> bool {
        match kind {
            "away" => !self.installed,
            "other" => self.site == 0,
            "new" => self.minutes() == 0,
            "soon" => self.info.as_ref().is_some_and(|i| i.release > now),
            _ => self.status == kind,
        }
    }
    pub fn progress(&self, now: i64) -> &'static str {
        match self.status.as_str() {
            "Finished" => "Finished",
            "Playing" => "Playing",
            "Paused" => "Paused",
            "Live" => "Live",
            "Endless" => "Endless",
            "Watching" => "Watching",
            "Abandoned" => "Abandoned",
            "Planned" => "Not started",
            _ if self.minutes() == 0 => "Not started",
            _ if self.live() => "Live",
            _ if now - self.last < 45 * 86400 => "Playing",
            _ => "Paused",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub idle: u32,
    pub pad: bool,
    pub front: bool,
    pub mini: u32,
    pub calm: bool,
    pub text: u32,
    pub hide_un: bool,
    pub dirs: Option<Vec<String>>,
    pub steam: bool,
    pub epic: bool,
    pub xbox: bool,
    pub online: bool,
    pub tray: bool,
    pub boot: bool,
    pub sunday: bool,
    /// "tree", "quest" or "focus"
    pub theme: String,
    /// Open Atlas when a controller is picked up
    pub couch: bool,
    /// Open Atlas when Phoenix starts
    pub sail: bool,
    /// Atlas fills the whole screen
    pub wide: bool,
    /// The game followed in the Quest Log
    pub track: String,
    /// The strip at the side of the screen
    pub edge: bool,
    pub edge_left: bool,
    /// It slides away until the pointer touches that side
    pub edge_tuck: bool,
    pub edge_clock: bool,
    /// Pictures from Windows' own screenshot folders are in the album too
    pub win_shots: bool,
    /// An experiment: what stands on a game in the tree and the Edge strip. 0 its genre, 1 its icon, 2 its logo
    pub marks: u32,
    /// Who of the player's Steam friends is playing
    pub friends: bool,
    pub update: bool,
    /// Frame rate and temperature of each session
    pub perf: bool,
    /// The tree follows the seasons
    pub season: bool,
    /// Phoenix wears the colours of the last game
    pub hue: bool,
    /// A short scene while a game starts
    pub scenes: bool,
    /// 0 silent, 1 soft, 2 louder
    pub sounds: u32,
    /// Where the weather in Atlas comes from, nothing until the player sets it
    pub place: String,
    pub spot: Option<(f64, f64)>,
    /// How many games the tree and Atlas show. 0 the ones that matter most, 1 the whole tracker, 2 every game
    pub crowd: u32,
    /// An experiment: a game's shape tells whether it's indie, AA or AAA
    pub shapes: bool,
    /// Kinds of games taken off the tree, see `Game::kinds`
    pub sift: Vec<String>,
    /// Finished series stand behind the tree as star pictures
    pub stars: bool,
    /// Windows says when a download is done
    pub ready: bool,
    /// Memory for new Minecraft packs in GB, 0 when Phoenix picks
    pub mc_mem: u32,
    /// Java for packs that have none of their own, empty for the one each version wants
    pub mc_java: String,
    /// Java options for packs that have none of their own
    pub mc_args: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self { idle: 5, pad: true, front: true, mini: 2, calm: false, text: 0, hide_un: false, dirs: None, steam: true, epic: true, xbox: true, online: true, tray: true, boot: false, sunday: false, theme: "tree".into(), couch: false, sail: false, wide: true, track: String::new(), edge: true, edge_left: false, edge_tuck: true, edge_clock: true, win_shots: true, marks: 0, friends: true, update: true, perf: true, season: true, hue: true, scenes: true, sounds: 1, place: String::new(), spot: None, crowd: 1, shapes: false, sift: vec![], stars: true, ready: true, mc_mem: 0, mc_java: String::new(), mc_args: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub start: i64,
    pub secs: u64,
    /// The website has it
    #[serde(default)]
    pub sent: bool,
    /// When it really ended, pauses included. 0 for sessions from before this was kept.
    #[serde(default)]
    pub end: i64,
    /// Average frames a second and the slowest hundredth, 0 when unknown
    #[serde(default)]
    pub fps: f32,
    #[serde(default)]
    pub low: f32,
    /// Degrees of the graphics card, average and highest, 0 when unknown
    #[serde(default)]
    pub temp: u32,
    #[serde(default)]
    pub hot: u32,
    /// The graphics driver of that day
    #[serde(default)]
    pub driver: String,
}

/// What goes on around a game right now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pulse {
    /// "up", "trouble", "down", or empty when nobody says
    pub state: String,
    pub word: String,
    /// Where the servers are, such as "EU West"
    pub place: String,
    pub players: u64,
    pub season: Option<(String, i64)>,
    /// The newest first
    pub patches: Vec<News>,
}
/// Whether this PC is up to a planned game, see `gear::judge`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    pub id: String,
    pub title: String,
    pub level: u8,
    pub part: String,
    pub need: String,
    pub ratio: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Now {
    pub id: String,
    pub secs: u64,
    /// "on", "idle" or "away"
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pc {
    pub cpu: String,
    pub gpu: String,
    pub ram_gb: u32,
    pub os: String,
}

/// One part of this PC, such as its graphics card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spec {
    /// "cpu", "gpu", "ram", "screen", "disk", "board" or "win"
    pub kind: String,
    pub name: String,
    pub facts: Vec<(String, String)>,
    /// How full it is, 0 to 1. Only for drives.
    pub full: Option<f32>,
}

/// The day a game comes out, on the platforms that share that day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    /// Days since 1970
    pub day: i64,
    pub plats: Vec<String>,
    /// Other platforms had it before
    pub later: bool,
}

/// A launch without a sure day yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tbc {
    /// The last day it could be
    pub until: i64,
    pub text: String,
}

/// Days since 1970 for a date.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + d - 1 - 719468
}
/// Year, month and day for days since 1970.
pub fn ymd(day: i64) -> (i64, i64, i64) {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let e = z.rem_euclid(146097);
    let y = (e - e / 1460 + e / 36524 - e / 146096) / 365;
    let n = e - (365 * y + y / 4 - y / 100);
    let m = (5 * n + 2) / 153;
    let month = if m < 10 { m + 3 } else { m - 9 };
    (era * 400 + y + (month <= 2) as i64, month, n - (153 * m + 2) / 5 + 1)
}

/// How the tracker website and this PC are doing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub on: bool,
    /// The browser is open and waiting for a yes
    pub asking: bool,
    pub busy: bool,
    pub last: i64,
    pub error: String,
    pub games: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub link: Link,
    pub games: Vec<Game>,
    pub settings: Settings,
    pub sessions: Vec<Session>,
    pub now: Option<Now>,
    pub pc: Pc,
    pub scanning: bool,
    /// The game whose mode is on right now
    pub mode: String,
    /// How many pictures were taken out of the album
    pub off_shots: usize,
    pub version: String,
    pub update: Upgrade,
    /// The colour of the last game, empty when it has none worth wearing
    pub hue: String,
    /// Games that are being uninstalled right now
    pub leaving: Vec<String>,
}

/// One change to a game. Only the fields that are set are changed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub note: Option<String>,
    pub score: Option<f32>,
    pub status: Option<String>,
    pub fav: Option<bool>,
    /// -1 goes back to the universal limit
    pub idle: Option<i32>,
    pub hidden: Option<bool>,
    pub mode: Option<Mode>,
    pub guide: Option<String>,
    pub branch: Option<String>,
    pub pin: Option<bool>,
    /// -2 goes back to the usual time, -1 means never
    pub reset: Option<(i32, u32)>,
    /// 0 forgets it
    pub season: Option<(String, i64)>,
}

/// A game as the tracker website stores it, with every field that can be edited.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Page {
    pub title: String,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub cover_url: Option<String>,
    pub hero_url: Option<String>,
    pub screenshots: Vec<String>,
    pub release_date: Option<String>,
    pub release_precision: Option<String>,
    pub platforms: Vec<Plat>,
    pub epic_exclusive: bool,
    pub on_steam: bool,
    pub on_epic: bool,
    pub size: Option<String>,
    pub categories: Vec<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub series: Option<String>,
    pub prequels: Vec<String>,
    pub sequels: Vec<String>,
    pub connected: Vec<String>,
    pub in_fortnite: bool,
    pub fortnite_note: Option<String>,
    pub hltb: Option<Beat>,
    pub opencritic: Option<Critic>,
    pub store_links: BTreeMap<String, String>,
    pub performance: BTreeMap<String, String>,
    pub steam_appid: Option<u32>,
    pub nintendo_nsuid: Option<String>,
    pub xbox_product_id: Option<String>,
    pub hidden: bool,
    /// Shown, never sent back
    pub prices: Vec<Price>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Plat {
    pub platform: String,
    pub release_date: Option<String>,
    pub precision: Option<String>,
    pub features: Vec<String>,
    pub performance: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Beat {
    pub main: Option<f64>,
    pub main_extra: Option<f64>,
    pub completionist: Option<f64>,
    pub url: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Critic {
    pub score: Option<f64>,
    pub url: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Price {
    pub store: String,
    pub region: String,
    pub formatted: String,
    pub discount: i32,
}
/// The day number of a date such as 2026-12-22.
pub fn day(d: &str) -> Option<i64> {
    let mut p = d.splitn(3, '-').filter_map(|x| x.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d)) = (p.next(), p.next(), p.next()) else { return None };
    Some(days(y, m, d))
}

/// How wide the Edge strip is in each theme. The window and its page both need to know.
pub fn edge_width(theme: &str) -> f64 {
    match theme {
        "quest" => 264.0,
        "focus" => 108.0,
        _ => 100.0,
    }
}
/// Room next to the strip for a game's card
pub const EDGE_FLY: f64 = 360.0;

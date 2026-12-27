//! Icons, colours and wording.
pub use shared::hash;
use shared::Game;

pub fn path(k: &str) -> &'static str {
    match k {
        "pause" => r#"<path d="M8 5v14M16 5v14"/>"#,
        "play" => r#"<path d="M8 5v14l11-7z" fill="currentColor" stroke-linejoin="round"/>"#,
        "down" => r#"<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>"#,
        "add" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "bin" => r#"<path stroke-linejoin="round" d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "find" => r#"<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4-4"/>"#,
        "gear" => r#"<path stroke-linejoin="round" d="M10.3 5.2L10.4 2.5L13.6 2.5L13.7 5.2A7 7 0 0 1 15.6 6.0L15.6 6.0L17.5 4.2L19.8 6.5L18.0 8.4A7 7 0 0 1 18.8 10.3L18.8 10.3L21.5 10.4L21.5 13.6L18.8 13.7A7 7 0 0 1 18.0 15.6L18.0 15.6L19.8 17.5L17.5 19.8L15.6 18.0A7 7 0 0 1 13.7 18.8L13.7 18.8L13.6 21.5L10.4 21.5L10.3 18.8A7 7 0 0 1 8.4 18.0L8.4 18.0L6.5 19.8L4.2 17.5L6.0 15.6A7 7 0 0 1 5.2 13.7L5.2 13.7L2.5 13.6L2.5 10.4L5.2 10.3A7 7 0 0 1 6.0 8.4L6.0 8.4L4.2 6.5L6.5 4.2L8.4 6.0A7 7 0 0 1 10.3 5.2Z"/><circle cx="12" cy="12" r="2.9"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#,
        "x" => r#"<path d="M6 6l12 12M18 6 6 18"/>"#,
        "max" => r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#,
        "chevL" => r#"<path d="m15 6-6 6 6 6"/>"#,
        "chevR" => r#"<path d="m9 6 6 6-6 6"/>"#,
        "loose" => r#"<path stroke-linejoin="round" d="M6 4h12v16l-6-4.500L6 20z"/><path d="M12 7v5.500M9.250 9.750h5.500"/>"#,
        "back" => r#"<path d="M10 6l-6 6 6 6M4 12h16"/>"#,
        "fit" => r#"<path d="M4 9V4h5M20 15v5h-5M15 4h5v5M9 20H4v-5"/>"#,
        "heart" => r#"<path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z"/>"#,
        "note" => r#"<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13 7l4 4"/>"#,
        "cal" => r#"<rect x="4" y="5.500" width="16" height="14.500" rx="2.500"/><path d="M4 10h16M8.500 3v4M15.500 3v4M8.500 14.500h.01M12 14.500h.01M15.500 14.500h.01"/>"#,
        "pals" => r#"<circle cx="9" cy="8.500" r="3.200"/><path d="M3 19.500c0-3.600 2.700-6 6-6s6 2.400 6 6"/><path d="M15.500 5.600a3 3 0 0 1 0 5.800M17.600 14c2.100.8 3.400 2.900 3.400 5.500"/>"#,
        "chat" => r#"<path stroke-linejoin="round" d="M4 5h16v11h-8.500L7 20v-4H4z"/><path d="M8 9h8M8 12.500h5"/>"#,
        "who" => r#"<circle cx="12" cy="8.500" r="3.700"/><path d="M5 20c0-4 3-6.500 7-6.500s7 2.500 7 6.500"/>"#,
        "sift" => r#"<path d="M4 7h16M7.500 12h9M10.500 17h3"/>"#,
        "news" => r#"<path d="M4 5h13v14H6a2 2 0 0 1-2-2zM17 9h3v8a2 2 0 0 1-2 2"/><path d="M8 9h5M8 13h5"/>"#,
        "chip" => r#"<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>"#,
        "star" => r#"<path d="m12 4 2.4 5 5.6.7-4.1 3.8 1.1 5.5-5-2.8L7 19l1.1-5.5L4 9.7 9.6 9z"/>"#,
        "book" => r#"<path d="M12 6.500C10 5 7 4.500 4 5v13c3-.5 6 0 8 1.500 2-1.500 5-2 8-1.500V5c-3-.5-6 0-8 1.500zM12 6.500v13"/>"#,
        "tag" => r#"<path d="M4 4h8l8 8-8 8-8-8z"/><circle cx="8.500" cy="8.500" r="1.200"/>"#,
        "image" => r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 17 5-5 4 4 3-3 4 4"/>"#,
        "folder" => r#"<path d="M3 6h6l2 2h10v11H3z"/>"#,
        "sync" => r#"<path d="M20 11a8 8 0 0 0-14-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4l2-2M20 20v-5h-5"/>"#,
        "trophy" => r#"<path d="M8 4h8v5a4 4 0 0 1-8 0zM8 5H4c0 3 1.500 4.500 4 5M16 5h4c0 3-1.500 4.500-4 5M12 13v4M8 20h8"/>"#,
        "check" => r#"<path d="m5 12.500 4.500 4.500L19 7.500"/>"#,
        "ship" => r#"<path d="M3 14h18l-3 6H6zM12 14V3M12 4c5 1 7 4 7 8h-7M10 6c-3 1-4 3-4 6h4"/>"#,
        "flag" => r#"<path d="M6 21V4M6 4h12l-3 4 3 4H6"/>"#,
        "map" => r#"<path d="M9 4 3 6.500v13L9 17l6 3 6-2.500v-13L15 7zM9 4v13M15 7v13"/>"#,
        "sun" => r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.600 5.600l1.400 1.400M17 17l1.400 1.400M5.600 18.400 7 17M17 7l1.400-1.400"/>"#,
        "moon" => r#"<path d="M19.500 14.500A8 8 0 0 1 9.500 4.500a8 8 0 1 0 10 10z"/>"#,
        "cloud" => r#"<path d="M7 18a4 4 0 0 1 0-8 5.500 5.500 0 0 1 10.500 1.200A3.500 3.500 0 0 1 17 18z"/>"#,
        "rain" => r#"<path d="M7 14a4 4 0 0 1 0-8 5.500 5.500 0 0 1 10.500 1.200A3.500 3.500 0 0 1 17 14M8 17l-1 3M12.500 17l-1 3M17 17l-1 3"/>"#,
        "snow" => r#"<path d="M12 3v18M4.200 7.500l15.600 9M19.800 7.500l-15.600 9M9.500 4.500 12 7l2.500-2.500M9.500 19.500 12 17l2.500 2.500"/>"#,
        "fog" => r#"<path d="M4 8h12M8 12h12M4 16h10M17 16h3M19 8h1"/>"#,
        "storm" => r#"<path d="M7 14a4 4 0 0 1 0-8 5.500 5.500 0 0 1 10.500 1.200A3.500 3.500 0 0 1 17 14M13 11l-3 5h4l-3 5"/>"#,
        "pin" => r#"<path d="M9 4h6l-1 6 3.500 3.500h-11L10 10zM12 13.500V21"/>"#,
        "grow" => r#"<path d="M12 21v-9M12 12C12 8 9 6 5 6c0 4 3 6 7 6zM12 14.500c0-3.500 2.500-5.500 7-5.500 0 4-3 5.500-7 5.500z"/>"#,
        "wand" => r#"<path d="m5 20 9.500-9.500M16.500 3v5M14 5.500h5M20 10.500v3M18.500 12h3M10 4v3M8.500 5.500h3"/>"#,
        "feather" => r#"<path stroke-linejoin="round" d="M20 4c-6-1-12 3-12 10v2h2c7 0 11-6 10-12zM4 20l10-10"/>"#,
        "chest" => r#"<path stroke-linejoin="round" d="M4 9a3 3 0 0 1 3-3h10a3 3 0 0 1 3 3v10H4zM4 12h6M14 12h6"/><rect x="10" y="10" width="4" height="4.500" rx="1"/>"#,
        "island" => r#"<path stroke-linejoin="round" d="M4 13h16l-3 4-3 1-2 3-2-3-3-1zM12 13V8"/><circle cx="12" cy="6" r="3"/>"#,
        "rocket" => r#"<path stroke-linejoin="round" d="M12 3c3.500 2.500 4.500 7 3.500 12h-7C7.500 10 8.500 5.500 12 3zM8.300 11 5 15v3l3.500-2M15.700 11l3.300 4v3l-3.500-2M12 18v3"/><circle cx="12" cy="9" r="1.400"/>"#,
        "chevD" => r#"<path d="m6 9 6 6 6-6"/>"#,
        "ask" => r#"<circle cx="12" cy="12" r="9"/><path d="M9.500 9.500a2.500 2.500 0 1 1 3.500 2.300c-.7.300-1 .8-1 1.700M12 16.500h.01"/>"#,
        "Action RPG" => r#"<path d="M20 4v4.500L10.500 18l-4.500-4.500L15.500 4zM4.500 12l7.500 7.500M8 16l-4.500 4.500"/>"#,
        "RPG" => r#"<path d="M12 3l7 3v6c0 4.500-3 7.500-7 9-4-1.500-7-4.500-7-9V6z"/>"#,
        "Roguelike" => r#"<path d="M12 3a7.500 7.500 0 0 0-7.500 7.500c0 3 1.500 5 3.500 6V20h8v-3.500c2-1 3.500-3 3.500-6A7.500 7.500 0 0 0 12 3z"/><path d="M9.200 11h.01M14.800 11h.01M10.500 20v-2.500M13.500 20v-2.500"/>"#,
        "Shooter" => r#"<circle cx="12" cy="12" r="7"/><path d="M12 2v6M12 16v6M2 12h6M16 12h6"/>"#,
        "Adventure" => r#"<circle cx="12" cy="12" r="9"/><path d="m15.500 8.500-2 5-5 2 2-5z"/>"#,
        "Platformer" => r#"<path d="M3 19h6v-5h6V9h6"/><circle cx="6" cy="10" r="2"/>"#,
        "Strategy" => r#"<path d="M12 3l8 4.500v9L12 21l-8-4.500v-9z"/><path d="M12 12l8-4.500M12 12v9M12 12 4 7.500"/>"#,
        "Simulation" => r#"<path d="M4 20V10l8-6 8 6v10zM9 20v-6h6v6"/>"#,
        "Survival" => r#"<path d="M12 3c1 4 5 5.500 5 10.500a5 5 0 0 1-10 0c0-2 1-3 2-4 .5 1.500 1.200 2 2 2C12 9 11 6 12 3z"/>"#,
        "Horror" => r#"<path d="M5 20V11a7 7 0 0 1 14 0v9l-2.500-2-2.200 2-2.300-2-2.300 2-2.200-2z"/><path d="M9.500 11h.01M14.500 11h.01"/>"#,
        "Action" => r#"<path d="M13 3 5 14h6l-1 7 8-11h-6z"/>"#,
        "Sports" => r#"<path d="M8 4h8v5a4 4 0 0 1-8 0zM8 5H4c0 3 1.500 4.500 4 5M16 5h4c0 3-1.500 4.500-4 5M12 13v4M8 20h8"/>"#,
        "Fighting" => r#"<path d="M7 20.500v-4.800c-2-1.300-3-3.300-3-5.900C4 6 6.500 3.500 10.500 3.500h3.500c3.800 0 6 2.500 6 6 0 2.800-1.300 4.800-3 6v5zM7 16.500h10M13.500 9h-3a2.100 2.100 0 0 0 0 4.200h4"/>"#,
        "Racing" => r#"<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.300"/><path d="M3.300 10h6.800M13.900 10h6.800M12 14.300V21"/>"#,
        "gpu" => r#"<path d="M3 5v15M3 7.500h18v9H3M7 16.500V19M11 16.500V19"/><circle cx="14.500" cy="12" r="2.600"/><path d="M7 10.500v3"/>"#,
        "ram" => r#"<path d="M3 7h18v3.500a1.500 1.500 0 0 0 0 3V17H3v-3.500a1.500 1.500 0 0 0 0-3zM8 10v4M12 10v4M16 10v4"/>"#,
        "screen" => r#"<rect x="3" y="4.500" width="18" height="12" rx="2"/><path d="M12 16.500V20M8 20h8"/>"#,
        "disk" => r#"<rect x="4" y="3.500" width="16" height="17" rx="2.500"/><circle cx="12" cy="10.500" r="4"/><path d="M12 10.500h.01M7.500 17.500h4"/>"#,
        "board" => r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 8h5v5H8zM16 8v5M8 16.500h8"/>"#,
        "win" => r#"<path d="M4 5.500l7-1v7H4zM13 4.200l7-1v8.300h-7zM4 13.500h7v7l-7-1zM13 13.500h7v8.300l-7-1z"/>"#,
        "Casual" => r#"<path d="M9 4h6v4h5v6h-4v6H9v-5H4V9h5z"/>"#,
        _ => r#"<path d="M12 4l8 8-8 8-8-8z"/>"#,
    }
}
pub fn svg(k: &str) -> String {
    format!(r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{}</svg>"#, path(k))
}
pub fn glyph(k: &str, s: f64, col: &str, w: f64) -> String {
    format!(r#"<g transform="scale({s:.3}) translate(-12 -12)" fill="none" stroke="{col}" color="{col}" stroke-width="{w}" stroke-linecap="round" stroke-linejoin="round">{}</g>"#, path(k))
}

pub const GENRES: [&str; 16] = ["Action RPG", "RPG", "Roguelike", "Shooter", "Action", "Adventure", "Platformer", "Horror", "Survival", "Strategy", "Simulation", "Fighting", "Racing", "Sports", "Casual", "Other"];
thread_local!(static NAMES: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) });
/// Keeps a name for good, once. There are only ever a few.
fn kept(k: &str) -> &'static str {
    NAMES.with_borrow_mut(|l| l.iter().find(|x| **x == k).copied().unwrap_or_else(|| { let s: &'static str = Box::leak(k.to_string().into_boxed_str()); l.push(s); s }))
}
/// All branches: the genres, and the player's own before "Other".
pub fn branches(games: &[Game]) -> Vec<&'static str> {
    with_own(games.iter().filter(|g| !g.hidden).map(|g| g.branch.as_str()))
}
pub fn with_own<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'static str> {
    let mut own: Vec<&str> = names.filter(|k| !k.is_empty() && !GENRES.contains(k)).collect();
    own.sort_unstable();
    own.dedup();
    let mut l = GENRES.to_vec();
    let last = l.pop();
    l.extend(own.into_iter().map(kept));
    l.extend(last);
    l
}
pub const PROGRESS: [&str; 8] = ["Playing", "Live", "Endless", "Finished", "Paused", "Not started", "Watching", "Abandoned"];
pub const STORES: [&str; 6] = ["Steam", "Epic", "Xbox", "Riot", "Your own", "Tracker"];

pub fn color(k: &str) -> &'static str {
    match k {
        "Action RPG" | "Your own" => "#f0a73a",
        "RPG" => "#a98bff",
        "Roguelike" => "#ff7a5c",
        "Shooter" => "#f2cf3a",
        "Adventure" => "#7fc8e8",
        "Platformer" => "#6fa9ff",
        "Strategy" => "#6fd08a",
        "Simulation" => "#57c7b0",
        "Survival" => "#d99a5b",
        "Horror" => "#e8708c",
        "Action" => "#ff8fa3",
        "Sports" => "#a4d65e",
        "Fighting" => "#d877ff",
        "Racing" => "#e6e1cf",
        "Casual" => "#f0a3dc",
        "Playing" => "#6f9dff",
        "Live" => "#45cf8b",
        "Endless" => "#e58cca",
        "Finished" => "#f3c04b",
        "Paused" => "#e8806a",
        "Watching" => "#b79cf2",
        "Tracker" => "#f3d27a",
        "Steam" => "#7bb8ff",
        "Epic" => "#c9ced6",
        "Xbox" => "#6fd67a",
        "Riot" => "#ff7a7f",
        "" | "Other" | "Not started" | "Abandoned" => "#9aa3b2",
        // a branch of the player's own keeps the colour its name leads to
        k => ["#e0b0ff", "#8be0d4", "#ffb38a", "#c3d46a", "#8fb0ff", "#ff9ecb", "#d8c27a", "#7ad0ff"][hash(k) as usize % 8],
    }
}
fn rgb(h: &str) -> [f64; 3] {
    [1, 3, 5].map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64)
}
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (a, b) = (rgb(a), rgb(b));
    let c: Vec<String> = (0..3).map(|i| format!("{:02x}", (a[i] + (b[i] - a[i]) * t).round() as u8)).collect();
    format!("#{}", c.concat())
}

#[cfg(test)]
pub fn now() -> i64 {
    1_800_000_000
}
#[cfg(not(test))]
pub fn now() -> i64 {
    (js_sys::Date::now() / 1000.0) as i64
}
pub fn hours(min: u64) -> String {
    match min {
        0 => "0 h".into(),
        1..=59 => format!("{min} min"),
        60..=599 => format!("{:.1} h", min as f64 / 60.0).replace(".0 h", " h"),
        _ => format!("{} h", commas(min / 60)),
    }
}
pub fn commas(n: u64) -> String {
    let s = n.to_string();
    s.char_indices().map(|(i, c)| if i > 0 && (s.len() - i) % 3 == 0 { format!(",{c}") } else { c.to_string() }).collect()
}
pub fn date(t: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0));
    let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][d.get_month() as usize % 12];
    let y = js_sys::Date::new_0().get_full_year();
    if d.get_full_year() == y {
        format!("{m} {}", d.get_date())
    } else {
        format!("{m} {}, {}", d.get_date(), d.get_full_year())
    }
}
/// A date such as 2026-12-22 in words. A year alone stays a year.
pub fn day_text(d: &str) -> String {
    if d.len() == 4 { d.into() } else { shared::day(d).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default() }
}
pub fn full_date(t: i64) -> String {
    let d = date(t);
    if d.contains(", ") {
        d
    } else {
        format!("{d}, {}", js_sys::Date::new_0().get_full_year())
    }
}
pub fn ago(t: i64) -> String {
    match (now() - t) / 86400 {
        _ if t <= 0 => "never".into(),
        0 => "today".into(),
        1 => "yesterday".into(),
        n @ 2..=30 => format!("{n} days ago"),
        _ => date(t),
    }
}
pub fn hms(s: u64) -> String {
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
pub fn plat(p: &str) -> &'static str {
    match p {
        "pc" => "PC",
        "ps5" => "PS5",
        "xbox" => "Xbox",
        "switch2" => "Switch 2",
        "switch" => "Switch",
        _ => "Other",
    }
}
pub fn place(g: &Game) -> String {
    if g.src == "Tracker" {
        let names: Vec<&str> = g.plats.iter().map(|p| plat(p)).collect();
        if names.is_empty() { "In your tracker".into() } else { format!("In your tracker, {}", names.join(", ")) }
    } else if g.installed {
        format!("Installed, {}", g.src)
    } else {
        format!("Not installed, {}", g.src)
    }
}
pub const RANKS: [&str; 6] = ["Unlearned", "Novice", "Adept", "Expert", "Master", "Legend"];
pub const STEPS: [u64; 5] = [1, 15, 40, 80, 120];
pub fn rank(g: &Game) -> usize {
    STEPS.iter().filter(|h| g.minutes() >= **h * 60).count()
}
/// A group of the tracker this small is always shown whole.
const SMALL: usize = 8;
/// The games a map has room for: all that are installed, the tracker's small groups whole, then the rest by rank.
pub fn roster<'a>(games: &'a [Game], hide_un: bool, crowd: u32, off: &[String], pins: &[String], room: impl Fn(usize) -> usize) -> Vec<&'a Game> {
    let t = now();
    // a game picked in the search is shown whatever its kind
    let mut v: Vec<&Game> = games.iter().filter(|g| !g.hidden && (pins.contains(&g.id) || !off.iter().any(|k| g.is_kind(k, t)))).collect();
    // the tracker's current games come before old ones that were merely played a lot
    let rank = |g: &Game| (g.installed, g.site > 0 && matches!(g.status.as_str(), "Playing" | "Paused" | "Live" | "Endless" | "Planned"), g.site > 0, g.minutes());
    v.sort_by(|a, b| rank(b).cmp(&rank(a)).then(a.title.cmp(&b.title)));
    let on = v.iter().filter(|g| g.installed).count();
    let away = |g: &Game| !g.installed && g.site > 0;
    let whole = |g: &Game| away(g) && v.iter().filter(|x| away(x) && x.status == g.status).count() <= SMALL;
    let keep: Vec<bool> = v.iter().map(|g| g.installed || !hide_un && (crowd > 1 || crowd == 1 && g.site > 0 || whole(g))).collect();
    let mut left = if hide_un { 0 } else { room(on).saturating_sub(keep.iter().filter(|k| **k).count() - on) };
    v.into_iter()
        .zip(keep)
        .filter(|(g, k)| {
            let fits = !k && left > 0;
            left -= fits as usize;
            *k || fits || pins.contains(&g.id)
        })
        .map(|x| x.0)
        .collect()
}
pub fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.into()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>().trim_end())
    }
}
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
/// The outline a game has on the tree.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    /// A game of any size, and a live one
    Hex,
    Gem,
    /// Told by size: a disc, a diamond and a star
    Indie,
    Aa,
    Aaa,
}
pub fn form(g: &Game, by_size: bool) -> Form {
    match (by_size, g.tier()) {
        (false, _) => if g.live() { Form::Gem } else { Form::Hex },
        (_, "aaa") => Form::Aaa,
        (_, "aa") => Form::Aa,
        _ => Form::Indie,
    }
}
pub fn shape(f: Form, r: f64) -> String {
    let ring = |n: usize, far: &dyn Fn(usize) -> f64| {
        let p: Vec<String> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU / n as f64 * i as f64 - std::f64::consts::FRAC_PI_2;
                format!("{:.1} {:.1}", a.cos() * r * far(i), a.sin() * r * far(i))
            })
            .collect();
        format!("M{}Z", p.join("L"))
    };
    match f {
        Form::Gem | Form::Aa => ring(4, &|_| 1.12),
        Form::Hex => ring(6, &|_| 1.08),
        Form::Aaa => ring(12, &|i| if i % 2 == 0 { 1.3 } else { 0.88 }),
        Form::Indie => format!("M0 {0:.1}A{r:.1} {r:.1} 0 1 1 0 {r:.1}A{r:.1} {r:.1} 0 1 1 0 {0:.1}Z", -r),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_groups_are_shown_whole() {
        let g = |i: usize, status: &str, installed: bool| Game { id: format!("{status}{i}"), title: format!("{i:02}"), status: status.into(), site: i as u32 + 1, installed, ..Default::default() };
        let mut l: Vec<Game> = (0..34).map(|i| g(i, "Planned", false)).collect();
        l.extend((0..4).map(|i| g(i, "Abandoned", false)));
        l.extend((0..69).map(|i| g(i, "Finished", false)));
        l.extend((0..20).map(|i| g(i, "Playing", true)));
        let count = |hide: bool, pins: &[String], s: &str| roster(&l, hide, 0, &[], pins, |on| 42 - on).iter().filter(|g| g.status == s).count();
        assert_eq!((count(false, &[], "Playing"), count(false, &[], "Abandoned"), count(false, &[], "Planned"), count(false, &[], "Finished")), (20, 4, 18, 0));
        let mut m = l.clone();
        m.push(Game { id: "old".into(), title: "old".into(), ..Default::default() });
        let all = |crowd: u32, hide: bool| roster(&m, hide, crowd, &[], &[], |on| 42usize.saturating_sub(on)).len();
        assert_eq!((all(1, false), all(2, false), all(2, true)), (127, 128, 20));
        let sifted = |off: &[&str], pins: &[String]| roster(&m, false, 1, &off.iter().map(|k| k.to_string()).collect::<Vec<_>>(), pins, |on| 42usize.saturating_sub(on)).len();
        assert_eq!((sifted(&["Planned"], &[]), sifted(&["Planned", "Finished"], &[]), sifted(&["away"], &[]), sifted(&["away"], &["Finished3".into()])), (93, 25, 20, 21));
        assert_eq!((count(true, &[], "Abandoned"), count(true, &["Finished3".into()], "Finished")), (0, 1));
    }
}
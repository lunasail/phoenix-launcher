//! What's going on right now: friends who are playing, the weather outside and how full the controller is.
use crate::{scan, tracker, unix, Store};
use serde_json::Value;
use shared::{Friend, Friends, Game, Power, Sky};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

// ---- friends

/// The Steam account used last on this PC.
fn me() -> Option<String> {
    let f = scan::steam_path()?.join("config\\loginusers.vdf");
    who(&String::from_utf8_lossy(&std::fs::read(f).ok()?))
}
fn who(text: &str) -> Option<String> {
    let v = scan::Vdf::parse(text);
    let l = &v.at(&["users"])?.kids;
    let good = |id: &str| id.len() == 17 && id.starts_with("7656") && id.bytes().all(|b| b.is_ascii_digit());
    let last = |u: &scan::Vdf| (u.s(&["MostRecent"]) == "1", u.s(&["Timestamp"]).parse::<i64>().unwrap_or(0));
    l.iter().filter(|x| good(&x.0)).max_by_key(|x| last(&x.1)).map(|x| x.0.clone())
}

fn squash(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}
/// Turns the website's answer into friends, each with the game from this list they are in, if it's there.
fn read(v: &Value, games: &[Game]) -> Friends {
    if v["ready"] != true {
        return Friends { why: "key".into(), ..Default::default() };
    }
    if v["private"] == true {
        return Friends { why: "private".into(), ..Default::default() };
    }
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    let mut list: Vec<Friend> = v["friends"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            let (app, title) = (x["game"].as_u64().unwrap_or(0) as u32, s(x, "title"));
            let name = squash(&title);
            let g = games.iter().find(|g| app > 0 && g.steam_id == app).or_else(|| games.iter().find(|g| !name.is_empty() && squash(&g.title) == name));
            let face = s(x, "face");
            Friend { id: s(x, "id"), name: s(x, "name"), face: if face.starts_with("https://") { face } else { String::new() }, online: x["online"] == true, title, game: g.map(|g| g.id.clone()).unwrap_or_default() }
        })
        .collect();
    list.sort_by(|a, b| (a.title.is_empty(), !a.online, a.name.to_lowercase()).cmp(&(b.title.is_empty(), !b.online, b.name.to_lowercase())));
    Friends { ok: true, list, ..Default::default() }
}

/// Asked for by a window that is on screen. Whatever asks, the website hears from this PC once in 75 seconds at most.
#[tauri::command(async)]
pub fn friends(app: AppHandle, st: State<Store>) -> Friends {
    let mut last = st.friends.lock().unwrap();
    if !st.data.lock().unwrap().settings.friends {
        *last = Default::default();
        return Friends { why: "off".into(), ..Default::default() };
    }
    if unix() - last.0 < 75 {
        return last.1.clone();
    }
    let Some(key) = st.key.lock().unwrap().clone() else { return Friends { why: "link".into(), ..Default::default() } };
    let Some(id) = me() else { return Friends { why: "steam".into(), ..Default::default() } };
    let new = match tracker::call("GET", &format!("/friends?me={id}"), Some(&key), None, 15) {
        Ok(v) => read(&v, &crate::shown(&st.data.lock().unwrap())),
        // a hiccup keeps what was known, but nobody is shown playing for hours
        Err(_) if last.1.ok && unix() - last.0 < 300 => return last.1.clone(),
        Err(e) => Friends { why: if e == tracker::OLD { "site".into() } else { "away".into() }, ..Default::default() },
    };
    let news = last.1 != new;
    *last = (unix(), new.clone());
    if news {
        let _ = app.emit("friends", new.clone());
    }
    new
}

/// The part of Steam that shows a friend. Only a real account number gets there.
fn door(id: &str, chat: bool) -> Option<String> {
    (id.len() == 17 && id.starts_with("7656") && id.bytes().all(|b| b.is_ascii_digit())).then(|| if chat { format!("steam://friends/message/{id}") } else { format!("steam://url/SteamIDPage/{id}") })
}
#[tauri::command(async)]
pub fn friend(id: String, chat: bool) -> Result<(), String> {
    crate::pc::open(&door(&id, chat).ok_or("Steam doesn't know this friend.")?, "", "").map_err(|_| "Steam couldn't be opened.".into())
}

// ---- weather

fn get(url: &str, q: &[(&str, &str)]) -> Result<Value, String> {
    let mut r = ureq::get(url);
    for (k, v) in q {
        r = r.query(*k, *v);
    }
    let mut a = r.config().timeout_global(Some(Duration::from_secs(12))).build().call().map_err(|_| "The weather service can't be reached.")?;
    a.body_mut().with_config().limit(1_000_000).read_json().map_err(|_| "The weather service sent something Phoenix couldn't read.".into())
}
/// Places by a name the player typed.
#[tauri::command(async)]
pub fn places(name: String) -> Result<Vec<(String, f64, f64)>, String> {
    let v = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", name.trim()), ("count", "5"), ("language", "en"), ("format", "json")])?;
    let near = |x: f64| (x * 10.0).round() / 10.0;
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let mut t = vec![p["name"].as_str()?];
            t.extend([&p["admin1"], &p["country"]].into_iter().filter_map(|x| x.as_str()).filter(|x| *x != p["name"]));
            // a tenth of a degree is about 10 km, near enough for weather
            Some((t.join(", "), near(p["latitude"].as_f64()?), near(p["longitude"].as_f64()?)))
        })
        .collect())
}
/// The world's weather codes, turned into what Atlas can draw.
fn kind(code: i64) -> &'static str {
    match code {
        0 | 1 => "clear",
        45 | 48 => "fog",
        51..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "storm",
        _ => "cloud",
    }
}
fn sky_of(v: &Value) -> Option<Sky> {
    let c = &v["current"];
    let code = c["weather_code"].as_i64()?;
    Some(Sky { kind: kind(code).into(), hard: matches!(code, 55 | 57 | 65 | 67 | 75 | 82 | 86 | 96 | 99), night: c["is_day"].as_i64() == Some(0), temp: c["temperature_2m"].as_f64()?.round() as i32, wind: c["wind_speed_10m"].as_f64().unwrap_or(0.0) as u32 })
}
/// Nothing is asked until the player has set a place.
#[tauri::command(async)]
pub fn sky(st: State<Store>) -> Option<Sky> {
    let at = st.data.lock().unwrap().settings.spot?;
    let mut last = st.sky.lock().unwrap();
    if last.1 == Some(at) && unix() - last.0 < 1200 {
        return last.2.clone();
    }
    let new = get("https://api.open-meteo.com/v1/forecast", &[("latitude", &format!("{:.1}", at.0)), ("longitude", &format!("{:.1}", at.1)), ("current", "temperature_2m,weather_code,is_day,wind_speed_10m")]).ok().and_then(|v| sky_of(&v));
    // a failed try waits a few minutes, not twenty
    *last = (if new.is_some() { unix() } else { unix() - 1000 }, Some(at), new.clone());
    new
}

// ---- controller

#[tauri::command(async)]
pub fn power() -> Option<Power> {
    fine().or_else(rough)
}
/// The exact charge, which most wireless controllers tell Windows.
fn fine() -> Option<Power> {
    use windows::Gaming::Input::RawGameController;
    use windows::System::Power::BatteryStatus;
    let l = RawGameController::RawGameControllers().ok()?;
    (0..l.Size().ok()?).filter_map(|i| {
        let r = l.GetAt(i).ok()?.TryGetBatteryReport().ok()?;
        let s = r.Status().ok()?;
        if s == BatteryStatus::NotPresent {
            return None;
        }
        let v = |x: windows::core::Result<windows::Foundation::IReference<i32>>| x.and_then(|x| x.Value()).ok();
        let (left, full) = (v(r.RemainingCapacityInMilliwattHours())?, v(r.FullChargeCapacityInMilliwattHours())?);
        (full > 0).then(|| Power { pct: (left as f64 / full as f64 * 100.0).round().clamp(0.0, 100.0) as u32, rough: false, plugged: s != BatteryStatus::Discharging })
    }).min_by_key(|p| p.pct)
}
/// Four steps, for controllers that say no more than that.
fn rough() -> Option<Power> {
    use windows_sys::Win32::UI::Input::XboxController::*;
    (0..4).filter_map(|i| unsafe {
        let mut b: XINPUT_BATTERY_INFORMATION = std::mem::zeroed();
        if XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) != 0 {
            return None;
        }
        match b.BatteryType {
            BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH => Some(Power { pct: [5, 25, 60, 100][(b.BatteryLevel as usize).min(3)], rough: true, plugged: false }),
            _ => None,
        }
    }).min_by_key(|p| p.pct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn finds_the_account_used_last() {
        let t = r#""users" { "76561198000000001" { "AccountName" "a" "MostRecent" "0" "Timestamp" "9" } "76561198000000002" { "MostRecent" "1" "Timestamp" "5" } "x" { "MostRecent" "1" } }"#;
        assert_eq!(who(t).as_deref(), Some("76561198000000002"));
        assert_eq!(who(r#""users" { }"#), None);
    }

    #[test]
    fn only_account_numbers_reach_steam() {
        assert_eq!(door("76561198000000001", true).unwrap(), "steam://friends/message/76561198000000001");
        assert_eq!(door("76561198000000001", false).unwrap(), "steam://url/SteamIDPage/76561198000000001");
        assert!(["", "76561198", "7656119800000000/", "12345678901234567", "76561198000000001 "].iter().all(|x| door(x, true).is_none()));
    }

    #[test]
    fn friends_find_their_game() {
        let g = |id: &str, title: &str, steam: u32| Game { id: id.into(), title: title.into(), steam_id: steam, ..Default::default() };
        let games = [g("steam:570", "Dota 2", 570), g("riot:val", "VALORANT", 0)];
        let f = |name: &str, game: u32, title: &str| json!({"id": "1", "name": name, "face": "https://x/y.jpg", "online": true, "game": game, "title": title});
        let v = json!({"ready": true, "friends": [f("zoe", 0, ""), f("Bo", 570, "Dota 2"), f("Al", 0, "Valorant"), f("Cy", 99, "Unknown"), {"id": "2", "name": "off", "face": "http://bad", "online": false}]});
        let r = read(&v, &games);
        assert_eq!(r.list.iter().map(|f| (f.name.as_str(), f.game.as_str())).collect::<Vec<_>>(), [("Al", "riot:val"), ("Bo", "steam:570"), ("Cy", ""), ("zoe", ""), ("off", "")]);
        assert!(r.list[4].face.is_empty());
        assert_eq!(read(&json!({"ready": false}), &games).why, "key");
        assert_eq!(read(&json!({"ready": true, "private": true}), &games).why, "private");
    }

    #[test]
    fn weather_codes_make_sense() {
        assert_eq!([0, 3, 48, 63, 75, 81, 86, 99].map(kind), ["clear", "cloud", "fog", "rain", "snow", "rain", "snow", "storm"]);
        let s = sky_of(&json!({"current": {"temperature_2m": -1.6, "weather_code": 75, "is_day": 0, "wind_speed_10m": 12.3}})).unwrap();
        assert_eq!((s.kind.as_str(), s.hard, s.night, s.temp, s.wind), ("snow", true, true, -2, 12));
        assert!(sky_of(&json!({})).is_none());
    }
}

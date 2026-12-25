//! What goes on around a game: its servers, how many people play, its season and what changed lately.
//! Only public pages are read, and only the game's number or name is ever sent.
use crate::{online, shown, unix, Store};
use serde_json::Value;
use shared::{day, News, Pulse};
use std::time::Duration;
use tauri::State;

fn page(url: &str) -> Option<String> {
    ureq::get(url).config().timeout_global(Some(Duration::from_secs(12))).build().call().ok()?.body_mut().with_config().limit(4_000_000).read_to_string().ok()
}
fn json(url: &str) -> Option<Value> {
    serde_json::from_str(&page(url)?).ok()
}
/// Seconds for a time such as 2026-12-22T18:30:00.
fn when(t: &str) -> i64 {
    let n = |a: usize| t.get(a..a + 2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    t.get(..10).and_then(day).map(|d| d * 86400 + n(11) * 3600 + n(14) * 60).unwrap_or(0)
}

/// The Riot server this PC plays on, such as euw1. Only the line with the region is looked at.
fn region() -> String {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default();
    region_in(&std::fs::read_to_string(std::path::Path::new(&base).join("Riot Games\\Riot Client\\Config\\RiotClientSettings.yaml")).unwrap_or_default())
}
fn region_in(yaml: &str) -> String {
    let r = yaml.lines().find_map(|l| l.trim().strip_prefix("region:")).map(|r| r.trim().trim_matches('"').to_lowercase()).unwrap_or_default();
    match r.as_str() {
        "na" | "br" | "euw" | "jp" | "oc" | "tr" | "ph" | "sg" | "th" | "tw" | "vn" | "me" => format!("{r}1").replace("ph1", "ph2").replace("sg1", "sg2").replace("th1", "th2").replace("tw1", "tw2").replace("vn1", "vn2"),
        "eune" => "eun1".into(),
        "lan" => "la1".into(),
        "las" => "la2".into(),
        "" => "na1".into(),
        r if r.len() < 6 && r.chars().all(|c| c.is_ascii_alphanumeric()) => r.into(),
        _ => "na1".into(),
    }
}
/// VALORANT has fewer, larger regions.
fn shard(r: &str) -> &'static str {
    match r {
        "euw1" | "eun1" | "tr1" | "ru" | "me1" => "eu",
        "na1" => "na",
        "br1" => "br",
        "la1" | "la2" => "latam",
        "kr" => "kr",
        _ => "ap",
    }
}
/// Riot leaves small issues up for months, so only fresh and serious ones count as trouble.
fn riot(v: &Value, now: i64) -> (String, String) {
    let words = |x: &Value| {
        let l = x["titles"].as_array().cloned().unwrap_or_default();
        l.iter().find(|t| t["locale"] == "en_US").or(l.first()).and_then(|t| t["content"].as_str()).unwrap_or("").trim().to_string()
    };
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    if let Some(m) = list("maintenances").iter().find(|m| m["maintenance_status"] == "in_progress") {
        return ("down".into(), Some(words(m)).filter(|w| !w.is_empty()).unwrap_or("Maintenance".into()));
    }
    let fresh = |x: &Value| {
        let t = x["updates"].as_array().into_iter().flatten().map(|u| when(u["created_at"].as_str().unwrap_or(""))).chain([when(x["created_at"].as_str().unwrap_or("")), when(x["updated_at"].as_str().unwrap_or(""))]).max().unwrap_or(0);
        now - t < 2 * 86400
    };
    match list("incidents").iter().find(|x| fresh(x) && matches!(x["incident_severity"].as_str(), Some("warning" | "critical"))) {
        Some(x) => ("trouble".into(), words(x)),
        None => ("up".into(), String::new()),
    }
}
/// Epic's own page has one line for all of Fortnite.
fn epic(v: &Value) -> (String, String) {
    let one = v["components"].as_array().into_iter().flatten().find(|c| c["name"] == "Fortnite").map(|c| c["status"].as_str().unwrap_or("")).unwrap_or("");
    let (a, b) = match one {
        "operational" => ("up", ""),
        "under_maintenance" => ("down", "Maintenance"),
        "major_outage" => ("down", "Fortnite is down"),
        "partial_outage" => ("trouble", "Parts of Fortnite are down"),
        "degraded_performance" => ("trouble", "Slower than usual"),
        _ => ("", ""),
    };
    (a.into(), b.into())
}
/// The list a Riot news page carries inside itself.
fn articles(html: &str, home: &str) -> Vec<News> {
    fn walk(v: &Value, home: &str, out: &mut Vec<News>) {
        match v {
            Value::Object(m) => {
                if let (Some(t), Some(d), Some(u)) = (v["title"].as_str(), v["publishedAt"].as_str(), v["action"]["payload"]["url"].as_str()) {
                    let url = if u.starts_with('/') { format!("{home}{u}") } else { u.into() };
                    if url.starts_with("https://") && !out.iter().any(|n| n.url == url) {
                        out.push(News { title: t.trim().into(), date: when(d), feed: "Riot Games".into(), url, patch: true });
                    }
                }
                m.values().for_each(|x| walk(x, home, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, home, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Some(t) = html.split_once("__NEXT_DATA__").and_then(|x| x.1.split_once('>')).and_then(|x| x.1.split("</script>").next()) {
        walk(&serde_json::from_str(t).unwrap_or_default(), home, &mut out);
    }
    out.sort_by_key(|n| std::cmp::Reverse(n.date));
    out.truncate(20);
    out
}
/// The act that is running now.
fn act(v: &Value, now: i64) -> Option<(String, i64)> {
    let all = v["data"].as_array()?;
    let span = |s: &Value| (when(s["startTime"].as_str().unwrap_or("")), when(s["endTime"].as_str().unwrap_or("")));
    let s = all.iter().find(|s| s["type"].as_str().is_some_and(|t| t.ends_with("::Act")) && (span(s).0..span(s).1).contains(&now))?;
    // "ACT VI" reads better as "Act VI"
    let name = s["displayName"].as_str().unwrap_or("Act").replace("ACT", "Act");
    Some((name, span(s).1))
}

fn read(title: &str, steam: u32, served: bool) -> Pulse {
    let now = unix();
    let mut p = Pulse::default();
    std::thread::scope(|t| match title {
        "leagueoflegends" | "valorant" => {
            let lol = title.starts_with('l');
            let r = region();
            let at = if lol { r.clone() } else { shard(&r).into() };
            let a = t.spawn(move || json(&if lol { format!("https://lol.secure.dyn.riotcdn.net/channels/public/x/status/{at}.json") } else { format!("https://valorant.secure.dyn.riotcdn.net/channels/public/x/status/{at}.json") }));
            let b = t.spawn(move || {
                let home = if lol { "https://www.leagueoflegends.com" } else { "https://playvalorant.com" };
                page(&format!("{home}/en-us/news/tags/patch-notes/")).map(|h| articles(&h, home)).unwrap_or_default()
            });
            let c = t.spawn(move || if lol { None } else { act(&json("https://valorant-api.com/v1/seasons")?, now) });
            if let Ok(Some(v)) = a.join() {
                (p.state, p.word) = riot(&v, now);
                p.place = v["name"].as_str().unwrap_or("").into();
            }
            p.patches = b.join().unwrap_or_default();
            p.season = c.join().unwrap_or_default();
        }
        "fortnite" => {
            if let Some(v) = json("https://status.epicgames.com/api/v2/summary.json") {
                (p.state, p.word) = epic(&v);
            }
        }
        _ if steam > 0 => {
            let a = t.spawn(move || online::patches(steam).unwrap_or_default());
            if served {
                p.players = online::players(steam).unwrap_or(0);
            }
            p.patches = a.join().unwrap_or_default();
        }
        _ => {}
    });
    p
}

/// Asked for when a game is looked at. The answer is kept for five minutes.
#[tauri::command(async)]
pub fn pulse(st: State<Store>, id: String) -> Pulse {
    let g = {
        let d = st.data.lock().unwrap();
        if !d.settings.online {
            return Pulse::default();
        }
        shown(&d).into_iter().find(|g| g.id == id)
    };
    let Some(g) = g else { return Pulse::default() };
    if let Some((_, p)) = st.pulses.lock().unwrap().get(&id).filter(|x| unix() - x.0 < 300) {
        return p.clone();
    }
    let p = read(&online::plain(&g.title), g.steam_id, g.served());
    if p != Pulse::default() {
        st.pulses.lock().unwrap().insert(id, (unix(), p.clone()));
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn old_issues_are_no_trouble() {
        let t = when("2026-12-22T12:00:00Z");
        let x = |at: &str, how: &str| json!({"maintenances": [], "incidents": [{"created_at": at, "incident_severity": how, "titles": [{"locale": "de_DE", "content": "Nein"}, {"locale": "en_US", "content": "Login issues"}], "updates": []}]});
        assert_eq!(riot(&x("2026-03-02T08:20:51.7", "critical"), t).0, "up");
        assert_eq!(riot(&x("2026-12-22T08:20:51.7", "critical"), t), ("trouble".into(), "Login issues".into()));
        assert_eq!(riot(&x("2026-12-22T08:20:51.7", "info"), t).0, "up");
        assert_eq!(riot(&json!({"maintenances": [{"maintenance_status": "in_progress", "titles": []}]}), t), ("down".into(), "Maintenance".into()));
        assert_eq!(epic(&json!({"components": [{"name": "Rocket League", "status": "major_outage"}, {"name": "Fortnite", "status": "operational"}]})).0, "up");
    }
    #[test]
    fn regions_are_understood() {
        assert_eq!((region_in("install:\n    globals:\n        region: \"EUW1\"").as_str(), region_in("region: \"EUNE\"").as_str(), region_in("").as_str(), region_in("region: \"../../x\"").as_str()), ("euw1", "eun1", "na1", "na1"));
        assert_eq!((shard("euw1"), shard("jp1")), ("eu", "ap"));
    }
    #[test]
    fn notes_and_acts_are_read() {
        let h = r#"<script id="__NEXT_DATA__" type="application/json">{"a":[{"title":"Old","publishedAt":"2026-11-08T19:00:00.000Z","action":{"payload":{"url":"/en-us/a"}}},{"title":"Patch 26.24","publishedAt":"2026-12-08T19:30:00.000Z","action":{"payload":{"url":"/en-us/b"}}},{"title":"x","publishedAt":"2026-12-08","action":{"payload":{"url":"javascript:1"}}}]}</script>"#;
        let l = articles(h, "https://x.com");
        assert_eq!((l.len(), l[0].title.as_str(), l[0].url.as_str(), l[0].date % 86400), (2, "Patch 26.24", "https://x.com/en-us/b", 70200));
        let v = json!({"data": [{"displayName": "Season 26", "type": null, "startTime": "2026-01-01T00:00:00Z", "endTime": "2027-01-06T00:00:00Z"}, {"displayName": "ACT VI", "type": "EAresSeasonType::Act", "startTime": "2026-11-01T00:00:00Z", "endTime": "2027-01-06T00:00:00Z"}]});
        assert_eq!(act(&v, when("2026-12-22T00:00:00Z")), Some(("Act VI".into(), when("2027-01-06T00:00:00Z"))));
    }
}
//! Achievements, read from the files Steam keeps on this PC. No sign-in and no key needed.
use shared::{Deed, Deeds};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Valve's text format again, but as bytes.
#[derive(Debug, PartialEq)]
enum Bin {
    Map(Vec<(String, Bin)>),
    Text(String),
    Num(i64),
}
impl Bin {
    fn read(b: &[u8]) -> Option<Bin> {
        let mut i = 0;
        Self::map(b, &mut i, 0)
    }
    fn word(b: &[u8], i: &mut usize) -> Option<String> {
        let n = b.get(*i..)?.iter().position(|c| *c == 0)?;
        let s = String::from_utf8_lossy(&b[*i..*i + n]).into_owned();
        *i += n + 1;
        Some(s)
    }
    fn map(b: &[u8], i: &mut usize, deep: usize) -> Option<Bin> {
        if deep > 32 {
            return None;
        }
        let mut out = vec![];
        while let Some(t) = b.get(*i).copied() {
            *i += 1;
            if t == 8 {
                break;
            }
            let k = Self::word(b, i)?;
            let mut take = |n: usize| {
                let s = b.get(*i..*i + n)?;
                *i += n;
                Some(s)
            };
            let v = match t {
                0 => Self::map(b, i, deep + 1)?,
                1 => Bin::Text(Self::word(b, i)?),
                2 | 4 | 6 => Bin::Num(i32::from_le_bytes(take(4)?.try_into().ok()?) as i64),
                3 => Bin::Num(f32::from_le_bytes(take(4)?.try_into().ok()?) as i64),
                7 | 10 => Bin::Num(i64::from_le_bytes(take(8)?.try_into().ok()?)),
                _ => return None,
            };
            out.push((k, v));
        }
        Some(Bin::Map(out))
    }
    fn kids(&self) -> &[(String, Bin)] {
        if let Bin::Map(m) = self { m } else { &[] }
    }
    fn at(&self, k: &str) -> Option<&Bin> {
        self.kids().iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| &x.1)
    }
    /// A text, or its English version when there is one per language.
    fn text(&self, k: &str) -> String {
        match self.at(k) {
            Some(Bin::Text(t)) => t.clone(),
            Some(Bin::Num(n)) => n.to_string(),
            Some(m @ Bin::Map(l)) => match m.at("english") {
                Some(Bin::Text(t)) => t.clone(),
                _ => l.iter().find_map(|x| if let (true, Bin::Text(t)) = (x.0 != "token", &x.1) { Some(t.clone()) } else { None }).unwrap_or_default(),
            },
            None => String::new(),
        }
    }
    fn num(&self) -> i64 {
        match self {
            Bin::Num(n) => *n,
            Bin::Text(t) => t.parse().unwrap_or(0),
            _ => 0,
        }
    }
}

fn icon(app: u32, f: &str) -> String {
    match f {
        "" => String::new(),
        f if f.starts_with("https://") => f.into(),
        f => format!("https://shared.steamstatic.com/community_assets/images/apps/{app}/{f}{}", if f.contains('.') { "" } else { ".jpg" }),
    }
}

/// What the game has, and which of it the player got. `rare` is how many percent of all players have each.
fn list(app: u32, schema: &[u8], mine: Option<&[u8]>, rare: &HashMap<String, f32>) -> Vec<Deed> {
    let Some(s) = Bin::read(schema) else { return vec![] };
    let mine = mine.and_then(Bin::read);
    let mine = mine.as_ref().and_then(|m| m.at("cache"));
    let Some(stats) = s.kids().first().and_then(|x| x.1.at("stats")) else { return vec![] };
    let mut out = vec![];
    for (n, stat) in stats.kids() {
        let Some(bits) = stat.at("bits") else { continue };
        let me = mine.and_then(|m| m.at(n));
        let data = me.and_then(|m| m.at("data")).map(Bin::num).unwrap_or(0);
        for (bit, a) in bits.kids() {
            let Some(d) = a.at("display") else { continue };
            let k = bit.parse::<u32>().unwrap_or(0).min(63);
            let got = data >> k & 1 == 1;
            let id = a.text("name");
            let hidden = d.text("hidden") == "1";
            let at = me.and_then(|m| m.at("AchievementTimes")).and_then(|t| t.at(bit)).map(Bin::num).unwrap_or(0);
            let name = Some(d.text("name")).filter(|t| !t.is_empty()).unwrap_or(id.clone());
            out.push(Deed { name, desc: if hidden && !got { String::new() } else { d.text("desc") }, got, at: if got { at } else { 0 }, hidden, pct: rare.get(&id).copied().unwrap_or(0.0), icon: icon(app, &d.text(if got { "icon" } else { "icon_gray" })) });
        }
    }
    out
}

/// Steam's library page keeps a shorter list, used while the full one isn't there.
fn short(app: u32, json: &str) -> Option<Deeds> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let a = v.as_array()?.iter().find(|x| x[0] == "achievements")?;
    let a = &a[1]["data"];
    let mut l: Vec<Deed> = vec![];
    for k in ["vecHighlight", "vecAchievedHidden", "vecUnachieved"] {
        for x in a[k].as_array().into_iter().flatten() {
            let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
            let (got, hidden) = (x["bAchieved"].as_bool().unwrap_or(false), x["bHidden"].as_bool().unwrap_or(false));
            let d = Deed { name: s("strName"), desc: if hidden && !got { String::new() } else { s("strDescription") }, got, at: x["rtUnlocked"].as_i64().unwrap_or(0), hidden, pct: x["flAchieved"].as_f64().unwrap_or(0.0) as f32, icon: icon(app, &s("strImage")) };
            if !d.name.is_empty() && !l.iter().any(|y| y.name == d.name) {
                l.push(d);
            }
        }
    }
    Some(Deeds { got: a["nAchieved"].as_u64()? as u32, total: a["nTotal"].as_u64()? as u32, list: sorted(l) }).filter(|d| d.total > 0)
}
/// The newest first, then what is still open, the most common first.
fn sorted(mut l: Vec<Deed>) -> Vec<Deed> {
    l.sort_by(|a, b| b.got.cmp(&a.got).then(b.at.cmp(&a.at)).then(b.pct.total_cmp(&a.pct)));
    l
}
fn newest(l: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    l.filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).max_by_key(|x| x.0).map(|x| x.1)
}
fn inside(d: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path())
}

pub fn read(app: u32, rare: &HashMap<String, f32>) -> Deeds {
    let Some(root) = crate::scan::steam_path() else { return Deeds::default() };
    let dir = root.join("appcache\\stats");
    let end = format!("_{app}.bin");
    let mine = newest(inside(&dir).filter(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("UserGameStats_") && n.ends_with(&end) }))).and_then(|p| fs::read(p).ok());
    if let Ok(s) = fs::read(dir.join(format!("UserGameStatsSchema_{app}.bin"))) {
        let l = list(app, &s, mine.as_deref(), rare);
        if !l.is_empty() {
            return Deeds { got: l.iter().filter(|d| d.got).count() as u32, total: l.len() as u32, list: sorted(l) };
        }
    }
    newest(inside(&root.join("userdata")).map(|u| u.join(format!("config\\librarycache\\{app}.json")))).and_then(|p| short(app, &fs::read_to_string(p).ok()?)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(k: &str, v: &str) -> Vec<u8> {
        [&[1], k.as_bytes(), &[0], v.as_bytes(), &[0]].concat()
    }
    fn num(k: &str, v: i32) -> Vec<u8> {
        [&[2], k.as_bytes(), &[0], &v.to_le_bytes()[..]].concat()
    }
    fn map(k: &str, v: &[Vec<u8>]) -> Vec<u8> {
        [&[0], k.as_bytes(), &[0], &v.concat()[..], &[8]].concat()
    }

    #[test]
    fn reads_what_steam_keeps() {
        let deed = |n: &str, name: &str, hidden: &str| map(n, &[text("name", &format!("ID_{n}")), map("display", &[map("name", &[text("token", "T"), text("english", name)]), map("desc", &[text("english", "How")]), text("hidden", hidden), text("icon", "a.jpg"), text("icon_gray", "b.jpg")])]);
        let s = map("7", &[text("gamename", "X"), map("stats", &[map("1", &[map("bits", &[deed("0", "First", "0"), deed("1", "Second", "0"), deed("31", "Secret", "1")])]), map("2", &[text("type", "1")])])]);
        let m = map("cache", &[num("crc", 5), map("1", &[num("data", 2), map("AchievementTimes", &[num("1", 1000)])])]);
        let l = sorted(list(7, &s, Some(&m), &HashMap::from([("ID_31".into(), 4.5)])));
        assert_eq!(l.iter().map(|d| (d.name.as_str(), d.got, d.at)).collect::<Vec<_>>(), [("Second", true, 1000), ("Secret", false, 0), ("First", false, 0)]);
        assert_eq!((l[1].desc.as_str(), l[1].pct, l[2].desc.as_str()), ("", 4.5, "How"));
        assert!(l[0].icon.ends_with("/7/a.jpg") && l[2].icon.ends_with("/7/b.jpg"));
        assert!(list(7, &s, None, &HashMap::new()).iter().all(|d| !d.got));
        // a file that is cut off gives nothing instead of a crash
        for n in 0..s.len() {
            list(7, &s[..n], Some(&m[..n.min(m.len())]), &HashMap::new());
        }
    }

    #[test]
    fn the_short_list_helps_out() {
        let j = r#"[["other",{}],["achievements",{"version":2,"data":{"nAchieved":1,"nTotal":9,"vecHighlight":[{"strName":"A","strDescription":"d","bAchieved":true,"rtUnlocked":5}],"vecUnachieved":[{"strName":"B","bHidden":true,"strDescription":"no","flAchieved":12.5}]}}]]"#;
        let d = short(1, j).unwrap();
        assert_eq!((d.got, d.total, d.list.len(), d.list[0].name.as_str(), d.list[1].desc.as_str()), (1, 9, 2, "A", ""));
        assert!(short(1, "[]").is_none() && short(1, "x").is_none());
    }
}

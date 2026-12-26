//! CurseForge: searching, the pages of mods, and their files. The key is CURSEFORGE_KEY in start.rs,
//! and it only ever goes to CurseForge. Its things carry "cf:" in front of their number.
use super::rinth::{date, day, size, Ver, AGENT};
use super::start::CURSEFORGE_KEY;
use super::{lock, md};
use serde_json::{json, Value};
use shared::craft::*;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const API: &str = "https://api.curseforge.com/v1";
const MINECRAFT: u32 = 432;
const PICS: &str = "https://media.forgecdn.net/";
/// What kind each project is and where its page is, for as long as Phoenix runs
static KNOWN: LazyLock<Mutex<HashMap<u32, (u32, String)>>> = LazyLock::new(Default::default);
/// What was read about projects lately, so a long list isn't asked for twice
static HITS: LazyLock<Mutex<HashMap<u32, Hit>>> = LazyLock::new(Default::default);

pub const KEYLESS: &str = "CurseForge's search isn't in this version of Phoenix.";

/// A stand-in on this PC while testing.
fn stand_in() -> Option<String> {
    std::env::var("PHOENIX_CURSE").ok().filter(|u| u.starts_with("http://localhost:"))
}
fn at(url: &str) -> String {
    match stand_in() {
        Some(b) => format!("{b}/{}", url.trim_start_matches("https://")),
        None => url.into(),
    }
}
fn key() -> Option<&'static str> {
    Some(CURSEFORGE_KEY.trim()).filter(|k| !k.is_empty())
}
pub fn ready() -> bool {
    key().is_some()
}
const REFUSED: &str = "CurseForge doesn't accept Phoenix's key.";
fn ask(path: &str, q: &[(&str, String)], body: Option<Value>) -> Result<Value, String> {
    ask_with(key().ok_or(KEYLESS)?, path, q, body)
}
fn ask_with(k: &str, path: &str, q: &[(&str, String)], body: Option<Value>) -> Result<Value, String> {
    let url = at(&format!("{API}{path}"));
    for n in 0..3 {
        let limit = Some(Duration::from_secs(45));
        let r = match &body {
            Some(b) => ureq::post(&url).header("User-Agent", AGENT).header("x-api-key", k).config().max_redirects(0).timeout_global(limit).http_status_as_error(false).build().send_json(b),
            None => {
                let mut r = ureq::get(&url).header("User-Agent", AGENT).header("x-api-key", k);
                for (k, v) in q {
                    r = r.query(*k, v);
                }
                r.config().max_redirects(0).timeout_global(limit).http_status_as_error(false).build().call()
            }
        };
        let mut a = r.map_err(|_| "CurseForge can't be reached right now.")?;
        return match a.status().as_u16() {
            200 => a.body_mut().with_config().limit(60_000_000).read_json().map_err(|_| "CurseForge sent something Phoenix couldn't read.".into()),
            401 | 403 => Err(REFUSED.into()),
            404 => Err("CurseForge doesn't have this any more.".into()),
            429 if n < 2 => {
                std::thread::sleep(Duration::from_secs(4 + n * 10));
                continue;
            }
            429 => Err("CurseForge is busy. Try again in a minute.".into()),
            c => Err(format!("CurseForge answered with an error ({c}). Try again in a moment.")),
        };
    }
    Err("CurseForge is busy. Try again in a minute.".into())
}
pub fn is(id: &str) -> bool {
    id.starts_with("cf:")
}
pub fn num(id: &str) -> Option<u32> {
    id.strip_prefix("cf:")?.parse().ok().filter(|n| *n > 0)
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v["data"].as_array().into_iter().flatten()
}
/// One of its pages, and never another site.
pub fn page(u: &str) -> bool {
    u.starts_with("https://www.curseforge.com/") && !u.chars().any(|c| c.is_whitespace() || c.is_control() || "\"'<>".contains(c))
}

/// CurseForge's number for finished packs
const PACKS: u32 = 4471;
/// Its numbers for the loaders
const KINDS: [(&str, u32); 4] = [("Forge", 1), ("Fabric", 4), ("Quilt", 5), ("NeoForge", 6)];
fn kind_of(loader: &str) -> Option<u32> {
    KINDS.iter().find(|k| k.0 == loader).map(|k| k.1)
}
/// What a finished pack runs on: what was asked for, or else its newest.
fn runs_on(p: &Pack, mcs: &[String], v: &Value) -> String {
    let all = || v["latestFilesIndexes"].as_array().into_iter().flatten();
    let mc = if let [one] = mcs { one.clone() } else { all().filter(|f| p.loader.is_empty() || kind_of(&p.loader).is_some_and(|k| f["modLoader"] == k)).map(|f| s(&f["gameVersion"])).filter(|v| mcs.is_empty() || mcs.contains(v)).max_by_key(|v| super::files::nums(v)).unwrap_or_default() };
    let l: Vec<&str> = if p.loader.is_empty() { KINDS.iter().filter(|k| all().any(|f| f["gameVersion"] == mc.as_str() && f["modLoader"] == k.1)).map(|k| k.0).collect() } else { vec![&p.loader] };
    super::rinth::on(&mc, &l)
}

fn hit(v: &Value) -> Hit {
    let n = v["id"].as_u64().unwrap_or(0) as u32;
    let p = s(&v["links"]["websiteUrl"]);
    lock(&KNOWN).insert(n, (v["classId"].as_u64().unwrap_or(0) as u32, if page(&p) { p } else { String::new() }));
    let h = Hit { pid: format!("cf:{n}"), title: super::rinth::clean(&s(&v["name"])), desc: super::rinth::clean(&s(&v["summary"])), icon: logo(&v["logo"]), downloads: v["downloadCount"].as_f64().unwrap_or(0.0) as u64, by: s(&v["authors"][0]["name"]), ..Default::default() };
    lock(&HITS).insert(n, h.clone());
    h
}
/// The small picture. CurseForge makes none of some .webp pictures, so those come in full.
fn logo(v: &Value) -> String {
    [&v["thumbnailUrl"], &v["url"]].into_iter().map(picture).find(|u| !u.is_empty()).unwrap_or_default()
}
fn picture(v: &Value) -> String {
    v.as_str().filter(|u| u.starts_with(PICS)).unwrap_or("").to_string()
}
/// The one loader to ask for, by CurseForge's number. Where a pack can use two, the one with more mods.
fn loader(p: &Pack) -> Option<u32> {
    match (p.loader.as_str(), p.mc.as_str()) {
        ("NeoForge", "1.20.1") | ("Forge", _) => Some(1),
        ("NeoForge", _) => Some(6),
        ("Fabric" | "Quilt", _) => Some(4),
        _ => None,
    }
}
/// Modrinth's word for a kind of mod, as CurseForge's number.
fn category(c: &str) -> Option<u32> {
    [("optimization", 6814), ("technology", 412), ("magic", 419), ("worldgen", 406), ("food", 436), ("mobs", 411), ("storage", 420), ("transportation", 414), ("decoration", 424), ("utility", 5191), ("adventure", 422), ("equipment", 434), ("structures", 409), ("dimensions", 410), ("farming", 416), ("redstone", 4558), ("create", 6484), ("maps", 423), ("horror", 10775)].iter().find(|x| x.0 == c).map(|x| x.1)
}
/// The kinds of finished packs by Modrinth's words, and how CurseForge's names for them start. Asked for once.
fn pack_category(c: &str) -> Result<Option<u64>, String> {
    static ALL: LazyLock<Mutex<Vec<(String, u64)>>> = LazyLock::new(Default::default);
    let Some(name) = [("adventure", "adventure"), ("technology", "tech"), ("magic", "magic"), ("quests", "quest"), ("combat", "combat"), ("challenging", "hardcore"), ("lightweight", "small"), ("kitchen-sink", "extra large"), ("multiplayer", "multiplayer"), ("expert", "expert"), ("skyblock", "skyblock"), ("horror", "horror"), ("vanilla", "vanilla"), ("sci-fi", "sci-fi"), ("exploration", "exploration"), ("mini-game", "mini game"), ("map-based", "map based"), ("ftb", "ftb"), ("rlcraft", "rlcraft")].iter().find(|x| x.0 == c).map(|x| x.1) else { return Ok(None) };
    if lock(&ALL).is_empty() {
        let v = ask("/categories", &[("gameId", MINECRAFT.to_string()), ("classId", PACKS.to_string())], None)?;
        *lock(&ALL) = list(&v).filter_map(|c| Some((s(&c["name"]).to_lowercase(), c["id"].as_u64()?))).collect();
    }
    lock(&ALL).iter().find(|x| x.0.starts_with(name)).map(|x| Some(x.1)).ok_or("CurseForge doesn't sort its packs this way, so only Modrinth's are here.".into())
}
/// `mcs` are the versions of the game it may be for, any when there are none.
pub fn search(p: &Pack, mcs: &[String], kind: &str, text: &str, sort: &str, cats: &[String], skip: usize) -> Result<Hits, String> {
    // the dates it really sorts by
    let when = if sort == "newest" { "dateCreated" } else { "dateReleased" };
    // its own numbers: featured, most popular, most downloads, last updated, newest, best match
    let sort = match sort { "featured" => 1, "popular" => 2, "downloads" => 6, "updated" => 3, "newest" => 11, _ if !text.trim().is_empty() => 13, _ => 2 };
    let class = match kind { "resourcepack" => 12, "shader" => 6552, "modpack" => PACKS, _ => 6 };
    if kind == "modpack" && mcs.is_empty() && !p.loader.is_empty() {
        return Err("CurseForge can only look for a loader together with a Minecraft version. Pick a version too.".into());
    }
    let mut q = vec![("gameId", MINECRAFT.to_string()), ("classId", class.to_string()), ("sortField", sort.to_string()), ("sortOrder", "desc".into()), ("index", skip.min(9_970).to_string()), ("pageSize", "30".into())];
    let text: String = text.trim().chars().take(100).collect();
    if !text.is_empty() {
        q.push(("searchFilter", text));
    }
    match mcs {
        [] => {}
        [one] => q.push(("gameVersion", one.clone())),
        l => q.push(("gameVersions", json!(l).to_string())),
    }
    if kind == "mod" {
        q.extend(loader(p).map(|l| ("modLoaderType", l.to_string())));
    }
    if kind == "modpack" {
        q.extend(kind_of(&p.loader).map(|l| ("modLoaderType", l.to_string())));
    }
    let mut ids: Vec<u64> = vec![];
    for c in cats {
        ids.extend(match kind { "mod" => category(c).map(u64::from), "modpack" => pack_category(c)?, _ => None });
    }
    if ids.len() > 10 {
        return Err("CurseForge can look for 10 kinds at once. Take some out to see what it has.".into());
    }
    if !ids.is_empty() {
        // only what fits all of them
        q.push(("categoryIds", json!(ids).to_string()));
    }
    let v = ask("/mods/search", &q, None)?;
    // it never shows more than the first 10,000
    Ok(Hits { cf: v["pagination"]["totalCount"].as_u64().unwrap_or(0).min(10_000), list: list(&v).map(|m| Hit { at: date(&s(&m[when])), on: if kind == "modpack" { runs_on(p, mcs, m) } else { String::new() }, ..hit(m) }).collect(), ..Default::default() })
}
/// CurseForge stops counting here, and shows nothing beyond it.
const CAP: usize = 10_000;
/// How many it gives at once
const PAGE: usize = 50;
/// Large kinds of mods, to work out how many there are in all
const LARGE: [u32; 10] = [434, 424, 411, 412, 419, 406, 425, 435, 421, 423];

/// How many mods there are for a version of the game and a loader, and whether that is only roughly so.
/// CurseForge stops at 10,000. Up to twice that they are counted from both ends, beyond that worked out. `quick` leaves it at 10,000.
pub fn count(mc: &str, loader: &str, quick: bool) -> Result<(u64, bool), String> {
    static DONE: LazyLock<Mutex<HashMap<(String, u32), (u64, bool)>>> = LazyLock::new(Default::default);
    let l = kind_of(loader).ok_or("No loader.")?;
    let at = (mc.to_string(), l);
    if let Some(n) = lock(&DONE).get(&at) {
        return Ok(*n);
    }
    let look = |more: &[(&'static str, String)]| {
        let mut q = vec![("gameId", MINECRAFT.to_string()), ("classId", "6".into()), ("gameVersion", mc.to_string()), ("modLoaderType", l.to_string())];
        q.extend_from_slice(more);
        ask("/mods/search", &q, None)
    };
    let total = |more: &[(&'static str, String)]| look(more)?["pagination"]["totalCount"].as_u64().ok_or("CurseForge sent something Phoenix couldn't read.".to_string());
    // by the day they were made, which never changes
    let page = |new: bool, skip: usize| look(&[("sortField", "11".into()), ("sortOrder", if new { "desc" } else { "asc" }.into()), ("index", skip.to_string()), ("pageSize", PAGE.to_string())]);
    let one = ("pageSize", "1".to_string());
    let n = total(std::slice::from_ref(&one))?;
    let n = if n < CAP as u64 {
        (n, false)
    } else if quick {
        return Ok((CAP as u64, true));
    } else {
        let ends = meet(CAP, |new, skip| Ok(list(&page(new, skip)?).map(|m| (m["id"].as_u64().unwrap_or(0), date(&s(&m["dateCreated"])))).collect()));
        match ends {
            Ok(Some(n)) => (n as u64, false),
            // more than both ends reach
            Ok(None) => {
                let mut kinds = LARGE.map(|c| (c, None));
                super::each(&mut kinds, 5, |x| x.1 = total(&[one.clone(), ("categoryId", x.0.to_string())]).ok());
                let mut some = [500, 3000, 5500, 8000, 9900].map(|i| [(true, i, None), (false, i, None)]).concat();
                super::each(&mut some, 5, |x| x.2 = page(x.0, x.1).ok());
                let kinds: Vec<(u32, u64)> = kinds.into_iter().filter_map(|(c, n)| Some((c, n.filter(|n| *n < CAP as u64)?))).collect();
                let seen: Vec<Vec<u32>> = some.iter().filter_map(|x| x.2.as_ref()).flat_map(list).map(|m| m["categories"].as_array().into_iter().flatten().filter_map(|c| c["id"].as_u64()).map(|c| c as u32).collect()).collect();
                match guess(&kinds, &seen) {
                    Some(n) => (n.max(2 * CAP as u64), true),
                    None => return Ok((CAP as u64, true)),
                }
            }
            // not kept, so the next look can do better
            Err(_) => return Ok((CAP as u64, true)),
        }
    };
    lock(&DONE).insert(at, n);
    Ok(n)
}
/// Counts more than a list shows: the last one reachable from the old end is looked up from the new end.
/// `page` gives numbers and dates, from the newest or the oldest on. None when the two ends don't meet.
fn meet(cap: usize, page: impl Fn(bool, usize) -> Result<Vec<(u64, i64)>, String>) -> Result<Option<usize>, String> {
    let last = page(false, cap - PAGE)?.pop().ok_or("The list ended early.")?;
    // most often the ends are too far apart, which one look at the farthest page tells
    if page(true, cap - PAGE)?.last().is_some_and(|x| x.1 > last.1) {
        return Ok(None);
    }
    let (mut a, mut b) = (0, cap / PAGE);
    while a < b {
        let mid = (a + b) / 2;
        let l = page(true, mid * PAGE)?;
        if let Some(i) = l.iter().position(|x| x.0 == last.0) {
            return Ok(Some(cap + mid * PAGE + i));
        }
        if l.last().is_some_and(|x| x.1 >= last.1) { a = mid + 1 } else { b = mid }
    }
    if a == cap / PAGE { Ok(None) } else { Err("The list changed meanwhile.".into()) }
}
/// How many there are in all, from how many each kind has and how often those kinds turn up in a sample.
fn guess(kinds: &[(u32, u64)], seen: &[Vec<u32>]) -> Option<u64> {
    let hits = seen.iter().flatten().filter(|c| kinds.iter().any(|k| k.0 == **c)).count();
    (seen.len() >= 200 && hits >= 100).then(|| kinds.iter().map(|k| k.1).sum::<u64>() * seen.len() as u64 / hits as u64)
}
/// Every version of a finished pack, or only those for some versions of the game and one loader.
pub fn pack_versions(pid: &str, mcs: &[String], loader: &str) -> Result<Vec<Ver>, String> {
    let n = num(pid).ok_or("That isn't on CurseForge.")?;
    let page = known(&[n])?.remove(&n).filter(|k| k.0 == PACKS).ok_or("That isn't a pack on CurseForge.")?.1;
    // it only takes one version at a time here
    let mut got: Vec<(Option<&String>, Result<Value, String>)> = if mcs.is_empty() { vec![None] } else { mcs.iter().map(Some).collect() }.into_iter().map(|v| (v, Ok(Value::Null))).collect();
    super::each(&mut got, 5, |x| {
        let mut q = vec![("pageSize", "50".to_string())];
        q.extend(x.0.map(|v| ("gameVersion", v.clone())));
        x.1 = ask(&format!("/mods/{n}/files"), &q, None);
    });
    let got = got.into_iter().map(|x| x.1).collect::<Result<Vec<_>, _>>()?;
    let mut seen = std::collections::HashSet::new();
    let want = loader.to_lowercase();
    let mut l: Vec<Ver> = got.iter().flat_map(list).filter(|f| f["isServerPack"] != true && seen.insert(f["id"].as_u64())).filter_map(|f| read(f, PACKS, &page)).filter(|v| v.file.ends_with(".zip") && (want.is_empty() || v.loaders.is_empty() || v.loaders.contains(&want))).collect();
    l.sort_by_key(|v| std::cmp::Reverse(v.at));
    Ok(l)
}
/// Its pictures may only come from its own server.
pub fn pic(u: &str) -> bool {
    u.starts_with(PICS)
}
fn many(ids: &[u32]) -> Result<Vec<Value>, String> {
    let mut l: Vec<(&[u32], Result<Vec<Value>, String>)> = ids.chunks(100).map(|c| (c, Ok(vec![]))).collect();
    super::each(&mut l, 5, |x| x.1 = ask("/mods", &[], Some(json!({ "modIds": x.0, "filterPcOnly": false }))).map(|mut v| v["data"].as_array_mut().map(std::mem::take).unwrap_or_default()));
    Ok(l.into_iter().map(|x| x.1).collect::<Result<Vec<_>, _>>()?.concat())
}
/// Names and pictures, from what was read before where that is there.
pub fn names(ids: &[String]) -> Result<Vec<Hit>, String> {
    let ids: Vec<u32> = ids.iter().filter_map(|i| num(i)).collect();
    let (mut l, mut rest) = (vec![], vec![]);
    {
        let have = lock(&HITS);
        ids.iter().for_each(|i| match have.get(i) { Some(h) => l.push(h.clone()), None => rest.push(*i) });
    }
    if !rest.is_empty() {
        l.extend(many(&rest)?.iter().map(hit));
    }
    Ok(l)
}
pub fn projects(ids: &[String]) -> Result<Vec<Hit>, String> {
    Ok(many(&ids.iter().filter_map(|i| num(i)).collect::<Vec<_>>())?.iter().map(hit).collect())
}

const LOADERS: [&str; 4] = ["neoforge", "forge", "fabric", "quilt"];
/// `kind` is CurseForge's number for mods, texture packs or shaders.
fn read(v: &Value, kind: u32, page: &str) -> Option<Ver> {
    let (m, id) = (v["modId"].as_u64()?, v["id"].as_u64()?);
    // 1 is a SHA-1, 2 an MD5
    let sha = v["hashes"].as_array()?.iter().find(|h| h["algo"] == 1).map(|h| s(&h["value"]))?;
    let deps = |k: u64| v["dependencies"].as_array().into_iter().flatten().filter(move |d| d["relationType"] == k).filter_map(|d| Some(format!("cf:{}", d["modId"].as_u64()?)));
    let loaders = match kind {
        12 => vec!["minecraft".to_string()],
        6552 => vec!["iris".to_string()],
        _ => v["gameVersions"].as_array().into_iter().flatten().map(|x| s(x).to_lowercase()).filter(|x| LOADERS.contains(&x.as_str())).collect(),
    };
    if v["isAvailable"] == false || sha.len() != 40 {
        return None;
    }
    Some(Ver {
        pid: format!("cf:{m}"),
        vid: format!("cf:{id}"),
        name: s(&v["displayName"]).trim_end_matches(".jar").trim_end_matches(".zip").to_string(),
        kind: match v["releaseType"].as_u64() { Some(1) => "release", Some(2) => "beta", _ => "alpha" }.into(),
        at: date(&s(&v["fileDate"])),
        file: s(&v["fileName"]),
        // left out when the author only allows downloads on CurseForge itself
        url: s(&v["downloadUrl"]),
        // the page that starts the download by itself, or at least the project's own
        page: if page.is_empty() { format!("https://www.curseforge.com/projects/{m}") } else { format!("{page}/download/{id}") },
        sha,
        size: v["fileLength"].as_u64().unwrap_or(0),
        needs: deps(3).map(|d| (d, String::new())).collect(),
        clash: deps(5).collect(),
        loaders,
        mc: v["gameVersions"].as_array().into_iter().flatten().map(s).filter(|x| x.starts_with(|c: char| c.is_ascii_digit())).collect(),
    })
}
/// The kind and page of these projects, asked for when they aren't known yet.
fn known(ids: &[u32]) -> Result<HashMap<u32, (u32, String)>, String> {
    let new: Vec<u32> = { let k = lock(&KNOWN); ids.iter().copied().filter(|i| !k.contains_key(i)).collect() };
    if !new.is_empty() {
        many(&new)?.iter().for_each(|m| drop(hit(m)));
    }
    let k = lock(&KNOWN);
    Ok(ids.iter().filter_map(|i| Some((*i, k.get(i)?.clone()))).collect())
}
fn all(v: &Value) -> Result<Vec<Ver>, String> {
    let mut ids: Vec<u32> = list(v).filter_map(|f| Some(f["modId"].as_u64()? as u32)).collect();
    ids.sort();
    ids.dedup();
    let k = known(&ids)?;
    Ok(list(v).filter_map(|f| { let (kind, page) = k.get(&(f["modId"].as_u64()? as u32))?; read(f, *kind, page) }).collect())
}
/// Files from before loaders were named are for Forge.
fn suits(v: &Ver, mine: &[&str]) -> bool {
    v.at_folder() != "mods" || if v.loaders.is_empty() { mine.contains(&"forge") } else { v.loaders.iter().any(|l| mine.contains(&l.as_str())) }
}
pub fn fitting(p: &Pack, pid: &str) -> Result<Vec<Ver>, String> {
    let n = num(pid).ok_or("That isn't on CurseForge.")?;
    let mine = super::rinth::loaders(p);
    let (kind, page) = known(&[n])?.remove(&n).unwrap_or_default();
    let mut q = vec![("gameVersion", p.mc.clone()), ("pageSize", "50".to_string())];
    if let (6, [_], Some(l)) = (kind, mine.as_slice(), loader(p)) {
        q.push(("modLoaderType", l.to_string()));
    }
    let mut l: Vec<Ver> = list(&ask(&format!("/mods/{n}/files"), &q, None)?).filter_map(|f| read(f, kind, &page)).filter(|v| suits(v, &mine)).collect();
    l.sort_by_key(|v| std::cmp::Reverse(v.at));
    elsewhere(&mut l);
    Ok(l)
}
/// Files CurseForge doesn't hand out are taken from Modrinth where the very same ones are there for everyone.
fn elsewhere(l: &mut [Ver]) {
    let shas: Vec<String> = l.iter().filter(|v| v.url.is_empty()).map(|v| v.sha.to_lowercase()).collect();
    if shas.is_empty() {
        return;
    }
    // without an answer they are still there by hand
    let there = super::rinth::same(&shas).unwrap_or_default();
    for v in l.iter_mut().filter(|v| v.url.is_empty()) {
        if let Some((url, sha)) = there.get(&v.sha.to_lowercase()) {
            (v.url, v.sha) = (url.clone(), sha.clone());
        }
    }
}
pub fn by_ids(ids: &[String]) -> Result<Vec<Ver>, String> {
    let ids: Vec<u32> = ids.iter().filter_map(|i| num(i)).collect();
    let mut l: Vec<(&[u32], Result<Vec<Ver>, String>)> = ids.chunks(100).map(|c| (c, Ok(vec![]))).collect();
    super::each(&mut l, 5, |x| x.1 = ask("/mods/files", &[], Some(json!({ "fileIds": x.0 }))).and_then(|v| all(&v)));
    let mut l = l.into_iter().map(|x| x.1).collect::<Result<Vec<_>, _>>()?.concat();
    elsewhere(&mut l);
    Ok(l)
}
/// Which files CurseForge knows, by their fingerprints.
pub fn by_prints(prints: &[u32]) -> Result<Vec<(u32, Ver)>, String> {
    let mut out = vec![];
    for c in prints.chunks(500) {
        let mut v = ask(&format!("/fingerprints/{MINECRAFT}"), &[], Some(json!({ "fingerprints": c })))?;
        let v = json!({ "data": v["data"]["exactMatches"].as_array_mut().into_iter().flatten().map(|m| m["file"].take()).collect::<Vec<_>>() });
        let of: HashMap<String, u32> = list(&v).filter_map(|f| Some((format!("cf:{}", f["id"].as_u64()?), f["fileFingerprint"].as_u64()? as u32))).collect();
        out.extend(all(&v)?.into_iter().filter_map(|x| Some((*of.get(&x.vid)?, x))));
    }
    Ok(out)
}
/// The newest file of each project for this pack: its number and name. `test` says which may be test versions.
pub fn newest(p: &Pack, l: &[(u32, bool)]) -> Result<HashMap<u32, (u32, String)>, String> {
    let mine: Vec<u64> = super::rinth::loaders(p).iter().filter_map(|l| match *l { "forge" => Some(1), "fabric" => Some(4), "quilt" => Some(5), "neoforge" => Some(6), _ => None }).collect();
    let mut out = HashMap::new();
    for m in many(&l.iter().map(|x| x.0).collect::<Vec<_>>())? {
        let Some(n) = m["id"].as_u64().map(|n| n as u32) else { continue };
        let test = l.iter().any(|x| x.0 == n && x.1);
        let best = m["latestFilesIndexes"].as_array().into_iter().flatten().filter(|f| f["gameVersion"] == p.mc.as_str() && (f["releaseType"] == 1 || test)).filter(|f| match f["modLoader"].as_u64() { Some(0) | None => m["classId"] != 6 || mine.contains(&1), Some(x) => mine.contains(&x) }).filter_map(|f| Some((f["fileId"].as_u64()? as u32, s(&f["filename"])))).max();
        if let Some(b) = best {
            out.insert(n, b);
        }
    }
    Ok(out)
}
/// Only CurseForge's own file servers ever see the key.
pub fn cdn(u: &str) -> bool {
    u.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).is_some_and(|h| h.strip_suffix(".forgecdn.net").is_some_and(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')))
}
/// Opens a file for reading. Every step on the way is looked at before the key goes there.
pub fn open(url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    open_at(url, None)
}
/// Where a file really is, so its pieces don't take the long way each time.
pub fn place(url: &str) -> String {
    let there = || -> Option<String> {
        let url = url.replace(' ', "%20");
        let r = ureq::get(at(Some(&url).filter(|u| cdn(u))?)).header("User-Agent", AGENT).header("x-api-key", key()?).config().max_redirects(0).max_redirects_will_error(false).timeout_global(Some(Duration::from_secs(20))).http_status_as_error(false).build().call().ok()?;
        Some(r.headers().get("location")?.to_str().ok()?.replace(' ', "%20")).filter(|u| cdn(u))
    };
    there().unwrap_or_else(|| url.into())
}
/// A piece of a file, from the first to the last byte.
pub fn part(url: &str, from: u64, to: u64) -> Result<Vec<u8>, String> {
    super::rinth::piece(open_at(url, Some((from, to)))?, to - from + 1)
}
fn open_at(url: &str, range: Option<(u64, u64)>) -> Result<ureq::http::Response<ureq::Body>, String> {
    // the first address only sends on to the next, and fails when it's asked for a piece
    let mut now = !url.starts_with("https://edge.");
    let k = key().ok_or(KEYLESS)?;
    let mut url = url.replace(' ', "%20");
    for _ in 0..5 {
        if !cdn(&url) {
            break;
        }
        let mut r = ureq::get(at(&url)).header("User-Agent", AGENT).header("x-api-key", k);
        if let Some((a, b)) = range.filter(|_| now) {
            r = r.header("Accept-Encoding", "identity").header("Range", format!("bytes={a}-{b}"));
        }
        let r = r.config().max_redirects(0).max_redirects_will_error(false).timeout_connect(Some(Duration::from_secs(20))).timeout_global(Some(Duration::from_secs(1200))).http_status_as_error(false).build().call().map_err(|_| "CurseForge's file server can't be reached right now.")?;
        match r.status().as_u16() {
            200 if range.is_some() && !now => now = true,
            200 | 206 => return Ok(r),
            300..=399 => {
                now = true;
                let to = r.headers().get("location").and_then(|l| l.to_str().ok()).unwrap_or("");
                url = if to.starts_with('/') { format!("https://{}{to}", url[8..].split('/').next().unwrap_or("")) } else { to.replace(' ', "%20") };
            }
            401 | 403 => return Err(REFUSED.into()),
            _ => return Err("CurseForge didn't hand out this file.".into()),
        }
    }
    Err("CurseForge keeps this file in a place Phoenix doesn't know, so it wasn't fetched.".into())
}

pub fn about(p: Option<&Pack>, pid: &str, mcs: &[String], loader: &str) -> Result<About, String> {
    let n = num(pid).ok_or("That isn't on CurseForge.")?;
    let (v, body) = std::thread::scope(|t| {
        let b = t.spawn(|| ask(&format!("/mods/{n}/description"), &[], None));
        (ask(&format!("/mods/{n}"), &[], None), b.join().ok().and_then(Result::ok).unwrap_or_default())
    });
    let v = &v?["data"];
    if v["gameId"] != MINECRAFT {
        return Err("That isn't for Minecraft.".into());
    }
    let h = hit(v);
    let vers = match p { Some(p) => fitting(p, pid), None => pack_versions(pid, mcs, loader) }.unwrap_or_default();
    let best = super::rinth::best(&vers);
    let mut needs = best.map(|b| projects(&b.needs.iter().map(|n| n.0.clone()).collect::<Vec<_>>()).unwrap_or_default()).unwrap_or_default();
    needs.truncate(30);
    let mut facts: Vec<(String, String)> = vec![];
    if let Some(b) = best.filter(|_| v["classId"] == PACKS) {
        let mut b = b.clone();
        if b.loaders.is_empty() {
            // some files don't name their loader, but the project's list of files does
            b.loaders = KINDS.iter().filter(|k| v["latestFilesIndexes"].as_array().into_iter().flatten().any(|f| f["modLoader"] == k.1 && b.vid == format!("cf:{}", f["fileId"]))).map(|k| k.0.to_string()).collect();
        }
        facts = super::rinth::runs(&b, h.downloads);
    }
    if let Some(b) = best {
        facts.push(("Newest for you".into(), b.name.clone()));
        facts.push(("Size".into(), size(b.size)));
    }
    if let Some(d) = v["dateModified"].as_str() {
        facts.push(("Last update".into(), day(date(d))));
    }
    if !h.by.is_empty() {
        facts.push(("Made by".into(), h.by.clone()));
    }
    if best.is_some_and(|b| b.url.is_empty()) {
        facts.push(("Download".into(), "By hand, on CurseForge".into()));
    }
    let own = s(&v["links"]["websiteUrl"]);
    let mut links = vec![("Open on CurseForge".to_string(), if page(&own) { own } else { format!("https://www.curseforge.com/projects/{n}") })];
    for (k, t) in [("issuesUrl", "Report a problem"), ("sourceUrl", "Its code"), ("wikiUrl", "Wiki")] {
        if let Some(u) = v["links"][k].as_str().filter(|u| u.starts_with("https://")) {
            links.push((t.into(), u.into()));
        }
    }
    Ok(About { hit: h, body: md::html(body["data"].as_str().unwrap_or("")), pics: v["screenshots"].as_array().into_iter().flatten().filter_map(|x| super::rinth::pair(picture(&x["url"]), String::new())).take(12).collect(), needs, versions: vers.iter().take(8).map(|v| (v.name.clone(), v.at, v.kind.clone())).collect(), facts, links, fits: !vers.is_empty() })
}

/// CurseForge's fingerprint: MurmurHash2 over everything but spaces and line ends.
pub fn print(b: &[u8]) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let b: Vec<u8> = b.iter().copied().filter(|c| !matches!(c, 9 | 10 | 13 | 32)).collect();
    let mut h = 1 ^ b.len() as u32;
    let mut c = b.chunks_exact(4);
    for k in &mut c {
        let mut k = u32::from_le_bytes([k[0], k[1], k[2], k[3]]).wrapping_mul(M);
        k = (k ^ (k >> 24)).wrapping_mul(M);
        h = h.wrapping_mul(M) ^ k;
    }
    let r = c.remainder();
    if !r.is_empty() {
        r.iter().enumerate().for_each(|(i, x)| h ^= (*x as u32) << (8 * i));
        h = h.wrapping_mul(M);
    }
    h = (h ^ (h >> 13)).wrapping_mul(M);
    h ^ (h >> 15)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_files_and_keeps_authors_wishes() {
        let f = |open: bool, l: &[&str]| json!({"id": 7, "modId": 5, "displayName": "Thing 1.2.jar", "fileName": "thing.jar", "releaseType": 1, "fileDate": "2026-12-08T00:01:01Z", "fileLength": 9, "isAvailable": true, "hashes": [{"algo": 2, "value": "b"}, {"algo": 1, "value": "a".repeat(40)}], "gameVersions": l, "downloadUrl": open.then_some("https://edge.forgecdn.net/files/1/2/thing.jar"), "dependencies": [{"modId": 9, "relationType": 3}, {"modId": 8, "relationType": 2}, {"modId": 4, "relationType": 5}]});
        let v = read(&f(true, &["1.21.1", "NeoForge", "Client"]), 6, "https://www.curseforge.com/minecraft/mc-mods/thing").unwrap();
        assert_eq!((v.pid.as_str(), v.vid.as_str(), v.name.as_str(), v.at_folder(), &v.needs[..], &v.clash[..]), ("cf:5", "cf:7", "Thing 1.2", "mods", &[("cf:9".to_string(), String::new())][..], &["cf:4".to_string()][..]));
        assert!(cdn(&v.url) && suits(&v, &["neoforge"]) && !suits(&v, &["fabric"]));
        // no download outside CurseForge: only its page is offered
        let v = read(&f(false, &["1.12.2"]), 6, "https://www.curseforge.com/minecraft/mc-mods/thing").unwrap();
        assert!(v.url.is_empty() && v.page == "https://www.curseforge.com/minecraft/mc-mods/thing/download/7" && suits(&v, &["forge"]) && !suits(&v, &["fabric"]));
        assert_eq!(read(&f(true, &[]), 12, "").unwrap().at_folder(), "resourcepacks");
        assert!(!page("https://www.curseforge.com.evil.example/") && num("cf:0").is_none() && num("cf:1/2").is_none() && num("abc").is_none());
        for u in ["https://forgecdn.net.evil.example/a", "http://edge.forgecdn.net/a", "https://evil.example/.forgecdn.net", "https://a@evil.forgecdn.net/", "https://.forgecdn.net/a", "https://edge.forgecdn.net:81/a"] {
            assert!(!cdn(u), "{u}");
        }
    }
    #[test]
    fn counts_past_the_end_of_the_list() {
        // three made in the same second each time
        let run = |n: usize| meet(1000, |new, skip| Ok((0..n).map(|i| if new { n - 1 - i } else { i }).skip(skip).take(PAGE).map(|i| (i as u64 + 1, i as i64 / 3)).collect()));
        for n in [1000, 1001, 1049, 1050, 1500, 1951, 1999] {
            assert_eq!(run(n), Ok(Some(n)), "{n}");
        }
        assert_eq!((run(2001), run(9000)), (Ok(None), Ok(None)));
        // every mod is of kind 1, every other one of kind 2 as well; 3 isn't counted
        let seen: Vec<Vec<u32>> = (0..400).map(|i| if i % 2 == 0 { vec![1, 2, 3] } else { vec![1] }).collect();
        assert_eq!((guess(&[(1, 8000), (2, 4000)], &seen), guess(&[], &seen), guess(&[(1, 5)], &[])), (Some(8000), None, None));
    }
    #[test]
    fn a_picture_without_a_small_one_comes_in_full() {
        let u = |x: &str| format!("https://media.forgecdn.net/avatars/{x}");
        assert_eq!(logo(&json!({"thumbnailUrl": u("small.png"), "url": u("big.png")})), u("small.png"));
        assert_eq!(logo(&json!({"thumbnailUrl": "", "url": u("big.webp")})), u("big.webp"));
        assert_eq!(logo(&json!({"thumbnailUrl": "", "url": "https://evil.example/a.webp"})) + &logo(&Value::Null), "");
    }
    #[test]
    fn every_kind_of_mod_has_a_number() {
        assert!(CATS.iter().all(|c| category(c.0).is_some()));
        let l = |x: &[&str]| x.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!((only_curse(true, &l(&["magic", "expert", "ftb"])), only_curse(false, &l(&["magic"]))), (vec!["Expert", "By FTB"], vec![]));
    }
    #[test]
    fn fingerprints_skip_spaces() {
        assert_eq!(print(b"a b\r\nc\td"), print(b"abcd"));
        assert_ne!(print(b"abcd"), print(b"abce"));
    }
}

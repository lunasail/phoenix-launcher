//! Modrinth: searching, the pages of mods, and their files. Only search words, version names and checksums are sent.
use super::files::{hex, plain};
use serde_json::{json, Value};
use sha1::Sha1;
use sha2::{Digest, Sha512};
use shared::craft::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

const API: &str = "https://api.modrinth.com/v2";
const CDN: &str = "https://cdn.modrinth.com/";
pub const AGENT: &str = concat!("phoenix-launcher/", env!("CARGO_PKG_VERSION"));

fn call(f: impl Fn() -> Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    for n in 0..4 {
        match f() {
            Ok(mut a) => return a.body_mut().with_config().limit(60_000_000).read_json().map_err(|_| "Modrinth sent something Phoenix couldn't read.".into()),
            // asked too often, it says so for a minute at most
            Err(ureq::Error::StatusCode(429)) if n < 3 => std::thread::sleep(Duration::from_secs(5 + n * 15)),
            Err(ureq::Error::StatusCode(404)) => return Err("Modrinth doesn't have this any more.".into()),
            Err(ureq::Error::StatusCode(c)) => return Err(format!("Modrinth answered with an error ({c}). Try again in a moment.")),
            Err(_) => return Err("Modrinth can't be reached right now.".into()),
        }
    }
    Err("Modrinth is busy. Try again in a minute.".into())
}
pub fn get(path: &str, q: &[(&str, String)]) -> Result<Value, String> {
    call(|| {
        let mut r = ureq::get(format!("{API}{path}")).header("User-Agent", AGENT);
        for (k, v) in q {
            r = r.query(*k, v);
        }
        r.config().timeout_global(Some(Duration::from_secs(30))).build().call()
    })
}
fn post(path: &str, body: &Value) -> Result<Value, String> {
    call(|| ureq::post(format!("{API}{path}")).header("User-Agent", AGENT).config().timeout_global(Some(Duration::from_secs(60))).build().send_json(body))
}
/// Modrinth's own numbers and names, so nothing else ends up in an address.
pub fn safe(id: &str) -> bool {
    !id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
/// Names there often carry little pictures that the app's letters don't have.
pub fn clean(t: &str) -> String {
    t.chars().filter(|c| !matches!(*c as u32, 0x2600..=0x27BF | 0xFE0F | 0x1F000..=0x1FAFF)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}
fn picture(v: &Value) -> String {
    v.as_str().filter(|u| u.starts_with(CDN)).unwrap_or("").to_string()
}
/// A small picture and the large one behind it, which may be the same.
pub fn pair(small: String, large: String) -> Option<(String, String)> {
    match (small.is_empty(), large.is_empty()) { (true, true) => None, (true, _) => Some((large.clone(), large)), (_, true) => Some((small.clone(), small)), _ => Some((small, large)) }
}
pub fn date(t: &str) -> i64 {
    let day = shared::day(t.get(..10).unwrap_or("")).unwrap_or(0);
    let mut c = t.get(11..19).unwrap_or("").split(':').map(|x| x.parse::<i64>().unwrap_or(0));
    day * 86400 + c.next().unwrap_or(0) * 3600 + c.next().unwrap_or(0) * 60 + c.next().unwrap_or(0)
}

/// The loaders whose mods work in this pack.
pub fn loaders(p: &Pack) -> Vec<&'static str> {
    match (p.loader.as_str(), p.mc.as_str()) {
        // back then the two were still the same
        ("NeoForge", "1.20.1") => vec!["neoforge", "forge"],
        ("NeoForge", _) => vec!["neoforge"],
        ("Forge", _) => vec!["forge"],
        ("Fabric", _) => vec!["fabric"],
        ("Quilt", _) => vec!["quilt", "fabric"],
        _ => vec![],
    }
}

/// `mcs` are the versions of the game it may be for, any when there are none.
pub fn search(p: &Pack, mcs: &[String], kind: &str, text: &str, sort: &str, cats: &[String], skip: usize) -> Result<Hits, String> {
    let not = only_curse(kind == "modpack", cats);
    if !not.is_empty() {
        return Err(format!("Only CurseForge can filter by {}, so nothing from Modrinth is here.", not.join(" and ")));
    }
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{kind}")]];
    // one list for all, so any of them will do
    facets.push(mcs.iter().map(|v| format!("versions:{v}")).collect());
    if kind == "mod" {
        facets.push(loaders(p).iter().map(|l| format!("categories:{l}")).collect());
        facets.push(vec!["client_side:required".into(), "client_side:optional".into(), "client_side:unknown".into()]);
    }
    if kind == "modpack" {
        facets.push(loaders(p).first().map(|l| format!("categories:{l}")).into_iter().collect());
    }
    // one list each, so only what fits all of them comes
    facets.extend(cats.iter().filter(|c| safe(c)).map(|c| vec![format!("categories:{c}")]));
    facets.retain(|f| !f.is_empty());
    let v = get("/search", &[("query", text.trim().chars().take(100).collect()), ("facets", json!(facets).to_string()), ("index", sort.into()), ("offset", skip.to_string()), ("limit", "30".into())])?;
    let when = if sort == "newest" { "date_created" } else { "date_modified" };
    let list = v["hits"].as_array().into_iter().flatten().map(|h| Hit { pid: s(&h["project_id"]), title: clean(&s(&h["title"])), desc: clean(&s(&h["description"])), icon: picture(&h["icon_url"]), downloads: h["downloads"].as_u64().unwrap_or(0), by: s(&h["author"]), at: date(&s(&h[when])), on: if kind == "modpack" { runs_on(p, mcs, h) } else { String::new() }, ..Default::default() }).collect();
    Ok(Hits { total: v["total_hits"].as_u64().unwrap_or(0), list, ..Default::default() })
}
/// What a finished pack runs on: what was asked for, or else its newest.
fn runs_on(p: &Pack, mcs: &[String], h: &Value) -> String {
    let has = |k: &str| h["categories"].as_array().is_some_and(|c| c.iter().any(|x| x == k));
    let mc = h["versions"].as_array().into_iter().flatten().map(s).filter(|v| if mcs.is_empty() { v.starts_with(|c: char| c.is_ascii_digit()) && v.chars().all(|c| c.is_ascii_digit() || c == '.') } else { mcs.contains(v) }).max_by_key(|v| super::files::nums(v)).unwrap_or_default();
    let l: Vec<&str> = if p.loader.is_empty() { super::LOADERS.into_iter().filter(|l| has(&l.to_lowercase())).collect() } else { vec![&p.loader] };
    on(&mc, &l)
}
pub fn on(mc: &str, loaders: &[&str]) -> String {
    let mc = if mc.is_empty() { String::new() } else { format!("Minecraft {mc}") };
    [mc, loaders.join(" or ")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")
}
/// How many mods there are for a version of the game and a loader.
pub fn count(mc: &str, loader: &str) -> Result<u64, String> {
    let f = json!([["project_type:mod"], [format!("versions:{mc}")], [format!("categories:{}", loader.to_lowercase())]]);
    Ok(get("/search", &[("facets", f.to_string()), ("limit", "1".into())])?["total_hits"].as_u64().unwrap_or(0))
}
/// Every finished version of the game, the newest first.
pub fn versions() -> Result<Vec<String>, String> {
    Ok(get("/tag/game_version", &[])?.as_array().into_iter().flatten().filter(|v| v["version_type"] == "release").map(|v| s(&v["version"])).collect())
}

fn hit(v: &Value) -> Hit {
    Hit { pid: s(&v["id"]), title: clean(&s(&v["title"])), desc: clean(&s(&v["description"])), icon: picture(&v["icon_url"]), downloads: v["downloads"].as_u64().unwrap_or(0), ..Default::default() }
}
pub fn projects(ids: &[String]) -> Result<Vec<Hit>, String> {
    let ids: Vec<&String> = ids.iter().filter(|i| safe(i)).collect();
    let mut out = vec![];
    for c in ids.chunks(100) {
        out.extend(get("/projects", &[("ids", json!(c).to_string())])?.as_array().into_iter().flatten().map(hit));
    }
    Ok(out)
}

/// One version of a mod with its file.
#[derive(Clone, Debug, Default)]
pub struct Ver {
    pub pid: String,
    pub vid: String,
    pub name: String,
    pub kind: String,
    pub at: i64,
    pub file: String,
    /// Empty when the author only allows downloads by hand, on `page`
    pub url: String,
    pub page: String,
    pub sha: String,
    pub size: u64,
    pub needs: Vec<(String, String)>,
    pub clash: Vec<String>,
    pub loaders: Vec<String>,
    /// The versions of the game it is for
    pub mc: Vec<String>,
}
impl Ver {
    fn read(v: &Value) -> Option<Ver> {
        let files = v["files"].as_array()?;
        let f = files.iter().find(|f| f["primary"] == true).or(files.first())?;
        let deps = |kind: &str| v["dependencies"].as_array().into_iter().flatten().filter(|d| d["dependency_type"] == kind).map(|d| (s(&d["project_id"]), s(&d["version_id"]))).collect::<Vec<_>>();
        let words = |k: &str| v[k].as_array().into_iter().flatten().map(s).collect();
        Some(Ver { pid: s(&v["project_id"]), vid: s(&v["id"]), name: s(&v["version_number"]), kind: s(&v["version_type"]), at: date(&s(&v["date_published"])), file: s(&f["filename"]), url: s(&f["url"]), sha: s(&f["hashes"]["sha512"]), size: f["size"].as_u64().unwrap_or(0), needs: deps("required"), clash: deps("incompatible").into_iter().map(|d| d.0).collect(), loaders: words("loaders"), mc: words("game_versions"), ..Default::default() })
    }
    /// The folder it belongs in.
    pub fn at_folder(&self) -> &'static str {
        if self.loaders.iter().any(|l| l == "minecraft") {
            "resourcepacks"
        } else if self.loaders.iter().any(|l| ["iris", "optifine", "canvas", "vanilla"].contains(&l.as_str())) {
            "shaderpacks"
        } else {
            "mods"
        }
    }
}
/// Every version of a project that works in this pack, the newest first.
pub fn fitting(p: &Pack, pid: &str) -> Result<Vec<Ver>, String> {
    if !safe(pid) {
        return Err("That isn't a mod on Modrinth.".into());
    }
    let v = get(&format!("/project/{pid}/version"), &[("game_versions", json!([p.mc]).to_string()), ("include_changelog", "false".into())])?;
    let mine = loaders(p);
    let mut l: Vec<Ver> = v.as_array().into_iter().flatten().filter_map(Ver::read).filter(|v| v.at_folder() != "mods" || v.loaders.iter().any(|l| mine.contains(&l.as_str()))).collect();
    l.sort_by_key(|v| std::cmp::Reverse(v.at));
    Ok(l)
}
/// The one to take: the newest finished one, otherwise the newest of all.
pub fn best(l: &[Ver]) -> Option<&Ver> {
    l.iter().find(|v| v.kind == "release").or(l.first())
}
/// What a finished pack runs on and how often it was downloaded, for its page.
pub fn runs(v: &Ver, downloads: u64) -> Vec<(String, String)> {
    // before 1.14 there was only Forge, so nobody wrote it down
    let old = !v.mc.is_empty() && v.mc.iter().all(|m| super::files::nums(m) < vec![1, 14]);
    let mut mc = v.mc.clone();
    mc.sort_by_key(|m| std::cmp::Reverse(super::files::nums(m)));
    let mc = match &mc[..] { [] => "Not given".into(), [a, .., b] if mc.len() > 3 => format!("{b} to {a}"), l => l.join(", ") };
    let l: Vec<&str> = super::LOADERS.into_iter().filter(|n| v.loaders.iter().any(|l| l.eq_ignore_ascii_case(n))).collect();
    vec![("Minecraft".into(), mc), ("Loader".into(), if !l.is_empty() { l.join(" or ") } else if old { "Forge".into() } else { "Not given".into() }), ("Downloads".into(), commas(downloads))]
}
/// Every version of a finished pack, or only those for some versions of the game and one loader.
pub fn pack_versions(pid: &str, mcs: &[String], loader: &str) -> Result<Vec<Ver>, String> {
    if !safe(pid) {
        return Err("That isn't a pack on Modrinth.".into());
    }
    let mut q = vec![("include_changelog", "false".to_string())];
    if !mcs.is_empty() {
        q.push(("game_versions", json!(mcs).to_string()));
    }
    if !loader.is_empty() {
        q.push(("loaders", json!([loader.to_lowercase()]).to_string()));
    }
    let mut l: Vec<Ver> = get(&format!("/project/{pid}/version"), &q)?.as_array().into_iter().flatten().filter_map(Ver::read).filter(|v| v.file.ends_with(".mrpack")).collect();
    l.sort_by_key(|v| std::cmp::Reverse(v.at));
    Ok(l)
}
pub fn by_ids(ids: &[String]) -> Result<Vec<Ver>, String> {
    let mut out = vec![];
    for c in ids.iter().filter(|i| safe(i)).collect::<Vec<_>>().chunks(80) {
        out.extend(get("/versions", &[("ids", json!(c).to_string()), ("include_changelog", "false".into())])?.as_array().into_iter().flatten().filter_map(Ver::read));
    }
    Ok(out)
}
/// Which files Modrinth knows, by their checksums.
pub fn by_files(shas: &[String]) -> Result<Vec<(String, Ver)>, String> {
    let mut out = vec![];
    for c in shas.chunks(400) {
        let v = post("/version_files", &json!({"hashes": c, "algorithm": "sha512"}))?;
        out.extend(v.as_object().into_iter().flatten().filter_map(|(h, v)| Some((h.clone(), Ver::read(v)?))));
    }
    Ok(out)
}
/// Where Modrinth has the very same files, by their SHA-1: the address, and the SHA-512 to check them with.
pub fn same(shas: &[String]) -> Result<HashMap<String, (String, String)>, String> {
    let mut out = HashMap::new();
    for c in shas.chunks(400) {
        out.extend(places(&post("/version_files", &json!({"hashes": c, "algorithm": "sha1"}))?));
    }
    Ok(out)
}
fn places(v: &Value) -> Vec<(String, (String, String))> {
    v.as_object().into_iter().flatten().filter_map(|(h, v)| {
        // a version can have several files, and only this one will do
        let f = v["files"].as_array()?.iter().find(|f| f["hashes"]["sha1"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(h)))?;
        let (url, sha) = (s(&f["url"]), s(&f["hashes"]["sha512"]));
        (url.starts_with(CDN) && sha.len() == 128).then(|| (h.to_lowercase(), (url, sha)))
    }).collect()
}
/// The newest version for each file.
pub fn newer(p: &Pack, shas: &[String]) -> Result<Vec<(String, Ver)>, String> {
    let mut out = vec![];
    for c in shas.chunks(400) {
        let v = post("/version_files/update", &json!({"hashes": c, "algorithm": "sha512", "loaders": loaders(p), "game_versions": [p.mc]}))?;
        out.extend(v.as_object().into_iter().flatten().filter_map(|(h, v)| Some((h.clone(), Ver::read(v)?))));
    }
    Ok(out)
}

/// Fetches a file, and keeps it only when it is exactly the one that was promised.
pub fn fetch(url: &str, hosts: &[&str], sha: &str, size: u64, to: &Path, each: &dyn Fn(u64) -> bool) -> Result<(), String> {
    if !hosts.iter().any(|h| url.starts_with(h)) || sha.len() != 128 {
        return Err(format!("{} comes from a place Phoenix doesn't know, so it wasn't fetched.", to.file_name().unwrap_or_default().to_string_lossy()));
    }
    let open = || ureq::get(url).header("User-Agent", AGENT).config().timeout_connect(Some(Duration::from_secs(20))).timeout_global(Some(Duration::from_secs(1200))).build().call().map_err(|_| "it couldn't be fetched.".to_string());
    save(&open, sha, size, to, each)
}
/// A piece of a file, from the first to the last byte.
pub fn part(url: &str, from: u64, to: u64) -> Result<Vec<u8>, String> {
    if !url.starts_with(CDN) {
        return Err("That isn't on Modrinth.".into());
    }
    let r = ureq::get(url).header("User-Agent", AGENT).header("Accept-Encoding", "identity").header("Range", format!("bytes={from}-{to}")).config().timeout_global(Some(Duration::from_secs(45))).build().call().map_err(|_| "Modrinth can't be reached right now.")?;
    piece(r, to - from + 1)
}
/// Only a real piece counts, never the whole file.
pub fn piece(mut r: ureq::http::Response<ureq::Body>, size: u64) -> Result<Vec<u8>, String> {
    if r.status().as_u16() != 206 {
        return Err("This file can't be read in pieces.".into());
    }
    r.body_mut().with_config().limit(size + 1).read_to_vec().map_err(|_| "The download stopped halfway.".into())
}
/// Writes down what `open` gives, and checks it. The checksum may be a SHA-512 or a SHA-1.
pub fn save(open: &dyn Fn() -> Result<ureq::http::Response<ureq::Body>, String>, sha: &str, size: u64, to: &Path, each: &dyn Fn(u64) -> bool) -> Result<(), String> {
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut last = String::new();
    for n in 0..3 {
        if n > 0 {
            std::thread::sleep(Duration::from_secs(n * 2));
        }
        let one = || -> Result<(), String> {
            let r = open().map_err(|e| format!("{name}: {e}"))?;
            let mut from = r.into_body().into_reader();
            let (mut f, mut h, mut h1, mut b, mut sum) = (std::fs::File::create(to).map_err(|e| e.to_string())?, Sha512::new(), Sha1::new(), vec![0; 1 << 16], 0u64);
            loop {
                let n = from.read(&mut b).map_err(|_| format!("The download of {name} stopped halfway."))?;
                if n == 0 {
                    break;
                }
                sum += n as u64;
                if size > 0 && sum > size {
                    break;
                }
                if sha.len() == 40 { h1.update(&b[..n]) } else { h.update(&b[..n]) }
                f.write_all(&b[..n]).map_err(|e| format!("{name} couldn't be saved: {e}"))?;
                if !each(n as u64) {
                    return Err("Stopped.".into());
                }
            }
            if !(if sha.len() == 40 { hex(&h1.finalize()) } else { hex(&h.finalize()) }).eq_ignore_ascii_case(sha) {
                return Err(format!("{name} arrived damaged, so it wasn't used."));
            }
            Ok(())
        };
        match one() {
            Ok(()) => return Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(to);
                if e == "Stopped." {
                    return Err(e);
                }
                last = e;
            }
        }
    }
    Err(last)
}
pub fn fetch_ver(v: &Ver, dir: &Path, each: &dyn Fn(u64) -> bool) -> Result<(), String> {
    if !plain(&v.file) {
        return Err(format!("{} has a file name Windows can't take.", v.name));
    }
    // some of CurseForge's come from Modrinth
    if super::curse::is(&v.vid) && !here(&v.url) {
        return save(&|| super::curse::open(&v.url), &v.sha, v.size, &dir.join(&v.file), each);
    }
    fetch(&v.url, &[CDN], &v.sha, v.size, &dir.join(&v.file), each)
}

/// Whether a file is one of Modrinth's.
pub fn here(url: &str) -> bool {
    url.starts_with(CDN)
}

/// Everything on a project's page.
pub fn about(p: Option<&Pack>, pid: &str, mcs: &[String], loader: &str) -> Result<About, String> {
    if !safe(pid) {
        return Err("That isn't on Modrinth.".into());
    }
    let (v, vers) = std::thread::scope(|t| {
        let a = t.spawn(|| get(&format!("/project/{pid}"), &[]));
        let b = t.spawn(|| match p {
            Some(p) => fitting(p, pid),
            None => pack_versions(pid, mcs, loader),
        });
        (a.join().unwrap_or(Err("Something went wrong.".into())), b.join().unwrap_or(Ok(vec![])))
    });
    let (v, vers) = (v?, vers.unwrap_or_default());
    let needs: Vec<String> = best(&vers).map(|b| b.needs.iter().map(|n| n.0.clone()).filter(|n| !n.is_empty()).collect()).unwrap_or_default();
    let mut needs = if needs.is_empty() { vec![] } else { projects(&needs).unwrap_or_default() };
    needs.truncate(30);
    let side = match (v["client_side"].as_str().unwrap_or(""), v["server_side"].as_str().unwrap_or("")) {
        ("required" | "optional", "unsupported") => "Only your PC",
        ("required", "required") => "Your PC and the server",
        ("required", "optional") => "Your PC, the server can have it too",
        ("optional", "required") => "The server, your PC can have it too",
        ("optional", "optional") => "Either side can use it",
        ("unsupported", _) => "Only the server",
        _ => "",
    };
    let lic = [s(&v["license"]["name"]), s(&v["license"]["id"])].into_iter().find(|l| !l.is_empty()).unwrap_or_default();
    let lic = if lic.contains("LicenseRef") || lic.is_empty() { "The author's own".to_string() } else { lic };
    let mut facts: Vec<(String, String)> = vec![];
    if let Some(b) = best(&vers).filter(|_| v["project_type"] == "modpack") {
        facts = runs(b, v["downloads"].as_u64().unwrap_or(0));
    }
    let mut put = |k: &str, t: String| if !t.is_empty() { facts.push((k.into(), t)) };
    if let Some(b) = best(&vers) {
        put("Newest for you", b.name.clone());
        put("Size", size(b.size));
    }
    put("Last update", v["updated"].as_str().map(|d| day(date(d))).unwrap_or_default());
    put("Has to be on", side.into());
    put("Licence", lic);
    put("Followers", v["followers"].as_u64().map(commas).unwrap_or_default());
    let kind = s(&v["project_type"]);
    let mut links = vec![("Open on Modrinth".to_string(), format!("https://modrinth.com/{}/{}", if safe(&kind) { kind } else { "project".into() }, s(&v["slug"])))];
    for (k, n) in [("issues_url", "Report a problem"), ("source_url", "Its code"), ("wiki_url", "Wiki"), ("discord_url", "Discord")] {
        if let Some(u) = v[k].as_str().filter(|u| u.starts_with("https://")) {
            links.push((n.into(), u.into()));
        }
    }
    let mut g: Vec<&Value> = v["gallery"].as_array().into_iter().flatten().collect();
    g.sort_by_key(|x| (x["featured"] != true, x["ordering"].as_i64().unwrap_or(0)));
    Ok(About { hit: hit(&v), body: super::md::blocks(v["body"].as_str().unwrap_or("")), pics: g.iter().filter_map(|x| pair(picture(&x["url"]), picture(&x["raw_url"]))).take(12).collect(), needs, versions: vers.iter().take(8).map(|v| (v.name.clone(), v.at, v.kind.clone())).collect(), facts, links, fits: !vers.is_empty() })
}
pub fn size(n: u64) -> String {
    let m = n as f64 / 1_048_576.0;
    if m >= 1024.0 { format!("{:.1} GB", m / 1024.0) } else { format!("{:.1} MB", m.max(0.1)) }
}
pub fn day(t: i64) -> String {
    let (y, m, d) = shared::ymd(t.div_euclid(86400));
    format!("{d} {} {y}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1).clamp(0, 11) as usize])
}
fn commas(n: u64) -> String {
    let t = n.to_string();
    t.chars().enumerate().flat_map(|(i, c)| (i > 0 && (t.len() - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_newest_finished_version() {
        let v = |n: &str, k: &str| Ver { name: n.into(), kind: k.into(), ..Default::default() };
        assert_eq!(best(&[v("3", "beta"), v("2", "release"), v("1", "release")]).unwrap().name, "2");
        assert_eq!(best(&[v("3", "alpha"), v("2", "beta")]).unwrap().name, "3");
        assert_eq!((date("2026-12-08T00:01:01.217570Z"), commas(9774), commas(78007534)), (1796688061, "9,774".into(), "78,007,534".into()));
        assert!(safe("nvQzSEkH") && !safe("a/b") && !safe("..") && !safe(""));
    }
    #[test]
    fn a_packs_page_says_what_it_runs_on() {
        let say = |mc: &[&str], l: &[&str]| runs(&Ver { mc: mc.iter().map(|x| x.to_string()).collect(), loaders: l.iter().map(|x| x.to_string()).collect(), ..Default::default() }, 1234567).into_iter().map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(say(&["1.21.1"], &["mrpack", "neoforge"]), ["1.21.1", "NeoForge", "1,234,567"]);
        assert_eq!(say(&["1.9", "1.20.1", "1.20", "1.19.2"], &["fabric", "quilt"])[..2], ["1.9 to 1.20.1", "Fabric or Quilt"]);
        assert_eq!(say(&["1.20", "1.20.1"], &[])[..2], ["1.20.1, 1.20", "Not given"]);
        assert_eq!((&say(&["1.12.2"], &[])[1], &say(&[], &[])[1]), (&"Forge".to_string(), &"Not given".to_string()));
    }
    #[test]
    fn only_the_very_same_file_counts() {
        let (a, b, long) = ("a".repeat(40), "b".repeat(40), "c".repeat(128));
        let f = |sha1: &str, url: &str| json!({"hashes": {"sha1": sha1, "sha512": long}, "url": url});
        let good = format!("{CDN}data/x/mine.jar");
        let v = json!({a.clone(): {"files": [f(&b, "https://cdn.modrinth.com/data/x/other.jar"), f(&a, &good)]}, b.clone(): {"files": [f(&b, "https://evil.example/x.jar")]}, "c": {"files": [f(&a, &good)]}});
        assert_eq!(places(&v), [(a, (good, long.clone()))]);
    }
    #[test]
    fn only_known_places_and_whole_files() {
        let to = std::env::temp_dir().join("phoenix-never.jar");
        for u in ["https://example.com/a.jar", "http://cdn.modrinth.com/a.jar", "https://cdn.modrinth.com.example.com/a.jar"] {
            assert!(fetch(u, &[CDN], &"a".repeat(128), 1, &to, &|_| true).is_err());
        }
        assert!(fetch("https://cdn.modrinth.com/a.jar", &[CDN], "", 1, &to, &|_| true).is_err() && !to.exists());
    }
}

//! Starting the game without the Minecraft Launcher: its files come from Mojang and the loaders, checked one by one,
//! and Java gets the same start line the official launcher would make.
use super::sign::Pass;
use super::start::{get, java, java_age, json_of, loader, options, safe_version, sha1};
use super::{files, lock, Step};
use serde_json::Value;
use shared::craft::Pack;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const ODD: &str = "Mojang's files look different than expected.";
/// Where files of the game and its loaders may come from.
const HOSTS: [&str; 9] = ["https://libraries.minecraft.net/", "https://piston-data.mojang.com/", "https://piston-meta.mojang.com/", "https://launcher.mojang.com/", "https://resources.download.minecraft.net/", "https://maven.fabricmc.net/", "https://maven.quiltmc.org/", "https://maven.neoforged.net/", "https://maven.minecraftforge.net/"];

/// One file that has to be there. Without a checksum the server is asked for it.
#[derive(Clone, Debug, PartialEq)]
struct Need {
    to: PathBuf,
    url: String,
    sha: String,
    size: u64,
}
/// Whether something is meant for this PC.
fn meant(rules: &Value) -> bool {
    let Some(l) = rules.as_array().filter(|l| !l.is_empty()) else { return true };
    let mut yes = false;
    for r in l {
        let os = &r["os"];
        let here = os["name"].as_str().is_none_or(|n| n == "windows") && os["arch"].as_str().is_none_or(|a| a == "x86_64" || a == "x64") && os["version"].as_str().is_none_or(|v| v.starts_with("^10"));
        // demo mode, quick play and window sizes aren't used
        if here && r["features"].is_null() {
            yes = r["action"] == "allow";
        }
    }
    yes
}
/// "group:name:version:extra@ending" as a path, the way every library server lays them out.
fn maven(name: &str) -> Option<String> {
    let (name, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = name.split(':').collect();
    let (g, a, v) = (p.first()?.replace('.', "/"), *p.get(1)?, *p.get(2)?);
    let extra = p.get(3).map(|x| format!("-{x}")).unwrap_or_default();
    let path = format!("{g}/{a}/{v}/{a}-{v}{extra}.{ext}");
    files::inside(&path).map(|_| path)
}
/// The library without its version, so a loader's own version of it wins.
fn kin(name: &str) -> String {
    let p: Vec<&str> = name.split('@').next().unwrap_or("").split(':').collect();
    format!("{}:{}:{}", p.first().unwrap_or(&""), p.get(1).unwrap_or(&""), p.get(3).unwrap_or(&""))
}
/// What goes on the start line, and the archives with Windows files that old versions unpack first.
fn libraries(list: &[&Value], root: &Path) -> Result<(Vec<Need>, Vec<Need>), String> {
    let (mut path, mut native) = (vec![], vec![]);
    let mut had: HashSet<String> = HashSet::new();
    for v in list {
        let mut now = vec![];
        for l in v["libraries"].as_array().into_iter().flatten().filter(|l| meant(&l["rules"])) {
            let name = l["name"].as_str().ok_or(ODD)?;
            let need = |d: &Value| -> Result<Need, String> {
                let rel = d["path"].as_str().map(String::from).or_else(|| maven(name)).ok_or(ODD)?;
                Ok(Need { to: root.join("libraries").join(files::inside(&rel).ok_or(ODD)?), url: d["url"].as_str().unwrap_or("").into(), sha: d["sha1"].as_str().unwrap_or("").into(), size: d["size"].as_u64().unwrap_or(0) })
            };
            if let Some(k) = l["natives"]["windows"].as_str() {
                let d = &l["downloads"]["classifiers"][k.replace("${arch}", "64")];
                if d.is_object() {
                    native.push(need(d)?);
                }
            }
            if had.contains(&kin(name)) {
                continue;
            }
            let d = &l["downloads"]["artifact"];
            if d.is_object() {
                path.push(need(d)?);
            } else if l["downloads"].is_null() && l["natives"].is_null() {
                let rel = maven(name).ok_or(ODD)?;
                let base = l["url"].as_str().unwrap_or("https://libraries.minecraft.net/").replace("http://", "https://");
                path.push(Need { to: root.join("libraries").join(files::inside(&rel).ok_or(ODD)?), url: format!("{}/{rel}", base.trim_end_matches('/')), sha: l["sha1"].as_str().unwrap_or("").into(), size: l["size"].as_u64().unwrap_or(0) });
            }
            now.push(kin(name));
        }
        had.extend(now);
    }
    let mut seen = HashSet::new();
    path.retain(|n: &Need| seen.insert(n.to.clone()));
    Ok((path, native))
}
/// The words of a start line that count on this PC.
fn words(v: &Value) -> Vec<String> {
    let mut out = vec![];
    for a in v.as_array().into_iter().flatten() {
        match a {
            Value::String(s) => out.push(s.clone()),
            a if meant(&a["rules"]) => match &a["value"] {
                Value::String(s) => out.push(s.clone()),
                v => out.extend(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from))),
            },
            _ => {}
        }
    }
    out
}
/// Fills in "${name}". Words nobody knows stay as they are.
fn fill(t: &str, with: &HashMap<&str, String>) -> String {
    let (mut out, mut rest) = (String::new(), t);
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(e) = rest.find('}') else { break };
        match with.get(&rest[2..e]) {
            Some(v) => out.push_str(v),
            None => out.push_str(&rest[..=e]),
        }
        rest = &rest[e + 1..];
    }
    out + rest
}
/// The whole start line. `list` holds the loader's version first and the game's own last.
fn line(list: &[&Value], opts: &str, with: &HashMap<&str, String>) -> Result<Vec<String>, String> {
    let main = list.iter().find_map(|v| v["mainClass"].as_str()).ok_or(ODD)?;
    let mut out: Vec<String> = shared::craft::split_args(opts);
    let jvm: Vec<String> = list.iter().rev().flat_map(|v| words(&v["arguments"]["jvm"])).collect();
    if jvm.is_empty() {
        out.extend(["-Djava.library.path=${natives_directory}", "-Dminecraft.launcher.brand=${launcher_name}", "-Dminecraft.launcher.version=${launcher_version}", "-cp", "${classpath}"].map(String::from));
    }
    out.extend(jvm);
    if let Some(a) = list.iter().find_map(|v| v["logging"]["client"]["argument"].as_str()) {
        out.push(a.replace("${path}", "${log_file}"));
    }
    out.push(main.into());
    // old versions have one line, and a loader's line holds the game's too
    match list.iter().find_map(|v| v["minecraftArguments"].as_str()) {
        Some(a) => out.extend(a.split_whitespace().map(String::from)),
        None => out.extend(list.iter().rev().flat_map(|v| words(&v["arguments"]["game"]))),
    }
    Ok(out.iter().map(|w| fill(w, with)).collect())
}

fn there(n: &Need) -> bool {
    n.to.metadata().is_ok_and(|m| m.is_file() && m.len() > 0 && (n.size == 0 || m.len() == n.size))
}
fn fetch(n: &Need) -> Result<(), String> {
    let name = n.to.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if n.url.is_empty() {
        return Err(format!("The loader is missing {name}. Remove the pack's loader files and try again."));
    }
    if !HOSTS.iter().any(|h| n.url.starts_with(h)) {
        return Err(format!("{name} comes from a place Phoenix doesn't know, so it wasn't fetched."));
    }
    let b = get(&n.url, 400_000_000)?;
    let sum = if n.sha.is_empty() { String::from_utf8_lossy(&get(&format!("{}.sha1", n.url), 1000)?).trim().to_lowercase() } else { n.sha.to_lowercase() };
    if sum.len() < 40 || !sum.starts_with(&sha1(&b)) {
        return Err(format!("{name} arrived damaged, so it wasn't used."));
    }
    // half a file must never look like a whole one
    let part = n.to.with_file_name(format!("{name}.part"));
    files::write(&part, &b)?;
    fs::rename(&part, &n.to).map_err(|e| format!("{name} couldn't be saved: {e}"))
}
/// Gets what isn't there yet, a few at a time.
fn bring(l: Vec<Need>, what: &str, from: f32, to: f32, step: &Step) -> Result<(), String> {
    let mut seen = HashSet::new();
    let l: Vec<Need> = l.into_iter().filter(|n| !there(n) && seen.insert(n.to.clone())).collect();
    let all: u64 = l.iter().map(|n| n.size.max(1)).sum();
    let (next, got, err) = (AtomicUsize::new(0), AtomicU64::new(0), Mutex::new(None::<String>));
    std::thread::scope(|t| {
        for _ in 0..12.min(l.len()) {
            t.spawn(|| loop {
                let Some(n) = l.get(next.fetch_add(1, SeqCst)) else { return };
                if lock(&err).is_some() || step.stopped() {
                    return;
                }
                if let Err(e) = fetch(n) {
                    lock(&err).get_or_insert(e);
                }
                let g = got.fetch_add(n.size.max(1), SeqCst);
                step.say(what, from + (to - from) * g as f32 / all as f32);
            });
        }
    });
    match err.into_inner().unwrap_or_default() {
        Some(e) => Err(e),
        None if step.stopped() => Err("Stopped.".into()),
        None => Ok(()),
    }
}
/// Mojang's description of a version. Once it is here no server has to be asked again.
fn vanilla(root: &Path, mc: &str) -> Result<Value, String> {
    let f = root.join("versions").join(mc).join(format!("{mc}.json"));
    if let Some(v) = fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        return Ok(v);
    }
    let l = json_of("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?;
    let e = l["versions"].as_array().into_iter().flatten().find(|v| v["id"] == mc).ok_or(format!("Mojang doesn't have Minecraft {mc}."))?;
    let n = Need { to: f.clone(), url: e["url"].as_str().unwrap_or("").into(), sha: e["sha1"].as_str().ok_or(ODD)?.into(), size: 0 };
    fetch(&n)?;
    serde_json::from_slice(&fs::read(&f).map_err(|e| e.to_string())?).map_err(|_| ODD.into())
}
fn unpack(l: &[Need], to: &Path) -> Result<(), String> {
    for n in l {
        let bad = |_| format!("{} can't be opened.", n.to.display());
        let mut z = zip::ZipArchive::new(fs::File::open(&n.to).map_err(|e| e.to_string())?).map_err(bad)?;
        for i in 0..z.len() {
            let f = z.by_index(i).map_err(bad)?;
            let Some(rel) = files::inside(f.name()).filter(|r| r.extension().is_some_and(|e| e.eq_ignore_ascii_case("dll"))) else { continue };
            let mut b = vec![];
            f.take(100_000_000).read_to_end(&mut b).map_err(|e| e.to_string())?;
            let to = to.join(rel);
            // a game that is running holds them, and they are the same
            if to.metadata().map(|m| m.len()).ok() != Some(b.len() as u64) {
                files::write(&to, &b)?;
            }
        }
    }
    Ok(())
}

pub fn play(p: &Pack, data: &Path, pass: &Pass, step: &Step) -> Result<String, String> {
    if !safe_version(&p.mc) {
        return Err("Phoenix can't read this pack's version.".into());
    }
    let root = data.join("game");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    if files::free(&root) < 2_000_000_000 {
        return Err("The drive needs 2 GB of room for the game's files.".into());
    }
    step.say("Finding the game's files", 0.03);
    let base = vanilla(&root, &p.mc)?;
    let id = loader(p, data, &root, step)?;
    let own: Value = if id == p.mc { Value::Null } else { serde_json::from_str(&files::text(&root.join("versions").join(&id).join(format!("{id}.json")))).map_err(|_| "The loader's files can't be read.")? };
    let list: Vec<&Value> = [&own, &base].into_iter().filter(|v| !v.is_null()).collect();

    // the game, its libraries and what it logs with
    let (path, native) = libraries(&list, &root)?;
    let c = &base["downloads"]["client"];
    let jar = Need { to: root.join("versions").join(&p.mc).join(format!("{}.jar", p.mc)), url: c["url"].as_str().ok_or(ODD)?.into(), sha: c["sha1"].as_str().ok_or(ODD)?.into(), size: c["size"].as_u64().unwrap_or(0) };
    let mut all: Vec<Need> = path.iter().chain(&native).cloned().chain([jar.clone()]).collect();
    let log = &base["logging"]["client"]["file"];
    let log_file = match log["id"].as_str().and_then(files::inside) {
        Some(n) => {
            let to = root.join("assets").join("log_configs").join(n);
            all.push(Need { to: to.clone(), url: log["url"].as_str().unwrap_or("").into(), sha: log["sha1"].as_str().ok_or(ODD)?.into(), size: log["size"].as_u64().unwrap_or(0) });
            to
        }
        None => PathBuf::new(),
    };
    bring(all, "Getting the game", 0.05, 0.4, step)?;
    // loaders look for the game under their own version's name
    let client = root.join("versions").join(&id).join(format!("{id}.jar"));
    if client != jar.to && client.metadata().map(|m| m.len()).ok() != jar.to.metadata().map(|m| m.len()).ok() {
        fs::hard_link(&jar.to, &client).or_else(|_| fs::copy(&jar.to, &client).map(drop)).map_err(|e| e.to_string())?;
    }

    // sounds, languages and pictures
    let a = &base["assetIndex"];
    let name = a["id"].as_str().filter(|n| files::plain(n)).ok_or(ODD)?;
    let index = Need { to: root.join("assets").join("indexes").join(format!("{name}.json")), url: a["url"].as_str().unwrap_or("").into(), sha: a["sha1"].as_str().ok_or(ODD)?.into(), size: a["size"].as_u64().unwrap_or(0) };
    bring(vec![index.clone()], "Getting the game", 0.4, 0.42, step)?;
    let v: Value = serde_json::from_str(&files::text(&index.to)).map_err(|_| ODD)?;
    if v["virtual"] == true || v["map_to_resources"] == true {
        return Err(format!("Minecraft {} is too old for Phoenix to start. Use the Minecraft Launcher for this pack.", p.mc));
    }
    let objects = v["objects"].as_object().ok_or(ODD)?.values().map(|o| {
        let h = o["hash"].as_str().filter(|h| h.len() == 40 && h.chars().all(|c| c.is_ascii_hexdigit())).ok_or(ODD)?;
        Ok(Need { to: root.join("assets").join("objects").join(&h[..2]).join(h), url: format!("https://resources.download.minecraft.net/{}/{h}", &h[..2]), sha: h.into(), size: o["size"].as_u64().unwrap_or(0) })
    }).collect::<Result<Vec<_>, String>>()?;
    bring(objects, "Getting sounds and languages", 0.42, 0.85, step)?;

    let kind = base["javaVersion"]["component"].as_str().filter(|k| files::plain(k)).unwrap_or("jre-legacy");
    let exe = if p.java.is_empty() {
        java(data, &[kind], step)?
    } else {
        let own = PathBuf::from(&p.java);
        if let (Some(has), Some(need)) = (java_age(&own), base["javaVersion"]["majorVersion"].as_u64()) {
            if (has as u64) < need {
                return Err(format!("Minecraft {} needs Java {need}, and the one picked for this pack is Java {has}. Set it back to automatic, or pick a newer one.", p.mc));
            }
        }
        own
    };
    let natives = root.join("natives").join(&id);
    fs::create_dir_all(&natives).map_err(|e| e.to_string())?;
    unpack(&native, &natives)?;

    step.say("Starting the game", 0.97);
    let t = |p: &Path| p.to_string_lossy().into_owned();
    let class = path.iter().map(|n| &n.to).chain([&client]).map(|p| t(p)).collect::<Vec<_>>().join(";");
    let with = HashMap::from([
        ("auth_player_name", pass.name.clone()), ("auth_uuid", pass.uuid.clone()), ("auth_access_token", pass.token.clone()), ("auth_session", format!("token:{}:{}", pass.token, pass.uuid)),
        ("auth_xuid", "0".into()), ("clientid", "0".into()), ("user_type", "msa".into()), ("user_properties", "{}".into()),
        ("version_name", id.clone()), ("version_type", base["type"].as_str().unwrap_or("release").into()), ("game_directory", p.dir.clone()),
        ("assets_root", t(&root.join("assets"))), ("game_assets", t(&root.join("assets"))), ("assets_index_name", name.into()),
        ("natives_directory", t(&natives)), ("library_directory", t(&root.join("libraries"))), ("classpath_separator", ";".into()), ("classpath", class.clone()),
        ("launcher_name", "phoenix".into()), ("launcher_version", env!("CARGO_PKG_VERSION").into()), ("log_file", t(&log_file)),
    ]);
    let mut args = line(&list, &options(p), &with)?;
    let mut cmd = Command::new(&exe);
    // Windows takes 32,767 letters at most
    if args.iter().map(|a| a.len() + 3).sum::<usize>() > 30_000 {
        if let Some(i) = args.iter().position(|a| *a == class).filter(|i| *i > 0) {
            args.drain(i - 1..=i);
            cmd.env("CLASSPATH", &class);
        }
    }
    cmd.args(&args).current_dir(&p.dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).creation_flags(0x0800_0000);
    // what other programs set for Java isn't meant for the game
    for v in ["_JAVA_OPTIONS", "JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS"] {
        cmd.env_remove(v);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Java couldn't start: {e}"))?;
    // only the last lines are kept, for when it stops right away. They never go to a file
    let last = Arc::new(Mutex::new(String::new()));
    if let Some(e) = child.stderr.take() {
        let last = last.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(e).split(b'\n').map_while(Result::ok) {
                let l = String::from_utf8_lossy(&l).trim().to_string();
                if !l.is_empty() && !l.starts_with("at ") {
                    *lock(&last) = l;
                }
            }
        });
    }
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(250));
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())?.filter(|s| !s.success()) {
            let why: String = lock(&last).replace(&pass.token, "").chars().take(200).collect();
            return Err(format!("{} stopped right away (code {}). {}", p.name, s.code().unwrap_or(0), if why.is_empty() { "Its folder has a logs folder that says more.".into() } else { format!("It said: {why}") }));
        }
    }
    Ok(format!("{} is starting. The first time takes longest.", p.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn libraries_for_this_pc_and_the_loaders_own_first() {
        let root = Path::new("R");
        let art = |p: &str| json!({"path": p, "url": format!("https://libraries.minecraft.net/{p}"), "sha1": "x", "size": 1});
        let base = json!({"libraries": [
            {"name": "a.b:asm:1.0", "downloads": {"artifact": art("a/b/asm/1.0/asm-1.0.jar")}},
            {"name": "org.lwjgl:lwjgl:3", "downloads": {"artifact": art("l/l.jar")}},
            {"name": "org.lwjgl:lwjgl:3", "natives": {"windows": "natives-windows"}, "downloads": {"artifact": art("l/l.jar"), "classifiers": {"natives-windows": art("l/w.jar")}}},
            {"name": "mac:only:1", "rules": [{"action": "allow", "os": {"name": "osx"}}], "downloads": {"artifact": art("m.jar")}},
            {"name": "not:mac:1", "rules": [{"action": "allow"}, {"action": "disallow", "os": {"name": "osx"}}], "downloads": {"artifact": art("n.jar")}}]});
        let own = json!({"libraries": [{"name": "a.b:asm:2.0", "url": "https://maven.fabricmc.net/"}]});
        let (p, n) = libraries(&[&own, &base], root).unwrap();
        assert_eq!(p.iter().map(|n| n.to.to_string_lossy().replace('\\', "/")).collect::<Vec<_>>(), ["R/libraries/a/b/asm/2.0/asm-2.0.jar", "R/libraries/l/l.jar", "R/libraries/n.jar"]);
        assert_eq!((p[0].url.as_str(), n.len()), ("https://maven.fabricmc.net/a/b/asm/2.0/asm-2.0.jar", 1));
        assert!(libraries(&[&json!({"libraries": [{"name": "a:b:1", "downloads": {"artifact": art("../../x.jar")}}]})], root).is_err());
        assert_eq!((maven("g.h:a:1:x@zip").as_deref(), maven("..:a:1")), (Some("g/h/a/1/a-1-x.zip"), None));
    }
    #[test]
    fn start_lines_old_and_new() {
        let with = HashMap::from([("classpath", "C".to_string()), ("auth_player_name", "Alex ${classpath}".to_string()), ("game_directory", "D:\\My pack".to_string())]);
        let base = json!({"mainClass": "net.Main", "arguments": {"jvm": ["-cp", "${classpath}", {"rules": [{"action": "allow", "os": {"name": "osx"}}], "value": "-mac"}], "game": ["--username", "${auth_player_name}", "--gameDir", "${game_directory}", {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}]}});
        let own = json!({"mainClass": "loader.Main", "arguments": {"jvm": ["-Dx=${unknown}"], "game": ["--fml"]}});
        let l = line(&[&own, &base], "-Xmx6G", &with).unwrap();
        let i = l.iter().position(|w| w == "-cp").unwrap();
        // a name can't smuggle in more, because filled in words aren't read again
        assert_eq!(l[i..], ["-cp", "C", "-Dx=${unknown}", "loader.Main", "--username", "Alex ${classpath}", "--gameDir", "D:\\My pack", "--fml"]);
        assert_eq!(l[0], "-Xmx6G");
        let l = line(&[&json!({"mainClass": "launch.Launch", "minecraftArguments": "--username ${auth_player_name} --tweak x"}), &json!({"mainClass": "net.Main", "minecraftArguments": "--username ${auth_player_name}"})], "-Xmx2G", &with).unwrap();
        assert_eq!(l[l.len() - 5..], ["launch.Launch", "--username", "Alex ${classpath}", "--tweak", "x"]);
        assert!(l.contains(&"-cp".to_string()) && l[0] == "-Xmx2G");
    }
}

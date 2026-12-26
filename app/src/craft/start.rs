//! Getting a pack ready and handing it to the official Minecraft Launcher, which signs the player in and starts the game.
use super::files::{copy, hex, plain, text, write};
use super::rinth::AGENT;
use super::Step;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use shared::craft::{split_args, Pack};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;

/// Phoenix's own Application (client) ID from Entra, for signing in without the Minecraft Launcher.
/// It isn't a secret. Put our own ID here, approved by Mojang: with the placeholder, Microsoft turns every sign-in down.
pub const MICROSOFT_ID: &str = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";
/// Phoenix's own CurseForge key, from console.curseforge.com. Paste it between the quotes, $ signs too.
/// It goes into the program, so anyone who has Phoenix can dig it out. Left empty, CurseForge isn't searched,
/// and players download its files by hand.
pub const CURSEFORGE_KEY: &str = "$2a$10$wuAJuNZuted3NORVmpgUC.m8sI.pv1tOPKZyBgLFGjxFp/br0lZCC";
const STORE_APP: &str = "shell:appsFolder\\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft";

/// The folder the Minecraft Launcher works in.
pub fn dot() -> PathBuf {
    std::env::var_os("PHOENIX_MC").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(".minecraft"))
}
fn old_launcher() -> Option<PathBuf> {
    // a stand-in while testing
    if let Some(p) = std::env::var_os("PHOENIX_LAUNCHER") {
        return Some(p.into());
    }
    ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v)).map(|d| PathBuf::from(d).join("Minecraft Launcher\\MinecraftLauncher.exe")).find(|p| p.is_file())
}
fn has_launcher() -> bool {
    old_launcher().is_some() || crate::gone::package(STORE_APP).is_some()
}
fn lists() -> Vec<PathBuf> {
    ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"].iter().map(|n| dot().join(n)).filter(|p| p.is_file()).collect()
}
/// "ok", "new" when it was never opened, or "none"
pub fn launcher() -> &'static str {
    match (has_launcher(), lists().is_empty()) {
        (false, _) => "none",
        (_, true) => "new",
        _ => "ok",
    }
}
fn launcher_runs() -> bool {
    crate::clock::Procs::default().list().iter().any(|p| p.1.contains("\\minecraft launcher\\") || p.1.contains("4297127d64ec6"))
}

// ---- fetching

pub fn get(url: &str, most: u64) -> Result<Vec<u8>, String> {
    let host = url.trim_start_matches("https://").split('/').next().unwrap_or("").to_string();
    let bad = |_| format!("{host} can't be reached right now.");
    let mut last = String::new();
    for n in 0..3 {
        std::thread::sleep(Duration::from_secs(n * 2));
        match ureq::get(super::sign::at(url)).header("User-Agent", AGENT).config().timeout_global(Some(Duration::from_secs(600))).build().call() {
            Ok(mut a) => match a.body_mut().with_config().limit(most).read_to_vec() {
                Ok(b) => return Ok(b),
                Err(_) => last = format!("The download from {host} stopped halfway."),
            },
            Err(ureq::Error::StatusCode(404)) => return Err(format!("{host} doesn't have what this pack needs.")),
            Err(e) => last = bad(e),
        }
    }
    Err(last)
}
pub fn json_of(url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get(url, 60_000_000)?).map_err(|_| "The loader's website sent something Phoenix couldn't read.".into())
}
pub fn sha1(b: &[u8]) -> String {
    hex(&Sha1::digest(b))
}

// ---- loaders

fn newest(list: Vec<String>) -> Option<String> {
    let done = list.iter().filter(|v| !v.contains('-')).max_by_key(|v| super::files::nums(v)).cloned();
    done.or_else(|| list.into_iter().max_by_key(|v| super::files::nums(&v.replace("-beta", ""))))
}
/// NeoForge puts the game's version in front of its own: 1.21.1 becomes 21.1, and 26.4 becomes 26.4.0.
fn neo_front(mc: &str) -> String {
    let n = super::files::nums(mc);
    match n.as_slice() {
        [1, a, rest @ ..] => format!("{a}.{}.", rest.first().unwrap_or(&0)),
        [a, b, rest @ ..] => format!("{a}.{b}.{}.", rest.first().unwrap_or(&0)),
        _ => String::from("?"),
    }
}
/// The loader version to use for a version of the game.
pub fn build_for(mc: &str, loader: &str) -> Result<String, String> {
    let none = || format!("There's no {loader} for Minecraft {mc}.");
    let list = |v: &Value| v.as_array().into_iter().flatten().filter_map(|x| x["loader"]["version"].as_str().map(String::from)).collect::<Vec<_>>();
    match loader {
        "" => Ok(String::new()),
        "NeoForge" => {
            let v = json_of("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge")?;
            let front = neo_front(mc);
            newest(v["versions"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| x.starts_with(&front)).map(String::from).collect()).ok_or_else(none)
        }
        "Forge" => {
            let v = json_of("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json")?;
            ["recommended", "latest"].iter().find_map(|k| v["promos"][format!("{mc}-{k}")].as_str()).map(String::from).ok_or_else(none)
        }
        "Fabric" => newest(list(&json_of(&format!("https://meta.fabricmc.net/v2/versions/loader/{mc}")).map_err(|_| none())?)).ok_or_else(none),
        "Quilt" => newest(list(&json_of(&format!("https://meta.quiltmc.org/v3/versions/loader/{mc}")).map_err(|_| none())?)).ok_or_else(none),
        _ => Err(none()),
    }
}
pub fn safe_version(v: &str) -> bool {
    !v.is_empty() && plain(v) && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_+".contains(c))
}
/// The version the loader made, when it is there.
fn installed(dir: &Path, p: &Pack) -> Option<String> {
    if p.loader.is_empty() {
        return Some(p.mc.clone());
    }
    let word = p.loader.to_lowercase();
    fs::read_dir(dir.join("versions")).ok()?.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).find(|n| {
        let l = n.to_lowercase();
        l.contains(&word) && (word != "forge" || !l.contains("neoforge")) && l.split(['-', '_']).any(|x| x == p.build.to_lowercase()) | l.ends_with(&p.build.to_lowercase()) && {
            let v: Value = serde_json::from_str(&text(&dir.join("versions").join(n).join(format!("{n}.json")))).unwrap_or_default();
            v["inheritsFrom"].as_str().is_none_or(|i| i == p.mc) && v["mainClass"].is_string()
        }
    })
}
/// Makes sure the pack's loader is in `to`, the folder of the Minecraft Launcher or Phoenix's own, and returns the version's name.
pub fn loader(p: &Pack, data: &Path, to: &Path, step: &Step) -> Result<String, String> {
    if !safe_version(&p.mc) || (!p.loader.is_empty() && !safe_version(&p.build)) {
        return Err("Phoenix can't read this pack's version.".into());
    }
    if let Some(v) = installed(to, p) {
        return Ok(v);
    }
    let name = format!("{} {}", p.loader, p.build);
    match p.loader.as_str() {
        "Fabric" | "Quilt" => {
            step.say(&format!("Getting {name}"), 0.3);
            let base = if p.loader == "Fabric" { "https://meta.fabricmc.net/v2" } else { "https://meta.quiltmc.org/v3" };
            let v = json_of(&format!("{base}/versions/loader/{}/{}/profile/json", p.mc, p.build))?;
            let id = v["id"].as_str().filter(|i| safe_version(i)).ok_or("The loader's website sent something Phoenix couldn't read.")?.to_string();
            write(&to.join("versions").join(&id).join(format!("{id}.json")), &serde_json::to_vec_pretty(&v).unwrap())?;
        }
        "NeoForge" | "Forge" => {
            let neo = p.loader == "NeoForge";
            let url = match (neo, p.mc.as_str()) {
                (true, "1.20.1") => format!("https://maven.neoforged.net/releases/net/neoforged/forge/1.20.1-{0}/forge-1.20.1-{0}-installer.jar", p.build),
                (true, _) => format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{0}/neoforge-{0}-installer.jar", p.build),
                _ => format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{0}-{1}/forge-{0}-{1}-installer.jar", p.mc, p.build),
            };
            step.say(&format!("Getting {name}"), 0.05);
            let jar = get(&url, 80_000_000)?;
            let sum = get(&format!("{url}.sha1"), 1000)?;
            if !String::from_utf8_lossy(&sum).trim().to_lowercase().starts_with(&sha1(&jar)) {
                return Err(format!("{name} arrived damaged, so it wasn't used."));
            }
            let java = java(data, &["java-runtime-delta", "java-runtime-epsilon", "java-runtime-gamma"], step)?;
            // its installer works in a folder of its own, and only the result goes to the Minecraft Launcher
            let work = data.join("loader");
            let _ = fs::remove_dir_all(&work);
            write(&work.join("installer.jar"), &jar)?;
            write(&work.join("launcher_profiles.json"), b"{\"profiles\":{}}")?;
            let r = run_installer(&java, &work, neo, step).and_then(|_| {
                let v = installed(&work, p).ok_or(format!("{name} couldn't be set up. Its installer finished without an answer."))?;
                step.say("Putting the loader in its place", 0.95);
                copy(&work.join("libraries"), &to.join("libraries"), &|_| false, &mut |_| !step.stopped())?;
                copy(&work.join("versions").join(&v), &to.join("versions").join(&v), &|_| false, &mut |_| true)
            });
            let _ = fs::remove_dir_all(&work);
            r?;
        }
        _ => {}
    }
    installed(to, p).ok_or(format!("{name} couldn't be set up."))
}
fn run_installer(java: &Path, work: &Path, neo: bool, step: &Step) -> Result<(), String> {
    let log = fs::File::create(work.join("phoenix.log")).map_err(|e| e.to_string())?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut c = std::process::Command::new(java)
        .args(["-Xmx1G", "-jar", "installer.jar", if neo { "--install-client" } else { "--installClient" }])
        .arg(work)
        .current_dir(work)
        .stdin(std::process::Stdio::null())
        .stdout(log)
        .stderr(log2)
        // no black window
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("Java couldn't start: {e}"))?;
    for n in 0.. {
        if let Some(s) = c.try_wait().map_err(|e| e.to_string())? {
            if s.success() {
                return Ok(());
            }
            let t = text(&work.join("phoenix.log"));
            let why = t.lines().rev().find(|l| !l.trim().is_empty() && !l.trim_start().starts_with("at ")).unwrap_or("").trim().chars().take(200).collect::<String>();
            return Err(format!("The loader's installer stopped. It said: {why}"));
        }
        if step.stopped() || n > 1800 {
            let _ = c.kill();
            let _ = c.wait();
            return Err(if n > 1800 { "The loader's installer took too long, so Phoenix stopped it.".into() } else { "Stopped.".into() });
        }
        step.say("Setting up the loader, this can take a few minutes", 0.2 + (n as f32 / 240.0).min(1.0) * 0.7);
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

// ---- Java, for the installers and for games Phoenix starts itself

/// Any of these kinds of Java, from a launcher that has it already or else from Mojang.
pub fn java(data: &Path, kinds: &[&str], step: &Step) -> Result<PathBuf, String> {
    let mine = data.join("java").join(kinds[0]);
    let env = |v: &str| PathBuf::from(std::env::var_os(v).unwrap_or_default());
    let game = env("LOCALAPPDATA").join("Packages\\Microsoft.4297127D64EC6_8wekyb3d8bbwe\\LocalCache\\Local\\runtime");
    let mut l = vec![mine.join("bin\\java.exe")];
    for k in kinds.iter().copied() {
        l.extend([&game, &dot().join("runtime"), &env("ProgramFiles(x86)").join("Minecraft Launcher\\runtime")].iter().map(|r| r.join(k).join("windows-x64").join(k).join("bin\\java.exe")));
        l.push(super::prism::root().join("java").join(k).join("bin\\java.exe"));
    }
    if let Some(j) = l.into_iter().find(|p| p.is_file()) {
        return Ok(j);
    }
    // Mojang's own Java, the same the game uses
    step.say("Getting Java from Mojang", 0.1);
    let all = json_of("https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json")?;
    let bad = "Mojang's Java list looks different than expected.";
    let url = all["windows-x64"][kinds[0]][0]["manifest"]["url"].as_str().filter(|u| u.starts_with("https://piston-meta.mojang.com/")).ok_or(bad)?;
    let files: Vec<(PathBuf, String, String)> = json_of(url)?["files"]
        .as_object()
        .ok_or(bad)?
        .iter()
        .filter(|(_, v)| v["type"] == "file")
        .filter_map(|(k, v)| {
            let raw = &v["downloads"]["raw"];
            Some((super::files::inside(k)?, raw["url"].as_str().filter(|u| u.starts_with("https://piston-data.mojang.com/"))?.into(), raw["sha1"].as_str()?.into()))
        })
        .collect();
    let part = data.join("java").join("part");
    let _ = fs::remove_dir_all(&part);
    let (next, err) = (AtomicUsize::new(0), Mutex::new(None::<String>));
    std::thread::scope(|t| {
        for _ in 0..8 {
            t.spawn(|| loop {
                let Some((p, url, sum)) = files.get(next.fetch_add(1, SeqCst)) else { return };
                if err.lock().unwrap().is_some() || step.stopped() {
                    return;
                }
                let r = get(url, 200_000_000).and_then(|b| if sha1(&b) == *sum { write(&part.join(p), &b) } else { Err("Java arrived damaged.".into()) });
                if let Err(e) = r {
                    *err.lock().unwrap() = Some(e);
                }
                step.say("Getting Java from Mojang", 0.1 + 0.1 * next.load(SeqCst) as f32 / files.len() as f32);
            });
        }
    });
    if let Some(e) = err.into_inner().unwrap() {
        return Err(e);
    }
    if step.stopped() {
        return Err("Stopped.".into());
    }
    let _ = fs::remove_dir_all(&mine);
    fs::rename(&part, &mine).map_err(|e| e.to_string())?;
    let j = mine.join("bin\\java.exe");
    j.is_file().then_some(j).ok_or(bad.into())
}

// ---- the launcher's list

fn iso(t: i64) -> String {
    let (y, m, d) = shared::ymd(t.div_euclid(86400));
    let s = t.rem_euclid(86400);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", s / 3600, s / 60 % 60, s % 60)
}
/// Memory and everything else Java is started with. The player's own options come last, so they win.
pub fn options(p: &Pack) -> String {
    let own = split_args(&p.args);
    let mut l = vec![];
    if !own.iter().any(|a| a.starts_with("-Xmx")) {
        l.push(format!("-Xmx{}G", p.mem.max(2)));
    }
    // Java doesn't start with two ways of cleaning up
    if !own.iter().any(|a| a.starts_with("-XX:+Use") && a.ends_with("GC")) {
        l.push("-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M".into());
    }
    if !own.is_empty() {
        l.push(p.args.trim().into());
    }
    l.join(" ")
}
/// Which Java a program is, from the note beside it: 8, 17, 21.
pub fn java_age(exe: &Path) -> Option<u32> {
    let t = text(&exe.parent()?.parent()?.join("release"));
    let v = t.lines().find_map(|l| l.strip_prefix("JAVA_VERSION="))?.trim().trim_matches('"').to_string();
    v.strip_prefix("1.").unwrap_or(&v).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}
/// Every Java on this PC that is easy to find, with a name for it.
pub fn javas(data: &Path) -> Vec<(String, String)> {
    let files = PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_default());
    let mut roots: Vec<PathBuf> = ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft", "Amazon Corretto"].iter().map(|n| files.join(n)).collect();
    roots.extend([data.join("java"), super::prism::root().join("java")]);
    let mut l: Vec<(u32, String, String)> = roots.iter().flat_map(|r| fs::read_dir(r).into_iter().flatten().flatten()).filter_map(|f| {
        let exe = f.path().join("bin\\java.exe");
        let n = java_age(&exe).filter(|_| exe.is_file())?;
        Some((n, exe.to_string_lossy().into_owned(), format!("Java {n}, {}", f.file_name().to_string_lossy())))
    }).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)));
    l.into_iter().map(|x| (x.1, x.2)).collect()
}
/// The launcher wants the Java without a black window.
fn quiet(java: &str) -> String {
    let w = Path::new(java).with_file_name("javaw.exe");
    if w.is_file() { w.to_string_lossy().into_owned() } else { java.into() }
}
/// Puts the pack in the list, or brings it up to date, and leaves everything else as it is.
fn enter(list: &str, p: &Pack, version: &str, now: i64) -> Result<String, String> {
    let mut v: Value = serde_json::from_str(list).map_err(|_| "Phoenix can't read the Minecraft Launcher's list, so it was left alone.")?;
    if !v.is_object() || !(v["profiles"].is_object() || v["profiles"].is_null()) {
        return Err("Phoenix can't read the Minecraft Launcher's list, so it was left alone.".into());
    }
    if v["profiles"].is_null() {
        v["profiles"] = json!({});
    }
    let e = &mut v["profiles"][format!("phoenix-{}", p.id)];
    if !e.is_object() {
        *e = json!({"created": iso(p.made), "icon": "Grass"});
    }
    e["name"] = json!(p.name);
    e["type"] = json!("custom");
    e["gameDir"] = json!(p.dir);
    e["lastVersionId"] = json!(version);
    // the launcher picks the one used last
    e["lastUsed"] = json!(iso(now));
    e["javaArgs"] = json!(options(p));
    if p.java.is_empty() {
        e.as_object_mut().map(|o| o.remove("javaDir"));
    } else {
        e["javaDir"] = json!(quiet(&p.java));
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}
fn listed(p: &Pack, version: &str) -> bool {
    let l = lists();
    !l.is_empty() && l.iter().all(|f| {
        let v: Value = serde_json::from_str(&text(f)).unwrap_or_default();
        let e = &v["profiles"][format!("phoenix-{}", p.id)];
        e["lastVersionId"] == version && e["gameDir"] == p.dir.as_str() && e["javaArgs"] == options(p).as_str() && e["javaDir"].as_str().unwrap_or("") == if p.java.is_empty() { String::new() } else { quiet(&p.java) }
    })
}
/// Takes a pack out of the launcher's list.
pub fn forget(id: &str) {
    if launcher_runs() {
        return;
    }
    for f in lists() {
        let Ok(mut v) = serde_json::from_str::<Value>(&text(&f)) else { continue };
        if v["profiles"].as_object_mut().is_some_and(|o| o.remove(&format!("phoenix-{id}")).is_some()) {
            let _ = write(&f, serde_json::to_string_pretty(&v).unwrap_or_default().as_bytes());
        }
    }
}
pub fn open() -> Result<(), String> {
    match old_launcher() {
        Some(e) => crate::pc::open(&e.to_string_lossy(), "", ""),
        None => crate::pc::open(STORE_APP, "", ""),
    }
}
/// Gets a pack ready and opens the Minecraft Launcher. Returns what the player has to know.
pub fn play(p: &Pack, data: &Path, step: &Step) -> Result<String, String> {
    match launcher() {
        "none" => return Err("The Minecraft Launcher isn't on this PC yet. Install it, sign in and open it once.".into()),
        "new" => return Err("Open the Minecraft Launcher once and sign in. After that Phoenix can add your packs to it.".into()),
        _ => {}
    }
    let v = loader(p, data, &dot(), step)?;
    let runs = launcher_runs();
    if runs && !listed(p, &v) {
        // it writes its own list when it closes, so what is added now would be lost
        return Err("Close the Minecraft Launcher first, so it can see this pack, then press Play again.".into());
    }
    if !runs {
        for f in lists() {
            let t = text(&f);
            let new = enter(&t, p, &v, crate::unix())?;
            let safe = f.with_extension("before-phoenix.json");
            if !safe.exists() {
                write(&safe, t.as_bytes())?;
            }
            write(&f, new.as_bytes())?;
        }
    }
    open()?;
    Ok(if runs { format!("Pick {} in the Minecraft Launcher and press Play there.", p.name) } else { format!("{} is on top in the Minecraft Launcher. Press Play there.", p.name) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launchers_list_keeps_everything_else() {
        let p = Pack { id: "7".into(), name: "My \"pack\"".into(), dir: "D:\\Packs\\My pack".into(), mem: 6, ..Default::default() };
        let old = r#"{"profiles":{"abc":{"name":"Mine","lastUsed":"2026-01-01T00:00:00.000Z","resolution":{"width":5}}},"settings":{"x":true},"version":4}"#;
        let one = enter(old, &p, "neoforge-21.1.268", 1796688061).unwrap();
        let two: Value = serde_json::from_str(&enter(&one, &p, "neoforge-21.1.300", 1796688090).unwrap()).unwrap();
        let was: Value = serde_json::from_str(old).unwrap();
        assert_eq!((&two["profiles"]["abc"], &two["settings"], &two["version"], two["profiles"].as_object().unwrap().len()), (&was["profiles"]["abc"], &was["settings"], &was["version"], 2));
        let e = &two["profiles"]["phoenix-7"];
        assert_eq!((e["name"].as_str(), e["lastVersionId"].as_str(), e["gameDir"].as_str(), e["lastUsed"].as_str()), (Some("My \"pack\""), Some("neoforge-21.1.300"), Some("D:\\Packs\\My pack"), Some("2026-12-08T00:01:30.000Z")));
        assert!(e["javaArgs"].as_str().unwrap().starts_with("-Xmx6G ") && e["javaDir"].is_null());
        let own = Pack { java: "D:\\none\\java.exe".into(), args: "-XX:+UseZGC".into(), ..p.clone() };
        let v: Value = serde_json::from_str(&enter(&one, &own, "x", 0).unwrap()).unwrap();
        assert_eq!((v["profiles"]["phoenix-7"]["javaDir"].as_str(), v["profiles"]["phoenix-7"]["javaArgs"].as_str()), (Some("D:\\none\\java.exe"), Some("-Xmx6G -XX:+UseZGC")));
        for bad in ["", "[]", "{\"profiles\":[]}", "{"] {
            assert!(enter(bad, &p, "x", 0).is_err());
        }
    }
    #[test]
    fn own_java_options() {
        use shared::craft::bad_args;
        let p = |a: &str| options(&Pack { mem: 6, args: a.into(), ..Default::default() });
        assert!(p("").starts_with("-Xmx6G -XX:+Unlock") && p("").ends_with("=32M"));
        assert_eq!(p(" -Xmx9G -XX:+UseShenandoahGC "), "-Xmx9G -XX:+UseShenandoahGC");
        assert!(p("-Xms2G").contains("UseG1GC") && p("-Xms2G").ends_with(" -Xms2G"));
        assert_eq!(split_args("-Da=\"b c\"  -Dx"), ["-Da=b c", "-Dx"]);
        assert!(["", "-Xms2G -Da=\"b c\"", "--add-opens java.base/java.lang=ALL-UNNAMED -Dx=1"].iter().all(|a| bad_args(a).is_none()));
        assert!(["6G", "-Xms2G more", "-jar x.jar", "-cp x", "-Da=\"b", "@file"].iter().all(|a| bad_args(a).is_some()));
    }
    #[test]
    fn loader_versions() {
        assert_eq!((neo_front("1.21.1"), neo_front("1.21"), neo_front("26.4"), neo_front("26.4.1")), ("21.1.".into(), "21.0.".into(), "26.4.0.".into(), "26.4.1.".into()));
        let l = |x: &[&str]| newest(x.iter().map(|s| s.to_string()).collect()).unwrap();
        assert_eq!((l(&["21.1.9", "21.1.268", "21.1.300-beta"]), l(&["26.4.1.4-beta", "26.4.1.15-beta"])), ("21.1.268".into(), "26.4.1.15-beta".into()));
        assert!(safe_version("1.20.1-forge") && !safe_version("..\\x") && !safe_version(""));
    }
}

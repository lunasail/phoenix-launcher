//! Notices when Steam or Epic is done with a download, and lets Windows say so with a button to play.
use crate::{launch, scan, scan_now, Store};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{Interface, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

/// An update smaller than this isn't worth a word.
const BIG: u64 = 1 << 30;

#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    id: String,
    title: String,
    done: bool,
    /// It could be played before, so this is an update
    old: bool,
    size: u64,
}
/// The newer Epic launcher has every game in one file.
fn read_all(f: &Path) -> Vec<State> {
    if f.extension().is_none_or(|e| e != "jsonl") {
        return read(f).into_iter().collect();
    }
    let list = scan::epic_lines(&std::fs::read(f).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default());
    let names = f.parent().map(scan::epic_names).unwrap_or_default();
    list.iter()
        .map(|j| {
            // it doesn't say how big an update is, so those stay quiet
            let old = j["version"].as_str().is_some_and(|v| !v.is_empty());
            State { id: format!("epic:{}", j["artifactId"].as_str().unwrap_or("")), title: scan::epic_name(j, &names), done: j["complete"].as_bool().unwrap_or(false), old, size: 0 }
        })
        .collect()
}
fn read(f: &Path) -> Option<State> {
    let t = String::from_utf8_lossy(&std::fs::read(f).ok()?).into_owned();
    if f.extension()? == "acf" {
        let v = scan::Vdf::parse(&t);
        let s = |k: &str| v.s(&["AppState", k]).to_string();
        let (id, flags) = (s("appid").parse::<u32>().ok()?, s("StateFlags").parse::<u32>().ok()?);
        if scan::TOOLS.contains(&id) {
            return None;
        }
        // 4 alone is ready, anything next to it means Steam is still busy with it
        return Some(State { id: format!("steam:{id}"), title: s("name"), done: flags == 4, old: flags & 4 != 0, size: s("BytesToDownload").parse().unwrap_or(0) });
    }
    let j: serde_json::Value = serde_json::from_str(&t).ok()?;
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    if s("LaunchExecutable").is_empty() || (!s("MainGameAppName").is_empty() && s("MainGameAppName") != s("AppName")) {
        return None;
    }
    Some(State { id: format!("epic:{}", s("AppName")), title: s("DisplayName"), done: !j["bIsIncompleteInstall"].as_bool().unwrap_or(false), old: false, size: BIG })
}

#[derive(Default)]
struct Watch {
    seen: HashMap<PathBuf, (SystemTime, Vec<State>)>,
    primed: bool,
}
impl Watch {
    /// The games that became ready since the last look. A file is only read when it changed.
    fn look(&mut self, files: Vec<PathBuf>) -> Vec<State> {
        let mut out = vec![];
        for f in files {
            let Ok(at) = f.metadata().and_then(|m| m.modified()) else { continue };
            let was = self.seen.get(&f);
            if was.is_some_and(|w| w.0 == at) {
                continue;
            }
            let mut kept = was.map(|w| w.1.clone()).unwrap_or_default();
            for mut n in read_all(&f) {
                let was = kept.iter().position(|w| w.id == n.id);
                let busy = match was.map(|i| &kept[i]) {
                    Some(w) if !w.done => {
                        // the size and whether it was there before are only certain while it loads
                        n.size = n.size.max(w.size);
                        n.old = w.old;
                        true
                    }
                    // so small that it was over between two looks
                    None => { n.old = false; self.primed }
                    _ => false,
                };
                if n.done && busy && (!n.old || n.size >= BIG) {
                    out.push(n.clone())
                }
                match was {
                    Some(i) => kept[i] = n,
                    None => kept.push(n),
                }
            }
            self.seen.insert(f, (at, kept));
        }
        self.primed = true;
        out
    }
}
/// Notices new games in the player's own folders. Only names are read, and only a new folder is measured, until it stops growing.
#[derive(Default)]
struct Folders {
    seen: HashMap<String, HashSet<PathBuf>>,
    fresh: HashMap<PathBuf, u64>,
}
impl Folders {
    /// Whether a new game is there and complete, as far as one can tell.
    fn look(&mut self, dirs: &[String]) -> bool {
        for d in dirs {
            // a drive that is unplugged keeps what was known about it
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            let here: HashSet<PathBuf> = rd.flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())).map(|f| f.path()).collect();
            if let Some(old) = self.seen.get(d) {
                self.fresh.extend(here.difference(old).map(|p| (p.clone(), 0)));
            }
            self.seen.insert(d.clone(), here);
        }
        let mut found = false;
        self.fresh.retain(|p, was| {
            if !p.is_dir() {
                return false;
            }
            let n = scan::weigh(p);
            let still = n > 0 && n == *was;
            *was = n;
            let done = still && scan::main_exe(p).is_some();
            found |= done;
            !done
        });
        found
    }
}
fn files() -> Vec<PathBuf> {
    let mut dirs = scan::steam_dirs();
    dirs.iter_mut().for_each(|d| d.push("steamapps"));
    dirs.push(Path::new(&std::env::var("ProgramData").unwrap_or("C:\\ProgramData".into())).join("Epic\\EpicGamesLauncher\\Data\\Manifests"));
    let new = scan::epic_home().join(scan::EPIC_LIST);
    dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "acf" || e == "item")).chain(new.is_file().then_some(new)).collect()
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn card(s: &State) -> String {
    let what = if s.old { "The update is done." } else { "It's installed and ready to play." };
    format!(r#"<toast launch="open"><visual><binding template="ToastGeneric"><text>{}</text><text>{what}</text></binding></visual><actions><action content="Play" arguments="play"/><action content="Later" arguments="later"/></actions></toast>"#, esc(&s.title))
}
/// Windows only shows messages from programs it knows by name.
fn name(app: &AppHandle) -> std::io::Result<String> {
    let id = app.config().identifier.clone();
    let icon = app.state::<Store>().file.with_file_name("notice.png");
    if !icon.exists() {
        std::fs::write(&icon, include_bytes!("../icons/icon.png"))?;
    }
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(format!("Software\\Classes\\AppUserModelId\\{id}"))?;
    k.set_value("DisplayName", &"Phoenix")?;
    k.set_value("IconUri", &icon.to_string_lossy().into_owned())?;
    Ok(id)
}
/// Windows forgets what a button does once its message is dropped here.
static KEPT: Mutex<Vec<ToastNotification>> = Mutex::new(vec![]);
fn tell(app: &AppHandle, s: &State) -> windows::core::Result<()> {
    let id = name(app).map_err(|_| windows::core::Error::empty())?;
    let x = XmlDocument::new()?;
    x.LoadXml(&HSTRING::from(card(s)))?;
    let t = ToastNotification::CreateToastNotification(&x)?;
    let (me, game) = (app.clone(), s.id.clone());
    t.Activated(&TypedEventHandler::new(move |_, a: windows::core::Ref<windows::core::IInspectable>| {
        let word = a.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).map(|a| a.to_string()).unwrap_or_default();
        let (me, game) = (me.clone(), game.clone());
        std::thread::spawn(move || match word.as_str() {
            "play" => drop(launch(me.clone(), me.state(), game)),
            "later" => {}
            _ => crate::edge::goto(me.clone(), me.state(), format!("game:{game}")),
        });
        Ok(())
    }))?;
    // the test copy stays quiet, its messages only go to the list
    if std::env::var_os("PHOENIX_DATA").is_some() {
        t.SetSuppressPopup(true)?;
    }
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(id))?.Show(&t)?;
    let mut k = KEPT.lock().unwrap();
    k.push(t);
    let n = k.len().saturating_sub(12);
    k.drain(..n);
    Ok(())
}

pub fn run(app: AppHandle) {
    let mut w = Watch::default();
    let mut own = Folders::default();
    for turn in 0u64.. {
        // once a minute, and never while a game runs
        if turn % 3 == 0 && app.state::<Store>().now.lock().unwrap().is_none() {
            let dirs = app.state::<Store>().data.lock().unwrap().settings.dirs.clone();
            if own.look(&dirs.unwrap_or_else(scan::default_dirs)) {
                scan_now(app.clone());
            }
        }
        let done = w.look(files());
        if !done.is_empty() {
            scan_now(app.clone());
            if app.state::<Store>().data.lock().unwrap().settings.ready {
                for s in &done {
                    let _ = tell(&app, s);
                    let _ = app.emit("ready", if s.old { format!("{} is up to date.", s.title) } else { format!("{} is ready to play.", s.title) });
                }
            }
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_folder_counts_once_it_stops_growing() {
        let d = std::env::temp_dir().join(format!("phoenix-folders-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Old")).unwrap();
        let dirs = [d.to_string_lossy().into_owned(), "Q:\\none".into()];
        let mut f = Folders::default();
        assert!(!f.look(&dirs));
        std::fs::create_dir_all(d.join("New")).unwrap();
        std::fs::write(d.join("New\\New.exe"), [0; 10]).unwrap();
        assert!(!f.look(&dirs));
        std::fs::write(d.join("New\\data"), [0; 10]).unwrap();
        assert!(!f.look(&dirs));
        assert!(f.look(&dirs));
        assert!(!f.look(&dirs));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn only_a_finished_download_is_told() {
        let d = std::env::temp_dir().join(format!("phoenix-ready-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut tick = 0;
        let mut put = |n: u32, flags: u32, size: u64| {
            let f = d.join(format!("appmanifest_{n}.acf"));
            std::fs::write(&f, format!("\"AppState\"\n{{\n\"appid\" \"{n}\"\n\"name\" \"Game {n}\"\n\"StateFlags\" \"{flags}\"\n\"BytesToDownload\" \"{size}\"\n}}")).unwrap();
            tick += 5;
            std::fs::File::options().write(true).open(&f).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(tick)).unwrap();
        };
        let mut w = Watch::default();
        let mut look = || { let mut l: Vec<String> = w.look(std::fs::read_dir(&d).unwrap().flatten().map(|f| f.path()).collect()).into_iter().map(|s| format!("{}{}", s.title, if s.old { " update" } else { "" })).collect(); l.sort(); l };
        put(1, 4, 0);
        put(2, 1026, 9 << 30);
        assert!(look().is_empty());
        put(2, 4, 9 << 30);
        put(1, 1030, 5 << 30);
        assert_eq!(look(), ["Game 2"]);
        put(1, 4, 0);
        put(3, 4, 100);
        assert_eq!(look(), ["Game 1 update", "Game 3"]);
        // a small update stays quiet, and nothing is told twice
        put(1, 6, 1000);
        assert!(look().is_empty());
        put(1, 4, 0);
        assert!(look().is_empty() && look().is_empty());
        // Epic's newer list has all games in one file
        let f = d.join(scan::EPIC_LIST);
        let line = |id: &str, more: &str| format!("{{\"installationId\":\"{id}\",\"dir\":\"D:\\\\{id}\",\"artifactId\":\"{id}\",\"launchExecutable\":\"x.exe\",{more}}}\n");
        let mut all = line("Old", "\"version\":\"1\",\"complete\":true");
        let mut w = Watch::default();
        let mut at = 0;
        let mut add = |t: String| {
            all += &t;
            std::fs::write(&f, &all).unwrap();
            at += 5;
            std::fs::File::options().write(true).open(&f).unwrap().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(at)).unwrap();
            w.look(vec![f.clone()]).into_iter().map(|s| s.title).collect::<Vec<_>>()
        };
        assert!(add(String::new()).is_empty());
        assert!(add(line("New", "\"complete\":false")).is_empty());
        assert_eq!(add(line("New", "\"version\":\"1\",\"complete\":true")), ["New"]);
        assert!(add(line("Old", "\"version\":\"1\",\"complete\":false")).is_empty() && add(line("Old", "\"version\":\"2\",\"complete\":true")).is_empty());
        let _ = std::fs::remove_dir_all(&d);
        assert!(card(&State { title: "A & <B>".into(), ..Default::default() }).contains("A &amp; &lt;B&gt;"));
    }
}
//! Finds games: Steam, Epic, Xbox and the player's own folders. Reads only, never writes.
use sha2::{Digest, Sha256};
use shared::{Game, Settings};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use winreg::{enums::*, RegKey};

fn text(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

/// Valve's text format as a tree.
#[derive(Debug, Default)]
pub struct Vdf {
    pub val: String,
    pub kids: Vec<(String, Vdf)>,
}
impl Vdf {
    pub fn parse(s: &str) -> Vdf {
        let b: Vec<char> = s.chars().collect();
        let mut i = 0;
        Self::block(&b, &mut i)
    }
    fn block(b: &[char], i: &mut usize) -> Vdf {
        let mut out = Vdf::default();
        let mut key: Option<String> = None;
        while *i < b.len() {
            match b[*i] {
                '"' => {
                    *i += 1;
                    let mut s = String::new();
                    while *i < b.len() && b[*i] != '"' {
                        if b[*i] == '\\' && *i + 1 < b.len() {
                            *i += 1;
                            s.push(match b[*i] {
                                'n' => '\n',
                                't' => '\t',
                                c => c,
                            });
                        } else {
                            s.push(b[*i]);
                        }
                        *i += 1;
                    }
                    *i += 1;
                    match key.take() {
                        None => key = Some(s),
                        Some(k) => out.kids.push((k, Vdf { val: s, kids: vec![] })),
                    }
                }
                '{' => {
                    *i += 1;
                    let v = Self::block(b, i);
                    out.kids.push((key.take().unwrap_or_default(), v));
                }
                '}' => {
                    *i += 1;
                    return out;
                }
                _ => *i += 1,
            }
        }
        out
    }
    pub fn at(&self, path: &[&str]) -> Option<&Vdf> {
        path.iter().try_fold(self, |v, k| v.kids.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|x| &x.1))
    }
    pub fn s(&self, path: &[&str]) -> &str {
        self.at(path).map(|v| v.val.as_str()).unwrap_or("")
    }
}

/// Tools that Steam lists next to games.
pub const TOOLS: [u32; 3] = [228980, 250820, 1070560];

pub fn steam_path() -> Option<PathBuf> {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?;
    let p: String = k.get_value("SteamPath").ok()?;
    Some(PathBuf::from(p.replace('/', "\\")))
}

/// Every folder Steam keeps games in.
pub fn steam_dirs() -> Vec<PathBuf> {
    let Some(root) = steam_path() else { return vec![] };
    let lib = Vdf::parse(&text(&root.join("steamapps\\libraryfolders.vdf")));
    let mut dirs = vec![root];
    if let Some(l) = lib.at(&["libraryfolders"]) {
        for (_, f) in &l.kids {
            let p = PathBuf::from(f.s(&["path"]));
            if !p.as_os_str().is_empty() && !dirs.iter().any(|d| d.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
                dirs.push(p);
            }
        }
    }
    dirs
}
pub fn steam() -> Vec<Game> {
    let Some(root) = steam_path() else { return vec![] };
    let mut m: HashMap<u32, Game> = HashMap::new();
    // hours for everything ever played, installed or not
    if let Ok(users) = fs::read_dir(root.join("userdata")) {
        for u in users.flatten() {
            let v = Vdf::parse(&text(&u.path().join("config\\localconfig.vdf")));
            let Some(apps) = v.at(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]) else { continue };
            for (id, a) in &apps.kids {
                let (Ok(id), min) = (id.parse::<u32>(), a.s(&["Playtime"]).parse::<u64>().unwrap_or(0)) else { continue };
                if min == 0 || TOOLS.contains(&id) {
                    continue;
                }
                let g = m.entry(id).or_insert_with(|| blank(id));
                g.store_min = g.store_min.max(min);
                g.last = g.last.max(a.s(&["LastPlayed"]).parse().unwrap_or(0));
            }
        }
    }
    for d in steam_dirs() {
        let Ok(rd) = fs::read_dir(d.join("steamapps")) else { continue };
        for f in rd.flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if !n.starts_with("appmanifest_") || !n.ends_with(".acf") {
                continue;
            }
            let v = Vdf::parse(&text(&f.path()));
            let Ok(id) = v.s(&["AppState", "appid"]).parse::<u32>() else { continue };
            // 4 means fully installed, extra bits mean an update is waiting
            if TOOLS.contains(&id) || v.s(&["AppState", "StateFlags"]).parse::<u32>().unwrap_or(0) & 4 == 0 {
                continue;
            }
            let g = m.entry(id).or_insert_with(|| blank(id));
            let (name, dir) = (v.s(&["AppState", "name"]).trim(), v.s(&["AppState", "installdir"]));
            g.installed = true;
            g.title = if name.starts_with("appid_") || name.is_empty() { dir.into() } else { name.into() };
            g.dir = d.join("steamapps\\common").join(dir).to_string_lossy().into_owned();
            g.launch = format!("steam://rungameid/{id}");
            g.disk = v.s(&["AppState", "SizeOnDisk"]).parse().unwrap_or(0);
            g.last = g.last.max(v.s(&["AppState", "LastPlayed"]).parse().unwrap_or(0));
        }
    }
    m.into_values().collect()
}
fn blank(id: u32) -> Game {
    Game { id: format!("steam:{id}"), src: "Steam".into(), steam_id: id, launch: format!("steam://install/{id}"), ..Default::default() }
}

/// Epic games from the launcher's older kind of list and its newer one.
pub fn epic() -> Vec<Game> {
    let mut g = epic_new(&epic_home());
    for x in epic_old() {
        if !g.iter().any(|n| n.id == x.id) {
            g.push(x)
        }
    }
    g
}
/// Where Epic's rewritten launcher keeps its things.
pub fn epic_home() -> PathBuf {
    let set = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Epic Games\\EpicGamesLauncher").and_then(|k| k.get_value::<String, _>("AppDataPath"));
    match set {
        Ok(p) if Path::new(&p).join(EPIC_LIST).is_file() => p.into(),
        _ => Path::new(&std::env::var("LOCALAPPDATA").unwrap_or_default()).join("com.epicgames.eglv2"),
    }
}
pub const EPIC_LIST: &str = "installations.jsonl";
/// The newer list gets a line for every change, so the last one about a game counts. Add-ons are left out.
pub fn epic_lines(list: &str) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = vec![];
    for j in list.lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()) {
        let Some(id) = j["installationId"].as_str() else { continue };
        match out.iter_mut().find(|o| o["installationId"] == id) {
            Some(o) => *o = j,
            None => out.push(j),
        }
    }
    out.retain(|j| j["parentInstallationId"].as_str().unwrap_or("").is_empty() && ["artifactId", "launchExecutable", "dir"].iter().all(|k| j[k].as_str().is_some_and(|s| !s.is_empty())));
    out
}
/// The newer list has no names, they are in the launcher's copy of the shop.
pub fn epic_names(home: &Path) -> HashMap<String, String> {
    let j: serde_json::Value = serde_json::from_str(&text(&home.join("cache\\prod\\catalog-cache.json"))).unwrap_or_default();
    j["items"].as_object().into_iter().flatten().filter_map(|(id, x)| Some((id.clone(), x["item"]["title"].as_str()?.trim().to_string()))).filter(|x| !x.1.is_empty()).collect()
}
/// The game's name: from the shop, from Windows' list of programs, or its folder.
pub fn epic_name(j: &serde_json::Value, names: &HashMap<String, String>) -> String {
    let s = |k: &str| j[k].as_str().unwrap_or("");
    names.get(s("itemId")).cloned().unwrap_or_else(|| {
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\EpicGames-{}", s("artifactId")));
        k.and_then(|k| k.get_value("DisplayName")).unwrap_or_else(|_| Path::new(s("dir")).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    })
}
/// Folders Epic is still filling for the first time, so they aren't taken for games of the player's own.
fn epic_unfinished(home: &Path) -> Vec<String> {
    epic_lines(&text(&home.join(EPIC_LIST))).iter().filter(|j| j["version"].as_str().unwrap_or("").is_empty()).map(|j| j["dir"].as_str().unwrap_or("").replace('/', "\\")).collect()
}
fn epic_new(home: &Path) -> Vec<Game> {
    let list = epic_lines(&text(&home.join(EPIC_LIST)));
    if list.is_empty() {
        return vec![];
    }
    let names = epic_names(home);
    list.iter()
        .filter_map(|j| {
            let s = |k: &str| j[k].as_str().unwrap_or("");
            let dir = s("dir").replace('/', "\\");
            let exe = Path::new(&dir).join(s("launchExecutable").replace('/', "\\"));
            // a first download has no version yet, and an uninstalled game has no program
            if s("version").is_empty() || !exe.is_file() {
                return None;
            }
            Some(Game {
                id: format!("epic:{}", s("artifactId")),
                title: epic_name(j, &names),
                src: "Epic".into(),
                installed: true,
                exe: exe.to_string_lossy().into_owned(),
                dir,
                launch: format!("com.epicgames.launcher://apps/{}:{}:{}?action=launch", s("namespace"), s("itemId"), s("artifactId")),
                ..Default::default()
            })
        })
        .collect()
}
fn epic_old() -> Vec<Game> {
    let base = std::env::var("ProgramData").unwrap_or("C:\\ProgramData".into());
    let Ok(rd) = fs::read_dir(Path::new(&base).join("Epic\\EpicGamesLauncher\\Data\\Manifests")) else { return vec![] };
    rd.flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "item"))
        .filter_map(|f| {
            let j: serde_json::Value = serde_json::from_str(&text(&f.path())).ok()?;
            let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
            // add-ons and content packs carry another game's name here
            if !j["bIsApplication"].as_bool().unwrap_or(true) || s("LaunchExecutable").is_empty() || (!s("MainGameAppName").is_empty() && s("MainGameAppName") != s("AppName")) {
                return None;
            }
            let dir = s("InstallLocation").replace('/', "\\");
            if !Path::new(&dir).exists() {
                return None;
            }
            Some(Game {
                id: format!("epic:{}", s("AppName")),
                title: s("DisplayName"),
                disk: j["InstallSize"].as_u64().unwrap_or(0),
                src: "Epic".into(),
                installed: true,
                exe: Path::new(&dir).join(s("LaunchExecutable").replace('/', "\\")).to_string_lossy().into_owned(),
                dir,
                launch: format!("com.epicgames.launcher://apps/{}%3A{}%3A{}?action=launch&silent=true", s("CatalogNamespace"), s("CatalogItemId"), s("AppName")),
                ..Default::default()
            })
        })
        .collect()
}

/// Windows turns a publisher into this 13-letter code for app folders.
pub fn publisher_code(publisher: &str) -> String {
    let bytes: Vec<u8> = publisher.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let h = Sha256::digest(&bytes);
    let mut bits: u128 = 0;
    for b in &h[..8] {
        bits = bits << 8 | *b as u128;
    }
    bits <<= 1;
    let abc = b"0123456789abcdefghjkmnpqrstvwxyz";
    (0..13).map(|i| abc[(bits >> (60 - i * 5) & 31) as usize] as char).collect()
}
fn attr(s: &str, tag: &str, name: &str) -> String {
    let Some(i) = s.find(&format!("<{tag}")) else { return String::new() };
    let t = &s[i..s[i..].find('>').map(|e| i + e).unwrap_or(s.len())];
    let Some(a) = t.find(&format!("{name}=\"")) else { return String::new() };
    let r = &t[a + name.len() + 2..];
    unxml(&r[..r.find('"').unwrap_or(0)])
}
fn unxml(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn drives() -> Vec<String> {
    (b'A'..=b'Z').map(|c| format!("{}:\\", c as char)).filter(|d| Path::new(d).exists()).collect()
}

pub fn xbox() -> Vec<Game> {
    let mut out = vec![];
    for d in drives() {
        let Ok(b) = fs::read(format!("{d}.GamingRoot")) else { continue };
        if b.len() < 10 {
            continue;
        }
        let w: Vec<u16> = b[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        let Ok(rd) = fs::read_dir(Path::new(&d).join(String::from_utf16_lossy(&w))) else { continue };
        for f in rd.flatten() {
            let dir = f.path().join("Content");
            let c = text(&dir.join("MicrosoftGame.config"));
            let (name, publisher) = (attr(&c, "Identity", "Name"), attr(&c, "Identity", "Publisher"));
            if name.is_empty() {
                continue;
            }
            let app = Some(attr(&c, "Executable", "Id")).filter(|s| !s.is_empty()).unwrap_or("Game".into());
            let shown = attr(&c, "ShellVisuals", "DefaultDisplayName");
            out.push(Game {
                id: format!("xbox:{name}"),
                title: if shown.is_empty() || shown.starts_with("ms-resource") { f.file_name().to_string_lossy().into_owned() } else { shown },
                src: "Xbox".into(),
                installed: true,
                exe: dir.join(attr(&c, "Executable", "Name")).to_string_lossy().into_owned(),
                launch: format!("shell:appsFolder\\{name}_{}!{app}", publisher_code(&publisher)),
                dir: dir.to_string_lossy().into_owned(),
                ..Default::default()
            });
        }
    }
    out
}

/// Riot keeps a list of what its client installed. Its games can only start through that client.
pub fn riot() -> Vec<Game> {
    let base = std::env::var("ProgramData").unwrap_or("C:\\ProgramData".into());
    riot_from(&text(&Path::new(&base).join("Riot Games\\RiotClientInstalls.json")))
}
fn riot_from(json: &str) -> Vec<Game> {
    let j: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(m) = j["associated_client"].as_object() else { return vec![] };
    m.iter()
        .filter_map(|(dir, client)| {
            let dir = dir.replace('/', "\\").trim_end_matches('\\').to_string();
            let low = dir.to_lowercase();
            let (title, product) = [("League of Legends", "league_of_legends"), ("VALORANT", "valorant"), ("Legends of Runeterra", "bacon"), ("2XKO", "lion")].into_iter().find(|x| low.contains(&x.0.to_lowercase()))?;
            // a few leftovers can stay behind after it was uninstalled
            main_exe(Path::new(&dir)).is_some().then(|| Game { id: format!("riot:{product}"), title: title.into(), src: "Riot".into(), installed: true, exe: client.as_str().unwrap_or("").replace('/', "\\"), dir, launch: product.into(), ..Default::default() })
        })
        .collect()
}

/// Folders named Games at the top of a drive, used until the player picks their own.
pub fn default_dirs() -> Vec<String> {
    drives().into_iter().map(|d| format!("{d}Games")).filter(|d| Path::new(d).is_dir()).collect()
}

const NOT_GAMES: [&str; 22] = ["unins", "setup", "install", "redist", "crash", "report", "helper", "dxweb", "vcredist", "dotnet", "update", "config", "settings", "server", "editor", "benchmark", "prereq", "cleanup", "touchup", "activation", "notification", "7z"];

/// The program most likely to start the game in this folder.
pub fn main_exe(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(i64, PathBuf)> = None;
    let want: String = squash(&dir.file_name()?.to_string_lossy());
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for f in rd.flatten() {
            seen += 1;
            if seen > 6000 {
                break;
            }
            let (p, Ok(t)) = (f.path(), f.file_type()) else { continue };
            if t.is_dir() {
                if depth < 4 {
                    stack.push((p, depth + 1));
                }
                continue;
            }
            if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                continue;
            }
            let stem = p.file_stem()?.to_string_lossy().to_lowercase();
            if NOT_GAMES.iter().any(|w| stem.contains(w)) {
                continue;
            }
            let s = squash(&stem);
            let near = s.len() > 2 && (want.contains(&s) || s.contains(&want));
            let mb = f.metadata().map(|m| m.len() / 1_000_000).unwrap_or(0).min(200) as i64;
            let score = mb + if near { 400 } else { 0 } - depth * 120;
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, p));
            }
        }
    }
    best.map(|b| b.1)
}
fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

pub fn own(dirs: &[String], taken: &[Game]) -> Vec<Game> {
    let mut out = vec![];
    for d in dirs {
        let Ok(rd) = fs::read_dir(d) else { continue };
        for f in rd.flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())) {
            let p = f.path().to_string_lossy().into_owned();
            let low = p.to_lowercase();
            if taken.iter().any(|g| !g.dir.is_empty() && (g.dir.to_lowercase() == low || crate::clock::inside(&g.dir.to_lowercase(), &low) || crate::clock::inside(&low, &g.dir.to_lowercase()))) {
                continue;
            }
            if let Some(e) = main_exe(&f.path()) {
                out.push(own_game(&f.file_name().to_string_lossy(), &p, &e.to_string_lossy()));
            }
        }
    }
    out
}
pub fn own_game(title: &str, dir: &str, exe: &str) -> Game {
    Game { id: format!("own:{}", exe.to_lowercase()), title: title.into(), src: "Your own".into(), installed: true, dir: dir.into(), exe: exe.into(), launch: exe.into(), ..Default::default() }
}

/// Every file in a folder added up. Links to other folders aren't followed.
pub fn weigh(dir: &Path) -> u64 {
    let (mut sum, mut stack) = (0, vec![dir.to_path_buf()]);
    while let Some(d) = stack.pop() {
        for f in fs::read_dir(d).into_iter().flatten().flatten() {
            match f.file_type() {
                Ok(t) if t.is_dir() => stack.push(f.path()),
                Ok(t) if t.is_file() => sum += f.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    sum
}

pub fn all(s: &Settings) -> Vec<Game> {
    let (a, b, c) = std::thread::scope(|t| {
        let a = t.spawn(|| if s.steam { steam() } else { vec![] });
        let b = t.spawn(|| if s.epic { epic() } else { vec![] });
        let c = t.spawn(|| if s.xbox { xbox() } else { vec![] });
        (a.join().unwrap_or_default(), b.join().unwrap_or_default(), c.join().unwrap_or_default())
    });
    let mut g = [a, b, c, riot()].concat();
    let mut o = own(&s.dirs.clone().unwrap_or_else(default_dirs), &g);
    let busy = epic_unfinished(&epic_home());
    o.retain(|g| !busy.iter().any(|b| b.eq_ignore_ascii_case(&g.dir)));
    g.extend(o);
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_valve_text() {
        let v = Vdf::parse("\"AppState\"\n{\n\t\"appid\"\t\"10\"\n\t\"name\"\t\"A \\\"quoted\\\" game\"\n\t\"sub\"\n\t{\n\t\t\"path\"\t\"D:\\\\Games\"\n\t}\n}");
        assert_eq!(v.s(&["appstate", "appid"]), "10");
        assert_eq!(v.s(&["AppState", "name"]), "A \"quoted\" game");
        assert_eq!(v.s(&["AppState", "sub", "path"]), "D:\\Games");
        assert_eq!(v.s(&["AppState", "missing"]), "");
    }

    #[test]
    fn publisher_code_matches_windows() {
        // Microsoft's own publisher name and its well-known code
        assert_eq!(publisher_code("CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US"), "8wekyb3d8bbwe");
    }

    #[test]
    fn reads_the_new_epic_list() {
        let d = std::env::temp_dir().join(format!("phoenix-epic-{}", std::process::id()));
        fs::create_dir_all(d.join("cache\\prod")).unwrap();
        fs::create_dir_all(d.join("Beat")).unwrap();
        fs::write(d.join("Beat\\B.exe"), "x").unwrap();
        let line = |id: &str, more: &str| format!("{{\"installationId\":\"{id}\",\"dir\":{},\"namespace\":\"n\",\"itemId\":\"i\",\"artifactId\":\"{id}\"{more}}}\n", serde_json::json!(d.join("Beat")));
        let write = |t: String| fs::write(d.join(EPIC_LIST), t).unwrap();
        let first = "{\"version\":1,\"entries\":0}\n".to_string() + &line("a", ",\"complete\":false,\"launchExecutable\":\"B.exe\"");
        write(first.clone());
        assert!(epic_new(&d).is_empty());
        assert_eq!(epic_unfinished(&d), [d.join("Beat").to_string_lossy()]);
        // done now, next to an add-on, a game that is gone and a line cut short
        write(first + &line("a", ",\"complete\":true,\"version\":\"1\",\"launchExecutable\":\"B.exe\"") + &line("b", ",\"version\":\"1\",\"launchExecutable\":\"\",\"parentInstallationId\":\"a\"") + &line("c", ",\"version\":\"1\",\"launchExecutable\":\"gone.exe\"") + "{\"inst");
        fs::write(d.join("cache\\prod\\catalog-cache.json"), "{\"items\":{\"i\":{\"item\":{\"title\":\"BEAT\"}}}}").unwrap();
        let g = epic_new(&d);
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].id.as_str(), g[0].title.as_str(), g[0].launch.as_str()), ("epic:a", "BEAT", "com.epicgames.launcher://apps/n:i:a?action=launch"));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn weighs_a_folder() {
        let d = std::env::temp_dir().join(format!("phoenix-weigh-{}", std::process::id()));
        fs::create_dir_all(d.join("a\\b")).unwrap();
        fs::write(d.join("x"), [0; 100]).unwrap();
        fs::write(d.join("a\\b\\y"), [0; 23]).unwrap();
        assert_eq!((weigh(&d), weigh(&d.join("none"))), (123, 0));
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn reads_attributes() {
        let x = "<Game><Identity Name=\"A.B\" Publisher=\"CN=X &amp; Y\"/><ShellVisuals DefaultDisplayName=\"Hi\"/></Game>";
        assert_eq!(attr(x, "Identity", "Publisher"), "CN=X & Y");
        assert_eq!(attr(x, "ShellVisuals", "DefaultDisplayName"), "Hi");
        assert_eq!(attr(x, "Nope", "Name"), "");
    }
}

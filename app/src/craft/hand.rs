//! Mods whose authors only allow downloads by hand. Phoenix opens the page, waits for the file in Downloads,
//! puts it in the pack, and only then takes it out of Downloads. Every other file there is left alone.
use super::files::{facts, hex, in_range, sha512, text, Facts};
use super::*;
use std::time::SystemTime;

/// How long to wait for the next file.
const PATIENCE: u64 = 20 * 60;

/// A file the player was asked to download.
pub struct ByHand {
    pub pack: String,
    pub ver: Ver,
    pub hit: Hit,
    pub picked: bool,
}
/// Opens a page in the browser. A test only notes which one.
pub fn web(url: &str) -> Result<(), String> {
    match std::env::var_os("PHOENIX_DOWNLOADS") {
        Some(d) => {
            use std::io::Write;
            fs::OpenOptions::new().create(true).append(true).open(Path::new(&d).join("opened.txt")).and_then(|mut f| writeln!(f, "{url}")).map_err(|e| e.to_string())
        }
        None => crate::pc::open(url, "", ""),
    }
}
/// Puts in what this PC has already, from another pack or from Downloads, and gives back what is still missing.
/// The files that are found stay where they are.
pub fn here(shop: &Shop, p: &Pack, line: Vec<ByHand>) -> Vec<ByHand> {
    if line.is_empty() {
        return line;
    }
    let packs = lock(&shop.keep).packs.clone();
    let mut have: Vec<(u64, PathBuf)> = packs.iter().filter(|q| q.id != p.id).flat_map(|q| mods(q).into_iter().map(|m| (m.size, path_of(q, &m))).collect::<Vec<_>>()).collect();
    have.extend(look_in(&downloads()).into_iter().map(|(f, print)| (print.0, f)));
    line.into_iter().filter(|a| !copy_in(p, a, &have)).collect()
}
fn copy_in(p: &Pack, a: &ByHand, have: &[(u64, PathBuf)]) -> bool {
    let tmp = inner(p).join("here");
    let one = |f: &PathBuf| {
        let b = fs::read(f).ok()?;
        if !hex(&<sha1::Sha1 as sha1::Digest>::digest(&b)).eq_ignore_ascii_case(&a.ver.sha) {
            return None;
        }
        fs::create_dir_all(&tmp).ok()?;
        let copy = tmp.join("file.jar");
        fs::write(&copy, &b).ok()?;
        take(p, &copy, Some(a)).ok()
    };
    let done = have.iter().filter(|h| a.ver.size > 0 && h.0 == a.ver.size).any(|h| one(&h.1).is_some());
    let _ = fs::remove_dir_all(&tmp);
    done
}
/// Opens the page of the next file in the line, and waits for it.
pub fn next(app: &AppHandle, id: &str) {
    let shop = app.state::<Shop>();
    let url = lock(&shop.hands).iter().find(|h| h.pack == id).map(|h| h.ver.page.clone());
    if let Some(u) = url {
        if let Err(e) = craft_wait(app.clone(), app.state::<Shop>(), id.into(), u) {
            let _ = app.emit("craft-took", Done { ok: false, say: e, pack: id.into() });
        }
    }
    let _ = app.emit("craft", ());
}

pub fn downloads() -> PathBuf {
    std::env::var_os("PHOENIX_DOWNLOADS").map(PathBuf::from).or_else(|| crate::album::folder(&windows::Win32::UI::Shell::FOLDERID_Downloads)).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Downloads"))
}
type Print = (u64, Option<SystemTime>);
fn look_in(d: &Path) -> HashMap<PathBuf, Print> {
    fs::read_dir(d).into_iter().flatten().flatten().filter_map(|f| {
        let m = f.metadata().ok().filter(|m| m.is_file())?;
        let n = f.file_name().to_string_lossy().to_lowercase();
        (n.ends_with(".jar") || n.ends_with(".zip")).then(|| (f.path(), (m.len(), m.modified().ok())))
    }).collect()
}
#[derive(Debug, PartialEq)]
enum From {
    Good,
    Unknown,
    Other(String),
}
/// Windows notes where a download came from.
fn origin(mark: &str) -> From {
    let hosts: Vec<String> = mark.lines().filter_map(|l| l.strip_prefix("HostUrl=").or(l.strip_prefix("ReferrerUrl="))).filter_map(|u| Some(u.trim().split_once("://")?.1.split(['/', '?', ':']).next()?.to_lowercase())).collect();
    if hosts.is_empty() {
        return From::Unknown;
    }
    let good = ["curseforge.com", "forgecdn.net", "modrinth.com"];
    if hosts.iter().any(|h| good.iter().any(|g| h == g || h.ends_with(&format!(".{g}")))) { From::Good } else { From::Other(hosts[0].clone()) }
}
/// The folder a file belongs in, or why it doesn't fit.
fn fits(p: &Pack, f: Option<&Facts>, from: &From, jar: bool, bridge: bool) -> Result<&'static str, String> {
    if let From::Other(h) = from {
        return Err(format!("it came from {h}, not from CurseForge"));
    }
    let f = f.ok_or("it isn't a whole file")?;
    if !jar {
        return match f.kinds.first() {
            Some(&"resourcepack") => Ok("resourcepacks"),
            Some(&"shader") => Ok("shaderpacks"),
            _ => Err("it isn't a mod, a texture pack or a shader".into()),
        };
    }
    let mine: &[&str] = match (p.loader.as_str(), p.mc.as_str()) {
        ("NeoForge", "1.20.1") => &["neoforge", "forge"],
        ("NeoForge", _) => &["neoforge"],
        ("Forge", _) => &["forge"],
        ("Fabric", _) => &["fabric"],
        ("Quilt", _) => &["quilt", "fabric"],
        _ => return Err("this pack has no loader, so it can't use mods".into()),
    };
    let mods = ["neoforge", "forge", "fabric", "quilt"];
    // libraries without a name of their own are for any loader
    let known: Vec<&&str> = f.kinds.iter().filter(|k| mods.contains(k)).collect();
    if !known.is_empty() && !known.iter().any(|k| mine.contains(*k)) && !(bridge && f.kinds.contains(&"fabric")) {
        return Err(format!("it is for {}, and this pack uses {}", match *known[0] { "neoforge" => "NeoForge", "forge" => "Forge", "quilt" => "Quilt", _ => "Fabric" }, p.loader));
    }
    if known.is_empty() && *from != From::Good {
        return Err("it doesn't look like a mod".into());
    }
    if !in_range(&p.mc, &f.mc) {
        return Err(format!("it is for another version of Minecraft ({}), and this pack is {}", f.mc, p.mc));
    }
    Ok("mods")
}
/// Browsers put a number behind a name that is taken.
fn tidy(n: &str) -> String {
    let (stem, ext) = n.rsplit_once('.').unwrap_or((n, ""));
    let stem = match stem.rsplit_once(" (") {
        Some((a, b)) if b.strip_suffix(')').is_some_and(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_digit())) => a,
        _ => stem,
    };
    format!("{stem}.{ext}")
}
/// Uses one finished download. Ok means it is in the pack. It leaves Downloads only when Windows says it came from CurseForge or Modrinth.
/// `asked` is what the player was sent to download, when this is exactly that file.
fn take(p: &Pack, file: &Path, asked: Option<&ByHand>) -> Result<String, String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stays = |why: String| format!("{name} stays in Downloads: {why}.");
    let from = if asked.is_some() { From::Good } else { origin(&text(&PathBuf::from(format!("{}:Zone.Identifier", file.display())))) };
    let f = facts(file);
    let have = mods(p);
    let at = match asked {
        Some(a) => a.ver.at_folder(),
        None => fits(p, f.as_ref(), &from, name.to_lowercase().ends_with(".jar"), have.iter().any(|m| m.on && m.mid == "connector")).map_err(stays)?,
    };
    let f = f.unwrap_or_default();
    let sha = sha512(file).ok_or_else(|| stays("it can't be read".into()))?;
    let title = match asked { Some(a) => a.hit.title.clone(), None if f.title.is_empty() => tidy(&name), _ => f.title.clone() };
    let there = have.iter().find(|m| m.at == at && m.size == file.metadata().map(|m| m.len()).unwrap_or(0) && sha512(&path_of(p, m)).as_deref() == Some(&sha)).cloned();
    let m = match there {
        Some(m) => m,
        None => {
            let tmp = inner(p).join("hand");
            fs::create_dir_all(&tmp).map_err(|e| stays(e.to_string()))?;
            let copy = tmp.join("file");
            fs::copy(file, &copy).map_err(|e| stays(format!("it couldn't be copied, {e}")))?;
            let m = Mod { file: tidy(&name), at: at.into(), title: title.clone(), desc: f.desc.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect(), ver: f.ver, mid: f.id, wants: f.wants, on: true, picked: true, sha: sha.clone(), size: fs::metadata(&copy).map(|m| m.len()).unwrap_or(0), ..Default::default() };
            if !plain(&m.file) || sha512(&copy).as_deref() != Some(&sha) {
                return Err(stays("the copy wasn't the same".into()));
            }
            // an update keeps its CurseForge number
            let cf = have.iter().find(|h| !m.mid.is_empty() && h.mid == m.mid).map(|h| h.cf).unwrap_or(0);
            let m = match asked {
                Some(a) => Mod { file: a.ver.file.clone(), desc: a.hit.desc.clone(), icon: a.hit.icon.clone(), pid: a.ver.pid.clone(), vid: a.ver.vid.clone(), cf: curse::num(&a.ver.pid).unwrap_or(0), needs: a.ver.needs.iter().map(|n| n.0.clone()).collect(), beta: a.ver.kind != "release", picked: a.picked, seen: true, ..m },
                None => Mod { cf, ..m },
            };
            if !plain(&m.file) {
                return Err(stays("its name can't be used on Windows".into()));
            }
            put(p, vec![New { m: m.clone(), from: copy }], &format!("Before adding {title}")).map_err(|e| format!("{name} stays in Downloads. {e}"))?;
            let _ = fs::remove_dir_all(&tmp);
            m
        }
    };
    // only once the pack really has the very same file
    let now = mods(p).into_iter().find(|x| x.at == m.at && x.file == m.file).map(|x| path_of(p, &x));
    if now.and_then(|f| sha512(&f)).as_deref() != Some(&sha) {
        return Err(stays("the pack doesn't have it".into()));
    }
    // a file nobody can vouch for may be the player's own
    if from != From::Good {
        return Ok(format!("{title} is in {}. Its file stays in Downloads, because Windows doesn't say where it came from.", p.name));
    }
    match fs::remove_file(file) {
        Ok(()) => Ok(format!("{title} is in {}, and its file is gone from Downloads.", p.name)),
        Err(_) => Ok(format!("{title} is in {}. Its file in Downloads is in use, so it stayed there.", p.name)),
    }
}

/// Opens a page on CurseForge and waits for what the player downloads there.
#[tauri::command(async)]
pub fn craft_wait(app: AppHandle, shop: State<Shop>, id: String, url: String) -> Result<(), String> {
    let p = shop.pack(&id)?;
    if !url.is_empty() {
        if !curse::page(&url) {
            return Err("That isn't a page on CurseForge.".into());
        }
        web(&url)?;
    }
    // another pack means another line
    lock(&shop.hands).retain(|h| h.pack == id);
    // more pages may be opened while Phoenix waits for the same pack
    if std::mem::replace(&mut *lock(&shop.watch), id.clone()) == id {
        return Ok(());
    }
    let turn = shop.turn.fetch_add(1, SeqCst) + 1;
    let _ = app.emit("craft", ());
    let app = app.clone();
    let dir = downloads();
    let old = look_in(&dir);
    std::thread::spawn(move || {
        let shop = app.state::<Shop>();
        let mine = || shop.turn.load(SeqCst) == turn;
        let (mut done, mut last, mut quiet) = (old, HashMap::<PathBuf, Print>::new(), Instant::now());
        let mut all = false;
        while mine() && !all && quiet.elapsed().as_secs() < PATIENCE {
            std::thread::sleep(Duration::from_secs(1));
            let now = look_in(&dir);
            done.retain(|f, _| now.contains_key(f));
            for (f, print) in &now {
                // still growing, or held by the browser
                if done.get(f) == Some(print) || print.0 == 0 || last.get(f) != Some(print) || fs::OpenOptions::new().read(true).write(true).open(f).is_err() {
                    continue;
                }
                let mut more = false;
                let r = {
                    let _one = lock(&shop.busy);
                    if !mine() {
                        return;
                    }
                    let sum = fs::read(f).map(|b| hex(&<sha1::Sha1 as sha1::Digest>::digest(&b))).unwrap_or_default();
                    let mut line = lock(&shop.hands);
                    let i = line.iter().position(|h| h.pack == p.id && h.ver.sha.eq_ignore_ascii_case(&sum));
                    let r = shop.pack(&p.id).and_then(|p| take(&p, f, i.map(|i| &line[i])));
                    if let (Some(i), true) = (i, r.is_ok()) {
                        line.remove(i);
                        more = !line.is_empty();
                        // everything Phoenix asked for is here
                        all = !more;
                    }
                    r
                };
                done.insert(f.clone(), *print);
                quiet = Instant::now();
                let _ = app.emit("craft-took", Done { ok: r.is_ok(), say: r.unwrap_or_else(|e| e), pack: p.id.clone() });
                let _ = app.emit("craft-mods", p.id.clone());
                if more {
                    next(&app, &p.id);
                }
            }
            last = now;
        }
        if mine() {
            lock(&shop.watch).clear();
            lock(&shop.hands).clear();
            let _ = app.emit("craft", ());
        }
    });
    Ok(())
}
#[tauri::command]
pub fn craft_wait_stop(app: AppHandle, shop: State<Shop>) {
    shop.turn.fetch_add(1, SeqCst);
    lock(&shop.watch).clear();
    lock(&shop.hands).clear();
    let _ = app.emit("craft", ());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn jar(to: &Path, file: &str, t: &str) {
        let _ = fs::create_dir_all(to.parent().unwrap());
        let mut z = zip::ZipWriter::new(fs::File::create(to).unwrap());
        z.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    #[test]
    fn a_download_is_deleted_only_after_it_was_used() {
        let d = std::env::temp_dir().join(format!("phoenix-hand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = Pack { name: "Test".into(), dir: d.join("pack").to_string_lossy().into_owned(), mc: "1.21.1".into(), loader: "NeoForge".into(), ..Default::default() };
        fs::create_dir_all(d.join("pack\\mods")).unwrap();
        let toml = |id: &str, mc: &str| format!("[[mods]]\nmodId=\"{id}\"\ndisplayName=\"{id}\"\n[[dependencies.{id}]]\nmodId=\"minecraft\"\nversionRange=\"{mc}\"\n");
        let neo = "META-INF/neoforge.mods.toml";
        let f = |n: &str| d.join("dl").join(n);
        jar(&f("good (1).jar"), neo, &toml("good", "[1.21,1.22)"));
        jar(&f("old.jar"), neo, &toml("old", "[1.20.1]"));
        jar(&f("fabric.jar"), "fabric.mod.json", "{\"id\":\"x\"}");
        jar(&f("holiday.zip"), "beach.jpg", "x");
        jar(&f("elsewhere.jar"), neo, &toml("else", ""));
        fs::write(f("half.jar"), "PK").unwrap();
        fs::write(format!("{}:Zone.Identifier", f("elsewhere.jar").display()), "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.com/a.jar\r\n").unwrap();
        fs::write(format!("{}:Zone.Identifier", f("good (1).jar").display()), "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://mediafilez.forgecdn.net/files/1/good.jar\r\n").unwrap();
        for bad in ["old.jar", "fabric.jar", "holiday.zip", "elsewhere.jar", "half.jar"] {
            assert!(take(&p, &f(bad), None).is_err() && f(bad).exists(), "{bad}");
        }
        take(&p, &f("good (1).jar"), None).unwrap();
        assert!(!f("good (1).jar").exists() && d.join("pack\\mods\\good.jar").exists());
        assert_eq!(fs::read_dir(d.join("pack\\mods")).unwrap().count(), 1);
        // the same file once more is used up too, without a second copy
        jar(&f("good.jar"), neo, &toml("good", "[1.21,1.22)"));
        // a copy would keep the note, this doesn't
        fs::write(f("good.jar"), fs::read(d.join("pack\\mods\\good.jar")).unwrap()).unwrap();
        // without a note from Windows it could be the player's own, so it stays
        take(&p, &f("good.jar"), None).unwrap();
        assert!(f("good.jar").exists());
        fs::write(format!("{}:Zone.Identifier", f("good.jar").display()), "HostUrl=https://edge.forgecdn.net/good.jar").unwrap();
        take(&p, &f("good.jar"), None).unwrap();
        assert!(!f("good.jar").exists() && d.join("pack\\mods\\good.jar").exists());
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn a_file_from_another_pack_is_copied_not_moved() {
        let d = std::env::temp_dir().join(format!("phoenix-here-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let p = Pack { name: "Test".into(), dir: d.join("pack").to_string_lossy().into_owned(), mc: "1.21.1".into(), loader: "NeoForge".into(), ..Default::default() };
        fs::create_dir_all(d.join("pack\\mods")).unwrap();
        let (good, bad) = (d.join("a.jar"), d.join("b.jar"));
        jar(&good, "META-INF/neoforge.mods.toml", "[[mods]]\nmodId=\"good\"\n");
        let b = fs::read(&good).unwrap();
        fs::write(&bad, vec![0; b.len()]).unwrap();
        let ver = Ver { pid: "cf:5".into(), vid: "cf:7".into(), file: "good.jar".into(), sha: hex(&<sha1::Sha1 as sha1::Digest>::digest(&b)), size: b.len() as u64, kind: "release".into(), ..Default::default() };
        let a = ByHand { pack: String::new(), ver, hit: Hit { title: "Good".into(), ..Default::default() }, picked: true };
        let size = b.len() as u64;
        assert!(!copy_in(&p, &a, &[(size, bad.clone()), (size + 1, good.clone())]));
        assert!(copy_in(&p, &a, &[(size, bad.clone()), (size, good.clone())]));
        assert!(good.exists() && bad.exists() && fs::read(d.join("pack\\mods\\good.jar")).unwrap() == b && !d.join("pack\\.phoenix\\here").exists());
        assert_eq!(mods(&p)[0].vid, "cf:7");
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn knows_where_files_come_from() {
        assert_eq!(origin("[ZoneTransfer]\nHostUrl=https://edge.forgecdn.net/x"), From::Good);
        assert_eq!(origin("ReferrerUrl=https://www.curseforge.com/\nHostUrl=https://some.cdn/x"), From::Good);
        assert_eq!(origin("HostUrl=https://curseforge.com.evil.example/x"), From::Other("curseforge.com.evil.example".into()));
        assert_eq!((origin(""), origin("HostUrl=about:internet")), (From::Unknown, From::Unknown));
        assert_eq!((tidy("a (12).jar"), tidy("a (beta).jar")), ("a.jar".into(), "a (beta).jar".into()));
    }
}

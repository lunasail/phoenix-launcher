//! Minecraft: Phoenix's own packs, their mods, and what may be done with them.
pub mod curse;
mod far;
mod files;
mod game;
pub mod hand;
mod md;
mod points;
mod prism;
mod rinth;
mod run;
pub mod sign;
mod start;

pub use run::{during, find as find_running, home_game, keep_time, left, turn, MINE};

use files::{folder_name, free, plain, prints, text, write};
use rinth::Ver;
use serde::{Deserialize, Serialize};
use shared::craft::*;
use shared::Leave;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const KINDS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
const LOADERS: [&str; 4] = ["NeoForge", "Fabric", "Forge", "Quilt"];

/// Everything kept on disk about packs, beside the library.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Keep {
    home: String,
    packs: Vec<Pack>,
    /// A pack that is being played: since when, and the seconds so far
    open: Option<(String, i64, u64)>,
    /// The same for every pack that ran since the game was started
    ran: Vec<(String, i64, u64)>,
    /// Seconds from Prism of packs that are gone from both
    past: u64,
    /// Play goes through the Minecraft Launcher even when Phoenix could start the game itself
    by_launcher: bool,
}
pub struct Shop {
    dir: PathBuf,
    keep: Mutex<Keep>,
    job: Mutex<Option<Job>>,
    stop: AtomicBool,
    busy: Mutex<()>,
    /// The pack that waits for a file, and a number that changes with every wait
    watch: Mutex<String>,
    turn: AtomicU64,
    /// Files that have to be downloaded by hand, one after the other
    hands: Mutex<Vec<hand::ByHand>>,
    sign: sign::Sign,
    sizes: Mutex<HashMap<String, u64>>,
    weighed: AtomicBool,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl Shop {
    pub fn open(dir: &Path) -> Shop {
        let f = dir.join("packs.json");
        let keep = match fs::read(&f) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
                // never overwrite a file that couldn't be read
                let _ = fs::rename(&f, dir.join(format!("packs-unreadable-{}.json", crate::unix())));
                Keep::default()
            }),
            Err(_) => Keep::default(),
        };
        Shop { dir: dir.to_path_buf(), keep: Mutex::new(keep), job: Default::default(), stop: AtomicBool::new(false), busy: Default::default(), watch: Default::default(), turn: AtomicU64::new(0), hands: Default::default(), sign: sign::Sign::open(dir), sizes: Default::default(), weighed: AtomicBool::new(false) }
    }
    fn save(&self) -> Result<(), String> {
        let k = lock(&self.keep);
        write(&self.dir.join("packs.json"), &serde_json::to_vec(&*k).map_err(|e| e.to_string())?)
    }
    fn home(&self) -> PathBuf {
        let h = lock(&self.keep).home.clone();
        if !h.is_empty() {
            return h.into();
        }
        std::env::var_os("PHOENIX_PACKS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Phoenix Packs"))
    }
    fn pack(&self, id: &str) -> Result<Pack, String> {
        let p = lock(&self.keep).packs.iter().find(|p| p.id == id).cloned().ok_or("That pack isn't in Phoenix any more.")?;
        if !Path::new(&p.dir).is_dir() {
            return Err(format!("The folder of {} is gone: {}", p.name, p.dir));
        }
        Ok(p)
    }
}

/// Tells the window how far a job is, and whether the player stopped it.
pub struct Step {
    app: Option<AppHandle>,
    last: Mutex<Option<Instant>>,
}
impl Step {
    #[cfg(test)]
    pub fn quiet() -> Step {
        Step { app: None, last: Default::default() }
    }
    pub fn say(&self, step: &str, part: f32) {
        let Some(app) = &self.app else { return };
        let mut last = lock(&self.last);
        let shop = app.state::<Shop>();
        let mut job = lock(&shop.job);
        let Some(j) = job.as_mut() else { return };
        let same = j.step == step;
        (j.step, j.part) = (step.into(), part.clamp(0.0, 1.0));
        if same && last.is_some_and(|l| l.elapsed() < Duration::from_millis(120)) {
            return;
        }
        *last = Some(Instant::now());
        let _ = app.emit("craft-job", job.clone());
    }
    /// Something to know the whole time.
    pub fn note(&self, t: String) {
        let Some(app) = &self.app else { return };
        let shop = app.state::<Shop>();
        let mut job = lock(&shop.job);
        if let Some(j) = job.as_mut() {
            j.note = t;
            let _ = app.emit("craft-job", job.clone());
        }
    }
    pub fn stopped(&self) -> bool {
        self.app.as_ref().is_some_and(|a| a.state::<Shop>().stop.load(SeqCst))
    }
}
/// One big thing at a time, so two of them never work in the same folder.
fn job<T>(app: &AppHandle, pack: &str, what: &str, f: impl FnOnce(&Step) -> Result<T, String>) -> Result<T, String> {
    let shop = app.state::<Shop>();
    let _one = match shop.busy.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(_) => return Err("Phoenix is still busy with a pack. Try again when that is done.".into()),
    };
    shop.stop.store(false, SeqCst);
    *lock(&shop.job) = Some(Job { pack: pack.into(), what: what.into(), ..Default::default() });
    let _ = app.emit("craft-job", lock(&shop.job).clone());
    let r = f(&Step { app: Some(app.clone()), last: Default::default() });
    *lock(&shop.job) = None;
    let _ = app.emit("craft-job", None::<Job>);
    if !pack.is_empty() {
        let _ = app.emit("craft-mods", pack);
    }
    let _ = app.emit("craft", ());
    r
}

/// Phoenix's own folder inside a pack.
fn inner(p: &Pack) -> PathBuf {
    Path::new(&p.dir).join(".phoenix")
}
/// The file's name without the ending that switches it off.
fn bare(n: &str) -> &str {
    n.strip_suffix(".disabled").unwrap_or(n)
}
fn is_mod(n: &str) -> bool {
    let n = bare(n).to_ascii_lowercase();
    n.ends_with(".jar") || n.ends_with(".zip")
}
fn path_of(p: &Pack, m: &Mod) -> PathBuf {
    Path::new(&p.dir).join(&m.at).join(if m.on { m.file.clone() } else { format!("{}.disabled", m.file) })
}
/// Runs `f` over everything on a few threads.
fn each<T: Send>(l: &mut [T], n: usize, f: impl Fn(&mut T) + Sync) {
    let size = l.len().div_ceil(n).max(1);
    std::thread::scope(|t| l.chunks_mut(size).for_each(|c| drop(t.spawn(|| c.iter_mut().for_each(&f)))));
}
fn read_records(p: &Pack) -> Vec<Mod> {
    serde_json::from_str(&text(&inner(p).join("mods.json"))).unwrap_or_default()
}
fn save_records(p: &Pack, l: &[Mod]) -> Result<(), String> {
    write(&inner(p).join("mods.json"), &serde_json::to_vec(l).map_err(|e| e.to_string())?)
}
/// What is really in the pack's folders, with what Phoenix knows about it.
fn mods(p: &Pack) -> Vec<Mod> {
    let was = read_records(p);
    let mut l: Vec<(Mod, bool)> = vec![];
    for at in KINDS {
        for f in fs::read_dir(Path::new(&p.dir).join(at)).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            let Some(m) = f.metadata().ok().filter(|m| m.is_file() && is_mod(&n)) else { continue };
            let known = was.iter().find(|w| w.at == at && w.file == bare(&n) && (w.size == m.len() || w.size == 0));
            let new = known.is_none_or(|w| w.size == 0);
            l.push((Mod { file: bare(&n).into(), at: at.into(), on: n == bare(&n), size: m.len(), ..known.cloned().unwrap_or_default() }, new));
        }
    }
    each(&mut l, 6, |(m, new)| {
        if !*new {
            return;
        }
        let f = files::facts(&path_of(p, m)).unwrap_or_default();
        m.mid = f.id;
        m.wants = f.wants;
        if m.title.is_empty() {
            m.title = f.title;
        }
        if m.desc.is_empty() {
            m.desc = f.desc.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
        }
        if m.ver.is_empty() {
            m.ver = f.ver;
        }
        if m.title.is_empty() {
            m.title = m.file.trim_end_matches(".jar").trim_end_matches(".zip").into();
        }
    });
    let mut l: Vec<Mod> = l.into_iter().map(|x| x.0).collect();
    l.sort_by_key(|m| (m.at.clone(), m.title.to_lowercase(), m.file.clone()));
    if l != was {
        let _ = save_records(p, &l);
    }
    l
}
/// The same questions for both sites. What starts with "cf:" goes to CurseForge.
fn fitting(p: &Pack, pid: &str) -> Result<Vec<Ver>, String> {
    if curse::is(pid) { curse::fitting(p, pid) } else { rinth::fitting(p, pid) }
}
fn projects(ids: &[String]) -> Result<Vec<Hit>, String> {
    let (a, b): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|i| curse::is(i));
    let mut l = if b.is_empty() { vec![] } else { rinth::projects(&b)? };
    if !a.is_empty() {
        l.extend(curse::projects(&a)?);
    }
    Ok(l)
}
fn by_ids(ids: &[String]) -> Result<Vec<Ver>, String> {
    let (a, b): (Vec<String>, Vec<String>) = ids.iter().cloned().partition(|i| curse::is(i));
    let mut l = if b.is_empty() { vec![] } else { rinth::by_ids(&b)? };
    if !a.is_empty() {
        l.extend(curse::by_ids(&a)?);
    }
    Ok(l)
}
/// Gives every file its CurseForge number, and fills in the ones Modrinth doesn't have.
fn look_curse(p: &Pack, l: &mut [Mod]) -> Result<(), String> {
    let got: HashMap<u32, Ver> = curse::by_prints(&l.iter().map(|m| m.print).filter(|n| *n > 0).collect::<Vec<_>>())?.into_iter().collect();
    let only = |m: &Mod| m.pid.is_empty() || curse::is(&m.pid);
    let ids: Vec<String> = l.iter().filter(|m| only(m)).filter_map(|m| Some(got.get(&m.print)?.pid.clone())).collect::<HashSet<_>>().into_iter().collect();
    let about: HashMap<String, Hit> = curse::projects(&ids)?.into_iter().map(|h| (h.pid.clone(), h)).collect();
    let ask: Vec<(u32, bool)> = l.iter().filter(|m| m.at == "mods" && only(m)).filter_map(|m| got.get(&m.print)).filter_map(|v| Some((curse::num(&v.pid)?, v.kind != "release"))).collect();
    let newest = if p.loader.is_empty() || ask.is_empty() { HashMap::new() } else { curse::newest(p, &ask)? };
    for m in l {
        let Some(v) = got.get(&m.print) else {
            if curse::is(&m.pid) {
                (m.pid, m.vid, m.new) = Default::default();
            }
            continue;
        };
        m.cf = curse::num(&v.pid).unwrap_or(0);
        if !only(m) {
            continue;
        }
        (m.pid, m.vid, m.beta) = (v.pid.clone(), v.vid.clone(), v.kind != "release");
        m.needs = v.needs.iter().map(|n| n.0.clone()).collect();
        if m.ver.is_empty() {
            m.ver = v.name.clone();
        }
        if let Some(h) = about.get(&m.pid) {
            (m.title, m.desc, m.icon) = (h.title.clone(), h.desc.clone(), h.icon.clone());
        }
        // its numbers only ever go up
        m.new = newest.get(&m.cf).filter(|n| m.at == "mods" && Some(n.0) > curse::num(&v.vid)).map(|n| (format!("cf:{}", n.0), n.1.trim_end_matches(".jar").to_string()));
    }
    Ok(())
}
/// Asks Modrinth which of the files it knows, what they are called, and whether there is something newer.
fn look(p: &Pack) -> Result<Vec<Mod>, String> {
    let mut l = mods(p);
    each(&mut l, 4, |m| {
        if m.sha.is_empty() || m.print == 0 {
            (m.sha, m.print) = prints(&path_of(p, m)).unwrap_or_default();
        }
    });
    let shas: Vec<String> = l.iter().map(|m| m.sha.clone()).filter(|s| !s.is_empty()).collect();
    let now: HashMap<String, Ver> = rinth::by_files(&shas)?.into_iter().collect();
    let mut ids: Vec<String> = now.values().map(|v| v.pid.clone()).collect();
    ids.sort();
    ids.dedup();
    let about: HashMap<String, Hit> = rinth::projects(&ids)?.into_iter().map(|h| (h.pid.clone(), h)).collect();
    let newer: HashMap<String, Ver> = if p.loader.is_empty() { HashMap::new() } else { rinth::newer(p, &l.iter().filter(|m| m.at == "mods" && now.contains_key(&m.sha)).map(|m| m.sha.clone()).collect::<Vec<_>>())?.into_iter().collect() };
    let fresh: Mutex<HashMap<String, Ver>> = Default::default();
    // the newest is only an experiment, so a finished one that is newer than ours has to be looked for
    let mut odd: Vec<(&String, &Ver)> = newer.iter().filter(|(h, v)| now.get(*h).is_some_and(|n| n.kind == "release" && v.kind != "release" && v.at > n.at)).collect();
    odd.truncate(40);
    each(&mut odd, 4, |(h, v)| {
        if let Some(b) = rinth::fitting(p, &v.pid).ok().and_then(|l| l.into_iter().find(|v| v.kind == "release")) {
            lock(&fresh).insert(h.to_string(), b);
        }
    });
    let fresh = fresh.into_inner().unwrap_or_default();
    for m in &mut l {
        m.seen = true;
        let Some(v) = now.get(&m.sha) else {
            // what CurseForge said last time stays until it says something else
            if !curse::is(&m.pid) {
                (m.pid, m.vid, m.new) = Default::default();
            }
            continue;
        };
        m.new = None;
        (m.pid, m.vid, m.ver, m.beta) = (v.pid.clone(), v.vid.clone(), v.name.clone(), v.kind != "release");
        m.needs = v.needs.iter().map(|n| n.0.clone()).filter(|n| !n.is_empty()).collect();
        if let Some(h) = about.get(&m.pid) {
            (m.title, m.desc, m.icon) = (h.title.clone(), h.desc.clone(), h.icon.clone());
        }
        let best = newer.get(&m.sha).filter(|n| n.kind == "release" || m.beta).or(fresh.get(&m.sha));
        m.new = best.filter(|n| n.at > v.at && n.vid != v.vid).map(|n| (n.vid.clone(), n.name.clone()));
    }
    // CurseForge is a bonus: without it the rest still counts
    if curse::ready() {
        let _ = look_curse(p, &mut l);
    }
    // something may have changed while they were asked
    let still = mods(p);
    l.retain(|m| still.iter().any(|s| s.at == m.at && s.file == m.file && s.size == m.size));
    for s in still {
        match l.iter_mut().find(|m| m.at == s.at && m.file == s.file) {
            Some(m) => (m.on, m.picked) = (s.on, s.picked),
            None => l.push(s),
        }
    }
    l.sort_by_key(|m| (m.at.clone(), m.title.to_lowercase(), m.file.clone()));
    save_records(p, &l)?;
    Ok(l)
}

/// Everything an install brings: the version, how it looks in the list, and the mod that needs it.
struct Want {
    ver: Ver,
    hit: Hit,
    why: String,
}
fn resolve(p: &Pack, first: Vec<(String, Option<Ver>)>) -> Result<(Vec<Want>, Vec<String>), String> {
    let have = mods(p);
    let mut warn = vec![];
    let mut seen: HashSet<String> = first.iter().map(|x| x.0.clone()).collect();
    let mut out: Vec<(Ver, String)> = vec![];
    let mut next: Vec<(String, Option<Ver>, String)> = first.into_iter().map(|(p, v)| (p, v, String::new())).collect();
    while !next.is_empty() && seen.len() < 300 {
        let mut got: Vec<(String, String, Result<Option<Ver>, String>)> = next.into_iter().map(|(pid, v, why)| (pid, why, Ok(v))).collect();
        each(&mut got, 6, |(pid, _, r)| {
            if matches!(r, Ok(None)) {
                *r = fitting(p, pid).map(|l| rinth::best(&l).cloned());
            }
        });
        next = vec![];
        for (pid, why, r) in got {
            let Some(v) = r? else {
                let name = projects(&[pid]).ok().and_then(|l| l.into_iter().next()).map(|h| h.title).unwrap_or("A mod".into());
                if why.is_empty() {
                    return Err(format!("{name} has no version for {}.", p.kind()));
                }
                warn.push(format!("{name} is needed too, but has no version for {}.", p.kind()));
                continue;
            };
            let loose: Vec<String> = v.needs.iter().filter(|n| n.0.is_empty()).map(|n| n.1.clone()).collect();
            let loose = if loose.is_empty() { vec![] } else { rinth::by_ids(&loose)? };
            for n in v.needs.iter().map(|n| n.0.clone()).chain(loose.into_iter().map(|v| v.pid)).filter(|n| !n.is_empty()) {
                if !have.iter().any(|m| m.is(&n) && m.on) && seen.insert(n.clone()) {
                    next.push((n, None, v.pid.clone()));
                }
            }
            for c in &v.clash {
                if let Some(m) = have.iter().find(|m| m.is(c) && m.on) {
                    warn.push(format!("Its author says it doesn't work together with {}, which is in this pack.", m.title));
                }
            }
            out.push((v, why));
        }
    }
    let hits: HashMap<String, Hit> = projects(&out.iter().map(|x| x.0.pid.clone()).collect::<Vec<_>>())?.into_iter().map(|h| (h.pid.clone(), h)).collect();
    let title = |id: &str| hits.get(id).map(|h| h.title.clone()).unwrap_or_default();
    // the same helper can come along from both sites
    let mut names: Vec<String> = vec![];
    out.retain(|(v, why)| {
        let t = title(&v.pid);
        let twice = !why.is_empty() && names.iter().any(|n| same_name(n, &t));
        names.push(t);
        !twice
    });
    let l = out.into_iter().map(|(ver, why)| Want { hit: hits.get(&ver.pid).cloned().unwrap_or_else(|| Hit { pid: ver.pid.clone(), title: ver.file.clone(), ..Default::default() }), why: title(&why), ver }).collect();
    Ok((l, warn))
}
fn not_running(p: &Pack) -> Result<(), String> {
    if run::is_running(p) { Err(format!("{} is running. Close the game first.", p.name)) } else { Ok(()) }
}
/// A file that is ready to go into a pack.
struct New {
    m: Mod,
    from: PathBuf,
}
/// Puts new files in a pack in place of the ones they replace. The save point comes first.
fn put(p: &Pack, new: Vec<New>, why: &str) -> Result<usize, String> {
    not_running(p)?;
    let mut l = mods(p);
    let same = |a: &Mod, b: &Mod| a.at == b.at && (a.file == b.file || a.is(&b.pid) || b.is(&a.pid) || (!b.mid.is_empty() && a.mid == b.mid && a.at == "mods"));
    // what only came along isn't put over something the pack already has under another number
    let new: Vec<New> = new.into_iter().filter(|n| n.m.picked || !l.iter().any(|m| m.on && same(m, &n.m) && m.pid != n.m.pid)).collect();
    if new.is_empty() {
        return Ok(0);
    }
    points::make(p, why)?;
    let n = new.len();
    for mut x in new {
        let to = Path::new(&p.dir).join(&x.m.at);
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        let old: Vec<Mod> = l.iter().filter(|m| same(m, &x.m)).cloned().collect();
        // one that was switched off stays off, and one the player picked stays theirs
        x.m.on = !x.m.picked || old.is_empty() || old.iter().any(|m| m.on);
        x.m.picked |= old.iter().any(|m| m.picked);
        for o in &old {
            fs::remove_file(path_of(p, o)).map_err(|e| format!("{} is in use, so it couldn't be replaced. Close the game and try again. {e}", o.title))?;
        }
        l.retain(|m| !old.contains(m));
        let dest = path_of(p, &x.m);
        fs::rename(&x.from, &dest).or_else(|_| fs::copy(&x.from, &dest).map(drop)).map_err(|e| format!("{} couldn't be saved: {e}", x.m.file))?;
        l.push(x.m);
        save_records(p, &l)?;
    }
    Ok(n)
}
/// Puts in what can be fetched, and lines up what has to be downloaded by hand. Says how it went.
fn bring(shop: &Shop, p: &Pack, want: Vec<(Ver, Hit, bool)>, why: &str, step: &Step) -> Result<(usize, usize), String> {
    let (hand, l): (Vec<_>, Vec<_>) = want.into_iter().partition(|w| w.0.url.is_empty());
    let n = if l.is_empty() { 0 } else { install(p, l, why, step)? };
    let all = hand.len();
    let hand = hand::here(shop, p, hand.into_iter().map(|(ver, hit, picked)| hand::ByHand { pack: p.id.clone(), ver, hit, picked }).collect());
    let m = hand.len();
    if m > 0 {
        *lock(&shop.hands) = hand;
    }
    Ok((n + all - m, m))
}
/// Fetches files, checks them, and puts them in.
fn install(p: &Pack, want: Vec<(Ver, Hit, bool)>, why: &str, step: &Step) -> Result<usize, String> {
    not_running(p)?;
    let total: u64 = want.iter().map(|w| w.0.size).sum();
    if total * 2 + 200_000_000 > free(Path::new(&p.dir)) {
        return Err("There isn't enough room on this drive.".into());
    }
    let tmp = inner(p).join("new");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let (next, got, err) = (AtomicUsize::new(0), AtomicU64::new(0), Mutex::new(None::<String>));
    std::thread::scope(|t| {
        for _ in 0..4 {
            t.spawn(|| loop {
                let Some((v, _, _)) = want.get(next.fetch_add(1, SeqCst)) else { return };
                if lock(&err).is_some() {
                    return;
                }
                let r = rinth::fetch_ver(v, &tmp, &|n| {
                    let g = got.fetch_add(n, SeqCst) + n;
                    step.say("Getting the files", g as f32 / total.max(1) as f32 * 0.95);
                    !step.stopped()
                });
                if let Err(e) = r {
                    lock(&err).get_or_insert(e);
                }
            });
        }
    });
    let r = match err.into_inner().unwrap_or_default() {
        Some(e) => Err(e),
        None => {
            step.say("Putting them in the pack", 0.97);
            let new = want.into_iter().map(|(v, h, picked)| {
                let from = tmp.join(&v.file);
                let f = files::facts(&from).unwrap_or_default();
                // CurseForge gives another checksum than the one mods are known by here
                let (sha, print) = if curse::is(&v.pid) { prints(&from).unwrap_or_default() } else { (v.sha.clone(), 0) };
                let needs = v.needs.iter().map(|n| n.0.clone()).filter(|n| !n.is_empty()).collect();
                New { m: Mod { at: v.at_folder().into(), title: h.title, desc: h.desc, icon: h.icon, on: true, size: fs::metadata(&from).map(|m| m.len()).unwrap_or(v.size), cf: curse::num(&v.pid).unwrap_or(0), print, pid: v.pid, vid: v.vid, ver: v.name, needs, picked, beta: v.kind != "release", seen: true, sha, mid: f.id, wants: f.wants, file: v.file, ..Default::default() }, from }
            });
            put(p, new.collect(), why)
        }
    };
    let _ = fs::remove_dir_all(&tmp);
    r
}

/// A folder name nobody uses yet.
fn room(home: &Path, name: &str) -> PathBuf {
    let n = folder_name(name);
    (1..).map(|i| home.join(if i == 1 { n.clone() } else { format!("{n} {i}") })).find(|p| !p.exists() && !p.with_extension("part").exists()).unwrap()
}
fn fresh_id(shop: &Shop) -> String {
    let mut n = crate::unix();
    while lock(&shop.keep).packs.iter().any(|p| p.id == format!("p{n}")) {
        n += 1;
    }
    format!("p{n}")
}
/// Half of what a big pack likes, or a quarter of this PC.
fn memory(st: &crate::Store, ready: bool) -> u32 {
    let own = st.data.lock().unwrap().settings.mc_mem;
    if own > 0 {
        return own.clamp(2, 32);
    }
    let ram = st.pc.ram_gb;
    (ram / if ready { 3 } else { 4 }).clamp(2, 8)
}
/// Builds a pack in a folder beside its place, so half a pack never shows up.
fn build(shop: &Shop, mut p: Pack, step: &Step, fill: impl FnOnce(&Path) -> Result<Vec<Mod>, String>) -> Result<Pack, String> {
    let home = shop.home();
    fs::create_dir_all(&home).map_err(|e| format!("Phoenix couldn't make the folder {}: {e}", home.display()))?;
    let to = room(&home, &p.name);
    let part = home.join(format!("{}.phoenix-part", to.file_name().unwrap().to_string_lossy()));
    let _ = fs::remove_dir_all(&part);
    let r = fs::create_dir_all(part.join(".phoenix")).map_err(|e| e.to_string()).and_then(|_| fs::create_dir_all(part.join("mods")).map_err(|e| e.to_string())).and_then(|_| fill(&part)).and_then(|l| {
        if step.stopped() {
            return Err("Stopped.".into());
        }
        write(&part.join(".phoenix\\mods.json"), &serde_json::to_vec(&l).map_err(|e| e.to_string())?)?;
        p.id = fresh_id(shop);
        p.made = crate::unix();
        p.dir = to.to_string_lossy().into_owned();
        p.pic = picture_in(&part).is_some();
        p.mods = prism::jars(&part.join("mods"));
        write(&part.join(".phoenix\\pack.json"), &serde_json::to_vec(&p).map_err(|e| e.to_string())?)?;
        fs::rename(&part, &to).map_err(|e| format!("The pack couldn't be put in its place: {e}"))
    });
    if let Err(e) = r {
        let _ = fs::remove_dir_all(&part);
        return Err(e);
    }
    lock(&shop.keep).packs.push(p.clone());
    shop.save()?;
    Ok(p)
}
fn picture_in(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir.join(".phoenix")).ok()?.flatten().map(|f| f.path()).find(|p| p.file_stem().is_some_and(|s| s == "icon"))
}
/// The picture of a pack, for the window.
pub fn picture(app: &AppHandle, id: &str) -> Option<PathBuf> {
    let shop = app.state::<Shop>();
    if let Ok(p) = shop.pack(id) {
        return picture_in(Path::new(&p.dir));
    }
    prism::all().into_iter().find(|p| p.id == id).and_then(|p| prism::picture(Path::new(&p.from)))
}

fn copy_one(shop: &Shop, src: &Pack, step: &Step, from: u64, all: u64) -> Result<Pack, String> {
    let dir = Path::new(&src.from);
    let game = prism::game(dir).ok_or(format!("{} has no game folder in Prism.", src.name))?;
    let p = Pack { mem: if src.mem == 0 { 4 } else { src.mem }, ..src.clone() };
    let top = game.clone();
    let skip = move |f: &Path| {
        let n = f.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        n == ".index" || (f.parent() == Some(&top) && ["logs", "crash-reports", "accounts.json", "launcher_accounts.json", ".phoenix"].contains(&n.as_str()))
    };
    build(shop, p, step, |part| {
        let mut n = from;
        files::copy(&game, part, &skip, &mut |b| {
            n += b;
            step.say(&format!("Copying {}", src.name), n as f32 / all.max(1) as f32);
            !step.stopped()
        })?;
        if let Some(i) = prism::picture(dir) {
            let _ = fs::copy(&i, part.join(".phoenix").join(format!("icon.{}", i.extension().unwrap_or_default().to_string_lossy())));
        }
        Ok(prism::records(&game))
    })
}

// ---- what the window asks for

#[tauri::command(async)]
pub fn craft_state(app: AppHandle, shop: State<Shop>, st: State<crate::Store>) -> Craft {
    let mut packs = lock(&shop.keep).packs.clone();
    for p in &mut packs {
        p.mods = prism::jars(&Path::new(&p.dir).join("mods"));
    }
    packs.sort_by_key(|p| std::cmp::Reverse((p.last, p.made)));
    let mut l = prism::found(&packs);
    {
        let s = lock(&shop.sizes);
        l.iter_mut().for_each(|f| f.size = s.get(&f.pack.from).copied().unwrap_or(0));
    }
    if !l.is_empty() && !shop.weighed.swap(true, SeqCst) {
        let dirs: Vec<String> = l.iter().map(|f| f.pack.from.clone()).collect();
        std::thread::spawn(move || {
            crate::pc::background(true);
            for d in dirs {
                let n = crate::scan::weigh(Path::new(&d));
                lock(&app.state::<Shop>().sizes).insert(d, n);
            }
            let _ = app.emit("craft", ());
        });
    }
    let home = shop.home();
    let job = lock(&shop.job).clone();
    let watch = lock(&shop.watch).clone();
    let hand = lock(&shop.hands).iter().filter(|h| h.pack == watch).map(|h| (h.hit.title.clone(), h.ver.page.clone())).collect();
    let by_launcher = lock(&shop.keep).by_launcher;
    let (direct, me, code) = shop.sign.state();
    Craft { hand, curse: curse::ready(), direct, me, code, by_launcher, free: free(&home), home: home.to_string_lossy().into_owned(), packs, prism: l, launcher: start::launcher().into(), job, watch, downloads: hand::downloads().to_string_lossy().into_owned(), ram: st.pc.ram_gb }
}
#[tauri::command]
pub fn craft_stop(shop: State<Shop>) {
    shop.stop.store(true, SeqCst);
}
/// Where new packs go. The ones that exist stay where they are.
#[tauri::command(async)]
pub fn craft_home(app: AppHandle, shop: State<Shop>) -> Result<(), String> {
    let Some(d) = rfd::FileDialog::new().set_title("Pick a folder for your packs").pick_folder() else { return Ok(()) };
    if d.starts_with(prism::root()) || d.starts_with(start::dot()) || d.starts_with(&shop.dir) || d.parent().is_none() {
        return Err("Pick a folder of its own, not one that belongs to a launcher or a whole drive.".into());
    }
    lock(&shop.keep).home = d.to_string_lossy().into_owned();
    shop.save()?;
    let _ = app.emit("craft", ());
    Ok(())
}
#[tauri::command(async)]
pub fn craft_copy(app: AppHandle, ids: Vec<String>) -> Result<String, String> {
    let r = job(&app, "", "Copying from Prism", |step| {
        let shop = app.state::<Shop>();
        let l: Vec<Pack> = prism::found(&lock(&shop.keep).packs).into_iter().map(|f| f.pack).filter(|p| ids.contains(&p.id)).collect();
        if l.is_empty() {
            return Err("Those packs are here already.".into());
        }
        step.say("Looking at the size", 0.0);
        let sizes: Vec<u64> = l.iter().map(|p| crate::scan::weigh(Path::new(&p.from))).collect();
        let all: u64 = sizes.iter().sum();
        if all + 2_000_000_000 > free(&shop.home()) {
            return Err(format!("These packs take {}, and there isn't that much room on the drive.", rinth::size(all)));
        }
        let (mut n, mut done) = (0, 0);
        for (p, size) in l.iter().zip(sizes) {
            match copy_one(&shop, p, step, n, all) {
                Ok(_) => done += 1,
                Err(e) if done == 0 => return Err(e),
                Err(e) => return Err(format!("{e} {done} of {} packs were copied.", l.len())),
            }
            let _ = app.emit("craft", ());
            n += size;
        }
        Ok(if done == 1 { format!("{} is here. The one in Prism stays as it was.", l[0].name) } else { format!("{done} packs are here. The ones in Prism stay as they were.") })
    });
    crate::scan_now(app);
    r
}
#[tauri::command(async)]
pub fn craft_versions() -> Result<Vec<String>, String> {
    rinth::versions()
}
/// How many mods each loader has for a version of the game, on both sites.
#[tauri::command(async)]
pub fn craft_counts(mc: String, quick: bool) -> Vec<Count> {
    let mut l: Vec<(&str, bool, Option<(u64, bool)>)> = LOADERS.iter().flat_map(|n| [(*n, false, None), (*n, true, None)]).collect();
    each(&mut l, 8, |x| x.2 = if !x.1 { rinth::count(&mc, x.0).ok().map(|n| (n, false)) } else if curse::ready() { curse::count(&mc, x.0, quick).ok() } else { None });
    l.chunks(2).map(|c| Count { loader: c[0].0.into(), mr: c[0].2.map(|n| n.0), cf: c[1].2.map(|n| n.0), rough: c[1].2.is_some_and(|n| n.1) }).collect()
}
#[tauri::command(async)]
pub fn craft_new(app: AppHandle, st: State<crate::Store>, name: String, mc: String, loader: String) -> Result<Got, String> {
    let pack = job(&app, "", "Making a pack", |step| {
        step.say("Finding the right loader", 0.3);
        let build_ = start::build_for(&mc, &loader)?;
        let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or("New pack").chars().take(60).collect();
        build(&app.state::<Shop>(), Pack { name, mc, loader, build: build_, mem: memory(&st, false), ..Default::default() }, step, |_| Ok(vec![]))
    })?;
    crate::scan_now(app);
    Ok(Got { pack, note: String::new() })
}
#[tauri::command(async)]
pub fn craft_mods(shop: State<Shop>, id: String) -> Result<Vec<Mod>, String> {
    Ok(mods(&shop.pack(&id)?))
}
#[tauri::command(async)]
pub fn craft_look(app: AppHandle, shop: State<Shop>, id: String) -> Result<Vec<Mod>, String> {
    let p = shop.pack(&id)?;
    let l = look(&p);
    let _ = app.emit("craft-mods", id);
    l
}
/// `mc` (any of these) and `loader` only matter for finished packs. Mods always fit the pack they are for.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn craft_search(shop: State<Shop>, id: String, src: String, kind: String, text: String, sort: String, cats: Vec<String>, mc: Vec<String>, loader: String, skip: (usize, usize)) -> Result<Hits, String> {
    let (p, mcs) = if kind == "modpack" { (Pack { loader, ..Default::default() }, mc) } else { let p = shop.pack(&id)?; let v = p.mc.clone(); (p, vec![v]) };
    let kind = ["mod", "modpack", "resourcepack", "shader"].into_iter().find(|k| *k == kind).unwrap_or("mod");
    // some only one of the sites has
    let own: &[&str] = match src.as_str() { "mr" => &["follows"], "cf" => &["featured", "popular"], _ => &[] };
    let sort = ["relevance", "downloads", "newest", "updated"].iter().chain(own).copied().find(|k| *k == sort).unwrap_or("relevance");
    if src == "cf" && !curse::ready() {
        return Err(curse::KEYLESS.into());
    }
    // CurseForge never shows more than its first 10,000
    const LAST: usize = 9_970;
    let (a, b) = match src.as_str() { "mr" => (true, false), "cf" => (false, true), _ => (true, curse::ready()) };
    let b = b && skip.1 < LAST;
    let (a, b) = std::thread::scope(|t| {
        let x = t.spawn(|| a.then(|| rinth::search(&p, &mcs, kind, &text, sort, &cats, skip.0)));
        let y = b.then(|| curse::search(&p, &mcs, kind, &text, sort, &cats, skip.1));
        (x.join().unwrap_or(None), y)
    });
    let (a, b, note) = match (a, b) {
        // Modrinth never had these, so what CurseForge says matters
        (Some(Err(_)), Some(Err(e))) if !only_curse(kind == "modpack", &cats).is_empty() => return Err(e),
        (Some(Err(e)), None | Some(Err(_))) | (None, Some(Err(e))) => return Err(e),
        (Some(Err(e)), Some(Ok(b))) => (Hits::default(), b, e),
        (Some(Ok(a)), Some(Err(e))) => (a, Hits::default(), e),
        (a, b) => (a.and_then(Result::ok).unwrap_or_default(), b.and_then(Result::ok).unwrap_or_default(), String::new()),
    };
    let ends = (a.total as usize, (b.cf as usize).min(LAST));
    let more = (skip.0 + a.list.len() < ends.0 && !a.list.is_empty(), skip.1 + b.list.len() < ends.1 && !b.list.is_empty());
    let (list, x, y) = blend(a.list, b.list, more, sort, kind == "modpack");
    let next = (skip.0 + x, skip.1 + y);
    Ok(Hits { total: a.total, cf: b.cf, next: (x + y > 0 && (next.0 < ends.0 || next.1 < ends.1)).then_some(next), list, note })
}
#[tauri::command(async)]
pub fn craft_about(shop: State<Shop>, id: String, pid: String, mc: Vec<String>, loader: String) -> Result<About, String> {
    let p = shop.pack(&id).ok();
    if curse::is(&pid) { curse::about(p.as_ref(), &pid, &mc, &loader) } else { rinth::about(p.as_ref(), &pid, &mc, &loader) }
}
/// A page for a mod neither site has, made from what its file says.
#[tauri::command(async)]
pub fn craft_about_file(shop: State<Shop>, id: String, at: String, file: String) -> Result<About, String> {
    let p = shop.pack(&id)?;
    let l = mods(&p);
    let m = l.iter().find(|m| m.at == at && m.file == file).ok_or("That file isn't in the pack any more.")?;
    let f = files::facts(&path_of(&p, m)).unwrap_or_default();
    let mut facts = vec![("Version".to_string(), m.ver.clone()), ("Size".to_string(), rinth::size(m.size)), ("File".to_string(), m.file.clone())];
    facts.retain(|x| !x.1.is_empty());
    let mut links = vec![];
    if m.cf > 0 {
        links.push(("Open on CurseForge".to_string(), format!("https://www.curseforge.com/projects/{}", m.cf)));
    }
    if f.url.starts_with("https://") {
        links.push(("Its website".into(), f.url));
    }
    Ok(About { hit: Hit { title: m.title.clone(), desc: m.desc.clone(), by: f.by, ..Default::default() }, body: md::blocks(&f.desc), facts, links, fits: true, ..Default::default() })
}
#[tauri::command(async)]
pub fn craft_plan(shop: State<Shop>, id: String, pids: Vec<String>) -> Result<Plan, String> {
    plan(&shop.pack(&id)?, pids)
}
fn plan(p: &Pack, pids: Vec<String>) -> Result<Plan, String> {
    let (l, warn) = resolve(p, pids.into_iter().map(|p| (p, None)).collect())?;
    let size = l.iter().map(|w| w.ver.size).sum();
    let hand = l.iter().filter(|w| w.ver.url.is_empty()).map(|w| w.hit.title.clone()).collect();
    let (a, b): (Vec<Want>, Vec<Want>) = l.into_iter().partition(|w| w.why.is_empty());
    Ok(Plan { picked: a.into_iter().map(|w| w.hit).collect(), along: b.into_iter().map(|w| (w.hit, w.why)).collect(), size, warn, hand })
}
/// What a pack without shaders would need for them. None when nothing fits.
#[tauri::command(async)]
pub fn craft_shader(shop: State<Shop>, id: String) -> Result<Option<Plan>, String> {
    let p = shop.pack(&id)?;
    const IRIS: &str = "YL57xq9U";
    const OCULUS: &str = "GchcoXML";
    let l: &[&str] = match p.loader.as_str() { "Fabric" | "Quilt" => &[IRIS], "NeoForge" => &[IRIS, OCULUS], "Forge" => &[OCULUS], _ => &[] };
    for m in l {
        if rinth::best(&fitting(&p, m)?).is_none() {
            continue;
        }
        let mut r = plan(&p, vec![m.to_string()])?;
        // these two do the same as Sodium, and the game doesn't start with both
        let same = mods(&p).into_iter().find(|m| m.on && ["embeddium", "rubidium"].contains(&m.mid.as_str()));
        if let Some(m) = same.filter(|_| r.along.iter().any(|a| a.0.title == "Sodium")) {
            r.warn.push(format!("It brings Sodium, which doesn't work together with {}. Switch that off first.", m.title));
        }
        return Ok(Some(r));
    }
    Ok(None)
}
fn count_of(n: usize) -> String {
    if n == 1 { "1 file is in the pack".into() } else { format!("{n} files are in the pack") }
}
#[tauri::command(async)]
pub fn craft_install(app: AppHandle, shop: State<Shop>, id: String, pids: Vec<String>) -> Result<String, String> {
    let p = shop.pack(&id)?;
    let r = job(&app, &id, "Installing", |step| {
        step.say("Finding the right versions", 0.0);
        let (l, _) = resolve(&p, pids.into_iter().map(|p| (p, None)).collect())?;
        let first = l.first().map(|w| w.hit.title.clone()).unwrap_or_default();
        let picked = l.iter().filter(|w| w.why.is_empty()).count();
        let why = if picked == 1 { format!("Before adding {first}") } else { format!("Before adding {picked} mods") };
        let (n, m) = bring(&shop, &p, l.into_iter().map(|w| (w.ver, w.hit, w.why.is_empty())).collect(), &why, step)?;
        Ok(match (n, m) {
            (0, 0) => "Everything was in the pack already.".into(),
            (n, 0) => format!("Done. {}.", count_of(n)),
            (0, m) => by_hand(m),
            (n, m) => format!("{}. {}", count_of(n), by_hand(m)),
        })
    });
    hand::next(&app, &id);
    r
}
fn by_hand(m: usize) -> String {
    if m == 1 { "One has to be downloaded by hand: its page is open in your browser. Press Download there and Phoenix does the rest.".into() } else { format!("{m} have to be downloaded by hand. Phoenix opens their pages one after the other. Press Download on each, and Phoenix does the rest.") }
}
/// Updates the mods with these files.
#[tauri::command(async)]
pub fn craft_update(app: AppHandle, shop: State<Shop>, id: String, files: Vec<String>) -> Result<String, String> {
    let p = shop.pack(&id)?;
    let r = job(&app, &id, "Updating", |step| {
        step.say("Finding the right versions", 0.0);
        let l: Vec<Mod> = mods(&p).into_iter().filter(|m| files.contains(&m.file) && m.new.is_some()).collect();
        let vers = by_ids(&l.iter().filter_map(|m| Some(m.new.as_ref()?.0.clone())).collect::<Vec<_>>())?;
        if vers.is_empty() {
            return Err("There's nothing to update.".into());
        }
        let (want, _) = resolve(&p, vers.into_iter().map(|v| (v.pid.clone(), Some(v))).collect())?;
        // a helper that is updated is still only a helper
        let ours = |v: &Ver| l.iter().any(|m| m.pid == v.pid && m.picked);
        let n = l.len();
        let why = if n == 1 { format!("Before updating {}", l[0].title) } else { format!("Before updating {n} mods") };
        let (_, m) = bring(&shop, &p, want.into_iter().map(|w| { let mine = ours(&w.ver); (w.ver, w.hit, mine) }).collect(), &why, step)?;
        Ok(if m > 0 { by_hand(m) } else if n == 1 { format!("{} is up to date.", l[0].title) } else { format!("{n} mods are up to date.") })
    });
    hand::next(&app, &id);
    r
}
/// Switches a mod on or off, with the ones that can't do without it or that it can't do without.
#[tauri::command(async)]
pub fn craft_switch(app: AppHandle, shop: State<Shop>, id: String, at: String, file: String, on: bool) -> Result<Vec<Mod>, String> {
    let p = shop.pack(&id)?;
    not_running(&p)?;
    let _one = shop.busy.try_lock().map_err(|_| "Phoenix is still busy with a pack.")?;
    let mut l = mods(&p);
    let i = l.iter().position(|m| m.at == at && m.file == file).ok_or("That file isn't in the pack any more.")?;
    for i in chain(&l, i, on) {
        let old = path_of(&p, &l[i]);
        l[i].on = on;
        let new = path_of(&p, &l[i]);
        if new.exists() {
            l[i].on = !on;
            return Err(format!("{} is in the pack twice.", l[i].title));
        }
        if let Err(e) = fs::rename(&old, &new) {
            return Err(format!("{} is in use. Close the game first. {e}", l[i].title));
        }
    }
    save_records(&p, &l)?;
    let _ = app.emit("craft-mods", id);
    Ok(l)
}
#[tauri::command(async)]
pub fn craft_drop(app: AppHandle, shop: State<Shop>, id: String, at: String, file: String) -> Result<Vec<Mod>, String> {
    let p = shop.pack(&id)?;
    not_running(&p)?;
    let _one = shop.busy.try_lock().map_err(|_| "Phoenix is still busy with a pack.")?;
    let mut l = mods(&p);
    let i = l.iter().position(|m| m.at == at && m.file == file).ok_or("That file isn't in the pack any more.")?;
    points::make(&p, &format!("Before removing {}", l[i].title))?;
    for j in chain(&l, i, false).into_iter().filter(|j| *j != i) {
        let old = path_of(&p, &l[j]);
        l[j].on = false;
        fs::rename(&old, path_of(&p, &l[j])).map_err(|e| format!("{} is in use. {e}", l[j].title))?;
    }
    fs::remove_file(path_of(&p, &l[i])).map_err(|e| format!("{} is in use. {e}", l[i].title))?;
    l.remove(i);
    save_records(&p, &l)?;
    let _ = app.emit("craft-mods", id);
    Ok(l)
}
#[tauri::command(async)]
pub fn craft_points(shop: State<Shop>, id: String) -> Result<Vec<Point>, String> {
    Ok(points::list(&shop.pack(&id)?))
}
#[tauri::command(async)]
pub fn craft_back(app: AppHandle, shop: State<Shop>, id: String, at: i64) -> Result<String, String> {
    let p = shop.pack(&id)?;
    not_running(&p)?;
    job(&app, &id, "Going back", |step| points::back(&p, at, step))?;
    Ok(format!("{} is back to that moment. Your worlds stayed as they are, and were copied first.", p.name))
}
#[tauri::command(async)]
pub fn craft_play(app: AppHandle, shop: State<Shop>, st: State<crate::Store>, id: String) -> Result<String, String> {
    let mut p = shop.pack(&id)?;
    not_running(&p)?;
    {
        let s = &st.data.lock().unwrap().settings;
        if p.java.is_empty() {
            p.java = s.mc_java.clone();
        }
        if p.args.trim().is_empty() {
            p.args = s.mc_args.clone();
        }
    }
    if !p.java.is_empty() && !Path::new(&p.java).is_file() {
        return Err(format!("The Java that was picked is gone: {}. Pick another, or set it back to automatic.", p.java));
    }
    if let Some(e) = bad_args(&p.args) {
        return Err(e);
    }
    let dir = shop.dir.join("minecraft");
    let direct = shop.sign.ready() && !lock(&shop.keep).by_launcher;
    job(&app, &id, "Getting ready", |step| if direct { game::play(&p, &dir, &shop.sign.pass(step)?, step) } else { start::play(&p, &dir, step) })
}
/// Opens the Minecraft Launcher, for signing in.
#[tauri::command(async)]
pub fn craft_open() -> Result<(), String> {
    start::open()
}
#[tauri::command(async)]
pub fn craft_tune(app: AppHandle, shop: State<Shop>, id: String, name: String, mem: u32, java: String, args: String) -> Result<(), String> {
    if let Some(e) = bad_args(&args) {
        return Err(e);
    }
    {
        let mut k = lock(&shop.keep);
        let p = k.packs.iter_mut().find(|p| p.id == id).ok_or("That pack isn't in Phoenix any more.")?;
        let n: String = name.trim().chars().take(60).collect();
        if !n.is_empty() {
            p.name = n;
        }
        p.mem = mem.clamp(2, 32);
        p.java = java;
        p.args = args.trim().into();
    }
    shop.save()?;
    let _ = app.emit("craft", ());
    Ok(())
}
/// The Javas on this PC: where they are, and a name.
#[tauri::command(async)]
pub fn craft_javas(shop: State<Shop>) -> Vec<(String, String)> {
    start::javas(&shop.dir.join("minecraft"))
}
#[tauri::command(async)]
pub fn craft_java() -> Result<Option<String>, String> {
    let Some(f) = rfd::FileDialog::new().add_filter("Java", &["exe"]).set_title("Pick java.exe, in Java's bin folder").pick_file() else { return Ok(None) };
    if !f.file_name().is_some_and(|n| ["java.exe", "javaw.exe"].iter().any(|x| n.eq_ignore_ascii_case(x))) {
        return Err("That isn't Java. Pick java.exe, which is in the bin folder of a Java.".into());
    }
    Ok(Some(f.to_string_lossy().into_owned()))
}
#[tauri::command(async)]
pub fn craft_folder(shop: State<Shop>, id: String) -> Result<(), String> {
    crate::pc::open(&shop.pack(&id)?.dir, "", "")
}
/// What uninstalling a pack would do. Looks only.
fn leaving(p: &Pack, room: impl Fn(&str, u64) -> Result<(), String>) -> Leave {
    let dir = Path::new(&p.dir);
    let mut out = Leave { dir: p.dir.clone(), ok: true, act: "Uninstall".into(), ..Default::default() };
    if !dir.exists() {
        (out.say, out.act) = ("Its folder is already gone, so it only leaves the list.".into(), "Take it off the list".into());
        return out;
    }
    if let Err(e) = not_running(p) {
        (out.ok, out.say) = (false, e);
        return out;
    }
    out.size = crate::scan::weigh(dir);
    out.say = "Its whole folder goes to the Recycle Bin. You can put it back from there, and the space is free once you empty the bin.".into();
    let no = if !inner(p).join("pack.json").is_file() {
        // only a folder Phoenix made itself
        Some("Phoenix didn't make this folder, so it won't remove it.".into())
    } else {
        room(&p.dir, out.size).err()
    };
    if let Some(e) = no {
        (out.ok, out.say) = (false, e);
        return out;
    }
    let mut worlds: Vec<String> = fs::read_dir(dir.join("saves")).into_iter().flatten().flatten().filter(|f| f.path().join("level.dat").is_file()).map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    worlds.sort();
    match worlds.len() {
        0 => {}
        1 => out.warn.push(format!("Your world {} goes with it.", worlds[0])),
        n => out.warn.push(format!("Your {n} worlds go with it: {}{}.", worlds[..n.min(3)].join(", "), if n > 3 { format!(" and {} more", n - 3) } else { String::new() })),
    }
    out
}
#[tauri::command(async)]
pub fn craft_leaving(shop: State<Shop>, id: String) -> Result<Leave, String> {
    Ok(leaving(&shop.pack(&id)?, crate::gone::room))
}
/// Takes a pack out of Phoenix. With `bin` its folder goes to the Recycle Bin, worlds and all.
#[tauri::command(async)]
pub fn craft_forget(app: AppHandle, shop: State<Shop>, id: String, bin: bool) -> Result<(), String> {
    let _one = shop.busy.try_lock().map_err(|_| "Phoenix is still busy with a pack.")?;
    let p = lock(&shop.keep).packs.iter().find(|p| p.id == id).cloned().ok_or("That pack isn't in Phoenix any more.")?;
    not_running(&p)?;
    if bin && Path::new(&p.dir).exists() {
        let l = leaving(&p, crate::gone::room);
        if !l.ok {
            return Err(l.say);
        }
        crate::gone::to_bin(Path::new(&p.dir))?;
    }
    {
        let mut k = lock(&shop.keep);
        k.packs.retain(|x| x.id != id);
        // its hours stay part of Minecraft's when Prism doesn't have them any more
        if !p.from.is_empty() && !Path::new(&p.from).exists() {
            k.past += p.base;
        }
    }
    shop.save()?;
    start::forget(&id);
    let _ = app.emit("craft", ());
    Ok(())
}
/// A finished pack from Modrinth or CurseForge, the newest for this version and loader when they are given.
#[tauri::command(async)]
pub fn craft_pack(app: AppHandle, st: State<crate::Store>, pid: String, mc: Vec<String>, loader: String) -> Result<Got, String> {
    let cf = curse::is(&pid);
    let r = job(&app, "", "Getting a pack", |step| {
        step.say(if cf { "Asking CurseForge" } else { "Asking Modrinth" }, 0.0);
        let l = if cf { curse::pack_versions(&pid, &mc, &loader)? } else { rinth::pack_versions(&pid, &mc, &loader)? };
        let v = rinth::best(&l).ok_or_else(|| if mc.is_empty() && loader.is_empty() { "This pack has nothing to download.".to_string() } else { format!("This pack has nothing for {}.", rinth::on(&mc.join(" or "), &[loader.as_str()][..!loader.is_empty() as usize])) })?.clone();
        if v.url.is_empty() {
            return Err("The makers of this pack only allow downloads on CurseForge itself. Open its page, download the pack there, and then choose A pack file.".into());
        }
        // the pack's own file can be large, so what is in it is said first. Without that it goes on just the same
        if let Ok(w) = within(&v) {
            step.note(ahead(w.list.len(), w.hand()));
        }
        let hit = projects(&[pid.clone()])?.into_iter().next().unwrap_or_default();
        let shop = app.state::<Shop>();
        let tmp = shop.dir.join("minecraft").join("pack");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        let r = rinth::fetch_ver(&v, &tmp, &|_| !step.stopped()).and_then(|_| unpack(&shop, &tmp.join(&v.file), &hit, memory(&st, true), step));
        let _ = fs::remove_dir_all(&tmp);
        r
    })?;
    Ok(arrived(app, r))
}
/// A finished pack from a file on this PC.
#[tauri::command(async)]
pub fn craft_file(app: AppHandle, st: State<crate::Store>) -> Result<Got, String> {
    let f = rfd::FileDialog::new().add_filter("Packs", &["mrpack", "zip"]).set_title("Pick a pack file").pick_file().ok_or("Stopped.")?;
    let r = job(&app, "", "Getting a pack", |step| unpack(&app.state::<Shop>(), &f, &Hit::default(), memory(&st, true), step))?;
    Ok(arrived(app, r))
}
/// Opens the pages of what has to be downloaded by hand, and has the new pack looked at.
fn arrived(app: AppHandle, (pack, note): (Pack, String)) -> Got {
    hand::next(&app, &pack.id);
    crate::scan_now(app);
    Got { pack, note }
}
/// Where a finished pack may get its files from, as Modrinth itself allows.
const HOSTS: [&str; 4] = ["https://cdn.modrinth.com/", "https://github.com/", "https://raw.githubusercontent.com/", "https://gitlab.com/"];
const BAD: &str = "This pack's file can't be read.";
const OUTSIDE: &str = "This pack wants to put a file outside its folder, so Phoenix stopped.";

/// One file of a finished pack.
struct Piece {
    to: PathBuf,
    url: String,
    sha: String,
    size: u64,
    /// CurseForge's files are asked for with its key
    cf: bool,
    /// Whose file it is, when that is known
    pid: String,
}
/// What a finished pack says about itself.
#[derive(Default)]
struct List {
    name: String,
    mc: String,
    loader: String,
    build: String,
    files: Vec<Piece>,
    /// Folders in the pack's file whose content goes straight into the pack
    over: Vec<String>,
    /// What only may be downloaded by hand
    hand: Vec<Ver>,
    /// How many files CurseForge doesn't have any more
    gone: usize,
    /// Mods and the like that lie in the pack's file itself: folder and name
    own: Vec<(String, String)>,
}
/// Reads the list in a pack's file, which may be here or far away.
fn read_list<R: std::io::Read + std::io::Seek>(z: &mut zip::ZipArchive<R>) -> Result<List, String> {
    use std::io::Read;
    let mut read = |n: &str| -> Option<serde_json::Value> {
        let mut t = String::new();
        z.by_name(n).ok()?.take(30_000_000).read_to_string(&mut t).ok()?;
        serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
    };
    let mut l = match (read("modrinth.index.json"), read("manifest.json")) {
        (Some(v), _) => read_mrpack(&v)?,
        (_, Some(v)) => read_curse(&v, curse::by_ids)?,
        _ => return Err("This isn't a pack from Modrinth or CurseForge.".into()),
    };
    l.own = own_files(z.file_names(), &l.over);
    Ok(l)
}
fn own_files<'a>(names: impl Iterator<Item = &'a str>, over: &[String]) -> Vec<(String, String)> {
    names.filter_map(|n| {
        let n = n.replace('\\', "/");
        let (at, file) = over.iter().find_map(|o| n.strip_prefix(o.as_str()))?.split_once('/')?;
        let e = if at == "mods" { ".jar" } else { ".zip" };
        (KINDS.contains(&at) && !file.contains('/') && bare(file).to_lowercase().ends_with(e)).then(|| (at.to_string(), file.to_string()))
    }).collect()
}
/// What is in a pack for the window, with the names and pictures in `about`.
fn lay_out(l: &List, about: &HashMap<String, Hit>) -> Within {
    let one = |pid: &str, at: &str, file: &str, hand: bool| Held {
        // what the author writes about it isn't shown here
        hit: about.get(pid).map(|h| Hit { desc: String::new(), ..h.clone() }).unwrap_or_else(|| Hit { title: bare(file).trim_end_matches(".jar").trim_end_matches(".zip").to_string(), ..Default::default() }),
        at: at.into(),
        off: file.ends_with(".disabled"),
        hand,
    };
    let split = |p: &Path| Some((p.parent()?.to_str()?.replace('\\', "/"), p.file_name()?.to_str()?.to_string()));
    let mut list: Vec<Held> = l.files.iter().filter_map(|f| { let (at, n) = split(&f.to)?; KINDS.contains(&at.as_str()).then(|| one(&f.pid, &at, &n, false)) }).collect();
    list.extend(l.hand.iter().map(|v| one(&v.pid, v.at_folder(), &v.file, true)));
    let there: HashSet<(String, String)> = l.files.iter().filter_map(|f| split(&f.to)).map(|(a, n)| (a, n.to_lowercase())).collect();
    list.extend(l.own.iter().filter(|(a, n)| !there.contains(&(a.clone(), n.to_lowercase()))).map(|(a, n)| one("", a, n, false)));
    list.sort_by_cached_key(|h| (KINDS.iter().position(|k| *k == h.at), h.hit.title.to_lowercase()));
    Within { list, size: l.files.iter().map(|f| f.size).sum(), gone: l.gone }
}
/// Looks into a finished pack without downloading it. Kept while Phoenix runs, as a version never changes.
fn within(v: &Ver) -> Result<Within, String> {
    static SEEN: std::sync::LazyLock<Mutex<HashMap<String, Within>>> = std::sync::LazyLock::new(Default::default);
    if let Some(w) = lock(&SEEN).get(&v.vid) {
        return Ok(w.clone());
    }
    if v.url.is_empty() {
        return Err("The makers of this pack only allow downloads on CurseForge itself, so Phoenix can't look inside first.".into());
    }
    let cf = curse::is(&v.vid);
    let url = if cf { curse::place(&v.url) } else { v.url.clone() };
    let far = far::Far::new(v.size, |a, b| if cf { curse::part(&url, a, b) } else { rinth::part(&url, a, b) });
    let l = read_list(&mut zip::ZipArchive::new(far).map_err(|_| "Phoenix couldn't look inside this pack right now.")?)?;
    let mut ids: Vec<String> = l.files.iter().map(|f| &f.pid).chain(l.hand.iter().map(|v| &v.pid)).filter(|p| !p.is_empty()).cloned().collect();
    ids.sort();
    ids.dedup();
    let about = if cf { curse::names(&ids)? } else { projects(&ids)? }.into_iter().map(|h| (h.pid.clone(), h)).collect();
    let w = lay_out(&l, &about);
    let mut seen = lock(&SEEN);
    if seen.len() > 30 {
        seen.clear();
    }
    seen.insert(v.vid.clone(), w.clone());
    Ok(w)
}
#[tauri::command(async)]
pub fn craft_within(pid: String, mc: Vec<String>, loader: String) -> Result<Within, String> {
    let l = if curse::is(&pid) { curse::pack_versions(&pid, &mc, &loader)? } else { rinth::pack_versions(&pid, &mc, &loader)? };
    within(rinth::best(&l).ok_or("This pack has nothing to download.")?)
}
/// Said while a pack is fetched.
fn ahead(all: usize, hand: usize) -> String {
    let files = if all == 1 { "1 file".to_string() } else { format!("{all} files") };
    match hand { 0 => format!("{files}, none by hand"), n => format!("{files}, {n} of them by hand afterwards") }
}
fn read_mrpack(v: &serde_json::Value) -> Result<List, String> {
    if v["formatVersion"] != 1 || v["game"] != "minecraft" {
        return Err("This pack is made in a way Phoenix doesn't know yet.".into());
    }
    let dep = |k: &str| v["dependencies"][k].as_str().map(String::from);
    let mc = dep("minecraft").ok_or(BAD)?;
    let (loader, build) = [("neoforge", "NeoForge"), ("forge", "Forge"), ("fabric-loader", "Fabric"), ("quilt-loader", "Quilt")].iter().find_map(|(k, n)| Some((n.to_string(), dep(k)?))).unwrap_or_default();
    let mut files = vec![];
    for f in v["files"].as_array().ok_or(BAD)?.iter().filter(|f| f["env"]["client"] != "unsupported") {
        let to = f["path"].as_str().and_then(files::inside).ok_or(OUTSIDE)?;
        let url = f["downloads"].as_array().into_iter().flatten().filter_map(|u| u.as_str()).find(|u| HOSTS.iter().any(|h| u.starts_with(h))).ok_or("This pack gets a file from a place Phoenix doesn't know, so it stopped.")?;
        files.push(Piece { to, url: url.into(), sha: f["hashes"]["sha512"].as_str().unwrap_or("").into(), size: f["fileSize"].as_u64().unwrap_or(0), cf: false, pid: url.strip_prefix(HOSTS[0]).and_then(|u| u.strip_prefix("data/")?.split('/').next()).unwrap_or("").into() });
    }
    Ok(List { name: v["name"].as_str().unwrap_or("").into(), mc, loader, build, files, over: vec!["overrides/".into(), "client-overrides/".into()], ..Default::default() })
}
/// CurseForge's packs only name their files by number. `ask` looks those up.
fn read_curse(v: &serde_json::Value, ask: impl FnOnce(&[String]) -> Result<Vec<Ver>, String>) -> Result<List, String> {
    if v["manifestType"] != "minecraftModpack" || v["manifestVersion"] != 1 {
        return Err("This pack is made in a way Phoenix doesn't know yet.".into());
    }
    let mc = v["minecraft"]["version"].as_str().ok_or(BAD)?.to_string();
    let all = || v["minecraft"]["modLoaders"].as_array().into_iter().flatten();
    let id = all().find(|l| l["primary"] == true).or(all().next()).and_then(|l| l["id"].as_str()).unwrap_or("");
    let (loader, build) = match id.split_once('-') {
        None => Default::default(),
        // written as neoforge-21.1.77, and for 1.20.1 sometimes with the game's version in between
        Some((k, b)) => (LOADERS.iter().find(|l| l.eq_ignore_ascii_case(k)).ok_or("This pack uses a loader Phoenix doesn't know.")?.to_string(), b.strip_prefix(&format!("{mc}-")).unwrap_or(b).to_string()),
    };
    // the makers switched the ones off that aren't required
    let want: HashMap<String, bool> = v["files"].as_array().ok_or(BAD)?.iter().filter_map(|f| Some((format!("cf:{}", f["fileID"].as_u64()?), f["required"] != false))).collect();
    let got = if want.is_empty() { vec![] } else { ask(&want.keys().cloned().collect::<Vec<_>>())? };
    let mut l = List { name: v["name"].as_str().unwrap_or("").into(), mc, loader, build, over: vec![format!("{}/", v["overrides"].as_str().filter(|o| !o.is_empty()).unwrap_or("overrides").trim_end_matches('/'))], ..Default::default() };
    let mut names = HashSet::new();
    for f in got {
        let Some(on) = want.get(&f.vid) else { continue };
        if !plain(&f.file) {
            return Err(OUTSIDE.into());
        }
        if !names.insert((f.at_folder(), f.file.to_lowercase())) {
            continue;
        }
        if f.url.is_empty() {
            l.hand.push(f);
        } else {
            l.files.push(Piece { to: Path::new(f.at_folder()).join(if *on { f.file.clone() } else { format!("{}.disabled", f.file) }), sha: f.sha, size: f.size, cf: !rinth::here(&f.url), url: f.url, pid: f.pid });
        }
    }
    l.gone = want.len().saturating_sub(names.len());
    Ok(l)
}
/// Makes a pack out of a finished one's file, and says what is left to do.
fn unpack(shop: &Shop, file: &Path, hit: &Hit, mem: u32, step: &Step) -> Result<(Pack, String), String> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(file).map_err(|_| BAD)?)).map_err(|_| BAD)?;
    step.say("Reading its list", 0.0);
    let list = read_list(&mut z)?;
    // the same count as on the pack's page
    let w = lay_out(&list, &HashMap::new());
    step.note(ahead(w.list.len(), w.hand()));
    let List { name, mc, loader, build: build_, files: l, over, hand, gone, .. } = list;
    let total: u64 = l.iter().map(|f| f.size).sum();
    if total + 2_000_000_000 > free(&shop.home()) {
        return Err(format!("This pack takes {}, and there isn't that much room on the drive.", rinth::size(total)));
    }
    let about: HashMap<String, Hit> = if hand.is_empty() { HashMap::new() } else { projects(&hand.iter().map(|v| v.pid.clone()).collect::<Vec<_>>())?.into_iter().map(|h| (h.pid.clone(), h)).collect() };
    let name: String = [hit.title.clone(), name, "Pack".into()].into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default();
    let p = Pack { name: name.clone(), mc, loader, build: build_, mem, ready: true, ..Default::default() };
    let p = build(shop, p, step, |part| {
        let (next, got, err) = (AtomicUsize::new(0), AtomicU64::new(0), Mutex::new(None::<String>));
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| loop {
                    let Some(f) = l.get(next.fetch_add(1, SeqCst)) else { return };
                    if lock(&err).is_some() {
                        return;
                    }
                    let to = part.join(&f.to);
                    let _ = to.parent().map(fs::create_dir_all);
                    let each = |n| {
                        let g = got.fetch_add(n, SeqCst) + n;
                        step.say(&format!("Getting {name}"), g as f32 / total.max(1) as f32 * 0.95);
                        !step.stopped()
                    };
                    let r = if f.cf { rinth::save(&|| curse::open(&f.url), &f.sha, f.size, &to, &each) } else { rinth::fetch(&f.url, &HOSTS, &f.sha, f.size, &to, &each) };
                    if let Err(e) = r {
                        lock(&err).get_or_insert(e);
                    }
                });
            }
        });
        if let Some(e) = err.into_inner().unwrap_or_default() {
            return Err(e);
        }
        step.say("Putting its settings in", 0.96);
        let mut room = 4_000_000_000u64;
        for over in &over {
            for i in 0..z.len() {
                let f = z.by_index(i).map_err(|_| BAD)?;
                let n = f.name().replace('\\', "/");
                let Some(rel) = n.strip_prefix(over.as_str()).filter(|r| !r.is_empty() && !f.is_dir()) else { continue };
                let to = part.join(files::inside(rel).ok_or(OUTSIDE)?);
                let _ = to.parent().map(fs::create_dir_all);
                let mut out = fs::File::create(&to).map_err(|e| e.to_string())?;
                room = room.saturating_sub(std::io::copy(&mut f.take(room), &mut out).map_err(|_| BAD)?);
                if room == 0 {
                    return Err("This pack is far bigger than it says, so Phoenix stopped.".into());
                }
            }
        }
        // the list comes from the internet, these names belong to Phoenix
        let _ = fs::remove_dir_all(part.join(".phoenix"));
        fs::create_dir_all(part.join(".phoenix")).map_err(|e| e.to_string())?;
        if hit.icon.starts_with(HOSTS[0]) || curse::pic(&hit.icon) {
            if let Ok(mut a) = ureq::get(&hit.icon).header("User-Agent", rinth::AGENT).call() {
                if let Ok(b) = a.body_mut().with_config().limit(5_000_000).read_to_vec() {
                    let e = hit.icon.rsplit('.').next().filter(|e| ["png", "jpg", "jpeg", "webp", "gif"].contains(e)).unwrap_or("png");
                    let _ = write(&part.join(".phoenix").join(format!("icon.{e}")), &b);
                }
            }
        }
        Ok(vec![])
    })?;
    let mut note = vec![];
    if gone > 0 {
        note.push(if gone == 1 { "CurseForge doesn't have one of its files any more, so the pack is here without it.".to_string() } else { format!("CurseForge doesn't have {gone} of its files any more, so the pack is here without them.") });
    }
    let hand = hand::here(shop, &p, hand.into_iter().map(|ver| hand::ByHand { pack: p.id.clone(), hit: about.get(&ver.pid).cloned().unwrap_or_else(|| Hit { title: ver.file.clone(), ..Default::default() }), ver, picked: true }).collect());
    if !hand.is_empty() {
        note.push(by_hand(hand.len()));
        *lock(&shop.hands) = hand;
    }
    Ok((p, note.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_shader_mods() {
        let m = |mid: &str, file: &str, on| Mod { at: "mods".into(), mid: mid.into(), file: file.into(), on, ..Default::default() };
        assert!(shader_mod(&[m("sodium", "sodium.jar", true), m("irisflw", "iris-flywheel-compat.jar", true)]).is_none());
        assert_eq!(shader_mod(&[m("oculus", "o.jar", false), m("", "OptiFine_1.20.1_HD_U.jar", true)]).unwrap().file, "OptiFine_1.20.1_HD_U.jar");
        assert!(!shader_mod(&[m("iris", "iris-1.jar", false)]).unwrap().on);
    }

    fn pack(n: &str) -> Pack {
        let d = std::env::temp_dir().join(format!("phoenix-craft-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("mods")).unwrap();
        Pack { dir: d.to_string_lossy().into_owned(), loader: "NeoForge".into(), mc: "1.21.1".into(), ..Default::default() }
    }
    #[test]
    fn reads_a_pack_from_curseforge() {
        let m = |id: &str, files: serde_json::Value| serde_json::json!({"manifestType": "minecraftModpack", "manifestVersion": 1, "name": "Big", "minecraft": {"version": "1.20.1", "modLoaders": [{"id": id, "primary": true}]}, "files": files, "overrides": "over"});
        let v = |n: u32, file: &str, url: &str, kind: &str| Ver { pid: format!("cf:{n}0"), vid: format!("cf:{n}"), file: file.into(), url: url.into(), loaders: vec![kind.into()], ..Default::default() };
        let l = read_curse(&m("neoforge-1.20.1-47.1.106", serde_json::json!([{"fileID": 1, "required": true}, {"fileID": 2, "required": false}, {"fileID": 3}, {"fileID": 4}, {"fileID": 5}])), |ids| {
            assert_eq!(ids.len(), 5);
            Ok(vec![v(1, "a.jar", "u", "neoforge"), v(2, "b.jar", "u", "neoforge"), v(3, "c.zip", "u", "minecraft"), v(4, "d.jar", "", "neoforge")])
        }).unwrap();
        assert_eq!((l.mc.as_str(), l.loader.as_str(), l.build.as_str(), l.over[0].as_str(), l.hand.len(), l.gone), ("1.20.1", "NeoForge", "47.1.106", "over/", 1, 1));
        // one that isn't required is there, but off
        assert_eq!(l.files.iter().map(|f| f.to.to_string_lossy().into_owned()).collect::<Vec<_>>(), ["mods\\a.jar", "mods\\b.jar.disabled", "resourcepacks\\c.zip"]);
        assert!(read_curse(&m("forge-47.2.0", serde_json::json!([{"fileID": 1}])), |_| Ok(vec![v(1, "..\\x.jar", "u", "forge")])).is_err());
        assert!(read_curse(&m("odd-1", serde_json::json!([])), |_| Ok(vec![])).is_err());
    }
    #[test]
    fn says_what_is_in_a_pack() {
        let own = own_files(["over/mods/Own-1.jar", "over/mods/a.jar", "over/mods/sub/x.jar", "over/config/a.jar", "over/shaderpacks/s.zip", "manifest.json", "over/mods/off.jar.disabled"].into_iter(), &["over/".into()]);
        assert_eq!(own.len(), 4);
        let f = |to: &str, pid: &str| Piece { to: to.into(), url: String::new(), sha: String::new(), size: 5, cf: true, pid: pid.into() };
        let l = List { files: vec![f("mods\\a.jar", "cf:1"), f("resourcepacks\\t.zip", ""), f("config\\c.txt", "")], hand: vec![Ver { pid: "cf:2".into(), file: "h.jar".into(), ..Default::default() }], gone: 1, own, ..Default::default() };
        let w = lay_out(&l, &[("cf:1".to_string(), Hit { pid: "cf:1".into(), title: "Zed".into(), desc: "long".into(), ..Default::default() })].into());
        assert_eq!((w.count("mods"), w.count("resourcepacks"), w.count("shaderpacks"), w.hand(), w.gone, w.size), (4, 1, 1, 1, 1, 15));
        assert_eq!(w.list.iter().map(|h| h.hit.title.as_str()).collect::<Vec<_>>(), ["h", "off", "Own-1", "Zed", "t", "s"]);
        assert!(w.list[0].hand && w.list[1].off && w.list[3].hit.desc.is_empty());
        assert_eq!((ahead(300, 0), ahead(300, 4)), ("300 files, none by hand".into(), "300 files, 4 of them by hand afterwards".into()));
    }
    #[test]
    fn tells_what_uninstalling_a_pack_does() {
        let p = pack("leaving");
        let d = Path::new(&p.dir).to_path_buf();
        let yes = |_: &str, _| Ok(());
        // not made by Phoenix
        assert!(!leaving(&p, yes).ok);
        write(&d.join(".phoenix\\pack.json"), b"{}").unwrap();
        fs::create_dir_all(d.join("saves\\Empty")).unwrap();
        assert!(leaving(&p, yes).ok && leaving(&p, yes).warn.is_empty());
        for w in ["A", "B", "C", "D"] {
            write(&d.join("saves").join(w).join("level.dat"), b"x").unwrap();
        }
        let l = leaving(&p, yes);
        assert_eq!((l.size, l.warn[0].as_str()), (6, "Your 4 worlds go with it: A, B, C and 1 more."));
        let l = leaving(&p, |_, _| Err("full".into()));
        assert_eq!((l.ok, l.say.as_str()), (false, "full"));
        fs::remove_dir_all(&d).unwrap();
        // already gone by hand, it can still leave the list
        assert!(leaving(&p, |_, _| Err("full".into())).ok);
    }
    #[test]
    fn a_new_file_takes_the_place_of_the_old_one() {
        let p = pack("put");
        let d = Path::new(&p.dir).to_path_buf();
        for (f, t) in [("mods\\jei-1.jar", "old"), ("mods\\off-1.jar.disabled", "off"), ("mods\\lib-cf.jar", "lib"), ("in\\a", "new"), ("in\\b", "newer"), ("in\\c", "lib2")] {
            write(&d.join(f), t.as_bytes()).unwrap();
        }
        let m = |file: &str, pid: &str, mid: &str, picked| Mod { file: file.into(), at: "mods".into(), pid: pid.into(), mid: mid.into(), size: 3, picked, on: true, ..Default::default() };
        save_records(&p, &[m("jei-1.jar", "A", "jei", true), m("off-1.jar", "B", "off", true), m("lib-cf.jar", "", "lib", false)]).unwrap();
        let n = |f: &str, m: Mod| New { from: d.join("in").join(f), m };
        // a library that comes along stays out when the pack has it from CurseForge
        assert_eq!(put(&p, vec![n("a", m("jei-2.jar", "A", "jei", true)), n("b", m("off-2.jar", "B", "off", true)), n("c", m("lib-2.jar", "C", "lib", false))], "Before").unwrap(), 2);
        let has = |f: &str| d.join("mods").join(f).exists();
        assert!(has("jei-2.jar") && !has("jei-1.jar") && has("off-2.jar.disabled") && !has("off-1.jar.disabled") && !has("off-2.jar") && has("lib-cf.jar") && !has("lib-2.jar"));
        points::back(&p, points::list(&p)[0].at, &Step::quiet()).unwrap();
        assert!(has("jei-1.jar") && !has("jei-2.jar") && has("off-1.jar.disabled"));
        fs::remove_dir_all(&d).unwrap();
    }
}

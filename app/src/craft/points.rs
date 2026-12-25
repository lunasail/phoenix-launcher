//! Save points: the mods and settings of a pack at one moment. Mods take no extra room, they are the same file twice.
use super::files::{copy, free, text, write};
use super::{inner, Step, KINDS};
use crate::scan::weigh;
use crate::unix;
use shared::craft::{Pack, Point};
use std::fs;
use std::path::{Path, PathBuf};

const KEEP: usize = 12;

fn home(p: &Pack) -> PathBuf {
    inner(p).join("points")
}
pub fn list(p: &Pack) -> Vec<Point> {
    let mut l: Vec<Point> = fs::read_dir(home(p)).into_iter().flatten().flatten().filter_map(|f| serde_json::from_str(&text(&f.path().join("point.json"))).ok()).collect();
    l.sort_by_key(|x| std::cmp::Reverse(x.at));
    l
}
fn twin(from: &Path, to: &Path) -> Result<(), String> {
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(drop)).map_err(|e| format!("Phoenix couldn't keep {}: {e}", from.display()))
}
/// The mod files themselves, not the folders some mods make next to them.
fn files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_file()) && super::is_mod(&f.file_name().to_string_lossy())).map(|f| f.path()).collect()
}
pub fn make(p: &Pack, why: &str) -> Result<(), String> {
    let dir = Path::new(&p.dir);
    let mut at = unix();
    while home(p).join(at.to_string()).exists() {
        at += 1;
    }
    let to = home(p).join(at.to_string());
    let part = home(p).join(format!("{at}.part"));
    let run = || -> Result<(), String> {
        for at in KINDS {
            fs::create_dir_all(part.join(at)).map_err(|e| e.to_string())?;
            for f in files(&dir.join(at)) {
                twin(&f, &part.join(at).join(f.file_name().unwrap()))?;
            }
        }
        if dir.join("config").is_dir() {
            copy(&dir.join("config"), &part.join("config"), &|_| false, &mut |_| true)?;
        }
        if let Ok(b) = fs::read(inner(p).join("mods.json")) {
            write(&part.join("mods.json"), &b)?;
        }
        write(&part.join("point.json"), &serde_json::to_vec(&Point { at, why: why.into(), mods: files(&dir.join("mods")).len() }).unwrap())?;
        fs::rename(&part, &to).map_err(|e| e.to_string())
    };
    if let Err(e) = run() {
        let _ = fs::remove_dir_all(&part);
        return Err(format!("The save point couldn't be made, so nothing was changed. {e}"));
    }
    for old in list(p).into_iter().skip(KEEP) {
        let _ = fs::remove_dir_all(home(p).join(old.at.to_string()));
    }
    Ok(())
}
/// Puts mods and settings back. The worlds stay, and are copied first.
pub fn back(p: &Pack, at: i64, step: &Step) -> Result<(), String> {
    let (dir, from) = (Path::new(&p.dir), home(p).join(at.to_string()));
    if !from.join("point.json").is_file() {
        return Err("That save point is gone.".into());
    }
    let saves = dir.join("saves");
    if saves.is_dir() {
        let size = weigh(&saves);
        if size + 500_000_000 > free(dir) {
            return Err("There isn't enough room on this drive to copy your worlds first, so nothing was changed.".into());
        }
        let worlds = inner(p).join("worlds");
        let (to, mut n) = (worlds.join(unix().to_string()), 0);
        let r = copy(&saves, &to, &|_| false, &mut |b| {
            n += b;
            step.say("Copying your worlds first", n as f32 / size.max(1) as f32 * 0.8);
            !step.stopped()
        });
        if let Err(e) = r {
            let _ = fs::remove_dir_all(&to);
            return Err(e);
        }
        let mut l: Vec<PathBuf> = fs::read_dir(&worlds).into_iter().flatten().flatten().map(|f| f.path()).collect();
        l.sort();
        l.iter().rev().skip(2).for_each(|d| drop(fs::remove_dir_all(d)));
    }
    make(p, "Before going back")?;
    step.say("Putting the mods back", 0.9);
    // everything is laid out next to the old one first, so the switch itself is short
    let part = inner(p).join("back");
    let _ = fs::remove_dir_all(&part);
    for at in KINDS {
        fs::create_dir_all(part.join(at)).map_err(|e| e.to_string())?;
        for f in files(&from.join(at)) {
            twin(&f, &part.join(at).join(f.file_name().unwrap()))?;
        }
    }
    let config = from.join("config").is_dir();
    if config {
        copy(&from.join("config"), &part.join("config"), &|_| false, &mut |_| true)?;
    }
    for at in KINDS {
        let to = dir.join(at);
        for f in files(&to) {
            fs::remove_file(&f).map_err(|e| format!("{} is in use. Close the game and go back again. {e}", f.display()))?;
        }
        let _ = fs::create_dir_all(&to);
        for f in files(&part.join(at)) {
            fs::rename(&f, to.join(f.file_name().unwrap())).map_err(|e| e.to_string())?;
        }
    }
    if config {
        let old = inner(p).join("old-config");
        let _ = fs::remove_dir_all(&old);
        if dir.join("config").is_dir() {
            fs::rename(dir.join("config"), &old).map_err(|e| format!("The settings folder is in use. Close the game and go back again. {e}"))?;
        }
        fs::rename(part.join("config"), dir.join("config")).map_err(|e| e.to_string())?;
        let _ = fs::remove_dir_all(&old);
    }
    if let Ok(b) = fs::read(from.join("mods.json")) {
        write(&inner(p).join("mods.json"), &b)?;
    }
    let _ = fs::remove_dir_all(&part);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_goes_back_and_keeps_its_worlds() {
        let d = std::env::temp_dir().join(format!("phoenix-points-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for (f, t) in [("mods\\a.jar", "one"), ("mods\\b.jar.disabled", "two"), ("config\\a.toml", "x=1"), ("saves\\World\\level.dat", "day 1")] {
            write(&d.join(f), t.as_bytes()).unwrap();
        }
        let p = Pack { dir: d.to_string_lossy().into_owned(), ..Default::default() };
        make(&p, "Before an update").unwrap();
        fs::remove_file(d.join("mods\\a.jar")).unwrap();
        write(&d.join("mods\\c.jar"), b"three").unwrap();
        fs::write(d.join("config\\a.toml"), "x=2").unwrap();
        fs::write(d.join("saves\\World\\level.dat"), "day 9").unwrap();
        let l = list(&p);
        assert_eq!((l.len(), l[0].mods, l[0].why.as_str()), (1, 2, "Before an update"));
        back(&p, l[0].at, &Step::quiet()).unwrap();
        assert_eq!((text(&d.join("mods\\a.jar")), d.join("mods\\b.jar.disabled").exists(), d.join("mods\\c.jar").exists()), ("one".into(), true, false));
        assert_eq!((text(&d.join("config\\a.toml")), text(&d.join("saves\\World\\level.dat"))), ("x=1".into(), "day 9".into()));
        // and the moment before that is there too
        let l = list(&p);
        assert_eq!(l.len(), 2);
        back(&p, l[0].at, &Step::quiet()).unwrap();
        assert_eq!((d.join("mods\\c.jar").exists(), d.join("mods\\a.jar").exists(), text(&d.join("config\\a.toml"))), (true, false, "x=2".into()));
        fs::remove_dir_all(&d).unwrap();
    }
}

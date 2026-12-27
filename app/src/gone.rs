//! Taking games off this PC. A store removes its own games, a game with an uninstaller gets that one,
//! and only a plain folder is moved, whole, to the Recycle Bin. Phoenix itself never deletes a file.
use crate::{clock, pc, scan, unix, Store};
use shared::{Game, Leave};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use winreg::{enums::*, RegKey};

/// What a yes will do.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    Steam(u32),
    Xbox(String),
    Riot(String, String),
    Epic,
    Setup(String, String),
    Bin(PathBuf),
    /// Not safe to do for the player, and why
    No(String),
}

fn low(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}
/// The same folder, or one somewhere inside it.
fn within(p: &str, dir: &str) -> bool {
    let (p, dir) = (low(p), low(dir));
    !dir.is_empty() && (p == dir || p.starts_with(&format!("{dir}\\")))
}

// ---- uninstallers

#[derive(Clone, Debug, Default)]
struct Entry {
    place: String,
    cmd: String,
}
fn entries() -> Vec<Entry> {
    let at = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    let mut out = vec![];
    for (root, path, view) in [(HKEY_LOCAL_MACHINE, at, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, at, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, at, KEY_WOW64_64KEY)] {
        let Ok(k) = RegKey::predef(root).open_subkey_with_flags(path, KEY_READ | view) else { continue };
        for n in k.enum_keys().flatten() {
            let Ok(e) = k.open_subkey_with_flags(&n, KEY_READ | view) else { continue };
            let s = |v: &str| e.get_value::<String, _>(v).unwrap_or_default();
            let cmd = s("UninstallString");
            if !cmd.is_empty() && !n.starts_with("Steam App ") {
                out.push(Entry { place: s("InstallLocation").trim_matches('"').into(), cmd });
            }
        }
    }
    out
}
/// Splits a command line into its program and the rest.
fn split(cmd: &str) -> Option<(String, String)> {
    let c = cmd.trim();
    if let Some(r) = c.strip_prefix('"') {
        let (exe, rest) = r.split_once('"')?;
        return Some((exe.into(), rest.trim().into()));
    }
    let i = c.to_ascii_lowercase().find(".exe")? + 4;
    Some((c[..i].into(), c[i..].trim().into()))
}
/// The uninstaller that belongs to this folder. `alone` means the folder is known to hold this game and nothing else,
/// otherwise only an entry for exactly this folder counts.
fn setup(dir: &str, l: &[Entry], alone: bool) -> Option<(String, String)> {
    let mut fits: Vec<(u32, String, String)> = l
        .iter()
        .filter_map(|e| {
            let (exe, args) = split(&e.cmd)?;
            let (here, mine) = (!e.place.is_empty() && low(&e.place) == low(dir), alone && within(&exe, dir));
            if low(&exe).ends_with("msiexec.exe") {
                // "change" and "remove" differ by one letter, and only one of them is meant here
                return (here && args.len() > 2).then(|| (2, exe, format!("/X{}", args[2..].trim())));
            }
            ((here || mine) && Path::new(&exe).is_file()).then(|| (if here && mine { 0 } else { 1 }, exe, args))
        })
        .collect();
    fits.sort();
    if let Some(f) = fits.into_iter().next() {
        return Some((f.1, f.2));
    }
    // Inno Setup leaves its uninstaller and the list of files it put there
    let e = Path::new(dir).join("unins000.exe");
    (e.is_file() && e.with_extension("dat").is_file()).then(|| (e.to_string_lossy().into_owned(), String::new()))
}

// ---- plain folders

/// Folders that must never go, nor anything they are inside of.
fn sacred() -> Vec<String> {
    let mut l: Vec<String> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE", "PUBLIC", "APPDATA", "LOCALAPPDATA", "OneDrive"].iter().filter_map(|v| std::env::var(v).ok()).filter(|v| !v.is_empty()).collect();
    if let Ok(e) = std::env::current_exe() {
        l.push(e.to_string_lossy().into_owned());
    }
    l.extend(scan::steam_dirs().iter().map(|d| d.to_string_lossy().into_owned()));
    l
}
/// The one folder that is the game: a direct child of a folder that holds games.
fn folder(g: &Game, games: &[Game], roots: &[String], keep: &[String]) -> Result<PathBuf, String> {
    const HAND: &str = "Phoenix can't tell for sure which folder belongs to this game alone, so it won't touch it.";
    let exe = Path::new(&g.exe);
    let plain = |p: &Path| p.components().all(|c| !matches!(c, Component::ParentDir | Component::CurDir)) && matches!(p.components().next(), Some(Component::Prefix(x)) if matches!(x.kind(), Prefix::Disk(_)));
    if !plain(exe) {
        return Err(HAND.into());
    }
    let mut hit = None;
    for r in roots {
        // the longest one counts, a games folder can be inside another
        let r = Path::new(r);
        if plain(r) && r.components().count() > 2 && within(&g.exe, &r.to_string_lossy()) && hit.as_ref().is_none_or(|h: &&Path| r.components().count() > h.components().count()) {
            hit = Some(r);
        }
    }
    let Some(root) = hit else { return Err(HAND.into()) };
    let n = root.components().count();
    let dir: PathBuf = exe.components().take(n + 1).collect();
    let d = dir.to_string_lossy().into_owned();
    if exe.components().count() <= n + 1 || !dir.is_dir() {
        return Err(HAND.into());
    }
    if std::fs::symlink_metadata(&dir).map(|m| m.file_type().is_symlink() || std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x400 != 0).unwrap_or(true) {
        return Err("This folder is only a link to another place, so Phoenix won't touch it.".into());
    }
    if keep.iter().chain(roots).any(|k| within(k, &d)) || ["steamapps", "windowsapps", ".gamingroot"].iter().any(|x| dir.join(x).exists()) {
        return Err(HAND.into());
    }
    if let Some(o) = games.iter().find(|o| o.id != g.id && o.installed && (within(&o.dir, &d) || within(&o.exe, &d))) {
        return Err(format!("{} is in the same folder, so Phoenix won't touch it.", o.title));
    }
    Ok(dir)
}

/// How much the Recycle Bin of a drive holds at most, and how much is in it. None when it isn't used there.
fn bin(drive: &str) -> Option<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let w: Vec<u16> = drive.encode_utf16().chain([0]).collect();
    let mut b = [0u16; 64];
    let name = unsafe {
        if GetVolumeNameForVolumeMountPointW(w.as_ptr(), b.as_mut_ptr(), 64) == 0 {
            return None;
        }
        String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?])
    };
    let id = &name[name.find('{')?..=name.find('}')?];
    let base = "Software\\Microsoft\\Windows\\CurrentVersion";
    let cu = RegKey::predef(HKEY_CURRENT_USER);
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if RegKey::predef(root).open_subkey(format!("{base}\\Policies\\Explorer")).is_ok_and(|k| k.get_value::<u32, _>("NoRecycleFiles").unwrap_or(0) != 0) {
            return None;
        }
    }
    let k = cu.open_subkey(format!("{base}\\Explorer\\BitBucket\\Volume\\{id}")).ok()?;
    if k.get_value::<u32, _>("NukeOnDelete").unwrap_or(1) != 0 {
        return None;
    }
    let max = k.get_value::<u32, _>("MaxCapacity").ok()? as u64 * 1_048_576;
    let mut q: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    q.cbSize = size_of::<SHQUERYRBINFO>() as u32;
    (unsafe { SHQueryRecycleBinW(w.as_ptr(), &mut q) } == 0).then_some((max, q.i64Size.max(0) as u64))
}
fn gb(n: u64) -> String {
    let g = n as f64 / 1_073_741_824.0;
    if g >= 10.0 { format!("{g:.0} GB") } else if g >= 0.1 { format!("{g:.1} GB") } else { format!("{:.0} MB", (n as f64 / 1_048_576.0).max(1.0)) }
}
/// Whether this much fits, so that Windows never deletes it for good instead.
fn fits(size: u64, room: Option<(u64, u64)>) -> Result<(), String> {
    let by_hand = "Open its folder to remove it yourself.";
    match room {
        None => Err(format!("The Recycle Bin isn't used on this drive, so this would be gone for good. {by_hand}")),
        Some((max, _)) if size >= max => Err(format!("This is {}, and the Recycle Bin of this drive only takes {}. {by_hand}", gb(size), gb(max))),
        Some((max, used)) if size + used >= max => Err(format!("The Recycle Bin of this drive has {} left, and this is {}. Empty it first, or open its folder to remove it yourself.", gb(max - used.min(max)), gb(size))),
        _ => Ok(()),
    }
}
/// Whether a folder of this size fits in the Recycle Bin of its drive.
pub fn room(dir: &str, size: u64) -> Result<(), String> {
    fits(size, bin(&dir.chars().take(3).collect::<String>()))
}
/// Moves a folder to the Recycle Bin. Windows asks by itself should it ever have to delete instead.
pub fn to_bin(dir: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};
    let from: Vec<u16> = dir.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    // wildcards would mean other folders too
    if from.iter().any(|c| *c == b'*' as u16 || *c == b'?' as u16) {
        return Err("Phoenix can't read this folder's name.".into());
    }
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if dir.exists() {
        return Err(if op.fAnyOperationsAborted != 0 || r == 0 { "Nothing was removed.".into() } else { format!("Windows couldn't move it. Close everything that uses the game and try again (code {r}).") });
    }
    Ok(())
}

/// Folders in a game that look like they hold its saves.
fn saves(dir: &Path) -> Vec<String> {
    let (mut out, mut stack, mut seen) = (vec![], vec![(dir.to_path_buf(), 0)], 0);
    while let Some((d, depth)) = stack.pop() {
        for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 8000 {
                return out;
            }
            if !f.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let n: String = f.file_name().to_string_lossy().to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
            let some = std::fs::read_dir(f.path()).is_ok_and(|mut r| r.next().is_some());
            if some && matches!(n.as_str(), "save" | "saves" | "savegame" | "savegames" | "savedgame" | "savedgames" | "savedata" | "savefiles") {
                out.push(f.path().strip_prefix(dir).unwrap_or(&f.path()).to_string_lossy().into_owned());
            } else if depth < 3 {
                stack.push((f.path(), depth + 1));
            }
        }
    }
    out.sort();
    out
}

// ---- Xbox

/// The full name Windows has for an app, from the family name in its start link.
pub fn package(launch: &str) -> Option<String> {
    let family = launch.strip_prefix("shell:appsFolder\\")?.split('!').next()?.to_string();
    crate::mode::com(move || {
        use windows::Management::Deployment::PackageManager;
        let l = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(&windows::core::HSTRING::new(), &windows::core::HSTRING::from(family))?;
        let mut names = vec![];
        for p in l {
            if !p.IsFramework()? {
                names.push(p.Id()?.FullName()?.to_string());
            }
        }
        Ok(if names.len() == 1 { names.pop() } else { None })
    })
}
fn remove_package(name: &str) -> Result<(), String> {
    let name = name.to_string();
    crate::mode::com(move || {
        use windows::Management::Deployment::PackageManager;
        let r = PackageManager::new()?.RemovePackageAsync(&windows::core::HSTRING::from(name))?.join()?;
        let t = r.ErrorText()?.to_string();
        Ok(Some(if r.ExtendedErrorCode()?.is_ok() { Ok(()) } else { Err(format!("Windows couldn't remove it. {t}")) }))
    })
    .unwrap_or_else(|| Err("Windows couldn't remove it. Try it in the Xbox app.".into()))
}

// ---- deciding

fn way(g: &Game, games: &[Game], roots: &[String]) -> Way {
    match g.src.as_str() {
        "Steam" if g.steam_id > 0 => Way::Steam(g.steam_id),
        "Epic" => Way::Epic,
        "Xbox" => package(&g.launch).map(Way::Xbox).unwrap_or(Way::No("Windows doesn't list this game. Remove it in the Xbox app.".into())),
        "Riot" if Path::new(&g.exe).is_file() => Way::Riot(g.exe.clone(), format!("--uninstall-product={} --uninstall-patchline=live", g.launch)),
        "Your own" => {
            let l = entries();
            let dir = folder(g, games, roots, &sacred());
            let found = dir.iter().find_map(|d| setup(&d.to_string_lossy(), &l, true)).or_else(|| setup(&g.dir, &l, false));
            if let Some((e, a)) = found {
                return Way::Setup(e, a);
            }
            dir.map(Way::Bin).unwrap_or_else(Way::No)
        }
        "Minecraft" => Way::No("Open your packs to remove one of them.".into()),
        _ => Way::No("Phoenix doesn't know how to remove this one.".into()),
    }
}
/// Whether the game is still on this PC.
fn here(g: &Game) -> bool {
    match g.src.as_str() {
        "Steam" => scan::steam_dirs().iter().any(|d| d.join(format!("steamapps\\appmanifest_{}.acf", g.steam_id)).exists()),
        "Epic" => scan::epic().iter().any(|x| x.id == g.id),
        "Riot" => scan::riot().iter().any(|x| x.id == g.id),
        "Xbox" => Path::new(&g.dir).join("MicrosoftGame.config").exists(),
        _ => Path::new(&g.exe).exists(),
    }
}
fn running(g: &Game, dir: &str) -> bool {
    let dir = if dir.is_empty() { &g.dir } else { dir };
    !dir.is_empty() && clock::Procs::default().list().iter().any(|p| within(&p.1, dir))
}
fn find(st: &Store, id: &str) -> Result<(Game, Vec<Game>, Vec<String>), String> {
    let d = st.data.lock().unwrap();
    let g = d.games.iter().find(|g| g.id == id && g.installed).cloned().ok_or("This game isn't on this PC any more.")?;
    Ok((g, d.games.clone(), d.settings.dirs.clone().unwrap_or_else(scan::default_dirs)))
}

/// What would happen, told before anything does. Looks only.
#[tauri::command(async)]
pub fn leave_plan(st: State<Store>, id: String) -> Result<Leave, String> {
    let (g, games, roots) = find(&st, &id)?;
    let w = way(&g, &games, &roots);
    let mut out = Leave { dir: g.dir.clone(), size: g.disk, ok: true, ..Default::default() };
    match &w {
        Way::Steam(_) => (out.say, out.act) = ("Steam opens and asks you once more, then removes it.".into(), "Ask Steam".into()),
        Way::Xbox(_) => {
            (out.say, out.act) = ("Windows removes it right away.".into(), "Uninstall".into());
            out.warn.push("Progress that the Xbox cloud doesn't have yet goes with it.".into());
        }
        Way::Riot(..) => (out.say, out.act) = ("Riot's own uninstaller removes it. Vanguard and the Riot Client stay.".into(), "Uninstall".into()),
        Way::Epic => (out.say, out.act) = ("Epic only lets you do this in its own launcher. Phoenix opens your library there: press the three dots next to the game, then Uninstall.".into(), "Open Epic".into()),
        Way::Setup(..) => (out.say, out.act) = ("The game brought its own uninstaller. It opens and asks you once more.".into(), "Open uninstaller".into()),
        Way::Bin(d) => {
            out.dir = d.to_string_lossy().into_owned();
            out.size = scan::weigh(d);
            (out.say, out.act) = ("This game has no uninstaller, so this whole folder goes to the Recycle Bin. You can put it back from there. The space is free once you empty the bin.".into(), "Move to Recycle Bin".into());
            if let Err(e) = room(&out.dir, out.size) {
                (out.ok, out.say) = (false, e);
            }
        }
        Way::No(t) => (out.ok, out.say) = (false, t.clone()),
    }
    if out.size == 0 {
        out.size = st.data.lock().unwrap().sizes.get(&id).map(|x| x.1).unwrap_or(0);
    }
    let kept = saves(Path::new(&out.dir));
    if !kept.is_empty() && out.ok {
        out.warn.push(format!("It may keep saves in its own folder: {}. Copy them first if you want them.", kept.iter().take(2).cloned().collect::<Vec<_>>().join(" and ")));
    }
    if out.ok && running(&g, &out.dir) {
        (out.ok, out.say) = (false, "It's running. Close it first.".into());
    }
    Ok(out)
}

/// Does what `leave_plan` told. `dir` is the folder the player saw, so nothing else can go.
#[tauri::command(async)]
pub fn leave(app: AppHandle, st: State<Store>, id: String, dir: String) -> Result<(), String> {
    let (g, games, roots) = find(&st, &id)?;
    let w = way(&g, &games, &roots);
    let whole = if let Way::Bin(d) = &w { d.to_string_lossy().into_owned() } else { g.dir.clone() };
    if whole != dir {
        return Err("Something changed since you looked. Please look again.".into());
    }
    if st.now.lock().unwrap().as_ref().is_some_and(|n| n.id == id) || running(&g, &whole) {
        return Err("It's running. Close it first.".into());
    }
    match w {
        Way::Steam(n) => pc::open(&format!("steam://uninstall/{n}"), "", "")?,
        Way::Epic => pc::open("com.epicgames.launcher://store/library", "", "")?,
        Way::Riot(e, a) => pc::open(&e, &a, "")?,
        Way::Setup(e, a) => pc::open(&e, &a, "")?,
        Way::Xbox(n) => remove_package(&n)?,
        Way::Bin(d) => {
            room(&dir, scan::weigh(&d))?;
            to_bin(&d)?
        }
        Way::No(t) => return Err(t),
    }
    watch(app, g);
    Ok(())
}
/// The player changed their mind in the store's window.
#[tauri::command]
pub fn leave_stop(app: AppHandle, st: State<Store>, id: String) {
    st.leaving.lock().unwrap().remove(&id);
    let _ = app.emit("changed", ());
}

/// Looks until the game is really gone, for half an hour at most.
fn watch(app: AppHandle, g: Game) {
    let start = unix();
    app.state::<Store>().leaving.lock().unwrap().insert(g.id.clone(), start);
    let _ = app.emit("changed", ());
    std::thread::spawn(move || {
        let st = app.state::<Store>();
        let mine = || st.leaving.lock().unwrap().get(&g.id) == Some(&start);
        while mine() && here(&g) && unix() - start < 1800 {
            std::thread::sleep(Duration::from_secs(2));
        }
        if !mine() {
            return;
        }
        let gone = !here(&g);
        if gone {
            // it shows as gone right away, the scan then finds out the rest
            if let Some(x) = st.data.lock().unwrap().games.iter_mut().find(|x| x.id == g.id) {
                x.installed = false;
            }
            // uninstallers are still tidying up when the game's file has gone
            std::thread::sleep(Duration::from_secs(3));
        }
        st.leaving.lock().unwrap().remove(&g.id);
        let _ = app.emit("changed", ());
        if gone {
            let left = g.src == "Your own" && std::fs::read_dir(&g.dir).is_ok_and(|mut r| r.next().is_some());
            let _ = app.emit("gone", if left { format!("{} is uninstalled. A few files stayed in {}.", g.title, g.dir) } else { format!("{} is off this PC.", g.title) });
            while st.scanning.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(1));
            }
            crate::scan_now(app.clone());
        }
    });
}
/// Shows the game's folder in Explorer.
#[tauri::command(async)]
pub fn leave_folder(st: State<Store>, id: String) -> Result<(), String> {
    let (g, ..) = find(&st, &id)?;
    if !Path::new(&g.dir).is_dir() {
        return Err("Its folder isn't there any more.".into());
    }
    pc::open(&g.dir, "", "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn own(dir: &Path, exe: &str) -> Game {
        let e = dir.join(exe);
        fs::create_dir_all(e.parent().unwrap()).unwrap();
        fs::write(&e, "x").unwrap();
        scan::own_game(exe, &e.parent().unwrap().to_string_lossy(), &e.to_string_lossy())
    }
    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn only_the_games_own_folder_can_go() {
        let t = std::env::temp_dir().join(format!("phoenix-gone-{}", std::process::id()));
        let root = t.join("Games");
        let a = own(&root, "Alpha\\bin\\x64\\alpha.exe");
        let roots = vec![s(&root)];
        // the whole game, even when its program is deep inside
        assert_eq!(folder(&a, &[a.clone()], &roots, &[]).unwrap(), root.join("Alpha"));
        // a program that lies loose between the games
        assert!(folder(&own(&root, "loose.exe"), &[], &roots, &[]).is_err());
        // outside every games folder, such as Downloads
        assert!(folder(&own(&t, "Downloads\\x\\b.exe"), &[], &roots, &[]).is_err());
        // a whole drive that counts as a games folder
        assert!(folder(&a, &[], &["C:\\".into()], &[]).is_err());
        // names that climb out, and names of other PCs
        for e in [format!("{}\\Alpha\\..\\..\\x\\a.exe", s(&root)), "\\\\pc\\Games\\Alpha\\a.exe".into(), "Alpha\\a.exe".into(), String::new()] {
            assert!(folder(&Game { exe: e, ..a.clone() }, &[], &roots, &[]).is_err());
        }
        // a name that only starts the same is another folder
        assert!(folder(&own(&t, "Games2\\Beta\\b.exe"), &[], &roots, &[]).is_err());
        // two games in one folder, a folder with something precious, a folder that holds games folders
        let two = own(&root, "Alpha\\two\\two.exe");
        assert!(folder(&a, &[a.clone(), two], &roots, &[]).unwrap_err().contains("two.exe"));
        assert!(folder(&a, &[], &roots, &[s(&root.join("Alpha\\me\\Phoenix.exe"))]).is_err());
        assert!(folder(&a, &[], &[s(&root), s(&root.join("Alpha\\More"))], &[]).is_err());
        // a library of Steam
        fs::create_dir_all(root.join("Alpha\\steamapps")).unwrap();
        assert!(folder(&a, &[], &roots, &[]).is_err());
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn finds_the_right_uninstaller() {
        let t = std::env::temp_dir().join(format!("phoenix-unins-{}", std::process::id()));
        let (a, b) = (t.join("Alpha"), t.join("Alpha 2"));
        for d in [&a, &b] {
            fs::create_dir_all(d).unwrap();
            fs::write(d.join("remove.exe"), "").unwrap();
        }
        let e = |place: &str, cmd: String| Entry { place: place.into(), cmd };
        let of = |d: &Path, l: &[Entry]| setup(&s(d), l, true);
        let l = [e("", format!("\"{}\" /x", s(&b.join("remove.exe")))), e(&format!("{}\\", s(&a)), format!("\"{}\" --go", s(&a.join("remove.exe"))))];
        assert_eq!(of(&a, &l).unwrap(), (s(&a.join("remove.exe")), "--go".into()));
        assert_eq!(of(&b, &l).unwrap().1, "/x");
        // in a folder that holds other things too, the uninstaller of a neighbour isn't taken
        assert!(setup(&s(&t), &l, true).is_some() && setup(&s(&t), &l, false).is_none());
        // one that is listed but gone
        assert!(of(&a, &[e(&s(&a), format!("\"{}\"", s(&a.join("old.exe"))))]).is_none());
        // Windows' own installer, asked to remove and never to change
        assert_eq!(of(&a, &[e(&s(&a), "MsiExec.exe /I{12}".into())]).unwrap(), ("MsiExec.exe".into(), "/X{12}".into()));
        assert!(of(&a, &[e("", "MsiExec.exe /I{12}".into())]).is_none());
        // Inno Setup without an entry, but only with its list of files
        fs::write(a.join("unins000.exe"), "").unwrap();
        assert!(of(&a, &[]).is_none());
        fs::write(a.join("unins000.dat"), "").unwrap();
        assert!(of(&a, &[]).unwrap().0.ends_with("unins000.exe"));
        assert_eq!(split("C:\\Some Game\\un.exe /S").unwrap(), ("C:\\Some Game\\un.exe".into(), "/S".into()));
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn a_full_bin_is_never_used() {
        let g = 1 << 30;
        assert!(fits(5 * g, Some((10 * g, 2 * g))).is_ok());
        assert!(fits(9 * g, Some((10 * g, 2 * g))).unwrap_err().contains("8.0 GB left"));
        assert!(fits(10 * g, Some((10 * g, 0))).is_err() && fits(1, None).is_err());
        // what this PC says about its own bin, read only
        assert!(bin("C:\\").is_none_or(|b| b.0 > 0));
        assert!(bin("nope").is_none());
    }

    #[test]
    fn finds_saves() {
        let t = std::env::temp_dir().join(format!("phoenix-saves-{}", std::process::id()));
        fs::create_dir_all(t.join("Game\\Saved\\SaveGames")).unwrap();
        fs::create_dir_all(t.join("saves")).unwrap();
        fs::write(t.join("Game\\Saved\\SaveGames\\1.sav"), "").unwrap();
        // the empty one doesn't matter
        assert_eq!(saves(&t), ["Game\\Saved\\SaveGames"]);
        fs::remove_dir_all(&t).unwrap();
    }

    #[test]
    fn wildcards_never_reach_windows() {
        let t = std::env::temp_dir().join(format!("phoenix-bin-{}", std::process::id()));
        fs::create_dir_all(&t).unwrap();
        assert!(to_bin(&t.join("a*")).is_err() && t.exists());
    }
}

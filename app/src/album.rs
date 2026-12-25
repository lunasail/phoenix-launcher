//! The screenshot album: finds pictures that were taken in games. Never moves, changes or deletes one.
use sha2::{Digest, Sha256};
use shared::{Game, Shot};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::http::Response;
use tauri::UriSchemeResponder;
use windows::core::{GUID, HSTRING};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

pub struct Pic {
    pub path: PathBuf,
    pub shot: Shot,
}
/// A picture the window asked for: its key, its kind and where to answer.
/// "s" is a small copy, "f" the picture itself, "i" a game's icon and "l" its logo.
pub type Job = (String, char, UriSchemeResponder);

struct File {
    path: PathBuf,
    name: String,
    at: i64,
    len: u64,
}

pub fn folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
fn dirs(d: &Path) -> Vec<(PathBuf, String)> {
    fs::read_dir(d).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())).map(|f| (f.path(), f.file_name().to_string_lossy().into_owned())).collect()
}
fn files(d: &Path) -> Vec<File> {
    fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            let ext = path.extension()?.to_string_lossy().to_lowercase();
            let m = f.metadata().ok().filter(|m| m.is_file() && m.len() > 0 && matches!(ext.as_str(), "png" | "jpg" | "jpeg"))?;
            // a file that is only in the cloud would be downloaded by looking at it
            const CLOUD: u32 = 0x40_0000;
            if m.file_attributes() & CLOUD != 0 {
                return None;
            }
            // copying a file keeps one of these two times, so the older one is when it was taken
            let at = [m.created(), m.modified()].into_iter().filter_map(|t| Some(t.ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64)).min()?;
            Some(File { name: path.file_stem()?.to_string_lossy().into_owned(), at, len: m.len(), path })
        })
        .collect()
}
fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// The game whose name a file starts with, as Xbox Game Bar names them. The longest name wins, and a date has to follow.
fn named<'a>(file: &str, titles: &'a [(String, String)]) -> Option<&'a str> {
    let f = squash(file);
    titles.iter().filter(|(t, _)| t.len() > 2 && f.strip_prefix(t.as_str()).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))).max_by_key(|x| x.0.len()).map(|x| x.1.as_str())
}
/// Width and height of a PNG, from its first bytes.
fn png(p: &Path) -> Option<(u32, u32)> {
    let mut b = [0u8; 24];
    fs::File::open(p).ok()?.read_exact(&mut b).ok()?;
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    b.starts_with(b"\x89PNG").then(|| (n(16), n(20)))
}
/// A whole screen, not a cut-out of one.
fn whole(size: (u32, u32), screen: (u32, u32)) -> bool {
    const SCREENS: [(u32, u32); 13] = [(1280, 720), (1280, 800), (1600, 900), (1920, 1080), (1920, 1200), (2560, 1080), (2560, 1440), (2560, 1600), (2880, 1800), (3440, 1440), (3840, 1600), (3840, 2160), (5120, 1440)];
    // Windows' snipping tool leaves out the last row and column
    let near = |s: (u32, u32)| s.0.wrapping_sub(size.0) < 4 && s.1.wrapping_sub(size.1) < 4;
    near(screen) || SCREENS.into_iter().any(near)
}
fn screen() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics;
    unsafe { (GetSystemMetrics(0) as u32, GetSystemMetrics(1) as u32) }
}
fn during(runs: &[(String, i64, i64)], at: i64) -> Option<&str> {
    runs.iter().filter(|r| (r.1..=r.2 + 5).contains(&at)).max_by_key(|r| r.1).map(|r| r.0.as_str())
}

/// `runs` are the times something was played: the game, from and to.
pub fn collect(games: &[Game], runs: &[(String, i64, i64)], windows: bool, off: &HashSet<String>) -> Vec<Pic> {
    let titles: Vec<(String, String)> = games.iter().map(|g| (squash(&g.title), g.id.clone())).collect();
    let mut found: Vec<(File, String, &str)> = vec![];
    if let Some(s) = crate::scan::steam_path() {
        for (user, _) in dirs(&s.join("userdata")) {
            for (dir, app) in dirs(&user.join("760\\remote")) {
                let Some(n) = app.parse::<u32>().ok().filter(|n| *n > 0) else { continue };
                let Some(g) = games.iter().find(|g| g.id == format!("steam:{n}")).or_else(|| games.iter().find(|g| g.steam_id == n)) else { continue };
                found.extend(files(&dir.join("screenshots")).into_iter().map(|f| (f, g.id.clone(), "Steam")));
            }
        }
    }
    if let Some(v) = folder(&FOLDERID_Videos) {
        // NVIDIA and others make a folder for each game
        for (dir, name) in dirs(&v.join("NVIDIA")).into_iter().chain(dirs(&v)) {
            let n = squash(&name);
            if let Some(g) = titles.iter().find(|t| t.0 == n && !n.is_empty()) {
                found.extend(files(&dir).into_iter().map(|f| (f, g.1.clone(), "NVIDIA")));
            }
        }
    }
    if windows {
        for f in folder(&FOLDERID_AppCaptures).map(|d| files(&d)).unwrap_or_default() {
            if let Some(g) = named(&f.name, &titles).or_else(|| during(runs, f.at)).map(String::from) {
                found.push((f, g, "Xbox Game Bar"));
            }
        }
        // this folder holds every kind of screenshot, so only whole screens from while a game ran count
        let full = screen();
        for f in folder(&FOLDERID_Screenshots).map(|d| files(&d)).unwrap_or_default() {
            if let Some(g) = during(runs, f.at).filter(|_| png(&f.path).is_some_and(|s| whole(s, full))).map(String::from) {
                found.push((f, g, "Windows"));
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out: Vec<Pic> = found
        .into_iter()
        .map(|(f, game, from)| {
            let h = Sha256::digest(format!("{}|{}|{}", f.path.to_string_lossy().to_lowercase(), f.at, f.len).as_bytes());
            let key: String = h[..10].iter().map(|b| format!("{b:02x}")).collect();
            Pic { path: f.path, shot: Shot { key, game, at: f.at, from: from.into() } }
        })
        .filter(|p| !off.contains(&p.shot.key) && seen.insert(p.shot.key.clone()))
        .collect();
    out.sort_by(|a, b| b.shot.at.cmp(&a.shot.at).then(b.path.cmp(&a.path)));
    out
}

/// Forgets small copies of pictures that aren't in the album any more.
pub fn tidy(cache: &Path, pics: &[Pic]) {
    let keep: HashSet<&str> = pics.iter().map(|p| p.shot.key.as_str()).collect();
    for f in fs::read_dir(cache).into_iter().flatten().flatten() {
        let p = f.path();
        if p.extension().is_some_and(|e| e == "jpg") && !p.file_stem().is_some_and(|s| keep.contains(s.to_string_lossy().as_ref())) {
            let _ = fs::remove_file(p);
        }
    }
}

/// Makes a small copy with Windows' own picture tools.
fn shrink(from: &Path, to: &Path) -> windows::core::Result<()> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let pic = f.CreateDecoderFromFilename(&HSTRING::from(from.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        pic.GetSize(&mut w, &mut h)?;
        let tw = w.clamp(1, 640);
        let th = (h as u64 * tw as u64 / w.max(1) as u64).max(1) as u32;
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&pic, tw, th, WICBitmapInterpolationModeFant)?;
        let plain = WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &small)?;
        let file = f.CreateStream()?;
        file.InitializeFromFilename(&HSTRING::from(to.as_os_str()), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        e.Initialize(&file, WICBitmapEncoderNoCache)?;
        let (mut frame, mut opts) = (None, None);
        e.CreateNewFrame(&mut frame, &mut opts)?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(tw, th)?;
        let mut kind = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut kind)?;
        frame.WriteSource(&plain, std::ptr::null())?;
        frame.Commit()?;
        e.Commit()
    }
}

/// The bytes of a picture and what kind they are. Small copies are made once and kept.
fn load(path: &Path, key: &str, small: bool, cache: &Path) -> Option<(Vec<u8>, &'static str)> {
    if small {
        let to = cache.join(format!("{key}.jpg"));
        if !to.exists() {
            let _ = fs::create_dir_all(cache);
            let tmp = cache.join(format!("{key}.tmp"));
            match shrink(path, &tmp) {
                Ok(()) => drop(fs::rename(&tmp, &to)),
                Err(_) => drop(fs::remove_file(&tmp)),
            }
        }
        if let Ok(b) = fs::read(&to) {
            return Some((b, "image/jpeg"));
        }
    }
    let kind = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) { "image/png" } else { "image/jpeg" };
    Some((fs::read(path).ok()?, kind))
}

/// Answers the window's picture requests, one after another. `find` only knows pictures in the album.
pub fn serve(next: impl Fn() -> Option<Job>, find: impl Fn(char, &str) -> Option<PathBuf>, cache: &Path) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    while let Some((key, kind, to)) = next() {
        let r = match (kind, key.parse::<u32>()) {
            ('i' | 'l', Ok(n)) => fs::read(crate::marks::file(cache, kind, n)).ok().map(|b| (b, "image/png")),
            ('i' | 'l', _) => None,
            // a guide can be any kind of picture
            ('g' | 'm', _) => find(kind, &key).and_then(|p| Some((fs::read(&p).ok()?, match p.extension()?.to_string_lossy().to_lowercase().as_str() { "png" => "image/png", "webp" => "image/webp", "gif" => "image/gif", "bmp" => "image/bmp", _ => "image/jpeg" }))),
            _ => find(kind, &key).and_then(|p| load(&p, &key, kind == 's', cache)),
        };
        let b = Response::builder();
        let r = match r {
            Some((bytes, kind)) => b.header("Content-Type", kind).header("Cache-Control", "max-age=31536000, immutable").body(bytes),
            None => b.status(404).body(vec![]),
        };
        if let Ok(r) = r {
            to.respond(r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn game_bar_names_find_their_game() {
        let t: Vec<(String, String)> = [("Hades", "a"), ("Hades II", "b"), ("Up", "c")].map(|x| (squash(x.0), x.1.to_string())).to_vec();
        assert_eq!(named("Hades II 2026-12-22 21-03-11", &t), Some("b"));
        assert_eq!(named("Hades 12_22_2026 9_03_11 PM", &t), Some("a"));
        assert_eq!((named("Hades Star 2026-12-22", &t), named("Up 2026", &t), named("Screenshot 2026", &t)), (None, None, None));
    }

    #[test]
    fn only_pictures_from_while_it_ran_count() {
        let r = [("a".to_string(), 1000, 2000), ("b".to_string(), 1500, 1600)];
        assert_eq!((during(&r, 999), during(&r, 1200), during(&r, 1550), during(&r, 2004), during(&r, 2010)), (None, Some("a"), Some("b"), Some("a"), None));
        assert!(whole((2560, 1440), (1, 1)) && whole((1366, 768), (1366, 768)) && !whole((800, 600), (1366, 768)));
        assert!(whole((2559, 1439), (1, 1)) && whole((1919, 1079), (2560, 1440)) && !whole((1354, 837), (2560, 1440)) && !whole((2564, 1440), (2560, 1440)));
    }

    #[test]
    fn makes_small_copies() {
        let d = std::env::temp_dir().join(format!("phoenix-shot-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons\\icon.png");
        let (b, kind) = std::thread::scope(|t| t.spawn(|| { let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }; load(&icon, "k", true, &d).unwrap() }).join().unwrap());
        assert_eq!((kind, &b[..2]), ("image/jpeg", &[0xff, 0xd8][..]));
        assert!(d.join("k.jpg").exists());
        tidy(&d, &[]);
        assert!(!d.join("k.jpg").exists());
        let _ = fs::remove_dir(&d);
    }
}

//! Each game's own logo and icon, trimmed and kept as small copies. Steam already has most of them on this PC.
use shared::{hash, Game, Marks};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HPALETTE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// A picture in memory: width, height, and blue, green, red, alpha for each dot.
#[derive(Clone)]
struct Pix {
    w: usize,
    h: usize,
    d: Vec<u8>,
}

/// Cuts off the empty border.
fn trim(p: Pix) -> Option<Pix> {
    let on = |x: usize, y: usize| p.d[(y * p.w + x) * 4 + 3] > 16;
    let ys: Vec<usize> = (0..p.h).filter(|y| (0..p.w).any(|x| on(x, *y))).collect();
    let xs: Vec<usize> = (0..p.w).filter(|x| (0..p.h).any(|y| on(*x, y))).collect();
    let (x0, x1, y0, y1) = (*xs.first()?, *xs.last()?, *ys.first()?, *ys.last()?);
    let d = (y0..=y1).flat_map(|y| p.d[(y * p.w + x0) * 4..(y * p.w + x1 + 1) * 4].iter().copied()).collect();
    Some(Pix { w: x1 - x0 + 1, h: y1 - y0 + 1, d })
}

/// Black writing can't be read on a dark page, so it becomes white. Dark colours are lifted until they can be read.
fn lighten(p: &mut Pix) {
    let (mut sum, mut col, mut n, mut seen) = (0u64, 0u64, 0u64, 0u64);
    for c in p.d.chunks_exact(4).filter(|c| c[3] > 128) {
        sum += c[..3].iter().map(|v| *v as u64).sum::<u64>() / 3;
        col += (c[..3].iter().max().unwrap() - c[..3].iter().min().unwrap()) as u64;
        // blue, green, red as the eye weighs them
        seen += (c[0] as u64 * 7 + c[1] as u64 * 72 + c[2] as u64 * 21) / 100;
        n += 1;
    }
    if n == 0 {
        return;
    }
    if sum / n < 60 && col / n < 24 {
        p.d.chunks_exact_mut(4).for_each(|c| c[..3].iter_mut().for_each(|v| *v = 255 - *v));
    } else if seen / n < 80 {
        let k = (135.0 - (seen / n) as f32) / (255.0 - (seen / n) as f32);
        p.d.chunks_exact_mut(4).for_each(|c| c[..3].iter_mut().for_each(|v| *v = (*v as f32 + (255.0 - *v as f32) * k) as u8));
    }
}

/// Reads any picture Windows knows. An icon file holds several sizes, the biggest is taken.
unsafe fn read(f: &IWICImagingFactory, path: &Path) -> windows::core::Result<Pix> {
    let d = f.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
    let mut best: Option<(u32, IWICBitmapFrameDecode)> = None;
    for i in 0..d.GetFrameCount()? {
        let fr = d.GetFrame(i)?;
        let (mut w, mut h) = (0, 0);
        fr.GetSize(&mut w, &mut h)?;
        if best.as_ref().is_none_or(|b| w > b.0) {
            best = Some((w, fr));
        }
    }
    pixels(&best.ok_or_else(windows::core::Error::empty)?.1.cast()?)
}
unsafe fn pixels(s: &IWICBitmapSource) -> windows::core::Result<Pix> {
    let s = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, s)?;
    let (mut w, mut h) = (0, 0);
    s.GetSize(&mut w, &mut h)?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return Err(windows::core::Error::empty());
    }
    let mut d = vec![0u8; (w * h * 4) as usize];
    s.CopyPixels(std::ptr::null(), w * 4, &mut d)?;
    Ok(Pix { w: w as usize, h: h as usize, d })
}
/// The icon a program shows in Explorer.
unsafe fn program(f: &IWICImagingFactory, exe: &Path) -> windows::core::Result<Pix> {
    // without one of its own, Windows would show a blank window
    if ExtractIconExW(&HSTRING::from(exe.as_os_str()), -1, None, None, 0) == 0 {
        return Err(windows::core::Error::empty());
    }
    let i: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(HSTRING::from(exe.as_os_str()).as_ptr()), None)?;
    let b = i.GetImage(SIZE { cx: 128, cy: 128 }, SIIGBF_ICONONLY)?;
    let r = f.CreateBitmapFromHBITMAP(b, HPALETTE::default(), WICBitmapUsePremultipliedAlpha).and_then(|x| pixels(&x.cast()?));
    let _ = DeleteObject(b.into());
    r
}
unsafe fn write(f: &IWICImagingFactory, p: &Pix, most: (u32, u32), to: &Path) -> windows::core::Result<()> {
    let b = f.CreateBitmapFromMemory(p.w as u32, p.h as u32, &GUID_WICPixelFormat32bppBGRA, p.w as u32 * 4, &p.d)?;
    let k = (most.0 as f64 / p.w as f64).min(most.1 as f64 / p.h as f64).min(1.0);
    let (w, h) = (((p.w as f64 * k) as u32).max(1), ((p.h as f64 * k) as u32).max(1));
    // edges stay clean when see-through dots don't bring their hidden colour along
    let pre = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &b)?;
    let small = f.CreateBitmapScaler()?;
    small.Initialize(&pre, w, h, WICBitmapInterpolationModeHighQualityCubic)?;
    let out = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &small)?;
    let file = f.CreateStream()?;
    file.InitializeFromFilename(&HSTRING::from(to.as_os_str()), GENERIC_WRITE.0)?;
    let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
    e.Initialize(&file, WICBitmapEncoderNoCache)?;
    let (mut frame, mut opts) = (None, None);
    e.CreateNewFrame(&mut frame, &mut opts)?;
    let frame = frame.ok_or_else(windows::core::Error::empty)?;
    frame.Initialize(None)?;
    frame.SetSize(w, h)?;
    let mut kind = GUID_WICPixelFormat32bppBGRA;
    frame.SetPixelFormat(&mut kind)?;
    frame.WriteSource(&out, std::ptr::null())?;
    frame.Commit()?;
    e.Commit()
}

/// Where Steam keeps its pictures of a game. The names in there are made up by Steam, so it has to be looked through.
fn steam_file(app: u32, logo: bool) -> Option<PathBuf> {
    let root = crate::scan::steam_path()?.join("appcache\\librarycache").join(app.to_string());
    let list: Vec<PathBuf> = fs::read_dir(root).ok()?.flatten().map(|f| f.path()).collect();
    if logo {
        return list.iter().map(|p| if p.is_dir() { p.join("logo.png") } else { p.clone() }).find(|p| p.ends_with("logo.png") && p.is_file());
    }
    // the icon is the picture named after its own checksum
    list.into_iter().find(|p| p.extension().is_some_and(|e| e == "jpg") && p.file_stem().is_some_and(|s| s.len() == 40))
}
fn steam_icon(app: u32) -> Option<PathBuf> {
    let hk = RegKey::predef(HKEY_LOCAL_MACHINE);
    ["SOFTWARE\\Microsoft", "SOFTWARE\\WOW6432Node\\Microsoft"]
        .iter()
        .find_map(|r| hk.open_subkey(format!("{r}\\Windows\\CurrentVersion\\Uninstall\\Steam App {app}")).ok()?.get_value::<String, _>("DisplayIcon").ok())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}
/// Riot's games all start through one client, but it keeps each game's icon in a folder of its own.
fn riot_icon(base: &Path, g: &Game) -> Option<PathBuf> {
    if g.src != "Riot" || g.launch.is_empty() {
        return None;
    }
    let n = format!("{}.live", g.launch);
    Some(base.join("Riot Games\\Metadata").join(&n).join(format!("{n}.ico"))).filter(|p| p.is_file())
}
/// Older versions saved the Riot Client's icon for these games. Throws those copies away, once.
pub fn renew(cache: &Path, games: &[Game]) {
    let done = cache.join("riot.new");
    if done.exists() {
        return;
    }
    for g in games.iter().filter(|g| g.src == "Riot") {
        let _ = fs::remove_file(file(cache, 'i', hash(&g.id)));
    }
    let _ = fs::create_dir_all(cache);
    let _ = fs::write(done, "");
}
/// The game's own program, or the biggest one in its folder.
fn exe(g: &Game) -> Option<PathBuf> {
    let e = PathBuf::from(&g.exe);
    // the client would give every Riot game the same picture
    if e.is_file() && g.src != "Riot" {
        return Some(e);
    }
    let l = fs::read_dir(Path::new(&g.dir)).ok().filter(|_| !g.dir.is_empty())?;
    l.flatten().filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).max_by_key(|f| f.metadata().map(|m| m.len()).unwrap_or(0)).map(|f| f.path())
}

/// The colour a picture is remembered by, made bright enough to read on a dark page. Nothing when it's all grey.
fn tint(p: &Pix) -> Option<String> {
    let mut bins = [(0.0f64, [0.0f64; 3]); 24];
    let mut n = 0.0;
    for c in p.d.chunks_exact(4).step_by((p.w * p.h / 20_000).max(1)).filter(|c| c[3] > 128) {
        let [b, g, r] = [c[0], c[1], c[2]].map(|v| v as f64 / 255.0);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let (d, sat) = (hi - lo, if hi > 0.0 { (hi - lo) / hi } else { 0.0 });
        n += 1.0;
        if d < 0.12 || hi < 0.2 {
            continue;
        }
        let h = if hi == r { ((g - b) / d).rem_euclid(6.0) } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        let w = sat * sat * hi;
        let x = &mut bins[((h * 4.0) as usize).min(23)];
        x.0 += w;
        x.1.iter_mut().zip([r, g, b]).for_each(|(a, v)| *a += v * w);
    }
    // neighbours count too, or a colour between two steps would lose
    let i = (0..24).max_by(|a, b| { let s = |i: usize| bins[i].0 + (bins[(i + 1) % 24].0 + bins[(i + 23) % 24].0) * 0.5; s(*a).total_cmp(&s(*b)) })?;
    let (w, sum) = bins[i];
    if n == 0.0 || w / n < 0.012 {
        return None;
    }
    let c = sum.map(|v| v / w);
    let grey = c.iter().sum::<f64>() / 3.0;
    let mut c = c.map(|v| (grey + (v - grey) * 1.15).clamp(0.0, 1.0));
    let light = |c: &[f64; 3]| { let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }); l[0] * 0.2126 + l[1] * 0.7152 + l[2] * 0.0722 };
    for _ in 0..40 {
        if light(&c) >= 0.42 {
            break;
        }
        c = c.map(|v| v + (1.0 - v) * 0.06);
    }
    Some(format!("#{}", c.map(|v| format!("{:02x}", (v * 255.0).round() as u8)).concat()))
}
/// The colour of a picture on the web. An error means it's worth another try later.
pub fn hue(url: &str, cache: &Path) -> Result<Option<String>, String> {
    let Some(b) = crate::online::picture(url)? else { return Ok(None) };
    let _ = fs::create_dir_all(cache);
    let tmp = cache.join("hue.get");
    fs::write(&tmp, b).map_err(|e| e.to_string())?;
    let r = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).and_then(|f| read(&f, &tmp))
    };
    let _ = fs::remove_file(&tmp);
    Ok(r.ok().and_then(|p| tint(&p)))
}

pub fn file(cache: &Path, kind: char, key: u32) -> PathBuf {
    cache.join(format!("{kind}{key}.png"))
}

/// A picture from the web. One that isn't there is asked for once a month at most.
unsafe fn fetched(f: &IWICImagingFactory, to: &Path, get: impl Fn() -> Result<Option<Vec<u8>>, String>) -> Option<Pix> {
    let none = to.with_extension("none");
    if none.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 30 * 86400)) {
        return None;
    }
    let Some(b) = get().ok()? else {
        let _ = fs::write(&none, "");
        return None;
    };
    let tmp = to.with_extension("get");
    fs::write(&tmp, b).ok()?;
    let r = read(f, &tmp).ok();
    let _ = fs::remove_file(&tmp);
    r
}
/// The middle of a cover. Tall ones lose more at the bottom, faces and names tend to be higher up.
fn square(p: Pix) -> Pix {
    let n = p.w.min(p.h);
    let (x, y) = ((p.w - n) / 2, (p.h - n) / 3);
    Pix { w: n, h: n, d: (y..y + n).flat_map(|r| p.d[(r * p.w + x) * 4..(r * p.w + x + n) * 4].iter().copied()).collect() }
}

fn make(f: &IWICImagingFactory, g: &Game, kind: char, online: bool, cache: &Path) -> bool {
    let to = file(cache, kind, hash(&g.id));
    if to.exists() {
        return true;
    }
    let pic = unsafe {
        if kind == 'i' {
            let own = || exe(g).filter(|_| g.installed && g.src != "Steam").and_then(|e| program(f, &e).ok());
            let sharp = || steam_icon(g.steam_id).and_then(|p| read(f, &p).ok());
            let cover = || g.info.as_ref().map(|i| if i.cover.is_empty() { &i.hero } else { &i.cover }).filter(|u| online && u.starts_with("https://")).and_then(|u| fetched(f, &to, || crate::online::picture(u))).map(square);
            let riot = || riot_icon(Path::new(&std::env::var_os("ProgramData")?), g).and_then(|p| read(f, &p).ok());
            riot().or_else(own).or_else(sharp).or_else(|| steam_file(g.steam_id, false).and_then(|p| read(f, &p).ok())).or_else(cover)
        } else {
            steam_file(g.steam_id, true).and_then(|p| read(f, &p).ok()).or_else(|| {
                if !online || g.steam_id == 0 {
                    return None;
                }
                fetched(f, &to, || crate::online::logo(g.steam_id))
            })
        }
    };
    let Some(mut pic) = pic.and_then(trim) else { return false };
    if kind == 'l' {
        lighten(&mut pic);
    }
    let tmp = to.with_extension("tmp");
    let ok = unsafe { write(f, &pic, if kind == 'i' { (128, 128) } else { (360, 200) }, &tmp) }.is_ok() && fs::rename(&tmp, &to).is_ok();
    if !ok {
        let _ = fs::remove_file(tmp);
    }
    ok
}

/// The same as `collect` with a few hands. `tell` hears about the ones that are ready now and then.
pub fn gather(games: &[Game], kind: char, online: bool, cache: &Path, stop: impl Fn() -> bool + Sync, tell: impl Fn(Marks) + Sync) {
    let all = std::sync::Mutex::new(Marks { kind: kind.to_string(), ..Default::default() });
    let next = std::sync::atomic::AtomicUsize::new(0);
    let parts: Vec<&[Game]> = games.chunks(12).collect();
    std::thread::scope(|t| {
        for _ in 0..3 {
            t.spawn(|| {
                while let Some(p) = parts.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) {
                    let m = collect(p, kind, online, cache, &stop);
                    let mut a = all.lock().unwrap();
                    a.have.extend(m.have);
                    tell(a.clone());
                }
            });
        }
    })
}

/// Makes what is missing and says who has what. `stop` ends it early, when a game starts for example.
pub fn collect(games: &[Game], kind: char, online: bool, cache: &Path, stop: impl Fn() -> bool) -> Marks {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _ = fs::create_dir_all(cache);
    let Ok(f) = (unsafe { CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }) else { return Marks::default() };
    let mut have = HashSet::new();
    for g in games {
        let there = file(cache, kind, hash(&g.id)).exists();
        if there || !stop() && make(&f, g, kind, online, cache) {
            have.insert(hash(&g.id));
        }
    }
    Marks { kind: kind.to_string(), have }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_logos_can_be_read() {
        let fill = |c: [u8; 4]| Pix { w: 8, h: 8, d: c.repeat(64) };
        let go = |c| { let mut p = fill(c); lighten(&mut p); [p.d[0], p.d[1], p.d[2]] };
        assert_eq!(go([10, 10, 10, 255]), [245, 245, 245]);
        let blue = go([120, 30, 10, 255]);
        assert!(blue[0] > blue[2] && blue[1] > 120, "{blue:?}");
        assert_eq!(go([0, 200, 255, 255]), [0, 200, 255]);
    }

    fn dot(a: u8, v: u8) -> [u8; 4] {
        [v, v, v, a]
    }

    #[test]
    fn empty_borders_go() {
        let mut d = vec![0u8; 5 * 4 * 4];
        d[(5 + 2) * 4..(5 + 2) * 4 + 4].copy_from_slice(&dot(255, 9));
        d[(10 + 3) * 4..(10 + 3) * 4 + 4].copy_from_slice(&dot(255, 7));
        let p = trim(Pix { w: 5, h: 4, d }).unwrap();
        assert_eq!((p.w, p.h, p.d[0], p.d[15]), (2, 2, 9, 255));
        assert!(trim(Pix { w: 2, h: 1, d: vec![0; 8] }).is_none());
    }

    #[test]
    fn only_black_writing_turns_white() {
        let mut black = Pix { w: 1, h: 1, d: dot(255, 0).to_vec() };
        let mut blue = Pix { w: 1, h: 1, d: vec![120, 0, 0, 255] };
        lighten(&mut black);
        lighten(&mut blue);
        assert_eq!(black.d, dot(255, 255).to_vec());
        assert!(blue.d[0] > blue.d[2] + 40 && blue.d[3] == 255, "{:?}", blue.d);
    }

    #[test]
    fn riot_games_have_their_own_icon() {
        let d = std::env::temp_dir().join(format!("phoenix-riot-{}", std::process::id()));
        let at = d.join("Riot Games\\Metadata\\valorant.live");
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join("valorant.live.ico"), "x").unwrap();
        let g = |src: &str, launch: &str| Game { id: format!("riot:{launch}"), src: src.into(), launch: launch.into(), exe: format!("{}\\explorer.exe", std::env::var("WINDIR").unwrap()), ..Default::default() };
        assert!(riot_icon(&d, &g("Riot", "valorant")).is_some());
        assert!(riot_icon(&d, &g("Riot", "lion")).is_none() && riot_icon(&d, &g("Steam", "valorant")).is_none());
        // the client itself never stands in for a game
        assert!(exe(&g("Riot", "lion")).is_none());
        let (old, other) = (file(&d, 'i', hash("riot:valorant")), file(&d, 'i', hash("steam:1")));
        let all = [g("Riot", "valorant"), Game { id: "steam:1".into(), src: "Steam".into(), ..Default::default() }];
        for _ in 0..2 {
            fs::write(&old, "").unwrap();
            fs::write(&other, "").unwrap();
            renew(&d, &all);
        }
        // only the first time, and only Riot's
        assert!(old.exists() && other.exists());
        fs::remove_file(d.join("riot.new")).unwrap();
        renew(&d, &all);
        assert!(!old.exists() && other.exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_program_has_an_icon() {
        let d = std::env::temp_dir().join(format!("phoenix-mark-{}", std::process::id()));
        let g = Game { id: "own:x".into(), src: "Your own".into(), installed: true, exe: format!("{}\\explorer.exe", std::env::var("WINDIR").unwrap()), ..Default::default() };
        let m = std::thread::scope(|t| t.spawn(|| collect(&[g], 'i', false, &d, || false)).join().unwrap());
        let png = fs::read(file(&d, 'i', hash("own:x"))).unwrap();
        assert!(m.have.contains(&hash("own:x")) && png.starts_with(&[0x89, b'P', b'N', b'G']));
        let _ = fs::remove_dir_all(&d);
    }
}

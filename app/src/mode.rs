//! Game modes: HDR, the sound device and programs in the way, set for one game and put back after it.
use crate::clock::{inside, path_of, Procs};
use serde::{Deserialize, Serialize};
use shared::{Mode, ModeInfo};
use std::time::Duration;
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, PCWSTR, HSTRING};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LUID};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// What was changed, so it can be put back. Saved on disk, so even a crash doesn't leave things as they were set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo {
    pub game: String,
    pub at: i64,
    pub hdr: bool,
    /// The sound device from before, and the one it was changed to
    pub sound: String,
    pub sound_to: String,
    /// Programs to open again
    pub apps: Vec<String>,
}

// ---- HDR

#[repr(C)]
struct Color2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
    encoding: i32,
    bits: u32,
    active: i32,
}
#[repr(C)]
struct SetHdr {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}
pub fn header<T>(kind: i32, s: (LUID, u32)) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: std::mem::size_of::<T>() as u32, adapterId: s.0, id: s.1 }
}
/// The main screen, the one whose corner is at 0, 0.
fn main_screen() -> Option<(LUID, u32)> {
    unsafe {
        let (mut p, mut m) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m) != 0 {
            return None;
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![std::mem::zeroed(); p as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![std::mem::zeroed(); m as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return None;
        }
        paths[..p as usize]
            .iter()
            .find(|x| {
                modes.get(x.sourceInfo.Anonymous.modeInfoIdx as usize).is_some_and(|m| {
                    m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE && {
                        let at = m.Anonymous.sourceMode.position;
                        (at.x, at.y) == (0, 0)
                    }
                })
            })
            .map(|x| (x.targetInfo.adapterId, x.targetInfo.id))
    }
}
/// Whether HDR is on. Nothing when the main screen can't do it.
pub fn hdr() -> Option<bool> {
    let s = main_screen()?;
    unsafe {
        // newer Windows tells HDR apart from other wide colours, older ones only know the one switch
        let mut c = Color2 { header: header::<Color2>(15, s), value: 0, encoding: 0, bits: 0, active: 0 };
        if DisplayConfigGetDeviceInfo(&mut c.header) == 0 {
            return (c.value & 0x18 == 0x10).then_some(c.value & 0x20 != 0);
        }
        let mut c: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = std::mem::zeroed();
        c.header = header::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, s);
        if DisplayConfigGetDeviceInfo(&mut c.header) != 0 {
            return None;
        }
        let v = c.Anonymous.value;
        (v & 0x9 == 1).then_some(v & 2 != 0)
    }
}
pub fn set_hdr(on: bool) -> bool {
    let Some(s) = main_screen() else { return false };
    unsafe {
        [16, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE].into_iter().any(|kind| {
            let c = SetHdr { header: header::<SetHdr>(kind, s), value: on as u32 };
            DisplayConfigSetDeviceInfo(&c.header) == 0
        })
    }
}

// ---- sound

/// Windows' own sound settings use this to pick a device. It isn't documented, so any failure is simply "no".
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a1(&self) -> HRESULT;
    fn a2(&self) -> HRESULT;
    fn a3(&self) -> HRESULT;
    fn a4(&self) -> HRESULT;
    fn a5(&self) -> HRESULT;
    fn a6(&self) -> HRESULT;
    fn a7(&self) -> HRESULT;
    fn a8(&self) -> HRESULT;
    fn a9(&self) -> HRESULT;
    fn a10(&self) -> HRESULT;
    fn set_default(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Runs on a thread of its own, so nothing else's use of COM gets in the way.
pub fn com<T: Send + Default>(f: impl FnOnce() -> windows::core::Result<T> + Send) -> T {
    std::thread::scope(|t| {
        t.spawn(|| unsafe {
            let on = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let r = f().unwrap_or_default();
            if on {
                CoUninitialize();
            }
            r
        })
        .join()
        .unwrap_or_default()
    })
}
unsafe fn id_of(d: &IMMDevice) -> windows::core::Result<String> {
    let p = d.GetId()?;
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as _));
    Ok(s)
}
pub fn sounds() -> Vec<(String, String)> {
    com(|| unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let l = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        for i in 0..l.GetCount()? {
            let d = l.Item(i)?;
            let name = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
            out.push((id_of(&d)?, name));
        }
        Ok(out)
    })
}
pub fn sound() -> String {
    com(|| unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        id_of(&e.GetDefaultAudioEndpoint(eRender, eMultimedia)?)
    })
}
/// Calls keep their own device, so a headset stays the one people talk through.
pub fn set_sound(id: &str) -> bool {
    com(|| unsafe {
        let p: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        p.set_default(PCWSTR(id.as_ptr()), eConsole).ok()?;
        p.set_default(PCWSTR(id.as_ptr()), eMultimedia).ok()?;
        Ok(true)
    })
}

// ---- programs

/// Closing these would close the game with them, or Windows itself.
const NEVER: [&str; 20] = ["steam.exe", "steamwebhelper.exe", "steamservice.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "eosoverlayrenderer-win64-shipping.exe", "xboxpcapp.exe", "xboxpcappft.exe", "gamingservices.exe", "gamingservicesnet.exe", "gamebar.exe", "riotclientservices.exe", "riot client.exe", "vgtray.exe", "vgc.exe", "explorer.exe", "msedgewebview2.exe", "phoenix-launcher.exe", "phoenix.exe", "dwm.exe"];
fn exe(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or("")
}
fn may_close(path: &str) -> bool {
    let win = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
    let own = std::env::current_exe().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    path.ends_with(".exe") && !inside(path, &win) && path != own && !NEVER.contains(&exe(path))
}

struct Win {
    h: HWND,
    pid: u32,
    seen: bool,
}
/// Every main window with a title, also those that only sit by the clock.
fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
        let mut t = [0u16; 64];
        let n = GetWindowTextW(h, t.as_mut_ptr(), 64);
        let t = String::from_utf16_lossy(&t[..n.max(0) as usize]);
        if n > 0 && GetWindow(h, GW_OWNER).is_null() && !["Default IME", "MSCTFIME UI"].contains(&t.as_str()) && !t.starts_with("GDI+ Window") && !t.starts_with(".NET-") {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            (*(l as *mut Vec<Win>)).push(Win { h, pid, seen: IsWindowVisible(h) != 0 });
        }
        1
    }
    let mut v: Vec<Win> = vec![];
    unsafe { EnumWindows(Some(each), &mut v as *mut _ as LPARAM) };
    v
}
/// The name a program gives itself, such as "Google Chrome".
fn called(path: &str) -> String {
    let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let own = unsafe {
        let n = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
        let mut b = vec![0u8; n as usize];
        let ask = |b: &[u8], k: &str| -> Option<(*const u16, u32)> {
            let k: Vec<u16> = k.encode_utf16().chain([0]).collect();
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            (VerQueryValueW(b.as_ptr() as _, k.as_ptr(), &mut p, &mut n) != 0 && n > 0).then_some((p as *const u16, n))
        };
        (n > 0 && GetFileVersionInfoW(w.as_ptr(), 0, n, b.as_mut_ptr() as _) != 0)
            .then(|| {
                let (t, _) = ask(&b, "\\VarFileInfo\\Translation")?;
                let (p, n) = ask(&b, &format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", *t, *t.add(1)))?;
                Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n as usize)).trim_matches(['\0', ' ']).to_string())
            })
            .flatten()
    };
    own.filter(|t| !t.is_empty()).unwrap_or_else(|| {
        let s = exe(path).trim_end_matches(".exe");
        s[..1].to_uppercase() + &s[1..]
    })
}

/// What a game mode could change on this PC right now.
pub fn info(games: &[String]) -> ModeInfo {
    let l = windows();
    let mut apps: Vec<(bool, String, String)> = vec![];
    for w in &l {
        let p = path_of(w.pid);
        if !may_close(&p) || games.iter().any(|g| inside(&p, g)) {
            continue;
        }
        match apps.iter_mut().find(|a| a.1 == exe(&p)) {
            Some(a) => a.0 |= w.seen,
            None => apps.push((w.seen, exe(&p).to_string(), called(&p))),
        }
    }
    apps.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.to_lowercase().cmp(&b.2.to_lowercase())));
    ModeInfo { hdr: hdr().is_some(), sounds: sounds(), apps: apps.into_iter().take(40).map(|a| (a.1, a.2)).collect() }
}

/// The quick part. What it changed goes into `u`.
pub fn begin(m: &Mode, u: &mut Undo) {
    u.hdr = m.hdr && hdr() == Some(false) && set_hdr(true);
    if !m.sound.is_empty() {
        let was = sound();
        if was != m.sound && sounds().iter().any(|s| s.0 == m.sound) && set_sound(&m.sound) {
            u.sound = was;
            u.sound_to = m.sound.clone();
        }
    }
}

/// Asks a program to close, and says how to open it again. One that still shows a window, such as a question about
/// unsaved work, is left alone.
pub fn close(name: &str) -> Option<String> {
    let mine = || Procs::default().list().into_iter().filter(|(_, p)| exe(p) == name && may_close(p)).collect::<Vec<_>>();
    let l = mine();
    let (pid, path) = l.first()?.clone();
    let again = package(pid).map(|a| format!("shell:appsFolder\\{a}")).unwrap_or(path);
    let of = |l: &[(u32, String)]| windows().into_iter().filter(|w| l.iter().any(|x| x.0 == w.pid)).collect::<Vec<_>>();
    let w = of(&l);
    let open = w.iter().any(|w| w.seen);
    for w in w.iter().filter(|w| w.seen || !open) {
        unsafe { PostMessageW(w.h, WM_CLOSE, 0, 0) };
    }
    // up to six seconds to finish by itself, and two and a half once its windows are gone
    let mut quiet = 0;
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(250));
        let l = mine();
        if l.is_empty() {
            return Some(again);
        }
        quiet = if of(&l).iter().any(|w| w.seen) { 0 } else { quiet + 1 };
        if quiet >= 10 {
            break;
        }
    }
    if quiet == 0 {
        return None;
    }
    let mut done = false;
    for (pid, _) in mine() {
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                done |= TerminateProcess(h, 0) != 0;
                CloseHandle(h);
            }
        }
    }
    done.then_some(again)
}
/// Store apps can only be opened by this name.
fn package(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut b, mut n) = ([0u16; 256], 256);
        let r = GetApplicationUserModelId(h, &mut n, b.as_mut_ptr());
        CloseHandle(h);
        (r == 0 && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
    }
}

/// Puts back what is still the way the mode left it. What the player changed since then stays.
pub fn end(u: &Undo) {
    if u.hdr && hdr() == Some(true) {
        set_hdr(false);
    }
    if !u.sound.is_empty() && sound() == u.sound_to {
        set_sound(&u.sound);
    }
    let on = Procs::default().list();
    for a in &u.apps {
        if a.starts_with("shell:") || !on.iter().any(|x| x.1 == *a) {
            // quietly, without coming to the front
            let _ = crate::pc::open_as(a, "", "", SW_SHOWMINNOACTIVE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_what_must_not_be_closed() {
        assert!(may_close("d:\\apps\\discord\\discord.exe"));
        for p in ["c:\\windows\\explorer.exe", "c:\\windows\\system32\\svchost.exe", "d:\\steam\\steam.exe", "", "c:\\x.txt"] {
            assert!(!may_close(p), "{p}");
        }
        assert!(close("steam.exe").is_none() && close("no-such-program.exe").is_none());
    }

    /// Reads this PC and sets things only to what they already are.
    #[test]
    fn reads_the_pc_and_changes_nothing() {
        let (h, s, i) = (hdr(), sound(), info(&[]));
        println!("hdr {h:?}, {} sound devices, {} programs", i.sounds.len(), i.apps.len());
        assert_eq!(i.hdr, h.is_some());
        assert!(i.sounds.iter().all(|x| !x.0.is_empty() && !x.1.is_empty()));
        if !s.is_empty() {
            assert!(i.sounds.iter().any(|x| x.0 == s) && set_sound(&s) && sound() == s);
        }
        let mut u = Undo::default();
        begin(&Mode { hdr: h == Some(true), sound: s.clone(), ..Default::default() }, &mut u);
        assert_eq!(u, Undo::default());
        end(&u);
        assert_eq!((hdr(), sound()), (h, s));
    }
}

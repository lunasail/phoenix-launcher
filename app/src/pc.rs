//! Facts about this PC, and small Windows helpers.
use shared::Pc;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, CryptProtectData, CryptUnprotectData, BCRYPT_USE_SYSTEM_PREFERRED_RNG, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
use winreg::{enums::*, RegKey};

pub fn reg(path: &str, name: &str) -> String {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path).and_then(|k| k.get_value::<String, _>(name)).unwrap_or_default().trim().to_string()
}

pub fn read() -> Pc {
    let ram = unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        GlobalMemoryStatusEx(&mut m);
        (m.ullTotalPhys as f64 / 1_073_741_824.0).round() as u32
    };
    // the strongest card is the one with the most memory, laptops list two
    let class = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let gpu = (0..8)
        .filter_map(|i| {
            let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!("{class}\\{i:04}")).ok()?;
            let name: String = k.get_value("DriverDesc").ok()?;
            Some((k.get_value::<u64, _>("HardwareInformation.qwMemorySize").unwrap_or(0), name))
        })
        .max_by_key(|x| x.0)
        .map(|x| x.1)
        .unwrap_or_default();
    let nt = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let build: u32 = reg(nt, "CurrentBuild").parse().unwrap_or(0);
    Pc { cpu: reg("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString"), gpu, ram_gb: ram, os: if build >= 22000 { "Windows 11".into() } else { "Windows 10".into() } }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Opens a program or a store link the way Explorer would.
pub fn open(target: &str, args: &str, dir: &str) -> Result<(), String> {
    open_as(target, args, dir, 1)
}
pub fn open_as(target: &str, args: &str, dir: &str, how: i32) -> Result<(), String> {
    run("open", target, args, dir, how)
}
/// Windows asks the player before this one starts.
pub fn open_admin(target: &str, args: &str) -> Result<(), String> {
    run("runas", target, args, "", 0)
}
fn run(verb: &str, target: &str, args: &str, dir: &str, how: i32) -> Result<(), String> {
    let (verb, t, a, d) = (wide(verb), wide(target), wide(args), wide(dir));
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), t.as_ptr(), if args.is_empty() { std::ptr::null() } else { a.as_ptr() }, if dir.is_empty() { std::ptr::null() } else { d.as_ptr() }, how) } as usize;
    match r {
        33.. => Ok(()),
        2 | 3 => Err("Windows couldn't find the game's file.".into()),
        31 => Err("The store app for this game isn't installed.".into()),
        5 => Err("Windows didn't allow it to start.".into()),
        n => Err(format!("Windows couldn't start it (code {n}).")),
    }
}

/// Seconds since a key or the mouse was touched.
pub fn quiet_for() -> f64 {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut l = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut l) == 0 { 0.0 } else { GetTickCount().wrapping_sub(l.dwTime) as f64 / 1000.0 } }
}

pub fn random() -> Option<[u8; 32]> {
    let mut b = [0u8; 32];
    (unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } == 0).then_some(b)
}

/// Encrypts with a secret only this Windows user has.
pub fn lock(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, true)
}
pub fn unlock(b: &[u8]) -> Option<Vec<u8>> {
    crypt(b, false)
}
fn crypt(b: &[u8], lock: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    unsafe {
        let ok = if lock {
            CryptProtectData(&from, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        };
        if ok == 0 || to.pbData.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData as _);
        Some(out)
    }
}

/// Start with Windows, only ever called when the player flips the switch.
pub fn set_boot(on: bool) {
    let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") else { return };
    if on {
        if let Ok(e) = std::env::current_exe() {
            let _ = k.set_value("Phoenix Launcher", &format!("\"{}\" --quiet", e.display()));
        }
    } else {
        let _ = k.delete_value("Phoenix Launcher");
    }
}

/// Makes this thread step back for everything else, disk reads included.
pub fn background(on: bool) {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN, THREAD_MODE_BACKGROUND_END};
    unsafe { SetThreadPriority(GetCurrentThread(), if on { THREAD_MODE_BACKGROUND_BEGIN } else { THREAD_MODE_BACKGROUND_END }) };
}

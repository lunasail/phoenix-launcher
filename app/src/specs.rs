//! What this PC is made of, sorted by part. Read only when the settings ask for it.
use crate::{mode, pc};
use shared::Spec;
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, GetSystemFirmwareTable, RelationProcessorCore};
use windows_sys::Win32::System::Threading::GetActiveProcessorCount;
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

const CARDS: &str = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
const NT: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
const BIOS: &str = "HARDWARE\\DESCRIPTION\\System\\BIOS";

fn num(path: &str, name: &str) -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path).and_then(|k| k.get_value::<u32, _>(name)).unwrap_or(0)
}
fn text(w: &[u16]) -> String {
    String::from_utf16_lossy(&w[..w.iter().position(|c| *c == 0).unwrap_or(w.len())]).trim().to_string()
}
/// Leaves out what is empty.
fn spec(kind: &str, name: String, facts: Vec<(&str, String)>) -> Option<Spec> {
    (!name.is_empty()).then(|| Spec { kind: kind.into(), name, facts: facts.into_iter().filter(|f| !f.1.is_empty()).map(|(a, b)| (a.to_string(), b)).collect(), full: None })
}
/// Names without the marks that only lawyers read.
fn neat(s: &str) -> String {
    let s = s.replace("(R)", "").replace("(TM)", "").replace("(tm)", "").replace(" CPU", "");
    s.split(" @ ").next().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cores() -> u32 {
    unsafe {
        let mut n = 0u32;
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut n);
        // whole numbers of eight bytes, so the records in it are aligned
        let mut b = vec![0u64; n as usize / 8 + 1];
        if n == 0 || GetLogicalProcessorInformationEx(RelationProcessorCore, b.as_mut_ptr() as _, &mut n) == 0 {
            return 0;
        }
        let bytes = std::slice::from_raw_parts(b.as_ptr() as *const u8, n as usize);
        let (mut at, mut count) = (0, 0);
        while let Some(s) = bytes.get(at + 4..at + 8) {
            let size = u32::from_ne_bytes(s.try_into().unwrap()) as usize;
            if size < 8 {
                break;
            }
            count += 1;
            at += size;
        }
        count
    }
}
fn cpu() -> Option<Spec> {
    let k = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";
    let (c, t, mhz) = (cores(), unsafe { GetActiveProcessorCount(0xffff) }, num(k, "~MHz"));
    spec("cpu", neat(&pc::reg(k, "ProcessorNameString")), vec![("Cores", if c > 0 { c.to_string() } else { String::new() }), ("Threads", if t > 0 { t.to_string() } else { String::new() }), ("Base speed", if mhz > 0 { format!("{:.1} GHz", mhz as f64 / 1000.0) } else { String::new() })])
}

/// NVIDIA's own number for a driver hides in the last five digits of Windows' one.
fn driver(name: &str, v: &str) -> String {
    let d: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
    if name.contains("NVIDIA") && d.len() >= 5 {
        let l = &d[d.len() - 5..];
        return format!("{}.{}", &l[..3], &l[3..]);
    }
    v.into()
}
fn cards() -> Vec<Spec> {
    let mut l: Vec<(u64, Spec)> = (0..8)
        .filter_map(|i| {
            let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!("{CARDS}\\{i:04}")).ok()?;
            let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            // cards for remote desktops and virtual screens have no memory
            let mem = k.get_value::<u64, _>("HardwareInformation.qwMemorySize").ok().filter(|m| *m > 0)?;
            let name = s("DriverDesc");
            // written as month-day-year
            let on = s("DriverDate");
            let p: Vec<i64> = on.split('-').filter_map(|x| x.parse().ok()).collect();
            let on = if let [m @ 1..=12, _, y] = p[..] { format!("{} {y}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1]) } else { String::new() };
            Some((mem, spec("gpu", neat(&name), vec![("Memory", format!("{} GB", (mem as f64 / 1_073_741_824.0).round().max(1.0))), ("Driver", driver(&name, &s("DriverVersion"))), ("Driver from", on)])?))
        })
        .collect();
    l.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    l.into_iter().map(|x| x.1).filter(|s| seen.insert(s.name.clone())).collect()
}

/// The driver of the main card, as its maker counts them.
pub fn driver_now() -> String {
    cards().first().and_then(|s| s.facts.iter().find(|f| f.0 == "Driver").map(|f| f.1.clone())).unwrap_or_default()
}

/// The sticks in the board's own list: megabytes, kind and speed of each.
fn sticks(t: &[u8]) -> Vec<(u32, &'static str, u32)> {
    let (mut at, mut out) = (0, vec![]);
    while let Some(h) = t.get(at..at + 4) {
        let (kind, len) = (h[0], h[1] as usize);
        let Some(r) = t.get(at..at + len).filter(|_| len >= 4) else { break };
        let word = |i: usize| r.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).unwrap_or(0);
        if kind == 17 {
            let mb = match word(0x0c) {
                0 | 0xffff => 0,
                0x7fff => r.get(0x1c..0x20).map(|b| u32::from_le_bytes(b.try_into().unwrap()) & 0x7fff_ffff).unwrap_or(0),
                w if w & 0x8000 > 0 => (w & 0x7fff) / 1024,
                w => w,
            };
            let ddr = match r.get(0x12) { Some(0x18) => "DDR3", Some(0x1a) => "DDR4", Some(0x1e) => "LPDDR4", Some(0x22) => "DDR5", Some(0x23) => "LPDDR5", _ => "" };
            if mb > 0 {
                // what it runs at now, else what it could do
                out.push((mb, ddr, if word(0x20) > 0 { word(0x20) } else { word(0x15) }));
            }
        }
        if kind == 127 {
            break;
        }
        // names follow the record, and two zeros end them
        at += len;
        while t.get(at..at + 2).is_some_and(|b| b != [0, 0]) {
            at += 1;
        }
        at += 2;
    }
    out
}
fn ram(gb: u32) -> Option<Spec> {
    let t = unsafe {
        let n = GetSystemFirmwareTable(0x5253_4d42, 0, std::ptr::null_mut(), 0);
        let mut b = vec![0u8; n as usize];
        let got = GetSystemFirmwareTable(0x5253_4d42, 0, b.as_mut_ptr() as _, n) as usize;
        b.truncate(got);
        b
    };
    let l = sticks(t.get(8..).unwrap_or(&[]));
    let same = l.iter().all(|s| s.0 == l[0].0);
    let size = |mb: u32| format!("{} GB", mb / 1024);
    let made = match l.len() {
        0 => String::new(),
        n if same => format!("{n} × {}", size(l[0].0)),
        _ => l.iter().map(|s| size(s.0)).collect::<Vec<_>>().join(" + "),
    };
    let kind = l.first().map(|s| s.1).unwrap_or("");
    spec("ram", format!("{gb} GB {kind}").trim().into(), vec![("Sticks", made), ("Speed", l.iter().map(|s| s.2).filter(|s| *s > 0).min().map(|s| format!("{s} MT/s")).unwrap_or_default())])
}

fn screens() -> Vec<Spec> {
    unsafe {
        let (mut p, mut m) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p, &mut m) != 0 {
            return vec![];
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![std::mem::zeroed(); p as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![std::mem::zeroed(); m as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut p, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
            return vec![];
        }
        let mut l: Vec<(bool, Spec)> = paths[..p as usize]
            .iter()
            .filter_map(|x| {
                let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
                t.header = mode::header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, (x.targetInfo.adapterId, x.targetInfo.id));
                let mut s: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
                s.header = mode::header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, (x.sourceInfo.adapterId, x.sourceInfo.id));
                DisplayConfigGetDeviceInfo(&mut t.header);
                if DisplayConfigGetDeviceInfo(&mut s.header) != 0 {
                    return None;
                }
                let mut d: DEVMODEW = std::mem::zeroed();
                d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                if EnumDisplaySettingsW(s.viewGdiDeviceName.as_ptr(), ENUM_CURRENT_SETTINGS, &mut d) == 0 {
                    return None;
                }
                let at = d.Anonymous1.Anonymous2.dmPosition;
                let main = (at.x, at.y) == (0, 0);
                let name = text(&t.monitorFriendlyDeviceName);
                let hdr = if main { mode::hdr().map(|on| if on { "On" } else { "Off" }).unwrap_or("Not supported") } else { "" };
                // Windows rounds 59.94 down
                let hz = if d.dmDisplayFrequency == 59 { 60 } else { d.dmDisplayFrequency };
                Some((main, spec("screen", if name.is_empty() { "Built-in screen".into() } else { name }, vec![("Size", format!("{} × {}", d.dmPelsWidth, d.dmPelsHeight)), ("Refresh rate", if hz > 1 { format!("{hz} Hz") } else { String::new() }), ("HDR", hdr.into())])?))
            })
            .collect();
        l.sort_by_key(|x| !x.0);
        l.into_iter().map(|x| x.1).collect()
    }
}

fn size(b: u64) -> String {
    let gb = b as f64 / 1_073_741_824.0;
    if gb >= 1000.0 { format!("{:.1} TB", gb / 1024.0) } else { format!("{gb:.0} GB") }
}
fn drives() -> Vec<Spec> {
    let on = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| on >> i & 1 == 1)
        .filter_map(|i| unsafe {
            let c = (b'A' + i) as char;
            let root: Vec<u16> = format!("{c}:\\").encode_utf16().chain([0]).collect();
            // 3 is a drive that stays in the PC
            if GetDriveTypeW(root.as_ptr()) != 3 {
                return None;
            }
            let (mut free, mut all) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut all, std::ptr::null_mut()) == 0 || all == 0 {
                return None;
            }
            let mut name = [0u16; 64];
            GetVolumeInformationW(root.as_ptr(), name.as_mut_ptr(), 64, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0);
            let name = text(&name);
            let mut s = spec("disk", if name.is_empty() { format!("Drive {c}") } else { format!("{name} ({c}:)") }, vec![("Free", size(free)), ("Of", size(all))])?;
            s.full = Some(1.0 - free as f32 / all as f32);
            Some(s)
        })
        .collect()
}

fn board() -> Option<Spec> {
    let (by, name) = (pc::reg(BIOS, "BaseBoardManufacturer"), pc::reg(BIOS, "BaseBoardProduct"));
    // "ASUSTeK COMPUTER INC." is longer than the name of the board
    let by = by.split(|c: char| c == ' ' || c == ',').next().unwrap_or("").to_string();
    let name = if name.to_lowercase().starts_with(&by.to_lowercase()) { name } else { format!("{by} {name}").trim().to_string() };
    spec("board", name, vec![("BIOS", pc::reg(BIOS, "BIOSVersion")), ("BIOS from", pc::reg(BIOS, "BIOSReleaseDate").rsplit('/').next().unwrap_or("").into())])
}
fn windows() -> Option<Spec> {
    let build = pc::reg(NT, "CurrentBuild");
    // Windows 11 still calls itself 10 in here
    let name = pc::reg(NT, "ProductName");
    let name = if build.parse::<u32>().unwrap_or(0) >= 22000 { name.replace("Windows 10", "Windows 11") } else { name };
    spec("win", name, vec![("Version", pc::reg(NT, "DisplayVersion")), ("Build", format!("{build}.{}", num(NT, "UBR")))])
}

#[tauri::command(async)]
pub fn specs(st: tauri::State<crate::Store>) -> Vec<Spec> {
    let mut l: Vec<Spec> = cpu().into_iter().collect();
    l.extend(cards());
    l.extend(ram(st.pc.ram_gb));
    l.extend(screens());
    l.extend(drives());
    l.extend(board());
    l.extend(windows());
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_sticks() {
        let mut r = vec![0u8; 0x22];
        (r[0], r[1], r[0x12]) = (17, 0x22, 0x22);
        r[0x0c..0x0e].copy_from_slice(&16384u16.to_le_bytes());
        r[0x15..0x17].copy_from_slice(&4800u16.to_le_bytes());
        r[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        let mut empty = r.clone();
        empty[0x0c..0x0e].copy_from_slice(&[0, 0]);
        // one with names after it, an empty slot, a big one told the newer way, and the end
        let mut big = r.clone();
        big[0x0c..0x0e].copy_from_slice(&0x7fffu16.to_le_bytes());
        big[0x1c..0x20].copy_from_slice(&49152u32.to_le_bytes());
        let t = [&r[..], b"DIMM 0\0Maker\0\0", &empty, &[0, 0], &big, &[0, 0], &[127, 4, 0, 0, 0, 0]].concat();
        assert_eq!(sticks(&t), [(16384, "DDR5", 6000), (49152, "DDR5", 6000)]);
        // a list that ends too early is no reason to crash
        for n in 0..t.len() {
            sticks(&t[..n]);
        }
    }

    #[test]
    fn names_and_numbers_read_well() {
        assert_eq!(neat("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(driver("NVIDIA GeForce RTX 4080", "32.0.15.6636"), "566.36");
        assert_eq!(driver("AMD Radeon", "31.0.24002.92"), "31.0.24002.92");
        assert_eq!((size(500 << 30), size(2048 << 30)), ("500 GB".into(), "2.0 TB".into()));
    }

    #[test]
    fn this_pc_has_its_parts() {
        let (c, w) = (cpu().unwrap(), windows().unwrap());
        assert!(c.facts.len() == 3 && !drives().is_empty() && w.name.starts_with("Windows"), "{c:?} {w:?}");
    }
}

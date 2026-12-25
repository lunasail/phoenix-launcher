//! The play clock: which game is running, and whether the time counts.
use std::collections::HashMap;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// Pure counting rules, kept apart from Windows so they can be tested.
#[derive(Default, Debug, Clone)]
pub struct Clock {
    pub secs: f64,
    pub idle: bool,
    /// Seconds counted since the last input. Taken back when the pause starts.
    quiet: f64,
}
impl Clock {
    /// One that has counted before.
    pub fn from(secs: u64) -> Self {
        Self { secs: secs as f64, ..Default::default() }
    }
    /// `limit` is in seconds, None never pauses. Returns the state to show.
    pub fn tick(&mut self, dt: f64, front: bool, idle_for: f64, limit: Option<f64>) -> &'static str {
        if idle_for < 1.5 {
            self.quiet = 0.0;
            self.idle = false;
        }
        if let Some(l) = limit {
            if idle_for >= l {
                if !self.idle {
                    self.idle = true;
                    self.secs = (self.secs - self.quiet).max(0.0);
                    self.quiet = 0.0;
                }
                return "idle";
            }
        }
        self.idle = false;
        if !front {
            return "away";
        }
        self.secs += dt;
        self.quiet += dt;
        "on"
    }
}

/// Helpers that sit in game folders but aren't the game.
fn helper(exe: &str) -> bool {
    let n = exe.rsplit('\\').next().unwrap_or("");
    ["crash", "unins", "redist", "setup", "easyanticheat", "beservice", "webhelper", "cefprocess", "reporter", "eossdk", "steamerrorreporter"].iter().any(|w| n.contains(w))
}

#[derive(Default)]
pub struct Procs {
    paths: HashMap<u32, String>,
    pad: [u32; 4],
    pad_at: u32,
}
impl Procs {
    /// Every running program as (pid, lower-case path). Paths are only looked up once per program.
    pub fn list(&mut self) -> Vec<(u32, String)> {
        let mut pids = vec![];
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap as isize == -1 {
                return vec![];
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                pids.push(e.th32ProcessID);
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
        self.paths.retain(|p, _| pids.contains(p));
        for p in pids {
            self.paths.entry(p).or_insert_with(|| path_of(p));
        }
        self.paths.iter().filter(|(_, s)| !s.is_empty() && !helper(s)).map(|(p, s)| (*p, s.clone())).collect()
    }
    /// Seconds since the last key, mouse move or controller input.
    pub fn idle_for(&mut self, pad: bool) -> f64 {
        unsafe {
            let now = GetTickCount();
            let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
            let mut last = if GetLastInputInfo(&mut li) != 0 { now.wrapping_sub(li.dwTime) } else { 0 };
            if pad {
                for i in 0..4 {
                    let mut s: XINPUT_STATE = std::mem::zeroed();
                    if XInputGetState(i as u32, &mut s) == 0 && s.dwPacketNumber != self.pad[i] {
                        self.pad[i] = s.dwPacketNumber;
                        self.pad_at = now;
                    }
                }
                if self.pad_at != 0 {
                    last = last.min(now.wrapping_sub(self.pad_at));
                }
            }
            last as f64 / 1000.0
        }
    }
}

pub fn path_of(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..n as usize]).to_lowercase() }
    }
}

pub fn front_pid() -> u32 {
    unsafe {
        let mut p = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut p);
        p
    }
}

/// True when `path` is inside `dir` (both lower case).
pub fn inside(path: &str, dir: &str) -> bool {
    let d = dir.trim_end_matches('\\');
    d.len() > 3 && path.len() > d.len() && path.starts_with(d) && path.as_bytes()[d.len()] == b'\\'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_in_front() {
        let mut c = Clock::default();
        for _ in 0..60 {
            assert_eq!(c.tick(1.0, true, 0.0, Some(300.0)), "on");
        }
        for _ in 0..30 {
            assert_eq!(c.tick(1.0, false, 0.0, Some(300.0)), "away");
        }
        assert_eq!(c.secs, 60.0);
    }

    #[test]
    fn idle_time_is_taken_back() {
        let mut c = Clock::default();
        for _ in 0..100 {
            c.tick(1.0, true, 0.0, Some(180.0));
        }
        for i in 1..=400 {
            c.tick(1.0, true, i as f64, Some(180.0));
        }
        assert!(c.idle);
        assert!((c.secs - 100.0).abs() <= 2.0, "{}", c.secs);
        assert_eq!(c.tick(1.0, true, 0.0, Some(180.0)), "on");
        assert!((c.secs - 101.0).abs() <= 2.0);
    }

    #[test]
    fn never_pause_keeps_counting() {
        let mut c = Clock::default();
        for i in 0..1000 {
            c.tick(1.0, true, i as f64, None);
        }
        assert_eq!(c.secs, 1000.0);
    }

    #[test]
    fn folders_match_whole_names() {
        assert!(inside("d:\\games\\hades ii\\hades2.exe", "d:\\games\\hades ii"));
        assert!(!inside("d:\\games\\hades ii\\hades2.exe", "d:\\games\\hades"));
        assert!(!inside("d:\\x.exe", "d:\\"));
    }
}

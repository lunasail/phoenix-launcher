//! Phoenix's sounds come out of WebView2, so Windows lists them under that program's name. This puts Phoenix's own there.
use crate::mode::com;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::core::{Interface, HSTRING};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;

/// Everything started by this program, and by what it started.
fn under(me: u32, parents: &HashMap<u32, u32>) -> HashSet<u32> {
    let mine = |mut p: u32| {
        // Windows gives numbers out again, so a chain could go in circles
        for _ in 0..8 {
            match parents.get(&p) {
                Some(&up) if up == me => return true,
                Some(&up) => p = up,
                None => return false,
            }
        }
        false
    };
    parents.keys().copied().filter(|p| *p != me && mine(*p)).collect()
}
fn parents() -> HashMap<u32, u32> {
    let mut v = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap as isize == -1 {
            return v;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            v.insert(e.th32ProcessID, e.th32ParentProcessID);
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    v
}

/// Names the entries that don't have a name yet, on every speaker and headset. Says whether there were any.
fn name() -> bool {
    let mine = under(std::process::id(), &parents());
    let exe = std::env::current_exe().unwrap_or_default();
    com(|| unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let l = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut any = false;
        for i in 0..l.GetCount()? {
            let Ok(m) = l.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
            let s = m.GetSessionEnumerator()?;
            for n in 0..s.GetCount()? {
                let Ok(x) = s.GetSession(n) else { continue };
                if !x.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()).is_ok_and(|p| mine.contains(&p)) {
                    continue;
                }
                let old = x.GetDisplayName()?;
                let named = old.to_string().is_ok_and(|t| t == "Phoenix");
                CoTaskMemFree(Some(old.0 as _));
                if !named {
                    x.SetDisplayName(&HSTRING::from("Phoenix"), std::ptr::null())?;
                    x.SetIconPath(&HSTRING::from(format!("{},0", exe.display())), std::ptr::null())?;
                    any = true;
                }
            }
        }
        Ok(any)
    })
}

/// The window calls this with a sound after some silence. The entry only appears once the sound really plays.
#[tauri::command]
pub fn sounded() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        for wait in [150, 350, 700, 1500] {
            std::thread::sleep(Duration::from_millis(wait));
            if name() {
                break;
            }
        }
        BUSY.store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_own_helpers_count() {
        // 10 is Phoenix, 11 its WebView2, 12 the part that plays; 20 and 21 belong to another app, 30 and 31 go in circles
        let p = HashMap::from([(10, 1), (11, 10), (12, 11), (20, 1), (21, 20), (30, 31), (31, 30)]);
        assert_eq!(under(10, &p), HashSet::from([11, 12]));
        assert!(under(99, &p).is_empty());
    }
}

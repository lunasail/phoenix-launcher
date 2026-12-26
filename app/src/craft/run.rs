//! Which pack is being played. Minecraft runs in Java, so its path says nothing and its start line has to be looked at.
//! That line also holds the player's sign-in, so it is only searched for pack folders and never kept anywhere.
use super::{lock, prism, start, Shop};
use shared::craft::Pack;
use shared::Game;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
use windows_sys::Win32::Foundation::{CloseHandle, UNICODE_STRING};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// Minecraft's id in the library. All packs count as one game.
pub const MINE: &str = "minecraft:packs";

fn start_line(pid: u32) -> String {
    const LINE: i32 = 60;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut n = 0;
        NtQueryInformationProcess(h, LINE, std::ptr::null_mut(), 0, &mut n);
        // counted in u64 so the header inside is aligned
        let mut b = vec![0u64; (n as usize).min(1 << 20) / 8 + 1];
        let r = NtQueryInformationProcess(h, LINE, b.as_mut_ptr().cast(), (b.len() * 8) as u32, &mut n);
        CloseHandle(h);
        if r != 0 {
            return String::new();
        }
        let u = &*(b.as_ptr() as *const UNICODE_STRING);
        if u.Buffer.is_null() {
            return String::new();
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(u.Buffer, u.Length as usize / 2))
    }
}
/// The pack whose folder is named in a start line. The longest wins, because "Pack 2" also begins with "Pack".
fn named<'a>(line: &str, packs: &'a [(String, String)]) -> Option<&'a str> {
    let line = line.to_lowercase().replace('/', "\\");
    let ends = |rest: &str| rest.chars().next().is_none_or(|c| matches!(c, '"' | '\\' | ' ' | ';'));
    packs.iter().filter(|(_, d)| d.len() > 3 && line.match_indices(d.as_str()).any(|(i, _)| ends(&line[i + d.len()..]))).max_by_key(|(_, d)| d.len()).map(|(id, _)| id.as_str())
}
fn is_java(path: &str) -> bool {
    path.ends_with("\\javaw.exe") || path.ends_with("\\java.exe")
}
/// Running packs as (process, pack). `known` remembers what was looked at.
pub fn find(app: &AppHandle, list: &[(u32, String)], known: &mut HashMap<u32, Option<String>>) -> Vec<(u32, String)> {
    known.retain(|p, _| list.iter().any(|l| l.0 == *p));
    let java: Vec<u32> = list.iter().filter(|l| is_java(&l.1)).map(|l| l.0).collect();
    if java.is_empty() {
        return vec![];
    }
    let shop = app.state::<Shop>();
    java.into_iter()
        .filter_map(|pid| {
            let id = known.entry(pid).or_insert_with(|| {
                let packs: Vec<(String, String)> = lock(&shop.keep).packs.iter().map(|p| (p.id.clone(), p.dir.to_lowercase())).collect();
                named(&start_line(pid), &packs).map(String::from)
            });
            Some((pid, id.clone()?))
        })
        .collect()
}
pub fn is_running(p: &Pack) -> bool {
    let me = [(p.id.clone(), p.dir.to_lowercase())];
    crate::clock::Procs::default().list().iter().any(|l| is_java(&l.1) && named(&start_line(l.0), &me).is_some())
}
/// Since when each pack ran, and its seconds so far
pub type Times = HashMap<String, (i64, f64)>;
/// Remembers now and then how long a pack ran, so a power cut loses a minute at most.
pub fn during(app: &AppHandle, times: &Times) {
    let shop = app.state::<Shop>();
    lock(&shop.keep).ran = times.iter().map(|(id, t)| (id.clone(), t.0, t.1 as u64)).collect();
    let _ = shop.save();
}
/// Whose turn it is on the clock: the pack in front, or else the one that had it before.
pub fn turn(on: &[(u32, String)], front: u32, was: Option<String>) -> Option<String> {
    on.iter().find(|p| p.0 == front).or_else(|| on.iter().find(|p| Some(&p.1) == was.as_ref())).or(on.last()).map(|p| p.1.clone()).or(was)
}
/// Adds what was played to each pack, unless the whole run was too short to count.
pub fn keep_time(app: &AppHandle, times: Times, counts: bool) {
    let shop = app.state::<Shop>();
    {
        let mut k = lock(&shop.keep);
        k.open = None;
        k.ran.clear();
        for (id, (start, secs)) in times.into_iter().filter(|_| counts) {
            if let Some(p) = k.packs.iter_mut().find(|p| p.id == id) {
                p.own += secs as u64;
                p.last = p.last.max(start + secs as i64);
            }
        }
    }
    let _ = shop.save();
    let _ = app.emit("craft", ());
}
/// What was still running when Phoenix closed last time. It is given back when the game still runs.
pub fn left(app: &AppHandle, goes_on: bool, least: u64) -> Times {
    let times: Times = {
        let k = lock(&app.state::<Shop>().keep).clone();
        // older versions only remembered one
        k.ran.into_iter().chain(k.open).map(|(id, start, secs)| (id, (start, secs as f64))).collect()
    };
    if goes_on || times.is_empty() {
        return times;
    }
    let all: f64 = times.values().map(|t| t.1).sum();
    keep_time(app, times, all >= least as f64);
    Times::new()
}
/// Minecraft as a game in the library, once there is a pack or a launcher for it.
pub fn home_game(app: &AppHandle) -> Option<Game> {
    let shop = app.state::<Shop>();
    let (packs, past) = { let k = lock(&shop.keep); (k.packs.clone(), k.past) };
    let there = prism::found(&packs);
    if packs.is_empty() && there.is_empty() && start::launcher() == "none" {
        return None;
    }
    // hours Prism counted, whether the pack was copied or not
    let secs: u64 = packs.iter().map(|p| p.base).chain(there.iter().map(|f| f.pack.base)).sum::<u64>() + past;
    let last = packs.iter().chain(there.iter().map(|f| &f.pack)).map(|p| p.last).max().unwrap_or(0);
    let home = shop.home();
    Some(Game { id: MINE.into(), title: "Minecraft".into(), src: "Minecraft".into(), installed: true, launch: "packs".into(), store_min: secs / 60, last, dir: if home.is_dir() { home.to_string_lossy().into_owned() } else { String::new() }, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whose_turn_it_is() {
        let on = |l: &[(u32, &str)]| l.iter().map(|x| (x.0, x.1.to_string())).collect::<Vec<_>>();
        let t = |l: &[(u32, &str)], front, was: Option<&str>| turn(&on(l), front, was.map(String::from));
        assert_eq!(t(&[(1, "a"), (2, "b")], 1, Some("b")).as_deref(), Some("a"));
        assert_eq!(t(&[(1, "a"), (2, "b")], 9, Some("a")).as_deref(), Some("a"));
        assert_eq!(t(&[(2, "b")], 9, Some("a")).as_deref(), Some("b"));
        assert_eq!((t(&[], 9, Some("a")).as_deref(), t(&[], 9, None)), (Some("a"), None));
    }

    #[test]
    fn finds_the_pack_in_a_start_line() {
        let l = [("a", "c:\\packs\\sky"), ("b", "c:\\packs\\sky 2"), ("c", "c:\\packs\\other [d&d]")].map(|x| (x.0.to_string(), x.1.to_string()));
        let on = |t: &str| named(t, &l);
        assert_eq!(on("javaw.exe -Xmx4G net.Main --gameDir \"C:\\Packs\\Sky 2\" --accessToken x"), Some("b"));
        assert_eq!(on("javaw.exe --gameDir C:\\Packs\\Sky --assetsDir x"), Some("a"));
        assert_eq!(on("javaw.exe --gameDir C:/Packs/Other [D&D]"), Some("c"));
        assert_eq!((on("javaw.exe --gameDir C:\\Packs\\Skyblock"), on("")), (None, None));
    }
    #[test]
    fn reads_a_start_line() {
        assert!(start_line(std::process::id()).to_lowercase().contains("phoenix"));
    }
}

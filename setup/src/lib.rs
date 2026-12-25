//! What the installer and the uninstaller share. Everything is for the current Windows user only, so no admin rights are needed.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winreg::{enums::*, RegKey};

pub const EXE: &str = "Phoenix.exe";
pub const OLD: &str = "Phoenix.old.exe";
pub const NEW: &str = "Phoenix.new.exe";
pub const UNINSTALL: &str = "Uninstall.exe";
const LINK: &str = "Phoenix.lnk";
const RUN: &str = "Phoenix Launcher";

/// Every place on the PC that is touched.
pub struct Place {
    pub dir: PathBuf,
    pub menu: PathBuf,
    pub desk: PathBuf,
    /// Settings, hours and the tracker link
    pub data: PathBuf,
    /// What the web view keeps for speed
    pub cache: PathBuf,
    /// Goes before every registry path, empty except in tests
    root: String,
    test: bool,
}
impl Place {
    pub fn find() -> Option<Self> {
        // a test keeps everything in one folder and never meets the real Phoenix
        if let Some(t) = std::env::var_os("PHOENIX_SETUP_TEST").map(PathBuf::from) {
            let sub = |s: &str| t.join(s);
            return Some(Place { dir: sub("app"), menu: sub("menu"), desk: sub("desk"), data: sub("data"), cache: sub("cache"), root: "Software\\PhoenixSetupTest\\".into(), test: true });
        }
        let known = |id| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s.map(PathBuf::from)
        };
        let (local, roaming) = (known(&FOLDERID_LocalAppData)?, known(&FOLDERID_RoamingAppData)?);
        Some(Place { dir: local.join("Programs").join("Phoenix"), menu: known(&FOLDERID_Programs)?, desk: known(&FOLDERID_Desktop)?, data: roaming.join("com.phoenix.launcher"), cache: local.join("com.phoenix.launcher"), root: String::new(), test: false })
    }
    pub fn exe(&self) -> PathBuf {
        self.dir.join(EXE)
    }
    pub fn icon(&self) -> PathBuf {
        self.desk.join(LINK)
    }
    fn key(&self, k: &str) -> String {
        format!("{}Software\\Microsoft\\Windows\\CurrentVersion\\{k}", self.root)
    }
    pub fn version(&self) -> Option<String> {
        let v = RegKey::predef(HKEY_CURRENT_USER).open_subkey(self.key("Uninstall\\Phoenix")).ok()?.get_value("DisplayVersion").ok()?;
        self.exe().exists().then_some(v)
    }
    /// Copies of Phoenix that are open. One kept elsewhere counts too, as only one can run at a time.
    pub fn running(&self) -> Vec<u32> {
        processes().into_iter().filter(|(_, p)| ours(p, &self.dir, self.test)).map(|x| x.0).collect()
    }
}
fn ours(p: &Path, dir: &Path, test: bool) -> bool {
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    (name == "phoenix.exe" && p.parent().is_some_and(|d| low(d) == low(dir))) || (!test && name == "phoenix-launcher.exe")
}
fn processes() -> Vec<(u32, PathBuf)> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let mut b = [0u16; 1024];
                let mut n = b.len() as u32;
                if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
                    out.push((e.th32ProcessID, PathBuf::from(String::from_utf16_lossy(&b[..n as usize]))));
                }
                let _ = CloseHandle(h);
            }
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

/// Asks Phoenix to save and quit, and ends it only when it doesn't. `ask` is a Phoenix that can pass the message on.
pub fn close(p: &Place, ask: &Path) -> Result<(), String> {
    if p.running().is_empty() {
        return Ok(());
    }
    if let Ok(mut c) = std::process::Command::new(ask).arg("--quit").spawn() {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(6) && !(p.running().is_empty() && c.try_wait().is_ok_and(|x| x.is_some())) {
            std::thread::sleep(Duration::from_millis(150));
        }
        let _ = c.kill();
        let _ = c.wait();
    }
    for pid in p.running() {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                let _ = TerminateProcess(h, 0);
                WaitForSingleObject(h, 3000);
                let _ = CloseHandle(h);
            }
        }
    }
    if p.running().is_empty() { Ok(()) } else { Err("Phoenix couldn't be closed. Quit it from its icon by the taskbar clock and try again.".into()) }
}

fn shortcut(at: &Path, to: &Path) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(to))?;
        l.SetWorkingDirectory(&HSTRING::from(to.parent().unwrap_or(to)))?;
        l.SetDescription(w!("Your games, their hours and your tracker"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

/// Puts everything in place. If the new version can't go in, the one from before stays.
pub fn install(p: &Place, app: &[u8], remover: &[u8], version: &str, desktop: bool) -> Result<(), String> {
    let no = |what: &'static str| move |e: std::io::Error| format!("{what} ({e}).");
    std::fs::create_dir_all(&p.dir).map_err(no("The folder for Phoenix couldn't be made"))?;
    let (new, exe, old) = (p.dir.join(NEW), p.exe(), p.dir.join(OLD));
    std::fs::write(&new, app).map_err(no("Phoenix couldn't be copied"))?;
    if let Err(e) = close(p, &new) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    let _ = std::fs::remove_file(&old);
    let had = exe.exists();
    if had {
        std::fs::rename(&exe, &old).map_err(no("The version from before is still in use"))?;
    }
    if let Err(e) = std::fs::rename(&new, &exe) {
        if had {
            let _ = std::fs::rename(&old, &exe);
        }
        return Err(no("The new version couldn't be put in place")(e));
    }
    let _ = std::fs::remove_file(&old);
    std::fs::write(p.dir.join(UNINSTALL), remover).map_err(no("The uninstaller couldn't be copied"))?;

    let _ = std::fs::create_dir_all(&p.menu);
    shortcut(&p.menu.join(LINK), &exe).map_err(|e| format!("The Start menu entry couldn't be made ({}).", e.message()))?;
    if desktop {
        let _ = std::fs::create_dir_all(&p.desk);
        shortcut(&p.icon(), &exe).map_err(|e| format!("The desktop icon couldn't be made ({}).", e.message()))?;
    } else {
        let _ = std::fs::remove_file(p.icon());
    }
    register(p, (app.len() + remover.len()) / 1024, version).map_err(no("Windows' list of apps couldn't be updated"))
}

fn register(p: &Place, kb: usize, version: &str) -> std::io::Result<()> {
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let un = format!("\"{}\"", p.dir.join(UNINSTALL).display());
    let (k, _) = hk.create_subkey(p.key("Uninstall\\Phoenix"))?;
    for (n, v) in [
        ("DisplayName", "Phoenix".to_string()),
        ("DisplayVersion", version.into()),
        ("Publisher", "Phoenix".into()),
        ("DisplayIcon", p.exe().display().to_string()),
        ("InstallLocation", p.dir.display().to_string()),
        ("QuietUninstallString", format!("{un} /S")),
        ("UninstallString", un),
    ] {
        k.set_value(n, &v)?;
    }
    for (n, v) in [("EstimatedSize", kb as u32), ("NoModify", 1), ("NoRepair", 1)] {
        k.set_value(n, &v)?;
    }
    // someone who starts Phoenix with Windows gets this one from now on
    let (run, _) = hk.create_subkey(p.key("Run"))?;
    if run.get_value::<String, _>(RUN).is_ok() {
        run.set_value(RUN, &format!("\"{}\" --quiet", p.exe().display()))?;
    }
    Ok(())
}

/// Takes away what `install` put there, by name, so nothing else in a folder is ever lost.
pub fn uninstall(p: &Place, data: bool) -> Result<(), String> {
    close(p, &p.exe())?;
    // a program that just closed can hold its files for a moment
    let keep_trying = |gone: &dyn Fn() -> bool| (0..20).any(|n| {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(150));
        }
        gone()
    });
    for f in [EXE, OLD, NEW, UNINSTALL] {
        let f = p.dir.join(f);
        if !keep_trying(&|| std::fs::remove_file(&f).is_ok() || !f.exists()) {
            return Err(format!("{} is still in use. Try again in a moment.", f.display()));
        }
    }
    let _ = std::fs::remove_dir(&p.dir);
    let _ = std::fs::remove_file(p.menu.join(LINK));
    let _ = std::fs::remove_file(p.icon());
    let web = p.cache.join("EBWebView");
    keep_trying(&|| std::fs::remove_dir_all(&web).is_ok() || !web.exists());
    // small copies of screenshots, the real ones are never touched
    for f in ["shots", "update", "guide"] {
        let _ = std::fs::remove_dir_all(p.cache.join(f));
    }
    let _ = std::fs::remove_dir(&p.cache);
    if data {
        for f in std::fs::read_dir(&p.data).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().into_owned();
            if matches!(n.as_str(), "tracker.key" | "library.json" | "library.tmp") || n.starts_with("library-unreadable-") {
                let _ = std::fs::remove_file(f.path());
            }
        }
        let _ = std::fs::remove_dir(&p.data);
    }
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hk.delete_subkey_all(p.key("Uninstall\\Phoenix"));
    // the name Windows showed on messages about downloads
    if !p.test {
        let _ = hk.delete_subkey_all("Software\\Classes\\AppUserModelId\\com.phoenix.launcher");
    }
    if let Ok(k) = hk.open_subkey_with_flags(p.key("Run"), KEY_READ | KEY_WRITE) {
        let mine = p.exe().display().to_string().to_lowercase();
        if k.get_value::<String, _>(RUN).is_ok_and(|v| v.to_lowercase().contains(&mine)) {
            let _ = k.delete_value(RUN);
        }
    }
    Ok(())
}

pub fn open(what: &str) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
}

/// One of Windows' own dialogs. Returns the button (0 is the first) and the tick box, or nothing when it was closed.
pub fn ask(title: &str, head: &str, text: &str, buttons: &[&str], tick: Option<(&str, bool)>, small: &str) -> Option<(usize, bool)> {
    let s: Vec<HSTRING> = buttons.iter().map(|b| HSTRING::from(*b)).collect();
    let b: Vec<TASKDIALOG_BUTTON> = s.iter().enumerate().map(|(i, t)| TASKDIALOG_BUTTON { nButtonID: 100 + i as i32, pszButtonText: PCWSTR(t.as_ptr()) }).collect();
    let [title, head, text, small, tip] = [title, head, text, small, tick.map(|t| t.0).unwrap_or("")].map(HSTRING::from);
    let get = |h: &HSTRING| if h.is_empty() { PCWSTR::null() } else { PCWSTR(h.as_ptr()) };
    let mut c = TASKDIALOGCONFIG { cbSize: size_of::<TASKDIALOGCONFIG>() as u32, ..Default::default() };
    let ticked = if tick.is_some_and(|t| t.1) { TDF_VERIFICATION_FLAG_CHECKED } else { Default::default() };
    c.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT | ticked;
    c.pszWindowTitle = get(&title);
    c.pszMainInstruction = get(&head);
    c.pszContent = get(&text);
    c.pszFooter = get(&small);
    c.pszVerificationText = get(&tip);
    c.cButtons = b.len() as u32;
    c.pButtons = b.as_ptr();
    c.nDefaultButton = 100;
    let (mut hit, mut on) = (0i32, windows::core::BOOL(0));
    unsafe {
        c.hInstance = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        // the number the program's own icon has
        c.Anonymous1.pszMainIcon = PCWSTR(32512 as _);
        TaskDialogIndirect(&c, Some(&mut hit), None, Some(&mut on)).ok()?;
    }
    (hit >= 100).then(|| ((hit - 100) as usize, on.as_bool()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_phoenix_is_closed() {
        let d = Path::new("C:\\Users\\a\\AppData\\Local\\Programs\\Phoenix");
        assert!(ours(&d.join("phoenix.EXE"), d, false));
        assert!(ours(Path::new("D:\\dev\\phoenix-launcher.exe"), d, false));
        assert!(!ours(Path::new("D:\\games\\Phoenix.exe"), d, false), "another program with the same name");
        assert!(!ours(&d.join("Uninstall.exe"), d, false));
        assert!(!ours(Path::new("D:\\dev\\phoenix-launcher.exe"), d, true), "tests leave the real one alone");
    }
}

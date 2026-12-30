//! Windows' own boxes for picking a file or a folder.
use rfd::FileDialog;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Windows only shows the box on a thread that nothing else has used COM on in its own way,
/// and the ones commands run on are shared with the icons. Without this it says no and nothing opens.
fn alone<T: Send>(f: impl FnOnce() -> Option<T> + Send) -> Option<T> {
    std::thread::scope(|t| t.spawn(f).join().ok().flatten())
}
/// In front of Phoenix, which waits until it is closed.
fn ours(app: &AppHandle, title: &str) -> FileDialog {
    let d = FileDialog::new().set_title(title);
    match app.get_webview_window("main") {
        Some(w) => d.set_parent(&w),
        None => d,
    }
}
pub fn file(app: &AppHandle, title: &str, kind: &str, ends: &[&str]) -> Option<PathBuf> {
    let d = ours(app, title).add_filter(kind, ends);
    alone(|| d.pick_file())
}
pub fn folder(app: &AppHandle, title: &str) -> Option<PathBuf> {
    let d = ours(app, title);
    alone(|| d.pick_folder())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};

    #[test]
    fn the_box_opens_even_where_icons_were_made() {
        // what the box asks of Windows first
        let may = || unsafe {
            let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            if ok {
                CoUninitialize();
            }
            ok
        };
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            assert!(!may());
            assert_eq!(super::alone(|| Some(may())), Some(true));
        }).join().unwrap();
    }
}

//! A map or guide in its own small window next to the Edge strip. It stays above a game that runs in a borderless window.
use crate::{pc, Store};
use shared::hash;
use std::path::{Path, PathBuf};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};

const KINDS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Either a web page or a picture on this PC, nothing else.
pub fn page(s: &str) -> Option<Url> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let full = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    Url::parse(&full.replacen("http://", "https://", 1)).ok().filter(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h.contains('.')) && u.username().is_empty() && u.password().is_none())
}
pub fn image(s: &str) -> Option<PathBuf> {
    let p = Path::new(s);
    let kind = p.extension()?.to_string_lossy().to_lowercase();
    (p.is_absolute() && KINDS.contains(&kind.as_str()) && p.is_file()).then(|| p.to_path_buf())
}
/// The picture of the game with this number.
pub fn picture(st: &Store, key: &str) -> Option<PathBuf> {
    let k: u32 = key.parse().ok()?;
    let g = st.data.lock().unwrap().games.iter().find(|g| hash(&g.id) == k).map(|g| g.guide.clone())?;
    image(&g)
}

#[tauri::command(async)]
pub fn guide_pick() -> Option<String> {
    rfd::FileDialog::new().add_filter("Pictures", &KINDS).set_title("Pick a map or guide").pick_file().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command(async)]
pub fn guide_open(app: AppHandle, st: State<Store>, id: String) -> Result<(), String> {
    let g = st.data.lock().unwrap().games.iter().find(|g| g.id == id).cloned().ok_or("That game isn't in the list any more.")?;
    let local = image(&g.guide).is_some();
    let to = match page(&g.guide) {
        _ if local => WebviewUrl::App(format!("index.html#guide:{}", hash(&g.id)).into()),
        Some(u) => WebviewUrl::External(u),
        None => return Err("That guide can't be opened. Add another one.".into()),
    };
    if let Some(w) = app.get_webview_window("guide") {
        keep(&app);
        let _ = w.destroy();
        // the old one has to be gone before the name is free again
        for _ in 0..40 {
            if app.get_webview_window("guide").is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
    let h = app.clone();
    let mut b = WebviewWindowBuilder::new(&app, "guide", to)
        .title(format!("{}, guide", g.title))
        .always_on_top(true)
        .min_inner_size(300.0, 260.0)
        .background_color(tauri::window::Color(11, 13, 18, 255))
        // web pages stay web pages: no other kinds of address, no downloads and no windows of their own
        .on_navigation(move |u| u.scheme() == "https" || local && u.host_str() == Some("tauri.localhost"))
        .on_download(|_, _| false)
        .on_new_window(move |u, _| {
            if let (Some(w), "https") = (h.get_webview_window("guide"), u.scheme()) {
                let _ = w.navigate(u);
            }
            NewWindowResponse::Deny
        });
    if !local {
        // what sites keep has nothing to do with what Phoenix keeps
        b = b.data_directory(st.cache.with_file_name("guide"));
    }
    let (at, left, theme) = {
        let d = st.data.lock().unwrap();
        (d.guide_at, d.settings.edge_left, d.settings.theme.clone())
    };
    let m = app.primary_monitor().ok().flatten();
    let there = |x: f64, y: f64| app.monitor_from_point(x + 60.0, y + 20.0).ok().flatten().is_some();
    b = match (at.filter(|a| there(a.0, a.1)), m) {
        (Some((_, _, w, h)), _) => b.inner_size(w, h),
        (None, Some(m)) => {
            let k = m.scale_factor();
            let (w, h) = (m.size().width as f64 / k, m.size().height as f64 / k);
            let x = if left { shared::edge_width(&theme) + 14.0 } else { w - 480.0 - shared::edge_width(&theme) - 14.0 };
            b.inner_size(480.0, (h * 0.72).round()).position(x, (h * 0.12).round())
        }
        _ => b.inner_size(480.0, 700.0),
    };
    let w = b.build().map_err(|_| "The guide's window couldn't be opened.")?;
    if let Some((x, y, ..)) = at.filter(|a| there(a.0, a.1)) {
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
    let _ = app.emit("changed", ());
    Ok(())
}

/// Remembers where the window was.
pub fn keep(app: &AppHandle) {
    let Some(w) = app.get_webview_window("guide") else { return };
    let (Ok(p), Ok(s), Ok(k), Ok(false)) = (w.outer_position(), w.inner_size(), w.scale_factor(), w.is_minimized()) else { return };
    let st = app.state::<Store>();
    st.data.lock().unwrap().guide_at = Some((p.x as f64, p.y as f64, s.width as f64 / k, s.height as f64 / k));
    st.save();
}

/// Opens the same page in the real browser, for signing in or reading longer.
#[tauri::command(async)]
pub fn guide_out(st: State<Store>, id: String) -> Result<(), String> {
    let g = st.data.lock().unwrap().games.iter().find(|g| g.id == id).map(|g| g.guide.clone()).unwrap_or_default();
    match (image(&g), page(&g)) {
        (Some(p), _) => pc::open(&p.to_string_lossy(), "", ""),
        (_, Some(u)) => pc::open(u.as_str(), "", ""),
        _ => Err("This game has no map or guide yet.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_and_pictures() {
        assert_eq!(page("eldenring.wiki.fextralife.com/Maps").unwrap().as_str(), "https://eldenring.wiki.fextralife.com/Maps");
        assert_eq!(page("http://a.com/x").unwrap().as_str(), "https://a.com/x");
        for bad in ["", "file:///C:/x.html", "javascript:alert(1)", "localhost", "https://me:pw@a.com", "C:\\Windows\\win.ini", "a b.com", "https://localhost/x"] {
            assert!(page(bad).is_none(), "{bad}");
        }
        assert!(image("C:\\Windows\\win.ini").is_none() && image("x.png").is_none());
        assert!(image(concat!(env!("CARGO_MANIFEST_DIR"), "\\icons\\icon.png")).is_some());
    }
}

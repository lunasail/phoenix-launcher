//! The Edge strip: a narrow window at the side of the screen that slides out when the pointer rests there.
//! It lets clicks through while it's tucked away, and is gone while something fills the screen.
//! With Phoenix itself closed it sleeps: only a thin line is left, drawn by Windows, and the page is made when it's needed.
use crate::Store;
use shared::{edge_width, EDGE_FLY};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, GetMonitorInfoW, HBRUSH, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// What the strip and the rest of the app tell each other.
#[derive(Default)]
pub struct Edge {
    /// Counts every slide in or out: odd is out. The page uses it to ignore old news
    turns: AtomicU32,
    /// Top and bottom of the game card next to the strip, while it's open
    fly: Mutex<Option<(f64, f64)>>,
    typing: AtomicBool,
    /// Stays out until then, to show a changed setting
    until: Mutex<Option<Instant>>,
    /// A page the big window should open
    to: Mutex<Option<String>>,
    /// The game whose clock was paused by hand
    pub held: Mutex<Option<String>>,
}
impl Edge {
    fn set(&self, app: &AppHandle, open: bool) {
        if (self.turns.load(SeqCst) % 2 == 1) != open {
            let _ = app.emit("edge", self.turns.fetch_add(1, SeqCst) + 1);
        }
    }
    pub fn peek(&self) {
        *self.until.lock().unwrap() = Some(Instant::now() + Duration::from_millis(3500));
    }
}

/// When to slide out and when to go back, apart from Windows so it can be tested.
#[derive(Default)]
pub struct Tuck {
    pub open: bool,
    wait: f64,
}
impl Tuck {
    /// `hot`: the pointer rests on the line. `on`: it is over the strip. `held`: a mouse button is down. `stay`: keep it out.
    pub fn step(&mut self, dt: f64, hot: bool, on: bool, held: bool, stay: bool) -> bool {
        let go = if stay {
            !self.open
        } else if self.open {
            self.wait = if on || held { 0.0 } else { self.wait + dt };
            self.wait >= 0.4
        } else {
            // someone dragging a scroll bar or a window to the side doesn't want the strip
            self.wait = if hot && !held { self.wait + dt } else { 0.0 };
            self.wait >= 0.22
        };
        if go {
            self.open = !self.open;
        }
        if go || stay {
            self.wait = 0.0;
        }
        self.open
    }
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
struct Area {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}
fn area(r: RECT) -> Area {
    Area { l: r.left, t: r.top, r: r.right, b: r.bottom }
}
/// The main screen, whole and without the taskbar.
fn screen() -> (Area, Area) {
    unsafe {
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY), &mut i);
        (area(i.rcMonitor), area(i.rcWork))
    }
}
/// A game, a video or Atlas covers the whole main screen.
fn covered(m: Area) -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut r: RECT = std::mem::zeroed();
        if w.is_null() || GetWindowRect(w, &mut r) == 0 {
            return false;
        }
        let mut name = [0u16; 32];
        let n = GetClassNameW(w, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        let name = String::from_utf16_lossy(&name[..n]);
        if matches!(name.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow") {
            return false;
        }
        // with a taskbar that hides itself, every maximized window covers the screen too
        let framed = GetWindowLongPtrW(w, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
        let r = area(r);
        r.l <= m.l && r.t <= m.t && r.r >= m.r && r.b >= m.b && !(IsZoomed(w) != 0 && framed)
    }
}

/// Where the pointer is. A build for testing can be told, so that nothing on the real screen has to move.
fn pointer() -> Option<(i32, i32)> {
    #[cfg(feature = "probe")]
    if let Ok(f) = std::env::var("PHOENIX_POINTER") {
        let t = std::fs::read_to_string(f).unwrap_or_default();
        let mut n = t.split_whitespace().filter_map(|x| x.parse().ok());
        return Some((n.next()?, n.next()?));
    }
    let mut p = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut p) } != 0).then_some((p.x, p.y))
}

/// How far a point is from the side the strip sits on, and how far down, in the page's own pixels.
fn spot(p: (i32, i32), a: Area, left: bool, scale: f64) -> (f64, f64) {
    (if left { p.0 - a.l } else { a.r - 1 - p.0 } as f64 / scale, (p.1 - a.t) as f64 / scale)
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, "edge", WebviewUrl::App("index.html#edge".into())).title("Phoenix Edge").inner_size(200.0, 400.0).decorations(false).shadow(false).transparent(true).resizable(false).skip_taskbar(true).always_on_top(true).focused(false).visible(false).build()
}

/// The window library only covers up the title bar of a window without one, and writes it back whenever clicks go on or off.
/// Windows then paints it over the strip now and then, so here it never gets one, and never paints one.
unsafe extern "system" fn bare(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    // two messages without a name, with which Windows' themes draw a title bar
    const THEME_CAPTION: u32 = 0xae;
    const THEME_FRAME: u32 = 0xaf;
    match m {
        WM_STYLECHANGING if l != 0 => {
            let r = DefSubclassProc(h, m, w, l);
            let s = &mut *(l as *mut STYLESTRUCT);
            if w as i32 == GWL_STYLE {
                s.styleNew = no_frame(s.styleNew);
            }
            r
        }
        WM_NCPAINT | THEME_CAPTION | THEME_FRAME => 0,
        // -1 asks Windows not to repaint a frame, the rest of it still has to happen
        WM_NCACTIVATE => DefSubclassProc(h, m, w, -1),
        _ => DefSubclassProc(h, m, w, l),
    }
}
/// Clicks go through with both of these, and a window that keeps the second one doesn't get any at all.
fn reach(style: u32, through: bool) -> u32 {
    const BOTH: u32 = WS_EX_TRANSPARENT | WS_EX_LAYERED;
    let s = style | WS_EX_TOOLWINDOW;
    if through { s | BOTH } else { s & !BOTH }
}
fn no_frame(style: u32) -> u32 {
    style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)
}
/// Has to run on the thread the window belongs to.
fn strip_frame(h: isize) {
    unsafe {
        let h = h as HWND;
        SetWindowSubclass(h, Some(bare), 1, 0);
        SetWindowLongPtrW(h, GWL_STYLE, no_frame(GetWindowLongPtrW(h, GWL_STYLE) as u32) as isize);
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
}

/// The line that marks the strip's place while it sleeps. It belongs to the thread that made it.
struct Line {
    h: HWND,
    brush: HBRUSH,
    at: Option<(Area, COLORREF)>,
}
impl Line {
    fn new() -> Self {
        unsafe extern "system" fn plain(h: HWND, m: u32, w: usize, l: isize) -> isize {
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            let name = windows_sys::core::w!("PhoenixEdgeLine");
            let me = GetModuleHandleW(std::ptr::null());
            let mut c: WNDCLASSW = std::mem::zeroed();
            c.lpfnWndProc = Some(plain);
            c.hInstance = me;
            c.lpszClassName = name;
            RegisterClassW(&c);
            let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, name, name, WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), me, std::ptr::null());
            SetLayeredWindowAttributes(h, 0, 150, LWA_ALPHA);
            Line { h, brush: std::ptr::null_mut(), at: None }
        }
    }
    fn show(&mut self, to: Option<(Area, COLORREF)>) {
        unsafe {
            // Windows expects every window to answer now and then
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, self.h, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&m);
            }
            if self.at == to {
                return;
            }
            self.at = to;
            ShowWindow(self.h, SW_HIDE);
            let Some((a, col)) = to else { return };
            let old = std::mem::replace(&mut self.brush, CreateSolidBrush(col));
            SetClassLongPtrW(self.h, GCLP_HBRBACKGROUND, self.brush as isize);
            if !old.is_null() {
                DeleteObject(old);
            }
            SetWindowPos(self.h, HWND_TOPMOST, a.l, a.t, a.r - a.l, a.b - a.t, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

struct Win {
    w: WebviewWindow,
    h: isize,
    placed: Option<Area>,
    shown: bool,
}
impl Win {
    fn hide(&mut self) {
        if std::mem::take(&mut self.shown) {
            unsafe { ShowWindow(self.h as HWND, SW_HIDE) };
        }
    }
    /// Moves without taking the keyboard away from anything, and stays out of the list you get when switching programs.
    fn place(&mut self, a: Area) {
        let h = self.h as HWND;
        unsafe {
            if self.placed != Some(a) || IsWindowVisible(h) == 0 {
                SetWindowPos(h, HWND_TOPMOST, a.l, a.t, a.r - a.l, a.b - a.t, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
        (self.placed, self.shown) = (Some(a), true);
    }
    /// Lets clicks through or takes them. The window library can do this too, but it hides the window for a moment each time,
    /// because it doesn't know that the strip was ever shown.
    fn through(&self, on: bool) {
        let h = self.h as HWND;
        unsafe {
            let x = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let to = reach(x, on);
            if to != x {
                SetWindowLongPtrW(h, GWL_EXSTYLE, to as isize);
            }
        }
    }
}

pub fn run(app: AppHandle) {
    let st = app.state::<Store>();
    let e = &st.edge;
    let mut win: Option<Win> = None;
    let mut tuck = Tuck::default();
    let mut line = Line::new();
    let (mut away, mut idle) = (0.0, 60.0);
    let (mut scale, mut asked) = (1.0, None::<Instant>);
    let mut last = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(match &win {
            Some(w) if w.shown => if tuck.open { 45 } else { 70 },
            None if line.at.is_some() => 70,
            _ => 400,
        }));
        let dt = last.elapsed().as_secs_f64().min(0.5);
        last = Instant::now();
        let (on, left, hides, theme) = {
            let s = &st.data.lock().unwrap().settings;
            (s.edge, s.edge_left, s.edge_tuck, s.theme.clone())
        };
        let (full, work) = screen();
        if !on || covered(full) {
            away += dt;
            line.show(None);
            if let Some(w) = &mut win {
                w.hide();
                // a game that runs for a while gets the memory back
                if !on || away > 60.0 {
                    let _ = w.w.destroy();
                    win = None;
                }
            }
            tuck = Tuck::default();
            e.set(&app, false);
            e.typing.store(false, SeqCst);
            *e.fly.lock().unwrap() = None;
            continue;
        }
        away = 0.0;
        if asked.is_none_or(|t| t.elapsed().as_secs() >= 2) {
            asked = Some(Instant::now());
            scale = app.primary_monitor().ok().flatten().map(|m| m.scale_factor()).unwrap_or(scale);
        }
        let strip = edge_width(&theme);
        let wide = ((strip + EDGE_FLY) * scale).round() as i32;
        let a = if left { Area { r: work.l + wide, ..work } } else { Area { l: work.r - wide, ..work } };
        let p = pointer();
        let (x, y) = spot(p.unwrap_or_default(), a, left, scale);
        let high = (a.b - a.t) as f64 / scale;
        let down = unsafe { GetAsyncKeyState(1) as u16 & 0x8000 != 0 || GetAsyncKeyState(2) as u16 & 0x8000 != 0 };
        let inside = p.is_some() && x >= 0.0 && (0.0..high).contains(&y);
        let card = e.fly.lock().unwrap().is_some_and(|(t, b)| x < strip + EDGE_FLY && y > t - 10.0 && y < b + 10.0);
        let over = inside && (x < strip || card);
        // only the middle, so the close button and the taskbar corner stay easy to reach
        let hot = inside && x < 3.0 / scale && y > high * 0.25 && y < high * 0.75;
        let peek = e.until.lock().unwrap().is_some_and(|t| t > Instant::now());
        let open = tuck.step(dt, hot, over, down, !hides || peek || e.typing.load(SeqCst));
        e.set(&app, open);
        // while the big window is there, one more page costs little and opens at once
        idle = if open || app.get_webview_window("main").is_some() { 0.0 } else { idle + dt };
        if idle >= 60.0 {
            if let Some(w) = win.take() {
                let _ = w.w.destroy();
            }
            let col = match theme.as_str() { "focus" => 0xffffff, _ => 0x7ad2f3 };
            let thick = (3.0 * scale).round() as i32;
            let (top, tall) = (((a.b - a.t) as f64 * 0.36) as i32, ((a.b - a.t) as f64 * 0.28) as i32);
            let l = if left { a.l } else { a.r - thick };
            line.show(hides.then_some((Area { l, t: a.t + top, r: l + thick, b: a.t + top + tall }, col)));
            continue;
        }
        if win.is_none() {
            let Ok(w) = build(&app) else { std::thread::sleep(Duration::from_secs(5)); continue };
            let Ok(h) = w.hwnd() else { continue };
            let raw = h.0 as isize;
            let _ = w.run_on_main_thread(move || strip_frame(raw));
            win = Some(Win { h: raw, w, placed: None, shown: false });
        }
        line.show(None);
        let w = win.as_mut().unwrap();
        w.through(!(open && over));
        w.place(a);
    }
}

/// The strip says what is open in it, and hears whether it's out.
#[tauri::command]
pub fn edge_state(st: State<Store>, fly: Option<(f64, f64)>, typing: bool) -> u32 {
    *st.edge.fly.lock().unwrap() = fly;
    st.edge.typing.store(typing, SeqCst);
    st.edge.turns.load(SeqCst)
}
#[tauri::command]
pub fn edge_peek(st: State<Store>) {
    st.edge.peek()
}
/// Pauses the clock of the running game by hand, or lets it go on.
#[tauri::command]
pub fn hold(app: AppHandle, st: State<Store>) {
    let mut now = st.now.lock().unwrap();
    let Some(n) = now.as_mut() else { return };
    let mut h = st.edge.held.lock().unwrap();
    let on = h.as_ref() != Some(&n.id);
    *h = on.then(|| n.id.clone());
    n.state = if on { "held" } else { "on" }.into();
    let _ = app.emit("now", now.clone());
}
/// Opens a page in the big window, which may have to be made first.
#[tauri::command]
pub fn goto(app: AppHandle, st: State<Store>, to: String) {
    *st.edge.to.lock().unwrap() = Some(to);
    crate::show(&app);
    let _ = app.emit("goto", ());
}
#[tauri::command]
pub fn goto_take(st: State<Store>) -> Option<String> {
    st.edge.to.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &mut Tuck, n: usize, hot: bool, on: bool, held: bool, stay: bool) -> bool {
        for _ in 0..n {
            t.step(0.05, hot, on, held, stay);
        }
        t.open
    }

    #[test]
    fn a_bare_window_keeps_the_rest_of_its_style() {
        assert_eq!(no_frame(0x14cb_0000), 0x1400_0000);
        assert_eq!(no_frame(WS_VISIBLE | WS_CLIPSIBLINGS), WS_VISIBLE | WS_CLIPSIBLINGS);
    }

    #[test]
    fn taking_clicks_changes_nothing_else() {
        let a = reach(WS_EX_TOPMOST, true);
        let b = reach(a, false);
        assert_eq!((a ^ b, reach(b, true)), (WS_EX_TRANSPARENT | WS_EX_LAYERED, a));
        assert!(b & WS_EX_TOOLWINDOW != 0 && b & WS_EX_TOPMOST != 0);
    }

    #[test]
    fn passing_by_does_not_open_it() {
        let mut t = Tuck::default();
        assert!(!run(&mut t, 3, true, true, false, false));
        assert!(!run(&mut t, 1, false, false, false, false));
        assert!(!run(&mut t, 3, true, true, false, false), "the wait starts over");
        assert!(run(&mut t, 3, true, true, false, false));
    }

    #[test]
    fn dragging_does_not_open_it() {
        let mut t = Tuck::default();
        assert!(!run(&mut t, 40, true, true, true, false));
    }

    #[test]
    fn it_leaves_a_moment_after_the_pointer() {
        let mut t = Tuck { open: true, wait: 0.0 };
        assert!(run(&mut t, 100, false, true, false, false));
        assert!(run(&mut t, 5, false, false, false, false));
        assert!(run(&mut t, 1, false, true, false, false));
        assert!(run(&mut t, 7, false, false, false, false));
        assert!(!run(&mut t, 2, false, false, false, false));
    }

    #[test]
    fn typing_keeps_it_out() {
        let mut t = Tuck::default();
        assert!(run(&mut t, 1, false, false, false, true));
        assert!(run(&mut t, 100, false, false, false, true));
        assert!(!run(&mut t, 9, false, false, false, false));
    }

    #[test]
    fn both_sides_measure_from_their_own_edge() {
        let a = Area { l: 1000, t: 0, r: 1600, b: 900 };
        assert_eq!(spot((1599, 90), a, false, 1.5), (0.0, 60.0));
        assert_eq!(spot((1000, 90), a, true, 1.0), (0.0, 90.0));
        assert!(spot((1700, 0), a, false, 1.0).0 < 0.0);
    }
}

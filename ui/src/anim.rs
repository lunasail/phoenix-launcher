//! Motion: one-off tweens, and a camera on a spring that can be interrupted at any moment.
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys::Element;

type Todo = Vec<Box<dyn FnOnce()>>;
thread_local! {
    static NEXT: RefCell<Todo> = const { RefCell::new(Vec::new()) };
    static PUMP: Cell<bool> = const { Cell::new(false) };
    static LAST: Cell<f64> = const { Cell::new(0.0) };
    /// The view of the tree is moving, which the graphics card does alone
    static LIGHT: Cell<bool> = const { Cell::new(false) };
    /// When something last moved that has to be drawn anew each time
    static HEAVY: Cell<f64> = const { Cell::new(-1000.0) };
}
/// Shortest time between two drawn frames. Fast monitors ask for up to 240 a second, and redrawing the whole
/// tree that often keeps two cores busy for no visible gain. 60 Hz screens still get every frame.
const FRAME: f64 = 12.8;

/// Runs `f` on the next frame that gets drawn. Everything that moves shares these, so two movements cost one redraw.
pub fn next_frame(f: impl FnOnce() + 'static) {
    NEXT.with_borrow_mut(|n| n.push(Box::new(f)));
    if !PUMP.replace(true) {
        pump()
    }
}
fn pump() {
    request_animation_frame(|| {
        let now = clock();
        // what costs next to nothing may use every frame the monitor has
        let every = if LIGHT.get() && now - HEAVY.get() > 60.0 { 0.0 } else { FRAME };
        if now - LAST.get() >= every {
            LAST.set(now);
            for f in NEXT.take() {
                f()
            }
        }
        if NEXT.with_borrow(|n| n.is_empty()) {
            PUMP.set(false)
        } else {
            pump()
        }
    })
}

#[wasm_bindgen]
extern "C" {
    type Moves;
    #[wasm_bindgen(method, js_name = getAnimations)]
    fn all(this: &Moves) -> Vec<Move>;
    type Move;
    #[wasm_bindgen(method, getter, js_name = animationName)]
    fn name(this: &Move) -> Option<String>;
    #[wasm_bindgen(method, getter, js_name = playState)]
    fn state(this: &Move) -> String;
    #[wasm_bindgen(method, getter, js_name = currentTime)]
    fn time(this: &Move) -> Option<f64>;
    #[wasm_bindgen(method, setter, js_name = currentTime)]
    fn set_time(this: &Move, t: f64);
    #[wasm_bindgen(method)]
    fn pause(this: &Move);
}
/// Background movements that never end: stars, the wheel, the power line, waves, embers and so on.
const AMBIENT: [&str; 20] = ["dot", "ping", "pw", "tw", "wheel", "emb", "flm", "wav", "bob2", "pulse", "puff", "blinkr", "flag", "gulls", "mst", "air", "glow", "drz", "cld", "ltn"];
pub const TICK: f64 = 50.0;

/// Moves the background on by one step. Left alone it would redraw everything at the monitor's full speed.
/// It waits while something else moves, so it never adds redraws to a transition.
pub fn ambient() {
    if PUMP.get() || calm() {
        return;
    }
    thread_local!(static N: Cell<u32> = const { Cell::new(0) });
    let n = N.replace(N.get().wrapping_add(1));
    for m in document().unchecked_ref::<Moves>().all() {
        let Some(name) = m.name().filter(|n| AMBIENT.contains(&n.as_str())) else { continue };
        // the stars cover the whole screen and change slowly, so they take bigger and rarer steps
        let every = if name == "tw" { 4 } else { 1 };
        if m.state() == "running" {
            m.pause()
        }
        if n % every == 0 {
            m.set_time(m.time().unwrap_or(0.0) + TICK * every as f64)
        }
    }
}

pub fn clock() -> f64 {
    window().performance().map(|p| p.now()).unwrap_or(0.0)
}

thread_local!(static CALM: Cell<bool> = const { Cell::new(false) });
pub fn set_calm(v: bool) {
    CALM.set(v)
}
pub fn calm() -> bool {
    CALM.get()
}

/// How far a page still goes in `dt` seconds at `v` pixels a second, and how fast it is after that.
fn coast(v: f64, dt: f64) -> (f64, f64) {
    const SLOW: f64 = 3.2;
    let k = (-SLOW * dt).exp();
    (v * (1.0 - k) / SLOW, v * k)
}
/// Lets a page that was thrown roll on until it's slow or at its end. Setting the returned flag stops it.
pub fn glide(el: Element, v: f64) -> Rc<Cell<bool>> {
    let stop = Rc::new(Cell::new(calm() || v.abs() < 40.0));
    fn step(el: Element, at: f64, v: f64, last: f64, stop: Rc<Cell<bool>>) {
        next_frame(move || {
            let now = clock();
            let (d, v) = coast(v, ((now - last) / 1000.0).clamp(0.0, 0.05));
            let end = (el.scroll_height() - el.client_height()) as f64;
            let to = (at + d).clamp(0.0, end.max(0.0));
            if stop.get() || !el.is_connected() || v.abs() < 12.0 || (at + d) != to {
                if !stop.get() {
                    el.scroll_to_with_x_and_y(0.0, to)
                }
                return LIGHT.set(false);
            }
            el.scroll_to_with_x_and_y(0.0, to);
            step(el, to, v, now, stop)
        })
    }
    if !stop.get() {
        LIGHT.set(true);
        step(el.clone(), el.scroll_top() as f64, v, clock(), stop.clone());
    }
    stop
}

/// Runs `f` with 0..1 on every frame. Setting the returned flag stops it.
pub fn tween(ms: f64, mut f: impl FnMut(f64) + 'static, done: impl FnOnce() + 'static) -> Rc<Cell<bool>> {
    let stop = Rc::new(Cell::new(false));
    if calm() {
        f(1.0);
        done();
        return stop;
    }
    fn step(t0: f64, ms: f64, mut f: Box<dyn FnMut(f64)>, done: Box<dyn FnOnce()>, stop: Rc<Cell<bool>>) {
        next_frame(move || {
            if stop.get() {
                return;
            }
            HEAVY.set(clock());
            let p = ((clock() - t0) / ms).clamp(0.0, 1.0);
            f(p);
            if p >= 1.0 {
                done()
            } else {
                step(t0, ms, f, done, stop)
            }
        })
    }
    step(clock(), ms, Box::new(f), Box::new(done), stop.clone());
    stop
}

pub fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    // halfway between two classic curves: soft ends without a rush in the middle
    let (a, b) = (t * t * (3.0 - 2.0 * t), t * t * t * (t * (t * 6.0 - 15.0) + 10.0));
    (a + b) / 2.0
}

/// One step of a critically damped spring: no overshoot, keeps its speed when the target moves.
pub fn spring(x: &mut f64, v: &mut f64, to: f64, w: f64, dt: f64) {
    let d = *x - to;
    let k = (*v + w * d) * dt;
    let e = (-w * dt).exp();
    *x = to + (d + k) * e;
    *v = (*v - w * k) * e;
}

const MIN: f64 = 420.0;
pub const LABEL: f64 = 14.5;

#[derive(Default)]
struct Cam {
    at: [f64; 3],
    vel: [f64; 3],
    to: [f64; 3],
    speed: f64,
    max: f64,
    last: f64,
    running: bool,
    /// The view the picture was last drawn for, and the size of the window then
    base: [f64; 3],
    room: (f64, f64),
    /// Counts how often it came to rest
    rests: u32,
}
/// How a picture drawn for one view has to be moved and scaled to show another one. `ax` is where the middle sits.
fn shift(base: [f64; 3], at: [f64; 3], (w, h): (f64, f64), ax: f64) -> (f64, f64, f64) {
    let (s, k) = (base[2] / at[2], w / at[2]);
    (w * ax * (1.0 - s) + (base[0] - at[0]) * k, h * 0.5 * (1.0 - s) + (base[1] - at[1]) * k, s)
}

/// x, y and visible width, each on the same spring so zooming stays pinned to the pointer.
#[derive(Clone)]
pub struct Camera {
    c: Rc<RefCell<Cam>>,
    /// Names grow along with big screens
    pub grow: bool,
    /// While it moves, the finished picture is moved instead of drawn anew. It is drawn sharp again when it rests
    pub swift: bool,
    pub el: Element,
}
impl Camera {
    pub fn new(el: Element) -> Self {
        Self { c: Rc::new(RefCell::new(Cam { at: [0.0, 0.0, 2000.0], to: [0.0, 0.0, 2000.0], speed: 6.0, max: 4200.0, ..Default::default() })), grow: false, swift: false, el }
    }
    pub fn size(&self) -> (f64, f64) {
        ((self.el.client_width() as f64).max(1.0), (self.el.client_height() as f64).max(1.0))
    }
    /// Where the middle of the tree sits, left of the game card.
    pub fn ax(&self) -> f64 {
        if self.size().0 > 1100.0 { 0.345 } else { 0.325 }
    }
    fn draw(&self, rest: bool) {
        let (w, h) = self.size();
        if self.swift {
            let mut c = self.c.borrow_mut();
            let (tx, ty, s) = shift(c.base, c.at, (w, h), self.ax());
            let style = wasm_bindgen::JsCast::unchecked_ref::<web_sys::SvgElement>(&self.el).style();
            // far away from what was drawn there is nothing to show, and too large it looks washed out
            if !rest && c.room == (w, h) && (0.3..3.2).contains(&s) && tx.abs().max(ty.abs()) < 3000.0 {
                let _ = style.set_property("transform", &format!("translate({tx:.2}px,{ty:.2}px) scale({s:.5})"));
                // only now the graphics card keeps the whole picture, which takes a lot of its memory
                // what lies outside the frame is only painted when it comes into view
                let bare = tx > 0.5 || ty > 0.5 || tx + w * s < w - 0.5 || ty + h * s < h - 0.5;
                let had = self.el.get_attribute("data-go");
                if had.is_none() || (bare && had.as_deref() != Some("all")) {
                    let _ = self.el.set_attribute("data-go", if bare { "all" } else { "" });
                }
                return;
            }
            let _ = style.remove_property("transform");
            if rest && self.el.has_attribute("data-go") {
                let _ = self.el.set_attribute("data-go", "");
                // whoever zooms often zooms again right away
                let me = self.clone();
                let n = c.rests + 1;
                c.rests = n;
                set_timeout(
                    move || {
                        let c = me.c.borrow();
                        if c.rests == n && !c.running && c.at == c.base {
                            let _ = me.el.remove_attribute("data-go");
                        }
                    },
                    std::time::Duration::from_secs(2),
                );
            }
            (c.base, c.room) = (c.at, (w, h));
        }
        let c = self.c.borrow();
        let [x, y, vw] = c.at;
        let vh = vw * h / w;
        let _ = self.el.set_attribute("viewBox", &format!("{:.2} {:.2} {:.2} {:.2}", x - vw * self.ax(), y - vh * 0.5, vw, vh));
        // names keep a readable size on screen however far out the view is
        let k = (if self.grow { (w / 100.0).clamp(12.0, 26.0) } else if w > 1100.0 { 12.4 } else { 10.6 } / LABEL * vw / w).clamp(0.7, 2.1);
        if let Some(s) = wasm_bindgen::JsCast::dyn_ref::<web_sys::SvgElement>(&self.el) {
            // in small steps, as every change makes the browser look at each name again
            let k = format!("{:.2}", (k * 50.0).round() / 50.0);
            if s.style().get_property_value("--k").ok().as_ref() != Some(&k) {
                let _ = s.style().set_property("--k", &k);
            }
        }
        let far = if vw / w > 1.5 { "1" } else { "0" };
        if self.el.get_attribute("data-far").as_deref() != Some(far) {
            let _ = self.el.set_attribute("data-far", far);
        }
    }
    fn wake(&self) {
        {
            let mut c = self.c.borrow_mut();
            if calm() {
                c.at = c.to;
                c.vel = [0.0; 3];
            }
            if c.running {
                return;
            }
            c.running = true;
            c.last = clock();
        }
        LIGHT.set(self.swift);
        self.step();
    }
    fn step(&self) {
        let me = self.clone();
        next_frame(move || {
            let rest = {
                let mut c = me.c.borrow_mut();
                let now = clock();
                let dt = ((now - c.last) / 1000.0).clamp(0.001, 0.05);
                c.last = now;
                let (to, sp) = (c.to, c.speed);
                let c = &mut *c;
                for i in 0..3 {
                    spring(&mut c.at[i], &mut c.vel[i], to[i], sp, dt);
                }
                let px = c.at[2] / 1400.0;
                let rest = (0..3).all(|i| (c.at[i] - to[i]).abs() < px * 0.3 && c.vel[i].abs() < px * 5.0);
                if rest {
                    c.at = to;
                    c.vel = [0.0; 3];
                    c.running = false;
                }
                rest
            };
            me.draw(rest);
            if !rest {
                me.step()
            } else if me.swift {
                LIGHT.set(false)
            }
        });
    }
    pub fn fly(&self, x: f64, y: f64, w: f64) {
        {
            let mut c = self.c.borrow_mut();
            c.max = c.max.max(w * 1.15);
            c.to = [x, y, w];
            c.speed = 6.5;
        }
        self.wake()
    }
    pub fn jump(&self, x: f64, y: f64, w: f64) {
        {
            let mut c = self.c.borrow_mut();
            c.at = [x, y, w];
            c.to = c.at;
            c.vel = [0.0; 3];
        }
        self.draw(true)
    }
    pub fn redraw(&self) {
        self.draw(true)
    }
    pub fn target(&self) -> [f64; 3] {
        self.c.borrow().to
    }
    /// Zooms around a point given as fractions of the view.
    pub fn zoom(&self, f: f64, fx: f64, fy: f64) {
        let (w, h) = self.size();
        {
            let mut c = self.c.borrow_mut();
            // someone deep down already comes out step by step
            let n = (c.to[2] * f).clamp(MIN.min(c.to[2]), c.max);
            let d = c.to[2] - n;
            c.to[0] += d * (fx - self.ax());
            c.to[1] += d * h / w * (fy - 0.5);
            c.to[2] = n;
            c.speed = 13.0;
        }
        self.wake()
    }
    pub fn drag(&self, dx: f64, dy: f64, dt: f64) {
        {
            let mut c = self.c.borrow_mut();
            let k = c.at[2] / self.size().0;
            let (mx, my) = (-dx * k, -dy * k);
            c.at[0] += mx;
            c.at[1] += my;
            let dt = dt.max(0.004);
            c.vel[0] = c.vel[0] * 0.6 + mx / dt * 0.4;
            c.vel[1] = c.vel[1] * 0.6 + my / dt * 0.4;
            c.vel[2] = 0.0;
            c.to = c.at;
            c.running = false;
        }
        self.draw(false)
    }
    pub fn grab(&self) {
        let mut c = self.c.borrow_mut();
        c.to = c.at;
        c.vel = [0.0; 3];
    }
    /// Lets go: the view coasts on with the hand's speed and settles.
    pub fn throw(&self, held: f64) {
        {
            let mut c = self.c.borrow_mut();
            if held > 0.08 {
                c.vel = [0.0; 3];
            }
            c.speed = 5.0;
            for i in 0..2 {
                c.to[i] = c.at[i] + c.vel[i] / 5.0;
            }
        }
        self.wake()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thrown_page_slows_down_the_same_at_any_speed_of_the_monitor() {
        let run = |n: usize| (0..n).fold((0.0, 1000.0), |(x, v), _| { let (d, v) = coast(v, 1.0 / n as f64); (x + d, v) });
        let (a, b) = (run(60), run(180));
        assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && a.1 < 50.0 && a.0 > 250.0);
    }

    #[test]
    fn a_moved_picture_shows_the_same_place() {
        let (w, h, ax) = (1400.0, 800.0, 0.345);
        let put = |v: [f64; 3], p: (f64, f64)| ((p.0 - v[0] + v[2] * ax) * w / v[2], (p.1 - v[1]) * w / v[2] + h * 0.5);
        let (a, b) = ([10.0, -20.0, 2000.0], [300.0, 140.0, 900.0]);
        let (tx, ty, s) = shift(a, b, (w, h), ax);
        for p in [(0.0, 0.0), (420.0, -310.0), (-900.0, 77.0)] {
            let (o, n) = (put(a, p), put(b, p));
            assert!((o.0 * s + tx - n.0).abs() < 1e-6 && (o.1 * s + ty - n.1).abs() < 1e-6);
        }
        assert_eq!(shift(a, a, (w, h), ax), (0.0, 0.0, 1.0));
    }
}

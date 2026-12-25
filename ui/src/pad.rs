//! Controllers. Each button becomes a key press, so everything that works with keys works from the couch.
use crate::anim::clock;
use crate::Ctx;
use leptos::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, Gamepad, GamepadButton, HtmlElement, KeyboardEvent, KeyboardEventInit};

/// Standard button numbers and the keys they stand for.
const KEYS: [(usize, &str); 15] = [(0, "Enter"), (1, "Escape"), (2, "x"), (3, "y"), (4, "q"), (5, "e"), (6, "-"), (7, "+"), (8, "c"), (9, "m"), (10, "Enter"), (12, "ArrowUp"), (13, "ArrowDown"), (14, "ArrowLeft"), (15, "ArrowRight")];
const FIRST: f64 = 330.0;
const AGAIN: f64 = 150.0;

/// Turns what is held down into presses, with a repeat for the directions.
#[derive(Default)]
pub struct Held {
    was: Vec<&'static str>,
    at: f64,
}
impl Held {
    pub fn next(&mut self, now: f64, down: &[&'static str]) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = down.iter().filter(|k| !self.was.contains(k)).copied().collect();
        if out.iter().any(|k| k.starts_with("Arrow")) {
            self.at = now + FIRST;
        } else if let Some(k) = down.iter().find(|k| k.starts_with("Arrow")).filter(|_| now >= self.at) {
            self.at = now + AGAIN;
            out.push(k);
        }
        self.was = down.to_vec();
        out
    }
}

/// The stick counts as one direction, the stronger one. Leaving takes less than entering would.
pub fn lean(x: f64, y: f64, was: bool) -> Option<&'static str> {
    if x.hypot(y) < if was { 0.4 } else { 0.55 } {
        return None;
    }
    Some(if x.abs() > y.abs() { if x < 0.0 { "ArrowLeft" } else { "ArrowRight" } } else if y < 0.0 { "ArrowUp" } else { "ArrowDown" })
}

pub fn press(k: &str) {
    let i = KeyboardEventInit::new();
    i.set_key(k);
    i.set_bubbles(true);
    i.set_cancelable(true);
    if let (Ok(e), Some(b)) = (KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &i), document().body()) {
        let _ = b.dispatch_event(&e);
    }
}

fn pad() -> Option<Gamepad> {
    let l = window().navigator().get_gamepads().ok()?;
    l.iter().find(|p| !p.is_null() && !p.is_undefined()).map(|p| p.unchecked_into())
}

/// The right stick scrolls whatever holds the focus, or the page of the scroll.
fn roll(by: f64) {
    let long = |e: &Element| e.scroll_height() > e.client_height() + 4 && window().get_computed_style(e).ok().flatten().and_then(|s| s.get_property_value("overflow-y").ok()).is_some_and(|o| o == "auto" || o == "scroll");
    let mut e = document().active_element();
    while let Some(x) = e {
        if long(&x) {
            return x.set_scroll_top(x.scroll_top() + by as i32);
        }
        e = x.parent_element();
    }
    let l = document().query_selector_all(".apage .pg,.apage .eb,.apage .cs,.apage .res,.pbd").unwrap();
    if let Some(x) = (0..l.length()).filter_map(|i| l.get(i)?.dyn_into::<HtmlElement>().ok()).find(|x| long(x)) {
        x.set_scroll_top(x.scroll_top() + by as i32);
    }
}

fn turn(c: Ctx, h: Rc<RefCell<Held>>, on: Rc<RefCell<bool>>) {
    let Some(p) = pad() else {
        on.replace(false);
        return;
    };
    let hit = |i: usize| {
        let b = p.buttons().get(i as u32);
        !b.is_undefined() && b.unchecked_into::<GamepadButton>().value() > 0.5
    };
    let axis = |i: u32| p.axes().get(i).as_f64().unwrap_or(0.0);
    let mut down: Vec<&'static str> = vec![];
    for (i, k) in KEYS {
        if hit(i) && !down.contains(&k) {
            down.push(k)
        }
    }
    if !down.iter().any(|k| k.starts_with("Arrow")) {
        let was = h.borrow().was.iter().any(|k| k.starts_with("Arrow"));
        down.extend(lean(axis(0), axis(1), was));
    }
    let new = h.borrow_mut().next(clock(), &down);
    // a game in front keeps its controller to itself
    let front = document().has_focus().unwrap_or(false);
    let atlas = c.atlas.get_untracked();
    if front && atlas {
        new.into_iter().for_each(press);
        let y = axis(3);
        if y.abs() > 0.2 {
            roll(y * 17.0)
        }
    } else if front && new.contains(&"m") {
        c.sail(true)
    }
    let next = move || turn(c, h, on);
    if atlas {
        request_animation_frame(next)
    } else {
        set_timeout(next, std::time::Duration::from_millis(90))
    }
}

pub fn listen(c: Ctx) {
    let on = Rc::new(RefCell::new(false));
    let h = window_event_listener_untyped("gamepadconnected", move |_| {
        if on.replace(true) {
            return;
        }
        if document().has_focus().unwrap_or(false) && !c.atlas.get_untracked() {
            if c.snap.with_untracked(|s| s.settings.couch) {
                c.sail(true)
            } else {
                c.say("Controller found. Its menu button opens Atlas.")
            }
        }
        // the press that woke the controller isn't an order
        let held = Held { was: KEYS.iter().map(|k| k.1).collect(), at: clock() + FIRST };
        turn(c, Rc::new(RefCell::new(held)), on.clone());
    });
    on_cleanup(move || h.remove());
}

/// Moves the focus to the nearest control in a direction.
pub fn walk(root: &Element, dx: f64, dy: f64) {
    let l = root.query_selector_all("button:not(:disabled),input,textarea,[tabindex=\"0\"]").unwrap();
    // up and down stay inside a side list, or outside it
    let list = |e: &Element| e.closest("nav").ok().flatten().filter(|n| n.client_height() > n.client_width());
    let here = document().active_element().filter(|a| root.contains(Some(a.as_ref())));
    let side = here.as_ref().map(|a| list(a).is_some());
    let all: Vec<(HtmlElement, [f64; 4])> = (0..l.length())
        .filter_map(|i| l.get(i)?.dyn_into::<HtmlElement>().ok())
        .filter(|e| dy == 0.0 || side.is_none_or(|s| s == list(e).is_some()))
        .filter_map(|e| {
            let r = e.get_bounding_client_rect();
            (r.width() > 1.0 && r.height() > 1.0).then(|| (e, [r.left(), r.top(), r.right(), r.bottom()]))
        })
        .collect();
    let at = document().active_element().and_then(|a| all.iter().position(|x| x.0.is_same_node(Some(a.as_ref()))));
    let next = match at {
        None => all.iter().position(|x| ["aria-current", "aria-selected"].iter().any(|k| x.0.get_attribute(k).as_deref() == Some("true"))).or((!all.is_empty()).then_some(0)),
        Some(i) => nearest(&all.iter().map(|x| x.1).collect::<Vec<_>>(), i, dx, dy),
    };
    if let Some(n) = next {
        let _ = all[n].0.focus();
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Nearest);
        all[n].0.scroll_into_view_with_scroll_into_view_options(&o);
    }
}
/// Boxes are left, top, right, bottom. One that lines up wins over one that is only close.
pub fn nearest(l: &[[f64; 4]], at: usize, dx: f64, dy: f64) -> Option<usize> {
    let a = l[at];
    l.iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .filter_map(|(i, b)| {
            let (gap, beyond) = if dx > 0.0 { (b[0] - a[2], b[0] - a[0]) } else if dx < 0.0 { (a[0] - b[2], a[2] - b[2]) } else if dy > 0.0 { (b[1] - a[3], b[1] - a[1]) } else { (a[1] - b[3], a[3] - b[3]) };
            if beyond < 3.0 || gap < -6.0 {
                return None;
            }
            let (off, mid) = if dx != 0.0 { ((b[1] - a[3]).max(a[1] - b[3]).max(0.0), (b[1] + b[3] - a[1] - a[3]).abs() / 2.0) } else { ((b[0] - a[2]).max(a[0] - b[2]).max(0.0), (b[0] - a[0]).abs().min((b[0] + b[2] - a[0] - a[2]).abs() / 2.0)) };
            // up and down go row by row, even when the next row starts elsewhere
            let k = if dx != 0.0 { 3.0 } else { 0.3 };
            Some((gap.max(0.0) + off * k + mid * 0.1 * k.min(1.0), i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_counts_once_and_directions_repeat() {
        let mut h = Held::default();
        assert_eq!(h.next(0.0, &["Enter"]), ["Enter"]);
        assert!(h.next(1000.0, &["Enter"]).is_empty());
        assert_eq!(h.next(1010.0, &["ArrowUp"]), ["ArrowUp"]);
        assert!(h.next(1200.0, &["ArrowUp"]).is_empty());
        assert_eq!(h.next(1345.0, &["ArrowUp"]), ["ArrowUp"]);
        assert!(h.next(1400.0, &["ArrowUp"]).is_empty());
        assert_eq!(h.next(1500.0, &["ArrowUp"]), ["ArrowUp"]);
        assert!(h.next(1510.0, &[]).is_empty());
        assert_eq!(h.next(1520.0, &["ArrowUp", "Enter"]), ["ArrowUp", "Enter"]);
    }

    #[test]
    fn a_resting_stick_does_nothing() {
        assert_eq!(lean(0.2, 0.3, false), None);
        assert_eq!(lean(0.45, 0.0, false), None);
        assert_eq!(lean(0.45, 0.0, true), Some("ArrowRight"));
        assert_eq!(lean(-0.9, 0.5, false), Some("ArrowLeft"));
        assert_eq!(lean(0.1, -0.9, false), Some("ArrowUp"));
    }

    #[test]
    fn focus_goes_to_what_lines_up() {
        // two rows of two, and a wide one below
        let l = [[0.0, 0.0, 50.0, 20.0], [60.0, 0.0, 110.0, 20.0], [0.0, 30.0, 50.0, 50.0], [60.0, 30.0, 110.0, 50.0], [0.0, 60.0, 110.0, 80.0]];
        assert_eq!(nearest(&l, 0, 1.0, 0.0), Some(1));
        assert_eq!(nearest(&l, 0, 0.0, 1.0), Some(2));
        assert_eq!(nearest(&l, 3, 0.0, -1.0), Some(1));
        assert_eq!(nearest(&l, 3, 0.0, 1.0), Some(4));
        assert_eq!(nearest(&l, 4, 0.0, -1.0), Some(2));
        assert_eq!(nearest(&l, 0, -1.0, 0.0), None);
        // a list whose controls sit left in one row and right in the next
        let l = [[350.0, 195.0, 386.0, 231.0], [1088.0, 260.0, 1118.0, 290.0], [965.0, 385.0, 1001.0, 421.0]];
        assert_eq!((nearest(&l, 0, 0.0, 1.0), nearest(&l, 1, 0.0, 1.0), nearest(&l, 2, 0.0, -1.0)), (Some(1), Some(2), Some(1)));
    }
}
//! Atlas, the big screen: every game is an island on a sea chart, and a ship sails between them.
use crate::anim::*;
use crate::card::*;
use crate::extras::{weight, Mypics, Trophies};
use crate::parts::*;
use crate::util::*;
use crate::{api, cal, ctx, edit, layout, pad, panels, quest, Panel};
use leptos::prelude::*;
use shared::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

const SEAS: [(&str, f64, f64); 5] = [("Home Waters", -1.0, 0.0), ("The Live Straits", 1.0, 0.03), ("Conquered Isles", 0.0, 1.0), ("Uncharted Sea", 0.78, -0.72), ("The Fog", -0.78, -0.74)];
const PORTS: [(&str, &str, Panel, f64, f64); 4] = [("Library Harbour", "book", Panel::Library, -165.0, 70.0), ("Calendar Cay", "cal", Panel::Calendar, 0.0, 165.0), ("Shipyard", "gear", Panel::Settings, 165.0, 70.0), ("Friends' Landing", "pals", Panel::Friends, 0.0, -160.0)];
const TABS: [&str; 6] = ["Chart", "Log", "Dispatches", "Market", "Voyages", "Rigging"];

fn sea(g: &Game, t: i64) -> usize {
    match quest::group(g, t) {
        0 => 0,
        1 => 1,
        3 => 2,
        5 => 4,
        4 if g.minutes() > 0 => if g.live() || matches!(g.status.as_str(), "Live" | "Endless") { 1 } else { 0 },
        _ => 3,
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Isle {
    id: String,
    sea: usize,
    r: f64,
    x: f64,
    y: f64,
}
#[derive(Clone, PartialEq, Debug, Default)]
struct Sea {
    k: usize,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
}
#[derive(Clone, PartialEq, Debug, Default)]
struct Chart {
    isles: Vec<Isle>,
    seas: Vec<Sea>,
}

/// Lays the islands out in spirals, one per sea, then pushes them apart until nothing touches.
fn chart(items: &[(String, usize, f64)]) -> Chart {
    // the middle is kept for the home port and its harbours
    let mut p: Vec<(f64, f64, f64)> = vec![(0.0, 0.0, 48.0)];
    p.extend(PORTS.iter().map(|x| (x.3, x.4, 32.0)));
    let fixed = p.len();
    let mut home = vec![];
    for (id, k, r) in items {
        let _ = id;
        let n = items.iter().filter(|x| x.1 == *k).count() as f64;
        let i = home.iter().filter(|h: &&(usize, f64, f64)| h.0 == *k).count() as f64;
        let far = 230.0 + 88.0 * n.sqrt();
        let (cx, cy) = (SEAS[*k].1 * far * 1.35, SEAS[*k].2 * far);
        let (a, d) = (i * 2.4 + *k as f64, 86.0 * (i + 0.2).sqrt());
        home.push((*k, cx, cy));
        p.push((cx + a.cos() * d * 1.35, cy + a.sin() * d, *r));
    }
    for n in 0..460 {
        for i in 0..p.len() {
            for j in i + 1..p.len() {
                let (dx, dy) = ((p[j].0 - p[i].0) / 1.8, p[j].1 - p[i].1);
                let (m, d) = (p[i].2 + p[j].2 + 36.0, dx.hypot(dy).max(0.5));
                if d < m {
                    let f = (m - d) / d * 0.5;
                    if i >= fixed {
                        p[i].0 -= dx * f * 1.8;
                        p[i].1 -= dy * f;
                    }
                    if j >= fixed {
                        p[j].0 += dx * f * 1.8;
                        p[j].1 += dy * f + if d < 1.0 { 1.0 } else { 0.0 };
                    }
                }
            }
        }
        if n < 340 {
            for (q, h) in p[fixed..].iter_mut().zip(&home) {
                q.0 += (h.1 - q.0) * 0.008;
                q.1 += (h.2 - q.1) * 0.008;
            }
        }
    }
    // whole seas keep clear of each other and of the harbour, with room for their names
    let used: Vec<usize> = (0..SEAS.len()).filter(|k| home.iter().any(|h| h.0 == *k)).collect();
    let bounds = |p: &[(f64, f64, f64)], k: usize| {
        p[fixed..].iter().zip(&home).filter(|x| x.1 .0 == k).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (q, _)| [b[0].min(q.0 - q.2 - 60.0), b[1].min(q.1 - q.2 - 85.0), b[2].max(q.0 + q.2 + 60.0), b[3].max(q.1 + q.2 + 40.0)])
    };
    for _ in 0..300 {
        let mut calm = true;
        for (n, &a) in used.iter().enumerate() {
            for b in std::iter::once(None).chain(used[..n].iter().map(|b| Some(*b))) {
                let (x, y) = (bounds(&p, a), b.map_or([-260.0, -90.0, 260.0, 235.0], |b| bounds(&p, b)));
                let (ox, oy) = (x[2].min(y[2]) - x[0].max(y[0]), x[3].min(y[3]) - x[1].max(y[1]));
                if ox < 1.0 || oy < 1.0 {
                    continue;
                }
                calm = false;
                let side = |d: f64| if d < 0.0 { -1.0 } else { 1.0 };
                let (mx, my) = if ox < oy { (ox * side(x[0] + x[2] - y[0] - y[2]), 0.0) } else { (0.0, oy * side(x[1] + x[3] - y[1] - y[3])) };
                let share = if b.is_some() { 0.5 } else { 1.0 };
                for (q, h) in p[fixed..].iter_mut().zip(&home) {
                    let f = if h.0 == a { share } else if Some(h.0) == b { -0.5 } else { continue };
                    q.0 += mx * f;
                    q.1 += my * f;
                }
            }
        }
        if calm {
            break;
        }
    }
    let isles: Vec<Isle> = items.iter().zip(&p[fixed..]).map(|(i, q)| Isle { id: i.0.clone(), sea: i.1, r: i.2, x: q.0.round(), y: q.1.round() }).collect();
    let seas = (0..SEAS.len())
        .filter_map(|k| {
            let l: Vec<&Isle> = isles.iter().filter(|i| i.sea == k).collect();
            let edge = |f: &dyn Fn(&Isle) -> f64| l.iter().map(|i| f(i)).fold(f64::MAX, f64::min);
            (!l.is_empty()).then(|| Sea { k, x0: edge(&|i| i.x - i.r), x1: -edge(&|i| -i.x - i.r), y0: edge(&|i| i.y - i.r), y1: -edge(&|i| -i.y - i.r) })
        })
        .collect();
    Chart { isles, seas }
}

/// The next place in a direction: what lies ahead counts more than what is merely close.
fn ahead(l: &[(f64, f64)], from: (f64, f64), dx: f64, dy: f64) -> Option<usize> {
    l.iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let (x, y) = (p.0 - from.0, p.1 - from.1);
            let (f, side) = (x * dx + y * dy, (x * dy - y * dx).abs());
            (f >= 8.0 && f >= side * 0.55).then_some((f + side * 1.8, i))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|x| x.1)
}

/// A coast that is always the same for the same name.
fn coast(name: &str, r: f64) -> Vec<(f64, f64)> {
    let mut s = hash(name);
    (0..14)
        .map(|k| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            let (t, q) = (k as f64 / 14.0 * std::f64::consts::TAU, r * (0.75 + s as f64 / 4294967296.0 * 0.4));
            (t.cos() * q, t.sin() * q * 0.8)
        })
        .collect()
}
fn blob(p: &[(f64, f64)], k: f64) -> String {
    let n = p.len();
    let mid = |a: (f64, f64), b: (f64, f64)| format!("{:.1} {:.1}", (a.0 + b.0) / 2.0 * k, (a.1 + b.1) / 2.0 * k);
    let mut d = format!("M{}", mid(p[0], p[1]));
    for i in 1..=n {
        let (c, e) = (p[i % n], p[(i + 1) % n]);
        d += &format!("Q{:.1} {:.1} {}", c.0 * k, c.1 * k, mid(c, e));
    }
    d + "Z"
}
/// What stands on an island tells its genre.
fn mark(k: &str, c: &str) -> String {
    match k {
        "Action RPG" => format!(r##"<path d="M-11 6V-8h4v4h3v-7h8v7h3v-4h4V6z" fill="{c}"/><rect x="-2" width="4" height="6" fill="#0008"/>"##),
        "RPG" => format!(r##"<path d="M-16 7L-6 -11L0 -2L6 -9L16 7Z" fill="{c}"/><path d="M-9 -5L-6 -11L-3 -6Z M3.5 -5.500L6 -9L9 -4Z" fill="#fff"/>"##),
        "Roguelike" => format!(r##"<path d="M-14 7L-4 -10H4L14 7Z" fill="{c}"/><path d="M-4 -10L-1 0L1 -5L4 -10Z" fill="#ff7a3a"/><circle class="puff" cy="-15" r="3.500" fill="#fff" opacity=".6"/>"##),
        "Shooter" => format!(r##"<path d="M-12 7V0h9v7zM3 7L6 -14L9 7z" fill="{c}"/><circle class="blinkr" cx="6" cy="-15" r="2.200" fill="#ff5a4a"/>"##),
        "Platformer" => format!(r##"<ellipse cx="-6" cy="3" rx="10" ry="5" fill="{c}"/><ellipse cx="6" cy="-4" rx="9" ry="4.500" fill="{c}"/><path d="M6 -8v-7l6 2.500 -6 2.500" fill="#fff"/>"##),
        "Strategy" => format!(r##"<path d="M-13 7V-1l5-5 5 5V7zM0 7V-4l6-6 6 6V7z" fill="{c}"/><rect x="4" y="1" width="4" height="6" fill="#0007"/>"##),
        "Simulation" => format!(r##"<path d="M-14 7V-2h8V7zM-4 7V-8l5 3v-3l5 3v-3l5 3V7z" fill="{c}"/><circle class="puff" cx="-10" cy="-8" r="3" fill="#fff" opacity=".6"/>"##),
        "Survival" => format!(r##"<path d="M-13 7L-3 -10L7 7Z" fill="{c}"/><path d="M-6 7L-3 -2L0 7Z" fill="#0008"/><path class="blinkr" d="M12 7c-4 0-4-5 0-9c4 4 4 9 0 9z" fill="#ff9a3a"/>"##),
        "Horror" => format!(r##"<path d="M-10 7V-4L-6 -9L-2 -4V1h4V-9l5-5l5 5V7z" fill="{c}"/><path class="blinkr" d="M5 -7h3v4h-3zM-7.500 -3h3v3h-3z" fill="#ff5a6a"/>"##),
        "Action" => format!(r##"<path d="M3 -15L-9 -1H-2L-5 9L8 -6H1Z" fill="{c}"/>"##),
        "Sports" => format!(r##"<path d="M-14 6V-2Q0 -9 14 -2V6Q0 12 -14 6Z" fill="{c}"/><ellipse cy="1" rx="9" ry="3.600" fill="#fff" opacity=".55"/><path d="M-12 -3v-9M12 -3v-9" stroke="{c}" stroke-width="2"/>"##),
        "Fighting" => format!(r##"<path d="M-14 7V-9h3.500V7zM10.500 7V-9H14V7zM-16 7H16v3H-16z" fill="{c}"/><path d="M-12 -6H12M-12 -1H12M-12 4H12" stroke="{c}" stroke-width="1.600"/><circle cy="-2" r="3.200" fill="#fff" opacity=".7"/>"##),
        "Racing" => format!(r##"<path d="M-10 9V-15" stroke="{c}" stroke-width="2.200"/><path d="M-10 -15H10V-3H-10z" fill="{c}"/><path d="M-10 -15h6.700v6H-10zM3.300 -15H10v6H3.300zM-3.300 -9h6.600v6h-6.600z" fill="#fff" opacity=".75"/>"##),
        "Casual" => format!(r##"<path d="M-5 -14a7 8 0 0 1 7 8c0 4-4 7-7 8c-3-1-7-4-7-8a7 8 0 0 1 7-8z" fill="{c}"/><path d="M-5 2v5M8 7V-2" stroke="{c}" stroke-width="1.500"/><circle cx="8" cy="-6" r="5" fill="{c}"/>"##),
        _ => format!(r##"<path d="M-7 7Q-5 -2 -8 -9M5 7Q7 1 5 -4" stroke="#6a4a2a" stroke-width="2.400" fill="none"/><path d="M-8 -9q-8 -3 -10 4q6 -4 10 -4q-1 -7 -8 -8q6 -1 8 8q3 -8 10 -6q-7 1 -10 6q8 -1 9 6q-4 -6 -9 -6zM5 -4q-6 -2 -8 3q5 -3 8 -3q4 -6 8 -3q-5 0 -8 3q6 0 7 5q-3 -5 -7 -5z" fill="{c}"/>"##),
    }
}
fn island(g: &Game, r: f64, k: usize) -> String {
    let (c, p, fog) = (color(g.genre()), coast(&g.title, r), k == 4);
    let off = !g.installed && !fog;
    let land = if fog { "#0c4152".into() } else if off { "#5d7f88".into() } else { mix(c, "#d9c79a", 0.5) };
    let hill = if fog { "#7fb4bf".into() } else if off { "#33545e".into() } else { mix(c, "#1c3018", 0.45) };
    let inner = if off { "url(#hat)".into() } else if fog { "none".into() } else { mix(&land, &hill, 0.55) };
    let sub = if fog {
        g.launches.iter().map(|l| l.day).min().filter(|d| d * 86400 > now()).map(|d| full_date(d * 86400 + 43200)).or(g.tbc.as_ref().map(|t| t.text.clone())).unwrap_or("in the fog".into())
    } else {
        format!("{}{}", if g.minutes() > 0 { hours(g.minutes()) } else { "never visited".into() }, if g.installed { "" } else { ", not on this PC" })
    };
    format!(
        r##"<path d="{}" fill="#8fe0e0" opacity=".1"/><path d="{}" fill="#8fe0e0" opacity=".16"/><path d="{o}" transform="translate(0 5)" fill="#02202a" opacity=".55"/><path class="cst" d="{o}" fill="{land}"/><path d="{}" fill="{inner}"/><g transform="translate(0 {:.1}) scale({:.2})">{}</g>{}<g class="lb" transform="translate(0 {:.0})"><g class="lbi"><text class="nm" y="13" text-anchor="middle">{}</text><text class="hr" y="28" text-anchor="middle">{}</text></g></g>"##,
        blob(&p, 1.3), blob(&p, 1.15), blob(&p, 0.72), -r * 0.12, r / 30.0, mark(g.genre(), &hill),
        if k == 2 { format!(r##"<g transform="translate({:.0} {:.0})"><path d="M0 0V-24" stroke="#f3e6c0" stroke-width="2"/><path class="flag" d="M0 -24h17l-5 5.500 5 5.500H0z" fill="#f0bf4a"/></g>"##, r * 0.5, -r * 0.42) } else if k == 1 && g.installed { format!(r##"<circle class="pulse" r="{r}" fill="none" stroke="#86f0c0" stroke-width="2"/>"##) } else { String::new() },
        r * 0.86 + 4.0, esc(&cut(&g.title, 24)), esc(&sub), o = blob(&p, 1.0)
    )
}

const DEFS: &str = r##"<defs><radialGradient id="sea" cx="50%" cy="50%" r="60%"><stop offset="0" stop-color="#116076"/><stop offset="1" stop-color="#04202c"/></radialGradient><radialGradient id="fog"><stop offset="0" stop-color="#dbe7ea" stop-opacity=".62"/><stop offset="1" stop-color="#dbe7ea" stop-opacity="0"/></radialGradient><pattern id="hat" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(40)"><path d="M0 0V7" stroke="#33545e" stroke-width="2.500"/></pattern><pattern id="grd" width="120" height="120" patternUnits="userSpaceOnUse"><path d="M120 0H0V120" fill="none" stroke="#fff" stroke-opacity=".05"/></pattern><pattern id="wav" width="150" height="90" patternUnits="userSpaceOnUse"><path d="M18 24q7 -7 14 0t14 0M92 66q7 -7 14 0t14 0" fill="none" stroke="#bfeef0" stroke-opacity=".16" stroke-width="2" stroke-linecap="round"/></pattern></defs><rect x="-4200" y="-3200" width="8400" height="6400" fill="url(#sea)"/><rect x="-4200" y="-3200" width="8400" height="6400" fill="url(#grd)"/><g class="waves"><rect x="-4200" y="-3200" width="8400" height="6400" fill="url(#wav)"/></g>"##;
pub const SHIP: &str = r##"<g class="bob"><path d="M-17 4H17L11 13H-11Z" fill="#7a4a26" stroke="#2a1608"/><path d="M0 4V-22" stroke="#3a2412" stroke-width="2"/><path d="M2 -21Q17 -13 14 0H2Z" fill="#fff6df"/><path d="M-2 -17Q-12 -9 -11 0H-2Z" fill="#f0dcae"/><path d="M0 -22h-9l3 -3 -3 -3h9z" fill="#ff7a5a"/></g>"##;

fn waters(c: &Chart) -> String {
    let mut s = String::new();
    for r in &c.seas {
        if r.k == 4 {
            let (w, h) = ((r.x1 - r.x0).max(200.0), (r.y1 - r.y0).max(150.0));
            for i in 0..8 {
                let a = i as f64 * 2.4;
                s += &format!(r##"<g class="mist" style="--m:{}px;--t:{}s"><ellipse cx="{:.0}" cy="{:.0}" rx="{:.0}" ry="{:.0}" fill="url(#fog)" opacity="{:.2}"/></g>"##, if i % 2 == 0 { -46 } else { 46 }, 15 + i * 2, (r.x0 + r.x1) / 2.0 + a.cos() * w * 0.34, r.y0 + h * i as f64 / 7.0, w * (0.5 + (i * 7 % 5) as f64 * 0.07), h * 0.13 + 24.0, 0.3 + (i * 3 % 4) as f64 * 0.07);
            }
        }
        s += &format!(r#"<text class="seaN" x="{:.0}" y="{:.0}" text-anchor="middle">{}</text>"#, (r.x0 + r.x1) / 2.0, r.y0 - 34.0, SEAS[r.k].0);
    }
    s
}

#[component]
pub fn Atlas() -> impl IntoView {
    let c = ctx();
    let g = game();
    let svg = NodeRef::<leptos::svg::Svg>::new();
    let root = NodeRef::<leptos::html::Div>::new();
    let cam = StoredValue::new_local(None::<Camera>);
    // a controller or the keys are in use, so the focus is drawn and the hints name the right buttons
    let (keyed, padded) = (RwSignal::new(false), RwSignal::new(false));
    let (tab, inner, port) = (RwSignal::new(0usize), RwSignal::new(false), RwSignal::new(None::<usize>));

    let items = Memo::new(move |_| {
        let (t, pins) = (now(), c.pins.get());
        c.snap.with(|s| {
            roster(&s.games, s.settings.hide_un, s.settings.crowd, &[], &pins, |on| 64usize.saturating_sub(on).clamp(12, 36)).into_iter().map(|g| (g.id.clone(), sea(g, t), (26.0 + g.hours().min(140.0) / 140.0 * 34.0).round())).collect::<Vec<_>>()
        })
    });
    let map = Memo::new(move |_| items.with(|i| chart(i)));
    let find = move |id: &str| map.with_untracked(|m| m.isles.iter().find(|i| i.id == id).cloned());
    let fly = move |x: f64, y: f64, w: f64| cam.with_value(|k| if let Some(k) = k { k.fly(x, y, w) });
    let width = move || cam.with_value(|k| k.as_ref().map(|k| k.target()[2])).unwrap_or(1500.0);
    let area = move |k: Option<usize>| {
        let Some(size) = cam.with_value(|k| k.as_ref().map(|k| k.size())) else { return };
        let pts: Vec<(f64, f64)> = map.with_untracked(|m| m.seas.iter().filter(|s| k.is_none_or(|k| s.k == k)).flat_map(|s| [(s.x0, s.y0 - 30.0), (s.x1, s.y1)]).collect());
        // the buttons along the bottom cover a part of the chart, so the lowest islands stay above them
        let (top, low) = pts.iter().fold((f64::MAX, f64::MIN), |b, p| (b.0.min(p.1), b.1.max(p.1)));
        let foot = pts.first().map(|p| (p.0, low + (low - top) * 0.12));
        let (x, y, w) = layout::frame(pts.into_iter().chain(foot), size.0, size.1);
        fly(x, y, w.max(820.0));
    };

    // ---- the ship
    let ship = Rc::new(Cell::new((0.0, -46.0, 1.0)));
    let (spot, route, needle) = (RwSignal::new((0.0, -46.0, 1.0)), RwSignal::new(String::new()), RwSignal::new(0.0));
    let going: Rc<RefCell<Option<Rc<Cell<bool>>>>> = Default::default();
    let sail = move |o: Isle| {
        if let Some(s) = going.borrow_mut().take() {
            s.set(true)
        }
        let a = ship.get();
        let b = (o.x - o.r - 24.0, o.y + o.r * 0.35);
        let mid = ((a.0 + b.0) / 2.0 + (b.1 - a.1) * 0.18, (a.1 + b.1) / 2.0 - (b.0 - a.0) * 0.12);
        let face = if b.0 < a.0 { -1.0 } else { 1.0 };
        route.set(format!("M{:.0} {:.0}Q{:.0} {:.0} {:.0} {:.0}", a.0, a.1, mid.0, mid.1, b.0, b.1));
        needle.set(o.y.atan2(o.x).to_degrees() + 90.0);
        let ship = ship.clone();
        *going.borrow_mut() = Some(tween(
            1300.0,
            move |p| {
                let p = smooth(p);
                let q = 1.0 - p;
                let at = (q * q * a.0 + 2.0 * q * p * mid.0 + p * p * b.0, q * q * a.1 + 2.0 * q * p * mid.1 + p * p * b.1, face);
                ship.set(at);
                let _ = spot.try_set(at);
            },
            || {},
        ));
    };
    Effect::new(move |_| {
        let id = c.sel.get();
        map.track();
        if let Some(o) = find(&id) {
            sail(o)
        }
    });
    Effect::new(move |_| {
        let Some(id) = c.fly.get() else { return };
        map.track();
        port.set(None);
        if let Some(o) = find(&id) {
            fly(o.x, o.y + 20.0, width().min(1420.0))
        }
    });
    Effect::new(move |_| {
        let Some(el) = svg.get() else { return };
        if cam.with_value(|k| k.is_some()) {
            return;
        }
        let mut k = Camera::new(el.unchecked_into());
        k.grow = true;
        k.jump(0.0, -24.0, 2300.0);
        cam.set_value(Some(k));
        let at = find(&c.sel.get_untracked());
        set_timeout(move || { let (x, y) = at.map(|o| (o.x, o.y)).unwrap_or_default(); fly(x, y, 1420.0) }, Duration::from_millis(250));
    });
    let size = window_event_listener(leptos::ev::resize, move |_| cam.with_value(|k| if let Some(k) = k { k.redraw() }));
    on_cleanup(move || size.remove());

    // ---- steering
    let steer = move |dx: f64, dy: f64| {
        let from = match port.get_untracked() {
            Some(p) => (PORTS[p].3, PORTS[p].4),
            None => find(&c.sel.get_untracked()).map(|o| (o.x, o.y)).unwrap_or((0.0, 0.0)),
        };
        let isles: Vec<(String, f64, f64)> = map.with_untracked(|m| m.isles.iter().map(|i| (i.id.clone(), i.x, i.y)).collect());
        let l: Vec<(f64, f64)> = isles.iter().map(|i| (i.1, i.2)).chain(PORTS.iter().map(|p| (p.3, p.4))).collect();
        let Some(n) = ahead(&l, from, dx, dy) else { return };
        fly(l[n].0, l[n].1 + 20.0, width().min(1420.0));
        match isles.get(n) {
            Some(i) => {
                port.set(None);
                c.sel.set(i.0.clone())
            }
            None => port.set(Some(n - isles.len())),
        }
    };
    let near = move || find(&c.sel.get_untracked()).map(|o| o.sea);
    let next_sea = move |d: usize| {
        let l: Vec<usize> = map.with_untracked(|m| m.seas.iter().map(|s| s.k).collect());
        if l.is_empty() {
            return;
        }
        let i = near().and_then(|k| l.iter().position(|x| *x == k)).unwrap_or(0);
        let k = l[(i + d) % l.len()];
        port.set(None);
        if let Some(i) = map.with_untracked(|m| m.isles.iter().find(|i| i.sea == k).cloned()) {
            c.sel.set(i.id)
        }
        area(Some(k));
    };
    let start = move || match port.get_untracked() {
        Some(p) => c.panel.set(PORTS[p].2.clone()),
        None => {
            let g = g.get_untracked();
            let on = c.now.with_untracked(|n| n.as_ref().is_some_and(|n| n.id == g.id && (n.state != "away" || g.src == "Your own")));
            if !g.id.is_empty() && !on && c.starting.with_untracked(|s| s.is_none()) {
                c.start(g)
            }
        }
    };

    // ---- keys, and the controller through them
    let page = Memo::new(move |_| match c.panel.get() {
        Panel::None | Panel::Study | Panel::Craft => 0,
        Panel::Library | Panel::Search | Panel::Character => 1,
        Panel::Calendar => 2,
        Panel::Settings => 3,
        Panel::Edit => 4,
        Panel::Add(_) => 5,
        Panel::Friends => 6,
    });
    let target = StoredValue::new_local(None::<HtmlElement>);
    let q = RwSignal::new(String::new());
    let within = move |s: &str| root.get_untracked().and_then(|r| r.query_selector(s).ok().flatten());
    let leave_scroll = move || {
        inner.set(false);
        crate::leave_field();
    };
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        let real = e.is_trusted();
        let on = document().active_element();
        let typing = real && e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA"));
        if e.ctrl_key() || e.alt_key() {
            return;
        }
        keyed.set(true);
        padded.set(!real);
        let k = e.key();
        let k = if k.len() == 1 { k.to_lowercase() } else { k };
        let way = match k.as_str() {
            "ArrowLeft" => Some((-1.0, 0.0)),
            "ArrowRight" => Some((1.0, 0.0)),
            "ArrowUp" => Some((0.0, -1.0)),
            "ArrowDown" => Some((0.0, 1.0)),
            _ => None,
        };
        let push = |e: &Option<Element>| if let Some(b) = e.as_ref().and_then(|b| b.dyn_ref::<HtmlElement>()) { b.click() };
        // the on-screen keyboard takes everything while it is up
        if c.vk.get_untracked() {
            let Some(v) = within(".avk") else { return };
            match (way, k.as_str()) {
                (Some((x, y)), _) => pad::walk(&v, x, y),
                (_, "Enter") => push(&on),
                (_, "Escape") | (_, "m") if !real || k == "Escape" => push(&within(".avk .done")),
                (_, "x") if !real => push(&within(".avk .del")),
                (_, "y") if !real => push(&within(".avk .spc")),
                (_, "q" | "e") if !real => push(&within(".avk .up2")),
                _ => return,
            }
            return e.prevent_default();
        }
        if typing {
            if k == "Escape" {
                crate::leave_field();
                e.prevent_default();
            }
            return;
        }
        let (at, inside) = (page.get_untracked(), inner.get_untracked());
        // one press for whatever has the focus
        let choose = |on: Option<Element>| {
            let field = on.as_ref().is_some_and(|x| matches!(x.tag_name().as_str(), "INPUT" | "TEXTAREA"));
            if field && !real {
                target.set_value(on.and_then(|x| x.dyn_into().ok()));
                c.vk.set(true);
            } else if !field && !real {
                push(&on)
            }
        };
        if at == 0 && !inside {
            let held = real && on.as_ref().is_some_and(|x| x.tag_name() == "BUTTON");
            match (way, k.as_str()) {
                (Some((x, y)), _) => steer(x, y),
                (_, "Enter" | " ") if held => return,
                (_, "Enter" | " ") => start(),
                (_, "q") => next_sea(map.with_untracked(|m| m.seas.len()).max(1) - 1),
                (_, "e") => next_sea(1),
                (_, "x") => tab.update(|t| *t = (*t + 1) % TABS.len()),
                (_, "y") => c.panel.set(Panel::Calendar),
                (_, "m") => c.panel.set(Panel::Settings),
                (_, "l") => c.panel.set(Panel::Library),
                (_, "f") => g.with_untracked(|g| put(g.id.clone(), Patch { fav: Some(!g.fav), ..Default::default() })),
                (_, "c") => {
                    inner.set(true);
                    if let Some(s) = within("#scl") {
                        crate::leave_field();
                        pad::walk(&s, 0.0, 1.0)
                    }
                }
                (_, "+" | "=") => cam.with_value(|k| if let Some(k) = k { k.zoom(0.72, k.ax(), 0.5) }),
                (_, "-") => cam.with_value(|k| if let Some(k) = k { k.zoom(1.38, k.ax(), 0.5) }),
                (_, "Escape") => c.sail(false),
                _ => return,
            }
            return e.prevent_default();
        }
        if at == 0 {
            let Some(s) = within("#scl") else { return };
            let n = TABS.len();
            match (way, k.as_str()) {
                (Some((x, y)), _) => pad::walk(&s, x, y),
                (_, "Enter") => { choose(on); if real { return } }
                (_, "Escape" | "c") => leave_scroll(),
                (_, "e" | "x") => tab.update(|t| *t = (*t + 1) % n),
                (_, "q") => tab.update(|t| *t = (*t + n - 1) % n),
                (_, "y") => { leave_scroll(); c.panel.set(Panel::Calendar) }
                (_, "m") => { leave_scroll(); c.panel.set(Panel::Settings) }
                _ => return,
            }
            return e.prevent_default();
        }
        // the calendar has its own arrows, the other pages move the focus
        let Some(s) = within(".apage") else { return };
        match (way, k.as_str()) {
            (Some(_), _) if at == 2 => return,
            (Some((x, y)), _) => pad::walk(&s, x, y),
            (_, "q" | "e") if at == 2 => pad::press(if k == "q" { "PageUp" } else { "PageDown" }),
            (_, "Enter") if at == 2 && !real && on.as_ref().is_some_and(|x| x.closest(".gal").ok().flatten().is_some()) => push(&on),
            (_, "Enter") if at == 2 => { if !real { push(&within(".apage .csl .wc, .apage .wd.td .wc")) } else { return } }
            (_, "x") if at == 2 => pad::press("Home"),
            (_, "x") if at == 1 => tab.update(|t| *t = (*t + 1) % TABS.len()),
            (_, "q" | "e") => {
                let l = s.query_selector_all("nav button").unwrap();
                let n = l.length();
                let b = |i: u32| l.get(i).and_then(|b| b.dyn_into::<HtmlElement>().ok());
                let i = (0..n).find(|i| b(*i).is_some_and(|b| b.get_attribute("aria-current").as_deref() == Some("true"))).unwrap_or(0);
                if let Some(b) = (n > 0).then(|| b((i + if k == "e" { 1 } else { n - 1 }) % n)).flatten() {
                    b.click();
                    let _ = b.focus();
                }
            }
            (_, "Enter") => { choose(on); if real { return } }
            (_, "y" | "m") => c.open(if k == "y" { Panel::Calendar } else { Panel::Settings }),
            _ => return,
        }
        e.prevent_default();
    });
    on_cleanup(move || keys.remove());
    Effect::new(move |old: Option<usize>| {
        let p = page.get();
        if old.is_some_and(|o| o != p) {
            inner.set(false);
            if p > 0 && p != 2 && keyed.get_untracked() {
                set_timeout(move || if let Some(s) = within(".apage") { if document().active_element().is_none_or(|a| !s.contains(Some(a.as_ref()))) { pad::walk(&s, 0.0, 1.0) } }, Duration::from_millis(60));
            }
        }
        p
    });

    // ---- hand and mouse
    let hold = StoredValue::new_local(None::<(f64, f64, f64, bool)>);
    let dragged = StoredValue::new_local(false);
    let down = move |e: web_sys::PointerEvent| if e.button() == 0 {
        dragged.set_value(false);
        hold.set_value(Some((e.client_x() as f64, e.client_y() as f64, clock(), false)));
    };
    let mv = move |e: web_sys::PointerEvent| {
        let Some((x, y, t, on)) = hold.get_value() else { return };
        let (nx, ny) = (e.client_x() as f64, e.client_y() as f64);
        if !on && (nx - x).hypot(ny - y) < 6.0 {
            return;
        }
        cam.with_value(|k| {
            let Some(k) = k else { return };
            if on {
                k.drag(nx - x, ny - y, (clock() - t) / 1000.0);
            } else {
                k.grab();
                let _ = k.el.set_pointer_capture(e.pointer_id());
                dragged.set_value(true);
            }
        });
        hold.set_value(Some((nx, ny, clock(), true)));
    };
    let up = move |_: web_sys::PointerEvent| {
        if let Some((_, _, t, true)) = hold.get_value() {
            cam.with_value(|k| if let Some(k) = k { k.throw((clock() - t) / 1000.0) })
        }
        hold.set_value(None);
    };
    let wheel = move |e: web_sys::WheelEvent| {
        e.prevent_default();
        cam.with_value(|k| {
            let Some(k) = k else { return };
            let r = k.el.get_bounding_client_rect();
            k.zoom((e.delta_y().clamp(-120.0, 120.0) * 0.0014).exp(), (e.client_x() as f64 - r.left()) / r.width(), (e.client_y() as f64 - r.top()) / r.height())
        });
    };

    let time = RwSignal::new(String::new());
    let tell = move || {
        let d = js_sys::Date::new_0();
        let _ = time.try_set(format!("{}:{:02}", d.get_hours(), d.get_minutes()));
    };
    tell();
    if let Ok(h) = set_interval_with_handle(tell, Duration::from_secs(5)) {
        on_cleanup(move || h.clear())
    }
    let hint = move |a: &'static str, b: &'static str, text: &'static str, act: Callback<()>| view! { <button tabindex="-1" on:click=move |_| act.run(())><b>{move || if padded.get() { a } else { b }}</b>{text}</button> };
    let hints = move || {
        let go = |f: Box<dyn Fn() + Send + Sync>| Callback::new(move |_| f());
        let back = go(Box::new(move || c.open(Panel::None)));
        if c.vk.get() {
            return view! { {hint("A", "Enter", "Press", go(Box::new(|| pad::press("Enter"))))}{hint("X", "X", "Delete", go(Box::new(|| pad::press("x"))))}{hint("Y", "Y", "Space", go(Box::new(|| pad::press("y"))))}{hint("B", "Esc", "Done", go(Box::new(|| pad::press("Escape"))))} }.into_any();
        }
        match (page.get(), inner.get()) {
            (0, false) => view! {
                {move || hint("A", "Enter", if port.get().is_some() { "Land here" } else { "Set sail" }, go(Box::new(start)))}
                {hint("LB RB", "Q E", "Next sea", go(Box::new(move || next_sea(1))))}{hint("X", "X", "Turn page", go(Box::new(move || tab.update(|t| *t = (*t + 1) % TABS.len()))))}{hint("⧉", "C", "Use the scroll", go(Box::new(|| pad::press("c"))))}{hint("Y", "Y", "Calendar", go(Box::new(move || c.panel.set(Panel::Calendar))))}{hint("☰", "M", "Settings", go(Box::new(move || c.panel.set(Panel::Settings))))}{hint("B", "Esc", "Leave", go(Box::new(move || c.sail(false))))}
            }.into_any(),
            (0, _) => view! { {hint("A", "Enter", "Choose", go(Box::new(|| pad::press("Enter"))))}{hint("LB RB", "Q E", "Turn page", go(Box::new(|| pad::press("e"))))}{hint("B", "Esc", "Back to sea", go(Box::new(leave_scroll)))} }.into_any(),
            (2, _) => view! { {hint("LB RB", "Q E", "Turn the month", go(Box::new(|| pad::press("PageDown"))))}{hint("A", "", "Show the game", go(Box::new(|| pad::press("Enter"))))}{hint("X", "X", "Today", go(Box::new(|| pad::press("Home"))))}{hint("B", "Esc", "Back to sea", back)} }.into_any(),
            (1, _) => view! { {hint("A", "Enter", "Sail there", go(Box::new(|| pad::press("Enter"))))}{hint("LB RB", "Q E", "Next sea", go(Box::new(|| pad::press("e"))))}{hint("X", "X", "Turn page", go(Box::new(|| pad::press("x"))))}{hint("B", "Esc", "Back to sea", back)} }.into_any(),
            (6, _) => view! { {hint("A", "Enter", "Choose", go(Box::new(|| pad::press("Enter"))))}{hint("B", "Esc", "Back to sea", back)} }.into_any(),
            _ => view! { {hint("A", "Enter", "Choose", go(Box::new(|| pad::press("Enter"))))}{hint("LB RB", "Q E", "Next page", go(Box::new(|| pad::press("e"))))}{hint("B", "Esc", "Back to sea", back)} }.into_any(),
        }
    };
    let of = Memo::new(move |old: Option<&Option<String>>| match c.panel.get() {
        Panel::Add(x) => x,
        _ => old.cloned().flatten(),
    });
    let sky = RwSignal::new(None::<Sky>);
    let run = Memo::new(move |_| {
        let n = c.now.get()?;
        let t = c.snap.with(|s| s.games.iter().find(|g| g.id == n.id).map(|g| g.title.clone()))?;
        Some((t, n))
    });
    view! {
        <div class="atl" node_ref=root class:keyed=move || keyed.get() class:paged=move || page.get() != 0 on:pointerdown=move |_| { keyed.set(false); padded.set(false) }>
            <svg node_ref=svg class="asv" role="group" aria-label="Sea chart of your games" on:pointerdown=down on:pointermove=mv on:pointerup=up on:pointercancel=up on:wheel=wheel>
                <g inner_html=DEFS></g>
                <g inner_html=move || map.with(waters)></g>
                <path class="rt" d=move || route.get()></path>
                {PORTS.into_iter().enumerate().map(|(i, (n, ico, p, x, y))| view! {
                    <g class="nvi" class:on=move || port.get() == Some(i) role="button" aria-label=n transform=format!("translate({x} {y})") on:click=move |_| if !dragged.get_value() { c.panel.set(p.clone()) }
                        inner_html=format!(r##"<path d="{}" fill="#8fe0e0" opacity=".16"/><path d="{}" fill="#d2bf8e" stroke="#f3e6c0" stroke-width="1.500"/><circle class="badge" r="16"/>{}<g class="lb" transform="translate(0 25)"><g class="lbi"><text class="nv" y="11" text-anchor="middle">{n}</text></g></g>"##, blob(&coast(n, 28.0), 1.2), blob(&coast(n, 28.0), 1.0), glyph(ico, 0.8, "#f3e6c0", 2.0))></g>
                }).collect_view()}
                <For each=move || map.with(|m| m.isles.clone()) key=|i| format!("{}{}{}{}{}", i.id, i.x, i.y, i.r, i.sea) children=move |o| {
                    let id = StoredValue::new(o.id.clone());
                    let me = Memo::new(move |_| c.snap.with(|s| s.games.iter().find(|g| id.with_value(|i| g.id == *i)).cloned().unwrap_or_default()));
                    let (r, k) = (o.r, o.sea);
                    let pals = Memo::new(move |_| id.with_value(|i| crate::friends::on(c, i)));
                    view! { <g class="isl" class:off=move || me.with(|g| !g.installed) class:fg=k == 4 class:on=move || port.get().is_none() && c.sel.with(|s| id.with_value(|i| s == i)) role="button" aria-label=move || me.with(|g| format!("{}, {}", g.title, place(g))) transform=format!("translate({} {})", o.x, o.y)
                        on:click=move |e| if !dragged.get_value() { port.set(None); c.sel.set(id.get_value()); if crate::join::on_sign(&e) { c.join.set(Some(id.get_value())) } } on:dblclick=move |_| c.start(me.get_untracked()) inner_html=move || me.with(|g| island(g, r, k) + &if c.loose(g) { crate::join::sign(r * 0.72, r * 0.5) } else { String::new() }) + &crate::friends::boats(&pals.get(), r)></g> }
                } />
                <g class="port" on:click=move |_| if !dragged.get_value() { area(None) }><circle r="23"></circle>
                    <g style=move || format!("transform:rotate({:.0}deg)", needle.get()) class="ndl" inner_html=r##"<path d="M0 -16L4 0H-4Z" fill="#ff7a5a"/><path d="M0 16L4 0H-4Z" fill="#f3e6c0"/>"##></g>
                    <g class="lb" transform="translate(0 -32)"><g class="lbi"><text class="nv" text-anchor="middle">"Home port"</text></g></g></g>
                <g class="ship" class:off=move || c.boom.with(|b| b.is_some()) transform=move || { let (x, y, f) = spot.get(); format!("translate({x:.1} {y:.1}) scale({f} 1)") } inner_html=SHIP></g>
                <g class="gulls" inner_html=r##"<path d="M0 0q6 -7 12 0q6 -7 12 0M38 16q5 -6 10 0q5 -6 10 0" fill="none" stroke="#fff" stroke-width="2" opacity=".6"/>"##></g>
            </svg>
            <crate::mood::Weather sky=sky />
            {move || run.get().map(|(t, n)| view! { <div class="anow" class:hold=n.state != "on"><i></i><b>{t}</b><time>{hms(n.secs)}</time></div> })}
            <div class="asail" role="group" aria-label="Sail to"><button tabindex="-1" on:click=move |_| area(None)>"Whole chart"</button>{move || map.with(|m| m.seas.iter().map(|s| s.k).collect::<Vec<_>>()).into_iter().map(|k| view! { <button tabindex="-1" on:click=move |_| area(Some(k))>{SEAS[k].0}</button> }).collect_view()}</div>
            {move || (page.get() < 2).then(|| view! { <Scroll g=g tab=tab inner=inner /> })}
            {move || (page.get() > 0).then(|| { let p = page.get(); view! {
                <div class=format!("apage a{p}")>
                    {match p {
                        1 => view! { <Harbour q=q /> }.into_any(),
                        2 => view! { <cal::Calendar /> }.into_any(),
                        3 => view! { <panels::Settings_ page=true /> }.into_any(),
                        4 => view! { <div class="edx"><edit::Edit /></div> }.into_any(),
                        6 => view! { <crate::friends::Page /> }.into_any(),
                        _ => view! { <div class="qadd2"><panels::Add of=of.get_untracked() /></div> }.into_any(),
                    }}
                </div>
            } })}
            {move || c.vk.get().then(|| view! { <Board target=target /> })}
            <footer class="ahint">{hints}<span class="hend"><crate::mood::Degrees sky=sky /><crate::plus::Battery /></span><time>{move || time.get()}</time></footer>
        </div>
    }
}

/// The parchment on the right with everything about the chosen island.
#[component]
fn Scroll(g: Memo<Game>, tab: RwSignal<usize>, inner: RwSignal<bool>) -> impl IntoView {
    let c = ctx();
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let body = move || {
        if id.get().is_empty() {
            return view! { <div class="pbd"><p class="bear">"Pick an island."</p></div> }.into_any();
        }
        let gg = g.get_untracked();
        let (det, ext) = (details(gg.steam_id), extra(&gg));
        view! {
            <div class="rib" role="tablist">{TABS.iter().enumerate().map(|(i, t)| view! { <button role="tab" aria-selected=move || (tab.get() == i).to_string() on:click=move |_| tab.set(i)>{*t}</button> }).collect_view()}</div>
            <div class="phd"><h4>{move || g.with(|g| g.title.clone())}</h4><span>{move || g.with(|g| format!("{}, {}. {}{}", SEAS[sea(g, now())].0, g.genre(), place(g), det.with(|d| weight(g, d.as_ref())).map(|(n, t)| format!(". {n} {t}")).unwrap_or_default()))}</span></div>
            <div class="pbd"><crate::join::Loose g=g /><crate::friends::Playing g=g />{move || { let t = tab.get(); view! { <div class="cdi">{leaf(t, g, det, ext)}</div> } }}</div>
            <div class="pft"><Act g=g word="Set sail" /><button class="btn" on:click=move |_| c.open(Panel::Edit)><span class="ico" inner_html=svg("note")></span>"Edit"</button>
                <button class="ib fav" aria-label="Favourite" aria-pressed=move || g.with(|g| g.fav.to_string()) inner_html=svg("heart") on:click=move |_| g.with_untracked(|g| put(g.id.clone(), Patch { fav: Some(!g.fav), ..Default::default() }))></button></div>
        }
        .into_any()
    };
    view! { <aside id="scl" class:use=move || inner.get() aria-label="Selected game"><div class="rod"></div><div class="parch">{body}</div><div class="rod b"></div></aside> }
}

fn inset(g: &Game) -> String {
    let (p, col) = (coast(&g.title, 78.0), mix(color(g.genre()), "#e6d2a4", 0.6));
    let way: Vec<(f64, f64)> = [(-150.0, 34.0), (-92.0, 18.0), (-46.0, -16.0), (4.0, 10.0), (48.0, -22.0), (96.0, -8.0)].iter().map(|p: &(f64, f64)| (p.0 * 0.62 + 18.0, p.1)).collect();
    let line = |l: &[(f64, f64)]| l.iter().map(|p| format!("{:.1} {:.1}", p.0, p.1)).collect::<Vec<_>>().join("L");
    let trek = g.done().map(|d| {
        let s = d * 5.0;
        let k = (s as usize).min(4);
        let f = s - k as f64;
        let x = (way[k].0 + (way[k + 1].0 - way[k].0) * f, way[k].1 + (way[k + 1].1 - way[k].1) * f);
        let mut l = way[..=k].to_vec();
        l.push(x);
        format!(r##"<path d="M{}" fill="none" stroke="#a8321e" stroke-width="2.400" stroke-dasharray="5 5" opacity=".45"/><path class="trek" pathLength="100" d="M{}" fill="none" stroke="#a8321e" stroke-width="3"/><path d="M{:.1} {:.1}l12 12m0 -12l-12 12" stroke="#a8321e" stroke-width="4"/>"##, line(&way), line(&l), x.0 - 6.0, x.1 - 6.0)
    });
    format!(
        r##"<svg class="inset" viewBox="-150 -80 300 160" aria-hidden="true"><path d="M-150 -40H150M-150 0H150M-150 40H150M-75 -80V80M0 -80V80M75 -80V80" stroke="#6b4a1e" stroke-opacity=".14"/><g transform="translate(18 0)"><path d="{}" fill="none" stroke="#6b4a1e" stroke-opacity=".3" stroke-dasharray="2 3"/><path d="{}" fill="none" stroke="#6b4a1e" stroke-opacity=".3" stroke-dasharray="2 3"/><path d="{}" fill="{col}" stroke="#5a3a14" stroke-width="1.600"/><path d="{}" fill="none" stroke="#5a3a14" stroke-opacity=".35"/><path d="{}" fill="none" stroke="#5a3a14" stroke-opacity=".35"/><g transform="translate(-20 26) scale(1.300)">{}</g></g>{}</svg>"##,
        blob(&p, 1.26), blob(&p, 1.13), blob(&p, 1.0), blob(&p, 0.66), blob(&p, 0.4), mark(g.genre(), "#6b4a1e"), trek.unwrap_or_default()
    )
}

/// One page of the scroll.
fn leaf(t: usize, g: Memo<Game>, det: RwSignal<Option<Details>>, ext: RwSignal<Option<Page>>) -> AnyView {
    let c = ctx();
    let gg = g.get_untracked();
    let list = |l: Vec<(&'static str, String)>| view! { <dl class="led">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl> };
    match t {
        0 => (move || g.with(|g| {
            let i = g.info.clone().unwrap_or_default();
            let said = if g.minutes() == 0 { "No landing yet. Your ship hasn't touched this shore.".to_string() } else {
                format!("{} ashore{}.{}", hours(g.minutes()), if g.last > 0 { format!(", last landed {}", ago(g.last)) } else { String::new() }, match g.done() { Some(d) if d >= 1.0 => " Conquered.".into(), Some(d) => format!(" About {:.0}% of the main story.", d * 100.0), _ => String::new() })
            };
            view! {
                <div inner_html=inset(g)></div><p class="bear">{said}</p><p class="ds">{i.desc.clone()}</p>{i.wiki.then(|| view! { <small class="wk0">"From Wikipedia"</small> })}
                {list(vec![("Made by", i.dev), ("Published by", i.publ), ("Released", if i.release > 0 { full_date(i.release) } else { String::new() }), ("Critics", if g.critic > 0 { g.critic.to_string() } else { String::new() }), ("Players", if i.reviews > 0 { format!("{}% like it", i.review_pct) } else { String::new() }), ("You", g.score.map(|s| format!("{s} out of 10")).unwrap_or_default())])}
            }
        })).into_any(),
        1 => view! { <crate::alive::Alive g=g title="Weather out there" /><h5>"Captain's log"</h5><Note g=g /><Mine g=g /> }.into_any(),
        2 => view! { <Mypics id=gg.id.clone() title="Your own sketches" />{move || match det.get() {
            None => view! { <div class="skel"><i></i><i></i></div> }.into_any(),
            Some(d) => view! {
                <h5>"Letters from the harbour"</h5>
                {if d.news.is_empty() { view! { <p class="ds">"No letters lately."</p> }.into_any() } else { d.news.iter().enumerate().map(|(n, x)| view! { <div class="let up" style=format!("--n:{n}")><b>{x.title.clone()}</b><small>{format!("{}, {}", x.feed, date(x.date))}</small></div> }).collect_view().into_any() }}
                {(!d.shots.is_empty()).then(|| view! { <h5>"Sketches"</h5><div class="shots">{d.shots.iter().take(6).map(|s| view! { <img src=s.clone() alt="Screenshot" loading="lazy" /> }).collect_view()}</div> })}
            }.into_any(),
        }} }.into_any(),
        3 => view! {
            {move || g.with(|g| { let i = g.info.clone().unwrap_or_default(); let id = g.steam_id; (id > 0).then(|| view! {
                <h5>"What the traders ask"</h5>
                <div class="price"><b>{if i.price.is_empty() { "No price".into() } else { i.price.clone() }}</b>{(i.off > 0).then(|| view! { <s>{i.price_full.clone()}</s><em>{format!("{}% off", i.off)}</em> })}<button class="btn" on:click=move |_| api::send("open_store", api::SteamId { steam_id: id })>"Steam page"</button></div>
            }) })}
            {move || ext.get().as_ref().map(shops)}{move || ext.get().as_ref().map(more)}<crate::kin::Series g=g ext=ext /><crate::kin::Alike g=g />
            {move || (ext.with(|e| e.is_none()) && g.with(|g| g.steam_id == 0)).then(|| view! { <p class="ds">"No trader knows this island."</p> })}
        }.into_any(),
        4 => {
            let l = sessions(&gg.id);
            let top = l.iter().map(|s| s.secs).max().unwrap_or(1).max(1) as f64;
            view! {
                <h5>"Recent voyages"</h5>
                {if l.is_empty() { view! { <p class="ds">"Nothing logged yet. The clock starts by itself when you play."</p> }.into_any() } else {
                    view! { <div class="voy">{l.into_iter().take(14).map(|s| { let w = 10.0 + s.secs as f64 / top * 186.0; view! { <div><span>{date(s.start)}</span><svg viewBox="0 0 200 30" preserveAspectRatio="none" aria-hidden="true"><path d=format!("M2 24Q{:.0} -14 {w:.0} 24", w / 2.0) /></svg><b>{if s.secs < 60 { "<1 min".into() } else { hours(s.secs / 60) }}</b></div> } }).collect_view()}</div><p class="ds">"Time when you were away never counts."</p> }.into_any()
                }}
                {list(vec![("Total", hours(gg.minutes())), ("Last landed", ago(gg.last)), ("Started", day(&gg.started).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default()), ("Conquered", day(&gg.finished).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default())])}
                <crate::plus::Perf g=g title="How she sailed" />
                <Trophies g=g title="Deeds ashore" />
            }.into_any()
        }
        _ => (move || {
            let Some(d) = det.get() else { return view! { <div class="skel"><i></i><i></i></div> }.into_any() };
            if d.min.is_empty() && d.rec.is_empty() {
                return view! { <h5>"Will your ship carry it?"</h5><p class="ds">{if g.with(|g| !g.plats.is_empty() && !g.plats.iter().any(|p| p == "pc")) { "This one sails on a console." } else { "The store lists no requirements." }}</p> }.into_any();
            }
            view! { <h5>"Will your ship carry it?"</h5>{parts(&d, &c.snap.with_untracked(|s| s.pc.clone())).into_iter().map(|(k, a, b, mine, ok)| view! {
                <div class="rig"><div><b>{k}</b><span>{if mine.is_empty() { "Free space isn't checked".into() } else { mine }}</span></div>{ok.map(|ok| view! { <div class="wtr"><i style=if ok { "--w:86%" } else { "--w:30%;filter:hue-rotate(170deg)" }></i><em>{if ok { "Enough" } else { "Below what it needs" }}</em></div> })}<small>{format!("Needs {a}")}</small><small>{format!("Best with {b}")}</small></div>
            }).collect_view()} }.into_any()
        }).into_any(),
    }
}

/// Every game in one long list, sorted by sea, next to the scroll.
#[component]
fn Harbour(q: RwSignal<String>) -> impl IntoView {
    let c = ctx();
    let only = RwSignal::new(None::<usize>);
    let list = Memo::new(move |_| {
        let (t, w) = (now(), q.get().trim().to_lowercase());
        c.snap.with(|s| {
            let mut v: Vec<(usize, Game)> = s.games.iter().filter(|g| !g.hidden && (w.is_empty() || format!("{} {}", g.title, g.genre()).to_lowercase().contains(&w))).map(|g| (sea(g, t), g.clone())).filter(|x| only.get().is_none_or(|k| k == x.0)).collect();
            v.sort_by(|a, b| b.1.installed.cmp(&a.1.installed).then(b.1.last.cmp(&a.1.last)).then(b.1.minutes().cmp(&a.1.minutes())).then(a.1.title.cmp(&b.1.title)));
            v
        })
    });
    let names = [None, Some(0), Some(1), Some(2), Some(3), Some(4)];
    view! {
        <div class="hb">
            <header><h3>"Library Harbour"</h3><label class="qse"><span class="ico" inner_html=svg("find")></span><input placeholder="Find a game" spellcheck="false" aria-label="Find a game" prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e)) /></label><button class="btn" on:click=move |_| c.panel.set(Panel::Add(None))><span class="ico" inner_html=svg("add")></span>"Add a game"</button></header>
            <nav aria-label="Seas">{names.map(|k| view! { <button aria-current=move || (only.get() == k).to_string() on:click=move |_| only.set(k)>{k.map(|k| SEAS[k].0).unwrap_or("Every sea")}</button> }).collect_view()}</nav>
            <div class="hbl">
                {move || { let l = list.get(); if l.is_empty() { view! { <p class="ds">"No island by that name."</p> }.into_any() } else { l.into_iter().map(|(k, g)| {
                    let id = StoredValue::new(g.id.clone());
                    view! { <button class="ab" class:off=!g.installed class:on=move || c.sel.with(|s| id.with_value(|i| s == i)) on:focus=move |_| c.sel.set(id.get_value()) on:click=move |_| c.show(id.get_value()) style=format!("--c:{}", color(g.genre()))><i inner_html=svg(g.genre())></i><b>{g.title.clone()}{crate::join::tag(c, &g)}</b><span>{SEAS[k].0}</span><em>{if g.minutes() > 0 { hours(g.minutes()) } else { "–".into() }}</em></button> }
                }).collect_view().into_any() } }}
            </div>
        </div>
    }
}

/// Letters for people on the couch. What it types goes straight into the field behind it.
#[component]
fn Board(target: StoredValue<Option<HtmlElement>, LocalStorage>) -> impl IntoView {
    const ROWS: [&str; 5] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-", "çğıöşü?!:/"];
    let c = ctx();
    let value = move || {
        target.with_value(|t| {
            let t = t.as_ref()?;
            Some(match t.dyn_ref::<web_sys::HtmlInputElement>() {
                Some(i) => i.value(),
                None => t.dyn_ref::<web_sys::HtmlTextAreaElement>()?.value(),
            })
        })
        .unwrap_or_default()
    };
    let text = RwSignal::new(value());
    let caps = RwSignal::new(false);
    let fire = move |name: &str| {
        target.with_value(|t| {
            let Some(t) = t else { return };
            let i = web_sys::EventInit::new();
            i.set_bubbles(true);
            if let Ok(e) = web_sys::Event::new_with_event_init_dict(name, &i) {
                let _ = t.dispatch_event(&e);
            }
        })
    };
    let write = move |v: String| {
        target.with_value(|t| match t.as_ref().map(|t| (t.dyn_ref::<web_sys::HtmlInputElement>(), t.dyn_ref::<web_sys::HtmlTextAreaElement>())) {
            Some((Some(i), _)) => i.set_value(&v),
            Some((_, Some(a))) => a.set_value(&v),
            _ => {}
        });
        text.set(v);
        fire("input");
    };
    let add = move |k: &str| {
        let k = if caps.get_untracked() { k.to_uppercase() } else { k.to_string() };
        write(text.get_untracked() + &k);
        caps.set(false);
    };
    let done = move |_| {
        c.vk.set(false);
        fire("change");
        target.with_value(|t| if let Some(t) = t { let _ = t.focus(); });
    };
    let me = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(b) = me.get().and_then(|m| m.query_selector(".ky").ok().flatten()).and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
            let _ = b.focus();
        }
    });
    let many = target.with_value(|t| t.as_ref().is_some_and(|t| t.tag_name() == "TEXTAREA"));
    view! {
        <div class="avk" node_ref=me role="dialog" aria-label="Keyboard">
            <p>{move || { let t = text.get(); let n = t.chars().count(); if n > 70 { format!("…{}", t.chars().skip(n - 70).collect::<String>()) } else { t } }}<i></i></p>
            {ROWS.map(|r| view! { <div>{r.chars().map(|k| view! { <button class="ky" on:click=move |_| add(&k.to_string())>{move || if caps.get() { k.to_uppercase().to_string() } else { k.to_string() }}</button> }).collect_view()}</div> }).collect_view()}
            <div class="lw"><button class="up2" aria-pressed=move || caps.get().to_string() on:click=move |_| caps.update(|c| *c = !*c)>"Capital"</button><button class="spc" on:click=move |_| add(" ")>"Space"</button>{many.then(|| view! { <button on:click=move |_| add("\n")>"New line"</button> })}<button class="del" on:click=move |_| { let mut t = text.get_untracked(); t.pop(); write(t) }>"Delete"</button><button class="done" on:click=done>"Done"</button></div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(n: usize) -> Vec<(String, usize, f64)> {
        (0..n).map(|i| (i.to_string(), i * 7 % 5, 26.0 + (i % 9) as f64 * 4.0)).collect()
    }

    #[test]
    fn no_island_touches_another() {
        for n in [1, 5, 30, 64, 90] {
            let c = chart(&many(n));
            assert_eq!(c.isles.len(), n);
            let mut l: Vec<(f64, f64, f64)> = c.isles.iter().map(|i| (i.x, i.y, i.r)).collect();
            l.push((0.0, 0.0, 48.0));
            l.extend(PORTS.iter().map(|p| (p.3, p.4, 32.0)));
            for (i, a) in l.iter().enumerate() {
                for b in &l[..i] {
                    assert!(((a.0 - b.0) / 1.8).hypot(a.1 - b.1) > a.2 + b.2, "{n} islands: {a:?} {b:?}");
                }
            }
        }
        // one full sea next to nearly empty ones, too
        let odd: Vec<(String, usize, f64)> = (0..60).map(|i| (i.to_string(), if i < 45 { 3 } else { i % 5 }, 30.0)).collect();
        for l in [many(64), odd] {
            let s = chart(&l).seas;
            for (i, a) in s.iter().enumerate() {
                for b in &s[..i] {
                    assert!(a.x0 > b.x1 || b.x0 > a.x1 || a.y0 - 50.0 > b.y1 || b.y0 - 50.0 > a.y1, "{a:?} {b:?}");
                }
            }
        }
        assert!(chart(&[]).isles.is_empty());
    }

    #[test]
    fn every_island_can_be_reached_with_four_directions() {
        for n in [5, 40, 64] {
            let c = chart(&many(n));
            let l: Vec<(f64, f64)> = c.isles.iter().map(|i| (i.x, i.y)).chain(PORTS.iter().map(|p| (p.3, p.4))).collect();
            let (mut seen, mut todo) = (vec![0], vec![0]);
            while let Some(i) = todo.pop() {
                for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    if let Some(j) = ahead(&l, l[i], x, y).filter(|j| !seen.contains(j)) {
                        seen.push(j);
                        todo.push(j);
                    }
                }
            }
            assert_eq!(seen.len(), l.len(), "{n} islands");
        }
    }

    #[test]
    fn a_coast_stays_the_same() {
        assert_eq!(coast("Hades II", 30.0), coast("Hades II", 30.0));
        assert_ne!(coast("Hades II", 30.0), coast("Hades", 30.0));
    }
}
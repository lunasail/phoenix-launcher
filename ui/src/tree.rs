//! The Skill Tree itself.
use crate::join;
use crate::anim::*;
use crate::layout::*;
use crate::util::*;
use crate::{ctx, friends, mood, sky, Panel};
use leptos::prelude::*;
use shared::{Friend, Game};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;
use wasm_bindgen::JsCast;
use web_sys::Element;

const MODES: [&str; 3] = ["Genre", "Progress", "Store"];
fn key(mode: usize, g: &Game, t: i64) -> String {
    match mode {
        0 => g.genre().to_string(),
        1 => g.progress(t).to_string(),
        _ => g.src.clone(),
    }
}
fn order(mode: usize) -> &'static [&'static str] {
    match mode {
        0 => &GENRES,
        1 => &PROGRESS,
        _ => &STORES,
    }
}
/// The branches of a grouping, with the player's own among the genres.
fn grow(items: &[Item], mode: usize) -> Plan {
    if mode == 0 {
        plan(items, &mirror(items, &with_own(items.iter().map(|i| i.key.as_str()))))
    } else if mode == 1 {
        // from playing to finished: this order means something
        plan(items, order(mode))
    } else {
        plan(items, &mirror(items, order(mode)))
    }
}
fn radius(g: &Game) -> f64 {
    17.0 + g.hours().min(142.0) / 142.0 * 13.0
}

/// A plate wide enough for a logo.
pub fn plate(f: Form, w: f64, h: f64, q: f64) -> String {
    match f {
        // the same three sizes as the round signs: a pill, pointed ends, and stepped corners
        Form::Indie => return format!("M{0:.1} {1:.1}H{2:.1}A{h:.1} {h:.1} 0 0 1 {2:.1} {h:.1}H{0:.1}A{h:.1} {h:.1} 0 0 1 {0:.1} {1:.1}Z", -w + h, -h, w - h),
        Form::Aa => return format!("M{:.1} {:.1}H{:.1}L{:.1} 0L{:.1} {h:.1}H{:.1}L{:.1} 0Z", -w + 4.0, -h, w - 4.0, w + 7.0, w - 4.0, -w + 4.0, -w - 7.0),
        Form::Aaa => {
            let (x, y) = (w + 1.0, h + 1.0);
            return format!("M{:.1} {:.1}H{:.1}v{q}h{q}V{:.1}h-{q}v{q}H{:.1}v-{q}h-{q}V{:.1}h{q}Z", -x + q, -y, x - q, y - q, -x + q, -y + q);
        }
        _ => {}
    }
    format!("M{:.1} {:.1}H{:.1}a{q} {q} 0 0 1 {q} {q}V{:.1}a{q} {q} 0 0 1 -{q} {q}H{:.1}a{q} {q} 0 0 1 -{q} -{q}V{:.1}a{q} {q} 0 0 1 {q} -{q}Z", -w + q, -h, w - q, h - q, -w + q, -h + q)
}
/// The drawing inside one node, centred on 0,0.
fn art(g: &Game, dense: bool, mark: Option<char>, f: Form, season: Option<usize>, pals: &[Friend], loose: bool) -> String {
    let (r, c, off) = (radius(g) + if mark.is_some() { 5.0 } else { 0.0 }, color(g.genre()), !g.installed);
    let h = hash(&g.id);
    let (hi, lo) = (mix(c, "#ffffff", 0.18 + (h % 5) as f64 * 0.05), mix(c, "#10143a", 0.38 + (h / 7 % 4) as f64 * 0.07));
    let done = g.status == "Finished";
    // what the tracker knows keeps some of its colour, so a big tree stays readable from afar
    let mine = off && g.site > 0;
    let (edge, bed, sign) = if mine { (mix(c, "#39436e", 0.35), mix(c, "#10143a", 0.8), mix(c, "#dfe6ff", 0.35)) } else { ("#5a6386".into(), "#141938".into(), "#8d97bb".into()) };
    let ring = if off { &edge } else if done { "#f3d27a" } else if mark.is_some() { c } else { "#dfe6ff" };
    // art needs a calm ground
    let (hi, lo) = if mark.is_some() { (mix(c, "#0a0d1e", 0.55), mix(c, "#0a0d1e", 0.8)) } else { (hi, lo) };
    // a logo needs room to be read, so its node is a plate with the name on it
    let wide = (mark == Some('l')).then(|| (45.0 + (r - 22.0) * 0.9, 21.0 + (r - 22.0) * 0.42));
    let (sh, hl) = match wide {
        Some((w, h)) => (plate(f, w, h, if f == Form::Aaa { 6.0 } else { 9.0 }), plate(f, w + 8.0, h + 8.0, if f == Form::Aaa { 6.0 } else { 15.0 })),
        None => (shape(f, r), shape(f, r + 9.0)),
    };
    let mut s = format!(r##"<defs><radialGradient id="g{h}" cx=".35" cy=".28" r=".85"><stop offset="0" stop-color="{hi}"/><stop offset="1" stop-color="{lo}"/></radialGradient></defs><circle r="{:.0}" fill="transparent"/><path class="hl" d="{}"/><path class="bd" d="{sh}" fill="{}" stroke="{ring}" stroke-width="{}" {}/>"##, wide.map(|x| x.0 * 0.8).unwrap_or(r + 14.0), hl, if off { bed } else { format!("url(#g{h})") }, if off { 2.5 } else { 3.5 }, if off { r#"stroke-dasharray="5 4""# } else { "" });
    s += &match mark {
        Some('l') => wide.map(|(w, h)| crate::extras::logo(g, w * 2.0 - 13.0, h * 2.0 - 10.0)).unwrap_or_default(),
        Some(k) => crate::extras::mark(k, g, f, r),
        None => glyph(g.genre(), r / 19.0, if off { &sign } else { "#ffffff" }, 1.8),
    };
    if let Some(k) = season {
        let (t, w, y) = match wide {
            Some((w, h)) => (-h, w - 6.0, -h + 1.0),
            None if matches!(f, Form::Gem | Form::Aa) => (-r * 1.12, r * 0.56, -r * 0.56),
            None if f == Form::Indie => (-r, r * 0.72, -r * 0.7),
            None if f == Form::Aaa => (-r * 1.3, r * 0.62, -r * 0.8),
            None => (-r * 1.08, r * 0.935, -r * 0.54),
        };
        s += &mood::dress(k, &g.id, t, w, y);
    }
    if done {
        let (x, y) = wide.map(|(w, h)| (w - 3.0, -h + 3.0)).unwrap_or((r * 0.8, -r * 0.8));
        s += &format!(r##"<circle cx="{x:.1}" cy="{y:.1}" r="8" fill="#f3d27a"/><path d="M{:.1} {y:.1}l3 3 5 -5.5" stroke="#0d1122" stroke-width="2.5" fill="none"/>"##, x - 4.0);
    }
    if loose {
        let (x, y) = wide.map(|(w, h)| (w - 3.0, h - 1.0)).unwrap_or((r * 0.8, r * 0.75));
        s += &crate::join::sign(x, y);
    }
    s += &match wide {
        Some((w, h)) => friends::on_node(pals, -w + 7.0, -h),
        None => friends::on_node(pals, -r * 0.8, -r * 0.8),
    };
    if wide.is_some() {
        return s;
    }
    s += &format!(r#"<g class="lb" transform="translate(0 {:.1})"><g class="lbi"><text y="12" text-anchor="middle">{}</text></g></g>"#, r + 6.0, esc(&cut(&g.title, if dense { 16 } else { 20 })));
    s
}

fn edges(p: &Plan, foc: Option<&str>, there: &dyn Fn(&str) -> bool) -> String {
    let mut s = String::new();
    let lit = |k: &str| if foc == Some(k) { "in" } else { "" };
    for (i, b) in p.brs.iter().enumerate().filter(|_| !CLOSE) {
        if !p.nodes.iter().any(|n| n.b == i && there(&n.id)) {
            continue;
        }
        s += &format!(r#"<path class="e so {}" pathLength="1" d="M{:.1} {:.1}L{:.1} {:.1}" stroke="{}" stroke-width="5"/>"#, lit(&b.key), b.x * 0.52, b.y * 0.52, b.x, b.y, color(&b.key));
    }
    for n in p.nodes.iter().filter(|n| there(&n.id)) {
        let b = &p.brs[n.b];
        let (px, py) = n.p.map(|q| (p.nodes[q].x, p.nodes[q].y)).unwrap_or((b.x, b.y));
        let (cls, col, w, more) = if n.on { ("so", color(&b.key), 3.5, r#"pathLength="1" opacity=".75""#) } else { ("un", "#3f4a72", 2.0, r#"stroke-dasharray="4 7""#) };
        s += &format!(r#"<path class="e {cls} {}" d="M{px:.1} {py:.1}Q{:.1} {:.1} {:.1} {:.1}" stroke="{col}" stroke-width="{w}" {more}/>"#, lit(&b.key), (px + n.x) * 0.515, (py + n.y) * 0.515, n.x, n.y);
    }
    s
}

fn power(p: &Plan, id: &str) -> Option<(String, &'static str)> {
    let mut i = p.nodes.iter().position(|n| n.id == id)?;
    let b = &p.brs[p.nodes[i].b];
    let mut chain = vec![i];
    while let Some(q) = p.nodes[i].p {
        chain.push(q);
        i = q;
    }
    let (mut x, mut y) = (b.x, b.y);
    let mut d = if CLOSE { format!("M{x:.1} {y:.1}") } else { format!("M{:.1} {:.1}L{x:.1} {y:.1}", x * 0.52, y * 0.52) };
    for n in chain.iter().rev().map(|i| &p.nodes[*i]) {
        d += &format!("Q{:.1} {:.1} {:.1} {:.1}", (x + n.x) * 0.515, (y + n.y) * 0.515, n.x, n.y);
        (x, y) = (n.x, n.y);
    }
    Some((d, color(&b.key)))
}

type Pos = Rc<RefCell<HashMap<String, (f64, f64)>>>;

/// One moment of a branch opening from `dx, dy` away, with a little overshoot.
fn opening(e: &web_sys::SvgElement, dx: f64, dy: f64, t: f64) {
    let u = t - 1.0;
    let b = 1.0 + 2.2 * u * u * u + 1.2 * u * u;
    let s = e.style();
    if t >= 1.0 {
        let _ = (s.remove_property("transform"), s.remove_property("opacity"));
    } else {
        let _ = s.set_property("transform", &format!("translate({:.1}px,{:.1}px) scale({:.3})", dx * (1.0 - b), dy * (1.0 - b), 0.2 + 0.8 * b));
        let _ = s.set_property("opacity", &format!("{:.2}", (t * 3.0).min(1.0)));
    }
}
/// Every drawn element of one kind, by the name it carries.
fn named(root: &Element, what: &str, attr: &str) -> HashMap<String, Element> {
    let l = root.query_selector_all(what).unwrap();
    (0..l.length()).filter_map(|i| l.get(i)?.dyn_into::<Element>().ok()).filter_map(|e| Some((e.get_attribute(attr)?, e))).collect()
}
fn put(e: &Element, x: f64, y: f64) {
    let _ = e.set_attribute("transform", &format!("translate({x:.1} {y:.1})"));
}

#[component]
pub fn Tree() -> impl IntoView {
    let c = ctx();
    let mode = RwSignal::new(0usize);
    let foc = RwSignal::new(None::<String>);
    let plan_ = RwSignal::new(Plan::default());
    let drawn = RwSignal::new(Plan::default());
    // where the lines run while only a part of the tree is moving
    let flow = RwSignal::new(None::<Plan>);
    let phase = RwSignal::new("mv");
    // the star sign that is open, and the one under the pointer
    let gaze = RwSignal::new(None::<String>);
    let glance = RwSignal::new(None::<String>);
    let sized = Trigger::new();
    let svg = NodeRef::<leptos::svg::Svg>::new();
    let cam: Rc<RefCell<Option<Camera>>> = Default::default();
    let pos: Pos = Default::default();
    let hub_at: Pos = Default::default();
    let run = Rc::new(Cell::new(0u32));

    // who is on the tree: everything installed, then the tracker's, then the most played of the rest
    let list = move |m: usize| {
        let (t, pins) = (now(), c.pins.get());
        c.snap.with(|s| {
            roster(&s.games, s.settings.hide_un, s.settings.crowd, &s.settings.sift, &pins, |on| 42usize.saturating_sub(on).clamp(8, 24)).into_iter().map(|g| Item { id: g.id.clone(), key: key(m, g, t), on: g.installed }).collect::<Vec<_>>()
        })
    };
    let items = Memo::new(move |_| list(mode.get()));
    // room for all three groupings, so changing between them keeps the view still and "You" in place
    let lists = [0, 1, 2].map(|m| Memo::new(move |_| list(m)));
    let room = Memo::new(move |_| {
        (0..MODES.len())
            .flat_map(|m| {
                let p = lists[m].with(|l| grow(l, m));
                p.nodes.iter().map(|n| (n.x, n.y)).chain(p.brs.iter().map(|b| (b.x, b.y))).collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    });
    // star pictures stand still while the grouping changes, because they keep clear of all of them
    let cons = Memo::new(move |_| c.snap.with(|s| if s.settings.stars { sky::cons(&s.games) } else { vec![] }));
    // a sign, where it is, and the game it belongs to: the oldest of its series on the tree
    let pics = Memo::new(move |_| {
        let l = cons.get();
        if l.is_empty() {
            return vec![];
        }
        if !sky::DEEP {
            let n = l.len();
            return l.into_iter().zip(room.with(|r| sky::spots(r, n))).map(|(k, p)| (k, p, None)).collect::<Vec<_>>();
        }
        drawn.with(|d| {
            // names hang below the games
            let mut busy: Vec<(f64, f64)> = d.nodes.iter().map(|n| (n.x, n.y)).chain(d.nodes.iter().map(|n| (n.x, n.y + 48.0))).chain(d.brs.iter().flat_map(|b| [(b.x, b.y), (b.x, b.y + 55.0)])).collect();
            let mut out = vec![];
            for k in l {
                let Some(n) = k.ids.iter().find_map(|i| d.nodes.iter().find(|n| n.id == *i)) else { continue };
                let g = (n.x, n.y);
                let p = sky::beside(g, &busy.iter().copied().filter(|b| *b != g).collect::<Vec<_>>());
                busy.push(p);
                out.push((k, p, Some(g)));
            }
            out
        })
    });
    let small = Memo::new(move |_| if sky::DEEP { sky::DOWN } else { room.with(|r| sky::size(r)) });
    // the tree growing: how many games are there, and the order they came in
    let lap = RwSignal::new(None::<usize>);
    let queue = RwSignal::new(Vec::<sky::Step>::new());
    let turn = Memo::new(move |_| queue.with(|q| q.iter().enumerate().map(|(i, x)| (x.0.clone(), i)).collect::<HashMap<_, _>>()));
    let going = Memo::new(move |_| lap.with(|l| l.is_some()));
    let there = move |id: &str| lap.get().is_none_or(|n| turn.with(|t| t.get(id).is_some_and(|i| *i < n)));
    let season = Memo::new(move |_| mood::now_season(c));
    let dense = Memo::new(move |_| items.with(|i| i.len() > 30));

    let fit = {
        let cam = cam.clone();
        move |p: &Plan, only: Option<&str>| {
            let cam = cam.borrow();
            let Some(cam) = cam.as_ref() else { return };
            let (w, h) = cam.size();
            let Some(only) = only else {
                let (x, y, vw) = room.with_untracked(|r| frame(r.iter().copied(), w, h));
                return cam.fly(x, y, vw);
            };
            let hit = |b: usize| p.brs[b].key == only;
            let pts = p.nodes.iter().filter(|n| hit(n.b)).map(|n| (n.x, n.y)).chain(p.brs.iter().enumerate().filter(|(i, _)| hit(*i)).map(|(_, b)| (b.x, b.y)));
            let (x, y, vw) = frame(pts, w, h);
            cam.fly(x, y, vw.max(820.0));
        }
    };

    // old branches fold in, games glide round the centre on arcs, new branches open, then the lines draw
    let regroup = {
        let (pos, hub_at, run, fit) = (pos.clone(), hub_at.clone(), run.clone(), fit.clone());
        move |next: Plan, fly: bool| {
            flow.set(None);
            let me = run.get() + 1;
            run.set(me);
            let first = plan_.with_untracked(|p| p.nodes.is_empty());
            phase.set("mv");
            let (pos, hub_at, run, fit) = (pos.clone(), hub_at.clone(), run.clone(), fit.clone());
            let go = move || {
                if run.get() != me {
                    return;
                }
                plan_.set(next.clone());
                foc.set(None);
                phase.set("mv hub");
                if fly {
                    gaze.set(None);
                    fit(&next, None);
                }
                request_animation_frame(move || {
                    let Some(root) = svg.try_get_untracked().flatten() else { return };
                    let root: &Element = root.unchecked_ref();
                    let polar = |x: f64, y: f64| (y.atan2(x / X), (x / X).hypot(y));
                    let found = named(root, ".nd", "data-id");
                    let brs = named(root, ".br", "data-key");
                    hub_at.borrow_mut().clear();
                    for b in &next.brs {
                        if let Some(e) = brs.get(&b.key) {
                            put(e, b.x, b.y);
                        }
                        hub_at.borrow_mut().insert(b.key.clone(), (b.x, b.y));
                    }
                    // new branches open from the centre with a little overshoot, one after the other
                    let hubs: Vec<(web_sys::SvgElement, f64, f64, f64)> = {
                        let l = root.query_selector_all(".bri").unwrap();
                        (0..l.length())
                            .filter_map(|i| l.get(i)?.dyn_into::<web_sys::SvgElement>().ok())
                            .map(|e| {
                                let v = |k: &str| e.style().get_property_value(k).ok().and_then(|v| v.trim_end_matches("px").parse::<f64>().ok()).unwrap_or(0.0);
                                let (x, y, i) = (v("--dx"), v("--dy"), v("--i"));
                                (e, x, y, i * 0.06)
                            })
                            .collect()
                    };
                    let open = move |p: f64| {
                        for (e, dx, dy, wait) in &hubs {
                            opening(e, *dx, *dy, ((p - wait) / 0.7).clamp(0.0, 1.0));
                        }
                    };
                    open(0.0);
                    let n = next.nodes.len().max(1) as f64;
                    let moves: Vec<_> = next
                        .nodes
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| {
                            let e = found.get(&o.id)?.clone();
                            let b = polar(o.x, o.y);
                            let a = pos.borrow().get(&o.id).map(|p| polar(p.0, p.1)).unwrap_or((b.0 - 0.5, 40.0));
                            let turn = (b.0 - a.0 + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                            Some((o.id.clone(), e, (o.x, o.y), a, b.1, turn, i as f64 / n * 0.34))
                        })
                        .collect();
                    let run2 = run.clone();
                    let end = next.clone();
                    let run3 = run.clone();
                    tween(
                        if first { 1200.0 } else { 900.0 },
                        move |p| {
                            if run2.get() != me {
                                return;
                            }
                            open(p);
                            let mut at = pos.borrow_mut();
                            for (id, e, to, a, r1, turn, wait) in &moves {
                                let t = smooth((p - wait) / 0.66);
                                let (x, y) = if t >= 1.0 {
                                    *to
                                } else {
                                    let (ang, r) = (a.0 + turn * t, a.1 + (r1 - a.1) * t + (std::f64::consts::PI * t).sin() * 26.0);
                                    (ang.cos() * r * X, ang.sin() * r)
                                };
                                put(e, x, y);
                                at.insert(id.clone(), (x, y));
                            }
                        },
                        move || {
                            if run3.get() != me {
                                return;
                            }
                            drawn.set(end);
                            phase.set("grow");
                            // the lines draw themselves: one value on their group moves them all
                            let lines = svg.try_get_untracked().flatten().and_then(|s| s.unchecked_ref::<Element>().query_selector(".ted").ok().flatten()).and_then(|e| e.dyn_into::<web_sys::SvgElement>().ok());
                            let draw = move |p: f64| {
                                let Some(l) = &lines else { return };
                                let s = l.style();
                                if p >= 1.0 {
                                    let _ = (s.remove_property("stroke-dashoffset"), s.remove_property("stroke-opacity"));
                                } else {
                                    let _ = s.set_property("stroke-dashoffset", &format!("{:.3}", 1.0 - smooth(p)));
                                    let _ = s.set_property("stroke-opacity", &format!("{:.2}", (p * 1.6 - 0.6).max(0.0)));
                                }
                            };
                            draw(0.0);
                            tween(600.0, draw, move || {
                                if run3.get() == me {
                                    phase.set("")
                                }
                            });
                        },
                    );
                });
            };
            if first || calm() {
                go()
            } else {
                set_timeout(go, Duration::from_millis(160))
            }
        }
    };

    // in the same grouping only what gets another place moves, everything else stays and can be clicked
    let shift = {
        let (pos, hub_at, run, fit) = (pos.clone(), hub_at.clone(), run.clone(), fit.clone());
        move |next: Plan, fly: bool| {
            let me = run.get() + 1;
            run.set(me);
            let old: HashMap<String, String> = plan_.with_untracked(|p| p.nodes.iter().map(|n| (n.id.clone(), p.brs[n.b].key.clone())).collect());
            let hop: HashSet<String> = next.nodes.iter().filter(|n| old.get(&n.id).is_some_and(|k| *k != next.brs[n.b].key)).map(|n| n.id.clone()).collect();
            let (games, hubs) = (pos.borrow().clone(), {
                let mut h = hub_at.borrow_mut();
                h.retain(|k, _| next.brs.iter().any(|b| b.key == *k));
                h.clone()
            });
            flow.set(Some(partway(&next, &games, &hubs, &hop, 0.0)));
            plan_.set(next.clone());
            if foc.with_untracked(|f| f.as_ref().is_some_and(|k| !next.brs.iter().any(|b| b.key == *k))) {
                foc.set(None);
            }
            phase.set("part");
            if fly {
                gaze.set(None);
                foc.set(None);
                fit(&next, None);
            }
            let (pos, hub_at, run) = (pos.clone(), hub_at.clone(), run.clone());
            request_animation_frame(move || {
                let Some(root) = svg.try_get_untracked().flatten() else { return };
                let root: &Element = root.unchecked_ref();
                let (found, brs) = (named(root, ".nd", "data-id"), named(root, ".br", "data-key"));
                let fresh: Vec<_> = next.brs.iter().filter(|b| !hubs.contains_key(&b.key)).filter_map(|b| Some((brs.get(&b.key)?.query_selector(".bri").ok()??.dyn_into::<web_sys::SvgElement>().ok()?, -b.x, -b.y))).collect();
                let (run2, end) = (run.clone(), next.clone());
                let step = {
                    let (hub_at, next) = (hub_at.clone(), next.clone());
                    move |t: f64| {
                        if run.get() != me {
                            return;
                        }
                        let p = partway(&next, &games, &hubs, &hop, smooth(t));
                        for (e, dx, dy) in &fresh {
                            opening(e, *dx, *dy, t);
                        }
                        let (mut at, mut hub_at) = (pos.borrow_mut(), hub_at.borrow_mut());
                        for n in &p.nodes {
                            if at.insert(n.id.clone(), (n.x, n.y)) != Some((n.x, n.y)) || t == 0.0 {
                                if let Some(e) = found.get(&n.id) {
                                    put(e, n.x, n.y);
                                }
                            }
                        }
                        for b in p.brs.iter().filter(|b| hubs.contains_key(&b.key)) {
                            if let Some(e) = brs.get(&b.key) {
                                put(e, b.x, b.y);
                            }
                            hub_at.insert(b.key.clone(), (b.x, b.y));
                        }
                        drop((at, hub_at));
                        flow.set(Some(p));
                    }
                };
                step(0.0);
                tween(750.0, step, move || {
                    if run2.get() == me {
                        hub_at.borrow_mut().extend(end.brs.iter().map(|b| (b.key.clone(), (b.x, b.y))));
                        drawn.set(end);
                        flow.set(None);
                        phase.set("");
                    }
                });
            });
        }
    };

    Effect::new({
        let (cam, fit, run) = (cam.clone(), fit.clone(), run.clone());
        move |old: Option<(usize, usize)>| {
            let Some(el) = svg.get() else { return old.unwrap_or_default() };
            if cam.borrow().is_none() {
                let mut k = Camera::new(el.unchecked_into());
                k.swift = true;
                k.jump(0.0, 0.0, 900.0);
                *cam.borrow_mut() = Some(k);
                let (cam, fit) = (cam.clone(), fit.clone());
                let h = window_event_listener(leptos::ev::resize, move |_| {
                    if let Some(c) = cam.borrow().as_ref() {
                        c.redraw()
                    }
                    if gaze.get_untracked().is_some() {
                        sized.notify()
                    } else if foc.get_untracked().is_none() {
                        plan_.with_untracked(|p| fit(p, None))
                    }
                });
                on_cleanup(move || h.remove());
            }
            let m = mode.get();
            let p = items.with(|i| grow(i, m));
            let sig = (m, p.nodes.len());
            // not while the tree is still unfolding
            let whole = plan_.with_untracked(|o| o.nodes.is_empty()) || old.is_none_or(|o| o.0 != m) || phase.get_untracked().starts_with("mv");
            let p = if whole { p } else { plan_.with_untracked(|o| settle(o, p)) };
            if p.nodes.is_empty() {
                // the filter can take everything off, which also calls off a move that is still going on
                run.set(run.get() + 1);
                flow.set(None);
                plan_.set(Plan::default());
                drawn.set(Plan::default());
                foc.set(None);
                gaze.set(None);
            } else if plan_.with_untracked(|o| *o != p) {
                if whole {
                    regroup(p, old != Some(sig))
                } else {
                    // the view only moves along when the tree got clearly bigger or smaller
                    shift(p, old.is_some_and(|o| o.1.abs_diff(sig.1) > 2))
                }
            }
            sig
        }
    });

    // flying to a game picked somewhere else, such as the search box
    Effect::new({
        let cam = cam.clone();
        move |_| {
            let Some(id) = c.fly.get() else { return };
            if let (Some(cam), Some(p)) = (cam.borrow().as_ref(), pos.borrow().get(&id)) {
                foc.set(None);
                gaze.set(None);
                cam.fly(p.0, p.1, cam.target()[2].min(1250.0));
            }
        }
    });

    let inside = Memo::new(move |_| {
        let k = foc.get()?;
        Some(plan_.with(|p| p.nodes.iter().filter(|n| p.brs[n.b].key == k).map(|n| n.id.clone()).collect::<HashSet<_>>()))
    });
    let zoom_to = {
        let fit = fit.clone();
        move |k: Option<String>| {
            foc.set(k.clone());
            gaze.set(None);
            plan_.with_untracked(|p| fit(p, k.as_deref()));
        }
    };
    let zoom_to = StoredValue::new_local(zoom_to);
    let camv = StoredValue::new_local(cam.clone());
    // the open sign, and where it is
    let sign = Memo::new(move |_| {
        let name = gaze.get()?;
        pics.with(|l| l.iter().find(|x| x.0.name == name).map(|x| (x.0.clone(), x.1)))
    });
    let open = move |name: String| {
        if !sky::DEEP {
            return crate::kin::all_series(c);
        }
        if gaze.get_untracked().as_ref() == Some(&name) {
            return zoom_to.with_value(|f| f(None));
        }
        foc.set(None);
        gaze.set(Some(name));
    };
    // the view stays on it, also when the tree or the window changes
    Effect::new(move |_| {
        sized.track();
        let Some((k, at)) = sign.get() else { return };
        camv.with_value(|c| if let Some(c) = c.borrow().as_ref() {
            let (w, h) = c.size();
            let (x, y, vw) = frame(sky::orbit(k.ids.len()).into_iter(), w, h);
            c.fly(at.0 + x * sky::DOWN, at.1 + y * sky::DOWN, vw * sky::DOWN)
        })
    });
    let watch = move |_| {
        zoom_to.with_value(|f| f(None));
        leptos::task::spawn_local(async move {
            let first = crate::api::call::<HashMap<String, i64>>("firsts", crate::api::None_ {}).await.unwrap_or_default();
            let ids: HashSet<String> = plan_.with_untracked(|p| p.nodes.iter().map(|n| n.id.clone()).collect());
            let q = c.snap.with_untracked(|s| sky::line_up(&s.games.iter().filter(|g| ids.contains(&g.id)).collect::<Vec<_>>(), &first, now()));
            if q.iter().filter(|x| x.1 > 0).count() < 2 {
                return c.say("Phoenix doesn't know yet when you first played your games.");
            }
            queue.set(q);
            lap.set(Some(0));
        });
    };
    // another grouping or filter ends it
    Effect::new(move |_| { items.track(); lap.set(None) });
    let zoom = move |f: f64| {
        camv.with_value(|c| {
            if let Some(c) = c.borrow().as_ref() {
                c.zoom(f, c.ax(), 0.5)
            }
        })
    };

    // dragging the view
    let hold = StoredValue::new_local(None::<(f64, f64, f64, bool)>);
    let dragged = StoredValue::new_local(false);
    let down = move |e: web_sys::PointerEvent| {
        if e.button() == 0 {
            dragged.set_value(false);
            hold.set_value(Some((e.client_x() as f64, e.client_y() as f64, clock(), false)));
        }
    };
    let mv = move |e: web_sys::PointerEvent| {
        let Some((x, y, t, on)) = hold.get_value() else { return };
        let (nx, ny) = (e.client_x() as f64, e.client_y() as f64);
        if !on && (nx - x).hypot(ny - y) < 6.0 {
            return;
        }
        camv.with_value(|c| {
            let c = c.borrow();
            let Some(c) = c.as_ref() else { return };
            if !on {
                c.grab();
                let _ = c.el.set_pointer_capture(e.pointer_id());
                dragged.set_value(true);
            } else {
                c.drag(nx - x, ny - y, (clock() - t) / 1000.0);
            }
        });
        hold.set_value(Some((nx, ny, clock(), true)));
    };
    let up = move |_: web_sys::PointerEvent| {
        if let Some((_, _, t, true)) = hold.get_value() {
            camv.with_value(|c| {
                if let Some(c) = c.borrow().as_ref() {
                    c.throw((clock() - t) / 1000.0)
                }
            })
        }
        hold.set_value(None);
    };
    let wheel = move |e: web_sys::WheelEvent| {
        e.prevent_default();
        camv.with_value(|c| {
            let c = c.borrow();
            let Some(c) = c.as_ref() else { return };
            // the picture itself may be on the move, its frame stands still
            let r = c.el.parent_element().unwrap_or_else(|| c.el.clone()).get_bounding_client_rect();
            let f = (e.delta_y().clamp(-120.0, 120.0) * 0.0014).exp();
            c.zoom(f, (e.client_x() as f64 - r.left()) / r.width(), (e.client_y() as f64 - r.top()) / r.height());
        });
    };

    // arrow keys walk the tree
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        let typing = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA"));
        if typing || c.panel.get_untracked() != Panel::None || e.ctrl_key() || c.atlas.get_untracked() {
            return;
        }
        let (dx, dy) = match e.key().as_str() {
            "ArrowLeft" => (-1.0, 0.0),
            "ArrowRight" => (1.0, 0.0),
            "ArrowUp" => (0.0, -1.0),
            "ArrowDown" => (0.0, 1.0),
            "+" | "=" => return zoom(0.72),
            "-" => return zoom(1.38),
            "Escape" if lap.get_untracked().is_some() => return lap.set(None),
            "Escape" => return zoom_to.with_value(|f| f(None)),
            _ => return,
        };
        e.prevent_default();
        let next = drawn.with_untracked(|p| {
            let me = p.nodes.iter().find(|n| n.id == c.sel.get_untracked())?;
            p.nodes
                .iter()
                .filter_map(|n| {
                    let (x, y) = ((n.x - me.x) / X, n.y - me.y);
                    let (along, side) = (x * dx + y * dy, (x * dy).abs() + (y * dx).abs());
                    (along > 8.0).then(|| (along + side * 2.2, n.id.clone()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|x| x.1)
        });
        if let Some(n) = next {
            c.sel.set(n.clone());
            c.fly.set(Some(n));
        }
    });
    on_cleanup(move || keys.remove());

    let enter = |f: Box<dyn Fn()>| {
        move |e: web_sys::KeyboardEvent| {
            if e.key() == "Enter" || e.key() == " " {
                e.prevent_default();
                f()
            }
        }
    };
    let line = Memo::new(move |_| {
        let id = c.sel.get();
        flow.with(|f| match f { Some(p) => power(p, &id), None => drawn.with(|p| power(p, &id)) })
    });
    let total = move || c.snap.with(|s| commas(s.games.iter().map(|g| g.minutes()).sum::<u64>() / 60));
    let stars: String = (0..90).map(|i: i32| format!(r##"<circle class="st" style="--d:{}s" cx="{}" cy="{}" r="{}" fill="#fff" opacity="{:.2}"/>"##, i % 9, (i as f64 * 337.7 % 3000.0 - 1500.0) as i32, (i as f64 * 191.3 % 2000.0 - 1000.0) as i32, if i % 7 == 0 { 2.2 } else { 1.2 }, 0.12 + (i % 5) as f64 * 0.07)).collect();

    let bar = move || {
        if let Some((k, _)) = sign.get() {
            return view! {
                <b style:color=if k.done { "#f3d27a" } else { "#c3cdf5" }>{k.name}</b>
                <span>{k.sub}</span>
                <button class="lk" on:click=move |_| crate::kin::all_series(c)>"All series"</button>
                <button class="lk" on:click=move |_| zoom_to.with_value(|f| f(None))>"Show whole tree"</button>
            }.into_any();
        }
        let f = foc.get();
        let f2 = f.clone();
        let col = f.as_deref().map(color).unwrap_or("#f3d27a");
        let m = mode.get();
        let t = now();
        let (n, h, d, more) = c.snap.with(|s| {
            let l: Vec<&Game> = s.games.iter().filter(|g| !g.hidden && f.as_ref().is_none_or(|k| key(m, g, t) == *k)).collect();
            let shown = items.with(|i| i.iter().filter(|x| f.as_ref().is_none_or(|k| x.key == *k)).count());
            (l.len(), l.iter().map(|g| g.minutes()).sum::<u64>() / 60, l.iter().filter(|g| g.status == "Finished").count(), l.len().saturating_sub(shown))
        });
        let level = if f.is_some() { ((h as f64).sqrt() * 1.3) as u64 } else { ((h as f64 * 10.0 + d as f64 * 250.0).sqrt() / 3.0) as u64 };
        view! {
            <b style:color=if f.is_some() { col } else { "#fff" }>{f.clone().unwrap_or("Your whole tree".into())}</b>
            <span>{format!("Level {level}, {d} of {n} finished, {} h", commas(h))}</span>
            <div class="xp"><i style=format!("transform:scaleX({:.3});background:{col}", d as f64 / n.max(1) as f64)></i></div>
            {(more > 0).then(|| view! { <button class="lk" on:click=move |_| { c.find.set(f2.clone().unwrap_or_default()); c.panel.set(Panel::Search) }>{format!("{more} more in search")}</button> })}
            {f.map(|_| view! { <button class="lk" on:click=move |_| zoom_to.with_value(|f| f(None))>"Show whole tree"</button> })}
        }.into_any()
    };

    view! {
        <div class="tr2">
            <mood::Air />
            <svg node_ref=svg class="tsv" class:foc=move || foc.with(|f| f.is_some()) class:gaz=move || gaze.with(|g| g.is_some()) class:dense=move || dense.get() class:lap=move || lap.get().is_some() data-ph=move || phase.get()
                role="group" aria-label="Skill tree of your games" on:pointerdown=down on:pointermove=mv on:pointerup=up on:pointercancel=up on:wheel=wheel>
                <rect class="tgr" x="-9000" y="-9000" width="18000" height="18000"></rect>
                <g inner_html=format!(r##"<defs><radialGradient id="tgl"><stop offset="0" style="stop-color:var(--hu,#5f7bff)" stop-opacity=".35"/><stop offset="1" style="stop-color:var(--hu,#5f7bff)" stop-opacity="0"/></radialGradient><radialGradient id="shade"><stop offset="0" stop-opacity=".88"/><stop offset=".45" stop-opacity=".78"/><stop offset=".72" stop-opacity=".4"/><stop offset="1" stop-opacity="0"/></radialGradient></defs>{stars}<circle r="360" fill="url(#tgl)"/><g class="wheel"><circle r="112" fill="none" stroke="var(--hu,#f3d27a)" stroke-opacity=".3" stroke-dasharray="2 9" stroke-width="3"/></g>"##)></g>
                <g class="kln">{move || pics.get().into_iter().filter_map(|(k, p, g)| Some((sky::thread(g?, p, k.done), k.name))).map(|(s, n)| view! { <g class="kl1" class:hot=move || glance.with(|g| g.as_ref() == Some(&n)) inner_html=s></g> }).collect_view()}</g>
                <g class="ted" inner_html=move || foc.with(|f| flow.with(|w| match w { Some(p) => edges(p, f.as_deref(), &there), None => drawn.with(|p| edges(p, f.as_deref(), &there)) }))></g>
                <g class="cons">{move || pics.get().into_iter().enumerate().map(|(i, (k, (x, y), _))| view! {
                    <g class="cst" class:deep=sky::DEEP class:me={ let n = k.name.clone(); move || gaze.with(|g| g.as_ref() == Some(&n)) } class:dn=k.done tabindex="0" role="button" aria-label=format!("{}, {}", k.name, k.sub) transform=format!("translate({x:.0} {y:.0}) scale({:.2})", small.get_untracked()) style=format!("--n:{i}") on:pointerenter={ let n = k.name.clone(); move |_| glance.set(Some(n.clone())) } on:pointerleave=move |_| glance.set(None) on:focus={ let n = k.name.clone(); move |_| glance.set(Some(n.clone())) } on:blur=move |_| glance.set(None) on:click={ let n = k.name.clone(); move |_| if !dragged.get_value() { open(n.clone()) } } on:keydown=enter({ let n = k.name.clone(); Box::new(move || open(n.clone())) })><g class="ni" inner_html=sky::draw(&k)></g></g>
                }).collect_view()}</g>
                <path class="tpw" fill="none" stroke-width="5" stroke-linecap="round" stroke-dasharray="3 16" d=move || line.get().map(|l| l.0).unwrap_or_default() stroke=move || line.get().map(|l| l.1).unwrap_or("none")></path>
                <g>
                    <For each=move || plan_.with(|p| p.brs.clone()) key=|b| b.key.clone() children=move |b| {
                        let k = b.key.clone();
                        let spot = Memo::new(move |_| plan_.with(|p| p.brs.iter().find(|x| x.key == k).map(|x| (x.x, x.y))).unwrap_or((b.x, b.y)));
                        let col = color(&b.key);
                        let (k1, k2, k3) = (b.key.clone(), b.key.clone(), b.key.clone());
                        let toggle = move |k: &String| {
                            let k = (foc.get_untracked().as_ref() != Some(k)).then(|| k.clone());
                            zoom_to.with_value(|f| f(k))
                        };
                        let key1 = b.key.clone();
                        let key2 = b.key.clone();
                        let yet = Memo::new(move |_| lap.get().is_some() && plan_.with(|p| !p.nodes.iter().any(|n| p.brs[n.b].key == key2 && there(&n.id))));
                        let ring = move || {
                            let (m, t) = (mode.get(), now());
                            let (n, d) = c.snap.with(|s| s.games.iter().filter(|g| !g.hidden && key(m, g, t) == key1).fold((0, 0), |a, g| (a.0 + 1, a.1 + (g.status == "Finished") as i32)));
                            format!("{} 100", d * 100 / n.max(1))
                        };
                        view! {
                            <g class="br" class:yet=move || yet.get() class:in=move || foc.with(|f| f.as_ref() == Some(&k1)) tabindex="0" role="button" data-key=b.key.clone() aria-label=format!("{} branch", b.key) transform=move || { let (x, y) = spot.get(); format!("translate({x:.1} {y:.1})") }
                                on:click=move |_| if !dragged.get_value() { toggle(&k2) } on:keydown=enter(Box::new(move || toggle(&k3)))>
                                <g class="bri" style:--dx=move || format!("{:.0}px", -spot.get().0) style:--dy=move || format!("{:.0}px", -spot.get().1) style:--i=(hash(&b.key) % 6).to_string()>
                                    <g class="ni">
                                        <circle r="27" fill="#0d1122" stroke=col stroke-opacity=".3" stroke-width="5"></circle>
                                        <circle r="27" fill="none" stroke=col stroke-width="5" pathLength="100" stroke-dasharray=ring transform="rotate(-90)"></circle>
                                        <g inner_html=glyph(&b.key, 1.0, col, 2.0)></g>
                                    </g>
                                    <g class="lb" inner_html=format!(r#"<g class="lbi"><text class="bn" y="45" text-anchor="middle" fill="{col}">{}</text></g>"#, b.key)></g>
                                </g>
                            </g>
                        }
                    } />
                </g>
                <g>
                    <For each=move || plan_.with(|p| p.nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>()) key=|i| i.clone() children=move |id| {
                        let i = id.clone();
                        let g = Memo::new(move |_| c.snap.with(|s| s.games.iter().find(|g| g.id == i).cloned().unwrap_or_default()));
                        let j = id.clone();
                        let me = id.clone();
                        let yet = Memo::new(move |_| !there(&me));
                        let pals = Memo::new(move |_| friends::on(c, &j));
                        let (i1, i2, i3, i4, i5, i6) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
                        view! {
                            <g class="nd" class:yet=move || yet.get() data-id=id tabindex="0" role="button" aria-label=move || g.with(|g| format!("{}, {}", g.title, place(g)))
                                class:of=move || g.with(|g| !g.installed) class:on=move || c.sel.with(|s| *s == i1) class:in=move || inside.with(|s| s.as_ref().is_some_and(|s| s.contains(&i2)))
                                class:boom=move || c.boom.with(|b| b.as_ref() == Some(&i3)) class:live=move || c.now.with(|n| n.as_ref().is_some_and(|n| n.id == i4))
                                on:click=move |e| if !dragged.get_value() { c.sel.set(i5.clone()); if join::on_sign(&e) { c.join.set(Some(i5.clone())) } } on:dblclick=move |_| c.start(g.get_untracked()) on:keydown=enter(Box::new(move || c.sel.set(i6.clone())))>
                                <g class="ni" inner_html=move || g.with(|g| art(g, dense.get(), c.mark(g), c.form(g), season.get(), &pals.get(), c.loose(g)))></g>
                            </g>
                        }
                    } />
                </g>
                <g class="orbs" transform=move || sign.get().map(|(_, at)| format!("translate({:.1} {:.1}) scale({})", at.0, at.1, sky::DOWN)).unwrap_or_default()>{move || sign.get().map(|(k, _)| { let around = sky::orbit(k.ids.len()); k.ids.into_iter().zip(around).enumerate().map(|(i, (id, p))| {
                    let j = id.clone();
                    let g = Memo::new(move |_| c.snap.with(|s| s.games.iter().find(|g| g.id == j).cloned().unwrap_or_default()));
                    let (i1, i2, i3) = (id.clone(), id.clone(), id);
                    view! {
                        <path class="orl" d={ let k = 146.0 / p.0.hypot(p.1).max(146.0); format!("M{:.1} {:.1}L{:.1} {:.1}", p.0 * k, p.1 * k, p.0, p.1) }></path>
                        <g class="nd orb" class:of=move || g.with(|g| !g.installed) class:on=move || c.sel.with(|s| *s == i1) style=format!("--n:{i}") transform=format!("translate({:.1} {:.1})", p.0, p.1) tabindex="0" role="button" aria-label=move || g.with(|g| format!("{}, {}", g.title, place(g)))
                            on:click=move |e| if !dragged.get_value() { c.sel.set(i2.clone()); if join::on_sign(&e) { c.join.set(Some(i2.clone())) } } on:dblclick=move |_| c.start(g.get_untracked()) on:keydown=enter(Box::new(move || c.sel.set(i3.clone())))>
                            <g class="obi"><g class="ni" inner_html=move || g.with(|g| art(g, false, c.mark(g), c.form(g), None, &[], c.loose(g)))></g></g>
                        </g>
                    }
                }).collect_view() })}</g>
                <g class="cln">{move || glance.get().filter(|n| sky::DEEP && gaze.with(|g| g.as_ref() != Some(n))).and_then(|n| pics.with(|l| l.iter().find(|x| x.0.name == n).map(|x| (x.0.clone(), x.1)))).map(|(k, p)| view! { <g transform=format!("translate({:.1} {:.1})", p.0, p.1 + 30.0)><g class="lbi"><text y="12" text-anchor="middle">{k.name}</text><text class="cs2" y="28" text-anchor="middle">{k.sub}</text></g></g> })}</g>
                <g class="you" tabindex="0" role="button" aria-label="Show the whole tree" on:click=move |_| if !dragged.get_value() { zoom_to.with_value(|f| f(None)) } on:keydown=enter(Box::new(move || zoom_to.with_value(|f| f(None))))>
                    <g class="ni"><circle r="76"></circle><text y="-5" text-anchor="middle">"You"</text><text class="s" y="27" text-anchor="middle">{move || format!("{} h", total())}</text></g>
                </g>
            </svg>
            <div class="ttop"><crate::parts::Seg cls="tmod" label="Group branches by" items=MODES.iter().map(|m| m.to_string()).collect() at=Signal::derive(move || mode.get()) pick=Callback::new(move |i| mode.set(i)) /><Sift /></div>
            {move || items.with(|i| i.is_empty()).then(|| c.snap.with(|s| !s.settings.sift.is_empty())).filter(|x| *x).map(|_| view! { <div class="tno"><p>"The filter hides every game."</p><button class="btn" on:click=move |_| c.tune(|s| s.sift.clear())>"Show all games"</button></div> })}
            <div class="tzm">
                <button class="ib" aria-label="Zoom in" title="Zoom in" on:click=move |_| zoom(0.72) inner_html=svg_("add")></button>
                <button class="ib" aria-label="Zoom out" title="Zoom out" on:click=move |_| zoom(1.38) inner_html=svg_("minus")></button>
                <button class="ib" aria-label="Show the whole tree" title="Show the whole tree" on:click=move |_| zoom_to.with_value(|f| f(None)) inner_html=svg_("fit")></button>
                <button class="ib" aria-label="Watch your tree grow" title="Watch your tree grow" aria-pressed=move || lap.with(|l| l.is_some()).to_string() on:click=move |e| if lap.get_untracked().is_some() { lap.set(None) } else { watch(e) } inner_html=svg_("grow")></button>
            </div>
            {move || c.snap.with(|s| s.settings.shapes).then(|| view! { <div class="tlg" aria-label="What the shapes mean">{[(Form::Indie, "Indie"), (Form::Aa, "AA"), (Form::Aaa, "AAA")].map(|(f, t)| view! { <span><svg viewBox="-12 -12 24 24" aria-hidden="true"><path d=shape(f, 9.0)></path></svg>{t}</span> }).collect_view()}</div> })}
            {move || if going.get() { view! { <div class="tbar gw"><sky::Growing list=queue at=lap /></div> }.into_any() } else { view! { <div class="tbar">{bar}</div> }.into_any() }}
        </div>
    }
}
/// What can be taken off the tree: its name in the settings, its label and a few words about it.
const KINDS: [(&str, &str, &str); 12] = [
    ("away", "Not installed", ""),
    ("Planned", "Planned", "Your wishlist"),
    ("soon", "Not out yet", ""),
    ("Watching", "Watching", ""),
    ("Playing", "Playing", ""),
    ("Live", "Live", ""),
    ("Endless", "Endless", "No finish line"),
    ("Paused", "Paused", ""),
    ("Finished", "Finished", ""),
    ("Abandoned", "Abandoned", ""),
    ("new", "Never played", ""),
    ("other", "Not in your tracker", ""),
];
/// What isn't ready to be played tonight.
const RESTING: [&str; 4] = ["away", "soon", "Finished", "Abandoned"];

/// The filter next to the groupings: each kind of game can be taken off the tree and put back.
#[component]
fn Sift() -> impl IntoView {
    let c = ctx();
    let open = RwSignal::new(false);
    let off = Memo::new(move |_| c.snap.with(|s| s.settings.sift.clone()));
    // how many games each kind has here, and how many are gone from the tree because of the filter
    let sums = Memo::new(move |_| {
        let t = now();
        c.snap.with(|s| {
            let all = roster(&s.games, s.settings.hide_un, s.settings.crowd, &[], &[], |on| 42usize.saturating_sub(on).clamp(8, 24));
            let gone = all.iter().filter(|g| s.settings.sift.iter().any(|k| g.is_kind(k, t))).count();
            (KINDS.map(|k| all.iter().filter(|g| g.is_kind(k.0, t)).count()), gone)
        })
    });
    // games picked in the search earlier would stay, although their kind was just taken off
    let set = move |f: &dyn Fn(&mut Vec<String>)| {
        c.pins.set(vec![]);
        c.tune(|s| f(&mut s.sift))
    };
    let flip = move |k: &'static str| set(&|v| if v.iter().any(|x| x == k) { v.retain(|x| x != k) } else { v.push(k.into()) });
    let ready = Memo::new(move |_| off.with(|o| o.len() == RESTING.len() && RESTING.iter().all(|k| o.iter().any(|x| x == k))));
    let keys = window_event_listener(leptos::ev::keydown, move |e| if e.key() == "Escape" && open.get_untracked() { open.set(false) });
    on_cleanup(move || keys.remove());
    view! {
        <div class="tsf">
            <button class="tsb" class:on=move || !off.with(|o| o.is_empty()) aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>
                <span class="ico" inner_html=svg_("sift")></span>{move || match sums.with(|s| s.1) { 0 => "Filter".to_string(), n => format!("{n} hidden") }}</button>
            {move || open.get().then(|| view! {
                <div class="fr-x" on:click=move |_| open.set(false)></div>
                <div class="tsp" role="dialog" aria-label="Games on the tree">
                    <h5>"Show on the tree"</h5>
                    <div class="tsq">
                        <button aria-pressed=move || off.with(|o| o.is_empty()).to_string() on:click=move |_| set(&|v| v.clear())>"All games"</button>
                        <button aria-pressed=move || ready.get().to_string() on:click=move |_| set(&|v| *v = RESTING.map(String::from).to_vec())>"Ready to play"</button>
                    </div>
                    {KINDS.into_iter().enumerate().map(|(n, (k, t, more))| {
                        let on = move || !off.with(|o| o.iter().any(|x| x == k));
                        let count = move || sums.with(|s| s.0[n]);
                        view! {
                            <button class="tsk" class:gone=move || count() == 0 && on() role="checkbox" aria-checked=move || on().to_string() on:click=move |_| flip(k)>
                                <i inner_html=svg_("check")></i><span>{t}{(!more.is_empty()).then(|| view! { <small>{more}</small> })}</span><em>{count}</em></button>
                        }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
}
fn svg_(k: &str) -> String {
    crate::util::svg(k)
}

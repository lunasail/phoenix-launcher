//! The star calendar: launches of the tracker's games and the days something was played.
use crate::parts::*;
use crate::util::*;
use crate::{ctx, Ctx, Panel};
use leptos::prelude::*;
use shared::*;
use std::collections::HashMap;
use wasm_bindgen::JsCast;

const SIZES: [(&str, &str, &str); 3] = [("aaa", "AAA", "#6f9dff"), ("aa", "AA", "#4fc98a"), ("indie", "Indie", "#ff7a5c")];
const PLATS: [&str; 5] = ["pc", "ps5", "xbox", "switch2", "switch"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

thread_local!(static START: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
/// The page the calendar opens on next: 0 the month, 1 pictures, 2 passport, 3 series, 4 taste, 5 critics.
pub fn start_at(n: usize) {
    START.set(n)
}

#[derive(Clone, PartialEq, Default)]
struct Filter {
    size: Vec<&'static str>,
    plat: Vec<&'static str>,
    genre: Option<&'static str>,
    fav: bool,
    no_rel: bool,
    no_play: bool,
    q: String,
}
impl Filter {
    fn count(&self) -> usize {
        self.size.len() + self.plat.len() + self.genre.is_some() as usize + self.fav as usize + self.no_rel as usize + self.no_play as usize + !self.q.trim().is_empty() as usize
    }
}

/// One thing on one day.
#[derive(Clone, PartialEq)]
struct Ev {
    id: String,
    title: String,
    /// A launch, otherwise a day it was played
    rel: bool,
    later: bool,
    secs: u64,
    size: &'static str,
    col: &'static str,
    plats: Vec<String>,
    genre: String,
    art: String,
    fav: bool,
    playing: bool,
    status: &'static str,
    price: String,
}

/// The day in the player's own time zone.
pub fn local_day(t: i64) -> i64 {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0));
    (t - d.get_timezone_offset() as i64 * 60).div_euclid(86400)
}
/// How far into its week a day is.
fn weekday(d: i64, sunday: bool) -> i64 {
    (d + if sunday { 4 } else { 3 }).rem_euclid(7)
}
/// The first day on screen and how many follow.
fn range(at: i64, week: bool, sunday: bool) -> (i64, i64) {
    if week {
        return (at - weekday(at, sunday), 7);
    }
    let (y, m, _) = ymd(at);
    let (first, next) = (days(y, m, 1), step(at, 1));
    let start = first - weekday(first, sunday);
    (start, (next - start + 6) / 7 * 7)
}
/// The first of the month `n` months away.
fn step(at: i64, n: i64) -> i64 {
    let (y, m, _) = ymd(at);
    let k = y * 12 + m - 1 + n;
    days(k.div_euclid(12), k.rem_euclid(12) + 1, 1)
}
fn short(d: i64) -> String {
    let (_, m, n) = ymd(d);
    format!("{} {n}", &MONTHS[m as usize - 1][..3])
}
fn until(d: i64) -> String {
    match d {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        n => format!("{n} days"),
    }
}
fn size_col(s: &str) -> &'static str {
    SIZES.iter().find(|x| x.0 == s).map(|x| x.2).unwrap_or("#c9d0ea")
}

fn events(s: &Snapshot, f: &Filter) -> HashMap<i64, Vec<Ev>> {
    let q = f.q.trim().to_lowercase();
    let mut out: HashMap<i64, Vec<Ev>> = HashMap::new();
    let ok = |g: &Game| !g.hidden && (!f.fav || g.fav) && f.genre.is_none_or(|x| x == g.genre()) && (q.is_empty() || g.title.to_lowercase().contains(&q)) && (f.size.is_empty() || f.size.contains(&g.size.as_str()));
    let t = now();
    let ev = |g: &Game| {
        let i = g.info.clone().unwrap_or_default();
        let status = g.progress(t);
        Ev { id: g.id.clone(), title: g.title.clone(), rel: true, later: false, secs: 0, size: SIZES.iter().find(|x| x.0 == g.size).map(|x| x.1).unwrap_or(""), col: size_col(&g.size), plats: vec![], genre: g.genre().into(), art: if i.hero.is_empty() { i.cover } else { i.hero }, fav: g.fav, playing: status == "Playing" || g.active, status, price: i.price }
    };
    if !f.no_rel {
        for g in s.games.iter().filter(|g| ok(g)) {
            // without the tracker, Steam's own dates are all there is
            let steam = (!s.link.on).then(|| g.info.as_ref().filter(|i| i.release > 0)).flatten().map(|i| Launch { day: local_day(i.release), plats: vec!["pc".into()], later: false });
            for l in g.launches.iter().cloned().chain(steam) {
                let plats: Vec<String> = l.plats.into_iter().filter(|p| f.plat.is_empty() || f.plat.contains(&p.as_str())).collect();
                if plats.is_empty() && !f.plat.is_empty() {
                    continue;
                }
                out.entry(l.day).or_default().push(Ev { later: l.later, plats, ..ev(g) });
            }
        }
    }
    if !f.no_play && (f.plat.is_empty() || f.plat.contains(&"pc")) {
        let by: HashMap<&str, &Game> = s.games.iter().filter(|g| ok(g)).map(|g| (g.id.as_str(), g)).collect();
        for x in &s.sessions {
            let Some(g) = by.get(x.id.as_str()) else { continue };
            let l = out.entry(local_day(x.start)).or_default();
            match l.iter_mut().find(|e| !e.rel && e.id == x.id) {
                Some(e) => e.secs += x.secs,
                None => l.push(Ev { rel: false, secs: x.secs, col: color(g.genre()), ..ev(g) }),
            }
        }
    }
    let rank = |e: &Ev| SIZES.iter().position(|s| s.1 == e.size).unwrap_or(3);
    for l in out.values_mut() {
        l.sort_by(|a, b| b.rel.cmp(&a.rel).then(b.secs.cmp(&a.secs)).then(rank(a).cmp(&rank(b))).then(a.title.cmp(&b.title)));
    }
    out
}

/// This month at a glance, for the corner of Focus.
#[derive(Clone, PartialEq)]
pub struct Month {
    pub name: &'static str,
    pub heads: Vec<&'static str>,
    pub lead: i64,
    /// 2 when something launches, 1 when something was played
    pub days: Vec<u8>,
    pub today: usize,
    pub next: Option<(String, String)>,
}
pub fn marks(s: &Snapshot) -> Month {
    let today = local_day(now());
    let (y, m, d) = ymd(today);
    let (first, sun) = (days(y, m, 1), s.settings.sunday);
    let ev = events(s, &Filter::default());
    let kind = |d: i64| ev.get(&d).map(|l| if l.iter().any(|e| e.rel) { 2 } else { 1 }).unwrap_or(0);
    let start = first - weekday(first, sun);
    Month { name: MONTHS[m as usize - 1], heads: (0..7).map(|i| &DAYS[weekday(start + i, false) as usize][..1]).collect(), lead: first - start, days: (first..step(first, 1)).map(kind).collect(), today: d as usize, next: upcoming(&ev, today).map(|(d, e)| (e.title, until(d - today))) }
}
/// The launch to look forward to: the next favourite, or else simply the next one.
fn upcoming(ev: &HashMap<i64, Vec<Ev>>, today: i64) -> Option<(i64, Ev)> {
    ev.iter().filter(|(d, _)| **d >= today).flat_map(|(d, l)| l.iter().filter(|e| e.rel).map(|e| (*d, e))).min_by(|a, b| b.1.fav.cmp(&a.1.fav).then(a.0.cmp(&b.0)).then(a.1.title.cmp(&b.1.title))).map(|(d, e)| (d, e.clone()))
}
/// The same for the Edge strip: which game, its name, and how long still.
pub fn next_launch(s: &Snapshot) -> Option<(String, String, String)> {
    let today = local_day(now());
    upcoming(&events(s, &Filter::default()), today).map(|(d, e)| (e.id, e.title, until(d - today)))
}

/// The real phase of the moon on a day, as a small drawing.
fn moon(day: i64) -> String {
    let p = ((day as f64 + 0.5 - 10962.76) / 29.530588).rem_euclid(1.0);
    let x = (std::f64::consts::TAU * p).cos().abs() * 7.0;
    let (a, b) = ((p < 0.5) as u8, (p >= 0.25 && p < 0.5 || p >= 0.75) as u8);
    format!(r##"<svg viewBox="-9 -9 18 18" aria-hidden="true"><circle r="7.500" fill="#4a3518" fill-opacity=".28"/><path d="M0 -7A7 7 0 0 {a} 0 7A{x:.1} 7 0 0 {b} 0 -7Z" fill="#8a5a1a"/></svg>"##)
}
/// How high the sea stands that day: highest at new and full moon.
fn tide(day: i64) -> f64 {
    let p = (day as f64 + 0.5 - 10962.76) / 29.530588;
    0.25 + 0.75 * (std::f64::consts::TAU * p).cos().powi(2)
}
/// The path of stars: each week runs left to right, then swings back under itself.
fn trail(cells: i64) -> String {
    let mut p = String::new();
    for i in 0..cells {
        let (r, x) = (i / 7 * 100, i % 7 * 100 + 50);
        p += &match (i, i % 7) {
            (0, _) => format!("M{x} 17"),
            (_, 0) => format!("C705 {} 715 {} 600 {}H100C-15 {} -5 {} {x} {}", r - 83, r - 6, r - 6, r - 6, r + 17, r + 17),
            _ => format!("L{x} {}", r + 17),
        };
    }
    p
}

fn card(c: Ctx, e: Ev, n: usize, ahead: bool) -> impl IntoView {
    let id = e.id.clone();
    let plats = e.plats.iter().map(|p| plat(p)).collect::<Vec<_>>().join(", ");
    let sub = if e.rel { if plats.is_empty() { e.genre.clone() } else { format!("{}, {plats}", e.genre) } } else { format!("You played {}", hours((e.secs / 60).max(1))) };
    let mark = if !e.rel || ahead && e.status == "Not started" { None } else { Some(e.status) };
    view! {
        <button class="wc up" class:pl=!e.rel class:mine=e.fav style=format!("--c:{};--n:{}", e.col, n.min(8)) title="Show this game" on:click=move |_| c.show(id.clone())>
            {(e.rel && !e.art.is_empty()).then(|| view! { <span class="wa"><img src=e.art.clone() alt="" loading="lazy" />{(!e.size.is_empty()).then_some(view! { <em>{e.size}</em> })}</span> })}
            <b>{e.title.clone()}</b><small>{sub}</small>
            {e.later.then(|| view! { <small class="lt">"Later launch"</small> })}
            {(e.rel && ahead && !e.price.is_empty()).then(|| view! { <small class="pt">{e.price.clone()}</small> })}
            {mark.map(|m| view! { <small class="mk" style=format!("--c:{}", color(m))><i></i>{m}</small> })}
        </button>
    }
}

#[component]
pub fn Calendar() -> impl IntoView {
    let c = ctx();
    let today = local_day(now());
    let (at, sel, week, dir) = (RwSignal::new(today), RwSignal::new(today), RwSignal::new(false), RwSignal::new("fw"));
    // the views after the week: 1 every picture, 2 the passport, 3 the taste map
    let extra = RwSignal::new(START.replace(0));
    let pics = Memo::new(move |_| extra.get() > 0);
    crate::extras::album(c, false);
    let (open, f) = (RwSignal::new(false), RwSignal::new(Filter::default()));
    let sunday = Memo::new(move |_| c.snap.with(|s| s.settings.sunday));
    let evs = Memo::new(move |_| c.snap.with(|s| f.with(|f| events(s, f))));
    let span = Memo::new(move |_| range(at.get(), week.get(), sunday.get()));
    let month = move |d: i64| ymd(d).1;

    // moving to another day turns the page when the day isn't on it
    let go = move |d: i64| {
        let now_at = at.get_untracked();
        let (s, n) = range(now_at, week.get_untracked(), sunday.get_untracked());
        let other = if week.get_untracked() { d < s || d >= s + n } else { step(d, 0) != step(now_at, 0) };
        batch(|| {
            sel.set(d);
            if other {
                dir.set(if d > now_at { "fw" } else { "bw" });
                at.set(d);
            }
        })
    };
    let turn = move |n: i64| {
        if week.get_untracked() {
            return go(sel.get_untracked() + 7 * n);
        }
        let first = step(at.get_untracked(), n);
        let end = step(first, 1);
        // land on today, or on the first day that has something
        let d = if (first..end).contains(&today) { today } else { evs.with_untracked(|m| (first..end).find(|d| m.contains_key(d))).unwrap_or(first) };
        go(d)
    };
    let view = move |w: bool| {
        batch(|| {
            dir.set("fw");
            at.set(sel.get_untracked());
            week.set(w);
        })
    };
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        let typing = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|t| t.tag_name() == "INPUT");
        if typing || e.ctrl_key() || c.panel.get_untracked() != Panel::Calendar || c.over.get_untracked() {
            return;
        }
        if pics.get_untracked() {
            if crate::extras::walk_gallery(&e.key()) {
                e.prevent_default()
            }
            return;
        }
        let d = sel.get_untracked();
        match e.key().as_str() {
            "ArrowLeft" => go(d - 1),
            "ArrowRight" => go(d + 1),
            "ArrowUp" => go(d - 7),
            "ArrowDown" => go(d + 7),
            "PageUp" => turn(-1),
            "PageDown" => turn(1),
            "Home" => go(today),
            _ => return,
        }
        e.prevent_default();
    });
    on_cleanup(move || keys.remove());
    let last = StoredValue::new(0.0);
    let wheel = move |e: web_sys::WheelEvent| {
        let t = crate::anim::clock();
        if !week.get_untracked() && e.delta_y().abs() > 4.0 && t - last.get_value() > 380.0 {
            last.set_value(t);
            turn(e.delta_y().signum() as i64)
        }
    };

    let title = move || {
        if pics.get() {
            return ["", "Your pictures", "Games you finished", "Your series", "Your taste", "Critics and you"][extra.get().min(5)].to_string();
        }
        let (s, n) = span.get();
        if week.get() {
            format!("{} – {}, {}", short(s), short(s + n - 1), ymd(s + n - 1).0)
        } else {
            let (y, m, _) = ymd(at.get());
            format!("{} {y}", MONTHS[m as usize - 1])
        }
    };
    let count = move || {
        if extra.get() > 1 {
            return String::new();
        }
        if pics.get() {
            return match c.shots.with(|s| s.len()) { 1 => "1 picture".to_string(), n => format!("{} pictures", commas(n as u64)) };
        }
        let (s, n) = span.get();
        let k = evs.with(|m| (s..s + n).filter(|d| week.get() || month(*d) == month(at.get())).filter_map(|d| m.get(&d)).flatten().filter(|e| e.rel).count());
        if k == 1 { "1 launch".to_string() } else { format!("{k} launches") }
    };

    let look = untrack(|| c.look());
    let cell = move |i: i64, d: i64, here: bool| {
        let list = Memo::new(move |_| evs.with(|m| m.get(&d).cloned().unwrap_or_default()));
        let first = move || list.with(|l| l.first().map(|e| e.col).unwrap_or("#4a5590"));
        let say = move || format!("{} {}, {}", MONTHS[month(d) as usize - 1], ymd(d).2, list.with(|l| if l.is_empty() { "nothing".into() } else { l.iter().map(|e| if e.rel { format!("{} launches", e.title) } else { format!("played {}", e.title) }).collect::<Vec<_>>().join(", ") }));
        view! {
            <button class="cd" class:out=!here class:td=d == today class:past=d < today class:sel=move || sel.get() == d class:hasr=move || list.with(|l| l.iter().any(|e| e.rel)) class:hasp=move || list.with(|l| l.iter().any(|e| !e.rel)) class:mine=move || list.with(|l| l.iter().any(|e| e.rel && e.fav))
                style=move || format!("--n:{};--c:{}", i % 7 + i / 7, first()) aria-label=say aria-pressed=move || (sel.get() == d).to_string() on:click=move |_| go(d) on:dblclick=move |_| { sel.set(d); view(true) }>
                <b class="cn">{ymd(d).2}</b>
                {(look == "quest").then(|| view! { <i class="mn" inner_html=moon(d)></i> })}
                {(look == "focus").then(|| view! { <i class="fa">{move || list.with(|l| l.iter().find(|e| e.rel && !e.art.is_empty()).map(|e| view! { <img src=e.art.clone() alt="" loading="lazy" /> }))}</i> })}
                {(look == "atlas").then(|| view! { <i class="tide" style=format!("--h:{:.2}", tide(d))></i> })}
                {move || list.with(|l| l.iter().take(2).map(|e| view! { <span class="ce" class:one=l.len() == 1 class:pl=!e.rel class:later=e.later style=format!("--c:{}", e.col)>{e.playing.then(|| view! { <i></i> })}{e.title.clone()}</span> }).collect_view())}
                {move || list.with(|l| (l.len() > 2).then(|| view! { <span class="ce more">{format!("+{} more", l.len() - 2)}</span> }))}
            </button>
        }
    };
    let grid = move || {
        let (s, n) = span.get();
        let way = dir.get_untracked();
        if week.get() {
            return view! {
                <div class=format!("cw7 {way}")>{(0..7).map(|i| { let d = s + i; view! {
                    <div class="wd" class:td=d == today style=format!("--n:{i}")>
                        <h6><span>{DAYS[weekday(d, false) as usize]}</span><b>{ymd(d).2}</b></h6>
                        {move || evs.with(|m| m.get(&d).cloned()).map(|l| l.into_iter().enumerate().map(|(k, e)| card(c, e, k, d >= today)).collect_view().into_any()).unwrap_or_else(|| view! { <p>"Nothing"</p> }.into_any())}
                    </div>
                } }).collect_view()}</div>
            }.into_any();
        }
        let m = month(at.get_untracked());
        let gold = (today - s + 1).clamp(0, n);
        view! {
            <div class=format!("cg {way}") style=format!("--r:{}", n / 7) on:wheel=wheel>
                <div class="dow">{(0..7).map(|i| view! { <span>{&DAYS[weekday(s + i, false) as usize][..3]}</span> }).collect_view()}</div>
                <div class="cgd">
                    <svg class="cu" viewBox=format!("0 0 700 {}", n / 7 * 100) preserveAspectRatio="none" aria-hidden="true"><path d=trail(n) /><path class="c1" d=trail(gold) /></svg>
                    {(0..n).map(|i| cell(i, s + i, month(s + i) == m)).collect_view()}
                </div>
            </div>
        }.into_any()
    };

    let next = Memo::new(move |_| {
        let mut l: Vec<(i64, Ev)> = evs.with(|m| m.iter().filter(|(d, _)| **d >= today).flat_map(|(d, l)| l.iter().filter(|e| e.rel).map(|e| (*d, e.clone()))).collect());
        l.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.fav.cmp(&a.1.fav)).then(a.1.title.cmp(&b.1.title)));
        l.truncate(5);
        l
    });
    let tbc = Memo::new(move |_| {
        let mut l: Vec<(i64, String, String, String)> = c.snap.with(|s| s.games.iter().filter(|g| !g.hidden).filter_map(|g| g.tbc.as_ref().filter(|t| t.until >= today).map(|t| (t.until, g.id.clone(), g.title.clone(), t.text.clone()))).collect());
        l.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        l
    });
    let side = move || {
        let d = sel.get();
        let l = evs.with(|m| m.get(&d).cloned()).unwrap_or_default();
        view! {
            <h6>{DAYS[weekday(d, false) as usize]}<b>{format!("{} {}", MONTHS[month(d) as usize - 1], ymd(d).2)}</b></h6>
            <div class="csl">{if l.is_empty() { view! { <p>"Nothing on this day."</p> }.into_any() } else { l.into_iter().enumerate().map(|(k, e)| card(c, e, k, d >= today)).collect_view().into_any() }}</div>
            {move || Some(c.shots.with(|s| s.iter().filter(|s| local_day(s.at) == d).cloned().collect::<Vec<_>>())).filter(|l| !l.is_empty()).map(|l| { let n = l.len(); view! { <h5>{if n == 1 { "1 picture".to_string() } else { format!("{n} pictures") }}</h5>{crate::extras::grid(c, l, 0, 6)} } })}
        }
    };

    macro_rules! chip {
        ($t:expr, $on:expr, $do:expr) => {{
            let (on, act) = ($on, $do);
            view! { <button class="chip" aria-pressed=move || f.with(on).to_string() on:click=move |_| f.update(act)>{$t}</button> }
        }};
    }
    fn flip(l: &mut Vec<&'static str>, k: &'static str) {
        match l.iter().position(|x| *x == k) {
            Some(i) => drop(l.remove(i)),
            None => l.push(k),
        }
    }
    let genres = Memo::new(move |_| c.snap.with(|s| branches(&s.games).into_iter().filter(|k| s.games.iter().any(|g| g.site > 0 && !g.hidden && g.genre() == *k)).collect::<Vec<_>>()));
    let filters = move || (open.get() && !pics.get()).then(|| view! {
        <div class="cf">
            <input placeholder="Find in the calendar" spellcheck="false" aria-label="Find in the calendar" prop:value=move || f.with(|f| f.q.clone()) on:input=move |e| f.update(|f| f.q = event_target_value(&e)) />
            <div class="chips">{SIZES.map(|(k, t, _)| chip!(t, move |f: &Filter| f.size.contains(&k), move |f: &mut Filter| flip(&mut f.size, k))).collect_view()}</div>
            <div class="chips">{PLATS.map(|k| chip!(plat(k), move |f: &Filter| f.plat.contains(&k), move |f: &mut Filter| flip(&mut f.plat, k))).collect_view()}</div>
            <div class="chips">
                {chip!("Favourites", |f: &Filter| f.fav, |f: &mut Filter| f.fav = !f.fav)}
                {chip!("Launches", |f: &Filter| !f.no_rel, |f: &mut Filter| f.no_rel = !f.no_rel)}
                {chip!("Days you played", |f: &Filter| !f.no_play, |f: &mut Filter| f.no_play = !f.no_play)}
            </div>
            <div class="chips">{move || genres.get().into_iter().map(|k| chip!(k, move |f: &Filter| f.genre == Some(k), move |f: &mut Filter| f.genre = if f.genre == Some(k) { None } else { Some(k) })).collect_view()}</div>
            {move || (f.with(|f| f.count()) > 0).then(|| view! { <button class="lk" on:click=move |_| f.set(Filter { q: String::new(), ..Default::default() })>"Clear filters"</button> })}
        </div>
    });

    view! {
        <div class="ca" role="dialog" aria-label="Calendar">
            <div class="ct">
                <button class="ib" aria-label="Earlier" title="Earlier" disabled=move || pics.get() on:click=move |_| turn(-1) inner_html=svg("chevL")></button>
                <h3 aria-live="polite">{title}</h3>
                <button class="ib" aria-label="Later" title="Later" disabled=move || pics.get() on:click=move |_| turn(1) inner_html=svg("chevR")></button>
                <button class="btn" on:click=move |_| { extra.set(0); go(today) }>"Today"</button>
                <span class="cc">{count}</span><span class="sp"></span>
                <button class="btn" disabled=move || pics.get() aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)><span class="ico" inner_html=svg("sift")></span>"Filter"{move || Some(f.with(|f| f.count())).filter(|n| *n > 0).map(|n| view! { <em>{n}</em> })}</button>
                <Seg label="Calendar view" items=vec!["Month".into(), "Week".into(), "Pictures".into(), "Passport".into(), "Series".into(), "Taste map".into(), "Critics".into()] at=Signal::derive(move || match extra.get() { 0 => week.get() as usize, n => n + 1 }) pick=Callback::new(move |i: usize| { extra.set(i.saturating_sub(1)); if i < 2 { view(i == 1) } }) />
                <button class="ib" aria-label="Close" title="Close" on:click=move |_| c.panel.set(Panel::None) inner_html=svg("x")></button>
            </div>
            {filters}
            <div class="cb" class:wk=move || week.get() || pics.get()>
                {move || match extra.get() { 0 => grid().into_any(), 1 => view! { <crate::extras::Gallery /> }.into_any(), 2 => view! { <crate::shelf::Passport /> }.into_any(), 3 => view! { <crate::shelf::AllSeries /> }.into_any(), 4 => view! { <crate::shelf::TasteMap /> }.into_any(), _ => view! { <crate::shelf::Critics /> }.into_any() }}
                {move || (!week.get() && !pics.get()).then(|| view! {
                    <aside class="cs">
                        {side}
                        {move || (!next.with(|n| n.is_empty())).then(|| view! {
                            <h5>"Next launches"</h5>
                            {next.get().into_iter().map(|(d, e)| view! {
                                <button class="nx" on:click=move |_| go(d)><i style=format!("--c:{}", e.col)>{(!e.art.is_empty()).then(|| view! { <img src=e.art.clone() alt="" loading="lazy" /> })}</i><b>{e.title.clone()}</b><span>{until(d - today)}</span></button>
                            }).collect_view()}
                        })}
                        {move || (!tbc.with(|t| t.is_empty())).then(|| view! {
                            <h5>"Date to be confirmed"</h5>
                            {tbc.get().into_iter().map(|(_, id, t, w)| view! { <button class="nx tb" on:click=move |_| c.show(id.clone())><b>{t}</b><span>{w}</span></button> }).collect_view()}
                        })}
                        {move || (!c.snap.with(|s| s.link.on)).then(|| view! { <p class="tip">"Link your tracker to see console launches and games you're waiting for."</p><button class="btn" on:click=move |_| c.open(Panel::Settings)>"Open settings"</button> })}
                    </aside>
                })}
            </div>
            <div class="lg" class:hid=move || pics.get()>
                {SIZES.map(|(_, t, k)| view! { <span><i style=format!("background:{k}")></i>{t}</span> }).collect_view()}
                <span><i class="gl"></i>"Favourite"</span><span><i class="dot"></i>"Playing now"</span><span><i class="ring"></i>"You played"</span><span><i class="lt"></i>"Later launch"</span>
            </div>
        </div>
    }
}

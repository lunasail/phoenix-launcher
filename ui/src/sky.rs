//! What stands behind the tree: a star picture for every series that was begun. And the tree growing up again, from the first game to today.
use crate::anim::*;
use crate::util::*;
use crate::{ctx, kin};
use leptos::prelude::*;
use shared::Game;
use std::collections::HashMap;

type Art = (&'static [(f64, f64)], &'static [(usize, usize)]);
/// Sword, crown, ship, phoenix, dragon, key, shield, hourglass, wolf and mountain.
const ARTS: [Art; 10] = [
    (&[(0.0, -48.0), (0.0, -20.0), (0.0, 8.0), (-20.0, 13.0), (20.0, 13.0), (0.0, 26.0), (0.0, 44.0)], &[(0, 1), (1, 2), (2, 3), (2, 4), (2, 5), (5, 6)]),
    (&[(-40.0, 22.0), (-46.0, -18.0), (-20.0, 2.0), (0.0, -32.0), (20.0, 2.0), (46.0, -18.0), (40.0, 22.0), (0.0, 28.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 0)]),
    (&[(-46.0, 14.0), (-28.0, 34.0), (28.0, 34.0), (48.0, 12.0), (0.0, 13.0), (0.0, -44.0), (32.0, 0.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 0), (4, 5), (5, 6), (6, 4)]),
    (&[(0.0, 24.0), (0.0, 2.0), (-24.0, -10.0), (-50.0, -34.0), (24.0, -10.0), (50.0, -34.0), (0.0, -22.0), (12.0, -36.0), (-14.0, 46.0), (14.0, 46.0)], &[(0, 1), (1, 2), (2, 3), (1, 4), (4, 5), (1, 6), (6, 7), (0, 8), (0, 9)]),
    (&[(-48.0, 18.0), (-32.0, 36.0), (-12.0, 24.0), (-4.0, 2.0), (14.0, -10.0), (32.0, 2.0), (48.0, -16.0), (38.0, -38.0), (20.0, -32.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (8, 4)]),
    (&[(0.0, -48.0), (-18.0, -30.0), (0.0, -12.0), (18.0, -30.0), (0.0, 12.0), (0.0, 28.0), (17.0, 28.0), (0.0, 46.0), (20.0, 46.0)], &[(0, 1), (1, 2), (2, 3), (3, 0), (2, 4), (4, 5), (5, 6), (5, 7), (7, 8)]),
    (&[(0.0, -46.0), (-36.0, -32.0), (-32.0, 10.0), (0.0, 46.0), (32.0, 10.0), (36.0, -32.0), (0.0, -4.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (0, 6), (6, 3)]),
    (&[(-28.0, -44.0), (28.0, -44.0), (5.0, 0.0), (28.0, 44.0), (-28.0, 44.0), (-5.0, 0.0), (0.0, 28.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (3, 6), (6, 4)]),
    (&[(-32.0, -46.0), (-14.0, -20.0), (14.0, -20.0), (32.0, -46.0), (36.0, -6.0), (13.0, 18.0), (0.0, 42.0), (-13.0, 18.0), (-36.0, -6.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8), (8, 0)]),
    (&[(-50.0, 34.0), (-22.0, -10.0), (-8.0, 10.0), (14.0, -36.0), (32.0, 4.0), (50.0, 34.0), (-34.0, -40.0)], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0)]),
];

/// An experiment: a star sign lies deep below the first game of its series, tiny until it is pressed.
/// `false` brings back the old ones, which lead to the list of series.
pub const DEEP: bool = true;

#[derive(Clone, PartialEq, Debug)]
pub struct Con {
    pub name: String,
    /// The games of the series, in its own order
    pub ids: Vec<String>,
    art: usize,
    /// How many of its stars shine
    lit: usize,
    pub done: bool,
    pub sub: String,
}
/// Ten star pictures at most, the finished series first. No two of them look the same.
pub fn cons(games: &[Game]) -> Vec<Con> {
    let mut l: Vec<(String, usize, usize, Vec<String>)> = kin::every(games).into_iter().map(|(n, l)| (n, l.iter().filter(|g| kin::finished(g)).count(), l.len(), l.iter().map(|g| g.id.clone()).collect())).filter(|x| x.1 > 0).collect();
    l.sort_by(|a, b| (b.1 == b.2).cmp(&(a.1 == a.2)).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
    let mut used = [false; ARTS.len()];
    l.into_iter()
        .take(ARTS.len())
        .map(|(name, a, b, ids)| {
            let mut art = hash(&name) as usize % ARTS.len();
            while used[art] {
                art = (art + 1) % ARTS.len()
            }
            used[art] = true;
            let n = ARTS[art].0.len();
            Con { lit: if a == b { n } else { (n * a / b).clamp(2, n - 1) }, done: a == b, sub: if a == b { format!("All {b} finished") } else { format!("{a} of {b} finished") }, name, ids, art }
        })
        .collect()
}
/// How much larger they are drawn on a tree this big, so that they can be read from afar.
pub fn size(pts: &[(f64, f64)]) -> f64 {
    (pts.iter().map(|p| (p.0 / 1.36).abs().max(p.1.abs())).fold(0.0, f64::max) / 480.0).clamp(1.0, 2.1)
}
/// How small a sign is down there. Its games are down there with it, so all of it grows on the way in.
pub const DOWN: f64 = 0.27;
/// Where the games of a series stand around its star sign, from the top round, as large as up here.
pub fn orbit(n: usize) -> Vec<(f64, f64)> {
    let r = (n as f64 * 125.0 / std::f64::consts::TAU).max(200.0);
    (0..n).map(|i| { let a = (i as f64 / n as f64 - 0.25) * std::f64::consts::TAU; (a.cos() * r * 1.36, a.sin() * r) }).collect()
}
/// The emptiest place right next to a game. `busy` is everything else that is drawn there.
pub fn beside(g: (f64, f64), busy: &[(f64, f64)]) -> (f64, f64) {
    let near: Vec<_> = busy.iter().filter(|b| (b.0 - g.0).hypot(b.1 - g.1) < 260.0).collect();
    let mut best = (f64::MIN, g);
    for d in [88.0, 96.0, 104.0, 113.0] {
        for i in 0..32 {
            let a = i as f64 / 32.0 * std::f64::consts::TAU;
            let p = (g.0 + a.cos() * d, g.1 + a.sin() * d);
            let room = near.iter().map(|b| (b.0 - p.0).hypot(b.1 - p.1)).fold(80.0, f64::min);
            // the name of the game hangs below it, and the line shouldn't run through that
            let score = room - d * 0.25 - if a.sin() > 0.1 { 60.0 } else { 0.0 };
            if score > best.0 && p.0.hypot(p.1) > 150.0 {
                best = (score, p)
            }
        }
    }
    best.1
}
/// The dashed line from a game to its sign.
pub fn thread((gx, gy): (f64, f64), (x, y): (f64, f64), done: bool) -> String {
    let col = if done { "#f3d27a" } else { "#a9bcff" };
    let d = (x - gx).hypot(y - gy).max(1.0);
    let at = |r: f64| (gx + (x - gx) * r / d, gy + (y - gy) * r / d);
    // from the edge of the game to just before the sign
    let (a, b) = (at(26.0), at(d - 31.0));
    format!(r#"<path d="M{:.1} {:.1}L{:.1} {:.1}" stroke="{col}" stroke-width="2" stroke-dasharray="6 5" stroke-linecap="round"/>"#, a.0, a.1, b.0, b.1)
}
/// Free places for star pictures between and around the games, the closest to the middle first.
pub fn spots(pts: &[(f64, f64)], n: usize) -> Vec<(f64, f64)> {
    let z = size(pts);
    let far = |f: fn(&(f64, f64)) -> f64| pts.iter().map(f).fold(300.0f64, |a, b| a.max(b.abs()));
    let (w, h) = (far(|p| p.0), far(|p| p.1));
    let gap = |a: (f64, f64), b: (f64, f64)| ((a.0 - b.0) / 1.15).hypot(a.1 - b.1);
    let mut free: Vec<(f64, f64)> = vec![];
    // half a picture stays inside the part everyone sees
    let (cols, rows) = (((w - 40.0 * z) / 60.0) as i32, ((h - 60.0 * z) / 60.0) as i32);
    for i in -cols..=cols {
        for j in -rows..=rows {
            let p = (i as f64 * 60.0, j as f64 * 60.0);
            // the zoom buttons lie over the upper right corner
            if gap(p, (0.0, 0.0)) > 330.0 && !(p.0 > w * 0.7 && p.1 < -h * 0.2) && pts.iter().all(|q| gap(p, *q) > 62.0 + 78.0 * z) {
                free.push(p)
            }
        }
    }
    free.sort_by(|a, b| (a.0 / 1.36).hypot(a.1).total_cmp(&(b.0 / 1.36).hypot(b.1)));
    let mut out: Vec<(f64, f64)> = vec![];
    for p in free {
        if out.len() < n && out.iter().all(|q| gap(p, *q) > 235.0 * z) {
            out.push(p)
        }
    }
    out
}
pub fn draw(k: &Con) -> String {
    let (st, ln) = ARTS[k.art];
    let z = 1.5;
    let col = if k.done { "#f3d27a" } else { "#a9bcff" };
    let mut s = String::from(r#"<rect x="-90" y="-85" width="180" height="200" fill="transparent" style="stroke:none"/>"#);
    if DEEP {
        s += r#"<circle class="cbg" r="132" fill="url(#shade)"/>"#;
    }
    for (a, b) in ln {
        let on = *a < k.lit && *b < k.lit;
        s += &format!(r#"<path class="{}" pathLength="1" d="M{:.0} {:.0}L{:.0} {:.0}" stroke="{col}"/>"#, if on { "cn on" } else { "cn" }, st[*a].0 * z, st[*a].1 * z, st[*b].0 * z, st[*b].1 * z);
    }
    for (i, p) in st.iter().enumerate() {
        let (x, y) = (p.0 * z, p.1 * z);
        if i < k.lit {
            s += &format!(r#"<circle cx="{x:.0}" cy="{y:.0}" r="9" fill="{col}" opacity=".16"/><circle cx="{x:.0}" cy="{y:.0}" r="{}" fill="{}"/>"#, if i % 3 == 0 { 4.2 } else { 3.2 }, mix(col, "#ffffff", 0.55));
        } else {
            s += &format!(r##"<circle cx="{x:.0}" cy="{y:.0}" r="2.400" fill="none" stroke="#8d97bb" stroke-width="1.200" opacity=".7"/>"##);
        }
    }
    s + &format!(r#"<text y="96" text-anchor="middle">{}</text><text class="cs2" y="113" text-anchor="middle">{}</text>"#, esc(&cut(&k.name, 24)), k.sub)
}

// ---- the tree growing

/// A game, when it came, and whether that is only the day it was released.
pub type Step = (String, i64, bool);
/// The games in the order they came into the player's life. Played games without a date take the day of their release,
/// and the ones that weren't played come last, with 0.
pub fn line_up(games: &[&Game], first: &HashMap<String, i64>, t: i64) -> Vec<Step> {
    let mut l: Vec<Step> = games
        .iter()
        .map(|g| {
            let out = g.info.as_ref().map(|i| i.release).filter(|r| *r > 0 && *r < t && (g.minutes() > 0 || matches!(g.status.as_str(), "Finished" | "Playing" | "Paused" | "Live" | "Endless" | "Abandoned")));
            match first.get(&g.id) {
                Some(f) => (g.id.clone(), *f, false),
                None => (g.id.clone(), out.unwrap_or(0), out.is_some()),
            }
        })
        .collect();
    l.sort_by_key(|x| if x.1 == 0 { i64::MAX } else { x.1 });
    l
}
/// How many games are there at a moment between 0 and 1.
fn shown(p: f64, l: &[Step]) -> usize {
    let dated = l.iter().filter(|x| x.1 > 0).count();
    if p >= 1.0 { l.len() } else { ((p * dated as f64).ceil() as usize).min(dated) }
}

#[component]
pub fn Growing(list: RwSignal<Vec<Step>>, at: RwSignal<Option<usize>>) -> impl IntoView {
    let c = ctx();
    let p = RwSignal::new(0.0f64);
    let on = RwSignal::new(true);
    let last = StoredValue::new(clock());
    Effect::new(move |_| {
        let (p, l) = (p.get(), list.with(|l| l.clone()));
        let n = shown(p, &l);
        if at.get_untracked().is_some_and(|o| o != n) {
            at.set(Some(n))
        }
    });
    // each game gets the same time, so quiet years pass quickly
    let long = list.with_untracked(|l| (l.len() as f64 * 190.0).clamp(9000.0, 26000.0));
    fn turn(p: RwSignal<f64>, on: RwSignal<bool>, last: StoredValue<f64>, long: f64) {
        next_frame(move || {
            if on.try_get_untracked() != Some(true) {
                return;
            }
            let t = clock();
            let step = (t - last.get_value()).min(100.0) / long;
            last.set_value(t);
            let to = (p.get_untracked() + step).min(1.0);
            p.set(to);
            if to >= 1.0 {
                on.set(false)
            } else {
                turn(p, on, last, long)
            }
        })
    }
    let play = move || {
        if p.get_untracked() >= 1.0 {
            p.set(0.0)
        }
        last.set_value(clock());
        on.set(true);
        turn(p, on, last, long)
    };
    play();
    let say = move || {
        let n = at.get().unwrap_or(0);
        list.with(|l| {
            let title = |id: &str| c.snap.with_untracked(|s| s.games.iter().find(|g| g.id == id).map(|g| g.title.clone())).unwrap_or_default();
            match l.get(..n).and_then(|l| l.iter().rfind(|x| x.1 > 0)) {
                None => ("Before it all".to_string(), String::new()),
                Some(_) if n == l.len() => ("Today".into(), if l.iter().any(|x| x.1 == 0) { "With the games you haven't played yet".into() } else { String::new() }),
                Some((id, t, guess)) => { let d = full_date(*t); let mut w = d.split([' ', ',']).filter(|x| !x.is_empty()); (format!("{} {}", w.next().unwrap_or(""), w.next_back().unwrap_or("")), if *guess { format!("{}, by its release", cut(&title(id), 26)) } else { title(id) }) }
            }
        })
    };
    let say = Memo::new(move |_| say());
    view! {
        <button class="ib gw-p" aria-label=move || if on.get() { "Pause" } else { "Play" } title=move || if on.get() { "Pause" } else { "Play" } inner_html=move || svg(if on.get() { "pause" } else { "play" }) on:click=move |_| if on.get_untracked() { on.set(false) } else { play() }></button>
        <b class="gw-d">{move || say.with(|s| s.0.clone())}</b>
        <input class="gw-r" type="range" min="0" max="1000" aria-label="Moment" prop:value=move || format!("{:.0}", p.get() * 1000.0) style=move || format!("--p:{:.1}%", p.get() * 100.0)
            on:input=move |e| { on.set(false); p.set(event_target_value(&e).parse::<f64>().unwrap_or(0.0) / 1000.0) } />
        <span class="gw-t">{move || say.with(|s| s.1.clone())}</span>
        <span class="gw-n">{move || format!("{} of {}", at.get().unwrap_or(0), list.with(|l| l.len()))}</span>
        <button class="btn" on:click=move |_| at.set(None)>"Done"</button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_find_free_places() {
        let pts: Vec<(f64, f64)> = (0..60).map(|i| { let a = i as f64 * 0.7; (a.cos() * (300.0 + i as f64 * 7.0) * 1.36, a.sin() * (300.0 + i as f64 * 7.0)) }).collect();
        let s = spots(&pts, 8);
        assert!(s.len() > 3, "{}", s.len());
        let z = size(&pts);
        for (i, a) in s.iter().enumerate() {
            assert!(pts.iter().all(|p| ((p.0 - a.0) / 1.15).hypot(p.1 - a.1) > 62.0 + 78.0 * z));
            assert!(s[..i].iter().all(|b| ((b.0 - a.0) / 1.15).hypot(b.1 - a.1) > 235.0 * z));
        }
    }
    #[test]
    fn signs_lie_next_to_their_game() {
        let g = (400.0, 0.0);
        let busy: Vec<(f64, f64)> = (0..9).filter(|i| *i != 4).map(|i| (400.0 + (i % 3 - 1) as f64 * 125.0, (i / 3 - 1) as f64 * 125.0)).collect();
        let p = beside(g, &busy);
        assert!((75.0..115.0).contains(&(p.0 - g.0).hypot(p.1 - g.1)));
        assert!(busy.iter().all(|b| (b.0 - p.0).hypot(b.1 - p.1) > 55.0));
        // games all around, but the name below stays free
        let round: Vec<(f64, f64)> = (0..12).map(|i| i as f64 / 12.0 * 6.28).filter(|a| a.sin() < 0.9).map(|a| (400.0 + a.cos() * 130.0, a.sin() * 130.0)).collect();
        assert!({ let p = beside(g, &round); p.1 < 0.56 * (p.0 - g.0).hypot(p.1) });
        // the middle belongs to the player
        assert!({ let p = beside((180.0, 0.0), &[]); p.0.hypot(p.1) > 150.0 });
    }
    #[test]
    fn stars_follow_the_finished_games() {
        let g = |s: &str, n: i32, st: &str| Game { id: format!("{s}{n}"), title: format!("{s}{n}"), series: s.into(), status: st.into(), ..Default::default() };
        let l = [g("A", 1, "Finished"), g("A", 2, "Planned"), g("B", 1, "Finished"), g("B", 2, "Finished"), g("C", 1, "Planned"), g("C", 2, "Planned")];
        let k = cons(&l);
        assert_eq!(k.iter().map(|k| (k.name.as_str(), k.done)).collect::<Vec<_>>(), [("B", true), ("A", false)]);
        assert!(k[0].lit == ARTS[k[0].art].0.len() && k[1].lit < ARTS[k[1].art].0.len() && k[0].art != k[1].art);
        assert!(ARTS.iter().all(|a| a.1.iter().all(|l| l.0 < a.0.len() && l.1 < a.0.len())));
    }
    #[test]
    fn games_come_back_in_order() {
        let g = |id: &str, status: &str, release: i64| Game { id: id.into(), status: status.into(), info: Some(shared::Info { release, ..Default::default() }), ..Default::default() };
        let all = [g("new", "Planned", 3), g("b", "Finished", 9), g("a", "Finished", 1)];
        let l = line_up(&all.iter().collect::<Vec<_>>(), &[("a".to_string(), 5)].into(), 100);
        assert_eq!((l[0].2, l[1].2), (false, true));
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["a", "b", "new"]);
        assert_eq!((shown(0.0, &l), shown(0.3, &l), shown(0.99, &l), shown(1.0, &l)), (0, 1, 2, 3));
    }
}
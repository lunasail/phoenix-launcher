//! Games that go on without you: when they reset, how long the season lasts, whether the servers are up and what changed.
use crate::card::put;
use crate::parts::*;
use crate::util::*;
use crate::api;
use leptos::prelude::*;
use shared::*;
use std::time::Duration;

const WEEK: i64 = 10080;
/// A local time of day, and a weekday when there is one, as UTC. `off` is what has to be added to get there.
fn to_utc(min: i64, dow: i64, off: i64) -> (i32, u32) {
    if dow == 0 {
        return ((min + off).rem_euclid(1440) as i32, 0);
    }
    let t = ((dow - 1) * 1440 + min + off).rem_euclid(WEEK);
    ((t % 1440) as i32, (t / 1440 + 1) as u32)
}
fn from_utc(r: (i32, u32), off: i64) -> (i64, i64) {
    let (m, d) = to_utc(r.0 as i64, r.1 as i64, -off);
    (m as i64, d as i64)
}
/// The next moment with this time of day, and of this weekday unless it's 0.
fn upcoming(t: i64, r: (i32, u32)) -> i64 {
    if r.1 == 0 {
        return t + (r.0 as i64 * 60 - t).rem_euclid(86400).max(1);
    }
    // 1970 began on a Thursday
    let monday = -3 * 86400;
    t + (monday + (r.1 as i64 - 1) * 86400 + r.0 as i64 * 60 - t).rem_euclid(7 * 86400).max(1)
}
/// When well-known games start their day, for the servers closest to this clock.
fn usual(title: &str, off: i64) -> Option<(i32, u32)> {
    let t: String = title.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
    // four in the morning on the servers of America, Asia or Europe
    let four = if off >= 180 { 540 } else if off <= -300 { 1200 } else { 180 };
    let has = |l: &[&str]| l.iter().any(|x| t.contains(x));
    if has(&["genshinimpact", "honkaistarrail", "zenlesszonezero", "wutheringwaves"]) {
        Some((four, 1))
    } else if t.starts_with("destiny2") {
        Some((1020, 2))
    } else if t == "warframe" {
        Some((0, 1))
    } else if t == "fortnite" {
        Some((0, 0))
    } else if t.contains("finalfantasyxiv") {
        Some((900, 0))
    } else {
        None
    }
}
fn left(s: i64) -> String {
    let m = (s + 59) / 60;
    match m {
        _ if s <= 0 => "now".into(),
        0..=59 => format!("{m} min"),
        60..=1439 => format!("{} h {} min", m / 60, m % 60).replace(" 0 min", ""),
        1440..=2879 => format!("1 day {} h", (m - 1440) / 60).replace(" 0 h", ""),
        _ => format!("{} days", m / 1440),
    }
}
fn offset() -> i64 {
    js_sys::Date::new_0().get_timezone_offset() as i64
}
fn clock(min: i64) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Asks what goes on around a game. Walking past it quickly asks nothing.
pub fn pulse(g: Memo<Game>, wait: u64) -> RwSignal<Option<Pulse>> {
    let out = RwSignal::new(None);
    let id = g.with_untracked(|g| g.id.clone());
    set_timeout(
        move || {
            if out.try_get_untracked().is_none() {
                return;
            }
            leptos::task::spawn_local(async move {
                let p = api::call::<Pulse>("pulse", api::Id { id }).await.unwrap_or_default();
                let _ = out.try_set(Some(p));
            })
        },
        Duration::from_millis(wait),
    );
    out
}

#[component]
pub fn Alive(g: Memo<Game>, #[prop(default = "Right now")] title: &'static str) -> impl IntoView {
    let on = Memo::new(move |_| g.with(|g| g.served()));
    move || on.get().then(|| view! { <Body g=g title=title /> })
}

#[component]
fn Body(g: Memo<Game>, title: &'static str) -> impl IntoView {
    let p = pulse(g, 350);
    let open = RwSignal::new(false);
    let tick = RwSignal::new(now());
    if let Ok(h) = set_interval_with_handle(move || { let _ = tick.try_set(now()); }, Duration::from_secs(20)) {
        on_cleanup(move || h.clear())
    }
    let off = offset();
    let reset = Memo::new(move |_| g.with(|g| match g.reset { Some((m, _)) if m < 0 => None, Some(r) => Some((r, false)), None => usual(&g.title, off).map(|r| (r, true)) }));
    let season = Memo::new(move |_| g.with(|g| g.season.clone()).or_else(|| p.with(|p| p.as_ref().and_then(|p| p.season.clone()))).filter(|s| s.1 > tick.get()));
    let id = move || g.with_untracked(|g| g.id.clone());
    let set = move |r: (i32, u32)| put(id(), Patch { reset: Some(r), ..Default::default() });

    let state = move || p.get().map(|p| {
        let (cls, head) = match p.state.as_str() {
            "up" => ("ok", "Servers are up"),
            "trouble" => ("mid", "Trouble with the servers"),
            "down" => ("bad", "Servers are down"),
            _ if p.players > 0 => ("ok", ""),
            _ => return ().into_any(),
        };
        let people = (p.players > 0).then(|| format!("{} people are playing", commas(p.players)));
        let head = if head.is_empty() { people.unwrap_or_default() } else { head.to_string() };
        let sub = if p.state.is_empty() { "This game has no public page about its servers".into() } else if p.word.is_empty() { p.place.clone() } else { p.word.clone() };
        view! { <div class=format!("lv-s {cls}")><i></i><div><b>{head}</b>{(!sub.is_empty()).then(|| view! { <small>{sub}</small> })}</div></div> }.into_any()
    });
    let tiles = move || {
        let t = tick.get();
        let mut l: Vec<(String, String, String)> = vec![];
        if let Some((r, known)) = reset.get() {
            let at = clock(from_utc((r.0, 0), off).0);
            l.push(("New day in".into(), left(upcoming(t, (r.0, 0)) - t), format!("At {at}{}", if known { ", the usual time" } else { "" })));
            if r.1 > 0 {
                let d = from_utc(r, off).1;
                l.push(("New week in".into(), left(upcoming(t, r) - t), format!("On {} at {at}", DAYS[(d - 1).clamp(0, 6) as usize])));
            }
        }
        if let Some((name, end)) = season.get() {
            l.push((if name.is_empty() { "Season ends in".into() } else { format!("{name} ends in") }, left(end - t), full_date(end)));
        }
        (!l.is_empty()).then(|| view! { <div class="lv-t">{l.into_iter().map(|(a, b, c)| view! { <div><small>{a}</small><b>{b}</b><span>{c}</span></div> }).collect_view()}</div> })
    };
    let edit = move || {
        let r = move || g.with(|g| g.reset).filter(|r| r.0 >= 0).or_else(|| reset.get().map(|r| r.0));
        let here = Memo::new(move |_| r().map(|r| from_utc(r, off)));
        let time = move |e| {
            let v = event_target_value(&e);
            if let Some((h, m)) = v.split_once(':').and_then(|(h, m)| Some((h.parse::<i64>().ok()?, m.get(..2)?.parse::<i64>().ok()?))) {
                set(to_utc(h * 60 + m, here.get_untracked().map(|r| r.1).unwrap_or(0), off))
            }
        };
        let name = NodeRef::<leptos::html::Input>::new();
        let last = NodeRef::<leptos::html::Input>::new();
        let keep = move |_| {
            let (Some(a), Some(b)) = (name.get_untracked(), last.get_untracked()) else { return };
            // the season runs until the end of its last day
            if let Some(d) = day(&b.value()) {
                put(id(), Patch { season: Some((a.value().trim().to_string(), (d + 1) * 86400 + off * 60 - 1)), ..Default::default() })
            }
        };
        view! {
            <div class="gmd lv-e">
                <h6>"A new day starts at"</h6>
                <div class="gd-n"><input type="time" aria-label="A new day starts at" prop:value=move || here.get().map(|r| clock(r.0)).unwrap_or_default() on:change=time />
                    <button class="btn" on:click=move |_| set((-2, 0))>"Usual time"</button><button class="btn" on:click=move |_| set((-1, 0))>"No reset"</button></div>
                {move || here.get().map(|(m, d)| view! {
                    <h6>"And a new week on"</h6>
                    <div class="chips">{std::iter::once("None").chain(DAYS).enumerate().map(|(i, t)| view! { <button class="chip" aria-pressed=(d == i as i64).to_string() on:click=move |_| set(to_utc(m, i as i64, off))>{t}</button> }).collect_view()}</div>
                })}
                <h6>"The season and its last day"</h6>
                <div class="gd-n"><input node_ref=name maxlength="40" placeholder="Season name" aria-label="Season name" spellcheck="false" prop:value=move || season.get().map(|s| s.0).unwrap_or_default() on:change=keep />
                    <input node_ref=last type="date" aria-label="Last day of the season" prop:value=move || season.get().map(|s| { let (y, m, d) = ymd((s.1 - off * 60).div_euclid(86400)); format!("{y:04}-{m:02}-{d:02}") }).unwrap_or_default() on:change=keep />
                    {move || g.with(|g| g.season.is_some()).then(|| view! { <button class="btn" on:click=move |_| put(id(), Patch { season: Some((String::new(), 0)), ..Default::default() })>"Clear"</button> })}</div>
            </div>
        }
    };
    let news = move || {
        let l = p.get()?.patches;
        let first = l.first()?.clone();
        let last = g.with(|g| g.last);
        let new: Vec<News> = l.iter().filter(|n| last > 0 && n.date > last).cloned().collect();
        let (head, list) = match (last, new.len()) {
            (0, _) => ("Latest patch".to_string(), vec![first]),
            (_, 0) => ("No patch since you last played. The latest".into(), vec![first]),
            (_, 1) => ("1 patch since you last played".into(), new),
            (_, n) => (format!("{n} patches since you last played"), new),
        };
        let more = list.len().saturating_sub(4);
        Some(view! { <h6 class="lv-h">{head}</h6><div class="news lv-n">{list.into_iter().take(4).map(|n| story(n, false)).collect_view()}</div>{(more > 0).then(|| view! { <p class="tde">{format!("And {more} older ones.")}</p> })} })
    };
    view! {
        <h5 class="sr-h">{title}<button class="lk" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>{move || if open.get() { "Done" } else if reset.with(|r| r.is_none()) && season.with(|s| s.is_none()) { "Add reset and season" } else { "Change times" }}</button></h5>
        <Fold open=open.into()>{edit()}</Fold>
        <div class="lv">{state}{tiles}{news}</div>
    }
}

/// One headline. It opens in the browser when its address is known.
pub fn story(n: News, new: bool) -> AnyView {
    let sub = format!("{}, {}", date(n.date), n.feed);
    let inner = view! { <b>{n.title.clone()}{new.then(|| view! { <em>"New to you"</em> })}</b><small>{sub}</small> };
    if !n.url.starts_with("https://") {
        return view! { <div>{inner}</div> }.into_any();
    }
    let url = n.url;
    view! { <button title="Open in your browser" on:click=move |_| api::send("open_url", api::Url { url: url.clone() })>{inner}</button> }.into_any()
}
/// The news of a game. Patches that came after the last visit are marked.
pub fn paper(l: &[News], last: i64) -> impl IntoView {
    view! { <div class="news">{l.iter().map(|n| story(n.clone(), n.patch && last > 0 && n.date > last)).collect_view()}</div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resets_come_at_the_right_moment() {
        // Tuesday 2026-12-22, 12:00 UTC
        let t = 1_797_940_800;
        assert_eq!((upcoming(t, (1020, 0)) - t, upcoming(t, (60, 0)) - t, upcoming(t, (720, 0)) - t), (5 * 3600, 13 * 3600, 1));
        assert_eq!((upcoming(t, (1020, 2)) - t, upcoming(t, (0, 1)) - t), (5 * 3600, 5 * 86400 + 12 * 3600));
        // three hours ahead of UTC, Monday at one in the morning is Sunday night there
        assert_eq!((to_utc(60, 1, -180), from_utc((1320, 7), -180), to_utc(60, 0, -180)), ((1320, 7), (60, 1), (1320, 0)));
        assert_eq!((usual("Genshin Impact", -180), usual("Genshin Impact", 300), usual("Destiny 2", 0), usual("Balatro", 0)), (Some((180, 1)), Some((540, 1)), Some((1020, 2)), None));
        assert_eq!((left(0).as_str(), left(59).as_str(), left(3600).as_str(), left(5 * 3600 + 700).as_str(), left(90000).as_str(), left(15 * 86400).as_str()), ("now", "1 min", "1 h", "5 h 12 min", "1 day 1 h", "15 days"));
    }
}
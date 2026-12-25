//! The Edge strip's own little page. It wears the current theme and only moves while it's out.
use crate::card::*;
use crate::parts::*;
use crate::util::*;
use crate::{anim, api, cal, focus, friends, mood, plus, quest, Ctx};
use leptos::prelude::*;
use shared::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

/// How much a game is on your mind, 0..1: played lately counts most, hours count too.
fn heat(g: &Game, t: i64) -> f64 {
    if g.last == 0 {
        return (g.hours() / 200.0).min(1.0).sqrt() * 0.2;
    }
    let days = ((t - g.last) as f64 / 86400.0).max(0.0);
    0.65 / (1.0 + days / 10.0) + (g.hours() / 200.0).min(1.0).sqrt() * 0.35
}
fn hottest(games: &[Game], t: i64, n: usize) -> Vec<(String, f64)> {
    let mut v: Vec<(&Game, f64)> = games.iter().filter(|g| (g.installed || g.pin) && !g.hidden).map(|g| (g, heat(g, t))).collect();
    v.sort_by(|a, b| b.0.pin.cmp(&a.0.pin).then(b.1.total_cmp(&a.1)).then(a.0.title.cmp(&b.0.title)));
    v.into_iter().take(n).map(|(g, h)| (g.id.clone(), h)).collect()
}

#[derive(serde::Serialize)]
struct To {
    to: String,
}
fn goto(to: &str) {
    api::send("goto", To { to: to.into() })
}

#[component]
pub fn Edge() -> impl IntoView {
    let c = Ctx::new();
    provide_context(c);
    if let Some(r) = document().document_element() {
        let _ = r.class_list().add_1("eg0");
    }
    let out = RwSignal::new(false);
    let pick = RwSignal::new(None::<String>);
    let spot = RwSignal::new(None::<(f64, f64)>);
    let typing = RwSignal::new(false);

    // the window has to know where it may be clicked, and that someone is typing
    #[derive(serde::Serialize)]
    struct S {
        fly: Option<(f64, f64)>,
        typing: bool,
    }
    // each slide in or out has a number, odd is out, so news that arrives late can't undo newer news
    let turns = StoredValue::new(0u32);
    let turn = move |n: u32| {
        if n > turns.get_value() {
            turns.set_value(n);
            out.set(n % 2 == 1);
            if n % 2 == 0 {
                crate::leave_field();
                pick.set(None)
            }
        }
    };
    let tell = move || {
        let s = S { fly: spot.get_untracked(), typing: typing.get_untracked() };
        leptos::task::spawn_local(async move {
            if let Ok(n) = api::call::<u32>("edge_state", s).await {
                turn(n)
            }
        })
    };
    Effect::new(move |_| {
        spot.track();
        typing.track();
        tell()
    });
    let field = move || document().has_focus().unwrap_or(false) && document().active_element().is_some_and(|e| matches!(e.tag_name().as_str(), "TEXTAREA" | "INPUT"));
    let check = move || set_timeout(move || if typing.get_untracked() != field() { typing.set(field()) }, Duration::ZERO);
    let ears = [window_event_listener(leptos::ev::focusin, move |_| check()), window_event_listener(leptos::ev::focusout, move |_| check())];
    let more = [window_event_listener(leptos::ev::focus, move |_| check()), window_event_listener(leptos::ev::blur, move |_| check())];
    let keys = window_event_listener(leptos::ev::keydown, move |e| if e.key() == "Escape" { crate::leave_field(); pick.set(None) });
    let menu = window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default());
    on_cleanup(move || {
        ears.into_iter().chain(more).for_each(|e| e.remove());
        keys.remove();
        menu.remove()
    });

    api::listen("changed", move |_| crate::load(c));
    api::listen("now", move |v| {
        let n: Option<Now> = serde_wasm_bindgen::from_value(v).ok();
        if n.as_ref().is_some_and(|n| c.starting.with_untracked(|s| s.as_ref() == Some(&n.id))) {
            c.starting.set(None);
        }
        c.now.set(n)
    });
    api::listen("edge", move |v| turn(v.as_f64().unwrap_or(0.0) as u32));
    // it may have moved before this page could hear it
    set_timeout(tell, Duration::from_millis(600));
    crate::load(c);
    crate::extras::marks(c);
    friends::follow(c, out.into());
    let _ = set_interval_with_handle(move || if out.get_untracked() { anim::ambient() }, Duration::from_millis(anim::TICK as u64));

    let look = Memo::new(move |_| c.look());
    let set = Memo::new(move |_| c.snap.with(|s| (s.settings.edge_left, s.settings.edge_clock, s.settings.calm, s.settings.text, s.settings.edge_tuck)));
    let list = Memo::new(move |_| c.snap.with(|s| hottest(&s.games, now(), if look.get() == "quest" { 5 } else { 7 })));
    let next = Memo::new(move |_| c.snap.with(cal::next_launch));
    let run = Memo::new(move |_| c.now.get().and_then(|n| c.snap.with(|s| s.games.iter().find(|g| g.id == n.id).map(|g| (n.id.clone(), g.title.clone(), !g.guide.is_empty())))));
    let held = move || c.now.with(|n| n.as_ref().is_some_and(|n| n.state == "held"));
    let word = move || c.now.with(|n| match n.as_ref().map(|n| n.state.as_str()) { Some("idle" | "held") => "Paused", Some("away") => "Waiting", _ => "Playing" });
    // the card of a game that's gone, or already started, closes
    Effect::new(move |_| if c.boom.with(|b| b.is_some()) { pick.set(None) });
    Effect::new(move |_| if pick.with(|p| p.is_none()) && spot.get_untracked().is_some() { spot.set(None) });

    let item = move |n: usize, (id, h): (String, f64)| {
        let me = id.clone();
        let g = Memo::new(move |_| c.snap.with(|s| s.games.iter().find(|g| g.id == me).cloned().unwrap_or_default()));
        let me = id.clone();
        let on = Memo::new(move |_| pick.with(|p| p.as_ref() == Some(&me)));
        let title = move || g.with(|g| g.title.clone());
        let me = id.clone();
        let pals = Memo::new(move |_| friends::on(c, &me));
        let logo = Memo::new(move |_| look.get() == "tree" && g.with(|g| c.mark(g)) == Some('l'));
        let inside = move || match look.get() {
            "quest" => view! {
                {move || g.with(|g| match c.mark(g) {
                    Some(k) => view! { <i class="qmk" class:w=k == 'l'><img src=format!("http://shot.localhost/{k}/{}", hash(&g.id)) alt="" draggable="false" /></i> }.into_any(),
                    None => view! { <i class="qd"></i> }.into_any(),
                })}<span><b>{title}</b><small>{move || g.with(|g| quest::goals(&g.note).into_iter().find(|x| !x.2).map(|x| x.1).unwrap_or_else(|| if g.last > 0 { format!("Last played {}", ago(g.last)) } else { "A new quest".into() }))}</small></span>
            }.into_any(),
            "focus" => view! { <i class="ear">{move || Some(g.with(focus::cover)).filter(|a| !a.is_empty()).map(|a| view! { <img src=a alt="" draggable="false" /> })}</i><b>{title}</b> }.into_any(),
            _ if logo.get() => view! { <i class="nod" inner_html=move || g.with(|g| { let col = color(g.genre()); format!(r#"<svg viewBox="-43 -22 86 44" aria-hidden="true"><path d="{}" fill="{}" stroke="{col}" stroke-width="2.500"/>{}</svg>"#, crate::tree::plate(c.form(g), 41.0, 20.0, 9.0), mix(col, "#0a0d1e", 0.72), crate::extras::logo(g, 70.0, 31.0)) })></i> }.into_any(),
            _ => view! { <i class="nod" inner_html=move || g.with(|g| { let col = color(g.genre()); format!(r#"<svg viewBox="-30 -30 60 60" aria-hidden="true"><path d="{}" fill="{}" stroke="{col}" stroke-width="3"/>{}</svg>"#, shape(c.form(g), 25.0 * if c.form(g) == Form::Aaa { 0.92 } else { 1.0 }), mix(col, "#0a0d1e", 0.62), match c.mark(g) { Some(k) => crate::extras::mark(k, g, c.form(g), if c.form(g) == Form::Aaa { 23.0 } else { 25.0 }), None => glyph(g.genre(), 1.0, "#fff", 1.8) }) })></i> }.into_any(),
        };
        view! {
            <button class="et" class:lgo=move || logo.get() class:run=move || run.with(|r| r.as_ref().is_some_and(|r| g.with(|g| g.id == r.0))) aria-pressed=move || on.get().to_string() aria-label=title title=move || if look.get() == "tree" { title() } else { String::new() }
                style=move || format!("--n:{n};--h:{h:.2};--c:{}", g.with(|g| color(g.genre()).to_string())) on:click=move |_| pick.update(|p| *p = if p.as_ref() == Some(&id) { None } else { Some(id.clone()) })>{inside}{move || friends::faces(pals.get())}</button>
        }
    };
    let games = move || list.get().into_iter().enumerate().map(|(n, x)| item(n, x)).collect_view();
    // all in one place: a class that is written anew takes separate marks with it
    let shell = move || {
        let s = set.get();
        let mut l = format!("app edge e-{}", look.get());
        for (on, name) in [(out.get(), " open"), (s.0, " left"), (s.2, " calm"), (!s.4, " hush")] {
            if on {
                l.push_str(name)
            }
        }
        l
    };
    view! {
        <div class=shell data-text=move || set.get().3 data-theme=move || look.get() style=move || mood::hue(c)>
            <i class="eln"></i>
            <aside class="strip" aria-label="Phoenix Edge" prop:inert=move || !out.get()>
                {move || match look.get() {
                    "quest" => view! { <div class="emb">{(0..6).map(|i| view! { <i style=format!("left:{}%;--d:{:.1}s;--t:{}s", i * 17 + 5, i as f64 * 1.4, 8 + i)></i> }).collect_view()}</div> }.into_any(),
                    "tree" => view! { <div class="trunk"></div> }.into_any(),
                    _ => ().into_any(),
                }}
                {move || (set.get().1).then(|| run.get()).flatten().map(|(id, t, guide)| { let me = id.clone(); view! {
                    <div class="ek" class:hold=move || word() != "Playing">
                        <button class="ekt" title="Show it in Phoenix" on:click=move |_| goto(&format!("game:{id}"))><small>{t}</small><b>{move || c.now.with(|n| hms(n.as_ref().map(|n| n.secs).unwrap_or(0)))}</b><small>{word}</small></button>
                        <button class="ekp" aria-label=move || if held() { "Let the clock go on" } else { "Pause the clock" } title=move || if held() { "Let the clock go on" } else { "Pause the clock" } inner_html=move || svg(if held() { "play" } else { "pause" }) on:click=move |_| api::send("hold", api::None_ {})></button>
                        {guide.then(|| view! { <button class="ekg" title="Open your guide" on:click=move |_| plus::open_guide(c, me.clone())><span class="ico" inner_html=svg("map")></span>"Guide"</button> })}
                    </div>
                } })}
                {move || (look.get() == "quest").then(|| view! { <h6>"Tracked quests"</h6> })}
                <div class="ets">{games}</div>
                {move || next.get().map(|(_, t, d)| view! { <button class="ev" title=format!("{t}, {d}") on:click=move |_| goto("calendar")><small>"Next launch"</small><b>{d.clone()}</b><span>{t.clone()}</span></button> })}
                <div class="ebn">
                    <button aria-label="Search" title="Search" inner_html=svg("find") on:click=move |_| goto("search")></button>
                    <button aria-label="Calendar" title="Calendar" inner_html=svg("cal") on:click=move |_| goto("calendar")></button>
                    <button aria-label="Open Phoenix" title="Open Phoenix" inner_html=svg("max") on:click=move |_| goto("")></button>
                </div>
            </aside>
            {move || pick.get().map(|id| view! { <Fly id=id spot=spot pick=pick /> })}
            <div class="toasts" role="status">{move || c.toast.get().map(|(t, bad, _)| view! { <div class="toast" class:bad=bad>{t}</div> })}</div>
        </div>
    }
}

/// One game next to the strip: enough to write a line down and go.
#[component]
fn Fly(id: String, spot: RwSignal<Option<(f64, f64)>>, pick: RwSignal<Option<String>>) -> impl IntoView {
    let c = crate::ctx();
    let look = c.look();
    let me = id.clone();
    let g = Memo::new(move |_| c.snap.with(|s| s.games.iter().find(|g| g.id == me).cloned().unwrap_or_default()));
    let at = NodeRef::<leptos::html::Div>::new();
    let top = RwSignal::new(None::<f64>);
    // it lines up with the game it belongs to, and never leaves the screen
    Effect::new(move |_| {
        let Some(e) = at.get() else { return };
        anim::next_frame(move || {
            let high = e.offset_height() as f64;
            let all = window().inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(800.0);
            let mid = document().query_selector(".et[aria-pressed=true]").ok().flatten().map(|b| b.get_bounding_client_rect()).map(|r| r.top() + r.height() / 2.0).unwrap_or(all / 2.0);
            let t = (mid - high / 2.0).clamp(12.0, (all - high - 12.0).max(12.0));
            let _ = top.try_set(Some(t));
            let _ = spot.try_set(Some((t, t + high)));
        })
    });
    let art = move || g.with(|g| g.info.as_ref().map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() }).unwrap_or_default());
    let sub = move || g.with(|g| match (g.minutes(), g.last) { (0, _) => "Not played yet".into(), (m, 0) => hours(m), (m, l) => format!("{}, last played {}", hours(m), ago(l)) });
    let goals = Memo::new(move |_| g.with(|g| quest::goals(&g.note)));
    let done = move || g.with(|g| g.done().filter(|_| !g.live()));
    view! {
        <div class="efl" node_ref=at style=move || format!("--c:{};{}", if look == "tree" { g.with(|g| color(g.genre()).to_string()) } else { "var(--a)".into() }, top.get().map(|t| format!("top:{t:.0}px")).unwrap_or("top:12px;visibility:hidden".into()))>
            <div class="ea2">{move || Some(art()).filter(|a| !a.is_empty()).map(|a| view! { <img src=a alt="" draggable="false" /> })}<button class="ib" aria-label="Close" inner_html=svg("x") on:click=move |_| pick.set(None)></button>
                <button class="ib epn" title="Pinned games are always on the strip, and come first" aria-pressed=move || g.with(|g| g.pin).to_string() on:click=move |_| g.with_untracked(|g| put(g.id.clone(), Patch { pin: Some(!g.pin), ..Default::default() }))><span class="ico" inner_html=svg("pin")></span>{move || if g.with(|g| g.pin) { "Pinned" } else { "Pin to the Edge" }}</button></div>
            <div class="ebd">
                <h4>{move || g.with(|g| g.title.clone())}</h4>
                <p>{sub}</p>
                <friends::Playing g=g />
                {move || (look == "quest").then(|| goals.get().into_iter().take(4).map(|(i, t, d)| view! { <button class="eo" class:d=d on:click=move |_| { crate::leave_field(); g.with_untracked(|g| put(g.id.clone(), Patch { note: Some(quest::flip(&g.note, i)), ..Default::default() })) }><i></i>{t}</button> }).collect_view())}
                {move || (look != "quest").then(done).flatten().map(|d| view! { <div class="ebar" title=format!("{:.0}% of the main story", d * 100.0)><i style=format!("width:{:.0}%", d * 100.0)></i></div> })}
                <Note g=g />
                <plus::Guide g=g />
                <Act g=g word=match look { "quest" => "quest", "focus" => "Play", _ => "Activate" } />
                <button class="lk" on:click=move |_| goto(&format!("game:{id}"))>"Open in Phoenix"</button>
            </div>
        </div>
    }
}

/// What the strip asked the big window to show.
pub fn arrive(c: Ctx) {
    leptos::task::spawn_local(async move {
        let Ok(Some(to)) = api::call::<Option<String>>("goto_take", api::None_ {}).await else { return };
        if to.is_empty() {
            return;
        }
        // the packs have a look of their own there
        if c.atlas.get_untracked() && to != "packs" {
            c.sail(false)
        }
        // what a closing Atlas leaves behind has to settle first
        set_timeout(
            move || match to.as_str() {
                "search" => c.open(crate::Panel::Search),
                "calendar" => c.open(crate::Panel::Calendar),
                "friends" => c.open(crate::Panel::Friends),
                "packs" => c.open(crate::Panel::Craft),
                t => if let Some(id) = t.strip_prefix("game:") { c.show(id.into()) },
            },
            Duration::from_millis(60),
        );
    })
}
/// This page is the strip, not the launcher.
pub fn here() -> bool {
    window().unchecked_ref::<web_sys::Window>().location().hash().is_ok_and(|h| h == "#edge")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lately_beats_long_ago() {
        let t = 400 * 86400;
        let g = |id: &str, days: i64, h: u64| Game { id: id.into(), title: id.into(), installed: true, last: if days < 0 { 0 } else { t - days * 86400 }, store_min: h * 60, ..Default::default() };
        let mut far = g("gone", 0, 900);
        far.installed = false;
        let l = hottest(&[g("old", 300, 500), g("new", 0, 3), g("never", -1, 0), g("daily", 1, 200), far], t, 3);
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["daily", "new", "old"]);
        assert!(l.iter().all(|x| (0.0..=1.0).contains(&x.1)));
    }
}

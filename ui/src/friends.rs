//! Steam friends: whose face sits on which game.
use crate::util::*;
use crate::{api, ctx, Ctx, Panel};
use leptos::prelude::*;
use shared::*;
use std::time::Duration;

fn ask(c: Ctx) {
    leptos::task::spawn_local(async move {
        if let Ok(f) = api::call::<Friends>("friends", api::None_ {}).await {
            if c.friends.with_untracked(|o| *o != f) {
                c.friends.set(f)
            }
        }
    });
}
/// Asks every minute and a half, only while somebody can see the answer.
pub fn follow(c: Ctx, seen: Signal<bool>) {
    let want = Memo::new(move |_| (seen.get(), c.snap.with(|s| (s.settings.friends && !s.games.is_empty(), s.link.on))));
    Effect::new(move |_| match want.get() {
        (true, (true, _)) => ask(c),
        (_, (false, _)) => c.friends.set(Default::default()),
        _ => {}
    });
    let _ = set_interval_with_handle(
        move || {
            if matches!(want.get_untracked(), (true, (true, true))) && !document().hidden() {
                ask(c)
            }
        },
        Duration::from_secs(90),
    );
    api::listen("friends", move |v| {
        if let Ok(f) = serde_wasm_bindgen::from_value::<Friends>(v) {
            if want.get_untracked().0 && c.friends.with_untracked(|o| *o != f) {
                c.friends.set(f)
            }
        }
    });
}
/// The friends in this game right now.
pub fn on(c: Ctx, id: &str) -> Vec<Friend> {
    c.friends.with(|f| f.list.iter().filter(|x| !x.title.is_empty() && x.game == id).cloned().collect())
}
pub fn names(l: &[Friend]) -> String {
    match l {
        [] => String::new(),
        [a] => a.name.clone(),
        [a, b] => format!("{} and {}", a.name, b.name),
        [a, b, r @ ..] => format!("{}, {} and {} more", a.name, b.name, r.len()),
    }
}
fn letter(f: &Friend) -> String {
    f.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or("?".into())
}
fn tint(f: &Friend) -> String {
    mix(color(GENRES[hash(&f.id) as usize % GENRES.len()]), "#10143a", 0.45)
}

/// A round face inside a drawing, centred on 0,0. The letter shows when the picture doesn't come.
fn dot(f: &Friend, r: f64) -> String {
    let img = if f.face.is_empty() { String::new() } else { format!(r#"<image href="{}" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" style="clip-path:circle(50%)"/>"#, esc(&f.face), -r, -r, r * 2.0, r * 2.0) };
    format!(r##"<circle r="{:.1}" fill="#0a0d20"/><circle r="{:.1}" fill="#45cf8b"/><circle r="{r}" fill="{}"/><text class="fr-t" y="{:.1}" text-anchor="middle" style="font-size:{:.0}px">{}</text>{img}"##, r + 4.0, r + 2.4, tint(f), r * 0.36, r, esc(&letter(f)))
}
/// Faces at the upper left of a node, one behind the other.
pub fn on_node(l: &[Friend], x: f64, y: f64) -> String {
    let n = l.len().min(3);
    let mut s: String = (0..n).rev().map(|i| format!(r#"<g transform="translate({:.1} {:.1})"><g class="fr-p">{}</g></g>"#, x - i as f64 * 13.0, y, dot(&l[i], 10.0))).collect();
    if l.len() > 3 {
        s += &format!(r#"<text x="{:.1}" y="{:.1}" text-anchor="end">+{}</text>"#, x - 42.0, y + 5.0, l.len() - 3);
    }
    s
}
/// Small boats lying off an island, each with a friend's face on its sail.
pub fn boats(l: &[Friend], r: f64) -> String {
    l.iter()
        .take(4)
        .enumerate()
        .map(|(i, f)| {
            // round the right and the top, as the name is written below
            let a = 0.12 - i as f64 * 0.6;
            format!(r##"<g transform="translate({:.1} {:.1})"><g class="bob"><path d="M-14 8H14L9 15H-9Z" fill="#7a4a26" stroke="#2a1608"/><path d="M0 8V-4" stroke="#3a2412" stroke-width="2"/><g transform="translate(0 -11)">{}</g></g></g>"##, a.cos() * (r * 1.3 + 22.0), a.sin() * (r + 26.0), dot(f, 11.0))
        })
        .collect()
}

/// One face outside of a drawing.
pub fn face(f: &Friend) -> impl IntoView {
    let lost = RwSignal::new(f.face.is_empty());
    let src = f.face.clone();
    view! { <i class="fr-f" title=f.name.clone() style=format!("--f:{}", tint(f))>{letter(f)}{move || (!lost.get()).then(|| view! { <img src=src.clone() alt="" draggable="false" on:error=move |_| lost.set(true) /> })}</i> }
}
/// Up to three faces that overlap a little.
pub fn faces(l: Vec<Friend>) -> impl IntoView {
    let more = l.len().saturating_sub(3);
    (!l.is_empty()).then(|| view! { <span class="fr-s" title=names(&l)>{l.iter().take(3).map(face).collect_view()}{(more > 0).then(|| view! { <em>{format!("+{more}")}</em> })}</span> })
}

/// "Bo and Zoe are playing this now", or nothing.
#[component]
pub fn Playing(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let l = Memo::new(move |_| g.with(|g| on(c, &g.id)));
    move || {
        let l = l.get();
        (!l.is_empty()).then(|| {
            let t = format!("{} {} playing this now", names(&l), if l.len() == 1 { "is" } else { "are" });
            view! { <p class="fr-l">{faces(l)}<span>{t}</span></p> }
        })
    }
}

/// One entry for each game, the fullest first: its name, its id when it's in the list, and who plays it.
fn by_game(l: Vec<Friend>) -> Vec<(String, String, Vec<Friend>)> {
    let mut v: Vec<(String, String, Vec<Friend>)> = vec![];
    for f in l.into_iter().filter(|f| !f.title.is_empty()) {
        match v.iter_mut().find(|x| if f.game.is_empty() { x.0 == f.title } else { x.1 == f.game }) {
            Some(x) => x.2.push(f),
            None => v.push((f.title.clone(), f.game.clone(), vec![f])),
        }
    }
    v.sort_by_key(|x| std::cmp::Reverse(x.2.len()));
    v
}
/// Whether a friend fits what was typed, by their name or their game.
fn fits(f: &Friend, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || f.name.to_lowercase().contains(&q) || f.title.to_lowercase().contains(&q)
}

/// A friend with a way to write to them. What they do stands under the name.
fn mate(c: Ctx, f: Friend, what: &'static str) -> impl IntoView {
    #[derive(serde::Serialize)]
    struct A {
        id: String,
        chat: bool,
    }
    let id = StoredValue::new(f.id.clone());
    let go = move |chat: bool| {
        leptos::task::spawn_local(async move {
            if let Err(e) = api::call::<()>("friend", A { id: id.get_value(), chat }).await {
                c.fail(&e)
            }
        })
    };
    let (a, b) = (format!("Write to {}", f.name), format!("{}'s Steam profile", f.name));
    view! {
        <div class="pl-m" class:off=!f.online class:idl={f.online && f.title.is_empty()} role="listitem">
            {face(&f)}<span><b>{f.name.clone()}</b>{(!what.is_empty()).then(|| view! { <small>{what}</small> })}</span>
            <button class="pl-i" aria-label=a.clone() title=a inner_html=svg("chat") on:click=move |_| go(true)></button>
            <button class="pl-i" aria-label=b.clone() title=b inner_html=svg("who") on:click=move |_| go(false)></button>
        </div>
    }
}

/// Every friend in one place: the ones in a game first, then who is online, then everybody else.
#[component]
pub fn Page() -> impl IntoView {
    let c = ctx();
    let q = RwSignal::new(String::new());
    let set = Memo::new(move |_| c.snap.with(|s| s.settings.friends));
    let ok = Memo::new(move |_| c.friends.with(|f| f.ok));
    let some = Memo::new(move |_| c.friends.with(|f| !f.list.is_empty()));
    let pick = move |f: fn(&Friend) -> bool| Memo::new(move |_| q.with(|q| c.friends.with(|l| l.list.iter().filter(|x| f(x) && fits(x, q)).cloned().collect::<Vec<_>>())));
    let (busy, idle, away) = (pick(|f| !f.title.is_empty()), pick(|f| f.title.is_empty() && f.online), pick(|f| f.title.is_empty() && !f.online));
    let sum = move || c.friends.with(|f| {
        let (n, p, o) = (f.list.len(), f.list.iter().filter(|x| !x.title.is_empty()).count(), f.list.iter().filter(|x| x.online || !x.title.is_empty()).count());
        (f.ok && n > 0).then(|| format!("{n} in all, {o} online, {p} playing"))
    });
    let card = move |(t, id, l): (String, String, Vec<Friend>)| {
        let g = c.snap.with_untracked(|s| s.games.iter().find(|g| !id.is_empty() && g.id == id).cloned());
        let art = g.as_ref().and_then(|g| g.info.as_ref()).map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() }).filter(|a| !a.is_empty());
        let hue = color(g.as_ref().map(|g| g.genre()).unwrap_or(GENRES[hash(&t) as usize % GENRES.len()])).to_string();
        let n = l.len();
        view! {
            <section class="pl-g" style=format!("--c:{hue}")>
                {art.map(|a| view! { <img class="pl-a" src=a alt="" loading="lazy" draggable="false" /> })}
                {if g.is_some() { view! { <button class="pl-t" title="Show this game" on:click=move |_| c.show(id.clone())><b>{t}</b><span class="ico" inner_html=svg("chevR")></span></button> }.into_any() } else { view! { <div class="pl-t"><b>{t}</b><small>"Not in your list"</small></div> }.into_any() }}
                <p>{if n == 1 { "1 friend is in this game".to_string() } else { format!("{n} friends are in this game") }}</p>
                <div role="list">{l.into_iter().map(|f| mate(c, f, "")).collect_view()}</div>
            </section>
        }
    };
    let part = move |t: &'static str, what: &'static str, l: Memo<Vec<Friend>>| {
        let any = Memo::new(move |_| l.with(|l| !l.is_empty()));
        move || any.get().then(|| view! {
            <h4 class="pl-h">{t}<em>{move || l.with(|l| l.len())}</em></h4>
            <div class="pl-r" role="list"><For each=move || l.get() key=|f| format!("{}{}{}", f.id, f.name, f.face) children=move |f| mate(c, f, what) /></div>
        })
    };
    let body = move || {
        if !set.get() {
            return view! { <div class="pl-n"><span inner_html=svg("pals")></span><h4>"Steam friends are switched off"</h4><p>"Phoenix can show who is online and what they're playing."</p><button class="act" on:click=move |_| c.tune(|s| s.friends = true)>"Switch it on"</button></div> }.into_any();
        }
        if !ok.get() || !some.get() {
            let t = move || if c.friends.with(|f| f.why.is_empty() && !f.ok) { "Asking Steam who is there…".to_string() } else { state(c) };
            return view! { <div class="pl-n"><span inner_html=svg("pals")></span><p>{t}</p>{move || c.friends.with(|f| f.why == "link").then(|| view! { <button class="act" on:click=move |_| c.open(Panel::Settings)>"Open settings"</button> })}</div> }.into_any();
        }
        view! {
            {move || busy.with(|l| !l.is_empty()).then(|| view! { <h4 class="pl-h on">"Playing now"<em>{move || busy.with(|l| l.len())}</em></h4> })}
            <div class="pl-c"><For each=move || by_game(busy.get()) key=|x| format!("{x:?}") children=card /></div>
            {part("Online", "Online", idle)}
            {part("Offline", "", away)}
            {move || (busy.with(|l| l.is_empty()) && idle.with(|l| l.is_empty()) && away.with(|l| l.is_empty())).then(|| view! { <div class="pl-n"><p>"No friend or game by that name."</p></div> })}
        }.into_any()
    };
    view! {
        <div class="fpl">
            <header><h3>"Friends"</h3><span class="pl-s">{sum}</span>
                <label class="qse"><span class="ico" inner_html=svg("find")></span><input placeholder="Find a friend or a game" spellcheck="false" aria-label="Find a friend or a game" prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e)) /></label>
                <button class="ib pl-x" aria-label="Close" inner_html=svg("x") on:click=move |_| c.open(Panel::None)></button></header>
            <div class="pl-b">{body}</div>
        </div>
    }
}

/// In the title bar: how many friends are playing, and who plays what.
#[component]
pub fn Pill() -> impl IntoView {
    let c = ctx();
    let busy = Memo::new(move |_| c.friends.with(|f| f.list.iter().filter(|x| !x.title.is_empty()).cloned().collect::<Vec<_>>()));
    let idle = Memo::new(move |_| c.friends.with(|f| f.list.iter().filter(|x| x.online && x.title.is_empty()).count()));
    let open = RwSignal::new(false);
    let play = Memo::new(move |_| busy.with(|b| !b.is_empty()));
    // Focus has no other way to the friends page, so there it stays
    let any = Memo::new(move |_| play.get() || c.look() == "focus" && c.friends.with(|f| f.ok && !f.list.is_empty()));
    Effect::new(move |_| if !play.get() { open.set(false) });
    let list = move || {
        by_game(busy.get()).into_iter().enumerate().map(|(n, (t, id, l))| {
            let (who, away) = (names(&l), id.is_empty());
            view! { <button class="up" style=format!("--n:{n}") disabled=away title=if away { "Not in your list" } else { "Show this game" } on:click=move |_| { open.set(false); c.show(id.clone()) }>{faces(l)}<span><b>{t}</b><small>{who}</small></span></button> }
        }).collect_view()
    };
    move || any.get().then(|| view! {
        <div class="fr-w">
            <button class="fr-b" aria-expanded=move || open.get().to_string() on:click=move |_| if play.get_untracked() { open.update(|o| *o = !*o) } else { c.open(if c.panel.get_untracked() == Panel::Friends { Panel::None } else { Panel::Friends }) }>
                {move || faces(busy.get())}{move || (!play.get()).then(|| view! { <i class="ico" inner_html=svg("pals")></i> })}<span>{move || match busy.with(|b| b.len()) { 0 => Some(idle.get()).filter(|n| *n > 0).map(|n| format!("{n} online")).unwrap_or("Friends".into()), 1 => "1 friend playing".to_string(), n => format!("{n} friends playing") }}</span></button>
            {move || open.get().then(|| view! {
                <div class="fr-x" on:click=move |_| open.set(false)></div>
                <div class="fr-d" role="dialog" aria-label="Friends playing">{list}{move || Some(idle.get()).filter(|n| *n > 0).map(|n| view! { <p>{if n == 1 { "1 more is online".to_string() } else { format!("{n} more are online") }}</p> })}<button class="lk fr-a" on:click=move |_| { open.set(false); c.open(Panel::Friends) }>"All friends"</button></div>
            })}
        </div>
    })
}

/// How friends are doing, in words for the settings.
pub fn state(c: Ctx) -> String {
    c.friends.with(|f| match f.why.as_str() {
        _ if f.ok => match (f.list.len(), f.list.iter().filter(|x| !x.title.is_empty()).count()) {
            (0, _) => "Working. Your Steam friends list is empty.".into(),
            (n, k) => format!("Working. {n} friends, {k} playing now."),
        },
        "link" => "Link your tracker first, Phoenix asks Steam through it.".into(),
        "steam" => "Phoenix couldn't find a Steam account on this PC. Sign in to Steam once.".into(),
        "key" => "The website still needs its Steam key before this can work.".into(),
        "private" => "Your friends list is private on Steam. In your Steam profile, set Game details and Friends list to Public.".into(),
        "site" => "The website doesn't know this yet. It needs its latest version.".into(),
        "away" => "The website can't be reached right now. Phoenix tries again by itself.".into(),
        _ => "Their faces show up on the games they're playing.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_short() {
        let f = |n: &str| Friend { name: n.into(), ..Default::default() };
        assert_eq!([1, 2, 5].map(|n| names(&["Al", "Bo", "Cy", "Di", "Ed"][..n].iter().map(|x| f(x)).collect::<Vec<_>>())), ["Al", "Al and Bo", "Al, Bo and 3 more"]);
    }

    #[test]
    fn friends_gather_by_game() {
        let f = |n: &str, t: &str, g: &str| Friend { name: n.into(), title: t.into(), game: g.into(), ..Default::default() };
        let l = by_game(vec![f("Al", "Dota", ""), f("Bo", "Terraria", "steam:1"), f("Cy", "", ""), f("Di", "Terraria (beta)", "steam:1")]);
        assert_eq!(l.iter().map(|x| (x.0.as_str(), x.2.len())).collect::<Vec<_>>(), [("Terraria", 2), ("Dota", 1)]);
        assert!(fits(&f("Zoe", "Dota", ""), " ZO") && fits(&f("Zoe", "Dota", ""), "dot") && !fits(&f("Zoe", "", ""), "bo"));
    }

    #[test]
    fn a_name_cannot_break_the_drawing() {
        let f = Friend { id: "1".into(), name: "<b>".into(), face: "https://x/\"onload=\"a".into(), title: "x".into(), ..Default::default() };
        let s = on_node(&[f.clone()], -20.0, -20.0) + &boats(&[f], 20.0);
        assert!(!s.contains("<b>") && !s.contains("\"onload"));
        assert_eq!(on_node(&[], 0.0, 0.0), "");
    }
}
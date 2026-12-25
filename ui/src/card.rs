//! The game card on the right, and the study page behind it.
use crate::alive::{paper, Alive};
use crate::extras::*;
use crate::friends::Playing;
use crate::kin::{Alike, Lane, Pin, Series};
use crate::parts::*;
use crate::plus::{Guide, Perf};
use crate::util::*;
use crate::{api, ctx, Panel};
use leptos::prelude::*;
use shared::*;
use std::f64::consts::{FRAC_PI_2, TAU};

pub fn game() -> Memo<Game> {
    let c = ctx();
    Memo::new(move |_| {
        let id = c.sel.get();
        c.snap.with(|s| s.games.iter().find(|g| g.id == id).cloned().unwrap_or_default())
    })
}
pub fn put(id: String, p: Patch) {
    #[derive(serde::Serialize)]
    struct A {
        id: String,
        p: Patch,
    }
    api::send("patch", A { id, p });
}

pub fn sessions(id: &str) -> Vec<Session> {
    ctx().snap.with(|s| s.sessions.iter().rev().filter(|x| x.id == id).cloned().collect())
}

/// What Steam's players say, as a sentence, and how many of ten little figures light up.
fn crowd(pct: u32, all: u64) -> (String, u32) {
    let n = (pct.min(100) + 5) / 10;
    let t = match n {
        _ if all == 0 => return ("No player reviews on Steam".into(), 0),
        0 => "Hardly any player recommends it".into(),
        10 => "Nearly every player recommends it".into(),
        n => format!("{n} in 10 players recommend it"),
    };
    (t, n)
}

/// Your score and the critics' in two rings, and next to them what the players think. Your ring is also where you score.
#[component]
fn Rated(g: Memo<Game>, det: RwSignal<Option<Details>>) -> impl IntoView {
    let open = RwSignal::new(false);
    let you = Memo::new(move |_| g.with(|g| g.score).filter(|s| *s > 0.0));
    let crit = Memo::new(move |_| g.with(|g| g.critic).max(det.with(|d| d.as_ref().map(|d| d.metacritic).unwrap_or(0))));
    let all = Memo::new(move |_| g.with(|g| g.info.as_ref().map(|i| (i.review_pct, i.reviews)).unwrap_or_default()));
    let ring = |full: Signal<f64>| view! { <svg viewBox="0 0 72 72" aria-hidden="true"><circle cx="36" cy="36" r="32" /><circle class="on" cx="36" cy="36" r="32" pathLength="100" style=move || format!("stroke-dasharray:{:.1} 200;opacity:{}", full.get(), (full.get() > 0.0) as u8) /></svg> };
    view! {
        <div class="rtd">
            <button class="rt-o you1" class:nil=move || you.get().is_none() aria-expanded=move || open.get().to_string() title="Score this game" on:click=move |_| open.update(|o| *o = !*o)>
                <span>{ring(Signal::derive(move || you.get().unwrap_or(0.0) as f64 * 10.0))}{move || match you.get() { Some(v) => view! { <b>{format!("{v}")}</b> }.into_any(), None => view! { <i class="ico" inner_html=svg("add")></i> }.into_any() }}</span>
                <small>{move || if you.get().is_some() { "You" } else { "Score it" }}</small>
            </button>
            <div class="rt-o" class:nil=move || crit.get() == 0>
                <span>{ring(Signal::derive(move || crit.get() as f64))}<b>{move || match crit.get() { 0 => "–".to_string(), n => n.to_string() }}</b></span><small>"Critics"</small>
            </div>
            <div class="rt-p">
                <p>{move || { let (p, n) = all.get(); crowd(p, n).0 }}</p>
                <div aria-hidden="true">{move || { let (p, n) = all.get(); let on = crowd(p, n).1; (0..10).map(|i| view! { <i class:on={i < on} style=format!("--n:{i}")></i> }).collect_view() }}</div>
                {move || Some(all.get()).filter(|a| a.1 > 0).map(|(p, n)| view! { <small>{format!("{p}% of {} on Steam", commas(n))}</small> })}
            </div>
        </div>
        <Fold open=open.into()><div class="rt-s"><Score at=Signal::derive(move || g.with(|g| g.score)) set=Callback::new(move |v| put(g.with_untracked(|g| g.id.clone()), Patch { score: Some(v), ..Default::default() })) /></div></Fold>
    }
}

#[component]
pub fn Note(g: Memo<Game>) -> impl IntoView {
    let id = g.with_untracked(|g| g.id.clone());
    let first = g.with_untracked(|g| g.note.clone());
    let id2 = id.clone();
    let area = NodeRef::<leptos::html::Textarea>::new();
    // a note that changed on the website shows up, unless you're typing in it right now
    let text = Memo::new(move |_| g.with(|g| g.note.clone()));
    let own = id.clone();
    Effect::new(move |_| {
        let t = text.get();
        let (Some(a), true) = (area.get(), g.with_untracked(|g| g.id == own)) else { return };
        let typing = document().active_element().is_some_and(|e| e.is_same_node(Some(a.as_ref())));
        if !typing && a.value() != t {
            a.set_value(&t)
        }
    });
    let wait = StoredValue::new_local(None::<TimeoutHandle>);
    let save = move |id: &String, v: String| put(id.clone(), Patch { note: Some(v), ..Default::default() });
    view! {
        <textarea node_ref=area class="note" rows="3" aria-label="Your notes" placeholder="Write what this game taught you…" prop:value=first
            on:input=move |e| {
                let (v, id) = (event_target_value(&e), id.clone());
                if let Some(h) = wait.get_value() { h.clear() }
                wait.set_value(set_timeout_with_handle(move || save(&id, v), std::time::Duration::from_millis(700)).ok());
            }
            on:change=move |e| {
                if let Some(h) = wait.get_value() { h.clear() }
                save(&id2, event_target_value(&e))
            }></textarea>
    }
}

pub const STATES: [(&str, &str); 8] = [("Auto", ""), ("Playing", "Playing"), ("Live", "Live"), ("Paused", "Paused"), ("Finished", "Finished"), ("Planned", "Planned"), ("Watching", "Watching"), ("Abandoned", "Abandoned")];

#[component]
pub fn Mine(g: Memo<Game>) -> impl IntoView {
    let id = move || g.with_untracked(|g| g.id.clone());
    view! {
        <h5>"Your score"</h5>
        <Score at=Signal::derive(move || g.with(|g| g.score)) set=Callback::new(move |v| put(id(), Patch { score: Some(v), ..Default::default() })) />
        <h5>"Progress"</h5>
        <div class="chips" role="group" aria-label="Progress">
            // the tracker always has a status, so there is nothing to work out for its games
            {move || { let n = g.with(|g| g.site > 0) as usize; STATES.into_iter().skip(n).map(|(t, v)| view! {
                <button class="chip" aria-pressed=move || g.with(|g| g.status == v).to_string() on:click=move |_| put(id(), Patch { status: Some(v.into()), ..Default::default() })>{t}</button>
            }).collect_view() }}
        </div>
        <Tracked g=g />
        <Lane g=g />
        <Pin g=g />
        <ModeBox g=g />
        {move || g.with(|g| g.installed).then(|| view! { <Guide g=g /> })}
        <h5>"Pause the clock after"</h5>
        <IdlePick own=true at=Signal::derive(move || g.with(|g| g.idle.map(|i| i as i32).unwrap_or(-1))) set=Callback::new(move |v| put(id(), Patch { idle: Some(v), ..Default::default() })) />
        <crate::gone::Uninstall g=g />
    }
}

/// Whether the game is in the tracker, and the button that puts it there.
#[component]
pub fn Tracked(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let busy = RwSignal::new(false);
    let on = Memo::new(move |_| c.snap.with(|s| s.link.on));
    let there = Memo::new(move |_| g.with(|g| g.site > 0));
    let add = move |_| {
        busy.set(true);
        let id = g.with_untracked(|g| g.id.clone());
        leptos::task::spawn_local(async move {
            match api::call::<()>("track", api::Id { id }).await {
                Ok(()) => c.say("Added to your tracker."),
                Err(e) => c.fail(&e),
            }
            let _ = busy.try_set(false);
        });
    };
    let open = move |_| api::send("open_tracker", api::Id { id: g.with_untracked(|g| g.id.clone()) });
    move || on.get().then(|| view! {
        <h5>"Your tracker"</h5>
        {if there.get() {
            view! { <button class="btn wide" on:click=open><span class="ico" inner_html=svg("check")></span>"In your tracker, open its page"</button> }.into_any()
        } else {
            view! { <button class="btn wide" class:spin=move || busy.get() disabled=move || busy.get() on:click=add><span class="ico" inner_html=move || svg(if busy.get() { "sync" } else { "add" })></span>{move || if busy.get() { "Adding…" } else { "Add to your tracker" }}</button> }.into_any()
        }}
    })
}

#[component]
pub fn Card() -> impl IntoView {
    let c = ctx();
    let g = game();
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let det = details_soon(g);
    view! {
        <aside class="tcard" style=move || format!("--c:{}", g.with(|g| color(g.genre()))) aria-label="Selected game">
            {move || {
                if id.get().is_empty() {
                    return view! { <div class="cin"><p class="tde pad">"Pick a game on the tree."</p></div> }.into_any();
                }
                let head = move || g.with(|g| {
                    let r = rank(g);
                    let h = g.info.as_ref().map(|i| i.hero.clone()).filter(|h| !h.is_empty());
                    let bare = h.is_none();
                    view! {
                        <div class="hero" class:none=bare>
                            {h.map(|h| view! { <img src=h alt="" draggable="false" /> })}
                            <div class="ht"><h4>{g.title.clone()}</h4><span><button class="gnb" title="Change its branch on the tree" on:click=move |_| c.lane.update(|n| *n += 1)>{g.genre().to_string()}<i inner_html=svg("chevD")></i></button>{RANKS[r]}</span></div>
                        </div>
                        <div class="rks">
                            {(1..=5).map(|n| view! { <i class:on=n <= r style=format!("--n:{n}")></i> }).collect_view()}
                            <span>{if g.minutes() == 0 { "No hours yet".into() } else if r < 5 { format!("{}, next rank at {} h", hours(g.minutes()), STEPS[r]) } else { format!("{}, top rank", hours(g.minutes())) }}</span>
                            <small>{place(g)}</small>
                        </div>
                    }
                });
                let about = move || g.with(|g| {
                    let i = g.info.clone().unwrap_or_default();
                    if i.desc.is_empty() { None } else { Some(view! { <p class="tde">{i.desc.clone()}</p>{i.wiki.then(|| view! { <small class="wk0">"From Wikipedia"</small> })} }) }
                });
                let facts = move || g.with(|g| {
                    let i = g.info.clone().unwrap_or_default();
                    view! {
                            <div class="tfx t3">
                                {det.with(|d| weight(g, d.as_ref())).map(|(n, t)| view! { <span><b>{n}</b>{t}</span> })}
                                <span><b>{if i.price.is_empty() { "–".into() } else { i.price.clone() }}</b>{if i.off > 0 { format!("{}% off", i.off) } else { "Steam price".into() }}</span>
                                <span><b>{ago(g.last)}</b>"last played"</span>
                            </div>
                    }
                });
                let gains = move || {
                    let l = sessions(&id.get());
                    if l.is_empty() {
                        view! { <p class="tde">"Play it once from here to earn your first point."</p> }.into_any()
                    } else {
                        view! { <div class="tgn">{l.into_iter().take(4).map(|s| view! { <span><b>{if s.secs < 60 { "Under a minute".into() } else { format!("+{}", hours(s.secs / 60)) }}</b>{ago(s.start)}</span> }).collect_view()}</div> }.into_any()
                    }
                };
                let unknown = move || g.with(|g| g.info.is_none() && !matches!(g.src.as_str(), "Steam" | "Tracker"));
                view! {
                    <div class="cin">
                        {head}
                        <div class="tsc">
                            <Playing g=g />
                            <Alive g=g />
                            {about}
                            <Rated g=g det=det />
                            {facts}
                            <Series g=g />
                            {move || unknown().then(|| view! { <button class="btn wide" on:click=move |_| c.panel.set(Panel::Add(Some(id.get_untracked())))><span class="ico" inner_html=svg("ask")></span>"Which game is this?"</button> })}
                            <h5>"Notes"</h5>
                            <Note g=g />
                            <h5>"Recent gains"</h5>
                            {gains}
                            <Mine g=g />
                        </div>
                        <button class="study" on:click=move |_| c.panel.set(Panel::Study)>
                            <span class="ico" inner_html=svg("book")></span><span><b>"Study this skill"</b><small>"Specs, news, reviews, prices and more"</small></span><span class="ico go" inner_html=svg("chevR")></span>
                        </button>
                        <div class="tac">
                            <Act g=g />
                            <button class="ib fav" aria-label="Edit" title="Edit this game" inner_html=svg("note") on:click=move |_| c.open(Panel::Edit)></button>
                            <button class="ib fav" aria-label="Favourite" title="Favourite" aria-pressed=move || g.with(|g| g.fav.to_string()) inner_html=svg("heart")
                                on:click=move |_| g.with_untracked(|g| put(g.id.clone(), Patch { fav: Some(!g.fav), ..Default::default() }))></button>
                        </div>
                    </div>
                }.into_any()
            }}
        </aside>
    }
}

const TOPICS: [(&str, &str); 9] = [("About", "book"), ("Pictures", "image"), ("Your PC", "chip"), ("Price", "tag"), ("Scores", "star"), ("News", "news"), ("Play time", "clock"), ("Achievements", "trophy"), ("Yours", "note")];

/// Asks the store about a game, once per page.
pub fn details(steam_id: u32) -> RwSignal<Option<Details>> {
    let det = RwSignal::new((steam_id == 0).then(Details::default));
    if steam_id > 0 {
        leptos::task::spawn_local(async move {
            let d = api::call::<Details>("details", api::SteamId { steam_id }).await.unwrap_or_default();
            let _ = det.try_set(Some(d));
        });
    }
    det
}
/// Asks the tracker for everything it knows about a game, and remembers it until it's edited.
pub fn extra(g: &Game) -> RwSignal<Option<Page>> {
    let c = ctx();
    let out = RwSignal::new(c.pages.with_value(|p| p.get(&g.id).cloned()));
    if g.site > 0 && out.with_untracked(|o| o.is_none()) && c.snap.with_untracked(|s| s.link.on) {
        let id = g.id.clone();
        leptos::task::spawn_local(async move {
            if let Ok(x) = api::call::<Page>("page", api::Id { id: id.clone() }).await {
                c.pages.update_value(|p| drop(p.insert(id, x.clone())));
                let _ = out.try_set(Some(x));
            }
        });
    }
    out
}
fn some(v: &Option<String>) -> Option<String> {
    v.clone().filter(|v| !v.trim().is_empty())
}
/// What only the website knows: the long text, how long the game is, and what it belongs to.
pub fn more(x: &Page) -> impl IntoView {
    view! { {beat(x)}{lore(x)} }
}
/// How long the game is.
pub fn beat(x: &Page) -> impl IntoView {
    let h = |v: Option<f64>| v.map(|v| format!("{v} h"));
    let b = x.hltb.clone().unwrap_or_default();
    let len: Vec<(&str, String)> = [("Main story", h(b.main)), ("With extras", h(b.main_extra)), ("Everything", h(b.completionist))].into_iter().filter_map(|(k, v)| Some((k, v?))).collect();
    (!len.is_empty()).then(|| view! { <h5>"How long it is"</h5><div class="fcs">{len.into_iter().enumerate().map(|(n, (k, v))| view! { <div class="fc up" style=format!("--n:{n}")><small>{k}</small><b>{v}</b></div> }).collect_view()}</div> })
}
/// The long text and what the game belongs to.
pub fn lore(x: &Page) -> impl IntoView {
    let long = some(&x.description).filter(|d| Some(d) != x.summary.as_ref());
    let kin: Vec<(&str, Vec<String>)> = [("Series", x.series.iter().cloned().collect()), ("Comes after", x.prequels.clone()), ("Followed by", x.sequels.clone()), ("Same world", x.connected.clone())].into_iter().filter(|(_, v): &(&str, Vec<String>)| v.iter().any(|v| !v.is_empty())).collect();
    let nite = x.in_fortnite.then(|| some(&x.fortnite_note).unwrap_or("It has something in Fortnite.".into()));
    view! {
        {long.map(|t| view! { <p class="tde long">{t}</p> })}
        {(!kin.is_empty()).then(|| view! { <h5>"What it belongs to"</h5>{kin.into_iter().map(|(k, v)| view! { <div class="kin"><small>{k}</small><div class="tags">{v.into_iter().map(|t| view! { <span>{t}</span> }).collect_view()}</div></div> }).collect_view()} })}
        {nite.map(|t| view! { <h5>"In Fortnite"</h5><p class="tde">{t}</p> })}
    }
}
/// Prices everywhere, and each platform with its own date, features and performance.
pub fn shops(x: &Page) -> impl IntoView {
    let mut by: Vec<Price> = vec![];
    for p in &x.prices {
        match by.iter_mut().find(|b| b.store == p.store) {
            Some(b) if p.region == "US" => *b = p.clone(),
            None => by.push(p.clone()),
            _ => {}
        }
    }
    let name = |k: &str| match k { "steam" => "Steam".into(), "playstation" => "PlayStation".into(), "xbox" => "Xbox".into(), "nintendo" | "eshop" => "Nintendo".into(), "epic" => "Epic Games".into(), "gog" => "GOG".into(), "official" => "Website".into(), "eshopPrices" => "eShop prices".into(), k => k.to_string() };
    let links: Vec<(String, String)> = x.store_links.iter().filter(|l| l.1.starts_with("https://")).map(|(k, u)| (name(k), u.clone())).collect();
    let feel: Vec<(&str, String)> = [("On PS5 Pro", "ps5pro"), ("On Steam Deck", "steamdeck")].into_iter().filter_map(|(t, k)| Some((t, x.performance.get(k)?.clone()))).collect();
    view! {
        {(!by.is_empty()).then(|| view! { <h5>"Prices"</h5><div class="fcs">{by.into_iter().enumerate().map(|(n, p)| view! { <div class="fc up" style=format!("--n:{n}")><small>{format!("{}, {}", name(&p.store), p.region)}</small><b>{p.formatted}{(p.discount > 0).then(|| view! { <em>{format!("{}% off", p.discount)}</em> })}</b></div> }).collect_view()}</div> })}
        {(!x.platforms.is_empty()).then(|| view! { <h5>"Platforms"</h5>{x.platforms.iter().map(|p| {
            let day = match (p.release_date.as_deref().and_then(day), p.precision.as_deref()) { (Some(d), Some("day") | None) => full_date(d * 86400 + 43200), (Some(d), Some("month")) => full_date(d * 86400 + 43200).split(' ').next().unwrap_or("").to_string() + &format!(" {}", ymd(d).0), (Some(d), Some("tba")) if d == 0 => String::new(), (Some(d), _) => ymd(d).0.to_string(), _ => "No date".into() };
            view! { <div class="plt"><b>{plat(&p.platform)}</b><span>{day}</span><span>{[p.features.join(", "), p.performance.clone()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ")}</span></div> }
        }).collect_view()} })}
        {feel.into_iter().map(|(t, v)| view! { <div class="plt"><b>{t}</b><span></span><span>{v}</span></div> }).collect_view()}
        {(!links.is_empty()).then(|| view! { <h5>"Open in your browser"</h5><div class="acts2">{links.into_iter().map(|(k, url)| view! { <button class="btn" on:click=move |_| api::send("open_url", api::Url { url: url.clone() })>{k}</button> }).collect_view()}</div> })}
    }
}

/// Name, minimum, recommended, what this PC has, and whether that's enough where it can be told.
pub fn parts(d: &Details, pc: &Pc) -> Vec<(&'static str, String, String, String, Option<bool>)> {
    let find = |l: &[(String, String)], k: &[&str]| l.iter().find(|x| k.iter().any(|k| x.0.to_lowercase().starts_with(k))).map(|x| x.1.clone()).unwrap_or("Not listed".into());
    let rows = [("Processor", &["processor"][..], pc.cpu.clone()), ("Graphics", &["graphics", "video"][..], pc.gpu.clone()), ("Memory", &["memory"][..], format!("{} GB RAM", pc.ram_gb)), ("Windows", &["os"][..], pc.os.clone()), ("Storage", &["storage", "hard"][..], String::new())];
    rows.into_iter()
        .map(|(n, k, mine)| {
            let (a, b) = (find(&d.min, k), find(&d.rec, k));
            // memory is compared by number, the others by how strong their names are known to be
            let ok = gear::ratio(n, &b, pc).or_else(|| gear::ratio(n, &a, pc)).map(|r| r >= gear::ENOUGH);
            (n, a, b, mine, ok)
        })
        .collect()
}
/// In one sentence, whether this PC can run it.
pub fn fit(d: &Details, pc: &Pc) -> Option<(u8, String)> {
    let (k, part, need, _) = gear::judge(&d.min, &d.rec, pc);
    let part = match part.as_str() { "Graphics" => "graphics card".to_string(), p => p.to_lowercase() };
    let need = need.split([',', '/', ';']).next().unwrap_or("").trim().to_string();
    match k {
        1 => Some((1, format!("Your {part} is below what it needs at least: {need}."))),
        2 if d.rec.is_empty() => Some((3, "Your PC has what it needs.".into())),
        2 => Some((2, format!("It runs, but your {part} is below what is recommended: {need}."))),
        3 => Some((3, "Your PC has everything that is recommended.".into())),
        _ => None,
    }
}
pub fn needs(d: &Details, pc: &Pc) -> AnyView {
    if d.min.is_empty() && d.rec.is_empty() {
        return view! { <p class="tde">"The store lists no requirements for this game."</p> }.into_any();
    }
    view! {
        {fit(d, pc).map(|(k, t)| view! { <p class=format!("fits f{k}")><i></i>{t}</p> })}
        <div class="need">
            <div class="nh"><span></span><b>"Minimum"</b><b>"Recommended"</b><b class="me">"This PC"</b></div>
            {parts(d, pc).into_iter().enumerate().map(|(i, (n, a, b, mine, ok))| {
                view! { <div class="up" style=format!("--n:{i}")><b>{n}</b><span>{a}</span><span>{b}</span><span class="me">{if mine.is_empty() { "–".into() } else { mine }}{ok.map(|ok| view! { <em class:bad=!ok>{if ok { "Enough" } else { "Below" }}</em> })}</span></div> }
            }).collect_view()}
        </div>
        <p class="tde nst">"Processors and graphics cards are compared by their names, so take it as a good guess."</p>
    }.into_any()
}

fn topic(t: usize, g: Memo<Game>, d: Option<Details>, x: Option<Page>) -> AnyView {
    let c = ctx();
    let gg = g.get_untracked();
    let i = gg.info.clone().unwrap_or_default();
    let waiting = d.is_none() && gg.steam_id > 0;
    let d = d.unwrap_or_default();
    if waiting && matches!(t, 1 | 2 | 5) {
        return view! { {(t == 1).then(|| view! { <Mypics id=gg.id.clone() title="Yours" hint=true /> })}<div class="skel"><i></i><i></i><i></i></div> }.into_any();
    }
    let fact = |n: usize, k: &str, v: String| view! { <div class="fc up" style=format!("--n:{n}")><small>{k.to_string()}</small><b>{if v.is_empty() { "Unknown".into() } else { v }}</b></div> };
    match t {
        0 => view! {
            <p class="lead">{if i.desc.is_empty() { "No description for this one yet.".into() } else { i.desc.clone() }}</p>{i.wiki.then(|| view! { <small class="wk0">"From Wikipedia"</small> })}
            <Alive g=g />
            <div class="fcs">
                {fact(0, "Made by", i.dev.clone())}{fact(1, "Published by", i.publ.clone())}{fact(2, "Released", if i.release > 0 { full_date(i.release) } else { String::new() })}
                {fact(3, "Genres", if d.genres.is_empty() { gg.genre().into() } else { d.genres.join(", ") })}{fact(4, "Achievements", if d.achievements > 0 { d.achievements.to_string() } else { "None listed".into() })}
                {fact(5, "Steam Deck", ["Not tested", "Unsupported", "Playable", "Verified"][i.deck.min(3) as usize].into())}
            </div>
            {x.as_ref().map(beat)}
            <Series g=g ext=RwSignal::new(x.clone()) />
            {x.as_ref().map(lore)}
            <Alike g=g />
            {(!d.features.is_empty()).then(|| view! { <h5>"Features"</h5><div class="tags">{d.features.iter().take(14).map(|f| view! { <span>{f.clone()}</span> }).collect_view()}</div> })}
        }.into_any(),
        1 if d.shots.is_empty() => view! { <Mypics id=gg.id.clone() title="Yours" hint=true /><h5>"From the store"</h5><p class="tde">"No pictures in the store."</p> }.into_any(),
        1 => view! { <Mypics id=gg.id.clone() title="Yours" hint=true /><h5>"From the store"</h5><div class="shots">{d.shots.iter().enumerate().map(|(n, s)| view! { <img class="up" style=format!("--n:{n}") src=s.clone() alt="Screenshot" loading="lazy" /> }).collect_view()}</div> }.into_any(),
        2 => needs(&d, &c.snap.with_untracked(|s| s.pc.clone())),
        3 => {
            let id = gg.steam_id;
            view! {
                <div class="price up"><b>{if i.price.is_empty() { "No price".into() } else { i.price.clone() }}</b>{(i.off > 0).then(|| view! { <s>{i.price_full.clone()}</s><em>{format!("{}% off", i.off)}</em> })}</div>
                <p class="tde">"US price in the Steam store."</p>
                {(id > 0).then(|| view! { <button class="btn" on:click=move |_| api::send("open_store", api::SteamId { steam_id: id })>"Open the store page"</button> })}
                {x.as_ref().map(shops)}
            }.into_any()
        }
        4 => {
            let bar = |n: usize, k: &str, v: f64, s: String| view! { <div class="sb up" style=format!("--n:{n}")><span>{k.to_string()}</span><div><i style=format!("--v:{:.2}", v / 100.0)></i></div><b>{s}</b></div> };
            view! {
                {bar(0, "Players", i.review_pct as f64, if i.reviews > 0 { format!("{}%", i.review_pct) } else { "–".into() })}
                {bar(1, "Critics", d.metacritic.max(gg.critic) as f64, if d.metacritic.max(gg.critic) > 0 { d.metacritic.max(gg.critic).to_string() } else { "–".into() })}
                {bar(2, "You", gg.score.unwrap_or(0.0) as f64 * 10.0, gg.score.map(|s| s.to_string()).unwrap_or("–".into()))}
                <p class="tde">{if i.reviews > 0 { format!("{} from {} player reviews on Steam.", i.review_label, commas(i.reviews)) } else { "No player reviews yet.".into() }}</p>
            }.into_any()
        }
        5 if d.news.is_empty() => view! { <p class="tde">"No recent news."</p> }.into_any(),
        5 => paper(&d.news, gg.last).into_any(),
        6 => {
            let l = sessions(&gg.id);
            let most = l.iter().map(|s| s.secs).max().unwrap_or(1) as f64;
            view! {
                <div class="fcs">{fact(0, "All together", hours(gg.minutes()))}{fact(1, "Counted by Phoenix", hours(gg.own_secs / 60))}{fact(2, "Last played", ago(gg.last))}{(gg.installed && gg.disk > 0).then(|| fact(3, "On your disk", size(gg.disk)))}</div>
                <Perf g=g />
                <h5>"Sessions"</h5>
                {if l.is_empty() { view! { <p class="tde">"Sessions show up here once Phoenix has seen you play."</p> }.into_any() } else {
                    l.iter().take(14).enumerate().map(|(n, s)| view! { <div class="sb up" style=format!("--n:{n}")><span>{date(s.start)}</span><div><i style=format!("--v:{:.2}", s.secs as f64 / most)></i></div><b>{hours(s.secs / 60)}</b></div> }).collect_view().into_any()
                }}
            }.into_any()
        }
        7 => view! { <Trophies g=g title="Achievements" /> }.into_any(),
        _ => {
            let id = gg.id.clone();
            view! {
                <h5>"Notes"</h5><Note g=g /><Mine g=g />
                <h5>"This game"</h5>
                <div class="acts2">
                    {(!matches!(gg.src.as_str(), "Steam" | "Tracker")).then(|| view! { <button class="btn" on:click=move |_| c.panel.set(Panel::Add(Some(g.with_untracked(|g| g.id.clone()))))>"Match it to another game"</button> })}
                    <button class="btn" on:click=move |_| { put(id.clone(), Patch { hidden: Some(true), ..Default::default() }); c.panel.set(Panel::None); c.say("Hidden. You can bring it back in Settings.") }>"Hide this game"</button>
                </div>
            }.into_any()
        }
    }
}

/// The game becomes the root of its own small tree of topics.
#[component]
pub fn Study() -> impl IntoView {
    let c = ctx();
    let g = game();
    let at = RwSignal::new(0usize);
    let det = details(g.with_untracked(|g| g.steam_id));
    let ext = g.with_untracked(extra);

    let n = TOPICS.len();
    let spot = move |i: usize| {
        let a = -FRAC_PI_2 + i as f64 * TAU / n as f64;
        (a.cos() * 150.0, a.sin() * 150.0)
    };
    let gg = g.get_untracked();
    let col = color(gg.genre());
    let root = format!(r##"<path d="{}" fill="{}" stroke="{col}" stroke-width="4"/>{}"##, shape(c.form(&gg), 52.0), if gg.installed { mix(col, "#10143a", 0.35) } else { "#141938".into() }, glyph(gg.genre(), 2.1, "#fff", 1.6));
    let step = move |d: usize| at.update(|a| *a = (*a + d) % n);
    let close = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| {
        if let Some(b) = close.get() {
            let _ = b.focus();
        }
    });
    view! {
        <div class="cdl" style=format!("--c:{col}")>
            <svg viewBox="-215 -205 430 420" role="group" aria-label="Topics">
                {(0..n).map(|i| { let (x, y) = spot(i); view! { <path class="cl" class:on=move || at.get() == i style=format!("--n:{i}") pathLength="1" d=format!("M0 0L{x:.1} {y:.1}")></path> } }).collect_view()}
                <g class="root" inner_html=root></g>
                {TOPICS.iter().enumerate().map(|(i, (name, ico))| {
                    let (x, y) = spot(i);
                    view! {
                        <g class="cn2" class:on=move || at.get() == i tabindex="0" role="button" aria-label=*name transform=format!("translate({x:.1} {y:.1})") on:click=move |_| at.set(i)
                            on:keydown=move |e| if e.key() == "Enter" || e.key() == " " { e.prevent_default(); at.set(i) }>
                            <g class="ci2" style=format!("--n:{i}")><g class="ni" inner_html=format!(r#"<path d="M0 -29L29 0L0 29L-29 0Z"/>{}"#, glyph(ico, 0.9, "currentColor", 2.0))></g><text y="46" text-anchor="middle">{*name}</text></g>
                        </g>
                    }
                }).collect_view()}
            </svg>
        </div>
        <div class="cdr" style=format!("--c:{col}")>
            <header>
                <div><h4>{gg.title.clone()}</h4><span>{move || TOPICS[at.get()].0}</span></div>
                <button class="btn" on:click=move |_| c.open(Panel::Edit)><span class="ico" inner_html=svg("note")></span>"Edit"</button>
                <button class="btn" node_ref=close on:click=move |_| c.panel.set(Panel::None)><span class="ico" inner_html=svg("back")></span>"Back to the tree"</button>
            </header>
            <div class="cdc">{move || { let t = at.get(); let (d, x) = (det.get(), ext.get()); view! { <div class="cdi">{topic(t, g, d, x)}</div> } }}</div>
            <footer>
                <Act g=g />
                <button class="btn" on:click=move |_| step(n - 1)><span class="ico" inner_html=svg("chevL")></span>"Previous"</button>
                <button class="btn" on:click=move |_| step(1)>"Next"<span class="ico" inner_html=svg("chevR")></span></button>
            </footer>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_speak_in_words() {
        assert_eq!(crowd(94, 10), ("9 in 10 players recommend it".into(), 9));
        assert_eq!(crowd(95, 10), ("Nearly every player recommends it".into(), 10));
        assert_eq!((crowd(4, 9).1, crowd(5, 9).1, crowd(100, 0).1), (0, 1, 0));
    }
}

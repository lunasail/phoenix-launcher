//! Changing a game: your own side of it, and everything the tracker website can edit.
use crate::card::game;
use crate::join::Loose;
use crate::parts::*;
use crate::util::*;
use crate::{api, ctx, Panel};
use leptos::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value};
use shared::*;

pub const CATS: [(&str, &str); 17] = [("action", "Action"), ("adventure", "Adventure"), ("rpg", "RPG"), ("shooter", "Shooter"), ("strategy", "Strategy"), ("simulation", "Simulation"), ("sports", "Sports"), ("racing", "Racing"), ("puzzle", "Puzzle"), ("horror", "Horror"), ("platformer", "Platformer"), ("fighting", "Fighting"), ("survival", "Survival"), ("roguelike", "Roguelike"), ("open-world", "Open world"), ("multiplayer", "Multiplayer"), ("family", "Family")];
const SIZES: [(&str, &str); 3] = [("indie", "Indie"), ("aa", "AA"), ("aaa", "AAA")];
const SURE: [(&str, &str); 5] = [("day", "Exact day"), ("month", "Month"), ("quarter", "Quarter"), ("year", "Year"), ("tba", "No date")];
const PLATS: [(&str, &str); 5] = [("pc", "PC"), ("ps5", "PlayStation 5"), ("xbox", "Xbox Series X|S"), ("switch2", "Nintendo Switch 2"), ("switch", "Nintendo Switch")];
const PARTS: [(&str, &str); 5] = [("Yours", "note"), ("The game", "book"), ("Launch and platforms", "cal"), ("Length and scores", "star"), ("Art and links", "image")];
/// Which part of the page holds a field, to mark parts with changes.
fn part_of(k: &str) -> usize {
    match k {
        "title" | "developer" | "publisher" | "series" | "size" | "categories" | "summary" | "description" | "prequels" | "sequels" | "connected" => 1,
        "releaseDate" | "releasePrecision" | "platforms" | "performance" | "epicExclusive" | "onSteam" | "onEpic" | "inFortnite" | "fortniteNote" | "hidden" => 2,
        "hltb" | "opencritic" => 3,
        _ => 4,
    }
}

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Side {
    status: String,
    active: bool,
    score: Option<f32>,
    gold: bool,
    hours: Option<f64>,
    times_played: u32,
    started_at: Option<String>,
    finished_at: Option<String>,
    notes: Option<String>,
}
fn opt(s: String) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}
fn side(g: &Game) -> Side {
    let h = (g.minutes() as f64 / 6.0).round() / 10.0;
    Side { status: g.status.clone(), active: g.active, score: g.score, gold: g.gold, hours: (h > 0.0).then_some(h), times_played: g.times, started_at: opt(g.started.clone()), finished_at: opt(g.finished.clone()), notes: (!g.note.is_empty()).then(|| g.note.clone()) }
}
/// The fields of `b` that are not the same in `a`.
fn diff<T: Serialize>(a: &T, b: &T) -> Map<String, Value> {
    let (Ok(Value::Object(a)), Ok(Value::Object(b))) = (serde_json::to_value(a), serde_json::to_value(b)) else { return Map::new() };
    b.into_iter().filter(|(k, v)| k != "prices" && a.get(k) != Some(v)).collect()
}

fn csv(s: &str, by: char) -> Vec<String> {
    s.split(by).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}
fn num(s: &str) -> Option<f64> {
    s.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0)
}
fn s(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

type Rd = fn(&Page) -> String;
type Wr = fn(&mut Page, String);

/// One line, or several, of one field. `late` waits until you leave the field, for lists and numbers.
#[component]
fn Text(p: RwSignal<Page>, label: &'static str, get: Rd, set: Wr, #[prop(default = "")] hint: &'static str, #[prop(default = "text")] kind: &'static str, #[prop(default = 0)] rows: u32, #[prop(optional)] late: bool, #[prop(default = "")] cls: &'static str) -> impl IntoView {
    let v = Memo::new(move |_| p.with(get));
    let put = move |t: String| p.update(|p| set(p, t));
    view! {
        <label class=format!("ef {cls}")><span>{label}</span>
            {if rows > 0 {
                view! { <textarea rows=rows placeholder=hint spellcheck="false" prop:value=move || v.get() on:input=move |e| if !late { put(event_target_value(&e)) } on:change=move |e| put(event_target_value(&e))></textarea> }.into_any()
            } else {
                view! { <input type=kind placeholder=hint spellcheck="false" prop:value=move || v.get() on:input=move |e| if !late { put(event_target_value(&e)) } on:change=move |e| put(event_target_value(&e)) /> }.into_any()
            }}
        </label>
    }
}

#[component]
fn Tick(label: &'static str, #[prop(into)] on: Signal<bool>, set: Callback<bool>) -> impl IntoView {
    view! { <button class="tk" role="switch" aria-checked=move || on.get().to_string() on:click=move |_| set.run(!on.get_untracked())><i class="sw" aria-hidden="true" aria-checked=move || on.get().to_string()><i></i></i>{label}</button> }
}

#[component]
pub fn Edit() -> impl IntoView {
    let c = ctx();
    let g = game();
    let id = StoredValue::new(g.with_untracked(|g| g.id.clone()));
    let at = RwSignal::new(0usize);
    let was = RwSignal::new(g.with_untracked(side));
    let me = RwSignal::new(was.get_untracked());
    let old = RwSignal::new(Page::default());
    let p = RwSignal::new(Page::default());
    // 0 loading, 1 there, 2 failed
    let state = RwSignal::new((0u8, String::new()));
    // whether the finished date is only a year
    let yearly = RwSignal::new(was.with_untracked(|m| m.finished_at.as_ref().is_some_and(|d| d.len() == 4)));
    let busy = RwSignal::new(false);
    let sure = RwSignal::new(false);
    let site = Memo::new(move |_| g.with(|g| g.site));
    let linked = Memo::new(move |_| c.snap.with(|s| s.link.on));
    let tracked = move || site.get() > 0 && linked.get();

    let load = move || {
        state.set((0, String::new()));
        leptos::task::spawn_local(async move {
            let r = api::call::<Page>("page", api::Id { id: id.get_value() }).await;
            let _ = match r {
                Ok(x) => {
                    let _ = old.try_set(x.clone());
                    let _ = p.try_set(x);
                    state.try_set((1, String::new()))
                }
                Err(e) => state.try_set((2, e)),
            };
        });
    };
    Effect::new(move |_| if tracked() { load() });

    let mine = Memo::new(move |_| was.with(|a| me.with(|b| diff(a, b))));
    let theirs = Memo::new(move |_| old.with(|a| p.with(|b| diff(a, b))));
    let count = Memo::new(move |_| mine.with(|m| m.len()) + theirs.with(|m| m.len()));
    Effect::new(move |_| c.dirty.set(count.get() > 0));
    on_cleanup(move || {
        c.dirty.set(false);
        c.ask.set(false)
    });
    let nameless = move || state.with(|s| s.0 == 1) && p.with(|p| p.title.trim().is_empty());

    let save = move |_| {
        crate::leave_field();

        #[derive(Serialize)]
        struct A {
            id: String,
            mine: Map<String, Value>,
            game: Map<String, Value>,
        }
        let a = A { id: id.get_value(), mine: mine.get_untracked(), game: theirs.get_untracked() };
        if busy.get_untracked() || a.mine.is_empty() && a.game.is_empty() || nameless() {
            return;
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<()>("edit", a).await;
            let _ = busy.try_set(false);
            match r {
                Ok(()) => {
                    c.dirty.set(false);
                    c.pages.update_value(|p| drop(p.remove(&id.get_value())));
                    c.say(if site.get_untracked() > 0 { "Saved here and on your tracker." } else { "Saved." });
                    c.panel.set(Panel::None);
                }
                Err(e) => c.fail(&e),
            }
        });
    };
    let undo = move |_| {
        me.set(was.get_untracked());
        yearly.set(was.with_untracked(|m| m.finished_at.as_ref().is_some_and(|d| d.len() == 4)));
        p.set(old.get_untracked());
    };
    let take_out = move |_| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<()>("remove", api::Id { id: id.get_value() }).await;
            let _ = busy.try_set(false);
            match r {
                Ok(()) => {
                    c.dirty.set(false);
                    c.say("Removed from your tracker.");
                    c.panel.set(Panel::None);
                }
                Err(e) => c.fail(&e),
            }
        });
    };

    let date = move |label: &'static str, get: fn(&Side) -> &Option<String>, set: fn(&mut Side) -> &mut Option<String>| {
        let v = Memo::new(move |_| me.with(|m| s(get(m))));
        view! { <label class="ef"><span>{label}</span><input type="date" prop:value=move || v.get() on:change=move |e| me.update(|m| *set(m) = opt(event_target_value(&e))) /></label> }
    };
    let finished = move || {
        let v = Memo::new(move |_| me.with(|m| s(&m.finished_at)));
        let put = move |d: Option<String>| me.update(|m| m.finished_at = d);
        let how = move |i: usize| {
            yearly.set(i == 1);
            let d = v.get_untracked();
            if i == 1 {
                put(d.get(..4).map(String::from))
            } else if let Some(day) = was.with_untracked(|w| w.finished_at.clone()).filter(|w| w.len() > 4 && !d.is_empty() && w.starts_with(&d)) {
                // back to the day it was; any other year stays until a day is picked
                put(Some(day))
            }
        };
        let year = js_sys::Date::new_0().get_full_year();
        view! { <div class="ef"><span>"Finished"</span>
            {move || if yearly.get() {
                view! { <select class="yr" aria-label="Year you finished it" on:change=move |e| put(opt(event_target_value(&e)))>
                    <option value="" selected=move || v.with(|v| v.is_empty())>"No date"</option>
                    {(1980..=year).rev().map(|y| { let y = y.to_string(); let (z, n) = (y.clone(), y.clone()); view! { <option value=n selected=move || v.with(|v| *v == z)>{y}</option> } }).collect_view()}
                </select> }.into_any()
            } else {
                view! { <input type="date" aria-label="Day you finished it" prop:value=move || v.with(|v| if v.len() > 4 { v.clone() } else { String::new() }) on:change=move |e| put(opt(event_target_value(&e))) /> }.into_any()
            }}
            <Seg label="How exact is it" items=vec!["Exact day".into(), "Only the year".into()] at=Signal::derive(move || yearly.get() as usize) pick=Callback::new(how) />
        </div> }
    };
    let yours = move || {
        let hours = Memo::new(move |_| me.with(|m| m.hours.map(|h| h.to_string()).unwrap_or_default()));
        let times = Memo::new(move |_| me.with(|m| m.times_played.to_string()));
        let note = Memo::new(move |_| me.with(|m| s(&m.notes)));
        let ten = Memo::new(move |_| me.with(|m| m.score == Some(10.0)));
        let live = Memo::new(move |_| me.with(|m| matches!(m.status.as_str(), "Live" | "Endless")));
        view! {
            <div class="ef"><span>"Progress"</span><div class="chips" role="group" aria-label="Progress">
                {move || crate::card::STATES.into_iter().skip(tracked() as usize).map(|(t, v)| view! {
                    <button class="chip" aria-pressed=move || me.with(|m| m.status == v).to_string() on:click=move |_| me.update(|m| { m.status = v.into(); m.active &= matches!(v, "Live" | "Endless") })>{t}</button>
                }).collect_view()}
            </div></div>
            {move || (live.get() && tracked()).then(|| view! { <Tick label="Playing it these days" on=Signal::derive(move || me.with(|m| m.active)) set=Callback::new(move |v| me.update(|m| m.active = v)) /> })}
            <div class="ef"><span>"Your score"</span><Score at=Signal::derive(move || me.with(|m| m.score)) set=Callback::new(move |v: f32| me.update(|m| { m.score = (v > 0.0).then_some(v); m.gold &= m.score == Some(10.0) })) /></div>
            {move || (ten.get() && tracked()).then(|| view! { <button class="gold" aria-pressed=move || me.with(|m| m.gold).to_string() on:click=move |_| me.update(|m| m.gold = !m.gold)><span class="ico" inner_html=svg("star")></span><span><b>"Gold"</b><small>"One of your all-time best"</small></span></button> })}
            <div class="e2">
                <label class="ef"><span>"Hours played"</span><input inputmode="decimal" prop:value=move || hours.get() on:change=move |e| { let t = event_target_value(&e); me.update(|m| m.hours = num(&t).map(|h| (h.min(99999.0) * 10.0).round() / 10.0)); hours.with_untracked(|h| wasm_bindgen::JsCast::unchecked_into::<web_sys::HtmlInputElement>(e.target().unwrap()).set_value(h)) } /><small>"What you play from now on is added to this."</small></label>
                {move || tracked().then(|| view! { <label class="ef"><span>"Times played through"</span><input type="number" min="0" max="999" prop:value=move || times.get() on:change=move |e| me.update(|m| m.times_played = num(&event_target_value(&e)).unwrap_or(0.0).min(999.0) as u32) /></label> })}
                {move || tracked().then(|| (date("Started", |m| &m.started_at, |m| &mut m.started_at), finished()))}
            </div>
            <label class="ef"><span>"Notes"</span><textarea rows="5" prop:value=move || note.get() on:input=move |e| { let t = event_target_value(&e); me.update(|m| m.notes = (!t.is_empty()).then_some(t)) }></textarea></label>
            {move || tracked().then(|| view! {
                <div class="rmv">
                    {move || if sure.get() {
                        view! { <p>"Its score, notes, hours and dates are deleted from your tracker. This can't be undone."</p><button class="btn red" disabled=move || busy.get() on:click=take_out>"Remove it"</button><button class="btn" on:click=move |_| sure.set(false)>"Keep it"</button> }.into_any()
                    } else {
                        view! { <button class="lk" on:click=move |_| sure.set(true)>"Remove from your tracker"</button> }.into_any()
                    }}
                </div>
            })}
            {move || (!tracked()).then(|| view! { <Loose g=g /> })}
        }
    };

    let about = move || view! {
        <Text p=p label="Name" get={|p| p.title.clone()} set={|p, v| p.title = v} />
        <div class="e2">
            <Text p=p label="Made by" get={|p| s(&p.developer)} set={|p, v| p.developer = opt(v)} late=true />
            <Text p=p label="Published by" get={|p| s(&p.publisher)} set={|p, v| p.publisher = opt(v)} late=true />
            <Text p=p label="Series" get={|p| s(&p.series)} set={|p, v| p.series = opt(v)} late=true />
            <div class="ef"><span>"Size"</span><Seg label="Size" items=SIZES.map(|x| x.1.to_string()).to_vec() at=Signal::derive(move || SIZES.iter().position(|x| p.with(|p| p.size.as_deref() == Some(x.0))).unwrap_or(9)) pick=Callback::new(move |i: usize| p.update(|p| p.size = Some(SIZES[i].0.into()))) /></div>
        </div>
        <div class="ef"><span>"Categories. The first one you pick is the main one."</span><div class="chips">
            {CATS.map(|(k, t)| view! { <button class="chip" class:main=move || p.with(|p| p.categories.first().is_some_and(|x| x == k)) aria-pressed=move || p.with(|p| p.categories.iter().any(|x| x == k)).to_string()
                on:click=move |_| p.update(|p| match p.categories.iter().position(|x| x == k) { Some(i) => drop(p.categories.remove(i)), None => p.categories.push(k.into()) })>{t}</button> }).collect_view()}
        </div></div>
        <Text p=p label="In short" rows=2 get={|p| s(&p.summary)} set={|p, v| p.summary = opt(v)} late=true />
        <Text p=p label="Description" rows=5 get={|p| s(&p.description)} set={|p, v| p.description = opt(v)} late=true />
        <div class="e3">
            <Text p=p label="Comes after" hint="Game, another game" get={|p| p.prequels.join(", ")} set={|p, v| p.prequels = csv(&v, ',')} late=true />
            <Text p=p label="Followed by" get={|p| p.sequels.join(", ")} set={|p, v| p.sequels = csv(&v, ',')} late=true />
            <Text p=p label="Same world" get={|p| p.connected.join(", ")} set={|p, v| p.connected = csv(&v, ',')} late=true />
        </div>
    };

    macro_rules! tick {
        ($l:expr, $f:ident) => {
            view! { <Tick label=$l on=Signal::derive(move || p.with(|p| p.$f)) set=Callback::new(move |v| p.update(|p| p.$f = v)) /> }
        };
    }
    let plat = move |k: &'static str, name: &'static str| {
        let on = Memo::new(move |_| p.with(|p| p.platforms.iter().any(|x| x.platform == k)));
        let read = move |f: fn(&Plat) -> String| Memo::new(move |_| p.with(|p| p.platforms.iter().find(|x| x.platform == k).map(f).unwrap_or_default()));
        let (day, feat, perf) = (read(|x| s(&x.release_date)), read(|x| x.features.join(", ")), read(|x| x.performance.clone()));
        let put = move |f: &dyn Fn(&mut Plat)| p.update(|p| if let Some(x) = p.platforms.iter_mut().find(|x| x.platform == k) { f(x) });
        let flip = move |_| {
            p.update(|p| match p.platforms.iter().position(|x| x.platform == k) {
                Some(i) => drop(p.platforms.remove(i)),
                // taking one away and putting it back is no change
                None => {
                    let back = old.with_untracked(|o| o.platforms.iter().find(|x| x.platform == k).cloned()).unwrap_or(Plat { platform: k.into(), precision: Some("day".into()), ..Default::default() });
                    p.platforms.push(back);
                    p.platforms.sort_by_key(|x| PLATS.iter().position(|y| y.0 == x.platform));
                }
            })
        };
        view! {
            <div class="ep" class:on=move || on.get()>
                <button class="opt" aria-pressed=move || on.get().to_string() on:click=flip><i inner_html=svg("check")></i>{name}</button>
                {move || on.get().then(|| view! {
                    <input type="date" aria-label=format!("{name} launch day") prop:value=move || day.get() on:change=move |e| { let v = opt(event_target_value(&e)); put(&|x| { x.release_date = v.clone(); x.precision = Some("day".into()) }) } />
                    <input placeholder="Features, with commas" aria-label=format!("{name} features") prop:value=move || feat.get() on:change=move |e| { let v = csv(&event_target_value(&e), ','); put(&|x| x.features = v.clone()) } />
                    <input placeholder="How it runs, such as 4K 60" aria-label=format!("{name} performance") prop:value=move || perf.get() on:change=move |e| { let v = event_target_value(&e); put(&|x| x.performance = v.trim().into()) } />
                })}
            </div>
        }
    };
    fn perf(p: &mut Page, k: &str, v: String) {
        match opt(v) {
            Some(v) => drop(p.performance.insert(k.into(), v)),
            None => drop(p.performance.remove(k)),
        }
    }
    let launch = move || view! {
        <div class="e2">
            <Text p=p label="First launch" kind="date" get={|p| s(&p.release_date)} set={|p, v| { p.release_date = opt(v); if p.release_date.is_some() && p.release_precision.as_deref() == Some("tba") { p.release_precision = Some("day".into()) } }} late=true />
            <div class="ef"><span>"How sure is it"</span><Seg label="How sure is it" items=SURE.map(|x| x.1.to_string()).to_vec() at=Signal::derive(move || SURE.iter().position(|x| p.with(|p| p.release_precision.as_deref().unwrap_or("day") == x.0)).unwrap_or(0)) pick=Callback::new(move |i: usize| p.update(|p| p.release_precision = Some(SURE[i].0.into()))) /></div>
        </div>
        <div class="ef"><span>"Platforms. A later date, or none, marks a later launch."</span><div class="eps">{PLATS.map(|(k, n)| plat(k, n)).collect_view()}</div></div>
        <div class="e2">
            <Text p=p label="On PS5 Pro" get={|p| p.performance.get("ps5pro").cloned().unwrap_or_default()} set={|p, v| perf(p, "ps5pro", v)} late=true />
            <Text p=p label="On Steam Deck" get={|p| p.performance.get("steamdeck").cloned().unwrap_or_default()} set={|p, v| perf(p, "steamdeck", v)} late=true />
        </div>
        <div class="tks">{tick!("On Steam", on_steam)}{tick!("On Epic", on_epic)}{tick!("Only on Epic", epic_exclusive)}{tick!("In Fortnite", in_fortnite)}{tick!("Hidden on the website", hidden)}</div>
        {move || p.with(|p| p.in_fortnite).then(|| view! { <Text p=p label="What's in Fortnite" get={|p| s(&p.fortnite_note)} set={|p, v| p.fortnite_note = opt(v)} late=true /> })}
    };

    fn beat(p: &mut Page, f: impl Fn(&mut Beat)) {
        let mut b = p.hltb.clone().unwrap_or_default();
        f(&mut b);
        p.hltb = (b != Beat::default()).then_some(b)
    }
    fn crit(p: &mut Page, f: impl Fn(&mut Critic)) {
        let mut b = p.opencritic.clone().unwrap_or_default();
        f(&mut b);
        p.opencritic = (b != Critic::default()).then_some(b)
    }
    fn show(v: Option<f64>) -> String {
        v.map(|v| v.to_string()).unwrap_or_default()
    }
    let length = move || view! {
        <div class="e3">
            <Text p=p label="Main story, hours" get={|p| show(p.hltb.as_ref().and_then(|b| b.main))} set={|p, v| beat(p, |b| b.main = num(&v))} late=true />
            <Text p=p label="Story and extras, hours" get={|p| show(p.hltb.as_ref().and_then(|b| b.main_extra))} set={|p, v| beat(p, |b| b.main_extra = num(&v))} late=true />
            <Text p=p label="Everything, hours" get={|p| show(p.hltb.as_ref().and_then(|b| b.completionist))} set={|p, v| beat(p, |b| b.completionist = num(&v))} late=true />
        </div>
        <Text p=p label="HowLongToBeat page" hint="https://" get={|p| p.hltb.as_ref().map(|b| s(&b.url)).unwrap_or_default()} set={|p, v| beat(p, |b| b.url = opt(v.clone()))} late=true />
        <div class="e2">
            <Text p=p label="OpenCritic score, out of 100" get={|p| show(p.opencritic.as_ref().and_then(|b| b.score))} set={|p, v| crit(p, |b| b.score = num(&v).map(|n| n.min(100.0)))} late=true />
            <Text p=p label="OpenCritic page" hint="https://" get={|p| p.opencritic.as_ref().map(|b| s(&b.url)).unwrap_or_default()} set={|p, v| crit(p, |b| b.url = opt(v.clone()))} late=true />
        </div>
        <p class="tde">"Hours you type here stay. Leave all three empty and the website looks them up again."</p>
    };
    let art = move || view! {
        <Text p=p label="Cover, tall picture" hint="https://" get={|p| s(&p.cover_url)} set={|p, v| p.cover_url = opt(v)} late=true />
        <Text p=p label="Wide picture" hint="https://" get={|p| s(&p.hero_url)} set={|p, v| p.hero_url = opt(v)} late=true />
        <Text p=p label="Screenshots, one address on each line" rows=4 get={|p| p.screenshots.join("\n")} set={|p, v| p.screenshots = csv(&v, '\n')} late=true />
        <Text p=p label="Store pages, one on each line, such as gog=https://…" rows=4 get={|p| p.store_links.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n")} set={|p, v| p.store_links = v.lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).filter(|x| !x.0.is_empty() && !x.1.is_empty()).collect()} late=true />
        <div class="e3">
            <Text p=p label="Steam number" get={|p| p.steam_appid.map(|n| n.to_string()).unwrap_or_default()} set={|p, v| p.steam_appid = v.trim().parse().ok().filter(|n| *n > 0)} late=true />
            <Text p=p label="Nintendo number" get={|p| s(&p.nintendo_nsuid)} set={|p, v| p.nintendo_nsuid = opt(v)} late=true />
            <Text p=p label="Xbox number" get={|p| s(&p.xbox_product_id)} set={|p, v| p.xbox_product_id = opt(v)} late=true />
        </div>
    };

    let body = move || {
        let i = at.get();
        if i == 0 {
            return view! { <div class="cdi">{yours()}</div> }.into_any();
        }
        if !tracked() {
            return view! { <div class="cdi"><p class="lead">"Names, art, dates and the rest are kept in your tracker."</p><Loose g=g />{(!linked.get()).then(|| view! { <button class="btn" on:click=move |_| c.open(Panel::Settings)>"Link your tracker in Settings"</button> })}</div> }.into_any();
        }
        match state.get() {
            (0, _) => view! { <div class="skel"><i></i><i></i><i></i><i></i></div> }.into_any(),
            (1, _) => view! { <div class="cdi">{match i { 1 => about().into_any(), 2 => launch().into_any(), 3 => length().into_any(), _ => art().into_any() }}</div> }.into_any(),
            (_, e) => view! { <div class="cdi"><p class="warn" role="alert">{e}</p><button class="btn" on:click=move |_| load()>"Try again"</button></div> }.into_any(),
        }
    };
    let name = move || if state.with(|s| s.0) == 1 { p.with(|p| p.title.clone()) } else { g.with(|g| g.title.clone()) };
    let pic = Memo::new(move |_| if state.with(|s| s.0) == 1 { p.with(|p| p.cover_url.clone()).unwrap_or_default() } else { g.with(|g| g.info.as_ref().map(|i| i.cover.clone())).unwrap_or_default() });
    let lost = RwSignal::new(false);
    Effect::new(move |_| {
        pic.track();
        lost.set(false)
    });
    let marks = Memo::new(move |_| (0..5).map(|i| if i == 0 { mine.with(|m| !m.is_empty()) } else { theirs.with(|m| m.keys().any(|k| part_of(k) == i)) }).collect::<Vec<_>>());
    view! {
        <aside class="el" style=move || format!("--c:{}", g.with(|g| color(g.genre())))>
            <div class="ec">
                {move || { let u = pic.get(); (!u.is_empty() && !lost.get()).then(|| view! { <img src=u alt="" draggable="false" on:error=move |_| lost.set(true) /> }) }}
                {move || (lost.get() || pic.with(|p| p.is_empty())).then(|| view! { <span class="ico" inner_html=svg(g.with(|g| g.genre().to_string()).as_str())></span> })}
            </div>
            <h4>{name}</h4>
            <nav aria-label="Parts of this page">
                {PARTS.iter().enumerate().map(|(i, (t, ico))| view! {
                    <button aria-current=move || (at.get() == i).to_string() on:click=move |_| at.set(i)><span class="ico" inner_html=svg(ico)></span>{*t}<i class:on=move || marks.with(|m| m[i]) title="Changed"></i></button>
                }).collect_view()}
            </nav>
        </aside>
        <div class="er" style=move || format!("--c:{}", g.with(|g| color(g.genre())))>
            <header><h3>{move || PARTS[at.get()].0}</h3><button class="ib" aria-label="Close" title="Close" on:click=move |_| c.open(Panel::None) inner_html=svg("x")></button></header>
            <div class="eb">{body}</div>
            <footer>
                {move || if c.ask.get() {
                    view! { <b role="alert">"Leave without saving?"</b><button class="btn" on:click=move |_| { c.dirty.set(false); c.panel.set(c.next.get_untracked()) }>"Leave"</button><button class="btn" on:click=move |_| c.ask.set(false)>"Keep editing"</button> }.into_any()
                } else {
                    view! {
                        <span>{move || match count.get() { 0 => "No changes yet".to_string(), 1 => "1 change".into(), n => format!("{n} changes") }}</span>
                        <button class="btn" disabled=move || count.get() == 0 || busy.get() on:click=undo>"Undo all"</button>
                    }.into_any()
                }}
                <button class="act fit" class:busy=move || busy.get() aria-disabled=move || (count.get() == 0).to_string() disabled=move || busy.get() || nameless() on:click=save><span class="ico" inner_html=svg("check")></span>{move || if busy.get() { "Saving…" } else { "Save" }}</button>
            </footer>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_sent() {
        let a = Page { title: "A".into(), developer: Some("x".into()), prices: vec![], ..Default::default() };
        let mut b = Page { developer: None, prices: vec![Price::default()], ..a.clone() };
        b.categories.push("rpg".into());
        assert_eq!(Value::Object(diff(&a, &b)), serde_json::json!({"developer": null, "categories": ["rpg"]}));
        assert!(diff(&a, &a.clone()).is_empty());
        let m = Side { score: Some(8.5), ..Default::default() };
        assert_eq!(Value::Object(diff(&m, &Side { score: None, hours: Some(2.5), ..m.clone() })), serde_json::json!({"score": null, "hours": 2.5}));
    }

    #[test]
    fn typed_numbers_and_lists() {
        assert_eq!((num("12,5"), num(""), num("-3"), num("x")), (Some(12.5), None, None, None));
        assert_eq!(csv(" a, ,b ", ','), ["a", "b"]);
    }
}
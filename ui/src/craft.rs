//! Minecraft: packs, finding mods, a look inside a pack, and new packs. One page over every theme, dressed like it.
use crate::parts::{Layer, Seg};
use crate::util::*;
use crate::{api, ctx, Ctx, Panel};
use leptos::prelude::*;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use shared::craft::*;
use shared::Leave;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

/// A page that opens on top of a list.
#[derive(Clone, PartialEq, Debug)]
pub enum Which {
    Mod(String),
    Ready(String),
    File(String, String),
}
const PACKS: usize = 0;
const FIND: usize = 1;
const INSIDE: usize = 2;
const NEW: usize = 3;
const PRISM: usize = 4;

/// What the page remembers while it is closed.
#[derive(Clone, Copy)]
pub struct Desk {
    data: RwSignal<Option<Craft>>,
    view: RwSignal<usize>,
    at: RwSignal<String>,
    mods: RwSignal<Vec<Mod>>,
    points: RwSignal<Vec<Point>>,
    trail: RwSignal<Vec<Which>>,
    bag: RwSignal<Vec<Hit>>,
    plan: RwSignal<Option<Result<Plan, String>>>,
    job: RwSignal<Option<Job>>,
    /// The last answer that is worth reading twice
    told: RwSignal<(String, bool)>,
    looking: RwSignal<bool>,
    looked: StoredValue<HashMap<String, i64>>,
    /// Counts up with every question, so a late answer to an old one is dropped
    turn: StoredValue<u32>,
    /// Where the list was before a page opened on top of it
    scroll: StoredValue<i32>,
    /// The versions (any of them will do) and the loader a finished pack should be for, when the player chose some
    want: RwSignal<(Vec<String>, String)>,
    /// The pictures that are shown large, and which one it is
    big: RwSignal<Option<(Vec<String>, usize)>>,
    /// What Find mods looks for
    kind: RwSignal<String>,
    /// What packs without shaders would need for them, by pack, and which were asked about
    shade: RwSignal<HashMap<String, Result<Option<Plan>, String>>>,
    asked: StoredValue<HashSet<String>>,
    /// The pack that may be uninstalled, and what that would do once Phoenix has looked
    off: RwSignal<Option<(String, Option<Leave>)>>,
}
impl Desk {
    pub fn new() -> Desk {
        Desk { data: RwSignal::new(None), view: RwSignal::new(PACKS), at: RwSignal::new(String::new()), mods: RwSignal::new(vec![]), points: RwSignal::new(vec![]), trail: RwSignal::new(vec![]), bag: RwSignal::new(vec![]), plan: RwSignal::new(None), job: RwSignal::new(None), told: RwSignal::new(Default::default()), looking: RwSignal::new(false), looked: StoredValue::new(Default::default()), turn: StoredValue::new(0), scroll: StoredValue::new(0), want: RwSignal::new(Default::default()), big: RwSignal::new(None), kind: RwSignal::new("mod".into()), shade: RwSignal::new(Default::default()), asked: StoredValue::new(Default::default()), off: RwSignal::new(None) }
    }
    fn pack(&self) -> Option<Pack> {
        let at = self.at.get();
        self.data.with(|d| d.as_ref().and_then(|d| d.packs.iter().find(|p| p.id == at).or(d.packs.first()).cloned()))
    }
    fn id(&self) -> String {
        untrack(|| self.pack()).map(|p| p.id).unwrap_or_default()
    }
    fn go(&self, v: usize) {
        self.trail.set(vec![]);
        self.told.set(Default::default());
        self.off.set(None);
        if v != FIND {
            self.kind.set("mod".into());
        }
        self.view.set(v);
    }
    fn shaders(&self) {
        self.kind.set("shader".into());
        self.go(FIND)
    }
    fn read(&self, w: Which) {
        if self.trail.with_untracked(|t| t.is_empty()) {
            self.scroll.set_value(list().map(|e| e.scroll_top()).unwrap_or(0));
        }
        self.trail.update(|t| t.push(w));
    }
    /// One page back. False when there is none.
    fn back(&self) -> bool {
        if self.trail.with_untracked(|t| t.is_empty()) {
            return false;
        }
        self.trail.update(|t| drop(t.pop()));
        if self.trail.with_untracked(|t| t.is_empty()) {
            let y = self.scroll.get_value();
            request_animation_frame(move || if let Some(e) = list() { e.set_scroll_top(y) });
        }
        true
    }
    /// The next large picture, or the one before. It goes round.
    fn turn_to(&self, by: isize) {
        self.big.update(|b| if let Some((l, i)) = b { *i = (*i as isize + by).rem_euclid(l.len().max(1) as isize) as usize })
    }
    fn toggle(&self, h: Hit) {
        self.bag.update(|b| match b.iter().position(|x| x.pid == h.pid) { Some(i) => drop(b.remove(i)), None => b.push(h) })
    }
}
fn list() -> Option<Element> {
    document().query_selector(".mcw .mc-list").ok().flatten()
}
fn desk() -> Desk {
    use_context().expect("no desk")
}
/// Asks the Windows side, and shows what went wrong.
fn ask<T: DeserializeOwned + 'static>(c: Ctx, cmd: &'static str, args: Value, then: impl FnOnce(T) + 'static) {
    leptos::task::spawn_local(async move {
        match api::call::<T>(cmd, args).await {
            Ok(t) => then(t),
            Err(e) if e == "Stopped." => c.say("Stopped. Nothing was changed."),
            Err(e) => c.fail(&e),
        }
    })
}
/// Asks for something that shows by itself when it worked.
fn just(c: Ctx, cmd: &'static str, args: Value) {
    ask::<()>(c, cmd, args, |_| {})
}
fn flip(c: Ctx, d: Desk, args: Value) {
    ask::<Vec<Mod>>(c, "craft_switch", args, move |l| d.mods.set(l))
}
/// For answers the player should be able to read again.
fn tell(c: Ctx, d: Desk, cmd: &'static str, args: Value, then: impl FnOnce() + 'static) {
    d.told.set(Default::default());
    leptos::task::spawn_local(async move {
        match api::call::<String>(cmd, args).await {
            Ok(t) => {
                then();
                // the page shows it itself while it is open
                if c.panel.get_untracked() != Panel::Craft {
                    c.say(&t)
                }
                d.told.set((t, false))
            }
            Err(e) if e == "Stopped." => c.say("Stopped. Nothing was changed."),
            Err(e) => {
                c.fail(&e);
                d.told.set((e, true))
            }
        }
    })
}
fn load(d: Desk) {
    leptos::task::spawn_local(async move {
        if let Ok(x) = api::call::<Craft>("craft_state", api::None_ {}).await {
            d.job.set(x.job.clone());
            if d.data.with_untracked(|o| o.as_ref() != Some(&x)) {
                d.data.set(Some(x))
            }
        }
    })
}
fn load_mods(d: Desk, id: String) {
    leptos::task::spawn_local(async move {
        if let Ok(l) = api::call::<Vec<Mod>>("craft_mods", json!({ "id": id })).await {
            if d.id() == id && d.mods.with_untracked(|m| *m != l) {
                d.mods.set(l)
            }
        }
        if let Ok(l) = api::call::<Vec<Point>>("craft_points", json!({ "id": id })).await {
            if d.id() == id {
                d.points.set(l)
            }
        }
    })
}
/// Listens from the start, so nothing is missed while the page is closed.
pub fn listen(c: Ctx, d: Desk) {
    let open = move || c.panel.get_untracked() == Panel::Craft;
    api::listen("craft", move |_| if open() { load(d) });
    api::listen("craft-job", move |v| d.job.set(serde_wasm_bindgen::from_value(v).ok().flatten()));
    api::listen("craft-mods", move |v| {
        let id = v.as_string().unwrap_or_default();
        if open() && d.id() == id {
            load_mods(d, id);
            load(d)
        }
    });
    api::listen("craft-took", move |v| {
        let Ok(t) = serde_wasm_bindgen::from_value::<Done>(v) else { return };
        if t.ok { c.say(&t.say) } else { c.fail(&t.say) }
        d.told.set((t.say, !t.ok));
    });
}
/// The page's own keys. True when nothing else may hear them.
pub fn keys(c: Ctx, d: Desk, e: &web_sys::KeyboardEvent) -> bool {
    if c.panel.get_untracked() != Panel::Craft || e.ctrl_key() || e.key() == "F5" || c.vk.get_untracked() {
        return false;
    }
    let on = document().active_element();
    if d.big.with_untracked(|b| b.is_some()) {
        match e.key().as_str() {
            "Escape" => d.big.set(None),
            "ArrowLeft" => d.turn_to(-1),
            "ArrowRight" => d.turn_to(1),
            // the page below isn't reachable meanwhile
            "Tab" => if let Ok(l) = document().query_selector_all(".mc-big button") {
                let n = l.length();
                let at = (0..n).find(|i| l.get(*i).is_some_and(|x| on.as_ref().is_some_and(|o| x.is_same_node(Some(o.as_ref())))));
                let to = match at { None => 0, Some(i) if e.shift_key() => (i + n - 1) % n, Some(i) => (i + 1) % n };
                if let Some(b) = l.get(to).and_then(|b| b.dyn_into::<HtmlElement>().ok()) { let _ = b.focus(); }
            },
            // a real key presses the focused button by itself, a controller doesn't
            "Enter" if !e.is_trusted() => if let Some(b) = on.and_then(|b| b.dyn_into::<HtmlElement>().ok()) { b.click() },
            _ => {}
        }
        if !matches!(e.key().as_str(), "Enter" | " ") {
            e.prevent_default()
        }
        e.stop_immediate_propagation();
        return true;
    }
    let typing = on.as_ref().is_some_and(|x| matches!(x.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"));
    let way = match e.key().as_str() {
        "ArrowLeft" => Some((-1.0, 0.0)),
        "ArrowRight" => Some((1.0, 0.0)),
        "ArrowUp" => Some((0.0, -1.0)),
        "ArrowDown" => Some((0.0, 1.0)),
        _ => None,
    };
    match (way, e.key().as_str()) {
        (_, "Escape") => {
            // an open list closes first
            if let Some(b) = document().query_selector(".mcw .mc-dd>[aria-expanded=true]").ok().flatten().and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                b.click();
                let _ = b.focus();
            } else if !d.back() {
                c.open(Panel::None)
            }
            e.prevent_default()
        }
        (Some((x, y)), _) if !typing || !e.is_trusted() => {
            if let Some(r) = document().query_selector(".mcw").ok().flatten() {
                crate::pad::walk(&r, x, y);
                e.prevent_default()
            }
        }
        // a real key presses the focused button by itself, a controller doesn't
        (_, "Enter") if !e.is_trusted() => if let Some(b) = on.and_then(|b| b.dyn_into::<HtmlElement>().ok()) { b.click() },
        _ => {}
    }
    e.stop_immediate_propagation();
    true
}

fn size(n: u64) -> String {
    let m = n as f64 / 1_048_576.0;
    if m >= 1024.0 { format!("{:.1} GB", m / 1024.0) } else if m >= 10.0 { format!("{m:.0} MB") } else { format!("{:.1} MB", m.max(0.1)) }
}
fn many(n: u64) -> String {
    match n {
        10_000_000.. => format!("{} million", n / 1_000_000),
        1_000_000.. => format!("{:.1} million", n as f64 / 1e6),
        _ => commas(n),
    }
}
/// Minutes of Minecraft altogether.
fn whole(c: Ctx) -> u64 {
    c.snap.with(|s| s.games.iter().find(|g| g.id == MINE).map(|g| g.minutes()).unwrap_or(0))
}
fn played(p: &Pack) -> String {
    if p.secs() < 60 { "Not played yet".into() } else { hours(p.secs() / 60) }
}
fn face(p: &Pack) -> impl IntoView + use<> {
    if p.pic {
        view! { <img class="mc-f" alt="" draggable="false" src=format!("http://shot.localhost/m/{}", p.id) /> }.into_any()
    } else {
        view! { <span class="mc-f mc-no" aria-hidden="true">{p.name.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>()}</span> }.into_any()
    }
}
fn icon(url: &str, title: &str) -> impl IntoView + use<> {
    if url.is_empty() {
        view! { <span class="mc-i mc-no" aria-hidden="true">{title.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_string()}</span> }.into_any()
    } else {
        view! { <img class="mc-i" alt="" loading="lazy" draggable="false" src=url.to_string() /> }.into_any()
    }
}
/// A row that opens the page of a mod.
fn row(d: Desk, w: Which, pic: &str, title: &str, sub: AnyView) -> impl IntoView + use<> {
    let t = title.to_string();
    view! { <button class="mc-op" on:click=move |_| d.read(w.clone())>{icon(pic, title)}<span><b>{t}</b>{sub}</span></button> }
}

/// Which site something is on.
fn site(cf: bool) -> impl IntoView {
    view! { <span class="mc-st" class:mccf=cf>{if cf { "CurseForge" } else { "Modrinth" }}</span> }
}
/// The site it comes from, and the other one when both have it.
fn sites(h: &Hit) -> impl IntoView + use<> {
    let (cf, both) = (h.curse(), !h.also.is_empty());
    view! { {(both || !cf).then(|| site(false))}{(both || cf).then(|| site(true))} }
}
/// A list that opens under its button. `wall` puts versions of the game in rows, one for each big one.
/// With `many` it stays open, and `pick` hears about each one that is switched on or off. The empty one stands for none of them.
#[component]
fn Choose(label: &'static str, #[prop(into)] items: Signal<Vec<(String, String)>>, #[prop(into)] at: Signal<String>, pick: Callback<String>, #[prop(optional)] wall: bool, #[prop(optional)] flow: bool, #[prop(default = "Pick one")] none: &'static str, #[prop(optional)] many: Option<Signal<Vec<String>>>) -> impl IntoView {
    let open = RwSignal::new(false);
    let (btn, pop) = (NodeRef::<leptos::html::Button>::new(), NodeRef::<leptos::html::Div>::new());
    let on = move |k: &str| match many { Some(m) => m.with(|m| if k.is_empty() { m.is_empty() } else { m.iter().any(|x| x == k) }), None => at.with(|a| a == k) };
    let names = move || many.filter(|m| m.with(|m| !m.is_empty())).map(|m| m.with(|m| items.with(|l| l.iter().filter(|x| m.contains(&x.0)).map(|x| x.1.clone()).collect::<Vec<_>>().join(", "))));
    let short = move || many.and_then(|m| match m.with(|m| m.len()) { 0 => None, 1 => names(), n => Some(format!("{n} versions")) });
    let now = move || short().or_else(|| at.with(|a| items.with(|l| l.iter().find(|x| x.0 == *a).map(|x| x.1.clone())))).unwrap_or_else(|| none.into());
    Effect::new(move |_| if open.get() {
        request_animation_frame(move || if let Some(p) = pop.get_untracked() {
            if let Some(b) = p.query_selector("[aria-pressed=true]").ok().flatten().or(p.query_selector("button").ok().flatten()).and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                let _ = b.focus();
            }
            let o = web_sys::ScrollIntoViewOptions::new();
            o.set_block(web_sys::ScrollLogicalPosition::Nearest);
            p.scroll_into_view_with_scroll_into_view_options(&o);
        })
    });
    let one = move |(k, n): (String, String)| {
        let k2 = k.clone();
        view! { <button class:chip=wall aria-pressed=move || on(&k).to_string() on:click=move |_| { if many.is_none() { open.set(false); if let Some(b) = btn.get_untracked() { let _ = b.focus(); } } pick.run(k2.clone()) }>{n}</button> }
    };
    let list = move || {
        let l = items.get();
        if !wall {
            return l.into_iter().map(one).collect_view().into_any();
        }
        let big = |v: &str| v.split('.').take(2).collect::<Vec<_>>().join(".");
        let mut rows: Vec<(String, Vec<(String, String)>)> = vec![];
        for x in l {
            let b = big(&x.0);
            match rows.iter_mut().find(|r| r.0 == b) { Some(r) => r.1.push(x), None => rows.push((b, vec![x])) }
        }
        rows.into_iter().map(|(b, l)| view! { <div class="mc-vw"><b aria-hidden="true">{b}</b><div>{l.into_iter().map(one).collect_view()}</div></div> }).collect_view().into_any()
    };
    view! { <div class="mc-dd" class:flow=flow>
        <button node_ref=btn class="mc-dt" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)><small>{label}</small><b title=move || names()>{now}</b><span class="ico" inner_html=svg("chevD")></span></button>
        {move || open.get().then(|| view! { {(!flow).then(|| view! { <div class="mc-dx" on:click=move |_| open.set(false)></div> })}<div class="mc-dp" class:wall=wall role="group" aria-label=label node_ref=pop>{many.map(|_| view! { <small class="mc-dn">"Choose as many as you like. You see what fits any of them."</small> })}{list}</div> })}
    </div> }
}

/// Everything, mounted once. It is there only while it is open.
#[component]
pub fn Page() -> impl IntoView {
    let c = ctx();
    view! { <Layer open=Signal::derive(move || c.panel.get() == Panel::Craft) cls="mcw"><Inner /></Layer> }
}

#[component]
fn Inner() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    load(d);
    let prism = Memo::new(move |_| d.data.with(|x| x.as_ref().map(|x| x.prism.len()).unwrap_or(0)));
    let have = Memo::new(move |_| d.data.with(|x| x.as_ref().is_some_and(|x| !x.packs.is_empty())));
    // another pack has other mods, and its own basket
    let id = Memo::new(move |_| d.pack().map(|p| p.id).unwrap_or_default());
    Effect::new(move |was: Option<String>| {
        let id = id.get();
        if was.is_some_and(|w| w != id) {
            d.bag.set(vec![]);
            d.trail.set(vec![]);
        }
        d.mods.set(vec![]);
        d.points.set(vec![]);
        if !id.is_empty() {
            load_mods(d, id.clone())
        }
        id
    });
    // what a pack holds is looked up when someone looks inside, once every ten minutes at most
    Effect::new(move |_| {
        let id = id.get();
        if !matches!(d.view.get(), FIND | INSIDE) || id.is_empty() || !c.snap.with(|s| s.settings.online) || d.looked.with_value(|l| l.get(&id).is_some_and(|t| now() - t < 600)) {
            return;
        }
        d.looked.update_value(|l| { l.insert(id.clone(), now()); });
        d.looking.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<Vec<Mod>>("craft_look", json!({ "id": id })).await;
            d.looking.set(false);
            match r {
                Ok(l) if d.id() == id => d.mods.set(l),
                Ok(_) => {}
                Err(e) => {
                    d.looked.update_value(|l| { l.remove(&id); });
                    c.fail(&e)
                }
            }
        });
    });
    // what the basket brings along
    Effect::new(move |_| {
        let ids: Vec<String> = d.bag.with(|b| b.iter().map(|h| h.pid.clone()).collect());
        let n = d.turn.try_update_value(|t| { *t += 1; *t }).unwrap_or(0);
        d.plan.set(None);
        if ids.is_empty() {
            return;
        }
        let id = d.id();
        set_timeout(move || {
            if d.turn.try_get_value() != Some(n) {
                return;
            }
            leptos::task::spawn_local(async move {
                let r = api::call::<Plan>("craft_plan", json!({ "id": id, "pids": ids })).await;
                if d.turn.try_get_value() == Some(n) {
                    d.plan.set(Some(r))
                }
            })
        }, Duration::from_millis(350));
    });
    let tabs = move || {
        let mut l = vec!["Packs", "Find mods", "Inside a pack", "New pack"];
        if prism.get() > 0 {
            l.push("From Prism")
        }
        view! { <Seg cls="tabs" label="Minecraft" items=l.into_iter().map(String::from).collect() at=Signal::derive(move || d.view.get()) pick=Callback::new(move |i| d.go(i)) /> }
    };
    let which = Memo::new(move |_| d.trail.with(|t| t.last().cloned()));
    let there = Memo::new(move |_| d.data.with(|x| x.is_some()));
    view! {
        <header class="mc-h">
            <button class="ib" aria-label="Back" title="Back" inner_html=svg("back") on:click=move |_| if !d.back() { c.open(Panel::None) }></button>
            <h3>"Minecraft"</h3>{move || Some(whole(c)).filter(|m| *m > 0).map(|m| view! { <span class="mc-tt" title="Every pack together, with packs that are only in Prism or were removed"><span class="ico" inner_html=svg("clock")></span>{format!("{} in all", hours(m))}</span> })}{tabs}
            <button class="ib" aria-label="Settings" title="Java, memory and other settings" inner_html=svg("gear") on:click=move |_| c.open(Panel::Settings)></button>
            {move || d.data.with(|x| x.as_ref().filter(|x| !x.watch.is_empty()).map(|x| (x.packs.iter().find(|p| p.id == x.watch).map(|p| p.name.clone()).unwrap_or_default(), x.downloads.clone()))).map(|(n, dl)| view! {
                <div class="mc-w" title=format!("Phoenix looks at new files in {dl}")><i></i>{match d.data.with(|x| x.as_ref().map(|x| x.hand.clone()).unwrap_or_default()) {
                    l if l.is_empty() => view! { <span>{format!("Waiting for a download for {n}")}</span> }.into_any(),
                    l => { let (t, u) = l[0].clone(); view! { <span>{format!("Download {t} in your browser{}", match l.len() { 1 => String::new(), k => format!(", {} more after it", k - 1) })}</span><button class="lk" on:click=move |_| just(c, "craft_wait", json!({ "id": d.data.with_untracked(|x| x.as_ref().map(|x| x.watch.clone())), "url": u }))>"Open its page"</button> }.into_any() }
                }}<button class="lk" on:click=move |_| api::send("craft_wait_stop", api::None_ {})>"Stop"</button></div>
            })}
        </header>
        {move || match (there.get(), d.view.get()) {
            // what is typed and chosen here stays when something changes
            (_, v) if !matches!(v, FIND | NEW) && { d.data.track(); false } => ().into_any(),
            (false, _) => view! { <div class="mc-b one"><div class="mc-p"><div class="mc-s"><p>"One moment…"</p></div></div></div> }.into_any(),
            (_, PACKS | FIND | INSIDE) if !have.get() => view! { <Hello /> }.into_any(),
            (_, PACKS) => view! { <Packs /> }.into_any(),
            (_, FIND) => view! { <div class="mc-b"><div class="mc-p"><div class="mc-in" class:gone=move || which.with(|w| w.is_some())><Find /></div><About which=which /></div><Bag /></div> }.into_any(),
            (_, INSIDE) => view! { <div class="mc-b"><div class="mc-p"><div class="mc-in" class:gone=move || which.with(|w| w.is_some())><Inside /></div><About which=which /></div><Side /></div> }.into_any(),
            (_, NEW) => view! { <New which=which /> }.into_any(),
            _ => view! { <Prism /> }.into_any(),
        }}
        {move || d.job.get().map(|j| view! {
            <div class="mc-j" role="status"><div><b>{if j.step.is_empty() { j.what } else { j.step }}</b><small>{format!("{} %", (j.part * 100.0) as u32)}</small></div><div class="mc-bar"><i style:width=format!("{:.1}%", j.part * 100.0)></i></div>{(!j.note.is_empty()).then(|| view! { <small>{j.note}</small> })}<button class="btn" on:click=move |_| api::send("craft_stop", api::None_ {})>"Stop"</button></div>
        })}
        {move || d.big.with(|b| b.is_some()).then(|| view! { <Large /> })}
    }
}

#[component]
fn Hello() -> impl IntoView {
    let d = desk();
    let n = move || d.data.with(|x| x.as_ref().map(|x| x.prism.len()).unwrap_or(0));
    view! { <div class="mc-b one"><div class="mc-p mc-hi"><h3>"No packs yet"</h3><p>"A pack is Minecraft with its own mods, settings and worlds. Make one from nothing, or pick a ready one from Modrinth or CurseForge."</p>
        <div class="mc-r">{move || (n() > 0).then(|| view! { <button class="act fit" on:click=move |_| d.go(PRISM)>{format!("Bring {} over from Prism", if n() == 1 { "1 pack".into() } else { format!("{} packs", n()) })}</button> })}<button class="act fit" on:click=move |_| d.go(NEW)>"Make a pack"</button></div></div></div> }
}

// ---- packs

fn hue(loader: &str) -> &'static str {
    match loader { "NeoForge" => "#5fc9ff", "Forge" => "#ff9a6b", "Fabric" => "#c9a8ff", "Quilt" => "#ff8fc4", _ => "#7fd88f" }
}
fn group(p: &Pack) -> &str {
    if p.loader.is_empty() { "No mods" } else { &p.loader }
}
/// Places packs around the middle, in percent. Packs with the same loader sit together, every other one closer in.
fn ring(packs: &[Pack]) -> (Vec<(f64, f64)>, Vec<(String, f64, f64)>) {
    let mut order: Vec<usize> = (0..packs.len()).collect();
    order.sort_by_key(|i| (group(&packs[*i]).to_string(), *i));
    let n = packs.len().max(1) as f64;
    let mut at = vec![(50.0, 50.0); packs.len()];
    let mut mid: Vec<(String, f64, f64)> = vec![];
    let spot = |k: f64, r: f64| {
        let a = (k + 0.5) / n * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        (50.0 + a.cos() * r, 47.0 + a.sin() * r * 0.94)
    };
    for (k, i) in order.iter().enumerate() {
        at[*i] = spot(k as f64, if packs.len() > 8 && k % 2 == 1 { 29.0 } else { 41.0 });
    }
    let mut from = 0;
    while from < order.len() {
        let g = group(&packs[order[from]]);
        let to = order.iter().rposition(|i| group(&packs[*i]) == g).unwrap_or(from);
        let (x, y) = spot((from + to) as f64 / 2.0, 14.5);
        mid.push((g.to_string(), x, y));
        from = to + 1;
    }
    (at, mid)
}

#[component]
fn Packs() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let packs = Memo::new(move |_| d.data.with(|x| x.as_ref().map(|x| x.packs.clone()).unwrap_or_default()));
    let look = Memo::new(move |_| c.look());
    let sel = Memo::new(move |_| d.pack().map(|p| p.id).unwrap_or_default());
    let pick = move |id: &str| { d.told.set(Default::default()); d.off.set(None); d.at.set(id.to_string()) };
    let total = move || packs.with(|l| hours(l.iter().map(|p| p.secs()).sum::<u64>() / 60));
    let left = move || {
        let l = packs.get();
        let quest = look.get() == "quest";
        if quest {
            let mut g: Vec<String> = vec![];
            l.iter().for_each(|p| if !g.iter().any(|x| x == group(p)) { g.push(group(p).into()) });
            return view! { <div class="mc-log mc-list">{g.into_iter().map(|g| {
                let l: Vec<Pack> = l.iter().filter(|p| group(p) == g).cloned().collect();
                view! { <h5>{g}</h5>{l.into_iter().map(|p| { let (id, i2) = (p.id.clone(), p.id.clone()); view! {
                    <button class="mc-lg" aria-pressed=move || (sel.get() == id).to_string() on:click=move |_| pick(&i2)>{face(&p)}<span><b>{p.name.clone()}</b><small>{format!("{} mods, Minecraft {}", p.mods, p.mc)}</small></span><em>{played(&p)}</em></button> } }).collect_view()} }
            }).collect_view()}</div> }.into_any();
        }
        let sea = look.get() == "atlas";
        let (at, mid) = ring(&l);
        // with many packs the stage grows and scrolls
        let grow = (l.len() as f64 / 15.0).max(1.0).sqrt();
        view! { <div class="mc-list"><div class=if sea { "mc-sea" } else { "mc-tree" } style=format!("--grow:{grow:.2}")>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                {(!sea).then(|| view! {
                    {mid.iter().map(|(g, x, y)| view! { <line x1="50" y1="47" x2=*x y2=*y stroke=hue(g) stroke-width="4" /> }).collect_view()}
                    {l.iter().zip(&at).map(|(p, (x, y))| { let (_, mx, my) = mid.iter().find(|m| m.0 == group(p)).cloned().unwrap_or_default(); view! { <line x1=mx y1=my x2=*x y2=*y stroke=hue(&p.loader) stroke-width="2" opacity=".6" /> } }).collect_view()}
                })}
            </svg>
            <span class="mc-br me" style="left:50%;top:47%"><b>"Minecraft"</b><small>{total}</small></span>
            {mid.into_iter().map(|(g, x, y)| { let s = format!("left:{x:.1}%;top:{y:.1}%;--h:{}", hue(&g)); view! { <span class="mc-br" style=s>{g}</span> } }).collect_view()}
            {l.iter().zip(at).map(|(p, (x, y))| {
                let (id, i2) = (p.id.clone(), p.id.clone());
                let s = 48.0 + (p.secs() as f64 / 3600.0).sqrt() * 3.4;
                view! { <button class="mc-nd" aria-pressed=move || (sel.get() == id).to_string() on:click=move |_| pick(&i2) style=format!("left:{x:.1}%;top:{y:.1}%;--s:{:.0}px;--h:{}", s.min(92.0), hue(&p.loader))><span class="mc-sh">{face(p)}</span><span class="mc-t"><b>{p.name.clone()}</b><small>{played(p)}</small></span></button> }
            }).collect_view()}
        </div></div> }.into_any()
    };
    move || if look.get() == "focus" {
        view! { <div class="mc-b one"><div class="mc-fo">
            {move || d.pack().map(|p| view! { <div class="mc-bg">{face(&p)}</div><div class="mc-hero">{face(&p)}<div><h2>{p.name.clone()}</h2><p>{format!("{}{}. {} mods, {}.", played(&p), if p.last > 0 { format!(", last {}", ago(p.last)) } else { String::new() }, p.mods, p.kind())}</p><Gate /><div class="mc-r"><Play /><button class="btn" on:click=move |_| d.go(INSIDE)>"Look inside, Java and memory"</button><button class="btn" on:click=move |_| d.go(FIND)>"Find mods"</button><Off /></div><Bye />{move || d.off.with(|o| o.is_none()).then(|| view! { <Shade /> })}</div><OnePress /></div> })}
            <div class="mc-rail mc-list">{move || packs.get().into_iter().map(|p| { let (id, i2) = (p.id.clone(), p.id.clone()); view! { <button aria-label=p.name.clone() title=p.name.clone() aria-pressed=move || (sel.get() == id).to_string() on:click=move |_| pick(&i2)>{face(&p)}</button> } }).collect_view()}</div>
        </div></div> }.into_any()
    } else {
        view! { <div class="mc-b"><div class="mc-stage">{left}</div>
            <aside class="mc-p mc-paper">{move || d.pack().map(|p| view! {
                <div class="mc-top">{face(&p)}<h3>{p.name.clone()}</h3></div>
                <div class="mc-s"><dl><div><dt>"Played"</dt><dd>{played(&p)}</dd></div><div><dt>"Last played"</dt><dd>{if p.last > 0 { ago(p.last) } else { "Never".into() }}</dd></div><div><dt>"Minecraft"</dt><dd>{p.mc.clone()}</dd></div><div><dt>"Loader"</dt><dd>{if p.loader.is_empty() { "None".into() } else { format!("{} {}", p.loader, p.build) }}</dd></div><div><dt>"Mods"</dt><dd>{p.mods}</dd></div><div><dt>"Memory"</dt><dd>{format!("{} GB", p.mem)}<button class="lk" on:click=move |_| d.go(INSIDE)>"Change"</button></dd></div></dl>
                    <Gate /><div class="mc-r"><button class="btn" on:click=move |_| d.go(INSIDE)>"Look inside"</button><button class="btn" on:click=move |_| d.go(FIND)>"Find mods"</button><Off /></div><Bye />{move || d.off.with(|o| o.is_none()).then(|| view! { <Shade /> })}<OnePress /></div>
                <div class="mc-ft"><Play /></div>
            })}</aside></div> }.into_any()
    }
}
/// Shader packs for a pack that can use them, or else the mod that is missing for that.
#[component]
fn Shade(#[prop(optional)] find: bool) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let pack = Memo::new(move |_| d.pack().map(|p| (p.id.clone(), p.kind(), p.loader.is_empty(), p.ready, p.mods)).unwrap_or_default());
    let got = Memo::new(move |_| d.mods.with(|l| shader_mod(l).cloned()));
    // until its mods are read nobody knows
    let known = Memo::new(move |_| d.mods.with(|l| !l.is_empty()) || pack.with(|p| p.4 == 0));
    let online = Memo::new(move |_| c.snap.with(|s| s.settings.online));
    Effect::new(move |_| {
        let id = pack.with(|p| if p.2 { String::new() } else { p.0.clone() });
        d.shade.track();
        if id.is_empty() || !known.get() || got.with(|g| g.is_some()) || !online.get() || d.asked.with_value(|a| a.contains(&id)) {
            return;
        }
        d.asked.update_value(|a| { a.insert(id.clone()); });
        leptos::task::spawn_local(async move {
            let r = api::call::<Option<Plan>>("craft_shader", json!({ "id": id })).await;
            d.shade.update(|s| drop(s.insert(id, r)));
        });
    });
    move || {
        let (id, kind, bare, ready, _) = pack.get();
        if id.is_empty() || (!bare && !known.get()) {
            return ().into_any();
        }
        if bare {
            return find.then(|| view! { <p>"This pack is plain Minecraft, so it can't use shaders."</p> }).into_any();
        }
        let busy = move || d.job.with(|j| j.is_some());
        if let Some(m) = got.get() {
            if m.on {
                return (!find).then(|| view! { <div class="mc-r"><button class="btn" on:click=move |_| d.shaders()>"Get shader packs"</button></div> }).into_any();
            }
            let (at, file) = (m.at, m.file);
            return view! { <div class="mc-say">{format!("Shaders need {}, which is switched off in this pack.", m.title)}<button class="lk" on:click=move |_| flip(c, d, json!({ "id": d.id(), "at": at, "file": file, "on": true }))>"Switch it on"</button></div> }.into_any();
        }
        match d.shade.with(|s| s.get(&id).cloned()) {
            Some(Ok(Some(p))) => {
                let (t, pid) = p.picked.first().map(|h| (h.title.clone(), h.pid.clone())).unwrap_or_default();
                let with = p.along.iter().map(|a| a.0.title.clone()).collect::<Vec<_>>();
                let with = if with.is_empty() { String::new() } else { format!(", together with {}", names(&with)) };
                view! { <div class="mc-say">{format!("This pack can't use shaders yet. {t} adds that{with}. {} to download.", size(p.size))}{ready.then_some(" Someone else put this pack together, so a save point is made first.")}
                    {p.warn.into_iter().map(|w| view! { <p>{w}</p> }).collect_view()}
                    <div class="mc-r"><button class="btn" disabled=busy on:click=move |_| tell(c, d, "craft_install", json!({ "id": d.id(), "pids": [pid.clone()] }), move || { load(d); load_mods(d, d.id()) })>{format!("Add {t}")}</button></div></div> }.into_any()
            }
            Some(Ok(None)) => view! { <p>{format!("No shader mod is made for {kind}, so this pack can't use shaders.")}</p> }.into_any(),
            Some(Err(e)) => view! { <div class="mc-say">{format!("Phoenix couldn't look for a shader mod. {e}")}<button class="lk" on:click=move |_| { d.asked.update_value(|a| { a.remove(&id); }); d.shade.update(|s| drop(s.remove(&id))) }>"Try again"</button></div> }.into_any(),
            None if online.get() => view! { <p>"Looking which shader mod fits…"</p> }.into_any(),
            None => find.then(|| view! { <p>"This pack has no mod for shaders."</p> }).into_any(),
        }
    }
}
/// What has to be done before the first Play, or what the last one answered.
#[component]
fn Gate() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let web = move |_| just(c, "open_url", json!({ "url": "https://www.minecraft.net/download" }));
    move || {
        let (t, bad) = d.told.get();
        if !t.is_empty() {
            return view! { <div class="mc-say" class:bad=bad>{t}</div> }.into_any();
        }
        if straight(d) {
            return ().into_any();
        }
        match d.data.with(|x| x.as_ref().map(|x| x.launcher.clone()).unwrap_or_default()).as_str() {
            "none" => view! { <div class="mc-say">"Playing needs the official Minecraft Launcher. Install it, sign in and open it once."<button class="lk" on:click=web>"Get it"</button></div> }.into_any(),
            "new" => view! { <div class="mc-say">"Open the Minecraft Launcher once and sign in. After that Phoenix can add your packs to it."<button class="lk" on:click=move |_| just(c, "craft_open", json!({}))>"Open it"</button></div> }.into_any(),
            _ => view! { <div class="mc-say">"Opens in the Minecraft Launcher, where you press Play once more."</div> }.into_any(),
        }
    }
}
/// Play starts the game itself, without the Minecraft Launcher.
fn straight(d: Desk) -> bool {
    d.data.with(|x| x.as_ref().is_some_and(|x| x.direct == "in" && !x.by_launcher))
}
/// Signing in, so one press on Play is enough.
#[component]
fn OnePress() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let busy = RwSignal::new(false);
    let now = Memo::new(move |_| d.data.with(|x| x.as_ref().map(|x| (x.direct.clone(), x.me.clone(), x.by_launcher, x.code.clone())).unwrap_or_default()));
    let sign = move |_| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<String>("craft_sign_in", json!({})).await;
            busy.set(false);
            match r {
                Ok(n) => c.say(&format!("Hello {n}. Play starts the game right away now.")),
                Err(e) if e == "Stopped." => {}
                Err(e) => c.fail(&e),
            }
        })
    };
    move || {
        let (how, me, launcher, code) = now.get();
        let inner = match (how.as_str(), code) {
            ("", _) => return ().into_any(),
            ("off", _) => view! { <p>"Phoenix will sign you in and start the game itself, without the second press. This waits for Mojang's approval. Until then, the Minecraft Launcher starts your packs."</p> }.into_any(),
            (_, Some((code, _))) => { let k = code.clone(); view! { <p>"Type this code on Microsoft's page:"</p><div class="mc-code" aria-live="polite">{code}</div>
                <div class="mc-r"><button class="btn on" on:click=move |_| { let _ = window().navigator().clipboard().write_text(&k); just(c, "craft_sign_page", json!({})) }>"Copy it and open Microsoft"</button><button class="lk" on:click=move |_| api::send("craft_sign_stop", api::None_ {})>"Cancel"</button></div> }.into_any() }
            ("in", _) => view! { <div class="mc-one"><span><b>{me}</b><small>{if launcher { "Play opens the Minecraft Launcher" } else { "Play starts the game right away" }}</small></span><button class="sw" role="switch" aria-checked=(!launcher).to_string() aria-label="Start the game without the Minecraft Launcher" on:click=move |_| just(c, "craft_way", json!({ "launcher": !launcher }))><i></i></button></div>
                <button class="lk" on:click=move |_| just(c, "craft_sign_out", json!({}))>"Sign out"</button> }.into_any(),
            _ => view! { <p>"Sign in once, and Play starts the game right away. You type your password only on Microsoft's own page. Phoenix never sees it."</p><button class="btn" disabled=move || busy.get() on:click=sign>{move || if busy.get() { "One moment…" } else { "Sign in with Microsoft" }}</button> }.into_any(),
        };
        view! { <section class="mc-op1"><h5>"One-press Play"</h5>{inner}</section> }.into_any()
    }
}
/// Starts the question whether a pack should go.
#[component]
fn Off() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let look = move |_| {
        let id = d.id();
        if d.off.with_untracked(|o| o.as_ref().is_some_and(|o| o.0 == id)) {
            return d.off.set(None);
        }
        d.off.set(Some((id.clone(), None)));
        leptos::task::spawn_local(async move {
            let r = api::call::<Leave>("craft_leaving", json!({ "id": id })).await;
            // closed, or about another pack by now
            if !d.off.with_untracked(|o| o.as_ref().is_some_and(|o| o.0 == id)) {
                return;
            }
            match r {
                Ok(l) => d.off.set(Some((id, Some(l)))),
                Err(e) => { d.off.set(None); c.fail(&e) }
            }
        })
    };
    view! { <button class="btn mc-off" aria-expanded=move || d.off.with(|o| o.is_some()).to_string() disabled=move || d.job.with(|j| j.is_some()) on:click=look><span class="ico" inner_html=svg("bin")></span>"Uninstall"</button> }
}
/// The question itself, with everything that would go.
#[component]
fn Bye() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let busy = RwSignal::new(false);
    let at: NodeRef<leptos::html::Div> = NodeRef::new();
    Effect::new(move |_| if let (true, Some(e)) = (d.off.with(|o| o.is_some()), at.get()) { e.scroll_into_view_with_bool(false) });
    let go = move |id: String, name: String, bin: bool| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<()>("craft_forget", json!({ "id": id, "bin": bin })).await;
            busy.try_set(false);
            match r {
                Ok(()) => {
                    d.go(PACKS);
                    load(d);
                    c.say(&if bin { format!("{name} is uninstalled") } else { format!("{name} is off the list. Its files are still there") })
                }
                Err(e) => c.fail(&e),
            }
        })
    };
    move || {
        let (id, l) = d.off.get()?;
        let name = d.data.with(|x| x.as_ref().and_then(|x| x.packs.iter().find(|p| p.id == id).map(|p| p.name.clone())))?;
        let Some(l) = l else { return Some(view! { <div class="lvg" node_ref=at role="status"><p>"Looking at what goes with it…"</p></div> }.into_any()) };
        let (i1, i2, i3, n1, n2) = (id.clone(), id.clone(), id, name.clone(), name.clone());
        let there = l.size > 0;
        Some(view! { <div class="lvg" node_ref=at role="group" aria-label="Uninstall">
            <p><b>{if l.ok { format!("Uninstall {name}?") } else { format!("Phoenix can't uninstall {name}") }}</b></p>
            <p>{l.say}</p>
            {l.warn.into_iter().map(|w| view! { <p class="lvw">{w}</p> }).collect_view()}
            <p class="lvd"><code>{l.dir}</code>{there.then(|| view! { <span>{size(l.size)}</span> })}</p>
            <div class="acts2">
                {l.ok.then(|| view! { <button class="btn red" disabled=move || busy.get() on:click=move |_| go(i1.clone(), n1.clone(), true)>{move || if busy.get() { "Uninstalling…".to_string() } else { l.act.clone() }}</button> })}
                <button class="btn" disabled=move || busy.get() on:click=move |_| d.off.set(None)>{if l.ok { "Keep it" } else { "OK" }}</button>
                {there.then(|| view! { <button class="lk" on:click=move |_| just(c, "craft_folder", json!({ "id": i3 }))>"Open its folder"</button><button class="lk" disabled=move || busy.get() on:click=move |_| go(i2.clone(), n2.clone(), false)>"Only take it off the list"</button> })}
            </div>
        </div> }.into_any())
    }
}
#[component]
fn Play() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let on = Memo::new(move |_| c.now.with(|n| n.as_ref().filter(|n| n.id == MINE).map(|n| n.secs)));
    let word = move || match c.look() { "tree" => "Activate", "quest" => "Continue", "atlas" => "Set sail", _ => "Play" };
    view! { <button class="act" class:run=move || on.get().is_some() disabled=move || d.job.with(|j| j.is_some()) || on.get().is_some() on:click=move |_| { load(d); tell(c, d, "craft_play", json!({ "id": d.id() }), move || load(d)) }>
        <span class="ico" inner_html=move || svg(if on.get().is_some() { "clock" } else { "play" })></span><span>{move || on.get().map(|s| format!("{} playing", hms(s))).unwrap_or(word().into())}</span></button> }
}

// ---- finding

/// Minecraft in the library
const MINE: &str = "minecraft:packs";
const KINDS: [(&str, &str); 3] = [("mod", "Mods"), ("resourcepack", "Texture packs"), ("shader", "Shaders")];
const SITES: [(&str, &str); 3] = [("", "Both sites"), ("mr", "Modrinth"), ("cf", "CurseForge")];
const SORTS: [(&str, &str); 4] = [("relevance", "Best match"), ("downloads", "Most downloads"), ("updated", "Last updated"), ("newest", "Newest")];
/// The ways to sort a site has. With both, only what both can do.
fn sorts(src: &str) -> Vec<(String, String)> {
    let mut l = words(&SORTS);
    let own: &[(&str, &str)] = match src { "mr" => &[("follows", "Most followed")], "cf" => &[("featured", "Featured"), ("popular", "Popularity")], _ => &[] };
    l.splice(1..1, words(own));
    l
}
/// CurseForge's number of mods. It stops at 10,000, and beyond 20,000 Phoenix can only work it out.
fn cf_count(n: u64, rough: bool) -> String {
    match (n, rough) { (10_000, true) => "10,000+".into(), (n, true) => format!("about {}", commas((n + 500) / 1000 * 1000)), _ => commas(n) }
}
fn words(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}
/// As many of them as wanted. `cf` says whether the ones only CurseForge has are there too, which are marked.
fn picks(label: &'static str, l: &'static [(&'static str, &'static str, bool)], at: RwSignal<Vec<String>>, cf: Signal<bool>) -> impl IntoView {
    let on = kinds(l, at, cf);
    view! { <div class="mc-c small" role="group" aria-label=label title="Choose as many as you like. You see what fits all of them"><button class="chip" aria-pressed=move || on.with(|x| x.is_empty()).to_string() on:click=move |_| at.set(vec![])>"All"</button>
        {move || l.iter().filter(|k| !k.2 || cf.get()).map(|(k, n, own)| view! { <button class="chip" class:mccf=*own title=own.then_some("Only on CurseForge") aria-pressed=move || on.with(|x| x.iter().any(|x| x == k)).to_string() on:click=move |_| at.update(|x| if let Some(i) = x.iter().position(|x| x == k) { x.remove(i); } else { x.push(k.to_string()) })>{*n}</button> }).collect_view()}</div> }
}
/// The chosen ones that count. The rest stay in mind while a site without them is shown.
fn kinds(l: &'static [(&'static str, &'static str, bool)], at: RwSignal<Vec<String>>, cf: Signal<bool>) -> Memo<Vec<String>> {
    Memo::new(move |_| { let cf = cf.get(); at.with(|x| x.iter().filter(|x| cf || !l.iter().any(|k| k.2 && k.0 == **x)).cloned().collect()) })
}

/// A search box with endless results, for mods and for ready packs.
#[component]
fn Search(#[prop(into)] kind: Signal<String>, #[prop(into)] src: Signal<String>, #[prop(into)] cat: Signal<Vec<String>>,
    /// Drawn under the ways to sort, and turns the list into cards
    #[prop(optional)] children: Option<Children>, hint: &'static str, act: fn(Ctx, Desk, Hit) -> AnyView) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let q = RwSignal::new(String::new());
    let hits = RwSignal::new(None::<Result<Hits, String>>);
    let turn = StoredValue::new(0u32);
    let more = RwSignal::new(false);
    let want = RwSignal::new("relevance".to_string());
    // what was chosen stays in mind while a site that can't do it is shown
    let sort = Memo::new(move |_| want.with(|w| src.with(|s| sorts(s).into_iter().find(|x| x.0 == *w))).map_or("relevance".to_string(), |x| x.0));
    let load = move |skip: (usize, usize), wait: u64| {
        // without words nothing matches better than the rest, so the most downloaded come first
        let by = sort.with_untracked(|s| if s == "relevance" && q.with_untracked(|q| q.trim().is_empty()) { "downloads".into() } else { s.clone() });
        let (mc, loader) = d.want.get_untracked();
        let packs = kind.with_untracked(|k| k == "modpack");
        let first = skip == (0, 0);
        let n = turn.try_update_value(|t| { *t += 1; *t }).unwrap_or(0);
        let a = json!({ "id": d.id(), "src": src.get_untracked(), "kind": kind.get_untracked(), "text": q.get_untracked(), "sort": by, "cats": cat.get_untracked(), "mc": mc, "loader": loader, "skip": skip });
        more.set(!first);
        set_timeout(move || {
            if turn.try_get_value() != Some(n) {
                return;
            }
            leptos::task::spawn_local(async move {
                let r = api::call::<Hits>("craft_search", a).await;
                if turn.try_get_value() != Some(n) {
                    return;
                }
                more.set(false);
                match r {
                    Ok(h) if !first => hits.update(|x| if let Some(Ok(x)) = x {
                        x.next = h.next;
                        // the other site may have shown it on a page before
                        h.list.into_iter().for_each(|n| fold(&mut x.list, n, packs));
                    }),
                    Err(e) if !first => c.fail(&e),
                    r => hits.set(Some(r)),
                }
            })
        }, Duration::from_millis(wait));
    };
    Effect::new(move |was: Option<()>| {
        kind.track();
        src.track();
        cat.track();
        d.at.track();
        d.want.track();
        sort.track();
        // several clicks in a row are one question
        load((0, 0), if was.is_some() { 180 } else { 0 })
    });
    let ready = move || kind.with(|k| k == "modpack");
    let found = move |h: &Hits| match (h.total, h.cf) { (a, 0) if src.with(|s| s != "cf") => format!("{} on Modrinth", commas(a)), (0, b) => format!("{} on CurseForge", cf_count(b, b >= 10_000)), (a, b) => format!("{} on Modrinth, {} on CurseForge", commas(a), cf_count(b, b >= 10_000)) };
    if let Some(under) = children {
        let count = move || match hits.get() { Some(Ok(h)) => match (h.total, h.cf) { (_, n) if src.with(|s| s == "cf") => format!("{} packs", cf_count(n, n >= 10_000)), (n, _) => format!("{} packs", commas(n)) }, None => "Searching…".into(), _ => String::new() };
        return view! {
            <div class="nf-bar">
                <label class="qse"><span class="ico" inner_html=svg("find")></span><input type="search" placeholder=hint aria-label=hint spellcheck="false" prop:value=move || q.get() on:input=move |e| { q.set(event_target_value(&e)); load((0, 0), 280) } /></label>
                <div class="nf-so" role="group" aria-label="Sort by">{move || src.with(|s| sorts(s)).into_iter().map(|(k, n)| { let k2 = k.clone(); view! { <button aria-pressed=move || sort.with(|s| *s == k).to_string() on:click=move |_| want.set(k2.clone())>{n}</button> } }).collect_view()}</div>
                <div class="nf-tk"><b role="status">{count}</b>{under()}</div>
            </div>
            <div class="nf-list mc-list">{move || match hits.get() {
                None => view! { <div class="nf-grid" aria-hidden="true">{(0..9).map(|_| view! { <i class="nf-ghost"></i> }).collect_view()}</div> }.into_any(),
                // CurseForge has no search for a loader alone
                Some(Err(_)) if src.with(|s| s == "cf") && d.want.with(|w| w.0.is_empty() && !w.1.is_empty()) => view! { <div class="nf-none"><h4>"Which Minecraft version?"</h4><p>"CurseForge can only look for a loader together with a version. Pick one on the left, or take the loader out."</p></div> }.into_any(),
                Some(Err(e)) => view! { <div class="nf-none"><p>{e}</p><button class="btn" on:click=move |_| load((0, 0), 0)>"Try again"</button></div> }.into_any(),
                Some(Ok(h)) if h.list.is_empty() => view! { <div class="nf-none"><h4>"No pack fits all of this"</h4><p>{if h.note.is_empty() { "Take a filter out above, or search with fewer words.".into() } else { h.note.clone() }}</p></div> }.into_any(),
                Some(Ok(h)) => {
                    let n = h.next;
                    let new = sort.with_untracked(|s| s == "newest");
                    view! {
                        {(!h.note.is_empty()).then(|| view! { <div class="mc-say">{h.note.clone()}</div> })}
                        <div class="nf-grid">{h.list.into_iter().map(|h| view! { <CardOf h=h act=act new=new /> }).collect_view()}</div>
                        {n.map(|n| view! { <button class="btn nf-more" disabled=move || more.get() on:click=move |_| load(n, 0)>{move || if more.get() { "One moment…" } else { "Show more packs" }}</button> })}
                    }.into_any()
                }
            }}</div>
        }.into_any();
    }
    view! {
        <div class="mc-q"><label class="qse"><span class="ico" inner_html=svg("find")></span><input type="search" placeholder=hint aria-label=hint spellcheck="false" prop:value=move || q.get() on:input=move |e| { q.set(event_target_value(&e)); load((0, 0), 280) } /></label>
            <div class="mc-dds"><Choose label="Sort by" items=Signal::derive(move || src.with(|s| sorts(s))) at=sort pick=Callback::new(move |s| want.set(s)) /></div>
            <small>{move || match hits.get() { Some(Ok(h)) => format!("{}{}", found(&h), if ready() { String::new() } else { d.pack().map(|p| format!(" for {}", p.kind())).unwrap_or_default() }), None => "Searching…".into(), _ => String::new() }}</small></div>
        {move || match hits.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <div class="mc-say bad">{e}<button class="lk" on:click=move |_| load((0, 0), 0)>"Try again"</button></div> }.into_any(),
            Some(Ok(h)) if h.list.is_empty() => view! { {(!h.note.is_empty()).then(|| view! { <div class="mc-say">{h.note.clone()}</div> })}<p>"Nothing fits. Try fewer words, or fewer filters."</p> }.into_any(),
            Some(Ok(h)) => {
                let n = h.next;
                view! {
                    {(!h.note.is_empty()).then(|| view! { <div class="mc-say">{h.note.clone()}</div> })}
                    {h.list.into_iter().map(|h| { let w = if ready() { Which::Ready(h.pid.clone()) } else { Which::Mod(h.pid.clone()) };
                        let sub = view! { <em>{h.desc.clone()}</em><small class="mc-by">{sites(&h)}<span>{format!("{} downloads, by {}{}", many(h.downloads), h.by, if h.at > 0 && sort.with_untracked(|s| s == "updated" || s == "newest") { format!(", {}", ago(h.at)) } else { String::new() })}</span>{(!h.on.is_empty()).then(|| view! { <span>{h.on.clone()}</span> })}</small> }.into_any();
                        view! { <div class="mc-m">{row(d, w, &h.icon, &h.title, sub)}{act(c, d, h)}</div> } }).collect_view()}
                    {n.map(|n| view! { <button class="btn wide" disabled=move || more.get() on:click=move |_| load(n, 0)>{move || if more.get() { "One moment…" } else { "Show more" }}</button> })}
                }.into_any()
            }
        }}
    }.into_any()
}
/// One finished pack. Its picture and words open its page.
#[component]
fn CardOf(h: Hit, act: fn(Ctx, Desk, Hit) -> AnyView, new: bool) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let w = Which::Ready(h.pid.clone());
    let on = ["NeoForge", "Forge", "Fabric", "Quilt"].into_iter().find(|l| h.on.split([' ', ',']).any(|x| x == *l)).unwrap_or("");
    view! { <article class="nf-card" style=format!("--h:{}", hue(on))>
        <button class="nf-open" on:click=move |_| d.read(w.clone())>
            {icon(&h.icon, &h.title)}<span class="nf-t"><b>{h.title.clone()}</b><small>{format!("by {}", h.by)}</small></span>
            <span class="nf-d">{h.desc.clone()}</span>
        </button>
        <footer><div>{(!h.on.is_empty()).then(|| view! { <span class="nf-on">{h.on.clone()}</span> })}
            <span title="Downloads"><span class="ico" inner_html=svg("down")></span>{many(h.downloads)}</span>
            {(h.at > 0).then(|| view! { <span title=if new { "Came out" } else { "Last updated" }><span class="ico" inner_html=svg("clock")></span>{ago(h.at)}</span> })}</div>{act(c, d, h)}</footer>
    </article> }
}
/// The button of a mod: into the basket, or where it is already.
fn add(_: Ctx, d: Desk, h: Hit) -> AnyView {
    let (p1, p2) = (h.pid.clone(), h.pid.clone());
    let have = Memo::new(move |_| d.mods.with(|l| l.iter().any(|m| m.is(&p1))));
    let on = Memo::new(move |_| d.bag.with(|b| b.iter().any(|x| x.pid == p2)));
    let t = h.title.clone();
    view! { <button class="btn mc-add" class:on=move || on.get() disabled=move || have.get() aria-label=move || format!("{}: {t}", if have.get() { "In your pack" } else if on.get() { "Take out of the basket" } else { "Add to the basket" }) on:click=move |_| d.toggle(h.clone())>{move || if have.get() { "In pack" } else if on.get() { "In basket" } else { "Add" }}</button> }.into_any()
}
#[component]
fn Find() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let kind = d.kind;
    let can = Memo::new(move |_| d.mods.with(|l| shader_mod(l).is_some_and(|m| m.on)));
    let cat = RwSignal::new(Vec::<String>::new());
    let bare = move || d.pack().is_some_and(|p| p.loader.is_empty());
    let src = RwSignal::new(String::new());
    let hand = RwSignal::new(false);
    let curse = Memo::new(move |_| d.data.with(|x| x.as_ref().is_some_and(|x| x.curse)));
    let both = Signal::derive(move || curse.get() && src.with(|s| s != "mr"));
    let top = move || view! { <div class="mc-c two"><div role="group" aria-label="What to look for">{KINDS.map(|(k, n)| view! { <button class="chip" aria-pressed=move || kind.with(|x| x == k).to_string() on:click=move |_| { cat.set(vec![]); kind.set(k.into()) }>{n}</button> }).collect_view()}</div>
        <div role="group" aria-label="Where to look">{SITES.map(|(k, n)| view! { <button class="chip" class:mcmr=k == "mr" class:mccf=k == "cf" aria-pressed=move || src.with(|x| x == k).to_string() on:click=move |_| { hand.set(false); src.set(k.into()) }>{n}</button> }).collect_view()}</div></div> };
    let cf = RwSignal::new(String::new());
    let wait = move |q: String| {
        let Some(p) = untrack(|| d.pack()) else { return };
        let q = js_sys::encode_uri_component(q.trim()).as_string().unwrap_or_default();
        just(c, "craft_wait", json!({ "id": p.id, "url": format!("https://www.curseforge.com/minecraft/search?class=mc-mods&search={q}&version={}", p.mc) }));
    };
    view! { <div class="mc-s mc-list">{top}
        // without a CurseForge key in this version, its files can still be downloaded by hand
        {move || if src.with(|k| k == "cf") && (hand.get() || !curse.get()) {
            view! { <h5>"Download by hand"</h5><p>"Phoenix opens CurseForge in your browser. Download the mod there. Phoenix sees the file, checks that it fits this pack, puts it in, and then deletes it from Downloads."</p>
                <form class="mc-r" on:submit=move |e| { e.prevent_default(); wait(cf.get_untracked()) }><label class="qse"><span class="ico" inner_html=svg("find")></span><input type="search" placeholder="Name of the mod" aria-label="Name of the mod" spellcheck="false" on:input=move |e| cf.set(event_target_value(&e)) /></label><button class="btn">"Look on CurseForge"</button></form>
                <div class="mc-say">"Other files in Downloads are left alone. A file for another version or loader stays there, and Phoenix tells you why."</div>
                {move || Some(d.told.get()).filter(|t| !t.0.is_empty()).map(|(t, bad)| view! { <div class="mc-say" class:bad=bad>{t}</div> })}
                {curse.get().then(|| view! { <button class="lk" on:click=move |_| hand.set(false)>"Back to the search"</button> })} }.into_any()
        } else if bare() && kind.with(|k| k == "mod") {
            view! { <p>"This pack is plain Minecraft, so it can't use mods. Texture packs work."</p> }.into_any()
        } else if kind.with(|k| k == "shader") && !can.get() {
            view! { <Shade find=true /> }.into_any()
        } else {
            view! { {kind.with(|k| k == "mod").then(|| picks("Kind of mod", &CATS, cat, both))}
                <Search kind=kind src=src cat=kinds(&CATS, cat, both) hint="Search" act=add />
                {move || (src.with(|s| s == "cf")).then(|| view! { <div class="mc-r"><button class="lk" on:click=move |_| hand.set(true)>"Look on the website yourself"</button></div> })} }.into_any()
        }}
    </div> }
}
#[component]
fn Bag() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let plan = move || d.plan.get();
    let go = move |_| {
        let ids: Vec<String> = d.bag.with_untracked(|b| b.iter().map(|h| h.pid.clone()).collect());
        tell(c, d, "craft_install", json!({ "id": d.id(), "pids": ids }), move || { d.bag.set(vec![]); d.go(INSIDE) })
    };
    view! { <aside class="mc-p mc-paper"><div class="mc-s"><h5 class="b">{move || d.pack().map(|p| format!("Going into {}", p.name))}</h5><Swap />
        {move || d.pack().filter(|p| p.ready).map(|_| view! { <div class="mc-say">"Someone else put this pack together and tested it. Mods you add can clash with it."</div> })}
        {move || { let b = d.bag.get(); if b.is_empty() {
            view! { <div class="mc-say">"Press Add on a mod. Anything it needs comes along by itself."</div> }.into_any()
        } else {
            view! { <h5>{format!("Your basket ({})", b.len())}</h5>{b.into_iter().map(|h| { let h2 = h.clone(); view! { <div class="mc-ln">{row(d, Which::Mod(h.pid.clone()), &h.icon, &h.title, ().into_any())}<button class="ib sm" aria-label=format!("Take {} out", h.title) inner_html=svg("x") on:click=move |_| d.toggle(h2.clone())></button></div> } }).collect_view()} }.into_any()
        } }}
        {move || match plan() {
            Some(Ok(p)) => view! {
                {(!p.along.is_empty()).then(|| view! { <h5>"Comes along"</h5> })}
                {p.along.into_iter().map(|(h, why)| { let sub = view! { <small>{format!("Needed by {why}")}</small> }.into_any(); view! { <div class="mc-ln">{row(d, Which::Mod(h.pid.clone()), &h.icon, &h.title, sub)}</div> } }).collect_view()}
                {p.warn.into_iter().map(|w| view! { <div class="mc-say bad">{w}</div> }).collect_view()}
                {(!p.hand.is_empty()).then(|| view! { <div class="mc-say">{format!("{} can only be downloaded on CurseForge itself, because the author wants that. Phoenix opens the page, you press Download, and Phoenix puts the file in the pack.", names(&p.hand))}</div> })}
                <div class="mc-say">{format!("{} to download. A save point is made first, so you can go back.", size(p.size))}</div> }.into_any(),
            Some(Err(e)) => view! { <div class="mc-say bad">{e}</div> }.into_any(),
            None if d.bag.with(|b| !b.is_empty()) => view! { <p>"Looking what they need…"</p> }.into_any(),
            None => ().into_any(),
        }}</div>
        <div class="mc-ft"><button class="act" disabled=move || d.job.with(|j| j.is_some()) || !matches!(plan(), Some(Ok(_))) on:click=go>{move || match plan() { Some(Ok(p)) => { let n = p.picked.len() + p.along.len(); if n == 1 { "Install 1 mod".into() } else { format!("Install {n} mods") } } _ => "Install".into() }}</button></div>
    </aside> }
}
fn names(l: &[String]) -> String {
    match l { [] => String::new(), [a] => a.clone(), [a, b] => format!("{a} and {b}"), [a, b, r @ ..] => format!("{a}, {b} and {} more", r.len()) }
}
/// Another pack without going back to all of them.
#[component]
fn Swap() -> impl IntoView {
    let d = desk();
    let l = Memo::new(move |_| d.data.with(|x| x.as_ref().map(|x| x.packs.iter().map(|p| (p.id.clone(), p.name.clone())).collect::<Vec<_>>()).unwrap_or_default()));
    let at = Memo::new(move |_| d.pack().map(|p| p.id).unwrap_or_default());
    move || (l.with(|l| l.len()) > 1).then(|| view! { <Choose label="Pack" items=l at=at pick=Callback::new(move |id| { d.told.set(Default::default()); d.at.set(id) }) /> })
}

// ---- inside

#[component]
fn Inside() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let q = RwSignal::new(String::new());
    let fresh = Memo::new(move |_| d.mods.with(|l| l.iter().filter(|m| m.new.is_some() && m.on).map(|m| m.file.clone()).collect::<Vec<_>>()));
    let one = move |m: Mod, l: &[Mod]| {
        let i = l.iter().position(|x| *x == m).unwrap_or(0);
        let on = m.on;
        // what else a switch would change, told before it is pressed
        let with: Vec<String> = chain(l, i, !on).into_iter().skip(1).map(|j| l[j].title.clone()).collect();
        let hint = match with.len() { 0 => String::new(), n if n < 4 => format!("Also switches {}: {}", if on { "off" } else { "on" }, with.join(", ")), n => format!("Also switches {} {n} other mods", if on { "off" } else { "on" }) };
        let w = if m.pid.is_empty() { Which::File(m.at.clone(), m.file.clone()) } else { Which::Mod(m.pid.clone()) };
        let from = if m.pid.starts_with("cf:") || (m.pid.is_empty() && m.cf > 0) { ", from CurseForge" } else if m.pid.is_empty() && m.seen { ", not found online" } else { "" };
        let sub = view! { <em>{m.desc.clone()}</em><small>{m.new.as_ref().map(|n| view! { <b class="mc-new">{format!("Update ready: {}", n.1)}</b> })}{format!("{}{}{from}", size(m.size), if m.beta { ", test version" } else { "" })}</small> }.into_any();
        let (at, file, t) = (m.at.clone(), m.file.clone(), m.title.clone());
        let flip = move |_| {
            let extra = with.clone();
            ask::<Vec<Mod>>(c, "craft_switch", json!({ "id": d.id(), "at": at, "file": file, "on": !on }), move |l| {
                d.mods.set(l);
                if let Some(x) = extra.first() {
                    c.say(&format!("{}{} switched {} too", x, if extra.len() > 1 { format!(" and {} more", extra.len() - 1) } else { String::new() }, if on { "off" } else { "on" }))
                }
            })
        };
        view! { <div class="mc-m" class:off=!on>{row(d, w, &m.icon, &m.title, sub)}<button class="sw" role="switch" aria-checked=on.to_string() aria-label=format!("{t} on") title=hint on:click=flip><i></i></button></div> }
    };
    let shown = move || {
        let l = d.mods.get();
        let word = q.get().to_lowercase();
        let fits = |m: &&Mod| word.is_empty() || m.title.to_lowercase().contains(&word) || m.desc.to_lowercase().contains(&word) || m.file.to_lowercase().contains(&word);
        let needs: HashSet<&str> = l.iter().filter(|m| m.on).flat_map(|m| m.needs.iter().map(|n| n.as_str())).collect();
        let wants: HashSet<&str> = l.iter().filter(|m| m.on).flat_map(|m| m.wants.iter().map(|n| n.as_str())).collect();
        let needed = |m: &Mod| !m.picked && (needs.iter().any(|n| m.is(n)) || wants.contains(m.mid.as_str()));
        let mut parts: Vec<(&str, Vec<Mod>)> = vec![];
        let mut put = |t: &'static str, f: &dyn Fn(&Mod) -> bool| { let x: Vec<Mod> = l.iter().filter(|m| f(m)).filter(fits).cloned().collect(); if !x.is_empty() { parts.push((t, x)) } };
        put("Update ready", &|m| m.new.is_some() && m.at == "mods");
        put("Mods", &|m| m.new.is_none() && m.at == "mods" && !needed(m));
        put("Here because another mod needs them", &|m| m.new.is_none() && m.at == "mods" && needed(m));
        put("Texture packs", &|m| m.at == "resourcepacks");
        put("Shaders", &|m| m.at == "shaderpacks");
        if parts.is_empty() {
            return view! { <p>{if l.is_empty() { "Nothing in here yet." } else { "Nothing here has that in its name." }}</p> }.into_any();
        }
        parts.into_iter().map(|(t, x)| { let n = x.len(); view! { <h5>{format!("{t} ({n})")}</h5>{x.into_iter().map(|m| one(m, &l)).collect_view()} } }).collect_view().into_any()
    };
    let update = move |_| { let f = fresh.get_untracked(); tell(c, d, "craft_update", json!({ "id": d.id(), "files": f }), || {}) };
    view! {
        <div class="mc-s mc-list"><div class="mc-q"><label class="qse"><span class="ico" inner_html=svg("find")></span><input type="search" placeholder="Search in this pack" aria-label="Search in this pack" spellcheck="false" on:input=move |e| q.set(event_target_value(&e)) /></label><small>{move || if d.looking.get() { "Looking these files up…".into() } else { d.mods.with(|l| match l.len() { 0 => String::new(), n => format!("{n} files, {}", size(l.iter().map(|m| m.size).sum())) }) }}</small></div>{shown}</div>
        <div class="mc-ft"><button class="act" disabled=move || fresh.with(|f| f.is_empty()) || d.job.with(|j| j.is_some()) on:click=update>{move || match fresh.with(|f| f.len()) { 0 if d.looking.get() => "Looking for updates…".into(), 0 => "No updates".into(), 1 => "Update 1 mod".to_string(), n => format!("Update {n} mods") }}</button><button class="btn" on:click=move |_| d.go(FIND)>"Add mods"</button></div>
    }
}
#[component]
fn Side() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let sure = RwSignal::new(0i64);
    let ram = move || d.data.with(|x| x.as_ref().map(|x| x.ram).unwrap_or(16));
    let pack = Memo::new(move |_| d.pack());
    let tune = move |p: Pack| just(c, "craft_tune", json!({ "id": p.id, "name": p.name, "mem": p.mem, "java": p.java, "args": p.args }));
    let set = move |f: &dyn Fn(&mut Pack)| if let Some(mut p) = pack.get_untracked() { f(&mut p); tune(p) };
    view! { <aside class="mc-p mc-paper"><div class="mc-s">
        <h5 class="b">{move || pack.get().map(|p| p.name)}</h5><p>{move || pack.get().map(|p| format!("{}. Played: {}. Only mods made for this version fit.", p.kind(), played(&p)))}</p><Swap />
        {move || pack.get().filter(|p| p.ready).map(|_| view! { <div class="mc-say">"Someone else put this pack together and tested it as a whole. Updating single mods can break it."</div> })}
        {move || Some(d.told.get()).filter(|t| !t.0.is_empty()).map(|(t, bad)| view! { <div class="mc-say" class:bad=bad>{t}</div> })}
        <h5>"Java and memory"</h5>
        <div class="mc-mem"><span>"Memory"</span><div class="stp" role="group" aria-label="Memory"><button aria-label="Less memory" inner_html=svg("chevL") on:click=move |_| set(&|p| p.mem = p.mem.saturating_sub(1).max(2))></button><b aria-live="polite">{move || pack.get().map(|p| format!("{} GB of {}", p.mem, ram()))}</b><button aria-label="More memory" inner_html=svg("chevR") on:click=move |_| set(&|p| p.mem = (p.mem + 1).min(ram_most(untrack(ram))))></button></div></div>
        <div class="mc-jv"><span>"Java"</span><JavaPick at=Signal::derive(move || pack.get().map(|p| p.java).unwrap_or_default()) auto="As in Settings" set=Callback::new(move |v: String| set(&|p| p.java = v.clone())) /></div>
        <div class="mc-jv"><span>"Java options"</span><JavaWords at=Signal::derive(move || pack.get().map(|p| p.args).unwrap_or_default()) hint="As in Settings" set=Callback::new(move |v: String| set(&|p| p.args = v.clone())) /></div>
        <p>"These count from the next start. "<button class="lk" on:click=move |_| c.open(Panel::Settings)>"Settings for all packs"</button></p>
        <h5>"Go back in time"</h5>
        {move || { let l = d.points.get(); if l.is_empty() { view! { <p>"Before every install, update and removal Phoenix makes a save point. They show up here."</p> }.into_any() } else {
            view! { <div class="mc-hist">{l.into_iter().map(|p| { let at = p.at; view! { <div><b>{p.why}</b><small>{format!("{}, {} mods", ago(at), p.mods)}</small>
                {move || if sure.get() == at { view! { <span class="mc-r"><button class="btn" on:click=move |_| { sure.set(0); tell(c, d, "craft_back", json!({ "id": d.id(), "at": at }), move || load_mods(d, d.id())) }>"Yes, go back"</button><button class="lk" on:click=move |_| sure.set(0)>"Stay"</button></span> }.into_any() } else { view! { <button class="lk" disabled=move || d.job.with(|j| j.is_some()) on:click=move |_| sure.set(at)>"Go back to this"</button> }.into_any() }}</div> } }).collect_view()}</div>
                <div class="mc-say">"Going back changes mods and settings. Your worlds stay as they are, and are copied first."</div> }.into_any() } }}
        <h5>"This pack"</h5>
        <label class="mc-sel"><span>"Name"</span><input maxlength="60" spellcheck="false" prop:value=move || pack.get().map(|p| p.name).unwrap_or_default() on:change=move |e| { let v = event_target_value(&e); set(&|p| p.name = v.clone()) } /></label>
        <div class="mc-r"><button class="btn" on:click=move |_| just(c, "craft_folder", json!({ "id": d.id() }))>"Open its folder"</button><Off /></div><Bye />
    </div></aside> }
}
/// Which Java to use: the fitting one, one that is on this PC, or a file. Empty stands for the first.
#[component]
fn JavaPick(at: Signal<String>, auto: &'static str, set: Callback<String>) -> impl IntoView {
    let c = ctx();
    let at = Memo::new(move |_| at.get());
    let there = RwSignal::new(Vec::<(String, String)>::new());
    ask::<Vec<(String, String)>>(c, "craft_javas", json!({}), move |l| { let _ = there.try_set(l); });
    let all = move || {
        let now = at.get();
        let mut l = there.get();
        if !now.is_empty() && !l.iter().any(|x| x.0 == now) {
            l.push((now.clone(), now.clone()));
        }
        l.insert(0, (String::new(), auto.into()));
        l.into_iter().map(|(p, n)| { let on = p == now; view! { <option value=p.clone() title=p selected=on>{n}</option> } }).collect_view()
    };
    let file = move |_| ask(c, "craft_java", json!({}), move |f: Option<String>| if let Some(f) = f { set.run(f) });
    view! { <div class="gd-n"><select aria-label="Java" title=move || at.get() on:change=move |e| set.run(event_target_value(&e))>{all}</select>
        <button class="btn" on:click=file>"Pick a file"</button></div> }
}
/// Java options as text. What Java wouldn't take isn't saved.
#[component]
fn JavaWords(at: Signal<String>, hint: &'static str, set: Callback<String>) -> impl IntoView {
    let c = ctx();
    let at = Memo::new(move |_| at.get());
    view! { <div class="gd-n"><input maxlength="2000" spellcheck="false" autocomplete="off" aria-label="Java options" placeholder=hint prop:value=move || at.get() on:change=move |e| {
        let v = event_target_value(&e).trim().to_string();
        match bad_args(&v) { Some(t) => c.fail(&t), None => set.run(v) }
    } /></div> }
}
/// Minecraft's part of the settings.
#[component]
pub fn Tuning() -> impl IntoView {
    let c = ctx();
    let s = Memo::new(move |_| c.snap.with(|s| s.settings.clone()));
    let ram = move || c.snap.with(|s| s.pc.ram_gb);
    let step = move |by: i32| { let most = ram_most(untrack(ram)) as i32; c.tune(|s| s.mc_mem = match s.mc_mem as i32 + by { 1 if by > 0 => 2, n if n < 2 => 0, n => n.min(most) as u32 }) };
    view! {
        <div class="row"><div><b>"Memory for new packs"</b><small>"How much RAM the game may use. Packs you already have keep their own, which you change in Look inside."</small></div>
            <div class="stp" role="group" aria-label="Memory for new packs"><button aria-label="Less memory" inner_html=svg("chevL") on:click=move |_| step(-1)></button><b aria-live="polite">{move || match s.with(|s| s.mc_mem) { 0 => "Automatic".to_string(), n => format!("{n} GB of {}", ram()) }}</b><button aria-label="More memory" inner_html=svg("chevR") on:click=move |_| step(1)></button></div></div>
        <div class="row col"><div><b>"Java"</b><small>"Automatic takes the one each version of the game was made for, and gets it when it's missing"</small></div>
            <JavaPick at=Signal::derive(move || s.with(|s| s.mc_java.clone())) auto="Automatic" set=Callback::new(move |v: String| c.tune(|s| s.mc_java = v.clone())) /></div>
        <div class="row col"><div><b>"Java options"</b><small>"For packs without their own. They come after Phoenix's, so yours win."</small></div>
            <JavaWords at=Signal::derive(move || s.with(|s| s.mc_args.clone())) hint="Such as -Xms4G" set=Callback::new(move |v: String| c.tune(|s| s.mc_args = v.clone())) /></div>
        {move || (c.panel.get() != Panel::Craft).then(|| view! { <div class="row"><div><b>"Your packs"</b><small>"Play them, add mods, or get new ones"</small></div><button class="btn" on:click=move |_| c.open(Panel::Craft)><span class="ico" inner_html=svg("mc")></span>"Open packs"</button></div> })}
    }
}
/// Windows and the browser need some too.
fn ram_most(ram: u32) -> u32 {
    ram.saturating_sub(4).clamp(2, 32)
}

// ---- what is in a finished pack

/// How much is in it, what has to be downloaded by hand, and all of its mods.
#[component]
fn Contents(pid: String) -> impl IntoView {
    let d = desk();
    let got = RwSignal::new(None::<Result<Within, String>>);
    let (q, all) = (RwSignal::new(String::new()), RwSignal::new(false));
    // the page is made anew when another version is wanted
    let (mc, loader) = d.want.get_untracked();
    leptos::task::spawn_local(async move {
        let r = api::call::<Within>("craft_within", json!({ "pid": pid, "mc": mc, "loader": loader })).await;
        let _ = got.try_set(Some(r));
    });
    let line = move |h: Held| {
        let what = [match h.at.as_str() { "resourcepacks" => "Texture pack", "shaderpacks" => "Shader", _ => "" }, if h.hand { "By hand, on CurseForge" } else { "" }, if h.off { "Switched off at first" } else { "" }].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        let sub = (!what.is_empty()).then(|| view! { <small>{what}</small> }).into_any();
        if h.hit.pid.is_empty() {
            let t = h.hit.title;
            view! { <div class="mc-ln"><div class="mc-op">{icon("", &t)}<span><b>{t}</b>{sub}</span></div></div> }.into_any()
        } else {
            view! { <div class="mc-ln">{row(d, Which::Mod(h.hit.pid.clone()), &h.hit.icon, &h.hit.title, sub)}</div> }.into_any()
        }
    };
    const FEW: usize = 10;
    move || match got.get() {
        None => view! { <h5>"What's inside"</h5><p>"Looking inside the pack…"</p> }.into_any(),
        Some(Err(e)) => view! { <h5>"What's inside"</h5><div class="mc-say">{e}</div> }.into_any(),
        Some(Ok(w)) => {
            let (hand, gone) = (w.hand(), w.gone);
            let facts = [("Mods", commas(w.count("mods") as u64)), ("Texture packs", commas(w.count("resourcepacks") as u64)), ("Shaders", commas(w.count("shaderpacks") as u64)), ("To download", size(w.size)), ("By hand", if hand == 0 { "None".into() } else { commas(hand as u64) })];
            let mine: Vec<Held> = w.list.iter().filter(|h| h.hand).cloned().collect();
            let list = StoredValue::new(w.list);
            let n = list.with_value(|l| l.len());
            let shown = Memo::new(move |_| {
                let q = q.get().trim().to_lowercase();
                list.with_value(|l| l.iter().filter(|h| q.is_empty() || h.hit.title.to_lowercase().contains(&q)).cloned().collect::<Vec<_>>())
            });
            view! {
                <h5>"What's inside"</h5>
                <dl class="f3">{facts.into_iter().filter(|(k, v)| v != "0" || *k == "Mods").map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl>
                {(gone > 0).then(|| view! { <div class="mc-say">{if gone == 1 { "CurseForge doesn't have one of its files any more, so the pack comes without it.".to_string() } else { format!("CurseForge doesn't have {gone} of its files any more, so the pack comes without them.") }}</div> })}
                {(hand > 0).then(|| view! { <h5>{format!("By hand ({hand})")}</h5><p>"Their authors only allow downloads on CurseForge itself, and Modrinth doesn't have the same files. When the rest is there, Phoenix opens each page. You press Download, and Phoenix puts the file in the pack."</p>{mine.into_iter().map(line).collect_view()} })}
                <h5>{format!("Mod list ({n})")}</h5>
                {(n > FEW).then(|| view! { <label class="qse"><span class="ico" inner_html=svg("find")></span><input type="search" placeholder="Search in this pack" aria-label="Search in this pack" spellcheck="false" on:input=move |e| q.set(event_target_value(&e)) /></label> })}
                {move || { let l = shown.get(); let k = l.len(); let few = !all.get() && k > FEW;
                    view! { {l.into_iter().take(if few { FEW } else { k }).map(line).collect_view()}
                        {(k == 0).then(|| view! { <p>{if n == 0 { "This pack has no mods." } else { "Nothing in this pack is called that." }}</p> })}
                        {(few || all.get() && k > FEW).then(|| view! { <button class="btn wide" on:click=move |_| all.update(|x| *x = !*x)>{if few { format!("Show all {k}") } else { "Show fewer".into() }}</button> })} } }}
            }.into_any()
        }
    }
}

// ---- a page about one mod

#[component]
fn About(which: Memo<Option<Which>>) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let got = RwSignal::new(None::<Result<About, String>>);
    let turn = StoredValue::new(0u32);
    Effect::new(move |_| {
        let n = turn.try_update_value(|t| { *t += 1; *t }).unwrap_or(0);
        got.set(None);
        let Some(w) = which.get() else { return };
        // a finished pack's page is about the version that Get it would bring
        let (mc, loader) = if matches!(w, Which::Ready(_)) { d.want.get() } else { Default::default() };
        leptos::task::spawn_local(async move {
            let r = match &w {
                Which::Mod(p) => api::call::<About>("craft_about", json!({ "id": if d.view.get_untracked() == NEW { String::new() } else { d.id() }, "pid": p, "mc": [], "loader": "" })).await,
                Which::Ready(p) => api::call("craft_about", json!({ "id": "", "pid": p, "mc": mc, "loader": loader })).await,
                Which::File(at, f) => api::call("craft_about_file", json!({ "id": d.id(), "at": at, "file": f })).await,
            };
            if turn.try_get_value() == Some(n) {
                got.set(Some(r))
            }
        })
    });
    // a mod opened from a finished pack's list has nothing to do with the player's own pack
    let mine = Memo::new(move |_| which.get().filter(|_| d.view.get() != NEW).and_then(|w| d.mods.with(|l| l.iter().find(|m| match &w { Which::Mod(p) => m.is(p), Which::File(a, f) => m.at == *a && m.file == *f, _ => false }).cloned())));
    let web = move |u: String| just(c, "open_url", json!({ "url": u }));
    let drop_it = RwSignal::new(false);
    Effect::new(move |_| { which.track(); drop_it.set(false) });
    // what can be done with it: switch, update and remove when it is here, otherwise add
    let act = move |h: Hit, fits: bool| match (which.get_untracked(), mine.get()) {
        (Some(Which::Ready(_)), _) => ready(c, d, h),
        (_, Some(m)) => {
            let (m1, m2) = (m.clone(), m.clone());
            let on = m.on;
            view! { {m.new.clone().map(|n| view! { <button class="btn on" disabled=move || d.job.with(|j| j.is_some()) on:click=move |_| tell(c, d, "craft_update", json!({ "id": d.id(), "files": [m1.file] }), || {})>{format!("Update to {}", n.1)}</button> })}
                <button class="lk" on:click=move |_| drop_it.update(|x| *x = !*x)>"Remove"</button><button class="sw" role="switch" aria-checked=on.to_string() aria-label=format!("{} on", m.title) on:click=move |_| flip(c, d, json!({ "id": d.id(), "at": m2.at, "file": m2.file, "on": !on }))><i></i></button> }.into_any()
        }
        _ if d.view.get_untracked() == NEW => ().into_any(),
        _ if fits => add(c, d, h),
        _ => view! { <span class="mc-mut">"Nothing for this pack's version"</span> }.into_any(),
    };
    let asked = move || mine.get().filter(|_| drop_it.get()).map(|m| {
        let l = d.mods.get();
        let n = l.iter().position(|x| x.at == m.at && x.file == m.file).map(|i| chain(&l, i, false).len() - 1).unwrap_or(0);
        let (at, file) = (m.at.clone(), m.file.clone());
        let out = move |_| {
            let at_file = matches!(which.get_untracked(), Some(Which::File(..)));
            ask::<Vec<Mod>>(c, "craft_drop", json!({ "id": d.id(), "at": at, "file": file }), move |l| {
                d.mods.set(l);
                drop_it.set(false);
                if at_file {
                    d.back();
                }
                c.say("It's out. You can go back on the right.")
            })
        };
        view! { <div class="mc-say bad">{match n { 0 => "Take it out of the pack? The save point keeps it.".into(), 1 => "Take it out? One other mod needs it and gets switched off.".to_string(), n => format!("Take it out? {n} other mods need it and get switched off.") }}<div class="mc-r"><button class="btn" on:click=out>"Take it out"</button><button class="lk" on:click=move |_| drop_it.set(false)>"Keep it"</button></div></div> }
    });
    let mini = move |h: Hit| {
        let there = d.mods.with(|l| l.iter().any(|m| m.is(&h.pid)));
        let sub = view! { <small>{if there { "In your pack" } else { "Not in your pack" }}</small> }.into_any();
        view! { <div class="mc-ln">{row(d, Which::Mod(h.pid.clone()), &h.icon, &h.title, sub)}</div> }
    };
    Effect::new(move |_| { which.track(); d.big.set(None) });
    // `n` of the pictures come before the ones in the text
    let body = move |l: Vec<Block>, all: StoredValue<Vec<String>>, mut n: usize| l.into_iter().map(|b| {
        if b.kind == "img" {
            let i = n;
            n += 1;
            return view! { <button class="mc-pic" aria-label="Show this picture large" on:click=move |_| d.big.set(Some((all.get_value(), i)))><img alt="" loading="lazy" draggable="false" src=b.runs.first().map(|r| r.link.clone()).unwrap_or_default() /></button> }.into_any();
        }
        let runs = b.runs.into_iter().map(|r| match (r.link.is_empty(), r.bold) {
            (false, _) => view! { <button class="mc-a" title=r.link.clone() on:click=move |_| web(r.link.clone())>{r.text}</button> }.into_any(),
            (_, true) => view! { <b>{r.text}</b> }.into_any(),
            _ => r.text.into_any(),
        }).collect_view();
        match b.kind.as_str() { "h" => view! { <h4>{runs}</h4> }.into_any(), "h3" => view! { <h6>{runs}</h6> }.into_any(), "li" => view! { <p class="li">{runs}</p> }.into_any(), "code" => view! { <pre>{runs}</pre> }.into_any(), _ => view! { <p>{runs}</p> }.into_any() }
    }).collect_view();
    view! { {move || which.with(|w| w.is_some()).then(|| view! { <div class="mc-ab">
        {move || match got.get() {
            None => view! { <div class="mc-dh"><button class="btn" on:click=move |_| { d.back(); }>"Back"</button></div><div class="mc-s"><p>"One moment…"</p></div> }.into_any(),
            Some(Err(e)) => view! { <div class="mc-dh"><button class="btn" on:click=move |_| { d.back(); }>"Back"</button></div><div class="mc-s"><div class="mc-say bad">{e}</div></div> }.into_any(),
            Some(Ok(a)) => {
                let h = a.hit.clone();
                let fits = a.fits;
                let n = a.pics.len();
                let all = StoredValue::new(a.pics.iter().map(|p| p.1.clone()).chain(a.body.iter().filter(|b| b.kind == "img").map(|b| b.runs.first().map(|r| r.link.clone()).unwrap_or_default())).collect::<Vec<_>>());
                let by = move || { let me = mine.get(); d.mods.with(|l| me.iter().flat_map(|me| l.iter().filter(|m| m.uses(me))).take(12).cloned().collect::<Vec<_>>()) };
                let cf = mine.get_untracked().map(|m| m.cf).filter(|n| *n > 0 && h.pid.is_empty());
                view! {
                    <div class="mc-dh"><button class="btn" on:click=move |_| { d.back(); }>"Back"</button>{icon(&h.icon, &h.title)}<div><h3>{h.title.clone()}</h3><small class="mc-by">{(!h.pid.is_empty()).then(|| sites(&h))}<span>{if h.downloads > 0 { format!("{} downloads", many(h.downloads)) } else if h.by.is_empty() { "Read from the file itself".into() } else { format!("By {}", h.by) }}</span></small></div>{move || act(h.clone(), fits)}</div>
                    <div class="mc-s">{asked}
                        <p class="mc-wh">{a.hit.desc.clone()}</p>
                        {(!a.pics.is_empty()).then(|| view! { <div class="mc-pics">{a.pics.into_iter().enumerate().map(|(i, p)| view! { <button aria-label=format!("Show picture {} of {n} large", i + 1) on:click=move |_| d.big.set(Some((all.get_value(), i)))><img alt="" loading="lazy" draggable="false" src=p.0 /></button> }).collect_view()}</div> })}
                        <h5>"At a glance"</h5><dl class="f3">{a.facts.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl>
                        {match which.get_untracked() { Some(Which::Ready(p)) => Some(view! { <Contents pid=p /> }), _ => None }}
                        {(!a.needs.is_empty()).then(|| view! { <h5>"Needs"</h5>{a.needs.into_iter().map(mini).collect_view()} })}
                        {move || Some(by()).filter(|l| !l.is_empty()).map(|l| view! { <h5>"Used in your pack by"</h5>{l.into_iter().map(|m| { let w = if m.pid.is_empty() { Which::File(m.at.clone(), m.file.clone()) } else { Which::Mod(m.pid.clone()) }; view! { <div class="mc-ln">{row(d, w, &m.icon, &m.title, ().into_any())}</div> } }).collect_view()} })}
                        {(!a.body.is_empty()).then(|| view! { <h5>"In the author's words"</h5><div class="mc-body">{body(a.body, all, n)}</div> })}
                        {(!a.versions.is_empty()).then(|| view! { <h5>"Versions"</h5><div class="mc-vs">{a.versions.into_iter().map(|(n, at, k)| view! { <span>{if k == "release" { n } else { format!("{n} ({k})") }}</span><span>{ago(at)}</span> }).collect_view()}</div> })}
                        <div class="mc-r">{cf.map(|n| view! { <button class="btn" title="Opens the page. Download a file there and Phoenix puts it in this pack" on:click=move |_| just(c, "craft_wait", json!({ "id": d.id(), "url": format!("https://www.curseforge.com/projects/{n}") }))>"Get another version by hand"</button> })}{a.links.into_iter().map(|(n, u)| view! { <button class="lk" title=u.clone() on:click=move |_| web(u.clone())>{n}</button> }).collect_view()}</div>
                    </div> }.into_any()
            }
        }}</div> })} }
}

/// A picture over the whole window. A click beside its buttons closes it.
#[component]
fn Large() -> impl IntoView {
    let d = desk();
    let at = Memo::new(move |_| d.big.with(|b| b.as_ref().and_then(|(l, i)| Some((l.get(*i)?.clone(), *i, l.len())))).unwrap_or_default());
    let url = Memo::new(move |_| at.with(|a| a.0.clone()));
    // nothing yet, there, or not to be had
    let state = RwSignal::new(0u8);
    Effect::new(move |_| { url.track(); state.set(0) });
    let shut = NodeRef::<leptos::html::Button>::new();
    let was = StoredValue::new_local(document().active_element().and_then(|e| e.dyn_into::<HtmlElement>().ok()));
    Effect::new(move |_| if let Some(b) = shut.get() { let _ = b.focus(); });
    on_cleanup(move || { was.try_with_value(|w| if let Some(w) = w { let _ = w.focus(); }); });
    let step = move |by: isize| move |e: web_sys::MouseEvent| { e.stop_propagation(); d.turn_to(by) };
    view! { <div class="mc-big" role="dialog" aria-modal="true" aria-label="Large picture" on:click=move |_| d.big.set(None)>
        {move || match state.get() { 0 => Some("One moment…"), 2 => Some("This picture couldn't be loaded."), _ => None }.map(|t| view! { <p role="status">{t}</p> })}
        // made anew for each one, so the last isn't there while the next one loads
        {move || { let u = url.get(); (!u.is_empty()).then(|| view! { <img alt="" draggable="false" src=u class:on=move || state.get() == 1 on:load=move |_| state.set(1) on:error=move |_| state.set(2) /> }) }}
        <button node_ref=shut class="ib" aria-label="Close" title="Close" inner_html=svg("x") on:click=move |e| { e.stop_propagation(); d.big.set(None) }></button>
        {move || (at.with(|a| a.2) > 1).then(|| view! { <button class="ib l" aria-label="Picture before" title="Picture before" inner_html=svg("chevL") on:click=step(-1)></button><button class="ib r" aria-label="Next picture" title="Next picture" inner_html=svg("chevR") on:click=step(1)></button>
            <small aria-live="polite">{move || at.with(|a| format!("{} of {}", a.1 + 1, a.2))}</small> })}
    </div> }
}

// ---- new packs

fn ready(c: Ctx, d: Desk, h: Hit) -> AnyView {
    let t = h.title.clone();
    view! { <button class="btn mc-add" aria-label=format!("Get {t}") disabled=move || d.job.with(|j| j.is_some()) on:click=move |_| { let (mc, loader) = d.want.get_untracked(); made(c, d, "craft_pack", json!({ "pid": h.pid, "mc": mc, "loader": loader })) }>"Get it"</button> }.into_any()
}
fn made(c: Ctx, d: Desk, cmd: &'static str, a: Value) {
    ask::<Got>(c, cmd, a, move |g| {
        let p = g.pack;
        c.say(&format!("{} is ready", p.name));
        d.at.set(p.id);
        load(d);
        d.go(if p.ready { PACKS } else { FIND });
        // what is still missing is said where the pack is shown
        d.told.set((g.note, false));
    })
}
/// The picture on the slot of a kind of pack.
fn slot(k: &str) -> &'static str {
    match k {
        "adventure" => "Adventure", "technology" => "gear", "magic" => "wand", "quests" => "book", "combat" => "Action RPG", "challenging" => "Roguelike", "lightweight" => "feather",
        "kitchen-sink" => "chest", "multiplayer" => "pals", "expert" => "trophy", "skyblock" => "island", "horror" => "Horror", "vanilla" => "Strategy", "sci-fi" => "rocket",
        "exploration" => "map", "mini-game" => "Casual", "map-based" => "flag", "ftb" => "star", _ => "Survival",
    }
}
/// "1.21.4" belongs to "1.21".
fn family(v: &str) -> String {
    v.split('.').take(2).collect::<Vec<_>>().join(".")
}
/// Versions of Minecraft in their families, the newest first.
fn families(l: &[String]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = vec![];
    for v in l {
        let f = family(v);
        match out.iter_mut().find(|x| x.0 == f) { Some(x) => x.1.push(v.clone()), None => out.push((f, vec![v.clone()])) }
    }
    out
}
/// A press on a family: all of it, or none when all of it was chosen.
fn press(at: &mut Vec<String>, all: &[String]) {
    let full = all.iter().all(|v| at.contains(v));
    at.retain(|v| !all.contains(v));
    if !full {
        at.extend(all.iter().cloned());
    }
}
/// Picks versions of Minecraft: a family first, and its exact versions below. With `many` as many as wanted.
#[component]
fn Versions(#[prop(into)] all: Signal<Vec<String>>, #[prop(into)] at: Signal<Vec<String>>, set: Callback<Vec<String>>, many: bool) -> impl IntoView {
    const FEW: usize = 9;
    let (open, more) = (RwSignal::new(String::new()), RwSignal::new(false));
    let fams = Memo::new(move |_| all.with(|l| families(l)));
    // the family whose versions are shown: the last one pressed, as long as some of it is chosen
    let shown = Memo::new(move |_| at.with(|a| { let o = open.get(); if a.iter().any(|v| family(v) == o) { Some(o) } else { a.last().map(|v| family(v)) } }));
    let one = move |(f, l): (String, Vec<String>)| {
        let l = StoredValue::new(l);
        let n = Memo::new(move |_| at.with(|a| l.with_value(|l| l.iter().filter(|v| a.contains(v)).count())));
        let f2 = f.clone();
        let state = move || match n.get() { 0 => "false", n if n == l.with_value(|l| l.len()) || !many => "true", _ => "mixed" };
        view! { <button aria-pressed=state on:click=move |_| {
            open.set(f2.clone());
            if many { let mut a = at.get_untracked(); l.with_value(|l| press(&mut a, l)); set.run(a) } else if n.get_untracked() == 0 { set.run(l.with_value(|l| l[..1].to_vec())) }
        }>{f}</button> }
    };
    view! { <div class="nf-v" role="group" aria-label="Minecraft version">{move || { let l = fams.get(); let k = l.len(); let few = !more.get();
            // a chosen one is never hidden
            let a = at.get_untracked();
            view! { {l.into_iter().enumerate().filter(|(i, x)| !few || *i < FEW || x.1.iter().any(|v| a.contains(v))).map(|x| one(x.1)).collect_view()}
                {(k > FEW).then(|| view! { <button class="nf-old" on:click=move |_| more.update(|m| *m = !*m)>{if few { "Older versions" } else { "Fewer versions" }}</button> })} } }}</div>
        {move || shown.get().and_then(|f| fams.with(|l| l.iter().find(|x| x.0 == f && x.1.len() > 1).cloned())).map(|(f, l)| view! { <div class="nf-ex" role="group" aria-label=format!("Exact versions of {f}")>{l.into_iter().map(|v| { let (v1, v2) = (v.clone(), v.clone()); view! { <button aria-pressed=move || at.with(|a| a.contains(&v1)).to_string() on:click=move |_| {
            open.set(family(&v2));
            set.run(if many { let mut a = at.get_untracked(); press(&mut a, std::slice::from_ref(&v2)); a } else { vec![v2.clone()] })
        }>{v}</button> } }).collect_view()}</div> })} }
}
/// What is on the left: a title, and a way to take back what was chosen.
fn shelf(title: &'static str, note: &'static str, on: impl Fn() -> bool + Send + Sync + 'static, clear: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    view! { <div class="nf-sh"><h4>{title}</h4>{move || if on() { view! { <button class="lk" aria-label=format!("Clear {title}") on:click=move |_| clear()>"Clear"</button> }.into_any() } else { view! { <small>{note}</small> }.into_any() }}</div> }
}
const LOADERS: [&str; 4] = ["NeoForge", "Forge", "Fabric", "Quilt"];

#[component]
fn New(which: Memo<Option<Which>>) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let empty = RwSignal::new(false);
    let all = RwSignal::new(Vec::<String>::new());
    ask::<Vec<String>>(c, "craft_versions", json!({}), move |l| { all.set(l); });
    let curse = Memo::new(move |_| d.data.with(|x| x.as_ref().is_some_and(|x| x.curse)));
    let (site_, feel) = (RwSignal::new("cf".to_string()), RwSignal::new(Vec::<String>::new()));
    // without a CurseForge key there is only the other one
    let src = Memo::new(move |_| if curse.get() { site_.get() } else { "mr".into() });
    view! { <div class="nf" class:read=move || which.with(|w| w.is_some())>
        <div class="nf-top">
            <div class="nf-way" role="group" aria-label="How to start">
                <button aria-pressed=move || (!empty.get()).to_string() on:click=move |_| { empty.set(false); d.trail.set(vec![]) }>"Ready packs"</button>
                <button aria-pressed=move || empty.get().to_string() on:click=move |_| { empty.set(true); d.trail.set(vec![]) }>"Empty pack"</button>
                <button disabled=move || d.job.with(|j| j.is_some()) title="A pack from Modrinth or CurseForge that is already on this PC" on:click=move |_| made(c, d, "craft_file", json!({}))><span class="ico" inner_html=svg("folder")></span>"Open a file"</button>
            </div>
            {move || (curse.get() && !empty.get()).then(|| view! { <div class="nf-si" role="group" aria-label="Where to look">{[("cf", "CurseForge"), ("mr", "Modrinth")].map(|(k, n)| view! { <button class:mccf=k == "cf" aria-pressed=move || src.with(|x| x == k).to_string() on:click=move |_| { d.trail.set(vec![]); site_.set(k.into()) }>{n}</button> }).collect_view()}</div> })}
            <div class="nf-home"><span title=move || d.data.with(|x| x.as_ref().map(|x| format!("Packs go to {}", x.home)))>{move || d.data.with(|x| x.as_ref().map(|x| format!("{} free for packs", size(x.free))))}</span><button class="lk" on:click=move |_| just(c, "craft_home", json!({}))>"Change folder"</button></div>
        </div>
        {move || if empty.get() { view! { <Blank all=all /> }.into_any() } else { view! { <Browse all=all src=src feel=feel which=which /> }.into_any() }}
    </div> }
}
#[component]
fn Browse(all: RwSignal<Vec<String>>, src: Memo<String>, feel: RwSignal<Vec<String>>, which: Memo<Option<Which>>) -> impl IntoView {
    let d = desk();
    let cf = Signal::derive(move || src.with(|s| s == "cf"));
    let cat = kinds(&FEELS, feel, cf);
    let mcs = Signal::derive(move || d.want.get().0);
    let loader = Memo::new(move |_| d.want.get().1);
    // what is chosen, each with a way to take it out. A whole family is one of them
    let chosen = Memo::new(move |_| {
        let at = mcs.get();
        let mut l: Vec<(u8, String, String)> = vec![];
        for (f, vs) in all.with(|l| families(l)) {
            if vs.len() > 1 && vs.iter().all(|v| at.contains(v)) {
                l.push((0, f.clone(), format!("All {f}")))
            } else {
                l.extend(vs.into_iter().filter(|v| at.contains(v)).map(|v| (1, v.clone(), v)))
            }
        }
        l.extend(Some(loader.get()).filter(|x| !x.is_empty()).map(|x| (2, x.clone(), x)));
        l.extend(cat.get().into_iter().map(|k| { let n = FEELS.iter().find(|x| x.0 == k).map(|x| x.1.to_string()).unwrap_or_default(); (3, k, n) }));
        l
    });
    let out = move |(k, x): (u8, String)| match k {
        0 => d.want.update(|w| w.0.retain(|v| family(v) != x)),
        1 => d.want.update(|w| w.0.retain(|v| *v != x)),
        2 => d.want.update(|w| w.1.clear()),
        _ => feel.update(|f| f.retain(|v| *v != x)),
    };
    view! { <div class="nf-b">
        <aside class="nf-rail" aria-label="Filters" class:gone=move || which.with(|w| w.is_some())>
            {shelf("Minecraft", "Any version", move || mcs.with(|m| !m.is_empty()), move || d.want.update(|w| w.0.clear()))}
            <Versions all=all at=mcs many=true set=Callback::new(move |v| d.want.update(|w| w.0 = v)) />
            {shelf("Loader", "Any loader", move || loader.with(|l| !l.is_empty()), move || d.want.update(|w| w.1.clear()))}
            <div class="nf-l" role="group" aria-label="Loader">{LOADERS.map(|l| view! { <button style=format!("--h:{}", hue(l)) aria-pressed=move || loader.with(|x| x == l).to_string() on:click=move |_| d.want.update(|w| w.1 = if w.1 == l { String::new() } else { l.into() })><i></i>{l}</button> }).collect_view()}</div>
            {shelf("Kind of pack", "Pick several", move || cat.with(|x| !x.is_empty()), move || feel.set(vec![]))}
            <div class="nf-k" role="group" aria-label="Kind of pack">{move || FEELS.iter().filter(|k| !k.2 || cf.get()).map(|(k, n, _)| view! { <button aria-pressed=move || cat.with(|x| x.iter().any(|x| x == k)).to_string() on:click=move |_| feel.update(|x| if let Some(i) = x.iter().position(|x| x == k) { x.remove(i); } else { x.push(k.to_string()) })><span class="ico" inner_html=svg(slot(k))></span>{*n}</button> }).collect_view()}</div>
        </aside>
        <div class="nf-m mc-p"><div class="mc-in" class:gone=move || which.with(|w| w.is_some())>
            <Search kind=Signal::derive(|| "modpack".to_string()) src=src cat=cat hint="Search ready packs" act=ready>
                {move || Some(chosen.get()).filter(|l| !l.is_empty()).map(|l| { let n = l.len(); view! { {l.into_iter().map(|(k, x, n)| view! { <button class="nf-to" aria-label=format!("Take out {n}") on:click=move |_| out((k, x.clone()))>{n.clone()}<span class="ico" inner_html=svg("x")></span></button> }).collect_view()}
                    {(n > 1).then(|| view! { <button class="lk" on:click=move |_| { d.want.set(Default::default()); feel.set(vec![]) }>"Clear all"</button> })} } })}
            </Search>
        </div><About which=which /></div>
    </div> }
}
/// A pack with nothing in it yet: a version, a loader and a name.
#[component]
fn Blank(all: RwSignal<Vec<String>>) -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let counts = RwSignal::new(HashMap::<String, Vec<Count>>::new());
    let (at, own, name) = (RwSignal::new(String::new()), RwSignal::new(None::<String>), RwSignal::new(String::new()));
    let sum = |x: &Count| x.mr.unwrap_or(0) + x.cf.unwrap_or(0);
    Effect::new(move |_| all.with(|l| if at.with_untracked(|a| a.is_empty()) {
        if let Some(v) = l.iter().find(|v| *v == "1.21.1").or(l.first()) { at.set(v.clone()) }
    }));
    Effect::new(move |_| {
        let v = at.get();
        if v.is_empty() || counts.with_untracked(|x| x.contains_key(&v)) {
            return;
        }
        ask::<Vec<Count>>(c, "craft_counts", json!({ "mc": v, "quick": true }), move |l| {
            // the real numbers take a few seconds more
            if l.iter().any(|x| x.rough) {
                let v = v.clone();
                ask::<Vec<Count>>(c, "craft_counts", json!({ "mc": v, "quick": false }), move |l| counts.update(|x| drop(x.insert(v, l))));
            }
            counts.update(|x| drop(x.insert(v, l)))
        });
    });
    let here = Memo::new(move |_| at.with(|v| counts.with(|x| x.get(v).cloned())));
    // the loader with the most mods is a good first guess
    let loader = Memo::new(move |_| own.get().unwrap_or_else(|| here.with(|l| l.iter().flatten().max_by_key(|x| sum(x)).filter(|x| sum(x) > 0).map(|x| x.loader.clone()).unwrap_or_default())));
    let most = Memo::new(move |_| here.with(|l| l.iter().flatten().flat_map(|x| [x.mr, x.cf]).flatten().max().unwrap_or(1)).max(1));
    let line = move |n: &'static str, k: Option<u64>, rough: bool, cf: bool| k.map(|k| view! { <span class="nf-n" class:mccf=cf><small>{n}</small><i><i style:width=format!("{:.1}%", (k as f64 / most.get() as f64 * 100.0).max(1.0))></i></i><em>{cf_count(k, rough)}</em></span> });
    view! { <div class="nf-b">
        <aside class="nf-rail" aria-label="Minecraft version">
            <div class="nf-sh"><h4>"Minecraft"</h4><small>{move || at.get()}</small></div>
            <Versions all=all at=Signal::derive(move || Some(at.get()).filter(|a| !a.is_empty()).into_iter().collect()) many=false set=Callback::new(move |v: Vec<String>| if let Some(v) = v.into_iter().next() { at.set(v) }) />
            <div class="nf-sh"><h4>"Often used"</h4></div>
            <div class="nf-ex" role="group" aria-label="Often used versions">{move || all.with(|l| { let mut v: Vec<String> = ["1.21.1", "1.20.1", "1.19.2", "1.18.2", "1.12.2"].into_iter().filter(|v| l.iter().any(|x| x == v)).map(String::from).collect(); if let Some(n) = l.first().filter(|n| !v.contains(n)) { v.insert(0, n.clone()) } v }).into_iter().map(|v| { let (a, b) = (v.clone(), v.clone()); view! { <button aria-pressed=move || at.with(|x| *x == a).to_string() on:click=move |_| at.set(b.clone())>{v}</button> } }).collect_view()}</div>
        </aside>
        <div class="nf-m mc-p"><div class="nf-bl">
            <h4>{move || format!("Loader for {}", at.get())}</h4><p>"The loader runs your mods, and a mod only works with the loader it was made for. The numbers show how many mods each one has."</p>
            <div class="nf-ld" role="group" aria-label="Loader">{move || match here.get() {
                None => LOADERS.iter().map(|_| view! { <i class="nf-ghost"></i> }).collect_view().into_any(),
                Some(l) => l.into_iter().filter(|x| x.mr != Some(0) || x.cf.is_some_and(|n| n > 0)).map(|x| { let (a, b) = (x.loader.clone(), x.loader.clone()); view! { <button style=format!("--h:{}", hue(&x.loader)) aria-pressed=move || loader.with(|l| *l == a).to_string() on:click=move |_| own.set(Some(b.clone()))><b>{x.loader.clone()}</b>
                    {line("CurseForge", x.cf, x.rough, true)}{line("Modrinth", x.mr, false, false)}{(x.mr.is_none() && x.cf.is_none()).then(|| view! { <small>"The mods couldn't be counted right now"</small> })}</button> } }).collect_view().into_any(),
            }}
                <button style="--h:#7fd88f" aria-pressed=move || (here.with(|h| h.is_some()) && loader.with(|l| l.is_empty())).to_string() on:click=move |_| own.set(Some(String::new()))><b>"No mods"</b><small>"Plain Minecraft. Texture packs still work."</small></button></div>
        </div>
        <form class="nf-mk" on:submit=move |e| { e.prevent_default(); let (v, l) = (at.get_untracked(), loader.get_untracked()); if !v.is_empty() && d.job.with_untracked(|j| j.is_none()) { made(c, d, "craft_new", json!({ "name": name.get_untracked(), "mc": v, "loader": l })) } }>
            <label><span>"Name"</span><input maxlength="60" spellcheck="false" placeholder="New pack" on:input=move |e| name.set(event_target_value(&e)) /></label>
            <span class="nf-sum">{move || format!("Minecraft {}, {}", at.get(), loader.with(|l| if l.is_empty() { "no mods".to_string() } else { l.clone() }))}</span>
            <button class="act" disabled=move || at.with(|a| a.is_empty()) || here.with(|h| h.is_none()) && own.with(|o| o.is_none()) || d.job.with(|j| j.is_some())>"Make the pack"</button>
        </form></div>
    </div> }
}
/// Where packs go.
#[component]
fn Home() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    view! { <h5>"Where packs go"</h5><p class="mc-path">{move || d.data.with(|x| x.as_ref().map(|x| format!("{}, {} free", x.home, size(x.free))))}</p><button class="lk" on:click=move |_| just(c, "craft_home", json!({}))>"Pick another folder"</button> }
}
#[component]
fn Prism() -> impl IntoView {
    let (c, d) = (ctx(), desk());
    let off = RwSignal::new(HashSet::<String>::new());
    let l = Memo::new(move |_| d.data.with(|x| x.as_ref().map(|x| x.prism.clone()).unwrap_or_default()));
    let want = Memo::new(move |_| off.with(|o| l.with(|l| l.iter().filter(|f| !o.contains(&f.pack.id)).cloned().collect::<Vec<_>>())));
    let sum = move || want.with(|w| w.iter().map(|f| f.size).sum::<u64>());
    let go = move |_| {
        let ids: Vec<String> = want.with_untracked(|w| w.iter().map(|f| f.pack.id.clone()).collect());
        tell(c, d, "craft_copy", json!({ "ids": ids }), move || { load(d); d.go(PACKS) })
    };
    view! { <div class="mc-b"><div class="mc-p"><div class="mc-s mc-list"><h5>"Packs in Prism"</h5>
        {move || l.get().into_iter().map(|f| { let p = f.pack.clone(); let (a, b) = (p.id.clone(), p.id.clone()); let t = p.name.clone(); view! { <div class="mc-m"><div class="mc-op flat">{face(&p)}<span><b>{p.name.clone()}</b><small>{format!("{}, {} mods, {}{}", played(&p), p.mods, p.kind(), if f.size > 0 { format!(", {}", size(f.size)) } else { String::new() })}</small></span></div><button class="sw" role="switch" aria-label=format!("Copy {t}") aria-checked=move || (!off.with(|o| o.contains(&a))).to_string() on:click=move |_| off.update(|o| if !o.remove(&b) { o.insert(b.clone()); })><i></i></button></div> } }).collect_view()}</div></div>
        <aside class="mc-p mc-paper"><div class="mc-s"><h5 class="b">"Copy them to Phoenix"</h5><p>"Mods, settings, worlds, pictures and hours come along. The packs in Prism aren't changed, and Phoenix never looks at the accounts there."</p>
            <dl><div><dt>"Packs"</dt><dd>{move || want.with(|w| w.len())}</dd></div><div><dt>"Size"</dt><dd>{move || if sum() > 0 { size(sum()) } else { "Counting…".into() }}</dd></div></dl><Home />
            {move || Some(d.told.get()).filter(|t| !t.0.is_empty()).map(|(t, bad)| view! { <div class="mc-say" class:bad=bad>{t}</div> })}</div>
            <div class="mc-ft"><button class="act" disabled=move || want.with(|w| w.is_empty()) || d.job.with(|j| j.is_some()) on:click=go>{move || match want.with(|w| w.len()) { 1 => "Copy 1 pack".into(), n => format!("Copy {n} packs") }}</button></div></aside></div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_site_sorts_its_own_way() {
        let has = |s: &str, k: &str| sorts(s).iter().any(|x| x.0 == k);
        assert!(has("cf", "featured") && has("cf", "popular") && !has("cf", "follows") && has("mr", "follows") && !has("mr", "popular"));
        assert!(sorts("").len() == 4 && sorts("cf")[0].0 == "relevance");
        assert_eq!([cf_count(10_000, true), cf_count(39_347, true), cf_count(15_210, false)], ["10,000+", "about 39,000", "15,210"]);
    }
    #[test]
    fn a_press_on_a_family_takes_all_of_it() {
        let l: Vec<String> = ["1.21.1", "1.21", "1.20.1", "1.20", "1.7.10"].map(String::from).to_vec();
        let f = families(&l);
        assert_eq!(f.iter().map(|x| (x.0.as_str(), x.1.len())).collect::<Vec<_>>(), [("1.21", 2), ("1.20", 2), ("1.7", 1)]);
        let mut at = vec!["1.20.1".to_string(), "1.7.10".into()];
        // some of it was chosen, so the rest joins
        press(&mut at, &f[1].1);
        assert_eq!(at, ["1.7.10", "1.20.1", "1.20"]);
        press(&mut at, &f[1].1);
        assert_eq!(at, ["1.7.10"]);
        // every kind has a picture of its own
        let icons: HashSet<&str> = FEELS.iter().map(|k| slot(k.0)).collect();
        assert_eq!(icons.len(), FEELS.len());
    }
    #[test]
    fn packs_on_the_tree_keep_apart() {
        for n in 1..=15 {
            let l: Vec<Pack> = (0..n).map(|i| Pack { loader: ["NeoForge", "Forge", "Fabric"][i % 3].into(), ..Default::default() }).collect();
            let (at, mid) = ring(&l);
            assert_eq!(mid.len(), n.min(3));
            for i in 0..n {
                assert!(at[i].0 > 5.0 && at[i].0 < 95.0 && at[i].1 > 5.0 && at[i].1 < 95.0);
                for j in 0..i {
                    // the stage is about 900 by 640
                    let (dx, dy) = ((at[i].0 - at[j].0) * 9.0, (at[i].1 - at[j].1) * 6.4);
                    assert!(dx.hypot(dy) > 95.0, "{n}: {i} and {j}, {}", dx.hypot(dy));
                }
            }
        }
    }
}

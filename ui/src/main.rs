mod alive;
mod anim;
mod api;
mod atlas;
mod cal;
mod craft;
mod card;
mod edge;
mod edit;
mod extras;
mod focus;
mod friends;
mod gone;
mod join;
mod kin;
mod layout;
mod mood;
mod pad;
mod panels;
mod parts;
mod pc;
mod plus;
mod quest;
mod shelf;
mod sky;
mod tree;
mod util;

use leptos::prelude::*;
use shared::*;
use std::time::Duration;
use util::*;
use wasm_bindgen::JsCast;

#[derive(Clone, PartialEq, Debug)]
pub enum Panel {
    None,
    Search,
    Study,
    Settings,
    Calendar,
    Friends,
    Edit,
    Character,
    Library,
    /// Minecraft packs and mods
    Craft,
    /// Adding a game, or matching the one with this id
    Add(Option<String>),
}

/// Everything the pages share.
#[derive(Clone, Copy)]
pub struct Ctx {
    pub snap: RwSignal<Snapshot>,
    pub now: RwSignal<Option<Now>>,
    pub sel: RwSignal<String>,
    pub panel: RwSignal<Panel>,
    /// The settings lie over the page that is open, which stays as it is
    pub over: RwSignal<bool>,
    /// The game that is about to go into the tracker, while Phoenix asks how
    pub join: RwSignal<Option<String>>,
    pub fly: RwSignal<Option<String>>,
    /// What the search box should start with
    pub find: RwSignal<String>,
    pub pins: RwSignal<Vec<String>>,
    pub boom: RwSignal<Option<String>>,
    pub starting: RwSignal<Option<String>>,
    pub toast: RwSignal<Option<(String, bool, u32)>>,
    /// Edits that aren't saved, the question about them, and where to go after it
    pub dirty: RwSignal<bool>,
    pub ask: RwSignal<bool>,
    pub next: RwSignal<Panel>,
    /// What the tracker said about games already looked at
    pub pages: StoredValue<std::collections::HashMap<String, Page>>,
    /// The big screen is open
    pub atlas: RwSignal<bool>,
    /// The on-screen keyboard is open
    pub vk: RwSignal<bool>,
    /// The album, once it was looked at
    pub shots: RwSignal<Vec<Shot>>,
    /// The pictures being leafed through, and which one fills the window
    pub pic: RwSignal<Option<(Vec<Shot>, usize)>>,
    /// Logos or icons that are ready
    pub marks: RwSignal<Marks>,
    /// Counts up when the branch picker should open
    pub lane: RwSignal<u32>,
    /// Steam friends, and what they play
    pub friends: RwSignal<Friends>,
}
pub fn ctx() -> Ctx {
    use_context().expect("no context")
}
/// Makes a text field hand over what was typed into it.
pub fn leave_field() {
    if let Some(a) = document().active_element().and_then(|a| a.dyn_into::<web_sys::HtmlElement>().ok()) {
        let _ = a.blur();
    }
}

impl Ctx {
    pub fn new() -> Self {
        Ctx {
            snap: RwSignal::new(Default::default()),
            now: RwSignal::new(None),
            sel: RwSignal::new(String::new()),
            panel: RwSignal::new(Panel::None),
            over: RwSignal::new(false),
            join: RwSignal::new(None),
            fly: RwSignal::new(None),
            find: RwSignal::new(String::new()),
            pins: RwSignal::new(vec![]),
            boom: RwSignal::new(None),
            starting: RwSignal::new(None),
            toast: RwSignal::new(None),
            dirty: RwSignal::new(false),
            ask: RwSignal::new(false),
            next: RwSignal::new(Panel::None),
            pages: StoredValue::new(Default::default()),
            atlas: RwSignal::new(false),
            vk: RwSignal::new(false),
            shots: RwSignal::new(vec![]),
            pic: RwSignal::new(None),
            marks: RwSignal::new(Default::default()),
            friends: RwSignal::new(Default::default()),
            lane: RwSignal::new(0),
        }
    }
    fn note(&self, t: &str, bad: bool) {
        let n = self.toast.with_untracked(|t| t.as_ref().map(|t| t.2 + 1).unwrap_or(1));
        self.toast.set(Some((t.into(), bad, n)));
        let me = *self;
        set_timeout(move || if me.toast.with_untracked(|t| t.as_ref().is_some_and(|t| t.2 == n)) { me.toast.set(None) }, Duration::from_millis(if bad { 6000 } else { 3000 }));
    }
    pub fn say(&self, t: &str) {
        self.note(t, false)
    }
    pub fn fail(&self, t: &str) {
        self.note(t, true)
    }
    /// Goes to a page, but asks first when edits would be lost.
    pub fn open(&self, p: Panel) {
        if p == Panel::Settings && self.covers() {
            if self.panel.get_untracked() == Panel::Craft {
                panels::turn_to(panels::CRAFT);
            }
            return self.over.set(true);
        }
        if self.over.get_untracked() {
            self.over.set(false);
            // closing takes away the settings and nothing else
            if p == Panel::None {
                return;
            }
        }
        if self.panel.get_untracked() != Panel::Edit {
            return self.panel.set(p);
        }
        // the field that is still being typed in counts too
        leave_field();
        let c = *self;
        set_timeout(
            move || {
                if c.dirty.get_untracked() {
                    c.next.set(p);
                    return c.ask.set(true);
                }
                c.panel.set(p)
            },
            Duration::ZERO,
        );
    }
    /// Whether settings go on top of what is open. The Quest Log and Atlas have a page of their own for them, except over the packs.
    fn covers(&self) -> bool {
        match self.panel.get_untracked() {
            Panel::Craft => true,
            Panel::None | Panel::Settings | Panel::Search => false,
            _ => matches!(untrack(|| self.look()), "tree" | "focus"),
        }
    }
    /// Changes a setting and saves it.
    pub fn tune(&self, f: impl Fn(&mut Settings)) {
        #[derive(serde::Serialize)]
        struct A {
            s: Settings,
        }
        let mut n = self.snap.with_untracked(|s| s.settings.clone());
        f(&mut n);
        self.snap.update(|x| x.settings = n.clone());
        api::send("set_settings", A { s: n });
    }
    /// The kind of picture that stands for a game, when it has one and the player wants it.
    /// Its outline, by size when the player tries that out
    pub fn form(&self, g: &Game) -> Form {
        form(g, self.snap.with(|s| s.settings.shapes))
    }
    pub fn mark(&self, g: &Game) -> Option<char> {
        let k = self.snap.with(|s| match s.settings.marks { 1 => Some('i'), 2 => Some('l'), _ => None })?;
        self.marks.with(|m| m.kind.starts_with(k) && m.have.contains(&hash(&g.id))).then_some(k)
    }
    /// What is on screen: "tree", "quest", "focus" or "atlas"
    pub fn look(&self) -> &'static str {
        if self.atlas.get() {
            "atlas"
        } else {
            self.snap.with(|s| match s.settings.theme.as_str() {
                "quest" => "quest",
                "focus" => "focus",
                _ => "tree",
            })
        }
    }
    /// Opens or leaves the big screen. Unsaved edits get their question first.
    pub fn sail(&self, on: bool) {
        if self.panel.get_untracked() == Panel::Edit && self.dirty.get_untracked() {
            return self.open(Panel::None);
        }
        self.panel.set(Panel::None);
        self.vk.set(false);
        self.atlas.set(on);
    }
    /// Closes what is open and flies to a game on the tree.
    pub fn show(&self, id: String) {
        self.pins.update(|p| if !p.contains(&id) { p.push(id.clone()) });
        self.sel.set(id.clone());
        // edits that aren't saved keep their page, with the question
        if self.panel.get_untracked() == Panel::Edit {
            self.open(Panel::None);
        }
        self.fly.set(None);
        self.fly.set(Some(id));
        self.panel.set(Panel::None);
    }
    pub fn start(&self, g: Game) {
        // which pack to play is asked there
        if g.src == "Minecraft" {
            return self.open(Panel::Craft);
        }
        if !g.installed && g.src == "Tracker" && g.launch.is_empty() {
            return api::send("open_tracker", api::Id { id: g.id });
        }
        if !g.installed && !matches!(g.src.as_str(), "Steam" | "Tracker") {
            return self.fail("Install it from its own store first.");
        }
        let me = *self;
        me.starting.set(Some(g.id.clone()));
        me.boom.set(Some(g.id.clone()));
        let id = g.id.clone();
        set_timeout(move || me.boom.set(None), Duration::from_millis(1800));
        set_timeout(move || if me.starting.with_untracked(|s| *s == Some(id.clone())) { me.starting.set(None) }, Duration::from_secs(if g.installed { 15 } else { 4 }));
        leptos::task::spawn_local(async move {
            if let Err(e) = api::call::<()>("launch", api::Id { id: g.id }).await {
                me.starting.set(None);
                me.fail(&e);
            }
        });
    }
}

fn load(c: Ctx) {
    leptos::task::spawn_local(async move {
        let Ok(s) = api::call::<Snapshot>("snapshot", api::None_ {}).await else { return };
        anim::set_calm(s.settings.calm || window().match_media("(prefers-reduced-motion: reduce)").ok().flatten().is_some_and(|m| m.matches()));
        if c.now.get_untracked() != s.now {
            c.now.set(s.now.clone());
        }
        thread_local!(static FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(true) });
        let first = FIRST.replace(false) && !edge::here();
        if first && s.settings.sail {
            c.sail(true);
        }
        let gone = c.sel.with_untracked(|id| !s.games.iter().any(|g| g.id == *id));
        if gone {
            if let Some(g) = s.games.iter().filter(|g| g.installed && !g.hidden).max_by_key(|g| g.last) {
                c.sel.set(g.id.clone());
            }
        }
        if c.snap.with_untracked(|o| *o != s) {
            c.snap.set(s);
        }
        if first {
            edge::arrive(c)
        }
    });
}

const LOGO: &str = r##"<svg viewBox="0 0 64 64" aria-hidden="true"><g fill="none" stroke="#f3d27a" stroke-width="5"><path d="M32 47V32L17 17M32 32l15-15"/></g><circle cx="32" cy="47" r="7" fill="#fff"/><circle cx="17" cy="17" r="7" fill="#f0a73a"/><circle cx="47" cy="17" r="7" fill="#7fc8e8"/></svg>"##;

#[derive(serde::Serialize)]
struct Act {
    act: &'static str,
}

/// The Skill Tree's ways to everything else. The other themes have places of their own for these.
#[component]
fn Ways() -> impl IntoView {
    let c = ctx();
    const ALL: [(&str, &str, &str); 6] = [
        ("mc", "Minecraft packs and mods", r#"<path d="M12 3l8 4.500v9L12 21l-8-4.500v-9z"/><path class="w-m" d="M4 7.500l8 4.500 8-4.500M12 12v9"/>"#),
        ("ship", "Atlas, the big screen", r#"<g class="w-s"><path d="M3 14h18l-3 6H6zM12 14V3M12 4c5 1 7 4 7 8h-7M10 6c-3 1-4 3-4 6h4"/></g>"#),
        ("pals", "Friends", r#"<g class="w-a"><circle cx="9" cy="8.500" r="3.200"/><path d="M3 19.500c0-3.600 2.700-6 6-6s6 2.400 6 6"/></g><g class="w-b"><path d="M15.500 5.600a3 3 0 0 1 0 5.800M17.600 14c2.100.8 3.400 2.900 3.400 5.500"/></g>"#),
        ("cal", "Star calendar", r#"<path d="M4 10h16"/><rect x="4" y="5.500" width="16" height="14.500" rx="2.500"/><path class="w-r" d="M8.500 3v4M15.500 3v4"/><path class="w-d" d="M12 12.300l.9 1.900 2 .25-1.500 1.400.4 2-1.800-1-1.800 1 .4-2-1.500-1.400 2-.25z"/>"#),
        ("add", "Add a game", r#"<path d="M12 5v14M5 12h14"/>"#),
        ("gear", "Settings", ""),
    ];
    let page = |k: &str| match k { "pals" => Panel::Friends, "cal" => Panel::Calendar, "add" => Panel::Add(None), "gear" => Panel::Settings, "mc" => Panel::Craft, _ => Panel::None };
    move || (c.look() == "tree").then(|| view! {
        <div class="ways">{ALL.map(|(k, name, pic)| {
            let on = move || match (k, c.panel.get()) { ("gear", _) if c.over.get() => true, ("pals", Panel::Friends) | ("cal", Panel::Calendar) | ("add", Panel::Add(_)) | ("gear", Panel::Settings) | ("mc", Panel::Craft) => true, _ => false };
            view! { <button class=format!("way w-{k}") class:on=on aria-label=name title=if k == "gear" { "Settings, Ctrl ," } else { name }
                on:click=move |_| if k == "ship" { c.sail(true) } else { c.open(if untrack(on) { Panel::None } else { page(k) }) }
                inner_html=if pic.is_empty() { svg("gear") } else { format!(r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{pic}</svg>"#) }></button> }
        }).collect_view()}</div>
    })
}

#[component]
fn Bar() -> impl IntoView {
    let c = ctx();
    let run = Memo::new(move |_| {
        let n = c.now.get()?;
        let t = c.snap.with(|s| s.games.iter().find(|g| g.id == n.id).map(|g| g.title.clone()))?;
        Some((n, t))
    });
    let has = Memo::new(move |_| run.with(|r| r.is_some()));
    let guide = move || run.get().map(|r| r.0.id).filter(|id| c.snap.with(|s| s.games.iter().any(|g| g.id == *id && !g.guide.is_empty())));
    let held = move || run.with(|r| r.as_ref().is_some_and(|r| r.0.state == "held"));
    view! {
        <header class="top" data-tauri-drag-region="">
            <span class="logo" data-tauri-drag-region="" inner_html=LOGO.to_string()></span>
            <b data-tauri-drag-region="">"Phoenix"</b>
            <button class="sbd" on:click=move |_| c.open(Panel::Search)><span class="ico" inner_html=svg("find")></span>"Search your games"<kbd>"Ctrl K"</kbd></button>
            {move || has.get().then(|| view! {
                <button class="play" class:hold=move || run.with(|r| r.as_ref().is_some_and(|r| r.0.state != "on")) on:click=move |_| if let Some((n, _)) = run.get_untracked() { c.sel.set(n.id.clone()); c.fly.set(None); c.fly.set(Some(n.id)) }>
                    <i></i><span>{move || run.get().map(|r| r.1)}</span><b>{move || run.get().map(|r| hms(r.0.secs))}</b><small>{move || run.get().map(|r| match r.0.state.as_str() { "idle" | "held" => "paused", "away" => "waiting", _ => "playing" })}</small>
                </button>
                <button class="hld" aria-label=move || if held() { "Let the clock go on" } else { "Pause the clock" } title=move || if held() { "Let the clock go on" } else { "Pause the clock" } inner_html=move || svg(if held() { "play" } else { "pause" }) on:click=move |_| api::send("hold", api::None_ {})></button>
            })}
            {move || guide().map(|id| view! { <button class="hld" aria-label="Open your guide" title="Open your guide" inner_html=svg("map") on:click=move |_| plus::open_guide(c, id.clone())></button> })}
            <friends::Pill />
            <plus::Fresh />
            <span class="look" class:on=move || c.snap.with(|s| s.scanning)>"Looking for games…"</span>
            <Ways />
            <nav>
                <button aria-label="Minimize" on:click=move |_| api::send("win", Act { act: "min" }) inner_html=svg("minus")></button>
                <button aria-label="Maximize" on:click=move |_| api::send("win", Act { act: "max" }) inner_html=svg("max")></button>
                <button class="cls" aria-label="Close" on:click=move |_| api::send("win", Act { act: "close" }) inner_html=svg("x")></button>
            </nav>
        </header>
    }
}

/// Keys while the settings or a question lie over a page. True when the page under them may not hear one.
fn over_keys(c: Ctx, e: &web_sys::KeyboardEvent) -> bool {
    let asks = c.join.with_untracked(|j| j.is_some());
    if !c.over.get_untracked() && !asks || c.vk.get_untracked() || e.ctrl_key() && !asks || e.key() == "F5" {
        return false;
    }
    let way = match e.key().as_str() { "ArrowLeft" => (-1.0, 0.0), "ArrowRight" => (1.0, 0.0), "ArrowUp" => (0.0, -1.0), "ArrowDown" => (0.0, 1.0), _ => (0.0, 0.0) };
    if e.key() == "Escape" {
        if asks { c.join.set(None) } else { c.open(Panel::None) }
        e.prevent_default()
    } else if !e.is_trusted() {
        // these come from a controller, which presses nothing by itself
        if way != (0.0, 0.0) {
            if let Some(r) = document().query_selector(".ovr .box").ok().flatten() {
                pad::walk(&r, way.0, way.1);
                e.prevent_default()
            }
        } else if e.key() == "Enter" {
            if let Some(b) = document().active_element().and_then(|b| b.dyn_into::<web_sys::HtmlElement>().ok()) {
                b.click()
            }
        }
    }
    e.stop_immediate_propagation();
    true
}

#[component]
fn App() -> impl IntoView {
    let c = Ctx::new();
    provide_context(c);
    let desk = craft::Desk::new();
    provide_context(desk);
    craft::listen(c, desk);
    api::listen("changed", move |_| load(c));
    api::listen("now", move |v| {
        let n: Option<Now> = serde_wasm_bindgen::from_value(v).ok();
        if n.is_some() {
            if c.starting.with_untracked(|s| *s == n.as_ref().map(|n| n.id.clone())) {
                c.starting.set(None);
            }
        }
        c.now.set(n)
    });
    api::listen("goto", move |_| edge::arrive(c));
    api::listen("gone", move |v| if let Some(t) = v.as_string() { c.say(&t) });
    api::listen("ready", move |v| if let Some(t) = v.as_string() { c.say(&t) });
    load(c);

    // changes made on the website show up when you come back to the window
    #[derive(serde::Serialize)]
    struct S {
        now: bool,
    }
    api::send("sync", S { now: false });
    let focus = window_event_listener(leptos::ev::focus, |_| api::send("sync", S { now: false }));
    on_cleanup(move || focus.remove());

    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if extras::keys(c, &e) || over_keys(c, &e) || craft::keys(c, desk, &e) {
            return;
        }
        let k = e.key();
        if c.vk.get_untracked() {
            return;
        }
        if e.ctrl_key() && k.eq_ignore_ascii_case("k") {
            e.prevent_default();
            c.open(if c.panel.get_untracked() == Panel::Search { Panel::None } else { Panel::Search });
        } else if e.ctrl_key() && k == "," {
            c.open(Panel::Settings)
        } else if e.ctrl_key() && k.eq_ignore_ascii_case("e") && !c.sel.with_untracked(|s| s.is_empty()) {
            e.prevent_default();
            c.open(Panel::Edit)
        } else if k == "Escape" && c.panel.get_untracked() != Panel::None {
            e.stop_immediate_propagation();
            c.open(Panel::None)
        } else if k == "F5" || (e.ctrl_key() && k.eq_ignore_ascii_case("r")) {
            // reloading the page makes no sense in an app, so look for games instead
            e.prevent_default();
            api::send("rescan", api::None_ {});
        }
    });
    on_cleanup(move || keys.remove());
    let menu = window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default());
    on_cleanup(move || menu.remove());

    // drifting stars and the like stop a few seconds after the last touch, so an open window costs next to nothing
    let rest = RwSignal::new(false);
    let touched = StoredValue::new(anim::clock());
    let wake = move || {
        touched.set_value(anim::clock());
        if rest.get_untracked() {
            rest.set(false)
        }
    };
    let (a, b, d) = (window_event_listener(leptos::ev::pointermove, move |_| wake()), window_event_listener(leptos::ev::keydown, move |_| wake()), window_event_listener(leptos::ev::wheel, move |_| wake()));
    on_cleanup(move || {
        a.remove();
        b.remove();
        d.remove()
    });
    let _ = set_interval_with_handle(
        move || {
            let quiet = anim::clock() - touched.get_value() > 6000.0 || !document().has_focus().unwrap_or(true);
            if quiet && !rest.get_untracked() {
                rest.set(true)
            }
        },
        Duration::from_secs(2),
    );

    let _ = set_interval_with_handle(
        move || {
            if !rest.get_untracked() {
                anim::ambient()
            }
        },
        Duration::from_millis(anim::TICK as u64),
    );

    let look = Memo::new(move |_| c.look());
    let busy = Memo::new(move |_| match c.panel.get() { Panel::None => false, Panel::Craft => true, Panel::Search => look.get() != "atlas", _ => look.get() == "tree" });
    Effect::new(move |_| if c.panel.get() == Panel::None { c.over.set(false) });
    pad::listen(c);
    extras::follow(c);
    extras::marks(c);
    friends::follow(c, Signal::derive(|| true));
    mood::listen(c);
    // the window follows Atlas to the whole screen and back
    let wide = Memo::new(move |_| c.atlas.get() && c.snap.with(|s| s.settings.wide));
    Effect::new(move |old: Option<bool>| {
        let w = wide.get();
        if old.unwrap_or(false) != w {
            api::send("win", Act { act: if w { "full" } else { "wind" } })
        }
        w
    });
    // the last thing asked for, so a closing window still shows its content
    let add = Memo::new(move |old: Option<&Option<String>>| match c.panel.get() {
        Panel::Add(x) => x,
        _ => old.cloned().flatten(),
    });
    let joins = Memo::new(move |old: Option<&String>| c.join.get().or_else(|| old.cloned()).unwrap_or_default());
    // the Quest Log has its own pages for these, so nothing opens over it but search
    let is = move |p: Panel| Signal::derive(move || c.panel.get() == p && look.get() == "tree");
    let empty = move || c.snap.with(|s| s.games.is_empty());
    view! {
        <div class="app" class:rest=move || rest.get() class:calm=move || c.snap.with(|s| s.settings.calm) data-text=move || c.snap.with(|s| s.settings.text) data-theme=move || look.get() style=move || mood::hue(c)>
            {move || (!wide.get()).then(|| view! { <Bar /> })}
            <main prop:inert=move || c.pic.with(|p| p.is_some())>
                <div class="stage" class:back=move || busy.get() prop:inert=move || busy.get() || c.over.get() || c.join.with(|j| j.is_some())>{move || match look.get() { "atlas" => view! { <atlas::Atlas /> }.into_any(), "quest" => view! { <quest::Quest /> }.into_any(), "focus" => view! { <focus::Focus /> }.into_any(), _ => view! { <tree::Tree /><card::Card /> }.into_any() }}</div>
                {move || empty().then(|| view! { <div class="hello"><h2>{move || if c.snap.with(|s| s.scanning) { "Looking for your games" } else { "No games found yet" }}</h2><p>"Phoenix checks Steam, Epic, Xbox and your own folders."</p>
                    {move || (!c.snap.with(|s| s.scanning)).then(|| view! { <button class="act" on:click=move |_| c.panel.set(Panel::Add(None))>"Add a game"</button> })}</div> })}
                <mood::Scene />
                <div class="veil" class:on=move || busy.get() on:click=move |_| c.open(Panel::None)></div>
                <div class="und" prop:inert=move || c.over.get() || c.join.with(|j| j.is_some())>
                <parts::Layer open=is(Panel::Study) cls="cdx"><card::Study /></parts::Layer>
                <parts::Layer open=is(Panel::Calendar) cls="cdx cax"><cal::Calendar /></parts::Layer>
                <parts::Layer open=is(Panel::Friends) cls="cdx cax"><friends::Page /></parts::Layer>
                <parts::Layer open=is(Panel::Edit) cls="cdx edx"><edit::Edit /></parts::Layer>
                <parts::Layer open=Signal::derive(move || c.panel.get() == Panel::Search && look.get() != "atlas") cls="ovl top0"><panels::Search /></parts::Layer>
                <parts::Layer open=Signal::derive(move || matches!(c.panel.get(), Panel::Add(_)) && look.get() == "tree") cls="ovl"><panels::Add of=add.get_untracked() /></parts::Layer>
                <parts::Layer open=is(Panel::Settings) cls="ovl"><panels::Settings_ /></parts::Layer>
                <craft::Page />
                </div>
                <parts::Layer open=c.over.into() cls="ovl ovr"><div class="ovb" on:click=move |_| c.open(Panel::None)></div><panels::Settings_ /></parts::Layer>
                <parts::Layer open=Signal::derive(move || c.join.with(|j| j.is_some())) cls="ovl ovr"><div class="ovb" on:click=move |_| c.join.set(None)></div>{move || view! { <join::Join id=joins.get() /> }}</parts::Layer>
                <div class="toasts" role="status">{move || c.toast.get().map(|(t, bad, _)| view! { <div class="toast" class:bad=bad>{t}</div> })}</div>
            </main>
            <extras::Viewer />
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    // the same program draws every window
    if let Some(key) = plus::sheet_key() {
        leptos::mount::mount_to_body(move || view! { <plus::Sheet key=key.clone() /> })
    } else if edge::here() {
        leptos::mount::mount_to_body(edge::Edge)
    } else {
        leptos::mount::mount_to_body(App)
    }
}

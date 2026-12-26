//! Search, adding a game, and settings.
use crate::parts::*;
use crate::util::*;
use crate::{api, ctx, Panel};
use leptos::prelude::*;
use shared::*;

#[component]
pub fn Search() -> impl IntoView {
    let c = ctx();
    let q = RwSignal::new(c.find.get_untracked());
    c.find.set(String::new());
    let at = RwSignal::new(0usize);
    let hits = Memo::new(move |_| {
        let t = q.get().to_lowercase();
        let words: Vec<&str> = t.split_whitespace().collect();
        c.snap.with(|s| {
            let mut v: Vec<&Game> = s.games.iter().filter(|g| !g.hidden).filter(|g| { let hay = format!("{} {} {} {}", g.title, g.genre(), g.src, g.progress(now())).to_lowercase(); words.iter().all(|w| hay.contains(w)) }).collect();
            v.sort_by_key(|g| (!g.title.to_lowercase().starts_with(&t), !g.installed, std::cmp::Reverse(g.last)));
            (v.len(), v.into_iter().take(60).cloned().collect::<Vec<_>>())
        })
    });
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(i) = input.get() {
            let _ = i.focus();
        }
    });
    let open = move |id: String| c.show(id);
    let key = move |e: web_sys::KeyboardEvent| {
        let n = hits.with_untracked(|h| h.1.len()).max(1);
        match e.key().as_str() {
            "ArrowDown" => at.update(|a| *a = (*a + 1) % n),
            "ArrowUp" => at.update(|a| *a = (*a + n - 1) % n),
            "Enter" => {
                if let Some(g) = hits.with_untracked(|h| h.1.get(at.get_untracked()).cloned()) {
                    if e.ctrl_key() { c.start(g) } else { open(g.id) }
                }
                return;
            }
            _ => return,
        }
        e.prevent_default();
        if let Ok(Some(r)) = document().query_selector(&format!(".hit:nth-child({})", at.get_untracked() + 1)) {
            r.scroll_into_view_with_bool(false)
        }
    };
    view! {
        <div class="pal" role="dialog" aria-label="Search your games">
            <label class="palq"><span class="ico" inner_html=svg("find")></span>
                <input node_ref=input placeholder="Search your games" spellcheck="false" aria-label="Search your games" prop:value=q.get_untracked() on:keydown=key on:input=move |e| { q.set(event_target_value(&e)); at.set(0) } />
                <small>{move || format!("{} games", hits.with(|h| h.0))}</small></label>
            <div class="hits">
                {move || hits.get().1.into_iter().enumerate().map(|(i, g)| {
                    let id = g.id.clone();
                    let art = g.info.as_ref().map(|i| i.hero.clone()).filter(|h| !h.is_empty());
                    view! {
                        <button class="hit" class:on=move || at.get() == i class:of=!g.installed style=format!("--c:{};--n:{}", color(g.genre()), i.min(10)) on:mousemove=move |_| if at.get_untracked() != i { at.set(i) } on:click=move |_| open(id.clone())>
                            <span class="pic">{art.map(|a| view! { <img src=a alt="" loading="lazy" /> })}</span>
                            <span><b>{g.title.clone()}{crate::join::tag(c, &g)}</b><small>{format!("{}, {}", g.genre(), place(&g).to_lowercase().replace("steam", "Steam").replace("epic", "Epic").replace("xbox", "Xbox"))}</small></span>
                            <em>{hours(g.minutes())}</em>
                        </button>
                    }
                }).collect_view()}
                {move || (hits.with(|h| h.0) == 0).then(|| view! { <div class="none"><p>"No game with that name."</p><button class="btn" on:click=move |_| c.panel.set(Panel::Add(None))><span class="ico" inner_html=svg("add")></span>"Add a game"</button></div> })}
            </div>
            <footer><kbd>"Enter"</kbd>"show it"<kbd>"Ctrl + Enter"</kbd>"start it"<kbd>"Esc"</kbd>"close"</footer>
        </div>
    }
}

#[component]
pub fn Add(#[prop(optional_no_strip)] of: Option<String>) -> impl IntoView {
    let c = ctx();
    let old = of.as_ref().and_then(|id| c.snap.with_untracked(|s| s.games.iter().find(|g| g.id == *id).cloned()));
    let matching = old.is_some();
    let exe = RwSignal::new(String::new());
    let name = RwSignal::new(old.as_ref().map(|g| g.title.clone()).unwrap_or_default());
    let list = RwSignal::new(None::<Result<Vec<(u32, String)>, String>>);
    let pick = RwSignal::new(0u32);
    let busy = RwSignal::new(false);
    let look = move || {
        let t = name.get_untracked();
        if t.trim().is_empty() {
            return;
        }
        list.set(None);
        busy.set(true);
        leptos::task::spawn_local(async move {
            #[derive(serde::Serialize)]
            struct A {
                term: String,
            }
            let r = api::call::<Vec<(u32, String)>>("search", A { term: t }).await;
            let _ = list.try_set(Some(r));
            let _ = busy.try_set(false);
        });
    };
    if matching {
        look()
    }
    let browse = move |_| {
        leptos::task::spawn_local(async move {
            if let Ok(Some((f, dir))) = api::call::<Option<(String, String)>>("pick_exe", api::None_ {}).await {
                let _ = exe.try_set(f);
                let _ = name.try_set(dir);
                look();
            }
        })
    };
    let of = StoredValue::new(of);
    let done = move |_| {
        let (id, title, e, steam_id) = (of.get_value(), name.get_untracked(), exe.get_untracked(), pick.get_untracked());
        busy.set(true);
        leptos::task::spawn_local(async move {
            #[derive(serde::Serialize)]
            struct M {
                id: String,
                #[serde(rename = "steamId")]
                steam_id: u32,
            }
            #[derive(serde::Serialize)]
            struct N {
                title: String,
                exe: String,
                #[serde(rename = "steamId")]
                steam_id: u32,
            }
            let r = match id {
                Some(id) => api::call::<()>("match_game", M { id: id.clone(), steam_id }).await.map(|_| id),
                None => api::call::<String>("add_game", N { title, exe: e, steam_id }).await,
            };
            let _ = busy.try_set(false);
            match r {
                Ok(id) => {
                    c.sel.set(id);
                    c.panel.set(Panel::None);
                    c.say(if matching { "Matched." } else { "Added." });
                }
                Err(e) => c.fail(&e),
            }
        });
    };
    let ready = move || !busy.get() && if matching { pick.get() > 0 } else { !exe.with(|e| e.is_empty()) && !name.with(|n| n.trim().is_empty()) };
    view! {
        <div class="box" role="dialog" aria-label=if matching { "Which game is this?" } else { "Add a game" }>
            <header><h3>{if matching { "Which game is this?" } else { "Add a game" }}</h3><button class="ib" aria-label="Close" on:click=move |_| c.panel.set(Panel::None) inner_html=svg("x")></button></header>
            {(!matching).then(|| view! {
                <button class="drop" class:has=move || exe.with(|e| !e.is_empty()) on:click=browse><span class="ico" inner_html=svg("folder")></span>
                    <span><b>{move || if exe.with(|e| e.is_empty()) { "Pick the game's program" } else { "Program picked" }}</b><small>{move || exe.with(|e| if e.is_empty() { "The .exe file that starts it".into() } else { e.clone() })}</small></span></button>
            })}
            <label class="fld"><span>"Name"</span><input prop:value=move || name.get() spellcheck="false" on:input=move |e| name.set(event_target_value(&e)) on:keydown=move |e| if e.key() == "Enter" { look() } /><button class="btn" on:click=move |_| look()>"Look it up"</button></label>
            <div class="res">
                {move || match list.get() {
                    None if busy.get() => view! { <div class="skel"><i></i><i></i><i></i></div> }.into_any(),
                    None => view! { <p class="tde">"Look the name up to get its art, genre and requirements."</p> }.into_any(),
                    Some(Err(e)) => view! { <p class="tde">{e}</p> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="tde">"Nothing with that name in the Steam store. You can still add it without art."</p> }.into_any(),
                    Some(Ok(l)) => l.into_iter().take(8).enumerate().map(|(n, (id, t))| view! {
                        <button class="opt up" style=format!("--n:{n}") aria-pressed=move || (pick.get() == id).to_string() on:click=move |_| pick.update(|p| *p = if *p == id { 0 } else { id })><i inner_html=svg("check")></i>{t}</button>
                    }).collect_view().into_any(),
                }}
            </div>
            <footer><button class="btn" on:click=move |_| c.panel.set(Panel::None)>"Cancel"</button><button class="act" disabled=move || !ready() on:click=done>{if matching { "Use this game" } else { "Add this game" }}</button></footer>
        </div>
    }
}

const THEMES: [(&str, &str, &str, &str); 3] = [
    ("tree", "Skill Tree", "Every game is a skill you grow", r##"<svg viewBox="0 0 160 84"><rect width="160" height="84" fill="#0d1233"/><g stroke="#4a5590" stroke-width="2" fill="none"><path d="M66 42L36 22M66 42L34 60M66 42L96 20M66 42L98 58"/></g><g stroke-width="2"><circle cx="66" cy="42" r="9" fill="#0d1122" stroke="#fff"/><path d="M36 13l8 5v8l-8 5-8-5v-8z" fill="#f0a73a" stroke="#ffe0a8"/><path d="M34 51l8 5v8l-8 5-8-5v-8z" fill="#141938" stroke="#6a76b4"/><path d="M96 10l10 10-10 10-10-10z" fill="#45cf8b" stroke="#c8ffe4"/><path d="M98 49l8 5v8l-8 5-8-5v-8z" fill="#a98bff" stroke="#e0d5ff"/></g><rect x="118" y="8" width="34" height="68" rx="4" fill="#161c42" stroke="#f0a73a"/><path d="M118 24h34" stroke="#f0a73a"/></svg>"##),
    ("quest", "Quest Log", "Your backlog as an adventure", r##"<svg viewBox="0 0 160 84"><rect width="160" height="84" fill="#120d08"/><path d="M0 14h160" stroke="#f3d27a" stroke-opacity=".5"/><path d="M58 13h22" stroke="#f3d27a" stroke-width="3"/><g fill="#a89c86"><rect x="30" y="6" width="18" height="3"/><rect x="60" y="6" width="18" height="3" fill="#fff"/><rect x="90" y="6" width="18" height="3"/></g><g fill="none" stroke="#f3d27a" stroke-width="1.500"><path d="M12 24l4 4-4 4-4-4z" fill="#f3d27a"/><path d="M12 38l4 4-4 4-4-4zM12 52l4 4-4 4-4-4zM12 66l4 4-4 4-4-4z"/></g><g fill="#d6ccb8"><rect x="21" y="26" width="26" height="3"/><rect x="21" y="40" width="20" height="3"/><rect x="21" y="54" width="28" height="3"/><rect x="21" y="68" width="18" height="3"/></g><rect x="60" y="22" width="92" height="28" fill="#4a3218" stroke="#f3d27a"/><circle cx="72" cy="42" r="6" fill="#c8452e"/><g fill="#a89c86"><rect x="60" y="58" width="60" height="3"/><rect x="60" y="66" width="48" height="3"/></g><rect x="128" y="56" width="24" height="20" fill="none" stroke="#c17bff"/></svg>"##),
    ("focus", "Focus", "One game, nothing else", r##"<svg viewBox="0 0 160 84"><rect width="160" height="84" fill="#07080c"/><path d="M0 0h160v84H0z" fill="#2b4a7a"/><path d="M70 0c10 22 38 30 90 26v58H40c28-20 36-48 30-84z" fill="#d8784a"/><path d="M0 84V40c40 10 70 26 90 44z" fill="#0b1020"/><rect x="14" y="44" width="62" height="7" fill="#fff"/><rect x="14" y="55" width="40" height="7" fill="#fff"/><rect x="14" y="67" width="22" height="8" rx="4" fill="#fff"/><path d="M0 0h13a13 13 0 0 1-13 13zM160 0h-13a13 13 0 0 0 13 13zM160 84h-13a13 13 0 0 1 13-13z" fill="#0b0d12"/><path d="M44 80h72" stroke="#fff" stroke-opacity=".5" stroke-width="1.500"/><path d="M62 77v6" stroke="#fff" stroke-width="2"/></svg>"##),
];
const TABS: [&str; 8] = ["Play clock", "Your games", "Tracker", "Look", "Mood", "Edge strip", "Minecraft", "App"];
/// Which of them is about Minecraft
pub const CRAFT: usize = 6;
// changing the theme rebuilds the settings, so they open where they were
thread_local!(static TAB: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
/// The settings open here next.
pub fn turn_to(n: usize) {
    TAB.set(n)
}

/// Linking this PC to the website, and how syncing is going.
#[component]
fn Tracker() -> impl IntoView {
    #[derive(serde::Serialize)]
    struct S {
        now: bool,
    }
    let c = ctx();
    let l = Memo::new(move |_| c.snap.with(|s| s.link.clone()));
    let state = Memo::new(move |_| l.with(|l| (l.on, l.asking)));
    let bad = move || l.with(|l| (!l.error.is_empty()).then(|| view! { <p class="warn" role="alert">{l.error.clone()}</p> }));
    let when = move || l.with(|l| match now() - l.last {
        _ if l.busy => "Syncing now".to_string(),
        _ if l.last == 0 => "Not synced yet".into(),
        0..=89 => "Synced just now".into(),
        s @ 90..=5399 => format!("Synced {} minutes ago", (s + 30) / 60),
        s if s < 86400 => format!("Synced {} hours ago", (s + 1800) / 3600),
        _ => format!("Synced {}", ago(l.last)),
    });
    move || match state.get() {
        (false, false) => view! {
            <div class="row col"><div><b>"Your games tracker"</b><small>"Scores, notes, progress, favourites and hours stay the same here and on games.lunasail.com. Your browser opens so you can say yes there."</small></div>
                {bad}<div class="line"><button class="act fit" on:click=move |_| api::send("link", api::None_ {})>"Link this PC"</button></div></div>
        }.into_any(),
        (false, true) => view! {
            <div class="row col"><div><b>"Waiting for your browser"</b><small>"Press Link this PC on the page that opened. Phoenix notices by itself."</small></div>
                <div class="skel one"><i></i></div><div class="line"><button class="btn" on:click=move |_| api::send("link_cancel", api::None_ {})>"Cancel"</button></div></div>
        }.into_any(),
        _ => view! {
            <div class="row"><div><b>{when}</b><small>{move || format!("{} games from your tracker. Changes go up a few seconds after you make them.", l.with(|l| l.games))}</small></div>
                <button class="btn" class:spin=move || l.with(|l| l.busy) disabled=move || l.with(|l| l.busy) on:click=move |_| api::send("sync", S { now: true })><span class="ico" inner_html=svg("sync")></span>"Sync now"</button></div>
            {bad}
            <div class="row"><div><b>"Games you haven't tracked"</b><small>"They carry a small blue bookmark. Phoenix never adds one by itself, and always asks you how."</small></div></div>
            <div class="row"><div><b>"Unlink this PC"</b><small>"Syncing stops. Nothing is deleted from your tracker. Games on this PC keep their notes and scores."</small></div><button class="btn" on:click=move |_| api::send("unlink", api::None_ {})>"Unlink"</button></div>
        }.into_any(),
    }
}

#[component]
pub fn Settings_(#[prop(optional)] page: bool) -> impl IntoView {
    let c = ctx();
    let inside = page;
    let tab = RwSignal::new(TAB.get());
    Effect::new(move |_| TAB.set(tab.get()));
    let s = Memo::new(move |_| c.snap.with(|s| s.settings.clone()));
    let set = move |f: &dyn Fn(&mut Settings)| c.tune(f);

    let dirs = RwSignal::new(Vec::<String>::new());
    leptos::task::spawn_local(async move {
        if let Ok(d) = api::call::<Vec<String>>("default_dirs", api::None_ {}).await {
            let _ = dirs.try_set(d);
        }
    });
    let folders = move || s.with(|s| s.dirs.clone()).unwrap_or_else(|| dirs.get());
    let sw = move |l: &'static str, sub: &'static str, get: fn(&Settings) -> bool, put: fn(&mut Settings, bool)| view! { <Switch label=l sub=sub on=Signal::derive(move || s.with(get)) set=Callback::new(move |v| set(&|s| put(s, v))) /> };
    let hidden = move || c.snap.with(|s| s.games.iter().filter(|g| g.hidden).cloned().collect::<Vec<_>>());
    let page = move || match tab.get() {
        0 => view! {
            <div class="row col"><div><b>"Pause the clock after"</b><small>"With no keys, mouse or controller for this long, the quiet time is taken back off. Each game can have its own limit."</small></div>
                <div class="line"><IdlePick at=Signal::derive(move || s.with(|s| s.idle as i32)) set=Callback::new(move |v: i32| set(&|s| s.idle = v.max(0) as u32)) /></div></div>
            {sw("Controller counts as activity", "Any button or stick keeps the clock going", |s| s.pad, |s, v| s.pad = v)}
            {sw("Only count when the game is in front", "The clock waits while you're in another window", |s| s.front, |s, v| s.front = v)}
            <div class="row"><div><b>"Skip short runs"</b><small>"Runs shorter than this aren't saved"</small></div>
                <Seg label="Skip short runs" items=["Keep all", "1 min", "2 min", "5 min"].map(String::from).to_vec() at=Signal::derive(move || [0, 1, 2, 5].iter().position(|m| s.with(|s| s.mini) == *m).unwrap_or(2)) pick=Callback::new(move |i: usize| set(&|s| s.mini = [0, 1, 2, 5][i])) /></div>
            {sw("Performance log", "Keeps the frame rate and the graphics card's temperature of each session, on the game's page", |s| s.perf, |s, v| s.perf = v)}
            <crate::plus::Frames />
        }.into_any(),
        1 => view! {
            {sw("Steam", "Installed games, and hours for everything you've played", |s| s.steam, |s, v| s.steam = v)}
            {sw("Epic Games", "Games the Epic launcher has installed", |s| s.epic, |s, v| s.epic = v)}
            {sw("Xbox", "Games in the Xbox app's folders", |s| s.xbox, |s, v| s.xbox = v)}
            {sw("Look games up online", "Art, news, requirements, descriptions and server status. Only names and numbers of games are sent.", |s| s.online, |s, v| s.online = v)}
            <div class="row col"><div><b>"Your own folders"</b><small>"Every folder inside these is checked for a game"</small></div>
                <div class="dirs">
                    {move || folders().into_iter().map(|d| { let x = d.clone(); view! { <span class="dir"><span class="ico" inner_html=svg("folder")></span>{d}<button class="ib sm" aria-label="Remove folder" inner_html=svg("x") on:click=move |_| { let l: Vec<String> = folders().into_iter().filter(|y| *y != x).collect(); set(&|s| s.dirs = Some(l.clone())) }></button></span> } }).collect_view()}
                    <button class="btn" on:click=move |_| leptos::task::spawn_local(async move {
                        if let Ok(Some(d)) = api::call::<Option<String>>("pick_dir", api::None_ {}).await { let mut l = folders(); if !l.contains(&d) { l.push(d) } set(&|s| s.dirs = Some(l.clone())) }
                    })><span class="ico" inner_html=svg("add")></span>"Add a folder"</button>
                </div></div>
            {sw("Say when a download is done", "A Windows message with a Play button, for Steam and Epic. Small updates stay quiet.", |s| s.ready, |s, v| s.ready = v)}
            {sw("Windows screenshots in the album", "Pictures from Windows and Xbox Game Bar that were taken while a game ran. The files stay where they are.", |s| s.win_shots, |s, v| s.win_shots = v)}
            {move || Some(c.snap.with(|s| s.off_shots)).filter(|n| *n > 0).map(|n| view! { <div class="row"><div><b>"Pictures you took out"</b><small>{if n == 1 { "1 picture isn't in the album".to_string() } else { format!("{n} pictures aren't in the album") }}</small></div><button class="btn" on:click=move |_| api::send("album_reset", api::None_ {})>"Bring them back"</button></div> })}
            <div class="row"><div><b>"Minecraft"</b><small>"Your packs, thousands of mods, and new packs"</small></div><button class="btn" on:click=move |_| c.open(Panel::Craft)><span class="ico" inner_html=svg("mc")></span>"Open packs"</button></div>
            <div class="row"><div><b>"Look for games now"</b><small>"This also runs each time Phoenix starts"</small></div><button class="btn" class:spin=move || c.snap.with(|s| s.scanning) disabled=move || c.snap.with(|s| s.scanning) on:click=move |_| api::send("rescan", api::None_ {})><span class="ico" inner_html=svg("sync")></span>{move || if c.snap.with(|s| s.scanning) { "Looking…" } else { "Look now" }}</button></div>
            {move || { let h = hidden(); (!h.is_empty()).then(|| view! { <div class="row col"><div><b>"Hidden games"</b><small>"Click one to bring it back"</small></div><div class="dirs">{h.into_iter().map(|g| { let id = g.id.clone(); view! { <button class="btn" on:click=move |_| {
                #[derive(serde::Serialize)] struct A { id: String, p: Patch }
                api::send("patch", A { id: id.clone(), p: Patch { hidden: Some(false), ..Default::default() } })
            }>{g.title}</button> } }).collect_view()}</div></div> }) }}
        }.into_any(),
        2 => view! {
            <Tracker />
            {sw("Steam friends", "Shows friends' faces on the games they're playing. Phoenix only asks while you can see it.", |s| s.friends, |s, v| s.friends = v)}
            {move || s.with(|s| s.friends).then(|| view! { <p class="tde">{crate::friends::state(c)}</p> })}
        }.into_any(),
        3 => view! {
            <div class="row col"><div><b>"Theme"</b><small>"The whole app changes, not only its colours"</small></div><div class="thp">{THEMES.map(|(k, t, sub, pic)| view! {
                <button class="th1" aria-pressed=move || s.with(|s| s.theme == k).to_string() on:click=move |_| set(&|s| s.theme = k.into())><span inner_html=pic></span><b>{t}</b><small>{sub}</small></button>
            }).collect_view()}</div></div>
            <div class="row"><div><b>"Game art in the tree"<em class="exp">"Experiment"</em></b><small>"What each game shows there and on the Edge strip. Games without an icon or logo keep their genre sign."</small></div>
                <Seg label="Game art in the tree" items=["Genre signs", "Icons", "Logos"].map(String::from).to_vec() at=Signal::derive(move || s.with(|s| s.marks as usize)) pick=Callback::new(move |i: usize| set(&|s| s.marks = i as u32)) /></div>
            <div class="row"><div><b>"Shapes by size"<em class="exp">"Experiment"</em></b><small>"On the tree and the Edge strip, indie games are round, AA games are diamonds and AAA games are stars. The size comes from your tracker, where Edit changes it. For other games Phoenix guesses."</small></div>
                <button class="sw" role="switch" aria-label="Shapes by size" aria-checked=move || s.with(|s| s.shapes).to_string() on:click=move |_| set(&|s| s.shapes = !s.shapes)><i></i></button></div>
            <div class="row"><div><b>"Games on the tree and in Atlas"</b><small>"Installed games are always there. Every game stays in search."</small></div>
                <Seg label="Games on the tree and in Atlas" items=["Main ones", "My tracker", "Every game"].map(String::from).to_vec() at=Signal::derive(move || s.with(|s| s.crowd.min(2) as usize)) pick=Callback::new(move |i: usize| set(&|s| s.crowd = i as u32)) /></div>
            <div class="row"><div><b>"Atlas, the big screen"</b><small>"A sea chart of your games for the couch, made for a controller"</small></div><button class="btn" on:click=move |_| c.sail(!c.atlas.get_untracked())><span class="ico" inner_html=svg("ship")></span>{move || if c.atlas.get() { "Leave Atlas" } else { "Open Atlas" }}</button></div>
            {sw("Atlas opens with a controller", "Picking up a controller brings it up", |s| s.couch, |s, v| s.couch = v)}
            {sw("Start in Atlas", "Each time Phoenix opens", |s| s.sail, |s, v| s.sail = v)}
            {sw("Atlas fills the screen", "Turn this off to keep it in the window", |s| s.wide, |s, v| s.wide = v)}
            <div class="row"><div><b>"Text size"</b><small>"Changes every page"</small></div><Seg label="Text size" items=["Normal", "Large", "Larger"].map(String::from).to_vec() at=Signal::derive(move || s.with(|s| s.text as usize)) pick=Callback::new(move |i: usize| set(&|s| s.text = i as u32)) /></div>
            {sw("Less motion", "Pages change at once instead of moving", |s| s.calm, |s, v| s.calm = v)}
            {sw("Weeks start on Sunday", "In the calendar", |s| s.sunday, |s, v| s.sunday = v)}
            {sw("Hide games that aren't installed", "They stay in search", |s| s.hide_un, |s, v| s.hide_un = v)}
        }.into_any(),
        4 => view! {
            {sw("Launch scenes", "A short scene while a game starts. It never holds the game up.", |s| s.scenes, |s, v| s.scenes = v)}
            {sw("Game colours", "Phoenix takes on the colour of the last game you played", |s| s.hue, |s, v| s.hue = v)}
            {sw("Living tree", "The Skill Tree changes with the seasons", |s| s.season, |s, v| s.season = v)}
            {sw("Star pictures", "A series you play draws its own stars behind the Skill Tree. They all shine once you have finished it.", |s| s.stars, |s, v| s.stars = v)}
            <div class="row"><div><b>"Sounds"</b><small>"Clicks on the tree, a quill in the Quest Log, waves in Atlas, low ticks in Focus"</small></div>
                <Seg label="Sounds" items=["Off", "Soft", "Louder"].map(String::from).to_vec() at=Signal::derive(move || s.with(|s| s.sounds.min(2) as usize)) pick=Callback::new(move |i: usize| set(&|s| s.sounds = i as u32)) /></div>
            <crate::mood::Place />
        }.into_any(),
        5 => view! {
            {sw("Edge strip", "Your running clock and the games you play most, at the side of the screen, over any program", |s| s.edge, |s, v| s.edge = v)}
            {move || s.with(|s| s.edge).then(|| view! {
                <div class="row"><div><b>"Side"</b><small>"Rest the pointer on the middle of that side to bring it out"</small></div>
                    <Seg label="Side" items=["Left", "Right"].map(String::from).to_vec() at=Signal::derive(move || s.with(|s| !s.edge_left as usize)) pick=Callback::new(move |i: usize| set(&|s| s.edge_left = i == 0)) /></div>
                {sw("Tuck away", "Slides back when you leave it. Turn this off to keep it in view.", |s| s.edge_tuck, |s, v| s.edge_tuck = v)}
                {sw("Play clock on it", "Shows the running game, with a button to pause the clock", |s| s.edge_clock, |s, v| s.edge_clock = v)}
                <div class="row"><div><b>"Have a look"</b><small>"It hides by itself while a game or video fills the screen"</small></div><button class="btn" on:click=move |_| api::send("edge_peek", api::None_ {})>"Show it now"</button></div>
            })}
        }.into_any(),
        CRAFT => view! { <crate::craft::Tuning /> }.into_any(),
        _ => view! {
            <crate::plus::Version />
            {sw("Update by itself", "New versions are fetched quietly and put in place while the window is closed and no game runs", |s| s.update, |s, v| s.update = v)}
            {sw("Keep running when closed", "The play clock needs Phoenix open. Closing the window leaves it by the taskbar clock.", |s| s.tray, |s, v| s.tray = v)}
            {sw("Start with Windows", "Opens quietly, without a window", |s| s.boot, |s, v| s.boot = v)}
            <crate::pc::ThisPc />
            <crate::pc::Upgrades />
        }.into_any(),
    };
    if inside {
        return view! {
            <div class="qset set">
                <nav aria-label="Settings pages">{TABS.iter().enumerate().map(|(i, t)| view! { <button aria-current=move || (tab.get() == i).to_string() on:click=move |_| tab.set(i)><i></i>{*t}</button> }).collect_view()}</nav>
                <div class="pg">{move || view! { <div class="cdi">{page()}</div> }}</div>
            </div>
        }
        .into_any();
    }
    view! {
        <div class="box set" role="dialog" aria-label="Settings">
            <header><h3>"Settings"</h3><button class="ib" aria-label="Close" on:click=move |_| c.open(Panel::None) inner_html=svg("x")></button></header>
            <Seg cls="tabs" label="Settings pages" items=TABS.iter().map(|t| t.to_string()).collect() at=Signal::derive(move || tab.get()) pick=Callback::new(move |i| tab.set(i)) />
            <div class="pg">{move || view! { <div class="cdi">{page()}</div> }}</div>
        </div>
    }
    .into_any()
}

//! The Quest Log: games as quests, in one menu whose pages never open in a box.
use crate::card::*;
use crate::extras::{size, weight, Mypics, Trophies};
use crate::friends::{self, Playing};
use crate::plus::Perf;
use crate::parts::*;
use crate::util::*;
use crate::{cal, ctx, edit, panels, Panel};
use leptos::prelude::*;
use shared::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

const PAGES: [(&str, Panel); 6] = [("Quests", Panel::None), ("Character", Panel::Character), ("Library", Panel::Library), ("Calendar", Panel::Calendar), ("Friends", Panel::Friends), ("Settings", Panel::Settings)];
const GROUPS: [(&str, &str, &str); 6] = [("Main quests", "Main quest", "#f3d27a"), ("Contracts", "Contract", "#86d1a8"), ("Side quests", "Side quest", "#9dbcf6"), ("Completed", "Completed", "#b9a7e8"), ("Not on this PC", "Not on this PC", "#a39a89"), ("Rumours", "Rumour", "#9aa3b2")];
const TABS: [(&str, &str); 7] = [("Quest", "flag"), ("Lore", "book"), ("Chronicle", "clock"), ("Gear", "chip"), ("Merchant", "tag"), ("Rumours", "news"), ("Terms", "gear")];

/// The page of the menu a panel stands for. Search opens over whatever is there.
fn page_of(p: &Panel) -> Option<usize> {
    match p {
        Panel::Search | Panel::Craft => None,
        Panel::Edit => Some(6),
        Panel::Add(_) => Some(7),
        p => Some(PAGES.iter().position(|x| x.1 == *p).unwrap_or(0)),
    }
}
/// The first day a game comes out, if that's still ahead or not known.
pub fn waiting(g: &Game, today: i64) -> bool {
    match g.launches.iter().map(|l| l.day).min() {
        Some(d) => d > today,
        None => g.tbc.is_some(),
    }
}
pub fn group(g: &Game, t: i64) -> usize {
    match g.progress(t) {
        "Finished" => 3,
        "Watching" => 5,
        _ if !g.installed => if waiting(g, t / 86400) && g.minutes() == 0 { 5 } else { 4 },
        "Live" | "Endless" => 1,
        _ if g.live() => 1,
        "Not started" | "Abandoned" => 2,
        _ => 0,
    }
}
/// A quest's reward is worth what the critics say.
fn rarity(critic: u32) -> (&'static str, &'static str) {
    match critic {
        0 => ("Unknown", "#9aa3b2"),
        94.. => ("Legendary", "#ff9d3a"),
        89.. => ("Epic", "#c17bff"),
        82.. => ("Rare", "#5ba8ff"),
        _ => ("Uncommon", "#6fd08a"),
    }
}
fn line(g: &Game, k: usize) -> String {
    let h = hours(g.minutes());
    let on = || g.plats.iter().map(|p| plat(p)).collect::<Vec<_>>().join(", ");
    match k {
        0 | 1 if g.minutes() == 0 => "Not taken on yet".into(),
        0 | 1 => if g.last > 0 { format!("{h}, played {}", ago(g.last)) } else { h },
        2 if g.status == "Abandoned" => "Given up".into(),
        2 => format!("{}, not started", g.genre()),
        3 => if g.minutes() > 0 { format!("Finished in {h}") } else { "Finished".into() },
        4 => {
            let w = if g.src != "Tracker" { format!("Install from {}", g.src) } else if g.plats.is_empty() { "In your tracker".into() } else { format!("On {}", on()) };
            if g.minutes() > 0 { format!("{w}, {h}") } else { w }
        }
        _ => match (g.launches.iter().map(|l| l.day).min(), &g.tbc) {
            (Some(d), _) if d * 86400 > now() => format!("Arrives {}", full_date(d * 86400 + 43200)),
            (_, Some(t)) => t.text.clone(),
            _ => format!("Heard of, {}", on()),
        },
    }
}

/// Objectives live in the note as lines such as "[ ] Beat the boss", so the website shows them too.
pub fn goals(note: &str) -> Vec<(usize, String, bool)> {
    note.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let l = l.trim();
            let (rest, done) = l.strip_prefix("[ ]").map(|r| (r, false)).or_else(|| l.strip_prefix("[x]").or(l.strip_prefix("[X]")).map(|r| (r, true)))?;
            (!rest.trim().is_empty()).then(|| (i, rest.trim().to_string(), done))
        })
        .collect()
}
pub fn flip(note: &str, at: usize) -> String {
    note.lines()
        .enumerate()
        .map(|(i, l)| match (i == at, l.contains("[ ]")) {
            (false, _) => l.to_string(),
            (_, true) => l.replacen("[ ]", "[x]", 1),
            _ => l.replacen("[x]", "[ ]", 1).replacen("[X]", "[ ]", 1),
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn with_goal(note: &str, text: &str) -> String {
    let n = note.trim_end();
    if n.is_empty() { format!("[ ] {text}") } else { format!("{n}\n[ ] {text}") }
}
/// The note without its objectives.
fn plain(note: &str) -> String {
    let g: Vec<usize> = goals(note).into_iter().map(|g| g.0).collect();
    note.lines().enumerate().filter(|(i, _)| !g.contains(i)).map(|x| x.1).collect::<Vec<_>>().join("\n").trim().to_string()
}
fn xp(games: &[Game]) -> u64 {
    games.iter().map(|g| (g.hours() * 10.0) as u64 + if g.status == "Finished" { 250 } else { 0 } + goals(&g.note).iter().filter(|x| x.2).count() as u64 * 50).sum()
}
fn level(xp: u64) -> u64 {
    ((xp as f64).sqrt() / 3.0) as u64
}
fn typing(e: &web_sys::KeyboardEvent) -> bool {
    e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA"))
}

#[component]
pub fn Quest() -> impl IntoView {
    let c = ctx();
    let g = game();
    let page = Memo::new(move |old: Option<&usize>| c.panel.with(page_of).or(old.copied()).unwrap_or(0));
    let dir = StoredValue::new((0usize, ""));
    let banner = RwSignal::new(None::<(&'static str, String, u32)>);
    let cry = move |a: &'static str, b: String| {
        let n = banner.with_untracked(|b| b.as_ref().map(|b| b.2 + 1).unwrap_or(1));
        banner.set(Some((a, b, n)));
        set_timeout(move || if banner.try_with_untracked(|b| b.as_ref().is_some_and(|b| b.2 == n)) == Some(true) { banner.set(None) }, Duration::from_millis(2600));
    };
    Effect::new(move |_| {
        let Some(id) = c.boom.get() else { return };
        if let Some(g) = c.snap.with_untracked(|s| s.games.iter().find(|g| g.id == id).cloned()) {
            cry(if !g.installed { "Fetching the map" } else if g.minutes() > 0 { "Quest continues" } else { "Quest begins" }, g.title)
        }
    });

    // ---- the list
    let q = RwSignal::new(String::new());
    let shut = RwSignal::new(vec![3usize, 4, 5]);
    let quests = Memo::new(move |_| {
        c.snap.with(|s| {
            let t = now();
            let mut v: Vec<Vec<Game>> = vec![vec![]; GROUPS.len()];
            for g in s.games.iter().filter(|g| !g.hidden && (g.installed || !s.settings.hide_un)) {
                v[group(g, t)].push(g.clone());
            }
            let on = |g: &Game| g.progress(t) == "Playing";
            for (k, l) in v.iter_mut().enumerate() {
                if k == 5 {
                    l.sort_by_key(|g| (g.launches.iter().map(|l| l.day).min().or(g.tbc.as_ref().map(|t| t.until)).unwrap_or(i64::MAX), g.title.clone()));
                } else {
                    l.sort_by(|a, b| on(b).cmp(&on(a)).then(b.last.cmp(&a.last)).then(b.minutes().cmp(&a.minutes())).then(a.title.cmp(&b.title)));
                }
            }
            v
        })
    });
    // what the list shows right now, in order
    let rows = Memo::new(move |_| {
        let t = q.get().trim().to_lowercase();
        let words: Vec<&str> = t.split_whitespace().collect();
        quests.with(|v| {
            v.iter()
                .enumerate()
                .map(|(k, l)| {
                    let l: Vec<Game> = l.iter().filter(|g| { let hay = format!("{} {} {}", g.title, g.genre(), g.src).to_lowercase(); words.iter().all(|w| hay.contains(w)) }).cloned().collect();
                    let open = !words.is_empty() || !shut.with(|s| s.contains(&k));
                    (k, l.len(), if open { l } else { vec![] }, open)
                })
                .filter(|x| x.1 > 0)
                .collect::<Vec<_>>()
        })
    });
    let reveal = move || {
        request_animation_frame(|| {
            let find = |s: &str| document().query_selector(s).ok().flatten().and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
            if let (Some(l), Some(r)) = (find(".qlist"), find(".qr.on")) {
                let (y, top, h) = (r.offset_top(), l.scroll_top(), l.client_height());
                if y < top + 40 || y > top + h - 60 {
                    l.set_scroll_top(y - h / 3)
                }
            }
        })
    };
    let open_group = move |id: &str| {
        let k = quests.with_untracked(|v| v.iter().position(|l| l.iter().any(|g| g.id == id)));
        if let Some(k) = k.filter(|k| shut.with_untracked(|s| s.contains(k))) {
            shut.update(|s| s.retain(|x| *x != k))
        }
    };
    Effect::new(move |_| {
        if let Some(id) = c.fly.get() {
            q.set(String::new());
            open_group(&id);
            reveal();
        }
    });
    // the first game picked when Phoenix opens may sit in a closed chapter
    let first = StoredValue::new(true);
    Effect::new(move |_| {
        let id = c.sel.get();
        if !id.is_empty() && quests.with(|q| q.iter().any(|l| !l.is_empty())) && first.get_value() {
            first.set_value(false);
            open_group(&id);
            reveal();
        }
    });

    let tab = RwSignal::new(0usize);
    let follow = Memo::new(move |_| c.snap.with(|s| s.settings.track.clone()));
    let track = move || {
        let (id, title) = g.with_untracked(|g| (g.id.clone(), g.title.clone()));
        if id.is_empty() {
            return;
        }
        let on = follow.with_untracked(|f| *f == id);
        c.tune(|s| s.track = if on { String::new() } else { id.clone() });
        if !on {
            cry("Now tracking", title)
        }
    };
    let turn = move |d: usize| c.open(PAGES[(page.get_untracked().min(5) + d) % 6].1.clone());
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if typing(&e) || e.ctrl_key() || e.alt_key() || c.atlas.get_untracked() || c.panel.with_untracked(|p| matches!(p, Panel::Search | Panel::Craft | Panel::Edit | Panel::Add(_))) {
            return;
        }
        let k = e.key().to_lowercase();
        match k.as_str() {
            "q" => turn(5),
            "e" => turn(1),
            _ if page.get_untracked() != 0 => return,
            "t" => track(),
            "x" => {
                let g = g.get_untracked();
                if !g.id.is_empty() && c.now.with_untracked(|n| n.is_none()) && c.starting.with_untracked(|s| s.is_none()) {
                    c.start(g)
                }
            }
            "arrowdown" | "arrowup" => {
                let l: Vec<String> = rows.with_untracked(|r| r.iter().flat_map(|x| x.2.iter().map(|g| g.id.clone())).collect());
                let at = c.sel.with_untracked(|s| l.iter().position(|x| x == s));
                let n = match (at, k == "arrowdown") {
                    (Some(i), true) => i + 1,
                    (Some(i), false) => i.wrapping_sub(1),
                    _ => 0,
                };
                if let Some(id) = l.get(n) {
                    c.sel.set(id.clone());
                    reveal()
                }
            }
            _ => match k.parse::<usize>() {
                Ok(n @ 1..=7) => tab.set(n - 1),
                _ => return,
            },
        }
        e.prevent_default();
    });
    on_cleanup(move || keys.remove());

    let row = move |g: Game, k: usize, n: usize| {
        let id = StoredValue::new(g.id.clone());
        let on = Memo::new(move |_| c.sel.with(|s| id.with_value(|i| s == i)));
        let time = Memo::new(move |_| c.now.with(|x| x.as_ref().filter(|x| id.with_value(|i| x.id == *i)).map(|x| x.secs)));
        let done = g.done().filter(|_| k == 0 || k == 4 && g.minutes() > 0);
        let text = line(&g, k);
        view! {
            <button class="qr" class:on=move || on.get() class:trk=move || follow.with(|f| id.with_value(|i| f == i)) class:away=!g.installed style=format!("--c:{};--n:{}", GROUPS[k].2, n.min(9)) aria-current=move || on.get().to_string() on:click=move |_| c.sel.set(id.get_value())>
                <i class="qd"></i>
                <span><b>{g.title.clone()}</b><small>{move || time.get().map(|s| format!("{} playing", hms(s))).unwrap_or(text.clone())}</small></span>
                {done.map(|d| view! { <svg class="qpr" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9" /><circle class="v" cx="12" cy="12" r="9" pathLength="100" stroke-dasharray=format!("{:.0} 100", d * 100.0) transform="rotate(-90 12 12)" /></svg> })}
                {move || friends::faces(id.with_value(|i| friends::on(c, i)))}
                {crate::join::tag(c, &g)}
                {g.gold.then(|| view! { <span class="ico gd" title="Gold" inner_html=svg("star")></span> })}
            </button>
        }
    };
    let list = move || {
        let r = rows.get();
        if r.is_empty() {
            return view! { <p class="qno">"No quest by that name."</p> }.into_any();
        }
        r.into_iter()
            .map(|(k, n, l, open)| view! {
                <button class="qgh" style=format!("--c:{}", GROUPS[k].2) aria-expanded=open.to_string() on:click=move |_| shut.update(|s| match s.iter().position(|x| *x == k) { Some(i) => drop(s.remove(i)), None => s.push(k) })>
                    <span>{GROUPS[k].0}</span><b>{n}</b><span class="ico" inner_html=svg("chevD")></span></button>
                <div class="qgr">{l.into_iter().enumerate().map(|(i, g)| row(g, k, i)).collect_view()}</div>
            })
            .collect_view()
            .into_any()
    };
    let tracked = Memo::new(move |_| {
        let f = follow.get();
        c.snap.with(|s| s.games.iter().find(|g| g.id == f && !f.is_empty()).map(|g| (g.id.clone(), g.title.clone(), goals(&g.note).into_iter().find(|x| !x.2).map(|x| x.1))))
    });
    let quests_page = move || view! {
        <div class="qm">
            <div class="qleft">
                <label class="qse"><span class="ico" inner_html=svg("find")></span><input placeholder="Find a quest" spellcheck="false" aria-label="Find a quest" prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e)) /></label>
                {move || tracked.get().map(|(id, t, next)| view! { <button class="qtk" on:click=move |_| c.show(id.clone())><i class="qd"></i><span><small>"Tracking"</small><b>{t}</b><em>{next.unwrap_or("No objective yet".into())}</em></span></button> })}
                <div class="qlist">{list}</div>
            </div>
            <Detail g=g tab=tab follow=follow track=Callback::new(move |_| track()) cry=Callback::new(move |x: (&'static str, String)| cry(x.0, x.1)) />
        </div>
    };

    // ---- the menu around the pages
    let nav = NodeRef::<leptos::html::Nav>::new();
    let under = RwSignal::new((0, 0));
    let measure = move || {
        request_animation_frame(move || {
            let b = nav.get_untracked().and_then(|n| n.query_selector("[aria-current=true]").ok().flatten()).and_then(|b| b.dyn_into::<web_sys::HtmlElement>().ok());
            let _ = under.try_set(b.map(|b| (b.offset_left(), b.offset_width())).unwrap_or((0, 0)));
        })
    };
    Effect::new(move |_| {
        (page.track(), nav.track(), c.snap.with(|s| s.settings.text));
        measure()
    });
    let size = window_event_listener(leptos::ev::resize, move |_| measure());
    on_cleanup(move || size.remove());
    let pts = Memo::new(move |_| c.snap.with(|s| xp(&s.games)));
    let bar = move || {
        let l = level(pts.get()) as f64;
        let (a, b) = ((l * 3.0).powi(2), ((l + 1.0) * 3.0).powi(2));
        (pts.get() as f64 - a) / (b - a)
    };
    let of = Memo::new(move |old: Option<&Option<String>>| match c.panel.get() {
        Panel::Add(x) => x,
        _ => old.cloned().flatten(),
    });
    let art = Memo::new(move |_| g.with(|g| g.info.as_ref().map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() })).unwrap_or_default());
    let content = move || {
        let p = page.get();
        let (old, way) = dir.get_value();
        let way = if p == old { way } else if p > old { "inr" } else { "inl" };
        dir.set_value((p, way));
        view! {
            <div class=format!("qpage p{p} {way}")>
                {match p {
                    0 => quests_page().into_any(),
                    1 => view! { <Character /> }.into_any(),
                    2 => view! { <Library /> }.into_any(),
                    3 => view! { <cal::Calendar /> }.into_any(),
                    4 => view! { <crate::friends::Page /> }.into_any(),
                    5 => view! { <panels::Settings_ page=true /> }.into_any(),
                    6 => view! { <div class="edx"><edit::Edit /></div> }.into_any(),
                    _ => view! { <div class="qadd2"><panels::Add of=of.get_untracked() /></div> }.into_any(),
                }}
            </div>
        }
    };
    view! {
        <div class="qg">
            {move || Some(art.get()).filter(|a| !a.is_empty()).map(|a| view! { <img class="qbg" src=a alt="" /> })}
            <div class="qsh"></div>
            <div class="emb" aria-hidden="true">{(0..14).map(|i| view! { <i style=format!("left:{}%;--d:-{}s;--t:{}s", i * 37 % 100, i * 13 / 10, 9 + i % 5 * 2)></i> }).collect_view()}</div>
            <header class="qtop">
                <div class="qlv" title="Hours and finished quests earn experience"><b>{move || level(pts.get())}</b><div><i style=move || format!("transform:scaleX({:.3})", bar())></i></div><span>{move || format!("{} XP", commas(pts.get()))}</span></div>
                <nav class="qtabs" node_ref=nav aria-label="Game menu">
                    <kbd>"Q"</kbd>
                    {PAGES.into_iter().enumerate().map(|(i, (t, p))| view! { <button aria-current=move || (page.get() == i).to_string() on:click=move |_| c.open(p.clone())>{t}</button> }).collect_view()}
                    <button on:click=move |_| c.open(Panel::Craft)>"Minecraft"</button>
                    <kbd>"E"</kbd>
                    <u style=move || { let (x, w) = under.get(); format!("transform:translateX({x}px) scaleX({w})") }></u>
                </nav>
                <button class="qatl" on:click=move |_| c.sail(true)><span class="ico" inner_html=svg("ship")></span>"Atlas"</button>
            </header>
            {content}
            {move || banner.get().map(|(a, b, _)| view! { <div class="qban2" role="status"><small>{a}</small><b>{b}</b></div> })}
        </div>
    }
}

#[component]
fn Detail(g: Memo<Game>, tab: RwSignal<usize>, follow: Memo<String>, track: Callback<()>, cry: Callback<(&'static str, String)>) -> impl IntoView {
    let c = ctx();
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let kind = Memo::new(move |_| g.with(|g| group(g, now())));
    let body = move || {
        let i = id.get();
        if i.is_empty() {
            return view! { <p class="qno">"Pick a quest from the list."</p> }.into_any();
        }
        let gg = g.get_untracked();
        let (det, ext) = (details(gg.steam_id), extra(&gg));
        let art = Memo::new(move |_| g.with(|g| g.info.as_ref().map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() })).unwrap_or_default());
        let play = Memo::new(move |_| c.now.with(|n| n.as_ref().filter(|n| id.with(|i| n.id == *i)).map(|n| (n.secs, n.state != "on"))));
        let judge = move |d: f32| {
            let s = g.with_untracked(|g| g.score.map(|s| s + d).unwrap_or(7.0)).clamp(0.5, 10.0);
            put(id.get_untracked(), Patch { score: Some(s), ..Default::default() })
        };
        let crit = Memo::new(move |_| g.with(|g| g.critic).max(det.with(|d| d.as_ref().map(|d| d.metacritic).unwrap_or(0))));
        let sheet = move || {
            let t = tab.get();
            view! { <div class="qpg" role="tabpanel"><crate::join::Loose g=g /><Playing g=g /><div class="cdi">{sheet(t, g, det, ext, cry)}</div></div> }
        };
        view! {
            <div class="qdet">
                <div class="qban">
                    {move || Some(art.get()).filter(|a| !a.is_empty()).map(|a| view! { <img src=a alt="" draggable="false" /> })}
                    <div class="qseal" style=move || format!("--c:{}", GROUPS[kind.get()].2) inner_html=move || svg(if kind.get() == 3 { "star".to_string() } else { g.with(|g| g.genre().to_string()) }.as_str())></div>
                    <div class="qtt"><small style=move || format!("color:{}", GROUPS[kind.get()].2)>{move || if kind.get() == 4 { g.with(place) } else { GROUPS[kind.get()].1.into() }}</small><h4>{move || g.with(|g| g.title.clone())}</h4></div>
                    {move || play.get().map(|(s, hold)| view! { <div class="qtm" class:hold=hold><small>{if hold { "Resting" } else { "Out on this quest" }}</small><time>{hms(s)}</time></div> })}
                </div>
                <div class="qsub" role="tablist">{TABS.iter().enumerate().map(|(i, (t, k))| view! { <button role="tab" aria-selected=move || (tab.get() == i).to_string() on:click=move |_| tab.set(i)><span class="ico" inner_html=svg(k)></span>{*t}<kbd>{i + 1}</kbd></button> }).collect_view()}</div>
                <div class="qcols">
                    {sheet}
                    <aside class="qrw">
                        <h5>"Reward"</h5>
                        {move || { let n = crit.get(); let (r, col) = rarity(n); view! { <div class="loot" style=format!("--c:{col}")><i inner_html=svg(g.with(|g| g.genre().to_string()).as_str())></i><b>{r}</b><small>{if n > 0 { format!("Critics {n}") } else { "No critic score".into() }}</small></div> } }}
                        <div class="qst"><b>{move || g.with(|g| if g.minutes() == 0 { "–".into() } else { hours(g.minutes()) })}</b><small>"on this quest"</small></div>
                        {move || g.with(|g| det.with(|d| weight(g, d.as_ref()))).map(|(n, t)| view! { <div class="qst"><b>{n}</b><small>{t}</small></div> })}
                        <div class="qst"><b>{move || g.with(|g| g.score.map(|s| s.to_string()).unwrap_or("–".into()))}{move || g.with(|g| g.gold).then(|| view! { <i class="ico gd" inner_html=svg("star")></i> })}</b><small>"your verdict"</small>
                            <div><button aria-label="Lower your verdict" on:click=move |_| judge(-0.5)>"−"</button><button aria-label="Raise your verdict" on:click=move |_| judge(0.5)>"+"</button></div></div>
                    </aside>
                </div>
                <footer class="qact">
                    <Act g=g word="quest" /><kbd>"X"</kbd>
                    <button class="btn" on:click=move |_| track.run(())><span class="ico" inner_html=svg("flag")></span>{move || if follow.with(|f| id.with(|i| f == i)) { "Stop tracking" } else { "Track" }}<kbd>"T"</kbd></button>
                    <button class="btn" on:click=move |_| c.open(Panel::Edit)><span class="ico" inner_html=svg("note")></span>"Edit"</button>
                    <button class="ib fav" aria-label="Favourite" title="Favourite" aria-pressed=move || g.with(|g| g.fav.to_string()) inner_html=svg("heart") on:click=move |_| g.with_untracked(|g| put(g.id.clone(), Patch { fav: Some(!g.fav), ..Default::default() }))></button>
                </footer>
            </div>
        }
        .into_any()
    };
    body
}

/// One of the seven pages of a quest.
fn sheet(t: usize, g: Memo<Game>, det: RwSignal<Option<Details>>, ext: RwSignal<Option<Page>>, cry: Callback<(&'static str, String)>) -> AnyView {
    let c = ctx();
    let gg = g.get_untracked();
    let wait = || view! { <div class="skel"><i></i><i></i></div> }.into_any();
    match t {
        0 => {
            let note = Memo::new(move |_| g.with(|g| g.note.clone()));
            let id = StoredValue::new(gg.id.clone());
            let save = move |n: String| put(id.get_value(), Patch { note: Some(n), ..Default::default() });
            let tick = move |i: usize, text: String, was: bool| {
                save(note.with_untracked(|n| flip(n, i)));
                if !was {
                    cry.run(("Objective complete, +50 XP", text))
                }
            };
            let words = Memo::new(move |_| g.with(|g| g.info.as_ref().map(|i| i.desc.clone())).unwrap_or_default());
            let road = Memo::new(move |_| g.with(|g| g.done().map(|d| (d, g.main_h, g.status == "Finished"))));
            view! {
                <p class="qtx">{move || if words.with(|w| w.is_empty()) { "Nobody has written this tale down yet.".into() } else { words.get() }}</p>
                {move || g.with(|g| g.info.as_ref().is_some_and(|i| i.wiki)).then(|| view! { <small class="wk0">"From Wikipedia"</small> })}
                <crate::alive::Alive g=g title="The world right now" />
                {move || road.get().map(|(d, h, fin)| view! {
                    <div class="acts" style=format!("--p:{d:.3}")>{["Prologue", "Act I", "Act II", "Act III", "Epilogue"].into_iter().enumerate().map(|(i, n)| view! { <span class:on={d > 0.0 && d >= i as f64 * 0.25 - 0.001}><i></i>{n}</span> }).collect_view()}</div>
                    {(!fin).then(|| view! { <p class="qhint">{format!("Your hours against a main story of about {h} h")}</p> })}
                })}
                <h5>"Objectives"</h5>
                <div class="qobs">
                    {move || note.with(|n| goals(n)).into_iter().map(|(i, text, d)| { let t = text.clone(); view! { <button class="qo" class:done=d aria-pressed=d.to_string() on:click=move |_| tick(i, t.clone(), d)><i><svg viewBox="0 0 16 16"><path d="M3 8.5l3.5 3.5L13 4.5" pathLength="1" /></svg></i><span>{text}</span></button> } }).collect_view()}
                    <label class="qse"><span class="ico" inner_html=svg("add")></span><input placeholder="Add an objective" aria-label="Add an objective" on:keydown=move |e| if e.key() == "Enter" {
                        let i: web_sys::HtmlInputElement = event_target(&e);
                        let v = i.value().trim().to_string();
                        if !v.is_empty() { i.set_value(""); save(note.with_untracked(|n| with_goal(n, &v))) }
                    } /></label>
                </div>
                <p class="qhint">"Objectives are kept in this game's notes."</p>
                {move || Some(note.with(|n| plain(n))).filter(|n| !n.is_empty()).map(|n| view! { <h5>"Where you left off"</h5><blockquote class="rum">{cut(&n, 420)}</blockquote> })}
            }
            .into_any()
        }
        1 => view! {
            {move || {
                let d = det.get().unwrap_or_default();
                let i = g.with(|g| g.info.clone()).unwrap_or_default();
                let mut l = vec![("Told by", i.dev), ("Published by", i.publ), ("First told", if i.release > 0 { full_date(i.release) } else { String::new() })];
                l.push(("Kind", if d.genres.is_empty() { g.with(|g| g.genre().to_string()) } else { d.genres.join(", ") }));
                l.push(("Achievements", if d.achievements > 0 { d.achievements.to_string() } else { String::new() }));
                view! { <h5>"The tale"</h5><dl class="qdl">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl>
                    {ext.get().as_ref().map(crate::card::beat)}{ext.get().as_ref().map(crate::card::lore)}
                    <Mypics id=g.with_untracked(|g| g.id.clone()) title="Pictures you took" />
                    {(!d.shots.is_empty()).then(|| view! { <h5>"Pictures"</h5><div class="shots">{d.shots.iter().take(8).enumerate().map(|(n, s)| view! { <img class="up" style=format!("--n:{n}") src=s.clone() alt="Screenshot" loading="lazy" /> }).collect_view()}</div> })}
                    {(!d.features.is_empty()).then(|| view! { <h5>"Features"</h5><div class="tags">{d.features.iter().take(14).map(|f| view! { <span>{f.clone()}</span> }).collect_view()}</div> })} }
            }}
            <crate::kin::Series g=g ext=ext /><crate::kin::Alike g=g />
        }
        .into_any(),
        2 => {
            let l = sessions(&gg.id);
            let say = ["Pressed on for", "Out on the road for", "Fought for", "Wandered for", "Stayed up for"];
            view! {
                <h5>"In your own words"</h5><Note g=g />
                <Perf g=g title="How the road was" />
                <Trophies g=g title="Deeds" />
                <h5>"What happened so far"</h5>
                {if l.is_empty() { view! { <p class="qtx">"These pages are blank. Play it from here and the first line is written for you."</p> }.into_any() } else {
                    view! { <ol class="chr">{l.into_iter().take(30).enumerate().map(|(n, s)| view! { <li class="up" style=format!("--n:{}", n.min(12))><b>{date(s.start)}</b><span>{if s.secs < 60 { "A very short visit.".into() } else { format!("{} {}.", say[(s.start / 60) as usize % 5], hours(s.secs / 60)) }}</span><em>{format!("+{} XP", s.secs / 360)}</em></li> }).collect_view()}</ol> }.into_any()
                }}
            }
            .into_any()
        }
        3 => (move || {
            let Some(d) = det.get() else { return wait() };
            if d.min.is_empty() && d.rec.is_empty() {
                let far = g.with(|g| !g.plats.is_empty() && !g.plats.iter().any(|p| p == "pc"));
                return view! { <h5>"Gear check"</h5><p class="qtx">{if far { "This quest isn't played on a PC, so no gear is needed here." } else { "The store lists no requirements for this one." }}</p> }.into_any();
            }
            let l = parts(&d, &c.snap.with_untracked(|s| s.pc.clone()));
            view! { <h5>"Gear check"</h5>{crate::card::fit(&d, &c.snap.with_untracked(|s| s.pc.clone())).map(|(k, t)| view! { <p class=format!("fits f{k}")><i></i>{t}</p> })}<div class="gears">{l.into_iter().enumerate().map(|(n, (k, a, b, mine, ok))| view! {
                <div class="up" style=format!("--n:{n}")><i inner_html=svg(match k { "Storage" => "folder", "Windows" => "max", _ => "chip" })></i><div><small>{k}</small><b>{if mine.is_empty() { "Free space isn't checked".into() } else { mine }}</b><span>{format!("Needs {a}")}</span><span>{format!("Best with {b}")}</span></div>{ok.map(|ok| view! { <em class:bad=!ok>{if ok { "Enough" } else { "Below" }}</em> })}</div>
            }).collect_view()}</div> }.into_any()
        })
        .into_any(),
        4 => view! {
            {move || g.with(|g| {
                let i = g.info.clone().unwrap_or_default();
                let id = g.steam_id;
                (!i.price.is_empty() || id > 0).then(|| view! {
                    <h5>"On Steam"</h5>
                    <div class="price"><b>{if i.price.is_empty() { "No price".into() } else { i.price.clone() }}</b>{(i.off > 0).then(|| view! { <s>{i.price_full.clone()}</s><em>{format!("{}% off", i.off)}</em> })}
                        {(id > 0).then(|| view! { <button class="btn" on:click=move |_| crate::api::send("open_store", crate::api::SteamId { steam_id: id })>"Visit the store"</button> })}</div>
                    {(i.reviews > 0).then(|| view! { <p class="qhint">{format!("{} from {} travellers, {}% of them pleased", i.review_label, commas(i.reviews), i.review_pct)}</p> })}
                })
            })}
            {move || ext.get().as_ref().map(shops)}
            {move || (ext.with(|e| e.is_none()) && g.with(|g| g.steam_id == 0)).then(|| view! { <p class="qtx">"No merchant carries this one yet."</p> })}
        }
        .into_any(),
        5 => (move || match det.get() {
            None => wait(),
            Some(d) if d.news.is_empty() => view! { <h5>"Heard at the inn"</h5><p class="qtx">"It has been quiet. No news lately."</p> }.into_any(),
            Some(d) => view! { <h5>"Heard at the inn"</h5>{d.news.iter().enumerate().map(|(n, x)| view! { <blockquote class="rum up" style=format!("--n:{n}")>{x.title.clone()}<cite>{format!("{}, {}", x.feed, date(x.date))}</cite></blockquote> }).collect_view()} }.into_any(),
        })
        .into_any(),
        _ => {
            let id = gg.id.clone();
            let own = !matches!(gg.src.as_str(), "Steam" | "Tracker");
            view! {
                <h5>"Your record"</h5>
                {move || g.with(|g| { let l = [("Where", place(g)), ("Time on it", hours(g.minutes())), ("Last played", ago(g.last)), ("Times finished", if g.times > 0 { g.times.to_string() } else { String::new() }), ("Started", day(&g.started).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default()), ("Finished", day(&g.finished).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default()), ("On your disk", size(if g.installed { g.disk } else { 0 })), ("Folder", g.dir.clone())];
                    view! { <dl class="qdl">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl> } })}
                <Mine g=g />
                <h5>"This quest"</h5>
                <div class="acts2">
                    <button class="btn" on:click=move |_| c.open(Panel::Edit)>"Edit everything"</button>
                    {own.then(|| view! { <button class="btn" on:click=move |_| c.panel.set(Panel::Add(Some(g.with_untracked(|g| g.id.clone()))))>"Match it to another game"</button> })}
                    <button class="btn" on:click=move |_| { put(id.clone(), Patch { hidden: Some(true), ..Default::default() }); c.say("Hidden. You can bring it back in Settings.") }>"Hide this game"</button>
                </div>
            }
            .into_any()
        }
    }
}

const CREST: &str = r##"<svg viewBox="0 0 200 260" aria-hidden="true"><path d="M100 18l78 28v82c0 56-34 92-78 112-44-20-78-56-78-112V46z" fill="#141a2a" stroke="#f3d27a" stroke-width="4"/><path d="M100 40l58 21v66c0 42-25 70-58 86-33-16-58-44-58-86V61z" fill="none" stroke="#f3d27a" stroke-opacity=".4" stroke-width="2"/><g class="flm"><path d="M100 82c10 18 34 22 34 52 0 22-16 36-34 36s-34-14-34-36c0-14 8-20 12-32 6 6 8 10 9 16 8-8 14-18 13-36z" fill="#ff8a3a"/><path d="M100 122c6 10 16 13 16 28 0 10-8 17-16 17s-16-7-16-17c0-12 12-16 16-28z" fill="#ffe08a"/></g></svg>"##;

#[component]
fn Character() -> impl IntoView {
    let c = ctx();
    let sum = Memo::new(move |_| c.snap.with(|s| {
        let l: Vec<&Game> = s.games.iter().filter(|g| !g.hidden).collect();
        let min: u64 = l.iter().map(|g| g.minutes()).sum();
        (level(xp(&s.games)), min, l.iter().filter(|g| g.status == "Finished").count(), l.len())
    }));
    let skills = Memo::new(move |_| c.snap.with(|s| {
        let mut v: Vec<(&'static str, u64)> = branches(&s.games).into_iter().map(|k| (k, s.games.iter().filter(|g| !g.hidden && g.genre() == k).map(|g| g.minutes()).sum())).filter(|x| x.1 > 0).collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.1));
        v.truncate(10);
        v
    }));
    let deeds = Memo::new(move |_| c.snap.with(|s| {
        let by = |id: &str| s.games.iter().find(|g| g.id == id).map(|g| g.title.clone()).unwrap_or_default();
        let year = js_sys::Date::new_0().get_full_year().to_string();
        let mut v: Vec<(&str, String, String)> = vec![];
        if let Some(g) = s.games.iter().max_by_key(|g| g.minutes()).filter(|g| g.minutes() > 0) {
            v.push(("Longest road", hours(g.minutes()), g.title.clone()));
        }
        if let Some(x) = s.sessions.iter().max_by_key(|x| x.secs).filter(|x| x.secs >= 60) {
            v.push(("Longest sitting", hours(x.secs / 60), by(&x.id)));
        }
        let gold = s.games.iter().filter(|g| g.gold).count();
        if gold > 0 {
            v.push(("Gold medals", gold.to_string(), "Your all-time best".into()));
        }
        let n = s.games.iter().filter(|g| g.finished.starts_with(&year)).count();
        if n > 0 {
            v.push(("Finished this year", n.to_string(), if n == 1 { "quest".into() } else { "quests".into() }));
        }
        v
    }));
    let pc = c.snap.with_untracked(|s| s.pc.clone());
    let gear = [("Weapon, graphics", pc.gpu), ("Armour, processor", pc.cpu), ("Satchel, memory", format!("{} GB RAM", pc.ram_gb)), ("Banner, Windows", pc.os)];
    view! {
        <div class="qchar">
            <div class="chl"><div inner_html=CREST></div><h4>{move || format!("Level {}", sum.get().0)}</h4><p>{move || { let s = sum.get(); format!("{} played, {} quests finished, {} known", hours(s.1), s.2, s.3) }}</p></div>
            <div class="chm"><h5>"Skills, by hours in each genre"</h5>
                {move || { let v = skills.get(); let top = v.first().map(|x| x.1).unwrap_or(1) as f64; if v.is_empty() { view! { <p class="qtx">"Play something and your skills grow here."</p> }.into_any() } else { v.into_iter().enumerate().map(|(n, (k, m))| view! { <div class="sk2 up" style=format!("--n:{n};--c:{};--v:{:.3}", color(k), m as f64 / top)><i inner_html=svg(k)></i><span>{k}</span><div><u></u></div><b>{hours(m)}</b></div> }).collect_view().into_any() } }}</div>
            <div class="che"><h5>"Equipped, this PC"</h5>{gear.into_iter().enumerate().map(|(n, (k, v))| view! { <div class="eq up" style=format!("--n:{n}")><i inner_html=svg("chip")></i><div><small>{k}</small><b>{v}</b></div></div> }).collect_view()}
                {move || Some(deeds.get()).filter(|d| !d.is_empty()).map(|d| view! { <h5>"Deeds"</h5>{d.into_iter().enumerate().map(|(n, (k, v, t))| view! { <div class="eq up" style=format!("--n:{}", n + 4)><i class="dd" inner_html=svg("star")></i><div><small>{k}</small><b>{v}</b><span>{t}</span></div></div> }).collect_view()} })}</div>
        </div>
    }
}

const SHELVES: [&str; 3] = ["Chapter", "Genre", "Rarity"];

/// Every game is a book: thick if you played it long, tall if critics loved it, grey if it isn't on this PC.
#[component]
fn Library() -> impl IntoView {
    let c = ctx();
    let g = game();
    let (q, by, here) = (RwSignal::new(String::new()), RwSignal::new(0usize), RwSignal::new(false));
    let wide = |g: &Game| 26.0 + g.hours().min(142.0) / 142.0 * 30.0;
    let shelves = Memo::new(move |_| {
        let t = q.get().trim().to_lowercase();
        let k = by.get();
        let names: Vec<&str> = match k { 0 => GROUPS.iter().map(|g| g.0).collect(), 1 => c.snap.with(|s| branches(&s.games)), _ => vec!["Legendary", "Epic", "Rare", "Uncommon", "Unknown"] };
        let mut v: Vec<(&str, Vec<Game>)> = names.into_iter().map(|n| (n, vec![])).collect();
        c.snap.with(|s| for g in s.games.iter().filter(|g| !g.hidden && (g.installed || !here.get()) && (t.is_empty() || format!("{} {}", g.title, g.genre()).to_lowercase().contains(&t))) {
            let n = match k { 0 => GROUPS[group(g, now())].0, 1 => g.genre(), _ => rarity(g.critic).0 };
            match v.iter_mut().find(|x| x.0 == n) { Some(x) => x.1.push(g.clone()), None => v.last_mut().unwrap().1.push(g.clone()) }
        });
        for x in &mut v {
            x.1.sort_by(|a, b| b.installed.cmp(&a.installed).then(b.minutes().cmp(&a.minutes())).then(a.title.cmp(&b.title)));
        }
        v.retain(|x| !x.1.is_empty());
        v
    });
    let spine = move |g: Game, n: usize| {
        let id = StoredValue::new(g.id.clone());
        let on = Memo::new(move |_| c.sel.with(|s| id.with_value(|i| s == i)));
        let tint = color(g.genre());
        let (bg, ink) = if g.installed { (mix(tint, "#160e08", 0.62), mix(tint, "#ffffff", 0.45)) } else { ("#3a342c".into(), "#c9bfae".into()) };
        let h = if g.critic > 0 { (62.0 + (g.critic as f64 - 62.0) * 1.05).clamp(62.0, 98.0) } else { 62.0 };
        view! {
            <button class=format!("sp3 bd{}", hash(&g.title) % 3) class:on=move || on.get() aria-pressed=move || on.get().to_string() title=g.title.clone() aria-label=format!("{}, {}", g.title, place(&g)) style=format!("--h:{h:.0}%;--w:{:.0}px;--c:{bg};--e:{ink};--n:{}", wide(&g), n.min(40)) on:click=move |_| c.sel.set(id.get_value()) on:dblclick=move |_| c.show(id.get_value())>
                <span><em>{cut(&g.title, 34)}</em>{(g.status == "Finished").then(|| view! { <i inner_html=svg("star")></i> })}</span>
            </button>
        }
    };
    let shelf = move || {
        let v = shelves.get();
        if v.is_empty() {
            return view! { <p class="qno">"No book by that name."</p> }.into_any();
        }
        let mut n = 0;
        v.into_iter().map(|(t, l)| {
            let w: f64 = l.iter().map(|g| wide(g) + 3.0).sum::<f64>() + 40.0;
            let k = l.len();
            view! { <section style=format!("--k:{k};--sw:{w:.0}px")><div class="bks">{l.into_iter().map(|g| { n += 1; spine(g, n) }).collect_view()}</div><h6><span>{t.to_string()}</span>{k}</h6></section> }
        }).collect_view().into_any()
    };
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let book = move || {
        if id.get().is_empty() {
            return view! { <p class="qno">"Pick a book."</p> }.into_any();
        }
        view! {
            <div class="bk2" style=move || format!("--c:{}", rarity(g.with(|g| g.critic)).1)>
                <div class="pl2">{move || g.with(|g| g.info.as_ref().map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() })).filter(|a| !a.is_empty()).map(|a| view! { <img src=a alt="" /> })}<b>{move || rarity(g.with(|g| g.critic)).0}</b></div>
                <h4>{move || g.with(|g| g.title.clone())}</h4>
                {move || g.with(|g| g.info.clone()).map(|i| view! { {(!i.dev.is_empty()).then(|| view! { <p class="by">{format!("by {}", i.dev)}</p> })}<p class="bt">{i.desc}</p> })}
                <dl><div><dt>"Hours"</dt><dd>{move || g.with(|g| if g.minutes() > 0 { hours(g.minutes()).replace(" h", "") } else { "–".into() })}</dd></div><div><dt>"Critics"</dt><dd>{move || g.with(|g| if g.critic > 0 { g.critic.to_string() } else { "–".into() })}</dd></div><div><dt>"You"</dt><dd>{move || g.with(|g| g.score.map(|s| s.to_string()).unwrap_or("–".into()))}</dd></div></dl>
                <p class="by">{move || g.with(place)}</p>
                <crate::join::Loose g=g />
                <div class="ba"><button class="btn" on:click=move |_| c.show(id.get_untracked())>"Open quest"</button><button class="btn" on:click=move |_| c.open(Panel::Edit)>"Edit"</button><Act g=g word="quest" /></div>
            </div>
        }
        .into_any()
    };
    view! {
        <div class="tm">
            <div class="tml">
                <div class="tmt">
                    <label class="qse"><span class="ico" inner_html=svg("find")></span><input placeholder="Find a book" spellcheck="false" aria-label="Find a book" prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e)) /></label>
                    <div class="tsg" role="group" aria-label="Shelve by"><span>"Shelve by"</span>{SHELVES.iter().enumerate().map(|(i, t)| view! { <button aria-pressed=move || (by.get() == i).to_string() on:click=move |_| by.set(i)>{*t}</button> }).collect_view()}</div>
                    <button class="tso" aria-pressed=move || here.get().to_string() on:click=move |_| here.update(|h| *h = !*h)><i></i>"Only on this PC"</button>
                    <button class="btn" on:click=move |_| c.open(Panel::Add(None))><span class="ico" inner_html=svg("add")></span>"Add a game"</button>
                </div>
                <Drag cls="shs" inner="shi">{shelf}</Drag>
            </div>
            <div class="tmr">{book}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objectives_live_in_the_note() {
        let n = "Left off at the bridge.\n[ ] Beat the boss\n[x] Find the key\nNot [ ] this\n[ ]";
        assert_eq!(goals(n), vec![(1, "Beat the boss".to_string(), false), (2, "Find the key".to_string(), true)]);
        assert_eq!(goals(&flip(n, 1))[0].2, true);
        assert_eq!(flip(&flip(n, 1), 1), n);
        assert_eq!(goals(&flip(n, 2))[1].2, false);
        assert_eq!(with_goal("", "A"), "[ ] A");
        assert_eq!(with_goal("Hi\n", "A"), "Hi\n[ ] A");
        assert_eq!(plain("a\n[ ] b\nc"), "a\nc");
    }

    #[test]
    fn games_find_their_chapter() {
        let t = 20000 * 86400;
        let g = |status: &str, installed: bool, min: u64| Game { status: status.into(), installed, site_min: min, ..Default::default() };
        assert_eq!(group(&g("Playing", true, 60), t), 0);
        assert_eq!((group(&g("Live", true, 60), t), group(&g("Endless", true, 60), t)), (1, 1));
        assert_eq!(group(&g("Planned", true, 0), t), 2);
        assert_eq!(group(&g("Finished", false, 60), t), 3);
        assert_eq!(group(&g("Playing", false, 60), t), 4);
        assert_eq!(group(&g("Watching", false, 0), t), 5);
        let mut w = g("Planned", false, 0);
        w.launches = vec![Launch { day: 20010, plats: vec![], later: false }];
        assert_eq!(group(&w, t), 5);
        w.launches[0].day = 19000;
        assert_eq!(group(&w, t), 4);
    }

    #[test]
    fn experience_only_grows_with_play() {
        let a = Game { site_min: 600, status: "Finished".into(), note: "[x] a\n[ ] b".into(), ..Default::default() };
        assert_eq!(xp(&[a]), 100 + 250 + 50);
        assert_eq!((level(0), level(900), level(899)), (0, 10, 9));
    }
}
//! Things every theme shares: how big a game is, the pictures you took, achievements and game modes.
use crate::card::put;
use crate::parts::*;
use crate::util::*;
use crate::{api, ctx, pad, Ctx};
use leptos::prelude::*;
use shared::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

// ---- size

pub fn size(n: u64) -> String {
    let gb = n as f64 / 1_073_741_824.0;
    match n {
        0 => String::new(),
        _ if gb >= 99.95 => format!("{} GB", commas(gb.round() as u64)),
        _ if gb >= 1.0 => format!("{gb:.1} GB").replace(".0 GB", " GB"),
        _ => format!("{} MB", (n as f64 / 1_048_576.0).ceil() as u64),
    }
}
/// The room a game asks for, out of a text such as "60 GB available space".
pub fn room(d: &Details) -> Option<String> {
    let of = |l: &[(String, String)]| {
        let t = &l.iter().find(|x| ["storage", "hard"].iter().any(|k| x.0.to_lowercase().starts_with(k)))?.1;
        let i = t.find(|c: char| c.is_ascii_digit())?;
        let n = t[i..].split(|c: char| !c.is_ascii_digit() && c != '.').next()?.trim_end_matches('.');
        let unit = t[i + n.len()..].trim_start().to_uppercase();
        ["TB", "GB", "MB"].into_iter().find(|u| unit.starts_with(u)).map(|u| format!("{n} {u}"))
    };
    of(&d.rec).or_else(|| of(&d.min))
}
/// The size and what it means: what it takes on this PC, or what it would need.
pub fn weight(g: &Game, d: Option<&Details>) -> Option<(String, &'static str)> {
    if g.installed {
        return (g.disk > 0).then(|| (size(g.disk), "on your disk"));
    }
    d.and_then(room).map(|r| (r, "needed"))
}
/// Store details for the card. Clicking through many games only asks about the one you stay on.
pub fn details_soon(g: Memo<Game>) -> RwSignal<Option<Details>> {
    let out = RwSignal::new(None::<Details>);
    let ask = Memo::new(move |_| g.with(|g| (g.id.clone(), if g.installed { 0 } else { g.steam_id })));
    Effect::new(move |_| {
        let (id, n) = ask.get();
        out.set(None);
        if n == 0 {
            return;
        }
        set_timeout(
            move || {
                if ask.try_get_untracked().is_none_or(|a| a.0 != id) {
                    return;
                }
                leptos::task::spawn_local(async move {
                    let d = api::call::<Details>("details", api::SteamId { steam_id: n }).await.ok();
                    if ask.try_get_untracked().is_some_and(|a| a.0 == id) {
                        let _ = out.try_set(d);
                    }
                })
            },
            Duration::from_millis(500),
        );
    });
    out
}

// ---- pictures

fn link(s: &Shot, small: bool) -> String {
    format!("http://shot.localhost/{}/{}", if small { "s" } else { "f" }, s.key)
}
thread_local!(static ASKED: Cell<f64> = const { Cell::new(-1e9) });
thread_local!(static BEFORE: RefCell<Option<HtmlElement>> = const { RefCell::new(None) });

/// Reads the album, at most every few seconds unless something about it surely changed.
pub fn album(c: Ctx, sure: bool) {
    let t = crate::anim::clock();
    if !sure && t - ASKED.get() < 5000.0 {
        return;
    }
    ASKED.set(t);
    leptos::task::spawn_local(async move {
        if let Ok(l) = api::call::<Vec<Shot>>("album", api::None_ {}).await {
            if c.shots.with_untracked(|s| *s != l) {
                c.shots.set(l)
            }
        }
    });
}
/// Once the album was looked at, it follows its settings and the end of each game.
pub fn follow(c: Ctx) {
    let key = Memo::new(move |_| (c.snap.with(|s| (s.off_shots, s.settings.win_shots)), c.now.with(|n| n.is_some())));
    Effect::new(move |old: Option<()>| {
        key.track();
        if old.is_some() && ASKED.get() > 0.0 {
            album(c, true)
        }
    });
}
fn look_at(c: Ctx, l: Vec<Shot>, i: usize) {
    BEFORE.set(document().active_element().and_then(|e| e.dyn_into().ok()));
    c.pic.set(Some((l, i)));
}
fn close(c: Ctx) {
    c.pic.set(None);
    if let Some(e) = BEFORE.take() {
        request_animation_frame(move || drop(e.focus()));
    }
}
fn turn(c: Ctx, d: isize) {
    c.pic.update(|p| if let Some((l, i)) = p { *i = (*i as isize + d).rem_euclid(l.len().max(1) as isize) as usize })
}
/// Keys while a picture fills the window. True when nobody else may have them.
pub fn keys(c: Ctx, e: &web_sys::KeyboardEvent) -> bool {
    if c.pic.with_untracked(|p| p.is_none()) {
        return false;
    }
    match e.key().as_str() {
        "ArrowLeft" | "ArrowUp" | "PageUp" | "q" => turn(c, -1),
        "ArrowRight" | "ArrowDown" | "PageDown" | "e" => turn(c, 1),
        "Escape" => close(c),
        // a real key presses the focused button by itself, a controller doesn't
        "Enter" if !e.is_trusted() => {
            if let Some(b) = document().active_element().and_then(|b| b.dyn_into::<HtmlElement>().ok()) {
                b.click()
            }
        }
        _ => {
            e.stop_immediate_propagation();
            return true;
        }
    }
    e.prevent_default();
    e.stop_immediate_propagation();
    true
}
fn at_time(t: i64) -> String {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.0));
    format!("{}, {:02}:{:02}", full_date(t), d.get_hours(), d.get_minutes())
}

/// Small pictures that open big. `l` is everything to leaf through, `n` how many are shown here.
pub fn grid(c: Ctx, l: Vec<Shot>, from: usize, n: usize) -> impl IntoView {
    let all = StoredValue::new(l);
    let part = all.with_value(|l| l.iter().skip(from).take(n).cloned().collect::<Vec<_>>());
    view! {
        <div class="shots myp">{part.into_iter().enumerate().map(|(k, s)| view! {
            <button class="up" style=format!("--n:{}", k.min(12)) aria-label=format!("Picture from {}", at_time(s.at)) on:click=move |_| look_at(c, all.get_value(), from + k)><img src=link(&s, true) alt="" loading="lazy" draggable="false" /></button>
        }).collect_view()}</div>
    }
}

/// The pictures taken in one game. Nothing at all while there are none, unless a hint is wanted.
#[component]
pub fn Mypics(#[prop(into)] id: String, title: &'static str, #[prop(optional)] hint: bool) -> impl IntoView {
    let c = ctx();
    album(c, false);
    let more = RwSignal::new(false);
    let mine = Memo::new(move |_| c.shots.with(|l| l.iter().filter(|s| s.game == id).cloned().collect::<Vec<_>>()));
    move || {
        let l = mine.get();
        let n = l.len();
        if n == 0 {
            return hint.then(|| view! { <h5>{title}</h5><p class="tde">"Screenshots you take while playing show up here by themselves."</p> }).into_any();
        }
        let few = if more.get() { n } else { 6 };
        view! {
            <h5>{title}</h5>
            {grid(c, l, 0, few)}
            {(n > few).then(|| view! { <button class="btn mre" on:click=move |_| more.set(true)>{format!("Show all {n}")}</button> })}
        }
        .into_any()
    }
}

/// Every picture, by month, newest first.
#[component]
pub fn Gallery() -> impl IntoView {
    const STEP: usize = 60;
    let c = ctx();
    album(c, false);
    let only = RwSignal::new(None::<String>);
    let many = RwSignal::new(STEP);
    let games = Memo::new(move |_| {
        let mut n: Vec<(String, usize)> = vec![];
        c.shots.with(|l| for s in l {
            match n.iter_mut().find(|x| x.0 == s.game) {
                Some(x) => x.1 += 1,
                None => n.push((s.game.clone(), 1)),
            }
        });
        n.sort_by_key(|x| std::cmp::Reverse(x.1));
        c.snap.with(|s| n.into_iter().filter_map(|(id, k)| Some((s.games.iter().find(|g| g.id == id)?.title.clone(), id, k))).collect::<Vec<_>>())
    });
    let list = Memo::new(move |_| c.shots.with(|l| l.iter().filter(|s| only.with(|o| o.as_ref().is_none_or(|o| *o == s.game))).cloned().collect::<Vec<_>>()));
    let months = move || {
        let l = list.get();
        if l.is_empty() {
            return view! { <div class="none"><p>"No pictures yet. Screenshots you take while playing show up here by themselves."</p></div> }.into_any();
        }
        let name = |t: i64| { let d = full_date(t); format!("{} {}", &d[..3], &d[d.len() - 4..]) };
        let mut runs: Vec<(String, usize, usize)> = vec![];
        for (i, s) in l.iter().take(many.get()).enumerate() {
            let m = name(s.at);
            match runs.last_mut() {
                Some(r) if r.0 == m => r.2 += 1,
                _ => runs.push((m, i, 1)),
            }
        }
        let left = l.len().saturating_sub(many.get());
        view! {
            {runs.into_iter().map(|(m, from, n)| view! { <h5>{m}</h5>{grid(c, l.clone(), from, n)} }).collect_view()}
            {(left > 0).then(|| view! { <button class="btn mre" on:click=move |_| many.update(|m| *m += STEP)>{format!("Show more, {left} left")}</button> })}
        }
        .into_any()
    };
    view! {
        <div class="gal">
            {move || (games.with(|g| g.len()) > 1).then(|| view! { <div class="chips">
                <button class="chip" aria-pressed=move || only.with(|o| o.is_none()).to_string() on:click=move |_| only.set(None)>"Every game"</button>
                {games.get().into_iter().take(14).map(|(t, id, n)| { let (a, b) = (id.clone(), id); view! { <button class="chip" aria-pressed=move || only.with(|o| o.as_ref() == Some(&a)).to_string() on:click=move |_| { many.set(STEP); only.set(Some(b.clone())) }>{format!("{}, {n}", cut(&t, 30))}</button> } }).collect_view()}
            </div> })}
            {months}
        </div>
    }
}
/// The arrows of a controller or keyboard inside the gallery.
pub fn walk_gallery(k: &str) -> bool {
    let way = match k {
        "ArrowLeft" => (-1.0, 0.0),
        "ArrowRight" => (1.0, 0.0),
        "ArrowUp" => (0.0, -1.0),
        "ArrowDown" => (0.0, 1.0),
        _ => return false,
    };
    if let Ok(Some(r)) = document().query_selector(".ca") {
        pad::walk(&r, way.0, way.1)
    }
    true
}

/// One picture over everything.
#[component]
pub fn Viewer() -> impl IntoView {
    #[derive(serde::Serialize)]
    struct K {
        key: String,
    }
    let c = ctx();
    let open = Memo::new(move |_| c.pic.with(|p| p.is_some()));
    let at = Memo::new(move |_| c.pic.with(|p| p.as_ref().and_then(|(l, i)| Some((l.get(*i)?.clone(), *i, l.len())))));
    let out = move |_| {
        let Some((s, i, n)) = at.get_untracked() else { return };
        api::send("album_hide", K { key: s.key });
        c.say("Out of the album. The file is still where it was.");
        if n < 2 {
            return close(c);
        }
        c.pic.update(|p| if let Some((l, k)) = p { l.remove(i); *k = i.min(l.len() - 1) });
    };
    let show = move |_| {
        let Some((s, ..)) = at.get_untracked() else { return };
        leptos::task::spawn_local(async move {
            if let Err(e) = api::call::<()>("album_show", K { key: s.key }).await {
                c.fail(&e)
            }
        });
    };
    let first = NodeRef::<leptos::html::Button>::new();
    Effect::new(move |_| if let Some(b) = first.get() { drop(b.focus()) });
    move || open.get().then(|| view! {
        <div class="vwr" role="dialog" aria-modal="true" aria-label="Picture">
            <div class="vbg" on:click=move |_| close(c)></div>
            {move || at.get().map(|(s, ..)| { let (a, b) = (link(&s, true), link(&s, false)); view! { <div class="vpc" style=format!("background-image:url({a})")><img src=b alt="Your screenshot" draggable="false" /></div> } })}
            <button class="ib vl" aria-label="Previous picture" on:click=move |_| turn(c, -1) inner_html=svg("chevL")></button>
            <button class="ib vr" aria-label="Next picture" on:click=move |_| turn(c, 1) inner_html=svg("chevR")></button>
            <footer>
                {move || at.get().map(|(s, i, n)| view! { <div><b>{c.snap.with(|x| x.games.iter().find(|g| g.id == s.game).map(|g| g.title.clone())).unwrap_or_default()}</b><small>{format!("{}, {}. {} of {n}", at_time(s.at), s.from, i + 1)}</small></div> })}
                <button class="btn" on:click=show><span class="ico" inner_html=svg("folder")></span>"Show the file"</button>
                <button class="btn" on:click=out>"Take out of the album"</button>
                <button class="btn" node_ref=first on:click=move |_| close(c)><span class="ico" inner_html=svg("x")></span>"Close"</button>
            </footer>
        </div>
    })
}

// ---- achievements

#[component]
pub fn Trophies(g: Memo<Game>, title: &'static str) -> impl IntoView {
    let c = ctx();
    let (steam, id, own) = g.with_untracked(|g| (g.steam_id, g.id.clone(), g.src == "Steam"));
    let l = RwSignal::new((steam == 0).then(Deeds::default));
    let more = RwSignal::new(false);
    // looked at again when the game starts or ends
    let on = Memo::new(move |_| c.now.with(|n| n.as_ref().is_some_and(|n| n.id == id)));
    Effect::new(move |_| {
        on.track();
        if steam > 0 {
            leptos::task::spawn_local(async move {
                let d = api::call::<Deeds>("deeds", api::SteamId { steam_id: steam }).await.unwrap_or_default();
                let _ = l.try_set(Some(d));
            });
        }
    });
    move || {
        let Some(d) = l.get() else { return view! { <h5>{title}</h5><div class="skel one"><i></i></div> }.into_any() };
        // a game from another store only counts here when it was also played on Steam
        if d.total == 0 || !own && d.got == 0 {
            let why = if own { "Steam hasn't put this game's achievements on this PC, or it has none. Opening its page in Steam once can bring them here." } else { "Only Steam keeps achievements where Phoenix can read them." };
            return view! { <h5>{title}</h5><p class="tde">{why}</p> }.into_any();
        }
        let n = if more.get() { d.list.len() } else { 8 };
        let left = d.list.len().saturating_sub(n);
        view! {
            <h5>{title}</h5>
            <div class="dbar"><b>{format!("{} of {}", d.got, d.total)}</b><div><i style=format!("--v:{:.3}", d.got as f64 / d.total as f64)></i></div><span>{if d.got == d.total { "All of them".to_string() } else { format!("{}%", d.got * 100 / d.total) }}</span></div>
            <div class="deeds">{d.list.into_iter().take(n).enumerate().map(|(k, a)| {
                let rare = (a.pct > 0.0).then(|| if a.pct < 1.0 { "Under 1% of players".to_string() } else { format!("{:.0}% of players", a.pct) });
                let when = (a.got && a.at > 0).then(|| date(a.at));
                let secret = a.hidden && !a.got;
                let lost = RwSignal::new(a.icon.is_empty());
                let icon = a.icon;
                view! { <div class="deed up" class:got=a.got style=format!("--n:{}", k.min(12))>
                    <i>{move || if lost.get() { view! { <span class="ico" inner_html=svg("trophy")></span> }.into_any() } else { view! { <img src=icon.clone() alt="" loading="lazy" on:error=move |_| lost.set(true) /> }.into_any() }}</i>
                    <div><b>{if secret { "Secret".into() } else { a.name }}</b><span>{if secret { "Steam keeps this one hidden until you earn it.".into() } else { a.desc }}</span></div>
                    <small>{when}{rare.map(|r| view! { <em>{r}</em> })}</small>
                </div> }
            }).collect_view()}</div>
            {(left > 0).then(|| view! { <button class="btn mre" on:click=move |_| more.set(true)>{format!("Show {left} more")}</button> })}
        }
        .into_any()
    }
}

// ---- game modes

fn sum(m: &Mode) -> String {
    let mut l = vec![];
    if m.hdr {
        l.push("HDR on".to_string())
    }
    if !m.sound.is_empty() {
        l.push(format!("sound to {}", m.sound_name))
    }
    match m.close.as_slice() {
        [] => {}
        [a] => l.push(format!("closes {}", a.1)),
        a => l.push(format!("closes {} programs", a.len())),
    }
    if l.is_empty() {
        return "Off. Set HDR, sound and programs".into();
    }
    let t = l.join(", ");
    t[..1].to_uppercase() + &t[1..]
}

/// What changes on this PC while the game runs.
#[component]
pub fn ModeBox(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let can = Memo::new(move |_| g.with(|g| g.installed && !g.dir.is_empty()));
    let live = Memo::new(move |_| c.snap.with(|s| !s.mode.is_empty() && g.with(|g| g.id == s.mode)));
    let mode = Memo::new(move |_| g.with(|g| g.mode.clone()));
    let open = RwSignal::new(false);
    let pc = RwSignal::new(None::<ModeInfo>);
    let set = move |f: &dyn Fn(&mut Mode)| {
        let (id, mut m) = g.with_untracked(|g| (g.id.clone(), g.mode.clone()));
        f(&mut m);
        put(id, Patch { mode: Some(m), ..Default::default() })
    };
    let flip = move |_| {
        if open.get_untracked() {
            return open.set(false);
        }
        // it opens once it knows its height, or after a moment when Windows takes long to answer
        leptos::task::spawn_local(async move {
            let _ = pc.try_set(api::call::<ModeInfo>("mode_info", api::None_ {}).await.ok());
            let _ = open.try_set(true);
        });
        set_timeout(move || { let _ = open.try_set(true); }, std::time::Duration::from_millis(300));
    };
    let sounds = move || {
        let m = mode.get();
        let mut l = vec![(String::new(), "Leave it as it is".to_string())];
        l.extend(pc.get().unwrap_or_default().sounds);
        if !l.iter().any(|x| x.0 == m.sound) {
            l.push((m.sound.clone(), format!("{}, not connected", m.sound_name)))
        }
        l.into_iter().map(|(id, name)| {
            let (on, t) = ((id == m.sound).to_string(), name.clone());
            view! { <button class="chip" aria-pressed=on title=t on:click=move |_| { let n = if id.is_empty() { String::new() } else { name.trim_end_matches(", not connected").to_string() }; set(&|m| { m.sound = id.clone(); m.sound_name = n.clone() }) }>{name.clone()}</button> }
        }).collect_view()
    };
    let apps = move || {
        let m = mode.get();
        let mut l = m.close.clone();
        l.extend(pc.get().unwrap_or_default().apps.into_iter().filter(|a| !m.close.iter().any(|x| x.0 == a.0)));
        if l.is_empty() {
            return view! { <p class="tde">"No other programs are open. Open one and come back to pick it."</p> }.into_any();
        }
        l.into_iter().map(|a| {
            let on = m.close.iter().any(|x| x.0 == a.0).to_string();
            let t = a.1.clone();
            view! { <button class="chip" aria-pressed=on title=a.0.clone() on:click=move |_| set(&|m| match m.close.iter().position(|x| x.0 == a.0) { Some(i) => drop(m.close.remove(i)), None => m.close.push(a.clone()) })>{t}</button> }
        }).collect_view().into_any()
    };
    move || can.get().then(|| view! {
        <h5>"Game mode"</h5>
        <button class="btn wide gmb" class:on=move || mode.with(|m| m.on()) aria-expanded=move || open.get().to_string() on:click=flip><span class="ico" inner_html=svg("sift")></span><span>{move || if live.get() { "On now, put back when you stop playing".into() } else { mode.with(sum) }}</span><span class="ico go" inner_html=svg("chevD")></span></button>
        <Fold open=open.into()>
            <div class="gmd">
                {move || pc.with(|p| p.as_ref().is_some_and(|p| p.hdr)).then(|| view! { <Switch label="HDR while playing" sub="Turned on for this game, and off again after it" on=Signal::derive(move || mode.with(|m| m.hdr)) set=Callback::new(move |v| set(&|m| m.hdr = v)) /> })}
                <h6>"Play sound through"</h6><div class="chips">{sounds}</div>
                <h6>"Close these first"</h6><div class="chips">{apps}</div>
                <p class="tde">"Everything is put back when the game ends. A program that asks about unsaved work stays open."</p>
            </div>
        </Fold>
    })
}

/// Asks for logos or icons when the player wants them, and again when more are ready.
pub fn marks(c: crate::Ctx) {
    #[derive(serde::Serialize)]
    struct K {
        kind: &'static str,
    }
    let want = Memo::new(move |_| c.snap.with(|s| (s.settings.marks, s.games.len())));
    Effect::new(move |_| {
        let kind = match want.get().0 {
            1 => "i",
            2 => "l",
            _ => return,
        };
        leptos::task::spawn_local(async move {
            if let Ok(m) = api::call::<Marks>("marks", K { kind }).await {
                // the full list may have come first
                if c.marks.with_untracked(|o| o.kind != m.kind || o.have.len() < m.have.len()) {
                    c.marks.set(m)
                }
            }
        })
    });
    api::listen("marks", move |v| {
        if let Ok(m) = serde_wasm_bindgen::from_value::<Marks>(v) {
            c.marks.update(|o| if o.kind == m.kind { o.have.extend(m.have) })
        }
    });
}
/// A game's logo inside a plate, as large as the plate lets it be.
pub fn logo(g: &Game, w: f64, h: f64) -> String {
    format!(r#"<image class="mk lg" href="http://shot.localhost/l/{}" x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" preserveAspectRatio="xMidYMid meet"/>"#, hash(&g.id), -w / 2.0, -h / 2.0)
}
/// A game's icon as part of a node with this radius.
pub fn mark(kind: char, g: &Game, f: Form, r: f64) -> String {
    if kind != 'i' {
        return logo(g, r * 3.0, r * 1.5);
    }
    let (h, q) = (hash(&g.id), r * 0.98);
    let src = format!("http://shot.localhost/i/{h}?2");
    format!(r##"<clipPath id="k{h}"><path d="{}"/></clipPath><g clip-path="url(#k{h})"><image class="mk" href="{src}" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"/></g>"##, shape(f, r - 1.5), -q, -q, q * 2.0, q * 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_well() {
        assert_eq!([0, 5 << 20, 3 << 30, 90_194_313_216, 160 << 30].map(size), ["", "5 MB", "3 GB", "84 GB", "160 GB"]);
        assert_eq!((size(90_300_000_000), size(1_290_000_000_000)), ("84.1 GB".into(), "1,201 GB".into()));
    }

    #[test]
    fn finds_the_room_a_game_needs() {
        let d = |t: &str| Details { min: vec![("Memory".into(), "16 GB".into()), ("Storage".into(), t.into())], ..Default::default() };
        assert_eq!(["60 GB available space", "SSD, 7.5GB", "500 MB", "plenty", "3 disks"].map(|t| room(&d(t))), [Some("60 GB".into()), Some("7.5 GB".into()), Some("500 MB".into()), None, None]);
        let g = Game { installed: true, disk: 3 << 30, ..Default::default() };
        assert_eq!(weight(&g, None), Some(("3 GB".into(), "on your disk")));
        assert_eq!(weight(&Game::default(), Some(&d("60 GB"))), Some(("60 GB".into(), "needed")));
        assert_eq!(weight(&Game { installed: true, ..Default::default() }, Some(&d("60 GB"))), None);
    }

    #[test]
    fn a_mode_tells_what_it_does() {
        let mut m = Mode { hdr: true, ..Default::default() };
        assert_eq!(sum(&m), "HDR on");
        m = Mode { sound: "x".into(), sound_name: "TV".into(), close: vec![("a.exe".into(), "A".into()), ("b.exe".into(), "B".into())], hdr: false };
        assert_eq!(sum(&m), "Sound to TV, closes 2 programs");
        assert!(sum(&Mode::default()).starts_with("Off"));
    }
}

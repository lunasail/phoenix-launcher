//! How sessions ran, guides to look at while playing, the controller's battery and new versions.
use crate::card::{put, sessions};
use crate::util::*;
use crate::{api, ctx, Ctx, Panel};
use leptos::prelude::*;
use shared::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

// ---- performance

/// Averages over several sessions, the long ones count more. Frames, slowest hundredth, degrees, highest degrees.
fn whole(l: &[Session]) -> (f64, f64, f64, u32) {
    let mean = |f: &dyn Fn(&Session) -> f64| {
        let (a, n) = l.iter().filter(|s| f(s) > 0.0).fold((0.0, 0.0), |a, s| (a.0 + f(s) * s.secs.max(1) as f64, a.1 + s.secs.max(1) as f64));
        if n > 0.0 { a / n } else { 0.0 }
    };
    (mean(&|s| s.fps as f64), mean(&|s| s.low as f64), mean(&|s| s.temp as f64), l.iter().map(|s| s.hot).max().unwrap_or(0))
}

/// Asks Windows for frame rates. The player answers Windows' own question.
pub fn allow(c: Ctx, done: RwSignal<Option<bool>>) {
    leptos::task::spawn_local(async move {
        match api::call::<()>("perf_allow", api::None_ {}).await {
            Ok(()) => {
                let _ = done.try_set(Some(true));
                c.say("Done. Sign out of Windows and in again once, then frame rates are counted.")
            }
            Err(e) => c.fail(&e),
        }
    })
}

/// What changed between sessions, and how smooth it was after the last change compared to before it. The oldest session comes first.
fn trend(l: &[Session], notes: &[News]) -> (Vec<(usize, String)>, Option<(f64, String)>) {
    let mut marks: Vec<(usize, String)> = vec![];
    for i in 1..l.len() {
        let (a, b) = (&l[i - 1], &l[i]);
        let mut t: Vec<String> = vec![];
        if !a.driver.is_empty() && !b.driver.is_empty() && a.driver != b.driver {
            t.push(format!("driver {}", b.driver))
        }
        if let Some(n) = notes.iter().filter(|n| n.date > a.start && n.date <= b.start).max_by_key(|n| n.date) {
            t.push(cut(&n.title, 48))
        }
        if !t.is_empty() {
            marks.push((i, t.join(" and ")))
        }
    }
    let said = marks.last().and_then(|(i, t)| {
        let from = marks.iter().rev().nth(1).map(|m| m.0).unwrap_or(0).max(i.saturating_sub(5));
        let (a, b) = (whole(&l[from..*i]).0, whole(&l[*i..]).0);
        (a > 0.0 && b > 0.0).then(|| (b / a - 1.0, t.clone()))
    });
    (marks, said)
}
fn verdict(x: &(f64, String)) -> (&'static str, String) {
    let p = (x.0.abs() * 100.0).round();
    match x.0 {
        v if v >= 0.05 => ("good", format!("{p}% smoother since {}.", x.1)),
        v if v <= -0.05 => ("bad", format!("{p}% less smooth since {}.", x.1)),
        _ => ("", format!("As smooth as before {}.", x.1)),
    }
}

/// Frame rate and temperature of the last sessions.
#[component]
pub fn Perf(g: Memo<Game>, #[prop(default = "How it ran")] title: &'static str) -> impl IntoView {
    let c = ctx();
    let id = g.with_untracked(|g| g.id.clone());
    let l = Memo::new(move |_| { c.snap.with(|s| s.sessions.len()); sessions(&id).into_iter().filter(|s| s.fps > 0.0 || s.temp > 0).take(12).collect::<Vec<_>>() });
    let runs = Memo::new(move |_| l.with(|l| { let mut v: Vec<Session> = l.iter().filter(|s| s.fps > 0.0).cloned().collect(); v.reverse(); v }));
    // patches only matter when there is something to compare
    let notes = if runs.with_untracked(|r| r.len() > 1) { crate::alive::pulse(g, 200) } else { RwSignal::new(None) };
    let way = Memo::new(move |_| runs.with(|r| notes.with(|n| trend(r, n.as_ref().map(|n| n.patches.as_slice()).unwrap_or(&[])))));
    let ok = RwSignal::new(None::<bool>);
    leptos::task::spawn_local(async move {
        let _ = ok.try_set(api::call::<bool>("perf_state", api::None_ {}).await.ok());
    });
    let hint = move || (ok.get() == Some(false)).then(|| view! { <p class="tde">"Frame rates need one yes from Windows. "<button class="lk" on:click=move |_| { crate::panels::turn_to(0); c.open(Panel::Settings) }>"Set it up in Settings"</button></p> });
    move || {
        let l = l.get();
        if !c.snap.with(|s| s.settings.perf) && l.is_empty() || !g.with(|g| g.installed) && l.is_empty() {
            return ().into_any();
        }
        if l.is_empty() {
            return view! { <h5>{title}</h5><p class="tde">"The frame rate and temperature of each session show up here after you play."</p>{hint} }.into_any();
        }
        let (fps, low, temp, hot) = whole(&l);
        let top = l.iter().map(|s| s.fps).fold(1.0f32, f32::max) as f64;
        let any = fps > 0.0;
        view! {
            <h5>{title}</h5>
            <div class="pf-h">
                {any.then(|| view! { <div><b>{format!("{fps:.0}")}</b><small>"frames a second"</small></div><div><b>{format!("{low:.0}")}</b><small>"in the slowest moments"</small></div> })}
                {(temp > 0.0).then(|| view! { <div><b>{format!("{temp:.0}°")}</b><small>{format!("graphics card, {hot}° at most")}</small></div> })}
            </div>
            {way.with(|w| w.1.as_ref().map(verdict)).map(|(k, t)| view! { <p class=format!("pf-w {k}") title="Other graphics settings change this too"><i></i>{t}</p> })}
            <div class="pf-l" class:cool=!any>{l.into_iter().enumerate().map(|(n, s)| {
                let mark = runs.with(|r| r.iter().position(|x| x.start == s.start)).and_then(|i| way.with(|w| w.0.iter().find(|m| m.0 == i).map(|m| m.1.clone())));
                let tip = if s.fps > 0.0 { format!("{}: {:.0} frames a second, {:.0} in the slowest moments, {}° on average, {}° at most", date(s.start), s.fps, s.low, s.temp, s.hot) } else { format!("{}: {}° on average, {}° at most", date(s.start), s.temp, s.hot) };
                view! { <div class="pf-r" title=tip style=format!("--n:{n};--v:{:.3};--w:{:.3}", s.fps as f64 / top, s.low as f64 / top)>
                    <span>{date(s.start)}</span>
                    {any.then(|| view! { <div class="pf-b">{(s.fps > 0.0).then(|| view! { <i></i><u></u> })}</div><b>{if s.fps > 0.0 { format!("{:.0} fps", s.fps) } else { "–".into() }}</b> })}
                    <em>{if s.temp > 0 { format!("{}°", s.temp) } else { String::new() }}</em>
                </div>{mark.map(|m| view! { <div class="pf-m">{m[..1].to_uppercase() + &m[1..]}</div> })} }
            }).collect_view()}</div>
            {any.then(|| view! { <p class="pf-k">"The mark on each bar is the slowest hundredth of that session."</p> })}
            {hint}
        }
        .into_any()
    }
}

// ---- guide

pub fn open_guide(c: Ctx, id: String) {
    leptos::task::spawn_local(async move {
        if let Err(e) = api::call::<()>("guide_open", api::Id { id }).await {
            c.fail(&e)
        }
    })
}
/// The name of what is pinned: the site, or the picture's file name.
fn called(g: &str) -> String {
    match g.split_once(":\\") {
        Some(_) => g.rsplit('\\').next().unwrap_or("").to_string(),
        None => g.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split('/').next().unwrap_or("").to_string(),
    }
}
/// A web address by the look of it. Windows' side looks closer before it opens anything.
fn address(t: &str) -> Option<String> {
    let t = t.trim();
    (t.contains('.') && !t.contains(char::is_whitespace) && t.len() < 2000).then(|| t.to_string())
}

/// A map or guide for this game, in a small window that stays above it.
#[component]
pub fn Guide(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let id = move || g.with_untracked(|g| g.id.clone());
    let at = Memo::new(move |_| g.with(|g| g.guide.clone()));
    let pin = move |v: String| put(id(), Patch { guide: Some(v), ..Default::default() });
    let field = NodeRef::<leptos::html::Input>::new();
    let take = move || {
        let Some(i) = field.get_untracked() else { return };
        match address(&i.value()) {
            Some(v) => pin(v),
            None if i.value().trim().is_empty() => {
                let _ = i.focus();
                c.say("Paste the web address of a map or guide first.")
            }
            None => c.fail("A map or guide needs a web address, like example.com/map."),
        }
    };
    let pick = move |_| leptos::task::spawn_local(async move {
        if let Ok(Some(f)) = api::call::<Option<String>>("guide_pick", api::None_ {}).await {
            pin(f)
        }
    });
    move || {
        let v = at.get();
        if v.is_empty() {
            return view! {
                <h5>"Map or guide"</h5>
                <div class="gd-n"><input placeholder="Paste a web address" spellcheck="false" aria-label="Web address of a map or guide" node_ref=field on:keydown=move |e| if e.key() == "Enter" { e.prevent_default(); take() } />
                    <button class="btn" on:click=move |_| take()>"Add"</button><button class="btn" on:click=pick><span class="ico" inner_html=svg("image")></span>"Picture"</button></div>
            }.into_any();
        }
        view! {
            <h5>"Map or guide"</h5>
            <div class="gd-p"><button class="btn gd-o" on:click=move |_| open_guide(c, id())><span class="ico" inner_html=svg("map")></span><span>{called(&v)}</span></button>
                <button class="btn" title="Open it in your browser" on:click=move |_| api::send("guide_out", api::Id { id: id() })>"Browser"</button>
                <button class="btn" on:click=move |_| pin(String::new())>"Remove"</button></div>
        }.into_any()
    }
}

/// The page of a pinned picture: drag it around, zoom with the wheel.
#[component]
pub fn Sheet(key: String) -> impl IntoView {
    let at = RwSignal::new((0.0f64, 0.0f64, 1.0f64));
    let hold = StoredValue::new(None::<(f64, f64)>);
    let lost = RwSignal::new(false);
    let zoom = move |f: f64, px: f64, py: f64| at.update(|a| {
        let k = (a.2 * f).clamp(1.0, 14.0);
        *a = if k <= 1.0 { (0.0, 0.0, 1.0) } else { (px - (px - a.0) * k / a.2, py - (py - a.1) * k / a.2, k) };
    });
    let mid = || (window().inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(480.0) / 2.0, window().inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(700.0) / 2.0);
    let step = move |f: f64| { let (x, y) = mid(); zoom(f, x, y) };
    let menu = window_event_listener(leptos::ev::contextmenu, |e| e.prevent_default());
    on_cleanup(move || menu.remove());
    view! {
        <div class="gd-w" on:wheel=move |e| { e.prevent_default(); zoom((-e.delta_y().clamp(-120.0, 120.0) * 0.0022).exp(), e.client_x() as f64, e.client_y() as f64) }
            on:pointerdown=move |e| { hold.set_value(Some((e.client_x() as f64, e.client_y() as f64))); let _ = e.current_target().unwrap().unchecked_into::<web_sys::Element>().set_pointer_capture(e.pointer_id()); }
            on:pointermove=move |e| if let Some((x, y)) = hold.get_value() { let (nx, ny) = (e.client_x() as f64, e.client_y() as f64); at.update(|a| { a.0 += nx - x; a.1 += ny - y }); hold.set_value(Some((nx, ny))) }
            on:pointerup=move |_| hold.set_value(None) on:pointercancel=move |_| hold.set_value(None) on:dblclick=move |e| zoom(2.0, e.client_x() as f64, e.client_y() as f64)>
            <img src=format!("http://shot.localhost/g/{key}") alt="Your map or guide" draggable="false" on:error=move |_| lost.set(true) style=move || { let (x, y, k) = at.get(); format!("transform:translate({x:.1}px,{y:.1}px) scale({k:.3})") } />
        </div>
        {move || lost.get().then(|| view! { <p class="gd-e">"This picture isn't there any more. Add another one in Phoenix."</p> })}
        <div class="gd-z"><button class="ib" aria-label="Zoom out" inner_html=svg("minus") on:click=move |_| step(0.7)></button><button class="ib" aria-label="Show all of it" inner_html=svg("fit") on:click=move |_| at.set((0.0, 0.0, 1.0))></button><button class="ib" aria-label="Zoom in" inner_html=svg("add") on:click=move |_| step(1.43)></button></div>
    }
}

// ---- battery

fn charge(p: &Power) -> String {
    match (p.rough, p.pct) {
        (true, 0..=9) => "Nearly empty".into(),
        (true, 10..=39) => "Low".into(),
        (true, 40..=79) => "Half full".into(),
        (true, _) => "Full".into(),
        (_, n) => format!("{n}%"),
    }
}
/// How full the controller is. Only looked at while this is on screen.
#[component]
pub fn Battery() -> impl IntoView {
    let c = ctx();
    let p = RwSignal::new(None::<Power>);
    let told = StoredValue::new(false);
    let ask = move || leptos::task::spawn_local(async move {
        let Ok(n) = api::call::<Option<Power>>("power", api::None_ {}).await else { return };
        let low = n.is_some_and(|n| !n.plugged && n.pct <= 15);
        if low && told.try_get_value() == Some(false) {
            c.say("Your controller's battery is nearly empty.")
        }
        let _ = (told.try_set_value(low), p.try_set(n));
    });
    ask();
    if let Ok(h) = set_interval_with_handle(ask, Duration::from_secs(45)) {
        on_cleanup(move || h.clear())
    }
    move || p.get().map(|p| view! {
        <span class="bt-b" class:low=!p.plugged && p.pct <= 25 title="Your controller">
            <svg viewBox="0 0 30 16" aria-hidden="true"><rect x="1" y="1" width="25" height="14" rx="4" fill="none" stroke="currentColor" stroke-width="2"/><rect x="4" y="4" width=format!("{:.1}", 19.0 * p.pct.max(6) as f64 / 100.0) height="8" rx="2" fill="currentColor"/><path d="M28 6v4" stroke="currentColor" stroke-width="2.500" stroke-linecap="round"/></svg>
            {charge(&p)}{p.plugged.then_some(", charging")}
        </span>
    })
}

// ---- new versions

/// `force` doesn't wait for a running game to be closed.
pub fn update_now(c: Ctx, force: bool) {
    #[derive(serde::Serialize)]
    struct F {
        force: bool,
    }
    leptos::task::spawn_local(async move {
        match api::call::<()>("update_now", F { force }).await {
            Ok(()) => c.say("Updating. Phoenix comes back in a moment."),
            Err(e) => c.fail(&e),
        }
    })
}
/// In the title bar, once a new version only has to be put in place.
#[component]
pub fn Fresh() -> impl IntoView {
    let c = ctx();
    let u = Memo::new(move |_| c.snap.with(|s| s.update.clone()));
    let open = RwSignal::new(false);
    let busy = Memo::new(move |_| c.now.with(|n| n.is_some()));
    move || u.with(|u| u.ready).then(|| view! {
        <div class="fr-w">
            <button class="fr-b nu-b" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)><span class="ico" inner_html=svg("down")></span><span>"Update ready"</span></button>
            {move || open.get().then(|| view! {
                <div class="fr-x" on:click=move |_| open.set(false)></div>
                <div class="fr-d nu-d" role="dialog" aria-label="New version">
                    <h4>{move || format!("Phoenix {}", u.with(|u| u.version.clone()))}</h4>
                    <ul>{move || u.with(|u| u.notes.clone()).into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul>
                    <button class="act" on:click=move |_| { open.set(false); update_now(c, busy.get_untracked()) }>{move || if busy.get() { "Force update" } else { "Restart and update" }}</button>
                    <p>{move || if busy.get() { "A game is running, so the update waits. Force it to update right now: your game stays open and its time keeps counting." } else { "Takes a few seconds. Or leave it: Phoenix updates by itself while its window is closed." }}</p>
                </div>
            })}
        </div>
    })
}
/// The version and the button that looks for a newer one, in the settings.
#[component]
pub fn Version() -> impl IntoView {
    let c = ctx();
    let busy = RwSignal::new(false);
    let u = Memo::new(move |_| c.snap.with(|s| (s.version.clone(), s.update.clone())));
    let look = move |_| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            if let Err(e) = api::call::<()>("update_check", api::None_ {}).await {
                c.fail(&e)
            }
            let _ = busy.try_set(false);
        })
    };
    let say = move || u.with(|(_, u)| match (u.version.is_empty(), u.ready, now() - u.at) {
        (false, true, _) => format!("{} is here and ready to go.", u.version),
        (false, ..) => format!("{} is out.", u.version),
        (_, _, _) if u.at == 0 => "Phoenix looks for a newer one twice a day.".into(),
        (_, _, s) if s < 120 => "This is the newest.".into(),
        (_, _, s) if s < 7200 => format!("This is the newest, looked {} minutes ago.", s / 60),
        (_, _, s) => format!("This is the newest, looked {} hours ago.", s / 3600),
    });
    let game = Memo::new(move |_| c.now.with(|n| n.is_some()));
    view! {
        <div class="row"><div><b>{move || format!("Phoenix {}", u.with(|u| u.0.clone()))}</b><small>{say}</small></div>
            {move || if u.with(|u| u.1.ready) { view! { <button class="btn" disabled=move || game.get() on:click=move |_| update_now(c, false)><span class="ico" inner_html=svg("down")></span>"Restart and update"</button> }.into_any() } else {
                view! { <button class="btn" class:spin=move || busy.get() disabled=move || busy.get() on:click=look><span class="ico" inner_html=svg("sync")></span>{move || if busy.get() { "Looking…" } else { "Look now" }}</button> }.into_any() }}</div>
        {move || (game.get() && u.with(|u| u.1.ready)).then(|| view! { <div class="row"><div><b>"Force update"</b><small>"The update waits until your game is closed. This does it right now: Phoenix restarts, your game stays open and its time keeps counting."</small></div>
            <button class="btn" on:click=move |_| update_now(c, true)>"Force update"</button></div> })}
        {move || Some(u.with(|u| u.1.notes.clone())).filter(|n| !n.is_empty()).map(|n| view! { <div class="row col"><div><b>"What's new"</b></div><ul class="nu-n">{n.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul></div> })}
    }
}

/// The number of the picture this window shows, when it's a guide.
pub fn sheet_key() -> Option<String> {
    let h = window().location().hash().ok()?;
    h.strip_prefix("#guide:").map(|k| k.chars().filter(|c| c.is_ascii_digit()).collect())
}
/// Settings for the frame rates.
#[component]
pub fn Frames() -> impl IntoView {
    let c = ctx();
    let ok = RwSignal::new(None::<bool>);
    let asked = RwSignal::new(None::<bool>);
    leptos::task::spawn_local(async move {
        let _ = ok.try_set(api::call::<bool>("perf_state", api::None_ {}).await.ok());
    });
    move || (c.snap.with(|s| s.settings.perf) && ok.get() == Some(false)).then(|| view! {
        <div class="row"><div><b>"Frame rates need a yes from Windows"</b><small>{move || if asked.get().is_some() { "Done. Sign out of Windows and in again once." } else { "It adds your account to Windows' own Performance Log Users group. Temperatures work without it." }}</small></div>
            {move || asked.get().is_none().then(|| view! { <button class="btn" on:click=move |_| allow(c, asked)>"Allow it"</button> })}</div>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_weighed_against_before() {
        let s = |start: i64, fps: f32, driver: &str| Session { start, secs: 3600, fps, low: fps / 2.0, driver: driver.into(), ..Default::default() };
        let l = [s(10, 100.0, "1"), s(20, 100.0, "1"), s(30, 80.0, "2"), s(40, 80.0, "2")];
        let (m, v) = trend(&l, &[]);
        assert_eq!((m, verdict(&v.unwrap())), (vec![(2, "driver 2".to_string())], ("bad", "20% less smooth since driver 2.".to_string())));
        let n = [News { title: "Patch 9".into(), date: 35, ..Default::default() }];
        assert_eq!(verdict(&trend(&l, &n).1.unwrap()).1, "As smooth as before Patch 9.");
        assert!(trend(&l[..2], &[]).1.is_none() && trend(&[], &n).1.is_none());
    }

    #[test]
    fn long_sessions_count_more() {
        let s = |fps: f32, low: f32, temp: u32, secs: u64| Session { fps, low, temp, hot: temp + 9, secs, ..Default::default() };
        let (f, l, t, h) = whole(&[s(100.0, 60.0, 70, 300), s(40.0, 20.0, 60, 100), s(0.0, 0.0, 0, 9000)]);
        assert_eq!((f.round(), l.round(), t.round(), h), (85.0, 50.0, 68.0, 79));
        assert_eq!(whole(&[]).0, 0.0);
    }

    #[test]
    fn guides_are_named_by_their_place() {
        assert_eq!((called("https://www.ign.com/maps/x"), called("C:\\Maps\\world.png"), called("wiki.gg/a")), ("ign.com".into(), "world.png".into(), "wiki.gg".into()));
        assert!(address("ign.com/maps").is_some() && address("a map").is_none() && address("map").is_none());
    }

    #[test]
    fn battery_in_words() {
        let p = |pct, rough| Power { pct, rough, plugged: false };
        assert_eq!([p(5, true), p(25, true), p(100, true), p(64, false)].map(|p| charge(&p)), ["Nearly empty", "Low", "Full", "64%"]);
    }
}
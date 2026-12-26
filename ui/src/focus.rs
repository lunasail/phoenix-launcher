//! Focus: one game fills the window. Everything else waits in the four corners.
use crate::card::*;
use crate::extras::{size, weight, Mypics, Trophies};
use crate::parts::*;
use crate::util::*;
use crate::{anim, cal, ctx, edit, panels, quest, Ctx, Panel};
use leptos::prelude::*;
use shared::*;
use std::time::Duration;
use wasm_bindgen::JsCast;

const SHELVES: [&str; 7] = ["Playing", "Live and endless", "Paused", "Not started", "Finished", "Not on this PC", "Wishlist"];

/// Which stretch of the bar at the bottom a game belongs to.
fn shelf(g: &Game, t: i64) -> usize {
    match g.progress(t) {
        "Watching" => 6,
        _ if !g.installed => if quest::waiting(g, t / 86400) && g.minutes() == 0 { 6 } else { 5 },
        "Finished" => 4,
        "Live" | "Endless" => 1,
        _ if g.live() && g.minutes() > 0 => 1,
        "Paused" => 2,
        "Not started" | "Abandoned" => 3,
        _ => 0,
    }
}
/// Every game in the order the arrows walk through them, with its shelf.
fn order(games: &[Game], t: i64, hide: bool, keep: &[String]) -> Vec<(String, usize)> {
    let mut v: Vec<(usize, &Game)> = games.iter().filter(|g| (!g.hidden && (g.installed || !hide)) || keep.contains(&g.id)).map(|g| (shelf(g, t), g)).collect();
    let out = |g: &Game| g.launches.iter().map(|l| l.day).min().or(g.tbc.as_ref().map(|t| t.until)).unwrap_or(i64::MAX);
    v.sort_by(|(i, a), (j, b)| {
        i.cmp(j).then_with(|| match i {
            5 => b.minutes().cmp(&a.minutes()).then(a.title.cmp(&b.title)),
            6 => out(a).cmp(&out(b)).then(a.title.cmp(&b.title)),
            _ => b.last.cmp(&a.last).then(b.minutes().cmp(&a.minutes())).then(a.title.cmp(&b.title)),
        })
    });
    v.into_iter().map(|(k, g)| (g.id.clone(), k)).collect()
}
/// Each shelf in use: which one, where it starts, how many games.
fn stretches(l: &[(String, usize)]) -> Vec<(usize, usize, usize)> {
    let mut v: Vec<(usize, usize, usize)> = vec![];
    for (i, x) in l.iter().enumerate() {
        match v.last_mut() {
            Some(s) if s.0 == x.1 => s.2 += 1,
            _ => v.push((x.1, i, 1)),
        }
    }
    v
}
/// How well a title answers what was typed, 0 when it doesn't.
fn hit(title: &str, q: &str) -> u8 {
    let t = title.to_lowercase();
    if t.starts_with(q) {
        3
    } else if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(q)) {
        2
    } else {
        t.contains(q) as u8
    }
}
fn letter(title: &str) -> char {
    title.chars().next().map(|c| c.to_ascii_uppercase()).filter(|c| c.is_ascii_alphabetic()).unwrap_or('#')
}
/// The best picture for a whole window, and whether it's too small to be shown sharp.
pub fn scene(g: &Game) -> (String, bool) {
    let i = g.info.clone().unwrap_or_default();
    if g.own_art && !i.hero.is_empty() {
        (i.hero, false)
    } else if !i.wide.is_empty() {
        (i.wide, false)
    } else if !i.hero.is_empty() {
        (i.hero, true)
    } else {
        (i.cover, true)
    }
}
pub fn cover(g: &Game) -> String {
    g.info.as_ref().map(|i| if i.cover.is_empty() { i.hero.clone() } else { i.cover.clone() }).unwrap_or_default()
}
fn say(g: &Game) -> String {
    let h = hours(g.minutes());
    match (g.launches.iter().map(|l| l.day).min(), &g.tbc) {
        (Some(d), _) if d * 86400 > now() => return format!("Out {}", full_date(d * 86400 + 43200)),
        (None, Some(t)) if !t.text.is_empty() => return t.text.clone(),
        _ => {}
    }
    match (g.minutes(), g.last, g.installed) {
        (0, _, true) => "Not played yet".into(),
        (0, _, false) => place(g),
        (_, _, false) => format!("{h}. {}", place(g)),
        (_, 0, _) => h,
        _ => format!("{h}, last played {}", ago(g.last)),
    }
}
fn typing() -> bool {
    document().active_element().is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA"))
}

#[component]
pub fn Focus() -> impl IntoView {
    let c = ctx();
    let g = game();
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let list = Memo::new(move |_| {
        let keep = c.pins.with(|p| c.sel.with(|s| p.iter().filter(|x| *x == s).cloned().collect::<Vec<_>>()));
        c.snap.with(|s| order(&s.games, now(), s.settings.hide_un, &keep))
    });
    let parts = Memo::new(move |_| list.with(|l| stretches(l)));
    let at = Memo::new(move |_| id.with(|i| list.with(|l| l.iter().position(|x| x.0 == *i))).unwrap_or(0));
    let way = StoredValue::new(1.0);
    let to = move |n: usize| {
        let here = at.get_untracked();
        if let Some(i) = list.with_untracked(|l| l.get(n).map(|x| x.0.clone())) {
            if c.sel.with_untracked(|s| *s != i) {
                way.set_value(if n >= here { 1.0 } else { -1.0 });
                c.sel.set(i)
            }
        }
    };
    let step = move |d: isize| {
        let n = list.with_untracked(|l| l.len()) as isize;
        if n > 1 {
            to((at.get_untracked() as isize + d).rem_euclid(n) as usize);
            way.set_value(d.signum() as f64)
        }
    };
    let find = move |i: &str| c.snap.with_untracked(|s| s.games.iter().find(|g| g.id == i).cloned());

    // ---- the picture behind everything: two at most, the new one fades in over the old one
    let shots = RwSignal::new(Vec::<(u32, Game, f64)>::new());
    let look = Memo::new(move |_| g.with(|g| (g.id.clone(), scene(g), g.installed)));
    let turn = StoredValue::new(0u32);
    Effect::new(move |_| {
        let (i, ..) = look.get();
        if i.is_empty() {
            return;
        }
        let n = turn.get_value() + 1;
        turn.set_value(n);
        let put = move || {
            if turn.try_get_value() != Some(n) {
                return;
            }
            let d = way.get_value();
            shots.update(|s| {
                s.push((n, g.get_untracked(), d));
                let k = s.len().saturating_sub(2);
                s.drain(..k);
            });
            set_timeout(move || { let _ = shots.try_update(|s| s.retain(|x| x.0 >= n)); }, Duration::from_millis(900));
        };
        // holding an arrow down skips the pictures in between
        if shots.with_untracked(|s| s.is_empty()) { put() } else { set_timeout(put, Duration::from_millis(90)) }
    });
    let shot = move |(_, g, d): (u32, Game, f64)| {
        let (url, soft) = scene(&g);
        let tint = color(g.genre());
        let art = cover(&g);
        let (bare, away, genre) = (RwSignal::new(url.is_empty()), !g.installed, g.genre().to_string());
        view! {
            <div class="fl" class:away=away class:soft=soft style=format!("--x:{d};--c:{tint}")>
                {move || if bare.get() { view! { <i class="fgl" inner_html=svg(&genre)></i> }.into_any() } else {
                    view! { <img src=url.clone() alt="" draggable="false" on:error=move |_| bare.set(true) /> }.into_any() }}
                {(soft && !art.is_empty()).then(|| view! { <img class="fcv" src=art alt="" draggable="false" /> })}
            </div>
        }
    };
    // the picture leans away from the pointer, a little
    let back = NodeRef::<leptos::html::Div>::new();
    let lean = StoredValue::new(([0.0f64; 2], [0.0f64; 2], [0.0f64; 2], false, 0.0));
    fn glide(back: NodeRef<leptos::html::Div>, lean: StoredValue<([f64; 2], [f64; 2], [f64; 2], bool, f64)>) {
        anim::next_frame(move || {
            let Some((mut p, mut v, aim, _, t)) = lean.try_get_value() else { return };
            let n = anim::clock();
            let dt = ((n - t) / 1000.0).clamp(0.001, 0.05);
            for i in 0..2 {
                anim::spring(&mut p[i], &mut v[i], aim[i], 5.0, dt);
            }
            let rest = (0..2).all(|i| (p[i] - aim[i]).abs() < 0.004 && v[i].abs() < 0.02);
            lean.set_value((p, v, aim, !rest, n));
            if let Some(b) = back.get_untracked() {
                let _ = web_sys::HtmlElement::style(&b).set_property("transform", &format!("translate3d({:.1}px,{:.1}px,0)", p[0] * -26.0, p[1] * -16.0));
            }
            if !rest {
                glide(back, lean)
            }
        })
    }
    let follow = move |e: web_sys::PointerEvent| {
        if anim::calm() || c.panel.with_untracked(|p| *p != Panel::None) {
            return;
        }
        let (w, h) = (window().inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1.0), window().inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(1.0));
        let (p, v, _, on, t) = lean.get_value();
        lean.set_value((p, v, [e.client_x() as f64 / w - 0.5, e.client_y() as f64 / h - 0.5], true, if on { t } else { anim::clock() }));
        if !on {
            glide(back, lean)
        }
    };

    // ---- keys and wheel
    // search opens over whatever is there
    let open = Memo::new(move |old: Option<&Panel>| c.panel.with(|p| if matches!(p, Panel::Search | Panel::Craft) { old.cloned().unwrap_or(Panel::None) } else { p.clone() }));
    let study = Memo::new(move |_| open.with(|p| *p == Panel::Study));
    let paged = Memo::new(move |_| !matches!(open.get(), Panel::None | Panel::Study | Panel::Character));
    let tab = RwSignal::new(0usize);
    let typed = RwSignal::new((String::new(), 0u32));
    let shelf_step = move |d: isize| {
        let here = at.get_untracked();
        parts.with_untracked(|p| {
            let k = p.iter().rposition(|s| s.1 <= here).unwrap_or(0) as isize;
            if let Some(s) = p.get((k + d).rem_euclid(p.len().max(1) as isize) as usize) {
                to(s.1)
            }
        })
    };
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if typing() || e.ctrl_key() || e.alt_key() || e.meta_key() || c.atlas.get_untracked() {
            return;
        }
        let k = e.key();
        match (c.panel.get_untracked(), k.as_str()) {
            (Panel::Study, "ArrowRight") => tab.update(|t| *t = (*t + 1) % TOPICS.len()),
            (Panel::Study, "ArrowLeft") => tab.update(|t| *t = (*t + TOPICS.len() - 1) % TOPICS.len()),
            (Panel::Study, "ArrowUp") => c.open(Panel::None),
            (Panel::None, "ArrowRight") => step(1),
            (Panel::None, "ArrowLeft") => step(-1),
            (Panel::None, "ArrowDown") => c.open(Panel::Study),
            (Panel::None, "PageDown") => shelf_step(1),
            (Panel::None, "PageUp") => shelf_step(-1),
            (Panel::None, "Home") => to(0),
            (Panel::None, "Backspace") => typed.update(|t| { let _ = t.0.pop(); }),
            (Panel::None, _) if k.chars().count() == 1 && (k != " " || typed.with_untracked(|t| !t.0.is_empty())) => {
                typed.update(|t| {
                    t.0.push_str(&k.to_lowercase());
                    t.1 += 1
                });
                let (q, n) = typed.get_untracked();
                set_timeout(move || if typed.try_with_untracked(|t| t.1 == n) == Some(true) { typed.update(|t| t.0.clear()) }, Duration::from_millis(1100));
                let best = c.snap.with_untracked(|s| {
                    let by: std::collections::HashMap<&str, &str> = s.games.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect();
                    list.with_untracked(|l| l.iter().enumerate().map(|(i, x)| (hit(by.get(x.0.as_str()).unwrap_or(&""), &q), i)).filter(|x| x.0 > 0).max_by_key(|x| (x.0, std::cmp::Reverse(x.1))))
                });
                if let Some((_, i)) = best {
                    to(i)
                }
            }
            _ => return,
        }
        e.prevent_default();
    });
    on_cleanup(move || keys.remove());
    let rolled = StoredValue::new(0.0);
    let wheel = move |e: web_sys::WheelEvent| {
        let t = anim::clock();
        if c.panel.with_untracked(|p| *p == Panel::None) && e.delta_y().abs() > 3.0 && t - rolled.get_value() > 230.0 {
            rolled.set_value(t);
            step(e.delta_y().signum() as isize)
        }
    };
    let zip = Memo::new(move |_| c.boom.with(|b| b.is_some()));

    // ---- the middle
    let words = move || {
        let t = g.with(|g| g.title.clone());
        let cls = match t.chars().count() { 0..=16 => "", 17..=30 => "lg", _ => "xl" };
        view! { <h1 class=cls>{t.split_whitespace().enumerate().map(|(i, w)| view! { <span style=format!("--d:{}", i.min(9))>{w.to_string()}</span>" " }).collect_view()}</h1> }
    };
    let line = Memo::new(move |_| g.with(say));
    let playing = Memo::new(move |_| c.now.with(|n| n.as_ref().filter(|n| id.with(|i| n.id == *i)).map(|n| n.state.clone())));
    let middle = move || {
        if id.get().is_empty() {
            return view! { <p>"Nothing to show yet."</p> }.into_any();
        }
        view! {
            {words}
            <p>{move || match playing.get().as_deref() { Some("on") => "Playing now".into(), Some(_) => "Running, the clock is waiting".into(), None => line.get() }}{move || g.with(|g| weight(g, None)).map(|(n, t)| format!(". {n} {t}"))}</p>
            <crate::join::Loose g=g />
            <crate::friends::Playing g=g />
            <div class="fac"><Act g=g word="Play" /><button class="flk" on:click=move |_| c.open(Panel::Study)>"Details"</button></div>
        }
        .into_any()
    };

    // ---- the neighbours, half hidden at the sides
    let near = move |d: isize| {
        Memo::new(move |_| {
            let i = list.with(|l| if l.len() < 2 { None } else { l.get((at.get() as isize + d).rem_euclid(l.len() as isize) as usize).map(|x| x.0.clone()) })?;
            c.snap.with(|s| s.games.iter().find(|g| g.id == i).map(|g| (g.title.clone(), cover(g), g.installed, color(g.genre()))))
        })
    };
    let peek = move |d: isize, cls: &'static str, word: &'static str| {
        let m = near(d);
        move || m.get().map(|(t, a, on, tint)| view! {
            <button class=format!("fpk {cls}") class:away=!on style=format!("--c:{tint}") aria-label=format!("{word}: {t}") on:click=move |_| step(d)>
                {(!a.is_empty()).then(|| view! { <img src=a alt="" draggable="false" /> })}<span>{t.clone()}</span>
            </button>
        })
    };

    // ---- the bar of games at the bottom
    let tip = RwSignal::new(None::<(usize, f64)>);
    let now_in = Memo::new(move |_| { let i = at.get(); parts.with(|p| p.iter().rposition(|s| s.1 <= i).unwrap_or(0)) });
    let bar = move || {
        parts.get().into_iter().enumerate().map(|(n, (k, from, len))| {
            let on = Memo::new(move |_| now_in.get() == n);
            let spot = move |e: &web_sys::PointerEvent| {
                let r = event_current(e).get_bounding_client_rect();
                let f = ((e.client_x() as f64 - r.left()) / r.width().max(1.0)).clamp(0.0, 0.9999);
                (from + (f * len as f64) as usize, r.left() + (((f * len as f64).floor() + 0.5) / len as f64) * r.width())
            };
            view! {
                <div class="fsg" class:on=move || on.get() class:un={k >= 5} style=format!("--g:{}", 8.0 + (len as f64).sqrt() * 3.0)>
                    <button class="fsn" on:click=move |_| to(from)>{SHELVES[k]}<em>{len}</em></button>
                    {move || on.get().then(|| view! {
                        <div class="fsl" class:solid={len > 90} style=format!("--n:{len}") role="slider" aria-label=format!("{} games", SHELVES[k]) aria-valuemin="1" aria-valuemax=len.to_string() aria-valuenow=move || (at.get().saturating_sub(from) + 1).to_string()
                            on:pointerdown=move |e| { let _ = event_current(&e).set_pointer_capture(e.pointer_id()); to(spot(&e).0) }
                            on:pointermove=move |e| { let (i, x) = spot(&e); tip.set(Some((i, x))); if e.buttons() & 1 == 1 { to(i) } }
                            on:pointerleave=move |_| tip.set(None)>
                            <i class="ftk"></i>
                            {move || tip.get().filter(|t| t.0 >= from && t.0 < from + len).map(|t| view! { <i class="fhv" style=format!("--i:{}", t.0 - from)></i> })}
                            <i class="ftb" style=move || format!("--i:{}", at.get().saturating_sub(from).min(len - 1))></i>
                        </div>
                    })}
                </div>
            }
        }).collect_view()
    };
    let hint = move || {
        let (i, x) = tip.get()?;
        let g = find(&list.with(|l| l.get(i).map(|x| x.0.clone()))?)?;
        let a = g.info.as_ref().map(|i| if i.hero.is_empty() { i.cover.clone() } else { i.hero.clone() }).unwrap_or_default();
        let w = window().inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1000.0);
        Some(view! { <div class="ftip" style=format!("left:{:.0}px;--c:{}", x.clamp(105.0, w - 105.0), color(g.genre()))><i>{(!a.is_empty()).then(|| view! { <img src=a alt="" /> })}</i><b>{g.title.clone()}</b></div> })
    };

    // pages grow out of the corner they belong to
    let is = move |p: Panel| Signal::derive(move || open.get() == p);
    let of = Memo::new(move |old: Option<&Option<String>>| match c.panel.get() {
        Panel::Add(x) => x,
        _ => old.cloned().flatten(),
    });
    let head = move |t: &'static str| view! { <header class="fph"><button class="fbk" aria-label="Back" on:click=move |_| c.open(Panel::None)><span class="ico" inner_html=svg("back")></span></button><h2>{t}</h2></header> };
    view! {
        <div class="fz" class:dt=move || study.get() class:pg1=move || paged.get() class:zip=move || zip.get() on:pointermove=follow on:wheel=wheel>
            <div class="fmain" prop:inert=move || paged.get()>
                <div class="fbg" node_ref=back><For each=move || shots.get() key=|s| s.0 children=shot /></div>
                <div class="fsh"></div>
                <div class="fin" prop:inert=move || study.get()>{middle}</div>
                <div class="fsd" prop:inert=move || study.get()>{peek(-1, "l", "Previous")}{peek(1, "r", "Next")}</div>
                <Layer open=Signal::derive(move || study.get()) cls="fst"><Story g=g id=id tab=tab /></Layer>
                <nav class="fsb" aria-label="All games">{bar}</nav>
                {hint}
                {move || Some(typed.with(|t| t.0.clone())).filter(|t| !t.is_empty()).map(|t| view! { <div class="fty" role="status">{t}</div> })}
                <Corners go=Callback::new(to) list=list at=at />
            </div>
            <Layer open=is(Panel::Library) cls="fpg bl">{head("Library")}<Names /></Layer>
            <Layer open=is(Panel::Calendar) cls="fpg tl">{head("Calendar")}<cal::Calendar /></Layer>
            <Layer open=is(Panel::Friends) cls="fpg tl">{head("Friends")}<crate::friends::Page /></Layer>
            <Layer open=is(Panel::Settings) cls="fpg br">{head("Settings")}<panels::Settings_ page=true /></Layer>
            <Layer open=is(Panel::Edit) cls="fpg mid"><div class="edx"><edit::Edit /></div></Layer>
            <Layer open=Signal::derive(move || matches!(open.get(), Panel::Add(_))) cls="fpg bl"><div class="qadd2"><panels::Add of=of.get_untracked() /></div></Layer>
            <div class="fbar" aria-hidden="true"></div>
        </div>
    }
}
fn event_current(e: &web_sys::PointerEvent) -> web_sys::Element {
    e.current_target().unwrap().unchecked_into()
}

/// The four quarter circles. They open under the pointer and close behind it.
#[component]
fn Corners(go: Callback<usize>, list: Memo<Vec<(String, usize)>>, at: Memo<usize>) -> impl IntoView {
    let c = ctx();
    let month = Memo::new(move |_| c.snap.with(cal::marks));
    let names = Memo::new(move |_| c.snap.with(|s| {
        let by: std::collections::HashMap<&str, &str> = s.games.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect();
        list.with(|l| l.iter().map(|x| letter(by.get(x.0.as_str()).unwrap_or(&""))).collect::<Vec<char>>())
    }));
    let count = Memo::new(move |_| c.snap.with(|s| (s.games.iter().filter(|g| !g.hidden && g.installed).count(), s.games.iter().filter(|g| !g.hidden).count())));
    let set = Memo::new(move |_| c.snap.with(|s| s.settings.clone()));
    let synced = move || c.snap.with(|s| if !s.link.on { "Tracker not linked".to_string() } else if s.link.busy { "Syncing now".into() } else if !s.link.error.is_empty() { "Sync needs a look".into() } else { format!("Synced {}", ago(s.link.last)) });
    // a corner stays open while something in it has the focus, so a click has to let go of it
    let leave = |_| crate::leave_field();
    let corner = move |cls: &'static str, label: &'static str, ico: &'static str, body: AnyView| view! {
        <section class=format!("fhc {cls}") aria-label=label on:pointerleave=leave><div class="fhd"></div><button class="fhi" aria-label=label inner_html=svg(ico) on:click=move |_| match cls { "tl" => c.open(Panel::Calendar), "tr" => c.sail(true), "bl" => c.open(Panel::Library), _ => c.open(Panel::Settings) }></button><div class="fhb">{body}</div></section>
    };
    let jump = move |l: char| {
        let here = at.get_untracked();
        let n = names.with_untracked(|v| v.iter().enumerate().cycle().skip(here + 1).take(v.len()).find(|x| *x.1 == l).map(|x| x.0));
        if let Some(n) = n {
            go.run(n)
        }
    };
    view! {
        {corner("tl", "Calendar", "cal", view! {
            {move || { let m = month.get(); view! {
                <b>{m.name}</b>
                <div class="mini" aria-hidden="true">{m.heads.into_iter().map(|d| view! { <i>{d}</i> }).collect_view()}{(0..m.lead).map(|_| view! { <u></u> }).collect_view()}
                    {m.days.into_iter().enumerate().map(|(i, k)| view! { <span class:td=i + 1 == m.today class:rl=k == 2 class:pl=k == 1>{i + 1}</span> }).collect_view()}</div>
                {m.next.map(|(t, d)| view! { <p><strong>{t}</strong>{d}</p> })}
            } }}
            <button class="flk" on:click=move |_| c.open(Panel::Calendar)>"Open calendar"</button>
        }.into_any())}
        {corner("tr", "Atlas", "ship", view! {
            <b>"Atlas"</b><p>"Your games as a sea chart, for the big screen and a controller."</p>
            <button class="flk" on:click=move |_| c.sail(true)>"Set sail"</button>
        }.into_any())}
        {corner("bl", "Library", "book", view! {
            <b>{move || format!("{} games", count.get().1)}</b><p>{move || format!("{} on this PC", count.get().0)}</p>
            <div class="az">{move || { let mut l: Vec<char> = names.get(); l.sort_unstable(); l.dedup(); l.into_iter().map(|x| view! { <button on:click=move |_| jump(x)>{x.to_string()}</button> }).collect_view() }}</div>
            <button class="flk" on:click=move |_| c.open(Panel::Library)>"Open library"</button>
        }.into_any())}
        {corner("br", "Settings", "gear", view! {
            <b>"Settings"</b>
            <p>{move || match set.with(|s| s.idle) { 0 => "The clock never pauses".to_string(), n => format!("Pauses after {n} quiet minutes") }}</p><p>{synced}</p>
            <button class="flk" on:click=move |_| c.open(Panel::Settings)>"Open settings"</button>
        }.into_any())}
    }
}

const TOPICS: [&str; 5] = ["You", "The game", "Critics and time", "Prices and platforms", "On this PC"];

/// Details: five tall panels. One is open, the others wait as slivers with their one big number.
#[component]
fn Story(g: Memo<Game>, id: Memo<String>, tab: RwSignal<usize>) -> impl IntoView {
    let c = ctx();
    move || {
        id.track();
        let gg = g.get_untracked();
        let (det, ext) = (details(gg.steam_id), extra(&gg));
        let big = move |k: usize| g.with(|g| {
            let i = g.info.clone().unwrap_or_default();
            match k {
                0 => if g.minutes() > 0 { hours(g.minutes()) } else { "New".into() },
                1 => match g.launches.iter().map(|l| l.day).min().or((i.release > 0).then_some(i.release / 86400)) { Some(d) => ymd(d).0.to_string(), None => "–".into() },
                2 => match g.critic.max(det.with(|d| d.as_ref().map(|d| d.metacritic).unwrap_or(0))) { 0 if i.reviews > 0 => format!("{}%", i.review_pct), 0 => "–".into(), n => n.to_string() },
                3 => if !i.price.is_empty() { i.price.clone() } else { ext.with(|x| x.as_ref().and_then(|x| x.prices.first().map(|p| p.formatted.clone()))).unwrap_or("–".into()) },
                _ if g.installed && g.disk > 0 => size(g.disk),
                _ => if g.installed { "Here".into() } else if g.src == "Tracker" { g.plats.first().map(|p| plat(p).to_string()).unwrap_or("–".into()) } else { g.src.clone() },
            }
        });
        view! {
            <header>
                <h3>{move || g.with(|g| g.title.clone())}</h3>
                <Act g=g word="Play" />
                <button class="btn" on:click=move |_| c.open(Panel::Edit)><span class="ico" inner_html=svg("note")></span>"Edit"</button>
                <button class="ib fav" aria-label="Favourite" title="Favourite" aria-pressed=move || g.with(|g| g.fav.to_string()) inner_html=svg("heart") on:click=move |_| g.with_untracked(|g| put(g.id.clone(), Patch { fav: Some(!g.fav), ..Default::default() }))></button>
                <button class="ib" aria-label="Close details" title="Close details" inner_html=svg("x") on:click=move |_| c.open(Panel::None)></button>
            </header>
            <div class="reel">
                {TOPICS.into_iter().enumerate().map(|(k, t)| {
                    let on = Memo::new(move |_| tab.get() == k);
                    view! {
                        <section class="rp" class:on=move || on.get() style=format!("--n:{k}")>
                            <button class="rph" aria-expanded=move || on.get().to_string() on:click=move |_| tab.set(k)><b>{move || big(k)}</b><span>{t}</span></button>
                            {move || on.get().then(|| view! { <div class="rpb"><h4>{t}</h4>{panel(k, c, g, det, ext)}</div> })}
                        </section>
                    }
                }).collect_view()}
            </div>
        }
    }
}

fn panel(k: usize, c: Ctx, g: Memo<Game>, det: RwSignal<Option<Details>>, ext: RwSignal<Option<Page>>) -> AnyView {
    let gg = g.get_untracked();
    let wait = || view! { <div class="skel"><i></i><i></i></div> }.into_any();
    let when = |d: &str| day(d).map(|d| full_date(d * 86400 + 43200)).unwrap_or_default();
    match k {
        0 => {
            let own = !matches!(gg.src.as_str(), "Steam" | "Tracker");
            let id = gg.id.clone();
            let l = sessions(&gg.id);
            let most = l.iter().map(|s| s.secs).max().unwrap_or(1).max(1) as f64;
            let facts = move || g.with(|g| {
                let (big, what) = det.with(|d| weight(g, d.as_ref())).unwrap_or_default();
                let l = [("Time on it", hours(g.minutes())), (if what == "needed" { "Room it needs" } else { "On your disk" }, big), ("Last played", ago(g.last)), ("Main story", g.done().filter(|_| g.main_h > 0.0).map(|d| format!("{:.0}%", d * 100.0)).unwrap_or_default()), ("Times finished", if g.times > 0 { g.times.to_string() } else { String::new() }), ("Started", when(&g.started)), ("Finished", when(&g.finished))];
                view! { <div class="fnm">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><b>{v}</b><span>{k}</span></div> }).collect_view()}</div> }
            });
            view! {
                {facts}
                <crate::alive::Alive g=g />
                <h5>"Notes"</h5><Note g=g />
                <Mine g=g />
                <Trophies g=g title="Achievements" />
                <crate::plus::Perf g=g />
                <h5>"Sessions"</h5>
                {if l.is_empty() { view! { <p class="tde">"Your sessions show up here once Phoenix has seen you play."</p> }.into_any() } else {
                    l.into_iter().take(12).enumerate().map(|(n, s)| view! { <div class="sb up" style=format!("--n:{n}")><span>{date(s.start)}</span><div><i style=format!("--v:{:.2}", s.secs as f64 / most)></i></div><b>{hours((s.secs / 60).max(1))}</b></div> }).collect_view().into_any() }}
                <h5>"This game"</h5>
                <div class="acts2">
                    <button class="btn" on:click=move |_| c.open(Panel::Edit)>"Edit everything"</button>
                    {own.then(|| view! { <button class="btn" on:click=move |_| c.panel.set(Panel::Add(Some(g.with_untracked(|g| g.id.clone()))))>"Match it to another game"</button> })}
                    <button class="btn" on:click=move |_| { put(id.clone(), Patch { hidden: Some(true), ..Default::default() }); c.panel.set(Panel::None); c.say("Hidden. You can bring it back in Settings.") }>"Hide this game"</button>
                </div>
            }
            .into_any()
        }
        1 => (move || {
            let i = g.with(|g| g.info.clone()).unwrap_or_default();
            let d = det.get();
            let waiting = d.is_none();
            let d = d.unwrap_or_default();
            let l = [("Made by", i.dev.clone()), ("Published by", i.publ.clone()), ("Released", if i.release > 0 { full_date(i.release) } else { String::new() }), ("Genre", if d.genres.is_empty() { g.with(|g| g.genre().to_string()) } else { d.genres.join(", ") }), ("Series", g.with(|g| g.series.clone())), ("Achievements", if d.achievements > 0 { d.achievements.to_string() } else { String::new() })];
            view! {
                <p class="lead">{if i.desc.is_empty() { "Nobody has described this one yet.".into() } else { i.desc }}</p>{i.wiki.then(|| view! { <small class="wk0">"From Wikipedia"</small> })}
                <dl class="fdl">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl>
                {waiting.then(wait)}
                <Mypics id=g.with_untracked(|g| g.id.clone()) title="Pictures you took" />
                {(!d.shots.is_empty()).then(|| view! { <h5>"Pictures"</h5><div class="shots">{d.shots.iter().take(10).map(|s| view! { <img src=s.clone() alt="Screenshot" loading="lazy" /> }).collect_view()}</div> })}
                <crate::kin::Series g=g ext=ext />
                {ext.get().as_ref().map(lore)}
                <crate::kin::Alike g=g />
                {(!d.news.is_empty()).then(|| view! { <h5>"News"</h5>{crate::alive::paper(&d.news, g.with_untracked(|g| g.last))} })}
                {(!d.features.is_empty()).then(|| view! { <h5>"Features"</h5><div class="tags">{d.features.iter().take(14).map(|f| view! { <span>{f.clone()}</span> }).collect_view()}</div> })}
            }
        })
        .into_any(),
        2 => (move || {
            let (d, gg) = (det.get().unwrap_or_default(), g.get());
            let i = gg.info.clone().unwrap_or_default();
            let crit = d.metacritic.max(gg.critic);
            let one = |t: &'static str, v: f64, s: String| view! { <div class="fdial" class:no=v <= 0.0><svg viewBox="0 0 100 100" aria-hidden="true"><circle cx="50" cy="50" r="44" /><circle class="v" cx="50" cy="50" r="44" pathLength="100" stroke-dasharray=format!("{v:.0} 100") transform="rotate(-90 50 50)" /></svg><b>{s}</b><span>{t}</span></div> };
            view! {
                <div class="fdials">
                    {one("Critics", crit as f64, if crit > 0 { crit.to_string() } else { "–".into() })}
                    {one("Players", if i.reviews > 0 { i.review_pct as f64 } else { 0.0 }, if i.reviews > 0 { format!("{}%", i.review_pct) } else { "–".into() })}
                    {one("You", gg.score.unwrap_or(0.0) as f64 * 10.0, gg.score.map(|s| s.to_string()).unwrap_or("–".into()))}
                </div>
                {(i.reviews > 0).then(|| view! { <p class="tde">{format!("{} from {} player reviews on Steam.", i.review_label, commas(i.reviews))}</p> })}
                {ext.get().as_ref().map(beat)}
                {(ext.with(|x| x.as_ref().is_none_or(|x| x.hltb.is_none())) && gg.main_h > 0.0).then(|| view! { <h5>"How long it is"</h5><p class="tde">{format!("About {} h for the main story.", gg.main_h)}</p> })}
            }
        })
        .into_any(),
        3 => view! {
            {move || g.with(|g| {
                let i = g.info.clone().unwrap_or_default();
                let id = g.steam_id;
                (!i.price.is_empty() || id > 0).then(|| view! {
                    <div class="price"><b>{if i.price.is_empty() { "No price".into() } else { i.price.clone() }}</b>{(i.off > 0).then(|| view! { <s>{i.price_full.clone()}</s><em>{format!("{}% off", i.off)}</em> })}</div>
                    <p class="tde">"US price in the Steam store."</p>
                    {(id > 0).then(|| view! { <button class="btn" on:click=move |_| crate::api::send("open_store", crate::api::SteamId { steam_id: id })>"Open the store page"</button> })}
                })
            })}
            {move || ext.get().as_ref().map(shops)}
            {move || (ext.with(|e| e.is_none()) && g.with(|g| g.steam_id == 0)).then(|| view! { <p class="tde">"No prices known for this one."</p> })}
        }
        .into_any(),
        _ => view! {
            {move || g.with(|g| {
                let l = [("Where", place(g)), ("On your disk", size(if g.installed { g.disk } else { 0 })), ("Folder", g.dir.clone()), ("Steam Deck", g.info.as_ref().filter(|i| i.deck > 0).map(|i| ["", "Unsupported", "Playable", "Verified"][i.deck.min(3) as usize].to_string()).unwrap_or_default())];
                view! { <dl class="fdl">{l.into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl> }
            })}
            <h5>"What it needs"</h5>
            {move || match det.get() { None => wait(), Some(d) => needs(&d, &c.snap.with_untracked(|s| s.pc.clone())) }}
        }
        .into_any(),
    }
}

const SORTS: [&str; 4] = ["Name", "Hours", "Your score", "Last played"];

/// The library is only names. The longer you played, the bigger the name; pointing at one shows its picture.
#[component]
fn Names() -> impl IntoView {
    let c = ctx();
    let (q, by, here) = (RwSignal::new(String::new()), RwSignal::new(0usize), RwSignal::new(false));
    let peek = RwSignal::new(None::<String>);
    let aim = StoredValue::new(0u32);
    let point = move |i: Option<String>| {
        let n = aim.get_value() + 1;
        aim.set_value(n);
        // sweeping across the page doesn't load every picture on the way
        set_timeout(move || if aim.try_get_value() == Some(n) { peek.set(i) }, Duration::from_millis(110));
    };
    let rows = Memo::new(move |_| {
        let t = q.get().trim().to_lowercase();
        let words: Vec<&str> = t.split_whitespace().collect();
        let k = by.get();
        c.snap.with(|s| {
            let mut v: Vec<&Game> = s.games.iter().filter(|g| !g.hidden && (g.installed || !here.get())).filter(|g| { let hay = format!("{} {} {}", g.title, g.genre(), g.src).to_lowercase(); words.iter().all(|w| hay.contains(w)) }).collect();
            v.sort_by(|a, b| match k { 1 => b.minutes().cmp(&a.minutes()), 2 => b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal), 3 => b.last.cmp(&a.last), _ => std::cmp::Ordering::Equal }.then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
            let line = |g: &&Game| (g.id.clone(), g.title.clone(), g.installed, g.hours(), match k { 2 => g.score.map(|s| s.to_string()).unwrap_or_default(), 3 => if g.last > 0 { ago(g.last) } else { String::new() }, 1 => if g.minutes() > 0 { hours(g.minutes()) } else { String::new() }, _ => String::new() });
            let (a, b): (Vec<&Game>, Vec<&Game>) = v.into_iter().partition(|g| g.installed);
            [a.iter().map(line).collect::<Vec<_>>(), b.iter().map(line).collect::<Vec<_>>()]
        })
    });
    let shown = Memo::new(move |_| { let i = peek.get()?; c.snap.with(|s| s.games.iter().find(|g| g.id == i).map(|g| (scene(g).0, format!("{}. {}", g.genre(), say(g)), g.score))) });
    let word = move |(i, t, on, h, tag): (String, String, bool, f64, String)| {
        let (a, b) = (i.clone(), i.clone());
        let size = if on { 1.25 + (h.min(200.0) / 200.0).sqrt() * 2.1 } else { 1.0 + (h.min(200.0) / 200.0).sqrt() * 0.9 };
        view! { <button class:off=!on style=format!("--s:{size:.2}") on:pointerenter=move |_| point(Some(a.clone())) on:focus=move |_| point(Some(b.clone())) on:click=move |_| c.show(i.clone())>{t}{(!tag.is_empty()).then(|| view! { <sup>{tag}</sup> })}</button> }
    };
    view! {
        <div class="fnp">
            {move || shown.with(|s| s.as_ref().map(|s| s.0.clone())).filter(|a| !a.is_empty()).map(|a| view! { <img class="fna" src=a alt="" /> })}
            <div class="fnt">
                <label class="fnq"><span class="ico" inner_html=svg("find")></span><input placeholder="Find a game" spellcheck="false" aria-label="Find a game" prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e)) /></label>
                <Seg label="Sort by" items=SORTS.map(String::from).to_vec() at=Signal::derive(move || by.get()) pick=Callback::new(move |i| by.set(i)) />
                <button class="chip" aria-pressed=move || here.get().to_string() on:click=move |_| here.update(|h| *h = !*h)>"Only on this PC"</button>
                <button class="btn" on:click=move |_| c.open(Panel::Add(None))><span class="ico" inner_html=svg("add")></span>"Add a game"</button>
            </div>
            <div class="fnl" on:pointerleave=move |_| point(None)>
                {move || { let [a, b] = rows.get(); if a.is_empty() && b.is_empty() { view! { <p class="tde">"No game by that name."</p> }.into_any() } else { view! {
                    <div class="fnw">{a.into_iter().map(word).collect_view()}</div>
                    {(!b.is_empty()).then(|| view! { <h5>{format!("Not on this PC, {}", b.len())}</h5><div class="fnw">{b.into_iter().map(word).collect_view()}</div> })}
                }.into_any() } }}
            </div>
            <p class="fni">{move || shown.get().map(|s| format!("{}{}", s.1, s.2.map(|n| format!(". You gave it {n}")).unwrap_or_default())).unwrap_or("The longer you played, the bigger the name.".into())}</p>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: &str, status: &str, installed: bool, min: u64) -> Game {
        Game { id: id.into(), title: id.into(), status: status.into(), installed, site_min: min, ..Default::default() }
    }

    #[test]
    fn shelves_follow_each_other() {
        let t = 20000 * 86400;
        let mut w = g("w", "Planned", false, 0);
        w.launches = vec![Launch { day: 20010, plats: vec![], later: false }];
        let mut x = g("x", "Playing", true, 5);
        x.hidden = true;
        let l = order(&[w, x, g("f", "Finished", true, 60), g("u", "Finished", false, 60), g("a", "Playing", true, 9), g("b", "Playing", true, 90), g("n", "Planned", true, 0)], t, false, &[]);
        assert_eq!(l.iter().map(|x| x.0.as_str()).collect::<String>(), "banfuw");
        assert_eq!(stretches(&l), vec![(0, 0, 2), (3, 2, 1), (4, 3, 1), (5, 4, 1), (6, 5, 1)]);
    }

    #[test]
    fn hiding_keeps_the_game_you_asked_for() {
        let l = [g("a", "Playing", true, 9), g("b", "Finished", false, 9), g("c", "Finished", false, 9)];
        assert_eq!(order(&l, 0, true, &["c".into()]).len(), 2);
        assert_eq!(order(&l, 0, false, &[]).len(), 3);
    }

    #[test]
    fn typing_prefers_the_start() {
        assert_eq!((hit("Hades II", "ha"), hit("Red Hades", "ha"), hit("Sharp", "ha"), hit("Doom", "ha")), (3, 2, 1, 0));
        assert_eq!((letter("elden Ring"), letter("7 Days")), ('E', '#'));
    }
}

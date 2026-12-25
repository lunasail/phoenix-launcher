//! Small controls shared by every page, so all buttons feel the same.
use crate::anim;
use crate::util::*;
use leptos::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use wasm_bindgen::JsCast;

/// A row of choices with one marker that slides between them.
#[component]
pub fn Seg(#[prop(default = "")] cls: &'static str, #[prop(into)] label: String, items: Vec<String>, at: Signal<usize>, pick: Callback<usize>) -> impl IntoView {
    let n = items.len();
    // the Quest Log and Atlas step through longer lists with two arrows
    if n > 2 && cls != "tabs" && matches!(untrack(|| crate::ctx().look()), "quest" | "atlas") {
        let names = StoredValue::new(items);
        let turn = move |d: usize| pick.run(match at.get_untracked() { i if i < n => (i + d) % n, _ => 0 });
        return view! {
            <div class="stp" role="group" aria-label=label>
                <button aria-label="Previous choice" on:click=move |_| turn(n - 1) inner_html=svg("chevL")></button>
                <b aria-live="polite">{move || names.with_value(|l| l.get(at.get()).cloned().unwrap_or("Custom".into()))}</b>
                <button aria-label="Next choice" on:click=move |_| turn(1) inner_html=svg("chevR")></button>
            </div>
        }
        .into_any();
    }
    view! {
        <div class=format!("seg {cls}") role="group" aria-label=label style=move || format!("--n:{n};--i:{}", at.get())>
            <i class="th" class:no=move || at.get().checked_sub(n).is_some()></i>
            {items.into_iter().enumerate().map(|(i, t)| view! { <button aria-pressed=move || (at.get() == i).to_string() on:click=move |_| pick.run(i)>{t}</button> }).collect_view()}
        </div>
    }
    .into_any()
}

#[component]
pub fn Switch(#[prop(into)] label: String, #[prop(into)] sub: String, on: Signal<bool>, set: Callback<bool>) -> impl IntoView {
    let l = label.clone();
    view! {
        <div class="row">
            <div><b>{label}</b><small>{sub}</small></div>
            <button class="sw" role="switch" aria-label=l aria-checked=move || on.get().to_string() on:click=move |_| set.run(!on.get_untracked())><i></i></button>
        </div>
    }
}

/// Something that opens over the tree. It stays mounted until its closing motion is done.
#[component]
pub fn Layer(open: Signal<bool>, cls: &'static str, children: ChildrenFn) -> impl IntoView {
    let live = RwSignal::new(false);
    Effect::new(move |_| {
        if open.get() {
            live.set(true)
        } else {
            set_timeout(move || if !open.get_untracked() { live.set(false) }, Duration::from_millis(if crate::anim::calm() { 0 } else { 220 }));
        }
    });
    view! {
        <Show when=move || live.get()>
            <div class=move || format!("{cls} {}", if open.get() { "in" } else { "out" })>{children()}</div>
        </Show>
    }
}

/// Past its end a page follows the hand less and less.
fn give(px: f64) -> f64 {
    px.signum() * 90.0 * (1.0 - (-px.abs() / 220.0).exp())
}

/// A page that scrolls by holding it anywhere and pulling, like paper on a table. The wheel, the bar and fingers work as ever.
#[component]
pub fn Drag(cls: &'static str, inner: &'static str, children: Children) -> impl IntoView {
    // hold it anywhere and pull. `hold` is where the hand took it, where the page was then, and whether it moves yet
    let hold = StoredValue::new_local(None::<(f64, f64, bool)>);
    let pace = StoredValue::new_local((0.0f64, 0.0f64, 0.0f64));
    let roll = StoredValue::new_local(None::<Rc<Cell<bool>>>);
    let moved = StoredValue::new_local(false);
    let held = RwSignal::new(false);
    let over = RwSignal::new(0.0f64);
    let at = NodeRef::<leptos::html::Div>::new();
    let still = move || roll.update_value(|r| if let Some(r) = r.take() { r.set(true) });
    let down = move |e: web_sys::PointerEvent| {
        still();
        moved.set_value(false);
        let Some(p) = at.get_untracked() else { return };
        // a finger scrolls by itself, and the bar on the right is a handle of its own
        if e.button() != 0 || e.pointer_type() != "mouse" || e.client_x() as f64 >= p.get_bounding_client_rect().left() + p.client_width() as f64 {
            return;
        }
        let y = e.client_y() as f64;
        hold.set_value(Some((y, p.scroll_top() as f64, false)));
        pace.set_value((y, anim::clock(), 0.0));
    };
    let mv = move |e: web_sys::PointerEvent| {
        let (Some((y, top, on)), Some(p)) = (hold.get_value(), at.get_untracked()) else { return };
        let now = e.client_y() as f64;
        if !on {
            if (now - y).abs() < 6.0 {
                return;
            }
            let _ = p.set_pointer_capture(e.pointer_id());
            moved.set_value(true);
            held.set(true);
            // it starts from here, so the page doesn't jump by the first few pixels
            hold.set_value(Some((now, top, true)));
            return pace.set_value((now, anim::clock(), 0.0));
        }
        let want = top - (now - y);
        let to = want.clamp(0.0, (p.scroll_height() - p.client_height()).max(0) as f64);
        p.scroll_to_with_x_and_y(0.0, to);
        over.set(give(to - want));
        let (was, t, v) = pace.get_value();
        let t2 = anim::clock();
        if t2 - t > 4.0 {
            pace.set_value((now, t2, v * 0.4 + (was - now) / (t2 - t) * 1000.0 * 0.6));
        }
    };
    let up = move |_: web_sys::PointerEvent| {
        let Some((_, _, true)) = hold.try_update_value(|h| h.take()).flatten() else { return };
        held.set(false);
        let (_, t, v) = pace.get_value();
        // held still before letting go, or pulled past an end: it stays
        if over.get_untracked() == 0.0 && anim::clock() - t < 90.0 {
            if let Some(p) = at.get_untracked() {
                roll.set_value(Some(anim::glide(p.unchecked_into(), v.clamp(-6000.0, 6000.0))))
            }
        }
        over.set(0.0);
    };
    on_cleanup(still);
    // letting go over something isn't a click on it
    let guard = move |e: web_sys::MouseEvent| if e.detail() > 0 && moved.get_value() { e.stop_propagation(); moved.set_value(false) };
    view! {
        <div class=format!("drg {cls}") class:held=move || held.get() node_ref=at on:pointerdown=down on:pointermove=mv on:pointerup=up on:pointercancel=up on:wheel=move |_| still() on:click:capture=guard>
            <div class=format!("drg-b {inner}") style:transform=move || Some(over.get()).filter(|o| *o != 0.0).map(|o| format!("translateY({o:.1}px)")).unwrap_or_default()>{children()}</div>
        </div>
    }
}

/// Brings something into view with a soft movement.
pub fn glide(e: &web_sys::Element, to: web_sys::ScrollLogicalPosition) {
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(to);
    o.set_behavior(if crate::anim::calm() { web_sys::ScrollBehavior::Auto } else { web_sys::ScrollBehavior::Smooth });
    e.scroll_into_view_with_scroll_into_view_options(&o)
}
/// Unfolds in place and moves what comes after it down. Its content is made the first time it opens.
#[component]
pub fn Fold(open: Signal<bool>, children: ChildrenFn) -> impl IntoView {
    let made = RwSignal::new(false);
    let out = RwSignal::new(false);
    let at = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        let o = open.get();
        if o && !made.get_untracked() {
            made.set(true);
            // the closed box has to be drawn once before it can grow
            request_animation_frame(move || request_animation_frame(move || { let _ = out.try_set(open.try_get_untracked().unwrap_or(false)); }));
        } else {
            out.set(o)
        }
        if o {
            set_timeout(move || if let Some(Some(e)) = at.try_get_untracked() { if out.try_get_untracked() == Some(true) { glide(&e, web_sys::ScrollLogicalPosition::Nearest) } }, Duration::from_millis(480));
        }
    });
    view! { <div class="fold" class:on=move || out.get() prop:inert=move || !out.get() node_ref=at><div><Show when=move || made.get()>{children()}</Show></div></div> }
}

const LIMITS: [(&str, i32); 6] = [("3 min", 3), ("5", 5), ("10", 10), ("15", 15), ("20", 20), ("Never", 0)];

/// How long a game may sit still before its clock pauses. -1 means "same as the universal limit".
#[component]
pub fn IdlePick(at: Signal<i32>, set: Callback<i32>, #[prop(optional)] own: bool) -> impl IntoView {
    let mut opts: Vec<(String, i32)> = LIMITS.iter().map(|x| (x.0.to_string(), x.1)).collect();
    if own {
        opts.insert(0, ("Same".into(), -1));
    }
    let vals: Vec<i32> = opts.iter().map(|x| x.1).collect();
    let v2 = vals.clone();
    let custom = Memo::new(move |_| !vals.contains(&at.get()));
    let find = v2.clone();
    let typed = move |e| {
        if let Ok(v) = event_target_value(&e).parse::<i32>() {
            set.run(v.clamp(1, 240))
        }
    };
    let idx = Signal::derive(move || find.iter().position(|v| *v == at.get()).unwrap_or(99));
    view! {
        <Seg cls="idle" label="Pause the clock after" items=opts.into_iter().map(|x| x.0).collect() at=idx pick=Callback::new(move |i: usize| set.run(v2[i])) />
        <label class="cust" class:on=move || custom.get()>
            "Custom"
            <input type="number" min="1" max="240" placeholder="min" prop:value=move || if custom.get() { at.get().to_string() } else { String::new() }
                on:change=typed />
        </label>
    }
}

/// Ten points to click, half points by clicking the same one again.
#[component]
pub fn Score(at: Signal<Option<f32>>, set: Callback<f32>) -> impl IntoView {
    let hover = RwSignal::new(0);
    view! {
        <div class="score" role="group" aria-label="Your score" on:mouseleave=move |_| hover.set(0)>
            {(1..=10).map(|n| {
                let fill = move || {
                    let v = if hover.get() > 0 { hover.get() as f32 } else { at.get().unwrap_or(0.0) };
                    (v - (n - 1) as f32).clamp(0.0, 1.0)
                };
                view! {
                    <button aria-label=format!("{n} out of 10") style=move || format!("--f:{}", fill()) on:mouseenter=move |_| hover.set(n)
                        on:click=move |_| { hover.set(0); let n = n as f32; set.run(if at.get_untracked() == Some(n) { n - 0.5 } else { n }) }><i></i></button>
                }
            }).collect_view()}
            <b>{move || at.get().map(|v| format!("{v}")).unwrap_or("–".into())}</b>
            {move || at.get().map(|_| view! { <button class="lk" on:click=move |_| set.run(0.0)>"Clear"</button> })}
        </div>
    }
}

/// The main button of a game: play, install, starting, or the running clock.
#[component]
pub fn Act(g: Memo<shared::Game>, #[prop(default = "Activate")] word: &'static str) -> impl IntoView {
    let c = crate::ctx();
    let playing = Memo::new(move |_| c.now.with(|n| n.as_ref().filter(|n| g.with(|g| g.id == n.id)).cloned()));
    let starting = Memo::new(move |_| c.starting.with(|s| s.as_ref().is_some_and(|s| g.with(|g| g.id == *s))));
    // only on the website, for example a PS5 game
    let far = move || g.with(|g| g.src == "Tracker" && g.launch.is_empty());
    let look = move || match (playing.get(), starting.get(), g.with(|g| g.installed)) {
        (Some(n), ..) => ("clock", match n.state.as_str() {
            "idle" => "Paused, you're away".to_string(),
            "held" => format!("Paused, {}", hms(n.secs)),
            "away" => format!("Go back, {}", hms(n.secs)),
            _ => format!("{} playing", hms(n.secs)),
        }),
        (_, true, true) => ("play", "Starting…".into()),
        (_, true, false) => ("down", "Opening Steam…".into()),
        (_, _, true) if g.with(|g| g.src == "Minecraft") => ("play", "Open packs".into()),
        (_, _, true) if word == "quest" => ("play", if g.with(|g| g.minutes()) > 0 { "Continue quest" } else { "Begin quest" }.into()),
        (_, _, true) => ("play", word.into()),
        _ if far() => ("book", "See it on your tracker".into()),
        _ => ("down", "Install".into()),
    };
    // stores bring a running game to the front, a plain program would start twice
    let back = move || g.with_untracked(|g| g.src != "Your own") && playing.with_untracked(|p| p.as_ref().is_some_and(|p| p.state == "away"));
    let dead = move || g.with(|g| !g.installed && !matches!(g.src.as_str(), "Steam" | "Tracker"));
    view! {
        <button class="act" class:busy=move || starting.get() class:run=move || playing.with(|p| p.is_some()) disabled=dead
            title=move || if dead() { "Install it from its own store first" } else { "" }
            on:click=move |_| if (playing.with_untracked(|p| p.is_none()) || back()) && !starting.get_untracked() { c.start(g.get_untracked()) }>
            <span class="ico" inner_html=move || svg(look().0)></span><span>{move || look().1}</span>
        </button>
    }
}

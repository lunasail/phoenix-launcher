//! Games that aren't in the tracker: their mark, and the question how they should go in.
use crate::api;
use crate::card::STATES;
use crate::parts::{Score, Switch};
use crate::util::*;
use crate::{ctx, Ctx, Panel};
use leptos::prelude::*;
use shared::*;

impl Ctx {
    /// Whether a game is missing from a tracker that is linked.
    pub fn loose(&self, g: &Game) -> bool {
        g.site == 0 && !g.id.is_empty() && g.src != "Tracker" && self.linked()
    }
    pub fn linked(&self) -> bool {
        self.snap.with(|s| s.link.on)
    }
}

pub const WORDS: &str = "Not in your tracker";
/// The mark for drawings, centred on a point.
pub fn sign(x: f64, y: f64) -> String {
    format!(r##"<g class="jn" transform="translate({x:.1} {y:.1})"><title>{WORDS}. Press to add it</title><circle r="16" fill="transparent"/><circle r="10" fill="#0d1122" stroke="#6cc4ff" stroke-width="2"/><path d="M-3.6 -5.2H3.6V5.4L0 2.6L-3.6 5.4Z" fill="none" stroke="#6cc4ff" stroke-width="1.8" stroke-linejoin="round"/></g>"##)
}
/// Whether a press landed on the mark rather than on the game.
pub fn on_sign(e: &web_sys::MouseEvent) -> bool {
    use wasm_bindgen::JsCast;
    e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|t| t.closest(".jn").ok().flatten()).is_some()
}
/// The mark for lists.
pub fn tag(c: Ctx, g: &Game) -> Option<impl IntoView + use<>> {
    c.loose(g).then(|| view! { <span class="ico jt" title=WORDS role="img" aria-label=WORDS inner_html=svg("loose")></span> })
}

/// The line at the top of a game's own page: it opens the game in the tracker, or asks how to add it.
#[component]
pub fn Loose(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    // nothing without a tracker, then whether the game is in it
    let there = Memo::new(move |_| g.with(|g| (!g.id.is_empty() && c.linked()).then_some(g.site > 0)));
    move || there.get().map(|there| if there { view! {
        <button class="jl in" on:click=move |_| api::send("open_tracker", api::Id { id: g.with_untracked(|g| g.id.clone()) })><span class="ico" inner_html=svg("check")></span><span>"Open in your tracker"</span><span class="ico" inner_html=svg("chevR")></span></button>
    }.into_any() } else { view! {
        <div class="jl"><span class="ico" inner_html=svg("loose")></span><span>{WORDS}</span><button class="btn" on:click=move |_| c.join.set(Some(g.with_untracked(|g| g.id.clone())))>"Add it"</button></div>
    }.into_any() })
}

/// What Phoenix would pick for how far the player is.
pub fn guess(g: &Game, now: i64) -> &'static str {
    match g.progress(now) {
        "Not started" => "Planned",
        s => s,
    }
}

/// Today where the player is, like 2026-12-22.
fn today() -> String {
    let (y, m, d) = ymd(crate::cal::local_day(now()));
    format!("{y}-{m:02}-{d:02}")
}

/// Asks how a game should go into the tracker. Nothing is sent before the player says yes.
#[component]
pub fn Join(id: String) -> impl IntoView {
    let c = ctx();
    let g = c.snap.with_untracked(|s| s.games.iter().find(|g| g.id == id).cloned().unwrap_or_default());
    let name = RwSignal::new(g.title.clone());
    let status = RwSignal::new(guess(&g, now()));
    let score = RwSignal::new(g.score);
    let fav = RwSignal::new(g.fav);
    let busy = RwSignal::new(false);
    let shut = move || c.join.set(None);
    let id = StoredValue::new(id);
    let along = match (g.minutes(), g.note.is_empty()) {
        (0, true) => String::new(),
        (0, false) => "Your note goes along.".into(),
        (m, true) => format!("Your {} of play time go along.", hours(m)),
        (m, false) => format!("Your {} of play time and your note go along.", hours(m)),
    };
    let known = g.steam_id > 0;
    let can_match = !matches!(g.src.as_str(), "Steam" | "Tracker" | "Minecraft");
    let add = move |_| {
        #[derive(serde::Serialize)]
        struct T {
            id: String,
            title: String,
            status: String,
            score: Option<f32>,
            fav: bool,
            today: String,
        }
        let t = T { id: id.get_value(), title: name.get_untracked().trim().into(), status: status.get_untracked().into(), score: score.get_untracked(), fav: fav.get_untracked(), today: today() };
        busy.set(true);
        leptos::task::spawn_local(async move {
            let (me, title) = (t.id.clone(), t.title.clone());
            match api::call::<()>("track", t).await {
                Ok(()) => {
                    if c.join.with_untracked(|j| j.as_ref() == Some(&me)) {
                        c.join.set(None)
                    }
                    c.say(&format!("{title} is in your tracker."))
                }
                Err(e) => c.fail(&e),
            }
            let _ = busy.try_set(false);
        });
    };
    view! {
        <div class="box jb" role="dialog" aria-label="Add to your tracker">
            <header><h3>"Add to your tracker"</h3><button class="ib" aria-label="Close" on:click=move |_| shut() inner_html=svg("x")></button></header>
            <div class="jf">
                <label class="fld"><span>"Name"</span><input maxlength="200" spellcheck="false" prop:value=move || name.get() on:input=move |e| name.set(event_target_value(&e)) /></label>
                <p class="tde">{if known { "Matched to Steam, so its art and details come along." } else { "Not matched to a Steam game. Your tracker looks it up by its name." }}
                    {can_match.then(|| view! { <button class="lk" on:click=move |_| { shut(); c.panel.set(Panel::Add(Some(id.get_value()))) }>{if known { "Wrong game?" } else { "Match it first" }}</button> })}</p>
                <h5>"Progress"</h5>
                <div class="chips" role="group" aria-label="Progress">
                    {STATES.into_iter().skip(1).map(|(t, v)| view! { <button class="chip" aria-pressed=move || (status.get() == v).to_string() on:click=move |_| status.set(v)>{t}</button> }).collect_view()}
                </div>
                {move || (status.get() == "Playing").then(|| view! { <p class="tde">"Today becomes its start date, unless your tracker already has one."</p> })}
                <h5>"Your score"</h5>
                <Score at=score.into() set=Callback::new(move |v: f32| score.set((v > 0.0).then_some(v))) />
                <Switch label="Favourite" sub="" on=fav.into() set=Callback::new(move |v| fav.set(v)) />
                {(!along.is_empty()).then(|| view! { <p class="tde">{along}</p> })}
            </div>
            <footer><button class="btn" on:click=move |_| shut()>"Cancel"</button><button class="act" disabled=move || busy.get() || name.with(|n| n.trim().is_empty()) on:click=add>{move || if busy.get() { "Adding…" } else { "Add to your tracker" }}</button></footer>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guess_is_always_something_to_pick() {
        let t = 1_800_000_000;
        let mut g = Game { id: "a".into(), ..Default::default() };
        assert_eq!(guess(&g, t), "Planned");
        (g.store_min, g.last) = (600, t - 86400);
        assert_eq!(guess(&g, t), "Playing");
        g.last = t - 90 * 86400;
        assert_eq!(guess(&g, t), "Paused");
        for (_, v) in STATES.into_iter().skip(1) {
            g.status = v.into();
            assert_eq!(guess(&g, t), v);
        }
    }
}

//! Taking a game off this PC: what will happen first, and only then the question.
use crate::extras::size;
use crate::util::*;
use crate::{api, ctx};
use leptos::prelude::*;
use shared::{Game, Leave};

#[component]
pub fn Uninstall(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let plan = RwSignal::new(None::<Leave>);
    let busy = RwSignal::new(false);
    let id = Memo::new(move |_| g.with(|g| g.id.clone()));
    let here = Memo::new(move |_| g.with(|g| g.installed));
    // the question belongs to one game only
    Effect::new(move |_| {
        id.track();
        plan.set(None);
        busy.set(false);
    });
    let going = Memo::new(move |_| c.snap.with(|s| id.with(|i| s.leaving.contains(i))));
    let look = move |_| {
        let of = id.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<Leave>("leave_plan", api::Id { id: of.clone() }).await;
            if id.try_get_untracked() != Some(of) {
                return;
            }
            busy.set(false);
            match r {
                Ok(p) => plan.set(Some(p)),
                Err(e) => c.fail(&e),
            }
        })
    };
    let go = move |_| {
        #[derive(serde::Serialize)]
        struct A {
            id: String,
            dir: String,
        }
        let Some(p) = plan.get_untracked() else { return };
        let of = id.get_untracked();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<()>("leave", A { id: of.clone(), dir: p.dir }).await;
            if let Err(e) = r {
                c.fail(&e)
            }
            if id.try_get_untracked() == Some(of) {
                busy.set(false);
                plan.set(None);
            }
        })
    };
    let folder = move |_| {
        let id = id.get_untracked();
        leptos::task::spawn_local(async move {
            if let Err(e) = api::call::<()>("leave_folder", api::Id { id }).await {
                c.fail(&e)
            }
        })
    };
    move || {
        if !here.get() {
            return ().into_any();
        }
        if going.get() {
            let ask = g.with_untracked(|g| match g.src.as_str() { "Steam" => "Steam is asking you. Confirm it there.", "Epic" => "Epic is open. Press the three dots next to the game, then Uninstall.", "Your own" | "Riot" => "The uninstaller is open. Follow it there.", _ => "Windows is removing it." });
            return view! { <h5>"On this PC"</h5><div class="lvg" role="status"><p><b>"Waiting until it's gone"</b></p><p>{ask}</p><div class="acts2"><button class="lk" on:click=move |_| api::send("leave_stop", api::Id { id: id.get_untracked() })>"I changed my mind"</button></div></div> }.into_any();
        }
        let Some(p) = plan.get() else {
            return view! { <h5>"On this PC"</h5><button class="btn lvb" disabled=move || busy.get() on:click=look><span class="ico" inner_html=svg("bin")></span>{move || if busy.get() { "Looking at it" } else { "Uninstall" }}</button> }.into_any();
        };
        let title = g.with_untracked(|g| g.title.clone());
        view! {
            <h5>"On this PC"</h5>
            <div class="lvg" role="group" aria-label="Uninstall">
                <p><b>{if p.ok { format!("Uninstall {title}?") } else { format!("Phoenix can't uninstall {title}") }}</b></p>
                <p>{p.say.clone()}</p>
                <p class="lvd"><code>{p.dir.clone()}</code>{(p.size > 0).then(|| view! { <span>{size(p.size)}</span> })}</p>
                {p.warn.iter().map(|w| view! { <p class="lvw">{w.clone()}</p> }).collect_view()}
                {p.ok.then(|| view! { <p class="lvk">"Your play time, score and notes stay, and so does the game in your tracker."</p> })}
                <div class="acts2">
                    {p.ok.then(|| view! { <button class="btn red" disabled=move || busy.get() on:click=go>{p.act.clone()}</button> })}
                    <button class="btn" on:click=move |_| plan.set(None)>{if p.ok { "Keep it" } else { "OK" }}</button>
                    <button class="lk" on:click=folder>"Open its folder"</button>
                </div>
            </div>
        }
        .into_any()
    }
}

//! This PC in the settings, sorted by part.
use crate::api;
use crate::util::*;
use leptos::prelude::*;
use shared::{Fit, Spec};

const PARTS: [(&str, &str); 7] = [("cpu", "Processor"), ("gpu", "Graphics"), ("ram", "Memory"), ("screen", "Screen"), ("disk", "Storage"), ("board", "Motherboard"), ("win", "Windows")];

/// The parts in their order, each with everything of its kind.
fn sorted(l: &[Spec]) -> Vec<(&'static str, &'static str, Vec<Spec>)> {
    PARTS.into_iter().map(|(k, t)| (k, t, l.iter().filter(|s| s.kind == k).cloned().collect::<Vec<_>>())).filter(|p| !p.2.is_empty()).collect()
}

#[component]
pub fn ThisPc() -> impl IntoView {
    let all = RwSignal::new(None::<Vec<Spec>>);
    leptos::task::spawn_local(async move {
        let l = api::call::<Vec<Spec>>("specs", api::None_ {}).await.unwrap_or_default();
        let _ = all.try_set(Some(l));
    });
    let one = |s: Spec| view! {
        <div class="pc-i"><b>{s.name}</b>
            {s.full.map(|f| view! { <div class="pc-b" class:hot={f > 0.92} role="img" aria-label=format!("{:.0} percent full", f * 100.0)><i style=format!("transform:scaleX({f:.3})")></i></div> })}
            <dl>{s.facts.into_iter().map(|(k, v)| view! { <div><dt>{k}</dt><dd>{v}</dd></div> }).collect_view()}</dl></div>
    };
    view! {
        <section class="pcs" aria-label="This PC">
            <h4>"This PC"</h4>
            {move || match all.get() {
                None => view! { <div class="skel"><i></i><i></i><i></i></div> }.into_any(),
                Some(l) if l.is_empty() => view! { <p class="tde">"Phoenix couldn't read this PC's parts."</p> }.into_any(),
                Some(l) => sorted(&l).into_iter().enumerate().map(|(n, (k, t, l))| view! {
                    <div class="pc-r up" style=format!("--n:{n}")><h5><span class="ico" inner_html=svg(if k == "cpu" { "chip" } else { k })></span>{t}</h5><div>{l.into_iter().map(one).collect_view()}</div></div>
                }).collect_view().into_any(),
            }}
        </section>
    }
}

/// Planned games this PC isn't up to yet, and the part that holds it back.
#[component]
pub fn Upgrades() -> impl IntoView {
    let c = crate::ctx();
    let l = RwSignal::new(None::<Vec<Fit>>);
    let busy = RwSignal::new(false);
    let look = move |_| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            let v = api::call::<Vec<Fit>>("fits", api::None_ {}).await.unwrap_or_default();
            let _ = (l.try_set(Some(v)), busy.try_set(false));
        });
    };
    let list = move || l.get().map(|l| {
        let n = |k: u8| l.iter().filter(|f| f.level == k).count();
        let (low, mid, good, dark) = (n(1), n(2), n(3), n(0));
        let hard: Vec<Fit> = l.iter().filter(|f| matches!(f.level, 1 | 2)).cloned().collect();
        let parts = ["Graphics", "Processor", "Memory"].map(|p| (p, hard.iter().filter(|f| f.part == p).count()));
        let worst = parts.iter().max_by_key(|p| p.1).filter(|p| p.1 > 0);
        let head = match (l.len(), worst) {
            (0, _) => "None of your planned games is on Steam, so there is nothing to compare.".to_string(),
            (_, None) => "Nothing holds you back. Your PC is up to every planned game Phoenix could check.".into(),
            (_, Some((p, k))) => format!("{} holds you back most, in {k} of {}.", match *p { "Graphics" => "Your graphics card", "Processor" => "Your processor", _ => "Your memory" }, hard.len()),
        };
        view! {
            <p class="up-h">{head}</p>
            <div class="up-s">{[(low, "need more", "f1"), (mid, "run, below recommended", "f2"), (good, "run well", "f3"), (dark, "can't be told", "f0")].into_iter().filter(|x| x.0 > 0).map(|(n, t, k)| view! { <span class=format!("fits {k}")><i></i><b>{n}</b>{t}</span> }).collect_view()}</div>
            {hard.into_iter().take(30).map(|f| { let id = f.id.clone(); view! {
                <button class="up-r" on:click=move |_| c.show(id.clone())><b>{f.title}</b><span class=format!("fits f{}", f.level)><i></i>{format!("{}: {} {}", f.part, if f.level == 1 { "needs" } else { "best with" }, cut(&f.need, 56))}</span>
                    <u title=format!("You have about {:.0}% of it", f.ratio * 100.0)><s style=format!("transform:scaleX({:.2})", f.ratio.min(1.0))></s></u></button>
            } }).collect_view()}
            <p class="tde">"Parts are compared by their names, so take it as a good guess."</p>
        }
    });
    view! {
        <section class="pcs ups" aria-label="Your next games">
            <h4>"Is it ready for your planned games?"</h4>
            {move || l.with(|l| l.is_none()).then(|| view! { <p class="tde">"Compares this PC with what your planned games ask for, and names the part that holds it back. The first look takes a moment."</p>
                <button class="btn" class:spin=move || busy.get() disabled=move || busy.get() on:click=look><span class="ico" inner_html=move || svg(if busy.get() { "sync" } else { "chip" })></span>{move || if busy.get() { "Reading what they need…" } else { "Check my planned games" }}</button> })}
            {list}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_keep_their_order() {
        let s = |k: &str, n: &str| Spec { kind: k.into(), name: n.into(), ..Default::default() };
        let l = sorted(&[s("win", "w"), s("disk", "c"), s("cpu", "p"), s("disk", "d")]);
        assert_eq!(l.iter().map(|p| (p.1, p.2.len())).collect::<Vec<_>>(), [("Processor", 1), ("Storage", 2), ("Windows", 1)]);
    }
}

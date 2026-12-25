//! A game among the others: its series, games that feel alike, its branch and its place on the Edge strip.
use crate::card::put;
use crate::parts::*;
use crate::util::*;
use crate::{api, ctx, Ctx, Panel};
use leptos::prelude::*;
use shared::*;

pub fn finished(g: &Game) -> bool {
    g.status == "Finished"
}
/// The games of a series as they came out. The ones without a date come last.
pub fn series(games: &[Game], name: &str) -> Vec<Game> {
    let mut l: Vec<Game> = games.iter().filter(|g| !name.is_empty() && !g.hidden && g.series.eq_ignore_ascii_case(name)).cloned().collect();
    let out = |g: &Game| g.info.as_ref().map(|i| i.release).filter(|r| *r > 0).unwrap_or(i64::MAX);
    l.sort_by(|a, b| out(a).cmp(&out(b)).then(a.title.cmp(&b.title)));
    l
}
/// Every series with more than one game. The ones that were begun come first, then the finished ones.
pub fn every(games: &[Game]) -> Vec<(String, Vec<Game>)> {
    let mut names: Vec<&str> = games.iter().filter(|g| !g.hidden && !g.series.is_empty()).map(|g| g.series.as_str()).collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let mut l: Vec<(String, Vec<Game>)> = names.into_iter().map(|n| (n.to_string(), series(games, n))).filter(|x| x.1.len() > 1).collect();
    let rank = |l: &[Game]| match l.iter().filter(|g| finished(g)).count() { 0 => 2, n if n == l.len() => 1, _ => 0 };
    l.sort_by(|a, b| rank(&a.1).cmp(&rank(&b.1)).then(b.1.len().cmp(&a.1.len())));
    l
}
/// The first game after the last finished one, when the series was begun.
fn next(l: &[Game]) -> Option<usize> {
    let i = l.iter().rposition(finished)? + 1;
    let open = |g: &Game| !finished(g) && g.status != "Abandoned";
    (i..l.len()).find(|i| open(&l[*i])).or_else(|| l.iter().position(open))
}
pub fn far(l: &[Game]) -> String {
    let n = l.iter().filter(|g| finished(g)).count();
    if n == l.len() { "All finished".into() } else { format!("{n} of {} finished", l.len()) }
}
fn plain(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}
/// Games that belong to the series but aren't in the list, by the tracker's page.
fn missing(x: &Page, l: &[Game]) -> (Vec<String>, Vec<String>) {
    let mut seen: Vec<String> = l.iter().map(|g| plain(&g.title)).collect();
    let mut pick = |v: &[String]| v.iter().filter(|t| { let p = plain(t); let new = !p.is_empty() && !seen.contains(&p); seen.push(p); new }).cloned().collect::<Vec<_>>();
    (pick(&x.prequels), pick(&x.sequels))
}

fn one(c: Ctx, g: &Game, n: usize, here: bool, sub: String, flag: Option<&'static str>) -> AnyView {
    let (id, t, art, done, col) = (g.id.clone(), g.title.clone(), crate::focus::cover(g), finished(g), color(g.genre()));
    let ico = g.genre().to_string();
    view! {
        <button class="sr-i" class:here=here class:done=done style=format!("--n:{};--c:{col}", n.min(12)) title=format!("{t}. {sub}") aria-current=here.to_string() on:click=move |_| if !here { c.show(id.clone()) }>
            <span class="sr-c">{if art.is_empty() { view! { <i inner_html=svg(&ico)></i> }.into_any() } else { view! { <img src=art alt="" loading="lazy" draggable="false" /> }.into_any() }}
                {done.then(|| view! { <u inner_html=svg("check")></u> })}{flag.map(|f| view! { <em>{f}</em> })}</span>
            <b>{t.clone()}</b><small>{sub.clone()}</small>
        </button>
    }.into_any()
}
fn stand(g: &Game) -> String {
    match g.status.as_str() {
        "" if g.minutes() > 0 => hours(g.minutes()),
        "" => "Not played yet".into(),
        s => s.into(),
    }
}
/// The row of covers, scrolled so that the current game is in view.
pub fn row(c: Ctx, l: &[Game], here: &str, more: (Vec<String>, Vec<String>)) -> impl IntoView {
    let at = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        let Some(e) = at.get() else { return };
        crate::anim::next_frame(move || {
            if let Some(h) = e.query_selector(".here").ok().flatten().or_else(|| e.query_selector(".nxt").ok().flatten()) {
                let (a, b) = (h.get_bounding_client_rect(), e.get_bounding_client_rect());
                e.set_scroll_left((a.left() - b.left() - (b.width() - a.width()) / 2.0).max(0.0) as i32);
            }
        })
    });
    let nx = next(l);
    let ghost = |v: Vec<String>| v.into_iter().map(|t| view! { <span class="sr-i gone" title=format!("{t} isn't in your list")><span class="sr-c"><i inner_html=svg("ask")></i></span><b>{t.clone()}</b><small>"Not in your list"</small></span> }).collect_view();
    view! {
        <div class="srs" node_ref=at>
            {ghost(more.0)}
            {l.iter().enumerate().map(|(n, g)| one(c, g, n, g.id == here, stand(g), (nx == Some(n)).then_some("Next"))).collect_view()}
            {ghost(more.1)}
        </div>
    }
}
pub fn all_series(c: Ctx) {
    crate::cal::start_at(3);
    c.open(Panel::Calendar)
}

/// The series of a game, with the place the player is at.
#[component]
pub fn Series(g: Memo<Game>, #[prop(optional)] ext: Option<RwSignal<Option<Page>>>) -> impl IntoView {
    let c = ctx();
    let name = Memo::new(move |_| g.with(|g| g.series.clone()));
    let me = Memo::new(move |_| g.with(|g| g.id.clone()));
    let list = Memo::new(move |_| c.snap.with(|s| series(&s.games, &name.get())));
    move || {
        let l = list.get();
        let more = ext.and_then(|x| x.get()).map(|x| missing(&x, &l)).unwrap_or_default();
        (!l.is_empty() && l.len() + more.0.len() + more.1.len() > 1).then(|| view! {
            <h5 class="sr-h">{format!("The {} series", name.get().trim_end_matches(" series"))}<small>{far(&l)}</small></h5>
            {row(c, &l, &me.get(), more)}
            <button class="lk" on:click=move |_| all_series(c)>"All your series"</button>
        })
    }
}
/// Games of the player's own list that feel like this one.
#[component]
pub fn Alike(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let l = RwSignal::new(Vec::<(String, String)>::new());
    let id = g.with_untracked(|g| g.id.clone());
    leptos::task::spawn_local(async move {
        let _ = l.try_set(api::call("alike", api::Id { id }).await.unwrap_or_default());
    });
    move || {
        let l = l.get();
        let v: Vec<AnyView> = c.snap.with_untracked(|s| l.iter().filter_map(|(id, why)| s.games.iter().find(|g| g.id == *id).map(|g| (g, why))).enumerate().map(|(n, (g, why))| one(c, g, n, false, why.clone(), None)).collect());
        (!v.is_empty()).then(|| view! { <h5>"Like this one, in your own games"</h5><div class="srs">{v}</div> })
    }
}

// ---- branch

/// Which branch of the tree a game sits on, picked by hand.
#[component]
pub fn Lane(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    let open = RwSignal::new(false);
    let at = NodeRef::<leptos::html::Div>::new();
    // the genre in the card's picture leads here
    Effect::new(move |old: Option<u32>| {
        let n = c.lane.get();
        if old.is_some_and(|o| o != n) {
            open.set(true);
            if let Some(e) = at.get_untracked() {
                glide(&e, web_sys::ScrollLogicalPosition::Center)
            }
        }
        n
    });
    let own = Memo::new(move |_| g.with(|g| g.branch.clone()));
    let cur = Memo::new(move |_| g.with(|g| g.genre().to_string()));
    let all = Memo::new(move |_| c.snap.with(|s| branches(&s.games)));
    let set = move |b: String| {
        let id = g.with_untracked(|g| g.id.clone());
        c.say(&if b.is_empty() { "It follows its genre again.".to_string() } else { format!("Moved to the {b} branch.") });
        put(id, Patch { branch: Some(b), ..Default::default() })
    };
    let typed = move |e: web_sys::KeyboardEvent| {
        if e.key() != "Enter" {
            return;
        }
        let i: web_sys::HtmlInputElement = event_target(&e);
        let v = i.value().split_whitespace().collect::<Vec<_>>().join(" ");
        if v.is_empty() {
            return;
        }
        i.set_value("");
        // "rpg" means the branch that is already there
        set(all.with_untracked(|a| a.iter().find(|k| k.eq_ignore_ascii_case(&v)).map(|k| k.to_string())).unwrap_or(v))
    };
    view! {
        <div node_ref=at>
            <h5>"Branch on the tree"</h5>
            <button class="btn wide gmb lnb" class:on=move || !own.with(|o| o.is_empty()) aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>
                <span class="ico" style=move || format!("color:{}", color(&cur.get())) inner_html=move || svg(&cur.get())></span><span>{cur}{move || if own.with(|o| o.is_empty()) { ", by its genre" } else { ", picked by you" }}</span><span class="ico go" inner_html=svg("chevD")></span></button>
            <Fold open=open.into()>
                <div class="gmd">
                    <div class="chips">
                        <button class="chip" aria-pressed=move || own.with(|o| o.is_empty()).to_string() on:click=move |_| set(String::new())>"By its genre"</button>
                        {move || all.get().into_iter().map(|k| view! { <button class="chip lnc" aria-pressed=move || own.with(|o| o == k).to_string() on:click=move |_| set(k.into())><i style=format!("color:{}", color(k)) inner_html=svg(k)></i>{k}</button> }).collect_view()}
                    </div>
                    <div class="gd-n lnn"><input maxlength="20" placeholder="Or a branch of your own, then Enter" aria-label="A branch of your own" spellcheck="false" on:keydown=typed /></div>
                </div>
            </Fold>
        </div>
    }
}
/// Keeps a game on the Edge strip, however long ago it was played.
#[component]
pub fn Pin(g: Memo<Game>) -> impl IntoView {
    let c = ctx();
    move || (c.snap.with(|s| s.settings.edge) && g.with(|g| g.installed || g.pin)).then(|| view! {
        <Switch label="Always on the Edge strip" sub="Pinned games come first there" on=Signal::derive(move || g.with(|g| g.pin)) set=Callback::new(move |v| put(g.with_untracked(|g| g.id.clone()), Patch { pin: Some(v), ..Default::default() })) />
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(t: &str, s: &str, year: i64, status: &str) -> Game {
        Game { id: t.into(), title: t.into(), series: s.into(), status: status.into(), info: Some(Info { release: year, ..Default::default() }), ..Default::default() }
    }
    #[test]
    fn a_series_is_in_order() {
        let l = [g("C", "X", 0, "Planned"), g("B", "x", 5, "Finished"), g("A", "X", 9, "Planned"), g("Lone", "Y", 1, ""), g("P", "Z", 1, "Finished"), g("Q", "Z", 2, "Finished")];
        let e = every(&l);
        assert_eq!(e.iter().map(|x| x.1.iter().map(|g| g.title.as_str()).collect::<String>()).collect::<Vec<_>>(), ["BAC", "PQ"]);
        assert_eq!((next(&e[0].1), next(&e[1].1), far(&e[0].1).as_str(), far(&e[1].1).as_str()), (Some(1), None, "1 of 3 finished", "All finished"));
        let p = Page { prequels: vec!["b".into(), "Zero".into()], sequels: vec!["Zero".into(), "D: End".into()], ..Default::default() };
        assert_eq!(missing(&p, &e[0].1), (vec!["Zero".to_string()], vec!["D: End".to_string()]));
    }
}
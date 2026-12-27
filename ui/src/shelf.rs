//! Two looks back: a passport with a stamp for every finished game, and what you finish or drop by genre.
use crate::util::*;
use crate::parts::Drag;
use crate::{ctx, Ctx};
use leptos::prelude::*;
use shared::*;

pub fn finished(g: &Game) -> bool {
    !g.hidden && (g.status == "Finished" || g.times > 0 || !g.finished.is_empty())
}
/// The title on at most three lines that fit inside a stamp.
fn lines(t: &str) -> Vec<String> {
    let mut l: Vec<String> = vec![];
    for w in t.split_whitespace() {
        match l.last_mut() {
            Some(x) if x.chars().count() + w.chars().count() < 15 => *x = format!("{x} {w}"),
            _ => l.push(cut(w, 16)),
        }
    }
    if l.len() > 3 {
        l.truncate(3);
        l[2] = cut(&format!("{} …", l[2]), 16);
    }
    l
}
/// Outline of a stamp, one of five, centred on 0,0.
fn frame(kind: u32, r: f64) -> String {
    let ring = |n: usize, f: &dyn Fn(usize) -> f64| {
        let p: Vec<String> = (0..n).map(|i| { let a = i as f64 / n as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2; format!("{:.1} {:.1}", a.cos() * f(i), a.sin() * f(i)) }).collect();
        format!("M{}Z", p.join("L"))
    };
    match kind {
        0 => ring(72, &|_| r),
        1 => { let (w, h, q) = (r * 1.06, r * 0.84, 14.0); format!("M{:.1} {:.1}h{:.1}a{q} {q} 0 0 1 {q} {q}v{:.1}a{q} {q} 0 0 1 -{q} {q}h{:.1}a{q} {q} 0 0 1 -{q} -{q}v{:.1}a{q} {q} 0 0 1 {q} -{q}z", -w + q, -h, (w - q) * 2.0, (h - q) * 2.0, -(w - q) * 2.0, -(h - q) * 2.0) }
        2 => ring(6, &|_| r * 1.1),
        3 => ring(56, &|i| if i % 2 == 0 { r * 1.03 } else { r * 0.95 }),
        _ => ring(8, &|_| r * 1.05),
    }
}
/// A stamp is always the same for the same game.
fn stamp(g: &Game, when: &str) -> String {
    let h = hash(&g.id);
    let ink = mix(color(g.genre()), "#1b1236", 0.5);
    let l = lines(&g.title);
    let y = 14.0 - (l.len() as f64 - 1.0) * 7.0;
    let text: String = l.iter().enumerate().map(|(i, t)| format!(r#"<text y="{:.1}" class="ps-n">{}</text>"#, y + i as f64 * 14.5, esc(t))).collect();
    let gold = if g.gold { format!(r##"<g transform="translate(58 -52)" fill="#b8860b" stroke="#fff3c4" stroke-width="1.500">{}</g>"##, r#"<path d="M0 -15L4.200 -5 15 -4.200 6.700 2.800 9.300 13.300 0 7.500 -9.300 13.300 -6.700 2.800 -15 -4.200 -4.200 -5Z"/>"#) } else { String::new() };
    format!(
        r##"<svg viewBox="-88 -88 176 176" aria-hidden="true"><g transform="rotate({})" style="color:{ink}"><path d="{}" fill="{ink}" fill-opacity=".07" stroke="{ink}" stroke-width="3.200"/><path d="{}" fill="none" stroke="{ink}" stroke-width="1.200"/><g transform="translate(0 -34)">{}</g><g fill="{ink}" text-anchor="middle">{text}<text y="{}" class="ps-d">{}</text></g></g>{gold}</svg>"##,
        (h / 5 % 17) as i32 - 8, frame(h % 5, 76.0), frame(h % 5, 69.0), glyph(g.genre(), 1.15, &ink, 2.1), if h % 5 == 1 { 46 } else { 54 }, esc(when)
    )
}
/// The newest first. A year alone comes after the exact days of that year, and no date at all last.
fn newest(a: &Game, b: &Game) -> std::cmp::Ordering {
    b.finished.cmp(&a.finished).then(a.title.cmp(&b.title))
}

#[component]
pub fn Passport() -> impl IntoView {
    let c = ctx();
    // each year with its games, the newest first
    let years = Memo::new(move |_| c.snap.with(|s| {
        let mut l: Vec<&Game> = s.games.iter().filter(|g| finished(g)).collect();
        l.sort_by(|a, b| newest(a, b));
        let mut v: Vec<(String, Vec<Game>)> = vec![];
        for g in l {
            let y = g.finished.get(..4).unwrap_or("Date not known").to_string();
            match v.last_mut() {
                Some(x) if x.0 == y => x.1.push(g.clone()),
                _ => v.push((y, vec![g.clone()])),
            }
        }
        v
    }));
    let page = move || {
        let v = years.get();
        if v.is_empty() {
            return view! { <div class="none"><p>"No stamps yet. Every game you mark as finished gets its own."</p></div> }.into_any();
        }
        let all: Vec<&Game> = v.iter().flat_map(|x| &x.1).collect();
        let mut kinds: Vec<&str> = all.iter().map(|g| g.genre()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let (n, k, gold, h) = (all.len(), kinds.len(), all.iter().filter(|g| g.gold).count(), all.iter().map(|g| g.minutes()).sum::<u64>());
        view! {
            <header class="ps-h"><div class="ps-c" inner_html=crate::LOGO></div><div><h4>"Passport"</h4><p>{format!("{} from {}{}, {} in all", if n == 1 { "1 stamp".into() } else { format!("{n} stamps") }, if k == 1 { "1 genre".into() } else { format!("{k} genres") }, match gold { 0 => String::new(), 1 => ", 1 with a gold star".into(), g => format!(", {g} with a gold star") }, hours(h))}</p></div></header>
            {v.into_iter().map(|(y, l)| view! {
                <section><h5>{y}<span>{l.len()}</span></h5><div class="ps-g">{l.into_iter().enumerate().map(|(i, g)| {
                    let d = day_text(&g.finished);
                    let say = format!("{}{}{}{}", g.title, if d.is_empty() { String::new() } else { format!(", finished {} {d}", if d.len() == 4 { "in" } else { "on" }) }, if g.minutes() > 0 { format!(", {}", hours(g.minutes())) } else { String::new() }, g.score.map(|s| format!(", you gave it {s}")).unwrap_or_default());
                    let id = g.id.clone();
                    view! { <button class="ps-s" style=format!("--n:{}", i.min(14)) title=say.clone() aria-label=say on:click=move |_| c.show(id.clone()) inner_html=stamp(&g, if d.is_empty() { "Finished" } else { &d })></button> }
                }).collect_view()}</div></section>
            }).collect_view()}
        }.into_any()
    };
    view! { <Drag cls="gal ps-p" inner="ps-b">{page}</Drag> }
}

// ---- taste

#[derive(Clone, PartialEq, Debug, Default)]
struct Taste {
    genre: &'static str,
    done: Vec<(String, String)>,
    left: Vec<(String, String)>,
    /// Started, neither finished nor dropped
    open: Vec<(String, String)>,
}
impl Taste {
    fn all(&self) -> usize {
        self.done.len() + self.left.len() + self.open.len()
    }
    fn rate(&self) -> f64 {
        self.done.len() as f64 / self.all().max(1) as f64
    }
}
/// Every genre with games that have an end and were started. Genres with a single game say little, so they come last.
fn tastes(games: &[Game]) -> Vec<Taste> {
    let mut v: Vec<Taste> = branches(games).into_iter().map(|k| Taste { genre: k, ..Default::default() }).collect();
    for g in games.iter().filter(|g| !g.hidden && !g.live() && !matches!(g.status.as_str(), "Live" | "Endless")) {
        let Some(t) = v.iter_mut().find(|t| t.genre == g.genre()) else { continue };
        let me = (g.id.clone(), g.title.clone());
        if finished(g) {
            t.done.push(me)
        } else if g.status == "Abandoned" {
            t.left.push(me)
        } else if g.minutes() >= 30 || matches!(g.status.as_str(), "Playing" | "Paused") {
            t.open.push(me)
        }
    }
    v.retain(|t| t.all() > 0);
    v.sort_by(|a, b| (b.all() > 1).cmp(&(a.all() > 1)).then(b.rate().total_cmp(&a.rate())).then(b.all().cmp(&a.all())));
    v
}
/// What stands out, in one or two sentences.
fn verdict(v: &[Taste]) -> String {
    let sure: Vec<&Taste> = v.iter().filter(|t| t.all() >= 3).collect();
    let Some(best) = sure.iter().max_by(|a, b| a.rate().total_cmp(&b.rate()).then(a.all().cmp(&b.all()))) else { return "Finish a few more games and this starts to say something about you.".into() };
    let mut s = format!("You finish {} games most: {} of {} started.", best.genre, best.done.len(), best.all());
    if let Some(w) = sure.iter().filter(|t| !t.left.is_empty() && t.genre != best.genre && t.genre != "Other").max_by(|a, b| (a.left.len() as f64 / a.all() as f64).total_cmp(&(b.left.len() as f64 / b.all() as f64))) {
        s += &format!(" {} is where you give up most, {} of {}.", w.genre, w.left.len(), w.all());
    }
    s
}

#[component]
pub fn TasteMap() -> impl IntoView {
    let c: Ctx = ctx();
    let list = Memo::new(move |_| c.snap.with(|s| tastes(&s.games)));
    let at = RwSignal::new(None::<&'static str>);
    let cur = Memo::new(move |_| list.with(|l| l.iter().find(|t| Some(t.genre) == at.get()).or(l.first()).cloned()));
    let chart = move || {
        let l = list.get();
        if l.is_empty() {
            return view! { <div class="none"><p>"Nothing to compare yet. Finished and abandoned games show up here by genre."</p></div> }.into_any();
        }
        let top = l.iter().map(|t| t.done.len().max(t.left.len())).max().unwrap_or(1).max(1) as f64;
        // the dropped side only gets the room it needs
        let most = l.iter().map(|t| t.left.len()).max().unwrap_or(0) as f64;
        let cols = format!("--l:{:.3}fr;--r:{:.3}fr", (most / top).max(0.16), 1.0);
        view! {
            <p class="tm-v">{verdict(&l)}</p>
            <div class="tm-k"><span><i class="no"></i>"Abandoned"</span><span><i></i>"Finished"</span></div>
            <div class="tm-t" style=cols role="list">{l.into_iter().enumerate().map(|(n, t)| {
                let k = t.genre;
                let (a, b) = (t.left.len(), t.done.len());
                let tip = format!("{k}: {b} finished, {a} abandoned, {} still open", t.open.len());
                view! { <button class="tm-r" role="listitem" style=format!("--n:{n}") title=tip.clone() aria-label=tip aria-pressed=move || cur.with(|c| c.as_ref().is_some_and(|c| c.genre == k)).to_string() on:click=move |_| at.set(Some(k)) on:focus=move |_| at.set(Some(k))>
                    <span class="tm-n"><i style=format!("color:{}", color(k)) inner_html=svg(k)></i>{k}</span>
                    <span class="tm-a">{(a > 0).then(|| view! { <b>{a}</b><i style=format!("width:{:.1}%", a as f64 / (most / top).max(0.16) / top * 100.0 * 0.86)></i> })}</span>
                    <span class="tm-z">{(b > 0).then(|| view! { <i style=format!("width:{:.1}%", b as f64 / top * 86.0)></i><b>{b}</b> })}</span>
                    <span class="tm-p">{format!("{:.0}% of {}", t.rate() * 100.0, t.all())}</span>
                </button> }
            }).collect_view()}</div>
        }.into_any()
    };
    let side = move || cur.get().map(|t| {
        let part = |h: &'static str, l: Vec<(String, String)>| (!l.is_empty()).then(|| view! { <h5>{h}</h5><div class="chips">{l.into_iter().map(|(id, n)| view! { <button class="chip" on:click=move |_| c.show(id.clone())>{cut(&n, 34)}</button> }).collect_view()}</div> });
        view! { <h6><b>{t.genre}</b></h6>{part("Finished", t.done)}{part("Abandoned", t.left)}{part("Still open", t.open)} }
    });
    view! { <div class="tm-w"><div class="gal tm-m">{chart}</div><aside class="gal tm-s">{side}</aside></div> }
}

// ---- series

#[component]
pub fn AllSeries() -> impl IntoView {
    let c: Ctx = ctx();
    let l = Memo::new(move |_| c.snap.with(|s| crate::kin::every(&s.games)));
    view! {
        <div class="gal srp">{move || {
            let l = l.get();
            if l.is_empty() {
                return view! { <div class="none"><p>"No series yet. Your tracker knows which games belong together, and Edit has a field for it."</p></div> }.into_any();
            }
            l.into_iter().map(|(name, l)| {
                let done = l.iter().filter(|g| crate::kin::finished(g)).count();
                view! { <section><h5 class="sr-h">{name}<small>{crate::kin::far(&l)}</small></h5><div class="sr-b" class:all={done == l.len()}><i style=format!("transform:scaleX({:.3})", done as f64 / l.len() as f64)></i></div>{crate::kin::row(c, &l, "", Default::default())}</section> }
            }).collect_view().into_any()
        }}</div>
    }
}

// ---- critics

#[derive(Clone, PartialEq, Debug)]
struct Both {
    id: String,
    title: String,
    critic: f64,
    you: f64,
}
impl Both {
    /// Above 0 the player liked it more
    fn gap(&self) -> f64 {
        self.you - self.critic / 10.0
    }
    fn side(&self) -> &'static str {
        match self.gap() { g if g >= 0.75 => "up", g if g <= -0.75 => "dn", _ => "ag" }
    }
}
fn both(games: &[Game]) -> Vec<Both> {
    let mut l: Vec<Both> = games.iter().filter(|g| !g.hidden && g.critic > 0).filter_map(|g| Some(Both { id: g.id.clone(), title: g.title.clone(), critic: g.critic as f64, you: g.score.filter(|s| *s > 0.0)? as f64 })).collect();
    l.sort_by(|a, b| b.gap().total_cmp(&a.gap()).then(a.title.cmp(&b.title)));
    l
}
fn taste_of(l: &[Both]) -> String {
    if l.len() < 3 {
        return "Score a few more games that critics have scored too, and this shows how far apart you are.".into();
    }
    let mean = l.iter().map(|b| b.gap()).sum::<f64>() / l.len() as f64;
    let eq = l.iter().filter(|b| b.side() == "ag").count();
    let s = if mean.abs() < 0.15 { "On average you score games just like the critics do.".to_string() } else { format!("On average you score games {:.1} points {} than critics.", mean.abs(), if mean > 0.0 { "higher" } else { "lower" }) };
    format!("{s} You agree on {eq} of {}.", l.len())
}

#[component]
pub fn Critics() -> impl IntoView {
    let c: Ctx = ctx();
    let l = Memo::new(move |_| c.snap.with(|s| both(&s.games)));
    let at = RwSignal::new(None::<String>);
    let page = move || {
        let l = l.get();
        if l.is_empty() {
            return view! { <div class="none"><p>"Nothing to compare yet. Games with a score from you and from critics show up here."</p></div> }.into_any();
        }
        // both axes show the same stretch of points, so the diagonal is where you agree
        let low = l.iter().map(|b| (b.critic / 10.0).min(b.you)).fold(8.0, f64::min).floor().clamp(0.0, 8.0);
        let to = move |v: f64| (v - low) / (10.0 - low) * 100.0;
        let ticks: Vec<f64> = (low as i32..=10).filter(|t| low > 3.0 || t % 2 == 0).map(|t| t as f64).collect();
        view! {
            <p class="tm-v">{taste_of(&l)}</p>
            <div class="tm-k cr-k"><span><i></i>"You liked it more"</span><span><i class="ag"></i>"You agree"</span><span><i class="no"></i>"Critics liked it more"</span></div>
            <div class="cr">
                <span class="cr-y">"Your score"</span>
                <div class="cr-p">
                    {ticks.iter().map(|t| { let v = to(*t); view! { <i class="gh" style=format!("bottom:{v:.1}%")><span>{format!("{t}")}</span></i><i class="gv" style=format!("left:{v:.1}%")><span>{format!("{:.0}", t * 10.0)}</span></i> } }).collect_view()}
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d="M0 100L100 0" /></svg>
                    {l.iter().enumerate().map(|(n, b)| {
                        let (id, i2, i3) = (b.id.clone(), b.id.clone(), b.id.clone());
                        let tip = format!("{}: you {}, critics {:.0}", b.title, b.you, b.critic);
                        view! { <button class=format!("cr-d {}", b.side()) class:on=move || at.with(|a| a.as_ref() == Some(&i3)) style=format!("left:{:.2}%;bottom:{:.2}%;--n:{}", to(b.critic / 10.0), to(b.you), n % 20) aria-label=tip.clone()
                            on:mouseenter={ let id = id.clone(); move |_| at.set(Some(id.clone())) } on:focus=move |_| at.set(Some(i2.clone())) on:mouseleave=move |_| at.set(None) on:click=move |_| c.show(id.clone())></button> }
                    }).collect_view()}
                    {let l = l.clone(); move || at.get().and_then(|a| l.iter().find(|b| b.id == a).cloned()).map(|b| { let (x, y) = (to(b.critic / 10.0), to(b.you)); view! {
                        <div class="cr-t" class:lf={x > 60.0} class:bl={y > 80.0} style=format!("left:{x:.1}%;bottom:{y:.1}%")><b>{b.title}</b><span>{format!("You {}, critics {:.0}", b.you, b.critic)}</span></div>
                    } })}
                </div>
                <span class="cr-x">"Critics"</span>
            </div>
        }.into_any()
    };
    let side = move || {
        let l = l.get();
        let part = |h: &'static str, v: Vec<Both>| (!v.is_empty()).then(|| view! { <h5>{h}</h5>{v.into_iter().map(|b| { let id = b.id.clone(); let i2 = b.id.clone(); view! {
            <button class="cr-r" on:click=move |_| c.show(id.clone()) on:mouseenter=move |_| at.set(Some(i2.clone())) on:mouseleave=move |_| at.set(None)><b>{cut(&b.title, 30)}</b><span>{format!("{} and {:.0}", b.you, b.critic)}</span><em>{format!("{}{:.1}", if b.gap() > 0.0 { "+" } else { "−" }, b.gap().abs())}</em></button>
        } }).collect_view()} });
        let up = l.iter().filter(|b| b.side() == "up").take(6).cloned().collect();
        let dn = l.iter().rev().filter(|b| b.side() == "dn").take(6).cloned().collect();
        view! { {part("You liked these more", up)}{part("Critics liked these more", dn)} }
    };
    view! { <div class="tm-w"><div class="gal tm-m cr-m">{page}</div><aside class="gal tm-s">{side}</aside></div> }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(id: &str, genre: &str, status: &str) -> Game {
        Game { id: id.into(), title: id.into(), status: status.into(), site_min: 60, info: Some(Info { genre: genre.into(), ..Default::default() }), ..Default::default() }
    }

    #[test]
    fn titles_fit_a_stamp() {
        for t in ["Hades II", "The Legend of Zelda: Tears of the Kingdom", "Supercalifragilisticexpialidocious", "A", ""] {
            let l = lines(t);
            assert!(l.len() <= 3 && l.iter().all(|x| x.chars().count() <= 16), "{l:?}");
        }
        assert!(stamp(&g("<x>", "RPG", "Finished"), "Dec 22, 2026").contains("&lt;x&gt;"));
    }

    #[test]
    fn a_year_alone_comes_after_its_days() {
        let mut l: Vec<Game> = ["", "2024", "2025-01-01", "2024-01-01", "2024-12-31"].map(|f| Game { finished: f.into(), ..Default::default() }).to_vec();
        l.sort_by(newest);
        assert_eq!(l.iter().map(|g| g.finished.as_str()).collect::<Vec<_>>(), ["2025-01-01", "2024-12-31", "2024-01-01", "2024", ""]);
    }
    #[test]
    fn taste_compares_what_was_started() {
        let mut l = vec![g("a", "RPG", "Finished"), g("b", "RPG", "Finished"), g("c", "RPG", "Abandoned"), g("d", "Horror", "Abandoned"), g("e", "Horror", "Abandoned"), g("f", "Horror", "Playing"), g("h", "Sports", "Finished"), g("i", "Shooter", "Live")];
        l.push(Game { site_min: 0, ..g("j", "RPG", "Planned") });
        let t = tastes(&l);
        assert_eq!(t.iter().map(|t| (t.genre, t.done.len(), t.left.len(), t.open.len())).collect::<Vec<_>>(), [("RPG", 2, 1, 0), ("Horror", 0, 2, 1), ("Sports", 1, 0, 0)]);
        assert_eq!(verdict(&t), "You finish RPG games most: 2 of 3 started. Horror is where you give up most, 2 of 3.");
        assert!(verdict(&[]).starts_with("Finish a few"));
    }

    #[test]
    fn critics_are_weighed_against_you() {
        let s = |id: &str, you: f32, critic: u32| Game { score: Some(you), critic, ..g(id, "RPG", "Finished") };
        let l = both(&[s("a", 9.0, 70), s("b", 6.0, 90), s("c", 8.0, 81), s("d", 0.0, 90), s("e", 8.0, 0)]);
        assert_eq!(l.iter().map(|b| (b.id.as_str(), b.side())).collect::<Vec<_>>(), [("a", "up"), ("c", "ag"), ("b", "dn")]);
        assert_eq!(taste_of(&l), "On average you score games 0.4 points lower than critics. You agree on 1 of 3.");
    }
}
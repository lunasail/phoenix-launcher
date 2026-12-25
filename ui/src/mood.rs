//! Things that set the mood: seasons, sounds, the weather over Atlas and a short scene as a game starts.
use crate::util::*;
use crate::{anim, api, ctx, focus, Ctx};
use leptos::prelude::*;
use shared::*;
use std::cell::{Cell, RefCell};
use std::time::Duration;
use wasm_bindgen::JsCast;

// ---- seasons

/// 0 winter, 1 spring, 2 summer, 3 autumn.
pub fn season(day: i64, south: bool) -> usize {
    ((ymd(day).1 % 12 / 3) as usize + if south { 2 } else { 0 }) % 4
}
/// The season on the tree, nothing when the player doesn't want it.
pub fn now_season(c: Ctx) -> Option<usize> {
    c.snap.with(|s| s.settings.season.then(|| season(crate::cal::local_day(now()), s.settings.spot.is_some_and(|p| p.0 < 0.0))))
}
/// What a node wears: snow on its top, blossom, a leaf, or one that has turned. `t` is its highest point, `w` and `y` where its shoulders are.
pub fn dress(k: usize, id: &str, t: f64, w: f64, y: f64) -> String {
    let h = hash(id) / 11;
    let leaf = |x: f64, y: f64, a: i32, c: &str| format!(r##"<g transform="translate({x:.1} {y:.1}) rotate({a})"><path d="M0 0Q-7 -7 0 -17Q7 -7 0 0Z" fill="{c}" stroke="#0a0d20" stroke-width="1.200"/><path d="M0 0V-12" stroke="#0a0d2066" stroke-width="1"/></g>"##);
    // the snow's lower edge follows the roof, so the sign below stays free
    let at = |q: f64| t + (y - t) * q;
    // thinner on a flat plate, where a logo needs the room
    let d = if y - t < 3.0 { 0.45 } else { 1.0 };
    match k {
        0 => format!(
            r##"<path d="M{w:.1} {y:.1}L0 {t:.1}L{:.1} {y:.1}Q{:.1} {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Q{:.1} {:.1} {w:.1} {y:.1}Z" fill="#f4f8ff" stroke="#c4d6f2" stroke-width="1"/>"##,
            -w, -w * 0.86, y + 5.0 * d, -w * 0.62, at(0.62) + 5.0 * d, -w * 0.5, at(0.5) + 9.0 * d, -w * 0.3, at(0.3) + 5.0 * d, -w * 0.1, t + 10.0 * d, w * 0.12, at(0.12) + 6.0 * d, w * 0.35, at(0.35) + 11.0 * d, w * 0.55, at(0.55) + 5.0 * d, w * 0.8, y + 5.0 * d
        ),
        1 if h % 5 < 3 => (0..1 + h % 2).map(|i| { let (x, z) = if i == 0 { (-w * 0.9, y) } else { (w * 0.4, t * 0.88) }; let p: String = (0..5).map(|n| format!(r##"<ellipse cy="-4.500" rx="3" ry="4.300" fill="#ffc4dd" transform="rotate({})"/>"##, n * 72)).collect(); format!(r##"<g transform="translate({x:.1} {z:.1})">{p}<circle r="2" fill="#ffe08a"/></g>"##) }).collect(),
        2 if h % 5 < 3 => leaf(-w * 0.82, y + 1.0, -38, "#5fc97a") + &if h % 2 == 0 { leaf(-w * 0.82, y + 1.0, 12, "#86dd8f") } else { String::new() },
        3 if h % 5 < 4 => leaf(-w * 0.82, y + 1.0, -38, ["#f08a3a", "#e0563a", "#f2c04a"][(h % 3) as usize]) + &if h % 2 == 0 { leaf(-w * 0.82, y + 1.0, 14, "#d9772e") } else { String::new() },
        _ => String::new(),
    }
}
/// Snow, petals, fireflies or leaves in the air, behind the tree.
#[component]
pub fn Air() -> impl IntoView {
    let c = ctx();
    let k = Memo::new(move |_| now_season(c));
    move || k.get().map(|k| view! {
        <div class=format!("sn-w s{k}") aria-hidden="true">{(0..16).map(|i: i32| view! { <i style=format!("left:{}%;top:{}%;--d:-{:.1}s;--t:{}s;--x:{}px;--z:{:.2}", (i * 37 + 5) % 100, if k == 2 { (i * 53 + 11) % 90 } else { -4 }, i as f64 * 2.7, [16, 21, 26][i as usize % 3], [46, -38, 90][i as usize % 3], 0.6 + (i % 4) as f64 * 0.22)></i> }).collect_view()}</div>
    })
}

// ---- colours

/// The colour of the last game over the theme's own, for the outermost element.
pub fn hue(c: Ctx) -> String {
    c.snap.with(|s| if s.hue.len() == 7 && s.hue.starts_with('#') { format!("--a:{0};--c:{0};--hu:{0};--l:{0}33;--on:#10101c", s.hue) } else { String::new() })
}

// ---- sounds

#[derive(Clone, Copy, PartialEq)]
pub enum Say {
    /// A button
    Tap,
    /// Another game
    Step,
    /// A game starts
    Go,
}
struct Voice {
    ctx: web_sys::AudioContext,
    hiss: web_sys::AudioBuffer,
    last: f64,
}
thread_local! {
    static VOICE: RefCell<Option<Voice>> = const { RefCell::new(None) };
    static LEVEL: Cell<(u32, &'static str)> = const { Cell::new((0, "tree")) };
}
fn voice() -> Option<Voice> {
    let ctx = web_sys::AudioContext::new().ok()?;
    // half a second of noise is enough for a quill and a wave
    let rate = ctx.sample_rate();
    let hiss = ctx.create_buffer(1, (rate * 0.6) as u32, rate).ok()?;
    let mut s = 0x9e3779b9u32;
    let d: Vec<f32> = (0..(rate * 0.6) as usize)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect();
    hiss.copy_to_channel(&d, 0).ok()?;
    Some(Voice { ctx, hiss, last: 0.0 })
}
impl Voice {
    /// A tone that slides from one pitch to another: start, length, pitches, loudness.
    fn tone(&self, at: f64, len: f64, from: f32, to: f32, loud: f32, soft: bool) -> Option<()> {
        let (o, g, t) = (self.ctx.create_oscillator().ok()?, self.ctx.create_gain().ok()?, self.ctx.current_time() + at);
        o.set_type(if soft { web_sys::OscillatorType::Sine } else { web_sys::OscillatorType::Triangle });
        o.frequency().set_value_at_time(from, t).ok()?;
        o.frequency().exponential_ramp_to_value_at_time(to, t + len).ok()?;
        g.gain().set_value_at_time(0.0001, t).ok()?;
        g.gain().exponential_ramp_to_value_at_time(loud, t + (len * 0.12).min(0.02)).ok()?;
        g.gain().exponential_ramp_to_value_at_time(0.0001, t + len).ok()?;
        o.connect_with_audio_node(&g).ok()?;
        g.connect_with_audio_node(&self.ctx.destination()).ok()?;
        o.start_with_when(t).ok()?;
        o.stop_with_when(t + len + 0.02).ok()
    }
    /// Noise through a filter: a scratch when high and short, a wave when low and long.
    fn noise(&self, at: f64, len: f64, from: f32, to: f32, narrow: f32, loud: f32) -> Option<()> {
        let (s, f, g, t) = (self.ctx.create_buffer_source().ok()?, self.ctx.create_biquad_filter().ok()?, self.ctx.create_gain().ok()?, self.ctx.current_time() + at);
        s.set_buffer(Some(&self.hiss));
        s.set_loop(true);
        f.set_type(if narrow > 0.0 { web_sys::BiquadFilterType::Bandpass } else { web_sys::BiquadFilterType::Lowpass });
        f.q().set_value(narrow.max(0.5));
        f.frequency().set_value_at_time(from, t).ok()?;
        f.frequency().linear_ramp_to_value_at_time(to, t + len).ok()?;
        g.gain().set_value_at_time(0.0001, t).ok()?;
        g.gain().linear_ramp_to_value_at_time(loud, t + len * 0.35).ok()?;
        g.gain().linear_ramp_to_value_at_time(0.0001, t + len).ok()?;
        s.connect_with_audio_node(&f).ok()?;
        f.connect_with_audio_node(&g).ok()?;
        g.connect_with_audio_node(&self.ctx.destination()).ok()?;
        s.start_with_when(t).ok()?;
        #[allow(deprecated)]
        s.stop_with_when(t + len + 0.02).ok()
    }
    fn say(&self, what: Say, look: &str, v: f32) -> Option<()> {
        match (look, what) {
            ("quest", Say::Go) => (0..4).try_for_each(|i| self.noise(i as f64 * 0.13, 0.12, 2600.0 + i as f32 * 300.0, 3600.0, 1.4, 0.16 * v)),
            ("quest", s) => {
                let q = if s == Say::Step { 0.6 } else { 1.0 };
                self.noise(0.0, 0.055, 3000.0, 4200.0, 1.6, 0.13 * v * q)?;
                self.noise(0.06, 0.05, 4000.0, 2900.0, 1.6, 0.1 * v * q)
            }
            ("atlas", Say::Go) => {
                self.noise(0.0, 1.5, 260.0, 900.0, 0.0, 0.34 * v)?;
                self.tone(0.15, 0.9, 196.0, 294.0, 0.07 * v, true)
            }
            ("atlas", s) => self.noise(0.0, if s == Say::Step { 0.42 } else { 0.28 }, 320.0, 760.0, 0.0, (if s == Say::Step { 0.18 } else { 0.24 }) * v),
            ("focus", Say::Go) => {
                self.tone(0.0, 0.9, 110.0, 55.0, 0.24 * v, true)?;
                self.tone(0.0, 0.5, 220.0, 440.0, 0.05 * v, true)
            }
            ("focus", s) => self.tone(0.0, 0.07, if s == Say::Step { 170.0 } else { 230.0 }, 95.0, 0.2 * v, true),
            (_, Say::Go) => [523.3, 659.3, 784.0, 1046.5].iter().enumerate().try_for_each(|(i, f)| self.tone(i as f64 * 0.085, 0.42, *f, *f, 0.06 * v, true)),
            (_, Say::Step) => self.tone(0.0, 0.07, 660.0, 520.0, 0.045 * v, true),
            _ => self.tone(0.0, 0.055, 920.0, 560.0, 0.07 * v, false),
        }
    }
}
pub fn say(what: Say) {
    let (level, look) = LEVEL.get();
    if level == 0 {
        return;
    }
    VOICE.with_borrow_mut(|v| {
        if v.is_none() {
            *v = voice();
        }
        let Some(v) = v else { return };
        let t = anim::clock();
        // one touch often does two things at once, that's still one sound
        if t - v.last < 70.0 && what != Say::Go {
            return;
        }
        // Windows lists the sound under its own name once Phoenix asks for it. After a while the speakers may be others
        if v.last == 0.0 || t - v.last > 20_000.0 {
            api::send("sounded", api::None_ {})
        }
        v.last = t;
        let _ = v.ctx.resume();
        let _ = v.say(what, look, if level > 1 { 1.0 } else { 0.42 });
        // silence costs nothing once the sound device is let go
        set_timeout(move || VOICE.with_borrow(|v| if let Some(v) = v { if v.last == t { drop(v.ctx.suspend()) } }), Duration::from_millis(3000));
    })
}
/// Listens for touches anywhere in the window.
pub fn listen(c: Ctx) {
    Effect::new(move |_| LEVEL.set((c.snap.with(|s| s.settings.sounds), c.look())));
    let ear = window_event_listener(leptos::ev::click, |e| {
        let on = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|t| t.closest("button:not(:disabled),[role=button],.isl").ok().flatten());
        if on.is_some() {
            say(Say::Tap)
        }
    });
    on_cleanup(move || ear.remove());
    Effect::new(move |old: Option<String>| {
        let id = c.sel.get();
        if old.as_ref().is_some_and(|o| !o.is_empty() && *o != id) {
            say(Say::Step)
        }
        id
    });
    Effect::new(move |_| if c.boom.with(|b| b.is_some()) { say(Say::Go) });
}

// ---- weather

/// The weather at the player's place, over the sea.
#[component]
pub fn Weather(sky: RwSignal<Option<Sky>>) -> impl IntoView {
    let c = ctx();
    let ask = move || leptos::task::spawn_local(async move {
        if let Ok(s) = api::call::<Option<Sky>>("sky", api::None_ {}).await {
            let _ = sky.try_set(s);
        }
    });
    let at = Memo::new(move |_| c.snap.with(|s| s.settings.spot));
    Effect::new(move |_| if at.get().is_some() { ask() } else { sky.set(None) });
    if let Ok(h) = set_interval_with_handle(move || if at.get_untracked().is_some() { ask() }, Duration::from_secs(600)) {
        on_cleanup(move || h.clear())
    }
    let what = Memo::new(move |_| sky.with(|s| s.as_ref().map(|s| (s.kind.clone(), s.hard, s.night, s.wind.min(60)))));
    move || what.get().map(|(kind, hard, night, wind)| {
        let lean = wind as f64 * 0.6;
        // two or three sheets of drops, each moved as a whole
        let n = match (kind.as_str(), hard) { ("rain" | "snow", false) => 2, ("rain" | "storm" | "snow", _) => 3, _ => 0 };
        let snow = kind == "snow";
        let clouds = match kind.as_str() { "clear" => 0, "fog" => 5, "cloud" => 5, _ => 4 };
        view! {
            <div class=format!("we-w {kind}") aria-hidden="true">
                {night.then(|| view! { <div class="we-n"></div> })}
                {(0..clouds).map(|i: i32| view! { <b style=format!("top:{}%;--d:-{}s;--t:{}s;--s:{:.2}", (i * 41 + 3) % 80, i * 23, 90 - wind.min(50) as i32 + i * 9, 0.8 + (i % 3) as f64 * 0.35)></b> }).collect_view()}
                {(n > 0).then(|| view! { <div class="we-f" class:snow=snow style=format!("--r:{:.0}deg", lean * 0.45)>{(0..n).map(|i: i32| view! { <i style=format!("--o:{}px;--t:{:.2}s;--z:{}", i * 97, if snow { 11.0 + i as f64 * 4.0 } else { 0.8 + i as f64 * 0.22 }, [320, 250, 410][i as usize])></i> }).collect_view()}</div> })}
                {(kind == "storm").then(|| view! { <u></u> })}
            </div>
        }
    })
}
/// The same in a few signs, next to the clock.
#[component]
pub fn Degrees(sky: RwSignal<Option<Sky>>) -> impl IntoView {
    move || sky.get().map(|s| {
        let k = match (s.kind.as_str(), s.night) { ("clear", true) => "moon", ("clear", _) => "sun", (k, _) => match k { "rain" => "rain", "snow" => "snow", "fog" => "fog", "storm" => "storm", _ => "cloud" } };
        view! { <span class="we-d" title=move || format!("{} outside", match k { "moon" => "Clear night", "sun" => "Sunny", "rain" => "Rain", "snow" => "Snow", "fog" => "Fog", "storm" => "Thunderstorm", _ => "Clouds" })><span class="ico" inner_html=svg(k)></span>{format!("{}°", s.temp)}</span> }
    })
}

/// Where the weather comes from. Only this place is ever sent, to a free weather service without an account.
#[component]
pub fn Place() -> impl IntoView {
    #[derive(serde::Serialize)]
    struct N {
        name: String,
    }
    type Spots = Vec<(String, f64, f64)>;
    let c = ctx();
    let list = RwSignal::new(None::<Result<Spots, String>>);
    let busy = RwSignal::new(false);
    let field = NodeRef::<leptos::html::Input>::new();
    let have = Memo::new(move |_| c.snap.with(|s| s.settings.spot.map(|_| s.settings.place.clone())));
    let look = move || {
        let Some(name) = field.get_untracked().map(|i| i.value().trim().to_string()).filter(|n| n.chars().count() > 1) else { return };
        busy.set(true);
        leptos::task::spawn_local(async move {
            let r = api::call::<Spots>("places", N { name }).await;
            let _ = (list.try_set(Some(r)), busy.try_set(false));
        })
    };
    view! {
        <div class="row col"><div><b>"Weather over Atlas"</b><small>"Rain, snow, fog and clouds as they are outside. Phoenix sends only the place to Open-Meteo, a free weather service."</small></div>
            {move || match have.get() {
                Some(p) => view! { <div class="line"><span class="dir"><span class="ico" inner_html=svg("sun")></span>{p}<button class="ib sm" aria-label="Forget this place" inner_html=svg("x") on:click=move |_| { list.set(None); c.tune(|s| { s.place = String::new(); s.spot = None }) }></button></span></div> }.into_any(),
                None => view! {
                    <div class="gd-n"><input placeholder="Your city" spellcheck="false" aria-label="Your city" node_ref=field on:keydown=move |e| if e.key() == "Enter" { look() } /><button class="btn" class:spin=move || busy.get() disabled=move || busy.get() on:click=move |_| look()>{move || busy.get().then(|| view! { <span class="ico" inner_html=svg("sync")></span> })}"Find it"</button></div>
                    {move || list.get().map(|r| match r {
                        Err(e) => view! { <p class="tde">{e}</p> }.into_any(),
                        Ok(l) if l.is_empty() => view! { <p class="tde">"No place by that name."</p> }.into_any(),
                        Ok(l) => view! { <div class="dirs">{l.into_iter().map(|(n, a, b)| { let t = n.clone(); view! { <button class="btn" on:click=move |_| c.tune(|s| { s.place = n.clone(); s.spot = Some((a, b)) })>{t}</button> } }).collect_view()}</div> }.into_any(),
                    })}
                }.into_any(),
            }}</div>
    }
}

// ---- launch scenes

/// Plays over the page while a game starts. It never takes a click, and never holds the game up.
#[component]
pub fn Scene() -> impl IntoView {
    let c = ctx();
    let at = RwSignal::new(None::<Game>);
    Effect::new(move |_| {
        let Some(id) = c.boom.get() else { return };
        let g = c.snap.with_untracked(|s| if s.settings.scenes { s.games.iter().find(|g| g.id == id && g.installed).cloned() } else { None });
        if g.is_none() || anim::calm() {
            return;
        }
        at.set(g);
        set_timeout(move || drop(at.try_set(None)), Duration::from_millis(2400));
    });
    let look = move || untrack(|| c.look());
    move || at.get().map(|g| {
        let (tint, title) = (color(g.genre()), g.title.clone());
        let art = focus::scene(&g).0;
        let pic = move || (!art.is_empty()).then(|| view! { <img src=art.clone() alt="" /> });
        match look() {
            "quest" => {
                // the way there, drawn while you wait
                let h = hash(&g.title) as f64;
                let y = |k: f64| 90.0 + ((h / k) % 70.0) - 35.0;
                let (a, b, d) = (y(3.0), y(7.0), y(11.0));
                let route = format!("M60 {:.0}C160 {:.0} 220 {a:.0} 300 {a:.0}S430 {b:.0} 520 {b:.0}S660 {d:.0} 740 {d:.0}", 130.0, 150.0);
                view! { <div class="sc-w sc-q" aria-hidden="true"><div class="sc-p"><svg viewBox="0 0 800 180" preserveAspectRatio="xMidYMid slice"><g fill="none" stroke="#6b4a1e" stroke-opacity=".28" stroke-width="2"><path d="M120 30q20 -18 40 0t40 0M560 150q20 -18 40 0t40 0"/><path d="M380 40l18 -26 18 26M404 40l14 -20 16 20M640 52l16 -24 18 24"/></g><path class="sc-r" d=route pathLength="100" fill="none" stroke="#a8321e" stroke-width="4" stroke-linecap="round" stroke-dasharray="2 2.500"/><path class="sc-x" d=format!("M728 {:.0}l24 24m0 -24l-24 24", d - 12.0) stroke="#a8321e" stroke-width="6" stroke-linecap="round"/></svg></div></div> }.into_any()
            }
            "focus" => view! { <div class="sc-w sc-f" aria-hidden="true"><i></i></div> }.into_any(),
            "atlas" => view! { <div class="sc-w sc-a" aria-hidden="true">
                {(0..3).map(|i| view! { <svg class=format!("sc-s w{i}") viewBox="0 0 1600 700" preserveAspectRatio="none"><path d="M0 60Q100 0 200 60T400 60T600 60T800 60T1000 60T1200 60T1400 60T1600 60V700H0Z"/></svg> }).collect_view()}
                <div class="sc-b"><svg viewBox="-30 -30 60 50">{view! { <g inner_html=crate::atlas::SHIP></g> }}</svg><b>{title}</b></div>
            </div> }.into_any(),
            _ => {
                let roots: String = (0..11).map(|i| {
                    let a = i as f64 / 11.0 * std::f64::consts::TAU + 0.3;
                    let (x, y) = (a.cos() * 760.0, a.sin() * 520.0);
                    format!(r#"<path class="sc-l" style="--n:{i}" pathLength="1" d="M{x:.0} {y:.0}Q{:.0} {:.0} {:.0} {:.0}"/>"#, x * 0.5 - y * 0.16, y * 0.5 + x * 0.16, a.cos() * 128.0, a.sin() * 128.0)
                }).collect();
                view! { <div class="sc-w sc-t" style=format!("--c:{tint}") aria-hidden="true">
                    <svg viewBox="-700 -400 1400 800" preserveAspectRatio="xMidYMid slice" inner_html=roots></svg>
                    <div class="sc-h"><div>{pic}<i inner_html=svg(g.genre())></i></div></div><b>{title}</b>
                </div> }.into_any()
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons_turn_around_in_the_south() {
        let d = |m| days(2026, m, 15);
        assert_eq!([12, 1, 3, 6, 9, 11].map(|m| season(d(m), false)), [0, 0, 1, 2, 3, 3]);
        assert_eq!([12, 6].map(|m| season(d(m), true)), [2, 0]);
    }

    #[test]
    fn snow_lies_on_every_node() {
        assert!((0..20).all(|i| dress(0, &i.to_string(), -20.0, 15.0, -11.0).contains("#f4f8ff")));
        assert!(dress(9, "x", -20.0, 15.0, -11.0).is_empty());
    }
}
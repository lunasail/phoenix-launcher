//! Answers about the whole list: games that feel alike, when each one was first played, and which planned ones this PC can run.
use crate::{deeds, online, shown, unix, Data, Store};
use shared::{day, gear, Fit, Game};
use std::collections::{HashMap, HashSet};
use tauri::State;

/// Tags that say nothing about how a game feels.
const DULL: [&str; 24] = ["Singleplayer", "Multiplayer", "Action", "Adventure", "Indie", "Great Soundtrack", "Early Access", "Free to Play", "Casual", "Difficult", "Classic", "Controller", "Replay Value", "Family Friendly", "Online Co-Op", "PvP", "Moddable", "Remake", "VR", "Violent", "Gore", "Nudity", "Sexual Content", "Mature"];

/// The most alike first, each with what they share.
fn closest(me: &Game, games: &[Game], tags: &HashMap<u32, &[u32]>, names: &HashMap<u32, String>) -> Vec<(String, String)> {
    let none: &[u32] = &[];
    let of = |g: &Game| tags.get(&g.steam_id).copied().unwrap_or(none);
    let mut seen: HashMap<u32, f32> = HashMap::new();
    for g in games {
        of(g).iter().for_each(|t| *seen.entry(*t).or_default() += 1.0);
    }
    let all = games.len().max(1) as f32;
    // a tag few games have says more, and so does one near the top of the list
    let weight = |i: usize, t: &u32| {
        let dull = names.get(t).is_some_and(|n| DULL.contains(&n.as_str()));
        (all / seen.get(t).copied().unwrap_or(1.0)).ln().max(0.05) * (1.0 - i as f32 * 0.045).max(0.3) * if dull { 0.25 } else { 1.0 }
    };
    let vec = |g: &Game| of(g).iter().enumerate().map(|(i, t)| (*t, weight(i, t))).collect::<HashMap<u32, f32>>();
    let len = |v: &HashMap<u32, f32>| v.values().map(|x| x * x).sum::<f32>().sqrt().max(0.001);
    let mine = vec(me);
    let maker = |g: &Game| g.info.as_ref().map(|i| i.dev.to_lowercase()).unwrap_or_default();
    let mut out: Vec<(f32, String, String)> = games
        .iter()
        .filter(|g| g.id != me.id && !g.hidden && (me.series.is_empty() || g.series != me.series) && online::plain(&g.title) != online::plain(&me.title))
        .filter_map(|g| {
            let theirs = vec(g);
            let mut both: Vec<(f32, u32)> = mine.iter().filter_map(|(t, a)| Some((a * theirs.get(t)?, *t))).collect();
            both.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let same = me.genre() == g.genre() && me.genre() != "Other";
            let kin = !maker(me).is_empty() && maker(me) == maker(g);
            let mut score = if mine.is_empty() || theirs.is_empty() { if same { 0.24 } else { 0.0 } } else { both.iter().map(|x| x.0).sum::<f32>() / len(&mine) / len(&theirs) };
            score += if kin { 0.12 } else { 0.0 } + if same { 0.04 } else { 0.0 } + if me.tier() == g.tier() { 0.02 } else { 0.0 };
            let mut why: Vec<String> = both.iter().filter_map(|x| names.get(&x.1)).filter(|n| !DULL.contains(&n.as_str())).take(2).cloned().collect();
            if kin {
                why.insert(0, "Same makers".into());
                why.truncate(2);
            }
            if why.is_empty() {
                why.push(g.genre().into())
            }
            (score > 0.2).then(|| (score, g.id.clone(), why.join(", ")))
        })
        .collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    out.into_iter().take(8).map(|x| (x.1, x.2)).collect()
}

#[tauri::command(async)]
pub fn alike(st: State<Store>, id: String) -> Vec<(String, String)> {
    let (bare, online) = { let d = st.data.lock().unwrap(); (d.tag_names.is_empty(), d.settings.online) };
    if bare && online {
        if let Ok(n) = online::tag_names() {
            st.data.lock().unwrap().tag_names = n;
            st.save();
        }
    }
    let d = st.data.lock().unwrap();
    let games = shown(&d);
    let Some(me) = games.iter().find(|g| g.id == id) else { return vec![] };
    let tags = d.infos.iter().map(|(k, x)| (*k, x.1.tags.as_slice())).filter(|x| !x.1.is_empty()).collect();
    closest(me, &games, &tags, &d.tag_names)
}

/// When a game first came into the player's life, by everything this PC knows. The first achievement comes closest for old games.
fn first(g: &Game, d: &Data, deed: Option<i64>) -> Option<i64> {
    let runs = d.sessions.iter().filter(|s| s.id == g.id).map(|s| s.start);
    let days = [&g.started, &g.finished].into_iter().filter_map(|x| day(x)).map(|x| x * 86400 + 43200);
    runs.chain(days).chain(deed).chain([g.last]).filter(|t| *t > 0).min()
}
#[tauri::command(async)]
pub fn firsts(st: State<Store>) -> HashMap<String, i64> {
    let games = shown(&st.data.lock().unwrap());
    let earned: HashMap<u32, i64> = games.iter().filter(|g| g.steam_id > 0 && g.minutes() > 0).filter_map(|g| Some((g.steam_id, deeds::read(g.steam_id, &HashMap::new()).list.iter().filter(|x| x.got && x.at > 0).map(|x| x.at).min()?))).collect();
    let d = st.data.lock().unwrap();
    games.iter().filter_map(|g| Some((g.id.clone(), first(g, &d, earned.get(&g.steam_id).copied())?))).collect()
}

/// Every planned PC game against this PC. What the games ask for is read from the store once a month.
#[tauri::command(async)]
pub fn fits(st: State<Store>) -> Vec<Fit> {
    let (games, online) = { let d = st.data.lock().unwrap(); (shown(&d), d.settings.online) };
    let pc = |g: &Game| g.steam_id > 0 && (g.plats.is_empty() || g.plats.iter().any(|p| p == "pc"));
    let list: Vec<&Game> = games.iter().filter(|g| !g.hidden && g.status == "Planned" && pc(g)).collect();
    let todo: Vec<u32> = {
        let d = st.data.lock().unwrap();
        let old = unix() - 30 * 86400;
        let mut seen = HashSet::new();
        list.iter().map(|g| g.steam_id).filter(|i| seen.insert(*i) && d.reqs.get(i).is_none_or(|r| r.0 < old)).take(if online { 90 } else { 0 }).collect()
    };
    for four in todo.chunks(4) {
        std::thread::scope(|t| {
            for id in four {
                let st = &st;
                t.spawn(move || {
                    let x = online::details(*id);
                    if x.found {
                        st.data.lock().unwrap().reqs.insert(*id, (unix(), x.min, x.rec));
                    }
                });
            }
        });
    }
    if !todo.is_empty() {
        st.save()
    }
    let d = st.data.lock().unwrap();
    let mut out: Vec<Fit> = list
        .iter()
        .map(|g| {
            let (level, part, need, ratio) = d.reqs.get(&g.steam_id).map(|r| gear::judge(&r.1, &r.2, &st.pc)).unwrap_or_default();
            // a game that only names a minimum has nothing more to ask for
            let level = if level == 2 && ratio >= gear::ENOUGH { 3 } else { level };
            Fit { id: g.id.clone(), title: g.title.clone(), level, part, need, ratio }
        })
        .collect();
    // the hardest ones first, the unknown last
    out.sort_by(|a, b| (a.level == 0).cmp(&(b.level == 0)).then(a.level.cmp(&b.level)).then(a.ratio.total_cmp(&b.ratio)).then(a.title.cmp(&b.title)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{Info, Session};

    #[test]
    fn rare_shared_tags_bring_games_together() {
        let g = |n: u32, t: &str, genre: &str, series: &str| Game { id: t.into(), title: t.into(), steam_id: n, series: series.into(), info: Some(Info { genre: genre.into(), ..Default::default() }), ..Default::default() };
        let l = [g(1, "Slay", "Roguelike", ""), g(2, "Balatro", "Roguelike", ""), g(3, "Doom", "Shooter", "Doom"), g(4, "Quake", "Shooter", ""), g(5, "Doom 2", "Shooter", "Doom"), g(0, "Halo", "Shooter", "")];
        let t: [(u32, &[u32]); 5] = [(1, &[10, 11, 1]), (2, &[11, 10, 1]), (3, &[20, 21, 1]), (4, &[20, 1]), (5, &[20, 21, 1])];
        let names = [(10, "Deckbuilding"), (11, "Card Game"), (20, "FPS"), (21, "Demons"), (1, "Singleplayer")].map(|(k, v)| (k, v.to_string())).into();
        let r = |i: usize| closest(&l[i], &l, &t.into(), &names);
        assert_eq!(r(0), [("Balatro".to_string(), "Deckbuilding, Card Game".to_string())]);
        // the same series has its own place, and a game without tags goes by genre
        assert_eq!(r(2).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Quake", "Halo"]);
        assert_eq!(r(5)[0].1, "Shooter");
    }
    #[test]
    fn the_earliest_sign_counts() {
        let g = Game { id: "a".into(), last: 900, ..Default::default() };
        let d = Data { sessions: vec![Session { id: "a".into(), start: 700, ..Default::default() }], ..Default::default() };
        assert_eq!((first(&g, &d, Some(400)), first(&g, &d, None), first(&Game::default(), &d, None)), (Some(400), Some(700), None));
    }
}
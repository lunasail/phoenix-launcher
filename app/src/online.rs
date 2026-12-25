//! Public store facts from Steam: names, art, reviews, prices, news and requirements.
//! Only store numbers and game titles are ever sent.
use serde_json::{json, Value};
use shared::{Details, Info, News};
use std::time::Duration;

fn get(url: &str, q: &[(&str, &str)]) -> Result<Value, String> {
    let mut r = ureq::get(url);
    for (k, v) in q {
        r = r.query(*k, *v);
    }
    let mut a = r.config().timeout_global(Some(Duration::from_secs(20))).build().call().map_err(|e| e.to_string())?;
    a.body_mut().with_config().limit(20_000_000).read_json().map_err(|e| e.to_string())
}

/// The game's logo, nothing when the store has none.
pub fn logo(app: u32) -> Result<Option<Vec<u8>>, String> {
    picture(&format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{app}/logo.png"))
}
pub fn picture(url: &str) -> Result<Option<Vec<u8>>, String> {
    let r = ureq::get(url).config().timeout_global(Some(Duration::from_secs(15))).build().call();
    match r {
        Ok(mut a) => a.body_mut().with_config().limit(5_000_000).read_to_vec().map(Some).map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(403 | 404)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Steam's own tags, strongest first, turned into one branch of the tree.
fn branch(tags: &[u32]) -> &'static str {
    let clear = |t: &u32| {
        Some(match t {
            4231 | 29482 => "Action RPG",
            1716 | 3959 | 42804 | 1091588 | 32322 | 791774 => "Roguelike",
            122 | 4474 | 4434 | 10695 => "RPG",
            1663 | 1774 | 3814 | 353880 | 176981 => "Shooter",
            1625 | 5379 | 5395 | 3877 | 1628 => "Platformer",
            9 | 1676 | 1741 | 4364 | 1670 | 1645 | 1718 => "Strategy",
            1667 | 3978 | 1721 => "Horror",
            1662 | 1100689 => "Survival",
            599 | 12472 | 87918 | 10235 | 4328 | 255534 | 220585 => "Simulation",
            701 | 1254546 => "Sports",
            699 | 1100687 | 4102 => "Racing",
            1743 | 4736 | 6506 => "Fighting",
            _ => return None,
        })
    };
    // plenty of games have some fighting or driving in them, it only names the genre near the top
    let sure = |(i, t): (usize, &u32)| clear(t).filter(|g| i < 5 || !matches!(*g, "Sports" | "Racing" | "Fighting"));
    let wide = |t: &u32| {
        Some(match t {
            21 | 4106 | 3834 | 5900 | 3799 => "Adventure",
            19 | 4885 => "Action",
            597 | 1664 | 1752 | 615955 => "Casual",
            _ => return None,
        })
    };
    tags.iter().enumerate().find_map(sure).or_else(|| tags.iter().find_map(wide)).unwrap_or("Other")
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").trim().to_string()
}

/// Notes about a new version, told by the store's own mark or by the headline.
fn patch(x: &Value) -> bool {
    let t = s(&x["title"]).to_lowercase();
    let own = x["feedname"] == "steam_community_announcements";
    let marked = x["tags"].as_array().is_some_and(|a| a.iter().any(|t| t == "patchnotes"));
    own && (marked || ["patch", "hotfix", "update", "changelog", "release notes"].iter().any(|w| t.contains(w)))
}
fn news(x: &Value) -> News {
    News { title: s(&x["title"]), date: x["date"].as_i64().unwrap_or(0), feed: s(&x["feedlabel"]), url: s(&x["url"]).replace("http://", "https://"), patch: patch(x) }
}
/// What changed in a game lately, the newest first.
pub fn patches(id: u32) -> Result<Vec<News>, String> {
    let id = id.to_string();
    let ask = |k: &str, w: &str| -> Result<Vec<News>, String> {
        let v = get("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/", &[("appid", id.as_str()), ("count", "60"), ("maxlength", "1"), (k, w)])?;
        Ok(v["appnews"]["newsitems"].as_array().map(|a| a.iter().map(news).filter(|n| n.patch).take(20).collect()).unwrap_or_default())
    };
    // only the makers' own posts, or magazines push the patches out of the list
    let l = ask("feeds", "steam_community_announcements")?;
    if l.is_empty() { ask("tags", "patchnotes") } else { Ok(l) }
}
/// How many people play it right now.
pub fn players(id: u32) -> Option<u64> {
    get("https://api.steampowered.com/ISteamUserStats/GetNumberOfCurrentPlayers/v1/", &[("appid", &id.to_string())]).ok()?["response"]["player_count"].as_u64()
}
/// What the store's tags are called.
pub fn tag_names() -> Result<std::collections::HashMap<u32, String>, String> {
    let v = get("https://api.steampowered.com/IStoreService/GetTagList/v1/", &[("language", "english")])?;
    Ok(v["response"]["tags"].as_array().map(|a| a.iter().filter_map(|t| Some((t["tagid"].as_u64()? as u32, s(&t["name"])))).collect()).unwrap_or_default())
}
/// Two sentences from Wikipedia about a game that isn't on Steam. Nothing unless a page has exactly this name.
pub fn story(title: &str) -> Result<String, String> {
    let v = get("https://en.wikipedia.org/w/api.php", &[("action", "query"), ("format", "json"), ("generator", "search"), ("gsrsearch", &format!("{title} video game")), ("gsrlimit", "6"), ("prop", "extracts"), ("exintro", "1"), ("explaintext", "1"), ("exsentences", "2"), ("exlimit", "6")])?;
    Ok(tale(&v, title))
}
fn tale(v: &Value, title: &str) -> String {
    let want = plain(title);
    let mut l: Vec<&Value> = v["query"]["pages"].as_object().map(|p| p.values().collect()).unwrap_or_default();
    // "Prey (2017 video game)" is the game, "Prey" may be anything
    l.sort_by_key(|p| (!s(&p["title"]).contains("game)"), p["index"].as_i64().unwrap_or(99)));
    l.into_iter()
        .find(|p| { let t = s(&p["title"]); plain(t.split(" (").next().unwrap_or("")) == want && s(&p["extract"]).to_lowercase().contains("game") })
        .map(|p| s(&p["extract"]).split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ","))
        .unwrap_or_default()
}
/// The branch a description speaks of, for games without tags.
pub fn told_genre(t: &str) -> &'static str {
    let t = t.to_lowercase();
    [("battle arena", "Strategy"), ("role-playing action", "Action RPG"), ("action role-playing", "Action RPG"), ("shooter", "Shooter"), ("role-playing", "RPG"), ("roguelike", "Roguelike"), ("survival horror", "Horror"), ("horror", "Horror"), ("strategy", "Strategy"), ("platform game", "Platformer"), ("platformer", "Platformer"), ("fighting game", "Fighting"), ("racing", "Racing"), ("sports", "Sports"), ("simulation", "Simulation"), ("survival", "Survival"), ("action-adventure", "Adventure"), ("adventure", "Adventure"), ("puzzle", "Casual"), ("action", "Action")].into_iter().find(|x| t.contains(x.0)).map(|x| x.1).unwrap_or("Other")
}

fn info(v: &Value) -> Option<Info> {
    let id = v["appid"].as_u64()? as u32;
    let title = s(&v["name"]);
    if title.is_empty() {
        return None;
    }
    let tags: Vec<u32> = v["tagids"].as_array().map(|a| a.iter().filter_map(|t| t.as_u64()).map(|t| t as u32).collect()).unwrap_or_default();
    let art = |k: &str| {
        let f = s(&v["assets"][k]);
        if f.is_empty() {
            f
        } else {
            format!("https://shared.steamstatic.com/store_item_assets/{}", s(&v["assets"]["asset_url_format"]).replace("${FILENAME}", &f))
        }
    };
    let (b, r, p) = (&v["basic_info"], &v["reviews"]["summary_filtered"], &v["best_purchase_option"]);
    let (hero, header) = (art("library_hero"), art("header"));
    Some(Info {
        steam_id: id,
        title,
        kind: v["type"].as_i64().unwrap_or(0) as i32,
        desc: s(&b["short_description"]),
        dev: s(&b["developers"][0]["name"]),
        publ: s(&b["publishers"][0]["name"]),
        release: v["release"]["original_release_date"].as_i64().filter(|x| *x > 0).or(v["release"]["steam_release_date"].as_i64()).unwrap_or(0),
        genre: branch(&tags).into(),
        live: tags.iter().any(|t| [128, 1754, 1718, 176981].contains(t)),
        review_pct: r["percent_positive"].as_u64().unwrap_or(0) as u32,
        review_label: s(&r["review_score_label"]),
        reviews: r["review_count"].as_u64().unwrap_or(0),
        cover: art("library_capsule"),
        wide: { let w = art("library_hero_2x"); if w.is_empty() { hero.clone() } else { w } },
        hero: if header.is_empty() { hero } else { header },
        price: if v["is_free"].as_bool().unwrap_or(false) { "Free".into() } else { s(&p["formatted_final_price"]) },
        price_full: s(&p["formatted_original_price"]),
        off: p["discount_pct"].as_u64().unwrap_or(0) as u32,
        deck: v["platforms"]["steam_deck_compat_category"].as_u64().unwrap_or(0) as u32,
        tags,
        wiki: false,
    })
}

pub fn infos(ids: &[u32]) -> Result<Vec<Info>, String> {
    let q = json!({
        "ids": ids.iter().map(|i| json!({"appid": i})).collect::<Vec<_>>(),
        "context": {"language": "english", "country_code": "US"},
        "data_request": {"include_basic_info": true, "include_release": true, "include_reviews": true, "include_tag_count": 14, "include_assets": true, "include_platforms": true}
    });
    let v = get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1", &[("input_json", &q.to_string())])?;
    Ok(v["response"]["store_items"].as_array().map(|a| a.iter().filter_map(info).collect()).unwrap_or_default())
}

/// How many percent of all players have each achievement. Steam gives this to everyone, by store number only.
pub fn rarity(id: u32) -> Result<std::collections::HashMap<String, f32>, String> {
    let v = get("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/", &[("gameid", &id.to_string())])?;
    let pct = |p: &Value| p.as_f64().or_else(|| p.as_str()?.parse().ok()).unwrap_or(0.0) as f32;
    Ok(v["achievementpercentages"]["achievements"].as_array().map(|a| a.iter().map(|x| (s(&x["name"]), pct(&x["percent"]))).collect()).unwrap_or_default())
}
pub fn search(term: &str) -> Result<Vec<(u32, String)>, String> {
    let v = get("https://store.steampowered.com/api/storesearch/", &[("term", term), ("l", "english"), ("cc", "US")]).map_err(|_| "The Steam store didn't answer. Check your connection and try again.".to_string())?;
    Ok(v["items"].as_array().map(|a| a.iter().filter_map(|i| Some((i["id"].as_u64()? as u32, s(&i["name"])))).collect()).unwrap_or_default())
}

pub fn plain(t: &str) -> String {
    t.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// The store number of a game with exactly this name, 0 when there is none.
pub fn find_exact(title: &str) -> Result<u32, String> {
    let want = plain(title);
    Ok(search(title)?.into_iter().find(|x| plain(&x.1) == want).map(|x| x.0).unwrap_or(0))
}

fn untag(h: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in h.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&reg;", "®").replace("&trade;", "™").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Steam's requirement list as (label, value) pairs.
fn needs(html: &str) -> Vec<(String, String)> {
    let h = html.replace("<br>", "<li>");
    h.split("<li>")
        .filter_map(|l| {
            let t = untag(l);
            let (k, v) = t.split_once(':')?;
            let (k, v) = (k.trim().trim_end_matches('*').trim(), v.trim());
            (!v.is_empty() && k.len() < 24).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

pub fn details(id: u32) -> Details {
    let n = id.to_string();
    let (d, news) = std::thread::scope(|t| {
        let a = t.spawn(|| get("https://store.steampowered.com/api/appdetails", &[("appids", &n), ("l", "english"), ("cc", "US")]));
        let b = t.spawn(|| get("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/", &[("appid", &n), ("count", "8"), ("maxlength", "1")]));
        (a.join().ok().and_then(Result::ok), b.join().ok().and_then(Result::ok).unwrap_or_default())
    });
    let Some(d) = d.map(|d| d[&n]["data"].clone()).filter(|d| d.is_object()) else { return Details::default() };
    let names = |k: &str| d[k].as_array().map(|a| a.iter().map(|g| s(&g["description"])).collect()).unwrap_or_default();
    Details {
        shots: d["screenshots"].as_array().map(|a| a.iter().take(8).map(|x| s(&x["path_thumbnail"])).collect()).unwrap_or_default(),
        metacritic: d["metacritic"]["score"].as_u64().unwrap_or(0) as u32,
        min: needs(d["pc_requirements"]["minimum"].as_str().unwrap_or("")),
        rec: needs(d["pc_requirements"]["recommended"].as_str().unwrap_or("")),
        genres: names("genres"),
        features: {
            let mut seen = std::collections::HashSet::new();
            names("categories").into_iter().filter(|n: &String| seen.insert(n.clone())).collect()
        },
        news: news["appnews"]["newsitems"].as_array().map(|a| a.iter().map(self::news).collect()).unwrap_or_default(),
        achievements: d["achievements"]["total"].as_u64().unwrap_or(0) as u32,
        found: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_requirements() {
        let r = needs("<strong>Recommended:</strong><br><ul class=\"bb_ul\"><li>Requires a 64-bit processor<br></li><li><strong>OS:</strong> Windows 10<br></li><li><strong>Memory:</strong> 16 GB RAM<br></li></ul>");
        assert_eq!(r, vec![("OS".to_string(), "Windows 10".to_string()), ("Memory".into(), "16 GB RAM".into())]);
    }

    #[test]
    fn wikipedia_only_counts_for_the_same_name() {
        let v = json!({"query": {"pages": {"1": {"title": "Fortnite", "index": 1, "extract": "Fortnite is a 2017 online  video game."}, "2": {"title": "Fortnite Battle Royale", "index": 2, "extract": "A game."}, "3": {"title": "Prey", "index": 1, "extract": "Prey is hunted. Not a game."}, "4": {"title": "Prey (2017 video game)", "index": 3, "extract": "Prey is a 2017 first-person shooter game."}}}});
        assert_eq!((tale(&v, "FORTNITE®").as_str(), tale(&v, "Prey").as_str(), tale(&v, "Fort").as_str()), ("Fortnite is a 2017 online video game.", "Prey is a 2017 first-person shooter game.", ""));
        assert_eq!((told_genre("a multiplayer online battle arena video game"), told_genre("a tactical first-person hero shooter"), told_genre("text")), ("Strategy", "Shooter", "Other"));
    }

    #[test]
    fn notes_about_versions_are_told_apart() {
        let n = |t: &str, feed: &str, tags: Value| news(&json!({"title": t, "feedname": feed, "tags": tags, "url": "http://a.b/c"}));
        assert!(n("0.5.4b", "steam_community_announcements", json!(["patchnotes"])).patch && n("Hotfix 3", "steam_community_announcements", json!(null)).patch);
        assert!(!n("Big update reviewed", "PC Gamer", json!(null)).patch && !n("Winter sale", "steam_community_announcements", json!(null)).patch);
        assert_eq!(n("a", "b", json!(null)).url, "https://a.b/c");
    }

    #[test]
    fn clear_genres_win_over_wide_ones() {
        assert_eq!(branch(&[21, 19, 122]), "RPG");
        assert_eq!(branch(&[1695, 21]), "Adventure");
        // NARUTO STORM 3, GRID 2, and Arkham Knight, where fighting comes far down the list
        assert_eq!((branch(&[4085, 1743, 19, 21]), branch(&[699, 1644, 701]), branch(&[19, 1695, 1671, 1687, 4182, 1697, 21, 1743])), ("Fighting", "Racing", "Action"));
        assert_eq!(branch(&[]), "Other");
    }
}

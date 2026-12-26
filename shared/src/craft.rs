//! Minecraft packs and mods, as both sides see them.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub dir: String,
    /// Such as 1.21.1
    pub mc: String,
    /// "NeoForge", "Forge", "Fabric", "Quilt", or empty for the plain game
    pub loader: String,
    /// The loader's own version
    pub build: String,
    /// Seconds that Prism counted before the pack was copied
    pub base: u64,
    /// Seconds Phoenix counted
    pub own: u64,
    pub last: i64,
    pub made: i64,
    /// Memory in GB
    pub mem: u32,
    /// Its own Java and Java options, empty for the ones in Settings
    pub java: String,
    pub args: String,
    /// Somebody else put this one together, so single mods are best left alone
    pub ready: bool,
    /// The Prism folder it was copied from
    pub from: String,
    pub pic: bool,
    pub mods: usize,
}
/// Java options as single words. Quotes keep spaces together.
pub fn split_args(t: &str) -> Vec<String> {
    let (mut out, mut now, mut open, mut any) = (vec![], String::new(), false, false);
    for c in t.chars() {
        match c {
            '"' => { open = !open; any = true }
            c if c.is_whitespace() && !open => if any { out.push(std::mem::take(&mut now)); any = false },
            c => { now.push(c); any = true }
        }
    }
    if any {
        out.push(now)
    }
    out
}
/// Why these Java options can't be used, if they can't.
pub fn bad_args(t: &str) -> Option<String> {
    if t.matches('"').count() % 2 == 1 {
        return Some("A quote in the Java options isn't closed.".into());
    }
    let mut takes = false;
    for a in split_args(t) {
        if ["-cp", "-classpath", "--class-path", "-jar", "-version", "--version", "-m", "--module"].contains(&a.split('=').next().unwrap_or("")) {
            return Some(format!("{a} can't be used here, because Phoenix sets what Java starts."));
        }
        // --add-opens and the like may have their value as the next word
        if !a.starts_with('-') && !takes {
            return Some(format!("Java options begin with a dash, and {a} doesn't."));
        }
        takes = a.starts_with("--") && !a.contains('=');
    }
    None
}
/// The mod that lets a pack use shaders, one that is on before one that is off.
pub fn shader_mod(l: &[Mod]) -> Option<&Mod> {
    let does = |m: &&Mod| {
        let f = m.file.to_lowercase();
        m.at == "mods" && (["iris", "oculus", "optifine", "angelica"].contains(&m.mid.as_str()) || ["YL57xq9U", "GchcoXML"].contains(&m.pid.as_str()) || f.starts_with("optifine"))
    };
    l.iter().filter(does).max_by_key(|m| m.on)
}
impl Pack {
    pub fn secs(&self) -> u64 {
        self.base + self.own
    }
    pub fn kind(&self) -> String {
        if self.loader.is_empty() { format!("Minecraft {}", self.mc) } else { format!("Minecraft {}, {}", self.mc, self.loader) }
    }
}
/// A pack in Prism that isn't copied yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub pack: Pack,
    pub size: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub pack: String,
    pub what: String,
    pub step: String,
    /// 0 to 1
    pub part: f32,
    /// How much there is, and what is left for the player
    pub note: String,
}
/// One mod, texture pack or shader of a finished pack.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Held {
    /// Without a number when neither site knows it
    pub hit: Hit,
    /// "mods", "resourcepacks" or "shaderpacks"
    pub at: String,
    /// It's there, but switched off
    pub off: bool,
    /// The player has to download it on CurseForge
    pub hand: bool,
}
/// What is in a finished pack, seen before it's downloaded.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Within {
    pub list: Vec<Held>,
    /// What there is to download, without what is done by hand
    pub size: u64,
    /// How many files CurseForge doesn't have any more
    pub gone: usize,
}
impl Within {
    pub fn count(&self, at: &str) -> usize {
        self.list.iter().filter(|h| h.at == at).count()
    }
    pub fn hand(&self) -> usize {
        self.list.iter().filter(|h| h.hand).count()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Craft {
    pub home: String,
    pub packs: Vec<Pack>,
    pub prism: Vec<Found>,
    /// "ok", "new" when it was never opened, or "none"
    pub launcher: String,
    pub job: Option<Job>,
    /// The pack that waits for a file in Downloads
    pub watch: String,
    /// What still has to be downloaded by hand: names and pages
    pub hand: Vec<(String, String)>,
    /// CurseForge can be asked
    pub curse: bool,
    /// Starting without the Minecraft Launcher: "off" until Mojang allows it, "out", "in"
    pub direct: String,
    /// The player's name in the game
    pub me: String,
    /// The player prefers the Minecraft Launcher anyway
    pub by_launcher: bool,
    /// What to type on Microsoft's page, and the page
    pub code: Option<(String, String)>,
    pub downloads: String,
    pub free: u64,
    pub ram: u32,
}
/// How a job went.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Done {
    pub ok: bool,
    pub say: String,
    pub pack: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mod {
    /// Its file, without the ending that switches it off
    pub file: String,
    /// "mods", "resourcepacks" or "shaderpacks"
    pub at: String,
    pub title: String,
    pub desc: String,
    pub icon: String,
    pub on: bool,
    pub size: u64,
    /// Its number on Modrinth, or on CurseForge with "cf:" in front when only that has this file
    pub pid: String,
    pub vid: String,
    pub ver: String,
    /// The mods it can't do without, by the same numbers
    pub needs: Vec<String>,
    /// The same by the names mods have among themselves, read from the file
    pub wants: Vec<String>,
    /// The player asked for it, it didn't just come along
    pub picked: bool,
    pub beta: bool,
    /// Modrinth and CurseForge were asked about it
    pub seen: bool,
    /// A newer one: its number and its name
    pub new: Option<(String, String)>,
    /// Its number on CurseForge
    pub cf: u32,
    /// How CurseForge recognises the file
    pub print: u32,
    pub sha: String,
    /// The name it has inside the game
    pub mid: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub pid: String,
    pub title: String,
    pub desc: String,
    pub icon: String,
    pub downloads: u64,
    pub by: String,
    /// Its number on the other site, when both have it
    pub also: String,
    /// When it came out or was last updated, whichever the list goes by
    pub at: i64,
    /// What a finished pack runs on, such as "Minecraft 1.21.1, NeoForge"
    pub on: String,
}
impl Hit {
    pub fn curse(&self) -> bool {
        self.pid.starts_with("cf:")
    }
}
/// A new pack, and what the player still should know about it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Got {
    pub pack: Pack,
    pub note: String,
}
/// How many mods each site has for a loader. None when it wasn't asked or didn't answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Count {
    pub loader: String,
    pub mr: Option<u64>,
    pub cf: Option<u64>,
    /// CurseForge's number is worked out, or only the most it shows
    pub rough: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hits {
    /// How many Modrinth has
    pub total: u64,
    /// How many CurseForge has
    pub cf: u64,
    pub list: Vec<Hit>,
    /// Where to go on at each site, nothing at the end
    pub next: Option<(usize, usize)>,
    /// Why one of the two sites is missing
    pub note: String,
}
/// Both sites often have the same mod under nearly the same name.
pub fn same_name(a: &str, b: &str) -> bool {
    let f = |t: &str| {
        let mut t = t.to_lowercase();
        // "Sodium (Fabric/NeoForge)" is Sodium
        for (a, b) in [('(', ')'), ('[', ']')] {
            while let Some((i, j)) = t.find(a).and_then(|i| Some((i, i + t[i..].find(b)?))) {
                t.replace_range(i..=j, "");
            }
        }
        t.chars().filter(|c| c.is_alphanumeric()).collect::<String>()
    };
    let (a, b) = (f(a), f(b));
    !a.is_empty() && a == b
}
/// Puts one more into the list. What both sites have shows up once, with both numbers.
/// Finished packs often share a name without being the same, so there the maker counts too.
pub fn fold(out: &mut Vec<Hit>, h: Hit, packs: bool) {
    if out.iter().any(|o| o.pid == h.pid || o.also == h.pid) {
        return;
    }
    let twin = |o: &&mut Hit| o.also.is_empty() && o.curse() != h.curse() && same_name(&o.title, &h.title) && (!packs || (!h.by.is_empty() && o.by.eq_ignore_ascii_case(&h.by)));
    match out.iter_mut().find(twin) {
        Some(o) => {
            let most = o.downloads.max(h.downloads);
            // Modrinth's stays, because its files come straight from there
            if o.curse() { *o = Hit { also: std::mem::take(&mut o.pid), ..h } } else { o.also = h.pid }
            o.downloads = most;
        }
        None => out.push(h),
    }
}
/// Puts a page of each site together, in the order that was asked for, and says how many of each were used.
/// What could still come after something on the next page waits for that page. `more` says which site has one.
pub fn blend(a: Vec<Hit>, b: Vec<Hit>, more: (bool, bool), sort: &str, packs: bool) -> (Vec<Hit>, usize, usize) {
    let mut out = vec![];
    if !matches!(sort, "downloads" | "updated" | "newest") {
        // each site has its own idea of the best match, so they take turns
        let n = (a.len(), b.len());
        let (mut a, mut b) = (a.into_iter(), b.into_iter());
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                return (out, n.0, n.1);
            }
            x.into_iter().chain(y).for_each(|h| fold(&mut out, h, packs));
        }
    }
    let val = |h: &Hit| if sort == "downloads" { h.downloads as i64 } else { h.at };
    let end = |l: &[Hit], more: bool| if more { l.last().map(val) } else { None };
    let cut = end(&a, more.0).max(end(&b, more.1)).unwrap_or(i64::MIN);
    let used = |l: &[Hit]| l.iter().rposition(|h| val(h) >= cut).map(|i| i + 1).unwrap_or(0);
    let (na, nb) = (used(&a), used(&b));
    let mut l: Vec<Hit> = a.into_iter().take(na).chain(b.into_iter().take(nb)).collect();
    l.sort_by_key(|h| std::cmp::Reverse(val(h)));
    l.into_iter().for_each(|h| fold(&mut out, h, packs));
    (out, na, nb)
}
/// The kinds of mods to look for: Modrinth's word, what the button says, and whether only CurseForge has it.
pub const CATS: [(&str, &str, bool); 19] = [("optimization", "Speed", false), ("technology", "Tech", false), ("magic", "Magic", false), ("adventure", "Adventure", false), ("worldgen", "Worlds", false), ("food", "Food", false), ("mobs", "Mobs", false), ("equipment", "Gear", false), ("storage", "Storage", false), ("transportation", "Travel", false), ("decoration", "Looks", false), ("utility", "Handy", false), ("structures", "Structures", true), ("dimensions", "Dimensions", true), ("farming", "Farming", true), ("redstone", "Redstone", true), ("create", "For Create", true), ("maps", "Maps", true), ("horror", "Horror", true)];
/// The same for finished packs.
pub const FEELS: [(&str, &str, bool); 19] = [("adventure", "Adventure", false), ("technology", "Tech", false), ("magic", "Magic", false), ("quests", "Quests", false), ("combat", "Fights", false), ("challenging", "Hard", false), ("lightweight", "Light", false), ("kitchen-sink", "Huge", false), ("multiplayer", "With friends", false), ("expert", "Expert", true), ("skyblock", "Skyblock", true), ("horror", "Horror", true), ("vanilla", "Vanilla+", true), ("sci-fi", "Sci-fi", true), ("exploration", "Exploring", true), ("mini-game", "Mini games", true), ("map-based", "Map based", true), ("ftb", "By FTB", true), ("rlcraft", "RLCraft", true)];
/// The chosen kinds Modrinth doesn't have, as the buttons say them.
pub fn only_curse(packs: bool, cats: &[String]) -> Vec<&'static str> {
    if packs { FEELS } else { CATS }.into_iter().filter(|k| k.2 && cats.iter().any(|c| c == k.0)).map(|k| k.1).collect()
}
/// A piece of the author's text.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub link: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// "h", "p", "li", "code" or "img"
    pub kind: String,
    pub runs: Vec<Run>,
}
/// Everything on a mod's page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct About {
    pub hit: Hit,
    pub body: Vec<Block>,
    /// Each small and large
    pub pics: Vec<(String, String)>,
    pub needs: Vec<Hit>,
    /// Name, when, and "release", "beta" or "alpha"
    pub versions: Vec<(String, i64, String)>,
    pub facts: Vec<(String, String)>,
    pub links: Vec<(String, String)>,
    /// There is a version for this pack
    pub fits: bool,
}
/// What an install would bring.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub picked: Vec<Hit>,
    /// What comes along, and the mod that needs it
    pub along: Vec<(Hit, String)>,
    pub size: u64,
    pub warn: Vec<String>,
    /// The ones whose authors only allow downloads by hand
    pub hand: Vec<String>,
}
/// A moment a pack can go back to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub at: i64,
    pub why: String,
    pub mods: usize,
}
impl Mod {
    /// Has this number, on either site.
    pub fn is(&self, id: &str) -> bool {
        !id.is_empty() && (self.pid == id || (self.cf > 0 && id.strip_prefix("cf:").is_some_and(|n| n.parse() == Ok(self.cf))))
    }
    /// Can't run without the other one.
    pub fn uses(&self, o: &Mod) -> bool {
        self.needs.iter().any(|n| o.is(n)) || (!o.mid.is_empty() && self.wants.contains(&o.mid))
    }
}
/// What has to be switched together with one mod: off takes everything that needs it, on brings everything it needs.
pub fn chain(l: &[Mod], i: usize, on: bool) -> Vec<usize> {
    let mut out = vec![i];
    let mut k = 0;
    while k < out.len() {
        let m = &l[out[k]];
        for (j, o) in l.iter().enumerate() {
            let tied = if on { m.uses(o) } else { o.uses(m) };
            if tied && o.on != on && !out.contains(&j) {
                out.push(j);
            }
        }
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sites_show_a_mod_once() {
        let h = |p: &str, t: &str| Hit { pid: p.into(), title: t.into(), ..Default::default() };
        let (l, ..) = blend(vec![h("a", "Sodium"), h("b", "Iris Shaders"), h("c", "JEI")], vec![h("cf:1", "JEI"), h("cf:2", "Sodium (Fabric/NeoForge)"), h("cf:3", "Botania")], (false, false), "relevance", false);
        assert_eq!(l.iter().map(|h| (h.pid.as_str(), h.also.as_str())).collect::<Vec<_>>(), [("a", "cf:2"), ("c", "cf:1"), ("b", ""), ("cf:3", "")]);
        // two packs with one name are two packs, unless the same people made them
        let by = |p: &str, t: &str, b: &str| Hit { by: b.into(), ..h(p, t) };
        let (l, ..) = blend(vec![by("a", "Vanilla+", "Ann"), by("b", "Create+", "Bo")], vec![by("cf:1", "Vanilla+", "Cy"), by("cf:2", "Create+", "bo")], (false, false), "relevance", true);
        assert_eq!(l.iter().map(|h| h.pid.as_str()).collect::<Vec<_>>(), ["a", "cf:1", "b"]);
        assert!(!same_name("(x)", "[y]"));
    }
    #[test]
    fn two_sites_stay_in_order_over_pages() {
        let l = |cf: &str, n: &[u64]| n.iter().map(|d| Hit { pid: format!("{cf}{d}"), title: format!("{cf}{d}"), downloads: *d, ..Default::default() }).collect::<Vec<_>>();
        let (a, b) = (l("m", &[90, 50, 40, 9, 8, 7]), l("cf:", &[900, 800, 700, 60, 45, 1]));
        let (mut at, mut seen) = ((0, 0), vec![]);
        while at != (6, 6) {
            let page = |l: &[Hit], n: usize| l.iter().skip(n).take(2).cloned().collect::<Vec<_>>();
            let (p, x, y) = blend(page(&a, at.0), page(&b, at.1), (at.0 + 2 < 6, at.1 + 2 < 6), "downloads", false);
            assert!(x + y > 0);
            at = (at.0 + x, at.1 + y);
            seen.extend(p.into_iter().map(|h| h.downloads));
        }
        assert_eq!(seen, [900, 800, 700, 90, 60, 50, 45, 40, 9, 8, 7, 1]);
    }
    #[test]
    fn mods_switch_together() {
        let m = |p: &str, needs: &[&str], on| Mod { pid: p.into(), needs: needs.iter().map(|s| s.to_string()).collect(), on, ..Default::default() };
        let mut l = [m("lib", &[], true), m("a", &["lib"], true), m("b", &["a"], true), m("c", &[], true), m("", &["lib"], true)];
        assert_eq!(chain(&l, 0, false), [0, 1, 4, 2]);
        l.iter_mut().for_each(|m| m.on = false);
        assert_eq!(chain(&l, 2, true), [2, 1, 0]);
        assert_eq!(chain(&l, 3, true), [3]);
        // a mod from CurseForge finds what it needs under its other number too
        let l = [Mod { cf: 7, ..m("lib", &[], true) }, m("cf:3", &["cf:7"], true)];
        assert_eq!(chain(&l, 0, false), [0, 1]);
        // files Modrinth doesn't know are tied by what they say themselves
        let l = [Mod { mid: "core".into(), on: true, ..Default::default() }, Mod { mid: "x".into(), wants: vec!["core".into()], on: true, ..Default::default() }, m("", &[], true)];
        assert_eq!(chain(&l, 0, false), [0, 1]);
    }
}

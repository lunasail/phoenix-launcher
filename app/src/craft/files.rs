//! Files of packs: safe names, copies, checksums, and what a mod says about itself.
use sha2::{Digest, Sha512};
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
/// Its SHA-512, and what CurseForge calls its fingerprint.
pub fn prints(p: &Path) -> Option<(String, u32)> {
    let b = fs::read(p).ok()?;
    Some((hex(&Sha512::digest(&b)), super::curse::print(&b)))
}
pub fn sha512(p: &Path) -> Option<String> {
    let (mut f, mut h, mut b) = (fs::File::open(p).ok()?, Sha512::new(), vec![0; 1 << 17]);
    loop {
        match f.read(&mut b).ok()? {
            0 => return Some(hex(&h.finalize())),
            n => h.update(&b[..n]),
        }
    }
}
/// A single file name, nothing that leads somewhere else.
pub fn plain(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    !n.is_empty() && n.len() < 200 && !device && !n.starts_with(' ') && !n.ends_with(['.', ' ']) && !n.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}
/// A path from a downloaded pack, only when it stays inside the pack.
pub fn inside(rel: &str) -> Option<PathBuf> {
    let p = PathBuf::from(rel.replace('\\', "/"));
    (p.components().count() > 0 && p.components().all(|c| matches!(c, Component::Normal(n) if plain(&n.to_string_lossy())))).then_some(p)
}
/// Turns what the player typed into a folder name.
pub fn folder_name(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.chars().take(60).collect();
    let s = s.trim_matches([' ', '.']).to_string();
    if plain(&s) { s } else { "Pack".into() }
}
/// Copies a folder. Links to other places aren't followed. `each` hears about every file and says whether to go on.
pub fn copy(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool, each: &mut dyn FnMut(u64) -> bool) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("Phoenix couldn't make {}: {e}", to.display()))?;
    for f in fs::read_dir(from).map_err(|e| format!("Phoenix couldn't read {}: {e}", from.display()))? {
        let f = f.map_err(|e| e.to_string())?;
        let (p, t) = (f.path(), f.file_type().map_err(|e| e.to_string())?);
        if skip(&p) {
            continue;
        }
        if t.is_dir() {
            copy(&p, &to.join(f.file_name()), skip, each)?;
        } else if t.is_file() {
            let n = fs::copy(&p, to.join(f.file_name())).map_err(|e| format!("Phoenix couldn't copy {}: {e}", p.display()))?;
            if !each(n) {
                return Err("Stopped.".into());
            }
        }
    }
    Ok(())
}
pub fn write(p: &Path, b: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        let _ = fs::create_dir_all(d);
    }
    let tmp = p.with_extension("phoenix-tmp");
    fs::File::create(&tmp).and_then(|mut f| f.write_all(b).and_then(|_| f.sync_all())).and_then(|_| fs::rename(&tmp, p)).map_err(|e| format!("Phoenix couldn't save {}: {e}", p.display()))
}
pub fn text(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default()
}
/// Free bytes on the drive of a folder, which doesn't have to exist yet.
pub fn free(p: &Path) -> u64 {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let Some(root) = p.ancestors().find(|a| a.is_dir()) else { return 0 };
    let w: Vec<u16> = root.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut n = 0;
    unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) };
    n
}

/// Numbers of a version, for comparing.
pub fn nums(v: &str) -> Vec<u32> {
    v.split(['.', '-', '+']).map_while(|x| x.parse().ok()).collect()
}
fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (nums(a), nums(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a.cmp(&b)
}
/// Whether a version is in a range such as "[1.21,1.22)" or ">=1.21". What can't be read counts as a yes.
pub fn in_range(v: &str, range: &str) -> bool {
    use std::cmp::Ordering::*;
    let r = range.trim();
    if r.is_empty() || r == "*" || r.contains('$') {
        return true;
    }
    if r.starts_with(['[', '(']) {
        // several ranges in a row mean any of them
        let mut any = false;
        for part in r.split_inclusive([']', ')']) {
            let part = part.trim_start_matches([',', ' ']);
            let (Some(o), Some(c)) = (part.chars().next(), part.chars().last()) else { continue };
            if !"[(".contains(o) || !"])".contains(c) || part.len() < 2 {
                return true;
            }
            let body = &part[1..part.len() - 1];
            let (lo, hi) = body.split_once(',').unwrap_or((body, body));
            let (lo, hi) = (lo.trim(), hi.trim());
            let up = lo.is_empty() || match cmp(v, lo) { Greater => true, Equal => o == '[', Less => false };
            let down = hi.is_empty() || match cmp(v, hi) { Less => true, Equal => c == ']', Greater => false };
            any |= up && down;
        }
        return any;
    }
    r.split("||").any(|alt| {
        alt.split_whitespace().all(|x| {
            let at = x.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
            let (op, n) = x.split_at(at);
            let n = n.trim_end_matches('-');
            if nums(n).is_empty() {
                return true;
            }
            match op {
                ">=" => cmp(v, n) != Less,
                ">" => cmp(v, n) == Greater,
                "<=" => cmp(v, n) != Greater,
                "<" => cmp(v, n) == Less,
                "~" => cmp(v, n) != Less && nums(v).iter().zip(nums(n)).take(2).all(|(a, b)| *a == b),
                "^" => cmp(v, n) != Less && nums(v).first() == nums(n).first(),
                "" | "=" if n.ends_with(".x") => nums(v).starts_with(&nums(n)),
                "" | "=" => cmp(v, n) == Equal,
                _ => true,
            }
        })
    })
}

/// What a mod file tells about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// "neoforge", "forge", "fabric", "quilt", "resourcepack" or "shader"
    pub kinds: Vec<&'static str>,
    pub id: String,
    pub title: String,
    pub desc: String,
    pub by: String,
    pub ver: String,
    pub url: String,
    /// The Minecraft versions it wants
    pub mc: String,
    /// Other mods it can't do without
    pub wants: Vec<String>,
}
/// Reads one value of a TOML file, plain or over several lines.
fn value(t: &str, key: &str) -> String {
    let mut from = 0;
    while let Some(i) = t[from..].find(key).map(|i| i + from) {
        from = i + key.len();
        let start = t[..i].rfind('\n').map(|n| n + 1).unwrap_or(0);
        if !t[start..i].trim().is_empty() {
            continue;
        }
        let Some(r) = t[from..].trim_start_matches([' ', '\t']).strip_prefix('=') else { continue };
        let r = r.trim_start();
        for q in ["'''", "\"\"\""] {
            if let Some(b) = r.strip_prefix(q) {
                return b.split(q).next().unwrap_or("").trim().replace("\r\n", "\n");
            }
        }
        if let Some(b) = r.strip_prefix('\'') {
            return b.split('\'').next().unwrap_or("").into();
        }
        if let Some(b) = r.strip_prefix('"') {
            let (mut out, mut esc) = (String::new(), false);
            for c in b.chars() {
                match (esc, c) {
                    (true, 'n') => out.push('\n'),
                    (true, c) => out.push(c),
                    (_, '\\') => {
                        esc = true;
                        continue;
                    }
                    (_, '"') => break,
                    (_, c) => out.push(c),
                }
                esc = false;
            }
            return out;
        }
        return r.lines().next().unwrap_or("").split('#').next().unwrap_or("").trim().into();
    }
    String::new()
}
/// Values of the small files Prism keeps for each mod.
pub fn toml(t: &str, section: &str, key: &str) -> String {
    let body = if section.is_empty() {
        t.split("\n[").next().unwrap_or("")
    } else {
        match t.split_once(&format!("[{section}]")) {
            Some((_, b)) => b.split("\n[").next().unwrap_or(""),
            None => return String::new(),
        }
    };
    value(body, key)
}
fn mods_toml(t: &str, f: &mut Facts) {
    let one = t.split_once("[[mods]]").map(|x| x.1).unwrap_or("").split("\n[").next().unwrap_or("");
    f.id = value(one, "modId");
    f.title = value(one, "displayName");
    f.desc = value(one, "description");
    f.ver = value(one, "version");
    f.by = value(one, "authors");
    f.url = value(one, "displayURL");
    if f.by.is_empty() {
        f.by = value(t, "authors");
    }
    f.mc = t.split("[[").filter(|b| b.starts_with("dependencies")).find(|b| value(b, "modId") == "minecraft").map(|b| value(b, "versionRange")).unwrap_or_default();
    let must = |b: &&str| matches!(value(b, "type").as_str(), "" | "required") && value(b, "mandatory") != "false";
    f.wants.extend(t.split("[[").filter(|b| b.starts_with("dependencies")).filter(must).map(|b| value(b, "modId")));
    // without brackets it only names the lowest one
    if f.mc.starts_with(|c: char| c.is_ascii_digit()) {
        f.mc.insert_str(0, ">=");
    }
}
fn fabric(t: &str, f: &mut Facts) {
    // some authors break lines inside their text, which JSON doesn't allow
    let t: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    (f.id, f.title, f.desc, f.ver) = (s("id"), s("name"), s("description"), s("version"));
    f.url = v["contact"]["homepage"].as_str().unwrap_or("").into();
    f.by = v["authors"].as_array().map(|l| l.iter().filter_map(|a| a.as_str().or(a["name"].as_str())).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    f.wants.extend(v["depends"].as_object().into_iter().flatten().map(|x| x.0.clone()));
    f.mc = match &v["depends"]["minecraft"] {
        serde_json::Value::Array(l) => l.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" || "),
        x => x.as_str().unwrap_or("").into(),
    };
}
/// None when it isn't a whole zip file.
pub fn facts(p: &Path) -> Option<Facts> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(p).ok()?)).ok()?;
    let mut read = |n: &str| {
        let mut s = vec![];
        z.by_name(n).ok()?.take(400_000).read_to_end(&mut s).ok()?;
        Some(String::from_utf8_lossy(&s).into_owned())
    };
    let mut f = Facts::default();
    let old = read("mcmod.info");
    if let Some(t) = read("quilt.mod.json") {
        f.kinds.push("quilt");
        let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
        let q = &v["quilt_loader"];
        let s = |x: &serde_json::Value| x.as_str().unwrap_or("").to_string();
        (f.id, f.ver, f.title, f.desc) = (s(&q["id"]), s(&q["version"]), s(&q["metadata"]["name"]), s(&q["metadata"]["description"]));
    }
    if let Some(t) = read("fabric.mod.json") {
        f.kinds.push("fabric");
        fabric(&t, &mut f);
    }
    if let Some(t) = read("META-INF/mods.toml") {
        f.kinds.push("forge");
        mods_toml(&t, &mut f);
    }
    if let Some(t) = read("META-INF/neoforge.mods.toml") {
        f.kinds.push("neoforge");
        mods_toml(&t, &mut f);
    }
    if f.kinds.is_empty() {
        if let Some(t) = old {
            f.kinds.push("forge");
            let v: serde_json::Value = serde_json::from_str(&t).unwrap_or_default();
            let m = if v.is_array() { &v[0] } else { &v["modList"][0] };
            let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
            (f.id, f.title, f.desc, f.ver, f.url, f.mc) = (s("modid"), s("name"), s("description"), s("version"), s("url"), s("mcversion"));
        }
    }
    if f.kinds.is_empty() {
        if read("pack.mcmeta").is_some() {
            f.kinds.push("resourcepack");
        } else if z.file_names().any(|n| n.starts_with("shaders/") || n.contains("/shaders/")) {
            f.kinds.push("shader");
        }
    }
    f.wants.sort();
    f.wants.dedup();
    f.wants.retain(|w| !matches!(w.as_str(), "" | "minecraft" | "java" | "forge" | "neoforge" | "fabricloader" | "quilt_loader") && *w != f.id);
    for x in [&mut f.title, &mut f.desc, &mut f.ver, &mut f.by, &mut f.url, &mut f.mc] {
        if x.contains("${") {
            x.clear()
        }
    }
    Some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_leaves_the_pack() {
        for bad in ["../x.jar", "mods/../../x", "C:/x", "/x", "mods/a:b", "mods\\..\\..\\x", "", "mods/NUL", "nul.jar", "a/con.txt"] {
            assert!(inside(bad).is_none(), "{bad}");
        }
        assert_eq!(inside("mods/a b.jar"), Some(PathBuf::from("mods/a b.jar")));
        assert!(plain("jei-1.21.1.jar") && !plain("..") && !plain("a/b") && !plain("x."));
        assert_eq!(folder_name("Otherworld [D&D]: \"new\" ..."), "Otherworld [D&D] new");
        assert_eq!(folder_name("///"), "Pack");
    }

    #[test]
    fn ranges_are_understood() {
        assert!(in_range("1.21.1", "[1.21,1.22)") && in_range("1.21.1", "[1.21.1]") && in_range("1.21.1", "[1.20,)") && !in_range("1.21.1", "[1.20.1,1.21)") && !in_range("1.20.1", "[1.21.1,)"));
        assert!(in_range("1.21.1", "~1.21") && in_range("1.21.1", ">=1.21 <1.21.2") && !in_range("1.21.4", ">=1.21 <1.21.2") && in_range("1.20.1", "1.19 || 1.20.1") && !in_range("26.1", "1.21.x"));
        assert!(in_range("1.21.1", "[1.20.1],[1.21.1]") && in_range("1.21.1", "whatever") && in_range("1.21.1", ""));
    }

    #[test]
    fn reads_what_mods_say() {
        let mut f = Facts::default();
        mods_toml("modLoader=\"javafml\"\nauthors=\"Me\"\n[[mods]]\n  modId=\"jade\" # x\n  displayName = 'Jade'\n  description='''\nTwo\nlines'''\n[[dependencies.jade]]\n modId=\"neoforge\"\n versionRange=\"[1,)\"\n[[dependencies.jade]]\n modId=\"minecraft\"\n versionRange=\"[1.21,1.22)\"\n[[dependencies.jade]]\n modId=\"core\"\n type=\"required\"\n[[dependencies.jade]]\n modId=\"extra\"\n type=\"optional\"\n[[dependencies.jade]]\n modId=\"old\"\n mandatory=false\n", &mut f);
        assert_eq!(f.wants, ["neoforge", "minecraft", "core"]);
        assert_eq!((f.id.as_str(), f.title.as_str(), f.desc.as_str(), f.by.as_str(), f.mc.as_str()), ("jade", "Jade", "Two\nlines", "Me", "[1.21,1.22)"));
        let t = "filename = 'a.jar'\nname = 'A'\n\n[download]\nhash = 'ff'\n\n[update.curseforge]\nfile-id = 5\nproject-id = 238222\n";
        assert_eq!((toml(t, "", "name"), toml(t, "update.curseforge", "project-id"), toml(t, "update.modrinth", "mod-id"), toml(t, "", "hash")), ("A".into(), "238222".into(), String::new(), String::new()));
    }
}

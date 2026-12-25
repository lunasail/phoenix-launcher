//! Packs that Prism Launcher made. They are read and copied, never changed.
use super::files::{text, toml};
use shared::craft::{Found, Mod, Pack};
use std::fs;
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    std::env::var_os("PHOENIX_PRISM").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("PrismLauncher"))
}
fn ini(t: &str, key: &str) -> String {
    t.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).unwrap_or("").trim().trim_matches('"').to_string()
}
/// The folder the game runs in.
pub fn game(dir: &Path) -> Option<PathBuf> {
    ["minecraft", ".minecraft"].iter().map(|n| dir.join(n)).find(|p| p.is_dir())
}
pub fn jars(dir: &Path) -> usize {
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| super::is_mod(&f.file_name().to_string_lossy())).count()
}
fn read(dir: &Path, shared_mem: u32) -> Option<Pack> {
    let cfg = text(&dir.join("instance.cfg"));
    let j: serde_json::Value = serde_json::from_str(&text(&dir.join("mmc-pack.json"))).ok()?;
    let has = |uid: &str| j["components"].as_array()?.iter().find(|c| c["uid"] == uid)?["version"].as_str().map(String::from);
    let mc = has("net.minecraft")?;
    let (loader, build) = [("net.neoforged", "NeoForge"), ("net.minecraftforge", "Forge"), ("net.fabricmc.fabric-loader", "Fabric"), ("org.quiltmc.quilt-loader", "Quilt")].iter().find_map(|(u, n)| Some((n.to_string(), has(u)?))).unwrap_or_default();
    let folder = dir.file_name()?.to_string_lossy().into_owned();
    // without its settings the download never finished
    if cfg.is_empty() {
        return None;
    }
    let name = Some(ini(&cfg, "name")).filter(|n| !n.is_empty()).unwrap_or(folder);
    let mem = if ini(&cfg, "OverrideMemory") == "true" { ini(&cfg, "MaxMemAlloc").parse().unwrap_or(0) } else { shared_mem };
    // the same folder always gets the same number
    let id = dir.to_string_lossy().to_lowercase().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    Some(Pack {
        id: format!("prism{id:x}"),
        name,
        mc,
        loader,
        build,
        base: ini(&cfg, "totalTimePlayed").parse().unwrap_or(0),
        last: ini(&cfg, "lastLaunchTime").parse::<i64>().unwrap_or(0) / 1000,
        mem: (mem + 512) / 1024,
        ready: ini(&cfg, "ManagedPack") == "true",
        from: dir.to_string_lossy().into_owned(),
        pic: picture(dir).is_some(),
        mods: game(dir).map(|g| jars(&g.join("mods"))).unwrap_or(0),
        ..Default::default()
    })
}
/// The pack's own picture.
pub fn picture(dir: &Path) -> Option<PathBuf> {
    let key = ini(&text(&dir.join("instance.cfg")), "iconKey");
    if !super::files::plain(&key) || key == "default" {
        return None;
    }
    ["png", "jpg", "jpeg", "webp", "gif"].iter().map(|e| root().join("icons").join(format!("{key}.{e}"))).find(|p| p.is_file())
}
fn instances() -> PathBuf {
    let d = ini(&text(&root().join("prismlauncher.cfg")), "InstanceDir");
    root().join(if d.is_empty() { "instances" } else { &d })
}
/// Every pack Prism has.
pub fn all() -> Vec<Pack> {
    let mem = ini(&text(&root().join("prismlauncher.cfg")), "MaxMemAlloc").parse().unwrap_or(0);
    let mut l: Vec<Pack> = fs::read_dir(instances()).into_iter().flatten().flatten().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())).filter_map(|f| read(&f.path(), mem)).collect();
    l.sort_by(|a, b| b.base.cmp(&a.base).then(a.name.cmp(&b.name)));
    l
}
/// The ones that aren't copied yet.
pub fn found(have: &[Pack]) -> Vec<Found> {
    all().into_iter().filter(|p| !have.iter().any(|h| h.from.eq_ignore_ascii_case(&p.from))).map(|pack| Found { pack, size: 0 }).collect()
}
/// What Prism wrote down about each mod.
pub fn records(game: &Path) -> Vec<Mod> {
    let mut out = vec![];
    for at in ["mods", "resourcepacks", "shaderpacks"] {
        for f in fs::read_dir(game.join(at).join(".index")).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "toml")) {
            let t = text(&f.path());
            let file = toml(&t, "", "filename");
            if file.is_empty() {
                continue;
            }
            out.push(Mod { file, at: at.into(), title: toml(&t, "", "name"), pid: toml(&t, "update.modrinth", "mod-id"), vid: toml(&t, "update.modrinth", "version"), ver: toml(&t, "", "x-prismlauncher-version-number"), cf: toml(&t, "update.curseforge", "project-id").parse().unwrap_or(0), ..Default::default() });
        }
    }
    out
}

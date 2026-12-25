//! How strong a part is, by its name. Rough numbers from public comparisons, only good enough to tell "plenty" from "too little".
use crate::Pc;

/// NVIDIA, with an RTX 3060 as 100
const NV: [(&str, f32); 84] = [
    ("650", 9.0), ("650 ti", 13.0), ("660", 19.0), ("660 ti", 22.0), ("670", 24.0), ("680", 26.0), ("690", 40.0), ("750", 14.0), ("750 ti", 17.0), ("760", 22.0), ("770", 28.0), ("780", 34.0), ("780 ti", 41.0),
    ("950", 23.0), ("960", 27.0), ("970", 43.0), ("980", 50.0), ("980 ti", 62.0), ("1030", 10.0), ("1050", 24.0), ("1050 ti", 28.0), ("1060", 52.0), ("1070", 70.0), ("1070 ti", 78.0), ("1080", 84.0), ("1080 ti", 108.0),
    ("1630", 22.0), ("1650", 42.0), ("1650 super", 56.0), ("1660", 62.0), ("1660 super", 70.0), ("1660 ti", 72.0), ("2050", 45.0), ("2060", 86.0), ("2060 super", 97.0), ("2070", 100.0), ("2070 super", 112.0), ("2080", 118.0), ("2080 super", 124.0), ("2080 ti", 145.0),
    ("3050", 72.0), ("3060", 100.0), ("3060 ti", 130.0), ("3070", 150.0), ("3070 ti", 160.0), ("3080", 195.0), ("3080 ti", 215.0), ("3090", 218.0), ("3090 ti", 240.0),
    ("4050", 85.0), ("4060", 118.0), ("4060 ti", 146.0), ("4070", 190.0), ("4070 super", 222.0), ("4070 ti", 236.0), ("4070 ti super", 255.0), ("4080", 295.0), ("4080 super", 298.0), ("4090", 370.0),
    ("5050", 100.0), ("5060", 140.0), ("5060 ti", 165.0), ("5070", 230.0), ("5070 ti", 285.0), ("5080", 330.0), ("5090", 480.0),
    ("460", 10.0), ("465", 11.0), ("470", 12.0), ("480", 14.0), ("550", 6.0), ("550 ti", 7.0), ("560", 12.0), ("560 ti", 13.0), ("570", 15.0), ("580", 17.0), ("590", 24.0), ("240", 2.0), ("9800", 3.0), ("8800", 3.0), ("8600", 1.0), ("260", 5.0), ("280", 6.0), ("630", 4.0),
];
const AMD: [(&str, f32); 68] = [
    ("4870", 5.0), ("5770", 5.0), ("5850", 8.0), ("5870", 10.0), ("6870", 11.0), ("6970", 14.0), ("7750", 9.0), ("7770", 11.0), ("7850", 17.0), ("7870", 21.0), ("7950", 24.0), ("7970", 29.0),
    ("260", 13.0), ("260 x", 14.0), ("270", 21.0), ("270 x", 23.0), ("280", 26.0), ("280 x", 29.0), ("285", 29.0), ("290", 40.0), ("290 x", 43.0), ("370", 20.0), ("380", 29.0), ("380 x", 32.0), ("390", 44.0), ("390 x", 47.0), ("fury", 52.0), ("fury x", 55.0),
    ("460", 20.0), ("470", 40.0), ("480", 47.0), ("550", 10.0), ("560", 22.0), ("570", 43.0), ("580", 50.0), ("590", 55.0), ("vega 56", 74.0), ("vega 64", 82.0), ("5500 xt", 56.0), ("5500", 52.0), ("5600 xt", 90.0), ("5700", 98.0), ("5700 xt", 110.0),
    ("6400", 38.0), ("6500 xt", 52.0), ("6600", 96.0), ("6600 xt", 112.0), ("6650 xt", 115.0), ("6700", 130.0), ("6700 xt", 140.0), ("6750 xt", 148.0), ("6800", 172.0), ("6800 xt", 205.0), ("6900 xt", 218.0), ("6950 xt", 235.0),
    ("7600", 118.0), ("7600 xt", 124.0), ("7700 xt", 175.0), ("7800 xt", 215.0), ("7900 gre", 230.0), ("7900 xt", 270.0), ("7900 xtx", 310.0), ("9060", 145.0), ("9060 xt", 160.0), ("9070", 240.0), ("9070 xt", 275.0), ("radeon vii", 115.0), ("780m", 32.0),
];
const ARC: [(&str, f32); 7] = [("a380", 36.0), ("a580", 90.0), ("a750", 98.0), ("a770", 108.0), ("b570", 110.0), ("b580", 125.0), ("a310", 24.0)];

/// Lower case words, with letters stuck to a number set apart: "RTX4070Ti" becomes rtx 4070 ti.
fn words(t: &str) -> Vec<String> {
    let t = t.to_lowercase().replace(['®', '™'], " ").replace("(r)", " ").replace("(tm)", " ");
    let mut out: Vec<String> = vec![];
    for w in t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let digits: String = w.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
        let (head, tail) = match w.find(|c: char| c.is_ascii_digit()) {
            Some(i) if digits.len() >= 3 => (&w[..i], &w[i + digits.len()..]),
            _ => {
                out.push(w.into());
                continue;
            }
        };
        if matches!(head, "rtx" | "gtx" | "rx" | "gt" | "hd") {
            out.push(head.into());
            out.push(digits);
        } else {
            out.push(format!("{head}{digits}"));
        }
        if !tail.is_empty() {
            out.push(tail.into());
        }
    }
    out
}
fn look(l: &[(&str, f32)], w: &[String]) -> Option<f32> {
    (1..=3).rev().filter(|n| *n <= w.len()).find_map(|n| { let k = w[..n].join(" "); l.iter().find(|x| x.0 == k).map(|x| x.1) })
}
/// The weakest graphics card a text names, since any of them will do.
pub fn gpu(t: &str) -> Option<f32> {
    let w = words(t);
    let slow = if w.iter().any(|x| x == "laptop" || x == "mobile") { 0.78 } else { 1.0 };
    let mut brand = ' ';
    let mut best: Option<f32> = None;
    for i in 0..w.len() {
        match w[i].as_str() {
            "gtx" | "rtx" | "geforce" | "nvidia" | "gt" => brand = 'n',
            "rx" | "radeon" | "amd" | "ati" | "hd" | "r9" | "r7" | "vega" => brand = 'a',
            "arc" | "intel" => brand = 'i',
            _ => {}
        }
        // the amount of memory looks like a small number, "3060 12 GB", and never matches
        let hit = match brand {
            'n' => look(&NV, &w[i..]),
            'a' => look(&AMD, &w[i..]),
            'i' => look(&ARC, &w[i..]),
            _ => None,
        };
        if let Some(h) = hit {
            best = Some(best.map_or(h, |b| b.min(h)));
        }
    }
    best.map(|b| b * slow)
}
/// The weakest processor a text names, for games: an i7 of the 9th generation is about 82.
pub fn cpu(t: &str) -> Option<f32> {
    let w = words(t);
    let mut best: Option<f32> = None;
    let mut hit = |v: f32| best = Some(best.map_or(v, |b: f32| b.min(v)));
    for i in 0..w.len() {
        let n = |k: usize| w.get(i + k).map(String::as_str).unwrap_or("");
        let tier = match w[i].as_str() { "i3" => 0.72, "i5" => 0.86, "i7" => 1.0, "i9" => 1.08, _ => 0.0 };
        if tier > 0.0 {
            // "Core i5 (4th generation)" has no number of its own
            let d: String = n(1).chars().take_while(|c| c.is_ascii_digit()).collect();
            let gen = match d.len() { 3 => 1, 4 => d[..1].parse().unwrap_or(0), 5 => d[..2].parse().unwrap_or(0), _ => 0usize };
            const GEN: [f32; 15] = [0.0, 38.0, 50.0, 53.0, 60.0, 63.0, 68.0, 73.0, 77.0, 82.0, 86.0, 95.0, 120.0, 132.0, 136.0];
            if let Some(g) = GEN.get(gen).filter(|g| **g > 0.0) {
                hit(g * tier)
            }
        } else if w[i] == "ultra" {
            let k: f32 = match n(1) { "5" => 0.88, "7" => 1.0, "9" => 1.05, _ => 0.0 };
            if k > 0.0 && n(2).chars().next().is_some_and(|c| c.is_ascii_digit()) {
                hit(140.0 * k)
            }
        } else if w[i] == "ryzen" {
            let k: f32 = match n(1) { "3" => 0.75, "5" => 0.9, "7" => 1.0, "9" => 1.06, _ => 0.0 };
            // "Ryzen 5 PRO 3600" and "Ryzen 7 7800X3D"
            let at = if n(2) == "pro" { 3 } else { 2 };
            let g: f32 = match n(at).chars().next() { Some('1') => 60.0, Some('2') => 66.0, Some('3') => 82.0, Some('4') => 84.0, Some('5') => 104.0, Some('7') => 132.0, Some('8') => 125.0, Some('9') => 145.0, _ => 0.0 };
            if k * g > 0.0 && n(at).len() >= 4 {
                hit(g * k * if n(at + 1).contains("x3d") { 1.18 } else { 1.0 })
            }
        } else if w[i] == "fx" {
            hit(38.0)
        } else if w[i] == "phenom" || w[i] == "athlon" {
            hit(24.0)
        } else if w[i] == "core" && n(1) == "2" && matches!(n(2), "duo" | "quad" | "extreme") {
            hit(18.0)
        }
    }
    best
}
/// First number in a text such as "16 GB RAM".
pub fn gb(s: &str) -> Option<u32> {
    let i = s.find(|c: char| c.is_ascii_digit())?;
    s[i..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// What this PC has against what a part of the list asks for, 1 is exactly enough. None when it can't be told.
pub fn ratio(part: &str, need: &str, pc: &Pc) -> Option<f32> {
    match part {
        "Processor" => Some(cpu(&pc.cpu)? / cpu(need)?),
        "Graphics" => Some(gpu(&pc.gpu)? / gpu(need)?),
        // half a gigabyte is often kept by the graphics card
        "Memory" => gb(need).filter(|n| *n > 0 && *n < 512).map(|n| (pc.ram_gb as f32 + 0.6) / n as f32),
        _ => None,
    }
}
/// A name-by-name comparison is rough, so a little less still counts as enough.
pub const ENOUGH: f32 = 0.92;

pub fn find<'a>(l: &'a [(String, String)], part: &str) -> Option<&'a str> {
    let k: &[&str] = match part { "Processor" => &["processor", "cpu"], "Graphics" => &["graphics", "video"], "Memory" => &["memory", "ram"], "Windows" => &["os"], _ => &["storage", "hard"] };
    l.iter().find(|x| k.iter().any(|k| x.0.to_lowercase().starts_with(k))).map(|x| x.1.as_str())
}
/// 0 can't be told, 1 below the minimum, 2 runs, 3 runs as recommended. Then the weakest part, what it asks for, and how it compares.
pub fn judge(min: &[(String, String)], rec: &[(String, String)], pc: &Pc) -> (u8, String, String, f32) {
    let all = |l: &[(String, String)]| ["Processor", "Graphics", "Memory"].into_iter().filter_map(|p| { let n = find(l, p)?; Some((p, n.to_string(), ratio(p, n, pc)?)) }).min_by(|a, b| a.2.total_cmp(&b.2));
    let (low, high) = (all(min), all(rec));
    let say = |x: (&str, String, f32), v: u8| (v, x.0.to_string(), x.1, x.2);
    match (low, high) {
        (Some(a), _) if a.2 < ENOUGH => say(a, 1),
        (_, Some(b)) if b.2 < ENOUGH => say(b, 2),
        (_, Some(b)) => say(b, 3),
        (Some(a), None) => say(a, 2),
        _ => (0, String::new(), String::new(), 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_found_in_any_wording() {
        assert_eq!(gpu("NVIDIA GeForce RTX 5070"), Some(230.0));
        assert_eq!(gpu("NVIDIA® GeForce® GTX 1060 6GB / AMD Radeon™ RX 580 8GB"), Some(50.0));
        assert_eq!((gpu("RTX4070Ti SUPER"), gpu("Radeon RX 6700XT or better"), gpu("Intel Arc A750")), (Some(255.0), Some(140.0), Some(98.0)));
        // the same number means another card at the other maker
        assert_eq!((gpu("GeForce GTX 580"), gpu("Radeon RX 580")), (Some(17.0), Some(50.0)));
        assert_eq!((gpu("DirectX 11 card with 2 GB"), gpu("")), (None, None));
        assert!(gpu("NVIDIA GeForce RTX 4070 Laptop GPU").unwrap() < 150.0);
    }
    #[test]
    fn processors_are_found_in_any_wording() {
        let c = |t: &str| cpu(t).map(|v| v.round() as u32);
        assert_eq!((c("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), c("Core i5-12400F"), c("AMD Ryzen 7 7800X3D 8-Core Processor")), (Some(82), Some(103), Some(156)));
        assert_eq!((c("Intel Core i5-2500K / AMD FX-6300"), c("AMD Ryzen 5 3600"), c("Intel Core Ultra 7 265K"), c("Quad core 2.5 GHz")), (Some(38), Some(74), Some(140), None));
    }
    #[test]
    fn the_weakest_part_decides() {
        let l = |g: &str, m: &str| vec![("Processor".to_string(), "Intel Core i5-8400".to_string()), ("Graphics".into(), g.into()), ("Memory".into(), m.into())];
        let pc = Pc { cpu: "AMD Ryzen 5 5600X".into(), gpu: "NVIDIA GeForce GTX 1660".into(), ram_gb: 16, os: String::new() };
        assert_eq!(judge(&l("GTX 1050", "8 GB RAM"), &l("RTX 3070", "16 GB"), &pc).1, "Graphics");
        assert_eq!(judge(&l("GTX 1050", "8 GB RAM"), &l("RTX 3070", "16 GB"), &pc).0, 2);
        assert_eq!(judge(&l("RTX 2070", "8 GB"), &[], &pc).0, 1);
        assert_eq!((judge(&l("GTX 1050", "8 GB"), &l("GTX 1060", "16 GB"), &pc).0, judge(&l("GTX 1050", "32 GB"), &[], &pc).1), (3, "Memory".into()));
        assert_eq!(judge(&[], &[], &pc).0, 0);
    }
}
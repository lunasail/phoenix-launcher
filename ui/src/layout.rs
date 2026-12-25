//! Where every game sits on the tree. Pure maths, so it can be tested without a window.
use std::f64::consts::{PI, TAU};

/// The tree is wider than tall, like the window.
pub const X: f64 = 1.36;
/// An experiment: no lines between "You" and the skills, which sit close around it instead.
/// `false` brings back the lines and the old distance, nothing else needs to change.
pub const CLOSE: bool = true;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub key: String,
    pub on: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    pub b: usize,
    pub on: bool,
    pub x: f64,
    pub y: f64,
    pub p: Option<usize>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub key: String,
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub nodes: Vec<Node>,
    pub brs: Vec<Branch>,
}

/// How close the skills come to "You". Names are drawn larger on a big tree, so they need more room there.
fn near(games: usize, far: f64) -> f64 {
    far.min((far * 0.74).max(185.0 + (games as f64 - 30.0).clamp(0.0, 60.0) * 0.8))
}

/// Skills in an order that looks the same left and right: those with a similar number of games stand
/// across from each other, a large pair next to a small one, and what is left over at the top and bottom.
pub fn mirror<'a>(items: &[Item], order: &[&'a str]) -> Vec<&'a str> {
    let count = |k: &str| items.iter().filter(|i| i.key == k).count();
    let mut l: Vec<(&str, usize)> = order.iter().map(|k| (*k, count(k))).filter(|k| k.1 > 0).collect();
    l.sort_by_key(|k| std::cmp::Reverse(k.1));
    let n = l.len();
    let pairs = n.saturating_sub(1) / 2;
    let mut out = vec![""; n];
    let steps = (1..=pairs).filter(|i| i % 2 == 0).chain((1..=pairs).rev().filter(|i| i % 2 == 1));
    for (two, i) in l.chunks(2).zip(steps) {
        out[i] = two[0].0;
        out[n - i] = two[1].0;
    }
    if n > 0 {
        out[0] = l[n - 1].0;
    }
    if n > 1 && n % 2 == 0 {
        out[n / 2] = l[n - 2].0;
    }
    out
}

/// `items` come in the order they should be placed, installed ones first.
pub fn plan(items: &[Item], order: &[&str]) -> Plan {
    let groups: Vec<(&str, Vec<&Item>)> = order.iter().map(|k| (*k, items.iter().filter(|i| i.key == *k).collect::<Vec<_>>())).filter(|g| !g.1.is_empty()).collect();
    let mut out = Plan::default();
    if groups.is_empty() {
        return out;
    }
    let weight = |n: usize| (n as f64).sqrt() + 0.75;
    // a tree with many games is seen from further away, so its middle gets more room
    let hub = if groups.len() > 8 { 232.0 } else { 222.0 } + (items.len() as f64 - 70.0).clamp(0.0, 130.0);
    // the skills stand evenly on one ring, which is wide enough for all their names
    let all = groups.len();
    let hub = if CLOSE { near(items.len(), hub).max(22.0 * all as f64) } else { hub };
    let step = TAU / all as f64;
    // between two skills, the one with more games gets more of the room
    let share = |a: usize, b: usize| {
        let (a, b) = (weight(groups[a].1.len()), weight(groups[b].1.len()));
        step * a / (a + b)
    };
    for (b, (key, list)) in groups.iter().enumerate() {
        let at = b as f64 * step - PI / 2.0;
        let (left, right) = (share(b, (b + all - 1) % all), share(b, (b + 1) % all));
        let (w, mid) = (left + right, at + (right - left) / 2.0);
        out.brs.push(Branch { key: key.to_string(), x: at.cos() * hub * X, y: at.sin() * hub });
        let (mut ring, mut i) = (0, 0);
        let mut prev: Vec<usize> = vec![];
        while i < list.len() {
            let r = hub + 110.0 + ring as f64 * 94.0;
            let room = ((w * r * 1.15 / 128.0) as usize).max(1);
            let n = room.min(list.len() - i);
            let mut row = vec![];
            for j in 0..n {
                let t = mid + if n == 1 { if ring % 2 == 1 { 0.1 } else { 0.0 } } else { (j as f64 - (n - 1) as f64 / 2.0) * (w / n as f64 * 0.98).min(150.0 / r) };
                let rr = r + if j % 2 == 1 { 20.0 } else { 0.0 };
                let (x, y) = (t.cos() * rr * X, t.sin() * rr);
                let p = prev.iter().copied().min_by(|q, s| {
                    let d = |k: usize| (out.nodes[k].x - x).hypot(out.nodes[k].y - y);
                    d(*q).total_cmp(&d(*s))
                });
                row.push(out.nodes.len());
                out.nodes.push(Node { id: list[i].id.clone(), b, on: list[i].on, x, y, p });
                i += 1;
            }
            prev = row;
            ring += 1;
        }
    }
    // push neighbours apart until names have room
    for _ in 0..160 {
        let mut calm = true;
        for i in 0..out.nodes.len() {
            for j in i + 1..out.nodes.len() {
                let (dx, dy) = ((out.nodes[j].x - out.nodes[i].x) / 2.05, out.nodes[j].y - out.nodes[i].y);
                // most of a big tree is far apart, which is quicker to see than to measure
                if dx.abs() >= 84.0 || dy.abs() >= 84.0 {
                    continue;
                }
                let d = dx.hypot(dy).max(1.0);
                if d < 84.0 {
                    calm &= d > 83.5;
                    let f = (84.0 - d) / d * 0.25;
                    out.nodes[i].x -= dx * f * 2.05;
                    out.nodes[i].y -= dy * f;
                    out.nodes[j].x += dx * f * 2.05;
                    out.nodes[j].y += dy * f;
                }
            }
        }
        // closer in there is less room, so games also keep off the skills
        for n in out.nodes.iter_mut().filter(|_| CLOSE) {
            for b in &out.brs {
                let (dx, dy) = ((n.x - b.x) / 1.4, n.y - b.y);
                let d = dx.hypot(dy).max(1.0);
                if d < 72.0 {
                    calm &= d > 71.5;
                    let f = (72.0 - d) / d * 0.5;
                    n.x += dx * f * 1.4;
                    n.y += dy * f;
                }
            }
        }
        if calm {
            break;
        }
    }
    out
}

/// Centre and width that show everything in `pts`, in a view `w` by `h`.
pub fn frame(pts: impl Iterator<Item = (f64, f64)>, w: f64, h: f64) -> (f64, f64, f64) {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (x, y) in pts {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    if x0 > x1 {
        return (0.0, 0.0, 1500.0);
    }
    let (x0, x1, y0, y1) = (x0 - 85.0, x1 + 85.0, y0 - 105.0, y1 + 135.0);
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0, ((x1 - x0) / if w > 1100.0 { 0.67 } else { 0.63 }).max((y1 - y0) * w / h.max(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(n: usize, keys: &[&str]) -> Vec<Item> {
        (0..n).map(|i| Item { id: i.to_string(), key: keys[i * i % keys.len()].into(), on: i % 3 > 0 }).collect()
    }

    #[test]
    fn every_game_is_placed_once_and_nothing_overlaps() {
        let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
        for n in [1, 2, 9, 30, 50, 70, 150, 400] {
            let p = plan(&items(n, &keys), &keys);
            assert_eq!(p.nodes.len(), n);
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (&p.nodes[i], &p.nodes[j]);
                    let d = ((a.x - b.x) / 2.05).hypot(a.y - b.y);
                    assert!(d > 62.0, "{n} games: {i} and {j} are {d:.0} apart");
                }
            }
        }
    }

    #[test]
    fn skills_keep_clear_of_you_and_each_other() {
        let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
        for k in 1..=keys.len() {
            for n in [k, 30, 90, 200] {
                let p = plan(&items(n, &keys[..k]), &keys[..k]);
                for (i, a) in p.brs.iter().enumerate() {
                    assert!((a.x / X).hypot(a.y) > 170.0);
                    for b in &p.brs[i + 1..] {
                        assert!((a.x - b.x).hypot(a.y - b.y) > 78.0, "{k} skills, {n} games: {} and {}", a.key, b.key);
                    }
                    for g in &p.nodes {
                        assert!((a.x - g.x).hypot(a.y - g.y) > 58.0, "{k} skills, {n} games: {} under game {}", a.key, g.id);
                    }
                }
            }
        }
    }

    #[test]
    fn skills_stand_evenly_and_mirrored() {
        let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n"];
        for k in 1..=keys.len() {
            let l = items(120, &keys[..k]);
            let o = mirror(&l, &keys[..k]);
            let p = plan(&l, &o);
            let n = p.brs.len();
            assert_eq!((n, n), (o.len(), o.iter().collect::<std::collections::HashSet<_>>().len()));
            for i in 0..n {
                let (a, b) = (&p.brs[i], &p.brs[(n - i) % n]);
                assert!((a.x + b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01, "{n} skills: {i}");
                assert!(((a.x / X).hypot(a.y) - p.brs[0].y.abs()).abs() < 0.01);
            }
        }
        let of = |c: &[(&str, usize)]| c.iter().flat_map(|(k, n)| (0..*n).map(move |i| Item { id: format!("{k}{i}"), key: k.to_string(), on: true })).collect::<Vec<_>>();
        let l = of(&[("a", 1), ("b", 30), ("c", 9), ("d", 28), ("e", 8)]);
        assert_eq!(mirror(&l, &["a", "b", "c", "d", "e", "none"]), ["a", "c", "b", "d", "e"]);
    }

    #[test]
    fn parents_come_first_and_share_the_branch() {
        let keys = ["a", "b", "c"];
        let p = plan(&items(40, &keys), &keys);
        for (i, n) in p.nodes.iter().enumerate() {
            if let Some(q) = n.p {
                assert!(q < i && p.nodes[q].b == n.b);
            }
        }
    }

    #[test]
    fn empty_is_fine() {
        assert_eq!(plan(&[], &["a"]), Plan::default());
        assert_eq!(frame(std::iter::empty(), 100.0, 100.0).2, 1500.0);
    }
}

//! Dimensions shown in 3D. Each end holds on to a corner of a part, so a dimension follows when the part is moved or resized.

use serde::{Deserialize, Serialize};

use super::{Kind, Part};
use crate::contour::{self, Seg};

/// A point this close to a part's corner is that corner, mm (3D points come with rounding).
const NEAR: f64 = 0.05;

/// A corner of a part: the distance from the nearer end of the panel along each of its own axes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Anchor {
    /// As in [`Part`]: the object and, for a tree panel, its own number.
    pub owner: u32,
    pub id: u32,
    /// A cabinet's part has no number: which part of the cabinet it is (names depend on the language).
    #[serde(default)]
    pub nth: usize,
    /// Counted from the far end of the panel along this axis.
    pub far: [bool; 3],
    pub off: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Dimension {
    pub a: Anchor,
    pub b: Anchor,
    /// Measured along X, Y or Z (0–2); none — straight from corner to corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<usize>,
    /// Where the dimension line is: its shift from the first corner, mm.
    #[serde(default)]
    pub offset: [f64; 3],
}

/// A dimension in the model: the corners and the line between them, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub line: [[f64; 3]; 2],
}

impl Placed {
    pub fn new(a: [f64; 3], b: [f64; 3], axis: Option<usize>, offset: [f64; 3]) -> Placed {
        let from = std::array::from_fn(|k| a[k] + offset[k]);
        let to = std::array::from_fn(|k| if axis.is_none_or(|x| x == k) { b[k] + offset[k] } else { from[k] });
        // Along an axis the line starts level with the first corner.
        Placed { a, b, line: [from, to] }
    }

    pub fn length(&self) -> f64 {
        let [p, q] = self.line;
        (0..3).map(|k| (q[k] - p[k]).powi(2)).sum::<f64>().sqrt()
    }
}

fn size(p: &Part) -> [f64; 3] {
    [p.panel.size.0, p.panel.size.1, p.panel.thickness]
}

/// Points a dimension can hold on to: the contour's ones on both faces.
pub fn corners(p: &Part) -> Vec<[f64; 3]> {
    let Some(f) = p.panel.frame else { return Vec::new() };
    let segs = p.panel.segs.iter().filter(|s| !matches!(s, Seg::Circle { .. }));
    segs.flat_map(|s| [contour::ends(s).0, contour::ends(s).1]).flat_map(|q| [0.0, p.panel.thickness].map(|z| f.apply([q[0], q[1], z]))).collect()
}

fn has_corner(p: &Part, at: [f64; 3]) -> bool {
    corners(p).iter().any(|c| (0..3).all(|k| (c[k] - at[k]).abs() < NEAR))
}

impl Anchor {
    fn new(parts: &[Part], i: usize, at: [f64; 3]) -> Option<Anchor> {
        let p = &parts[i];
        let (l, s) = (p.panel.frame?.local(at), size(p));
        let far: [bool; 3] = std::array::from_fn(|k| l[k] > s[k] / 2.0);
        // To a thousandth: the point came from the picture.
        let off = std::array::from_fn(|k| ((if far[k] { s[k] - l[k] } else { l[k] }) * 1e3).round() / 1e3 + 0.0);
        let nth = if p.id == 0 { parts[..i].iter().filter(|q| q.owner == p.owner && q.id == 0).count() } else { 0 };
        Some(Anchor { owner: p.owner, id: p.id, nth, far, off })
    }

    fn is_of(&self, p: &Part) -> bool {
        if self.id != 0 { p.id == self.id } else { p.id == 0 && p.owner == self.owner }
    }

    /// Where the corner is now; none — the part is gone.
    pub fn point(&self, parts: &[Part]) -> Option<[f64; 3]> {
        let p = &parts[self.part(parts)?];
        let s = size(p);
        Some(p.panel.frame?.apply(std::array::from_fn(|k| if self.far[k] { s[k] - self.off[k] } else { self.off[k] })))
    }

    /// After a change: the same corner, or the part that has taken its place (a cabinet exploded into panels, a shelf added and
    /// the parts renumbered).
    fn follow(&self, before: &[Part], after: &[Part]) -> Option<Anchor> {
        let old = self.part(before).map(|i| &before[i]);
        // Unknown before too (the model did not build): nothing to compare with.
        let (Some(old), Some(was)) = (old, self.point(before)) else { return Some(self.clone()) };
        // As many parts of this name as before: it is the same one of them, whatever else has come or gone.
        let named = |parts: &[Part]| (0..parts.len()).filter(|&i| self.is_of(&parts[i]) && parts[i].panel.name == old.panel.name).collect::<Vec<_>>();
        let (from, to) = (named(before), named(after));
        if from.len() == to.len()
            && let Some(&i) = from.iter().position(|&i| std::ptr::eq(&before[i], old)).and_then(|k| to.get(k))
        {
            let nth = if self.id == 0 { (0..i).filter(|&j| self.is_of(&after[j])).count() } else { 0 };
            return Some(Anchor { nth, ..self.clone() });
        }
        let same = |p: &Part| (0..3).all(|k| (p.origin[k] - old.origin[k]).abs() < NEAR && (p.size[k] - old.size[k]).abs() < NEAR);
        let there = (0..after.len()).find(|&i| same(&after[i]) && has_corner(&after[i], was));
        there.and_then(|i| Anchor::new(after, i, was))
    }

    fn part(&self, parts: &[Part]) -> Option<usize> {
        (0..parts.len()).filter(|&i| self.is_of(&parts[i])).nth(self.nth)
    }
}

/// Corners at two points; of parts that touch there those of one object are taken.
pub fn anchors(parts: &[Part], a: [f64; 3], b: [f64; 3]) -> Result<(Anchor, Anchor), String> {
    let at = |p: [f64; 3]| (0..parts.len()).filter(|&i| has_corner(&parts[i], p)).collect::<Vec<_>>();
    let none = |p: [f64; 3]| format!("no part corner at {:.0}, {:.0}, {:.0}", p[0], p[1], p[2]);
    let (la, lb) = (at(a), at(b));
    let pair = la.iter().flat_map(|&i| lb.iter().map(move |&j| (i, j))).min_by_key(|&(i, j)| if i == j { 0 } else if parts[i].owner == parts[j].owner { 1 } else { 2 });
    let (i, j) = pair.ok_or_else(|| none(if la.is_empty() { a } else { b }))?;
    Ok((Anchor::new(parts, i, a).ok_or_else(|| none(a))?, Anchor::new(parts, j, b).ok_or_else(|| none(b))?))
}

impl Dimension {
    /// The parts it holds on to (indexes in `parts`).
    pub fn parts(&self, parts: &[Part]) -> Option<[usize; 2]> {
        Some([self.a.part(parts)?, self.b.part(parts)?])
    }

    pub fn place(&self, parts: &[Part]) -> Option<Placed> {
        Some(Placed::new(self.a.point(parts)?, self.b.point(parts)?, self.axis, self.offset))
    }
}

/// Dimensions after a change of the model; those whose part is gone go with it.
pub fn follow(list: &mut Vec<Dimension>, before: &[Part], after: &[Part]) {
    list.retain_mut(|d| {
        let (a, b) = (d.a.follow(before, after), d.b.follow(before, after));
        let (Some(a), Some(b)) = (a, b) else { return false };
        (d.a, d.b) = (a, b);
        true
    });
}

type Range = ([f64; 3], [f64; 3]);

/// Bounding box of parts.
fn bounds(parts: &[Part], set: &[usize]) -> Range {
    let grow = |(lo, hi): Range, &i: &usize| {
        let p = &parts[i];
        (std::array::from_fn(|k| lo[k].min(p.origin[k])), std::array::from_fn(|k| hi[k].max(p.origin[k] + p.size[k])))
    };
    set.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), grow)
}

/// A cabinet, countertop or a separate front with what belongs to it.
struct Unit {
    /// Objects it is made of: itself, its doors and drawers.
    owners: Vec<u32>,
    /// Its boards without the back panel, doors and drawers.
    body: Vec<usize>,
    fronts: Vec<usize>,
    lo: [f64; 3],
    hi: [f64; 3],
}

/// Doors, drawers and boards put into a cabinet are objects of their own: each goes to the cabinet it stands in. Loose boards
/// that touch make up one unit.
fn units(parts: &[Part]) -> Vec<Unit> {
    let mut all: Vec<Unit> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let u = match all.iter_mut().find(|u| u.owners[0] == p.owner) {
            Some(u) => u,
            None => {
                all.push(Unit { owners: vec![p.owner], body: Vec::new(), fronts: Vec::new(), lo: [0.0; 3], hi: [0.0; 3] });
                all.last_mut().expect("just added")
            }
        };
        match p.kind {
            Kind::Body => u.body.push(i),
            Kind::Door | Kind::Drawer => u.fronts.push(i),
            Kind::Back => {}
        }
    }
    let size = |u: &mut Unit| (u.lo, u.hi) = bounds(parts, if u.body.is_empty() { &u.fronts } else { &u.body });
    all.retain_mut(|u| {
        size(u);
        !u.body.is_empty() || !u.fronts.is_empty()
    });
    // Boards of a cabinet drawn panel by panel.
    let loose = |u: &Unit| u.fronts.is_empty() && u.body.iter().all(|&i| parts[i].id != 0 && parts[i].id == parts[i].owner);
    let touch = |a: &Unit, b: &Unit| (0..3).all(|k| a.lo[k] < b.hi[k] + 1.0 && b.lo[k] < a.hi[k] + 1.0);
    // Stands in the opening or before it: within the width and height, a front's overlap aside.
    let within = |a: &Unit, b: &Unit| (0..3).all(|k| a.lo[k] > b.lo[k] - 30.0 && (a.hi[k] < b.hi[k] + 30.0 || a.body.is_empty() && a.lo[k].max(b.hi[k]) - b.hi[k] < 30.0 && a.hi[k] - a.lo[k] < 60.0));
    let mut merge = |take: &dyn Fn(&Unit, &Unit) -> bool| {
        while let Some((i, j)) = (0..all.len()).flat_map(|i| (0..all.len()).map(move |j| (i, j))).find(|&(i, j)| i != j && take(&all[i], &all[j])) {
            let inner = all.remove(i);
            let u = &mut all[if i < j { j - 1 } else { j }];
            // The boxes of drawers are not the cabinet's boards.
            if inner.fronts.is_empty() {
                u.body.extend(inner.body);
                size(u);
            }
            u.owners.extend(inner.owners);
            u.fronts.extend(inner.fronts);
        }
    };
    let cabinet = |u: &Unit| u.body.len() > 1;
    merge(&|a, b| loose(a) && cabinet(b) && !loose(b) && within(a, b));
    merge(&|a, b| loose(a) && loose(b) && touch(a, b));
    // Drawer boxes are smaller than the cabinet they run in.
    let volume = |u: &Unit| (0..3).map(|k| u.hi[k] - u.lo[k]).product::<f64>();
    merge(&|a, b| !a.fronts.is_empty() && cabinet(b) && (a.body.is_empty() || volume(a) < volume(b)) && within(a, b));
    all
}

/// Distance between a unit and its dimensions, mm.
const GAP: f64 = 80.0;

/// Usual dimensions of the objects `ids` (all of them if none is named): width, height and depth, the sections, the height of
/// the fronts. What is in `have` already is not repeated.
pub fn usual(parts: &[Part], ids: &[u32], have: &[Dimension]) -> Vec<Dimension> {
    let units = units(parts);
    let owners: Vec<u32> = parts.iter().filter(|p| ids.contains(&p.id) || ids.contains(&p.owner)).map(|p| p.owner).collect();
    // Boards along the axes only: the box of a slanted unit is not its size. A single loose board is measured when asked for.
    let straight = |p: &Part| p.panel.frame.is_some_and(|f| [f.x, f.y].iter().all(|v| v.iter().any(|c| c.abs() > 0.9999)));
    let usual = |u: &&Unit| {
        let named = u.owners.iter().any(|o| owners.contains(o));
        let set = if u.body.is_empty() { &u.fronts } else { &u.body };
        let loose = set.len() == 1 && u.fronts.is_empty() && parts[set[0]].id != 0;
        (named || ids.is_empty() && !loose) && set.iter().chain(&u.fronts).all(|&i| straight(&parts[i]))
    };
    let chosen: Vec<&Unit> = units.iter().filter(usual).collect();
    let mut out: Vec<Dimension> = Vec::new();
    // Along `axis` from `from` to `to`, the line passing through `line`.
    let mut add = |a: &[usize], from: f64, b: &[usize], to: f64, axis: usize, line: [f64; 3]| {
        let end = |set: &[usize], at: f64| {
            let away = |c: &[f64; 3]| (0..3).filter(|&k| k != axis).map(|k| (c[k] - line[k]).powi(2)).sum::<f64>();
            let all = set.iter().flat_map(|&i| corners(&parts[i]).into_iter().map(move |c| (i, c)));
            all.filter(|(_, c)| (c[axis] - at).abs() < 0.5).min_by(|p, q| away(&p.1).total_cmp(&away(&q.1)))
        };
        let (Some((i, p)), Some((j, q))) = (end(a, from), end(b, to)) else { return };
        let (Some(a), Some(b)) = (Anchor::new(parts, i, p), Anchor::new(parts, j, q)) else { return };
        let offset = std::array::from_fn(|k| if k == axis { 0.0 } else { ((line[k] - p[k]) * 10.0).round() / 10.0 + 0.0 });
        let known = |d: &Dimension| d.axis == Some(axis) && (d.a == a && d.b == b || d.a == b && d.b == a);
        if !have.iter().chain(&out).any(known) {
            out.push(Dimension { a, b, axis: Some(axis), offset });
        }
    };
    let close = |a: f64, b: f64| (a - b).abs() < 5.0;
    // Along which axis the unit is deep: its fronts look that way, along Z without them.
    let deep_axis = |u: &Unit| if !u.fronts.is_empty() && u.fronts.iter().all(|&i| parts[i].size[0] < parts[i].size[2]) { 0 } else { 2 };
    // Its sides and partitions from left to right: upright boards standing on the bottom. The sides of drawers hang over it.
    let boards = |u: &Unit| {
        let w = 2 - deep_axis(u);
        let bottom = |y: f64| close(y, u.lo[1]) || u.body.iter().any(|&i| parts[i].size[1] < 60.0 && parts[i].size[w] > u.hi[w] - u.lo[w] - 2.0 * parts[i].size[1] - 5.0 && close(parts[i].origin[1] + parts[i].size[1], y));
        let upright = |p: &Part| p.size[w] < 60.0 && p.size[1] > 0.5 * (u.hi[1] - u.lo[1]) && p.size[2 - w] > 60.0 && bottom(p.origin[1]);
        let mut v: Vec<usize> = u.body.iter().copied().filter(|&i| upright(&parts[i])).collect();
        v.sort_by(|&a, &b| parts[a].origin[w].total_cmp(&parts[b].origin[w]));
        v
    };
    // The widths of a row are on one line; if a unit has sections, they are between it and the widths.
    let low = if chosen.iter().any(|u| boards(u).len() > 2) { 2.0 * GAP } else { GAP };
    let mut seen: Vec<(f64, f64)> = Vec::new();
    for u in &chosen {
        let (lo, hi) = (u.lo, u.hi);
        let flat = hi[1] - lo[1] < 60.0;
        // Floor units: under the floor, whatever their legs or plinth are. A worktop: above it.
        let floor = if lo[1] < 250.0 { lo[1].min(0.0) } else { lo[1] };
        let level = |d: f64| if flat { hi[1] + GAP } else { floor - d };
        // Something stands right beside it there.
        let beside = |x: f64, side: usize| units.iter().any(|v| v.owners[0] != u.owners[0] && close([v.hi, v.lo][side][0], x) && v.lo[1] < hi[1] - 5.0 && v.hi[1] > lo[1] + 5.0 && v.hi[1] - v.lo[1] >= 60.0);
        // Of the measured units alike in this the first or the last from the left.
        let edge = |last: bool, alike: &dyn Fn(&Unit) -> bool| {
            let x = |v: &&&Unit| if last { -v.lo[0] } else { v.lo[0] };
            chosen.iter().filter(|v| v.hi[1] - v.lo[1] >= 60.0 && alike(v)).min_by(|a, b| x(a).total_cmp(&x(b))).is_some_and(|v| v.owners[0] == u.owners[0])
        };
        let set = if u.body.is_empty() { &u.fronts } else { &u.body };
        add(set, lo[0], set, hi[0], 0, [0.0, level(low), hi[2]]);
        // One height for a row: on its free side, else in front.
        let row = |v: &Unit| close(v.lo[1], lo[1]) && close(v.hi[1], hi[1]);
        if !flat && edge(false, &row) {
            let last = chosen.iter().filter(|v| row(v)).max_by(|a, b| a.hi[0].total_cmp(&b.hi[0])).unwrap_or(u);
            if !beside(lo[0], 0) {
                add(set, lo[1], set, hi[1], 1, [lo[0] - GAP, 0.0, hi[2]]);
            } else if !units.iter().any(|v| close(v.lo[0], last.hi[0]) && v.lo[1] < hi[1] - 5.0 && v.hi[1] > lo[1] + 5.0) {
                let set = if last.body.is_empty() { &last.fronts } else { &last.body };
                add(set, lo[1], set, hi[1], 1, [last.hi[0] + GAP, 0.0, last.hi[2]]);
            } else {
                add(set, lo[1], set, hi[1], 1, [lo[0], 0.0, hi[2] + GAP]);
            }
        }
        // And one depth, at its end; of units turned sideways this is their width, each has its own.
        let deep = hi[2] - lo[2];
        if flat {
            add(set, lo[2], set, hi[2], 2, [hi[0] + GAP, hi[1], 0.0]);
        } else if deep >= 60.0 && (deep_axis(u) == 0 || edge(true, &|v| deep_axis(v) == 2 && close(v.hi[2] - v.lo[2], deep) && close(v.lo[1], lo[1]))) {
            add(set, lo[2], set, hi[2], 2, [hi[0], level(GAP), 0.0]);
        }
        // Where the unit is seen from: its deep axis and the plane of the fronts there.
        let d = deep_axis(u);
        let outside = |p: &Part| if d == 2 || p.origin[d] > (lo[d] + hi[d]) / 2.0 { p.origin[d] + p.size[d] } else { p.origin[d] };
        let boards = boards(u);
        if boards.len() > 2 {
            let face = u.fronts.first().map_or(hi[2], |&i| outside(&parts[i]));
            for pair in boards.windows(2) {
                let (p, q) = (&parts[pair[0]], &parts[pair[1]]);
                let (from, to) = (p.origin[2 - d] + p.size[2 - d], q.origin[2 - d]);
                if to > from {
                    add(&pair[..1], from, &pair[1..], to, 2 - d, std::array::from_fn(|k| if k == 1 { level(GAP) } else { face }));
                }
            }
        }
        // The height of the fronts in their middle, one for all of a row.
        for &i in &u.fronts {
            let p = &parts[i];
            let (y, h) = (p.origin[1], p.size[1]);
            if seen.iter().any(|s| close(s.0, y) && close(s.1, h)) {
                continue;
            }
            seen.push((y, h));
            add(&[i], y, &[i], y + h, 1, std::array::from_fn(|k| if k == d { outside(p) } else { p.origin[k] + p.size[k] / 2.0 }));
        }
    }
    out
}

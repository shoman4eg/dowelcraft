//! Dimensions shown in 3D. Each end holds on to a corner of a part, so a dimension follows when the part is moved or resized.

use serde::{Deserialize, Serialize};

use super::Part;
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

//! Flat part contour (blob `Contour`): u32 n, n segments, then
//! optionally n × u32 segment attributes (meaning not established).

use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Seg {
    /// 0x10
    Line { a: [f64; 2], b: [f64; 2] },
    /// 0x12: center, start, end (6 × f64), direction byte: 1 — counterclockwise.
    Arc { a: [f64; 2], b: [f64; 2], c: [f64; 2], ccw: bool },
    /// 0x11 and 0x14: circle (center, radius); 0x14 apparently differs in traversal direction.
    Circle { c: [f64; 2], r: f64 },
}

pub fn parse(v: &[u8]) -> Option<Vec<Seg>> {
    let f = |p: usize| Some(f64::from_le_bytes(v.get(p..p + 8)?.try_into().ok()?));
    let n = u32::from_le_bytes(v.get(..4)?.try_into().ok()?) as usize;
    let mut p = 4;
    let mut out = Vec::with_capacity(n.min(v.len() / 25));
    for _ in 0..n {
        let k = *v.get(p)?;
        let q = p + 1;
        out.push(match k {
            0x10 => Seg::Line { a: [f(q)?, f(q + 8)?], b: [f(q + 16)?, f(q + 24)?] },
            0x12 => Seg::Arc {
                c: [f(q)?, f(q + 8)?],
                a: [f(q + 16)?, f(q + 24)?],
                b: [f(q + 32)?, f(q + 40)?],
                ccw: *v.get(q + 48)? != 0,
            },
            0x11 | 0x14 => Seg::Circle { c: [f(q)?, f(q + 8)?], r: f(q + 16)? },
            _ => return None,
        });
        p += match k {
            0x10 => 33,
            0x12 => 50,
            _ => 25,
        };
    }
    let rest = v.len() - p;
    (rest == 0 || rest == 4 * n).then_some(out)
}

/// The contour with every segment moved into the material by its own distance `by` (outwards if negative), neighbours extended
/// or cut to meet again. Segments come in traversal order. Error if a segment is too small and vanishes.
pub fn inset(segs: &[Seg], by: &[f64]) -> Result<Vec<Seg>, String> {
    let sweep = |s: &Seg| if let Seg::Arc { a, c, .. } = s { length(s) / (a[0] - c[0]).hypot(a[1] - c[1]) } else { 0.0 };
    let vanished = || "a side of the contour is too small for the edge banding: the contour is not milled".to_string();
    if by.iter().all(|d| *d == 0.0) {
        return Ok(segs.to_vec());
    }
    let area = |l: &Loop| {
        let pts: Vec<[f64; 2]> = l.iter().flat_map(|&(i, back)| tessellate(&if back { reversed(&segs[i]) } else { segs[i] }, 0.1)).collect();
        (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>()
    };
    let loops = loops(segs)?;
    let areas: Vec<f64> = loops.iter().map(area).collect();
    let outer = (0..loops.len()).fold(0, |best, i| if areas[i].abs() > areas[best].abs() { i } else { best });
    let mut out = Vec::new();
    for (l, lp) in loops.iter().enumerate() {
        // The material is on the left of an outer contour that runs counterclockwise and of a cutout that runs clockwise.
        let left = if (areas[l] > 0.0) == (l == outer) { 1.0 } else { -1.0 };
        let mut moved = Vec::new();
        for &(i, back) in lp {
            let (seg, d) = (if back { reversed(&segs[i]) } else { segs[i] }, by.get(i).copied().unwrap_or(0.0) * left);
            moved.push(match seg {
                Seg::Line { a, b } => {
                    let len = length(&seg).max(1e-9);
                    let o = [-(b[1] - a[1]) / len * d, (b[0] - a[0]) / len * d];
                    Seg::Line { a: [a[0] + o[0], a[1] + o[1]], b: [b[0] + o[0], b[1] + o[1]] }
                }
                // On the left of a counterclockwise arc is its centre.
                Seg::Arc { a, b, c, ccw } => {
                    let r = (a[0] - c[0]).hypot(a[1] - c[1]);
                    let k = (if ccw { r - d } else { r + d }) / r;
                    if k.is_nan() || k <= 0.0 {
                        return Err(vanished());
                    }
                    let to = |p: [f64; 2]| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k];
                    Seg::Arc { a: to(a), b: to(b), c, ccw }
                }
                // A cutout grows, a round part gets smaller.
                Seg::Circle { c, r } => {
                    let r = if l == outer { r - d * left } else { r + d * left };
                    if r <= 0.0 {
                        return Err(vanished());
                    }
                    Seg::Circle { c, r }
                }
            });
        }
        let k = moved.len();
        let meet: Vec<Option<[f64; 2]>> = (0..k).map(|i| cross(&moved[i], &moved[(i + 1) % k])).collect();
        for i in 0..k {
            let (from, to) = (meet[(i + k - 1) % k], meet[i]);
            let mut seg = moved[i];
            if let Seg::Line { a, b } | Seg::Arc { a, b, .. } = &mut seg {
                (*a, *b) = (from.unwrap_or(*a), to.unwrap_or(*b));
            }
            // Neighbours that meet beyond a short side turn it back to front, an arc then runs almost all around.
            let turned = match (&moved[i], &seg) {
                (Seg::Line { a, b }, Seg::Line { a: p, b: q }) => (b[0] - a[0]) * (q[0] - p[0]) + (b[1] - a[1]) * (q[1] - p[1]) < -1e-9,
                (old @ Seg::Arc { .. }, new) => (sweep(new) - sweep(old)).abs() > PI,
                _ => false,
            };
            if turned {
                return Err(vanished());
            }
            out.push(seg);
            // Sides that no longer meet (one line, different banding) get a step between them.
            if to.is_none() && k > 1 {
                let (a, b) = (ends(&seg).1, ends(&moved[(i + 1) % k]).0);
                if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-6 {
                    out.push(Seg::Line { a, b });
                }
            }
        }
    }
    Ok(out)
}

/// Where the end of `s` meets the start of `t`, both taken as whole lines and circles: the common point nearest to them.
pub(crate) fn cross(s: &Seg, t: &Seg) -> Option<[f64; 2]> {
    let (e, f) = (ends(s).1, ends(t).0);
    let on_line = |a: [f64; 2], b: [f64; 2], c: [f64; 2], r: f64| {
        let (d, w) = ([b[0] - a[0], b[1] - a[1]], [a[0] - c[0], a[1] - c[1]]);
        let (qa, qb) = (d[0] * d[0] + d[1] * d[1], d[0] * w[0] + d[1] * w[1]);
        let root = (qb * qb - qa * (w[0] * w[0] + w[1] * w[1] - r * r)).sqrt();
        [(-qb - root) / qa, (-qb + root) / qa].map(|u| [a[0] + d[0] * u, a[1] + d[1] * u])
    };
    let radius = |a: &[f64; 2], c: &[f64; 2]| (a[0] - c[0]).hypot(a[1] - c[1]);
    let points = match (s, t) {
        (Seg::Line { a, b }, Seg::Line { a: p, b: q }) => {
            let (d, g) = ([b[0] - a[0], b[1] - a[1]], [q[0] - p[0], q[1] - p[1]]);
            let det = d[0] * g[1] - d[1] * g[0];
            // Almost one line: the ends stay where they are.
            if det.abs() < 1e-6 * length(s) * length(t) {
                return None;
            }
            let u = ((p[0] - a[0]) * g[1] - (p[1] - a[1]) * g[0]) / det;
            [[a[0] + d[0] * u, a[1] + d[1] * u]; 2]
        }
        (Seg::Line { a, b }, Seg::Arc { a: p, c, .. }) | (Seg::Arc { a: p, c, .. }, Seg::Line { a, b }) => on_line(*a, *b, *c, radius(p, c)),
        (Seg::Arc { a, c, .. }, Seg::Arc { a: p, c: q, .. }) => {
            // Both circles hold the points of this line.
            let (r, h, g) = (radius(a, c), radius(p, q), [q[0] - c[0], q[1] - c[1]]);
            let dd = g[0] * g[0] + g[1] * g[1];
            let u = (dd + r * r - h * h) / (2.0 * dd);
            let m = [c[0] + g[0] * u, c[1] + g[1] * u];
            on_line(m, [m[0] - g[1], m[1] + g[0]], *c, r)
        }
        _ => return None,
    };
    let far = |p: &[f64; 2]| radius(p, &e) + radius(p, &f);
    points.into_iter().filter(|p| p[0].is_finite() && p[1].is_finite()).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Segment length, mm.
pub fn length(s: &Seg) -> f64 {
    match *s {
        Seg::Line { a, b } => (b[0] - a[0]).hypot(b[1] - a[1]),
        Seg::Arc { a, b, c, ccw } => {
            let ang = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]);
            let sweep = if ccw { ang(b) - ang(a) } else { ang(a) - ang(b) }.rem_euclid(TAU);
            (a[0] - c[0]).hypot(a[1] - c[1]) * if sweep < 1e-12 { TAU } else { sweep }
        }
        Seg::Circle { r, .. } => TAU * r,
    }
}

/// Segment start and end (for a circle — the same point on it).
pub fn ends(s: &Seg) -> ([f64; 2], [f64; 2]) {
    match *s {
        Seg::Line { a, b } | Seg::Arc { a, b, .. } => (a, b),
        Seg::Circle { c, r } => ([c[0] + r, c[1]], [c[0] + r, c[1]]),
    }
}

/// The smallest distance between two sets of contours.
pub fn gap(a: &[Seg], b: &[Seg]) -> f64 {
    let sides = |segs: &[Seg]| -> Vec<[[f64; 2]; 2]> {
        let one = |s: &Seg| {
            let mut p = tessellate(s, 0.01);
            p.push(if let Seg::Circle { .. } = s { p[0] } else { ends(s).1 });
            p.windows(2).map(|w| [w[0], w[1]]).collect::<Vec<_>>()
        };
        segs.iter().flat_map(one).collect()
    };
    let far = |q: [f64; 2], [a, b]: [[f64; 2]; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let u = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0.0, 1.0);
        (q[0] - a[0] - d[0] * u).hypot(q[1] - a[1] - d[1] * u)
    };
    let (a, b) = (sides(a), sides(b));
    let from = |x: &[[[f64; 2]; 2]], y: &[[[f64; 2]; 2]]| x.iter().flat_map(|s| y.iter().map(move |t| far(s[0], *t))).fold(f64::MAX, f64::min);
    from(&a, &b).min(from(&b, &a))
}

/// The segment moved by `d`.
pub fn moved(s: &Seg, d: [f64; 2]) -> Seg {
    let m = |p: [f64; 2]| [p[0] + d[0], p[1] + d[1]];
    match *s {
        Seg::Line { a, b } => Seg::Line { a: m(a), b: m(b) },
        Seg::Arc { a, b, c, ccw } => Seg::Arc { a: m(a), b: m(b), c: m(c), ccw },
        Seg::Circle { c, r } => Seg::Circle { c: m(c), r },
    }
}

/// The same segment traversed in reverse.
pub fn reversed(s: &Seg) -> Seg {
    match *s {
        Seg::Line { a, b } => Seg::Line { a: b, b: a },
        Seg::Arc { a, b, c, ccw } => Seg::Arc { a: b, b: a, c, ccw: !ccw },
        circle => circle,
    }
}

/// Closed contour: segment indices in traversal order and a "traversed in reverse" flag.
pub type Loop = Vec<(usize, bool)>;

/// Chains segments into closed contours by matching endpoints: Bazis stores segments
/// out of traversal order, some reversed. Error if a contour does not close.
pub fn loops(segs: &[Seg]) -> Result<Vec<Loop>, String> {
    const EPS: f64 = 1e-3;
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).abs() < EPS && (p[1] - q[1]).abs() < EPS;
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    while let Some(first) = used.iter().position(|u| !u) {
        used[first] = true;
        let mut lp = vec![(first, false)];
        let (start, mut end) = ends(&segs[first]);
        while !near(start, end) {
            let next = (0..segs.len()).filter(|&i| !used[i]).find_map(|i| {
                let (a, b) = ends(&segs[i]);
                if near(a, end) {
                    Some((i, false))
                } else if near(b, end) {
                    Some((i, true))
                } else {
                    None
                }
            });
            let Some((i, rev)) = next else {
                return Err(format!("the contour is not closed: nothing continues from point {end:?}"));
            };
            used[i] = true;
            lp.push((i, rev));
            let (a, b) = ends(&segs[i]);
            end = if rev { a } else { b };
        }
        out.push(lp);
    }
    Ok(out)
}

/// Segment points from start to end (end excluded); arcs as chords with deviation at most `tol`.
pub fn tessellate(s: &Seg, tol: f64) -> Vec<[f64; 2]> {
    let steps = |r: f64, sweep: f64| -> usize {
        if r <= tol {
            return 1;
        }
        ((sweep / (2.0 * (1.0 - tol / r).acos())).ceil() as usize).clamp(1, 512)
    };
    match *s {
        Seg::Line { a, .. } => vec![a],
        Seg::Arc { a, b, c, ccw } => {
            let r = (a[0] - c[0]).hypot(a[1] - c[1]);
            let ang = |p: [f64; 2]| (p[1] - c[1]).atan2(p[0] - c[0]);
            let a0 = ang(a);
            let sweep = if ccw { ang(b) - a0 } else { a0 - ang(b) }.rem_euclid(TAU);
            let sweep = if sweep < 1e-12 { TAU } else { sweep };
            let n = steps(r, sweep);
            let sign = if ccw { 1.0 } else { -1.0 };
            (0..n)
                .map(|i| {
                    let t = a0 + sign * sweep * i as f64 / n as f64;
                    if i == 0 { a } else { [c[0] + r * t.cos(), c[1] + r * t.sin()] }
                })
                .collect()
        }
        Seg::Circle { c, r } => {
            let n = steps(r, TAU);
            (0..n).map(|i| {
                let t = TAU * i as f64 / n as f64;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            }).collect()
        }
    }
}

/// The closed contours as polygons.
fn rings(segs: &[Seg]) -> Result<Vec<Vec<[f64; 2]>>, String> {
    let ring = |lp: Loop| lp.into_iter().flat_map(|(i, rev)| tessellate(&if rev { reversed(&segs[i]) } else { segs[i] }, 0.05)).collect();
    Ok(loops(segs)?.into_iter().map(ring).collect())
}

fn area(p: &[[f64; 2]]) -> f64 {
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0
}

fn inside(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut c = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            c = !c;
        }
    }
    c
}

#[cfg(test)]
pub(crate) fn enclosed(ring: &[Seg]) -> f64 {
    rings(ring).unwrap().iter().map(|r| area(r).abs()).sum()
}

/// Whether a point is inside a single closed contour.
pub fn holds(ring: &[Seg], p: [f64; 2]) -> bool {
    rings(ring).is_ok_and(|r| r.iter().any(|r| inside(p, r)))
}

/// The contour with one more cutout; `None` if it does not fit: over the edge, across another cutout, in or around one.
pub fn with_cutout(segs: &[Seg], cutout: &[Seg]) -> Option<Vec<Seg>> {
    let all = [segs, cutout].concat();
    validate(&all).ok()?;
    // Around the whole part it would pass for its outline.
    let ((lo, hi), (cut_lo, cut_hi)) = (bounds(segs)?, bounds(cutout)?);
    if (0..2).any(|k| cut_lo[k] <= lo[k] || cut_hi[k] >= hi[k]) {
        return None;
    }
    let (old, new) = (rings(segs).ok()?, rings(cutout).ok()?.pop()?);
    let middle = |r: &[[f64; 2]]| std::array::from_fn(|k| r.iter().map(|p| p[k]).sum::<f64>() / r.len() as f64);
    let outer = (0..old.len()).max_by(|&a, &b| area(&old[a]).abs().total_cmp(&area(&old[b]).abs()))?;
    let nested = |r: &[[f64; 2]]| inside(middle(&new), r) || inside(middle(r), &new);
    (!old.iter().enumerate().any(|(i, r)| i != outer && nested(r))).then_some(all)
}

/// Contour check, as on "Finish editing" in Bazis: all contours are closed, none
/// intersects itself or another, cutouts lie inside the outer contour.
pub fn validate(segs: &[Seg]) -> Result<(), String> {
    if segs.is_empty() {
        return Err("the contour is empty".into());
    }
    let rings = rings(segs)?;
    if rings.iter().any(|r| r.len() < 3 || area(r).abs() < 1e-6) {
        return Err("the contour is degenerate: zero area".into());
    }
    // Edges of all contours: (contour, index, start, end).
    let edges: Vec<(usize, usize, [f64; 2], [f64; 2])> = rings.iter().enumerate().flat_map(|(r, pts)| (0..pts.len()).map(move |i| (r, i, pts[i], pts[(i + 1) % pts.len()]))).collect();
    let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    for (x, &(ra, ia, a0, a1)) in edges.iter().enumerate() {
        for &(rb, ib, b0, b1) in &edges[x + 1..] {
            let n = rings[ra].len();
            // Adjacent edges of one contour touch at endpoints — that is not an intersection.
            if ra == rb && (ia + 1) % n == ib || ra == rb && (ib + 1) % n == ia {
                continue;
            }
            let (d1, d2, d3, d4) = (o(b0, b1, a0), o(b0, b1, a1), o(a0, a1, b0), o(a0, a1, b1));
            if d1 * d2 < -1e-9 && d3 * d4 < -1e-9 {
                return Err(format!("the contour crosses itself near ({:.1}, {:.1})", a0[0], a0[1]));
            }
        }
    }
    let outer = (0..rings.len()).max_by(|&a, &b| area(&rings[a]).abs().total_cmp(&area(&rings[b]).abs())).unwrap_or(0);
    for (i, r) in rings.iter().enumerate() {
        if i != outer && !inside(r[0], &rings[outer]) {
            return Err(format!("the cut-out at ({:.1}, {:.1}) lies outside the panel", r[0][0], r[0][1]));
        }
    }
    Ok(())
}

/// Bounding box [min, max] of the contour, accounting for arc bulge.
pub fn bounds(segs: &[Seg]) -> Option<([f64; 2], [f64; 2])> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut add = |p: [f64; 2]| {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    };
    for s in segs {
        match *s {
            Seg::Line { a, b } => {
                add(a);
                add(b);
            }
            Seg::Arc { a, b, c, ccw } => {
                add(a);
                add(b);
                let r = (a[0] - c[0]).hypot(a[1] - c[1]);
                let (s, e) = if ccw { (a, b) } else { (b, a) };
                let a0 = (s[1] - c[1]).atan2(s[0] - c[0]);
                let sweep = ((e[1] - c[1]).atan2(e[0] - c[0]) - a0).rem_euclid(TAU);
                for q in 0..4 {
                    let ang = q as f64 * TAU / 4.0;
                    if (ang - a0).rem_euclid(TAU) <= sweep {
                        add([c[0] + r * ang.cos(), c[1] + r * ang.sin()]);
                    }
                }
            }
            Seg::Circle { c, r } => {
                add([c[0] - r, c[1] - r]);
                add([c[0] + r, c[1] + r]);
            }
        }
    }
    lo[0].is_finite().then_some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_bounds_follow_direction() {
        // Half circle r=1 from (1,0) to (-1,0): counterclockwise goes over the top.
        let up = Seg::Arc { a: [1.0, 0.0], b: [-1.0, 0.0], c: [0.0, 0.0], ccw: true };
        let down = Seg::Arc { a: [1.0, 0.0], b: [-1.0, 0.0], c: [0.0, 0.0], ccw: false };
        let (lo, hi) = bounds(&[up]).unwrap();
        assert!((hi[1] - 1.0).abs() < 1e-9 && lo[1].abs() < 1e-9);
        let (lo, hi) = bounds(&[down]).unwrap();
        assert!((lo[1] + 1.0).abs() < 1e-9 && hi[1].abs() < 1e-9);
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse(&[1, 0, 0, 0, 0x99]), None);
        assert_eq!(parse(&[1, 0, 0]), None);
    }

    #[test]
    fn loops_join_unordered_and_reversed_segments() {
        // Rectangle 10×5: segments shuffled, two reversed; plus a separate circular cutout.
        let segs = [
            Seg::Line { a: [0.0, 0.0], b: [10.0, 0.0] },
            Seg::Line { a: [0.0, 5.0], b: [0.0, 0.0] },
            Seg::Line { a: [10.0, 5.0], b: [10.0, 0.0] },
            Seg::Circle { c: [5.0, 2.5], r: 1.0 },
            Seg::Arc { a: [0.0, 5.0], b: [10.0, 5.0], c: [5.0, 5.0], ccw: true },
        ];
        let l = loops(&segs).unwrap();
        assert_eq!(l, vec![vec![(0, false), (2, true), (4, true), (1, false)], vec![(3, false)]]);
        assert_eq!(reversed(&segs[4]), Seg::Arc { a: [10.0, 5.0], b: [0.0, 5.0], c: [5.0, 5.0], ccw: false });
        assert!(loops(&segs[..2]).is_err());
    }

    #[test]
    fn inset_moves_banded_sides_only() {
        let line = |a, b| Seg::Line { a, b };
        let flat = |s: &[Seg]| s.iter().flat_map(|s| [ends(s).0, ends(s).1].concat()).collect::<Vec<f64>>();
        let near = |a: &[Seg], b: &[Seg]| a.len() == b.len() && flat(a).iter().zip(flat(b)).all(|(x, y)| (x - y).abs() < 1e-6);
        // A cut corner: the slanted side keeps its line, the neighbours are cut where they meet it.
        let segs = [line([0.0, 0.0], [50.0, 0.0]), line([50.0, 0.0], [50.0, 20.0]), line([50.0, 20.0], [40.0, 30.0]), line([40.0, 30.0], [0.0, 30.0]), line([0.0, 30.0], [0.0, 0.0])];
        let got = inset(&segs, &[0.0, 1.0, 0.0, 2.0, 0.0]).unwrap();
        assert!(near(&got, &[line([0.0, 0.0], [49.0, 0.0]), line([49.0, 0.0], [49.0, 21.0]), line([49.0, 21.0], [42.0, 28.0]), line([42.0, 28.0], [0.0, 28.0]), line([0.0, 28.0], [0.0, 0.0])]), "{got:?}");
        // The same clockwise.
        let back: Vec<Seg> = segs.iter().rev().map(reversed).collect();
        let (lo, hi) = bounds(&inset(&back, &[0.0, 2.0, 0.0, 1.0, 0.0]).unwrap()).unwrap();
        assert!((lo[0], lo[1]) == (0.0, 0.0) && (hi[0] - 49.0).abs() < 1e-9 && (hi[1] - 28.0).abs() < 1e-9);
        // A rounded corner: only the top is banded, it meets the arc lower; all banded — the radius is smaller.
        let round = [line([0.0, 0.0], [50.0, 0.0]), line([50.0, 0.0], [50.0, 20.0]), Seg::Arc { a: [50.0, 20.0], b: [40.0, 30.0], c: [40.0, 20.0], ccw: true }, line([40.0, 30.0], [0.0, 30.0]), line([0.0, 30.0], [0.0, 0.0])];
        let Seg::Arc { b, .. } = inset(&round, &[0.0, 0.0, 0.0, 2.0, 0.0]).unwrap()[2] else { panic!("an arc") };
        assert!((b[0] - 46.0).abs() < 1e-9 && (b[1] - 28.0).abs() < 1e-9, "{b:?}");
        let all = inset(&round, &[1.0; 5]).unwrap();
        assert!((ends(&all[2]).0[0] - 49.0).abs() < 1e-5 && loops(&all).unwrap().len() == 1);
        // Two halves of one side with different banding get a step, a cutout grows.
        let halves = [line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [50.0, 0.0]), line([50.0, 0.0], [50.0, 30.0]), line([50.0, 30.0], [0.0, 30.0]), line([0.0, 30.0], [0.0, 0.0]), Seg::Circle { c: [25.0, 15.0], r: 5.0 }];
        let got = inset(&halves, &[2.0, 0.0, 0.0, 0.0, 0.0, 1.0]).unwrap();
        assert_eq!((got.len(), got[1], got[6]), (7, line([20.0, 2.0], [20.0, 0.0]), Seg::Circle { c: [25.0, 15.0], r: 6.0 }));
        // Outwards: a small radius grows, that is no loss.
        let small = [line([0.0, 0.0], [50.0, 0.0]), line([50.0, 0.0], [50.0, 29.0]), Seg::Arc { a: [50.0, 29.0], b: [49.0, 30.0], c: [49.0, 29.0], ccw: true }, line([49.0, 30.0], [0.0, 30.0]), line([0.0, 30.0], [0.0, 0.0])];
        assert!(inset(&small, &[-2.5; 5]).is_ok());
        // A corner cut by 1 mm between sides with 2 mm banding.
        let tiny = [line([0.0, 0.0], [50.0, 0.0]), line([50.0, 0.0], [50.0, 29.0]), line([50.0, 29.0], [49.0, 30.0]), line([49.0, 30.0], [0.0, 30.0]), line([0.0, 30.0], [0.0, 0.0])];
        assert!(inset(&tiny, &[0.0, 2.0, 0.0, 2.0, 0.0]).is_err());
        let tiny = [tiny[0], tiny[1], Seg::Arc { a: [50.0, 29.0], b: [49.0, 30.0], c: [49.0, 29.0], ccw: true }, tiny[3], tiny[4]];
        assert!(inset(&tiny, &[0.0, 0.5, 0.0, 0.9, 0.0]).is_err());
        assert!(inset(&[Seg::Circle { c: [0.0, 0.0], r: 1.0 }], &[2.0]).is_err());
    }

    #[test]
    fn validate_catches_bad_contours() {
        let rect = |w: f64, h: f64, x: f64, y: f64| -> Vec<Seg> {
            let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
            (0..4).map(|i| Seg::Line { a: p[i], b: p[(i + 1) % 4] }).collect()
        };
        validate(&rect(100.0, 50.0, 0.0, 0.0)).unwrap();
        let mut with_hole = rect(100.0, 50.0, 0.0, 0.0);
        with_hole.push(Seg::Circle { c: [50.0, 25.0], r: 10.0 });
        validate(&with_hole).unwrap();
        let mut outside = rect(100.0, 50.0, 0.0, 0.0);
        outside.push(Seg::Circle { c: [500.0, 25.0], r: 10.0 });
        assert!(validate(&outside).unwrap_err().contains("outside"));
        // "Bow tie": self-intersection.
        let bow = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 6.0]];
        let bow: Vec<Seg> = (0..4).map(|i| Seg::Line { a: bow[i], b: bow[(i + 1) % 4] }).collect();
        assert!(validate(&bow).unwrap_err().contains("crosses itself"));
        assert!(validate(&rect(100.0, 50.0, 0.0, 0.0)[..3]).is_err(), "not closed");
    }
}

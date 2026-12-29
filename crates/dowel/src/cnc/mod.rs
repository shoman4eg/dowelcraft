//! Programs for CNC drilling and nesting machines, one or two per part: Biesse (BPP, CIX), IMA (FMC), HolzHer (HOP), Homag
//! woodWOP (MPR), TpaCAD (TCN) and DXF. The rules are those of BAZIS-CNC, checked against ready programs for the same Bazis
//! model (`reference/cnc/al-11-2`).
//!
//! How a part lies on the machine: the blank before edge banding (`banded` — the finished part), its longer side along X.
//! Program 1 has the panel's front face up, program 2 — the back one, X runs from the other end. A program is written for a face
//! that has work; holes in the ends, through holes and the outline go with face 1 if it has work, otherwise with face 2.
//! What a format or this module cannot do is never dropped silently: it is listed in `PartPrograms::notes`.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::contour::{self, Seg};
use crate::i18n::t;
use crate::job::Job;
use crate::panel::{Edge, Groove, Hole, Milling, Panel, RectSide, material_name};

mod bpp;
mod cix;
mod dxf;
mod fmc;
mod hop;
mod mpr;
mod tcn;

const EPS: f64 = 0.01;
/// Marks for screws up to this diameter are made by hand, not on the machine.
const MARK: f64 = 2.0;
/// The cutter contours are made for (declared in BPP, set on the machine in the others).
const CUTTER: f64 = 10.0;
/// Blind by nature from this diameter: hinge cups and cam locks.
const CUP: f64 = 15.0;

/// A machine's program format. A new one is a file here with its `FORMAT` and a line in `FORMATS`: the window, the command line
/// and MCP take the list from there.
pub struct Format {
    /// File ending, also its name in commands and settings.
    pub ext: &'static str,
    /// Whose machine it is for.
    pub label: &'static str,
    write: fn(&mut String, &Program, &str) -> fmt::Result,
    grooves: Grooves,
    /// Mills the outline of a shaped part.
    outline: bool,
    /// Mills pockets of any shape.
    pockets: bool,
    /// Files in the Windows Cyrillic encoding instead of UTF-8.
    windows: bool,
}

/// What a format keeps of a groove.
#[derive(Clone, Copy, PartialEq)]
enum Grooves {
    No,
    /// The middle line: the width comes from the tool.
    Line,
    /// The same, only along X.
    LineAlong,
    /// Drawn with its width.
    Full,
}

pub static FORMATS: [&Format; 7] = [&mpr::FORMAT, &bpp::FORMAT, &cix::FORMAT, &fmc::FORMAT, &hop::FORMAT, &tcn::FORMAT, &dxf::FORMAT];

/// Formats by their names ("mpr", "BPP"); all of them if none is named.
pub fn formats<S: AsRef<str>>(names: &[S]) -> Result<Vec<&'static Format>, String> {
    if names.is_empty() {
        return Ok(FORMATS.to_vec());
    }
    let find = |n: &S| FORMATS.into_iter().find(|f| f.ext.eq_ignore_ascii_case(n.as_ref().trim())).ok_or_else(|| format!("unknown CNC format “{}”, there are: {}", n.as_ref(), FORMATS.map(|f| f.ext).join(", ")));
    names.iter().map(find).collect()
}

/// End of the part a horizontal hole enters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Y = 0, drilled towards +Y.
    Front,
    /// X = length.
    Right,
    /// Y = width.
    Back,
    /// X = 0.
    Left,
}

impl End {
    /// Where a hole enters and which way it goes.
    fn entry(self, at: f64, [l, b, _]: [f64; 3]) -> ([f64; 2], [f64; 2]) {
        match self {
            End::Left => ([0.0, at], [1.0, 0.0]),
            End::Right => ([l, at], [-1.0, 0.0]),
            End::Front => ([at, 0.0], [0.0, 1.0]),
            End::Back => ([at, b], [0.0, -1.0]),
        }
    }
}

/// Coordinates from the lower left corner of the part as it lies on the machine; Z from the bottom.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// A through hole is as deep as the part is thick.
    Face { x: f64, y: f64, dia: f64, depth: f64, through: bool },
    /// `at` runs along the end: Y on the left and right ones, X on the front and back.
    Edge { end: End, at: f64, z: f64, dia: f64, depth: f64 },
    /// By the middle of the groove.
    Groove { a: [f64; 2], b: [f64; 2], width: f64, depth: f64 },
    /// The outline of a shaped part or (`inside`) of its cutout, cut through; from the middle of the longest side back to it.
    /// The outline runs counterclockwise, a cutout clockwise: the cutter is always on the right.
    Outline { path: Vec<[f64; 2]>, inside: bool },
    /// A blind pocket: its closed contour, all inside is taken out.
    Pocket { contour: Vec<[f64; 2]>, depth: f64 },
}

impl Op {
    /// Tool path of a groove or an outline and its depth.
    fn path(&self, thickness: f64) -> Option<(Vec<[f64; 2]>, f64)> {
        match self {
            Op::Groove { a, b, depth, .. } => Some((vec![*a, *b], *depth)),
            Op::Outline { path, .. } => Some((path.clone(), thickness)),
            Op::Pocket { contour, depth } => Some((contour.clone(), *depth)),
            _ => None,
        }
    }
}

/// One program: a part on the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// The face on top: 1 — front, 2 — back.
    pub face: u8,
    /// Length, width, thickness.
    pub size: [f64; 3],
    pub ops: Vec<Op>,
    /// Contour as it lies on the table (for DXF).
    pub segs: Vec<Seg>,
}

/// Programs of one kind of part.
#[derive(Clone, Debug)]
pub struct PartPrograms {
    pub pos: String,
    pub designation: String,
    pub name: String,
    pub material: String,
    pub count: usize,
    /// Edge banding thickness on the left, right, front and back ends, as the part lies for its first program.
    pub edges: [f64; 4],
    /// Without marks.
    pub holes: usize,
    /// One or two, by the face on top.
    pub programs: Vec<Program>,
    /// What is not in the programs (in English; translate on output).
    pub notes: Vec<String>,
}

/// Coordinates in a program are to a ten-thousandth of a mm: equal parts then have equal programs.
fn round(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

/// Number with up to 2 decimals.
fn n(v: f64) -> String {
    digits(v, 2)
}

fn digits(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// How a panel is laid: `up` — its front face (Z = thickness) is on top.
struct Lay<'a> {
    p: &'a Panel,
    /// Contour Y goes along the machine's X.
    swap: bool,
    flip: [bool; 2],
    up: bool,
    /// How much of the contour is missing at the machine: left, right, bottom, top (negative — the part is larger there).
    trim: [f64; 4],
    banded: bool,
}

const SIDES: [RectSide; 4] = [RectSide::Left, RectSide::Right, RectSide::Bottom, RectSide::Top];

/// How much of the contour is missing under a banding: the blank is without it, the finished part has the one outside too.
fn missing(e: &Edge, banded: bool) -> f64 {
    if !banded {
        e.trim()
    } else if e.clip {
        0.0
    } else {
        -e.thickness
    }
}

impl Lay<'_> {
    fn new(p: &Panel, up: bool, banded: bool) -> Lay<'_> {
        let trim = SIDES.map(|s| p.side_max(s, |e| missing(e, banded)));
        let swap = p.size.1 - trim[2] - trim[3] > p.size.0 - trim[0] - trim[1] + EPS;
        // A part laid across is turned one way or the other: with the grain along X a banded left
        // side goes to the far end, Y = width.
        let across = swap && p.along_y() && p.side_max(RectSide::Left, |e| e.thickness) > 0.0;
        // The back face is up after a turn over the short end.
        Lay { p, swap, flip: [(swap && !across) != !up, across], up, trim, banded }
    }

    fn size(&self) -> [f64; 3] {
        let [l, r, b, t] = self.trim;
        let (x, y) = (self.p.size.0 - l - r, self.p.size.1 - b - t);
        (if self.swap { [y, x, self.p.thickness] } else { [x, y, self.p.thickness] }).map(round)
    }

    /// A value of the edge banding by the ends of the laid part: left, right, front, back.
    fn ends(&self, value: impl Fn(&Edge) -> f64) -> [f64; 4] {
        let [l, r, b, t] = SIDES.map(|s| self.p.side_max(s, &value));
        let ([mut x0, mut x1], [mut y0, mut y1]) = if self.swap { ([b, t], [l, r]) } else { ([l, r], [b, t]) };
        if self.flip[0] {
            (x0, x1) = (x1, x0);
        }
        if self.flip[1] {
            (y0, y1) = (y1, y0);
        }
        [x0, x1, y0, y1]
    }

    fn point(&self, p: [f64; 2]) -> [f64; 2] {
        let p = [p[0] - self.trim[0], p[1] - self.trim[2]];
        let q = if self.swap { [p[1], p[0]] } else { p };
        let size = self.size();
        std::array::from_fn(|k| round(if self.flip[k] { size[k] - q[k] } else { q[k] }))
    }

    fn dir(&self, d: [f64; 3]) -> [f64; 3] {
        let q = if self.swap { [d[1], d[0]] } else { [d[0], d[1]] };
        let s = |k: usize| if self.flip[k] { -q[k] } else { q[k] };
        [s(0), s(1), if self.up { d[2] } else { -d[2] }]
    }

    /// The contour as laid; laying a face down mirrors it, so arcs change direction.
    fn segs(&self) -> Result<Vec<Seg>, String> {
        let segs = self.p.contour_without(|e| missing(e, self.banded))?;
        Ok(self.lay(segs))
    }

    fn lay(&self, segs: Vec<Seg>) -> Vec<Seg> {
        let mirrored = self.swap ^ self.flip[0] ^ self.flip[1];
        segs.into_iter()
            .map(|s| match s {
                Seg::Line { a, b } => Seg::Line { a: self.point(a), b: self.point(b) },
                Seg::Arc { a, b, c, ccw } => Seg::Arc { a: self.point(a), b: self.point(b), c: self.point(c), ccw: ccw != mirrored },
                Seg::Circle { c, r } => Seg::Circle { c: self.point(c), r: round(r) },
            })
            .collect()
    }
}

/// What is milled along the contour: cutouts first, then the outline if the part is not a plain rectangle. The material is on
/// the left of a path, the cutter on the right. Arcs become chords 0.01 mm deep: every format knows straight lines.
fn milling(segs: &[Seg], size: [f64; 3], notes: &mut BTreeSet<String>) -> Vec<Op> {
    let Ok(loops) = contour::loops(segs) else {
        notes.insert(t("the contour is not closed and is not milled"));
        return Vec::new();
    };
    let area = |pts: &[[f64; 2]]| (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>();
    let chords = |segs: &[Seg]| segs.iter().flat_map(|s| contour::tessellate(s, EPS)).collect::<Vec<_>>();
    let mut loops: Vec<(f64, Vec<Seg>)> = loops
        .iter()
        .map(|lp| lp.iter().map(|&(i, back)| if back { contour::reversed(&segs[i]) } else { segs[i] }).collect::<Vec<_>>())
        .map(|lp| (area(&chords(&lp)), lp))
        .collect();
    // The outline is the largest and goes last: the part is still held while its cutouts are made.
    loops.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
    let last = loops.len().saturating_sub(1);
    let mut out = Vec::new();
    for (k, (area, mut lp)) in loops.into_iter().enumerate() {
        let inside = k < last;
        if (area < 0.0) != inside {
            lp.reverse();
            lp = lp.iter().map(contour::reversed).collect();
        }
        match path(&lp, inside, size, notes) {
            Ok(path) => out.extend(path.map(|path| Op::Outline { path, inside })),
            Err(TooTight) => {
                notes.insert(t(format!("a cutout or an inner corner is too tight for a cutter ⌀{CUTTER} mm: not milled")));
            }
        }
    }
    out
}

/// The cutter cannot follow a contour.
struct TooTight;

/// The cutter goes along the whole path on its right touching no other side.
fn fits(pts: &[[f64; 2]]) -> bool {
    let (r, k) = (CUTTER / 2.0, pts.len());
    let away = |c: [f64; 2], j: usize| {
        let (a, b) = (pts[j], pts[(j + 1) % k]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let u = (((c[0] - a[0]) * d[0] + (c[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
        (c[0] - a[0] - d[0] * u).hypot(c[1] - a[1] - d[1] * u) >= r - 0.05
    };
    (0..k).all(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % k]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        let steps = (len.ceil() as usize).max(1);
        let centers: Vec<[f64; 2]> = (0..=steps).map(|s| s as f64 / steps as f64).map(|u| [a[0] + d[0] * u + d[1] / len * r, a[1] + d[1] * u - d[0] / len * r]).collect();
        let next = [(i + 1) % k, (i + k - 1) % k];
        // In a corner the neighbour is in the way, but not along the whole side.
        centers.iter().any(|c| next.iter().all(|&j| away(*c, j))) && centers.iter().all(|c| (0..k).filter(|j| *j != i && !next.contains(j)).all(|j| away(*c, j)))
    })
}

/// Tool path along a closed contour, from the middle of its longest side; none for a rectangle as large as the part.
fn path(lp: &[Seg], inside: bool, size: [f64; 3], notes: &mut BTreeSet<String>) -> Result<Option<Vec<[f64; 2]>>, TooTight> {
    let tight = |r: f64| r < CUTTER / 2.0 - EPS;
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for (i, s) in lp.iter().enumerate() {
        match *s {
            // The cutter goes inside this arc. A rounding smaller than the cutter becomes a corner: the cutter rounds it itself.
            Seg::Arc { a, b, c, ccw: false } if tight((a[0] - c[0]).hypot(a[1] - c[1])) => {
                let r = (a[0] - c[0]).hypot(a[1] - c[1]);
                let (from, to) = (&lp[(i + lp.len() - 1) % lp.len()], &lp[(i + 1) % lp.len()]);
                let corner = if let (Seg::Line { .. }, Seg::Line { .. }) = (from, to) { contour::cross(from, to) } else { None };
                let near = |p: &[f64; 2]| [a, b].iter().all(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 1.5 * r);
                let corner = corner.filter(near).ok_or(TooTight)?;
                notes.insert(t(format!("inner corners of radius {} mm are rounded by the cutter", n(r))));
                pts.push(corner);
            }
            _ => pts.extend(contour::tessellate(s, EPS)),
        }
    }
    // A circle has no direction of its own, its chords always run counterclockwise.
    if inside && matches!(lp, [Seg::Circle { .. }]) {
        pts.reverse();
    }
    // A round cutout as wide as the cutter leaves it no path.
    if inside && matches!(lp, [Seg::Circle { r, .. }] if *r <= CUTTER / 2.0 + 0.05) {
        return Err(TooTight);
    }
    let dist = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    pts.dedup_by(|a, b| dist(*a, *b) < EPS);
    // Points in the middle of a straight side are not corners.
    let k = pts.len();
    let height = |i: usize| {
        let (a, b, c) = (pts[(i + k - 1) % k], pts[i], pts[(i + 1) % k]);
        ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / dist(a, c).max(1e-9)
    };
    let pts: Vec<[f64; 2]> = (0..k).filter(|&i| height(i) > 1e-3).map(|i| pts[i]).collect();
    let on_box = |p: &[f64; 2]| (0..2).all(|k| p[k].abs() < EPS || (p[k] - size[k]).abs() < EPS);
    if !inside && pts.len() == 4 && pts.iter().all(on_box) {
        return Ok(None);
    }
    if pts.len() < 3 || !fits(&pts) {
        return Err(TooTight);
    }
    let k = pts.len();
    let len = |i: usize| dist(pts[i], pts[(i + 1) % k]);
    let longest = (0..k).fold(0, |best, i| if len(i) > len(best) + EPS { i } else { best });
    let (a, b) = (pts[longest], pts[(longest + 1) % k]);
    let start = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    Ok(Some(std::iter::once(start).chain((1..=k).map(|i| pts[(longest + i) % k])).chain([start]).collect()))
}

fn vertical(d: [f64; 3]) -> bool {
    d[2].abs() > 1.0 - 1e-6
}

/// A mark for a screw in a face: not machine work.
fn mark(h: &Hole) -> bool {
    vertical(h.dir) && h.diameter <= MARK + EPS
}

/// Programs of a part: faces, drilling, grooves, outline.
fn part(p: &Panel, banded: bool) -> (Vec<Program>, Vec<String>) {
    let mut notes = BTreeSet::new();
    let through = |h: &Hole| vertical(h.dir) && h.depth >= p.thickness - EPS;
    let deep_cup = |h: &Hole| through(h) && h.diameter >= CUP;
    if p.holes.iter().any(deep_cup) {
        notes.insert(t("a cup is as deep as the part is thick: not drilled, or it would come out on the other face"));
    }
    if p.holes.iter().any(mark) {
        notes.insert(t("marks up to 2 mm wide are not drilled"));
    }
    let holes: Vec<&Hole> = p.holes.iter().filter(|h| !mark(h) && !deep_cup(h)).collect();
    let uneven = |side: RectSide| {
        let mut parts = (0..p.segs.len()).filter(|&i| p.rect_side(i) == Some(side)).map(|i| p.segment_max(i, |e| missing(e, banded)));
        parts.next().is_some_and(|first| parts.any(|v| (v - first).abs() > EPS))
    };
    if SIDES.into_iter().any(uneven) {
        notes.insert(t("a side has different edge banding along it: the whole side is counted by the thickest one"));
    }
    // A blind pocket is milled, deep to the front if its depth is negative; the rest is not.
    let blind = |m: &Milling| m.path.is_empty() && m.depth.abs() < p.thickness - EPS && contour::loops(&m.profile).is_ok_and(|l| l.len() == 1);
    let pockets: Vec<&Milling> = p.millings.iter().filter(|m| blind(m)).collect();
    if pockets.len() < p.millings.len() {
        let names: BTreeSet<String> = p.millings.iter().filter(|m| !blind(m)).map(|m| m.label()).collect();
        notes.insert(t(format!("milling that is not in the programs: {}", names.into_iter().collect::<Vec<_>>().join("; "))));
    }
    // A groove and the face it is open to: front or back.
    let mut grooves: Vec<(&Groove, [f64; 2], bool)> = Vec::new();
    for g in &p.grooves {
        let z = g.z.map(|z| z.clamp(0.0, p.thickness));
        let (front, back) = ((z[1] - p.thickness).abs() < EPS, z[0].abs() < EPS);
        if front == back {
            notes.insert(t("a groove that is not open to one face is not milled"));
        } else {
            grooves.push((g, z, front));
        }
    }
    let work = |front: bool| holes.iter().any(|h| vertical(h.dir) && !through(h) && (h.dir[2] < 0.0) == front) || grooves.iter().any(|g| g.2 == front) || pockets.iter().any(|m| (m.depth < 0.0) == front);
    let main = work(true) || !work(false);
    let mut programs = Vec::new();
    for up in [true, false].into_iter().filter(|&up| up == main || work(up)) {
        let lay = Lay::new(p, up, banded);
        let (size, missing) = (lay.size(), lay.ends(|e| missing(e, banded)));
        let (mut face, mut edge) = (Vec::new(), Vec::new());
        for h in &holes {
            let (dia, deep) = (round(h.diameter), round(h.depth));
            let ([x, y], d) = (lay.point([h.pos[0], h.pos[1]]), lay.dir(h.dir));
            if vertical(h.dir) {
                let thru = through(h);
                let here = if thru { up == main } else { d[2] < 0.0 };
                if here {
                    face.push(Op::Face { x, y, dia, depth: if thru { size[2] } else { deep }, through: thru });
                }
            } else if up == main {
                let z = round(if lay.up { h.pos[2] } else { p.thickness - h.pos[2] });
                let ends = [(End::Front, y, d[1], x), (End::Right, size[0] - x, -d[0], y), (End::Back, size[1] - y, -d[1], x), (End::Left, x, d[0], y)];
                let end = ends.into_iter().find_map(|(end, off, along, at)| {
                    let missing = missing[match end {
                        End::Left => 0,
                        End::Right => 1,
                        End::Front => 2,
                        End::Back => 3,
                    }];
                    // The hole starts on the contour, which is `missing` away from the end at the machine.
                    (along > 1.0 - 1e-6 && (off + missing).abs() < 0.1).then_some((end, at, missing))
                });
                match end {
                    Some((end, at, missing)) => {
                        // BAZIS-CNC drills deeper by the banding, not shallower.
                        let depth = round(deep + missing.abs());
                        let along = size[usize::from(matches!(end, End::Front | End::Back))];
                        if depth >= along || z < dia / 2.0 || z > size[2] - dia / 2.0 {
                            notes.insert(t("a hole in an end comes out of the part: check it"));
                        }
                        edge.push(Op::Edge { end, at, z, dia, depth });
                    }
                    None => {
                        notes.insert(t("holes at an angle or inside a cutout are not drilled"));
                    }
                }
            }
        }
        // Row by row, the ends one after another.
        let key = |o: &Op| match *o {
            Op::Face { x, y, .. } => (0, y, x),
            Op::Edge { end, at, .. } => (end as u8 + 1, at, 0.0),
            _ => (0, 0.0, 0.0),
        };
        let order = |a: &Op, b: &Op| {
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
        };
        face.sort_by(order);
        edge.sort_by(order);
        face.dedup();
        edge.dedup();
        let mut milled = Vec::new();
        for &(g, z, _) in grooves.iter().filter(|g| g.2 == up) {
            // From the edge of the path to the middle of the groove.
            let [a, b] = g.path;
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < EPS {
                continue;
            }
            let (off, left) = ((g.across[0] + g.across[1]) / 2.0, [-(b[1] - a[1]) / len, (b[0] - a[0]) / len]);
            let mid = |q: [f64; 2]| lay.point([q[0] + left[0] * off, q[1] + left[1] * off]);
            // Always away from the zero corner.
            let (mut a, mut b) = (mid(a), mid(b));
            if (a[0], a[1]) > (b[0], b[1]) {
                (a, b) = (b, a);
            }
            milled.push(Op::Groove { a, b, width: round((g.across[1] - g.across[0]).abs()), depth: round(z[1] - z[0]) });
        }
        for m in pockets.iter().filter(|m| (m.depth < 0.0) == up) {
            let segs = lay.lay(m.profile.clone());
            let order = contour::loops(&segs).unwrap_or_default().into_iter().flatten();
            let mut contour: Vec<[f64; 2]> = order.flat_map(|(i, back)| contour::tessellate(&if back { contour::reversed(&segs[i]) } else { segs[i] }, EPS)).collect();
            contour.extend(contour.first().copied());
            milled.push(Op::Pocket { contour, depth: round(m.depth.abs()) });
        }
        let segs = lay.segs().unwrap_or_else(|e| {
            notes.insert(t(e));
            Vec::new()
        });
        let shape = if up == main { milling(&segs, size, &mut notes) } else { Vec::new() };
        let ops = face.into_iter().chain(shape).chain(edge).chain(milled).collect();
        programs.push(Program { face: if up { 1 } else { 2 }, size, ops, segs });
    }
    (programs, notes.into_iter().collect())
}

/// Programs for every kind of part of the job: equal parts under one number share a program. `banded` — parts come to the
/// machine with their edge banding on.
pub fn programs(job: &Job, banded: bool) -> Vec<PartPrograms> {
    let mut out: Vec<PartPrograms> = Vec::new();
    for (i, p) in job.panels.iter().enumerate() {
        let (programs, mut notes) = part(p, banded);
        let edges = Lay::new(p, programs[0].face == 1, banded).ends(|e| e.thickness);
        // Slanted, curved and notched sides have no column in the list.
        let straight = |e: &crate::panel::Edge| p.rect_side(e.segment).is_some();
        if p.edges.iter().any(|e| e.thickness > 0.0 && !straight(e)) {
            notes.push(t("edge banding of the shaped sides is not in the list"));
        }
        let own = !p.pos.trim().is_empty();
        // One number and designation is one part, whatever its copies are called (“Left shelf 1”, “Left shelf 2”).
        let named = |q: &PartPrograms| if own { q.pos == p.pos.trim() && q.designation == p.designation } else { q.name == p.name };
        let same = |q: &&mut PartPrograms| named(q) && q.material == p.material && q.edges == edges && q.notes == notes && q.programs == programs;
        if let Some(q) = out.iter_mut().find(same) {
            q.count += 1;
            continue;
        }
        out.push(PartPrograms { pos: job.number(i), designation: p.designation.clone(), name: p.name.clone(), material: p.material.clone(), count: 1, edges, holes: p.holes.iter().filter(|h| !mark(h)).count(), programs, notes });
    }
    out
}

/// What a format does not hold of this part.
fn format_notes(f: &Format, p: &PartPrograms) -> Vec<String> {
    let ops = || p.programs.iter().flat_map(|q| &q.ops);
    let grooves = || ops().filter_map(|o| if let Op::Groove { a, b, width, .. } = o { Some((*width, (a[1] - b[1]).abs() < EPS)) } else { None });
    let name = f.ext.to_uppercase();
    let mut out = Vec::new();
    match f.grooves {
        Grooves::No if grooves().next().is_some() => out.push(t(format!("{name}: grooves are not written"))),
        Grooves::Line | Grooves::LineAlong => {
            let widths: BTreeSet<String> = grooves().map(|(width, _)| n(width)).collect();
            if !widths.is_empty() {
                out.push(t(format!("{name}: the groove's width ({} mm) is set by the tool", widths.into_iter().collect::<Vec<_>>().join(", "))));
            }
        }
        _ => {}
    }
    if f.grooves == Grooves::LineAlong && grooves().any(|(_, along)| !along) {
        out.push(t(format!("{name}: only grooves along the part's length are written")));
    }
    if !f.outline && ops().any(|o| matches!(o, Op::Outline { .. })) {
        out.push(t(format!("{name}: the contour is not milled")));
    }
    let deep: BTreeSet<String> = ops().filter_map(|o| if let Op::Pocket { depth, .. } = o { Some(n(*depth)) } else { None }).collect();
    if !f.pockets && !deep.is_empty() {
        out.push(t(format!("{name}: pockets are not written, depth {} mm", deep.into_iter().collect::<Vec<_>>().join(", "))));
    }
    out
}

/// The program as the bytes of a file; `name` — its name without the ending.
fn bytes(f: &Format, p: &Program, name: &str) -> Vec<u8> {
    let mut text = String::new();
    // Writing into a string cannot fail.
    let _ = (f.write)(&mut text, p, name);
    let text = text.replace('\n', "\r\n");
    if f.windows { encoding_rs::WINDOWS_1251.encode(&text).0.into_owned() } else { text.into_bytes() }
}

/// A name every system accepts as a file's.
pub fn file_name(s: &str) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    // Systems allow 255 bytes, a Cyrillic letter takes two; the ending is added later.
    let short: String = clean.trim().chars().take(100).collect();
    short.trim_end_matches(['.', ' ']).to_string()
}

/// What was written.
pub struct Saved {
    pub parts: usize,
    pub programs: usize,
    /// "No. 5 “Shelf”: what is not in its program".
    pub notes: Vec<String>,
}

/// Writes the programs into `dir`: a folder per format, a file per program and `parts.csv`, the list of parts. The folder must
/// be new or empty: a program left from another time must not get to the machine. `banded` — see `programs`.
pub fn save(job: &Job, formats: &[&Format], banded: bool, dir: &Path) -> Result<Saved, String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if formats.is_empty() {
        return Err("choose at least one CNC format".into());
    }
    if std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("the folder “{}” is not empty: old programs must not mix with new ones", dir.display()));
    }
    let list = programs(job, banded);
    if list.is_empty() {
        return Err("no parts to export".into());
    }
    let mut names: BTreeSet<String> = BTreeSet::new();
    let (mut count, mut notes) = (0, Vec::new());
    if !job.skipped.is_empty() {
        notes.push(t(format!("parts without a program, their contour is not understood: {}", job.skipped.join(", "))));
    }
    notes.extend(job.warning());
    if job.holes_lost > 0 {
        notes.push(t(format!("fastener holes without a board (not exported): {}", job.holes_lost)));
    }
    let mut rows = vec![["Pos.", "Item name", "Material", "Thickness", "Length", "Width", "Quantity", "Edge banding left", "Edge banding right", "Edge banding front", "Edge banding back", "Face down", "Holes", "Programs", "Not in the programs"].map(t).to_vec()];
    // What concerns the whole job goes into the last column too, in rows of its own.
    let columns = rows[0].len();
    rows.extend(notes.iter().map(|n: &String| {
        let mut row = vec![String::new(); columns];
        row[columns - 1] = n.clone();
        row
    }));
    for f in formats {
        let d = dir.join(f.ext.to_uppercase());
        std::fs::create_dir_all(&d).map_err(|e| err(&d, e))?;
    }
    for p in &list {
        let base = file_name(&p.pos);
        // Two parts never share a name: 12_1 of one and 12_2 of the other would pass for the faces of one board. Unique also
        // where upper and lower case are the same.
        let mut stem = base.clone();
        let mut k = 2;
        while !names.insert(stem.to_lowercase()) {
            stem = format!("{base} ({k})");
            k += 1;
        }
        let files: Vec<String> = p.programs.iter().map(|q| format!("{stem}_{}", q.face)).collect();
        let mut missing = p.notes.clone();
        for f in formats {
            missing.extend(format_notes(f, p));
            for (program, name) in p.programs.iter().zip(&files) {
                let path: PathBuf = dir.join(f.ext.to_uppercase()).join(format!("{name}.{}", f.ext));
                crate::write(&path, bytes(f, program, name)).map_err(|e| err(&path, e))?;
                count += 1;
            }
        }
        let [l, b, h] = p.programs[0].size;
        let num = |v: f64| n(v).replace('.', ",");
        let edge = |v: f64| if v > 0.0 { num(v) } else { String::new() };
        let [e0, e1, e2, e3] = p.edges.map(edge);
        let down = if p.programs[0].face == 2 { t("yes") } else { String::new() };
        rows.push(vec![p.pos.clone(), p.name.clone(), material_name(&p.material).to_string(), num(h), num(l), num(b), p.count.to_string(), e0, e1, e2, e3, down, p.holes.to_string(), files.join(", "), missing.join("; ")]);
        if !missing.is_empty() {
            notes.push(format!("{} “{}”: {}", p.pos, p.name, missing.join("; ")));
        }
    }
    let cell = |c: &String| if c.contains([';', '"', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() };
    let csv: String = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(";") + "\r\n").collect();
    let path = dir.join("parts.csv");
    crate::write(&path, format!("\u{feff}{csv}")).map_err(|e| err(&path, e))?;
    Ok(Saved { parts: list.iter().map(|p| p.count).sum(), programs: count, notes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Object, Project, Session};
    use crate::panel::{Groove, Hole, Texture};
    use serde_json::json;

    /// A 500×300 board, grain along X: `edit` adds the work.
    fn job(edit: impl Fn(&mut crate::design::FreePanel)) -> Job {
        let mut s = Session::new(Project::new("CNC"));
        s.execute("material.add", &json!({ "name": "Board", "thickness": 18 })).unwrap();
        s.execute("panel.add", &json!({ "material": "Board", "plane": "front", "size": [500, 300], "name": "Side/1." })).unwrap();
        let Some(Object::Panel(p)) = s.project.objects.first_mut() else { panic!("a panel") };
        p.texture = Texture::Horizontal;
        edit(p);
        Job::from_project(s.project)
    }

    fn hole(pos: [f64; 3], dir: [f64; 3], diameter: f64, depth: f64) -> Hole {
        Hole { pos, dir, diameter, depth }
    }

    fn band(segment: usize, thickness: f64) -> Edge {
        Edge { material: "Band".into(), thickness, width: 19.0, allowance: 0.0, clip: true, segment }
    }

    #[test]
    fn faces_and_turning_over() {
        let (down, up) = ([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]);
        let work = vec![
            hole([40.0, 50.0, 0.0], up, 5.0, 12.0),
            hole([60.0, 50.0, 0.0], up, 15.0, 13.0),
            hole([100.0, 70.0, 18.0], down, 8.0, 11.0),
            hole([200.0, 30.0, 18.0], down, 7.0, 18.0),
            hole([0.0, 120.0, 8.0], [1.0, 0.0, 0.0], 8.0, 30.0),
            hole([300.0, 30.0, 18.0], down, 2.0, 1.0),
        ];
        let j = job(|p| p.holes = work.clone());
        let list = programs(&j, false);
        let [p] = &list[..] else { panic!("one part") };
        // The mark ⌀2 is left out and told about.
        assert_eq!(p.notes.len(), 1, "{:?}", p.notes);
        // Through holes and the ends go with the front face, which has work.
        assert_eq!((p.programs[0].face, p.programs[0].size), (1, [500.0, 300.0, 18.0]));
        assert_eq!(
            p.programs[0].ops,
            [
                Op::Face { x: 200.0, y: 30.0, dia: 7.0, depth: 18.0, through: true },
                Op::Face { x: 100.0, y: 70.0, dia: 8.0, depth: 11.0, through: false },
                Op::Edge { end: End::Left, at: 120.0, z: 8.0, dia: 8.0, depth: 30.0 },
            ]
        );
        // The back face: X runs from the other end.
        let back = [Op::Face { x: 440.0, y: 50.0, dia: 15.0, depth: 13.0, through: false }, Op::Face { x: 460.0, y: 50.0, dia: 5.0, depth: 12.0, through: false }];
        assert_eq!((p.programs[1].face, &p.programs[1].ops[..]), (2, &back[..]));
        // Nothing on the front face: one program, all of it from the back.
        let p = &programs(&job(|p| p.holes = vec![work[0], work[3], work[4]]), false)[0];
        assert_eq!((p.programs.len(), p.programs[0].face), (1, 2));
        assert_eq!(p.programs[0].ops[2], Op::Edge { end: End::Right, at: 120.0, z: 10.0, dia: 8.0, depth: 30.0 });
        // Without holes a part has one program, front face up.
        let plain = programs(&job(|_| {}), false);
        assert_eq!((plain[0].programs.len(), plain[0].programs[0].face, plain[0].programs[0].ops.len()), (1, 1, 0));
    }

    /// Sizes and places are counted from the blank, or from the finished part if it comes banded.
    #[test]
    fn edge_banding_on_and_off() {
        let make = |clip: bool| {
            job(|p| {
                p.edges = vec![band(0, 0.4), Edge { clip, ..band(1, 2.0) }];
                p.holes = vec![hole([40.0, 50.0, 18.0], [0.0, 0.0, -1.0], 5.0, 12.0), hole([0.0, 120.0, 8.0], [1.0, 0.0, 0.0], 8.0, 30.0)];
            })
        };
        let run = |clip: bool, banded: bool| programs(&make(clip), banded)[0].programs[0].clone();
        let face = |x, y| Op::Face { x, y, dia: 5.0, depth: 12.0, through: false };
        let edge = |at, depth| Op::Edge { end: End::Left, at, z: 8.0, dia: 8.0, depth };
        let blank = run(true, false);
        assert_eq!((blank.size, blank.ops), ([498.0, 299.6, 18.0], vec![face(38.0, 49.6), edge(119.6, 32.0)]));
        let done = run(true, true);
        assert_eq!((done.size, done.ops), ([500.0, 300.0, 18.0], vec![face(40.0, 50.0), edge(120.0, 30.0)]));
        // Banding that does not trim the panel comes on top of its size.
        assert_eq!(run(false, false).size, [500.0, 299.6, 18.0]);
        let over = run(false, true);
        assert_eq!((over.size, over.ops), ([502.0, 300.0, 18.0], vec![face(42.0, 50.0), edge(120.0, 32.0)]));
    }

    /// The longer side goes along X; with a banded left side the part is turned the other way.
    #[test]
    fn long_side_along_x() {
        let laid = |edges: Vec<Edge>| {
            let j = job(|p| {
                let q = [[0.0, 0.0], [300.0, 0.0], [300.0, 500.0], [0.0, 500.0]];
                p.segs = (0..4).map(|i| Seg::Line { a: q[i], b: q[(i + 1) % 4] }).collect();
                p.texture = Texture::Vertical;
                p.edges = edges.clone();
                p.holes = vec![hole([40.0, 60.0, 18.0], [0.0, 0.0, -1.0], 5.0, 12.0)];
            });
            let p = &programs(&j, true)[0];
            let Op::Face { x, y, .. } = p.programs[0].ops[0] else { panic!("a hole") };
            assert_eq!(p.programs[0].size, [500.0, 300.0, 18.0]);
            ([x, y], p.edges)
        };
        assert_eq!(laid(vec![]), ([440.0, 40.0], [0.0; 4]));
        assert_eq!(laid(vec![band(3, 2.0), band(0, 0.4)]), ([60.0, 260.0], [0.4, 0.0, 0.0, 2.0]));
    }

    /// A groove goes to the program of its face; what cannot be made is told.
    #[test]
    fn grooves_outlines_and_what_is_left_out() {
        let j = job(|p| p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-2.0, 2.0], z: [0.0, 8.0] }]);
        let p = &programs(&j, false)[0];
        assert_eq!((p.programs.len(), p.programs[0].face), (1, 2));
        assert_eq!(p.programs[0].ops, [Op::Groove { a: [0.0, 20.0], b: [500.0, 20.0], width: 4.0, depth: 8.0 }]);
        assert!(format_notes(&cix::FORMAT, p)[0].contains("grooves") && format_notes(&dxf::FORMAT, p).is_empty());

        // A cut corner: the outline starts in the middle of the longest side and runs counterclockwise.
        let line = |a, b| Seg::Line { a, b };
        let j = job(|p| p.segs = vec![line([0.0, 0.0], [500.0, 0.0]), line([500.0, 0.0], [500.0, 200.0]), line([500.0, 200.0], [400.0, 300.0]), line([400.0, 300.0], [0.0, 300.0]), line([0.0, 300.0], [0.0, 0.0])]);
        let Op::Outline { path: pts, inside: false } = &programs(&j, false)[0].programs[0].ops[0] else { panic!("an outline") };
        assert_eq!(pts[..3], [[250.0, 0.0], [500.0, 0.0], [500.0, 200.0]]);
        assert_eq!(pts.last(), pts.first());

        // A cup as deep as the board, a screw through a narrow strip, a wide groove.
        let j = job(|p| {
            p.holes = vec![hole([50.0, 50.0, 0.0], [0.0, 0.0, 1.0], 35.0, 18.0), hole([250.0, 0.0, 9.0], [0.0, 1.0, 0.0], 5.0, 300.0)];
            p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-8.0, 8.0], z: [10.0, 19.0] }];
        });
        let p = &programs(&j, false)[0];
        assert!(!p.programs.iter().flat_map(|q| &q.ops).any(|o| matches!(o, Op::Face { .. })), "the cup is not drilled through");
        assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
        assert!(format_notes(&hop::FORMAT, p)[0].contains("16 mm"));

        let j = job(|p| {
            p.segs.push(Seg::Circle { c: [250.0, 150.0], r: 30.0 });
            p.holes = vec![hole([0.0, 100.0, 9.0], [0.6, 0.8, 0.0], 8.0, 20.0)];
            p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-2.0, 2.0], z: [4.0, 8.0] }];
        });
        let p = &programs(&j, false)[0];
        assert!(matches!(p.programs[0].ops[..], [Op::Outline { inside: true, .. }]));
        assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
    }

    /// Cutouts are milled clockwise from the inside, before the outline; roundings smaller than the cutter become corners.
    #[test]
    fn cutouts_and_arcs() {
        let line = |a, b| Seg::Line { a, b };
        let run = |more: Vec<Seg>| {
            let p = programs(&job(|p| p.segs.extend(more.clone())), false).remove(0);
            let paths = p.programs[0].ops.iter().map(|o| if let Op::Outline { path, inside } = o { (path.clone(), *inside) } else { panic!("{o:?}") }).collect::<Vec<_>>();
            (paths, p.notes)
        };
        let (paths, notes) = run(vec![Seg::Circle { c: [250.0, 150.0], r: 30.0 }]);
        let [(circle, true)] = &paths[..] else { panic!("{paths:?}") };
        assert!(notes.is_empty() && circle.len() > 50 && circle.iter().all(|p| ((p[0] - 250.0).hypot(p[1] - 150.0) - 30.0).abs() < 0.02));
        let turn = |p: &[[f64; 2]]| p.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>();
        assert!(turn(circle) < 0.0 && circle.first() == circle.last());

        // 100×50 with corners R4 and R8, counterclockwise as drawn.
        let rounded = |r: f64| {
            let (x0, y0, x1, y1) = (100.0, 100.0, 200.0, 150.0);
            let arc = |a, b, c| Seg::Arc { a, b, c, ccw: true };
            vec![
                line([x0 + r, y0], [x1 - r, y0]),
                arc([x1 - r, y0], [x1, y0 + r], [x1 - r, y0 + r]),
                line([x1, y0 + r], [x1, y1 - r]),
                arc([x1, y1 - r], [x1 - r, y1], [x1 - r, y1 - r]),
                line([x1 - r, y1], [x0 + r, y1]),
                arc([x0 + r, y1], [x0, y1 - r], [x0 + r, y1 - r]),
                line([x0, y1 - r], [x0, y0 + r]),
                arc([x0, y0 + r], [x0 + r, y0], [x0 + r, y0 + r]),
            ]
        };
        let (paths, notes) = run(rounded(4.0));
        let mut corners = paths[0].0[1..5].to_vec();
        corners.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!((paths[0].0.len(), corners), (6, vec![[100.0, 100.0], [100.0, 150.0], [200.0, 100.0], [200.0, 150.0]]));
        assert!(notes[0].contains("radius 4 mm"));
        let (paths, notes) = run(rounded(8.0));
        assert!(paths[0].0.len() > 20 && notes.is_empty());

        // The cutter does not get into ⌀8; the outline with a rounded corner is milled after the cutout.
        let (paths, notes) = run(vec![Seg::Circle { c: [250.0, 150.0], r: 4.0 }]);
        assert!(paths.is_empty() && notes[0].contains("too tight"));
        let turned = |w: f64, l: f64| {
            let q = [[-l, -w], [l, -w], [l, w], [-l, w]].map(|[x, y]: [f64; 2]| [250.0 + (x - y) / 8f64.sqrt(), 150.0 + (x + y) / 8f64.sqrt()]);
            (0..4).map(|i| line(q[i], q[(i + 1) % 4])).collect::<Vec<_>>()
        };
        let (paths, notes) = run(turned(8.0, 100.0));
        assert!(paths.is_empty() && notes[0].contains("too tight"));
        assert_eq!(run(turned(12.0, 100.0)).0.len(), 1);
        // A slot 4 mm wide from the edge cannot be made, one 20 mm wide can.
        let slot = |w: f64| {
            let q = [[0.0, 0.0], [500.0, 0.0], [500.0, 300.0], [200.0 + w, 300.0], [200.0 + w, 250.0], [200.0, 250.0], [200.0, 300.0], [0.0, 300.0]];
            let j = job(|p| p.segs = (0..8).map(|i| line(q[i], q[(i + 1) % 8])).collect());
            programs(&j, false)[0].programs[0].ops.len()
        };
        assert_eq!((slot(4.0), slot(20.0)), (0, 1));
        let j = job(|p| {
            p.segs = vec![line([0.0, 0.0], [500.0, 0.0]), line([500.0, 0.0], [500.0, 260.0]), Seg::Arc { a: [500.0, 260.0], b: [460.0, 300.0], c: [460.0, 260.0], ccw: true }, line([460.0, 300.0], [0.0, 300.0]), line([0.0, 300.0], [0.0, 0.0]), Seg::Circle { c: [250.0, 150.0], r: 30.0 }];
        });
        let ops = &programs(&j, false)[0].programs[0].ops;
        assert!(matches!(ops[..], [Op::Outline { inside: true, .. }, Op::Outline { inside: false, .. }]));
        // woodWOP refers to both by number, a cutout is entered straight down.
        let mut text = String::new();
        (mpr::FORMAT.write)(&mut text, &programs(&j, false)[0].programs[0], "1").unwrap();
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s}"));
        assert!(at("]1\n") < at("]2\n") && at("]2\n") < at("EA=\"1:0\"\nMDA=\"SEN\"") && at("EA=\"1:0\"") < at("EA=\"2:0\"\nMDA=\"TAN\""));
    }

    /// A pocket goes to the program of its face, formats that cannot make it tell; shaped milling is only told.
    #[test]
    fn pockets_and_shaped_milling() {
        let line = |a, b| Seg::Line { a, b };
        let pocket = |depth: f64| Milling { name: "K-TOP".into(), path: Vec::new(), profile: vec![line([400.0, 100.0], [460.0, 100.0]), line([460.0, 100.0], [460.0, 120.0]), line([460.0, 120.0], [400.0, 120.0]), line([400.0, 120.0], [400.0, 100.0])], depth };
        let rounding = Milling { name: "R3".into(), path: vec![line([0.0, 0.0], [500.0, 0.0])], profile: vec![line([0.0, 15.0], [0.0, 18.0]), line([0.0, 18.0], [3.0, 18.0]), line([3.0, 18.0], [0.0, 15.0])], depth: 0.0 };
        let j = job(|p| p.millings = vec![pocket(7.0), rounding.clone()]);
        let p = &programs(&j, false)[0];
        assert_eq!((p.programs.len(), p.programs[0].face), (1, 2));
        let [Op::Pocket { contour, depth }] = &p.programs[0].ops[..] else { panic!("{:?}", p.programs[0].ops) };
        assert_eq!((contour[0], contour.len(), contour.first(), *depth), ([100.0, 100.0], 5, contour.last(), 7.0));
        assert!(p.notes.len() == 1 && p.notes[0].contains("R3") && !p.notes[0].contains("K-TOP"));
        for f in FORMATS {
            let mut text = String::new();
            (f.write)(&mut text, &p.programs[0], "1").unwrap();
            assert_eq!(text.contains("<181 \\FreiFormTasche\\\nEA=\"1:0\"\nAD=\"0\"\nTI=\"7\"") && text.contains("]1\n$E0"), f.ext == "mpr");
            assert_eq!(format_notes(f, p).is_empty(), f.pockets, "{}", f.ext);
        }
        assert_eq!(programs(&job(|p| p.millings = vec![pocket(-7.0)]), false)[0].programs[0].face, 1);
    }

    /// Copies under one number are one program whatever their names are.
    #[test]
    fn copies_share_a_program() {
        let mut j = job(|_| {});
        j.project = None;
        let p = j.panels[0].clone();
        let named = |pos: &str, name: &str| Panel { pos: pos.into(), name: name.into(), ..p.clone() };
        j.panels = vec![named("6", "Shelf 1"), named("6", "Shelf 2"), named("7", "Shelf 1")];
        assert_eq!(programs(&j, false).iter().map(|p| (p.pos.as_str(), p.count)).collect::<Vec<_>>(), [("6", 2), ("7", 1)]);
    }

    /// Half of a side is banded: still a rectangle, nothing to mill, and told about.
    #[test]
    fn a_side_with_different_banding() {
        let j = job(|p| {
            let q = [[0.0, 0.0], [500.0, 0.0], [500.0, 300.0], [0.0, 300.0], [0.0, 100.0]];
            p.segs = (0..5).map(|i| Seg::Line { a: q[i], b: q[(i + 1) % 5] }).collect();
            p.edges = vec![band(3, 2.0)];
        });
        let p = &programs(&j, false)[0];
        assert_eq!((p.programs[0].size, p.programs[0].ops.len(), p.notes.len()), ([498.0, 300.0, 18.0], 0, 1), "{:?}", p.notes);
    }

    #[test]
    fn saved_into_an_empty_folder_only() {
        let dir = std::env::temp_dir().join(format!("dowel-cnc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let j = job(|_| {});
        let s = save(&j, &FORMATS, false, &dir).unwrap();
        assert_eq!((s.parts, s.programs), (1, 7));
        assert!(dir.join("MPR/1_1.mpr").is_file() && dir.join("parts.csv").is_file());
        assert!(save(&j, &[&mpr::FORMAT], false, &dir).is_err_and(|e| e.contains("not empty")));
        assert!(save(&j, &[], false, &dir.join("new")).is_err());

        // Unreadable parts are told; equal names do not overwrite each other, long ones fit.
        let mut j = job(|p| p.holes = vec![hole([40.0, 50.0, 0.0], [0.0, 0.0, 1.0], 5.0, 12.0), hole([90.0, 50.0, 18.0], [0.0, 0.0, -1.0], 5.0, 12.0)]);
        j.project = None;
        j.skipped = vec!["Curved".into()];
        let two = j.panels[0].clone();
        j.panels = vec![
            Panel { pos: "1".into(), name: "X".into(), ..two.clone() },
            Panel { pos: "1".into(), name: "X_A".into(), holes: Vec::new(), ..two.clone() },
            Panel { pos: "2".into(), name: "\u{416}".repeat(300), holes: Vec::new(), ..two },
        ];
        let s = save(&j, &[&mpr::FORMAT], false, &dir.join("names")).unwrap();
        assert_eq!((s.programs, std::fs::read_dir(dir.join("names/MPR")).unwrap().count()), (4, 4));
        // Different parts under one number: work on the front of one, on the back of the other.
        assert!(["1_1", "1_2", "1 (2)_1", "2_1"].iter().all(|n| dir.join(format!("names/MPR/{n}.mpr")).is_file()));
        assert!(s.notes[0].contains("Curved") && std::fs::read_to_string(dir.join("names/parts.csv")).unwrap().contains("Curved"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

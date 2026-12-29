//! Programs for CNC drilling and nesting machines, one or two per part: Biesse (BPP, CIX), IMA (FMC), HolzHer (HOP), Homag
//! woodWOP (MPR), TpaCAD (TCN) and DXF. Checked against ready programs for the same Bazis model (`reference/cnc/al-11`).
//!
//! How a part lies on the machine: finished size (edge banding included), X along the grain (without grain — along the longer
//! side), the face with more blind holes up (program A). Holes in the ends and through holes are made from side A; if the other
//! face has holes too, the part is turned over its short end (X runs from the other end) for program B.
//! What a format or this module cannot do is never dropped silently: it is listed in `PartPrograms::notes`.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::contour::{self, Seg};
use crate::i18n::t;
use crate::job::Job;
use crate::panel::{Panel, material_name};

mod bpp;
mod cix;
mod dxf;
mod fmc;
mod hop;
mod mpr;
mod tcn;

/// A through hole goes this much below the part.
const OVERDRILL: f64 = 3.0;
const EPS: f64 = 0.01;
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
    /// With the width.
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
    /// X = 0, drilled towards +X.
    Left,
    /// X = length.
    Right,
    /// Y = 0.
    Front,
    /// Y = width.
    Back,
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
    /// The depth of a through hole includes `OVERDRILL`.
    Face { x: f64, y: f64, dia: f64, depth: f64, through: bool },
    /// `at` runs along the end: Y on the left and right ones, X on the front and back.
    Edge { end: End, at: f64, z: f64, dia: f64, depth: f64 },
    /// By the middle of the groove.
    Groove { a: [f64; 2], b: [f64; 2], width: f64, depth: f64 },
    /// The outline of a shaped part, counterclockwise, cut through; the first point is in the middle of its longest side.
    Outline(Vec<[f64; 2]>),
}

impl Op {
    /// Tool path of a groove or an outline and its depth.
    fn path(&self, thickness: f64) -> Option<(Vec<[f64; 2]>, f64)> {
        match self {
            Op::Groove { a, b, depth, .. } => Some((vec![*a, *b], *depth)),
            Op::Outline(points) => Some((points.clone(), thickness)),
            _ => None,
        }
    }
}

/// One program: a part on the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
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
    pub name: String,
    pub material: String,
    pub count: usize,
    /// Edge banding thickness on the left, right, front and back ends.
    pub edges: [f64; 4],
    /// Side A is the panel's back face.
    pub flipped: bool,
    pub holes: usize,
    /// A and, if the other face has work, B.
    pub programs: Vec<Program>,
    /// What is not in the programs (in English; translate on output).
    pub notes: Vec<String>,
}

/// Coordinates in a program are to a ten-thousandth of a mm: equal parts then have equal programs.
fn round(v: f64) -> f64 {
    (v * 1e4).round() / 1e4 + 0.0
}

/// Number with up to 3 decimals.
fn n(v: f64) -> String {
    digits(v, 3)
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
}

impl Lay<'_> {
    fn new(p: &Panel, up: bool, second: bool) -> Lay<'_> {
        let swap = p.along_y();
        // Both faces of side A keep the panel unmirrored; side B is side A turned over its short end.
        let a_up = up != second;
        let (fx, fy) = if swap { (true, !a_up) } else { (!a_up, false) };
        Lay { p, swap, flip: [fx != second, fy], up }
    }

    fn size(&self) -> [f64; 3] {
        let (x, y) = self.p.size;
        (if self.swap { [y, x, self.p.thickness] } else { [x, y, self.p.thickness] }).map(round)
    }

    fn point(&self, p: [f64; 2]) -> [f64; 2] {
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
    fn segs(&self) -> Vec<Seg> {
        let mirrored = self.swap ^ self.flip[0] ^ self.flip[1];
        self.p
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Line { a, b } => Seg::Line { a: self.point(a), b: self.point(b) },
                Seg::Arc { a, b, c, ccw } => Seg::Arc { a: self.point(a), b: self.point(b), c: self.point(c), ccw: ccw != mirrored },
                Seg::Circle { c, r } => Seg::Circle { c: self.point(c), r: round(r) },
            })
            .collect()
    }
}

/// Outline of a part that is not a plain rectangle; an error says what cannot be milled.
fn outline(segs: &[Seg], size: [f64; 3]) -> Result<Option<Vec<[f64; 2]>>, &'static str> {
    let Ok(loops) = contour::loops(segs) else { return Err("the contour is not closed and is not milled") };
    if loops.len() > 1 {
        return Err("cutouts are not milled");
    }
    let Some(outer) = loops.first() else { return Ok(None) };
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for &(i, back) in outer {
        let Seg::Line { a, b } = segs[i] else { return Err("the contour has arcs and is not milled") };
        pts.push(if back { b } else { a });
    }
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < EPS && (a[1] - b[1]).abs() < EPS);
    // Points in the middle of a straight side are not corners.
    let area2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let k = pts.len();
    let mut pts: Vec<[f64; 2]> = (0..k).filter(|&i| area2(pts[(i + k - 1) % k], pts[i], pts[(i + 1) % k]).abs() > EPS).map(|i| pts[i]).collect();
    let on_box = |p: &[f64; 2]| (0..2).all(|k| p[k].abs() < EPS || (p[k] - size[k]).abs() < EPS);
    if pts.len() < 3 || pts.len() == 4 && pts.iter().all(on_box) {
        return Ok(None);
    }
    let k = pts.len();
    if (0..k).map(|i| pts[i][0] * pts[(i + 1) % k][1] - pts[(i + 1) % k][0] * pts[i][1]).sum::<f64>() < 0.0 {
        pts.reverse();
    }
    let len = |i: usize| (pts[(i + 1) % k][0] - pts[i][0]).hypot(pts[(i + 1) % k][1] - pts[i][1]);
    let longest = (0..k).fold(0, |best, i| if len(i) > len(best) + EPS { i } else { best });
    let (a, b) = (pts[longest], pts[(longest + 1) % k]);
    let start = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    Ok(Some(std::iter::once(start).chain((1..=k).map(|i| pts[(longest + i) % k])).chain([start]).collect()))
}

/// Programs of a part: sides, drilling, grooves, outline.
fn part(p: &Panel) -> (bool, Vec<Program>, Vec<String>) {
    let mut notes = BTreeSet::new();
    let vertical = |d: [f64; 3]| d[2].abs() > 1.0 - 1e-6;
    let through = |h: &crate::panel::Hole| vertical(h.dir) && h.depth >= p.thickness - EPS;
    let holes_ok = p.holes.iter().filter(|h| !(through(h) && h.diameter >= CUP));
    if holes_ok.clone().count() < p.holes.len() {
        notes.insert(t("a cup is as deep as the part is thick: not drilled, or it would come out on the other face"));
    }
    let blind = |front: bool| holes_ok.clone().filter(|h| vertical(h.dir) && !through(h) && (h.dir[2] < 0.0) == front).count();
    let front_up = blind(true) >= blind(false);
    // Drilled in the panel's own order: across, then along.
    let mut holes: Vec<_> = holes_ok.clone().collect();
    holes.sort_by(|a, b| (a.pos[0] * 10.0).round().total_cmp(&(b.pos[0] * 10.0).round()));
    let mut programs = Vec::new();
    for second in [false, true] {
        let lay = Lay::new(p, front_up != second, second);
        let size = lay.size();
        let (mut face, mut edge, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for h in &holes {
            let (dia, deep) = (round(h.diameter), round(h.depth));
            let ([x, y], d) = (lay.point([h.pos[0], h.pos[1]]), lay.dir(h.dir));
            if vertical(h.dir) {
                let thru = through(h);
                let here = if thru { !second } else { d[2] < 0.0 };
                if here {
                    let op = Op::Face { x, y, dia, depth: if thru { round(size[2] + OVERDRILL) } else { deep }, through: thru };
                    if !face.contains(&op) {
                        face.push(op);
                    }
                }
            } else if !second {
                let z = round(if lay.up { h.pos[2] } else { p.thickness - h.pos[2] });
                let ends = [(End::Left, x, d[0], y), (End::Right, size[0] - x, -d[0], y), (End::Front, y, d[1], x), (End::Back, size[1] - y, -d[1], x)];
                match ends.into_iter().find(|&(_, off, along, _)| along > 1.0 - 1e-6 && off.abs() < 0.1) {
                    Some((end, _, _, at)) => {
                        let along = size[usize::from(matches!(end, End::Front | End::Back))];
                        if deep >= along || z < dia / 2.0 || z > size[2] - dia / 2.0 {
                            notes.insert(t("a hole in an end comes out of the part: check it"));
                        }
                        edge.push(Op::Edge { end, at, z, dia, depth: deep });
                    }
                    None => {
                        notes.insert(t("holes at an angle or inside a cutout are not drilled"));
                    }
                }
            }
        }
        for g in &p.grooves {
            let z = g.z.map(|z| z.clamp(0.0, p.thickness));
            let (open_front, open_back) = ((z[1] - p.thickness).abs() < EPS, z[0].abs() < EPS);
            if !open_front && !open_back || open_front && open_back {
                notes.insert(t("a groove that is not open to one face is not milled"));
                continue;
            }
            if open_front != lay.up {
                continue;
            }
            // From the edge of the path to the middle of the groove.
            let [a, b] = g.path;
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            if len < EPS {
                continue;
            }
            let (off, left) = ((g.across[0] + g.across[1]) / 2.0, [-(b[1] - a[1]) / len, (b[0] - a[0]) / len]);
            let mid = |q: [f64; 2]| lay.point([q[0] + left[0] * off, q[1] + left[1] * off]);
            rest.push(Op::Groove { a: mid(a), b: mid(b), width: round((g.across[1] - g.across[0]).abs()), depth: round(z[1] - z[0]) });
        }
        let segs = lay.segs();
        if !second {
            match outline(&segs, size) {
                Ok(Some(points)) => rest.push(Op::Outline(points)),
                Ok(None) => {}
                Err(e) => {
                    notes.insert(t(e));
                }
            }
        }
        let ops: Vec<Op> = face.into_iter().chain(edge).chain(rest).collect();
        if !second || !ops.is_empty() {
            programs.push(Program { size, ops, segs });
        }
    }
    (!front_up, programs, notes.into_iter().collect())
}

/// Programs for every kind of part of the job: equal parts under one number share a program.
pub fn programs(job: &Job) -> Vec<PartPrograms> {
    let mut out: Vec<PartPrograms> = Vec::new();
    for (i, p) in job.panels.iter().enumerate() {
        let (flipped, programs, mut notes) = part(p);
        // Edge banding by the ends as the part lies for program A.
        let lay = Lay::new(p, !flipped, false);
        let size = lay.size();
        let mut edges = [0.0f64; 4];
        for e in &p.edges {
            let Some(Seg::Line { a, b }) = p.segs.get(e.segment).copied() else { continue };
            let (a, b) = (lay.point(a), lay.point(b));
            let on = |k: usize, v: f64| (a[k] - v).abs() < EPS && (b[k] - v).abs() < EPS;
            let sides = [on(0, 0.0), on(0, size[0]), on(1, 0.0), on(1, size[1])];
            if let Some(side) = sides.iter().position(|here| *here) {
                edges[side] = edges[side].max(e.thickness);
            }
        }
        // Slanted, curved and notched sides have no column in the list.
        let straight = |e: &crate::panel::Edge| p.rect_side(e.segment).is_some();
        if p.edges.iter().any(|e| e.thickness > 0.0 && !straight(e)) {
            notes.push(t("edge banding of the shaped sides is not in the list"));
        }
        let own = !p.pos.trim().is_empty();
        let same = |q: &&mut PartPrograms| q.name == p.name && q.material == p.material && q.flipped == flipped && q.edges == edges && q.notes == notes && q.programs == programs && (!own || q.pos == p.pos.trim());
        if let Some(q) = out.iter_mut().find(same) {
            q.count += 1;
            continue;
        }
        out.push(PartPrograms { pos: job.number(i), name: p.name.clone(), material: p.material.clone(), count: 1, edges, flipped, holes: p.holes.len(), programs, notes });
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
    if !f.outline && ops().any(|o| matches!(o, Op::Outline(_))) {
        out.push(t(format!("{name}: the contour is not milled")));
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
/// be new or empty: a program left from another time must not get to the machine.
pub fn save(job: &Job, formats: &[&Format], dir: &Path) -> Result<Saved, String> {
    let err = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if formats.is_empty() {
        return Err("choose at least one CNC format".into());
    }
    if std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("the folder “{}” is not empty: old programs must not mix with new ones", dir.display()));
    }
    let list = programs(job);
    if list.is_empty() {
        return Err("no parts to export".into());
    }
    let mut names: BTreeSet<String> = BTreeSet::new();
    let (mut count, mut notes) = (0, Vec::new());
    if !job.skipped.is_empty() {
        notes.push(t(format!("parts without a program, their contour is not understood: {}", job.skipped.join(", "))));
    }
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
        let base = file_name(&format!("{}_{}", p.pos, p.name));
        let files_of = |stem: &str| if p.programs.len() > 1 { vec![format!("{stem}_A"), format!("{stem}_B")] } else { vec![stem.to_string()] };
        let mut files = files_of(&base);
        let mut k = 2;
        // Unique also where upper and lower case are the same.
        while files.iter().any(|f| names.contains(&f.to_lowercase())) {
            files = files_of(&format!("{base} ({k})"));
            k += 1;
        }
        names.extend(files.iter().map(|f| f.to_lowercase()));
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
        let down = if p.flipped { t("yes") } else { String::new() };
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

    #[test]
    fn sides_and_turning_over() {
        let (down, up) = ([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]);
        let j = job(|p| {
            p.holes = vec![
                hole([40.0, 50.0, 0.0], up, 5.0, 12.0),
                hole([60.0, 50.0, 0.0], up, 15.0, 13.0),
                hole([100.0, 70.0, 18.0], down, 8.0, 11.0),
                hole([200.0, 30.0, 18.0], down, 7.0, 18.0),
                hole([0.0, 120.0, 8.0], [1.0, 0.0, 0.0], 8.0, 30.0),
            ];
        });
        let list = programs(&j);
        let [p] = &list[..] else { panic!("one part") };
        assert!(p.flipped && p.notes.is_empty(), "the back face has more blind holes: it goes up");
        // Laid on its front face: X runs from the other end. The through hole and the end are made from side A.
        assert_eq!(p.programs[0].size, [500.0, 300.0, 18.0]);
        assert_eq!(
            p.programs[0].ops,
            [
                Op::Face { x: 460.0, y: 50.0, dia: 5.0, depth: 12.0, through: false },
                Op::Face { x: 440.0, y: 50.0, dia: 15.0, depth: 13.0, through: false },
                Op::Face { x: 300.0, y: 30.0, dia: 7.0, depth: 21.0, through: true },
                Op::Edge { end: End::Right, at: 120.0, z: 10.0, dia: 8.0, depth: 30.0 },
            ]
        );
        assert_eq!(p.programs[1].ops, [Op::Face { x: 100.0, y: 70.0, dia: 8.0, depth: 11.0, through: false }]);
        // Without holes a part lies as it is and has one program.
        let plain = programs(&job(|_| {}));
        assert_eq!((plain[0].flipped, plain[0].programs.len(), plain[0].programs[0].ops.len()), (false, 1, 0));
    }

    /// A groove goes to the program of its face; what cannot be made is told.
    #[test]
    fn grooves_outlines_and_what_is_left_out() {
        let j = job(|p| p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-2.0, 2.0], z: [0.0, 8.0] }]);
        let p = &programs(&j)[0];
        assert!(p.programs[0].ops.is_empty());
        assert_eq!(p.programs[1].ops, [Op::Groove { a: [500.0, 20.0], b: [0.0, 20.0], width: 4.0, depth: 8.0 }]);
        assert!(format_notes(&cix::FORMAT, p)[0].contains("grooves") && format_notes(&mpr::FORMAT, p).is_empty());

        // A cut corner: the outline starts in the middle of the longest side and runs counterclockwise.
        let line = |a, b| Seg::Line { a, b };
        let j = job(|p| p.segs = vec![line([0.0, 0.0], [500.0, 0.0]), line([500.0, 0.0], [500.0, 200.0]), line([500.0, 200.0], [400.0, 300.0]), line([400.0, 300.0], [0.0, 300.0]), line([0.0, 300.0], [0.0, 0.0])]);
        let Op::Outline(pts) = &programs(&j)[0].programs[0].ops[0] else { panic!("an outline") };
        assert_eq!(pts[..3], [[250.0, 0.0], [500.0, 0.0], [500.0, 200.0]]);
        assert_eq!(pts.last(), pts.first());

        // A cup as deep as the board, a screw through a narrow strip, a wide groove.
        let j = job(|p| {
            p.holes = vec![hole([50.0, 50.0, 0.0], [0.0, 0.0, 1.0], 35.0, 18.0), hole([250.0, 0.0, 9.0], [0.0, 1.0, 0.0], 5.0, 300.0)];
            p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-8.0, 8.0], z: [10.0, 19.0] }];
        });
        let p = &programs(&j)[0];
        assert!(!p.programs.iter().flat_map(|q| &q.ops).any(|o| matches!(o, Op::Face { .. })), "the cup is not drilled through");
        assert_eq!(p.notes.len(), 2, "{:?}", p.notes);
        assert!(format_notes(&hop::FORMAT, p)[0].contains("16 mm"));

        let j = job(|p| {
            p.segs.push(Seg::Circle { c: [250.0, 150.0], r: 30.0 });
            p.holes = vec![hole([0.0, 100.0, 9.0], [0.6, 0.8, 0.0], 8.0, 20.0)];
            p.grooves = vec![Groove { name: "g".into(), path: [[0.0, 20.0], [500.0, 20.0]], across: [-2.0, 2.0], z: [4.0, 8.0] }];
        });
        let p = &programs(&j)[0];
        assert!(p.programs[0].ops.is_empty());
        assert_eq!(p.notes.len(), 3, "{:?}", p.notes);
    }

    #[test]
    fn saved_into_an_empty_folder_only() {
        let dir = std::env::temp_dir().join(format!("dowel-cnc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let j = job(|_| {});
        let s = save(&j, &FORMATS, &dir).unwrap();
        assert_eq!((s.parts, s.programs), (1, 7));
        assert!(dir.join("MPR/1_Side_1.mpr").is_file() && dir.join("parts.csv").is_file());
        assert!(save(&j, &[&mpr::FORMAT], &dir).is_err_and(|e| e.contains("not empty")));
        assert!(save(&j, &[], &dir.join("new")).is_err());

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
        let s = save(&j, &[&mpr::FORMAT], &dir.join("names")).unwrap();
        assert_eq!((s.programs, std::fs::read_dir(dir.join("names/MPR")).unwrap().count()), (4, 4));
        assert!(s.notes[0].contains("Curved") && std::fs::read_to_string(dir.join("names/parts.csv")).unwrap().contains("Curved"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! Parts (panels, Type 4002) from the model tree and their parts list.

use crate::b3d::{File, Node, Value};
use crate::contour::{self, Seg};
use crate::geom::Frame;

/// Panel in the `Document/Model` tree.
pub const TYPE_PANEL: i64 = 4002;

/// Grain direction (`TexDir`): 1 — along contour X, 2 — along Y, none — default.
/// Checked against BAZIS-Raskroy reference projects: horizontal parts — angle 0, uprights — π/2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Texture {
    Default,
    Horizontal,
    Vertical,
}

/// Side of the bounding rectangle in contour axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectSide {
    Bottom,
    Left,
    Top,
    Right,
}

/// Side in parts-list axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Sides along the length.
    L1,
    L2,
    /// Sides along the width.
    W1,
    W2,
    /// Curved or slanted segment.
    Other,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Edge {
    /// Material in Bazis format `Name\rArticle`.
    pub material: String,
    pub thickness: f64,
    /// Banding width (`Width`), 0 — not set.
    pub width: f64,
    pub allowance: f64,
    /// `ClipPanel`: the panel is trimmed by the edge banding thickness.
    pub clip: bool,
    /// Contour segment index (`Elem`).
    pub segment: usize,
}

impl Edge {
    /// How much smaller the blank is than the contour under this banding: trimming less the allowance.
    pub(crate) fn trim(&self) -> f64 {
        (if self.clip { self.thickness } else { 0.0 }) - self.allowance
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub name: String,
    /// Position number (`ArtPos`).
    pub pos: String,
    /// Designation (`Des`).
    pub designation: String,
    pub material: String,
    pub thickness: f64,
    /// Contour shifted so the bounding box starts at (0, 0).
    pub segs: Vec<Seg>,
    /// Contour bounding box in X and Y, mm.
    pub size: (f64, f64),
    pub texture: Texture,
    pub edges: Vec<Edge>,
    /// Placement in model space: origin — contour bounding-box corner (0, 0), thickness along panel +Z.
    /// Model axes: X right, Y up, Z toward the viewer. None — part without placement.
    pub frame: Option<Frame>,
    /// Drilling: fastener holes that landed in this panel.
    pub holes: Vec<Hole>,
    pub grooves: Vec<Groove>,
    pub millings: Vec<Milling>,
}

/// Groove along a straight path (`Cuts/Cut` of a Bazis panel), in panel contour axes. Cross-section is a rectangle:
/// across the path from `across[0]` to `across[1]` (to the left of the path direction) and through panel thickness
/// from `z[0]` to `z[1]` (Z — from the back face). Grooves along a curved path are not parsed.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Groove {
    pub name: String,
    pub path: [[f64; 2]; 2],
    pub across: [f64; 2],
    pub z: [f64; 2],
}

impl Groove {
    /// Point in panel axes lies in the groove (with tolerance `eps`).
    pub fn contains(&self, p: [f64; 3], eps: f64) -> bool {
        let [a, b] = self.path;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 1e-9 {
            return false;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (rx, ry) = (p[0] - a[0], p[1] - a[1]);
        let t = rx * ux + ry * uy;
        let s = -rx * uy + ry * ux;
        t >= -eps && t <= len + eps && s >= self.across[0] - eps && s <= self.across[1] + eps && p[2] >= self.z[0] - eps && p[2] <= self.z[1] + eps
    }
}

/// Milling that is not a plain groove, as Bazis keeps it (`Cuts/Cut`): a pocket (an applied "multi-purpose cutout"), a rounded
/// or slanted edge, a front's ornament. In panel contour axes.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Milling {
    pub name: String,
    /// The line the profile goes along; empty — a pocket.
    pub path: Vec<Seg>,
    /// Cross-section, as in [`Groove`]: X to the left of the path, Y through the thickness from the back face. Of a pocket —
    /// its contour.
    pub profile: Vec<Seg>,
    /// Pocket depth: from the back face, negative — from the front one.
    pub depth: f64,
}

impl Milling {
    /// "K-TOP, 7 mm deep".
    pub fn label(&self) -> String {
        let name = if self.name.trim().is_empty() { crate::i18n::t(if self.path.is_empty() { "pocket" } else { "shaped milling" }) } else { self.name.trim().to_string() };
        if self.path.is_empty() { crate::i18n::t(format!("{name}, {} mm deep", (self.depth.abs() * 100.0).round() / 100.0)) } else { name }
    }

    /// Grooves that hold it whole, one per straight piece of the path: where another part may go in.
    pub fn envelopes(&self, thickness: f64) -> Vec<Groove> {
        let Some((lo, hi)) = contour::bounds(&self.profile) else { return Vec::new() };
        if self.path.is_empty() {
            let (y, h) = ((lo[1] + hi[1]) / 2.0, (hi[1] - lo[1]) / 2.0);
            let z = if self.depth < 0.0 { [thickness + self.depth, thickness] } else { [0.0, self.depth] };
            return vec![Groove { name: self.name.clone(), path: [[lo[0], y], [hi[0], y]], across: [-h, h], z }];
        }
        let lines = self.path.iter().filter_map(|s| if let Seg::Line { a, b } = *s { Some([a, b]) } else { None });
        lines.map(|path| Groove { name: self.name.clone(), path, across: [lo[0], hi[0]], z: [lo[1], hi[1]] }).collect()
    }
}

/// Hole in panel coordinates: X, Y — as for the contour (from 0), Z — from the back face (0) to the front face (thickness).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Hole {
    pub pos: [f64; 3],
    /// Unit drilling direction.
    pub dir: [f64; 3],
    pub diameter: f64,
    pub depth: f64,
}

const EPS: f64 = 0.01;

impl Panel {
    /// Bounding box in model space ([min], [max]), mm.
    pub fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        Some(self.frame?.bounds([0.0; 3], [self.size.0, self.size.1, self.thickness]))
    }

    /// Bounding-box side the contour segment lies on.
    pub fn rect_side(&self, seg: usize) -> Option<RectSide> {
        let Seg::Line { a, b } = *self.segs.get(seg)? else { return None };
        let (sx, sy) = self.size;
        let on = |v: f64, at: f64| (v - at).abs() < EPS;
        if on(a[1], b[1]) && on(a[1], 0.0) {
            Some(RectSide::Bottom)
        } else if on(a[1], b[1]) && on(a[1], sy) {
            Some(RectSide::Top)
        } else if on(a[0], b[0]) && on(a[0], 0.0) {
            Some(RectSide::Left)
        } else if on(a[0], b[0]) && on(a[0], sx) {
            Some(RectSide::Right)
        } else {
            None
        }
    }

    /// Contour is a rectangle of four segments along the bounding box.
    pub fn is_rect(&self) -> bool {
        self.segs.len() == 4 && (0..4).all(|i| self.rect_side(i).is_some())
    }

    /// The outline is a rectangle; there may be cutouts in it.
    pub fn rect_outline(&self) -> bool {
        let next = |i: usize| match (self.segs[i], self.segs[(i + 1) % 4]) {
            (Seg::Line { b, .. }, Seg::Line { a, .. }) => (b[0] - a[0]).hypot(b[1] - a[1]) < EPS,
            _ => false,
        };
        self.segs.len() >= 4 && (0..4).all(|i| self.rect_side(i).is_some() && next(i))
    }

    /// Parts-list length runs along contour Y: grain is vertical, or without grain Y is longer.
    pub(crate) fn along_y(&self) -> bool {
        match self.texture {
            Texture::Vertical => true,
            Texture::Horizontal => false,
            Texture::Default => self.size.1 > self.size.0,
        }
    }

    pub fn grain(&self) -> bool {
        self.texture != Texture::Default
    }

    pub fn side(&self, e: &Edge) -> Side {
        let r = self.rect_side(e.segment);
        match (r, self.along_y()) {
            (Some(RectSide::Bottom), false) | (Some(RectSide::Left), true) => Side::L1,
            (Some(RectSide::Top), false) | (Some(RectSide::Right), true) => Side::L2,
            (Some(RectSide::Left), false) | (Some(RectSide::Bottom), true) => Side::W1,
            (Some(RectSide::Right), false) | (Some(RectSide::Top), true) => Side::W2,
            (None, _) => Side::Other,
        }
    }

    fn trim(&self, side: RectSide) -> f64 {
        self.side_max(side, Edge::trim)
    }

    /// The largest `value` of the banding on a side, 0 without banding.
    pub(crate) fn side_max(&self, side: RectSide, value: impl Fn(&Edge) -> f64) -> f64 {
        // A side may consist of several segments — take the thickest edge banding.
        self.edges
            .iter()
            .filter(|e| self.rect_side(e.segment) == Some(side))
            .map(value)
            // An allowance larger than the banding thickness makes the blank larger than the bounding box; no banding — 0.
            .reduce(f64::max)
            .unwrap_or(0.0)
    }

    /// The contour without what is `missing` under each edge banding. A side of the bounding box moves as one line, whatever
    /// banding its pieces have: that is how the blank is sawn.
    pub(crate) fn contour_without(&self, missing: impl Fn(&Edge) -> f64) -> Result<Vec<Seg>, String> {
        let by = |i: usize| match self.rect_side(i) {
            Some(side) => self.side_max(side, &missing),
            None => self.segment_max(i, &missing),
        };
        let by: Vec<f64> = (0..self.segs.len()).map(by).collect();
        contour::inset(&self.segs, &by)
    }

    /// The largest `value` of the banding on a contour segment, 0 without banding.
    pub(crate) fn segment_max(&self, segment: usize, value: impl Fn(&Edge) -> f64) -> f64 {
        self.edges.iter().filter(|e| e.segment == segment).map(value).reduce(f64::max).unwrap_or(0.0)
    }

    /// Blank in contour axes: bounding box minus thickness of trimming (`ClipPanel`) edge banding plus allowance.
    /// shortcut: edge banding on curved segments is ignored — for shaped parts BAZIS-Raskroy gives a slightly smaller size.
    pub fn blank(&self) -> (f64, f64) {
        (
            self.size.0 - self.trim(RectSide::Left) - self.trim(RectSide::Right),
            self.size.1 - self.trim(RectSide::Bottom) - self.trim(RectSide::Top),
        )
    }

    /// Cut size in parts-list axes: (length, width).
    pub fn cut_size(&self) -> (f64, f64) {
        let (x, y) = self.blank();
        if self.along_y() { (y, x) } else { (x, y) }
    }
}

#[derive(Debug, Default)]
pub struct Extract {
    pub panels: Vec<Panel>,
    /// Panels whose contour could not be parsed (name).
    pub skipped: Vec<String>,
    /// Fastener holes that landed in no panel.
    pub holes_lost: usize,
    /// Model blocks (Type 1005) in traversal order.
    pub blocks: Vec<BlockInfo>,
    /// Block containing each panel, in `panels` order.
    pub panel_block: Vec<Option<usize>>,
    /// Milling that was not understood or whose place in a glued layer is not clear: "part: cut".
    pub unread: Vec<String>,
    /// Panels glued face to face: the one below and the one on it, in its front; a stack goes from the bottom up.
    layers: Vec<(usize, usize)>,
}

/// Bazis model block: name and parent block (index into `Extract::blocks`).
#[derive(Debug, Clone, PartialEq)]
pub struct BlockInfo {
    pub name: String,
    pub parent: Option<usize>,
}

/// Block (assembly unit) in the `Document/Model` tree.
pub const TYPE_BLOCK: i64 = 1005;

/// Largest gap between hole start and panel, mm (thickness of a hinge plate, hanger).
const GAP: f64 = 5.0;

pub fn panels(file: &File) -> Extract {
    let mut out = Extract::default();
    let mut frames = Vec::new();
    if let Some(model) = file.section("Document").and_then(|d| d.get("Model")) {
        walk(model, &mut out, &mut frames, &IDENTITY, None);
        let milled: Vec<usize> = out.panels.iter().map(|p| p.holes.len()).collect();
        out.holes_lost = assign(&mut out.panels, &world_holes(file));
        for (p, n) in out.panels.iter_mut().zip(milled) {
            merge_milled(&mut p.holes, n);
        }
        pass_on(&mut out.panels, &out.layers);
    }
    out
}

/// Hole in model coordinates: start, drilling direction, diameter, depth.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorldHole {
    pub pos: [f64; 3],
    pub dir: [f64; 3],
    pub diameter: f64,
    pub depth: f64,
}

/// Fastener holes of a Bazis model in its coordinates. A fastener definition (`Document/FurnList`, by `FastID`)
/// stores holes in its own coordinates; an instance (Type 3001) places them into the model. Standalone holes — Type 3000.
pub fn world_holes(file: &File) -> Vec<WorldHole> {
    let Some(model) = file.section("Document").and_then(|d| d.get("Model")) else { return Vec::new() };
    // First definition wins for duplicate ids.
    let mut defs = std::collections::HashMap::new();
    if let Some(list) = file.section("Document").and_then(|d| d.get("FurnList")) {
        for f in &list.children {
            if let Some(id) = f.int("FastID") {
                defs.entry(id).or_insert(f);
            }
        }
    }
    let mut world = Vec::new();
    fn holes(n: &Node) -> impl Iterator<Item = ([f64; 3], [f64; 3], f64, f64)> + '_ {
        n.children.iter().filter(|h| h.name == "Hole").map(|h| {
            let g = |k: &str| h.f64(k).unwrap_or(0.0);
            ([g("X"), g("Y"), g("Z")], [g("DirX"), g("DirY"), g("DirZ")], 2.0 * g("Radius"), g("Depth"))
        })
    }
    fn collect(n: &Node, parent: &Xform, defs: &std::collections::HashMap<i64, &Node>, out: &mut Vec<WorldHole>) {
        let xf = if n.get("Type").is_some() { parent.then(n) } else { *parent };
        let mut put = |p: [f64; 3], d: [f64; 3], diameter: f64, depth: f64| {
            let r = &xf.r;
            out.push(WorldHole { pos: xf.apply(p), dir: std::array::from_fn(|i| r[i][0] * d[0] + r[i][1] * d[1] + r[i][2] * d[2]), diameter, depth });
        };
        match n.int("Type") {
            Some(3001) => {
                if let Some(def) = n.int("FastID").and_then(|id| defs.get(&id))
                    && let Some(hs) = def.get("Holes")
                {
                    holes(hs).for_each(|(p, d, dia, depth)| put(p, d, dia, depth));
                }
            }
            Some(3000) => {
                let g = |k: &str| n.f64(k).unwrap_or(0.0);
                put([g("X"), g("Y"), g("Z")], [g("DirX"), g("DirY"), g("DirZ")], 2.0 * g("Radius"), g("Depth"));
            }
            _ => {}
        }
        for c in &n.children {
            collect(c, &xf, defs, out);
        }
    }
    collect(model, &IDENTITY, &defs, &mut world);
    world
}

/// Hardware mesh triangle in model coordinates, mm.
pub type Tri = [[f32; 3]; 3];

/// Mesh from a fastener definition's `TriData`: u32 group count; each group — material (u32 length + UTF-16),
/// 4×4 f64 matrix (row-major, translation in the last row), byte flag, u32 triangle count
/// and 112 bytes per triangle: 3 vertices, 4 normals and 6 texture coordinates (f32), u32 flags.
pub fn tri_data(b: &[u8]) -> Result<Vec<Tri>, String> {
    let mut o = 0usize;
    let mut take = |n: usize| -> Result<&[u8], String> {
        let s = b.get(o..o + n).ok_or_else(|| format!("TriData: ends at {o} (+{n} of {})", b.len()))?;
        o += n;
        Ok(s)
    };
    let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let groups = u32_(take(4)?);
    let mut out = Vec::new();
    for _ in 0..groups {
        let name_len = u32_(take(4)?) as usize;
        take(2 * name_len)?;
        let m: Vec<f64> = take(128)?.as_chunks::<8>().0.iter().map(|c| f64::from_le_bytes(*c)).collect();
        take(1)?;
        let count = u32_(take(4)?) as usize;
        for _ in 0..count {
            let t = take(112)?;
            let f = |i: usize| f32::from_le_bytes([t[4 * i], t[4 * i + 1], t[4 * i + 2], t[4 * i + 3]]) as f64;
            out.push(std::array::from_fn(|v| {
                let p = [f(3 * v), f(3 * v + 1), f(3 * v + 2)];
                std::array::from_fn(|j| (p[0] * m[j] + p[1] * m[4 + j] + p[2] * m[8 + j] + m[12 + j]) as f32)
            }));
        }
    }
    Ok(out)
}

/// Mesh of the whole model: fastener instances (Type 3001) with the definition mesh (`FurnList`, `TriData`), in model coordinates.
pub fn world_mesh(file: &File) -> Vec<Tri> {
    let Some(doc) = file.section("Document") else { return Vec::new() };
    let Some(model) = doc.get("Model") else { return Vec::new() };
    let defs: Vec<(i64, Vec<Tri>)> = doc
        .get("FurnList")
        .map(|l| l.children.iter().filter_map(|f| Some((f.int("FastID")?, tri_data(f.blob("TriData")?).ok()?))).collect())
        .unwrap_or_default();
    fn collect(n: &Node, parent: &Xform, defs: &[(i64, Vec<Tri>)], out: &mut Vec<Tri>) {
        let xf = if n.get("Type").is_some() { parent.then(n) } else { *parent };
        if n.int("Type") == Some(3001)
            && let Some((_, tris)) = n.int("FastID").and_then(|id| defs.iter().find(|(f, _)| *f == id))
        {
            out.extend(tris.iter().map(|t| t.map(|p| xf.apply(p.map(f64::from)).map(|v| v as f32))));
        }
        for c in &n.children {
            collect(c, &xf, defs, out);
        }
    }
    let mut out = Vec::new();
    collect(model, &IDENTITY, &defs, &mut out);
    out
}

/// Holes → panels: a hole goes to the panel the drilling ray enters no farther than `GAP` from the start
/// (the screw passes through a hinge plate, hanger, etc.); the entry point becomes the hole start.
/// Returns the number of holes that landed in no panel.
/// shortcut: the "inside the panel" check uses the contour bounding box — shaped panels may get false hits.
pub fn assign(panels: &mut [Panel], holes: &[WorldHole]) -> usize {
    let mut lost = 0;
    'hole: for h in holes {
        let p = h.pos;
        for panel in panels.iter_mut() {
            let (Some((lo, hi)), Some(f)) = (panel.bounds(), panel.frame) else { continue };
            if (0..3).any(|k| p[k] < lo[k] - 1.0 || p[k] > hi[k] + 1.0) {
                continue;
            }
            let l = f.local(p);
            let ld = [f.x, f.y, f.z].map(|a| a[0] * h.dir[0] + a[1] * h.dir[1] + a[2] * h.dir[2]);
            let hi = [panel.size.0, panel.size.1, panel.thickness];
            // Ray entry into the panel bounding box (slab method): entry and exit parameter per axis.
            let (mut t0, mut t1) = (f64::MIN, f64::MAX);
            for k in 0..3 {
                if ld[k].abs() < 1e-9 {
                    if l[k] < -0.5 || l[k] > hi[k] + 0.5 {
                        t1 = f64::MIN;
                    }
                } else {
                    let (a, b) = ((0.0 - l[k]) / ld[k], (hi[k] - l[k]) / ld[k]);
                    t0 = t0.max(a.min(b));
                    t1 = t1.min(a.max(b));
                }
            }
            if (-0.5..=GAP).contains(&t0) && t1 - t0 > 0.5 {
                let pos = std::array::from_fn(|k| l[k] + ld[k] * t0.max(0.0));
                panel.holes.push(Hole { pos, dir: ld, diameter: h.diameter, depth: (h.depth - t0.max(0.0)).max(0.0) });
                continue 'hole;
            }
        }
        lost += 1;
    }
    lost
}

/// The first `n` holes are round pockets of the panel itself: one that hardware drills too is one hole, the deeper of the two.
fn merge_milled(holes: &mut Vec<Hole>, n: usize) {
    let mut own: Vec<Hole> = holes.drain(..n).collect();
    own.retain(|m| {
        let near = |h: &&mut Hole| (0..3).all(|k| (h.pos[k] - m.pos[k]).abs() < 0.1 && (h.dir[k] - m.dir[k]).abs() < 1e-3) && (h.diameter - m.diameter).abs() < 0.1;
        let twin = holes.iter_mut().find(near);
        twin.map(|h| h.depth = h.depth.max(m.depth)).is_none()
    });
    holes.splice(0..0, own);
}

/// A face hole deeper than its board goes on into the board glued behind it.
fn pass_on(panels: &mut [Panel], layers: &[(usize, usize)]) {
    let steps = layers.iter().map(|&(below, above)| (below, above, 1.0)).chain(layers.iter().rev().map(|&(below, above)| (above, below, -1.0)));
    for (from, to, dir) in steps {
        let (Some(a), Some(b)) = (panels[from].frame, panels[to].frame) else { continue };
        let (thick, next) = (panels[from].thickness, panels[to].thickness);
        // Film between the boards takes a part of the depth too.
        let entry = if dir > 0.0 { 0.0 } else { next };
        let face = a.local(b.apply([0.0, 0.0, entry]))[2];
        let used = if dir > 0.0 { face } else { thick - face };
        let on: Vec<Hole> = panels[from]
            .holes
            .iter()
            .filter(|h| h.dir[2] * dir > 1.0 - 1e-6 && h.depth > used + EPS)
            .map(|h| {
                let p = b.local(a.apply([h.pos[0], h.pos[1], 0.0]));
                Hole { pos: [p[0], p[1], entry], depth: h.depth - used, ..*h }
            })
            .collect();
        panels[to].holes.extend(on);
    }
}

/// Local → world coordinate transform: rotation and offset.
#[derive(Clone, Copy)]
struct Xform {
    r: [[f64; 3]; 3],
    t: [f64; 3],
}

const IDENTITY: Xform = Xform { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };

impl Xform {
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let r = &self.r;
        std::array::from_fn(|i| r[i][0] * p[0] + r[i][1] * p[1] + r[i][2] * p[2] + self.t[i])
    }

    /// Object `Trans`: X, Y, Z and quaternion Rx, Ry, Rz, Rw relative to the parent.
    fn then(&self, n: &Node) -> Xform {
        let Some(tr) = n.get("Trans") else { return *self };
        let g = |k: &str, d: f64| tr.f64(k).unwrap_or(d);
        let (x, y, z, w) = (g("Rx", 0.0), g("Ry", 0.0), g("Rz", 0.0), g("Rw", 1.0));
        let q = [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
        ];
        let r = std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| self.r[i][k] * q[k][j]).sum()));
        let local = [g("X", 0.0), g("Y", 0.0), g("Z", 0.0)];
        Xform { r, t: self.apply(local) }
    }
}

fn col(f: &Xform, j: usize) -> [f64; 3] {
    std::array::from_fn(|i| f.r[i][j])
}

fn walk(n: &Node, out: &mut Extract, frames: &mut Vec<Xform>, parent: &Xform, block: Option<usize>) {
    let xf = if n.get("Type").is_some() { parent.then(n) } else { *parent };
    let block = if n.int("Type") == Some(TYPE_BLOCK) {
        out.blocks.push(BlockInfo { name: n.str("Name").unwrap_or_default().to_string(), parent: block });
        Some(out.blocks.len() - 1)
    } else {
        block
    };
    // Zero-thickness panels are images inside hardware (caps, mounts); they don't go to nesting.
    if n.int("Type") == Some(TYPE_PANEL) && n.f64("Thick").is_some_and(|t| t > 0.0) {
        match panel(n, &xf, &mut out.unread) {
            Some((p, frame)) => {
                let layers = claddings(n, &p, &frame, &mut out.unread);
                // The front layers go up from the panel one after another, the back ones down.
                let (mut front, mut back) = (out.panels.len(), out.panels.len());
                let stack = out.layers.len();
                for (i, (_, f)) in layers.iter().enumerate() {
                    let this = out.panels.len() + 1 + i;
                    if (0..3).map(|k| (f.t[k] - frame.t[k]) * f.r[k][2]).sum::<f64>() > 0.0 {
                        out.layers.push((front, this));
                        front = this;
                    } else {
                        out.layers.insert(stack, (this, back));
                        back = this;
                    }
                }
                for (p, frame) in std::iter::once((p, frame)).chain(layers) {
                    out.panels.push(p);
                    frames.push(frame);
                    out.panel_block.push(block);
                }
            }
            None => out.skipped.push(n.str("Name").unwrap_or_default().to_string()),
        }
    }
    for c in &n.children {
        walk(c, out, frames, &xf, block);
    }
}

/// Panel and its coordinate frame (origin at the contour bounding-box corner, as for `segs`).
fn panel(n: &Node, xf: &Xform, unread: &mut Vec<String>) -> Option<(Panel, Xform)> {
    let segs = contour::parse(n.blob("Contour")?)?;
    let (lo, hi) = contour::bounds(&segs)?;
    // The contour lies in the panel XY plane, thickness goes along +Z (checked on a cabinet: shelves sit between side panels).
    let mut segs: Vec<Seg> = segs.iter().map(|s| contour::moved(s, [-lo[0], -lo[1]])).collect();
    let edges = n
        .get("Butts")
        .map(|b| &b.children[..])
        .unwrap_or_default()
        .iter()
        .filter_map(|b| {
            Some(Edge {
                material: b.str("Mat").unwrap_or_default().to_string(),
                thickness: b.f64("Thick").unwrap_or(0.0),
                width: b.f64("Width").unwrap_or(0.0),
                allowance: b.f64("Allowance").unwrap_or(0.0),
                clip: matches!(b.get("Clip").map(|c| &c.value), Some(Value::True)),
                segment: b.int("Elem")? as usize,
            })
        })
        .collect();
    let frame = Xform { r: xf.r, t: xf.apply([lo[0], lo[1], 0.0]) };
    let cuts = cuts(n, lo, n.f64("Thick").unwrap_or(0.0), &mut segs, unread);
    let panel = Panel {
        name: n.str("Name").unwrap_or_default().to_string(),
        pos: n.str("ArtPos").unwrap_or_default().to_string(),
        designation: n.str("Des").unwrap_or_default().to_string(),
        material: n.str("Mat").unwrap_or_default().to_string(),
        thickness: n.f64("Thick").unwrap_or(0.0),
        segs,
        size: (hi[0] - lo[0], hi[1] - lo[1]),
        texture: texture(n),
        edges,
        frame: Some(Frame { origin: frame.t, x: col(&frame, 0), y: col(&frame, 1), z: col(&frame, 2) }),
        holes: cuts.holes,
        grooves: cuts.grooves,
        millings: cuts.millings,
    };
    Some((panel, frame))
}

#[derive(Default)]
struct Cuts {
    holes: Vec<Hole>,
    grooves: Vec<Groove>,
    millings: Vec<Milling>,
}

/// A plain groove: straight, with a rectangular profile.
fn plain(path: &[Seg], profile: &[Seg]) -> bool {
    let along_axis = |s: &Seg| matches!(s, Seg::Line { a, b } if (a[0] - b[0]).abs() < EPS || (a[1] - b[1]).abs() < EPS);
    matches!(path, [Seg::Line { .. }]) && profile.len() == 4 && profile.iter().all(along_axis)
}

/// The largest drill, for hinge cups: a wider round pocket is milled.
const DRILL: f64 = 35.0;

/// "Worktop: K-TOP" for the list of what was not read.
fn cut_name(panel: &Node, cut: &str) -> String {
    let text = |k: &str| panel.str(k).unwrap_or_default().trim();
    [text("ArtPos"), text("Name")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ") + ": " + if cut.trim().is_empty() { "—" } else { cut.trim() }
}

/// Adds a cutout to a contour if it lies inside and does not touch its sides.
fn cutout(segs: &mut Vec<Seg>, hole: &[Seg]) -> bool {
    let all: Vec<Seg> = segs.iter().chain(hole).copied().collect();
    let ok = contour::gap(segs, hole) > EPS && contour::validate(&all).is_ok();
    if ok {
        *segs = all;
    }
    ok
}

/// Milling of a panel (`Cuts`), its contour starting at `lo`. Through pockets become cutouts of the contour, round ones — holes.
fn cuts(n: &Node, lo: [f64; 2], thick: f64, segs: &mut Vec<Seg>, unread: &mut Vec<String>) -> Cuts {
    let mut out = Cuts::default();
    let home = |s: Vec<Seg>| -> Vec<Seg> { s.iter().map(|s| contour::moved(s, [-lo[0], -lo[1]])).collect() };
    for c in n.get("Cuts").map(|c| &c.children[..]).unwrap_or_default() {
        let name = c.str("Name").unwrap_or_default().to_string();
        let read = |k: &str| c.blob(k).and_then(contour::parse);
        if ["Contour", "Trajectory"].iter().any(|k| c.blob(k).is_some_and(|b| contour::parse(b).is_none())) {
            unread.push(cut_name(n, &name));
            continue;
        }
        let profile = read("Contour").unwrap_or_default();
        if c.int("Type") == Some(2) {
            let (profile, depth) = (home(profile), c.f64("Thickness").unwrap_or(0.0));
            if profile.is_empty() || depth.abs() < EPS {
                continue;
            }
            if depth.abs() >= thick - EPS {
                // Across the panel's edge or up to it it is not a cutout: left as it is.
                if cutout(segs, &profile) {
                    continue;
                }
            } else if let [Seg::Circle { c, r }] = profile[..]
                && 2.0 * r <= DRILL + EPS
            {
                let (z, dir) = if depth < 0.0 { (thick, -1.0) } else { (0.0, 1.0) };
                out.holes.push(Hole { pos: [c[0], c[1], z], dir: [0.0, 0.0, dir], diameter: 2.0 * r, depth: depth.abs() });
                continue;
            }
            out.millings.push(Milling { name, path: Vec::new(), profile, depth });
            continue;
        }
        let path = home(read("Trajectory").unwrap_or_default());
        // Bazis keeps traces of zero size.
        let Some((plo, phi)) = contour::bounds(&profile).filter(|(lo, hi)| hi[0] - lo[0] > EPS && hi[1] - lo[1] > EPS) else { continue };
        match path[..] {
            [Seg::Line { a, b }] if plain(&path, &profile) => out.grooves.push(Groove { name, path: [a, b], across: [plo[0], phi[0]], z: [plo[1], phi[1]] }),
            [] => {}
            _ => out.millings.push(Milling { name, path, profile, depth: 0.0 }),
        }
    }
    out
}

fn texture(n: &Node) -> Texture {
    match n.int("TexDir") {
        Some(1) => Texture::Horizontal,
        Some(2) => Texture::Vertical,
        _ => Texture::Default,
    }
}

/// Face cladding (`Plastics/Plastic`) this thick is a board, a part of its own; a thinner one is film, veneer, paint or plastic.
const CLADDING_BOARD: f64 = 3.0;

const OVERRUN: f64 = 1.0;

/// Boards glued on the faces of a panel (a double worktop 16+16): Bazis cuts them as parts "1a", "1b". Such a part is as large
/// as the panel's blank and has no edge banding: the panel's own banding covers all the layers.
fn claddings(n: &Node, base: &Panel, frame: &Xform, unread: &mut Vec<String>) -> Vec<(Panel, Xform)> {
    // The panel without its own through pockets: how far those go into a layer is decided below.
    let whole = Panel { segs: base.segs[..n.blob("Contour").and_then(contour::parse).map_or(0, |s| s.len()).min(base.segs.len())].to_vec(), ..base.clone() };
    let base_lo = n.blob("Contour").and_then(contour::parse).and_then(|s| contour::bounds(&s)).map_or([0.0; 2], |b| b.0);
    // Thickness already glued on the front and on the back.
    let mut glued = [0.0; 2];
    let mut out = Vec::new();
    for c in n.get("Plastics").map(|p| &p.children[..]).unwrap_or_default() {
        let thickness = c.f64("Thick").unwrap_or(0.0);
        let back = c.int("Side") == Some(1);
        let under = glued[usize::from(back)];
        glued[usize::from(back)] += thickness;
        if thickness < CLADDING_BOARD {
            continue;
        }
        let z = if back { -under - thickness } else { base.thickness + under };
        // Banding wider than a contour's side: the layer stays as large as the panel.
        let mut segs = whole.contour_without(Edge::trim).unwrap_or_else(|_| whole.segs.clone());
        let Some((lo, hi)) = contour::bounds(&segs) else { continue };
        let sh = |p: [f64; 2]| [p[0] - lo[0], p[1] - lo[1]];
        for c in n.get("Cuts").map(|c| &c.children[..]).unwrap_or_default() {
            let Some(contour) = c.blob("Contour").and_then(contour::parse) else { continue };
            let Some((clo, chi)) = contour::bounds(&contour) else { continue };
            let pocket = c.int("Type") == Some(2);
            let [from, to] = match c.f64("Thickness").unwrap_or(0.0) {
                depth if pocket && depth < 0.0 => [base.thickness + depth, base.thickness],
                depth if pocket => [0.0, depth],
                _ => [clo[1], chi[1]],
            };
            // It opens on the face under the layer: from which face Bazis counts it then is not known.
            let opens = match c.f64("Thickness").unwrap_or(0.0) {
                depth if pocket => (depth > 0.0) == back,
                _ if back => from.abs() < EPS,
                _ => (to - base.thickness).abs() < EPS,
            };
            if under == 0.0 && opens {
                unread.push(cut_name(n, c.str("Name").unwrap_or_default()));
                continue;
            }
            // How deep it goes into the layer, which lies from z to z + thickness. Plain grooves are carried over below.
            let straight = plain(&c.blob("Trajectory").and_then(contour::parse).unwrap_or_default(), &contour);
            let into = if straight && !pocket { 0.0 } else { to.min(z + thickness) - from.max(z) };
            if into <= OVERRUN {
                continue;
            }
            let home: Vec<Seg> = contour.iter().map(|s| contour::moved(s, [-base_lo[0], -base_lo[1]])).collect();
            if !(pocket && into >= thickness - EPS && cutout(&mut segs, &home)) {
                unread.push(cut_name(n, c.str("Name").unwrap_or_default()));
            }
        }
        let letter = char::from(b'a' + (out.len() as u8).min(25));
        let mark = |s: &str| if s.trim().is_empty() { String::new() } else { format!("{}{letter}", s.trim()) };
        // Grooves deeper than the panel go on into the layer; up to 1 mm is only the overrun of the profile past the face.
        let grooves = base.grooves.iter().map(|g| Groove { path: g.path.map(sh), z: g.z.map(|v| v - z), ..g.clone() }).filter(|g| g.z[1] > OVERRUN && g.z[0] < thickness - OVERRUN).collect();
        let xf = Xform { r: frame.r, t: frame.apply([lo[0], lo[1], z]) };
        let panel = Panel {
            pos: mark(&base.pos),
            designation: mark(&base.designation),
            material: c.str("Mat").unwrap_or_default().to_string(),
            thickness,
            segs: segs.iter().map(|s| contour::moved(s, [-lo[0], -lo[1]])).collect(),
            size: (hi[0] - lo[0], hi[1] - lo[1]),
            texture: texture(c),
            edges: Vec::new(),
            frame: Some(Frame { origin: xf.t, x: col(&xf, 0), y: col(&xf, 1), z: col(&xf, 2) }),
            holes: Vec::new(),
            grooves,
            millings: Vec::new(),
            name: base.name.clone(),
        };
        out.push((panel, xf));
    }
    out
}

/// Parts-list row: identical parts merged into one position.
#[derive(Debug, Clone, PartialEq)]
pub struct SpecRow {
    pub panel: Panel,
    pub count: usize,
}

/// Grouping by material, position number, name, sizes and edge banding.
pub fn spec(panels: &[Panel]) -> Vec<SpecRow> {
    let key = |p: &Panel| {
        let (l, w) = p.cut_size();
        let edges: Vec<_> = p.edges.iter().map(|e| (format!("{:?}", p.side(e)), e.material.clone(), mm(e.thickness))).collect();
        (p.material.clone(), mm(p.thickness), p.pos.clone(), p.name.clone(), mm(l), mm(w), p.grain(), edges)
    };
    let mut rows: Vec<SpecRow> = Vec::new();
    for p in panels {
        match rows.iter_mut().find(|r| key(&r.panel) == key(p)) {
            Some(r) => r.count += 1,
            None => rows.push(SpecRow { panel: p.clone(), count: 1 }),
        }
    }
    rows.sort_by(|a, b| {
        (&a.panel.material, pos_num(&a.panel.pos), &a.panel.name).cmp(&(&b.panel.material, pos_num(&b.panel.pos), &b.panel.name))
    });
    rows
}

/// "Multi-purpose cutouts" of a Bazis model (Type 4006) not applied to its panels yet. It is a tool: the panels are whole until
/// "Apply cutouts to panels", then the object is gone and the panels have the cuts. How many there are.
pub fn cutters(file: &File) -> usize {
    fn walk(n: &Node) -> usize {
        usize::from(n.int("Type") == Some(4006)) + n.children.iter().map(walk).sum::<usize>()
    }
    file.section("Document").and_then(|d| d.get("Model")).map_or(0, walk)
}

/// Bazis model hardware: (name `Name\rArticle`, quantity), by name.
/// Counts fasteners (3001) and purchased items (4001, 4004) — a purchased item as a whole, without its contents.
/// Objects with the `BazisFlags & 2` flag and everything inside them are excluded from the estimate — checked against the estimate
/// `reference/pairs/sanuzly` (this excludes, e.g., hinge cups inside hinge blocks).
pub fn hardware(file: &File) -> Vec<(String, usize)> {
    fn walk(n: &Node, out: &mut Vec<(String, usize)>, excluded: bool) {
        let ty = n.int("Type");
        let excluded = excluded || (ty.is_some() && n.int("BazisFlags").is_some_and(|f| f & 2 != 0));
        if matches!(ty, Some(3001 | 4001 | 4004)) && !excluded {
            let name = n.str("Name").map(str::to_string).unwrap_or_else(|| crate::i18n::t("Unnamed"));
            match out.iter_mut().find(|(m, _)| *m == name) {
                Some(row) => row.1 += 1,
                None => out.push((name, 1)),
            }
            if ty != Some(3001) {
                return;
            }
        }
        for c in &n.children {
            walk(c, out, excluded);
        }
    }
    let mut out = Vec::new();
    if let Some(model) = file.section("Document").and_then(|d| d.get("Model")) {
        walk(model, &mut out, false);
    }
    out.sort();
    out
}

/// Material usage row, as in the Bazis cost estimate.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialRow {
    /// Material in `Name\rArticle` format.
    pub material: String,
    /// Unit as in Russian output: m² for panels, m for edge banding.
    pub unit: &'static str,
    pub coef: f64,
    pub qty: f64,
    /// Without the coefficient: m² of parts, m of edge banding, pieces.
    pub net: f64,
    /// Price per unit; 0 — not set.
    pub price: f64,
    /// Weight of the parts, kg (boards with a known weight per m²); 0 — not known.
    pub weight: f64,
}

/// Material usage: panels — sum of bounding boxes (m²), edge banding — length of banded segments (m);
/// multiplied by the material coefficient and rounded up: m² to 0.1, m to a whole number.
/// Checked against the Bazis estimate `reference/pairs/sanuzly`.
pub fn materials(panels: &[Panel], coef: impl Fn(&str) -> f64) -> Vec<MaterialRow> {
    let mut sums: Vec<(String, &'static str, f64)> = Vec::new();
    let mut add = |m: &str, unit: &'static str, v: f64| match sums.iter_mut().find(|(n, u, _)| n == m && *u == unit) {
        Some(row) => row.2 += v,
        None => sums.push((m.to_string(), unit, v)),
    };
    for p in panels {
        add(&p.material, "m²", p.size.0 * p.size.1 / 1e6);
        for e in p.edges.iter().filter(|e| e.thickness > 0.0) {
            add(&e.material, "m", p.segs.get(e.segment).map_or(0.0, contour::length) / 1e3);
        }
    }
    let mut rows: Vec<MaterialRow> = sums
        .into_iter()
        .map(|(material, unit, v)| {
            let k = coef(&material);
            // Drop float noise before rounding up: 2.0000000001 → 2.0.
            let up = |x: f64, step: f64| ((x / step - 1e-9).ceil() * step * 1e6).round() / 1e6;
            let qty = if unit == "m" { up(v * k, 1.0) } else { up(v * k, 0.1) };
            MaterialRow { material, unit, coef: k, qty, net: v, price: 0.0, weight: 0.0 }
        })
        .collect();
    rows.sort_by(|a, b| a.material.cmp(&b.material));
    rows
}

/// Size comparison to 0.01 mm (models have noise like 1868.0000000001).
fn mm(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

fn pos_num(s: &str) -> (u64, String) {
    // "1a", a layer glued on part 1, goes right after it.
    let digits: String = s.trim().chars().take_while(char::is_ascii_digit).collect();
    (digits.parse().unwrap_or(u64::MAX), s.to_string())
}

/// Material name without the article number.
pub fn material_name(m: &str) -> &str {
    m.split('\r').next().unwrap_or(m)
}

/// Node value — only for debug output of the tree.
pub fn describe(v: &Value) -> String {
    match v {
        Value::Obj => String::new(),
        Value::Blob(b) => format!("<{} bytes>", b.len()),
        Value::Str(s) => format!("{s:?}"),
        v => format!("{v:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hole through a board goes on into the one glued behind it, on either side; a blind one stays.
    #[test]
    fn deep_holes_go_on_into_the_next_layer() {
        let board = |z: f64, shift: f64, holes: Vec<Hole>| Panel {
            name: String::new(),
            pos: String::new(),
            designation: String::new(),
            material: String::new(),
            thickness: 16.0,
            segs: Vec::new(),
            size: (100.0, 100.0),
            texture: Texture::Default,
            edges: Vec::new(),
            frame: Some(Frame::new([shift, shift, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])),
            holes,
            grooves: Vec::new(), millings: Vec::new(),
        };
        let hole = |x: f64, z: f64, dir: f64, depth: f64| Hole { pos: [x, 50.0, z], dir: [0.0, 0.0, dir], diameter: 5.0, depth };
        let one = |x: f64, z: f64, dir: f64, depth: f64| vec![hole(x, z, dir, depth)];
        let run = |below: Vec<Hole>, above: Vec<Hole>| {
            let mut p = [board(0.0, 0.0, below), board(16.0, 2.0, above)];
            pass_on(&mut p, &[(0, 1)]);
            p.map(|p| p.holes)
        };
        let [below, above] = run(vec![hole(30.0, 0.0, 1.0, 26.0), hole(60.0, 0.0, 1.0, 12.0)], Vec::new());
        assert_eq!((below.len(), above), (2, vec![Hole { pos: [28.0, 48.0, 0.0], ..hole(0.0, 0.0, 1.0, 10.0) }]));
        let [below, above] = run(Vec::new(), one(28.0, 16.0, -1.0, 32.0));
        assert_eq!((below, above.len()), (vec![Hole { pos: [30.0, 52.0, 16.0], ..hole(0.0, 16.0, -1.0, 16.0) }], 1));

        // Three boards with 1 mm of film on the lowest: through them all, up and down.
        let stack = |low: Vec<Hole>, high: Vec<Hole>| {
            let mut p = [board(0.0, 0.0, Vec::new()), board(-17.0, 0.0, low), board(16.0, 0.0, high)];
            pass_on(&mut p, &[(1, 0), (0, 2)]);
            p.map(|p| p.holes.iter().map(|h| h.depth).collect::<Vec<_>>())
        };
        assert_eq!(stack(one(30.0, 0.0, 1.0, 43.0), Vec::new()), [[26.0], [43.0], [10.0]]);
        assert_eq!(stack(Vec::new(), one(30.0, 16.0, -1.0, 43.0)), [[27.0], [10.0], [43.0]]);
    }

    fn node(name: &str, value: Value, children: Vec<Node>) -> Node {
        Node { name: name.into(), value, children }
    }

    fn rect(a: [f64; 2], b: [f64; 2]) -> Vec<Seg> {
        let q = [a, [b[0], a[1]], b, [a[0], b[1]]];
        (0..4).map(|i| Seg::Line { a: q[i], b: q[(i + 1) % 4] }).collect()
    }

    fn blob(segs: &[Seg]) -> Vec<u8> {
        crate::export::contour_blob(segs)
    }

    /// What Bazis keeps in a panel after cutouts are applied: a plain groove, pockets blind, round and through, a rounded edge.
    #[test]
    fn cuts_by_their_kind() {
        let cut = |ty: i32, depth: f64, contour: &[Seg], path: &[Seg]| {
            let c = vec![node("Type", Value::I32(ty), Vec::new()), node("Name", Value::Str("c".into()), Vec::new()), node("Thickness", Value::F64(depth), Vec::new()), node("Contour", Value::Blob(blob(contour)), Vec::new()), node("Trajectory", Value::Blob(blob(path)), Vec::new())];
            node("Cut", Value::Obj, c)
        };
        let edge = [Seg::Line { a: [100.0, 50.0], b: [600.0, 50.0] }];
        let rounding = [Seg::Line { a: [0.0, 13.0], b: [0.0, 16.0] }, Seg::Line { a: [0.0, 16.0], b: [3.0, 16.0] }, Seg::Arc { a: [3.0, 16.0], b: [0.0, 13.0], c: [3.0, 13.0], ccw: true }];
        let circle = |r: f64| [Seg::Circle { c: [300.0, 200.0], r }];
        let list = vec![
            cut(0, 0.0, &rect([10.0, 8.0], [14.0, 16.0]), &edge),
            cut(0, 0.0, &rounding, &edge),
            cut(2, 7.0, &rect([150.0, 100.0], [210.0, 120.0]), &[]),
            cut(2, -13.0, &circle(17.5), &[]),
            cut(2, 16.0, &circle(40.0), &[]),
            // Too wide for a drill.
            cut(2, 5.0, &circle(60.0), &[]),
            // Through, but across the edge or up to it: not a cutout.
            cut(2, 16.0, &rect([100.0, 150.0], [150.0, 250.0]), &[]),
            cut(2, 16.0, &rect([550.0, 150.0], [600.0, 250.0]), &[]),
            cut(2, -17.0, &rect([90.0, 300.0], [120.0, 340.0]), &[]),
            // A trace of zero size.
            cut(0, 0.0, &[], &edge),
        ];
        let n = node("Obj", Value::Obj, vec![node("Cuts", Value::Obj, list)]);
        let mut segs = rect([0.0, 0.0], [500.0, 300.0]);
        let got = cuts(&n, [100.0, 50.0], 16.0, &mut segs, &mut Vec::new());
        assert_eq!((got.grooves.len(), got.grooves[0].path, got.grooves[0].z), (1, [[0.0, 0.0], [500.0, 0.0]], [8.0, 16.0]));
        assert_eq!(got.holes, [Hole { pos: [200.0, 150.0, 16.0], dir: [0.0, 0.0, -1.0], diameter: 35.0, depth: 13.0 }]);
        assert_eq!((segs.len(), segs[4]), (5, Seg::Circle { c: [200.0, 150.0], r: 40.0 }));
        assert_eq!(got.millings.iter().map(|m| (m.path.len(), m.profile.len(), m.depth)).collect::<Vec<_>>(), [(1, 3, 0.0), (0, 4, 7.0), (0, 1, 5.0), (0, 4, 16.0), (0, 4, 16.0), (0, 4, -17.0)]);
        // A part standing in the pocket: it is 7 mm deep from the back.
        let g = &got.millings[1].envelopes(16.0)[0];
        assert!(g.contains([80.0, 60.0, 3.0], 0.0) && !g.contains([80.0, 60.0, 9.0], 0.0) && !g.contains([80.0, 80.0, 3.0], 0.0));
    }

    #[test]
    fn a_pocket_drilled_by_hardware_is_one_hole() {
        let h = |x: f64, depth: f64| Hole { pos: [x, 50.0, 16.0], dir: [0.0, 0.0, -1.0], diameter: 35.0, depth };
        let mut holes = vec![h(20.0, 13.0), h(80.0, 13.0), h(20.05, 12.5), h(50.0, 9.0)];
        merge_milled(&mut holes, 2);
        assert_eq!(holes, [h(80.0, 13.0), h(20.05, 13.0), h(50.0, 9.0)]);
    }

    /// A through pocket stops at the glue line, a deeper one goes through the layer too.
    #[test]
    fn pockets_of_a_glued_panel() {
        let run = |depth: f64| {
            let pocket = node("Cut", Value::Obj, vec![node("Type", Value::U8(2), Vec::new()), node("Name", Value::Str("P".into()), Vec::new()), node("Thickness", Value::F64(depth), Vec::new()), node("Contour", Value::Blob(blob(&rect([100.0, 100.0], [200.0, 150.0]))), Vec::new())]);
            let layer = node("Plastic", Value::Obj, vec![node("Thick", Value::F64(16.0), Vec::new()), node("Side", Value::U8(1), Vec::new())]);
            let n = node("Obj", Value::Obj, vec![node("Thick", Value::F64(16.0), Vec::new()), node("Contour", Value::Blob(blob(&rect([0.0, 0.0], [500.0, 300.0]))), Vec::new()), node("Cuts", Value::Obj, vec![pocket]), node("Plastics", Value::Obj, vec![layer])]);
            let mut unread = Vec::new();
            let (p, frame) = panel(&n, &IDENTITY, &mut unread).unwrap();
            let layer = claddings(&n, &p, &frame, &mut unread).remove(0).0;
            (p.segs.len(), layer.segs.len(), unread.len())
        };
        assert_eq!((run(-16.0), run(-32.0), run(-24.0)), ((8, 4, 0), (8, 8, 0), (8, 4, 1)));
        // From the glued face: told about.
        assert_eq!((run(7.0), run(32.0)), ((4, 4, 1), (8, 4, 1)));
    }

    /// Layers of a panel stand on both of its faces, film counts by its thickness only.
    #[test]
    fn claddings_become_parts() {
        let layer = |t: f64, back: bool| {
            let mut c = vec![node("Mat", Value::Str("Board".into()), Vec::new()), node("Thick", Value::F64(t), Vec::new())];
            if back {
                c.push(node("Side", Value::I32(1), Vec::new()));
            }
            node("Plastic", Value::Obj, c)
        };
        let contour = blob(&rect([0.0, 0.0], [500.0, 300.0]));
        let obj = node(
            "Obj",
            Value::Obj,
            vec![
                node("Type", Value::I32(TYPE_PANEL as i32), Vec::new()),
                node("ArtPos", Value::Str("7".into()), Vec::new()),
                node("Thick", Value::F64(18.0), Vec::new()),
                node("Contour", Value::Blob(contour), Vec::new()),
                node("Plastics", Value::Obj, vec![layer(0.5, false), layer(16.0, false), layer(10.0, true), layer(8.0, true)]),
            ],
        );
        let mut out = Extract::default();
        walk(&obj, &mut out, &mut Vec::new(), &IDENTITY, None);
        let got: Vec<_> = out.panels.iter().map(|p| (p.pos.as_str(), p.thickness, p.frame.unwrap().origin[2])).collect();
        assert_eq!(got, [("7", 18.0, 0.0), ("7a", 16.0, 18.5), ("7b", 10.0, -10.0), ("7c", 8.0, -18.0)]);
        assert_eq!((out.layers, out.panel_block.len()), (vec![(3, 2), (2, 0), (0, 1)], 4));
    }
}

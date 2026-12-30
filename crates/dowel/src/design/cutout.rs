//! Hardware let into its board: the opening a socket is dropped through. It belongs to the hardware (in its axes), so it
//! moves, turns and goes away with it; `drill` cuts it in the board the hardware stands on.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Furniture, Object, Part, Project, build, find_mut, furniture};
use crate::contour::{self, Seg};
use crate::geom::Frame;
use crate::panel::{Panel, Tri, WorldHole};

/// Free space around the body, mm: what the round openings drawn in the models have.
const GAP: f64 = 1.0;
/// The body is measured this deep under the face: clamps and wires below the board are not part of it.
const DEPTH: f64 = 15.0;

/// The opening, in the axes of the hardware model.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// Its middle on the face of the board.
    pub at: [f64; 3],
    /// Into the board.
    pub dir: [f64; 3],
    /// Along its first size.
    pub along: [f64; 3],
    pub size: [f64; 2],
    /// Of the rounded corners.
    #[serde(default)]
    pub radius: f64,
    /// A circle as wide as the first size.
    #[serde(default)]
    pub round: bool,
}

impl Cut {
    /// The widest rounding: a bit of every side stays straight.
    pub fn max_radius(&self) -> f64 {
        (self.size[0].min(self.size[1]) / 2.0 - 0.1).max(0.0)
    }

    /// As a hole of the model: `panel::assign` finds its board.
    fn hole(&self, f: &Frame) -> WorldHole {
        WorldHole { pos: f.apply(self.at), dir: f.dir(self.dir), diameter: 1.0, depth: f64::MAX }
    }

    /// The outline of the opening with its middle at `c`, its first size along the unit vector `u`.
    fn segs(&self, c: [f64; 2], u: [f64; 2]) -> Vec<Seg> {
        if self.round {
            return vec![Seg::Circle { c, r: self.size[0] / 2.0 }];
        }
        let corner = |x: f64, y: f64| {
            let (x, y) = (x * self.size[0] / 2.0, y * self.size[1] / 2.0);
            [c[0] + u[0] * x - u[1] * y, c[1] + u[1] * x + u[0] * y]
        };
        let p = [corner(-1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0)];
        let r = self.radius.min(self.max_radius());
        if r < 0.01 {
            return (0..4).map(|i| Seg::Line { a: p[i], b: p[(i + 1) % 4] }).collect();
        }
        // `r` from a corner towards another one.
        let step = |a: [f64; 2], b: [f64; 2]| {
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            [(b[0] - a[0]) / l * r, (b[1] - a[1]) / l * r]
        };
        let sides = |i: usize| {
            let (a, b, next) = (p[i], p[(i + 1) % 4], p[(i + 2) % 4]);
            let (back, on) = (step(b, a), step(b, next));
            let from = step(a, b);
            let end = [b[0] + back[0], b[1] + back[1]];
            let line = Seg::Line { a: [a[0] + from[0], a[1] + from[1]], b: end };
            [line, Seg::Arc { a: end, b: [b[0] + on[0], b[1] + on[1]], c: [end[0] + on[0], end[1] + on[1]], ccw: false }]
        };
        (0..4).flat_map(sides).collect()
    }
}

/// Cuts the opening of `f` in its board; `false` if it stands on none or the opening does not fit there. `before` — how
/// many holes the panels had before this hardware: its own ones inside the opening are marks for it and go.
pub(super) fn apply(panels: &mut [Panel], before: &[usize], cut: &Cut, at: &Frame) -> bool {
    let count: Vec<usize> = panels.iter().map(|p| p.holes.len()).collect();
    if crate::panel::assign(panels, &[cut.hole(at)]) > 0 {
        return false;
    }
    let Some(i) = (0..panels.len()).find(|&i| panels[i].holes.len() > count[i]) else { return false };
    let panel = &mut panels[i];
    let (Some(h), Some(frame)) = (panel.holes.pop(), panel.frame) else { return false };
    let along = at.dir(cut.along);
    let u = [frame.x, frame.y].map(|a| (0..3).map(|k| a[k] * along[k]).sum::<f64>());
    // Turned off the face, it is not an opening of this board any more.
    if h.dir[2].abs() < 1.0 - 1e-6 || (u[0].hypot(u[1]) - 1.0).abs() > 1e-6 {
        return false;
    }
    let segs = cut.segs([h.pos[0], h.pos[1]], u);
    let Some(all) = contour::with_cutout(&panel.segs, &segs) else { return false };
    panel.segs = all;
    let mut k = 0;
    panel.holes.retain(|h| {
        k += 1;
        k <= before[i] || h.dir[2].abs() < 1.0 - 1e-6 || !contour::holds(&segs, [h.pos[0], h.pos[1]])
    });
    true
}

/// The opening for a model standing at `at` in one of `parts`: the board it goes through that is nearest to its rim, and the
/// size of its body in it.
fn find(f: &Furniture, at: &Frame, mesh: &[Tri], parts: &[Part]) -> Result<Cut, String> {
    let corners: Vec<[f64; 3]> = (0..8).map(|c| at.apply(std::array::from_fn(|k| if c >> k & 1 == 0 { f.lo[k] } else { f.hi[k] }))).collect();
    let into = f.holes.first().map(|h| at.dir(h.dir));
    let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
    let axes = [at.x, at.y, at.z];
    // (how far the rim is from the face, the part, whether the model goes in from the face at Z = 0, its axis across the part)
    let through = parts.iter().filter_map(|p| {
        let (frame, t) = (p.panel.frame?, p.panel.thickness);
        // Standing straight on it: not a drawer side the body runs along, not leaning.
        let across = (0..3).find(|&k| dot(axes[k], frame.z).abs() > 1.0 - 1e-6)?;
        let along = into.map_or(0.0, |d| dot(d, frame.z));
        if into.is_some() && along.abs() < 0.9 {
            return None;
        }
        let local: Vec<[f64; 3]> = corners.iter().map(|c| frame.local(*c)).collect();
        let range = |k: usize| local.iter().fold((f64::MAX, f64::MIN), |r, c| (r.0.min(c[k]), r.1.max(c[k])));
        let ((x0, x1), (y0, y1), (z0, z1)) = (range(0), range(1), range(2));
        let over = |lo: f64, hi: f64, size: f64| (0.0..=size).contains(&((lo + hi) / 2.0));
        if z0 > 1.0 || z1 < t - 1.0 || !over(x0, x1, p.panel.size.0) || !over(y0, y1, p.panel.size.1) {
            return None;
        }
        let (below, above) = (-z0, z1 - t);
        let from_zero = if into.is_some() { along > 0.0 } else { below < above };
        Some((if from_zero { below } else { above }.abs(), p, frame, from_zero, across))
    });
    let (_, part, frame, from_zero, across) = through.min_by(|a, b| a.0.total_cmp(&b.0)).ok_or("the model does not go through any panel: put it on the panel first")?;
    let t = part.panel.thickness;
    // Depth under the face the rim lies on.
    let deep = |z: f64| if from_zero { z } else { t - z };
    let (top, bottom) = (1.0, DEPTH.min(t));
    // Measured along the model's own axes: it may be turned on the board.
    let (u, v) = ((across + 1) % 3, (across + 2) % 3);
    let (u, v) = (u.min(v), u.max(v));
    let mut body: Vec<[f64; 2]> = Vec::new();
    for tri in mesh {
        let p = tri.map(|q| q.map(f64::from));
        for i in 0..3 {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            let (da, db) = (deep(frame.local(at.apply(a))[2]), deep(frame.local(at.apply(b))[2]));
            // The part of this side between the two depths.
            let cross = |d: f64| if (db - da).abs() < 1e-9 { 0.0 } else { ((d - da) / (db - da)).clamp(0.0, 1.0) };
            for s in [0.0, 1.0, cross(top), cross(bottom)] {
                if (top - 1e-6..=bottom + 1e-6).contains(&(da + (db - da) * s)) {
                    body.push([a[u] + (b[u] - a[u]) * s, a[v] + (b[v] - a[v]) * s]);
                }
            }
        }
    }
    if body.is_empty() {
        return Err("the model has no body inside the panel: it cannot be let in".into());
    }
    let range = |k: usize| body.iter().fold((f64::MAX, f64::MIN), |r, p| (r.0.min(p[k]), r.1.max(p[k])));
    let ((x0, x1), (y0, y1)) = (range(0), range(1));
    let (c, w, h) = ([(x0 + x1) / 2.0, (y0 + y1) / 2.0], x1 - x0, y1 - y0);
    let far = body.iter().map(|p| (p[0] - c[0]).hypot(p[1] - c[1])).fold(0.0, f64::max);
    let round = (w - h).abs() < 0.5 && far < w / 2.0 * 1.03;
    // A rounded corner stands short of the sharp one by (2 − √2) radii in x + y.
    let reach = body.iter().map(|p| (p[0] - c[0]).abs() + (p[1] - c[1]).abs()).fold(0.0, f64::max);
    let corner = ((w + h) / 2.0 - reach) / (2.0 - std::f64::consts::SQRT_2);
    // Down to whole mm (0.1 is noise of the model): a smaller radius never presses on the body.
    let radius = if round || corner < 0.5 { 0.0 } else { (corner + GAP + 0.1).floor() };
    // Whole mm; what is left over a round number is noise of the model.
    let size = [w, h].map(|v| (v + 2.0 * GAP - 0.05).ceil());
    let mut middle = [0.0; 3];
    (middle[u], middle[v]) = (c[0], c[1]);
    let on = frame.local(at.apply(middle));
    let face = frame.apply([on[0], on[1], if from_zero { 0.0 } else { t }]);
    let dir = axes.map(|a| dot(a, frame.z) * if from_zero { 1.0 } else { -1.0 });
    let along = std::array::from_fn(|k| if k == u { 1.0 } else { 0.0 });
    let cut = Cut { at: at.local(face), dir, along, size, radius, round };
    Ok(Cut { radius: radius.min(cut.max_radius()), ..cut })
}

/// `furniture.cut {id, size?, radius?, round?, remove?}`.
pub(super) fn command(pr: &mut Project, p: &Value) -> Result<Value, String> {
    #[derive(Deserialize)]
    struct Args {
        id: u32,
        size: Option<[f64; 2]>,
        radius: Option<f64>,
        round: Option<bool>,
        #[serde(default)]
        remove: bool,
    }
    let a: Args = serde_json::from_value(p.clone()).map_err(|e| format!("furniture.cut: {e}"))?;
    let (f, at) = furniture(pr).into_iter().find(|(f, _)| f.id == a.id && !f.source.is_empty() || f.id == a.id && f.cut.is_some()).ok_or_else(|| format!("no hardware model {}", a.id))?;
    let mut cut = None;
    if !a.remove {
        let mut c = match f.cut {
            Some(c) => c,
            None => {
                let model = crate::library::read(std::path::Path::new(&f.source))?;
                find(&f, &at, &model.mesh, &build(pr)?)?
            }
        };
        if let Some(size) = a.size {
            if !size.iter().all(|v| v.is_finite() && *v >= 1.0) {
                return Err(format!("cut-out size {size:?}: at least 1 mm"));
            }
            c.size = size;
            c.radius = c.radius.min(c.max_radius());
        }
        if let Some(r) = a.radius {
            if !(0.0..=c.max_radius()).contains(&r) {
                return Err(format!("corner radius {r} must be less than half the cut-out"));
            }
            c.radius = r;
        }
        c.round = a.round.unwrap_or(c.round);
        cut = Some(c);
    }
    let Some(Object::Furniture(own)) = find_mut(&mut pr.objects, a.id) else { return Err(format!("no hardware model {}", a.id)) };
    own.cut = cut;
    let Some(c) = cut else { return Ok(Value::Null) };
    if uncut(pr).contains(&a.id) {
        return Err("the cut-out does not fit: it goes over the edge of the panel, meets another cut-out, or the opening is there already".into());
    }
    Ok(json!({ "size": c.size, "radius": c.radius, "round": c.round }))
}

/// Hardware whose opening is not cut where it stands now.
pub fn uncut(p: &Project) -> Vec<u32> {
    if furniture(p).iter().all(|(f, _)| f.cut.is_none()) {
        return Vec::new();
    }
    super::drilled(p).map_or(Vec::new(), |(_, d)| d.uncut)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Session;

    /// A box `lo`..`hi` as triangles.
    fn block(lo: [f32; 3], hi: [f32; 3]) -> Vec<Tri> {
        let v = |c: usize| std::array::from_fn(|k| if c >> k & 1 == 0 { lo[k] } else { hi[k] });
        [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]].iter().flat_map(|q| [[v(q[0]), v(q[1]), v(q[2])], [v(q[0]), v(q[2]), v(q[3])]]).collect()
    }

    /// A rectangular socket: a 240×118 rim on the worktop, a 236×110 body under it, a wide clamp deeper down.
    fn kitchen() -> (Session, Vec<Tri>) {
        let mut s = Session::new(Project::new("Socket"));
        s.execute("material.add", &json!({ "name": "Top", "thickness": 38 })).unwrap();
        s.execute("countertop.add", &json!({ "material": "Top", "length": 1000, "depth": 600, "position": [0, 800, 0] })).unwrap();
        let mark = WorldHole { pos: [0.0; 3], dir: [0.0, 0.0, -1.0], diameter: 5.0, depth: 6.0 };
        s.project.objects.push(Object::Furniture(Furniture {
            id: 50, name: "Socket".into(), kind: String::new(), source: String::new(),
            // Model's Z looks up out of the worktop.
            frame: Frame { origin: [400.0, 838.0, 300.0], x: [1.0, 0.0, 0.0], y: [0.0, 0.0, -1.0], z: [0.0, 1.0, 0.0] },
            holes: vec![mark], lo: [-150.0, -59.0, -72.0], hi: [150.0, 59.0, 3.0], cut: None,
        }));
        let mesh = [block([-120.0, -59.0, 0.0], [120.0, 59.0, 3.0]), block([-118.0, -55.0, -72.0], [118.0, 55.0, 0.0]), block([-150.0, -10.0, -30.0], [150.0, 10.0, -25.0])].concat();
        (s, mesh)
    }

    fn opening(s: &Session) -> Option<([f64; 2], [f64; 2])> {
        let p = &build(&s.project).unwrap()[0].panel;
        let (lo, hi) = contour::bounds(p.segs.get(4..)?)?;
        let f = p.frame.unwrap();
        let (a, b) = (f.apply([lo[0], lo[1], 0.0]), f.apply([hi[0], hi[1], 0.0]));
        let round = |v: f64| (v * 1e6).round() / 1e6;
        Some(([round(a[0].min(b[0])), round(a[2].min(b[2]))], [round((a[0] - b[0]).abs()), round((a[2] - b[2]).abs())]))
    }

    #[test]
    fn a_socket_is_let_into_the_worktop() {
        let (mut s, mesh) = kitchen();
        let (f, at) = furniture(&s.project).remove(0);
        let cut = find(&f, &at, &mesh, &build(&s.project).unwrap()).unwrap();
        assert_eq!((cut.size, cut.radius, cut.round), ([238.0, 112.0], 0.0, false), "the body and 1 mm around, not the rim or the clamp");
        assert_eq!(build(&s.project).unwrap()[0].panel.holes.len(), 1);
        let Some(Object::Furniture(own)) = find_mut(&mut s.project.objects, 50) else { panic!() };
        own.cut = Some(cut);
        assert_eq!(opening(&s), Some(([281.0, 244.0], [238.0, 112.0])));
        assert!(build(&s.project).unwrap()[0].panel.holes.is_empty(), "the mark in the opening is not drilled");
        // It goes with the socket and turns with it.
        s.execute("object.move", &json!({ "ids": [50], "d": [100, 0, 0] })).unwrap();
        assert_eq!(opening(&s), Some(([381.0, 244.0], [238.0, 112.0])));
        s.execute("object.rotate", &json!({ "ids": [50], "axis": "y", "angle": 90, "center": [500, 838, 300] })).unwrap();
        assert_eq!(opening(&s), Some(([444.0, 181.0], [112.0, 238.0])));
        // The size by its data sheet; a wrong one is refused and nothing changes.
        s.execute("furniture.cut", &json!({ "id": 50, "size": [237, 111] })).unwrap();
        assert_eq!(opening(&s).unwrap().1, [111.0, 237.0]);
        assert!(s.execute("furniture.cut", &json!({ "id": 50, "size": [700, 111] })).is_err());
        assert_eq!(opening(&s).unwrap().1, [111.0, 237.0]);
        // Over the edge there is no opening, and it is known which one; back on the board it is there again.
        s.execute("object.move", &json!({ "ids": [50], "d": [0, 0, 250] })).unwrap();
        assert_eq!((opening(&s), uncut(&s.project)), (None, vec![50]));
        s.execute("undo", &json!({})).unwrap();
        assert!(opening(&s).is_some() && uncut(&s.project).is_empty());
        s.execute("furniture.cut", &json!({ "id": 50, "remove": true })).unwrap();
        assert_eq!((opening(&s), build(&s.project).unwrap()[0].panel.holes.len()), (None, 1));
        s.execute("undo", &json!({})).unwrap();
        s.execute("object.remove", &json!({ "ids": [50] })).unwrap();
        assert_eq!(opening(&s), None);
    }

    /// The corners are rounded like the body's: a sharp one would look out from under the rim.
    #[test]
    fn corners_are_rounded_like_the_body() {
        let (mut s, _) = kitchen();
        let (f, at) = furniture(&s.project).remove(0);
        let mesh: Vec<Tri> = (0..64)
            .map(|k| {
                let a = std::f32::consts::TAU * (k as f32 + 0.5) / 64.0;
                let p = [a.cos() * 12.0 + 106.0 * a.cos().signum(), a.sin() * 12.0 + 43.0 * a.sin().signum()];
                [[p[0], p[1], 0.0], [p[0], p[1], -60.0], [0.0, 0.0, -60.0]]
            })
            .collect();
        let cut = find(&f, &at, &mesh, &build(&s.project).unwrap()).unwrap();
        assert_eq!((cut.size, cut.radius), ([238.0, 112.0], 13.0));
        let Some(Object::Furniture(own)) = find_mut(&mut s.project.objects, 50) else { panic!() };
        own.cut = Some(cut);
        assert_eq!(opening(&s), Some(([281.0, 244.0], [238.0, 112.0])));
        let segs = build(&s.project).unwrap()[0].panel.segs.clone();
        assert_eq!(segs[4..].iter().filter(|s| matches!(s, Seg::Arc { .. })).count(), 4);
        let area = 238.0 * 112.0 - (4.0 - std::f64::consts::PI) * 169.0;
        assert!((contour::enclosed(&segs[4..]) - area).abs() < 3.0, "round outwards, not inwards");
        // Made narrower, the rounding is as wide as it can be; undo brings both back.
        let narrow = s.execute("furniture.cut", &json!({ "id": 50, "size": [238, 20] })).unwrap();
        assert_eq!(narrow["radius"], json!(9.9));
        assert!(s.execute("furniture.cut", &json!({ "id": 50, "size": [0.01, 100] })).is_err());
        s.execute("undo", &json!({})).unwrap();
        s.execute("furniture.cut", &json!({ "id": 50, "radius": 0 })).unwrap();
        assert_eq!(build(&s.project).unwrap()[0].panel.segs.len(), 8);
        assert!(s.execute("furniture.cut", &json!({ "id": 50, "radius": 60 })).is_err());
    }

    #[test]
    fn a_round_body_and_no_board() {
        let (s, _) = kitchen();
        let (f, at) = furniture(&s.project).remove(0);
        let side = |k: usize| { let a = std::f32::consts::TAU * k as f32 / 64.0; [50.0 * a.cos(), 50.0 * a.sin()] };
        let mesh: Vec<Tri> = (0..64).map(|k| { let (a, b) = (side(k), side(k + 1)); [[a[0], a[1], 0.0], [b[0], b[1], 0.0], [a[0], a[1], -60.0]] }).collect();
        let cut = find(&f, &at, &mesh, &build(&s.project).unwrap()).unwrap();
        assert_eq!((cut.size[0], cut.round), (102.0, true));
        // Turned on the worktop before it is let in: the same size, turned with it.
        let (sin, cos) = 0.5f64.sin_cos();
        let turned = Frame { x: [cos, 0.0, sin], y: [sin, 0.0, -cos], ..at };
        let (_, mesh_box) = kitchen();
        let cut = find(&f, &turned, &mesh_box, &build(&s.project).unwrap()).unwrap();
        assert_eq!((cut.size, turned.dir(cut.along)), ([238.0, 112.0], turned.x));
        // A drawer side under the worktop that the body runs into is not its board; a leaning model has none.
        let mut low = Session::new(s.project.clone());
        low.execute("panel.add", &json!({ "material": "Top", "plane": "vertical", "size": [500, 780], "position": [460, 0, 60] })).unwrap();
        let mut deep = f.clone();
        deep.lo[2] = -170.0;
        let cut = find(&deep, &at, &mesh_box, &build(&low.project).unwrap()).unwrap();
        assert!((at.dir(cut.dir)[1] + 1.0).abs() < 1e-9 && cut.size == [238.0, 112.0]);
        let leaning = Frame { y: [0.0, sin, -cos], z: [0.0, cos, sin], ..at };
        assert!(find(&f, &leaning, &mesh_box, &build(&s.project).unwrap()).is_err());
        let away = Frame { origin: [400.0, 1200.0, 300.0], ..at };
        assert!(find(&f, &away, &mesh, &build(&s.project).unwrap()).is_err());
    }
}

//! Object actions (as in ch. 14 of the Bazis manual): move, rotate, mirror, array copy,
//! delete; creating and exploding blocks. An object is a template (cabinet, corner unit, countertop) or
//! a tree object (panel, block). Rotate and mirror apply only to tree objects: explode a template first.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Block, FreePanel, Object, Project, find_mut, remove};
use crate::contour::{self, Seg};
use crate::geom::Frame;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    ids: Vec<u32>,
    #[serde(default)]
    d: [f64; 3],
    #[serde(default)]
    axis: Option<char>,
    #[serde(default)]
    angle: f64,
    #[serde(default)]
    center: [f64; 3],
    #[serde(default)]
    at: f64,
    #[serde(default)]
    copy: bool,
    #[serde(default = "one")]
    count: u32,
    #[serde(default)]
    name: String,
}

fn one() -> u32 {
    1
}

fn axis_index(a: Option<char>) -> Result<usize, String> {
    match a.map(|c| c.to_ascii_lowercase()) {
        Some('x') => Ok(0),
        Some('y') => Ok(1),
        Some('z') => Ok(2),
        _ => Err("axis: \"x\", \"y\" or \"z\"".into()),
    }
}

/// Removes float noise: values within 1e-9 of an integer become integers
/// (a 90° rotation gives exact 0 and ±1, like axis-aligned parts).
fn clean(v: f64) -> f64 {
    let r = v.round();
    if (v - r).abs() < 1e-9 { r } else { v }
}

fn clean3(v: [f64; 3]) -> [f64; 3] {
    v.map(clean)
}

fn shift(pr: &mut Project, id: u32, d: [f64; 3]) -> Result<(), String> {
    let add = |p: &mut [f64; 3]| (0..3).for_each(|k| p[k] = clean(p[k] + d[k]));
    if let Some(c) = pr.cabinets.iter_mut().find(|c| c.id == id) {
        add(&mut c.position);
    } else if let Some(c) = pr.corners.iter_mut().find(|c| c.id == id) {
        add(&mut c.position);
    } else if let Some(c) = pr.countertops.iter_mut().find(|c| c.id == id) {
        add(&mut c.position);
    } else {
        /// The frame of the block the object is in, in the model's axes.
        fn home(list: &[Object], id: u32, at: &Frame) -> Option<Frame> {
            list.iter().find_map(|o| match o {
                _ if o.id() == id => Some(*at),
                Object::Block(b) => home(&b.children, id, &at.then(&b.frame)),
                _ => None,
            })
        }
        let home = home(&pr.objects, id, &Frame::IDENTITY).ok_or_else(|| format!("no object {id}"))?;
        // `d` is along the model's axes, the place is kept in those of the block.
        let turned = [home.x, home.y, home.z].map(|v| (0..3).map(|k| v[k] * d[k]).sum::<f64>());
        let origin = &mut tree_frame(pr, id)?.origin;
        *origin = std::array::from_fn(|k| clean(origin[k] + turned[k]));
    }
    Ok(())
}

/// Rotates a frame about axis `axis` by `deg` degrees around point `center`.
fn rotate_frame(f: &Frame, axis: usize, deg: f64, center: [f64; 3]) -> Frame {
    let (s, c) = deg.to_radians().sin_cos();
    let (s, c) = (clean(s), clean(c));
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let rot = |v: [f64; 3]| {
        let mut r = v;
        r[i] = c * v[i] - s * v[j];
        r[j] = s * v[i] + c * v[j];
        clean3(r)
    };
    let rel = std::array::from_fn(|k| f.origin[k] - center[k]);
    let o = rot(rel);
    Frame { origin: clean3(std::array::from_fn(|k| o[k] + center[k])), x: rot(f.x), y: rot(f.y), z: rot(f.z) }
}

fn tree_frame(pr: &mut Project, id: u32) -> Result<&mut Frame, String> {
    if pr.cabinets.iter().any(|c| c.id == id) || pr.corners.iter().any(|c| c.id == id) || pr.countertops.iter().any(|c| c.id == id) {
        return Err(format!("object {id} is a template: rotate and mirror it after “Explode”"));
    }
    match find_mut(&mut pr.objects, id) {
        Some(Object::Panel(p)) => Ok(&mut p.frame),
        Some(Object::Block(b)) => Ok(&mut b.frame),
        Some(Object::Furniture(f)) => Ok(&mut f.frame),
        None => Err(format!("no object {id}")),
    }
}

/// A contour segment with its points mirrored by `f`.
fn flip(s: &Seg, f: impl Fn([f64; 2]) -> [f64; 2]) -> Seg {
    match *s {
        Seg::Line { a, b } => Seg::Line { a: f(a), b: f(b) },
        Seg::Arc { a, b, c, ccw } => Seg::Arc { a: f(a), b: f(b), c: f(c), ccw: !ccw },
        Seg::Circle { c, r } => Seg::Circle { c: f(c), r },
    }
}

/// Mirrors a panel in the plane `axis = at` (parent coordinates). Mirroring flips the handedness,
/// so the panel contour is mirrored along its own X axis: x → width − x, and the panel X axis is reversed.
fn mirror_panel(p: &mut FreePanel, axis: usize, at: f64) -> Result<(), String> {
    let w = contour::bounds(&p.segs).ok_or("empty contour")?.1[0];
    let m = |v: [f64; 3]| { let mut r = v; r[axis] = -r[axis]; r };
    let f = p.frame;
    let (mx, my, mz) = (m(f.x), m(f.y), m(f.z));
    let mut origin = f.origin;
    origin[axis] = 2.0 * at - origin[axis];
    p.frame = Frame { origin: clean3(std::array::from_fn(|k| origin[k] + mx[k] * w)), x: clean3(mx.map(|v| -v)), y: clean3(my), z: clean3(mz) };
    let fx = |q: [f64; 2]| [clean(w - q[0]), q[1]];
    p.segs = p.segs.iter().map(|s| flip(s, fx)).collect();
    for h in &mut p.holes {
        h.pos[0] = clean(w - h.pos[0]);
        h.dir[0] = -h.dir[0];
    }
    // Groove: mirrored path reversed so the cross-section stays on the same side.
    for g in &mut p.grooves {
        let [a, b] = g.path;
        g.path = [[clean(w - b[0]), b[1]], [clean(w - a[0]), a[1]]];
    }
    for m in &mut p.millings {
        let around = matches!(m.path[..], [Seg::Circle { .. }]);
        // The path keeps its order, so the cross-section changes sides; around a circle inside stays inside.
        if m.path.is_empty() {
            m.profile = m.profile.iter().map(|s| flip(s, fx)).collect();
        } else if !around {
            m.profile = m.profile.iter().map(|s| flip(s, |q| [-q[0], q[1]])).collect();
        }
        m.path = m.path.iter().map(|s| flip(s, fx)).collect();
    }
    Ok(())
}

/// Dimensions between parts of the objects `ids` turn with them: `f` — how directions change.
fn turn_dimensions(pr: &mut Project, ids: &[u32], f: impl Fn([f64; 3]) -> [f64; 3], mirrored: bool) -> Result<(), String> {
    if pr.dimensions.is_empty() {
        return Ok(());
    }
    fn walk(list: &[Object], ids: &[u32], inside: bool, out: &mut Vec<u32>) {
        for o in list {
            let here = inside || ids.contains(&o.id());
            match o {
                Object::Block(b) => walk(&b.children, ids, here, out),
                _ if here => out.push(o.id()),
                _ => {}
            }
        }
    }
    let mut turned = Vec::new();
    walk(&pr.objects, ids, false, &mut turned);
    let parts = super::build(pr)?;
    pr.dimensions.retain_mut(|d| {
        let [a, b] = [&mut d.a, &mut d.b].map(|e| {
            let here = e.id != 0 && turned.contains(&e.id);
            // `mirror_panel` counts X from the other end.
            e.far[0] ^= here && mirrored;
            here
        });
        if a && b {
            d.offset = f(d.offset);
            let Some(along) = d.axis.map(|k| f(std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 }))) else { return true };
            d.axis = along.iter().position(|v| v.abs() > 0.999);
            // Turned off the axes it can only be measured straight; if that is another size, it goes.
            if d.axis.is_none() && let Some(p) = d.place(&parts) {
                let size = (0..3).map(|k| (p.b[k] - p.a[k]) * along[k]).sum::<f64>().abs();
                return (p.length() - size).abs() < 0.5;
            }
        }
        true
    });
    Ok(())
}

fn mirror_object(o: &mut Object, axis: usize, at: f64) -> Result<(), String> {
    match o {
        Object::Panel(p) => mirror_panel(p, axis, at),
        // Mirrored hardware is a different product (left/right): it is placed from the library.
        Object::Furniture(f) => Err(format!("“{}”: hardware is not mirrored — insert the mirrored version from the library", f.name)),
        // Block: its panels are mirrored in project coordinates, the block position becomes zero.
        Object::Block(b) => {
            let f = b.frame;
            b.frame = Frame::IDENTITY;
            for c in &mut b.children {
                compose(c, &f);
                mirror_object(c, axis, at)?;
            }
            Ok(())
        }
    }
}

/// Moves an object from the system of a block positioned at `parent` into the block's parent system.
fn compose(o: &mut Object, parent: &Frame) {
    match o {
        Object::Panel(p) => p.frame = parent.then(&p.frame),
        Object::Block(b) => b.frame = parent.then(&b.frame),
        Object::Furniture(f) => f.frame = parent.then(&f.frame),
    }
}

/// The position of the block holding object `id` in project coordinates (`acc` at the root); none — no such object.
fn parent_world(objects: &[Object], id: u32, acc: Frame) -> Option<Frame> {
    for o in objects {
        if o.id() == id {
            return Some(acc);
        }
        if let Object::Block(b) = o
            && let Some(f) = parent_world(&b.children, id, acc.then(&b.frame))
        {
            return Some(f);
        }
    }
    None
}

/// The block directly holding object `id`: `Some(None)` — the root; none — no such object.
fn parent_of(objects: &[Object], id: u32, here: Option<u32>) -> Option<Option<u32>> {
    objects.iter().find_map(|o| {
        if o.id() == id {
            return Some(here);
        }
        match o {
            Object::Block(b) => parent_of(&b.children, id, Some(b.id)),
            _ => None,
        }
    })
}

fn frame_mut(o: &mut Object) -> &mut Frame {
    match o {
        Object::Panel(p) => &mut p.frame,
        Object::Block(b) => &mut b.frame,
        Object::Furniture(f) => &mut f.frame,
    }
}

/// Moves tree objects `ids` into block `to` (none — the project root); they stay where they are in space.
fn reparent(pr: &mut Project, ids: &[u32], to: Option<u32>) -> Result<(), String> {
    for &id in ids {
        if Some(id) == to {
            return Err(format!("object {id} cannot go into itself"));
        }
        if pr.cabinets.iter().any(|c| c.id == id) || pr.corners.iter().any(|c| c.id == id) || pr.countertops.iter().any(|c| c.id == id) {
            return Err(format!("object {id} is a template: move it into a block after “Explode”"));
        }
        // Already there: nothing changes (the rows keep their order, no undo step).
        if parent_of(&pr.objects, id, None) == Some(to) {
            continue;
        }
        let from = parent_world(&pr.objects, id, Frame::IDENTITY).ok_or_else(|| format!("no object {id}"))?;
        // A block can't go into one of its own blocks.
        if let (Some(to), Some(Object::Block(b))) = (to, find_mut(&mut pr.objects, id))
            && find_mut(&mut b.children, to).is_some()
        {
            return Err(format!("block {id} cannot go into its own block {to}"));
        }
        let mut o = remove(&mut pr.objects, id).ok_or_else(|| format!("no object {id}"))?;
        compose(&mut o, &from);
        match to {
            None => pr.objects.push(o),
            Some(to) => {
                let at = parent_world(&pr.objects, to, Frame::IDENTITY);
                let Some(Object::Block(b)) = find_mut(&mut pr.objects, to) else { return Err(format!("no block {to}")) };
                let world = at.unwrap_or(Frame::IDENTITY).then(&b.frame);
                let f = frame_mut(&mut o);
                let r = world.relative(f);
                *f = Frame { origin: clean3(r.origin), x: clean3(r.x), y: clean3(r.y), z: clean3(r.z) };
                b.children.push(o);
            }
        }
    }
    Ok(())
}

/// Copies an object (template or tree object) with new ids; returns the copy's id.
fn duplicate(pr: &mut Project, id: u32) -> Result<u32, String> {
    let new = pr.next_id();
    if let Some(c) = pr.cabinets.iter().find(|c| c.id == id).cloned() {
        pr.cabinets.push(super::Cabinet { id: new, ..c });
    } else if let Some(c) = pr.corners.iter().find(|c| c.id == id).cloned() {
        pr.corners.push(super::Corner { id: new, ..c });
    } else if let Some(c) = pr.countertops.iter().find(|c| c.id == id).cloned() {
        pr.countertops.push(super::Countertop { id: new, ..c });
    } else {
        let mut o = find_mut(&mut pr.objects, id).ok_or_else(|| format!("no object {id}"))?.clone();
        let mut next = new;
        renumber(&mut o, &mut next);
        pr.objects.push(o);
    }
    Ok(new)
}

fn renumber(o: &mut Object, next: &mut u32) {
    match o {
        Object::Panel(p) => {
            p.id = *next;
            *next += 1;
        }
        Object::Furniture(f) => {
            f.id = *next;
            *next += 1;
        }
        Object::Block(b) => {
            b.id = *next;
            *next += 1;
            b.children.iter_mut().for_each(|c| renumber(c, next));
        }
    }
}

fn remove_any(pr: &mut Project, id: u32) -> Result<(), String> {
    let before = (pr.cabinets.len(), pr.corners.len(), pr.countertops.len());
    pr.cabinets.retain(|c| c.id != id);
    pr.corners.retain(|c| c.id != id);
    pr.countertops.retain(|c| c.id != id);
    if before != (pr.cabinets.len(), pr.corners.len(), pr.countertops.len()) || remove(&mut pr.objects, id).is_some() {
        Ok(())
    } else {
        Err(format!("no object {id}"))
    }
}

/// Commands `object.*` and `block.create` / `block.explode`.
pub fn command(pr: &mut Project, cmd: &str, p: &Value) -> Result<Value, String> {
    let a: Args = serde_json::from_value(p.clone()).map_err(|e| format!("{cmd}: {e}"))?;
    if a.ids.is_empty() && cmd != "block.explode" {
        return Err("ids: the list of object numbers is empty".into());
    }
    match cmd {
        "object.move" => {
            for &id in &a.ids {
                shift(pr, id, a.d)?;
            }
        }
        "object.rotate" => {
            let axis = axis_index(a.axis)?;
            for &id in &a.ids {
                let f = tree_frame(pr, id)?;
                *f = rotate_frame(f, axis, a.angle, a.center);
            }
            let turn = rotate_frame(&Frame::IDENTITY, axis, a.angle, [0.0; 3]);
            turn_dimensions(pr, &a.ids, |v| turn.dir(v), false)?;
        }
        "object.mirror" => {
            let axis = axis_index(a.axis)?;
            let mut out = Vec::new();
            for &id in &a.ids {
                tree_frame(pr, id)?;
                let target = if a.copy { duplicate(pr, id)? } else { id };
                let o = find_mut(&mut pr.objects, target).ok_or_else(|| format!("no object {target}"))?;
                mirror_object(o, axis, a.at)?;
                out.push(target);
            }
            if !a.copy {
                turn_dimensions(pr, &a.ids, |v| std::array::from_fn(|k| if k == axis { -v[k] } else { v[k] }), true)?;
            }
            return Ok(json!({ "ids": out }));
        }
        "object.copy" => {
            if a.count == 0 || a.count > 500 {
                return Err(format!("count {} outside 1…500", a.count));
            }
            let mut out = Vec::new();
            for &id in &a.ids {
                for k in 1..=a.count {
                    let new = duplicate(pr, id)?;
                    shift(pr, new, a.d.map(|v| v * k as f64))?;
                    out.push(new);
                }
            }
            return Ok(json!({ "ids": out }));
        }
        "object.remove" => {
            for &id in &a.ids {
                remove_any(pr, id)?;
            }
        }
        "object.reparent" => {
            let to = match p.get("block") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_u64().and_then(|v| u32::try_from(v).ok()).ok_or("block: a block number or null (the root)")?),
            };
            reparent(pr, &a.ids, to)?;
        }
        "block.create" => {
            let id = pr.next_id();
            let mut children = Vec::new();
            for &id in &a.ids {
                if pr.cabinets.iter().any(|c| c.id == id) || pr.corners.iter().any(|c| c.id == id) || pr.countertops.iter().any(|c| c.id == id) {
                    return Err(format!("object {id} is a template: put it into a block after “Explode”"));
                }
                // shortcut: an object from a nested block moves into the new block ignoring the old block's position.
                children.push(remove(&mut pr.objects, id).ok_or_else(|| format!("no object {id}"))?);
            }
            let name = if a.name.is_empty() { crate::i18n::t(format!("Block {id}")) } else { a.name };
            pr.objects.push(Object::Block(Block { id, name, frame: Frame::IDENTITY, children }));
            return Ok(json!({ "id": id }));
        }
        "block.explode" => {
            let id = p.get("id").and_then(Value::as_u64).ok_or("a block id is required")? as u32;
            if !matches!(find_mut(&mut pr.objects, id), Some(Object::Block(_))) {
                return Err(format!("no block {id}"));
            }
            let Some(Object::Block(b)) = remove(&mut pr.objects, id) else {
                return Err(format!("no block {id}"));
            };
            // shortcut: a nested block's contents go to the project root, not to the parent block.
            for mut c in b.children {
                compose(&mut c, &b.frame);
                pr.objects.push(c);
            }
        }
        _ => return Err(format!("unknown command “{cmd}”")),
    }
    Ok(Value::Null)
}

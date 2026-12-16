use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::design::{Block, Furniture, Kind, Object, Part, Project};
use crate::geom::{Frame, cross};
use crate::library::ModelInfo;
use crate::panel::{Panel, WorldHole};

const CUP_DIAMETER: f64 = 35.0;
const DIRECTION_EPS: f64 = 1e-6;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
pub struct PartRef {
    pub owner: u32,
    pub id: u32,
    pub nth: usize,
}

impl PartRef {
    pub fn find(&self, parts: &[Part]) -> Option<usize> {
        parts.iter().enumerate().filter(|(_, p)| p.owner == self.owner && p.id == self.id).nth(self.nth).map(|(i, _)| i)
    }

    pub fn resolve<'a>(&self, parts: &'a [Part]) -> Result<&'a Part, String> {
        self.find(parts).map(|i| &parts[i]).ok_or_else(|| format!("part reference {}/{}/{} no longer exists", self.owner, self.id, self.nth))
    }
}

pub fn hinge_count(h: f64) -> usize {
    if h <= 900.0 { 2 } else if h <= 1600.0 { 3 } else if h <= 2000.0 { 4 } else { 5 }
}

pub fn hinge_heights(span: f64, count: Option<usize>, end_offset: f64) -> Result<Vec<f64>, String> {
    let n = count.unwrap_or_else(|| hinge_count(span));
    if !span.is_finite() || !end_offset.is_finite() || end_offset < 0.0 {
        return Err("hinge layout: a finite span and finite non-negative end_offset are required".into());
    }
    if n < 2 {
        return Err("hinge layout: count must be at least 2".into());
    }
    if span <= 2.0 * end_offset {
        return Err(format!("hinge layout: span {span} must exceed twice the end offset {}", 2.0 * end_offset));
    }
    Ok((0..n).map(|k| end_offset + (span - 2.0 * end_offset) * k as f64 / (n - 1) as f64).collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaceArgs {
    path: String,
    hosts: Hosts,
    #[serde(default)]
    layout: Layout,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hosts {
    door: PartRef,
    body: PartRef,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Layout {
    count: Option<usize>,
    end_offset: Option<f64>,
    #[serde(default)]
    system32: bool,
    grid_origin: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Door,
    Body,
}

struct Recognition {
    cup: WorldHole,
    cup_dir: [f64; 3],
    plate_dir: [f64; 3],
    plate: [f64; 3],
    roles: Vec<Role>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| a[k] * b[k]).sum()
}

fn norm(v: [f64; 3]) -> f64 {
    dot(v, v).sqrt()
}

fn normalized(v: [f64; 3]) -> [f64; 3] {
    let n = norm(v);
    v.map(|x| x / n)
}

fn same_direction(a: [f64; 3], b: [f64; 3]) -> bool {
    dot(a, b) > 1.0 - DIRECTION_EPS
}

fn recognize(model: &ModelInfo) -> Result<Recognition, String> {
    if model.holes.is_empty() {
        return Err("hinge recognition: the model has no holes".into());
    }
    for (i, h) in model.holes.iter().enumerate() {
        if !h.pos.iter().chain(&h.dir).all(|v| v.is_finite()) || !h.diameter.is_finite() || !h.depth.is_finite() || h.diameter <= 0.0 || h.depth <= 0.0 {
            return Err(format!("hinge recognition: operation {} has nonfinite or nonpositive geometry", i + 1));
        }
        if h.depth <= 0.1 + 1e-9 {
            return Err(format!("hinge recognition: operation {} is a marker hole", i + 1));
        }
        if (norm(h.dir) - 1.0).abs() > DIRECTION_EPS {
            return Err(format!("hinge recognition: operation {} has a non-unit direction", i + 1));
        }
    }
    for i in 0..model.holes.len() {
        let a = &model.holes[i];
        for b in &model.holes[i + 1..] {
            let d = dot(normalized(a.dir), normalized(b.dir));
            if d < -1.0 + DIRECTION_EPS {
                return Err("hinge recognition: opposite drilling operations are ambiguous".into());
            }
            if norm(std::array::from_fn(|k| a.pos[k] - b.pos[k])) < 1e-6 {
                return Err("hinge recognition: coincident drilling operations are ambiguous".into());
            }
        }
    }
    let cups: Vec<usize> = (0..model.holes.len()).filter(|&i| (model.holes[i].diameter - CUP_DIAMETER).abs() < 0.01).collect();
    let [cup_i] = cups[..] else {
        return Err(format!("hinge recognition: expected one unambiguous Ø35 cup, found {}", cups.len()));
    };
    let cup = model.holes[cup_i];
    let cup_dir = normalized(cup.dir);
    let mut plate_dir = None;
    let mut roles = Vec::with_capacity(model.holes.len());
    for (i, h) in model.holes.iter().enumerate() {
        if i == cup_i || same_direction(normalized(h.dir), cup_dir) {
            roles.push(Role::Door);
            continue;
        }
        let dir = normalized(h.dir);
        match plate_dir {
            None => plate_dir = Some(dir),
            Some(p) if same_direction(dir, p) => {}
            Some(_) => return Err("hinge recognition: multiple mounting-plate direction groups are ambiguous".into()),
        }
        roles.push(Role::Body);
    }
    let plate_dir = plate_dir.ok_or("hinge recognition: the mounting-plate hole group is missing")?;
    if dot(cup_dir, plate_dir).abs() > DIRECTION_EPS {
        return Err("hinge recognition: cup and mounting-plate directions must be perpendicular".into());
    }
    let plate_count = roles.iter().filter(|r| **r == Role::Body).count();
    let plate = model.holes.iter().zip(&roles).filter(|(_, r)| **r == Role::Body).map(|(h, _)| h.pos).reduce(|a, b| std::array::from_fn(|k| a[k] + b[k])).map(|v| v.map(|x| x / plate_count as f64)).ok_or("hinge recognition: no mounting-plate anchor")?;
    Ok(Recognition { cup, cup_dir, plate_dir, plate, roles })
}

fn project_axis(v: [f64; 3]) -> Option<(usize, f64)> {
    let k = (0..3).max_by(|&a, &b| v[a].abs().total_cmp(&v[b].abs()))?;
    if (v[k].abs() - 1.0).abs() < 1e-9 && (0..3).filter(|&i| i != k).all(|i| v[i].abs() < 1e-9) {
        Some((k, v[k].signum()))
    } else {
        None
    }
}

fn check_host(part: &Part, kind: Kind, thickness_axis: Option<usize>, role: &str) -> Result<Frame, String> {
    if part.kind != kind {
        return Err(format!("furniture.place: the selected {role} has the wrong part kind"));
    }
    if !part.panel.is_rect() {
        return Err(format!("furniture.place: the selected {role} must be rectangular"));
    }
    let frame = part.panel.frame.ok_or_else(|| format!("furniture.place: the selected {role} has no position"))?;
    frame.check().map_err(|e| format!("furniture.place: {role}: {e}"))?;
    if [frame.x, frame.y, frame.z].into_iter().any(|axis| project_axis(axis).is_none()) || project_axis(frame.z).is_none_or(|(axis, _)| thickness_axis.is_some_and(|expected| axis != expected)) {
        return Err(format!("furniture.place: the selected {role} must be project-axis-aligned in the required plane"));
    }
    Ok(frame)
}

#[derive(Clone, Copy)]
struct Geometry {
    opening: &'static str,
    host_axis: usize,
    layout_axis: usize,
    plate_axis: [f64; 3],
    plate_face: f64,
}

fn infer_geometry(door: &Part, body: &Part, host_axis: usize) -> Result<Geometry, String> {
    if host_axis > 1 {
        return Err("furniture.place: the body must be a vertical side or a horizontal top/bottom panel".into());
    }
    let door_center = door.origin[host_axis] + door.size[host_axis] / 2.0;
    let body_center = body.origin[host_axis] + body.size[host_axis] / 2.0;
    if (body_center - door_center).abs() < DIRECTION_EPS {
        return Err("furniture.place: the opening direction is ambiguous".into());
    }
    let low = body_center < door_center;
    let plate_face = if low { body.origin[host_axis] + body.size[host_axis] } else { body.origin[host_axis] };
    if plate_face < door.origin[host_axis] - DIRECTION_EPS || plate_face > door.origin[host_axis] + door.size[host_axis] + DIRECTION_EPS {
        return Err("furniture.place: the selected door and body do not touch".into());
    }
    let layout_axis = 1 - host_axis;
    let layout_overlap = (door.origin[layout_axis] + door.size[layout_axis]).min(body.origin[layout_axis] + body.size[layout_axis]) - door.origin[layout_axis].max(body.origin[layout_axis]);
    if layout_overlap <= DIRECTION_EPS || door.origin[2] < body.origin[2] - DIRECTION_EPS || door.origin[2] > body.origin[2] + body.size[2] + DIRECTION_EPS {
        return Err("furniture.place: the selected door and body do not touch".into());
    }
    let sign = if low { -1.0 } else { 1.0 };
    let opening = match (host_axis, low) {
        (0, true) => "left",
        (0, false) => "right",
        (1, true) => "down",
        _ => "up",
    };
    Ok(Geometry { opening, host_axis, layout_axis, plate_axis: std::array::from_fn(|k| if k == host_axis { sign } else { 0.0 }), plate_face })
}

fn placement_frame(rec: &Recognition, door: &Part, geometry: Geometry, offset: f64) -> Result<Frame, String> {
    let cup_axis = [0.0, 0.0, 1.0];
    let plate_basis = normalized(std::array::from_fn(|k| rec.plate_dir[k] - rec.cup_dir[k] * dot(rec.plate_dir, rec.cup_dir)));
    let source_normal = cross(rec.cup_dir, plate_basis);
    let target_normal = cross(cup_axis, geometry.plate_axis);
    let rotate = |v: [f64; 3]| {
        let coordinates = [dot(v, rec.cup_dir), dot(v, plate_basis), dot(v, source_normal)];
        std::array::from_fn(|k| cup_axis[k] * coordinates[0] + geometry.plate_axis[k] * coordinates[1] + target_normal[k] * coordinates[2])
    };
    let mut frame = Frame { origin: [0.0; 3], x: rotate([1.0, 0.0, 0.0]), y: rotate([0.0, 1.0, 0.0]), z: rotate([0.0, 0.0, 1.0]) };
    frame.check().map_err(|e| format!("furniture.place: {e}"))?;
    let rotated_cup = frame.dir(rec.cup.pos);
    let rotated_plate = frame.dir(rec.plate);
    frame.origin[geometry.host_axis] = geometry.plate_face - rotated_plate[geometry.host_axis];
    frame.origin[geometry.layout_axis] = door.origin[geometry.layout_axis] + offset - rotated_cup[geometry.layout_axis];
    frame.origin[2] = door.origin[2] - rotated_cup[2];
    frame.check().map_err(|e| format!("furniture.place: {e}"))?;
    Ok(frame)
}

fn snap_system32(offsets: &mut [f64], door: &Part, geometry: Geometry, rec: &Recognition, model: &ModelInfo, origin: f64) -> Result<(), String> {
    if !origin.is_finite() {
        return Err("furniture.place: grid_origin must be finite".into());
    }
    let axis = geometry.layout_axis;
    let mut previous = f64::MIN;
    for offset in offsets {
        let raw_world = door.origin[axis] + *offset;
        let frame = placement_frame(rec, door, geometry, *offset)?;
        let mut plate: Vec<f64> = model.holes.iter().zip(&rec.roles).filter(|(_, role)| **role == Role::Body).map(|(h, _)| frame.apply(h.pos)[axis]).collect();
        if plate.is_empty() {
            return Err("furniture.place: no mounting-plate holes for system32".into());
        }
        plate.sort_by(|a, b| a.total_cmp(b));
        let mean = plate.iter().sum::<f64>() / plate.len() as f64;
        let intervals = (plate[plate.len() - 1] - plate[0]) / 32.0;
        if (intervals - intervals.round()).abs() > 1e-6 {
            return Err(format!("furniture.place: mounting-plate span {} is not a multiple of 32 mm", intervals * 32.0));
        }
        let phase = origin + if intervals.round() as i64 % 2 == 0 { 0.0 } else { 16.0 };
        let target_mean = phase + 32.0 * ((mean - phase) / 32.0).round();
        let snapped = target_mean - (mean - raw_world);
        *offset = snapped - door.origin[axis];
        if *offset < 0.0 || *offset > door.size[axis] || snapped <= previous {
            return Err("furniture.place: system32 layout leaves the door or changes the hinge order".into());
        }
        previous = snapped;
    }
    Ok(())
}

fn validate_system32(model: &ModelInfo, rec: &Recognition, frame: &Frame, geometry: Geometry, origin: f64) -> Result<(), String> {
    for (h, role) in model.holes.iter().zip(&rec.roles) {
        if *role == Role::Body {
            let n = (frame.apply(h.pos)[geometry.layout_axis] - origin) / 32.0;
            if (n - n.round()).abs() > 1e-6 {
                return Err("furniture.place: a mounting-plate hole is not on the 32 mm grid".into());
            }
        }
    }
    Ok(())
}

fn validate_assignments(parts: &[Part], door: usize, body: usize, model: &ModelInfo, rec: &Recognition, frame: &Frame, geometry: Geometry) -> Result<(), String> {
    let panels: Vec<Panel> = parts.iter().map(|p| Panel { holes: Vec::new(), ..p.panel.clone() }).collect();
    for (i, h) in model.holes.iter().enumerate() {
        let world = WorldHole { pos: frame.apply(h.pos), dir: frame.dir(h.dir), ..*h };
        let mut hits = Vec::new();
        for (j, panel) in panels.iter().enumerate() {
            let mut candidate = panel.clone();
            if crate::panel::assign(std::slice::from_mut(&mut candidate), &[world]) == 0 {
                hits.push((j, candidate.holes[0]));
            }
        }
        let expected = match rec.roles[i] { Role::Door => door, Role::Body => body };
        if hits.len() != 1 {
            return Err(format!("furniture.place: operation {} has {} host candidates instead of one: world position {:?}, direction {:?}, expected indices door={door}, body={body}", i + 1, hits.len(), world.pos, world.dir));
        }
        if hits[0].0 != expected {
            return Err(format!("furniture.place: operation {} is assigned to the wrong host", i + 1));
        }
        let assigned = hits[0].1;
        if assigned.depth <= 0.0 || assigned.depth > parts[expected].panel.thickness + 1e-9 {
            return Err(format!("furniture.place: operation {} drills deeper than its host", i + 1));
        }
        let host_frame = parts[expected].panel.frame.ok_or("furniture.place: the selected host has no position")?;
        let entry = host_frame.apply(assigned.pos);
        let direction = host_frame.dir(assigned.dir);
        let (face_axis, face, wanted_direction) = match rec.roles[i] {
            Role::Door => (2, parts[door].origin[2], [0.0, 0.0, 1.0]),
            Role::Body => (geometry.host_axis, geometry.plate_face, geometry.plate_axis),
        };
        if (entry[face_axis] - face).abs() > DIRECTION_EPS || !same_direction(direction, wanted_direction) {
            return Err(format!("furniture.place: operation {} does not enter the required door back or mounting face", i + 1));
        }
    }
    Ok(())
}

fn same_frame(a: &Frame, b: &Frame) -> bool {
    a.origin.iter().chain(&a.x).chain(&a.y).chain(&a.z).zip(b.origin.iter().chain(&b.x).chain(&b.y).chain(&b.z)).all(|(x, y)| (x - y).abs() < 1e-9)
}

pub fn place_fr3d_hinges(pr: &mut Project, p: &Value) -> Result<Value, String> {
    let a: PlaceArgs = serde_json::from_value(p.clone()).map_err(|e| format!("furniture.place: {e}"))?;
    let model = crate::library::read(std::path::Path::new(&a.path))?;
    let rec = recognize(&model)?;
    let parts = crate::design::build(pr)?;
    let door_i = a.hosts.door.find(&parts).ok_or_else(|| format!("furniture.place: door reference {}/{}/{} no longer exists", a.hosts.door.owner, a.hosts.door.id, a.hosts.door.nth))?;
    let body_i = a.hosts.body.find(&parts).ok_or_else(|| format!("furniture.place: body reference {}/{}/{} no longer exists", a.hosts.body.owner, a.hosts.body.id, a.hosts.body.nth))?;
    if door_i == body_i {
        return Err("furniture.place: door and body must be different parts".into());
    }
    let door = &parts[door_i];
    let body = &parts[body_i];
    check_host(door, Kind::Door, Some(2), "door")?;
    let body_frame = check_host(body, Kind::Body, None, "body")?;
    let host_axis = project_axis(body_frame.z).map(|(axis, _)| axis).ok_or("furniture.place: the body has no project thickness axis")?;
    let geometry = infer_geometry(door, body, host_axis)?;
    if door.size[0] <= CUP_DIAMETER || door.size[1] <= CUP_DIAMETER {
        return Err("furniture.place: the door is smaller than the Ø35 cup".into());
    }
    if rec.cup.depth > door.panel.thickness + 1e-9 {
        return Err("furniture.place: the cup is deeper than the door".into());
    }
    let end_offset = a.layout.end_offset.unwrap_or(100.0);
    if end_offset < CUP_DIAMETER / 2.0 {
        return Err("furniture.place: end_offset must keep the Ø35 cup inside the door".into());
    }
    if a.layout.grid_origin.is_some() && !a.layout.system32 {
        return Err("furniture.place: grid_origin requires system32".into());
    }
    let grid_origin = a.layout.grid_origin.unwrap_or(0.0);
    let span = door.size[geometry.layout_axis];
    let mut offsets = hinge_heights(span, a.layout.count, end_offset)?;
    if a.layout.system32 {
        snap_system32(&mut offsets, door, geometry, &rec, &model, grid_origin)?;
    }
    let mut frames = Vec::with_capacity(offsets.len());
    for &offset in &offsets {
        let frame = placement_frame(&rec, door, geometry, offset)?;
        let cup = frame.apply(rec.cup.pos);
        for axis in [geometry.host_axis, geometry.layout_axis] {
            if cup[axis] < door.origin[axis] + CUP_DIAMETER / 2.0 || cup[axis] > door.origin[axis] + door.size[axis] - CUP_DIAMETER / 2.0 {
                return Err("furniture.place: the cup does not fit inside the door with the selected body and model".into());
            }
        }
        validate_assignments(&parts, door_i, body_i, &model, &rec, &frame, geometry)?;
        if a.layout.system32 {
            validate_system32(&model, &rec, &frame, geometry, grid_origin)?;
        }
        frames.push(frame);
    }
    for frame in &frames {
        if crate::design::furniture(pr).iter().any(|(f, existing)| f.source == a.path && same_frame(existing, frame)) {
            return Err("furniture.place: the same source and frame are already placed".into());
        }
    }
    if door.panel.holes.iter().any(|h| (h.diameter - CUP_DIAMETER).abs() < 0.01) {
        return Err("furniture.place: the door already has hinge cups".into());
    }
    let mut next = pr.next_id();
    let mut children = Vec::with_capacity(frames.len());
    let mut instances = Vec::with_capacity(frames.len());
    for (offset, frame) in offsets.iter().zip(frames.iter().copied()) {
        let id = next;
        next = next.checked_add(1).ok_or("furniture.place: object id overflow")?;
        children.push(Object::Furniture(Furniture {
            id,
            name: model.name.clone(),
            kind: crate::i18n::bazis("library.hinge").to_string(),
            source: a.path.clone(),
            frame,
            holes: model.holes.clone(),
            lo: model.lo,
            hi: model.hi,
        }));
        instances.push(json!({"id": id, "offset": offset, "layout_position": door.origin[geometry.layout_axis] + offset, "cup": frame.apply(rec.cup.pos), "frame": frame}));
    }
    let group = next;
    let count = children.len();
    pr.objects.push(Object::Block(Block { id: group, name: format!("{} × {count}", model.name), frame: Frame::IDENTITY, children }));
    let cup = frames.first().map(|f| f.apply(rec.cup.pos)).unwrap_or_default();
    let axis = geometry.host_axis;
    let cup_edge_offset = (cup[axis] - door.origin[axis]).min(door.origin[axis] + door.size[axis] - cup[axis]);
    Ok(json!({
        "id": group,
        "group": group,
        "opening": geometry.opening,
        "layout_axis": if geometry.layout_axis == 0 { "x" } else { "y" },
        "layout_span": span,
        "instances": instances,
        "offsets": offsets,
        "count": count,
        "end_offset": end_offset,
        "cup_edge_offset": cup_edge_offset,
        "layout": if a.layout.system32 { "uniform-system32" } else { "uniform" },
        "system32": a.layout.system32,
        "grid_origin": grid_origin
    }))
}

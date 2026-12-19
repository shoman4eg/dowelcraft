use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::design::{Block, Furniture, Kind, Object, Part, Project};
use crate::geom::{Frame, cross};
use crate::library::ModelInfo;
use crate::panel::{Panel, WorldHole};

const MIN_CUP_DIAMETER: f64 = 15.0;
const MIN_CUP_DEPTH: f64 = 5.0;
const PLANE_EPS: f64 = 0.05;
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

fn hinge_count_from_rules(rules: &[HingeCountRule], span: f64) -> Result<usize, String> {
    if rules.is_empty() {
        return Ok(hinge_count(span));
    }
    let mut previous = 0.0;
    for rule in rules {
        if !rule.max_span.is_finite() || rule.max_span <= previous || rule.count < 2 {
            return Err("hinge layout: count_rules must have increasing finite max_span values and count at least 2".into());
        }
        previous = rule.max_span;
    }
    Ok(rules.iter().find(|rule| span <= rule.max_span).unwrap_or_else(|| rules.last().unwrap()).count)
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
    hosts: Value,
    #[serde(default)]
    layout: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HingeHosts {
    door: PartRef,
    body: PartRef,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HingeCountRule {
    pub max_span: f64,
    pub count: usize,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct HingeLayout {
    count: Option<usize>,
    end_offset: Option<f64>,
    #[serde(default)]
    system32: bool,
    grid_origin: Option<f64>,
    #[serde(default)]
    count_rules: Vec<HingeCountRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HandleHosts {
    front: PartRef,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HandleOrientation {
    #[default]
    Auto,
    Horizontal,
    Vertical,
}

#[derive(Deserialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum HandleScheme {
    #[default]
    Center,
    Top,
    Side,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum HandleSide {
    Left,
    Right,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HorizontalAnchor {
    #[default]
    Center,
    Left,
    Right,
    /// Pick the edge opposite the door's hinge side automatically: prefer already-placed hinge cups
    /// on the front, otherwise fall back to the cabinet body the door belongs to.
    Auto,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAnchor {
    #[default]
    Center,
    Top,
    Bottom,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HandlePlacement {
    pub orientation: HandleOrientation,
    pub horizontal: HorizontalAnchor,
    pub horizontal_offset: f64,
    pub vertical: VerticalAnchor,
    pub vertical_offset: f64,
}

impl Default for HandlePlacement {
    fn default() -> Self {
        HandlePlacement { orientation: HandleOrientation::Auto, horizontal: HorizontalAnchor::Center, horizontal_offset: 50.0, vertical: VerticalAnchor::Center, vertical_offset: 50.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HingePlacement {
    pub auto_count: bool,
    pub count: usize,
    pub end_offset: f64,
    pub system32: bool,
    pub grid_origin: f64,
    pub count_rules: Vec<HingeCountRule>,
}

impl Default for HingePlacement {
    fn default() -> Self {
        HingePlacement {
            auto_count: true,
            count: 2,
            end_offset: 100.0,
            system32: false,
            grid_origin: 0.0,
            count_rules: vec![
                HingeCountRule { max_span: 900.0, count: 2 },
                HingeCountRule { max_span: 1600.0, count: 3 },
                HingeCountRule { max_span: 2000.0, count: 4 },
                HingeCountRule { max_span: 100000.0, count: 5 },
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HandlePreset {
    pub name: String,
    pub placement: HandlePlacement,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HingePreset {
    pub name: String,
    pub placement: HingePlacement,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PlacementSchemes {
    pub handle_presets: Vec<HandlePreset>,
    pub hinge_presets: Vec<HingePreset>,
}

impl PlacementSchemes {
    pub fn is_empty(&self) -> bool {
        self.handle_presets.is_empty() && self.hinge_presets.is_empty()
    }

    pub fn save_handle(&mut self, name: &str, placement: &HandlePlacement) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(preset) = self.handle_presets.iter_mut().find(|preset| preset.name == name) {
            preset.placement = placement.clone();
        } else {
            self.handle_presets.push(HandlePreset { name: name.to_string(), placement: placement.clone() });
        }
    }

    pub fn save_hinge(&mut self, name: &str, placement: &HingePlacement) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(preset) = self.hinge_presets.iter_mut().find(|preset| preset.name == name) {
            preset.placement = placement.clone();
        } else {
            self.hinge_presets.push(HingePreset { name: name.to_string(), placement: placement.clone() });
        }
    }

    pub fn delete_handle(&mut self, name: &str) {
        self.handle_presets.retain(|preset| preset.name != name);
    }

    pub fn delete_hinge(&mut self, name: &str) {
        self.hinge_presets.retain(|preset| preset.name != name);
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct HandleAnchor {
    pub horizontal: HorizontalAnchor,
    pub horizontal_offset: f64,
    pub vertical: VerticalAnchor,
    pub vertical_offset: f64,
}

impl Default for HandleAnchor {
    fn default() -> Self {
        HandleAnchor { horizontal: HorizontalAnchor::Center, horizontal_offset: 50.0, vertical: VerticalAnchor::Center, vertical_offset: 50.0 }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct HandleLayout {
    #[serde(default)]
    orientation: HandleOrientation,
    #[serde(default)]
    scheme: HandleScheme,
    top_offset: Option<f64>,
    side: Option<HandleSide>,
    side_offset: Option<f64>,
    vertical_offset: Option<f64>,
    #[serde(default)]
    anchor: Option<HandleAnchor>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlacementProfile {
    Handle,
    Hinge,
}

impl PlacementProfile {
    fn label(self) -> &'static str {
        match self {
            PlacementProfile::Handle => "handle",
            PlacementProfile::Hinge => "hinge",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HardwareCategory {
    Handle,
    Hinge,
    ShelfSupport,
    Runner,
    Drawer,
    Connector,
    Leg,
    Lift,
    Basket,
}

impl HardwareCategory {
    fn label(self) -> &'static str {
        match self {
            HardwareCategory::Handle => "handle",
            HardwareCategory::Hinge => "hinge",
            HardwareCategory::ShelfSupport => "shelf support",
            HardwareCategory::Runner => "runner",
            HardwareCategory::Drawer => "drawer",
            HardwareCategory::Connector => "connector",
            HardwareCategory::Leg => "leg",
            HardwareCategory::Lift => "lift mechanism",
            HardwareCategory::Basket => "basket",
        }
    }
}

fn furn_type_has(furn_type: &str, key: &str) -> bool {
    let value = furn_type.trim().to_lowercase();
    crate::i18n::bazis(key).split(',').map(str::trim).filter(|s| !s.is_empty()).any(|stem| value.contains(stem))
}

fn furn_type_category(furn_type: &str) -> Option<HardwareCategory> {
    if furn_type.trim().is_empty() {
        return None;
    }
    if furn_type_has(furn_type, "furn.handle") {
        Some(HardwareCategory::Handle)
    } else if furn_type_has(furn_type, "furn.hinge") {
        Some(HardwareCategory::Hinge)
    } else if furn_type_has(furn_type, "furn.shelf") {
        Some(HardwareCategory::ShelfSupport)
    } else if furn_type_has(furn_type, "furn.runner") {
        Some(HardwareCategory::Runner)
    } else if furn_type_has(furn_type, "furn.drawer") {
        Some(HardwareCategory::Drawer)
    } else if furn_type_has(furn_type, "furn.connector") {
        Some(HardwareCategory::Connector)
    } else if furn_type_has(furn_type, "furn.leg") {
        Some(HardwareCategory::Leg)
    } else if furn_type_has(furn_type, "furn.lift") {
        Some(HardwareCategory::Lift)
    } else if furn_type_has(furn_type, "furn.basket") {
        Some(HardwareCategory::Basket)
    } else {
        None
    }
}

fn check_profile_metadata(model: &ModelInfo, profile: PlacementProfile) -> Result<(), String> {
    if let Some(category) = furn_type_category(&model.kind) {
        let selected = match profile {
            PlacementProfile::Handle => HardwareCategory::Handle,
            PlacementProfile::Hinge => HardwareCategory::Hinge,
        };
        if category != selected {
            return Err(format!("furniture.place: FurnType {:?} identifies a {}, but the selected profile is {}", model.kind, category.label(), profile.label()));
        }
    }
    if let Some(mode) = model.datum_mode {
        let compatible = match profile {
            PlacementProfile::Handle => mode == 1,
            PlacementProfile::Hinge => mode != 1,
        };
        if !compatible {
            return Err(format!("furniture.place: {} profile is incompatible with DatumMode {mode} for model {:?}", profile.label(), model.name));
        }
    }
    Ok(())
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
    holes: Vec<WorldHole>,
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

fn same_operation(a: &WorldHole, b: &WorldHole) -> bool {
    norm(std::array::from_fn(|k| a.pos[k] - b.pos[k])) < 1e-6 && same_direction(normalized(a.dir), normalized(b.dir)) && (a.diameter - b.diameter).abs() < 0.01
}

fn prepare_hinge_holes(model: &ModelInfo) -> Result<Vec<WorldHole>, String> {
    if model.holes.is_empty() {
        return Err("hinge recognition: the model has no holes".into());
    }
    let mut holes = Vec::new();
    for (i, h) in model.holes.iter().enumerate() {
        if !h.pos.iter().chain(&h.dir).all(|v| v.is_finite()) || !h.diameter.is_finite() || !h.depth.is_finite() || h.diameter <= 0.0 || h.depth < 0.0 {
            return Err(format!("hinge recognition: operation {} has nonfinite or nonpositive geometry", i + 1));
        }
        if (norm(h.dir) - 1.0).abs() > DIRECTION_EPS {
            return Err(format!("hinge recognition: operation {} has a non-unit direction", i + 1));
        }
        if h.depth <= 0.1 + 1e-9 {
            continue;
        }
        if let Some(existing) = holes.iter_mut().find(|existing| same_operation(existing, h)) {
            existing.depth = existing.depth.max(h.depth);
        } else {
            holes.push(*h);
        }
    }
    if holes.is_empty() {
        return Err("hinge recognition: the model has no manufacturing holes after excluding markers".into());
    }
    Ok(holes)
}

fn recognize_hinges(model: &ModelInfo) -> Result<Vec<Recognition>, String> {
    let holes = prepare_hinge_holes(model)?;
    let cups: Vec<usize> = holes.iter().enumerate().filter(|(_, h)| h.diameter >= MIN_CUP_DIAMETER && h.depth >= MIN_CUP_DEPTH).map(|(i, _)| i).collect();
    if cups.is_empty() {
        return Err(format!("hinge recognition: no hinge cup recess found (expected diameter at least {MIN_CUP_DIAMETER:.0} mm and depth at least {MIN_CUP_DEPTH:.0} mm)"));
    }
    let max_cup = cups.iter().map(|&i| holes[i].diameter).fold(0.0, f64::max);
    let cups: Vec<usize> = cups.into_iter().filter(|&i| (holes[i].diameter - max_cup).abs() <= 0.5).collect();
    if cups.len() != 1 {
        return Err(format!("hinge recognition: expected one unambiguous hinge cup, found {} recesses of diameter {max_cup:.2} mm", cups.len()));
    }
    let cup_i = cups[0];
    let cup = holes[cup_i];
    let cup_dir = normalized(cup.dir);
    let cup_plane = dot(cup.pos, cup_dir);
    let door_idx: Vec<usize> = (0..holes.len()).filter(|&i| same_direction(normalized(holes[i].dir), cup_dir) && (dot(holes[i].pos, cup_dir) - cup_plane).abs() <= PLANE_EPS).collect();
    let mut direction_groups: Vec<([f64; 3], Vec<usize>)> = Vec::new();
    for (i, h) in holes.iter().enumerate() {
        if door_idx.contains(&i) {
            continue;
        }
        let dir = normalized(h.dir);
        if dot(dir, cup_dir).abs() > 1e-3 {
            continue;
        }
        if let Some((_, group)) = direction_groups.iter_mut().find(|(d, _)| same_direction(*d, dir)) {
            group.push(i);
        } else {
            direction_groups.push((dir, vec![i]));
        }
    }
    let mut candidates = Vec::new();
    for (dir, mut group) in direction_groups {
        group.sort_by(|&a, &b| dot(holes[a].pos, dir).total_cmp(&dot(holes[b].pos, dir)));
        let mut clusters: Vec<Vec<usize>> = Vec::new();
        for i in group {
            let t = dot(holes[i].pos, dir);
            if let Some(last) = clusters.last_mut() {
                let previous = dot(holes[*last.last().unwrap()].pos, dir);
                if (t - previous).abs() <= PLANE_EPS {
                    last.push(i);
                    continue;
                }
            }
            clusters.push(vec![i]);
        }
        for cluster in clusters {
            if cluster.len() < 2 {
                continue;
            }
            let plate = cluster.iter().fold([0.0; 3], |sum, &i| std::array::from_fn(|k| sum[k] + holes[i].pos[k] / cluster.len() as f64));
            let mut selected = Vec::with_capacity(door_idx.len() + cluster.len());
            let mut roles = Vec::with_capacity(door_idx.len() + cluster.len());
            selected.extend(door_idx.iter().map(|&i| holes[i]));
            roles.extend(std::iter::repeat_n(Role::Door, door_idx.len()));
            selected.extend(cluster.iter().map(|&i| holes[i]));
            roles.extend(std::iter::repeat_n(Role::Body, cluster.len()));
            candidates.push(Recognition { cup, cup_dir, plate_dir: dir, plate, holes: selected, roles });
        }
    }
    if candidates.is_empty() {
        return Err("hinge recognition: the mounting-plate hole group is missing or has fewer than two holes perpendicular to the cup".into());
    }
    Ok(candidates)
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

fn snap_system32(offsets: &mut [f64], door: &Part, geometry: Geometry, rec: &Recognition, origin: f64) -> Result<(), String> {
    if !origin.is_finite() {
        return Err("furniture.place: grid_origin must be finite".into());
    }
    let axis = geometry.layout_axis;
    let mut previous = f64::MIN;
    for offset in offsets {
        let raw_world = door.origin[axis] + *offset;
        let frame = placement_frame(rec, door, geometry, *offset)?;
        let mut plate: Vec<f64> = rec.holes.iter().zip(&rec.roles).filter(|(_, role)| **role == Role::Body).map(|(h, _)| frame.apply(h.pos)[axis]).collect();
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

fn validate_system32(rec: &Recognition, frame: &Frame, geometry: Geometry, origin: f64) -> Result<(), String> {
    for (h, role) in rec.holes.iter().zip(&rec.roles) {
        if *role == Role::Body {
            let n = (frame.apply(h.pos)[geometry.layout_axis] - origin) / 32.0;
            if (n - n.round()).abs() > 1e-6 {
                return Err("furniture.place: a mounting-plate hole is not on the 32 mm grid".into());
            }
        }
    }
    Ok(())
}

fn validate_assignments(parts: &[Part], door: usize, body: usize, rec: &Recognition, frame: &Frame, geometry: Geometry) -> Result<(), String> {
    let panels: Vec<Panel> = parts.iter().map(|p| Panel { holes: Vec::new(), ..p.panel.clone() }).collect();
    for (i, h) in rec.holes.iter().enumerate() {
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
        if (entry[face_axis] - face).abs() > PLANE_EPS || !same_direction(direction, wanted_direction) {
            return Err(format!("furniture.place: operation {} does not enter the required door back or mounting face", i + 1));
        }
    }
    Ok(())
}

fn same_frame(a: &Frame, b: &Frame) -> bool {
    a.origin.iter().chain(&a.x).chain(&a.y).chain(&a.z).zip(b.origin.iter().chain(&b.x).chain(&b.y).chain(&b.z)).all(|(x, y)| (x - y).abs() < 1e-9)
}

struct HandleRecognition {
    holes: Vec<WorldHole>,
    dir: [f64; 3],
    axis: [f64; 3],
    anchor: [f64; 3],
    span: f64,
}

fn recognize_handle(model: &ModelInfo) -> Result<HandleRecognition, String> {
    if model.holes.is_empty() {
        return Err("furniture.place: handle recognition: the model has no holes".into());
    }
    for (i, h) in model.holes.iter().enumerate() {
        if !h.pos.iter().chain(&h.dir).all(|v| v.is_finite()) || !h.diameter.is_finite() || !h.depth.is_finite() || h.diameter <= 0.0 || h.depth < 0.0 {
            return Err(format!("furniture.place: handle recognition: operation {} has nonfinite or invalid geometry", i + 1));
        }
        if (norm(h.dir) - 1.0).abs() > DIRECTION_EPS {
            return Err(format!("furniture.place: handle recognition: operation {} has a non-unit direction", i + 1));
        }
    }
    let dir = [0.0, 0.0, -1.0];
    let mut candidates: Vec<WorldHole> = model.holes.iter().copied().filter(|h| h.depth > 0.1 && same_direction(normalized(h.dir), dir)).collect();
    if candidates.is_empty() {
        return Err("furniture.place: handle recognition: no mounting holes directed along local -Z".into());
    }
    let plane = candidates.iter().map(|h| dot(h.pos, dir)).fold(f64::NEG_INFINITY, f64::max);
    candidates.retain(|h| (dot(h.pos, dir) - plane).abs() <= PLANE_EPS);
    let mut mounting: Vec<WorldHole> = Vec::new();
    for h in candidates {
        if let Some(existing) = mounting.iter_mut().find(|existing| (existing.pos[0] - h.pos[0]).hypot(existing.pos[1] - h.pos[1]) < 1e-6) {
            if h.depth > existing.depth + 1e-9 || ((h.depth - existing.depth).abs() <= 1e-9 && h.diameter > existing.diameter + 1e-9) {
                *existing = h;
            }
        } else {
            mounting.push(h);
        }
    }
    let axis = if mounting.len() >= 2 {
        let mut pair = (0, 1, 0.0);
        for i in 0..mounting.len() {
            for j in i + 1..mounting.len() {
                let d = norm(std::array::from_fn(|k| mounting[i].pos[k] - mounting[j].pos[k]));
                if d > pair.2 {
                    pair = (i, j, d);
                }
            }
        }
        let raw = std::array::from_fn(|k| mounting[pair.1].pos[k] - mounting[pair.0].pos[k]);
        let perpendicular = std::array::from_fn(|k| raw[k] - dir[k] * dot(raw, dir));
        if norm(perpendicular) < DIRECTION_EPS {
            return Err("furniture.place: handle recognition: mounting holes do not define an axis".into());
        }
        let axis = normalized(perpendicular);
        let start = mounting[0].pos;
        for h in &mounting {
            let delta = std::array::from_fn(|k| h.pos[k] - start[k]);
            let off_axis = std::array::from_fn(|k| delta[k] - dir[k] * dot(delta, dir) - axis[k] * dot(delta, axis));
            if norm(off_axis) > 0.05 {
                return Err("furniture.place: handle recognition: mounting holes are not collinear; the model needs calibration".into());
            }
        }
        axis
    } else {
        [1.0, 0.0, 0.0]
    };
    let mean = mounting.iter().fold([0.0; 3], |sum, h| std::array::from_fn(|k| sum[k] + h.pos[k] / mounting.len() as f64));
    let projections: Vec<f64> = mounting.iter().map(|h| dot(h.pos, axis)).collect();
    let lo = projections.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = projections.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let center = (lo + hi) / 2.0;
    let anchor = std::array::from_fn(|k| mean[k] + axis[k] * (center - dot(mean, axis)));
    Ok(HandleRecognition { holes: mounting, dir, axis, anchor, span: hi - lo })
}

fn check_handle_host(part: &Part) -> Result<Frame, String> {
    if !matches!(part.kind, Kind::Door | Kind::Drawer) {
        return Err("furniture.place: handle placement requires one selected door or drawer front".into());
    }
    if !part.panel.is_rect() {
        return Err("furniture.place: the selected front must be rectangular".into());
    }
    let frame = part.panel.frame.ok_or("furniture.place: the selected front has no position")?;
    frame.check().map_err(|e| format!("furniture.place: front: {e}"))?;
    if [frame.x, frame.y, frame.z].into_iter().any(|axis| project_axis(axis).is_none()) || project_axis(frame.z) != Some((2, -1.0)) && project_axis(frame.z) != Some((2, 1.0)) {
        return Err("furniture.place: the selected front must be a project-axis-aligned vertical front panel".into());
    }
    Ok(frame)
}

/// The X edge of `front` opposite its hinge side, for the automatic handle scheme. The hinge side is first taken
/// from already-placed hinge cups in the front (a large blind recess near a vertical edge); if none are found it is
/// inferred from the cabinet body the front belongs to (a vertical side panel touching the front's left or right edge).
/// Returns the world X coordinate to place the handle mounting-pattern center at.
fn auto_handle_edge(front: &Part, parts: &[Part], offset: f64) -> Result<f64, String> {
    let hinge_side: HandleSide = match hinge_side_from_cups(front).or_else(|| hinge_side_from_body(front, parts)) {
        Some(side) => side,
        None => {
            return Err("furniture.place: auto handle needs the hinge side: place the hinges first or select a door attached to a cabinet body".into());
        }
    };
    Ok(match hinge_side {
        // The handle sits on the edge opposite the hinge side.
        HandleSide::Left => front.origin[0] + front.size[0] - offset,
        HandleSide::Right => front.origin[0] + offset,
    })
}

/// The vertical edge of `front` that already carries hinge cups, if unambiguous: a large blind recess whose world X is
/// near one of the front's vertical edges.
fn hinge_side_from_cups(front: &Part) -> Option<HandleSide> {
    let frame = front.panel.frame?;
    let mut sides = [0usize; 2];
    for h in front.panel.holes.iter().filter(|h| h.diameter >= MIN_CUP_DIAMETER - 0.01 && h.depth >= MIN_CUP_DEPTH) {
        let world = frame.apply(h.pos);
        let left = world[0] - front.origin[0];
        let right = front.origin[0] + front.size[0] - world[0];
        if left < right {
            sides[0] += 1;
        } else {
            sides[1] += 1;
        }
    }
    match (sides[0], sides[1]) {
        (n, m) if n > 0 && m == 0 => Some(HandleSide::Left),
        (n, m) if n == 0 && m > 0 => Some(HandleSide::Right),
        _ => None,
    }
}

/// The vertical edge of `front` whose side panel the cabinet attaches to, when the front belongs to a cabinet. A hinge
/// edge is a vertical `Kind::Body` panel that touches the front's left or right edge and shares its owner.
fn hinge_side_from_body(front: &Part, parts: &[Part]) -> Option<HandleSide> {
    let (lo, hi) = ([front.origin[0] - DIRECTION_EPS, front.origin[1] - DIRECTION_EPS], [front.origin[0] + front.size[0] + DIRECTION_EPS, front.origin[1] + front.size[1] + DIRECTION_EPS]);
    let vertical = |p: &Part| p.owner == front.owner && p.kind == Kind::Body && p.size[0] < p.size[1];
    let at_left = parts.iter().any(|p| vertical(p) && (p.origin[0] + p.size[0] - front.origin[0]).abs() < DIRECTION_EPS && p.origin[1] <= lo[1] && hi[1] <= p.origin[1] + p.size[1]);
    let at_right = parts.iter().any(|p| vertical(p) && (p.origin[0] - (front.origin[0] + front.size[0])).abs() < DIRECTION_EPS && p.origin[1] <= lo[1] && hi[1] <= p.origin[1] + p.size[1]);
    match (at_left, at_right) {
        (true, false) => Some(HandleSide::Left),
        (false, true) => Some(HandleSide::Right),
        _ => None,
    }
}

fn handle_frame(rec: &HandleRecognition, orientation: HandleOrientation, target: [f64; 3]) -> Result<Frame, String> {
    let front_normal = [0.0, 0.0, -1.0];
    let target_axis = match orientation {
        HandleOrientation::Horizontal => [1.0, 0.0, 0.0],
        HandleOrientation::Vertical => [0.0, 1.0, 0.0],
        HandleOrientation::Auto => unreachable!(),
    };
    let source_cross = cross(rec.dir, rec.axis);
    let target_cross = cross(front_normal, target_axis);
    let rotate = |v: [f64; 3]| {
        let axis = dot(v, rec.axis);
        let cross_part = dot(v, source_cross);
        let normal = dot(v, rec.dir);
        std::array::from_fn(|k| target_axis[k] * axis + target_cross[k] * cross_part + front_normal[k] * normal)
    };
    let mut frame = Frame { origin: [0.0; 3], x: rotate([1.0, 0.0, 0.0]), y: rotate([0.0, 1.0, 0.0]), z: rotate([0.0, 0.0, 1.0]) };
    frame.check().map_err(|e| format!("furniture.place: {e}"))?;
    let anchor = frame.dir(rec.anchor);
    for k in 0..3 {
        frame.origin[k] = target[k] - anchor[k];
    }
    frame.check().map_err(|e| format!("furniture.place: {e}"))?;
    Ok(frame)
}

fn validate_handle_holes(front: &Part, rec: &HandleRecognition, frame: &Frame, front_face: f64) -> Result<(), String> {
    for h in &rec.holes {
        let world = frame.apply(h.pos);
        if (world[2] - front_face).abs() > 0.05 || !same_direction(frame.dir(h.dir), [0.0, 0.0, -1.0]) {
            return Err("furniture.place: a handle mounting hole does not enter the front face".into());
        }
        let radius = h.diameter / 2.0;
        if world[0] - radius < front.origin[0] - DIRECTION_EPS || world[0] + radius > front.origin[0] + front.size[0] + DIRECTION_EPS || world[1] - radius < front.origin[1] - DIRECTION_EPS || world[1] + radius > front.origin[1] + front.size[1] + DIRECTION_EPS {
            return Err("furniture.place: the handle mounting pattern does not fit inside the front".into());
        }
    }
    Ok(())
}

fn validate_handle_assignments(parts: &[Part], front_i: usize, rec: &HandleRecognition, frame: &Frame, front_face: f64) -> Result<(), String> {
    let front = &parts[front_i];
    let panels: Vec<Panel> = parts.iter().map(|p| Panel { holes: Vec::new(), ..p.panel.clone() }).collect();
    let host_frame = front.panel.frame.ok_or("furniture.place: the selected front has no position")?;
    for (i, h) in rec.holes.iter().enumerate() {
        let world = WorldHole { pos: frame.apply(h.pos), dir: frame.dir(h.dir), ..*h };
        let mut hits = Vec::new();
        for (j, panel) in panels.iter().enumerate() {
            let mut candidate = panel.clone();
            if crate::panel::assign(std::slice::from_mut(&mut candidate), &[world]) == 0 {
                hits.push((j, candidate.holes[0]));
            }
        }
        if hits.len() != 1 || hits[0].0 != front_i {
            return Err(format!("furniture.place: handle operation {} has {} host candidates or hits the wrong part", i + 1, hits.len()));
        }
        let assigned = hits[0].1;
        if assigned.depth <= 0.0 {
            return Err(format!("furniture.place: handle operation {} has no remaining depth", i + 1));
        }
        let entry = host_frame.apply(assigned.pos);
        let direction = host_frame.dir(assigned.dir);
        if (entry[2] - front_face).abs() > 0.05 || !same_direction(direction, [0.0, 0.0, -1.0]) {
            return Err("furniture.place: a handle operation does not enter the front face".into());
        }
        if front.panel.holes.iter().any(|existing| {
            norm(std::array::from_fn(|k| existing.pos[k] - assigned.pos[k])) < 1e-6 && same_direction(normalized(existing.dir), normalized(assigned.dir)) && (existing.diameter - assigned.diameter).abs() < 1e-6
        }) {
            return Err("furniture.place: the front already has a coincident handle hole".into());
        }
    }
    Ok(())
}

fn place_handles(pr: &mut Project, path: String, hosts: Value, layout: Option<Value>) -> Result<Value, String> {
    let hosts: HandleHosts = serde_json::from_value(hosts).map_err(|e| format!("furniture.place: {e}"))?;
    let layout: HandleLayout = match layout {
        Some(v) => serde_json::from_value(v).map_err(|e| format!("furniture.place: {e}"))?,
        None => HandleLayout::default(),
    };
    let model = crate::library::read(std::path::Path::new(&path))?;
    check_profile_metadata(&model, PlacementProfile::Handle)?;
    let rec = recognize_handle(&model)?;
    let parts = crate::design::build(pr)?;
    let front_i = hosts.front.find(&parts).ok_or_else(|| format!("furniture.place: front reference {}/{}/{} no longer exists", hosts.front.owner, hosts.front.id, hosts.front.nth))?;
    let front = &parts[front_i];
    check_handle_host(front)?;
    let orientation = match layout.orientation {
        HandleOrientation::Auto => {
            if front.size[0] > front.size[1] { HandleOrientation::Horizontal } else if front.size[1] > front.size[0] { HandleOrientation::Vertical } else if front.kind == Kind::Drawer { HandleOrientation::Horizontal } else { HandleOrientation::Vertical }
        }
        o => o,
    };
    let center_x = front.origin[0] + front.size[0] / 2.0;
    let center_y = front.origin[1] + front.size[1] / 2.0;
    let (target_x, target_y, offsets, scheme_name) = if let Some(anchor) = layout.anchor {
        if layout.scheme != HandleScheme::Center || layout.top_offset.is_some() || layout.side.is_some() || layout.side_offset.is_some() || layout.vertical_offset.is_some() {
            return Err("furniture.place: the anchor handle placement cannot be combined with scheme, top_offset, side, side_offset or vertical_offset".into());
        }
        if !anchor.horizontal_offset.is_finite() || anchor.horizontal_offset < 0.0 || !anchor.vertical_offset.is_finite() || anchor.vertical_offset < 0.0 {
            return Err("furniture.place: handle anchor offsets must be finite and non-negative".into());
        }
        let x = match anchor.horizontal {
            HorizontalAnchor::Center => center_x,
            HorizontalAnchor::Auto => auto_handle_edge(front, &parts, anchor.horizontal_offset)?,
            HorizontalAnchor::Left => front.origin[0] + anchor.horizontal_offset,
            HorizontalAnchor::Right => front.origin[0] + front.size[0] - anchor.horizontal_offset,
        };
        let y = match anchor.vertical {
            VerticalAnchor::Center => center_y,
            VerticalAnchor::Top => front.origin[1] + front.size[1] - anchor.vertical_offset,
            VerticalAnchor::Bottom => front.origin[1] + anchor.vertical_offset,
        };
        (x, y, json!({"horizontal": anchor.horizontal, "horizontal_offset": anchor.horizontal_offset, "vertical": anchor.vertical, "vertical_offset": anchor.vertical_offset}), "anchor")
    } else {
        match layout.scheme {
            HandleScheme::Center => {
                if layout.top_offset.is_some() || layout.side.is_some() || layout.side_offset.is_some() || layout.vertical_offset.is_some() {
                    return Err("furniture.place: the center handle scheme does not use top, side or vertical offsets".into());
                }
                (center_x, center_y, json!({}), "center")
            }
            HandleScheme::Top => {
                if layout.side.is_some() || layout.side_offset.is_some() || layout.vertical_offset.is_some() {
                    return Err("furniture.place: the top handle scheme does not use side or vertical offsets".into());
                }
                let offset = layout.top_offset.unwrap_or(50.0);
                if !offset.is_finite() || offset < 0.0 {
                    return Err("furniture.place: top_offset must be finite and non-negative".into());
                }
                (center_x, front.origin[1] + front.size[1] - offset, json!({"top_offset": offset}), "top")
            }
            HandleScheme::Side => {
                if layout.top_offset.is_some() {
                    return Err("furniture.place: the side handle scheme does not use top_offset".into());
                }
                let side = layout.side.ok_or("furniture.place: the side handle scheme requires side left or right")?;
                let side_offset = layout.side_offset.unwrap_or(50.0);
                let vertical_offset = layout.vertical_offset.unwrap_or(0.0);
                if !side_offset.is_finite() || side_offset < 0.0 || !vertical_offset.is_finite() {
                    return Err("furniture.place: side_offset must be finite and non-negative and vertical_offset must be finite".into());
                }
                let x = if side == HandleSide::Left { front.origin[0] + side_offset } else { front.origin[0] + front.size[0] - side_offset };
                let side_name = if side == HandleSide::Left { "left" } else { "right" };
                (x, center_y + vertical_offset, json!({"side": side_name, "side_offset": side_offset, "vertical_offset": vertical_offset}), "side")
            }
        }
    };
    let front_face = front.origin[2] + front.size[2];
    let frame = handle_frame(&rec, orientation, [target_x, target_y, front_face])?;
    validate_handle_holes(front, &rec, &frame, front_face)?;
    validate_handle_assignments(&parts, front_i, &rec, &frame, front_face)?;
    if crate::design::furniture(pr).iter().any(|(f, existing)| f.source == path && same_frame(existing, &frame)) {
        return Err("furniture.place: the same source and frame are already placed".into());
    }
    let id = pr.next_id();
    pr.objects.push(Object::Furniture(Furniture {
        id,
        name: model.name.clone(),
        kind: crate::i18n::bazis("library.handle").to_string(),
        source: path,
        frame,
        holes: rec.holes.clone(),
        lo: model.lo,
        hi: model.hi,
    }));
    let hole_centers: Vec<[f64; 3]> = rec.holes.iter().map(|h| frame.apply(h.pos)).collect();
    Ok(json!({
        "id": id,
        "count": 1,
        "kind": "handle",
        "orientation": if orientation == HandleOrientation::Horizontal { "horizontal" } else { "vertical" },
        "scheme": scheme_name,
        "pattern_span": rec.span,
        "frame": frame,
        "hole_centers": hole_centers,
        "offsets": offsets
    }))
}

fn place_hinges(pr: &mut Project, path: String, hosts: Value, layout: Option<Value>) -> Result<Value, String> {
    let hosts: HingeHosts = serde_json::from_value(hosts).map_err(|e| format!("furniture.place: {e}"))?;
    let layout: HingeLayout = match layout {
        Some(v) => serde_json::from_value(v).map_err(|e| format!("furniture.place: {e}"))?,
        None => HingeLayout::default(),
    };
    let model = crate::library::read(std::path::Path::new(&path))?;
    check_profile_metadata(&model, PlacementProfile::Hinge)?;
    let candidates = recognize_hinges(&model)?;
    let parts = crate::design::build(pr)?;
    let door_i = hosts.door.find(&parts).ok_or_else(|| format!("furniture.place: door reference {}/{}/{} no longer exists", hosts.door.owner, hosts.door.id, hosts.door.nth))?;
    let body_i = hosts.body.find(&parts).ok_or_else(|| format!("furniture.place: body reference {}/{}/{} no longer exists", hosts.body.owner, hosts.body.id, hosts.body.nth))?;
    if door_i == body_i {
        return Err("furniture.place: door and body must be different parts".into());
    }
    let door = &parts[door_i];
    let body = &parts[body_i];
    check_host(door, Kind::Door, Some(2), "door")?;
    let body_frame = check_host(body, Kind::Body, None, "body")?;
    let host_axis = project_axis(body_frame.z).map(|(axis, _)| axis).ok_or("furniture.place: the body has no project thickness axis")?;
    let geometry = infer_geometry(door, body, host_axis)?;
    if layout.grid_origin.is_some() && !layout.system32 {
        return Err("furniture.place: grid_origin requires system32".into());
    }
    let grid_origin = layout.grid_origin.unwrap_or(0.0);
    let end_offset = layout.end_offset.unwrap_or(100.0);
    let span = door.size[geometry.layout_axis];
    if layout.count.is_some() && !layout.count_rules.is_empty() {
        return Err("furniture.place: count cannot be combined with count_rules".into());
    }
    let selected_count = if layout.count_rules.is_empty() { layout.count } else { Some(hinge_count_from_rules(&layout.count_rules, span)?) };
    let mut valid = Vec::new();
    let mut first_error = None;
    for rec in candidates {
        let radius = rec.cup.diameter / 2.0;
        let attempt = (|| -> Result<(Vec<f64>, Vec<Frame>), String> {
            if door.size[0] <= rec.cup.diameter || door.size[1] <= rec.cup.diameter {
                return Err(format!("furniture.place: the door is smaller than the {:.2} mm cup", rec.cup.diameter));
            }
            if rec.cup.depth > door.panel.thickness + 1e-9 {
                return Err("furniture.place: the cup is deeper than the door".into());
            }
            if end_offset < radius {
                return Err(format!("furniture.place: end_offset must keep the {:.2} mm cup inside the door", rec.cup.diameter));
            }
            let mut offsets = hinge_heights(span, selected_count, end_offset)?;
            if layout.system32 {
                snap_system32(&mut offsets, door, geometry, &rec, grid_origin)?;
            }
            let mut frames = Vec::with_capacity(offsets.len());
            for &offset in &offsets {
                let frame = placement_frame(&rec, door, geometry, offset)?;
                let cup = frame.apply(rec.cup.pos);
                for axis in [geometry.host_axis, geometry.layout_axis] {
                    if cup[axis] < door.origin[axis] + radius || cup[axis] > door.origin[axis] + door.size[axis] - radius {
                        return Err("furniture.place: the cup does not fit inside the door with the selected body and model".into());
                    }
                }
                validate_assignments(&parts, door_i, body_i, &rec, &frame, geometry)?;
                if layout.system32 {
                    validate_system32(&rec, &frame, geometry, grid_origin)?;
                }
                frames.push(frame);
            }
            Ok((offsets, frames))
        })();
        match attempt {
            Ok((offsets, frames)) => valid.push((rec, offsets, frames)),
            Err(e) => {
                if first_error.is_none() {
                    first_error = Some(e);
                }
            }
        }
    }
    let (rec, offsets, frames) = match valid.len() {
        1 => valid.pop().unwrap(),
        0 => return Err(first_error.unwrap_or_else(|| "furniture.place: no hinge mounting topology could be placed".into())),
        n => return Err(format!("furniture.place: {n} hinge mounting topologies satisfy the selected hosts; the model needs calibration")),
    };
    for frame in &frames {
        if crate::design::furniture(pr).iter().any(|(f, existing)| f.source == path && same_frame(existing, frame)) {
            return Err("furniture.place: the same source and frame are already placed".into());
        }
    }
    if door.panel.holes.iter().any(|h| h.diameter >= MIN_CUP_DIAMETER - 0.01) {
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
            source: path.clone(),
            frame,
            holes: rec.holes.clone(),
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
        "cup_diameter": rec.cup.diameter,
        "cup_edge_offset": cup_edge_offset,
        "layout": if layout.system32 { "uniform-system32" } else { "uniform" },
        "system32": layout.system32,
        "grid_origin": grid_origin
    }))
}

pub fn place_fr3d(pr: &mut Project, p: &Value) -> Result<Value, String> {
    let a: PlaceArgs = serde_json::from_value(p.clone()).map_err(|e| format!("furniture.place: {e}"))?;
    let Some(hosts) = a.hosts.as_object() else {
        return Err("furniture.place: hosts must be an object".into());
    };
    if hosts.len() == 1 && hosts.contains_key("front") {
        place_handles(pr, a.path, a.hosts, a.layout)
    } else if hosts.len() == 2 && hosts.contains_key("door") && hosts.contains_key("body") {
        place_hinges(pr, a.path, a.hosts, a.layout)
    } else {
        Err("furniture.place: hosts must be {front} for a handle or {door, body} for a hinge".into())
    }
}

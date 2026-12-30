//! Project commands: `Session::execute(command, JSON)` with undo and redo.

use super::*;

/// Editing state: the project and the undo history.
pub struct Session {
    pub project: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
}

/// Command reference: name → parameter description. Also shown by the CLI and MCP.
pub const COMMANDS: &[(&str, &str)] = &[
    ("project.get", "the whole project as JSON"),
    ("project.rename", "{name}"),
    ("guide.add", "{axis: x|y|z, at: mm} → {index}. A guide line across the model: x — vertical in the front view, y — horizontal, z — depth; dragged and resized parts snap to it"),
    ("guide.set", "{index, at?, hidden?: true|false} — move, hide or show a guide line"),
    ("guide.remove", "{index}"),
    ("guide.clear", "remove every guide line"),
    ("guide.hide_all", "hide every guide line (they stay in the project)"),
    ("guide.show_all", "show every guide line"),
    ("dimension.add", "{a: [x,y,z], b: [x,y,z], axis?: x|y|z, offset?: [dx,dy,dz]} → {index}. A dimension between two part corners, along an axis or straight without it; offset — where its line is, from the first corner. It follows the parts and goes away with them"),
    ("dimension.set", "{index, offset: [dx,dy,dz]} — move a dimension's line"),
    ("dimension.remove", "{index}"),
    ("dimension.usual", "{ids?: objects, all by default} → {added}. The usual dimensions of cabinets: width, height, depth, sections, the height of the fronts; those already there are not repeated"),
    ("dimension.clear", "remove every dimension"),
    ("material.add", "{name, thickness, article?, sheet?: [length, width], coef?, trim?: edge trim, kerf?: saw kerf, price?: per m², price_per_sheet?: true — show the price per sheet, weight?: kg per m²}"),
    ("material.set", "{name, ...fields} — change a material"),
    ("material.replace", "{from, to, ids?} → {changed} — replace a material everywhere (carcass, doors, back panels, countertops, panels) or only in objects ids; changed counts template fields and panels"),
    ("edge.replace", "{from, to, ids?} → {changed} — replace an edge banding everywhere or only in objects ids; changed counts template fields and panels"),
    ("material.remove", "{name} — delete a material; refused while it is in use"),
    ("edge.add", "{name, thickness, article?, width?, price?: per metre}"),
    ("edge.set", "{name, ...fields} — change an edge banding (price per metre and so on)"),
    ("edge.remove", "{name} — delete an edge banding; refused while parts use it"),
    ("cabinet.add", "{width, height, depth, material, name?, edge?, plinth?, legs?: true — the plinth on adjustable legs instead of a board, back?, back_groove?: {offset?: 16, depth?: 8} — the back panel in grooves, doors?, door_material?, door_gap?, drawers?: [front heights, bottom up; 0 — auto], drawer_depth?, drawer_section?, position?: [x,y,z]} → {id}. A wall unit: plinth 0 and a position with height, e.g. [0, 1400, 250]"),
    ("cabinet.set", "{id, ...cabinet fields} — change the parameters"),
    ("cabinet.remove", "{id}"),
    ("shelf.add", "{cabinet, height, section?}"),
    ("shelf.remove", "{cabinet, index}"),
    ("partition.add", "{cabinet, x}"),
    ("partition.remove", "{cabinet, index}"),
    ("countertop.add", "{material, length, depth, position?: [x,y,z] of the left bottom back corner, edge?, name?} → {id}"),
    ("countertop.set", "{id, ...fields}"),
    ("countertop.remove", "{id}"),
    ("corner.add", "{width_x, width_z, height, depth, material, edge?, plinth?, back?, shelves?: [heights], doors?: true, door_material?, door_gap?, position?: [x,y,z] of the back corner, name?} → {id}. An L-shaped corner unit: wings along X and Z from the room corner"),
    ("corner.set", "{id, ...fields}"),
    ("corner.remove", "{id}"),
    ("panel.add", "{material, plane: front|horizontal|vertical, size: [a, b], position?: [x,y,z] min corner of the box, name?, texture?: Horizontal|Vertical|Default, kind?: body|back|door|drawer, block?} → {id}. Contour size: front — width×height, horizontal — width×depth, vertical — depth×height; thickness comes from the material"),
    ("panel.fill", "{material, plane, at: [x, y] a point in the opening in the front view, gaps?: [4 offsets], name?, kind?} → {id}. A panel filling the opening between the nearest parts (doors don't count), like “~” in Bazis. horizontal — bottom face at height y, gaps [left, right, back, front]; vertical — left face at x, gaps [back, front, bottom, top]; front — flush with the front of the opening, gaps [left, right, bottom, top]"),
    ("panel.edge", "{id, segments: [edge numbers], edge: edge banding name | null, clip?: true — trim the blank by the banding thickness, allowance?: jointing allowance, mm} — edge banding on panel edges; null removes it"),
    ("panel.groove", "{id, segment: edge number, width, depth, offset?: from the edge, mm (0), face?: back|front, start?: inset from edge start, end?: inset from edge end (mm, default 0), name?} → {index}. A groove along a straight panel edge"),
    ("panel.groove_remove", "{id, index} — remove a panel groove"),
    ("panel.box", "{id, lo: [x,y,z], hi: [x,y,z]} — an axis-aligned rectangular panel fills the box (size handles); across the thickness the box equals the thickness"),
    ("panel.resize", "{id, size: [a, b]} — new size of a rectangular panel (edge banding is kept)"),
    ("panel.corner", "{id, at: [x, y] a contour vertex, radius? | chamfer?} — a fillet or chamfer of a corner between two lines"),
    ("panel.cutout", "{id, center: [x, y], radius? | size?: [w, h]} — a round or rectangular cut-out"),
    ("panel.contour", "{id, segs: [{Line:{a,b}} | {Arc:{a,b,c,ccw}} | {Circle:{c,r}}]} — the whole contour (in panel axes); closure and self-intersections are checked"),
    ("object.move", "{ids: [numbers], d: [dx, dy, dz]} — move cabinets, units, countertops, panels, blocks"),
    ("object.rotate", "{ids, axis: x|y|z, angle: degrees, center?: [x,y,z]} — rotate panels and blocks (templates after “Explode”)"),
    ("object.mirror", "{ids, axis: x|y|z, at: plane coordinate, copy?: true — a mirrored copy} → {ids}"),
    ("object.copy", "{ids, d: [dx, dy, dz], count?: n} → {ids} — copies offset by d, 2d, … (an array)"),
    ("object.remove", "{ids} — delete objects"),
    ("object.reparent", "{ids, block?: block id; none — the project root} — move panels, blocks and hardware into another block; they stay where they are"),
    ("block.create", "{ids, name?} → {id} — group panels and blocks into a block"),
    ("block.explode", "{id} — explode a block: its contents move to the project root"),
    ("fastener.add", "{kind: fastener name, a, b: numbers of two joined panels (the edge of one on the face of the other), positions?: [mm along the joint], outside?: true — cam cup outside} → {id}. Holes with coordinates appear on both panels; built-in kinds: “Confirmat 7x50”, “Minifix 15 cam”, “Dowel 8x30”, “Shelf support 5”"),
    ("fastener.auto", "{kind, ids?: [panels], outside?: true} → {ids} — fasteners on every panel joint (like “Fasteners on joints” in Bazis). Cabinets and corner units have the fastener parameter"),
    ("fastener.set", "{id, outside?: true — cam cup outside the carcass (inside by default)}"),
    ("fastener.remove", "{id}"),
    ("door.add", "{at: [x, y] a point in the opening in the front view, material, mount?: overlay|half|inset (overlay by default), double?: true, gap?: 2, edge?, hinges?: left|right|none} → {block id}. A door with hinges: a ⌀35 cup in the door, the plate in the side; the number of hinges depends on height"),
    ("drawers.add", "{at, material, heights: [fronts, bottom up; 0 — auto, sharing the rest of the opening], mount?: overlay|half|inset, gap?: 2, depth?: runner length, bottom?: bottom material, edge?} → {block id}. Drawers into an opening: boxes, fronts, runners with drilling in the sides"),
    ("furniture.add", "{path: a .fr3d file, position?: [x,y,z] min corner of the box, on?: PartRef — screwed to the middle of this part's face, name?} → {id}. A hardware model: its holes go into the panels it touches; move it with object.move/rotate"),
    ("fastener.def", "{name, holes: [{panel: a|b, at, at_t?, at_tb?, dir, diameter, depth, depth_t?}], offset, step, min, max, grid?: 32 — spacing a multiple of it, centred, rows?: [below, above] — spare holes in A, rename_from?} — save a fastener scheme; rename_from: old name — renames a custom scheme and moves the model's references to the new name"),
    ("fastener.def_remove", "{name} — delete an unused custom scheme or restore a modified built-in scheme"),
    ("furniture.place", "{path, hosts: {front: PartRef} | {door, body: PartRef}, layout?} → {id, count, ...}; a PartRef is `ref` from “parts”. {front} — a door or drawer front gets a handle; layout: {orientation?: auto|horizontal|vertical, anchor?: {horizontal?: center|left|right|auto, horizontal_offset?: 50, vertical?: center|top|bottom, vertical_offset?: 50}}: offsets run from the front's edge to the middle of the screws, auto — opposite the hinges. {door, body} — an overlay door gets hinges on a side, top or bottom panel at its edge; layout: {count? | count_rules?: [{max_span, count}], end_offset?: 100, system32?, grid_origin?: 0 from the panel's end}. Refused when the model is not recognised or a hole would land wrong"),
    ("furniture.cut", "{id, size?: [w, h], radius?: of the corners, round?: bool — a circle as wide as w, remove?: true} → {size, radius, round}. Lets a placed model (a socket) into the panel it stands on: a through cut-out for its body with 1 mm around, or of the given size; it moves and goes away with the model"),
    ("furniture.relink", "{map: [{from, to}]} → {changed} — another file for placed hardware models; refused if the new model lacks their holes"),
    ("panel.set", "{id, name?, material?, frame?: {origin, x, y, z}, ...fields} — a panel of the object tree"),
    ("panel.turn_texture", "{ids: panels or blocks} → {turned}. Turns the grain of the panels by 90°: in 3D, in the parts list and in cutting"),
    ("panel.remove", "{id}"),
    ("block.set", "{id, name?, frame?} — a block of the object tree"),
    ("block.remove", "{id} — a block with all its contents"),
    ("cabinet.explode", "{id} — explode a cabinet: its parts become panels of a block with the same number (likewise corner.explode, countertop.explode)"),
    ("parts", "the parts list: ref {owner,id,nth}, name, kind, material, length, width, thickness, origin, size, cabinet"),
    ("check", "model check: overlapping panels, fasteners and hardware without a panel, parts larger than a sheet → [{kind, message, parts}]"),
    ("undo", "undo the last change"),
    ("redo", "redo what was undone"),
];

fn field<'a>(p: &'a Value, key: &str) -> Result<&'a Value, String> {
    p.get(key).ok_or_else(|| format!("the “{key}” parameter is missing"))
}
fn f(p: &Value, key: &str) -> Result<f64, String> {
    field(p, key)?.as_f64().ok_or_else(|| format!("“{key}” must be a number"))
}
fn s<'a>(p: &'a Value, key: &str) -> Result<&'a str, String> {
    field(p, key)?.as_str().ok_or_else(|| format!("“{key}” must be a string"))
}
fn idx(p: &Value, key: &str) -> Result<usize, String> {
    field(p, key)?.as_u64().map(|v| v as usize).ok_or_else(|| format!("“{key}” must be a whole number ≥ 0"))
}

/// Overlays the fields of `patch` onto `base` (except `except`) and parses the result back.
fn patch<T: Serialize + for<'de> Deserialize<'de>>(base: &T, patch: &Value, except: &str) -> Result<T, String> {
    let mut v = serde_json::to_value(base).map_err(|e| e.to_string())?;
    let (Some(obj), Some(changes)) = (v.as_object_mut(), patch.as_object()) else {
        return Err("the parameters must be an object".into());
    };
    for (k, val) in changes {
        if k != except {
            obj.insert(k.clone(), val.clone());
        }
    }
    serde_json::from_value(v).map_err(|e| format!("parameters: {e}"))
}

impl Session {
    pub fn new(project: Project) -> Self {
        Session { project, undo: Vec::new(), redo: Vec::new() }
    }

    /// Replaces the whole project (script result): one undo entry; the project must build.
    pub fn apply_project(&mut self, next: Project) -> Result<(), String> {
        build(&next)?;
        self.undo.push(std::mem::replace(&mut self.project, next));
        self.redo.clear();
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Executes a command. The change is applied only if the product still builds afterwards.
    pub fn execute(&mut self, cmd: &str, p: &Value) -> Result<Value, String> {
        match cmd {
            "project.get" => return serde_json::to_value(&self.project).map_err(|e| e.to_string()),
            "check" => return serde_json::to_value(super::analysis::analyze(&self.project)?).map_err(|e| e.to_string()),
            "parts" => {
                let parts = build(&self.project)?;
                return Ok(Value::Array(
                    parts
                        .iter()
                        .enumerate()
                        .map(|(i, part)| {
                            let nth = parts[..i].iter().filter(|p| p.owner == part.owner && p.id == part.id).count();
                            let (l, w) = part.panel.cut_size();
                            json!({
                                "ref": {"owner": part.owner, "id": part.id, "nth": nth},
                                "pos": part.panel.pos, "name": part.panel.name, "owner": part.owner,
                                "kind": part.kind, "origin": part.origin, "size": part.size,
                                "material": crate::panel::material_name(&part.panel.material),
                                "length": l, "width": w, "thickness": part.panel.thickness,
                            })
                        })
                        .collect(),
                ));
            }
            "undo" | "redo" => {
                let (from, to) = if cmd == "undo" { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
                let prev = from.pop().ok_or("nothing to undo/redo")?;
                to.push(std::mem::replace(&mut self.project, prev));
                return Ok(Value::Null);
            }
            _ => {}
        }
        let mut next = self.project.clone();
        let out = apply(&mut next, cmd, p)?;
        let parts = build(&next)?;
        if !next.dimensions.is_empty() && next != self.project {
            super::dimension::follow(&mut next.dimensions, &build(&self.project).unwrap_or_default(), &parts);
        }
        // Nothing changed (a guide line where one already is): no empty undo step.
        if next != self.project {
            self.undo.push(std::mem::replace(&mut self.project, next));
            self.redo.clear();
        }
        Ok(out)
    }
}

fn cabinet_mut<'a>(pr: &'a mut Project, p: &Value, key: &str) -> Result<&'a mut Cabinet, String> {
    let id = idx(p, key)? as u32;
    pr.cabinets.iter_mut().find(|c| c.id == id).ok_or_else(|| format!("no cabinet {id}"))
}

/// Project item with an id and a name: countertop, corner unit.
trait Item: Serialize + for<'de> Deserialize<'de> {
    fn id(&self) -> u32;
    fn name(&mut self) -> &mut String;
}
impl Item for Countertop {
    fn id(&self) -> u32 {
        self.id
    }
    fn name(&mut self) -> &mut String {
        &mut self.name
    }
}
impl Item for Corner {
    fn id(&self) -> u32 {
        self.id
    }
    fn name(&mut self) -> &mut String {
        &mut self.name
    }
}

/// Commands `*.add` (→ {id}), `*.set` {id, ...fields}, `*.remove` {id} over a list of items.
fn item<T: Item>(list: &mut Vec<T>, next_id: u32, cmd: &str, p: &Value, what: &str) -> Result<Value, String> {
    if cmd.ends_with(".add") {
        let id = next_id;
        let mut v = p.clone();
        v.as_object_mut().ok_or("the parameters must be an object")?.insert("id".into(), json!(id));
        let mut x: T = serde_json::from_value(v).map_err(|e| format!("{what}: {e}"))?;
        if x.name().is_empty() {
            *x.name() = format!("{what} {id}");
        }
        list.push(x);
        return Ok(json!({ "id": id }));
    }
    let id = idx(p, "id")? as u32;
    let i = list.iter().position(|x| x.id() == id).ok_or_else(|| format!("{what}: no number {id}"))?;
    if cmd.ends_with(".set") {
        list[i] = patch(&list[i], p, "id")?;
    } else {
        list.remove(i);
    }
    Ok(Value::Null)
}

fn apply(pr: &mut Project, cmd: &str, p: &Value) -> Result<Value, String> {
    match cmd {
        "project.rename" => pr.name = s(p, "name")?.into(),
        "dimension.add" => {
            let point = |k: &str| p.get(k).cloned().and_then(|v| serde_json::from_value::<[f64; 3]>(v).ok()).filter(|v| v.iter().all(|c| c.is_finite()));
            let (a, b) = (point("a").ok_or("a: [x, y, z]")?, point("b").ok_or("b: [x, y, z]")?);
            let axis = match p.get("axis").filter(|v| !v.is_null()) {
                None => None,
                Some(v) => Some(["x", "y", "z"].iter().position(|n| v.as_str() == Some(n)).ok_or("axis: x, y or z")?),
            };
            let offset = if p.get("offset").is_some() { point("offset").ok_or("offset: [dx, dy, dz]")? } else { [0.0; 3] };
            if super::dimension::Placed::new(a, b, axis, offset).length() < 0.1 {
                return Err("the two corners are at the same place along this axis".into());
            }
            let (a, b) = super::dimension::anchors(&build(pr)?, a, b)?;
            pr.dimensions.push(super::dimension::Dimension { a, b, axis, offset });
            return Ok(json!({ "index": pr.dimensions.len() - 1 }));
        }
        "dimension.set" | "dimension.remove" => {
            let i = idx(p, "index")?;
            let d = pr.dimensions.get_mut(i).ok_or_else(|| format!("no dimension {i}"))?;
            if cmd == "dimension.remove" {
                pr.dimensions.remove(i);
            } else {
                d.offset = p.get("offset").cloned().and_then(|v| serde_json::from_value::<[f64; 3]>(v).ok()).filter(|v| v.iter().all(|c| c.is_finite())).ok_or("offset: [dx, dy, dz]")?;
            }
        }
        "dimension.usual" => {
            let ids: Vec<u32> = p.get("ids").filter(|v| !v.is_null()).map_or(Ok(Vec::new()), |v| serde_json::from_value(v.clone()).map_err(|e| format!("ids: {e}")))?;
            let new = super::dimension::usual(&build(pr)?, &ids, &pr.dimensions);
            let added = new.len();
            pr.dimensions.extend(new);
            return Ok(json!({ "added": added }));
        }
        "dimension.clear" => pr.dimensions.clear(),
        "guide.add" => {
            let g: Guide = serde_json::from_value(p.clone()).map_err(|e| format!("guide: {e}"))?;
            if let Some(i) = pr.guides.iter().position(|o| o.axis == g.axis && (o.at - g.at).abs() < 0.5) {
                // A hidden line in that place comes back.
                pr.guides[i].hidden = false;
                return Ok(json!({ "index": i }));
            }
            pr.guides.push(g);
            return Ok(json!({ "index": pr.guides.len() - 1 }));
        }
        "guide.set" => {
            let i = idx(p, "index")?;
            let axis = pr.guides.get(i).ok_or_else(|| format!("no guide {i}"))?.axis;
            if let Some(h) = p.get("hidden") {
                pr.guides[i].hidden = h.as_bool().ok_or("hidden: true or false")?;
            }
            if p.get("at").is_some() {
                let at = f(p, "at")?;
                // Moved onto another line of the same axis: one line stays.
                if let Some(j) = pr.guides.iter().enumerate().position(|(j, o)| j != i && o.axis == axis && (o.at - at).abs() < 0.5) {
                    // The line that stays is shown: a visible line dropped there must not vanish.
                    pr.guides[j].hidden = false;
                    pr.guides.remove(i);
                } else {
                    pr.guides[i].at = at;
                }
            }
        }
        "guide.hide_all" | "guide.show_all" => {
            for g in &mut pr.guides {
                g.hidden = cmd == "guide.hide_all";
            }
        }
        "guide.remove" => {
            let i = idx(p, "index")?;
            if i >= pr.guides.len() {
                return Err(format!("no guide {i}"));
            }
            pr.guides.remove(i);
        }
        "guide.clear" => pr.guides.clear(),
        "material.add" => {
            let m: Material = serde_json::from_value(p.clone()).map_err(|e| format!("material: {e}"))?;
            if pr.materials.iter().any(|x| x.name == m.name) {
                return Err(format!("material “{}” already exists", m.name));
            }
            if !(m.thickness > 0.0 && m.sheet.0 > 0.0 && m.sheet.1 > 0.0 && m.coef > 0.0) {
                return Err("thickness, sheet size and factor must be greater than zero".into());
            }
            if m.price < 0.0 || m.weight < 0.0 {
                return Err("price and weight cannot be negative".into());
            }
            pr.materials.push(m);
        }
        "material.set" => {
            let name = s(p, "name")?;
            let i = pr.materials.iter().position(|m| m.name == name).ok_or_else(|| format!("no material “{name}”"))?;
            let m: Material = patch(&pr.materials[i], p, "name")?;
            if m.price < 0.0 || m.weight < 0.0 {
                return Err("price and weight cannot be negative".into());
            }
            pr.materials[i] = m;
        }
        "material.remove" => {
            let name = s(p, "name")?;
            let i = pr.materials.iter().position(|m| m.name == name).ok_or_else(|| format!("no material “{name}”"))?;
            pr.materials.remove(i);
            // Parts without their own material don't build, so it is used somewhere.
            if build(pr).is_err() {
                return Err(format!("material “{name}” is used by parts — replace it there first"));
            }
        }
        "edge.remove" => {
            let name = s(p, "name")?;
            let i = pr.edges.iter().position(|e| e.name == name).ok_or_else(|| format!("no edge banding “{name}”"))?;
            let templates = pr.cabinets.iter().map(|c| &c.edge).chain(pr.corners.iter().map(|c| &c.edge)).chain(pr.countertops.iter().map(|c| &c.edge));
            let mut used = templates.flatten().any(|e| e == name);
            used |= pr.panels().iter().flat_map(|p| &p.edges).any(|e| e.material.split('\r').next() == Some(name));
            if used {
                return Err(format!("edge banding “{name}” is on parts — remove or replace it there first"));
            }
            pr.edges.remove(i);
        }
        "material.replace" | "edge.replace" => return replace(pr, cmd, p),
        "edge.set" => {
            let name = s(p, "name")?;
            let i = pr.edges.iter().position(|e| e.name == name).ok_or_else(|| format!("no edge banding “{name}”"))?;
            let e: EdgeMaterial = patch(&pr.edges[i], p, "name")?;
            if e.price < 0.0 {
                return Err("price and weight cannot be negative".into());
            }
            pr.edges[i] = e;
        }
        "edge.add" => {
            let e: EdgeMaterial = serde_json::from_value(p.clone()).map_err(|e| format!("edge banding: {e}"))?;
            if pr.edges.iter().any(|x| x.name == e.name) {
                return Err(format!("edge banding “{}” already exists", e.name));
            }
            if e.price < 0.0 {
                return Err("price and weight cannot be negative".into());
            }
            pr.edges.push(e);
        }
        "cabinet.add" => {
            let id = pr.next_id();
            let mut v = p.clone();
            v.as_object_mut().ok_or("the parameters must be an object")?.insert("id".into(), json!(id));
            let mut c: Cabinet = serde_json::from_value(v).map_err(|e| format!("cabinet: {e}"))?;
            if c.name.is_empty() {
                c.name = crate::i18n::t(format!("Cabinet {id}"));
            }
            pr.cabinets.push(c);
            return Ok(json!({ "id": id }));
        }
        "cabinet.set" => {
            let c = cabinet_mut(pr, p, "id")?;
            *c = patch(&*c, p, "id")?;
        }
        "cabinet.remove" => {
            let id = idx(p, "id")? as u32;
            let n = pr.cabinets.len();
            pr.cabinets.retain(|c| c.id != id);
            if pr.cabinets.len() == n {
                return Err(format!("no cabinet {id}"));
            }
        }
        "shelf.add" => {
            let shelf = Shelf { section: p.get("section").and_then(Value::as_u64).unwrap_or(0) as usize, height: f(p, "height")? };
            cabinet_mut(pr, p, "cabinet")?.shelves.push(shelf);
        }
        "shelf.remove" => {
            let i = idx(p, "index")?;
            let c = cabinet_mut(pr, p, "cabinet")?;
            if i >= c.shelves.len() {
                return Err(format!("no shelf {i}"));
            }
            c.shelves.remove(i);
        }
        "partition.add" => {
            let x = f(p, "x")?;
            cabinet_mut(pr, p, "cabinet")?.partitions.push(x);
        }
        "partition.remove" => {
            let i = idx(p, "index")?;
            let c = cabinet_mut(pr, p, "cabinet")?;
            if i >= c.partitions.len() {
                return Err(format!("no partition {i}"));
            }
            c.partitions.remove(i);
        }
        "countertop.add" | "countertop.set" | "countertop.remove" => {
            let id = pr.next_id();
            return item(&mut pr.countertops, id, cmd, p, "Countertop");
        }
        "corner.add" | "corner.set" | "corner.remove" => {
            let id = pr.next_id();
            return item(&mut pr.corners, id, cmd, p, "Corner unit");
        }
        "panel.add" => return panel_add(pr, p),
        "panel.fill" => return panel_fill(pr, p),
        "panel.edge" => return panel_edge(pr, p),
        "panel.groove" => return panel_groove(pr, p),
        "panel.groove_remove" => {
            let (id, index) = (idx(p, "id")? as u32, idx(p, "index")?);
            let Some(Object::Panel(fp)) = find_mut(&mut pr.objects, id) else { return Err(format!("no panel {id}")) };
            if index >= fp.grooves.len() {
                return Err(format!("the panel has {} grooves, there is no groove {index}", fp.grooves.len()));
            }
            fp.grooves.remove(index);
            return Ok(Value::Null);
        }
        "door.add" => return fronts::door(pr, p),
        "drawers.add" => return fronts::drawers(pr, p),
        "furniture.add" => {
            let path = s(p, "path")?;
            let m = crate::library::read(std::path::Path::new(path))?;
            let position: [f64; 3] = match p.get("position") {
                Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("position: {e}"))?,
                None => [0.0; 3],
            };
            // The model's bounding box min corner lands at `position`.
            let mut frame = Frame { origin: std::array::from_fn(|k| position[k] - m.lo[k]), ..Frame::IDENTITY };
            if let Some(on) = p.get("on").filter(|v| !v.is_null()) {
                let on: crate::hardware::PartRef = serde_json::from_value(on.clone()).map_err(|e| format!("on: {e}"))?;
                let parts = build(pr)?;
                let part = on.resolve(&parts)?;
                let same = parts.iter().filter(|q| q.owner == part.owner);
                let (lo, hi) = same.fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.origin[0]), hi.max(q.origin[0] + q.size[0])));
                // A door is an object of its own: outside is away from the middle of the whole model.
                let (lo, hi) = if hi - lo > 100.0 { (lo, hi) } else { parts.iter().fold((lo, hi), |(lo, hi), q| (lo.min(q.origin[0]), hi.max(q.origin[0] + q.size[0]))) };
                frame = crate::hardware::put_on(&m, part, (lo + hi) / 2.0)?;
            }
            let id = pr.next_id();
            let name = p.get("name").and_then(Value::as_str).map_or(m.name.clone(), str::to_string);
            pr.objects.push(Object::Furniture(Furniture { id, name, kind: m.kind, source: path.to_string(), frame, holes: m.holes, lo: m.lo, hi: m.hi, cut: None }));
            return Ok(json!({ "id": id }));
        }
        "furniture.place" => return crate::hardware::place_fr3d(pr, p),
        "fastener.add" | "fastener.remove" | "fastener.set" | "fastener.auto" | "fastener.def" | "fastener.def_remove" => return fastener_cmd(pr, cmd, p),
        "furniture.cut" => return super::cutout::command(pr, p),
        "furniture.relink" => return furniture_relink(pr, p),
        "panel.contour" | "panel.corner" | "panel.cutout" | "panel.resize" | "panel.box" => return shape::command(pr, cmd, p),
        "object.move" | "object.rotate" | "object.mirror" | "object.copy" | "object.remove" | "object.reparent" | "block.create" | "block.explode" => return actions::command(pr, cmd, p),
        "cabinet.explode" | "corner.explode" | "countertop.explode" => return explode(pr, idx(p, "id")? as u32),
        "panel.set" | "block.set" => {
            let id = idx(p, "id")? as u32;
            match find_mut(&mut pr.objects, id) {
                Some(Object::Panel(x)) if cmd == "panel.set" => *x = patch(&*x, p, "id")?,
                Some(Object::Block(x)) if cmd == "block.set" => {
                    let children = std::mem::take(&mut x.children);
                    *x = patch(&*x, p, "id")?;
                    x.children = children;
                }
                _ => return Err(format!("no {} {id}", if cmd == "panel.set" { "part" } else { "block" })),
            }
        }
        "panel.turn_texture" => {
            let ids: Vec<u32> = serde_json::from_value(field(p, "ids")?.clone()).map_err(|e| format!("ids: {e}"))?;
            fn turn(list: &mut [Object], ids: &[u32], inside: bool) -> usize {
                let one = |o: &mut Object| {
                    let here = inside || ids.contains(&o.id());
                    match o {
                        Object::Block(b) => turn(&mut b.children, ids, here),
                        Object::Panel(x) if here => {
                            // Without a direction it looks as if along the longer side.
                            let (w, h) = crate::contour::bounds(&x.segs).map_or((0.0, 0.0), |(lo, hi)| (hi[0] - lo[0], hi[1] - lo[1]));
                            let up = x.texture == Texture::Vertical || x.texture == Texture::Default && h > w;
                            x.texture = if up { Texture::Horizontal } else { Texture::Vertical };
                            1
                        }
                        _ => 0,
                    }
                };
                list.iter_mut().map(one).sum()
            }
            let turned = turn(&mut pr.objects, &ids, false);
            if turned == 0 {
                return Err("only separate panels can be turned: a cabinet's own parts after “Explode”".into());
            }
            return Ok(json!({ "turned": turned }));
        }
        "panel.remove" | "block.remove" => {
            let id = idx(p, "id")? as u32;
            let want_block = cmd == "block.remove";
            match find_mut(&mut pr.objects, id) {
                Some(Object::Block(_)) if want_block => {}
                Some(Object::Panel(_)) if !want_block => {}
                _ => return Err(format!("no {} {id}", if want_block { "block" } else { "part" })),
            }
            remove(&mut pr.objects, id);
        }
        _ => return Err(format!("unknown command “{cmd}”")),
    }
    Ok(Value::Null)
}

/// Explodes a template (cabinet, corner unit, countertop): its parts become panels of a block
/// with the same id and name. After that they are edited one by one; template parameters no longer apply.
fn explode(pr: &mut Project, id: u32) -> Result<Value, String> {
    let name = (pr.cabinets.iter().find(|c| c.id == id).map(|c| c.name.clone()))
        .or_else(|| pr.corners.iter().find(|c| c.id == id).map(|c| c.name.clone()))
        .or_else(|| pr.countertops.iter().find(|c| c.id == id).map(|c| c.name.clone()))
        .ok_or_else(|| format!("no cabinet, corner unit or countertop {id}"))?;
    // Without the hardware: it stays in the project and goes on drilling and cutting the panels itself.
    fn bare(list: &mut Vec<Object>) {
        list.retain_mut(|o| {
            if let Object::Block(b) = o {
                bare(&mut b.children);
            }
            !matches!(o, Object::Furniture(_))
        });
    }
    let mut boards = pr.clone();
    bare(&mut boards.objects);
    let parts: Vec<Part> = build(&boards)?.into_iter().filter(|p| p.owner == id).collect();
    let mut children = Vec::new();
    let mut ids = pr.next_id()..;
    for (next, part) in ids.by_ref().zip(parts) {
        let m = pr
            .materials
            .iter()
            .find(|m| full(&m.name, &m.article) == part.panel.material && m.thickness == part.panel.thickness)
            .ok_or_else(|| format!("no material “{}”", part.panel.material))?;
        children.push(Object::Panel(FreePanel {
            id: next,
            name: part.panel.name,
            pos: String::new(),
            designation: part.panel.designation,
            material: m.name.clone(),
            segs: part.panel.segs,
            texture: part.panel.texture,
            edges: part.panel.edges,
            holes: part.panel.holes,
            grooves: part.panel.grooves,
            millings: part.panel.millings,
            kind: part.kind,
            frame: part.panel.frame.ok_or("a part without a position")?,
        }));
    }
    // A cabinet's legs become hardware of the block, else the exploded unit would stand on nothing.
    let legs = pr.cabinets.iter().find(|c| c.id == id && c.legs && c.plinth > 0.0).map(super::legs).unwrap_or_default();
    for (next, (leg, frame)) in ids.zip(legs) {
        children.push(Object::Furniture(Furniture { id: next, frame, ..leg }));
    }
    pr.cabinets.retain(|c| c.id != id);
    pr.corners.retain(|c| c.id != id);
    pr.countertops.retain(|c| c.id != id);
    pr.objects.push(Object::Block(Block { id, name, frame: Frame::IDENTITY, children }));
    Ok(json!({ "id": id }))
}

/// Other files for placed models (moved, collected beside the project). The holes are kept in the project, so a model
/// with other holes would show one thing and drill another: refused.
fn furniture_relink(pr: &mut Project, p: &Value) -> Result<Value, String> {
    #[derive(Deserialize)]
    struct Link {
        from: String,
        to: String,
    }
    fn walk(list: &mut [Object], from: &str, to: &str, model: &crate::library::ModelInfo) -> Result<usize, String> {
        let mut changed = 0;
        for object in list {
            match object {
                Object::Furniture(f) if f.source == from => {
                    let near = |a: &[f64; 3], b: &[f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 0.01);
                    let kept = |h: &crate::panel::WorldHole| model.holes.iter().any(|m| near(&h.pos, &m.pos) && near(&h.dir, &m.dir) && (h.diameter - m.diameter).abs() < 0.01 && (h.depth - m.depth).abs() < 0.01);
                    if !f.holes.iter().all(kept) {
                        return Err(format!("“{}” has other holes than “{}”: delete the old model and place the new one", model.name, f.name));
                    }
                    f.source = to.to_string();
                    changed += 1;
                }
                Object::Block(b) => changed += walk(&mut b.children, from, to, model)?,
                _ => {}
            }
        }
        Ok(changed)
    }
    let links: Vec<Link> = serde_json::from_value(p.get("map").cloned().unwrap_or_default()).map_err(|e| format!("furniture.relink: {e}"))?;
    let mut changed = 0;
    for link in links {
        let model = crate::library::read(std::path::Path::new(&link.to))?;
        changed += walk(&mut pr.objects, &link.from, &link.to, &model)?;
    }
    Ok(json!({ "changed": changed }))
}

/// Fasteners: `fastener.add` (between two panels), `fastener.auto` (on all panel joints),
/// `fastener.remove`, `fastener.def` (add or replace a fastener in the library).
fn fastener_cmd(pr: &mut Project, cmd: &str, p: &Value) -> Result<Value, String> {
    match cmd {
        "fastener.def" => {
            let mut d: crate::fasteners::Def = serde_json::from_value(p.clone()).map_err(|e| format!("fastener: {e}"))?;
            d.name = d.name.split('\r').map(str::trim).collect::<Vec<_>>().join("\r");
            d.check()?;
            let name = d.short_name().to_string();
            let mut defs = pr.defs();
            // Renaming: the old entry goes, and the model and composite schemes switch to the new name.
            if let Some(from) = p.get("rename_from").and_then(Value::as_str).map(crate::fasteners::short_name).filter(|from| *from != name) {
                if defs.iter().any(|x| x.is(&name)) {
                    return Err(format!("fastener scheme “{name}” already exists"));
                }
                // Built-in names are used by the program itself (shelves of a cabinet sit on “Shelf support 5”).
                if crate::fasteners::library().iter().any(|x| x.is(from)) {
                    return Err(format!("built-in fastener scheme “{from}” cannot be renamed; make a copy of it"));
                }
                let n = defs.len();
                defs.retain(|x| !x.is(from));
                if defs.len() == n {
                    return Err(format!("no fastener scheme “{from}” to rename"));
                }
                let rename = |k: &mut String| if crate::fasteners::short_name(k) == from { *k = name.clone() };
                pr.fasteners.iter_mut().for_each(|f| rename(&mut f.kind));
                pr.cabinets.iter_mut().filter_map(|c| c.fastener.as_mut()).for_each(rename);
                pr.corners.iter_mut().filter_map(|c| c.fastener.as_mut()).for_each(rename);
                defs.iter_mut().flat_map(|x| &mut x.items).for_each(|(item, _)| rename(item));
                d.items.iter_mut().for_each(|(item, _)| rename(item));
                d.check()?;
            }
            // An existing entry is replaced where it is, so the catalogue keeps its order.
            match defs.iter_mut().find(|x| x.is(&name)) {
                Some(x) => *x = d,
                None => defs.push(d),
            }
            pr.fastener_defs = defs;
            Ok(Value::Null)
        }
        "fastener.def_remove" => {
            let name = s(p, "name")?;
            // A built-in scheme is not removed but restored to its defaults.
            if let Some(default) = crate::fasteners::library().into_iter().find(|x| x.is(name)) {
                let mut defs = pr.defs();
                match defs.iter_mut().find(|x| x.is(name)) {
                    Some(x) => *x = default,
                    None => defs.push(default),
                }
                pr.fastener_defs = defs;
                return Ok(json!({ "restored": name }));
            }
            let Some(index) = pr.fastener_defs.iter().position(|x| x.is(name)) else {
                return Err(format!("no custom fastener scheme “{name}”"));
            };
            if pr.fastener_uses(name) > 0 {
                return Err(format!("fastener scheme “{name}” is in use; replace it in the model and composite schemes first"));
            }
            pr.fastener_defs.remove(index);
            Ok(json!({ "removed": name }))
        }
        "fastener.set" => {
            let id = idx(p, "id")? as u32;
            let f = pr.fasteners.iter_mut().find(|f| f.id == id).ok_or_else(|| format!("no fastener {id}"))?;
            if let Some(o) = p.get("outside") {
                f.outside = o.as_bool().ok_or("outside: true or false")?;
            }
            Ok(Value::Null)
        }
        "fastener.remove" => {
            let id = idx(p, "id")? as u32;
            let n = pr.fasteners.len();
            pr.fasteners.retain(|f| f.id != id);
            if n == pr.fasteners.len() { Err(format!("no fastener {id}")) } else { Ok(Value::Null) }
        }
        "fastener.add" => {
            let kind = s(p, "kind")?.to_string();
            pr.def(&kind)?;
            let (a, b) = (idx(p, "a")? as u32, idx(p, "b")? as u32);
            let parts = build(pr)?;
            let find = |id: u32| parts.iter().position(|q| q.id == id).ok_or_else(|| format!("no panel {id}"));
            let (ia, ib) = (find(a)?, find(b)?);
            if crate::fasteners::joint(&parts, ia, ib).or_else(|| crate::fasteners::joint(&parts, ib, ia)).is_none() {
                return Err(format!("panels {a} and {b} do not join: the edge of one must touch the face of the other"));
            }
            let positions = match p.get("positions") {
                Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| format!("positions: {e}"))?),
                None => None,
            };
            let id = pr.next_id();
            let outside = p.get("outside").and_then(Value::as_bool).unwrap_or(false);
            pr.fasteners.push(FastenerInst { id, kind, a, b, positions, outside });
            Ok(json!({ "id": id }))
        }
        _ => {
            // fastener.auto: on all joints among panels `ids` (or all tree panels).
            let kind = s(p, "kind")?.to_string();
            let outside = p.get("outside").and_then(Value::as_bool).unwrap_or(false);
            pr.def(&kind)?;
            let parts = build(pr)?;
            let wanted: Option<Vec<u32>> = match p.get("ids") {
                Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| format!("ids: {e}"))?),
                None => None,
            };
            let ids: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].id != 0 && wanted.as_ref().is_none_or(|w| w.contains(&parts[i].id))).collect();
            let mut added = Vec::new();
            for j in crate::fasteners::joints(&parts, &ids) {
                let (a, b) = (parts[j.a].id, parts[j.b].id);
                if pr.fasteners.iter().any(|f| (f.a, f.b) == (a, b) || (f.a, f.b) == (b, a)) {
                    continue;
                }
                let id = pr.next_id();
                pr.fasteners.push(FastenerInst { id, kind: kind.clone(), a, b, positions: None, outside });
                added.push(id);
            }
            Ok(json!({ "ids": added }))
        }
    }
}

fn panel_groove(pr: &mut Project, p: &Value) -> Result<Value, String> {
    let id = idx(p, "id")? as u32;
    let material = match find_mut(&mut pr.objects, id) {
        Some(Object::Panel(fp)) => fp.material.clone(),
        _ => return Err(format!("no panel {id}: cabinet parts get grooves from the cabinet's “back_groove” or after “Explode”")),
    };
    let thickness = pr.material(&material)?.thickness;
    let Some(Object::Panel(fp)) = find_mut(&mut pr.objects, id) else { return Err(format!("no panel {id}")) };
    fp.grooves.push(edge_groove(&fp.segs, thickness, p)?);
    Ok(json!({ "index": fp.grooves.len() - 1 }))
}

/// Resolve panel.groove parameters for both the interactive preview and the committed cut.
pub fn edge_groove(segs: &[Seg], thickness: f64, p: &Value) -> Result<crate::panel::Groove, String> {
    let segment = idx(p, "segment")?;
    let width = f(p, "width")?;
    let depth = f(p, "depth")?;
    let offset = p.get("offset").and_then(Value::as_f64).unwrap_or(0.0);
    let front = match p.get("face").and_then(Value::as_str) {
        None | Some("back") => false,
        Some("front") => true,
        Some(f) => return Err(format!("face: “back” or “front”, not “{f}”")),
    };
    if !(width > 0.0 && offset >= 0.0 && depth > 0.0 && depth < thickness) {
        return Err(format!("groove: width > 0, offset ≥ 0 and 0 < depth < {thickness} mm are required"));
    }
    let Some(&Seg::Line { a, b }) = segs.get(segment) else {
        return Err(format!("edge {segment}: a groove runs along a straight edge of the panel"));
    };
    // Into the panel: to the left of the edge or to the right, depending on which way the contour goes round.
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx.hypot(dy);
    if len < 1e-6 {
        return Err(format!("edge {segment}: a groove runs along a straight edge of the panel"));
    }
    let inset = |key| if p.get(key).is_some() { f(p, key) } else { Ok(0.0) };
    let (start, end) = (inset("start")?, inset("end")?);
    if start < 0.0 || end < 0.0 || len - start - end < 1e-6 {
        return Err(format!("Groove end offsets must be nonnegative and total less than {len:.2} mm."));
    }
    let (nx, ny) = (-dy / len, dx / len);
    let at = |off: f64| [(a[0] + b[0]) / 2.0 + nx * off, (a[1] + b[1]) / 2.0 + ny * off];
    let side = if inside(segs, at(0.5)) { 1.0 } else { -1.0 };
    // The far side of the groove must still be inside the panel (checked at the middle of the edge).
    if !inside(segs, at(side * (offset + width - 0.01))) {
        return Err(format!("groove: {} mm from edge {segment} goes outside the panel", offset + width));
    }
    let across = if side > 0.0 { [offset, offset + width] } else { [-(offset + width), -offset] };
    let z = if front { [thickness - depth, thickness] } else { [0.0, depth] };
    let path = [[a[0] + dx * start / len, a[1] + dy * start / len], [b[0] - dx * end / len, b[1] - dy * end / len]];
    let name = p.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).map_or_else(|| crate::i18n::t("Groove"), str::to_owned);
    Ok(crate::panel::Groove { name, path, across, z })
}

/// Point inside a closed contour (even-odd over its tessellation).
fn inside(segs: &[Seg], pt: [f64; 2]) -> bool {
    let mut odd = false;
    for s in segs {
        // `tessellate` leaves out the segment's end point; a circle ends where it starts.
        let mut pts = crate::contour::tessellate(s, 0.1);
        let end = match s {
            Seg::Circle { .. } => pts[0],
            _ => crate::contour::ends(s).1,
        };
        pts.push(end);
        for w in pts.windows(2) {
            let (p, q) = (w[0], w[1]);
            if (p[1] > pt[1]) != (q[1] > pt[1]) && pt[0] < p[0] + (pt[1] - p[1]) / (q[1] - p[1]) * (q[0] - p[0]) {
                odd = !odd;
            }
        }
    }
    odd
}

/// Mass replacement of a material (carcass, doors, back panels, countertops, free panels) or an edge banding,
/// in the whole project or only in objects `ids` (a template by its id, a block with everything inside).
fn replace(pr: &mut Project, cmd: &str, p: &Value) -> Result<Value, String> {
    let (from, to) = (s(p, "from")?.to_string(), s(p, "to")?.to_string());
    let ids: Option<Vec<u32>> = p.get("ids").map(|v| serde_json::from_value(v.clone()).map_err(|e| format!("ids: {e}"))).transpose()?;
    if let Some(bad) = ids.iter().flatten().find(|&&id| {
        !(pr.cabinets.iter().any(|c| c.id == id) || pr.corners.iter().any(|c| c.id == id) || pr.countertops.iter().any(|c| c.id == id) || find_mut(&mut pr.objects, id).is_some())
    }) {
        return Err(format!("no object {bad}"));
    }
    if from == to {
        return Ok(json!({ "changed": 0 }));
    }
    let picked = |id: u32| ids.as_ref().is_none_or(|v| v.contains(&id));
    let mut n = 0;
    let mut swap = |name: &mut String| {
        if *name == from {
            *name = to.clone();
            n += 1;
        }
    };
    if cmd == "material.replace" {
        pr.material(&from)?;
        pr.material(&to)?;
        for c in pr.cabinets.iter_mut().filter(|c| picked(c.id)) {
            swap(&mut c.material);
            c.door_material.iter_mut().chain(c.back.iter_mut()).for_each(&mut swap);
        }
        for c in pr.corners.iter_mut().filter(|c| picked(c.id)) {
            swap(&mut c.material);
            c.door_material.iter_mut().chain(c.back.iter_mut()).for_each(&mut swap);
        }
        for c in pr.countertops.iter_mut().filter(|c| picked(c.id)) {
            swap(&mut c.material);
        }
        walk_mut(&mut pr.objects, ids.is_none(), &picked, &mut |fp| swap(&mut fp.material));
    } else {
        let e = pr.edges.iter().find(|e| e.name == to).cloned().ok_or_else(|| format!("no edge banding “{to}”"))?;
        if !pr.edges.iter().any(|e| e.name == from) {
            return Err(format!("no edge banding “{from}”"));
        }
        for c in pr.cabinets.iter_mut().filter(|c| picked(c.id)) {
            c.edge.iter_mut().for_each(&mut swap);
        }
        for c in pr.corners.iter_mut().filter(|c| picked(c.id)) {
            c.edge.iter_mut().for_each(&mut swap);
        }
        for c in pr.countertops.iter_mut().filter(|c| picked(c.id)) {
            c.edge.iter_mut().for_each(&mut swap);
        }
        // Free panels keep the banding itself (full name, thickness, width) on each edge.
        walk_mut(&mut pr.objects, ids.is_none(), &picked, &mut |fp| {
            let mut hit = false;
            for b in fp.edges.iter_mut().filter(|b| crate::panel::material_name(&b.material) == from) {
                b.material = full(&e.name, &e.article);
                b.thickness = e.thickness;
                b.width = e.width;
                hit = true;
            }
            n += usize::from(hit);
        });
    }
    Ok(json!({ "changed": n }))
}

/// Tree panels that are picked (all, by their id or inside a picked block).
fn walk_mut(objects: &mut [Object], all: bool, picked: &impl Fn(u32) -> bool, f: &mut impl FnMut(&mut FreePanel)) {
    for o in objects {
        match o {
            Object::Panel(fp) if all || picked(fp.id) => f(fp),
            Object::Block(b) => {
                let inside = all || picked(b.id);
                walk_mut(&mut b.children, inside, picked, f);
            }
            _ => {}
        }
    }
}

fn panel_edge(pr: &mut Project, p: &Value) -> Result<Value, String> {
    let id = idx(p, "id")? as u32;
    let segments: Vec<usize> = serde_json::from_value(field(p, "segments")?.clone()).map_err(|e| format!("segments: {e}"))?;
    let edge = match field(p, "edge")? {
        Value::Null => None,
        v => {
            let name = v.as_str().ok_or("“edge” is an edge banding name or null")?;
            Some(pr.edges.iter().find(|e| e.name == name).ok_or_else(|| format!("no edge banding “{name}”"))?.clone())
        }
    };
    let clip = p.get("clip").and_then(Value::as_bool).unwrap_or(true);
    let allowance = p.get("allowance").and_then(Value::as_f64).unwrap_or(0.0);
    if !(0.0..=50.0).contains(&allowance) {
        return Err(format!("allowance {allowance} mm outside 0…50"));
    }
    let Some(Object::Panel(fp)) = find_mut(&mut pr.objects, id) else {
        return Err(format!("no panel {id}: change cabinet parts' edge banding with the cabinet's “edge” parameter or after “Explode”"));
    };
    if let Some(&bad) = segments.iter().find(|&&i| i >= fp.segs.len()) {
        return Err(format!("the panel has {} edges, there is no edge {bad}", fp.segs.len()));
    }
    fp.edges.retain(|e| !segments.contains(&e.segment));
    if let Some(e) = edge {
        fp.edges.extend(segments.iter().map(|&segment| Edge {
            material: full(&e.name, &e.article),
            thickness: e.thickness,
            width: e.width,
            allowance,
            clip,
            segment,
        }));
        fp.edges.sort_by_key(|e| e.segment);
    }
    Ok(Value::Null)
}

/// `panel.fill`: a panel in the opening at a front-view point (see [`fill::fill`]).
fn panel_fill(pr: &mut Project, p: &Value) -> Result<Value, String> {
    let plane: Plane = serde_json::from_value(field(p, "plane")?.clone()).map_err(|e| format!("plane: {e}"))?;
    let at: [f64; 2] = serde_json::from_value(field(p, "at")?.clone()).map_err(|e| format!("at: {e}"))?;
    let gaps: [f64; 4] = match p.get("gaps") {
        Some(g) => serde_json::from_value(g.clone()).map_err(|e| format!("gaps: {e}"))?,
        None => [0.0; 4],
    };
    let t = pr.material(s(p, "material")?)?.thickness;
    let f = fill::fill(&build(pr)?, plane, at, t, gaps)?;
    let mut args = p.clone();
    let obj = args.as_object_mut().ok_or("the parameters must be an object")?;
    obj.insert("size".into(), json!(f.size));
    obj.insert("position".into(), json!(f.position));
    panel_add(pr, &args)
}

/// `panel.add`: a rectangular panel in one of three planes; `position` is the bounding box min corner.
fn panel_add(pr: &mut Project, p: &Value) -> Result<Value, String> {
    #[derive(Deserialize)]
    struct Args {
        material: String,
        plane: Plane,
        /// Contour size: front — width × height, horizontal — width × depth,
        /// vertical — depth × height.
        size: [f64; 2],
        #[serde(default)]
        position: [f64; 3],
        #[serde(default)]
        name: String,
        #[serde(default)]
        texture: Option<Texture>,
        #[serde(default)]
        kind: Kind,
        /// Block to put the panel into; none — the root.
        #[serde(default)]
        block: Option<u32>,
    }
    let a: Args = serde_json::from_value(p.clone()).map_err(|e| format!("panel: {e}"))?;
    let [sx, sy] = a.size;
    if !(sx > 0.0 && sy > 0.0 && sx.is_finite() && sy.is_finite()) {
        return Err(format!("panel size {sx}×{sy} must be greater than zero"));
    }
    let m = pr.material(&a.material)?.clone();
    let t = m.thickness;
    let (box_size, texture) = match a.plane {
        Plane::Front => ([sx, sy, t], Texture::Horizontal),
        Plane::Horizontal => ([sx, t, sy], Texture::Horizontal),
        Plane::Vertical => ([t, sy, sx], Texture::Vertical),
    };
    let texture = a.texture.unwrap_or(texture);
    let panel = rect(&a.name, &m, sx, sy, texture, &[], None);
    let frame = place(&panel, a.position, box_size)?;
    let id = pr.next_id();
    let name = if a.name.is_empty() {
        match a.plane {
            Plane::Front => crate::i18n::t(format!("Front {id}")),
            Plane::Horizontal => crate::i18n::t(format!("Horizontal {id}")),
            Plane::Vertical => crate::i18n::t(format!("Vertical {id}")),
        }
    } else {
        a.name
    };
    let fp = FreePanel {
        id,
        name,
        pos: String::new(),
        designation: String::new(),
        material: a.material,
        segs: panel.segs,
        texture,
        edges: Vec::new(),
        holes: Vec::new(),
        grooves: Vec::new(), millings: Vec::new(),
        kind: a.kind,
        frame,
    };
    match a.block {
        None => pr.objects.push(Object::Panel(fp)),
        Some(b) => match find_mut(&mut pr.objects, b) {
            // shortcut: position is given in block coordinates; imported blocks sit at the origin.
            Some(Object::Block(block)) => block.children.push(Object::Panel(fp)),
            _ => return Err(format!("no block {b}")),
        },
    }
    Ok(json!({ "id": id }))
}

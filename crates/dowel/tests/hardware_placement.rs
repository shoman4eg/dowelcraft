use std::sync::atomic::{AtomicUsize, Ordering};

use dowel::b3d::{File, Node, Value as BValue};
use dowel::design::{Kind, Object, Project, Session, build};
use dowel::hardware::{PartRef, hinge_heights};
use dowel::panel::WorldHole;
use serde_json::{Value, json};

fn leaf(name: &str, value: BValue) -> Node {
    Node { name: name.into(), value, children: Vec::new() }
}

fn hole(pos: [f64; 3], dir: [f64; 3], diameter: f64, depth: f64) -> WorldHole {
    WorldHole { pos, dir, diameter, depth }
}

fn hinge_holes() -> Vec<WorldHole> {
    vec![
        hole([0.0, 8.0, 0.0], [-1.0, 0.0, 0.0], 35.0, 12.0),
        hole([0.0, 8.0, -25.0], [-1.0, 0.0, 0.0], 5.0, 10.0),
        hole([0.0, 8.0, 25.0], [-1.0, 0.0, 0.0], 5.0, 10.0),
        hole([37.0, 0.0, -16.0], [0.0, -1.0, 0.0], 2.0, 12.0),
        hole([37.0, 0.0, 16.0], [0.0, -1.0, 0.0], 2.0, 12.0),
    ]
}

fn handle_holes() -> Vec<WorldHole> {
    vec![
        hole([-64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 18.0),
        hole([64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 18.0),
        hole([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 4.0, 3.0),
        hole([-64.0, 0.0, 1.0], [0.0, 0.0, -1.0], 5.0, 1.0),
        hole([0.0, 10.0, 0.0], [1.0, 0.0, 0.0], 3.0, 5.0),
        hole([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 2.0, 0.1),
    ]
}

fn write_model(holes: &[WorldHole]) -> std::path::PathBuf {
    write_model_with_metadata(holes, None, None)
}

fn write_model_with_metadata(holes: &[WorldHole], furn_type: Option<&str>, datum_mode: Option<u8>) -> std::path::PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let nodes = holes.iter().map(|h| Node {
        name: String::new(),
        value: BValue::Obj,
        children: vec![
            leaf("Type", BValue::I32(3000)),
            leaf("X", BValue::F64(h.pos[0])),
            leaf("Y", BValue::F64(h.pos[1])),
            leaf("Z", BValue::F64(h.pos[2])),
            leaf("DirX", BValue::F64(h.dir[0])),
            leaf("DirY", BValue::F64(h.dir[1])),
            leaf("DirZ", BValue::F64(h.dir[2])),
            leaf("Radius", BValue::F64(h.diameter / 2.0)),
            leaf("Depth", BValue::F64(h.depth)),
        ],
    });
    let mut article = vec![leaf("Name", BValue::Str("Test model".into()))];
    if let Some(furn_type) = furn_type {
        article.push(leaf("FurnType", BValue::Str(furn_type.into())));
    }
    if let Some(datum_mode) = datum_mode {
        article.push(leaf("DatumMode", BValue::U8(datum_mode)));
    }
    let header = Node { name: "Header".into(), value: BValue::Obj, children: vec![Node { name: "Article".into(), value: BValue::Obj, children: article }] };
    let file = File { sections: vec![header, Node { name: "Document".into(), value: BValue::Obj, children: vec![Node { name: "Model".into(), value: BValue::Obj, children: nodes.collect() }] }] };
    let path = std::env::temp_dir().join(format!("dowel-hinge-{}-{}.fr3d", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    dowel::write(&path, dowel::b3d::write(&file)).unwrap();
    path
}

fn project() -> Session {
    project_sized(600.0, 720.0)
}

fn project_sized(width: f64, height: f64) -> Session {
    let mut s = Session::new(Project::new("Hardware"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": width, "height": height, "depth": 500, "material": "Chipboard 16", "doors": 1})).unwrap();
    s
}

fn part_ref(s: &mut Session, name: &str) -> PartRef {
    let parts = s.execute("parts", &json!({})).unwrap();
    let row = parts.as_array().unwrap().iter().find(|p| p["name"] == name).unwrap();
    serde_json::from_value(row["ref"].clone()).unwrap()
}

fn request(path: &std::path::Path, door: PartRef, body: PartRef) -> Value {
    json!({"path": path, "hosts": {"door": door, "body": body}})
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}

#[test]
fn parts_expose_refs_and_template_parts_resolve_by_nth() {
    let mut s = project();
    let rows = s.execute("parts", &json!({})).unwrap();
    for row in rows.as_array().unwrap() {
        assert!(row.get("ref").is_some() && row.get("kind").is_some() && row.get("origin").is_some() && row.get("size").is_some());
    }
    let parts = build(&s.project).unwrap();
    let left = part_ref(&mut s, "Left side");
    let right = part_ref(&mut s, "Right side");
    let door = part_ref(&mut s, "Door");
    assert_eq!((left.owner, left.id, left.nth), (1, 0, 0));
    assert_eq!((right.owner, right.id, right.nth), (1, 0, 1));
    assert_eq!(door.id, 0);
    assert_eq!(left.resolve(&parts).unwrap().panel.name, "Left side");
    assert_eq!(right.resolve(&parts).unwrap().panel.name, "Right side");
    assert_eq!(door.resolve(&parts).unwrap().kind, Kind::Door);
    let stale = PartRef { nth: 99, ..door };
    assert!(stale.resolve(&parts).is_err());
}

#[test]
fn left_and_right_placement_use_one_frame_and_expected_hosts() {
    for (side_name, other_name, cup_x) in [("Left side", "Right side", 24.0), ("Right side", "Left side", 576.0)] {
        let path = write_model(&hinge_holes());
        let model = dowel::library::read(&path).unwrap();
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let side = part_ref(&mut s, side_name);
        let out = s.execute("furniture.place", &request(&path, door, side)).unwrap();
        assert_eq!(out["count"], 2);
        assert_eq!(out["opening"], if side_name == "Left side" { "left" } else { "right" });
        assert_eq!(out["layout_axis"], "y");
        close(out["layout_span"].as_f64().unwrap(), 716.0);
        close(out["cup_edge_offset"].as_f64().unwrap(), 22.0);
        let offsets = out["offsets"].as_array().unwrap();
        close(offsets[0].as_f64().unwrap(), 100.0);
        close(offsets[1].as_f64().unwrap(), 616.0);
        let group = out["group"].as_u64().unwrap() as u32;
        let block = s.project.objects.iter().find_map(|o| match o { Object::Block(b) if b.id == group => Some(b), _ => None }).unwrap();
        assert_eq!(block.children.len(), 2);
        let mut ids = vec![group];
        for object in &block.children {
            let Object::Furniture(f) = object else { panic!("hinge expected") };
            ids.push(f.id);
            f.frame.check().unwrap();
            assert_eq!(f.holes, model.holes);
            assert_eq!(f.kind, dowel::i18n::bazis("library.hinge"));
            assert_eq!((f.lo, f.hi), (model.lo, model.hi));
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        let parts = build(&s.project).unwrap();
        let door_part = parts.iter().find(|p| p.kind == Kind::Door).unwrap();
        let side_part = parts.iter().find(|p| p.panel.name == side_name).unwrap();
        let other_part = parts.iter().find(|p| p.panel.name == other_name).unwrap();
        assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 35.0).count(), 2);
        assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 5.0).count(), 4);
        assert_eq!(side_part.panel.holes.iter().filter(|h| h.diameter == 2.0).count(), 4);
        assert!(other_part.panel.holes.is_empty());
        let frame = door_part.panel.frame.unwrap();
        let mut cups: Vec<[f64; 3]> = door_part.panel.holes.iter().filter(|h| h.diameter == 35.0).map(|h| frame.apply(h.pos)).collect();
        cups.sort_by(|a, b| a[1].total_cmp(&b[1]));
        for (cup, y) in cups.iter().zip([102.0, 618.0]) {
            close(cup[0], cup_x);
            close(cup[1], y);
            close(cup[2], 500.0);
        }
        let side_frame = side_part.panel.frame.unwrap();
        for h in side_part.panel.holes.iter().filter(|h| h.diameter == 2.0) {
            close(side_frame.apply(h.pos)[2], 463.0);
        }
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
    }
}

#[test]
fn up_and_down_placement_use_width_and_expected_hosts() {
    for (host_name, opening, axes, cup_y, plate_y) in [
        ("Bottom", "down", ([[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]), 24.0, 16.0),
        ("Top panel", "up", ([[0.0, 0.0, -1.0], [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0]]), 696.0, 704.0),
    ] {
        let path = write_model(&hinge_holes());
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let body = part_ref(&mut s, host_name);
        let out = s.execute("furniture.place", &request(&path, door, body)).unwrap();
        assert_eq!(out["opening"], opening);
        let placed = s.project.clone();
        assert!(s.execute("furniture.place", &request(&path, door, body)).unwrap_err().contains("already placed"));
        assert_eq!(s.project, placed);
        assert_eq!(out["layout_axis"], "x");
        close(out["layout_span"].as_f64().unwrap(), 596.0);
        close(out["cup_edge_offset"].as_f64().unwrap(), 22.0);
        for (actual, expected) in out["offsets"].as_array().unwrap().iter().zip([100.0, 496.0]) {
            close(actual.as_f64().unwrap(), expected);
        }
        let group = out["group"].as_u64().unwrap() as u32;
        let block = s.project.objects.iter().find_map(|o| match o { Object::Block(b) if b.id == group => Some(b), _ => None }).unwrap();
        for (i, object) in block.children.iter().enumerate() {
            let Object::Furniture(f) = object else { panic!("hinge expected") };
            f.frame.check().unwrap();
            assert_eq!([f.frame.x, f.frame.y, f.frame.z], axes);
            close(f.frame.origin[0], 102.0 + 396.0 * i as f64);
            close(f.frame.origin[1], plate_y);
            close(f.frame.origin[2], 500.0);
        }
        let parts = build(&s.project).unwrap();
        let hinges: Vec<[f64; 3]> = dowel::design::furniture(&s.project).into_iter().filter(|(f, _)| f.kind == dowel::i18n::bazis("library.hinge")).map(|(_, frame)| frame.origin).collect();
        let motions = dowel::design::motion::motions(&parts, &hinges);
        let door_i = door.find(&parts).unwrap();
        let expected_side = if opening == "up" { -1.0 } else { 1.0 };
        assert!(matches!(motions[door_i], Some(dowel::design::motion::Motion::SwingX { side, .. }) if side == expected_side));
        let placed_door = door.resolve(&parts).unwrap();
        let placed_body = body.resolve(&parts).unwrap();
        assert_eq!(placed_door.panel.holes.iter().filter(|h| h.diameter == 35.0).count(), 2);
        assert_eq!(placed_door.panel.holes.iter().filter(|h| h.diameter == 5.0).count(), 4);
        assert_eq!(placed_body.panel.holes.iter().filter(|h| h.diameter == 2.0).count(), 4);
        let door_frame = placed_door.panel.frame.unwrap();
        let mut cups: Vec<[f64; 3]> = placed_door.panel.holes.iter().filter(|h| h.diameter == 35.0).map(|h| door_frame.apply(h.pos)).collect();
        cups.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for (cup, x) in cups.iter().zip([102.0, 498.0]) {
            close(cup[0], x);
            close(cup[1], cup_y);
            close(cup[2], 500.0);
        }
        let body_frame = placed_body.panel.frame.unwrap();
        let mut plates: Vec<[f64; 3]> = placed_body.panel.holes.iter().map(|h| body_frame.apply(h.pos)).collect();
        plates.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for (plate, x) in plates.iter().zip([86.0, 118.0, 482.0, 514.0]) {
            close(plate[0], x);
            close(plate[1], plate_y);
            close(plate[2], 463.0);
        }
        for part in parts.iter().filter(|p| p.kind == Kind::Body && p.panel.name != host_name) {
            assert!(part.panel.holes.iter().all(|h| h.diameter != 2.0), "unexpected plate hole in {}", part.panel.name);
        }
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
    }
}

#[test]
fn horizontal_automatic_count_uses_door_width() {
    for host_name in ["Bottom", "Top panel"] {
        let path = write_model(&hinge_holes());
        let mut s = Session::new(Project::new("Wide flap"));
        s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
        s.execute("cabinet.add", &json!({"width": 1000, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 1})).unwrap();
        let door = part_ref(&mut s, "Door");
        let body = part_ref(&mut s, host_name);
        let out = s.execute("furniture.place", &request(&path, door, body)).unwrap();
        assert_eq!(out["count"], 3);
        for (actual, expected) in out["offsets"].as_array().unwrap().iter().zip([100.0, 498.0, 896.0]) {
            close(actual.as_f64().unwrap(), expected);
        }
    }
}

#[test]
fn layout_ids_undo_redo_and_save_reload() {
    for (host_name, expected) in [("Left side", [80.0, 358.0, 636.0]), ("Bottom", [80.0, 298.0, 516.0]), ("Top panel", [80.0, 298.0, 516.0])] {
        let path = write_model(&hinge_holes());
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let body = part_ref(&mut s, host_name);
        let before = s.project.clone();
        let mut args = request(&path, door, body);
        args["layout"] = json!({"count": 3, "end_offset": 80});
        let out = s.execute("furniture.place", &args).unwrap();
        assert_eq!(out["instances"].as_array().unwrap().len(), 3);
        for (v, want) in out["offsets"].as_array().unwrap().iter().zip(expected) {
            close(v.as_f64().unwrap(), want);
        }
        for instance in out["instances"].as_array().unwrap() {
            close(instance["offset"].as_f64().unwrap() + 2.0, instance["layout_position"].as_f64().unwrap());
            assert_eq!(instance["cup"].as_array().unwrap().len(), 3);
        }
        let group = out["group"].as_u64().unwrap() as u32;
        let mut ids = vec![group];
        ids.extend(out["instances"].as_array().unwrap().iter().map(|i| i["id"].as_u64().unwrap() as u32));
        let unique: std::collections::HashSet<u32> = ids.iter().copied().collect();
        assert_eq!(unique.len(), 4);
        assert_eq!(s.project.next_id(), group + 1);
        let after = s.project.clone();
        s.execute("undo", &json!({})).unwrap();
        assert_eq!(s.project, before);
        s.execute("redo", &json!({})).unwrap();
        assert_eq!(s.project, after);
        let loaded = Project::load(&s.project.save()).unwrap();
        assert_eq!(loaded, s.project);
    }
}

#[test]
fn invalid_models_hosts_and_layouts_are_atomic() {
    let mut s = project();
    let before = s.project.clone();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let valid = write_model(&hinge_holes());
    let missing = write_model(&hinge_holes()[..3]);
    let mut marker = hinge_holes();
    marker[4].depth = 0.1;
    let marker = write_model(&marker);
    let mut opposite = hinge_holes();
    opposite[4].dir = [1.0, 0.0, 0.0];
    let opposite = write_model(&opposite);
    let mut nonunit = hinge_holes();
    nonunit[0].dir = [-2.0, 0.0, 0.0];
    let nonunit = write_model(&nonunit);
    let mut deep_door = hinge_holes();
    deep_door[1].depth = 100.0;
    let deep_door = write_model(&deep_door);
    let mut deep_side = hinge_holes();
    deep_side[4].depth = 100.0;
    let deep_side = write_model(&deep_side);
    let mut cases = vec![
        request(&missing, door, side),
        request(&marker, door, side),
        request(&opposite, door, side),
        request(&nonunit, door, side),
        request(&deep_door, door, side),
        request(&deep_side, door, side),
    ];
    let mut unknown = request(&valid, door, side);
    unknown["layout"] = json!({"unknown": true});
    cases.push(unknown);
    let mut orphan_grid = request(&valid, door, side);
    orphan_grid["layout"] = json!({"grid_origin": 0});
    cases.push(orphan_grid);
    let mut one = request(&valid, door, side);
    one["layout"] = json!({"count": 1});
    cases.push(one);
    let mut small_offset = request(&valid, door, side);
    small_offset["layout"] = json!({"end_offset": 10});
    cases.push(small_offset);
    cases.push(request(&valid, PartRef { nth: 99, ..door }, side));
    cases.push(request(&valid, side, door));
    for args in cases {
        assert!(s.execute("furniture.place", &args).is_err(), "{args}");
        assert_eq!(s.project, before);
    }
    assert!(hinge_heights(200.0, None, 100.0).is_err());
    assert!(hinge_heights(201.0, None, 100.0).is_ok());
}

#[test]
fn duplicates_procedural_hinges_and_wrong_hosts_are_rejected() {
    let path = write_model(&hinge_holes());
    let mut s = project();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let args = request(&path, door, side);
    s.execute("furniture.place", &args).unwrap();
    let placed = s.project.clone();
    let duplicate = s.execute("furniture.place", &args).unwrap_err();
    assert!(duplicate.contains("already placed"), "{duplicate}");
    assert_eq!(s.project, placed);

    let mut s = Session::new(Project::new("Procedural"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 0})).unwrap();
    s.execute("door.add", &json!({"at": [300, 360], "material": "Chipboard 16"})).unwrap();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let before = s.project.clone();
    let error = s.execute("furniture.place", &request(&path, door, side)).unwrap_err();
    assert!(error.contains("already has hinge cups"), "{error}");
    assert_eq!(s.project, before);

    let mut s = project();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "position": [2000, 0, 0]})).unwrap();
    let door = part_ref(&mut s, "Door");
    let parts = s.execute("parts", &json!({})).unwrap();
    let far_side: PartRef = serde_json::from_value(parts.as_array().unwrap().iter().find(|p| p["name"] == "Left side" && p["ref"]["owner"] == 2).unwrap()["ref"].clone()).unwrap();
    let before = s.project.clone();
    assert!(s.execute("furniture.place", &request(&path, door, far_side)).is_err());
    assert_eq!(s.project, before);
}

#[test]
fn flipped_door_uses_its_project_back_face() {
    let path = write_model(&hinge_holes());
    let mut s = Session::new(Project::new("Flipped"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 0})).unwrap();
    s.execute("door.add", &json!({"at": [300, 360], "material": "Chipboard 16", "hinges": "none"})).unwrap();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    s.execute("object.rotate", &json!({"ids": [door.id], "axis": "y", "angle": 180, "center": [300, 0, 508]})).unwrap();
    let parts = build(&s.project).unwrap();
    assert_eq!(door.resolve(&parts).unwrap().panel.frame.unwrap().z, [0.0, 0.0, -1.0]);
    s.execute("furniture.place", &request(&path, door, side)).unwrap();
    let parts = build(&s.project).unwrap();
    let placed_door = door.resolve(&parts).unwrap();
    let frame = placed_door.panel.frame.unwrap();
    for h in placed_door.panel.holes.iter().filter(|h| h.diameter == 35.0) {
        close(frame.apply(h.pos)[2], 500.0);
    }
}

#[test]
fn overlapping_host_candidates_are_rejected() {
    let path = write_model(&hinge_holes());
    let mut s = project();
    s.execute("panel.add", &json!({"material": "Chipboard 16", "plane": "vertical", "size": [500, 720], "position": [0, 0, 0]})).unwrap();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let before = s.project.clone();
    let error = s.execute("furniture.place", &request(&path, door, side)).unwrap_err();
    assert!(error.contains("host candidates"), "{error}");
    assert_eq!(s.project, before);
}

#[test]
fn ambiguous_and_noncontacting_horizontal_hosts_are_atomic() {
    let path = write_model(&hinge_holes());
    let mut s = project();
    s.execute("panel.add", &json!({"material": "Chipboard 16", "plane": "horizontal", "size": [600, 500], "position": [0, 352, 0], "name": "Middle"})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "position": [2000, 0, 0]})).unwrap();
    let door = part_ref(&mut s, "Door");
    let middle = part_ref(&mut s, "Middle");
    let parts = s.execute("parts", &json!({})).unwrap();
    let far_top: PartRef = serde_json::from_value(parts.as_array().unwrap().iter().find(|p| p["name"] == "Top panel" && p["ref"]["owner"] == 3).unwrap()["ref"].clone()).unwrap();
    let before = s.project.clone();
    let error = s.execute("furniture.place", &request(&path, door, middle)).unwrap_err();
    assert!(error.contains("ambiguous"), "{error}");
    assert_eq!(s.project, before);
    assert!(s.execute("furniture.place", &request(&path, door, far_top)).is_err());
    assert_eq!(s.project, before);
}

#[test]
fn system32_aligns_both_mounting_plate_holes() {
    for (host_name, axis, expected_offsets, expected_positions) in [
        ("Left side", 1, [110.0, 622.0], [96.0, 128.0, 608.0, 640.0]),
        ("Bottom", 0, [110.0, 494.0], [96.0, 128.0, 480.0, 512.0]),
        ("Top panel", 0, [110.0, 494.0], [96.0, 128.0, 480.0, 512.0]),
    ] {
        let path = write_model(&hinge_holes());
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let body = part_ref(&mut s, host_name);
        let mut args = request(&path, door, body);
        args["layout"] = json!({"system32": true});
        let out = s.execute("furniture.place", &args).unwrap();
        assert_eq!(out["system32"], true);
        for (actual, expected) in out["offsets"].as_array().unwrap().iter().zip(expected_offsets) {
            close(actual.as_f64().unwrap(), expected);
        }
        let parts = build(&s.project).unwrap();
        let body_part = body.resolve(&parts).unwrap();
        let frame = body_part.panel.frame.unwrap();
        assert_eq!(body_part.panel.holes.len(), 4);
        let mut positions = Vec::new();
        for hole in &body_part.panel.holes {
            let coordinate = frame.apply(hole.pos)[axis];
            let n = coordinate / 32.0;
            assert!((n - n.round()).abs() < 1e-8, "hole outside system32: {n}");
            positions.push(coordinate);
        }
        positions.sort_by(f64::total_cmp);
        for (actual, expected) in positions.into_iter().zip(expected_positions) {
            close(actual, expected);
        }
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
    }
}

#[test]
fn system32_rejects_non_grid_plate_patterns_on_both_axes() {
    let mut holes = hinge_holes();
    holes.push(hole([37.0, 0.0, 0.0], [0.0, -1.0, 0.0], 2.0, 12.0));
    let path = write_model(&holes);
    for host_name in ["Left side", "Bottom", "Top panel"] {
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let body = part_ref(&mut s, host_name);
        let mut args = request(&path, door, body);
        args["layout"] = json!({"system32": true});
        let before = s.project.clone();
        let error = s.execute("furniture.place", &args).unwrap_err();
        assert!(error.contains("32 mm grid"), "{error}");
        assert_eq!(s.project, before);
    }
}

#[test]
fn complete_vendor_hinges_place_when_local_library_is_available() {
    fn find(root: &std::path::Path, marker: &str) -> Option<std::path::PathBuf> {
        fn walk(dir: &std::path::Path, marker: &str) -> Option<std::path::PathBuf> {
            for entry in std::fs::read_dir(dir).ok()? {
                let path = entry.ok()?.path();
                if path.is_dir() {
                    if let Some(found) = walk(&path, marker) {
                        return Some(found);
                    }
                } else if path.file_name().is_some_and(|n| n.to_string_lossy().contains(marker)) {
                    return Some(path);
                }
            }
            None
        }
        walk(root, marker)
    }
    let Some(root) = std::env::var_os("DOWEL_HARDWARE_DIR") else {
        eprintln!("skipping vendor hinge test: DOWEL_HARDWARE_DIR is not set");
        return;
    };
    let root = std::path::PathBuf::from(root);
    let markers = ["ZM-HCSL09-3DBEO", "H1, H26"];
    let mut checked = 0;
    for marker in markers {
        let Some(path) = find(&root, marker) else { continue };
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let side = part_ref(&mut s, "Left side");
        let out = s.execute("furniture.place", &request(&path, door, side)).unwrap_or_else(|e| panic!("{marker} ({}): {e}", path.display()));
        assert_eq!(out["count"], 2);
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
        let parts = build(&s.project).unwrap();
        let door_part = parts.iter().find(|p| p.kind == Kind::Door).unwrap();
        assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 35.0).count(), 2);
        let side_part = parts.iter().find(|p| p.panel.name == "Left side").unwrap();
        assert!(!side_part.panel.holes.is_empty());
        checked += 1;
    }
    if checked > 0 {
        assert_eq!(checked, markers.len());
    }
}

fn handle_request(path: &std::path::Path, front: PartRef) -> Value {
    json!({"path": path, "hosts": {"front": front}})
}

#[test]
fn handle_center_uses_actual_screws_filters_service_holes_and_persists() {
    let path = write_model(&handle_holes());
    let model = dowel::library::read(&path).unwrap();
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let before = s.project.clone();
    let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap();
    assert_eq!(out["count"], 1);
    assert_eq!(out["kind"], "handle");
    assert_eq!(out["orientation"], "vertical");
    assert_eq!(out["scheme"], "center");
    assert_eq!(out["offsets"], json!({}));
    close(out["pattern_span"].as_f64().unwrap(), 128.0);
    assert_eq!(out["hole_centers"].as_array().unwrap().len(), 2);
    let id = out["id"].as_u64().unwrap() as u32;
    let furniture = s.project.objects.iter().find_map(|o| match o {
        Object::Furniture(f) if f.id == id => Some(f),
        _ => None,
    }).unwrap();
    assert_eq!(furniture.kind, dowel::i18n::bazis("library.handle"));
    assert_eq!(furniture.holes, model.holes[..2].to_vec());
    furniture.frame.check().unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let (x0, y0) = (door.origin[0], door.origin[1]);
    let (w, h) = (door.size[0], door.size[1]);
    let face = door.origin[2] + door.size[2];
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]));
    for (center, y) in centers.iter().zip([y0 + h / 2.0 - 64.0, y0 + h / 2.0 + 64.0]) {
        close(center[0], x0 + w / 2.0);
        close(center[1], y);
        close(center[2], face);
    }
    assert_eq!(door.panel.holes.len(), 2);
    for hole in &door.panel.holes {
        assert_eq!(hole.diameter, 5.0);
        close(hole.depth, 18.0);
    }
    assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
    let after = s.project.clone();
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.project, before);
    s.execute("redo", &json!({})).unwrap();
    assert_eq!(s.project, after);
    assert_eq!(Project::load(&s.project.save()).unwrap(), s.project);
}

#[test]
fn handle_orientation_and_schemes_use_front_geometry_and_store_offsets() {
    let path = write_model(&handle_holes());
    let mut s = project_sized(1000.0, 500.0);
    let front = part_ref(&mut s, "Door");
    let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap();
    assert_eq!(out["orientation"], "horizontal");
    assert_eq!(out["scheme"], "center");
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let (x0, y0) = (door.origin[0], door.origin[1]);
    let (w, h) = (door.size[0], door.size[1]);
    let face = door.origin[2] + door.size[2];
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for (center, x) in centers.iter().zip([x0 + w / 2.0 - 64.0, x0 + w / 2.0 + 64.0]) {
        close(center[0], x);
        close(center[1], y0 + h / 2.0);
        close(center[2], face);
    }

    let mut s = project_sized(1000.0, 500.0);
    let front = part_ref(&mut s, "Door");
    let args = json!({"path": path, "hosts": {"front": front}, "layout": {"scheme": "top", "top_offset": 40}});
    let out = s.execute("furniture.place", &args).unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    assert_eq!(out["scheme"], "top");
    assert_eq!(out["offsets"], json!({"top_offset": 40.0}));
    for center in out["hole_centers"].as_array().unwrap() {
        close(center[1].as_f64().unwrap(), door.origin[1] + door.size[1] - 40.0);
    }

    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "vertical", "scheme": "side", "side": "right", "side_offset": 45, "vertical_offset": -30}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    assert_eq!(out["orientation"], "vertical");
    assert_eq!(out["scheme"], "side");
    assert_eq!(out["offsets"], json!({"side": "right", "side_offset": 45.0, "vertical_offset": -30.0}));
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let (x, y) = (door.origin[0] + door.size[0] - 45.0, door.origin[1] + door.size[1] / 2.0 - 30.0);
    for (center, cy) in centers.iter().zip([y - 64.0, y + 64.0]) {
        close(center[0], x);
        close(center[1], cy);
    }

    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let args = json!({"path": path, "hosts": {"front": front}, "layout": {"orientation": "horizontal"}});
    let out = s.execute("furniture.place", &args).unwrap();
    assert_eq!(out["orientation"], "horizontal");
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]));
    close((centers[1][0] - centers[0][0]).abs(), 128.0);
    close(centers[0][1], centers[1][1]);
}

#[test]
fn handle_single_hole_knob_is_centered() {
    let path = write_model(&[hole([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 10.0)]);
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap();
    assert_eq!(out["count"], 1);
    assert_eq!(out["orientation"], "vertical");
    close(out["pattern_span"].as_f64().unwrap(), 0.0);
    assert_eq!(out["hole_centers"].as_array().unwrap().len(), 1);
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let center: [f64; 3] = serde_json::from_value(out["hole_centers"][0].clone()).unwrap();
    close(center[0], door.origin[0] + door.size[0] / 2.0);
    close(center[1], door.origin[1] + door.size[1] / 2.0);
    close(center[2], door.origin[2] + door.size[2]);
    assert_eq!(door.panel.holes.len(), 1);
    assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
}

#[test]
fn invalid_handles_and_hosts_are_atomic() {
    let valid = write_model(&handle_holes());
    let empty = write_model(&[]);
    let outward = write_model(&[hole([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 5.0, 10.0)]);
    let marker = write_model(&[hole([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 2.0, 0.1)]);
    let nonunit = write_model(&[hole([-64.0, 0.0, 0.0], [0.0, 0.0, -2.0], 5.0, 10.0)]);
    let noncollinear = write_model(&[
        hole([-64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 10.0),
        hole([64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 10.0),
        hole([0.0, 20.0, 0.0], [0.0, 0.0, -1.0], 5.0, 10.0),
    ]);
    let mut s = project();
    let before = s.project.clone();
    let front = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let cases = vec![
        handle_request(&empty, front),
        handle_request(&outward, front),
        handle_request(&marker, front),
        handle_request(&nonunit, front),
        handle_request(&noncollinear, front),
        handle_request(&valid, side),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"unknown": true}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"top_offset": 40}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"scheme": "side"}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"scheme": "top", "side": "left"}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"scheme": "top", "top_offset": -1}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"scheme": "top", "top_offset": 0}}),
        json!({"path": valid, "hosts": {"front": front}, "layout": {"scheme": "side", "side": "left", "side_offset": 0}}),
    ];
    for args in cases {
        assert!(s.execute("furniture.place", &args).is_err(), "{args}");
        assert_eq!(s.project, before);
    }
}

#[test]
fn duplicate_handles_and_coincident_holes_are_rejected() {
    let path = write_model(&handle_holes());
    let same_geometry_other_file = write_model(&handle_holes());
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let args = handle_request(&path, front);
    s.execute("furniture.place", &args).unwrap();
    let placed = s.project.clone();
    for duplicate in [handle_request(&path, front), handle_request(&same_geometry_other_file, front)] {
        let error = s.execute("furniture.place", &duplicate).unwrap_err();
        assert!(error.contains("already placed") || error.contains("coincident"), "{error}");
        assert_eq!(s.project, placed);
    }
}

#[test]
fn complete_vendor_handles_and_knob_place_when_local_library_is_available() {
    fn find(root: &std::path::Path, marker: &str) -> Option<std::path::PathBuf> {
        fn walk(dir: &std::path::Path, marker: &str) -> Option<std::path::PathBuf> {
            for entry in std::fs::read_dir(dir).ok()? {
                let path = entry.ok()?.path();
                if path.is_dir() {
                    if let Some(found) = walk(&path, marker) {
                        return Some(found);
                    }
                } else if path.file_name().is_some_and(|n| n.to_string_lossy().contains(marker)) {
                    return Some(path);
                }
            }
            None
        }
        walk(root, marker)
    }
    let Some(root) = std::env::var_os("DOWEL_HARDWARE_DIR") else {
        eprintln!("skipping vendor handle test: DOWEL_HARDWARE_DIR is not set");
        return;
    };
    let root = std::path::PathBuf::from(root);
    let samples = [("ADAGIO RS452AB", 128.0, 2usize), ("128_178", 128.0, 2usize), ("BERGAMO", 0.0, 1usize)];
    let mut checked = 0;
    for (marker, span, holes) in samples {
        let Some(path) = find(&root, marker) else { continue };
        let mut s = project_sized(1000.0, 500.0);
        let front = part_ref(&mut s, "Door");
        let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap_or_else(|e| panic!("{marker}: {e}"));
        assert_eq!(out["count"], 1);
        close(out["pattern_span"].as_f64().unwrap(), span);
        assert_eq!(out["hole_centers"].as_array().unwrap().len(), holes);
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
        let parts = build(&s.project).unwrap();
        let door = front.resolve(&parts).unwrap();
        assert_eq!(door.panel.holes.len(), holes);
        checked += 1;
    }
    if checked > 0 {
        eprintln!("checked vendor handle samples: {checked}");
    }
}

#[test]
fn handle_drawer_front_uses_drawer_kind_and_horizontal_default() {
    let path = write_model(&handle_holes());
    let mut s = Session::new(Project::new("Drawer handle"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 0})).unwrap();
    s.execute("drawers.add", &json!({"at": [300, 100], "material": "Chipboard 16", "heights": [150]})).unwrap();
    let rows = s.execute("parts", &json!({})).unwrap();
    let row = rows.as_array().unwrap().iter().find(|p| p["kind"] == "drawer").unwrap();
    let front: PartRef = serde_json::from_value(row["ref"].clone()).unwrap();
    let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap();
    assert_eq!(out["orientation"], "horizontal");
    let parts = build(&s.project).unwrap();
    let drawer = front.resolve(&parts).unwrap();
    assert_eq!(drawer.kind, Kind::Drawer);
    assert_eq!(drawer.panel.holes.len(), 2);
    assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
}

#[test]
fn handle_metadata_profile_and_topology_are_checked_atomically() {
    let typed = write_model_with_metadata(&handle_holes(), Some("Handle"), Some(1));
    let model = dowel::library::read(&typed).unwrap();
    assert_eq!(model.kind, "Handle");
    assert_eq!(model.datum_mode, Some(1));
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    s.execute("furniture.place", &handle_request(&typed, front)).unwrap();

    let partial = write_model_with_metadata(&handle_holes(), Some("Handle"), None);
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    s.execute("furniture.place", &handle_request(&partial, front)).unwrap();

    let unknown = write_model_with_metadata(&handle_holes(), Some("Series X"), Some(1));
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    s.execute("furniture.place", &handle_request(&unknown, front)).unwrap();

    let mut s = project();
    let before = s.project.clone();
    let front = part_ref(&mut s, "Door");
    let wrong_type = write_model_with_metadata(&handle_holes(), Some("Shelf support"), Some(1));
    let error = s.execute("furniture.place", &handle_request(&wrong_type, front)).unwrap_err();
    assert!(error.contains("identifies a shelf support") && error.contains("selected profile is handle"), "{error}");
    assert_eq!(s.project, before);
    let wrong_mode = write_model_with_metadata(&handle_holes(), Some("Handle"), Some(6));
    let error = s.execute("furniture.place", &handle_request(&wrong_mode, front)).unwrap_err();
    assert!(error.contains("DatumMode 6") && error.contains("handle profile"), "{error}");
    assert_eq!(s.project, before);
}

#[test]
fn hinge_metadata_profile_and_topology_are_checked_atomically() {
    for mode in [2u8, 4, 6] {
        let typed = write_model_with_metadata(&hinge_holes(), Some("Hinge overlay"), Some(mode));
        let model = dowel::library::read(&typed).unwrap();
        assert_eq!(model.kind, "Hinge overlay");
        assert_eq!(model.datum_mode, Some(i64::from(mode)));
        let mut s = project();
        let door = part_ref(&mut s, "Door");
        let side = part_ref(&mut s, "Left side");
        s.execute("furniture.place", &request(&typed, door, side)).unwrap();
    }

    let mut s = project();
    let before = s.project.clone();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let wrong_type = write_model_with_metadata(&hinge_holes(), Some("Handle"), Some(2));
    let error = s.execute("furniture.place", &request(&wrong_type, door, side)).unwrap_err();
    assert!(error.contains("identifies a handle") && error.contains("selected profile is hinge"), "{error}");
    assert_eq!(s.project, before);
    let wrong_mode = write_model_with_metadata(&hinge_holes(), Some("Hinge overlay"), Some(1));
    let error = s.execute("furniture.place", &request(&wrong_mode, door, side)).unwrap_err();
    assert!(error.contains("DatumMode 1") && error.contains("hinge profile"), "{error}");
    assert_eq!(s.project, before);
}

#[test]
fn handle_merges_concentric_bores_and_ignores_service_holes() {
    for deeper_first in [false, true] {
        let mut holes = vec![
            hole([-64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 17.0),
            hole([64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 5.0, 17.0),
            hole([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 4.0, 3.0),
            hole([0.0, 12.0, 0.0], [1.0, 0.0, 0.0], 3.0, 5.0),
        ];
        if deeper_first {
            holes.insert(0, hole([-64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 4.0, 1.0));
        } else {
            holes.push(hole([-64.0, 0.0, 0.0], [0.0, 0.0, -1.0], 4.0, 1.0));
        }
        let path = write_model(&holes);
        let mut s = project_sized(1000.0, 500.0);
        let front = part_ref(&mut s, "Door");
        let out = s.execute("furniture.place", &handle_request(&path, front)).unwrap();
        close(out["pattern_span"].as_f64().unwrap(), 128.0);
        assert_eq!(out["hole_centers"].as_array().unwrap().len(), 2);
        let parts = build(&s.project).unwrap();
        let door = front.resolve(&parts).unwrap();
        assert_eq!(door.panel.holes.len(), 2);
        for hole in &door.panel.holes {
            assert_eq!(hole.diameter, 5.0);
            close(hole.depth, 17.0);
        }
        let furniture = dowel::design::furniture(&s.project);
        assert_eq!(furniture.len(), 1);
        assert_eq!(furniture[0].0.holes.len(), 2);
        assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
    }
}

#[test]
fn hinge_accepts_geometric_cup_size_and_filters_auxiliary_operations() {
    let mut holes = hinge_holes();
    holes[0].diameter = 26.0;
    holes[0].depth = 10.0;
    holes.push(hole([0.0, 8.0, 0.0], [1.0, 0.0, 0.0], 8.0, 4.0));
    holes.push(hole([0.0, 30.0, 0.0], [0.0, 0.0, -1.0], 4.0, 6.0));
    holes.push(hole([37.0, 0.0, 0.0], [0.0, -1.0, 0.0], 3.0, 0.1));
    let path = write_model(&holes);
    let mut s = project();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let out = s.execute("furniture.place", &request(&path, door, side)).unwrap();
    assert_eq!(out["count"], 2);
    close(out["cup_diameter"].as_f64().unwrap(), 26.0);
    close(out["cup_edge_offset"].as_f64().unwrap(), 22.0);
    let group = out["group"].as_u64().unwrap() as u32;
    let block = s.project.objects.iter().find_map(|o| match o { Object::Block(b) if b.id == group => Some(b), _ => None }).unwrap();
    for object in &block.children {
        let Object::Furniture(f) = object else { panic!("hinge expected") };
        assert_eq!(f.holes.len(), 5);
        assert!(f.holes.iter().all(|stored| holes[..5].contains(stored)));
    }
    let parts = build(&s.project).unwrap();
    let door_part = parts.iter().find(|p| p.kind == Kind::Door).unwrap();
    assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 26.0).count(), 2);
    assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 8.0).count(), 0);
    let side_part = parts.iter().find(|p| p.panel.name == "Left side").unwrap();
    assert_eq!(side_part.panel.holes.len(), 4);
    assert!(dowel::design::furniture_lost_holes(&s.project).is_empty());
}

#[test]
fn handle_anchor_places_pattern_from_selected_edges_or_center() {
    let path = write_model(&handle_holes());
    let mut s = project_sized(1000.0, 500.0);
    let front = part_ref(&mut s, "Door");
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "horizontal", "anchor": {"horizontal": "center", "vertical": "center"}}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    assert_eq!(out["scheme"], "anchor");
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]));
    close((centers[0][0] + centers[1][0]) / 2.0, door.origin[0] + door.size[0] / 2.0);
    close(centers[0][1], door.origin[1] + door.size[1] / 2.0);

    let mut s = project_sized(1000.0, 500.0);
    let front = part_ref(&mut s, "Door");
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "horizontal", "anchor": {"horizontal": "left", "horizontal_offset": 80.0, "vertical": "bottom", "vertical_offset": 30.0}}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]));
    close((centers[0][0] + centers[1][0]) / 2.0, door.origin[0] + 80.0);
    close(centers[0][1], door.origin[1] + 30.0);
    assert_eq!(out["offsets"], json!({"horizontal": "left", "horizontal_offset": 80.0, "vertical": "bottom", "vertical_offset": 30.0}));

    let mut s = project_sized(1000.0, 500.0);
    let front = part_ref(&mut s, "Door");
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "vertical", "anchor": {"horizontal": "right", "horizontal_offset": 45.0, "vertical": "top", "vertical_offset": 80.0}}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]));
    close(centers[0][0], door.origin[0] + door.size[0] - 45.0);
    close((centers[0][1] + centers[1][1]) / 2.0, door.origin[1] + door.size[1] - 80.0);
    let mut s = project_sized(1000.0, 500.0);
    let before = s.project.clone();
    let front = part_ref(&mut s, "Door");
    for layout in [
        json!({"scheme": "top", "anchor": {"horizontal": "left"}}),
        json!({"anchor": {"horizontal": "left", "horizontal_offset": -1.0}}),
    ] {
        let args = json!({"path": path, "hosts": {"front": front}, "layout": layout});
        assert!(s.execute("furniture.place", &args).is_err());
        assert_eq!(s.project, before);
    }
}

#[test]
fn hinge_count_rules_choose_count_by_door_span() {
    let path = write_model(&hinge_holes());
    let mut s = project();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let mut args = request(&path, door, side);
    args["layout"] = json!({"count_rules": [{"max_span": 300.0, "count": 2}, {"max_span": 800.0, "count": 3}, {"max_span": 1200.0, "count": 4}]});
    let out = s.execute("furniture.place", &args).unwrap();
    assert_eq!(out["count"], 3);
    assert_eq!(out["offsets"].as_array().unwrap().len(), 3);
    let parts = build(&s.project).unwrap();
    let door_part = parts.iter().find(|p| p.kind == Kind::Door).unwrap();
    assert_eq!(door_part.panel.holes.iter().filter(|h| h.diameter == 35.0).count(), 3);

    let mut s = project();
    let door = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    let before = s.project.clone();
    for layout in [
        json!({"count": 2, "count_rules": [{"max_span": 800.0, "count": 3}]}),
        json!({"count_rules": [{"max_span": 800.0, "count": 3}, {"max_span": 600.0, "count": 2}]}),
        json!({"count_rules": [{"max_span": 800.0, "count": 1}]}),
    ] {
        let mut args = request(&path, door, side);
        args["layout"] = layout;
        assert!(s.execute("furniture.place", &args).is_err());
        assert_eq!(s.project, before);
    }
}

#[test]
fn handle_auto_places_on_edge_opposite_hinges() {
    // Hinges on the left side put ⌀35 cups near the door's left edge; the auto handle must go on the right edge.
    let path = write_model(&handle_holes());
    let mut s = project();
    let front = part_ref(&mut s, "Door");
    let side = part_ref(&mut s, "Left side");
    s.execute("furniture.place", &request(&write_model(&hinge_holes()), front, side)).unwrap();
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "vertical", "anchor": {"horizontal": "auto", "horizontal_offset": 45.0, "vertical": "center"}}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    assert_eq!(out["scheme"], "anchor");
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]));
    for center in &centers {
        close(center[0], door.origin[0] + door.size[0] - 45.0);
    }
}

#[test]
fn handle_auto_uses_hinged_door_cups() {
    // A door already hinged to the right (cups on the right edge) puts the auto handle on the left edge.
    let path = write_model(&handle_holes());
    let mut s = Session::new(Project::new("Auto body"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 0})).unwrap();
    s.execute("door.add", &json!({"at": [300, 360], "material": "Chipboard 16", "hinges": "right"})).unwrap();
    let front = part_ref(&mut s, "Door");
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "vertical", "anchor": {"horizontal": "auto", "horizontal_offset": 40.0, "vertical": "center"}}
    });
    let out = s.execute("furniture.place", &args).unwrap();
    let parts = build(&s.project).unwrap();
    let door = front.resolve(&parts).unwrap();
    let mut centers: Vec<[f64; 3]> = out["hole_centers"].as_array().unwrap().iter().map(|v| serde_json::from_value(v.clone()).unwrap()).collect();
    centers.sort_by(|a, b| a[1].total_cmp(&b[1]));
    for center in &centers {
        close(center[0], door.origin[0] + 40.0);
    }
}

#[test]
fn handle_auto_without_hinges_or_body_is_atomic() {
    let path = write_model(&handle_holes());
    // A door with no hinge cups and no body panels of its own owner: auto cannot resolve a hinge side.
    let mut s = Session::new(Project::new("Auto none"));
    s.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
    s.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 0})).unwrap();
    s.execute("door.add", &json!({"at": [300, 360], "material": "Chipboard 16", "hinges": "none"})).unwrap();
    let front = part_ref(&mut s, "Door");
    let before = s.project.clone();
    let args = json!({
        "path": path,
        "hosts": {"front": front},
        "layout": {"orientation": "vertical", "anchor": {"horizontal": "auto", "horizontal_offset": 40.0, "vertical": "center"}}
    });
    let error = s.execute("furniture.place", &args).unwrap_err();
    assert!(error.contains("auto handle needs the hinge side"), "{error}");
    assert_eq!(s.project, before);
}

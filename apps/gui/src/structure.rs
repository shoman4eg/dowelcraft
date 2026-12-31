//! "Model structure": the tree as nested in the project (blocks inside blocks), cabinets grouped by part
//! role; an eye on every row and group — hide/show in 3D and in the front view; grouping the selection.

use std::collections::{HashMap, HashSet};

use dowel::design::{Kind, Object, Part, Project};
use eframe::egui;
use serde_json::json;

use crate::icons::{self, Icon};
use crate::{App, MenuAct, Sel};

enum Row {
    Part(usize),
    Furniture(u32, String),
    /// Group: title, key for the expanded state, block number (if it's a project block), contents.
    Group { title: String, key: String, block: Option<u32>, rows: Vec<Row> },
}

impl Row {
    /// Parts inside (for the group's eye and selection).
    fn parts(&self, out: &mut Vec<usize>) {
        match self {
            Row::Part(i) => out.push(*i),
            Row::Furniture(..) => {}
            Row::Group { rows, .. } => rows.iter().for_each(|r| r.parts(out)),
        }
    }
}

/// What was done in the tree this frame.
#[derive(Default)]
struct Acts {
    select: Option<Vec<usize>>,
    add: bool,
    menu_hit: Option<usize>,
    menu: Option<MenuAct>,
    toggle: Option<Vec<usize>>,
    machining: Option<(Vec<Sel>, crate::viewport::Machining)>,
    furniture: Option<u32>,
    ungroup: Option<u32>,
    fronts: Option<Vec<usize>>,
    rename: Option<(u32, String)>,
    /// An object dragged onto a block (none — to the top level).
    reparent: Option<(u32, Option<u32>)>,
}

/// What is being dragged in the tree: the number of a panel, block or hardware.
struct Dragged(u32);

/// The row after its controls can be selected and, for project objects, dragged to another group.
fn row_label(ui: &mut egui::Ui, selected: bool, text: String, id: u32) -> egui::Response {
    let sense = if id != 0 { egui::Sense::click_and_drag() } else { egui::Sense::click() };
    let button = egui::Button::selectable(selected, (text, egui::Atom::grow())).sense(sense).min_size(egui::vec2(ui.available_width(), 0.0));
    let r = ui.add(button);
    if id != 0 {
        r.dnd_set_drag_payload(Dragged(id));
        if r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    r
}

fn kind_title(k: Kind) -> &'static str {
    match k {
        Kind::Body => "Frame",
        Kind::Back => "Back panels",
        Kind::Door => "Doors",
        Kind::Drawer => "Drawers",
    }
}

/// Template parts (cabinet, corner module, countertop) by role; a single group — without subgroups.
fn template_rows(parts: &[Part], owner: u32) -> Vec<Row> {
    let mine: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].owner == owner && parts[i].id == 0).collect();
    let kinds: Vec<Kind> = [Kind::Body, Kind::Back, Kind::Door, Kind::Drawer].into_iter().filter(|k| mine.iter().any(|&i| parts[i].kind == *k)).collect();
    if kinds.len() <= 1 {
        return mine.into_iter().map(Row::Part).collect();
    }
    kinds
        .into_iter()
        .map(|k| Row::Group { title: kind_title(k).into(), key: format!("t{owner}{k:?}"), block: None, rows: mine.iter().filter(|&&i| parts[i].kind == k).map(|&i| Row::Part(i)).collect() })
        .collect()
}

/// Project object tree (blocks as nested groups).
fn object_rows(parts: &[Part], objects: &[Object]) -> Vec<Row> {
    objects
        .iter()
        .map(|o| match o {
            Object::Block(b) => Row::Group { title: format!("Block: {}", b.name), key: format!("b{}", b.id), block: Some(b.id), rows: object_rows(parts, &b.children) },
            Object::Panel(p) => {
                let mine: Vec<Row> = (0..parts.len()).filter(|&i| parts[i].id == p.id).map(Row::Part).collect();
                if mine.len() == 1 { mine.into_iter().next().unwrap_or(Row::Group { title: String::new(), key: String::new(), block: None, rows: Vec::new() }) } else { Row::Group { title: format!("Panel: {}", p.name), key: format!("p{}", p.id), block: None, rows: mine } }
            }
            Object::Furniture(f) => Row::Furniture(f.id, f.name.clone()),
        })
        .collect()
}

fn tree(parts: &[Part], project: Option<&Project>) -> Vec<Row> {
    let Some(pr) = project else {
        // A Bazis model without its own project: one group per top-level object.
        let mut owners: Vec<u32> = Vec::new();
        for p in parts {
            if !owners.contains(&p.owner) {
                owners.push(p.owner);
            }
        }
        return owners.into_iter().map(|o| Row::Group { title: "Bazis model".into(), key: format!("o{o}"), block: None, rows: (0..parts.len()).filter(|&i| parts[i].owner == o).map(Row::Part).collect() }).collect();
    };
    let mut rows = Vec::new();
    for c in &pr.cabinets {
        rows.push(Row::Group { title: format!("Cabinet: {}", c.name), key: format!("c{}", c.id), block: None, rows: template_rows(parts, c.id) });
    }
    for c in &pr.corners {
        rows.push(Row::Group { title: format!("Corner unit: {}", c.name), key: format!("c{}", c.id), block: None, rows: template_rows(parts, c.id) });
    }
    for c in &pr.countertops {
        rows.push(Row::Group { title: format!("Countertop: {}", c.name), key: format!("c{}", c.id), block: None, rows: template_rows(parts, c.id) });
    }
    rows.extend(object_rows(parts, &pr.objects));
    rows
}

pub(crate) fn add_to_group_menu(ui: &mut egui::Ui, objects: &[Object], ids: &[u32]) -> Option<MenuAct> {
    fn destinations(objects: &[Object], ids: &[u32], parent: &str, out: &mut Vec<(u32, String)>) {
        for object in objects {
            let Object::Block(block) = object else { continue };
            let name = block.name.trim();
            let name = if name.is_empty() { crate::i18n::t(format!("Block {}", block.id)) } else { name.to_owned() };
            let path = if parent.is_empty() { name } else { format!("{parent} / {name}") };
            if !ids.iter().all(|id| block.children.iter().any(|child| child.id() == *id)) {
                out.push((block.id, path.clone()));
            }
            destinations(&block.children, ids, &path, out);
        }
    }

    let mut groups = Vec::new();
    destinations(objects, ids, "", &mut groups);
    if groups.is_empty() {
        return None;
    }

    let mut chosen = None;
    ui.menu_button(crate::i18n::t("Add to existing group"), |ui| {
        let mut counts = HashMap::new();
        for (_, path) in &groups {
            *counts.entry(path.as_str()).or_insert(0) += 1;
        }
        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            for (id, path) in &groups {
                let label = if counts[path.as_str()] > 1 { format!("{path} (#{id})") } else { path.clone() };
                if ui.button(label).clicked() {
                    chosen = Some(MenuAct::AddToGroup(*id));
                }
            }
        });
        if chosen.is_some() {
            ui.close();
        }
    });
    chosen
}

impl App {
    fn eye(&self, ui: &mut egui::Ui, idx: &[usize], acts: &mut Acts) {
        let parts = self.parts.as_ref().map(Vec::as_slice).unwrap_or_default();
        let hidden = !idx.is_empty() && idx.iter().all(|&i| self.hidden.contains(&Sel::of(parts, i)));
        let tip = if hidden { "Show" } else { "Hide in 3D and the front view (stays in parts and cutting)" };
        if icons::button(ui, if hidden { Icon::EyeOff } else { Icon::Eye }, 18.0, tip, false).clicked() {
            acts.toggle = Some(idx.to_vec());
        }
        let mut keys = Vec::new();
        let (mut on, mut off) = (false, false);
        for &i in idx {
            let p = &parts[i].panel;
            if p.holes.is_empty() && p.grooves.is_empty() {
                continue;
            }
            let key = Sel::of(parts, i);
            let show = self.machining.get(key);
            keys.push(key);
            on |= (!p.holes.is_empty() && show.holes) || (!p.grooves.is_empty() && show.grooves);
            off |= (!p.holes.is_empty() && !show.holes) || (!p.grooves.is_empty() && !show.grooves);
        }
        if keys.is_empty() {
            ui.allocate_space(egui::vec2(18., 18.));
            return;
        }
        let (icon, tip) = match (on, off) {
            (true, true) => (Icon::MachiningMixed, "Partly visible. Show all holes and grooves"),
            (true, false) => (Icon::Machining, "Hide holes and grooves in 3D"),
            _ => (Icon::MachiningOff, "Show holes and grooves in 3D"),
        };
        let response = ui.add_enabled_ui(!self.machining.off, |ui| icons::button(ui, icon, 18., tip, false)).inner;
        if response.on_disabled_hover_text(crate::i18n::t("Enable holes and grooves in View first")).clicked() {
            acts.machining = Some((keys, if off { crate::viewport::Machining::ALL } else { crate::viewport::Machining::NONE }));
        }
    }

    fn rows(&self, ui: &mut egui::Ui, rows: &[Row], acts: &mut Acts) {
        let parts = self.parts.as_ref().map(Vec::as_slice).unwrap_or_default();
        let all = self.selected_all();
        for row in rows {
            match row {
                Row::Part(i) => {
                    let p = &parts[*i].panel;
                    ui.horizontal(|ui| {
                        self.eye(ui, &[*i], acts);
                        let r = row_label(ui, all.contains(i), format!("{} {}", p.pos, p.name).trim().to_string(), parts[*i].id);
                        if r.clicked() {
                            acts.select = Some(vec![*i]);
                            acts.add = ui.input(|i| i.modifiers.command);
                        }
                        if r.secondary_clicked() {
                            acts.menu_hit = Some(*i);
                        }
                        r.context_menu(|ui| acts.menu = self.menu_items(ui, Some(*i)).or(acts.menu));
                    });
                }
                Row::Furniture(id, name) => {
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        if row_label(ui, self.furniture_sel == Some(*id), crate::i18n::t(format!("Hardware: {name}")), *id).clicked() {
                            acts.furniture = Some(*id);
                        }
                    });
                }
                Row::Group { title, key, block, rows } => {
                    let mut idx = Vec::new();
                    row.parts(&mut idx);
                    let id = ui.make_persistent_id(("structure", key));
                    let open_sel = idx.iter().any(|i| all.contains(i));
                    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                    if open_sel && all.len() == 1 {
                        state.set_open(true);
                    }
                    state
                        .show_header(ui, |ui| {
                            self.eye(ui, &idx, acts);
                            let chosen = !idx.is_empty() && idx.iter().all(|i| all.contains(i));
                            let r = row_label(ui, chosen, crate::i18n::t(format!("{title} ({})", idx.len())), block.unwrap_or(0));
                            // A project block takes what is dropped on its row.
                            if let Some(b) = block {
                                if r.dnd_hover_payload::<Dragged>().is_some_and(|d| d.0 != *b) {
                                    ui.painter().rect_stroke(r.rect, 2.0, egui::Stroke::new(1.5, crate::viewport::GUIDE), egui::StrokeKind::Outside);
                                }
                                if let Some(d) = r.dnd_release_payload::<Dragged>().filter(|d| d.0 != *b) {
                                    acts.reparent = Some((d.0, Some(*b)));
                                }
                            }
                            if r.clicked() {
                                acts.select = Some(idx.clone());
                                acts.add = ui.input(|i| i.modifiers.command);
                            }
                            r.context_menu(|ui| {
                                if self.fronts_item(ui, &idx) {
                                    acts.fronts = Some(idx.clone());
                                    ui.close();
                                }
                                if block.is_none() && self.fronts_of(&idx).0.is_empty() {
                                    ui.weak(crate::i18n::t("No doors or drawers here"));
                                }
                                if let Some(b) = block {
                                    let name = title.strip_prefix("Block: ").unwrap_or(title);
                                    ui.label(crate::i18n::t("Group name"));
                                    if let Some(n) = crate::editors::text_field(ui, ("block_name", *b), name) {
                                        acts.rename = Some((*b, n));
                                    }
                                    if ui.button(crate::i18n::t("Ungroup")).clicked() {
                                        acts.ungroup = Some(*b);
                                        ui.close();
                                    }
                                }
                            });
                        })
                        .body(|ui| self.rows(ui, rows, acts));
                }
            }
        }
    }

    pub(crate) fn structure_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(parts) = &self.parts else { return };
        let project = self.session.as_ref().map(|s| &s.project);
        let rows = tree(parts, project);
        let editable = self.session.is_some();
        let selected_block = self.selected_block();
        let mut acts = Acts::default();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(editable && !self.targets().is_empty(), egui::Button::new(crate::i18n::t("Group"))).on_hover_text(crate::i18n::t("Group the selection into a block: it moves and copies together")).clicked() {
                acts.menu = Some(MenuAct::Block);
            }
            if ui.add_enabled(editable && selected_block.is_some(), egui::Button::new(crate::i18n::t("Ungroup"))).on_hover_text(crate::i18n::t("Select a group (click its name) — its contents move one level up")).clicked() {
                acts.ungroup = selected_block;
            }
            if ui.add_enabled(!self.hidden.is_empty(), egui::Button::new(crate::i18n::t("Show hidden"))).clicked() {
                acts.toggle = Some(Vec::new());
            }
        });
        ui.separator();
        self.rows(ui, &rows, &mut acts);
        // While something is dragged: a place to drop it at the top level, out of every block.
        if editable && egui::DragAndDrop::has_payload_of_type::<Dragged>(ui.ctx()) {
            let (_, r) = ui.dnd_drop_zone::<Dragged, ()>(egui::Frame::new().inner_margin(6), |ui| {
                ui.set_min_width(ui.available_width());
                ui.weak(crate::i18n::t("Drop here — out of the block, to the top level"));
            });
            if let Some(d) = r {
                acts.reparent = Some((d.0, None));
            }
        }
        self.apply_structure(acts);
    }

    /// Selected block group: the selected parts are exactly the contents of one block.
    fn selected_block(&self) -> Option<u32> {
        let pr = &self.session.as_ref()?.project;
        let parts = self.parts.as_ref().ok()?;
        let mut sel: Vec<usize> = self.selected_all();
        sel.sort_unstable();
        fn find(parts: &[Part], objects: &[Object], sel: &[usize]) -> Option<u32> {
            for o in objects {
                if let Object::Block(b) = o {
                    let mut idx = Vec::new();
                    Row::Group { title: String::new(), key: String::new(), block: None, rows: object_rows(parts, &b.children) }.parts(&mut idx);
                    idx.sort_unstable();
                    if !idx.is_empty() && idx == sel {
                        return Some(b.id);
                    }
                    if let Some(id) = find(parts, &b.children, sel) {
                        return Some(id);
                    }
                }
            }
            None
        }
        find(parts, &pr.objects, &sel)
    }

    fn apply_structure(&mut self, a: Acts) {
        if let Some((keys, show)) = a.machining {
            for key in keys {
                self.machining.set(key, show);
            }
            self.revision += 1;
        }
        if let Some(idx) = a.select {
            let Ok(parts) = &self.parts else { return };
            let sels: Vec<Sel> = idx.iter().map(|&i| Sel::of(parts, i)).collect();
            if a.add {
                for s in sels {
                    if let Some(k) = self.selection.iter().position(|x| *x == s) {
                        self.selection.remove(k);
                    } else {
                        self.selection.push(s);
                    }
                }
            } else {
                self.selection = sels;
            }
            self.furniture_sel = None;
        }
        if a.menu_hit.is_some() {
            self.menu_pick(a.menu_hit);
            self.furniture_sel = None;
        }
        if let Some(m) = a.menu {
            self.menu_apply(m);
        }
        if let Some(id) = a.furniture {
            self.furniture_sel = Some(id);
            self.selection.clear();
        }
        if let Some(idx) = a.toggle {
            let Ok(parts) = &self.parts else { return };
            if idx.is_empty() {
                self.hidden.clear();
            } else {
                let sels: Vec<Sel> = idx.iter().map(|&i| Sel::of(parts, i)).collect();
                let all_hidden = sels.iter().all(|s| self.hidden.contains(s));
                for s in sels {
                    if all_hidden {
                        self.hidden.remove(&s);
                    } else {
                        self.hidden.insert(s);
                    }
                }
            }
            self.revision += 1;
        }
        if let Some(idx) = a.fronts {
            self.toggle_these(&idx);
        }
        if let Some(id) = a.ungroup {
            self.exec("block.explode", json!({ "id": id }));
            self.selection.clear();
        }
        if let Some((id, to)) = a.reparent {
            self.exec("object.reparent", json!({ "ids": [id], "block": to }));
        }
        if let Some((id, name)) = a.rename {
            self.exec("block.set", json!({ "id": id, "name": name }));
        }
    }

    /// Parts hidden by the eye: their indices in the current list.
    pub(crate) fn hidden_parts(&self) -> HashSet<usize> {
        let Ok(parts) = &self.parts else { return HashSet::new() };
        self.hidden.iter().filter_map(|s| s.find(parts)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{App, Dragged, egui, json};

    #[test]
    fn machining_toggle_affects_only_group_members_and_keeps_project_clean() {
        use crate::viewport::Machining;
        let mut app = App::default();
        app.exec("material.add", json!({"name":"board","thickness":16}));
        for _ in 0..3 {
            app.add_object("panel");
        }
        let parts = app.parts.as_ref().unwrap();
        let [a, b, c] = [0, 1, 2].map(|i| crate::Sel::of(parts, i));
        app.dirty = false;
        let revision = app.revision;
        app.apply_structure(super::Acts { machining: Some((vec![a, b], Machining::NONE)), ..Default::default() });
        assert_eq!(app.revision, revision + 1);
        assert_eq!(app.machining.get(a), Machining::NONE);
        assert_eq!(app.machining.get(b), Machining::NONE);
        assert_eq!(app.machining.get(c), Machining::ALL);
        app.apply_structure(super::Acts { machining: Some((vec![b], Machining::ALL)), ..Default::default() });
        assert_eq!(app.machining.get(a), Machining::NONE);
        assert_eq!(app.machining.get(b), Machining::ALL);
        assert!(!app.dirty);
    }

    #[test]
    fn drag_panels_into_and_out_of_blocks_over_empty_space_in_rows() {
        let mut app = App::default();
        app.exec("material.add", json!({ "name": "Chipboard 16", "thickness": 16, "sheet": [2800, 2070], "coef": 1.2 }));
        app.add_object("panel");
        app.add_object("panel");
        let parts = app.parts.as_ref().unwrap();
        let (source, member) = (parts[0].id, parts[1].id);
        app.exec("panel.set", json!({ "id": source, "name": "Drag source" }));
        app.exec("panel.set", json!({ "id": member, "name": "Original member" }));
        let block = app.exec_ret("block.create", json!({ "ids": [member], "name": "Drop target" })).unwrap()["id"].as_u64().unwrap() as u32;
        app.selection.clear();

        let ctx = egui::Context::default();
        let run = |app: &mut App, events| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                ui.style_mut().animation_time = 0.0;
                crate::side(ui, "structure", |ui| app.structure_panel(ui));
            });
            out.textures_delta.clear();
            out
        };
        let row_position = |out: &egui::FullOutput, name: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text().contains(name) => Some(egui::pos2(350.0, t.visual_bounding_rect().center().y)),
                _ => None,
            }).unwrap()
        };
        let out = run(&mut app, vec![]);
        let from = row_position(&out, "Drag source");
        let to = row_position(&out, "Drop target");
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let out = run(&mut app, vec![egui::Event::PointerMoved(from)]);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Default);
        run(&mut app, vec![button(from, true)]);
        let out = run(&mut app, vec![egui::Event::PointerMoved(to)]);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Grabbing);
        assert!(egui::DragAndDrop::has_payload_of_type::<Dragged>(&ctx), "drag did not start");
        run(&mut app, vec![button(to, false)]);
        let owner = |app: &App, id| app.parts.as_ref().unwrap().iter().find(|p| p.id == id).unwrap().owner;
        assert_eq!(owner(&app, source), block);

        app.select_object(member);
        let out = run(&mut app, vec![]);
        let from = row_position(&out, "Original member");
        run(&mut app, vec![egui::Event::PointerMoved(from)]);
        run(&mut app, vec![button(from, true)]);
        let out = run(&mut app, vec![egui::Event::PointerMoved(from + egui::vec2(-20.0, 0.0))]);
        let to = row_position(&out, &crate::i18n::t("Drop here — out of the block, to the top level"));
        run(&mut app, vec![egui::Event::PointerMoved(to)]);
        run(&mut app, vec![button(to, false)]);
        assert_eq!(owner(&app, member), member);
        assert_eq!(owner(&app, source), block);
    }
}

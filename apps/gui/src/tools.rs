//! The "Tools" palette (like Tool Sets in cadcraft): icons by group, below them the parameters
//! of the active tool. The hint on what to do next is in the status bar (`App::hint`).

use dowel::design;
use eframe::egui::{self, Color32};
use serde_json::{Value, json};

use crate::icons::{Icon, tool};
use crate::{App, FillTool, MenuAct, Pane};


/// Tool that modifies the selection: parameters below the palette, Enter applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modify {
    Move,
    Copy,
    Rotate,
    Mirror,
    MirrorCopy,
}

impl Modify {
    fn title(self) -> &'static str {
        match self {
            Modify::Move => "Move",
            Modify::Copy => "Copy",
            Modify::Rotate => "Rotate",
            Modify::Mirror => "Mirror",
            Modify::MirrorCopy => "Mirror copy",
        }
    }
}

/// What was picked in the palette this frame.
enum Pick {
    Add(&'static str),
    Fill(&'static str),
    Modify(Modify),
    Menu(MenuAct),
    Library,
    Fasteners,
    Analyze,
    Script,
    Ruler,
    Dimension,
    DimensionAll,
    Guides,
}

/// Palette group: a header and icons in a wrapping row.
fn group(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    // No content indent: three labelled buttons fit in a row.
    egui::CollapsingHeader::new(egui::RichText::new(crate::i18n::t(title)).strong()).default_open(true).show_unindented(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            body(ui);
        });
    });
}

impl App {
    pub(crate) fn tools_panel(&mut self, ui: &mut egui::Ui) {
        let editable = self.session.is_some();
        let has_material = self.session.as_ref().is_some_and(|s| !s.project.materials.is_empty());
        let selected = !self.targets().is_empty();
        let deletable = !self.delete_targets().is_empty();
        let explodable = self.targets().iter().any(|&id| self.explode_cmd(id).is_some());
        if !editable {
            ui.colored_label(Color32::from_rgb(0xf5, 0x9e, 0x3b), crate::i18n::t("The Bazis model is read-only. Press the lock at the top to edit it."));
        } else if !has_material {
            ui.colored_label(Color32::from_rgb(0xf5, 0x9e, 0x3b), crate::i18n::t("First add a material in the “Project” panel — modules need it."));
        }
        let fill = self.fill.as_ref().map(|f| f.plane);
        let mut pick = None;
        let can_add = editable && has_material;
        group(ui, "Modules", |ui| {
            for (icon, kind, tip) in [
                (Icon::Cabinet, "cabinet", "Floor cabinet — placed to the right of the modules"),
                (Icon::WallCabinet, "wall", "Wall cabinet — above the floor ones"),
                (Icon::Corner, "corner", "Corner unit (L-shaped)"),
                (Icon::Countertop, "countertop", "Countertop over the floor cabinets"),
                (Icon::PanelFree, "panel", "Panel by two corners: click a corner, then the opposite one (in 3D from the front, left or top); its thickness is the material's"),
            ] {
                if tool(ui, can_add, icon, tip, kind == "panel" && self.drawing.is_some()).clicked() {
                    pick = Some(Pick::Add(kind));
                }
            }
        });
        group(ui, "Panels and fronts into an opening", |ui| {
            for (icon, plane, tip) in [
                (Icon::PanelH, "horizontal", "Shelf: click into an opening in the front view"),
                (Icon::PanelV, "vertical", "Partition: click into an opening in the front view"),
                (Icon::PanelF, "front", "Front panel (back, false panel) into an opening"),
                (Icon::Door, "door", "Door into an opening, with hinges and drilling"),
                (Icon::Drawers, "drawers", "Drawers into an opening, with runners"),
            ] {
                if tool(ui, can_add, icon, tip, fill == Some(plane)).clicked() {
                    pick = Some(Pick::Fill(plane));
                }
            }
        });
        group(ui, "Hardware", |ui| {
            if tool(ui, true, Icon::Furniture, "Hardware library (.fr3d): baskets, hinges, runners", false).clicked() {
                pick = Some(Pick::Library);
            }
            if tool(ui, editable, Icon::Fastener, "Fasteners: choose a type (confirmat, cam lock, dowel…) and apply to the selected cabinet or panels", self.fastening).clicked() {
                pick = Some(Pick::Fasteners);
            }
        });
        group(ui, "Modify selection", |ui| {
            for (icon, m, tip) in [
                (Icon::Move, Modify::Move, "Move by dX, dY, dZ (or drag it in 3D, or G: then X, Y or Z and a number)"),
                (Icon::Copy, Modify::Copy, "Copy with offset, as an array"),
                (Icon::Rotate, Modify::Rotate, "Rotate about an axis through the selection centre"),
                (Icon::Mirror, Modify::Mirror, "Mirror"),
                (Icon::MirrorCopy, Modify::MirrorCopy, "Mirror copy"),
            ] {
                if tool(ui, editable && selected, icon, tip, self.modify == Some(m)).clicked() {
                    pick = Some(Pick::Modify(m));
                }
            }
            if tool(ui, editable && selected, Icon::Block, "Group into block", false).clicked() {
                pick = Some(Pick::Menu(MenuAct::Block));
            }
            if tool(ui, editable && explodable, Icon::Explode, "Explode a cabinet, corner unit, countertop or block into separate panels", false).clicked() {
                pick = Some(Pick::Menu(MenuAct::Explode));
            }
            if tool(ui, editable && selected, Icon::TurnTexture, "Turn the texture of the selected panels by 90° (T): in 3D and in cutting. A cabinet's own parts — after “Explode”", false).clicked() {
                pick = Some(Pick::Menu(MenuAct::TurnTexture));
            }
            if tool(ui, editable && deletable, Icon::Erase, "Delete (Del)", false).clicked() {
                pick = Some(Pick::Menu(MenuAct::Delete));
            }
        });
        group(ui, "Checks and scripts", |ui| {
            if tool(ui, true, Icon::Analyze, "Model analysis: intersections, fasteners off panels, parts larger than the sheet", false).clicked() {
                pick = Some(Pick::Analyze);
            }
            if tool(ui, editable, Icon::Script, "Run a Bazis script (.js)", false).clicked() {
                pick = Some(Pick::Script);
            }
            if tool(ui, true, Icon::Ruler, "Ruler (M): click two points for each measurement — part corners and contour points snap; they stay until you leave (Esc or M)", self.ruler.is_some()).clicked() {
                pick = Some(Pick::Ruler);
            }
            if tool(ui, editable, Icon::Dimension, "Dimension (D): click two part corners, move the line aside and click. It follows the parts and is saved in the project; click it to select, drag to move, Delete removes it", self.dim_tool.is_some()).clicked() {
                pick = Some(Pick::Dimension);
            }
            if tool(ui, editable, Icon::DimensionAll, "Cabinet dimensions: width, height, depth, sections and the height of the fronts of the selected cabinets, of all if nothing is selected", false).clicked() {
                pick = Some(Pick::DimensionAll);
            }
            if tool(ui, editable, Icon::Guides, "Guide line (Shift+G): click a part edge in the front view or in 3D from the front, left or top, move the mouse or type the offset (-50 — to the other side), click or Enter places it; drag a line to move it; right click or Esc — cancel. Parts snap to them", self.guiding.is_some()).clicked() {
                pick = Some(Pick::Guides);
            }
        });
        match pick {
            Some(Pick::Add("panel")) => self.toggle_draw(),
            Some(Pick::Add(kind)) => self.add_object(kind),
            Some(Pick::Fill(plane)) => self.toggle_fill(plane),
            Some(Pick::Modify(m)) => {
                let on = self.modify != Some(m);
                self.leave_tools();
                self.modify = on.then_some(m);
            }
            Some(Pick::Menu(a)) => self.menu_apply(a),
            Some(Pick::Library) => self.show_pane(Pane::Library),
            Some(Pick::Fasteners) => {
                let on = !self.fastening;
                self.leave_tools();
                self.fastening = on;
            }
            Some(Pick::Analyze) => self.analyze(),
            Some(Pick::Script) => self.pick_script(),
            Some(Pick::Ruler) => self.toggle_ruler(),
            Some(Pick::Dimension) => self.toggle_dimension(),
            Some(Pick::DimensionAll) => self.usual_dimensions(),
            Some(Pick::Guides) => self.toggle_guides(),
            None => {}
        }
        // Parameters of the active tool.
        if self.dim_tool.is_some() {
            ui.separator();
            self.dimension_params(ui);
        } else if self.drawing.is_some() {
            ui.separator();
            self.draw_params(ui);
        } else if self.fill.is_some() || self.modify.is_some() || self.fastening {
            ui.separator();
            if self.fill.is_some() {
                self.fill_params(ui);
            } else if self.modify.is_some() {
                self.modify_params(ui);
            } else {
                self.fastener_params(ui);
            }
        }
    }

    /// No tool is active.
    pub(crate) fn leave_tools(&mut self) {
        (self.fill, self.modify, self.fastening, self.ruler, self.guiding, self.guide_drag, self.drawing, self.dim_tool) = (None, None, false, None, None, None, None, None);
        self.grab = None;
    }

    /// The ruler on or off; the other tools step aside.
    pub(crate) fn toggle_ruler(&mut self) {
        let on = self.ruler.is_none();
        self.leave_tools();
        self.ruler = on.then(crate::viewport::Ruler::default);
    }

    /// The guide line tool on or off (in the front view, where it is clicked); the other tools step aside.
    pub(crate) fn toggle_guides(&mut self) {
        let on = self.guiding.is_none() && self.session.is_some();
        self.leave_tools();
        self.guiding = on.then(crate::GuideTool::default);
        // A line placed now must be seen.
        self.settings.hide_guides &= !on;
        // Placed in 3D looking from the front, left or top: a turned view turns to the front.
        if self.guiding.is_some() {
            self.show_3d_front(true);
        }
    }

    /// What the guide line tool did in a view: caught an edge, moved the line in hand, placed it (and the tool is
    /// done — one line per Shift+G).
    pub(crate) fn guide_click(&mut self, c: crate::viewport::Click) {
        use crate::viewport::Click;
        match c {
            Click::GuideCatch(p) => self.guide_place = Some(p),
            Click::GuideAt(at, mouse) => {
                if let Some(p) = &mut self.guide_place {
                    (p.at, p.mouse) = (at, mouse);
                }
            }
            // Only with a line in hand: Enter and a click in one frame place it once.
            Click::GuideAdd(axis, at) if self.guide_place.is_some() => {
                self.exec("guide.add", json!({ "axis": (["x", "y", "z"][axis]), "at": at }));
                (self.guiding, self.guide_place) = (None, None);
            }
            _ => {}
        }
    }

    /// The "Guide lines" panel: a line by number, the list (hide, position, remove), hide, show and remove them all.
    pub(crate) fn guides_panel(&mut self, ui: &mut egui::Ui) {
        use crate::i18n::t;
        let Some(guides) = self.session.as_ref().map(|s| s.project.guides.clone()) else {
            ui.weak(t("Open or create a project"));
            return;
        };
        let mut form = self.guide_form;
        ui.horizontal(|ui| {
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                ui.radio_value(&mut form.axis, axis, name);
            }
            ui.add(egui::DragValue::new(&mut form.at).speed(1.0).suffix(t(" mm")));
            if ui.button(t("Add")).clicked() {
                self.exec("guide.add", json!({ "axis": (["x", "y", "z"][form.axis]), "at": form.at }));
            }
        });
        self.guide_form = form;
        ui.horizontal(|ui| {
            if ui.add_enabled(guides.iter().any(|g| !g.hidden), egui::Button::new(t("Hide all"))).clicked() {
                self.exec("guide.hide_all", json!({}));
            }
            if ui.add_enabled(guides.iter().any(|g| g.hidden), egui::Button::new(t("Show all"))).clicked() {
                self.exec("guide.show_all", json!({}));
            }
        });
        ui.separator();
        if guides.is_empty() {
            self.guide_clear_ask = false;
            ui.weak(t("No guide lines yet: press Shift+G and click a part edge"));
            return;
        }
        let mut cmd = None;
        for (i, g) in guides.iter().enumerate() {
            ui.horizontal(|ui| {
                if crate::icons::button(ui, if g.hidden { crate::icons::Icon::EyeOff } else { crate::icons::Icon::Eye }, 18.0, if g.hidden { "Show" } else { "Hide: not drawn, nothing snaps to it" }, false).clicked() {
                    cmd = Some(("guide.set", json!({ "index": i, "hidden": !g.hidden })));
                }
                ui.label(["X", "Y", "Z"][g.axis]);
                let mut at = g.at;
                // Applied on release so that a drag is one undo step.
                let r = crate::expr::add(ui, &mut at, |d| d.speed(1.0).suffix(t(" mm")));
                if (r.drag_stopped() || (r.changed() && !r.dragged())) && at != g.at {
                    cmd = Some(("guide.set", json!({ "index": i, "at": at })));
                }
                if ui.small_button("×").on_hover_text(t("Remove the guide line")).clicked() {
                    cmd = Some(("guide.remove", json!({ "index": i })));
                }
            });
        }
        if let Some((c, p)) = cmd {
            self.exec(c, p);
        }
        ui.separator();
        if self.guide_clear_ask {
            ui.label(t(format!("Remove all {} guide lines?", guides.len())));
            ui.horizontal(|ui| {
                if ui.button(t("Remove all")).clicked() {
                    self.exec("guide.clear", json!({}));
                    self.guide_clear_ask = false;
                }
                if ui.button(t("Cancel")).clicked() {
                    self.guide_clear_ask = false;
                }
            });
        } else if ui.button(t("Remove all guide lines")).clicked() {
            self.guide_clear_ask = true;
        }
    }

    /// Toggle the "into opening" tool and show the front view, where it is clicked.
    pub(crate) fn toggle_fill(&mut self, plane: &'static str) {
        let fill = self.fill.take();
        self.leave_tools();
        self.fill = fill;
        if self.fill.as_ref().is_some_and(|f| f.plane == plane) {
            self.fill = None;
            return;
        }
        let material = match (&self.fill, self.session.as_ref().and_then(|s| s.project.materials.first())) {
            (Some(f), _) => f.material.clone(),
            (None, Some(m)) => m.name.clone(),
            (None, None) => return,
        };
        let prev = self.fill.take();
        self.fill = Some(FillTool {
            plane,
            material,
            gaps: prev.as_ref().map_or([0.0; 4], |f| f.gaps),
            mount: prev.as_ref().map_or("overlay", |f| f.mount),
            double: prev.as_ref().is_some_and(|f| f.double),
            heights: prev.map_or_else(|| "140 280 280".into(), |f| f.heights),
        });
        self.show_3d_front(false);
    }

    /// The panel tool on or off: the other tools step aside, the material is the last one used or the first one.
    pub(crate) fn toggle_draw(&mut self) {
        let on = self.drawing.is_none();
        self.leave_tools();
        let names: Vec<String> = self.session.as_ref().map_or(Vec::new(), |s| s.project.materials.iter().map(|m| m.name.clone()).collect());
        // The last material used, while the project still has it.
        let last = self.draw_material.clone().filter(|m| names.contains(m));
        self.drawing = if on { last.or_else(|| names.first().cloned()) } else { None };
        if self.drawing.is_some() {
            self.show_3d_front(true);
        }
    }

    /// The panel tool's form: the material (its thickness is the panel's).
    fn draw_params(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.session else { return };
        let names: Vec<String> = s.project.materials.iter().map(|m| m.name.clone()).collect();
        ui.strong(crate::i18n::t("Panel by two corners"));
        crate::editors::props(ui, "draw_params", |ui| {
            crate::editors::caption(ui, "Material");
            if let Some(Some(m)) = crate::editors::choose(ui, "draw_mat", self.drawing.as_deref(), &names, false) {
                self.drawing = Some(m);
            }
            ui.end_row();
        });
        ui.weak(crate::i18n::t("Click a corner, then the opposite one; corners of parts attract the mouse. Right click or Esc — cancel."));
    }

    /// The panel tool drew a rectangle: the panel is added, selected, and the tool is done.
    pub(crate) fn draw_at(&mut self, plane: &str, size: [f64; 2], position: [f64; 3]) {
        let Some(material) = self.drawing.take() else { return };
        self.draw_material = Some(material.clone());
        if let Some(id) = self.exec_ret("panel.add", json!({ "material": material, "plane": plane, "size": size, "position": position })).and_then(|v| v.get("id").and_then(Value::as_u64)) {
            self.select_object(id as u32);
        }
    }

    /// The 3D view, turned to look from the front unless it already does (or, with `flat`, looks from the front, left
    /// or top); "4 views" already have a front one.
    pub(crate) fn show_3d_front(&mut self, flat: bool) {
        self.show_pane(Pane::Model);
        let ok = if flat { self.viewport.flat() } else { self.viewport.front() };
        if !self.quad && !ok {
            self.viewport.set_view(0.0, 0.0);
        }
    }

    /// New module or panel with default dimensions; placed to the right of the modules and selected at once.
    pub(crate) fn add_object(&mut self, kind: &str) {
        let Some(s) = &self.session else { return };
        let project = &s.project;
        let Some(material) = project.materials.first().map(|m| m.name.clone()) else { return };
        let edge = project.edges.first().map(|e| e.name.clone());
        let floor: Vec<&design::Cabinet> = project.cabinets.iter().filter(|c| c.position[1] <= 0.0).collect();
        // To the right of everything already there (cabinets, panels, furniture) with a 50 mm gap, otherwise the new one lands on top.
        let right = self.free_x();
        let (cmd, args) = match kind {
            "cabinet" => ("cabinet.add", json!({ "width": 600, "height": 820, "depth": 560, "material": material, "plinth": 100, "edge": edge, "doors": 1, "position": [right, 0, 0] })),
            "wall" => {
                // 600 mm above the countertop (or floor units); without them, 1400 mm above the floor.
                let top = project.countertops.iter().map(|c| c.position[1] + project.material(&c.material).map_or(38.0, |m| m.thickness)).chain(floor.iter().map(|c| c.height)).fold(0.0, f64::max);
                let y = if top > 0.0 { top + 600.0 } else { 1400.0 };
                let x = project.cabinets.iter().filter(|c| c.position[1] > 0.0).map(|c| c.position[0] + c.width).fold(0.0, f64::max);
                ("cabinet.add", json!({ "name": "Wall", "width": 600, "height": 720, "depth": 300, "material": material, "plinth": 0, "edge": edge, "doors": 1, "position": [x, y, 0] }))
            }
            "corner" => ("corner.add", json!({ "width_x": 1000, "width_z": 1000, "height": 820, "depth": 560, "material": material, "plinth": 100, "doors": true, "edge": edge, "position": [right, 0, 0] })),
            "countertop" => {
                let x0 = floor.iter().map(|c| c.position[0]).fold(f64::MAX, f64::min).min(0.0);
                let x1 = floor.iter().map(|c| c.position[0] + c.width).fold(600.0, f64::max);
                let top = floor.iter().map(|c| c.height).fold(720.0, f64::max);
                let depth = floor.iter().map(|c| c.depth).fold(560.0, f64::max) + 20.0;
                ("countertop.add", json!({ "material": material, "length": x1 - x0, "depth": depth, "position": [x0, top, 0], "edge": edge }))
            }
            _ => {
                let (plane, a, b) = self.new_panel;
                ("panel.add", json!({ "material": material, "plane": plane, "size": [a, b], "position": [right, 0, 0] }))
            }
        };
        self.fill = None;
        self.modify = None;
        // A cabinet is set up in the "New cabinet" window first.
        if matches!(kind, "cabinet" | "wall") {
            self.new_cabinet = Some(NewCabinet { args, shelves: 1, preview: None });
            return;
        }
        if let Some(id) = self.exec_ret(cmd, args).and_then(|v| v.get("id").and_then(Value::as_u64)) {
            self.select_object(id as u32);
        }
    }

    /// The "New cabinet" window: sizes, plinth, doors, shelves and materials, then "Create".
    pub(crate) fn cabinet_window(&mut self, ctx: &egui::Context) {
        use crate::i18n::t;
        let Some(s) = &self.session else {
            self.new_cabinet = None;
            return;
        };
        let Some(nc) = &mut self.new_cabinet else { return };
        let project = &s.project;
        let names: Vec<String> = project.materials.iter().map(|m| m.name.clone()).collect();
        let edges: Vec<String> = project.edges.iter().map(|e| e.name.clone()).collect();
        let a = &mut nc.args;
        let num = |a: &Value, k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let (mut open, mut create) = (true, false);
        egui::Window::new(t("New cabinet")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
            crate::editors::props(ui, "new_cabinet", |ui| {
                for (key, label, min) in [("width", "Width", 100.0), ("height", "Height", 100.0), ("depth", "Depth", 100.0)] {
                    crate::editors::caption(ui, label);
                    if let Some(v) = crate::editors::mm(ui, num(a, key), min..=3000.0) {
                        a[key] = json!(v);
                    }
                    ui.end_row();
                }
                crate::editors::caption(ui, "Plinth");
                ui.horizontal(|ui| {
                    let (plinth, legs) = (num(a, "plinth"), a.get("legs").and_then(Value::as_bool).unwrap_or(false));
                    let mut kind = if plinth <= 0.0 { 0 } else if legs { 2 } else { 1 };
                    for (k, label) in [(0, "none"), (1, "board"), (2, "legs")] {
                        ui.selectable_value(&mut kind, k, t(label));
                    }
                    a["legs"] = json!(kind == 2);
                    if kind == 0 {
                        a["plinth"] = json!(0);
                    } else {
                        let h = if plinth > 0.0 { plinth } else { 100.0 };
                        a["plinth"] = json!(crate::editors::mm(ui, h, 10.0..=300.0).unwrap_or(h));
                    }
                });
                ui.end_row();
                crate::editors::caption(ui, "Doors");
                let mut doors = a.get("doors").and_then(Value::as_u64).unwrap_or(0);
                ui.add(egui::DragValue::new(&mut doors).range(0..=8));
                a["doors"] = json!(doors);
                ui.end_row();
                crate::editors::caption(ui, "Shelves");
                // As many as fit with at least 50 mm between them.
                let most = ((shelf_space(project, a) - 50.0) / (thickness(project, a) + 50.0)).floor().max(0.0) as u32;
                nc.shelves = nc.shelves.min(most);
                ui.add(egui::DragValue::new(&mut nc.shelves).range(0..=most));
                ui.end_row();
                for (key, label, list, none) in [("material", "Material", &names, false), ("door_material", "Door material", &names, true), ("back", "Back panel", &names, true), ("edge", "Edge banding", &edges, true)] {
                    crate::editors::caption(ui, label);
                    let value = a.get(key).and_then(Value::as_str).map(str::to_owned);
                    if let Some(v) = crate::editors::choose(ui, ("new_cab", key), value.as_deref(), list, none) {
                        a[key] = json!(v);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            create = ui.button(t("Create")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            ui.separator();
            // The cabinet as it would be built, rebuilt only when a parameter or a material changes.
            let built = with_shelves(project, a.clone(), nc.shelves);
            let key = json!([built, project.materials]);
            if nc.preview.as_ref().is_none_or(|(k, _)| *k != key) {
                nc.preview = Some((key, preview_parts(project, built)));
            }
            match &nc.preview {
                Some((_, Ok(parts))) => draw_preview(ui, parts),
                Some((_, Err(e))) => {
                    ui.add_sized([220.0, 280.0], egui::Label::new(egui::RichText::new(t(e)).weak()).wrap());
                }
                None => {}
            }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        if create {
            let (args, shelves) = (nc.args.clone(), nc.shelves);
            self.new_cabinet = None;
            self.create_cabinet(args, shelves);
        } else if !open {
            self.new_cabinet = None;
        }
    }

    /// Adds the cabinet from the "New cabinet" window with `shelves` shelves spaced evenly inside it — one undo step,
    /// all or nothing — and selects it. A floor cabinet goes to the right of what is there now.
    fn create_cabinet(&mut self, args: Value, shelves: u32) {
        let Some(s) = &self.session else { return };
        let mut args = with_shelves(&s.project, args, shelves);
        if args.get("position").and_then(|p| p.get(1)).and_then(Value::as_f64).unwrap_or(0.0) <= 0.0 {
            args["position"][0] = json!(self.free_x());
        }
        if let Some(id) = self.exec_ret("cabinet.add", args).and_then(|v| v.get("id").and_then(Value::as_u64)) {
            self.select_object(id as u32);
        }
    }

    /// X from which a new object won't overlap existing ones: right edge of all parts and furniture + 50 mm.
    pub(crate) fn free_x(&self) -> f64 {
        let parts = self.parts.as_ref().map(|p| p.iter().map(|p| p.origin[0] + p.size[0]).fold(f64::MIN, f64::max)).unwrap_or(f64::MIN);
        let furniture = self.session.as_ref().map_or(f64::MIN, |s| design::furniture(&s.project).iter().map(|(f, fr)| (0..8).map(|c| fr.apply([if c & 1 == 0 { f.lo[0] } else { f.hi[0] }, if c & 2 == 0 { f.lo[1] } else { f.hi[1] }, if c & 4 == 0 { f.lo[2] } else { f.hi[2] }])[0]).fold(f64::MIN, f64::max)).fold(f64::MIN, f64::max));
        let right = parts.max(furniture);
        if right == f64::MIN { 0.0 } else { (right + 50.0).round() }
    }

    /// Select an object by number: its first part.
    pub(crate) fn select_object(&mut self, id: u32) {
        let Ok(parts) = &self.parts else { return };
        if let Some(i) = parts.iter().position(|p| p.owner == id || p.id == id) {
            self.selection.clear();
            self.furniture_sel = None;
            self.select(Some(i));
        }
    }

    /// "Into opening" parameters: material, gaps or front type.
    fn fill_params(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.session else { return };
        let names: Vec<String> = s.project.materials.iter().map(|m| m.name.clone()).collect();
        let Some(t) = &mut self.fill else { return };
        let title = match t.plane {
            "horizontal" => "Shelf into an opening",
            "vertical" => "Partition into an opening",
            "front" => "Front panel into an opening",
            "door" => "Door into an opening",
            _ => "Drawers into an opening",
        };
        ui.strong(crate::i18n::t(title));
        crate::editors::props(ui, "fill_params", |ui| {
            crate::editors::caption(ui, "Material");
            if let Some(Some(m)) = crate::editors::choose(ui, "fill_mat", Some(&t.material), &names, false) {
                t.material = m;
            }
            ui.end_row();
            if matches!(t.plane, "door" | "drawers") {
                crate::editors::caption(ui, "Mounting");
                ui.horizontal_wrapped(|ui| {
                    for (m, label) in [("overlay", "overlay"), ("half", "half overlay"), ("inset", "inset")] {
                        ui.selectable_value(&mut t.mount, m, crate::i18n::t(label));
                    }
                });
                ui.end_row();
                if t.plane == "door" {
                    crate::editors::caption(ui, "Leaves");
                    ui.checkbox(&mut t.double, crate::i18n::t("double"));
                } else {
                    crate::editors::caption(ui, "Fronts, mm");
                    ui.add(egui::TextEdit::singleline(&mut t.heights).desired_width(120.0)).on_hover_text(crate::i18n::t("Front heights from the bottom up, separated by spaces; 0 or “auto” — the auto fronts share the rest of the opening"));
                }
                ui.end_row();
                return;
            }
            let labels = match t.plane {
                "horizontal" => ["Gap left", "Gap right", "Gap back", "Gap front"],
                "vertical" => ["Gap back", "Gap front", "Gap bottom", "Gap top"],
                _ => ["Gap left", "Gap right", "Gap bottom", "Gap top"],
            };
            for (g, l) in t.gaps.iter_mut().zip(labels) {
                crate::editors::caption(ui, l);
                crate::expr::add(ui, g, |d| d.range(-100.0..=500.0).suffix(crate::i18n::t(" mm")));
                ui.end_row();
            }
        });
    }

    /// Parameters for move, copy, rotate, mirror and the "Apply" button (or Enter).
    fn modify_params(&mut self, ui: &mut egui::Ui) {
        let Some(m) = self.modify else { return };
        ui.strong(crate::i18n::t(m.title()));
        let ids = self.targets();
        if ids.is_empty() {
            ui.weak(crate::i18n::t("Select parts by clicking, then “Apply”."));
            return;
        }
        let Some((lo, hi)) = self.selection_bounds() else { return };
        let center: [f64; 3] = std::array::from_fn(|k| ((lo[k] + hi[k]) / 2.0).round());
        let (d, axis, angle, count) = &mut self.actions;
        crate::editors::props(ui, "modify_params", |ui| {
            match m {
                Modify::Move | Modify::Copy => {
                    for (k, l) in ["dX", "dY", "dZ"].iter().enumerate() {
                        crate::editors::caption(ui, l);
                        crate::expr::add(ui, &mut d[k], |d| d.speed(1.0).suffix(crate::i18n::t(" mm")));
                        ui.end_row();
                    }
                    if m == Modify::Copy {
                        crate::editors::caption(ui, "Copies");
                        crate::expr::add(ui, count, |d| d.range(1..=100));
                        ui.end_row();
                    }
                }
                Modify::Rotate | Modify::Mirror | Modify::MirrorCopy => {
                    crate::editors::caption(ui, if m == Modify::Rotate { "Axis" } else { "Across axis" });
                    ui.horizontal(|ui| {
                        for a in ['x', 'y', 'z'] {
                            ui.selectable_value(axis, a, a.to_ascii_uppercase().to_string());
                        }
                    });
                    ui.end_row();
                    if m == Modify::Rotate {
                        crate::editors::caption(ui, "Angle");
                        crate::expr::add(ui, angle, |d| d.range(-360.0..=360.0).suffix("°"));
                        ui.end_row();
                    }
                }
            }
        });
        let k = match *axis {
            'x' => 0,
            'y' => 1,
            _ => 2,
        };
        let apply = ui.button(crate::i18n::t("Apply (Enter)")).clicked() || (!ui.ctx().text_edit_focused() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if !apply {
            return;
        }
        let (cmd, args) = match m {
            Modify::Move => ("object.move", json!({ "ids": ids, "d": *d })),
            Modify::Copy => ("object.copy", json!({ "ids": ids, "d": *d, "count": *count })),
            Modify::Rotate => ("object.rotate", json!({ "ids": ids, "axis": axis.to_string(), "angle": *angle, "center": center })),
            Modify::Mirror => ("object.mirror", json!({ "ids": ids, "axis": axis.to_string(), "at": center[k] })),
            Modify::MirrorCopy => ("object.mirror", json!({ "ids": ids, "axis": axis.to_string(), "at": hi[k], "copy": true })),
        };
        self.exec(cmd, args);
    }

    /// Fasteners: type from the catalog, a description and "Place on selection".
    /// A cabinet or corner module gets fasteners as a whole (all joints), individual panels on their own joints.
    fn fastener_params(&mut self, ui: &mut egui::Ui) {
        let Some(s) = &self.session else { return };
        let project = s.project.clone();
        ui.strong(crate::i18n::t("Fasteners"));
        let names = crate::editors::fastener_names(&project);
        let mut cmds_def: Option<dowel::fasteners::Def> = None;
        crate::editors::props(ui, "fastener_params", |ui| {
            crate::editors::caption(ui, "Type");
            if let Some(Some(v)) = crate::editors::choose(ui, "fast_tool_kind", Some(&self.fastener_kind), &names, false) {
                self.fastener_kind = v;
            }
            ui.end_row();
            crate::editors::caption(ui, "Cam cup");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.fastener_outside, false, crate::i18n::t("inside"));
                ui.selectable_value(&mut self.fastener_outside, true, crate::i18n::t("outside"));
            })
            .response
            .on_hover_text(crate::i18n::t("Which face gets the ⌀15 cup: inside the carcass (top of the bottom, underside of the top) or outside. For free panels; “Apply” also changes fasteners already there"));
            ui.end_row();
            // The chosen catalogue entry: the 32 mm system and spare holes (shelf supports); a change rewrites the entry in the project.
            if let Ok(def) = project.def(&self.fastener_kind) {
                let mut changed = def.clone();
                crate::editors::caption(ui, "32 mm system").on_hover_text(crate::i18n::t("Spacing between points is a multiple of 32 mm and the points are centred on the joint, as drilling heads need"));
                let mut on = def.grid > 0.0;
                if ui.checkbox(&mut on, "").changed() {
                    changed.grid = if on { dowel::fasteners::GRID } else { 0.0 };
                }
                ui.end_row();
                // Spare holes make sense for a fastener drilled into the upright only (a shelf support).
                let single = def.holes.len() == 1 && def.holes[0].panel == 'a';
                if changed.grid > 0.0 && single {
                    crate::editors::caption(ui, "Spare holes").on_hover_text(crate::i18n::t("Extra holes 32 mm apart under and over each shelf support, so the shelf can be moved"));
                    ui.horizontal(|ui| {
                        for k in 0..2 {
                            let mut n = changed.rows[k];
                            let r = crate::expr::add(ui, &mut n, |d| d.range(0..=10).fixed_decimals(0).prefix(crate::i18n::t(if k == 0 { "below " } else { "above " })));
                            if (r.drag_stopped() || (r.changed() && !r.dragged())) && n != def.rows[k] {
                                changed.rows[k] = n;
                            }
                        }
                    });
                    ui.end_row();
                }
                crate::editors::caption(ui, "Price per piece");
                if def.items.is_empty() {
                    let mut price = changed.price;
                    let r = crate::expr::add(ui, &mut price, |d| d.range(0.0..=1e6).speed(0.1));
                    if (r.drag_stopped() || (r.changed() && !r.dragged())) && price != def.price {
                        changed.price = price;
                    }
                } else {
                    // A composite fastener is bought as its parts: the estimate prices those.
                    ui.weak(crate::i18n::t("by its parts"));
                }
                ui.end_row();
                if changed != def {
                    cmds_def = Some(changed);
                }
            }
        });
        if let Some(d) = cmds_def.take() {
            self.exec("fastener.def", serde_json::to_value(d).unwrap_or_default());
        }
        if ui.button(crate::i18n::t("Scheme editor…")).on_hover_text(crate::i18n::t("Create, edit, duplicate and delete fastener schemes")).clicked() {
            self.open_fastener_editor(&project);
        }
        ui.weak(crate::i18n::t("Select a cabinet (click any of its parts) or several free panels (Ctrl+click) and press “Apply”. Holes with coordinates appear on both parts of every joint."));
        let ids = self.targets();
        let go = ui.add_enabled(!ids.is_empty(), egui::Button::new(crate::i18n::t("Apply to selection"))).clicked();
        if !go {
            return;
        }
        let kind = self.fastener_kind.clone();
        let mut panels = Vec::new();
        let mut modules = 0;
        for id in ids {
            if project.cabinets.iter().any(|c| c.id == id) {
                self.exec("cabinet.set", json!({ "id": id, "fastener": kind }));
                modules += 1;
            } else if project.corners.iter().any(|c| c.id == id) {
                self.exec("corner.set", json!({ "id": id, "fastener": kind }));
                modules += 1;
            } else {
                // Panel or block: all individual panels inside.
                let Ok(parts) = &self.parts else { continue };
                panels.extend(parts.iter().filter(|p| p.id != 0 && (p.id == id || p.owner == id)).map(|p| p.id));
            }
        }
        panels.sort_unstable();
        panels.dedup();
        let mut joints = 0;
        if panels.len() >= 2
            && let Some(r) = self.exec_ret("fastener.auto", json!({ "kind": kind, "ids": panels, "outside": self.fastener_outside }))
        {
            joints = r.get("ids").and_then(Value::as_array).map_or(0, Vec::len);
        }
        // Fasteners already placed between the selected panels go to the chosen side.
        let stale: Vec<u32> = self.session.as_ref().map_or(Vec::new(), |s| {
            s.project.fasteners.iter().filter(|f| panels.contains(&f.a) && panels.contains(&f.b) && f.outside != self.fastener_outside).map(|f| f.id).collect()
        });
        for id in stale {
            self.exec("fastener.set", json!({ "id": id, "outside": self.fastener_outside }));
        }
        self.status = crate::i18n::t(format!("“{kind}” fasteners: cabinets {modules}, panel joints {joints}"));
        if modules == 0 && joints == 0 && self.error.is_none() {
            self.error = Some(crate::i18n::t("No joints found: panels must touch — the edge of one on the face of the other."));
        }
    }

    /// Status bar hint: what to do next.
    pub(crate) fn hint(&self) -> String {
        if self.grab.is_some() {
            return "Move: the mouse, or X, Y, Z for an axis and a number; a click or Enter puts it down, Esc cancels".into();
        }
        if self.guiding.is_some() {
            return "Guide lines: click in the front view — a vertical line, with Shift — a horizontal one; drag a line to move it. A Z line — by number on the left. Esc exits.".into();
        }
        if self.fastening {
            return "Fasteners: select a cabinet or panels (Ctrl for several) and press “Apply to selection”. Esc exits.".into();
        }
        if let Some(t) = &self.fill {
            let what = match t.plane {
                "horizontal" => "a shelf",
                "vertical" => "a partition",
                "front" => "a front panel",
                "door" => "a door",
                _ => "drawers",
            };
            return format!("Click inside an opening in the front view to place {what}. Esc exits the tool.");
        }
        if let Some(m) = self.modify {
            return if self.targets().is_empty() {
                format!("{}: select parts by clicking (Ctrl for several). Esc exits.", m.title())
            } else {
                format!("{}: set the parameters on the left and press “Apply” or Enter. Esc exits.", m.title())
            };
        }
        match &self.session {
            None => "The Bazis model is read-only. The lock at the top makes it editable.".into(),
            Some(s) if s.project.materials.is_empty() => "Start with a material: “Project” panel → “Materials”.".into(),
            Some(_) if self.selection.is_empty() && self.furniture_sel.is_none() => {
                "Pick a tool on the left or click a part. In 3D: left drag rotates, right drag pans, wheel zooms.".into()
            }
            Some(_) => "Drag the selected part with the mouse to move it along an axis. Properties are on the right. Del deletes, right click opens the menu, Esc clears the selection.".into(),
        }
    }
}

/// The "New cabinet" window: the `cabinet.add` parameters being set up and how many shelves to put in.
pub(crate) struct NewCabinet {
    pub args: Value,
    pub shelves: u32,
    /// The preview's parts (or why there are none) and what they were built from.
    pub preview: Option<(Value, Result<Vec<design::Part>, String>)>,
}

/// `cabinet.add` arguments with `shelves` shelves spaced evenly inside (heights from the inner bottom, equal gaps).
fn with_shelves(p: &design::Project, mut args: Value, shelves: u32) -> Value {
    let (space, t) = (shelf_space(p, &args), thickness(p, &args));
    let gap = (space - f64::from(shelves) * t) / f64::from(shelves + 1);
    args["shelves"] = json!((1..=shelves).map(|i| json!({ "section": 0, "height": (gap * f64::from(i) + t * f64::from(i - 1)).round() })).collect::<Vec<_>>());
    args
}

/// The parts of the cabinet `args` would add, built in an empty project with the same materials and edge bandings.
fn preview_parts(p: &design::Project, mut args: Value) -> Result<Vec<design::Part>, String> {
    let mut scratch = design::Project::new("preview");
    (scratch.materials, scratch.edges) = (p.materials.clone(), p.edges.clone());
    args["position"] = json!([0, 0, 0]);
    let mut s = design::Session::new(scratch);
    s.execute("cabinet.add", &args)?;
    dowel::job::parts(&dowel::job::Job::from_project(s.project))
}

/// A front view of `parts`, fitted into a box beside the form: the back ones first, fronts see-through over them.
fn draw_preview(ui: &mut egui::Ui, parts: &[design::Part]) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(220.0, 280.0), egui::Sense::hover());
    let lo = |k: usize| parts.iter().map(|p| p.origin[k]).fold(f64::MAX, f64::min);
    let hi = |k: usize| parts.iter().map(|p| p.origin[k] + p.size[k]).fold(f64::MIN, f64::max);
    // From the floor: a cabinet on legs stands above it.
    let (x0, x1, y0, y1) = (lo(0), hi(0), lo(1).min(0.0), hi(1));
    if parts.is_empty() || x1 <= x0 || y1 <= y0 {
        return;
    }
    let area = rect.shrink2(egui::vec2(30.0, 20.0));
    let k = (f64::from(area.width()) / (x1 - x0)).min(f64::from(area.height()) / (y1 - y0));
    let base = egui::pos2(area.center().x - ((x1 - x0) * k / 2.0) as f32, area.bottom());
    let at = |x: f64, y: f64| base + egui::vec2(((x - x0) * k) as f32, -((y - y0) * k) as f32);
    let mut order: Vec<&design::Part> = parts.iter().collect();
    order.sort_by(|a, b| (a.origin[2] + a.size[2]).total_cmp(&(b.origin[2] + b.size[2])));
    let painter = ui.painter_at(rect);
    for p in order {
        let r = egui::Rect::from_two_pos(at(p.origin[0], p.origin[1]), at(p.origin[0] + p.size[0], p.origin[1] + p.size[1]));
        let front = matches!(p.kind, design::Kind::Door | design::Kind::Drawer);
        let fill = if front { Color32::from_rgba_unmultiplied(0xad, 0xcb, 0xe8, 110) } else { Color32::from_rgb(0xed, 0xdc, 0xbf) };
        painter.rect(r, 0.0, fill, egui::Stroke::new(1.0, Color32::from_rgb(0x55, 0x4a, 0x3c)), egui::StrokeKind::Inside);
    }
    let font = egui::FontId::proportional(12.0);
    let dim = ui.visuals().weak_text_color();
    painter.text(egui::pos2(base.x + ((x1 - x0) * k / 2.0) as f32, area.top() - 4.0), egui::Align2::CENTER_BOTTOM, crate::num(x1 - x0), font.clone(), dim);
    painter.text(egui::pos2(base.x - 2.0, area.center().y), egui::Align2::RIGHT_CENTER, crate::num(y1 - y0), font, dim);
}

/// Board thickness of the cabinet being set up (its material), mm.
fn thickness(p: &design::Project, args: &Value) -> f64 {
    args.get("material").and_then(Value::as_str).and_then(|m| p.material(m).ok()).map_or(16.0, |m| m.thickness)
}

/// Height inside the cabinet being set up, between the bottom and the top, mm.
fn shelf_space(p: &design::Project, args: &Value) -> f64 {
    let get = |k: &str| args.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    get("height") - get("plinth") - 2.0 * thickness(p, args)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The preview is built with the project's materials; a cabinet that cannot be built says why.
    #[test]
    fn cabinet_preview_parts() {
        let mut s = design::Session::new(design::Project::new("Preview"));
        s.execute("material.add", &json!({ "name": "Board", "thickness": 18 })).unwrap();
        let args = json!({ "width": 600, "height": 720, "depth": 500, "material": "Board", "position": [900, 0, 0] });
        let parts = preview_parts(&s.project, with_shelves(&s.project, args.clone(), 2)).unwrap();
        assert!(parts.iter().any(|p| p.size[0] == 18.0) && parts.iter().all(|p| p.origin[0] < 600.0));
        assert!(s.project.cabinets.is_empty(), "the project itself is not touched");
        let mut bad = args;
        bad["material"] = json!("Nothing");
        assert!(preview_parts(&s.project, bad).is_err());
    }
}

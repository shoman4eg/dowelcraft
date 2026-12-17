use dowel::design::Project;
use dowel::fasteners::{Def, HoleDef};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::json;

use crate::App;
use crate::i18n::t;

const PREVIEW_THICKNESS: f64 = 16.0;

#[derive(Clone)]
enum Pending {
    Select(String),
    New,
    Close,
}

#[derive(Clone)]
enum Action {
    Select(String),
    New,
    Duplicate,
    Save,
    Delete,
    Close,
}

pub(crate) struct FastenerEditor {
    original: Option<String>,
    draft: Def,
    saved: Def,
    selected_hole: usize,
    search: String,
    error: Option<String>,
    pending: Option<Pending>,
    confirm_delete: bool,
    maximized: bool,
    normal_rect: Option<Rect>,
    restore_rect: Option<Rect>,
}

impl FastenerEditor {
    pub(crate) fn new_blank() -> Self {
        let draft = blank_def();
        Self { original: None, saved: draft.clone(), draft, selected_hole: 0, search: String::new(), error: None, pending: None, confirm_delete: false, maximized: false, normal_rect: None, restore_rect: None }
    }

    pub(crate) fn from_def(def: Def) -> Self {
        let original = Some(display_name(&def.name));
        Self { original, saved: def.clone(), draft: def, selected_hole: 0, search: String::new(), error: None, pending: None, confirm_delete: false, maximized: false, normal_rect: None, restore_rect: None }
    }

    fn dirty(&self) -> bool {
        self.draft != self.saved
    }

    fn select(&mut self, def: Def) {
        let search = self.search.clone();
        let maximized = self.maximized;
        let normal_rect = self.normal_rect;
        *self = Self::from_def(def);
        self.search = search;
        self.maximized = maximized;
        self.normal_rect = normal_rect;
    }

    fn blank(&mut self) {
        let search = self.search.clone();
        let maximized = self.maximized;
        let normal_rect = self.normal_rect;
        *self = Self::new_blank();
        self.search = search;
        self.maximized = maximized;
        self.normal_rect = normal_rect;
    }

    fn duplicate(&mut self) {
        let mut copy = self.draft.clone();
        copy.name = t(format!("{} copy", display_name(&copy.name)));
        self.original = None;
        self.saved = blank_def();
        self.draft = copy;
        self.selected_hole = self.selected_hole.min(self.draft.holes.len().saturating_sub(1));
        self.error = None;
        self.pending = None;
        self.confirm_delete = false;
    }
}

impl App {
    pub(crate) fn fastener_editor_window(&mut self, ctx: &egui::Context) {
        let Some(project) = self.session.as_ref().map(|s| s.project.clone()) else {
            self.fastener_editor = None;
            return;
        };
        let Some(mut editor) = self.fastener_editor.take() else { return };
        let catalog = project.defs();
        let mut open = true;
        let mut action = None;
        let mut discard_confirmed = false;
        let mut toggle_maximize = false;
        let screen = ctx.viewport_rect();
        let restore_rect = editor.restore_rect.take();
        let mut window = egui::Window::new(t("Fastener schemes"))
            .id(egui::Id::new("fastener_editor"))
            .open(&mut open)
            .collapsible(false)
            .default_pos([220.0, 70.0])
            .constrain(false)
            .vscroll(true);
        if editor.maximized {
            window = window.current_pos(screen.min).resizable(false).fixed_size(screen.size());
        } else if let Some(rect) = restore_rect {
            window = window.current_pos(rect.min).resizable(false).fixed_size(rect.size());
        } else {
            window = window.resizable(true).default_size([940.0, 700.0]).min_size([640.0, 480.0]);
        }
        let window_response = window
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(190.0);
                        ui.strong(t("Catalogue"));
                        ui.add(egui::TextEdit::singleline(&mut editor.search).hint_text(t("Search schemes")).desired_width(180.0));
                        ui.add_space(6.0);
                        let query = editor.search.to_lowercase();
                        for def in &catalog {
                            let name = display_name(&def.name);
                            if !query.is_empty() && !t(&name).to_lowercase().contains(&query) && !name.to_lowercase().contains(&query) {
                                continue;
                            }
                            let selected = editor.original.as_deref() == Some(name.as_str());
                            if ui.selectable_label(selected, t(&name)).clicked() {
                                action = Some(Action::Select(name));
                            }
                        }
                        ui.add_space(6.0);
                        if ui.button(t("+ New scheme")).clicked() {
                            action = Some(Action::New);
                        }
                        if ui.button(t("Duplicate current")).clicked() {
                            action = Some(Action::Duplicate);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.heading(t("Fastener scheme"));
                            if editor.dirty() {
                                ui.colored_label(Color32::from_rgb(240, 180, 70), t("Unsaved changes"));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let label = if editor.maximized { "Restore window size" } else { "Maximize window" };
                                if ui.button(t(label)).on_hover_text(t("You can also drag the bottom-right corner to resize the window")).clicked() {
                                    toggle_maximize = true;
                                }
                            });
                        });
                        scheme_form(ui, &project, &catalog, &mut editor);
                    });
                });
                if let Some(error) = &editor.error {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(230, 90, 80), error);
                }
                if editor.confirm_delete {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        let built_in = editor.original.as_deref().is_some_and(is_built_in);
                        ui.label(t(if built_in { "Restore the built-in scheme to its default values?" } else { "Delete this scheme from the project catalogue?" }));
                        if ui.button(t(if built_in { "Restore default" } else { "Delete scheme" })).clicked() {
                            action = Some(Action::Delete);
                        }
                        if ui.button(t("Keep scheme")).clicked() {
                            editor.confirm_delete = false;
                        }
                    });
                }
                if let Some(pending) = editor.pending.clone() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(Color32::from_rgb(240, 180, 70), t("Discard unsaved changes?"));
                        if ui.button(t("Discard changes")).clicked() {
                            discard_confirmed = true;
                            editor.pending = None;
                            match pending {
                                Pending::Select(name) => action = Some(Action::Select(name)),
                                Pending::New => action = Some(Action::New),
                                Pending::Close => action = Some(Action::Close),
                            }
                        }
                        if ui.button(t("Keep editing")).clicked() {
                            editor.pending = None;
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let validation = validate(&editor.draft).err();
                    let save = ui.add_enabled(editor.dirty() && validation.is_none(), egui::Button::new(t("Save scheme"))).on_hover_text(t("Save to this project (Ctrl+Z undoes the change)"));
                    if save.clicked() {
                        action = Some(Action::Save);
                    }
                    if let Some(error) = validation {
                        ui.weak(error);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("Close")).clicked() {
                            action = Some(Action::Close);
                        }
                    });
                });
            });
        if !editor.maximized
            && let Some(response) = &window_response
        {
            editor.normal_rect = Some(response.response.rect);
        }
        if toggle_maximize {
            editor.maximized = !editor.maximized;
            if !editor.maximized {
                editor.restore_rect = editor.normal_rect;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(Action::Close);
        }
        if !open {
            action = Some(Action::Close);
        }
        match action {
            Some(Action::Select(name)) if editor.dirty() && !discard_confirmed => editor.pending = Some(Pending::Select(name)),
            Some(Action::New) if editor.dirty() && !discard_confirmed => editor.pending = Some(Pending::New),
            Some(Action::Close) if editor.dirty() && !discard_confirmed => editor.pending = Some(Pending::Close),
            Some(Action::Select(name)) => {
                if let Some(def) = catalog.into_iter().find(|d| display_name(&d.name) == name) {
                    editor.select(def);
                    self.fastener_kind = name;
                }
            }
            Some(Action::New) => editor.blank(),
            Some(Action::Duplicate) => editor.duplicate(),
            Some(Action::Close) => return,
            Some(Action::Save) => {
                let name = display_name(&editor.draft.name);
                if editor.original.is_none() && catalog.iter().any(|d| display_name(&d.name) == name) {
                    editor.error = Some(t("A scheme with this name already exists"));
                    self.fastener_editor = Some(editor);
                    return;
                }
                let mut value = serde_json::to_value(&editor.draft).unwrap_or_default();
                if let Some(original) = editor.original.as_ref().filter(|original| *original != &name) {
                    value["rename_from"] = json!(original);
                }
                match self.exec_ret("fastener.def", value) {
                    Some(_) => {
                        editor.original = Some(name.clone());
                        editor.saved = editor.draft.clone();
                        editor.error = None;
                        self.fastener_kind = name;
                        self.status = t("Fastener scheme saved");
                    }
                    None => editor.error = self.error.clone().or_else(|| Some(t("The scheme was not saved"))),
                }
            }
            Some(Action::Delete) => {
                if let Some(name) = editor.original.clone() {
                    match self.exec_ret("fastener.def_remove", json!({"name": name})) {
                        Some(result) => {
                            editor.confirm_delete = false;
                            editor.error = None;
                            let defs = self.session.as_ref().map(|s| s.project.defs()).unwrap_or_default();
                            if result.get("restored").is_some() {
                                if let Some(def) = defs.into_iter().find(|d| display_name(&d.name) == name) {
                                    editor.select(def);
                                }
                            } else if let Some(def) = defs.into_iter().next() {
                                let next = display_name(&def.name);
                                editor.select(def);
                                self.fastener_kind = next;
                            } else {
                                editor.blank();
                            }
                        }
                        None => {
                            editor.confirm_delete = false;
                            editor.error = self.error.clone();
                        }
                    }
                }
            }
            None => {}
        }
        self.fastener_editor = Some(editor);
    }
}

fn blank_def() -> Def {
    Def {
        name: String::new(),
        holes: vec![blank_hole()],
        offset: 50.0,
        step: 500.0,
        min: 2,
        max: 20,
        items: Vec::new(),
        grid: 0.0,
        rows: [0, 0],
        price: 0.0,
    }
}

fn blank_hole() -> HoleDef {
    HoleDef { panel: 'b', at: [0.0; 3], at_t: [0.0; 3], at_tb: [0.0; 3], dir: [1.0, 0.0, 0.0], diameter: 8.0, depth: 20.0, depth_t: 0.0, inward: false }
}

fn display_name(name: &str) -> String {
    name.split('\r').next().unwrap_or(name).to_string()
}

fn article(name: &str) -> String {
    name.split_once('\r').map(|(_, article)| article.to_string()).unwrap_or_default()
}

fn is_built_in(name: &str) -> bool {
    dowel::fasteners::library().iter().any(|d| display_name(&d.name) == name)
}

fn usage_count(project: &Project, name: &str) -> usize {
    let direct = project.fasteners.iter().filter(|f| f.kind == name).count();
    let cabinets = project.cabinets.iter().filter(|c| c.fastener.as_deref() == Some(name)).count();
    let corners = project.corners.iter().filter(|c| c.fastener.as_deref() == Some(name)).count();
    let composite = project.defs().iter().filter(|d| d.items.iter().any(|(item, _)| item == name)).count();
    direct + cabinets + corners + composite
}

fn scheme_form(ui: &mut egui::Ui, project: &Project, catalog: &[Def], editor: &mut FastenerEditor) {
    let original = editor.original.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Scheme name"));
        let mut name = display_name(&editor.draft.name);
        if ui.add(egui::TextEdit::singleline(&mut name).desired_width(220.0).hint_text(t("e.g. Nail 2x30"))).changed() {
            editor.draft.name = if article(&editor.draft.name).is_empty() { name } else { format!("{name}\r{}", article(&editor.draft.name)) };
        }
        ui.label(t("Article"));
        let mut article = article(&editor.draft.name);
        if ui.add(egui::TextEdit::singleline(&mut article).desired_width(130.0)).changed() {
            editor.draft.name = if article.trim().is_empty() { display_name(&editor.draft.name) } else { format!("{}\r{}", display_name(&editor.draft.name), article.trim()) };
        }
    });
    ui.horizontal_wrapped(|ui| {
        if let Some(name) = &original {
            let built_in = is_built_in(name);
            ui.label(t(if built_in { "Built-in scheme" } else { "Custom scheme" }));
            let used = usage_count(project, name);
            ui.weak(t(format!("Used in the project: {used}")));
            let label = if built_in { "Restore default…" } else { "Delete scheme…" };
            if ui.add_enabled(used == 0 || built_in, egui::Button::new(t(label))).on_hover_text(t(if used > 0 && !built_in { "Replace this scheme in the model before deleting it" } else { "The operation can be undone" })).clicked() {
                editor.confirm_delete = true;
            }
        } else {
            ui.weak(t("New scheme — not saved yet"));
        }
    });
    ui.add_space(8.0);
    preview(ui, &editor.draft, editor.selected_hole);
    ui.add_space(8.0);
    egui::CollapsingHeader::new(t("Placement along the joint")).default_open(true).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            number(ui, t("End offset"), &mut editor.draft.offset, 0.0..=2000.0, " mm");
            number(ui, t("Max spacing"), &mut editor.draft.step, 1.0..=100000.0, " mm");
        });
        ui.horizontal_wrapped(|ui| {
            integer(ui, t("Min points"), &mut editor.draft.min, 1..=100);
            integer(ui, t("Max points"), &mut editor.draft.max, 1..=100);
            if editor.draft.min > editor.draft.max {
                editor.draft.max = editor.draft.min;
            }
            let mut grid = editor.draft.grid > 0.0;
            if ui.checkbox(&mut grid, t("32 mm grid")).changed() {
                editor.draft.grid = if grid { dowel::fasteners::GRID } else { 0.0 };
            }
        });
        let single_a = editor.draft.holes.len() == 1 && editor.draft.holes[0].panel == 'a';
        if editor.draft.grid > 0.0 && single_a {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Spare holes"));
                integer(ui, t("Below"), &mut editor.draft.rows[0], 0..=10);
                integer(ui, t("Above"), &mut editor.draft.rows[1], 0..=10);
            });
        } else {
            editor.draft.rows = [0, 0];
        }
    });
    ui.add_space(6.0);
    holes_form(ui, editor);
    ui.add_space(6.0);
    components_form(ui, catalog, editor);
}

fn holes_form(ui: &mut egui::Ui, editor: &mut FastenerEditor) {
    ui.strong(t("Holes at each point"));
    ui.weak(t("A — face panel; B — edge panel. Select a hole to edit it; the preview highlights it."));
    let mut remove = None;
    let mut swap = None;
    for (i, hole) in editor.draft.holes.iter().enumerate() {
        let selected = editor.selected_hole == i;
        let label = format!("{}  {}   ⌀{} × {}   {}", i + 1, hole.panel, short(hole.diameter), short(effective_depth(hole)), direction_label(&hole.dir));
        if ui.selectable_label(selected, label).clicked() {
            editor.selected_hole = i;
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(t("+ Add hole")).clicked() {
            editor.draft.holes.push(blank_hole());
            editor.selected_hole = editor.draft.holes.len() - 1;
        }
        if ui.button(t("Duplicate hole")).clicked()
            && let Some(hole) = editor.draft.holes.get(editor.selected_hole).cloned()
        {
            editor.draft.holes.insert(editor.selected_hole + 1, hole);
            editor.selected_hole += 1;
        }
        if ui.small_button("↑").on_hover_text(t("Move up")).clicked() && editor.selected_hole > 0 {
            swap = Some((editor.selected_hole, editor.selected_hole - 1));
            editor.selected_hole -= 1;
        }
        if ui.small_button("↓").on_hover_text(t("Move down")).clicked() && editor.selected_hole + 1 < editor.draft.holes.len() {
            swap = Some((editor.selected_hole, editor.selected_hole + 1));
            editor.selected_hole += 1;
        }
        if ui.button(t("Delete hole")).clicked() && editor.draft.holes.len() > 1 {
            remove = Some(editor.selected_hole);
        }
    });
    if let Some(i) = remove {
        editor.draft.holes.remove(i);
        editor.selected_hole = editor.selected_hole.min(editor.draft.holes.len() - 1);
    }
    if let Some((a, b)) = swap {
        editor.draft.holes.swap(a, b);
    }
    editor.selected_hole = editor.selected_hole.min(editor.draft.holes.len().saturating_sub(1));
    let Some(hole) = editor.draft.holes.get_mut(editor.selected_hole) else { return };
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Panel"));
        ui.radio_value(&mut hole.panel, 'a', t("A — face"));
        ui.radio_value(&mut hole.panel, 'b', t("B — edge"));
        direction_choice(ui, editor.selected_hole, hole);
    });
    ui.horizontal_wrapped(|ui| {
        number(ui, t("Diameter"), &mut hole.diameter, 0.5..=100.0, " mm");
        number(ui, t("Depth"), &mut hole.depth, 0.0..=500.0, " mm");
        let mut through = hole.panel == 'a' && (hole.depth_t - 1.0).abs() < 1e-6 && hole.depth == 0.0;
        if ui.add_enabled(hole.panel == 'a', egui::Checkbox::new(&mut through, t("Through panel A"))).changed() {
            if through {
                hole.depth = 0.0;
                hole.depth_t = 1.0;
                if hole.at_t == [0.0; 3] {
                    hole.at_t = [-1.0, 0.0, 0.0];
                }
            } else {
                hole.depth_t = 0.0;
                hole.depth = 10.0;
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Position X / Y / Z"));
        vector(ui, &mut hole.at, -2000.0..=2000.0);
    });
    ui.weak(t("X points into panel B, Y across its thickness, Z along the joint."));
    let advanced = hole.at_t != [0.0; 3] || hole.at_tb != [0.0; 3] || hole.depth_t != 0.0 || hole.inward;
    egui::CollapsingHeader::new(t("Thickness offsets and advanced options")).default_open(advanced).id_salt(("hole_advanced", editor.selected_hole)).show(ui, |ui| {
        ui.label(t("Position offset per thickness of A"));
        vector(ui, &mut hole.at_t, -2.0..=2.0);
        ui.label(t("Position offset per thickness of B"));
        vector(ui, &mut hole.at_tb, -2.0..=2.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Depth per thickness of A"));
            crate::expr::add(ui, &mut hole.depth_t, |d| d.range(-2.0..=2.0).speed(0.05));
        });
        ui.checkbox(&mut hole.inward, t("Cam cup towards the carcass"));
    });
}

fn components_form(ui: &mut egui::Ui, catalog: &[Def], editor: &mut FastenerEditor) {
    egui::CollapsingHeader::new(t("Purchase and price")).default_open(true).show(ui, |ui| {
        let own = display_name(&editor.draft.name);
        let names: Vec<String> = catalog.iter().map(|d| display_name(&d.name)).filter(|name| name != &own).collect();
        let mut remove = None;
        for (i, (name, count)) in editor.draft.items.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt(("fastener_component", i)).selected_text(t(name.as_str())).width(180.0).show_ui(ui, |ui| {
                    for candidate in &names {
                        ui.selectable_value(name, candidate.clone(), t(candidate));
                    }
                });
                integer(ui, t("pcs per point"), count, 1..=100);
                if ui.small_button("×").on_hover_text(t("Remove component")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            editor.draft.items.remove(i);
        }
        if ui.add_enabled(!names.is_empty(), egui::Button::new(t("+ Add purchased component"))).clicked() {
            editor.draft.items.push((names[0].clone(), 1));
        }
        if editor.draft.items.is_empty() {
            ui.horizontal_wrapped(|ui| {
                number(ui, t("Price per piece"), &mut editor.draft.price, 0.0..=1e6, "");
            });
        } else {
            editor.draft.price = 0.0;
            ui.weak(t("A composite scheme is priced by its components."));
        }
    });
}

fn number(ui: &mut egui::Ui, label: String, value: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        crate::expr::add(ui, value, |d| d.range(range).speed(1.0).suffix(t(suffix)));
    });
}

fn integer(ui: &mut egui::Ui, label: String, value: &mut usize, range: std::ops::RangeInclusive<i64>) {
    let (lo, hi) = (*range.start(), *range.end());
    ui.horizontal(|ui| {
        ui.label(label);
        let mut v = *value as i64;
        let response = crate::expr::add(ui, &mut v, |d| d.range(range).fixed_decimals(0));
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            *value = v.clamp(lo, hi) as usize;
        }
    });
}

fn vector(ui: &mut egui::Ui, value: &mut [f64; 3], range: std::ops::RangeInclusive<f64>) {
    for v in value {
        crate::expr::add(ui, v, |d| d.range(range.clone()).speed(0.5));
    }
}

fn direction_choice(ui: &mut egui::Ui, index: usize, hole: &mut HoleDef) {
    const DIRS: [([f64; 3], &str); 6] = [
        ([1.0, 0.0, 0.0], "+X"),
        ([-1.0, 0.0, 0.0], "−X"),
        ([0.0, 1.0, 0.0], "+Y"),
        ([0.0, -1.0, 0.0], "−Y"),
        ([0.0, 0.0, 1.0], "+Z"),
        ([0.0, 0.0, -1.0], "−Z"),
    ];
    let selected = dir_index(&hole.dir).unwrap_or(0);
    let mut choice = selected;
    egui::ComboBox::from_id_salt(("hole_direction", index)).selected_text(DIRS[selected].1).width(70.0).show_ui(ui, |ui| {
        for (i, (_, label)) in DIRS.iter().enumerate() {
            ui.selectable_value(&mut choice, i, *label);
        }
    });
    if choice != selected {
        hole.dir = DIRS[choice].0;
    }
}

fn dir_index(dir: &[f64; 3]) -> Option<usize> {
    const AXIS: [[f64; 3]; 6] = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    (0..6).find(|&i| (0..3).all(|k| (dir[k] - AXIS[i][k]).abs() < 1e-6))
}

fn direction_label(dir: &[f64; 3]) -> &'static str {
    ["+X", "−X", "+Y", "−Y", "+Z", "−Z"][dir_index(dir).unwrap_or(0)]
}

fn effective_at(hole: &HoleDef) -> [f64; 3] {
    std::array::from_fn(|k| hole.at[k] + PREVIEW_THICKNESS * hole.at_t[k] + PREVIEW_THICKNESS * hole.at_tb[k])
}

fn effective_depth(hole: &HoleDef) -> f64 {
    (hole.depth + PREVIEW_THICKNESS * hole.depth_t).max(0.0)
}

fn short(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 { format!("{}", value.round() as i64) } else { format!("{value:.1}") }
}

fn preview(ui: &mut egui::Ui, def: &Def, selected: usize) {
    let (width, height) = (ui.available_width().max(360.0), 190.0);
    let (response, painter) = ui.allocate_painter(Vec2::new(width, height), Sense::hover());
    let rect = response.rect.shrink(6.0);
    painter.rect_filled(rect, 4.0, Color32::from_rgb(25, 31, 39));
    let mut lo = [-55.0f64, -45.0f64];
    let mut hi = [90.0f64, 45.0f64];
    for hole in &def.holes {
        let at = effective_at(hole);
        let end = [at[0] + hole.dir[0] * effective_depth(hole), at[1] + hole.dir[1] * effective_depth(hole)];
        for p in [[at[0], at[1]], end] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - hole.diameter / 2.0 - 4.0);
                hi[k] = hi[k].max(p[k] + hole.diameter / 2.0 + 4.0);
            }
        }
    }
    let scale = ((rect.width() - 48.0) as f64 / (hi[0] - lo[0]).max(1.0)).min((rect.height() - 42.0) as f64 / (hi[1] - lo[1]).max(1.0)).clamp(0.4, 4.0);
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let to_screen = |x: f64, y: f64| Pos2::new(rect.center().x + ((x - center[0]) * scale) as f32, rect.center().y - ((y - center[1]) * scale) as f32);
    let a = Rect::from_min_max(to_screen(-PREVIEW_THICKNESS * 2.5, 40.0), to_screen(0.0, -40.0));
    let b = Rect::from_min_max(to_screen(0.0, PREVIEW_THICKNESS / 2.0), to_screen(80.0, -PREVIEW_THICKNESS / 2.0));
    painter.rect_filled(a, 2.0, Color32::from_rgb(74, 92, 112));
    painter.rect_stroke(a, 2.0, Stroke::new(1.0, Color32::from_rgb(145, 165, 185)), egui::StrokeKind::Inside);
    painter.rect_filled(b, 2.0, Color32::from_rgb(116, 99, 60));
    painter.rect_stroke(b, 2.0, Stroke::new(1.0, Color32::from_rgb(185, 165, 105)), egui::StrokeKind::Inside);
    let joint = to_screen(0.0, 0.0);
    painter.line_segment([Pos2::new(joint.x, rect.top() + 16.0), Pos2::new(joint.x, rect.bottom() - 16.0)], Stroke::new(1.0, Color32::from_rgb(230, 210, 90)));
    painter.text(Pos2::new(a.center().x, a.top() + 4.0), egui::Align2::CENTER_TOP, "A", egui::FontId::proportional(13.0), Color32::WHITE);
    painter.text(Pos2::new(b.right() - 5.0, b.top() + 3.0), egui::Align2::RIGHT_TOP, "B", egui::FontId::proportional(13.0), Color32::WHITE);
    for (i, hole) in def.holes.iter().enumerate() {
        let at = effective_at(hole);
        let depth = effective_depth(hole);
        let start = to_screen(at[0], at[1]);
        let end = to_screen(at[0] + hole.dir[0] * depth, at[1] + hole.dir[1] * depth);
        let selected = i == selected;
        let base = if hole.panel == 'a' { Color32::from_rgb(250, 190, 85) } else { Color32::from_rgb(120, 225, 155) };
        let color = if selected { Color32::WHITE } else { base };
        let radius = (hole.diameter * scale / 2.0).clamp(2.5, 12.0) as f32;
        if hole.dir[2].abs() > 0.5 {
            painter.circle_stroke(start, radius + 2.0, Stroke::new(if selected { 2.5 } else { 1.5 }, color));
            painter.line_segment([start + Vec2::new(-3.0, 0.0), start + Vec2::new(3.0, 0.0)], Stroke::new(1.0, color));
            painter.line_segment([start + Vec2::new(0.0, -3.0), start + Vec2::new(0.0, 3.0)], Stroke::new(1.0, color));
        } else {
            painter.line_segment([start, end], Stroke::new(if selected { 4.0 } else { 2.5 }, color));
            painter.circle_filled(start, 2.5, color);
        }
        painter.text(start + Vec2::new(5.0, -10.0), egui::Align2::LEFT_BOTTOM, format!("{}", i + 1), egui::FontId::proportional(11.0), color);
    }
    painter.text(rect.left_bottom() + Vec2::new(4.0, -3.0), egui::Align2::LEFT_BOTTOM, t("Section X/Y · preview for 16 mm panels · Z holes shown as circles"), egui::FontId::proportional(11.0), Color32::from_rgb(175, 185, 195));
}

fn validate(def: &Def) -> Result<(), String> {
    if display_name(&def.name).trim().is_empty() {
        return Err(t("Enter a scheme name"));
    }
    if def.holes.is_empty() {
        return Err(t("At least one hole is required"));
    }
    if !(def.step.is_finite() && def.step > 0.0 && def.offset.is_finite() && def.offset >= 0.0 && def.min >= 1 && def.max >= def.min) {
        return Err(t("Check the end offset, spacing and point limits"));
    }
    if !def.grid.is_finite() || def.grid < 0.0 || def.rows.iter().any(|&r| r > 10) || !def.price.is_finite() || def.price < 0.0 {
        return Err(t("Check the grid, spare holes and price"));
    }
    for (i, hole) in def.holes.iter().enumerate() {
        let finite = hole.at.iter().chain(&hole.at_t).chain(&hole.at_tb).chain(&hole.dir).all(|v| v.is_finite());
        let direction = hole.dir.iter().map(|v| v * v).sum::<f64>();
        if !matches!(hole.panel, 'a' | 'b') || !finite || !hole.diameter.is_finite() || hole.diameter <= 0.0 || !hole.depth.is_finite() || hole.depth < 0.0 || !hole.depth_t.is_finite() || (direction - 1.0).abs() > 1e-6 {
            return Err(t(format!("Check hole {}: panel, unit direction, diameter and depth", i + 1)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_validates_and_previews_effective_hole_geometry() {
        let mut def = blank_def();
        assert!(validate(&def).is_err());
        def.name = "Nail 2x30".into();
        assert!(validate(&def).is_ok());
        def.holes[0].dir = [2.0, 0.0, 0.0];
        assert!(validate(&def).is_err());
        def.holes[0].dir = [1.0, 0.0, 0.0];
        def.holes[0].diameter = 0.0;
        assert!(validate(&def).is_err());
        def.holes[0] = HoleDef { panel: 'a', at: [0.0; 3], at_t: [-1.0, 0.0, 0.0], at_tb: [0.0; 3], dir: [1.0, 0.0, 0.0], diameter: 2.0, depth: 0.0, depth_t: 1.0, inward: false };
        assert_eq!(effective_at(&def.holes[0]), [-16.0, 0.0, 0.0]);
        assert_eq!(effective_depth(&def.holes[0]), 16.0);
        assert_eq!(dir_index(&def.holes[0].dir), Some(0));
    }

    #[test]
    fn editor_tracks_dirty_state_and_duplicate_names() {
        let def = dowel::fasteners::library().remove(0);
        let mut editor = FastenerEditor::from_def(def);
        assert!(!editor.dirty());
        editor.draft.offset += 1.0;
        assert!(editor.dirty());
        editor.duplicate();
        assert!(editor.original.is_none());
        assert!(display_name(&editor.draft.name).contains("copy"));
        editor.blank();
        assert!(editor.original.is_none());
        assert!(!editor.dirty());
    }
}

//! Fastener scheme editor (Tools → Fasteners → "Scheme editor…"): catalogue, holes with a joint section preview,
//! spacing along the joint, price and purchased parts. Saves with `fastener.def`, deletes with `fastener.def_remove`.

use dowel::design::Project;
use dowel::fasteners::{Def, HoleDef};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::json;

use crate::App;
use crate::i18n::t;

/// Panel thickness the preview is drawn for, mm.
const PREVIEW_THICKNESS: f64 = 16.0;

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
    /// Catalogue name of the scheme being edited; `None` — a new one.
    original: Option<String>,
    draft: Def,
    saved: Def,
    selected_hole: usize,
    search: String,
    error: Option<String>,
    /// What waits for "Discard unsaved changes?".
    pending: Option<Action>,
    confirm_delete: bool,
    /// A field had the focus last frame: egui drops it on Escape before the window is drawn.
    typing: bool,
}

impl FastenerEditor {
    /// Editor for a catalogue scheme, or for a new one.
    pub(crate) fn new(def: Option<Def>) -> Self {
        let mut e = Self { original: None, draft: blank_def(), saved: blank_def(), selected_hole: 0, search: String::new(), error: None, pending: None, confirm_delete: false, typing: false };
        e.load(def);
        e
    }

    /// Start editing `def` (or a new scheme); the search stays.
    fn load(&mut self, def: Option<Def>) {
        self.original = def.as_ref().map(|d| d.short_name().to_string());
        self.draft = def.unwrap_or_else(blank_def);
        self.saved = self.draft.clone();
        (self.selected_hole, self.error, self.pending, self.confirm_delete) = (0, None, None, false);
    }

    pub(crate) fn dirty(&self) -> bool {
        self.draft != self.saved
    }

    /// The project changed under the editor (undo, the tool panel, MCP): `now` is the scheme as it is there.
    /// An untouched draft follows it; an edited one stays and says so.
    fn follow(&mut self, now: Option<&Def>) {
        if self.original.is_none() || now == Some(&self.saved) {
            return;
        }
        if !self.dirty() {
            let hole = self.selected_hole;
            self.load(now.cloned());
            self.selected_hole = hole.min(self.draft.holes.len().saturating_sub(1));
            return;
        }
        match now {
            Some(d) => self.saved = d.clone(),
            None => self.original = None,
        }
        self.error = Some(t("The scheme was changed or removed outside the editor; saving writes what you see here"));
    }

    /// The tab is being closed: "Discard unsaved changes?".
    pub(crate) fn ask_close(&mut self) {
        self.pending = Some(Action::Close);
    }

    /// A copy under a new name, not saved yet.
    fn duplicate(&mut self) {
        let mut copy = self.draft.clone();
        copy.name = t(format!("{} copy", copy.short_name()));
        let hole = self.selected_hole;
        self.load(None);
        self.draft = copy;
        self.selected_hole = hole.min(self.draft.holes.len().saturating_sub(1));
    }
}

impl App {
    /// "Scheme editor…": the chosen scheme; unsaved edits of an open editor are asked about first.
    pub(crate) fn open_fastener_editor(&mut self, project: &Project) {
        match &mut self.fastener_editor {
            Some(e) if e.dirty() => e.pending = Some(Action::Select(self.fastener_kind.clone())),
            e => *e = Some(FastenerEditor::new(project.def(&self.fastener_kind).ok())),
        }
    }

    pub(crate) fn fastener_editor_window(&mut self, ctx: &egui::Context) {
        let Some(project) = self.session.as_ref().map(|s| s.project.clone()) else {
            self.fastener_editor = None;
            return;
        };
        let Some(mut editor) = self.fastener_editor.take() else { return };
        let catalog = project.defs();
        let now = editor.original.as_ref().and_then(|n| catalog.iter().find(|d| d.is(n)));
        editor.follow(now);
        // Escape typed into a field or an open list is theirs.
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !editor.typing && !egui::Popup::is_any_open(ctx);
        let mut open = true;
        let mut action = None;
        let mut discard_confirmed = false;
        egui::Window::new(t("Fastener schemes"))
            .id(egui::Id::unique("fastener_editor"))
            .open(&mut open)
            .collapsible(false)
            .default_pos([220.0, 70.0])
            .default_size([940.0, 700.0])
            .show(ctx, |ui| {
                // Questions, errors and buttons stay in sight under the scrolled form.
                egui::Panel::bottom("fastener_editor_footer").show(ui, |ui| footer(ui, &mut editor, &mut action, &mut discard_confirmed));
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(190.0);
                            catalogue(ui, &catalog, &mut editor, &mut action);
                        });
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.heading(t("Fastener scheme"));
                                if editor.dirty() {
                                    ui.colored_label(WARN, t("Unsaved changes"));
                                }
                            });
                            scheme_form(ui, &project, &catalog, &mut editor);
                        });
                    });
                });
            });
        editor.typing = ctx.text_edit_focused();
        if escape && editor.pending.take().is_none() || !open {
            action = Some(Action::Close);
        }
        match action {
            Some(a @ (Action::Select(_) | Action::New | Action::Close)) if editor.dirty() && !discard_confirmed => editor.pending = Some(a),
            Some(Action::Select(name)) => {
                if let Some(def) = catalog.into_iter().find(|d| d.is(&name)) {
                    editor.load(Some(def));
                    self.fastener_kind = name;
                }
            }
            Some(Action::New) => editor.load(None),
            Some(Action::Duplicate) => editor.duplicate(),
            Some(Action::Close) => return,
            Some(Action::Save) => {
                let name = editor.draft.short_name().trim().to_string();
                if editor.original.is_none() && catalog.iter().any(|d| d.is(&name)) {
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
                        // As the project keeps it (spaces around the name are trimmed).
                        let hole = editor.selected_hole;
                        editor.load(self.session.as_ref().and_then(|s| s.project.def(&name).ok()));
                        editor.selected_hole = hole;
                        self.fastener_kind = name;
                        self.status = t("Fastener scheme saved");
                    }
                    None => editor.error = Some(self.error.as_ref().map_or_else(|| t("The scheme was not saved"), t)),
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
                                editor.load(defs.into_iter().find(|d| d.is(&name)));
                            } else {
                                let next = defs.into_iter().next();
                                if let Some(d) = &next {
                                    self.fastener_kind = d.short_name().to_string();
                                }
                                editor.load(next);
                            }
                        }
                        None => {
                            editor.confirm_delete = false;
                            editor.error = self.error.as_ref().map(t);
                        }
                    }
                }
            }
            None => {}
        }
        self.fastener_editor = Some(editor);
    }
}

const WARN: Color32 = Color32::from_rgb(240, 180, 70);

/// Schemes of the project with a search; "New" and "Duplicate".
fn catalogue(ui: &mut egui::Ui, catalog: &[Def], editor: &mut FastenerEditor, action: &mut Option<Action>) {
    ui.strong(t("Catalogue"));
    ui.add(egui::TextEdit::singleline(&mut editor.search).id(egui::Id::unique("fastener_search")).hint_text(t("Search schemes")).desired_width(180.0));
    ui.add_space(6.0);
    let query = editor.search.to_lowercase();
    for name in catalog.iter().map(Def::short_name) {
        if !t(name).to_lowercase().contains(&query) && !name.to_lowercase().contains(&query) {
            continue;
        }
        if ui.selectable_label(editor.original.as_deref() == Some(name), t(name)).clicked() {
            *action = Some(Action::Select(name.to_string()));
        }
    }
    ui.add_space(6.0);
    if ui.button(t("+ New scheme")).clicked() {
        *action = Some(Action::New);
    }
    if ui.button(t("Duplicate current")).clicked() {
        *action = Some(Action::Duplicate);
    }
}

fn footer(ui: &mut egui::Ui, editor: &mut FastenerEditor, action: &mut Option<Action>, discard_confirmed: &mut bool) {
    ui.add_space(4.0);
    if let Some(error) = &editor.error {
        ui.colored_label(Color32::from_rgb(230, 90, 80), error);
    }
    if editor.confirm_delete {
        ui.horizontal_wrapped(|ui| {
            let built_in = editor.original.as_deref().is_some_and(|n| built_in(n).is_some());
            ui.colored_label(WARN, t(if built_in { "Restore the built-in scheme to its default values?" } else { "Delete this scheme from the project catalogue?" }));
            if ui.button(t(if built_in { "Restore default" } else { "Delete scheme" })).clicked() {
                *action = Some(Action::Delete);
            }
            if ui.button(t("Keep scheme")).clicked() {
                editor.confirm_delete = false;
            }
        });
    }
    if editor.pending.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(WARN, t("Discard unsaved changes?"));
            if ui.button(t("Discard changes")).clicked() {
                *discard_confirmed = true;
                *action = editor.pending.take();
            }
            if ui.button(t("Keep editing")).clicked() {
                editor.pending = None;
            }
        });
    }
    ui.horizontal(|ui| {
        let problem = editor.draft.check().err().map(t);
        if ui.add_enabled(editor.dirty() && problem.is_none(), egui::Button::new(t("Save scheme"))).on_hover_text(t("Save to this project (Ctrl+Z undoes the change)")).clicked() {
            *action = Some(Action::Save);
        }
        if let Some(problem) = problem {
            ui.weak(problem);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(t("Close")).clicked() {
                *action = Some(Action::Close);
            }
        });
    });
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

fn article(name: &str) -> String {
    name.split_once('\r').map(|(_, article)| article.to_string()).unwrap_or_default()
}

/// The program's own scheme of that name, as it ships.
fn built_in(name: &str) -> Option<Def> {
    dowel::fasteners::library().into_iter().find(|d| d.is(name))
}

fn scheme_form(ui: &mut egui::Ui, project: &Project, catalog: &[Def], editor: &mut FastenerEditor) {
    let original = editor.original.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Scheme name"));
        let mut name = editor.draft.short_name().to_string();
        let own = original.as_deref().is_none_or(|n| built_in(n).is_none());
        if ui.add_enabled(own, egui::TextEdit::singleline(&mut name).desired_width(220.0).hint_text(t("e.g. Nail 2x30"))).on_disabled_hover_text(t("A built-in scheme keeps its name; make a copy to rename it")).changed() {
            editor.draft.name = if article(&editor.draft.name).is_empty() { name } else { format!("{name}\r{}", article(&editor.draft.name)) };
        }
        ui.label(t("Article"));
        let mut article = article(&editor.draft.name);
        if ui.add(egui::TextEdit::singleline(&mut article).desired_width(130.0)).changed() {
            let name = editor.draft.short_name().to_string();
            editor.draft.name = if article.trim().is_empty() { name } else { format!("{name}\r{}", article.trim()) };
        }
    });
    ui.horizontal_wrapped(|ui| {
        if let Some(name) = &original {
            let default = built_in(name);
            let built_in = default.is_some();
            ui.label(t(if built_in { "Built-in scheme" } else { "Custom scheme" }));
            let used = project.fastener_uses(name);
            ui.weak(t(format!("Used in the project: {used}")));
            let label = if built_in { "Restore default…" } else { "Delete scheme…" };
            if ui.add_enabled(default.map_or(used == 0, |d| d != editor.saved), egui::Button::new(t(label))).on_hover_text(t(if used > 0 && !built_in { "Replace this scheme in the model before deleting it" } else { "The operation can be undone" })).clicked() {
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
        // Spare holes go into the face panel; without the grid they are not drilled.
        if editor.draft.grid > 0.0 && editor.draft.holes.iter().any(|h| h.panel == 'a') {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("Spare holes"));
                integer(ui, t("Below"), &mut editor.draft.rows[0], 0..=10);
                integer(ui, t("Above"), &mut editor.draft.rows[1], 0..=10);
            });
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
        let label = format!("{}  {}   Ø{} × {}   {}", i + 1, hole.panel.to_ascii_uppercase(), short(hole.diameter), short(effective_depth(hole)), direction_label(&hole.dir));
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
        if ui.button(t("Move up")).clicked() && editor.selected_hole > 0 {
            swap = Some((editor.selected_hole, editor.selected_hole - 1));
            editor.selected_hole -= 1;
        }
        if ui.button(t("Move down")).clicked() && editor.selected_hole + 1 < editor.draft.holes.len() {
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
            crate::expr::add(ui, &mut hole.depth_t, |d| d.range(-2.0..=2.0).clamp_existing_to_range(false).speed(0.05));
        });
        ui.checkbox(&mut hole.inward, t("Cam cup towards the carcass"));
    });
}

fn components_form(ui: &mut egui::Ui, catalog: &[Def], editor: &mut FastenerEditor) {
    egui::CollapsingHeader::new(t("Purchase and price")).default_open(true).show(ui, |ui| {
        let own = editor.draft.short_name();
        let names: Vec<String> = catalog.iter().map(|d| d.short_name().to_string()).filter(|name| name != own && editor.original.as_ref() != Some(name)).collect();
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
            ui.weak(t("A composite scheme is priced by its components."));
        }
    });
}

fn number(ui: &mut egui::Ui, label: String, value: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        crate::expr::add(ui, value, |d| d.range(range).clamp_existing_to_range(false).speed(1.0).suffix(t(suffix)));
    });
}

fn integer(ui: &mut egui::Ui, label: String, value: &mut usize, range: std::ops::RangeInclusive<i64>) {
    let (lo, hi) = (*range.start(), *range.end());
    ui.horizontal(|ui| {
        ui.label(label);
        let mut v = *value as i64;
        let response = crate::expr::add(ui, &mut v, |d| d.range(range).clamp_existing_to_range(false).fixed_decimals(0));
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            *value = v.clamp(lo, hi) as usize;
        }
    });
}

fn vector(ui: &mut egui::Ui, value: &mut [f64; 3], range: std::ops::RangeInclusive<f64>) {
    for v in value {
        crate::expr::add(ui, v, |d| d.range(range.clone()).clamp_existing_to_range(false).speed(0.5));
    }
}

const DIRS: [([f64; 3], &str); 6] = [
    ([1.0, 0.0, 0.0], "+X"),
    ([-1.0, 0.0, 0.0], "−X"),
    ([0.0, 1.0, 0.0], "+Y"),
    ([0.0, -1.0, 0.0], "−Y"),
    ([0.0, 0.0, 1.0], "+Z"),
    ([0.0, 0.0, -1.0], "−Z"),
];

fn direction_choice(ui: &mut egui::Ui, index: usize, hole: &mut HoleDef) {
    egui::ComboBox::from_id_salt(("hole_direction", index)).selected_text(direction_label(&hole.dir)).width(70.0).show_ui(ui, |ui| {
        for (dir, label) in DIRS {
            ui.selectable_value(&mut hole.dir, dir, label);
        }
    });
}

/// Axis name of a direction; "…" for a slanted one.
fn direction_label(dir: &[f64; 3]) -> &'static str {
    DIRS.iter().find(|(d, _)| (0..3).all(|k| (dir[k] - d[k]).abs() < 1e-6)).map_or("…", |(_, label)| label)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_validates_and_previews_effective_hole_geometry() {
        let mut def = blank_def();
        assert!(def.check().is_err(), "no name");
        def.name = "Nail 2x30".into();
        assert!(def.check().is_ok());
        def.holes[0].dir = [2.0, 0.0, 0.0];
        assert!(def.check().is_err(), "not a unit direction");
        def.holes[0].dir = [1.0, 0.0, 0.0];
        def.holes[0].diameter = 0.0;
        assert!(def.check().is_err(), "zero diameter");
        def.holes[0] = HoleDef { panel: 'a', at: [0.0; 3], at_t: [-1.0, 0.0, 0.0], at_tb: [0.0; 3], dir: [1.0, 0.0, 0.0], diameter: 2.0, depth: 0.0, depth_t: 1.0, inward: false };
        assert_eq!(effective_at(&def.holes[0]), [-16.0, 0.0, 0.0]);
        assert_eq!(effective_depth(&def.holes[0]), 16.0);
        assert_eq!(direction_label(&def.holes[0].dir), "+X");
    }

    #[test]
    fn editor_tracks_dirty_state_and_duplicate_names() {
        let def = dowel::fasteners::library().remove(0);
        let mut editor = FastenerEditor::new(Some(def));
        assert!(!editor.dirty());
        editor.draft.offset += 1.0;
        assert!(editor.dirty());
        editor.duplicate();
        assert!(editor.original.is_none());
        assert!(editor.draft.short_name().contains("copy"));
        editor.load(None);
        assert!(editor.original.is_none());
        assert!(!editor.dirty());
    }

    /// Undo or MCP changed the scheme: an untouched draft follows, an edited one is kept.
    #[test]
    fn editor_follows_the_project() {
        let def = dowel::fasteners::library().remove(0);
        let priced = Def { price: 5.0, ..def.clone() };
        let mut editor = FastenerEditor::new(Some(def.clone()));
        editor.follow(Some(&priced));
        assert!(!editor.dirty() && editor.draft.price == 5.0 && editor.error.is_none());
        editor.draft.offset += 1.0;
        editor.follow(Some(&def));
        assert!(editor.dirty() && editor.draft.price == 5.0 && editor.error.is_some());
        editor.follow(None);
        assert!(editor.original.is_none(), "removed: saved as a new one");
    }

    /// Escape leaves a text field first; the next one closes the editor, or asks if there are unsaved edits.
    #[test]
    fn escape_leaves_the_field_first() {
        let mut app = App { session: Some(dowel::design::Session::new(Project::new("Escape"))), ..App::default() };
        app.fastener_editor = Some(FastenerEditor::new(Some(dowel::fasteners::library().remove(0))));
        let ctx = egui::Context::default();
        let frame = |app: &mut App, escape: bool, focus: bool| {
            let mut input = egui::RawInput::default();
            if escape {
                input.events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
            }
            let mut out = ctx.run_ui(input, |ui| {
                if focus {
                    ui.ctx().memory_mut(|m| m.request_focus(egui::Id::unique("fastener_search")));
                }
                app.fastener_editor_window(&ui.ctx().clone());
            });
            out.textures_delta.clear();
        };
        frame(&mut app, false, false);
        frame(&mut app, false, true);
        frame(&mut app, false, false);
        frame(&mut app, true, false);
        assert!(app.fastener_editor.is_some(), "Escape belongs to the search field");
        if let Some(e) = &mut app.fastener_editor {
            e.draft.offset += 1.0;
        }
        assert!(!app.current_is_blank(), "a file opens in a new tab, the edits stay here");
        frame(&mut app, true, false);
        assert!(app.fastener_editor.as_ref().is_some_and(|e| e.pending.is_some()), "asks about unsaved edits");
        frame(&mut app, true, false);
        assert!(app.fastener_editor.as_ref().is_some_and(|e| e.pending.is_none()), "Escape keeps editing");
    }
}

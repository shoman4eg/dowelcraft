//! "Place" in the hardware library with a door and a carcass panel, or a front, selected: how to place the hinges or the
//! handle (`furniture.place`). The last used settings and named schemes are kept in `settings.json`.

use std::path::Path;

use dowel::hardware::{HandleOrientation, HingeCountRule, HorizontalAnchor, VerticalAnchor};
use eframe::egui::{self, Color32};
use serde_json::{Value, json};

use crate::App;
use crate::i18n::t;
use crate::settings::{HandlePlacement, HingePlacement, Preset, SchemeFile};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    Handle,
    Hinge,
}

pub(crate) struct PlaceDialog {
    path: String,
    kind: PlaceKind,
    /// `hosts` of the command: the chosen parts.
    hosts: Value,
    /// The document and its edit count the parts were chosen at: after an edit, undo or another tab they may be other parts.
    chosen_at: (u64, u64),
    handle: HandlePlacement,
    hinge: HingePlacement,
    scheme_name: String,
    error: Option<String>,
}

impl PlaceDialog {
    fn args(&self) -> Value {
        let layout = match self.kind {
            PlaceKind::Handle => json!(self.handle),
            PlaceKind::Hinge => self.hinge.layout(),
        };
        json!({ "path": self.path, "hosts": self.hosts, "layout": layout })
    }
}

impl App {
    pub(crate) fn open_place_dialog(&mut self, path: std::path::PathBuf, kind: PlaceKind, hosts: Value) {
        let saved = &self.settings.place;
        self.place_dialog = Some(PlaceDialog { path: path.display().to_string(), kind, hosts, chosen_at: (self.doc_id, self.edits), handle: saved.handle.clone(), hinge: saved.hinge.clone(), scheme_name: String::new(), error: None });
    }

    pub(crate) fn place_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.place_dialog.take() else { return };
        if dialog.chosen_at != (self.doc_id, self.edits) {
            self.status = t("The project has changed: select the parts and press “Place” again");
            return;
        }
        let escape = self.escape(ctx);
        let (mut open, mut apply, mut cancel) = (true, false, false);
        let title = t(match dialog.kind {
            PlaceKind::Handle => "Handle placement",
            PlaceKind::Hinge => "Hinge placement",
        });
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false).default_width(440.0).show(ctx, |ui| {
            ui.weak(Path::new(&dialog.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            ui.separator();
            let schemes_changed = match dialog.kind {
                PlaceKind::Handle => schemes(ui, &mut self.settings.place.handle_presets, &mut dialog.handle, &mut dialog.scheme_name),
                PlaceKind::Hinge => schemes(ui, &mut self.settings.place.hinge_presets, &mut dialog.hinge, &mut dialog.scheme_name),
            };
            if schemes_changed {
                self.settings.save();
            }
            ui.separator();
            match dialog.kind {
                PlaceKind::Handle => handle_fields(ui, &mut dialog.handle),
                PlaceKind::Hinge => hinge_fields(ui, &mut dialog.hinge),
            }
            if let Some(error) = &dialog.error {
                ui.separator();
                ui.colored_label(Color32::from_rgb(230, 90, 80), error);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(t("Reset to defaults")).clicked() {
                    match dialog.kind {
                        PlaceKind::Handle => dialog.handle = Default::default(),
                        PlaceKind::Hinge => dialog.hinge = Default::default(),
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    apply = ui.button(t("Place")).clicked();
                    cancel = ui.button(t("Cancel")).clicked();
                });
            });
        });
        if apply {
            if self.exec_ret("furniture.place", dialog.args()).is_some() {
                match dialog.kind {
                    PlaceKind::Handle => self.settings.place.handle = dialog.handle,
                    PlaceKind::Hinge => self.settings.place.hinge = dialog.hinge,
                }
                self.settings.save();
                return;
            }
            dialog.error = self.error.as_ref().map(t);
        }
        if open && !cancel && !escape {
            self.place_dialog = Some(dialog);
        }
    }

    pub(crate) fn export_schemes(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter(t("Placement schemes"), &["json"]).set_file_name("dowel-craft-placement-schemes.json").save_file() else { return };
        let file = SchemeFile::from_settings(&self.settings.place);
        match dowel::write(&path, serde_json::to_string_pretty(&file).unwrap_or_default()) {
            Ok(()) => self.status = t(format!("Exported placement schemes: {}", file.handle_presets.len() + file.hinge_presets.len())),
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
        }
    }

    pub(crate) fn import_schemes(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter(t("Placement schemes"), &["json"]).pick_file() else { return };
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| SchemeFile::parse(&text));
        match read {
            Ok(file) => {
                let added = file.add_to(&mut self.settings.place);
                self.settings.save();
                self.status = t(format!("Imported placement schemes: {added}"));
            }
            Err(e) => self.error = Some(format!("{}: {}", path.display(), t(e))),
        }
    }
}

/// Named schemes: choose, save the current settings under a name, delete. Returns whether the list has changed.
fn schemes<T: Clone + PartialEq>(ui: &mut egui::Ui, list: &mut Vec<Preset<T>>, current: &mut T, name: &mut String) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.strong(t("Placement scheme"));
        let shown = list.iter().find(|p| p.placement == *current).map_or_else(|| t("Current settings"), |p| p.name.clone());
        egui::ComboBox::from_id_salt("place_scheme").selected_text(shown).show_ui(ui, |ui| {
            for p in list.iter() {
                if ui.selectable_label(p.placement == *current, &p.name).clicked() {
                    (*current, *name) = (p.placement.clone(), p.name.clone());
                }
            }
        });
    });
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Scheme name"));
        ui.add(egui::TextEdit::singleline(name).desired_width(150.0));
        let key = name.trim().to_string();
        let at = list.iter().position(|p| p.name == key);
        if ui.add_enabled(!key.is_empty(), egui::Button::new(t(if at.is_some() { "Replace scheme" } else { "Save scheme" }))).clicked() {
            match at {
                Some(i) => list[i].placement = current.clone(),
                None => list.push(Preset { name: key, placement: current.clone() }),
            }
            changed = true;
        } else if ui.add_enabled(at.is_some(), egui::Button::new(t("Delete scheme"))).clicked()
            && let Some(i) = at
        {
            list.remove(i);
            changed = true;
        }
    });
    changed
}

fn mm(ui: &mut egui::Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.label(t(label));
        crate::expr::add(ui, value, |d| d.range(range).speed(1.0).suffix(t(" mm")));
    });
}

fn handle_fields(ui: &mut egui::Ui, h: &mut HandlePlacement) {
    ui.strong(t("Orientation"));
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [(HandleOrientation::Auto, "Auto"), (HandleOrientation::Horizontal, "Horizontal"), (HandleOrientation::Vertical, "Vertical")] {
            ui.selectable_value(&mut h.orientation, value, t(label));
        }
    });
    ui.add_space(6.0);
    let a = &mut h.anchor;
    ui.strong(t("Horizontal position"));
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [(HorizontalAnchor::Center, "Center"), (HorizontalAnchor::Left, "Left edge"), (HorizontalAnchor::Right, "Right edge"), (HorizontalAnchor::Auto, "Auto (opposite hinges)")] {
            ui.selectable_value(&mut a.horizontal, value, t(label));
        }
    });
    if a.horizontal != HorizontalAnchor::Center {
        mm(ui, "Offset", &mut a.horizontal_offset, 0.0..=5000.0);
    }
    ui.add_space(6.0);
    ui.strong(t("Vertical position"));
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [(VerticalAnchor::Center, "Center"), (VerticalAnchor::Top, "Top edge"), (VerticalAnchor::Bottom, "Bottom edge")] {
            ui.selectable_value(&mut a.vertical, value, t(label));
        }
    });
    if a.vertical != VerticalAnchor::Center {
        mm(ui, "Offset", &mut a.vertical_offset, 0.0..=5000.0);
    }
}

fn hinge_fields(ui: &mut egui::Ui, h: &mut HingePlacement) {
    ui.strong(t("Hinge count"));
    ui.checkbox(&mut h.auto_count, t("Automatic by door height"));
    if h.auto_count {
        ui.label(t("Count rules by door size"));
        let mut remove = None;
        for (i, rule) in h.count_rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(t("Up to"));
                ui.add(egui::DragValue::new(&mut rule.max_span).speed(10.0).range(1.0..=100000.0).suffix(t(" mm")));
                ui.label(t("hinges"));
                ui.add(egui::DragValue::new(&mut rule.count).range(2..=8));
                if ui.small_button("×").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            h.count_rules.remove(i);
        }
        if ui.button(t("+ Add row")).clicked() {
            let (max_span, count) = h.count_rules.last().map_or((900.0, 2), |r| ((r.max_span + 200.0).min(100000.0), r.count));
            h.count_rules.push(HingeCountRule { max_span, count });
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(t("Count"));
            ui.add(egui::DragValue::new(&mut h.count).range(2..=8));
        });
    }
    ui.add_space(6.0);
    mm(ui, "End offset", &mut h.end_offset, 0.0..=2000.0);
    ui.add_space(6.0);
    ui.checkbox(&mut h.system32, t("32 mm grid"));
    if h.system32 {
        mm(ui, "Grid origin from the panel's end", &mut h.grid_origin, -1000.0..=1000.0);
    }
}

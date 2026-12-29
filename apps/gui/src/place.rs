//! Placement dialog for the hardware library: the strategy is edited before `furniture.place`,
//! and the last confirmed options are remembered separately for handles and hinges in `settings.json`.

use std::path::Path;

use dowel::hardware::{HandleOrientation, HingeCountRule, HorizontalAnchor, VerticalAnchor};
use eframe::egui::{self, Color32};
use serde_json::{Value, json};

use crate::i18n::t;
use crate::settings::PlaceSettings;
use crate::App;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    Handle,
    Hinge,
}

pub(crate) struct PlaceDialog {
    path: String,
    kind: PlaceKind,
    hosts: Value,
    draft: PlaceSettings,
    active_preset: Option<String>,
    preset_name: String,
    error: Option<String>,
}

impl PlaceDialog {
    fn layout(&self) -> Value {
        match self.kind {
            PlaceKind::Handle => {
                let h = &self.draft.handle;
                json!({
                    "orientation": h.orientation,
                    "anchor": {
                        "horizontal": h.horizontal,
                        "horizontal_offset": h.horizontal_offset,
                        "vertical": h.vertical,
                        "vertical_offset": h.vertical_offset
                    }
                })
            }
            PlaceKind::Hinge => {
                let h = &self.draft.hinge;
                let mut layout = json!({
                    "end_offset": h.end_offset,
                    "system32": h.system32
                });
                if !h.auto_count {
                    layout["count"] = json!(h.count);
                } else if !h.count_rules.is_empty() {
                    layout["count_rules"] = json!(h.count_rules);
                }
                if h.system32 {
                    layout["grid_origin"] = json!(h.grid_origin);
                }
                layout
            }
        }
    }

    fn args(&self) -> Value {
        json!({
            "path": self.path,
            "hosts": self.hosts,
            "layout": self.layout()
        })
    }
}

impl App {
    /// Open the placement dialog for a selected hardware model and the already resolved hosts.
    pub(crate) fn open_place_dialog(&mut self, path: std::path::PathBuf, kind: PlaceKind, hosts: Value) {
        let active = match kind {
            PlaceKind::Handle => self.settings.place.active_handle_preset.clone(),
            PlaceKind::Hinge => self.settings.place.active_hinge_preset.clone(),
        };
        let mut draft = self.settings.place.clone();
        let active_preset = match (kind, active) {
            (PlaceKind::Handle, Some(name)) => match draft.handle_presets.iter().find(|preset| preset.name == name).map(|preset| preset.placement.clone()) {
                Some(placement) => {
                    draft.handle = placement;
                    Some(name)
                }
                None => None,
            },
            (PlaceKind::Hinge, Some(name)) => match draft.hinge_presets.iter().find(|preset| preset.name == name).map(|preset| preset.placement.clone()) {
                Some(placement) => {
                    draft.hinge = placement;
                    Some(name)
                }
                None => None,
            },
            _ => None,
        };
        let preset_name = active_preset.clone().unwrap_or_default();
        self.place_dialog = Some(PlaceDialog { path: path.display().to_string(), kind, hosts, draft, active_preset, preset_name, error: None });
    }

    /// "Place" settings: a draft is copied from the last confirmed settings for this kind.
    /// "Place" applies it and saves the draft; "Cancel"/Esc keeps the previous saved settings.
    pub(crate) fn place_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.place_dialog.take() else { return };
        let mut open = true;
        let mut apply = false;
        let mut reset = false;
        let mut cancel = false;
        let mut save_preset = false;
        let mut delete_preset = false;
        let title = match dialog.kind {
            PlaceKind::Handle => t("Handle placement"),
            PlaceKind::Hinge => t("Hinge placement"),
        };
        let file = Path::new(&dialog.path).file_name().map_or_else(|| dialog.path.clone(), |n| n.to_string_lossy().into_owned());
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .show(ctx, |ui| {
                ui.weak(file);
                ui.separator();
                preset_controls(ui, &mut dialog, &mut save_preset, &mut delete_preset);
                ui.separator();
                match dialog.kind {
                    PlaceKind::Handle => handle_fields(ui, &mut dialog.draft.handle),
                    PlaceKind::Hinge => hinge_fields(ui, &mut dialog.draft.hinge),
                }
                if let Some(error) = &dialog.error {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(200, 40, 40), error);
                }
                ui.separator();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
                ui.horizontal(|ui| {
                    if ui.button(t("Reset to defaults")).clicked() {
                        reset = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("Place")).clicked() {
                            apply = true;
                        }
                        if ui.button(t("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        if save_preset {
            let name = dialog.preset_name.trim().to_string();
            if name.is_empty() {
                dialog.error = Some(t("Enter a scheme name"));
            } else {
                match dialog.kind {
                    PlaceKind::Handle => {
                        self.settings.place.save_handle_preset(&name, &dialog.draft.handle);
                        self.settings.place.handle = dialog.draft.handle.clone();
                        dialog.draft.handle_presets = self.settings.place.handle_presets.clone();
                        dialog.draft.active_handle_preset = Some(name.clone());
                    }
                    PlaceKind::Hinge => {
                        self.settings.place.save_hinge_preset(&name, &dialog.draft.hinge);
                        self.settings.place.hinge = dialog.draft.hinge.clone();
                        dialog.draft.hinge_presets = self.settings.place.hinge_presets.clone();
                        dialog.draft.active_hinge_preset = Some(name.clone());
                    }
                }
                dialog.active_preset = Some(name.clone());
                dialog.preset_name = name;
                dialog.error = None;
                self.settings.save();
            }
        }
        if delete_preset
            && let Some(name) = dialog.active_preset.clone()
        {
            match dialog.kind {
                PlaceKind::Handle => {
                    self.settings.place.delete_handle_preset(&name);
                    dialog.draft.handle_presets = self.settings.place.handle_presets.clone();
                    dialog.draft.active_handle_preset = None;
                }
                PlaceKind::Hinge => {
                    self.settings.place.delete_hinge_preset(&name);
                    dialog.draft.hinge_presets = self.settings.place.hinge_presets.clone();
                    dialog.draft.active_hinge_preset = None;
                }
            }
            dialog.active_preset = None;
            dialog.preset_name.clear();
            dialog.error = None;
            self.settings.save();
        }
        if reset {
            let defaults = PlaceSettings::default();
            match dialog.kind {
                PlaceKind::Handle => dialog.draft.handle = defaults.handle,
                PlaceKind::Hinge => dialog.draft.hinge = defaults.hinge,
            }
            dialog.active_preset = None;
            dialog.preset_name.clear();
            dialog.error = None;
        }
        if apply {
            let args = dialog.args();
            if self.exec_ret("furniture.place", args).is_some() {
                dialog.draft.sanitize();
                let matches_active = match dialog.kind {
                    PlaceKind::Handle => dialog.active_preset.as_ref().and_then(|name| dialog.draft.handle_presets.iter().find(|preset| &preset.name == name)).is_some_and(|preset| preset.placement == dialog.draft.handle),
                    PlaceKind::Hinge => dialog.active_preset.as_ref().and_then(|name| dialog.draft.hinge_presets.iter().find(|preset| &preset.name == name)).is_some_and(|preset| preset.placement == dialog.draft.hinge),
                };
                if !matches_active {
                    dialog.active_preset = None;
                }
                match dialog.kind {
                    PlaceKind::Handle => dialog.draft.active_handle_preset = dialog.active_preset.clone(),
                    PlaceKind::Hinge => dialog.draft.active_hinge_preset = dialog.active_preset.clone(),
                }
                self.settings.place = dialog.draft;
                self.settings.save();
            } else {
                dialog.error = self.error.clone();
                self.place_dialog = Some(dialog);
            }
        } else if open {
            self.place_dialog = Some(dialog);
        }
    }
}

fn preset_controls(ui: &mut egui::Ui, dialog: &mut PlaceDialog, save_preset: &mut bool, delete_preset: &mut bool) {
    let names: Vec<String> = match dialog.kind {
        PlaceKind::Handle => dialog.draft.handle_presets.iter().map(|preset| preset.name.clone()).collect(),
        PlaceKind::Hinge => dialog.draft.hinge_presets.iter().map(|preset| preset.name.clone()).collect(),
    };
    let mut picked = dialog.active_preset.clone();
    ui.horizontal(|ui| {
        ui.strong(t("Placement scheme"));
        let label = picked.clone().unwrap_or_else(|| t("Current settings"));
        egui::ComboBox::from_id_salt("place_scheme").selected_text(label).show_ui(ui, |ui| {
            ui.selectable_value(&mut picked, None, t("Current settings"));
            for name in &names {
                ui.selectable_value(&mut picked, Some(name.clone()), name);
            }
        });
    });
    if picked != dialog.active_preset {
        dialog.active_preset = picked.clone();
        match picked {
            Some(name) => {
                dialog.preset_name = name.clone();
                match dialog.kind {
                    PlaceKind::Handle => {
                        if let Some(placement) = dialog.draft.handle_presets.iter().find(|preset| preset.name == name).map(|preset| preset.placement.clone()) {
                            dialog.draft.handle = placement;
                        }
                    }
                    PlaceKind::Hinge => {
                        if let Some(placement) = dialog.draft.hinge_presets.iter().find(|preset| preset.name == name).map(|preset| preset.placement.clone()) {
                            dialog.draft.hinge = placement;
                        }
                    }
                }
            }
            None => dialog.preset_name.clear(),
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Scheme name"));
        ui.add(egui::TextEdit::singleline(&mut dialog.preset_name).desired_width(150.0));
        if ui.button(t("Save scheme")).clicked() {
            *save_preset = true;
        }
        if ui.add_enabled(dialog.active_preset.is_some(), egui::Button::new(t("Delete scheme"))).clicked() {
            *delete_preset = true;
        }
    });
}

fn handle_fields(ui: &mut egui::Ui, h: &mut crate::settings::HandlePlacement) {
    ui.strong(t("Orientation"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut h.orientation, HandleOrientation::Auto, t("Auto"));
        ui.selectable_value(&mut h.orientation, HandleOrientation::Horizontal, t("Horizontal"));
        ui.selectable_value(&mut h.orientation, HandleOrientation::Vertical, t("Vertical"));
    });
    ui.add_space(6.0);
    ui.strong(t("Horizontal position"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut h.horizontal, HorizontalAnchor::Center, t("Center"));
        ui.selectable_value(&mut h.horizontal, HorizontalAnchor::Left, t("Left edge"));
        ui.selectable_value(&mut h.horizontal, HorizontalAnchor::Right, t("Right edge"));
        ui.selectable_value(&mut h.horizontal, HorizontalAnchor::Auto, t("Auto (opposite hinges)"));
    });
    if h.horizontal != HorizontalAnchor::Center {
        ui.horizontal(|ui| {
            ui.label(t("Offset"));
            ui.add(egui::DragValue::new(&mut h.horizontal_offset).speed(1.0).range(0.0..=5000.0).suffix(t(" mm")));
        });
    }
    ui.add_space(6.0);
    ui.strong(t("Vertical position"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut h.vertical, VerticalAnchor::Center, t("Center"));
        ui.selectable_value(&mut h.vertical, VerticalAnchor::Top, t("Top edge"));
        ui.selectable_value(&mut h.vertical, VerticalAnchor::Bottom, t("Bottom edge"));
    });
    if h.vertical != VerticalAnchor::Center {
        ui.horizontal(|ui| {
            ui.label(t("Offset"));
            ui.add(egui::DragValue::new(&mut h.vertical_offset).speed(1.0).range(0.0..=5000.0).suffix(t(" mm")));
        });
    }
}

fn hinge_fields(ui: &mut egui::Ui, h: &mut crate::settings::HingePlacement) {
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
            let max_span = h.count_rules.last().map_or(900.0, |rule| (rule.max_span + 200.0).min(100000.0));
            let count = h.count_rules.last().map_or(2, |rule| rule.count);
            h.count_rules.push(HingeCountRule { max_span, count });
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(t("Count"));
            ui.add(egui::DragValue::new(&mut h.count).range(2..=8));
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(t("End offset"));
        ui.add(egui::DragValue::new(&mut h.end_offset).speed(1.0).range(0.0..=2000.0).suffix(t(" mm")));
    });
    ui.add_space(6.0);
    ui.checkbox(&mut h.system32, t("32 mm grid"));
    if h.system32 {
        ui.horizontal(|ui| {
            ui.label(t("Grid origin"));
            ui.add(egui::DragValue::new(&mut h.grid_origin).speed(1.0).range(-1000.0..=1000.0).suffix(t(" mm")));
        });
    }
}

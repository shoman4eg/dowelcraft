//! Placement dialog for the hardware library: the strategy is edited before `furniture.place`,
//! and the last confirmed options are remembered separately for handles and hinges in `settings.json`.

use std::path::Path;

use dowel::hardware::{HandleOrientation, HandlePreset, HingeCountRule, HingePreset, PlacementSchemes, HorizontalAnchor, VerticalAnchor};
use eframe::egui::{self, Color32};
use serde_json::{Value, json};

use crate::i18n::t;
use crate::placement_schemes::{self as schemes, ExportOptions, ImportMode, ImportTarget, PlaceType, SchemeEntry, SchemeFile, SchemeKey, SchemeOrigin, SchemeValue};
use crate::settings::PlaceSettings;
use crate::App;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    Handle,
    Hinge,
}

impl PlaceKind {
    fn place_type(self) -> PlaceType {
        match self {
            PlaceKind::Handle => PlaceType::Handle,
            PlaceKind::Hinge => PlaceType::Hinge,
        }
    }

    fn command_kind(self) -> &'static str {
        match self {
            PlaceKind::Handle => "handle",
            PlaceKind::Hinge => "hinge",
        }
    }
}

#[derive(Default)]
struct PresetActions {
    save: bool,
    delete: bool,
    import: bool,
    export: bool,
    transfer: bool,
    compare: bool,
}

struct ExportDialog {
    current_only: bool,
    options: ExportOptions,
}

struct ImportDialog {
    file: SchemeFile,
    from_settings: bool,
    target: ImportTarget,
    mode: ImportMode,
}

struct CompareDialog {
    name: String,
    rename: String,
}

pub(crate) struct PlaceDialog {
    path: String,
    kind: PlaceKind,
    hosts: Value,
    draft: PlaceSettings,
    active_preset: Option<SchemeKey>,
    preset_name: String,
    error: Option<String>,
    compare: Option<CompareDialog>,
    export: Option<ExportDialog>,
    import: Option<ImportDialog>,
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
        let project = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
        let place_type = kind.place_type();
        let catalog = schemes::entries(&project, &self.settings.place, place_type);
        let active_name = match kind {
            PlaceKind::Handle => self.settings.place.active_handle_preset.clone(),
            PlaceKind::Hinge => self.settings.place.active_hinge_preset.clone(),
        };
        let active_preset = active_name.and_then(|name| {
            catalog
                .iter()
                .find(|entry| entry.name == name && entry.origin == SchemeOrigin::Project)
                .or_else(|| catalog.iter().find(|entry| entry.name == name))
                .map(SchemeEntry::key)
        });
        let mut draft = self.settings.place.clone();
        if let Some(key) = &active_preset
            && let Some(entry) = catalog.iter().find(|entry| entry.key() == *key)
        {
            apply_scheme(&mut draft, kind, &entry.value);
        }
        let preset_name = active_preset.as_ref().map(|key| key.name.clone()).unwrap_or_default();
        self.place_dialog = Some(PlaceDialog { path: path.display().to_string(), kind, hosts, draft, active_preset, preset_name, error: None, compare: None, export: None, import: None });
    }

    /// "Place" settings: a draft is copied from the last confirmed settings for this kind.
    /// "Place" applies it and saves the draft; "Cancel"/Esc keeps the previous saved settings.
    pub(crate) fn place_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.place_dialog.take() else { return };
        let project_schemes = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
        let mut open = true;
        let mut apply = false;
        let mut reset = false;
        let mut cancel = false;
        let mut actions = PresetActions::default();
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
                preset_controls(ui, &mut dialog, &project_schemes, &self.settings.place, &mut actions);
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
        if actions.save {
            let name = dialog.preset_name.trim().to_string();
            if name.is_empty() {
                dialog.error = Some(t("Enter a scheme name"));
            } else {
                let placement = match dialog.kind {
                    PlaceKind::Handle => serde_json::to_value(&dialog.draft.handle).unwrap_or_default(),
                    PlaceKind::Hinge => serde_json::to_value(&dialog.draft.hinge).unwrap_or_default(),
                };
                let args = json!({ "kind": dialog.kind.command_kind(), "name": name, "placement": placement });
                if self.exec_ret("placement.save", args).is_some() {
                    match dialog.kind {
                        PlaceKind::Handle => {
                            self.settings.place.save_handle_preset(&name, &dialog.draft.handle);
                            self.settings.place.handle = dialog.draft.handle.clone();
                            dialog.draft.active_handle_preset = Some(name.clone());
                        }
                        PlaceKind::Hinge => {
                            self.settings.place.save_hinge_preset(&name, &dialog.draft.hinge);
                            self.settings.place.hinge = dialog.draft.hinge.clone();
                            dialog.draft.active_hinge_preset = Some(name.clone());
                        }
                    }
                    dialog.active_preset = Some(SchemeKey { name: name.clone(), origin: SchemeOrigin::Project });
                    dialog.preset_name = name;
                    dialog.error = None;
                    self.settings.save();
                } else {
                    dialog.error = self.error.clone();
                }
            }
        }
        if actions.delete
            && let Some(key) = dialog.active_preset.clone()
        {
            let in_project = match dialog.kind {
                PlaceKind::Handle => project_schemes.handle_presets.iter().any(|preset| preset.name == key.name),
                PlaceKind::Hinge => project_schemes.hinge_presets.iter().any(|preset| preset.name == key.name),
            };
            let removed = !in_project || self.exec_ret("placement.remove", json!({ "kind": dialog.kind.command_kind(), "name": key.name })).is_some();
            if removed {
                match dialog.kind {
                    PlaceKind::Handle => {
                        self.settings.place.delete_handle_preset(&key.name);
                        dialog.draft.active_handle_preset = None;
                    }
                    PlaceKind::Hinge => {
                        self.settings.place.delete_hinge_preset(&key.name);
                        dialog.draft.active_hinge_preset = None;
                    }
                }
                dialog.active_preset = None;
                dialog.preset_name.clear();
                dialog.error = None;
                self.settings.save();
            } else {
                dialog.error = self.error.clone();
            }
        }
        if actions.compare
            && let Some(key) = dialog.active_preset.clone()
        {
            let current = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
            let catalog = schemes::entries(&current, &self.settings.place, dialog.kind.place_type());
            if let Some(entry) = catalog.iter().find(|entry| entry.key() == key && entry.conflict) {
                dialog.compare = Some(CompareDialog { name: entry.name.clone(), rename: format!("{} (project)", entry.name) });
            }
        }
        if actions.export {
            dialog.export = Some(ExportDialog { current_only: false, options: ExportOptions::default() });
        }
        if actions.import
            && let Some(path) = rfd::FileDialog::new().add_filter("Placement schemes", &["json"]).pick_file()
        {
            match schemes::read_file(&path) {
                Ok(file) => dialog.import = Some(ImportDialog { file, from_settings: false, target: ImportTarget::Both, mode: ImportMode::SkipExisting }),
                Err(error) => dialog.error = Some(error),
            }
        }
        if actions.transfer {
            let global = PlaceSettings { handle_presets: self.settings.place.handle_presets.clone(), hinge_presets: self.settings.place.hinge_presets.clone(), ..Default::default() };
            let file = schemes::build_export(&PlacementSchemes::default(), &global, ExportOptions { project: false, global: true, handle: true, hinge: true });
            dialog.import = Some(ImportDialog { file, from_settings: true, target: ImportTarget::ProjectOnly, mode: ImportMode::SkipExisting });
        }
        self.place_tools(ctx, &mut dialog);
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
                let current = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
                let catalog = schemes::entries(&current, &self.settings.place, dialog.kind.place_type());
                let matches_active = dialog.active_preset.as_ref().and_then(|key| catalog.iter().find(|entry| entry.key() == *key)).is_some_and(|entry| match (&entry.value, dialog.kind) {
                    (SchemeValue::Handle(placement), PlaceKind::Handle) => placement == &dialog.draft.handle,
                    (SchemeValue::Hinge(placement), PlaceKind::Hinge) => placement == &dialog.draft.hinge,
                    _ => false,
                });
                if !matches_active {
                    dialog.active_preset = None;
                }
                let active_name = dialog.active_preset.as_ref().map(|key| key.name.clone());
                match dialog.kind {
                    PlaceKind::Handle => {
                        self.settings.place.handle = dialog.draft.handle.clone();
                        self.settings.place.active_handle_preset = active_name;
                    }
                    PlaceKind::Hinge => {
                        self.settings.place.hinge = dialog.draft.hinge.clone();
                        self.settings.place.active_hinge_preset = active_name;
                    }
                }
                self.settings.save();
            } else {
                dialog.error = self.error.clone();
                self.place_dialog = Some(dialog);
            }
        } else if open {
            self.place_dialog = Some(dialog);
        }
    }

    fn place_tools(&mut self, ctx: &egui::Context, dialog: &mut PlaceDialog) {
        self.conflict_window(ctx, dialog);
        self.export_window(ctx, dialog);
        self.import_window(ctx, dialog);
    }

    fn conflict_window(&mut self, ctx: &egui::Context, dialog: &mut PlaceDialog) {
        let Some(mut compare) = dialog.compare.take() else { return };
        let project = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
        let catalog = schemes::entries(&project, &self.settings.place, dialog.kind.place_type());
        let project_entry = catalog.iter().find(|entry| entry.name == compare.name && entry.origin == SchemeOrigin::Project).cloned();
        let global_entry = catalog.iter().find(|entry| entry.name == compare.name && entry.origin == SchemeOrigin::Global).cloned();
        let mut open = true;
        let mut action = None;
        egui::Window::new(t("Resolve scheme conflict"))
            .id(egui::Id::unique("place_scheme_conflict"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.strong(&compare.name);
                ui.separator();
                if let Some(entry) = &project_entry {
                    ui.label(t("Project version"));
                    ui.label(scheme_summary(dialog.kind, &entry.value));
                }
                ui.add_space(4.0);
                if let Some(entry) = &global_entry {
                    ui.label(t("Shared settings version"));
                    ui.label(scheme_summary(dialog.kind, &entry.value));
                }
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button(t("Use project version everywhere")).clicked() {
                        action = Some(0);
                    }
                    if ui.button(t("Use shared version in project")).clicked() {
                        action = Some(1);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(t("New name"));
                    ui.add(egui::TextEdit::singleline(&mut compare.rename).desired_width(180.0));
                    if ui.button(t("Save project version under a new name")).clicked() {
                        action = Some(2);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Leave as is")).clicked() {
                        action = Some(3);
                    }
                });
            });
        if !open {
            action = Some(3);
        }
        match action {
            Some(0) => {
                if let (Some(project_entry), Some(global_entry)) = (&project_entry, &global_entry) {
                    match (&project_entry.value, &global_entry.value) {
                        (SchemeValue::Handle(placement), SchemeValue::Handle(_)) => self.settings.place.save_handle_preset(&compare.name, placement),
                        (SchemeValue::Hinge(placement), SchemeValue::Hinge(_)) => self.settings.place.save_hinge_preset(&compare.name, placement),
                        _ => {}
                    }
                    self.settings.save();
                    apply_scheme(&mut dialog.draft, dialog.kind, &project_entry.value);
                    dialog.active_preset = Some(SchemeKey { name: compare.name.clone(), origin: SchemeOrigin::Project });
                    dialog.error = None;
                    self.status = t("Project scheme copied to shared settings");
                }
            }
            Some(1) => {
                if let Some(global_entry) = &global_entry {
                    let placement = match &global_entry.value {
                        SchemeValue::Handle(placement) => serde_json::to_value(placement).unwrap_or_default(),
                        SchemeValue::Hinge(placement) => serde_json::to_value(placement).unwrap_or_default(),
                    };
                    if self.exec_ret("placement.save", json!({ "kind": dialog.kind.command_kind(), "name": compare.name, "placement": placement })).is_some() {
                        apply_scheme(&mut dialog.draft, dialog.kind, &global_entry.value);
                        dialog.active_preset = Some(SchemeKey { name: compare.name.clone(), origin: SchemeOrigin::Project });
                        dialog.error = None;
                        self.status = t("Shared scheme copied to the project");
                    } else {
                        dialog.error = self.error.clone();
                        dialog.compare = Some(compare);
                    }
                }
            }
            Some(2) => {
                let new_name = compare.rename.trim().to_string();
                if new_name.is_empty() {
                    dialog.error = Some(t("Enter a scheme name"));
                    dialog.compare = Some(compare);
                } else if let Some(project_entry) = &project_entry
                    && self.exec_ret("placement.rename", json!({ "kind": dialog.kind.command_kind(), "from": compare.name, "to": new_name })).is_some()
                {
                    match &project_entry.value {
                        SchemeValue::Handle(placement) => self.settings.place.save_handle_preset(&new_name, placement),
                        SchemeValue::Hinge(placement) => self.settings.place.save_hinge_preset(&new_name, placement),
                    }
                    self.settings.save();
                    apply_scheme(&mut dialog.draft, dialog.kind, &project_entry.value);
                    dialog.active_preset = Some(SchemeKey { name: new_name.clone(), origin: SchemeOrigin::Project });
                    dialog.preset_name = new_name;
                    dialog.error = None;
                    self.status = t("Project scheme saved under a new name");
                } else {
                    dialog.error = self.error.clone();
                    dialog.compare = Some(compare);
                }
            }
            Some(3) => {}
            Some(_) => {}
            None => dialog.compare = Some(compare),
        }
    }

    fn export_window(&mut self, ctx: &egui::Context, dialog: &mut PlaceDialog) {
        let Some(mut export) = dialog.export.take() else { return };
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new(t("Export placement schemes"))
            .id(egui::Id::unique("place_scheme_export"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .show(ctx, |ui| {
                ui.checkbox(&mut export.current_only, t("Current scheme only"));
                ui.add_enabled_ui(!export.current_only, |ui| {
                    ui.checkbox(&mut export.options.project, t("Project schemes"));
                    ui.checkbox(&mut export.options.global, t("Shared settings schemes"));
                    ui.checkbox(&mut export.options.handle, t("Handle schemes"));
                    ui.checkbox(&mut export.options.hinge, t("Hinge schemes"));
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Save file…")).clicked() {
                        confirm = true;
                    }
                    if ui.button(t("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if !confirm {
            dialog.export = Some(export);
            return;
        }
        let project = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
        let mut options = export.options;
        if export.current_only {
            let Some(key) = dialog.active_preset.clone() else {
                dialog.export = Some(export);
                dialog.error = Some(t("Select a scheme to export"));
                return;
            };
            options = ExportOptions { project: true, global: true, handle: dialog.kind == PlaceKind::Handle, hinge: dialog.kind == PlaceKind::Hinge };
            let mut file = schemes::build_export(&project, &self.settings.place, options);
            match dialog.kind {
                PlaceKind::Handle => {
                    file.hinge_presets.clear();
                    file.handle_presets.retain(|item| item.name == key.name && item.scope == key.origin);
                }
                PlaceKind::Hinge => {
                    file.handle_presets.clear();
                    file.hinge_presets.retain(|item| item.name == key.name && item.scope == key.origin);
                }
            }
            let count = file.handle_presets.len() + file.hinge_presets.len();
            if count == 0 {
                dialog.export = Some(export);
                dialog.error = Some(t("Select a scheme to export"));
                return;
            }
            if let Some(path) = rfd::FileDialog::new().add_filter("Placement schemes", &["json"]).set_file_name("dowel-craft-placement-schemes.json").save_file() {
                match serde_json::to_string_pretty(&file).map_err(|e| e.to_string()).and_then(|text| dowel::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))) {
                    Ok(()) => {
                        self.status = t(format!("Exported placement schemes: {count}"));
                        dialog.error = None;
                        dialog.export = None;
                    }
                    Err(error) => {
                        dialog.error = Some(error);
                        dialog.export = Some(export);
                    }
                }
            } else {
                dialog.export = Some(export);
            }
            return;
        }
        if !options.handle && !options.hinge || !options.project && !options.global {
            dialog.export = Some(export);
            dialog.error = Some(t("Select what to export"));
            return;
        }
        let (file, text) = match schemes::export_json(&project, &self.settings.place, options) {
            Ok(value) => value,
            Err(error) => {
                dialog.export = Some(export);
                dialog.error = Some(error);
                return;
            }
        };
        let count = file.handle_presets.len() + file.hinge_presets.len();
        if let Some(path) = rfd::FileDialog::new().add_filter("Placement schemes", &["json"]).set_file_name("dowel-craft-placement-schemes.json").save_file() {
            match dowel::write(&path, text) {
                Ok(()) => {
                    self.status = t(format!("Exported placement schemes: {count}"));
                    dialog.error = None;
                    dialog.export = None;
                }
                Err(error) => {
                    dialog.error = Some(format!("{}: {error}", path.display()));
                    dialog.export = Some(export);
                }
            }
        } else {
            dialog.export = Some(export);
        }
    }

    fn import_window(&mut self, ctx: &egui::Context, dialog: &mut PlaceDialog) {
        let Some(mut import) = dialog.import.take() else { return };
        let project = self.session.as_ref().map(|s| s.project.placement_schemes.clone()).unwrap_or_default();
        let preview = schemes::preview_import(&import.file, &project, &self.settings.place, import.target);
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        let title = if import.from_settings { t("Shared schemes to project") } else { t("Import placement schemes") };
        egui::Window::new(title)
            .id(egui::Id::unique("place_scheme_import"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                if import.from_settings {
                    ui.label(t("Choose shared schemes to add to this project. Shared settings are not changed."));
                }
                ui.label(t(format!("Found handle schemes: {}", import.file.handle_presets.len())));
                ui.label(t(format!("Found hinge schemes: {}", import.file.hinge_presets.len())));
                ui.label(t(format!("New: {}, matching: {}, conflicts: {}", preview.handle_new + preview.hinge_new, preview.handle_same + preview.hinge_same, preview.conflicts())));
                ui.separator();
                if !import.from_settings {
                    ui.label(t("Save imported schemes to"));
                    ui.radio_value(&mut import.target, ImportTarget::Both, t("Project and shared settings"));
                    ui.radio_value(&mut import.target, ImportTarget::ProjectOnly, t("Project only"));
                    ui.radio_value(&mut import.target, ImportTarget::GlobalOnly, t("Shared settings only"));
                    ui.separator();
                }
                ui.label(t("Existing schemes"));
                ui.radio_value(&mut import.mode, ImportMode::SkipExisting, t("Keep existing, add new only"));
                ui.radio_value(&mut import.mode, ImportMode::ReplaceExisting, t("Replace conflicting schemes"));
                if preview.conflicts() > 0 {
                    ui.colored_label(Color32::from_rgb(240, 180, 70), t(format!("Conflicts with existing schemes: {}", preview.conflicts())));
                }
                ui.separator();
                let can_import = preview.imported(import.mode) > 0;
                ui.horizontal(|ui| {
                    let label = if import.from_settings { t("Add to project") } else { t("Import schemes") };
                    if ui.add_enabled(can_import, egui::Button::new(label)).clicked() {
                        confirm = true;
                    }
                    if ui.button(t("Cancel")).clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if !confirm {
            dialog.import = Some(import);
            return;
        }
        let selected = schemes::selected_for_import(&import.file, &project, &self.settings.place, import.target, import.mode);
        let total = selected.handle_presets.len() + selected.hinge_presets.len();
        if total == 0 {
            dialog.error = Some(t("No schemes to import with the selected mode"));
            dialog.import = Some(import);
            return;
        }
        if import.target != ImportTarget::GlobalOnly {
            let handles: Vec<HandlePreset> = selected.handle_presets.iter().map(|item| HandlePreset { name: item.name.trim().to_string(), placement: item.placement.clone() }).collect();
            let hinges: Vec<HingePreset> = selected.hinge_presets.iter().map(|item| HingePreset { name: item.name.trim().to_string(), placement: item.placement.clone() }).collect();
            if self.exec_ret("placement.merge", json!({ "handle_presets": handles, "hinge_presets": hinges, "replace": true })).is_none() {
                dialog.error = self.error.clone();
                dialog.import = Some(import);
                return;
            }
        }
        if import.target != ImportTarget::ProjectOnly {
            let include_handle = true;
            let include_hinge = true;
            schemes::apply_to_settings(&selected, &mut self.settings.place, include_handle, include_hinge);
            self.settings.place.sanitize();
            self.settings.save();
        }
        self.status = t(format!("Imported placement schemes: {total}"));
        dialog.error = None;
        dialog.import = None;
        if total == 1 {
            let imported_handle = selected.handle_presets.first();
            let imported_hinge = selected.hinge_presets.first();
            let origin = if import.target == ImportTarget::GlobalOnly { SchemeOrigin::Global } else { SchemeOrigin::Project };
            match dialog.kind {
                PlaceKind::Handle => {
                    if let Some(item) = imported_handle {
                        let value = SchemeValue::Handle(item.placement.clone());
                        apply_scheme(&mut dialog.draft, dialog.kind, &value);
                        dialog.active_preset = Some(SchemeKey { name: item.name.trim().to_string(), origin });
                        dialog.preset_name = item.name.trim().to_string();
                    }
                }
                PlaceKind::Hinge => {
                    if let Some(item) = imported_hinge {
                        let value = SchemeValue::Hinge(item.placement.clone());
                        apply_scheme(&mut dialog.draft, dialog.kind, &value);
                        dialog.active_preset = Some(SchemeKey { name: item.name.trim().to_string(), origin });
                        dialog.preset_name = item.name.trim().to_string();
                    }
                }
            }
        }
    }
}

fn preset_controls(ui: &mut egui::Ui, dialog: &mut PlaceDialog, project: &PlacementSchemes, settings: &PlaceSettings, actions: &mut PresetActions) {
    let entries = schemes::entries(project, settings, dialog.kind.place_type());
    let mut picked = dialog.active_preset.clone();
    ui.horizontal_wrapped(|ui| {
        ui.strong(t("Placement scheme"));
        let label = picked.as_ref().and_then(|key| entries.iter().find(|entry| entry.key() == *key)).map(SchemeEntry::label).unwrap_or_else(|| t("Current settings"));
        egui::ComboBox::from_id_salt("place_scheme").selected_text(label).show_ui(ui, |ui| {
            ui.selectable_value(&mut picked, None, t("Current settings"));
            for entry in &entries {
                ui.selectable_value(&mut picked, Some(entry.key()), entry.label());
            }
        });
    });
    if picked != dialog.active_preset {
        dialog.active_preset = picked.clone();
        match picked.and_then(|key| entries.into_iter().find(|entry| entry.key() == key)) {
            Some(entry) => {
                apply_scheme(&mut dialog.draft, dialog.kind, &entry.value);
                dialog.preset_name = entry.name.clone();
            }
            None => {
                if dialog.active_preset.is_none() {
                    dialog.preset_name.clear();
                }
            }
        }
    }
    let selected = dialog.active_preset.as_ref().and_then(|key| {
        schemes::entries(project, settings, dialog.kind.place_type()).into_iter().find(|entry| entry.key() == *key)
    });
    if let Some(entry) = &selected
        && entry.conflict
    {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(Color32::from_rgb(240, 180, 70), t("This scheme differs from shared settings"));
            if ui.button(t("Compare…")).clicked() {
                actions.compare = true;
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(t("Scheme name"));
        ui.add(egui::TextEdit::singleline(&mut dialog.preset_name).desired_width(150.0));
        if ui.button(t("Save scheme")).clicked() {
            actions.save = true;
        }
        if ui.add_enabled(dialog.active_preset.is_some(), egui::Button::new(t("Delete scheme"))).clicked() {
            actions.delete = true;
        }
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(t("Import schemes…")).clicked() {
            actions.import = true;
        }
        if ui.button(t("Export schemes…")).clicked() {
            actions.export = true;
        }
        if ui.button(t("Shared schemes to project…")).clicked() {
            actions.transfer = true;
        }
    });
}

fn apply_scheme(draft: &mut PlaceSettings, kind: PlaceKind, value: &SchemeValue) {
    match (kind, value) {
        (PlaceKind::Handle, SchemeValue::Handle(placement)) => draft.handle = placement.clone(),
        (PlaceKind::Hinge, SchemeValue::Hinge(placement)) => draft.hinge = placement.clone(),
        _ => {}
    }
}

fn scheme_summary(kind: PlaceKind, value: &SchemeValue) -> String {
    match (kind, value) {
        (PlaceKind::Handle, SchemeValue::Handle(placement)) => schemes::summary_handle(placement),
        (PlaceKind::Hinge, SchemeValue::Hinge(placement)) => schemes::summary_hinge(placement),
        _ => String::new(),
    }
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

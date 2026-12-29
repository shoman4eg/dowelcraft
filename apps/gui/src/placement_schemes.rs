use std::collections::HashSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use dowel::hardware::{HandlePlacement, HingePlacement, PlacementSchemes};
use serde::{Deserialize, Serialize};

use crate::i18n::t;
use crate::settings::PlaceSettings;
use crate::App;

pub const EXPORT_FORMAT: &str = "dowel-craft-placement-schemes/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemeOrigin {
    Project,
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceType {
    Handle,
    Hinge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SchemeValue {
    Handle(HandlePlacement),
    Hinge(HingePlacement),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SchemeEntry {
    pub name: String,
    pub origin: SchemeOrigin,
    pub value: SchemeValue,
    pub conflict: bool,
}

impl SchemeEntry {
    pub fn key(&self) -> SchemeKey {
        SchemeKey { name: self.name.clone(), origin: self.origin }
    }

    pub fn label(&self) -> String {
        match (self.conflict, self.origin) {
            (true, SchemeOrigin::Project) => crate::i18n::t(format!("{} — project", self.name)),
            (true, SchemeOrigin::Global) => crate::i18n::t(format!("{} — shared settings", self.name)),
            _ => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemeKey {
    pub name: String,
    pub origin: SchemeOrigin,
}

pub fn handle_entries(project: &PlacementSchemes, settings: &PlaceSettings) -> Vec<SchemeEntry> {
    let mut entries = Vec::new();
    for preset in &project.handle_presets {
        let global = settings.handle_presets.iter().find(|other| other.name == preset.name);
        let conflict = global.is_some_and(|other| other.placement != preset.placement);
        entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Project, value: SchemeValue::Handle(preset.placement.clone()), conflict });
        if conflict && let Some(global) = global {
            entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Global, value: SchemeValue::Handle(global.placement.clone()), conflict: true });
        }
    }
    for preset in &settings.handle_presets {
        if !project.handle_presets.iter().any(|existing| existing.name == preset.name) {
            entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Global, value: SchemeValue::Handle(preset.placement.clone()), conflict: false });
        }
    }
    entries
}

pub fn hinge_entries(project: &PlacementSchemes, settings: &PlaceSettings) -> Vec<SchemeEntry> {
    let mut entries = Vec::new();
    for preset in &project.hinge_presets {
        let global = settings.hinge_presets.iter().find(|other| other.name == preset.name);
        let conflict = global.is_some_and(|other| other.placement != preset.placement);
        entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Project, value: SchemeValue::Hinge(preset.placement.clone()), conflict });
        if conflict && let Some(global) = global {
            entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Global, value: SchemeValue::Hinge(global.placement.clone()), conflict: true });
        }
    }
    for preset in &settings.hinge_presets {
        if !project.hinge_presets.iter().any(|existing| existing.name == preset.name) {
            entries.push(SchemeEntry { name: preset.name.clone(), origin: SchemeOrigin::Global, value: SchemeValue::Hinge(preset.placement.clone()), conflict: false });
        }
    }
    entries
}

pub fn entries(project: &PlacementSchemes, settings: &PlaceSettings, kind: PlaceType) -> Vec<SchemeEntry> {
    match kind {
        PlaceType::Handle => handle_entries(project, settings),
        PlaceType::Hinge => hinge_entries(project, settings),
    }
}

pub fn sync_project_into_settings(project: &PlacementSchemes, settings: &mut PlaceSettings) -> usize {
    let mut added = 0;
    let mut names: HashSet<String> = settings.handle_presets.iter().map(|preset| preset.name.clone()).collect();
    for preset in &project.handle_presets {
        if names.insert(preset.name.clone()) {
            settings.handle_presets.push(preset.clone());
            added += 1;
        }
    }
    let mut names: HashSet<String> = settings.hinge_presets.iter().map(|preset| preset.name.clone()).collect();
    for preset in &project.hinge_presets {
        if names.insert(preset.name.clone()) {
            settings.hinge_presets.push(preset.clone());
            added += 1;
        }
    }
    added
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExportedPreset<T> {
    pub name: String,
    pub placement: T,
    pub scope: SchemeOrigin,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SchemeFile {
    pub format: String,
    pub exported_at_ms: u64,
    #[serde(default)]
    pub handle_presets: Vec<ExportedPreset<HandlePlacement>>,
    #[serde(default)]
    pub hinge_presets: Vec<ExportedPreset<HingePlacement>>,
}

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions {
    pub project: bool,
    pub global: bool,
    pub handle: bool,
    pub hinge: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions { project: true, global: true, handle: true, hinge: true }
    }
}

pub fn build_export(project: &PlacementSchemes, settings: &PlaceSettings, options: ExportOptions) -> SchemeFile {
    let exported_at_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(u128::from(u64::MAX)) as u64;
    let mut file = SchemeFile { format: EXPORT_FORMAT.into(), exported_at_ms, handle_presets: Vec::new(), hinge_presets: Vec::new() };
    if options.handle {
        if options.project {
            file.handle_presets.extend(project.handle_presets.iter().map(|preset| ExportedPreset { name: preset.name.clone(), placement: preset.placement.clone(), scope: SchemeOrigin::Project }));
        }
        if options.global {
            file.handle_presets.extend(settings.handle_presets.iter().filter(|preset| !options.project || !project.handle_presets.iter().any(|p| p.name == preset.name && p.placement == preset.placement)).map(|preset| ExportedPreset { name: preset.name.clone(), placement: preset.placement.clone(), scope: SchemeOrigin::Global }));
        }
    }
    if options.hinge {
        if options.project {
            file.hinge_presets.extend(project.hinge_presets.iter().map(|preset| ExportedPreset { name: preset.name.clone(), placement: preset.placement.clone(), scope: SchemeOrigin::Project }));
        }
        if options.global {
            file.hinge_presets.extend(settings.hinge_presets.iter().filter(|preset| !options.project || !project.hinge_presets.iter().any(|p| p.name == preset.name && p.placement == preset.placement)).map(|preset| ExportedPreset { name: preset.name.clone(), placement: preset.placement.clone(), scope: SchemeOrigin::Global }));
        }
    }
    file
}

pub fn export_json(project: &PlacementSchemes, settings: &PlaceSettings, options: ExportOptions) -> Result<(SchemeFile, String), String> {
    let file = build_export(project, settings, options);
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    Ok((file, text))
}

pub fn parse_file(text: &str) -> Result<SchemeFile, String> {
    let file: SchemeFile = serde_json::from_str(text).map_err(|e| format!("Invalid scheme file: {e}"))?;
    if file.format != EXPORT_FORMAT {
        return Err(format!("Unsupported scheme file format “{}”", file.format));
    }
    for preset in &file.handle_presets {
        if preset.name.trim().is_empty() {
            return Err("A handle scheme has no name".into());
        }
        validate_handle(&preset.placement)?;
    }
    for preset in &file.hinge_presets {
        if preset.name.trim().is_empty() {
            return Err("A hinge scheme has no name".into());
        }
        validate_hinge(&preset.placement)?;
    }
    Ok(file)
}

pub fn read_file(path: &Path) -> Result<SchemeFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_file(&text)
}

fn validate_handle(placement: &HandlePlacement) -> Result<(), String> {
    if !placement.horizontal_offset.is_finite() || placement.horizontal_offset < 0.0 || !placement.vertical_offset.is_finite() || placement.vertical_offset < 0.0 {
        return Err("A handle scheme has invalid offsets".into());
    }
    Ok(())
}

fn validate_hinge(placement: &HingePlacement) -> Result<(), String> {
    let valid_rules = placement.count_rules.iter().try_fold(0.0, |previous, rule| {
        (rule.max_span.is_finite() && rule.max_span > previous && (2..=8).contains(&rule.count)).then_some(rule.max_span)
    });
    if !(2..=8).contains(&placement.count) || !placement.end_offset.is_finite() || placement.end_offset < 0.0 || !placement.grid_origin.is_finite() || (placement.auto_count && !placement.count_rules.is_empty() && valid_rules.is_none()) {
        return Err("A hinge scheme has invalid count rules or offsets".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    SkipExisting,
    ReplaceExisting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportTarget {
    Both,
    ProjectOnly,
    GlobalOnly,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportPreview {
    pub handle_new: usize,
    pub handle_same: usize,
    pub handle_conflict: usize,
    pub hinge_new: usize,
    pub hinge_same: usize,
    pub hinge_conflict: usize,
}

impl ImportPreview {
    pub fn conflicts(&self) -> usize {
        self.handle_conflict + self.hinge_conflict
    }

    pub fn imported(&self, mode: ImportMode) -> usize {
        self.handle_new + self.hinge_new + match mode {
            ImportMode::SkipExisting => 0,
            ImportMode::ReplaceExisting => self.handle_conflict + self.hinge_conflict,
        }
    }
}

fn project_handle<'a>(project: &'a PlacementSchemes, name: &str) -> Option<&'a HandlePlacement> {
    project.handle_presets.iter().find(|preset| preset.name == name).map(|preset| &preset.placement)
}

fn global_handle<'a>(settings: &'a PlaceSettings, name: &str) -> Option<&'a HandlePlacement> {
    settings.handle_presets.iter().find(|preset| preset.name == name).map(|preset| &preset.placement)
}

fn project_hinge<'a>(project: &'a PlacementSchemes, name: &str) -> Option<&'a HingePlacement> {
    project.hinge_presets.iter().find(|preset| preset.name == name).map(|preset| &preset.placement)
}

fn global_hinge<'a>(settings: &'a PlaceSettings, name: &str) -> Option<&'a HingePlacement> {
    settings.hinge_presets.iter().find(|preset| preset.name == name).map(|preset| &preset.placement)
}

pub fn preview_import(file: &SchemeFile, project: &PlacementSchemes, settings: &PlaceSettings, target: ImportTarget) -> ImportPreview {
    let mut preview = ImportPreview::default();
    for item in &file.handle_presets {
        let name = item.name.trim();
        let current: Vec<&HandlePlacement> = match target {
            ImportTarget::Both => [project_handle(project, name), global_handle(settings, name)].into_iter().flatten().collect(),
            ImportTarget::ProjectOnly => project_handle(project, name).into_iter().collect(),
            ImportTarget::GlobalOnly => global_handle(settings, name).into_iter().collect(),
        };
        if current.is_empty() {
            preview.handle_new += 1;
        } else if current.iter().any(|placement| **placement != item.placement) {
            preview.handle_conflict += 1;
        } else {
            preview.handle_same += 1;
        }
    }
    for item in &file.hinge_presets {
        let name = item.name.trim();
        let current: Vec<&HingePlacement> = match target {
            ImportTarget::Both => [project_hinge(project, name), global_hinge(settings, name)].into_iter().flatten().collect(),
            ImportTarget::ProjectOnly => project_hinge(project, name).into_iter().collect(),
            ImportTarget::GlobalOnly => global_hinge(settings, name).into_iter().collect(),
        };
        if current.is_empty() {
            preview.hinge_new += 1;
        } else if current.iter().any(|placement| **placement != item.placement) {
            preview.hinge_conflict += 1;
        } else {
            preview.hinge_same += 1;
        }
    }
    preview
}

pub fn selected_for_import(file: &SchemeFile, project: &PlacementSchemes, settings: &PlaceSettings, target: ImportTarget, mode: ImportMode) -> SchemeFile {
    let mut selected = file.clone();
    selected.exported_at_ms = file.exported_at_ms;
    let keep_handle = |item: &ExportedPreset<HandlePlacement>| -> bool {
        let name = item.name.trim();
        let current: Vec<&HandlePlacement> = match target {
            ImportTarget::Both => [project_handle(project, name), global_handle(settings, name)].into_iter().flatten().collect(),
            ImportTarget::ProjectOnly => project_handle(project, name).into_iter().collect(),
            ImportTarget::GlobalOnly => global_handle(settings, name).into_iter().collect(),
        };
        current.is_empty() || (mode == ImportMode::ReplaceExisting && current.iter().any(|placement| **placement != item.placement))
    };
    let keep_hinge = |item: &ExportedPreset<HingePlacement>| -> bool {
        let name = item.name.trim();
        let current: Vec<&HingePlacement> = match target {
            ImportTarget::Both => [project_hinge(project, name), global_hinge(settings, name)].into_iter().flatten().collect(),
            ImportTarget::ProjectOnly => project_hinge(project, name).into_iter().collect(),
            ImportTarget::GlobalOnly => global_hinge(settings, name).into_iter().collect(),
        };
        current.is_empty() || (mode == ImportMode::ReplaceExisting && current.iter().any(|placement| **placement != item.placement))
    };
    selected.handle_presets.retain(keep_handle);
    selected.hinge_presets.retain(keep_hinge);
    selected
}

pub fn apply_to_settings(file: &SchemeFile, settings: &mut PlaceSettings, include_handle: bool, include_hinge: bool) {
    if include_handle {
        for item in &file.handle_presets {
            settings.save_handle_preset(item.name.trim(), &item.placement);
        }
    }
    if include_hinge {
        for item in &file.hinge_presets {
            settings.save_hinge_preset(item.name.trim(), &item.placement);
        }
    }
}

pub fn summary_handle(placement: &HandlePlacement) -> String {
    let orientation = match placement.orientation {
        dowel::hardware::HandleOrientation::Auto => t("auto"),
        dowel::hardware::HandleOrientation::Horizontal => t("horizontal"),
        dowel::hardware::HandleOrientation::Vertical => t("vertical"),
    };
    let horizontal = match placement.horizontal {
        dowel::hardware::HorizontalAnchor::Center => t("center"),
        dowel::hardware::HorizontalAnchor::Left => t(format!("left {} mm", placement.horizontal_offset)),
        dowel::hardware::HorizontalAnchor::Right => t(format!("right {} mm", placement.horizontal_offset)),
        dowel::hardware::HorizontalAnchor::Auto => t(format!("auto {} mm", placement.horizontal_offset)),
    };
    let vertical = match placement.vertical {
        dowel::hardware::VerticalAnchor::Center => t("center"),
        dowel::hardware::VerticalAnchor::Top => t(format!("top {} mm", placement.vertical_offset)),
        dowel::hardware::VerticalAnchor::Bottom => t(format!("bottom {} mm", placement.vertical_offset)),
    };
    format!("{orientation} · {horizontal} · {vertical}")
}

pub fn conflict_names(project: &PlacementSchemes, settings: &PlaceSettings) -> Vec<String> {
    let mut names: Vec<String> = handle_entries(project, settings).into_iter().filter(|entry| entry.conflict && entry.origin == SchemeOrigin::Project).map(|entry| format!("{} ({})", entry.name, crate::i18n::t("handle"))).collect();
    names.extend(hinge_entries(project, settings).into_iter().filter(|entry| entry.conflict && entry.origin == SchemeOrigin::Project).map(|entry| format!("{} ({})", entry.name, crate::i18n::t("hinge"))));
    names
}

impl App {
    pub(crate) fn sync_placement_schemes_from_project(&mut self) {
        let Some(session) = &self.session else { return };
        let project = session.project.placement_schemes.clone();
        if sync_project_into_settings(&project, &mut self.settings.place) > 0 {
            self.settings.place.sanitize();
            self.settings.save();
        }
    }

    pub(crate) fn export_shared_placement_schemes(&mut self) {
        let settings = PlaceSettings { handle_presets: self.settings.place.handle_presets.clone(), hinge_presets: self.settings.place.hinge_presets.clone(), ..Default::default() };
        let options = ExportOptions { project: false, global: true, handle: true, hinge: true };
        let Ok((file, text)) = export_json(&PlacementSchemes::default(), &settings, options) else { return };
        let count = file.handle_presets.len() + file.hinge_presets.len();
        if let Some(path) = rfd::FileDialog::new().add_filter("Placement schemes", &["json"]).set_file_name("dowel-craft-placement-schemes.json").save_file() {
            match dowel::write(&path, text) {
                Ok(()) => self.status = t(format!("Exported placement schemes: {count}")),
                Err(error) => self.error = Some(format!("{}: {error}", path.display())),
            }
        }
    }

    pub(crate) fn import_shared_placement_schemes(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Placement schemes", &["json"]).pick_file() else { return };
        let file = match read_file(&path) {
            Ok(file) => file,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        let project = PlacementSchemes::default();
        let preview = preview_import(&file, &project, &self.settings.place, ImportTarget::GlobalOnly);
        let selected = selected_for_import(&file, &project, &self.settings.place, ImportTarget::GlobalOnly, ImportMode::SkipExisting);
        let count = selected.handle_presets.len() + selected.hinge_presets.len();
        apply_to_settings(&selected, &mut self.settings.place, true, true);
        self.settings.place.sanitize();
        self.settings.save();
        let skipped = preview.conflicts();
        self.status = if skipped > 0 { t(format!("Imported placement schemes: {count}; conflicts skipped: {skipped}")) } else { t(format!("Imported placement schemes: {count}")) };
    }

    pub(crate) fn scheme_conflicts_window(&mut self, ctx: &egui::Context) {
        let Some(open) = self.scheme_conflicts.take() else { return };
        let mut window_open = true;
        egui::Window::new(t("Placement scheme conflicts"))
            .id(egui::Id::unique("placement_conflicts"))
            .open(&mut window_open)
            .collapsible(false)
            .resizable(true)
            .default_size([420.0, 240.0])
            .show(ctx, |ui| {
                if open.is_empty() {
                    ui.label(t("There are no conflicts between project and shared placement schemes."));
                } else {
                    ui.label(t("The following schemes differ between the project and shared settings:"));
                    for name in &open {
                        ui.label(name);
                    }
                    ui.weak(t("Resolve them in the placement dialog with the “Compare…” action."));
                }
            });
        if window_open {
            self.scheme_conflicts = Some(open);
        }
    }
}

pub fn conflict_names_for_app(app: &App) -> Vec<String> {
    let project = app.session.as_ref().map(|session| session.project.placement_schemes.clone()).unwrap_or_default();
    conflict_names(&project, &app.settings.place)
}

impl App {
    pub(crate) fn open_scheme_conflicts(&mut self) {
        self.scheme_conflicts = Some(conflict_names_for_app(self));
    }
}

pub fn summary_hinge(placement: &HingePlacement) -> String {
    let count = if placement.auto_count {
        crate::i18n::t(format!("automatic, {} rules", placement.count_rules.len()))
    } else {
        crate::i18n::t(format!("{} pcs", placement.count))
    };
    format!("{} · {} · {}", count, crate::i18n::t(format!("end offset {} mm", placement.end_offset)), if placement.system32 { crate::i18n::t("32 mm grid") } else { crate::i18n::t("evenly") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dowel::design::{Project, Session};
    use dowel::hardware::{HandleOrientation, HandlePreset, HingePreset};

    fn handle(name: &str, orientation: HandleOrientation) -> HandlePreset {
        HandlePreset { name: name.into(), placement: HandlePlacement { orientation, ..Default::default() } }
    }

    fn hinge(name: &str, count: usize) -> HingePreset {
        HingePreset { name: name.into(), placement: HingePlacement { auto_count: false, count, ..Default::default() } }
    }

    #[test]
    fn combined_catalog_marks_only_different_same_name_as_conflict() {
        let project = PlacementSchemes { handle_presets: vec![handle("Right", HandleOrientation::Vertical), handle("Same", HandleOrientation::Auto)], ..Default::default() };
        let settings = PlaceSettings { handle_presets: vec![handle("Right", HandleOrientation::Horizontal), handle("Same", HandleOrientation::Auto), handle("Global only", HandleOrientation::Auto)], ..Default::default() };
        let list = handle_entries(&project, &settings);
        assert_eq!(list.len(), 4);
        let right: Vec<_> = list.iter().filter(|entry| entry.name == "Right").collect();
        assert_eq!(right.len(), 2);
        assert!(right.iter().all(|entry| entry.conflict));
        assert_eq!(right.iter().map(|entry| entry.origin).collect::<Vec<_>>(), vec![SchemeOrigin::Project, SchemeOrigin::Global]);
        let same: Vec<_> = list.iter().filter(|entry| entry.name == "Same").collect();
        assert_eq!(same.len(), 1);
        assert!(!same[0].conflict);
        assert_eq!(list.last().unwrap().origin, SchemeOrigin::Global);
    }

    #[test]
    fn opening_project_adds_missing_global_schemes_without_overwriting() {
        let project = PlacementSchemes { handle_presets: vec![handle("Right", HandleOrientation::Vertical), handle("Project only", HandleOrientation::Auto)], hinge_presets: vec![hinge("Right", 3)] };
        let mut settings = PlaceSettings { handle_presets: vec![handle("Right", HandleOrientation::Horizontal)], hinge_presets: vec![hinge("Right", 4)], ..Default::default() };
        assert_eq!(sync_project_into_settings(&project, &mut settings), 1);
        assert_eq!(settings.handle_presets.iter().find(|preset| preset.name == "Right").unwrap().placement.orientation, HandleOrientation::Horizontal);
        assert!(settings.handle_presets.iter().any(|preset| preset.name == "Project only"));
        assert_eq!(settings.hinge_presets.iter().find(|preset| preset.name == "Right").unwrap().placement.count, 4);
        assert_eq!(sync_project_into_settings(&project, &mut settings), 0);
    }

    #[test]
    fn export_import_preview_modes_and_targets() {
        let project = PlacementSchemes { handle_presets: vec![handle("Right", HandleOrientation::Vertical)], ..Default::default() };
        let settings = PlaceSettings { handle_presets: vec![handle("Right", HandleOrientation::Horizontal), handle("Shared", HandleOrientation::Auto)], hinge_presets: vec![hinge("Two", 2)], ..Default::default() };
        let mut file = build_export(&project, &settings, ExportOptions::default());
        file.handle_presets.push(ExportedPreset { name: "New".into(), placement: HandlePlacement::default(), scope: SchemeOrigin::Global });
        let preview = preview_import(&file, &project, &settings, ImportTarget::Both);
        assert_eq!((preview.handle_conflict, preview.handle_same, preview.handle_new), (2, 1, 1));
        let selected = selected_for_import(&file, &project, &settings, ImportTarget::Both, ImportMode::SkipExisting);
        assert_eq!(selected.handle_presets.len(), 1);
        let selected = selected_for_import(&file, &project, &settings, ImportTarget::Both, ImportMode::ReplaceExisting);
        assert_eq!(selected.handle_presets.len(), 3);
        let json = serde_json::to_string(&file).unwrap();
        let parsed = parse_file(&json).unwrap();
        assert_eq!(parsed, file);
        assert!(parse_file("{bad").is_err());
    }

    #[test]
    fn app_opening_syncs_project_schemes_to_global_without_overwriting_conflicts() {
        let mut settings = App::default().settings;
        settings.place.handle_presets = vec![handle("Shared", HandleOrientation::Horizontal)];
        let mut project = Project::new("Portable");
        project.placement_schemes = PlacementSchemes {
            handle_presets: vec![handle("Shared", HandleOrientation::Vertical), handle("Project only", HandleOrientation::Auto)],
            hinge_presets: vec![hinge("Project hinge", 3)],
        };
        let mut app = App { settings, session: Some(Session::new(project)), ..App::default() };
        app.sync_placement_schemes_from_project();
        assert_eq!(app.settings.place.handle_presets.iter().find(|preset| preset.name == "Shared").unwrap().placement.orientation, HandleOrientation::Horizontal);
        assert!(app.settings.place.handle_presets.iter().any(|preset| preset.name == "Project only"));
        assert!(app.settings.place.hinge_presets.iter().any(|preset| preset.name == "Project hinge"));
        let conflicts = conflict_names(&app.session.as_ref().unwrap().project.placement_schemes, &app.settings.place);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].starts_with("Shared"));
    }

    #[test]
    fn invalid_import_file_is_rejected() {
        let file = SchemeFile { format: "wrong".into(), exported_at_ms: 0, handle_presets: Vec::new(), hinge_presets: Vec::new() };
        assert!(parse_file(&serde_json::to_string(&file).unwrap()).is_err());
        let file = SchemeFile { format: EXPORT_FORMAT.into(), exported_at_ms: 0, handle_presets: vec![ExportedPreset { name: " ".into(), placement: HandlePlacement::default(), scope: SchemeOrigin::Global }], hinge_presets: Vec::new() };
        assert!(parse_file(&serde_json::to_string(&file).unwrap()).is_err());
        let bad = HingePlacement { count: 1, ..Default::default() };
        let file = SchemeFile { format: EXPORT_FORMAT.into(), exported_at_ms: 0, handle_presets: Vec::new(), hinge_presets: vec![ExportedPreset { name: "Bad".into(), placement: bad, scope: SchemeOrigin::Project }] };
        assert!(parse_file(&serde_json::to_string(&file).unwrap()).is_err());
    }
}

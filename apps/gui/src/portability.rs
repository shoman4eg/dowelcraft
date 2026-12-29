use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use dowel::design::{Object, Project};
use eframe::egui::{self, Color32};
use serde_json::{Value, json};

use crate::i18n::t;
use crate::App;

#[derive(Clone)]
pub struct Dependency {
    pub source: String,
    pub uses: usize,
    pub resolved: Option<PathBuf>,
    pub in_project: bool,
}

pub struct DependencyDialog {
    pub entries: Vec<Dependency>,
    pub message: Option<String>,
    pub error: Option<String>,
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn relative_path(from_file: &Path, target: &Path) -> Option<String> {
    let from_dir = absolute(from_file).parent()?.to_path_buf();
    let from = absolute(&from_dir);
    let target = absolute(target);
    let split = |path: &Path| -> Vec<OsString> { path.components().filter(|part| !matches!(part, std::path::Component::CurDir)).map(|part| part.as_os_str().to_os_string()).collect() };
    let a = split(&from);
    let b = split(&target);
    let common = a.iter().zip(&b).take_while(|(left, right)| left == right).count();
    if common == 0 || (a.first().is_some_and(|part| part == "/" || part == "\\") != b.first().is_some_and(|part| part == "/" || part == "\\")) {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..a.len() {
        parts.push("..".into());
    }
    for part in &b[common..] {
        parts.push(part.to_string_lossy().into_owned());
    }
    Some(parts.join("/"))
}

fn find_file(dir: &Path, name: &std::ffi::OsStr) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        } else if path.file_name() == Some(name) {
            return Some(absolute(&path));
        }
    }
    for dir in dirs {
        if let Some(found) = find_file(&dir, name) {
            return Some(found);
        }
    }
    None
}

pub fn resolve_source(source: &str, project_file: Option<&Path>, library_dirs: &[String]) -> Option<PathBuf> {
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let raw = PathBuf::from(source);
    if raw.is_absolute() {
        return raw.is_file().then_some(raw);
    }
    if let Some(project_file) = project_file
        && let Some(dir) = absolute(project_file).parent()
    {
        let candidate = dir.join(&raw);
        if candidate.is_file() {
            return Some(absolute(&candidate));
        }
    }
    if raw.is_file() {
        return Some(absolute(&raw));
    }
    let name = raw.file_name()?;
    library_dirs.iter().find_map(|dir| find_file(Path::new(dir), name))
}

pub fn used_sources(project: &Project) -> Vec<(String, usize)> {
    let mut sources: BTreeMap<String, usize> = BTreeMap::new();
    for (furniture, _) in dowel::design::furniture(project) {
        if !furniture.source.trim().is_empty() {
            *sources.entry(furniture.source).or_default() += 1;
        }
    }
    sources.into_iter().collect()
}

fn rewrite_sources(project: &mut Project, project_file: &Path) {
    fn walk(list: &mut [Object], project_file: &Path) {
        for object in list {
            match object {
                Object::Furniture(furniture) => {
                    let source = PathBuf::from(furniture.source.trim());
                    if source.as_os_str().is_empty() || source.is_relative() {
                        continue;
                    }
                    if let Some(relative) = relative_path(project_file, &source) {
                        furniture.source = relative;
                    }
                }
                Object::Block(block) => walk(&mut block.children, project_file),
                Object::Panel(_) => {}
            }
        }
    }
    walk(&mut project.objects, project_file);
}

pub fn project_for_save(project: &Project, project_file: &Path) -> Project {
    let mut copy = project.clone();
    rewrite_sources(&mut copy, project_file);
    copy
}

impl App {
    pub(crate) fn open_dependencies_dialog(&mut self) {
        let Some(session) = &self.session else { return };
        let entries = used_sources(&session.project)
            .into_iter()
            .map(|(source, uses)| {
                let resolved = resolve_source(&source, self.path.as_deref(), &self.library.dirs);
                let in_project = resolved.as_ref().is_some_and(|path| self.path.as_ref().is_some_and(|project| absolute(path).starts_with(absolute(project).parent().unwrap_or(Path::new("")))));
                Dependency { source, uses, resolved, in_project }
            })
            .collect();
        self.dependencies_dialog = Some(DependencyDialog { entries, message: None, error: None });
    }

    fn rebuild_dependencies(&mut self) {
        let Some(session) = &self.session else { return };
        let entries = used_sources(&session.project)
            .into_iter()
            .map(|(source, uses)| {
                let resolved = resolve_source(&source, self.path.as_deref(), &self.library.dirs);
                let in_project = resolved.as_ref().is_some_and(|path| self.path.as_ref().is_some_and(|project| absolute(path).starts_with(absolute(project).parent().unwrap_or(Path::new("")))));
                Dependency { source, uses, resolved, in_project }
            })
            .collect();
        if let Some(dialog) = &mut self.dependencies_dialog {
            dialog.entries = entries;
        }
    }

    fn collect_hardware(&mut self) -> Result<(usize, usize), String> {
        let Some(project_file) = self.path.clone() else {
            return Err(t("Save the project first: furniture is collected beside the .dcraft file"));
        };
        let project = self.session.as_ref().ok_or("The project is read-only")?.project.clone();
        let hardware_dir = project_file.parent().unwrap_or(Path::new(".")).join("hardware");
        let sources = used_sources(&project);
        let mut written = 0;
        let mut links: Vec<Value> = Vec::new();
        let mut used_names: HashSet<String> = HashSet::new();
        std::fs::create_dir_all(&hardware_dir).map_err(|error| format!("{}: {error}", hardware_dir.display()))?;
        for (source, _) in &sources {
            let resolved = resolve_source(source, Some(&project_file), &self.library.dirs).ok_or_else(|| t(format!("Hardware model not found: {source}")))?;
            let bytes = std::fs::read(&resolved).map_err(|error| format!("{}: {error}", resolved.display()))?;
            let original_name = resolved.file_name().and_then(|name| name.to_str()).unwrap_or("model.fr3d");
            let mut target = hardware_dir.join(original_name);
            let mut number = 2;
            loop {
                if used_names.insert(target.file_name().unwrap_or_default().to_string_lossy().into_owned()) {
                    break;
                }
                let stem = Path::new(original_name).file_stem().and_then(|stem| stem.to_str()).unwrap_or("model");
                let extension = Path::new(original_name).extension().and_then(|ext| ext.to_str()).unwrap_or("fr3d");
                target = hardware_dir.join(format!("{stem}-{number}.{extension}"));
                number += 1;
            }
            if target.is_file() {
                let existing = std::fs::read(&target).ok();
                if existing.as_deref() != Some(bytes.as_slice()) {
                    let stem = Path::new(original_name).file_stem().and_then(|stem| stem.to_str()).unwrap_or("model");
                    let extension = Path::new(original_name).extension().and_then(|ext| ext.to_str()).unwrap_or("fr3d");
                    let mut number = 2;
                    loop {
                        let candidate = hardware_dir.join(format!("{stem}-{number}.{extension}"));
                        if !candidate.exists() || std::fs::read(&candidate).ok().as_deref() == Some(bytes.as_slice()) {
                            target = candidate;
                            break;
                        }
                        number += 1;
                    }
                }
            }
            if !target.is_file() {
                dowel::write(&target, &bytes).map_err(|error| format!("{}: {error}", target.display()))?;
                written += 1;
            }
            let relative = relative_path(&project_file, &target).ok_or_else(|| t("Cannot make the hardware path relative to the project"))?;
            if relative != *source {
                links.push(json!({ "from": source, "to": relative }));
            }
        }
        if !links.is_empty() && self.exec_ret("furniture.relink", json!({ "map": links })).is_none() {
            return Err(self.error.clone().unwrap_or_else(|| "furniture.relink failed".into()));
        }
        Ok((written, links.len()))
    }

    pub(crate) fn dependencies_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dependencies_dialog.take() else { return };
        let mut open = true;
        let mut close_button = false;
        let mut action = None;
        let editable = self.session.is_some();
        egui::Window::new(t("Project hardware dependencies"))
            .id(egui::Id::unique("project_dependencies"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([560.0, 420.0])
            .show(ctx, |ui| {
                ui.label(t("External .fr3d models used by the project. Collecting copies them into the hardware folder beside the .dcraft file."));
                ui.separator();
                if dialog.entries.is_empty() {
                    ui.weak(t("No external hardware models are used in this project."));
                }
                for (index, entry) in dialog.entries.iter().enumerate() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let name = Path::new(&entry.source).file_name().map_or_else(|| entry.source.clone(), |name| name.to_string_lossy().into_owned());
                            ui.strong(name);
                            ui.weak(t(format!("uses: {}", entry.uses)));
                        });
                        ui.weak(&entry.source);
                        if let Some(path) = &entry.resolved {
                            if entry.in_project {
                                ui.colored_label(Color32::from_rgb(110, 210, 150), t("In the project folder"));
                            } else {
                                ui.colored_label(Color32::from_rgb(130, 180, 230), t(format!("Found: {}", path.display())));
                            }
                        } else {
                            ui.colored_label(Color32::from_rgb(230, 90, 80), t("File not found"));
                        }
                        if editable && ui.small_button(t("Replace model…")).clicked() {
                            action = Some(index);
                        }
                    });
                }
                if let Some(message) = &dialog.message {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(110, 210, 150), message);
                }
                if let Some(error) = &dialog.error {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(230, 90, 80), error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(editable && !dialog.entries.is_empty(), egui::Button::new(t("Collect used models into project"))).clicked() {
                        match self.collect_hardware() {
                            Ok((written, linked)) => {
                                dialog.message = Some(t(format!("Copied files: {written} · updated links: {linked}")));
                                dialog.error = None;
                            }
                            Err(error) => dialog.error = Some(error),
                        }
                        self.rebuild_dependencies();
                        if let Some(current) = &self.dependencies_dialog {
                            dialog.entries = current.entries.clone();
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("Close")).clicked() {
                            close_button = true;
                        }
                    });
                });
            });
        if close_button {
            open = false;
        }
        if let Some(index) = action
            && let Some(entry) = dialog.entries.get(index).cloned()
            && let Some(path) = rfd::FileDialog::new().add_filter("FR3D model", &["fr3d"]).pick_file()
        {
            match dowel::library::read(&path) {
                Ok(_) => {
                    let new_source = path.display().to_string();
                    if self.exec_ret("furniture.relink", json!({ "map": [{ "from": entry.source, "to": new_source }] })).is_some() {
                        dialog.message = Some(t("Hardware model replaced"));
                        dialog.error = None;
                        self.rebuild_dependencies();
                        if let Some(current) = &self.dependencies_dialog {
                            dialog.entries = current.entries.clone();
                        }
                    } else {
                        dialog.error = self.error.clone();
                    }
                }
                Err(error) => dialog.error = Some(error),
            }
        }
        if open && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dependencies_dialog = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_roundtrip_between_project_and_hardware_folder() {
        let base = std::env::temp_dir().join(format!("dowel-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("hardware")).unwrap();
        let project = base.join("kitchen.dcraft");
        let file = base.join("hardware").join("handle.fr3d");
        std::fs::write(&file, b"model").unwrap();
        assert_eq!(relative_path(&project, &file).as_deref(), Some("hardware/handle.fr3d"));
        let mut p = Project::new("Portable");
        p.objects.push(Object::Furniture(dowel::design::Furniture { id: 2, name: "Handle".into(), kind: "Handle".into(), source: file.display().to_string(), frame: Default::default(), holes: Vec::new(), lo: [0.0; 3], hi: [0.0; 3] }));
        let saved = project_for_save(&p, &project);
        let Object::Furniture(furniture) = &saved.objects[0] else { panic!("furniture expected") };
        assert_eq!(furniture.source, "hardware/handle.fr3d");
        let mut loaded = saved.clone();
        loaded.resolve_hardware_sources(&project);
        let Object::Furniture(furniture) = &loaded.objects[0] else { panic!("furniture expected") };
        assert!(Path::new(&furniture.source).is_file());
        assert_eq!(resolve_source("hardware/handle.fr3d", Some(&project), &[]), Some(absolute(&file)));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn collecting_hardware_copies_used_models_and_relinks_project() {
        let base = std::env::temp_dir().join(format!("dowel-collect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let source_dir = base.join("library");
        std::fs::create_dir_all(&source_dir).unwrap();
        let model = source_dir.join("handle.fr3d");
        std::fs::write(&model, b"model-bytes").unwrap();
        let project_path = base.join("cabinet.dcraft");
        let mut project = Project::new("Collect");
        project.objects.push(Object::Furniture(dowel::design::Furniture {
            id: 2,
            name: "Handle".into(),
            kind: "Handle".into(),
            source: model.display().to_string(),
            frame: Default::default(),
            holes: Vec::new(),
            lo: [0.0; 3],
            hi: [0.0; 3],
        }));
        let mut app = App { path: Some(project_path.clone()), session: Some(dowel::design::Session::new(project)), ..App::default() };
        let first = app.collect_hardware().unwrap();
        assert_eq!(first, (1, 1));
        let packaged = base.join("hardware").join("handle.fr3d");
        assert_eq!(std::fs::read(&packaged).unwrap(), b"model-bytes");
        let Object::Furniture(furniture) = &app.session.as_ref().unwrap().project.objects[0] else { panic!("furniture expected") };
        assert_eq!(furniture.source, "hardware/handle.fr3d");
        assert_eq!(resolve_source(&furniture.source, Some(&project_path), &[]), Some(absolute(&packaged)));
        assert_eq!(app.collect_hardware().unwrap(), (0, 0));
        let saved = project_for_save(&app.session.as_ref().unwrap().project, &project_path);
        let Object::Furniture(furniture) = &saved.objects[0] else { panic!("furniture expected") };
        assert_eq!(furniture.source, "hardware/handle.fr3d");
        dowel::write(&project_path, saved.save()).unwrap();
        std::fs::remove_dir_all(&source_dir).unwrap();
        let opened = dowel::job::Job::open(&project_path).unwrap();
        let reopened = opened.project.unwrap();
        let Object::Furniture(furniture) = &reopened.objects[0] else { panic!("furniture expected") };
        assert_eq!(PathBuf::from(&furniture.source), absolute(&packaged));
        assert!(Path::new(&furniture.source).is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}

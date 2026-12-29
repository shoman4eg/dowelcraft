//! "Project dependencies": the hardware models (`.fr3d`) a project uses, missing ones, and collecting them into the
//! `hardware` folder beside the project file, so the folder can be moved to another computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32};
use serde_json::json;

use crate::App;
use crate::i18n::t;

struct Dependency {
    source: String,
    uses: usize,
    found: bool,
    in_project: bool,
}

pub struct DependencyDialog {
    /// The project revision `entries` were made at.
    revision: Option<u64>,
    entries: Vec<Dependency>,
    message: Option<Result<String, String>>,
}

/// A file in `dir` for a copy of `name`: the one with these bytes already there, else a free name (`name-2.fr3d`).
fn place_for(dir: &Path, name: &Path, bytes: &[u8]) -> PathBuf {
    let part = |s: Option<&std::ffi::OsStr>, or: &str| s.map_or_else(|| or.to_string(), |s| s.to_string_lossy().into_owned());
    let (stem, ext) = (part(name.file_stem(), "model"), part(name.extension(), "fr3d"));
    let mut target = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while target.exists() && std::fs::read(&target).ok().as_deref() != Some(bytes) {
        target = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }
    target
}

impl App {
    pub(crate) fn open_dependencies_dialog(&mut self) {
        self.dependencies_dialog = Some(DependencyDialog { revision: None, entries: Vec::new(), message: None });
    }

    fn dependencies(&self) -> Vec<Dependency> {
        let Some(session) = &self.session else { return Vec::new() };
        let mut uses: BTreeMap<String, usize> = BTreeMap::new();
        for (f, _) in dowel::design::furniture(&session.project) {
            if !f.source.trim().is_empty() {
                *uses.entry(f.source).or_default() += 1;
            }
        }
        let folder = self.path.as_ref().and_then(|p| std::path::absolute(p).ok()).and_then(|p| p.parent().map(Path::to_path_buf));
        let entry = |(source, uses): (String, usize)| {
            let file = Path::new(&source);
            Dependency { found: file.is_file(), in_project: folder.as_ref().is_some_and(|f| file.starts_with(f)), source, uses }
        };
        uses.into_iter().map(entry).collect()
    }

    /// Copy the models from elsewhere into `hardware/` and point the project at the copies: (files written, links changed).
    fn collect_hardware(&mut self) -> Result<(usize, usize), String> {
        let project_file = self.path.as_ref().ok_or("Save the project first: hardware is collected beside the .dcraft file")?;
        let folder = std::path::absolute(project_file).map_err(|e| e.to_string())?.parent().unwrap_or(Path::new("")).join("hardware");
        let mut models = Vec::new();
        for d in self.dependencies().into_iter().filter(|d| !d.in_project) {
            // Only real hardware models are copied, and nothing is written until all of them are read.
            dowel::library::read(Path::new(&d.source))?;
            models.push((std::fs::read(&d.source).map_err(|e| format!("{}: {e}", d.source))?, d.source));
        }
        if models.is_empty() {
            return Ok((0, 0));
        }
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let (mut written, mut links) = (0, Vec::new());
        for (bytes, source) in &models {
            let target = place_for(&folder, Path::new(source), bytes);
            if !target.exists() {
                dowel::write(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))?;
                written += 1;
            }
            links.push(json!({ "from": source, "to": target }));
        }
        let linked = links.len();
        self.exec_ret("furniture.relink", json!({ "map": links })).ok_or_else(|| self.error.clone().unwrap_or_default())?;
        Ok((written, linked))
    }

    pub(crate) fn dependencies_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dependencies_dialog.take() else { return };
        if dialog.revision != Some(self.revision) {
            (dialog.revision, dialog.entries) = (Some(self.revision), self.dependencies());
        }
        let (mut open, mut close, mut collect, mut replace) = (true, false, false, None);
        let (editable, escape) = (self.session.is_some(), self.escape(ctx));
        egui::Window::new(t("Project hardware dependencies")).id(egui::Id::unique("project_dependencies")).open(&mut open).collapsible(false).default_size([560.0, 420.0]).show(ctx, |ui| {
            ui.label(t("External .fr3d models used by the project. Collecting copies them into the hardware folder beside the .dcraft file."));
            ui.separator();
            if dialog.entries.is_empty() {
                ui.weak(t("No external hardware models are used in this project."));
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for d in &dialog.entries {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(Path::new(&d.source).file_name().map_or_else(|| d.source.clone(), |n| n.to_string_lossy().into_owned()));
                            ui.weak(t(format!("uses: {}", d.uses)));
                        });
                        ui.weak(&d.source);
                        let (color, state) = match (d.found, d.in_project) {
                            (false, _) => (Color32::from_rgb(230, 90, 80), "File not found"),
                            (true, true) => (Color32::from_rgb(110, 210, 150), "In the project folder"),
                            (true, false) => (Color32::from_rgb(130, 180, 230), "Outside the project folder"),
                        };
                        ui.colored_label(color, t(state));
                        if editable && ui.small_button(t("Replace model…")).clicked() {
                            replace = Some(d.source.clone());
                        }
                    });
                }
            });
            match &dialog.message {
                Some(Ok(m)) => {
                    ui.colored_label(Color32::from_rgb(110, 210, 150), m);
                }
                Some(Err(e)) => {
                    ui.colored_label(Color32::from_rgb(230, 90, 80), e);
                }
                None => {}
            }
            ui.separator();
            ui.horizontal(|ui| {
                collect = ui.add_enabled(editable && !dialog.entries.is_empty(), egui::Button::new(t("Collect used models into project"))).clicked();
                close = ui.button(t("Close")).clicked();
            });
        });
        if collect {
            dialog.message = Some(self.collect_hardware().map(|(written, linked)| t(format!("Copied files: {written} · updated links: {linked}"))).map_err(t));
        }
        if let Some(from) = replace
            && let Some(to) = rfd::FileDialog::new().add_filter("FR3D", &["fr3d"]).pick_file()
        {
            let done = self.exec_ret("furniture.relink", json!({ "map": [{ "from": from, "to": to }] })).is_some();
            dialog.message = Some(if done { Ok(t("Hardware model replaced")) } else { Err(self.error.as_ref().map(t).unwrap_or_default()) });
        }
        if open && !close && !escape {
            self.dependencies_dialog = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dowel::design::{Furniture, Object, Project, Session};

    fn sources(p: &Project) -> Vec<String> {
        dowel::design::furniture(p).into_iter().map(|(f, _)| f.source).collect()
    }

    /// Models are collected beside the project; the folder can be moved, and "Save as" elsewhere keeps the links working.
    #[test]
    fn collected_project_can_be_moved() {
        let base = std::env::temp_dir().join(format!("dowel-collect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // Two different models under one file name, and a file that is not a model.
        let mut project = Project::new("Collect");
        for (i, dir) in ["a", "b"].into_iter().enumerate() {
            std::fs::create_dir_all(base.join(dir)).unwrap();
            let file = base.join(dir).join("handle.fr3d");
            dowel::write(&file, dowel::export::b3d(&Project::new(dir)).unwrap()).unwrap();
            project.objects.push(Object::Furniture(Furniture { id: 2 + i as u32, name: "Handle".into(), kind: "Handle".into(), source: file.display().to_string(), frame: Default::default(), holes: Vec::new(), lo: [0.0; 3], hi: [0.0; 3], cut: None }));
        }
        std::fs::create_dir_all(base.join("one")).unwrap();
        std::fs::create_dir_all(base.join("other")).unwrap();
        let file = base.join("one/cabinet.dcraft");
        let mut app = App { path: Some(file.clone()), session: Some(Session::new(project)), ..App::default() };
        assert_eq!(app.collect_hardware().unwrap(), (2, 2));
        assert_eq!(app.collect_hardware().unwrap(), (0, 0));
        app.save_to(file.clone()).unwrap();
        let saved = Project::load(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(sources(&saved), ["hardware/handle.fr3d", "hardware/handle-2.fr3d"]);

        // "Save as" into another folder: the models stay where they are and are still found.
        let elsewhere = base.join("other/cabinet.dcraft");
        app.save_to(elsewhere.clone()).unwrap();
        let opened = dowel::job::Job::open(&elsewhere).unwrap().project.unwrap();
        assert!(sources(&opened).iter().all(|s| Path::new(s).is_file()));

        // The project folder moved away from the library.
        std::fs::rename(base.join("one"), base.join("moved")).unwrap();
        std::fs::remove_dir_all(base.join("a")).unwrap();
        std::fs::remove_dir_all(base.join("b")).unwrap();
        let opened = dowel::job::Job::open(&base.join("moved/cabinet.dcraft")).unwrap().project.unwrap();
        assert!(sources(&opened).iter().all(|s| Path::new(s).is_file()));

        let secret = base.join("secret.txt");
        std::fs::write(&secret, "text").unwrap();
        if let Some(Object::Furniture(f)) = app.session.as_mut().and_then(|s| s.project.objects.first_mut()) {
            f.source = secret.display().to_string();
        }
        assert!(app.collect_hardware().is_err(), "only hardware models are copied");
        assert!(!base.join("other/hardware").exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

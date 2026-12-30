//! "Programs for CNC machines…": tick the machines, "Save…" asks for a folder; once saved the window closes and the status bar
//! tells the result.

use dowel::cnc;
use eframe::egui::{self, Color32};

use crate::App;
use crate::i18n::t;

#[derive(Default)]
pub(crate) struct CncDialog {
    error: Option<String>,
}

/// A new folder for the programs inside `dir`: "Kitchen CNC", "Kitchen CNC (2)"…
fn new_folder(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let base = format!("{} CNC", cnc::file_name(name)).trim_start().to_string();
    let mut path = dir.join(&base);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base} ({n})"));
        n += 1;
    }
    path
}

impl App {
    pub(crate) fn cnc_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.cnc_dialog.take() else { return };
        let escape = self.escape(ctx);
        let (mut open, mut save, mut cancel) = (true, false, false);
        egui::Window::new(t("Programs for CNC machines")).open(&mut open).collapsible(false).resizable(false).default_width(420.0).show(ctx, |ui| {
            ui.strong(t("Machines"));
            let chosen = &mut self.settings.cnc_formats;
            for f in cnc::FORMATS {
                let mut on = chosen.iter().any(|c| c == f.ext);
                if ui.checkbox(&mut on, t(f.label)).changed() {
                    chosen.retain(|c| c != f.ext);
                    if on {
                        chosen.push(f.ext.into());
                    }
                }
            }
            ui.add_space(6.0);
            ui.checkbox(&mut self.settings.cnc_banded, t("Parts come to the machine already edge-banded")).on_hover_text(t("Off: sizes and holes are counted from the blank without edge banding, on: from the finished part."));
            ui.add_space(6.0);
            ui.weak(t("A program per part face: 12_1 is part 12 with its front face up, 12_2 — with the back one. parts.csv lists the parts: how many, which edge banding, what is not in the programs."));
            ui.weak(t("Experimental: checked against sample files, not on a machine. Start with one test part; the tools and their numbers are set on the machine."));
            if let Some(e) = &dialog.error {
                ui.colored_label(Color32::from_rgb(230, 90, 80), e);
            }
            ui.separator();
            ui.horizontal(|ui| {
                save = ui.add_enabled(!chosen.is_empty(), egui::Button::new(t("Save…"))).clicked();
                cancel = ui.button(t("Cancel")).clicked();
            });
        });
        if save && let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.settings.save();
            let dir = new_folder(&dir, &self.job.name);
            match cnc::formats(&self.settings.cnc_formats).and_then(|f| cnc::save(&self.job, &f, self.settings.cnc_banded, &dir)) {
                Ok(s) => {
                    self.error = None;
                    self.status = if s.notes.is_empty() { t(format!("Saved programs: {} → {}", s.programs, dir.display())) } else { t(format!("Saved programs: {} → {}; not everything is in them ({}), see parts.csv", s.programs, dir.display(), s.notes.len())) };
                    return;
                }
                Err(e) => dialog.error = Some(t(e)),
            }
        }
        if open && !cancel && !escape {
            self.cnc_dialog = Some(dialog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_go_to_a_new_folder() {
        let dir = std::env::temp_dir().join(format!("dowel-cnc-ui-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Kitchen_1 CNC")).unwrap();
        assert_eq!(new_folder(&dir, "Kitchen/1"), dir.join("Kitchen_1 CNC (2)"));
        assert_eq!(new_folder(&dir, " "), dir.join("CNC"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! "Programs for CNC machines…": which machines, a folder, and what did not get into the programs.

use dowel::cnc::{self, Format};
use eframe::egui::{self, Color32};

use crate::App;
use crate::i18n::t;

/// The window while it is open: what the last export wrote.
#[derive(Default)]
pub(crate) struct CncDialog {
    done: Option<Result<(String, Vec<String>), String>>,
}

/// A new folder for the programs inside `dir`: "Kitchen CNC", "Kitchen CNC (2)"…
fn new_folder(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let clean = cnc::file_name(name);
    let base = if clean.is_empty() { "CNC".to_string() } else { format!("{clean} CNC") };
    (1..).map(|n| dir.join(if n == 1 { base.clone() } else { format!("{base} ({n})") })).find(|p| !p.exists()).unwrap_or_else(|| dir.join(&base))
}

impl App {
    pub(crate) fn cnc_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.cnc_dialog.take() else { return };
        let escape = self.escape(ctx);
        let (mut open, mut save) = (true, false);
        egui::Window::new(t("Programs for CNC machines")).open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
            ui.label(t("A program per part, two when both faces are drilled (A and B). parts.csv lists the parts: how many, which edge banding, which face goes up."));
            ui.add_space(6.0);
            ui.strong(t("Machines"));
            let chosen = &mut self.settings.cnc_formats;
            for f in Format::ALL {
                let mut on = chosen.contains(&f);
                if ui.checkbox(&mut on, t(f.label())).changed() {
                    if on { chosen.push(f) } else { chosen.retain(|x| *x != f) }
                }
            }
            ui.add_space(6.0);
            save = ui.add_enabled(!chosen.is_empty(), egui::Button::new(t("Choose a folder and save…"))).clicked();
            match &dialog.done {
                Some(Ok((message, notes))) => {
                    ui.separator();
                    ui.label(message);
                    if !notes.is_empty() {
                        ui.colored_label(Color32::from_rgb(240, 180, 70), t("Not in the programs — do it by hand or in the machine's software:"));
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| notes.iter().for_each(|n| {
                            ui.label(n);
                        }));
                    }
                }
                Some(Err(e)) => {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(230, 90, 80), e);
                }
                None => {}
            }
            ui.separator();
            ui.weak(t("Check the first part of every kind on the machine: the tools and their numbers are set there."));
        });
        if save && let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.settings.save();
            let dir = new_folder(&dir, &self.job.name);
            dialog.done = Some(cnc::save(&self.job, &self.settings.cnc_formats, &dir).map_err(t).map(|s| (t(format!("Parts: {}, programs: {} → {}", s.parts, s.programs, dir.display())), s.notes)));
        }
        if open && !escape {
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

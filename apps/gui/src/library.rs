//! "Fittings" tab: .fr3d models as a folder tree, as laid out on disk (section → manufacturer → model).
//! With a search — a flat list of matches with the folder path.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use dowel::library::ModelSummary;
use eframe::egui::{self, Color32, Vec2};

pub struct Thumbs {
    textures: HashMap<PathBuf, egui::TextureHandle>,
    requested: HashSet<PathBuf>,
    jobs: Sender<(PathBuf, Vec<u8>)>,
    done: Receiver<(PathBuf, Option<egui::ColorImage>)>,
}

impl Default for Thumbs {
    fn default() -> Self {
        let (jobs, rx_jobs) = channel::<(PathBuf, Vec<u8>)>();
        let (tx_done, done) = channel();
        std::thread::spawn(move || {
            for (path, data) in rx_jobs {
                let image = image::load_from_memory(&data).ok().map(|img| {
                    let img = img.thumbnail(96, 96).to_rgba8();
                    egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
                });
                if tx_done.send((path, image)).is_err() {
                    break;
                }
            }
        });
        Self { textures: HashMap::new(), requested: HashSet::new(), jobs, done }
    }
}

impl Thumbs {
    fn clear(&mut self) {
        self.textures.clear();
        self.requested.clear();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut changed = false;
        while let Ok((path, image)) = self.done.try_recv() {
            let image = image.unwrap_or_else(|| egui::ColorImage::new([1, 1], vec![Color32::from_gray(230)]));
            self.textures.insert(path.clone(), ctx.load_texture(path.display().to_string(), image, Default::default()));
            changed = true;
        }
        if changed {
            ctx.request_repaint();
        }
    }

    fn get(&mut self, ui: &egui::Ui, model: &ModelSummary) -> Option<egui::TextureId> {
        if let Some(texture) = self.textures.get(&model.path) {
            return Some(texture.id());
        }
        let data = model.thumbnail.as_deref()?;
        if self.requested.insert(model.path.clone()) {
            let _ = self.jobs.send((model.path.clone(), data.to_vec()));
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        None
    }
}

#[derive(Default)]
struct Folder {
    dirs: BTreeMap<String, Folder>,
    models: Vec<usize>,
    count: usize,
}

fn folders(roots: &[PathBuf], m: &ModelSummary) -> Vec<String> {
    let dir = m.path.parent().unwrap_or(Path::new(""));
    let Some(root) = roots.iter().filter(|r| dir.starts_with(r)).max_by_key(|r| r.components().count()) else {
        return vec![dir.display().to_string()];
    };
    let name = root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
    std::iter::once(name).chain(dir.strip_prefix(root).unwrap_or(dir).components().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect()
}

pub struct View {
    thumbs: Thumbs,
    generation: u64,
    roots: Vec<PathBuf>,
    tree: Folder,
    folder_paths: Vec<String>,
    search_text: Vec<String>,
    query: String,
    found: Vec<usize>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            thumbs: Thumbs::default(),
            generation: u64::MAX,
            roots: Vec::new(),
            tree: Folder::default(),
            folder_paths: Vec::new(),
            search_text: Vec::new(),
            query: String::new(),
            found: Vec::new(),
        }
    }
}

impl View {
    pub fn clear_thumbs(&mut self) {
        self.thumbs.clear();
    }

    fn rebuild(&mut self, roots: &[PathBuf], models: &[ModelSummary], generation: u64) {
        self.generation = generation;
        self.roots = roots.to_vec();
        self.tree = Folder::default();
        self.folder_paths.clear();
        self.search_text.clear();
        for (i, model) in models.iter().enumerate() {
            let path = folders(roots, model);
            self.folder_paths.push(path.join(" / "));
            self.search_text.push(format!("{}\n{}", model.name.to_lowercase(), model.kind.to_lowercase()));
            let mut folder = &mut self.tree;
            folder.count += 1;
            for part in path {
                folder = folder.dirs.entry(part).or_default();
                folder.count += 1;
            }
            folder.models.push(i);
        }
        self.query = "\0".into();
    }
}

fn row(ui: &mut egui::Ui, m: &ModelSummary, thumbs: &mut Thumbs, editable: bool, path: Option<&str>) -> bool {
    let mut place = false;
    ui.horizontal(|ui| {
        match thumbs.get(ui, m) {
            Some(id) => {
                ui.add(egui::Image::new((id, Vec2::splat(56.0))));
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, Color32::from_gray(70));
            }
        }
        ui.vertical(|ui| {
            ui.label(&m.name);
            let size: Vec<String> = (0..3).map(|k| format!("{:.0}", m.hi[k] - m.lo[k])).collect();
            ui.weak(crate::i18n::t(format!("{} · {} mm · holes {}", if m.kind.is_empty() { "model" } else { &m.kind }, size.join("×"), m.holes_count)));
            if let Some(p) = path {
                ui.weak(crate::i18n::t(format!("folder: {p}")));
            }
            place = ui.add_enabled(editable, egui::Button::new(crate::i18n::t("Place"))).on_hover_text(crate::i18n::t("With a door and body panel selected — hinge placement settings; with one door or drawer front selected — handle placement settings; otherwise placed to the right of the modules; then move it in “Properties”")).clicked();
        });
    });
    place
}

fn show_folder(ui: &mut egui::Ui, id: &str, f: &Folder, models: &[ModelSummary], thumbs: &mut Thumbs, editable: bool, place: &mut Option<PathBuf>) {
    for (name, sub) in &f.dirs {
        let key = format!("{id}/{name}");
        egui::CollapsingHeader::new(format!("{name}  ({})", sub.count)).id_salt(&key).show(ui, |ui| {
            show_folder(ui, &key, sub, models, thumbs, editable, place);
        });
    }
    for &i in &f.models {
        if row(ui, &models[i], thumbs, editable, None) {
            *place = Some(models[i].path.clone());
        }
    }
}

pub fn show(ui: &mut egui::Ui, roots: &[PathBuf], models: &[ModelSummary], view: &mut View, editable: bool, query: &str, generation: u64) -> Option<PathBuf> {
    view.thumbs.poll(ui.ctx());
    if view.generation != generation || view.roots != roots {
        view.rebuild(roots, models, generation);
    }
    let q = query.trim().to_lowercase();
    if view.query != q {
        view.query = q;
        view.found = if view.query.is_empty() {
            Vec::new()
        } else {
            view.search_text.iter().enumerate().filter(|(_, text)| text.contains(&view.query)).map(|(i, _)| i).collect()
        };
    }
    let mut place = None;
    if view.query.is_empty() {
        egui::ScrollArea::vertical().id_salt("lib").show(ui, |ui| {
            show_folder(ui, "lib", &view.tree, models, &mut view.thumbs, editable, &mut place);
        });
        return place;
    }
    ui.weak(crate::i18n::t(format!("Found: {}", view.found.len())));
    let thumbs = &mut view.thumbs;
    let found = &view.found;
    let folder_paths = &view.folder_paths;
    egui::ScrollArea::vertical().id_salt("lib-search").show_rows(ui, 118.0, found.len(), |ui, range| {
        for i in range {
            let index = found[i];
            let model = &models[index];
            if row(ui, model, thumbs, editable, Some(&folder_paths[index])) {
                place = Some(model.path.clone());
            }
            ui.separator();
        }
    });
    place
}

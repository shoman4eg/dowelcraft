use std::collections::HashMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dowel::design::{self, Project, Session};
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n::t;
use crate::App;

const SNAPSHOT_VERSION: u32 = 1;
const EDIT_BATCH: u64 = 8;
const BATCH_COOLDOWN: Duration = Duration::from_secs(5);
const BACKUPS_PER_DOC: usize = 8;
const BACKUPS_TOTAL: usize = 60;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn new_doc_id() -> u64 {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
    let id = stamp ^ ((u64::from(std::process::id())) << 32) ^ NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if id == 0 { 1 } else { id }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(u128::from(u64::MAX)) as u64
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Summary {
    pub materials: usize,
    pub parts: usize,
    pub fasteners: usize,
}

impl Summary {
    fn from_project(project: &Project) -> Self {
        Summary {
            materials: project.materials.len(),
            parts: design::build(project).map_or(0, |parts| parts.len()),
            fasteners: project.fasteners.len(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct Snapshot {
    version: u32,
    document_id: u64,
    title: String,
    original_path: Option<PathBuf>,
    saved_at_ms: u64,
    revision: u64,
    summary: Summary,
    project: Project,
}

impl Snapshot {
    fn new(document_id: u64, title: &str, path: Option<&Path>, revision: u64, project: &Project) -> Self {
        Snapshot {
            version: SNAPSHOT_VERSION,
            document_id,
            title: title.to_string(),
            original_path: path.map(Path::to_path_buf),
            saved_at_ms: now_ms(),
            revision,
            summary: Summary::from_project(project),
            project: project.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct RecoveryEntry {
    pub path: PathBuf,
    pub title: String,
    pub original_path: Option<PathBuf>,
    pub saved_at_ms: u64,
    pub revision: u64,
    pub summary: Summary,
    pub bytes: u64,
}

pub(crate) struct Recovered {
    pub title: String,
    pub project: Project,
}

fn read_snapshot(path: &Path) -> Result<Snapshot, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let snapshot: Snapshot = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if snapshot.version != SNAPSHOT_VERSION {
        return Err(format!("{}: unsupported backup version {}", path.display(), snapshot.version));
    }
    Ok(snapshot)
}

fn read_entry(path: &Path) -> Result<(RecoveryEntry, Snapshot), String> {
    let bytes = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    let snapshot = read_snapshot(path)?;
    let entry = RecoveryEntry {
        path: path.to_path_buf(),
        title: snapshot.title.clone(),
        original_path: snapshot.original_path.clone(),
        saved_at_ms: snapshot.saved_at_ms,
        revision: snapshot.revision,
        summary: snapshot.summary.clone(),
        bytes,
    };
    Ok((entry, snapshot))
}

struct SessionFiles {
    dir: PathBuf,
    _lock: File,
}

pub struct Store {
    root: Option<PathBuf>,
    backups_root: Option<PathBuf>,
    session: Option<SessionFiles>,
    saved: HashMap<u64, u64>,
    last_run: Instant,
}

impl Store {
    pub fn from_config(base: Option<PathBuf>) -> Self {
        let (root, backups_root) = match base {
            Some(base) => (Some(base.join("recovery")), Some(base.join("backups"))),
            None => (None, None),
        };
        Store { root, backups_root, session: None, saved: HashMap::new(), last_run: Instant::now() }
    }

    pub fn disable(&mut self) {
        self.clear_current();
        self.root = None;
        self.backups_root = None;
    }

    pub fn idle(&mut self, now: Instant) {
        self.last_run = now;
    }

    pub fn is_due(&self, now: Instant, interval: Duration, document_id: u64, edits: u64) -> bool {
        if self.root.is_none() {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.last_run);
        let saved = self.saved.get(&document_id).copied();
        let edits_since = saved.map_or(edits, |revision| edits.saturating_sub(revision));
        elapsed >= interval || (edits_since >= EDIT_BATCH && elapsed >= BATCH_COOLDOWN)
    }

    pub fn mark_attempt(&mut self, now: Instant) {
        self.last_run = now;
    }

    pub fn mark_written(&mut self, document_id: u64, edits: u64) {
        self.saved.insert(document_id, edits);
    }

    fn ensure_session(&mut self, root: &Path) -> Result<&SessionFiles, String> {
        if self.session.is_none() {
            fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
            let serial = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("session-{}-{stamp:x}-{serial:x}", std::process::id()));
            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let lock_path = dir.join("lock");
            let lock = OpenOptions::new().create_new(true).read(true).write(true).open(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
            if let Err(e) = lock.try_lock() {
                let _ = fs::remove_dir_all(&dir);
                return Err(format!("{}: cannot lock recovery session: {e:?}", lock_path.display()));
            }
            self.session = Some(SessionFiles { dir, _lock: lock });
        }
        Ok(self.session.as_ref().expect("the recovery session was just created"))
    }

    pub fn write_recovery(&mut self, document_id: u64, title: &str, path: Option<&Path>, revision: u64, project: &Project) -> Result<(), String> {
        let Some(root) = self.root.clone() else { return Ok(()) };
        let snapshot = Snapshot::new(document_id, title, path, revision, project);
        let bytes = serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?;
        let session = self.ensure_session(&root)?;
        let file = session.dir.join(format!("doc-{document_id:016x}.json"));
        dowel::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn remove_document(&mut self, document_id: u64) {
        self.saved.remove(&document_id);
        if let Some(session) = &self.session {
            let file = session.dir.join(format!("doc-{document_id:016x}.json"));
            let _ = fs::remove_file(file);
        }
    }

    pub fn clear_current(&mut self) {
        self.saved.clear();
        if let Some(session) = self.session.take() {
            let SessionFiles { dir, _lock } = session;
            drop(_lock);
            let _ = fs::remove_dir_all(dir);
        }
    }

    fn session_is_active(dir: &Path) -> bool {
        let Ok(file) = OpenOptions::new().read(true).write(true).open(dir.join("lock")) else { return false };
        match file.try_lock() {
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(_)) => true,
            Ok(()) => false,
        }
    }

    pub fn recovery_entries(&self) -> Vec<RecoveryEntry> {
        let Some(root) = &self.root else { return Vec::new() };
        let Ok(sessions) = fs::read_dir(root) else { return Vec::new() };
        let mut entries = Vec::new();
        for session in sessions.flatten() {
            let dir = session.path();
            if !dir.is_dir() || self.session.as_ref().is_some_and(|current| current.dir == dir) {
                continue;
            }
            if Self::session_is_active(&dir) {
                continue;
            }
            if let Ok(files) = fs::read_dir(&dir) {
                for file in files.flatten() {
                    let path = file.path();
                    if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                        continue;
                    }
                    if let Ok((entry, _)) = read_entry(&path) {
                        entries.push(entry);
                    }
                }
            }
        }
        entries.sort_by(|a, b| b.saved_at_ms.cmp(&a.saved_at_ms).then_with(|| a.path.cmp(&b.path)));
        entries
    }

    pub fn load_recovery(&self, entry: &RecoveryEntry) -> Result<Recovered, String> {
        let snapshot = read_snapshot(&entry.path)?;
        let text = serde_json::to_string(&snapshot.project).map_err(|e| e.to_string())?;
        let project = Project::load(&text)?;
        Ok(Recovered { title: snapshot.title, project })
    }

    fn remove_path(&self, path: &Path) -> Result<(), String> {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
        if let Some(parent) = path.parent() {
            // Only remove an empty directory. Other files may still be in use.
            if self.root.as_deref().is_some_and(|root| parent.parent() == Some(root))
                && fs::read_dir(parent).is_ok_and(|entries| entries.flatten().all(|e| e.file_name() == "lock"))
            {
                let _ = fs::remove_file(parent.join("lock"));
            }
            let _ = fs::remove_dir(parent);
        }
        Ok(())
    }

    pub fn remove_entry(&self, entry: &RecoveryEntry) -> Result<(), String> {
        self.remove_path(&entry.path)
    }

    pub fn backup(&mut self, document_id: u64, title: &str, path: Option<&Path>, revision: u64, project: &Project) -> Result<(), String> {
        let Some(root) = self.backups_root.clone() else { return Ok(()) };
        let dir = root.join(format!("doc-{document_id:016x}"));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let snapshot = Snapshot::new(document_id, title, path, revision, project);
        let bytes = serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?;
        let name = format!("{:013}-{:04}.json", snapshot.saved_at_ms, NEXT_ID.fetch_add(1, Ordering::Relaxed));
        let file = dir.join(name);
        dowel::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        prune_dir(&dir, BACKUPS_PER_DOC);
        prune_total(&root, BACKUPS_TOTAL);
        Ok(())
    }

    pub fn backup_entries(&self) -> Vec<RecoveryEntry> {
        let Some(root) = &self.backups_root else { return Vec::new() };
        let Ok(dirs) = fs::read_dir(root) else { return Vec::new() };
        let mut entries = Vec::new();
        for dir in dirs.flatten() {
            let dir = dir.path();
            if !dir.is_dir() {
                continue;
            }
            if let Ok(files) = fs::read_dir(&dir) {
                for file in files.flatten() {
                    let path = file.path();
                    if path.extension().and_then(|ext| ext.to_str()) == Some("json")
                        && let Ok((entry, _)) = read_entry(&path)
                    {
                        entries.push(entry);
                    }
                }
            }
        }
        entries.sort_by(|a, b| b.saved_at_ms.cmp(&a.saved_at_ms).then_with(|| b.path.cmp(&a.path)));
        entries
    }
}

fn prune_dir(dir: &Path, keep: usize) {
    let Ok(files) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = files.flatten().map(|entry| entry.path()).filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json")).collect();
    paths.sort();
    if paths.len() > keep {
        for path in &paths[..paths.len() - keep] {
            let _ = fs::remove_file(path);
        }
    }
}

fn prune_total(root: &Path, keep: usize) {
    let Ok(dirs) = fs::read_dir(root) else { return };
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    for dir in dirs.flatten() {
        let dir = dir.path();
        if !dir.is_dir() {
            continue;
        }
        if let Ok(files) = fs::read_dir(&dir) {
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                    paths.push((path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string(), path));
                }
            }
        }
    }
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    if paths.len() > keep {
        for (_, path) in &paths[..paths.len() - keep] {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn is_bulk_operation(cmd: &str, params: &Value) -> bool {
    matches!(cmd, "material.replace" | "edge.replace" | "cabinet.explode" | "corner.explode" | "countertop.explode" | "block.explode")
        || cmd == "object.remove" && params.get("ids").and_then(Value::as_array).is_some_and(|ids| ids.len() > 1)
}

fn relative_age(saved_at_ms: u64, now_ms: u64) -> String {
    let seconds = now_ms.saturating_sub(saved_at_ms) / 1000;
    if seconds < 60 {
        t("just now")
    } else if seconds < 3600 {
        t(format!("{} min ago", seconds / 60))
    } else if seconds < 86_400 {
        t(format!("{} h ago", seconds / 3600))
    } else {
        t(format!("{} d ago", seconds / 86_400))
    }
}

fn size_label(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogKind {
    Recovery,
    Backups,
}

pub(crate) struct SnapshotDialog {
    kind: DialogKind,
    entries: Vec<RecoveryEntry>,
    confirm_delete: Option<PathBuf>,
    error: Option<String>,
}

impl SnapshotDialog {
    pub(crate) fn new(kind: DialogKind, entries: Vec<RecoveryEntry>) -> Self {
        SnapshotDialog { kind, entries, confirm_delete: None, error: None }
    }
}

enum DialogAction {
    Restore(usize),
    SaveCopy(usize),
    AskDelete(usize),
    ConfirmDelete(usize),
    CancelDelete,
    Close,
}

impl App {
    pub(crate) fn backup_before_operation(&mut self) {
        let Some(session) = &self.session else { return };
        let project = session.project.clone();
        let title = self.doc_title();
        let path = self.path.clone();
        if let Err(error) = self.autosave.backup(self.doc_id, &title, path.as_deref(), self.edits, &project) {
            eprintln!("[backup] {error}");
            self.status = t(format!("Backup failed: {error}"));
        }
    }

    fn autosave_has_dirty(&self) -> bool {
        self.dirty && self.session.is_some() || self.docs.iter().enumerate().any(|(i, doc)| i != self.active && doc.dirty && doc.session.is_some())
    }

    pub(crate) fn autosave_at(&mut self, now: Instant) {
        if !self.settings.autosave.enabled {
            self.autosave.clear_current();
            return;
        }
        if self.autosave.root.is_none() {
            return;
        }
        struct Pending {
            document_id: u64,
            title: String,
            path: Option<PathBuf>,
            edits: u64,
            project: Project,
        }
        let interval = Duration::from_secs(u64::from(self.settings.autosave.interval_minutes) * 60);
        let mut due_ids = Vec::new();
        if self.dirty && self.session.is_some() && self.autosave.is_due(now, interval, self.doc_id, self.edits) {
            due_ids.push((None, self.doc_id));
        }
        for (i, doc) in self.docs.iter().enumerate() {
            if i != self.active && doc.dirty && doc.session.is_some() && self.autosave.is_due(now, interval, doc.id, doc.edits) {
                due_ids.push((Some(i), doc.id));
            }
        }
        if !self.autosave_has_dirty() {
            self.autosave.idle(now);
            return;
        }
        if due_ids.is_empty() {
            return;
        }
        let mut pending = Vec::new();
        for (slot, expected_id) in due_ids {
            match slot {
                None => {
                    if let Some(session) = &self.session {
                        pending.push(Pending { document_id: self.doc_id, title: self.doc_title(), path: self.path.clone(), edits: self.edits, project: session.project.clone() });
                    }
                }
                Some(i) => {
                    if let Some(doc) = self.docs.get(i)
                        && doc.id == expected_id
                        && let Some(session) = &doc.session
                    {
                        pending.push(Pending { document_id: doc.id, title: doc.title(), path: doc.path.clone(), edits: doc.edits, project: session.project.clone() });
                    }
                }
            }
        }
        self.autosave.mark_attempt(now);
        for item in pending {
            match self.autosave.write_recovery(item.document_id, &item.title, item.path.as_deref(), item.edits, &item.project) {
                Ok(()) => self.autosave.mark_written(item.document_id, item.edits),
                Err(error) => {
                    eprintln!("[autosave] {error}");
                    self.status = t(format!("Autosave failed: {error}"));
                }
            }
        }
    }

    pub(crate) fn autosave_tick(&mut self, ctx: &egui::Context) {
        self.autosave_at(Instant::now());
        if self.settings.autosave.enabled && self.autosave_has_dirty() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    pub(crate) fn open_backups_dialog(&mut self) {
        let entries = self.autosave.backup_entries();
        self.backups_dialog = Some(SnapshotDialog::new(DialogKind::Backups, entries));
    }

    pub(crate) fn recovery_window(&mut self, ctx: &egui::Context) {
        if self.recovery_dialog.is_none() {
            return;
        }
        let Some(mut dialog) = self.recovery_dialog.take() else { return };
        if self.snapshot_dialog_window(ctx, &mut dialog) {
            self.recovery_dialog = Some(dialog);
        }
    }

    pub(crate) fn backups_window(&mut self, ctx: &egui::Context) {
        if self.backups_dialog.is_none() {
            return;
        }
        let Some(mut dialog) = self.backups_dialog.take() else { return };
        if self.snapshot_dialog_window(ctx, &mut dialog) {
            self.backups_dialog = Some(dialog);
        }
    }

    fn snapshot_dialog_window(&mut self, ctx: &egui::Context, dialog: &mut SnapshotDialog) -> bool {
        let mut open = true;
        let mut action = None;
        let confirm_delete = dialog.confirm_delete.clone();
        let error = dialog.error.clone();
        let now = now_ms();
        let title = match dialog.kind {
            DialogKind::Recovery => t("Recover unsaved projects"),
            DialogKind::Backups => t("Local backups"),
        };
        egui::Window::new(title)
            .id(egui::Id::new(match dialog.kind {
                DialogKind::Recovery => "recovery_dialog",
                DialogKind::Backups => "backups_dialog",
            }))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([620.0, 440.0])
            .show(ctx, |ui| {
                let intro = match dialog.kind {
                    DialogKind::Recovery => "The program found saved recovery copies of unfinished projects. Opening a copy does not change the original file.",
                    DialogKind::Backups => "Copies are created automatically before replacing materials, breaking up modules and other bulk operations.",
                };
                ui.label(t(intro));
                ui.separator();
                if dialog.entries.is_empty() {
                    ui.weak(t(match dialog.kind {
                        DialogKind::Recovery => "No recovery copies are waiting.",
                        DialogKind::Backups => "No local backups yet.",
                    }));
                }
                for (index, entry) in dialog.entries.iter().enumerate() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&entry.title);
                            ui.weak(relative_age(entry.saved_at_ms, now));
                        });
                        if let Some(path) = &entry.original_path {
                            ui.weak(path.display().to_string());
                        } else {
                            ui.weak(t("Not saved to a file yet"));
                        }
                        ui.label(t(format!("Parts: {} · materials: {} · fasteners: {} · edits: {}", entry.summary.parts, entry.summary.materials, entry.summary.fasteners, entry.revision)));
                        ui.weak(format!("{} · {}", size_label(entry.bytes), t("the project file was not changed")));
                        ui.horizontal_wrapped(|ui| {
                            let restore = match dialog.kind {
                                DialogKind::Recovery => t("Recover"),
                                DialogKind::Backups => t("Restore"),
                            };
                            if ui.button(restore).clicked() {
                                action = Some(DialogAction::Restore(index));
                            }
                            if ui.button(t("Save copy…")).clicked() {
                                action = Some(DialogAction::SaveCopy(index));
                            }
                            if ui.button(t("Delete copy")).clicked() {
                                action = Some(DialogAction::AskDelete(index));
                            }
                        });
                        if confirm_delete.as_ref() == Some(&entry.path) {
                            ui.separator();
                            ui.colored_label(Color32::from_rgb(240, 180, 70), t("Delete this backup copy?"));
                            ui.horizontal(|ui| {
                                if ui.button(t("Delete")).clicked() {
                                    action = Some(DialogAction::ConfirmDelete(index));
                                }
                                if ui.button(t("Cancel")).clicked() {
                                    action = Some(DialogAction::CancelDelete);
                                }
                            });
                        }
                    });
                }
                if let Some(message) = &error {
                    ui.separator();
                    ui.colored_label(Color32::from_rgb(230, 90, 80), message);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(t("Close")).clicked() {
                        action = Some(DialogAction::Close);
                    }
                });
            });
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            action = Some(DialogAction::Close);
        }
        dialog.confirm_delete = confirm_delete;
        dialog.error = error;
        let closing = matches!(action, Some(DialogAction::Close));
        match action {
            Some(DialogAction::AskDelete(index)) => {
                if let Some(entry) = dialog.entries.get(index) {
                    dialog.confirm_delete = Some(entry.path.clone());
                }
            }
            Some(DialogAction::CancelDelete) => dialog.confirm_delete = None,
            Some(DialogAction::ConfirmDelete(index)) => {
                if let Some(entry) = dialog.entries.get(index).cloned() {
                    match self.autosave.remove_entry(&entry) {
                        Ok(()) => {
                            dialog.entries.remove(index);
                            dialog.confirm_delete = None;
                            dialog.error = None;
                        }
                        Err(message) => dialog.error = Some(message),
                    }
                }
            }
            Some(DialogAction::Restore(index)) => {
                let Some(entry) = dialog.entries.get(index).cloned() else { return false };
                match self.autosave.load_recovery(&entry) {
                    Ok(recovered) => {
                        let title = recovered.title.clone();
                        self.install_recovered(recovered);
                        if dialog.kind == DialogKind::Recovery {
                            if let Err(message) = self.autosave.remove_entry(&entry) {
                                dialog.error = Some(message);
                            } else {
                                dialog.entries.remove(index);
                            }
                        }
                        self.status = t(format!("Recovered “{title}” from an autosave copy"));
                        return dialog.kind == DialogKind::Backups || !dialog.entries.is_empty();
                    }
                    Err(message) => dialog.error = Some(message),
                }
            }
            Some(DialogAction::SaveCopy(index)) => {
                let Some(entry) = dialog.entries.get(index).cloned() else { return false };
                match self.autosave.load_recovery(&entry) {
                    Ok(recovered) => {
                        let file_name = format!("{}.dcraft", recovered.project.name);
                        if let Some(path) = rfd::FileDialog::new().add_filter("dowel-craft project", &["dcraft"]).set_file_name(file_name).save_file() {
                            match dowel::write(&path, recovered.project.save()) {
                                Ok(()) => {
                                    self.status = t(format!("Saved recovery copy: {}", path.display()));
                                    if dialog.kind == DialogKind::Recovery {
                                        if let Err(message) = self.autosave.remove_entry(&entry) {
                                            dialog.error = Some(message);
                                        } else {
                                            dialog.entries.remove(index);
                                        }
                                    }
                                    return dialog.kind == DialogKind::Backups || !dialog.entries.is_empty();
                                }
                                Err(e) => dialog.error = Some(format!("{}: {e}", path.display())),
                            }
                        }
                    }
                    Err(message) => dialog.error = Some(message),
                }
            }
            Some(DialogAction::Close) => return false,
            None => {}
        }
        if closing {
            return false;
        }
        dialog.kind == DialogKind::Backups || !dialog.entries.is_empty()
    }

    fn install_recovered(&mut self, recovered: Recovered) {
        let mut project = recovered.project;
        if project.name.trim().is_empty() {
            project.name = recovered.title;
        }
        if !self.current_is_blank() {
            self.add_doc(crate::docs::Doc::empty());
        }
        self.session = Some(Session::new(project));
        self.path = None;
        self.dirty = true;
        self.edits = 1;
        self.selection.clear();
        self.furniture_sel = None;
        self.hidden.clear();
        self.fastener_editor = None;
        self.machining = Default::default();
        self.card = 0;
        self.error = None;
        self.after_switch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AutosaveSettings;
    use serde_json::json;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("dowel-autosave-{}-{}", std::process::id(), NEXT_DIR.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_project() -> Project {
        let mut session = Session::new(Project::new("Kitchen sample"));
        session.execute("material.add", &json!({"name": "Chipboard 16", "thickness": 16})).unwrap();
        session.execute("cabinet.add", &json!({"width": 600, "height": 720, "depth": 500, "material": "Chipboard 16", "doors": 1})).unwrap();
        session.project
    }

    fn json_files(dir: &Path) -> Vec<PathBuf> {
        fs::read_dir(dir).map(|files| files.flatten().map(|entry| entry.path()).filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json")).collect()).unwrap_or_default()
    }

    #[test]
    fn snapshot_roundtrip_finds_recovery_after_crash_and_keeps_original_untouched() {
        let temp = TempDir::new();
        let project = sample_project();
        let original = temp.0.join("original.dcraft");
        dowel::write(&original, project.save()).unwrap();
        let before = fs::read(&original).unwrap();
        {
            let mut store = Store::from_config(Some(temp.0.clone()));
            store.write_recovery(7, "Kitchen sample", Some(&original), 12, &project).unwrap();
        }
        let store = Store::from_config(Some(temp.0.clone()));
        let entries = store.recovery_entries();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!((entry.title.as_str(), entry.revision), ("Kitchen sample", 12));
        assert_eq!(entry.original_path.as_deref(), Some(original.as_path()));
        assert_eq!(entry.summary.materials, 1);
        assert!(entry.summary.parts > 0);
        let recovered = store.load_recovery(entry).unwrap();
        assert_eq!(recovered.project.materials, project.materials);
        assert_eq!(fs::read(&original).unwrap(), before);
        store.remove_entry(entry).unwrap();
        assert!(store.recovery_entries().is_empty());
    }

    #[test]
    fn recovery_scan_and_cleanup_preserve_unrelated_files() {
        let temp = TempDir::new();
        let store = Store::from_config(Some(temp.0.clone()));
        {
            let mut writer = Store::from_config(Some(temp.0.clone()));
            writer.write_recovery(1, "Example", None, 1, &sample_project()).unwrap();
        }
        let entry = store.recovery_entries().pop().unwrap();
        let other = entry.path.with_extension("tmp");
        fs::write(&other, "pending").unwrap();
        store.remove_entry(&entry).unwrap();
        assert!(store.recovery_entries().is_empty());
        assert_eq!(fs::read_to_string(other).unwrap(), "pending");
    }

    #[test]
    fn active_process_is_not_treated_as_a_crash_and_clean_exit_clears_copies() {
        let temp = TempDir::new();
        let project = sample_project();
        let mut writer = Store::from_config(Some(temp.0.clone()));
        writer.write_recovery(1, "Live", None, 2, &project).unwrap();
        let observer = Store::from_config(Some(temp.0.clone()));
        assert!(observer.recovery_entries().is_empty(), "a session with a live lock must be ignored");
        writer.clear_current();
        assert!(writer.session.is_none());
        let observer = Store::from_config(Some(temp.0.clone()));
        assert!(observer.recovery_entries().is_empty(), "a clean exit removes recovery files");
    }

    #[test]
    fn schedule_runs_on_interval_or_after_an_edit_batch_with_cooldown() {
        let temp = TempDir::new();
        let mut store = Store::from_config(Some(temp.0.clone()));
        let base = Instant::now();
        store.idle(base);
        let interval = Duration::from_secs(120);
        assert!(!store.is_due(base + Duration::from_secs(119), interval, 1, 1));
        assert!(store.is_due(base + interval, interval, 1, 1));
        store.mark_attempt(base + interval);
        store.mark_written(1, 1);
        assert!(!store.is_due(base + Duration::from_secs(121), interval, 1, 9));
        assert!(!store.is_due(base + Duration::from_secs(125), interval, 1, 8));
        assert!(store.is_due(base + Duration::from_secs(125), interval, 1, 9));
        let mut disabled = Store::from_config(None);
        disabled.idle(base);
        assert!(!disabled.is_due(base + interval, interval, 1, 100));
    }

    #[test]
    fn backups_roll_over_and_never_appear_as_crash_recovery() {
        let temp = TempDir::new();
        let project = sample_project();
        let mut store = Store::from_config(Some(temp.0.clone()));
        for revision in 1..=12 {
            store.backup(42, "Kitchen sample", None, revision, &project).unwrap();
        }
        let entries = store.backup_entries();
        assert_eq!(entries.len(), BACKUPS_PER_DOC);
        assert_eq!(entries[0].revision, 12);
        assert!(entries.iter().all(|entry| entry.revision > 4));
        assert!(store.recovery_entries().is_empty());
    }

    #[test]
    fn bulk_operations_are_selected_conservatively() {
        assert!(is_bulk_operation("material.replace", &json!({})));
        assert!(is_bulk_operation("edge.replace", &json!({})));
        assert!(is_bulk_operation("cabinet.explode", &json!({})));
        assert!(is_bulk_operation("block.explode", &json!({})));
        assert!(is_bulk_operation("object.remove", &json!({"ids": [1, 2]})));
        assert!(!is_bulk_operation("object.remove", &json!({"ids": [1]})));
        assert!(!is_bulk_operation("material.add", &json!({})));
    }

    #[test]
    fn autosave_writes_all_dirty_tabs_and_removes_copies_on_save_or_close() {
        let temp = TempDir::new();
        let mut settings = App::default().settings;
        settings.autosave = AutosaveSettings { enabled: true, interval_minutes: 2 };
        let mut app = App { autosave: Store::from_config(Some(temp.0.clone())), settings, ..App::default() };
        let base = Instant::now();
        app.autosave.idle(base);
        app.exec("project.rename", json!({"name": "First"}));
        app.new_project();
        app.exec("project.rename", json!({"name": "Second"}));
        assert_eq!(app.docs.len(), 2);
        let first_id = app.docs[0].id;
        let second_id = app.doc_id;
        app.autosave_at(base + Duration::from_secs(119));
        assert!(app.autosave.session.is_none());
        app.autosave_at(base + Duration::from_secs(120));
        let dir = app.autosave.session.as_ref().unwrap().dir.clone();
        assert_eq!(json_files(&dir).len(), 2);
        let second_path = temp.0.join("second.dcraft");
        app.save_to(second_path).unwrap();
        assert!(!app.dirty);
        assert!(!dir.join(format!("doc-{second_id:016x}.json")).exists());
        assert!(dir.join(format!("doc-{first_id:016x}.json")).exists());
        app.close_doc(0);
        assert!(!dir.join(format!("doc-{first_id:016x}.json")).exists());
    }

    #[test]
    fn bulk_command_creates_backup_of_state_before_replacement() {
        let temp = TempDir::new();
        let mut app = App { autosave: Store::from_config(Some(temp.0.clone())), ..App::default() };
        app.exec("material.add", json!({"name": "Old board", "thickness": 16}));
        app.exec("material.add", json!({"name": "New board", "thickness": 16}));
        app.exec("cabinet.add", json!({"width": 600, "height": 720, "depth": 500, "material": "Old board", "doors": 0}));
        let edits_before = app.edits;
        app.exec("material.replace", json!({"from": "Old board", "to": "New board"}));
        assert_eq!(app.session.as_ref().unwrap().project.cabinets[0].material, "New board");
        let backups = app.autosave.backup_entries();
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].revision, edits_before);
        let old = app.autosave.load_recovery(&backups[0]).unwrap();
        assert_eq!(old.project.cabinets[0].material, "Old board");
        app.settings.autosave.enabled = false;
        app.autosave_at(Instant::now());
        assert!(app.autosave.session.is_none());
        assert_eq!(app.autosave.backup_entries().len(), 1);
    }

    #[test]
    fn recovered_project_opens_dirty_without_its_original_path_and_keeps_other_tabs() {
        let mut app = App::default();
        app.exec("project.rename", json!({"name": "Current"}));
        app.install_recovered(Recovered { title: "Kitchen sample".into(), project: sample_project() });
        assert_eq!(app.docs.len(), 2);
        assert_eq!(app.docs[0].title(), "Current");
        assert!(app.docs[0].dirty);
        assert_eq!(app.doc_title(), "Kitchen sample");
        assert!(app.dirty);
        assert_eq!(app.edits, 1);
        assert!(app.path.is_none());
        assert!(!app.current_is_blank());
        assert_eq!(app.session.as_ref().map(|session| session.project.materials.len()), Some(1));
    }
}

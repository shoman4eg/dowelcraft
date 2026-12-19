//! Window settings kept between launches: fastener library folders, language.
//! File: `~/.config/dowel-craft/settings.json` (or `$XDG_CONFIG_HOME/dowel-craft`, on Windows `%APPDATA%\dowel-craft`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use dowel::hardware::{HandleOrientation, HingeCountRule, HorizontalAnchor, VerticalAnchor};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Folders with fastener models (.fr3d); empty means the examples folder, if present.
    pub library_dirs: Vec<String>,
    /// Window language: "en" (default) or "ru".
    pub language: String,
    /// Folders with texture images (.jpg, .png); empty means the example textures, if present.
    pub texture_dirs: Vec<String>,
    /// Grid (like cadcraft's "Drafting settings"): show, step in mm, every N-th line is a major one.
    pub grid: GridSettings,
    /// Custom hotkeys: action → shortcut ("" means unbound); the rest use defaults (`keys::ACTIONS`).
    pub keys: BTreeMap<String, String>,
    /// Size of the whole window's text and controls: 1 is normal, 1.25 is a quarter larger.
    pub scale: f32,
    /// Last confirmed placement options for handles and hinges (kept between projects and launches).
    pub place: PlaceSettings,
    pub autosave: AutosaveSettings,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct AutosaveSettings {
    pub enabled: bool,
    pub interval_minutes: u32,
}

impl Default for AutosaveSettings {
    fn default() -> Self {
        AutosaveSettings { enabled: true, interval_minutes: 2 }
    }
}

impl AutosaveSettings {
    pub const MIN_INTERVAL_MINUTES: u32 = 1;
    pub const MAX_INTERVAL_MINUTES: u32 = 60;

    fn sanitize(&mut self) {
        if !(Self::MIN_INTERVAL_MINUTES..=Self::MAX_INTERVAL_MINUTES).contains(&self.interval_minutes) {
            self.interval_minutes = Self::default().interval_minutes;
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HandlePreset {
    pub name: String,
    pub placement: HandlePlacement,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HingePreset {
    pub name: String,
    pub placement: HingePlacement,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PlaceSettings {
    pub handle: HandlePlacement,
    pub hinge: HingePlacement,
    pub handle_presets: Vec<HandlePreset>,
    pub hinge_presets: Vec<HingePreset>,
    pub active_handle_preset: Option<String>,
    pub active_hinge_preset: Option<String>,
}

fn valid_count_rules(rules: &[HingeCountRule]) -> bool {
    let mut previous = 0.0;
    rules.iter().all(|rule| {
        let valid = rule.max_span.is_finite() && rule.max_span > previous && (2..=8).contains(&rule.count);
        previous = rule.max_span;
        valid
    })
}

fn sanitize_handle(h: &mut HandlePlacement, defaults: &HandlePlacement) {
    if !h.horizontal_offset.is_finite() || h.horizontal_offset < 0.0 {
        h.horizontal_offset = defaults.horizontal_offset;
    }
    if !h.vertical_offset.is_finite() || h.vertical_offset < 0.0 {
        h.vertical_offset = defaults.vertical_offset;
    }
}

fn sanitize_hinge(h: &mut HingePlacement, defaults: &HingePlacement) {
    if !(2..=8).contains(&h.count) {
        h.count = defaults.count;
    }
    if !h.end_offset.is_finite() || h.end_offset < 0.0 {
        h.end_offset = defaults.end_offset;
    }
    if !h.grid_origin.is_finite() {
        h.grid_origin = defaults.grid_origin;
    }
    if !h.count_rules.is_empty() && !valid_count_rules(&h.count_rules) {
        h.count_rules = defaults.count_rules.clone();
    }
}

impl PlaceSettings {
    /// Replace corrupt or nonsensical persisted numbers with the defaults; a dialog cannot apply them.
    pub fn sanitize(&mut self) {
        let defaults = PlaceSettings::default();
        sanitize_handle(&mut self.handle, &defaults.handle);
        sanitize_hinge(&mut self.hinge, &defaults.hinge);
        for preset in &mut self.handle_presets {
            sanitize_handle(&mut preset.placement, &defaults.handle);
        }
        for preset in &mut self.hinge_presets {
            sanitize_hinge(&mut preset.placement, &defaults.hinge);
        }
        if self.active_handle_preset.as_ref().is_some_and(|name| !self.handle_presets.iter().any(|preset| &preset.name == name)) {
            self.active_handle_preset = None;
        }
        if self.active_hinge_preset.as_ref().is_some_and(|name| !self.hinge_presets.iter().any(|preset| &preset.name == name)) {
            self.active_hinge_preset = None;
        }
    }

    pub fn save_handle_preset(&mut self, name: &str, placement: &HandlePlacement) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(preset) = self.handle_presets.iter_mut().find(|preset| preset.name == name) {
            preset.placement = placement.clone();
        } else {
            self.handle_presets.push(HandlePreset { name: name.to_string(), placement: placement.clone() });
        }
        self.active_handle_preset = Some(name.to_string());
    }

    pub fn save_hinge_preset(&mut self, name: &str, placement: &HingePlacement) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(preset) = self.hinge_presets.iter_mut().find(|preset| preset.name == name) {
            preset.placement = placement.clone();
        } else {
            self.hinge_presets.push(HingePreset { name: name.to_string(), placement: placement.clone() });
        }
        self.active_hinge_preset = Some(name.to_string());
    }

    pub fn delete_handle_preset(&mut self, name: &str) {
        self.handle_presets.retain(|preset| preset.name != name);
        if self.active_handle_preset.as_deref() == Some(name) {
            self.active_handle_preset = None;
        }
    }

    pub fn delete_hinge_preset(&mut self, name: &str) {
        self.hinge_presets.retain(|preset| preset.name != name);
        if self.active_hinge_preset.as_deref() == Some(name) {
            self.active_hinge_preset = None;
        }
    }
}

/// Handle placement dialog defaults: the same center/auto strategy that was used before the dialog.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HandlePlacement {
    pub orientation: HandleOrientation,
    pub horizontal: HorizontalAnchor,
    pub horizontal_offset: f64,
    pub vertical: VerticalAnchor,
    pub vertical_offset: f64,
}

impl Default for HandlePlacement {
    fn default() -> Self {
        HandlePlacement { orientation: HandleOrientation::Auto, horizontal: HorizontalAnchor::Center, horizontal_offset: 50.0, vertical: VerticalAnchor::Center, vertical_offset: 50.0 }
    }
}

/// Hinge placement dialog defaults: automatic count, 100 mm end offset and no 32 mm grid.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HingePlacement {
    pub auto_count: bool,
    pub count: usize,
    pub end_offset: f64,
    pub system32: bool,
    pub grid_origin: f64,
    pub count_rules: Vec<HingeCountRule>,
}

impl Default for HingePlacement {
    fn default() -> Self {
        HingePlacement {
            auto_count: true,
            count: 2,
            end_offset: 100.0,
            system32: false,
            grid_origin: 0.0,
            count_rules: vec![
                HingeCountRule { max_span: 900.0, count: 2 },
                HingeCountRule { max_span: 1600.0, count: 3 },
                HingeCountRule { max_span: 2000.0, count: 4 },
                HingeCountRule { max_span: 100000.0, count: 5 },
            ],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct GridSettings {
    pub on: bool,
    pub step: f32,
    pub major: u32,
}

impl Default for GridSettings {
    fn default() -> Self {
        GridSettings { on: true, step: 10.0, major: 10 }
    }
}

pub fn config_dir() -> Option<PathBuf> {
    // Tests neither read the user's settings and recent files (their language would change test output) nor overwrite them.
    if cfg!(test) {
        return None;
    }
    // Windows has no HOME, so settings go to %APPDATA%.
    let base = std::env::var_os("XDG_CONFIG_HOME").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let dir = base.join("dowel-craft");
    // Settings, recent files etc. from the program's former name are migrated once.
    let old = base.join("basis-craft");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    Some(dir)
}

fn file() -> Option<PathBuf> {
    Some(config_dir()?.join("settings.json"))
}

impl Settings {
    /// Settings from disk; missing or corrupt file means defaults.
    pub fn load() -> Settings {
        let mut s: Settings = file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if s.library_dirs.is_empty() && std::path::Path::new("example").exists() {
            s.library_dirs.push("example".into());
        }
        if s.texture_dirs.is_empty() && std::path::Path::new("example/textures").exists() {
            s.texture_dirs.push("example/textures".into());
        }
        if s.language.is_empty() {
            s.language = "en".into();
        }
        if !(0.5..=3.0).contains(&s.scale) {
            s.scale = 1.0;
        }
        s.place.sanitize();
        s.autosave.sanitize();
        s
    }

    /// Shortcut for an action: custom or default; `None` means unassigned.
    pub fn shortcut(&self, action: &str) -> Option<eframe::egui::KeyboardShortcut> {
        let default = crate::keys::ACTIONS.iter().find(|(id, ..)| *id == action).map(|(.., k)| *k);
        crate::keys::parse(self.keys.get(action).map(String::as_str).or(default)?)
    }

    /// Shortcut as text for menus and tooltips ("" means unassigned).
    pub fn key_label(&self, action: &str) -> String {
        self.shortcut(action).map(|sc| crate::keys::format(sc.modifiers, sc.logical_key)).unwrap_or_default()
    }

    /// Write to disk; errors go to the terminal (they don't disturb the window).
    pub fn save(&self) {
        let Some(f) = file() else { return };
        let res = f.parent().map(std::fs::create_dir_all).transpose().and_then(|_| dowel::write(&f, serde_json::to_string_pretty(self).unwrap_or_default()));
        if let Err(e) = res {
            eprintln!("[settings] {}: {e}", f.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_defaults_keep_previous_strategy() {
        let p = PlaceSettings::default();
        assert_eq!(p.handle.orientation, HandleOrientation::Auto);
        assert_eq!(p.handle.horizontal, HorizontalAnchor::Center);
        assert_eq!(p.handle.horizontal_offset, 50.0);
        assert_eq!(p.handle.vertical, VerticalAnchor::Center);
        assert_eq!(p.handle.vertical_offset, 50.0);
        assert!(p.hinge.auto_count);
        assert_eq!(p.hinge.count, 2);
        assert_eq!(p.hinge.end_offset, 100.0);
        assert!(!p.hinge.system32);
        assert_eq!(p.hinge.grid_origin, 0.0);
        assert_eq!(
            p.hinge.count_rules,
            vec![
                HingeCountRule { max_span: 900.0, count: 2 },
                HingeCountRule { max_span: 1600.0, count: 3 },
                HingeCountRule { max_span: 2000.0, count: 4 },
                HingeCountRule { max_span: 100000.0, count: 5 },
            ]
        );
        assert!(p.handle_presets.is_empty() && p.hinge_presets.is_empty());
        assert!(p.active_handle_preset.is_none() && p.active_hinge_preset.is_none());
    }

    #[test]
    fn old_settings_gain_place_defaults_and_custom_values_roundtrip() {
        let old: Settings = serde_json::from_str(r#"{"language":"ru","scale":1.25}"#).unwrap();
        assert_eq!(old.place, PlaceSettings::default());
        assert_eq!(old.autosave, AutosaveSettings::default());

        let mut s = Settings::default();
        s.place.handle = HandlePlacement {
            orientation: HandleOrientation::Vertical,
            horizontal: HorizontalAnchor::Right,
            horizontal_offset: 42.0,
            vertical: VerticalAnchor::Top,
            vertical_offset: 30.0,
        };
        s.place.hinge = HingePlacement { auto_count: false, count: 3, end_offset: 120.0, system32: true, grid_origin: 16.0, ..Default::default() };
        s.autosave = AutosaveSettings { enabled: false, interval_minutes: 15 };
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.place, s.place);
        assert_eq!(back.autosave, s.autosave);
    }

    #[test]
    fn place_settings_sanitize_bad_values() {
        let mut broken = PlaceSettings {
            handle: HandlePlacement { horizontal_offset: -1.0, vertical_offset: f64::NAN, ..Default::default() },
            hinge: HingePlacement { count: 0, end_offset: f64::INFINITY, grid_origin: f64::NAN, count_rules: vec![HingeCountRule { max_span: 0.0, count: 1 }], ..Default::default() },
            ..Default::default()
        };
        broken.sanitize();
        assert_eq!(broken, PlaceSettings::default());

        let mut custom = PlaceSettings {
            handle: HandlePlacement { orientation: HandleOrientation::Vertical, horizontal: HorizontalAnchor::Left, horizontal_offset: 40.0, vertical: VerticalAnchor::Bottom, vertical_offset: 25.0 },
            hinge: HingePlacement { auto_count: false, count: 4, end_offset: 120.0, system32: true, grid_origin: 16.0, ..Default::default() },
            handle_presets: vec![HandlePreset { name: "Right bottom".into(), placement: HandlePlacement { horizontal: HorizontalAnchor::Right, horizontal_offset: 80.0, vertical: VerticalAnchor::Bottom, vertical_offset: 90.0, ..Default::default() } }],
            hinge_presets: vec![HingePreset { name: "Three".into(), placement: HingePlacement { auto_count: false, count: 3, ..Default::default() } }],
            active_handle_preset: Some("Right bottom".into()),
            active_hinge_preset: Some("Missing".into()),
        };
        let mut expected = custom.clone();
        expected.active_hinge_preset = None;
        custom.sanitize();
        assert_eq!(custom, expected);
    }

    #[test]
    fn named_place_presets_save_update_and_delete() {
        let mut place = PlaceSettings::default();
        let first = HandlePlacement { horizontal: HorizontalAnchor::Right, horizontal_offset: 80.0, vertical: VerticalAnchor::Bottom, vertical_offset: 90.0, ..Default::default() };
        place.save_handle_preset("  Right bottom  ", &first);
        assert_eq!(place.active_handle_preset.as_deref(), Some("Right bottom"));
        assert_eq!(place.handle_presets, vec![HandlePreset { name: "Right bottom".into(), placement: first.clone() }]);

        let updated = HandlePlacement { orientation: HandleOrientation::Vertical, ..first };
        place.save_handle_preset("Right bottom", &updated);
        assert_eq!(place.handle_presets.len(), 1);
        assert_eq!(place.handle_presets[0].placement, updated);

        let hinge = HingePlacement { auto_count: false, count: 3, end_offset: 120.0, system32: true, ..Default::default() };
        place.save_hinge_preset("Three on 32", &hinge);
        assert_eq!(place.active_hinge_preset.as_deref(), Some("Three on 32"));
        assert_eq!(place.hinge_presets[0].placement, hinge);

        place.delete_handle_preset("Right bottom");
        assert!(place.handle_presets.is_empty());
        assert!(place.active_handle_preset.is_none());
        assert_eq!(place.active_hinge_preset.as_deref(), Some("Three on 32"));
    }

    #[test]
    fn autosave_settings_sanitize_interval_and_keep_disable() {
        let mut a = AutosaveSettings { enabled: false, interval_minutes: 0 };
        a.sanitize();
        assert_eq!(a, AutosaveSettings { enabled: false, interval_minutes: 2 });
        let mut a = AutosaveSettings { enabled: true, interval_minutes: 999 };
        a.sanitize();
        assert_eq!(a.interval_minutes, 2);
        assert!(a.enabled);
        let mut a = AutosaveSettings { enabled: true, interval_minutes: 15 };
        a.sanitize();
        assert_eq!(a.interval_minutes, 15);
    }
}

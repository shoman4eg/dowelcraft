//! Window settings kept between launches: fastener library folders, language.
//! File: `~/.config/dowel-craft/settings.json` (or `$XDG_CONFIG_HOME/dowel-craft`, on Windows `%APPDATA%\dowel-craft`).

use std::collections::BTreeMap;
use std::path::PathBuf;

use dowel::hardware::{HandleAnchor, HandleOrientation, HingeCountRule};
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
    #[serde(deserialize_with = "lenient")]
    pub place: PlaceSettings,
    /// Machines the CNC programs are written for.
    pub cnc_formats: Vec<String>,
    /// Parts come to the CNC machine with their edge banding on.
    pub cnc_banded: bool,
    /// Dimensions of the project are not drawn in 3D.
    pub hide_dimensions: bool,
    /// Nor its guide lines.
    pub hide_guides: bool,
    #[serde(deserialize_with = "lenient")]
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

/// Where a handle goes: the `layout` of `furniture.place`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct HandlePlacement {
    pub orientation: HandleOrientation,
    pub anchor: HandleAnchor,
}

/// How many hinges and where along the door.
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
        let rule = |max_span, count| HingeCountRule { max_span, count };
        HingePlacement { auto_count: true, count: 2, end_offset: 100.0, system32: false, grid_origin: 0.0, count_rules: vec![rule(900.0, 2), rule(1600.0, 3), rule(2000.0, 4), rule(100000.0, 5)] }
    }
}

impl HingePlacement {
    /// The `layout` of `furniture.place`.
    pub fn layout(&self) -> serde_json::Value {
        let mut layout = serde_json::json!({ "end_offset": self.end_offset, "system32": self.system32 });
        if !self.auto_count {
            layout["count"] = self.count.into();
        } else if !self.count_rules.is_empty() {
            layout["count_rules"] = serde_json::json!(in_order(&self.count_rules));
        }
        if self.system32 {
            layout["grid_origin"] = self.grid_origin.into();
        }
        layout
    }
}

/// A named placement scheme.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Preset<T> {
    pub name: String,
    pub placement: T,
}

/// Hardware placement: the last used settings and named schemes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct PlaceSettings {
    #[serde(deserialize_with = "lenient")]
    pub handle: HandlePlacement,
    #[serde(deserialize_with = "lenient")]
    pub hinge: HingePlacement,
    #[serde(deserialize_with = "lenient_list")]
    pub handle_presets: Vec<Preset<HandlePlacement>>,
    #[serde(deserialize_with = "lenient_list")]
    pub hinge_presets: Vec<Preset<HingePlacement>>,
}

/// Schemes in a file, to pass on to someone.
#[derive(Serialize, Deserialize)]
pub struct SchemeFile {
    format: String,
    #[serde(default)]
    pub handle_presets: Vec<Preset<HandlePlacement>>,
    #[serde(default)]
    pub hinge_presets: Vec<Preset<HingePlacement>>,
}

impl SchemeFile {
    const FORMAT: &str = "dowel-craft-placement-schemes/1";

    pub fn from_settings(s: &PlaceSettings) -> Self {
        SchemeFile { format: Self::FORMAT.into(), handle_presets: s.handle_presets.clone(), hinge_presets: s.hinge_presets.clone() }
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).ok().filter(|f: &Self| f.format == Self::FORMAT).ok_or_else(|| "not a file with placement schemes".into())
    }

    /// Add the schemes; the user's own ones are never replaced. Returns how many were added.
    pub fn add_to(self, s: &mut PlaceSettings) -> usize {
        fn add<T: PartialEq>(list: &mut Vec<Preset<T>>, new: Vec<Preset<T>>) -> usize {
            let before = list.len();
            for mut p in new {
                if list.iter().any(|old| old.name == p.name && old.placement == p.placement) {
                    continue;
                }
                let name = p.name.clone();
                let mut n = 2;
                while list.iter().any(|old| old.name == p.name) {
                    p.name = format!("{name} ({n})");
                    n += 1;
                }
                list.push(p);
            }
            list.len() - before
        }
        let added = add(&mut s.handle_presets, self.handle_presets) + add(&mut s.hinge_presets, self.hinge_presets);
        s.sanitize();
        added
    }
}

/// The table can be filled in any order; of two rows with one size the first counts.
fn in_order(rules: &[HingeCountRule]) -> Vec<HingeCountRule> {
    let mut rules = rules.to_vec();
    rules.sort_by(|a, b| a.max_span.total_cmp(&b.max_span));
    rules.dedup_by(|b, a| a.max_span == b.max_span);
    rules
}

fn valid_count_rules(rules: &[HingeCountRule]) -> bool {
    let mut previous = 0.0;
    rules.iter().all(|rule| {
        let valid = rule.max_span.is_finite() && rule.max_span > previous && (2..=8).contains(&rule.count);
        previous = rule.max_span;
        valid
    })
}

fn sanitize_handle(h: &mut HandlePlacement) {
    for v in [&mut h.anchor.horizontal_offset, &mut h.anchor.vertical_offset] {
        if !v.is_finite() || *v < 0.0 {
            *v = 50.0;
        }
    }
}

fn sanitize_hinge(h: &mut HingePlacement, defaults: &HingePlacement) {
    h.count_rules = in_order(&h.count_rules);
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
    /// Replace nonsensical numbers with the defaults.
    pub fn sanitize(&mut self) {
        let defaults = HingePlacement::default();
        self.handle_presets.iter_mut().map(|p| &mut p.placement).chain([&mut self.handle]).for_each(sanitize_handle);
        self.hinge_presets.iter_mut().map(|p| &mut p.placement).chain([&mut self.hinge]).for_each(|h| sanitize_hinge(h, &defaults));
    }
}

/// A list without the items this version cannot read.
fn lenient_list<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<serde_json::Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// A part of the settings this version cannot read falls back to its defaults without taking the rest along.
fn lenient<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default())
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
    use dowel::hardware::{HorizontalAnchor, VerticalAnchor};

    use super::*;

    fn handle(offset: f64) -> HandlePlacement {
        HandlePlacement { orientation: HandleOrientation::Vertical, anchor: HandleAnchor { horizontal: HorizontalAnchor::Right, horizontal_offset: offset, vertical: VerticalAnchor::Top, vertical_offset: 30.0 } }
    }

    #[test]
    fn place_settings_load_and_survive_bad_values() {
        let old: Settings = serde_json::from_str(r#"{"language":"ru","scale":1.25}"#).unwrap();
        assert_eq!((&old.place, old.autosave), (&PlaceSettings::default(), AutosaveSettings::default()));
        let newer: Settings = serde_json::from_str(r#"{"language":"ru","place":{"handle":{"orientation":"diagonal"}}}"#).unwrap();
        assert_eq!((newer.language.as_str(), newer.place), ("ru", PlaceSettings::default()));
        let list = r#"{"place":{"hinge_presets":[{"name":"New","placement":{"count":"many"}},{"name":"Mine","placement":{"count":3,"count_rules":[{"max_span":900,"count":3},{"max_span":500,"count":2}]}}]}}"#;
        let mut one: PlaceSettings = serde_json::from_str::<Settings>(list).unwrap().place;
        one.sanitize();
        assert_eq!(one.hinge_presets.len(), 1, "an unreadable scheme does not take the others along");
        assert_eq!(one.hinge_presets[0].placement.count_rules.iter().map(|r| r.count).collect::<Vec<_>>(), [2, 3]);

        let mut s = Settings { place: PlaceSettings { handle: handle(42.0), hinge: HingePlacement { auto_count: false, count: 3, ..Default::default() }, handle_presets: vec![Preset { name: "Mine".into(), placement: handle(80.0) }], ..Default::default() }, ..Default::default() };
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.place, s.place);

        s.place.handle.anchor.horizontal_offset = f64::NAN;
        s.place.hinge = HingePlacement { count: 0, end_offset: f64::INFINITY, grid_origin: f64::NAN, count_rules: vec![HingeCountRule { max_span: 0.0, count: 1 }], ..Default::default() };
        s.place.sanitize();
        assert_eq!((s.place.handle.anchor.horizontal_offset, s.place.hinge), (50.0, HingePlacement::default()));
    }

    /// Imported schemes never replace the user's own.
    #[test]
    fn schemes_travel_by_file() {
        let theirs = PlaceSettings { handle_presets: vec![Preset { name: "Standard".into(), placement: handle(10.0) }, Preset { name: "Same".into(), placement: handle(5.0) }], ..Default::default() };
        let text = serde_json::to_string(&SchemeFile::from_settings(&theirs)).unwrap();
        let mut mine = PlaceSettings { handle_presets: vec![Preset { name: "Standard".into(), placement: handle(99.0) }, Preset { name: "Same".into(), placement: handle(5.0) }], ..Default::default() };
        assert_eq!(SchemeFile::parse(&text).unwrap().add_to(&mut mine), 1);
        let names: Vec<_> = mine.handle_presets.iter().map(|p| (p.name.as_str(), p.placement.anchor.horizontal_offset)).collect();
        assert_eq!(names, [("Standard", 99.0), ("Same", 5.0), ("Standard (2)", 10.0)]);
        assert!(SchemeFile::parse("{}").is_err() && SchemeFile::parse(r#"{"format":"other"}"#).is_err());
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

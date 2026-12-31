//! Doors and drawers shown open: the selected ones or all of them (O, the button above 3D, the right-click menu).
//! Only the picture changes, not the project.

use std::sync::Arc;

use dowel::design::{self, Part, motion::{self, Motion}};
use eframe::egui;

use crate::{App, Sel, icons, viewport};

/// By part: the front it moves with and how.
type Moves = Vec<Option<(usize, Motion)>>;

#[derive(Default)]
pub(crate) struct Fronts {
    /// Fronts that are open or on their way: wanted open, and how far they are now (0…1).
    list: Vec<(Sel, bool, f32)>,
    /// For screenshots: this far open at once, without the animation.
    pub still: Option<f32>,
    /// What the views show, and which fronts were wanted when the collisions were looked for.
    shown: Option<(viewport::Opening, Vec<usize>)>,
    /// Of the parts at this revision.
    moves: Option<(u64, Arc<Moves>)>,
}

impl Fronts {
    pub fn close(&mut self) {
        for f in &mut self.list {
            f.1 = false;
        }
    }

    pub fn any(&self) -> bool {
        self.list.iter().any(|f| f.1)
    }

    fn is_open(&self, s: Sel) -> bool {
        self.list.iter().any(|f| f.0 == s && f.1)
    }

    fn set(&mut self, s: Sel, open: bool) {
        match self.list.iter_mut().find(|f| f.0 == s) {
            Some(f) => f.1 = open,
            None if open => self.list.push((s, true, 0.0)),
            None => {}
        }
    }
}

/// The fronts meant by the selection: a door or a drawer (any board of its box) itself; a handle or a hinge — the front
/// it is on; another part — the fronts of its cabinet or block.
fn meant(parts: &[Part], moves: &Moves, selected: &[usize], hardware: Option<[f64; 3]>) -> Vec<usize> {
    let mut out: Vec<usize> = selected.iter().filter_map(|&i| moves[i].map(|m| m.0)).collect();
    let fronts = || (0..parts.len()).filter(|&i| moves[i].is_some_and(|m| m.0 == i));
    let hi = |p: &Part, k: usize| p.origin[k] + p.size[k];
    if out.is_empty() && let Some(at) = hardware {
        // The nearest one: at a gap between two fronts both are close.
        let far = |p: &Part| (0..3).map(|k| (p.origin[k] - at[k]).max(at[k] - hi(p, k)).max(0.0)).fold(0.0, f64::max);
        out.extend(fronts().map(|i| (i, far(&parts[i]))).filter(|(_, d)| *d < 40.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i));
    }
    // Cabinets, blocks and boards of their own: how many parts and the box they take, in one pass for big models.
    let mut owners = std::collections::BTreeMap::<u32, (usize, [f64; 3], [f64; 3])>::new();
    for p in parts {
        let o = owners.entry(p.owner).or_insert((0, [f64::MAX; 3], [f64::MIN; 3]));
        o.0 += 1;
        for k in 0..3 {
            o.1[k] = o.1[k].min(p.origin[k]);
            o.2[k] = o.2[k].max(hi(p, k));
        }
    }
    // A Bazis model that is only viewed has one owner for everything: there are no cabinets to tell apart.
    if owners.len() == 1 && owners.contains_key(&0) {
        owners.clear();
    }
    for (&owner, &(count, mut lo, mut top)) in &owners {
        let mine: Vec<usize> = selected.iter().copied().filter(|&i| parts[i].owner == owner).collect();
        // A front or a board of its box means only itself, unless the whole cabinet or block is selected.
        if mine.is_empty() || mine.iter().any(|&i| moves[i].is_some()) && (mine.len() == 1 || mine.len() < count) {
            continue;
        }
        if count == 1 {
            // A board of its own (a shelf put into an opening): the smallest cabinet or block it is in.
            let p = &parts[mine[0]];
            let holds = |(lo, top): &([f64; 3], [f64; 3])| (0..3).all(|k| (lo[k]..=top[k]).contains(&(p.origin[k] + p.size[k] / 2.0)));
            let volume = |(lo, top): &([f64; 3], [f64; 3])| (0..3).map(|k| top[k] - lo[k]).product::<f64>();
            let Some(b) = owners.values().filter(|o| o.0 > 1).map(|o| (o.1, o.2)).filter(holds).min_by(|a, b| volume(a).total_cmp(&volume(b))) else { continue };
            (lo, top) = b;
        }
        // Fronts put into an opening are objects of their own: those standing in front of the cabinet are its fronts.
        out.extend(fronts().filter(|&i| {
            let p = &parts[i];
            let inside = |k: usize| (lo[k]..=top[k]).contains(&(p.origin[k] + p.size[k] / 2.0));
            inside(0) && inside(1) && p.origin[2] > lo[2] && p.origin[2] < top[2] + 50.0
        }));
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl App {
    fn moves(&self) -> Arc<Moves> {
        if let Some((_, m)) = self.fronts.moves.as_ref().filter(|m| m.0 == self.revision) {
            return m.clone();
        }
        let Ok(parts) = &self.parts else { return Default::default() };
        let hinge = dowel::i18n::bazis("library.hinge");
        let hinges: Vec<[f64; 3]> = self.session.as_ref().map(|s| design::furniture(&s.project).into_iter().filter(|(f, _)| f.kind == hinge).map(|(_, fr)| fr.origin).collect()).unwrap_or_default();
        Arc::new(motion::fronts(parts, &hinges))
    }

    /// Fronts of these parts (or of the selected hardware) and whether all of them are open.
    pub(crate) fn fronts_of(&self, selected: &[usize]) -> (Vec<Sel>, bool) {
        let Ok(parts) = &self.parts else { return (Vec::new(), false) };
        let hardware = self.furniture_sel.filter(|_| selected.is_empty()).and_then(|id| {
            let s = self.session.as_ref()?;
            design::furniture(&s.project).into_iter().find(|(f, _)| f.id == id).map(|(_, frame)| frame.origin)
        });
        let sels: Vec<Sel> = meant(parts, &self.moves(), selected, hardware).into_iter().map(|i| Sel::of(parts, i)).collect();
        let open = !sels.is_empty() && sels.iter().all(|s| self.fronts.is_open(*s));
        (sels, open)
    }

    /// The menu item "Open" or "Close" for the fronts of these parts; whether it was clicked.
    pub(crate) fn fronts_item(&self, ui: &mut egui::Ui, selected: &[usize]) -> bool {
        let (sels, open) = self.fronts_of(selected);
        if sels.is_empty() {
            return false;
        }
        let label = if open { "Close doors and drawers" } else { "Open doors and drawers" };
        ui.add(egui::Button::new(crate::i18n::t(label)).shortcut_text(self.settings.key_label("open"))).clicked()
    }

    /// Open these fronts, or close them if they all are open.
    pub(crate) fn toggle_these(&mut self, selected: &[usize]) {
        let (sels, open) = self.fronts_of(selected);
        for s in sels {
            self.fronts.set(s, !open);
        }
    }

    /// O and the button: the fronts of the selection; with nothing selected — all of them, or close what is open.
    pub(crate) fn toggle_fronts(&mut self) {
        let selected = self.selected_all();
        if !self.fronts_of(&selected).0.is_empty() {
            self.toggle_these(&selected);
        } else if self.fronts.any() {
            self.fronts.close();
        } else if !selected.is_empty() || self.furniture_sel.is_some() {
            self.status = crate::i18n::t("The selection has no doors or drawers. Click empty space to clear it, then O opens all");
        } else {
            self.open_all();
        }
    }

    pub(crate) fn open_all(&mut self) {
        let moves = self.moves();
        let Ok(parts) = &self.parts else { return };
        for i in (0..parts.len()).filter(|&i| moves[i].is_some_and(|m| m.0 == i)) {
            self.fronts.set(Sel::of(parts, i), true);
        }
    }

    /// The "Open doors and drawers" icon.
    pub(crate) fn open_toggle(&mut self, ui: &mut egui::Ui) {
        if icons::button(ui, icons::Icon::OpenFronts, 26.0, "Open doors and drawers (O): the selected ones, or all if none is; parts that hit something turn red", self.fronts.any()).clicked() {
            self.toggle_fronts();
        }
    }

    /// Opening animation and what each viewport shows (called once a frame).
    pub(crate) fn update_opening(&mut self, ctx: &egui::Context) {
        // Half a second from closed to open.
        let step = ctx.input(|i| i.stable_dt).min(0.1) * 2.0;
        let still = self.fronts.still;
        let mut moving = false;
        for (_, open, f) in &mut self.fronts.list {
            let goal = if *open { still.unwrap_or(1.0) } else { 0.0 };
            moving |= *f != goal;
            *f = if still.is_some() { goal } else if goal > *f { (*f + step).min(goal) } else { (*f - step).max(goal) };
        }
        self.fronts.list.retain(|(_, open, f)| *open || *f > 0.0);
        if moving {
            ctx.request_repaint();
        }
        self.fronts.shown = self.opening(moving);
        let opening = self.fronts.shown.as_ref().map(|s| s.0.clone());
        for v in std::iter::once(&mut self.viewport).chain(self.views.iter_mut()) {
            v.opening = opening.clone();
        }
    }

    fn opening(&mut self, moving: bool) -> Option<(viewport::Opening, Vec<usize>)> {
        if self.fronts.list.is_empty() {
            self.fronts.moves = None;
            return None;
        }
        let was = self.fronts.shown.take().filter(|s| s.0.revision == self.revision);
        let moves = self.moves();
        self.fronts.moves = Some((self.revision, moves.clone()));
        let parts = self.parts.as_ref().ok()?;
        // Fronts by part number; those that are gone after an edit are forgotten.
        let mut share = vec![0.0; parts.len()];
        let mut wanted = Vec::new();
        self.fronts.list.retain(|(s, open, f)| {
            let Some(i) = s.find(parts).filter(|&i| moves[i].is_some_and(|m| m.0 == i)) else { return false };
            share[i] = *f;
            if *open {
                wanted.push(i);
            }
            true
        });
        if !moving && was.as_ref().is_some_and(|s| s.1 == wanted) {
            return was;
        }
        let f: Vec<f32> = moves.iter().map(|m| m.map_or(0.0, |m| share[m.0])).collect();
        let (motions, clash) = match &was {
            Some((o, w)) if *w == wanted => (o.motions.clone(), o.clash.clone()),
            _ => {
                let of = |keep: &dyn Fn(usize) -> bool| moves.iter().map(|m| m.filter(|m| keep(m.0)).map(|m| m.1)).collect::<Vec<_>>();
                let mut clash = vec![false; parts.len()];
                for i in motion::clashes(parts, &of(&|front| wanted.contains(&front))) {
                    clash[i] = true;
                }
                (Arc::new(of(&|_| true)), Arc::new(clash))
            }
        };
        // Red only once the fronts are about where they hit.
        let settled = wanted.iter().all(|&i| share[i] > 0.5);
        Some((viewport::Opening { revision: self.revision, motions, f: Arc::new(f), clash, settled }, wanted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dowel::design::Kind;
    use crate::{MenuAct, Project, Session, json};

    /// Two cabinets: one with two drawers of its own, one with a door put into the opening (an object of its own).
    fn app() -> App {
        let mut app = App { session: Some(Session::new(Project::new("Open"))), ..App::default() };
        app.exec("material.add", json!({ "name": "Board", "thickness": 16 }));
        app.exec("cabinet.add", json!({ "width": 600, "height": 720, "depth": 500, "material": "Board", "plinth": 0, "drawers": [0, 0] }));
        app.exec("cabinet.add", json!({ "width": 400, "height": 720, "depth": 500, "material": "Board", "plinth": 0, "position": [600, 0, 0] }));
        app.exec("panel.add", json!({ "material": "Board", "plane": "front", "size": [396, 716], "position": [602, 2, 500], "kind": "door" }));
        app
    }

    fn select(app: &mut App, list: &[usize]) {
        let parts = app.parts.as_ref().unwrap();
        app.selection = list.iter().map(|&i| Sel::of(parts, i)).collect();
    }

    /// Lets the animation run to its end; the parts that are out of their place.
    fn out(app: &mut App) -> Vec<usize> {
        let ctx = egui::Context::default();
        for _ in 0..200 {
            let mut o = ctx.run_ui(egui::RawInput::default(), |_| {});
            o.textures_delta.clear();
            app.update_opening(&ctx);
        }
        app.viewport.opening.as_ref().map_or(Vec::new(), |o| (0..o.f.len()).filter(|&i| o.f[i] == 1.0).collect())
    }

    #[test]
    fn only_the_selected_front_opens() {
        let mut app = app();
        let parts = app.parts.as_ref().unwrap();
        let drawers: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].kind == Kind::Drawer).collect();
        let door = parts.iter().position(|p| p.kind == Kind::Door).unwrap();
        let side = parts.iter().position(|p| p.owner == 2 && p.kind == Kind::Body).unwrap();
        select(&mut app, &drawers[..1]);
        app.toggle_fronts();
        let one = out(&mut app);
        assert!(one.len() == 6 && one.contains(&drawers[0]), "the front and its box: {one:?}");
        // A board of the box means its drawer: O closes it.
        select(&mut app, &[*one.iter().find(|&&i| i != drawers[0]).unwrap()]);
        app.toggle_fronts();
        assert!(out(&mut app).is_empty() && app.viewport.opening.is_none());
        // A side of the cabinet: the door in front of it, from the menu as well.
        select(&mut app, &[side]);
        app.menu_apply(MenuAct::Fronts);
        assert_eq!(out(&mut app), [door]);
        // A shelf put into the opening: the same cabinet's door.
        app.exec("panel.add", json!({ "material": "Board", "plane": "horizontal", "size": [368, 480], "position": [616, 100, 0] }));
        let shelf = app.parts.as_ref().unwrap().len() - 1;
        select(&mut app, &[shelf]);
        assert_eq!(app.fronts_of(&[shelf]), (vec![Sel::of(app.parts.as_ref().unwrap(), door)], true));
        // A board outside has none: O does not open everything because of it.
        app.exec("panel.add", json!({ "material": "Board", "plane": "horizontal", "size": [900, 600], "position": [2000, 720, 0] }));
        let far = app.parts.as_ref().unwrap().len() - 1;
        app.toggle_fronts();
        assert!(out(&mut app).is_empty());
        select(&mut app, &[far]);
        app.toggle_fronts();
        assert!(out(&mut app).is_empty() && !app.status.is_empty());
        select(&mut app, &[side]);
        app.toggle_fronts();
        // One more: both stay open.
        select(&mut app, &drawers[1..]);
        app.toggle_fronts();
        assert_eq!(out(&mut app).len(), 7);
        // Nothing selected: shuts what is open, then opens everything.
        select(&mut app, &[]);
        app.toggle_fronts();
        assert!(out(&mut app).is_empty());
        app.toggle_fronts();
        assert_eq!(out(&mut app).len(), 13);
        // Another tab starts shut; a front that was deleted is forgotten.
        app.exec("object.remove", json!({ "ids": [app.parts.as_ref().unwrap()[door].id] }));
        assert_eq!(out(&mut app).len(), 12);
        app.new_project();
        assert!(out(&mut app).is_empty());
    }

    /// The whole cabinet selected: its own drawers and the door put into it.
    #[test]
    fn a_whole_cabinet_opens_all_its_fronts() {
        let mut app = app();
        app.exec("panel.add", json!({ "material": "Board", "plane": "front", "size": [100, 100], "position": [100, 300, 520], "kind": "door" }));
        let parts = app.parts.as_ref().unwrap();
        let own: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].owner == 1).collect();
        assert_eq!(app.fronts_of(&own).0.len(), 3);
    }

    #[test]
    fn a_handle_means_the_front_it_is_on() {
        let app = app();
        let parts = app.parts.as_ref().unwrap();
        let moves = app.moves();
        let door = parts.iter().position(|p| p.kind == Kind::Door).unwrap();
        assert_eq!(meant(parts, &moves, &[], Some([620.0, 400.0, 516.0])), [door]);
        assert!(meant(parts, &moves, &[], Some([620.0, 400.0, 900.0])).is_empty());
        assert!(meant(parts, &moves, &[], None).is_empty());
    }
}

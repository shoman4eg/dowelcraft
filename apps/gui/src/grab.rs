//! Moving the selection from the keyboard, as in Blender: G, then the mouse, X, Y or Z to keep to an axis, a number for the
//! exact distance; a click or Enter puts it down, Esc or a right click cancels.

use eframe::egui::{self, Key};
use serde_json::json;

use crate::App;

/// The selection in hand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grab {
    /// What was selected: with something else selected it is over.
    pub ids: Vec<u32>,
    /// The axis it keeps to; without one — the axis the mouse goes along most.
    pub axis: Option<usize>,
    /// The distance typed, mm; it beats the mouse.
    pub typed: String,
    /// Where the mouse has it.
    pub mouse: [f64; 3],
}

impl Grab {
    /// The shift of the selection now, mm.
    pub fn shift(&self) -> [f64; 3] {
        match (self.axis, self.typed.replace(',', ".").parse::<f64>()) {
            (Some(axis), Ok(v)) => std::array::from_fn(|k| if k == axis { v } else { 0.0 }),
            // The mouse may be off the views since the axis was chosen.
            (Some(axis), _) => std::array::from_fn(|k| if k == axis { self.mouse[k] } else { 0.0 }),
            _ => self.mouse,
        }
    }

    /// A number needs an axis: the one it is moving along now, else X.
    fn type_char(&mut self, c: char) {
        let point = matches!(c, '.' | ',') && !self.typed.contains(['.', ',']);
        if c.is_ascii_digit() || point || c == '-' && self.typed.is_empty() {
            self.axis = self.axis.or(self.mouse.iter().position(|v| *v != 0.0)).or(Some(0));
            self.typed.push(c);
        }
    }

    /// X, Y, Z choose the axis (held down they repeat: the same one again changes nothing); `true` — put it down.
    fn key(&mut self, key: Key) -> bool {
        let axis = match key {
            Key::X => 0,
            Key::Y => 1,
            Key::Z => 2,
            Key::Backspace => {
                self.typed.pop();
                return false;
            }
            _ => return key == Key::Enter,
        };
        self.axis = Some(axis);
        false
    }

    /// What is written at the mouse.
    pub fn label(&self) -> String {
        let d = self.shift();
        let typed = if self.typed.is_empty() { String::new() } else { format!("  [{}▏]", self.typed) };
        // Two views can move it along different axes.
        let axes = (0..3).filter(|&k| self.axis == Some(k) || d[k] != 0.0);
        let moved: Vec<String> = axes.map(|k| format!("{} {}", ["X", "Y", "Z"][k], crate::num(d[k]))).collect();
        if moved.is_empty() { "X · Y · Z".into() } else { moved.join("  ") + &typed }
    }

    /// Takes the keys meant for the move; Esc and shortcuts with Ctrl or Alt go on.
    fn take_keys(&mut self, input: &mut egui::InputState) -> bool {
        let mut done = false;
        input.events.retain(|e| match e {
            egui::Event::Text(t) => {
                t.chars().for_each(|c| self.type_char(c));
                false
            }
            egui::Event::Key { key: Key::Escape, .. } => true,
            egui::Event::Key { key, pressed, modifiers, .. } if !modifiers.command && !modifiers.alt => {
                if *pressed {
                    done |= self.key(*key);
                }
                false
            }
            _ => true,
        });
        done
    }
}

impl App {
    /// G: takes the selection in hand; without one says what to do.
    pub(crate) fn start_grab(&mut self) {
        if self.session.is_none() || self.grab.is_some() {
            return;
        }
        let ids = self.delete_targets();
        if ids.is_empty() {
            self.status = "Select what to move first, then G. Guide lines are Shift+G".into();
            return;
        }
        self.leave_tools();
        // It is moved where it belongs, not where the open fronts are.
        self.open.0 = false;
        (self.start, self.view) = (false, crate::Pane::Model);
        self.grab = Some(Grab { ids, ..Grab::default() });
    }

    /// The keyboard while something is in hand (before hotkeys: digits are views).
    pub(crate) fn grab_keys(&mut self, ui: &mut egui::Ui) {
        let gone = self.grab.as_ref().is_some_and(|g| g.ids != self.delete_targets()) || self.view != crate::Pane::Model || self.start;
        let editing = ui.ctx().text_edit_focused();
        let Some(g) = &mut self.grab else { return };
        if gone {
            self.grab = None;
        } else if !editing && ui.input_mut(|i| g.take_keys(i)) {
            self.put_down();
        }
    }

    pub(crate) fn put_down(&mut self) {
        let Some(g) = self.grab.take() else { return };
        let d = g.shift();
        if d != [0.0; 3] && g.ids == self.delete_targets() {
            self.exec("object.move", json!({ "ids": g.ids, "d": d }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(g: &mut Grab, keys: &[Key], text: &str) -> bool {
        let mut input = egui::InputState::default();
        let key = |&key: &Key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        input.events = keys.iter().map(key).chain([egui::Event::Text(text.into())]).collect();
        let done = g.take_keys(&mut input);
        assert!(input.events.is_empty(), "nothing is left for the hotkeys");
        done
    }

    #[test]
    fn an_axis_and_a_number() {
        let mut g = Grab { mouse: [0.0, 12.0, 0.0], ..Grab::default() };
        assert_eq!((g.shift(), g.label().as_str()), ([0.0, 12.0, 0.0], "Y 12"));
        // The letter comes as text too, in any keyboard layout.
        assert!(!press(&mut g, &[Key::X], "\u{447}"));
        press(&mut g, &[], "-15,5");
        assert_eq!(g.shift(), [-15.5, 0.0, 0.0]);
        // Another axis keeps the number; erased, it follows the mouse again.
        press(&mut g, &[Key::Z], "z");
        assert_eq!(g.shift(), [0.0, 0.0, -15.5]);
        press(&mut g, &[Key::Backspace; 5], "");
        assert_eq!((g.shift(), g.axis), ([0.0; 3], Some(2)), "the mouse has not moved along Z yet");
        // Held down, the key repeats: the axis stays.
        for _ in 0..3 {
            press(&mut g, &[Key::Z], "");
            assert_eq!(g.axis, Some(2));
        }
        // A number with no axis goes along the one it moves along.
        g.axis = None;
        press(&mut g, &[Key::Num5], "5");
        assert_eq!(g.shift(), [0.0, 5.0, 0.0]);
        assert!(press(&mut g, &[Key::Enter], ""));
    }

    #[test]
    fn put_down_is_one_move() {
        let mut app = App { session: Some(dowel::design::Session::new(dowel::design::Project::new("G"))), ..App::default() };
        app.start_grab();
        assert!(app.grab.is_none() && app.status.contains("Shift+G"), "nothing to move");
        app.exec("material.add", json!({ "name": "Board", "thickness": 16 }));
        app.exec("cabinet.add", json!({ "width": 600, "height": 720, "depth": 500, "material": "Board" }));
        app.selection = vec![crate::Sel { owner: 1, id: 0, nth: 0 }];
        app.start_grab();
        app.grab.as_mut().unwrap().mouse = [7.0, 0.0, 0.0];
        app.selection.clear();
        app.put_down();
        assert_eq!(app.session.as_ref().unwrap().project.cabinets[0].position[0], 0.0, "another selection is not moved");
        app.selection = vec![crate::Sel { owner: 1, id: 0, nth: 0 }];
        app.start_grab();
        app.grab.as_mut().unwrap().mouse = [40.0, 0.0, 0.0];
        app.put_down();
        assert!(app.grab.is_none());
        assert_eq!(app.session.as_ref().unwrap().project.cabinets[0].position, [40.0, 0.0, 0.0]);
    }
}

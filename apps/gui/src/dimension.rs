//! Dimensions in 3D: two corners, then the mouse takes the line aside and a click leaves it there.

use dowel::design::dimension::Placed;
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use serde_json::{Value, json};

use crate::App;

/// The dimension tool: the corners picked so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DimTool {
    pub a: Option<[f64; 3]>,
    pub b: Option<[f64; 3]>,
}

/// A place for the line of a dimension: what it measures along (none — straight) and its shift from the first corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub axis: Option<usize>,
    pub offset: [f64; 3],
}

/// Where the line may go so that it passes under the mouse, the likeliest first. `at` — a model point on screen (a parallel
/// view), `straight` — corner to corner, not along an axis.
pub fn spots(a: [f64; 3], b: [f64; 3], at: impl Fn([f64; 3]) -> Vec2, mouse: Vec2, straight: bool) -> Vec<Spot> {
    let d: [f64; 3] = std::array::from_fn(|k| b[k] - a[k]);
    let len = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    let from = at(a);
    let shown = |v: [f64; 3]| at(std::array::from_fn(|k| a[k] + v[k])) - from;
    let unit = |k: usize, v: f64| std::array::from_fn::<f64, 3, _>(|i| if i == k { v } else { 0.0 });
    let largest = (0..3).map(|k| shown(unit(k, 1000.0)).length()).fold(0.0, f32::max);
    let lines: Vec<(Option<usize>, [f64; 3])> = if straight { vec![(None, d)] } else { (0..3).filter(|&k| d[k].abs() > 0.5).map(|k| (Some(k), unit(k, d[k]))).collect() };
    let mut out: Vec<(i32, f64, Spot)> = Vec::new();
    for (axis, along) in lines {
        let s = shown(along);
        // Looks at the viewer: nothing to see of this dimension.
        if s.length() < 3.0 {
            continue;
        }
        for side in (0..3).filter(|&k| axis != Some(k) && (axis.is_some() || d[k].abs() < 0.9 * len)) {
            let u = shown(unit(side, 1000.0));
            let det = s.x * u.y - s.y * u.x;
            // So does this side, or it runs along the line on screen: the mouse cannot take the line there.
            if u.length() < 0.1 * largest || det.abs() < 0.1 * s.length() * u.length() {
                continue;
            }
            let m = mouse - from;
            let (part, off) = ((m.x * u.y - m.y * u.x) / det, (s.x * m.y - s.y * m.x) / det * 1000.0);
            // Better a line with the mouse between its ends, then the nearer one.
            let outside = (-part).max(part - 1.0).max(0.0) * s.length();
            out.push(((outside / 8.0) as i32, f64::from(off.abs()), Spot { axis, offset: unit(side, f64::from(off).round() + 0.0) }));
        }
    }
    out.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    out.into_iter().map(|(_, _, s)| s).collect()
}

const INK: Color32 = Color32::from_rgb(0xdd, 0xe2, 0xea);
const PICKED: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x3b);

/// The line of a dimension on screen and its label's rectangle; none — it looks at the viewer.
pub fn layout(p: &Placed, at: impl Fn([f64; 3]) -> Pos2) -> Option<([Pos2; 2], egui::Rect)> {
    let line = p.line.map(at);
    let size = Vec2::new(crate::num(p.length().round()).len() as f32 * 7.0 + 30.0, 18.0);
    ((line[1] - line[0]).length() > 6.0).then(|| (line, egui::Rect::from_center_size(line[0] + (line[1] - line[0]) / 2.0, size)))
}

/// Is a screen point on the dimension: its label or its line.
pub fn hit(p: &Placed, at: impl Fn([f64; 3]) -> Pos2, m: Pos2) -> bool {
    let Some(([a, b], label)) = layout(p, at) else { return false };
    let d = b - a;
    let u = ((m - a).dot(d) / d.length_sq()).clamp(0.0, 1.0);
    label.contains(m) || (a + d * u - m).length() < 4.0
}

pub fn draw(painter: &egui::Painter, p: &Placed, at: impl Fn([f64; 3]) -> Pos2, picked: bool) {
    let Some(([a, b], label)) = layout(p, &at) else { return };
    let ink = if picked { PICKED } else { INK };
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.6));
    for (corner, end) in [(at(p.a), a), (at(p.b), b)] {
        painter.line_segment([corner, end], thin);
    }
    painter.line_segment([a, b], Stroke::new(if picked { 2.0 } else { 1.2 }, ink));
    // Slanted ticks at the ends, as on drawings.
    let d = (b - a).normalized();
    let tick = (d + d.rot90()) * 4.0;
    for end in [a, b] {
        painter.line_segment([end - tick, end + tick], Stroke::new(1.5, ink));
    }
    painter.rect_filled(label, 3.0, Color32::from_black_alpha(170));
    painter.text(label.center(), egui::Align2::CENTER_CENTER, crate::i18n::t(format!("{} mm", crate::num(p.length().round()))), egui::FontId::proportional(13.0), ink);
}

impl App {
    /// The dimension tool on or off; the other tools step aside, the fronts are shut: corners are where they belong.
    pub(crate) fn toggle_dimension(&mut self) {
        let on = self.dim_tool.is_none() && self.session.is_some();
        self.leave_tools();
        if on {
            self.dim_tool = Some(DimTool::default());
            self.open.0 = false;
            self.settings.hide_dimensions = false;
        }
    }

    /// A corner was clicked with the tool on.
    pub(crate) fn dimension_point(&mut self, p: [f64; 3]) {
        let Some(t) = &mut self.dim_tool else { return };
        match t.a {
            None => t.a = Some(p),
            Some(a) if (0..3).any(|k| (a[k] - p[k]).abs() > 0.5) => t.b = Some(p),
            Some(_) => {}
        }
    }

    /// The third click: the dimension stays, the tool waits for the next one.
    pub(crate) fn dimension_place(&mut self, s: Spot) {
        let Some(DimTool { a: Some(a), b: Some(b) }) = self.dim_tool else { return };
        let axis: Value = s.axis.map_or(Value::Null, |k| json!(["x", "y", "z"][k]));
        self.exec("dimension.add", json!({ "a": a, "b": b, "axis": axis, "offset": s.offset }));
        self.dim_tool = Some(DimTool::default());
    }

    /// "Cabinet dimensions": the usual ones for the selection, for everything if nothing is selected.
    pub(crate) fn usual_dimensions(&mut self) {
        let ids = self.targets();
        if let Some(r) = self.exec_ret("dimension.usual", json!({ "ids": ids })) {
            self.settings.hide_dimensions = false;
            self.status = match r["added"].as_u64() {
                Some(0) => crate::i18n::t("No new dimensions: they are there already"),
                n => crate::i18n::t(format!("Dimensions added: {}. Ctrl+Z removes them", n.unwrap_or(0))),
            };
        }
    }

    /// The tool's hint and the buttons for all dimensions.
    pub(crate) fn dimension_params(&mut self, ui: &mut egui::Ui) {
        let hint = match self.dim_tool {
            Some(DimTool { a: None, .. }) => "Click the first part corner",
            Some(DimTool { b: None, .. }) => "Click the second part corner",
            _ => "Move the line aside and click. Shift — straight from corner to corner, Space — another side",
        };
        ui.label(crate::i18n::t(hint));
        let any = self.session.as_ref().is_some_and(|s| !s.project.dimensions.is_empty());
        if ui.add_enabled(any, egui::Button::new(crate::i18n::t("Remove all dimensions"))).clicked() {
            self.exec("dimension.clear", json!({}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_goes_where_the_mouse_is() {
        // Front view, a pixel per mm, Y up.
        let front = |p: [f64; 3]| Vec2::new(p[0] as f32, -p[1] as f32);
        let (a, b) = ([0.0, 0.0, 0.0], [600.0, 700.0, 20.0]);
        // Under the corners: the width, 50 below the first one.
        assert_eq!(spots(a, b, front, Vec2::new(300.0, 50.0), false)[0], Spot { axis: Some(0), offset: [0.0, -50.0, 0.0] });
        // To the right: the height.
        assert_eq!(spots(a, b, front, Vec2::new(680.0, -300.0), false)[0], Spot { axis: Some(1), offset: [680.0, 0.0, 0.0] });
        // The depth looks at the viewer.
        assert!(spots(a, b, front, Vec2::new(300.0, 50.0), false).iter().all(|s| s.axis != Some(2) && s.offset[2] == 0.0));
        assert_eq!(spots(a, b, front, Vec2::new(300.0, 50.0), true)[0].axis, None);
        // Turned: every place puts the line under the mouse.
        let turned = |p: [f64; 3]| Vec2::new((p[0] * 0.8 - p[2] * 0.5) as f32, (-p[1] * 0.9 + p[0] * 0.2 + p[2] * 0.3) as f32);
        let m = Vec2::new(200.0, 120.0);
        let list = spots(a, [600.0, 0.0, 0.0], turned, m, false);
        assert_eq!(list.len(), 2);
        for s in list {
            let [p, q] = Placed::new(a, [600.0, 0.0, 0.0], s.axis, s.offset).line.map(turned);
            let d = (q - p).normalized();
            assert!(((m - p).x * d.y - (m - p).y * d.x).abs() < 1.0, "{s:?}");
        }
    }
}

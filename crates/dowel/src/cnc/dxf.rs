//! DXF drawing of the part as it lies on the table; the layers tell what to do.

use std::fmt::{self, Write};

use super::{Format, Grooves, Op, Program, digits};
use crate::contour::Seg;

pub(super) static FORMAT: Format = Format { ext: "dxf", label: "DXF", write, grooves: Grooves::Full, outline: true, windows: false };

fn n(v: f64) -> String {
    digits(v, 4)
}

/// Entities and the layers they are on. Layers tell what to do: CONTOUR<thickness>, HOLE_FACE<depth>, HOLE_EDGE<height>,
/// GROOVE_FACE<width>/<depth>.
#[derive(Default)]
struct Drawing {
    layers: Vec<(String, u32)>,
    entities: String,
}

impl Drawing {
    fn layer(&mut self, kind: &str, sizes: &[f64], color: u32) -> String {
        let name = format!("{kind}{}", sizes.iter().map(|v| n(*v).replace('.', ",")).collect::<Vec<_>>().join("/"));
        if !self.layers.iter().any(|(l, _)| *l == name) {
            self.layers.push((name.clone(), color));
        }
        name
    }

    fn line(&mut self, layer: &str, dashed: bool, a: [f64; 2], b: [f64; 2]) -> fmt::Result {
        let dash = if dashed { "6\nDASHED\n" } else { "" };
        write!(self.entities, "0\nLINE\n8\n{layer}\n{dash}10\n{}\n20\n{}\n11\n{}\n21\n{}\n", n(a[0]), n(a[1]), n(b[0]), n(b[1]))
    }

    fn circle(&mut self, layer: &str, c: [f64; 2], r: f64) -> fmt::Result {
        write!(self.entities, "0\nCIRCLE\n8\n{layer}\n10\n{}\n20\n{}\n40\n{}\n", n(c[0]), n(c[1]), n(r))
    }

    /// A strip from `a` to `b`, `width` wide, no further than the part's `size`.
    fn strip(&mut self, layer: &str, dashed: bool, a: [f64; 2], b: [f64; 2], width: f64, size: [f64; 3]) -> fmt::Result {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let o = [-(b[1] - a[1]) / len * width / 2.0, (b[0] - a[0]) / len * width / 2.0];
        let corner = |p: [f64; 2], k: f64| [(p[0] + o[0] * k).clamp(0.0, size[0]), (p[1] + o[1] * k).clamp(0.0, size[1])];
        let q = [corner(a, -1.0), corner(b, -1.0), corner(b, 1.0), corner(a, 1.0)];
        (0..4).try_for_each(|i| self.line(layer, dashed, q[i], q[(i + 1) % 4]))
    }
}

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let mut d = Drawing::default();
    let contour = d.layer("CONTOUR", &[p.size[2]], 7);
    for seg in &p.segs {
        match *seg {
            Seg::Line { a, b } => d.line(&contour, false, a, b),
            Seg::Circle { c, r } => d.circle(&contour, c, r),
            Seg::Arc { a, b, c, ccw } => {
                // DXF arcs always run counterclockwise.
                let (a, b) = if ccw { (a, b) } else { (b, a) };
                let angle = |q: [f64; 2]| (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees().rem_euclid(360.0);
                let r = (a[0] - c[0]).hypot(a[1] - c[1]);
                write!(d.entities, "0\nARC\n8\n{contour}\n10\n{}\n20\n{}\n40\n{}\n50\n{:.6}\n51\n{:.6}\n", n(c[0]), n(c[1]), n(r), angle(a), angle(b))
            }
        }?;
    }
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, .. } => {
                let layer = d.layer("HOLE_FACE", &[*depth], 1);
                d.circle(&layer, [*x, *y], dia / 2.0)
            }
            Op::Edge { end, at, z, dia, depth } => {
                let layer = d.layer("HOLE_EDGE", &[*z], 3);
                let (a, dir) = end.entry(*at, p.size);
                d.strip(&layer, true, a, [a[0] + dir[0] * depth, a[1] + dir[1] * depth], *dia, p.size)
            }
            Op::Groove { a, b, width, depth } => {
                let layer = d.layer("GROOVE_FACE", &[*width, *depth], 5);
                d.strip(&layer, false, *a, *b, *width, p.size)
            }
            // The contour is already drawn.
            Op::Outline(_) => Ok(()),
        }?;
    }
    s.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n2\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\n\n72\n65\n73\n0\n40\n0\n0\nLTYPE\n2\nDASHED\n70\n0\n3\n\n72\n65\n73\n2\n40\n3\n49\n2\n49\n-1\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n");
    writeln!(s, "70\n{}", d.layers.len())?;
    for (name, color) in &d.layers {
        writeln!(s, "0\nLAYER\n2\n{name}\n70\n0\n62\n{color}\n6\nCONTINUOUS")?;
    }
    write!(s, "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", d.entities)
}

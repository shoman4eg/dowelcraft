//! DXF drawing of the part as it lies on the table; the layers tell what to do and are named as in BAZIS-CNC: S_<thickness> —
//! the blank, FK_<thickness> — the contour, Z_<diameter>_<depth> — face holes, HO<height> — holes in the ends,
//! NZ_<depth> — grooves and pockets, NAME — the program's name.

use std::fmt::{self, Write};

use super::{Format, Grooves, Op, Program, digits};
use crate::contour::{self, Seg};

pub(super) static FORMAT: Format = Format { ext: "dxf", label: "DXF", write, grooves: Grooves::Full, outline: true, pockets: true, windows: true };

fn n(v: f64) -> String {
    digits(v, 4)
}

#[derive(Default)]
struct Drawing {
    layers: Vec<(String, u32)>,
    entities: String,
}

impl Drawing {
    fn layer(&mut self, name: &str, color: u32) -> String {
        let name = name.replace('.', "_");
        if !self.layers.iter().any(|(l, _)| *l == name) {
            self.layers.push((name.clone(), color));
        }
        name
    }

    fn line(&mut self, layer: &str, a: [f64; 2], b: [f64; 2]) -> fmt::Result {
        write!(self.entities, "0\nLINE\n8\n{layer}\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n", n(a[0]), n(a[1]), n(b[0]), n(b[1]))
    }

    fn circle(&mut self, layer: &str, c: [f64; 2], r: f64) -> fmt::Result {
        write!(self.entities, "0\nCIRCLE\n8\n{layer}\n10\n{}\n20\n{}\n40\n{}\n", n(c[0]), n(c[1]), n(r))
    }

    /// A closed line; the bulge of a point is the curve to the next one: the tangent of a quarter of its angle.
    fn closed(&mut self, layer: &str, points: &[([f64; 2], f64)]) -> fmt::Result {
        write!(self.entities, "0\nPOLYLINE\n8\n{layer}\n66\n1\n70\n1\n10\n0\n20\n0\n30\n0\n")?;
        for ([x, y], bulge) in points {
            write!(self.entities, "0\nVERTEX\n8\n{layer}\n10\n{}\n20\n{}\n", n(*x), n(*y))?;
            if *bulge != 0.0 {
                write!(self.entities, "42\n{bulge:.8}\n")?;
            }
        }
        write!(self.entities, "0\nSEQEND\n8\n{layer}\n")
    }
}

/// Start of a contour segment and its bulge.
fn vertex(s: &Seg) -> ([f64; 2], f64) {
    let Seg::Arc { a, c, ccw, .. } = *s else { return (contour::ends(s).0, 0.0) };
    let bulge = (contour::length(s) / (a[0] - c[0]).hypot(a[1] - c[1]) / 4.0).tan();
    (a, if ccw { bulge } else { -bulge })
}

fn write(s: &mut String, p: &Program, name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    let mut d = Drawing::default();
    let blank = d.layer(&format!("S_{}", n(h)), 3);
    d.closed(&blank, &[[0.0, 0.0], [0.0, b], [l, b], [l, 0.0]].map(|q| (q, 0.0)))?;
    let shape = d.layer(&format!("FK_{}", n(h)), 7);
    for lp in contour::loops(&p.segs).unwrap_or_default() {
        let segs: Vec<Seg> = lp.iter().map(|&(i, back)| if back { contour::reversed(&p.segs[i]) } else { p.segs[i] }).collect();
        match segs[..] {
            [Seg::Circle { c, r }] => d.circle(&shape, c, r)?,
            _ => d.closed(&shape, &segs.iter().map(vertex).collect::<Vec<_>>())?,
        }
    }
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, .. } => {
                let layer = d.layer(&format!("Z_{}_{}", n(*dia), n(*depth)), 6);
                d.circle(&layer, [*x, *y].map(|v| (v * 100.0).round() / 100.0), dia / 2.0)?;
            }
            Op::Edge { end, at, z, dia, depth } => {
                let layer = d.layer(&format!("HO{}", n(*z)), 4);
                let ([x, y], [dx, dy]) = end.entry(*at, p.size);
                let r = dia / 2.0;
                let q = [(0.0, -r), (*depth, -r), (*depth, r), (0.0, r)].map(|(u, v)| [x + dx * u + dy.abs() * v, y + dy * u + dx.abs() * v]);
                q.windows(2).try_for_each(|e| d.line(&layer, e[0], e[1]))?;
            }
            Op::Groove { a, b, width, depth } => {
                let layer = d.layer(&format!("NZ_{}", n(*depth)), 5);
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                let o = [-(b[1] - a[1]) / len * width / 2.0, (b[0] - a[0]) / len * width / 2.0];
                let corner = |p: &[f64; 2], k: f64| ([p[0] + o[0] * k, p[1] + o[1] * k], 0.0);
                d.closed(&layer, &[corner(a, -1.0), corner(b, -1.0), corner(b, 1.0), corner(a, 1.0)])?;
            }
            Op::Pocket { contour, depth } => {
                let layer = d.layer(&format!("NZ_{}", n(*depth)), 5);
                d.closed(&layer, &contour[1..].iter().map(|q| (*q, 0.0)).collect::<Vec<_>>())?;
            }
            // The contour is already drawn.
            Op::Outline { .. } => {}
        }
    }
    let text = d.layer("NAME", 210);
    write!(d.entities, "0\nTEXT\n8\n{text}\n10\n{}\n20\n{}\n40\n60\n1\n{name}\n", n(l / 3.0), n(b / 2.0))?;
    s.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$DWGCODEPAGE\n3\nANSI_1251\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n1\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\n\n72\n65\n73\n0\n40\n0\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n");
    writeln!(s, "70\n{}", d.layers.len())?;
    for (name, color) in &d.layers {
        writeln!(s, "0\nLAYER\n2\n{name}\n70\n0\n62\n{color}\n6\nCONTINUOUS")?;
    }
    write!(s, "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", d.entities)
}

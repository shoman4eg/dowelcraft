//! DXF drawing of the part as it lies on the table; the layers tell what to do.

use std::fmt::Write;

use super::{End, OVERDRILL, Op, Program, digits};
use crate::contour::Seg;

fn n(v: f64) -> String {
    digits(v, 4)
}

pub(super) fn dxf(p: &Program) -> String {
    let [l, bw, h] = p.size;
    // Layers tell what to do: CONTOUR<thickness>, HOLE_FACE<depth>, HOLE_EDGE<height>, GROOVE_FACE<width>/<depth>.
    let layer_n = |v: f64| n(v).replace('.', ",");
    let mut layers: Vec<(String, u32)> = Vec::new();
    let mut e = String::new();
    let mut layer = |name: String, color: u32| {
        if !layers.iter().any(|(l, _)| *l == name) {
            layers.push((name.clone(), color));
        }
        name
    };
    fn line(e: &mut String, layer: &str, dashed: bool, a: [f64; 2], b: [f64; 2]) {
        let dash = if dashed { "6\nDASHED\n" } else { "" };
        let _ = write!(e, "0\nLINE\n8\n{layer}\n{dash}10\n{}\n20\n{}\n11\n{}\n21\n{}\n", n(a[0]), n(a[1]), n(b[0]), n(b[1]));
    }
    fn frame(e: &mut String, layer: &str, dashed: bool, q: [[f64; 2]; 4]) {
        (0..4).for_each(|i| line(e, layer, dashed, q[i], q[(i + 1) % 4]));
    }
    let name = layer(format!("CONTOUR{}", layer_n(h)), 7);
    for s in &p.segs {
        let _ = match *s {
            Seg::Line { a, b } => {
                line(&mut e, &name, false, a, b);
                Ok(())
            }
            Seg::Circle { c, r } => write!(e, "0\nCIRCLE\n8\n{name}\n10\n{}\n20\n{}\n40\n{}\n", n(c[0]), n(c[1]), n(r)),
            Seg::Arc { a, b, c, ccw } => {
                // DXF arcs always run counterclockwise.
                let (a, b) = if ccw { (a, b) } else { (b, a) };
                let angle = |q: [f64; 2]| (q[1] - c[1]).atan2(q[0] - c[0]).to_degrees().rem_euclid(360.0);
                write!(e, "0\nARC\n8\n{name}\n10\n{}\n20\n{}\n40\n{}\n50\n{:.6}\n51\n{:.6}\n", n(c[0]), n(c[1]), n((a[0] - c[0]).hypot(a[1] - c[1])), angle(a), angle(b))
            }
        };
    }
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, through } => {
                let name = layer(format!("HOLE_FACE{}", layer_n(if *through { depth + OVERDRILL } else { *depth })), 1);
                let _ = write!(e, "0\nCIRCLE\n8\n{name}\n10\n{}\n20\n{}\n40\n{}\n", n(*x), n(*y), n(dia / 2.0));
            }
            Op::Edge { end, at, z, dia, depth } => {
                let name = layer(format!("HOLE_EDGE{}", layer_n(*z)), 3);
                let (lo, hi) = (at - dia / 2.0, at + dia / 2.0);
                let quad = match end {
                    End::Left => [[0.0, hi], [*depth, hi], [*depth, lo], [0.0, lo]],
                    End::Right => [[l, lo], [l - depth, lo], [l - depth, hi], [l, hi]],
                    End::Front => [[lo, 0.0], [lo, *depth], [hi, *depth], [hi, 0.0]],
                    End::Back => [[hi, bw], [hi, bw - depth], [lo, bw - depth], [lo, bw]],
                };
                frame(&mut e, &name, true, quad);
            }
            Op::Groove { a, b, width, depth } => {
                let name = layer(format!("GROOVE_FACE{}/{}", layer_n(*width), layer_n(*depth)), 5);
                let len = (b[0] - a[0]).hypot(b[1] - a[1]);
                let o = [-(b[1] - a[1]) / len * width / 2.0, (b[0] - a[0]) / len * width / 2.0];
                // A groove open to the end is wider than the part: drawn up to its edge.
                let inside = |q: [f64; 2]| [q[0].clamp(0.0, l), q[1].clamp(0.0, bw)];
                frame(&mut e, &name, false, [[a[0] - o[0], a[1] - o[1]], [b[0] - o[0], b[1] - o[1]], [b[0] + o[0], b[1] + o[1]], [a[0] + o[0], a[1] + o[1]]].map(inside));
            }
            // The contour itself is already drawn.
            Op::Outline(_) => {}
        }
    }
    let mut s = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n70\n2\n0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\n\n72\n65\n73\n0\n40\n0\n0\nLTYPE\n2\nDASHED\n70\n0\n3\n\n72\n65\n73\n2\n40\n3\n49\n2\n49\n-1\n0\nENDTAB\n0\nTABLE\n2\nLAYER\n");
    let _ = writeln!(s, "70\n{}", layers.len());
    for (name, color) in &layers {
        let _ = writeln!(s, "0\nLAYER\n2\n{name}\n70\n0\n62\n{color}\n6\nCONTINUOUS");
    }
    s + "0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n" + &e + "0\nENDSEC\n0\nEOF\n"
}

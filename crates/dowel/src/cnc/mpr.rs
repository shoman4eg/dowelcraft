//! Homag, Weeke: woodWOP (`.mpr`).

use std::fmt::{self, Write};

use super::{End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "mpr", label: "Homag, Weeke — woodWOP (MPR)", write, grooves: Grooves::Line, outline: true, pockets: true, windows: false };

/// Holes from this diameter are milled as round pockets, except hinge cups: every shop has a drill for them.
const POCKET: f64 = 20.0;
const HINGE_CUP: f64 = 35.0;

fn milled(dia: f64) -> bool {
    dia >= POCKET && (dia - HINGE_CUP).abs() > 0.01
}

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    write!(s, "[H\nVERSION=\"4.0 Alpha\"\nINCH=\"0\"\nOP=\"0\"\nFM=\"1\"\nFW=\"700\"\nVIEW=\"NOMIRROR\"\n_BSX={l:.6}\n_BSY={b:.6}\n_BSZ={h:.6}\n \n")?;
    // Contours are numbered: the milling refers to them. Outlines are declared before the work, a groove right before its milling.
    let mut contours = 0;
    let mut declare = |s: &mut String, op: &Op| -> Result<(usize, usize, f64), fmt::Error> {
        let Some((points, depth)) = op.path(h) else { return Ok((0, 0, 0.0)) };
        contours += 1;
        writeln!(s, "]{contours}")?;
        for (k, [x, y]) in points.iter().enumerate() {
            let (kind, more) = if k == 0 { ("KP", "Z=0\nKO=0\n") } else { ("KL", "") };
            write!(s, "$E{k}\n{kind}\nX={x:.4}\nY={y:.4}\n{more} \n")?;
        }
        Ok((contours, points.len() - 1, depth))
    };
    let mut shapes = Vec::new();
    for op in p.ops.iter().filter(|o| matches!(o, Op::Outline { .. })) {
        shapes.push(declare(s, op)?);
    }
    let mut shapes = shapes.into_iter();
    write!(s, "<100 \\WerkStck\\\nLA=\"{}\"\nBR=\"{}\"\nDI=\"{}\"\nFNX=\"0\"\nFNY=\"0\"\nAX=\"0\"\nAY=\"0\"\n", n(l), n(b), n(h))?;
    // One drill after another; pockets go after the face holes.
    let key = |o: &Op| match *o {
        Op::Face { dia, depth, .. } => (u8::from(milled(dia)), dia, depth),
        Op::Outline { .. } => (2, 0.0, 0.0),
        Op::Edge { end, dia, depth, .. } => (3 + end as u8, dia, depth),
        Op::Groove { .. } | Op::Pocket { .. } => (7, 0.0, 0.0),
    };
    let mut ops: Vec<&Op> = p.ops.iter().collect();
    ops.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
    });
    for op in ops {
        s.push_str(" \n");
        match op {
            Op::Face { x, y, dia, depth, .. } if milled(*dia) => {
                write!(s, "<112 \\Tasche\\\nXA=\"{0}\"\nYA=\"{1}\"\nLA=\"{2}\"\nBR=\"{2}\"\nRD=\"{3}\"\nWI=\"0\"\nTI=\"{4}\"\nT_=\"\"\nF_=\"0\"\nDS=\"0\"\n", n(*x), n(*y), n(*dia), n(dia / 2.0), n(*depth))?;
            }
            Op::Face { x, y, dia, depth, through } => {
                let mode = if *through { "LSL" } else { "LS" };
                write!(s, "<102 \\BohrVert\\\nXA=\"{}\"\nYA=\"{}\"\nTI=\"{}\"\nDU=\"{}\"\nBM=\"{mode}\"\nS_=\"2\"\nAN=\"1\"\nAB=\"0\"\nWI=\"0\"\n", n(*x), n(*y), n(*depth), n(*dia))?;
            }
            Op::Edge { end, at, z, dia, depth } => {
                let ([x, y], _) = end.entry(*at, p.size);
                let mode = match end {
                    End::Left => "XP",
                    End::Right => "XM",
                    End::Front => "YP",
                    End::Back => "YM",
                };
                write!(s, "<103 \\BohrHoriz\\\nXA=\"{}\"\nYA=\"{}\"\nZA=\"{}\"\nDU=\"{}\"\nTI=\"{}\"\nBM=\"{mode}\"\nAN=\"1\"\nAB=\"0\"\n", n(x), n(y), n(*z), n(*dia), n(*depth))?;
            }
            // As in a program from a real Weeke machine; the tool and the feeds are woodWOP's own.
            Op::Pocket { .. } => {
                let (contour, _, depth) = declare(s, op)?;
                write!(s, "<181 \\FreiFormTasche\\\nEA=\"{contour}:0\"\nAD=\"0\"\nTI=\"{}\"\nT_=\"\"\nF_=\"0\"\nDS=\"0\"\n", n(depth))?;
            }
            // The cutter runs on the right of an outline and along the middle of a groove; ZA is what is left under it.
            Op::Groove { .. } | Op::Outline { .. } => {
                let declared = if let Op::Outline { .. } = op { shapes.next() } else { None };
                let (contour, last, depth) = match declared {
                    Some(shape) => shape,
                    None => declare(s, op)?,
                };
                let (lead, side, feed, offset, bottom) = match op {
                    // Inside a cutout there may be no room for a side approach: straight down.
                    Op::Outline { inside, .. } => (if *inside { "SEN" } else { "TAN" }, "WRKR", "0", "", "@0".to_string()),
                    _ => ("SEN", "NoWRK", "STANDARD", "0", n(h - depth)),
                };
                write!(s, "<105 \\Konturfraesen\\\nEA=\"{contour}:0\"\nMDA=\"{lead}\"\nRK=\"{side}\"\nEE=\"{contour}:{last}\"\nMDE=\"{lead}_AB\"\nEM=\"0\"\nRI=\"1\"\nTNO=\"\"\nS_=\"STANDARD\"\nF_=\"{feed}\"\nAB=\"{offset}\"\nZA=\"{bottom}\"\nSTUFEN=\"0\"\nZSTART=\"0\"\nANZZST=\"1\"\n")?;
            }
        }
    }
    s.push_str("!\n");
    Ok(())
}

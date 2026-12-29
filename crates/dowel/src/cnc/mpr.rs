//! Homag, Weeke: woodWOP (`.mpr`).

use std::fmt::{self, Write};

use super::{End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "mpr", label: "Homag, Weeke — woodWOP (MPR)", write, grooves: Grooves::Full, outline: true, windows: false };

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    write!(s, "[H\nVERSION=\"4.0 Alpha\"\nINCH=\"0\"\nOP=\"0\"\nFM=\"1\"\nFW=\"700\"\nVIEW=\"NOMIRROR\"\n_BSX={l:.6}\n_BSY={b:.6}\n_BSZ={h:.6}\n\n")?;
    write!(s, "[001\nL=\"{}\"\nKM=\"Length\"\nB=\"{}\"\nKM=\"Width\"\nT=\"{}\"\nKM=\"Thickness\"\n\n", n(l), n(b), n(h))?;
    // Contours are declared first, the milling below refers to them by number.
    let outlines = p.ops.iter().filter_map(|o| if let Op::Outline(points) = o { Some(points) } else { None });
    for (i, points) in outlines.enumerate() {
        writeln!(s, "]{}", i + 1)?;
        for (k, [x, y]) in points.iter().enumerate() {
            let (kind, more) = if k == 0 { ("KP", "Z=0\nKO=0\n") } else { ("KL", "") };
            write!(s, "$E{k}\n{kind}\nX={x:.4}\nY={y:.4}\n{more}\n")?;
        }
    }
    s.push_str("<100 \\WerkStck\\\nLA=\"L\"\nBR=\"B\"\nDI=\"T\"\nFNX=\"0\"\nFNY=\"0\"\nAX=\"0\"\nAY=\"0\"\n\n");
    let mut contour = 0;
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, through } => {
                let mode = if *through { "LSL" } else { "LS" };
                write!(s, "<102 \\BohrVert\\\nXA=\"{}\"\nYA=\"{}\"\nBM=\"{mode}\"\nTI=\"{}\"\nDU=\"{}\"\n\n", n(*x), n(*y), n(*depth), n(*dia))?;
            }
            Op::Edge { end, at, z, dia, depth } => {
                let ([x, y], _) = end.entry(*at, p.size);
                let mode = match end {
                    End::Left => "XP",
                    End::Right => "XM",
                    End::Front => "YP",
                    End::Back => "YM",
                };
                write!(s, "<103 \\BohrHoriz\\\nXA=\"{}\"\nYA=\"{}\"\nZA=\"{}\"\nBM=\"{mode}\"\nTI=\"{}\"\nDU=\"{}\"\n\n", n(x), n(y), n(*z), n(*depth), n(*dia))?;
            }
            Op::Groove { a, b, width, depth } => {
                write!(s, "<109 \\Nuten\\\nXA=\"{}\"\nYA=\"{}\"\nXE=\"{}\"\nYE=\"{}\"\nNB=\"{}\"\nRK=\"NOWRK\"\nTI=\"{}\"\n\n", n(a[0]), n(a[1]), n(b[0]), n(b[1]), n(*width), n(*depth))?;
            }
            Op::Outline(points) => {
                contour += 1;
                let last = points.len() - 1;
                write!(s, "<105 \\Konturfraesen\\\nEA=\"{contour}:0\"\nMDA=\"SEN\"\nRK=\"WRKR\"\nEE=\"{contour}:{last}\"\nMDE=\"SEN_AB\"\nEM=\"0\"\nRI=\"1\"\nTNO=\"\"\nS_=\"STANDARD\"\nF_=\"0\"\nAB=\"\"\nZA=\"@0\"\nSTUFEN=\"0\"\nZSTART=\"0\"\nANZZST=\"1\"\n\n")?;
            }
        }
    }
    s.push_str("!\n");
    Ok(())
}

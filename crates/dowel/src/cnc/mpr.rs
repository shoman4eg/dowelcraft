//! Homag, Weeke: woodWOP (`.mpr`).

use std::fmt::Write;

use super::{End, OVERDRILL, Op, Program, n};

pub(super) fn mpr(p: &Program) -> String {
    let [l, b, h] = p.size;
    let mut s = format!("[H\nVERSION=\"4.0 Alpha\"\nINCH=\"0\"\nOP=\"0\"\nFM=\"1\"\nFW=\"700\"\nVIEW=\"NOMIRROR\"\n_BSX={l:.6}\n_BSY={b:.6}\n_BSZ={h:.6}\n\n");
    let _ = write!(s, "[001\nL=\"{}\"\nKM=\"Length\"\nB=\"{}\"\nKM=\"Width\"\nT=\"{}\"\nKM=\"Thickness\"\n\n", n(l), n(b), n(h));
    let outlines = || p.ops.iter().filter_map(|o| if let Op::Outline(pts) = o { Some(pts) } else { None });
    for (i, pts) in outlines().enumerate() {
        let _ = writeln!(s, "]{}", i + 1);
        for (k, [x, y]) in pts.iter().enumerate() {
            let _ = if k == 0 { write!(s, "$E0\nKP\nX={x:.4}\nY={y:.4}\nZ=0\nKO=0\n\n") } else { write!(s, "$E{k}\nKL\nX={x:.4}\nY={y:.4}\n\n") };
        }
    }
    s += "<100 \\WerkStck\\\nLA=\"L\"\nBR=\"B\"\nDI=\"T\"\nFNX=\"0\"\nFNY=\"0\"\nAX=\"0\"\nAY=\"0\"\n\n";
    let mut contour = 0;
    for op in &p.ops {
        let _ = match op {
            Op::Face { x, y, dia, depth, through } => {
                let (mode, depth) = if *through { ("LSL", depth + OVERDRILL) } else { ("LS", *depth) };
                write!(s, "<102 \\BohrVert\\\nXA=\"{}\"\nYA=\"{}\"\nBM=\"{mode}\"\nTI=\"{}\"\nDU=\"{}\"\n\n", n(*x), n(*y), n(depth), n(*dia))
            }
            Op::Edge { end, at, z, dia, depth } => {
                let (x, y, mode) = match end {
                    End::Left => (0.0, *at, "XP"),
                    End::Right => (l, *at, "XM"),
                    End::Front => (*at, 0.0, "YP"),
                    End::Back => (*at, b, "YM"),
                };
                write!(s, "<103 \\BohrHoriz\\\nXA=\"{}\"\nYA=\"{}\"\nZA=\"{}\"\nBM=\"{mode}\"\nTI=\"{}\"\nDU=\"{}\"\n\n", n(x), n(y), n(*z), n(*depth), n(*dia))
            }
            Op::Groove { a, b, width, depth } => {
                write!(s, "<109 \\Nuten\\\nXA=\"{}\"\nYA=\"{}\"\nXE=\"{}\"\nYE=\"{}\"\nNB=\"{}\"\nRK=\"NOWRK\"\nTI=\"{}\"\n\n", n(a[0]), n(a[1]), n(b[0]), n(b[1]), n(*width), n(*depth))
            }
            Op::Outline(pts) => {
                contour += 1;
                write!(
                    s,
                    "<105 \\Konturfraesen\\\nEA=\"{contour}:0\"\nMDA=\"SEN\"\nRK=\"WRKR\"\nEE=\"{contour}:{}\"\nMDE=\"SEN_AB\"\nEM=\"0\"\nRI=\"1\"\nTNO=\"\"\nS_=\"STANDARD\"\nF_=\"0\"\nAB=\"\"\nZA=\"@0\"\nSTUFEN=\"0\"\nZSTART=\"0\"\nANZZST=\"1\"\n\n",
                    pts.len() - 1
                )
            }
        };
    }
    s + "!\n"
}

//! Biesse: BiesseWorks (`.bpp`).

use std::fmt::{self, Write};

use super::{CUP, EPS, End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "bpp", label: "Biesse — BiesseWorks (BPP)", write, grooves: Grooves::LineAlong, outline: true, pockets: false, windows: false };

/// Drill of a face hole by its use: 0 — ordinary, 10 — through, 11 — cups from ⌀15.
fn bpp_tool(dia: f64, through: bool) -> u32 {
    if through { 10 } else if dia >= CUP { 11 } else { 0 }
}

/// The drill, cutter and saw tables every program carries; {T} — the part's thickness.
const TOOLS: &str = include_str!("bpp_tools.txt");

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    s.push_str("[HEADER]\nTYPE=BPP\nVER=120\n\n[DESCRIPTION]\n|\n\n[VARIABLES]\n");
    write!(s, "PAN=LPX|{}||4|\nPAN=LPY|{}||4|\nPAN=LPZ|{}||4|\n", n(l), n(b), n(h))?;
    s.push_str("PAN=ORLST|\"1\"||0|\nPAN=SIMMETRY|0||0|\nPAN=TLCHK|0||0|\nPAN=TOOLING|\"\"||0|\nPAN=CUSTSTR|\"\"||0|\nPAN=FCN|1.000000||0|\nPAN=XCUT|0||4|\nPAN=YCUT|0||4|\nPAN=JIGTH|0||4|\nPAN=CKOP|0||0|\nPAN=UNIQUE|0||0|\nPAN=MATERIAL|\"wood\"||0|\nPAN=PUTLST|\"\"||0|\nPAN=OPPWKRS|0||0|\nPAN=UNICLAMP|0||0|\nPAN=CHKCOLL|0||0|\nPAN=WTPIANI|0||0|\n\n[PROGRAM]\n");
    const TAIL: &str = "-1, 0, 0, 0, 0, 0, 1, \"\", 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0";
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, through } => {
                // A through hole: the depth is how far it goes below the part.
                let (depth, flag) = if *through { (0.0, 1) } else { (*depth, 0) };
                writeln!(s, "BV, \"TDCODE{}\", \"\" : 0, \"2\", {}, {}, 0, {}, {}, {flag}, {TAIL}, {flag}, -1", bpp_tool(*dia, *through), n(*x), n(*y), n(depth), n(*dia))
            }
            Op::Edge { end, at, z, dia, depth } => {
                let (side, corner) = biesse_side(*end);
                writeln!(s, "BH, \"TDCODE0\", \"\" : {side}, \"{corner}\", {}, {}, 0, {}, {}, 0, {TAIL}, 1, -1", n(*at), n(*z), n(*depth), n(*dia))
            }
            // Saw cut along X; its Y runs from the opposite side of the part.
            Op::Groove { a, b: e, depth, .. } if (a[1] - e[1]).abs() < EPS => {
                // Code 7 — the groove starts or ends inside the part.
                let (from, to) = (a[0].min(e[0]), a[0].max(e[0]));
                let tool = if from > EPS || to < l - EPS { 7 } else { 5 };
                writeln!(s, "CUT_X, \"TDCODE{tool}\", \"\" : 0, \"1\", {}, {}, 0, {}, {}, 0, 0, \"\", YES, 0, NO, NO, 0, 0, 0, 0, 0, 1, \"\"", n(from), n(b - a[1]), n(*depth), n(to - from))
            }
            Op::Groove { .. } | Op::Pocket { .. } => Ok(()),
            Op::Outline { path: pts, .. } => {
                writeln!(s, "ROUT, \"TDCODE1\", \"\" : \"P1\", 0, \"1\", 0, 0, \"\", YES, 10, rpNO, 0, 0, 5, 5, 50, 0, 45, YES, 0, 0, 0, 0, 0, azrNO, 1, NO, NO, 0, 0, NO, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1")?;
                for (k, [x, y]) in pts.iter().enumerate() {
                    if k == 0 { writeln!(s, "  START_POINT, \"\", \"\" : {}, {}, 0", n(*x), n(b - y)) } else { writeln!(s, "  LINE_EP, \"\", \"\" : {}, {}, 0, 0, scOFF, 0, 0, 0", n(*x), n(b - y)) }?;
                }
                writeln!(s, "  ENDPATH, \"\", \"\" :")
            }
        }?;
    }
    write!(s, "\n[VBSCRIPT]\n\n[MACRODATA]\n\n[TDCODES]\nVER=1\n{}\n[PCF]\n\n[TOOLING]\n\n", TOOLS.replace("{T}", &n(h)))
}

/// Biesse's side number and reference corner of an end.
pub(super) fn biesse_side(end: End) -> (u32, u32) {
    match end {
        End::Left => (1, 4),
        End::Front => (2, 1),
        End::Right => (3, 1),
        End::Back => (4, 4),
    }
}

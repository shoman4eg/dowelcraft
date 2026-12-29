//! Biesse: BiesseWorks (`.bpp`).

use std::fmt::{self, Write};

use super::{CUP, EPS, End, Format, Grooves, OVERDRILL, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "bpp", label: "Biesse — BiesseWorks (BPP)", write, grooves: Grooves::LineAlong, outline: true, windows: false };

/// Drill of a face hole by its use: 0 — ordinary, 10 — through, 11 — cups from ⌀15.
fn bpp_tool(dia: f64, through: bool) -> u32 {
    if through { 10 } else if dia >= CUP { 11 } else { 0 }
}

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    s.push_str("[HEADER]\nTYPE=BPP\nVER=120\n\n[DESCRIPTION]\n|\n\n[VARIABLES]\n");
    write!(s, "PAN=LPX|{}||4|\nPAN=LPY|{}||4|\nPAN=LPZ|{}||4|\n", n(l), n(b), n(h))?;
    s.push_str("PAN=ORLST|\"1\"||0|\nPAN=SIMMETRY|0||0|\nPAN=TLCHK|0||0|\nPAN=TOOLING|\"\"||0|\nPAN=CUSTSTR|\"\"||0|\nPAN=FCN|1.000000||0|\nPAN=XCUT|0||4|\nPAN=YCUT|0||4|\nPAN=JIGTH|0||4|\nPAN=CKOP|0||0|\nPAN=UNIQUE|0||0|\nPAN=MATERIAL|\"wood\"||0|\nPAN=PUTLST|\"\"||0|\nPAN=OPPWKRS|0||0|\nPAN=UNICLAMP|0||0|\nPAN=CHKCOLL|0||0|\nPAN=WTPIANI|0||0|\n\n[PROGRAM]\n");
    let mut tools: Vec<u32> = Vec::new();
    let mut code = |c: u32| {
        if !tools.contains(&c) {
            tools.push(c);
        }
        format!("TDCODE{c}")
    };
    const TAIL: &str = "-1, 0, 0, 0, 0, 0, 1, \"\", 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0";
    for op in &p.ops {
        match op {
            Op::Face { x, y, dia, depth, through } => {
                // A through hole: the depth is how far it goes below the part.
                let (depth, flag) = if *through { (OVERDRILL, 1) } else { (*depth, 0) };
                writeln!(s, "BV, \"{}\", \"\" : 0, \"2\", {}, {}, 0, {}, {}, {flag}, {TAIL}, 0, -1", code(bpp_tool(*dia, *through)), n(*x), n(*y), n(depth), n(*dia))
            }
            Op::Edge { end, at, z, dia, depth } => {
                let (side, corner) = biesse_side(*end);
                writeln!(s, "BH, \"{}\", \"\" : {side}, \"{corner}\", {}, {}, 0, {}, {}, 0, {TAIL}, 1, -1", code(0), n(*at), n(*z), n(*depth), n(*dia))
            }
            // Saw cut along X; its Y runs from the opposite side of the part.
            Op::Groove { a, b: e, depth, .. } if (a[1] - e[1]).abs() < EPS => {
                writeln!(s, "CUT_X, \"{}\", \"\" : 0, \"1\", {}, {}, 0, {}, {}, 0, 0, \"\", YES, 0, NO, NO, 0, 0, 0, 0, 0, 1, \"\"", code(5), n(a[0].min(e[0])), n(b - a[1]), n(*depth), n((a[0] - e[0]).abs()))
            }
            Op::Groove { .. } => Ok(()),
            Op::Outline(pts) => {
                writeln!(s, "ROUT, \"{}\", \"\" : \"P1\", 0, \"1\", 0, 0, \"\", YES, 10, rpNO, 0, 0, 5, 5, 50, 0, 45, YES, 0, 0, 0, 0, 0, azrNO, 1, NO, NO, 0, 0, NO, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1", code(1))?;
                for (k, [x, y]) in pts.iter().enumerate() {
                    if k == 0 { writeln!(s, "  START_POINT, \"\", \"\" : {}, {}, 0", n(*x), n(b - y)) } else { writeln!(s, "  LINE_EP, \"\", \"\" : {}, {}, 0, 0, scOFF, 0, 0, 0", n(*x), n(b - y)) }?;
                }
                writeln!(s, "  ENDPATH, \"\", \"\" :")
            }
        }?;
    }
    s.push_str("\n[VBSCRIPT]\n\n[MACRODATA]\n\n[TDCODES]\nVER=1\n");
    tools.sort_by_key(|c| [0, 10, 11, 5, 1].iter().position(|x| x == c));
    for c in tools {
        match c {
            1 => write!(s, "(MST)<LN=1,NJ=TDCODE1,TYW=2,NT=1,>\n(GEN)<WT=2,DL=1,>\n(TOO)<DI=10,SP=10,COD=,>\n(IO)<AI=0,AO=0,IN=0,OUT=0,PR=0,PDI=0,PDO=0,DA=0,DT=0,>\n(WRK)<TC=1,DP={},IC=\"\",IM=\"\",IA=\"\",PC=0,>\n", n(h)),
            5 => write!(s, "(MST)<LN=1,NJ=TDCODE5,TYW=3,NT=1,>\n(GEN)<WT=3,DL=1,>\n(TOO)<DI=0,CL=2,COD=,TY=200,>\n(WRK)<DR=0,TC=0,TT=0,RC=0,IC=\"\",IM=\"\",IA=\"\",>\n"),
            _ => {
                let (dia, kind, depth) = match c {
                    10 => (8, 1, 12),
                    11 => (14, 3, 20),
                    _ => (8, 0, 12),
                };
                write!(s, "(MST)<LN=2,NJ=TDCODE{c},TYW=1,NT=1,>\n(GEN)<WT=1,DL=1,>\n(TOO)<DI={dia},SP=8,CL=0,TY={kind},>\n(WRK)<DP={depth},IC=\"\",IM=\"\",IA=\"\",>\n")
            }
        }?;
    }
    s.write_str("\n[PCF]\n\n[TOOLING]\n\n")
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

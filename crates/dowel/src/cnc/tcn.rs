//! TpaCAD (`.tcn`).

use std::fmt::Write;

use super::{End, OVERDRILL, Op, Program, n};

pub(super) fn tcn(p: &Program) -> String {
    let [l, b, h] = p.size;
    let mut s = format!("TPA\\ALBATROS\\EDICAD\\00.00:00:r0w0\n::SIDE=1;3;4;5;6;\n::UNm DL={} DH={} DS={}\n", n(l), n(b), n(h));
    s += "OFFS{\n#0=0.0|0\n#1=0.0|0\n#2=0.0|0\n#3=0|0\n#4=0|0\n#5=0|0\n#6=0|0\n#7=0|0\n}OFFS\nVARV{\n#0=0.0|0\n#1=0.0|0\n#2=0.0|0\n#3=0.0|0\n#4=0.0|0\n#5=0.0|0\n#6=0.0|0\n#7=0.0|0\n}VARV\nVAR{\n}VAR\nSPEC{\n::0\n::0\n}SPEC\nOPTI{\n::0\n";
    s += &"::0;0;0;0;0;0;\n".repeat(6);
    s += &"::0;0;0;0;0;0;0;\n".repeat(6);
    s += "}OPTI\nLINK{\n}LINK\nPREV{\n}PREV\n";
    let mut ws = 0;
    for side in 1..=6 {
        let _ = writeln!(s, "SIDE#{side}{{");
        for op in &p.ops {
            let on = match op {
                Op::Edge { end: End::Front, .. } => 3,
                Op::Edge { end: End::Right, .. } => 4,
                Op::Edge { end: End::Back, .. } => 5,
                Op::Edge { end: End::Left, .. } => 6,
                _ => 1,
            };
            if on != side {
                continue;
            }
            ws += 1;
            let mut hole = |x: f64, y: f64, depth: f64, dia: f64| writeln!(s, "W#81{{ ::WTp WS={ws}  #1={} #2={} #3={} #8015=0 #1002={} #205= #201=1 #1001=0 }}W", n(x), n(y), n(-depth), n(dia));
            let _ = match op {
                Op::Face { x, y, dia, depth, through } => hole(*x, *y, if *through { depth + OVERDRILL } else { *depth }, *dia),
                Op::Edge { at, z, dia, depth, .. } => hole(*at, *z, *depth, *dia),
                Op::Groove { .. } | Op::Outline(_) => {
                    let (pts, depth, comp) = match op {
                        Op::Groove { a, b, depth, .. } => (vec![*a, *b], *depth, 0),
                        Op::Outline(pts) => (pts.clone(), h, 2),
                        _ => continue,
                    };
                    for (k, [x, y]) in pts.iter().enumerate() {
                        let _ = if k == 0 {
                            writeln!(s, "W#89{{ ::WTs WS={ws}  #8015=0 #1={} #2={} #3={} #8101=0 #8096=0 #201=1 #205= #40={comp} #8136=0 #8135=0 #9521=0 }}W", n(*x), n(*y), n(-depth))
                        } else {
                            writeln!(s, "W#2201{{ ::WTl  #8015=0 #1={} #2={} }}W", n(*x), n(*y))
                        };
                    }
                    Ok(())
                }
            };
        }
        s += "}SIDE\n";
    }
    s
}

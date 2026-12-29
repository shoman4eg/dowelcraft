//! TpaCAD (`.tcn`).

use std::fmt::{self, Write};

use super::{End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "tcn", label: "TpaCAD (TCN)", write, grooves: Grooves::Line, outline: true, pockets: false, windows: false };

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    write!(s, "TPA\\ALBATROS\\EDICAD\\00.00:00:r0w0\n::SIDE=1;3;4;5;6;\n::UNm DL={} DH={} DS={}\n", n(l), n(b), n(h))?;
    s.push_str("OFFS{\n#0=0.0|0\n#1=0.0|0\n#2=0.0|0\n#3=0|0\n#4=0|0\n#5=0|0\n#6=0|0\n#7=0|0\n}OFFS\nVARV{\n#0=0.0|0\n#1=0.0|0\n#2=0.0|0\n#3=0.0|0\n#4=0.0|0\n#5=0.0|0\n#6=0.0|0\n#7=0.0|0\n}VARV\nVAR{\n}VAR\nSPEC{\n::0\n::0\n}SPEC\nOPTI{\n::0\n");
    s.push_str(&"::0;0;0;0;0;0;\n".repeat(6));
    s.push_str(&"::0;0;0;0;0;0;0;\n".repeat(6));
    s.push_str("}OPTI\nLINK{\n}LINK\nPREV{\n}PREV\n");
    let mut ws = 0;
    for side in 1..=6 {
        writeln!(s, "SIDE#{side}{{")?;
        for op in &p.ops {
            let on = match op {
                Op::Edge { end: End::Front, .. } => 3,
                Op::Edge { end: End::Right, .. } => 4,
                Op::Edge { end: End::Back, .. } => 5,
                Op::Edge { end: End::Left, .. } => 6,
                _ => 1,
            };
            if on != side || matches!(op, Op::Pocket { .. }) {
                continue;
            }
            ws += 1;
            let mut hole = |x: f64, y: f64, depth: f64, dia: f64, through: bool| writeln!(s, "W#81{{ ::WTp WS={ws}  #1={} #2={} #3={} #8015=0 #1002={} #205= #201=1 #1001={} }}W", n(x), n(y), n(-depth), n(dia), u8::from(through));
            match op {
                Op::Face { x, y, dia, depth, through } => hole(*x, *y, *depth, *dia, *through),
                Op::Edge { at, z, dia, depth, .. } => hole(*at, *z, *depth, *dia, false),
                Op::Pocket { .. } => Ok(()),
                Op::Groove { .. } | Op::Outline { .. } => {
                    let Some((points, depth)) = op.path(h) else { continue };
                    let side = if matches!(op, Op::Outline { .. }) { 2 } else { 0 };
                    for (k, [x, y]) in points.iter().enumerate() {
                        let (x, y) = (n(*x), n(*y));
                        if k == 0 { writeln!(s, "W#89{{ ::WTs WS={ws}  #8015=0 #1={x} #2={y} #3={} #8101=0 #8096=0 #201=1 #205= #40={side} #8136=0 #8135=0 #9521=0 }}W", n(-depth)) } else { writeln!(s, "W#2201{{ ::WTl  #8015=0 #1={x} #2={y} }}W") }?;
                    }
                    Ok(())
                }
            }?;
        }
        s.push_str("}SIDE\n");
    }
    Ok(())
}

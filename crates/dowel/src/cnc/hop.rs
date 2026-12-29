//! HolzHer: HOPS (`.hop`).

use std::fmt::Write;

use super::{CUP, End, OVERDRILL, Op, Program, n};

pub(super) fn hop(p: &Program, name: &str) -> String {
    let [l, b, h] = p.size;
    let mut s = format!(";MAKROTYP=0\n;BILD={name}.wmf\n;INFO=\n;WZGV=activemachine\n;MASCHINE=HOLZHER\n;NCNAME={name}\n;KOMMENTAR=\n;DX=0.000\n;DY=0.000\n;DZ=0\n;DIALOGDLL=Dialoge.Dll\n;DIALOGPROC=StandardFormAnzeigen\n;AUTOSCRIPTSTART=1\n;BUTTONBILD=\n;DIMENSION_UNIT=0\nVARS\n");
    let _ = write!(s, "   DX := {};*VAR*Dimension X\n   DY := {};*VAR*Dimension Y\n   DZ := {};*VAR*Dimension Z\nSTART\nFertigteil (DX,DY,DZ,0,0,0,0,0,'',0,0,0)\nCALL HH_Park ( VAL PARK:=3,X:=0,Y:=0)\n", n(l), n(b), n(h));
    // Drills first, then the router; each tool is called once.
    let mut tool = "";
    for op in &p.ops {
        let need = if matches!(op, Op::Face { .. } | Op::Edge { .. }) { "WZB" } else { "WZF" };
        if tool != need {
            tool = need;
            let _ = writeln!(s, "{need} (,_VE,_V,_VA,_SD,_ANF,'1')");
        }
        let path = |s: &mut String, pts: &[[f64; 2]], depth: f64, side: u32| {
            for (k, [x, y]) in pts.iter().enumerate() {
                let _ = if k == 0 { writeln!(s, "SP ({},{},{},{side},0,_ANF,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0)", n(*x), n(*y), n(-depth)) } else { writeln!(s, "G01 ({},{},{},0,0,0)", n(*x), n(*y), n(-depth)) };
            }
            writeln!(s, "EP (0,_ANF,0)")
        };
        let _ = match op {
            Op::Face { x, y, dia, depth, through } => writeln!(s, "Bohrung ({},{},{},{},{},0,0,0,0,0,0,0)", n(*x), n(*y), n(*dia), n(-if *through { depth + OVERDRILL } else { *depth }), if *dia >= CUP && !through { 30 } else { 10 }),
            Op::Edge { end, at, z, dia, depth } => {
                let (x, y, angle) = match end {
                    End::Left => (0.0, *at, 0),
                    End::Front => (*at, 0.0, 90),
                    End::Right => (l, *at, 180),
                    End::Back => (*at, b, 270),
                };
                writeln!(s, "HorzB ({},{},{},{},{},0,0,{angle},0,0,0,0)", n(x), n(y), n(*z), n(*dia), n(-depth))
            }
            Op::Groove { a, b, depth, .. } => path(&mut s, &[*a, *b], *depth, 0),
            Op::Outline(pts) => path(&mut s, pts, h, 2),
        };
    }
    s
}

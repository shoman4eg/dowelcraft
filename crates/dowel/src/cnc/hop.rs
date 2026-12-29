//! HolzHer: HOPS (`.hop`).

use std::fmt::{self, Write};

use super::{CUP, End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "hop", label: "HolzHer — HOPS (HOP)", write, grooves: Grooves::Line, outline: true, pockets: false, windows: true };

fn write(s: &mut String, p: &Program, name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    write!(s, ";MAKROTYP=0\n;BILD={name}.wmf\n;INFO=\n;WZGV=activemachine\n;MASCHINE=HOLZHER\n;NCNAME={name}\n;KOMMENTAR=\n;DX=0.000\n;DY=0.000\n;DZ=0\n;DIALOGDLL=Dialoge.Dll\n;DIALOGPROC=StandardFormAnzeigen\n;AUTOSCRIPTSTART=1\n;BUTTONBILD=\n;DIMENSION_UNIT=0\nVARS\n")?;
    write!(s, "   DX := {};*VAR*Dimension X\n   DY := {};*VAR*Dimension Y\n   DZ := {};*VAR*Dimension Z\nSTART\nFertigteil (DX,DY,DZ,0,0,0,0,0,'',0,0,0)\nCALL HH_Park ( VAL PARK:=3,X:=0,Y:=0)\n", n(l), n(b), n(h))?;
    // Drills first, then the router; each tool is called once.
    let mut tool = "";
    for op in &p.ops {
        if let Op::Pocket { .. } = op {
            continue;
        }
        let need = if matches!(op, Op::Face { .. } | Op::Edge { .. }) { "WZB" } else { "WZF" };
        if tool != need {
            tool = need;
            writeln!(s, "{need} (,_VE,_V,_VA,_SD,_ANF,'1')")?;
        }
        match op {
            Op::Face { x, y, dia, depth, through } => writeln!(s, "Bohrung ({},{},{},{},{},0,0,0,0,0,0,0)", n(*x), n(*y), n(*dia), n(-depth), if *through { 20 } else if *dia >= CUP { 30 } else { 10 }),
            Op::Edge { end, at, z, dia, depth } => {
                let ([x, y], _) = end.entry(*at, p.size);
                let angle = match end {
                    End::Left => 0,
                    End::Front => 90,
                    End::Right => 180,
                    End::Back => 270,
                };
                writeln!(s, "HorzB ({},{},{},{},{},0,0,{angle},0,0,0,0)", n(x), n(y), n(*z), n(*dia), n(-depth))
            }
            Op::Pocket { .. } => Ok(()),
            Op::Groove { .. } | Op::Outline { .. } => {
                let Some((points, depth)) = op.path(h) else { continue };
                // The cutter runs on the right of an outline and along the middle of a groove.
                let side = if matches!(op, Op::Outline { .. }) { 2 } else { 0 };
                for (k, [x, y]) in points.iter().enumerate() {
                    let (x, y, z) = (n(*x), n(*y), n(-depth));
                    if k == 0 { writeln!(s, "SP ({x},{y},{z},{side},0,_ANF,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0)") } else { writeln!(s, "G01 ({x},{y},{z},0,0,0)") }?;
                }
                writeln!(s, "EP (0,_ANF,0)")
            }
        }?;
    }
    Ok(())
}

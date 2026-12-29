//! IMA: Imawop (`.fmc`). The reference has drilling only.

use std::fmt::{self, Write};

use super::{End, Format, Grooves, Op, Program, n};

pub(super) static FORMAT: Format = Format { ext: "fmc", label: "IMA — Imawop (FMC)", write, grooves: Grooves::No, outline: false, pockets: false, windows: false };

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    s.push_str("[DOCINFO]\nL3=0.00\nT3=0.00\nR3=0.18\nB3=1.00\nL1=0.18\nT1=0.00\nR1=1.00\nB1=1.00\n\n");
    for (value, name) in [("8.0", "VERSION"), ("23", "SUBVERSION"), ("0.10000", "MASSTAB"), ("0", "WKSEXPAND")] {
        write!(s, "[VARDEFAU]\nINH={value}\nVAR=@{name}\n\n")?;
    }
    write!(s, "[PGKOPF40]\nABSTS=20\nAFB=1\nAXV=0\nAYV=0\nBEZB=Workpiece\nFAGRP=\nFFarbe=8\nFTB={}\nFTD={}\nFTL={}\n", n(b), n(h), n(l))?;
    // Parts wider than 600 mm have another clamping code (in the reference 22 up to 598.4 mm, 0 from 641 mm).
    let clamping = if b > 600.0 { 0 } else { 22 };
    write!(s, "HOLKA=-1\nKOM1=(NULL)\nKOM2=(NULL)\nLFarbe=0\nLOESEN=1\nMPB={clamping}\nNLB=0\nRTB=B+(2*AY)\nRTL=L+(2*AX)\nSPGLWKS=0\nVERSION=4.0.4.1\nWKDS=0\nZSCHABLO=0\n\n")?;
    for op in &p.ops {
        match op {
            // A drill for through holes is told by a diameter larger by 0.1.
            Op::Face { x, y, dia, depth, through } => write!(
                s,
                "[VBDMES40]\nAFB=1\nBEZB=Drilling\nDM={}\nF=8000\nFAN=2000\nGRP=1\nLGEAB=4\nLGEAN=4\nMRICHT=0\nN=9000\nTASTEIN=-1\nTI={}\nX={}\nY={}\nZSM=0\n\n",
                n(if *through { dia + 0.1 } else { *dia }),
                n(*depth),
                n(*x),
                n(*y)
            ),
            Op::Edge { end, at, z, dia, depth } => {
                let kind = match end {
                    End::Left => "HBXPLU40",
                    End::Right => "HBXMIN40",
                    End::Front => "HBYPLU40",
                    End::Back => "HBYMIN40",
                };
                write!(s, "[{kind}]\nAFB=1\nBEZB=Edge drilling\nDM={}\nF=4000\nFAN=2000\nGRP=1\nKETTE=1\nLGEAN=4\nN=8000\nTI={}\n", n(*dia), n(*depth))?;
                // One hole: the other places of the row along the end are empty.
                let row = |axis: &str| (2..=6).map(|i| format!("{axis}{i}=(NULL)\n")).collect::<String>();
                let ([x, y], _) = end.entry(*at, p.size);
                let (after_x, after_y) = if matches!(end, End::Left | End::Right) { ("X2=-1\n".to_string(), row("Y")) } else { (row("X"), "Y2=-1\n".to_string()) };
                write!(s, "X1={}\n{after_x}Y1={}\n{after_y}", n(x), n(y))?;
                write!(s, "Z={}\n\n", n(*z))
            }
            _ => Ok(()),
        }?;
    }
    s.write_str("[PGENDE40]\nAFB=1\nBEZB=End\nPP=5\n")
}

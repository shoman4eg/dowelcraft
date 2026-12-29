//! IMA: Imawop (`.fmc`). The reference has drilling only.

use std::fmt::Write;

use super::{End, OVERDRILL, Op, Program, n};

pub(super) fn fmc(p: &Program) -> String {
    let [l, b, h] = p.size;
    let mut s = String::from("[DOCINFO]\nL3=0.00\nT3=0.00\nR3=0.18\nB3=1.00\nL1=0.18\nT1=0.00\nR1=1.00\nB1=1.00\n\n");
    for (value, name) in [("8.0", "VERSION"), ("23", "SUBVERSION"), ("0.10000", "MASSTAB"), ("0", "WKSEXPAND")] {
        let _ = write!(s, "[VARDEFAU]\nINH={value}\nVAR=@{name}\n\n");
    }
    let _ = write!(s, "[PGKOPF40]\nABSTS=20\nAFB=1\nAXV=0\nAYV=0\nBEZB=Workpiece\nFAGRP=\nFFarbe=8\nFTB={}\nFTD={}\nFTL={}\n", n(b), n(h), n(l));
    s += "HOLKA=-1\nKOM1=(NULL)\nKOM2=(NULL)\nLFarbe=0\nLOESEN=1\nMPB=22\nNLB=0\nRTB=B+(2*AY)\nRTL=L+(2*AX)\nSPGLWKS=0\nVERSION=4.0.4.1\nWKDS=0\nZSCHABLO=0\n\n";
    for op in &p.ops {
        let _ = match op {
            Op::Face { x, y, dia, depth, through } => write!(
                s,
                "[VBDMES40]\nAFB=1\nBEZB=Drilling\nDM={}\nF=8000\nFAN=2000\nGRP=1\nLGEAB=4\nLGEAN=4\nMRICHT=0\nN=9000\nTASTEIN=-1\nTI={}\nX={}\nY={}\nZSM=0\n\n",
                n(*dia),
                n(if *through { depth + OVERDRILL } else { *depth }),
                n(*x),
                n(*y)
            ),
            Op::Edge { end, at, z, dia, depth } => {
                let (kind, x) = match end {
                    End::Left => ("HBXPLU40", Some(0.0)),
                    End::Right => ("HBXMIN40", Some(l)),
                    End::Front => ("HBYPLU40", None),
                    End::Back => ("HBYMIN40", None),
                };
                let _ = write!(s, "[{kind}]\nAFB=1\nBEZB=Edge drilling\nDM={}\nF=4000\nFAN=2000\nGRP=1\nKETTE=1\nLGEAN=4\nN=8000\nTI={}\n", n(*dia), n(*depth));
                let nulls = |axis: &str| (2..=6).map(|i| format!("{axis}{i}=(NULL)\n")).collect::<String>();
                let _ = match x {
                    Some(x) => write!(s, "X1={}\nX2=-1\nY1={}\n{}", n(x), n(*at), nulls("Y")),
                    None => write!(s, "X1={}\n{}Y1={}\nY2=-1\n", n(*at), nulls("X"), n(if *end == End::Front { 0.0 } else { b })),
                };
                write!(s, "Z={}\n\n", n(*z))
            }
            _ => Ok(()),
        };
    }
    s + "[PGENDE40]\nAFB=1\nBEZB=End\nPP=5\n"
}

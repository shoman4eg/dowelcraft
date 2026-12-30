//! Biesse: CIX (`.cix`). The reference has drilling only.

use std::fmt::{self, Write};

use super::{End, Format, Grooves, Op, Program, bpp::biesse_side, n};

pub(super) static FORMAT: Format = Format { ext: "cix", label: "Biesse — CIX", write, grooves: Grooves::No, outline: false, pockets: false, windows: false };

fn write(s: &mut String, p: &Program, _name: &str) -> fmt::Result {
    let [l, b, h] = p.size;
    write!(s, "BEGIN ID CID3\n\tREL= 5.0\nEND ID\n\nBEGIN MAINDATA\n\tLPX={}\n\tLPY={}\n\tLPZ={}\n", n(l), n(b), n(h))?;
    s.push_str("\tORLST=\"1\"\n\tSIMMETRY=1\n\tTLCHK=0\n\tTOOLING=\"\"\n\tCUSTSTR=\"\"\n\tFCN=1.000000\n\tXCUT=0\n\tYCUT=0\n\tJIGTH=0\n\tCKOP=0\n\tUNIQUE=0\n\tMATERIAL=\"\"\n\tPUTLST=\"\"\n\tOPPWKRS=0\n\tUNICLAMP=0\n\tCHKCOLL=0\n\tWTPIANI=0\n\tCOLLTOOL=0\n\tCALCEDTH=0\n\tENABLELABEL=0\n\tLOCKWASTE=0\n\tLOADEDGEOPT=0\n\tITLTYPE=0\n\tRUNPAV=0\n\tFLIPEND=0\nEND MAINDATA\n\n");
    // Face holes, then the ends in the machine's own order.
    let turn = |o: &Op| match o {
        Op::Edge { end, .. } => [End::Back, End::Left, End::Front, End::Right].iter().position(|e| e == end).map_or(0, |i| i + 1),
        _ => 0,
    };
    let mut ops: Vec<&Op> = p.ops.iter().collect();
    ops.sort_by_key(|o| turn(o));
    for op in ops {
        let (name, side, corner, x, y, depth, dia, thr, rty, vtr) = match op {
            Op::Face { x, y, dia, depth, through } => ("BG", 0, 2, *x, *y, if *through { 0.0 } else { *depth }, *dia, if *through { "YES" } else { "NO" }, "rpNO", 0),
            Op::Edge { end, at, z, dia, depth } => {
                let (side, corner) = biesse_side(*end);
                ("BH", side, corner, *at, *z, *depth, *dia, "NO", "rpX", 1)
            }
            _ => continue,
        };
        let mut params: Vec<(&str, String)> = vec![("SIDE", side.to_string()), ("CRN", format!("\"{corner}\"")), ("X", n(x)), ("Y", n(y)), ("Z", "0".into()), ("DP", n(depth)), ("DIA", n(dia)), ("THR", thr.into()), ("RTY", rty.into())];
        params.extend(CIX_TAIL.split(' ').map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (k, if k == "VTR" { vtr.to_string() } else if k == "LAY" { format!("\"{name}\"") } else { v.to_string() })));
        writeln!(s, "BEGIN MACRO\n\tNAME={name}")?;
        for (k, v) in params {
            writeln!(s, "\tPARAM,NAME={k},VALUE={v}")?;
        }
        s.push_str("END MACRO\n\n");
    }
    s.write_str("BEGIN VB\n\tVBLINE=\"\"\nEND VB\n")
}

const CIX_TAIL: &str = "DX=0 DY=0 R=0 A=0 DA=0 NRP=0 ISO=\"\" OPT=YES AZ=0 AR=0 AP=NO CKA=azrNO XRC=0 YRC=0 ARP=0 LRP=0 ER=YES MD=NO COW=NO A21=0 TOS=NO VTR=0 S21=-1 ID=\"\" AZS=0 MAC=\"\" TNM=\"\" TTP=0 TCL=0 RSP=0 IOS=0 WSP=0 SPI=\"\" DDS=0 DSP=0 BFC=NO SHP=0 EA21=NO CEN=\"\" AGG=\"\" LAY= PRS=NO ETB=NO KDT=NO";

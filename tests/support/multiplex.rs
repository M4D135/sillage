use anyhow::Result;
use mpeg2ts::ts::*;
use std::fs;
pub const TS: &str = "tests/segments/multi.ts";
// Utiliser les paquets intacts pour le décodage de référence puis recalculer
// les seules tables changées, CRC compris. Les bornes suivent les GOP.
pub fn mux(change: &str) -> Result<Vec<u8>> {
    let original = fs::read(TS)?;
    let mut bytes = original.clone();
    let mut reader = TsPacketReader::new(&original[..]);
    let mut pictures = 0;
    for t in bytes.chunks_exact_mut(188) {
        let mut p = reader.read_ts_packet()?.unwrap();
        let pid = p.header.pid.as_u16();
        if pid == 256 && matches!(p.payload, Some(TsPayload::PesStart(_))) {
            pictures += 1;
        }
        let phase = match pictures {
            0..25 => 0,
            25..75 => 1,
            75..95 if matches!(change, "add" | "fallback") => 1,
            _ => 2,
        };
        match &mut p.payload {
            Some(TsPayload::Pat(pat)) if change.starts_with("pat") => {
                pat.version_number = VersionNumber::from_u8(if change == "pat_bad" {
                    0
                } else if phase == 0 {
                    31
                } else {
                    phase - 1
                })?;
                if change == "pat_switch" {
                    if phase > 0 {
                        pat.table.retain(|e| e.program_num == 202);
                    }
                } else if phase == 1 {
                    pat.table.retain(|e| e.program_num == 101);
                    pat.table[0].program_map_pid = Pid::new(4100)?;
                }
            }
            Some(TsPayload::Pmt(pmt)) if pmt.program_num == 101 => {
                if change.starts_with("pat") {
                    if phase == 1 && change != "pat_switch" {
                        p.header.pid = Pid::new(4100)?;
                    }
                } else {
                    pmt.version_number = VersionNumber::from_u8(phase)?;
                    if change == "fallback" {
                        let mut b = pmt.es_info[1].clone();
                        b.elementary_pid = Pid::new(259)?;
                        if phase == 1 {
                            pmt.es_info.truncate(1);
                        }
                        pmt.es_info.push(b);
                    } else if change == "late" {
                        if phase == 0 {
                            pmt.es_info.truncate(1);
                        }
                    } else if phase == 1 {
                        if change == "add" {
                            let mut a = pmt.es_info[1].clone();
                            a.elementary_pid = Pid::new(259)?;
                            pmt.es_info.push(a);
                        } else {
                            pmt.es_info.truncate(1);
                        }
                    }
                }
            }
            _ => continue,
        }
        TsPacketWriter::new(t).write_ts_packet(&p)?;
    }
    Ok(bytes)
}

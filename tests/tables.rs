//! Constructions indépendantes du lecteur de tables, sans média distant.
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{fs, process::Command};
#[path = "support/timestamps.rs"]
mod timestamps;
use timestamps::shift_transport;

const MULTI: &[u8] = include_bytes!("segments/multi.ts");
const PAT: &[u8] = include_bytes!("segments/pat_switch.ts");
const RAMP: &[u8] = include_bytes!("segments/rampe-switch.ts");

fn check(data: &[u8], options: &[&str]) -> Result<Value> {
    let d = tempfile::tempdir()?;
    let path = d.path().join("mire.ts");
    fs::write(&path, data)?;
    let result = Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .arg("check")
        .arg(path)
        .args(options)
        .output()?;
    let err = String::from_utf8_lossy(&result.stderr);
    assert!(
        matches!(result.status.code(), Some(0 | 1)) && !err.contains("panicked"),
        "{err}"
    );
    ensure!(result.status.success(), "{err}");
    Ok(serde_json::from_slice(&result.stdout)?)
}

fn same(a: &Value, b: &Value) {
    assert_eq!(a["video"], b["video"]);
    assert_eq!(a["audio"], b["audio"]);
}

fn pid(p: &[u8]) -> u16 {
    u16::from_be_bytes([p[1] & 31, p[2]])
}

fn section(id: u16, v: u8, n: u8, last: u8, body: &[u8]) -> Vec<u8> {
    let len = body.len() + 9;
    let mut s = vec![
        if id == 1 { 0 } else { 2 },
        0xb0 | (len >> 8) as u8,
        len as u8,
        (id >> 8) as u8,
        id as u8,
        0xc0 | v,
        n,
        last,
    ];
    s.extend(body);
    let mut crc = u32::MAX;
    for &byte in &s {
        for bit in (0..8).rev() {
            let diff = (crc >> 31) ^ (u32::from(byte >> bit) & 1);
            crc = (crc << 1) ^ (diff * 0x04c11db7);
        }
    }
    s.extend(crc.to_be_bytes());
    s
}
const A: &[u8] = &[0, 101, 0xf0, 0];
const B: &[u8] = &[0, 202, 0xf0, 1];
const VIDEO: &[u8] = &[0xe1, 0, 0xf0, 0, 0x1b, 0xe1, 0, 0xf0, 0];
const AUDIO: &[u8] = &[0xe1, 0, 0xf0, 0, 15, 0xe1, 1, 0xf0, 0];

fn pkt(pid: u16, cc: u8, pointer: Option<u8>, bytes: &[u8]) -> [u8; 188] {
    let mut b = [255; 188];
    let len = bytes.len() + usize::from(pointer.is_some());
    let off = 188 - len;
    assert!(off >= 4);
    b[0] = 0x47;
    b[1] = (pid >> 8) as u8 | if pointer.is_some() { 64 } else { 0 };
    b[2] = pid as u8;
    b[3] = (cc & 15) | if off == 4 { 16 } else { 48 };
    if off > 4 {
        b[4] = (off - 5) as u8;
        if off > 5 {
            b[5] = 0;
        }
    }
    if let Some(n) = pointer {
        b[off] = n;
    }
    b[188 - bytes.len()..].copy_from_slice(bytes);
    b
}

fn inject(first: Vec<[u8; 188]>, replace: u16) -> Vec<u8> {
    let mut raw = vec![];
    let mut table = Some(first);
    for p in MULTI.chunks_exact(188) {
        if pid(p) == replace {
            if let Some(packets) = table.take() {
                raw.extend(packets.into_iter().flatten());
            }
        } else {
            raw.extend(p);
        }
    }
    raw
}

#[test]
fn shuffled_pat_repeated_part_and_pointer_tail_choose_section_zero() -> Result<()> {
    let x = section(1, 63, 0, 1, A);
    let y = section(1, 63, 1, 1, B);
    for i in [1, 2, 3, 7, 15] {
        let mut tail = y[i..].to_vec();
        tail.extend(&x);
        let raw = inject(
            vec![
                pkt(0, 14, Some(0), &y),
                pkt(0, 15, Some(0), &y[..i]),
                pkt(0, 0, Some((y.len() - i) as u8), &tail),
            ],
            0,
        );
        let r = check(&raw, &[])?;
        same(&r, &check(MULTI, &[])?);
        assert_eq!(r["transport"][0]["program"], 101);
        assert_eq!(r["transport"][0]["psi"]["multi_pat"], 1);
        assert_eq!(r["transport"][0]["psi"]["repeated"], 1);
        same(
            &check(&raw, &["--program", "202"])?,
            &check(MULTI, &["--program", "202"])?,
        );
    }
    Ok(())
}

#[test]
fn one_large_pmt_across_three_packets() -> Result<()> {
    let mut body = vec![0xe1, 0, 0xf1, 0x90];
    for _ in 0..2 {
        body.extend([0x80, 198]);
        body.extend([0x35; 198]);
    }
    body.extend(&VIDEO[4..]);
    body.extend(&AUDIO[4..]);
    let bytes = section(101, 1, 0, 0, &body);
    let raw = inject(
        vec![
            pkt(4096, 0, Some(0), &bytes[..183]),
            pkt(4096, 1, None, &bytes[183..367]),
            pkt(4096, 2, None, &bytes[367..]),
        ],
        4096,
    );
    let r = check(&raw, &[])?;
    same(&r, &check(MULTI, &[])?);
    assert_eq!(r["transport"][0]["psi"]["multi_pmt"], 0);
    Ok(())
}

#[test]
fn pmt_numbered_extension_in_one_payload_and_future_ignored() -> Result<()> {
    let mut parts = section(101, 2, 0, 0, AUDIO);
    parts.extend(section(101, 1, 1, 1, AUDIO));
    parts.extend(section(101, 1, 0, 1, VIDEO));
    let raw = inject(vec![pkt(4096, 0, Some(0), &parts)], 4096);
    let r = check(&raw, &[])?;
    same(&r, &check(MULTI, &[])?);
    let psi = &r["transport"][0]["psi"];
    assert_eq!(psi["multi_pmt"], 1);
    assert_eq!(psi["future"], 1);
    Ok(())
}

#[test]
fn pmt_refuses_inconsistent_clock_duplicates_and_partial_startup() {
    let first = section(101, 1, 0, 1, VIDEO);
    let mut bad = AUDIO.to_vec();
    bad[1] = 1;
    for next in [
        section(101, 1, 1, 1, &bad),
        section(101, 1, 1, 1, VIDEO),
        section(101, 1, 0, 1, AUDIO),
        section(101, 1, 1, 2, AUDIO),
        section(101, 3, 1, 1, AUDIO),
        vec![],
    ] {
        let raw = inject(
            vec![pkt(4096, 0, Some(0), &[first.clone(), next].concat())],
            4096,
        );
        assert!(check(&raw, &[]).is_err());
    }
}

#[test]
fn interleaved_versions_atomic_activation_and_incomplete_final_pat() -> Result<()> {
    let full = [A, B].concat();
    let mut packets = vec![];
    for (i, s) in [
        section(1, 63, 0, 0, &full),
        section(1, 1, 1, 1, B),
        section(1, 63, 0, 0, &full),
        section(1, 1, 0, 1, A),
        section(1, 3, 0, 1, B),
    ]
    .iter()
    .enumerate()
    {
        packets.push(pkt(0, i as u8, Some(0), s));
    }
    let raw = inject(packets, 0);
    let r = check(&raw, &[])?;
    same(&r, &check(MULTI, &[])?);
    let t = &r["transport"][0];
    assert_eq!(t["pat_changes"], 1);
    assert_eq!(t["pat_version"], 0);
    assert_eq!(t["psi"]["pending"], 1);
    assert_eq!(t["program_switches"], 0);
    Ok(())
}

#[test]
fn crc_bounds_and_cc_loss_recover_only_at_valid_repeat() -> Result<()> {
    let x = section(1, 1, 0, 1, A);
    let y = section(1, 1, 1, 1, B);
    let mut bad = x.clone();
    bad[9] ^= 1;
    let valid = [x.clone(), y.clone()].concat();
    for broken in [
        pkt(0, 0, Some(0), &bad),
        pkt(0, 0, Some(200), &x),
        pkt(0, 0, Some(0), &[0, 0xbf, 0xff]),
    ] {
        let raw = inject(vec![broken, pkt(0, 1, Some(0), &valid)], 0);
        assert!(check(&raw, &[]).is_err());
        let r = check(&raw, &["--recover"])?;
        same(&r, &check(MULTI, &[])?);
        assert_eq!(r["transport"][0]["psi"]["errors"], 1);
    }
    let repeated = pkt(0, 2, Some(0), &y);
    let raw = inject(
        vec![
            pkt(0, 0, Some(0), &x[..4]),
            repeated,
            repeated,
            pkt(0, 3, Some(0), &x),
        ],
        0,
    );
    assert!(check(&raw, &[]).is_err());
    let r = check(&raw, &["--recover"])?;
    same(&r, &check(MULTI, &[])?);
    let t = &r["transport"][0];
    assert_eq!(t["continuity_gaps"], 1);
    assert_eq!(t["duplicates"], 1);
    Ok(())
}

#[test]
fn ramp_switch_uses_correct_pixels_pts_and_seeks() -> Result<()> {
    let media = vibe_lib_core::Media::new(std::path::Path::new("tests/segments/rampe-switch.ts"), None)?;
    for start in [0, 1_021_334, 1_101_334, 1_102_000, 2_640_000, 935_000] {
        let mut count = 0;
        media
            .select(symphonia::core::formats::TrackType::Video, None, start)?
            .unwrap()
            .video(|frame| {
                let pts = frame.pts + start;
                let index = (pts - 21334) / 40000;
                assert_eq!(pts, 21334 + index * 40000);
                let gray = if index >= 27 {
                    ((298 * (70 + index - 16) + 128) >> 8) as u32
                } else if index == 10 {
                    255
                } else {
                    0
                };
                assert!(
                    frame.pixels.iter().all(|&p| p == gray * 0x010101),
                    "image {index}, départ {start}"
                );
                count += 1;
                Ok(true)
            })?;
        assert_eq!(
            count,
            (0..100).filter(|i| 21334 + i * 40000 >= start).count()
        );
    }
    Ok(())
}

#[test]
fn independent_program_clocks_with_wrap_and_jitter_keep_pcm_and_rgb() -> Result<()> {
    let reference = check(RAMP, &[])?;
    for delta in [90_000 * 41, (1 << 33) - 180_000] {
        let mut raw = RAMP.to_vec();
        let mut n = 0;
        for p in raw
            .chunks_exact_mut(188)
            .filter(|p| matches!(pid(p), 258 | 259))
        {
            shift_transport(p, delta);
            if p[3] & 32 != 0 && p[4] >= 7 && p[5] & 16 != 0 {
                // Bouger seulement la PCR après le premier point commun.
                if n > 0 {
                    let mut field = [0; 8];
                    field[2..].copy_from_slice(&p[6..12]);
                    let bits = u64::from_be_bytes(field);
                    let base = ((bits >> 15) + (1 << 33) + if n % 2 == 0 { 1350 } else { 0 }
                        - if n % 2 == 1 { 1350 } else { 0 })
                        % (1 << 33);
                    p[6..12].copy_from_slice(&((base << 15) | (bits & 32767)).to_be_bytes()[2..]);
                }
                n += 1;
            }
        }
        let r = check(&raw, &[])?;
        same(&r, &reference);
        let t = &r["transport"][0];
        assert_eq!(t["standby"]["pcr_handoffs"], 1);
        assert_eq!(
            t["standby"]["pcr_shift_us"],
            if delta == 90_000 * 41 {
                41_000_000
            } else {
                -2_000_000
            }
        );
        assert_eq!(t["wraps"], u8::from(delta > 90_000 * 41));
        assert_eq!(t["discarded_pes"], 0);
    }
    Ok(())
}

#[test]
fn damaged_spare_waits_for_real_key_instead_of_filling_hole() -> Result<()> {
    let mut raw = PAT.to_vec();
    let p = &mut raw[93 * 188..94 * 188];
    assert_eq!(pid(p), 258);
    p[1] |= 128;
    let r = check(&raw, &[])?;
    assert_eq!(r["video"]["frames"], 75);
    assert_eq!(r["transport"][0]["standby"]["losses"], 1);
    // Le premier PES RASL antérieur au seuil reste aussi inutilisable.
    assert_eq!(r["transport"][0]["discarded_pes"], 26);
    assert_eq!(r["audio"], check(PAT, &[])?["audio"]);
    Ok(())
}

#[test]
fn dedicated_pcr_only_packets_and_fractional_ticks_keep_sync() -> Result<()> {
    let mut body = [VIDEO, &AUDIO[4..]].concat();
    body[1] = 44; // 300, distinct des PID audio et vidéo
    let table = section(101, 1, 0, 0, &body);
    let mut data = vec![];
    for p in inject(vec![pkt(4096, 0, Some(0), &table)], 4096).chunks_exact(188) {
        if pid(p) == 256 && p[3] & 32 != 0 && p[4] >= 7 && p[5] & 16 != 0 {
            let mut timing = [255; 188];
            timing[..6].copy_from_slice(&[0x47, 1, 44, 32, 183, 16]);
            timing[6..12].copy_from_slice(&p[6..12]);
            timing[11] = 54;
            data.extend(timing);
            let mut stripped = p.to_vec();
            stripped[5] &= !16;
            data.extend(stripped);
        } else {
            data.extend(p);
        }
    }
    let r = check(&data, &[])?;
    same(&r, &check(MULTI, &[])?);
    let t = &r["transport"][0];
    assert_eq!(t["pcr_pid"], 300);
    assert_eq!(t["max_gap_us"], 80_000);
    assert_eq!(t["continuity_gaps"], 0);
    Ok(())
}

#[test]
fn live_multisection_pat_waits_for_last_part_before_switching() -> Result<()> {
    // Maintenir la première table pendant la réception de la version 0.
    let mut raw = vec![];
    let mut cc = 0;
    for (n, p) in PAT.chunks_exact(188).enumerate() {
        if pid(p) != 0 {
            raw.extend(p);
            continue;
        }
        let s = if n + 1 < 91 {
            section(1, 63, 0, 0, &[A, B].concat())
        } else if n + 1 == 91 {
            section(1, 1, 1, 1, B)
        } else if n + 1 == 97 {
            section(1, 1, 0, 1, &[0, 0, 0xe0, 16])
        } else {
            continue;
        };
        raw.extend(pkt(0, cc, Some(0), &s));
        cc += 1;
    }
    let r = check(&raw, &[])?;
    same(&r, &check(PAT, &[])?);
    let t = &r["transport"][0];
    assert_eq!(t["table_events"][0]["packet"], 97);
    assert_eq!(t["psi"]["multi_pat"], 1);
    assert_eq!(t["standby"]["pes"], 2);
    Ok(())
}

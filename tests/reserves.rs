use anyhow::{Result, ensure};
use serde_json::Value;
use vibe_lib_core::Media;
use std::{fs, path::Path, process::Command};
use symphonia::core::formats::TrackType::Video;
const FOUR: &[u8] = include_bytes!("segments/quatre.ts");
const MULTI: &[u8] = include_bytes!("segments/multi.ts");
const AVC: &[u8] = include_bytes!("flux/avc.ts");
const RAMP: &[u8] = include_bytes!("segments/rampe.ts");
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

#[test]
fn three_successive_handoffs_keep_video_audio_and_each_clock() -> Result<()> {
    let r = check(FOUR, &[])?;
    let base = check(RAMP, &[])?;
    let t = &r["transport"][0];
    assert_eq!(t["standby"]["programs_peak"], 3);
    assert_eq!(t["standby"]["pcr_handoffs"], 3);
    assert_eq!(t["standby"]["losses"], 0);
    assert_eq!(t["discarded_pes"], 0);
    assert_eq!(r["video"]["frames"], 100);
    assert_eq!(r["video"]["pts_crc32"], base["video"]["pts_crc32"]);
    assert_eq!(r["audio"], base["audio"]);
    for (i, p) in [404, 303, 202].iter().enumerate() {
        let h = &t["standby"]["handoffs"][i];
        assert_eq!(h["program"], *p);
        assert_eq!(h["random_access"], true);
        assert_eq!(h["pcr_ready"], true);
    }
    let media = Media::new(Path::new("tests/segments/quatre.ts"), None)?;
    for start in [0, 1_150_000, 2_100_000, 3_100_000] {
        let mut count = 0;
        media.select(Video, None, start)?.unwrap().video(|frame| {
            let pts = frame.pts + start;
            let index = (pts - 21334) / 40000;
            let gray = if (27..53).contains(&index) || index >= 77 {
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
fn pinned_program_has_no_pool_and_tenth_program_is_explicitly_selectable() -> Result<()> {
    let ten = include_bytes!("segments/dix.ts");
    let r = check(ten, &[])?;
    let s = &r["transport"][0]["standby"];
    assert_eq!(s["programs_peak"], 8);
    assert_eq!(s["overflow"], 1);
    assert!(s["payload_peak"].as_u64().unwrap() <= 16 * 1024 * 1024);
    let pinned = check(ten, &["--program", "1010"])?;
    assert_eq!(pinned["transport"][0]["standby"]["programs_peak"], 0);
    same(&pinned, &check(RAMP, &["--program", "202"])?);
    Ok(())
}

#[test]
fn damaged_third_neighbour_does_not_destroy_other_reserves() -> Result<()> {
    let mut broken = FOUR.to_vec();
    broken[191 * 188 + 1] |= 128;
    let r = check(&broken, &["--recover"])?;
    let t = &r["transport"][0];
    assert_eq!(t["standby"]["losses"], 1);
    assert_eq!(t["standby"]["handoffs"][0]["random_access"], false);
    assert_eq!(t["standby"]["handoffs"][1]["random_access"], true);
    assert_eq!(t["standby"]["handoffs"][2]["random_access"], true);
    assert_eq!(r["audio"], check(FOUR, &[])?["audio"]);
    assert!(r["video"]["frames"].as_u64().unwrap() < 100);
    Ok(())
}

#[test]
fn clean_copy_after_corrupted_irap_restores_all_pictures() -> Result<()> {
    let missing = include_bytes!("segments/acces-perdu.ts");
    let duplicate = include_bytes!("segments/acces-double.ts");
    let expected = check(MULTI, &[])?;
    let no_repair = check(missing, &["--recover"])?;
    assert_eq!(no_repair["video"]["frames"], 75);
    let tr = &no_repair["transport"][0]["recovery"];
    assert_eq!(tr["lost_access"], 1);
    assert_eq!(tr["max_wait_us"], 1_040_000);
    let clean = check(duplicate, &["--recover"])?;
    same(&clean, &expected);
    assert_eq!(clean["transport"][0]["recovery"]["repaired_packets"], 1);
    assert_eq!(clean["transport"][0]["discarded_pes"], 0);
    Ok(())
}

#[test]
fn active_rap_clean_first_or_last_and_different_pts_is_not_a_copy() -> Result<()> {
    let expected = check(AVC, &[])?;
    for i in [3, 4, 56, 107, 158] {
        let at = i * 188;
        let mut damaged = AVC[at..at + 188].to_vec();
        damaged[1] |= 128;
        damaged[187] ^= 0x5a;
        for pos in [at, at + 188] {
            let mut raw = AVC.to_vec();
            raw.splice(pos..pos, damaged.clone());
            assert!(check(&raw, &[]).is_err());
            let r = check(&raw, &["--recover"])?;
            same(&r, &expected);
            assert_eq!(r["transport"][0]["recovery"]["repaired_packets"], 1);
        }
    }
    let mut raw = AVC.to_vec();
    let at = 56 * 188;
    let mut alien = AVC[107 * 188..108 * 188].to_vec();
    alien[3] = raw[at + 3];
    raw[at + 1] |= 128;
    raw.splice(at + 188..at + 188, alien);
    if let Ok(result) = check(&raw, &["--recover"]) {
        assert_eq!(result["transport"][0]["recovery"]["repaired_packets"], 0);
    }
    Ok(())
}

#[test]
fn adjacent_swapped_packets_recover_but_never_search_beyond_a_pat() -> Result<()> {
    let mut raw = AVC.to_vec();
    for n in 0..188 {
        raw.swap(4 * 188 + n, 5 * 188 + n);
    }
    let fixed = check(&raw, &["--recover"])?;
    same(&fixed, &check(AVC, &[])?);
    assert_eq!(fixed["transport"][0]["recovery"]["reordered_packets"], 1);
    let mut raw = AVC.to_vec();
    raw[56 * 188 + 1] |= 128;
    let pat = AVC
        .chunks_exact(188)
        .find(|p| p[1] & 31 == 0 && p[2] == 0)
        .unwrap();
    raw.splice(
        57 * 188..57 * 188,
        pat.iter().chain(&AVC[56 * 188..57 * 188]).copied(),
    );
    let r = check(&raw, &["--recover"])?;
    assert_eq!(r["transport"][0]["recovery"]["repaired_packets"], 0);
    Ok(())
}

#[test]
fn missing_interior_payload_discards_the_whole_damaged_access_unit() -> Result<()> {
    let mut raw = AVC.to_vec();
    raw.drain(5 * 188..6 * 188);
    let r = check(&raw, &["--recover"])?;
    assert_eq!(r["video"]["frames"], 75);
    assert_eq!(r["video"]["first_us"], 1_021_334);
    assert_eq!(r["audio"], check(AVC, &[])?["audio"]);
    let t = &r["transport"][0];
    assert_eq!(t["continuity_gaps"], 1);
    assert_eq!(t["recovery"]["repaired_packets"], 0);
    Ok(())
}

#[test]
fn surviving_idr_or_cra_without_repeated_parameters_resumes_after_loss() -> Result<()> {
    for (source, loss, next, aud, config) in [
        (AVC, 57, 108, 6, 38),
        (include_bytes!("flux/hevc.ts").as_slice(), 49, 102, 7, 84),
    ] {
        let mut raw = source.to_vec();
        raw[(loss - 1) * 188 + 1] |= 128;
        let reference = check(&raw, &["--recover"])?;
        strip_config(&mut raw, next, aud, config);
        let result = check(&raw, &["--recover"])?;
        same(&result, &reference);
        assert_eq!(result["transport"][0]["recovery"]["restored_headers"], 1);
        // Sur le GOP ouvert HEVC, les images 24 et 23 sont transportées
        // après la CRA 25 perdue. Sans leur référence elles sont écartées.
        let previous = if loss == 49 { 23 } else { 25 };
        assert_eq!(result["video"]["frames"], previous + 50);
        let pts = (0..previous)
            .chain(50..100)
            .flat_map(|i| (21_334i64 + i * 40_000).to_le_bytes())
            .collect::<Vec<_>>();
        assert_eq!(
            result["video"]["pts_crc32"],
            format!("{:08x}", crc32fast::hash(&pts))
        );
    }
    Ok(())
}

#[test]
fn erased_rap_skips_dependent_pictures_and_traces_end_of_stream_loss() -> Result<()> {
    let normal = check(AVC, &[])?;
    for (index, unresolved) in [(56, false), (158, true)] {
        let mut bytes = AVC.to_vec();
        bytes.drain(index * 188..(index + 1) * 188);
        assert!(check(&bytes, &[]).is_err());
        let r = check(&bytes, &["--recover"])?;
        assert_eq!(r["audio"], normal["audio"]);
        let t = &r["transport"][0];
        assert_eq!(t["continuity_gaps"], 1);
        assert_eq!(
            t["recovery"]["unrecovered_pids"],
            if unresolved {
                serde_json::json!([256])
            } else {
                serde_json::json!([])
            }
        );
        assert_eq!(t["resumed"], u8::from(!unresolved));
        assert!(r["video"]["frames"].as_u64().unwrap() <= 75);
    }
    Ok(())
}

fn strip_config(raw: &mut [u8], packet: usize, aud: usize, config: usize) {
    let p = &mut raw[(packet - 1) * 188..packet * 188];
    let payload = 5 + usize::from(p[4]);
    let end = payload + 9 + usize::from(p[payload + 8]) + aud;
    p.copy_within(payload..end, payload + config);
    p[12..payload + config].fill(255);
    p[4] += config as u8;
}

#[test]
fn surviving_cra_without_headers_uses_only_its_own_standby_config() -> Result<()> {
    let mut switched = include_bytes!("segments/acces-perdu.ts").to_vec();
    let expected = check(&switched, &["--recover"])?;
    strip_config(&mut switched, 195, 7, 84);
    let restored = check(&switched, &["--recover"])?;
    same(&restored, &expected);
    assert_eq!(restored["transport"][0]["recovery"]["restored_headers"], 1);

    // Perte sur la réserve 202, deux autres programmes basculent avant elle.
    let mut spare = FOUR.to_vec();
    spare[364 * 188 + 1] |= 128;
    let expected = check(FOUR, &["--recover"])?;
    strip_config(&mut spare, 539, 7, 83);
    let restored = check(&spare, &["--recover"])?;
    same(&restored, &expected);
    assert_eq!(restored["transport"][0]["recovery"]["restored_headers"], 1);
    // Une coupure locale interdit le réemploi des anciens paramètres HEVC,
    // y compris ceux de l'autre programme HEVC 404.
    spare[(539 - 1) * 188 + 5] |= 128;
    let cut = check(&spare, &["--recover"])?;
    assert_eq!(cut["transport"][0]["recovery"]["restored_headers"], 0);
    assert!(cut["video"]["frames"].as_u64().unwrap() < 100);
    Ok(())
}

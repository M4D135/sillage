use anyhow::Result;
use vibe_lib_core::PcrMonitor;
use std::{fs, process::Command};

const MOD: u64 = (1 << 33) * 300;

fn sample(ticks: u64) -> [u8; 188] {
    let mut p = [255; 188];
    p[..6].copy_from_slice(&[0x47, 1, 1, 32, 183, 16]);
    let v = ticks % MOD;
    let base = v / 300;
    p[6] = (base >> 25) as u8;
    p[7] = (base >> 17) as u8;
    p[8] = (base >> 9) as u8;
    p[9] = (base >> 1) as u8;
    p[10] = (base << 7) as u8 | 0x7e | ((v % 300) >> 8) as u8;
    p[11] = (v % 300) as u8;
    p
}

#[test]
fn slope_uses_receiver_time_not_read_speed_or_dts() -> Result<()> {
    for ppm in [-100i64, 0, 25, 100] {
        let mut m = PcrMonitor::new(257)?;
        let hz = (27_000_000 + 27 * ppm) as u64;
        for i in 0..=100_000u64 {
            let rx = 9_000_000_000_000_000_000 + i * 100_000_000;
            m.push(&sample(MOD - 1_000_000 + i * hz / 10), rx)?;
            if i == 599 {
                assert!(m.corrected_elapsed_ns().is_none());
            }
        }
        let r = m.report();
        assert_eq!(r["wraps"], 1);
        assert_eq!(r["samples"], 100001);
        assert!((r["drift_ppm"].as_f64().unwrap() - ppm as f64).abs() < 0.0001);
        assert!(
            m.corrected_elapsed_ns()
                .unwrap()
                .abs_diff(10_000_000_000_000)
                < 100
        );
    }
    Ok(())
}

#[test]
fn cut_resets_fit_and_ignores_duplicate_tei_and_wrong_pid() -> Result<()> {
    let mut m = PcrMonitor::new(257)?;
    for i in 0..=601 {
        m.push(&sample(i * 2_700_000), i * 100_000_000)?;
    }
    assert!(m.corrected_elapsed_ns().is_some());
    let mut cut = sample(7000);
    cut[5] |= 128;
    m.push(&cut, 61_000_000_000)?;
    m.push(&cut, 61_000_000_000)?;
    let mut damaged = sample(9000);
    damaged[1] |= 128;
    m.push(&damaged, 61_000_000_001)?;
    let mut wrong = sample(11000);
    wrong[2] = 2;
    m.push(&wrong, 61_000_000_002)?;
    let r = m.report();
    assert_eq!(r["discontinuities"], 1);
    assert_eq!(r["duplicates"], 1);
    assert_eq!(r["damaged"], 1);
    assert_eq!(r["samples"], 1);
    assert!(r["drift_ppm"].is_null());
    assert!(r["robust_ppm"].is_null());
    assert!(m.receiver_duration(27_000_000).is_none());
    assert!(m.push(&sample(6000), 62_000_000_000).is_err());
    assert!(m.push(&sample(12000), 60_000_000_000).is_err());
    assert!(PcrMonitor::new(8191).is_err());
    Ok(())
}

#[test]
fn capture_cli_checks_one_time_per_packet_and_detects_truncation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("capture.ts");
    let times = tmp.path().join("ns.txt");
    let mut raw = vec![];
    let mut arrivals = String::new();
    for i in 0..=800 {
        raw.extend(sample(i * 2_700_270));
        arrivals += &format!("{}\n", i * 100_000_000);
    }
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
            .arg("pcr")
            .arg(&file)
            .arg("257")
            .arg(&times)
            .output()
    };
    fs::write(&file, &raw)?;
    fs::write(&times, &arrivals)?;
    let out = run()?;
    assert!(out.status.success());
    let r: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    assert!((r["drift_ppm"].as_f64().unwrap() - 100.).abs() < 1e-6);
    for invalid in [
        arrivals.lines().take(800).collect::<Vec<_>>().join("\n"),
        format!("{arrivals}9\n"),
    ] {
        fs::write(&times, &invalid)?;
        assert_eq!(run()?.status.code(), Some(1));
    }
    fs::write(&times, &arrivals)?;
    fs::write(&file, &raw[..raw.len() - 1])?;
    assert_eq!(run()?.status.code(), Some(1));
    Ok(())
}

#[test]
fn recent_window_tracks_a_change_in_rate_without_resetting_total() -> Result<()> {
    let mut m = PcrMonitor::new(257)?;
    for i in 0..=3600u64 {
        let ticks = i.min(1800) * 2_700_270 + i.saturating_sub(1800) * 2_699_730;
        m.push(&sample(ticks), i * 100_000_000)?;
    }
    let report = m.report();
    assert!(report["drift_ppm"].as_f64().unwrap().abs() < 0.001);
    assert!((report["recent_ppm"].as_f64().unwrap() + 100.).abs() < 0.001);
    assert_eq!(report["discontinuities"], 0);
    assert_eq!(report["recent_ns"], 60_000_000_000u64);
    Ok(())
}

#[test]
fn minimum_delay_per_second_rejects_growing_scheduler_jitter() -> Result<()> {
    let mut m = PcrMonitor::new(257)?;
    for i in 0..=6000u64 {
        // La moitié des paquets attend entre zéro et 12 ms de plus.
        let delay = if i % 2 == 1 { i * 2000 } else { 0 };
        m.push(&sample(i * 1_080_108), i * 40_000_000 + delay)?;
    }
    let report = m.report();
    let raw = report["drift_ppm"].as_f64().unwrap();
    let low = report["low_delay_ppm"].as_f64().unwrap();
    assert!((raw - 75.).abs() < 0.1);
    assert!((low - 100.).abs() < 0.001);
    assert!(m.low_delay_elapsed_ns().unwrap().abs_diff(240_000_000_000) < 100);
    let mut cut = sample(123);
    cut[5] |= 128;
    m.push(&cut, 250_000_000_000)?;
    assert!(m.low_delay_elapsed_ns().is_none());
    Ok(())
}

#[test]
fn median_resists_stalled_seconds_and_expires_old_measurements() -> Result<()> {
    let mut m = PcrMonitor::new(257)?;
    for i in 0..=3000u64 {
        // La file prend 120 ms de retard pendant les 20 dernières secondes.
        let delay = if i >= 2500 { 120_000_000 } else { 0 };
        m.push(&sample(i * 1_080_108), i * 40_000_000 + delay)?;
    }
    let report = m.report();
    assert!(report["low_delay_ppm"].as_f64().unwrap() < -500.);
    assert!((report["robust_ppm"].as_f64().unwrap() - 100.).abs() < 1e-6);
    for i in 1..=6100u64 {
        m.push(
            &sample(3000 * 1_080_108 + i * 1_079_892),
            (3000 + i) * 40_000_000 + 120_000_000,
        )?;
    }
    let report = m.report();
    assert!(report["robust_samples"].as_u64().unwrap() <= 241);
    assert!((report["robust_ppm"].as_f64().unwrap() + 100.).abs() < 1e-6);
    Ok(())
}

#[test]
fn envelope_uses_undelayed_anchors_before_and_after_a_long_stall() -> Result<()> {
    for ppm in [-100i64, 0, 25, 100] {
        let hz = (27_000_000 + 27 * ppm) as u64;
        let mut m = PcrMonitor::new(257)?;
        let mut last = 0;
        for i in 0..=6000u64 {
            let sec = i / 25;
            // Une livraison ponctuelle au moins toutes les 45 s au milieu
            // d'une dérive apparente de la file de 200 ppm.
            let delay = if sec % 45 < 2 { 0 } else { sec * 200_000 };
            last = last.max(i * 40_000_000 + delay);
            m.push(&sample(MOD - 25 * 27_000_000 + i * hz / 25), last)?;
        }
        let r = m.report();
        assert!((r["robust_ppm"].as_f64().unwrap() - ppm as f64).abs() > 150.);
        assert!((r["envelope_ppm"].as_f64().unwrap() - ppm as f64).abs() < 0.001);
        assert_eq!(
            m.receiver_duration(hz),
            Some(std::time::Duration::from_secs(1))
        );
    }
    Ok(())
}

#[test]
fn live_capture_replays_exactly_and_never_overwrites_a_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let ts = dir.path().join("mire.ts");
    let times = dir.path().join("arrivees.txt");
    fs::write(
        &ts,
        (0..100u64)
            .flat_map(|i| sample(i * 1_080_000))
            .collect::<Vec<_>>(),
    )?;
    let run = || -> Result<_> {
        Ok(Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
            .args(["pcr", "-", "257"])
            .arg(&times)
            .stdin(fs::File::open(&ts)?)
            .output()?)
    };
    let live = run()?;
    assert!(live.status.success());
    let saved = fs::read_to_string(&times)?;
    assert_eq!(saved.lines().count(), 100);
    assert!(!run()?.status.success());
    assert_eq!(fs::read_to_string(&times)?, saved);
    let replay = Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .arg("pcr")
        .arg(ts)
        .arg("257")
        .arg(times)
        .output()?;
    assert!(replay.status.success());
    assert_eq!(live.stdout, replay.stdout);
    Ok(())
}

#[test]
fn reference_tracks_only_new_valid_clock_packets() -> Result<()> {
    let mut m = PcrMonitor::new(257)?;
    assert_eq!(m.reference(), None);
    for i in 0..=700 {
        m.push(&sample(i * 2_700_324), i * 100_000_000)?;
    }
    let before = m.reference().unwrap();
    assert_eq!((before.0, before.1), (70_000_000_000, 0));
    assert!((before.2.unwrap() - 120.).abs() < 0.001);
    let mut other = sample(701 * 2_700_324);
    other[2] = 2;
    m.push(&other, 71_000_000_000)?;
    m.push(&sample(700 * 2_700_324), 72_000_000_000)?;
    let mut damaged = sample(730 * 2_700_324);
    damaged[1] |= 128;
    m.push(&damaged, 73_000_000_000)?;
    assert_eq!(m.reference(), Some(before));
    let mut cut = sample(0);
    cut[5] |= 128;
    m.push(&cut, 74_000_000_000)?;
    assert_eq!(m.reference(), Some((74_000_000_000, 1, None)));
    Ok(())
}

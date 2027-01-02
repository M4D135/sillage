//! Même banc en mémoire sur macOS, Linux, Windows et tvOS. Aucune entrée réseau.
#![deny(unsafe_op_in_unsafe_fn)]
use anyhow::{Context, Result, ensure};
use crc32fast::Hasher;
use serde_json::json;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use symphonia::core::formats::TrackType::{Audio, Video};
use vibe_lib_core::{Media, rgb_crc};

#[cfg(target_os = "tvos")]
#[path = "chambre/tvos.rs"]
mod tvos;

#[cfg(any(target_os = "tvos", target_os = "macos", target_os = "linux"))]
fn usage() -> Result<(f64, i64)> {
    let mut info = std::mem::MaybeUninit::uninit();
    // SAFETY: getrusage initialise la structure uniquement en cas de succès.
    let r = unsafe {
        ensure!(
            libc::getrusage(libc::RUSAGE_SELF, info.as_mut_ptr()) == 0,
            "Mesure CPU"
        );
        info.assume_init()
    };
    #[cfg(target_os = "linux")]
    let seconds = |t: libc::timeval| t.tv_sec as f64 + (t.tv_usec as f64) * 1e-6;
    #[cfg(not(target_os = "linux"))]
    let seconds = |t: libc::timeval| t.tv_sec as f64 + f64::from(t.tv_usec) * 1e-6;
    // Darwin expose des octets, Linux des Kio.
    #[cfg(target_os = "linux")]
    let peak = i64::from(r.ru_maxrss)
        .checked_mul(1024)
        .context("Pic RSS hors limites")?;
    #[cfg(not(target_os = "linux"))]
    let peak = r.ru_maxrss;
    Ok((seconds(r.ru_utime) + seconds(r.ru_stime), peak))
}

#[cfg(windows)]
fn usage() -> Result<(f64, i64)> {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    };
    let [mut start, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: pseudo-handle du processus courant, structures distinctes,
    // correctement dimensionnées et valides pendant les deux appels.
    unsafe {
        let process = GetCurrentProcess();
        if GetProcessTimes(process, &mut start, &mut exit, &mut kernel, &mut user) == 0 {
            return Err(std::io::Error::last_os_error()).context("Temps CPU");
        }
        let size = memory.cb;
        if K32GetProcessMemoryInfo(process, &mut memory, size) == 0 {
            return Err(std::io::Error::last_os_error()).context("Pic mémoire");
        }
    }
    let ticks = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
    Ok((
        (ticks(kernel) as f64 + ticks(user) as f64) * 1e-7,
        memory.PeakWorkingSetSize.try_into()?,
    ))
}

#[cfg(not(any(target_os = "tvos", target_os = "macos", target_os = "linux", windows)))]
fn usage() -> Result<(f64, i64)> {
    anyhow::bail!("Mesures disponibles sur macOS, Linux, Windows et tvOS")
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux", windows)))]
#[test]
fn process_usage_is_monotone_and_in_bytes() {
    let (a, first) = usage().unwrap();
    let data = std::hint::black_box(vec![7u8; 2 * 1024 * 1024]);
    let (b, peak) = usage().unwrap();
    assert!(a >= 0.0 && b >= a);
    assert!(peak >= first && peak >= i64::try_from(data.len()).unwrap());
}

// Une seule chronologie de deux minutes, sans réinitialiser la réserve.
fn expected_frames(file: &str) -> usize {
    if file == "264-1080-long.mp4" {
        3000
    } else {
        200
    }
}

fn measure(path: &Path, mode: &str) -> Result<()> {
    ensure!(path.is_file(), "Fichier local absent");
    let request = mode;
    let check = matches!(request, "check-auto" | "check-cpu");
    let automatic = matches!(request, "auto" | "check-auto");
    let mode = match request {
        "rgba" | "auto" => "paced",
        "check-auto" | "check-cpu" => "speed",
        _ => request,
    };
    ensure!(matches!(mode, "verify" | "speed" | "paced"), "Mode inconnu");
    let file = path.file_name().context("Nom absent")?.to_string_lossy();
    let expected = expected_frames(&file);
    let mut checkpoints = Vec::new();
    let media = Media::new(path, None)?;
    let video = media.select(Video, None, 0)?.context("Vidéo absente")?;
    let hardware_available = video.hardware_available();
    let mut audio = None;
    if mode == "verify" {
        let input = media.select(Audio, None, 0)?.context("AAC absent")?;
        let (mut n, mut crc) = (0usize, Hasher::new());
        input.audio(|hz, data| {
            ensure!(hz == 48000, "Fréquence inattendue");
            for sample in data.iter().flatten() {
                crc.update(&sample.to_le_bytes());
            }
            n += data.len();
            Ok(true)
        })?;
        ensure!(n == 384000, "Piste audio incomplète");
        audio = Some(json!({"frames": n, "hz":48000, "crc32":format!("{:08x}",crc.finalize())}));
    }
    let (mut pts, mut rgb) = (Hasher::new(), Hasher::new());
    let mut count = 0usize;
    let mut first = None;
    let mut size = [0, 0];
    let mut origin = None;
    let (mut late, mut worst) = (0, 0);
    let mut latest = None;
    let mut first_late = None;
    let (mut decode_late, mut wake_late) = (0, 0);
    let mut marks = [(0.0, 0.0); 2];
    let begin = usage()?.0;
    let start = Instant::now();
    let mut consume = |f: &vibe_lib_core::Frame| -> Result<bool> {
        first.get_or_insert_with(|| start.elapsed().as_micros());
        if count == 0 {
            size = [f.width, f.height];
        }
        ensure!(
            f.pts == count as i64 * 40000
                && size == [f.width, f.height]
                && f.pixels.len() == f.width * f.height,
            "Image ou PTS incorrect à {count}"
        );
        pts.update(&f.pts.to_le_bytes());
        if mode == "verify" {
            rgb_crc(&mut rgb, &f.pixels);
        } else {
            std::hint::black_box(&f.pixels);
        }
        if mode == "paced" {
            let at = *origin.get_or_insert_with(Instant::now);
            let due = at + Duration::from_micros(f.pts as u64);
            let ready = Instant::now();
            let decoding = ready.saturating_duration_since(due).as_micros();
            decode_late = decode_late.max(decoding);
            vibe_lib_core::wait_until_presentation(due);
            let behind = due.elapsed().as_micros();
            if ready < due {
                wake_late = wake_late.max(behind);
            }
            if behind >= 40000 {
                first_late.get_or_insert(count + 1);
                late += 1;
            }
            if behind > worst {
                latest = Some(count + 1);
                worst = behind;
            }
        }
        count += 1;
        if count == 10 || count == 185 {
            marks[usize::from(count == 185)] = (usage()?.0, start.elapsed().as_secs_f64());
        }
        #[cfg(target_os = "tvos")]
        tvos::FRAMES.store(count, std::sync::atomic::Ordering::Relaxed);
        if expected > 200 && count.is_multiple_of(200) {
            checkpoints.push(json!({
                "frames": count, "late_frames": late, "max_late_us": worst,
                "cpu_s": usage()?.0 - begin, "wall_s": start.elapsed().as_secs_f64()
            }));
        }
        if count.is_multiple_of(25) {
            println!("PROGRESS {file} {mode} {count}/{expected}");
            std::io::stdout().flush()?;
        }
        Ok(true)
    };
    let mut hardware_frames = 0usize;
    let mut fingerprints = Vec::new();
    if request == "rgba" || automatic || check {
        let mut video = video;
        video.hardware = automatic;
        video.strict = true;
        // Même chemin que le lecteur TV, sans écran ni file de l'application.
        let mut pixels = Vec::new();
        video.pictures(|picture| {
            let (width, height) = (picture.width(), picture.height());
            pixels.resize(width.checked_mul(height).context("Dimensions")?, 0);
            picture.write_rgba(&mut pixels)?;
            hardware_frames += usize::from(picture.from_hardware());
            if check {
                // Contrôle séparé des chronos. Couvrir les quatre octets de
                // chaque pixel et chaque image, dans l’ordre des PTS.
                let mut hash = Hasher::new();
                #[cfg(target_arch = "aarch64")]
                hash.update(bytemuck::cast_slice(&pixels));
                #[cfg(not(target_arch = "aarch64"))]
                for pixel in &pixels {
                    hash.update(&pixel.to_ne_bytes());
                }
                fingerprints.push(hash.finalize());
            }
            let frame = vibe_lib_core::Frame {
                pts: picture.pts,
                width,
                height,
                pixels: std::mem::take(&mut pixels),
            };
            drop(picture);
            let keep = consume(&frame)?;
            pixels = frame.pixels;
            Ok(keep)
        })?;
    } else {
        video.video_ref(&mut consume)?;
    }
    let seconds = start.elapsed().as_secs_f64();
    let (end, peak) = usage()?;
    ensure!(count == expected, "{count} images reçues sur {expected}");
    let mut result = json!({
        "player":"Sillage", "cpu_10_185_s":marks[1].0-marks[0].0, "fps_10_185":175.0/(marks[1].1-marks[0].1),
        "worst_frame":latest, "first_late_frame":first_late,
        "max_ready_late_us":(mode=="paced").then_some(decode_late),
        "max_wake_late_us":(mode=="paced").then_some(wake_late),
        "late_frames":(mode=="paced").then_some(late),"max_late_us":(mode=="paced").then_some(worst),
        "media":file, "mode":request, "hardware_frames":hardware_frames,
        "hardware_available":hardware_available, "platform":std::env::consts::OS,
        "size":size,"frames":count, "first_us":first, "wall_s":seconds,
        "cpu_s":end-begin, "fps":count as f64/seconds, "rss_bytes":peak,
        "pts_crc32":format!("{:08x}",pts.finalize()),
        "rgb_crc32":(mode=="verify").then(||format!("{:08x}",rgb.finalize())), "audio":audio
    });
    #[cfg(target_os = "tvos")]
    if mode == "paced" {
        result["interactive_qos"] = tvos::INTERACTIVE
            .load(std::sync::atomic::Ordering::Relaxed)
            .into();
    }
    if check {
        result["rgba_crc32"] = fingerprints.into();
    }
    if !checkpoints.is_empty() {
        result["checkpoints"] = checkpoints.into();
    }
    println!("SILLAGE {result}");
    std::io::stdout().flush()?;
    Ok(())
}

#[cfg(not(target_os = "tvos"))]
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().context("MP4 attendu")?;
    measure(
        Path::new(&path),
        &args
            .next()
            .context("verify, speed, paced, rgba, auto, check-auto ou check-cpu")?,
    )
}

#[cfg(target_os = "tvos")]
fn main() {
    tvos::start();
}

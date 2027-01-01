#![forbid(unsafe_code)]
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
mod direct;
#[cfg(feature = "desktop")]
mod window;

use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use vibe_lib_core::{Input, Media, micros, open, rgb_crc};
use std::io::{BufWriter, Write};
use std::path::Path;
use symphonia::core::formats::TrackType::{Audio, Video};
use tempfile::NamedTempFile;

const HELP: &str = "Vibe Lib · lecteur multimédia expérimental
  vibe-lib direct - PID [--mute|--banc-local] Lecture TS cadencée par la PCR\n  vibe-lib pcr TS PID ARRIVÉES_NS            Dérive sur capture horodatée
  vibe-lib pcr - PID [SORTIE_NS]             Direct TS, enregistrement des temps facultatif
  vibe-lib probe MÉDIA                         Conteneur et pistes
  vibe-lib check MÉDIA                         Décodage complet et mesures JSON
  vibe-lib FICHIER [--mute]                  Lecture directe d’un fichier local
  vibe-lib play MÉDIA [--mute]                 Lecture locale, HLS ou DASH
  vibe-lib wav MÉDIA SORTIE.wav               Export stéréo PCM 16 bits
  vibe-lib ppm MÉDIA SORTIE.ppm [TEMPS_MS]    Première image à partir du temps demandé
  --program NUM choisit un programme MPEG-TS par numéro de PAT.
  --recover reprend après une perte TS ou un segment HLS/DASH indisponible.
  --audio ID et --video ID sélectionnent les pistes.
  --audio-lang LANG choisit une piste HLS par nom ou langue.\n  --sub-lang LANG affiche les sous-titres HLS, DASH ou fMP4 (code à trois lettres pour les pistes intégrées).\n  --srt FICHIER.srt et --gray activent les sous-titres ou le gris.
  --start-ms N se place à N ms pour play, check ou wav.
  --live suit une liste HLS ou un MPD dynamique dans play.
  --max-kbps N plafonne le débit annoncé des variantes HLS et DASH.
  ← et → déplacent de 5 s, Maj de 30 s. Début ou 0 revient au début.
  B piste audio HLS, V sous-titres HLS ou arrêt. Maj inverse le sens en vidéo à la demande.
  P programme suivant, Maj+P programme précédent en MPEG-TS.
  Touches 1 à 9 pour 10 à 90 % si la durée est connue.
  Espace pause/reprise, M sourdine, Échap quitter la fenêtre.
  Les exports refusent d’écraser un fichier existant.";

// Le glisser-déposer sur l’exécutable fournit un chemin sans commande.
// Conserver les chemins natifs, notamment les noms non UTF-8 sous Linux.
fn fichier_direct(arg: &std::ffi::OsStr) -> bool {
    cfg!(feature = "desktop")
        && !matches!(
            arg.to_str(),
            Some("play" | "direct" | "pcr" | "probe" | "check" | "wav" | "ppm")
        )
        && Path::new(arg).is_file()
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let Some(command) = args.next() else {
        println!("{HELP}");
        return Ok(());
    };
    if command == "--version" || command == "-V" {
        println!(
            "Vibe Lib {} · {} {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        return Ok(());
    }
    if command == "--help" || command == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let (command, file) = if fichier_direct(&command) {
        (std::ffi::OsString::from("play"), command)
    } else {
        (command, args.next().context(HELP)?)
    };
    let path = Path::new(&file);
    #[cfg(feature = "desktop")]
    if command == "direct" {
        ensure!(path == Path::new("-"), "Entrée standard attendue avec -");
        let pid = args.next().context(HELP)?;
        let pid = pid.to_str().context("PID incorrect")?.parse()?;
        let (mute, bench) = match args
            .next()
            .as_deref()
            .map(|arg| arg.to_str().context(HELP))
            .transpose()?
        {
            Some("--banc-local") => (true, true),
            Some("--mute") => (true, false),
            None => (false, false),
            _ => anyhow::bail!(HELP),
        };
        ensure!(args.next().is_none(), "{HELP}");
        return direct::run(pid, mute, bench);
    }
    if command == "pcr" {
        let pid = args.next().context(HELP)?;
        let pid = pid.to_str().context("PID incorrect")?.parse()?;
        let timing = args.next();
        ensure!(args.next().is_none(), "{HELP}");
        return monitor(path, pid, timing.as_deref().map(Path::new));
    }
    let mut audio_id = None;
    let mut video_id = None;
    let mut start = 0i64;
    let mut max_bps = None;
    let mut mute = false;
    let mut gray = false;
    let mut live = false;
    let mut program = None;
    let mut recover = false;
    let mut srt = None;
    let (mut audio_lang, mut sub_lang) = (None, None);
    let mut rest = vec![];
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--audio" | "--video") => {
                let id = args.next().context("Identifiant de piste manquant")?;
                let id = id
                    .to_str()
                    .context("Identifiant non numérique")?
                    .parse::<u32>()?;
                if arg == "--audio" {
                    audio_id = Some(id);
                } else {
                    video_id = Some(id);
                }
            }
            Some("--start-ms" | "--max-kbps") => {
                let n = args.next().context("Valeur manquante")?;
                let value = n.to_str().context("Nombre invalide")?.parse::<u32>()?;
                if arg == "--start-ms" {
                    ensure!(
                        command == "play" || command == "check" || command == "wav",
                        "Position incompatible avec cette commande"
                    );
                    start = i64::from(value) * 1000;
                } else {
                    ensure!(value > 0, "Débit invalide");
                    max_bps = Some(u64::from(value) * 1000);
                }
            }
            Some("--program") => {
                program = Some(
                    args.next()
                        .context("Programme manquant")?
                        .to_string_lossy()
                        .parse::<u16>()?,
                )
            }
            Some("--recover") => recover = true,
            Some("--mute") => mute = true,
            Some("--live") => live = true,
            Some("--gray") => gray = true,
            Some("--audio-lang" | "--sub-lang") => {
                let value = args
                    .next()
                    .context("Langue manquante")?
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("Langue invalide"))?;
                ensure!(!value.is_empty(), "Langue vide");
                if arg == "--audio-lang" {
                    audio_lang = Some(value)
                } else {
                    sub_lang = Some(value)
                }
            }
            Some("--srt") => srt = Some(args.next().context("Chemin SRT manquant")?),
            Some(s) if s.starts_with("--") => bail!("Option inconnue {s}"),
            _ => rest.push(arg),
        }
    }
    ensure!(!mute || command == "play", "--mute ne s’applique qu’à play");
    ensure!(
        command == "wav" || command == "ppm" || rest.is_empty(),
        "{HELP}"
    );
    ensure!(
        matches!(
            command.to_str(),
            Some("probe" | "play" | "check" | "wav" | "ppm")
        ),
        "{HELP}"
    );
    ensure!(
        sub_lang.is_none() || srt.is_none() && command != "wav",
        "Sous-titres incompatibles avec --srt ou wav"
    );
    let mut session =
        Media::open_tracks(path, max_bps, audio_lang.as_deref(), sub_lang.as_deref())?
            .with_transport(program, recover)?;
    if live {
        ensure!(command == "play", "Le direct requiert play");
        session.follow_live()?;
    }
    if command == "probe" {
        if session.is_transport() {
            println!(
                "{}",
                serde_json::to_string_pretty(&session.probe_transport()?)?
            );
            return Ok(());
        }
        let media = open(path)?;
        println!("{}", media.format_info().long_name);
        for t in media.tracks() {
            let name = t
                .codec_params
                .as_ref()
                .map(|p| {
                    if let Some(v) = p.video() {
                        use symphonia::core::codecs::video::well_known::*;
                        let codec = match v.codec {
                            CODEC_ID_H264 => "H.264",
                            CODEC_ID_HEVC => "HEVC",
                            _ => "autre",
                        };
                        format!(
                            "vidéo {} {}×{}",
                            codec,
                            v.width.unwrap_or(0),
                            v.height.unwrap_or(0)
                        )
                    } else if let Some(a) = p.audio() {
                        let codec = symphonia::default::get_codecs()
                            .get_audio_decoder(a.codec)
                            .map_or("inconnu", |r| r.codec.info.short_name);
                        format!("audio {} {} Hz", codec, a.sample_rate.unwrap_or(0))
                    } else {
                        "autre".into()
                    }
                })
                .unwrap_or_else(|| "inconnue".into());
            println!("{}  {}  {:?}", t.id, name, t.language);
        }
        return Ok(());
    }

    let video = |session: &Media, at, video_id| -> Result<Option<Input>> {
        let mut input = session.select(Video, video_id, at)?;
        if gray || srt.is_some() {
            let v = input
                .as_mut()
                .context("Aucune piste vidéo pour les filtres")?;
            v.grayscale = gray;
            if let Some(sub) = &srt {
                ensure!(
                    std::fs::metadata(sub)?.len() <= 8 * 1024 * 1024,
                    "SRT trop volumineux"
                );
                v.subtitles = vibe_lib_core::Subtitles::parse(&std::fs::read_to_string(sub)?)?;
            }
        }
        Ok(input)
    };
    #[cfg(feature = "desktop")]
    let controls = if command == "play" {
        let [audio, subs] = session.hls_controls()?;
        [audio, subs && srt.is_none()]
    } else {
        [false; 2]
    };
    match command.to_str() {
        Some("check") => check(
            session.select(Audio, audio_id, start)?,
            video(&session, start, video_id)?,
            &session,
            start,
        ),
        #[cfg(feature = "desktop")]
        Some("play") => desktop::play(
            |at, change| {
                match change {
                    Some(desktop::Change::Program(n)) => {
                        session.change_program(n)?;
                        audio_id = None;
                        video_id = None;
                    }
                    Some(desktop::Change::Rendition {
                        subtitles,
                        backward,
                    }) => match session.cycle_hls(subtitles, backward) {
                        Ok(name) => {
                            if !subtitles {
                                audio_id = None;
                            }
                            let kind = if subtitles { "Sous-titres" } else { "Audio" };
                            eprintln!("{kind} · {:?}", name.as_deref().unwrap_or("désactivés"));
                        }
                        Err(e) => eprintln!("Piste précédente conservée. {e}"),
                    },
                    None => {}
                }
                Ok((
                    session.select(Audio, audio_id, at)?,
                    video(&session, at, video_id)?,
                ))
            },
            start,
            mute,
            controls,
        ),
        Some("wav" | "ppm") => {
            ensure!(
                !rest.is_empty() && rest.len() <= if command == "wav" { 1 } else { 2 },
                "{HELP}"
            );
            let dest = Path::new(&rest[0]);
            ensure!(!dest.try_exists()?, "Destination déjà présente");
            let mut tmp = NamedTempFile::new_in(dest.parent().context("Destination invalide")?)?;
            let mut out = BufWriter::new(tmp.as_file_mut());
            if command == "wav" {
                let mut writer = None;
                let mut sink = Some(&mut out);
                session
                    .select(Audio, audio_id, start)?
                    .context("Aucune piste audio")?
                    .audio(|rate, block| {
                        if writer.is_none() {
                            writer = Some(hound::WavWriter::new(
                                sink.take().context("Sortie indisponible")?,
                                hound::WavSpec {
                                    channels: 2,
                                    sample_rate: rate,
                                    bits_per_sample: 16,
                                    sample_format: hound::SampleFormat::Int,
                                },
                            )?);
                        }
                        let wav = writer.as_mut().context("Écriture WAV")?;
                        for sample in block.iter().flatten() {
                            wav.write_sample((sample * 32768.0).round() as i16)?;
                        }
                        Ok(true)
                    })?;
                writer.context("Audio vide")?.finalize()?;
            } else {
                let ms = rest
                    .get(1)
                    .map(|s| s.to_string_lossy().parse::<u32>())
                    .transpose()?
                    .unwrap_or(0);
                let mut written = false;
                video(&session, i64::from(ms) * 1000, video_id)?
                    .context("Aucune piste vidéo")?
                    .video(|f| {
                        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
                        for px in f.pixels {
                            out.write_all(&px.to_be_bytes()[1..])?;
                        }
                        written = true;
                        Ok(false)
                    })?;
                ensure!(written, "Temps au-delà de la dernière image");
            }
            out.flush()?;
            drop(out);
            tmp.persist_noclobber(dest)?;
            Ok(())
        }
        _ => bail!("{HELP}"),
    }
}

fn check(audio: Option<Input>, video: Option<Input>, session: &Media, start: i64) -> Result<()> {
    ensure!(audio.is_some() || video.is_some(), "Aucune piste lisible");
    let mut report = json!({"start_us":start});
    if let Some(audio) = audio {
        let mut count = 0;
        let mut hz = 0;
        let mut hash = crc32fast::Hasher::new();
        let mut impulse = None;
        let mut peak = 0f32;
        audio.audio(|rate, block| {
            hz = rate;
            for frame in block {
                for sample in frame {
                    peak = peak.max(sample.abs());
                    if peak >= 0.25 && impulse.is_none() {
                        impulse = Some(micros(count, hz));
                    }
                    hash.update(&sample.to_le_bytes());
                }
                count += 1;
            }
            Ok(true)
        })?;
        report["audio"] = json!({"frames":count, "hz":hz, "duration_us":micros(count,hz),
            "peak":peak, "first_signal_us":impulse, "crc32":format!("{:08x}",hash.finalize())});
    }
    if let Some(video) = video {
        let mut count = 0u64;
        let mut rgb = crc32fast::Hasher::new();
        let mut pts = crc32fast::Hasher::new();
        let mut first = None;
        let mut white = None;
        let mut last_flash = None;
        let mut previous_white = false;
        let mut flashes = 0u64;
        let mut last = 0;
        let mut size = (0, 0);
        video.video_ref(|f| {
            first.get_or_insert(f.pts);
            last = f.pts;
            size = (f.width, f.height);
            count += 1;
            pts.update(&f.pts.to_le_bytes());
            let bright = f.pixels.iter().all(|px| px & 0x00e0e0e0 == 0x00e0e0e0);
            if bright && !previous_white {
                white.get_or_insert(f.pts);
                last_flash = Some(f.pts);
                flashes += 1;
            }
            previous_white = bright;
            rgb_crc(&mut rgb, &f.pixels);
            Ok(true)
        })?;
        report["video"] = json!({"frames":count,"size":size,"first_us":first,"last_us":last,
            "first_white_us":white,"white_transitions":flashes,"last_white_us":last_flash, "pts_crc32":format!("{:08x}",pts.finalize()),
            "rgb_crc32":format!("{:08x}",rgb.finalize())});
    }
    if let Some(extra) = session.report()?.as_object() {
        for (k, v) in extra {
            report[k] = v.clone();
        }
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn monitor(path: &Path, pid: u16, timing: Option<&Path>) -> Result<()> {
    use std::io::{BufRead, BufReader, BufWriter, Read, Write};
    let mut meter = vibe_lib_core::PcrMonitor::new(pid)?;
    let live = path == Path::new("-");
    ensure!(
        live || timing.is_some(),
        "Fournir un horodatage de réception en ns par paquet du fichier TS, ou - PID en direct"
    );
    let mut recording = timing
        .filter(|_| live)
        .map(std::fs::File::create_new)
        .transpose()?
        .map(BufWriter::new);
    let mut times = timing
        .filter(|_| !live)
        .map(std::fs::File::open)
        .transpose()?
        .map(|f| BufReader::new(f).lines());
    let mut input: Box<dyn Read> = if live {
        Box::new(std::io::stdin().lock())
    } else {
        Box::new(BufReader::new(std::fs::File::open(path)?))
    };
    let start = std::time::Instant::now();
    let mut next = 10;
    let mut raw = [0; 188];
    while input.read(&mut raw[..1])? != 0 {
        input.read_exact(&mut raw[1..])?;
        let at = if let Some(lines) = &mut times {
            lines
                .next()
                .context("Horodatage manquant")??
                .trim()
                .parse::<u64>()?
        } else {
            u64::try_from(start.elapsed().as_nanos())?
        };
        meter.push(&raw, at)?;
        if let Some(record) = &mut recording {
            writeln!(record, "{at}")?;
        }
        if live && at / 1_000_000_000 >= next {
            eprintln!("{}", meter.report());
            next = at / 1_000_000_000 + 10;
        }
    }
    ensure!(
        times.is_none_or(|mut lines| lines.next().is_none()),
        "Horodatage en trop"
    );
    if let Some(record) = &mut recording {
        record.flush()?;
    }
    let report = meter.report();
    ensure!(
        report["samples"].as_u64().unwrap_or(0) >= 2,
        "PCR insuffisantes sur le PID choisi"
    );
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

#[test]
fn crc_rgb24_preserves_partial_blocks() {
    let pixels: Vec<u32> = (0..2063u32).map(|p| p.wrapping_mul(0x9e3779b9)).collect();
    for size in [0, 1, 1023, 1024, 1025, 2048, 2063] {
        let mut crc = crc32fast::Hasher::new();
        rgb_crc(&mut crc, &pixels[..size]);
        let mut previous = crc32fast::Hasher::new();
        for p in &pixels[..size] {
            previous.update(&p.to_be_bytes()[1..]);
        }
        assert_eq!(crc.finalize(), previous.finalize());
    }
}

#[test]
fn direct_file_preserves_commands_and_native_paths() -> Result<()> {
    for name in ["play", "check", "probe", "pcr", "direct", "ppm", "wav"] {
        assert!(!fichier_direct(name.as_ref()));
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("été au lac.mp4");
    assert!(!fichier_direct(dir.path().as_os_str()));
    assert!(!fichier_direct(path.as_os_str()));
    std::fs::write(&path, [])?;
    assert_eq!(fichier_direct(path.as_os_str()), cfg!(feature = "desktop"));
    Ok(())
}

use anyhow::Result;
use mpeg2ts::es::StreamType;
use mpeg2ts::ts::{
    Pid, ReadTsPacket, TsPacketReader, TsPacketWriter, TsPayload, VersionNumber, WriteTsPacket,
    payload::Pmt,
};
use vibe_lib_core::Input;
use std::io::{Cursor, Read};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};
use symphonia::core::formats::TrackType::{Audio, Video};

const TS: &[u8] = include_bytes!("flux/avc.ts");

// Une entrée sans Seek peut fractionner même l'en-tête d'un paquet.
struct Partial(Cursor<&'static [u8]>);
impl Read for Partial {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = buf.len().min(37);
        self.0.read(&mut buf[..len])
    }
}
#[test]
fn live_transport_without_seek_keeps_timestamps_and_pcm() -> Result<()> {
    let source = || Partial(Cursor::new(TS));
    let mut pulses = Vec::new();
    let mut n = 0;
    Input::live_ts(source(), Audio, 256)?.audio(|hz, s| {
        assert_eq!(hz, 48000);
        for f in s {
            if f[0].abs() >= 0.25 && pulses.last().is_none_or(|&prev| n - prev > 4800) {
                pulses.push(n);
            }
            n += 1;
        }
        Ok(true)
    })?;
    let mut frames = 0;
    let mut flashes = vec![];
    Input::live_ts(source(), Video, 256)?.video(|f| {
        assert_eq!(f.pts, 21334 + frames * 40000);
        if f.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
            flashes.push(f.pts);
        }
        frames += 1;
        Ok(true)
    })?;
    assert_eq!((n, frames), (193536, 100));
    assert_eq!((pulses.len(), flashes.len()), (2, 2));
    for (p, f) in pulses.iter().zip(flashes) {
        assert!((vibe_lib_core::micros(*p, 48000) - f).abs() <= 1);
    }
    Ok(())
}

#[test]
fn live_rejects_another_pcr_pid_and_incomplete_packets() {
    assert!(Input::live_ts(Cursor::new(TS), Audio, 257).is_err());
    let partial = Input::live_ts(Cursor::new(&TS[..TS.len() - 1]), Video, 256).unwrap();
    assert!(partial.video(|_| Ok(true)).is_err());
}

#[path = "support/timestamps.rs"]
mod timestamps;

/// Flux d’un programme et de ses deux pistes audio, dont la PMT est réécrite.
/// La seconde piste est décalée de cent millisecondes.
fn programme(change: impl Fn(&mut Pmt, usize)) -> Result<Vec<u8>> {
    let mut bytes = include_bytes!("segments/multi.ts").to_vec();
    let source = bytes.clone();
    let mut reader = TsPacketReader::new(&source[..]);
    let mut pictures = 0;
    for raw in bytes.chunks_exact_mut(188) {
        let mut p = reader.read_ts_packet()?.unwrap();
        pictures += usize::from(
            p.header.pid.as_u16() == 256 && matches!(p.payload, Some(TsPayload::PesStart(_))),
        );
        match &mut p.payload {
            Some(TsPayload::Pat(pat)) => pat.table.retain(|e| e.program_num == 101),
            Some(TsPayload::Pmt(pmt)) if pmt.program_num == 101 => {
                let mut other = pmt.es_info[1].clone();
                other.elementary_pid = Pid::new(259)?;
                pmt.es_info.push(other);
                change(pmt, pictures);
            }
            _ => {
                if p.header.pid.as_u16() == 259 {
                    timestamps::shift_transport(raw, 9_000);
                }
                continue;
            }
        }
        TsPacketWriter::new(raw).write_ts_packet(&p)?;
    }
    Ok(bytes)
}

fn listen(data: &[u8], choice: &Arc<AtomicU32>, switch: Option<usize>) -> Result<Vec<[f32; 2]>> {
    let mut pcm = Vec::new();
    let input = Input::direct_audio(Cursor::new(data.to_vec()), choice.clone())?;
    input.audio(|hz, block| {
        assert_eq!(hz, 48_000);
        pcm.extend_from_slice(block);
        if switch.is_some_and(|n| pcm.len() >= n) {
            choice.store(259, Relaxed);
        }
        Ok(true)
    })?;
    Ok(pcm)
}

#[test]
fn direct_starts_on_a_key_picture_with_both_tracks_on_the_same_date() -> Result<()> {
    // La réception commence au milieu d’un groupe d’images et d’un paquet.
    for (name, first) in [("avc", 30), ("hevc", 25)] {
        let whole = std::fs::read(format!("tests/flux/{name}.ts"))?;
        let data = whole[first * 188 + 71..].to_vec();
        let (inventory, input) = Input::direct_video(Cursor::new(data.clone()))?;
        assert_eq!(
            inventory.tracks.iter().map(|t| t.id).collect::<Vec<_>>(),
            [256, 257]
        );
        let mut flashes = Vec::new();
        let mut images = 0;
        let mut rgba = vec![0; 160 * 96];
        input.pictures(|p| {
            assert_eq!(p.pts, images * 40_000, "{name}");
            images += 1;
            p.write_rgba(&mut rgba)?;
            if rgba.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
                flashes.push(p.pts);
            }
            Ok(true)
        })?;
        assert_eq!((images, flashes.len()), (75, 1), "{name}");
        let pcm = listen(&data, &Arc::new(AtomicU32::new(257)), None)?;
        let pulse = pcm.iter().position(|s| s[0].abs() >= 0.25).unwrap();
        let at = vibe_lib_core::micros(pulse as u64, 48_000);
        assert!((at - flashes[0]).abs() <= 11, "{name} {at} {flashes:?}");
    }
    Ok(())
}

#[test]
fn direct_follows_another_audio_pid_at_the_same_date() -> Result<()> {
    let data = programme(|_, _| {})?;
    let one = listen(&data, &Arc::new(AtomicU32::new(257)), None)?;
    let two = listen(&data, &Arc::new(AtomicU32::new(259)), None)?;
    let choice = Arc::new(AtomicU32::new(257));
    let both = listen(&data, &choice, Some(40_000))?;
    let pulses = |pcm: &[[f32; 2]]| {
        let mut found = Vec::new();
        for (n, frame) in pcm.iter().enumerate() {
            if frame[0].abs() >= 0.25 && found.last().is_none_or(|&last| n - last > 4_800) {
                found.push(n);
            }
        }
        found
    };
    let (one, two) = (pulses(&one), pulses(&two));
    assert_eq!(one.len(), 2);
    assert_eq!(two, one.iter().map(|n| n + 4_800).collect::<Vec<_>>());
    // La première impulsion vient d’une piste, la seconde de l’autre.
    assert!(one[0] < 40_000 && one[1] > 44_000, "{one:?}");
    assert_eq!(pulses(&both), [one[0], two[1]]);
    Ok(())
}

/// Direct dont la suite n’est jamais demandée si le refus est immédiat.
struct Early(Cursor<Vec<u8>>);
impl Read for Early {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.0.read(buf)? {
            0 => Err(std::io::Error::other("trop tard")),
            n => Ok(n),
        }
    }
}

#[test]
fn direct_refuses_at_once_what_another_engine_must_play() -> Result<()> {
    let reason = |data: &[u8]| {
        let input = Input::direct_video(Early(Cursor::new(data.to_vec())));
        format!("{:#}", input.err().unwrap())
    };
    // Jusqu’au début de la première image, et les quatre paquets d’avance que
    // demande la recherche de synchronisation.
    let table = |data: &[u8]| {
        let pid = |p: &[u8]| u16::from_be_bytes([p[1] & 31, p[2]]);
        let first = data.chunks_exact(188).position(|p| pid(p) == 256);
        (first.unwrap() + 4) * 188
    };
    let other = programme(|pmt, _| {
        pmt.es_info[1].stream_type = StreamType::DolbyDigitalUpToSixChannelAudio;
    })?;
    // La table suffit, sans attendre d’image.
    assert_eq!(reason(&other[..table(&other)]), "Son. Codec audio AC-3");
    let usual = programme(|_, _| {})?;
    assert_eq!(reason(&usual[..table(&usual)]), "trop tard");

    // Les mêmes entrées sans image IDR, comme celles de la télévision.
    let mut open = TS.to_vec();
    let mut entries = Vec::new();
    for at in 0..open.len() - 4 {
        if open[at..at + 4] == [0, 0, 1, 0x65] {
            open[at + 3] = 0x41;
            entries.push(at);
        }
    }
    assert!(entries.len() > 1);
    assert_eq!(reason(&open[..entries[1]]), "Direct sans image IDR");
    // Une image P précédée de paramètres n’est pas une entrée.
    for at in entries {
        open[at + 4] = 0x9a;
    }
    assert_eq!(reason(&open), "trop tard");
    Ok(())
}

#[test]
fn direct_stops_when_its_tracks_change_or_cannot_be_shown() -> Result<()> {
    let other = programme(|pmt, _| pmt.es_info[0].stream_type = StreamType::Mpeg2Video)?;
    let error = Input::direct_video(Cursor::new(other)).err().unwrap();
    assert!(error.to_string().contains("Codec vidéo"), "{error:#}");

    let changed = programme(|pmt, pictures| {
        if pictures > 40 {
            pmt.version_number = VersionNumber::from_u8(1).unwrap();
            pmt.es_info.pop();
        }
    })?;
    let mut images = 0;
    let (inventory, input) = Input::direct_video(Cursor::new(changed.clone()))?;
    assert_eq!(inventory.tracks.len(), 3);
    let error = input.pictures(|_| {
        images += 1;
        Ok(true)
    });
    assert!(error.unwrap_err().to_string().contains("Pistes"));
    assert!((30..=41).contains(&images), "{images}");
    assert!(listen(&changed, &Arc::new(AtomicU32::new(257)), None).is_err());
    Ok(())
}

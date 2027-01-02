use super::*;
use crate::{Input, LocalFile, TrackKind};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Date, taille et empreinte d’une image.
type Print = (i64, usize, usize, u32);

fn print(picture: &Picture) -> Print {
    let (w, h) = (picture.width(), picture.height());
    let mut out = vec![0; w * h];
    picture.write_rgba(&mut out).unwrap();
    let mut crc = crc32fast::Hasher::new();
    out.iter().for_each(|p| crc.update(&p.to_ne_bytes()));
    (picture.pts, w, h, crc.finalize())
}

/// Un flux Annex B découpé en accès, un par image.
fn accesses(hevc: bool, data: &[u8]) -> Vec<Vec<u8>> {
    let mut rest = data;
    let mut all: Vec<Vec<u8>> = vec![Vec::new()];
    let mut picture = false;
    while let Some(nal) = next_annex_b(&mut rest) {
        let Some(&head) = nal.first() else { continue };
        let (vcl, first) = if hevc {
            (head & 0x40 == 0, nal.get(2).is_some_and(|b| b & 0x80 != 0))
        } else {
            let vcl = matches!(head & 31, 1..=5);
            (vcl, nal.get(1).is_some_and(|b| b & 0x80 != 0))
        };
        // Les suffixes et les fins de séquence restent avec leur image.
        let suffix = hevc && matches!(head >> 1 & 63, 36 | 37 | 40);
        if picture && !suffix && (!vcl || first) {
            all.push(Vec::new());
            picture = false;
        }
        picture |= vcl;
        let last = all.last_mut().unwrap();
        last.extend_from_slice(&[0, 0, 0, 1]);
        last.extend_from_slice(nal);
    }
    all.retain(|a| Access::read(hevc, 0, a).is_ok());
    all
}

/// Dates des accès. Le décodeur HEVC Rust les attribue dans l’ordre de
/// présentation, qu’un flux sans conteneur ne donne que par ses numéros
/// d’image. `None` si le flux ne se décode pas ou se répète.
fn dates(hevc: bool, accesses: &[Vec<u8>]) -> Option<Vec<i64>> {
    if !hevc {
        return Some((0..accesses.len() as i64).collect());
    }
    let mut decoder = rust_h265::Decoder::new();
    let end = rust_h265::parse_nal(&[70, 1, 80])?;
    let (mut dates, mut entry) = (Vec::new(), 0);
    let (mut group, mut ended) = (0, true);
    for access in accesses {
        let read = Access::read(true, 0, access).ok()?;
        if read.entry == Entry::Closed || read.entry == Entry::Open && ended {
            group += 1 << 32;
        }
        ended = read.last;
        let mut number = None;
        for nal in rust_h265::parse_annex_b(access).iter().chain([&end]) {
            if let Some(frame) = decoder.decode_nal(nal).ok()? {
                number = Some(i64::from(frame.pic_order_cnt));
            }
        }
        // Une image sans références, écartée, précède son point d’entrée.
        let date = number.map_or(entry - 1 - dates.len() as i64, |n| group + n);
        if read.entry != Entry::None {
            entry = date;
        }
        dates.push(date);
    }
    let mut sorted = dates.clone();
    sorted.sort_unstable();
    sorted.windows(2).all(|d| d[0] < d[1]).then_some(dates)
}

/// Images d’un flux, dans l’ordre des dates, et nombre d’accès lus par la puce.
fn drain(mut video: Video, dates: &[i64], accesses: &[Vec<u8>]) -> Result<(Vec<Print>, usize)> {
    let (mut out, mut by_chip) = (Vec::new(), 0);
    for (pts, access) in dates.iter().zip(accesses) {
        out.extend(video.push(*pts, access)?);
        by_chip += usize::from(video.on_chip());
    }
    out.extend(video.finish()?);
    let mut out: Vec<_> = out.iter().map(print).collect();
    out.sort_unstable();
    Ok((out, by_chip))
}

fn compare(codec: &str) {
    let hevc = codec == "hevc";
    if !available(hevc) {
        return;
    }
    let folder = root().join("codecs").join(codec).join("testdata");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|e| {
                ["h264", "264", "h265", "265", "hevc", "bit"]
                    .iter()
                    .any(|k| e == *k)
            })
        })
        .collect();
    files.sort();
    let mut same = 0;
    for file in files {
        let data = std::fs::read(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        // Les longs flux d’essai ne se rejouent que sur demande.
        if data.len() > 60_000 && std::env::var_os("SILLAGE_CORPUS").is_none() {
            continue;
        }
        let accesses = accesses(hevc, &data);
        if accesses.is_empty() {
            continue;
        }
        let chip = Chip::new(hevc, None, 1).unwrap();
        let mut probe = Chip::new(hevc, None, 1).unwrap();
        let started = Access::read(hevc, 0, &accesses[0]).and_then(|a| {
            probe.adopt(&a.sets);
            probe.start()
        });
        if let Err(reason) = started {
            println!("{name} laissé au décodeur Rust. {reason:#}");
            continue;
        }
        drop(probe);
        let Some(dates) = dates(hevc, &accesses) else {
            println!("{name} illisible ou sans ordre certain");
            continue;
        };
        let Ok((expected, _)) = drain(Video::annex_b(hevc), &dates, &accesses) else {
            println!("{name} refusé par le décodeur Rust");
            continue;
        };
        let chip = Video::Chip(Box::new(chip));
        let (found, given) = drain(chip, &dates, &accesses).unwrap();
        println!(
            "{name} {} images, {given} accès par la puce",
            expected.len()
        );
        assert!(found == expected, "{name}");
        same += usize::from(given == accesses.len());
    }
    println!("{same} flux entièrement lus par la puce");
    assert!(same > 0);
}

#[test]
fn chip_pictures_match_the_rust_decoder_on_avc_streams() {
    compare("avc");
}

#[test]
fn chip_pictures_match_the_rust_decoder_on_hevc_streams() {
    compare("hevc");
}

/// Dates et empreintes d’un fichier, et part de la puce.
fn film(path: &Path, start: i64, chip: Option<Chip>, hardware: bool) -> (Vec<Print>, usize) {
    let mut input = Input::seekable(&LocalFile(path), TrackKind::Video, 1, start)
        .unwrap()
        .unwrap();
    input.strict = true;
    input.hardware = hardware;
    input.chip = chip.map(|c| Video::Chip(Box::new(c)));
    let (mut out, mut by_chip) = (Vec::new(), 0);
    input
        .pictures(|p| {
            assert_eq!(
                p.apple_pixel_buffer().is_some_and(|ptr| !ptr.is_null()),
                p.from_hardware()
            );
            by_chip += usize::from(p.from_hardware());
            out.push(print(&p));
            Ok(true)
        })
        .unwrap();
    (out, by_chip)
}

fn films() -> Vec<(PathBuf, bool)> {
    [
        "minute.mp4",
        "hevc.mp4",
        "b264.mp4",
        "b265.mp4",
        "avc.mp4",
        "video.mp4",
    ]
    .map(|name| root().join("tests/media").join(name))
    .into_iter()
    .filter(|p| p.exists())
    .filter_map(|p| {
        let input = Input::seekable(&LocalFile(&p), TrackKind::Video, 1, 0);
        let (hevc, _) = input.unwrap().unwrap().video_config().ok()?;
        available(hevc).then_some((p, hevc))
    })
    .collect()
}

#[test]
fn files_give_the_same_pictures_at_the_same_dates() {
    for (path, _) in films() {
        let input = Input::seekable(&LocalFile(&path), TrackKind::Video, 1, 0);
        let end = input.unwrap().unwrap().duration_us.unwrap();
        for start in [0, end * 3 / 5] {
            let expected = film(&path, start, None, false);
            let found = film(&path, start, None, true);
            assert_eq!(expected.1, 0);
            assert_eq!(found.1, found.0.len(), "{path:?}");
            assert!(found.0 == expected.0, "{path:?} {start}");
        }
    }
}

#[test]
fn the_rust_decoder_takes_over_without_a_missing_or_repeated_picture() {
    for (path, hevc) in films() {
        let (expected, _) = film(&path, 0, None, false);
        for after in [0, 1, 2, 3, 4, 17, 60] {
            let input = Input::seekable(&LocalFile(&path), TrackKind::Video, 1, 0);
            let input = input.unwrap().unwrap();
            let (_, config) = input.video_config().unwrap();
            let mut chip = Chip::new(hevc, config, 1).unwrap();
            chip.fail_after = Some(after);
            let (found, by_chip) = film(&path, 0, Some(chip), true);
            assert!(by_chip <= after, "{path:?} {after} {by_chip}");
            assert!(found == expected, "{path:?} {after}");
        }
    }
}

/// Départ à n’importe quel accès, comme après un saut ou une perte.
#[test]
fn any_start_gives_the_pictures_of_the_rust_decoder() {
    let folder = root().join("codecs");
    let mut starts = 0;
    for (hevc, name) in [
        (false, "avc/testdata/b_hier_test.h264"),
        (false, "avc/testdata/cabac_multiref_test.h264"),
        (true, "hevc/testdata/fuzz_resize_without_irap.h265"),
        (true, "hevc/testdata/open_gop_cra.h265"),
        (true, "hevc/testdata/seek_to_cra.h265"),
    ] {
        let Ok(data) = std::fs::read(folder.join(name)) else {
            continue;
        };
        if !available(hevc) {
            continue;
        }
        let accesses = accesses(hevc, &data);
        let mut by_chip = 0;
        for at in 0..accesses.len().min(40) {
            let rest = &accesses[at..];
            let known = dates(hevc, rest);
            let certain = known.is_some();
            let dates = known.unwrap_or_else(|| (0..rest.len() as i64).collect());
            let expected = drain(Video::annex_b(hevc), &dates, rest).ok();
            let chip = Chip::new(hevc, None, 1).unwrap();
            let found = drain(Video::Chip(Box::new(chip)), &dates, rest).ok();
            assert_eq!(found.is_some(), expected.is_some(), "{name} {at}");
            by_chip += found.as_ref().map_or(0, |f| f.1);
            if certain {
                assert_eq!(found.map(|f| f.0), expected.map(|e| e.0), "{name} {at}");
                starts += 1;
            }
        }
        println!("{name} {by_chip} accès par la puce");
        assert!(by_chip > 0, "{name}");
    }
    println!("{starts} départs identiques");
}

#[test]
fn parameter_sets_are_told_apart_by_number() {
    // Numéros 0, 1 et 5 codés en Exp-Golomb.
    for (code, id) in [(0x80, 1), (0x40, 2), (0x30, 6)] {
        assert_eq!(identity(false, &[0x68, code, 0x55]), (8, id));
    }
    assert_eq!(identity(true, &[0x44, 1, 0x40, 0]), (34, 2));
    assert_eq!(identity(true, &[0x42, 1, 0x40, 0]), (33, 0));
    assert_eq!(identity(false, &[0x67, 100, 0, 40, 0xac]), (7, 1));
}

#[test]
fn annex_b_nals_are_split_like_the_reference() {
    let mut seed = 77u32;
    for size in 0..400usize {
        let data: Vec<u8> = (0..size)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                [0, 0, 0, 1, 1, 2, 9, 0xff][(seed >> 24) as usize % 8]
            })
            .collect();
        let mut rest = data.as_slice();
        let mut found = Vec::new();
        while let Some(nal) = next_annex_b(&mut rest) {
            found.push(nal.to_vec());
        }
        let marks: Vec<_> = (0..size.saturating_sub(2))
            .filter(|&i| data[i..i + 3] == [0, 0, 1])
            .collect();
        let expected: Vec<Vec<u8>> = marks
            .iter()
            .enumerate()
            .map(|(k, &at)| {
                let end = marks.get(k + 1).copied().unwrap_or(size);
                let nal = &data[at + 3..end];
                let kept = nal.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
                nal[..kept].to_vec()
            })
            .collect();
        assert_eq!(found, expected, "{data:?}");
    }
}

#[test]
fn avcc_and_hvcc_borrow_only_consecutive_video_nals() {
    for (hevc, first, next, other) in [
        (false, vec![0x65, 0x80], vec![0x41, 0x40], vec![6, 0]),
        (true, vec![38, 1, 0x80], vec![2, 1, 0x40], vec![78, 1, 0]),
    ] {
        let packet = |nal: &[u8]| [(nal.len() as u32).to_be_bytes().as_slice(), nal].concat();
        let wanted = [packet(&first), packet(&next)].concat();
        let input = [packet(&other), wanted.clone(), packet(&other)].concat();
        let a = Access::read(hevc, 4, &input).unwrap();
        assert_eq!(a.images.as_ref(), wanted);
        assert!(matches!(a.images, std::borrow::Cow::Borrowed(_)));
        assert_eq!(a.images.as_ptr(), input[packet(&other).len()..].as_ptr());
        let split = [packet(&first), packet(&other), packet(&next)].concat();
        let a = Access::read(hevc, 4, &split).unwrap();
        assert_eq!(a.images.as_ref(), wanted);
        assert!(matches!(a.images, std::borrow::Cow::Owned(_)));
        for width in [1, 2] {
            let short = [first.as_slice(), next.as_slice()]
                .map(|n| packet(n)[4 - width..].to_vec())
                .concat();
            assert_eq!(
                Access::read(hevc, width, &short).unwrap().images.as_ref(),
                wanted
            );
        }
        let annex = [vec![0, 0, 1], first, vec![0, 0, 0, 1], next].concat();
        assert_eq!(
            Access::read(hevc, 0, &annex).unwrap().images.as_ref(),
            wanted
        );
        assert!(Access::read(hevc, 4, &input[..input.len() - 1]).is_err());
    }
}

#[test]
fn history_bytes_follow_closed_and_open_entry_points() {
    let mut chip = Chip::new(false, None, 1).unwrap();
    for (i, (entry, n, expected)) in [
        (Entry::Closed, 3, 3),
        (Entry::None, 5, 8),
        (Entry::Open, 4, 12),
        (Entry::None, 1, 13),
        (Entry::Open, 6, 11),
        (Entry::Closed, 2, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let data = vec![0; n];
        let before = data.as_ptr();
        chip.keep(i as i64, data, entry, true);
        assert_eq!(chip.kept.last().unwrap().data.as_ptr(), before);
        assert_eq!(chip.bytes, expected);
        assert_eq!(
            chip.bytes,
            chip.kept.iter().map(|k| k.data.len()).sum::<usize>()
        );
    }
    chip.bytes = KEPT_BYTES;
    chip.keep(10, vec![1], Entry::None, true);
    assert!(chip.lost && chip.kept.is_empty() && chip.bytes == 0);
    chip.keep(11, vec![1], Entry::None, true);
    assert_eq!(chip.bytes, 0);
    chip.keep(12, vec![1, 2], Entry::Open, true);
    assert_eq!(chip.bytes, 2);
    assert!(!chip.lost);
}

#[test]
fn rgb_consumers_keep_their_planar_input_when_hardware_is_requested() {
    for (path, _) in films() {
        let read = |hardware| {
            let mut input = Input::seekable(&LocalFile(&path), TrackKind::Video, 1, 0)
                .unwrap()
                .unwrap();
            assert!(input.hardware_available());
            input.hardware = hardware;
            let mut prints = Vec::new();
            input
                .video_ref(|f| {
                    let mut h = crc32fast::Hasher::new();
                    crate::rgb_crc(&mut h, &f.pixels);
                    prints.push((f.pts, h.finalize()));
                    Ok(prints.len() < 3)
                })
                .unwrap();
            prints
        };
        let expected = read(false);
        assert!(!expected.is_empty());
        assert_eq!(read(true), expected);
    }
}

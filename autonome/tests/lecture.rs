//! Mires locales produites pour ce projet, sans outil externe à l'exécution.
use std::io::Cursor;
use vibe_autonome::{Avi, Image, Mpeg2, Visual};

const V: &[u8] = include_bytes!("mires/visual.avi");
const M: &[u8] = include_bytes!("mires/mpeg2.m2v");

fn samples(image: Image, expected: &[u8]) {
    assert_eq!((image.width, image.height), (64, 48));
    let frame: Vec<_> = image.planes.into_iter().flatten().collect();
    assert_eq!(frame.len(), expected.len());
    let differences: Vec<_> = frame
        .iter()
        .zip(expected)
        .map(|(x, y)| x.abs_diff(*y))
        .collect();
    assert!(differences.iter().all(|d| *d <= 2));
    assert!(differences.iter().map(|d| usize::from(*d)).sum::<usize>() * 10 < expected.len());
}
fn packets() -> Vec<&'static [u8]> {
    let mut bounds = vec![0];
    let mut image = false;
    for (i, u) in M.windows(4).enumerate() {
        if u == [0, 0, 1, 0] || u == [0, 0, 1, 0xb3] {
            if image {
                bounds.push(i);
            }
            image = u[3] == 0;
        }
    }
    bounds.push(M.len());
    bounds.windows(2).map(|p| &M[p[0]..p[1]]).collect()
}
#[test]
fn mpeg2_all_planes_and_gop_changes() {
    let mut d = Mpeg2::default();
    let data = packets();
    assert_eq!(data.len(), 8);
    let mut reference = include_bytes!("mires/mpeg2.yuv").chunks_exact(4608);
    for packet in data {
        samples(d.decode(packet).unwrap(), reference.next().unwrap());
    }
    assert!(reference.next().is_none());
}
#[test]
fn visual_all_planes_dates_and_end() {
    let mut r = Avi::open(Cursor::new(V)).unwrap();
    let mut d = Visual::default();
    for (n, expected) in include_bytes!("mires/visual.yuv")
        .chunks_exact(4608)
        .enumerate()
    {
        let (pts, packet) = r.packet().unwrap().unwrap();
        assert_eq!(pts, n as i64 * 40_000);
        samples(d.decode(&packet).unwrap(), expected);
    }
    assert!(r.packet().unwrap().is_none());
}
#[test]
fn truncated_and_inconsistent_headers_fail() {
    for len in [0, 1, 7, 10, 48, 100, V.len() - 1] {
        assert!(Avi::open(Cursor::new(&V[..len])).is_err());
    }
    let mut bad = V.to_vec();
    bad[16..20].fill(255);
    assert!(Avi::open(Cursor::new(&bad)).is_err());
    let mut d = Mpeg2::default();
    let packets = packets();
    assert!(d.decode(packets[1]).is_err());
    assert!(d.decode(packets[0]).is_ok());
    assert!(d.decode(&packets[1][..5]).is_err());
    assert!(d.decode(packets[2]).is_err());
    assert!(d.decode(packets[4]).is_ok());
}
#[test]
fn visual_does_not_reuse_corrupt_reference() {
    let mut r = Avi::open(Cursor::new(V)).unwrap();
    let mut d = Visual::default();
    let mut data = Vec::new();
    while let Some((_, frame)) = r.packet().unwrap() {
        data.push(frame);
    }
    assert_eq!(data.len(), 8);
    assert!(d.decode(&data[1]).is_err());
    assert!(d.decode(&data[0]).is_ok());
    assert!(d.decode(&data[1][..4]).is_err());
    assert!(d.decode(&data[2]).is_err());
    assert!(d.decode(&data[4]).is_ok());
}
#[test]
fn short_prefixes_never_decode_a_complete_frame() {
    let packet = packets()[0];
    let visual = Avi::open(Cursor::new(V))
        .unwrap()
        .packet()
        .unwrap()
        .unwrap()
        .1;
    for len in 0..100 {
        assert!(Mpeg2::default().decode(&packet[..len]).is_err());
        assert!(Visual::default().decode(&visual[..len]).is_err());
    }
}

#[test]
fn view_reuses_intra_memory_and_preserves_every_plane() {
    let packets = packets();
    let mut m = Mpeg2::default();
    let mut v = Visual::default();
    let mut avi = Avi::open(Cursor::new(V)).unwrap();
    let (_, packet) = avi.packet().unwrap().unwrap();
    let mut previous = None;
    for _ in 0..3 {
        let pair = [
            m.decode_view(packets[0]).unwrap(),
            v.decode_view(&packet).unwrap(),
        ];
        let ptrs = pair
            .each_ref()
            .map(|view| view.rows().map(|mut p| p.next().unwrap().as_ptr()));
        if let Some(expected) = previous {
            assert_eq!(ptrs, expected);
        }
        previous = Some(ptrs);
        for view in pair {
            assert_eq!((view.width(), view.height()), (64, 48));
            let owned = view.to_image();
            for (rows, plane) in view.rows().into_iter().zip(&owned.planes) {
                assert!(rows.flatten().eq(plane));
            }
        }
    }
}

#[test]
fn visual_rejects_a_layer_after_the_picture() {
    let mut avi = Avi::open(Cursor::new(V)).unwrap();
    let mut packet = avi.packet().unwrap().unwrap().1;
    let end = packet
        .windows(4)
        .position(|p| p == [0, 0, 1, 0xb6])
        .unwrap();
    packet.extend_from_within(..end);
    assert!(Visual::default().decode_view(&packet).is_err());
}

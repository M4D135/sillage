#![forbid(unsafe_code)]
use std::{env, fs};
use vibe_autonome::{
    Mpeg2,
    compact::{Session, vibe_step},
};
fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let data = fs::read(&args[0]).unwrap();
    let expected = fs::read(&args[1]).unwrap();
    let mut input = [0; 8192];
    let mut display = [0; 7680];
    let mut state = Session::default();
    let mut decoder = Mpeg2::default();
    assert_eq!(vibe_step(&mut state, &input, &mut display), -1);
    input[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(vibe_step(&mut state, &input, &mut display), -1);
    input[..4].copy_from_slice(&(data.len() as u32).to_be_bytes());
    input[4..4 + data.len()].copy_from_slice(&data);
    let mut last = 0;
    let mut frames = Vec::new();
    let mut screens = Vec::new();
    assert_eq!(expected.len(), 8 * 4608);
    for nth in 0..16 {
        let end = usize::try_from(vibe_step(&mut state, &input, &mut display)).unwrap();
        let frame = decoder.decode_view(&data[last..end]).unwrap();
        let pixels = frame
            .rows()
            .into_iter()
            .flatten()
            .flatten()
            .copied()
            .collect::<Vec<_>>();
        let from = (nth % 8) * 4608;
        let diff = pixels
            .iter()
            .zip(&expected[from..from + 4608])
            .map(|(x, y)| usize::from(x.abs_diff(*y)))
            .collect::<Vec<_>>();
        assert_eq!(pixels.len(), 4608);
        let sum = diff.iter().sum::<usize>();
        let peak = diff.iter().max().unwrap();
        assert!(sum * 10 < 4608 && *peak <= 2);
        if nth < 8 {
            println!("{} {} {} {}", nth + 1, end, sum, peak);
            frames.extend_from_slice(&pixels);
            screens.extend_from_slice(&display);
        } else {
            assert_eq!(pixels, &frames[from..from + 4608]);
            assert_eq!(display, &screens[(nth - 8) * 7680..(nth - 7) * 7680]);
        }
        last = if end == data.len() { 0 } else { end };
    }
    assert_eq!(last, 0);
    fs::write("ref.yuv", frames).unwrap();
    fs::write("ref.planes", screens).unwrap();
}

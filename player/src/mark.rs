//! Triangle de lecture traversé par l’onde. Coordonnées normalisées.
pub fn sample(x: f32, y: f32, r: f32, phase: f32, energy: f32) -> [u8; 4] {
    let v = y.abs();
    let t = ((x + 0.59) * 1.24 + (0.72 - v) * 0.72) / 2.056;
    let t = t.clamp(0., 1.);
    let dx = x + 0.59 - 1.24 * t;
    let dy = v - 0.72 + 0.72 * t;
    let edge = if x < -0.59 {
        (x + 0.59).hypot((v - 0.72).max(0.))
    } else if v * 1.24 <= (0.65 - x) * 0.72 {
        0.
    } else {
        dx.hypot(dy)
    };
    let u = ((x + 0.8) / 1.65).clamp(0., 1.);
    let wave = (u * 12.566 + phase.sin() * 0.95 - 0.5).sin();
    let band = y + wave * (0.08 + energy * 0.095) * (1. - u * 0.48);
    let alpha = ((0.20 - edge).min(band.abs() - 0.088) * r + 0.5).clamp(0., 1.);
    let mix = (0.54 * u + 0.46 * (y + 0.95) / 1.9).clamp(0., 1.);
    [
        255,
        (139. - 133. * mix) as u8,
        (47. + 108. * mix) as u8,
        (alpha * 255.) as u8,
    ]
}
pub fn icon(size: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let d = size as f32 * 0.5;
    for y in 0..size {
        for x in 0..size {
            rgba.extend(sample((x as f32 - d) / d, (y as f32 - d) / d, d, 0., 0.9));
        }
    }
    rgba
}

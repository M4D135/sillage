use super::{Action, Model};
use ab_glyph::{Font, FontRef, ScaleFont, point};
use anyhow::Result;
use vibe_lib::State;

const INK: u32 = 0xf5f8ff;
const MUTE: u32 = 0xa7b7cc;
const ACCENT: u32 = 0xff7770;
const PANEL: u32 = 0x0d1523;
const TRACK: u32 = 0x26364b;

pub struct Hit(pub [f32; 4], pub Action);
impl Hit {
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        let [a, b, w, h] = self.0;
        x >= a && x < a + w && y >= b && y < b + h
    }
    pub fn fraction(&self, x: f32) -> f32 {
        ((x - self.0[0]) / self.0[2]).clamp(0., 1.)
    }
}

struct Canvas<'a> {
    buf: &'a mut [u32],
    stride: usize,
    scale: f32,
    font: FontRef<'static>,
    hits: Vec<Hit>,
    mouse: (f32, f32),
}
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let n = (t.clamp(0., 1.) * 256.) as u32;
    let mix = |mask| (((a & mask) * (256 - n) + (b & mask) * n) >> 8) & mask;
    mix(0xff00ff) | mix(0xff00)
}

impl Canvas<'_> {
    fn px(&mut self, x: i32, y: i32, color: u32, t: f32) {
        if x >= 0 && (x as usize) < self.stride && y >= 0 {
            if let Some(v) = self.buf.get_mut(y as usize * self.stride + x as usize) {
                *v = blend(*v, color, t);
            }
        }
    }
    fn rect(&mut self, [x, y, w, h]: [f32; 4], r: f32, color: u32) {
        let s = self.scale;
        let (x, y, w, h, r) = (x * s, y * s, w * s, h * s, r * s);
        for j in (y.round() as i32).max(0)..(y + h).round() as i32 {
            let d = (r - (j as f32 + 0.5 - y).min(y + h - j as f32 - 0.5)).max(0.);
            let inset = r - (r * r - d * d).max(0.).sqrt();
            let start = (x + inset).round() as usize;
            let end = ((x + w - inset).round() as usize).min(self.stride);
            if start < end {
                let base = j as usize * self.stride;
                if let Some(p) = self.buf.get_mut(base + start..base + end) {
                    p.fill(color);
                }
            }
        }
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), weight: f32, color: u32) {
        let s = self.scale;
        let (x, y) = (a.0 * s, a.1 * s);
        let (dx, dy) = (b.0 * s - x, b.1 * s - y);
        let r = weight * s * 0.5 + 0.5;
        let len = (dx * dx + dy * dy).max(0.01);
        for j in (y.min(y + dy) - r).floor() as i32..=(y.max(y + dy) + r) as i32 {
            for i in (x.min(x + dx) - r).floor() as i32..=(x.max(x + dx) + r) as i32 {
                let (u, v) = (i as f32 - x, j as f32 - y);
                let f = ((u * dx + v * dy) / len).clamp(0., 1.);
                let alpha = r - ((u - f * dx).powi(2) + (v - f * dy).powi(2)).sqrt();
                if alpha > 0. {
                    self.px(i, j, color, alpha);
                }
            }
        }
    }
    fn label(
        &mut self,
        x: f32,
        y: f32,
        size: f32,
        text: &str,
        color: u32,
        limit: f32,
        center: bool,
    ) {
        let font = self.font.clone();
        let f = font.as_scaled(size * self.scale);
        let advance = |c| f.h_advance(f.glyph_id(c));
        let width = text.chars().take(200).map(advance).sum::<f32>();
        let max = limit * self.scale;
        let mut left = (x * self.scale - if center { width.min(max) * 0.5 } else { 0. }).round();
        let end = left + max;
        let baseline = (y * self.scale + (f.ascent() + f.descent()) * 0.5).round();
        for c in text.chars().take(200) {
            let more = width > max && left + advance(c) + advance('…') > end;
            let mut glyph = f.scaled_glyph(if more { '…' } else { c });
            glyph.position = point(left, baseline);
            if let Some(g) = font.outline_glyph(glyph) {
                let origin = g.px_bounds().min;
                g.draw(|i, j, t| {
                    self.px(
                        origin.x as i32 + i as i32,
                        origin.y as i32 + j as i32,
                        color,
                        t,
                    )
                });
            }
            if more {
                break;
            }
            left += advance(c);
        }
    }
    fn button(&mut self, rect: [f32; 4], action: Action, name: &str, primary: bool) {
        let [x, y, w, h] = rect;
        let hit = Hit(rect, action);
        let hover = hit.contains(self.mouse);
        self.hits.push(hit);
        let base = if primary { ACCENT } else { 0x2a263c };
        self.rect(rect, 10., if hover { blend(base, INK, 0.14) } else { base });
        self.label(
            x + w / 2.,
            y + h / 2.,
            if h > 36. { 17. } else { 15. },
            name,
            if primary { 0x210b17 } else { INK },
            w - 8.,
            true,
        );
    }
    fn triangle(&mut self, x: f32, y: f32, r: f32, c: u32, dir: f32) {
        for i in 0..(2. * r * self.scale).ceil() as i32 {
            let f = i as f32 / (2. * r * self.scale);
            let d = r * (1. - f);
            let a = x + (2. * f - 0.72) * r * dir;
            self.line((a, y - d), (a, y + d), 1.2, c);
        }
    }
    fn mark(&mut self, x: f32, y: f32, r: f32, phase: f32, energy: f32) {
        let d = r * self.scale;
        let rad = d.ceil() as i32;
        let (cx, cy) = (
            (x * self.scale).round() as i32,
            (y * self.scale).round() as i32,
        );
        for j in -rad..=rad {
            for i in -rad..=rad {
                let [r, g, b, a] =
                    crate::mark::sample(i as f32 / d, j as f32 / d, d, phase, energy);
                if a > 0 {
                    self.px(
                        cx + i,
                        cy + j,
                        u32::from_be_bytes([0, r, g, b]),
                        a as f32 / 255.,
                    );
                }
            }
        }
    }
}

fn stamp(ms: u64) -> String {
    let t = ms / 1000;
    if t < 3600 {
        format!("{:02}:{:02}", t / 60, t % 60)
    } else {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    }
}
fn clear_margins(buf: &mut [u32], stride: usize, origin: usize, width: usize, height: usize) {
    let top = origin / stride;
    let left = origin % stride;
    for (y, line) in buf.chunks_exact_mut(stride).enumerate() {
        if (top..top + height).contains(&y) && left + width <= stride {
            line[..left].fill(0x020407);
            line[left + width..].fill(0x020407);
        } else {
            line.fill(0x020407);
        }
    }
}

#[test]
fn keep_only_the_video_rectangle() {
    let mut dst = [7; 48];
    clear_margins(&mut dst, 8, 10, 5, 3);
    for (i, p) in dst.iter().enumerate() {
        assert_eq!(
            *p,
            if (1..4).contains(&(i / 8)) && (2..7).contains(&(i % 8)) {
                7
            } else {
                0x020407
            }
        );
    }
}
pub fn draw(
    m: &Model,
    buf: &mut [u32],
    stride: usize,
    s: f32,
    mouse: (f32, f32),
) -> Result<Vec<Hit>> {
    let (w, h) = (stride as f32 / s, (buf.len() / stride) as f32 / s);
    let mut c = Canvas {
        buf,
        stride,
        scale: s,
        font: FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT)?,
        hits: vec![],
        mouse,
    };
    if m.items.is_empty() {
        for (j, row) in c.buf.chunks_exact_mut(stride).enumerate() {
            row.fill(blend(0x171424, 0x080a15, j as f32 / (h * s)));
        }
        let (x, y) = (w * 0.5, h * 0.46);
        let hover = (1. - (mouse.0 - x).hypot(mouse.1 - y) / 260.).clamp(0., 1.);
        let energy = 0.55 + 0.24 * m.phase.cos() + 0.44 * hover;
        for i in 0..15 {
            let k = i as f32;
            for j in 0..stride {
                let u = j as f32 / stride as f32;
                let v = h
                    * (0.79
                        + (0.084 + energy * 0.035)
                            * (6.6 * u + k * 0.065 + m.phase.sin() * 0.45).sin())
                    + k * 3.1;
                let tint = (u - 0.5).abs() * 1.25;
                let row = v * s;
                let color = blend(0xff8039, 0xff0a87, u);
                c.px(j as i32, row as i32, color, tint * (1. - row.fract()));
                c.px(j as i32, row as i32 + 1, color, tint * row.fract());
            }
        }
        c.mark(x + 3., y - 81., 37., m.phase, energy);
        c.label(x - 29., y - 17., 39., "Vibe Player", INK, 240., true);
        c.rect([x + 72., y - 29., 54., 24.], 7., 0x461c32);
        c.label(x + 99., y - 17., 15., "LITE", ACCENT, 50., true);
        c.label(
            x,
            y + 21.,
            17.,
            "Glissez une vidéo ou une playlist dans la fenêtre",
            MUTE,
            w - 28.,
            true,
        );
        c.button(
            [x - 166., y + 53., 184., 44.],
            Action::Open,
            "Ouvrir une vidéo",
            true,
        );
        c.button(
            [x + 30., y + 53., 136., 44.],
            Action::Demo,
            "Lire la démo",
            false,
        );
        if m.error.is_none() {
            c.label(
                x,
                h - 23.,
                14.,
                "Vibe Lib   /   MP4   ·   MKV   ·   AVI   ·   M3U   ·   M3U8",
                MUTE,
                w - 16.,
                true,
            );
        }
    } else {
        let bare = m.full && !m.controls && !m.list && m.error.is_none();
        let top = if bare { 0. } else { 52. };
        let bottom = if bare { 0. } else { 80. };
        let right = if m.list {
            (w * 0.35).clamp(208., 320.)
        } else {
            0.
        };
        let bounds = [0., top, w - right, h - top - bottom];
        c.hits.push(Hit(bounds, Action::Toggle));
        if let Some(p) = &m.frame {
            let (sw, sh) = (p.width() as f32, p.height() as f32);
            let ratio = (bounds[2] / sw).min(bounds[3] / sh) * s;
            let (a, b) = (
                (sw * ratio).round().max(1.) as usize,
                (sh * ratio).round().max(1.) as usize,
            );
            let origin = ((top * s + (bounds[3] * s - b as f32) / 2.).round() as usize) * stride
                + ((bounds[2] * s).round() as usize).saturating_sub(a) / 2;
            // Le rendu écrit chaque pixel du rectangle vidéo. Seules les
            // bandes autour de l'image ont besoin d'un fond.
            clear_margins(c.buf, stride, origin, a, b);
            if let Some(dst) = c.buf.get_mut(origin..) {
                p.write_xrgb(dst, stride, a, b)?;
            }
        } else {
            c.buf.fill(0x020407);
            if m.error.is_none() {
                c.label(bounds[2] / 2., h / 2., 18., "Ouverture…", MUTE, 200., true);
            }
        }
        if bare {
            return Ok(c.hits);
        }
        c.rect([0., 0., w, top], 0., PANEL);
        c.mark(28., 26., 14., 0., 0.9);
        c.label(52., 26., 17., &m.name(m.index), INK, w - 285., false);
        c.button(
            [w - 222., 10., 112., 32.],
            Action::List,
            &format!("Liste  {}/{}", m.index + 1, m.items.len()),
            m.list,
        );
        c.button([w - 100., 10., 84., 32.], Action::Open, "Ouvrir", false);
        if m.list {
            c.rect([w - right, top, right, h - top - bottom], 0., 0x111e30);
            for i in m.scroll..m.items.len() {
                let y = top + 6. + (i - m.scroll) as f32 * 36.;
                if y + 34. > h - bottom {
                    break;
                }
                let hit = Hit([w - right + 5., y, right - 10., 34.], Action::Item(i));
                if i == m.index || hit.contains(mouse) {
                    c.rect(hit.0, 6., TRACK);
                }
                c.hits.push(hit);
                c.label(
                    w - right + 16.,
                    y + 17.,
                    15.,
                    &format!("{}   {}", i + 1, m.name(i)),
                    if i == m.index { ACCENT } else { INK },
                    right - 32.,
                    false,
                );
            }
        }
        let (pos, len) = m
            .player
            .as_ref()
            .map(|p| (p.position(), p.duration()))
            .unwrap_or_default();
        let y = h - 34.;
        c.rect([0., h - bottom, w, bottom], 0., PANEL);
        for (x, yy, wide, fraction, action) in [
            (
                21.,
                h - 68.,
                w - 42.,
                (pos as f32 / len.max(1) as f32).min(1.),
                Action::Seek,
            ),
            (w - 161., y, 83., m.volume, Action::Volume),
        ] {
            c.rect([x, yy - 2., wide, 4.], 2., TRACK);
            c.rect([x, yy - 2., wide * fraction, 4.], 0., ACCENT);
            c.line(
                (x + fraction * wide, yy),
                (x + fraction * wide, yy),
                10.,
                ACCENT,
            );
            c.hits.push(Hit([x, yy - 10., wide, 20.], action));
        }
        for (x, k) in [
            (30., Action::Prev),
            (76., Action::Toggle),
            (122., Action::Next),
        ] {
            let hit = Hit([x - 20., y - 20., 40., 40.], k);
            let tint = if hit.contains(mouse) { ACCENT } else { INK };
            c.hits.push(hit);
            if k == Action::Toggle {
                c.line((x, y), (x, y), 38., ACCENT);
                if m.paused || matches!(m.state(), State::Ended | State::Failed) {
                    c.triangle(x - 1., y, 8., PANEL, 1.)
                } else {
                    for d in [-4., 4.] {
                        c.line((x + d, y - 6.), (x + d, y + 6.), 3.8, PANEL);
                    }
                }
            } else {
                let d = if k == Action::Prev { -1. } else { 1. };
                c.triangle(x - d * 3., y, 6., tint, d);
                c.line((x + 7. * d, y - 6.), (x + 7. * d, y + 6.), 2., tint);
            }
        }
        c.label(
            152.,
            y,
            15.,
            &format!("{}   /   {}", stamp(pos), stamp(len)),
            MUTE,
            w - 385.,
            false,
        );
        c.label(
            w - 194.,
            y,
            15.,
            &format!("{} %", (m.volume * 100.).round() as u32),
            INK,
            60.,
            true,
        );
        c.hits
            .push(Hit([w - 223., y - 18., 55., 36.], Action::Mute));
        let x = w - 36.;
        c.hits.push(Hit([x - 20., y - 20., 40., 40.], Action::Full));
        for (a, b) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
            let p = (x + a * 9., y + b * 8.);
            c.line(p, (x + a * 3., p.1), 2., INK);
            c.line(p, (p.0, y + b * 2.), 2., INK);
        }
    }
    if let Some(msg) = &m.error {
        let y = if m.items.is_empty() { h - 23. } else { h * 0.5 };
        c.rect([12., y - 17., w - 24., 34.], 8., 0x442833);
        c.label(w / 2., y, 16., msg, 0xffd5c9, w - 44., true);
    }
    Ok(c.hits)
}

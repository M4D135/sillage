use crate::Frame;
use anyhow::{Context, Result, ensure};
use font8x8::{BASIC_FONTS, LATIN_FONTS, UnicodeFonts};

#[derive(Default)]
pub struct Subtitles {
    cues: Vec<(i64, i64, String)>,
    overlap: bool,
    segments: Option<Box<crate::webvtt::Cursor>>,
}
pub(crate) use crate::webvtt::TextTrack;
use std::sync::Arc;

fn timestamp(input: &str) -> Result<i64> {
    let parts: Vec<_> = input
        .trim()
        .split([':', ','])
        .map(str::parse::<u32>)
        .collect::<Result<_, _>>()?;
    ensure!(
        parts.len() == 4 && parts[0] < 168 && parts[1] < 60 && parts[2] < 60 && parts[3] < 1000,
        "Temps SRT invalide"
    );
    Ok(i64::from(((parts[0] * 60 + parts[1]) * 60 + parts[2]) * 1000 + parts[3]) * 1000)
}

impl Subtitles {
    pub(crate) fn is_empty(&self) -> bool {
        self.cues.is_empty() && self.segments.is_none()
    }

    pub fn parse(text: &str) -> Result<Self> {
        ensure!(text.len() <= 8 * 1024 * 1024, "Fichier SRT trop volumineux");
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let mut cues = Vec::new();
        for block in text.split("\n\n").map(str::trim).filter(|s| !s.is_empty()) {
            let (_, rest) = block.split_once('\n').context("Numéro SRT manquant")?;
            let (times, body) = rest.split_once('\n').context("Texte SRT manquant")?;
            let (from, to) = times.split_once("-->").context("Intervalle SRT manquant")?;
            let (start, end) = (timestamp(from)?, timestamp(to)?);
            ensure!(start < end && body.len() <= 4096, "Bloc SRT invalide");
            ensure!(
                cues.last().is_none_or(|&(_, prev, _)| prev <= start),
                "Chevauchement SRT non pris en charge"
            );
            cues.push((start, end, body.to_owned()));
        }
        ensure!(!cues.is_empty(), "Aucun sous-titre");
        Ok(Self {
            cues,
            overlap: false,
            segments: None,
        })
    }

    pub(crate) fn embedded(cues: Vec<crate::webvtt::Cue>) -> Self {
        Self {
            cues,
            overlap: true,
            segments: None,
        }
    }

    pub(crate) fn segmented(
        tracks: Vec<Arc<TextTrack>>,
        origin: i64,
        live: Option<crate::webvtt::TextWindow>,
    ) -> Self {
        Self {
            cues: Vec::new(),
            overlap: true,
            segments: Some(Box::new(crate::webvtt::Cursor::new(tracks, origin, live))),
        }
    }
    pub(crate) fn prepare(&mut self, pts: i64) -> Result<()> {
        if let Some(cursor) = &mut self.segments {
            cursor.update(pts, &mut self.cues)?;
        }
        Ok(())
    }
    pub fn draw(&self, frame: &mut Frame) {
        let start = if self.overlap {
            0
        } else {
            self.cues.partition_point(|(_, end, _)| *end <= frame.pts)
        };
        let pts = frame.pts;
        let lines = self.cues[start..]
            .iter()
            .take_while(|(at, _, _)| *at <= pts)
            .filter(|(_, end, _)| pts < *end)
            .flat_map(|(_, _, body)| body.lines().rev());
        let (w, h) = (frame.width, frame.height);
        let scale = (h / 270).clamp(1, 8);
        let advance = scale * 8;
        let mut bottom = h - h / 16;
        for line in lines {
            if bottom < 10 * scale {
                break;
            }
            let len = line.chars().count().min(w / advance);
            let x = (w - len * advance) / 2;
            bottom -= 10 * scale;
            for (j, ch) in line.chars().take(len).enumerate() {
                let glyph = BASIC_FONTS
                    .get(ch)
                    .or_else(|| LATIN_FONTS.get(ch))
                    .unwrap_or([0x7e; 8]);
                for dy in 0..10 * scale {
                    let row = (bottom + dy) * w + x + j * advance;
                    let mask = (dy / scale)
                        .checked_sub(1)
                        .and_then(|k| glyph.get(k))
                        .copied()
                        .unwrap_or(0);
                    for dx in 0..advance {
                        let p = &mut frame.pixels[row + dx];
                        *p = if mask & (1 << (dx / scale)) != 0 {
                            0xffffff
                        } else {
                            (*p >> 2) & 0x3f3f3f
                        };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn srt_boundaries() {
        let s = Subtitles::parse("\u{feff}1\r\n00:00:00,400 --> 00:00:01,001\r\nÉté\r\n").unwrap();
        for (pts, visible) in [(399_999, false), (400_000, true), (1_001_000, false)] {
            let mut f = Frame {
                pts,
                width: 64,
                height: 32,
                pixels: vec![0; 64 * 32],
            };
            s.draw(&mut f);
            assert_eq!(f.pixels.contains(&0xffffff), visible);
        }
        assert!(Subtitles::parse("1\n00:99:00,000 --> 00:00:00,000\n?").is_err());
    }
}

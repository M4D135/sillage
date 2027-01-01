//! Conserver uniquement les paramètres Annex B d'un accès complet et intact.
//! Une image de référence n'est jamais reconstruite à partir d'une autre.
use super::{Codec, PesBuf};

const MAX_HEADERS: usize = 64 * 1024;
#[derive(Default)]
pub(super) struct Parameters {
    track: Option<(u16, Codec)>,
    bytes: Vec<u8>,
}

fn units(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut starts = data
        .windows(3)
        .enumerate()
        .filter_map(|(i, w)| (w == [0, 0, 1]).then_some(i + 3))
        .peekable();
    std::iter::from_fn(move || {
        let at = starts.next()?;
        let mut end = starts.peek().map_or(data.len(), |i| i - 3);
        while end > at && data[end - 1] == 0 {
            end -= 1;
        }
        Some(&data[at..end])
    })
    .filter(|nal| !nal.is_empty())
}

/// Entrée dans un flux H.264 dont les groupes d’images restent ouverts. Ses
/// paramètres précèdent une image codée seule qui n’est pas une image IDR.
pub(super) fn open_entry(codec: Codec, data: &[u8]) -> bool {
    let mut found = 0u8;
    for nal in units(data).take_while(|_| codec == Codec::Avc) {
        match (nal[0] & 31, nal) {
            (7, _) => found |= 1,
            (8, _) => found |= 2,
            (1 | 2, [_, a, b, ..]) => {
                // Un premier bloc nul tient sur un bit, puis le type de
                // tranche sur sept bits au plus.
                let bits = u16::from_be_bytes([*a, *b]) << 1;
                let zeros = bits.leading_zeros();
                let kind = |n: u32| (bits >> (15 - 2 * n)) - 1;
                let intra = a & 0x80 != 0 && zeros <= 3 && matches!(kind(zeros) % 5, 2 | 4);
                return found == 3 && intra;
            }
            (1..=5, _) => return false,
            _ => {}
        }
    }
    false
}

impl Parameters {
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn process(&mut self, pes: &mut PesBuf, waiting: bool) -> bool {
        if matches!(pes.codec, Codec::Aac | Codec::Mpeg2) {
            return false;
        }
        let track = (pes.pid, pes.codec);
        if self.track != Some(track) {
            self.track = Some(track);
            self.bytes.clear();
        }
        let mut params = Vec::new();
        let mut found = 0u8;
        let mut key = false;
        for nal in units(&pes.data) {
            let bit = match pes.codec {
                Codec::Avc => match nal[0] & 31 {
                    7 => 1,
                    8 => 2,
                    5 => {
                        key = true;
                        break;
                    }
                    1..=4 => break,
                    _ => continue,
                },
                Codec::Hevc => match (nal[0] >> 1) & 63 {
                    32 => 4,
                    33 => 1,
                    34 => 2,
                    16..=21 => {
                        key = true;
                        break;
                    }
                    0..=31 => break,
                    _ => continue,
                },
                Codec::Aac | Codec::Mpeg2 => unreachable!(),
            };
            if nal.len() < 2 || params.len() + 4 + nal.len() > MAX_HEADERS {
                self.bytes.clear();
                return false;
            }
            params.extend([0, 0, 0, 1]);
            params.extend(nal);
            found |= bit;
        }
        if found != 0 {
            // Une reconfiguration partielle interdit de combiner les époques.
            self.bytes.clear();
            if key && found == if pes.codec == Codec::Avc { 3 } else { 7 } {
                self.bytes = params;
            }
            return false;
        }
        if waiting
            && key
            && !self.bytes.is_empty()
            && pes.data.len() + self.bytes.len() <= super::MAX_PES
        {
            let mut data = self.bytes.clone();
            data.append(&mut pes.data);
            pes.data = data;
            true
        } else {
            false
        }
    }
}

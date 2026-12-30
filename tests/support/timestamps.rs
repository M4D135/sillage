fn shift_pts(bytes: &mut [u8], delta: u64) {
    let ticks = ((bytes[0] as u64 >> 1 & 7) << 30)
        | ((bytes[1] as u64) << 22)
        | ((bytes[2] as u64 >> 1) << 15)
        | ((bytes[3] as u64) << 7)
        | (bytes[4] as u64 >> 1);
    let t = (ticks + delta) % (1 << 33);
    bytes[0] = (bytes[0] & 0xf1) | ((t >> 29) as u8 & 14);
    bytes[1] = (t >> 22) as u8;
    bytes[2] = (t >> 14) as u8 | 1;
    bytes[3] = (t >> 7) as u8;
    bytes[4] = (t << 1) as u8 | 1;
}

pub fn shift_transport(raw: &mut [u8], delta: u64) {
    for p in raw.chunks_exact_mut(188) {
        let has_adaptation = p[3] & 0x20 != 0;
        if has_adaptation && p[4] >= 7 && p[5] & 16 != 0 {
            let mut field = [0u8; 8];
            field[2..].copy_from_slice(&p[6..12]);
            let pcr = u64::from_be_bytes(field);
            let base = ((pcr >> 15) + delta) % (1 << 33);
            p[6..12].copy_from_slice(&((base << 15) | (pcr & 32767)).to_be_bytes()[2..]);
        }
        let start = if has_adaptation { 5 + p[4] as usize } else { 4 };
        if p[1] & 64 != 0 && p[start..].starts_with(&[0, 0, 1]) {
            if p[start + 7] & 128 != 0 {
                shift_pts(&mut p[start + 9..start + 14], delta);
            }
            if p[start + 7] & 64 != 0 {
                shift_pts(&mut p[start + 14..start + 19], delta);
            }
        }
    }
}

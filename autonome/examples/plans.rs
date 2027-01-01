use std::io::{self, Write};
use vibe_autonome::{Mpeg2, Visual};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut mpeg = Mpeg2::default();
    let mut visual = Visual::default();
    let codec = std::env::args().nth(1).ok_or("codec attendu")?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (i, p) in std::env::args().skip(2).enumerate() {
        let a = std::fs::read(p)?;
        let image = match codec.as_str() {
            "mpeg2" => mpeg.decode_view(&a),
            "mpeg4" => visual.decode_view(&a),
            _ => return Err("codec inconnu".into()),
        }
        .map_err(|why| format!("image {i} {why}"))?;
        for plane in image.rows() {
            for row in plane {
                out.write_all(row)?;
            }
        }
    }
    out.flush()?;
    Ok(())
}

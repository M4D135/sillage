#![forbid(unsafe_code)]
use std::io::{BufWriter,Write};
use vibe_lib_core::{Input,Inventory,LocalFile,TrackKind};
fn main() -> Result<(),Box<dyn std::error::Error>>{
 let file=LocalFile(std::env::args_os().nth(1).unwrap().to_string_lossy().to_string());
 let (media,width)=Inventory::read_for_tv(&file)?;
 let id=media.choice(TrackKind::Audio).unwrap().id;
 let audio=Input::seekable(&file,TrackKind::Audio,id,0)?.unwrap();
 let mut out=BufWriter::new(std::io::stdout().lock());
 audio.audio_bus::<8>(width,|hz, data| {
  assert_eq!(hz,48000);
  for block in data{
    for sample in &block[..width] {out.write_all(&sample.to_le_bytes())?;}
  }
  Ok(true)
 })?;
 out.flush()?;
 Ok(())
}

#![forbid(unsafe_code)]
use std::{io::{self,Write,BufWriter},env,fs};
use rust_h264::{decoder::OrderedDecoder,nal::parse_annex_b};
use rust_h265::{Decoder,PixelData,Frame};
fn hevc_planes(f:&Frame, out:&mut impl Write) -> io::Result<()>{
    for plane in [&f.y,&f.u,&f.v] {
        match plane {
            PixelData::U8(data)=>out.write_all(data)?,
            PixelData::U16(data)=>for sample in data {out.write_all(&sample.to_le_bytes())?}
        }
    }
    Ok(())
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let path=env::args().nth(1).unwrap();
 let file=fs::read(&path)?;
 let mut out=BufWriter::new(io::stdout().lock());
 let mut images=0;
 if path.ends_with(".h264"){
    let mut dec=OrderedDecoder::<()>::with_max_depth(16);
    let mut emit=|frame:&rust_h264::decoder::Frame|->io::Result<()>{
        for yuv in [&frame.y,&frame.u,&frame.v] {out.write_all(yuv)?}
        images+=1;Ok(())
    };
    for n in &parse_annex_b(&file) {
        for frame in dec.decode_nal(n)?.iter(){emit(frame)?;}
    }
    for frame in dec.flush().iter(){emit(frame)?}
 }else{
    let mut dec=Decoder::new().with_display_order().with_threads(1);
    for n in &rust_h265::parse_annex_b(&file){
        dec.decode_nal(n)?;
        while let Some(frame)=dec.next_output(){hevc_planes(&frame,&mut out)?;images+=1}
    }
    while let Some(frame)=dec.flush(){hevc_planes(&frame,&mut out)?;images+=1}
 }
 out.flush()?;
 eprintln!("{images}");
 Ok(())
}

#![forbid(unsafe_code)]
use std::{time::{Duration,Instant},sync::Arc,thread,env,path::PathBuf};
use vibe_lib::{LocalFile,Player,Source,Settings,State};
fn main()->vibe_lib::Result<()>{
    let args:Vec<_>=env::args_os().collect();
    let hardware=args[2]=="auto";
    let origin=Instant::now();
    let t=thread::current();
    let p=Player::open(Source::File(Arc::new(LocalFile(PathBuf::from(&args[1])))),
        Settings{hardware,silent:true,..Default::default()},move || t.unpark())?;
    let mut buffer=Vec::<u32>::new();
    let mut frames=Vec::with_capacity(256);
    let mut chip=0;
    loop {
        let state=p.state();
        if let Some(pic)=p.picture(){
            let size=pic.width()*pic.height();
            if buffer.len()!=size {buffer.resize(size,0);}
            pic.write_rgba(&mut buffer)?;
            std::hint::black_box(&buffer);
            frames.push(origin.elapsed().as_micros());
            chip+=usize::from(pic.from_hardware());
        }
        if state==State::Failed {eprintln!("{:?}",p.failure());std::process::exit(2)}
        if state==State::Ended {break}
        if origin.elapsed()>Duration::from_secs(30){std::process::exit(3)}
        thread::park_timeout(Duration::from_millis(10));
    }
    let s=p.stats();
    println!("{} {} {} {} {}",frames.len(),s.shown,s.skipped,chip,buffer.len());
    for x in frames {println!("{x}");}
    Ok(())
}

#![forbid(unsafe_code)]
use std::{time::{Duration,Instant},sync::Arc,thread,env,path::PathBuf};
use vibe_lib::{LocalFile,Player,Source,Settings,State};
fn main()->vibe_lib::Result<()>{
    let t=thread::current();
    let p=Player::open(Source::File(Arc::new(LocalFile(PathBuf::from(env::args_os().nth(1).unwrap())))),
        Settings{silent:true,..Default::default()},move || t.unpark())?;
    let mut buffer=vec![0u32;640*360];
    let mut last=-1;
    let mut changed=0;
    let mut pull=|goal:i32,limit:u64,all:bool| -> vibe_lib::Result<()>{
        let start=Instant::now();
        let initial=last;
        let begin=changed;
        let mut first=-1;
        let mut hit=0;
        while start.elapsed()<Duration::from_millis(limit){
            if p.state()==State::Failed || p.state()==State::Ended {break;}
            if let Some(pic)=p.picture(){
                pic.write_rgba(&mut buffer)?;
                let gray=|x:usize| (buffer[640*180+x*64+32]&255)>128;
                assert!(!gray(0)&&gray(9));
                let n=(0..8).fold(0,|v,i|v+((gray(i+1) as i32)<<i));
                if first<0 {first=n;}
                if n!=last {changed+=1;}
                last=n;
                if !all && ((goal<0 && n!=initial)||(goal>=0 && n>=goal && n<=goal+1)){
                    hit=start.elapsed().as_micros();break;
                }
            }
            thread::park_timeout(Duration::from_millis(2));
        }
        println!("{goal} {first} {last} {hit} {}",changed-begin);
        Ok(())
    };
    pull(-1,5000,false)?;
    pull(-2,320,true)?;
    p.pause(true);
    pull(-3,160,true)?;
    pull(-4,320,true)?;
    p.pause(false);
    pull(-5,3000,false)?;
    for goal in [70,130,25]{
        p.seek(goal*40);
        pull(goal as i32,3000,false)?;
    }
    Ok(())
}

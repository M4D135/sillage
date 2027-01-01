from pathlib import Path
src=Path('vibe-lib/tools/perf-vlc.c').read_text()
i=src.index('static void display(')
src=src[:i]+'''static uint64_t times[512];
static void display(void *opaque, void *picture) {
    (void)opaque;
    uint64_t now = monotonic_ns();
    unsigned idx=presented++;
    if (idx<512) times[idx]=(now-origin)/1000;
    recycle(picture);
}
int main(int argc, char **argv) {
    if (argc!=4) return 2;
    height=atoi(argv[3]);
    width=height*16/9;
    if(height!=1080 && height!=2160) return 2;
    int cpu=argv[2][0]=='c';
    origin=monotonic_ns();
    const char *args[]={"--ignore-config","--no-metadata-network-access","--quiet",
       "--no-audio","--no-spu","--no-video-title-show","--no-osd","--codec=avcodec,none","--avcodec-hw=none"};
    libvlc_instance_t *vlc=libvlc_new(cpu?9:7,args);
    if(!vlc)return 3;
    libvlc_media_t *m=libvlc_media_new_path(vlc,argv[1]);
    if(!m)return 4;
    libvlc_media_player_t *p=libvlc_media_player_new_from_media(m);
    if(!p)return 5;
    libvlc_video_set_callbacks(p,lock,unlock,display,NULL);
    libvlc_video_set_format(p,"RV32",width,height,width*4);
    if(libvlc_media_player_play(p))return 6;
    libvlc_state_t state=libvlc_NothingSpecial;
    while ((monotonic_ns()-origin)<30000000000ULL) {
        usleep(10000);
        state=libvlc_media_player_get_state(p);
        if(state==libvlc_Ended || state==libvlc_Error)break;
    }
    libvlc_media_stats_t stats={0};
    libvlc_media_get_stats(m,&stats);
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    libvlc_release(vlc);
    recycle(NULL);
    printf("%u %u %d -1 %u\\n",presented,delivered,stats.i_lost_pictures,width*height);
    for(unsigned i=0;i<presented && i<512;++i)printf("%llu\\n",(unsigned long long)times[i]);
    return state!=libvlc_Ended;
}
'''
Path('vlc.c').write_text(src)

from pathlib import Path
src=Path('vlc.c').read_text()
a=src.index('static uint64_t times')
b=src.index('int main(',a)
f=src[:a]+'''static _Atomic int last=-1;
static _Atomic unsigned changes;
static void display(void *opaque, void *picture) {
    (void)opaque;
    const unsigned char *pixels=picture;
    int n=0;
    for(unsigned i=0;i<10;i++){
        int v=pixels[4*(640*180+i*64+32)]>128;
        if((!i && v) || (i==9 && !v))abort();
        if(i>0 && i<9)n|=v<<(i-1);
    }
    if(atomic_exchange(&last,n)!=n) changes++;
    presented++;
    recycle(picture);
}
static void pull(int goal, int limit, int all){
    uint64_t start=monotonic_ns(), hit=0;
    int init=last,first=-1;
    unsigned begin=changes,count=presented;
    while(monotonic_ns()-start < (uint64_t)limit*1000000){
        int n=last;
        if(presented!=count) {
            if(first<0) first=n;
            if(!all && ((goal<0&&n!=init)||(goal>=0 && n>=goal && n<=goal+1))){
                hit=(monotonic_ns()-start)/1000;break;
            }
        }
        usleep(1000);
    }
    printf("%d %d %d %llu %u\\n",goal,first,(int)last,(unsigned long long)hit,changes-begin);
}
int main(int argc,char **argv){
    if(argc!=2)return 2;
    width=640;height=360;int cpu=0;
'''+src[src.index('    origin=monotonic_ns();'):src.index('    libvlc_state_t state')]+'''
    pull(-1,5000,0);
    pull(-2,320,1);
    libvlc_media_player_set_pause(p,1);
    pull(-3,160,1);
    pull(-4,320,1);
    libvlc_media_player_set_pause(p,0);
    pull(-5,3000,0);
    int target[]={70,130,25};
    for(int k=0;k<3;k++){
       libvlc_media_player_set_time(p,target[k]*40);
       pull(target[k],3000,0);
    }
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    libvlc_release(vlc);recycle(NULL);return 0;
}
'''
Path('nav.c').write_text(f)

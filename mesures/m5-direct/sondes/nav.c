// Référence externe indépendante. Sortie RV32, sans affichage.
#include <vlc/vlc.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <stdatomic.h>
#include <time.h>
#ifdef _WIN32
#include <windows.h>
#include <malloc.h>
#else
#include <unistd.h>
#endif

// Même origine monotone et même unité pour les témoins Mac, Linux et Windows.
static uint64_t monotonic_ns(void) {
#ifdef _WIN32
    LARGE_INTEGER ticks, hz;
    if (!QueryPerformanceFrequency(&hz) || !QueryPerformanceCounter(&ticks)) abort();
    uint64_t count = (uint64_t)ticks.QuadPart, freq = (uint64_t)hz.QuadPart;
    return (count / freq) * 1000000000ULL + (count % freq) * 1000000000ULL / freq;
#else
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) abort();
    return (uint64_t)now.tv_sec * 1000000000ULL + (uint64_t)now.tv_nsec;
#endif
}

#ifdef SILLAGE_DATES
extern int64_t mdate(void);
#endif
static unsigned width, height;
static _Atomic unsigned delivered, presented;
static uint64_t origin;
// Réutiliser le RV32 libéré par la présentation, comme la sortie Rust.
// Un verrouillage concurrent reçoit son propre tampon jusqu'à display().
static _Atomic(void *) available;
static void recycle(void *picture) {
    void *old = atomic_exchange(&available, picture);
#ifdef _WIN32
    _aligned_free(old);
#else
    free(old);
#endif
}
static void *lock(void *opaque, void **plane) {
    (void)opaque;
    *plane = atomic_exchange(&available, NULL);
    if (!*plane) {
#ifdef _WIN32
        *plane = _aligned_malloc(width * height * 4, 64);
        if (!*plane) abort();
#else
        if (posix_memalign(plane, 64, width * height * 4)) abort();
#endif
    }
    return *plane;
}
static void unlock(void *opaque, void *picture, void *const *planes) {
    (void)opaque; (void)picture; (void)planes;
    delivered++;
}
static _Atomic int last=-1;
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
    printf("%d %d %d %llu %u\n",goal,first,(int)last,(unsigned long long)hit,changes-begin);
}
int main(int argc,char **argv){
    if(argc!=2)return 2;
    width=640;height=360;int cpu=0;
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

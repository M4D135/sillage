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
static uint64_t times[512];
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
    printf("%u %u %d -1 %u\n",presented,delivered,stats.i_lost_pictures,width*height);
    for(unsigned i=0;i<presented && i<512;++i)printf("%llu\n",(unsigned long long)times[i]);
    return state!=libvlc_Ended;
}

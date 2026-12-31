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
static void display(void *opaque, void *picture) {
    (void)opaque;
    uint64_t now = monotonic_ns();
#ifdef SILLAGE_DATES
    fprintf(stderr, "@m %lld\n", (long long)mdate());
#endif
    unsigned n = ++presented;
    if (n==1 || n==10 || n==185 || n==200) {
        printf("%u %llu\n", n, (unsigned long long)((now-origin)/1000));
        fflush(stdout);
    }
    recycle(picture);
}
int main(int argc, char **argv) {
    if (argc!=4) return 2;
    height = atoi(argv[2]);
    if (height!=720 && height!=1080 && height!=2160) return 2;
    width = height*16/9;
    origin = monotonic_ns();
    const char *args[]={"--ignore-config","--no-metadata-network-access","--quiet",
        "--no-audio","--no-spu","--no-video-title-show","--no-osd","--avcodec-hw=none",
#ifdef SILLAGE_DATES
        "--video-filter=chronoimage",
#endif
        "--no-drop-late-frames","--no-skip-frames"};
    libvlc_instance_t *vlc=libvlc_new(sizeof(args)/sizeof(*args),args);
    if (!vlc) return 3;
    libvlc_media_t *m=libvlc_media_new_path(vlc,argv[1]);
    if (!m) return 4;
    libvlc_media_add_option(m,":codec=avcodec,none");
    libvlc_media_player_t *p=libvlc_media_player_new_from_media(m);
    if (!p) return 5;
    libvlc_video_set_callbacks(p,lock,unlock,display,NULL);
    libvlc_video_set_format(p,"RV32",width,height,width*4);
    if (libvlc_media_player_set_rate(p,atof(argv[3])) || libvlc_media_player_play(p)) return 6;
    libvlc_state_t state=libvlc_NothingSpecial;
    uint64_t playing = monotonic_ns();
    while ((monotonic_ns()-playing)<60000000000ULL) {
#ifdef _WIN32
        Sleep(10);
#else
        usleep(10000);
#endif
        state=libvlc_media_player_get_state(p);
        if (state==libvlc_Ended || state==libvlc_Error) break;
    }
#ifdef _WIN32
    // L'événement de fin peut précéder le dernier rappel. Laisser quatre
    // périodes au lecteur avant stop(), après la fenêtre CPU 10–185.
    if (state == libvlc_Ended) {
        unsigned before = presented;
        Sleep(160);
        printf("drain %u %u\n", before, (unsigned)presented);
    }
#endif
    libvlc_media_stats_t stats={0};
    libvlc_media_get_stats(m,&stats);
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    libvlc_release(vlc);
    recycle(NULL);
    printf("fin %u %u %d\n",presented,delivered,stats.i_decoded_video);
    return state!=libvlc_Ended;
}

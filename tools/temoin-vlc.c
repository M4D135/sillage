// Banc de comparaison uniquement, compilé à part. Aucune sortie écran ou son.
#include <vlc/vlc.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <unistd.h>

#include <stdatomic.h>
static _Atomic unsigned delivered;
static unsigned first, final;
static unsigned images, flashes, pulses;
static int white;
static unsigned text_frames,first_text,last_text;
static int inspect_text;
static uint64_t frames, last;
static void *lock(void *opaque, void **plane) {
    (void)opaque;
    if (posix_memalign(plane,64,320*192*4)) abort();
    return *plane;
}
static void unlock(void *opaque, void *picture, void *const *planes) {
    (void)opaque; (void)picture; (void)planes;
    delivered++;
}
static void display(void *opaque, void *picture) {
    (void)opaque;
    uint8_t *rgb=picture;
    size_t i=(320*96+160)*4;
    int bright=rgb[i]>220 && rgb[i+1]>220 && rgb[i+2]>220;
    if (bright && !white) {
        if (!flashes++) first=images+1;
        final=images+1;
    }
    if (inspect_text && !bright) {
        unsigned lit=0;
        for (size_t j=320*96*4;j<320*192*4;j+=4)
            if (rgb[j]>180 && rgb[j+1]>180 && rgb[j+2]>180) lit++;
        if (lit>=5) {
            if (!text_frames++) first_text=images+1;
            last_text=images+1;
        }
    }
    free(picture);
    white=bright;
    images++;
}
static void play(void *opaque, const void *buf, unsigned n, int64_t pts) {
    (void)opaque; (void)pts;
    const int16_t *pcm=buf;
    for (unsigned i=0;i<n;i++,frames++) {
        if (abs(pcm[i*2])>=8192 && (!pulses || frames-last>4800)) {
            pulses++;
            last=frames;
        }
    }
}
int main(int argc,char **argv) {
    inspect_text=getenv("SILLAGE_TEXT")!=NULL;
    if (argc<2 || argc>3) return 2;
    const char *args[]={"--ignore-config","--no-plugins-cache","--no-metadata-network-access",
        "--no-video-title-show","--no-osd","--avcodec-hw=none",getenv("SILLAGE_DIAG")?"--verbose=2":"--quiet"};
    libvlc_instance_t *vlc=libvlc_new(sizeof(args)/sizeof(*args),args);
    if (!vlc) return 3;
    libvlc_media_t *m=libvlc_media_new_path(vlc,argv[1]);
    if (!m) return 4;
    if (argc==3) libvlc_media_add_option(m,argv[2]);
    if (getenv("SILLAGE_SOFT")) libvlc_media_add_option(m,":codec=avcodec,webvtt,ttml");
    libvlc_media_player_t *p=libvlc_media_player_new_from_media(m);
    if (!p) return 5;
    libvlc_video_set_callbacks(p,lock,unlock,display,NULL);
    libvlc_video_set_format(p,"RV32",320,192,320*4);
    libvlc_audio_set_callbacks(p,play,NULL,NULL,NULL,NULL,NULL);
    libvlc_audio_set_format(p,"S16N",48000,2);
    if (libvlc_media_player_play(p)) return 6;
    int max_spu=0;
    libvlc_state_t state=libvlc_NothingSpecial;
    for (int i=0;i<2000;i++){
        usleep(10000);
        state=libvlc_media_player_get_state(p);
        if (inspect_text) {
            int n=libvlc_video_get_spu_count(p);
            if (n>max_spu) max_spu=n;
        }
        if (state==libvlc_Ended || state==libvlc_Error) break;
    }
    libvlc_media_stats_t stats={0};
    libvlc_media_get_stats(m,&stats);
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    if (inspect_text) {
        printf("%s\t%s\t%s\t%u\t%u\t%d\t%u\t%u\t%u\t%llu\n",argv[1],argc==3?argv[2]:"-",
            state==libvlc_Ended?"ended":state==libvlc_Error?"error":"timeout",
            images,flashes,max_spu,text_frames,first_text,last_text,(unsigned long long)last);
    } else printf("%s\t%s\t%s\t%d\t%u\t%u\t%u\t%llu\t%u\t%u\t%u\n",argv[1],argc==3?argv[2]:"-",
        state==libvlc_Ended?"ended":state==libvlc_Error?"error":"timeout",
        stats.i_decoded_video,images,flashes,pulses,(unsigned long long)frames,delivered,first,final);
    libvlc_release(vlc);
    return state!=libvlc_Ended;
}

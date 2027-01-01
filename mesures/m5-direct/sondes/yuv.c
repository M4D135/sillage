// Contrôle externe des pixels YUV par libVLC. L'encodeur en aval du filtre
// n'alimente jamais la comparaison. Sa sortie est jetée.
#include <vlc/vlc.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
    if (argc != 3 || (strcmp(argv[2], "8") && strcmp(argv[2], "10"))) return 1;
    const char *args[] = {"--ignore-config", "--avcodec-hw=none", "--codec=avcodec,none",
        "--avcodec-threads=1", "--verbose=2", "--no-audio", "--no-spu", "--no-metadata-network-access",
        "--no-drop-late-frames", "--no-skip-frames"};
    libvlc_instance_t *vlc = libvlc_new(sizeof(args)/sizeof(*args), args);
    if (!vlc) return 2;
    libvlc_media_t *m = libvlc_media_new_path(vlc, argv[1]);
    if (!m) return 3;
    libvlc_media_add_option(m, ":codec=avcodec,none");
    libvlc_media_add_option(m, strstr(argv[1],".hevc") ? ":demux=hevc" : ":demux=h264");
    libvlc_media_add_option(m, argv[2][0]=='8' ?
        ":sout=#transcode{vcodec=I420,vfilter=plans}:std{access=file,mux=raw,dst=/dev/null}" :
        ":sout=#transcode{vcodec=I0AL,vfilter=plans}:std{access=file,mux=raw,dst=/dev/null}");
    libvlc_media_player_t *p = libvlc_media_player_new_from_media(m);
    if (!p || libvlc_media_player_play(p)) return 4;
    libvlc_state_t state;
    do {
        usleep(10000);
        state = libvlc_media_player_get_state(p);
    } while (state != libvlc_Ended && state != libvlc_Error);
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    libvlc_release(vlc);
    return state != libvlc_Ended;
}

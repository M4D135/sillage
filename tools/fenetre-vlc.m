// Témoin de laboratoire uniquement. Le lecteur Sillage ne lie ni ce fichier ni libVLC.
#import <AppKit/AppKit.h>
#include <vlc/vlc.h>
#include <time.h>

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    int h = atoi(argv[2]);
    if (h != 720 && h != 1080 && h != 2160) return 2;
    // Même fenêtre Retina que Sillage. Le décodeur conserve la définition source.
    int viewHeight = h == 2160 ? 1080 : h;
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        NSWindow *win = [[NSWindow alloc]
            initWithContentRect:NSMakeRect(0,0,viewHeight*8/9,viewHeight/2)
            styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskResizable
            backing:NSBackingStoreBuffered defer:NO];
        win.title = @"libVLC · mesure locale";
        [win center];
        [win orderFrontRegardless];
        NSView *view = win.contentView;
        const char *args[] = {
            "--ignore-config", "--no-metadata-network-access", "--quiet", "--stats",
            "--no-spu", "--no-video-title-show", "--no-osd", "--avcodec-hw=none",
            "--no-drop-late-frames", "--no-skip-frames",
#ifdef SILLAGE_DATES
            "--video-filter=chronoimage", "--vout=chronovideo", "--aout=chronoson"
#else
            "--vout=macosx", "--aout=auhal"
#endif
        };
        libvlc_instance_t *vlc = libvlc_new(sizeof args / sizeof *args, args);
        if (!vlc) return 3;
        libvlc_media_t *m = libvlc_media_new_path(vlc, argv[1]);
        if (!m) return 4;
        libvlc_media_add_option(m, ":codec=avcodec,none");
        libvlc_media_player_t *p = libvlc_media_player_new_from_media(m);
        if (!p) return 5;
        libvlc_media_player_set_nsobject(p, (__bridge void *)view);
        if (libvlc_media_player_play(p)) return 6;
        uint64_t origin = clock_gettime_nsec_np(CLOCK_MONOTONIC);
        __block libvlc_media_stats_t best = {0};
        __block BOOL playing = NO, displayed = NO;
        __block int sound = -1;
        __block int64_t last = 0;
        [NSTimer scheduledTimerWithTimeInterval:0.02 repeats:YES block:^(NSTimer *timer) {
            libvlc_state_t state = libvlc_media_player_get_state(p);
            libvlc_media_stats_t stats = {0};
            if (libvlc_media_get_stats(m, &stats) && stats.i_displayed_pictures >= best.i_displayed_pictures)
                best = stats;
            int64_t position = libvlc_media_player_get_time(p);
            if (position > last) last = position;
            if (state == libvlc_Playing && !playing) {
                playing = YES;
                puts("start");
                fflush(stdout);
            }
            if (playing && !displayed && view.subviews.count > 0 && best.i_displayed_pictures > 0) {
                NSSize size = [view convertSizeToBacking:view.bounds.size];
                printf("window %.0f %.0f\n", size.width, size.height);
                fflush(stdout);
                displayed = win.isVisible;
                sound = libvlc_audio_get_mute(p);
            }
            if (state == libvlc_Ended || state == libvlc_Error ||
                clock_gettime_nsec_np(CLOCK_MONOTONIC) - origin > 90000000000ULL) {
                [timer invalidate];
                printf("fin %d %d %d %d %d %d %d %d %lld\n", best.i_displayed_pictures,
                       best.i_decoded_video, best.i_lost_pictures, best.i_decoded_audio,
                       best.i_played_abuffers, best.i_lost_abuffers, displayed, sound, (long long)last);
                fflush(stdout);
                // Ne pas bloquer le fil AppKit pendant la libération de la vue OpenGL.
                dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
                    libvlc_media_player_stop(p);
                    libvlc_media_player_release(p);
                    libvlc_media_release(m);
                    libvlc_release(vlc);
                    exit(state == libvlc_Ended ? 0 : 7);
                });
            }
        }];
        [NSApp run];
    }
    return 8;
}

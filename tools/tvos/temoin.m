// Témoin de laboratoire uniquement. Ce programme séparé n'est pas lié à Sillage.
#import <UIKit/UIKit.h>
#include <vlc/vlc.h>
#include <stdatomic.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

static unsigned height, width;
static _Atomic unsigned delivered, presented;
static _Atomic(void *) available;
static double cpu[2];
static uint64_t stamp[2], first;

static double usage(struct rusage *r) {
    if (getrusage(RUSAGE_SELF, r)) abort();
    return r->ru_utime.tv_sec + r->ru_stime.tv_sec +
           (r->ru_utime.tv_usec + r->ru_stime.tv_usec) * 1e-6;
}
static uint64_t now(void) { return clock_gettime_nsec_np(CLOCK_MONOTONIC); }

static void *take(void *opaque, void **plane) {
    (void)opaque;
    *plane = atomic_exchange(&available, NULL);
    if (!*plane && posix_memalign(plane, 64, width * height * 4)) abort();
    return *plane;
}
static void release_frame(void *opaque, void *picture, void *const *planes) {
    (void)opaque; (void)picture; (void)planes;
    delivered++;
}
static void show(void *opaque, void *picture) {
    (void)opaque;
    unsigned n = ++presented;
    if (n == 1) first = now();
    if (n == 10 || n == 185) {
        struct rusage r;
        cpu[n == 185] = usage(&r);
        stamp[n == 185] = now();
    }
    if (n % 25 == 0) {
        printf("PROGRESS libVLC %u/200\n", n);
        fflush(stdout);
    }
    free(atomic_exchange(&available, picture));
}

static int play(NSString *file) {
    NSString *path = [NSBundle.mainBundle.bundlePath stringByAppendingPathComponent:file];
    const char *args[] = {"--ignore-config", "--no-metadata-network-access", "--quiet",
        "--no-audio", "--no-spu", "--no-video-title-show", "--no-osd", "--avcodec-hw=none",
        "--no-drop-late-frames", "--no-skip-frames"};
    struct rusage r;
    double begin = usage(&r);
    uint64_t start = now();
    libvlc_instance_t *vlc = libvlc_new(sizeof(args)/sizeof(*args), args);
    if (!vlc) return 2;
    libvlc_media_t *m = libvlc_media_new_path(vlc, path.fileSystemRepresentation);
    if (!m) return 3;
    libvlc_media_add_option(m, ":codec=avcodec,none");
    libvlc_media_player_t *p = libvlc_media_player_new_from_media(m);
    if (!p) return 4;
    libvlc_video_set_callbacks(p, take, release_frame, show, NULL);
    libvlc_video_set_format(p, "RV32", width, height, width * 4);
    if (libvlc_media_player_play(p)) return 5;
    libvlc_state_t state;
    do {
        usleep(10000);
        state = libvlc_media_player_get_state(p);
    } while (state != libvlc_Ended && state != libvlc_Error);
    libvlc_media_stats_t stats = {0};
    libvlc_media_get_stats(m, &stats);
    libvlc_media_player_stop(p);
    libvlc_media_player_release(p);
    libvlc_media_release(m);
    libvlc_release(vlc);
    free(atomic_exchange(&available, NULL));
    double wall = (now()-start)*1e-9, total = usage(&r)-begin;
    if (state != libvlc_Ended || presented < 185 || stamp[1] <= stamp[0]) {
        printf("ERREUR état %d, %u présentations, %u sorties\n", (int)state,presented,delivered);
        return 6;
    }
    NSDictionary *report = @{
        @"player": @"libVLC", @"version": @(libvlc_get_version()), @"media": file,
        @"mode": @"paced", @"platform": @"tvos", @"size": @[@(width),@(height)],
        @"frames": @(atomic_load(&presented)), @"unlocked": @(atomic_load(&delivered)),
        @"internal": @(stats.i_decoded_video), @"lost_pictures": @(stats.i_lost_pictures),
        @"cpu_10_185_s": @(cpu[1]-cpu[0]), @"fps_10_185": @(175e9/(stamp[1]-stamp[0])),
        @"first_us": @((first-start)/1000), @"cpu_s": @(total),
        @"wall_s": @(wall), @"rss_bytes": @(r.ru_maxrss)
    };
    NSData *encoded = [NSJSONSerialization dataWithJSONObject:report options:0 error:nil];
    printf("SILLAGE %.*s\n", (int)encoded.length, (const char *)encoded.bytes);
    return 0;
}

@interface Witness : UIResponder <UIApplicationDelegate>
@property(nonatomic,strong) UIWindow *window;
@end
@implementation Witness
- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)opts {
    (void)opts;
    NSArray<NSString *> *args = NSProcessInfo.processInfo.arguments;
    if (args.count != 4 || ![args[2] isEqualToString:@"paced"]) return NO;
    NSString *name = args[1];
    if (![name isEqualToString:name.lastPathComponent]) return NO;
    height = [[name componentsSeparatedByString:@"-"].lastObject intValue];
    if (height != 720 && height != 1080 && height != 2160) return NO;
    width = height * 16 / 9;
    if ([args[3] isEqualToString:@"visible"]) {
        self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
        UIViewController *ctrl = [UIViewController new];
        UILabel *label = [UILabel new];
        label.textColor = UIColor.whiteColor;
        label.backgroundColor = UIColor.blackColor;
        label.textAlignment = NSTextAlignmentCenter;
        label.text = [@"Sillage   ·   Test libVLC   ·   " stringByAppendingString:name];
        ctrl.view = label;
        self.window.rootViewController = ctrl;
        [self.window makeKeyAndVisible];
        [NSTimer scheduledTimerWithTimeInterval:0.5 repeats:YES block:^(NSTimer *timer) {
            (void)timer;
            label.text = [NSString stringWithFormat:@"Test libVLC   ·   %@   ·   %u / 200 images", name, presented];
        }];
    } else {
        [application beginBackgroundTaskWithExpirationHandler:^{exit(7);}];
    }
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        @autoreleasepool {
            printf("BEGIN libVLC %s\n", libvlc_get_version());
            fflush(stdout);
            int code = play(name);
            if (code) printf("ERREUR libVLC %d\n", code);
            fflush(stdout);
            exit(code);
        }
    });
    return YES;
}
@end
int main(int argc, char **argv) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(Witness.class)); }
}

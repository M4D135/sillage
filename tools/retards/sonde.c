// Banc externe libVLC 3.0.x. Jamais lié au lecteur Rust.
// Une seule piste de chaque type par processus, aucun accès aux autres applis.
#include <vlc_common.h>
#include <vlc_plugin.h>
#include <vlc_modules.h>
#include <vlc_aout.h>
#include <vlc_block.h>
#include <vlc_filter.h>
#include <vlc_vout_display.h>
#include <vlc_mtime.h>

#ifdef __APPLE__
static int video_open(vlc_object_t *);
static void video_close(vlc_object_t *);
static int audio_open(vlc_object_t *);
static void audio_close(vlc_object_t *);
#endif
static int identify_open(vlc_object_t *);

vlc_module_begin()
    set_description("Sillage timing probe (libVLC only)")
#ifdef __APPLE__
    set_capability("vout display", 1000)
    add_shortcut("chronovideo")
    set_callbacks(video_open, video_close)
    add_submodule()
    set_capability("audio output", 0)
    add_shortcut("chronoson")
    set_callbacks(audio_open, audio_close)
    add_submodule()
#endif
    set_capability("video filter", 0)
    add_shortcut("chronoimage")
    set_callbacks(identify_open, NULL)
vlc_module_end()

#ifdef __APPLE__
static module_t *video, *audio;
static void (*display_frame)(vout_display_t *, picture_t *, subpicture_t *);
static int (*start_audio)(audio_output_t *, audio_sample_format_t *);
static void (*play_audio)(audio_output_t *, block_t *);

static void display(vout_display_t *out, picture_t *pic, subpicture_t *sub) {
    const int64_t due = pic->date;
    const int64_t at = mdate();
    display_frame(out, pic, sub);
    fprintf(stderr, "@v %lld %lld %lld\n", (long long)due, (long long)at, (long long)mdate());
}
static int video_open(vlc_object_t *obj) {
    if (video) return VLC_EGENERIC;
    const char *target = "caopengllayer";
    video = module_need(obj, "vout display", target, true);
    if (!video) return VLC_EGENERIC;
    vout_display_t *v = (vout_display_t *)obj;
    display_frame = v->display;
    v->display = display;
    fprintf(stderr, "@out %s %.4s\n", module_get_object(video), (const char *)&v->fmt.i_chroma);
    return VLC_SUCCESS;
}
static void video_close(vlc_object_t *obj) {
    ((vout_display_t *)obj)->display = display_frame;
    module_unneed(obj, video);
    video = NULL;
}

#endif

static picture_t *identify(filter_t *filter, picture_t *pic) {
    (void)filter;
    const video_format_t *f = &pic->format;
    const plane_t *p = &pic->p[0];
    const unsigned w = f->i_visible_width, h = f->i_visible_height;
    // 256 points en luminance. Le banc refuse toute collision ou image inconnue.
    uint64_t id = 14695981039346656037ULL;
    for (unsigned j = 1; j < 32; j += 2)
        for (unsigned i = 1; i < 32; i += 2) {
            unsigned y = f->i_y_offset + h*j/32, x = f->i_x_offset + w*i/32;
            id = (id ^ p->p_pixels[(size_t)y*p->i_pitch+x]) * 1099511628211ULL;
        }
    fprintf(stderr, "@i %lld %016llx %.4s %u %u\n", (long long)pic->date,
            (unsigned long long)id, (const char *)&f->i_chroma, w, h);
    return pic;
}
static int identify_open(vlc_object_t *obj) {
    filter_t *f = (filter_t *)obj;
    if (f->fmt_in.video.i_chroma != VLC_CODEC_I420) return VLC_EGENERIC;
    f->pf_video_filter = identify;
    return VLC_SUCCESS;
}

#ifdef __APPLE__
static int start(audio_output_t *a, audio_sample_format_t *fmt) {
    int r = start_audio(a, fmt);
    if (!r) fprintf(stderr, "@hz %u %u\n", fmt->i_rate, fmt->i_channels);
    return r;
}
static void play(audio_output_t *a, block_t *block) {
    const unsigned n = block->i_nb_samples;
    const int64_t pts = block->i_pts;
    play_audio(a, block);
    fprintf(stderr, "@a %lld %u\n", (long long)pts, n);
}
static int audio_open(vlc_object_t *obj) {
    if (audio) return VLC_EGENERIC;
    audio = module_need(obj, "audio output", "auhal", true);
    if (!audio) return VLC_EGENERIC;
    audio_output_t *a = (audio_output_t *)obj;
    start_audio = a->start;
    a->start = start;
    play_audio = a->play;
    a->play = play;
    return VLC_SUCCESS;
}
static void audio_close(vlc_object_t *obj) {
    audio_output_t *a = (audio_output_t *)obj;
    a->start = start_audio;
    a->play = play_audio;
    module_unneed(obj, audio);
    audio = NULL;
}
#endif

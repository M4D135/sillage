// Sonde libVLC externe, hors chronométrage. Émettre uniquement les pixels
// visibles, sans l'alignement ni le remplissage des lignes du décodeur.
#include <vlc_common.h>
#include <vlc_plugin.h>
#include <vlc_filter.h>
#include <vlc_picture.h>

static int open_filter(vlc_object_t *);

vlc_module_begin()
    set_description("Sillage YUV reference (libVLC only)")
    set_capability("video filter", 0)
    add_shortcut("plans")
    set_callbacks(open_filter, NULL)
vlc_module_end()

static picture_t *write_planes(filter_t *filter, picture_t *pic) {
    (void)filter;
    const video_format_t *f = &pic->format;
    const unsigned bytes = f->i_chroma == VLC_CODEC_I420 ? 1 : 2;
    if (pic->i_planes != 3 || ((f->i_visible_width | f->i_visible_height |
                                f->i_x_offset | f->i_y_offset) & 1))
        abort();
    for (unsigned i = 0; i < 3; i++) {
        const plane_t *p = &pic->p[i];
        unsigned d = i ? 2 : 1, n = bytes * (f->i_visible_width / d);
        unsigned x = bytes * (f->i_x_offset / d), y = f->i_y_offset / d;
        if (p->i_pitch <= 0 || p->i_lines <= 0 || x + n > (unsigned)p->i_pitch ||
            y + f->i_visible_height/d > (unsigned)p->i_lines) abort();
        for (unsigned j = 0; j < f->i_visible_height/d; j++)
            if (fwrite(p->p_pixels + (size_t)(y+j)*p->i_pitch + x, 1, n, stdout) != n)
                abort();
    }
    return pic;
}
static int open_filter(vlc_object_t *obj) {
    filter_t *f = (filter_t *)obj;
    const vlc_fourcc_t c = f->fmt_in.video.i_chroma;
    if (c != VLC_CODEC_I420 && c != VLC_CODEC_I420_10L) return VLC_EGENERIC;
    f->pf_video_filter = write_planes;
    return VLC_SUCCESS;
}

//! Présentation macOS en BGRA opaque sans conversion de profil par image.
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{AnyThread, msg_send};
use objc2_foundation::{NSDictionary, NSNumber};
use objc2_io_surface::*;
use objc2_quartz_core::{CALayer, CATransaction};
use std::mem::MaybeUninit;
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

pub struct Display {
    root: Retained<CALayer>,
    layer: Retained<CALayer>,
    surfaces: Vec<Buffer>,
    changes: Vec<u64>,
    recorded: bool,
}

struct Buffer {
    surface: Retained<IOSurface>,
    // Une liste vide exige une copie intégrale au prochain passage.
    dirty: Vec<u64>,
}

fn merge(dirty: &mut Vec<u64>, changes: &[u64]) {
    if dirty.len() != changes.len() {
        dirty.clear();
        return;
    }
    for (a, &b) in dirty.iter_mut().zip(changes) {
        *a |= b;
    }
}

fn allocate(w: usize, h: usize) -> Option<Retained<IOSurface>> {
    // SAFETY: constantes NSString immuables du framework IOSurface.
    let keys = unsafe {
        [
            IOSurfacePropertyKeyWidth,
            IOSurfacePropertyKeyHeight,
            IOSurfacePropertyKeyBytesPerElement,
            IOSurfacePropertyKeyPixelFormat,
        ]
    };
    let values =
        [w, h, 4, u32::from_be_bytes(*b"BGRA") as usize].map(NSNumber::numberWithUnsignedInteger);
    let properties =
        NSDictionary::from_slices(&keys, &values.each_ref().map(|n| &**n as &AnyObject));
    IOSurface::initWithProperties(IOSurface::alloc(), &properties)
}

fn write(dst: &mut [MaybeUninit<u32>], input: &[u32]) {
    for (out, &pixel) in dst.iter_mut().zip(input) {
        out.write(pixel | 0xff00_0000);
    }
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Rgb(&'a [u32]),
    Yuv(&'a crate::video::Picture),
}

fn upload(buffer: &IOSurface, source: Source<'_>, w: usize, h: usize, dirty: &[u64]) -> bool {
    let pitch = buffer.bytesPerRow();
    let len = buffer.allocationSize();
    if pitch < (4 * w) as isize
        || pitch % 4 != 0
        || len <= 0
        || (pitch as usize)
            .checked_mul(h)
            .is_none_or(|n| n > len as usize)
    {
        return false;
    }
    let flags = IOSurfaceLockOptions::empty();
    if buffer.lockWithOptions_seed(flags, std::ptr::null_mut()) != 0 {
        return false;
    }
    let dst = buffer.baseAddress().cast::<MaybeUninit<u32>>();
    let stride = pitch as usize / 4;
    // SAFETY: la surface privée, verrouillée sur le fil AppKit, n’est pas
    // en présentation. Taille et pas vérifiés. Aucune lecture du tampon.
    let out = unsafe { std::slice::from_raw_parts_mut(dst.as_ptr(), stride * h) };
    let complete = match source {
        Source::Yuv(p) => p.surface_size() == Some((w, h)) && p.write_opaque(out, stride),
        Source::Rgb(pixels) => {
            if dirty.is_empty() {
                for (line, input) in out.chunks_exact_mut(stride).zip(pixels.chunks_exact(w)) {
                    write(line, input);
                }
            } else {
                for (word, &mask) in dirty.iter().enumerate() {
                    let mut bits = mask;
                    while bits != 0 {
                        let at = (word * 64 + bits.trailing_zeros() as usize) * 64;
                        bits &= bits - 1;
                        let dst = if stride == w {
                            at
                        } else {
                            at / w * stride + at % w
                        };
                        write(&mut out[dst..dst + 64], &pixels[at..at + 64]);
                        write(
                            &mut out[dst + stride..dst + stride + 64],
                            &pixels[at + w..at + w + 64],
                        );
                    }
                }
            }
            true
        }
    };
    buffer.unlockWithOptions_seed(flags, std::ptr::null_mut()) == 0 && complete
}

fn accumulate(buffers: &mut [Buffer], changes: &mut Vec<u64>, update: &crate::VideoUpdate) {
    if let crate::UpdateData::Yuv(p) = &update.data
        && let Some((w, h)) = p.mark_changes(changes)
        && buffers
            .first()
            .is_none_or(|b| b.surface.width() == w as isize && b.surface.height() == h as isize)
    {
        for b in buffers {
            merge(&mut b.dirty, changes);
        }
    } else {
        for b in buffers {
            b.dirty.clear();
        }
    }
}

impl Buffer {
    fn update(&mut self, source: Source<'_>, w: usize, h: usize) -> bool {
        if !upload(&self.surface, source, w, h, &self.dirty) {
            return false;
        }
        self.dirty.clear();
        if w.is_multiple_of(64) && h.is_multiple_of(2) {
            self.dirty.resize((w * h).div_ceil(4096), 0);
        }
        true
    }
}

impl Display {
    pub fn attach(window: &Window) -> Option<Self> {
        let RawWindowHandle::AppKit(raw) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        objc2::MainThreadMarker::new()?;
        // SAFETY: le handle winit emprunté désigne une NSView vivante,
        // les deux sélecteurs sont ceux de NSView sur le fil principal.
        let root: Option<Retained<CALayer>> = unsafe {
            let view: &AnyObject = raw.ns_view.cast().as_ref();
            let _: () = msg_send![view, setWantsLayer: Bool::YES];
            msg_send![view, layer]
        };
        let root = root?;
        let layer = CALayer::new();
        layer.setOpaque(true);
        layer.setHidden(true);
        root.addSublayer(&layer);
        Some(Self {
            root,
            layer,
            surfaces: Vec::new(),
            changes: Vec::new(),
            recorded: false,
        })
    }

    /// Accumuler les zones de toutes les images appliquées, même sautées.
    /// Une image complète invalide les différences de toutes les surfaces.
    pub fn record(&mut self, update: &crate::VideoUpdate) {
        accumulate(&mut self.surfaces, &mut self.changes, update);
        self.recorded = true;
    }

    pub fn hide(&self) {
        self.layer.setHidden(true);
    }

    /// Si le format ou la géométrie diffère, la fenêtre reprend le rendu RGB.
    pub fn present_update(&mut self, update: &crate::VideoUpdate, width: u32, height: u32) -> bool {
        let aspect =
            |w: usize, h: usize| w as u64 * u64::from(height) == h as u64 * u64::from(width);
        match &update.data {
            crate::UpdateData::Ready(f) => {
                aspect(f.width, f.height) && self.present(&f.pixels, f.width, f.height)
            }
            crate::UpdateData::Yuv(p) => {
                let Some(pic) = p.full() else {
                    return false;
                };
                let Some((w, h)) = pic.surface_size() else {
                    return false;
                };
                aspect(w, h) && self.show(Source::Yuv(pic), w, h)
            }
        }
    }

    pub fn present(&mut self, pixels: &[u32], w: usize, h: usize) -> bool {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) || w * h != pixels.len() {
            return false;
        }
        self.show(Source::Rgb(pixels), w, h)
    }

    fn show(&mut self, source: Source<'_>, w: usize, h: usize) -> bool {
        let surfaces = &mut self.surfaces;
        if surfaces
            .first()
            .is_some_and(|s| s.surface.width() != w as isize || s.surface.height() != h as isize)
        {
            surfaces.clear();
        }
        if !std::mem::take(&mut self.recorded) {
            for b in &mut *surfaces {
                b.dirty.clear();
            }
        }
        // Ne pas réécrire la surface courante, même si le compositeur
        // n’a pas encore commencé sa lecture. File bornée à cinq images.
        let current = surfaces.len().saturating_sub(1);
        let mut buffer = if let Some(i) = surfaces[..current]
            .iter()
            .position(|s| !s.surface.isInUse())
        {
            surfaces.remove(i)
        } else if surfaces.len() < 5
            && let Some(s) = allocate(w, h)
        {
            Buffer {
                surface: s,
                dirty: Vec::new(),
            }
        } else {
            return false;
        };
        if !buffer.update(source, w, h) {
            return false;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(self.root.bounds());
        self.layer.setContentsScale(self.root.contentsScale());
        // SAFETY: CALayer accepte une IOSurface. Le contenu est conservé
        // par la couche et par notre réserve jusqu’à la fin de la lecture.
        unsafe {
            self.layer.setContents(Some(&buffer.surface));
        }
        self.layer.setHidden(false);
        CATransaction::commit();
        CATransaction::flush();
        surfaces.push(buffer);
        true
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

#[test]
fn shared_pixels_are_opaque_and_preserve_padding() {
    for (w, h) in [(1, 1), (1, 9), (7, 9), (64, 9), (129, 9)] {
        let surface = allocate(w, h).expect("allocation IOSurface");
        let pixels: Vec<u32> = (0..w * h)
            .map(|p| (p as u32 * 0x1035) & 0x00ff_ffff)
            .collect();
        assert!(upload(&surface, Source::Rgb(&pixels), w, h, &[]));
        let flags = IOSurfaceLockOptions::empty();
        assert_eq!(surface.lockWithOptions_seed(flags, std::ptr::null_mut()), 0);
        let stride = surface.bytesPerRow() as usize / 4;
        for (i, input) in pixels.chunks_exact(w).enumerate() {
            // SAFETY: verrou conservé, uniquement les pixels initialisés
            // par upload, jamais les octets d’alignement de fin de ligne.
            let row = unsafe {
                std::slice::from_raw_parts(
                    surface.baseAddress().cast::<u32>().as_ptr().add(i * stride),
                    w,
                )
            };
            assert!(row.iter().zip(input).all(|(&a, &b)| a == (b | 0xff00_0000)));
        }
        assert_eq!(
            surface.unlockWithOptions_seed(flags, std::ptr::null_mut()),
            0
        );
    }
}

#[test]
fn dirty_regions_follow_each_surface_across_skips() {
    let (w, h) = (192, 46);
    let surface = allocate(w, h).unwrap();
    let mut image = vec![0x102030; w * h];
    assert!(upload(&surface, Source::Rgb(&image), w, h, &[]));
    let mut dirty = vec![0; (w * h).div_ceil(4096)];
    for (row, x) in [(0, 0), (22, 64), (44, 128), (22, 64)] {
        let start = row * w + x;
        let mut mask = vec![0; dirty.len()];
        mask[start / 4096] |= 1 << (start / 64 % 64);
        merge(&mut dirty, &mask);
        for at in [start, start + w] {
            for px in &mut image[at..at + 64] {
                *px += 1;
            }
        }
    }
    assert!(upload(&surface, Source::Rgb(&image), w, h, &dirty));
    verify_pixels(&surface, &image, w);
    merge(&mut dirty, &[]);
    assert!(dirty.is_empty());
}

#[cfg(test)]
fn verify_pixels(surface: &IOSurface, image: &[u32], w: usize) {
    assert_eq!(surface.width(), w as isize);
    assert_eq!(surface.height() as usize * w, image.len());
    let flags = IOSurfaceLockOptions::empty();
    assert_eq!(surface.lockWithOptions_seed(flags, std::ptr::null_mut()), 0);
    let stride = surface.bytesPerRow() as usize / 4;
    for (i, line) in image.chunks_exact(w).enumerate() {
        // SAFETY: tampon verrouillé, lignes entièrement initialisées.
        let row = unsafe {
            std::slice::from_raw_parts(
                surface.baseAddress().cast::<u32>().as_ptr().add(i * stride),
                w,
            )
        };
        assert!(row.iter().zip(line).all(|(&a, &b)| a == b | 0xff00_0000));
    }
    assert_eq!(
        surface.unlockWithOptions_seed(flags, std::ptr::null_mut()),
        0
    );
}

#[test]
fn decoded_frames_roundtrip_through_three_surfaces() -> anyhow::Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let corpus = std::env::var_os("SILLAGE_TEST_MIRES");
    let films = std::env::var_os("SILLAGE_TEST_FILMS");
    let files: Vec<_> = if let Some(dir) = &films {
        ["264-1080", "265-1080", "264-2160", "265-2160"]
            .map(|f| (std::path::Path::new(dir).join(format!("{f}.mp4")), 200))
            .to_vec()
    } else if let Some(dir) = corpus {
        ["264-720", "265-720", "264-1080", "265-1080"]
            .map(|f| (std::path::Path::new(&dir).join(format!("{f}.mp4")), 200))
            .to_vec()
    } else {
        ["b264", "b265"]
            .map(|f| (std::path::PathBuf::from(format!("tests/media/{f}.mp4")), 50))
            .to_vec()
    };
    for (path, expected) in files {
        let mut ring = Vec::new();
        let mut mask = Vec::new();
        let mut previous = None;
        let (mut count, mut partial) = (0, 0);
        crate::Input::select(&path, Video, None)?
            .unwrap()
            .video_updates(|mut update| {
                if count == 0 {
                    let native = match &update.data {
                        crate::UpdateData::Yuv(p) => {
                            p.full().and_then(crate::video::Picture::surface_size)
                        }
                        _ => None,
                    };
                    let size = update.display_size()?;
                    if let Some(expected) = native {
                        assert_eq!(size, expected);
                        assert!(matches!(&update.data, crate::UpdateData::Yuv(_)));
                    }
                }
                accumulate(&mut ring, &mut mask, &update);
                let mut output = update.compose(previous.as_mut(), true)?;
                let direct = match &output.data {
                    crate::UpdateData::Yuv(p) => p.full().filter(|f| f.surface_size().is_some()),
                    _ => None,
                };
                let (source, w, h) = if let Some(pic) = direct {
                    let (w, h) = pic.surface_size().unwrap();
                    (Source::Yuv(pic), w, h)
                } else {
                    let f = output.frame()?;
                    (Source::Rgb(&f.pixels), f.width, f.height)
                };
                if ring.len() < 3 {
                    ring.push(Buffer {
                        surface: allocate(w, h).unwrap(),
                        dirty: vec![],
                    });
                }
                let buf = &mut ring[count % 3];
                partial += usize::from(!buf.dirty.is_empty());
                assert!(buf.update(source, w, h));
                verify_pixels(&buf.surface, &output.frame()?.pixels, w);
                previous = Some(output);
                count += 1;
                Ok(true)
            })?;
        assert_eq!(count, expected);
        if expected == 200 && films.is_none() {
            assert!(partial > 0);
        }
        println!(
            "{:?} {count} images, {partial} mises à jour partielles",
            path.file_name().unwrap()
        );
    }
    Ok(())
}

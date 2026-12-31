//! Réserve de grands blocs pendant une lecture vidéo.
//!
//! Chaque image demande une vingtaine de tampons, dont des plans de plusieurs
//! mégaoctets, et les rend quelques images plus tard. Rendus au système, ils
//! reviennent vierges et coûtent un défaut de page tous les 4 Kio. La réserve
//! les garde pour l’image suivante. Sous Linux, elle demande aussi de grandes
//! pages. Une ligne 4K remplit une page ordinaire à elle seule, et la lecture
//! des images de référence déborde alors du cache de traduction d’adresses.
//!
//! Hors d’une lecture, rien n’est gardé. Les autres blocs passent directement
//! par l’allocateur du système.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::UnsafeCell,
    ptr,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

/// Tailles concernées, des tables par macrobloc à l’image RVB 4K.
const SMALLEST: usize = 128 << 10;
const LARGEST: usize = 64 << 20;
/// Les tailles proches partagent leurs blocs, comme les paquets compressés.
const GRAIN: usize = 64 << 10;
const PAGE: usize = 4096;
const HUGE: usize = 2 << 20;
/// L’en-tête occupe la ligne de cache qui précède le bloc.
const LINE: usize = 64;
/// Les débuts de blocs se répartissent sur cette étendue. Des plans tous
/// alignés de la même façon se disputeraient les mêmes lignes de cache.
const SPREAD: usize = 64 << 10;
/// Bornes de la réserve.
const SLOTS: usize = 96;
const KEPT_BYTES: usize = 256 << 20;
/// Un bloc sans emploi pendant autant de restitutions retourne au système.
const STALE: usize = 1024;

/// Description d’un bloc, écrite juste avant lui.
#[derive(Clone, Copy)]
struct Header {
    base: *mut u8,
    layout: Layout,
    size: usize,
}

#[derive(Clone, Copy)]
struct Kept {
    block: *mut u8,
    size: usize,
    since: usize,
}

/// Blocs libres, du plus ancien au plus récent.
struct Shelf {
    kept: [Kept; SLOTS],
    len: usize,
    bytes: usize,
    clock: usize,
}

impl Shelf {
    /// Le bloc rendu en dernier est le plus susceptible d’être en cache.
    fn take(&mut self, size: usize) -> Option<*mut u8> {
        let i = self.kept[..self.len].iter().rposition(|k| k.size == size)?;
        Some(self.remove(i))
    }

    fn remove(&mut self, i: usize) -> *mut u8 {
        let k = self.kept[i];
        self.kept.copy_within(i + 1..self.len, i);
        self.len -= 1;
        self.bytes -= k.size;
        k.block
    }

    /// Garde le bloc. Si toutes les places sont prises, le plus ancien sort.
    fn put(&mut self, block: *mut u8, size: usize) -> Option<*mut u8> {
        let out = (self.len == SLOTS).then(|| self.remove(0));
        self.clock = self.clock.wrapping_add(1);
        self.kept[self.len] = Kept {
            block,
            size,
            since: self.clock,
        };
        self.len += 1;
        self.bytes += size;
        out
    }

    /// Le plus ancien bloc, s’il est en trop.
    fn excess(&mut self) -> Option<*mut u8> {
        let old = self.kept[..self.len].first()?;
        let stale = self.clock.wrapping_sub(old.since) > STALE;
        (stale || self.bytes > KEPT_BYTES).then(|| self.remove(0))
    }

    fn oldest(&mut self) -> Option<*mut u8> {
        (self.len > 0).then(|| self.remove(0))
    }
}

pub(crate) struct Reserve {
    busy: AtomicBool,
    shelf: UnsafeCell<Shelf>,
    sessions: AtomicUsize,
    created: AtomicUsize,
}

// SAFETY: `shelf` n’est accessible que par `with`, sous le verrou `busy`. Les
// pointeurs qu’elle contient désignent des blocs libres, sans propriétaire.
unsafe impl Sync for Reserve {}

impl Reserve {
    const fn new() -> Self {
        const NONE: Kept = Kept {
            block: ptr::null_mut(),
            size: 0,
            since: 0,
        };
        Self {
            busy: AtomicBool::new(false),
            shelf: UnsafeCell::new(Shelf {
                kept: [NONE; SLOTS],
                len: 0,
                bytes: 0,
                clock: 0,
            }),
            sessions: AtomicUsize::new(0),
            created: AtomicUsize::new(0),
        }
    }

    /// Accès exclusif et bref. `None` si un autre fil garde la main. Un
    /// allocateur ne doit pas s’endormir, et le système peut prendre le relais.
    fn with<R>(&self, f: impl FnOnce(&mut Shelf) -> R) -> Option<R> {
        for _ in 0..1000 {
            if !self.busy.swap(true, Ordering::Acquire) {
                // SAFETY: l’échange vient de donner l’accès exclusif, rendu
                // seulement après le dernier usage de la référence.
                let r = f(unsafe { &mut *self.shelf.get() });
                self.busy.store(false, Ordering::Release);
                return Some(r);
            }
            std::hint::spin_loop();
        }
        None
    }

    /// La décision ne dépend que de la demande. Elle est donc la même à la
    /// restitution, ce qui garantit la présence de l’en-tête.
    fn covers(layout: Layout) -> bool {
        (SMALLEST..=LARGEST).contains(&layout.size()) && layout.align() <= LINE
    }

    /// Un bloc d’au moins `size` octets au contenu quelconque, ou nul.
    fn get(&self, size: usize) -> *mut u8 {
        let size = size.next_multiple_of(GRAIN);
        self.with(|s| s.take(size))
            .flatten()
            .unwrap_or_else(|| self.create(size))
    }

    fn create(&self, size: usize) -> *mut u8 {
        let huge = cfg!(target_os = "linux") && size >= HUGE;
        let total = size + SPREAD;
        // Compléter la dernière grande page si elle est presque pleine.
        let full = total.next_multiple_of(if huge { HUGE } else { PAGE });
        let total = if full - total <= total / 8 {
            full
        } else {
            total.next_multiple_of(PAGE)
        };
        let Ok(layout) = Layout::from_size_align(total, if huge { HUGE } else { PAGE }) else {
            return ptr::null_mut();
        };
        // SAFETY: la taille n’est pas nulle.
        let base = unsafe { System.alloc(layout) };
        if base.is_null() {
            return base;
        }
        #[cfg(target_os = "linux")]
        if huge {
            unsafe extern "C" {
                fn madvise(start: *mut u8, len: usize, advice: i32) -> i32;
            }
            const MADV_HUGEPAGE: i32 = 14;
            // SAFETY: les pages viennent d’être allouées et `total` en est un
            // multiple. Ce conseil ne change pas leur contenu. Un refus laisse
            // des pages ordinaires.
            unsafe { madvise(base, total, MADV_HUGEPAGE) };
        }
        // Suite de Weyl sur les lignes de cache de l’étendue, la première
        // étant réservée à l’en-tête.
        let n = self.created.fetch_add(1, Ordering::Relaxed);
        let lines = SPREAD / LINE;
        let at = 1 + n.wrapping_mul(lines * 5 / 8 - 3) % lines;
        // SAFETY: `at * LINE + size` ne dépasse pas `total`, et la ligne
        // précédente appartient aussi à l’allocation, alignée pour l’en-tête.
        unsafe {
            let block = base.add(at * LINE);
            block
                .sub(LINE)
                .cast::<Header>()
                .write(Header { base, layout, size });
            block
        }
    }

    /// Garde le bloc pendant une lecture, sinon le rend au système.
    ///
    /// # Safety
    /// `block` vient de [`Self::get`] et n’a plus d’usage.
    unsafe fn put(&self, block: *mut u8) {
        // SAFETY: `create` a écrit cet en-tête et personne d’autre n’y touche.
        let size = unsafe { (*block.sub(LINE).cast::<Header>()).size };
        let kept = if self.sessions.load(Ordering::Acquire) > 0 {
            self.with(|s| s.put(block, size))
        } else {
            None
        };
        // Sans lecture ou sans accès, le bloc lui-même retourne au système.
        if let Some(out) = kept.unwrap_or(Some(block)) {
            // SAFETY: ce bloc n’est pas dans la réserve et n’a plus d’usage.
            unsafe { Self::free(out) };
        }
        if self.sessions.load(Ordering::Acquire) > 0 {
            self.drain(Shelf::excess);
        } else {
            self.drain(Shelf::oldest);
        }
    }

    /// Rend au système les blocs que `next` retire de la réserve.
    fn drain(&self, next: impl Fn(&mut Shelf) -> Option<*mut u8>) {
        while let Some(block) = self.with(&next).flatten() {
            // SAFETY: le bloc vient de quitter la réserve, seule à le connaître.
            unsafe { Self::free(block) };
        }
    }

    /// # Safety
    /// `block` vient de [`Self::create`], hors de la réserve et sans usage.
    unsafe fn free(block: *mut u8) {
        // SAFETY: l’en-tête décrit l’allocation d’origine.
        unsafe {
            let h = block.sub(LINE).cast::<Header>().read();
            System.dealloc(h.base, h.layout);
        }
    }
}

// SAFETY: `covers` répartit les blocs selon la seule demande, identique à la
// restitution. Un bloc de la réserve n’a qu’un propriétaire à la fois, compte
// au moins la taille demandée et commence sur une ligne de cache.
unsafe impl GlobalAlloc for Reserve {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if Self::covers(layout) {
            return self.get(layout.size());
        }
        // SAFETY: mêmes conditions que l’appelant.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !Self::covers(layout) {
            // SAFETY: mêmes conditions que l’appelant.
            return unsafe { System.alloc_zeroed(layout) };
        }
        let block = self.get(layout.size());
        if !block.is_null() {
            // SAFETY: le bloc est à nous et compte au moins cette taille.
            unsafe { block.write_bytes(0, layout.size()) };
        }
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: mêmes conditions que l’appelant, même chemin qu’à l’aller.
        unsafe {
            if Self::covers(layout) {
                self.put(block);
            } else {
                System.dealloc(block, layout);
            }
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: l’appelant garantit une taille valide pour cet alignement.
        let new = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        match (Self::covers(layout), Self::covers(new)) {
            // SAFETY: mêmes conditions que l’appelant.
            (false, false) => return unsafe { System.realloc(block, layout, size) },
            (true, true) if layout.size().div_ceil(GRAIN) == size.div_ceil(GRAIN) => return block,
            _ => {}
        }
        // SAFETY: deux blocs distincts, chacun d’au moins la taille copiée.
        unsafe {
            let to = self.alloc(new);
            if !to.is_null() {
                to.copy_from_nonoverlapping(block, layout.size().min(size));
                self.dealloc(block, layout);
            }
            to
        }
    }
}

#[cfg(all(feature = "reserve", any(target_os = "linux", windows)))]
#[global_allocator]
static RESERVE: Reserve = Reserve::new();

/// Autorise la réserve tant qu’une lecture vidéo est en cours. La fin de la
/// dernière rend tout au système.
pub(crate) struct Session(&'static Reserve);

impl Session {
    #[cfg(all(feature = "reserve", any(target_os = "linux", windows)))]
    pub(crate) fn open() -> Self {
        Self::of(&RESERVE)
    }

    fn of(reserve: &'static Reserve) -> Self {
        reserve.sessions.fetch_add(1, Ordering::AcqRel);
        Self(reserve)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.0.sessions.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.0.drain(Shelf::oldest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reserve() -> &'static Reserve {
        Box::leak(Box::new(Reserve::new()))
    }
    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).unwrap()
    }
    fn held(r: &Reserve) -> (usize, usize) {
        r.with(|s| (s.len, s.bytes)).unwrap()
    }

    #[test]
    fn a_returned_block_serves_the_next_picture() {
        let r = reserve();
        let session = Session::of(r);
        let plane = layout(3840 * 2160);
        // SAFETY: chaque bloc est rendu avec la taille demandée.
        unsafe {
            let a = r.alloc(plane);
            a.write_bytes(0xa5, plane.size());
            r.dealloc(a, plane);
            assert_eq!(held(r).0, 1);
            // Une taille voisine partage le bloc, une autre non.
            let near = layout(plane.size() - 1000);
            let b = r.alloc_zeroed(near);
            assert_eq!(a, b);
            assert!((0..near.size()).all(|i| *b.add(i) == 0));
            assert_eq!(*b.add(near.size()), 0xa5);
            let other = layout(1920 * 1080);
            let c = r.alloc(other);
            assert_ne!(b, c);
            r.dealloc(b, near);
            r.dealloc(c, other);
        }
        assert_eq!(held(r).0, 2);
        drop(session);
        assert_eq!(held(r), (0, 0));
    }

    #[test]
    fn nothing_is_kept_without_a_session() {
        let r = reserve();
        let l = layout(1 << 20);
        // SAFETY: chaque bloc est rendu avec la taille demandée.
        unsafe {
            let a = r.alloc(l);
            r.dealloc(a, l);
            assert_eq!(held(r), (0, 0));
            let (one, two) = (Session::of(r), Session::of(r));
            let (a, b) = (r.alloc(l), r.alloc(l));
            r.dealloc(a, l);
            drop(one);
            assert_eq!(held(r).0, 1);
            drop(two);
            assert_eq!(held(r), (0, 0));
            r.dealloc(b, l);
            assert_eq!(held(r), (0, 0));
        }
    }

    #[test]
    fn the_reserve_stays_bounded() {
        let r = reserve();
        let _session = Session::of(r);
        // SAFETY: chaque bloc est rendu avec la taille demandée.
        unsafe {
            // Volume. Seuls les blocs récents restent.
            let big = layout(LARGEST);
            let blocks: Vec<_> = (0..6).map(|_| r.alloc(big)).collect();
            blocks.iter().for_each(|&b| r.dealloc(b, big));
            assert_eq!(held(r), (KEPT_BYTES / LARGEST, KEPT_BYTES));
            assert_eq!(r.alloc(big), blocks[5]);
            r.dealloc(blocks[5], big);
            // Âge. Un autre format chasse les blocs sans emploi.
            let small = layout(SMALLEST);
            for _ in 0..=STALE + 1 {
                let b = r.alloc(small);
                r.dealloc(b, small);
            }
            assert_eq!(held(r), (1, SMALLEST));
            // Nombre de places.
            let blocks: Vec<_> = (0..SLOTS + 5).map(|_| r.alloc(small)).collect();
            blocks.iter().for_each(|&b| r.dealloc(b, small));
            assert_eq!(held(r), (SLOTS, SLOTS * SMALLEST));
        }
    }

    #[test]
    fn blocks_are_aligned_and_start_on_different_lines() {
        let r = reserve();
        let l = layout(HUGE);
        // SAFETY: chaque bloc est rendu avec la taille demandée.
        unsafe {
            let blocks: Vec<_> = (0..12).map(|_| r.alloc(l)).collect();
            let mut starts: Vec<_> = blocks.iter().map(|b| b.addr() % SPREAD).collect();
            assert!(starts.iter().all(|s| s % LINE == 0));
            starts.sort_unstable();
            starts.dedup();
            assert_eq!(starts.len(), blocks.len());
            for &b in &blocks {
                b.write_bytes(1, l.size());
                r.dealloc(b, l);
            }
        }
        // L’étendue entière reste dans l’allocation.
        for _ in 0..SPREAD / LINE {
            let b = r.create(SMALLEST);
            // SAFETY: l’en-tête précède un bloc qui n’est pas encore rendu.
            unsafe {
                let h = b.sub(LINE).cast::<Header>().read();
                assert!(b.addr() + SMALLEST <= h.base.addr() + h.layout.size());
                assert!(b.addr() - LINE >= h.base.addr());
                Reserve::free(b);
            }
        }
    }

    #[test]
    fn resizing_keeps_the_content() {
        let r = reserve();
        let _session = Session::of(r);
        let sizes = [
            1000,
            SMALLEST - 1,
            SMALLEST,
            SMALLEST + 5,
            3 * SMALLEST,
            LARGEST,
            LARGEST + 1,
            2 * SMALLEST,
            SMALLEST - 1,
            10,
        ];
        // SAFETY: la taille courante suit chaque changement.
        unsafe {
            let mut l = layout(sizes[0]);
            let mut b = r.alloc(l);
            let byte = |i: usize| ((i * 31) >> 3) as u8;
            (0..l.size()).for_each(|i| *b.add(i) = byte(i));
            for &size in &sizes[1..] {
                b = r.realloc(b, l, size);
                let kept = l.size().min(size);
                assert!((0..kept).step_by(61).all(|i| *b.add(i) == byte(i)));
                l = layout(size);
                (0..size).for_each(|i| *b.add(i) = byte(i));
            }
            r.dealloc(b, l);
        }
    }

    #[test]
    fn threads_never_share_a_block() {
        let r = reserve();
        let _session = Session::of(r);
        std::thread::scope(|scope| {
            for t in 0..4u8 {
                scope.spawn(move || {
                    let mut mine = Vec::new();
                    for i in 0..400usize {
                        let l = layout(SMALLEST + (i % 3) * GRAIN);
                        // SAFETY: chaque bloc est rendu avec la taille
                        // demandée, par le fil qui l’a obtenu.
                        unsafe {
                            let b = r.alloc(l);
                            b.write_bytes(t, 4096);
                            b.add(l.size() - 64).write_bytes(t, 64);
                            mine.push((b, l));
                            if mine.len() > 5 {
                                let (b, l) = mine.remove(i % 5);
                                assert!((0..4096).all(|k| *b.add(k) == t));
                                assert!((1..=64).all(|k| *b.add(l.size() - k) == t));
                                r.dealloc(b, l);
                            }
                        }
                    }
                    for (b, l) in mine {
                        // SAFETY: comme ci-dessus.
                        unsafe { r.dealloc(b, l) };
                    }
                });
            }
        });
    }
}

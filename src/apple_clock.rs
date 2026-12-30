//! Horloge de restitution et priorité du décodeur sur les systèmes Apple.
// Le fil de décodage prépare de courts lots que la présentation attend.
// La demande expire avec le fil et ne modifie aucun autre processus.
pub(crate) fn video_worker() {
    set_video_qos(0x19); // QOS_CLASS_USER_INITIATED
}

#[cfg(target_os = "macos")]
pub(crate) fn urgent_picture() {
    set_video_qos(0x21); // QOS_CLASS_USER_INTERACTIVE
}

fn set_video_qos(class: u32) {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    // SAFETY: constantes de sys/qos.h et pthread/qos.h, aucun pointeur.
    // Si le système refuse la demande, le fil garde sa classe initiale.
    thread_local! {
        static APPLIED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    APPLIED.with(|current| {
        if current.get() != class && unsafe { pthread_set_qos_class_self_np(class, 0) } == 0 {
            current.set(class);
        }
    });
}

/// Attente bloquante sans boucle active. Reprendre l’attente standard
/// en cas d'interruption ou de base de temps indisponible.
pub(crate) fn wait_until(due: std::time::Instant) {
    // Sur Mac, la coalescence des temporisateurs peut retarder le réveil
    // de plusieurs millisecondes après une attente de 40 ms. Réduire la
    // dernière attente en trois étapes au plus, toutes bloquantes. La date
    // finale reste absolue même si le fil a été préempté entre deux étapes.
    #[cfg(target_os = "macos")]
    for _ in 0..3 {
        let left = due.saturating_duration_since(std::time::Instant::now());
        if left <= std::time::Duration::from_micros(300) {
            break;
        }
        sleep_until(due - left / 5);
    }
    sleep_until(due);
}

fn sleep_until(due: std::time::Instant) {
    use std::{sync::OnceLock, time::Instant};
    #[repr(C)]
    #[derive(Default)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn mach_absolute_time() -> u64;
        fn mach_wait_until(deadline: u64) -> i32;
    }
    static SCALE: OnceLock<Timebase> = OnceLock::new();
    let unit = SCALE.get_or_init(|| {
        let mut unit = Timebase::default();
        // SAFETY: structure repr(C) de mach/mach_time.h, pointeur valide pendant l’appel.
        if unsafe { mach_timebase_info(&mut unit) } != 0 {
            Timebase::default()
        } else {
            unit
        }
    });
    if unit.numer != 0 && unit.denom != 0 {
        // Lire le compteur avant de calculer la durée restante. Une
        // préemption entre les deux lectures peut avancer le réveil
        // Mach, jamais repousser la date de présentation.
        // SAFETY: horloge monotone locale, sans pointeur ni emprunt.
        let now = unsafe { mach_absolute_time() };
        let delay = due.saturating_duration_since(Instant::now());
        let ticks = (delay.as_nanos() * u128::from(unit.denom)).div_ceil(u128::from(unit.numer));
        if let Ok(ticks) = u64::try_from(ticks)
            && let Some(target) = now.checked_add(ticks)
        {
            // SAFETY: même base de temps, sur le seul fil appelant.
            unsafe {
                mach_wait_until(target);
            }
        }
    }
    // Couvre également un réveil anticipé, une interruption et le repli
    // si la base de temps n’est pas disponible. Aucune attente active.
    if let Some(rest) = due.checked_duration_since(Instant::now()) {
        std::thread::sleep(rest);
    }
}

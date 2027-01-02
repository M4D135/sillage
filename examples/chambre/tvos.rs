//! Hôte UIKit du banc de développement. Une mesure par processus.
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{ClassType, MainThreadOnly, class, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSRect, NSString, ns_string};
use std::cell::OnceCell;
use std::ffi::{CString, c_char};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub static INTERACTIVE: AtomicBool = AtomicBool::new(false);
pub static FRAMES: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static WINDOW: OnceCell<Retained<AnyObject>> = const { OnceCell::new() };
    static LABEL: OnceCell<Retained<AnyObject>> = const { OnceCell::new() };
}

unsafe extern "C" {
    fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    fn UIApplicationMain(
        argc: i32,
        argv: *mut *mut c_char,
        principal: *const NSString,
        delegate: *const NSString,
    ) -> i32;
}

define_class!(
    // SAFETY: nom propre au banc, pas d’ivars, appels UIKit sur le fil principal.
    #[unsafe(super = NSObject)]
    #[name = "SillageLabDelegate"]
    #[thread_kind = MainThreadOnly]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn launch(&self, app: &AnyObject, _options: Option<&AnyObject>) -> Bool {
            let args = std::env::args().skip(1).collect::<Vec<_>>();
            let [name, mode, display] = args.as_slice() else { return Bool::NO };
            if !matches!(name.as_str(), "264-720.mp4" | "265-720.mp4" | "264-1080.mp4" |
                       "265-1080.mp4" | "264-2160.mp4" | "265-2160.mp4" | "264-1080-long.mp4") {
                return Bool::NO;
            }
            if display == "visible" {
                // Cette app de mesure quitte dès la fin du film. Maintenir
                // l’écran actif uniquement pendant la lecture au premier plan.
                if matches!(mode.as_str(), "paced" | "rgba" | "auto") {
                    // SAFETY: UIKit passe UIApplication au délégué sur le fil principal.
                    unsafe { let _: () = msg_send![app, setIdleTimerDisabled: Bool::YES]; }
                }
                self.show();
            } else if display == "background" {
                // SAFETY: UIKit accepte un gestionnaire nil. Le processus se termine
                // dès le relevé terminé. Pas de demande de prolongation répétée.
                unsafe {
                    let _: usize = msg_send![app, beginBackgroundTaskWithExpirationHandler: std::ptr::null::<AnyObject>()];
                }
            } else {
                return Bool::NO;
            }
            let name = name.clone();
            let mode = mode.clone();
            let presenting = display == "visible" && matches!(mode.as_str(), "paced" | "rgba" | "auto");
            std::thread::spawn(move || {
                if presenting {
                    // Ce fil est dédié à la conversion RV32 et aux échéances
                    // de présentation. Les décodeurs gardent leur priorité.
                    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
                    // SAFETY: ABI de pthread/qos.h. La demande concerne ce
                    // seul fil et se termine avec lui. Aucun pointeur.
                    let ok = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
                    INTERACTIVE.store(ok == 0, Ordering::Relaxed);
                }
                let exe = std::env::current_exe().expect("Binaire");
                let path = exe.with_file_name(&name);
                println!("BEGIN {name} {mode}");
                if let Err(e) = super::measure(&path, &mode) {
                    eprintln!("ERREUR {e:#}");
                    std::process::exit(1);
                }
                std::process::exit(0);
            });
            Bool::YES
        }

        #[unsafe(method(applicationWillResignActive:))]
        fn inactive(&self, _app: &AnyObject) {
            println!("PROGRESS inactive {}", FRAMES.load(Ordering::Relaxed));
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _: &AnyObject) {
            let frames = FRAMES.load(Ordering::Relaxed);
            let name = std::env::args().nth(1).unwrap_or_default();
            let expected = super::expected_frames(&name);
            let msg = NSString::from_str(&format!("Sillage   ·   Test de décodage\n{name}    —    {frames} / {expected} images"));
            LABEL.with(|cell| {
                if let Some(label) = cell.get() {
                    // SAFETY: le UILabel et son texte sont valides sur le fil principal.
                    unsafe { let _: () = msg_send![&**label, setText: &*msg]; }
                }
            });
        }
    }
);

impl Delegate {
    fn show(&self) {
        // SAFETY: signatures UIKit de l’SDK tvOS. Le contrôleur retient la vue,
        // les références de la fenêtre et du texte restent sur le fil principal.
        unsafe {
            let screen: Retained<AnyObject> = msg_send![class!(UIScreen), mainScreen];
            let rect: NSRect = msg_send![&*screen, bounds];
            let allocated: Allocated<AnyObject> = msg_send![class!(UIWindow), alloc];
            let win: Retained<AnyObject> = msg_send![allocated, initWithFrame: rect];
            let ctrl: Retained<AnyObject> = msg_send![class!(UIViewController), new];
            let label: Retained<AnyObject> = msg_send![class!(UILabel), new];
            let white: Retained<AnyObject> = msg_send![class!(UIColor), whiteColor];
            let black: Retained<AnyObject> = msg_send![class!(UIColor), blackColor];
            let _: () = msg_send![&*label, setTextColor: &*white];
            let _: () = msg_send![&*label, setBackgroundColor: &*black];
            let _: () = msg_send![&*label, setNumberOfLines: 2isize];
            let _: () = msg_send![&*label, setTextAlignment: 1isize];
            let _: () = msg_send![&*ctrl, setView: &*label];
            let _: () = msg_send![&*win, setRootViewController: &*ctrl];
            let _: () = msg_send![&*win, makeKeyAndVisible];
            WINDOW.with(|c| c.set(win).unwrap());
            LABEL.with(|c| c.set(label).unwrap());
            let _: Retained<AnyObject> = msg_send![class!(NSTimer),
                scheduledTimerWithTimeInterval: 0.5f64, target: self,
                selector: sel!(tick:), userInfo: std::ptr::null::<AnyObject>(), repeats: Bool::YES];
        }
    }
}

pub fn start() {
    let _ = Delegate::class();
    let mut args: Vec<_> = std::env::args()
        .map(|s| CString::new(s).unwrap().into_bytes_with_nul())
        .collect();
    let mut argv: Vec<_> = args.iter_mut().map(|s| s.as_mut_ptr().cast()).collect();
    argv.push(std::ptr::null_mut());
    // SAFETY: argv se termine par un pointeur nul, les chaînes restent vivantes
    // pendant toute la boucle UIKit et la classe du délégué est enregistrée.
    unsafe {
        UIApplicationMain(
            args.len() as i32,
            argv.as_mut_ptr(),
            std::ptr::null(),
            ns_string!("SillageLabDelegate"),
        );
    }
}

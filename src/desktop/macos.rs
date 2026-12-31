use crate::i18n::tr;
use objc2::{
    class, declare_class, msg_send, msg_send_id, mutability,
    rc::{autoreleasepool, Allocated, Retained},
    runtime::AnyObject,
    sel, ClassType, DeclaredClass,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSString};
use std::cell::Cell;

// NSWorkspace delivers display sleep/wake and fast user switching on its
// workspace notification center. Keep independent causes so a screen wake
// cannot resume a different, still inactive session.
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSWorkspaceScreensDidSleepNotification: &'static NSString;
    static NSWorkspaceScreensDidWakeNotification: &'static NSString;
    static NSWorkspaceSessionDidResignActiveNotification: &'static NSString;
    static NSWorkspaceSessionDidBecomeActiveNotification: &'static NSString;
}

struct TargetState {
    ui: slint::Weak<crate::App>,
    inactive: Cell<u8>,
}

declare_class!(
    struct MenuTarget;
    unsafe impl ClassType for MenuTarget {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "PulsePadMenuTarget";
    }
    impl DeclaredClass for MenuTarget { type Ivars = TargetState; }
    unsafe impl NSObjectProtocol for MenuTarget {}
    unsafe impl MenuTarget {
        #[method(activityChanged:)]
        fn activity_changed(&self, note: &AnyObject) {
            let state = self.ivars();
            let name: Retained<NSString> = unsafe { msg_send_id![note, name] };
            let old = state.inactive.get();
            let next = unsafe {
                if &*name == NSWorkspaceScreensDidSleepNotification { old | 1 }
                else if &*name == NSWorkspaceScreensDidWakeNotification { old & !1 }
                else if &*name == NSWorkspaceSessionDidResignActiveNotification { old | 2 }
                else { old & !2 }
            };
            state.inactive.set(next);
            if (old == 0) != (next == 0) {
                let _ = state.ui.upgrade_in_event_loop(move |ui| {
                    ui.invoke_desktop_action(if next == 0 { "unlock" } else { "lock" }.into());
                });
            }
        }
        #[method(perform:)]
        fn perform(&self, sender: &AnyObject) {
            let tag:isize=unsafe {msg_send![sender, tag]};
            if let Some(ui)=self.ivars().ui.upgrade() {
                ui.invoke_desktop_action(match tag {1=>"mini",2=>"quit",_=>"toggle"}.into());
            }
        }
    }
);
pub struct Desktop {
    item: Retained<AnyObject>,
    target: Retained<MenuTarget>,
    center: Retained<AnyObject>,
    count: Cell<isize>,
}
impl Desktop {
    pub fn new(ui: slint::Weak<crate::App>) -> Self {
        autoreleasepool(|_| unsafe {
            // Created from the AppKit event thread after the production window.
            assert_ne!(libc::pthread_main_np(), 0);
            let mtm = MainThreadMarker::new_unchecked();
            let target = mtm.alloc::<MenuTarget>().set_ivars(TargetState {
                ui,
                inactive: Cell::new(0),
            });
            let target: Retained<MenuTarget> = msg_send_id![super(target), init];
            let ws: Retained<AnyObject> = msg_send_id![class!(NSWorkspace), sharedWorkspace];
            let center: Retained<AnyObject> = msg_send_id![&*ws, notificationCenter];
            for name in [
                NSWorkspaceScreensDidSleepNotification,
                NSWorkspaceScreensDidWakeNotification,
                NSWorkspaceSessionDidResignActiveNotification,
                NSWorkspaceSessionDidBecomeActiveNotification,
            ] {
                let _: () = msg_send![&*center,addObserver:&*target selector:sel!(activityChanged:) name:name object:std::ptr::null::<AnyObject>()];
            }
            let bar: Retained<AnyObject> = msg_send_id![class!(NSStatusBar), systemStatusBar];
            let item: Retained<AnyObject> = msg_send_id![&*bar,statusItemWithLength:28f64];
            let button: *mut AnyObject = msg_send![&*item, button];
            let _: () = msg_send![button,setTitle:&*NSString::from_str("⌁")];
            let menu: Retained<AnyObject> = msg_send_id![class!(NSMenu), new];
            for (tag, title) in [tr("tray.toggle"), tr("tray.mini"), tr("tray.quit")]
                .iter()
                .enumerate()
            {
                let entry: Allocated<AnyObject> = msg_send_id![class!(NSMenuItem), alloc];
                let entry: Retained<AnyObject> = msg_send_id![entry,initWithTitle:&*NSString::from_str(title) action:sel!(perform:) keyEquivalent:&*NSString::from_str("")];
                let _: () = msg_send![&*entry,setTarget:&*target];
                let _: () = msg_send![&*entry,setTag:tag as isize];
                let _: () = msg_send![&*menu,addItem:&*entry];
            }
            let _: () = msg_send![&*item,setMenu:&*menu];
            Self {
                item,
                target,
                center,
                count: Cell::new({
                    let board: Retained<AnyObject> =
                        msg_send_id![class!(NSPasteboard), generalPasteboard];
                    msg_send![&*board, changeCount]
                }),
            }
        })
    }
    pub fn language_changed(&self) {
        autoreleasepool(|_| unsafe {
            let menu: Retained<AnyObject> = msg_send_id![&*self.item, menu];
            for (index, title) in [tr("tray.toggle"), tr("tray.mini"), tr("tray.quit")]
                .iter()
                .enumerate()
            {
                let entry: Retained<AnyObject> = msg_send_id![&*menu, itemAtIndex:index as isize];
                let _: () = msg_send![&*entry, setTitle:&*NSString::from_str(title)];
            }
        });
    }
    pub fn reading(&self, cpu: Option<u8>) {
        autoreleasepool(|_| unsafe {
            let title = cpu.map_or_else(|| "⌁".into(), |n| format!("{n}%"));
            let button: *mut AnyObject = msg_send![&*self.item, button];
            let length = if cpu.is_some() { 50f64 } else { 28f64 };
            let _: () = msg_send![&*self.item,setLength:length];
            let _: () = msg_send![button,setTitle:&*NSString::from_str(&title)];
        });
    }
    pub fn available(&self) -> bool {
        true
    }
    pub fn set_clipboard_paused(&self, paused: bool) {
        if !paused {
            // Advance the baseline without reading the private pasteboard.
            autoreleasepool(|_| unsafe {
                let board: Retained<AnyObject> =
                    msg_send_id![class!(NSPasteboard), generalPasteboard];
                self.count.set(msg_send![&*board, changeCount]);
            });
        }
    }
    pub fn clipboard(&self, _generation: i32) -> Option<String> {
        autoreleasepool(|_| unsafe {
            let board: Retained<AnyObject> = msg_send_id![class!(NSPasteboard), generalPasteboard];
            let count: isize = msg_send![&*board, changeCount];
            if self.count.replace(count) == count {
                return None;
            }
            let text: Option<Retained<NSString>> =
                msg_send_id![&*board,stringForType:&*NSString::from_str("public.utf8-plain-text")];
            let text = text?;
            // Bound the UTF-16 length before allocating a Rust copy.
            if text.length() > 8192 {
                return None;
            }
            Some(text.to_string())
        })
    }
    #[allow(deprecated)]
    pub fn notify(&self, text: &str) {
        use objc2_foundation::{NSUserNotification, NSUserNotificationCenter};
        autoreleasepool(|_| unsafe {
            // Native delivery is best-effort when the app has no notification permission.
            let n = NSUserNotification::new();
            n.setTitle(Some(&NSString::from_str("PulsePad")));
            n.setInformativeText(Some(&NSString::from_str(text)));
            NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&n);
        });
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        autoreleasepool(|_| unsafe {
            let bar: Retained<AnyObject> = msg_send_id![class!(NSStatusBar), systemStatusBar];
            let _: () = msg_send![&*self.center, removeObserver:&*self.target];
            let _: () = msg_send![&*bar,removeStatusItem:&*self.item];
        });
    }
}

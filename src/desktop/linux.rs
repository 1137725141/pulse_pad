use crate::i18n::tr;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
use zbus::{
    blocking::{connection::Builder, Connection, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};
type SendAction = Arc<dyn Fn(&str) + Send + Sync>;
enum Message {
    Language,
    Notify(String),
    Reading(Option<u8>),
}
struct Item(SendAction, Arc<std::sync::atomic::AtomicU8>);
#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, _x: i32, _y: i32) {
        (self.0)("toggle");
    }
    fn secondary_activate(&self, _x: i32, _y: i32) {
        (self.0)("mini");
    }
    fn context_menu(&self, _x: i32, _y: i32) {}
    #[zbus(property)]
    fn category(&self) -> &str {
        "SystemServices"
    }
    #[zbus(property)]
    fn id(&self) -> &str {
        "pulse_pad"
    }
    #[zbus(property)]
    fn title(&self) -> String {
        match self.1.load(Ordering::Relaxed) {
            255 => "PulsePad".into(),
            v => format!("CPU {v}%"),
        }
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        if self.1.load(Ordering::Relaxed) == 255 {
            "pulse_pad"
        } else {
            ""
        }
    }
    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        let mut pixels = vec![0u8; 22 * 22 * 4];
        let cpu = self.1.load(Ordering::Relaxed);
        if cpu <= 100 {
            let digits = [
                0x7b6f, 0x2492, 0x73e7, 0x73cf, 0x5bc9, 0x79cf, 0x79ef, 0x7249, 0x7bef, 0x7bcf,
            ];
            let text = cpu.to_string();
            for (i, digit) in text.bytes().enumerate() {
                for bit in 0..15 {
                    if digits[(digit - b'0') as usize] & (1 << (14 - bit)) == 0 {
                        continue;
                    }
                    let x = 12 - text.len() * 4 + i * 8 + bit % 3 * 2;
                    let y = 5 + bit / 3 * 2;
                    for j in [0, 1, 22, 23] {
                        let n = (y * 22 + x + j) * 4;
                        pixels[n..n + 4].copy_from_slice(&[255, 210, 236, 255]);
                    }
                }
            }
            for x in 0..(cpu as usize * 22 / 100) {
                let i = (18 * 22 + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[255, 102, 173, 255]);
            }
            return vec![(22, 22, pixels)];
        }
        for x in 2..20 {
            let y = if x < 8 {
                11
            } else if x < 11 {
                5
            } else if x < 14 {
                16
            } else {
                11
            };
            for dy in 0..2 {
                let i = ((y + dy) * 22 + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[255, 102, 173, 255]);
            }
        }
        vec![(22, 22, pixels)]
    }
    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from("/Menu").unwrap()
    }
    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }
}
struct Menu(SendAction, Arc<std::sync::atomic::AtomicU32>);
type Properties = HashMap<String, OwnedValue>;
type Layout = (i32, Properties, Vec<OwnedValue>);
fn properties(id: i32) -> Properties {
    let mut p = Properties::new();
    if id == 0 {
        p.insert(
            "children-display".into(),
            Value::from("submenu").try_to_owned().unwrap(),
        );
    }
    if let Some(label) = ["", tr("tray.toggle"), tr("tray.mini"), tr("tray.quit")].get(id as usize)
    {
        p.insert("label".into(), Value::from(*label).try_to_owned().unwrap());
        p.insert("enabled".into(), true.into());
        p.insert("visible".into(), true.into());
    }
    p
}
#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, Layout) {
        let children = if parent_id == 0 {
            (1..=3)
                .map(|id| {
                    Value::from((id, properties(id), Vec::<OwnedValue>::new()))
                        .try_to_owned()
                        .unwrap()
                })
                .collect()
        } else {
            vec![]
        };
        (
            self.1.load(Ordering::Relaxed),
            (parent_id, properties(parent_id), children),
        )
    }
    fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Properties)> {
        ids.into_iter().map(|id| (id, properties(id))).collect()
    }
    fn event(&self, id: i32, event_id: &str, _data: OwnedValue, _timestamp: u32) {
        if event_id == "clicked" {
            if let Some(action) = ["", "toggle", "mini", "quit"].get(id as usize) {
                (self.0)(action);
            }
        }
    }
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }
    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }
    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }
}

pub struct Desktop {
    pub available: Arc<AtomicBool>,
    ui: slint::Weak<crate::App>,
    generation: std::cell::Cell<i32>,
    clipboard: std::cell::RefCell<Option<super::clipboard_x11::Reader>>,
    tx: mpsc::SyncSender<Message>,
}
impl Desktop {
    pub fn new(ui: slint::Weak<crate::App>) -> Self {
        let available = Arc::new(AtomicBool::new(false));
        let ready = available.clone();
        let clipboard_ui = ui.clone();
        let (tx, rx) = mpsc::sync_channel::<Message>(8);
        // All bus discovery and notifications stay off the software event thread.
        let _ = std::thread::Builder::new()
            .name("pulse-desktop".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let appearance_ui = ui.clone();
                let callback: SendAction = Arc::new(move |action| {
                    let action = action.to_owned();
                    let _ =
                        ui.upgrade_in_event_loop(move |w| w.invoke_desktop_action(action.into()));
                });
                let cpu = Arc::new(std::sync::atomic::AtomicU8::new(255));
                let revision = Arc::new(std::sync::atomic::AtomicU32::new(1));
                let Ok(c) = Builder::session()
                    .and_then(|b| {
                        b.serve_at("/StatusNotifierItem", Item(callback.clone(), cpu.clone()))
                    })
                    .and_then(|b| b.serve_at("/Menu", Menu(callback.clone(), revision.clone())))
                    .and_then(|b| b.build())
                else {
                    return;
                };
                // Use the bus connection's own executor. No polling thread or
                // periodic round trip is needed when the session stays active.
                let _appearance = c.inner().executor().spawn(
                    watch_appearance(c.inner().clone(), appearance_ui),
                    "pulse-appearance",
                );
                let connection = c.inner().clone();
                let _watch = c.inner().executor().spawn(
                    async move {
                        use zbus::export::futures_core::Stream;
                        let name = "org.gnome.ScreenSaver";
                        let Ok(proxy) =
                            zbus::Proxy::new(&connection, name, "/org/gnome/ScreenSaver", name)
                                .await
                        else {
                            return;
                        };
                        let Ok(mut changes) = proxy.receive_signal("ActiveChanged").await else {
                            return;
                        };
                        let report = |active| callback(if active { "lock" } else { "unlock" });
                        if let Ok(active) = proxy.call::<_, _, bool>("GetActive", &()).await {
                            report(active);
                        }
                        while let Some(message) = std::future::poll_fn(|cx| {
                            std::pin::Pin::new(&mut changes).poll_next(cx)
                        })
                        .await
                        {
                            if let Ok(active) = message.body().deserialize::<bool>() {
                                report(active);
                            }
                        }
                    },
                    "pulse-lock",
                );
                loop {
                    // GNOME's tray extension can appear after application startup.
                    // Re-register on this slow worker and detect host disappearance.
                    ready.store(register_tray(&c), Ordering::Release);
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
                    loop {
                        match rx.recv_timeout(
                            deadline.saturating_duration_since(std::time::Instant::now()),
                        ) {
                            Ok(Message::Notify(text)) => notify(&c, &text),
                            Ok(Message::Language) => {
                                let next = revision.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
                                let _ = c.emit_signal(
                                    None::<&str>,
                                    "/Menu",
                                    "com.canonical.dbusmenu",
                                    "LayoutUpdated",
                                    &(next, 0i32),
                                );
                            }
                            Ok(Message::Reading(value)) => {
                                cpu.store(value.unwrap_or(255), Ordering::Relaxed);
                                for signal in ["NewIcon", "NewTitle"] {
                                    let _ = c.emit_signal(
                                        None::<&str>,
                                        "/StatusNotifierItem",
                                        "org.kde.StatusNotifierItem",
                                        signal,
                                        &(),
                                    );
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => break,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                }
            });
        Self {
            available,
            tx,
            ui: clipboard_ui,
            generation: Default::default(),
            clipboard: Default::default(),
        }
    }
    pub fn set_clipboard_paused(&self, paused: bool) {
        // Drop both the XFixes subscription and any outstanding selection
        // conversion. A new reader never fetches the pre-existing owner.
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        *self.clipboard.borrow_mut() = if paused {
            None
        } else {
            super::clipboard_x11::Reader::new(self.ui.clone(), generation)
        };
    }
    pub fn clipboard(&self, generation: i32) -> Option<String> {
        if generation != self.generation.get() {
            return None;
        }
        let (text, more) = self.clipboard.borrow_mut().as_mut()?.poll();
        if more {
            let _ = self
                .ui
                .upgrade_in_event_loop(move |w| w.invoke_clip_ready(generation));
        }
        text
    }
    pub fn language_changed(&self) {
        let _ = self.tx.try_send(Message::Language);
    }
    pub fn reading(&self, cpu: Option<u8>) {
        let _ = self.tx.try_send(Message::Reading(cpu));
    }
    pub fn notify(&self, text: &str) {
        let _ = self.tx.try_send(Message::Notify(text.to_owned()));
    }
    pub fn available(&self) -> bool {
        self.available.load(Ordering::Acquire)
    }
}
fn register_tray(c: &Connection) -> bool {
    let Ok(watcher) = Proxy::new(
        c,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    ) else {
        return false;
    };
    watcher
        .get_property::<bool>("IsStatusNotifierHostRegistered")
        .unwrap_or(false)
        && watcher
            .call::<_, _, ()>("RegisterStatusNotifierItem", &"/StatusNotifierItem")
            .is_ok()
}
fn notify(c: &Connection, text: &str) {
    if let Ok(p) = Proxy::new(
        c,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    ) {
        let _: zbus::Result<u32> = p.call(
            "Notify",
            &(
                "PulsePad",
                0u32,
                "pulse_pad",
                "PulsePad",
                text.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;"),
                Vec::<String>::new(),
                HashMap::<String, OwnedValue>::new(),
                6000i32,
            ),
        );
    }
}

// Winit does not send ThemeChanged on X11 or Wayland. Use the existing
// desktop bus, keeping a single subscription even across manual overrides.
async fn watch_appearance(connection: zbus::Connection, ui: slint::Weak<crate::App>) {
    use zbus::export::futures_core::Stream;
    const KEYS: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");
    let Ok(portal) = zbus::Proxy::new(
        &connection,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .await
    else {
        return;
    };
    let Ok(mut changes) = portal
        .receive_signal_with_args("SettingChanged", &[(0, KEYS.0), (1, KEYS.1)])
        .await
    else {
        return;
    };
    let publish = |value: OwnedValue| {
        if let Some(light) = portal_light(&value) {
            let _ = ui.upgrade_in_event_loop(move |w| w.invoke_system_theme(light));
        }
    };
    // Older Ubuntu portals use Read and wrap the value in a second variant.
    for method in ["ReadOne", "Read"] {
        if let Ok(value) = portal.call::<_, _, OwnedValue>(method, &KEYS).await {
            publish(value);
            break;
        }
    }
    while let Some(msg) =
        std::future::poll_fn(|cx| std::pin::Pin::new(&mut changes).poll_next(cx)).await
    {
        if let Ok((_, _, value)) = msg.body().deserialize::<(String, String, OwnedValue)>() {
            publish(value);
        }
    }
}

fn portal_light(value: &OwnedValue) -> Option<bool> {
    match value.downcast_ref::<u32>().ok()? {
        // GNOME's default (no preference) uses its light appearance.
        0 | 2 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

#[test]
fn portal_colour_preference_handles_legacy_and_malformed_values() {
    for (n, expected) in [
        (0u32, Some(true)),
        (1, Some(false)),
        (2, Some(true)),
        (7, None),
    ] {
        assert_eq!(portal_light(&OwnedValue::from(n)), expected);
        let nested = Value::new(Value::from(n)).try_to_owned().unwrap();
        assert_eq!(portal_light(&nested), expected);
    }
    assert_eq!(portal_light(&OwnedValue::from(true)), None);
}

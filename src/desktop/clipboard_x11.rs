//! Bounded asynchronous selection reads, including owner-preserving clipboard updates.
use x11rb::{
    connection::Connection,
    protocol::{
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{ConnectionExt as _, CreateWindowAux, WindowClass},
        Event,
    },
    rust_connection::RustConnection,
};
pub struct Reader {
    watch: Option<super::readable::Readable>,
    c: RustConnection,
    window: u32,
    selection: u32,
    target: u32,
    property: u32,
}
impl Reader {
    pub fn new(ui: slint::Weak<crate::App>, generation: i32) -> Option<Self> {
        let (c, screen) = x11rb::connect(None).ok()?;
        let root = c.setup().roots.get(screen)?.root;
        let window = c.generate_id().ok()?;
        c.create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )
        .ok()?
        .check()
        .ok()?;
        let atom = |name: &[u8]| {
            c.intern_atom(false, name)
                .ok()?
                .reply()
                .ok()
                .map(|r| r.atom)
        };
        let selection = atom(b"CLIPBOARD")?;
        let target = atom(b"UTF8_STRING")?;
        let property = atom(b"PULSE_PAD_TEXT")?;
        c.xfixes_query_version(5, 0).ok()?.reply().ok()?;
        c.xfixes_select_selection_input(
            window,
            selection,
            SelectionEventMask::SET_SELECTION_OWNER
                | SelectionEventMask::SELECTION_WINDOW_DESTROY
                | SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )
        .ok()?;
        c.flush().ok()?;
        // The descriptor only signals readability. All X11 interaction,
        // including cancellation, happens on the UI thread.
        let watch = super::readable::Readable::listen(c.stream(), move || {
            ui.upgrade_in_event_loop(move |w| w.invoke_clip_ready(generation))
                .is_ok()
        })
        .ok()?;
        Some(Self {
            watch: Some(watch),
            c,
            window,
            selection,
            target,
            property,
        })
    }
    pub fn poll(&mut self) -> (Option<String>, bool) {
        let mut result = None;
        let mut changed = false;
        let mut drained = false;
        for _ in 0..32 {
            let Some(event) = self.c.poll_for_event().ok().flatten() else {
                drained = true;
                break;
            };
            match event {
                Event::XfixesSelectionNotify(e) => {
                    // Never request a pre-existing owner on subscription.
                    changed = e.owner != 0;
                }
                Event::SelectionNotify(e) => {
                    if e.property != self.property {
                        continue;
                    }
                    if let Ok(cookie) =
                        self.c
                            .get_property(true, self.window, self.property, self.target, 0, 2049)
                    {
                        if let Ok(p) = cookie.reply() {
                            if p.type_ == self.target
                                && p.format == 8
                                && p.bytes_after == 0
                                && p.value.len() <= 8192
                            {
                                result = String::from_utf8(p.value).ok();
                            }
                        }
                    }
                    let _ = self.c.delete_property(self.window, self.property);
                }
                _ => {}
            }
        }
        if changed {
            let _ = self.c.convert_selection(
                self.window,
                self.selection,
                self.target,
                self.property,
                x11rb::CURRENT_TIME,
            );
            let _ = self.c.flush();
        }
        if let Some(watch) = &self.watch {
            if drained {
                watch.rearm();
            }
        }
        (result, !drained)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.watch.take();
        let _ = self.c.destroy_window(self.window);
        let _ = self.c.flush();
    }
}

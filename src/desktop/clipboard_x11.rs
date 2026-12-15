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
    c: RustConnection,
    window: u32,
    selection: u32,
    target: u32,
    property: u32,
    changed: bool,
    pending: Option<std::time::Instant>,
}
impl Reader {
    pub fn new() -> Option<Self> {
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
        Some(Self {
            c,
            window,
            selection,
            target,
            property,
            // Only new owners after subscription may be read, never an item
            // copied while PulsePad was paused or not running.
            changed: false,
            pending: None,
        })
    }
    pub fn poll(&mut self) -> Option<String> {
        let mut result = None;
        for _ in 0..32 {
            let Some(event) = self.c.poll_for_event().ok().flatten() else {
                break;
            };
            match event {
                Event::XfixesSelectionNotify(_) => self.changed = true,
                Event::SelectionNotify(e) => {
                    self.pending = None;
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
        if self.pending.is_some_and(|t| t.elapsed().as_secs() >= 2) {
            self.pending = None;
        }
        if self.changed && self.pending.is_none() {
            self.changed = false;
            self.pending = Some(std::time::Instant::now());
            let _ = self.c.convert_selection(
                self.window,
                self.selection,
                self.target,
                self.property,
                x11rb::CURRENT_TIME,
            );
            let _ = self.c.flush();
        }
        result
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.c.destroy_window(self.window);
        let _ = self.c.flush();
    }
}

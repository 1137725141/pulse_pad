//! An invisible window on Winit's GUI thread receives Shell, clipboard and
//! session messages. Only queued Slint callbacks touch application state.
use crate::i18n::tr;
use std::{
    cell::Cell,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, RemoteDesktop::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
const ICON: u32 = WM_APP + 1;
const TEXT: u32 = 13; // CF_UNICODETEXT

struct State {
    ui: slint::Weak<crate::App>,
    paused: Cell<bool>,
    sequence: Cell<u32>,
    tray: Cell<bool>,
    taskbar: u32,
    cpu: Cell<Option<u8>>,
}
fn put(buffer: &mut [u16], text: &str) {
    let mut at = 0;
    for c in text.chars() {
        if at + c.len_utf16() >= buffer.len() {
            break;
        }
        at += c.encode_utf16(&mut buffer[at..]).len();
    }
    buffer[at] = 0;
}
fn icon(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}
impl State {
    fn action(&self, action: &'static str) {
        let _ = self
            .ui
            .upgrade_in_event_loop(move |w| w.invoke_desktop_action(action.into()));
    }
    fn show(&self, hwnd: HWND, add: bool) {
        let mut item = icon(hwnd);
        item.uFlags = NIF_TIP;
        put(
            &mut item.szTip,
            &self
                .cpu
                .get()
                .map_or_else(|| "PulsePad".into(), |n| format!("PulsePad · CPU {n}%")),
        );
        unsafe {
            if add {
                item.uFlags |= NIF_ICON | NIF_MESSAGE;
                item.uCallbackMessage = ICON;
                item.hIcon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
                if item.hIcon.is_null() {
                    item.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
                }
                self.tray.set(Shell_NotifyIconW(NIM_ADD, &item) != 0);
            } else if self.tray.get() {
                Shell_NotifyIconW(NIM_MODIFY, &item);
            }
        }
    }
    unsafe fn menu(&self, hwnd: HWND) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let mut title = [0u16; 96];
        put(&mut title, tr("tray.toggle"));
        AppendMenuW(menu, MF_STRING, 1, title.as_ptr());
        put(&mut title, tr("tray.mini"));
        AppendMenuW(menu, MF_STRING, 2, title.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        put(&mut title, tr("tray.quit"));
        AppendMenuW(menu, MF_STRING, 3, title.as_ptr());
        let mut pos = POINT::default();
        GetCursorPos(&mut pos);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match id {
            1 => self.action("toggle"),
            2 => self.action("mini"),
            3 => self.action("quit"),
            _ => {}
        }
    }
}
unsafe extern "system" fn dispatch(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    // Desktop owns the Box for the entire lifetime of the registered window.
    if let Some(s) = ptr.as_ref() {
        match msg {
            ICON => match l as u32 {
                WM_LBUTTONUP => s.action("toggle"),
                WM_RBUTTONUP => s.menu(hwnd),
                _ => {}
            },
            WM_CLIPBOARDUPDATE if !s.paused.get() => {
                let seq = GetClipboardSequenceNumber();
                if seq != s.sequence.get() {
                    let _ =
                        s.ui.upgrade_in_event_loop(move |ui| ui.invoke_clip_ready(seq as i32));
                }
            }
            WM_WTSSESSION_CHANGE => match w as u32 {
                WTS_SESSION_LOCK => s.action("lock"),
                WTS_SESSION_UNLOCK => s.action("unlock"),
                _ => {}
            },
            WM_ENDSESSION if w != 0 => s.action("quit"),
            n if n != 0 && n == s.taskbar => s.show(hwnd, true),
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        return 0;
    }
    DefWindowProcW(hwnd, msg, w, l)
}

pub struct Desktop {
    hwnd: HWND,
    state: Box<State>,
}
impl Desktop {
    // Win32 constructs a new popup with the current labels on every right click.
    pub fn language_changed(&self) {}
    pub fn new(ui: slint::Weak<crate::App>) -> Self {
        unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                hInstance: module,
                lpfnWndProc: Some(dispatch),
                lpszClassName: w!("PulsePadEvents"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.lpszClassName,
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            let state = Box::new(State {
                ui,
                paused: Cell::new(true),
                sequence: Cell::new(GetClipboardSequenceNumber()),
                tray: Cell::new(false),
                taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
                cpu: Cell::new(None),
            });
            if !hwnd.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(&*state) as isize);
                WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
                state.show(hwnd, true);
            }
            Self { hwnd, state }
        }
    }
    pub fn available(&self) -> bool {
        self.state.tray.get()
    }
    pub fn reading(&self, cpu: Option<u8>) {
        if self.state.cpu.replace(cpu) != cpu && self.available() {
            self.state.show(self.hwnd, false);
        }
    }
    pub fn notify(&self, text: &str) {
        if !self.available() {
            return;
        }
        let mut item = icon(self.hwnd);
        item.uFlags = NIF_INFO;
        item.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        put(&mut item.szInfoTitle, "PulsePad");
        put(&mut item.szInfo, text);
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &item);
        }
    }
    pub fn set_clipboard_paused(&self, paused: bool) {
        if self.hwnd.is_null() || self.state.paused.replace(paused) == paused {
            return;
        }
        unsafe {
            self.state.sequence.set(GetClipboardSequenceNumber());
            if paused {
                RemoveClipboardFormatListener(self.hwnd);
            } else {
                AddClipboardFormatListener(self.hwnd);
            }
        }
    }
    pub fn clipboard(&self, generation: i32) -> Option<String> {
        unsafe {
            let seq = generation as u32;
            if self.state.paused.get()
                || seq == self.state.sequence.get()
                || seq != GetClipboardSequenceNumber()
                || IsClipboardFormatAvailable(TEXT) == 0
                || OpenClipboard(self.hwnd) == 0
            {
                return None;
            }
            let mut result = None;
            let h = GetClipboardData(TEXT);
            if !h.is_null() {
                let len = GlobalSize(h) / 2;
                let p = GlobalLock(h).cast::<u16>();
                if !p.is_null() {
                    let data = std::slice::from_raw_parts(p, len.min(8193));
                    if let Some(n) = data.iter().position(|v| *v == 0) {
                        result = String::from_utf16(&data[..n])
                            .ok()
                            .filter(|t| t.len() <= 8192);
                    }
                    GlobalUnlock(h);
                }
            }
            self.state.sequence.set(GetClipboardSequenceNumber());
            CloseClipboard();
            result
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe {
                self.set_clipboard_paused(true);
                WTSUnRegisterSessionNotification(self.hwnd);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                Shell_NotifyIconW(NIM_DELETE, &icon(self.hwnd));
                DestroyWindow(self.hwnd);
            }
        }
    }
}
#[test]
fn tray_text_preserves_surrogate_pairs_and_terminator() {
    let mut line = [0; 4];
    put(&mut line, "abcde");
    assert_eq!(line, [97, 98, 99, 0]);
    put(&mut line, "ab🌙");
    assert_eq!(line[2], 0);
}

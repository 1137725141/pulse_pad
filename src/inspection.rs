//! Local, user-initiated inspection. Never use display text as a file path or PID.
use crate::i18n::tr;
use crate::{App, DetailRow, Inspection, Session};
use slint::{ComponentHandle, Model, TimerMode};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

fn folder_title(path: &Path) -> String {
    // Keep the current folder recognisable even when the complete path would
    // extend past the edge. Copy/open always receive the untouched PathBuf.
    let name = path.to_string_lossy().replace(char::is_control, " ");
    if name == "/" || path == crate::collectors::storage::root() {
        return String::new();
    }
    let mut width = 0;
    for (offset, c) in name.char_indices().rev() {
        width += if c.is_ascii() { 7 } else { 12 };
        if width > 246 {
            let tail = &name[offset + c.len_utf8()..];
            return format!("…{tail}");
        }
    }
    name
}

#[derive(Default)]
pub(crate) struct Folder {
    pub path: PathBuf,
    pub entries: Vec<PathBuf>,
    pub rows: Option<Vec<DetailRow>>,
}

pub(crate) struct Browser {
    pub current: Folder,
    pub stopped: bool,
    // Cache only ancestors, not a growing map of everything ever visited.
    parents: Vec<Folder>,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            current: Folder {
                path: crate::collectors::storage::root(),
                ..Folder::default()
            },
            parents: Vec::new(),
            stopped: false,
        }
    }
}

impl Browser {
    fn down(&mut self, entry: &Path) -> bool {
        if entry.parent() != Some(&self.current.path)
            || !self.current.entries.iter().any(|p| p == entry)
        {
            return false;
        }
        let old = std::mem::replace(
            &mut self.current,
            Folder {
                path: entry.into(),
                ..Folder::default()
            },
        );
        if self.parents.len() >= 16 {
            self.parents.remove(1);
        }
        self.parents.push(old);
        true
    }
    fn up(&mut self) -> bool {
        let Some(parent) = self.current.path.parent() else {
            return false;
        };
        self.current = if self.parents.last().is_some_and(|p| p.path == parent) {
            self.parents.pop().unwrap()
        } else {
            Folder {
                path: parent.into(),
                ..Folder::default()
            }
        };
        true
    }
    pub fn reset(&mut self) {
        self.stopped = false;
        if !self.parents.is_empty() {
            self.current = self.parents.remove(0);
            self.parents.clear();
        }
    }
    pub fn refresh(&mut self) {
        self.stopped = false;
        self.current.rows = None;
        self.current.entries.clear();
    }
}
impl Session {
    fn can_browse(&self, ui: &App) -> bool {
        self.selected.get() == 0
            && !ui.get_vps()
            && !ui.get_masked()
            && !self.locked.get()
            && !self.view_paused.get()
            && ui.get_drawer_key() == "storage"
    }

    fn show_folder(&self, ui: &App) {
        self.cancel(ui);
        self.update_rows(Vec::new());
        self.browser.borrow_mut().stopped = false;
        let title = folder_title(&self.browser.borrow().current.path);
        ui.global::<Inspection>().set_directory(title.into());
        self.request(ui);
    }

    fn folder_action(&self, ui: &App, action: &str) {
        if !self.can_browse(ui) {
            return;
        }
        self.click_timer.stop();
        let path = self.browser.borrow().current.path.clone();
        match action {
            "root" => {
                self.browser.borrow_mut().reset();
                self.show_folder(ui);
            }
            "up" => {
                if self.browser.borrow_mut().up() {
                    self.show_folder(ui);
                }
            }
            "open" => {
                if crate::collectors::storage::browsable(&path) {
                    crate::platform::open_folder(path, ui.as_weak());
                } else {
                    ui.invoke_folder_error();
                }
            }
            "copy" => {
                if let Some(text) = path.to_str() {
                    ui.invoke_copy_reading(text.into());
                } else {
                    self.feedback(ui, tr("folder.invalid"));
                }
            }
            "cancel" => {
                self.browser.borrow_mut().stopped = true;
                self.cancel(ui);
                ui.set_detail_status(tr("folder.stopped").into());
            }
            _ => {}
        }
    }

    pub fn clear_cursor(&self, ui: &App) {
        if self.cursor.take().is_some() {
            ui.global::<Inspection>().set_reading(Default::default());
        }
    }
    pub fn update_cursor(&self, ui: &App, monitor: &crate::Monitor) {
        if let Some((index, x)) = self.cursor.get() {
            let read = monitor.cursor(index, x).unwrap_or_default();
            let global = ui.global::<Inspection>();
            if global.get_reading() != read {
                global.set_reading(read);
            }
        }
    }

    pub fn connect_inspection(self: &Rc<Self>, ui: &App) {
        let weak = Rc::downgrade(self);
        ui.global::<crate::HostReview>().on_inspect(move |x| {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    s.inspect_resource(&ui, x);
                }
            }
        });
        let inspect = ui.global::<Inspection>();
        let weak = Rc::downgrade(self);
        inspect.set_pins(self.follows.borrow().rows.clone().into());
        inspect.on_hover(move |i, x| {
            let Some(s) = weak.upgrade() else {
                return;
            };
            let Some(ui) = s.ui.upgrade() else {
                return;
            };
            if x < 0. {
                if s.cursor.get().is_some_and(|(owner, _)| owner == i) {
                    s.clear_cursor(&ui);
                }
                return;
            }
            if s.view_paused.get() {
                return;
            }
            s.cursor.set(Some((i, x)));
            if let Some(host) = s.selected.get().checked_sub(1) {
                if let Some(m) = s.hosts.borrow().get(host).and_then(|h| h.monitor.as_ref()) {
                    s.update_cursor(&ui, m);
                }
            } else {
                s.update_cursor(&ui, &s.monitor.borrow());
            }
        });
        let weak = Rc::downgrade(self);
        inspect.on_folder(move |action| {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    s.folder_action(&ui, &action);
                }
            }
        });
        let weak = Rc::downgrade(self);
        inspect.on_watch(move |action, index| {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    s.manage_watch(&ui, &action, index);
                }
            }
        });
        let weak = Rc::downgrade(self);
        inspect.on_pick(move |row, double, value| {
            let Some(s) = weak.upgrade() else { return };
            s.click_timer.stop();
            let Some(ui) = s.ui.upgrade() else {
                return;
            };
            if !s.can_browse(&ui) {
                s.inspect_rank(&ui, row as usize, double, value);
                return;
            }
            let Some(path) = s
                .browser
                .borrow()
                .current
                .entries
                .get(row as usize)
                .cloned()
            else {
                return;
            };
            if double {
                if value {
                    if let Some(text) = ui.get_detail_values().row_data(row as usize) {
                        ui.invoke_copy_reading(text);
                    }
                } else if let Some(text) = path.to_str() {
                    ui.invoke_copy_reading(text.into());
                } else {
                    s.feedback(&ui, tr("folder.invalid"));
                }
                return;
            }
            if value {
                return;
            }
            // Keep double-click copy. Capture the entry on press so a refreshed
            // ranking cannot redirect a delayed click to another row.
            let weak = Rc::downgrade(&s);
            s.click_timer.start(
                TimerMode::SingleShot,
                Duration::from_millis(300),
                move || {
                    let Some(s) = weak.upgrade() else {
                        return;
                    };
                    let Some(ui) = s.ui.upgrade() else {
                        return;
                    };
                    if s.can_browse(&ui) && s.browser.borrow_mut().down(&path) {
                        s.show_folder(&ui);
                    }
                },
            );
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_folder_titles_keep_the_last_component_and_never_embed_control_characters() {
        assert_eq!(folder_title(Path::new("/")), "");
        let test = PathBuf::from("/").join("目录".repeat(24)).join("a\nb");
        let title = folder_title(&test);
        assert!(
            title.starts_with('…') && title.ends_with(&format!("{}a b", std::path::MAIN_SEPARATOR))
        );
        assert!(test.ends_with("a\nb"));
    }
    #[test]
    fn browser_uses_real_entries_bounds_ancestors_and_preserves_root() {
        let mut b = Browser::default();
        b.current.rows = Some(Vec::new());
        assert!(!b.down(Path::new("/absent")));
        for _ in 0..22 {
            let child = b.current.path.join("one   +2 MiB");
            b.current.entries = vec![child.clone()];
            assert!(b.down(&child));
            assert!(b.parents.len() <= 16);
        }
        for _ in 0..22 {
            assert!(b.up());
        }
        assert!(!b.up());
        assert!(b.current.rows.is_some());
    }
}

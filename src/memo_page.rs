use super::{memo, model, App, NoteRow, Session};
use crate::i18n::tr;
use slint::private_unstable_api::re_exports::WindowInner;
use slint::{platform::Clipboard, ComponentHandle, Model, TimerMode};
use std::rc::Rc;
use std::time::Duration;

impl Session {
    pub(super) fn back_up(&self, ui: &App, force: bool) {
        let mut history = self.memo_history.borrow_mut();
        let result = if force {
            history.before_removal(&self.dir, &self.memo.borrow())
        } else {
            history.checkpoint(&self.dir, false)
        };
        if result.is_err() {
            self.feedback(ui, tr("backups.failed"));
        }
    }

    pub(super) fn manage_history(&self, ui: &App, index: i32) {
        if !ui.get_settings() || ui.get_masked() || self.locked.get() {
            return;
        }
        if index == -2 {
            if self.memo_history.borrow_mut().clear(&self.dir).is_ok() {
                self.feedback(ui, tr("backups.cleared"));
            } else {
                self.feedback(ui, tr("backups.clear_error"));
            }
        } else if index >= 0 {
            if self.memo.borrow().tasks.iter().any(|t| t.linked) {
                self.feedback(ui, tr("backups.focus"));
                return;
            }
            if !self.flush(ui) {
                return;
            }
            let result = self.memo_history.borrow_mut().restore(
                &self.dir,
                index as usize,
                &mut self.memo.borrow_mut(),
            );
            if result.is_ok() {
                // A restore replaces the entire notes array. The old editor
                // index must never be reused when relabeling or saving.
                self.close_editor(ui);
                self.undo.borrow_mut().clear();
                ui.set_can_undo(false);
                ui.set_focus_task(-1);
                ui.set_tasks(Default::default());
                self.render_tasks(ui);
                self.show_note_list(ui);
                self.feedback(ui, tr("backups.restored"));
            } else {
                self.feedback(ui, tr("backups.restore_error"));
            }
        }
        let choices = self
            .memo_history
            .borrow_mut()
            .labels(&self.dir)
            .unwrap_or_else(|_| {
                self.feedback(ui, tr("backups.read_error"));
                Vec::new()
            });
        ui.set_history_entries(model(choices));
    }

    pub(super) fn show_note_list(&self, ui: &App) {
        let memo = self.memo.borrow();
        let rows = memo
            .note_order()
            .into_iter()
            .map(|index| {
                let note = &memo.notes[index];
                let (title, preview) = note.summary();
                NoteRow {
                    index_key: index as i32,
                    // A 320px card only shows a small part of either line. The editor
                    // and clipboard always use the original, unabridged content.
                    title: title.chars().take(96).collect::<String>().into(),
                    preview: preview.chars().take(96).collect::<String>().into(),
                    stamp: memo::timestamp(note.updated_at, true).into(),
                    pinned: note.pinned,
                }
            })
            .collect();
        ui.set_notes(model(rows));
        ui.set_note_count(memo.notes.len() as i32);
    }

    pub(super) fn relabel_memo(&self, ui: &App) {
        if !ui.get_pad() || ui.get_masked() {
            return;
        }
        if ui.get_search_open() {
            self.search(ui, &ui.get_search_query());
        }
        if ui.get_editing_note() {
            if let Some(index) = self.note_index.get() {
                let key = if self.note_saved_here.get() {
                    "notes.saved"
                } else {
                    "notes.updated"
                };
                let status = if self.note_pending.get() {
                    tr(if ui.get_memo_error() {
                        "save.failed"
                    } else {
                        "save.saving"
                    })
                    .into()
                } else {
                    let time = self.memo.borrow().notes[index].updated_at;
                    msg!(key, time = memo::timestamp(time, false))
                };
                ui.set_note_status(status.into());
            }
            if ui.get_note_preview().row_count() > 0 {
                ui.set_note_preview(model(memo::preview::render(&ui.get_note_body())));
            }
        } else if ui.get_notes_tab() {
            self.show_note_list(ui);
        }
    }

    pub(super) fn leave_editor(&self, ui: &App) -> bool {
        if !self.flush(ui) {
            return false;
        }
        self.close_editor(ui);
        true
    }

    fn close_editor(&self, ui: &App) {
        self.copy_timer.stop();
        ui.set_copy_status("".into());
        ui.set_editing_note(false);
        ui.set_note_preview(Default::default());
        self.note_index.set(None);
        ui.set_note_body("".into());
        ui.set_note_status("".into());
    }

    pub(super) fn memo_tab(&self, ui: &App, notes: bool) {
        if !self.leave_editor(ui) {
            return;
        }
        self.close_search(ui);
        ui.set_clipboard_tab(false);
        ui.set_notes_tab(notes);
        if notes {
            self.show_note_list(ui);
        }
    }

    pub(super) fn open_note(&self, ui: &App, index: i32) {
        if ui.get_masked() || !ui.get_notes_tab() || ui.get_editing_note() {
            return;
        }
        let memo = self.memo.borrow();
        if index == -1 {
            self.note_index.set(None);
            ui.set_note_body("".into());
            ui.set_note_status("".into());
            ui.set_note_pinned(false);
        } else if let Some(note) = memo.notes.get(index as usize) {
            self.note_index.set(Some(index as usize));
            ui.set_note_body(note.content.as_str().into());
            ui.set_note_status(
                msg!(
                    "notes.updated",
                    time = memo::timestamp(note.updated_at, false)
                )
                .into(),
            );
            ui.set_note_pinned(note.pinned);
        } else {
            return;
        }
        self.copy_timer.stop();
        ui.set_copy_status("".into());
        self.note_saved_here.set(false);
        ui.set_editing_note(true);
    }

    pub(super) fn edit_note(self: &Rc<Self>, ui: &App, text: &str) {
        if ui.get_masked() || !ui.get_editing_note() || ui.get_note_preview().row_count() > 0 {
            return;
        }
        let mut memo = self.memo.borrow_mut();
        let time = memo::now();
        if let Some(index) = self.note_index.get() {
            let note = &mut memo.notes[index];
            if note.content == text {
                return;
            }
            note.content = text.into();
            note.updated_at = time;
        } else {
            if text.trim().is_empty() {
                return;
            }
            let index = memo.new_note(text.into(), ui.get_note_pinned(), time);
            self.note_index.set(Some(index));
            ui.set_note_count(memo.notes.len() as i32);
        }
        self.note_pending.set(true);
        ui.set_note_status(tr("save.saving").into());
        self.schedule_save(ui);
    }

    pub(super) fn note_saved(&self, ui: &App) {
        if self.note_pending.replace(false) {
            self.note_saved_here.set(true);
            if let Some(index) = self.note_index.get() {
                let time = self.memo.borrow().notes[index].updated_at;
                ui.set_note_status(msg!("notes.saved", time = memo::timestamp(time, false)).into());
            }
        }
    }

    pub(super) fn copy_note(&self, ui: &App, text: &str) {
        if self.locked.get() || ui.get_masked() {
            return;
        }
        let platform = WindowInner::from_pub(ui.window()).context().platform();
        platform.set_clipboard_text(text, Clipboard::DefaultClipboard);
        // Winit's setter is best-effort. Verify the selection before
        // reporting success, including on a headless backend.
        let paused = ui.get_privacy_minutes() > 0;
        let copied = !paused
            && platform
                .clipboard_text(Clipboard::DefaultClipboard)
                .as_deref()
                == Some(text);
        ui.set_copy_status(
            if paused {
                tr("clips.requested")
            } else if copied {
                tr("clips.copied")
            } else {
                tr("clips.error")
            }
            .into(),
        );
        let weak = ui.as_weak();
        self.copy_timer.start(
            TimerMode::SingleShot,
            Duration::from_millis(1500),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.set_copy_status("".into());
                }
            },
        );
    }

    pub(super) fn note_action(self: &Rc<Self>, ui: &App, row: i32, action: &str) {
        if ui.get_masked() {
            return;
        }
        let editor = ui.get_editing_note();
        if action == "preview" && editor {
            if ui.get_note_preview().row_count() > 0 {
                ui.set_note_preview(Default::default());
            } else {
                let rendered = memo::preview::render(&ui.get_note_body());
                if rendered.is_empty() {
                    self.feedback(ui, tr("notes.no_preview"));
                    return;
                }
                ui.set_note_preview(model(rendered));
            }
            return;
        }
        if action == "delete" {
            self.back_up(ui, true);
        }
        let index = if editor {
            self.note_index.get()
        } else {
            usize::try_from(row).ok()
        };
        if action == "copy" {
            if editor {
                self.copy_note(ui, &ui.get_note_body());
            } else {
                let memo = self.memo.borrow();
                if let Some(note) = index.and_then(|i| memo.notes.get(i)) {
                    self.copy_note(ui, &note.content);
                }
            }
            return;
        }
        let mut memo = self.memo.borrow_mut();
        let Some(index) = index.filter(|&i| i < memo.notes.len()) else {
            if editor && action == "pin" {
                ui.set_note_pinned(!ui.get_note_pinned());
            }
            if editor && action == "delete" {
                drop(memo);
                self.memo_tab(ui, true);
            }
            return;
        };
        match action {
            "pin" => {
                let note = &mut memo.notes[index];
                note.pinned = !note.pinned;
                if editor {
                    ui.set_note_pinned(note.pinned);
                }
            }
            "delete" => {
                self.offer_undo(ui, memo.notes.remove(index));
                if editor {
                    self.note_index.set(None);
                    self.note_pending.set(false);
                }
            }
            _ => return,
        }
        drop(memo);
        self.schedule_save(ui);
        if editor && action == "delete" {
            self.close_editor(ui);
            self.show_note_list(ui);
            self.flush(ui);
        } else if !editor {
            self.show_note_list(ui);
        }
    }
}

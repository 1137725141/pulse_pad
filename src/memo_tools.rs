//! In-page tools. Unstarred clipboard text and undo data are session-only.
use crate::i18n::tr;
use crate::{memo, model, App, ReminderDraft, SearchHit, Session};
use slint::Model;
use std::{rc::Rc, time::Duration};

impl Session {
    pub(super) fn sync_privacy(&self, ui: &App, now: u64) {
        let until = self.cfg.borrow().clipboard_pause_until;
        let minutes = until.map_or(0, |end| {
            end.saturating_sub(now).div_ceil(60_000).min(10) as i32
        });
        if !ui.get_masked() && (minutes > 0) != (ui.get_privacy_minutes() > 0) {
            if let Some(d) = self.desktop.borrow().as_ref() {
                d.set_clipboard_paused(self.locked.get() || minutes > 0);
            }
        }
        if ui.get_privacy_minutes() != minutes {
            ui.set_privacy_minutes(minutes);
        }
        if minutes == 0 && until.is_some() {
            self.cfg.borrow_mut().clipboard_pause_until = None;
            self.save_config(ui);
        }
    }

    pub(super) fn record_clipboard(&self, ui: &App, text: &str) {
        if ui.get_masked()
            || self.locked.get()
            || text.len() > 8192
            || (self.cfg.borrow().filter_sensitive && crate::desktop_state::sensitive(text))
            || ui.get_privacy_minutes() > 0
            || ui.get_vps_setup()
            || crate::remote::is_guide_command(text)
            || self
                .cfg
                .borrow()
                .remote_hosts
                .iter()
                .any(|h| h.inline_key.as_deref() == Some(text.trim()))
        {
            return;
        }
        let memo = self.memo.borrow();
        let saved = &memo.saved_clips;
        if saved.len() >= 25 || saved.iter().any(|s| s == text) {
            return;
        }
        let mut ephemeral = self.clipboard.borrow_mut();
        if ephemeral.record(text) {
            ephemeral.0.truncate(25 - saved.len());
            drop(ephemeral);
            drop(memo);
            self.publish_clipboard(ui);
        }
    }

    pub(super) fn publish_clipboard(&self, ui: &App) {
        let memo = self.memo.borrow();
        ui.set_clip_cursor(-1);
        ui.set_saved_count(memo.saved_clips.len() as i32);
        let ephemeral = self.clipboard.borrow();
        ui.set_clips(model(
            memo.saved_clips
                .iter()
                .chain(ephemeral.0.iter().map(|e| &e.0))
                .take(25)
                .map(|text| {
                    text.chars()
                        .take(180)
                        .collect::<String>()
                        .replace(['\n', '\r'], " ")
                        .into()
                })
                .collect(),
        ));
        drop(ephemeral);
        drop(memo);
        self.arm_deadline(ui, memo::now());
        if ui.get_search_open() {
            self.search(ui, &ui.get_search_query());
        }
    }

    fn clip(&self, index: usize) -> Option<String> {
        let memo = self.memo.borrow();
        if let Some(value) = memo.saved_clips.get(index) {
            return Some(value.clone());
        }
        self.clipboard
            .borrow()
            .0
            .get(index.checked_sub(memo.saved_clips.len())?)
            .map(|e| e.0.clone())
    }

    pub(super) fn clipboard_action(self: &Rc<Self>, ui: &App, index: i32, action: &str) {
        if action == "expiry" {
            let minutes = match self.cfg.borrow().clip_minutes {
                10 => 60,
                60 => 0,
                _ => 10,
            };
            self.cfg.borrow_mut().clip_minutes = minutes;
            ui.set_clip_minutes(minutes as i32);
            self.save_config(ui);
            self.clipboard.borrow_mut().expire(memo::now(), minutes);
            self.publish_clipboard(ui);
            return;
        }
        if action == "privacy" {
            let t = memo::now();
            self.cfg.borrow_mut().clipboard_pause_until =
                (ui.get_privacy_minutes() == 0).then_some(t + 600_000);
            self.sync_privacy(ui, t);
            self.arm_deadline(ui, t);
            self.save_config(ui);
            return;
        }
        if action == "clear" {
            self.clipboard.borrow_mut().0.clear();
            self.publish_clipboard(ui);
            return;
        }
        if ui.get_masked() || self.locked.get() {
            return;
        }
        let index = index as usize;
        let Some(text) = self.clip(index) else { return };
        match action {
            "copy" => self.copy_note(ui, &text),
            "save" => {
                let mut memo = self.memo.borrow_mut();
                let mut recent = self.clipboard.borrow_mut();
                let saved = memo.saved_clips.len();
                if index < saved {
                    memo.saved_clips.remove(index);
                    if !self.cfg.borrow().filter_sensitive
                        || !crate::desktop_state::sensitive(&text)
                    {
                        recent.record(&text);
                    }
                } else if saved < 25 {
                    recent.0.remove(index - saved);
                    memo.saved_clips.insert(0, text);
                } else {
                    return;
                }
                drop(recent);
                drop(memo);
                self.publish_clipboard(ui);
                self.dirty.set(true);
                if self.save_memo(ui) {
                    self.feedback(
                        ui,
                        if index < saved {
                            tr("clips.removed")
                        } else {
                            tr("clips.saved")
                        },
                    );
                }
            }
            "task" => {
                self.memo.borrow_mut().add(&text);
                self.render_tasks(ui);
                self.schedule_save(ui);
                self.feedback(ui, tr("clips.to_task"));
            }
            "note" => {
                self.memo.borrow_mut().new_note(text, false, memo::now());
                self.show_note_list(ui);
                self.schedule_save(ui);
                self.feedback(ui, tr("clips.to_note"));
            }
            _ => {}
        }
    }

    pub(super) fn offer_undo(self: &Rc<Self>, ui: &App, note: memo::NoteItem) {
        let serial = self.undo_serial.get().wrapping_add(1);
        self.undo_serial.set(serial);
        self.undo.borrow_mut().push((serial, note));
        ui.set_can_undo(true);
        let weak = Rc::downgrade(self);
        slint::Timer::single_shot(Duration::from_secs(5), move || {
            if let Some(s) = weak.upgrade() {
                let mut pending = s.undo.borrow_mut();
                pending.retain(|(id, _)| *id != serial);
                if let Some(w) = s.ui.upgrade() {
                    w.set_can_undo(!pending.is_empty());
                }
            }
        });
    }
    pub(super) fn undo_delete(&self, ui: &App) {
        let Some((_, mut note)) = self.undo.borrow_mut().pop() else {
            return;
        };
        ui.set_can_undo(!self.undo.borrow().is_empty());
        let mut memo = self.memo.borrow_mut();
        while memo.notes.iter().any(|n| n.id == note.id) {
            note.id = note.id.wrapping_add(1);
        }
        memo.notes.push(note);
        drop(memo);
        self.show_note_list(ui);
        self.dirty.set(true);
        self.save_memo(ui);
    }

    pub(super) fn reminder_draft(&self, index: i32, day: i32) -> ReminderDraft {
        let now = memo::now();
        let at = match day {
            0 | 1 => now,
            _ => self
                .memo
                .borrow()
                .tasks
                .get(index as usize)
                .and_then(|t| t.remind_at.or(t.snooze_at))
                .unwrap_or_else(|| (now + 1_800_000).div_ceil(300_000) * 300_000),
        };
        let mut draft = memo::reminder::draft(at, day == 1);
        draft.recurrence = self
            .memo
            .borrow()
            .tasks
            .get(index as usize)
            .map_or(0, |task| task.recurrence.min(3) as i32);
        draft
    }

    pub(super) fn change_reminder(
        &self,
        ui: &App,
        index: i32,
        date: &str,
        time: &str,
        recurrence: i32,
    ) -> Result<(), &'static str> {
        self.memo
            .borrow_mut()
            .set_reminder(index as usize, date, time, memo::now())?;
        let mut memo = self.memo.borrow_mut();
        let task = &mut memo.tasks[index as usize];
        task.recurrence = if date.is_empty() {
            0
        } else {
            recurrence.clamp(0, 3) as u8
        };
        if task.recurrence == 2 {
            task.remind_at = task
                .remind_at
                .and_then(|at| memo::reminder::next(at, at - 1, 2));
        }
        drop(memo);
        self.render_tasks(ui);
        self.dirty.set(true);
        if !self.save_memo(ui) {
            return Err("save.retry");
        }
        Ok(())
    }

    pub(super) fn check_due(&self, ui: &App, now: u64) {
        if self.next_due.get().is_none_or(|due| due > now) {
            return;
        }
        let text = self.memo.borrow_mut().due(now);
        self.render_tasks(ui);
        if let Some(text) = text {
            self.dirty.set(true);
            self.save_memo(ui);
            self.remind(ui, &text, true);
            self.feedback(ui, tr("reminder.now"));
        }
    }
}

// Bound preview allocations even for long pasted notes. Derive the original
// character position from the folded prefix, not an unchecked UTF-8 byte offset.
fn snippet(text: &str, lower: &str) -> Option<String> {
    let content = text.trim();
    // Chinese, numeric and punctuation searches need no per-note copy.
    let at = if !lower.chars().any(char::is_lowercase) {
        content.find(lower)?
    } else if content.is_ascii() {
        content
            .as_bytes()
            .windows(lower.len())
            .position(|part| part.eq_ignore_ascii_case(lower.as_bytes()))?
    } else {
        let folded = content.to_lowercase();
        let pos = folded.find(lower)?;
        // A Unicode lowercase expansion may change UTF-8 byte positions.
        let mut offset = 0;
        content.char_indices().find_map(|(index, c)| {
            offset += c.to_lowercase().map(char::len_utf8).sum::<usize>();
            (offset > pos).then_some(index)
        })?
    };
    let start = content[..at]
        .char_indices()
        .rev()
        .nth(7)
        .map_or(0, |(i, _)| i);
    let mut preview = String::new();
    if start > 0 {
        preview.push('…');
    }
    preview.extend(
        content[start..]
            .chars()
            .take(80)
            .map(|c| if c.is_control() { ' ' } else { c }),
    );
    Some(preview)
}

impl Session {
    pub(super) fn close_search(&self, ui: &App) {
        ui.set_search_open(false);
        ui.set_search_query("".into());
        ui.set_search_results(Default::default());
        ui.set_focus_task(-1);
    }
    pub(super) fn open_search(self: &Rc<Self>, ui: &App) {
        if ui.get_masked() {
            return;
        }
        if ui.get_mini() {
            self.desktop_action(ui, "mini");
        }
        if ui.get_search_open() {
            if ui.get_settings() {
                self.toggle_settings(ui);
            }
            return;
        }
        if !ui.get_pad() || ui.get_settings() {
            self.page(ui, true, false);
        }
        if !ui.get_pad() || ui.get_settings() || !self.leave_editor(ui) {
            return;
        }
        if ui.get_notes_tab() {
            self.show_note_list(ui);
        }
        self.close_search(ui);
        ui.set_search_open(true);
    }

    pub(super) fn search(&self, ui: &App, text: &str) {
        if !ui.get_search_open() {
            return;
        }
        let query = text.chars().take(160).collect::<String>();
        ui.set_search_query(query.as_str().into());
        let lower = query.trim().to_lowercase();
        let mut results = Vec::new();
        if !lower.is_empty() {
            let memo = self.memo.borrow();
            let mut add = |kind: crate::HitType, i: usize, content: &str| {
                if let Some(preview) = snippet(content, &lower) {
                    results.push(SearchHit {
                        kind,
                        key: i as i32,
                        preview: preview.into(),
                    });
                }
            };
            for i in memo.display_order() {
                add(crate::HitType::Task, i, &memo.tasks[i].text);
            }
            for i in memo.note_order() {
                add(crate::HitType::Note, i, &memo.notes[i].content);
            }
            for (i, clip) in memo
                .saved_clips
                .iter()
                .chain(self.clipboard.borrow().0.iter().map(|e| &e.0))
                .take(25)
                .enumerate()
            {
                add(crate::HitType::Clip, i, clip);
            }
        }
        ui.set_search_results(model(results));
    }

    pub(super) fn activate_result(self: &Rc<Self>, ui: &App, row: i32) {
        let Some(hit) = ui.get_search_results().row_data(row as usize) else {
            return;
        };
        match hit.kind {
            crate::HitType::Task => {
                self.memo_tab(ui, false);
                if let Some(position) = self
                    .memo
                    .borrow()
                    .display_order()
                    .iter()
                    .position(|&i| i == hit.key as usize)
                {
                    ui.set_focus_task(position as i32);
                }
            }
            crate::HitType::Note => {
                self.memo_tab(ui, true);
                self.open_note(ui, hit.key);
            }
            crate::HitType::Clip => {
                self.clipboard_action(ui, hit.key, "copy");
                self.feedback(ui, &ui.get_copy_status());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_includes_the_match_and_keeps_the_users_case() {
        assert_eq!(snippet("  首行\nAbC  ", "abc").unwrap(), "首行 AbC");
        assert_eq!(snippet("多行笔记", "别的"), None);
        assert_eq!(
            snippet("Long CamelCase line", "camel").unwrap(),
            "Long CamelCase line"
        );
        assert_eq!(
            snippet("İ我在这里写了一个 Test", "test").unwrap(),
            "…在这里写了一个 Test"
        );
        assert_eq!(snippet("aİ写了记录", "记录").unwrap(), "aİ写了记录");
        let s = format!("{}下次再看", "字".repeat(300));
        assert_eq!(snippet(&s, "次").unwrap(), "…字字字字字字字下次再看");
    }
}

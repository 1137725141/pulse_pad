//! A single desktop language, also readable by native menus and workers.
//! Messages are compiled, never parsed from disk at startup or during sampling.
use crate::{App, I18n, Session, ValueCaption};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, SharedString};
use std::fmt::{Display, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

// A running desktop, including the native tray and background workers, has
// one language. The test harness runs independent desktops on separate UI
// threads, each with its own settings, renderer and Slint event loop.
fn with_language<T>(access: impl FnOnce(&AtomicUsize) -> T) -> T {
    #[cfg(not(test))]
    {
        static ACTIVE: AtomicUsize = AtomicUsize::new(0);
        access(&ACTIVE)
    }
    #[cfg(test)]
    {
        thread_local! {
            static ACTIVE: AtomicUsize = const { AtomicUsize::new(0) };
        }
        ACTIVE.with(access)
    }
}

fn current() -> usize {
    with_language(|active| active.load(Ordering::Relaxed))
}

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "toml::Value", into = "String")]
pub struct Language(usize);

impl From<toml::Value> for Language {
    fn from(value: toml::Value) -> Self {
        let code = value.as_str().unwrap_or_default();
        Self(CODES.iter().position(|&c| c == code).unwrap_or_default())
    }
}

impl From<Language> for String {
    fn from(language: Language) -> Self {
        CODES[language.0].into()
    }
}

fn select(translations: &'static [&str], index: usize) -> &'static str {
    translations
        .get(index)
        .filter(|s| !s.is_empty())
        .copied()
        .unwrap_or(translations[0])
}

fn lookup(key: &str, index: usize) -> &'static str {
    if key.is_empty() {
        return "";
    }
    match TEXT.binary_search_by_key(&key, |(name, _)| name) {
        Ok(row) => select(&TEXT[row].1, index),
        Err(_) => {
            debug_assert!(false, "unknown translation key {key}");
            ""
        }
    }
}

pub fn tr(key: &str) -> &'static str {
    lookup(key, current())
}

// The layout supplies the gap between the caption and the tabular value.
// Splitting the template only depends on the locale, never on the sample.
fn split_caption(template: &str) -> ValueCaption {
    let (before, after) = template.split_once("{value}").expect("validated caption");
    let leading = !before.is_empty();
    ValueCaption {
        text: if leading { before } else { after }.trim().into(),
        leading,
    }
}

// Interpolate the template once, without reinterpreting braces in user input.
pub fn format_message(mut template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut output = String::with_capacity(template.len());
    while let Some((head, rest)) = template.split_once('{') {
        let (name, tail) = rest.split_once('}').expect("validated template");
        output.push_str(head);
        if let Some((_, value)) = args.iter().find(|(key, _)| *key == name) {
            write!(&mut output, "{value}").unwrap();
        } else {
            debug_assert!(false, "missing argument {name}");
        }
        template = tail;
    }
    output.push_str(template);
    output
}

macro_rules! msg {
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::format_message($crate::i18n::tr($key), &[$((stringify!($name), &$value)),+])
    }
}

fn counted(index: usize, key: &str, count: usize) -> String {
    // Integer cardinal quantities only. The CJK forms share the same template.
    let one = count == 1 || (count == 0 && matches!(CODES[index], "fr" | "pt-BR"));
    let form = if one { "one" } else { "other" };
    let template = lookup(&format!("{key}.{form}"), index);
    format_message(template, &[("count", &count)])
}

pub fn plural(key: &str, count: usize) -> String {
    counted(current(), key, count)
}

pub fn short_date(month: u32, day: u32) -> String {
    msg!(
        "time.short_date",
        month = format_args!("{month:02}"),
        day = format_args!("{day:02}")
    )
}

impl Language {
    fn apply(self, ui: &App) {
        with_language(|active| active.store(self.0, Ordering::Relaxed));
        ui.global::<I18n>().set_language(self.0 as i32);
    }

    pub fn initialize(self, ui: &App) {
        let locale = ui.global::<I18n>();
        locale.on_translate(|index, key| lookup(&key, index as usize).into());
        locale.on_fill(|index, key, value| {
            format_message(lookup(&key, index as usize), &[("value", &value)]).into()
        });
        locale.on_split_caption(|index, key| split_caption(lookup(&key, index as usize)));
        locale.on_counted(|index, key, count| {
            counted(index as usize, &key, count.max(0) as usize).into()
        });
        locale.on_pair(|index, key, left, a, right, b| {
            format_message(lookup(&key, index as usize), &[(&left, &a), (&right, &b)]).into()
        });
        self.apply(ui);
    }
}

impl Session {
    pub(super) fn connect_language(self: &Rc<Self>, ui: &App) {
        let weak = Rc::downgrade(self);
        ui.global::<I18n>().on_choose(move |index| {
            if let Some(session) = weak.upgrade() {
                if let Some(ui) = session.ui.upgrade() {
                    session.change_language(&ui, index);
                }
            }
        });
    }

    fn change_language(&self, ui: &App, index: i32) {
        let language = Language(index as usize);
        if language.0 >= CODES.len()
            || language == self.cfg.borrow().language
            || ui.get_installing()
        {
            return;
        }
        self.cfg.borrow_mut().language = language;
        language.apply(ui);
        self.save_config(ui);
        self.power.borrow_mut().relabel();
        self.monitor.borrow_mut().relabel();
        for host in self.hosts.borrow_mut().iter_mut() {
            if let Some(monitor) = host.monitor.as_mut() {
                monitor.relabel();
            }
        }
        self.render_tasks(ui);
        self.render_cards(ui);
        self.publish_hosts();
        if let Some(desktop) = self.desktop.borrow().as_ref() {
            desktop.language_changed();
        }
        ui.set_update_status(self.update_status.borrow().text().into());
        if !ui.get_masked() && ui.get_history_entries().row_count() != 0 {
            ui.set_history_entries(crate::model(self.memo_history.borrow().current_labels()));
        }
        self.relabel_memo(ui);
        self.snapshots.borrow().display(ui);
        ui.set_copy_status(SharedString::default());
        ui.set_feedback(SharedString::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    #[test]
    fn all_catalogs_have_keys_values_and_the_same_parameters() {
        fn parameters(text: &str) -> Vec<&str> {
            let mut names: Vec<_> = text
                .split('{')
                .skip(1)
                .map(|s| s.split_once('}').unwrap().0)
                .collect();
            names.sort_unstable();
            names
        }
        assert_eq!(CODES.len(), 8);
        assert!(TEXT.windows(2).all(|w| w[0].0 < w[1].0));
        for &(key, row) in TEXT {
            for (index, text) in row.iter().enumerate() {
                assert!(!text.trim().is_empty(), "{key} {}", CODES[index]);
                assert_eq!(
                    parameters(text),
                    parameters(row[0]),
                    "{key} {}",
                    CODES[index]
                );
                assert_eq!(lookup(key, index), *text);
            }
        }
        assert_eq!(select(&["English", ""], 1), "English");
        assert_eq!(lookup("nav.monitor", 500), "Monitor");
        assert_eq!(counted(0, "notes.total", 1), "1 note");
        assert_eq!(counted(0, "notes.total", 2), "2 notes");
        assert_eq!(
            format_message(
                "{second}/{first}",
                &[("first", &"OK"), ("second", &"{first}")]
            ),
            "{first}/OK"
        );
    }

    #[test]
    fn styled_numbers_follow_the_translated_parameter_order() {
        for (index, code) in CODES.iter().enumerate() {
            let template = lookup("storage.free", index);
            let caption = split_caption(template);
            let display = if caption.leading {
                format!("{} 128 GiB", caption.text)
            } else {
                format!("128 GiB {}", caption.text)
            };
            assert_eq!(
                display,
                format_message(template, &[("value", &"128 GiB")]),
                "{code}"
            );
        }
        assert!(split_caption(lookup("storage.free", 1)).leading);
        assert!(!split_caption(lookup("storage.free", 0)).leading);
    }

    #[test]
    fn default_unknown_legacy_and_roundtrip() {
        assert_eq!(String::from(Config::default().language), "en");
        for settings in [
            "",
            "language = 'unknown'\n",
            "language = 42\n",
            "language = false\n",
        ] {
            let cfg: Config = toml::from_str(&format!("{settings}focus_minutes = 39")).unwrap();
            assert_eq!(String::from(cfg.language), "en");
            assert_eq!(cfg.focus_minutes, 39);
        }
        for (index, code) in CODES.iter().enumerate() {
            let mut cfg: Config =
                toml::from_str(&format!("language='{code}'\nrefresh_seconds=3")).unwrap();
            cfg.normalize();
            let restored: Config = toml::from_str(&toml::to_string_pretty(&cfg).unwrap()).unwrap();
            assert_eq!(restored.language, Language(index));
            assert_eq!(restored.refresh_seconds, 3);
        }
    }
}

//! Fixed destinations and an on-demand reader for the exact shipped notices.
use crate::{App, Destination, Legal, LegalEntry, LegalPage, Session};
use slint::{ComponentHandle, SharedString};
use std::{borrow::Cow, rc::Rc};

const PROJECT: &str = env!("CARGO_PKG_REPOSITORY");
const GPL: &str = include_str!("../LICENSE");
const NOTICES: &str = include_str!("../THIRD_PARTY_NOTICES.md");
const TEXTS: &str = include_str!("../LICENSES/third-party.txt");
const OFL: &str = include_str!("../ui/assets/OFL.txt");

fn url(destination: Destination) -> &'static str {
    match destination {
        Destination::Repository | Destination::Star => PROJECT,
        Destination::Issues => concat!(env!("CARGO_PKG_REPOSITORY"), "/issues"),
        Destination::Slint => "https://slint.dev/",
    }
}

fn entries() -> impl Iterator<Item = (&'static str, &'static str)> {
    NOTICES.lines().filter_map(|line| {
        let row = line.strip_prefix("| [")?;
        let (title, _) = row.split_once("](")?;
        Some((title, row))
    })
}

fn document(id: i32) -> Cow<'static, str> {
    match id {
        0 => GPL.into(),
        1 => NOTICES.into(),
        2 => OFL.into(),
        _ => {
            let Some((title, row)) = entries().nth(id.saturating_sub(3) as usize) else {
                return "".into();
            };
            let mut fields = row.split(" | ");
            let terms = fields.nth(3).unwrap();
            let mut body = format!("{title}\n{terms}");
            for reference in fields.next().unwrap().split_whitespace() {
                let text = if reference == "GPL" {
                    GPL
                } else {
                    let heading = format!("===== {reference} =====\n");
                    let (_, rest) = TEXTS
                        .split_once(&heading)
                        .expect("checked notice reference");
                    rest.split("\n===== ").next().unwrap()
                };
                body.push_str("\n\n");
                body.push_str(text);
            }
            body.into()
        }
    }
}

// No retained page cache. Prefer paragraph or line breaks, even for long
// unbroken identifiers. Concatenating all pages reproduces the source bytes.
fn pages(mut text: &str) -> impl Iterator<Item = &str> {
    const LIMIT: usize = 1800;
    std::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut end = text.len().min(LIMIT);
        if end < text.len() {
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            for separator in ["\n\n", "\n", " "] {
                if let Some(boundary) = text[..end].rfind(separator).filter(|&p| p >= LIMIT / 2) {
                    end = boundary + separator.len();
                    break;
                }
            }
        }
        let (page, rest) = text.split_at(end);
        text = rest;
        Some(page)
    })
}

fn page(id: i32, index: i32) -> LegalPage {
    let source = document(id);
    let mut page = LegalPage::default();
    for part in pages(&source) {
        if page.count == index {
            page.text = part.into();
        }
        page.count += 1;
    }
    page
}

impl Session {
    pub(super) fn connect_about(self: &Rc<Self>, ui: &App) {
        let legal = ui.global::<Legal>();
        legal.on_read(page);
        legal.on_list(|query| {
            let query = query.trim().to_ascii_lowercase();
            let mut rows = Vec::new();
            for (index, (title, _)) in entries().enumerate() {
                if query.is_empty() || title.to_ascii_lowercase().contains(&query) {
                    rows.push(LegalEntry {
                        title: title.into(),
                        id: index as i32 + 3,
                    });
                }
            }
            crate::model(rows)
        });
        let weak = Rc::downgrade(self);
        legal.on_copy(move |id| {
            if let Some(s) = weak.upgrade() {
                if let Some(ui) = s.ui.upgrade() {
                    if ui.get_masked() || !ui.get_settings() {
                        return;
                    }
                    if id < 0 {
                        s.copy_note(&ui, &ui.global::<Legal>().get_failed_link());
                    } else {
                        s.copy_note(&ui, &document(id));
                    }
                    s.feedback(&ui, &ui.get_copy_status());
                }
            }
        });
        let weak = ui.as_weak();
        legal.on_open(move |destination| {
            if let Some(ui) = weak.upgrade() {
                let legal = ui.global::<Legal>();
                if !ui.get_settings() || ui.get_installing() || legal.get_opening() {
                    return;
                }
                legal.set_opening(true);
                legal.set_failed_link(SharedString::default());
                crate::platform::open_website(url(destination), ui.as_weak());
            }
        });
    }
}

pub(super) fn opened(ui: &App, link: &'static str, ok: bool) {
    let legal = ui.global::<Legal>();
    legal.set_opening(false);
    if !ok && ui.get_settings() {
        legal.set_failed_link(link.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destinations_are_constant_and_star_has_no_side_effecting_url() {
        assert_eq!(
            url(Destination::Repository),
            "https://github.com/1137725141/pulse_pad"
        );
        assert_eq!(url(Destination::Star), url(Destination::Repository));
        assert_eq!(url(Destination::Issues), format!("{PROJECT}/issues"));
        assert_eq!(url(Destination::Slint), "https://slint.dev/");
    }

    #[test]
    fn offline_notices_and_all_licenses_are_readable_and_losslessly_paged() {
        assert!(GPL.contains("END OF TERMS AND CONDITIONS"));
        assert!(OFL.contains("SIL OPEN FONT LICENSE"));
        assert!(entries().any(|(title, _)| title == "slint 1.12.1"));
        assert!(entries().count() > 500);
        for id in 0..3 + entries().count() as i32 {
            let text = document(id);
            assert!(text.len() > 100, "{id}");
            assert_eq!(pages(&text).collect::<String>(), text);
            assert!(pages(&text).all(|part| part.len() <= 1800));
        }
        assert_eq!(page(0, 1).text, pages(GPL).nth(1).unwrap());
        assert_eq!(page(0, 0).count as usize, pages(GPL).count());
    }
}

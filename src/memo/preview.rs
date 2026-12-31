//! Block-level, plain text Markdown. We never interpret HTML, links or images.
//! Parse only when the reader is opened. The editor always owns the entire note.
use crate::i18n::tr;
use crate::PreviewLine;

const MAX_ROWS: usize = 192;
const MAX_CHARS: usize = 16_384;

pub fn render(text: &str) -> Vec<PreviewLine> {
    let mut lines = Vec::new();
    let mut fence = None;
    let mut remaining = MAX_CHARS;
    for raw in text.lines() {
        let line = raw.trim_start();
        if fence.is_some_and(|marker| line.trim_end() == marker) {
            fence = None;
            continue;
        }
        if fence.is_none() {
            fence = ["```", "~~~"].into_iter().find(|m| line.starts_with(m));
            if fence.is_some() {
                continue;
            }
        }
        if lines.len() == MAX_ROWS || raw.chars().take(remaining + 1).count() > remaining {
            lines.push(PreviewLine {
                style: 3,
                body: tr("notes.truncated").into(),
            });
            break;
        }
        remaining -= raw.chars().count();
        let (style, body) = if fence.is_some() {
            (4, raw)
        } else if let Some(t) = line.strip_prefix("# ") {
            (1, t)
        } else if let Some(t) = ["## ", "### ", "#### ", "##### ", "###### "]
            .iter()
            .find_map(|m| line.strip_prefix(m))
        {
            (2, t)
        } else if let Some(t) = line.strip_prefix('>') {
            (3, t.trim_start())
        } else if let Some(t) = ["- ", "* ", "+ "].iter().find_map(|m| line.strip_prefix(m)) {
            (5, t)
        } else {
            (0, raw)
        };
        lines.push(PreviewLine {
            style,
            body: body.into(),
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_parse_blocks_and_never_change_the_source() {
        let body = "# 计划\n## 整理\n- 日志\n> 本地\n~~~sh\n  # raw\n~~~\n<b>text</b>";
        let view = render(body);
        assert_eq!(
            view.iter().map(|line| line.style).collect::<Vec<_>>(),
            [1, 2, 5, 3, 4, 0]
        );
        assert_eq!(view[4].body, "  # raw");
        assert_eq!(view[5].body, "<b>text</b>");
        assert!(render(&"数据\n".repeat(1024)).len() <= MAX_ROWS + 1);
        assert!(render(&"文".repeat(MAX_CHARS + 1))[0]
            .body
            .contains("shortened"));
    }
}

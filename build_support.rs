//! Keep the exact Slint 1.12 software font pixels, with one Rust token per
//! glyph instead of one integer literal (and comma) per pixel. Unknown output
//! formats are left untouched. No runtime parser, allocation or resource path.
use std::io::{self, BufRead, Write};

fn compact_line(line: &str, output: &mut String) -> Option<usize> {
    const HEX: &[u8] = b"0123456789abcdef";
    let (size, data) = line.trim().split_once("usize] = [")?;
    let count = size.parse::<usize>().ok()?;
    let data = data.strip_suffix("] ;")?;
    if count == 0 {
        return None;
    }
    output.clear();
    output.push_str(size);
    output.push_str("usize] = *b\"");
    let mut parsed = 0;
    for item in data.split(" , ") {
        let pixel = item.strip_suffix("u8")?.parse::<u8>().ok()?;
        output.push_str("\\x");
        output.push(HEX[(pixel >> 4) as usize] as char);
        output.push(HEX[(pixel & 15) as usize] as char);
        parsed += 1;
    }
    output.push_str("\";\n");
    (count == parsed).then_some(count)
}

pub fn pack_font_literals(mut input: impl BufRead, mut out: impl Write) -> io::Result<usize> {
    let mut glyph = false;
    let mut bytes = 0;
    let mut compact = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        if glyph {
            if let Some(n) = compact_line(&line, &mut compact) {
                bytes += n;
                out.write_all(compact.as_bytes())?;
                glyph = false;
                continue;
            }
        }
        glyph = line.trim() == "static DATA : [u8 ;";
        out.write_all(line.as_bytes())?;
    }
    out.flush()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_font_pack_is_exact_for_every_possible_coverage_byte() {
        let header = "static DATA : [u8 ;\n";
        let values = (0..=255)
            .map(|n| format!("{n}u8"))
            .collect::<Vec<_>>()
            .join(" , ");
        let data = format!("{header}256usize] = [{values}] ;\n");
        let mut out = Vec::new();
        assert_eq!(pack_font_literals(data.as_bytes(), &mut out).unwrap(), 256);
        let code = String::from_utf8(out).unwrap();
        let literal = code.split('"').nth(1).unwrap();
        assert_eq!(literal.len(), 4 * 256);
        for (expected, chunk) in literal.as_bytes().chunks_exact(4).enumerate() {
            assert_eq!(chunk, format!("\\x{expected:02x}").as_bytes());
        }
        for row in [
            "0usize] = [] ;",
            "1usize] = [256u8] ;",
            "3usize] = [8u8] ;",
            "1usize] = [2] ;",
        ] {
            let body = format!("{header}{row}\n2usize] = [3u8 , 5u8] ;\n");
            let mut out = Vec::new();
            assert_eq!(pack_font_literals(body.as_bytes(), &mut out).unwrap(), 0);
            assert_eq!(out, body.as_bytes());
        }
    }
}

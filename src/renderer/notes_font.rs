// The software renderer in Slint 1.12 shapes each text run with one face.
// Parsing a full CJK outline font here would expand every glyph into RAM.
// Its native bitmap format keeps the alpha masks in read-only binary pages.
use slint::private_unstable_api::re_exports::{
    BitmapFont, BitmapGlyph, BitmapGlyphs, CharacterMapEntry, Slice, WindowInner,
};

const NOTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/notes.sdf"));
const READING: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reading.sdf"));

// Use a denser source for everyday text. Its GB2312 level 1 characters,
// punctuation, kana and Latin fit in the BMP. Uncommon characters keep the
// original full face for the entire text run, including while editing.
const COVERAGE: [u64; 1024] = {
    let mut bits = [0; 1024];
    let mut offset = 4;
    let count = u32::from_le_bytes([READING[0], READING[1], READING[2], READING[3]]) as usize;
    while offset < 4 + 10 * count {
        let code = u16::from_le_bytes([READING[offset], READING[offset + 1]]) as usize;
        assert!(READING[offset + 2] == 0 && READING[offset + 3] == 0);
        bits[code / 64] |= 1 << (code % 64);
        offset += 10;
    }
    bits
};

pub fn common(text: &str) -> bool {
    text.chars().all(|c| {
        let i = c as usize;
        c.is_ascii()
            || COVERAGE
                .get(i / 64)
                .is_some_and(|word| word & (1 << (i % 64)) != 0)
    })
}

pub fn register(window: &slint::Window) {
    register_face(window, b"PulsePad Notes", 13, NOTES);
    register_face(window, b"PulsePad Reading", 22, READING);
}

fn register_face(
    window: &slint::Window,
    name: &'static [u8],
    pixel_size: i16,
    data: &'static [u8],
) {
    let count = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    let (records, mut pixels) = data[4..].split_at(count * 10);
    let mut characters = Vec::with_capacity(count);
    let mut glyphs = Vec::with_capacity(count);
    for (index, record) in records.chunks_exact(10).enumerate() {
        let code = u32::from_le_bytes(record[..4].try_into().unwrap());
        let (width, height) = (i16::from(record[6]), i16::from(record[7]));
        let area = width as usize * height as usize;
        // The signed-distance renderer reads one guard byte after each map.
        let (mask, rest) = pixels.split_at(area + usize::from(area != 0));
        pixels = rest;
        characters.push(CharacterMapEntry {
            code_point: char::from_u32(code).unwrap(),
            glyph_index: index as u16,
        });
        glyphs.push(BitmapGlyph {
            x: i16::from(record[4] as i8) * 64,
            y: i16::from(record[5] as i8) * 64,
            width,
            height,
            x_advance: i16::from_le_bytes([record[8], record[9]]),
            data: Slice::from_slice(mask),
        });
    }
    // Slint holds registered bitmap fonts for the lifetime of the application.
    // Called once when creating the sole top-level window.
    let sizes = Box::leak(Box::new([BitmapGlyphs {
        pixel_size,
        glyph_data: Slice::from_slice(glyphs.leak()),
    }]));
    let font = Box::leak(Box::new(BitmapFont {
        family_name: Slice::from_slice(name),
        character_map: Slice::from_slice(characters.leak()),
        units_per_em: 1000.,
        ascent: 1160.,
        descent: -288.,
        x_height: 543.,
        cap_height: 733.,
        glyphs: Slice::from_slice(sizes),
        weight: 400,
        italic: false,
        sdf: true,
    }));
    WindowInner::from_pub(window)
        .window_adapter()
        .renderer()
        .register_bitmap_font(font);
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_ui_han_characters_have_a_bundled_glyph() {
        let count = u32::from_le_bytes(super::NOTES[..4].try_into().unwrap()) as usize;
        let glyphs: std::collections::HashSet<_> = super::NOTES[4..4 + 10 * count]
            .chunks_exact(10)
            .filter(|record| record[6] > 0 && record[7] > 0)
            .map(|record| u32::from_le_bytes(record[..4].try_into().unwrap()))
            .collect();
        for dir in ["ui", "ui/pages", "ui/components"] {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_none_or(|ext| ext != "slint") {
                    continue;
                }
                for c in std::fs::read_to_string(&path)
                    .unwrap()
                    .chars()
                    .filter(|c| ('一'..='鿿').contains(c))
                {
                    assert!(
                        super::common(&c.to_string()) || glyphs.contains(&(c as u32)),
                        "{path:?}: {c}"
                    );
                }
            }
        }
    }

    #[test]
    fn common_text_and_full_unicode_fallback() {
        assert!(super::common("阅读测试 — Edge 01\n检查今日计划"));
        assert!(!super::common("汉字与韓文"));
        assert!(!super::common("补充平面𠀀"));
    }
}

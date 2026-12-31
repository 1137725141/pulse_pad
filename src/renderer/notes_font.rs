// The software renderer in Slint 1.12 shapes each text run with one face.
// Parsing a full CJK outline font here would expand every glyph into RAM.
// Its native bitmap format keeps the alpha masks in read-only binary pages.
use slint::private_unstable_api::re_exports::{
    BitmapFont, BitmapGlyph, BitmapGlyphs, CharacterMapEntry, Slice, WindowInner,
};

const NOTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/notes.sdf"));
// The offline notices need three extra letters from the OFL Cantarell face.
const CREDITS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/credits.sdf"));
const READING: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reading.sdf"));
// Only the translated interface characters absent from the original 22px
// strike. They share its font index and never require a third registration.
const READING_EXTRA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reading-extra.sdf"));

// Use a denser source for everyday text. Its GB2312 level 1 characters,
// punctuation, kana and Latin fit in the BMP. Uncommon characters keep the
// original full face for the entire text run, including while editing.
const COVERAGE: [u64; 1024] = {
    let mut bits = [0; 1024];
    let sources = [READING, READING_EXTRA];
    let mut index = 0;
    while index < sources.len() {
        let bytes = sources[index];
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let mut offset = 4;
        while offset < 4 + 10 * count {
            let code = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as usize;
            assert!(bytes[offset + 2] == 0 && bytes[offset + 3] == 0);
            bits[code / 64] |= 1 << (code % 64);
            offset += 10;
        }
        index += 1;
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

pub fn ui_alphabet(text: &str) -> bool {
    // Keep the original pixel-sized strikes for the small navigation and tab
    // labels. The 22px distance masks lose stroke contrast at 10–12px.
    text.chars()
        .all(|c| c.is_ascii() || "°·×…↑↓○●★☆✓办备待忘控监笔置记设".contains(c))
}

fn faces() -> &'static [BitmapFont; 2] {
    static FACES: std::sync::OnceLock<[BitmapFont; 2]> = std::sync::OnceLock::new();
    FACES.get_or_init(|| {
        [
            build_face(b"PulsePad Notes", 13, &[NOTES, CREDITS]),
            build_face(b"PulsePad Reading", 22, &[READING, READING_EXTRA]),
        ]
    })
}

pub fn register(window: &slint::Window) {
    // Slint 1.12 keeps its registry on the UI thread. Share the immutable
    // indices across test windows and register once per renderer thread.
    thread_local! {
        static REGISTERED: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() };
    }
    REGISTERED.with(|registered| {
        registered.get_or_init(|| {
            let adapter = WindowInner::from_pub(window).window_adapter();
            for face in faces() {
                adapter.renderer().register_bitmap_font(face);
            }
        });
    });
}

fn build_face(name: &'static [u8], pixel_size: i16, sources: &[&'static [u8]]) -> BitmapFont {
    let size = |data: &[u8]| u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    let total = sources.iter().map(|source| size(source)).sum();
    let mut characters = Vec::with_capacity(total);
    let mut glyphs = Vec::with_capacity(total);
    for &data in sources {
        let (records, mut pixels) = data[4..].split_at(size(data) * 10);
        for record in records.chunks_exact(10) {
            let code = u32::from_le_bytes(record[..4].try_into().unwrap());
            let (width, height) = (i16::from(record[6]), i16::from(record[7]));
            let area = width as usize * height as usize;
            // The signed-distance renderer reads one guard byte after each map.
            let (mask, rest) = pixels.split_at(area + usize::from(area != 0));
            pixels = rest;
            characters.push(CharacterMapEntry {
                code_point: char::from_u32(code).unwrap(),
                glyph_index: u16::try_from(glyphs.len()).unwrap(),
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
        assert!(pixels.is_empty());
    }
    // The compact character index stays sorted even though the masks are
    // physically grouped by UI use. Each index still names its original mask.
    characters.sort_unstable_by_key(|c| c.code_point);
    debug_assert!(characters
        .windows(2)
        .all(|pair| pair[0].code_point < pair[1].code_point));
    // Slint holds registered bitmap fonts for the lifetime of the application.
    // Called once when creating the sole top-level window.
    let sizes = Box::leak(Box::new([BitmapGlyphs {
        pixel_size,
        glyph_data: Slice::from_slice(glyphs.leak()),
    }]));
    BitmapFont {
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
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn grouped_masks_preserve_every_code_point_and_metric() {
        // Check the original A8s, not another copy of the reordered index.
        assert!(std::ptr::eq(super::faces(), super::faces()));
        for (source, face) in [
            ("notes", 0),
            ("credits", 0),
            ("reading", 1),
            ("reading-extra", 1),
        ] {
            let data = std::fs::read(format!("ui/assets/{source}.a8")).unwrap();
            let count = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
            let font = &super::faces()[face];
            let (records, mut pixels) = data[4..].split_at(count * 10);
            for record in records.chunks_exact(10) {
                let code = u32::from_le_bytes(record[..4].try_into().unwrap());
                let pos = font
                    .character_map
                    .binary_search_by_key(&code, |c| c.code_point as u32)
                    .unwrap();
                let glyph =
                    &font.glyphs[0].glyph_data[usize::from(font.character_map[pos].glyph_index)];
                let (w, h) = (usize::from(record[6]), usize::from(record[7]));
                let (mask, rest) = pixels.split_at(w * h);
                pixels = rest;
                let pad = i16::from(!mask.is_empty());
                assert_eq!(glyph.x_advance, i16::from_le_bytes([record[8], record[9]]));
                assert_eq!(glyph.x, (i16::from(record[4] as i8) - pad) * 64);
                assert_eq!(glyph.y, (i16::from(record[5] as i8) - pad) * 64);
                assert_eq!(glyph.width, w as i16 + 2 * pad);
                assert_eq!(glyph.height, h as i16 + 2 * pad);
                for (i, alpha) in mask.iter().enumerate() {
                    let sdf = glyph.data[(i / w + 1) * (w + 2) + i % w + 1] as i8;
                    let expected = if *alpha == 0 {
                        -48
                    } else {
                        let coverage = (f32::from(*alpha) / 255.).powf(0.9);
                        ((coverage - 0.5) * 255. / (6. * std::f32::consts::SQRT_2)).round() as i8
                    };
                    assert_eq!(sdf, expected, "{source} U+{code:04X}");
                }
            }
            assert!(pixels.is_empty());
        }
    }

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
        assert!(super::ui_alphabet("监控 备忘 设置 待办 1 笔记"));
        assert!(!super::ui_alphabet("監控"));
        assert!(super::common("阅读测试 — Edge 01\n检查今日计划"));
        assert!(!super::common("汉字与韓文"));
        assert!(!super::common("补充平面𠀀"));
    }
}

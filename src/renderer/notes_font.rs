// The software renderer in Slint 1.12 shapes each text run with one face.
// Parsing a full CJK outline font here would expand every glyph into RAM.
// Its native bitmap format keeps the alpha masks in read-only binary pages.
use slint::private_unstable_api::re_exports::{
    BitmapFont, BitmapGlyph, BitmapGlyphs, CharacterMapEntry, Slice, WindowInner,
};

const DATA: &[u8] = include_bytes!("../../ui/assets/notes.a8");

pub fn register(window: &slint::Window) {
    let count = u32::from_le_bytes(DATA[..4].try_into().unwrap()) as usize;
    let (records, mut pixels) = DATA[4..].split_at(count * 10);
    let mut characters = Vec::with_capacity(count);
    let mut glyphs = Vec::with_capacity(count);
    for (index, record) in records.chunks_exact(10).enumerate() {
        let code = u32::from_le_bytes(record[..4].try_into().unwrap());
        let (width, height) = (i16::from(record[6]), i16::from(record[7]));
        let (mask, rest) = pixels.split_at(width as usize * height as usize);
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
        pixel_size: 13,
        glyph_data: Slice::from_slice(glyphs.leak()),
    }]));
    let font = Box::leak(Box::new(BitmapFont {
        family_name: Slice::from_slice(b"PulsePad Notes"),
        character_map: Slice::from_slice(characters.leak()),
        units_per_em: 1000.,
        ascent: 1160.,
        descent: -288.,
        x_height: 543.,
        cap_height: 733.,
        glyphs: Slice::from_slice(sizes),
        weight: 400,
        italic: false,
        sdf: false,
    }));
    WindowInner::from_pub(window)
        .window_adapter()
        .renderer()
        .register_bitmap_font(font);
}

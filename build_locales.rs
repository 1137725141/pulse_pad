//! Validate the catalogs and compile them into read-only lookup tables.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const CODES: [&str; 8] = ["en", "zh-CN", "zh-TW", "ja", "ko", "es", "fr", "pt-BR"];

fn parameters(mut text: &str) -> Vec<&str> {
    let mut names = Vec::new();
    while let Some((literal, rest)) = text.split_once('{') {
        assert!(!literal.contains('}'));
        let (name, tail) = rest.split_once('}').expect("unclosed placeholder");
        assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        );
        names.push(name);
        text = tail;
    }
    assert!(!text.contains('}'));
    names.sort_unstable();
    names
}

pub fn compile(out: &Path) -> BTreeSet<char> {
    println!("cargo:rerun-if-changed=build_locales.rs");
    println!("cargo:rerun-if-changed=locales");
    let mut rows: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut interface = BTreeSet::new();
    for (index, code) in CODES.iter().enumerate() {
        let path = format!("locales/{code}.tsv");
        let source = fs::read_to_string(&path).expect("read locale");
        for line in source.lines() {
            let (key, text) = line.split_once('\t').expect("key and translation");
            assert!(
                !key.is_empty()
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b"._0123456789".contains(&b)),
                "{path}: invalid key {key}"
            );
            assert!(
                !text.trim().is_empty() && !text.contains('\t'),
                "{path}: empty or invalid {key}"
            );
            let translations = rows.entry(key.to_owned()).or_default();
            assert_eq!(
                translations.len(),
                index,
                "{path}: duplicate or unknown {key}"
            );
            if index > 0 {
                assert_eq!(
                    parameters(&translations[0]),
                    parameters(text),
                    "{path}: arguments for {key}"
                );
            }
            if key == "storage.free" {
                assert!(
                    parameters(text) == ["value"]
                        && (text.starts_with("{value} ") || text.ends_with(" {value}")),
                    "{path}: position the storage caption before or after the number"
                );
            }
            if key.starts_with("service.") {
                // These values travel as single lines inside two literal shell
                // here documents. Never allow a translation to end either one.
                assert!(!text.contains(['\r', '\0']) && !text.contains("\\n"));
            } else {
                interface.extend(text.chars());
            }
            translations.push(text.replace("\\n", "\n"));
        }
        for (key, values) in &rows {
            assert_eq!(values.len(), index + 1, "{path}: missing {key}");
        }
    }
    let mut rust = format!(
        "pub const CODES: [&str; {}] = {CODES:?};\nstatic TEXT: &[(&str, [&str; CODES.len()])] = &[\n",
        CODES.len()
    );
    for (key, values) in rows {
        rust.push_str(&format!("({key:?}, {values:?}),\n"));
    }
    rust.push_str("];\n");
    fs::write(out.join("locales.rs"), rust).expect("write locale table");
    interface
}

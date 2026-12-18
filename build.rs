mod build_support;
#[path = "src/repository.rs"]
mod repository;

// Slint selects a fixed bitmap strike by physical pixel size. The note
// alphabet has 44k glyphs, so a separate 2x strike would quadruple its maps.
// Repack existing edge coverage into a one-pixel signed distance ramp at
// build time instead. Slint interpolates it at the current window scale.
fn scalable_note_masks(name: &str) {
    let source = format!("ui/assets/{name}.a8");
    println!("cargo:rerun-if-changed={source}");
    let bytes = std::fs::read(source).expect("read bundled note glyphs");
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    let (header, mut masks) = bytes.split_at(4 + count * 10);
    let mut records = header.to_vec();
    let mut pixels = Vec::with_capacity(bytes.len());
    // Slint 1.12 software SDF uses signed bytes with a 6px distance range.
    let coverage = std::array::from_fn::<_, 256, _>(|alpha| {
        // Keep thin strokes when enlarging and leave actual whitespace
        // transparent even on a compact panel with a sub-1x scale.
        if alpha == 0 {
            -48i8 as u8
        } else {
            let c = (alpha as f32 / 255.).powf(0.9);
            ((c - 0.5) * 255. / (6. * std::f32::consts::SQRT_2)).round() as i8 as u8
        }
    });
    for rec in records[4..].chunks_exact_mut(10) {
        let (w, h) = (rec[6] as usize, rec[7] as usize);
        if w == 0 || h == 0 {
            continue;
        }
        let (mask, rest) = masks.split_at(w * h);
        masks = rest;
        // Transparent one-texel perimeter and final guard for bilinear
        // sampling. Preserve the original advance and baseline.
        rec[4] = (rec[4] as i8 - 1) as u8;
        rec[5] = (rec[5] as i8 - 1) as u8;
        rec[6] += 2;
        rec[7] += 2;
        pixels.resize(pixels.len() + w + 2, coverage[0]);
        for row in mask.chunks_exact(w) {
            pixels.push(coverage[0]);
            pixels.extend(row.iter().map(|a| coverage[*a as usize]));
            pixels.push(coverage[0]);
        }
        pixels.resize(pixels.len() + w + 2, coverage[0]);
        pixels.push(0);
    }
    assert!(masks.is_empty());
    records.append(&mut pixels);
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join(format!("{name}.sdf")), records).expect("write scaled glyph maps");
}

fn main() {
    scalable_note_masks("notes");
    scalable_note_masks("reading");
    println!("cargo:rerun-if-changed=src/repository.rs");
    println!("cargo:rerun-if-env-changed=GITHUB_REPOSITORY");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    if let Some(path) = git(&["rev-parse", "--git-path", "config"]) {
        println!("cargo:rerun-if-changed={path}");
    }
    let origin = git(&["remote", "get-url", "origin"]).unwrap_or_default();
    let ci = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    let repo = repository::from_origin(&origin)
        .or_else(|| repository::slug(&ci))
        .unwrap_or("");
    println!("cargo:rustc-env=PULSE_PAD_REPO={repo}");
    // The bitmap font matcher selects a physical pixel size. Include 1x and
    // 2x strikes for the small UI subset and its tabular digits.
    std::env::set_var(
        "SLINT_FONT_SIZES",
        "10,11,12,13,14,15,16,18,20,22,24,26,28,30,32,36,40",
    );
    let style = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);
    slint_build::compile_with_config("ui/app.slint", style).expect("compile PulsePad UI");
    println!("cargo:rerun-if-changed=build_support.rs");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let source = out.join("app.rs");
    let packed = out.join("app-packed.rs");
    let bytes = build_support::pack_font_literals(
        std::io::BufReader::new(std::fs::File::open(&source).expect("Slint output")),
        std::io::BufWriter::new(std::fs::File::create(&packed).expect("write compact UI")),
    )
    .expect("compact software fonts");
    if bytes > 0 {
        std::fs::rename(packed, source).expect("install compact UI in build directory");
    } else {
        std::fs::remove_file(packed).expect("remove unused UI copy");
    }
}

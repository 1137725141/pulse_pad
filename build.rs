#[path = "src/repository.rs"]
mod repository;
fn main() {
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
}

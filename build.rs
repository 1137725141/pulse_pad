fn main() {
    // Include the runtime sizes used by badges, values and compact rates.
    std::env::set_var("SLINT_FONT_SIZES", "10,11,12,13,14,15,18");
    let style = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);
    slint_build::compile_with_config("ui/app.slint", style).expect("compile PulsePad UI");
}

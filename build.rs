fn main() {
    // Conditional text sizes are resolved at runtime by the card and toolbar.
    std::env::set_var("SLINT_FONT_SIZES", "16,19");
    let style = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .embed_resources(slint_build::EmbedResourcesKind::EmbedForSoftwareRenderer);
    slint_build::compile_with_config("ui/app.slint", style).expect("compile PulsePad UI");
}

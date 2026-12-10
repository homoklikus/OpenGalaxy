fn main() {
    let cfg = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("translations")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", cfg).expect("Slint UI compilation");
    println!("cargo:rerun-if-changed=translations");
}

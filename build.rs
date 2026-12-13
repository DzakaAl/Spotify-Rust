use slint_build::{CompilerConfiguration, DefaultTranslationContext};

fn main() {
    println!("cargo:rerun-if-changed=translations");
    let config = CompilerConfiguration::new()
        .with_bundled_translations("translations")
        .with_default_translation_context(DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/app.slint", config).expect("UI gagal dikompilasi");
}

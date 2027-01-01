use i18n_embed::{
    DefaultLocalizer, LanguageLoader, Localizer,
    fluent::{FluentLanguageLoader, fluent_language_loader},
};
use rust_embed::RustEmbed;
use std::sync::LazyLock;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let loader: FluentLanguageLoader = fluent_language_loader!();
    loader
        .load_fallback_language(&Localizations)
        .expect("failed to load fallback language");
    loader
});

#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id)
    }};
    ($message_id:literal, $($args:expr),*) => {{
        i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args), *)
    }};
}

/// Initialize localization with the system locale.
pub fn init() {
    let localizer = DefaultLocalizer::new(&*LANGUAGE_LOADER, &Localizations);
    let requested_languages = i18n_embed::DesktopLanguageRequester::requested_languages();
    if let Err(e) = localizer.select(&requested_languages) {
        tracing::warn!("Failed to select locale: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pt_br_loads_and_translates_every_setting() {
        let loader: FluentLanguageLoader = fluent_language_loader!();
        let language = "pt-BR".parse().unwrap();
        loader.load_languages(&Localizations, &[language]).unwrap();
        assert_eq!(loader.get("general-apply"), "Aplicar");
        let english = include_str!("../i18n/en/cosmic-ext-rdp-settings.ftl");
        let portuguese = include_str!("../i18n/pt-BR/cosmic-ext-rdp-settings.ftl");
        for key in english
            .lines()
            .filter_map(|s| s.split_once(" = ").map(|(k, _)| k))
        {
            assert!(
                portuguese
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} = "))),
                "missing Brazilian Portuguese translation for {key}"
            );
        }
    }
}

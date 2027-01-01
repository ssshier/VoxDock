use fluent_bundle::{FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

const ZH_CN_FTL: &str = include_str!("../locales/zh-CN/main.ftl");
const EN_US_FTL: &str = include_str!("../locales/en-US/main.ftl");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    ZhCn,
    EnUs,
}

impl Locale {
    pub fn parse(tag: &str) -> Self {
        if tag.to_ascii_lowercase().starts_with("en") {
            Self::EnUs
        } else {
            Self::ZhCn
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::EnUs => "en-US",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::ZhCn => ZH_CN_FTL,
            Self::EnUs => EN_US_FTL,
        }
    }
}

pub struct I18n {
    locale: Locale,
    bundle: FluentBundle<FluentResource>,
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        let lang_id: LanguageIdentifier = locale.code().parse().expect("valid BCP-47 locale");
        let mut bundle = FluentBundle::new(vec![lang_id]);
        let resource =
            FluentResource::try_new(locale.source().to_string()).expect("valid bundled FTL");
        bundle
            .add_resource(resource)
            .expect("unique bundled FTL keys");
        Self { locale, bundle }
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn t(&self, key: &str) -> String {
        let Some(msg) = self.bundle.get_message(key) else {
            return key.to_string();
        };
        let Some(pattern) = msg.value() else {
            return key.to_string();
        };
        let mut errors = Vec::new();
        self.bundle
            .format_pattern(pattern, None, &mut errors)
            .into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn extract_keys(ftl: &str) -> BTreeSet<String> {
        ftl.lines()
            .filter_map(|line| {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    return None;
                }
                trimmed.split('=').next().map(|k| k.trim().to_string())
            })
            .collect()
    }

    #[test]
    fn zh_and_en_locales_have_exact_key_parity() {
        let zh = extract_keys(ZH_CN_FTL);
        let en = extract_keys(EN_US_FTL);
        assert_eq!(zh, en, "zh-CN and en-US FTL keys must stay in lockstep");
        assert!(!zh.is_empty());
    }

    #[test]
    fn translates_known_keys_and_falls_back_on_unknown() {
        let zh = I18n::new(Locale::ZhCn);
        assert_eq!(zh.t("app-name"), "VoxDock");
        assert_eq!(zh.t("nav-dictation"), "听写与输入");

        let en = I18n::new(Locale::EnUs);
        assert_eq!(en.t("nav-dictation"), "Dictation");
        assert_eq!(en.t("missing-key"), "missing-key");
    }
}

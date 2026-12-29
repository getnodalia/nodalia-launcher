//! Tests for the i18n catalogs (format, duplicates, placeholders, plural forms, coverage) and the
//! lookups.

use std::collections::{BTreeSet, HashSet};

use super::catalog::{Catalog, unescape};
use super::lang::{Script, name_sort_key, plural_arabic, plural_czech, plural_east_slavic, plural_hebrew, plural_polish, plural_romanian};
use super::{LANGUAGES, Lang, LangInfo, fmt, lang_from_tag, message, tr, trn};

#[test]
fn a_filled_in_value_is_never_read_as_a_placeholder() {
    assert_eq!(fmt("{name}: {error}", &[("name", "{error}"), ("error", "disk full")]), "{error}: disk full");
    assert_eq!(fmt("{a} and {a}", &[("a", "{a}")]), "{a} and {a}");
}

#[test]
fn placeholders_nobody_filled_stay_as_written() {
    assert_eq!(fmt("{a} {b} { {} }{", &[("a", "1")]), "1 {b} { {} }{");
    assert_eq!(fmt("{{a}", &[("a", "1")]), "{1");
}

/// Each catalog's rows as (line number, context, source, translation), split exactly as the
/// parser does: `trim_end` only, since a plain row *starts* with a TAB.
fn rows(lang: &LangInfo) -> Vec<(usize, &str, &str, &str)> {
    let mut out = Vec::new();
    for (i, line) in lang.source.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [context, source, translation] = fields.as_slice() else {
            panic!("{} line {}: expected 3 tab-separated fields: {line:?}", lang.code, i + 1);
        };
        out.push((i + 1, *context, *source, *translation));
    }
    out
}

/// Every catalog that carries rows (English is the built-in source, with no file of its own).
fn catalogs() -> impl Iterator<Item = &'static LangInfo> {
    LANGUAGES.iter().filter(|l| !l.source.is_empty())
}

/// The `{name}` placeholders a source or translation line carries, for comparison.
fn placeholders(template: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let Some(len) = rest[open..].find('}') else { break };
        let name = &rest[open + 1..open + len];
        if !name.is_empty() {
            out.insert(name.to_string());
        }
        rest = &rest[open + len + 1..];
    }
    out
}

#[test]
fn catalogs_have_rows_and_no_empty_translations() {
    for lang in catalogs() {
        let rows = rows(lang);
        assert!(rows.iter().filter(|r| r.1.is_empty()).count() > 50, "{}: plain rows were skipped", lang.code);
        for (line, _, source, translation) in rows {
            assert!(!source.is_empty() && !translation.is_empty(), "{} line {line}: empty field", lang.code);
        }
    }
}

#[test]
fn no_duplicate_keys() {
    for lang in catalogs() {
        let mut seen = HashSet::new();
        for (line, context, source, _) in rows(lang) {
            assert!(seen.insert((context, source)), "{} line {line}: duplicate key {context:?} {source:?}", lang.code);
        }
    }
}

#[test]
fn placeholders_match_in_translation() {
    for lang in catalogs() {
        for (line, context, source, translation) in rows(lang) {
            if context == "@id" {
                continue; // keyed by id: the English label isn't in the row
            }
            // Translations may reorder placeholders, but must keep each one.
            let (src, tgt) = (placeholders(source), placeholders(translation));
            assert_eq!(src, tgt, "{} line {line}: placeholders differ: {source:?} -> {translation:?}", lang.code);
        }
    }
}

#[test]
fn plural_forms_count_matches_language() {
    for lang in catalogs() {
        for (line, context, _, translation) in rows(lang) {
            if context == "@plural" {
                let forms = translation.split('|').count();
                assert_eq!(forms, lang.plural_forms, "{} line {line}: {translation:?}", lang.code);
            }
        }
        // The plural rule never asks for a form the catalog doesn't have.
        for n in (0..2_000).chain([10_000, 123_456, u64::from(u32::MAX), u64::MAX]) {
            assert!((lang.plural)(n) < lang.plural_forms, "{}: {n}", lang.code);
        }
    }
}

#[test]
fn every_msg_row_translates_its_own_text() {
    for lang in catalogs() {
        let cat = Catalog::parse(lang.source);
        for (line, context, source, translation) in rows(lang) {
            if context == "@msg" {
                assert_eq!(cat.message(&unescape(source)).as_deref(), Some(unescape(translation).as_str()), "{} line {line}", lang.code);
            }
        }
    }
}

#[test]
fn ellipsis_preserved() {
    for lang in catalogs() {
        for (line, context, source, translation) in rows(lang) {
            if context.starts_with('@') {
                continue;
            }
            assert_eq!(source.ends_with('…'), translation.ends_with('…'), "{} line {line}: {source:?} -> {translation:?}", lang.code);
        }
    }
}

/// Every string the UI looks up by literal (`tl!("…")`, `t("…")`) in the language of each catalog
/// that claims to be complete.
#[test]
fn complete_catalogs_cover_every_ui_literal() {
    let sources = [
        include_str!("../accounts.rs"),
        include_str!("../app.rs"),
        include_str!("../catalog.rs"),
        include_str!("../discover.rs"),
        include_str!("../nodui.rs"),
        include_str!("../palette.rs"),
        include_str!("../details.rs"),
        include_str!("../dialogs.rs"),
        include_str!("../card_parts.rs"),
        include_str!("../model.rs"),
        include_str!("../notes.rs"),
        include_str!("../settings.rs"),
        include_str!("../settings_dialog.rs"),
        include_str!("../sidebar.rs"),
        include_str!("../views.rs"),
        include_str!("../widgets.rs"),
        // The desktop shell's tray menu and tooltip.
        include_str!("../../../../apps/nodalia-launcher/src/tray.rs"),
    ];
    let mut keys = BTreeSet::new();
    for source in sources {
        // `t("…")` calls, not `fmt(`, `.get(` and the like.
        for (i, _) in source.match_indices("t(\"") {
            if source[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let start = i + 3;
            if let Some(len) = source[start..].find('"') {
                keys.insert(&source[start..start + len]);
            }
        }
        for (i, _) in source.match_indices("tl!(\"") {
            let start = i + 5;
            if let Some(len) = source[start..].find('"') {
                keys.insert(&source[start..start + len]);
            }
        }
    }
    assert!(keys.len() > 100, "found only {} UI literals", keys.len());
    // Plural keys: `tn(n, "one", "other")`, `trn(lang, n, "one", "other")`.
    let mut plurals = BTreeSet::new();
    for source in sources {
        for (i, call) in source.match_indices("tn(").chain(source.match_indices("trn(")) {
            if source[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') || source[i + call.len()..].starts_with(')') {
                continue;
            }
            let forms: Vec<&str> = source[i..].split('"').skip(1).step_by(2).take(2).collect();
            if let [one, other] = forms.as_slice() {
                plurals.insert(format!("{one}|{other}"));
            }
        }
    }
    assert!(plurals.len() >= 4, "found only {plurals:?}");
    for lang in Lang::all().filter(|l| l.complete_menus()) {
        let missing: Vec<_> = keys.iter().filter(|k| !super::has(lang, k)).collect();
        assert!(missing.is_empty(), "{} is missing translations for {missing:#?}", lang.code());
        let missing: Vec<_> = plurals.iter().filter(|k| lang.catalog().plural(k, 0).is_none()).collect();
        assert!(missing.is_empty(), "{} is missing @plural rows for {missing:#?}", lang.code());
    }
}

#[test]
fn complete_catalogs_translate_every_tagline() {
    for lang in Lang::all().filter(|l| l.complete_menus()) {
        for app in &nodalia_launcher_core::SUITE {
            assert_ne!(super::tr_ctx(lang, app.id, app.tagline), app.tagline, "{}: {}", lang.code(), app.id);
        }
    }
}

#[test]
fn product_names_stay_in_english() {
    for lang in Lang::all() {
        for name in ["Nodalia Launcher", "Nodalia apps", "Launcher"] {
            assert_eq!(tr(lang, name), name, "{}", lang.code());
        }
    }
}

#[test]
fn russian_plural_rule_works() {
    for n in [1, 21, 31, 101] {
        assert_eq!(plural_east_slavic(n), 0, "{n}");
    }
    for n in [2, 3, 4, 22, 23, 24, 102] {
        assert_eq!(plural_east_slavic(n), 1, "{n}");
    }
    for n in [0, 5, 11, 12, 13, 14, 15, 100, 111] {
        assert_eq!(plural_east_slavic(n), 2, "{n}");
    }
    assert_eq!(trn(Lang::RU, 21, "{n} day ago", "{n} days ago"), "21 день назад");
    assert_eq!(trn(Lang::RU, 3, "{n} day ago", "{n} days ago"), "3 дня назад");
}

#[test]
fn ukrainian_locales_and_plurals_work() {
    for tag in ["uk", "uk-UA", "uk_UA.UTF-8", "UK_ua"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::UK), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "uk-UA", "en-US"]), Some(Lang::UK));
    // Ukrainian counts share Russian's rule: 1 (but not 11) is "one", 2–4 (but not 12–14) "few",
    // everything else "many".
    assert_eq!(trn(Lang::UK, 1, "{n} app", "{n} apps"), "1 застосунок");
    assert_eq!(trn(Lang::UK, 3, "{n} app", "{n} apps"), "3 застосунки");
    assert_eq!(trn(Lang::UK, 5, "{n} app", "{n} apps"), "5 застосунків");
    assert_eq!(trn(Lang::UK, 21, "{n} day ago", "{n} days ago"), "21 день тому");
    assert_eq!(trn(Lang::UK, 22, "{n} day ago", "{n} days ago"), "22 дні тому");
    assert_eq!(trn(Lang::UK, 12, "{n} day ago", "{n} days ago"), "12 днів тому");
    // A key the Ukrainian catalog doesn't carry falls back to the English forms.
    assert_eq!(trn(Lang::UK, 3, "{n} unknown item", "{n} unknown items"), "3 unknown items");
    assert_eq!(super::tr_ctx(Lang::UK, "month", "Mar"), "бер.");
    assert_eq!(tr(Lang::UK, "{month} {day}, {year}"), "{day} {month} {year}");
    assert_eq!(message(Lang::UK, "Lienzo updated to 0.5.0"), "Застосунок Lienzo оновлено до 0.5.0");
    assert_eq!(tr(Lang::UK, "Untranslated diagnostic"), "Untranslated diagnostic");
}

#[test]
fn czech_plural_rule_works() {
    for n in [0, 5, 11, 21, 22, 25] {
        assert_eq!(plural_czech(n), 2, "{n}");
    }
    assert_eq!(plural_czech(1), 0);
    for n in [2, 4] {
        assert_eq!(plural_czech(n), 1, "{n}");
    }
    assert_eq!(trn(Lang::CS, 1, "{n} app", "{n} apps"), "1 aplikace");
    assert_eq!(trn(Lang::CS, 2, "{n} app", "{n} apps"), "2 aplikace");
    assert_eq!(trn(Lang::CS, 5, "{n} app", "{n} apps"), "5 aplikací");
}

#[test]
fn polish_plural_rule_works() {
    // Polish says "one" only for 1 itself: 21, 31 and 101 take "many", unlike Russian.
    assert_eq!(plural_polish(1), 0);
    for n in [2, 3, 4, 22, 23, 24, 102, 122] {
        assert_eq!(plural_polish(n), 1, "{n}");
    }
    for n in [0, 5, 11, 12, 13, 14, 15, 21, 25, 31, 100, 101, 111, 112] {
        assert_eq!(plural_polish(n), 2, "{n}");
    }
    assert_eq!(trn(Lang::PL, 1, "{n} app", "{n} apps"), "1 aplikacja");
    assert_eq!(trn(Lang::PL, 3, "{n} app", "{n} apps"), "3 aplikacje");
    assert_eq!(trn(Lang::PL, 22, "{n} app", "{n} apps"), "22 aplikacje");
    assert_eq!(trn(Lang::PL, 5, "{n} app", "{n} apps"), "5 aplikacji");
    assert_eq!(trn(Lang::PL, 21, "{n} app", "{n} apps"), "21 aplikacji");
    // A key the Polish catalog doesn't carry falls back to the English forms.
    assert_eq!(trn(Lang::PL, 3, "{n} unknown item", "{n} unknown items"), "3 unknown items");
}

#[test]
fn untranslated_plurals_fall_back_to_english_by_count() {
    // Russian's rule says "one" for 21, but English says "other".
    assert_eq!(trn(Lang::RU, 21, "{n} unknown item", "{n} unknown items"), "21 unknown items");
    assert_eq!(trn(Lang::RU, 1, "{n} unknown item", "{n} unknown items"), "1 unknown item");
    assert_eq!(trn(Lang::EN, 0, "{n} app", "{n} apps"), "0 apps");
}

#[test]
fn locale_tags_resolve() {
    for tag in ["cs", "cs-CZ", "cs_CZ.UTF-8", "CS_cz"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::CS), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "cs-CZ", "en-US"]), Some(Lang::CS));
    assert_eq!(lang_from_tag("pt_BR.UTF-8"), Some(Lang::PT_BR));
    assert_eq!(lang_from_tag("pt-BR"), Some(Lang::PT_BR));
    assert_eq!(lang_from_tag("pt"), Some(Lang::PT_BR));
    assert_eq!(lang_from_tag("ru_RU.UTF-8"), Some(Lang::RU));
    assert_eq!(lang_from_tag("ru-RU"), Some(Lang::RU));
    assert_eq!(lang_from_tag("en-US"), Some(Lang::EN));
    assert_eq!(lang_from_tag("C"), Some(Lang::EN));
    assert_eq!(lang_from_tag("C.UTF-8"), Some(Lang::EN));
    assert_eq!(lang_from_tag("POSIX"), Some(Lang::EN));
    assert_eq!(lang_from_tag("xx-XX"), None);
    assert_eq!(lang_from_tag(""), None);
    assert_eq!(super::detect::first_supported(["xx-XX", "ru-RU", "en-US"]), Some(Lang::RU));
}

#[test]
fn an_abusive_locale_tag_is_bounded() {
    // The web shell reads `#?lang=` straight from the URL. A tag of thousands of one-character
    // subtags must not trigger quadratic prefix allocation (CWE-400): it is rejected outright,
    // and resolution still falls back to English.
    let huge = "a-".repeat(100_000);
    assert_eq!(lang_from_tag(&huge), None);
    assert_eq!(super::detect::first_supported([huge.as_str(), "en-US"]), Some(Lang::EN));
    // An over-long single tag is rejected too, without scanning its whole length into candidates.
    assert_eq!(lang_from_tag(&"x".repeat(10_000)), None);
    // Legitimate multi-subtag tags still resolve.
    assert_eq!(lang_from_tag("zh-Hans-CN"), Some(Lang::ZH_CN));
}

#[test]
fn german_locales_resolve() {
    for tag in ["de", "de-DE", "de_DE.UTF-8", "de-AT", "de-CH", "de_CH.UTF-8", "DE_de"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::DE), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "de-DE", "en-US"]), Some(Lang::DE));
}

#[test]
fn german_counts_dates_and_messages_work() {
    assert_eq!(trn(Lang::DE, 1, "{n} app", "{n} apps"), "1 App");
    assert_eq!(trn(Lang::DE, 0, "{n} app", "{n} apps"), "0 Apps");
    assert_eq!(trn(Lang::DE, 21, "{n} day ago", "{n} days ago"), "vor 21 Tagen");
    assert_eq!(trn(Lang::DE, 1, "{n} day ago", "{n} days ago"), "vor 1 Tag");
    assert_eq!(super::tr_ctx(Lang::DE, "month", "Mar"), "März");
    assert_eq!(tr(Lang::DE, "{month} {day}, {year}"), "{day}. {month} {year}");
    assert_eq!(message(Lang::DE, "Lienzo updated to 0.5.0"), "Lienzo auf 0.5.0 aktualisiert");
    assert_eq!(tr(Lang::DE, "Untranslated diagnostic"), "Untranslated diagnostic");
}

#[test]
fn hungarian_locales_and_plurals_work() {
    for tag in ["hu", "hu-HU", "hu_HU.UTF-8", "HU_hu"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::HU), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "hu-HU", "en-US"]), Some(Lang::HU));
    // After a number the noun stays singular; 1 is still the "one" form.
    assert_eq!(trn(Lang::HU, 0, "{n} app", "{n} apps"), "0 alkalmazás");
    assert_eq!(trn(Lang::HU, 1, "{n} app", "{n} apps"), "1 alkalmazás");
    assert_eq!(trn(Lang::HU, 2, "{n} app", "{n} apps"), "2 alkalmazás");
    assert_eq!(trn(Lang::HU, 21, "{n} day ago", "{n} days ago"), "21 napja");
    assert_eq!(trn(Lang::HU, 1, "{n} day ago", "{n} days ago"), "1 napja");
    assert_eq!(super::tr_ctx(Lang::HU, "month", "Mar"), "márc.");
    assert_eq!(tr(Lang::HU, "{month} {day}, {year}"), "{year}. {month} {day}.");
    assert_eq!(message(Lang::HU, "Lienzo updated to 0.5.0"), "Lienzo frissítve. Verzió: 0.5.0");
    assert_eq!(tr(Lang::HU, "Untranslated diagnostic"), "Untranslated diagnostic");
}

#[test]
fn french_locales_and_plurals_work() {
    for tag in ["fr", "fr-FR", "fr_CA.UTF-8", "fr-BE", "FR_ch"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::FR), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "fr-FR", "en-US"]), Some(Lang::FR));
    // 0 and 1 are singular in French, unlike English.
    assert_eq!(trn(Lang::FR, 0, "{n} app", "{n} apps"), "0 application");
    assert_eq!(trn(Lang::FR, 1, "{n} app", "{n} apps"), "1 application");
    assert_eq!(trn(Lang::FR, 2, "{n} app", "{n} apps"), "2 applications");
    assert_eq!(trn(Lang::FR, 3, "{n} day ago", "{n} days ago"), "il y a 3 jours");
}

#[test]
fn spanish_locales_and_plurals_work() {
    for tag in ["es", "es-ES", "es_MX.UTF-8", "es-419", "es-PA", "ES_ar"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::ES), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "es-PA", "en-US"]), Some(Lang::ES));
    // Only 1 is singular in Spanish, as in English.
    assert_eq!(trn(Lang::ES, 0, "{n} app", "{n} apps"), "0 aplicaciones");
    assert_eq!(trn(Lang::ES, 1, "{n} app", "{n} apps"), "1 aplicación");
    assert_eq!(trn(Lang::ES, 3, "{n} day ago", "{n} days ago"), "hace 3 días");
    assert_eq!(tr(Lang::ES, "{month} {day}, {year}"), "{day} {month} {year}");
    assert_eq!(message(Lang::ES, "Lienzo updated to 0.5.0"), "Lienzo actualizada a 0.5.0");
}

#[test]
fn polish_locales_resolve() {
    for tag in ["pl", "pl-PL", "pl_PL.UTF-8", "PL_pl"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::PL), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "pl-PL", "en-US"]), Some(Lang::PL));
}

#[test]
fn chinese_locales_respect_the_script() {
    for tag in ["zh", "zh-CN", "zh_CN.UTF-8", "zh-SG", "zh-Hans", "zh-Hans-CN", "zh-Hans-HK", "ZH_cn"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::ZH_CN), "{tag}");
    }
    for tag in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-CN", "zh-Hant-SG", "zh_TW.UTF-8", "ZH_hant"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::ZH_TW), "{tag}");
    }
    // An explicit script wins over the region.
    assert_eq!(lang_from_tag("zh-Hans-TW"), Some(Lang::ZH_CN));
    // A Traditional Chinese system that also lists English gets Traditional Chinese.
    assert_eq!(super::detect::first_supported(["zh-Hant-TW", "en-US"]), Some(Lang::ZH_TW));
    // A region with no explicit script and no Traditional Chinese convention stays unsupported.
    assert_eq!(lang_from_tag("zh-MY"), None);
}

#[test]
fn chinese_counts_and_english_fallback_work() {
    for n in [0, 1, 2, 11, 100] {
        assert_eq!(trn(Lang::ZH_CN, n, "{n} app", "{n} apps"), format!("{n} 个应用"));
        assert_eq!(trn(Lang::ZH_CN, n, "{n} min ago", "{n} min ago"), format!("{n} 分钟前"));
    }
    assert_eq!(trn(Lang::ZH_CN, 2, "{n} unknown item", "{n} unknown items"), "2 unknown items");
    assert_eq!(tr(Lang::ZH_CN, "Untranslated diagnostic"), "Untranslated diagnostic");
    assert_eq!(message(Lang::ZH_CN, "Lienzo updated to 0.5.0"), "Lienzo 已更新至 0.5.0");
}

#[test]
fn traditional_chinese_locales_and_counts_work() {
    for tag in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-TW", "zh_TW.UTF-8", "ZH_hant"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::ZH_TW), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["zh-Hant-TW", "en-US"]), Some(Lang::ZH_TW));
    // Traditional Chinese has one plural form.
    for n in [0, 1, 2, 11, 100] {
        assert_eq!(trn(Lang::ZH_TW, n, "{n} app", "{n} apps"), format!("{n} 個應用程式"));
        assert_eq!(trn(Lang::ZH_TW, n, "{n} min ago", "{n} min ago"), format!("{n} 分鐘前"));
        assert_eq!(trn(Lang::ZH_TW, n, "{n} day ago", "{n} days ago"), format!("{n} 天前"));
    }
    assert_eq!(trn(Lang::ZH_TW, 2, "{n} unknown item", "{n} unknown items"), "2 unknown items");
    assert_eq!(tr(Lang::ZH_TW, "Untranslated diagnostic"), "Untranslated diagnostic");
    assert_eq!(tr(Lang::ZH_TW, "{month} {day}, {year}"), "{year}年{month}{day}日");
    assert_eq!(super::tr_ctx(Lang::ZH_TW, "month", "Mar"), "3月");
    assert_eq!(tr(Lang::ZH_TW, "Settings"), "設定");
    assert_eq!(tr(Lang::ZH_TW, "Uninstall…"), "解除安裝…");
    // The product's "Launcher" tag stays in English (AGENTS.md).
    assert_eq!(tr(Lang::ZH_TW, "Launcher"), "Launcher");
    assert_eq!(message(Lang::ZH_TW, "Lienzo updated to 0.5.0"), "Lienzo 已更新至 0.5.0");
}

#[test]
fn japanese_locales_and_counts_work() {
    for tag in ["ja", "ja-JP", "ja_JP.UTF-8", "JA_jp"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::JA), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "ja-JP", "en-US"]), Some(Lang::JA));
    // Japanese has one plural form.
    for n in [0, 1, 2, 11, 100] {
        assert_eq!(trn(Lang::JA, n, "{n} app", "{n} apps"), format!("{n} 個のアプリ"));
        assert_eq!(trn(Lang::JA, n, "{n} day ago", "{n} days ago"), format!("{n} 日前"));
    }
    assert_eq!(trn(Lang::JA, 2, "{n} unknown item", "{n} unknown items"), "2 unknown items");
    assert_eq!(tr(Lang::JA, "Untranslated diagnostic"), "Untranslated diagnostic");
    assert_eq!(super::tr_ctx(Lang::JA, "month", "Mar"), "3月");
    assert_eq!(tr(Lang::JA, "{month} {day}, {year}"), "{year}年{month}{day}日");
    assert_eq!(message(Lang::JA, "Lienzo updated to 0.5.0"), "Lienzo を 0.5.0 に更新しました");
}

#[test]
fn georgian_locales_and_counts_work() {
    for tag in ["ka", "ka-GE", "ka_GE.UTF-8", "KA_ge"] {
        assert_eq!(lang_from_tag(tag), Some(Lang::KA), "{tag}");
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "ka-GE", "en-US"]), Some(Lang::KA));
    // After a number the noun stays singular, so both forms are the same; 1 is still "one".
    for n in [0, 1, 2, 21, 100] {
        assert_eq!(trn(Lang::KA, n, "{n} app", "{n} apps"), format!("{n} აპლიკაცია"));
        assert_eq!(trn(Lang::KA, n, "{n} day ago", "{n} days ago"), format!("{n} დღის წინ"));
    }
    assert_eq!(trn(Lang::KA, 2, "{n} unknown item", "{n} unknown items"), "2 unknown items");
    assert_eq!(tr(Lang::KA, "Untranslated diagnostic"), "Untranslated diagnostic");
    assert_eq!(super::tr_ctx(Lang::KA, "month", "Mar"), "მარ");
    assert_eq!(tr(Lang::KA, "{month} {day}, {year}"), "{day} {month}, {year}");
    assert_eq!(message(Lang::KA, "Lienzo updated to 0.5.0"), "Lienzo განახლდა ვერსიამდე 0.5.0");
    // Georgian has no letter case: no Mtavruli (U+1C90–U+1CBF) in the interface.
    assert!(!Lang::KA.0.source.chars().any(|c| ('\u{1c90}'..='\u{1cbf}').contains(&c)));
}

/// With the system's Chinese font installed, every UI family can draw the whole Simplified and
/// Traditional Chinese catalogs. Machines without one (CI, the web) skip this; the UI then stays
/// in English.
#[test]
fn system_font_covers_chinese_in_every_ui_family() {
    use egui::{FontFamily, FontId};
    for lang in [Lang::ZH_CN, Lang::ZH_TW] {
        if !crate::theme::cjk_font_available(lang) {
            continue;
        }
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, Some(lang));
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let text: String = lang
            .0
            .source
            .lines()
            .filter_map(|line| line.split('\t').nth(2))
            .flat_map(str::chars)
            .filter(|c| ('\u{3400}'..='\u{9fff}').contains(c))
            .collect();
        assert!(text.chars().count() > 500, "{}", lang.code());
        for family in [FontFamily::Proportional, FontFamily::Monospace, crate::theme::medium(), crate::theme::semibold(), crate::theme::display()] {
            ctx.fonts_mut(|fonts| {
                assert!(fonts.has_glyphs(&FontId::new(14.0, family.clone()), &text), "{}: missing glyph in {family:?}", lang.code());
            });
        }
    }
}

/// With a system CJK font installed, every UI family can draw the whole Japanese catalog.
/// Machines without one (CI, the web) skip this.
#[test]
fn system_font_covers_japanese_in_every_ui_family() {
    use egui::{FontFamily, FontId};
    if !crate::theme::cjk_font_available(Lang::JA) {
        return;
    }
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx, Some(Lang::JA));
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
    let text: String = Lang::JA
        .0
        .source
        .lines()
        .filter_map(|line| line.split('\t').nth(2))
        .flat_map(str::chars)
        .filter(|c| ('\u{3040}'..='\u{30ff}').contains(c) || ('\u{3400}'..='\u{9fff}').contains(c))
        .collect();
    assert!(text.chars().count() > 200);
    for family in [FontFamily::Proportional, FontFamily::Monospace, crate::theme::medium(), crate::theme::semibold(), crate::theme::display()] {
        ctx.fonts_mut(|fonts| assert!(fonts.has_glyphs(&FontId::new(14.0, family.clone()), &text), "missing glyph in {family:?}"));
    }
}

/// With a system Georgian font installed, every UI family can draw the whole Georgian catalog.
/// Machines without one (the web, minimal Linux installs) skip this.
#[test]
fn system_font_covers_georgian_in_every_ui_family() {
    use egui::{FontFamily, FontId};
    if !crate::theme::cjk_font_available(Lang::KA) {
        return;
    }
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx, Some(Lang::KA));
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
    let text: String = Lang::KA
        .0
        .source
        .lines()
        .filter_map(|line| line.split('\t').nth(2))
        .flat_map(str::chars)
        .filter(|c| ('\u{10d0}'..='\u{10ff}').contains(c))
        .collect();
    assert!(text.chars().count() > 1000);
    for family in [FontFamily::Proportional, FontFamily::Monospace, crate::theme::medium(), crate::theme::semibold(), crate::theme::display()] {
        ctx.fonts_mut(|fonts| assert!(fonts.has_glyphs(&FontId::new(14.0, family.clone()), &text), "missing glyph in {family:?}"));
    }
}

/// Every language the Launcher targets, by code, is registered once, and English is the fallback
/// ahead of all of them.
#[test]
fn all_target_languages_are_registered() {
    const TARGETS: [&str; 29] = [
        "ar", "bg", "bs", "cs", "da", "de", "es", "fi", "fr", "he", "hu", "id", "it", "ja", "ka", "ko", "nb", "nl", "pl", "pt-BR", "ro", "ru", "sr",
        "sv", "tr", "uk", "vi", "zh-CN", "zh-TW",
    ];
    assert_eq!(LANGUAGES.len(), TARGETS.len() + 1);
    assert_eq!(LANGUAGES[0].code, "en");
    for code in TARGETS {
        assert_eq!(LANGUAGES.iter().filter(|l| l.code == code).count(), 1, "{code}");
        let lang = Lang::from_code(code).unwrap_or_else(|| panic!("{code} registered"));
        assert!(lang.complete_menus(), "{code}");
        assert!(!lang.0.source.is_empty(), "{code} has a catalog");
        assert_eq!(Lang::from_code(&code.to_ascii_uppercase()), Some(lang), "{code} matches regardless of case");
    }
    // Only the scripts the bundled faces can't draw ask for a system font.
    for (code, script) in [
        ("ar", Some(Script::Arabic)),
        ("he", Some(Script::Hebrew)),
        ("ko", Some(Script::Korean)),
        ("ka", Some(Script::Georgian)),
        ("ja", Some(Script::Japanese)),
        ("zh-CN", Some(Script::Chinese)),
        ("zh-TW", Some(Script::TraditionalChinese)),
        ("sr", None),
        ("bg", None),
        ("vi", None),
        ("ru", None),
    ] {
        assert_eq!(Lang::from_code(code).and_then(Lang::script), script, "{code}");
    }
    // Every script is somebody's script.
    for script in Script::ALL {
        assert!(LANGUAGES.iter().any(|l| l.script == Some(script)), "{script:?}");
    }
}

#[test]
fn arabic_plural_rule_works() {
    assert_eq!(plural_arabic(0), 0);
    assert_eq!(plural_arabic(1), 1);
    assert_eq!(plural_arabic(2), 2);
    for n in [3, 4, 10, 103, 110, 203] {
        assert_eq!(plural_arabic(n), 3, "{n}");
    }
    for n in [11, 12, 26, 99, 111, 199, 1011] {
        assert_eq!(plural_arabic(n), 4, "{n}");
    }
    for n in [100, 101, 102, 200, 201, 202, 1000, 1001, 1002] {
        assert_eq!(plural_arabic(n), 5, "{n}");
    }
    for n in [0, 1, 2, 3, 11, 100, u64::MAX] {
        assert!(plural_arabic(n) < 6, "{n}");
    }
    assert_eq!(trn(Lang::AR, 1, "{n} app", "{n} apps"), "تطبيق واحد");
    assert_eq!(trn(Lang::AR, 2, "{n} app", "{n} apps"), "تطبيقان");
    assert_eq!(trn(Lang::AR, 5, "{n} app", "{n} apps"), "5 تطبيقات");
    assert_eq!(trn(Lang::AR, 11, "{n} app", "{n} apps"), "11 تطبيقًا");
    assert_eq!(trn(Lang::AR, 100, "{n} app", "{n} apps"), "100 تطبيق");
    // A key the Arabic catalog doesn't carry falls back to the English forms.
    assert_eq!(trn(Lang::AR, 3, "{n} unknown item", "{n} unknown items"), "3 unknown items");
}

#[test]
fn hebrew_plural_rule_works() {
    assert_eq!(plural_hebrew(1), 0);
    assert_eq!(plural_hebrew(2), 1);
    for n in [0, 3, 10, 11, 21, 22, 100, u64::MAX] {
        assert_eq!(plural_hebrew(n), 2, "{n}");
    }
    assert_eq!(trn(Lang::HE, 1, "{n} app", "{n} apps"), "1 אפליקציה");
    assert_eq!(trn(Lang::HE, 3, "{n} app", "{n} apps"), "3 אפליקציות");
}

#[test]
fn romanian_plural_rule_works() {
    assert_eq!(plural_romanian(1), 0);
    for n in [0, 2, 3, 19, 102, 119, 1002] {
        assert_eq!(plural_romanian(n), 1, "{n}");
    }
    // 101 ends in 01, which is not in 2–19: "101 aplicații" takes the plain plural like 100 does.
    for n in [20, 21, 99, 100, 101, 120, 200, 1000, 1001, 1020] {
        assert_eq!(plural_romanian(n), 2, "{n}");
    }
    assert_eq!(trn(Lang::RO, 1, "{n} app", "{n} apps"), "1 aplicație");
    assert_eq!(trn(Lang::RO, 3, "{n} app", "{n} apps"), "3 aplicații");
    assert_eq!(trn(Lang::RO, 20, "{n} app", "{n} apps"), "20 de aplicații");
}

/// Bosnian and Serbian count like Russian: 1 (not 11) is one, 2–4 (not 12–14) few, the rest other.
#[test]
fn bosnian_and_serbian_plural_rules_work() {
    for lang in [Lang::BS, Lang::SR] {
        assert_eq!((lang.0.plural)(1), 0);
        assert_eq!((lang.0.plural)(21), 0);
        assert_eq!((lang.0.plural)(3), 1);
        assert_eq!((lang.0.plural)(22), 1);
        for n in [0, 5, 11, 12, 14, 25, 100] {
            assert_eq!((lang.0.plural)(n), 2, "{} {n}", lang.code());
        }
    }
    assert_eq!(trn(Lang::BS, 3, "{n} app", "{n} apps"), "3 aplikacije");
    assert_eq!(trn(Lang::SR, 3, "{n} app", "{n} apps"), "3 апликације");
    assert_eq!(trn(Lang::SR, 5, "{n} min ago", "{n} min ago"), "пре 5 минута");
}

/// The languages whose nouns take two forms (one, other) and the ones with a single form.
#[test]
fn simple_plural_rules_work() {
    for lang in [Lang::BG, Lang::DA, Lang::FI, Lang::IT, Lang::NB, Lang::NL, Lang::SV, Lang::TR] {
        assert_eq!(lang.0.plural_forms, 2, "{}", lang.code());
        assert_eq!((lang.0.plural)(1), 0, "{}", lang.code());
        for n in [0, 2, 5, 21, 100] {
            assert_eq!((lang.0.plural)(n), 1, "{} {n}", lang.code());
        }
    }
    for lang in [Lang::ID, Lang::KO, Lang::VI] {
        assert_eq!(lang.0.plural_forms, 1, "{}", lang.code());
        for n in [0, 1, 2, 21, 100] {
            assert_eq!((lang.0.plural)(n), 0, "{} {n}", lang.code());
        }
    }
    assert_eq!(trn(Lang::KO, 2, "{n} unknown item", "{n} unknown items"), "2 unknown items");
    assert_eq!(trn(Lang::IT, 1, "{n} unknown item", "{n} unknown items"), "1 unknown item");
}

#[test]
fn locale_tags_of_the_newer_languages_resolve() {
    for (lang, tags) in [
        (Lang::AR, &["ar", "ar-SA", "ar_EG.UTF-8", "ar-AE", "AR_ma"][..]),
        (Lang::BG, &["bg", "bg-BG", "bg_BG.UTF-8"]),
        (Lang::BS, &["bs", "bs-BA", "bs_BA.UTF-8", "bs-Latn-BA", "bs-Cyrl-BA"]),
        (Lang::DA, &["da", "da-DK", "da_DK.UTF-8"]),
        (Lang::FI, &["fi", "fi-FI", "fi_FI.UTF-8"]),
        (Lang::HE, &["he", "he-IL", "he_IL.UTF-8", "iw", "iw-IL", "IW_il"]),
        (Lang::ID, &["id", "id-ID", "id_ID.UTF-8", "in", "in-ID", "IN_id"]),
        (Lang::IT, &["it", "it-IT", "it_IT.UTF-8", "it-CH"]),
        (Lang::KO, &["ko", "ko-KR", "ko_KR.UTF-8", "KO_kr"]),
        (Lang::NB, &["nb", "nb-NO", "nb_NO.UTF-8", "no", "no-NO", "no_NO.UTF-8", "nn", "nn-NO", "nn_NO.UTF-8", "NO_no"]),
        (Lang::NL, &["nl", "nl-NL", "nl_NL.UTF-8", "nl-BE"]),
        (Lang::RO, &["ro", "ro-RO", "ro_RO.UTF-8", "ro-MD"]),
        // Only the Cyrillic Serbian is translated, so any script of `sr` lands on it.
        (Lang::SR, &["sr", "sr-RS", "sr_RS.UTF-8", "sr-Cyrl", "sr-Cyrl-RS", "sr-Latn", "sr-Latn-RS", "sr_RS@latin"]),
        (Lang::SV, &["sv", "sv-SE", "sv_SE.UTF-8", "sv-FI"]),
        (Lang::TR, &["tr", "tr-TR", "tr_TR.UTF-8"]),
        (Lang::VI, &["vi", "vi-VN", "vi_VN.UTF-8"]),
    ] {
        for tag in tags {
            assert_eq!(lang_from_tag(tag), Some(lang), "{tag}");
        }
    }
    assert_eq!(super::detect::first_supported(["xx-XX", "nb-NO", "en-US"]), Some(Lang::NB));
    assert_eq!(super::detect::first_supported(["xx-XX", "iw-IL", "en-US"]), Some(Lang::HE));
    assert_eq!(super::detect::first_supported(["fil-PH", "id-ID", "en-US"]), Some(Lang::ID));
    // Close relatives that have no catalog stay unsupported rather than landing on a neighbour.
    for tag in ["hr", "hr-HR", "sl", "mk", "fa", "ur", "th", "ms", "is", "ca", "el"] {
        assert_eq!(lang_from_tag(tag), None, "{tag}");
    }
}

/// Counts, dates and messages in a few of the newer languages, from their catalogs.
#[test]
fn newer_languages_translate_counts_and_messages() {
    assert_eq!(trn(Lang::NL, 1, "{n} app", "{n} apps"), "1 app");
    assert_eq!(trn(Lang::IT, 1, "{n} app", "{n} apps"), "1 app");
    for lang in [
        Lang::AR,
        Lang::BG,
        Lang::BS,
        Lang::DA,
        Lang::FI,
        Lang::HE,
        Lang::ID,
        Lang::IT,
        Lang::KO,
        Lang::NB,
        Lang::NL,
        Lang::RO,
        Lang::SR,
        Lang::SV,
        Lang::TR,
        Lang::VI,
    ] {
        for n in [0, 1, 2, 5, 11, 21, 100] {
            // "apps" is the same word in several of these languages, so ask for a count that isn't.
            let counted = trn(lang, n, "{n} app", "{n} apps");
            assert!(counted.contains(&n.to_string()) || n == 1 || n == 2, "{}: {counted}", lang.code());
            let ago = trn(lang, n, "{n} day ago", "{n} days ago");
            assert_ne!(ago, format!("{n} days ago"), "{}: not translated", lang.code());
            assert_ne!(ago, format!("{n} day ago"), "{}: not translated", lang.code());
        }
        let updated = message(lang, "Lienzo updated to 0.5.0");
        assert_ne!(updated, "Lienzo updated to 0.5.0", "{}", lang.code());
        assert!(updated.contains("Lienzo") && updated.contains("0.5.0"), "{}: {updated}", lang.code());
        assert_eq!(tr(lang, "Untranslated diagnostic"), "Untranslated diagnostic", "{}", lang.code());
    }
}

/// The characters a catalog's own translations use outside ASCII, within `keep`.
fn catalog_text(lang: Lang, keep: impl Fn(char) -> bool) -> String {
    lang.0.source.lines().filter_map(|line| line.split('\t').nth(2)).flat_map(str::chars).filter(|c| keep(*c)).collect()
}

/// With a system font for Arabic, Hebrew or Korean installed, every UI family can draw the whole
/// catalog. Machines without one (the web, minimal Linux installs) skip the language.
#[test]
fn system_fonts_cover_arabic_hebrew_and_korean_in_every_ui_family() {
    use egui::{FontFamily, FontId};
    let ranges: [(Lang, &[(char, char)]); 3] = [
        (Lang::AR, &[('\u{0600}', '\u{06ff}'), ('\u{0750}', '\u{077f}'), ('\u{fb50}', '\u{fdff}'), ('\u{fe70}', '\u{feff}')]),
        (Lang::HE, &[('\u{0590}', '\u{05ff}')]),
        (Lang::KO, &[('\u{1100}', '\u{11ff}'), ('\u{3130}', '\u{318f}'), ('\u{ac00}', '\u{d7af}')]),
    ];
    for (lang, ranges) in ranges {
        if !crate::theme::cjk_font_available(lang) {
            continue;
        }
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, Some(lang));
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let text = catalog_text(lang, |c| ranges.iter().any(|(from, to)| (*from..=*to).contains(&c)));
        assert!(text.chars().count() > 500, "{}: {}", lang.code(), text.chars().count());
        for family in [FontFamily::Proportional, FontFamily::Monospace, crate::theme::medium(), crate::theme::semibold(), crate::theme::display()] {
            ctx.fonts_mut(|fonts| {
                assert!(fonts.has_glyphs(&FontId::new(14.0, family.clone()), &text), "{}: missing glyph in {family:?}", lang.code());
            });
        }
    }
}

/// Vietnamese and Serbian (Cyrillic), among the other Latin and Cyrillic languages, need no system
/// font: the bundled faces draw every character of their catalogs in each family that carries
/// interface text. Fails if a language is registered that the bundle can't draw.
#[test]
fn bundled_fonts_draw_the_latin_and_cyrillic_catalogs() {
    use egui::{FontFamily, FontId};
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx, None);
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
    let mut checked = 0;
    for lang in Lang::all().filter(|l| !l.needs_cjk_font() && !l.0.source.is_empty()) {
        let text = catalog_text(lang, |c| !c.is_ascii() && c.is_alphabetic());
        for family in [FontFamily::Proportional, crate::theme::medium(), crate::theme::semibold(), crate::theme::display()] {
            ctx.fonts_mut(|fonts| {
                let font_id = FontId::new(14.0, family.clone());
                let missing: String =
                    text.chars().filter(|c| !fonts.has_glyphs(&font_id, &c.to_string())).collect::<BTreeSet<_>>().into_iter().collect();
                assert!(missing.is_empty(), "{}: no glyph for {missing:?} in {family:?}", lang.code());
            });
        }
        checked += 1;
    }
    assert!(checked >= 22, "only {checked} languages checked");
    // Vietnamese stacks several diacritics on one letter; make sure those are really in the text.
    let vi = catalog_text(Lang::VI, |c| !c.is_ascii());
    for c in ['ế', 'ệ', 'ơ', 'ư', 'ạ', 'ả', 'ờ', 'đ'] {
        assert!(vi.contains(c), "vi.tsv never uses {c}");
    }
}

#[test]
fn language_labels_come_from_the_registry() {
    use crate::settings::Settings;
    for lang in Lang::all().filter(|l| !l.needs_cjk_font()) {
        assert_eq!(Settings::language_label(lang.code(), None), lang.name());
    }
    // A CJK language is named in English, and its own name is added only while its face is the one
    // in the font stack: no other face draws it.
    assert_eq!(Settings::language_label(Lang::ZH_CN.code(), None), "Simplified Chinese");
    assert_eq!(Settings::language_label(Lang::ZH_CN.code(), Some(Lang::ZH_CN)), "Simplified Chinese (简体中文)");
    assert_eq!(Settings::language_label(Lang::ZH_TW.code(), None), "Traditional Chinese (Taiwan)");
    assert_eq!(Settings::language_label(Lang::ZH_TW.code(), Some(Lang::ZH_TW)), "Traditional Chinese (Taiwan) (繁體中文)");
    assert_eq!(Settings::language_label(Lang::JA.code(), Some(Lang::ZH_CN)), "Japanese");
    assert_eq!(Settings::language_label(Lang::JA.code(), Some(Lang::JA)), "Japanese (日本語)");
    assert_eq!(Settings::language_label(Lang::KA.code(), None), "Georgian");
    assert_eq!(Settings::language_label(Lang::KA.code(), Some(Lang::KA)), "Georgian (ქართული)");
    // Arabic, Hebrew and Korean follow the same rule as Georgian: named in English until their face
    // is the one in the font stack.
    for (lang, english, own) in [(Lang::AR, "Arabic", "العربية"), (Lang::HE, "Hebrew", "עברית"), (Lang::KO, "Korean", "한국어")] {
        assert_eq!(Settings::language_label(lang.code(), None), english);
        assert_eq!(Settings::language_label(lang.code(), Some(Lang::KA)), english);
        assert_eq!(Settings::language_label(lang.code(), Some(lang)), format!("{english} ({own})"));
    }
    // Serbian is Cyrillic and Vietnamese Latin: both are drawn by the bundled faces, by their own name.
    assert_eq!(Settings::language_label(Lang::SR.code(), None), "Српски");
    assert_eq!(Settings::language_label(Lang::VI.code(), None), "Tiếng Việt");
    assert_eq!(Settings::language_label(Settings::LANGUAGE_AUTO, None), "Auto");
    assert_eq!(Settings::language_label("xx", None), "Auto");
}

// The parser.

#[test]
fn parse_rows_of_every_kind() {
    let cat = Catalog::parse(
        "# comment\n\thello\tworld\nmenu\tOpen\tОткрыть\n@id\tfile.open\tОткрыть файл\n@plural\t{n} file|{n} files\t{n} файл|{n} файла|{n} файлов\n\
         @plural\t{n} app|{n} apps\t{n} 个应用\nbroken row\n",
    );
    assert_eq!(cat.plain("hello"), Some("world"));
    assert_eq!(cat.contextual("menu", "Open"), Some("Открыть"));
    assert_eq!(cat.id("file.open"), Some("Открыть файл"));
    assert_eq!(cat.plural("{n} file|{n} files", 0), Some("{n} файл"));
    assert_eq!(cat.plural("{n} file|{n} files", 2), Some("{n} файлов"));
    // One form serves every count.
    assert_eq!(cat.plural("{n} app|{n} apps", 1), Some("{n} 个应用"));
}

#[test]
fn unescape_works() {
    assert_eq!(unescape("hello\\tworld"), "hello\tworld");
    assert_eq!(unescape("line1\\nline2"), "line1\nline2");
    assert_eq!(unescape("backslash\\\\here"), "backslash\\here");
}

/// Real messages from the install layer, one per template added for them: each must be translated
/// in every complete catalog, and an unknown one still gets a translated sentence around it.
#[test]
fn install_layer_errors_are_translated_in_every_catalog() {
    let samples = [
        ("GitHub's request limit was reached. Try again later.", "GitHub's request limit was reached"),
        ("GitHub refused the request (HTTP 403)", "403"),
        ("couldn't reach GitHub (io: connection refused)", "io: connection refused"),
        ("the download doesn't match its published checksum, so it wasn't installed", ""),
        ("Lienzo isn't installed", "Lienzo"),
        ("the app inside isn't version 0.6.0, so it wasn't installed", "0.6.0"),
        ("the system installer stopped with error 100", "100"),
        ("the system installer stopped with error 127 (usually refused permission or no polkit authentication agent)", "127"),
        ("Flatpak couldn't update Lienzo: no remote", "no remote"),
        ("Cannot update Lienzo to 0.5.0: installed version 0.6.0 is newer", "0.6.0"),
        ("couldn't create /tmp/x (disk full)", "disk full"),
    ];
    for lang in Lang::all().filter(|l| l.complete_menus()) {
        for (english, keeps) in samples {
            let translated = message(lang, english);
            assert_ne!(translated, english, "{}: {english}", lang.code());
            assert!(translated.contains(keeps) || keeps.len() > 12, "{}: {translated}", lang.code());
        }
        let wrapped = tr(lang, "Something went wrong: {detail}");
        assert!(super::has(lang, "Something went wrong: {detail}"), "{}", lang.code());
        assert_ne!(wrapped, "Something went wrong: {detail}", "{}", lang.code());
    }
}

#[test]
fn message_templates_match_real_messages() {
    let cat = Catalog::parse(
        "@msg\tDownload cancelled\tСкачивание отменено\n\
         @msg\tCouldn't open {name}: {e}\tНе удалось открыть {name}: {e}\n\
         @msg\t{name} updated to {version}\t{name} обновлено до {version}\n\
         @msg\t{name} updated to {version} (no checksum)\t{name} обновлено до {version} (без суммы)\n\
         @msg\t{a}{b}\tnever\n",
    );
    assert_eq!(cat.message("Download cancelled").as_deref(), Some("Скачивание отменено"));
    assert_eq!(cat.message("Couldn't open Lienzo: no such file: x").as_deref(), Some("Не удалось открыть Lienzo: no such file: x"));
    assert_eq!(cat.message("Lienzo updated to 0.5.0").as_deref(), Some("Lienzo обновлено до 0.5.0"));
    // The template that spells out more of the message wins.
    assert_eq!(cat.message("Lienzo updated to 0.5.0 (no checksum)").as_deref(), Some("Lienzo обновлено до 0.5.0 (без суммы)"));
    // Placeholders never match nothing, and unknown messages aren't touched.
    assert_eq!(cat.message("Couldn't open : x"), None);
    assert_eq!(cat.message("Something else"), None);
    assert_eq!(message(Lang::EN, "Something else"), "Something else");
}

#[test]
fn complete_catalogs_translate_package_formats() {
    use nodalia_launcher_core::PackageKind;
    let kinds = [
        PackageKind::Msi,
        PackageKind::PortableZip,
        PackageKind::Dmg,
        PackageKind::Deb,
        PackageKind::Rpm,
        PackageKind::ArchPkg,
        PackageKind::Flatpak,
        PackageKind::TarGz,
    ];
    for lang in Lang::all().filter(|l| l.complete_menus()) {
        for kind in kinds {
            assert!(super::has(lang, kind.label()), "{}: {}", lang.code(), kind.label());
        }
    }
}

#[test]
fn picker_lists_english_first_then_names_alphabetically() {
    let order = Lang::for_picker();
    assert_eq!(order.first().map(|l| l.code()), Some("en"));
    assert_eq!(order.len(), Lang::all().count());
    let keys: Vec<String> = order[1..].iter().map(|l| name_sort_key(l.name())).collect();
    assert!(keys.windows(2).all(|w| w[0] <= w[1]), "{keys:?}");
    let pos = |code: &str| order.iter().position(|l| l.code() == code).unwrap_or_else(|| panic!("{code} registered"));
    assert!(pos("cs") < pos("de"), "Čeština sorts under C, not after Z");
    assert!(pos("fr") < pos("hu"), "Magyar sorts under M, not under its code");
    assert!(pos("pt-BR") < pos("ru"), "Latin names come before Cyrillic");
    assert!(pos("ru") < pos("ja"), "Cyrillic names come before CJK");
    assert_eq!(name_sort_key("Čeština"), "cestina");
    // The new Latin names fold their accents and sit among the others, not after the other scripts.
    assert_eq!(name_sort_key("Tiếng Việt"), "tieng viet");
    assert_eq!(name_sort_key("Türkçe"), "turkce");
    assert_eq!(name_sort_key("Română"), "romana");
    assert_eq!(name_sort_key("Norsk bokmål"), "norsk bokmal");
    assert!(pos("id") < pos("bs"), "Bahasa Indonesia and Bosanski both sort under B");
    assert!(pos("bs") < pos("cs") && pos("cs") < pos("da") && pos("da") < pos("de"), "Bosanski, Čeština, Dansk, Deutsch");
    assert!(pos("nl") < pos("nb") && pos("nb") < pos("pl"), "Nederlands, Norsk, Polski by folded name");
    assert!(pos("vi") < pos("tr") && pos("tr") < pos("bg"), "Tiếng Việt and Türkçe are Latin, Български is Cyrillic");
    assert!(pos("sr") < pos("he"), "Cyrillic names come before Hebrew");
    assert!(pos("he") < pos("ar"), "Hebrew names come before Arabic");
    assert!(pos("ar") < pos("ka"), "Arabic names come before Georgian");
    assert!(pos("ka") < pos("ja"), "Georgian names come before CJK");
    assert!(pos("ja") < pos("ko"), "Japanese before Korean, by code point");
    assert!(pos("zh-TW") < pos("ko"), "Hangul names come last");
}

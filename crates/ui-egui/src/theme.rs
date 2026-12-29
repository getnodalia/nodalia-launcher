//! Colours, type and shapes in the Nodalia Design Language (NDL): rounded surfaces, hairline rules,
//! Arco display and body text. The colours are `nodalia-theme`'s palettes; widgets read
//! [`Tokens::get`] and nothing hard-codes a colour.

use std::sync::Arc;

use egui::epaint::text::VariationCoords;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke, TextStyle};
use nodalia_theme::for_egui::{self, Appearance};
use nodalia_theme::{Accent, Mode, Palette, Rgba};
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    /// Follow the system's light or dark setting.
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    /// The English key translated at draw time into the current UI language
    /// (the shell sets it per frame via `i18n::set_current`). Same-crate lookup,
    /// pure and wasm-safe; no new dependency. Call sites stay unchanged.
    pub fn label(self) -> &'static str {
        match self {
            Self::System => crate::i18n::t("Match system"),
            Self::Dark => crate::i18n::t("Dark"),
            Self::Light => crate::i18n::t("Light"),
        }
    }
}

/// Colour tokens for one appearance, taken from NDL's palette for that mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    /// The window behind everything.
    pub bg: Color32,
    /// Cards, panels and dialogs: the surface above the window.
    pub panel: Color32,
    /// Badges, wells and row hovers.
    pub sunken: Color32,
    /// Body text.
    pub ink: Color32,
    /// Headings.
    pub ink_strong: Color32,
    /// Secondary text.
    pub muted: Color32,
    /// Captions and tertiary text.
    pub faint: Color32,
    /// Hairlines.
    pub line: Color32,
    /// Stronger rules: a dialog's edge, a progress track.
    pub line_strong: Color32,
    /// A quiet button at rest: a fill a shade off whatever it sits on, never an outline.
    pub control: Color32,
    /// The same button under the pointer.
    pub control_hover: Color32,
    /// The Nodalia accent, for surfaces.
    pub accent: Color32,
    /// The Nodalia accent, for text and icons.
    pub accent_ink: Color32,
    /// Text on the accent.
    pub on_accent: Color32,
    /// A light wash of the accent: selections and quiet highlights.
    pub accent_wash: Color32,
    /// Primary buttons and hover inversion.
    pub invert_bg: Color32,
    pub invert_fg: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

/// `a` moved `eighths` eighths of the way to `b`. The light palette's subtle border is the same
/// colour as its window, so a hairline drawn with it would be invisible: lines there start part way
/// to the default border instead.
const fn mix(a: Rgba, b: Rgba, eighths: u16) -> Rgba {
    Rgba { r: blend(a.r, b.r, eighths), g: blend(a.g, b.g, eighths), b: blend(a.b, b.b, eighths), a: 255 }
}

const fn blend(x: u8, y: u8, eighths: u16) -> u8 {
    ((x as u16 * (8 - eighths) + y as u16 * eighths) / 8) as u8
}

const fn paint(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied_const(c.r, c.g, c.b, c.a)
}

impl Tokens {
    const fn from_palette(dark: bool, p: &Palette) -> Self {
        Self {
            dark,
            bg: paint(p.surface_window),
            panel: paint(p.surface_panel),
            sunken: paint(p.surface_sunken),
            ink: paint(p.text_primary),
            ink_strong: paint(p.text_primary),
            muted: paint(p.text_secondary),
            faint: paint(p.text_tertiary),
            line: if dark { paint(p.border_subtle) } else { paint(mix(p.border_subtle, p.border_default, 3)) },
            line_strong: paint(p.border_default),
            control: paint(p.control_bg),
            // The light palette's hover step is the window's own colour, where a button on the window
            // would vanish; its pressed step is a shade darker than every surface.
            control_hover: if dark { paint(p.control_bg_hover) } else { paint(p.control_bg_pressed) },
            accent: paint(p.accent_default),
            accent_ink: paint(p.accent_text),
            on_accent: paint(p.text_on_accent),
            accent_wash: paint(p.accent_subtle),
            invert_bg: paint(p.surface_inverse),
            invert_fg: paint(p.text_inverse),
            good: paint(p.status_success_fg),
            warn: paint(p.status_warning_fg),
            bad: paint(p.status_danger_fg),
        }
    }

    pub const DARK: Self = Self::from_palette(true, &nodalia_theme::DARK);
    pub const LIGHT: Self = Self::from_palette(false, &nodalia_theme::LIGHT);

    pub fn get(ctx: &egui::Context) -> Self {
        if ctx.theme() == egui::Theme::Dark { Self::DARK } else { Self::LIGHT }
    }

    /// A lighter canvas in daylight keeps the panels distinct without a heavy grey backdrop.
    pub fn canvas(&self) -> Color32 {
        if self.dark { self.bg } else { self.bg.lerp_to_gamma(self.panel, 0.54) }
    }

    pub fn hairline(&self) -> Stroke {
        Stroke::new(1.0, self.line)
    }

    /// An app's text colour (`--app-ink`): readable on this appearance's background.
    pub fn app_ink(&self, app: &nodalia_launcher_core::SuiteApp) -> Color32 {
        rgb(if self.dark { app.ink_dark } else { app.ink_light })
    }
}

/// Mixes `c` into the background at `alpha` (0–1): tinted washes.
pub fn tint(c: Color32, alpha: f32) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The dim over the page behind a drawer; `amount` runs from 0 (none) to 1.
pub fn scrim(t: &Tokens, amount: f32) -> Color32 {
    let alpha = if t.dark { 170.0 } else { 105.0 } * amount.clamp(0.0, 1.0);
    Color32::from_black_alpha(alpha.round() as u8)
}

/// Behind an enlarged picture: near-black in both appearances, as pictures are judged on black.
pub fn backdrop() -> Color32 {
    Color32::from_black_alpha(232)
}

/// A frame standing in for a picture, over [`backdrop`].
pub fn backdrop_panel() -> Color32 {
    Color32::from_white_alpha(14)
}

/// Ink on [`backdrop`], at `alpha` out of 255.
pub fn backdrop_ink(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

/// Applies both appearances (egui switches between them with the theme preference).
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    for (theme, mode) in [(egui::Theme::Dark, Mode::Dark), (egui::Theme::Light, Mode::Light)] {
        let mut style = for_egui::style(&Appearance { mode, accent: Accent::Nodalia, ..Appearance::default() });
        style.visuals.override_text_color = None;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.icon_spacing = 10.0;
        style.spacing.button_padding = egui::vec2(14.0, 6.0);
        style.spacing.interact_size.y = CONTROL_H;
        style.spacing.window_margin = egui::Margin::same(4);
        // Keep egui's default delay so scanning many controls does not flash tips.
        style.interaction.tooltip_delay = 0.5;
        // NDL buttons and fields carry no outline: a fill a shade off the surface instead.
        let t = if theme == egui::Theme::Dark { Tokens::DARK } else { Tokens::LIGHT };
        let w = &mut style.visuals.widgets;
        for (state, fill) in
            [(&mut w.inactive, t.control), (&mut w.hovered, t.control_hover), (&mut w.active, t.control_hover), (&mut w.open, t.control_hover)]
        {
            state.bg_stroke = Stroke::NONE;
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
        }
        style.visuals.extreme_bg_color = t.control;
        style.text_styles = [
            (TextStyle::Heading, FontId::new(24.0, display())),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(13.5, medium())),
            (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
        ]
        .into();
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
        ThemeChoice::Light => egui::ThemePreference::Light,
    });
}

/// The shadow under menus, dialogs and toasts (NDL's overlay elevation).
pub fn shadow(t: &Tokens) -> egui::epaint::Shadow {
    let p = if t.dark { &nodalia_theme::DARK } else { &nodalia_theme::LIGHT };
    let s = p.elevation_overlay;
    egui::epaint::Shadow { offset: [s.offset_x as i8, s.offset_y as i8], blur: s.blur as u8, spread: s.spread as u8, color: for_egui::color(s.color) }
}

/// Height of buttons, inputs and filter cells.
pub const CONTROL_H: f32 = 34.0;

/// Captions: 11 px Inter 500.
pub const CAPTION_SIZE: f32 = 11.0;
/// Button text.
pub const BUTTON_SIZE: f32 = 13.0;

// ---- shapes ------------------------------------------------------------------------------------
/// Inputs, filter cells, thumbnails: NDL's control radius.
pub const R_CONTROL: CornerRadius = CornerRadius::same(10);
/// A box inside a page or dialog: a group of settings, a feature, a picture.
pub const R_BOX: CornerRadius = CornerRadius::same(12);
/// Cards, dialogs and panels: NDL's panel radius.
pub const R_PANEL: CornerRadius = CornerRadius::same(16);
/// A card's header: the panel's radius at the top and square below.
pub const R_PANEL_TOP: CornerRadius = CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 };
/// How far a card's top is kept below the window's top where macOS draws its traffic lights over the content.
pub const MAC_TOP_INSET: f32 = 44.0;
/// Buttons, badges and chips are pills.
pub const R_PILL: CornerRadius = CornerRadius::same(255);
/// Small inline marks: pins, keys, bars.
pub const R_SMALL: CornerRadius = CornerRadius::same(4);

// ---- layout ------------------------------------------------------------------------------------
// The app page and the large dialogs (Settings, release notes) share these, so they read as one
// family; the toolbar and the footer use the same steps.

/// Padding inside the app page and the dialogs, round their headers, bodies and footers.
pub const PAD: f32 = 24.0;
/// The gap between the two columns of a page or dialog.
pub const COLUMN_GAP: f32 = 32.0;
/// Padding inside a box: a group of settings, a feature, a release fact.
pub const BOX_MARGIN: egui::Margin = egui::Margin::symmetric(14, 12);
/// Space beside the heading for refresh, sort, search and view, including their gaps.
pub const TOOLBAR_COMPACT_BELOW: f32 = 552.0;
/// From this width the large dialogs read in two columns.
pub const DIALOG_COLUMNS_FROM: f32 = 760.0;
/// From this width the app page reads in two columns (its pictures need the room).
pub const PAGE_COLUMNS_FROM: f32 = 760.0;
/// Title sizes, largest first: an app page's name, a large dialog's title, a small prompt's title.
pub const PAGE_TITLE: f32 = 32.0;
pub const SHEET_TITLE: f32 = 26.0;
pub const DIALOG_TITLE: f32 = 22.0;
/// A row of icon links: the room round each logo, and the gap between their targets.
pub const ICON_LINK_PAD: f32 = 6.0;
pub const ICON_LINK_GAP: f32 = 2.0;

/// Arco 500 with Inter 500 as fallback.
pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

/// Arco 600 with Inter 600 as fallback.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Arco Bold for titles and app names, with Sora as fallback.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

/// A font registered under `name`: its file, its variation coordinates and its family.
type Face<'a> = (&'a str, &'static [u8], &'a [([u8; 4], f32)], FontFamily);

/// Registers Inter and Sora, each at the weights it is used at.
/// `cjk`: the CJK language to draw, whose system font is added behind everything else, or `None`
/// for a language that needs no CJK font.
pub fn install_fonts(ctx: &egui::Context, cjk: Option<Lang>) {
    ctx.set_fonts(font_definitions(cjk));
}

/// The font stack both the native and the web app use.
///
/// It starts from egui's `default_fonts` and enables `monochrome_emoji_fonts` at the workspace
/// level, so arbitrary release-note text keeps the monochrome emoji coverage on every target, web
/// included. The fixed gear and refresh controls stay painter-drawn [`crate::widgets::Glyph`]s
/// rather than font glyphs. The one optional extra is a system CJK face, added only when the
/// desktop selected a CJK language; neither a CJK face nor a system-font provider is bundled.
fn font_definitions(cjk: Option<Lang>) -> FontDefinitions {
    const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Variable.ttf");
    const SORA: &[u8] = include_bytes!("../../../assets/fonts/Sora-Variable.ttf");
    let mut fonts = FontDefinitions::default();
    // egui's own Latin faces and the small monochrome icon face stay behind ours.
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let faces: [Face<'_>; 4] = [
        ("Inter", INTER, &[(*b"wght", 400.0), (*b"opsz", 14.0)], FontFamily::Proportional),
        ("Inter-Medium", INTER, &[(*b"wght", 500.0), (*b"opsz", 14.0)], medium()),
        ("Inter-SemiBold", INTER, &[(*b"wght", 600.0), (*b"opsz", 14.0)], semibold()),
        ("Sora-Display", SORA, &[(*b"wght", 600.0)], display()),
    ];
    for (name, bytes, coords, family) in faces {
        // No subpixel binning: these fonts carry no hinting instructions, so a glyph drawn at a
        // fractional x smears each stem across two pixels, leaving small text blurry at 100 %.
        let tweak = FontTweak { coords: VariationCoords::new(coords.iter().copied()), subpixel_binning: Some(false), ..Default::default() };
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes).tweak(tweak)));
        let mut stack = vec![name.to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts.families.insert(family, stack);
    }
    // Sora, the heading face, lacks the Vietnamese letters with stacked diacritics (ạ ế ệ ử …);
    // Inter at the same weight draws them, ahead of egui's fallbacks.
    if let Some(stack) = fonts.families.get_mut(&display()) {
        stack.insert(1, "Inter-SemiBold".to_owned());
    }
    // The CJK face, behind everything else, from the system: only when asked for, as the font is
    // large.
    if let Some(lang) = cjk
        && let Some(font) = cjk_font(lang)
    {
        fonts.font_data.insert("CJK".to_owned(), font);
        for stack in fonts.families.values_mut() {
            stack.push("CJK".to_owned());
        }
    }
    nodalia_arco::install!(egui, fonts, UI);
    fonts
}

/// The system's font for a CJK language, read once per language (tens of MB). Desktop only: the
/// web build has none, so CJK text can't be drawn there.
pub fn cjk_font(lang: Lang) -> Option<Arc<FontData>> {
    #[cfg(test)]
    {
        let overridden = CJK_FONT_OVERRIDE.with(|slot| slot.borrow().as_ref().and_then(|overrides| overrides.get(lang.code()).cloned()));
        if let Some(font) = overridden {
            return font;
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        CJK_FONTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(lang.code()).or_insert_with(|| load_cjk(lang)).clone()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = lang;
        None
    }
}

/// Loads the system font for the CJK language `lang`: the face for its script, or `None` where the
/// system has none. Nothing falls back to another script's face — a face for a different script
/// leaves its characters as tofu — so a language without its font stays in English, like any other.
#[cfg(not(target_arch = "wasm32"))]
fn load_cjk(lang: Lang) -> Option<Arc<FontData>> {
    crate::cjk_font::load(lang.script()?).map(Arc::new)
}

/// The system fonts looked for so far, by language code.
#[cfg(not(target_arch = "wasm32"))]
static CJK_FONTS: std::sync::Mutex<std::collections::BTreeMap<&str, Option<Arc<FontData>>>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
type CjkFontOverrides = std::collections::BTreeMap<&'static str, Option<Arc<FontData>>>;

// Test-only per-thread answer for cjk_font, scoped by CjkFontOverride.
#[cfg(test)]
thread_local! {
    static CJK_FONT_OVERRIDE: std::cell::RefCell<Option<CjkFontOverrides>> =
        const { std::cell::RefCell::new(None) };
}

/// Scopes a test-only answer for [`cjk_font`], restoring the previous answer on drop.
#[cfg(test)]
pub(crate) struct CjkFontOverride {
    previous: Option<CjkFontOverrides>,
}

#[cfg(test)]
impl CjkFontOverride {
    /// The system has a face for `lang`: a real bundled face with no CJK glyphs stands in, so a
    /// test can prove the font gate installed a face without faking CJK coverage or depending on
    /// the machine.
    pub(crate) fn available(lang: Lang) -> Self {
        const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Variable.ttf");
        Self::install(lang, Some(Arc::new(FontData::from_static(INTER))))
    }

    /// The system has no face for `lang`.
    pub(crate) fn unavailable(lang: Lang) -> Self {
        Self::install(lang, None)
    }

    fn install(lang: Lang, font: Option<Arc<FontData>>) -> Self {
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert(lang.code(), font);
        let previous = CJK_FONT_OVERRIDE.with(|slot| slot.borrow_mut().replace(overrides));
        Self { previous }
    }
}

#[cfg(test)]
impl Drop for CjkFontOverride {
    fn drop(&mut self) {
        CJK_FONT_OVERRIDE.with(|slot| *slot.borrow_mut() = self.previous.take());
    }
}

/// Has the system font for `lang` already been loaded? Never loads it.
pub fn cjk_font_loaded(lang: Lang) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        CJK_FONTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(lang.code()).is_some_and(Option::is_some)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = lang;
        false
    }
}

/// Can the CJK language `lang` be drawn? Loads the system font on the first call ([`cjk_font`]).
pub fn cjk_font_available(lang: Lang) -> bool {
    cjk_font(lang).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's bundled font set is deliberate and bounded: Arco, Inter and Sora, egui's Latin
    /// fallbacks, its small monochrome icon face and the two attributed monochrome emoji faces.
    /// The same function is used by the desktop and web builds, so this upper bound holds for both.
    #[test]
    fn production_fonts_are_latin_plus_attributed_monochrome_fallbacks() {
        let fonts = font_definitions(None);
        for expected in ["Inter", "Inter-Medium", "Inter-SemiBold", "Sora-Display"] {
            assert!(fonts.font_data.contains_key(expected), "missing bundled face {expected}: {:?}", fonts.font_data.keys().collect::<Vec<_>>());
        }
        for fallback in ["Ubuntu-Light", "Hack", "egui-icons", "NotoEmoji-Regular", "emoji-icon-font"] {
            assert!(fonts.font_data.contains_key(fallback), "missing egui fallback {fallback}");
        }
        for (family, face) in [
            (egui::FontFamily::Proportional, "Nodalia-UI-Regular"),
            (egui::FontFamily::Monospace, "Nodalia-UI-Mono"),
            (medium(), "Nodalia-UI-Medium"),
            (semibold(), "Nodalia-UI-SemiBold"),
            (display(), "Nodalia-UI-Bold"),
        ] {
            assert!(fonts.font_data.contains_key(face));
            assert!(fonts.families[&family].iter().any(|name| name == nodalia_arco::EMOJI_NAME));
            assert_eq!(fonts.families[&family].first().map(String::as_str), Some(face));
        }
        assert_eq!(fonts.font_data.len(), 9 + 5 + 1, "unexpected extra faces: {:?}", fonts.font_data.keys().collect::<Vec<_>>());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace, medium(), semibold(), display()] {
            let stack = fonts.families.get(&family).unwrap_or_else(|| panic!("family {family:?} missing"));
            assert_eq!(
                stack.last().map(String::as_str),
                Some("emoji-icon-font"),
                "{family:?} must end at the bundled monochrome emoji fallback, without system fonts: {stack:?}"
            );
        }
    }

    /// Arbitrary network text must not depend on a system font: release notes can contain emoji.
    /// This is a strict fixture over representative dynamic text, not just the fixed controls
    /// (whose gear/refresh glyphs are painter-drawn). It also pins the bundled font-data upper
    /// bound, so a stray system face cannot make coverage pass.
    #[test]
    fn bundled_font_stack_covers_representative_dynamic_release_text() {
        use egui::{FontFamily, FontId};
        const DYNAMIC_TEXT: &str = concat!(
            "What's Changed: Faster exports 🚀 and fewer bugs 🐛 — New templates 🎨, ",
            "warnings ⚠ and a celebration 🎉 — Nodalia news: ✨ ✅ ❌ 💡 🔒"
        );
        let fonts = font_definitions(None);
        assert_eq!(
            fonts.font_data.len(),
            9 + 5 + 1,
            "the coverage test is only meaningful for the bundled stack: {:?}",
            fonts.font_data.keys().collect::<Vec<_>>()
        );
        let ctx = egui::Context::default();
        install_fonts(&ctx, None);
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        for family in [FontFamily::Proportional, FontFamily::Monospace, medium(), semibold(), display()] {
            ctx.fonts_mut(|fonts| {
                assert!(
                    fonts.has_glyphs(&FontId::new(14.0, family.clone()), DYNAMIC_TEXT),
                    "{family:?} lacks a glyph in the representative dynamic release-notes fixture"
                );
            });
        }
    }

    /// The tokens are NDL's: a launcher that drifts from the palette stops looking like the apps.
    #[test]
    fn tokens_follow_the_ndl_palette() {
        assert_eq!(Tokens::DARK.bg, paint(nodalia_theme::DARK.surface_window));
        assert_eq!(Tokens::LIGHT.accent, paint(nodalia_theme::LIGHT.accent_default));
        const { assert!(Tokens::DARK.dark && !Tokens::LIGHT.dark) };
    }
}

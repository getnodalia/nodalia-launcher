//! Shared NDL system symbols and bundled application artwork.

use egui::{Color32, ImageSource, Painter, Pos2, Rect, Vec2};
use nodalia_theme::icons;

#[cfg(any(target_os = "linux", test))]
mod nodalix;
#[cfg(target_os = "linux")]
pub(crate) use nodalix::load as load_nodalix_icons;

/// The same pixel-aligned suite drawings as the apps. NDL falls back to its bold glyph
/// for small controls and symbols that have no separate suite drawing.
pub(crate) fn symbol(p: &Painter, centre: Pos2, size: f32, name: &str, ink: Color32, accent: Color32) {
    let rect = Rect::from_center_size(centre, Vec2::splat(size));
    if !p.clip_rect().intersects(rect) {
        return;
    }
    if let Some(icon) = icons::get(name) {
        icons::suite::paint_tool(p, rect, icon, ink, accent);
    } else if let Some(drawing) = icons::suite::get(name) {
        // Some system drawings (notably download) have no legacy outline.
        icons::suite::paint_drawing(p, rect, drawing, ink, accent);
    }
}

/// Retain the pixel-aligned meshes of stationary controls between frames. Each
/// name has one slot per window, so scrolling or changing scale cannot grow it.
/// Replaying through the current painter also applies the current clip rectangle.
pub(crate) fn fixed_symbol(p: &Painter, centre: Pos2, size: f32, name: &'static str, ink: Color32, accent: Color32) {
    use std::sync::Arc;
    #[derive(Clone)]
    struct Cached {
        style: (Pos2, f32, f32, Color32, Color32, bool),
        shapes: Arc<[egui::Shape]>,
    }

    if p.opacity() != 1.0 || !p.is_visible() {
        return symbol(p, centre, size, name, ink, accent);
    }
    let ctx = p.ctx();
    let key = egui::Id::NULL.with(("launcher-symbol", name));
    let style = (centre, size, p.pixels_per_point(), ink, accent, ctx.global_style().visuals.dark_mode);
    if let Some(hit) = ctx.data(|d| d.get_temp::<Cached>(key))
        && hit.style == style
    {
        p.extend(hit.shapes.iter().cloned());
        return;
    }
    let layer = p.layer_id();
    let start = ctx.graphics(|g| g.get(layer).map_or(0, |list| list.next_idx().0));
    symbol(p, centre, size, name, ink, accent);
    let shapes: Arc<[_]> =
        ctx.graphics(|g| g.get(layer).into_iter().flat_map(|list| list.all_entries().skip(start)).map(|item| item.shape.clone()).collect());
    if !shapes.is_empty() {
        ctx.data_mut(|d| d.insert_temp(key, Cached { style, shapes }));
    }
}

/// The 128 px icon of a Nodalia app ([`catalog::app_icon_png`](nodalia_launcher_core::catalog::app_icon_png)).
pub fn app(id: &str) -> Option<ImageSource<'static>> {
    let png = nodalia_launcher_core::catalog::app_icon_png(id)?;
    Some(ImageSource::Bytes { uri: format!("bytes://app-icons/{id}.png").into(), bytes: png.into() })
}

/// A Nodalia app's icon: in colour, or in greys for an app that is not installed. The grey copy is
/// made once per app from the same bundled picture and kept in the context.
pub fn app_image(ctx: &egui::Context, id: &str, in_colour: bool) -> Option<egui::Image<'static>> {
    #[cfg(any(target_os = "linux", test))]
    if let Some(texture) = nodalix::texture(ctx, id, in_colour) {
        return Some(egui::Image::new(&texture));
    }
    if in_colour {
        return app(id).map(egui::Image::new);
    }
    let key = egui::Id::NULL.with(("grey-app-icon", id));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(key)) {
        return Some(egui::Image::new(&texture));
    }
    // Share the NodUI decoder with the colour version. Native decodes off the UI thread
    // and requests a repaint when ready. Reserve the icon slot while that work is pending.
    let ImageSource::Bytes { uri, bytes } = app(id)? else { return None };
    ctx.include_bytes(uri.clone(), bytes);
    let egui::load::ImagePoll::Ready { image } = ctx.try_load_image(&uri, Default::default()).ok()? else { return None };
    let mut grey = image.as_ref().clone();
    desaturate(&mut grey.pixels);
    let texture = ctx.load_texture(format!("grey-app-icon-{id}"), grey, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, texture.clone()));
    Some(egui::Image::new(&texture))
}

/// The pixels are premultiplied. A weighted sum preserves alpha and never exceeds it.
fn desaturate(pixels: &mut [egui::Color32]) {
    for p in pixels {
        let [r, g, b, a] = p.to_array();
        let grey = ((77 * u16::from(r) + 150 * u16::from(g) + 29 * u16::from(b) + 128) >> 8) as u8;
        *p = egui::Color32::from_rgba_premultiplied(grey, grey, grey, a);
    }
}

/// The Nodalia wordmark: the light version for dark backgrounds, the dark one for light ones.
pub fn nodalia_logo(dark_background: bool) -> ImageSource<'static> {
    if dark_background {
        egui::include_image!("../../../assets/brand/nodalia-wordmark-white.svg")
    } else {
        egui::include_image!("../../../assets/brand/nodalia-wordmark-black.svg")
    }
}

/// The Nodalia wordmark's width / height (its SVG view box: 251 × 64).
pub const NODALIA_LOGO_ASPECT: f32 = 251.0 / 64.0;

/// The Nodalia mark on its dark tile: the launcher's own icon.
pub fn nodalia_mark() -> ImageSource<'static> {
    egui::include_image!("../../../assets/brand/nodalia-mark.svg")
}

#[cfg(test)]
mod tests {
    use super::desaturate;

    #[test]
    fn catalog_tiles_have_transparent_margins_and_an_opaque_centre() {
        use nodalia_launcher_core::catalog::{SUITE, app_icon_png};
        for app in &SUITE {
            let png = app_icon_png(app.id).expect("catalog icon");
            let tile = image::load_from_memory_with_format(png, image::ImageFormat::Png).expect("valid PNG").into_rgba8();
            assert_eq!(tile.dimensions(), (128, 128), "{}", app.id);
            for (x, y) in [(0, 0), (0, 127), (127, 0), (127, 127)] {
                assert_eq!(tile.get_pixel(x, y)[3], 0, "{} corner", app.id);
            }
            assert_eq!(tile.get_pixel(64, 64)[3], 255, "{} centre", app.id);
        }
    }

    #[test]
    fn tools_and_navigation_arrows_resolve_in_ndl() {
        for name in ["grid-view", "list-view", "play", "search", "more-horizontal", "chevron-left", "chevron-right", "chevron-up", "chevron-down"] {
            assert!(nodalia_theme::icons::get(name).is_some(), "{name}");
        }
    }

    #[test]
    fn grey_pixels_have_no_colour_and_keep_their_alpha() {
        use egui::Color32;
        let mut px = [
            Color32::from_rgba_unmultiplied(255, 0, 0, 200),
            Color32::from_rgba_unmultiplied(0, 128, 255, 17),
            Color32::from_gray(10),
            Color32::WHITE,
            Color32::TRANSPARENT,
        ];
        desaturate(&mut px);
        for p in px {
            assert!(p[0] == p[1] && p[1] == p[2], "{p:?}");
        }
        assert_eq!(px.map(|p| p.a()), [200, 17, 255, 255, 0]);
        assert_eq!(px[3], Color32::WHITE);
        assert_eq!(px[4], Color32::TRANSPARENT);
        // Pure red is darker than pure white and pure grey stays put.
        assert!(px[0].r() < 200 && px[2].r() == 10);
    }
}

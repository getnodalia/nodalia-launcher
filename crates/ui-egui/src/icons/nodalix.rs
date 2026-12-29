//! Nodalix ships these three apps with desktop-specific artwork. Keep the system
//! theme on the system and use the bundled tile until a valid replacement is ready.

use egui::{ColorImage, Context, Id, TextureHandle, TextureOptions};

const SYSTEM_APPS: [&str; 3] = ["brujula", "buzon", "vinilo"];

fn key(id: &str, colour: bool) -> Id {
    Id::NULL.with(("nodalix-app-icon", id, colour))
}

pub(super) fn texture(ctx: &Context, id: &str, colour: bool) -> Option<TextureHandle> {
    if !SYSTEM_APPS.contains(&id) {
        return None;
    }
    ctx.data(|d| d.get_temp(key(id, colour)))
}

fn cache(ctx: &Context, id: &str, image: ColorImage) {
    let mut grey = image.clone();
    super::desaturate(&mut grey.pixels);
    let colour = ctx.load_texture(format!("nodalix-{id}"), image, TextureOptions::LINEAR);
    let grey = ctx.load_texture(format!("nodalix-grey-{id}"), grey, TextureOptions::LINEAR);
    ctx.data_mut(|d| {
        d.insert_temp(key(id, true), colour);
        d.insert_temp(key(id, false), grey);
    });
}

#[cfg(target_os = "linux")]
pub(crate) fn load(ctx: &Context) {
    use nodalia_launcher_core::SuiteApp;
    use std::{fs, io::Read, path::Path};

    let ctx = ctx.clone();
    let _ = std::thread::Builder::new().name("nodalix-icons".into()).spawn(move || {
        let root = Path::new("/usr/share/icons/Nodalix-Icons/apps/scalable");
        if !root.is_dir() {
            return;
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
        if !desktop.split(':').any(|name| name.eq_ignore_ascii_case("nodalix"))
            && !os.lines().any(|line| matches!(line, "ID=nodalix" | "ID=\"nodalix\""))
        {
            return;
        }

        for id in SYSTEM_APPS {
            let Some(app) = SuiteApp::by_id(id) else { continue };
            let Ok(file) = fs::File::open(root.join(format!("{}.svg", app.bundle))) else { continue };
            const LIMIT: u64 = 512 * 1024;
            let mut svg = Vec::new();
            if file.take(LIMIT + 1).read_to_end(&mut svg).is_err() || svg.len() as u64 > LIMIT {
                continue;
            }
            let size = egui::SizeHint::Size { width: 128, height: 128, maintain_aspect_ratio: true };
            if let Ok(image) = egui_extras::image::load_svg_bytes_with_size(&svg, size, &Default::default())
                && image.pixels.iter().any(|p| p.a() != 0)
            {
                cache(&ctx, id, image);
            }
        }
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_appearances_are_local_to_the_window_and_the_preinstalled_apps() {
        let ctx = Context::default();
        assert!(texture(&ctx, "buzon", true).is_none());
        cache(&ctx, "buzon", ColorImage::filled([128, 128], egui::Color32::RED));
        let colour = texture(&ctx, "buzon", true).expect("colour");
        let grey = texture(&ctx, "buzon", false).expect("grey");
        assert_ne!(grey.id(), colour.id());
        for (in_colour, handle) in [(true, colour.clone()), (false, grey)] {
            let icon = crate::icons::app_image(&ctx, "buzon", in_colour).expect("system icon");
            assert!(matches!(icon.source(&ctx), egui::ImageSource::Texture(t) if t.id == handle.id()));
        }
        assert_eq!(colour.size(), [128, 128]);
        assert!(texture(&Context::default(), "buzon", true).is_none());
        assert!(texture(&ctx, "letra", true).is_none());
    }
}

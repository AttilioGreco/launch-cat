use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions};
use resvg::{tiny_skia, usvg};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

const SIZE: u32 = 64;

#[derive(Default)]
pub struct Icons {
    cache: HashMap<String, Option<TextureHandle>>,
}

impl Icons {
    pub fn texture(&mut self, ctx: &Context, name: &str) -> Option<TextureId> {
        if let Some(texture) = self.cache.get(name) {
            return texture.as_ref().map(TextureHandle::id);
        }
        let texture = resolve(name)
            .and_then(|path| load(&path))
            .map(|image| ctx.load_texture(name, image, TextureOptions::LINEAR));
        let id = texture.as_ref().map(TextureHandle::id);
        self.cache.insert(name.to_owned(), texture);
        id
    }
}

fn resolve(name: &str) -> Option<PathBuf> {
    if Path::new(name).is_absolute() {
        return Some(name.into());
    }
    let name = name
        .strip_suffix(".png")
        .or_else(|| name.strip_suffix(".svg"))
        .unwrap_or(name);
    freedesktop_icons::lookup(name)
        .with_size(SIZE as u16)
        .find()
}

fn load(path: &Path) -> Option<ColorImage> {
    if path.extension()?.eq_ignore_ascii_case("svg") {
        let data = std::fs::read(path).ok()?;
        let tree = usvg::Tree::from_data(&data, &usvg::Options::default()).ok()?;
        let size = tree.size();
        let scale = SIZE as f32 / size.width().max(size.height());
        let mut pixels = tiny_skia::Pixmap::new(SIZE, SIZE)?;
        let offset = |v| (SIZE as f32 - v * scale) / 2.0;
        let transform = tiny_skia::Transform::from_scale(scale, scale)
            .post_translate(offset(size.width()), offset(size.height()));
        resvg::render(&tree, transform, &mut pixels.as_mut());
        return Some(ColorImage::from_rgba_premultiplied(
            [SIZE as usize; 2],
            pixels.data(),
        ));
    }
    let image = image::open(path).ok()?.thumbnail(SIZE, SIZE).into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loads_absolute_icons_and_rejects_broken_files() {
        let path = std::env::temp_dir().join(format!("launch-cat-icon-{}.svg", std::process::id()));
        std::fs::write(&path, r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16"><rect width="32" height="16" fill="red"/></svg>"#).unwrap();
        let image = load(&resolve(path.to_str().unwrap()).unwrap()).unwrap();
        assert_eq!(image.pixels()[0].a(), 0);
        assert_eq!(image.pixels()[32 * 64 + 32].r(), 255);
        std::fs::write(&path, "broken").unwrap();
        assert!(load(&path).is_none());
        std::fs::remove_file(path).unwrap();
    }
}

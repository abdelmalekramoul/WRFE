//! A store bundle is data only. Never extract paths supplied by a general-purpose archive.
use std::{fs, io::{Read, Seek}, path::Path};
use anyhow::{ensure, Result};
use serde::Deserialize;
use crate::settings::{self, Settings};

pub(crate) use rf_settings::appearance::Appearance;

fn appearance(folder: &Path) -> Result<Option<Appearance>> {
    #[derive(Deserialize)]
    struct Document { appearance: Option<Appearance> }
    let bytes = fs::read(folder.join("theme.toml"))?;
    let text = crate::themes::toml_text(&bytes).ok_or_else(|| anyhow::anyhow!("invalid theme text"))?;
    let mut doc: Document = toml::from_str(&text)?;
    if let Some(a) = &mut doc.appearance {
        if let Some(image) = &mut a.background_image {
            ensure!(image.as_os_str() == "background.png", "expected background.png");
            *image = folder.join("background.png");
            ensure!(image.is_file(), "missing background.png");
        }
        if let Some(n) = a.background_opacity {
            ensure!((0.05..=0.60).contains(&n), "invalid background opacity");
        }
    }
    Ok(doc.appearance)
}

pub(crate) fn switch(s: &mut Settings, name: String, next: Option<Appearance>) {
    if let Some(old) = s.before_bundle.take() {
        old.apply(s);
    }
    s.before_bundle = next.map(|a| a.apply(s));
    s.theme_folder = name;
}

pub(crate) fn select(name: String, cx: &mut gpui::App) {
    use gpui::*;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let request = LAST.fetch_add(1, Relaxed) + 1;
    let folder = crate::themes::dir().filter(|_| valid_id(&name)).map(|d| d.join(&name));
    cx.spawn(async move |cx| {
        let next = cx.background_spawn(async move {
            folder.and_then(|d| appearance(&d).ok().flatten())
        }).await;
        cx.update(|cx| {
            if LAST.load(Relaxed) == request {
                settings::update(cx, |s| switch(s, name, next));
            }
        });
    }).detach();
}

/// Whether `id` can be the name of a theme's folder.
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && rf_core::rename::validate(id).is_ok()
}

/// The most files a theme may hold, and the most they may take together.
pub(crate) const THEME_MEMBERS: usize = 1024;
pub(crate) const THEME_LIMIT: u64 = 96 << 20;

pub(crate) fn member_limit(name: &str) -> Option<u64> {
    match name {
        "theme.toml" | "LICENSE" | "LICENSE.txt" | "NOTICE.txt" => Some(256 << 10),
        "background.png" => Some(32 << 20),
        "preview.png" => Some(4 << 20),
        "fonts/LICENSE.txt" => Some(256 << 10),
        _ if name.starts_with("fonts/") => {
            let face = name.strip_prefix("fonts/")?;
            let (_, ext) = face.rsplit_once('.')?;
            (rf_core::rename::validate(face).is_ok() && matches!(ext, "ttf" | "otf")).then_some(16 << 20)
        }
        _ => {
            let (stem, ext) = name.strip_prefix("icons/")?.split_once('.')?;
            (valid_id(stem) && matches!(ext, "ico" | "png" | "svg")).then_some(2 << 20)
        }
    }
}

/// Whether the file at `path`, a theme's `name`, is a picture that can be drawn without costing too much.
pub(crate) fn check_png(path: &Path, name: &str) -> Result<()> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    ensure!(reader.format() == Some(image::ImageFormat::Png), "invalid PNG");
    let (w,h) = reader.into_dimensions()?;
    ensure!(w <= 8192 && h <= 8192 && u64::from(w)*u64::from(h) <= 36_000_000, "oversized PNG");
    // an icon is decoded whole for every tile that shows it: a large one costs that memory many times over
    ensure!(!name.starts_with("icons/") || (w <= 1024 && h <= 1024), "oversized icon");
    Ok(())
}

/// Writes the theme whose files are under `prefix` in `zip` ("": the zip is the theme) to the empty folder `stage`, and says how many
/// files it had. Anything there that no theme holds is an error; what is outside `prefix` is not looked at.
pub(crate) fn unpack<R: Read + Seek>(zip: &mut rf_archive::ZipArchive<R>, prefix: &str, stage: &Path, cancelled: &dyn Fn() -> bool) -> Result<usize> {
    fs::create_dir(stage.join("icons"))?;
    let mut left = THEME_LIMIT;
    let mut names = std::collections::HashSet::new();
    for index in 0..zip.len() {
        ensure!(!cancelled(), "cancelled");
        let file = zip.by_index(index)?;
        let full = file.name()?.into_owned();
        let Some(name) = full.strip_prefix(prefix) else { continue };
        ensure!(!file.is_symlink() && file.name_raw() == full.as_bytes(), "invalid entry");
        if (matches!(name, "icons/" | "fonts/") || (name.is_empty() && !prefix.is_empty())) && file.is_dir() { continue; }
        let limit = member_limit(name).ok_or_else(|| anyhow::anyhow!("unexpected theme entry: {name}"))?.min(left);
        ensure!(file.is_file() && names.insert(name.to_ascii_lowercase()), "duplicate or invalid entry");
        ensure!(names.len() <= THEME_MEMBERS, "too many entries");
        let size = file.size();
        if name.starts_with("fonts/") && !stage.join("fonts").exists() {
            fs::create_dir(stage.join("fonts"))?;
        }
        // (a licence or notice file may be empty; a picture, a font or theme.toml may not)
        let may_be_empty = matches!(name, "LICENSE" | "LICENSE.txt" | "NOTICE.txt" | "fonts/LICENSE.txt");
        ensure!((size > 0 || may_be_empty) && size <= limit, "invalid asset size");
        let mut out = fs::File::create_new(stage.join(name))?;
        ensure!(std::io::copy(&mut file.take(size + 1), &mut out)? == size, "wrong asset size");
        left -= size;
        drop(out);
        if name.ends_with(".png") {
            check_png(&stage.join(name), name)?;
        }
    }
    Ok(names.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{BackdropPref, MenuMaterial};

    #[test]
    fn bundle_paths_are_closed() {
        for bad in ["../theme.toml", "icons/../x.png", "icons/a:b.png", "icons/con.ico", "icons/dir/a.svg", "icons/a.exe", "C:/file.ico", "icons/a\\b.ico"] {
            assert!(member_limit(bad).is_none(), "{bad}");
        }
        assert!(member_limit("icons/pdf.ico").is_some());
    }

}

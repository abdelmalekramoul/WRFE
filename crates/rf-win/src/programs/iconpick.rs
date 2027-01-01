//! Which of the pictures an icon has is taken for a size.

// ---- a packaged app's logo files

/// One logo file of a package, as far as its name tells: how many pixels it has on a side, and whether it is the "unplated" form
/// (the glyph on a transparent ground, which is what the taskbar draws; the plain form carries a coloured plate).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetVariant {
    pub px: u32,
    pub unplated: bool,
}

/// What a file name in a package's asset folder says about the logo `stem` (the manifest's `Assets\Square44x44Logo`, here
/// `Square44x44Logo`) whose plain size is `base_px`. The names are `stem.png`, `stem.scale-200.png`, `stem.targetsize-256.png` and
/// `stem.targetsize-48_altform-unplated.png`. A file made for another purpose (high contrast, a theme, a language, the light taskbar's
/// glyph, a DirectX feature level) is not a candidate: `None`.
pub fn parse_asset(file_name: &str, stem: &str, ext: &str, base_px: u32) -> Option<AssetVariant> {
    let lower = file_name.to_ascii_lowercase();
    let stem = stem.to_ascii_lowercase();
    let ext = format!(".{}", ext.to_ascii_lowercase());
    let middle = lower.strip_prefix(stem.as_str())?.strip_suffix(ext.as_str())?;
    if middle.is_empty() {
        return Some(AssetVariant { px: base_px, unplated: false });
    }
    let (mut scale, mut target, mut unplated) = (None, None, false);
    for q in middle.strip_prefix('.')?.split('_') {
        let (key, value) = q.split_once('-')?;
        match (key, value) {
            ("scale", v) => scale = Some(v.parse::<u32>().ok().filter(|s| (1..=1000).contains(s))?),
            ("targetsize", v) => target = Some(v.parse::<u32>().ok().filter(|s| (1..=1024).contains(s))?),
            ("altform", "unplated") => unplated = true,
            ("contrast", "standard") => {}
            _ => return None,
        }
    }
    let px = match (target, scale) {
        (Some(t), _) => t,
        (None, Some(s)) => (base_px * s).div_ceil(100),
        (None, None) => base_px,
    };
    Some(AssetVariant { px, unplated })
}

/// How many px the unplated files of a package must reach for the dock to take the unplated form: what a package made for the
/// taskbar ships (256) is far above it, and it covers every size the dock draws at 200 % with the default dock size. A fixed number,
/// not the size needed now, so that the form (a glyph on a transparent ground, or the coloured plate) does not change when the dock's
/// size, the monitor's scale or the magnification does.
pub const UNPLATED_ENOUGH_PX: u32 = 128;

/// The best of a package's logo files for an icon that needs `need` device px: among the unplated ones when there are any and they
/// reach [`UNPLATED_ENOUGH_PX`] (or the plated ones are no bigger), else among the plated ones; there the smallest that has `need` px
/// or more, else the biggest there is. The form depends on the files only, never on `need`. The index into `v`.
pub fn choose_asset(v: &[AssetVariant], need: u32) -> Option<usize> {
    let best_of = |pool: &[usize]| -> Option<usize> {
        let enough = pool.iter().copied().filter(|&i| v[i].px >= need).min_by_key(|&i| v[i].px);
        enough.or_else(|| pool.iter().copied().max_by_key(|&i| v[i].px))
    };
    let all: Vec<usize> = (0..v.len()).collect();
    let unplated: Vec<usize> = all.iter().copied().filter(|&i| v[i].unplated).collect();
    let top = |pool: &[usize]| pool.iter().map(|&i| v[i].px).max().unwrap_or(0);
    if !unplated.is_empty() && (top(&unplated) >= UNPLATED_ENOUGH_PX || top(&unplated) >= top(&all)) {
        return best_of(&unplated);
    }
    let plated: Vec<usize> = all.into_iter().filter(|&i| !v[i].unplated).collect();
    best_of(&plated)
}

/// The newest of the installed versions of a package family, by the version in the full name (`Name_1.2.3.4_x64__publisher`). The
/// full names are what `GetPackagesByPackageFamily` lists; one that does not parse is older than any that does.
pub fn newest_package(full_names: &[String]) -> Option<usize> {
    let version = |n: &str| -> Option<[u32; 4]> {
        let v = n.split('_').nth(1)?;
        let mut parts = v.split('.').map(|p| p.parse::<u32>().ok());
        Some([parts.next()??, parts.next()??, parts.next()??, parts.next()??])
    };
    (0..full_names.len()).max_by_key(|&i| version(&full_names[i]))
}

/// A manifest's logo path split into its folder, its name without extension and its extension (`Assets\Square44x44Logo.png`).
pub fn split_logo_path(relative: &str) -> Option<(String, String, String)> {
    let (dir, file) = relative.rsplit_once(['\\', '/']).unwrap_or(("", relative));
    let (stem, ext) = file.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| (dir.to_string(), stem.to_string(), ext.to_string()))
}

// ---- the frames of a program's icon

/// One frame of an icon group as the group directory lists it (`width` and `height` are 0 for 256).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameInfo {
    pub width: u32,
    pub height: u32,
    pub bpp: u16,
}

impl FrameInfo {
    /// The frame's side in px (the directory writes 256 as 0).
    pub fn side(self) -> u32 {
        let s = self.width.max(self.height);
        if s == 0 { 256 } else { s }
    }
}

/// The frame to start from for an icon that needs `need` px: the smallest that has `need` or more, else the largest; among frames of
/// the same size the one with the most colour depth. The index into `frames`.
pub fn choose_frame(frames: &[FrameInfo], need: u32) -> Option<usize> {
    let key = |i: usize| (frames[i].side(), frames[i].bpp);
    let enough = (0..frames.len()).filter(|&i| frames[i].side() >= need).min_by_key(|&i| (frames[i].side(), std::cmp::Reverse(frames[i].bpp)));
    enough.or_else(|| (0..frames.len()).max_by_key(|&i| key(i)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_file_names_say_their_size_and_whether_they_are_unplated() {
        let p = |n: &str| parse_asset(n, "Square44x44Logo", "png", 44);
        let v = |px, unplated| Some(AssetVariant { px, unplated });
        assert_eq!(p("Square44x44Logo.png"), v(44, false));
        assert_eq!(p("Square44x44Logo.scale-100.png"), v(44, false));
        assert_eq!(p("Square44x44Logo.scale-200.png"), v(88, false));
        assert_eq!(p("Square44x44Logo.scale-400.png"), v(176, false));
        assert_eq!(p("Square44x44Logo.scale-125.png"), v(55, false));
        assert_eq!(p("Square44x44Logo.targetsize-256.png"), v(256, false));
        assert_eq!(p("Square44x44Logo.targetsize-48_altform-unplated.png"), v(48, true));
        assert_eq!(p("Square44x44Logo.altform-unplated_targetsize-256.png"), v(256, true));
        assert_eq!(p("SQUARE44X44LOGO.TARGETSIZE-24_ALTFORM-UNPLATED.PNG"), v(24, true), "a file system does not care about the case");
        assert_eq!(p("Square44x44Logo.scale-200_contrast-standard.png"), v(88, false));
        // not candidates: other purposes, other logos, other file kinds
        assert_eq!(p("Square44x44Logo.targetsize-48_altform-lightunplated.png"), None);
        assert_eq!(p("Square44x44Logo.scale-200_contrast-white.png"), None);
        assert_eq!(p("Square44x44Logo.scale-200_theme-light.png"), None);
        assert_eq!(p("Square44x44Logo.scale-200_language-en-us.png"), None);
        assert_eq!(p("Square150x150Logo.scale-200.png"), None);
        assert_eq!(p("Square44x44Logo.scale-200.jpg"), None);
        assert_eq!(p("Square44x44Logo.scale-abc.png"), None);
        assert_eq!(p("Square44x44Logo.scale-0.png"), None);
        assert_eq!(p("Square44x44Logo2.png"), None);
        assert_eq!(p("Square44x44Logo..png"), None);
        // a logo of another base size
        assert_eq!(parse_asset("Square150x150Logo.scale-200.png", "Square150x150Logo", "png", 150), v(300, false));
    }

    fn av(px: u32, unplated: bool) -> AssetVariant {
        AssetVariant { px, unplated }
    }

    #[test]
    fn the_logo_file_is_the_smallest_that_is_big_enough_and_unplated_when_there_is_one() {
        // a typical Store app: plated scales to 176, unplated target sizes to 256
        let v = [av(44, false), av(55, false), av(66, false), av(88, false), av(176, false), av(16, true), av(24, true), av(32, true), av(48, true), av(256, true)];
        assert_eq!(choose_asset(&v, 69), Some(9), "unplated 256 is the only unplated one with 69 px: reduced from it");
        assert_eq!(choose_asset(&v, 40), Some(8), "unplated 48");
        assert_eq!(choose_asset(&v, 500), Some(9), "nothing is big enough: the biggest");
        // no unplated files: the smallest plated one that is big enough
        let plated = [av(44, false), av(55, false), av(88, false), av(176, false)];
        assert_eq!(choose_asset(&plated, 69), Some(2));
        assert_eq!(choose_asset(&plated, 44), Some(0));
        assert_eq!(choose_asset(&plated, 200), Some(3));
        // the unplated files stop short and a plated file is bigger: sharpness wins over the missing plate
        let short = [av(16, true), av(32, true), av(44, false), av(176, false)];
        assert_eq!(choose_asset(&short, 103), Some(3));
        assert_eq!(choose_asset(&short, 20), Some(2));
        // ...but when the unplated ones are as big as anything there is, they are used even if too small
        let all_small = [av(32, true), av(48, true), av(44, false)];
        assert_eq!(choose_asset(&all_small, 103), Some(1));
        assert_eq!(choose_asset(&[], 44), None);
        // equal sizes: the first listed
        assert_eq!(choose_asset(&[av(48, false), av(48, false)], 44), Some(0));
    }

    #[test]
    fn the_form_of_the_logo_does_not_change_with_the_size_needed() {
        // unplated files up to 48 px and plated ones up to 176: the dock's size, the monitor's scale or the magnification must not
        // swap the glyph for the plate (or back) for the same app
        let upto48 = [av(16, true), av(24, true), av(48, true), av(44, false), av(88, false), av(176, false)];
        // a typical package made for the taskbar
        let typical = [av(44, false), av(88, false), av(176, false), av(24, true), av(48, true), av(256, true)];
        // nothing unplated, and unplated files that are all there is
        let plain = [av(44, false), av(88, false)];
        let only = [av(32, true), av(48, true)];
        for (name, v) in [("upto48", &upto48[..]), ("typical", &typical[..]), ("plain", &plain[..]), ("only", &only[..])] {
            let forms: std::collections::HashSet<bool> = (16..=512).map(|need| v[choose_asset(v, need).unwrap()].unplated).collect();
            assert_eq!(forms.len(), 1, "{name}: one form for every size needed, got {forms:?}");
        }
        assert!(!upto48[choose_asset(&upto48, 40).unwrap()].unplated, "plated files that are bigger win over unplated ones that stop at 48");
        assert!(typical[choose_asset(&typical, 40).unwrap()].unplated);
    }

    #[test]
    fn a_logo_path_splits_into_folder_name_and_extension() {
        assert_eq!(split_logo_path(r"Assets\Square44x44Logo.png"), Some(("Assets".into(), "Square44x44Logo".into(), "png".into())));
        assert_eq!(split_logo_path("Assets/Sub/Logo.png"), Some(("Assets/Sub".into(), "Logo".into(), "png".into())));
        assert_eq!(split_logo_path("Logo.png"), Some((String::new(), "Logo".into(), "png".into())));
        assert_eq!(split_logo_path("Logo"), None);
        assert_eq!(split_logo_path(r"Assets\.png"), None);
    }

    #[test]
    fn the_newest_installed_version_of_a_package_is_taken() {
        let n = |s: &[&str]| newest_package(&s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(n(&["A_1.0.0.0_x64__p", "A_1.10.0.0_x64__p", "A_1.9.0.0_x64__p"]), Some(1), "10 is more than 9");
        assert_eq!(n(&["A_2.0.0.0_x64__p"]), Some(0));
        assert_eq!(n(&["broken", "A_1.0.0.0_x64__p"]), Some(1));
        assert_eq!(n(&[]), None);
    }

    fn fr(w: u32, bpp: u16) -> FrameInfo {
        FrameInfo { width: w, height: w, bpp }
    }

    #[test]
    fn the_frame_is_the_smallest_that_is_big_enough_else_the_biggest() {
        // the directory writes 256 as 0
        let frames = [fr(16, 32), fr(32, 32), fr(48, 32), fr(0, 32)];
        assert_eq!(frames[3].side(), 256);
        assert_eq!(choose_frame(&frames, 69), Some(3));
        assert_eq!(choose_frame(&frames, 44), Some(2));
        assert_eq!(choose_frame(&frames, 48), Some(2));
        assert_eq!(choose_frame(&frames, 49), Some(3));
        assert_eq!(choose_frame(&frames, 16), Some(0));
        // an old program with nothing above 32: the biggest, to be enlarged by us
        let old = [fr(16, 32), fr(32, 32)];
        assert_eq!(choose_frame(&old, 103), Some(1));
        // the deeper colour of two frames of one size
        let depth = [fr(32, 4), fr(32, 32), fr(32, 8)];
        assert_eq!(choose_frame(&depth, 32), Some(1));
        assert_eq!(choose_frame(&depth, 100), Some(1));
        assert_eq!(choose_frame(&[], 44), None);
    }
}

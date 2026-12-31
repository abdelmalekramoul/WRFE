//! Reads a program's icon out of its file, or a packaged app's picture out of its folder, at the size asked for.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LoadLibraryExW, LoadResource, LockResource, SizeofResource};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, DestroyIcon, IMAGE_FLAGS, RT_GROUP_ICON, RT_ICON};
use windows::core::{BOOL, PCWSTR};

use super::iconpick::{self, AssetVariant, FrameInfo};
use crate::thumbs::Bgra;

/// Up to this many device px the shell's answer for a program is used as it always was (its frames are 16, 24, 32, 48 px).
const SHELL_OK_PX: u32 = 48;

fn visible(raw: &Bgra) -> bool {
    raw.data.chunks_exact(4).any(|pixel| pixel[3] != 0)
}

/// Whether two pictures are the same icon: at 32 px, all but a few pixels are the same drawing. (Measured: one logo from a program's 32 px
/// frame and from a window's 48 px one differed on 3 % of the pixels; a mini program's logo and its runtime's icon on 95 %.) Pure.
#[cfg(test)]
fn same_picture(a: &Bgra, b: &Bgra) -> bool {
    const COMPARE_PX: u32 = 32;
    let (a, b) = (super::resample::square(a, COMPARE_PX), super::resample::square(b, COMPARE_PX));
    let mut differing = 0usize;
    for (p, q) in a.data.chunks_exact(4).zip(b.data.chunks_exact(4)) {
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 24) {
            differing += 1;
        }
    }
    // one pixel in ten: anti-aliasing and a frame's own size never add up to that, a replaced logo always does
    differing * 10 <= (COMPARE_PX * COMPARE_PX) as usize
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Extracts an icon directly from a local `.ico`, `.exe`, `.dll`, or picture file without going through
/// `IShellItemImageFactory` (which frames `.url` shortcut icons in a 1 px gray box above 48 px, issue 6472).
///
/// Above 48 px (`SHELL_OK_PX`), `.ico` (at index 0) and PE resources are decoded straight from the file's largest/best
/// frame with straight BGRA alpha; up to 48 px, `PrivateExtractIconsW` is tried first so pixel-hinted small frames are
/// preserved, falling back to direct decoding if needed. Returns `None` if the file yields no visible pixels.
pub(crate) fn extract_icon_file(file: &Path, index: i32, need: u32) -> Option<Bgra> {
    let direct = || match ext_of(file).as_str() {
        "ico" if index == 0 => ico_file(file),
        "exe" | "dll" | "scr" | "cpl" | "ocx" | "mui" => program_frame(file, index, need),
        _ if index == 0 && is_picture_file(file) => ico_file(file),
        _ => None,
    };
    let bgra = if need > SHELL_OK_PX {
        direct().or_else(|| super::icons::extract_resource(file, index, need))
    } else {
        super::icons::extract_resource(file, index, need).or_else(direct)
    }?;
    (bgra.width > 0 && bgra.height > 0 && visible(&bgra)).then_some(bgra)
}

fn ico_file(p: &Path) -> Option<Bgra> {
    // (the decoder takes the biggest frame of the file)
    let img = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some(rgba_to_bgra(img.to_rgba8()))
}

fn rgba_to_bgra(img: image::RgbaImage) -> Bgra {
    let (width, height) = img.dimensions();
    let mut data = img.into_raw();
    data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Bgra { width, height, data }
}

// ---- the frames of a program

/// The name of a resource: a number or a string.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ResName {
    Id(u16),
    Text(Vec<u16>),
}

impl ResName {
    fn pcwstr(&self, text: &mut Vec<u16>) -> PCWSTR {
        match self {
            ResName::Id(id) => PCWSTR(*id as usize as *const u16),
            ResName::Text(t) => {
                text.clear();
                text.extend_from_slice(t);
                text.push(0);
                PCWSTR(text.as_ptr())
            }
        }
    }
}

unsafe extern "system" fn collect_name(_: HMODULE, _: PCWSTR, name: PCWSTR, lparam: isize) -> BOOL {
    // SAFETY: `lparam` is the address of the vector `group_names` passes, alive for the whole enumeration.
    let names = unsafe { &mut *(lparam as *mut Vec<ResName>) };
    let raw = name.0 as usize;
    names.push(if raw >> 16 == 0 { ResName::Id(raw as u16) } else { ResName::Text(unsafe { name.as_wide() }.to_vec()) });
    BOOL(1)
}

fn group_names(module: HMODULE) -> Vec<ResName> {
    let mut names: Vec<ResName> = Vec::new();
    unsafe {
        let _ = EnumResourceNamesW(Some(module), RT_GROUP_ICON, Some(collect_name), &mut names as *mut Vec<ResName> as isize);
    }
    names
}

/// The bytes of a resource of `kind` named `name`, copied out of the mapped file.
fn resource_bytes(module: HMODULE, name: &ResName, kind: PCWSTR) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    unsafe {
        let res = FindResourceW(Some(module), name.pcwstr(&mut text), kind);
        if res.is_invalid() {
            return None;
        }
        let size = SizeofResource(Some(module), res) as usize;
        let global = LoadResource(Some(module), res).ok()?;
        let ptr = LockResource(global) as *const u8;
        (!ptr.is_null() && size > 0 && size < 64 << 20).then(|| std::slice::from_raw_parts(ptr, size).to_vec())
    }
}

/// One entry of a group directory (`GRPICONDIRENTRY`): the frame's description and the id of its `RT_ICON` resource.
struct GroupEntry {
    info: FrameInfo,
    id: u16,
}

/// The entries of a group directory (`GRPICONDIR`: a 6-byte header, then 14 bytes each). Pure.
fn parse_group(bytes: &[u8]) -> Vec<GroupEntry> {
    if bytes.len() < 6 || u16::from_le_bytes([bytes[2], bytes[3]]) != 1 {
        return Vec::new();
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    (0..count)
        .filter_map(|i| {
            let e = bytes.get(6 + i * 14..6 + i * 14 + 14)?;
            Some(GroupEntry {
                info: FrameInfo { width: e[0] as u32, height: e[1] as u32, bpp: u16::from_le_bytes([e[6], e[7]]) },
                id: u16::from_le_bytes([e[12], e[13]]),
            })
        })
        .collect()
}

/// Which group of the file `index` means, as `ExtractIcon` reads it: a number from 0 is the position in the file's order, a negative
/// one is minus a resource id.
fn pick_group(names: &[ResName], index: i32) -> Option<ResName> {
    if index >= 0 {
        names.get(index as usize).cloned()
    } else {
        let id = index.unsigned_abs();
        u16::try_from(id).ok().map(ResName::Id).filter(|n| names.contains(n))
    }
}

/// Whether `p` names a picture (an `.ico`, `.png`, ...) rather than a program or a shortcut: an icon somebody chose for a pin.
pub fn is_picture_file(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["ico", "png", "bmp", "jpg", "jpeg", "gif", "webp"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn with_module<T>(p: &Path, f: impl FnOnce(HMODULE) -> Option<T>) -> Option<T> {
    let w = crate::wide::wide(p);
    let module = unsafe { LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_AS_DATAFILE) }.ok()?;
    let r = f(module);
    unsafe {
        let _ = FreeLibrary(module);
    }
    r
}

/// The frame of a program's icon that fits `need`, decoded at its own size.
fn program_frame(p: &Path, index: i32, need: u32) -> Option<Bgra> {
    with_module(p, |module| {
        let group = pick_group(&group_names(module), index)?;
        let entries = parse_group(&resource_bytes(module, &group, RT_GROUP_ICON)?);
        let infos: Vec<FrameInfo> = entries.iter().map(|e| e.info).collect();
        let chosen = &entries[iconpick::choose_frame(&infos, need)?];
        let bytes = resource_bytes(module, &ResName::Id(chosen.id), RT_ICON)?;
        decode_frame(&bytes, chosen.info.side())
    })
}

/// A frame as stored in an `RT_ICON` resource: a PNG (the 256 px frames of recent programs) or a DIB with its mask.
fn decode_frame(bytes: &[u8], side: u32) -> Option<Bgra> {
    if bytes.starts_with(b"\x89PNG") {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
        return Some(rgba_to_bgra(img.to_rgba8()));
    }
    unsafe {
        let icon = CreateIconFromResourceEx(bytes, true, 0x0003_0000, side as i32, side as i32, IMAGE_FLAGS(0)).ok()?;
        let r = super::icons::hicon_to_bgra(icon);
        let _ = DestroyIcon(icon);
        r
    }
}

// ---- a packaged app's logo files

// kernel32 has had these since Windows 8, the same way as `identity`'s call: the `windows` crate feature that wraps them is not
// enabled here. Both only read.
unsafe extern "system" {
    fn GetPackagesByPackageFamily(family: *const u16, count: *mut u32, full_names: *mut *mut u16, buffer_len: *mut u32, buffer: *mut u16) -> u32;
    fn GetPackagePathByFullName(full_name: *const u16, len: *mut u32, path: *mut u16) -> u32;
}

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The folder a package family is installed in (its newest installed version), or `None` for an app that is not packaged or cannot
/// be asked.
pub fn package_dir(family: &str) -> Option<PathBuf> {
    let full = package_full_names(family);
    package_path(&full[iconpick::newest_package(&full)?])
}

/// The full names of the installed packages of a family (every installed version); empty for an app that is not packaged or cannot
/// be asked.
pub fn package_full_names(family: &str) -> Vec<String> {
    let family = wide_nul(family);
    let (mut count, mut buf_len) = (0u32, 0u32);
    let r = unsafe { GetPackagesByPackageFamily(family.as_ptr(), &mut count, std::ptr::null_mut(), &mut buf_len, std::ptr::null_mut()) };
    if r != ERROR_INSUFFICIENT_BUFFER || count == 0 || buf_len == 0 || count > 64 || buf_len > 1 << 16 {
        return Vec::new();
    }
    let mut names: Vec<*mut u16> = vec![std::ptr::null_mut(); count as usize];
    let mut buffer = vec![0u16; buf_len as usize];
    let r = unsafe { GetPackagesByPackageFamily(family.as_ptr(), &mut count, names.as_mut_ptr(), &mut buf_len, buffer.as_mut_ptr()) };
    if r != 0 {
        return Vec::new();
    }
    names
        .iter()
        .take(count as usize)
        .filter(|p| !p.is_null())
        // SAFETY: each pointer is into `buffer`, which is NUL separated and alive here.
        .map(|&p| {
            let s = PCWSTR(p);
            String::from_utf16_lossy(unsafe { s.as_wide() })
        })
        .collect()
}

/// The folder a package (by its full name) is installed in: for a package with an external location (a "sparse" one, the way
/// OneDrive, Bandizip or PowerToys register their menu commands) the package's own folder under WindowsApps, which holds its
/// manifest, not the program's folder the registry names. `None` when Windows cannot say.
pub fn package_path(full: &str) -> Option<PathBuf> {
    let wide = wide_nul(full);
    let mut len = 0u32;
    let r = unsafe { GetPackagePathByFullName(wide.as_ptr(), &mut len, std::ptr::null_mut()) };
    if r != ERROR_INSUFFICIENT_BUFFER || len == 0 || len > 1 << 15 {
        return None;
    }
    let mut path = vec![0u16; len as usize];
    let r = unsafe { GetPackagePathByFullName(wide.as_ptr(), &mut len, path.as_mut_ptr()) };
    (r == 0 && len > 1).then(|| PathBuf::from(String::from_utf16_lossy(&path[..(len - 1) as usize])))
}

/// The transparent ("unplated") form of the logo file `relative` (`Assets/PaintAppList.png`) of package family `family`, `px` x `px`.
/// The shell's "Open with" menu draws a packaged app on its coloured plate (issue 1198). `None` when the package has no unplated
/// form of that file, or its files cannot be read.
pub fn package_unplated_file(family: &str, relative: &str, px: u32) -> Option<Bgra> {
    let dir = package_dir(family)?;
    let (folder, stem, ext) = iconpick::split_logo_path(relative)?;
    let assets = if folder.is_empty() { dir } else { dir.join(folder.replace('/', "\\")) };
    // (44: the app-list logo's plain size. Only a `scale-` name uses it, and the unplated files are named by `targetsize-`.)
    let files: Vec<(PathBuf, AssetVariant)> = std::fs::read_dir(&assets)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let v = iconpick::parse_asset(&e.file_name().to_string_lossy(), &stem, &ext, 44)?;
            v.unplated.then(|| (e.path(), v))
        })
        .collect();
    let variants: Vec<AssetVariant> = files.iter().map(|(_, v)| v.clone()).collect();
    let (path, _) = &files[iconpick::choose_asset(&variants, px)?];
    let img = image::load_from_memory_with_format(&std::fs::read(path).ok()?, image::ImageFormat::Png).ok()?;
    Some(super::resample::square(&rgba_to_bgra(img.to_rgba8()), px))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group_bytes(entries: &[(u8, u8, u16, u16)]) -> Vec<u8> {
        let mut b = vec![0, 0, 1, 0];
        b.extend((entries.len() as u16).to_le_bytes());
        for &(w, h, bpp, id) in entries {
            b.extend([w, h, 0, 0, 1, 0]);
            b.extend(bpp.to_le_bytes());
            b.extend(1234u32.to_le_bytes());
            b.extend(id.to_le_bytes());
        }
        b
    }

    #[test]
    fn a_group_directory_is_read_as_the_system_writes_it() {
        let g = parse_group(&group_bytes(&[(16, 16, 32, 1), (48, 48, 32, 2), (0, 0, 32, 3)]));
        assert_eq!(g.len(), 3);
        assert_eq!((g[1].info.side(), g[1].id), (48, 2));
        assert_eq!((g[2].info.side(), g[2].id, g[2].info.bpp), (256, 3, 32));
        let infos: Vec<FrameInfo> = g.iter().map(|e| e.info).collect();
        assert_eq!(iconpick::choose_frame(&infos, 69), Some(2));
        // a header that is not an icon group, a cut-off list and nothing
        assert!(parse_group(&[0, 0, 2, 0, 1, 0]).is_empty());
        assert_eq!(parse_group(&group_bytes(&[(16, 16, 32, 1)])[..10]).len(), 0);
        assert!(parse_group(&[]).is_empty());
    }

    #[test]
    fn an_icon_index_is_a_position_or_minus_a_resource_id() {
        let names = [ResName::Id(1), ResName::Id(100), ResName::Text(vec![65])];
        assert_eq!(pick_group(&names, 0), Some(ResName::Id(1)));
        assert_eq!(pick_group(&names, 2), Some(ResName::Text(vec![65])));
        assert_eq!(pick_group(&names, 3), None);
        assert_eq!(pick_group(&names, -100), Some(ResName::Id(100)));
        assert_eq!(pick_group(&names, -7), None, "no such resource");
        assert_eq!(pick_group(&[], 0), None);
    }

    #[test]
    fn the_same_logo_from_two_sources_is_the_same_picture() {
        // (measured on Windows 11 10.0.26300: one logo from a program's 32 px frame and from a window's 48 px icon differed on 3 % of
        // the pixels; a mini program's logo and its runtime's file icon on 95 %)
        let a = Bgra { width: 32, height: 32, data: vec![200; 32 * 32 * 4] };
        let b = Bgra { width: 48, height: 48, data: vec![200; 48 * 48 * 4] };
        assert!(same_picture(&a, &b), "the same plain picture at two sizes");
        let mut colour = a.clone();
        colour.data.chunks_exact_mut(4).for_each(|p| p[0] = 10);
        assert!(!same_picture(&a, &colour), "another colour is another picture");
        let mut edges = a.clone();
        edges.data.chunks_exact_mut(4).take(100).for_each(|p| p[1] = 0);
        assert!(same_picture(&a, &edges), "10 % of the pixels may differ: 3 % did");
        let mut other = a.clone();
        other.data.chunks_exact_mut(4).take(400).for_each(|p| p[1] = 0);
        assert!(!same_picture(&a, &other), "more than 10 % is a different picture");
    }

    // The tests below only read: the files of every Windows.

}

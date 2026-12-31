//! One line of text as a mask: how much each pixel is covered. For a picture that is made off the window (what follows the pointer in a
//! drag); everything on a window is drawn by GPUI.

/// Makes fonts that are not installed (the ones the program carries) known to [`line`], for this process only and until it ends. GPUI's
/// own list of them is DirectWrite's, which GDI does not see: the letters came out in another font.
pub fn add_fonts<'a>(faces: impl IntoIterator<Item = &'a [u8]>) {
    for face in faces {
        let mut count = 0u32;
        // SAFETY: Windows copies the bytes, which are readable for the length given.
        let added = unsafe { windows::Win32::Graphics::Gdi::AddFontMemResourceEx(face.as_ptr().cast(), face.len() as u32, None, &raw mut count) };
        if added.is_invalid() {
            log::warn!("a font of {} bytes could not be added for drawing off the window", face.len());
        }
    }
}

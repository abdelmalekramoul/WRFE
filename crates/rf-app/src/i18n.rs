//! The interface language. The tables, `t!` and the language setting live in the rf-i18n crate (split out of rf-app on
//! 2026-12-20); this module adds what only rf-app can do: handing the translation function to rf-win and rf-archive.

pub use rf_i18n::*;

/// Sets the UI language (see [`rf_i18n::set`]). The shared crates' own texts (errors of file operations and archives) go through
/// the same translations (issue 1225); rf-i18n reaches rf-core itself, and rf-win and rf-archive are handed the function here.
/// rf-archive also gets the guess of old archives' name encoding, which lives in rf-core (issue 5201).
pub fn set(lang: Lang) {
    rf_win::tr::set_translator(t);
    rf_archive::tr::set_translator(t);
    rf_archive::set_name_guess(rf_core::legacynames::guess);
    #[cfg(not(windows))]
    rf_archive::set_east_asian_names(rf_core::legacynames::east_asian);
    #[cfg(not(windows))]
    rf_archive::set_page_encoder(rf_core::legacynames::encode);
    rf_i18n::set(lang);
}

/// Sets which side the windows are laid out from. Arabic, Hebrew and Persian read from the right: by default every window is
/// then laid out mirrored (rf-gpui's `set_layout_rtl`), but for the Dock's islands, which keep theirs
/// (`Window::keep_left_to_right`). The user can choose a side of their own whatever the language (issue 4866: Persian menus
/// with the sidebar on the left). Only the layout follows this: the text itself keeps its own direction (`crate::rtl`).
/// The windows are drawn again by the settings change.
pub fn set_layout(dir: crate::settings::LayoutDirection, lang: Lang) {
    gpui::set_layout_rtl(dir.is_rtl(lang));
}

/// For tests that compare texts: the interface language is one process-wide value and one test switches it for a few milliseconds,
/// so a test that reads the source texts runs its body again when the language was not that one all the way through.
#[cfg(test)]
pub(crate) fn while_turkish(body: impl Fn()) {
    for _ in 0..400 {
        if is_tr() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&body));
            if is_tr() {
                if let Err(e) = result {
                    std::panic::resume_unwind(e);
                }
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the interface language did not settle on the source language");
}

//! "İlgili ayarlar" at the end of a Settings sub-page: settings that live on another sub-page but that someone on this one may be
//! looking for. WHY: the settings people did not find where they looked (Discord, 2026-12-06/07: "Kısayol oluştur" looked for among
//! the copying settings while its switch was the context menu's; "Dock boyutu" wanted where "Yan adalar…" was switched on). A link
//! opens the other sub-page with the setting's row marked, as a search result does.
//!
//! The titles are the Turkish source texts the settings are drawn with (`t!`), the key the search marks a row by.

use crate::settings_nav::Sub;

/// The related settings of a sub-page: (the sub-page it is on, its title).
pub fn related(sub: Sub) -> &'static [(Sub, &'static str)] {
    match sub {
        Sub::FilesCopy => &[(Sub::ContextMenu, "Tüm komutları göster")],
        // (design 1.13: Windows' icons in the menus are a Window setting since M22)
        Sub::ContextMenu => &[(Sub::FilesArchives, "Sıkıştır'a tıklayınca"), (Sub::FilesArchives, "Çıkar'a tıklayınca"), (Sub::AppearanceWindow, "Windows'un simgeleri: menülerde")],
        Sub::FilesArchives => &[(Sub::ContextMenu, "Tüm komutları göster")],
        // (the preview's folder size is a Folder sizes setting since the three met there, design 1.4.7)
        Sub::FilesPreview => &[(Sub::LookWindow, "DirectLook: Boşlukla önizleme"), (Sub::FilesSizes, "Klasör boyutu yalnızca istenince")],
        Sub::FilesBehaviour => &[(Sub::FilesSizes, "Üzerine gelince klasör boyutlarını hesapla")],
        Sub::FileSearch => &[(Sub::HyperSearch, "Web araması"), (Sub::FilesSizes, "Klasör boyutlarını Everything'den al")],
        Sub::FilesSizes => &[(Sub::FileSearch, "rustyfiles'ın ad dizini (hızlı)")],
        // (design 1.13: the other two of the five "compact" places, and the Dock's tray, whose homes are their own pages)
        Sub::AppearanceText => &[(Sub::FilesView, "Sıkışık öğeler"), (Sub::AppearanceWindow, "Kompakt menüler")],
        // (design 1.2.2: the two other places glass is, whose homes are elsewhere)
        Sub::AppearanceGlass => &[(Sub::WindowsDialogs, "Aç / Kaydet penceresinde de HyperGlass")],
        Sub::Tabs => &[(Sub::TwinPane, "Yeni sekmeleri çift bölmeyle aç")],
        Sub::TwinPane => &[(Sub::Tabs, "Yeni sekme şunu açar")],
        // (design 1.13: what a click does is a mouse question too, but its home is Clicking and selecting)
        Sub::Scrolling => &[(Sub::FilesBehaviour, "Öğeleri tek tıklamayla aç"), (Sub::FilesBehaviour, "Üzerine gelince seç")],
        _ => &[],
    }
}

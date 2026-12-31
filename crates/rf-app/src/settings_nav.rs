//! Where a setting lives in Settings: twelve categories in the list on the left, each with its sub-pages, which the open category
//! lists under it (category › page, a path on top). Pure data and the rules on it; `settings_view` draws it.
//!
//! WHY no list of cards (2026-12-24, notes/settings-redesign/design.md 6.5, decided by the owner): a category used to open a page
//! of cards, one per sub-page, as Windows 11's Settings does. That was a level of its own between the list and the settings, four
//! levels in all with the expanders; the research counts it as one too many. A category opens its first page now.
//!
//! WHY (2026-12-07): seventeen flat pages of about 290 settings, five of them very long. People looked for a setting where it was
//! not: Create shortcut under the context menu while its switch "every command" was under General (Discord, Dugl: "There're so many
//! settings I sometimes get lost"), "Side islands as tall as the Dock" switched on to make the dock bigger on 4K, where "Dock size"
//! was meant (Discord, tokume_). Design: notes/design/2026-12-07-ayarlar-alt-sayfalar.md.
//!
//! The names are the Turkish source texts, translated where they are drawn (`crate::i18n::t`), as the old page list was.

use rf_ui::IconName as L;

use crate::settings_view::Page;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cat {
    Overview,
    Windows,
    Appearance,
    Tabs,
    Files,
    ContextMenu,
    Input,
    Search,
    Look,
    Advanced,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sub {
    Overview,
    GeneralLanguage,
    GeneralStartup,
    GeneralBackup,
    AppearanceTheme,
    AppearanceGlass,
    AppearanceText,
    AppearanceWindow,
    AppearanceBars,
    AppearanceSidebar,
    AppearanceHome,
    TabsOpening,
    Tabs,
    TwinPane,
    FilesView,
    FilesLayout,
    FilesBehaviour,
    FilesDelete,
    FilesCopy,
    FilesArchives,
    FilesSizes,
    FilesPreview,
    Tags,
    Aliases,
    FileTypes,
    ContextMenu,
    Shortcuts,
    Scrolling,
    HyperSearch,
    FileSearch,
    WindowsExplorer,
    WindowsStartup,
    WindowsDialogs,
    LookWindow,
    LookContent,
    Organizer,
    Performance,
    Developer,
    Diagnostics,
    Privacy,
    About,
}

/// The categories, in the order of the list: icon and name.
/// (General is gone since M22, design 6.5: its pages went to System, Tabs and windows, About and help, and Look and feel.)
pub const CATS: [(Cat, L, &str); 11] = [
    // (design 1.H, 4.10, M26: where Settings opens the first time; the most asked settings, the last changes and the features, no
    // setting of its own)
    (Cat::Overview, L::Grid2x2, "Genel bakış"),
    // (design 1.1, M14: what was "Windows ile bütünleşme" under the Dock, and the start and background switches of General: asked
    // first and most, R1, and the old page was named after the Dock and shell, not after Explorer, I1537)
    (Cat::Windows, L::AppWindow, "rustyfiles ve Windows"),
    (Cat::Appearance, L::Palette, "Görünüm"),
    // (design 2.2: FAQ #13, people asked for "new window" and "separate windows", and looked for them under General)
    (Cat::Tabs, L::PanelTop, "Sekmeler ve pencereler"),
    (Cat::Files, L::Folder, "Dosyalar"),
    (Cat::ContextMenu, L::Menu, "Sağ tık menüsü"),
    (Cat::Input, L::Keyboard, "Klavye ve fare"),
    (Cat::Search, L::Search, "Arama"),
    // (design 2.2, M19: people think "preview" or "Space", not "DirectLook", FAQ #14; the Files category's preview pane moved in)
    (Cat::Look, L::Eye, "Önizlemeler"),
    // (design 2.2, M21: "General" and "Advanced" were junk drawers, and people looked in both for updates and backup; System holds
    // what is about the program on this PC, About and help the program itself and the help)
    (Cat::Advanced, L::Wrench, "Sistem"),
    (Cat::About, L::Info, "Hakkında ve yardım"),
];

/// A sub-page: its icon, name and one line on what is in it (the search reads the line). `ready`: it has its settings already (the pages
/// are split one by one; a sub-page that is not ready yet is not listed).
#[derive(Debug)]
pub struct SubInfo {
    pub sub: Sub,
    pub cat: Cat,
    pub icon: L,
    pub name: &'static str,
    pub blurb: &'static str,
    pub ready: bool,
}

impl SubInfo {
    /// The page's name as shown. Turkish source text, translated where it is drawn. (The Dock's island pages were "top" and "bottom"
    /// with the Dock on the right edge of the screen, discussion 1594; they are named by what is on them now, design 2.2, M16.)
    pub fn shown_name(&self) -> &'static str {
        self.name
    }
}

const fn s(sub: Sub, cat: Cat, icon: L, name: &'static str, blurb: &'static str, ready: bool) -> SubInfo {
    SubInfo { sub, cat, icon, name, blurb, ready }
}

/// Every sub-page, in the order its category lists them.
pub static SUBS: [SubInfo; 41] = [
    s(Sub::Overview, Cat::Overview, L::Grid2x2, "Genel bakış", "En çok sorulan ayarlar, son değişiklikler ve özellikler", true),
    s(Sub::WindowsExplorer, Cat::Windows, L::FolderOpen, "Dosya Gezgini'nin yerine", "Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın ya da Explorer kalsın", true),
    s(Sub::WindowsStartup, Cat::Windows, L::Power, "Açılış ve arka plan", "Windows ile başlatma, pencere kapanınca arka planda çalışma", true),
    s(Sub::WindowsDialogs, Cat::Windows, L::AppWindow, "Aç ve Kaydet pencereleri", "Diğer programların Aç, Kaydet ve klasör seçme pencereleri", true),
    s(Sub::AppearanceTheme, Cat::Appearance, L::Palette, "Tema ve renkler", "Açık ve koyu tema, vurgu rengi, arka plan, simge teması", true),
    // the one home for "glass" (design 1.2.2, M15; FAQ #2: about thirty answers each had to name three or four switches on two
    // categories, the window's material under Theme and the Dock's solid background under the Dock)
    s(Sub::AppearanceGlass, Cat::Appearance, L::Sparkles, "Cam ve saydamlık", "HyperGlass, Mica ve düz arka planlar; ekran görüntülerinde ne görünür", true),
    // (design 1.2.3, M22: the five "compact" places were on three pages; three meet here with the font and the text size)
    s(Sub::AppearanceText, Cat::Appearance, L::Type, "Yazı ve sıklık", "Yazı tipi, yazı boyutu ve ne kadar sık", true),
    s(Sub::AppearanceWindow, Cat::Appearance, L::AppWindow, "Pencere", "Animasyonlar, menüler, Dosya Gezgini görünümü, durum çubuğu, Windows simgeleri", true),
    s(Sub::AppearanceBars, Cat::Appearance, L::PanelTop, "Araç ve adres çubuğu", "Araç çubuğunun düğmeleri ve sırası, adres çubuğu", true),
    s(Sub::AppearanceSidebar, Cat::Appearance, L::PanelLeft, "Kenar çubuğu", "Bölümler, sürücüler, klasör ağacı, satır yoğunluğu", true),
    s(Sub::AppearanceHome, Cat::Appearance, L::House, "Ana Sayfa", "Ana Sayfa'nın bölümleri", true),
    // (design 1.5.1, M18: what opens where, from General's startup page, Behaviour and the Tabs page; FAQ #13, about fifteen people)
    s(Sub::TabsOpening, Cat::Tabs, L::AppWindow, "Klasör ve pencere açma", "Yeni sekme mi yeni pencere mi, açılışta ne açılır", true),
    s(Sub::Tabs, Cat::Tabs, L::PanelTop, "Sekmeler", "Yeni sekme, son sekme kapanınca, sekme görünümü", true),
    s(Sub::TwinPane, Cat::Tabs, L::Columns2, "Çift bölme", "İki bölme, yönü ve kapanınca ne olacağı", true),
    // (design 2.2: "Display" was one word with its own "Appearance" heading and the Appearance category, and "Behaviour" said
    // nothing of what is on the page)
    s(Sub::FilesView, Cat::Files, L::Folder, "Listede görünenler", "Gizli öğeler, uzantılar, küçük resimler", true),
    s(Sub::FilesLayout, Cat::Files, L::LayoutGrid, "Düzen ve sıralama", "Varsayılan düzen, sıralama, gruplama, sütunlar", true),
    s(Sub::FilesBehaviour, Cat::Files, L::MousePointerClick, "Tıklama ve seçme", "Tek tıklama, klasörde yazmak, seçim", true),
    s(Sub::FilesDelete, Cat::Files, L::Trash, "Silme ve adlandırma", "Silme onayı, Geri Dönüşüm Kutusu, yeniden adlandırma", true),
    // (it holds what was General › "İşlemler ve bildirimler" too, design 1.4.5: people were sent to the wrong page for the
    // transfer progress, faq-discord §1.22)
    s(Sub::FilesCopy, Cat::Files, L::Copy, "Kopyalama ve taşıma", "Sürükle-bırak, kopyalama motoru, ilerleme ve bildirimler", true),
    s(Sub::FilesArchives, Cat::Files, L::FileArchive, "Arşivler", "Arşivleri açma, sıkıştırma ve çıkarma", true),
    s(Sub::FilesSizes, Cat::Files, L::HardDrive, "Klasör boyutları", "Klasörlerin toplam boyutu, üzerine gelince, önizlemede, Everything", true),
    s(Sub::Tags, Cat::Files, L::Tag, "Etiketler", "Etiketlerin adları ve renkleri", true),
    s(Sub::Aliases, Cat::Files, L::Bookmark, "Takma adlar", "Klasörlere kısa adlar", true),
    s(Sub::FileTypes, Cat::Files, L::FileType, "Dosya türleri", "Hangi dosyanın hangi programla açılacağı", true),
    s(Sub::ContextMenu, Cat::ContextMenu, L::Menu, "Sağ tık menüsü", "Menüdeki komutlar ve menünün davranışı", true),
    // (design 1.9, M20: the keys of rustyfiles' windows apart from the ones that work everywhere, which were on three pages; and the
    // mouse's page has what Ctrl+wheel and a pinch do, from Layout and sorting)
    s(Sub::Shortcuts, Cat::Input, L::Keyboard, "rustyfiles'taki kısayollar", "Klavye kısayolları, komut paleti, Total Commander tuşları", true),
    s(Sub::Scrolling, Cat::Input, L::Mouse, "Fare ve dokunmatik yüzey", "Akıcı kaydırma, Ctrl+tekerlek, sıkıştırma", true),
    s(Sub::HyperSearch, Cat::Search, L::Search, "HyperSearch", "Her yerden arama: kısayolu, web araması, yer imleri", true),
    s(Sub::FileSearch, Cat::Search, L::FileSearch, "Klasörlerde arama", "Windows Arama dizini, rustyfiles'ın ad dizini, dizine alınan diskler ve klasörler", true),
    s(Sub::FilesPreview, Cat::Look, L::PanelRight, "Önizleme paneli", "Yeri ve gösterdiği bilgiler", true),
    s(Sub::LookWindow, Cat::Look, L::Eye, "Boşlukla önizleme (DirectLook)", "DirectLook'u açma, penceresi ve davranışı", true),
    // (DirectLook's Content and Files to preview, nine rows, as one page; "İçerik" was one word with Properties' "Contains")
    s(Sub::LookContent, Cat::Look, L::FileText, "DirectLook'un gösterdikleri", "Resim zemini, videolar, metin, önizlenecek dosyalar", true),
    s(Sub::Organizer, Cat::Files, L::WandSparkles, "Dosya düzenleyici", "Klasörleri kurallarla düzenleme", true),
    // System (design 1.11, M21): General's language and backup, the updates from About, Advanced's pages; the speed test is a part
    // of Diagnostics, the thumbnail cache of Performance, and "Developer" was named for what it held, the terminal and the editor
    s(Sub::GeneralLanguage, Cat::Advanced, L::Languages, "Dil ve bölge", "Arayüzün dili, tarih ve boyut biçimi", true),
    s(Sub::GeneralBackup, Cat::Advanced, L::Archive, "Yedekleme ve sıfırlama", "Ayarları dışa ve içe aktarma, ayar dosyası, tümünü sıfırlama", true),
    s(Sub::Performance, Cat::Advanced, L::Gauge, "Performans", "Çizim yöntemi, küçük resim önbelleği", true),
    s(Sub::Developer, Cat::Advanced, L::Code, "Araçlar", "Terminal, metin düzenleyici, kod düzenleyici, Git", true),
    s(Sub::Diagnostics, Cat::Advanced, L::FileText, "Tanılama", "Günlük dosyası, bu bilgisayarda hız testi", true),
    s(Sub::Privacy, Cat::Advanced, L::Lock, "Gizlilik özeti", "Veri okuyan ya da gönderen her şey, bir bakışta", true),
    s(Sub::About, Cat::About, L::Info, "Hakkında", "Sürüm, bağlantılar, lisanslar", true),
    s(Sub::GeneralStartup, Cat::About, L::Lightbulb, "Yardım ve ipuçları", "Hızlı kurulum, öneriler, yenilikler, kayıt klasörü", true),
];

pub fn info(sub: Sub) -> &'static SubInfo {
    SUBS.iter().find(|i| i.sub == sub).expect("every Sub is in SUBS")
}

/// The category a sub-page is in.
pub fn cat_of(sub: Sub) -> Cat {
    info(sub).cat
}

/// Whether a sub-page has something on this system: every page that is left does.
pub fn on_this_system(_sub: Sub) -> bool {
    true
}

/// A category's sub-pages that are ready, in order.
pub fn subs(cat: Cat) -> Vec<&'static SubInfo> {
    SUBS.iter().filter(|i| i.cat == cat && i.ready && on_this_system(i.sub)).collect()
}

/// Where Settings stands: a category and a sub-page in it. `sub` is `None` only for a category with no sub-page on this system,
/// which the list does not show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub cat: Cat,
    pub sub: Option<Sub>,
}

impl Place {
    pub fn sub(sub: Sub) -> Place {
        Place { cat: cat_of(sub), sub: Some(sub) }
    }
    /// A category: its first sub-page (there is no list of cards to stand on any more).
    pub fn cat(cat: Cat) -> Place {
        Place { cat, sub: subs(cat).first().map(|i| i.sub) }
    }
}

/// The place the old flat page is drawn on while the pages are split (and what a caller that still names a `Page` opens).
pub fn from_old(page: Page) -> Place {
    Place::sub(match page {
        Page::General => Sub::GeneralLanguage,
        Page::Appearance => Sub::AppearanceTheme,
        Page::Layout => Sub::FilesLayout,
        Page::Files => Sub::FilesView,
        Page::FileTypes => Sub::FileTypes,
        Page::Actions => Sub::Shortcuts,
        Page::Tags => Sub::Tags,
        Page::Look => Sub::LookWindow,
        Page::Search => Sub::HyperSearch,
        Page::Advanced => Sub::Performance,
        Page::Organizer => Sub::Organizer,
        Page::About => Sub::About,
    })
}

/// What a `--settings=` argument asks for (design 4.13): a place (`None`: Settings where it was last, for `--settings=` alone) and
/// the id of a row on it to mark (`#id`, a field's name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub place: Option<Place>,
    pub id: Option<String>,
}

/// The place `--settings=<address>#<id>` opens. The addresses of the new layout (`dock/start`, `system/backup`) are read first,
/// then the old `category/sub` pairs, then the bare names, old and new; the old ones keep opening what they opened (the Dock's
/// Settings button, DirectLook's, the tray menu, links people keep and support answers). An unknown name opens DirectLook's page,
/// what the argument was first made for.
///
/// WHY `#id` first (review F7): the id is split off before the name is lowercased, and kept as typed. Ids are field names, already
/// lower case; lowercasing the whole argument first would have made a wrong id look right.
pub fn place_from_arg(arg: &str) -> Target {
    let (name, id) = match arg.split_once('#') {
        Some((name, id)) => (name, Some(id.trim()).filter(|id| !id.is_empty()).map(str::to_string)),
        None => (arg, None),
    };
    let name = name.trim().to_ascii_lowercase();
    let place = (!name.is_empty()).then(|| place_of_name(&name));
    Target { place, id }
}

/// The place an address names (lower case, no `#id`).
fn place_of_name(name: &str) -> Place {
    use crate::settings_spec::Page as New;
    // the new layout's own addresses, each opening the sub-page that draws that page's rows until it moves (design 5.1)
    if let Some(page) = New::ALL.iter().find(|p| p.address() == name) {
        return Place::sub(drawn_on(*page));
    }
    // an old pair whose page moved whole, or whose rows went to a page of their own (design 4.13): the new page
    if let Some(&(_, sub)) = MOVED.iter().find(|m| m.0 == name) {
        return Place::sub(sub);
    }
    if let Some((cat, sub)) = name.split_once('/') {
        if let Some(i) = SUBS.iter().find(|i| arg_of(i.sub) == sub && arg_of_cat(i.cat) == cat) {
            return Place::sub(i.sub);
        }
    }
    match name {
        // (the speed test is a part of Diagnostics since M21, design 1.11)
        "speed" => Place::sub(Sub::Diagnostics),
        // (General is gone, design 6.5: its address is the Overview's)
        "general" => Place::sub(drawn_on(New::Overview)),
        "appearance" => Place::cat(Cat::Appearance),
        "filetypes" => Place::sub(Sub::FileTypes),
        "hypersearch" => Place::sub(Sub::HyperSearch),
        "advanced" => Place::cat(Cat::Advanced),
        "about" => Place::sub(Sub::About),
        // (DirectLook's own "Settings": its page, as before the categories)
        "directlook" => Place::sub(Sub::LookWindow),
        // (the Overview's other name)
        "home" => Place::sub(drawn_on(New::Overview)),
        other => {
            // an old category's own name: its first page
            if let Some(c) = CATS.iter().find(|c| arg_of_cat(c.0) == other) {
                return Place::cat(c.0);
            }
            // a new category's name: its first page (`windows`, `preview`, `system`)
            let prefix = format!("{other}/");
            New::ALL.iter().find(|p| p.address().starts_with(&prefix)).map_or(Place::sub(Sub::LookWindow), |p| Place::sub(drawn_on(*p)))
        }
    }
}

/// Old `category/sub` pairs that open another sub-page now (design 4.13): `shell/integration` was split into the Windows category's
/// pages, and `general/startup`'s start and background switches went to "Açılış ve arka plan" (M14); what opens at the start went
/// to Tabs and windows › "Klasör ve pencere açma" (`tabs/opening`, M18), and only the tips are left on General's startup page.
/// General's "İşlemler ve bildirimler" is a group of Copy and move now (M17). DirectLook's category is Previews (`preview`, M19), with
/// the preview pane from Files and DirectLook's two last pages as one. General's language and backup pages and Advanced's pages are
/// System's now (`system`, M21), with the speed test inside Diagnostics; its seasonal page is Look and feel's Decorations (M22).
pub(crate) const MOVED: &[(&str, Sub)] = &[
    ("shell/integration", Sub::WindowsExplorer),
    ("general/startup", Sub::WindowsStartup),
    ("general/operations", Sub::FilesCopy),
    ("files/preview", Sub::FilesPreview),
    ("directlook/window", Sub::LookWindow),
    ("directlook/content", Sub::LookContent),
    ("directlook/files", Sub::LookContent),
    ("general/language", Sub::GeneralLanguage),
    ("general/backup", Sub::GeneralBackup),
    ("advanced/performance", Sub::Performance),
    ("advanced/developer", Sub::Developer),
    ("advanced/diagnostics", Sub::Diagnostics),
    ("advanced/speed", Sub::Diagnostics),
];

/// The sub-page that draws a page of the new layout today, so that its address opens it before the page itself is built (design
/// 5.1: the old sub-pages keep drawing the window until each page moves over; the test holds this against the placement table).
/// A page that holds no setting yet (the Overview, Privacy at a glance) opens where its category, or Settings, starts.
pub fn drawn_on(page: crate::settings_spec::Page) -> Sub {
    use crate::settings_spec::Page as P;
    match page {
        P::Overview => Sub::Overview,
        P::WindowsExplorer => Sub::WindowsExplorer,
        P::WindowsStartup => Sub::WindowsStartup,
        P::WindowsDialogs => Sub::WindowsDialogs,
        P::TabsOpening => Sub::TabsOpening,
        P::AppearanceTheme => Sub::AppearanceTheme,
        P::AppearanceText => Sub::AppearanceText,
        P::AppearanceGlass => Sub::AppearanceGlass,
        P::AppearanceWindow => Sub::AppearanceWindow,
        P::AppearanceBars => Sub::AppearanceBars,
        P::AppearanceSidebar => Sub::AppearanceSidebar,
        P::AppearanceHome => Sub::AppearanceHome,
        P::FilesView => Sub::FilesView,
        P::FilesLayout => Sub::FilesLayout,
        P::FilesBehaviour => Sub::FilesBehaviour,
        P::FilesDelete => Sub::FilesDelete,
        P::FilesCopy => Sub::FilesCopy,
        P::FilesArchives => Sub::FilesArchives,
        P::FilesSizes => Sub::FilesSizes,
        P::FilesTags => Sub::Tags,
        P::FilesAliases => Sub::Aliases,
        P::FilesTypes => Sub::FileTypes,
        P::Tabs => Sub::Tabs,
        P::DualPane => Sub::TwinPane,
        P::ContextMenu => Sub::ContextMenu,
        P::PreviewPane => Sub::FilesPreview,
        P::DirectLook => Sub::LookWindow,
        P::DirectLookContent => Sub::LookContent,
        P::HyperSearch => Sub::HyperSearch,
        P::SearchFiles => Sub::FileSearch,
        P::Shortcuts => Sub::Shortcuts,
        P::Mouse => Sub::Scrolling,
        P::Organizer => Sub::Organizer,
        P::Language => Sub::GeneralLanguage,
        P::Privacy => Sub::Privacy,
        // (Quick setup and the tips, what General's startup page had left since M18, and the help rows of About: M21)
        P::Help => Sub::GeneralStartup,
        P::About => Sub::About,
        P::Backup => Sub::GeneralBackup,
        P::Performance => Sub::Performance,
        P::Tools => Sub::Developer,
        P::Diagnostics => Sub::Diagnostics,
    }
}

/// A category's name in `--settings=` arguments.
pub fn arg_of_cat(cat: Cat) -> &'static str {
    match cat {
        Cat::Overview => "overview",
        Cat::Windows => "windows",
        Cat::Appearance => "appearance",
        Cat::Tabs => "tabs",
        Cat::Files => "files",
        Cat::ContextMenu => "contextmenu",
        Cat::Input => "input",
        Cat::Search => "search",
        Cat::Look => "preview",
        Cat::Advanced => "system",
        Cat::About => "about",
    }
}

/// A sub-page's name in `--settings=` arguments (after its category's and a `/`).
pub fn arg_of(sub: Sub) -> &'static str {
    match sub {
        Sub::Overview => "overview",
        Sub::GeneralLanguage => "language",
        Sub::GeneralStartup => "help",
        Sub::GeneralBackup => "backup",
        Sub::AppearanceTheme => "theme",
        Sub::AppearanceGlass => "glass",
        Sub::AppearanceText => "text",
        Sub::AppearanceWindow => "window",
        Sub::AppearanceBars => "bars",
        Sub::AppearanceSidebar => "sidebar",
        Sub::AppearanceHome => "home",
        Sub::TabsOpening => "opening",
        Sub::Tabs => "tabs",
        Sub::TwinPane => "twinpane",
        Sub::FilesView => "view",
        Sub::FilesLayout => "layout",
        Sub::FilesBehaviour => "behaviour",
        Sub::FilesDelete => "delete",
        Sub::FilesCopy => "copy",
        Sub::FilesArchives => "archives",
        Sub::FilesSizes => "sizes",
        Sub::FilesPreview => "pane",
        Sub::Tags => "tags",
        Sub::Aliases => "aliases",
        Sub::FileTypes => "filetypes",
        Sub::ContextMenu => "contextmenu",
        Sub::Shortcuts => "shortcuts",
        Sub::Scrolling => "scrolling",
        Sub::HyperSearch => "hypersearch",
        Sub::FileSearch => "files",
        Sub::WindowsExplorer => "explorer",
        Sub::WindowsStartup => "startup",
        Sub::WindowsDialogs => "dialogs",
        Sub::LookWindow => "directlook",
        Sub::LookContent => "content",
        Sub::Organizer => "organizer",
        Sub::Performance => "performance",
        Sub::Developer => "tools",
        Sub::Diagnostics => "diagnostics",
        Sub::Privacy => "privacy",
        Sub::About => "about",
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn the_dock_and_desktop_pages_are_left_out_on_linux_only() {
        let shell: Vec<Sub> = subs(Cat::Shell).iter().map(|i| i.sub).collect();
        for sub in [Sub::DockGeneral, Sub::DockLook, Sub::DockLeft, Sub::DockMiddle, Sub::DockRight, Sub::DockAltTab, Sub::Desktop] {
            assert_eq!(shell.contains(&sub), !cfg!(target_os = "linux"), "{sub:?}");
        }
        // (the Windows pages are a category of their own on every system: setting the default file manager works on Linux too)
        let windows: Vec<Sub> = subs(Cat::Windows).iter().map(|i| i.sub).collect();
        assert_eq!(windows, [Sub::WindowsExplorer, Sub::WindowsStartup, Sub::WindowsDialogs]);
    }

    /// Previews (design 1.7, M19): the preview pane from Files and DirectLook's pages, its two last ones as one; DirectLook's own
    /// "Settings" and the old addresses still open its page.
    #[test]
    fn previews_hold_the_pane_and_directlooks_pages() {
        let previews: Vec<Sub> = subs(Cat::Look).iter().map(|i| i.sub).collect();
        assert_eq!(previews, [Sub::FilesPreview, Sub::LookWindow, Sub::LookContent]);
        assert!(!subs(Cat::Files).iter().any(|i| i.sub == Sub::FilesPreview));
        for (arg, sub) in [("preview", Sub::FilesPreview), ("files/preview", Sub::FilesPreview), ("directlook", Sub::LookWindow), ("directlook/files", Sub::LookContent), ("preview/content", Sub::LookContent)] {
            assert_eq!(place_from_arg(arg).place, Some(Place::sub(sub)), "--settings={arg}");
        }
    }

    #[test]
    fn a_category_is_its_first_page() {
        // no list of cards (design 6.5): a category's place is its first sub-page, and nothing is above a sub-page
        for (cat, _, _) in CATS {
            assert_eq!(Place::cat(cat).sub, subs(cat).first().map(|i| i.sub), "{cat:?}");
            assert_eq!(Place::cat(cat).cat, cat);
        }
        assert_eq!(Place::cat(Cat::Files), Place::sub(Sub::FilesView));
    }


    /// The pages of the new layout that hold no setting yet (nothing a page reset lists is placed on them): their address opens
    /// where their category, or Settings, starts.
    const HOLD_NOTHING_YET: [crate::settings_spec::Page; 4] = {
        use crate::settings_spec::Page as P;
        [P::Overview, P::Privacy, P::About, P::AddonInalterm]
    };

    /// Whether the rows of an old sub-page go to a new page (the sub-page draws that page, so the page's fields are reset there:
    /// `settings_reset::fields_on`, from the registry since M25), or the page holds nothing yet.
    fn holds(sub: Sub, page: crate::settings_spec::Page) -> bool {
        drawn_on(page) == sub || HOLD_NOTHING_YET.contains(&page)
    }

    /// The sub-pages the redesign made, or moved to a category it renamed (5.1, M14 on): their pair is their new address, no old
    /// argument (the old ones that named the moved pages are in `MOVED`).
    const NEW_SUBS: [Sub; 28] = [
        Sub::Overview,
        Sub::WindowsExplorer,
        Sub::WindowsStartup,
        Sub::WindowsDialogs,
        Sub::AppearanceGlass,
        Sub::DockLook,
        Sub::DockAltTab,
        Sub::TabsOpening,
        Sub::FilesPreview,
        Sub::LookWindow,
        Sub::LookContent,
        Sub::ShortcutsGlobal,
        Sub::GeneralLanguage,
        Sub::GeneralBackup,
        Sub::GeneralStartup,
        Sub::Updates,
        Sub::Performance,
        Sub::Admin,
        Sub::Developer,
        Sub::Diagnostics,
        Sub::Privacy,
        Sub::AppearanceText,
        Sub::GeneralSeasonal,
        Sub::AddonHyperDownload,
        Sub::AddonHyperTask,
        Sub::AddonInalterm,
        Sub::AddonHypersnip,
        Sub::AddonHyperdrive,
    ];
    /// The categories it made, or gave a new address (`directlook` is `preview` since M19; the old name still opens DirectLook).
    const NEW_CATS: [Cat; 4] = [Cat::Overview, Cat::Windows, Cat::Look, Cat::Advanced];

    /// Design 4.13's table of old arguments, line by line: the old argument, the address that names its place now, the sub-page it
    /// opens while that place is still drawn by the old code, and whether it named a whole category (then the new address is the
    /// first page of the category that replaced it).
    const OLD_ARGS: &[(&str, &str, Sub, bool)] = &[
        // (General's own name opens the Overview since it is built, M26; it opened where Settings starts before)
        ("general", "overview", Sub::Overview, true),
        ("general/language", "system/language", Sub::GeneralLanguage, false),
        ("general/startup", "windows/startup", Sub::WindowsStartup, false),
        ("general/operations", "files/copy", Sub::FilesCopy, false),
        ("general/backup", "system/backup", Sub::GeneralBackup, false),
        ("general/seasonal", "appearance/decorations", Sub::GeneralSeasonal, false),
        ("appearance", "appearance/theme", Sub::AppearanceTheme, true),
        ("appearance/theme", "appearance/theme", Sub::AppearanceTheme, false),
        ("appearance/window", "appearance/window", Sub::AppearanceWindow, false),
        ("appearance/bars", "appearance/bars", Sub::AppearanceBars, false),
        ("appearance/sidebar", "appearance/sidebar", Sub::AppearanceSidebar, false),
        ("appearance/home", "appearance/home", Sub::AppearanceHome, false),
        ("tabs", "tabs/opening", Sub::TabsOpening, true),
        ("tabs/tabs", "tabs/tabs", Sub::Tabs, false),
        ("tabs/twinpane", "tabs/dualpane", Sub::TwinPane, false),
        ("files", "files/view", Sub::FilesView, true),
        ("files/view", "files/view", Sub::FilesView, false),
        ("files/layout", "files/layout", Sub::FilesLayout, false),
        ("files/behaviour", "files/behaviour", Sub::FilesBehaviour, false),
        ("files/delete", "files/delete", Sub::FilesDelete, false),
        ("files/copy", "files/copy", Sub::FilesCopy, false),
        ("files/archives", "files/archives", Sub::FilesArchives, false),
        ("files/sizes", "files/sizes", Sub::FilesSizes, false),
        ("files/tags", "files/tags", Sub::Tags, false),
        ("files/aliases", "files/aliases", Sub::Aliases, false),
        ("files/filetypes", "files/filetypes", Sub::FileTypes, false),
        ("files/preview", "preview/pane", Sub::FilesPreview, false),
        ("filetypes", "files/filetypes", Sub::FileTypes, false),
        ("contextmenu", "contextmenu", Sub::ContextMenu, true),
        ("contextmenu/contextmenu", "contextmenu", Sub::ContextMenu, false),
        ("input", "input/shortcuts", Sub::Shortcuts, true),
        ("input/shortcuts", "input/shortcuts", Sub::Shortcuts, false),
        ("input/scrolling", "input/mouse", Sub::Scrolling, false),
        ("input/hypermouse", "input/hypermouse", Sub::HyperMouse, false),
        ("search", "search/hypersearch", Sub::HyperSearch, true),
        ("search/hypersearch", "search/hypersearch", Sub::HyperSearch, false),
        ("search/files", "search/files", Sub::FileSearch, false),
        ("hypersearch", "search/hypersearch", Sub::HyperSearch, false),
        ("shell", "dock/dock", Sub::DockGeneral, true),
        ("dock", "dock/dock", Sub::DockGeneral, false),
        ("shell/dock", "dock/dock", Sub::DockGeneral, false),
        ("shell/dockleft", "dock/start", Sub::DockLeft, false),
        ("shell/dockmiddle", "dock/apps", Sub::DockMiddle, false),
        ("shell/dockright", "dock/tray", Sub::DockRight, false),
        ("shell/desktop", "dock/desktop", Sub::Desktop, false),
        ("shell/integration", "windows/explorer", Sub::WindowsExplorer, false),
        ("directlook", "preview/directlook", Sub::LookWindow, false),
        ("directlook/window", "preview/directlook", Sub::LookWindow, false),
        ("directlook/content", "preview/content", Sub::LookContent, false),
        ("directlook/files", "preview/content", Sub::LookContent, false),
        ("addons", "addons/store", Sub::Addons, true),
        ("addons/addons", "addons/store", Sub::Addons, false),
        ("addons/ferry", "addons/ferry", Sub::Ferry, false),
        ("addons/organizer", "addons/organizer", Sub::Organizer, false),
        ("advanced", "system/language", Sub::GeneralLanguage, true),
        ("advanced/performance", "system/performance", Sub::Performance, false),
        ("advanced/admin", "system/permissions", Sub::Admin, false),
        ("advanced/developer", "system/tools", Sub::Developer, false),
        ("advanced/diagnostics", "system/diagnostics", Sub::Diagnostics, false),
        ("speed", "system/diagnostics#action:speed_test", Sub::Diagnostics, false),
        ("advanced/speed", "system/diagnostics#action:speed_test", Sub::Diagnostics, false),
        ("about", "about/about", Sub::About, true),
        ("about/about", "about/about", Sub::About, false),
    ];

    /// Guard 9 of the design (5.2), the whole table of 4.13: every old argument still opens what it opened, the address that
    /// replaces it names a page its rows go to, and that address opens a sub-page whose rows go to that page.
    #[test]
    fn every_old_argument_opens_the_page_that_holds_what_it_held() {
        use crate::settings_spec::Page as New;
        // (every old pair is in the table, and every old name the parser knows; the pages the redesign made have no old pair, their
        // pair is their new address)
        for i in SUBS.iter().filter(|i| !NEW_SUBS.contains(&i.sub)) {
            let pair = format!("{}/{}", arg_of_cat(i.cat), arg_of(i.sub));
            assert!(OLD_ARGS.iter().any(|l| l.0 == pair), "{pair} is not in the table");
        }
        for (cat, _, _) in CATS.iter().filter(|c| !NEW_CATS.contains(&c.0)) {
            assert!(OLD_ARGS.iter().any(|l| l.0 == arg_of_cat(*cat)), "{} is not in the table", arg_of_cat(*cat));
        }
        // (and each is a page of the new layout, opened by its address)
        for sub in NEW_SUBS {
            let page = New::ALL.iter().copied().find(|p| drawn_on(*p) == sub).unwrap_or_else(|| panic!("{sub:?} draws no page"));
            assert_eq!(place_from_arg(page.address()).place, Some(Place::sub(sub)), "{}", page.address());
        }
        for (old, new, now, whole) in OLD_ARGS.iter().copied() {
            // (the Dock's pages on Linux: left out of the list, opened as their category by `open_place`)
            if on_this_system(now) {
                assert_eq!(place_from_arg(old), Target { place: Some(Place::sub(now)), id: None }, "--settings={old}");
            }
            // (spelt with capitals and spaces, as a person types it into a shortcut)
            assert_eq!(place_from_arg(&format!(" {} ", old.to_uppercase())).place, place_from_arg(old).place, "{old} in capitals");
            let addr = new.split('#').next().unwrap();
            let page = New::ALL.iter().copied().find(|p| p.address() == addr).unwrap_or_else(|| panic!("{new} is no address"));
            if whole {
                let cat = addr.split('/').next().unwrap();
                let first = New::ALL.iter().copied().find(|p| p.address() == cat || p.address().starts_with(&format!("{cat}/"))).unwrap();
                assert_eq!(page, first, "{old} named a category: {new} is to be its successor's first page");
                assert_eq!(Place::sub(now), Place::cat(cat_of(now)), "{old} named a category: it opens that category's first page");
            } else {
                assert!(holds(now, page), "{old}: what {now:?} holds does not go to {new}");
            }
            let opened = place_from_arg(new).place.and_then(|p| p.sub).unwrap();
            assert!(holds(opened, page), "{new} opens {opened:?}, whose rows do not go to that page");
        }
    }


}

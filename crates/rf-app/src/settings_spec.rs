//! The settings registry of the redesign (notes/settings-redesign/design.md, section 4.1): what every setting is and where it
//! lives, as data the pages, the search, the resets and the tests can all read, so they stop drifting apart.
//!
//! It is built step by step (design 5.1). This first step holds the placement table only: every field of `struct Settings` with
//! the page that becomes its one home in the new layout and what it is there (design section 1, as data). No page reads it yet;
//! the test below holds it against the struct, so a new field fails until it is placed, and against the reset lists of
//! `settings_reset`, so a field cannot be bookkeeping in one place and a setting in another.
//!
//! It also holds what a row needs before it does anything and how a row that does nothing is drawn (design 4.5). They were the
//! Dock page's own and moved here unchanged (step M1), so every page can use them as it moves onto the registry.

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ClipboardItem, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use rf_ui::{FluentBuilder as _, h_flex};

use crate::settings::Settings;
use crate::settings_view::switch;
use crate::t;
use crate::theme::Palette;

/// The pages of the new layout (design section 1, "Categories and pages"), in the order of the left list. The old
/// `settings_nav::Sub` keeps drawing the window until each page moves over (design 5.1).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Overview,
    WindowsExplorer,
    WindowsStartup,
    WindowsDialogs,
    AppearanceTheme,
    AppearanceGlass,
    AppearanceText,
    AppearanceWindow,
    AppearanceBars,
    AppearanceSidebar,
    AppearanceHome,
    FilesView,
    FilesLayout,
    FilesBehaviour,
    FilesDelete,
    FilesCopy,
    FilesArchives,
    FilesSizes,
    FilesTags,
    FilesAliases,
    FilesTypes,
    TabsOpening,
    Tabs,
    DualPane,
    ContextMenu,
    PreviewPane,
    DirectLook,
    DirectLookContent,
    HyperSearch,
    SearchFiles,
    Shortcuts,
    Mouse,
    Organizer,
    Language,
    Backup,
    Performance,
    Tools,
    Diagnostics,
    Privacy,
    About,
    Help,
}

#[cfg_attr(not(test), allow(dead_code))]
impl Page {
    pub(crate) const ALL: [Page; 41] = [
        Page::Overview,
        Page::WindowsExplorer, Page::WindowsStartup, Page::WindowsDialogs,
        Page::AppearanceTheme, Page::AppearanceGlass, Page::AppearanceText, Page::AppearanceWindow, Page::AppearanceBars,
        Page::AppearanceSidebar, Page::AppearanceHome, 
        Page::FilesView, Page::FilesLayout, Page::FilesBehaviour, Page::FilesDelete, Page::FilesCopy, Page::FilesArchives,
        Page::FilesSizes, Page::FilesTags, Page::FilesAliases, Page::FilesTypes,
        Page::TabsOpening, Page::Tabs, Page::DualPane,
        Page::ContextMenu,
        Page::PreviewPane, Page::DirectLook, Page::DirectLookContent,
        Page::HyperSearch, Page::SearchFiles,
        Page::Shortcuts, Page::Mouse, 
        Page::Organizer,
        Page::Language, Page::Backup, Page::Performance, Page::Tools, Page::Diagnostics,
        Page::Privacy,
        Page::About, Page::Help,
    ];

    /// The page's address, `category/page`, as `--settings=` and "Copy link" will take it (design 4.13). An add-on's page is
    /// under its id in `addons.json`.
    pub(crate) fn address(self) -> &'static str {
        match self {
            Page::Overview => "overview",
            Page::WindowsExplorer => "windows/explorer",
            Page::WindowsStartup => "windows/startup",
            Page::WindowsDialogs => "windows/dialogs",
            Page::AppearanceTheme => "appearance/theme",
            Page::AppearanceGlass => "appearance/glass",
            Page::AppearanceText => "appearance/text",
            Page::AppearanceWindow => "appearance/window",
            Page::AppearanceBars => "appearance/bars",
            Page::AppearanceSidebar => "appearance/sidebar",
            Page::AppearanceHome => "appearance/home",
            Page::FilesView => "files/view",
            Page::FilesLayout => "files/layout",
            Page::FilesBehaviour => "files/behaviour",
            Page::FilesDelete => "files/delete",
            Page::FilesCopy => "files/copy",
            Page::FilesArchives => "files/archives",
            Page::FilesSizes => "files/sizes",
            Page::FilesTags => "files/tags",
            Page::FilesAliases => "files/aliases",
            Page::FilesTypes => "files/filetypes",
            Page::TabsOpening => "tabs/opening",
            Page::Tabs => "tabs/tabs",
            Page::DualPane => "tabs/dualpane",
            Page::ContextMenu => "contextmenu",
            Page::PreviewPane => "preview/pane",
            Page::DirectLook => "preview/directlook",
            Page::DirectLookContent => "preview/content",
            Page::HyperSearch => "search/hypersearch",
            Page::SearchFiles => "search/files",
            Page::Shortcuts => "input/shortcuts",
            Page::Mouse => "input/mouse",
            Page::Organizer => "files/organizer",
            Page::Language => "system/language",
            Page::Backup => "system/backup",
            Page::Performance => "system/performance",
            Page::Tools => "system/tools",
            Page::Diagnostics => "system/diagnostics",
            Page::Privacy => "system/privacy",
            Page::About => "about/about",
            Page::Help => "about/help",
        }
    }
}

/// What a field is on its page (design 1.0).
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The page's one master switch at the top (Use the rustyfiles Dock, DirectLook, HyperSearch, Alt+Tab, the desktop, Ferry):
    /// the other rows need it through `Needs`, it is nobody's parent.
    Hero,
    /// A row of its own on the page (with or without children under it).
    Top,
    /// A row inside its parent's expander.
    Child,
    /// No control: state that the sidebar, a dialog, a bar's own menu or a migration sets, kept with the page that owns it so the
    /// page's reset reaches it (the "(no control)" rows of section 1).
    State,
    /// Not a setting: the run's bookkeeping and the window placement (design 1.14). No page, never reset: in
    /// `settings_reset::KEEP_ALWAYS` or `KEEP_PRIVATE`.
    Bookkeeping,
}

/// One field of `Settings` and its home.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    pub field: &'static str,
    /// The page that is the field's one home; `None` only for [`Role::Bookkeeping`].
    pub page: Option<Page>,
    pub role: Role,
}

#[cfg_attr(not(test), allow(dead_code))]
const fn p(field: &'static str, page: Option<Page>, role: Role) -> Place {
    Place { field, page, role }
}

/// Every field of `struct Settings` once, with its home (design section 1, in its order; 479 fields on cfde774c6).
///
/// A field drawn as several rows (the sidebar's and Home's sections, the list's columns, the right-click menu's commands, the
/// toolbar's buttons) is one entry here: the rows are entries of that one field, and the field takes the role of its first row.
/// A row over several fields (the Dock style, the size format, the sidebar row height) gives each of its fields the same place.
/// A field that is private (`settings_reset::KEEP_PRIVATE`) still has the page it is shown or set on.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const PLACEMENT: &[Place] = {
    use Page::*;
    use Role::*;
    &[
    // 1.1 windows/explorer
    p("catch_explorer_windows", Some(WindowsExplorer), Child),
    // 1.1 windows/startup
    p("run_in_background", Some(WindowsStartup), Top),
    p("hide_tray_icon", Some(WindowsStartup), Child),
    // 1.1 windows/dialogs
    p("picker_see_through", Some(WindowsDialogs), Child),
    p("picker_sidebar_rail", Some(WindowsDialogs), Child),
    p("dialog_placement", Some(WindowsDialogs), Child),
    p("dialog_auto_jump", Some(WindowsDialogs), Child),
    p("dialog_open_tabs", Some(WindowsDialogs), Child),
    p("dialog_folders", Some(WindowsDialogs), Child),
    p("dialog_windows_jump", Some(WindowsDialogs), Top),
    p("dialog_windows_jump_at_start", Some(WindowsDialogs), Child),
    p("dialog_windows_follow", Some(WindowsDialogs), Child),
    p("dialog_windows_apps", Some(WindowsDialogs), Top),
    p("dialog_windows_off", Some(WindowsDialogs), Child),
    p("dialog_last_folders", Some(WindowsDialogs), State),
    p("picker_preview_open", Some(WindowsDialogs), State),
    p("picker_size", Some(WindowsDialogs), State),
    p("picker_place", Some(WindowsDialogs), State),
    p("picker_search_everywhere", Some(WindowsDialogs), State),
    // 1.2 appearance/theme
    p("theme", Some(AppearanceTheme), Top),
    p("accent_color", Some(AppearanceTheme), Top),
    p("accent_active_tab", Some(AppearanceTheme), Child),
    p("accent_address_bar", Some(AppearanceTheme), Child),
    p("accent_commandbar", Some(AppearanceTheme), Child),
    p("toolbar_accent_icons", Some(AppearanceTheme), Child),
    p("tint", Some(AppearanceTheme), Top),
    p("background_image", Some(AppearanceTheme), Top),
    p("background_opacity", Some(AppearanceTheme), Child),
    p("icon_theme", Some(AppearanceTheme), Top),
    p("icon_theme_pack", Some(AppearanceTheme), Top),
    p("interface_icons", Some(AppearanceTheme), Top),
    p("app_icon", Some(AppearanceWindow), Top),
    p("theme_folder", Some(AppearanceTheme), Top),
    p("file_type_colors", Some(AppearanceTheme), Top),
    p("theme_empty_folder_icon", Some(AppearanceTheme), Top),
    p("before_bundle", Some(AppearanceTheme), State),
    // 1.2 appearance/glass
    p("backdrop", Some(AppearanceGlass), Top),
    p("solid_cleartype", Some(AppearanceGlass), Child),
    p("menu_material", Some(AppearanceGlass), Top),
    p("hg_frost", Some(AppearanceGlass), Child),
    p("hg_tint", Some(AppearanceGlass), Child),
    p("hg_refraction", Some(AppearanceGlass), Child),
    p("hg_saturation", Some(AppearanceGlass), Child),
    p("hg_surface", Some(AppearanceGlass), Child),
    p("hg_flat_maximized", Some(AppearanceGlass), Child),
    p("hg_freeze_behind", Some(AppearanceGlass), Child),
    // 1.2 appearance/text
    p("font", Some(AppearanceText), Top),
    p("text_percent", Some(AppearanceText), Top),
    p("sidebar_text_percent", Some(AppearanceText), Top),
    p("sidebar_icon_px", Some(AppearanceText), Top),
    p("compact_window", Some(AppearanceText), Top),
    p("sidebar_compact", Some(AppearanceText), Top),
    p("sidebar_medium", Some(AppearanceText), Top),
    p("sidebar_extra_compact", Some(AppearanceText), Top),
    // 1.2 appearance/window
    p("windows_file_explorer_theme", Some(AppearanceWindow), Top),
    p("explorer_metrics", Some(AppearanceWindow), Child),
    p("compact_menus", Some(AppearanceWindow), Child),
    p("menu_close_submenu_on_leave", Some(AppearanceWindow), Child),
    p("commandbar_over_list", Some(AppearanceWindow), Child),
    p("animations", Some(AppearanceWindow), Top),
    p("selection_fade_ms", Some(AppearanceWindow), Top),
    p("folder_animations", Some(AppearanceWindow), Child),
    p("folder_animation_speed", Some(AppearanceWindow), Child),
    p("folder_animations_on_tabs", Some(AppearanceWindow), Child),
    p("show_scrollbar", Some(AppearanceWindow), Top),
    p("scrollbar_always", Some(AppearanceWindow), Child),
    p("show_statusbar", Some(AppearanceWindow), Top),
    p("statusbar_media_duration", Some(AppearanceWindow), Child),
    p("show_perf_info", Some(AppearanceWindow), Child),
    p("hide_app_name_in_title", Some(AppearanceWindow), Top),
    p("sidebar_windows_icons", Some(AppearanceWindow), Top),
    p("toolbar_windows_icons", Some(AppearanceWindow), Top),
    p("menu_windows_icons", Some(AppearanceWindow), Top),
    // 1.2 appearance/bars
    p("show_toolbar", Some(AppearanceBars), Top),
    p("command_bar_height", Some(AppearanceBars), Child),
    p("commandbar_on_home", Some(AppearanceBars), Child),
    p("commandbar_on_home_explorer_look", Some(AppearanceBars), Child),
    p("toolbar_icon_size", Some(AppearanceBars), Child),
    p("toolbar_hidden", Some(AppearanceBars), Top),
    p("toolbar_extra", Some(AppearanceBars), Top),
    p("toolbar_order", Some(AppearanceBars), Top),
    p("toolbar_right_order", Some(AppearanceBars), Top),
    p("toolbar_look", Some(AppearanceBars), Top),
    p("toolbar_commands", Some(AppearanceBars), Child),
    p("address_commands", Some(AppearanceBars), Top),
    p("address_real_names", Some(AppearanceBars), Top),
    p("address_slashes", Some(AppearanceBars), Top),
    p("drive_menu_on_path_click", Some(AppearanceBars), Top),
    p("bookmarks_bar", Some(AppearanceBars), Top),
    p("bookmarks_bar_in_dialogs", Some(AppearanceBars), Child),
    p("bookmarks_live_drag", Some(AppearanceBars), Child),
    p("bookmarks_bar_tab_height", Some(AppearanceBars), State),
    // 1.2 appearance/sidebar
    p("sidebar_rail", Some(AppearanceSidebar), Top),
    p("sidebar_rail_opens_on_hover", Some(AppearanceSidebar), Top),
    p("sidebar_full_height", Some(AppearanceSidebar), Top),
    p("sidebar_user_folders", Some(AppearanceSidebar), Top),
    p("sidebar_recent", Some(AppearanceSidebar), Top),
    p("history_excluded", Some(AppearanceSidebar), Top),
    p("sidebar_groups_on", Some(AppearanceSidebar), Top),
    p("sidebar_groups", Some(AppearanceSidebar), State),
    p("projects_on", Some(AppearanceSidebar), Top),
    p("projects", Some(AppearanceSidebar), State),
    p("project_open", Some(AppearanceSidebar), State),
    p("projects_outside_pinned", Some(AppearanceSidebar), State),
    p("projects_outside_groups", Some(AppearanceSidebar), State),
    p("sidebar_hidden", Some(AppearanceSidebar), Top),
    p("sidebar_drive_bars", Some(AppearanceSidebar), Child),
    p("sidebar_drive_space", Some(AppearanceSidebar), Child),
    p("sidebar_drive_free", Some(AppearanceSidebar), Child),
    p("sidebar_eject_button", Some(AppearanceSidebar), Child),
    p("hidden_drives", Some(AppearanceSidebar), Child),
    p("hidden_places", Some(AppearanceSidebar), Child),
    p("drive_order", Some(AppearanceSidebar), State),
    p("drive_places", Some(AppearanceSidebar), State),
    p("drive_place_icons", Some(AppearanceSidebar), State),
    p("show_libraries", Some(AppearanceSidebar), Top),
    p("sidebar_network_drives_apart", Some(AppearanceSidebar), Child),
    p("sidebar_recycle_place", Some(AppearanceSidebar), Child),
    p("sidebar_bin_in_list", Some(AppearanceSidebar), State),
    p("sidebar_tree", Some(AppearanceSidebar), Top),
    p("sidebar_tree_follow", Some(AppearanceSidebar), Child),
    p("sidebar_tree_close_others", Some(AppearanceSidebar), Child),
    p("sidebar_tree_follow_pins", Some(AppearanceSidebar), Child),
    p("sidebar_pins_tree", Some(AppearanceSidebar), Top),
    p("sidebar_open", Some(AppearanceSidebar), State),
    p("sidebar_width", Some(AppearanceSidebar), State),
    p("explorer_sidebar_width", Some(AppearanceSidebar), State),
    p("pinned", Some(AppearanceSidebar), State),
    p("pinned_names", Some(AppearanceSidebar), State),
    p("recycle_pin_position", Some(AppearanceSidebar), State),
    p("sidebar_folded", Some(AppearanceSidebar), State),
    // 1.2 appearance/home
    p("home_hidden", Some(AppearanceHome), Top),
    p("home_split_drives", Some(AppearanceHome), Child),
    p("home_as_this_pc", Some(AppearanceHome), Top),
    p("home_drives_list", Some(AppearanceHome), Child),
    p("recent_arrivals", Some(AppearanceHome), Child),
    p("recent_filter_enabled", Some(AppearanceHome), Child),
    p("recent_excluded_exts", Some(AppearanceHome), Child),
    p("recent_paused_exts", Some(AppearanceHome), Child),
    p("recent_hidden", Some(AppearanceHome), State),
    p("recent_removed", Some(AppearanceHome), State),
    p("recent_cleared_ms", Some(AppearanceHome), State),
    // 1.2 appearance/decorations
    // 1.3 dock/dock
    // (ticked for one screen in the Dock's own right-click menu, no row of the page draws it)
    // 1.3 dock/look
    // 1.3 dock/start
    // 1.3 dock/apps
    // 1.3 dock/tray
    // 1.3 dock/alttab
    // 1.3 dock/desktop
    // 1.4 files/view
    p("show_extensions", Some(FilesView), Top),
    p("hide_shortcut_extensions", Some(FilesView), Child),
    p("hide_shortcut_arrows", Some(FilesView), Top),
    p("show_overlays", Some(FilesView), Top),
    p("show_checkboxes", Some(FilesView), Top),
    p("parent_row", Some(FilesView), Top),
    p("show_hidden", Some(FilesView), Top),
    p("show_system_files", Some(FilesView), Child),
    p("show_dot_files", Some(FilesView), Child),
    p("hide_names", Some(FilesView), Top),
    p("hide_name_list", Some(FilesView), Child),
    p("show_thumbnails", Some(FilesView), Top),
    p("list_thumbnails", Some(FilesView), Child),
    p("video_badge", Some(FilesView), Child),
    p("video_badge_corner", Some(FilesView), Child),
    p("gif_badge", Some(FilesView), Child),
    p("gif_badge_corner", Some(FilesView), Child),
    p("tile_flip", Some(FilesView), Child),
    p("thumb_app_badge", Some(FilesView), Child),
    p("thumb_sharp_pixels", Some(FilesView), Child),
    p("thumb_real_size", Some(FilesView), Child),
    p("sound_waves", Some(FilesView), Child),
    p("sound_hover_play", Some(FilesView), Child),
    p("windows_placeholder_icons", Some(FilesView), Child),
    p("windows_preview_icons", Some(FilesView), Child),
    p("own_thumbnails", Some(FilesView), State),
    p("compact_items", Some(FilesView), Top),
    p("alternating_rows", Some(FilesView), Top),
    p("alternating_rows_fill", Some(FilesView), Top),
    p("grid_lines", Some(FilesView), Top),
    p("size_column_unit", Some(FilesView), Top),
    p("selection_accent", Some(FilesView), Top),
    p("scroll_past_end", Some(FilesView), Top),
    p("hide_folder_thumbnails", Some(FilesView), Child),
    p("tile_name_lines", Some(FilesView), Top),
    p("tile_size_line", Some(FilesView), Top),
    p("grid_fill_width", Some(FilesView), Top),
    p("grid_center", Some(FilesView), Top),
    p("heatmap", Some(FilesView), Top),
    p("heatmap_style", Some(FilesView), Child),
    p("heatmap_date", Some(FilesView), Child),
    p("heatmap_in_dialogs", Some(FilesView), Child),
    // 1.4 files/layout
    p("sync_layout", Some(FilesLayout), Top),
    p("default_view", Some(FilesLayout), Top),
    p("column_view_start_at_folder", Some(FilesLayout), Top),
    p("column_view_keep_open", Some(FilesLayout), Top),
    p("column_view_open_unselected", Some(FilesLayout), Top),
    p("folders_follow_sort", Some(FilesLayout), Top),
    p("remember_folded_groups", Some(FilesLayout), Top),
    p("name_column_fills", Some(FilesLayout), Top),
    p("default_row_size", Some(FilesLayout), Top),
    p("default_grid_size", Some(FilesLayout), Top),
    p("default_sort", Some(FilesLayout), Top),
    p("default_sort_desc", Some(FilesLayout), Top),
    p("folders_first", Some(FilesLayout), Top),
    p("folders_first_by_name_only", Some(FilesLayout), Top),
    p("default_group", Some(FilesLayout), Top),
    p("files_first", Some(FilesLayout), State),
    p("default_sort_then", Some(FilesLayout), State),
    p("list_columns_first", Some(FilesLayout), State),
    p("list_item_width", Some(FilesLayout), State),
    p("columns", Some(FilesLayout), Child),
    // 1.4 files/behaviour
    p("single_click", Some(FilesBehaviour), Top),
    p("double_click_up", Some(FilesBehaviour), Top),
    p("middle_click_up", Some(FilesBehaviour), Top),
    p("middle_drag_scroll", Some(FilesBehaviour), Top),
    p("ctrl_double_new_tab", Some(FilesBehaviour), Top),
    p("ctrl_double_other_pane", Some(FilesBehaviour), Top),
    p("this_pc_opens_home", Some(FilesBehaviour), Top),
    p("item_hover_details", Some(FilesBehaviour), Top),
    p("type_to_filter", Some(FilesBehaviour), Top),
    p("type_to_search", Some(FilesBehaviour), Top),
    p("filter_arrow_navigation", Some(FilesBehaviour), Top),
    p("select_on_hover", Some(FilesBehaviour), Top),
    p("row_selection_box", Some(FilesBehaviour), Top),
    p("details_box_in_columns", Some(FilesBehaviour), Top),
    p("details_name_only", Some(FilesBehaviour), Top),
    p("select_previous_on_up", Some(FilesBehaviour), Top),
    // 1.4 files/delete
    p("delete_to_bin", Some(FilesDelete), Top),
    p("fast_recycle", Some(FilesDelete), Child),
    p("confirm_delete", Some(FilesDelete), Top),
    p("warn_extension_change", Some(FilesDelete), Top),
    p("fix_name_characters", Some(FilesDelete), Top),
    p("rename_several_in_place", Some(FilesDelete), Top),
    p("rename_several_select_all", Some(FilesDelete), Top),
    p("same_name_number", Some(FilesDelete), Top),
    p("rename_new_item", Some(FilesDelete), Top),
    p("rename_arrows", Some(FilesDelete), Top),
    p("rename_keep_caret", Some(FilesDelete), Top),
    // 1.4 files/copy
    p("plain_drag", Some(FilesCopy), Top),
    p("spring_folders", Some(FilesCopy), Top),
    p("paste_image_format", Some(FilesCopy), Top),
    p("short_shortcut_names", Some(FilesCopy), Top),
    p("fast_file_ops", Some(FilesCopy), Top),
    p("copy_disk_kinds", Some(FilesCopy), Child),
    p("wsl_drop_zone", Some(FilesCopy), Child),
    p("copy_verify", Some(FilesCopy), Child),
    p("conflict_primary", Some(FilesCopy), Top),
    p("conflict_in_dialog", Some(FilesCopy), Top),
    p("copy_speed_limit", Some(FilesCopy), Child),
    p("copy_queue_one", Some(FilesCopy), Top),
    p("teracopy_in_drop_menu", Some(FilesCopy), Top),
    p("transfer_progress", Some(FilesCopy), Top),
    p("status_clear_hours", Some(FilesCopy), Top),
    p("notify_long_ops", Some(FilesCopy), Top),
    p("sound_long_ops", Some(FilesCopy), Top),
    // 1.4 files/archives
    p("browse_archives", Some(FilesArchives), Top),
    p("archives_open_in", Some(FilesArchives), Child),
    p("mount_disk_images_on_open", Some(FilesArchives), Top),
    p("archive_remember_passwords", Some(FilesArchives), Top),
    p("quick_compress", Some(FilesArchives), Top),
    p("quick_extract", Some(FilesArchives), Top),
    p("open_after_extract", Some(FilesArchives), Top),
    p("extract_taken", Some(FilesArchives), Top),
    p("extract_on_open", Some(FilesArchives), Top),
    p("recycle_after_extract", Some(FilesArchives), Top),
    p("archive_choices", Some(FilesArchives), State),
    p("convert_defaults", Some(FilesArchives), State),
    // 1.4 files/sizes
    p("calculate_folder_sizes", Some(FilesSizes), Top),
    p("folder_sizes_on_network", Some(FilesSizes), Child),
    p("folder_size_on_disk", Some(FilesSizes), Child),
    p("folder_size_on_hover", Some(FilesSizes), Top),
    p("folder_contents_on_hover", Some(FilesSizes), Top),
    p("preview_folder_size_on_request", Some(FilesSizes), Top),
    p("folder_sizes_everything", Some(FilesSizes), Top),
    p("duplicates_min_mb", Some(FilesSizes), Top),
    p("folder_sizes_button", Some(FilesSizes), Top),
    p("disk_list_width", None, Bookkeeping),
    // 1.4 files/aliases
    p("folder_aliases", Some(FilesAliases), Top),
    // 1.4 files/filetypes
    p("open_rules", Some(FilesTypes), Top),
    p("open_packaged_alone", Some(FilesTypes), Top),
    // 1.5 tabs/opening
    p("launch_in_new_window", Some(TabsOpening), Top),
    p("reuse_window_on_launch", Some(TabsOpening), Top),
    p("reuse_existing_tab", Some(TabsOpening), Top),
    p("open_folders_in_new_tab", Some(TabsOpening), Top),
    p("sidebar_in_new_tab", Some(TabsOpening), Top),
    p("bookmarks_in_new_tab", Some(TabsOpening), Top),
    p("pages_in_new_tab", Some(TabsOpening), Top),
    p("sessions_in_this_window", Some(TabsOpening), Top),
    p("startup", Some(TabsOpening), Top),
    p("startup_pages", Some(TabsOpening), Child),
    p("restore_session", Some(TabsOpening), State),
    p("session_tabs", Some(TabsOpening), State),
    p("session_active", Some(TabsOpening), State),
    p("session_panes", Some(TabsOpening), State),
    p("session_tab_marks", Some(TabsOpening), State),
    p("session_tab_used", Some(TabsOpening), State),
    p("saved_sessions", Some(TabsOpening), State),
    // 1.5 tabs/tabs
    p("new_tab_opens", Some(Tabs), Top),
    p("reuse_new_tab", Some(Tabs), Top),
    p("new_tab_folder", Some(Tabs), Child),
    p("new_tab_address", Some(Tabs), Top),
    p("new_tabs_beside", Some(Tabs), Top),
    p("focus_new_tab", Some(Tabs), Top),
    p("last_tab_close", Some(Tabs), Top),
    p("double_click_closes_tab", Some(Tabs), Top),
    p("close_unused_tabs_hours", Some(Tabs), Top),
    p("tab_close_buttons", Some(Tabs), Top),
    p("tab_title_centered", Some(Tabs), Top),
    p("tabs_fit_names", Some(Tabs), Top),
    p("inactive_tab_style", Some(Tabs), Top),
    p("tab_shows_path", Some(Tabs), Top),
    p("tab_terminal_button", Some(Tabs), Top),
    p("tabs_reach_top", Some(Tabs), Top),
    p("tab_wheel_switch", Some(Tabs), Top),
    p("vertical_tabs", Some(Tabs), Top),
    p("vertical_tabs_collapsed", Some(Tabs), Child),
    p("vertical_tabs_width", Some(Tabs), State),
    p("ctrl_number_tabs", Some(Tabs), Top),
    p("ctrl_9_last_tab", Some(Tabs), Child),
    // 1.5 tabs/dualpane
    p("dual_pane_new_tabs", Some(DualPane), Top),
    p("reveal_single_pane", Some(DualPane), Child),
    p("dual_pane_vertical", Some(DualPane), Top),
    p("dual_pane_close", Some(DualPane), Top),
    p("dual_pane_paths", Some(DualPane), Top),
    p("pane_nav_buttons", Some(DualPane), Top),
    p("dual_pane_tab_titles", Some(DualPane), Top),
    p("dual_pane_tab_card", Some(DualPane), Top),
    p("dual_pane_status", Some(DualPane), Top),
    p("dual_pane_own_address", Some(DualPane), Top),
    p("dual_pane_own_toolbar", Some(DualPane), Top),
    p("dual_pane_split", Some(DualPane), State),
    // 1.6 contextmenu
    p("menu", Some(ContextMenu), Top),
    p("menu_show_all", Some(ContextMenu), Top),
    p("menu_programs_no_open_with", Some(ContextMenu), Top),
    p("show_flatten", Some(ContextMenu), Top),
    p("menu_side_buttons", Some(ContextMenu), Top),
    // 1.7 preview/pane
    p("preview_open", Some(PreviewPane), Top),
    p("preview_position", Some(PreviewPane), Child),
    p("preview_details", Some(PreviewPane), Child),
    p("preview_histogram", Some(PreviewPane), Child),
    p("preview_folder_contents", Some(PreviewPane), Child),
    p("preview_autoplay_video", Some(PreviewPane), Child),
    p("preview_autoplay_audio", Some(PreviewPane), Child),
    p("preview_narrow_mode", Some(PreviewPane), Child),
    p("preview_compare", Some(PreviewPane), Child),
    p("preview_prefetch_jpeg", Some(PreviewPane), Top),
    p("preview_pdf_own", Some(PreviewPane), Top),
    p("preview_office_reader", Some(PreviewPane), Top),
    p("preview_html_page", Some(PreviewPane), Top),
    p("preview_width", Some(PreviewPane), State),
    p("preview_height", Some(PreviewPane), State),
    p("preview_picture_height", Some(PreviewPane), State),
    // 1.7 preview/directlook
    p("directlook_enabled", Some(DirectLook), Hero),
    p("space_quicklook", Some(DirectLook), Top),
    p("quicklook_path", Some(DirectLook), Child),
    p("look_pictures_open", Some(DirectLook), Top),
    // 1.8 search/hypersearch
    p("quick_search", Some(HyperSearch), Hero),
    p("quick_search_win_key", Some(HyperSearch), Child),
    p("quick_search_keys", Some(HyperSearch), Top),
    p("quick_search_file_limit", Some(HyperSearch), Top),
    p("quick_search_typos", Some(HyperSearch), Top),
    p("web_search", Some(HyperSearch), Top),
    p("quick_search_bookmarks", Some(HyperSearch), Top),
    p("quick_search_recent", Some(HyperSearch), Top),
    p("quick_search_preview_keys", Some(HyperSearch), Top),
    p("quick_search_commands", Some(HyperSearch), Top),
    p("quick_search_bar", Some(HyperSearch), Top),
    p("quick_search_bar_moved", Some(HyperSearch), Child),
    p("quick_search_allow_fullscreen", Some(HyperSearch), Top),
    // 1.8 search/files
    p("name_index", Some(SearchFiles), Top),
    p("index_hard_drives", Some(SearchFiles), Child),
    p("index_drives", Some(SearchFiles), Child),
    p("index_clouds", Some(SearchFiles), Child),
    p("index_excluded", Some(SearchFiles), Child),
    p("index_let_in", Some(SearchFiles), Child),
    p("search_index", Some(SearchFiles), Top),
    p("search_as_you_type", Some(SearchFiles), Top),
    p("search_max_results", Some(SearchFiles), State),
    p("search_history", Some(SearchFiles), State),
    // 1.9 input/shortcuts
    p("keybindings", Some(Shortcuts), Top),
    p("palette_folder_history", Some(Shortcuts), Top),
    p("tab_focus_cycle", Some(Shortcuts), Top),
    p("tab_switches_panes", Some(Shortcuts), Top),
    p("backspace_to_parent", Some(Shortcuts), Top),
    p("tc_keys", Some(Shortcuts), Top),
    p("tc_confirm_ops", Some(Shortcuts), Child),
    p("tc_arrows_unmark", Some(Shortcuts), Child),
    // 1.9 input/global
    // (new in M33, design 6.11: group "As the Windows shell")
    // 1.9 input/mouse
    p("smooth_scroll", Some(Mouse), Top),
    p("swipe_history", Some(Mouse), Top),
    p("ctrl_wheel_layouts", Some(Mouse), Top),
    p("ctrl_wheel_scrolls", Some(Mouse), Top),
    p("pinch_zoom", Some(Mouse), Top),
    // 1.9 input/hypermouse
    // 1.10 Add-on store
    // 1.10 HyperDownload
    // 1.10 HyperTask
    // 1.10 hypersnip
    // 1.10 hyperdrive
    // 1.10 addons/ferry
    // 1.11 Language and region
    p("language", Some(Language), Top),
    p("layout_direction", Some(Language), Top),
    p("date_format", Some(Language), Top),
    p("decimal_sizes", Some(Language), Top),
    p("binary_prefixes", Some(Language), Top),
    // 1.11 Updates
    // 1.11 Performance
    p("renderer", Some(Performance), Top),
    p("thumb_cache_mb", Some(Performance), Top),
    p("thumb_disk_cache", Some(Performance), Top),
    p("thumb_disk_mb", Some(Performance), Child),
    // 1.11 Tools
    p("terminal_path", Some(Tools), Top),
    p("terminal_profile", Some(Tools), Child),
    p("terminal_arguments", Some(Tools), Child),
    p("text_editor_path", Some(Tools), Top),
    p("ide_path", Some(Tools), Top),
    p("ide_button", Some(Tools), Child),
    p("git_integration", Some(Tools), Top),
    p("git_path", Some(Tools), Child),
    p("docx_template", Some(Tools), Top),
    p("state_api", Some(Tools), Top),
    // 1.12 Help and tips
    // 1.14 not settings
    p("first_start_ms", None, Bookkeeping),
    p("background_notice_due", None, Bookkeeping),
    p("sidebar_devices_split", None, Bookkeeping),
    p("window", None, Bookkeeping),
    p("window_display", None, Bookkeeping),
    p("props_size", None, Bookkeeping),
    // (Settings' own memory, design 1.14 since M26: the last changes the Overview offers to undo, and the page it opens on)
    p("settings_recent", None, Bookkeeping),
    p("settings_page", None, Bookkeeping),
    ]
};










// ---------------------------------------------------------------- the Modified bar and the row's menu (design 4.3, step M9)



/// `Settings::default()` as a table, made once: the defaults do not change while the program runs, and every page drawn compares
/// each of its rows with them.
fn default_table() -> &'static toml::Table {
    static DEFAULTS: std::sync::OnceLock<toml::Table> = std::sync::OnceLock::new();
    DEFAULTS.get_or_init(|| toml::Table::try_from(Settings::default()).unwrap_or_default())
}









/// A row's path as one line ("Ayarlar › Dock ve kabuk › Dock › Dock'u otomatik gizle"): the parts as shown (`RowMenu::path`), or
/// in English (`english`) through the table from shown text back to English the Settings search uses (issue 381); a part with no
/// English, or already English, stays as it is.
pub(crate) fn path_words(path: &[&'static str], english: bool) -> String {
    path.iter()
        .map(|part| if english { crate::i18n::english_of(part).unwrap_or(*part) } else { *part })
        .collect::<Vec<_>>()
        .join(" › ")
}

// ---------------------------------------------------------------- the page reset's list of what changes (design 4.6, step M10)

/// How the reset's list says a field's change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// By its label alone (a list, a number, a text: its value has no short word yet).
    Name,
    /// A switch: "Açık → Kapalı".
    Switch,
    /// A switch that shows the field turned round (`tips_off` is drawn as "Öneriler", on while the field is false).
    Flipped,
}

/// The label of each setting a page's reset puts back, outside the Dock's pages (their entries hold their own titles): the Turkish
/// title of the row that writes the field, as the pages draw it today, and how its change is said. Read from the page code on
/// cd69626c6 and held against it by `every_label_is_drawn_with_its_field`, so a title that changes on the page fails there. Rows
/// whose title the code could not tie to one field are left out (the sidebar's and the toolbar's lists...): the dialog counts them
/// in "and N more" instead of naming them wrong. `every_label_is_drawn_with_its_field` accepts a title tied forward within the
/// row or through a knob enum's variant matches. The registry (design 4.1) takes this over: once a page is drawn from its specs,
/// its labels come from there and its lines here go.
pub(crate) const LABELS: &[(&str, &str, Shown)] = &[
    ("binary_prefixes", "Boyut biçimi", Shown::Name),
    ("date_format", "Tarih biçimi", Shown::Name),
    ("decimal_sizes", "Boyut biçimi", Shown::Name),
    ("language", "Dil", Shown::Name),
    ("hide_tray_icon", "Tepsi simgesini gizle", Shown::Switch),
    ("run_in_background", "Pencere kapatılınca arka planda çalışmaya devam et", Shown::Switch),
    ("notify_long_ops", "Uzun işlemler bitince bildirim göster", Shown::Switch),
    ("sound_long_ops", "Uzun işlemler bitince ses çal", Shown::Switch),
    ("status_clear_hours", "Biten işlemleri temizle", Shown::Name),
    ("transfer_progress", "İlerleme nerede görünsün", Shown::Name),
    ("background_image", "Arka plan resmi", Shown::Name),
    ("background_opacity", "Resmin belirginliği", Shown::Name),
    ("font", "Yazı tipi", Shown::Name),
    ("hg_frost", "Bulanıklık", Shown::Name),
    ("hg_tint", "Ton", Shown::Name),
    ("hg_refraction", "Kenar kırılması", Shown::Name),
    ("hg_saturation", "Renk doygunluğu", Shown::Name),
    ("hg_surface", "Yüzey örtüsü", Shown::Name),
    ("hg_flat_maximized", "Ekranı kaplayan pencerelerde kenar kırılmasını kapat", Shown::Switch),
    ("hg_freeze_behind", "Odakta değilken camı dondur", Shown::Switch),
    ("menu_material", "Menü arka planı", Shown::Name),
    ("solid_cleartype", "ClearType yazı", Shown::Switch),
    ("text_percent", "Yazı boyutu", Shown::Name),
    ("theme", "Tema", Shown::Name),
    ("accent_color", "Vurgu rengi", Shown::Name),
    ("tint", "Arka plan rengi", Shown::Name),
    ("animations", "Animasyonlar", Shown::Name),
    ("folder_animations", "Klasör geçişleri", Shown::Name),
    ("folder_animation_speed", "Klasör geçişlerinin hızı", Shown::Name),
    ("folder_animations_on_tabs", "Sekme değiştirirken de geçiş oynat", Shown::Switch),
    ("compact_menus", "Kompakt menüler", Shown::Switch),
    ("menu_close_submenu_on_leave", "İmleç çıkınca alt menüleri kapat", Shown::Switch),
    ("compact_window", "Kompakt pencere", Shown::Switch),
    ("explorer_metrics", "Dosya Gezgini'nin boyutları ve aralıkları", Shown::Switch),
    ("scrollbar_always", "Kaydırma çubuğu hep görünsün", Shown::Switch),
    ("show_scrollbar", "Kaydırma çubuğunu göster", Shown::Switch),
    ("show_statusbar", "Durum çubuğunu göster", Shown::Switch),
    ("hide_app_name_in_title", "Pencere başlığında \" - rustyfiles\" gizle", Shown::Switch),
    ("statusbar_media_duration", "Durum çubuğunda toplam medya süresi", Shown::Switch),
    ("windows_file_explorer_theme", "Windows Dosya Gezgini gibi görünsün", Shown::Switch),
    ("bookmarks_bar", "Yer imleri çubuğu", Shown::Switch),
    ("bookmarks_bar_in_dialogs", "Aç / Kaydet pencerelerinde yer imleri çubuğu", Shown::Switch),
    ("bookmarks_live_drag", "Sürüklenen yer imine yer açılsın", Shown::Switch),
    ("command_bar_height", "Araç çubuğunun yüksekliği", Shown::Name),
    ("commandbar_on_home", "Araç çubuğu Ana Sayfa'da da kalsın", Shown::Switch),
    ("commandbar_on_home_explorer_look", "Araç çubuğu Ana Sayfa'da da kalsın", Shown::Switch),
    ("commandbar_over_list", "Komut çubuğu yalnızca listenin üstünde", Shown::Switch),
    ("show_toolbar", "Araç çubuğunu göster (Ctrl+Shift+B)", Shown::Switch),
    ("toolbar_accent_icons", "Simgeler vurgu renginde", Shown::Switch),
    ("toolbar_icon_size", "Simge boyutu", Shown::Name),
    ("toolbar_windows_icons", "Windows'un simgeleri: araç çubuğunda", Shown::Switch),
    ("show_libraries", "Kütüphaneler", Shown::Switch),
    ("sidebar_compact", "Kenar çubuğu satırları", Shown::Name),
    ("sidebar_drive_bars", "Sürücülerin doluluk çubuğu", Shown::Switch),
    ("sidebar_drive_free", "Boş alanı göster", Shown::Switch),
    ("sidebar_drive_space", "Sürücü alanı sayıyla", Shown::Switch),
    ("sidebar_eject_button", "Güvenle çıkar düğmesi", Shown::Switch),
    ("sidebar_extra_compact", "Kenar çubuğu satırları", Shown::Name),
    ("sidebar_full_height", "Kenar çubuğu pencere boyunca", Shown::Switch),
    ("sidebar_icon_px", "Kenar çubuğunda simge boyutu", Shown::Name),
    ("sidebar_groups_on", "Klasör grupları", Shown::Switch),
    ("projects_on", "Projeler", Shown::Switch),
    ("sidebar_medium", "Kenar çubuğu satırları", Shown::Name),
    ("sidebar_network_drives_apart", "Ağ sürücüleri Ağ bölümünde", Shown::Switch),
    ("sidebar_rail", "Dar kenar çubuğu (yalnızca simgeler)", Shown::Switch),
    ("sidebar_rail_opens_on_hover", "Dar kenar çubuğu üzerine gelince açılsın", Shown::Switch),
    ("sidebar_recycle_place", "Geri Dönüşüm Kutusu'nun yeri", Shown::Name),
    ("sidebar_text_percent", "Kenar çubuğunda yazı boyutu", Shown::Name),
    ("sidebar_tree", "Klasör ağacı", Shown::Switch),
    ("sidebar_tree_follow", "Açık klasörü izle", Shown::Switch),
    ("sidebar_tree_close_others", "Diğer dalları kapat", Shown::Switch),
    ("sidebar_tree_follow_pins", "Sabitlenen klasörleri ağaçta göster", Shown::Switch),
    ("sidebar_pins_tree", "Sabitlenen klasörler yerinde açılsın", Shown::Switch),
    ("sidebar_user_folders", "Kullanıcı klasörleri", Shown::Switch),
    ("sidebar_recent", "Son klasörler", Shown::Name),
    ("sidebar_windows_icons", "Windows'un simgeleri: kenar çubuğunda ve sekmelerde", Shown::Switch),
    ("recent_arrivals", "Son kullanılanlarda indirilen ve kopyalanan dosyalar", Shown::Switch),
    ("recent_filter_enabled", "Son kullanılanlarda dosya uzantılarını filtrele", Shown::Switch),
    ("ctrl_9_last_tab", "Ctrl+9 son sekmeye geçsin", Shown::Switch),
    ("ctrl_number_tabs", "Ctrl+1–9 ile sekmeler arasında geç", Shown::Switch),
    ("focus_new_tab", "Yeni sekmede açılan klasöre her zaman geç", Shown::Switch),
    ("new_tabs_beside", "Yeni sekmeler geçerli sekmenin yanında açılsın", Shown::Switch),
    ("last_tab_close", "Son sekme kapatılınca", Shown::Name),
    ("close_unused_tabs_hours", "Kullanılmayan sekmeleri kapat", Shown::Name),
    ("launch_in_new_window", "Başka programlardan açılan klasörler şurada açılsın", Shown::Name),
    ("reuse_window_on_launch", "rustyfiles'ı yeniden başlatmak açık pencereyi öne getirsin", Shown::Switch),
    ("new_tab_address", "Yeni sekmede adres çubuğuna yaz", Shown::Switch),
    ("new_tab_folder", "Yeni sekmenin klasörü", Shown::Name),
    ("new_tab_opens", "Yeni sekme şunu açar", Shown::Name),
    ("startup", "rustyfiles açılınca", Shown::Name),
    ("startup_pages", "Belirli sayfalar", Shown::Name),
    ("pages_in_new_tab", "Ayarlar ve Geri Dönüşüm Kutusu yeni sekmede açılsın", Shown::Switch),
    ("reuse_existing_tab", "Klasör zaten bir sekmede açıksa yenisini açmak yerine o sekmeye geç", Shown::Switch),
    ("sessions_in_this_window", "Kayıtlı oturumlar bu pencerede açılsın", Shown::Switch),
    ("tab_close_buttons", "Sekmelerde kapatma düğmesi", Shown::Switch),
    ("tab_title_centered", "Sekmenin simgesi ve adı ortada", Shown::Switch),
    ("double_click_closes_tab", "Sekmeye çift tıklayınca kapat", Shown::Switch),
    ("vertical_tabs", "Dikey sekmeler", Shown::Switch),
    ("vertical_tabs_collapsed", "Daraltılmış sekme sütunu", Shown::Switch),
    ("tab_shows_path", "Sekmede klasörün yolu", Shown::Switch),
    ("tab_terminal_button", "Sekmelerde terminal düğmesi", Shown::Switch),
    ("tabs_fit_names", "Sekmeler adları kadar geniş", Shown::Switch),
    ("inactive_tab_style", "Etkin olmayan sekmeler", Shown::Name),
    ("tabs_reach_top", "Pencere büyükken sekmeler ekranın üst kenarına kadar", Shown::Switch),
    ("tab_wheel_switch", "Geniş pencerelerde fare tekerleğiyle sekme değiştir", Shown::Switch),
    ("dual_pane_close", "Çift bölme kapanınca kapanan bölme", Shown::Name),
    ("dual_pane_new_tabs", "Yeni sekmeleri çift bölmeyle aç", Shown::Switch),
    ("dual_pane_paths", "Çift bölmede her bölmenin yolu", Shown::Switch),
    ("pane_nav_buttons", "Çift bölmede her bölmenin Geri ve Yukarı düğmeleri", Shown::Switch),
    ("dual_pane_tab_card", "Sekmenin üzerine gelince öbür bölmenin klasörü", Shown::Switch),
    ("dual_pane_status", "Çift bölmede her bölmenin durum bilgisi", Shown::Switch),
    ("dual_pane_own_address", "Çift bölmede adres çubuğu", Shown::Name),
    ("dual_pane_own_toolbar", "Çift bölmede araç çubuğu", Shown::Name),
    ("dual_pane_tab_titles", "Sekme başlığında iki klasör", Shown::Switch),
    ("dual_pane_vertical", "Bölmeler", Shown::Name),
    ("reveal_single_pane", "\"Klasörde göster\" istekleri tek bölmede açılsın", Shown::Switch),
    ("alternating_rows", "Dönüşümlü satır renkleri", Shown::Switch),
    ("alternating_rows_fill", "Boş alanda da satır renkleri", Shown::Switch),
    ("grid_lines", "Kılavuz çizgileri", Shown::Name),
    ("size_column_unit", "Boyut sütununun birimi", Shown::Name),
    ("columns", "Sütunlar", Shown::Name),
    ("compact_items", "Sıkışık öğeler", Shown::Switch),
    ("heatmap", "Son değişiklikler ısı haritası", Shown::Switch),
    ("heatmap_style", "Isı haritası stili", Shown::Name),
    ("heatmap_date", "Isı haritası tarihi", Shown::Name),
    ("heatmap_in_dialogs", "Aç ve Kaydet pencerelerinde de", Shown::Switch),
    ("hide_shortcut_arrows", "Kısayol oklarını gizle", Shown::Switch),
    ("hide_shortcut_extensions", "Kısayol uzantılarını gizle", Shown::Switch),
    ("list_thumbnails", "Liste düzeninde de", Shown::Switch),
    ("parent_row", "Listenin başında üst klasör (..) satırı", Shown::Switch),
    ("show_checkboxes", "Seçerken onay kutularını göster", Shown::Switch),
    ("show_dot_files", "Nokta ile başlayan dosyaları göster", Shown::Switch),
    ("hide_names", "Dosyaları ada göre gizle", Shown::Switch),
    ("hide_name_list", "Gizlenecek adlar", Shown::Name),
    ("show_extensions", "Dosya uzantılarını göster", Shown::Switch),
    ("show_hidden", "Gizli öğeleri göster", Shown::Switch),
    ("show_overlays", "Diğer programların simge rozetleri", Shown::Switch),
    ("show_system_files", "Korunan işletim sistemi dosyaları da", Shown::Switch),
    ("show_thumbnails", "Küçük resimleri göster", Shown::Switch),
    ("thumb_app_badge", "Küçük resimlerde uygulamanın simgesi", Shown::Switch),
    ("thumb_sharp_pixels", "Çok küçük resimlerin pikselleri keskin", Shown::Switch),
    ("thumb_real_size", "Küçük resim dosyaları gerçek boyutunda", Shown::Switch),
    ("sound_waves", "Seslerin dalga biçimi", Shown::Name),
    ("sound_hover_play", "Seslerin dalga biçimi", Shown::Name),
    ("tile_name_lines", "Izgarada ad satırları", Shown::Name),
    ("tile_size_line", "Izgarada adın altında boyut", Shown::Switch),
    ("grid_fill_width", "Döşemeler satırı doldurur", Shown::Switch),
    ("grid_center", "Döşemeleri ortala", Shown::Switch),
    ("video_badge", "Videolarda oynat işareti", Shown::Name),
    ("video_badge_corner", "Videolarda oynat işareti", Shown::Name),
    ("gif_badge", "GIF'lerde oynat işareti", Shown::Name),
    ("gif_badge_corner", "GIF'lerde oynat işareti", Shown::Name),
    ("tile_flip", "Videoların üzerinde kaydırarak gezin", Shown::Switch),
    ("windows_placeholder_icons", "Yüklenirken Windows simgeleri", Shown::Name),
    ("windows_preview_icons", "…önizleme panelinde", Shown::Name),
    // (one choice over both since M20, design 1.9.3)
    ("ctrl_wheel_layouts", "Ctrl+tekerlek", Shown::Name),
    ("ctrl_wheel_scrolls", "Ctrl+tekerlek", Shown::Name),
    ("pinch_zoom", "Dokunmatik yüzeyle sıkıştırınca boyut değişsin", Shown::Switch),
    ("default_grid_size", "Simge boyutu (Izgara)", Shown::Name),
    ("default_group", "Gruplandır", Shown::Name),
    ("default_row_size", "Satır boyutu (Ayrıntılar)", Shown::Name),
    ("default_sort", "Sırala", Shown::Name),
    ("default_sort_desc", "Azalan sırada", Shown::Switch),
    ("default_view", "Yeni klasörlerin düzeni", Shown::Name),
    ("folders_first", "Önce klasörler", Shown::Switch),
    ("folders_first_by_name_only", "Önce klasörler yalnızca ada göre sıralamada", Shown::Switch),
    ("sync_layout", "Her klasörde aynı düzen ve sıralama", Shown::Switch),
    ("address_commands", "Adres çubuğundan komut çalıştır", Shown::Switch),
    ("address_real_names", "Adres çubuğunda klasörlerin gerçek adları", Shown::Switch),
    ("address_slashes", "Adres çubuğunda ok yerine eğik çizgi", Shown::Switch),
    ("backspace_to_parent", "Backspace ile üst klasöre git", Shown::Switch),
    ("ctrl_double_new_tab", "Ctrl+çift tıklamayla klasörü yeni sekmede aç", Shown::Switch),
    ("ctrl_double_other_pane", "Çift bölmede Ctrl+çift tıklamayla klasörü diğer bölmede aç", Shown::Switch),
    ("details_box_in_columns", "Ayrıntılar'da seçim kutusu yalnızca sütunların içinden başlasın", Shown::Switch),
    ("details_name_only", "Ayrıntılar'da yalnızca ad ve simge seçsin", Shown::Switch),
    ("double_click_up", "Boş alana çift tıklayınca üst klasöre çık", Shown::Switch),
    ("filter_arrow_navigation", "Klasörde yazınca", Shown::Name),
    ("item_hover_details", "Üzerine gelince ayrıntıları göster", Shown::Switch),
    ("open_folders_in_new_tab", "Listeden açılan klasörler yeni sekmede açılsın", Shown::Switch),
    ("row_selection_box", "Satırın boş yerinden sürükleyince seçim kutusu çizilsin", Shown::Switch),
    ("select_on_hover", "Üzerine gelince seç", Shown::Switch),
    ("select_previous_on_up", "Yukarı çıkınca önceki klasörü seç", Shown::Switch),
    ("single_click", "Öğeleri tek tıklamayla aç", Shown::Name),
    ("tc_keys", "Total Commander tuşları", Shown::Switch),
    ("tc_confirm_ops", "Total Commander tuşları önce sorsun (F5, F6, F8)", Shown::Switch),
    ("tc_arrows_unmark", "Total Commander tuşlarında oklar işaretleri kaldırsın", Shown::Switch),
    ("this_pc_opens_home", "Bu bilgisayar yerine Ana Sayfayı aç", Shown::Switch),
    ("type_to_filter", "Klasörde yazınca", Shown::Name),
    ("type_to_search", "Klasörde yazınca", Shown::Name),
    ("confirm_delete", "Silmeden önce sor", Shown::Name),
    ("delete_to_bin", "Silinenleri Geri Dönüşüm Kutusu'na taşı", Shown::Switch),
    ("fast_recycle", "Hızlı Geri Dönüşüm Kutusu", Shown::Switch),
    ("fix_name_characters", "Windows'un adlarda izin vermediği karakterleri düzelt", Shown::Switch),
    ("rename_new_item", "Yeni öğeyi hemen yeniden adlandır", Shown::Switch),
    ("rename_several_in_place", "F2 birden çok öğeyi yerinde yeniden adlandırır", Shown::Switch),
    ("rename_several_select_all", "F2 ile birkaç öğe yeniden adlandırılırken adın tamamı seçili gelir", Shown::Switch),
    ("same_name_number", "Aynı adı alan öğelerin numarası", Shown::Name),
    ("warn_extension_change", "Uzantı değişince uyar", Shown::Switch),
    ("copy_disk_kinds", "Kopyalamada disk türleri", Shown::Name),
    ("copy_queue_one", "Kopyalama ve taşıma işlerini sırayla çalıştır", Shown::Switch),
    ("teracopy_in_drop_menu", "Sağ tuşla sürükleme menüsünde TeraCopy", Shown::Switch),
    ("copy_speed_limit", "Kopyalama hız sınırı", Shown::Name),
    ("copy_verify", "Kopyaları doğrula", Shown::Name),
    ("fast_file_ops", "Hızlı dosya işlemleri", Shown::Switch),
    ("plain_drag", "Sürükleyip bırakınca", Shown::Name),
    ("short_shortcut_names", "Yeni kısayollara kısa ad", Shown::Switch),
    ("spring_folders", "Sürüklerken üzerinde bekletilen klasör açılsın", Shown::Switch),
    ("paste_image_format", "Yapıştırılan resmin biçimi", Shown::Name),
    ("wsl_drop_zone", "WSL'e kopyalarken indirme işaretini bırakma", Shown::Switch),
    ("folder_aliases", "Takma adlar", Shown::Name),
    ("archive_remember_passwords", "Şifreli arşiv parolalarını oturum boyunca hatırla", Shown::Switch),
    ("archives_open_in", "Arşivler nerede açılsın", Shown::Name),
    ("browse_archives", "Arşivleri klasör gibi aç", Shown::Switch),
    ("extract_taken", "Çıkarılan dosyanın adı zaten varsa", Shown::Name),
    ("open_after_extract", "Çıkardıktan sonra klasörü aç", Shown::Switch),
    ("quick_compress", "Sıkıştır'a tıklayınca", Shown::Name),
    ("quick_extract", "Çıkar'a tıklayınca", Shown::Name),
    ("calculate_folder_sizes", "Klasör boyutlarını hesapla", Shown::Switch),
    ("folder_size_on_hover", "Üzerine gelince klasör boyutlarını hesapla", Shown::Switch),
    ("folder_contents_on_hover", "Üzerine gelince klasör içeriğini göster", Shown::Switch),
    ("duplicates_min_mb", "En küçük kopya dosya", Shown::Name),
    ("folder_size_on_disk", "Klasörlerde disk üzerindeki boyutu göster", Shown::Switch),
    ("folder_sizes_everything", "Klasör boyutlarını Everything'den al", Shown::Switch),
    ("folder_sizes_on_network", "Ağ sürücülerinde de hesapla", Shown::Switch),
    ("preview_details", "Önizlemede dosya bilgileri", Shown::Switch),
    ("preview_histogram", "Önizleme histogramı", Shown::Switch),
    ("preview_folder_contents", "Önizlemede klasör içeriği", Shown::Switch),
    ("preview_autoplay_video", "Videolar kendiliğinden oynasın", Shown::Switch),
    ("preview_autoplay_audio", "Ses dosyaları kendiliğinden oynasın", Shown::Switch),
    ("preview_narrow_mode", "Pencere darken önizleme paneli", Shown::Name),
    ("preview_compare", "Önizlemede iki dosyayı karşılaştır", Shown::Switch),
    ("preview_prefetch_jpeg", "Sonraki JPEG veya PNG resmini önceden yükle", Shown::Switch),
    ("preview_folder_size_on_request", "Klasör boyutu yalnızca istenince", Shown::Switch),
    ("preview_open", "Önizleme paneli", Shown::Switch),
    ("preview_position", "Önizleme paneli yeri", Shown::Name),
    ("open_packaged_alone", "Windows'un kendi uygulamaları klasörü değil, yalnızca dosyayı açsın", Shown::Switch),
    ("menu", "Menüdeki komutlar", Shown::Name),
    ("menu_show_all", "Tüm komutları göster", Shown::Switch),
    ("menu_programs_no_open_with", "Programlarda \"Şununla aç\" olmasın", Shown::Switch),
    ("menu_side_buttons", "Benzer komutlar satırın yanında düğme olarak", Shown::Switch),
    ("menu_windows_icons", "Windows'un simgeleri: menülerde", Shown::Switch),
    ("show_flatten", "Düzleştirme seçeneğini göster", Shown::Switch),
    ("palette_folder_history", "Komut paletinde geçmiş klasörleri göster", Shown::Switch),
    ("tab_focus_cycle", "Tab ile gezinme", Shown::Name),
    ("tab_switches_panes", "Tab ile gezinme", Shown::Name),
    ("smooth_scroll", "Akıcı kaydırma", Shown::Switch),
    ("quick_search", "HyperSearch: tek kısayolla her şeyi ara", Shown::Switch),
    ("quick_search_bar", "Çubuk görünümü", Shown::Switch),
    ("quick_search_allow_fullscreen", "Tam ekran uygulamaların üzerinde aç", Shown::Switch),
    ("quick_search_bookmarks", "Chrome ve Edge yer imlerini de ara", Shown::Switch),
    ("quick_search_file_limit", "Gösterilen dosya ve klasör sayısı", Shown::Name),
    ("quick_search_recent", "Boşken son kullanılanları göster", Shown::Switch),
    ("quick_search_commands", "Açık klasör için komutlar", Shown::Switch),
    ("web_search", "Web araması", Shown::Name),
    ("index_hard_drives", "Sabit diskleri de dizinle", Shown::Switch),
    ("name_index", "rustyfiles'ın ad dizini (hızlı)", Shown::Switch),
    ("search_index", "Windows Arama dizini (dosya içerikleri, kind:, size:)", Shown::Switch),
    ("catch_explorer_windows", "Explorer pencereleri rustyfiles'a taşınsın", Shown::Switch),
    ("picker_see_through", "Aç / Kaydet penceresinde de HyperGlass", Shown::Switch),
    ("picker_sidebar_rail", "Aç / Kaydet penceresinde kenar çubuğu açık", Shown::Flipped),
    ("dialog_placement", "Aç / Kaydet penceresi nerede açılsın", Shown::Name),
    ("dialog_auto_jump", "Aç / Kaydet penceresi açık rustyfiles klasöründe başlasın", Shown::Switch),
    ("dialog_open_tabs", "Açık rustyfiles klasörleri Aç / Kaydet penceresine sekme olarak gelsin", Shown::Switch),
    ("dialog_windows_jump", "Windows'un Aç / Kaydet pencerelerinde de açık klasöre git", Shown::Switch),
    ("dialog_windows_jump_at_start", "Pencere açılınca kendiliğinden gitsin", Shown::Switch),
    ("dialog_windows_follow", "rustyfiles'ta gittiğim klasörü izlesin", Shown::Switch),
    ("dialog_windows_apps", "Windows'un Aç / Kaydet penceresini alan programlar", Shown::Name),
    ("directlook_enabled", "DirectLook: Boşlukla önizleme", Shown::Switch),
    ("quicklook_path", "QuickLook program yolu", Shown::Name),
    ("look_pictures_open", "Çift tıklama resimleri DirectLook'ta açsın", Shown::Switch),
    ("renderer", "Çizim", Shown::Name),
    ("show_perf_info", "Durum çubuğunda performans bilgisi", Shown::Switch),
    ("git_integration", "Git durumunu göster", Shown::Switch),
    ("ide_button", "Durum çubuğunda \"Düzenleyicide aç\" düğmesi", Shown::Name),
    ("ide_path", "Kod düzenleyici (“Düzenleyicide aç”)", Shown::Name),
    ("state_api", "Betikler açık klasörleri okuyabilsin", Shown::Switch),
    ("text_editor_path", "Metin düzenleyici (F4)", Shown::Name),
    ("terminal_arguments", "Windows Terminal bağımsız değişkenleri", Shown::Name),
    ("layout_direction", "Yerleşim yönü", Shown::Name),
    ("reuse_new_tab", "Yeni sekme zaten açıksa ona geç", Shown::Switch),
    ("drive_menu_on_path_click", "Yol çubuğunda sürücüye tıklayınca sürücü listesini aç", Shown::Switch),
    ("selection_accent", "Seçili dosyalar", Shown::Name),
    ("scroll_past_end", "Son öğenin ötesine kaydır", Shown::Switch),
    ("hide_folder_thumbnails", "Klasörlerin küçük resimlerini gizle", Shown::Switch),
    ("column_view_start_at_folder", "Sütun görünümünü açılan klasörden başlat", Shown::Switch),
    ("column_view_keep_open", "Boş yere tıklayınca sonraki sütunlar açık kalsın", Shown::Switch),
    ("column_view_open_unselected", "Sütun görünümünde klasör hiçbir şey seçilmeden açılsın", Shown::Switch),
    ("folders_follow_sort", "Klasörler sıralamayla birlikte döner", Shown::Switch),
    ("remember_folded_groups", "Daraltılan grupları hatırla", Shown::Switch),
    ("name_column_fills", "Boş kalan genişliği Ad sütunu alsın", Shown::Switch),
    ("file_type_colors", "Dosya adlarını türüne göre renklendir", Shown::Switch),
    ("interface_icons", "Arayüz simgeleri", Shown::Name),
    ("theme_empty_folder_icon", "Boş klasörler için ayrı tema simgesi kullan", Shown::Switch),
    ("home_as_this_pc", "Ana sayfanın adı \"Bu bilgisayar\" olsun", Shown::Switch),
    ("conflict_primary", "Ad çakışmasında öne çıkan yanıt", Shown::Name),
    ("conflict_in_dialog", "Ad çakışmasını pencerenin ortasında sor", Shown::Switch),
    ("extract_on_open", "Arşivleri çift tıklayınca çıkar", Shown::Switch),
    ("mount_disk_images_on_open", "Disk kalıplarını çift tıklayınca bağla", Shown::Switch),
    ("recycle_after_extract", "Çıkardıktan sonra arşivi Geri Dönüşüm Kutusu'na taşı", Shown::Switch),
    ("folder_sizes_button", "Tüm klasör boyutları için düğme", Shown::Switch),
    ("preview_pdf_own", "PDF dosyalarını rustyfiles gösterir", Shown::Switch),
    ("preview_office_reader", "Office dosyalarını rustyfiles okusun", Shown::Name),
    ("preview_html_page", "HTML dosyalarını sayfa olarak göster", Shown::Switch),
    ("swipe_history", "İki parmakla kaydırarak geri veya ileri git", Shown::Switch),
    ("docx_template", "DOCX şablonu", Shown::Name),
    ("middle_click_up", "Orta tuşa tıklayınca üst klasöre çık", Shown::Switch),
    ("middle_drag_scroll", "Tekerleği basılı tutarak listeyi kaydır", Shown::Switch),
    ("rename_arrows", "Ad düzenlenirken ↑ ve ↓ komşu öğenin adına geçer", Shown::Switch),
    ("rename_keep_caret", "↑ ve ↓ ile adlar arasında geçerken imlecin yerini koru", Shown::Switch),
    ("bookmarks_in_new_tab", "Yer imlerini yeni sekmede aç", Shown::Switch),
    ("sidebar_in_new_tab", "Kenar çubuğundakileri yeni sekmede aç", Shown::Switch),
    ("search_as_you_type", "Yazarken alt klasörlerde de ara", Shown::Switch),
    ("quick_search_win_key", "Windows tuşu HyperSearch'ü açsın", Shown::Switch),
    // (issue 6082: the rows that were drawn with no name here, so the Changed list only counted them. The fields of one row share its
    // title, and the list shows them as that one row)
    ("dialog_windows_off", "Windows'un Aç / Kaydet penceresini alan programlar", Shown::Name),
    ("accent_active_tab", "Vurgu rengi pencerenin üstünde", Shown::Name),
    ("accent_address_bar", "Vurgu rengi pencerenin üstünde", Shown::Name),
    ("accent_commandbar", "Vurgu rengi pencerenin üstünde", Shown::Name),
    ("icon_theme", "Dosya ve klasör simgeleri", Shown::Name),
    ("icon_theme_pack", "Dosya ve klasör simgeleri", Shown::Name),
    ("app_icon", "rustyfiles'ın kendi simgesi", Shown::Name),
    ("theme_folder", "Kurulu tema", Shown::Name),
    ("backdrop", "Pencere arka planı", Shown::Name),
    ("selection_fade_ms", "Masaüstü seçiminin solması", Shown::Name),
    ("toolbar_hidden", "Araç çubuğu düğmeleri", Shown::Name),
    ("toolbar_extra", "Araç çubuğu düğmeleri", Shown::Name),
    ("toolbar_order", "Araç çubuğu düğmeleri", Shown::Name),
    ("toolbar_right_order", "Araç çubuğu düğmeleri", Shown::Name),
    ("toolbar_look", "Araç çubuğu düğmeleri", Shown::Name),
    ("toolbar_commands", "Özel komutlar", Shown::Name),
    ("history_excluded", "Klasör geçmişine alınmayan klasörler", Shown::Name),
    ("sidebar_hidden", "Kenar çubuğu bölümleri", Shown::Name),
    ("hidden_drives", "Gizlenen sürücüler", Shown::Name),
    ("hidden_places", "Gizli yerler (bulut ve Linux)", Shown::Name),
    ("home_hidden", "Ana sayfa bölümleri", Shown::Name),
    ("home_split_drives", "Sürücüleri gruplara ayır", Shown::Switch),
    ("home_drives_list", "Sürücüleri liste olarak göster", Shown::Switch),
    ("recent_excluded_exts", "Son kullanılanlarda gizlenecek uzantılar", Shown::Name),
    ("recent_paused_exts", "Son kullanılanlarda gizlenecek uzantılar", Shown::Name),
    ("open_rules", "Dosya türlerine göre programlar", Shown::Name),
    ("space_quicklook", "Boşluk şunu açsın", Shown::Name),
    ("quick_search_keys", "HyperSearch kısayolu", Shown::Name),
    ("quick_search_preview_keys", "HyperSearch'te önizleme kısayolu", Shown::Name),
    ("quick_search_bar_moved", "Çubuğun yeri", Shown::Name),
    ("index_drives", "Dizine alınacak sürücüler", Shown::Name),
    ("index_clouds", "Dizine alınacak sürücüler", Shown::Name),
    ("index_excluded", "Dizine alınmayan klasörler", Shown::Name),
    ("index_let_in", "Dizine alınmayan klasörler", Shown::Name),
    ("thumb_cache_mb", "Küçük resim önbelleği", Shown::Name),
    ("thumb_disk_cache", "Küçük resimleri diske de kaydet", Shown::Switch),
    ("thumb_disk_mb", "Diskteki küçük resim sınırı", Shown::Name),
    ("terminal_path", "Terminal", Shown::Name),
    ("terminal_profile", "Terminal", Shown::Name),
    ("git_path", "Git", Shown::Name),
    // (the Dock's rows that are cards of their own, outside its table: `dock/side_card.rs` and its neighbours)
    ("quick_search_typos", "Yanlış ya da eksik yazılan adları da bul", Shown::Switch),
];

/// The most lines the page reset's dialog names; the rest are counted.
pub(crate) const RESET_LINES: usize = 12;

/// The lines of the page reset's dialog: the changed settings `changed` (from `settings_reset::changed_on`) by their labels, with
/// "now → default" where a word says the value (a switch, a Dock row), in the page's order, one line per row (two fields of one
/// row make one line), at most [`RESET_LINES`], then "ve N ayar daha" for the settings of the lines left out and for fields that
/// have no label here. When not one line has a label, a count with the page's name (`page`, as shown) instead: "and 3 more" with
/// nothing before it said nothing (about 170 page-reset fields have no label until the registry holds their titles).
pub(crate) fn reset_lines(s: &Settings, changed: &[&'static str], page: &str) -> Vec<String> {
    // (each line with the number of changed fields it stands for, so what is left out is counted in one unit, settings, and not
    // rows for the lines past the limit plus fields for the unlabelled)
    let mut lines: Vec<(String, usize)> = Vec::new();
    let mut left: Vec<&'static str> = changed.to_vec();
    let mine = toml::Table::try_from(s).unwrap_or_default();
    let switch = |f: &str| mine.get(f).and_then(|v| v.as_bool()).zip(default_table().get(f).and_then(|v| v.as_bool()));
    let mut named: Vec<(&str, usize)> = Vec::new();
    let mut unnamed = 0;
    for f in left {
        let Some((_, title, shown)) = LABELS.iter().find(|(k, ..)| *k == f) else {
            unnamed += 1;
            continue;
        };
        if let Some(&(_, at)) = named.iter().find(|(t, _)| t == title) {
            lines[at].1 += 1;
            continue;
        }
        named.push((title, lines.len()));
        let words = |on: bool| if on { t!("Açık") } else { t!("Kapalı") }.to_string();
        let values = match shown {
            Shown::Name => None,
            Shown::Switch => switch(f).map(|(now, default)| (words(now), words(default))),
            Shown::Flipped => switch(f).map(|(now, default)| (words(!now), words(!default))),
        };
        // (a label is a Turkish source; the Dock's titles above are shown texts already)
        lines.push((change_line(&crate::settings_keys::title_now(crate::i18n::t(title), s), values), 1));
    }
    let kept = lines.len().min(RESET_LINES);
    let more = lines[kept..].iter().map(|(_, n)| n).sum::<usize>() + unnamed;
    let mut out: Vec<String> = lines.into_iter().take(kept).map(|(line, _)| line).collect();
    if out.is_empty() && more > 0 {
        out.push(t!("{page} sayfasının ayarları: {n}").replace("{page}", page).replace("{n}", &more.to_string()));
    } else if more > 0 {
        out.push(crate::organizer::plural(more, t!("ve 1 ayar daha"), t!("ve {n} ayar daha")));
    }
    out
}

/// A setting's value in words as its row says it ("Açık", "Üç ada"), for the old value of "Recently changed" (design 4.6): the Dock's
/// rows as their controls say it, the desktop's switches and the labelled ones "Açık"/"Kapalı". `None` for a value no short word says
/// yet (a list, a number, a text: `Shown::Name`), which the reset's list leaves out too.
pub(crate) fn value_words(field: &str, s: &Settings) -> Option<String> {
    let words = |on: bool| if on { t!("Açık") } else { t!("Kapalı") }.to_string();
    if let Some(words) = said(field, s) {
        return Some(words);
    }
    let (_, _, shown) = LABELS.iter().find(|(k, ..)| *k == field)?;
    let on = toml::Table::try_from(s).ok()?.get(field)?.as_bool()?;
    match shown {
        Shown::Name => None,
        Shown::Switch => Some(words(on)),
        Shown::Flipped => Some(words(!on)),
    }
}

/// The value of a `Shown::Name` row as its control says it: a number with its unit, a key, a path, and the choices that have a word
/// (issue 6082: "Changed" named such a row and said neither its value nor its default). `None` for a list, and for a choice whose
/// words stand only in its own control.
fn said(field: &str, s: &Settings) -> Option<String> {
    use crate::i18n::pct;
    use crate::settings::{
        AnimPref, BackdropPref, DatePref, FolderAnimPref, GridLines, HeatDate, HeatStyle, InactiveTabStyle,
        LastTabClose, LayoutDirection, NewTabOpens, PlainDrag, SidebarRecyclePlace, SizeUnit, StartupPref, ThemePref, TransferProgress,
    };
    use rf_core::previewpane::PreviewPos;
    use rf_core::thumbcache;
    let or = |text: &str, none: &str| if text.trim().is_empty() { none.to_string() } else { text.to_string() };
    let after = |hours: u32| match hours {
        0 => t!("Hiçbir zaman").to_string(),
        1 => t!("1 saat sonra").to_string(),
        24 => t!("1 gün sonra").to_string(),
        168 => t!("1 hafta sonra").to_string(),
        n => format!("{n} h"),
    };
    Some(match field {
        "selection_fade_ms" => format!("{} ms", crate::settings::selection_fade_ms(s)),
        "background_opacity" => pct((s.background_opacity * 100.).round()),
        "hg_frost" => s.hg_frost.to_string(),
        "hg_tint" => s.hg_tint.to_string(),
        "hg_refraction" => s.hg_refraction.to_string(),
        "hg_saturation" => s.hg_saturation.to_string(),
        "hg_surface" => s.hg_surface.to_string(),
        "text_percent" => pct(s.text_percent.into()),
        "sidebar_text_percent" if s.sidebar_text_percent == 0 => t!("Pencereyle aynı").to_string(),
        "sidebar_text_percent" => pct(s.sidebar_text_percent.into()),
        "sidebar_icon_px" => format!("{} px", s.sidebar_icon_px),
        "sidebar_recent" if s.sidebar_recent == 0 => t!("Kapalı").to_string(),
        "sidebar_recent" => s.sidebar_recent.to_string(),
        "command_bar_height" if s.command_bar_height == 0 => t!("Görünümün kendi yüksekliği").to_string(),
        "command_bar_height" => format!("{} px", s.command_bar_height),
        "tile_name_lines" => s.tile_name_lines.clamp(2, 4).to_string(),
        "default_grid_size" => format!("{} px", crate::folder_view::GRID_SIZES.get(usize::from(s.default_grid_size))?.0),
        "default_row_size" => format!("{} px", crate::folder_view::ROW_SIZES.get(usize::from(s.default_row_size))?),
        "folder_animation_speed" => {
            let speed = s.folder_animation_speed;
            crate::settings_view::animation_speed_choices().into_iter().find(|(v, _)| *v == speed).map_or_else(|| pct(speed.into()), |(_, word)| word)
        }
        "status_clear_hours" => after(s.status_clear_hours),
        "close_unused_tabs_hours" => after(s.close_unused_tabs_hours),
        "copy_speed_limit" if s.copy_speed_limit == 0 => t!("Sınırsız").to_string(),
        "copy_speed_limit" => format!("{} MB/s", s.copy_speed_limit),
        "duplicates_min_mb" if s.duplicates_min_mb == 0 => t!("Her boyut").to_string(),
        "duplicates_min_mb" => rf_core::format::size(u64::from(s.duplicates_min_mb) * 1024 * 1024),
        "quick_search_file_limit" => s.quick_search_file_limit().to_string(),
        "thumb_cache_mb" => format!("{} MB", thumbcache::limit_mb(s.thumb_cache_mb)),
        "thumb_disk_mb" => format!("{} MB", thumbcache::disk_limit_mb(s.thumb_disk_mb)),
        "quick_search_keys" => crate::keymap_editor::pretty(&s.quick_search_keys),
        "quick_search_preview_keys" => or(&crate::keymap_editor::pretty(&s.quick_search_preview_keys), "—"),
        "icon_theme" | "icon_theme_pack" => or(&s.icon_theme_pack, "Windows"),
        "theme_folder" => or(&s.theme_folder, t!("Yok")),
        "font" => or(s.font.as_deref().unwrap_or_default(), t!("Varsayılan")),
        "terminal_path" | "terminal_profile" => or(&s.terminal_path, t!("Otomatik")),
        "git_path" => or(&s.git_path, t!("Otomatik")),
        "quicklook_path" => or(&s.quicklook_path, t!("Otomatik")),
        "text_editor_path" => or(&s.text_editor_path, t!("Otomatik")),
        // (the three parts of one row: the ones that take the accent)
        "accent_active_tab" | "accent_address_bar" | "accent_commandbar" => {
            let parts = [(s.accent_active_tab, t!("Seçili sekme")), (s.accent_address_bar, t!("Adres çubuğu")), (s.accent_commandbar, t!("Komut çubuğu"))];
            or(&parts.iter().filter(|(on, _)| *on).map(|(_, part)| *part).collect::<Vec<_>>().join(", "), t!("Kapalı"))
        }
        "space_quicklook" => crate::settings_view::SpaceOpens::of(s).name().to_string(),
        "theme" => match s.theme {
            ThemePref::System => t!("Sistem ayarını kullan").to_string(),
            ThemePref::Light => crate::i18n::tx("Açık", "Light").to_string(),
            ThemePref::Dark => t!("Koyu").to_string(),
            ThemePref::Black => t!("Siyah (OLED)").to_string(),
        },
        "backdrop" => match s.backdrop {
            BackdropPref::Mica => "Mica".to_string(),
            BackdropPref::MicaAlt => "Mica Alt".to_string(),
            BackdropPref::Acrylic => t!("Akrilik").to_string(),
            BackdropPref::Solid => t!("Düz").to_string(),
            BackdropPref::Glass => "HyperGlass".to_string(),
        },
        "date_format" => match s.date_format {
            DatePref::Application => t!("Göreli (“5 dakika önce”)").to_string(),
            DatePref::System if cfg!(target_os = "linux") => t!("Sistemin").to_string(),
            DatePref::System => t!("Windows'unki").to_string(),
            DatePref::Universal => t!("Evrensel (2026-11-05 13:45)").to_string(),
        },
        "animations" => match s.animations {
            AnimPref::System => t!("Windows ayarına uy").to_string(),
            AnimPref::On => t!("Açık").to_string(),
            AnimPref::Off => t!("Kapalı").to_string(),
        },
        "folder_animations" => match s.folder_animations {
            FolderAnimPref::Off => t!("Kapalı").to_string(),
            FolderAnimPref::Auto => t!("Otomatik (WinUI)").to_string(),
            FolderAnimPref::BottomToTop => t!("Alttan üste").to_string(),
            FolderAnimPref::TopToBottom => t!("Üstten alta").to_string(),
            FolderAnimPref::RightToLeft => t!("Sağdan sola").to_string(),
            FolderAnimPref::LeftToRight => t!("Soldan sağa").to_string(),
        },
        "layout_direction" => match s.layout_direction {
            LayoutDirection::Auto => t!("Otomatik").to_string(),
            LayoutDirection::Ltr => t!("Soldan sağa").to_string(),
            LayoutDirection::Rtl => t!("Sağdan sola").to_string(),
        },
        "inactive_tab_style" => match s.inactive_tab_style {
            InactiveTabStyle::Off => t!("Kapalı").to_string(),
            InactiveTabStyle::Dividers => t!("Ayırıcı çizgiler").to_string(),
            InactiveTabStyle::ThickDividers => t!("Kalın ayırıcılar").to_string(),
            InactiveTabStyle::Outlines => t!("İnce çerçeve").to_string(),
            InactiveTabStyle::Pills => t!("Yumuşak dolgu").to_string(),
        },
        "grid_lines" => match s.grid_lines {
            GridLines::Off => t!("Yok").to_string(),
            GridLines::Horizontal => t!("Yatay").to_string(),
            GridLines::Vertical => t!("Dikey").to_string(),
            GridLines::Both => t!("İkisi de").to_string(),
        },
        "size_column_unit" => match s.size_column_unit {
            SizeUnit::Auto => t!("Otomatik").to_string(),
            SizeUnit::Bytes => t!("Bayt").to_string(),
            SizeUnit::Kb => rf_core::format::unit_name(1).to_string(),
            SizeUnit::Mb => rf_core::format::unit_name(2).to_string(),
            SizeUnit::Gb => rf_core::format::unit_name(3).to_string(),
        },
        "heatmap_style" => match s.heatmap_style {
            HeatStyle::Row => t!("Tüm satır").to_string(),
            HeatStyle::Column => t!("Yaş sütunu").to_string(),
        },
        "heatmap_date" => match s.heatmap_date {
            HeatDate::Latest => t!("En yenisi (değiştirme veya oluşturma)").to_string(),
            HeatDate::Modified => t!("Yalnızca değiştirme tarihi").to_string(),
        },
        "preview_position" => match s.preview_position {
            PreviewPos::Right => t!("Sağda").to_string(),
            PreviewPos::Bottom => t!("Altta").to_string(),
        },
        "sidebar_recycle_place" => match s.sidebar_recycle_place {
            SidebarRecyclePlace::Bottom => t!("En altta").to_string(),
            SidebarRecyclePlace::List => t!("Listede").to_string(),
            SidebarRecyclePlace::Pinned => t!("Sabitlenenlerde").to_string(),
        },
        "transfer_progress" => match s.transfer_progress {
            TransferProgress::StatusBar => t!("Durum çubuğu").to_string(),
            TransferProgress::FloatingCard => t!("Yüzen kart").to_string(),
            TransferProgress::StatusCenter => t!("Yalnız Durum Merkezi").to_string(),
        },
        "startup" => match s.startup {
            StartupPref::Continue => t!("Kaldığınız yerden devam edin").to_string(),
            StartupPref::NewTab => t!("Yeni sekme aç").to_string(),
            StartupPref::Pages => t!("Belirli sayfaları aç").to_string(),
        },
        "new_tab_opens" => match s.new_tab_opens {
            NewTabOpens::Home => t!("Ana sayfa").to_string(),
            NewTabOpens::Current => t!("Açık olan klasör").to_string(),
            NewTabOpens::Folder => t!("Seçtiğim klasör").to_string(),
        },
        "last_tab_close" => match s.last_tab_close {
            LastTabClose::Window => t!("Pencereyi kapat").to_string(),
            LastTabClose::Home => t!("Ana sayfaya dön").to_string(),
        },
        "plain_drag" => match s.plain_drag {
            PlainDrag::Auto => t!("Windows gibi: aynı sürücüde taşı, başka sürücüye kopyala").to_string(),
            PlainDrag::Move => t!("Her zaman taşı").to_string(),
            PlainDrag::Copy => t!("Her zaman kopyala").to_string(),
        },
        "decimal_sizes" | "binary_prefixes" => {
            if s.decimal_sizes {
                t!("1 KB = 1000 bayt").to_string()
            } else if s.binary_prefixes {
                t!("1 KiB = 1024 bayt").to_string()
            } else {
                t!("1 KB = 1024 bayt").to_string()
            }
        }
        _ => return None,
    })
}

/// The titles of DirectLook's rows by the field of `directlook.toml` they write, as [`LABELS`] holds those of `settings.toml`
/// (issue 6082: the Changed list could only count them).
pub(crate) const LOOK_LABELS: &[(&str, &str)] = &[
    ("look_system_wide", "Explorer ve masaüstünde de Boşluk ile önizle"),
    ("look_backdrop", "Arka plan"),
    ("look_topmost", "Her zaman üstte"),
    ("look_show_in_taskbar", "Görev çubuğunda göster"),
    ("look_tray_icon", "Bildirim alanında DirectLook simgesi"),
    ("look_focus_on_open", "Açılınca pencereyi odakla"),
    ("look_close_on_lost_focus", "Başka pencereye geçince kapat"),
    ("look_keys_from_list", "Önizlemenin tuşları listeden de çalışsın"),
    ("look_transition", "Geçiş animasyonu"),
    ("look_show_reload", "Yeniden yükle düğmesi"),
    ("look_fit_each_file", "Pencere her dosyaya uysun"),
    ("look_auto_reload", "Dosya değişince yeniden yükle"),
    ("look_image_theme", "Resim zemini"),
    ("look_pdf_borderless", "PDF kenarlığını gizle"),
    ("look_loop", "Videoları döngüde oynat"),
    ("look_muted", "Videoları sessiz başlat"),
    ("look_text_line_numbers", "Metinde satır numaraları"),
    ("look_text_wrap", "Metinde sözcük kaydırma"),
    ("look_f3d", "3B modelleri F3D ile göster"),
    ("look_text_font", "Metin yazı tipi"),
    ("look_text_font_size", "Metin boyutu"),
    ("look_ext_allow_mode", "DirectLook hangi dosyaları önizlesin"),
    ("look_ext_allowlist", "Önizlenecek uzantılar"),
    ("look_ext_blocklist", "Önizlenmeyecek uzantılar"),
];

/// The value of a DirectLook row in words, as [`value_words`] gives those of `settings.toml`.
pub(crate) fn look_value_words(field: &str, l: &crate::look::config::LookSettings) -> Option<String> {
    use crate::settings::{LookBackdrop, LookImageTheme};
    let or = |text: &str, none: &str| if text.trim().is_empty() { none.to_string() } else { text.to_string() };
    Some(match field {
        "look_backdrop" => match l.look_backdrop {
            LookBackdrop::Mica => "Mica".to_string(),
            LookBackdrop::Acrylic => "Acrylic".to_string(),
            LookBackdrop::Tabbed => t!("Mica (sekmeli)").to_string(),
            LookBackdrop::None => t!("Düz renk").to_string(),
        },
        "look_image_theme" => match l.look_image_theme {
            LookImageTheme::Dark => t!("Koyu").to_string(),
            LookImageTheme::Light => t!("Aydınlık").to_string(),
        },
        "look_text_font" => or(&l.look_text_font, t!("Varsayılan")),
        "look_text_font_size" => format!("{} px", l.look_text_font_size.round()),
        "look_ext_allow_mode" => if l.look_ext_allow_mode { t!("Yalnızca listedekiler") } else { t!("Hepsi, listedekiler hariç") }.to_string(),
        "look_ext_allowlist" => or(&l.look_ext_allowlist, "—"),
        "look_ext_blocklist" => or(&l.look_ext_blocklist, "—"),
        _ => {
            let on = toml::Table::try_from(l.clone()).ok()?.get(field)?.as_bool()?;
            if on { t!("Açık") } else { t!("Kapalı") }.to_string()
        }
    })
}

/// "Gizli öğeleri göster: Açık → Kapalı", or the label alone.
fn change_line(title: &str, values: Option<(String, String)>) -> String {
    match values {
        Some((now, default)) => format!("{title}: {now} → {default}"),
        None => title.to_string(),
    }
}

/// The place of `field`, if it is a field of `Settings`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn place_of(field: &str) -> Option<&'static Place> {
    PLACEMENT.iter().find(|p| p.field == field)
}

/// What the row's "Copy link" copies (design 4.13, M31): the command line that opens the setting's page at its row,
/// `rustyfiles.exe --settings=dock/dock#dock_autohide`. `None` for a field with no page.
pub(crate) fn link_of(field: &str) -> Option<String> {
    let page = place_of(field)?.page?;
    Some(format!("rustyfiles.exe --settings={}#{field}", page.address()))
}

// ---------------------------------------------------------------- the trail of the redesign's renames and moves (design 4.14, M31)

/// The last version whose search results still say "Renamed from …" for the names this redesign changed (two versions after the
/// one it ships in), and the last whose pages still say "Moved here from …" (one version). Set by the lead when the branch merges:
/// the old names stay search words after that (`settings_search::OLD_NAMES`), only the lines go.
pub(crate) const RENAMED_UNTIL: &str = "1.3.6";
pub(crate) const MOVED_UNTIL: &str = "1.3.5";

/// Whether a trail is still shown in version `now`: its release numbers are at most `until`'s (a beta of a version counts as that
/// version; a number that cannot be read shows the trail, which is the harmless side).
pub(crate) fn trail_shown(now: &str, until: &str) -> bool {
    fn nums(v: &str) -> Option<(u32, u32, u32)> {
        let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let mut it = core.split('.').map(|n| n.parse::<u32>().ok());
        Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
    }
    match (nums(now), nums(until)) {
        (Some(n), Some(u)) => n <= u,
        _ => true,
    }
}

/// The pages whose settings stood elsewhere, or under another name, before this redesign (design 3.6's old paths): the old name,
/// a Turkish source, said once under the page's title while [`MOVED_UNTIL`] holds.
pub(crate) const MOVED_HERE: &[(crate::settings_nav::Sub, &str)] = &[
    (crate::settings_nav::Sub::FilesCopy, "İşlemler ve bildirimler"),
    (crate::settings_nav::Sub::Scrolling, "Kaydırma ve fare"),
];

/// The "Moved here from …" line of a page, while it is shown.
pub(crate) fn moved_line(sub: crate::settings_nav::Sub) -> Option<String> {
    moved_line_in(env!("CARGO_PKG_VERSION"), sub)
}

fn moved_line_in(now: &str, sub: crate::settings_nav::Sub) -> Option<String> {
    if !trail_shown(now, MOVED_UNTIL) {
        return None;
    }
    let (_, old) = MOVED_HERE.iter().find(|(s, _)| *s == sub)?;
    Some(t!("Buraya ‘{x}’ sayfasından taşındı").replace("{x}", crate::i18n::t(old)))
}

/// The names of the fields of `struct Settings`, read from its source in declaration order (the way the Dock page's tests read
/// it), so the tests see a new field the moment it is written, even one that leaves no key in the default's file.
#[cfg(test)]
pub(crate) fn struct_fields() -> Vec<&'static str> {
    let src = include_str!("../../rf-settings/src/lib.rs");
    let body = src.split_once("\npub struct Settings {").expect("struct Settings in rf-settings").1;
    let body = body.split_once("\n}").expect("the end of struct Settings").0;
    body.lines()
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix("pub ")?;
            let (name, _) = rest.split_once(':')?;
            let name = name.trim();
            name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_').then_some(name)
        })
        .collect()
}

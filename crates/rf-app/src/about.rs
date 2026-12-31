//! What this copy is: its version, the name Windows groups its windows under, the About page, and starting it once more.

use gpui::*;
use rf_ui::{FluentBuilder as _, Icon, IconName as L, v_flex};

use crate::settings_view::{button, card, expander_plain, open_url, section, sub};
use crate::t;
use crate::theme::Palette;

/// The name as people read it.
pub const NAME: &str = "WRFE";
/// What the letters stand for.
pub const LONG_NAME: &str = "Windows Rusty File Explorer";

/// The program this one was made from: its file explorer, by Özer Güzel, under the MIT licence.
const ORIGIN_URL: &str = "https://github.com/gelenmedya/rustyfiles";

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// "1.0.0 · 2026.12.31": the version and the day it was built.
pub fn version_full() -> String {
    let built = env!("WRFE_BUILT").parse::<i64>().ok().and_then(|s| chrono::DateTime::from_timestamp(s, 0));
    let when = built.map(|t| t.with_timezone(&chrono::Local).format("%Y.%m.%d").to_string()).unwrap_or_default();
    format!("{} · {when}", version())
}

/// The AppUserModelID of our windows: the one the installer's shortcuts carry, so a window and its pinned shortcut are one button.
pub fn window_app_id() -> &'static str {
    "WRFE.FileExplorer"
}

/// Starts this program once more with `args` (a window of its own for a folder or a file).
pub(crate) fn start_again(args: Vec<String>) {
    std::thread::spawn(move || {
        let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(&args).spawn());
        if let Err(e) = started {
            log::warn!("cannot start {NAME} {args:?}: {e}");
        }
    });
}

/// The About page.
pub(crate) fn page(p: &Palette, cx: &mut App) -> Vec<AnyElement> {
    let ver = version_full();
    let version = format!("{} {ver}", t!("Sürüm:"));
    let pp = *p;
    vec![
        v_flex()
            .px_1()
            .pt_2()
            .pb_3()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(Icon::new(L::FolderOpen).size(px(34.)).text_color(p.accent))
                    .child(div().text_size(px(30.)).font_weight(FontWeight::BOLD).text_color(p.text).child(NAME)),
            )
            .child(div().text_sm().text_color(p.text_secondary).child(LONG_NAME))
            .into_any_element(),
        card(p, L::Info, NAME, Some(&version), button("copy-ver", p, t!("Kopyala"), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(format!("{NAME} {ver}"))))),
        crate::wrfe_link::setup_card(p),
        section(p, t!("Açık kaynak")),
        card(
            p,
            L::Heart,
            t!("rustyfiles'tan yapıldı"),
            Some(t!("WRFE, Özer Güzel'in (gelenmedya) MIT lisanslı rustyfiles dosya gezgininden türetildi. Bağımsız bir programdır; hatalarını rustyfiles'a bildirmeyin.")),
            button("origin", p, "GitHub", |_, _| open_url(ORIGIN_URL)),
        ),
        expander_plain("mit-license", p, L::ScrollText, t!("Lisans"), "MIT", move || vec![notice(&pp, include_str!("../../../LICENSE"))], cx),
        expander_plain(
            "libs",
            p,
            L::Library,
            t!("Üçüncü taraf kütüphaneler"),
            "",
            move || {
                [
                    ("GPUI", "Apache-2.0"),
                    ("windows-rs", "MIT / Apache-2.0"),
                    ("Lucide icons", "ISC"),
                    ("zip, sevenz-rust2, tar, flate2, zstd", "MIT / Apache-2.0"),
                    ("notify", "CC0 / Artistic-2.0"),
                    ("chrono, serde, toml", "MIT / Apache-2.0"),
                ]
                .iter()
                .map(|(n, l)| sub(&pp, n, Some(l), div().into_any_element()))
                .collect()
            },
            cx,
        ),
    ]
}

/// A licence's text, a paragraph at a time.
fn notice(p: &Palette, text: &'static str) -> AnyElement {
    v_flex()
        .px_4()
        .py_2()
        .gap_2()
        .children(text.replace("\r\n", "\n").split("\n\n").map(|paragraph| div().whitespace_normal().text_xs().text_color(p.text_secondary).child(paragraph.trim().replace('\n', " "))))
        .when(false, |d| d)
        .into_any_element()
}

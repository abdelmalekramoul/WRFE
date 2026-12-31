//! The window: drawn by itself in Windows' own colors, light or dark, left to right or right to left. Every button is a real Windows
//! button (it can be reached with Tab and read out loud); only its look is ours.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::{
    FillModeAlternate, GdipAddPathArc, GdipAddPathLine, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDrawLine, GdipDrawPath, GdipFillEllipse, GdipFillPath, GdipSetPenEndCap, GdipSetPenStartCap, GdipSetSmoothingMode, GdiplusStartup,
    GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound, SmoothingModeAntiAlias, UnitPixel,
};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, SetScrollInfo, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};
use wrfe_reg::{Feature, Mode, win::User};

use crate::act::{self, Env};
use crate::layout::{Font, Item, Look, Metrics, Rect, mirror, place};
use crate::os;
use crate::pages::{CheckState, Id, KINDS, Page, SHOWS, Tone, View};
use crate::report::{Check, Shown};
use crate::words::{Lang, W, fill};

const CLASS: PCWSTR = w!("WrfeSetupWindow");
const NAV_W: i32 = 208;
const PAD: i32 = 30;
/// Something a worker finished is in [`NEWS`].
const WM_NEWS: u32 = WM_APP + 1;

enum News {
    Checked(usize, Result<Check, String>),
    Shown(usize, usize, Result<Shown, String>),
}
static NEWS: Mutex<Vec<News>> = Mutex::new(Vec::new());

#[derive(Clone, Copy)]
struct Colors {
    back: u32,
    side: u32,
    card: u32,
    line: u32,
    text: u32,
    soft: u32,
    accent: u32,
    on_accent: u32,
    good: u32,
    bad: u32,
    warn: u32,
    info: u32,
}

const LIGHT: Colors = Colors {
    back: 0xF7F7F8, side: 0xEEEEF0, card: 0xFFFFFF, line: 0xDCDCE0, text: 0x1B1B1F, soft: 0x5A5A63, accent: 0xB8460E, on_accent: 0xFFFFFF,
    good: 0x1F7A4D, bad: 0xB42318, warn: 0x8A5A00, info: 0x3553C4,
};
const DARK: Colors = Colors {
    back: 0x1C1C1F, side: 0x242428, card: 0x2A2A2E, line: 0x3E3E44, text: 0xF3F3F4, soft: 0xB9B9C2, accent: 0xEC8A52, on_accent: 0x1B1B1F,
    good: 0x57CB93, bad: 0xFF8A80, warn: 0xF2BF4E, info: 0x9DB2FF,
};

impl Colors {
    fn now() -> (Colors, bool) {
        let mut hc = HIGHCONTRASTW { cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        let asked = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, Some(&mut hc as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok();
        if asked && hc.dwFlags.contains(HCF_HIGHCONTRASTON) {
            // the user's own contrast colors, and no others
            let c = |i| {
                let v = unsafe { GetSysColor(i) };
                (v & 0xFF) << 16 | (v & 0xFF00) | (v >> 16 & 0xFF)
            };
            let (back, text, accent, on) = (c(COLOR_WINDOW), c(COLOR_WINDOWTEXT), c(COLOR_HIGHLIGHT), c(COLOR_HIGHLIGHTTEXT));
            return (
                Colors { back, side: back, card: back, line: text, text, soft: text, accent, on_accent: on, good: text, bad: text, warn: text, info: text },
                false,
            );
        }
        let (mut light, mut len) = (1u32, 4u32);
        let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some(&mut light as *mut u32 as *mut _), Some(&mut len)) };
        if light == 0 { (DARK, true) } else { (LIGHT, false) }
    }

    fn tone(&self, t: Tone) -> u32 {
        match t {
            Tone::Good => self.good,
            Tone::Bad => self.bad,
            Tone::Warn => self.warn,
            Tone::Info => self.info,
            Tone::Wait => self.soft,
        }
    }
}

/// `a` with a little of `b` in it.
fn mix(a: u32, b: u32, part: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = ((a >> s & 0xFF) as f32, (b >> s & 0xFF) as f32);
        ((x + (y - x) * part).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn gdi(c: u32) -> COLORREF {
    COLORREF((c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF))
}

struct App {
    hwnd: HWND,
    env: Env,
    view: View,
    colors: Colors,
    fonts: HashMap<Font, HFONT>,
    scale: f32,
    /// What is painted, in window pixels before scrolling.
    items: Vec<Item>,
    buttons: HashMap<Id, HWND>,
    looks: HashMap<u16, (String, Look, bool)>,
    height: i32,
    scroll: i32,
    hot: u16,
    /// The log as last read: its size and time.
    log: Option<(u64, std::time::SystemTime)>,
    since: u64,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Works on the window's state. Nothing that sends a message to our own window may happen inside.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn lang_file(env: &Env) -> std::path::PathBuf {
    env.data.join("setup-language.txt")
}

/// The language the user chose here, else Windows' own.
pub fn language(env: &Env) -> Lang {
    match std::fs::read_to_string(lang_file(env)).unwrap_or_default().trim() {
        "ar" => return Lang::Ar,
        "en" => return Lang::En,
        _ => {}
    }
    const ARABIC: u16 = 0x01;
    if unsafe { GetUserDefaultUILanguage() } & 0x3FF == ARABIC { Lang::Ar } else { Lang::En }
}

fn boxed(owner: Option<HWND>, title: &str, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let rtl = text.chars().any(|c| ('\u{600}'..='\u{6FF}').contains(&c));
    let style = if rtl { style | MB_RTLREADING | MB_RIGHT } else { style };
    unsafe { MessageBoxW(owner, &HSTRING::from(text), &HSTRING::from(title), style) }
}

pub fn message(title: &str, text: &str) {
    boxed(None, title, text, MB_OK | MB_ICONWARNING | MB_SETFOREGROUND);
}

pub fn retry(title: &str, text: &str) -> bool {
    boxed(None, title, text, MB_RETRYCANCEL | MB_ICONINFORMATION | MB_SETFOREGROUND) == IDRETRY
}

// ------------------------------------------------------------------------------------------------ drawing

struct Pen(*mut GpGraphics);

impl Pen {
    fn on(dc: HDC) -> Pen {
        let mut g = std::ptr::null_mut();
        unsafe {
            GdipCreateFromHDC(dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        }
        Pen(g)
    }

    fn argb(c: u32) -> u32 {
        0xFF00_0000 | c
    }

    /// A rounded panel, filled and with a line around it.
    fn panel(&self, r: Rect, radius: f32, fill: u32, line: Option<(u32, f32)>) {
        unsafe {
            let mut path: *mut GpPath = std::ptr::null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            let (x, y, w, h) = (r.x as f32 + 0.5, r.y as f32 + 0.5, r.w as f32 - 1.0, r.h as f32 - 1.0);
            let d = (radius * 2.0).min(h).min(w);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            let mut b: *mut GpSolidFill = std::ptr::null_mut();
            GdipCreateSolidFill(Self::argb(fill), &mut b);
            GdipFillPath(self.0, b as *mut GpBrush, path);
            GdipDeleteBrush(b as *mut GpBrush);
            if let Some((c, width)) = line {
                let mut p: *mut GpPen = std::ptr::null_mut();
                GdipCreatePen1(Self::argb(c), width, UnitPixel, &mut p);
                GdipDrawPath(self.0, p, path);
                GdipDeletePen(p);
            }
            GdipDeletePath(path);
        }
    }

    fn dot(&self, r: Rect, c: u32) {
        unsafe {
            let mut b: *mut GpSolidFill = std::ptr::null_mut();
            GdipCreateSolidFill(Self::argb(c), &mut b);
            GdipFillEllipse(self.0, b as *mut GpBrush, r.x as f32, r.y as f32, r.w as f32, r.h as f32);
            GdipDeleteBrush(b as *mut GpBrush);
        }
    }

    fn lines(&self, points: &[(f32, f32)], c: u32, width: f32) {
        unsafe {
            let mut p: *mut GpPen = std::ptr::null_mut();
            GdipCreatePen1(Self::argb(c), width, UnitPixel, &mut p);
            GdipSetPenStartCap(p, LineCapRound);
            GdipSetPenEndCap(p, LineCapRound);
            for s in points.windows(2) {
                GdipDrawLine(self.0, p, s[0].0, s[0].1, s[1].0, s[1].1);
            }
            GdipDeletePen(p);
        }
    }

    /// The round mark of a state: a tick, a cross, an exclamation mark, an "i", or three dots.
    fn mark(&self, r: Rect, tone: Tone, c: &Colors) {
        let (x, y, s) = (r.x as f32, r.y as f32, r.w as f32);
        let at = |a: f32, b: f32| (x + a * s, y + b * s);
        let ink = if c.back == c.good { c.text } else { c.card };
        self.dot(r, c.tone(tone));
        let w = s * 0.11;
        match tone {
            Tone::Good => self.lines(&[at(0.28, 0.52), at(0.44, 0.67), at(0.72, 0.35)], ink, w),
            Tone::Bad => {
                self.lines(&[at(0.33, 0.33), at(0.67, 0.67)], ink, w);
                self.lines(&[at(0.67, 0.33), at(0.33, 0.67)], ink, w);
            }
            Tone::Warn => {
                self.lines(&[at(0.5, 0.25), at(0.5, 0.55)], ink, w);
                self.lines(&[at(0.5, 0.74), at(0.5, 0.75)], ink, w * 1.2);
            }
            Tone::Info => {
                self.lines(&[at(0.5, 0.47), at(0.5, 0.74)], ink, w);
                self.lines(&[at(0.5, 0.27), at(0.5, 0.28)], ink, w * 1.2);
            }
            Tone::Wait => {
                for i in [0.28, 0.5, 0.72] {
                    self.lines(&[at(i, 0.5), at(i + 0.005, 0.5)], ink, w);
                }
            }
        }
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

fn words(dc: HDC, font: HFONT, text: &str, r: Rect, color: u32, rtl: bool, extra: DRAW_TEXT_FORMAT) {
    let mut t: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h };
    let side = if rtl { DT_RTLREADING | DT_RIGHT } else { DT_LEFT };
    unsafe {
        SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, gdi(color));
        // (a center asked for wins over the side)
        let side = if extra.contains(DT_CENTER) { side & !(DT_RIGHT | DT_LEFT) } else { side };
        DrawTextW(dc, &mut t, &mut rc, side | DT_NOPREFIX | extra);
    }
}

fn fill_rect(dc: HDC, r: RECT, c: u32) {
    unsafe {
        let b = CreateSolidBrush(gdi(c));
        FillRect(dc, &r, b);
        let _ = DeleteObject(b.into());
    }
}

/// Draws into a picture first, so that nothing flickers.
fn buffered(dc: HDC, r: RECT, draw: impl FnOnce(HDC)) {
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    unsafe {
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bmp.into());
        let _ = SetViewportOrgEx(mem, -r.left, -r.top, None);
        draw(mem);
        let _ = SetViewportOrgEx(mem, 0, 0, None);
        let _ = BitBlt(dc, r.left, r.top, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
    }
}

fn paint(app: &App, dc: HDC, client: RECT) {
    let c = &app.colors;
    let rtl = app.view.lang.rtl();
    let px = |v: i32| (v as f32 * app.scale).round() as i32;
    fill_rect(dc, client, c.back);
    let nav = if rtl { RECT { left: client.right - px(NAV_W), ..client } } else { RECT { right: px(NAV_W), ..client } };
    fill_rect(dc, nav, c.side);
    let pen = Pen::on(dc);
    for i in &app.items {
        let mut r = i.rect();
        r.y -= app.scroll;
        if r.bottom() < client.top || r.y > client.bottom {
            continue;
        }
        match i {
            Item::Text { text, font, soft, .. } => words(dc, app.fonts[font], text, r, if *soft { c.soft } else { c.text }, rtl, DT_WORDBREAK),
            Item::Panel { tone, .. } => {
                let (fill, line) = match tone {
                    Some(t) => (mix(c.card, c.tone(*t), 0.10), mix(c.line, c.tone(*t), 0.45)),
                    None => (c.card, c.line),
                };
                pen.panel(r, 8.0 * app.scale, fill, Some((line, app.scale.max(1.0))));
            }
            Item::Mark { tone, .. } => pen.mark(r, *tone, c),
            Item::Dot { .. } => pen.dot(r, c.accent),
            Item::Button { .. } => {}
        }
    }
    // the name, above the list of pages
    let title = Rect { x: nav.left + px(22), y: px(24), w: px(NAV_W - 44), h: px(30) };
    words(dc, app.fonts[&Font::Section], "WRFE", title, c.accent, rtl, DT_SINGLELINE | DT_VCENTER);
}

fn draw_button(app: &App, d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as u16;
    let Some((label, look, enabled)) = app.looks.get(&id) else { return };
    let c = &app.colors;
    let rtl = app.view.lang.rtl();
    let s = app.scale;
    let px = |v: i32| (v as f32 * s).round() as i32;
    let r = Rect { x: d.rcItem.left, y: d.rcItem.top, w: d.rcItem.right - d.rcItem.left, h: d.rcItem.bottom - d.rcItem.top };
    let (hot, down) = (app.hot == id && *enabled, d.itemState.0 & ODS_SELECTED.0 != 0);
    let focus = d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
    let behind = if matches!(look, Look::Nav(_) | Look::Quiet) { c.side } else { c.back };
    let dim = |col: u32| if *enabled { col } else { mix(col, behind, 0.55) };
    let press = |col: u32| if down { mix(col, c.text, 0.12) } else { col };
    buffered(d.hDC, d.rcItem, |dc| {
        fill_rect(dc, d.rcItem, behind);
        let pen = Pen::on(dc);
        let line = s.max(1.0);
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
        match look {
            Look::Primary => {
                let fill = if hot { mix(c.accent, c.text, 0.10) } else { c.accent };
                pen.panel(r, 6.0 * s, dim(press(fill)), None);
                words(dc, app.fonts[&Font::Strong], label, r, dim(c.on_accent), rtl, center);
            }
            Look::Plain | Look::Cell(_) => {
                let tone = if let Look::Cell(t) = look { *t } else { None };
                let base = tone.map_or(c.card, |t| mix(c.card, c.tone(t), 0.14));
                let edge = tone.map_or(c.line, |t| mix(c.line, c.tone(t), 0.6));
                pen.panel(r, 6.0 * s, dim(press(if hot { mix(base, c.text, 0.05) } else { base })), Some((dim(edge), line)));
                let ink = tone.map_or(c.text, |t| c.tone(t));
                words(dc, app.fonts[&Font::Body], label, r, dim(ink), rtl, center);
            }
            Look::Nav(on) => {
                if *on || hot {
                    pen.panel(r, 6.0 * s, press(if *on { c.card } else { mix(c.side, c.text, 0.05) }), None);
                }
                if *on {
                    let bar = Rect { x: if rtl { r.x + r.w - px(4) } else { r.x + px(1) }, y: r.y + px(9), w: px(3), h: r.h - px(18) };
                    pen.panel(bar, 1.5 * s, c.accent, None);
                }
                let inside = Rect { x: r.x + px(14), w: r.w - px(28), ..r };
                words(dc, app.fonts[if *on { &Font::Strong } else { &Font::Body }], label, inside, c.text, rtl, DT_VCENTER | DT_SINGLELINE);
            }
            Look::Quiet => {
                let inside = Rect { x: r.x + px(14), w: r.w - px(28), ..r };
                words(dc, app.fonts[&Font::Body], label, inside, if hot { c.text } else { c.soft }, rtl, DT_VCENTER | DT_SINGLELINE);
            }
            Look::Switch { on, text } => {
                pen.panel(r, 8.0 * s, press(if hot { mix(c.card, c.text, 0.03) } else { c.card }), Some((c.line, line)));
                let pad = px(14);
                let tw = r.w - 2 * pad - px(64);
                let x = if rtl { r.x + r.w - pad - tw } else { r.x + pad };
                let (_, th) = measure(dc, app.fonts[&Font::Strong], label, tw);
                words(dc, app.fonts[&Font::Strong], label, Rect { x, y: r.y + pad, w: tw, h: th }, dim(c.text), rtl, DT_WORDBREAK);
                words(dc, app.fonts[&Font::Body], text, Rect { x, y: r.y + pad + th + px(2), w: tw, h: r.h }, dim(c.soft), rtl, DT_WORDBREAK);
                let (sw, sh) = (px(42), px(22));
                let track = Rect { x: if rtl { r.x + pad } else { r.x + r.w - pad - sw }, y: r.y + (r.h - sh) / 2, w: sw, h: sh };
                let (fill, edge, knob) = if *on { (c.accent, c.accent, c.on_accent) } else { (c.card, c.soft, c.soft) };
                pen.panel(track, sh as f32 / 2.0, dim(fill), Some((dim(edge), line * 1.5)));
                let k = px(12);
                // (on is at the far end: right, and left where everything runs from right to left)
                let far = *on != rtl;
                let kx = if far { track.x + sw - k - px(5) } else { track.x + px(5) };
                pen.dot(Rect { x: kx, y: track.y + (sh - k) / 2, w: k, h: k }, dim(knob));
            }
        }
        if focus {
            let g = px(2);
            let ring = Rect { x: r.x + g, y: r.y + g, w: r.w - 2 * g, h: r.h - 2 * g };
            unsafe {
                let mut path: *mut GpPath = std::ptr::null_mut();
                GdipCreatePath(FillModeAlternate, &mut path);
                let (x, y, w, h) = (ring.x as f32 + 0.5, ring.y as f32 + 0.5, ring.w as f32 - 1.0, ring.h as f32 - 1.0);
                GdipAddPathLine(path, x, y, x + w, y);
                GdipAddPathLine(path, x + w, y, x + w, y + h);
                GdipAddPathLine(path, x + w, y + h, x, y + h);
                GdipClosePathFigure(path);
                let mut p: *mut GpPen = std::ptr::null_mut();
                let ink = if matches!(look, Look::Primary) { c.on_accent } else { c.text };
                GdipCreatePen1(Pen::argb(ink), line * 1.5, UnitPixel, &mut p);
                GdipDrawPath(pen.0, p, path);
                GdipDeletePen(p);
                GdipDeletePath(path);
            }
        }
    });
}

fn measure(dc: HDC, font: HFONT, text: &str, w: i32) -> (i32, i32) {
    let mut t: Vec<u16> = text.encode_utf16().collect();
    let mut r = RECT { left: 0, top: 0, right: w, bottom: 0 };
    unsafe {
        let old = SelectObject(dc, font.into());
        DrawTextW(dc, &mut t, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(dc, old);
    }
    (r.right, r.bottom)
}

// ------------------------------------------------------------------------------------------------ the window

fn make_fonts(scale: f32, old: &mut HashMap<Font, HFONT>) {
    for (_, f) in old.drain() {
        let _ = unsafe { DeleteObject(f.into()) };
    }
    for (font, size, weight) in [(Font::Title, 24.0, 600), (Font::Section, 17.0, 600), (Font::Strong, 14.5, 600), (Font::Body, 14.5, 400)] {
        let mut l = LOGFONTW { lfHeight: -(size * scale).round() as i32, lfWeight: weight, lfCharSet: DEFAULT_CHARSET, lfQuality: CLEARTYPE_QUALITY, ..Default::default() };
        for (i, c) in "Segoe UI".encode_utf16().enumerate() {
            l.lfFaceName[i] = c;
        }
        old.insert(font, unsafe { CreateFontIndirectW(&l) });
    }
}

/// Lays the page out anew and brings the buttons in line with it.
fn relayout(keep_scroll: bool) {
    struct Want {
        id: Id,
        at: Rect,
        label: String,
        enabled: bool,
    }
    let Some((hwnd, want, known, height)) = with(|app| {
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(app.hwnd, &mut client) };
        let dc = unsafe { GetDC(Some(app.hwnd)) };
        let fonts = &app.fonts;
        let m = Metrics { scale: app.scale, measure: &|f, t, w| measure(dc, fonts[&f], t, w) };
        let (nav, pad) = (m.px(NAV_W), m.px(PAD));
        let width = (client.right - nav - 2 * pad).max(m.px(300)).min(m.px(820));
        let (mut items, end) = place(&app.view.blocks(), nav + pad, m.px(26), width, &m);
        // the list of pages, which does not scroll
        let (nx, nw, nh) = (m.px(12), nav - m.px(24), m.px(38));
        let fixed = |i: usize| m.px(70) + i as i32 * (nh + m.px(4));
        let mut side: Vec<Item> = Page::ALL
            .iter()
            .enumerate()
            .map(|(i, p)| Item::Button {
                at: Rect { x: nx, y: fixed(i), w: nw, h: nh },
                id: Id::Nav(*p),
                label: app.view.w(p.name()),
                look: Look::Nav(*p == app.view.page),
                enabled: true,
            })
            .collect();
        let foot = (client.bottom - m.px(94)).max(fixed(4) + m.px(10));
        for (i, (id, w)) in [(Id::OpenWrfe, W::OpenWrfe), (Id::Lang, W::OtherLang)].into_iter().enumerate() {
            side.push(Item::Button { at: Rect { x: nx, y: foot + i as i32 * m.px(40), w: nw, h: m.px(36) }, id, label: app.view.w(w), look: Look::Quiet, enabled: true });
        }
        unsafe { ReleaseDC(Some(app.hwnd), dc) };
        if app.view.lang.rtl() {
            mirror(&mut items, client.right);
            mirror(&mut side, client.right);
        }
        app.height = end + m.px(20);
        if !keep_scroll {
            app.scroll = 0;
        }
        app.scroll = app.scroll.clamp(0, (app.height - client.bottom).max(0));
        app.looks.clear();
        let mut want = Vec::new();
        for (list, by) in [(&items, app.scroll), (&side, 0)] {
            for i in list {
                if let Item::Button { at, id, label, look, enabled } = i {
                    app.looks.insert(id.code(), (label.clone(), look.clone(), *enabled));
                    // what is read out loud: the state goes with a switch, the row and the kind with a test
                    let spoken = match (look, id) {
                        (Look::Switch { on, .. }, _) => format!("{label}: {}", app.view.w(if *on { W::On } else { W::Off })),
                        (_, Id::Show(k, s)) => format!("{}, {}-bit: {label}", app.view.w(SHOWS[*s].2), KINDS[*k]),
                        _ => label.clone(),
                    };
                    want.push(Want { id: *id, at: Rect { y: at.y - by, ..*at }, label: spoken, enabled: *enabled });
                }
            }
        }
        // (left to right in the order of the page, for the Tab key)
        app.items = items;
        (app.hwnd, want, app.buttons.clone(), client.bottom)
    }) else {
        return;
    };
    // (from here on without the state: making and moving windows sends messages)
    let focus = unsafe { GetFocus() };
    let mut now: HashMap<Id, HWND> = HashMap::new();
    let mut last = HWND_TOP;
    unsafe {
        for w in &want {
            let h = match known.get(&w.id) {
                Some(h) => *h,
                None => {
                    let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32 | BS_NOTIFY as u32);
                    let inst = GetModuleHandleW(None).unwrap_or_default();
                    let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("BUTTON"), None, style, 0, 0, 0, 0, Some(hwnd), Some(HMENU(w.id.code() as usize as *mut _)), Some(inst.into()), None) else {
                        continue;
                    };
                    let _ = SetWindowSubclass(h, Some(button_proc), 1, w.id.code() as usize);
                    h
                }
            };
            let _ = SetWindowTextW(h, &HSTRING::from(&w.label));
            let _ = SetWindowPos(h, Some(last), w.at.x, w.at.y, w.at.w, w.at.h, SWP_NOACTIVATE);
            if IsWindowEnabled(h).as_bool() != w.enabled {
                let _ = EnableWindow(h, w.enabled);
            }
            let _ = InvalidateRect(Some(h), None, false);
            last = h;
            now.insert(w.id, h);
        }
        for (id, h) in &known {
            if !now.contains_key(id) {
                if *h == focus {
                    let _ = SetFocus(Some(hwnd));
                }
                let _ = DestroyWindow(*h);
            }
        }
        let content = with(|app| {
            app.buttons = now;
            (app.height, app.scroll)
        })
        .unwrap_or_default();
        let si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, nMin: 0, nMax: content.0 - 1, nPage: height.max(1) as u32, nPos: content.1, nTrackPos: 0 };
        SetScrollInfo(hwnd, SB_VERT, &si, true);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

#[allow(non_snake_case)]
unsafe fn IsWindowEnabled(h: HWND) -> windows::core::BOOL {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) }
}

fn scroll_to(y: i32) {
    let moved = with(|app| {
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(app.hwnd, &mut client) };
        let to = y.clamp(0, (app.height - client.bottom).max(0));
        std::mem::replace(&mut app.scroll, to) != to
    });
    if moved == Some(true) {
        relayout(true);
    }
}

extern "system" fn button_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, code: usize) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEMOVE => {
                let before = with(|app| std::mem::replace(&mut app.hot, code as u16));
                if before != Some(code as u16) {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    let _ = InvalidateRect(Some(h), None, false);
                }
            }
            WM_MOUSELEAVE => {
                with(|app| {
                    if app.hot == code as u16 {
                        app.hot = 0;
                    }
                });
                let _ = InvalidateRect(Some(h), None, false);
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

/// How things stand, read anew.
fn refresh() {
    with(|app| {
        app.view.status = act::status(&User, &app.env);
        app.view.fell = wrfe_dialog::safety::stepped_back(&app.env.data);
    });
}

/// Reads the log again when it changed. True: the list of programs is another one now.
fn read_log() -> bool {
    with(|app| {
        let file = app.env.data.join(wrfe_dialog::LOG_FILE);
        let at = std::fs::metadata(&file).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
        if at == app.log {
            return false;
        }
        app.log = at;
        let text = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let list = crate::programs::read(&text, app.since);
        let changed = list != app.view.programs;
        app.view.programs = list;
        app.view.fell = wrfe_dialog::safety::stepped_back(&app.env.data);
        changed
    })
    .unwrap_or(false)
}

fn since_file(env: &Env) -> std::path::PathBuf {
    env.data.join("setup-list-since.txt")
}

fn post(hwnd: isize, n: News) {
    NEWS.lock().unwrap_or_else(|e| e.into_inner()).push(n);
    let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_NEWS, WPARAM(0), LPARAM(0)) };
}

fn start_check(hwnd: isize) {
    with(|app| app.view.checks = [CheckState::Running, CheckState::Running]);
    std::thread::spawn(move || {
        // (one after the other: both ask the same WRFE)
        for (k, bits) in KINDS.into_iter().enumerate() {
            post(hwnd, News::Checked(k, os::check(bits)));
        }
    });
}

fn copy_text(hwnd: HWND, text: &str) -> bool {
    let units: Vec<u16> = text.replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = (|| {
            let g = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).ok()?;
            let p = GlobalLock(g) as *mut u16;
            if p.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
            let _ = GlobalUnlock(g);
            const UNICODE_TEXT: u32 = 13;
            SetClipboardData(UNICODE_TEXT, Some(windows::Win32::Foundation::HANDLE(g.0))).ok()
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

fn pressed(hwnd: HWND, id: Id) {
    let h = hwnd.0 as isize;
    let Some((env, lang)) = with(|app| (app.env.clone(), app.view.lang)) else { return };
    let mut keep = true;
    match id {
        Id::Nav(p) => {
            with(|app| {
                app.view.page = p;
                app.view.note = None;
            });
            keep = false;
        }
        Id::TestNow | Id::NextPrograms => {
            let to = if id == Id::TestNow { Page::Test } else { Page::Programs };
            with(|app| {
                app.view.page = to;
                app.view.note = None;
            });
            keep = false;
            if id == Id::TestNow && with(|app| app.view.checks == [CheckState::Not, CheckState::Not]) == Some(true) {
                start_check(h);
            }
        }
        Id::Lang => {
            let to = if lang == Lang::En { Lang::Ar } else { Lang::En };
            let _ = std::fs::create_dir_all(&env.data);
            let _ = std::fs::write(lang_file(&env), if to == Lang::Ar { "ar" } else { "en" });
            with(|app| {
                app.view.lang = to;
                app.view.note = None;
            });
            let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(W::AppTitle.of(to))) };
            keep = false;
        }
        Id::OpenWrfe => os::open(&env.files.join("WRFE.exe"), ""),
        Id::OpenBackup => {
            let _ = std::fs::create_dir_all(&env.backup);
            // (Windows' own folder window: this has to work when WRFE does not)
            let explorer = std::env::var("SystemRoot").map(|r| Path::new(&r).join("explorer.exe")).unwrap_or_else(|_| "explorer.exe".into());
            os::open(&explorer, &format!("\"{}\"", env.backup.display()));
        }
        Id::Licence => os::open(&env.files.join("LICENSE.txt"), ""),
        Id::Switch(i) => {
            let feature = Feature::ALL[i];
            let on = with(|app| app.view.status.on[i]) == Some(true);
            let done = act::switch(&User, &env, feature, !on, &os::now().0, &os::windows(), &os::loads);
            if feature == Feature::Folders {
                os::associations_changed();
            }
            with(|app| {
                app.view.note = None;
                // (what was checked before is no longer true)
                app.view.checks = Default::default();
                if let Err(e) = done {
                    let (title, text) = app.view.trouble(&e);
                    app.view.note(Tone::Bad, title, text);
                }
            });
            refresh();
        }
        Id::StopNow | Id::StartAgain => {
            let done = if id == Id::StopNow {
                act::stop(&User, &env, false).map(|()| Vec::new())
            } else {
                act::go_on(&User, &env, &os::now().0, &os::windows(), &os::loads)
            };
            os::associations_changed();
            with(|app| {
                app.view.note = None;
                app.view.checks = Default::default();
                match done {
                    Ok(t) if t.is_empty() => {}
                    Ok(t) => {
                        let text = app.view.troubles(&t);
                        app.view.note(Tone::Bad, W::ChangeFailed.of(lang).into(), text);
                    }
                    Err(e) => app.view.note(Tone::Bad, W::ChangeFailed.of(lang).into(), e),
                }
            });
            refresh();
        }
        Id::PutBack => {
            let others = act::in_the_way(&User, &env);
            if !others.is_empty() {
                let ask = fill(W::PutBackAsk.of(lang), &[&others.join(", ")]);
                if boxed(Some(hwnd), W::AppTitle.of(lang), &ask, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
                    return;
                }
            }
            let back = act::put_back(&User, &env, Mode::Exact);
            os::associations_changed();
            with(|app| {
                app.view.checks = Default::default();
                match back {
                    Ok(b) if b.ok() => {
                        let mut text = fill(W::IsBackText.of(lang), &[&b.same.to_string()]);
                        for f in &b.instead {
                            text = format!("{text}\n{}", fill(W::BackInstead.of(lang), &[f]));
                        }
                        app.view.note(Tone::Good, W::IsBack.of(lang).into(), text);
                    }
                    Ok(b) => app.view.note(Tone::Bad, W::BackFailed.of(lang).into(), fill(W::BackFailedText.of(lang), &[&b.failed.join("\n")])),
                    Err(e) => app.view.note(Tone::Bad, W::BackFailed.of(lang).into(), fill(W::BackFailedText.of(lang), &[&e])),
                }
            });
            refresh();
            keep = false;
        }
        Id::Compare => {
            let said = act::compare(&User, &env);
            with(|app| match said {
                Ok(Some(0)) => app.view.note(Tone::Good, W::SameAsSaved.of(lang).into(), W::SameAsSavedText.of(lang).into()),
                Ok(Some(n)) => app.view.note(Tone::Info, fill(W::DiffersFromSaved.of(lang), &[&n.to_string()]), W::DiffersText.of(lang).into()),
                Ok(None) => app.view.note(Tone::Info, W::NotSavedRow.of(lang).into(), W::NotSavedRowText.of(lang).into()),
                Err(e) => app.view.note(Tone::Bad, W::BackupBroken.of(lang).into(), fill(W::BackupBrokenText.of(lang), &[&e])),
            });
            keep = false;
        }
        Id::CheckNow => {
            refresh();
            start_check(h);
        }
        Id::Show(k, s) => {
            with(|app| {
                app.view.showing = true;
                app.view.last_show = None;
            });
            let (how, what, _) = SHOWS[s];
            std::thread::spawn(move || post(h, News::Shown(k, s, os::show(KINDS[k], how, what, h))));
        }
        Id::CopyResults => {
            let text = with(|app| app.view.as_text(&os::windows())).unwrap_or_default();
            if copy_text(hwnd, &text) {
                with(|app| app.view.note(Tone::Good, W::Copied.of(lang).into(), String::new()));
            }
        }
        Id::ClearList => {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) + 1;
            let _ = std::fs::write(since_file(&env), now.to_string());
            with(|app| {
                app.since = now;
                app.view.programs.clear();
                app.view.note = None;
            });
        }
        Id::Forgive(i) => {
            if let Some(name) = with(|app| app.view.fell.get(i).cloned()).flatten() {
                wrfe_dialog::safety::forgive(&env.data, &name);
            }
            refresh();
        }
    }
    relayout(keep);
}

fn news(hwnd: HWND) {
    let list = std::mem::take(&mut *NEWS.lock().unwrap_or_else(|e| e.into_inner()));
    for n in list {
        match n {
            News::Checked(k, r) => {
                with(|app| app.view.checks[k] = r.map_or_else(CheckState::NoProgram, CheckState::Done));
            }
            News::Shown(k, s, r) => {
                // (the test program puts this window out of reach while its own is up; should it have ended badly, it stayed so)
                unsafe {
                    let _ = EnableWindow(hwnd, true);
                    let _ = SetForegroundWindow(hwnd);
                }
                with(|app| {
                    app.view.showing = false;
                    let shown = r.unwrap_or_else(|e| Shown { bits: KINDS[k], error: e, ..Default::default() });
                    app.view.shows.insert((k, s), shown.by);
                    app.view.last_show = Some(shown);
                });
            }
        }
    }
    relayout(true);
}

extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut client = RECT::default();
                let _ = GetClientRect(h, &mut client);
                with(|app| buffered(dc, client, |mem| paint(app, mem, client)));
                let _ = EndPaint(h, &ps);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DRAWITEM => {
                let d = &*(lp.0 as *const DRAWITEMSTRUCT);
                with(|app| draw_button(app, d));
                return LRESULT(1);
            }
            WM_COMMAND => {
                let (code, what) = ((wp.0 & 0xFFFF) as u16, (wp.0 >> 16) as u32);
                if what == BN_CLICKED
                    && let Some(id) = Id::from(code)
                {
                    pressed(h, id);
                }
                if what == BN_SETFOCUS as u32 {
                    // (reached with the Tab key: brought into sight)
                    let at = with(|app| {
                        let it = app.items.iter().find(|i| matches!(i, Item::Button { id, .. } if id.code() == code)).map(|i| i.rect());
                        let mut c = RECT::default();
                        let _ = GetClientRect(app.hwnd, &mut c);
                        it.map(|r| if r.y < app.scroll { r.y - 20 } else if r.bottom() > app.scroll + c.bottom { r.bottom() - c.bottom + 20 } else { app.scroll })
                    });
                    if let Some(Some(y)) = at {
                        scroll_to(y);
                    }
                }
                return LRESULT(0);
            }
            WM_SIZE => {
                relayout(true);
                return LRESULT(0);
            }
            WM_VSCROLL => {
                let page = with(|app| (app.scroll, app.scale)).unwrap_or((0, 1.0));
                let mut c = RECT::default();
                let _ = GetClientRect(h, &mut c);
                let mut si = SCROLLINFO { cbSize: std::mem::size_of::<SCROLLINFO>() as u32, fMask: SIF_TRACKPOS, ..Default::default() };
                let _ = GetScrollInfo(h, SB_VERT, &mut si);
                let to = match SCROLLBAR_COMMAND((wp.0 & 0xFFFF) as i32) {
                    SB_LINEUP => page.0 - (40.0 * page.1) as i32,
                    SB_LINEDOWN => page.0 + (40.0 * page.1) as i32,
                    SB_PAGEUP => page.0 - c.bottom,
                    SB_PAGEDOWN => page.0 + c.bottom,
                    SB_THUMBTRACK | SB_THUMBPOSITION => si.nTrackPos,
                    _ => page.0,
                };
                scroll_to(to);
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let turned = (wp.0 >> 16) as i16 as i32;
                let (at, scale) = with(|app| (app.scroll, app.scale)).unwrap_or((0, 1.0));
                scroll_to(at - (turned as f32 * 0.8 * scale) as i32);
                return LRESULT(0);
            }
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h).max(96) as i32;
                (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 640 * k / 96, y: 420 * k / 96 };
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let r = *(lp.0 as *const RECT);
                with(|app| {
                    app.scale = (wp.0 & 0xFFFF) as f32 / 96.0;
                    make_fonts(app.scale, &mut app.fonts);
                });
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                relayout(true);
                return LRESULT(0);
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                let (c, dark) = Colors::now();
                with(|app| app.colors = c);
                dark_frame(h, dark);
                relayout(true);
            }
            WM_ACTIVATE => {
                // (something may have been switched elsewhere meanwhile)
                if wp.0 & 0xFFFF != 0 {
                    let before = with(|app| app.view.status.clone());
                    refresh();
                    if with(|app| app.view.status.clone()) != before {
                        relayout(true);
                    }
                }
            }
            WM_TIMER => {
                if read_log() && with(|app| app.view.page == Page::Programs) == Some(true) {
                    relayout(true);
                }
                return LRESULT(0);
            }
            WM_NEWS => {
                news(h);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
}

fn dark_frame(h: HWND, dark: bool) {
    let on = windows::core::BOOL::from(dark);
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as *const _, 4) };
}

pub fn run(env: Env, page: Option<&str>) -> i32 {
    unsafe {
        // (one window is enough: a second start brings it to the front)
        if let Ok(there) = FindWindowW(CLASS, None) {
            if IsIconic(there).as_bool() {
                let _ = ShowWindow(there, SW_RESTORE);
            }
            let _ = SetForegroundWindow(there);
            return 0;
        }
        let mut token = 0usize;
        GdiplusStartup(&mut token, &GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() }, std::ptr::null_mut());
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let icon = LoadIconW(Some(inst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            hInstance: inst.into(),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            hIconSm: icon,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return 3;
        }
        let lang = language(&env);
        let style = WS_OVERLAPPEDWINDOW | WS_VSCROLL | WS_CLIPCHILDREN;
        let Ok(h) = CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, &HSTRING::from(W::AppTitle.of(lang)), style, CW_USEDEFAULT, CW_USEDEFAULT, 0, 0, None, None, Some(inst.into()), None) else {
            return 3;
        };
        let scale = GetDpiForWindow(h).max(96) as f32 / 96.0;
        let mut fonts = HashMap::new();
        make_fonts(scale, &mut fonts);
        let (colors, dark) = Colors::now();
        dark_frame(h, dark);
        let page = match page {
            Some("test") => Page::Test,
            Some("programs") => Page::Programs,
            Some("help") => Page::Help,
            _ => Page::Start,
        };
        let never = env.never;
        let since = std::fs::read_to_string(since_file(&env)).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        let app = App {
            hwnd: h,
            env,
            view: View { lang, page, never, ..Default::default() },
            colors,
            fonts,
            scale,
            items: Vec::new(),
            buttons: HashMap::new(),
            looks: HashMap::new(),
            height: 0,
            scroll: 0,
            hot: 0,
            log: None,
            since,
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        // (a DLL that is registered and gone leaves every program without a file window: that comes before anything else)
        let gone = wrfe_reg::rescue_now();
        if !gone.is_empty() {
            os::associations_changed();
            with(|app| {
                let files: Vec<&str> = gone.iter().map(|(_, f)| f.as_str()).collect();
                let text = fill(W::FileMissingText.of(lang), &[&files.join(", ")]);
                app.view.note(Tone::Bad, W::FileMissing.of(lang).into(), text);
            });
        }
        refresh();
        read_log();
        // in the middle of the screen, as large as fits
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (sw, sh) = (mi.rcWork.right - mi.rcWork.left, mi.rcWork.bottom - mi.rcWork.top);
        let size = SIZE { cx: ((960.0 * scale) as i32).min(sw), cy: ((740.0 * scale) as i32).min(sh) };
        let _ = SetWindowPos(h, None, mi.rcWork.left + (sw - size.cx) / 2, mi.rcWork.top + (sh - size.cy) / 2, size.cx, size.cy, SWP_NOZORDER);
        relayout(false);
        let _ = ShowWindow(h, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(h);
        SetTimer(Some(h), 1, 1000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        msg.wParam.0 as i32
    }
}

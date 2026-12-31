//! The Settings search (notes/settings-redesign/design.md, section 3): what a query is made of, how it is held against every
//! setting's words, and how the settings found are ranked. Pure: the window gives it the settings as texts ([`Doc`]) and draws
//! what [`search`] returns.
//!
//! Until this, a setting was found only when every word of the query stood in its texts, and the results kept the pages' order.
//! So the questions people really type ("How to disable media pop up?", "One bar setting does not work") found nothing: they
//! are sentences, and no setting holds "how", "to" or "work" (faq-discord, faq-github R4). Here the little words fall away, the
//! verbs of wanting something on or off are not required, a typo is forgiven, the words people use for a setting count, and
//! the symptoms people report point at the setting that answers them.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use crate::settings_spec::{LABELS, Shown};

/// A setting as the search sees it: its title and description as drawn (in the interface's language), and the words of the
/// page it is on (names and blurbs, shown and English: issue 3448).
#[derive(Debug, Clone, Default)]
pub(crate) struct Doc {
    pub title: String,
    pub desc: String,
    pub page: String,
    /// The keys its row shows now, where its texts name another (`settings_keys`, issue 6326).
    pub keys: String,
    /// The names of what can be chosen in it, as shown: a list's entries, a card's chips or boxes (issue 7195).
    pub choices: Vec<String>,
}

/// How a setting was found (design 3.2), the best last so that a greater one sorts first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// All but one word of a query of three or more (tier 5): shown apart, under "Partly matching".
    Partly,
    /// A word only one of its choices holds ("End task"), the other words in the same choice or in its texts or its page's (issue 7195).
    Choice,
    /// Every word somewhere in its texts or its page's (tier 4).
    Anywhere,
    /// Every word in its title, the words people use for it, its old names or its field (tier 3).
    Words,
    /// Every word in its title (tier 2).
    Title,
    /// A problem phrase is in the query (tier 1b).
    Problem,
    /// The query is its title, or names its field (tier 1a).
    Exact,
}

/// Why a setting is in the results, for the line under it (design 3.7).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Why {
    /// By its own texts: nothing to say.
    Own,
    /// By a problem phrase: the sentence to show under it (a Turkish source; "" when the title says it all).
    Problem(&'static str),
    /// By a word people use for it that its texts do not hold (as it was typed: "görünmüyor", not the folded "gorunmuyor").
    Word(String),
    /// By a name it had before (as it was written).
    OldName(&'static str),
    /// By one of its choices (as it is shown).
    Choice(String),
}

/// One setting found: which [`Doc`], how, and why.
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    pub index: usize,
    pub tier: Tier,
    pub why: Why,
    /// The order inside a tier: whole words and starts of words add, typos cost, the interface's language and an off-ish verb on
    /// a switch add.
    inner: i32,
    /// Among equals, the settings people ask about most first (30 down to 1; 0 for the others).
    popular: i32,
    /// Found only through its page's name or blurb: these keep the page's order (issue 4694).
    by_page: bool,
    /// Found by a choice that is the query, not one that only holds its words.
    whole: bool,
}

impl Hit {
    /// A setting listed by a filter chip with no query (M29): nothing matched, so nothing to say and no rank; the list keeps the
    /// pages' order.
    pub(crate) fn listed(index: usize) -> Hit {
        Hit { index, tier: Tier::Exact, why: Why::Own, inner: 0, popular: 0, by_page: true, whole: false }
    }
}

// ---------------------------------------------------------------- the words of a text

/// Folds a word for comparing: case and the Turkish dotless i (`fold_case`), and the marks of Latin letters, so that a Turkish
/// word typed on an English keyboard (ş as s, ğ as g, design 3.3) is the same word; an apostrophe goes ("Dock'u" is "docku",
/// "can't" is "cant") so that a Turkish suffix stays on its word.
pub(crate) fn fold(s: &str) -> String {
    rf_core::entry::fold_case(s)
        .chars()
        .filter_map(|c| match c {
            '\'' | '’' | '‘' | 'ʼ' => None,
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => Some('a'),
            'ç' | 'ć' | 'č' => Some('c'),
            'é' | 'è' | 'ê' | 'ë' | 'ē' => Some('e'),
            'ğ' => Some('g'),
            'í' | 'ì' | 'î' | 'ï' | 'ī' => Some('i'),
            'ñ' => Some('n'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => Some('o'),
            'ş' | 'š' | 'ś' => Some('s'),
            'ú' | 'ù' | 'û' | 'ü' | 'ū' => Some('u'),
            'ý' | 'ÿ' => Some('y'),
            'ž' | 'ź' | 'ż' => Some('z'),
            _ => Some(c),
        })
        .collect()
}

/// What ends a word. `+`, `.`, `-`, `_` and `^` do not: "alt+tab", "win+.", "auto-hide", "dock_autohide" and "^" stay whole.
fn is_sep(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '?' | '!' | ',' | ';' | ':' | '"' | '“' | '”' | '„' | '«' | '»' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '|' | '/' | '\\' | '·' | '›' | '…' | '=' | '*' | '&' | '#' | '~' | '—' | '–'
                | '，' | '。' | '、' | '；' | '：' | '？' | '！' | '（' | '）' | '【' | '】' | '《' | '》' | '「' | '」' | '『' | '』' | '〔' | '〕' | '〈' | '〉' | '～' | '・' | '･' | '゠' | '／' | '｜'
        )
}

/// Whether `c` is a Han, Kana or Hangul character for which settings search allows substring matches within a token.
fn is_cjk(c: char) -> bool {
    matches!(
        c as u32,
        0x3007
            | 0x3041..=0x309F
            | 0x30A1..=0x30FA
            | 0x30FC..=0x30FF
            | 0x31F0..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x20000..=0x2FA1F
            | 0x30000..=0x323AF
    )
}

fn has_cjk(s: &str) -> bool {
    !s.is_ascii() && s.chars().any(is_cjk)
}

/// The words of a text with where each stands in it (for the highlights), folded; a final full stop goes ("opening." is
/// "opening", "win+." keeps its own), and a piece with no letter or digit goes too, but for "^" and a lone "+", which joins.
/// Splits at CJK / non-CJK boundaries so mixed text like "自动隐藏Dock" or "Dockを自動非表示" yields separate tokens.
fn pieces(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = Vec::new();
    let mut start: Option<(usize, bool)> = None;
    let push = |from: usize, to: usize, out: &mut Vec<(Range<usize>, String)>| {
        let mut w = fold(&text[from..to]);
        while w.len() > 1 && w.ends_with('.') && !w.ends_with("+.") {
            w.pop();
        }
        if w == "^" || w == "+" || w.chars().any(char::is_alphanumeric) {
            out.push((from..to, w));
        }
    };
    for (i, c) in text.char_indices() {
        if is_sep(c) {
            if let Some((s, _)) = start.take() {
                push(s, i, &mut out);
            }
        } else {
            let cjk = is_cjk(c);
            match start {
                Some((s, prev)) if prev != cjk => {
                    push(s, i, &mut out);
                    start = Some((i, cjk));
                }
                None => start = Some((i, cjk)),
                _ => {}
            }
        }
    }
    if let Some((s, _)) = start {
        push(s, text.len(), &mut out);
    }
    out
}

/// The folded words of a text, with "win + r" written as people write it, "win+r" (design 3.2, step 1).
pub(crate) fn tokens(text: &str) -> Vec<String> {
    tokens_at(text).into_iter().map(|(_, w)| w).collect()
}

/// [`tokens`] with where each stands in the text (a joined one from its first part to its last), so that the line under a
/// result can say a word as it was typed, marks and capitals kept.
fn tokens_at(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out: Vec<(Range<usize>, String)> = Vec::new();
    let mut glue = false;
    for (r, w) in pieces(text) {
        if w == "+" {
            glue = !out.is_empty();
            continue;
        }
        match out.last_mut() {
            Some((at, last)) if glue || last.ends_with('+') || w.starts_with('+') => {
                if glue {
                    last.push('+');
                }
                last.push_str(&w);
                at.end = r.end;
            }
            _ => out.push((r, w)),
        }
        glue = false;
    }
    out
}

/// The words a text can be matched by: its tokens, the parts of a joined one ("dock_autohide" also as "dock" and "autohide",
/// "alt+tab" as "alt" and "tab"), and each two neighbours written together ("wallpaper engine" as "wallpaperengine", "auto hide"
/// as "autohide": design 3.3), which only an equal word matches.
#[derive(Debug, Default)]
struct Words {
    list: Vec<String>,
    joined: HashSet<String>,
}

fn words_of(texts: &[&str]) -> Words {
    let mut w = Words::default();
    let mut seen = HashSet::new();
    for text in texts {
        let toks = tokens(text);
        for pair in toks.windows(2) {
            w.joined.insert(format!("{}{}", pair[0], pair[1]));
        }
        for t in toks {
            let parts: Vec<&str> = t.split(['+', '-', '_', '.']).filter(|p| p.chars().any(char::is_alphanumeric)).collect();
            if parts.len() > 1 {
                w.list.extend(parts.iter().map(|p| p.to_string()));
            }
            w.list.push(t);
        }
    }
    // (a word once: the page's words come in four forms, mostly the same)
    w.list.retain(|x| seen.insert(x.clone()));
    w
}

// ---------------------------------------------------------------- the query

/// The verbs of wanting something changed (design 3.2, step 2), the longer first; `true` for the off-ish ones, which rank a
/// setting that can be turned off first among equals (F3b). They never count as a missing word.
const INTENTS: &[(&[&str], bool)] = &[
    (&["get", "rid", "of"], true),
    (&["turn", "off"], true),
    (&["turn", "on"], false),
    (&["switch", "off"], true),
    (&["switch", "on"], false),
    (&["disable"], true),
    (&["enable"], false),
    (&["stop"], true),
    (&["remove"], true),
    (&["hide"], true),
    (&["unhide"], false),
    (&["show"], false),
    (&["change"], false),
    (&["make"], false),
    (&["set"], false),
    (&["use"], false),
    (&["kapat"], true),
    (&["ac"], false),
    (&["gizle"], true),
    (&["goster"], false),
    (&["degistir"], false),
    (&["kaldir"], true),
    (&["durdur"], true),
];

/// The words that say nothing about which setting is meant (design 3.2, step 3; F3a), folded. "rusty files" goes as a pair
/// only: "files" alone is a real word ("hidden files").
const STOP: &[&str] = &[
    "a", "an", "the", "how", "do", "does", "did", "i", "im", "me", "my", "to", "is", "are", "was", "there", "any", "anyway", "way", "can",
    "could", "should", "would", "it", "its", "this", "that", "so", "on", "of", "in", "for", "from", "with", "and", "or", "but", "please",
    "want", "need", "have", "has", "get", "setting", "settings", "option", "options", "feature", "rustyfiles", "nasil", "ben", "bir",
    "var", "mi", "mu", "ayar", "ayari", "ayarlar", "acaba", "lutfen", "icin", "ile", "ve", "bu", "su",
];

#[derive(Debug, Clone, Default)]
struct Query {
    /// Every token, little words too: the whole query, for "the query is the title".
    raw: String,
    /// The words that must match (design 3.2, step 4).
    content: Vec<String>,
    /// The content words as they were typed, one for each of `content` (what the line under a result quotes).
    shown: Vec<String>,
    /// The content words and the intent verbs (a two-word verb as one, "turn off"): what a problem phrase is held against.
    words: Vec<String>,
    /// The intent verbs' own words, which count when the title has them ("show hidden items").
    intent_words: Vec<String>,
    offish: bool,
}

impl Query {
    /// The `i`th content word as it was typed.
    fn typed(&self, i: usize) -> String {
        self.shown.get(i).or(self.content.get(i)).cloned().unwrap_or_default()
    }
}

/// Whether a query is one the search answers (design 3.2, 3.7): two letters or more, and a word that is not a little word or a
/// verb of wanting ("d", "how do i" and "turn off" are not). The window shows nothing for the others, neither results nor "no
/// setting matches", and dims no category.
pub(crate) fn is_searchable(query: &str) -> bool {
    !parse(query).content.is_empty() && query.chars().filter(|c| c.is_alphanumeric() || *c == '^').count() >= 2
}

fn parse(q: &str) -> Query {
    let at = tokens_at(q);
    let toks: Vec<String> = at.iter().map(|(_, w)| w.clone()).collect();
    let mut out = Query { raw: toks.join(" "), ..Default::default() };
    let mut i = 0;
    'next: while i < toks.len() {
        for (verb, off) in INTENTS {
            if toks.len() - i >= verb.len() && verb.iter().zip(&toks[i..]).all(|(v, t)| v == t) {
                out.words.push(verb.join(" "));
                out.intent_words.extend(verb.iter().map(|v| v.to_string()));
                out.offish |= off;
                i += verb.len();
                continue 'next;
            }
        }
        if toks[i] == "rusty" && toks.get(i + 1).is_some_and(|n| n == "files") {
            i += 2;
            continue;
        }
        if !STOP.contains(&toks[i].as_str()) {
            // (a final full stop is no part of the word, as in `pieces`)
            let typed = &q[at[i].0.clone()];
            out.shown.push(if toks[i].ends_with('.') { typed } else { typed.trim_end_matches('.') }.to_string());
            out.content.push(toks[i].clone());
            out.words.push(toks[i].clone());
        }
        i += 1;
    }
    out
}

// ---------------------------------------------------------------- one word against another

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Typo,
    Contains,
    Prefix,
    Exact,
}

/// How many letters a word may have wrong (design 3.3): none below 5 letters ("dock" must not be "lock"), 1 up to 8, then 2.
fn typo_limit(w: &str) -> usize {
    match w.chars().count() {
        0..=4 => 0,
        5..=8 => 1,
        _ => 2,
    }
}

/// The Damerau–Levenshtein distance (optimal string alignment) between two words, in letters.
fn distance(a: &str, b: &str) -> usize {
    distance_within(a, b, usize::MAX)
}

/// [`distance`], given up (anything above `limit`) as soon as a row has nothing within `limit`: every keystroke compares the
/// query's words with every word of every setting.
fn distance_within(a: &str, b: &str, limit: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let w = b.len() + 1;
    let (mut two, mut one, mut row): (Vec<usize>, Vec<usize>, Vec<usize>) = (vec![0; w], (0..w).collect(), vec![0; w]);
    for i in 1..=a.len() {
        row[0] = i;
        for j in 1..w {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (one[j] + 1).min(row[j - 1] + 1).min(one[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(two[j - 2] + 1);
            }
        }
        if row.iter().min().is_some_and(|&m| m > limit) {
            return limit.saturating_add(1);
        }
        std::mem::swap(&mut two, &mut one);
        std::mem::swap(&mut one, &mut row);
    }
    one[b.len()]
}

/// How a query word `w` matches a text word `x`: equal, the start of it (from 2 letters), a substring for CJK scripts that
/// write without spaces, or within the typo limit for alphabetic words.
fn kind(w: &str, x: &str) -> Option<Kind> {
    if w == x {
        return Some(Kind::Exact);
    }
    if has_cjk(w) {
        if x.starts_with(w) {
            return Some(Kind::Prefix);
        }
        return x.contains(w).then_some(Kind::Contains);
    }
    if w.chars().count() >= 2 && x.starts_with(w) {
        return Some(Kind::Prefix);
    }
    let limit = typo_limit(w);
    (limit > 0 && w.chars().count().abs_diff(x.chars().count()) <= limit && distance_within(w, x, limit) <= limit).then_some(Kind::Typo)
}

/// The best match of `w` among a text's words.
fn best_in(w: &str, words: &Words) -> Option<Kind> {
    if words.joined.contains(w) {
        return Some(Kind::Exact);
    }
    let mut best = None;
    for x in &words.list {
        match kind(w, x) {
            Some(Kind::Exact) => return Some(Kind::Exact),
            k => best = best.max(k),
        }
    }
    best
}

/// What a matched word adds inside its tier: an equal word more than the start of one, a typo costs 40 (design 3.2).
fn bonus(k: Kind) -> i32 {
    match k {
        Kind::Exact => 20,
        Kind::Prefix => 10,
        Kind::Contains => 5,
        Kind::Typo => -40,
    }
}

// ---------------------------------------------------------------- what people call a setting (design 3.4 to 3.6)

/// The words people use for a setting when they ask for it (Discord and GitHub, December 2026; design 3.4) that its title and
/// description do not hold, in English, Turkish and Russian: the search finds the setting by them in every interface language.
/// Keyed by the setting's title (its Turkish source, as the pages draw it today); a test checks that every title still exists.
/// The first 33 lines are the search words of origin/main, all kept.
pub(crate) const WORDS: &[(&str, &str)] = &[
    ("Pencere arka planı", "glass transparent see-through blur acrylic mica solid screenshot screen sharing cam şeffaf saydam bulanık ekran görüntüsü paylaşım hyperglass liquid glass transparency opacity not transparent opaque obs record recording screen share discord call stream capture black invisible snip kayıt yayın görünmüyor siyah стекло прозрачный размытие акрил слюда непрозрачный скриншот демонстрация экрана"),
    ("Menü arka planı", "glass transparent blur right-click context menu cam şeffaf saydam sağ tık acrylic mica transparency стекло прозрачный размытие контекстное меню правая кнопка"),
    ("Düz Dock (camsız)", "glass transparent see-through blur opaque taskbar screenshot screen sharing cam şeffaf saydam bulanık görev çubuğu ekran görüntüsü hyperglass transparency opacity not transparent obs record recording stream capture invisible black стекло прозрачный размытие непрозрачный панель задач скриншот демонстрация экрана убрать прозрачность"),
    ("Simge büyütme", "zoom magnify hover grow bigger animation icons taskbar yakınlaştır büyüt büyüme hover animasyon simge görev çubuğu growing enlarge expand pop up fixed size same size no animation keep it small sabit boyut küçük kalsın увеличение значков значки иконки растут при наведении ховер анимация док панель задач"),
    ("Dock boyutu", "size bigger smaller icons tray scale boyut büyük küçük simge tepsi размер дока больше меньше значки масштаб панель задач"),
    ("Klasör boyutlarını hesapla", "folder size sizes size column klasör boyutu boyut sütunu размер папок сколько весит папка столбец размер"),
    ("Küçük resimleri göster", "thumbnails previews pictures images önizleme resim görsel миниатюры превью картинки изображения фото эскизы"),
    ("Boşluk şunu açsın", "space spacebar preview quick look quicklook seer boşluk tuşu önizleme пробел предпросмотр быстрый просмотр"),
    ("Tüm komutları göster", "right-click context menu missing commands shift create shortcut sağ tık eksik komut kısayol oluştur old context menu show more options long menu git bash here eski sağ tık контекстное меню правая кнопка нет пунктов отсутствуют команды создать ярлык"),
    ("Animasyonlar", "animation motion effects reduce animasyon hareket efekt disable animations reduce motion performance mode low-end turn off effects animasyonları kapat анимации движение эффекты отключить уменьшить"),
    ("Hızlı dosya işlemleri", "copy move speed slow stuck engine kopyala taşı hız yavaş takılıyor motor копирование перемещение скорость медленно зависло движок"),
    ("Başka programlardan açılan klasörler şurada açılsın", "new tab new window separate windows open folder tabs explorer win+e double click desktop yeni sekme yeni pencere ayrı pencere klasör aç sekmeler masaüstü disable tabs no tabs virtual desktop open in new window sekmesiz новая вкладка новое окно отдельные окна папка открывается браузер рабочий стол двойной щелчок"),
    ("Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın", "default file explorer win+e replace explorer open folders varsayılan dosya gezgini explorer yerine default explorer instead of explorer hijack file explorer opens win+r disable file explorer explorer.exe varsayılan dosya yöneticisi файловый менеджер по умолчанию проводник заменить"),
    ("Explorer pencereleri rustyfiles'a taşınsın", "file explorer windows replace explorer catch dosya gezgini explorer yerine open folders file explorer opens проводник окна папок перехватывать заменить"),
    ("Windows kabuğu olarak rustyfiles (deneysel)", "shell explorer.exe replace explorer desktop taskbar start menu kabuk masaüstü görev çubuğu başlat оболочка заменить проводник рабочий стол панель задач пуск"),
    ("Pencere kapatılınca arka planda çalışmaya devam et", "background tray fast start win+e speed arka plan tepsi hızlı açılış фон трей быстрый запуск скорость закрыл окно работает"),
    // (design 3.4, step M11: the rows that were not in the search words before)
    // (design 3.4, M28: the parts' own switches)
    ("Her zaman klasik Windows menüsü", "old context menu classic menu win11 menu windows 10 menu show more options nanazip eski sağ tık klasik menü"),
    ("DirectLook: Boşlukla önizleme", "space spacebar quick look quicklook preview peek seer boşluk tuşu önizleme"),
    ("Bildirim alanında DirectLook simgesi", "tray system tray notification area directlook icon hidden icons tepsi bildirim alanı трей значок область уведомлений"),
    ("Ayarları dışa aktar", "export import backup back up sync settings new pc laptop transfer settings settings.toml copy my setup yedekle dışa aktar içe aktar"),
    ("Ayarları içe aktar", "import backup restore new pc laptop transfer settings settings.toml copy my setup yedekle içe aktar"),
    ("Tüm ayarları varsayılanlara döndür", "reset factory defaults start over restore sıfırla"),
    ("Sürücü alanı sayıyla", "free space disk space storage left remaining space total space how full boş alan disk alanı"),
    ("Boş alanı göster", "free space disk space remaining space boş alan"),
    ("Klasör ağacı", "drives missing drives section this pc tree view collapsible folders chevrons storage sürücüler yok"),
    ("Listeden açılan klasörler yeni sekmede açılsın", "new tab new window open in new window yeni sekme"),
    ("Her klasörde aynı düzen ve sıralama", "column order same columns everywhere global columns every folder same view make default for all folders column width her klasör aynı sütun sırası"),
    ("Windows'un adlarda izin vermediği karakterleri düzelt", "dot at the end trailing dot trailing space dot disappears spaces before extension sondaki nokta"),
    ("Arşivleri klasör gibi aç", "winrar 7-zip open zip in archive program zip opens inside arşiv programı"),
    ("Disk kalıplarını çift tıklayınca bağla", "iso img vhd vhdx mount drive disc disk image bağla sürücü"),
    ("Ad çakışmasını pencerenin ortasında sor", "overwrite replace skip keep both prompt popup dialog conflict already exists same name üzerine yaz değiştir atla aynı ad"),
    ("İlerleme nerede görünsün", "status center copy progress progress popup too small progress window kopyalama ilerlemesi"),
    ("Win+V ile rustyfiles pano geçmişini aç", "clipboard win+v paste history pano geçmişi"),
    ("Win+. ile rustyfiles emoji panelini aç", "emoji win+. win+; kaomoji"),
    ("Windows'un kendi uygulamaları klasörü değil, yalnızca dosyayı açsın", "trusted source unblock photos warning photos previous next güvenilir kaynak"),
    ("Klasörde yazınca", "type to search live filter find as you type quick find yazarak arama"),
    ("Ayarlar ve Geri Dönüşüm Kutusu yeni sekmede açılsın", "settings in new tab keep my folder tab ayarlar yeni sekmede"),
    ("Çizim", "high cpu gpu slow lag performance yüksek cpu yavaş"),
    ("Total Commander tuşları", "total commander f5 copy f6 move orthodox"),
    // (design 3.4, M24: the Alt+Tab page's rows lost "Alt+Tab" from their titles; the page's words are theirs too)
    // (issue 3546: the same words in Russian, for a Russian interface or a Russian question)
    ("Öğeleri tek tıklamayla aç", "один клик двойной щелчок открывать папки одним кликом нажатием сразу главная быстрый доступ плитки"),
    ("Dosya uzantılarını göster", "расширения файлов показывать скрывать тип файла"),
    ("Önizleme paneli", "предпросмотр панель справа превью"),
    ("Tema", "тема оформление цвета темная светлая"),
    ("Yazı tipi", "шрифт размер текста"),
    ("Akıcı kaydırma", "плавная прокрутка скролл мышь колесо"),
    ("Kaydırma çubuğu hep görünsün", "полоса прокрутки скроллбар всегда показывать"),
    ("Simge boyutu", "размер значков иконок крупные мелкие"),
];

/// The names a setting had before (design 3.6), as people and our own answers still write them: they find it, and the result
/// says "Renamed from …" (for two versions after a rename, 4.14). A name the setting still has is no news and is not said.
const OLD_NAMES: &[(&str, &[&str])] = &[
    ("Explorer pencereleri rustyfiles'a taşınsın", &["Catch Explorer windows", "Explorer windows other programs open", "Folder windows opened in File Explorer", "Explorer'da açılan klasör pencereleri"]),
    ("Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın", &["Make rustyfiles the default file manager", "Default file manager (experimental)", "Folders and Win+E open in rustyfiles", "Set as default file manager", "Varsayılan dosya yöneticisi olarak ayarla"]),
    ("Win+V ile rustyfiles pano geçmişini aç", &["Own clipboard history (experimental)"]),
    ("Düz Dock (camsız)", &["Solid background", "Düz arka plan"]),
    ("Pencere arka planı", &["Background material", "Arka plan malzemesi"]),
    ("Menü arka planı", &["Popup menu material", "Açılır menü malzemesi"]),
    // (the two switches that fought are one choice since M27, design 4.7)
    ("Başka programlardan açılan klasörler şurada açılsın", &["Folders opened from elsewhere", "Başka yerden açılan klasörler"]),
    ("Windows'un adlarda izin vermediği karakterleri düzelt", &["Correct characters names cannot have", "Adlardaki geçersiz karakterleri düzelt"]),
    ("Çizim", &["Rendering mode", "Çizim yöntemi"]),
    ("DirectLook: Boşlukla önizleme", &["Use DirectLook", "DirectLook'u kullan"]),
    ("Boşluk şunu açsın", &["Space opens QuickLook", "Space opens Seer", "Boşluk QuickLook'u açsın", "Boşluk Seer'i açsın"]),
    ("Tab ile gezinme", &["Tab moves between the tabs, the sidebar and the panes", "Tab ile sekmeler, kenar çubuğu ve paneller arasında dolaş"]),
    ("Dar kenar çubuğu (yalnızca simgeler)", &["Sidebar icon rail", "Kenar çubuğu simge şeridi"]),
    ("Resmin belirginliği", &["Visibility", "Görünürlük"]),
    // (design 2.3, M24: the names the settings had before their labels said what they do)
    ("Windows Dosya Gezgini gibi görünsün", &["Windows File Explorer look", "Windows Dosya Gezgini görünümü"]),
    ("Dosya Gezgini'nin boyutları ve aralıkları", &["File Explorer's measures", "Dosya Gezgini'nin ölçüleri"]),
    ("Windows'un simgeleri: kenar çubuğunda ve sekmelerde", &["Windows icons in the sidebar and on tabs", "Kenar çubuğunda ve sekmelerde Windows simgeleri"]),
    ("Windows'un simgeleri: araç çubuğunda", &["Windows icons", "Windows simgeleri"]),
    ("Windows'un simgeleri: menülerde", &["Windows icons in menus", "Menülerde Windows simgeleri"]),
    ("Araç çubuğu Ana Sayfa'da da kalsın", &["Keep the command bar on Home", "Komut çubuğu Ana Sayfa'da da dursun"]),
    ("Araç çubuğunun yüksekliği", &["Command bar height", "Komut çubuğunun yüksekliği"]),
    ("Sürücü alanı sayıyla", &["Show drive space in numbers", "Sürücülerin doluluğunu sayıyla göster"]),
    ("Diğer programların simge rozetleri", &["Show other programs' icon overlays", "Diğer programların simge işaretlerini göster"]),
    ("Korunan işletim sistemi dosyaları da", &["Show protected operating system files", "Korunan işletim sistemi dosyalarını göster"]),
    ("Liste düzeninde de", &["Show thumbnails in the List layout too", "Liste düzeninde de küçük resim göster"]),
    ("Yeni klasörlerin düzeni", &["Default layout", "Varsayılan düzen"]),
    ("Satır boyutu (Ayrıntılar)", &["Default row size", "Varsayılan satır boyutu"]),
    ("Simge boyutu (Izgara)", &["Default icon size", "Varsayılan simge boyutu"]),
    ("Her klasörde aynı düzen ve sıralama", &["Use the same layout and sorting in all folders", "Düzen ve sıralamayı tüm klasörlerde eşitle"]),
    ("Satırın boş yerinden sürükleyince seçim kutusu çizilsin", &["Start a selection box from a row's empty space", "Satırın boş yerinden seçim kutusu başlat"]),
    ("Silmeden önce sor", &["Confirm before deleting", "Silmeden önce onay iste"]),
    ("İlerleme nerede görünsün", &["Transfer progress", "Aktarım ilerlemesi"]),
    ("Listeden açılan klasörler yeni sekmede açılsın", &["Open folders in a new tab", "Klasörleri yeni sekmede aç"]),
    ("Bölmeler", &["Dual pane orientation", "Çift bölme yönü"]),
    ("Sekme başlığında iki klasör", &["Dual pane: both panes' folders on the tab", "Çift bölmede sekmede iki bölmenin klasörü"]),
    ("Sekmenin üzerine gelince öbür bölmenin klasörü", &["Other pane's folder when pointing at a dual-pane tab", "Çift bölmeli sekmenin üzerine gelince öbür bölmenin klasörü"]),
    ("Tüm komutları göster", &["Always show every command in the right-click menu", "Sağ tık menüsünde her zaman tüm komutlar"]),
    ("Çift tıklama resimleri DirectLook'ta açsın", &["Open pictures in DirectLook", "Resimleri DirectLook'ta aç"]),
    ("Gösterilen dosya ve klasör sayısı", &["File and folder result limit", "Dosya ve klasör sonuç sınırı"]),
    ("rustyfiles'ın ad dizini (hızlı)", &["Fast search index", "Hızlı arama dizini"]),
    ("Windows Arama dizini (dosya içerikleri, kind:, size:)", &["Use the Windows Search index", "Aramada Windows dizinini kullan"]),
    ("Kod düzenleyici (“Düzenleyicide aç”)", &["Editor", "Düzenleyici"]),
    ("Tepsi simgesini gizle", &["Hide system tray icon"]),
];

/// Symptoms as people report them, and the setting that answers each (design 3.5): when every word of a phrase is in the query,
/// whatever else it holds, the setting comes first with the sentence under it. Built from the support history: "How to disable
/// media pop up?" holds "media pop up". The sentences are Turkish sources with their English in `i18n_en.rs`.
///
/// Keyed by today's titles (since M28 the Alt+Tab ones and "two start menus" point at the parts' own switches, as the design
/// has them). "columns come back" names Layout and sorting's first row since M17 made it. "auto hide", "free
/// space", "cam" and "dock bigger" are added for the golden queries of 3.9 that the words alone ranked below a title match or a
/// more asked setting.
const PHRASES: &[(&str, &[&str], &str)] = &[
    ("Pencere arka planı", &["black in screenshot", "invisible in obs", "not in screen share", "friend can't see my dock", "can't record", "cam"], "HyperGlass ekran görüntülerine ve kayıtlara girmez: başka bir malzeme seçin, örneğin Düz."),
    ("Düz Dock (camsız)", &["glass dock", "glass effect dock", "dock transparent"], "Düz Dock, Dock'un camını kapatır."),
    ("Simge büyütme", &["animations magnify", "animation dock", "no magnify"], "Animasyonlar ayarı yalnızca yumuşak geçişleri kaldırır; büyümeyi durdurmak için burada Kapalı'yı seçin."),
    ("Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın", &["folders open in explorer", "explorer opens instead", "win+e opens this pc", "replace file explorer", "default manager", "default file manager", "disable file explorer"], "Klasörler ve Win+E rustyfiles'ta açılır."),
    ("Klasör ağacı", &["drives section missing"], "Klasör ağacı açıkken sürücüler ağacın içindedir."),
    ("Düzenini değiştirdiğiniz klasörler kendi düzenini korur", &["columns come back", "folders first does nothing", "layout resets"], "Düzenini değiştirdiğiniz klasörler kendi düzenini korur."),
    ("Windows'un kendi uygulamaları klasörü değil, yalnızca dosyayı açsın", &["photos asks trusted source"], ""),
    ("Arşivleri klasör gibi aç", &["zip opens inside rustyfiles"], ""),
    ("Tüm komutları göster", &["create shortcut missing"], "Seyrek kullanılan komutlar Shift+sağ tıkla gelir."),
    ("Her zaman klasik Windows menüsü", &["win11 context menu", "windows 11 menu"], "Windows 11'in kendi menüsü sunulmaz: rustyfiles'ın menüsü ya da klasik menü açılır."),
    ("Çizim", &["high cpu"], ""),
    ("Windows'un adlarda izin vermediği karakterleri düzelt", &["dot disappears at the end"], ""),
    // (design 3.5, M33)
    // (the key alone asks for what Win+V does, not for leaving it: "Leave Win+V…" has the shorter title and came first, M33)
    ("Win+V ile rustyfiles pano geçmişini aç", &["win+v"], ""),
    ("Sürücü alanı sayıyla", &["free space"], ""),
    ("Dock boyutu", &["dock bigger", "dock smaller"], ""),
    // (issue 3546: in Russian the words alone tie with the flat Dock, which is the more asked setting and came first)
];

/// The settings people ask about most (faq-discord section 1, in its order): among equals, the first gets 30 points, the last 1.
const POPULAR: &[&str] = &[
    "Klasörler, Win+E ve Dosya Gezgini rustyfiles'ta açılsın",
    "Pencere arka planı",
    "Düz Dock (camsız)",
    "Simge büyütme",
    "Tüm komutları göster",
    "Başka programlardan açılan klasörler şurada açılsın",
    "DirectLook: Boşlukla önizleme",
    "Ayarları dışa aktar",
    "Sürücü alanı sayıyla",
    "Klasör ağacı",
    "Menü arka planı",
    "Dock boyutu",
    "Animasyonlar",
    "Explorer pencereleri rustyfiles'a taşınsın",
    // (before the thumbnail cache, whose title is shorter)
    "Küçük resimleri göster",
];

/// The tables' titles, fields and switches by the title as drawn now (in whatever language is active).
struct Known {
    key: HashMap<String, &'static str>,
    fields: HashMap<String, Vec<&'static str>>,
    switches: HashSet<String>,
}

impl Known {
    fn new() -> Self {
        let t = crate::i18n::t;
        let mut key = HashMap::new();
        let titles = WORDS.iter().map(|w| w.0).chain(OLD_NAMES.iter().map(|o| o.0)).chain(PHRASES.iter().map(|p| p.0)).chain(POPULAR.iter().copied());
        for k in titles {
            key.insert(k.to_string(), k);
            key.insert(t(k).to_string(), k);
        }
        let mut fields: HashMap<String, Vec<&'static str>> = HashMap::new();
        let mut switches = HashSet::new();
        for &(field, title, shown) in LABELS {
            fields.entry(t(title).to_string()).or_default().push(field);
            if matches!(shown, Shown::Switch | Shown::Flipped) {
                switches.insert(t(title).to_string());
            }
        }
        Known { key, fields, switches }
    }
}

// ---------------------------------------------------------------- a setting's words, and its score

struct Indexed {
    title_ui: Words,
    title_en: Words,
    raw_ui: String,
    raw_en: String,
    syn: Words,
    old: Vec<(&'static str, Words)>,
    fields: Vec<&'static str>,
    desc: Words,
    page: Words,
    choices: Vec<Choice>,
    phrases: Vec<(Vec<String>, &'static str)>,
    switch: bool,
    popular: i32,
}

/// One thing that can be chosen in a setting: its name as shown, its words there and in English, and those names' own content words
/// (to know a query that is the whole name).
struct Choice {
    shown: String,
    words: Words,
    names: Vec<Vec<String>>,
}

fn choice(shown: &str) -> Choice {
    // (a name can be made of several texts: "Hızlı (varsayılan)" has no English as a whole, its parts have)
    let en: Vec<&str> = match crate::i18n::english_of(shown) {
        Some(en) => vec![en],
        None => shown.split(['(', ')', '（', '）', '/', '／']).filter_map(|part| crate::i18n::english_of(part.trim())).collect(),
    };
    let mut texts = vec![shown];
    texts.extend(en);
    Choice { shown: shown.to_string(), words: words_of(&texts), names: texts.iter().map(|t| parse(t).content).filter(|c| !c.is_empty()).collect() }
}

fn index(d: &Doc, known: &Known) -> Indexed {
    let key = known.key.get(&d.title).copied();
    let en = crate::i18n::english_of(&d.title).unwrap_or("");
    let desc_en = crate::i18n::english_of(&d.desc).unwrap_or("");
    let fields = known.fields.get(&d.title).cloned().unwrap_or_default();
    // (the field names are not words of the setting: "theme" and "animations" are fields too, and a query that says "theme"
    // means the word. A field is matched whole, by `score`)
    let syn_text: Vec<&str> = key.into_iter().flat_map(|k| WORDS.iter().filter(move |w| w.0 == k).map(|w| w.1)).collect();
    let (title_f, en_f) = (fold(&d.title), fold(en));
    let old = key
        .into_iter()
        .flat_map(|k| OLD_NAMES.iter().filter(move |o| o.0 == k).flat_map(|o| o.1.iter().copied()))
        .filter(|o| fold(o) != title_f && fold(o) != en_f)
        .map(|o| (o, words_of(&[o])))
        .collect();
    let phrases = key
        .into_iter()
        .flat_map(|k| PHRASES.iter().filter(move |p| p.0 == k))
        .flat_map(|(_, list, sentence)| list.iter().map(move |ph| (parse(ph).words, *sentence)))
        .filter(|(w, _)| !w.is_empty())
        .collect();
    Indexed {
        title_ui: words_of(&[&d.title]),
        title_en: words_of(&[en]),
        raw_ui: tokens(&d.title).join(" "),
        raw_en: tokens(en).join(" "),
        syn: words_of(&syn_text),
        old,
        fields,
        desc: words_of(&[&d.desc, desc_en, &d.keys]),
        page: words_of(&[&d.page]),
        choices: d.choices.iter().map(|c| choice(c)).collect(),
        phrases,
        switch: known.switches.contains(&d.title),
        popular: key.and_then(|k| POPULAR.iter().position(|p| *p == k)).map_or(0, |i| 30 - i as i32),
    }
}

/// Whether a phrase word is among the query's words: equal, or (from 4 letters) the start of one ("icon" of "icons", "work" of
/// "working"). A typo never makes this tier (design 3.3).
fn in_query(p: &str, q: &Query) -> bool {
    q.words.iter().any(|w| w == p || (p.chars().count() >= 4 && w.starts_with(p)))
}

/// The best way a word is in any of a setting's texts or its page's, its choices aside.
fn in_texts(ix: &Indexed, w: &str) -> Option<Kind> {
    [&ix.title_ui, &ix.title_en, &ix.syn, &ix.desc, &ix.page].into_iter().chain(ix.old.iter().map(|o| &o.1)).filter_map(|t| best_in(w, t)).max()
}

/// Whether a setting's texts hold the query only when a typo in it is forgiven ("night" for "right").
fn needs_typo(ix: &Indexed, q: &Query) -> bool {
    q.content.iter().any(|w| in_texts(ix, w) == Some(Kind::Typo))
}

/// The choice of a setting that answers the query, if one does: one choice holds at least one of the words, and those it does not
/// hold are in the setting's texts or its page's ("dock end task"). A typo never counts: there are many choices, and most are short.
fn by_choice<'a>(ix: &'a Indexed, q: &Query) -> Option<(&'a Choice, i32, bool)> {
    let elsewhere: Vec<bool> = q.content.iter().map(|w| in_texts(ix, w).is_some_and(|k| k > Kind::Typo)).collect();
    let mut best: Option<(&Choice, i32, bool)> = None;
    for c in &ix.choices {
        let found: Vec<Option<Kind>> = q.content.iter().map(|w| best_in(w, &c.words).filter(|k| *k > Kind::Typo)).collect();
        if found.iter().all(Option::is_none) || found.iter().zip(&elsewhere).any(|(k, other)| k.is_none() && !other) {
            continue;
        }
        let whole = c.names.contains(&q.content);
        let inner = found.into_iter().flatten().map(bonus).sum::<i32>();
        if best.as_ref().is_none_or(|b| (whole, inner) > (b.2, b.1)) {
            best = Some((c, inner, whole));
        }
    }
    best
}

/// The best way a setting matches the query, if it does: (tier, the order inside it, why, found by its page only).
fn score(ix: &Indexed, q: &Query) -> Option<(Tier, i32, Why, bool)> {
    let mut best: Option<(Tier, i32, Why, bool)> = None;
    let mut take = |c: (Tier, i32, Why, bool)| {
        if best.as_ref().is_none_or(|b| (c.0, c.1) > (b.0, b.1)) {
            best = Some(c);
        }
    };
    if q.raw == ix.raw_ui || (!ix.raw_en.is_empty() && q.raw == ix.raw_en) {
        take((Tier::Exact, 0, Why::Own, false));
    }
    // a field's name ("dock_autohide", or a pasted settings.toml line, "dock_autohide = true"): the query's first word, and a name
    // with an underscore or the query's only word, so that "theme" in a sentence is the word and not the field
    if q.content.first().is_some_and(|w| ix.fields.contains(&w.as_str()) && (w.contains('_') || q.content.len() == 1)) {
        take((Tier::Exact, 0, Why::Word(q.typed(0)), false));
    }
    for (words, sentence) in &ix.phrases {
        if words.iter().all(|p| in_query(p, q)) {
            take((Tier::Problem, 20 * words.len() as i32, Why::Problem(sentence), false));
        }
    }
    // each content word: how it matches in each of the setting's texts
    let mut all_ui = true;
    let (mut title, mut words, mut anywhere, mut paged) = (Some(0), Some(0), Some(0), true);
    let mut why = Why::Own;
    let mut matched = 0;
    for (i, w) in q.content.iter().enumerate() {
        let ui = best_in(w, &ix.title_ui);
        all_ui &= ui.is_some();
        let t = ui.max(best_in(w, &ix.title_en));
        let syn = best_in(w, &ix.syn);
        let old = ix.old.iter().filter_map(|(name, ws)| best_in(w, ws).map(|k| (k, *name))).max_by_key(|x| x.0);
        let own = t.max(syn).max(old.map(|o| o.0));
        let desc = own.max(best_in(w, &ix.desc));
        let page = desc.max(best_in(w, &ix.page));
        if t.is_none() && own.is_some() && why == Why::Own {
            why = if syn.is_some() { Why::Word(q.typed(i)) } else { Why::OldName(old.map_or("", |o| o.1)) };
        }
        title = title.zip(t).map(|(s, k)| s + bonus(k));
        words = words.zip(own).map(|(s, k)| s + bonus(k));
        anywhere = anywhere.zip(desc).map(|(s, k)| s + bonus(k));
        paged &= page.is_some();
        matched += usize::from(page.is_some());
    }
    // (the start of words or whole words is worth at most the room below the next tier; a typo always costs)
    let cap = |s: i32| s.min(90);
    let in_title = q.intent_words.iter().filter(|v| ix.title_ui.list.contains(v) || ix.title_en.list.contains(v)).count() as i32 * 20;
    let choice = by_choice(ix, q);
    if let Some((c, s, true)) = choice.as_ref().filter(|_| needs_typo(ix, q)) {
        // (the choice is the query as it is written, the other texts only look like it)
        take((Tier::Choice, cap(*s), Why::Choice(c.shown.clone()), false));
    } else if let Some(s) = title {
        take((Tier::Title, cap(s + in_title) + if all_ui { 10 } else { 0 }, Why::Own, false));
    } else if let Some(s) = words {
        take((Tier::Words, cap(s), why, false));
    } else if let Some(s) = anywhere {
        take((Tier::Anywhere, cap(s), Why::Own, false));
    } else if paged {
        // (only through the page's name or blurb: below the settings that name the words themselves, issue 4694)
        take((Tier::Anywhere, -30, Why::Own, true));
    } else if let Some((c, s, _)) = choice {
        take((Tier::Choice, cap(s), Why::Choice(c.shown.clone()), false));
    } else if q.content.len() >= 3 && matched + 1 >= q.content.len() {
        take((Tier::Partly, 0, Why::Own, false));
    }
    best.map(|(tier, inner, why, by_page)| (tier, inner + if q.offish && ix.switch { 50 } else { 0 }, why, by_page))
}

fn scored(ix: &[Indexed], q: &Query) -> Vec<Hit> {
    ix.iter().enumerate().filter_map(|(index, x)| score(x, q).map(|(tier, inner, why, by_page)| Hit { index, tier, whole: tier == Tier::Choice && by_choice(x, q).is_some_and(|c| c.2), why, inner, popular: x.popular, by_page })).collect()
}

/// The most settings a query finds by their choices alone.
const CHOICE_ROWS: usize = 5;

/// Keeps the choices many settings have ("Left", "Small", "Default") from filling the results. When more than [`CHOICE_ROWS`]
/// settings are found by a choice, only those whose choice is the whole query stay; when these are too many as well, the word says
/// nothing about which setting is meant, and none stays beside results of a better tier. With no such results the first ones stay.
fn thin_choices(hits: &mut Vec<Hit>) {
    let count = |hits: &[Hit], whole: bool| hits.iter().filter(|h| h.tier == Tier::Choice && (h.whole || !whole)).count();
    if count(hits, false) <= CHOICE_ROWS {
        return;
    }
    if count(hits, true) > 0 {
        hits.retain(|h| h.tier != Tier::Choice || h.whole);
    }
    let room = match count(hits, false) {
        n if n <= CHOICE_ROWS => return,
        _ if hits.iter().any(|h| h.tier > Tier::Choice) => 0,
        _ => CHOICE_ROWS,
    };
    let mut kept = 0;
    hits.retain(|h| {
        kept += usize::from(h.tier == Tier::Choice);
        h.tier != Tier::Choice || kept <= room
    });
}

/// The settings to search, with their words folded once (a search per keystroke then only compares).
pub(crate) struct Index {
    ix: Vec<Indexed>,
    lens: Vec<usize>,
}

impl Index {
    pub(crate) fn new(docs: &[Doc]) -> Self {
        let known = Known::new();
        Index { ix: docs.iter().map(|d| index(d, &known)).collect(), lens: docs.iter().map(|d| d.title.chars().count()).collect() }
    }

    /// The settings that match `query`, best first (design 3.2): the tiers, then inside a tier the order of [`Hit`], then the
    /// FAQ rank, then the shorter title; those found only through their page keep the pages' order. Nothing for a query of one
    /// letter, or of little words and verbs only ("how do i").
    pub(crate) fn search(&self, query: &str) -> Vec<Hit> {
        if !is_searchable(query) {
            return Vec::new();
        }
        let q = parse(query);
        let mut hits = scored(&self.ix, &q);
        // a query that is the name of a choice has no typo in it: "night light" is not "right" and "light", which many settings hold
        let named = hits.iter().any(|h| h.whole);
        let meant = |h: &Hit, q: &Query| !named || h.tier == Tier::Choice || h.tier > Tier::Title || !needs_typo(&self.ix[h.index], q);
        hits.retain(|h| meant(h, &q));
        // "auto hide" for "autohide", "hyper mouse" for "HyperMouse": the words written together, when nothing better was found
        if q.content.len() >= 2 && hits.iter().all(|h| h.tier <= Tier::Anywhere) {
            let joined = Query { content: vec![q.content.concat()], shown: vec![q.shown.join(" ")], ..q.clone() };
            for mut h in scored(&self.ix, &joined).into_iter().filter(|h| meant(h, &joined)) {
                h.inner -= 40;
                match hits.iter_mut().find(|x| x.index == h.index) {
                    Some(x) if (h.tier, h.inner) > (x.tier, x.inner) => *x = h,
                    Some(_) => {}
                    None => hits.push(h),
                }
            }
        }
        hits.sort_by(|a, b| {
            let len = |h: &Hit| if h.by_page { 0 } else { self.lens[h.index] };
            (b.tier, b.inner, b.popular).cmp(&(a.tier, a.inner, a.popular)).then(len(a).cmp(&len(b))).then(a.index.cmp(&b.index))
        });
        thin_choices(&mut hits);
        hits
    }
}

/// [`Index::search`] over settings searched once (the tests'; the window keeps its [`Index`]).
#[cfg(test)]
pub(crate) fn search(docs: &[Doc], query: &str) -> Vec<Hit> {
    Index::new(docs).search(query)
}

/// Byte spans in `slice` matching an already-folded `needle`, skipping spaces so joined shortcuts like "Win + 空格" map back
/// to exact UTF-8 character boundaries in the original text.
fn folded_spans(slice: &str, needle: &str) -> Vec<Range<usize>> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return Vec::new();
    }
    let mut folded_chars: Vec<char> = Vec::new();
    let mut map: Vec<Range<usize>> = Vec::new();
    for (i, ch) in slice.char_indices() {
        if ch.is_whitespace() {
            continue;
        }
        let end = i + ch.len_utf8();
        for fc in fold(&slice[i..end]).chars() {
            folded_chars.push(fc);
            map.push(i..end);
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle_chars.len() <= folded_chars.len() {
        if folded_chars[i..i + needle_chars.len()] == needle_chars[..] {
            out.push(map[i].start..map[i + needle_chars.len() - 1].end);
            i += needle_chars.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Where the query's words stand in a text (a title or a description as drawn), to draw them in bold (design 3.7).
/// CJK spans are highlighted to the matched substrings rather than the whole unspaced phrase, with overlapping spans merged so
/// GPUI receives strictly ordered, disjoint ranges.
pub(crate) fn marks(text: &str, query: &str) -> Vec<Range<usize>> {
    let q = parse(query);
    let mut spans: Vec<Range<usize>> = Vec::new();
    for (r, w) in pieces(text) {
        if has_cjk(&w) {
            let slice = &text[r.clone()];
            for c in q.content.iter().filter(|c| !c.is_empty() && has_cjk(c)) {
                for (pos, m) in slice.match_indices(c.as_str()) {
                    spans.push((r.start + pos)..(r.start + pos + m.len()));
                }
            }
        } else {
            let parts: Vec<&str> = std::iter::once(w.as_str()).chain(w.split(['+', '-', '_', '.'])).collect();
            if q.content.iter().any(|c| parts.iter().any(|p| kind(c, p).is_some())) {
                spans.push(r);
            }
        }
    }
    // Mixed CJK shortcuts joined across '+' (e.g. "Win+空格" or "Win + 空格") are split by `pieces` but indexed together by
    // `tokens_at`; highlight their matched spans too.
    if q.content.iter().any(|c| c.contains('+') && has_cjk(c)) {
        for (r, w) in tokens_at(text) {
            if !w.contains('+') || !has_cjk(&w) {
                continue;
            }
            let slice = &text[r.clone()];
            for c in q.content.iter().filter(|c| c.contains('+') && has_cjk(c)) {
                for m in folded_spans(slice, c) {
                    spans.push((r.start + m.start)..(r.start + m.end));
                }
            }
        }
    }
    spans.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for r in spans {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// For a query that found nothing: up to `n` settings whose titles come nearest it, letter for letter ("Did you mean", design
/// 3.7), nearest first; none further than two letters a word.
pub(crate) fn nearest(docs: &[Doc], query: &str, n: usize) -> Vec<usize> {
    let q = parse(query);
    if q.content.is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut near: Vec<(usize, usize, usize)> = docs
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let words = tokens(&d.title);
            let cost: usize = q.content.iter().map(|w| words.iter().map(|x| distance(w, x)).min().unwrap_or(usize::MAX).min(w.chars().count())).sum();
            (cost <= 2 * q.content.len() && cost < q.content.iter().map(|w| w.chars().count()).sum::<usize>()).then_some((cost, d.title.chars().count(), i))
        })
        .collect();
    near.sort();
    near.into_iter().filter(|x| seen.insert(docs[x.2].title.clone())).take(n).map(|x| x.2).collect()
}

/// The most results a page shows in the list; the rest are counted under them ("3 more on this page").
pub(crate) const GROUP_ROWS: usize = 5;

/// One page's part of the results (design 3.7).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Group<K> {
    /// The page.
    pub key: K,
    /// The results shown, as places in the list given to [`groups`].
    pub rows: Vec<usize>,
    /// The page's results not shown, and the first of them (where "N more" opens the page).
    pub more: usize,
    pub first_hidden: Option<usize>,
    /// The results that hold all but one word (tier 5), which stand apart under "Partly matching".
    pub partly: bool,
}

/// The results (each as its page and whether it is a partly match, best first) grouped by page, in the order of each page's best
/// result; the partly matches after all the others, grouped the same way.
pub(crate) fn groups<K: PartialEq + Copy>(found: &[(K, bool)]) -> Vec<Group<K>> {
    let mut out: Vec<Group<K>> = Vec::new();
    for partly in [false, true] {
        let from = out.len();
        for (i, &(key, p)) in found.iter().enumerate().filter(|x| x.1.1 == partly) {
            match out[from..].iter_mut().find(|g| g.key == key) {
                Some(g) if g.rows.len() < GROUP_ROWS => g.rows.push(i),
                Some(g) => {
                    g.more += 1;
                    g.first_hidden.get_or_insert(i);
                }
                None => out.push(Group { key, rows: vec![i], more: 0, first_hidden: None, partly: p }),
            }
        }
    }
    out
}

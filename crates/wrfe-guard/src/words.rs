//! Every word of the setup window, in English and in Arabic.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Ar,
}

impl Lang {
    pub fn rtl(self) -> bool {
        self == Lang::Ar
    }
}

macro_rules! words {
    ($($key:ident: $en:expr, $ar:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum W { $($key),* }
        impl W {
            #[cfg(test)]
            pub const ALL: &'static [W] = &[$(W::$key),*];
            pub fn of(self, lang: Lang) -> &'static str {
                match self { $(W::$key => if lang == Lang::Ar { $ar } else { $en }),* }
            }
        }
    };
}

fn arabic(text: &str) -> bool {
    text.chars().any(|c| ('\u{600}'..='\u{6FF}').contains(&c))
}

/// Keeps Latin words in order inside Arabic text: "64-bit" would turn into "bit-64" there, and a path would lose its ends.
pub fn in_order(text: &str) -> String {
    if !arabic(text) {
        return text.to_string();
    }
    let mut out = text.to_string();
    for kind in ["64-bit", "32-bit"] {
        out = out.replace(kind, &format!("\u{200E}{kind}\u{200E}"));
    }
    out
}

/// The text with `{0}`, `{1}`… filled in.
pub fn fill(text: &str, with: &[&str]) -> String {
    let rtl = arabic(text);
    let mut out = text.to_string();
    for (i, w) in with.iter().enumerate() {
        // (a path or a name in Arabic text is a piece of its own, written from left to right)
        let piece = if rtl && !w.is_empty() && !arabic(w) { format!("\u{202A}{w}\u{202C}") } else { w.to_string() };
        out = out.replace(&format!("{{{i}}}"), &piece);
    }
    in_order(&out)
}

words! {
    AppTitle: "WRFE setup and test", "إعداد WRFE واختباره";
    NavStart: "Start", "البداية";
    NavTest: "Test", "الاختبار";
    NavPrograms: "Your programs", "برامجك";
    NavHelp: "Help", "المساعدة";
    OtherLang: "العربية", "English";
    OpenWrfe: "Open WRFE", "فتح WRFE";
    On: "on", "يعمل";
    Off: "off", "متوقف";

    // ---- start
    StartTitle: "WRFE in your programs", "‏WRFE في برامجك";
    StartIntro:
        "When a program asks you to open or save a file, Windows shows its own window. With WRFE on, WRFE opens instead. Each switch works at once, and you can switch it back at any time.",
        "عندما يطلب منك أي برنامج فتح ملف أو حفظه، يعرض Windows نافذته الخاصة. عند تشغيل WRFE تفتح نافذة WRFE بدلاً منها. كل مفتاح يعمل فوراً، ويمكنك إرجاعه في أي وقت.";
    BothOn: "WRFE is on for 64-bit and 32-bit programs", "‏WRFE يعمل في برامج 64-bit وبرامج 32-bit";
    BothOnText: "Next step: test it. It takes a few seconds.", "الخطوة التالية: اختبره. يستغرق الاختبار بضع ثوانٍ.";
    OneOn: "WRFE is on for {0}-bit programs only", "‏WRFE يعمل في برامج {0}-bit فقط";
    OneOnText: "Switch the other one on too, so that every program uses WRFE.", "شغّل المفتاح الآخر أيضاً حتى تستخدم كل البرامج WRFE.";
    AllOff: "WRFE is off: programs use Windows' own window", "‏WRFE متوقف: البرامج تستخدم نافذة Windows الأصلية";
    AllOffText: "Switch the first two on to use WRFE in your programs.", "شغّل المفتاحين الأولين لاستخدام WRFE في برامجك.";
    Stopped: "WRFE is stopped everywhere", "‏WRFE متوقف في كل مكان";
    StoppedText: "Every program uses Windows' own window until you start WRFE again.", "كل البرامج تستخدم نافذة Windows الأصلية إلى أن تشغّل WRFE من جديد.";
    StartAgain: "Start WRFE again", "تشغيل WRFE من جديد";
    FileMissing: "A file of WRFE is missing", "هناك ملف ناقص من ملفات WRFE";
    FileMissingText: "{0} is not there. Install WRFE again; until then programs use Windows' own window.", "الملف {0} غير موجود. ثبّت WRFE مرة أخرى؛ وحتى ذلك الحين تستخدم البرامج نافذة Windows الأصلية.";
    TestNow: "Test it now", "اختبره الآن";
    Sw64: "Open / Save windows of 64-bit programs", "نوافذ الفتح والحفظ في برامج 64-bit";
    Sw64Text: "Most programs of today.", "معظم البرامج الحالية.";
    Sw32: "Open / Save windows of 32-bit programs", "نوافذ الفتح والحفظ في برامج 32-bit";
    Sw32Text: "Older programs and some small ones.", "البرامج القديمة وبعض البرامج الصغيرة.";
    SwFolders: "Open folders and Win+E in WRFE", "فتح المجلدات و Win+E في WRFE";
    SwFoldersText: "Optional. WRFE opens when you open a folder, instead of File Explorer.", "اختياري. يفتح WRFE عند فتح أي مجلد بدلاً من مستكشف الملفات.";
    SwStartup: "Start WRFE with Windows", "تشغيل WRFE مع Windows";
    SwStartupText: "Optional. WRFE waits in the background, so the first window opens faster.", "اختياري. ينتظر WRFE في الخلفية، فتفتح أول نافذة أسرع.";
    TakenOver: "Another program is registered here now: {0}", "برنامج آخر مسجَّل هنا الآن: {0}";
    WayBack: "The way back", "طريق الرجوع";
    SavedRow: "Your Windows settings were saved before the first change", "تم حفظ إعدادات Windows قبل أول تغيير";
    SavedRowText: "Saved {0}. Nothing writes over this copy.", "حُفظت في {0}. لا شيء يكتب فوق هذه النسخة.";
    NotSavedRow: "Nothing has been changed yet", "لم يتغير أي شيء بعد";
    NotSavedRowText: "When you switch something on, your Windows settings are saved first.", "عند تشغيل أي مفتاح، تُحفظ إعدادات Windows أولاً.";
    BackupBroken: "The saved copy cannot be read", "لا يمكن قراءة النسخة المحفوظة";
    BackupBrokenText: "WRFE changes nothing more until this is solved: {0}", "لن يغيّر WRFE أي شيء آخر حتى يُحل هذا: {0}";
    PutBack: "Put Windows back as it was", "إرجاع Windows كما كان";
    Compare: "Compare with the saved copy", "المقارنة مع النسخة المحفوظة";
    OpenBackup: "Open the folder", "فتح المجلد";
    PutBackAsk:
        "This switches everything of WRFE off and makes these Windows settings exactly as they were before WRFE. Another program has registered itself there since: {0}. It loses that place. Go on?",
        "سيؤدي هذا إلى إيقاف كل ما يخص WRFE وإرجاع إعدادات Windows هذه تماماً كما كانت قبل WRFE. لكن برنامجاً آخر سجّل نفسه هناك بعد ذلك: {0}، وسيفقد مكانه. هل تريد المتابعة؟";
    IsBack: "Windows is as it was before WRFE", "عاد Windows كما كان قبل WRFE";
    IsBackText: "{0} places were compared with the saved copy, and all are the same.", "تمت مقارنة {0} مواضع مع النسخة المحفوظة، وكلها متطابقة.";
    BackInstead:
        "Before WRFE another program answered here, and its file is gone now ({0}). Windows' own window is used instead, or nothing would open.",
        "قبل WRFE كان برنامج آخر يجيب هنا، وملفه لم يعد موجوداً ({0}). لذلك تُستخدم نافذة Windows الأصلية، وإلا فلن تفتح أي نافذة.";
    BackFailed: "Not everything could be put back", "تعذّر إرجاع كل شيء";
    BackFailedText:
        "{0}\nOpen the folder with the saved copy and double-click the file “Put Windows back”: Windows does it itself then.",
        "‏{0}\nافتح مجلد النسخة المحفوظة وانقر نقراً مزدوجاً على الملف “Put Windows back”: عندها يقوم Windows بذلك بنفسه.";
    SameAsSaved: "Everything is as in the saved copy", "كل شيء مطابق للنسخة المحفوظة";
    SameAsSavedText: "WRFE has nothing registered in Windows now.", "ليس لدى WRFE أي شيء مسجَّل في Windows الآن.";
    DiffersFromSaved: "{0} places differ from the saved copy", "هناك {0} مواضع تختلف عن النسخة المحفوظة";
    DiffersText: "That is what the switches above changed. “Put Windows back as it was” undoes all of it.", "هذا ما غيّرته المفاتيح أعلاه. زر “إرجاع Windows كما كان” يلغي كل ذلك.";
    ChangeFailed: "That did not work, and nothing was changed", "لم ينجح ذلك، ولم يتغير أي شيء";
    NotLoaded: "Windows does not load WRFE into {0}-bit programs", "لا يحمّل Windows ملف WRFE في برامج {0}-bit";
    NotLoadedText:
        "This was tried right after switching it on, and it was put back at once: those programs keep Windows' own window. An antivirus program often blocks new files; allow WRFE there and try again. Windows says: {0}",
        "جُرّب ذلك مباشرة بعد التشغيل، وأُعيد كل شيء فوراً: تبقى مع هذه البرامج نافذة Windows الأصلية. كثيراً ما تمنع برامج مكافحة الفيروسات الملفات الجديدة؛ اسمح لـ WRFE فيها ثم حاول مرة أخرى. يقول Windows: {0}";
    NeverTitle: "This PC cannot use WRFE for file windows", "لا يمكن لهذا الجهاز استخدام WRFE لنوافذ الملفات";
    NeverArm:
        "It has an ARM processor. Many of its programs cannot load a file made for Intel and AMD processors, and would show no file window at all. So the first two switches stay off. WRFE itself works as a file explorer.",
        "معالج هذا الجهاز من نوع ARM. كثير من برامجه لا يستطيع تحميل ملف مصنوع لمعالجات Intel و AMD، ولن تظهر فيها أي نافذة ملفات. لذلك يبقى المفتاحان الأولان متوقفين. أما WRFE نفسه فيعمل كمستكشف ملفات.";
    NeverSmart:
        "Smart App Control is on in Windows Security. It lets only signed programs in, and WRFE is not signed: programs would show no file window at all. So the first two switches stay off.",
        "ميزة Smart App Control تعمل في أمن Windows. هي لا تسمح إلا بالبرامج الموقّعة، و WRFE غير موقّع: لن تظهر في البرامج أي نافذة ملفات. لذلك يبقى المفتاحان الأولان متوقفين.";
    GaveBack:
        "Windows could not load WRFE's file for these programs any more: {0}. They would have shown no file window at all, so WRFE gave them Windows' own window back. An antivirus program may have taken the file away. To use WRFE there again, install it once more.",
        "لم يعد Windows يستطيع تحميل ملف WRFE في هذه البرامج: {0}. ما كانت لتظهر فيها أي نافذة ملفات، لذلك أعاد لها WRFE نافذة Windows الأصلية. ربما أزال برنامج مكافحة الفيروسات هذا الملف. لاستخدام WRFE فيها مجدداً، ثبّته مرة أخرى.";

    // ---- test
    TestTitle: "Does it work?", "هل يعمل؟";
    TestIntro:
        "There are two kinds of programs, 64-bit and 32-bit, and Windows keeps them apart. Both are tested here.",
        "البرامج نوعان: 64-bit و 32-bit، ويعاملهما Windows بشكل منفصل. هنا يُختبر الاثنان.";
    Step1: "1. Automatic check", "1. الفحص التلقائي";
    Step1Text:
        "Two small test programs ask for a file window the way any program does. Every answer is compared with Windows' own window. No window opens.",
        "برنامجا اختبار صغيران يطلبان نافذة الملفات كما يفعل أي برنامج، وتُقارن كل إجابة مع نافذة Windows الأصلية. لن تفتح أي نافذة.";
    CheckNow: "Check now", "افحص الآن";
    Checking: "Checking…", "جارٍ الفحص…";
    Kind: "{0}-bit programs", "برامج {0}-bit";
    NotChecked: "Not checked yet", "لم يُفحص بعد";
    CheckGood:
        "WRFE answers. All {0} commands are answered as Windows answers them, and the way to WRFE and back works ({1} ms).",
        "‏WRFE يجيب. كل الأوامر ({0}) تُجاب كما يجيب Windows، والطريق إلى WRFE والعودة يعمل ({1} مللي ثانية).";
    CheckOffState: "This kind is switched off on the Start page: Windows' own window answers.", "هذا النوع متوقف في صفحة البداية: نافذة Windows الأصلية هي التي تجيب.";
    CheckOther: "Windows' own window answers, although WRFE is on: {0}", "نافذة Windows الأصلية هي التي تجيب مع أن WRFE يعمل: {0}";
    CheckCommands: "WRFE answers, but {0} of {1} commands are answered differently: {2}", "‏WRFE يجيب، لكن {0} من {1} من الأوامر تُجاب بشكل مختلف: {2}";
    CheckWay: "WRFE's DLL answers, but the way to WRFE and back does not work: {0}", "ملف DLL الخاص بـ WRFE يجيب، لكن الطريق إلى WRFE والعودة لا يعمل: {0}";
    CheckNoProgram: "The test program did not run: {0}", "لم يعمل برنامج الاختبار: {0}";
    Step2: "2. See it yourself", "2. جرّب بنفسك";
    Step2Text:
        "Each button opens a real window, as a program of that kind does. Pick something or press Cancel. Nothing on your disk is changed.",
        "كل زر يفتح نافذة حقيقية كما يفعل برنامج من ذلك النوع. اختر أي شيء أو اضغط إلغاء. لن يتغير أي شيء على القرص.";
    RowOpen: "Open a file", "فتح ملف";
    RowMany: "Open several files", "فتح عدة ملفات";
    RowFolder: "Pick a folder", "اختيار مجلد";
    RowSave: "Save a file", "حفظ ملف";
    RowExtra: "Save, with the program's own buttons", "حفظ، مع أزرار البرنامج نفسه";
    TryIt: "Try it", "جرّب";
    WasWrfe: "WRFE", "WRFE";
    WasWindows: "Windows", "Windows";
    WindowOpen: "The test window is open. Pick something in it, or press Cancel.", "نافذة الاختبار مفتوحة. اختر شيئاً فيها أو اضغط إلغاء.";
    ResultWrfe: "That was WRFE's window ({0}-bit)", "كانت تلك نافذة WRFE ‏({0}-bit)";
    ResultWindows: "That was Windows' own window ({0}-bit)", "كانت تلك نافذة Windows الأصلية ({0}-bit)";
    ResultNobody: "No window was seen ({0}-bit)", "لم تظهر أي نافذة ({0}-bit)";
    Picked: "The program was given: {0}", "وصل إلى البرنامج: {0}";
    Cancelled: "You pressed Cancel, and the program was told so.", "ضغطت إلغاء، وعلم البرنامج بذلك.";
    OldKind: "The old kind of window", "النوع القديم من النوافذ";
    OldKindText:
        "Some old programs use functions from before Windows Vista. WRFE does not reach those: they keep Windows' own window. Here you can see how that looks.",
        "بعض البرامج القديمة تستخدم دوال أقدم من Windows Vista، ولا يصل إليها WRFE: تبقى معها نافذة Windows الأصلية. هنا يمكنك رؤية شكلها.";
    RowOld: "The old way to open a file", "الطريقة القديمة لفتح ملف";
    NextPrograms: "Next: try your own programs", "التالي: جرّب برامجك";

    // ---- programs
    ProgramsTitle: "Now try your own programs", "الآن جرّب برامجك";
    ProgramsIntro:
        "Open a program you use and press its Open, Save as or Browse button. It appears in the list below by itself, with what it got. A program that was already running may have to be closed and opened again first.",
        "افتح برنامجاً تستخدمه واضغط زر فتح أو حفظ باسم أو استعراض (Browse) فيه. سيظهر في القائمة أدناه تلقائياً مع النافذة التي حصل عليها. إذا كان البرنامج مفتوحاً من قبل، فقد تحتاج إلى إغلاقه وفتحه مرة أخرى.";
    Ideas: "Good ones to try", "برامج جيدة للتجربة";
    Idea1: "Notepad: File › Open, and File › Save as", "المفكرة (Notepad): ملف › فتح، ثم ملف › حفظ باسم";
    Idea2: "Your web browser: Ctrl+S, or an upload button on a web page", "متصفح الإنترنت: Ctrl+S، أو زر رفع ملف في أي موقع";
    Idea3: "Paint: File › Save as", "الرسام (Paint): ملف › حفظ باسم";
    Idea4: "Word, Excel or LibreOffice: Save as › Browse", "‏Word أو Excel أو LibreOffice: حفظ باسم › استعراض";
    Idea5: "An older program, for the 32-bit side", "برنامج قديم، لاختبار جانب 32-bit";
    Tried: "Programs that asked for a file window", "البرامج التي طلبت نافذة ملفات";
    NoneYet: "None yet. This list fills by itself.", "لا شيء بعد. تمتلئ هذه القائمة تلقائياً.";
    GotWrfe: "WRFE opened", "فتحت نافذة WRFE";
    GotAsking: "It is asking now", "يطلب الآن";
    GotWindows: "Windows' own window opened", "فتحت نافذة Windows الأصلية";
    WhyListed: "this program keeps it on purpose (WRFE › Settings › Advanced can change that)", "هذا البرنامج يحتفظ بها عن قصد (يمكن تغيير ذلك من WRFE › الإعدادات › متقدم)";
    WhyOff: "WRFE was switched off", "كان WRFE متوقفاً";
    WhyFell: "this program closed by itself twice while WRFE's window was open", "أُغلق هذا البرنامج من تلقاء نفسه مرتين أثناء فتح نافذة WRFE";
    WhyNoAnswer: "WRFE did not answer, or you chose it there", "لم يُجب WRFE، أو اخترتها أنت هناك";
    Times: "{0} times", "{0} مرات";
    Once: "once", "مرة واحدة";
    TryAgain: "Use WRFE again", "استخدام WRFE مجدداً";
    CopyResults: "Copy the results", "نسخ النتائج";
    Copied: "Copied. You can paste the results into a message.", "تم النسخ. يمكنك لصق النتائج في رسالة.";
    ClearList: "Empty the list", "إفراغ القائمة";

    // ---- help
    HelpTitle: "Help", "المساعدة";
    WhatChanges: "What WRFE changes in Windows", "ما الذي يغيّره WRFE في Windows";
    WhatChangesText:
        "Only entries in your own part of the registry (HKEY_CURRENT_USER). No file of Windows is changed, no administrator rights are needed, and other users of this PC are not affected.",
        "فقط إدخالات في الجزء الخاص بك من سجل النظام (HKEY_CURRENT_USER). لا يُغيَّر أي ملف من ملفات Windows، ولا حاجة إلى صلاحيات المسؤول، ولا يتأثر المستخدمون الآخرون لهذا الجهاز.";
    StopNow: "Stop WRFE everywhere now", "إيقاف WRFE في كل مكان الآن";
    StopText:
        "If a program shows no file window, closes by itself or does anything strange: this makes every program use Windows' own window again at once, also the programs that are open now. WRFE remembers what was on, for when you start it again.",
        "إذا لم تظهر نافذة الملفات في برنامج ما، أو أُغلق من تلقاء نفسه، أو حدث أي شيء غريب: هذا يجعل كل البرامج تستخدم نافذة Windows الأصلية فوراً، حتى البرامج المفتوحة الآن. ويتذكر WRFE ما كان يعمل، إلى أن تشغّله من جديد.";
    IfProblem: "If there is a problem", "إذا حدثت مشكلة";
    ByHand: "Undo without WRFE", "الإرجاع بدون WRFE";
    ByHandText:
        "Even if WRFE does not start any more: open the folder with the saved copy, double-click “Put Windows back (double-click)” and answer Yes.",
        "حتى لو لم يعد WRFE يعمل: افتح مجلد النسخة المحفوظة، وانقر نقراً مزدوجاً على “Put Windows back (double-click)” وأجب بنعم.";
    Removing: "Removing WRFE", "إزالة WRFE";
    RemovingText:
        "Windows Settings › Apps › Installed apps › WRFE › Uninstall. It puts Windows back first, checks that, and only then removes its files. Programs that are open keep working.",
        "إعدادات Windows › التطبيقات › التطبيقات المثبتة › WRFE › إلغاء التثبيت. يُرجع Windows كما كان أولاً، ويتحقق من ذلك، وبعدها فقط يحذف ملفاته. وتبقى البرامج المفتوحة تعمل.";
    KeepsTitle: "When a program still shows Windows' window", "عندما يبقى برنامج يعرض نافذة Windows";
    Keeps1: "Programs that run as administrator: Windows ignores personal settings there.", "البرامج التي تعمل كمسؤول: يتجاهل Windows الإعدادات الشخصية فيها.";
    Keeps2: "Old programs that use functions from before Windows Vista.", "البرامج القديمة التي تستخدم دوال أقدم من Windows Vista.";
    Keeps3: "Some apps from the Microsoft Store, which have a picker of their own.", "بعض تطبيقات Microsoft Store التي لها نافذة اختيار خاصة بها.";
    Keeps4: "These programs, which are known to have trouble with a replacement: {0}.", "هذه البرامج المعروف أن الاستبدال يسبب لها مشاكل: {0}.";
    About: "WRFE {0}. Made from the file explorer of rustyfiles by Özer Güzel, MIT licence.", "‏WRFE {0}. مبني على مستكشف الملفات في مشروع rustyfiles لـ Özer Güzel، برخصة MIT.";
    ShowLicence: "Licence", "الرخصة";

    // ---- without the window
    CannotQuit: "WRFE is still running, maybe because it is copying files. Close it and press Retry.", "ما زال WRFE يعمل، ربما لأنه ينسخ ملفات. أغلقه ثم اضغط إعادة المحاولة.";
    UninstallFailed:
        "Windows could not be put back completely, so WRFE's files stay for now:\n{0}\n\nThe copy of your settings is in:\n{1}\nDouble-click “Put Windows back (double-click)” there, then remove WRFE again.",
        "تعذّر إرجاع Windows بالكامل، لذلك تبقى ملفات WRFE الآن:\n{0}\n\nنسخة إعداداتك موجودة في:\n{1}\nانقر نقراً مزدوجاً على “Put Windows back (double-click)” هناك، ثم أزل WRFE مرة أخرى.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_there_in_both_languages_with_the_same_gaps() {
        let gaps = |t: &str| (0..5).filter(|i| t.contains(&format!("{{{i}}}"))).collect::<Vec<_>>();
        for w in W::ALL {
            let (en, ar) = (w.of(Lang::En), w.of(Lang::Ar));
            assert!(!en.trim().is_empty() && !ar.trim().is_empty(), "{w:?}");
            assert_eq!(gaps(en), gaps(ar), "{w:?}");
        }
    }

    #[test]
    fn gaps_are_filled() {
        assert_eq!(fill("{0} of {1}, {0}", &["a", "b"]), "a of b, a");
        assert_eq!(fill("none", &["a"]), "none");
    }

    #[test]
    fn latin_words_keep_their_order_in_arabic() {
        assert_eq!(in_order("64-bit programs"), "64-bit programs");
        assert_eq!(in_order("برامج 64-bit"), "برامج \u{200E}64-bit\u{200E}");
        assert_eq!(fill("الملف {0}", &[r"C:\a\"]), "الملف \u{202A}C:\\a\\\u{202C}");
        assert_eq!(fill("الملف {0}", &["ملف"]), "الملف ملف");
    }
}

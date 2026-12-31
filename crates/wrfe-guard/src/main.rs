//! WRFE's setup and test program.
//!
//! It is the only part of WRFE that changes Windows (see `wrfe_reg` for what, and for the way back), and it needs nothing of the file
//! explorer itself: it still works when that does not start.
//!
//! Without arguments it is a window (`win`). With one of these it does one thing and ends, 0 for success:
//!
//! * `--install`: after the files are in place. Saves Windows' settings, then switches the file windows on; an update keeps the choice.
//! * `--before-update`: stops WRFE everywhere and ends it, so that its files can be replaced.
//! * `--uninstall`: ends WRFE, puts Windows back, checks that. Not 0: the files must stay.
//! * `--on <what>`, `--off <what>`: `dialogs64`, `dialogs32`, `folders`, `startup`, or several with commas.
//! * `--restore`: everything exactly as it was before WRFE.
//! * `--stop`, `--go-on`: stops WRFE everywhere for a while, and starts what was on again.
//! * `--watch`: the look at each sign-in. A file window that Windows cannot load WRFE's DLL for any more is given back to Windows.
//! * `--status`: how things stand, as text on the standard output.
//!
//! `--quiet` with any of them: no message boxes.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod act;
mod layout;
#[cfg(windows)]
mod os;
mod pages;
mod programs;
mod report;
#[cfg(windows)]
mod win;
mod words;

#[cfg(windows)]
fn main() {
    std::process::exit(run());
}

#[cfg(windows)]
fn run() -> i32 {
    use wrfe_reg::{Feature, Mode, win::User};
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let after = |a: &str| args.iter().position(|x| x == a).and_then(|i| args.get(i + 1)).cloned();
    let quiet = has("--quiet");
    let Some(mut env) = act::Env::of_this_program() else { return 3 };
    env.never = os::never();
    let lang = win::language(&env);
    let view = pages::View { lang, never: env.never, ..Default::default() };
    let tell = |text: &str| {
        if !quiet {
            win::message(words::W::AppTitle.of(lang), text);
        }
        eprintln!("{text}");
    };
    let (now, stamp) = os::now();
    let exe = env.files.join("WRFE.exe");
    if has("--before-update") {
        // (every program gets Windows' own window while the files are changed)
        if let Err(e) = act::stop(&User, &env, true) {
            tell(&format!("{}\n\n{e}", words::W::ChangeFailed.of(lang)));
            return 1;
        }
        while !os::quit_wrfe(&exe) {
            if quiet || !win::retry(words::W::AppTitle.of(lang), words::W::CannotQuit.of(lang)) {
                let _ = act::go_on(&User, &env, &now, &os::windows(), &os::loads);
                return 2;
            }
        }
        return 0;
    }
    if has("--install") {
        return match act::install(&User, &env, &now, &os::windows(), &os::loads) {
            Ok(trouble) => {
                os::associations_changed();
                if !trouble.is_empty() {
                    tell(&view.troubles(&trouble));
                }
                0
            }
            Err(e) => {
                tell(&format!("{}\n\n{e}", words::W::ChangeFailed.of(lang)));
                1
            }
        };
    }
    if has("--watch") {
        // (once the sign-in is over)
        std::thread::sleep(std::time::Duration::from_secs(8));
        let gone = act::look_after(&User, &env, &os::loads);
        if !gone.is_empty() {
            os::associations_changed();
            tell(&view.gave_back(&gone));
        }
        return 0;
    }
    if has("--stop") || has("--go-on") {
        let done = if has("--stop") { act::stop(&User, &env, false).map(|()| Vec::new()) } else { act::go_on(&User, &env, &now, &os::windows(), &os::loads) };
        os::associations_changed();
        return match done {
            Ok(t) if t.is_empty() => 0,
            Ok(t) => {
                tell(&view.troubles(&t));
                1
            }
            Err(e) => {
                tell(&format!("{}\n\n{e}", words::W::ChangeFailed.of(lang)));
                1
            }
        };
    }
    if has("--uninstall") {
        // (first of all: from now on every program, also one that is open, uses Windows' own window)
        let _ = act::stop(&User, &env, true);
        while !os::quit_wrfe(&exe) {
            if quiet || !win::retry(words::W::AppTitle.of(lang), words::W::CannotQuit.of(lang)) {
                let _ = act::go_on(&User, &env, &now, &os::windows(), &os::loads);
                return 2;
            }
        }
        return match act::uninstall(&User, &env, &stamp) {
            Ok(_) => {
                os::associations_changed();
                0
            }
            Err(e) => {
                tell(&words::fill(words::W::UninstallFailed.of(lang), &[&e, &env.backup.display().to_string()]));
                1
            }
        };
    }
    for (arg, on) in [("--on", true), ("--off", false)] {
        let Some(list) = after(arg) else { continue };
        for name in list.split(',') {
            let f = match name.trim().to_lowercase().as_str() {
                "dialogs64" => Feature::Dialogs64,
                "dialogs32" => Feature::Dialogs32,
                "folders" => Feature::Folders,
                "startup" => Feature::Startup,
                other => {
                    tell(other);
                    return 1;
                }
            };
            if let Err(e) = act::switch(&User, &env, f, on, &now, &os::windows(), &os::loads) {
                os::associations_changed();
                tell(&view.troubles(&[e]));
                return 1;
            }
        }
        os::associations_changed();
        return 0;
    }
    if has("--restore") {
        return match act::put_back(&User, &env, Mode::Exact) {
            Ok(b) if b.ok() => {
                os::associations_changed();
                0
            }
            Ok(b) => {
                tell(&words::fill(words::W::BackFailedText.of(lang), &[&b.failed.join("\n")]));
                1
            }
            Err(e) => {
                tell(&e);
                1
            }
        };
    }
    if has("--status") {
        let v = pages::View { status: act::status(&User, &env), ..view };
        println!("{}", v.as_text(&os::windows()));
        match act::compare(&User, &env) {
            Ok(None) => println!("no saved copy: nothing was changed"),
            Ok(Some(n)) => println!("{n} place(s) differ from the saved copy"),
            Err(e) => println!("saved copy: {e}"),
        }
        return 0;
    }
    win::run(env, after("--page").as_deref())
}

#[cfg(not(windows))]
fn main() {
    // (the setup program is for Windows; elsewhere only its tests run)
    let _ = (act::Env::of_this_program().is_some(), programs::read("", 0), pages::Page::default().name().of(words::Lang::En));
    let m = layout::Metrics { scale: 1.0, measure: &|_, _, _| (0, 0) };
    let (mut items, _) = layout::place(&pages::View::default().blocks(), 0, 0, 100, &m);
    layout::mirror(&mut items, 100);
}

//! Removes Phoenix. A program can't delete itself, so a copy in the temporary folder does the work.
//! `/S` works without questions, `/DATA` deletes the library too then.
#![windows_subsystem = "windows"]
use setup::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a.eq_ignore_ascii_case(f));
    let title = "Remove Phoenix";
    let Some(p) = Place::find() else { std::process::exit(1) };
    if !has("/COPY") {
        let tmp = std::env::temp_dir();
        let to = tmp.join("phoenix-uninstall.exe");
        let ok = std::env::current_exe().and_then(|me| std::fs::copy(me, &to)).and_then(|_| std::process::Command::new(&to).args(&args).arg("/COPY").current_dir(&tmp).spawn());
        if ok.is_err() && !has("/S") {
            ask(title, "Phoenix wasn't removed", "The uninstaller couldn't start. Try again in a moment.", &["Close"], None, "");
        }
        std::process::exit(ok.is_err() as i32);
    }
    if has("/S") {
        std::process::exit(uninstall(&p, has("/DATA")).is_err() as i32);
    }
    let Some((0, data)) = ask(title, "Remove Phoenix from this PC?", "Your games stay installed, and nothing changes on your tracker website.", &["Remove", "Cancel"], Some(("Also delete the library, hours, notes and tracker link kept on this PC", false)), "") else { return };
    match uninstall(&p, data) {
        Ok(()) => ask(title, "Phoenix is removed", if data { "Its data on this PC is gone too." } else { "Your library and hours are still here if you install it again." }, &["Close"], None, ""),
        Err(e) => ask(title, "Phoenix wasn't fully removed", &e, &["Close"], None, ""),
    };
}

//! Interface language (English source texts, Polish translation).
//!
//! The same gettext catalogue (`translations/pl/LC_MESSAGES/og-ui.po`) is bundled into the
//! Slint interface (`@tr`) and read here for texts produced by Rust code.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const KATALOG_PL: &str = include_str!("../translations/pl/LC_MESSAGES/og-ui.po");

static POLSKI: AtomicBool = AtomicBool::new(false);

/// Languages offered in Settings, in the same order as the list in the interface.
pub const JEZYKI: [&str; 2] = ["pl", "en"];

fn katalog() -> &'static HashMap<String, String> {
    static K: OnceLock<HashMap<String, String>> = OnceLock::new();
    K.get_or_init(|| parsuj_po(KATALOG_PL))
}

/// Reads msgid/msgstr pairs (entries with msgctxt are skipped) from a .po file.
fn parsuj_po(tekst: &str) -> HashMap<String, String> {
    #[derive(Default)]
    struct Wpis {
        ctx: bool,
        id: String,
        s: String,
        ma_str: bool,
    }
    let mut m = HashMap::new();
    let mut w = Wpis::default();
    let mut cel = 0u8; // 1 id, 2 str
    let zapisz = |w: &mut Wpis, m: &mut HashMap<String, String>| {
        if !w.ctx && !w.id.is_empty() && !w.s.is_empty() {
            m.insert(std::mem::take(&mut w.id), std::mem::take(&mut w.s));
        }
        *w = Wpis::default();
    };
    for linia in tekst.lines().map(str::trim) {
        if linia.is_empty() || linia.starts_with('#') {
            continue;
        }
        if linia.starts_with("msgctxt ") {
            zapisz(&mut w, &mut m);
            w.ctx = true;
            cel = 0;
        } else if let Some(r) = linia.strip_prefix("msgid ") {
            if w.ma_str {
                zapisz(&mut w, &mut m);
            }
            w.id = odcytuj(r);
            cel = 1;
        } else if let Some(r) = linia.strip_prefix("msgstr ") {
            w.s = odcytuj(r);
            w.ma_str = true;
            cel = 2;
        } else if linia.starts_with('"') {
            match cel {
                1 => w.id.push_str(&odcytuj(linia)),
                2 => w.s.push_str(&odcytuj(linia)),
                _ => {}
            }
        }
    }
    zapisz(&mut w, &mut m);
    m
}

fn odcytuj(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(s);
    let mut w = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n') => w.push('\n'),
                Some('t') => w.push('\t'),
                Some(x) => w.push(x),
                None => {}
            }
        } else {
            w.push(c);
        }
    }
    w
}

/// Language code from the settings, else from the system locale (`pl` for Polish, otherwise `en`).
pub fn domyslny(z_ustawien: Option<&str>) -> &'static str {
    if let Some(j) = z_ustawien.and_then(|j| JEZYKI.iter().find(|x| **x == j)) {
        return j;
    }
    let loc = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|x| !x.is_empty())).unwrap_or_default();
    if loc.starts_with("pl") { "pl" } else { "en" }
}

/// Switches texts produced by Rust code; the Slint side is switched with `select_bundled_translation`.
pub fn ustaw(jezyk: &str) {
    POLSKI.store(jezyk == "pl", Ordering::Relaxed);
}

pub fn polski() -> bool {
    POLSKI.load(Ordering::Relaxed)
}

/// GOG locale for store texts.
pub fn locale_gog() -> &'static str {
    if polski() { "pl-PL" } else { "en-US" }
}

/// Translates an English source text.
pub fn t(s: &'static str) -> &'static str {
    if polski() {
        if let Some(x) = katalog().get(s) {
            return x.as_str();
        }
    }
    s
}

/// Translates and fills `{}` placeholders in order.
pub fn tf(s: &'static str, argumenty: &[&dyn Display]) -> String {
    let wzor = t(s);
    let mut w = String::with_capacity(wzor.len() + 16);
    let mut a = argumenty.iter();
    let mut reszta = wzor;
    while let Some(i) = reszta.find("{}") {
        w.push_str(&reszta[..i]);
        if let Some(x) = a.next() {
            w.push_str(&x.to_string());
        }
        reszta = &reszta[i + 2..];
    }
    w.push_str(reszta);
    w
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn katalog_i_wypelnianie() {
        let k = parsuj_po("msgid \"\"\nmsgstr \"x\"\n\nmsgctxt \"game\"\nmsgid \"Installed\"\nmsgstr \"Zainstalowana\"\n\nmsgid \"Installed\"\nmsgstr \"Zainstalowane\"\n\nmsgid \"a \\\"b\\\"\"\nmsgstr \"c\\nd\"\n");
        assert_eq!(k.get("Installed").map(String::as_str), Some("Zainstalowane"));
        assert_eq!(k.get("a \"b\"").map(String::as_str), Some("c\nd"));
        assert!(!katalog().is_empty());
        ustaw("pl");
        assert_eq!(tf("{} h {} min", &[&3, &"05"]), "3 godz. 05 min");
        ustaw("en");
        assert_eq!(tf("{} h {} min", &[&3, &"05"]), "3 h 05 min");
    }
}

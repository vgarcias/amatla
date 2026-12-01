//! Interface language. English is the default; Spanish is available.

use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }

    pub fn from_code(code: &str) -> Lang {
        match code.trim().to_lowercase().as_str() {
            "es" | "español" | "spanish" => Lang::Es,
            _ => Lang::En,
        }
    }

    /// The language's own name, as shown in the selector.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }
}

pub fn set(lang: Lang) {
    LANG.store(if lang == Lang::Es { 1 } else { 0 }, Ordering::Relaxed);
}

pub fn get() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 {
        Lang::Es
    } else {
        Lang::En
    }
}

pub fn is_en() -> bool {
    get() == Lang::En
}

/// Pick the text for the current language.
pub fn t<'a>(en: &'a str, es: &'a str) -> &'a str {
    if is_en() {
        en
    } else {
        es
    }
}

/// `format!` in the current language: `tf!("{} posts", "{} mensajes", n)`.
#[macro_export]
macro_rules! tf {
    ($en:literal, $es:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $a)*) } else { format!($es $(, $a)*) }
    };
}

pub fn app_title() -> &'static str {
    t("Amatla · LinkedIn Studio", "Amatla · Estudio de LinkedIn")
}

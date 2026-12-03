//! Native (tray) strings. The UI has its own catalogue in `src/i18n/`; keep the
//! language resolution in sync with `resolve()` there.
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    En = 0,
    Ru = 1,
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

/// Settings value ("auto" | locale code) -> concrete language.
pub fn resolve(setting: &str) -> Lang {
    let want = if setting.is_empty() || setting == "auto" {
        sys_locale::get_locale().unwrap_or_default()
    } else {
        setting.to_string()
    };
    match want.to_lowercase().split(['-', '_']).next() {
        Some("ru") => Lang::Ru,
        _ => Lang::En,
    }
}

pub fn set(setting: &str) {
    CURRENT.store(resolve(setting) as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == Lang::Ru as u8 {
        Lang::Ru
    } else {
        Lang::En
    }
}

pub fn tr(key: &str) -> &'static str {
    match (current(), key) {
        (Lang::Ru, "connect") => "Подключить",
        (Lang::Ru, "disconnect") => "Отключить",
        (Lang::Ru, "open") => "Открыть",
        (Lang::Ru, "quit") => "Выйти",
        (Lang::Ru, "about") => "О программе",
        (Lang::Ru, "connected") => "подключено",
        (Lang::Ru, "disconnected") => "отключено",
        (Lang::Ru, "updateTo") => "Обновить до",
        (_, "connect") => "Connect",
        (_, "disconnect") => "Disconnect",
        (_, "open") => "Open",
        (_, "quit") => "Quit",
        (_, "about") => "About",
        (_, "connected") => "connected",
        (_, "disconnected") => "disconnected",
        (_, "updateTo") => "Update to",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_codes() {
        assert_eq!(resolve("ru"), Lang::Ru);
        assert_eq!(resolve("ru-RU"), Lang::Ru);
        assert_eq!(resolve("en"), Lang::En);
        assert_eq!(resolve("de_DE"), Lang::En);
    }
}

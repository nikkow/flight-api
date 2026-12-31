//! The languages of the window.

use crate::words::{ENGLISH, FRENCH, GERMAN, Words};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    French,
    English,
    German,
}

impl Language {
    /// In the order they are offered.
    pub const ALL: [Self; 3] = [Self::French, Self::English, Self::German];

    /// The name of the language, in the language itself.
    pub fn name(self) -> &'static str {
        match self {
            Self::French => "Français",
            Self::English => "English",
            Self::German => "Deutsch",
        }
    }

    /// As the settings keep it.
    pub fn code(self) -> &'static str {
        match self {
            Self::French => "fr",
            Self::English => "en",
            Self::German => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|language| language.code() == code)
    }

    /// The language closest to one of Windows, given by its number. English when there is none.
    pub fn from_windows(number: u16) -> Self {
        // The low bits are the language, the others the country.
        match number & 0x3FF {
            0x0C => Self::French,
            0x07 => Self::German,
            _ => Self::English,
        }
    }

    /// The language Windows itself is shown in.
    #[cfg(windows)]
    pub fn of_windows() -> Self {
        // SAFETY: no precondition.
        Self::from_windows(unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() })
    }

    pub fn words(self) -> &'static Words {
        match self {
            Self::French => &FRENCH,
            Self::English => &ENGLISH,
            Self::German => &GERMAN,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_language_of_windows_whatever_the_country() {
        for (number, language) in [
            (0x040C, Language::French),
            (0x0C0C, Language::French),
            (0x0407, Language::German),
            (0x0C07, Language::German),
            (0x0409, Language::English),
            (0x040A, Language::English),
        ] {
            assert_eq!(Language::from_windows(number), language, "{number:#06x}");
        }
    }

    #[test]
    fn finds_a_language_by_its_code() {
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
        assert_eq!(Language::from_code("es"), None);
    }
}
